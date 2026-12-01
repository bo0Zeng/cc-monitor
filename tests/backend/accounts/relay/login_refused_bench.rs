//! 台架：假上游回 401。真中转 ＋ 生产段上游选择 ＋ 一个只回 401 的假上游，号 c 经中转发一发，
//! 从中转一路看到「要重新登录」落在哪几处：`needs_relogin` · 铃 · 节点 · 落盘 · 帧面登录态 · 账号清单成品那一行。
//! 需手动清单那一段（faces 的 `manual_of`）照同一份清单成品接上，由 `login_face_tests` 钉。
//! 家 · 账号库 · 凭据全在沙箱临时目录里，令牌是现编的假值；不起 claude、不碰真号。

use super::rotate::{HistoryPorts, Hop};
use super::table::RoutingTable;
use super::{Accounts, Upstreams};
use crate::accounts::quota::ledger::{self, Ledger};
use crate::accounts::quota::show::LoginState;
use crate::accounts::rotation::{self, RotationStore};
use crate::common::net::LOOPBACK;
use backend_relay::test_support::{
    listen, serve, DOWNSTREAM_DEADLINE, INFLIGHT_BODY_CAP, UPSTREAM_DEADLINE,
};
use comms_outward::{Relay, TapEvent, TapPort, TeeSink};
use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// 只回 401 的假上游：读完一发（请求行 · 头 · 正文），回「令牌不被认」；数收到几发。
fn spawn_refusing_upstream() -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind(SocketAddr::new(LOOPBACK, 0)).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let got = Arc::new(AtomicUsize::new(0));
    let g2 = Arc::clone(&got);
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let mut r = std::io::BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            let mut clen = 0usize;
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        clen = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            let mut body = vec![0u8; clen];
            let _ = r.read_exact(&mut body);
            g2.fetch_add(1, Ordering::SeqCst);
            let body = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid token"}}"#;
            let reply = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(reply.as_bytes());
            let _ = s.flush();
        }
    });
    (addr, got)
}

struct Mute;
impl TapPort for Mute {
    fn offer(&self, _ev: TapEvent) -> bool {
        false
    }
}

fn spawn_relay(accounts: Accounts) -> SocketAddr {
    let relay = Arc::new(Relay::new(
        Arc::new(accounts),
        backend_relay::test_support::test_keys(),
        TeeSink::to_port(Arc::new(Mute)),
        backend_relay::open_for(Arc::new(|_| None)),
        DOWNSTREAM_DEADLINE,
        UPSTREAM_DEADLINE,
        INFLIGHT_BODY_CAP,
    ));
    let listener = listen(0).expect("listen");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || serve(listener, relay, Default::default()));
    addr
}

/// 经中转发一整发，读回整段回包。
fn shoot(addr: SocketAddr, target: &str) -> String {
    let mut c = TcpStream::connect(addr).expect("connect relay");
    c.set_read_timeout(Some(guard_core::wall::CEILING))
        .expect("read deadline");
    let body = "{}";
    let req = format!(
        "POST /{}{target} HTTP/1.1\r\nHost: 127.0.0.1\r\nx-claude-code-session-id: s-bench\r\nContent-Length: {}\r\n\r\n{body}",
        backend_relay::test_support::TEST_KEY,
        body.len()
    );
    c.write_all(req.as_bytes()).expect("write");
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    out
}

const UUID_C: &str = "cccccccc-3333-4333-8333-cccccccccccc";

/// ★ 号 c 经中转发一发、上游回 401 ⇒ c 成了要重新登录：`needs_relogin` 列它、铃响一次、发了 `Login` 节点、那一记落了盘；
/// 帧面那一号登录态是需登录；账号清单成品并上它之后，c 那一行徽章需登录 · 选不了 · 盘上那一份登录还在 · 为什么写需登录。
#[test]
fn a_401_from_upstream_reaches_the_needs_list_inputs_and_the_account_row() {
    let root = test_home::scratch("login-refused-bench");
    let data = root.join(".cc-monitor");
    let accts = data.join("accounts");
    let dir = accts.join("c");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let far = (crate::common::time::now_secs() + 86_400) * 1000;
    std::fs::write(
        dir.join(".credentials.json"),
        format!(r#"{{"claudeAiOauth":{{"accessToken":"fake-access-of-c","refreshToken":"fake-refresh","expiresAt":{far}}}}}"#),
    )
    .expect("creds");
    std::fs::write(
        dir.join(".claude.json"),
        format!(r#"{{"oauthAccount":{{"accountUuid":"{UUID_C}"}}}}"#),
    )
    .expect("identity");
    std::fs::write(
        accts.join("accounts.json"),
        serde_json::json!({
            "version": 1,
            "accounts": [
                {"name": "c", "configDir": dir.to_string_lossy(), "isDefault": true, "mode": "isolated"}
            ]
        })
        .to_string(),
    )
    .expect("manifest");
    let own = crate::platform::fs::Own::issue_data_at(&data);
    let rang = Arc::new(AtomicUsize::new(0));
    // 节点发到这一条自己的通道（进程里那一条 `bus()` 同批别的判据也在发，容量一满落后的就丢，数不准）。
    let (tx, _) = tokio::sync::broadcast::channel::<crate::accounts::rotation::nodes::Node>(256);
    let hop = || {
        let r = Arc::clone(&rang);
        let d = dir.clone();
        Hop::new(
            Arc::new(RotationStore::with_nodes(
                Some(data.join(rotation::FILE_NAME)),
                tx.clone(),
            )),
            Arc::new(Ledger::open(
                Some(data.join(ledger::FILE_NAME)),
                tx.clone(),
                Default::default(),
            )),
            Some(root.clone()),
            Arc::new(move |_| {
                Some(acct_core::AccountBook {
                    accounts: vec![super::rotate::test_support::book_row(
                        "c",
                        Some(d.clone()),
                        false,
                    )],
                })
            }),
            HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: Arc::new(|_: &str| false),
                ring: Arc::new(move || {
                    r.fetch_add(1, Ordering::SeqCst);
                }),
            },
            None,
        )
    };
    let mut nodes = tx.subscribe();
    let (up, got) = spawn_refusing_upstream();
    let url = format!("http://127.0.0.1:{}", up.port());
    let upstreams =
        Upstreams::from_env(&move |k| (k == "CCM_AGENT_UPSTREAM_CLAUDE_CODE").then(|| url.clone()))
            .expect("默认上游");
    let relay = spawn_relay(
        Accounts::new(
            RoutingTable::build(std::iter::empty()),
            upstreams,
            own.clone(),
        )
        .rotating_with(hop()),
    );
    let agent = "claude-code";
    let looking = hop();
    let now = crate::common::time::now_secs();
    assert!(
        looking.needs_relogin(agent, now).is_empty(),
        "前提：还没人说 c 要重新登录"
    );

    let resp = shoot(relay, "/t/claude-code/c/v1/messages");
    assert!(
        resp.starts_with("HTTP/1.1 401"),
        "下游照原样拿到 401：{resp}"
    );
    assert_eq!(got.load(Ordering::SeqCst), 1, "那一发到了假上游");

    // 换号那一侧：要重新登录的名单 · 铃 · 节点。
    assert_eq!(looking.needs_relogin(agent, now), ["c".to_string()]);
    assert_eq!(rang.load(Ordering::SeqCst), 1, "需手动的铃响了一次");
    let logins = std::iter::from_fn(|| nodes.try_recv().ok())
        .filter(|n| n.source == crate::accounts::rotation::nodes::Source::Login)
        .count();
    assert!(
        logins >= 1,
        "发了一件 Login 节点（额度格 · 账号面板照它重读）"
    );
    // 落盘：后端重启不忘。
    let file = crate::accounts::oauth::missed::path_under(&data);
    let on_disk = std::fs::read_to_string(&file).expect("落了盘");
    assert!(on_disk.contains(&*dir.to_string_lossy()), "{on_disk}");
    // 帧面登录态（额度那几行 · 账号行紧凑格照它）。
    let lib = looking.book();
    assert_eq!(
        looking.show_facts(agent, &lib, "c", &|_| None, now).login,
        LoginState::NeedsLogin
    );
    // 账号清单成品（账号面板 · 新建会话选号表 · 起会话选号 · 手机账号页 · 需手动清单都读这一份）。
    let mut list = crate::accounts::manage::library::list_product_among(
        crate::agents::REGISTRY,
        &accts,
        Some(&root),
        &[],
        &|_| None,
        Some(agent),
        true,
    );
    let refused = looking.needs_relogin(agent, now);
    crate::accounts::manage::library::with_relogin(&mut list, |a| refused.contains(&a.name));
    let row = list
        .accounts
        .iter()
        .find(|r| r.scanned.name == "c")
        .expect("c 在清单里");
    let need = copy_core::copy_text("acct.tag.login", &[]);
    assert_eq!(row.badge.text.0, need, "徽章写需登录");
    assert!(row.badge.warn);
    assert!(!row.scanned.selectable, "选不了");
    assert!(!row.scanned.auth_ready);
    assert!(
        row.scanned.logged_in,
        "盘上那一份登录还在（需手动清单据此说要重新登录）"
    );
    assert_eq!(
        row.unselectable.as_ref().map(|w| w.0.as_str()),
        Some(need.as_str())
    );
    assert!(crate::accounts::manage::library::needs_login(&row.scanned));
    let _ = std::fs::remove_dir_all(&root);
}
