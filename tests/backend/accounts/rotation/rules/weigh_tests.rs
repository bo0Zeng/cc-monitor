//! 换号代价（`lib::weigh`）：两份固定分号各推一遍，四项 · `gain` · `se`；只调推演内核，不调策略（它不收策略）。

use super::*;
use crate::accounts::rotation::rules::decide::Me;
use crate::accounts::rotation::rules::{code, Acct, Member, Pool, WinState};

const DAY: u64 = 1_800_000_000 / 86_400 * 86_400;
const NOW: u64 = DAY + 10 * 3600;
const MIN: u64 = 60;
const TPP: u64 = 10_000;

/// 只有 5 小时窗的号：用了 `used`、`reset_in` 分钟后重置，1% ≈ 1 万。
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
    w.away = Some(0.0);
    a
}

/// 在 `current` 上、用速 `pace`、上下文 `context`、写缓存 1.9 倍、没有别的号上的缓存。
fn sess(sid: &str, current: &str, pace: f64, context: u64, spread: Option<f64>) -> Member {
    Member {
        sid: sid.into(),
        start: current.into(),
        current: current.into(),
        since: NOW - 30 * MIN,
        me: Me {
            pace: Some(pace),
            context: Some(context),
            write_extra: Some(1.9),
            ttl: Some(3600),
            spread,
            ..Me::default()
        },
        ..Member::default()
    }
}

fn pool(accounts: Vec<Acct>, members: Vec<Member>) -> Map {
    code::pool_dynamic(&Pool {
        agent: String::new(),
        accounts,
        members,
        settings: serde_json::json!({}),
        memo: None,
        now: NOW,
        clock: 600,
    })
    .cast::<Map>()
}

fn assign(sid: &str, to: &str) -> Map {
    let mut m = Map::new();
    m.insert(sid.into(), to.into());
    m
}

fn weighed(p: &Map, stay: &str, to: &str) -> Weighed {
    let v = View::of(p).expect("池子读得出");
    weigh_in(p, &v, &assign("s", stay), &assign("s", to), &Map::new())
        .expect("推得通")
        .expect("量得到")
}

/// 两个号都只有 5h ⇒ 两种 `weekly` 都是 0；换过去当场整段重写一次（没缓存）⇒ `move.rewrite` 至少比 `stay.rewrite` 多上下文 × 1.9
/// （之后两边在视野里照池子怎么换号各自再记）。
#[test]
fn between_five_hour_accounts_only_the_switch_rewrite_differs() {
    let p = pool(
        vec![acct("a", 10.0, 240), acct("b", 10.0, 120)],
        vec![sess("s", "a", 1000.0, 100_000, None)],
    );
    let w = weighed(&p, "a", "b");
    assert_eq!((w.stay.weekly, w.mv.weekly), (0.0, 0.0), "{w:?}");
    assert!(w.mv.rewrite - w.stay.rewrite >= 190_000.0 - 1.0, "{w:?}");
}

/// `gain` ＝ 留的代价 − 换的代价（误差 ≤ 1 token）。
#[test]
fn gain_is_stay_cost_minus_move_cost() {
    let p = pool(
        vec![acct("a", 95.0, 240), acct("b", 0.0, 120)],
        vec![sess("s", "a", 2000.0, 50_000, None)],
    );
    let w = weighed(&p, "a", "b");
    assert!(
        (w.gain - (w.stay.total() - w.mv.total())).abs() <= 1.0,
        "{w:?}"
    );
}

/// 周额度的系数：这一段用掉 10、到重置剩 5 ⇒ 0.5；剩 0 ⇒ 1；剩 12 ⇒ 0。
#[test]
fn the_weekly_coefficient_goes_by_what_is_left_at_reset() {
    assert_eq!(weekly_coef(10.0, 5.0), 0.5);
    assert_eq!(weekly_coef(10.0, 0.0), 1.0);
    assert_eq!(weekly_coef(10.0, -3.0), 1.0);
    assert_eq!(weekly_coef(10.0, 12.0), 0.0);
}

/// 用速没有起伏 ⇒ `se` 不低于取整的底（两个号各一窗 × 0.5 点 × 1% ≈ 1 万）；有起伏 ⇒ 分三档推，`se` 不小于没起伏时。
#[test]
fn se_has_a_rounding_floor() {
    let p = pool(
        vec![acct("a", 50.0, 240), acct("b", 30.0, 120)],
        vec![sess("s", "a", 3000.0, 80_000, None)],
    );
    let w = weighed(&p, "a", "b");
    let floor = (2.0f64).sqrt() * 0.5 * TPP as f64;
    assert!(w.se >= floor - 1e-6, "{w:?}");
    let q = pool(
        vec![acct("a", 50.0, 240), acct("b", 30.0, 120)],
        vec![sess("s", "a", 3000.0, 80_000, Some(0.8))],
    );
    assert!(weighed(&q, "a", "b").se >= w.se, "有起伏");
}

/// 挂在积木库里：`lib::weigh(pool, 留, 换)` 交 `#{stay, move, gain, se}`。
#[test]
fn the_lib_call_gives_both_sides() {
    let p = pool(
        vec![acct("a", 95.0, 240), acct("b", 0.0, 120)],
        vec![sess("s", "a", 2000.0, 50_000, None)],
    );
    let mut scope = rhai::Scope::new();
    scope.push("pool", p);
    let v: rhai::Map = code::engine()
        .expect("沙箱挂得上积木库")
        .eval_with_scope(&mut scope, r#"lib::weigh(pool, #{ s: "a" }, #{ s: "b" })"#)
        .unwrap_or_else(|e| panic!("跑得通：{e}"));
    for k in ["stay", "move", "gain", "se"] {
        assert!(v.contains_key(k), "{k}：{v:?}");
    }
}

/// 整体供不上（两个号的池外负载都远超剩的）⇒ 两边都卡住一大截；卡住量本身的估计有相对误差，
/// `se` 至少是两边卡住量较大者的 [`STUCK_REL`]，差在这个比例里的不算省。
#[test]
fn se_grows_with_the_stuck_amount_when_the_pool_cannot_supply() {
    let mut a = acct("a", 50.0, 240);
    let mut b = acct("b", 40.0, 200);
    a.w("5h").away = Some(2.0);
    b.w("5h").away = Some(2.0);
    let p = pool(vec![a, b], vec![sess("s", "a", 3000.0, 80_000, None)]);
    let w = weighed(&p, "a", "b");
    let big = w.stay.stuck.max(w.mv.stuck);
    assert!(big > 1_000_000.0, "两边都卡住：{w:?}");
    assert!(w.se >= STUCK_REL * big - 1.0, "{w:?}");
}

/// 换去的号上本会话的缓存还活着 ⇒ 换的那边正好少掉当场那一次重写（上下文 × 写缓存倍数，误差 1 token），留的那边不变。
#[test]
fn a_live_cache_on_the_target_saves_exactly_the_switch_rewrite() {
    let with_cache = |on: &[&str]| {
        let mut s = sess("s", "a", 1000.0, 100_000, None);
        s.me.cached = on
            .iter()
            .map(|x| crate::accounts::rotation::rules::decide::PromptCache {
                account: (*x).into(),
                until: NOW + 3600,
                tokens: 100_000,
            })
            .collect();
        weighed(
            &pool(vec![acct("a", 10.0, 240), acct("b", 10.0, 120)], vec![s]),
            "a",
            "b",
        )
    };
    let (cold, warm) = (with_cache(&["a"]), with_cache(&["a", "b"]));
    assert!(
        (cold.mv.rewrite - warm.mv.rewrite - 190_000.0).abs() <= 1.0,
        "{cold:?} / {warm:?}"
    );
    assert!(
        (cold.stay.rewrite - warm.stay.rewrite).abs() <= 1.0,
        "{cold:?} / {warm:?}"
    );
}

/// 各项折成 token：两号 1% ≈ 多少不同（留的号 1 万、换去的 2 万），把两号的 1% ≈ 多少 · 用速 · 上下文一起翻倍 ⇒ 用掉的点数不变，
/// 四项与 `gain` 都正好翻倍；`gain` 仍 ＝ 留 − 换。
#[test]
fn accounts_with_different_percent_sizes_are_weighed_in_tokens() {
    let at = |k: f64| {
        let mut a = acct("a", 95.0, 240);
        a.w("5h").per_pct = Some((k * TPP as f64) as u64);
        let mut b = acct("b", 0.0, 120);
        b.w("5h").per_pct = Some((2.0 * k * TPP as f64) as u64);
        weighed(
            &pool(
                vec![a, b],
                vec![sess("s", "a", 2000.0 * k, (50_000.0 * k) as u64, None)],
            ),
            "a",
            "b",
        )
    };
    let (one, two) = (at(1.0), at(2.0));
    for w in [&one, &two] {
        assert!(
            (w.gain - (w.stay.total() - w.mv.total())).abs() <= 1.0,
            "{w:?}"
        );
    }
    let pairs = [
        (one.stay.rewrite, two.stay.rewrite),
        (one.mv.rewrite, two.mv.rewrite),
        (one.stay.expire, two.stay.expire),
        (one.mv.expire, two.mv.expire),
        (one.stay.stuck, two.stay.stuck),
        (one.gain, two.gain),
    ];
    assert!(one.mv.rewrite > 0.0 && one.stay.expire > 0.0, "{one:?}");
    for (x, y) in pairs {
        assert!((2.0 * x - y).abs() <= 2.0, "{one:?} / {two:?}");
    }
}
