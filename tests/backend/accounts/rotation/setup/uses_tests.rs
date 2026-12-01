//! 配置编辑层那份账本：没有随包策略（这台不轮换）· `plan` 载入那份文件此刻的版本（同一份再设 ＝ 载入新版；读不懂 ⇒ 载入不了）。临时家目录，不碰真文件。

use super::*;
use crate::accounts::rotation::setup::shelf;
use crate::accounts::rotation::RotationStore;
use serde_json::json;
use std::path::PathBuf;

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ccm-rotuses-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(shelf::DIR_NAME)).expect("mkdir");
        Self(root)
    }
    fn own(&self) -> Own {
        Own::issue_data_at(&self.0)
    }
    fn file(&self) -> PathBuf {
        self.0.join(rotation::FILE_NAME)
    }
    fn sdir(&self) -> PathBuf {
        self.0.join(shelf::DIR_NAME)
    }
    fn store(&self) -> RotationStore {
        RotationStore::at(Some(self.file()))
    }
    fn setup(&self) -> Setup {
        Setup::of(Arc::new(self.store()))
    }
}

/// ★ 没有随包策略：策略目录空着、账本里没有 `plan` ⇒ 这台不轮换。
#[test]
fn no_strategy_ships_and_nothing_rotates() {
    let home = Home::new("none");
    assert!(
        shelf::all(Some(&home.sdir())).is_empty(),
        "策略目录里多了文件"
    );
    assert!(home.store().now().plan.is_none(), "该不轮换");
}

const MINE: &str = "// 我的\n/*--- rotation\n{\"format\": 5, \"settings\": {\"n\": 1}}\n---*/\nfn decide(pool) { #{ plan: #{} } }\n";

/// ★ `plan` 载入那份此刻的版本（之后文件再改不跟）；同一份再设一次 ＝ 载入新版；换了一份 ⇒ 池子的 memo 与叫醒清掉；
/// 那份读不懂 ⇒ 载入不了、原来那份照留；设空 ⇒ 这台不轮换。
#[test]
fn the_plan_loads_the_file_as_it_is_now() {
    let home = Home::new("plan");
    std::fs::write(home.sdir().join("mine.rhai"), MINE).expect("策略");
    let setup = home.setup();
    let own = home.own();
    setup
        .change(&own, |b| {
            b.pools.entry("claude-code".into()).or_default().memo = Some(json!({"n": 0}));
        })
        .expect("memo");
    setup.adopt(&own, Some("mine")).expect("载入");
    let c = home.store().now().plan.expect("载入了");
    assert_eq!((c.id.as_str(), &c.settings), ("mine", &json!({"n": 1})));
    assert_eq!(c.rev, shelf::rev_of(MINE));
    assert!(
        home.store().now().pools.values().all(|p| p.memo.is_none()),
        "换了一份 memo 该清"
    );
    let newer = MINE.replace("\"n\": 1", "\"n\": 2");
    std::fs::write(home.sdir().join("mine.rhai"), &newer).expect("改");
    assert_eq!(
        home.store().now().plan.as_deref(),
        Some(&*c),
        "文件改了不跟"
    );
    setup.adopt(&own, Some("mine")).expect("载入新版");
    let c2 = home.store().now().plan.expect("载入了");
    assert_eq!(
        (c2.rev.clone(), c2.settings.clone()),
        (shelf::rev_of(&newer), json!({"n": 2}))
    );
    std::fs::write(home.sdir().join("mine.rhai"), "fn decide(").expect("坏");
    assert!(
        setup.adopt(&own, Some("mine")).is_err(),
        "读不懂的那份载入不了"
    );
    assert_eq!(home.store().now().plan, Some(c2), "原来那份照留");
    setup.adopt(&own, None).expect("不轮换");
    assert!(home.store().now().plan.is_none());
}

/// ★ 一条会话选自己一份 ⇒ 载入那份此刻的版本、清它记的；文件改了不跟，同一份再选 ＝ 载入新版；换 `plan` 不动它的副本与它记的；
/// 那一份没了 · 读不懂 ⇒ 拒、原样留；单人池在用的那份算在用；选本机池 · 不轮换 ⇒ 副本丢掉；账本里没有的会话 ⇒ 没改。
#[test]
fn a_session_loads_its_own_copy() {
    let home = Home::new("own");
    std::fs::write(home.sdir().join("mine.rhai"), MINE).expect("策略");
    std::fs::write(home.sdir().join("other.rhai"), MINE.replace("我的", "别的")).expect("策略");
    let setup = home.setup();
    let own = home.own();
    setup
        .change(&own, |b| b.saw("s1", "claude-code", "a", true, 100))
        .expect("记下");
    let pool = || home.store().now().sessions["s1"].pool.clone();
    let copy_of = || match pool() {
        Some(book::Join::Own(o)) => o,
        other => panic!("该是自己一份：{other:?}"),
    };
    let mark = |memo: serde_json::Value| {
        setup
            .change(&own, |b| {
                if let Some(book::Join::Own(o)) = &mut b.sessions.get_mut("s1").expect("s1").pool {
                    o.note.memo = Some(memo);
                }
            })
            .expect("记一笔");
    };
    let mine = RotJoin::Own("mine".into());
    assert!(setup.join(&own, "s1", Some(&mine)).expect("选自己一份"));
    assert_eq!(copy_of().copy.rev, shelf::rev_of(MINE));
    mark(json!({"n": 1}));
    let newer = MINE.replace("\"n\": 1", "\"n\": 2");
    std::fs::write(home.sdir().join("mine.rhai"), &newer).expect("改");
    assert_eq!(copy_of().copy.rev, shelf::rev_of(MINE), "文件改了不跟");
    setup.adopt(&own, Some("other")).expect("本机换一份");
    assert_eq!(
        (copy_of().copy.rev, copy_of().note.memo),
        (shelf::rev_of(MINE), Some(json!({"n": 1}))),
        "换 plan 不动单人池"
    );
    assert_eq!(
        in_use(&home.store().now(), "mine", None, Which::All),
        ["s1"]
    );
    assert!(
        in_use(&home.store().now(), "mine", None, Which::Machine).is_empty(),
        "本机池那一数不算单人池"
    );
    assert!(setup.join(&own, "s1", Some(&mine)).expect("载入新版"));
    assert_eq!(
        (copy_of().copy.rev, copy_of().note.memo),
        (shelf::rev_of(&newer), None),
        "载入新版 ⇒ 它记的清掉"
    );
    for bad in ["gone", "broken"] {
        std::fs::write(home.sdir().join("broken.rhai"), "fn decide(").expect("坏");
        let before = pool();
        assert!(
            matches!(
                setup.join(&own, "s1", Some(&RotJoin::Own(bad.into()))),
                Err(JoinFail::NoStrategy(_))
            ),
            "{bad}"
        );
        assert_eq!(pool(), before, "{bad}：原样留");
    }
    assert!(setup
        .join(&own, "s1", Some(&RotJoin::Machine))
        .expect("本机池"));
    assert_eq!(pool(), Some(book::Join::Machine));
    assert!(setup.join(&own, "s1", None).expect("不轮换"));
    assert_eq!(pool(), None);
    assert!(!setup.join(&own, "nope", None).expect("没有这条"));
}

/// ★ 摘要原样：一段已知字节的 SHA-256 小写十六进制（标准测试向量 `abc`），版本取它前 12 位。
#[test]
fn digest_of_known_bytes_is_the_lowercase_sha256_hex() {
    assert_eq!(
        shelf::digest(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(shelf::rev_of("abc"), "h:ba7816bf8f01");
}

// ── 点了号起的会话钉在那个号上 ─────────────────────────────────────────────

mod pinned {
    use super::*;
    use crate::accounts::rotation::rules::decide::{self, Pick, Strategy, Verdict};
    use crate::accounts::rotation::rules::{Acct, Member, Pool};
    use crate::accounts::rotation::strategy::Fail;

    const NOW: u64 = 1_800_000_000;

    /// 假策略：每条会话都只交 `y`（强制切换 · 均衡想把它换走的那一判）。
    struct WantsY;

    impl Strategy for WantsY {
        fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
            Ok(Verdict {
                plan: pool
                    .members
                    .iter()
                    .map(|m| (m.sid.clone(), vec!["y".to_string()]))
                    .collect(),
                ..Verdict::default()
            })
        }
    }

    fn claude() -> crate::agents::RouteId {
        crate::agents::pick_route(Some(&crate::agents::AgentKind::new("claude"))).expect("claude")
    }

    /// 只有 5 小时窗的号，用了 `used`。
    fn acct(agent: &str, id: &str, used: f64) -> Acct {
        let mut a = Acct {
            agent: agent.into(),
            id: id.into(),
            api: false,
            windows: Default::default(),
            refused_until: None,
            barred: None,
            read_at: None,
            past: Default::default(),
        };
        a.w("5h").used = used;
        a
    }

    /// 照账本里那一条拼成员、整池（只有它）判一次，交这一判用的号。
    fn judged(s: &book::Session, z_used: f64) -> Pick {
        let facts = [acct(&s.agent, "z", z_used), acct(&s.agent, "y", 10.0)];
        let pool = Pool {
            agent: s.agent.clone(),
            accounts: facts.to_vec(),
            members: vec![Member {
                sid: "s".into(),
                start: s.start.clone(),
                current: s.current.clone(),
                temp: s.temp.clone(),
                off: s.off.clone(),
                ..Member::default()
            }],
            now: NOW,
            ..Pool::default()
        };
        decide::turn(&pool, &WantsY)
            .seat("s")
            .expect("那一条")
            .pick
            .clone()
    }

    /// ★ 点名 z 起 ⇒ 记成开会话 · 在用都是 z、拖出来的先后第一格是 z、进本机池；策略想换 y 这一判仍用 z，z 用满 ⇒ 用 y；
    /// 起来时中转照 z 看见它 ⇒ 钉照留。正控：不点号起 ⇒ `temp` 空、这一判照策略用 y。
    #[test]
    fn a_session_started_on_a_named_account_stays_on_it_until_it_cannot_send() {
        let home = Home::new("pin");
        let (setup, own) = (home.setup(), home.own());
        preset_pinned(&setup, &own, "s", claude(), "z", NOW).expect("记");
        let s = home.store().now().sessions["s"].clone();
        assert_eq!((s.start.as_str(), s.current.as_str()), ("z", "z"));
        assert_eq!(s.temp, vec!["z".to_string()]);
        assert_eq!(s.pool, Some(book::Join::Machine), "进本机池");
        assert_eq!(judged(&s, 10.0), Pick::Use("z".into()), "策略想换走也留 z");
        assert_eq!(judged(&s, 100.0), Pick::Use("y".into()), "z 用满照策略换");

        setup
            .change(&own, |b| b.saw("s", &s.agent, "z", true, NOW + 60))
            .expect("看见");
        assert_eq!(
            home.store().now().sessions["s"].temp,
            vec!["z".to_string()],
            "起来时照 z 看见它，钉不清"
        );

        preset(&setup, &own, "plain", claude(), true, NOW).expect("记");
        setup
            .change(&own, |b| b.saw("plain", &s.agent, "z", true, NOW + 60))
            .expect("看见");
        let p = home.store().now().sessions["plain"].clone();
        assert!(p.temp.is_empty(), "不点号的不钉");
        assert_eq!(judged(&p, 10.0), Pick::Use("y".into()), "不点号的照策略");
    }

    /// ★ 账本里已有那一条（恢复）⇒ 池子 · 先不用的 · 换号记录照留，开会话 · 在用 · 第一格换成 z、z 不重复；
    /// 点了号却起不成 ⇒ 新记的那一条撤掉。
    #[test]
    fn pinning_a_known_session_keeps_its_pool_and_a_failed_start_is_undone() {
        let home = Home::new("pin-known");
        let (setup, own) = (home.setup(), home.own());
        preset(&setup, &own, "s", claude(), false, NOW).expect("记");
        setup
            .change(&own, |b| {
                let s = b.sessions.get_mut("s").expect("那一条");
                s.current = "y".into();
                s.temp = vec!["y".into(), "z".into()];
                s.off = vec!["x".into()];
                s.push_log(book::Log {
                    at: NOW + 1,
                    from: "z".into(),
                    to: "y".into(),
                    cause: book::Cause::Order,
                    why: None,
                    saw: None,
                });
            })
            .expect("改");
        let had = home.store().now().sessions["s"].log.clone();
        assert_eq!(had.len(), 1);
        preset_pinned(&setup, &own, "s", claude(), "z", NOW + 5).expect("记");
        let s = home.store().now().sessions["s"].clone();
        assert_eq!(s.pool, None, "原来选的不轮换照留");
        assert_eq!(s.off, vec!["x".to_string()]);
        assert_eq!(s.log, had, "换号记录照留");
        assert_eq!((s.start.as_str(), s.current.as_str()), ("z", "z"));
        assert_eq!(s.temp, vec!["z".to_string(), "y".to_string()]);

        preset_pinned(&setup, &own, "new", claude(), "z", NOW).expect("记");
        forget_preset(&setup, &own, "new");
        assert!(
            !home.store().now().sessions.contains_key("new"),
            "起不成撤掉"
        );
    }
}
