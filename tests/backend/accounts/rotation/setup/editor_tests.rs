//! 编辑器那一份：读得懂 · 新建出来的还认得是它 · 改了代码就是手写；它的代码照声明的意思判（用量上限 · 切入 · 切出 · 智能切换），在后端的一判里跑。

use super::*;
use crate::accounts::rotation::rules::decide::{turn, Decision, Me, Pick, Strategy, Verdict};
use crate::accounts::rotation::rules::{code, Acct, Member, Pool};
use crate::accounts::rotation::strategy::Fail;
use serde_json::{json, Value};
use std::sync::OnceLock;

const DAY: u64 = 1_800_000_000 / 86_400 * 86_400;
/// 此刻 ＝ 当天 14:30（UTC）。
const T: u64 = DAY + 14 * 3600 + 30 * 60;
const MIN: u64 = 60;

/// 判据这一层的沙箱：同进程里那一份的造法，不按墙钟掐（测的是运算量）。
fn test_engine() -> &'static rhai::Engine {
    static E: OnceLock<rhai::Engine> = OnceLock::new();
    E.get_or_init(|| {
        let mut e = crate::accounts::rotation::strategy::fresh_engine();
        e.on_progress(crate::accounts::rotation::strategy::over_ops);
        code::with_lib(e).expect("积木库编得过")
    })
}

struct Ed(script::File);

impl Strategy for Ed {
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        self.0.code.decide_in(test_engine(), pool)
    }
}

fn ed() -> &'static Ed {
    static F: OnceLock<Ed> = OnceLock::new();
    F.get_or_init(|| Ed(script::parse(SOURCE).expect("编辑器那一份读得懂")))
}

/// 一个只有 5 小时窗的号（用了 `used5h`，3 小时后重置）。
fn acct(id: &str, used5h: f64) -> Acct {
    let mut a = Acct {
        agent: String::new(),
        id: id.into(),
        api: false,
        windows: Default::default(),
        refused_until: None,
        barred: None,
        read_at: None,
        past: Default::default(),
    };
    let w = a.w("5h");
    (w.used, w.resets) = (used5h, Some(T + 3 * 3600));
    a
}

fn resets_in(mut a: Acct, min: u64) -> Acct {
    a.w("5h").resets = Some(T + min * MIN);
    a
}

/// 号列表 A B C，每号的设置照 `rows` 补。
fn settings(rows: &[(&str, Value)]) -> Value {
    let list: Vec<Value> = ["A", "B", "C"]
        .iter()
        .map(|id| {
            let mut r = json!({"id": id});
            for (k, v) in rows.iter().filter(|(k, _)| k.starts_with(id)) {
                r[&k[2..]] = v.clone();
            }
            r
        })
        .collect();
    json!({"accounts": list, "smart": true})
}

fn run(s: &Value, current: &str, memo: Option<Value>, f: &[Acct]) -> Decision {
    let pool = Pool {
        accounts: f.to_vec(),
        members: vec![Member {
            sid: "s".into(),
            start: "A".into(),
            current: current.into(),
            ..Member::default()
        }],
        settings: s.clone(),
        memo,
        now: T,
        clock: ((T % 86_400) / 60) as u16,
        ..Pool::default()
    };
    let d = turn(&pool, ed());
    assert!(d.strategy_error.is_none(), "编辑器的代码跑出错：{d:?}");
    d
}

fn used(d: &Decision) -> &str {
    match &d.seats[0].pick {
        Pick::Use(a) => a,
        Pick::Hold { .. } => panic!("该挑一个号，实得停发：{d:?}"),
    }
}

#[test]
fn reads_and_new_ones_are_its_own() {
    let e = script::parse(SOURCE).expect("读得懂");
    assert!(made_by(&e));
    assert!(
        e.about.contains("智能切换"),
        "说明写明智能切换此刻怎么走：{}",
        e.about
    );
    let src = fresh(
        &["work".into(), "team".into()],
        Some("Asia/Shanghai".into()),
    );
    let f = script::parse(&src).expect("新建的读得懂");
    assert!(made_by(&f), "新建的就是编辑器那一份");
    assert_eq!(f.about, e.about);
    assert_eq!(f.head.tz.as_deref(), Some("Asia/Shanghai"));
    assert_eq!(
        f.head.settings["accounts"],
        json!([{"id": "work"}, {"id": "team"}])
    );
    assert_eq!(f.head.settings["smart"], json!(true));
    let none = script::parse(&fresh(&[], None)).expect("读得懂");
    assert_eq!(none.head.settings["accounts"], json!([{"start": true}]));
    let hand = script::parse(&src.replace("90.0\n}", "80.0\n}")).expect("改过的也读得懂");
    assert!(!made_by(&hand), "代码改过 ⇒ 手写");
}

#[test]
fn default_keeps_the_current_until_its_cap_then_goes_by_the_list() {
    let s = settings(&[]);
    assert_eq!(
        used(&run(
            &s,
            "B",
            None,
            &[acct("A", 10.0), acct("B", 50.0), acct("C", 0.0)]
        )),
        "B"
    );
    // 没设上限 ⇒ 90：B 到 90 就换，照号牌是 A。
    assert_eq!(
        used(&run(
            &s,
            "B",
            None,
            &[acct("A", 10.0), acct("B", 90.0), acct("C", 0.0)]
        )),
        "A"
    );
    // 7 天没另设同 5 小时：A 的 5 小时上限 50，7 天用了 60 ⇒ A 也到了上限。
    let s = settings(&[("A.caps", json!({"5h": [{"from": 0, "to": 1440, "v": 50}]}))]);
    let mut a = acct("A", 10.0);
    a.w("7d").used = 60.0;
    assert_eq!(
        used(&run(&s, "B", None, &[a, acct("B", 95.0), acct("C", 0.0)])),
        "C"
    );
}

/// ★ 只有一窗 30 天的号（Codex 那种）：编辑器照那一窗判 —— 用到上限（30 天没另设 ⇒ 同 5 小时，默认 90%）就换走、
/// 照号牌换到下一个；叫醒约在换到的号 `30d` 那一窗、读数到上限那一刻。表单里 30 天那一窗由策略头自己列。
#[test]
fn the_editor_judges_an_account_with_only_a_30_day_window() {
    let only30 = |id: &str, used: f64| {
        let mut a = acct(id, 0.0);
        a.windows.clear();
        let w = a.w("30d");
        (w.used, w.resets) = (used, Some(T + 86_400));
        a
    };
    let s = settings(&[]);
    let d = run(
        &s,
        "A",
        None,
        &[only30("A", 95.0), only30("B", 10.0), only30("C", 10.0)],
    );
    assert_eq!(used(&d), "B", "{d:?}");
    assert!(
        d.wake_when
            .iter()
            .any(|w| w.acct == "B" && w.w == "30d" && (w.used_at_least - 90.0).abs() < 1e-9),
        "{d:?}"
    );
    let e = script::parse(SOURCE).expect("读得懂");
    let caps = e
        .head
        .form
        .iter()
        .find(|c| c.key == "caps")
        .expect("用量上限那一格");
    assert_eq!(caps.windows, ["5h", "7d", "30d"]);
}

/// 照生产同一条路从一份读数拼出号（读数 ⇒ 事实 `facts::fact_of` ⇒ `Acct::of_fact`）：Claude 的订阅号，此刻 ＝ `T`。
fn from_reading(id: &str, windows: Vec<crate::agents::QuotaWindow>) -> Acct {
    use crate::accounts::quota::facts::{fact_of, Kind, Measured};
    let r = crate::agents::QuotaReading {
        status: None,
        refused: false,
        limiting: None,
        resets_at: None,
        windows,
        overage: None,
    };
    let o = crate::accounts::quota::ledger::Observed {
        agent: "claude-code".into(),
        account: id.into(),
        seen_at: T,
        reading: r,
        windows_seen: Default::default(),
        trend: Default::default(),
        per_pct: Default::default(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    };
    let f = fact_of(
        id,
        Some(&o),
        Kind::Sub,
        crate::accounts::quota::show::LoginState::Ok,
        None,
        T,
        &crate::agents::claudecode::quota::key_of,
        &Measured {
            rate: &|_| None,
            per_pct: &|_| None,
            load: &|_| None,
        },
        &|t| t.to_string(),
    );
    Acct::of_fact("", &f)
}

fn qwin(name: &str, used: f64, resets_at: Option<u64>) -> crate::agents::QuotaWindow {
    crate::agents::QuotaWindow {
        name: name.into(),
        used: Some(used),
        resets_at,
        warned_at: None,
    }
}

/// ★ 照说明「没开窗的 · 周上限卡着的放后面」：在用的 A 到上限，B 5 小时窗开着没满 · C 5 小时窗没开 · D 读数里只剩周窗
/// （5 小时窗此刻没开，周窗用了 9%、三天后重置）⇒ 先 B；没有 B ⇒ C（没开窗的在周窗号前面）；只剩 D 能用 ⇒ D。
/// 号从读数拼（读数 ⇒ 事实 ⇒ 号），跟生产同一条路。
#[test]
fn the_editor_puts_an_account_with_only_its_week_read_last() {
    let s =
        json!({"accounts": [{"id": "A"}, {"id": "D"}, {"id": "C"}, {"id": "B"}], "smart": true});
    let a = from_reading("A", vec![qwin("five_hour", 0.95, Some(T + 2 * 3600))]);
    let b = from_reading("B", vec![qwin("five_hour", 0.30, Some(T + 2 * 3600))]);
    let c = from_reading("C", vec![qwin("five_hour", 0.0, None)]);
    // D 的 5 小时窗近 7 天开过、此刻过了重置（没开）；周窗开着。
    let d = from_reading(
        "D",
        vec![
            qwin("five_hour", 0.5, Some(T - 3_600)),
            qwin("seven_day", 0.09, Some(T + 3 * 86_400)),
        ],
    );
    let full = from_reading("C", vec![qwin("five_hour", 0.95, Some(T + 3600))]);
    let all = [a.clone(), b, c.clone(), d.clone()];
    assert_eq!(used(&run(&s, "A", None, &all)), "B");
    let r = run(&s, "A", None, &[a.clone(), c, d.clone()]);
    assert_eq!(used(&r), "C", "没开窗的在只读到周窗的号前面：{r:?}");
    let r = run(&s, "A", None, &[a, full, d]);
    assert_eq!(used(&r), "D", "{r:?}");
}

/// ★ 重写一份旧写法的策略：说明与代码换成编辑器此刻那一份，头里的设置值 · 时区原样留，声明换成此刻的；
/// 重写前读不进（旧的 ctx 写法），重写后读得懂、认得是编辑器那一份。头读不懂 ⇒ 照实拒。
#[test]
fn rewriting_keeps_the_settings_and_takes_the_editor_code() {
    let mut head = script::parse(SOURCE).expect("读得懂").head;
    head.settings = json!({
        "accounts": [{"start": true}, {"id": "lab", "caps": {"5h": [{"from": 0, "to": 1440, "v": 0}]}}],
        "smart": false
    });
    head.tz = Some("Asia/Shanghai".into());
    let json = serde_json::to_string_pretty(&head).expect("头");
    let old = format!(
        "// 旧的说明\n\n/*--- rotation\n{json}\n---*/\nfn decide(ctx) {{\n  let u = ctx.accounts[0].used.w5h;\n  #{{ order: [] }}\n}}\n"
    );
    let e = script::parse(&old).err().expect("旧写法读不进");
    assert_eq!(e.why, crate::accounts::rotation::strategy::FailWhy::OldCtx);
    let new = rewrite(&old).expect("重写得了");
    let f = script::parse(&new).expect("重写后读得懂");
    assert!(made_by(&f), "认得是编辑器那一份");
    assert_eq!(f.head.settings, head.settings, "设置值原样留");
    assert_eq!(f.head.tz.as_deref(), Some("Asia/Shanghai"));
    assert_eq!(
        f.about,
        script::parse(SOURCE).expect("读").about,
        "说明换成编辑器的"
    );
    assert!(
        matches!(
            rewrite("fn decide(ctx) { #{ order: [] } }"),
            Err(Unfit::Head(_))
        ),
        "没有头 ⇒ 拒"
    );
    // 号那一行多一格编辑器没有的 ⇒ 拒，交出是哪一格、哪一种，与留下的设置。
    let mut odd = head.clone();
    odd.settings = json!({"accounts": [{"start": true}, {"id": "lab", "turns": 2}]});
    let odd = script::with_head(&old, &odd).expect("换头");
    match rewrite(&odd) {
        Err(Unfit::Cell { bad, settings }) => {
            assert_eq!(bad.cell, "accounts[1].turns");
            assert_eq!(bad.code, "unknown");
            assert_eq!((bad.row(), bad.key()), (Some(1), Some("turns")));
            assert_eq!(bad.row_id(&settings), Some("lab"));
        }
        other => panic!("该拒在 turns 那一格：{other:?}"),
    }
}

/// `form::Bad` 说得出落在号列表第几行、哪一格的键、那一行的号名。
#[test]
fn a_bad_cell_says_its_row_and_key() {
    use super::super::form::Bad;
    let s = json!({"accounts": [{"start": true}, {"id": "lab"}]});
    let b = |cell: &str| Bad {
        cell: cell.into(),
        code: "type",
    };
    let at = |cell: &str| {
        let x = b(cell);
        (
            x.row(),
            x.key().map(str::to_string),
            x.row_id(&s).map(str::to_string),
        )
    };
    assert_eq!(
        at("accounts[1].caps.5h[0]"),
        (Some(1), Some("caps".into()), Some("lab".into()))
    );
    assert_eq!(at("accounts[0].in"), (Some(0), Some("in".into()), None));
    assert_eq!(at("accounts[3]"), (Some(3), None, None));
    assert_eq!(at("accounts"), (None, None, None));
    assert_eq!(at("caps.5h[1]"), (None, Some("caps".into()), None));
    assert_eq!(at("smart"), (None, Some("smart".into()), None));
    assert_eq!(at(""), (None, None, None));
}

#[test]
fn force_in_takes_over_by_the_list() {
    let s = settings(&[("B.in", json!("force")), ("C.in", json!("force"))]);
    let f = [acct("A", 10.0), acct("B", 20.0), acct("C", 20.0)];
    assert_eq!(
        used(&run(&s, "A", None, &f)),
        "B",
        "在用默认切入的号 ⇒ 换到强制切入的"
    );
    assert_eq!(
        used(&run(&s, "C", None, &f)),
        "B",
        "两个强制切入的 ⇒ 号牌靠前的有额度就切回"
    );
}

#[test]
fn delay_in_waits_for_the_rest_to_run_out() {
    let s = settings(&[("B.in", json!("delay"))]);
    assert_eq!(
        used(&run(
            &s,
            "A",
            None,
            &[acct("A", 95.0), acct("B", 0.0), acct("C", 20.0)]
        )),
        "C"
    );
    let d = run(
        &s,
        "A",
        None,
        &[acct("A", 95.0), acct("B", 0.0), acct("C", 95.0)],
    );
    assert_eq!(used(&d), "B", "其余都用完 ⇒ 切到它");
    // 会话从它开、其余有额度 ⇒ 换走；其余都用完才切进来的 ⇒ 留着（切出是默认）。
    let f = [acct("A", 20.0), acct("B", 0.0), acct("C", 95.0)];
    assert_eq!(used(&run(&s, "B", None, &f)), "A");
    let memo = d.memo.clone();
    assert_eq!(used(&run(&s, "B", memo, &f)), "B");
    // 延迟 30 分钟：20 分钟后 A 重置 ⇒ 停到那时；40 分钟后才重置 ⇒ 马上切入。
    let s = settings(&[("B.in", json!("delay")), ("B.wait", json!(30))]);
    let soon = [
        resets_in(acct("A", 95.0), 20),
        acct("B", 0.0),
        acct("C", 95.0),
    ];
    assert!(
        matches!(run(&s, "A", None, &soon).seats[0].pick, Pick::Hold { until: Some(t), .. } if t == T + 20 * MIN)
    );
    let late = [
        resets_in(acct("A", 95.0), 40),
        acct("B", 0.0),
        acct("C", 95.0),
    ];
    assert_eq!(used(&run(&s, "A", None, &late)), "B");
}

#[test]
fn force_out_leaves_once_the_rest_have_enough() {
    let base = [("B.in", json!("delay")), ("B.out", json!("force"))];
    let memo = Some(json!({"late": "B"}));
    let f = [acct("A", 20.0), acct("B", 0.0), acct("C", 95.0)];
    // 没设条件 ⇒ 其余合计 400 才走：A 只剩 70 ⇒ 留着。
    assert_eq!(used(&run(&settings(&base), "B", memo.clone(), &f)), "B");
    let mut any = base.to_vec();
    any.push(("B.outTotal", Value::Null));
    assert_eq!(
        used(&run(&settings(&any), "B", memo.clone(), &f)),
        "A",
        "一有额度 ⇒ 换走"
    );
    // 默认切入的号强制切出：其余合计到 50 ⇒ 换走，排到其余号后面。
    let s = settings(&[("A.out", json!("force")), ("A.outTotal", json!(50))]);
    let d = run(
        &s,
        "A",
        None,
        &[acct("A", 0.0), acct("B", 20.0), acct("C", 95.0)],
    );
    assert_eq!(used(&d), "B");
    assert_eq!(d.seats[0].order, ["B", "A"]);
}

/// ★ 一窗设了分段、此刻落在空档 ⇒ 取声明里的默认 90，不顺着去取 5 小时窗的上限（没设的长窗才同 5 小时）：
/// A 的 5 小时全天 80、7 天只在 00:00–10:00 设 50；此刻 15:00，7 天用了 85 ⇒ 还没到 90，照旧用 A。
#[test]
fn a_window_in_a_gap_of_its_segments_takes_the_declared_default() {
    let s = settings(&[(
        "A.caps",
        json!({"5h": [{"from": 0, "to": 1440, "v": 80}], "7d": [{"from": 0, "to": 600, "v": 50}]}),
    )]);
    let mut a = acct("A", 10.0);
    a.w("7d").used = 85.0;
    assert_eq!(
        used(&run(&s, "A", None, &[a, acct("B", 10.0), acct("C", 10.0)])),
        "A"
    );
}

#[test]
fn a_zero_segment_stops_it_and_wakes_at_the_edge() {
    // A 在 14:00–16:00 是 0%：此刻用不了，16:00 那一刻再来问。
    let s = settings(&[(
        "A.caps",
        json!({"5h": [{"from": 0, "to": 840, "v": 90}, {"from": 840, "to": 960, "v": 0}, {"from": 960, "to": 1440, "v": 90}]}),
    )]);
    let d = run(
        &s,
        "A",
        None,
        &[acct("A", 10.0), acct("B", 10.0), acct("C", 10.0)],
    );
    assert_eq!(used(&d), "B");
    assert_eq!(d.tn, Some(DAY + 16 * 3600));
}

// ───────────── 情形表 ─────────────

/// 新建模板的情形：设置 · 号（只有 5 小时窗，1% ≈ 1 万）· 池里的会话 ＋ 每条会话该分到的号与码。
const CASES: &str = include_str!("editor_smart_cases.json");

fn cases() -> Vec<Value> {
    serde_json::from_str(CASES).expect("情形表读得懂")
}

/// 情形表里的一个号：`used` · `resetsIn`（分）· `refused`（被拒到明天）。
fn case_acct(a: &Value) -> Acct {
    let id = a["id"].as_str().expect("号名");
    let mut x = acct(id, a["used"].as_f64().expect("用量"));
    let w = x.w("5h");
    w.resets = a["resetsIn"].as_u64().map(|m| T + m * MIN);
    w.per_pct = Some(10_000);
    w.state = crate::accounts::rotation::rules::WinState::Open;
    w.away = Some(0.0);
    if a["refused"] == json!(true) {
        x.refused_until = Some(T + 86_400);
    }
    x
}

fn case_member(s: &Value) -> Member {
    let current = s["current"].as_str().expect("在用的号");
    Member {
        sid: s["sid"].as_str().expect("sid").into(),
        start: current.into(),
        current: current.into(),
        since: T - 30 * MIN,
        off: s["off"]
            .as_array()
            .map(|o| {
                o.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        me: Me {
            pace: s["pace"].as_f64(),
            context: s["context"].as_u64(),
            write_extra: Some(1.9),
            ttl: Some(3600),
            ..Me::default()
        },
        ..Member::default()
    }
}

fn case_pool(c: &Value) -> Pool {
    Pool {
        accounts: c["accounts"]
            .as_array()
            .expect("号")
            .iter()
            .map(case_acct)
            .collect(),
        members: c["sessions"]
            .as_array()
            .expect("会话")
            .iter()
            .map(case_member)
            .collect(),
        settings: c["settings"].clone(),
        now: T,
        clock: ((T % 86_400) / 60) as u16,
        ..Pool::default()
    }
}

/// ★ 情形表逐条：照新建模板判一次，每条会话分到的号与理由的码照表。
#[test]
fn the_template_follows_the_case_table() {
    let mut wrong = Vec::new();
    for c in cases() {
        let d = turn(&case_pool(&c), ed());
        assert!(
            d.strategy_error.is_none(),
            "{}：编辑器的代码跑出错：{d:?}",
            c["case"]
        );
        for (sid, want) in c["expect"].as_object().expect("expect") {
            let seat = d
                .seats
                .iter()
                .find(|s| s.sid == *sid)
                .expect("每条会话一个座");
            let to = match &seat.pick {
                Pick::Use(a) => a.clone(),
                Pick::Hold { .. } => "(停发)".into(),
            };
            let code = seat
                .why
                .as_ref()
                .and_then(|w| w["code"].as_str())
                .unwrap_or("")
                .to_string();
            if (to.as_str(), code.as_str())
                != (want[0].as_str().unwrap(), want[1].as_str().unwrap())
            {
                wrong.push(format!("{} · {sid}：得 {to} {code}，该 {want}", c["case"]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// 一百个号 · 十条会话（都量得到用速、智能切换开）装得下沙箱的操作数预算，判得出来。
/// 量的是操作数（同样的输入停在同一处），不带墙钟兜底调：机器忙不忙不改结论。
#[test]
fn many_accounts_judge_within_the_limit() {
    let accounts: Vec<Acct> = (0..100)
        .map(|i| {
            case_acct(&json!({"id": format!("a{i}"), "used": (i * 7) % 90, "resetsIn": 20 + (i * 13) % 280}))
        })
        .collect();
    let members: Vec<Member> = (0..10)
        .map(|i| {
            case_member(&json!({"sid": format!("s{i}"), "current": format!("a{}", i * 3), "pace": 2000 + i * 500, "context": 50_000}))
        })
        .collect();
    let rows: Vec<Value> = (0..100).map(|i| json!({"id": format!("a{i}")})).collect();
    let pool = Pool {
        accounts,
        members,
        settings: json!({"accounts": rows, "smart": true}),
        now: T,
        clock: ((T % 86_400) / 60) as u16,
        ..Pool::default()
    };
    let code = script::parse(SOURCE).expect("读得懂").code;
    // 在不按墙钟掐的沙箱上调：上限只有这一判的操作数（照成员数）· 深度 · 大小。
    let (v, _) = crate::accounts::rotation::strategy::call_in(
        test_engine(),
        &code.ast,
        "decide",
        (code::pool_dynamic(&pool),),
        crate::accounts::rotation::strategy::budget(pool.members.len()),
    );
    assert!(v.as_ref().is_ok_and(|d| d.is_map()), "{v:?}");
}

/// 每条会话交给策略时带 `caps`：池里每个号此刻每一窗的上限，分段只核心读这一次（号那一行另设的 → 总体的；`{start: true}`
/// 那一行指这条会话开会话的号；此刻落空的窗不列）。设置里没设上限 ⇒ 空。
#[test]
fn each_session_carries_the_caps_read_from_the_settings() {
    let caps_of = |settings: Value| {
        let pool = Pool {
            accounts: vec![acct("A", 10.0), acct("B", 10.0)],
            members: vec![case_member(&json!({"sid": "s", "current": "A"}))],
            settings,
            now: T,
            clock: 900, // 15:00
            ..Pool::default()
        };
        let p: Value =
            rhai::serde::from_dynamic(&code::pool_dynamic(&pool)).expect("交给策略的整池");
        p["sessions"][0]["caps"].clone()
    };
    let caps = caps_of(json!({
        "caps": {"5h": [{"from": 0, "to": 840, "v": 80}, {"from": 840, "to": 960, "v": 0}]},
        "accounts": [{"start": true, "caps": {"7d": [{"from": 0, "to": 1440, "v": 70}]}}, {"id": "B"}],
    }));
    assert_eq!(
        caps,
        json!({"A": {"5h": 0.0, "7d": 70.0}, "B": {"5h": 0.0}})
    );
    assert_eq!(
        caps_of(json!({"accounts": [{"id": "A"}, {"id": "B"}]})),
        json!({})
    );
}

/// 一个按量号（没有窗，恒有额度）。
fn metered(id: &str) -> Acct {
    Acct {
        agent: String::new(),
        id: id.into(),
        api: true,
        windows: Default::default(),
        refused_until: None,
        barred: None,
        read_at: None,
        past: Default::default(),
    }
}

/// 一条会话这一判的理由那一句（策略自己写的 `#{code: "text", text}`）。
fn why_text(d: &Decision) -> Option<&str> {
    d.seats[0]
        .why
        .as_ref()
        .and_then(|w| w.get("text"))
        .and_then(Value::as_str)
}

/// ★ 按量号切入 · 切出没设 ⇒ 当兜底：订阅号有额度不选它；订阅号都用不了（连延迟切入的）才用它；
/// 用着它时有订阅号恢复 ⇒ 换回、理由「按量计费」；先后里没有它时号上写为什么。
#[test]
fn a_metered_account_is_the_last_resort_and_is_left_once_a_subscription_is_back() {
    let s = settings(&[]);
    // 订阅号 A 满、B 有额度 ⇒ B，不是按量号 C。
    let d = run(
        &s,
        "A",
        None,
        &[acct("A", 95.0), acct("B", 20.0), metered("C")],
    );
    assert_eq!(used(&d), "B");
    assert_eq!(
        d.note
            .get("C")
            .and_then(|v| v.get("text"))
            .and_then(Value::as_str),
        Some("按量计费，其余账号用完才用")
    );
    // 延迟切入的订阅号也排在按量号前面。
    let late = settings(&[("B.in", json!("delay"))]);
    assert_eq!(
        used(&run(
            &late,
            "A",
            None,
            &[acct("A", 95.0), acct("B", 0.0), metered("C")]
        )),
        "B"
    );
    // 订阅号都用满 ⇒ 用按量号。
    assert_eq!(
        used(&run(
            &s,
            "A",
            None,
            &[acct("A", 95.0), acct("B", 95.0), metered("C")]
        )),
        "C"
    );
    // 在用按量号、A 恢复了 ⇒ 换回 A，理由「按量计费」。
    let d = run(
        &s,
        "C",
        None,
        &[acct("A", 10.0), acct("B", 95.0), metered("C")],
    );
    assert_eq!(used(&d), "A");
    assert_eq!(why_text(&d), Some("按量计费"));
}

/// 用户给按量号明设了切入 ⇒ 照设的（强制切入 ⇒ 有额度就切到它）。
#[test]
fn a_metered_account_set_by_hand_follows_its_setting() {
    let s = settings(&[("C.in", json!("force"))]);
    assert_eq!(
        used(&run(
            &s,
            "A",
            None,
            &[acct("A", 10.0), acct("B", 20.0), metered("C")]
        )),
        "C"
    );
}

/// 兜底的按量号不算进强制切出的「其余号余量合计」：A 强制切出、一有额度就走，其余只有按量号能用 ⇒ 照旧用 A（不会因按量号恒有额度把 A 换走、又不让按量号进先后，落得无号可用）。
#[test]
fn a_fallback_metered_account_does_not_count_toward_force_out() {
    let s = settings(&[("A.out", json!("force")), ("A.outTotal", Value::Null)]);
    assert_eq!(
        used(&run(
            &s,
            "A",
            None,
            &[acct("A", 10.0), acct("B", 95.0), metered("C")]
        )),
        "A"
    );
}
