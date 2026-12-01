//! 拨号核心里手机要的几样：多跳 · 密码 · 外部签名器（Keystore 那一形）· PTY ＋ 改窗口 ·
//! 写的规矩（宿主装、线上改不动）。都对一台**进程内**的 SSH 服务端（[`Door`]，回环口上，测试档不许出网）真拨一趟：
//! 走生产那条 `uses::run`（拨号 → 鉴权 → 开通道 → 阶段行 ＋ ack ＋ 字节），不另写一份拨号。

use crate::guard_support::{forget_port, register, remembered, seed_library, test_host, TestCred};
use crate::{DialRequest, StageSink};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// 进程内的一台 SSH 服务端：按配置收密码 / 认一把公钥；session 通道都答应；PTY · shell · 改窗口 · exec 都记一笔；
/// direct-tcpip 照拨本机回环上那个口（跳板那一形）。
#[derive(Clone)]
struct Door {
    password: Option<String>,
    key: Option<russh::keys::PublicKey>,
    log: Arc<Mutex<Vec<String>>>,
    /// 开了 shell 的那几条通道（只回显它们：russh 服务端把隧道通道上的字节也报给 `data`，回显那些会把隧道搅坏）。
    shells: Arc<Mutex<Vec<russh::ChannelId>>>,
    /// 有它 ⇒ 收到密码先等它放行再答（判据要停在「认证」那一步之前看进展行）。
    gate: Option<Arc<tokio::sync::Notify>>,
    /// exec / shell 怎么答。
    answer: Answer,
    /// 这条连接往客户端那头写的字节全吞掉（[`Throat`] 看它；[`Answer::StallsWindow`] 收到 stdin 起置真）。
    mute: Arc<std::sync::atomic::AtomicBool>,
    /// 这条连接上已收下的 stdin 字节（[`Answer::StallsWindow`] 数到 [`STALL_WINDOW`] 就断）。
    fed: usize,
}

/// [`Door`] 怎么答 exec / shell。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// 答应，之后才出字节（OpenSSH 那一形）。
    Yes,
    /// 登录照收、通道照开，exec 与 shell 一律回 CHANNEL_FAILURE（共用登录机进程数到上限那一形）。
    No,
    /// exec 的输出先到、答应在后（规矩不禁的那一形：答复之前的字节也得交）。
    TalksFirst,
    /// 答应、出字节，进程被信号杀掉（送 exit-signal、不送 exit-status），再 EOF ＋ Close。
    Killed,
    /// 答应、出字节，EOF ＋ Close，退出码与信号都不送。
    Bare,
    /// 答应、stderr 先写 [`PICTURE_STDERR`]、stdout 出 `RFB 003.008\n`，之后回显收到的字节（画面那一形：`--screen-attach`）。
    Picture,
    /// 答应、出字节，不送退出码、不 Close，整条连接直接断掉（那一跳中途断了的那一形）。
    Drops,
    /// 收下 exec、不答复，整条连接直接断掉（请求到了那台、答应之前链路断了）。
    Unanswered,
    /// 答应 exec，紧接着整条连接断掉；窗口给得大（[`BIG_WINDOW`]），stdin 那一大份只读进一截（读了一半 stdin 就断）。
    TakesHalfStdin,
    /// 答应 exec；窗口只给 [`STALL_WINDOW`]，收到 stdin 起不再往回写一个字节（放窗口那一句也不送），
    /// 收满那一窗（客户端此刻必定在等放窗口）就整条连接断掉。
    StallsWindow,
}

/// [`Answer::StallsWindow`] 那台给的通道窗口：两个满包。russh 服务端剩不到一半才放窗口 ⇒ 头一包不触发，之后的都被吞掉。
const STALL_WINDOW: u32 = 64 * 1024;

/// 服务端那条 TCP 的外壳：`mute` 置真之后往客户端写的字节一律吞掉（假装写出去了），读照常。
struct Throat {
    tcp: tokio::net::TcpStream,
    mute: Arc<std::sync::atomic::AtomicBool>,
}

impl tokio::io::AsyncRead for Throat {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.tcp).poll_read(cx, buf)
    }
}

impl tokio::io::AsyncWrite for Throat {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if self.mute.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Ready(Ok(buf.len()));
        }
        std::pin::Pin::new(&mut self.tcp).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.tcp).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

/// [`Answer::TakesHalfStdin`] 那台给的通道窗口：比 [`HALF_STDIN`] 大，客户端不必等窗口、一路往下写，写进已断的连接那一下当场出错。
const BIG_WINDOW: u32 = 64 * 1024 * 1024;

/// [`Answer::TakesHalfStdin`] 那一判交的 stdin：一份分几百个包才写得完，连接断时必定还没写完。
const HALF_STDIN: usize = 16 * 1024 * 1024;

impl Door {
    fn note(&self, s: String) {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).push(s);
    }
}

impl russh::server::Handler for Door {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        _user: &str,
        password: &str,
    ) -> Result<russh::server::Auth, Self::Error> {
        if let Some(g) = &self.gate {
            g.notified().await;
        }
        Ok(if self.password.as_deref() == Some(password) {
            russh::server::Auth::Accept
        } else {
            russh::server::Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        _user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<russh::server::Auth, Self::Error> {
        // russh 先核过签名才问到这里：认的是「这把公钥、而且对面真持有它的私钥」。
        Ok(
            if self.key.as_ref().map(|k| k.key_data()) == Some(key.public_key.key_data()) {
                self.note("publickey ok".to_string());
                russh::server::Auth::Accept
            } else {
                russh::server::Auth::reject()
            },
        )
    }

    async fn channel_open_session(
        &mut self,
        _channel: russh::Channel<russh::server::Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: russh::ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _pw: u32,
        _ph: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note(format!("pty {term} {cols}x{rows}"));
        session.channel_success(channel)
    }

    async fn shell_request(
        &mut self,
        channel: russh::ChannelId,
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note("shell".to_string());
        if self.answer == Answer::No {
            return session.channel_failure(channel);
        }
        self.shells
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(channel);
        session.channel_success(channel)?;
        session.data(channel, b"$ ".to_vec())
    }

    async fn window_change_request(
        &mut self,
        channel: russh::ChannelId,
        cols: u32,
        rows: u32,
        _pw: u32,
        _ph: u32,
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note(format!("resize {cols}x{rows}"));
        // 改完回一句，判据据它知道这一下到了（不靠睡）。
        session.data(channel, format!("[{cols}x{rows}]").into_bytes())
    }

    async fn data(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        if self.answer == Answer::StallsWindow {
            self.mute.store(true, std::sync::atomic::Ordering::SeqCst);
            self.fed += data.len();
            if self.fed >= STALL_WINDOW as usize {
                self.note("stalled".to_string());
                return Err(russh::Error::Disconnect);
            }
            return Ok(());
        }
        // shell 那几条回显（像一个 PTY 那样）；别的（隧道）不碰。
        if self
            .shells
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&channel)
        {
            session.data(channel, data.to_vec())?;
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note(format!("exec {}", String::from_utf8_lossy(data)));
        match self.answer {
            Answer::No => return session.channel_failure(channel),
            Answer::Unanswered => {
                return session.disconnect(russh::Disconnect::ByApplication, "", "")
            }
            Answer::TakesHalfStdin => {
                session.channel_success(channel)?;
                return session.disconnect(russh::Disconnect::ByApplication, "", "");
            }
            Answer::StallsWindow => return session.channel_success(channel),
            Answer::Picture => {
                session.channel_success(channel)?;
                session.extended_data(channel, 1, picture_stderr())?;
                session.data(channel, b"RFB 003.008\n".to_vec())?;
                self.shells
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(channel);
                return Ok(());
            }
            Answer::TalksFirst => {
                session.data(channel, b"ran\n".to_vec())?;
                session.channel_success(channel)?;
            }
            Answer::Yes => {
                session.channel_success(channel)?;
                session.data(channel, b"ran\n".to_vec())?;
            }
            Answer::Killed | Answer::Bare | Answer::Drops => {
                session.channel_success(channel)?;
                session.data(channel, b"ran\n".to_vec())?;
                match self.answer {
                    Answer::Drops => {
                        return session.disconnect(russh::Disconnect::ByApplication, "", "")
                    }
                    Answer::Killed => {
                        session.exit_signal_request(channel, russh::Sig::KILL, false, "", "")?
                    }
                    _ => {}
                }
                session.eof(channel)?;
                return session.close(channel);
            }
        }
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }

    /// 子系统（sftp）：这台不带 sftp 服务端 ⇒ 一律回 CHANNEL_FAILURE（`Answer::No` 那一形就是共用登录机拒开会话；别的形没人请求它）。
    async fn subsystem_request(
        &mut self,
        channel: russh::ChannelId,
        name: &str,
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note(format!("subsystem {name}"));
        session.channel_failure(channel)
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: russh::Channel<russh::server::Msg>,
        host: &str,
        port: u32,
        _oa: &str,
        _op: u32,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.note(format!("tcpip {host}:{port}"));
        let Ok(port) = u16::try_from(port) else {
            reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        };
        assert!(
            upstream_url_core::upstream_is_loopback(host),
            "测试档不许出网：跳板被要求开到 {host}"
        );
        let Ok(mut tcp) = tokio::net::TcpStream::connect((host, port)).await else {
            reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            let mut ch = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut ch, &mut tcp).await;
        });
        Ok(())
    }
}

/// 在回环口上起一台 [`Door`]，回 `(口, 它的记账)`。每进一条 TCP 起一次服务端会话；进程收尾时随运行时一起走。
async fn door(
    password: Option<&str>,
    key: Option<russh::keys::PublicKey>,
) -> (u16, Arc<Mutex<Vec<String>>>) {
    let (port, log, _) = door_with_sessions(password, key).await;
    (port, log)
}

/// 同 [`door`]，另回每条进来的服务端会话的收场把手（判据要从服务端那一侧掐断连接）。
#[allow(clippy::type_complexity)]
async fn door_with_sessions(
    password: Option<&str>,
    key: Option<russh::keys::PublicKey>,
) -> (
    u16,
    Arc<Mutex<Vec<String>>>,
    Arc<Mutex<Vec<russh::server::Handle>>>,
) {
    door_keyed(password, key, None).await
}

/// 同 [`door_with_sessions`]，host key 由判据给（缺 ⇒ 按口派生一把 ed25519）。
#[allow(clippy::type_complexity)]
async fn door_keyed(
    password: Option<&str>,
    key: Option<russh::keys::PublicKey>,
    host_keys: Option<Vec<russh::keys::PrivateKey>>,
) -> (
    u16,
    Arc<Mutex<Vec<String>>>,
    Arc<Mutex<Vec<russh::server::Handle>>>,
) {
    door_full(password, key, host_keys, None, Answer::Yes).await
}

/// 收密码先等 `gate` 放行的那一台（只要口）。
async fn door_gated(password: &str, gate: Arc<tokio::sync::Notify>) -> u16 {
    door_full(Some(password), None, None, Some(gate), Answer::Yes)
        .await
        .0
}

/// 收密码、开通道，exec / shell 照 `answer` 答的那一台（只要口）。
async fn door_answering(password: &str, answer: Answer) -> u16 {
    door_full(Some(password), None, None, None, answer).await.0
}

#[allow(clippy::type_complexity)]
async fn door_full(
    password: Option<&str>,
    key: Option<russh::keys::PublicKey>,
    host_keys: Option<Vec<russh::keys::PrivateKey>>,
    gate: Option<Arc<tokio::sync::Notify>>,
    answer: Answer,
) -> (
    u16,
    Arc<Mutex<Vec<String>>>,
    Arc<Mutex<Vec<russh::server::Handle>>>,
) {
    test_host();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("绑回环口");
    let port = listener.local_addr().expect("口").port();
    forget_port(port);
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let handler = Door {
        password: password.map(str::to_string),
        key,
        log: Arc::clone(&log),
        shells: Arc::default(),
        gate,
        answer,
        mute: Arc::default(),
        fed: 0,
    };
    // 缺 ⇒ 按口派生一把 ed25519，且这台算记过（库里预先写它那一行：判的不是首见的那几条照常连得上）；
    // 判据自己给的 ⇒ 库里不写，记不记、记哪把由判据定（首见 · 钥匙变了那几条）。
    let keys = host_keys.unwrap_or_else(|| {
        let k = russh::keys::PrivateKey::from(
            russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[port as u8; 32]),
        );
        seed(port, &key_line(&k));
        vec![k]
    });
    let window_size = match answer {
        Answer::TakesHalfStdin => BIG_WINDOW,
        Answer::StallsWindow => STALL_WINDOW,
        _ => russh::server::Config::default().window_size,
    };
    let cfg = Arc::new(russh::server::Config {
        keys,
        window_size,
        auth_rejection_time: std::time::Duration::ZERO,
        auth_rejection_time_initial: Some(std::time::Duration::ZERO),
        ..Default::default()
    });
    let sessions: Arc<Mutex<Vec<russh::server::Handle>>> = Arc::default();
    let seen = Arc::clone(&sessions);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let cfg = Arc::clone(&cfg);
            let mut h = handler.clone();
            h.mute = Arc::default();
            h.note("accept".to_string());
            let tcp = Throat {
                tcp,
                mute: Arc::clone(&h.mute),
            };
            let seen = Arc::clone(&seen);
            tokio::spawn(async move {
                if let Ok(running) = russh::server::run_stream(cfg, tcp, h).await {
                    seen.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(running.handle());
                    let _ = running.await;
                }
            });
        }
    });
    (port, log, sessions)
}

fn request(v: serde_json::Value) -> DialRequest {
    serde_json::from_value(v).expect("拨号请求读不动")
}

/// 跑一趟 `uses::run`，读阶段行之后的那一行 ack；回 `(ack, 之后的读端, 上行写端, 跑着的那一趟)`。
async fn open(
    req: DialRequest,
    control: crate::uses::Control,
) -> (
    serde_json::Value,
    BufReader<tokio::io::DuplexStream>,
    tokio::io::DuplexStream,
    tokio::task::JoinHandle<()>,
) {
    let (up_w, up_r) = tokio::io::duplex(64 * 1024);
    let (mut down_w, down_r) = tokio::io::duplex(64 * 1024);
    let run = tokio::spawn(async move {
        let stages = StageSink::new(req.stages);
        crate::uses::run_with(&req, &stages, up_r, &mut down_w, control).await;
    });
    let mut rd = BufReader::new(down_r);
    loop {
        let mut line = String::new();
        let n = tokio::time::timeout(guard_core::wall::CEILING, rd.read_line(&mut line))
            .await
            .expect("等 ack 超时")
            .expect("读 ack");
        assert!(n > 0, "没等到 ack 链路就断了");
        let v: serde_json::Value = serde_json::from_str(&line).expect("ack 不是 JSON");
        if v.get("stage").is_none() {
            return (v, rd, up_w, run);
        }
    }
}

/// 读一行（期限内）。
async fn line_of(rd: &mut BufReader<tokio::io::DuplexStream>) -> serde_json::Value {
    let mut line = String::new();
    let n = tokio::time::timeout(guard_core::wall::CEILING, rd.read_line(&mut line))
        .await
        .expect("等一行超时")
        .expect("读一行");
    assert!(n > 0, "链路断了");
    serde_json::from_str(&line).expect("不是 JSON")
}

/// 跑一趟带 `progress` 的拨号，逐行读：「过了一步」那一形阶段行（`{"stage":{"kind":"step",…}}`）的那一步记下、到 ack 为止；`at_step` 读到第几步时调一次 `poke`。
async fn steps_until_ack(
    req: DialRequest,
    mut poke: impl FnMut(&[String]),
) -> (Vec<String>, serde_json::Value) {
    let (_up_w, up_r) = tokio::io::duplex(64 * 1024);
    let (mut down_w, down_r) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let stages = StageSink::new(req.stages);
        crate::uses::run(&req, &stages, up_r, &mut down_w).await;
    });
    let mut rd = BufReader::new(down_r);
    let mut steps = Vec::new();
    loop {
        let v = line_of(&mut rd).await;
        assert!(v.get("progress").is_none(), "又出了第二种行：{v}");
        let Some(stage) = v.get("stage") else {
            return (steps, v);
        };
        if stage["kind"] == "step" {
            steps.push(stage["step"].as_str().expect("那一步没名字").to_string());
            poke(&steps);
        }
    }
}

/// ★ **过了一步**（`progress: true`）：拨号每过一步当场写一行 `{"stage":{"kind":"step",…}}`（不攒到 ack；线上只有阶段行一种）—— 停在认证之前（服务端还没答密码）时
/// 对面已经读到 TCP 连上 · 收到 SSH 头 · host key 过了那三步；放行之后认证过 · 通道开了，再是 ack。不要它的请求一行都不出。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_step_of_a_dial_is_written_the_moment_it_passes() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let port = door_gated("p", Arc::clone(&gate)).await;
    register("live-p", TestCred::Password("p".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "live-p", "probe": true,
        "use": "capture", "command": "uname", "capture": {"max_bytes": 1024}, "progress": true
    }));
    let (steps, ack) = steps_until_ack(req, |s| {
        if s.len() == 3 {
            assert_eq!(s, ["tcp", "banner", "hostkey"], "认证之前那几步要当场到");
            gate.notify_one();
        }
    })
    .await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(steps, ["tcp", "banner", "hostkey", "auth", "channel"]);
    let (port, _) = door(Some("p"), None).await;
    let quiet = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "live-p", "probe": true,
        "use": "capture", "command": "uname", "capture": {"max_bytes": 1024}
    }));
    let (steps, ack) = steps_until_ack(quiet, |_| {}).await;
    assert!(
        steps.is_empty() && ack["ok"] == true,
        "没要进展行却出了：{steps:?} {ack}"
    );
}

/// 经跳板：跳板那一台与目标那一台各走一遍（中间多一步「隧道开出来了」）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_jumped_dial_reports_each_hop_and_the_tunnel() {
    let (p_hop, _) = door(Some("h"), None).await;
    let (p_target, _) = door(Some("t"), None).await;
    register("step-h", TestCred::Password("h".into()));
    register("step-t", TestCred::Password("t".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": p_target, "user": "u", "key_path": "step-t", "probe": true,
        "use": "capture", "command": "uname", "capture": {"max_bytes": 1024}, "progress": true,
        "jump": {"host": "127.0.0.1", "port": p_hop, "user": "u", "key_path": "step-h", "label": "甲"}
    }));
    let (steps, ack) = steps_until_ack(req, |_| {}).await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(
        steps,
        ["tcp", "banner", "hostkey", "auth", "tunnel", "banner", "hostkey", "auth", "channel"]
    );
}

/// 读到 `want` 出现为止（期限内）。
async fn read_until(rd: &mut BufReader<tokio::io::DuplexStream>, want: &str) -> String {
    let mut got = Vec::new();
    let mut buf = [0u8; 256];
    let deadline = guard_core::wall::CEILING;
    while !String::from_utf8_lossy(&got).contains(want) {
        let n = tokio::time::timeout(deadline, rd.read(&mut buf))
            .await
            .unwrap_or_else(|_| {
                panic!("等 {want:?} 超时，已收 {:?}", String::from_utf8_lossy(&got))
            })
            .expect("读");
        assert!(
            n > 0,
            "等 {want:?} 时链路断了，已收 {:?}",
            String::from_utf8_lossy(&got)
        );
        got.extend_from_slice(&buf[..n]);
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// ★ 密码鉴权：钥匙那一格交的是一个编号、宿主把它换成密码（手机那一形）。对的密码登上、跑一次 capture；
/// 错的密码 ⇒ ack 失败、原因码 `auth`（不是「私钥读不出来」）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_from_the_host_logs_in_and_a_wrong_one_is_refused() {
    let (port, log) = door(Some("s3cret"), None).await;
    register("pw-good", TestCred::Password("s3cret".into()));
    register("pw-bad", TestCred::Password("nope".into()));
    let req = |key: &str| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": key,
            "use": "capture", "command": "echo", "capture": {"max_bytes": 1024}, "stages": true
        }))
    };
    let (ack, mut rd, _up, _run) = open(req("pw-good"), crate::uses::Control::none()).await;
    assert_eq!(ack["ok"], true, "对的密码没登上：{ack}");
    let mut line = String::new();
    rd.read_line(&mut line).await.expect("读结果行");
    let got: serde_json::Value = serde_json::from_str(&line).expect("结果行");
    assert_eq!(got["stdout"], "ran\n");
    assert_eq!(
        got["ended"],
        serde_json::json!({"kind": "exited", "code": 0})
    );
    assert!(log.lock().unwrap().iter().any(|l| l == "exec echo"));

    let (ack, why) = refused(req("pw-bad")).await;
    assert_eq!(ack["ok"], false, "错的密码居然登上了：{ack}");
    assert_eq!(why, Some(cmd_wire::machine::Why::Auth), "{ack}");
}

/// 一个替我们签名的外部签名器（同手机 Keystore：私钥不出它、回 DER）。这里拿 `ring` 现生成一把 P-256。
struct RingSigner {
    pair: ring::signature::EcdsaKeyPair,
    public: russh::keys::PublicKey,
    signed: Arc<Mutex<usize>>,
}

impl RingSigner {
    fn new() -> Arc<RingSigner> {
        let rng = ring::rand::SystemRandom::new();
        let alg = &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING;
        let pkcs8 = ring::signature::EcdsaKeyPair::generate_pkcs8(alg, &rng).expect("生成钥匙");
        let pair =
            ring::signature::EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).expect("读回钥匙");
        use ring::signature::KeyPair as _;
        let point = pair.public_key().as_ref().to_vec();
        let public = russh::keys::PublicKey::from(
            russh::keys::ssh_key::public::EcdsaPublicKey::from_sec1_bytes(&point).expect("公钥点"),
        );
        Arc::new(RingSigner {
            pair,
            public,
            signed: Arc::default(),
        })
    }
}

impl crate::env::ExternalSigner for RingSigner {
    fn public_key(&self) -> russh::keys::PublicKey {
        self.public.clone()
    }

    fn sign(
        &self,
        data: Vec<u8>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<u8>, crate::Said>> + Send>>
    {
        *self.signed.lock().unwrap() += 1;
        let rng = ring::rand::SystemRandom::new();
        let der = self
            .pair
            .sign(&rng, &data)
            .map(|s| s.as_ref().to_vec())
            .map_err(|e| crate::Said::from(format!("sign: {e}")));
        Box::pin(async move { der })
    }
}

/// ★ 外部签名器鉴权（Keystore 那一形）：私钥不出签名器，回的 DER 由本 crate 换成 SSH 的签名格式；服务端核过签名才放行。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_external_signer_logs_in_and_its_der_signature_is_converted() {
    let signer = RingSigner::new();
    let (port, log) = door(None, Some(signer.public.clone())).await;
    register("keystore-a", TestCred::Signer(signer.clone()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "keystore-a",
        "use": "capture", "command": "id", "capture": {"max_bytes": 1024}
    }));
    let (ack, ..) = open(req, crate::uses::Control::none()).await;
    assert_eq!(ack["ok"], true, "外部签名器没登上：{ack}");
    assert!(*signer.signed.lock().unwrap() >= 1, "签名器一次都没被叫到");
    assert!(log.lock().unwrap().iter().any(|l| l == "publickey ok"));
}

/// DER ⇒ SSH 的 ECDSA 签名本体：两个 INTEGER 原样成两个 mpint（最高位是 1 的那一格 DER 已经补了 0x00，mpint 也要它）；
/// 认不出的 DER ⇒ `None`。期望逐字节手写（异源于实现）。
#[test]
fn a_der_ecdsa_signature_becomes_two_mpints() {
    // SEQUENCE(len 8) { INTEGER 01 02 · INTEGER 00 80 01 }
    let der = [
        0x30, 0x09, 0x02, 0x02, 0x01, 0x02, 0x02, 0x03, 0x00, 0x80, 0x01,
    ];
    assert_eq!(
        crate::connect::ecdsa_der_to_ssh(&der),
        Some(vec![0, 0, 0, 2, 0x01, 0x02, 0, 0, 0, 3, 0x00, 0x80, 0x01])
    );
    assert_eq!(
        crate::connect::ecdsa_der_to_ssh(&der[..der.len() - 1]),
        None
    );
    assert_eq!(crate::connect::ecdsa_der_to_ssh(&[0x31, 0x00]), None);
}

/// ★ 多跳：本机 → 甲 → 乙 → 目标，每一台都是一台真服务端（各自的密码）；逐台经上一台的 direct-tcpip 开到下一台，
/// 三台各自鉴权过了（三台都记过：库里各一行，过了也不重记）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_jumps_reach_the_target_through_each_other() {
    let (p_outer, log_outer) = door(Some("a"), None).await;
    let (p_inner, log_inner) = door(Some("b"), None).await;
    let (p_target, log_target) = door(Some("c"), None).await;
    register("hop-a", TestCred::Password("a".into()));
    register("hop-b", TestCred::Password("b".into()));
    register("hop-c", TestCred::Password("c".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": p_target, "user": "u", "key_path": "hop-c",
        "use": "capture", "command": "uname", "capture": {"max_bytes": 1024},
        "jump": {
            "host": "127.0.0.1", "port": p_inner, "user": "u", "key_path": "hop-b", "label": "乙",
            "jump": {"host": "127.0.0.1", "port": p_outer, "user": "u", "key_path": "hop-a", "label": "甲"}
        }
    }));
    let chain: Vec<&str> = crate::connect::hop_chain(&req)
        .iter()
        .map(|h| h.label.as_str())
        .collect();
    assert_eq!(chain, vec!["甲", "乙"], "跳板链要从最外一台起");
    let (ack, mut rd, _up, _run) = open(req, crate::uses::Control::none()).await;
    assert_eq!(ack["ok"], true, "两跳没连上：{ack}");
    let mut line = String::new();
    rd.read_line(&mut line).await.expect("读结果行");
    assert!(line.contains("ran"), "{line}");
    assert!(
        log_outer
            .lock()
            .unwrap()
            .contains(&format!("tcpip 127.0.0.1:{p_inner}")),
        "外一台没替我们开到内一台"
    );
    assert!(
        log_inner
            .lock()
            .unwrap()
            .contains(&format!("tcpip 127.0.0.1:{p_target}")),
        "内一台没替我们开到目标"
    );
    assert!(log_target.lock().unwrap().iter().any(|l| l == "exec uname"));
    for p in [p_outer, p_inner, p_target] {
        assert_eq!(remembered(p).len(), 1, "{p} 那一台库里不是恰好一行：{ack}");
    }
}

/// 多跳的连接身份：外一台进了身份（换了外一台就是另一条连接）；只一跳时身份是 `[主机, 口, 用户, 钥匙, 指纹]`。
#[test]
fn the_pool_identity_carries_every_hop() {
    let one = request(serde_json::json!({
        "host": "t", "port": 22, "user": "u",
        "jump": {"host": "j", "port": 22, "user": "ju"}
    }));
    let two = request(serde_json::json!({
        "host": "t", "port": 22, "user": "u",
        "jump": {"host": "j", "port": 22, "user": "ju", "jump": {"host": "o", "port": 2200, "user": "ou"}}
    }));
    let id1 = crate::pool::identity(&one);
    assert!(id1.contains(r#"["j",22,"ju",null]"#), "{id1}");
    let id2 = crate::pool::identity(&two);
    assert_ne!(id1, id2, "换了外一台跳板还是同一个身份");
    assert!(id2.contains(r#"["o",2200,"ou",null]"#), "{id2}");
}

/// ★ PTY：要一个 PTY（终端名 ＋ 列行）开 shell，之后原样对拷；改窗口走 `Control` 那根管子、远端收到 window-change。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_gets_its_pty_and_follows_resizes() {
    let (port, log) = door(Some("p"), None).await;
    register("pty-pw", TestCred::Password("p".into()));
    let (resize_tx, resize_rx) = tokio::sync::mpsc::unbounded_channel();
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "pty-pw",
        "use": "shell", "pty": {"term": "xterm-256color", "cols": 100, "rows": 30}
    }));
    let control = crate::uses::Control {
        resize: Some(resize_rx),
    };
    let (ack, mut rd, mut up, _run) = open(req, control).await;
    assert_eq!(ack["ok"], true, "shell 没开成：{ack}");
    read_until(&mut rd, "$ ").await;
    up.write_all(b"hello").await.unwrap();
    read_until(&mut rd, "hello").await;
    resize_tx.send((120, 40)).unwrap();
    read_until(&mut rd, "[120x40]").await;
    let log = log.lock().unwrap().clone();
    assert!(
        log.contains(&"pty xterm-256color 100x30".to_string()),
        "{log:?}"
    );
    assert!(log.contains(&"shell".to_string()), "{log:?}");
    assert!(log.contains(&"resize 120x40".to_string()), "{log:?}");
}

/// ★ **登录过了、开会话被拒**（共用登录机进程数到上限：sshd 认证照过，exec / shell 回 CHANNEL_FAILURE）：
/// stream · capture · shell 三种用法的 ack 都是 ok=false、那一句是「登录通过 · 拒绝执行命令」，不是离线、也不是密钥被拒；
/// 复制详情里有被拒的原话。不挂在一条永远不来字节的通道上。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_login_that_passes_but_refuses_the_session_says_so() {
    let port = door_answering("p", Answer::No).await;
    register("refusing-pw", TestCred::Password("p".into()));
    let refused_said = copy_core::copy_text("beUses.session.denied", &[]);
    for use_ in ["stream", "capture", "shell"] {
        let req = request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": "refusing-pw",
            "use": use_, "command": "ccm", "capture": {"max_bytes": 1024}
        }));
        let (ack, why) = refused(req).await;
        assert_eq!(ack["ok"], false, "{use_}：开会话被拒却回了 ok：{ack}");
        assert_eq!(ack["said"], refused_said.as_str(), "{use_}：{ack}");
        assert_ne!(
            why,
            Some(cmd_wire::machine::Why::Auth),
            "{use_}：登录是过了的：{ack}"
        );
        assert_eq!(
            why,
            Some(cmd_wire::machine::Why::SessionDenied),
            "{use_}：要带上拒开会话那个码：{ack}"
        );
        assert!(
            ack["detail"]
                .as_str()
                .is_some_and(|d| d.contains("CHANNEL_FAILURE")),
            "{use_}：复制详情里要有被拒的原话：{ack}"
        );
    }
}

/// ★ 请求 sftp 子系统也等那台答复：登录过了、子系统被拒（CHANNEL_FAILURE）⇒ 当场回「登录通过 · 拒绝执行命令」，
/// 不当成开成了、再去一条永远不答的通道上等 `SSH_FXP_INIT`。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_sftp_subsystem_says_so_instead_of_waiting() {
    let port = door_answering("p", Answer::No).await;
    register("refusing-sftp-pw", TestCred::Password("p".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "refusing-sftp-pw", "use": "hold"
    }));
    let got = tokio::time::timeout(
        guard_core::wall::CEILING,
        crate::sftp::open_for_transfer(&crate::sftp::Dial::of(req)),
    )
    .await
    .expect("子系统被拒却一直在等");
    let Err(said) = got else {
        panic!("子系统被拒却开成了");
    };
    assert_eq!(
        said.said,
        copy_core::copy_text("beUses.session.denied", &[])
    );
    assert!(
        said.raw
            .as_deref()
            .is_some_and(|r| r.contains("CHANNEL_FAILURE")),
        "{:?}",
        said.raw
    );
}

/// 等那台答应 exec 时，答复前后到的字节一个不丢（输出先到、答应在后那一形也算）：stream 的 ack 之后头一批就是它们，
/// capture 的结果行里有它们。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_granted_exec_keeps_the_bytes_around_the_reply() {
    register("granted-pw", TestCred::Password("p".into()));
    for answer in [Answer::Yes, Answer::TalksFirst] {
        let port = door_answering("p", answer).await;
        let req = |use_: &str| {
            request(serde_json::json!({
                "host": "127.0.0.1", "port": port, "user": "u", "key_path": "granted-pw",
                "use": use_, "command": "ccm", "capture": {"max_bytes": 1024}
            }))
        };
        let (ack, mut rd, _up, _run) = open(req("stream"), crate::uses::Control::none()).await;
        assert_eq!(ack["ok"], true, "{ack}");
        assert_eq!(read_until(&mut rd, "ran\n").await, "ran\n");

        let (ack, mut rd, _up, _run) = open(req("capture"), crate::uses::Control::none()).await;
        assert_eq!(ack["ok"], true, "{ack}");
        let got = line_of(&mut rd).await;
        assert_eq!(got["stdout"], "ran\n", "{got}");
        assert_eq!(
            got["ended"],
            serde_json::json!({"kind": "exited", "code": 0}),
            "{got}"
        );
    }
}

/// ★ capture 照通道怎么收尾记那一格（`ended`）：有退出码 · 被信号杀 · 正常 Close 但两样都没给 · 没等到 Close 链路就断了，
/// 四样分得开；字节照样交。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_capture_records_how_its_channel_ended() {
    register("ended-pw", TestCred::Password("p".into()));
    for (answer, want) in [
        (
            Answer::Yes,
            serde_json::json!({"kind": "exited", "code": 0}),
        ),
        (
            Answer::Killed,
            serde_json::json!({"kind": "signaled", "signal": "KILL"}),
        ),
        (Answer::Bare, serde_json::json!({"kind": "closed_bare"})),
        (Answer::Drops, serde_json::json!({"kind": "dropped"})),
    ] {
        let port = door_answering("p", answer).await;
        let req = request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": "ended-pw",
            "use": "capture", "command": "ccm", "capture": {"max_bytes": 1024}
        }));
        let (ack, mut rd, _up, _run) = open(req, crate::uses::Control::none()).await;
        assert_eq!(ack["ok"], true, "{ack}");
        let got = line_of(&mut rd).await;
        assert_eq!(got["stdout"], "ran\n", "{got}");
        assert_eq!(got["ended"], want, "{got}");
    }
}

/// ★ 「发出去没有」（`DialFail.maybe_sent`）：exec 请求到了那台、没等到答复链路就断 · 答应之后 stdin 读了一半就断 ⇒ 为真（那台可能已在跑，
/// 不许当「没发出」）；那台明说拒（CHANNEL_FAILURE）⇒ 为假。三台都确实收到了 exec（记账为证）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_after_the_exec_went_out_says_it_may_have_run() {
    register("maybe-sent-pw", TestCred::Password("p".into()));
    for (answer, stdin, want, said) in [
        (Answer::Unanswered, None, true, "beUses.exec.failed"),
        (
            Answer::TakesHalfStdin,
            Some("x".repeat(HALF_STDIN)),
            true,
            "beUses.exec.stdinLost",
        ),
        (Answer::No, None, false, "beUses.session.denied"),
    ] {
        let (port, log, _) = door_full(Some("p"), None, None, None, answer).await;
        let req = request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": "maybe-sent-pw",
            "use": "capture", "command": "ccm",
            "capture": {"max_bytes": 1024, "stdin": stdin}
        }));
        let got = tokio::time::timeout(guard_core::wall::CEILING, crate::uses::capture(&req))
            .await
            .expect("该当场交回，不干等");
        let Err(f) = got else {
            panic!("链路断了 / 被拒却收全了");
        };
        assert!(
            log.lock().unwrap().iter().any(|l| l == "exec ccm"),
            "那台该收到了 exec：{:?}",
            log.lock().unwrap()
        );
        assert_eq!(f.said, copy_core::copy_text(said, &[]), "断在哪一步：{f:?}");
        assert_eq!(f.maybe_sent, want, "{}：{f:?}", f.said);
    }
}

/// ★ 往 stdin 写到窗口用尽、正等那台放窗口时链路断了（那台吃一截就不再放窗口、随后断链）：写那一下认出连接没了、当场交回
/// `stdinLost` ＋ `maybe_sent` 为真，不一直等。期限是兜底的那个数（回环上该是毫秒级）：到点没回就是在干等。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_lost_while_waiting_for_window_ends_the_write() {
    register("stall-window-pw", TestCred::Password("p".into()));
    let (port, log, _) = door_full(Some("p"), None, None, None, Answer::StallsWindow).await;
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "stall-window-pw",
        "use": "capture", "command": "ccm",
        "capture": {"max_bytes": 1024, "stdin": "x".repeat(HALF_STDIN)}
    }));
    let got = tokio::time::timeout(guard_core::wall::CEILING, crate::uses::capture(&req))
        .await
        .expect("等放窗口时链路断了，写那一下该当场交回，不干等");
    let Err(f) = got else {
        panic!("链路断了却收全了");
    };
    assert!(
        log.lock().unwrap().iter().any(|l| l == "stalled"),
        "那台该收满一窗、不放窗口再断：{:?}",
        log.lock().unwrap()
    );
    assert_eq!(
        f.said,
        copy_core::copy_text("beUses.exec.stdinLost", &[]),
        "{f:?}"
    );
    assert!(f.maybe_sent, "写过一截 stdin，那台可能已在跑：{f:?}");
}

/// 写的规矩只认宿主装的那一种（[`crate::sftp::WriteRules`]）：没装 ⇒ 一个字节都不许写（缺省宁可写不成）。
#[test]
fn the_bare_host_writes_nothing_remote() {
    assert_eq!(
        crate::env::Env::bare().files,
        crate::sftp::WriteRules::ReadOnly
    );
}

/// ★ 握着一条连接（`use: hold`，手机那一形：连上之后别的链路都复用它）：ack 之后链路不收工；同一身份的下一条链路
/// 复用这条连接（服务端只进来过一条 TCP）；服务端那头断开 ⇒ 握着的链路当场收工（事件驱动，不靠钟）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_connection_is_reused_and_its_link_ends_when_the_peer_goes() {
    let (port, log, sessions) = door_with_sessions(Some("h"), None).await;
    register("hold-pw", TestCred::Password("h".into()));
    let req = |u: &str| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": "hold-pw",
            "use": u, "command": "echo", "capture": {"max_bytes": 1024}
        }))
    };
    let (ack, mut held, _up, run) = open(req("hold"), crate::uses::Control::none()).await;
    assert_eq!(ack["ok"], true, "{ack}");
    let (ack2, mut rd, _up2, _run2) = open(req("capture"), crate::uses::Control::none()).await;
    assert_eq!(ack2["ok"], true, "{ack2}");
    let mut line = String::new();
    rd.read_line(&mut line).await.unwrap();
    assert!(line.contains("ran"), "{line}");
    let accepts = log
        .lock()
        .unwrap()
        .iter()
        .filter(|l| *l == "accept")
        .count();
    assert_eq!(accepts, 1, "第二条链路没复用握着的那条连接");
    assert!(!run.is_finished(), "握着的链路 ack 之后就收工了");
    let handles: Vec<russh::server::Handle> = sessions.lock().unwrap().clone();
    for h in handles {
        let _ = h
            .disconnect(russh::Disconnect::ByApplication, "bye".into(), "en".into())
            .await;
    }
    let mut rest = Vec::new();
    let n = tokio::time::timeout(guard_core::wall::CEILING, held.read_to_end(&mut rest))
        .await
        .expect("服务端断开之后握着的链路一直没收工");
    assert!(n.is_ok());
    tokio::time::timeout(guard_core::wall::CEILING, run)
        .await
        .expect("那一趟没收场")
        .unwrap();
}

/// 一把 host key 的 OpenSSH 那一行前两段（算法 ＋ base64）。
fn key_line(k: &russh::keys::PrivateKey) -> String {
    let line = k.public_key().to_openssh().unwrap();
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

fn ecdsa_key() -> russh::keys::PrivateKey {
    russh::keys::PrivateKey::random(
        &mut rand::rng(),
        russh::keys::Algorithm::Ecdsa {
            curve: russh::keys::EcdsaCurve::NistP256,
        },
    )
    .unwrap()
}

fn ed25519_key(seed: u8) -> russh::keys::PrivateKey {
    russh::keys::PrivateKey::from(russh::keys::ssh_key::private::Ed25519Keypair::from_seed(
        &[seed; 32],
    ))
}

/// 进程内开一条、必须没开成：线上那一行 ack（同 `run_with` 写的那一份）＋ 原因码（只在进程内，不上线）。
async fn refused(req: DialRequest) -> (serde_json::Value, Option<cmd_wire::machine::Why>) {
    match crate::uses::open(&req, &StageSink::new(false), |_| {}).await {
        Ok(_) => panic!("该没开成却开成了"),
        Err(f) => {
            let why = f.reason;
            (
                serde_json::to_value(crate::failed_ack(f)).expect("ack 序列化"),
                why,
            )
        }
    }
}

/// 同 [`dial_with_known`]，必须没开成：ack ＋ 原因码。
async fn refused_with_known(port: u16) -> (serde_json::Value, Option<cmd_wire::machine::Why>) {
    register("known-pw", TestCred::Password("k".into()));
    refused(request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "known-pw",
        "use": "capture", "command": "echo", "capture": {"max_bytes": 64}
    })))
    .await
}

/// 库里这台记着 `known` 那几把时拨一次（每次换一个口的服务端：各判据的库行按口分开，不串）。
async fn dial_with_known(port: u16) -> serde_json::Value {
    register("known-pw", TestCred::Password("k".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "known-pw",
        "use": "capture", "command": "echo", "capture": {"max_bytes": 64}
    }));
    open(req, crate::uses::Control::none()).await.0
}

fn seed(port: u16, key: &str) {
    seed_library(&format!(
        "{} {key}",
        crate::known_hosts::host_pattern("127.0.0.1", port)
    ));
}

/// ★ 同 OpenSSH：记过的类型排在协商前头 ⇒ 服务端两种都给时协商出记过的那一种、按那一把严格比、过。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_known_key_type_is_negotiated_first_and_passes() {
    let ec = ecdsa_key();
    let (port, _l, _s) = door_keyed(Some("k"), None, Some(vec![ed25519_key(9), ec.clone()])).await;
    seed(port, &key_line(&ec));
    let ack = dial_with_known(port).await;
    assert_eq!(ack["ok"], true, "记过的那一种没被协商出来 / 被拒了：{ack}");
}

/// ★ 服务端只给一种这台没记过的类型（而别的类型记过）⇒ 拒，报「钥匙变了」带类型；同类型但不是那一把 ⇒ 也拒。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unstored_key_type_or_another_key_is_refused() {
    let host = ed25519_key(11);
    let other = ecdsa_key();
    let (port, _l, _s) = door_keyed(Some("k"), None, Some(vec![host.clone()])).await;
    seed(port, &key_line(&other));
    let (ack, why) = refused_with_known(port).await;
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKey), "{ack}");
    assert_eq!(ack["key_type"], "ssh-ed25519", "{ack}");
    assert_eq!(
        ack["expected_fingerprint"], "",
        "库里没有同类型的那一把 ⇒ 空串：{ack}"
    );
    let (port, _l, _s) = door_keyed(Some("k"), None, Some(vec![host.clone()])).await;
    let wrong = ed25519_key(12);
    seed(port, &key_line(&wrong));
    let (ack, why) = refused_with_known(port).await;
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKey), "{ack}");
    assert_eq!(
        ack["expected_fingerprint"],
        crate::known_hosts::fingerprint(wrong.public_key()),
        "「钥匙变了」那一句要库里同类型那一把的指纹：{ack}"
    );
    assert_eq!(remembered(port).len(), 1, "被拒的那一把不许记进库");
    // 正控：记的正是那一把 ⇒ 过。
    let (port, _l, _s) = door_keyed(Some("k"), None, Some(vec![host.clone()])).await;
    seed(port, &key_line(&host));
    let ack = dial_with_known(port).await;
    assert_eq!(ack["ok"], true, "{ack}");
}

/// 库里只剩一行旧的待核指纹注释（`#cc-monitor-pending-fingerprint`）、对不上这把：不认它，这台照首见办 ——
/// 没人确认 ⇒ 拒（首见）；人确认了这一把 ⇒ 过、记下整把。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_leftover_pending_fingerprint_line_is_only_a_comment() {
    let host = ed25519_key(21);
    let (port, _l, _s) = door_keyed(Some("k"), None, Some(vec![host.clone()])).await;
    let names = crate::known_hosts::host_pattern("127.0.0.1", port);
    seed_library(&format!(
        "#cc-monitor-pending-fingerprint {names} SHA256:not-this-one"
    ));
    let (ack, why) = refused_with_known(port).await;
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKeyUnknown), "{ack}");
    register("known-pw", TestCred::Password("k".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "known-pw",
        "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
        "confirmed_host_key": fingerprint_of(&host),
    }));
    let ack = open(req, crate::uses::Control::none()).await.0;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(
        remembered(port),
        vec![format!("{names} {}", key_line(&host))]
    );
}

fn fingerprint_of(k: &russh::keys::PrivateKey) -> String {
    crate::known_hosts::fingerprint(k.public_key())
}

/// ★ 首见（库里没这台）：没人确认 ⇒ 不连、原因码「首见」（不是「钥匙变了」，不报期望那一枚）、带回实得指纹、库里不多一行；
/// 确认的是另一枚 ⇒ 同样拒；确认的正是这一枚 ⇒ 连上、鉴权过了记下那一把。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_seen_key_is_refused_unless_a_person_confirmed_it() {
    let host = ed25519_key(51);
    let (port, _l, _s) = door_keyed(Some("pw"), None, Some(vec![host.clone()])).await;
    register("first-seen", TestCred::Password("pw".into()));
    let req = |confirmed: Option<String>| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": "first-seen",
            "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
            "confirmed_host_key": confirmed,
        }))
    };
    let (ack, why) = refused(req(None)).await;
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKeyUnknown), "{ack}");
    assert_eq!(ack["host_key_unknown"], true, "线上那一行要说是首见：{ack}");
    assert_eq!(ack["fingerprint"], fingerprint_of(&host), "{ack}");
    assert!(
        ack["expected_fingerprint"].is_null(),
        "首见不报期望那一枚：{ack}"
    );
    assert!(remembered(port).is_empty(), "没人确认的首见记进库了");

    let (ack, why) = refused(req(Some(fingerprint_of(&ed25519_key(52))))).await;
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKeyUnknown), "{ack}");
    assert!(remembered(port).is_empty(), "确认的不是这一枚却记下了");

    let (ack, ..) = open(
        req(Some(fingerprint_of(&host))),
        crate::uses::Control::none(),
    )
    .await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(
        remembered(port),
        vec![format!(
            "{} {}",
            crate::known_hosts::host_pattern("127.0.0.1", port),
            key_line(&host)
        )]
    );
}

/// ★ 经跳板：链上一台跳板是首见 ⇒ 拒、原因码「首见」（不说成「跳板断了」）、带回那台跳板的指纹；
/// 确认了那一枚再拨 ⇒ 那台跳板接下、记下，连到目标（目标记过）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_seen_jump_host_is_refused_until_confirmed() {
    let hop = ed25519_key(53);
    let (p_hop, _l, _s) = door_keyed(Some("h"), None, Some(vec![hop.clone()])).await;
    let (p_target, _) = door(Some("t"), None).await;
    register("fs-hop", TestCred::Password("h".into()));
    register("fs-target", TestCred::Password("t".into()));
    let req = |confirmed: Option<String>| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": p_target, "user": "u", "key_path": "fs-target",
            "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
            "jump": {"host": "127.0.0.1", "port": p_hop, "user": "u", "key_path": "fs-hop", "label": "甲"},
            "confirmed_host_key": confirmed,
        }))
    };
    let (ack, why) = refused(req(None)).await;
    assert_eq!(why, Some(cmd_wire::machine::Why::HostKeyUnknown), "{ack}");
    assert_eq!(ack["fingerprint"], fingerprint_of(&hop), "{ack}");
    assert!(remembered(p_hop).is_empty(), "没人确认的跳板记进库了");
    let (ack, ..) = open(
        req(Some(fingerprint_of(&hop))),
        crate::uses::Control::none(),
    )
    .await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(remembered(p_hop).len(), 1, "确认过的跳板没记下");
}

/// 赛跑里另拨的那一条用的那一份（[`StageSink::quiet`]）：阶段 · 原因码不进这一趟，进展照报到这一趟的那一头
/// （这一趟在等它：它一步一步在动，循环就不该把这一拨当成「没人回话」丢下）。
#[test]
fn the_quiet_sink_of_a_raced_dial_still_reports_progress() {
    let (live, mut steps) = StageSink::new(true).reporting();
    let quiet = live.quiet();
    quiet.step(crate::step::TCP);
    quiet.note_why(crate::Why::Timeout);
    quiet.emit(crate::stage::established());
    assert_eq!(steps.try_recv().ok(), Some(crate::step::TCP));
    assert_eq!(live.why(), None, "另拨那一条的原因码不进这一趟");
}

/// ★ 人确认过的首见那一把也是鉴权过了才记：鉴权被拒的那一趟握手照样过了核钥匙那一步，但那把钥匙不进信任库；
/// 对的密码再连一次 ⇒ 记下正好那一把、一笔。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_seen_key_is_remembered_only_after_login() {
    let host_key = ed25519_key(31);
    let (port, _l, _s) = door_keyed(Some("right"), None, Some(vec![host_key.clone()])).await;
    register("tofu-bad", TestCred::Password("wrong".into()));
    register("tofu-good", TestCred::Password("right".into()));
    let req = |key: &str| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u", "key_path": key,
            "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
            "confirmed_host_key": fingerprint_of(&host_key),
        }))
    };
    let (ack, why) = refused(req("tofu-bad")).await;
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(why, Some(cmd_wire::machine::Why::Auth), "{ack}");
    assert!(
        ack["fingerprint"].is_string(),
        "握手要先过核钥匙那一步：{ack}"
    );
    assert!(remembered(port).is_empty(), "鉴权没过的那一趟把钥匙记下了");
    let (ack, ..) = open(req("tofu-good"), crate::uses::Control::none()).await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(
        remembered(port),
        vec![format!(
            "{} {}",
            crate::known_hosts::host_pattern("127.0.0.1", port),
            key_line(&host_key)
        )]
    );
}

/// ★ 经跳板的另两条路：链上第二台跳板首见（在第一台的隧道里握手）· 目标首见（在跳板的隧道里握手）⇒ 都拒、原因码「首见」、带回那一台的指纹、不记；
/// 确认了那一枚 ⇒ 那一台接下、记下。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_seen_inside_a_tunnel_is_refused_until_confirmed() {
    let (p_outer, _) = door(Some("a"), None).await;
    let inner = ed25519_key(61);
    let (p_inner, _l, _s) = door_keyed(Some("b"), None, Some(vec![inner.clone()])).await;
    let (p_target, _) = door(Some("c"), None).await;
    register("tun-a", TestCred::Password("a".into()));
    register("tun-b", TestCred::Password("b".into()));
    register("tun-c", TestCred::Password("c".into()));
    let two_hops = |confirmed: Option<String>| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": p_target, "user": "u", "key_path": "tun-c",
            "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
            "jump": {
                "host": "127.0.0.1", "port": p_inner, "user": "u", "key_path": "tun-b", "label": "乙",
                "jump": {"host": "127.0.0.1", "port": p_outer, "user": "u", "key_path": "tun-a", "label": "甲"}
            },
            "confirmed_host_key": confirmed,
        }))
    };
    let (ack, why) = refused(two_hops(None)).await;
    assert_eq!(
        why,
        Some(cmd_wire::machine::Why::HostKeyUnknown),
        "第二台跳板首见：{ack}"
    );
    assert_eq!(ack["fingerprint"], fingerprint_of(&inner), "{ack}");
    assert!(remembered(p_inner).is_empty());
    let (ack, ..) = open(
        two_hops(Some(fingerprint_of(&inner))),
        crate::uses::Control::none(),
    )
    .await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(remembered(p_inner).len(), 1, "确认过的第二台跳板没记下");

    let target = ed25519_key(62);
    let (p_new, _l2, _s2) = door_keyed(Some("c"), None, Some(vec![target.clone()])).await;
    let via_jump = |confirmed: Option<String>| {
        request(serde_json::json!({
            "host": "127.0.0.1", "port": p_new, "user": "u", "key_path": "tun-c",
            "use": "capture", "command": "echo", "capture": {"max_bytes": 64},
            "jump": {"host": "127.0.0.1", "port": p_outer, "user": "u", "key_path": "tun-a", "label": "甲"},
            "confirmed_host_key": confirmed,
        }))
    };
    let (ack, why) = refused(via_jump(None)).await;
    assert_eq!(
        why,
        Some(cmd_wire::machine::Why::HostKeyUnknown),
        "经跳板的目标首见：{ack}"
    );
    assert_eq!(ack["fingerprint"], fingerprint_of(&target), "{ack}");
    assert!(remembered(p_new).is_empty());
    let (ack, ..) = open(
        via_jump(Some(fingerprint_of(&target))),
        crate::uses::Control::none(),
    )
    .await;
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(remembered(p_new).len(), 1, "确认过的目标没记下");
}

/// ★ 经跳板：人确认过的那一台跳板也是鉴权过了才记 —— 外一台记过；内一台首见、确认了这一枚、鉴权被拒 ⇒ 不记；目标没走到 ⇒ 不记。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_hop_is_remembered_only_after_its_own_login() {
    let inner = ed25519_key(42);
    let (p_outer, _) = door(Some("a"), None).await;
    let (p_inner, _l, _s) = door_keyed(Some("b"), None, Some(vec![inner.clone()])).await;
    let (p_target, _l2, _s2) = door_keyed(Some("c"), None, Some(vec![ed25519_key(43)])).await;
    register("rem-a", TestCred::Password("a".into()));
    register("rem-b-wrong", TestCred::Password("x".into()));
    register("rem-c", TestCred::Password("c".into()));
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": p_target, "user": "u", "key_path": "rem-c",
        "use": "capture", "command": "uname", "capture": {"max_bytes": 64},
        "jump": {
            "host": "127.0.0.1", "port": p_inner, "user": "u", "key_path": "rem-b-wrong", "label": "乙",
            "jump": {"host": "127.0.0.1", "port": p_outer, "user": "u", "key_path": "rem-a", "label": "甲"}
        },
        "confirmed_host_key": fingerprint_of(&inner),
    }));
    let (ack, why) = refused(req).await;
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(
        why,
        Some(cmd_wire::machine::Why::Jump),
        "内一台鉴权没过 ⇒ 跳板断了：{ack}"
    );
    assert_eq!(remembered(p_outer).len(), 1, "外一台那一行不该变");
    assert!(remembered(p_inner).is_empty(), "内一台鉴权没过却记下了");
    assert!(remembered(p_target).is_empty(), "目标没走到却记下了");
}

/// 画面那一形 stderr 写的：5000 字节，末行是 `tail-line`。
fn picture_stderr() -> Vec<u8> {
    let mut v = vec![b'x'; 5000 - "tail-line\n".len()];
    v.extend_from_slice(b"tail-line\n");
    v
}

/// ★ 画面用法（`picture`）：开成、exec 之后字节两向照到（那台先说一句，之后回显），收工时 `carry` 交回那台 stderr 的末尾
/// `STDERR_TAIL` 字节（超了只留末尾）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_carries_bytes_both_ways_and_hands_back_the_stderr_tail() {
    register("picture-pw", TestCred::Password("p".into()));
    let port = door_answering("p", Answer::Picture).await;
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "picture-pw",
        "use": "picture", "command": "ccm -- --screen-attach s1"
    }));
    let opened = crate::uses::open(&req, &StageSink::new(false), |_| {})
        .await
        .expect("开成");
    let (mut up_w, up_r) = tokio::io::duplex(64 * 1024);
    let (down_w, down_r) = tokio::io::duplex(64 * 1024);
    let carry = tokio::spawn(opened.carry(up_r, down_w));
    let mut rd = BufReader::new(down_r);
    assert_eq!(read_until(&mut rd, "RFB 003.008\n").await, "RFB 003.008\n");
    up_w.write_all(b"ping").await.unwrap();
    assert_eq!(
        read_until(&mut rd, "ping").await,
        "ping",
        "上行的字节到了那台、回显回来"
    );
    drop(up_w);
    let stderr = tokio::time::timeout(guard_core::wall::CEILING, carry)
        .await
        .expect("上行关了 carry 收工")
        .unwrap();
    let want = picture_stderr();
    assert_eq!(stderr.len(), crate::uses::STDERR_TAIL);
    assert_eq!(
        stderr,
        want[want.len() - crate::uses::STDERR_TAIL..].to_vec()
    );
}

/// ★ 端口转发（`run_forward`）：宿主绑好的本机口每接进一条，下行报一行 `{"accepted":n}`，那条经 direct-tcpip 到点名的口、
/// 两向搬字节；上行关了收工，本机口放掉。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_forward_carries_each_accepted_connection_both_ways_and_ends_with_the_uplink() {
    register("forward-pw", TestCred::Password("p".into()));
    let (port, log) = door(Some("p"), None).await;
    // 那台要开到的口：回环上一台回显的。
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target_port = target.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = target.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = s.split();
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = listener.local_addr().unwrap();
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "forward-pw",
        "use": "forward", "forward": { "remote_host": "127.0.0.1", "remote_port": target_port }
    }));
    let (up_w, up_r) = tokio::io::duplex(64 * 1024);
    let (mut down_w, down_r) = tokio::io::duplex(64 * 1024);
    let run = tokio::spawn(async move {
        let stages = StageSink::new(req.stages);
        crate::uses::run_forward(&req, listener, &stages, up_r, &mut down_w).await;
    });
    let mut rd = BufReader::new(down_r);
    let ack = loop {
        let v = line_of(&mut rd).await;
        if v.get("stage").is_none() {
            break v;
        }
    };
    assert!(ack.get("accepted").is_none(), "ack 之前就报了接进：{ack}");
    for n in 1..=2u64 {
        let mut c = tokio::net::TcpStream::connect(local).await.unwrap();
        assert_eq!(line_of(&mut rd).await, serde_json::json!({ "accepted": n }));
        let said = format!("ping-{n}");
        c.write_all(said.as_bytes()).await.unwrap();
        let mut back = vec![0u8; said.len()];
        tokio::time::timeout(guard_core::wall::CEILING, c.read_exact(&mut back))
            .await
            .expect("等回显超时")
            .unwrap();
        assert_eq!(back, said.as_bytes(), "第 {n} 条两向都到了");
    }
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|l| *l == format!("tcpip 127.0.0.1:{target_port}")),
        "隧道开到了点名的口：{:?}",
        log.lock().unwrap()
    );
    drop(up_w);
    tokio::time::timeout(guard_core::wall::CEILING, run)
        .await
        .expect("上行关了就收工")
        .unwrap();
    assert!(
        tokio::net::TcpStream::connect(local).await.is_err(),
        "收工之后本机口放掉了"
    );
}

/// ★ 拨号照用法给窗口：画面那一条 `PICTURE_WINDOW`，别的用法照 russh 默认。
#[test]
fn the_window_follows_the_use() {
    let default = russh::client::Config::default().window_size;
    assert_eq!(
        crate::connect::window_for(crate::Use::Picture),
        crate::connect::PICTURE_WINDOW
    );
    assert_eq!(crate::connect::PICTURE_WINDOW, 256 * 1024);
    for u in [
        crate::Use::Stream,
        crate::Use::Capture,
        crate::Use::Shell,
        crate::Use::Hold,
        crate::Use::Forward,
    ] {
        assert_eq!(crate::connect::window_for(u), default, "{u:?}");
    }
}

/// 契约错（这里：`capture()` 收到的请求不是 `use: capture`；拼那一份经 `ssh_dial::malformed_said`）⇒ 拨号失败那一句只有「请求格式不对」，
/// 英文诊断不上句子、进复制详情（`detail`），界面照抄句子、复制详情看得到缺的是什么。不拨号。
#[tokio::test]
async fn a_contract_error_keeps_its_diagnostic_out_of_the_sentence() {
    let req = request(serde_json::json!({
        "host": "127.0.0.1", "port": 1, "user": "u", "use": "stream", "command": "uname"
    }));
    let f = crate::uses::capture(&req).await.expect_err("用法不对该拒");
    assert_eq!(
        f.said,
        copy_core::copy_text("beContract.malformed.say", &[])
    );
    let detail = f.detail.unwrap_or_default();
    assert!(
        detail.contains("capture() needs use=capture"),
        "诊断没进复制详情：{detail}"
    );
}
