//! 后端的一判与推演。「策」＝ 拿三份样例（`setup::samples`：照号列表 · 离重置近的权重高 · 余量多的权重高，同一段换号的写法）＋ 积木库跑后端的 `turn`；
//! 「后」＝ 只测后端积木，策略是判据里的假策略。

use super::*;
use crate::accounts::rotation::rules::code;
use crate::accounts::rotation::rules::simulate::{simulate, Timeline};
use crate::accounts::rotation::setup::script::{self, File};
use crate::accounts::rotation::strategy::{Fail, FailKind};
use serde_json::{json, Value};
use std::sync::OnceLock;

/// 「约下次叫醒」那一段逐块点名（同一套夹具）。
#[path = "wake_tests.rs"]
mod wake;

/// 一天的整点起算（UTC），此刻 ＝ 当天 14:30。
const DAY: u64 = 1_800_000_000 / 86_400 * 86_400;
const T: u64 = DAY + 14 * 3600 + 30 * 60;
const MIN: u64 = 60;

fn clock(t: u64) -> u16 {
    ((t % 86_400) / 60) as u16
}

fn sample(n: usize) -> Sample {
    Sample(script::parse(crate::accounts::rotation::setup::samples::of(n)).expect("读得懂"))
}

/// 一份样例，判在判据这一层的沙箱里（[`test_engine`]）。
struct Sample(File);

impl Strategy for Sample {
    fn decide(&self, ctx: &Pool) -> Result<Verdict, Fail> {
        self.0.code.decide_in(test_engine(), ctx)
    }
    fn time_varying(&self) -> bool {
        self.0.head.time_varying
    }
}

/// 判据这一层的沙箱：跟进程里那一份同一个造法（[`fresh_engine`](crate::accounts::rotation::strategy::fresh_engine) ＋ 积木库），
/// 操作数 · 调用深度 · 大小的上限都照旧（同样的输入停在同一处，超了照样报超时）；只是不按墙钟掐。
/// 墙钟兜底在生产是秒级；测试档的 Rhai 慢，几路一起跑、机器一忙，一判就可能过了它 ⇒ 那一判走兜底，比的就不是同一份策略。
/// 这里测的是运算量，墙钟只是安全网：挂住的由测试程序统一的上限兜。
fn test_engine() -> &'static rhai::Engine {
    static E: OnceLock<rhai::Engine> = OnceLock::new();
    E.get_or_init(|| {
        let mut e = crate::accounts::rotation::strategy::fresh_engine();
        e.on_progress(crate::accounts::rotation::strategy::over_ops);
        code::with_lib(e).expect("积木库编得过")
    })
}

/// 权重恒 0：照号列表先后（样例 1）。
fn by_list() -> &'static Sample {
    static F: OnceLock<Sample> = OnceLock::new();
    F.get_or_init(|| sample(0))
}

/// 离 5 小时重置越近权重越高（样例 2）。
fn by_reset() -> &'static Sample {
    static F: OnceLock<Sample> = OnceLock::new();
    F.get_or_init(|| sample(1))
}

/// 余量多的权重高（样例 3）。
fn by_left() -> &'static Sample {
    static F: OnceLock<Sample> = OnceLock::new();
    F.get_or_init(|| sample(2))
}

/// 一个只有 5 小时窗的号（用了 `used5h`，没开）。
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
    a.w("5h").used = used5h;
    a
}

/// 改这个号窗口键 `k` 那一窗（没有就放一个）。
fn with_win(
    mut a: Acct,
    k: &str,
    f: impl FnOnce(&mut crate::accounts::rotation::rules::Win),
) -> Acct {
    f(a.w(k));
    a
}

fn refused(mut a: Acct, until: u64) -> Acct {
    a.refused_until = Some(until);
    a
}

/// 需登录的号（`Barred{Login}`，不带时刻）：用户点名的号也用不上（本地记的被拒挡不住点名的号，挡得住的是这一类与用满）。
fn login(mut a: Acct) -> Acct {
    a.barred = Some(crate::accounts::rotation::rules::Barred {
        why: crate::quota::facts::FactWhy::Login,
        until: None,
    });
    a
}

/// A > B > C 同一排，都是软上限 90%，D = 0。
fn base() -> Value {
    json!({
        "caps": {"5h": [{"from": 0, "to": 1440, "v": 90}], "7d": [{"from": 0, "to": 1440, "v": 90}]},
        "capKind": "soft",
        "accounts": [{"id": "A"}, {"id": "B"}, {"id": "C"}]
    })
}

fn set_row(s: &mut Value, id: &str, k: &str, v: Value) {
    for r in s["accounts"].as_array_mut().expect("accounts") {
        if r["id"] == id {
            r[k] = v.clone();
        }
    }
}

/// 单成员池子里那一条会话的 id。
const SID: &str = "s";

/// 判据用的一条会话：只有它一个成员的池子要的那几样（家 · 成员那几格 · 池子的 memo · 上一判约的读数）。
/// 多成员的判据直接拼 [`Pool`]。
#[derive(Debug, Clone, Default, PartialEq)]
struct Lone {
    agent: String,
    start: String,
    current: String,
    temp: Vec<String>,
    off: Vec<String>,
    memo: Option<Value>,
    wake_when: Vec<WakeWhen>,
    me: Me,
}

impl Lone {
    fn member(&self, tried: &[String]) -> Member {
        Member {
            sid: SID.into(),
            start: self.start.clone(),
            current: self.current.clone(),
            temp: self.temp.clone(),
            off: self.off.clone(),
            tried: tried.to_vec(),
            me: self.me.clone(),
            ..Member::default()
        }
    }

    fn pool(&self, f: &[Acct], s: &Value, clock: u16, t: u64, tried: &[String]) -> Pool {
        Pool {
            agent: self.agent.clone(),
            accounts: f.to_vec(),
            members: vec![self.member(tried)],
            settings: s.clone(),
            memo: self.memo.clone(),
            now: t,
            clock,
        }
    }
}

/// 单成员池子一判的结果：那一条 ＋ 整池的几样 ＋ 判完之后的那条会话（下一判从它接着）。
#[derive(Debug, Clone, PartialEq)]
struct Out {
    pick: Pick,
    sigma: Lone,
    skipped: Vec<String>,
    order: Vec<String>,
    why: Option<Value>,
    from_temp: bool,
    fault: Option<Fault>,
    tn: Option<u64>,
    strategy_error: Option<Fail>,
    d: Decision,
}

/// 照 `one` 拼一个成员的池子判一次（[`turn`]）。
fn judge(
    one: &Lone,
    f: &[Acct],
    s: &Value,
    p: &dyn Strategy,
    clock: u16,
    t: u64,
    tried: &[String],
) -> Out {
    let d = turn(&one.pool(f, s, clock, t, tried), p);
    assert_eq!(d.seats.len(), 1, "一个成员恰一条：{d:?}");
    let seat = d.seats[0].clone();
    Out {
        pick: seat.pick.clone(),
        sigma: Lone {
            current: seat.current.clone(),
            temp: seat.temp.clone(),
            memo: d.memo.clone(),
            wake_when: d.wake_when.clone(),
            ..one.clone()
        },
        skipped: seat.skipped,
        order: seat.order,
        why: seat.why,
        from_temp: seat.from_temp,
        fault: seat.fault,
        tn: d.tn,
        strategy_error: d.strategy_error.clone(),
        d,
    }
}

/// 照 `one` 拼一个成员的池子推演（[`simulate`]）。
fn sim(
    one: &Lone,
    f: &[Acct],
    s: &Value,
    p: &dyn Strategy,
    clock_of: &dyn Fn(u64) -> u16,
    t0: u64,
    t1: u64,
) -> Timeline {
    simulate(&one.pool(f, s, clock_of(t0), t0, &[]), p, clock_of, t1)
}

/// 「现在用 a」照 `one` 那一条（[`use_now`]）。
fn now_use(one: &Lone, f: &[Acct], t: u64, a: &str) -> Result<Lone, Option<u64>> {
    use_now(&one.member(&[]), &one.agent, f, t, a).map(|m| Lone {
        current: m.current,
        temp: m.temp,
        ..one.clone()
    })
}

/// 假策略交的：池里每条会话（一次性会话那一份另给）都照同一份先后。
fn plan_all(p: &Pool, order: &[&str]) -> std::collections::BTreeMap<String, Vec<String>> {
    p.members
        .iter()
        .map(|m| (m.sid.clone(), order.iter().map(|s| s.to_string()).collect()))
        .collect()
}

fn sig(current: &str, temp: &[&str]) -> Lone {
    Lone {
        start: "A".into(),
        current: current.into(),
        temp: temp.iter().map(|s| s.to_string()).collect(),
        ..Lone::default()
    }
}

fn used(d: &Out) -> &str {
    match &d.pick {
        Pick::Use(a) => a,
        Pick::Hold { .. } => panic!("该挑一个号，实得停发：{d:?}"),
    }
}

fn run(s: &Value, sigma: &Lone, f: &[Acct], t: u64) -> Out {
    judge(sigma, f, s, by_list(), clock(t), t, &[])
}

/// 判据用的假策略：固定的先后 · 约的叫醒。
#[derive(Default)]
struct Fixed {
    order: Vec<&'static str>,
    wake_at: Option<u64>,
    wake_when: Vec<WakeWhen>,
    broken: bool,
}

impl Strategy for Fixed {
    fn decide(&self, ctx: &Pool) -> Result<Verdict, Fail> {
        if self.broken {
            return Err(Fail {
                kind: FailKind::Failed,
                line: Some(3),
                col: None,
                msg: "boom".into(),
                why: crate::accounts::rotation::strategy::FailWhy::Other,
            });
        }
        Ok(Verdict {
            plan: plan_all(ctx, &self.order),
            wake_at: self.wake_at,
            wake_when: self.wake_when.clone(),
            ..Verdict::default()
        })
    }
}

// ── 策：样例 ＋ 积木库 ─────────────────────────────────────────────────────

#[test]
fn s01_never_switches_to_an_account_that_cannot_be_used() {
    let f = [
        acct("A", 90.0),
        refused(acct("B", 10.0), T + 30 * MIN),
        acct("C", 10.0),
    ];
    assert_eq!(used(&run(&base(), &sig("A", &[]), &f, T)), "C");
}

#[test]
fn s02_the_list_order_when_nothing_else_matters() {
    let f = [acct("A", 95.0), acct("B", 10.0), acct("C", 10.0)];
    assert_eq!(used(&run(&base(), &sig("A", &[]), &f, T)), "B");
}

fn with_reset(id: &str, used5h: f64, in_min: u64) -> Acct {
    let mut a = acct(id, used5h);
    a.w("5h").resets = Some(T + in_min * MIN);
    a
}

/// ★ 用满了换谁：权重高的先（离重置近的）。
#[test]
fn s03_the_weight_picks_who_is_next() {
    let f = [
        acct("A", 95.0),
        with_reset("B", 50.0, 200),
        with_reset("C", 10.0, 30),
    ];
    let d = judge(&sig("A", &[]), &f, &base(), by_reset(), clock(T), T, &[]);
    assert_eq!(used(&d), "C", "离重置近的权重高");
    let d = judge(&sig("A", &[]), &f, &base(), by_left(), clock(T), T, &[]);
    assert_eq!(used(&d), "C", "余量多的权重高");
}

/// ★ 同权照号列表先后：权重一样；或较高的超出较低的不到权重容差。
#[test]
fn s04_equal_weights_follow_the_account_list() {
    let f = [
        acct("A", 95.0),
        with_reset("B", 30.0, 60),
        with_reset("C", 30.0, 60),
    ];
    let d = judge(&sig("A", &[]), &f, &base(), by_reset(), clock(T), T, &[]);
    assert_eq!(used(&d), "B");
    let f = [
        acct("A", 95.0),
        with_reset("B", 30.0, 60),
        with_reset("C", 30.0, 50),
    ];
    let d = judge(&sig("A", &[]), &f, &base(), by_reset(), clock(T), T, &[]);
    assert_eq!(used(&d), "C", "容差 0：C 高 20% 就排前");
    let mut s = base();
    s["close"] = json!(25);
    let d = judge(&sig("A", &[]), &f, &s, by_reset(), clock(T), T, &[]);
    assert_eq!(used(&d), "B", "容差 25%：C 只高 20%，算同权，照号列表");
}

/// ★ 在用的号没到用量上限就不换：权重再高的号也不换过去（没设强制切换阈值）。
#[test]
fn s06_an_account_under_its_limit_is_kept() {
    let f = [acct("A", 10.0), acct("B", 50.0), acct("C", 10.0)];
    assert_eq!(used(&run(&base(), &sig("B", &[]), &f, T)), "B");
    let f = [
        with_reset("A", 10.0, 5),
        with_reset("B", 50.0, 200),
        acct("C", 10.0),
    ];
    let d = judge(&sig("B", &[]), &f, &base(), by_reset(), clock(T), T, &[]);
    assert_eq!(used(&d), "B", "快重置的权重高，也不换");
}

fn forced(pct: u64) -> Value {
    let mut s = base();
    s["force"] = json!(pct);
    s
}

/// ★ 强制切换阈值：在用的号没满时，只有重置比它早、权重超出它这一比例的号直接换过去。
#[test]
fn s07_a_forced_switch_needs_an_earlier_reset_and_the_threshold() {
    let f = [
        with_reset("A", 10.0, 5),
        with_reset("B", 50.0, 200),
        acct("C", 10.0),
    ];
    let d = judge(
        &sig("B", &[]),
        &f,
        &forced(25),
        by_reset(),
        clock(T),
        T,
        &[],
    );
    assert_eq!(used(&d), "A", "A 先重置、权重高出远超 25%");
    assert_eq!(d.order.first().map(String::as_str), Some("A"));
    // 余量：B 剩得多但后重置 ⇒ 不换；C 先重置、剩得多 ⇒ 换。
    let f = [
        with_reset("A", 80.0, 30),
        with_reset("B", 0.0, 200),
        with_reset("C", 10.0, 10),
    ];
    let d = judge(&sig("A", &[]), &f, &forced(25), by_left(), clock(T), T, &[]);
    assert_eq!(used(&d), "C");
    let f = [
        with_reset("A", 80.0, 30),
        with_reset("B", 0.0, 200),
        with_reset("C", 10.0, 40),
    ];
    let d = judge(&sig("A", &[]), &f, &forced(25), by_left(), clock(T), T, &[]);
    assert_eq!(used(&d), "A", "后重置的不换过去");
    // 超出不到阈值 ⇒ 不换：A 剩 10、C 剩 12（高 20%）。
    let f = [
        with_reset("A", 80.0, 30),
        with_reset("B", 90.0, 200),
        with_reset("C", 78.0, 10),
    ];
    let d = judge(&sig("A", &[]), &f, &forced(25), by_left(), clock(T), T, &[]);
    assert_eq!(used(&d), "A", "只高 20%，不到 25%");
}

fn fallback(s: &mut Value, id: &str) {
    set_row(s, id, "fallback", json!(true));
}

/// ★ 耗尽后启用：其余的号都没额度才用它；其余的号一有额度就换走（它没满也换）。
#[test]
fn s08_a_fallback_is_used_only_while_the_others_are_out() {
    let mut s = base();
    fallback(&mut s, "A");
    let f = [acct("A", 10.0), acct("B", 50.0), acct("C", 10.0)];
    assert_eq!(
        used(&run(&s, &sig("A", &[]), &f, T)),
        "B",
        "列表最前也排最后"
    );
    let out = [acct("A", 10.0), acct("B", 95.0), acct("C", 95.0)];
    assert_eq!(used(&run(&s, &sig("B", &[]), &out, T)), "A");
    let back = [acct("A", 20.0), acct("B", 95.0), acct("C", 10.0)];
    assert_eq!(
        used(&run(&s, &sig("A", &[]), &back, T)),
        "C",
        "C 一有额度就换走"
    );
}

/// ★ 强制切换之后，被换下来的号重置得晚，不会再换回去（不来回换）。
#[test]
fn s25_after_a_forced_switch_the_later_one_does_not_come_back() {
    let s = forced(25);
    let f = [with_reset("A", 80.0, 60), with_reset("B", 10.0, 20)];
    let d = judge(&sig("A", &[]), &f, &s, by_left(), clock(T), T, &[]);
    assert_eq!(used(&d), "B");
    let f = [with_reset("A", 80.0, 60), with_reset("B", 85.0, 20)];
    let d = judge(
        &d.sigma,
        &f,
        &s,
        by_left(),
        clock(T + 10 * MIN),
        T + 10 * MIN,
        &[],
    );
    assert_eq!(used(&d), "B", "A 剩得多了，但重置得晚，B 没满不换");
    let f = [with_reset("A", 80.0, 60), with_reset("B", 90.0, 20)];
    let d = judge(
        &d.sigma,
        &f,
        &s,
        by_left(),
        clock(T + 15 * MIN),
        T + 15 * MIN,
        &[],
    );
    assert_eq!(used(&d), "A", "B 满了才换：{d:?}");
}

#[test]
fn s09_activation_delay_holds_then_lets_it_in() {
    let mut s = base();
    fallback(&mut s, "C");
    set_row(&mut s, "C", "delay", json!(30));
    let f = [acct("A", 95.0), acct("B", 95.0), acct("C", 10.0)];
    let d = run(&s, &sig("A", &[]), &f, T);
    assert!(
        matches!(d.pick, Pick::Hold { until: Some(u), .. } if u == T + 30 * MIN),
        "{d:?}"
    );
    assert_eq!(d.tn, Some(T + 30 * MIN), "延迟到点是策略约的时刻");
    assert_eq!(
        used(&run(&s, &d.sigma, &f, T + 30 * MIN)),
        "C",
        "起点记在 memo 里，原样交回"
    );
}

/// ★ 两个耗尽后启用的号启用延迟一起到点：到点前一直停发（它们此刻都有额度，只是在延迟里），到点取号列表前面那个。
#[test]
fn s10_two_delays_ending_together_take_the_front_one() {
    let mut s = base();
    for id in ["B", "C"] {
        fallback(&mut s, id);
        set_row(&mut s, id, "delay", json!(30));
    }
    let f = [acct("A", 95.0), acct("B", 10.0), acct("C", 10.0)];
    let d = run(&s, &sig("A", &[]), &f, T);
    assert!(
        matches!(d.pick, Pick::Hold { until: Some(u), .. } if u == T + 30 * MIN),
        "B · C 都在启用延迟里：停到一起到点的那一刻，不当场用：{d:?}"
    );
    let d = run(&s, &d.sigma, &f, T + 29 * MIN);
    assert!(matches!(d.pick, Pick::Hold { .. }), "还差一分钟：{d:?}");
    assert_eq!(used(&run(&s, &d.sigma, &f, T + 30 * MIN)), "B");
}

#[test]
fn s11_a_break_in_the_outage_restarts_the_delay() {
    let mut s = base();
    fallback(&mut s, "C");
    set_row(&mut s, "C", "delay", json!(30));
    let bad = [acct("A", 95.0), acct("B", 95.0), acct("C", 10.0)];
    let good = [acct("A", 10.0), acct("B", 95.0), acct("C", 10.0)];
    let d = run(&s, &sig("A", &[]), &bad, T);
    let d = run(&s, &d.sigma, &good, T + 10 * MIN);
    assert_eq!(used(&d), "A");
    let d = run(&s, &d.sigma, &bad, T + 20 * MIN);
    assert!(matches!(d.pick, Pick::Hold { .. }));
    assert!(
        matches!(
            run(&s, &d.sigma, &bad, T + 30 * MIN).pick,
            Pick::Hold { .. }
        ),
        "从再次用不了时重新计"
    );
    assert_eq!(used(&run(&s, &d.sigma, &bad, T + 50 * MIN)), "C");
}

/// ★ 单次用量上限：换到耗尽后启用的号以后，5 小时用量涨够这一比例就不再用它，直到其余的号恢复。
#[test]
fn s34_a_per_use_limit_stops_a_fallback_until_the_others_recover() {
    let mut s = base();
    fallback(&mut s, "C");
    set_row(&mut s, "C", "stint", json!(20));
    let at = |c: f64| [acct("A", 95.0), acct("B", 95.0), acct("C", c)];
    let d = run(&s, &sig("A", &[]), &at(10.0), T);
    assert_eq!(used(&d), "C");
    assert!(
        d.sigma
            .wake_when
            .iter()
            .any(|w| w.acct == "C" && (w.used_at_least - 30.0).abs() < 1e-9),
        "涨够的那一读数约来问：{:?}",
        d.sigma.wake_when
    );
    let d = run(&s, &d.sigma, &at(25.0), T + 10 * MIN);
    assert_eq!(used(&d), "C", "涨了 15，还没够");
    let d = run(&s, &d.sigma, &at(30.0), T + 20 * MIN);
    assert!(matches!(d.pick, Pick::Hold { .. }), "涨够 20：{d:?}");
    let back = [acct("A", 10.0), acct("B", 95.0), acct("C", 30.0)];
    let d = run(&s, &d.sigma, &back, T + 30 * MIN);
    assert_eq!(used(&d), "A");
    let d = run(&s, &d.sigma, &at(30.0), T + 40 * MIN);
    assert_eq!(used(&d), "C", "其余的号恢复过一次，账清了，从头记");
}

/// ★ 单次用量上限：中途窗口重置了 ⇒ 新窗口从 0 接着记（重置前涨的照算）。
#[test]
fn s35_a_per_use_limit_keeps_counting_across_a_reset() {
    let mut s = base();
    fallback(&mut s, "C");
    set_row(&mut s, "C", "stint", json!(20));
    let c = |u: f64, r: u64| [acct("A", 95.0), acct("B", 95.0), with_reset("C", u, r)];
    let d = run(&s, &sig("A", &[]), &c(70.0, 30), T);
    assert_eq!(used(&d), "C");
    let d = run(&s, &d.sigma, &c(80.0, 30), T + 10 * MIN);
    assert_eq!(used(&d), "C", "涨了 10");
    let d = run(&s, &d.sigma, &c(5.0, 330), T + 40 * MIN);
    assert_eq!(used(&d), "C", "重置后 5：一共 15");
    let d = run(&s, &d.sigma, &c(10.0, 330), T + 50 * MIN);
    assert!(matches!(d.pick, Pick::Hold { .. }), "一共 20：{d:?}");
}

#[test]
fn s14_a_manual_account_stops_a_forced_switch() {
    let f = [
        with_reset("A", 10.0, 5),
        with_reset("B", 10.0, 200),
        acct("C", 10.0),
    ];
    let at = |sigma: &Lone| judge(sigma, &f, &forced(25), by_reset(), clock(T), T, &[]);
    assert_eq!(used(&at(&sig("B", &[]))), "A", "没手动选：照强制切换换走");
    assert_eq!(
        used(&at(&sig("B", &["B"]))),
        "B",
        "手动选的号还发得出去：强制切换不换它"
    );
}

#[test]
fn s15_soft_caps_hold_while_some_account_is_under_its_cap() {
    assert_eq!(
        used(&run(
            &base(),
            &sig("A", &[]),
            &[acct("A", 92.0), acct("B", 95.0), acct("C", 10.0)],
            T
        )),
        "C"
    );
}

#[test]
fn s16_soft_caps_lift_when_every_account_is_at_its_cap() {
    let f = [
        acct("A", 92.0),
        acct("B", 95.0),
        refused(acct("C", 10.0), T + 3600),
    ];
    assert_eq!(used(&run(&base(), &sig("A", &[]), &f, T)), "A");
}

#[test]
fn s17_hard_caps_never_lift() {
    let mut s = base();
    set_row(&mut s, "A", "capKind", json!("hard"));
    let f = [
        acct("A", 92.0),
        acct("B", 95.0),
        refused(acct("C", 10.0), T + 3600),
    ];
    assert_eq!(used(&run(&s, &sig("A", &[]), &f, T)), "B");
}

fn all_hard(resets: [u64; 3]) -> Out {
    let mut s = base();
    s["capKind"] = json!("hard");
    let f: Vec<Acct> = ["A", "B", "C"]
        .iter()
        .zip(resets)
        .map(|(a, r)| {
            let mut x = acct(a, 90.0);
            x.w("5h").resets = Some(r);
            x
        })
        .collect();
    run(&s, &sig("A", &[]), &f, T)
}

#[test]
fn s18_holding_reports_the_earliest_recovery() {
    let d = all_hard([T + 90 * MIN, T + 40 * MIN, T + 20 * MIN]);
    assert!(
        matches!(d.pick, Pick::Hold { until: Some(u), .. } if u == T + 20 * MIN),
        "{d:?}"
    );
}

#[test]
fn s19_holding_uses_the_strategys_hold_until() {
    let d = all_hard([T + 90 * MIN, T + 20 * MIN, T + 20 * MIN]);
    assert!(
        matches!(d.pick, Pick::Hold { until: Some(u), .. } if u == T + 20 * MIN),
        "{d:?}"
    );
}

#[test]
fn s20_a_zero_percent_segment_skips_the_account_until_it_ends() {
    let mut s = base();
    set_row(
        &mut s,
        "B",
        "caps",
        json!({"5h": [{"from": 0, "to": 1200, "v": 90}, {"from": 1200, "to": 1380, "v": 0}, {"from": 1380, "to": 1440, "v": 90}]}),
    );
    let f = [acct("A", 95.0), acct("B", 10.0), acct("C", 10.0)];
    let at = DAY + 20 * 3600 + 30 * 60;
    let d = run(&s, &sig("A", &[]), &f, at);
    assert_eq!(used(&d), "C");
    assert!(
        d.tn.is_some_and(|n| n <= DAY + 23 * 3600),
        "23:00 那条边界是策略约的时刻：{:?}",
        d.tn
    );
    assert_eq!(used(&run(&s, &sig("A", &[]), &f, DAY + 23 * 3600)), "B");
}

/// ★ 耗尽后启用的号只在节点上换走：其余的号被拒到期那一刻（已知节点）才换回去，之前一发都不换。
#[test]
fn s29_leaving_a_fallback_happens_only_at_a_known_node() {
    let mut s = base();
    fallback(&mut s, "B");
    let f = [
        refused(acct("A", 50.0), T + 30 * MIN),
        acct("B", 10.0),
        acct("C", 95.0),
    ];
    let d = run(&s, &sig("B", &[]), &f, T);
    assert_eq!((used(&d), d.tn), ("B", Some(T + 30 * MIN)));
    assert_eq!(used(&run(&s, &sig("B", &[]), &f, T + 30 * MIN - 1)), "B");
    assert_eq!(used(&run(&s, &sig("B", &[]), &f, T + 30 * MIN)), "A");
}

/// ★ #32 不来回换：余量多的权重高，强制切换阈值只有 5%（阈值本身几乎没有回差）。
/// 别的会话一直在用 B：它的窗口常开着、用了一截，跟 A 重置的时刻挨着。这个会话用哪个号，哪个号就多涨这个会话的那一份。
/// 换到 B（先重置、余量多）以后，A 的余量很快就又超过 B —— 只靠「重置得晚的号权重超不过在用的号」才不换回去。
/// 逐发每分钟判一次，走 12 小时：换号次数有上限、两次换号不挨着。
#[test]
fn s32_never_flip_flops() {
    let s = json!({
        "caps": {"5h": [{"from": 0, "to": 1440, "v": 90}]}, "capKind": "hard", "force": 5,
        "accounts": [{"id": "A"}, {"id": "B"}]
    });
    let ours = 0.5;
    let other = |id: &str| if id == "B" { 0.3 } else { 0.0 };
    let mut f = vec![with_reset("A", 40.0, 120), with_reset("B", 30.0, 100)];
    let (mut sigma, mut using, mut sw) = (sig("A", &[]), Some("A".to_string()), Vec::new());
    let mut t = T;
    while t < T + 12 * 3600 {
        let d = judge(&sigma, &f, &s, by_left(), clock(t), t, &[]);
        sigma = d.sigma.clone();
        let now = match &d.pick {
            Pick::Use(a) => Some(a.clone()),
            Pick::Hold { .. } => None,
        };
        if now.is_some() && now != using {
            sw.push((t, now.clone().unwrap_or_default()));
        }
        if now.is_some() {
            using = now.clone();
        }
        // 走一分钟：在用的号多涨这个会话的那一份；有人在用的号窗口开着，到点重置、接着计。
        for x in f.iter_mut() {
            let mine = now.as_deref() == Some(x.id.as_str());
            let r = other(&x.id) + if mine { ours } else { 0.0 };
            let w = x.w("5h");
            if w.resets.is_some_and(|z| z <= t + MIN) {
                w.used = 0.0;
                w.resets = None;
            }
            if r > 0.0 && w.resets.is_none() {
                w.resets = Some(t + MIN + w.span);
            }
            if w.resets.is_some() {
                w.used = (w.used + r).min(100.0);
            }
        }
        t += MIN;
    }
    assert!(sw.len() >= 3, "本条在空转：{sw:?}");
    assert!(sw.len() <= 8, "12 小时换了 {} 次：{sw:?}", sw.len());
    assert!(
        sw.windows(2).all(|w| w[1].0 - w[0].0 >= 30 * MIN),
        "两次换号挨得太近：{sw:?}"
    );
}

// ── 后：只测后端积木 ────────────────────────────────────────────────────────────

#[test]
fn s05_a_broken_strategy_falls_back_to_the_current_or_the_first_sendable() {
    let p = Fixed {
        broken: true,
        ..Fixed::default()
    };
    let f = [acct("A", 10.0), acct("B", 10.0)];
    let d = judge(&sig("B", &[]), &f, &base(), &p, 0, T, &[]);
    assert_eq!(used(&d), "B", "此刻的号发得出去就照用");
    assert!(d.strategy_error.is_some());
    let f = [acct("A", 10.0), refused(acct("B", 10.0), T + 60)];
    assert_eq!(
        used(&judge(&sig("B", &[]), &f, &base(), &p, 0, T, &[])),
        "A"
    );
}

/// ★ 策略出错走兜底时也照头里的设置：号列表里此刻上限为 0 的号（那一行另设的 · 总体的；`{start: true}` 那一行指开会话的号）不挑，
/// 在用的号上限为 0 也换走；都为 0 ⇒ 停发。
#[test]
fn s39_a_broken_strategy_never_falls_back_to_a_zero_cap_account() {
    let p = Fixed {
        broken: true,
        ..Fixed::default()
    };
    let zero = json!({"5h": [{"from": 0, "to": 1440, "v": 0}]});
    let mut s = base();
    set_row(&mut s, "A", "caps", zero.clone());
    let f = [
        acct("A", 10.0),
        refused(acct("B", 10.0), T + 60),
        acct("C", 10.0),
    ];
    let d = judge(&sig("B", &[]), &f, &s, &p, 0, T, &[]);
    assert!(d.strategy_error.is_some());
    assert_eq!(used(&d), "C", "A 上限 0，不当兜底：{d:?}");
    let f = [acct("A", 10.0), acct("B", 10.0), acct("C", 10.0)];
    assert_eq!(
        used(&judge(&sig("A", &[]), &f, &s, &p, 0, T, &[])),
        "B",
        "在用的号上限 0 ⇒ 换走"
    );
    // 只在某一段为 0：那一段里跳过，段外照常。
    let mut s = base();
    set_row(
        &mut s,
        "A",
        "caps",
        json!({"5h": [{"from": 0, "to": 600, "v": 90}], "7d": [{"from": 600, "to": 1440, "v": 0}]}),
    );
    assert_eq!(used(&judge(&sig("A", &[]), &f, &s, &p, 900, T, &[])), "B");
    assert_eq!(used(&judge(&sig("A", &[]), &f, &s, &p, 300, T, &[])), "A");
    // `{start: true}` 那一行指开会话的号（sig 的 start ＝ A）。
    let mut s = base();
    s["accounts"] = json!([{"start": true, "caps": zero.clone()}, {"id": "B"}, {"id": "C"}]);
    assert_eq!(used(&judge(&sig("A", &[]), &f, &s, &p, 0, T, &[])), "B");
    // 总体上限 0 ⇒ 一个都不挑，停发。
    let mut s = base();
    s["caps"] = zero;
    let d = judge(&sig("A", &[]), &f, &s, &p, 0, T, &[]);
    assert!(matches!(d.pick, Pick::Hold { .. }), "{d:?}");
}

#[test]
fn s12_a_dragged_entry_that_cannot_be_used_is_skipped() {
    let p = Fixed {
        order: vec!["B", "C"],
        ..Fixed::default()
    };
    // 拖出来的照 `named` 判：本地记的被拒不挡，挡得住的是需登录 · 用满。
    let f = [
        login(acct("A", 10.0)),
        login(acct("B", 10.0)),
        acct("C", 10.0),
    ];
    let d = judge(&sig("A", &["A", "B", "C"]), &f, &base(), &p, 0, T, &[]);
    assert_eq!(
        (used(&d), d.sigma.temp.clone(), d.skipped.clone()),
        ("C", vec!["C".to_string()], vec!["B".to_string()])
    );
    assert!(d.from_temp);
}

#[test]
fn s13_a_dragged_entry_stays_until_it_cannot_be_sent() {
    let f = [acct("A", 10.0), acct("B", 10.0), acct("C", 10.0)];
    let drop = Fixed {
        order: vec!["A", "B"],
        ..Fixed::default()
    };
    let d = judge(&sig("C", &["C"]), &f, &base(), &drop, 0, T, &[]);
    assert_eq!(
        (used(&d), d.sigma.temp.clone()),
        ("C", vec!["C".to_string()]),
        "策略不列它也照留"
    );
    // 本地记着被拒：钉住的号照发（上游会再说一遍），不换。
    let f = [
        acct("A", 10.0),
        acct("B", 10.0),
        refused(acct("C", 10.0), T + 3600),
    ];
    let d = judge(&d.sigma, &f, &base(), &drop, 0, T + MIN, &[]);
    assert_eq!(used(&d), "C", "本地记的被拒挡不住钉住的号");
    let f = [acct("A", 10.0), acct("B", 10.0), login(acct("C", 10.0))];
    let d = judge(&d.sigma, &f, &base(), &drop, 0, T + 2 * MIN, &[]);
    assert_eq!(used(&d), "A", "用不上了（需登录）才照策略换");
    assert!(d.sigma.temp.is_empty());
}

/// ★ 手动选的号压过策略的号列表：「现在用」一个策略不列的号（发得出去）⇒ 下一判还是它；用不了了才照策略换；
/// 拖出来的先后里策略不列的号，到该换那一刻照样先用。
#[test]
fn s38_a_manual_account_outside_the_strategy_list_is_really_used() {
    let p = Fixed {
        order: vec!["A", "B"],
        ..Fixed::default()
    };
    let f = [acct("A", 10.0), acct("B", 10.0), acct("Z", 10.0)];
    let s = now_use(&sig("A", &[]), &f, T, "Z").expect("Z 发得出去");
    let d = judge(&s, &f, &base(), &p, 0, T, &[]);
    assert_eq!(
        used(&d),
        "Z",
        "「现在用」的 Z 不在策略的号列表里，照留：{d:?}"
    );
    assert!(d.from_temp);
    let d = judge(&d.sigma, &f, &base(), &p, 0, T + MIN, &[]);
    assert_eq!(used(&d), "Z", "再判一次也不换回");
    let gone = [
        acct("A", 10.0),
        acct("B", 10.0),
        with_win(acct("Z", 100.0), "5h", |w| w.resets = Some(T + 3600)),
    ];
    let d = judge(&d.sigma, &gone, &base(), &p, 0, T + 2 * MIN, &[]);
    assert_eq!(used(&d), "A", "Z 用满了 ⇒ 照策略换");
    // 拖出来的先后：在用的 A 用不了 ⇒ 先用拖出来的 Z（策略不列它），不跳过它去选 B。
    let f = [
        refused(acct("A", 10.0), T + 3600),
        acct("B", 10.0),
        acct("Z", 10.0),
    ];
    let d = judge(&sig("A", &["Z", "B"]), &f, &base(), &p, 0, T, &[]);
    assert_eq!(
        (used(&d), d.skipped.clone()),
        ("Z", Vec::<String>::new()),
        "{d:?}"
    );
    // 手动选的号在策略的号列表里、只是排在后面：照留。
    let p = Fixed {
        order: vec!["B", "A"],
        ..Fixed::default()
    };
    let f = [acct("A", 10.0), acct("B", 10.0)];
    let d = judge(&sig("A", &["A"]), &f, &base(), &p, 0, T, &[]);
    assert_eq!(used(&d), "A");
}

/// 编辑器那一份策略（分号经积木 `lib::share`）。
fn editor() -> &'static Sample {
    static F: OnceLock<Sample> = OnceLock::new();
    F.get_or_init(|| {
        Sample(
            script::parse(crate::accounts::rotation::setup::editor::SOURCE)
                .expect("编辑器那一份读得懂"),
        )
    })
}

/// ★ 钉住的号本地记着被拒：核心照留，交给策略的那一格 `keep` 也说留，积木的「留」照它 ⇒ 码 `stay`，不当被迫换另找地方。
#[test]
fn a_pinned_account_refused_here_stays_in_the_lib_split_too() {
    let s = json!({"accounts": [{"id": "A"}, {"id": "B"}], "smart": false});
    let f = [refused(acct("A", 10.0), T + 3600), acct("B", 10.0)];
    let d = judge(&sig("A", &["A"]), &f, &s, editor(), clock(T), T, &[]);
    assert_eq!(used(&d), "A", "{d:?}");
    assert_eq!(
        d.why.as_ref().and_then(|w| w["code"].as_str()),
        Some("stay"),
        "积木与核心对这条会话同一个结论：{d:?}"
    );
    // 钉住的号需登录了 ⇒ 两边都不留。
    let f = [login(acct("A", 10.0)), acct("B", 10.0)];
    let d = judge(&sig("A", &["A"]), &f, &s, editor(), clock(T), T, &[]);
    assert_eq!(used(&d), "B", "{d:?}");
    assert_ne!(
        d.why.as_ref().and_then(|w| w["code"].as_str()),
        Some("stay")
    );
}

/// ★ 会话的顺序照实际执行的那一份：拖出来的号本地记着被拒，照 `named` 排在接下来（一判真会挑它）、`ready`；
/// 不在拖出来的先后里、只是本地被拒的号沉底。
#[test]
fn a_dragged_account_refused_here_is_next_in_the_lineup() {
    let p = Fixed {
        order: vec!["A", "C"],
        ..Fixed::default()
    };
    let f = [
        acct("A", 10.0),
        refused(acct("B", 10.0), T + 3600),
        acct("C", 10.0),
        refused(acct("D", 10.0), T + 3600),
    ];
    let one = sig("A", &["B"]);
    let d = judge(&one, &f, &base(), &p, 0, T, &[]);
    let seat = &d.d.seats[0];
    assert_eq!(
        lineup_of("", "A", &[], seat, &f, T),
        ["A", "B", "C", "D"],
        "{d:?}"
    );
    let ready = |a: &str| super::ready("", &[], &seat.temp, &f, a, T);
    assert!(ready("B") && ready("C"));
    assert!(!ready("D"), "没拖出来的本地被拒照沉底");
    // 在用的 A 用满了 ⇒ 一判挑的正是排在第二格的 B。
    let f2 = [
        with_win(acct("A", 100.0), "5h", |w| w.resets = Some(T + 7200)),
        f[1].clone(),
        f[2].clone(),
        f[3].clone(),
    ];
    let d = judge(&one, &f2, &base(), &p, 0, T, &[]);
    assert_eq!(used(&d), "B");
}

/// ★ 「现在用」被挡时回的是它又照发得了的那一刻：本地记的被拒到几点不算（被拒比用满晚到期也照用满那一窗的重置）。
#[test]
fn use_now_refused_says_when_it_could_be_named_again() {
    let f = [
        acct("A", 10.0),
        refused(
            with_win(acct("B", 100.0), "5h", |w| w.resets = Some(T + 3600)),
            T + 7200,
        ),
    ];
    assert_eq!(
        now_use(&sig("A", &[]), &f, T, "B").err(),
        Some(Some(T + 3600))
    );
}

/// 判据用的假策略：先后照此刻在用的是谁（`by_current[在用的号]`，没写 ⇒ `rest`）。
struct ByCurrent {
    by_current: Vec<(&'static str, Vec<&'static str>)>,
    rest: Vec<&'static str>,
    calls: std::cell::Cell<usize>,
}

impl Strategy for ByCurrent {
    fn decide(&self, ctx: &Pool) -> Result<Verdict, Fail> {
        self.calls.set(self.calls.get() + 1);
        let o = self
            .by_current
            .iter()
            .find(|(c, _)| *c == ctx.members[0].current)
            .map_or(&self.rest, |(_, o)| o);
        Ok(Verdict {
            plan: plan_all(ctx, o),
            ..Verdict::default()
        })
    }
}

/// ★ 一判只叫策略一次：换了号不再照新的在用号问一遍（策略对着新换上的号要另一个，也等下一个节点再判）。
#[test]
fn s37_a_turn_asks_the_strategy_once_even_when_it_switches() {
    let p = ByCurrent {
        by_current: vec![("B", vec!["C", "B"]), ("C", vec!["C", "B"])],
        rest: vec!["B", "C"],
        calls: Default::default(),
    };
    let f = [
        refused(acct("A", 10.0), T + 3600),
        acct("B", 10.0),
        acct("C", 10.0),
    ];
    let d = judge(&sig("A", &[]), &f, &base(), &p, 0, T, &[]);
    assert_eq!(used(&d), "B", "照这一判交的先后：{d:?}");
    assert_eq!(p.calls.get(), 1, "一判只问一次");
}

#[test]
fn s21_use_now_only_refuses_what_cannot_be_sent() {
    let f = [
        acct("A", 10.0),
        with_win(acct("B", 100.0), "5h", |w| w.resets = Some(T + 3600)),
        acct("C", 95.0),
    ];
    assert_eq!(
        now_use(&sig("A", &[]), &f, T, "B").err(),
        Some(Some(T + 3600))
    );
    let s = now_use(&sig("A", &[]), &f, T, "C").expect("C 只是到了策略的上限，照换");
    assert_eq!(
        (s.current.as_str(), s.temp.clone()),
        ("C", vec!["C".to_string()])
    );
}

#[test]
fn s23_simulation_stops_at_the_event_cap() {
    let p = Fixed {
        order: vec!["A"],
        wake_at: None,
        ..Fixed::default()
    };
    struct Every(Fixed);
    impl Strategy for Every {
        fn decide(&self, c: &Pool) -> Result<Verdict, Fail> {
            let mut v = self.0.decide(c)?;
            v.wake_at = Some(c.now + 60);
            Ok(v)
        }
    }
    let tl = sim(
        &sig("A", &[]),
        &[acct("A", 1.0)],
        &base(),
        &Every(p),
        &clock,
        T,
        T + 30 * 86_400,
    );
    assert!(tl.truncated);
    assert_eq!(
        tl.nodes.len(),
        crate::accounts::rotation::rules::simulate::MAX_EVENTS
    );
}

#[test]
fn s24_turn_is_pure() {
    let f = [acct("A", 95.0), acct("B", 10.0), acct("C", 10.0)];
    assert_eq!(
        run(&base(), &sig("A", &["B"]), &f, T),
        run(&base(), &sig("A", &["B"]), &f, T)
    );
}

#[test]
fn s27_a_refused_send_skips_what_was_tried() {
    let f = [acct("A", 10.0), acct("B", 10.0), acct("C", 10.0)];
    let p = Fixed {
        order: vec!["B", "A", "C"],
        ..Fixed::default()
    };
    let d = judge(&sig("B", &[]), &f, &base(), &p, 0, T, &["B".to_string()]);
    assert_eq!(used(&d), "A");
}

/// ★ #30 按时刻叫醒：策略约的时刻就是下一个节点；推演在那一刻多一个事件。
#[test]
fn s30_a_wake_at_becomes_the_next_node() {
    let p = Fixed {
        order: vec!["A"],
        wake_at: Some(T + 600),
        ..Fixed::default()
    };
    let f = [acct("A", 10.0)];
    assert_eq!(
        judge(&sig("A", &[]), &f, &base(), &p, 0, T, &[]).tn,
        Some(T + 600)
    );
    let tl = sim(&sig("A", &[]), &f, &base(), &p, &clock, T, T + 900);
    assert!(tl.nodes.contains(&(T + 600)), "{:?}", tl.nodes);
}

/// ★ #31 按读数叫醒：在用的号读数按用速换算成时刻（80 → 90、每分 1 ⇒ 10 分钟后）。
#[test]
fn s31_a_wake_on_reading_becomes_a_time_in_the_simulation() {
    let p = Fixed {
        order: vec!["B"],
        wake_when: vec![WakeWhen {
            acct: "B".into(),
            w: "5h".into(),
            used_at_least: 90.0,
        }],
        ..Fixed::default()
    };
    let b = with_win(acct("B", 80.0), "5h", |w| {
        w.rate = Some(1.0);
        w.resets = Some(T + 5 * 3600);
    });
    let tl = sim(&sig("B", &[]), &[b], &base(), &p, &clock, T, T + 3600);
    assert!(tl.nodes.contains(&(T + 600)), "{:?}", tl.nodes);
}

/// 本会话量出来的用速（折合输入 token / 分）。
fn pacing(current: &str, pace: f64) -> Lone {
    Lone {
        me: Me {
            pace: Some(pace),
            ..Me::default()
        },
        ..sig(current, &[])
    }
}

/// ★ 推演里在用的号量不到用速（刚换过来）、本会话的用速与这个号 1% ≈ 多少量得到 ⇒ 照本会话那一份涨：
/// 50% · 1% ≈ 10 万 · 本会话每分 20 万 ⇒ 2 点 / 分 ⇒ 25 分钟后到 100、换到下一个号；不再一格不涨、一直用下去。
#[test]
fn s32_the_simulation_charges_this_session_to_the_account_it_is_on() {
    let p = Fixed {
        order: vec!["A", "B"],
        ..Fixed::default()
    };
    let open = |id: &str, used: f64| {
        with_win(acct(id, used), "5h", |w| {
            w.away = Some(0.0);
            w.resets = Some(T + 4 * 3600);
            w.per_pct = Some(100_000);
        })
    };
    let f = [open("A", 50.0), open("B", 0.0)];
    let tl = sim(
        &pacing("A", 200_000.0),
        &f,
        &base(),
        &p,
        &clock,
        T,
        T + 3600,
    );
    let sw = tl.lines[0].switches();
    assert!(
        sw.first()
            .is_some_and(|(at, a)| a == "B" && at.abs_diff(T + 25 * MIN) <= TOL),
        "{sw:?}"
    );
    assert!(
        !tl.lines[0].uses[0].cap_unknown,
        "{:?}",
        tl.lines[0].uses[0]
    );
}

/// ★ 推演画整池：同上那组号，池里两条会话都在 A（各每分 20 万）⇒ A 每分涨 4 点、12.5 分钟后到 100，两条都换到 B；
/// 每条会话一行，取哪条看哪条。
#[test]
fn the_simulation_charges_every_member_on_an_account() {
    let p = Fixed {
        order: vec!["A", "B"],
        ..Fixed::default()
    };
    let open = |id: &str, used: f64| {
        with_win(acct(id, used), "5h", |w| {
            w.away = Some(0.0);
            w.resets = Some(T + 4 * 3600);
            w.per_pct = Some(100_000);
        })
    };
    let f = [open("A", 50.0), open("B", 0.0)];
    let one = pacing("A", 200_000.0);
    let mut pool = one.pool(&f, &base(), clock(T), T, &[]);
    let mut second = pool.members[0].clone();
    second.sid = "t".into();
    pool.members.push(second);
    let tl = simulate(&pool, &p, &clock, T + 3600);
    assert_eq!(tl.lines.len(), 2, "{tl:?}");
    for sid in [SID, "t"] {
        let sw = tl.line(sid).expect("每条会话一行").switches();
        assert!(
            sw.first()
                .is_some_and(|(at, a)| a == "B" && at.abs_diff(T + 12 * MIN + 30) <= TOL),
            "{sid}：{sw:?}"
        );
    }
}

/// ★ 推演里换走以后，那个号只照别的会话压在它上面的涨：A 每分 3 点里别的会话占 1 点、本会话 2 点；
/// 10 分钟后策略换到 B ⇒ A（80%）之后每分 1 点，20 分钟后才到 100（照旧的 3 点 ⇒ 7 分钟）。
#[test]
fn s33_an_account_left_behind_keeps_only_the_others_load() {
    struct Then;
    impl Strategy for Then {
        fn decide(&self, c: &Pool) -> Result<Verdict, Fail> {
            let order = if c.now < T + 10 * MIN {
                ["A", "B"]
            } else {
                ["B", "A"]
            };
            Fixed {
                order: order.to_vec(),
                wake_at: (c.now < T + 10 * MIN).then_some(T + 10 * MIN),
                ..Fixed::default()
            }
            .decide(c)
        }
    }
    let a = with_win(acct("A", 50.0), "5h", |w| {
        w.away = Some(1.0);
        w.resets = Some(T + 4 * 3600);
        w.rate = Some(3.0);
        w.per_pct = Some(100_000);
    });
    let b = with_win(acct("B", 0.0), "5h", |w| {
        w.away = Some(0.0);
        w.resets = Some(T + 4 * 3600);
        w.per_pct = Some(1_000_000);
    });
    let tl = sim(
        &pacing("A", 200_000.0),
        &[a, b],
        &base(),
        &Then,
        &clock,
        T,
        T + 3600,
    );
    let lane = &tl.lanes.iter().find(|(id, _)| id == "A").expect("A").1;
    let full = lane.iter().find(|s| !s.sendable).map(|s| s.from);
    assert!(
        full.is_some_and(|at| at.abs_diff(T + 30 * MIN) <= TOL),
        "{lane:?}"
    );
}

// ── #22 一致性：推演说的下一次换号 ＝ 逐发判出来的那一次（照列表先后 ＋ 积木库） ─────────

/// 一个请求间隔（每分钟一发）＋ 推演里到点时刻向上取整的那一秒。
const TOL: u64 = 61;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn upto(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn group(seed: u64) -> (Value, Vec<Acct>, Lone) {
    let mut g = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let n = 3 + g.upto(6) as usize;
    let ids: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
    let seg = |g: &mut Rng| -> Value {
        if g.upto(3) == 0 {
            let a = 60 * (1 + g.upto(20));
            let b = (a + 60 * (1 + g.upto(3))).min(1440);
            json!([{"from": 0, "to": a, "v": 80 + g.upto(20)}, {"from": a, "to": b, "v": g.upto(2) * 50}, {"from": b, "to": 1440, "v": 80 + g.upto(20)}])
        } else {
            json!([{"from": 0, "to": 1440, "v": 70 + g.upto(30)}])
        }
    };
    let rows: Vec<Value> = ids
        .iter()
        .map(|a| {
            let mut r = json!({"id": a});
            if g.upto(3) == 0 {
                r["caps"] = json!({"5h": seg(&mut g)});
            }
            if g.upto(3) == 0 {
                r["fallback"] = json!(true);
                r["delay"] = json!([0, 0, 10, 30][g.upto(4) as usize]);
                if g.upto(2) == 0 {
                    r["stint"] = json!(10 + g.upto(30));
                }
            }
            r
        })
        .collect();
    let s = json!({
        "caps": {"5h": seg(&mut g), "7d": [{"from": 0, "to": 1440, "v": 95}]},
        "capKind": if g.upto(2) == 0 { "soft" } else { "hard" },
        "accounts": rows
    });
    let f: Vec<Acct> = ids
        .iter()
        .map(|a| {
            // 取数的先后照旧（同一个种子出同一组号）：两窗用量 · 两窗重置 · 被拒 · 两窗用速。
            let used = [g.upto(90) as f64, g.upto(60) as f64];
            let resets = [
                Some(T + 60 + g.upto(5 * 3600)),
                Some(T + 3600 + g.upto(6 * 86_400)),
            ];
            let refused_until = (g.upto(5) == 0).then(|| T + g.upto(3 * 3600));
            let rate = [
                Some(0.2 + g.upto(18) as f64 / 10.0),
                Some(0.01 + g.upto(10) as f64 / 100.0),
            ];
            let mut x = Acct {
                refused_until,
                ..acct(a, used[0])
            };
            for (i, k) in ["5h", "7d"].into_iter().enumerate() {
                let w = x.w(k);
                (w.used, w.resets, w.rate) = (used[i], resets[i], rate[i]);
            }
            x
        })
        .collect();
    let temp: Vec<String> = ids.iter().filter(|_| g.upto(4) == 0).cloned().collect();
    let sigma = Lone {
        start: ids[0].clone(),
        current: ids[0].clone(),
        temp,
        ..Lone::default()
    };
    (s, f, sigma)
}

/// 照估计往前走一分钟（同推演：量得到用速的号照它涨（窗口开着的）· 到点重置 · 被拒到期 · 开始用时窗口开始计时；重置落在这一分钟里照拆开算）。
fn step(f: &mut [Acct], using: Option<&str>, t: u64, dt: u64) {
    for x in f.iter_mut() {
        let in_use = using == Some(x.id.as_str());
        for w in x.windows.values_mut() {
            let rate = w.rate.unwrap_or(0.0);
            if in_use && w.resets.is_none_or(|r| r <= t) {
                w.used = standing::used_now(w, t);
                w.resets = Some(t + w.span);
            }
            match w.resets {
                Some(r) if r <= t + dt => {
                    if in_use {
                        w.used = rate * (t + dt - r) as f64 / 60.0;
                        w.resets = Some(r + w.span);
                    } else {
                        w.used = 0.0;
                        w.resets = None;
                    }
                }
                Some(_) => w.used += rate * dt as f64 / 60.0,
                None => {}
            }
        }
        if x.refused_until.is_some_and(|u| u <= t + dt) {
            x.refused_until = None;
        }
    }
}

/// 推演里预计那一刻前后一个间隔以内还有别的节点 ⇒ 逐发那一边分不出先后。
fn crowded(tl: &Timeline, at: u64) -> bool {
    tl.nodes.iter().any(|n| *n != at && n.abs_diff(at) <= TOL)
}

/// 逐发（每分钟一发）判；每过一个节点、每次真换号都重推一次（同真用）：推演说的下一次换号与真的那一次号相同、时刻差 ≤ 一个间隔
/// （换到的号有启用延迟 ⇒ 两个）。挤在一起分不出先后的单数出来。回（比过几次，挤的几次，比过的里强制切换的几次）。
fn consistent(
    s: &Value,
    f0: &[Acct],
    sigma0: &Lone,
    p: &dyn Strategy,
    label: &str,
) -> (usize, usize, usize) {
    let delay = |a: &str| {
        s["accounts"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["id"] == a && r["delay"].as_u64().unwrap_or(0) > 0)
    };
    let (mut f, mut sigma, mut t) = (f0.to_vec(), sigma0.clone(), T);
    let mut using = Some(sigma.current.clone());
    let fresh = |sigma: &Lone, f: &[Acct], t: u64| sim(sigma, f, s, p, &clock, t, t + 12 * 3600);
    // 推演说的换号时刻 pt 落在上一发与这一发之间（逐发每分钟才判一次，一个间隔里先后发生的两件事分不出）：
    // 把上一发的事实照估计推到 pt、在 pt 真判一次 —— 判出来就是推演说的那个号 ⇒ 两边一致，只是逐发看不见那一刻。
    let between = |last: &Option<(Vec<Acct>, u64, Option<String>)>,
                   sigma_in: &Lone,
                   pt: u64,
                   t: u64,
                   pa: &str| {
        last.as_ref().is_some_and(|(fp, tp, up)| {
            *tp < pt && pt <= t && {
                let mut g = fp.clone();
                step(&mut g, up.as_deref(), *tp, pt - tp);
                matches!(&judge(sigma_in, &g, s, p, clock(pt), pt, &[]).pick, Pick::Use(x) if x == pa)
            }
        })
    };
    let mut tl = fresh(&sigma, &f, t);
    let mut next_node = judge(&sigma, &f, s, p, clock(t), t, &[]).tn;
    let (mut checked, mut crowd, mut forced) = (0, 0, 0);
    // 上一发那一刻的状态（事实 · 时刻 · 在用的号）与这一判之前的会话状态：推演说的换号落在两发之间时，照那一刻真判一次。
    let mut last: Option<(Vec<Acct>, u64, Option<String>)> = None;
    while t < T + 4 * 3600 && checked + crowd < 4 {
        let sigma_in = sigma.clone();
        let d = judge(&sigma, &f, s, p, clock(t), t, &[]);
        assert!(
            d.strategy_error.is_none(),
            "{label}：{t} 策略出错 {:?}，走了兜底 —— 比的不是同一份策略",
            d.strategy_error
        );
        sigma = d.sigma.clone();
        let now_using = match &d.pick {
            Pick::Use(a) => Some(a.clone()),
            Pick::Hold { .. } => None,
        };
        let mut refresh = next_node.is_some_and(|n| t >= n);
        if let Some(a) = &now_using {
            if using.as_deref().is_some_and(|u| u != a) {
                let (pt, pa) = tl.lines[0]
                    .switches()
                    .first()
                    .cloned()
                    .unwrap_or_else(|| panic!("{label}：{t} 真换到 {a}，推演没说会换"));
                let tol = if delay(a) { 2 * TOL } else { TOL };
                if pa == *a && t.abs_diff(pt) <= tol {
                    checked += 1;
                    forced += usize::from(d.why.as_ref().is_some_and(|w| w["text"] == "强制切换"));
                } else if crowded(&tl, pt) || between(&last, &sigma_in, pt, t, &pa) {
                    crowd += 1;
                } else {
                    let near: Vec<String> = tl.lines[0]
                        .uses
                        .iter()
                        .filter(|u| u.to + 600 >= pt && u.from <= t + 600)
                        .map(|u| format!("{}–{} {:?}", u.from, u.to, u.pick))
                        .collect();
                    panic!(
                        "{label}：真 {t} 换到 {a} · 推演 {pt} 换到 {pa}，差 {} 秒；推演那几段：{near:?}；起点 {:?}",
                        t.abs_diff(pt),
                        tl.lines[0].uses.first().map(|u| u.from)
                    );
                }
                refresh = true;
            }
            using = Some(a.clone());
        }
        if refresh {
            tl = fresh(&sigma, &f, t);
            next_node = d.tn;
        }
        last = Some((f.clone(), t, now_using.clone()));
        step(&mut f, now_using.as_deref(), t, 60);
        t += 60;
    }
    (checked, crowd, forced)
}

/// #22 跑 `seeds` 那几组（照列表先后）：回（比过几次，挤的几次）。
fn s22_groups(seeds: &[u64]) -> (usize, usize) {
    let (mut total, mut crowd, n) = (0, 0, seeds.len());
    for &seed in seeds {
        let (s, f, sigma) = group(seed);
        let (c, k, _) = consistent(&s, &f, &sigma, by_list(), &format!("第 {seed} 组"));
        total += c;
        crowd += k;
    }
    assert!(total > n, "{n} 组里只比到 {total} 次换号 —— 本条在空转");
    assert!(
        crowd * 20 <= total,
        "挤在一起分不出先后的有 {crowd} 次（比过 {total} 次），超过 5%"
    );
    (total, crowd)
}

/// #26 跑 `n` 组：强制切换（余量多的权重高 ＋ 强制切换阈值 25% ＋ 权重容差 10%）。耗尽后启用的号不起强制切换，这里都去掉，
/// 换号就只有两种：用满了照先后换 · 权重交叉、强制切换（靠策略约的按时刻 · 按读数叫醒，推演才知道那一刻）。
/// 跑 `seeds` 那几组，回（比过几次，挤的几次，其中强制切换几次）。
fn s26_groups(seeds: &[u64]) -> (usize, usize, usize) {
    let (mut total, mut crowd, mut forced) = (0, 0, 0);
    for &seed in seeds {
        let (c, k, x) = s26_one(seed);
        total += c;
        crowd += k;
        forced += x;
    }
    assert!(total >= seeds.len(), "比到的换号太少：{total}");
    assert!(crowd * 20 <= total.max(20), "挤在一起的有 {crowd} 次");
    // 下限是「比到的强制切换够多」那一层：11-05 实测 500 组 205 / 1101（18.6%，11-02 拆包之前就是这个数，门禁那时跑零条没露出来）。
    assert!(
        forced * 6 >= total,
        "比过的 {total} 次换号里强制切换只有 {forced} 次 —— 本条比的不是强制切换"
    );
    (total, crowd, forced)
}

fn s26_one(seed: u64) -> (usize, usize, usize) {
    let (mut s, f, sigma) = group(seed);
    for r in s["accounts"].as_array_mut().expect("accounts") {
        let r = r.as_object_mut().expect("一行");
        for k in ["fallback", "delay", "stint"] {
            r.remove(k);
        }
    }
    s["force"] = json!(25);
    s["close"] = json!(10);
    consistent(
        &s,
        &f,
        &sigma,
        by_left(),
        &format!("第 {seed} 组（余量 · 强制切换）"),
    )
}

/// #36 跑 `n` 组：耗尽后启用的号照余量排（权重容差 10%），在用的那个用着用着被别的耗尽后启用的号超过 ⇒ 换。
/// 这一种换号也靠策略约的叫醒（500 组里第 19 组：没约时推演晚了 969 秒）。
fn s36_groups(n: u64) -> (usize, usize) {
    let (mut total, mut crowd) = (0, 0);
    for seed in 1..=n {
        let (c, k) = s36_one(seed);
        total += c;
        crowd += k;
    }
    assert!(crowd * 20 <= total.max(20), "挤在一起的有 {crowd} 次");
    (total, crowd)
}

fn s36_one(seed: u64) -> (usize, usize) {
    let (mut s, f, mut sigma) = group(seed);
    // 比的是策略照余量换号：拖出来的顺序选中的号是手动选的、发得出去就不换，这里不拖。
    sigma.temp.clear();
    for r in s["accounts"].as_array_mut().expect("accounts") {
        if r.get("delay").is_some() {
            r["delay"] = json!(0);
        }
    }
    s["force"] = json!(25);
    s["close"] = json!(10);
    let (c, k, _) = consistent(
        &s,
        &f,
        &sigma,
        by_left(),
        &format!("第 {seed} 组（余量 · 耗尽后启用）"),
    );
    (c, k)
}

/// 常规那一趟跑哪几组：从原先常规跑的那一批（#22 第 1–20 组 · #26 第 1–5 组）里挑出的最少几组，挑法两条都要满足：
/// · 那一批走到的策略分支（样例与积木库里每一个 `{…}` 块）· 判据这边的结局（比上 · 强制切换），这几组一样不少；
/// · 把策略里约叫醒的那几处逐一改坏（删一处按时刻 · 按读数的叫醒、关掉一段条件，共 20 处），那一批红的，这几组也红：
///   #22 第 13 组独一份接得住「单次用量上限那一读数」两处，#26 第 5 组独一份接得住「要用的号窗口还没开」两处。
/// 测试档的 Rhai 一组一到三秒，多跑的组不多走一个分支、不多接一处改坏，只多花时间；大样本照旧由下面 500 组那条在全量里跑。
/// 策略或积木库改了分支 ⇒ 照这个挑法重挑（挑的时候在判据里给每个块插一个打点、改坏的那几处逐一跑一遍）。
const S22_SEEDS: [u64; 3] = [13, 16, 19];
const S26_SEEDS: [u64; 3] = [1, 2, 5];

#[test]
fn s22_simulation_agrees_with_per_request_decisions() {
    // 策略跑在沙箱里（测试档的 Rhai 每判几毫秒），每组至多比 4 次；500 组那一版见下面那条（发布档、发版前的全量里跑）。
    s22_groups(&S22_SEEDS);
}

#[test]
fn s26_forced_switches_agree_with_per_request_decisions() {
    s26_groups(&S26_SEEDS);
}

/// ★ #26 第 357 组原样：七个号都在被用、各有用速，约交叉那一段往前看的那几步要在一判的运算量以内（超了 ⇒ 策略出错走兜底）。
#[test]
fn s26_many_moving_accounts_stay_within_the_operation_budget() {
    let (c, _, _) = s26_one(357);
    assert!(c >= 1, "本条在空转：只比到 {c} 次换号");
}

/// ★ #36 耗尽后启用的号照余量排（权重容差 10%）：在用的那个用着用着被超过就换，推演说的那一刻 ＝ 逐发那一刻。500 组里挑出来的两组原样：
/// · 第 19 组：五个号全是耗尽后启用的，在用的 a0 余量往下掉，a2 超出它 10% 的那一刻换；
/// · 第 302 组：在用的 a3 余量最高，a5 第二、a0 第三；a5 被别的会话用着、余量往下掉，降到跟 a0 同权以后，
///   a3 一掉进跟 a0 同权的那一档就换到号列表里排在前面的 a0 —— 要看的不只是在用的号自己的读数。
#[test]
fn s36_fallbacks_ranked_by_weight_switch_where_the_simulation_says() {
    for seed in [19, 302] {
        let (c, _) = s36_one(seed);
        assert!(c >= 2, "第 {seed} 组在空转：只比到 {c} 次换号");
    }
}

/// #22 · #26 · #36 的大样本（各 500 组）。测试档的 Rhai 太慢（100 组二十多分钟），所以不进常规那一趟：
/// 门禁的 `rotation-500` 格用 `perf` 档（发布档的优化、不做 LTO）单编单跑，只在全量里跑（`gate-affected` 改到轮换那几处时也跑）。
#[test]
#[ignore = "大样本：由门禁 rotation-500 格用 perf 档起"]
fn consistency_500_groups() {
    let all: Vec<u64> = (1..=500).collect();
    let (t22, k22) = s22_groups(&all);
    let (t26, k26, x26) = s26_groups(&all);
    let (t36, k36) = s36_groups(500);
    eprintln!("#22：比过 {t22} 次、挤的 {k22} 次 · #26：比过 {t26} 次、挤的 {k26} 次、强制切换 {x26} 次 · #36：比过 {t36} 次、挤的 {k36} 次");
}

/// ★ 开窗那一判只这一处（策略交的 `warm` 照它收，`quota-read` 每号的 `warm` 照它写）：
/// 按量号不发；发不出去的等到又发得出去；在计时的等到 5h 重置；没在计时（没见过窗 · 窗已过）⇒ 发。
#[test]
fn warm_verdict_is_judged_once_from_the_facts() {
    let open = |a: Acct, r: u64| with_win(a, "5h", |w| w.resets = Some(r));
    assert_eq!(
        warm_verdict(&acct("a", 0.0), T),
        WarmVerdict::Send(WarmWhy::NoWindow)
    );
    assert_eq!(
        warm_verdict(&open(acct("a", 0.0), T - 1), T),
        WarmVerdict::Send(WarmWhy::NoWindow)
    );
    assert_eq!(
        warm_verdict(&open(acct("a", 40.0), T + 600), T),
        WarmVerdict::Wait {
            until: Some(T + 600),
            why: WarmWhy::Ticking
        }
    );
    let mut api = acct("k", 0.0);
    api.api = true;
    assert_eq!(
        warm_verdict(&api, T),
        WarmVerdict::Wait {
            until: None,
            why: WarmWhy::Api
        }
    );
    assert_eq!(
        warm_verdict(&refused(open(acct("a", 20.0), T + 7200), T + 300), T),
        WarmVerdict::Wait {
            until: Some(T + 300),
            why: WarmWhy::Refused
        },
        "被拒着 ⇒ 等到被拒到期，不等 5h 重置"
    );
    let week = with_win(open(acct("a", 1.0), T + 60), "7d", |w| {
        w.used = 100.0;
        w.resets = Some(T + 9000);
    });
    assert_eq!(
        warm_verdict(&week, T),
        WarmVerdict::Wait {
            until: Some(T + 9000),
            why: WarmWhy::Full(1)
        }
    );
    let mut base = open(acct("a", 0.0), T - 1);
    base.barred = Some(crate::rotation::rules::Barred {
        why: crate::quota::facts::FactWhy::BaseUntouched,
        until: None,
    });
    assert_eq!(
        warm_verdict(&base, T),
        WarmVerdict::Wait {
            until: None,
            why: WarmWhy::BaseUntouched
        },
        "账号 0 不由 cc-monitor 续 ⇒ 等，不当需登录"
    );
}

/// ★ 开窗归核心：策略什么都不交，`turn` 也照事实交 `warm` —— 这一家的订阅号里判发的；
/// 在计时的 · 按量号 · 每个成员此刻上限都是 0 的号（用户说了不用）· 别家的号不给。
#[test]
fn the_core_warms_what_the_facts_say_without_the_strategy() {
    let ticking = with_win(acct("B", 30.0), "5h", |w| w.resets = Some(T + 600));
    let mut api = acct("K", 0.0);
    api.api = true;
    let mut other = acct("X", 0.0);
    other.agent = "elsewhere".into();
    let mut settings = base();
    settings["accounts"]
        .as_array_mut()
        .expect("accounts")
        .extend([
            json!({"id": "K"}),
            json!({"id": "Z", "caps": {"5h": [{"from": 0, "to": 1440, "v": 0}]}}),
        ]);
    let member = Member {
        sid: "s".into(),
        start: "B".into(),
        current: "B".into(),
        ..Member::default()
    };
    let pool = Pool {
        accounts: vec![acct("A", 0.0), ticking, api, acct("Z", 0.0), other],
        members: vec![member],
        settings,
        now: T,
        clock: clock(T),
        ..Pool::default()
    };
    let d = turn(
        &pool,
        &Fixed {
            order: vec!["B"],
            ..Fixed::default()
        },
    );
    assert_eq!(d.warm, vec!["A".to_string()], "只有 A：没在计时的订阅号");
    let broken = turn(
        &pool,
        &Fixed {
            broken: true,
            ..Fixed::default()
        },
    );
    assert_eq!(broken.warm, vec!["A".to_string()], "策略出错照样照事实开窗");
}

/// ★ 没有 5 小时窗的号不开窗；说不清的订阅号照发一次：回看期里没读过 ⇒ 发，读过仍说不清 ⇒ 等那一份读数满 7 天，不反复发。
#[test]
fn an_unknown_account_is_warmed_once_and_a_week_only_one_never() {
    let mut week_only = acct("b", 0.0);
    week_only.windows.clear();
    week_only.w("7d").used = 30.0;
    week_only.read_at = Some(T - 600);
    assert_eq!(
        warm_verdict(&week_only, T),
        WarmVerdict::Wait {
            until: None,
            why: WarmWhy::NoFive
        },
        "证据上只有 7d ⇒ 没有窗可开"
    );
    let mut month_only = acct("m", 0.0);
    month_only.windows.clear();
    month_only.w("30d").used = 10.0;
    assert_eq!(
        warm_verdict(&month_only, T),
        WarmVerdict::Wait {
            until: None,
            why: WarmWhy::NoFive
        },
        "证据上只有 30 天窗 ⇒ 没有窗可开"
    );
    let mut unknown = acct("n", 0.0);
    unknown.windows.clear();
    assert!(!unknown.known());
    assert_eq!(
        warm_verdict(&unknown, T),
        WarmVerdict::Send(WarmWhy::Unknown),
        "从没读到过 ⇒ 发一句才有事实"
    );
    unknown.read_at = Some(T - 8 * 86_400);
    assert_eq!(
        warm_verdict(&unknown, T),
        WarmVerdict::Send(WarmWhy::Unknown),
        "上一份读数已过 7 天 ⇒ 再发一次"
    );
    unknown.read_at = Some(T - 3600);
    assert_eq!(
        warm_verdict(&unknown, T),
        WarmVerdict::Wait {
            until: Some(T - 3600 + 7 * 86_400),
            why: WarmWhy::Unknown
        },
        "读过仍说不清 ⇒ 不反复发，等那一份满 7 天"
    );
    unknown.api = true;
    assert_eq!(
        warm_verdict(&unknown, T),
        WarmVerdict::Wait {
            until: None,
            why: WarmWhy::Api
        },
        "按量号照旧不发"
    );
}

/// ★ 会话的顺序：第一格在用的号；往下拖出来的 · 策略交的先后里用得了的；再照号的先后；用不了的与这个会话先不用的沉底。
#[test]
fn the_session_lineup_puts_the_unusable_last() {
    let facts = [
        acct("a", 10.0),
        refused(acct("b", 10.0), T + 600),
        acct("c", 10.0),
        acct("d", 10.0),
    ];
    let off = vec!["d".to_string()];
    assert_eq!(plain_lineup("", "c", &off, &facts, T), ["c", "a", "b", "d"]);
    assert!(usable("", &off, &facts, "a", T));
    assert!(!usable("", &off, &facts, "b", T), "被拒着");
    assert!(!usable("", &off, &facts, "d", T), "这个会话先不用");
    assert!(!usable("", &off, &facts, "x", T), "号列表里没有");
}

// ── 策略按家：一个会话只在本家号里排 ─────────────────────────────────────────

/// 判据里的两家（替身家 · 另一家）；名字只是路由名的样子。
const STAND_IN: &str = "stand-in";
const OTHER: &str = "other-agent";

fn of(agent: &str, a: Acct) -> Acct {
    Acct {
        agent: agent.into(),
        ..a
    }
}

/// 替身家的会话。
fn stand_in_sig(current: &str) -> Lone {
    Lone {
        agent: STAND_IN.into(),
        start: current.into(),
        current: current.into(),
        ..Lone::default()
    }
}

/// 两家各两个号：另一家 A · B，替身家 X · Y（另一家排在前）。
fn two_families() -> Vec<Acct> {
    vec![
        of(OTHER, acct("A", 10.0)),
        of(OTHER, acct("B", 10.0)),
        of(STAND_IN, acct("X", 10.0)),
        of(STAND_IN, acct("Y", 10.0)),
    ]
}

/// ★ 两家各两个号、会话是替身家的 ⇒ 会话的顺序只排替身家那两个（策略只看得见本家的号，由 `script_tests` 钉）。
#[test]
fn a_session_only_lines_up_its_own_agents_accounts() {
    let f = two_families();
    let p = Fixed {
        order: vec!["Y", "X"],
        ..Fixed::default()
    };
    let d = judge(&stand_in_sig("X"), &f, &base(), &p, clock(T), T, &[]);
    assert_eq!(used(&d), "Y");
    assert!(d.strategy_error.is_none() && d.fault.is_none());
    assert_eq!(
        lineup_of(STAND_IN, "Y", &[], &d.d.seats[0], &f, T),
        ["Y", "X"]
    );
    assert_eq!(plain_lineup(STAND_IN, "X", &[], &f, T), ["X", "Y"]);
    assert!(usable(STAND_IN, &[], &f, "Y", T));
    assert!(!usable(STAND_IN, &[], &f, "A", T), "别家的号");
}

/// ★ 策略给这条会话别家的号 ⇒ 只这一条兜底（带原因码，不算整池出错）：照兜底那份挑本家的号，兜底那份也只排本家的号。
#[test]
fn a_plan_with_another_agents_account_falls_back_for_that_session_only() {
    let mut f = two_families();
    f[2].w("5h").used = 100.0; // 替身家 X 用满了：兜底照号的先后挑本家的 Y
    let p = Fixed {
        order: vec!["A"],
        ..Fixed::default()
    };
    let d = judge(&stand_in_sig("X"), &f, &base(), &p, clock(T), T, &[]);
    assert!(d.strategy_error.is_none(), "{d:?}");
    assert_eq!(d.fault, Some(Fault::Foreign("A".into())), "{d:?}");
    assert_eq!(used(&d), "Y");
    assert!(
        d.order.iter().all(|a| a == "X" || a == "Y"),
        "{:?}",
        d.order
    );
}

// ── 整池：多个成员 ─────────────────────────────────────────────────────────

/// 池里一条会话：开会话在 A、在用 `current`。
fn mem(sid: &str, current: &str) -> Member {
    Member {
        sid: sid.into(),
        start: "A".into(),
        current: current.into(),
        ..Member::default()
    }
}

/// 号 A B C、成员照给的那几条的池子（此刻 T）。
fn pool3(members: Vec<Member>) -> Pool {
    Pool {
        accounts: vec![acct("A", 10.0), acct("B", 10.0), acct("C", 10.0)],
        members,
        settings: base(),
        now: T,
        clock: clock(T),
        ..Pool::default()
    }
}

/// 照给的那一份交回（记被问了几次、看到的成员）。
struct Gives {
    v: Verdict,
    calls: std::cell::Cell<usize>,
    saw: std::cell::RefCell<Vec<String>>,
}

impl Gives {
    fn new(v: Verdict) -> Self {
        Self {
            v,
            calls: Default::default(),
            saw: Default::default(),
        }
    }
}

impl Strategy for Gives {
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        self.calls.set(self.calls.get() + 1);
        *self.saw.borrow_mut() = pool.members.iter().map(|m| m.sid.clone()).collect();
        Ok(self.v.clone())
    }
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn picked(d: &Decision, sid: &str) -> Pick {
    d.seat(sid)
        .unwrap_or_else(|| panic!("没有 {sid} 那一条：{d:?}"))
        .pick
        .clone()
}

/// ★ 一判整池只叫策略一次，策略看得到全部成员；照 `plan` 给每个成员执行，各取各的那一份里第一个发得出去的；
/// 每个成员恰一条结论、照成员的先后；`why` 照会话、`note` 照号原样交出。
#[test]
fn pool_one_call_and_each_member_follows_its_own_plan() {
    let pool = pool3(vec![mem("s1", "A"), mem("s2", "A"), mem("s3", "A")]);
    let p = Gives::new(Verdict {
        plan: [
            ("s1".into(), ids(&["A"])),
            ("s2".into(), ids(&["B", "A"])),
            ("s3".into(), ids(&["C"])),
        ]
        .into(),
        why: [("s2".into(), json!({"code": "forced", "n": 1}))].into(),
        note: [("C".into(), json!({"code": "text", "text": "空着"}))].into(),
        ..Verdict::default()
    });
    let d = turn(&pool, &p);
    assert_eq!(p.calls.get(), 1);
    assert_eq!(*p.saw.borrow(), ids(&["s1", "s2", "s3"]));
    assert_eq!(
        d.seats
            .iter()
            .map(|s| (s.sid.as_str(), s.pick.clone()))
            .collect::<Vec<_>>(),
        [
            ("s1", Pick::Use("A".into())),
            ("s2", Pick::Use("B".into())),
            ("s3", Pick::Use("C".into()))
        ]
    );
    let s2 = d.seat("s2").expect("s2");
    assert_eq!(
        (s2.current.as_str(), s2.order.clone()),
        ("B", ids(&["B", "A"]))
    );
    assert_eq!(s2.why, Some(json!({"code": "forced", "n": 1})));
    assert_eq!(d.note["C"], json!({"code": "text", "text": "空着"}));
    assert!(d.seats.iter().all(|s| s.fault.is_none()) && d.strategy_error.is_none());
}

/// ★ `plan` 漏了一条 · 给了这条先不用的号 · 给了别家的号 ⇒ 只那一条兜底（在用的号发得出去就留），带原因码；别的照 `plan`。
#[test]
fn pool_a_bad_entry_falls_back_for_that_member_only() {
    let mut off = mem("s2", "C");
    off.off = ids(&["B"]);
    let mut pool = pool3(vec![mem("s1", "A"), off, mem("s3", "B"), mem("s4", "A")]);
    pool.accounts.push(Acct {
        agent: "elsewhere".into(),
        ..acct("Z", 0.0)
    });
    let p = Gives::new(Verdict {
        plan: [
            ("s2".into(), ids(&["B", "A"])),
            ("s3".into(), ids(&["Z", "A"])),
            ("s4".into(), ids(&["C"])),
        ]
        .into(),
        ..Verdict::default()
    });
    let d = turn(&pool, &p);
    assert!(d.strategy_error.is_none());
    let row = |sid: &str| {
        let s = d.seat(sid).expect("那一条");
        (s.pick.clone(), s.fault.clone())
    };
    assert_eq!(row("s1"), (Pick::Use("A".into()), Some(Fault::Missing)));
    assert_eq!(
        row("s2"),
        (Pick::Use("C".into()), Some(Fault::Off("B".into())))
    );
    assert_eq!(
        row("s3"),
        (Pick::Use("B".into()), Some(Fault::Foreign("Z".into())))
    );
    assert_eq!(row("s4"), (Pick::Use("C".into()), None), "照 plan 换");
}

/// ★ 策略出错 ⇒ 每个成员兜底（在用的号发得出去就留，否则照号列表取第一个发得出去的），整池带 `strategyError`、memo 照旧。
#[test]
fn pool_a_broken_strategy_falls_back_for_every_member() {
    let mut pool = pool3(vec![mem("s1", "B"), mem("s2", "C")]);
    pool.accounts[2] = refused(acct("C", 10.0), T + 3600);
    pool.memo = Some(json!({"k": 1}));
    let p = Fixed {
        broken: true,
        ..Fixed::default()
    };
    let d = turn(&pool, &p);
    assert!(d.strategy_error.is_some());
    assert_eq!(picked(&d, "s1"), Pick::Use("B".into()));
    assert_eq!(
        picked(&d, "s2"),
        Pick::Use("A".into()),
        "C 被拒 ⇒ 号列表第一个"
    );
    assert!(
        d.seats.iter().all(|s| s.fault.is_none()),
        "整池出错不记在各条上"
    );
    assert_eq!(d.memo, Some(json!({"k": 1})));
}

/// ★ 一次性会话照 `guest` 取号（`plan` 里没有它也不算漏）；没给 `guest` ⇒ 只它兜底、码 `Missing`。
#[test]
fn pool_a_one_shot_session_takes_the_guest_order() {
    let mut once = mem("g", "A");
    once.once = true;
    let pool = pool3(vec![mem("s1", "A"), once]);
    let give = |guest: Vec<String>| {
        Gives::new(Verdict {
            plan: [("s1".into(), ids(&["A"]))].into(),
            guest,
            ..Verdict::default()
        })
    };
    let d = turn(&pool, &give(ids(&["C", "B"])));
    assert_eq!(picked(&d, "g"), Pick::Use("C".into()));
    assert_eq!(d.seat("g").and_then(|s| s.fault.clone()), None);
    let d = turn(&pool, &give(Vec::new()));
    assert_eq!(picked(&d, "g"), Pick::Use("A".into()));
    assert_eq!(
        d.seat("g").and_then(|s| s.fault.clone()),
        Some(Fault::Missing)
    );
}

/// ★ 停到几点照会话：`plan[sid]` 一个都用不了 ⇒ 那条停到 `hold_until[sid]`，别的照常；钉住的成员照留。
#[test]
fn pool_holds_and_pins_are_per_member() {
    let mut pinned = mem("s3", "B");
    pinned.temp = ids(&["B"]);
    let mut pool = pool3(vec![mem("s1", "A"), mem("s2", "A"), pinned]);
    pool.accounts[0] = refused(acct("A", 10.0), T + 3600);
    let p = Gives::new(Verdict {
        plan: [
            ("s1".into(), ids(&["A"])),
            ("s2".into(), ids(&["B"])),
            ("s3".into(), ids(&["C"])),
        ]
        .into(),
        hold_until: [("s1".into(), T + 600)].into(),
        ..Verdict::default()
    });
    let d = turn(&pool, &p);
    assert!(
        matches!(picked(&d, "s1"), Pick::Hold { until: Some(u), .. } if u == T + 600),
        "{d:?}"
    );
    assert_eq!(picked(&d, "s2"), Pick::Use("B".into()));
    assert_eq!(picked(&d, "s3"), Pick::Use("B".into()), "钉住的照留");
    assert_eq!(d.tn, Some(T + 600), "停发到期是下一个节点");
}

/// ★ 两家各有一个同名的号、一家的用满了 ⇒ 另一家那个同名号照样用得上；用满的那一家不会去用它。
#[test]
fn same_named_accounts_of_two_agents_stay_apart() {
    let f = vec![
        of(OTHER, acct("S", 100.0)),
        of(OTHER, acct("B", 10.0)),
        of(STAND_IN, acct("S", 10.0)),
        of(STAND_IN, acct("Y", 10.0)),
    ];
    let p = Fixed {
        order: vec!["S", "Y"],
        ..Fixed::default()
    };
    let d = judge(&stand_in_sig("Y"), &f, &base(), &p, clock(T), T, &[]);
    assert!(d.strategy_error.is_none());
    assert_eq!(used(&d), "S", "替身家的 S 没用满");
    assert!(usable(STAND_IN, &[], &f, "S", T));
    assert!(!usable(OTHER, &[], &f, "S", T), "另一家的 S 用满了");
    let other = Lone {
        agent: OTHER.into(),
        ..sig("B", &[])
    };
    let p = Fixed {
        order: vec!["S", "B"],
        ..Fixed::default()
    };
    let d = judge(&other, &f, &base(), &p, clock(T), T, &[]);
    assert!(d.strategy_error.is_none());
    assert_eq!(used(&d), "B", "另一家的 S 用满了，不拿替身家那个同名号顶");
}

/// ★ 推演同一条规则：替身家的会话推一段，只用本家的号。
#[test]
fn the_rollout_stays_in_the_sessions_agent() {
    let f = two_families();
    // 只交别家的号：推演同真用，当策略出错、照兜底留在本家的 X（不是候选空了去停发）。
    let p = Fixed {
        order: vec!["A"],
        ..Fixed::default()
    };
    let tl = sim(&stand_in_sig("X"), &f, &base(), &p, &clock, T, T + 3600);
    assert!(!tl.lines[0].uses.is_empty());
    for u in &tl.lines[0].uses {
        assert_eq!(
            u.pick,
            Pick::Use("X".into()),
            "推演该照兜底用本家的 X：{u:?}"
        );
    }
}

/// 替身家：kind 与起会话面的路由名取不同值（`<kind>-route`），搞混了就对不上。
fn routed_family(kind: &'static str, env: &'static str, default: bool) -> crate::agents::Adapter {
    let row = crate::agents::fake::family_row(kind, env, "w", default, || None);
    crate::agents::Adapter {
        launch: row.launch.map(|l| crate::agents::LaunchFace {
            adapter_id: Box::leak(format!("{kind}-route").into_boxed_str()),
            ..l
        }),
        ..row
    }
}

/// ★ 号表那一侧按家认：`route_among` 交路由名、`of_kind` 认家（不认路由名）、`in_route_among` 照路由名找到本家那一条
/// （两家同名各认各的），账号 0 两家都算。
#[test]
fn the_book_side_knows_an_account_by_its_kind_and_route() {
    let reg = [
        routed_family("sa", "SA_HOME", true),
        routed_family("sb", "SB_HOME", false),
    ];
    let row = |kind: &str| acct_core::ManifestAccount {
        agent: Some(kind.to_string()),
        ..crate::accounts::relay::rotate::test_support::book_row(
            "x",
            Some(std::path::PathBuf::from(format!("/accts/{kind}/x"))),
            false,
        )
    };
    let (a, b) = (row("sa"), row("sb"));
    let zero = crate::accounts::relay::rotate::test_support::book_row(
        acct_core::BARE_ACCOUNT,
        None,
        false,
    );
    assert_eq!(route_among(&reg, &a), Some("sa-route"));
    assert_eq!(route_among(&reg, &b), Some("sb-route"));
    assert!(of_kind(&reg, &a, "sa") && !of_kind(&reg, &a, "sb"));
    assert!(!of_kind(&reg, &a, "sa-route"), "路由名不是家");
    assert!(
        of_kind(&reg, &zero, "sa") && of_kind(&reg, &zero, "sb"),
        "账号 0 两家都算"
    );
    let lib = acct_core::AccountBook {
        accounts: vec![b.clone(), a.clone(), zero.clone()],
    };
    assert_eq!(
        in_route_among(&reg, &lib, "sa-route", "x").and_then(|m| m.config_dir.clone()),
        a.config_dir,
        "同名照路由名取本家那一条"
    );
    assert_eq!(
        in_route_among(&reg, &lib, "sb-route", "x").and_then(|m| m.config_dir.clone()),
        b.config_dir
    );
    let z = zero.route_id().expect("账号 0 有路由段");
    for route in ["sa-route", "sb-route"] {
        assert!(
            in_route_among(&reg, &lib, route, &z).is_some(),
            "{route}：账号 0"
        );
    }
}

/// ★ 路由名与家不同时两口各认各的：`route_among` 交路由名（不是家）；`in_route_among` 收路由名、取回本家那一条；
/// `route_among` 交出来的再喂回 `in_route_among`，两家同名各取回自己那一条。
#[test]
fn route_among_and_in_route_among_speak_route_not_kind() {
    let reg = [
        routed_family("sa", "SA_HOME", true),
        routed_family("sb", "SB_HOME", false),
    ];
    let row = |kind: &str| acct_core::ManifestAccount {
        agent: Some(kind.to_string()),
        ..crate::accounts::relay::rotate::test_support::book_row(
            "x",
            Some(std::path::PathBuf::from(format!("/accts/{kind}/x"))),
            false,
        )
    };
    let (a, b) = (row("sa"), row("sb"));
    let lib = acct_core::AccountBook {
        accounts: vec![b.clone(), a.clone()],
    };
    for (m, kind) in [(&a, "sa"), (&b, "sb")] {
        let route = route_among(&reg, m).expect("说得出路由名");
        assert_ne!(route, kind, "交的是路由名，不是家");
        assert_eq!(route, format!("{kind}-route"));
        assert_eq!(
            in_route_among(&reg, &lib, route, "x").and_then(|f| f.config_dir.clone()),
            m.config_dir,
            "{route}：照路由名取回本家那一条"
        );
    }
}

/// ★ 只要一条会话下一次换号的：推到它第一次换号即停（`until_switch`）。同上那组号，A 12.5 分钟后到 100 换到 B：
/// 那一行的第一次换号与推满一小时的一样，末段到换号那一段为止，判过的事件点比推满的少。
#[test]
fn simulating_until_a_sessions_first_switch_stops_there() {
    let p = Fixed {
        order: vec!["A", "B"],
        ..Fixed::default()
    };
    let open = |id: &str, used: f64| {
        with_win(acct(id, used), "5h", |w| {
            w.away = Some(0.0);
            w.resets = Some(T + 4 * 3600);
            w.per_pct = Some(100_000);
        })
    };
    let f = [open("A", 50.0), open("B", 0.0)];
    let one = pacing("A", 400_000.0);
    let pool = one.pool(&f, &base(), clock(T), T, &[]);
    let full = simulate(&pool, &p, &clock, T + 3600);
    let short =
        crate::accounts::rotation::rules::simulate::until_switch(&pool, &p, &clock, T + 3600, SID);
    let first = |tl: &Timeline| tl.line(SID).expect("那一行").switches().first().cloned();
    assert!(first(&full).is_some(), "推满的那一行换过号：{full:?}");
    assert_eq!(first(&short), first(&full), "{short:?}");
    let (at, _) = first(&short).expect("换过号");
    assert!(
        short
            .line(SID)
            .expect("那一行")
            .uses
            .last()
            .is_some_and(|u| u.from == at),
        "停在换号那一段：{short:?}"
    );
    assert!(
        short.nodes.len() < full.nodes.len(),
        "判过的事件点比推满的少：{} · {}",
        short.nodes.len(),
        full.nodes.len()
    );
    assert!(!short.truncated, "停在换号上不算推不完");
}
