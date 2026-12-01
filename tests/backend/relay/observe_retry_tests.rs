//! 中转的 `observe` 口走到账号域那一头：真中转 ＋ 生产段的上游选择 ＋ 一个按鉴权头作答的假上游。

use crate::accounts::quota::ledger::{self, Ledger};
use crate::accounts::relay::{table::RoutingTable, Accounts, Upstreams};
use crate::common::net::LOOPBACK;
use crate::relay::test_support::{
    listen, serve, DOWNSTREAM_DEADLINE, INFLIGHT_BODY_CAP, UPSTREAM_DEADLINE,
};
use comms_outward::{Relay, TapEvent, TapPort, TeeSink};
use std::io::BufRead;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::Mutex;

/// 假上游收到的一发：鉴权头 · 请求体。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Got {
    /// 请求行里的目标（`/v1/messages` 那一截）。
    pub(super) target: String,
    pub(super) auth: Option<String>,
    pub(super) body: Vec<u8>,
}

/// 按鉴权头作答的假上游：`answer(鉴权头) -> 整段回包字节`。收到的每一发按序记下。
pub(super) fn spawn_judging_upstream(
    answer: fn(Option<&str>) -> String,
) -> (SocketAddr, Arc<Mutex<Vec<Got>>>) {
    let listener = TcpListener::bind(SocketAddr::new(LOOPBACK, 0)).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let got = Arc::new(Mutex::new(Vec::new()));
    let g2 = Arc::clone(&got);
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let mut r = std::io::BufReader::new(s.try_clone().expect("clone"));
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            let (mut clen, mut auth) = (0usize, None);
            loop {
                let mut h = String::new();
                let n = r.read_line(&mut h).unwrap_or(0);
                if n == 0 || h == "\r\n" {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap_or((&h, ""));
                let v = v.trim().to_string();
                if k.eq_ignore_ascii_case("content-length") {
                    clen = v.parse().unwrap_or(0);
                }
                if k.eq_ignore_ascii_case("authorization") || k.eq_ignore_ascii_case("x-api-key") {
                    auth = Some(v);
                }
            }
            let mut body = vec![0u8; clen];
            let _ = r.read_exact(&mut body);
            let reply = answer(auth.as_deref());
            let target = line.split(' ').nth(1).unwrap_or("").to_string();
            g2.lock().expect("lock").push(Got { target, auth, body });
            let _ = s.write_all(reply.as_bytes());
            let _ = s.flush();
        }
    });
    (addr, got)
}

/// 每 agent 一行的默认上游，Claude 那一家指到假上游（走生产段那条解析，只把旋钮换掉）。
pub(super) fn upstreams_at(up: SocketAddr) -> Upstreams {
    let url = format!("http://127.0.0.1:{}", up.port());
    Upstreams::from_env(&move |k| (k == "CCM_AGENT_UPSTREAM_CLAUDE_CODE").then(|| url.clone()))
        .expect("默认上游")
}

pub(super) fn spawn_relay_over(accounts: Accounts) -> SocketAddr {
    spawn_relay_tapped(accounts, Arc::new(Mute))
}

/// 同 [`spawn_relay_over`]，tap 那一口换成 `tap`。
fn spawn_relay_tapped(accounts: Accounts, tap: Arc<dyn TapPort>) -> SocketAddr {
    let relay = Arc::new(Relay::new(
        Arc::new(accounts),
        crate::relay::test_support::test_keys(),
        TeeSink::to_port(tap),
        crate::relay::open_for(std::sync::Arc::new(|_| None)),
        DOWNSTREAM_DEADLINE,
        UPSTREAM_DEADLINE,
        INFLIGHT_BODY_CAP,
    ));
    let listener = listen(0).expect("listen");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || serve(listener, relay, Default::default()));
    addr
}

struct Mute;
impl TapPort for Mute {
    fn offer(&self, _ev: TapEvent) -> bool {
        false
    }
}

/// 发一整发，读回整段回包。
pub(super) fn shoot(addr: SocketAddr, target: &str, headers: &str, body: &str) -> String {
    let mut c = TcpStream::connect(addr).expect("connect relay");
    c.set_read_timeout(Some(guard_core::wall::CEILING))
        .expect("read deadline");
    let req = format!(
        "POST /{}{target} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        crate::relay::test_support::TEST_KEY,
        body.len()
    );
    c.write_all(req.as_bytes()).expect("write");
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    out
}

pub(super) fn sse_200(extra: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n{extra}Connection: close\r\n\r\ndata: {{\"type\":\"message_stop\"}}\n\n"
    )
}

/// ★ 用量：回包头 → 上游选择按那一家的读法 → 额度账记在**答这一发的那个号**名下；下游拿到的回包一个字节没少。
#[test]
fn the_quota_headers_of_an_answer_land_in_the_ledger_under_the_account_that_answered() {
    fn answer(_auth: Option<&str>) -> String {
        sse_200(
            "anthropic-ratelimit-unified-status: allowed\r\n\
             anthropic-ratelimit-unified-5h-utilization: 0.25\r\n\
             anthropic-ratelimit-unified-5h-reset: 1800003600\r\n\
             anthropic-ratelimit-unified-representative-claim: five_hour\r\n",
        )
    }
    let (up, got) = spawn_judging_upstream(answer);
    let d = test_home::scratch("observe");
    let book = Arc::new(Ledger::at(Some(d.join(ledger::FILE_NAME))));
    let accounts = Accounts::new(
        RoutingTable::build(std::iter::empty()),
        upstreams_at(up),
        crate::platform::fs::Own::issue_data_at(&d),
    )
    .recording_to(Arc::clone(&book));
    let relay = spawn_relay_over(accounts);
    let resp = shoot(
        relay,
        "/t/claude-code/q/v1/messages",
        "authorization: Bearer from-the-agent\r\nx-claude-code-session-id: s-1\r\n",
        "{}",
    );
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert!(resp.contains("anthropic-ratelimit-unified-5h-utilization: 0.25"));
    assert_eq!(got.lock().expect("lock").len(), 1);
    let e = book.entry("claude-code", "q").expect("记在 q 名下");
    assert_eq!(
        (
            e.reading.windows[0].name.as_str(),
            e.reading.windows[0].used
        ),
        ("five_hour", Some(0.25))
    );
    assert!(book.entry("claude-code", "_").is_none());
    let on_disk = ledger::answer_of(Some(&d.join(ledger::FILE_NAME)), 0);
    assert_eq!(on_disk.accounts[0].account, "q");
    let _ = std::fs::remove_dir_all(&d);
}

// ── `retry` 口本身（中转的契约，不经账号域）：一个照本子作答的假上游选择 ─────────────────

/// 第一发原样转发（标签 `t0`）；回包被拒（或 `always`）⇒ 换头、换整份请求体再发（标签 `t1`、`t2` …）。
struct Scripted {
    up: comms_outward::Base,
    retry_to: comms_outward::Base,
    body: Vec<u8>,
    always: bool,
    asked: Mutex<Vec<Vec<String>>>,
}

impl comms_outward::Destinations for Scripted {
    fn resolve(
        &self,
        _mode: comms_outward::Mode,
        _key: &comms_outward::RouteKey,
        _ask: &comms_outward::Ask<'_>,
        act: &mut dyn FnMut(comms_outward::Destination<'_>),
    ) {
        act(comms_outward::Destination::Passthrough {
            upstream: &self.up,
            tag: "t0",
        });
    }

    fn retry(
        &self,
        _mode: comms_outward::Mode,
        _key: &comms_outward::RouteKey,
        _ask: &comms_outward::Ask<'_>,
        seen: &comms_outward::Heard<'_>,
        tried: &[&str],
        act: &mut dyn FnMut(comms_outward::Destination<'_>),
    ) {
        self.asked
            .lock()
            .expect("lock")
            .push(tried.iter().map(|t| t.to_string()).collect());
        if seen.status != 429 && !self.always {
            return;
        }
        let tag = format!("t{}", tried.len());
        act(comms_outward::Destination::Substitute {
            upstream: &self.retry_to,
            auth: comms_outward::AuthSwap {
                clear: &["Authorization", "x-api-key"],
                write: &[("Authorization", "Bearer swapped")],
            },
            body: Some(&self.body),
            tag: &tag,
        });
    }

    fn stream_label_headers(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn upstream_idle_reuse(&self) -> std::time::Duration {
        guard_core::wall::CEILING
    }
}

fn base_of(up: SocketAddr) -> comms_outward::Base {
    crate::relay::base_of(&format!("http://127.0.0.1:{}", up.port())).expect("base")
}

fn refused_429() -> String {
    "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}".to_string()
}

fn relay_over(d: Arc<dyn comms_outward::Destinations>) -> SocketAddr {
    let relay = Arc::new(Relay::new(
        d,
        crate::relay::test_support::test_keys(),
        TeeSink::to_port(Arc::new(Mute)),
        crate::relay::open_for(std::sync::Arc::new(|_| None)),
        DOWNSTREAM_DEADLINE,
        UPSTREAM_DEADLINE,
        INFLIGHT_BODY_CAP,
    ));
    let listener = listen(0).expect("listen");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || serve(listener, relay, Default::default()));
    addr
}

/// ★ 被拒 ⇒ 问 `retry`，换头 ＋ 换整份请求体重发；下游只拿到第二发的回包（第一发一个字节都没下去）。
#[test]
fn a_refused_answer_is_resent_elsewhere_and_only_the_second_answer_goes_down() {
    fn answer(auth: Option<&str>) -> String {
        if auth == Some("Bearer swapped") {
            sse_200("x-which: second\r\n")
        } else {
            refused_429()
        }
    }
    let (up, got) = spawn_judging_upstream(answer);
    let d = Arc::new(Scripted {
        up: base_of(up),
        retry_to: base_of(up),
        body: b"{\"swapped\":1}".to_vec(),
        always: false,
        asked: Mutex::new(Vec::new()),
    });
    let relay = relay_over(d.clone());
    let resp = shoot(
        relay,
        "/t/x/y/v1/messages",
        "authorization: Bearer mine\r\n",
        "{\"orig\":1}",
    );
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert!(resp.contains("x-which: second"));
    assert!(!resp.contains("429"));
    let got = got.lock().expect("lock").clone();
    assert_eq!(
        got,
        [
            Got {
                target: "/v1/messages".into(),
                auth: Some("Bearer mine".into()),
                body: b"{\"orig\":1}".to_vec()
            },
            Got {
                target: "/v1/messages".into(),
                auth: Some("Bearer swapped".into()),
                body: b"{\"swapped\":1}".to_vec()
            },
        ]
    );
    assert_eq!(
        *d.asked.lock().expect("lock"),
        [vec!["t0".to_string()], vec!["t0".into(), "t1".into()]]
    );
}

/// ★ 不打转：上游选择每次都说「再换」，中转也至多重发 8 次（一共 9 发），然后把手上那个回包原样交下去。
#[test]
fn the_relay_stops_resending_at_its_hard_cap() {
    fn answer(_auth: Option<&str>) -> String {
        refused_429()
    }
    let (up, got) = spawn_judging_upstream(answer);
    let d = Arc::new(Scripted {
        up: base_of(up),
        retry_to: base_of(up),
        body: b"{}".to_vec(),
        always: true,
        asked: Mutex::new(Vec::new()),
    });
    let resp = shoot(relay_over(d), "/t/x/y/v1/messages", "", "{}");
    assert!(resp.starts_with("HTTP/1.1 429"), "{resp}");
    assert_eq!(
        got.lock().expect("lock").len(),
        9,
        "第一发 ＋ 至多重发 8 发"
    );
}

/// 重发那一发断开 ⇒ 不再换，第一发那个拒绝原样交下去（不吞成 502）。
#[test]
fn a_resend_that_cannot_connect_hands_down_the_answer_in_hand() {
    fn answer(_auth: Option<&str>) -> String {
        refused_429()
    }
    let (up, got) = spawn_judging_upstream(answer);
    let closed = {
        let l = TcpListener::bind(SocketAddr::new(LOOPBACK, 0)).expect("bind");
        l.local_addr().expect("addr")
    };
    let d = Arc::new(Scripted {
        up: base_of(up),
        retry_to: base_of(closed),
        body: b"{}".to_vec(),
        always: false,
        asked: Mutex::new(Vec::new()),
    });
    let resp = shoot(relay_over(d), "/t/x/y/v1/messages", "", "{}");
    assert!(resp.starts_with("HTTP/1.1 429"), "{resp}");
    assert_eq!(got.lock().expect("lock").len(), 1);
}

/// 一个收下整条请求、一个字节都不回就关掉的上游（重发那一跳传输失败的样子）；回收到了几条请求。
fn spawn_silent_upstream() -> (SocketAddr, Arc<Mutex<usize>>) {
    let l = TcpListener::bind(SocketAddr::new(LOOPBACK, 0)).expect("bind");
    let at = l.local_addr().expect("addr");
    let seen = Arc::new(Mutex::new(0));
    let n = seen.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else { break };
            let mut r = std::io::BufReader::new(s);
            let mut len = 0usize;
            let mut line = String::new();
            while r.read_line(&mut line).is_ok_and(|k| k > 0) {
                if line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let mut body = vec![0; len];
            let _ = r.read_exact(&mut body);
            *n.lock().expect("lock") += 1;
        }
    });
    (at, seen)
}

/// 重发那一发发出去了、头读不出来 ⇒ 回中转自己的 502（带原因头），不冒充第一发那条 429：
/// 那条 429 带着前一个号的限流头，下游照它会停下报额度用满，而这一发其实已交给下一个号。
#[test]
fn a_resend_whose_head_never_arrives_answers_the_relays_own_502_not_the_first_refusal() {
    fn answer(_auth: Option<&str>) -> String {
        refused_429()
    }
    let (up, got) = spawn_judging_upstream(answer);
    let (silent, seen) = spawn_silent_upstream();
    let d = Arc::new(Scripted {
        up: base_of(up),
        retry_to: base_of(silent),
        body: b"{}".to_vec(),
        always: false,
        asked: Mutex::new(Vec::new()),
    });
    let resp = shoot(relay_over(d), "/t/x/y/v1/messages", "", "{}");
    assert!(resp.starts_with("HTTP/1.1 502"), "{resp}");
    assert!(
        resp.to_ascii_lowercase()
            .contains(&comms_outward::test_support::server::REASON_HEADER.to_ascii_lowercase()),
        "{resp}"
    );
    assert_eq!(got.lock().expect("lock").len(), 1);
    assert_eq!(*seen.lock().expect("lock"), 1, "重发那一发真发出去了");
}

// ── 换号：真中转 ＋ 生产段的上游选择（装上换号）＋ 按鉴权头作答的假上游；假凭据、临时家目录 ─────────────────

use crate::accounts::relay::rotate::Hop;
use crate::accounts::rotation::rules::book::{self, Cause};
use crate::accounts::rotation::{self, RotationStore};

const UUID_A: &str = "aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa";
const UUID_B: &str = "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb";
/// 起会话那个号的 claude 自己带的令牌（下游原样送来的）。
const AGENT_TOKEN: &str = "Bearer fake-token-of-a";
const B_TOKEN: &str = "fake-access-of-b";
const B_REFRESH: &str = "fake-refresh-of-b";

/// 判据里续令牌一律发到这里：本机一个刚关掉的口（断开 ⇒ 续不上），绝不发到那一家的真端点。
fn dead_token_endpoint() -> crate::accounts::oauth::TokenEndpoint {
    let port = TcpListener::bind(SocketAddr::new(LOOPBACK, 0))
        .and_then(|l| l.local_addr())
        .expect("bind")
        .port();
    crate::accounts::oauth::TokenEndpoint {
        base: crate::relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
        rest: "/v1/oauth/token".into(),
        deadline: std::time::Duration::from_millis(2_000),
    }
}

fn request_body(uuid: &str) -> String {
    let user_id = format!(
        "{{\"device_id\":\"{}\",\"account_uuid\":\"{uuid}\",\"session_id\":\"s-1\"}}",
        "d".repeat(64)
    );
    serde_json::to_string(&serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "你好"}],
        "metadata": {"user_id": user_id},
        "stream": true,
    }))
    .expect("json")
}

fn refused_with_quota() -> String {
    "HTTP/1.1 429 Too Many Requests\r\n\
     anthropic-ratelimit-unified-status: rejected\r\n\
     anthropic-ratelimit-unified-reset: 4000000000\r\n\
     anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
     anthropic-ratelimit-unified-5h-utilization: 1.02\r\n\
     anthropic-ratelimit-unified-5h-reset: 4000000000\r\n\
     Content-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
        .to_string()
}

/// 一个家目录：账号 a（起会话的号）、b 两个订阅号，各有假凭据与假身份。
struct Home {
    root: std::path::PathBuf,
}

impl Home {
    fn new(tag: &str) -> Self {
        let root = test_home::scratch(&format!("rot-{tag}"));
        // a 盘上的令牌就是 agent 那一发带的那一把（起在 a 上的会话拿的是 a 的令牌）。
        let a_token = AGENT_TOKEN.trim_start_matches("Bearer ");
        for (id, uuid, token) in [("a", UUID_A, a_token), ("b", UUID_B, B_TOKEN)] {
            let dir = root.join("accts").join(id);
            std::fs::create_dir_all(&dir).expect("mkdir");
            let far = (crate::common::time::now_secs() + 3600) * 1000;
            std::fs::write(
                dir.join(".credentials.json"),
                format!(
                    "{{\"claudeAiOauth\":{{\"accessToken\":\"{token}\",\"refreshToken\":\"{B_REFRESH}\",\"expiresAt\":{far},\"scopes\":[\"user:inference\"]}}}}"
                ),
            )
            .expect("creds");
            std::fs::write(
                dir.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
            )
            .expect("identity");
        }
        Self { root }
    }

    fn library(&self) -> crate::accounts::relay::rotate::BookAt {
        let accts = self.root.join("accts");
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
        })
    }

    fn rotation_path(&self) -> std::path::PathBuf {
        self.root.join(rotation::FILE_NAME)
    }

    /// `line` ＝ 两窗各设的上限（`None` ＝ 用满为止）。
    fn set_default(&self, enabled: &[&str], line: Option<u8>) {
        self.set_default_at(enabled, line, "continue");
    }

    /// 新会话（和已经有的会话）用的那份策略写成「照列表先后」那份代码 ＋ 这样的设置：起会话的号 ＋ `enabled` 里的号（照 a · b 的先后），
    /// 两窗上限 `line`（`None` ＝ 用满为止）；`at_limit` ＝ 都到上限后：`continue` ⇒ 软上限（接着用）· `stop` ⇒ 硬上限（停下）。
    fn set_default_at(&self, enabled: &[&str], line: Option<u8>, at_limit: &str) {
        use crate::accounts::rotation::setup::{script, shelf};
        let caps = match line {
            Some(n) => {
                serde_json::json!({"5h": [{"from": 0, "to": 1440, "v": n}], "7d": [{"from": 0, "to": 1440, "v": n}]})
            }
            None => serde_json::json!({}),
        };
        let mut accounts = vec![serde_json::json!({"start": true})];
        accounts.extend(
            ["a", "b"]
                .iter()
                .filter(|a| enabled.contains(a))
                .map(|a| serde_json::json!({"id": a})),
        );
        let kind = if at_limit == "stop" { "hard" } else { "soft" };
        let src = crate::accounts::rotation::setup::samples::of(0);
        let mut head = script::parse(src).expect("读得懂").head;
        head.settings = serde_json::json!({"caps": caps, "capKind": kind, "accounts": accounts});
        head.tz = Some("UTC".into());
        let text = script::with_head(src, &head).expect("头");
        shelf::write_file(&self.own(), "t-default", &text).expect("写策略");
        let setup = self.setup();
        setup.adopt(&self.own(), Some("t-default")).expect("write");
        // 已经有的会话也进池子（同在下拉里选这一份）。
        let sids: Vec<String> = setup.book.now().sessions.keys().cloned().collect();
        for sid in &sids {
            setup
                .join(
                    &self.own(),
                    sid,
                    Some(&cmd_wire::accounts::rotation::RotJoin::Machine),
                )
                .expect("write");
        }
    }

    /// 配置编辑层那一份（跟着这里的 `rotation.json`）。
    fn setup(&self) -> crate::accounts::rotation::setup::uses::Setup {
        crate::accounts::rotation::setup::uses::Setup::of(Arc::new(RotationStore::at(Some(
            self.rotation_path(),
        ))))
    }

    /// 起一个中转（一个后端进程那一份）：额度账 ＋ 轮换都落在这个家里。
    fn relay(&self, up: SocketAddr) -> SocketAddr {
        self.relay_on(up, self.library())
    }

    /// 同 [`Home::relay`]，账号库换成 `library`。
    fn relay_on(
        &self,
        up: SocketAddr,
        library: crate::accounts::relay::rotate::BookAt,
    ) -> SocketAddr {
        spawn_relay_over(self.accounts_on(up, library))
    }

    /// 生产段的上游选择：额度账 ＋ 轮换都落在这个家里，账号库是 `library`。
    fn accounts_on(
        &self,
        up: SocketAddr,
        library: crate::accounts::relay::rotate::BookAt,
    ) -> Accounts {
        let quota = Arc::new(Ledger::at(Some(self.root.join(ledger::FILE_NAME))));
        let hop = Hop::new(
            Arc::new(RotationStore::at(Some(self.rotation_path()))),
            Arc::clone(&quota),
            Some(self.root.clone()),
            library,
            crate::accounts::relay::rotate::HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            Some(dead_token_endpoint()),
        );
        Accounts::new(
            RoutingTable::build(std::iter::empty()),
            upstreams_at(up),
            self.own(),
        )
        .recording_to(quota)
        .rotating_with(hop)
    }

    /// 同 [`Home::relay`]，tap 那一口换成 `tap`。
    fn relay_tapped(&self, up: SocketAddr, tap: Arc<dyn TapPort>) -> SocketAddr {
        spawn_relay_tapped(self.accounts_on(up, self.library()), tap)
    }

    /// 同 [`Home::relay`]，只是中转的钟换成 `clock`（判「隔没隔一天」那一格用）。
    fn relay_clocked(
        &self,
        up: SocketAddr,
        clock: Arc<std::sync::atomic::AtomicU64>,
    ) -> SocketAddr {
        let quota = Arc::new(Ledger::at(Some(self.root.join(ledger::FILE_NAME))));
        let hop = Hop::new(
            Arc::new(RotationStore::at(Some(self.rotation_path()))),
            Arc::clone(&quota),
            Some(self.root.clone()),
            self.library(),
            crate::accounts::relay::rotate::HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            Some(dead_token_endpoint()),
        );
        let accounts = Accounts::new(
            RoutingTable::build(std::iter::empty()),
            upstreams_at(up),
            self.own(),
        )
        .recording_to(quota)
        .rotating_with(hop)
        .clocked(Arc::new(move || {
            clock.load(std::sync::atomic::Ordering::SeqCst)
        }));
        spawn_relay_over(accounts)
    }

    fn lineage_path(&self) -> std::path::PathBuf {
        self.root.join(crate::lineage::FILE_NAME)
    }

    /// 写句柄：数据目录那一根就是这个家（额度账 · 轮换 · 血缘都落这里）。
    fn own(&self) -> crate::platform::fs::Own {
        crate::platform::fs::Own::issue_data_at(&self.root)
    }

    /// 同 [`Home::relay`]，另装上会话血缘（落在这个家里）。
    fn relay_tracing(&self, up: SocketAddr) -> SocketAddr {
        let quota = Arc::new(Ledger::at(Some(self.root.join(ledger::FILE_NAME))));
        let hop = Hop::new(
            Arc::new(RotationStore::at(Some(self.rotation_path()))),
            Arc::clone(&quota),
            Some(self.root.clone()),
            self.library(),
            crate::accounts::relay::rotate::HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            Some(dead_token_endpoint()),
        );
        let accounts = Accounts::new(
            RoutingTable::build(std::iter::empty()),
            upstreams_at(up),
            self.own(),
        )
        .recording_to(quota)
        .rotating_with(hop)
        .tracing_lineage(Arc::new(crate::lineage::LineageStore::at(Some(
            self.lineage_path(),
        ))));
        spawn_relay_over(accounts)
    }

    /// 盘上那一份血缘（读不成 ⇒ 空的，同 `LineageStore` 的口径）。
    fn lineage(&self) -> crate::lineage::Book {
        match crate::lineage::read_at(&self.lineage_path()) {
            crate::common::own_state::Read::Present(b) => b,
            _ => crate::lineage::Book::default(),
        }
    }

    fn session(&self, sid: &str) -> crate::accounts::rotation::rules::book::Session {
        RotationStore::at(Some(self.rotation_path())).now().sessions[sid].clone()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn send_as_a(relay: SocketAddr) -> String {
    shoot(
        relay,
        "/t/claude-code/a/v1/messages",
        &format!("authorization: {AGENT_TOKEN}\r\nx-claude-code-session-id: s-1\r\n"),
        &request_body(UUID_A),
    )
}

/// a 被拒、b 接得住。
fn a_refused_b_serves(auth: Option<&str>) -> String {
    if auth == Some(&format!("Bearer {B_TOKEN}")) {
        sse_200("x-from: b\r\n")
    } else {
        refused_with_quota()
    }
}

/// ★ A 号 429 ＋ 额度头已拒、B 号 200 ⇒ 下游拿到 B 的 200；上游先后收到 A、B 两发，请求体只差身份格；
/// B 那一发的鉴权与身份格是 B 的；钉在 B、记一条（满了 · 5h · 原号几点重置）；同一会话下一发直接走 B。
#[test]
fn a_refused_account_is_swapped_for_the_next_one_without_the_agent_noticing() {
    let home = Home::new("swap");
    home.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(a_refused_b_serves);
    let relay = home.relay(up);
    let resp = send_as_a(relay);
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert!(resp.contains("x-from: b"));
    {
        let got = got.lock().expect("lock");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].auth.as_deref(), Some(AGENT_TOKEN));
        assert_eq!(got[0].body, request_body(UUID_A).into_bytes());
        assert_eq!(got[1].auth, Some(format!("Bearer {B_TOKEN}")));
        assert_eq!(got[1].body, request_body(UUID_B).into_bytes());
    }
    let s = home.session("s-1");
    assert_eq!((s.start.as_str(), s.current.as_str()), ("a", "b"));
    assert_eq!(s.log.len(), 1);
    let h = &s.log[0];
    assert_eq!(
        (h.at, h.from.as_str(), h.to.as_str(), &h.cause),
        (s.since, "a", "b", &Cause::Unusable)
    );
    let resp = send_as_a(relay);
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    let got = got.lock().expect("lock");
    assert_eq!(got.len(), 3, "下一发直接走 B，不先撞一次 A");
    assert_eq!(got[2].auth, Some(format!("Bearer {B_TOKEN}")));
}

/// ★ 第一条会红（中转那一侧）：那条会话的上游描述里有用户自己的上游地址（本机假网关）⇒ 那一发到那个网关（带它的路径前缀）、
/// 鉴权头是下游原来那个；网关回 429 ＋ 官方额度头 ⇒ 原样往下游送：不换号（轮换里有 b 也不发）、不记额度账（说不出是哪个号的）、
/// 默认上游一发都没收到。反证：描述里没有那个地址的来处 ⇒ 照旧到默认上游、换到 b。
#[test]
fn a_session_on_its_own_upstream_goes_there_with_its_own_auth_and_never_rotates() {
    use crate::accounts::relay::session_upstream::{leave, UpstreamDesc};
    let home = Home::new("own-upstream");
    home.set_default(&["b"], None);
    let (gw, at_gw) = spawn_judging_upstream(|_| refused_with_quota());
    let (up, at_default) = spawn_judging_upstream(a_refused_b_serves);
    let desc = UpstreamDesc {
        egress: Vec::new(),
        base: Some(format!("http://127.0.0.1:{}/gw", gw.port())),
        account: None,
        rotate: true,
        pin: false,
        pid: std::process::id(),
        at: 1,
    };
    leave(&home.own(), "0123abcd", &desc, &|_| true).expect("留得下");
    let relay = home.relay(up);
    let resp = shoot(
        relay,
        "/t/claude-code/a/~0123abcd/v1/messages",
        &format!("authorization: {AGENT_TOKEN}\r\nx-claude-code-session-id: s-own\r\n"),
        &request_body(UUID_A),
    );
    assert!(resp.starts_with("HTTP/1.1 429"), "{resp}");
    {
        let got = at_gw.lock().expect("lock");
        assert_eq!(got.len(), 1, "网关那一发没到，或被拒以后又发了一次");
        assert_eq!(got[0].target, "/gw/v1/messages");
        assert_eq!(
            got[0].auth.as_deref(),
            Some(AGENT_TOKEN),
            "鉴权头没原样转发"
        );
    }
    assert!(
        at_default.lock().expect("lock").is_empty(),
        "上游是用户的，默认上游却收到了"
    );
    assert!(
        ledger::answer_of(Some(&home.root.join(ledger::FILE_NAME)), 0)
            .accounts
            .is_empty(),
        "用户网关的回包记进了额度账"
    );
    let resp = shoot(
        relay,
        "/t/claude-code/a/~4567cdef/v1/messages",
        &format!("authorization: {AGENT_TOKEN}\r\nx-claude-code-session-id: s-other\r\n"),
        &request_body(UUID_A),
    );
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert_eq!(at_default.lock().expect("lock").len(), 2);
    assert_eq!(at_gw.lock().expect("lock").len(), 1);
    // 描述里那个地址认不出 ⇒ 拒（我们拒的 4xx），不回落到默认上游。
    let bad = UpstreamDesc {
        base: Some("not a url".into()),
        ..desc
    };
    leave(&home.own(), "89abcdef", &bad, &|_| true).expect("留得下");
    let resp = shoot(
        relay,
        "/t/claude-code/a/~89abcdef/v1/messages",
        &format!("authorization: {AGENT_TOKEN}\r\nx-claude-code-session-id: s-bad\r\n"),
        &request_body(UUID_A),
    );
    assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");
    assert_eq!(
        at_default.lock().expect("lock").len(),
        2,
        "认不出的地址回落到了默认上游"
    );
}

/// ★ 回 429 ⇒ 节点通道上来一件 `Refused`，带这个会话（判的缓存与推送据此当场重跑 / 重推）。
#[test]
fn a_refused_answer_sends_a_refused_node_for_that_session() {
    use crate::accounts::rotation::nodes::{bus, Source};
    let home = Home::new("node429");
    home.set_default(&["b"], None);
    let (up, _got) = spawn_judging_upstream(a_refused_b_serves);
    let relay = home.relay(up);
    let mut rx = bus().subscribe();
    let resp = send_on(relay, "/t/claude-code/a/v1/messages", "s-node-429", "");
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    let mut seen = false;
    while let Ok(n) = rx.try_recv() {
        seen |= n.source == Source::Refused && n.sid.as_deref() == Some("s-node-429");
    }
    assert!(seen, "429 那一发该发一件带会话的 Refused");
}

/// ★ 后端重启 / 会话 resume 之后，同一会话第一发就走钉着的号（钉号在盘上）。
#[test]
fn a_restarted_backend_sends_the_first_request_of_a_pinned_session_to_the_pinned_account() {
    let home = Home::new("resume");
    home.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(a_refused_b_serves);
    assert!(send_as_a(home.relay(up)).starts_with("HTTP/1.1 200"));
    let fresh = home.relay(up);
    assert!(send_as_a(fresh).starts_with("HTTP/1.1 200"));
    let got = got.lock().expect("lock");
    assert_eq!(got.len(), 3);
    assert_eq!(got[2].auth, Some(format!("Bearer {B_TOKEN}")));
}

/// 缺省池（只有起会话的号）⇒ 被拒原样交回、不换；池里都被拒 ⇒ 原样交回上游的拒绝，一发至多试池子大小次。
#[test]
fn nothing_to_swap_to_hands_down_the_refusal_as_is() {
    fn all_refused(_auth: Option<&str>) -> String {
        refused_with_quota()
    }
    let home = Home::new("none");
    let (up, got) = spawn_judging_upstream(all_refused);
    let relay = home.relay(up);
    let resp = send_as_a(relay);
    assert_eq!(resp, refused_with_quota());
    assert_eq!(got.lock().expect("lock").len(), 1);
    assert_eq!(home.session("s-1").current, "a");

    // 下一发：a 在额度账上被拒到重置时刻 ⇒ 直接走 b（不先撞 a），b 也拒 ⇒ 原样交回，不回到 a。
    home.set_default(&["b"], None);
    assert_eq!(send_as_a(relay), refused_with_quota());
    assert_eq!(got.lock().expect("lock").len(), 2);

    // 一发之内：a 拒 ⇒ 换 b，b 也拒 ⇒ 原样交回；a、b 各一发，不打转。
    let fresh = Home::new("none-2");
    fresh.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(all_refused);
    assert_eq!(send_as_a(fresh.relay(up)), refused_with_quota());
    let auths: Vec<Option<String>> = got
        .lock()
        .expect("lock")
        .iter()
        .map(|g| g.auth.clone())
        .collect();
    assert_eq!(
        auths,
        [
            Some(AGENT_TOKEN.to_string()),
            Some(format!("Bearer {B_TOKEN}"))
        ]
    );
}

/// 上游短时限流的那一形：429、限流器那一族头一个都没有、体是 `rate_limit_error`。
fn throttled_429() -> String {
    let body = r#"{"type":"error","error":{"type":"rate_limit_error","message":"Number of concurrent connections has exceeded your rate limit."}}"#;
    format!(
        "HTTP/1.1 429 Too Many Requests\r\nretry-after: 7\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// a 吃短时限流、b 接得住。
fn a_throttled_b_serves(auth: Option<&str>) -> String {
    if auth == Some(&format!("Bearer {B_TOKEN}")) {
        sse_200("x-from: b\r\n")
    } else {
        throttled_429()
    }
}

/// ★ 限流器没说话的 429 不是用满：上游那一发逐字节原样交下去（claude 自己退避），不换号、不记被拒；
/// 同一会话下一发照旧走 a（a 没被记成用不了）。
#[test]
fn a_throttled_answer_is_handed_down_as_is_and_the_account_stays_usable() {
    let home = Home::new("throttled");
    home.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(a_throttled_b_serves);
    let relay = home.relay(up);
    assert_eq!(send_as_a(relay), throttled_429());
    assert_eq!(
        got.lock().expect("lock").len(),
        1,
        "短时限流那一发被换号重发了"
    );
    assert_eq!(home.session("s-1").current, "a");
    let quota = Ledger::at(Some(home.root.join(ledger::FILE_NAME)));
    assert!(
        !quota
            .entry("claude-code", "a")
            .is_some_and(|e| e.reading.refused),
        "短时限流把 a 记成了被拒"
    );
    assert_eq!(send_as_a(relay), throttled_429());
    let got = got.lock().expect("lock");
    assert_eq!(got.len(), 2);
    assert_eq!(
        got[1].auth.as_deref(),
        Some(AGENT_TOKEN),
        "下一发没照旧走 a"
    );
}

/// ★ 硬上限、别的号都过了上限：a 吃短时限流 ⇒ 不停发、不回我们那份「用满」（claude 会显示「hit your 5-hour limit」），
/// 上游那一发原样交下去。
#[test]
fn a_throttled_answer_under_a_hard_limit_is_not_turned_into_a_limit_reply() {
    let home = Home::new("throttled-hold");
    home.set_default_at(&["b"], Some(90), "stop");
    let now = crate::common::time::now_secs();
    let side = Ledger::at(Some(home.root.join(ledger::FILE_NAME)));
    let b_at_95: Vec<(String, String)> = [
        ("anthropic-ratelimit-unified-status", "allowed_warning"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "five_hour",
        ),
        ("anthropic-ratelimit-unified-5h-utilization", "0.95"),
        ("anthropic-ratelimit-unified-5h-reset", "4000000000"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
    .collect();
    let r = crate::agents::claudecode::quota::read(200, &b_at_95, now).expect("读数");
    ledger::record_seen(&side, &home.own(), None, "claude-code", "b", r, now);
    let (up, got) = spawn_judging_upstream(a_throttled_b_serves);
    let resp = send_as_a(home.relay(up));
    assert_eq!(resp, throttled_429(), "短时限流被换成了别的回包");
    assert_eq!(got.lock().expect("lock").len(), 1);
}

/// ★ 真换号与「下一个」同一处判：b 刚被限流器明说拒了、却没说几点再试（额度账上被拒着，短期限内）⇒
/// a 被拒时不换到 b，原样交回 a 的拒绝（上游只收到一发）。
#[test]
fn a_refused_account_is_not_swapped_onto_one_refused_without_a_reset() {
    let home = Home::new("brief");
    home.set_default(&["b"], None);
    let now = crate::common::time::now_secs();
    let side = Ledger::at(Some(home.root.join(ledger::FILE_NAME)));
    let rejected = [(
        "anthropic-ratelimit-unified-status".to_string(),
        "rejected".to_string(),
    )];
    let r = crate::agents::claudecode::quota::read(429, &rejected, now).expect("被拒");
    ledger::record_seen(&side, &home.own(), None, "claude-code", "b", r, now);
    let (up, got) = spawn_judging_upstream(a_refused_b_serves);
    let resp = send_as_a(home.relay(up));
    assert_eq!(resp, refused_with_quota());
    assert_eq!(got.lock().expect("lock").len(), 1, "不先撞一次被拒着的 b");
    assert_eq!(home.session("s-1").current, "a");
}

/// ★ 阈值模式：200 回包里过了阈值 ⇒ 这一发照常交下去，下一发换到 b。
#[test]
fn threshold_mode_moves_the_next_request() {
    fn a_at_95(auth: Option<&str>) -> String {
        if auth == Some(AGENT_TOKEN) {
            sse_200(
                "anthropic-ratelimit-unified-status: allowed_warning\r\n\
                 anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
                 anthropic-ratelimit-unified-5h-utilization: 0.95\r\n\
                 anthropic-ratelimit-unified-5h-reset: 4000000000\r\n",
            )
        } else {
            sse_200("x-from: b\r\n")
        }
    }
    let home = Home::new("threshold");
    home.set_default(&["b"], Some(90));
    let (up, got) = spawn_judging_upstream(a_at_95);
    let relay = home.relay(up);
    assert!(!send_as_a(relay).contains("x-from: b"));
    assert!(send_as_a(relay).contains("x-from: b"));
    assert_eq!(got.lock().expect("lock").len(), 2);
    let s = home.session("s-1");
    // a 到了策略的上限（事实上还发得出去）：是策略交的先后换了第一个。
    assert_eq!(s.log[0].cause, Cause::Order, "{:?}", s.log);
}

/// b 那个窗口几点重置（比 a 的早 ⇒ 池里最早回到阈值以下的是 b）。
const B_BACK: u64 = 3_999_999_000;

/// a 用到 95%；b 用到 92%（或被拒，`b_refused`）；两个都过了 90%。
fn both_past_ninety(auth: Option<&str>, b_refused: bool) -> String {
    if auth == Some(AGENT_TOKEN) {
        return sse_200(
            "anthropic-ratelimit-unified-status: allowed_warning\r\n\
             anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
             anthropic-ratelimit-unified-5h-utilization: 0.95\r\n\
             anthropic-ratelimit-unified-5h-reset: 4000000000\r\n",
        );
    }
    if b_refused {
        return format!(
            "HTTP/1.1 429 Too Many Requests\r\n\
             anthropic-ratelimit-unified-status: rejected\r\n\
             anthropic-ratelimit-unified-reset: {B_BACK}\r\n\
             anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
             anthropic-ratelimit-unified-5h-utilization: 1.0\r\n\
             anthropic-ratelimit-unified-5h-reset: {B_BACK}\r\n\
             Content-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        );
    }
    sse_200(&format!(
        "x-from: b\r\n\
         anthropic-ratelimit-unified-status: allowed_warning\r\n\
         anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
         anthropic-ratelimit-unified-5h-utilization: 0.92\r\n\
         anthropic-ratelimit-unified-5h-reset: {B_BACK}\r\n"
    ))
}

/// 下游拿到的是不是我们回的那份「用满」回包（重置时刻 `at`）。
fn is_held_reply(resp: &str, at: u64) -> bool {
    resp.starts_with("HTTP/1.1 429 Too Many Requests\r\n")
        && resp.contains("anthropic-ratelimit-unified-status: rejected\r\n")
        && resp.contains(&format!("anthropic-ratelimit-unified-reset: {at}\r\n"))
        && resp.contains("anthropic-ratelimit-unified-representative-claim: five_hour\r\n")
        && resp.contains("\r\nretry-after: ")
        && resp.contains("X-Cc-Monitor-Reason: at-limit\r\n")
        && resp.contains("\"rate_limit_error\"")
}

/// ★ 硬上限：池里两个号都过了 90% ⇒ 第三发不发上游，回 claude 自己认得的「用满」回包，重置时刻 ＝ 池里最早回到 90% 以下的那一刻（b 的）；
/// 会话记一条「卡住」；我们回的那份不进额度账（b 在账上仍是没被拒的 92%）。软阈值同一情形 ⇒ 第三发照发。
#[test]
fn a_hard_limit_answers_the_agent_with_its_own_limit_reply_instead_of_sending() {
    fn answer(auth: Option<&str>) -> String {
        both_past_ninety(auth, false)
    }
    let home = Home::new("hold");
    home.set_default_at(&["b"], Some(90), "stop");
    let (up, got) = spawn_judging_upstream(answer);
    let relay = home.relay(up);
    assert!(!send_as_a(relay).contains("x-from: b"));
    assert!(send_as_a(relay).contains("x-from: b"), "第二发换到 b");
    let resp = send_as_a(relay);
    assert!(is_held_reply(&resp, B_BACK), "{resp}");
    assert_eq!(got.lock().expect("lock").len(), 2, "第三发不该到上游");
    let s = home.session("s-1");
    let last = s.log.last().expect("记了一条");
    assert_eq!(
        (last.cause.clone(), last.from == last.to),
        (
            Cause::Hold {
                until: Some(B_BACK)
            },
            true
        )
    );
    let quota = Ledger::at(Some(home.root.join(ledger::FILE_NAME)));
    assert!(
        !quota
            .entry("claude-code", "b")
            .expect("b 有账")
            .reading
            .refused,
        "我们回的那份进了额度账"
    );

    let soft = Home::new("hold-soft");
    soft.set_default(&["b"], Some(90));
    let (up, got) = spawn_judging_upstream(answer);
    let relay = soft.relay(up);
    for _ in 0..3 {
        send_as_a(relay);
    }
    assert_eq!(got.lock().expect("lock").len(), 3, "软阈值：第三发照发");
}

/// ★ 硬上限、换过去的号当场被拒（重发那一路）⇒ 不把上游那份拒绝交下去，回我们那份（重置时刻 ＝ 池里最早回到 90% 以下的那一刻）。
#[test]
fn a_hard_limit_also_holds_when_the_resend_is_refused() {
    fn answer(auth: Option<&str>) -> String {
        both_past_ninety(auth, true)
    }
    let home = Home::new("hold-refused");
    home.set_default_at(&["b"], Some(90), "stop");
    let (up, got) = spawn_judging_upstream(answer);
    let relay = home.relay(up);
    send_as_a(relay);
    let resp = send_as_a(relay);
    assert!(is_held_reply(&resp, B_BACK), "{resp}");
    assert_eq!(got.lock().expect("lock").len(), 2);
}

/// ★ 超额在兜（200、限流器说已拒、超额在用）且轮换里还有未满的订阅号 ⇒ 下一发换。
#[test]
fn overage_in_use_moves_the_next_request_to_a_subscription_with_room() {
    fn a_on_overage(auth: Option<&str>) -> String {
        if auth == Some(AGENT_TOKEN) {
            sse_200(
                "anthropic-ratelimit-unified-status: rejected\r\n\
                 anthropic-ratelimit-unified-reset: 4000000000\r\n\
                 anthropic-ratelimit-unified-representative-claim: five_hour\r\n\
                 anthropic-ratelimit-unified-overage-status: allowed\r\n\
                 anthropic-ratelimit-unified-overage-in-use: true\r\n",
            )
        } else {
            sse_200("x-from: b\r\n")
        }
    }
    let home = Home::new("overage");
    home.set_default(&["b"], None);
    let (up, _got) = spawn_judging_upstream(a_on_overage);
    let relay = home.relay(up);
    assert!(!send_as_a(relay).contains("x-from: b"));
    assert!(send_as_a(relay).contains("x-from: b"));
}

/// ★ 凭据不外漏：换过号之后盘上的轮换配置、额度账、下游拿到的回包里一处令牌 / 刷新令牌都没有。
#[test]
fn no_token_lands_in_the_books_or_the_answer() {
    let home = Home::new("leak");
    home.set_default(&["b"], None);
    let (up, _got) = spawn_judging_upstream(a_refused_b_serves);
    let resp = send_as_a(home.relay(up));
    // 轮换账本是底本 ＋ 追加日志两份（换号那一笔多半在日志里）：两份连起来查。
    let books = [
        [
            std::fs::read_to_string(home.rotation_path()).expect("rotation"),
            std::fs::read_to_string(home.root.join(rotation::JOURNAL_NAME)).unwrap_or_default(),
        ]
        .concat(),
        std::fs::read_to_string(home.root.join(ledger::FILE_NAME)).expect("quota"),
        resp,
    ];
    assert!(books[0].contains("\"current\":\"b\""), "正控：换过号了");
    for text in &books {
        for secret in [B_TOKEN, B_REFRESH, "fake-access-of-a", "fake-token-of-a"] {
            assert!(!text.contains(secret), "{secret} 漏进了 {text}");
        }
    }
}

/// tap 口收到的每一件，`Debug` 成一行留着（判据全文搜令牌）。
struct Keep(Mutex<Vec<String>>);
impl TapPort for Keep {
    fn offer(&self, ev: TapEvent) -> bool {
        self.0.lock().expect("lock").push(format!("{ev:?}"));
        true
    }
}

/// ★ 照令牌认号走真中转：拿 b 的令牌走 a 的路由 ⇒ 额度记给 b；一把谁都认不出的假令牌 ⇒ 记 `_`。
/// 两把令牌都只在进程里比：tap 那几件 · 下游回包 · 404 的拒绝回包 · 盘上的账本里全文搜不到
/// （认号那几行日志在中转的连接线程上说，本线程听不见 ⇒ 日志那一半由上游选择自己的判据在本线程上钉，见 `relay` 的 ⑮）。
#[test]
fn a_token_is_used_to_tell_the_account_and_never_leaves_the_process() {
    const STRANGER: &str = "obviously-fake-token-ZZQX-0000";
    let home = Home::new("tok-e2e");
    let (up, _got) = spawn_judging_upstream(serves_with_quota);
    let tap = Arc::new(Keep(Mutex::new(Vec::new())));
    let relay = home.relay_tapped(up, Arc::clone(&tap) as Arc<dyn TapPort>);
    let answers = [
        shoot(
            relay,
            "/t/claude-code/a/v1/messages",
            &format!("authorization: Bearer {B_TOKEN}\r\nx-claude-code-session-id: s-tb\r\n"),
            &request_body(UUID_A),
        ),
        shoot(
            relay,
            "/t/claude-code/a/v1/messages",
            &format!("authorization: Bearer {STRANGER}\r\nx-claude-code-session-id: s-tx\r\n"),
            &request_body(UUID_A),
        ),
        // 拒绝那一路（`/s/` 表里没这一行 ⇒ 404）：拒绝回包里也不带令牌。
        shoot(
            relay,
            "/s/claude-code/nobody/v1/messages",
            &format!("authorization: Bearer {STRANGER}\r\n"),
            "{}",
        ),
    ];
    assert!(answers[0].starts_with("HTTP/1.1 200 "), "{}", answers[0]);
    assert!(answers[2].starts_with("HTTP/1.1 404 "), "{}", answers[2]);
    let quota = Ledger::at(Some(home.root.join(ledger::FILE_NAME)));
    assert!(
        quota.entry("claude-code", "b").is_some(),
        "b 的令牌那一发没记给 b"
    );
    assert!(
        quota
            .entry("claude-code", relay_route_core::UNDECLARED_ACCOUNT_SEGMENT)
            .is_some(),
        "谁都认不出的令牌那一发没记到 `_`"
    );
    assert!(quota.entry("claude-code", "a").is_none(), "照路由猜成了 a");
    let taps = tap.0.lock().expect("lock").clone();
    assert!(!taps.is_empty(), "非空对照：tap 该收到几件");
    // 轮换账本是底本 ＋ 追加日志两份（换号那一笔多半在日志里）：两份连起来查。
    let books = [
        [
            std::fs::read_to_string(home.rotation_path()).expect("rotation"),
            std::fs::read_to_string(home.root.join(rotation::JOURNAL_NAME)).unwrap_or_default(),
        ]
        .concat(),
        std::fs::read_to_string(home.root.join(ledger::FILE_NAME)).expect("quota"),
    ];
    let all = taps.iter().chain(&answers).chain(books.iter());
    for text in all {
        for secret in [B_TOKEN, STRANGER] {
            assert!(!text.contains(secret), "{secret} 漏进了 {text}");
        }
    }
}

/// ★ 测试档不许出网：对那一家真令牌端点续一次令牌 ⇒ 出网那一道当场 panic（不连、不解析名字），续期拿不到任何回包。
#[test]
fn in_tests_a_request_to_a_real_host_panics_before_any_connection() {
    let registry = crate::agents::REGISTRY;
    let face = crate::agents::accounts_face_among(
        registry,
        crate::agents::kind_of_route_among(registry, "claude-code"),
    )
    .and_then(|f| f.login)
    .expect("登记了");
    let ep =
        crate::accounts::oauth::TokenEndpoint::of(&face, std::time::Duration::from_millis(2_000))
            .expect("真端点");
    assert_eq!(
        ep.base.host, "platform.claude.com",
        "正控：量的就是那一家真端点"
    );
    let hit = std::panic::catch_unwind(|| {
        comms_outward::fetch(
            &crate::relay::open_here,
            &ep.base,
            "POST",
            &ep.rest,
            &[],
            b"{}",
            ep.deadline,
            1024,
        )
    });
    let why = hit.expect_err("应当 panic");
    let said = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert_eq!(said, "测试档不许出网：platform.claude.com");
}

/// ★ 短时限流的 429（限流器一个头都没带）不算被拒，但要进后端日志：号 · 状态码 · retry-after 一行；
/// 只用这几格 ⇒ 令牌与回包体无从进来。非空对照：同一个号答 200 一行都不记。
/// ⚠ 回包体里的错误类型与那一句还没带上：`observe` 在转回包体之前调，那时体还没读；不缓冲地带上要在 `pump` 逐块转时抄下非 2xx 的前一截、转完再交上游选择。
#[test]
fn a_throttled_answer_logs_one_line_of_who_and_when_to_retry() {
    use comms_outward::{Ask, Destinations, Heard, Mode, RouteKey};
    let accounts = Accounts::new(
        RoutingTable::build(std::iter::empty()),
        Upstreams::from_env(&|_| None).expect("内置默认必须解析得了"),
        crate::platform::fs::Own::for_tests(),
    );
    let key = RouteKey {
        seg1: "claude-code".to_string(),
        seg2: "a".to_string(),
    };
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: "s-1",
        origin: None,
        body: b"{}",
        heads: &[],
        credentials: comms_outward::Credentials::default(),
    };
    let said = |status: u16, headers: &[(String, String)]| {
        test_meters::heard(|| {
            accounts.observe(
                Mode::Passthrough,
                &key,
                &ask,
                &Heard {
                    tag: "a",
                    status,
                    headers,
                    body: b"",
                },
            )
        })
    };
    let throttled = said(
        429,
        &[
            ("retry-after".to_string(), "7".to_string()),
            ("content-type".to_string(), "application/json".to_string()),
        ],
    );
    let lines: Vec<&String> = throttled.iter().filter(|l| l.contains("[quota]")).collect();
    assert_eq!(
        lines.len(),
        1,
        "短时限流那一发没进日志，或记了不止一行：{throttled:?}"
    );
    assert!(
        lines[0].ends_with("[quota] 短时限流：号 a · 状态码 429 · retry-after 7"),
        "那一行不对：{}",
        lines[0]
    );
    let fine = said(200, &[]);
    assert!(
        !fine.iter().any(|l| l.contains("[quota]")),
        "答 200 也记了一行：{fine:?}"
    );
}

/// ★ 被拒那一行日志：号名 · 状态码 · 代表窗 · retry-after；说没说卡在哪个窗各一形；只用这几格 ⇒ 令牌与回包体无从进来。
/// 被拒要求限流器说了 `rejected` ⇒ 「有没有限额头」恒为有，不再印那一格。
#[test]
fn a_refusal_logs_one_line_of_who_and_how() {
    use crate::accounts::relay::refusal_line;
    let h = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    };
    let now = 1_800_000_000;
    let bare = crate::agents::claudecode::quota::read(
        429,
        &h(&[("anthropic-ratelimit-unified-status", "rejected")]),
        now,
    )
    .expect("被拒");
    assert_eq!(
        refusal_line("y", 429, &bare, None),
        "[quota] 被拒：号 y · 状态码 429 · 代表窗 — · retry-after —"
    );
    let full = crate::agents::claudecode::quota::read(
        429,
        &h(&[
            ("anthropic-ratelimit-unified-status", "rejected"),
            (
                "anthropic-ratelimit-unified-representative-claim",
                "five_hour",
            ),
            ("anthropic-ratelimit-unified-reset", "1800003600"),
        ]),
        now,
    )
    .expect("被拒");
    assert_eq!(
        refusal_line("z", 429, &full, Some("3600")),
        "[quota] 被拒：号 z · 状态码 429 · 代表窗 five_hour · retry-after 3600"
    );
}

/// ★ 中转整趟：会话头一发记下「看见」的时刻；同一天再来一发不写盘（rotation.json 一个字节不动）；
/// 隔满一天的头一发只把「看见」刷新成那一刻（钉号 · 起点 · 记录都不动）。
#[test]
fn the_relay_refreshes_when_it_last_saw_a_session_once_a_day() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let home = Home::new("seen");
    let (up, got) = spawn_judging_upstream(|_| sse_200(""));
    let t0 = crate::common::time::now_secs();
    let clock = Arc::new(AtomicU64::new(t0));
    let relay = home.relay_clocked(up, Arc::clone(&clock));
    assert!(send_as_a(relay).starts_with("HTTP/1.1 200"));
    let first = home.session("s-1");
    assert_eq!((first.since, first.last_seen()), (t0, t0));
    let bytes = std::fs::read_to_string(home.rotation_path()).expect("read");

    clock.store(t0 + book::SEEN_REFRESH - 60, Ordering::SeqCst);
    assert!(send_as_a(relay).starts_with("HTTP/1.1 200"));
    assert_eq!(
        std::fs::read_to_string(home.rotation_path()).expect("read"),
        bytes,
        "同一天的第二发写了盘"
    );

    let day2 = t0 + book::SEEN_REFRESH + 5;
    clock.store(day2, Ordering::SeqCst);
    assert!(send_as_a(relay).starts_with("HTTP/1.1 200"));
    let later = home.session("s-1");
    assert_eq!(later.last_seen(), day2, "隔一天的头一发没刷新「看见」");
    assert_eq!(
        book::Session {
            seen: first.seen,
            ..later.clone()
        },
        first,
        "刷新「看见」动了别的格"
    );
    let bytes = std::fs::read_to_string(home.rotation_path()).expect("read");
    clock.store(day2 + 3600, Ordering::SeqCst);
    assert!(send_as_a(relay).starts_with("HTTP/1.1 200"));
    assert_eq!(
        std::fs::read_to_string(home.rotation_path()).expect("read"),
        bytes
    );
    assert_eq!(got.lock().expect("lock").len(), 4);
}

fn send_on(relay: SocketAddr, path: &str, sid: &str, extra: &str) -> String {
    shoot(
        relay,
        path,
        &format!("authorization: {AGENT_TOKEN}\r\nx-claude-code-session-id: {sid}\r\n{extra}"),
        &request_body(UUID_A),
    )
}

fn serves(_auth: Option<&str>) -> String {
    sse_200("")
}

/// ★ 会话血缘：同一条带来处的地址，第一个发的会话绑下它、之后别的会话发 ⇒ 父 ＝ 它；地址里带父的 ⇒ 记那个父；
/// 来处段不交上游；带 agent-id 头（subagent）的那一发与不带的落在同一条轮换、不记血缘。
#[test]
fn the_relay_records_who_started_whom_from_the_origin_tail() {
    let home = Home::new("lineage");
    let (up, got) = spawn_judging_upstream(serves);
    let relay = home.relay_tracing(up);
    let path = "/t/claude-code/a/~0a1b2c3d4e5f6071/v1/messages";
    assert!(send_on(relay, path, "s-owner", "").starts_with("HTTP/1.1 200"));
    assert!(send_on(relay, path, "s-kid", "").starts_with("HTTP/1.1 200"));
    let sub = "x-claude-code-agent-id: agent-1\r\n";
    assert!(send_on(relay, path, "s-owner", sub).starts_with("HTTP/1.1 200"));
    let with_parent = "/t/claude-code/a/~ffff000011112222~s-p/v1/messages";
    assert!(send_on(relay, with_parent, "s-new", "").starts_with("HTTP/1.1 200"));
    let b = home.lineage();
    assert_eq!(b.parent_of("s-owner"), None);
    assert_eq!(b.parent_of("s-kid"), Some("s-owner"));
    assert_eq!(b.parent_of("s-new"), Some("s-p"));
    assert_eq!(
        b.parents
            .iter()
            .filter(|(_, p)| p.parent == "s-owner")
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>(),
        vec!["s-kid"],
        "subagent 那一发被记成了孩子"
    );
    let book = RotationStore::at(Some(home.rotation_path())).now();
    let mut sids: Vec<&str> = book.sessions.keys().map(String::as_str).collect();
    sids.sort_unstable();
    assert_eq!(
        sids,
        ["s-kid", "s-new", "s-owner"],
        "subagent 那一发另起了一条轮换"
    );
    let got = got.lock().expect("lock");
    assert!(
        got.iter().all(|g| g.target == "/v1/messages"),
        "来处段交上游了：{:?}",
        got.iter().map(|g| g.target.clone()).collect::<Vec<_>>()
    );
}

/// 在别的会话里起的会话照新会话办：父会话出了池子，它照样进池子、照这台载入的那份判（不跟随父会话）。
#[test]
fn a_session_started_inside_another_opens_the_default_config() {
    let home = Home::new("lineage-default");
    let (up, _got) = spawn_judging_upstream(serves);
    let relay = home.relay_tracing(up);
    let path = "/t/claude-code/a/~0a1b2c3d4e5f6071/v1/messages";
    assert!(send_on(relay, path, "s-owner", "").starts_with("HTTP/1.1 200"));
    let setup = home.setup();
    setup.join(&home.own(), "s-owner", None).expect("write");
    assert!(send_on(relay, path, "s-kid", "").starts_with("HTTP/1.1 200"));
    let b = setup.book.now();
    let kid = b.plan_for(&b.sessions["s-kid"]).map(|c| c.id.clone());
    assert_eq!(kid.unwrap_or_default(), setup.plan_id());
}

/// 额度预热那一发（点名一个号、从别的会话的 shell 里起）：主会话已经换到 b，它里面起的、点名 a 的新会话照 a 发 ——
/// 轮换不跟随主会话（血缘照记，换号那一问不读它）；同一时刻主会话自己的下一发照旧走 b（正控：换号在生效）。
#[test]
fn a_session_started_inside_a_swapped_one_keeps_the_account_it_names() {
    let home = Home::new("lineage-named");
    home.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(a_refused_b_serves);
    let relay = home.relay_tracing(up);
    let path = "/t/claude-code/a/~0a1b2c3d4e5f6071/v1/messages";
    assert!(send_on(relay, path, "s-owner", "").starts_with("HTTP/1.1 200"));
    assert_eq!(
        home.session("s-owner").current,
        "b",
        "台架没过：主会话没换到 b"
    );
    // 预热那一发照「新会话用」那一份：这里清成不轮换，只看它跟不跟主会话。
    home.setup().adopt(&home.own(), None).expect("write");
    assert!(send_on(relay, path, "s-owner", "").starts_with("HTTP/1.1 200"));
    let warm = "/t/claude-code/a/~ffff000011112222~s-owner/v1/messages";
    let resp = send_on(relay, warm, "s-warm", "");
    let got = got.lock().expect("lock");
    assert_eq!(
        got.len(),
        4,
        "{:?}",
        got.iter().map(|g| g.auth.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        got[2].auth,
        Some(format!("Bearer {B_TOKEN}")),
        "正控没过：主会话换到 b 之后的下一发没走 b"
    );
    assert_eq!(
        got[3].auth.as_deref(),
        Some(AGENT_TOKEN),
        "在主会话里起、点名 a 的那一发跟着主会话换到了别的号"
    );
    assert!(
        resp.starts_with("HTTP/1.1 429"),
        "点名的号被拒就照实交回，不替它换：{resp}"
    );
    assert_eq!(home.lineage().parent_of("s-warm"), Some("s-owner"));
    assert_eq!(home.session("s-warm").current, "a");
}

/// 「新会话用」设的是会换号的那一份时，额度预热那一发（`ccm --no-rotation` 起，起之前按定好的会话ID记成「不轮换」，
/// 同 `session-new` 选了「不轮换」那一形）照样落在它点名的号上：那个号被拒就照实交回，不换。
/// 正控：同一份设置下没先记的那一发照「新会话用」换到了 b。
#[test]
fn a_launch_that_says_no_rotation_stays_on_the_account_it_names_whatever_new_sessions_use() {
    let home = Home::new("no-rotation");
    home.set_default(&["b"], None);
    let (up, got) = spawn_judging_upstream(a_refused_b_serves);
    let relay = home.relay_tracing(up);
    crate::accounts::rotation::setup::uses::preset(
        &home.setup(),
        &home.own(),
        "s-warm",
        crate::agents::pick_route(Some(&crate::agents::AgentKind::new("claude"))).unwrap(),
        false,
        crate::common::time::now_secs(),
    )
    .expect("起之前记一条");
    let path = "/t/claude-code/a/~0a1b2c3d4e5f6071/v1/messages";
    let resp = send_on(relay, path, "s-warm", "");
    assert!(
        resp.starts_with("HTTP/1.1 429"),
        "点名的号被拒就照实交回，不替它换：{resp}"
    );
    assert_eq!(home.session("s-warm").current, "a");
    assert!(send_on(relay, path, "s-other", "").starts_with("HTTP/1.1 200"));
    assert_eq!(
        home.session("s-other").current,
        "b",
        "正控没过：没记「不轮换」的那一发没照「新会话用」换号"
    );
    let got = got.lock().expect("lock");
    assert_eq!(
        got.iter()
            .filter(|g| g.auth.as_deref() != Some(AGENT_TOKEN))
            .count(),
        1,
        "只有正控那一发该走到 b：{:?}",
        got.iter().map(|g| g.auth.clone()).collect::<Vec<_>>()
    );
}

// ── 起会话时没说是哪个号（`_`）、没带令牌：请求体里的账号身份恰好对上账号库里一个号 ⇒ 按那个号记 ─────────────

const UUID_ZERO: &str = "00000000-3333-4333-8333-000000000000";
const UUID_NOBODY: &str = "99999999-4444-4444-8444-999999999999";

impl Home {
    /// 账号库：`ids` 里的号（`0` ⇒ 账号 0，身份在这个家下面；其余在 `accts/<id>`）。
    fn library_of(&self, ids: &[&str]) -> crate::accounts::relay::rotate::BookAt {
        let accts = self.root.join("accts");
        let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        Arc::new(move |_| {
            Some(acct_core::AccountBook {
                accounts: ids
                    .iter()
                    .map(|id| {
                        crate::accounts::relay::rotate::test_support::book_row(
                            &id.clone(),
                            (id != "0").then(|| accts.join(id)),
                            false,
                        )
                    })
                    .collect(),
            })
        })
    }

    /// 给一个号写一份假身份（`0` ⇒ 家目录下那一份 `.claude.json`）。
    fn identity(&self, id: &str, uuid: &str) {
        let file = if id == "0" {
            self.root.join(".claude.json")
        } else {
            let dir = self.root.join("accts").join(id);
            std::fs::create_dir_all(&dir).expect("mkdir");
            dir.join(".claude.json")
        };
        std::fs::write(
            file,
            format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
        )
        .expect("identity");
    }

    /// 额度账上记了哪几个号（照盘上那一本）。
    fn ledger_accounts(&self) -> Vec<String> {
        let mut v: Vec<String> = ledger::answer_of(Some(&self.root.join(ledger::FILE_NAME)), 0)
            .accounts
            .iter()
            .map(|o| o.account.clone())
            .collect();
        v.sort();
        v
    }
}

/// 回包带一格用量（额度账记得下）。
fn serves_with_quota(_auth: Option<&str>) -> String {
    sse_200(
        "anthropic-ratelimit-unified-status: allowed\r\n\
         anthropic-ratelimit-unified-5h-utilization: 0.25\r\n\
         anthropic-ratelimit-unified-5h-reset: 4000000000\r\n\
         anthropic-ratelimit-unified-representative-claim: five_hour\r\n",
    )
}

/// 走 `_` 发一发，不带鉴权头：这一段钉的是令牌说不出时照请求体身份认号那一条（带令牌的照令牌认，见 `a_token_is_used_to_tell_…`）。
fn send_undeclared(relay: SocketAddr, sid: &str, body: &str) -> String {
    shoot(
        relay,
        "/t/claude-code/_/v1/messages",
        &format!("x-claude-code-session-id: {sid}\r\n"),
        body,
    )
}

/// ★ `_` 的会话，请求体里的账号身份恰好是账号库里 a 的 ⇒ 用量记在 a 名下（轮换读得到）、会话的起始号是 a；
/// 这一发原样转发（鉴权头 · 请求体一个字节不动）。
#[test]
fn an_undeclared_session_whose_identity_matches_one_account_is_kept_under_that_account() {
    let home = Home::new("undeclared-a");
    let (up, got) = spawn_judging_upstream(serves_with_quota);
    let relay = home.relay(up);
    let resp = send_undeclared(relay, "s-1", &request_body(UUID_A));
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert_eq!(home.ledger_accounts(), ["a"]);
    let s = home.session("s-1");
    assert_eq!((s.start.as_str(), s.current.as_str()), ("a", "a"));
    let got = got.lock().expect("lock");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].auth, None, "没带鉴权头就不该多出一个");
    assert_eq!(got[0].body, request_body(UUID_A).into_bytes());
}

/// 对上的是账号 0（身份在家目录下那一份）⇒ 记成 `0`。
#[test]
fn an_undeclared_session_on_account_zero_is_kept_under_zero() {
    let home = Home::new("undeclared-0");
    home.identity("0", UUID_ZERO);
    let (up, _got) = spawn_judging_upstream(serves_with_quota);
    let relay = home.relay_on(up, home.library_of(&["0", "a", "b"]));
    assert!(send_undeclared(relay, "s-1", &request_body(UUID_ZERO)).starts_with("HTTP/1.1 200"));
    assert_eq!(home.ledger_accounts(), ["0"]);
    assert_eq!(home.session("s-1").start, "0");
}

/// 一个都没对上 · 对上不止一个 · 请求体里没有这一格 ⇒ 照旧记成 `_`（不猜）。
#[test]
fn an_undeclared_session_stays_undeclared_unless_exactly_one_account_matches() {
    let body_without = serde_json::to_string(&serde_json::json!({
        "model": "m", "messages": [{"role": "user", "content": "你好"}], "stream": true,
    }))
    .expect("json");
    for (tag, dup, body) in [
        ("nobody", false, request_body(UUID_NOBODY)),
        ("twice", true, request_body(UUID_A)),
        ("absent", false, body_without),
    ] {
        let home = Home::new(&format!("undeclared-{tag}"));
        let ids: &[&str] = if dup { &["a", "b", "c"] } else { &["a", "b"] };
        if dup {
            home.identity("c", UUID_A);
        }
        let (up, _got) = spawn_judging_upstream(serves_with_quota);
        let relay = home.relay_on(up, home.library_of(ids));
        assert!(
            send_undeclared(relay, "s-1", &body).starts_with("HTTP/1.1 200"),
            "{tag}"
        );
        assert_eq!(home.ledger_accounts(), ["_"], "{tag}");
        assert_eq!(home.session("s-1").start, "_", "{tag}");
    }
}

/// 会话中途 `/login` 换成 b（请求体里的身份变了）⇒ 照「换了起它的号」走：起始号与在用号都改成 b、拖出来的顺序清掉。
#[test]
fn an_undeclared_session_that_logs_in_elsewhere_follows_its_new_account() {
    let home = Home::new("undeclared-login");
    let (up, _got) = spawn_judging_upstream(serves_with_quota);
    let relay = home.relay(up);
    assert!(send_undeclared(relay, "s-1", &request_body(UUID_A)).starts_with("HTTP/1.1 200"));
    assert_eq!(home.session("s-1").start, "a");
    rotation::face_change(
        &RotationStore::at(Some(home.rotation_path())),
        &home.own(),
        |b| {
            b.sessions.get_mut("s-1").expect("s-1").temp = vec!["b".into()];
        },
    )
    .expect("write");
    assert!(!home.session("s-1").temp.is_empty());
    assert!(send_undeclared(relay, "s-1", &request_body(UUID_B)).starts_with("HTTP/1.1 200"));
    let s = home.session("s-1");
    assert_eq!((s.start.as_str(), s.current.as_str()), ("b", "b"));
    assert!(s.temp.is_empty(), "拖出来的顺序没清：{:?}", s.temp);
    assert_eq!(home.ledger_accounts(), ["a", "b"]);
}
