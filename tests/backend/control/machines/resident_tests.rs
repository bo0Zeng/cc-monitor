//! 常驻后端的起 · 找 · 接 · 停（`control/machines/resident.rs`）。
//! 守的要求：「远端常驻、本机远端同形」；`INVARIANTS §48.1`「门由内核给，没有钥匙」；台架不许占真家。

use super::*;

/// 子进程的环境：常驻开关 ＋ 宿主层那几格（中转口要交给它；`~/` 换成家目录），没有别的。
#[test]
fn the_child_env_is_the_switch_plus_the_hosted_slots() {
    let home = PathBuf::from("/h");
    let env = child_env(
        &home,
        &[
            ("CCM_RELAY_PORT", "8788".into()),
            (
                "CCM_BACKEND_STDERR_LOG",
                format!("~/{BACKEND_STDERR_LOG_REL}"),
            ),
        ],
    )
    .expect("家写得成字");
    assert_eq!(
        env,
        vec![
            (
                crate::platform::child_env::RESIDENT.to_string(),
                "1".to_string()
            ),
            ("CCM_RELAY_PORT".to_string(), "8788".to_string()),
            (
                "CCM_BACKEND_STDERR_LOG".to_string(),
                home.join(BACKEND_STDERR_LOG_REL).display().to_string()
            ),
        ]
    );
}

fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |k: &str| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| (*v).to_string())
    }
}

/// 〔台架防真家〕真值表：沙箱跑（标记 / HOME 挪了）× 门牌在不在真家（家 · 诊断文件）；查不到账号家目录 ⇒ 不判。
#[test]
fn the_sandbox_refusal_truth_table() {
    let acct = Path::new("/home/u");
    let real_dh = Path::new("/home/u/.cc-monitor");
    let box_dh = Path::new("/box/.cc-monitor");
    let refuses = |pairs: &[(&str, &str)], dh: &Path| {
        sandbox_refusal(&env_of(pairs), dh, Some(acct)).is_some()
    };
    let marked = (relay_route_core::SANDBOX_ENV, "1");
    // 沙箱跑 ＋ 真家 ⇒ 拒（两种「沙箱跑」各一格）。
    assert!(refuses(&[marked, ("HOME", "/home/u")], real_dh));
    assert!(refuses(&[("HOME", "/box")], real_dh));
    // 沙箱跑 ＋ 家在沙箱、诊断文件漏进真家 ⇒ 拒。
    assert!(refuses(
        &[
            ("HOME", "/box"),
            (
                crate::platform::child_env::STDERR_LOG,
                "/home/u/.cc-monitor/logs/backend/stderr.log"
            )
        ],
        box_dh
    ));
    // 沙箱跑 ＋ 全在沙箱 ⇒ 起。
    assert!(!refuses(&[marked, ("HOME", "/box")], box_dh));
    // 不是沙箱跑（没有标记、HOME 就是真家）⇒ 真家照起（那就是真的常驻后端）。
    assert!(!refuses(&[("HOME", "/home/u")], real_dh));
    // 标记不是 `1` ⇒ 不算标记。
    assert!(!refuses(
        &[(relay_route_core::SANDBOX_ENV, "0"), ("HOME", "/home/u")],
        real_dh
    ));
    // 查不到账号家目录 ⇒ 不判。
    assert_eq!(sandbox_refusal(&env_of(&[marked]), real_dh, None), None);
}

/// 中继断开的两种理由：没人在听（还没绑上 / 起来就退了）⇒ `absent`；别的 ⇒ `unreachable`。
#[test]
fn the_relay_says_absent_only_when_nobody_listens() {
    use std::io::ErrorKind as K;
    assert_eq!(relay_refusal(K::NotFound), cmd_wire::attach::REFUSE_ABSENT);
    assert_eq!(
        relay_refusal(K::ConnectionRefused),
        cmd_wire::attach::REFUSE_ABSENT
    );
    for k in [K::PermissionDenied, K::InvalidInput, K::Other] {
        assert_eq!(
            relay_refusal(k),
            cmd_wire::attach::REFUSE_UNREACHABLE,
            "{k:?}"
        );
    }
}

/// 套接字路径太长 ⇒ 不绑、说清（内核会截断成另一个路径）。锁也不留着。
/// 只在 Unix 上有这一格：Windows 的本人通道是命名管道，不是盘上文件，没有 `sun_path` 那个上限（`own_chan::BOUND_AS_FILE`）。
#[cfg(unix)]
#[tokio::test]
async fn a_socket_path_over_the_cap_is_refused_out_loud() {
    let base = test_home::scratch("long");
    let deep = base.join("d".repeat(SOCKET_PATH_MAX));
    std::fs::create_dir_all(&deep).unwrap();
    match claim(&crate::platform::fs::Own::issue_data_at(&deep)) {
        Claim::Failed(why) => assert!(why.contains(&SOCKET_PATH_MAX.to_string()), "{why}"),
        Claim::Listening(..) => panic!("超长路径也绑了"),
        Claim::Held => panic!("没人攥着锁却说有"),
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 远端常驻后端的诊断文件落 `~/.cc-monitor/logs/backend/stderr.log`（与本机同一层级），
/// 那几层目录由起它的那一步逐层建好（`stderr_log` 只建文件不建目录），每层只给本人。
#[test]
fn the_resident_log_lives_under_logs_backend_and_its_dirs_are_made() {
    assert_eq!(
        BACKEND_STDERR_LOG_REL,
        ".cc-monitor/logs/backend/stderr.log"
    );
    let home = test_home::scratch("logdir");
    log_dir_chain(&crate::platform::fs::Own::issue_at(&home)).expect("逐层建");
    for rel in [
        ".cc-monitor",
        ".cc-monitor/logs",
        ".cc-monitor/logs/backend",
    ] {
        let d = home.join(rel);
        assert!(d.is_dir(), "{rel} 没建出来");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&d).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "{rel} 不是只给本人");
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// T1 **宽限期 > 退出排空上限**：默认值与 `--grace` 的下限两格都比 `wire::drain::DRAIN_DEADLINE` 长。
/// 要求：「常驻后端自己收 SIGTERM 排空在飞写的上限（HX1）必须 < 宽限期（判据钉两者关系）」。
/// 等得比排空短 ⇒ 后端那句「哪几条没做完」永远被 SIGKILL 截断，而且不会报错。
#[test]
fn the_grace_period_outlasts_the_backend_drain_cap() {
    let drain_ms = crate::wire::drain::DRAIN_DEADLINE.as_millis();
    assert!(
        u128::from(STOP_GRACE_MS) > drain_ms,
        "默认宽限期 {STOP_GRACE_MS}ms 不比排空上限 {drain_ms}ms 长"
    );
    let drain_secs = crate::wire::drain::DRAIN_DEADLINE.as_secs();
    let args = |v: &str| vec!["--grace".to_string(), v.to_string()];
    assert_eq!(parse_grace(&[]), Ok(STOP_GRACE_MS));
    assert!(
        parse_grace(&args(&drain_secs.to_string())).is_err(),
        "等于排空上限的宽限期被收下了"
    );
    assert_eq!(
        parse_grace(&args(&(drain_secs + 1).to_string())),
        Ok(u32::try_from((drain_secs + 1) * 1000).unwrap())
    );
    for bad in ["", "x", "-5", "3601"] {
        assert!(parse_grace(&args(bad)).is_err(), "{bad:?}");
    }
    assert!(parse_grace(&["--grace".to_string()]).is_err(), "缺值");
}

/// 起一个 `sh`，`trap` 决定它怎么对 SIGTERM；装好 trap 才往 stdout 写一行（事件，不是睡）。
#[cfg(target_os = "linux")]
fn sh_child(script: &str) -> std::process::Child {
    use std::io::BufRead as _;
    let mut c = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("起 sh");
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("读就绪行");
    assert_eq!(line.trim(), "ready");
    c
}

/// 判据红了（panic）也收掉那个 `sh`（纪律 21）。
#[cfg(target_os = "linux")]
struct Reap(std::process::Child);

#[cfg(target_os = "linux")]
impl Drop for Reap {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// T2 **同机监督者三态，真进程 ＋ 真信号**：听话的（收 SIGTERM 就退）⇒ `graceful`；聋的（忽略 SIGTERM）⇒ 宽限期满强杀、
/// `killed`、它真没了（收尸后 `/proc` 里没有）；不在的 ⇒ 拿不到把手（`stop_listener` 答 `not_running`）。
/// 要求：「SIGTERM → 在本机按 pidfd 等到退出或宽限期到 → 到点 SIGKILL → 回结局」。
#[test]
#[cfg(target_os = "linux")]
fn the_one_shot_supervisor_stops_politely_then_by_force() {
    let stop = |pid: u32, grace_ms: u32, kill_wait_ms: u32| {
        let target = crate::platform::signal::stoppable(pid)
            .expect("拿把手")
            .expect("它在跑");
        finish(&target, pid, grace_ms, kill_wait_ms)
    };
    // 听话的。
    let mut c = Reap(sh_child(
        "trap 'exit 0' TERM; echo ready; while :; do sleep 0.05; done",
    ));
    let pid = c.0.id();
    assert_eq!(stop(pid, 5_000, 1_000), Ok(Stopped::Graceful(pid)));
    assert_eq!(
        c.0.wait().expect("wait").code(),
        Some(0),
        "它自己给的退出码"
    );
    // 聋的：宽限期 200ms 满 ⇒ 强杀。
    let mut c = Reap(sh_child(
        "trap '' TERM; echo ready; while :; do sleep 0.05; done",
    ));
    let pid = c.0.id();
    assert_eq!(stop(pid, 200, 2_000), Ok(Stopped::Killed(pid)));
    use std::os::unix::process::ExitStatusExt as _;
    assert_eq!(
        c.0.wait().expect("wait").signal(),
        Some(9),
        "应当是被强杀的"
    );
    assert!(
        !std::path::Path::new(&format!("/proc/{pid}")).exists(),
        "进程表里还有 {pid}"
    );
    // 已经不在的（刚收过尸的那个 pid）⇒ 拿不到把手。
    assert!(matches!(crate::platform::signal::stoppable(pid), Ok(None)));
    // 线上三个词。
    let words: Vec<&str> = [
        Stopped::Graceful(1),
        Stopped::Killed(1),
        Stopped::NotRunning,
    ]
    .iter()
    .map(|s| s.word())
    .collect();
    assert_eq!(words, ["graceful", "killed", "not_running"]);
    // 结局那一句在这里写（`--resident-stop` 那一行带着；壳与机器页照抄）：pid 照填，没在跑 ⇒ 不带 pid 那一句。
    assert_eq!(
        Stopped::Graceful(42).said(),
        copy_text("backend.stopSaid.graceful", &[("pid", "42")])
    );
    assert_eq!(
        Stopped::Killed(7).said(),
        copy_text("backend.stopSaid.killed", &[("pid", "7")])
    );
    assert_eq!(
        Stopped::NotRunning.said(),
        copy_text("backend.stopSaid.notRunning", &[])
    );
}

/// `--resident-stop` 打出的那一行（壳照它读）：三个词 · pid · 那一句都在，壳不替那台补字。
#[test]
fn the_stop_line_carries_the_word_the_pid_and_the_sentence() {
    for end in [
        Stopped::Graceful(42),
        Stopped::Killed(7),
        Stopped::NotRunning,
    ] {
        let v: serde_json::Value = serde_json::from_str(&stop_line(end)).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"stopped": end.word(), "pid": end.pid(), "said": end.said()}),
            "{end:?}"
        );
    }
}

/// 扮一个在听的常驻后端：另一个进程绑 `<家>/run/backend.sock`，每条连接先给一行 hello（带 `build`）再关；收 SIGTERM 就退。
#[cfg(target_os = "linux")]
fn fake_resident(dh: &Path, build: &str) -> Reap {
    use std::io::BufRead as _;
    let run = relay_route_core::listen_dir_for(dh);
    std::fs::create_dir_all(&run).unwrap();
    test_home::set_dir_mode(&run, 0o700);
    let mut c = std::process::Command::new("python3")
        .args([
            "-c",
            "import socket,sys,signal,json\n\
             signal.signal(signal.SIGTERM, lambda *a: sys.exit(0))\n\
             s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1]); s.listen()\n\
             print('ready', flush=True)\n\
             while True:\n    c,_=s.accept(); c.sendall((json.dumps({'type':'hello','build_id':sys.argv[2]})+'\\n').encode()); c.close()\n",
        ])
        .arg(relay_route_core::listen_socket_for(dh))
        .arg(build)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("起扮常驻的那个进程");
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), "ready");
    Reap(c)
}

/// 停按套接字认人：停的是**此刻真在听**的那一位（内核报的对端 pid），不是盘上记录指着的那个 ——
/// 陈旧的「谁在听」记录指着一个 pid 被复用、程序路径也对得上的进程，它照样活着。
#[test]
#[cfg(target_os = "linux")]
fn stopping_asks_the_socket_not_a_recorded_pid() {
    let dh = test_home::scratch("peerstop");
    let mut listening = fake_resident(&dh, "p9a-old");
    let decoy = Reap(sh_child(
        "trap 'exit 0' TERM; echo ready; while :; do sleep 0.05; done",
    ));
    let dpid = decoy.0.id();
    let exe = std::fs::read_link(format!("/proc/{dpid}/exe"))
        .expect("exe")
        .display()
        .to_string();
    std::fs::write(
        relay_route_core::listen_dir_for(&dh).join("backend.pid"),
        format!("{dpid}\n{exe}\n"),
    )
    .unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&dh);
    let lpid = listening.0.id();
    assert_eq!(stop_owner(&own, 5_000), Ok(Stopped::Graceful(lpid)));
    let mut decoy = decoy;
    assert!(
        matches!(decoy.0.try_wait(), Ok(None)),
        "停到了记录指着的那个进程"
    );
    let _ = listening.0.wait();
    // 没人在听 ⇒ 没东西要停。
    assert_eq!(stop_owner(&own, 200), Ok(Stopped::NotRunning));
    let _ = std::fs::remove_dir_all(&dh);
}

/// 「只升不降」在执行换的那一处判：在听的那一位不比这一版旧（同版 · 更新）⇒ 不停它、照实说没换；比这一版旧 ⇒ 停掉。
#[test]
#[cfg(target_os = "linux")]
fn replacing_never_downgrades_the_one_that_listens() {
    let mine = "p9b-mine";
    for (theirs, kept) in [
        ("p9c-newer", true),
        ("p9b-mine", true),
        ("p9a-older", false),
    ] {
        let dh = test_home::scratch("swap");
        let mut listening = fake_resident(&dh, theirs);
        let own = crate::platform::fs::Own::issue_data_at(&dh);
        let got = swap_out(&own, mine, 5_000).expect("换");
        let lpid = listening.0.id();
        if kept {
            assert_eq!(got, Swap::Kept(lpid), "{theirs}：不该停");
            assert!(
                matches!(listening.0.try_wait(), Ok(None)),
                "{theirs}：被停了"
            );
        } else {
            assert_eq!(got, Swap::Cleared(Stopped::Graceful(lpid)), "{theirs}");
            let _ = listening.0.wait();
        }
        drop(listening);
        let _ = std::fs::remove_dir_all(&dh);
    }
}

/// 扮常驻的那一侧（同进程，绑 `<家>/run/backend.sock`）：收一条连接，先给 hello，读 attach 行、回「接上了」，
/// 读一条请求交给 `answer`（它交回要写回去的几行）。交回读到的 attach 行与请求。
#[cfg(unix)]
async fn one_resident(
    dh: &Path,
    answer: impl FnOnce(&serde_json::Value) -> Vec<String> + Send + 'static,
) -> tokio::task::JoinHandle<(serde_json::Value, serde_json::Value)> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let run = relay_route_core::listen_dir_for(dh);
    std::fs::create_dir_all(&run).unwrap();
    test_home::set_dir_mode(&run, 0o700);
    let l = own_chan::bind(&relay_route_core::listen_socket_for(dh)).expect("绑");
    tokio::spawn(async move {
        let own_chan::Accepted::Ours(s) = l.accept().await.expect("收") else {
            panic!("不是本人")
        };
        let (rd, mut wr) = tokio::io::split(s);
        let mut rd = tokio::io::BufReader::new(rd).lines();
        wr.write_all(b"{\"kind\":\"hello\",\"build_id\":\"x\"}\n")
            .await
            .unwrap();
        let attach: serde_json::Value =
            serde_json::from_str(&rd.next_line().await.unwrap().unwrap()).unwrap();
        wr.write_all(b"{\"attach\":\"ok\"}\n").await.unwrap();
        let req: serde_json::Value =
            serde_json::from_str(&rd.next_line().await.unwrap().unwrap()).unwrap();
        for line in answer(&req) {
            wr.write_all(format!("{line}\n").as_bytes()).await.unwrap();
        }
        // 留着连接不关（期限那一条要「一直不回」）。
        let _ = rd.next_line().await;
        (attach, req)
    })
}

fn asked(cmd: &str) -> crate::wire::listen::ResidentCall {
    crate::wire::listen::ResidentCall {
        cmd: cmd.into(),
        args: serde_json::json!({"held": "h1"}),
    }
}

/// ★ `--resident-call` 问的是这台的常驻：握手时在看名单交空的（只问不看）、请求带着命令 · 入参 · 期限 · 时区，
/// 别的帧（推送 · 别人的应答）略过，只认自己那一条；答成 ⇒ 回包原样。
#[tokio::test]
#[cfg(unix)]
async fn a_resident_call_asks_the_one_that_listens() {
    let dh = test_home::scratch("call-ok");
    let peer = one_resident(&dh, |req| {
        vec![
            r#"{"kind":"changed","topic":"machines"}"#.into(),
            r#"{"kind":"reply","id":"someone-else","ok":true,"data":{"no":1}}"#.into(),
            format!(
                r#"{{"kind":"reply","id":{},"ok":true,"data":{{"got":1}}}}"#,
                req["id"]
            ),
        ]
    })
    .await;
    let tz = crate::common::time::Tz::of(Some("Asia/Shanghai"));
    let got = call_at(
        &dh,
        &asked("history-listing"),
        Some(9_000),
        &tz,
        Deadline::secs(5),
        false,
    )
    .await
    .expect("答成");
    assert_eq!(got, serde_json::json!({"got": 1}));
    peer.abort();
    let _ = std::fs::remove_dir_all(&dh);
}

/// ★ 请求那一行带着发起方的期限与看的那一台的时区（那台按它写「几点」、按它收紧自己的期限）；没有回包的命令 ⇒ `{}`（同 CLI 面）。
#[tokio::test]
#[cfg(unix)]
async fn a_resident_call_carries_the_askers_deadline_and_zone() {
    let dh = test_home::scratch("call-shape");
    let peer = one_resident(&dh, |req| {
        vec![format!(
            r#"{{"kind":"reply","id":{},"ok":true}}"#,
            req["id"]
        )]
    })
    .await;
    let tz = crate::common::time::Tz::of(Some("Asia/Shanghai"));
    let got = call_at(
        &dh,
        &asked("history-listing"),
        Some(9_000),
        &tz,
        Deadline::secs(5),
        false,
    )
    .await
    .expect("答成");
    assert_eq!(got, serde_json::json!({}));
    let (_, req) = peer.await.expect("扮常驻的那一侧");
    assert_eq!(req["within_ms"], 9_000, "{req}");
    assert_eq!(req["tz"], "Asia/Shanghai", "{req}");
    let _ = std::fs::remove_dir_all(&dh);
}

/// ★ `--resident-call`（只有别的后端经 ssh 跑它）开的那条连接在 attach 行上置 `via_attach: true` ⇒ 那台照它拒只收本端的命令；
/// 这台家里的进程（`Here::open` · `groups_via_resident`）问自己的常驻不置。
#[tokio::test]
#[cfg(unix)]
async fn the_resident_call_marks_its_attach_line_and_home_processes_do_not() {
    let reply = |req: &serde_json::Value| {
        vec![format!(
            r#"{{"kind":"reply","id":{},"ok":true}}"#,
            req["id"]
        )]
    };
    let tz = crate::common::time::Tz::default();
    let dh = test_home::scratch("call-mark");
    let peer = one_resident(&dh, reply).await;
    let got = call_while(
        &dh,
        &asked("machines-set"),
        Some(9_000),
        &tz,
        Deadline::secs(5),
        std::future::pending(),
    )
    .await;
    assert!(matches!(got, Some(Ok(_))), "{got:?}");
    let (attach, _) = peer.await.expect("扮常驻的那一侧");
    assert_eq!(attach["via_attach"], true, "{attach}");
    let _ = std::fs::remove_dir_all(&dh);
    let dh = test_home::scratch("call-home");
    let peer = one_resident(&dh, reply).await;
    let mut here = Here::open(&dh).await.expect("接上");
    here.send(&serde_json::json!({"id": "x", "cmd": "ping"}))
        .await
        .expect("发");
    here.reply("x").await.expect("答");
    drop(here);
    let (attach, _) = peer.await.expect("扮常驻的那一侧");
    assert!(attach.get("via_attach").is_none(), "{attach}");
    let _ = std::fs::remove_dir_all(&dh);
}

/// ★ 常驻答了失败 ⇒ 码 · 那一句 · 复制详情原样交回（不压成一个码）；没人在听 ⇒ `resident_absent`（不起冷进程顶上）；
/// 到期限常驻还没回 ⇒ `timed_out`。
#[tokio::test]
#[cfg(unix)]
async fn a_resident_call_says_what_the_resident_said_or_that_nobody_listens() {
    let tz = crate::common::time::Tz::default();
    let dh = test_home::scratch("call-fail");
    let peer = one_resident(&dh, |req| {
        assert_eq!(req["cmd"], "history-listing");
        assert_eq!(req["args"], serde_json::json!({"held": "h1"}));
        assert_eq!(req["within_ms"], 9_000);
        vec![format!(
            r#"{{"kind":"reply","id":{},"ok":false,"code":"bad_args","said":"那一句","detail":"detail-1"}}"#,
            req["id"]
        )]
    })
    .await;
    let f = call_at(
        &dh,
        &asked("history-listing"),
        Some(9_000),
        &tz,
        Deadline::secs(5),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(
        (f.code.as_str(), f.said.as_str(), f.detail.as_str()),
        ("bad_args", "那一句", "detail-1")
    );
    let (attach, _) = peer.await.expect("扮常驻的那一侧");
    assert_eq!(attach["attach"], true);
    assert_eq!(
        attach["watch"],
        serde_json::json!([]),
        "只问不看：在看名单得是空的，不然那台照全发：{attach}"
    );
    let _ = std::fs::remove_dir_all(&dh);

    let nobody = test_home::scratch("call-absent");
    let f = call_at(
        &nobody,
        &asked("history-listing"),
        None,
        &tz,
        Deadline::secs(5),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(f.code, crate::wire::listen::CALL_ABSENT, "{}", f.said);
    assert!(
        !relay_route_core::listen_socket_for(&nobody).exists(),
        "没人在听却起了一个"
    );
    let _ = std::fs::remove_dir_all(&nobody);

    let mute = test_home::scratch("call-mute");
    let peer = one_resident(&mute, |_| Vec::new()).await;
    let f = call_at(
        &mute,
        &asked("history-listing"),
        None,
        &tz,
        Deadline::millis(300),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(f.code, crate::wire::listen::CALL_TIMED_OUT, "{}", f.said);
    peer.abort();
    let _ = std::fs::remove_dir_all(&mute);
}

/// ★ 等多久只归发起方：`--within-ms` 不给 · 给的不是正整数 ⇒ `bad_args`（说缺的是哪一格），后端不自己定一个；给了 ⇒ 照它等、原样往常驻带。
#[test]
fn a_resident_call_waits_only_as_long_as_the_asker_said() {
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for bad in [
        args(&["--stdin-line"]),
        args(&["--stdin-line", "--within-ms", "0"]),
        args(&["--within-ms", "x"]),
    ] {
        let e = deadline_of(&bad).unwrap_err();
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad:?}");
        assert!(
            e.raw.as_deref().unwrap_or_default().contains("--within-ms"),
            "原话里没说缺的是哪一格：{e:?}"
        );
    }
    let (ms, total) = deadline_of(&args(&["--stdin-line", "--within-ms", "45000"])).unwrap();
    assert_eq!(ms, 45_000);
    assert_eq!(total, Deadline::millis(45_000), "没照发起方给的等");
}

/// 家名里有非 UTF-8 的字节（替身家）⇒ 带 `~` 的那一格照实拒（不有损拼成另一个文件交下去）；不带 `~` 的照交。
#[cfg(unix)]
#[test]
fn a_non_utf8_home_is_refused_for_the_tilde_slots_only() {
    use std::os::unix::ffi::OsStrExt as _;
    let home = Path::new(std::ffi::OsStr::from_bytes(b"/h\xffome"));
    let log = format!("~/{BACKEND_STDERR_LOG_REL}");
    assert_eq!(
        child_env(home, &[("CCM_BACKEND_STDERR_LOG", log.clone())]),
        Err(crate::platform::paths::expand_tilde_text(&log, Some(home)).unwrap_err())
    );
    assert!(child_env(home, &[("CCM_RELAY_PORT", "8788".into())]).is_ok());
}

/// 小中继认参数只认正好两个词 `-- --resident-attach`：多跟一个词 · 少了打头的 `--` 都不认（不进小中继）。
#[test]
fn the_relay_takes_exactly_its_two_words() {
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    let exact = words(&["--", relay_route_core::RESIDENT_ATTACH]);
    assert_eq!(attach_args(&exact), Some(&exact[1..]));
    for wrong in [
        words(&["--", relay_route_core::RESIDENT_ATTACH, "extra"]),
        words(&["--", relay_route_core::RESIDENT_ATTACH, "--tz", "UTC"]),
        words(&[relay_route_core::RESIDENT_ATTACH]),
        words(&["--"]),
    ] {
        assert_eq!(attach_args(&wrong), None, "{wrong:?}");
    }
}

/// 托管进程那几形（小中继 · 托管的服务 · 屏进程）起来先做的那一步（空页当场还）只在总入口 `stream::entry::hosted` 做一次：
/// 认出托管那一形的那一臂先调、再交它跑；各形自己的入口不再各调一次。这一步没有可观测的输出，照产品代码钉。
#[test]
fn the_hosted_forms_return_freed_pages_once_at_the_common_entry() {
    fn body_of(src: &str, head: &str) -> String {
        let at = src.find(head).unwrap_or_else(|| panic!("找得到 {head}"));
        let body = &src[at..];
        body[..body.find("\n}\n").expect("函数有收尾")].to_string()
    }
    const FREED: &str = "return_freed_pages_at_once()";
    let entry =
        guard_core::production_code(include_str!("../../../../src/backend/stream/entry.rs"));
    let hosted = body_of(&entry, "pub fn hosted(");
    let arm = &hosted[hosted.find("Form::Hosted").expect("有托管那一臂")..];
    let freed = arm.find(FREED);
    let ran = arm.find("Some(run(");
    assert!(
        matches!((freed, ran), (Some(f), Some(r)) if f < r),
        "`entry::hosted` 没在交托管那一形跑之前调 `{FREED}`：{hosted}"
    );
    for (src, head) in [
        (
            guard_core::production_code(include_str!(
                "../../../../src/backend/control/machines/resident.rs"
            )),
            "pub fn attach_hosted(",
        ),
        (
            guard_core::production_code(include_str!(
                "../../../../src/backend/host/managed/run.rs"
            )),
            "pub fn process(",
        ),
        (
            guard_core::production_code(include_str!("../../../../src/backend/screens/run.rs")),
            "pub fn process(",
        ),
    ] {
        let body = body_of(&src, head);
        assert!(
            !body.contains(FREED),
            "{head} 还自己调 `{FREED}`（总入口已调过一次）：{body}"
        );
    }
}

/// 小中继改写第一行：attach 行置上 `via_attach: true`（没带的 · 带 `false` 的都成 `true`，别的格原样、解得开）；
/// 流那一行 · 不是 JSON 的 · 不是对象的原样过（流那一行不认多出来的格，加了就开不成）。
#[test]
fn the_relay_marks_the_attach_line_and_passes_everything_else() {
    let marked = |s: &str| -> serde_json::Value {
        serde_json::from_slice(&mark_via_attach(s.as_bytes())).expect("改写后还是 JSON")
    };
    for line in [
        r#"{"attach":true}"#,
        r#"{"attach":true,"via_attach":false}"#,
        r#"{"attach":true,"via_attach":true}"#,
    ] {
        assert_eq!(
            marked(line)["via_attach"],
            serde_json::json!(true),
            "{line}"
        );
    }
    let full = marked(r#"{"attach":true,"tz":"Asia/Shanghai","deflate":true,"watch":["a"]}"#);
    let parsed: cmd_wire::attach::AttachLine =
        serde_json::from_value(full).expect("改写后的 attach 行还解得开");
    assert!(parsed.via_attach && parsed.deflate);
    assert_eq!(parsed.tz.as_deref(), Some("Asia/Shanghai"));
    for same in [
        r#"{"flow":true,"origin":"<local>","op":"x"}"#,
        "not json",
        "[1,2]",
        "",
    ] {
        assert_eq!(mark_via_attach(same.as_bytes()), same.as_bytes(), "{same}");
    }
}

/// 问常驻那一条连接读 attach 回话用它自己的小上限（`ATTACH_REPLY_CAP`），不借常驻读 attach 行那一个：
/// 回话那一行超过它 ⇒ 接不上（`Broken`）；短的照接。
#[tokio::test]
#[cfg(unix)]
async fn the_attach_reply_is_read_under_its_own_small_cap() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let long = usize::try_from(ATTACH_REPLY_CAP.bytes).unwrap();
    for (name, pad, ok) in [("ack-long", long, false), ("ack-short", 16, true)] {
        let dh = test_home::scratch(name);
        let run = relay_route_core::listen_dir_for(&dh);
        std::fs::create_dir_all(&run).unwrap();
        test_home::set_dir_mode(&run, 0o700);
        let l = own_chan::bind(&relay_route_core::listen_socket_for(&dh)).expect("绑");
        let peer = tokio::spawn(async move {
            let own_chan::Accepted::Ours(s) = l.accept().await.expect("收") else {
                panic!("不是本人")
            };
            let (rd, mut wr) = tokio::io::split(s);
            let mut rd = tokio::io::BufReader::new(rd).lines();
            wr.write_all(b"{\"kind\":\"hello\",\"build_id\":\"x\"}\n")
                .await
                .unwrap();
            let _attach = rd.next_line().await;
            let ack = format!("{{\"attach\":\"ok\",\"pad\":\"{}\"}}\n", "x".repeat(pad));
            wr.write_all(ack.as_bytes()).await.unwrap();
            let _ = rd.next_line().await;
        });
        let got = Here::open(&dh).await;
        assert_eq!(got.is_ok(), ok, "{name}");
        if !ok {
            assert!(matches!(got, Err(Unreached::Broken)), "{name}");
        }
        peer.abort();
        let _ = std::fs::remove_dir_all(&dh);
    }
}

/// 扮一位常驻（同进程，绑 `<家>/run/backend.sock`），接 `conns` 条连接：每条先给 hello、读 attach 行；
/// `old` ⇒ 认不得 `via_attach` 那一格（早于它的那一版）：带它的拒成 `malformed-attach` 再关，不带的回「接上了」再回一行 `pong`。
/// 交回每条连接读到的 attach 行。
#[cfg(unix)]
async fn resident_of_age(
    dh: &Path,
    old: bool,
    conns: usize,
) -> tokio::task::JoinHandle<Vec<serde_json::Value>> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let run = relay_route_core::listen_dir_for(dh);
    std::fs::create_dir_all(&run).unwrap();
    test_home::set_dir_mode(&run, 0o700);
    let l = own_chan::bind(&relay_route_core::listen_socket_for(dh)).expect("绑");
    tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..conns {
            let own_chan::Accepted::Ours(s) = l.accept().await.expect("收") else {
                panic!("不是本人")
            };
            let (rd, mut wr) = tokio::io::split(s);
            let mut rd = tokio::io::BufReader::new(rd).lines();
            wr.write_all(b"{\"kind\":\"hello\",\"build_id\":\"x\"}\n")
                .await
                .unwrap();
            let line: serde_json::Value =
                serde_json::from_str(&rd.next_line().await.unwrap().unwrap()).unwrap();
            let marked = line.get("via_attach").is_some();
            seen.push(line);
            if old && marked {
                wr.write_all(b"{\"attach\":\"refused\",\"reason\":\"malformed-attach\"}\n")
                    .await
                    .unwrap();
                continue;
            }
            wr.write_all(b"{\"attach\":\"ok\"}\npong\n").await.unwrap();
        }
        seen
    })
}

/// 小中继跑一趟：客户端交一行 attach 行就关上行，收下行到断开。交回客户端收到的那几行。
#[cfg(unix)]
async fn relay_once(dh: &Path) -> Vec<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut client_out, relay_out) = tokio::io::duplex(64 * 1024);
    let (mut client_in, relay_in) = tokio::io::duplex(64 * 1024);
    client_in.write_all(b"{\"attach\":true}\n").await.unwrap();
    let dh = dh.to_path_buf();
    let run = tokio::spawn(async move { relay(&dh, relay_in, relay_out).await });
    let mut got = String::new();
    client_out.read_to_string(&mut got).await.unwrap();
    drop(client_in);
    assert_eq!(run.await.unwrap(), 0);
    got.lines().map(str::to_string).collect()
}

/// 新常驻：小中继交的那一行带记号，一条连接，hello · 回话 · 流原样交下去。
#[tokio::test]
#[cfg(unix)]
async fn the_relay_marks_once_for_a_resident_that_knows_the_mark() {
    let dh = test_home::scratch("relay-new");
    let peer = resident_of_age(&dh, false, 1).await;
    let got = relay_once(&dh).await;
    assert_eq!(got[0], r#"{"kind":"hello","build_id":"x"}"#);
    assert_eq!(got[1..], [r#"{"attach":"ok"}"#.to_string(), "pong".into()]);
    let seen = peer.await.unwrap();
    assert_eq!(seen[0]["via_attach"], serde_json::json!(true));
    let _ = std::fs::remove_dir_all(&dh);
}

/// 旧常驻（认不得记号那一格）：小中继重连一次、交客户端原样那一行，照常接上——客户端只收一份 hello、收到「接上了」，
/// 那台的新旧照原约定走「要更新」那条路，不整条断成「后端旧了」。
#[tokio::test]
#[cfg(unix)]
async fn the_relay_falls_back_to_the_plain_line_for_a_resident_older_than_the_mark() {
    let dh = test_home::scratch("relay-old");
    let peer = resident_of_age(&dh, true, 2).await;
    let got = relay_once(&dh).await;
    assert_eq!(
        got,
        [
            r#"{"kind":"hello","build_id":"x"}"#.to_string(),
            r#"{"attach":"ok"}"#.into(),
            "pong".into()
        ]
    );
    let seen = peer.await.unwrap();
    assert_eq!(seen[0]["via_attach"], serde_json::json!(true));
    assert_eq!(seen[1], serde_json::json!({"attach": true}));
    let _ = std::fs::remove_dir_all(&dh);
}

/// 扮一个卡住的常驻后端：另一个进程绑 `<家>/run/backend.sock`，收连接、攥着不放，一个字节都不写（不写 hello）；收 SIGTERM 就退。
#[cfg(target_os = "linux")]
fn mute_resident(dh: &Path) -> Reap {
    use std::io::BufRead as _;
    let run = relay_route_core::listen_dir_for(dh);
    std::fs::create_dir_all(&run).unwrap();
    test_home::set_dir_mode(&run, 0o700);
    let mut c = std::process::Command::new("python3")
        .args([
            "-c",
            "import socket,sys,signal\n\
             signal.signal(signal.SIGTERM, lambda *a: sys.exit(0))\n\
             s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1]); s.listen()\n\
             print('ready', flush=True)\n\
             held=[]\n\
             while True:\n    c,_=s.accept(); held.append(c)\n",
        ])
        .arg(relay_route_core::listen_socket_for(dh))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("起扮常驻的那个进程");
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), "ready");
    Reap(c)
}

/// 常驻卡住、不写 hello：停它只认套接字报的 pid，停得掉（`graceful`、带它的 pid），不因读不到 hello 拒成 `stop_failed`。
#[test]
#[cfg(target_os = "linux")]
fn a_resident_that_never_says_hello_is_still_stopped() {
    let dh = test_home::scratch("mute-stop");
    let mut listening = mute_resident(&dh);
    let own = crate::platform::fs::Own::issue_data_at(&dh);
    let lpid = listening.0.id();
    assert_eq!(stop_owner(&own, 5_000), Ok(Stopped::Graceful(lpid)));
    let _ = listening.0.wait();
    let _ = std::fs::remove_dir_all(&dh);
}

/// 换常驻时那一位读不出 hello（到了注入的 1 秒期限）⇒ 当它说不出自己是哪一版、照旧版停掉（`graceful`），不拒成 `replace_failed`。
#[test]
#[cfg(target_os = "linux")]
fn replacing_takes_a_resident_that_never_says_hello_for_older() {
    let dh = test_home::scratch("mute-swap");
    let mut listening = mute_resident(&dh);
    let own = crate::platform::fs::Own::issue_data_at(&dh);
    let lpid = listening.0.id();
    assert_eq!(
        swap_out_waiting(&own, "p9b-mine", 5_000, 1),
        Ok(Swap::Cleared(Stopped::Graceful(lpid)))
    );
    let _ = listening.0.wait();
    let _ = std::fs::remove_dir_all(&dh);
}

/// 绑上 `<家>/run/backend.sock`、一条连接都不收（连得上，一个字节都不回）：交回监听，活着套接字就在。
#[cfg(unix)]
fn silent_socket(dh: &Path) -> own_chan::Listener {
    let run = relay_route_core::listen_dir_for(dh);
    std::fs::create_dir_all(&run).unwrap();
    test_home::set_dir_mode(&run, 0o700);
    own_chan::bind(&relay_route_core::listen_socket_for(dh)).expect("绑")
}

/// 三个 `OPEN_WITHIN`：判「没在期限里回」用的外沿（暂停的钟，不是墙钟）。
#[cfg(unix)]
fn past_open_within() -> std::time::Duration {
    std::time::Duration::from_secs(3 * OPEN_WITHIN_SECS)
}

/// 这台家里的进程（答题钩子）接常驻有期限：常驻连得上却不写 hello ⇒ `Here::open` 到 `OPEN_WITHIN` 回 `Broken`，不一直挂着。
#[tokio::test(start_paused = true)]
#[cfg(unix)]
async fn the_home_side_open_gives_up_on_a_resident_that_never_says_hello() {
    let dh = test_home::scratch("mute-open");
    let _l = silent_socket(&dh);
    let got = tokio::time::timeout(past_open_within(), Here::open(&dh)).await;
    assert!(
        matches!(got, Ok(Err(Unreached::Broken))),
        "到点该回 Broken：{:?}",
        got.as_ref().map(|r| r.as_ref().err())
    );
    let _ = std::fs::remove_dir_all(&dh);
}

/// `--resident-call` 走的 `open_as` 不套这一道（期限归发起方 `call_at`）：同一个不回话的套接字，走过三个 `OPEN_WITHIN` 仍没回。
#[tokio::test(start_paused = true)]
#[cfg(unix)]
async fn the_resident_call_handshake_waits_only_for_the_askers_deadline() {
    let dh = test_home::scratch("mute-open-as");
    let _l = silent_socket(&dh);
    let got = tokio::time::timeout(past_open_within(), Here::open_as(&dh, true)).await;
    assert!(got.is_err(), "open_as 自己给了期限");
    let _ = std::fs::remove_dir_all(&dh);
}

/// 握完手之后挂着等人答不设期限：常驻迟迟不答 ⇒ `reply` 走过三个 `OPEN_WITHIN` 仍挂着。
#[tokio::test(start_paused = true)]
#[cfg(unix)]
async fn waiting_for_the_human_after_the_handshake_has_no_deadline() {
    let dh = test_home::scratch("slow-reply");
    let peer = one_resident(&dh, |_| Vec::new()).await;
    let mut here = Here::open_as(&dh, false).await.expect("握手");
    here.send(&serde_json::json!({"id": "q", "cmd": "needs-ask", "args": {}}))
        .await
        .expect("发");
    let got = tokio::time::timeout(past_open_within(), here.reply("q")).await;
    assert!(got.is_err(), "握完手之后不该有期限");
    peer.abort();
    let _ = std::fs::remove_dir_all(&dh);
}

/// 沙箱拒真家认的「真家」经后端推数据目录的那一口（`platform::paths::data_home_in`，它再交共用的那一处拼）：
/// `resident.rs` 生产段没有 `".cc-monitor` 字面量、恰好一处调那一口。正控：同一把尺子认得出合成语料里的那一形。
#[test]
fn the_real_home_is_spelled_by_the_shared_rule_only() {
    let lit = format!("\"{}", ".cc-monitor");
    let prod = guard_core::production_code(include_str!(
        "../../../../src/backend/control/machines/resident.rs"
    ));
    assert!(!prod.contains(&lit), "resident.rs 生产段自己拼了家目录名");
    guard_core::find_pinned(&prod, "crate::platform::paths::data_home_in(")
        .expect("沙箱拒真家认的真家不是恰好一处经后端推数据目录的那一口");
    let planted = format!("fn f(h: &Path) {{ let _ = h.join({lit}\"); }}\n");
    assert!(guard_core::production_code(&planted).contains(&lit));
}
