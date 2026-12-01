//! 分号（`lib::room` · `lib::demand` · `lib::share`）：谁留（同号合起来装不下 ⇒ 重写最省的先走）、被迫换的与新来的照用速从大到小摊到装得下的号上，码与数。
//! 池子照判那一口的样子拼（[`code::pool_dynamic`]），积木只收策略交进来的输入。

use super::*;
use crate::accounts::rotation::rules::decide::Me;
use crate::accounts::rotation::rules::{code, Acct, Member, Pool, WinState};
use rhai::{Array, Dynamic, Map};

/// 一天的整点起算（UTC），此刻 ＝ 当天 10:00。
const DAY: u64 = 1_800_000_000 / 86_400 * 86_400;
const NOW: u64 = DAY + 10 * 3600;
const MIN: u64 = 60;
/// 1% ≈ 1 万。
const TPP: u64 = 10_000;

/// 只有 5 小时窗的号：用了 `used`、`reset_in` 分钟后重置（开着），1% ≈ 1 万。
fn acct(id: &str, used: f64, reset_in: u64) -> Acct {
    let mut a = Acct {
        agent: String::new(),
        id: id.into(),
        api: false,
        windows: Default::default(),
        refused_until: None,
        barred: None,
        read_at: Some(NOW),
        past: Default::default(),
    };
    let w = a.w("5h");
    w.used = used;
    w.resets = Some(NOW + reset_in * MIN);
    w.per_pct = Some(TPP);
    w.state = WinState::Open;
    a
}

/// 一条会话：在用 `current`，用速 `pace`（token / 分；空 ⇒ 量不到）。
fn sess(sid: &str, current: &str, pace: Option<f64>) -> Member {
    Member {
        sid: sid.into(),
        start: current.into(),
        current: current.into(),
        since: NOW - 30 * MIN,
        me: Me {
            pace,
            ..Me::default()
        },
        ..Member::default()
    }
}

fn pool(accounts: Vec<Acct>, members: Vec<Member>) -> Map {
    let p = Pool {
        agent: String::new(),
        accounts,
        members,
        settings: serde_json::json!({}),
        memo: None,
        now: NOW,
        clock: 600,
    };
    code::pool_dynamic(&p).cast::<Map>()
}

fn want(ids: &[&str]) -> Array {
    ids.iter().map(|i| Dynamic::from(i.to_string())).collect()
}

/// 每号此刻上限都是 100。
fn caps100() -> Map {
    Map::new()
}

fn num(d: &Dynamic) -> Option<f64> {
    d.as_float()
        .ok()
        .or_else(|| d.as_int().ok().map(|i| i as f64))
}

/// 一条会话分到的：`order` 头一个 · 码 · 整份 `order`。
fn seat(out: &Map, sid: &str) -> (String, String, Vec<String>) {
    let s = out
        .get(sid)
        .unwrap_or_else(|| panic!("{sid} 没交：{out:?}"))
        .clone()
        .cast::<Map>();
    let order: Vec<String> = s["order"]
        .clone()
        .cast::<Array>()
        .into_iter()
        .map(|x| x.into_string().unwrap_or_default())
        .collect();
    let code = s["why"].clone().cast::<Map>()["code"]
        .clone()
        .into_string()
        .unwrap_or_default();
    (order.first().cloned().unwrap_or_default(), code, order)
}

fn split(p: &Map, w: &[&str], caps: &Map) -> Map {
    share(p, &want(w), caps, &Dynamic::UNIT).unwrap_or_else(|e| panic!("分得出来：{e}"))
}

/// 4 条各留着、第 5 条加进来（还没在哪个号上）⇒ 只放它，码 `new`；那 4 条都 `stay`。
#[test]
fn a_newcomer_is_placed_and_the_rest_stay() {
    let mut ms: Vec<Member> = (0..4)
        .map(|i| {
            sess(
                &format!("s{i}"),
                if i < 2 { "a" } else { "b" },
                Some(1000.0),
            )
        })
        .collect();
    ms.push(sess("s4", "", Some(1000.0)));
    let p = pool(vec![acct("a", 20.0, 200), acct("b", 30.0, 150)], ms);
    let out = split(&p, &["a", "b"], &caps100());
    for i in 0..4 {
        assert_eq!(seat(&out, &format!("s{i}")).1, "stay", "{out:?}");
    }
    let (to, code, _) = seat(&out, "s4");
    assert_eq!((to.as_str(), code.as_str()), ("a", "new"), "{out:?}");
}

/// ★ a 被拒、上面 3 条到作废各要 50 万 · 30 万 · 20 万；b · c · d 各吃得下 60 万，`want` ＝ b c d ⇒ b · c · d：
/// 放一条扣掉那个号的余量（30 万 b 剩 10 万装不下）、装得下的号里先放上面会话少的（20 万 c 装得下、d 一条都没有 ⇒ d），
/// 码都是 `forced`，`order` 头一个是分到的号、其后照 `want`。
#[test]
fn forced_moves_spread_over_the_accounts_that_still_fit() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![
            a,
            acct("b", 40.0, 100),
            acct("c", 40.0, 100),
            acct("d", 40.0, 100),
        ],
        vec![
            sess("x", "a", Some(5000.0)),
            sess("y", "a", Some(3000.0)),
            sess("z", "a", Some(2000.0)),
        ],
    );
    let out = split(&p, &["b", "c", "d"], &caps100());
    let got: Vec<(String, String)> = ["x", "y", "z"]
        .iter()
        .map(|s| {
            let (to, code, _) = seat(&out, s);
            (to, code)
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("b".to_string(), "forced".to_string()),
            ("c".to_string(), "forced".to_string()),
            ("d".to_string(), "forced".to_string())
        ],
        "{out:?}"
    );
    assert_eq!(seat(&out, "y").2, vec!["c", "b", "d"], "{out:?}");
}

/// b · c · d 都装不下 ⇒ 放剩得最多的那个，码 `no_room`。
#[test]
fn when_nothing_fits_it_goes_where_most_is_left() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![
            a,
            acct("b", 80.0, 100),
            acct("c", 70.0, 100),
            acct("d", 90.0, 100),
        ],
        vec![sess("x", "a", Some(5000.0))],
    );
    let (to, code, _) = seat(&split(&p, &["b", "c", "d"], &caps100()), "x");
    assert_eq!((to.as_str(), code.as_str()), ("c", "no_room"));
}

/// 在用的号到了 `caps` · 发不出去 · 被这条会话先不用 ⇒ 各换走一条，码 `forced`；同一个号此刻没碍着的那条留着。
#[test]
fn caps_unsendable_and_off_each_force_a_move() {
    let mut full = acct("full", 0.0, 100);
    full.w("5h").used = 100.0;
    let mut off = sess("o", "b", Some(1000.0));
    off.off = vec!["b".into()];
    let p = pool(
        vec![
            acct("a", 85.0, 100),
            acct("b", 10.0, 100),
            full,
            acct("e", 0.0, 200),
        ],
        vec![
            sess("c", "a", Some(1000.0)),
            sess("u", "full", Some(1000.0)),
            off,
            sess("k", "b", Some(1000.0)),
        ],
    );
    let mut caps = Map::new();
    let mut a_caps = Map::new();
    a_caps.insert("5h".into(), Dynamic::from(80.0));
    caps.insert("a".into(), Dynamic::from(a_caps));
    let out = split(&p, &["a", "b", "full", "e"], &caps);
    for sid in ["c", "u", "o"] {
        let (to, code, _) = seat(&out, sid);
        assert_eq!(code, "forced", "{sid}：{out:?}");
        assert!(to == "e" || to == "b", "{sid} → {to}：{out:?}");
    }
    assert_ne!(seat(&out, "o").0, "b", "先不用的号不分给它：{out:?}");
    assert_eq!(seat(&out, "k").1, "stay", "{out:?}");
}

/// `room`：`away` 每分钟 0.5 点、离作废 60 分、1% ≈ 1 万 ⇒ 扣掉 30 万；没开窗的号按一个窗长算（满额、作废在一个窗长之后）。
#[test]
fn room_takes_off_what_the_rest_of_the_world_will_use() {
    let mut a = acct("a", 40.0, 60);
    a.w("5h").away = Some(0.5);
    let mut idle = acct("idle", 0.0, 0);
    {
        let w = idle.w("5h");
        w.resets = None;
        w.state = WinState::Closed;
        w.away = Some(0.1);
    }
    let p = pool(vec![a, idle], vec![]);
    let r = |id: &str| num(&room(&p, id, &caps100())).unwrap_or(f64::NAN);
    assert!((r("a") - (60.0 * 1e4 - 30e4)).abs() < 1e-6, "{}", r("a"));
    assert!(
        (r("idle") - (100.0 * 1e4 - 0.1 * 300.0 * 1e4)).abs() < 1e-6,
        "{}",
        r("idle")
    );
}

/// 说不清的号（`known: false`）`room` 是空。
#[test]
fn room_of_an_unknown_account_is_empty() {
    let mut x = acct("x", 0.0, 60);
    x.windows.clear();
    let p = pool(vec![x], vec![]);
    assert!(room(&p, "x", &caps100()).is_unit());
}

/// 号 5 分钟前刚重置、用量 2%、`caps` 100、上面两条合起来到作废装得下 ⇒ 都 `stay`。
#[test]
fn a_freshly_reset_account_keeps_its_sessions() {
    let p = pool(
        vec![acct("a", 2.0, 295), acct("b", 0.0, 30)],
        vec![sess("x", "a", Some(1000.0)), sess("y", "a", Some(1500.0))],
    );
    let out = split(&p, &["b", "a"], &caps100());
    assert_eq!(seat(&out, "x").1, "stay");
    assert_eq!(seat(&out, "y").1, "stay");
    assert_eq!(
        seat(&out, "x").2,
        vec!["a", "b"],
        "留着的 order 头一个是在用的号"
    );
}

// ───────────── 第 1 步：留也核装不装得下 ─────────────

/// 一条会话：上下文 `context`，在在用的号上有活着的缓存（`live`）或没有。
fn sess_ctx(sid: &str, current: &str, pace: f64, context: u64, live: bool) -> Member {
    let mut m = sess(sid, current, Some(pace));
    m.me.context = Some(context);
    m.me.write_extra = Some(1.9);
    m.me.ttl = Some(3600);
    if live {
        m.me.cached = vec![crate::accounts::rotation::rules::decide::PromptCache {
            account: current.into(),
            until: NOW + 30 * MIN,
            tokens: context,
        }];
    }
    m
}

/// ★ a 上留着三条（到作废各要 20 万），a 只吃得下 40 万 ⇒ 重写最省的那条先走（y 在 a 上没活缓存），走到装得下为止；
/// 走的码 `forced`、放到装得下的号上，余下两条 `stay`。a 只吃得下 20 万 ⇒ 再走次省的（z 上下文 10 万），只剩 x。
#[test]
fn stayers_that_together_do_not_fit_send_the_cheapest_rewrite_away() {
    let three = || {
        vec![
            sess_ctx("x", "a", 2000.0, 500_000, true),
            sess_ctx("y", "a", 2000.0, 800_000, false),
            sess_ctx("z", "a", 2000.0, 100_000, true),
        ]
    };
    let roomy = || vec![acct("b", 0.0, 200), acct("c", 0.0, 200)];
    let mut accts = vec![acct("a", 60.0, 100)];
    accts.extend(roomy());
    let out = split(&pool(accts, three()), &["a", "b", "c"], &caps100());
    assert_eq!(seat(&out, "x").1, "stay", "{out:?}");
    assert_eq!(seat(&out, "z").1, "stay", "{out:?}");
    let (to, code, _) = seat(&out, "y");
    assert_eq!((to.as_str(), code.as_str()), ("b", "forced"), "{out:?}");

    let mut accts = vec![acct("a", 80.0, 100)];
    accts.extend(roomy());
    let out = split(&pool(accts, three()), &["a", "b", "c"], &caps100());
    assert_eq!(seat(&out, "x").1, "stay", "{out:?}");
    for sid in ["y", "z"] {
        let (to, code, _) = seat(&out, sid);
        assert_eq!(code, "forced", "{sid}：{out:?}");
        assert_ne!(to, "a", "{sid}：{out:?}");
    }
    assert_ne!(
        seat(&out, "y").0,
        seat(&out, "z").0,
        "走的两条摊开：{out:?}"
    );
}

/// 号上只留着一条、到作废装不下 ⇒ 照旧留着（迟早要换，现在换不省）。
#[test]
fn a_lone_stayer_that_does_not_fit_stays() {
    let p = pool(
        vec![acct("a", 90.0, 100), acct("b", 0.0, 200)],
        vec![sess_ctx("x", "a", 5000.0, 100_000, true)],
    );
    assert_eq!(seat(&split(&p, &["a", "b"], &caps100()), "x").1, "stay");
}

/// ★ 窗口重置后没开窗的号也照这条核：a 没开窗（开了就是一整份、一个窗长后作废），三条各要 45 万、合起来 135 万 ＞ 100 万
/// ⇒ 走一条，不等撞上限才一起被迫换。
#[test]
fn a_reopened_window_is_checked_too() {
    let mut a = acct("a", 0.0, 0);
    {
        let w = a.w("5h");
        w.resets = None;
        w.state = WinState::Closed;
    }
    let ms = (0..3)
        .map(|i| sess_ctx(&format!("s{i}"), "a", 1500.0, 50_000, true))
        .collect();
    let out = split(
        &pool(vec![a, acct("b", 0.0, 100)], ms),
        &["a", "b"],
        &caps100(),
    );
    let gone = (0..3)
        .filter(|i| seat(&out, &format!("s{i}")).1 == "forced")
        .count();
    assert_eq!(gone, 1, "{out:?}");
}

/// 要走的那条别处都装不下 ⇒ 留着（换过去照样装不下，白多一次重写）。
#[test]
fn a_stayer_with_nowhere_that_fits_stays() {
    let p = pool(
        vec![acct("a", 50.0, 100), acct("b", 99.0, 100)],
        vec![
            sess_ctx("x", "a", 3000.0, 100_000, true),
            sess_ctx("y", "a", 3000.0, 100_000, false),
        ],
    );
    let out = split(&p, &["a", "b"], &caps100());
    assert_eq!(seat(&out, "x").1, "stay", "{out:?}");
    assert_eq!(seat(&out, "y").1, "stay", "{out:?}");
}

/// 请走的那几条放出去之前，它们那一份照旧记在原来那个号上：a 吃得下 37 万，留着 x 30 万 · y2 8 万 · y1 5 万 ⇒ 请走 y1 · y2；
/// y2 放到 b，y1 别处装不下、照留在 a；被迫换的 w（6 万，比 y1 先放）不能把 y1 那一份当空位占了 ⇒ 码 `no_room`，不是装得下的 `forced`。
#[test]
fn a_crowded_out_share_stays_booked_until_it_is_placed_elsewhere() {
    let mut r = acct("r", 0.0, 100);
    r.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![acct("a", 63.0, 100), acct("b", 91.0, 100), r],
        vec![
            sess_ctx("x", "a", 3000.0, 1_000_000, true),
            sess_ctx("y2", "a", 800.0, 10_000, true),
            sess_ctx("y1", "a", 500.0, 10_000, false),
            sess_ctx("w", "r", 600.0, 10_000, true),
        ],
    );
    let out = split(&p, &["a", "b"], &caps100());
    assert_eq!(seat(&out, "y2").0, "b", "{out:?}");
    assert_eq!(seat(&out, "y1").1, "stay", "{out:?}");
    assert_eq!(seat(&out, "w").1, "no_room", "{out:?}");
}

/// `demand`：用速 × 分钟；量不到 ⇒ 池里已知用速的中位数；全池都量不到 ⇒ 空。
#[test]
fn demand_falls_back_to_the_pool_median() {
    let p = pool(
        vec![acct("a", 0.0, 100)],
        vec![
            sess("x", "a", Some(1000.0)),
            sess("y", "a", Some(3000.0)),
            sess("z", "a", None),
        ],
    );
    let d = |sid: &str| num(&demand(&p, sid, (NOW + 30 * MIN) as i64)).unwrap_or(f64::NAN);
    assert_eq!(d("x"), 30_000.0);
    assert_eq!(d("z"), 2000.0 * 30.0);
    let none = pool(vec![acct("a", 0.0, 100)], vec![sess("z", "a", None)]);
    assert!(demand(&none, "z", (NOW + 30 * MIN) as i64).is_unit());
}

/// 全池都量不到用速 ⇒ 被迫换的照各号 `room` 的比例摊人数（b 吃得下 c 的 3 倍 ⇒ 4 条里 3 条去 b）；说不清的号排在后面、不进分母。
#[test]
fn unmeasured_sessions_are_spread_by_room() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let mut u = acct("u", 0.0, 100);
    u.windows.clear();
    let ms = (0..4).map(|i| sess(&format!("s{i}"), "a", None)).collect();
    let p = pool(vec![a, u, acct("b", 25.0, 100), acct("c", 75.0, 100)], ms);
    let out = split(&p, &["u", "c", "b"], &caps100());
    let on_b = (0..4)
        .filter(|i| seat(&out, &format!("s{i}")).0 == "b")
        .count();
    let on_u = (0..4)
        .filter(|i| seat(&out, &format!("s{i}")).0 == "u")
        .count();
    assert_eq!((on_b, on_u), (3, 0), "{out:?}");
}

/// 量不到用速的照 `room` 比例摊人数，摊的时候照 `want` 的先后：一条量不到的被迫换 ⇒ `want` 里第一个还没摊满的
/// （b 剩 10 点、c 剩 90 点：一条的份 b 0.1 · c 0.9 都没满 ⇒ 照 `want` 先 b）。
#[test]
fn an_unmeasured_mover_follows_want_while_its_share_is_not_full() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![a, acct("b", 90.0, 100), acct("c", 10.0, 100)],
        vec![sess("x", "a", None)],
    );
    assert_eq!(seat(&split(&p, &["a", "b", "c"], &caps100()), "x").0, "b");
}

/// 单成员 ⇒ `want` 里第一个装得下的（a 发不出去；b 装不下这一条到它作废要用的，c 装得下）。
#[test]
fn a_lone_session_takes_the_first_that_fits() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![a, acct("b", 95.0, 100), acct("c", 50.0, 100)],
        vec![sess("x", "a", Some(1000.0))],
    );
    let (to, code, order) = seat(&split(&p, &["a", "b", "c"], &caps100()), "x");
    assert_eq!((to.as_str(), code.as_str()), ("c", "forced"));
    assert_eq!(order, vec!["c", "a", "b"]);
}

/// 只有 5 小时窗、窗没在计时的号（开了才计时：一整份、一个窗长后作废）。
fn closed(id: &str) -> Acct {
    let mut a = acct(id, 0.0, 0);
    let w = a.w("5h");
    w.resets = None;
    w.state = WinState::Closed;
    a
}

/// ★ 不为摊开去多开窗：a · b 都没开窗、两条新来的放在 a 上都装得下 ⇒ 都放 a（只开一个窗）；
/// a 开着、b 没开 ⇒ 新来的放 a，哪怕 a 上已有一条、b 上一条都没有。
#[test]
fn spreading_does_not_open_a_window_that_is_not_needed() {
    let p = pool(
        vec![closed("a"), closed("b")],
        vec![sess("x", "", Some(1000.0)), sess("y", "", Some(800.0))],
    );
    let out = split(&p, &["a", "b"], &caps100());
    for sid in ["x", "y"] {
        let (to, code, _) = seat(&out, sid);
        assert_eq!((to.as_str(), code.as_str()), ("a", "new"), "{sid}：{out:?}");
    }

    let p = pool(
        vec![acct("a", 20.0, 200), closed("b")],
        vec![sess("s", "a", Some(1000.0)), sess("x", "", Some(1000.0))],
    );
    let out = split(&p, &["a", "b"], &caps100());
    assert_eq!(seat(&out, "x").0, "a", "{out:?}");
}

/// 量不到用速的也不为摊开多开窗：a · b 都没开窗、两条新来的都量不到 ⇒ 都放 `want` 里第一个（a）；
/// a 开着、b 没开 ⇒ 只在开着的 a 上摊。
#[test]
fn unmeasured_newcomers_do_not_open_extra_windows() {
    let two = || vec![sess("x", "", None), sess("y", "", None)];
    let out = split(
        &pool(vec![closed("a"), closed("b")], two()),
        &["a", "b"],
        &caps100(),
    );
    assert_eq!(
        (seat(&out, "x").0, seat(&out, "y").0),
        ("a".into(), "a".into()),
        "{out:?}"
    );
    let out = split(
        &pool(vec![closed("b"), acct("a", 50.0, 200)], two()),
        &["b", "a"],
        &caps100(),
    );
    assert_eq!(
        (seat(&out, "x").0, seat(&out, "y").0),
        ("a".into(), "a".into()),
        "{out:?}"
    );
}

/// 开着的号装不下才开一个没开窗的：a 开着只剩 5 点、新来的到 a 作废要 20 万 ⇒ 放到没开窗的 b。
#[test]
fn a_closed_account_is_opened_when_no_open_one_fits() {
    let p = pool(
        vec![acct("a", 95.0, 200), closed("b")],
        vec![sess("x", "", Some(1000.0))],
    );
    let (to, code, _) = seat(&split(&p, &["a", "b"], &caps100()), "x");
    assert_eq!((to.as_str(), code.as_str()), ("b", "new"));
}

/// 码只出这六个里的；`want` 不是号名的数组 ⇒ 报错（策略这一判走兜底），不当空。
#[test]
fn a_bad_want_is_an_error() {
    let p = pool(vec![acct("a", 0.0, 100)], vec![sess("x", "a", Some(1.0))]);
    let bad: Array = vec![Dynamic::from(3_i64)];
    assert!(share(&p, &bad, &caps100(), &Dynamic::UNIT).is_err());
}

/// 挂在积木库里：策略照 `lib::share(pool, want, caps, k)` · `lib::room` · `lib::demand` 调得到，交的同直接调的一样。
#[test]
fn the_lib_calls_reach_the_same_blocks() {
    let mut a = acct("a", 0.0, 100);
    a.refused_until = Some(NOW + 600 * MIN);
    let p = pool(
        vec![a, acct("b", 95.0, 100), acct("c", 50.0, 100)],
        vec![sess("x", "a", Some(1000.0))],
    );
    let mut scope = rhai::Scope::new();
    scope.push("pool", p.clone());
    let v: Array = code::engine()
        .expect("沙箱挂得上积木库")
        .eval_with_scope(
            &mut scope,
            r#"let s = lib::share(pool, ["a", "b", "c"], #{}, ());
               [s.x.order[0], s.x.why.code, lib::room(pool, "c", #{}), lib::demand(pool, "x", pool.now + 600)]"#,
        )
        .unwrap_or_else(|e| panic!("跑得通：{e}"));
    assert_eq!(v[0].clone().into_string().ok().as_deref(), Some("c"));
    assert_eq!(v[1].clone().into_string().ok().as_deref(), Some("forced"));
    assert_eq!(num(&v[2]), num(&room(&p, "c", &caps100())));
    assert_eq!(num(&v[3]), Some(10_000.0));
}

// ───────────── 第 3 步：自愿换 ─────────────

/// 在用的 a 用了一半、5 小时后才作废；b 空着、2 小时后作废（不用就丢）。这条会话每分钟 6000、上下文 1 万：
/// 一直用 a 视野里会卡住约 8 万，先用 b 再回 a 不卡 ⇒ 少卡的过门槛（池子供得上，`se` 只有取整的底）；`n` 条平分这份用速。
fn early_pool(last_voluntary: Option<u64>, n: usize) -> Map {
    let ms = (0..n)
        .map(|i| {
            let mut m = sess(&format!("s{i}"), "a", Some(6_000.0 / n as f64));
            m.me.context = Some(10_000);
            m.me.write_extra = Some(1.9);
            m.me.ttl = Some(3600);
            m.last_voluntary = last_voluntary;
            m
        })
        .collect();
    pool(vec![acct("a", 50.0, 300), acct("b", 0.0, 120)], ms)
}

fn split_k(p: &Map, w: &[&str], k: Dynamic) -> Map {
    share(p, &want(w), &caps100(), &k).unwrap_or_else(|e| panic!("分得出来：{e}"))
}

/// ★ 候选号比在用的先作废、作废时会剩、`gain` ＞ `k` × `se` ⇒ 换过去，码 `gain`，理由带 `gain` · `se` · 两边的代价与换到哪个号（`to`）。
#[test]
fn a_voluntary_switch_goes_when_the_gain_clears_the_bar() {
    let out = split_k(&early_pool(None, 1), &["a", "b"], Dynamic::from(2.0));
    let (to, code, _) = seat(&out, "s0");
    assert_eq!((to.as_str(), code.as_str()), ("b", "gain"), "{out:?}");
    let why = out["s0"].clone().cast::<Map>()["why"].clone().cast::<Map>();
    let (g, se) = (
        num(&why["gain"]).unwrap_or(0.0),
        num(&why["se"]).unwrap_or(f64::NAN),
    );
    assert!(g > 2.0 * se, "{why:?}");
    assert!(
        why.contains_key("stay")
            && why.contains_key("move")
            && why["to"].clone().into_string().ok().as_deref() == Some("b"),
        "{why:?}"
    );
}

/// `k` 空 ⇒ 没有自愿换；门槛高过 `gain` ⇒ 留着、码 `under_bar`，带那一对的 `weigh` 结果与没换过去的那个号（`to`）。
#[test]
fn under_the_bar_or_without_k_it_stays() {
    let p = early_pool(None, 1);
    assert_eq!(
        seat(&split_k(&p, &["a", "b"], Dynamic::UNIT), "s0").1,
        "stay"
    );
    // b 装不下这一条（不是必换）⇒ 照门槛。
    let out = split_k(&early_pool_b(80.0), &["a", "b"], Dynamic::from(1e9));
    let (to, code, _) = seat(&out, "s0");
    assert_eq!((to.as_str(), code.as_str()), ("a", "under_bar"), "{out:?}");
    let why = out["s0"].clone().cast::<Map>()["why"].clone().cast::<Map>();
    assert!(
        why.contains_key("gain")
            && why.contains_key("se")
            && why["to"].clone().into_string().ok().as_deref() == Some("b"),
        "{why:?}"
    );
}

/// 同 [`early_pool`] 一条会话，只是 b 已用了 `b_used`（b 吃得下多少跟着变）。
fn early_pool_b(b_used: f64) -> Map {
    let mut m = sess("s0", "a", Some(6_000.0));
    m.me.context = Some(10_000);
    m.me.write_extra = Some(1.9);
    m.me.ttl = Some(3600);
    pool(vec![acct("a", 50.0, 300), acct("b", b_used, 120)], vec![m])
}

/// ★ 必换不拿门槛挡：a 到作废前吃得下 50 万、这条到 a 作废要 180 万（装不下，迟早要走）；b 先作废、吃得下 100 万、
/// 这条到 b 作废要 72 万（装得下）⇒ 门槛再高也换过去，码 `gain`。b 已用 80 点（只吃得下 20 万，装不下）⇒ 不是必换，照门槛 `under_bar`。
#[test]
fn a_session_that_cannot_last_on_its_account_moves_early_to_one_that_fits() {
    let out = split_k(&early_pool_b(0.0), &["a", "b"], Dynamic::from(1e9));
    let (to, code, _) = seat(&out, "s0");
    assert_eq!((to.as_str(), code.as_str()), ("b", "gain"), "{out:?}");
    let out = split_k(&early_pool_b(80.0), &["a", "b"], Dynamic::from(1e9));
    let (to, code, _) = seat(&out, "s0");
    assert_eq!((to.as_str(), code.as_str()), ("a", "under_bar"), "{out:?}");
}

/// 上一次自愿换还在缓存留存期内 ⇒ 不进候选，留着。
#[test]
fn no_voluntary_switch_within_the_cache_ttl() {
    let out = split_k(
        &early_pool(Some(NOW - 10 * MIN), 1),
        &["a", "b"],
        Dynamic::from(2.0),
    );
    assert_eq!(seat(&out, "s0").1, "stay", "{out:?}");
}

/// 候选号比在用的晚作废 ⇒ 不进候选（在 b 上、a 晚作废 ⇒ 留着）。
#[test]
fn a_later_expiring_account_is_no_candidate() {
    let mut m = sess("s0", "b", Some(20_000.0));
    m.me.context = Some(10_000);
    let p = pool(vec![acct("a", 0.0, 300), acct("b", 0.0, 20)], vec![m]);
    assert_eq!(
        seat(&split_k(&p, &["a", "b"], Dynamic::from(2.0)), "s0").1,
        "stay"
    );
}

/// 一判至多一条自愿换：两条各在 a1 · a2 上（各自都是 `early_pool` 那样）、各换到 b1 · b2 都划算 ⇒ 只换一条。
#[test]
fn at_most_one_voluntary_switch_per_judgement() {
    let ms = ["a1", "a2"]
        .iter()
        .enumerate()
        .map(|(i, on)| {
            let mut m = sess(&format!("s{i}"), on, Some(6_000.0));
            m.me.context = Some(10_000);
            m.me.write_extra = Some(1.9);
            m.me.ttl = Some(3600);
            m
        })
        .collect();
    let p = pool(
        vec![
            acct("a1", 50.0, 300),
            acct("a2", 50.0, 300),
            acct("b1", 0.0, 120),
            acct("b2", 0.0, 120),
        ],
        ms,
    );
    let out = split_k(&p, &["a1", "a2", "b1", "b2"], Dynamic::from(2.0));
    let gains = ["s0", "s1"]
        .iter()
        .filter(|s| seat(&out, s).1 == "gain")
        .count();
    assert_eq!(gains, 1, "{out:?}");
}
