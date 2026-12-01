//! 池子调度：一池一判、节点之间照上一判取号；什么时候重判；谁是成员；池外负载只算一次；备料失败那一判只给那一发。
//! 假的宿主口（号的事实 · 活会话 · 一次性会话 · 用速）、只在内存里的账本、自己的节点通道（不跟并行的判据串）。

use super::{members, Ask, Ground, Pools};
use crate::accounts::rotation::nodes::{emit, Node, Nodes, Source};
use crate::accounts::rotation::rules::book::{Copy, Join, OwnPool, PoolId, Session};
use crate::accounts::rotation::rules::decide::{Me, Pick};
use crate::accounts::rotation::rules::{Acct, Member, Past, Win, WinState};
use crate::accounts::rotation::{self, RotationStore};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const AG: &str = "claude-code";
const T0: u64 = 1_800_000_000;

/// 照号的先后给每条会话一份先后（在用的号排第一 ⇒ 留是缺省）；一次性会话照号的先后；设置里写了 `wake` · `why` 就照交。
const CODE: &str = r#"
fn decide(pool) {
    let ids = [];
    for a in pool.accounts { ids.push(a.id); }
    let plan = #{};
    for s in pool.sessions {
        let o = [s.current];
        for i in ids { if i != s.current { o.push(i); } }
        plan[s.sid] = o;
    }
    let out = #{ plan: plan, guest: ids };
    if "wake" in pool.settings { out.wake = pool.settings.wake; }
    if "why" in pool.settings { out.why = pool.settings.why; }
    out
}
"#;

struct Fake {
    accts: Mutex<Vec<Acct>>,
    live: Mutex<BTreeSet<String>>,
    once: BTreeSet<String>,
    pace: BTreeMap<String, f64>,
    warmed: Mutex<u32>,
    /// 每次读号的事实之前叫一下（判据看判的当中锁在谁手里 · 判的当中改账本）。
    on_facts: Mutex<Option<Box<dyn FnMut() + Send>>>,
}

impl Ground for Fake {
    fn accounts(
        &self,
        _agent: &str,
        _starts: &[String],
        _settings: &serde_json::Value,
        _now: u64,
    ) -> Vec<Acct> {
        if let Some(f) = self.on_facts.lock().expect("on_facts").as_mut() {
            f();
        }
        self.accts.lock().expect("accts").clone()
    }
    fn me(&self, sid: &str, _now: u64) -> Me {
        Me {
            pace: self.pace.get(sid).copied(),
            ..Me::default()
        }
    }
    fn live(&self) -> BTreeSet<String> {
        self.live.lock().expect("live").clone()
    }
    fn once(&self, sid: &str) -> bool {
        self.once.contains(sid)
    }
    fn resumes_within(&self, _agent: &str) -> Option<u64> {
        None
    }
    fn warm(&self, _agent: &str, _ids: &[String], _now: u64) {
        *self.warmed.lock().expect("warm") += 1;
    }
}

/// 一个号：只有 5 小时窗、用到 `used`、一小时后重置。
fn acct(id: &str, used: f64) -> Acct {
    let mut a = Acct {
        agent: AG.into(),
        id: id.into(),
        api: false,
        windows: BTreeMap::new(),
        refused_until: None,
        barred: None,
        read_at: Some(T0),
        past: Past::default(),
    };
    let w = a.w("5h");
    w.used = used;
    w.resets = Some(T0 + 3_600);
    w.state = WinState::Open;
    a
}

struct World {
    pools: Pools,
    g: Fake,
    own: crate::platform::fs::Own,
    store: Arc<RotationStore>,
    tx: Nodes,
    home: std::path::PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// 号 a · b（各用了 10）；`sids` 那几条会话都活着、都起在 a、都进池子；载入的那一份照 [`CODE`]、设置 `settings`。
fn world(tag: &str, sids: &[&str], settings: serde_json::Value) -> World {
    world_at(tag, sids, settings, false)
}

/// 同 [`world`]；`disk` ⇒ 账本落在临时数据目录里（写要拿那个目录的跨进程锁）。
fn world_at(tag: &str, sids: &[&str], settings: serde_json::Value, disk: bool) -> World {
    let home = test_home::scratch(&format!("sched-{tag}"));
    let own = crate::platform::fs::Own::issue_data_at(&home);
    let tx: Nodes = tokio::sync::broadcast::channel(256).0;
    let path = disk.then(|| rotation::path_under(&home));
    let store = Arc::new(RotationStore::with_nodes(path, tx.clone()));
    rotation::relay_change(&store, &own, |b| {
        b.plan = Some(Arc::new(Copy {
            id: "t".into(),
            rev: "r1".into(),
            code: CODE.into(),
            settings,
            tz: None,
            time_varying: false,
            form: serde_json::Value::Null,
        }));
        for s in sids {
            b.sessions.insert((*s).into(), Session::fresh(AG, "a", T0));
        }
    })
    .expect("账本");
    World {
        pools: Pools::new(store.clone(), &tx),
        g: Fake {
            accts: Mutex::new(vec![acct("a", 10.0), acct("b", 10.0)]),
            live: Mutex::new(sids.iter().map(|s| (*s).to_string()).collect()),
            once: BTreeSet::new(),
            pace: BTreeMap::new(),
            warmed: Mutex::new(0),
            on_facts: Mutex::new(None),
        },
        own,
        store,
        tx,
        home,
    }
}

impl World {
    fn pick_tried(&self, sid: &str, tried: &[String], at: u64) -> Pick {
        self.pick_as(sid, true, tried, at)
    }

    /// 要号，起会话那一刻没钉号 ⇒ `rotate` 真。
    fn pick_as(&self, sid: &str, rotate: bool, tried: &[String], at: u64) -> Pick {
        self.pools.pick(
            &self.g,
            &self.own,
            &Ask {
                sid,
                agent: AG,
                start: "a",
                rotate,
                tried,
                now: at,
            },
        )
    }

    fn pick(&self, sid: &str, at: u64) -> Pick {
        self.pick_tried(sid, &[], at)
    }

    fn session(&self, sid: &str) -> Session {
        self.store.now().sessions[sid].clone()
    }

    fn set(&self, id: &str, f: impl FnOnce(&mut Acct)) {
        let mut v = self.g.accts.lock().expect("accts");
        f(v.iter_mut().find(|a| a.id == id).expect("号"));
    }

    fn book(&self, f: impl FnOnce(&mut crate::accounts::rotation::rules::book::Book)) {
        rotation::face_change(&self.store, &self.own, f).expect("账本");
    }
}

fn used(id: &str) -> Pick {
    Pick::Use(id.into())
}

/// 这一家的本机池。
fn machine() -> PoolId {
    PoolId::Machine(AG.into())
}

/// 单人池那一份：永远给 `b`，记一笔 memo（看它记在哪）。
const OWN_CODE: &str = r#"
fn decide(pool) {
    let plan = #{};
    for s in pool.sessions { plan[s.sid] = ["b"]; }
    #{ plan: plan, memo: #{ mine: pool.sessions.len() } }
}
"#;

/// ★ 单人池：自己一份的会话照它载入的那份判、不进本机池（本机池那一判的成员里没有它）；它用着的号在本机池那一判里算 `away`；
/// 单人池的 memo 记在它自己那一条上，本机池记的不动。
#[test]
fn an_own_pool_judges_its_one_session_alone_and_is_away_for_the_machine_pool() {
    let mut w = world("own", &["s1", "s2"], serde_json::json!({}));
    w.g.pace.insert("s2".into(), 2_000.0);
    w.set("b", |b| {
        b.w("5h").load = Some(5.0);
        b.w("5h").per_pct = Some(1_000);
    });
    w.book(|b| {
        b.sessions.get_mut("s2").expect("s2").pool = Some(Join::Own(OwnPool {
            copy: Copy {
                id: "solo".into(),
                rev: "o1".into(),
                code: OWN_CODE.into(),
                settings: serde_json::json!({}),
                tz: None,
                time_varying: false,
                form: serde_json::Value::Null,
            },
            note: Default::default(),
        }));
    });
    assert_eq!(w.pick("s2", T0), used("b"), "照它自己那一份");
    assert_eq!(w.pick("s1", T0), used("a"), "本机池照本机那一份");
    let v = w.pools.view(&w.g, &machine(), "", T0).expect("判过");
    let sids: Vec<&str> = v.pool.members.iter().map(|m| m.sid.as_str()).collect();
    assert_eq!(sids, ["s1"], "单人池的会话不在本机池里");
    let b = v.pool.accounts.iter().find(|x| x.id == "b").expect("b");
    assert_eq!(
        b.windows["5h"].away,
        Some(5.0),
        "单人池的会话在 b 上（2 点 / 分）⇒ 本机池不扣它，整份都是池外"
    );
    let own = w
        .pools
        .view(&w.g, &PoolId::Own("s2".into()), "s2", T0)
        .expect("单人池判过");
    let sids: Vec<&str> = own.pool.members.iter().map(|m| m.sid.as_str()).collect();
    assert_eq!(sids, ["s2"]);
    let book = w.store.now();
    let Some(Join::Own(o)) = &book.sessions["s2"].pool else {
        panic!("s2 是自己一份");
    };
    assert_eq!(o.note.memo, Some(serde_json::json!({"mine": 1})));
    assert!(
        book.pools.values().all(|p| p.memo.is_none()),
        "本机池记的不动：{:?}",
        book.pools
    );
    assert_eq!(w.session("s2").current, "b");
}

/// ★ 池里 3 条会话在两个节点之间一共发 100 发 ⇒ 策略只跑 1 次，每一发照那一判取号。
#[test]
fn a_hundred_sends_of_three_members_between_two_nodes_run_the_strategy_once() {
    let w = world("hundred", &["s1", "s2", "s3"], serde_json::json!({}));
    for i in 0..100u64 {
        let sid = ["s1", "s2", "s3"][(i % 3) as usize];
        assert_eq!(w.pick(sid, T0 + i), used("a"));
    }
    assert_eq!(w.pools.runs(), 1);
}

/// ★ 同一刻 5 条一起要号 ⇒ 只判一次（别的等这一判、不各判一遍）。
#[test]
fn five_members_asking_at_once_judge_once() {
    let sids = ["s1", "s2", "s3", "s4", "s5"];
    let w = world("five", &sids, serde_json::json!({}));
    std::thread::scope(|sc| {
        for sid in sids {
            let w = &w;
            sc.spawn(move || w.pick(sid, T0));
        }
    });
    assert_eq!(w.pools.runs(), 1);
}

/// ★ 普通读数不判；读数越过策略约的 `wake.when` 才判。
#[test]
fn a_plain_reading_holds_and_one_past_the_wake_reading_rejudges() {
    let w = world(
        "wake",
        &["s1"],
        serde_json::json!({"wake": {"when": [{"acct": "a", "w": "5h", "used_at_least": 50}]}}),
    );
    w.pick("s1", T0);
    w.set("a", |a| a.w("5h").used = 30.0);
    emit(&w.tx, Source::Reading, Some("s1"));
    w.pick("s1", T0 + 1);
    assert_eq!(w.pools.runs(), 1, "没越过约的读数 ⇒ 不判");
    w.set("a", |a| a.w("5h").used = 60.0);
    emit(&w.tx, Source::Reading, None);
    w.pick("s1", T0 + 2);
    assert_eq!(w.pools.runs(), 2, "越过约的读数 ⇒ 判");
}

/// ★ 某号被拒 ⇒ 判，换号的只有原来在它上面的；判完只写变了的那条会话。
#[test]
fn a_refused_account_rejudges_and_only_its_members_move() {
    let w = world("refused", &["s1", "s2"], serde_json::json!({}));
    w.book(|b| b.sessions.get_mut("s2").expect("s2").current = "b".into());
    w.pick("s1", T0);
    let s2_before = w.session("s2");
    w.set("a", |a| a.refused_until = Some(T0 + 600));
    emit(&w.tx, Source::Refused, Some("s1"));
    assert_eq!(w.pick("s1", T0 + 1), used("b"));
    assert_eq!(w.pools.runs(), 2);
    assert_eq!(w.session("s1").current, "b");
    assert_eq!(
        w.session("s2"),
        s2_before,
        "不在被拒那个号上的一格不动、不写"
    );
}

/// ★ 换了号记一条：理由存码 ＋ 数原样（一行 JSON），读的时候帧面照文案表写成一句（这里不写字）。
#[test]
fn a_switch_logs_its_reason_as_the_code_and_numbers() {
    let why = serde_json::json!({"code": "forced", "need": 1200.0, "room": 3400.0});
    let w = world(
        "why-raw",
        &["s1"],
        serde_json::json!({ "why": { "s1": why.clone() } }),
    );
    w.pick("s1", T0);
    w.set("a", |a| a.refused_until = Some(T0 + 600));
    emit(&w.tx, Source::Refused, Some("s1"));
    assert_eq!(w.pick("s1", T0 + 1), used("b"));
    let last = w.session("s1").log.last().cloned().expect("记了一条");
    assert_eq!(
        last.why
            .as_deref()
            .map(|s| serde_json::from_str::<serde_json::Value>(s).expect("一行 JSON")),
        Some(why)
    );
}

/// ★ 某号用满 · 需登录也一样：在用的号发不出去了 ⇒ 判。
#[test]
fn an_account_used_up_or_needing_login_rejudges() {
    let w = world("usedup", &["s1"], serde_json::json!({}));
    w.pick("s1", T0);
    w.set("a", |a| a.w("5h").used = 100.0);
    emit(&w.tx, Source::Reading, Some("s1"));
    assert_eq!(w.pick("s1", T0 + 1), used("b"), "读数说用满 ⇒ 判");
    w.set("b", |a| {
        a.barred = Some(crate::accounts::rotation::rules::Barred {
            why: crate::quota::facts::FactWhy::Login,
            until: None,
        })
    });
    emit(&w.tx, Source::Login, None);
    w.pick("s1", T0 + 2);
    assert_eq!(w.pools.runs(), 3, "要登录 ⇒ 判");
}

/// ★ 已知时刻（重置 · 被拒到期 · 停发到期 · 约的 `wake.at`）一到，没有新读数也判。
#[test]
fn a_known_time_rejudges_without_a_new_reading() {
    let w = world(
        "known",
        &["s1"],
        serde_json::json!({"wake": {"at": T0 + 600}}),
    );
    w.pick("s1", T0);
    w.pick("s1", T0 + 599);
    assert_eq!(w.pools.runs(), 1);
    w.pick("s1", T0 + 600);
    assert_eq!(w.pools.runs(), 2, "约的时刻到了");
    w.pick("s1", T0 + 3_600);
    assert_eq!(w.pools.runs(), 3, "重置到了");
}

/// ★ `plan` 或设置变了 ⇒ 判。
#[test]
fn a_changed_plan_or_settings_rejudges() {
    let w = world("plan", &["s1"], serde_json::json!({}));
    w.pick("s1", T0);
    w.book(|b| {
        let mut c = (**b.plan.as_ref().expect("plan")).clone();
        c.settings = serde_json::json!({"x": 1});
        b.plan = Some(Arc::new(c));
    });
    w.pick("s1", T0 + 1);
    assert_eq!(w.pools.runs(), 2);
}

/// ★ 成员拖先后 · 先不用 · 现在用（帧面写账本）⇒ 判。
#[test]
fn a_members_manual_action_rejudges() {
    let w = world("manual", &["s1", "s2"], serde_json::json!({}));
    w.pick("s1", T0);
    w.book(|b| b.sessions.get_mut("s2").expect("s2").off = vec!["b".into()]);
    w.pick("s1", T0 + 1);
    assert_eq!(w.pools.runs(), 2, "成员去掉一个号之后重判");
    w.book(|b| b.sessions.get_mut("s2").expect("s2").temp = vec!["b".into()]);
    w.pick("s1", T0 + 2);
    assert_eq!(w.pools.runs(), 3, "拖先后");
}

/// ★ 用户点名的号照发：号本地记着被拒到几点，「现在用」照样换过去，之后要号照它；
/// 这一发上游刚拒了它（带着它当 `tried`）⇒ 换走；需登录的号「现在用」照旧拒。
#[test]
fn a_named_account_is_sent_even_while_refused_here() {
    let w = world("named", &["s1"], serde_json::json!({}));
    w.pick("s1", T0);
    w.set("b", |a| a.refused_until = Some(T0 + 600));
    let facts = w.g.accts.lock().expect("accts").clone();
    let m = members::member_of("s1", &w.session("s1"));
    let named = crate::accounts::rotation::rules::decide::use_now(&m, AG, &facts, T0 + 1, "b")
        .expect("本地记的被拒不挡「现在用」");
    w.book(|bk| {
        let s = bk.sessions.get_mut("s1").expect("s1");
        s.current = named.current.clone();
        s.temp = named.temp.clone();
    });
    assert_eq!(w.pick("s1", T0 + 2), used("b"), "钉住的号照发");
    w.set("b", |a| a.refused_until = Some(T0 + 900));
    emit(&w.tx, Source::Refused, Some("s1"));
    assert_eq!(w.pick("s1", T0 + 3), used("b"), "又记了一回被拒也照发");
    assert_eq!(
        w.pick_tried("s1", &["b".into()], T0 + 4),
        used("a"),
        "这一发上游刚拒了它 ⇒ 换走"
    );
    w.set("a", |a| {
        a.barred = Some(crate::accounts::rotation::rules::Barred {
            why: crate::quota::facts::FactWhy::Login,
            until: None,
        })
    });
    let facts = w.g.accts.lock().expect("accts").clone();
    assert!(
        crate::accounts::rotation::rules::decide::use_now(&m, AG, &facts, T0 + 5, "a").is_err(),
        "需登录的号照旧拒"
    );
}

/// ★ 钉在一个本地记着被拒的号上：那个号照发（`reachable`），普通读数来了也不重判（结论不会变）；它用满了才判。
#[test]
fn a_plain_reading_does_not_rejudge_a_session_pinned_on_a_refused_account() {
    let w = world("pinned-read", &["s1"], serde_json::json!({}));
    w.pick("s1", T0);
    w.set("b", |a| a.refused_until = Some(T0 + 600));
    let facts = w.g.accts.lock().expect("accts").clone();
    let m = members::member_of("s1", &w.session("s1"));
    let named = crate::accounts::rotation::rules::decide::use_now(&m, AG, &facts, T0 + 1, "b")
        .expect("本地记的被拒不挡「现在用」");
    w.book(|bk| {
        let s = bk.sessions.get_mut("s1").expect("s1");
        s.current = named.current.clone();
        s.temp = named.temp.clone();
    });
    assert_eq!(w.pick("s1", T0 + 2), used("b"));
    let n = w.pools.runs();
    w.set("a", |a| a.w("5h").used = 30.0);
    emit(&w.tx, Source::Reading, None);
    assert_eq!(w.pick("s1", T0 + 3), used("b"));
    assert_eq!(w.pools.runs(), n, "普通读数不判");
    w.set("b", |a| a.w("5h").used = 100.0);
    emit(&w.tx, Source::Reading, None);
    w.pick("s1", T0 + 4);
    assert_eq!(w.pools.runs(), n + 1, "在用的号用满了 ⇒ 判");
}

/// ★ 隐藏的长会话（活着、一发都没经这里）是成员；`--no-rotation` 的那一条不在策略看到的池子里，照它在用的号走、策略不跑。
#[test]
fn a_quiet_live_session_is_a_member_and_a_no_rotation_one_is_not() {
    let w = world("members", &["s1", "s2", "s3"], serde_json::json!({}));
    w.book(|b| b.sessions.get_mut("s3").expect("s3").pool = None);
    w.pick("s1", T0);
    let v = w.pools.view(&w.g, &machine(), "", T0).expect("判过");
    let sids: Vec<&str> = v.pool.members.iter().map(|m| m.sid.as_str()).collect();
    assert_eq!(sids, ["s1", "s2"]);
    assert_eq!(w.pick("s3", T0 + 1), used("a"));
    assert_eq!(w.pools.runs(), 1);
}

/// ★ 账本里还没有的一条头一回要号：起会话那一刻钉了不轮换（按来处绑号那一家的 `--no-rotation`）⇒ 记成不轮换、照开会话的号走、
/// 不进策略看到的池子、策略不跑；没钉 ⇒ 进本机池、是成员。
#[test]
fn a_session_pinned_at_launch_is_first_booked_out_of_the_pool() {
    let w = world("pinned", &["s1"], serde_json::json!({}));
    assert_eq!(w.pick_as("pin", false, &[], T0), used("a"));
    assert_eq!(w.session("pin").pool, None);
    assert_eq!(w.pools.runs(), 0, "不轮换那一条不叫策略");
    w.pick_as("free", true, &[], T0 + 1);
    assert_eq!(w.session("free").pool, Some(Join::Machine));
    w.g.live
        .lock()
        .expect("live")
        .extend(["free".into(), "pin".into()]);
    let v = w.pools.view(&w.g, &machine(), "", T0 + 1).expect("判过");
    let sids: Vec<&str> = v.pool.members.iter().map(|m| m.sid.as_str()).collect();
    assert!(sids.contains(&"free") && !sids.contains(&"pin"), "{sids:?}");
}

/// ★ 帧面看池子：还没判过 ⇒ 照账本此刻的成员干判一次（策略照跑，不记进这一池的上一判、账本一个字节不动、不开窗）；
/// 判过、还作数 ⇒ 就是上一判那一份。问的那一条不在活会话表里也算成员（同要号那一条）。
#[test]
fn a_view_judges_dry_until_the_pool_has_judged() {
    let w = world("view", &["s1", "s2"], serde_json::json!({}));
    w.g.live.lock().expect("live").remove("s2");
    let before = serde_json::to_string(&w.store.now()).expect("账本");
    let v = w
        .pools
        .view(&w.g, &machine(), "s2", T0)
        .expect("载入了一份");
    let sids: Vec<&str> = v.pool.members.iter().map(|m| m.sid.as_str()).collect();
    assert_eq!(sids, ["s1", "s2"], "问的那一条算成员");
    assert_eq!(v.decision.seats.len(), 2);
    assert_eq!(w.pools.runs(), 0, "干判不算这一池判过");
    assert_eq!(*w.g.warmed.lock().expect("warm"), 0, "干判不开窗");
    assert_eq!(
        serde_json::to_string(&w.store.now()).expect("账本"),
        before,
        "账本不动"
    );
    w.g.live.lock().expect("live").insert("s2".into());
    w.pick("s1", T0);
    let held = w.pools.view(&w.g, &machine(), "", T0 + 1).expect("判过");
    assert_eq!(held.decision.tn, v.decision.tn);
    assert_eq!(w.pools.runs(), 1, "作数的那一判照拿，不再判");
}

/// ★ 一次性会话照上一判的 `guest` 取号：它进出别人一条不动，策略不跑。
#[test]
fn a_guest_takes_the_last_guest_order_without_running_the_strategy() {
    let mut w = world("guest", &["s1"], serde_json::json!({}));
    w.g.once.insert("p1".into());
    w.g.live.lock().expect("live").insert("p1".into());
    w.pick("s1", T0);
    w.set("a", |a| a.refused_until = Some(T0 + 600));
    assert_eq!(
        w.pick("p1", T0 + 1),
        used("b"),
        "照 guest 的先后、跳过发不出去的"
    );
    assert_eq!(w.pools.runs(), 1);
    assert_eq!(w.session("s1").current, "a");
}

/// ★ 备料失败那一判只给那一发：不缓存、别的成员的号不变；下一发照事实重判。
#[test]
fn a_failed_prepare_judges_for_that_send_only() {
    let w = world("tried", &["s1", "s2"], serde_json::json!({}));
    w.pick("s1", T0);
    let s2_before = w.session("s2");
    assert_eq!(w.pick_tried("s1", &["a".into()], T0 + 1), used("b"));
    assert_eq!(w.session("s2"), s2_before);
    let runs = w.pools.runs();
    w.pick("s1", T0 + 2);
    assert_eq!(w.pools.runs(), runs + 1, "带着 tried 的那一判不缓存");
}

/// ★ 换到的号接不上（备料失败）⇒ 那一笔换号不留在账本里。
#[test]
fn a_switch_whose_prepare_failed_is_not_logged() {
    let w = world("undo", &["s1"], serde_json::json!({}));
    w.set("a", |a| a.refused_until = Some(T0 + 600));
    assert_eq!(w.pick("s1", T0), used("b"));
    w.pick_tried("s1", &["b".into()], T0);
    let s = w.session("s1");
    assert_eq!(s.current, "a");
    assert!(s.log.iter().all(|l| l.to != "b"), "{:?}", s.log);
}

/// ★ `away` ＝ 那一窗的总用速 − 本池成员此刻在它上面的用速（按 1% ≈ 多少折点）；量不到总用速 ⇒ 空。
#[test]
fn away_takes_out_the_pool_members_and_keeps_the_rest() {
    let mut a = acct("a", 10.0);
    a.w("5h").load = Some(2.0);
    a.w("5h").per_pct = Some(10_000);
    let b = acct("b", 10.0);
    let mut accts = vec![a, b];
    let on = |sid: &str, at: &str, pace: f64| Member {
        sid: sid.into(),
        current: at.into(),
        me: Me {
            pace: Some(pace),
            ..Me::default()
        },
        ..Member::default()
    };
    members::fill_away(
        AG,
        &mut accts,
        &[on("s1", "a", 5_000.0), on("s2", "b", 3_000.0)],
    );
    let away = |x: &Acct| x.windows["5h"].away;
    assert_eq!(away(&accts[0]), Some(1.5));
    assert_eq!(away(&accts[1]), None, "量不到总用速 ⇒ 空");
}

/// 一窗没开（过了重置还没新读数）⇒ 不算池外负载。
#[test]
fn a_closed_window_has_no_away() {
    let mut a = acct("a", 0.0);
    *a.w("5h") = Win {
        load: Some(1.0),
        per_pct: Some(10_000),
        state: WinState::Closed,
        ..Win::empty("5h")
    };
    let mut accts = vec![a];
    members::fill_away(AG, &mut accts, &[]);
    assert_eq!(accts[0].windows["5h"].away, None);
}

/// ★ 成员变了（多了一条活着的）⇒ 发一件成员节点，下一发重判。
#[test]
fn a_new_member_sends_a_member_node_and_rejudges() {
    let w = world("join", &["s1"], serde_json::json!({}));
    w.pick("s1", T0);
    let mut rx = w.tx.subscribe();
    w.book(|b| {
        b.sessions.insert("s2".into(), Session::fresh(AG, "a", T0));
    });
    w.g.live.lock().expect("live").insert("s2".into());
    w.pick("s1", T0 + 1);
    assert_eq!(w.pools.runs(), 2);
    let mut got = Vec::new();
    while let Ok(n) = rx.try_recv() {
        got.push(n);
    }
    assert!(
        got.contains(&Node {
            source: Source::Members,
            sid: None
        }),
        "{got:?}"
    );
}

// ── 判在锁外 ──────────────────────────────────────────────────────────────

/// 账本那两份此刻盘上的字节。
fn on_disk(w: &World) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    (
        std::fs::read(rotation::path_under(&w.home)).ok(),
        std::fs::read(w.home.join(rotation::JOURNAL_NAME)).ok(),
    )
}

/// ★ 别的进程攥着数据根锁：要号不等它 —— 在它放锁之前就交回判出来的号，盘上一个字节不写；没写成的那一判不记成上一判
/// （放锁之后下一发重判、写进账本）。
#[cfg(unix)]
#[test]
fn a_lock_held_elsewhere_does_not_stall_the_relay_pick() {
    use crate::accounts::rotation::share_tests::{held_dir_elsewhere, let_go};
    let w = world_at("held", &["s1"], serde_json::json!({}), true);
    w.set("a", |a| a.w("5h").used = 100.0);
    let theirs = held_dir_elsewhere(&w.home);
    let was = on_disk(&w);
    let (tx, rx) = std::sync::mpsc::channel();
    let w = &w;
    std::thread::scope(|s| {
        s.spawn(move || {
            tx.send(w.pick("s1", T0)).ok();
        });
        // 交回之前不放锁：要号要是在等这把锁，就要等到这里放锁（等的上限只为不卡死判据，不判时长）。
        let got = rx.recv_timeout(guard_core::wall::CEILING);
        let still = on_disk(w);
        let_go(theirs);
        assert_eq!(got, Ok(used("b")), "别人攥着数据根锁，要号跟着等");
        assert_eq!(still, was, "别人攥着数据根锁时写了盘");
    });
    assert_eq!(w.pick("s1", T0 + 1), used("b"));
    assert_eq!(w.session("s1").current, "b", "放锁之后那一判写进了账本");
    assert_eq!(w.pools.runs(), 2, "没写成的那一判记成了上一判");
}

/// ★ 拼池子读号的事实的时候，数据根锁不在本进程手里（判在锁外）。
#[cfg(unix)]
#[test]
fn facts_and_the_strategy_run_outside_the_book_lock() {
    let w = world_at("outside", &["s1"], serde_json::json!({}), true);
    let free = Arc::new(Mutex::new(Vec::new()));
    {
        let (own, free) = (w.own.clone(), Arc::clone(&free));
        *w.g.on_facts.lock().expect("on_facts") = Some(Box::new(move || {
            let root = own.root().expect("数据目录");
            let got = own.try_lock(&root).expect("拿得动").is_some();
            free.lock().expect("free").push(got);
        }));
    }
    w.set("a", |a| a.w("5h").used = 100.0);
    assert_eq!(w.pick("s1", T0), used("b"));
    let seen = free.lock().expect("free").clone();
    assert!(
        !seen.is_empty() && seen.iter().all(|x| *x),
        "读事实的时候数据根锁在本进程手里：{seen:?}"
    );
}

/// ★ 判的当中帧面改了成员那一条（先不用 a）⇒ 锁里比出来变了，照改过的那一份重判：取 b，「先不用」那一格不被盖掉；
/// 帧面那一写也不等这一判。
#[test]
fn a_book_changed_while_judging_is_judged_again() {
    let w = world("again", &["s1"], serde_json::json!({}));
    let done = Arc::new(Mutex::new(None));
    {
        let (store, own, done) = (Arc::clone(&w.store), w.own.clone(), Arc::clone(&done));
        let mut first = true;
        *w.g.on_facts.lock().expect("on_facts") = Some(Box::new(move || {
            if !std::mem::take(&mut first) {
                return;
            }
            // 另起一条线程写（帧面那扇门）：判要是攥着账本那把锁，这一写就等到判完（等的上限只为不卡死判据）。
            let (tx, rx) = std::sync::mpsc::channel();
            let (store, own) = (Arc::clone(&store), own.clone());
            std::thread::spawn(move || {
                rotation::face_change(&store, &own, |b| {
                    b.sessions.get_mut("s1").expect("s1").off = vec!["a".into()];
                })
                .expect("账本");
                tx.send(()).ok();
            });
            *done.lock().expect("done") = Some(rx.recv_timeout(guard_core::wall::CEILING).is_ok());
        }));
    }
    assert_eq!(w.pick("s1", T0), used("b"), "照改过的那一份重判");
    assert_eq!(
        *done.lock().expect("done"),
        Some(true),
        "判的当中帧面那一写等着判完"
    );
    assert_eq!(
        w.session("s1").off,
        vec!["a".to_string()],
        "「先不用」被盖掉了"
    );
}

/// ★ 没写成的那一判换到了 b（账本里还在 a），这一发拿 b 被拒 ⇒ 不当成「别的请求刚把它换走了」跟回 a，照被拒重判。
#[cfg(unix)]
#[test]
fn a_refusal_after_an_unwritten_switch_does_not_go_back() {
    use crate::accounts::rotation::share_tests::{held_dir_elsewhere, let_go};
    let w = world_at("unwritten", &["s1"], serde_json::json!({}), true);
    w.set("a", |a| a.w("5h").used = 100.0);
    let theirs = held_dir_elsewhere(&w.home);
    let first = w.pick("s1", T0);
    let tried = ["b".to_string()];
    let again = w.pools.refused(
        &w.g,
        &w.own,
        &Ask {
            sid: "s1",
            agent: AG,
            start: "a",
            rotate: true,
            tried: &tried,
            now: T0 + 1,
        },
        "b",
        T0 + 600,
    );
    let_go(theirs);
    assert_eq!(first, used("b"));
    assert_eq!(w.session("s1").current, "a", "别人攥着锁时写进了账本");
    assert_ne!(again, Some(used("a")), "跟回了那一判刚躲开的号");
}
