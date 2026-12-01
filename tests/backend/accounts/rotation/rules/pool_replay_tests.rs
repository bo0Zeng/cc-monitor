//! 池子回放台架：照台架的号与会话每分钟问一次判法，照同一记账口径量五个数
//! （换号 · 扎堆 · 超员 · 卡住 · 作废时剩的）。夹具 `rotation-replay-real.json` 只放数：合成台架、
//! 真记录里几判那一刻的事实（号名换成代号 a1 …），与旧判法在同一台架上跑出的 `baseline`。

use serde_json::Value;
use std::sync::OnceLock;

const REAL: &str = include_str!("../../../../__fixtures__/rotation-replay-real.json");

fn fixture() -> &'static Value {
    static F: OnceLock<Value> = OnceLock::new();
    F.get_or_init(|| serde_json::from_str(REAL).expect("夹具是 JSON"))
}

fn f64_of(v: &Value) -> f64 {
    v.as_f64().expect("数")
}

fn u64_of(v: &Value) -> u64 {
    v.as_u64().expect("整数")
}

fn str_of(v: &Value) -> String {
    v.as_str().expect("字").to_string()
}

const MIN: u64 = 60;
const SPAN_5H: u64 = 5 * 3600;

// ───────────── 台架 ─────────────

/// 台架上的一个号（只有一窗：键 · 窗长）：用量 · 重置（`None` ＝ 没开窗）· 1% ≈ 多少。
#[derive(Debug, Clone)]
struct Seat {
    id: String,
    key: &'static str,
    span: u64,
    used: f64,
    resets: Option<u64>,
    per_pct: f64,
}

/// 台架上的一条会话：在用的号 · 用速（token / 分；量不到的照台架给的数用）· 判法量不量得到用速 · 上下文 · 在各号上的缓存到几点。
#[derive(Debug, Clone)]
struct Lane {
    on: String,
    pace: f64,
    measured: bool,
    context: f64,
    cached: Vec<(String, u64)>,
}

#[derive(Debug, Clone)]
struct Bench {
    t0: u64,
    seats: Vec<Seat>,
    lanes: Vec<Lane>,
    extra: f64,
    ttl: u64,
    /// 这一趟跑几分钟（单测可以只跑台架开头的几分钟）。
    minutes: u64,
    /// 台架末尾（夹具里起点 ＋ 台架的分钟数，跟 `minutes` 是两个量：只跑开头几分钟时「装不下」照样看到整段台架末尾）：
    /// 「装不下」至多看到这一刻（[`holds`]）。
    end: u64,
}

/// 台架量出来的五个数，外加被迫换了几次（换走时原来那个号已用满：卡住线照它放宽）。
#[derive(Debug, Clone, Default, PartialEq)]
struct Tally {
    switches: u64,
    piled: u64,
    crowded: u64,
    stuck: f64,
    expire: f64,
    forced: u64,
}

fn bench() -> Bench {
    let b = &fixture()["bench"];
    let t0 = 1_800_000_000 / 86_400 * 86_400;
    let seats = b["accounts"]
        .as_array()
        .expect("号")
        .iter()
        .map(|a| Seat {
            id: str_of(&a["id"]),
            key: "5h",
            span: SPAN_5H,
            used: f64_of(&a["used"]),
            resets: Some(t0 + u64_of(&a["resetsAfterMin"]) * MIN),
            per_pct: f64_of(&a["perPct"]),
        })
        .collect();
    let lanes = (0..u64_of(&b["sessions"]))
        .map(|_| Lane {
            on: str_of(&b["start"]),
            pace: f64_of(&b["pace"]),
            measured: true,
            context: f64_of(&b["context"]),
            cached: vec![(str_of(&b["start"]), t0 + u64_of(&b["ttl"]))],
        })
        .collect();
    Bench {
        t0,
        seats,
        lanes,
        extra: f64_of(&b["writeExtra"]),
        ttl: u64_of(&b["ttl"]),
        minutes: u64_of(&b["minutes"]),
        end: t0 + u64_of(&b["minutes"]) * MIN,
    }
}

/// 号此刻还吃得下多少（token，到它作废为止；没开窗 ⇒ 一整份）：超员那一量的分母。
fn room(s: &Seat, t: u64) -> f64 {
    let left = if s.resets.is_some_and(|r| r > t) {
        (100.0 - s.used).max(0.0)
    } else {
        100.0
    };
    left * s.per_pct
}

/// 号上这几条会话合起来到它作废前装得下（作废：开着 ⇒ 重置，没开 ⇒ 开窗后一个窗长；至多看到台架末尾 `end`）。
/// 扎堆 · 超员只数装不下的。
fn holds(s: &Seat, t: u64, end: u64, lanes: &[Lane], picks: &[Option<String>]) -> bool {
    let exp = s
        .resets
        .filter(|r| *r > t)
        .unwrap_or(t + s.span)
        .min(end.max(t));
    let need: f64 = lanes
        .iter()
        .zip(picks)
        .filter(|(_, p)| p.as_deref() == Some(s.id.as_str()))
        .map(|(l, _)| l.pace * (exp - t) as f64 / MIN as f64)
        .sum();
    need <= room(s, t)
}

/// 判法：此刻台架的样子 ⇒ 每条会话用哪个号（`None` ＝ 停发）。
type Judge<'a> = dyn FnMut(&Bench, u64) -> Vec<Option<String>> + 'a;

/// ★ 跑台架：每分钟问一次判法，再照记账口径走一分钟。
/// 在用的号这一分钟涨「用速 ÷ 1%」；换过去时那号上本会话没缓存 ⇒ 另加一次整段重写（上下文 × 写缓存倍数）；
/// 用到 100 起多出来的算卡住；号到重置时剩的计作废；重置之后没开窗，有人用才从那一刻开。
/// 扎堆：3 分钟内 ≥ 2 条换到同一个号、那个号上这一分钟的会话合起来到它作废前装不下（那一刻只剩一个号能用的不算）；
/// 超员：号上会话数 ＞ ⌈成员数 × 它的 `room` ÷ 全池 `room`⌉ ＋ 1、且合起来装不下（装得下的同号不算）。
fn run(mut b: Bench, judge: &mut Judge<'_>) -> Tally {
    let mut out = Tally::default();
    let mut recent: Vec<(u64, String, usize)> = Vec::new();
    for k in 0..b.minutes {
        let t = b.t0 + k * MIN;
        for s in b.seats.iter_mut() {
            if s.resets.is_some_and(|r| r <= t) {
                out.expire += (100.0 - s.used).max(0.0) * s.per_pct;
                s.used = 0.0;
                s.resets = None;
            }
        }
        let picks = judge(&b, t);
        let usable = b.seats.iter().filter(|s| s.used < 100.0).count();
        let tight: Vec<String> = b
            .seats
            .iter()
            .filter(|s| !holds(s, t, b.end, &b.lanes, &picks))
            .map(|s| s.id.clone())
            .collect();
        let full: Vec<String> = b
            .seats
            .iter()
            .filter(|s| s.used >= 100.0)
            .map(|s| s.id.clone())
            .collect();
        for (i, p) in picks.iter().enumerate() {
            let Some(to) = p else {
                out.stuck += b.lanes[i].pace;
                continue;
            };
            let lane = &mut b.lanes[i];
            lane.cached.retain(|c| c.1 > t);
            let mut lump = 0.0;
            if *to != lane.on {
                out.switches += 1;
                if full.contains(&lane.on) {
                    out.forced += 1;
                }
                recent.retain(|r| r.0 + 3 * MIN > t);
                if usable > 1 && tight.contains(to) && recent.iter().any(|r| r.1 == *to && r.2 != i)
                {
                    out.piled += 1;
                }
                recent.push((t, to.clone(), i));
                if !lane.cached.iter().any(|c| c.0 == *to) {
                    lump = lane.context * b.extra;
                }
                lane.on = to.clone();
            }
            lane.cached.retain(|c| c.0 != *to);
            lane.cached.push((to.clone(), t + b.ttl));
            let s = b
                .seats
                .iter_mut()
                .find(|s| s.id == *to)
                .expect("判法交的号在台架上");
            if s.resets.is_none_or(|r| r <= t) {
                s.resets = Some(t + s.span);
            }
            let want = (lane.pace + lump) / s.per_pct;
            let fit = (100.0 - s.used).max(0.0);
            if want > fit {
                out.stuck += (want - fit) * s.per_pct;
                s.used = 100.0;
            } else {
                s.used += want;
            }
        }
        let n = b.lanes.len() as f64;
        let total: f64 = b.seats.iter().map(|s| room(s, t)).sum();
        for s in &b.seats {
            let on = picks
                .iter()
                .filter(|p| p.as_deref() == Some(s.id.as_str()))
                .count() as f64;
            let fair = if total > 0.0 {
                (n * room(s, t) / total).ceil()
            } else {
                0.0
            };
            if on > fair + 1.0 && tight.contains(&s.id) {
                out.crowded += 1;
            }
        }
    }
    out
}

/// 一直守着起手那个号、用满就停的判法：记账口径的对照。
fn stay_put(b: &Bench, t: u64) -> Vec<Option<String>> {
    b.lanes
        .iter()
        .map(|l| {
            let s = b.seats.iter().find(|s| s.id == l.on).expect("号");
            (s.used < 100.0 || s.resets.is_none_or(|r| r <= t)).then(|| l.on.clone())
        })
        .collect()
}

#[test]
fn staying_put_charges_no_switch_and_counts_what_the_seat_could_not_hold() {
    // 5 条 × 1500/分 ＝ 每分钟 0.75 点；k1 剩 45 点、30 分后重置 ⇒ 30 分钟用掉 22.5 点、作废时剩 22.5 点。
    let mut b = bench();
    b.minutes = 31;
    let t = run(b, &mut stay_put);
    assert_eq!((t.switches, t.piled), (0, 0));
    assert!((t.expire - 225_000.0).abs() < 1.0, "作废 {}", t.expire);
    assert_eq!(t.stuck, 0.0);
}

/// 头一分钟前 `n` 条会话换到 `to`，其余留在 k1。
fn first_n_to(n: usize, to: &'static str) -> impl FnMut(&Bench, u64) -> Vec<Option<String>> {
    move |b: &Bench, _t: u64| {
        (0..b.lanes.len())
            .map(|i| Some(if i < n { to } else { "k1" }.to_string()))
            .collect()
    }
}

#[test]
fn switches_alike_within_three_minutes_pile_only_where_they_cannot_fit() {
    // 两条换到 k2（剩 60 点、65 分后作废，两条到作废要 19.5 点）⇒ 换号 2、装得下不算扎堆。
    let mut b = bench();
    b.minutes = 1;
    let t = run(b.clone(), &mut first_n_to(2, "k2"));
    assert_eq!((t.switches, t.piled), (2, 0));
    // 五条都换到 k7（剩 30 点、240 分后作废，五条到作废要 180 点）⇒ 换号 5、后四条扎堆。
    let t = run(b, &mut first_n_to(5, "k7"));
    assert_eq!((t.switches, t.piled), (5, 4));
}

#[test]
fn a_seat_carrying_more_sessions_than_it_can_hold_counts_as_crowded() {
    // 5 条压在 k1（剩 45 点、30 分后作废，到作废要 22.5 点）：多于它的份、可装得下 ⇒ 不算超员。
    let mut b = bench();
    b.minutes = 1;
    assert_eq!(run(b.clone(), &mut stay_put).crowded, 0);
    // 5 条压在 k7：份 ＝ ⌈5 × room(k7) ÷ 全池 room⌉ ＝ 1 ⇒ 5 > 1 ＋ 1，又装不下 ⇒ 超员一次。
    assert_eq!(run(b, &mut first_n_to(5, "k7")).crowded, 1);
}

#[test]
fn a_seat_that_outlasts_the_bench_counts_only_the_minutes_the_bench_has_left() {
    // k7 改成 7 天窗、3 天后作废，台架只剩 30 分钟：五条到台架末尾要 22.5 点、k7 剩 30 点 ⇒ 装得下，不算扎堆 · 超员。
    let mut b = bench();
    b.minutes = 1;
    b.end = b.t0 + 30 * MIN;
    let k7 = b.seats.iter_mut().find(|s| s.id == "k7").expect("k7");
    k7.span = SPAN_7D;
    k7.resets = Some(b.t0 + 3 * 86_400);
    let t = run(b, &mut first_n_to(5, "k7"));
    assert_eq!((t.switches, t.piled, t.crowded), (5, 0, 0));
}

/// 旧判法（逐条会话各判各的 ＋ 新建模板的智能切换）在合成台架上跑出的那一格。
fn baseline_bench() -> Tally {
    let b = &fixture()["baseline"]["bench"];
    Tally {
        switches: u64_of(&b["switches"]),
        piled: u64_of(&b["piled"]),
        crowded: u64_of(&b["crowded"]),
        stuck: f64_of(&b["stuck"]),
        expire: f64_of(&b["expire"]),
        forced: 0,
    }
}

/// 合成台架的线：换号 ≤ 9 · 扎堆 0 · 超员 0（都只数装不下的）· 卡住 ≤ 旧 ＋ 每次被迫换那一分钟的用量；作废时剩的不设线、照实报。
fn bench_line(t: &Tally, old: &Tally, pace: f64) -> bool {
    t.switches <= 9
        && t.piled == 0
        && t.crowded == 0
        && t.stuck <= old.stuck + t.forced as f64 * pace
}

#[test]
fn the_new_judge_on_the_bench_clears_the_line() {
    // 新判法（池子一判 ＋ 新建模板）在同一台架、同一记账口径上跑；旧判法只留 `baseline` 那一格（卡住那一项是线的底）。
    let old = baseline_bench();
    let t = run(bench(), &mut pool_judge());
    let pace = f64_of(&fixture()["bench"]["pace"]);
    assert!(bench_line(&t, &old, pace), "新判法 {t:?}，旧判法 {old:?}");
}

#[test]
fn every_real_decision_in_the_fixture_has_the_old_pick() {
    let picks = &fixture()["baseline"]["picks"];
    for d in fixture()["decisions"].as_array().expect("几判") {
        let at = str_of(&d["label"]);
        assert!(picks[&at].is_string(), "{at} 没记旧判法的结果");
    }
}

// ───────────── 真记录那几判 ─────────────

use crate::accounts::rotation::rules::decide::{Me, PromptCache};
use crate::accounts::rotation::rules::{code, Acct, Member, Pool, Win, WinState};

/// 真记录一判那一刻的事实拼成单成员的池子：号只有 5h 一窗（没 1% ≈ 多少的号 ⇒ 说不清）、池外负载照 `others`；
/// 那条会话在 `from` 上、上面有它的缓存，`last` 是带进来的上一次自愿换。
fn pool_of(d: &Value, current: &str, last: Option<u64>) -> Pool {
    let now = u64_of(&d["at"]);
    let accounts = d["accounts"]
        .as_array()
        .expect("号")
        .iter()
        .map(|a| {
            let mut windows = std::collections::BTreeMap::new();
            if let Some(tpp) = a["perPct"].as_f64() {
                let resets = a["resets"].as_u64();
                windows.insert(
                    "5h".to_string(),
                    Win {
                        used: f64_of(&a["used"]),
                        resets,
                        rate: a["rate"].as_f64(),
                        load: None,
                        per_pct: Some(tpp as u64),
                        span: SPAN_5H,
                        state: if resets.is_some_and(|r| r > now) {
                            WinState::Open
                        } else {
                            WinState::Closed
                        },
                        away: Some(a["others"].as_f64().unwrap_or(0.0)),
                        seen: None,
                        stale: false,
                    },
                );
            }
            Acct {
                agent: String::new(),
                id: str_of(&a["id"]),
                api: false,
                windows,
                refused_until: None,
                barred: None,
                read_at: Some(now),
                past: Default::default(),
            }
        })
        .collect();
    let context = u64_of(&d["context"]);
    let member = Member {
        sid: "s".into(),
        start: current.into(),
        current: current.into(),
        since: now - 30 * MIN,
        last_voluntary: last,
        me: Me {
            pace: Some(f64_of(&d["pace"])),
            spread: d["spread"].as_f64(),
            context: Some(context),
            write_extra: Some(1.9),
            ttl: Some(3600),
            cached: vec![PromptCache {
                account: current.into(),
                until: now + 3600,
                tokens: context,
            }],
            ..Me::default()
        },
        ..Member::default()
    };
    Pool {
        agent: String::new(),
        accounts,
        members: vec![member],
        settings: settings_for(
            d["accounts"]
                .as_array()
                .expect("号")
                .iter()
                .map(|a| a["id"].as_str().expect("号名")),
        ),
        memo: None,
        now,
        clock: 600,
    }
}

// ───────────── 新判法：池子一判 ＋ 新建模板 ─────────────

use crate::accounts::rotation::rules::decide::{turn, Decision, Pick, Strategy, Verdict};
use crate::accounts::rotation::setup::{editor, script};
use crate::accounts::rotation::strategy::Fail;

/// 判据这一层的沙箱：同进程里那一份的造法，不按墙钟掐（测的是判法，不是这台机器忙不忙）。
fn engine() -> &'static rhai::Engine {
    static E: OnceLock<rhai::Engine> = OnceLock::new();
    E.get_or_init(|| {
        let mut e = crate::accounts::rotation::strategy::fresh_engine();
        e.on_progress(crate::accounts::rotation::strategy::over_ops);
        code::with_lib(e).expect("积木库编得过")
    })
}

struct Template(script::File);

impl Strategy for Template {
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        self.0.code.decide_in(engine(), pool)
    }
}

fn template() -> &'static Template {
    static T: OnceLock<Template> = OnceLock::new();
    T.get_or_init(|| Template(script::parse(editor::SOURCE).expect("新建模板读得懂")))
}

/// 台架的设置：号列表照池里号的先后、上限 100、不设切入切出与延迟、智能切换开。
fn settings_for<'a>(ids: impl Iterator<Item = &'a str>) -> Value {
    let rows: Vec<Value> = ids
        .map(
            |id| serde_json::json!({"id": id, "caps": {"5h": [{"from": 0, "to": 1440, "v": 100}]}}),
        )
        .collect();
    serde_json::json!({"accounts": rows, "smart": true})
}

/// ★ 新判法判一次（整池问模板一次）。
fn judge(p: &Pool) -> Decision {
    let d = turn(p, template());
    assert!(d.strategy_error.is_none(), "新建模板跑出错：{d:?}");
    d
}

fn picked(d: &Decision, sid: &str) -> (Option<String>, String, Value) {
    let s = d
        .seats
        .iter()
        .find(|s| s.sid == sid)
        .expect("每条会话一个座");
    let to = match &s.pick {
        Pick::Use(a) => Some(a.clone()),
        Pick::Hold { .. } => None,
    };
    let why = s.why.clone().unwrap_or(Value::Null);
    let code = why["code"].as_str().unwrap_or("").to_string();
    (to, code, why)
}

/// 真记录一判照新判法判（单成员的池子）：分到的号 · 码 · 理由。
fn judge_once(p: &Pool) -> (String, String, Value) {
    let (to, code, why) = picked(&judge(p), "s");
    (to.unwrap_or_default(), code, why)
}

/// 一判的结果：那一判在用的号 · 分到的号 · 码 · 理由。
struct Judged {
    label: String,
    current: String,
    to: String,
    code: String,
    why: Value,
}

/// ★ 照夹具的先后逐判判一遍，把上一判的账本状态接下去：同一组连着的（`pair`）后一判在用的号是前一判分到的号，
/// 前一判自愿换了（码 `gain`）⇒ 后一判带着那一刻的 `lastVoluntary`。
fn walk() -> Vec<Judged> {
    let mut out: Vec<Judged> = Vec::new();
    let mut carry: Option<(String, Option<u64>)> = None;
    for d in fixture()["decisions"].as_array().expect("几判") {
        let pair = d["kind"] == "pair";
        let (current, last) = match (&carry, pair) {
            (Some((on, last)), true) => (on.clone(), *last),
            _ => (str_of(&d["from"]), None),
        };
        let (to, code, why) = judge_once(&pool_of(d, &current, last));
        carry = pair.then(|| {
            let last = (code == "gain").then(|| u64_of(&d["at"])).or(last);
            (to.clone(), last)
        });
        out.push(Judged {
            label: str_of(&d["label"]),
            current,
            to,
            code,
            why,
        });
    }
    out
}

fn judged(label: &str) -> Judged {
    walk()
        .into_iter()
        .find(|j| j.label == label)
        .unwrap_or_else(|| panic!("夹具里没有 {label}"))
}

fn weighed_num(why: &Value, side: &str, key: &str) -> f64 {
    why[side][key].as_f64().expect("数")
}

/// 夹具里每一判照视野标了 `expect`：视野里留着会卡住、换过去不卡（或少卡的超过误差）的才该换；
/// 整体供不上（`short`）· 两边都不卡（`enough`）· 只在用速起伏里卡（`swing`）的都留。判出来的照它。
#[test]
fn every_real_decision_goes_as_its_horizon_says() {
    let mut wrong = Vec::new();
    for (d, j) in fixture()["decisions"]
        .as_array()
        .expect("几判")
        .iter()
        .zip(walk())
    {
        let stays = j.to == j.current && matches!(j.code.as_str(), "stay" | "under_bar");
        let ok = match d["expect"].as_str() {
            Some("stay") => stays,
            Some("move") => j.to == str_of(&d["to"]) && j.code == "gain",
            other => panic!("{} 的 expect 不认得：{other:?}", j.label),
        };
        if !ok {
            wrong.push(format!(
                "{}（{}）：{} → {} {}",
                j.label,
                str_of(&d["horizon"]),
                j.current,
                j.to,
                j.code
            ));
        }
    }
    assert!(wrong.is_empty(), "判错的：{wrong:#?}");
}

/// 11-17 00:06：整池都供不上，两边都卡住近 20 亿，换过去只少卡两三百万 ⇒ 差在卡住量的估计误差里，留着、码 `under_bar`。
#[test]
fn when_the_whole_pool_cannot_supply_noise_outweighs_the_gain() {
    let j = judged("11-17 00:06");
    assert_eq!(
        (j.to.as_str(), j.code.as_str()),
        ("a2", "under_bar"),
        "{:?}",
        j.why
    );
    let big = weighed_num(&j.why, "stay", "stuck").max(weighed_num(&j.why, "move", "stuck"));
    assert!(big > 1e9, "{:?}", j.why);
}

/// 11-18 11:21：留在 a1、码 `under_bar`；换那一边多出的重写就是当场那一次（上下文 × 1.9，误差 1% 内）。
#[test]
fn the_1121_switch_stays_and_its_extra_rewrite_is_the_one_on_the_spot() {
    let j = judged("11-18 11:21");
    assert_eq!(
        (j.to.as_str(), j.code.as_str()),
        ("a1", "under_bar"),
        "{:?}",
        j.why
    );
    let extra = weighed_num(&j.why, "move", "rewrite") - weighed_num(&j.why, "stay", "rewrite");
    let lump = 841_285.0 * 1.9;
    assert!((extra - lump).abs() <= lump * 0.01, "多重写 {extra}");
}

/// 11-17 12:04 接着 12:02 判：在用的号是 12:02 分到的号，12:02 自愿换了就带着它的 `lastVoluntary`；12:04 不再自愿换。
#[test]
fn the_1204_judgement_goes_on_from_what_1202_decided() {
    let all = walk();
    let a = all
        .iter()
        .find(|j| j.label == "11-17 12:02")
        .expect("12:02");
    let b = all
        .iter()
        .find(|j| j.label == "11-17 12:04")
        .expect("12:04");
    assert_eq!(b.current, a.to, "12:04 在用的号接 12:02 分到的");
    assert!(
        matches!(b.code.as_str(), "stay" | "under_bar"),
        "{} {:?}",
        b.code,
        b.why
    );
    assert_eq!(b.to, b.current);
}

/// 台架此刻的样子拼成一个池子（号只有 5h 一窗、池外没有负载；会话在各号上的缓存照台架记的）。
fn bench_pool(b: &Bench, t: u64, last: &[Option<u64>]) -> Pool {
    let accounts = b
        .seats
        .iter()
        .map(|s| {
            let open = s.resets.is_some_and(|r| r > t);
            let mut windows = std::collections::BTreeMap::new();
            windows.insert(
                s.key.to_string(),
                Win {
                    used: if open { s.used } else { 0.0 },
                    resets: s.resets.filter(|_| open),
                    rate: None,
                    load: None,
                    per_pct: Some(s.per_pct as u64),
                    span: s.span,
                    state: if open {
                        WinState::Open
                    } else {
                        WinState::Closed
                    },
                    away: Some(0.0),
                    seen: None,
                    stale: false,
                },
            );
            Acct {
                agent: String::new(),
                id: s.id.clone(),
                api: false,
                windows,
                refused_until: None,
                barred: None,
                read_at: Some(t),
                past: Default::default(),
            }
        })
        .collect();
    let members = b
        .lanes
        .iter()
        .enumerate()
        .map(|(i, l)| Member {
            sid: format!("l{i}"),
            start: b.lanes[0].on.clone(),
            current: l.on.clone(),
            since: t.saturating_sub(30 * MIN),
            last_voluntary: last[i],
            me: Me {
                pace: l.measured.then_some(l.pace),
                context: Some(l.context as u64),
                write_extra: Some(b.extra),
                ttl: Some(b.ttl),
                cached: l
                    .cached
                    .iter()
                    .filter(|c| c.1 > t)
                    .map(|c| PromptCache {
                        account: c.0.clone(),
                        until: c.1,
                        tokens: l.context as u64,
                    })
                    .collect(),
                ..Me::default()
            },
            ..Member::default()
        })
        .collect();
    Pool {
        agent: String::new(),
        accounts,
        members,
        settings: settings_for(b.seats.iter().map(|s| s.id.as_str())),
        memo: None,
        now: t,
        clock: ((t % 86_400) / 60) as u16,
    }
}

/// ★ 新判法接上台架：每分钟整池问一次，自愿换了的那条记下 `lastVoluntary`，下一判接着带。
fn pool_judge() -> impl FnMut(&Bench, u64) -> Vec<Option<String>> {
    let mut last: Vec<Option<u64>> = Vec::new();
    move |b: &Bench, t: u64| {
        last.resize(b.lanes.len(), None);
        let d = judge(&bench_pool(b, t, &last));
        (0..b.lanes.len())
            .map(|i| {
                let (to, code, _) = picked(&d, &format!("l{i}"));
                if code == "gain" {
                    last[i] = Some(t);
                }
                to
            })
            .collect()
    }
}

// ───────────── 真记录：扎堆的那 75 分钟 ─────────────

const SPAN_7D: u64 = 7 * 86_400;

/// 夹具 `real75`：11-17 那一段起点的事实（号照 `decisions` 的代号；记录里没有的照 `assumed` 那几格补）。
/// 量不到用速的会话在台架上照量到那几条的中位数用，交给判法的池子里它们的用速是空。
fn real75() -> Bench {
    let r = &fixture()["real75"];
    let t0 = 1_800_000_000 / 86_400 * 86_400;
    let seats = r["accounts"]
        .as_array()
        .expect("号")
        .iter()
        .map(|a| {
            let (key, span) = match a["window"].as_str() {
                Some("7d") => ("7d", SPAN_7D),
                _ => ("5h", SPAN_5H),
            };
            Seat {
                id: str_of(&a["id"]),
                key,
                span,
                used: f64_of(&a["used"]),
                resets: a["resetsAfterMin"].as_u64().map(|m| t0 + m * MIN),
                per_pct: f64_of(&a["perPct"]),
            }
        })
        .collect();
    let sessions = r["sessions"].as_array().expect("会话");
    let mut paces: Vec<f64> = sessions.iter().filter_map(|s| s["pace"].as_f64()).collect();
    paces.sort_by(f64::total_cmp);
    let median = (paces[(paces.len() - 1) / 2] + paces[paces.len() / 2]) / 2.0;
    let context = f64_of(&r["context"]);
    let ttl = u64_of(&r["ttl"]);
    let lanes = sessions
        .iter()
        .map(|s| Lane {
            on: str_of(&s["on"]),
            pace: s["pace"].as_f64().unwrap_or(median),
            measured: s["pace"].is_number(),
            context,
            cached: vec![(str_of(&s["on"]), t0 + ttl)],
        })
        .collect();
    Bench {
        t0,
        seats,
        lanes,
        extra: f64_of(&r["writeExtra"]),
        ttl,
        minutes: u64_of(&r["minutes"]),
        end: t0 + u64_of(&r["minutes"]) * MIN,
    }
}

/// 单会话判法：每条会话各自一个单成员池子照新建模板判（看不见别的会话放在哪），自愿换了的照样记 `lastVoluntary`。
fn solo_judge() -> impl FnMut(&Bench, u64) -> Vec<Option<String>> {
    let mut last: Vec<Option<u64>> = Vec::new();
    move |b: &Bench, t: u64| {
        last.resize(b.lanes.len(), None);
        (0..b.lanes.len())
            .map(|i| {
                let one = Bench {
                    lanes: vec![b.lanes[i].clone()],
                    ..b.clone()
                };
                let d = judge(&bench_pool(&one, t, &last[i..=i]));
                let (to, code, _) = picked(&d, "l0");
                if code == "gain" {
                    last[i] = Some(t);
                }
                to
            })
            .collect()
    }
}

/// ★ 真记录扎堆的那 75 分钟：池子一判 ＋ 新建模板比单会话判法（同一台架、同一记账口径上现跑）扎堆少、换号少、卡住不多。
/// 夹具里有补的格子（`assumed`）⇒ 只钉比旧好、不设绝对线；补的格子换成真数之后再设。
#[test]
fn the_crowded_75_minutes_pile_less_than_judging_each_alone() {
    let old = run(real75(), &mut solo_judge());
    let t = run(real75(), &mut pool_judge());
    assert!(
        t.piled < old.piled && t.switches < old.switches && t.stuck <= old.stuck,
        "新判法 {t:?}，单会话判法 {old:?}"
    );
}
