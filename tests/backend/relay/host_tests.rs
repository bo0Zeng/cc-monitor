//! 常驻后端**进程内**的中转：`relay::host` 与它在入口（`stream/entry.rs`）里的那一处接线。
//!
//! 判据（记录住 –H4）：
//! - H1 交了端口 ⇒ 真在听、真转发一段 SSE（假上游是本文件自己的 socket —— 异源）；
//! - H2 没交端口 ⇒ `NotAsked`、零监听；交了但起不来（端口被占 / 端口认不出 / 上游配置认不出）⇒ `Failed`，不退出；
//! - H3 生产接线（`faces::accounts::rotation::rotation_face::host_relay` → `accounts::relay::host_relay`，`stream/entry.rs` 调的就是前者）在**真子进程**里：
//!   转发一整段 SSE 之后，子进程 stdout 上**一行 tee 都没有**（stdio 载体上 stdout 就是 wire）；
//! - `stream/entry.rs` 那一处：流模式里恰好一处、排在一次性分派之后、起载体之前。
//!
//! ⚠ 走得到 `serve()` 的判据一律带读期限（风险 `5x`：把挂住换成红，同 `server_tests::send_request`）。

use crate::platform::child_env::RELAY_PORT;
use crate::relay::{host, our_relay_listening, Hosted};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;

/// 上游那一段 SSE（**原样字节**；下游必须逐字节收到它）。
const SSE_BODY: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"n\":1}\n\ndata: {\"type\":\"ping\"}\n\n";

/// 一个一次性的假上游：每条连接收一条请求，回 [`SSE_BODY`]（同 [`fake_upstream_with`]）。回地址。
fn fake_upstream() -> SocketAddr {
    fake_upstream_with(SSE_BODY.to_string())
}

/// tee 交出的原样事件（判据量中转那一侧交了什么）：一个只收不折的 tap 口，每条接收端各收一份、满了丢。
#[derive(Default)]
pub(super) struct Taps(std::sync::Mutex<Vec<tokio::sync::mpsc::Sender<crate::relay::TapEvent>>>);

impl Taps {
    pub(super) fn attach(&self) -> tokio::sync::mpsc::Receiver<crate::relay::TapEvent> {
        self.attach_bounded(4096)
    }
    pub(super) fn attach_bounded(
        &self,
        cap: usize,
    ) -> tokio::sync::mpsc::Receiver<crate::relay::TapEvent> {
        let (tx, rx) = tokio::sync::mpsc::channel::<crate::relay::TapEvent>(cap);
        self.0.lock().unwrap().push(tx);
        rx
    }
}

impl comms_outward::TapPort for Taps {
    fn offer(&self, ev: crate::relay::TapEvent) -> bool {
        let g = self.0.lock().unwrap();
        // 每一路都要交一份（不在第一路收下时停）⇒ 数收下的，不用会短路的 `any`。
        g.iter()
            .filter(|tx| tx.try_send(ev.clone()).is_ok())
            .count()
            > 0
    }
}

/// 这几条只量「起没起来 / 转没转发」，不看 tee 抄了什么 ⇒ 给一个自己的 hub（不碰进程级那一个）。
fn no_tap() -> std::sync::Arc<dyn comms_outward::TapPort> {
    std::sync::Arc::new(Taps::default())
}

/// 没有哪条会话带着出网描述（中转开上游照这台的）。
fn no_egress() -> crate::relay::EgressOf {
    std::sync::Arc::new(|_| None)
}

/// 在途连接的上限照线程额度取（每条在途连接一条线程）：读不到额度 ⇒ 顶 `INFLIGHT_CONNECTIONS`；读得到 ⇒
/// 中转那一份加上后端运行时那一份（`backend_caps`）不超过额度，额度越大给得越多、顶到上界为止，额度再小也留 `INFLIGHT_FLOOR` 条。
#[test]
fn the_inflight_cap_follows_the_thread_quota() {
    use crate::host::managed::run::backend_caps;
    use crate::relay::test_support::{inflight_cap, INFLIGHT_CONNECTIONS, INFLIGHT_FLOOR};
    assert_eq!(inflight_cap(None), INFLIGHT_CONNECTIONS);
    assert_eq!(inflight_cap(Some(u64::MAX)), INFLIGHT_CONNECTIONS);
    assert_eq!(inflight_cap(Some(1)), INFLIGHT_FLOOR);
    for q in [250_u64, 1_000, 4_000] {
        let caps = backend_caps(64, Some(q));
        let relay = inflight_cap(Some(q));
        assert!(
            relay + caps.workers + caps.blocking < q as usize,
            "额度 {q}：中转 {relay} ＋ 工作线程 {} ＋ 阻塞池 {} 超了额度",
            caps.workers,
            caps.blocking
        );
    }
    assert!(inflight_cap(Some(250)) < inflight_cap(Some(4_000)));
}

/// 一份只有一条 keyless 账号的凭据文件（走默认上游 —— 与 `server_tests::spawn_relay_child` 同一形）。
fn creds_fixture(tag: &str) -> std::path::PathBuf {
    let p = test_home::scratch(tag).join("apikey-credentials.json");
    std::fs::write(&p, b"{\n  \"accounts\": {\n    \"acctA\": {}\n  }\n}\n").expect("写凭据夹具");
    p
}

/// 喂给 `host` 的取值器：端口 ＋ 默认上游 ＋ 凭据路径 ＋夹具家目录（钥匙文件在它底下，
/// 预先放好 `crate::relay::test_support::TEST_KEY` —— 不给的话中转会去用户真实的家目录里铸钥匙）。
fn env_of(
    port: Option<&str>,
    upstream: Option<String>,
    creds: &std::path::Path,
) -> impl Fn(&str) -> Option<String> {
    let port = port.map(str::to_string);
    let home = crate::relay::test_support::seed_test_home(creds.parent().expect("夹具目录"))
        .display()
        .to_string();
    // 凭据住家里：家指到夹具那一份所在的目录（文件名就是 `apikey-credentials.json`）。
    let creds = creds.parent().expect("夹具目录").display().to_string();
    move |k: &str| match k {
        RELAY_PORT => port.clone(),
        "CCM_AGENT_UPSTREAM_CLAUDE_CODE" => upstream.clone(),
        "CCM_DATA_DIR" => Some(creds.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    }
}

/// 交给 `host` 的上游选择：空账号库 ＋ 写句柄（数据目录那一根同 [`env_of`] 交的 `CCM_DATA_DIR`，即凭据夹具所在的目录）。
fn rotating(creds: &std::path::Path) -> crate::accounts::relay::Rotating {
    crate::accounts::relay::Rotating(
        std::sync::Arc::new(|_| Default::default()),
        own_of(creds),
        crate::accounts::relay::rotate::HistoryPorts {
            live: std::sync::Arc::new(std::collections::BTreeSet::new),
            once: std::sync::Arc::new(|_: &str| false),
            ring: std::sync::Arc::new(|| {}),
        },
    )
}

/// 写句柄：两个根同 [`env_of`] 交的 `HOME` 与 `CCM_DATA_DIR`（都是凭据夹具所在的目录；钥匙已在那里放好）。
fn own_of(creds: &std::path::Path) -> crate::platform::fs::Own {
    let dir = creds.parent().expect("夹具目录");
    crate::platform::fs::Own::issue_roots(dir, dir)
}

/// 经中转发一条请求，读完整个应答（带读期限）。带 claude 那个会话标识头（值 `k-rl1`）。
fn through(addr: SocketAddr) -> String {
    through_with(addr, "x-claude-code-session-id: k-rl1\r\n")
}

/// 同上，多出来的请求头由调用方给（整行、带 `\r\n`）。
fn through_with(addr: SocketAddr, extra: &str) -> String {
    let mut c = TcpStream::connect(addr).expect("connect 中转");
    c.set_read_timeout(Some(guard_core::wall::CEILING))
        .expect("读期限（风险 5x）");
    let body = "{}";
    let req = format!(
        // 过门：钥匙段挂在最前、`Host` 用回环字面量。
        "POST /{}/s/claude-code/acctA/v1/messages HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        crate::relay::test_support::TEST_KEY,
        body.len()
    );
    c.write_all(req.as_bytes()).expect("写请求");
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    out
}

/// H2：没交端口 ⇒ 这个进程不开中转（远端经 SSH exec 起的流模式后端就是这一格）；空串 == 没交。
#[test]
fn a_process_that_was_not_handed_a_port_hosts_no_relay() {
    let creds = creds_fixture("none");
    for port in [None, Some(""), Some("   ")] {
        let got = host(
            &env_of(port, None, &creds),
            &rotating(&creds),
            no_tap(),
            &own_of(&creds),
            no_egress(),
            None,
        );
        assert!(
            matches!(got, Hosted::NotAsked),
            "端口 {port:?} ⇒ 应是 NotAsked，得 {got:?}"
        );
    }
}

/// H1：交了端口 ⇒ 本进程里真有中转在听，且真转发 —— 下游收到的应答体逐字节 == 假上游发的那段 SSE。
#[test]
fn a_handed_port_really_listens_and_forwards_the_upstream_sse_byte_for_byte() {
    let up = fake_upstream();
    let creds = creds_fixture("fwd");
    let got = host(
        &env_of(
            Some("0"),
            Some(format!("http://127.0.0.1:{}", up.port())),
            &creds,
        ),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        None,
    );
    let Hosted::Listening(addr) = got else {
        panic!("交了端口 0 ⇒ 应在听，得 {got:?}");
    };
    assert!(addr.ip().is_loopback(), "进程内中转必须只听回环：{addr}");
    let resp = through(addr);
    let (head, body) = resp
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("中转的应答不成形：{resp:?}"));
    assert!(head.starts_with("HTTP/1.1 200"), "应答头：{head:?}");
    assert_eq!(body, SSE_BODY, "下游收到的 SSE 与上游发的逐字节不等");
}

/// 宿主交的线程额度真到了接受循环：额度 16 ⇒ 在途上界 4（[`inflight_cap`]）；四条连上不发、占着在途，第五条回 503。
/// 宿主不照额度取（交常量上界）⇒ 第五条照常转发，本条红。
#[test]
fn the_thread_quota_handed_to_the_host_caps_connections_in_flight() {
    let up = fake_upstream();
    let creds = creds_fixture("quota");
    let quota = 16;
    let cap = crate::relay::test_support::inflight_cap(Some(quota));
    assert_eq!(cap, 4, "额度 16 折成 4 条");
    let got = host(
        &env_of(
            Some("0"),
            Some(format!("http://127.0.0.1:{}", up.port())),
            &creds,
        ),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        Some(quota),
    );
    let Hosted::Listening(addr) = got else {
        panic!("交了端口 0 ⇒ 应在听，得 {got:?}");
    };
    // 先连上、什么都不发：接受循环按来的先后接，这几条先占满在途。
    let held: Vec<TcpStream> = (0..cap)
        .map(|_| TcpStream::connect(addr).expect("connect 中转"))
        .collect();
    let resp = through(addr);
    assert!(
        resp.starts_with("HTTP/1.1 503"),
        "在途满了第 {} 条该回 503，得 {resp:?}",
        cap + 1
    );
    drop(held);
}

/// 「我们的中转在不在听」读的是**宿主自己那份监听状态**（中转住这个进程里）：
/// 起成了 ⇒ 那个口答 `true`；口被别人占着（起不来）⇒ 那个口答 `false` —— 就算口上**确实有人在听**
/// （正是从外面探会认错的那一形：连得上 ≠ 是我们的）。
#[test]
fn our_relay_listening_answers_from_the_hosts_own_state_not_from_who_answers_the_port() {
    let up = fake_upstream();
    let creds = creds_fixture("state");
    let got = host(
        &env_of(
            Some("0"),
            Some(format!("http://127.0.0.1:{}", up.port())),
            &creds,
        ),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        None,
    );
    let Hosted::Listening(addr) = got else {
        panic!("交了端口 0 ⇒ 应在听，得 {got:?}");
    };
    assert!(
        our_relay_listening(addr.port()),
        "起成了的那个口答了「不在」"
    );
    let squatter = TcpListener::bind("127.0.0.1:0").expect("占口");
    let port = squatter.local_addr().expect("地址").port();
    let failed = host(
        &env_of(Some(&port.to_string()), None, &creds),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        None,
    );
    assert!(
        matches!(failed, Hosted::Failed(_)),
        "口被占 ⇒ 应是 Failed，得 {failed:?}"
    );
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_ok(),
        "正控：那个口上确实有人在听（下一条要的就是这一形）"
    );
    assert!(
        !our_relay_listening(port),
        "别人占着的口被答成了「我们的中转在听」"
    );
}

/// H2：交了端口、那个口被占着 ⇒ `Failed`（点名那个口），**不退出进程**（本条能跑到断言就是证据）。
#[test]
fn a_handed_port_that_is_taken_fails_loudly_without_taking_the_process_down() {
    let squatter = TcpListener::bind("127.0.0.1:0").expect("占口");
    let port = squatter.local_addr().expect("地址").port();
    let creds = creds_fixture("taken");
    let got = host(
        &env_of(Some(&port.to_string()), None, &creds),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        None,
    );
    match got {
        Hosted::Failed(why) => {
            assert!(why.contains(&port.to_string()), "理由里要点名那个口：{why}")
        }
        other => panic!("口被占 ⇒ 应是 Failed，得 {other:?}"),
    }
}

/// H2：端口串认不出 ⇒ `Failed`，**不悄悄退回缺省端口**（注入侧拼的是交出来的那个数）。
#[test]
fn an_unreadable_port_is_refused_rather_than_defaulted() {
    let creds = creds_fixture("junk");
    for junk in ["abc", "70000", "-1"] {
        let got = host(
            &env_of(Some(junk), None, &creds),
            &rotating(&creds),
            no_tap(),
            &own_of(&creds),
            no_egress(),
            None,
        );
        match got {
            Hosted::Failed(why) => assert!(why.contains(junk), "理由里要带那个原串：{why}"),
            other => panic!("端口 {junk:?} ⇒ 应是 Failed，得 {other:?}"),
        }
    }
}

/// H2：上游选择认不出启动配置（默认上游那个变量是坏的）⇒ `Failed`，而且**没有去绑那个口**（顺序：先认配置、再绑）。
///
/// 交的口全程由本条自己占着（不放掉、不事后重绑 —— 并行时放掉的口会被别的判据抢走）：要是先去绑了，
/// 失败的理由会是绑口那一句；得到的是「上游认不出」那一句 ⇒ 还没走到绑。
#[test]
fn a_bad_upstream_config_fails_before_any_port_is_bound() {
    let squatter = TcpListener::bind("127.0.0.1:0").expect("占口");
    let port = squatter.local_addr().expect("地址").port();
    let creds = creds_fixture("badup");
    let got = host(
        &env_of(
            Some(&port.to_string()),
            Some("not a url".to_string()),
            &creds,
        ),
        &rotating(&creds),
        no_tap(),
        &own_of(&creds),
        no_egress(),
        None,
    );
    let bad_upstream = copy_core::copy_text("beRelayListen.prepare.badUpstream", &[]);
    match got {
        Hosted::Failed(why) => assert_eq!(
            why, bad_upstream,
            "配置认不出时应在绑口之前就停（理由该是「上游认不出」，不是绑口那一句）"
        ),
        other => panic!("坏上游 ⇒ 应是 Failed，得 {other:?}"),
    }
    drop(squatter);
}

// ─────────────────────────────────────────────────────────────────────────────
//  H3：生产接线在真子进程里 —— stdout 上零 tee
// ─────────────────────────────────────────────────────────────────────────────

const CHILD_MARK: &str = "CCM_RL1_HOSTED_CHILD";
const CHILD_TEST_NAME: &str = "cross_relay::host_tests::hosted_relay_child_entry_point";

/// 子进程入口（不是判据 ⇒ `#[ignore]`）：走 `stream/entry.rs` 流模式**真调的那一个**
/// （`faces::accounts::rotation::rotation_face::host_relay`），然后停在这里当一个「活着的宿主」，等父进程收掉它。
#[test]
#[ignore = "子进程入口：只在被父判据用 CCM_RL1_HOSTED_CHILD 拉起时才跑"]
fn hosted_relay_child_entry_point() {
    if std::env::var(CHILD_MARK).is_err() {
        return;
    }
    // 写句柄同 `stream/entry.rs` 那一份：根取这个子进程的环境（父进程已把家与数据目录指到夹具）。
    let said = crate::faces::accounts::rotation::rotation_face::host_relay(
        crate::stream::tap::port(),
        crate::platform::fs::Own::issue(),
    );
    eprintln!("[rl1-child] {said}");
    loop {
        std::thread::park();
    }
}

struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// H3：生产接线 ⇒ 真在听、真转发；转发之后子进程 **stdout 上零 tee 输出**（`tap` 帧 / 旧 NDJSON 事件行一行都没有 —— tee 只交 tap 口），
/// 而 stdout 的采集面是活的（libtest 自己那句 `running 1 test` 在上面 —— 非空对照）。
#[test]
fn the_production_wiring_hosts_the_relay_and_never_writes_tee_lines_to_stdout() {
    let up = fake_upstream();
    let creds = creds_fixture("child");
    let home = creds.parent().expect("夹具目录").to_path_buf();
    let exe = std::env::current_exe().expect("测试二进制自己的路径");
    let mut child = std::process::Command::new(exe)
        .args([
            CHILD_TEST_NAME,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_MARK, "1")
        .env(RELAY_PORT, "0")
        .env(
            "CCM_AGENT_UPSTREAM_CLAUDE_CODE",
            format!("http://127.0.0.1:{}", up.port()),
        )
        .env("CCM_DATA_DIR", creds.parent().expect("夹具目录"))
        .env("CLAUDE_CONFIG_DIR", &home)
        // 钥匙文件落在夹具家目录里（预先放好夹具那一把），不碰用户真实的家目录。家那一对一起给（Windows 上找家先看 `USERPROFILE`）。
        .env("HOME", crate::relay::test_support::seed_test_home(&home))
        .env("USERPROFILE", &home)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("起子进程");
    let so = child.stdout.take().expect("stdout");
    let se = child.stderr.take().expect("stderr");
    let child = Child(child);

    let out = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let out_c = std::sync::Arc::clone(&out);
    std::thread::spawn(move || {
        for line in BufReader::new(so).lines().map_while(Result::ok) {
            let mut g = out_c.lock().expect("lock");
            g.push_str(&line);
            g.push('\n');
        }
    });
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(se).lines().map_while(Result::ok) {
            if line.contains("[relay] listening on") || line.contains("[rl1-child]") {
                let _ = tx.send(line);
            }
        }
    });
    let mut addr: Option<SocketAddr> = None;
    let mut said = String::new();
    while addr.is_none() || said.is_empty() {
        let line = rx
            .recv_timeout(guard_core::wall::CEILING)
            .expect("子进程 20s 内没说出「在听」与宿主那句话 —— 它没跑到进程内中转那一支");
        if let Some(rest) = line.strip_prefix("[relay] listening on ") {
            addr = Some(rest.trim().parse().expect("listening 行末段是地址"));
        } else {
            said = line;
        }
    }
    let addr = addr.expect("上面循环保证");
    assert!(said.contains("中转住本进程"), "宿主那句话：{said:?}");

    let resp = through(addr);
    assert!(
        resp.ends_with(SSE_BODY),
        "经子进程里的中转没收全上游那段 SSE：{resp:?}"
    );
    // 给子进程的 tee 写线程留出把行写出去的机会（若落点是 stdout 的话）：再经一趟往返，
    // 它的前一条的 tee 行早就排进了写线程 —— 这不是等「没有东西」，是再做一次同样的事。
    let _ = through(addr);
    drop(child);
    let stdout = out.lock().expect("lock").clone();
    assert!(
        stdout.contains("running 1 test"),
        "stdout 采集面是死的（连 libtest 那句都没有）⇒ 下面那条零命中是空真：{stdout:?}"
    );
    let tee: Vec<&str> = stdout
        .lines()
        .filter(|l| l.contains("\"kind\":\"tap\"") || l.contains("\"event\""))
        .collect();
    assert!(
        tee.is_empty(),
        "进程内中转往 stdout 写了 tee 行 —— stdio 载体上那就是 wire，一行一帧会被污染：{tee:?}"
    );
}

/// 进程入口（`stream/entry.rs`）那一处：生产段里 `faces::accounts::rotation::rotation_face::host_relay(`（上游选择的装配口 ＋ 账号库 · 配置编辑层）**恰好一处**，
/// 排在一次性分派（`is_query_mode`）之后、起载体（`run_over_stdio` / `serve_listening` 那一处分派）之前 ——
/// 前者保证一次性子命令不会多开一个中转，后者保证两条载体都有它。
#[test]
fn main_hosts_the_relay_exactly_once_between_the_one_shot_dispatch_and_the_carrier_choice() {
    let raw = std::fs::read_to_string(guard_core::addr::backend_src_root().join("stream/entry.rs"))
        .expect("读 stream/entry.rs");
    let prod = guard_core::production_code(&raw);
    let call = guard_core::find_pinned(
        &prod,
        "faces::accounts::rotation::rotation_face::host_relay(",
    )
    .unwrap_or_else(|e| panic!("stream/entry.rs 生产段里那一处接线：{e}"));
    let dispatch = guard_core::find_pinned(
        &prod,
        "if cli::is_query_mode(&args) || bad_view.is_some() {",
    )
    .unwrap_or_else(|e| panic!("一次性分派那一行：{e}"));
    let carrier = guard_core::find_pinned(&prod, "None => run_over_stdio(")
        .unwrap_or_else(|e| panic!("起载体那一行：{e}"));
    assert!(
        dispatch < call && call < carrier,
        "顺序应是 一次性分派({dispatch}) < 起中转({call}) < 起载体({carrier})"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// tee 的第二个落点：进程内中转抄出来的 SSE 事件交到 tap 口
//  （设计住仓外；出处）
// ─────────────────────────────────────────────────────────────────────────────

/// 手写的一轮上游 SSE：`event:` 行、`data:` 行、空行、`ping`、`[DONE]` 都有（期望值只从这张表来，异源）。
const TAP_EVENTS: &[&str] = &[
    r#"{"type":"message_start","message":{"id":"msg_tap_1","model":"m"}}"#,
    r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
    r#"{"type":"ping"}"#,
    r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"你好，"}}"#,
    r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"tap"}}"#,
    r#"{"type":"content_block_stop","index":0}"#,
    r#"{"type":"message_stop"}"#,
];

fn tap_body() -> String {
    let mut b = String::new();
    for e in TAP_EVENTS {
        // 每个事件前带一行 `event:`（切行器只认 `data:`），事件之间空行。
        b.push_str("event: x\ndata: ");
        b.push_str(e);
        b.push_str("\n\n");
    }
    b
}

/// 假上游：读完整条请求（头 ＋ 定长体 —— 不读体就关 ⇒ 内核发 RST，中转那一侧会把收尾读成「断了」），
/// 回给定的那一整段（定长，带 `Connection: close`），**等中转那一头先关**再关。
///
/// 每条连接只答这一发。等对端先关：中转要是把这条连接还进池里、下一发又从池里取它，这里读到的就是第二发 ⇒ 不答、
/// 直接关 ⇒ 中转回 502、判据当场红（不等调度碰巧在「写完」与「关掉」之间把这条线程抢走才红）。
fn fake_upstream_with(body: String) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").expect("假上游 bind");
    let addr = l.local_addr().expect("假上游地址");
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let _ = s.set_read_timeout(Some(guard_core::wall::CEILING));
            let mut head = Vec::new();
            let mut one = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match s.read(&mut one) {
                    Ok(1) => head.push(one[0]),
                    _ => break,
                }
            }
            let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
            let len = text
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            let mut req_body = vec![0u8; len];
            let _ = s.read_exact(&mut req_body);
            // 只答这一发 ⇒ 照实说 `Connection: close`（中转就不把这条还进池里）。
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
            // 读到 EOF（中转关了）· 读到任何字节（它复用了这条）· 读期限到 —— 都在这里关。
            let _ = s.read(&mut one);
        }
    });
    addr
}

/// 起一个进程内中转，tee 落给定的 tap 口；回在听的地址。
fn hosted_with_tap(
    tag: &str,
    up: SocketAddr,
    tap: std::sync::Arc<dyn comms_outward::TapPort>,
) -> SocketAddr {
    let creds = creds_fixture(tag);
    match host(
        &env_of(
            Some("0"),
            Some(format!("http://127.0.0.1:{}", up.port())),
            &creds,
        ),
        &rotating(&creds),
        tap,
        &own_of(&creds),
        no_egress(),
        None,
    ) {
        Hosted::Listening(a) => a,
        other => panic!("交了端口 0 ⇒ 应在听，得 {other:?}"),
    }
}

/// 把 tap 接收端里此刻已有的全部取出来（`through` 返回时中转那条线程已经收尾：下游 EOF 在 `close` 之后）。
fn drain(
    rx: &mut tokio::sync::mpsc::Receiver<comms_outward::TapEvent>,
) -> Vec<comms_outward::TapEvent> {
    let mut v = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        v.push(ev);
    }
    v
}

/// T1：真中转 ＋ 假上游 ⇒ tap 口收到的事件 **==** 上游那一串 `data:`（逐字节、同序；`[DONE]` 与空行不算事件），
/// 位置号 `n` == 0..k 连续，最后一件是 `End{broken:false}` 且 `n == k`；`stream` == 请求自带的会话标识头；
/// 下游收到的字节照旧 == 上游发的（抄一份不动主路）。
#[test]
fn tap_gets_every_sse_data_payload_in_order_with_contiguous_positions_and_a_clean_end() {
    let body = tap_body();
    let up = fake_upstream_with(body.clone());
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach();
    let addr = hosted_with_tap("tap1", up, hub.clone());

    let resp = through(addr);
    let (_, down) = resp.split_once("\r\n\r\n").expect("应答成形");
    assert_eq!(down, body, "抄 tap 不许动下游字节");

    let got = drain(&mut rx);
    let k = TAP_EVENTS.len() as u64;
    let mut want: Vec<comms_outward::TapEvent> = TAP_EVENTS
        .iter()
        .enumerate()
        .map(|(i, e)| comms_outward::TapEvent {
            stream: "k-rl1".into(),
            heads: Vec::new(),
            resp: got.first().map(|g| g.resp).unwrap_or(u64::MAX),
            n: i as u64,
            body: comms_outward::TapBody::Data((*e).to_string()),
        })
        .collect();
    want.push(comms_outward::TapEvent {
        stream: "k-rl1".into(),
        heads: Vec::new(),
        resp: got.first().map(|g| g.resp).unwrap_or(u64::MAX),
        n: k,
        body: comms_outward::TapBody::End { broken: false },
    });
    assert_eq!(got, want, "tap 收到的事件序列与上游发的不等");
}

/// **流标签 == claude 请求头里自带的会话标识**，与路径无关（路径里没有会话段）。
/// 守的要求：「中转从 claude 自己发的请求里认出这是哪个会话 …… 启动器不往中转地址里塞任何会话身份」。
/// 名单走生产接线（`host` → 上游选择 → 适配层 `session_header`）；缺头 / 值过不了段闸 ⇒ 空标签（前端当匿名流）。
#[test]
fn the_stream_label_is_the_session_id_the_agent_sends_in_its_own_request_header() {
    let body = tap_body();
    let up = fake_upstream_with(body);
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach();
    let addr = hosted_with_tap("tapv141", up, hub.clone());
    let sid = "3f2a9c1e-7d44-4c3b-9a55-0e6b2f1d8c77";
    let label_of = |extra: &str, rx: &mut tokio::sync::mpsc::Receiver<comms_outward::TapEvent>| {
        let resp = through_with(addr, extra);
        let got = drain(rx);
        assert!(
            !got.is_empty(),
            "正控：这一发该有 tap 件（中转答的：{resp:?}）"
        );
        let labels: std::collections::BTreeSet<String> =
            got.into_iter().map(|e| e.stream).collect();
        labels.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(
        label_of(&format!("X-Claude-Code-Session-Id: {sid}\r\n"), &mut rx),
        vec![sid.to_string()],
        "流标签不是请求头里那个会话标识"
    );
    assert_eq!(
        label_of("", &mut rx),
        vec![String::new()],
        "没带头 ⇒ 空标签"
    );
    assert_eq!(
        label_of("x-claude-code-session-id: a/b\r\n", &mut rx),
        vec![String::new()],
        "过不了段闸的值不许进 tap"
    );
}

/// 请求自报的运行（子运行发的请求带着它自己是谁）随 0 号那一件交出（`TapEvent.heads` 里那个头），中转不解释它。
/// 守的要求：`stream_owner(请求头, 请求体) → Option<run>`「请求本身就认得出是哪个运行时用它」。名单走生产接线
/// （`host` → 上游选择 → 适配层 `RelayHead::Run`）；没带 ⇒ 没有那一项（交给流归位按记录对账）；值过不了闸 ⇒ 没有那一项。
#[test]
fn the_run_a_request_names_rides_along_with_its_tee_events() {
    let body = tap_body();
    let up = fake_upstream_with(body);
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach();
    let addr = hosted_with_tap("tapowner", up, hub.clone());
    let sid = "3f2a9c1e-7d44-4c3b-9a55-0e6b2f1d8c77";
    let run = crate::agents::claudecode::runs::RUN_HEADER;
    let owners_of = |extra: &str, rx: &mut tokio::sync::mpsc::Receiver<comms_outward::TapEvent>| {
        let resp = through_with(addr, &format!("X-Claude-Code-Session-Id: {sid}\r\n{extra}"));
        let got = drain(rx);
        assert!(
            !got.is_empty(),
            "正控：这一发该有 tap 件（中转答的：{resp:?}）"
        );
        assert!(
            got.iter().filter(|e| e.n != 0).all(|e| e.heads.is_empty()),
            "只随 0 号那一件交：{got:?}"
        );
        got.into_iter()
            .filter(|e| e.n == 0)
            .flat_map(|e| e.heads)
            .filter(|(k, _)| *k == run)
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        owners_of("x-claude-code-agent-id: a5c0ffee12\r\n", &mut rx),
        vec!["a5c0ffee12".to_string()],
        "子运行自报的那个值没随 tee 交出"
    );
    assert_eq!(
        owners_of("", &mut rx),
        Vec::<String>::new(),
        "没自报 ⇒ 没有"
    );
    assert_eq!(
        owners_of("x-claude-code-agent-id: a/b\r\n", &mut rx),
        Vec::<String>::new(),
        "过不了闸的值不许进 tap"
    );
}

/// T2：tap 那一侧跟不上（通道只容 1 件、接收端不读）⇒ **下游字节一个不少**；收到的那几件的位置号
/// 是 0..k 的**真子集**、`End.n == k` ⇒ 缺在哪两号之间，接收侧纯算术算得出（`Gap` 形）。
/// 同一趟里「没人连着」（发送端不在）⇒ 转发照常、一件都收不到。
#[test]
fn a_tap_that_cannot_keep_up_loses_positions_visibly_and_never_touches_the_forwarded_bytes() {
    let body = tap_body();
    let k = TAP_EVENTS.len() as u64;

    // ① 容量 1、不读：第一件进去之后全满 ⇒ 只剩第 0 号；收尾那一件也投不进（尾巴也会丢 ——
    //    接收侧拿「0 号之后再没有东西」判不出断没断，那一格由前端的撤卡规则兜）。
    let up = fake_upstream_with(body.clone());
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach_bounded(1);
    let addr = hosted_with_tap("tap2", up, hub.clone());
    let resp = through(addr);
    assert_eq!(
        resp.split_once("\r\n\r\n").expect("成形").1,
        body,
        "tap 满了也不许动下游字节"
    );
    let got = drain(&mut rx);
    let ns: Vec<u64> = got.iter().map(|e| e.n).collect();
    assert_eq!(
        ns,
        vec![0],
        "容量 1、不读 ⇒ 恰好只剩第 0 号（其余全丢、号照占）：{got:?}"
    );

    // ② 没人连着：hub 里没有发送端 ⇒ 转发照常。
    let up = fake_upstream_with(body.clone());
    let lonely = std::sync::Arc::new(Taps::default());
    let addr = hosted_with_tap("tap3", up, lonely);
    let resp = through(addr);
    assert_eq!(
        resp.split_once("\r\n\r\n").expect("成形").1,
        body,
        "没人连着也不许动下游字节"
    );

    // ③ 容量够、第 2 号超单件上限 ⇒ 号连着（0..k，`End.n == k`），第 2 号交的是截断形：开头那一截 ＋ 原长。
    let mut fat: Vec<String> = TAP_EVENTS.iter().map(|s| s.to_string()).collect();
    fat[2] = format!(
        r#"{{"type":"ping","pad":"{}"}}"#,
        "x".repeat(comms_outward::test_support::tee::TAP_DATA_CAP.as_len())
    );
    let mut b = String::new();
    for e in &fat {
        b.push_str("data: ");
        b.push_str(e);
        b.push_str("\n\n");
    }
    let up = fake_upstream_with(b.clone());
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach();
    let addr = hosted_with_tap("tap4", up, hub.clone());
    let resp = through(addr);
    assert_eq!(
        resp.split_once("\r\n\r\n").expect("成形").1,
        b,
        "超上限的那件不许动下游字节"
    );
    let got = drain(&mut rx);
    let ns: Vec<u64> = got.iter().map(|e| e.n).collect();
    let mut want: Vec<u64> = (0..k).collect();
    want.push(k);
    assert_eq!(ns, want, "超上限那一件也占着它的号，收尾那件带总数");
    let cap = comms_outward::test_support::tee::TAP_DATA_CAP.as_len();
    match &got[2].body {
        comms_outward::TapBody::Clipped { head, len } => {
            assert_eq!(head.len(), cap, "截断形交的不是开头那 {cap} 字节");
            assert!(
                fat[2].starts_with(head.as_str()),
                "截断形交的不是开头那一截"
            );
            assert_eq!(*len, fat[2].len() as u64, "原长不对");
        }
        other => panic!("超上限那一件没标截断：{other:?}"),
    }
    assert_eq!(
        got.last().map(|e| e.body.clone()),
        Some(comms_outward::TapBody::End { broken: false })
    );
}

/// T2b：非 SSE 的应答（一个事件都没有）⇒ tap 一件都不交（连 `End` 都不交：接收侧本来也认不出它）。
#[test]
fn a_response_without_sse_events_hands_nothing_to_the_tap() {
    let up = fake_upstream_with("{\"type\":\"error\"}".to_string());
    let hub = std::sync::Arc::new(Taps::default());
    let mut rx = hub.attach();
    let addr = hosted_with_tap("tap5", up, hub.clone());
    let resp = through(addr);
    assert!(resp.ends_with("{\"type\":\"error\"}"), "{resp:?}");
    assert_eq!(drain(&mut rx), Vec::new());
}
