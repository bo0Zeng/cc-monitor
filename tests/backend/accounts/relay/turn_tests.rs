//! 中转发之前那一问（问池子调度要号、照它备料）：只在节点上判、节点之间一发都不叫策略（#28）；节点怎么让池子重判；429 同一发重判；停发回「用满」；
//! 推演借用速只借同一档的号、借不到不编数。临时家目录、假凭据、自己的节点通道（不跟并行的判据串）、不起中转。

use super::Swap;
use crate::accounts::quota::ledger::{self, Ledger};
use crate::accounts::relay::rotate::{Go, Hop, Turn, Unready};
use crate::accounts::rotation::nodes::Source;
use crate::accounts::rotation::rules::book::{self, Cause};
use crate::accounts::rotation::rules::decide::{Decision, Me, Pick, Seat};
use crate::accounts::rotation::rules::{Acct, Member, Pool};
use crate::accounts::rotation::setup::{script, shelf, uses};
use crate::accounts::rotation::{self, RotationStore};
use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};
use std::sync::Arc;

const UUID_A: &str = "aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa";
const UUID_B: &str = "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb";
const SID: &str = "s-turn";

fn now() -> u64 {
    crate::common::time::now_secs()
}

/// 续令牌一律发到本机一个绑着不听的口（拨了必被拒），绝不发到那一家的真端点。
fn dead_token_endpoint() -> crate::accounts::oauth::TokenEndpoint {
    let port = crate::refusing_port::refusing_port();
    crate::accounts::oauth::TokenEndpoint {
        base: backend_relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
        rest: "/v1/oauth/token".into(),
        deadline: std::time::Duration::from_millis(2_000),
    }
}

struct Home {
    root: std::path::PathBuf,
    tx: crate::accounts::rotation::nodes::Nodes,
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Home {
    /// a · b 两个订阅号（假凭据、假身份；订阅档各给 `tiers`，`None` ＝ 凭据里没有那一格）。
    fn new(tag: &str, tiers: [Option<&str>; 2]) -> Self {
        let root = std::env::temp_dir().join(format!("ccm-turn-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for ((id, uuid), tier) in [("a", UUID_A), ("b", UUID_B)].into_iter().zip(tiers) {
            let dir = root.join("accts").join(id);
            std::fs::create_dir_all(&dir).expect("mkdir");
            let far = (now() + 3600) * 1000;
            let tier = tier.map_or(String::new(), |t| format!(",\"rateLimitTier\":\"{t}\""));
            std::fs::write(
                dir.join(".credentials.json"),
                format!("{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-{id}\",\"refreshToken\":\"fake-refresh\",\"expiresAt\":{far}{tier}}}}}"),
            )
            .expect("creds");
            std::fs::write(
                dir.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
            )
            .expect("identity");
        }
        Self {
            root,
            tx: tokio::sync::broadcast::channel(256).0,
        }
    }

    fn own(&self) -> crate::platform::fs::Own {
        crate::platform::fs::Own::issue_data_at(&self.root)
    }

    fn ledger(&self) -> Arc<Ledger> {
        Arc::new(Ledger::open(
            Some(self.root.join(ledger::FILE_NAME)),
            self.tx.clone(),
            Default::default(),
        ))
    }

    fn hop(&self) -> Hop {
        self.hop_at(dead_token_endpoint())
    }

    /// 续令牌发到 `ep`。
    fn hop_at(&self, ep: crate::accounts::oauth::TokenEndpoint) -> Hop {
        let accts = self.root.join("accts");
        Hop::new(
            Arc::new(RotationStore::with_nodes(
                Some(self.root.join(rotation::FILE_NAME)),
                self.tx.clone(),
            )),
            self.ledger(),
            Some(self.root.clone()),
            Arc::new(move |_| {
                Some(acct_core::AccountBook {
                    accounts: ["a", "b"]
                        .iter()
                        .map(|id| {
                            crate::accounts::relay::rotate::test_support::book_row(
                                id,
                                Some(accts.join(id)),
                                false,
                            )
                        })
                        .collect(),
                })
            }),
            crate::accounts::relay::rotate::HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            Some(ep),
        )
    }

    /// 新会话用的那份：「照列表先后」的代码 ＋ 号列表 a · b、5 小时窗上限 `cap`（`None` ＝ 用满为止）、软 / 硬。
    fn strategy(&self, cap: Option<u8>, hard: bool) {
        let caps = match cap {
            Some(n) => serde_json::json!({"5h": [{"from": 0, "to": 1440, "v": n}]}),
            None => serde_json::json!({}),
        };
        let src = crate::accounts::rotation::setup::samples::of(0);
        let mut head = script::parse(src).expect("读得懂").head;
        head.settings = serde_json::json!({
            "caps": caps,
            "capKind": if hard { "hard" } else { "soft" },
            "accounts": [{"start": true}, {"id": "b"}],
        });
        head.tz = Some("UTC".into());
        shelf::write_file(
            &self.own(),
            "t",
            &script::with_head(src, &head).expect("头"),
        )
        .expect("写");
        uses::Setup::of(Arc::new(RotationStore::at(Some(
            self.root.join(rotation::FILE_NAME),
        ))))
        .adopt(&self.own(), Some("t"))
        .expect("w");
    }

    /// 额度账上记一条：`acct` 的 5 小时窗用到 `used`（0–1），一小时后重置；`sid` ＝ 哪个会话的回包带来的。
    fn seen(&self, l: &Ledger, sid: Option<&str>, acct: &str, used: f64, at: u64) {
        let r = QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(at + 3_600),
            windows: vec![QuotaWindow {
                name: "five_hour".into(),
                used: Some(used),
                resets_at: Some(at + 3_600),
                warned_at: None,
            }],
            overage: None,
        };
        ledger::record_seen(l, &self.own(), sid, "claude-code", acct, r, at);
    }

    fn session(&self) -> book::Session {
        RotationStore::at(Some(self.root.join(rotation::FILE_NAME)))
            .now()
            .sessions[SID]
            .clone()
    }
}

fn body() -> Vec<u8> {
    let user_id = format!(
        "{{\"device_id\":\"{}\",\"account_uuid\":\"{UUID_A}\",\"session_id\":\"{SID}\"}}",
        "d".repeat(64)
    );
    serde_json::to_vec(
        &serde_json::json!({"model": "m", "messages": [], "metadata": {"user_id": user_id}}),
    )
    .expect("json")
}

fn steer(hop: &Hop, own: &crate::platform::fs::Own, at: u64) -> Go {
    let b = body();
    let none = |_: &str| None;
    hop.steer(
        &Turn {
            agent: "claude-code",
            start: "a",
            rotate: true,
            sid: SID,
            body: &b,
            row: &none,
            now: at,
        },
        own,
    )
    .go
}

/// 这个进程里重跑过几次判。
fn runs(hop: &Hop) -> u64 {
    hop.pools.runs()
}

fn which(g: &Go) -> &str {
    match g {
        Go::Start => "a",
        Go::Sub { account, .. } | Go::Api { account, .. } => account,
        Go::Hold { .. } => "hold",
    }
}

/// ★ 新会话默认不轮换：没选策略 ⇒ 只用开会话的号（它用满了也不换），一次都不叫策略；会话照样记下（界面能给它选一份）。
#[test]
fn without_a_strategy_a_session_keeps_its_start_account() {
    let home = Home::new("none", [None, None]);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 1.0, t);
    for i in 0..5 {
        assert_eq!(which(&steer(&hop, &own, t + i)), "a");
    }
    assert_eq!(runs(&hop), 0, "没选策略也叫了策略");
    let s = home.session();
    assert!(
        s.log.is_empty() && hop.store.now().plan_for(&s).is_none(),
        "会话该记下、不带策略"
    );
}

/// ★ 不轮换 ＝ 不自动换：手动换到 b（会话那一条的在用号写成 b）之后，发照 b 走；b 用满了也不自动换回 a，一次都不叫策略。
#[test]
fn without_a_strategy_a_manual_switch_takes_the_send() {
    let home = Home::new("none-manual", [None, None]);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    assert_eq!(which(&steer(&hop, &own, t)), "a");
    rotation::face_change(&hop.store, &own, |b| {
        if let Some(s) = b.sessions.get_mut(SID) {
            s.current = "b".into();
        }
    })
    .expect("w");
    assert_eq!(
        which(&steer(&hop, &own, t + 1)),
        "b",
        "手动换了号，发的还是开会话的号"
    );
    home.seen(&hop.quota, None, "b", 1.0, t + 2);
    assert_eq!(which(&steer(&hop, &own, t + 3)), "b", "不轮换却自动换了号");
    assert_eq!(runs(&hop), 0, "没选策略也叫了策略");
}

/// ★ 开窗归核心：判一次就把那一判照事实挑的 `warm` 交给开窗那一口（策略没交也一样）：
/// a 的 5 小时窗在计时 ⇒ 不开；b 回看期里一份读数都没有 ⇒ 发一句才有事实。
#[test]
fn a_judge_hands_its_warm_list_to_the_warm_port() {
    let home = Home::new("warm", [None, None]);
    home.strategy(None, false);
    let mut hop = home.hop();
    let got: Arc<std::sync::Mutex<Vec<(String, Vec<String>)>>> = Arc::default();
    let rec = Arc::clone(&got);
    hop.warm = Arc::new(
        move |agent: &str, accts: &[String], _: &crate::platform::fs::Own, _: u64| {
            rec.lock()
                .expect("lock")
                .push((agent.to_string(), accts.to_vec()));
        },
    );
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.2, t);
    assert_eq!(which(&steer(&hop, &own, t + 1)), "a");
    assert_eq!(runs(&hop), 1);
    assert_eq!(
        *got.lock().expect("lock"),
        vec![("claude-code".to_string(), vec!["b".to_string()])]
    );
}

/// ★ #28：两个节点之间 100 发，策略一次都不重跑（第一发判一次，之后照缓存），结论没变不写盘；过了下一个已知节点（a 的重置）⇒ 重跑。
#[test]
fn a_hundred_sends_between_two_nodes_run_the_strategy_once() {
    let home = Home::new("between", [None, None]);
    home.strategy(None, false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.5, t);
    for i in 0..100 {
        assert_eq!(which(&steer(&hop, &own, t + i)), "a");
    }
    assert_eq!(runs(&hop), 1, "节点之间重跑了");
    let stamp = || {
        std::fs::metadata(home.root.join(rotation::FILE_NAME))
            .and_then(|m| m.modified())
            .ok()
    };
    let before = stamp();
    for i in 100..110 {
        steer(&hop, &own, t + i);
    }
    assert_eq!(stamp(), before, "结论没变也写了盘");
    steer(&hop, &own, t + 3_601);
    assert_eq!(runs(&hop), 2, "过了 a 的重置（下一个已知节点）没重跑");
}

/// ★ 节点作废缓存：事实那几种（`quota.json` 被写）⇒ 重跑；会话那一条在别处改了（快照不同）⇒ 重跑。
#[test]
fn fact_nodes_and_a_changed_session_rerun() {
    let home = Home::new("nodes", [None, None]);
    home.strategy(None, false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    steer(&hop, &own, t);
    steer(&hop, &own, t + 1);
    assert_eq!(runs(&hop), 1);
    hop.quota.notify(Source::QuotaFile, None);
    steer(&hop, &own, t + 2);
    assert_eq!(runs(&hop), 2, "quota.json 那一件没作废缓存");
    rotation::face_change(&hop.store, &own, |b| {
        b.sessions.get_mut(SID).expect("有").temp = vec!["b".into()];
    })
    .expect("w");
    steer(&hop, &own, t + 3);
    assert_eq!(runs(&hop), 3, "会话那一条变了没重跑");
}

/// ★ 读数节点：这个会话自己的读数没越过它记着的 `wake.when`（上限 80）⇒ 不重跑；越过 ⇒ 重跑、换到 b；
/// 别的会话的读数也一样：普通读数不判。
#[test]
fn an_own_reading_reruns_only_past_its_wake_reading() {
    let home = Home::new("wake", [None, None]);
    home.strategy(Some(80), false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, Some(SID), "a", 0.5, t);
    assert_eq!(which(&steer(&hop, &own, t)), "a");
    home.seen(&hop.quota, Some(SID), "a", 0.7, t + 1);
    assert_eq!(which(&steer(&hop, &own, t + 2)), "a");
    assert_eq!(runs(&hop), 1, "自己的读数没越过 80 也重跑了");
    home.seen(&hop.quota, Some("s-other"), "b", 0.1, t + 3);
    steer(&hop, &own, t + 4);
    assert_eq!(runs(&hop), 1, "别的会话的普通读数也不重判");
    home.seen(&hop.quota, Some(SID), "a", 0.85, t + 5);
    assert_eq!(which(&steer(&hop, &own, t + 6)), "b", "越过 80 没换");
    assert_eq!(runs(&hop), 2);
    let s = home.session();
    assert_eq!(
        (s.current.as_str(), s.log.last().map(|l| &l.cause)),
        ("b", Some(&Cause::Order))
    );
}

/// ★ 这个会话自己的读数没越过 `wake.when`，但让在用的号事实上发不出去了（回包说已拒）⇒ 照样作废、重跑、换到 b。
#[test]
fn an_own_reading_that_bars_the_account_in_use_reruns() {
    let home = Home::new("ownbar", [None, None]);
    home.strategy(Some(80), false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, Some(SID), "a", 0.5, t);
    assert_eq!(which(&steer(&hop, &own, t)), "a");
    let r = QuotaReading {
        status: Some(QuotaStatus::Rejected),
        refused: true,
        limiting: Some("five_hour".into()),
        resets_at: Some(t + 3_600),
        windows: vec![QuotaWindow {
            name: "five_hour".into(),
            used: Some(0.5),
            resets_at: Some(t + 3_600),
            warned_at: None,
        }],
        overage: None,
    };
    ledger::record_seen(&hop.quota, &own, Some(SID), "claude-code", "a", r, t + 1);
    assert_eq!(
        which(&steer(&hop, &own, t + 2)),
        "b",
        "在用的号发不出去了还照缓存发"
    );
}

/// ★ #27：回包被拒 ⇒ 同一发里带着 `tried` 再判一次，换到 b、记「事实上发不出去」。
#[test]
fn a_refusal_rejudges_in_the_same_send() {
    let home = Home::new("refused", [None, None]);
    home.strategy(None, false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    steer(&hop, &own, t);
    let b = body();
    let none = |_: &str| None;
    let heard = QuotaReading {
        status: None,
        refused: true,
        limiting: None,
        resets_at: Some(t + 600),
        windows: Vec::new(),
        overage: None,
    };
    let go = hop
        .on_refused(
            &Turn {
                agent: "claude-code",
                start: "a",
                rotate: true,
                sid: SID,
                body: &b,
                row: &none,
                now: t + 1,
            },
            "a",
            &heard,
            &["a".to_string()],
            &own,
        )
        .expect("换得了")
        .go;
    assert_eq!(which(&go), "b");
    let s = home.session();
    assert_eq!(
        (s.current.as_str(), &s.log[0].cause),
        ("b", &Cause::Unusable)
    );
}

/// ★ 429 同一发的重判不等账本那把锁：锁被别处拿着（那边正要把 b 从这个会话里去掉）⇒ 这一发照锁外那一份判、交回去处，
/// 这一判不写（会话还在 a），也不等别处放锁；放锁之后再被拒一回、重判，看得见 b 不用了（a 刚被拒、b 不用 ⇒ 停发）。
#[test]
fn a_refusal_rejudges_without_waiting_on_the_ledger_lock() {
    let home = Home::new("refused-lock", [None, None]);
    home.strategy(None, false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    steer(&hop, &own, t);
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (go_on_tx, go_on_rx) = std::sync::mpsc::channel::<()>();
    let path = home.root.join(rotation::FILE_NAME);
    let other_own = home.own();
    let other = std::thread::spawn(move || {
        let store = RotationStore::at(Some(path));
        let mut waited_out = false;
        rotation::face_change(&store, &other_own, |b| {
            held_tx.send(()).expect("通知");
            // 拿着锁，等那一发交回之后才去掉 b、放锁（等的上限只为不卡死判据：那一发要是在等这把锁，就等到这里超时）。
            waited_out = go_on_rx
                .recv_timeout(std::time::Duration::from_secs(30))
                .is_err();
            if let Some(s) = b.sessions.get_mut(SID) {
                s.off.push("b".into());
            }
        })
        .expect("写");
        waited_out
    });
    held_rx.recv().expect("锁拿到了");
    let b = body();
    let none = |_: &str| None;
    let heard = QuotaReading {
        status: None,
        refused: true,
        limiting: None,
        resets_at: Some(t + 600),
        windows: Vec::new(),
        overage: None,
    };
    let refused_at = |now: u64| {
        hop.on_refused(
            &Turn {
                agent: "claude-code",
                start: "a",
                rotate: true,
                sid: SID,
                body: &b,
                row: &none,
                now,
            },
            "a",
            &heard,
            &["a".to_string()],
            &own,
        )
    };
    let go = refused_at(t + 1);
    let still = home.session();
    go_on_tx.send(()).ok();
    assert!(!other.join().expect("线程"), "这一发等别处放了锁才交回");
    assert_eq!(
        go.as_ref().map(|s| which(&s.go)),
        Some("b"),
        "照锁外那一份判"
    );
    assert_eq!(still.current, "a", "别处攥着锁，这一判写进了账本");
    assert_eq!(home.session().current, "a");
    assert_eq!(
        refused_at(t + 2).as_ref().map(|s| which(&s.go)),
        Some("hold"),
        "放锁之后下一发重判看得见 b 不用了 ⇒ 停发"
    );
}

/// ★ 硬上限两个号都到了 ⇒ 停发：回那一家的「用满」回包；记一条停发、同一个 `until` 不重记。
#[test]
fn hard_caps_on_every_account_hold_the_send() {
    let home = Home::new("hold", [None, None]);
    home.strategy(Some(50), true);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.6, t);
    home.seen(&hop.quota, None, "b", 0.7, t);
    let g = steer(&hop, &own, t + 1);
    let Go::Hold { reply } = &g else {
        panic!("该停发：{}", which(&g));
    };
    assert!(reply.status.starts_with("429"), "{}", reply.status);
    hop.quota.notify(Source::QuotaFile, None);
    steer(&hop, &own, t + 2);
    let holds = home
        .session()
        .log
        .iter()
        .filter(|l| matches!(l.cause, Cause::Hold { .. }))
        .count();
    assert_eq!(holds, 1, "同一个 until 重记了");
}

/// ★ 换到的号接不上（令牌过期、续期被拒）⇒ 那一号没换成、不记：记录里不出「a → b」再接一条（同一秒两条，其中一条是没发生的）。
/// 这份策略里 a 过了软上限、b 接不上：重判照新的事实（b 要登录）⇒ 号都没额度、软上限照用 a；记录里没有一条换号、在用的号仍是 a。
#[test]
fn a_switch_whose_account_cannot_be_reached_is_not_logged() {
    let home = Home::new("unreached", [None, None]);
    home.strategy(Some(50), false);
    let far_past = (now() - 3_600) * 1000;
    std::fs::write(
        home.root.join("accts/b/.credentials.json"),
        format!("{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-b\",\"refreshToken\":\"fake-refresh\",\"expiresAt\":{far_past}}}}}"),
    )
    .expect("creds");
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.6, t);
    let b = body();
    let none = |_: &str| None;
    let out = hop.steer(
        &Turn {
            agent: "claude-code",
            start: "a",
            rotate: true,
            sid: SID,
            body: &b,
            row: &none,
            now: t + 1,
        },
        &own,
    );
    assert_ne!(which(&out.go), "b", "b 接不上还发给了它");
    assert_eq!(
        out.missed,
        vec![("b".to_string(), Unready::NeedsLogin)],
        "策略选的号换不过去，结局里没照实说为什么"
    );
    let s = home.session();
    let log: Vec<(&str, &str)> = s
        .log
        .iter()
        .map(|l| (l.from.as_str(), l.to.as_str()))
        .collect();
    assert_eq!(
        (s.current.as_str(), log),
        ("a", vec![]),
        "没换成的那一号记进了换号记录：{:?}",
        s.log
    );
}

/// 本机的假令牌端点：每一发都答 `status`（不读请求体里的令牌）；回端点与「收到过几发」。
fn counting_token_endpoint(
    status: u16,
) -> (
    crate::accounts::oauth::TokenEndpoint,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    use std::io::{BufRead, Read as _, Write as _};
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = l.local_addr().expect("addr").port();
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h2 = Arc::clone(&hits);
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let mut r = std::io::BufReader::new(s.try_clone().expect("clone"));
            let mut clen = 0usize;
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            let _ = r.read_exact(&mut vec![0u8; clen]);
            h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let answer = r#"{"error":"invalid_grant"}"#;
            let _ = s.write_all(
                format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .as_bytes(),
            );
        }
    });
    (
        crate::accounts::oauth::TokenEndpoint {
            base: backend_relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
            rest: "/v1/oauth/token".into(),
            deadline: std::time::Duration::from_millis(2_000),
        },
        hits,
    )
}

/// b 的访问令牌已过期（有刷新令牌）：要用它就得去续。
fn expire_b(home: &Home) {
    let far_past = (now() - 3_600) * 1000;
    std::fs::write(
        home.root.join("accts/b/.credentials.json"),
        format!("{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-b\",\"refreshToken\":\"fake-refresh\",\"expiresAt\":{far_past}}}}}"),
    )
    .expect("creds");
}

fn fact_b(hop: &Hop, at: u64) -> Option<(crate::accounts::quota::facts::FactWhy, Option<u64>)> {
    hop.fact_one(
        "claude-code",
        &hop.book(),
        "b",
        &|_| None,
        at,
        &crate::common::time::Tz::default(),
    )
    .blocked
    .map(|b| (b.why, b.until))
}

/// ★ 换到的号续不上令牌、端点不收那个刷新令牌 ⇒ 当场成那个号的事实「需重新登录」（不带时刻）：事实里它用不了，
/// 下一发不再去续、也不再排它；那个号的登录文件换了（重新登录）、节点一到 ⇒ 再试，接得上就换过去。
#[test]
fn a_refused_renewal_bars_the_account_until_its_login_changes() {
    let home = Home::new("relogin", [None, None]);
    home.strategy(Some(50), false);
    expire_b(&home);
    let (ep, hits) = counting_token_endpoint(400);
    let hop = home.hop_at(ep);
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.6, t);
    let hits = || hits.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(fact_b(&hop, t), None, "还没去续时 b 是能用的");
    assert_ne!(which(&steer(&hop, &own, t + 1)), "b");
    assert_eq!(hits(), 1);
    use crate::accounts::quota::facts::FactWhy;
    assert_eq!(
        fact_b(&hop, t + 1),
        Some((FactWhy::Login, None)),
        "续不上没成事实"
    );
    for i in 2..6 {
        assert_ne!(which(&steer(&hop, &own, t + i)), "b");
    }
    assert_eq!(hits(), 1, "同一个号每一发都去续");
    let far = (now() + 3_600) * 1000;
    std::fs::write(
        home.root.join("accts/b/.credentials.json"),
        format!("{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-b\",\"refreshToken\":\"fake-refresh-2\",\"expiresAt\":{far}}}}}"),
    )
    .expect("creds");
    assert_eq!(fact_b(&hop, t + 6), None, "重新登录之后还记着续不上");
    hop.quota.notify(Source::Logins, None);
    assert_eq!(which(&steer(&hop, &own, t + 7)), "b", "重新登录之后没再试");
}

/// ★ 续期那一发一时没成（端点答 500）⇒ 事实「续不上 · 几点再试」：到那一刻之前不再去续，到点（已知节点）再试一次。
#[test]
fn a_failed_renewal_retries_at_the_time_it_names() {
    let home = Home::new("retry", [None, None]);
    home.strategy(Some(50), false);
    expire_b(&home);
    let (ep, hits) = counting_token_endpoint(500);
    let hop = home.hop_at(ep);
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, None, "a", 0.6, t);
    let hits = || hits.load(std::sync::atomic::Ordering::SeqCst);
    assert_ne!(which(&steer(&hop, &own, t + 1)), "b");
    assert_eq!(hits(), 1);
    use crate::accounts::quota::facts::FactWhy;
    let Some((FactWhy::Login, Some(again))) = fact_b(&hop, t + 1) else {
        panic!("续不上没成带时刻的事实：{:?}", fact_b(&hop, t + 1));
    };
    assert!(again > t + 1, "再试的时刻不在以后：{again}");
    for i in [2, 3, again - t - 1] {
        steer(&hop, &own, t + i);
    }
    assert_eq!(hits(), 1, "约的时刻之前又去续了");
    steer(&hop, &own, again);
    assert_eq!(hits(), 2, "到了约的时刻没再试");
}

// ── 推演的用速：只量、不借、量不到不编数 ───────────────────────────────────────────────

fn acct(id: &str, used: f64, rate: Option<f64>, t: u64) -> crate::accounts::rotation::rules::Acct {
    let mut a = crate::accounts::rotation::rules::Acct {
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
    (w.used, w.resets, w.rate) = (used, Some(t + 5 * 3600), rate);
    a
}

fn fixture_by_list() -> crate::accounts::rotation::rules::Adopted {
    let f = script::parse(crate::accounts::rotation::setup::samples::of(0)).expect("读得懂");
    crate::accounts::rotation::setup::adopted_of_file("", "", &f, None)
}

/// ★ 推演：在用的号额度账里量不到用速 ⇒ 推演里不出现估出来的换号时刻（那一段标「用到上限的时刻还不知道」），也不拿别的号的数顶；
/// 量得到 ⇒ 照它换算（20 → 80 照 0.5 %/分是 120 分钟）。
#[test]
fn the_simulation_never_makes_up_a_rate() {
    use crate::accounts::rotation::rules::simulate;
    let t = now() - now() % 60;
    let file = fixture_by_list();
    let settings = serde_json::json!({
        "caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]},
        "capKind": "soft",
        "accounts": [{"id": "b"}, {"id": "a"}],
    });
    let sigma = Member {
        start: "a".into(),
        current: "b".into(),
        ..Member::default()
    };
    let run = |rate: Option<f64>| {
        let pool = Pool {
            accounts: vec![
                {
                    // 7 天窗量得到、是 0（不涨）：只看 5 小时窗那一格。
                    let mut b = acct("b", 20.0, rate, t);
                    b.w("7d").rate = rate.map(|_| 0.0);
                    b
                },
                // a 量得到用速、但窗口没开（没人在用）：不涨，也不该被拿去顶 b 的。
                {
                    let mut a = acct("a", 0.0, Some(0.9), t);
                    a.w("5h").resets = None;
                    a
                },
            ],
            members: vec![sigma.clone()],
            settings: settings.clone(),
            now: t,
            ..Pool::default()
        };
        simulate::simulate(&pool, &file, &|_| 0, t + 4 * 3600)
    };
    let blind = run(None);
    assert!(
        blind.lines[0].switches().is_empty(),
        "编了一个换号时刻：{:?}",
        blind.lines[0].switches()
    );
    assert!(
        blind.lines[0].uses.iter().any(|u| u.cap_unknown),
        "没标「还不知道」"
    );
    let measured = run(Some(0.5));
    assert_eq!(
        measured.lines[0].switches(),
        [(t + 120 * 60, "a".to_string())]
    );
    assert!(!measured.lines[0].uses[0].cap_unknown);
}

/// ★ 别的会话在用的号：它在额度账里量得到的用速照样进推演（照它涨、到 100 那一刻它发不出去）。
#[test]
fn an_account_used_by_another_session_grows_at_its_own_rate() {
    use crate::accounts::rotation::rules::simulate;
    let t = now() - now() % 60;
    let settings =
        serde_json::json!({"caps": {}, "capKind": "soft", "accounts": [{"id": "a"}, {"id": "b"}]});
    let sigma = Member {
        start: "a".into(),
        current: "a".into(),
        ..Member::default()
    };
    let pool = Pool {
        accounts: vec![acct("a", 10.0, None, t), acct("b", 70.0, Some(0.5), t)],
        members: vec![sigma],
        settings,
        now: t,
        ..Pool::default()
    };
    let tl = simulate::simulate(&pool, &fixture_by_list(), &|_| 0, t + 4 * 3600);
    let b = &tl
        .lanes
        .iter()
        .find(|(id, _)| id == "b")
        .expect("b 那一行")
        .1;
    assert!(
        b.iter().any(|s| s.from == t + 3600 && !s.sendable),
        "b 照它的用速一小时后用满：{b:?}"
    );
}

/// 额度账上 a · b 两个号：5 小时窗开着、读数一小时没动（最近刚看到）⇒ 号的总用速量得到是 0；1% ≈ 1000 折合 token。
/// `b_weekly` ⇒ b 的读数里另有周用量那一格、5 小时窗没量过「1% ≈ 多少」。
fn idle_ledger(home: &Home, t: u64, b_weekly: bool) {
    let window = |name: &str| QuotaWindow {
        name: name.into(),
        used: Some(0.2),
        resets_at: Some(t + 3_600),
        warned_at: None,
    };
    let entry = |acct: &str| ledger::Observed {
        agent: "claude-code".into(),
        account: acct.into(),
        seen_at: t,
        reading: QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(t + 3_600),
            windows: if b_weekly && acct == "b" {
                vec![window("five_hour"), window("seven_day")]
            } else {
                vec![window("five_hour")]
            },
            overage: None,
        },
        windows_seen: Default::default(),
        trend: [(
            "five_hour".to_string(),
            ledger::Trend {
                since: t - 3_600,
                steps: Vec::new(),
            },
        )]
        .into_iter()
        .collect(),
        per_pct: [(
            "five_hour".to_string(),
            ledger::PerPct {
                tokens: 1_000,
                at: t,
            },
        )]
        .into_iter()
        .filter(|_| !(b_weekly && acct == "b"))
        .collect(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    };
    std::fs::write(
        home.root.join(ledger::FILE_NAME),
        serde_json::to_vec(&ledger::Book {
            accounts: vec![entry("a"), entry("b")],
        })
        .expect("json"),
    )
    .expect("ledger");
}

/// ★ 有没有周上限照读数里有没有周用量那一格；号那一窗的总用速照额度账（量得到 ⇒ 用速；读数一小时没动 ⇒ 0）。
#[test]
fn weekly_and_load_are_facts_of_the_reading() {
    let home = Home::new("others", [None, None]);
    let t = now();
    idle_ledger(&home, t, true);
    let hop = home.hop();
    let lib = hop.book();
    let fact = |acct: &str| {
        hop.fact_one(
            "claude-code",
            &lib,
            acct,
            &|_| None,
            t,
            &crate::common::time::Tz::default(),
        )
    };
    let has_7d = |acct: &str| fact(acct).windows.iter().any(|w| w.key == "7d");
    assert!(!has_7d("a"), "只有 5 小时窗");
    assert!(has_7d("b"), "读数里有周用量");
    // 总用速照额度账：读数一小时没动 ⇒ 量到没人在用（0）；池外负载由池子调度照成员扣（`schedule_tests`）。
    let load = |acct: &str| -> Option<f64> {
        hop.accts(
            "claude-code",
            &["a".to_string()],
            &serde_json::json!({}),
            &|_| None,
            t,
        )
        .into_iter()
        .find(|x| x.id == acct)
        .and_then(|x| x.win("5h").and_then(|w| w.load))
    };
    assert_eq!(load("a"), Some(0.0), "量到没人在用");
}

/// ★ 号的历史交给策略：照此刻挑的周窗 · 5 小时窗的原名问额度账 ⇒ 周重置时剩几点 · 开窗取整往哪边；账上没记 ⇒ 空着。
#[test]
fn the_past_of_an_account_comes_from_its_ledger_windows() {
    use crate::accounts::rotation::rules::{Acct, Past};
    let home = Home::new("past", [None, None]);
    let t = now();
    idle_ledger(&home, t, true);
    let path = home.root.join(ledger::FILE_NAME);
    let mut book = match ledger::read_at(&path) {
        ledger::Read::Present(b) => b,
        other => panic!("{other:?}"),
    };
    let b = book
        .accounts
        .iter_mut()
        .find(|o| o.account == "b")
        .expect("b");
    let r5 = (t + 3_600) / 600 * 600;
    b.history = [
        (
            "seven_day".to_string(),
            ledger::History {
                ends: vec![ledger::End {
                    resets: t - 86_400,
                    used: 0.62,
                    at: t - 90_000,
                }],
                opens: Vec::new(),
            },
        ),
        (
            "five_hour".to_string(),
            ledger::History {
                ends: Vec::new(),
                opens: vec![ledger::Open {
                    resets: r5,
                    seen: r5 - 18_000 - 180,
                }],
            },
        ),
    ]
    .into();
    std::fs::write(&path, serde_json::to_vec(&book).expect("json")).expect("ledger");
    let hop = home.hop();
    let lib = hop.book();
    let mut all: Vec<Acct> = ["a", "b"]
        .iter()
        .map(|id| {
            Acct::of_fact(
                "claude-code",
                &hop.fact_one(
                    "claude-code",
                    &lib,
                    id,
                    &|_| None,
                    t,
                    &crate::common::time::Tz::default(),
                ),
            )
        })
        .collect();
    hop.with_past("claude-code", &mut all, t);
    assert_eq!(all[0].past, Past::default(), "a 账上没记");
    assert_eq!(
        all[1].past,
        Past {
            weekly_left_at_reset: vec![38.0],
            grid_up: Some(true),
        }
    );
}

/// ★ 停发到 24 小时以外 ⇒ 记那一条停发时写一句「Claude Code 不会自己续」（它只在重置落在 24 小时内时挂「等到重置自动续」，
/// 2.1.314 核过）；24 小时以内 · 说不出停到几点 ⇒ 不写。
#[test]
fn a_hold_past_a_day_says_claude_code_will_not_resume_by_itself() {
    let t = now();
    let held = |until: Option<u64>| {
        let mut s = book::Session::fresh("claude-code", "a", t);
        let d = lone_decision(Pick::Hold {
            until,
            account: None,
        });
        let pool = lone_pool(Vec::new(), Me::default(), t);
        crate::accounts::rotation::schedule::apply(
            &mut s,
            &d.seats[0],
            &d,
            &pool,
            &pool.members[0].me,
            claude_resumes_within(),
        );
        s.log.last().expect("记了一条停发").why.clone()
    };
    let dur = copy_core::format_duration(24 * 3600 * 1000);
    let note = copy_core::copy_text("beRotation.hold.noAutoResume", &[("dur", &dur)]);
    assert_eq!(held(Some(t + 24 * 3600 + 1)), Some(note), "24 小时以外");
    assert_eq!(held(Some(t + 24 * 3600)), None, "正好 24 小时还在内");
    assert_eq!(held(Some(t + 3600)), None);
    assert_eq!(held(None), None, "说不出停到几点");
}

/// 只有会话 SID 一个成员的池子（`apply` 照它记那一判看的事实）。
fn lone_pool(facts: Vec<Acct>, me: Me, t: u64) -> Pool {
    Pool {
        agent: "claude-code".into(),
        accounts: facts
            .into_iter()
            .map(|x| Acct {
                agent: "claude-code".into(),
                ..x
            })
            .collect(),
        members: vec![Member {
            sid: SID.into(),
            me,
            ..Member::default()
        }],
        now: t,
        ..Pool::default()
    }
}

/// 那一条会话判成 `pick` 的一判（别的格空着）。
fn lone_decision(pick: Pick) -> Decision {
    let current = match &pick {
        Pick::Use(a) => a.clone(),
        Pick::Hold { .. } => "a".into(),
    };
    Decision {
        seats: vec![Seat {
            sid: SID.into(),
            order: vec![current.clone()],
            pick,
            current,
            temp: Vec::new(),
            skipped: Vec::new(),
            why: None,
            from_temp: false,
            fault: None,
        }],
        note: Default::default(),
        tn: None,
        wake_when: Vec::new(),
        memo: None,
        strategy_error: None,
        warm: Vec::new(),
        guest: Vec::new(),
    }
}

/// ★ 一判换号 ⇒ 记的那一条带着那一判看的事实：每号证据上有的每一窗（窗口键 · 窗长 · 在不在计时 · 用量 · 重置 · 用速 ·
/// 1% ≈ 多少 · 池外压在上面的，照窗长从短到长），本会话用速 · 起伏 · 上下文；策略给这一条的理由写成一句。
#[test]
fn a_switch_logs_the_facts_it_saw() {
    use crate::accounts::rotation::rules::WinState;
    let t = now();
    let mut a = acct("a", 91.234, Some(0.51234), t);
    {
        let w = a.w("5h");
        (w.away, w.per_pct, w.state) = (Some(0.2), Some(12_345), WinState::Open);
    }
    {
        let w = a.w("7d");
        (w.used, w.resets, w.state) = (40.0, Some(t + 3 * 86_400), WinState::Open);
    }
    // 30 天窗的键照字典序排在 5h 前头：记录里照窗长排。
    a.w("30d").used = 3.0;
    let b = acct("b", 12.0, None, t);
    let me = Me {
        pace: Some(1234.4),
        spread: Some(0.4567),
        context: Some(80_000),
        ..Me::default()
    };
    let mut d = lone_decision(Pick::Use("b".into()));
    d.seats[0].why = Some(serde_json::json!({"code": "text", "text": "a 到上限"}));
    let mut s = book::Session::fresh("claude-code", "a", t);
    let pool = lone_pool(vec![a, b], me, t);
    crate::accounts::rotation::schedule::apply(
        &mut s,
        &d.seats[0],
        &d,
        &pool,
        &pool.members[0].me,
        claude_resumes_within(),
    );
    let last = s.log.last().expect("记了一条");
    // 账本里存码 ＋ 数原样（一行 JSON）；读的时候帧面照文案表写成一句。
    assert_eq!(
        last.why.as_deref(),
        Some(
            serde_json::json!({"code": "text", "text": "a 到上限"})
                .to_string()
                .as_str()
        )
    );
    let saw = last.saw.clone().expect("记了事实");
    assert_eq!(
        serde_json::to_value(&saw).expect("json"),
        serde_json::json!({
            "accounts": [
                {"id": "a", "windows": [
                    {"key": "5h", "span": 5 * 3600, "open": true, "used": 91.23, "resets": t + 5 * 3600,
                     "rate": 0.5123, "tokensPerPct": 12_345, "away": 0.2},
                    {"key": "7d", "span": 7 * 86_400, "open": true, "used": 40.0, "resets": t + 3 * 86_400},
                    {"key": "30d", "span": 30 * 86_400, "open": false, "used": 3.0}
                ]},
                {"id": "b", "windows": [
                    {"key": "5h", "span": 5 * 3600, "open": false, "used": 12.0, "resets": t + 5 * 3600}
                ]}
            ],
            "pace": 1234.0,
            "spread": 0.457,
            "context": 80_000
        })
    );
}

// ── 替身家注册表喂进上游选择：换到接不上的号，结局带着为什么 ──

/// 替身家一家的换号：账号 0（家目录下那份配置）与号载体 `c`，会话起在 `a` 上、没选策略。
fn fake_hop(home: &Home) -> Hop {
    let c = home.root.join("accts").join("c");
    Hop::new(
        Arc::new(RotationStore::with_nodes(
            Some(home.root.join(rotation::FILE_NAME)),
            home.tx.clone(),
        )),
        home.ledger(),
        Some(home.root.clone()),
        Arc::new(move |_| {
            Some(acct_core::AccountBook {
                // 号表照实写是替身家的号（没说家只认默认那一家，替身家不是默认）。
                accounts: [
                    crate::accounts::relay::rotate::test_support::book_row("0", None, false),
                    crate::accounts::relay::rotate::test_support::book_row(
                        "c",
                        Some(c.clone()),
                        false,
                    ),
                ]
                .into_iter()
                .map(|a| acct_core::ManifestAccount {
                    agent: Some(crate::agents::fake::AGENT_KIND.to_string()),
                    ..a
                })
                .collect(),
            })
        }),
        crate::accounts::relay::rotate::HistoryPorts {
            live: Arc::new(std::collections::BTreeSet::new),
            once: std::sync::Arc::new(|_: &str| false),
            ring: Arc::new(|| {}),
        },
        Some(dead_token_endpoint()),
    )
    .among(crate::accounts::relay::rotate::test_support::fake_registry())
}

fn fake_steer(hop: &Hop, own: &crate::platform::fs::Own, at: u64) -> Swap {
    let b = b"{}".to_vec();
    let none = |_: &str| None;
    hop.steer(
        &Turn {
            agent: crate::agents::fake::AGENT_KIND,
            start: "a",
            rotate: true,
            sid: SID,
            body: &b,
            row: &none,
            now: at,
        },
        own,
    )
}

/// 手动把会话换到 `to`（会话那一条的在用号写成它）。
fn switch_to(hop: &Hop, own: &crate::platform::fs::Own, to: &str) {
    rotation::face_change(&hop.store, own, |b| {
        if let Some(s) = b.sessions.get_mut(SID) {
            s.current = to.into();
        }
    })
    .expect("w");
}

/// ★ 换到过期的账号 0（那一家声明不续不写）⇒ 这一发照开会话的号走，结局照实说换不过去是因为「不由 cc-monitor 续」（不是要重新登录）；
/// 换到没过期的号载体 ⇒ 换上它，结局里没有换不过去的号。
#[test]
fn a_switch_that_cannot_reach_its_account_says_why_in_the_outcome() {
    use crate::accounts::relay::rotate::test_support::fake_creds_in;
    let home = Home::new("fake-why", [None, None]);
    let hop = fake_hop(&home);
    let own = home.own();
    let t = now();
    fake_creds_in(&home.root.join("shared"), t - 7_200);
    fake_creds_in(&home.root.join("accts").join("c"), t - 60);
    assert!(matches!(fake_steer(&hop, &own, t).go, Go::Start));
    switch_to(&hop, &own, "0");
    let out = fake_steer(&hop, &own, t + 1);
    assert!(matches!(out.go, Go::Start), "接不上的账号 0 还发给了它");
    assert_eq!(
        out.missed,
        vec![("0".to_string(), Unready::BaseUntouched)],
        "换不过去的原因没照实带出来"
    );
    switch_to(&hop, &own, "c");
    let out = fake_steer(&hop, &own, t + 2);
    assert_eq!(which(&out.go), "c", "号载体没换上");
    assert!(out.missed.is_empty(), "{:?}", out.missed);
}

/// Claude 那一行登记的「客户端自己等到重置再续的最远时长」（照生产注册表里那一家的默认上游）。
fn claude_resumes_within() -> Option<u64> {
    crate::agents::REGISTRY
        .iter()
        .filter_map(|a| a.upstream.as_ref())
        .find(|u| u.route_id == "claude-code")
        .and_then(|u| u.resumes_within)
}

/// 照 `row` 认 key 表那一行（`steer` 的那一份恒是「表里没有」）。
fn steer_rowed(
    hop: &Hop,
    own: &crate::platform::fs::Own,
    at: u64,
    row: &dyn Fn(&str) -> Option<super::super::table::KeyRow>,
) -> Go {
    let b = body();
    hop.steer(
        &Turn {
            agent: "claude-code",
            start: "a",
            rotate: true,
            sid: SID,
            body: &b,
            row,
            now: at,
        },
        own,
    )
    .go
}

/// ★ 起会话的号是按量号（key 表里有它那一行）⇒ 轮换不碰它：a 用满、策略里列着 b，仍照 a 发（当不轮换记下这条会话）；
/// 对照：同一份家、a 不在 key 表里 ⇒ 换到 b。
#[test]
fn a_session_started_on_a_metered_account_is_not_rotated() {
    let keyed = |a: &str| (a == "a").then_some(super::super::table::KeyRow::REACH);
    let home = Home::new("metered", [None, None]);
    home.strategy(Some(50), false);
    let hop = home.hop();
    let own = home.own();
    let t = now();
    home.seen(&hop.quota, Some(SID), "a", 1.0, t);
    for i in 0..3 {
        assert_eq!(
            which(&steer_rowed(&hop, &own, t + i, &keyed)),
            "a",
            "起在按量号上的会话被轮换换走了"
        );
    }
    let s = home.session();
    assert!(s.pool.is_none(), "起在按量号上的会话该记成不轮换");
    // 上游拒了这一发：不换到 b（照原样把那份拒绝交回，或仍照 a）。
    let b = body();
    let heard = QuotaReading {
        status: None,
        refused: true,
        limiting: None,
        resets_at: Some(t + 600),
        windows: Vec::new(),
        overage: None,
    };
    let swapped = hop
        .on_refused(
            &Turn {
                agent: "claude-code",
                start: "a",
                rotate: true,
                sid: SID,
                body: &b,
                row: &keyed,
                now: t + 5,
            },
            "a",
            &heard,
            &["a".to_string()],
            &own,
        )
        .map(|s| which(&s.go).to_string());
    assert_ne!(swapped.as_deref(), Some("b"), "按量号被拒后被换到了 b");

    let plain = Home::new("metered-ctl", [None, None]);
    plain.strategy(Some(50), false);
    let hop = plain.hop();
    let own = plain.own();
    plain.seen(&hop.quota, Some(SID), "a", 1.0, t);
    assert_eq!(
        which(&steer(&hop, &own, t)),
        "b",
        "对照：订阅号用满该换到 b"
    );
}
