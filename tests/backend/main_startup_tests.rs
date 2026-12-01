//! 进程起来那一下（`stream/entry.rs::run`）：拨号层自己读这一端的机器表（`dial::machines_now`，起来时不用谁先装一份读法）；
//! 常驻起来那一段也钉在这里。

const ENTRY: &str = include_str!("../../src/backend/stream/entry.rs");

/// 家里放一份机器表、什么都不装 ⇒ 拨号层照它读到那一台（各台的常驻流 · 问那台 · 传输 · 部署都按名字查它）。
#[test]
fn the_machine_table_is_read_without_anything_installed() {
    let home = crate::platform::paths::home_dir().expect("测试档的家（沙箱）");
    let file = home.join(relay_route_core::MACHINES_REL);
    std::fs::create_dir_all(file.parent().expect("机器表在一个目录里")).unwrap();
    std::fs::write(
        &file,
        r#"{"version": 1, "hosts": [{"label": "startup-probe", "host": "probe.lan", "user": "pi"}]}"#,
    )
    .unwrap();
    let names: Vec<String> = crate::dial::machines_now()
        .iter()
        .map(|h| h.name().to_string())
        .collect();
    let _ = std::fs::remove_file(&file);
    assert_eq!(names, vec!["startup-probe".to_string()]);
}

/// 常驻那一位起来那一段（占着监听口那一支开头 → 各台常驻流起来那一步）：只经 `registry::start_all` 跑开着的插件登的 `start`（进程内的调函数，独立进程的发一帧 `start`），
/// 入口自己不在这里调换形或别的后台事（落盘文件的旧版经声明上挂的升级步读，`common/own_state.rs`）。
/// 起来时要写回一次的（轮换账本 `rotation-upgrade`）是那个插件登在 `Feature.start` 里的一样：归它的主人，开关管得住它，所以算在那一圈里。
#[test]
fn the_resident_startup_runs_only_the_registered_starts() {
    let arm = ENTRY
        .find("Some((listener, held)) => {")
        .expect("找不到占着监听口那一支 —— 本条要跟着改");
    let feeds = arm
        + ENTRY[arm..]
            .find("control::feeds::start(")
            .expect("那一支里找不到各台常驻流起来那一步 —— 本条要跟着改");
    let calls: Vec<&str> = ENTRY[arm..feeds]
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .collect();
    let starts = ["inbound::registry::start_all(&own);"];
    assert_eq!(calls, starts, "常驻起来那一段只许有照名单跑 `start` 那一圈");
}

/// ★ 一条流写不出去了（对端写完一行就关的那一种：答题 hook 只交不等）⇒ 读循环照样把已收的那一行读完、派出去，再收场；
/// 不在写方向先结束那一下把读循环掐掉。
#[tokio::test]
async fn a_stream_whose_writer_ends_first_still_reads_what_came_in() {
    let (gate_tx, gate_rx) = tokio::sync::oneshot::channel::<()>();
    let (read_tx, read_rx) = tokio::sync::oneshot::channel::<()>();
    // 读循环：等写方向结束那一下之后才轮到它读那一行（同一条线程上，写方向那一头先完）。
    let inbound = tokio::spawn(async move {
        gate_rx.await.ok();
        read_tx.send(()).ok();
    });
    let writer = async move {
        gate_tx.send(()).ok();
        crate::stream::writer::WriterEnd::PeerGone
    };
    super::stream_ends(writer, inbound).await;
    assert!(read_rx.await.is_ok(), "那一行读完、派出去了，没被掐掉");
}

/// ★ 写者不是因为对端走了才停（出方向关了 · 一帧写不出）⇒ 当场收场、掐掉读循环：对端还连着时读循环等不到 EOF，
/// 不能让这条流一直不收场。
#[tokio::test]
async fn a_stream_whose_writer_stops_with_the_peer_still_there_ends_at_once() {
    let inbound = tokio::spawn(std::future::pending::<()>());
    tokio::time::timeout(
        guard_core::wall::CEILING,
        super::stream_ends(async { crate::stream::writer::WriterEnd::Closed }, inbound),
    )
    .await
    .expect("当场收场");
}

/// 判据那一侧的 tap 来源：一直没有东西（这一条只看应答那一路）。
struct QuietTap;

impl crate::stream::tap::TapSource for QuietTap {
    async fn next(&mut self) -> Option<crate::wire::Frame> {
        std::future::pending().await
    }
}

/// ★ stdio 那条收到停机信号时有一条命令在飞 ⇒ 排空期间它做完交的最终应答照样写到对端。
/// 替身：出方向通道的发送端握在 `release` 里（生产是这条流在 watcher 上的那一份：放了 ⇒ watcher 摘掉这条连接、出方向随即关）；
/// 对端是一根内存管道。信号先到 ⇒ 写者照跑一拍（出方向这时若已关，它就照「出方向关了」收尾、关上应答收件口），
/// 在飞那一条随后交它的最终应答 ⇒ 对端要读得到。
#[tokio::test]
async fn a_command_in_flight_at_the_stop_signal_still_gets_its_final_reply() {
    use tokio::io::AsyncBufReadExt as _;
    let (out_tx, out_rx) = crate::observe::watcher::frame_channel(1 << 20);
    let (reply_tx, reply_rx) = tokio::sync::mpsc::channel::<crate::wire::Frame>(8);
    let (peer, ours) = tokio::io::duplex(1 << 16);
    let writer = async move {
        crate::stream::writer::writer_task(
            crate::wire::listen::Down::new(ours, false),
            out_rx,
            reply_rx,
            QuietTap,
            Default::default(),
            None,
        )
        .await;
    };
    let stop = std::future::ready(());
    tokio::pin!(writer, stop);
    let mut inbound = tokio::spawn(std::future::pending::<()>());
    let end = super::stdio_ends(writer.as_mut(), stop, &mut inbound, move || drop(out_tx)).await;
    assert!(
        matches!(end, super::StdioEnd::Signalled(_)),
        "信号先到，应回收到停机信号"
    );
    // 排空开始：写者照跑一拍。
    let mut writer_done = false;
    tokio::select! {
        biased;
        () = &mut writer => writer_done = true,
        () = std::future::ready(()) => {}
    }
    // 在飞那一条此刻做完，交最终应答（收件口已关 ⇒ 送不进去，这里不管它，只看对端到没到）。
    let final_reply = <crate::wire::Frame as crate::wire::FrameMake>::ok("in-flight-1");
    let _ = reply_tx.send(final_reply).await;
    let mut peer = tokio::io::BufReader::new(peer);
    let mut got = String::new();
    if !writer_done {
        tokio::time::timeout(guard_core::wall::CEILING, async {
            tokio::select! {
                () = &mut writer => {}
                r = peer.read_line(&mut got) => { r.expect("读对端"); }
            }
        })
        .await
        .expect("应答在期限内写到");
    }
    drop(end);
    assert!(
        got.contains("in-flight-1"),
        "在飞命令的最终应答没写到对端（写者{}）：{got:?}",
        if writer_done {
            "排空一开始就停了"
        } else {
            "还在跑"
        }
    );
}

/// 后端那一形的运行时按这台的线程额度封顶（额度 250 的台上，tokio 缺省的阻塞池 512 · 工作线程 ＝ 核数都比额度大）：
/// 工作线程 ＋ 阻塞池合起来不超过额度的一份（[`crate::host::managed::run::BACKEND_SHARE`]），工作线程至少两条（`SpawnBlocking` 那一档的论证压在这上面）。
#[test]
fn the_backend_runtime_fits_inside_a_small_thread_quota() {
    use crate::host::managed::run::{backend_caps, BACKEND_SHARE};
    let c = backend_caps(64, Some(250));
    assert!(c.workers >= 2, "工作线程少于两条：{c:?}");
    assert!(
        (c.workers + c.blocking) as u64 <= 250 / BACKEND_SHARE,
        "额度 250 的台上后端运行时的线程超了它那一份：{c:?}"
    );
    // 额度宽的台上照核数开工作线程。
    assert_eq!(backend_caps(16, Some(1 << 20)).workers, 16);
}

/// 读不到额度（不是 Linux）⇒ 工作线程照核数、阻塞池照 tokio 缺省（不凭空收小）。
#[test]
fn the_backend_runtime_without_a_known_quota_follows_the_cores() {
    use crate::host::managed::run::backend_caps;
    let c = backend_caps(12, None);
    assert_eq!((c.workers, c.blocking), (12, 512));
    assert_eq!(backend_caps(1, None).workers, 2, "单核也留两条工作线程");
}

/// 入口真照这份上限搭运行时：`main.rs` 只经 [`crate::host::managed::run::backend_runtime`] 起后端那一形
/// （`backend_runtime` 照额度搭、搭出来的工作线程数：`stream::inbound` 的 `the_backend_runtime_reads_this_machines_quota_into_the_caps`）。
#[test]
fn the_backend_entry_builds_its_runtime_from_the_caps() {
    let main = guard_core::production_code(include_str!("../../src/backend/main.rs"));
    assert!(
        main.contains("backend_runtime(") && !main.contains(&format!("tokio{}main", "::")),
        "`main.rs` 没经 `backend_runtime` 起后端那一形（还在用不封顶的 tokio 缺省运行时？）"
    );
}

/// `ccm -- --resident-attach`（远端那台 ssh 进来对拷的小中继）落到机器那一功能的托管进程那一形：
/// 自己的单线程运行时，不进后端那个按核数开工作线程的运行时；交给它的是 `--resident-attach` 起的那一串。
#[test]
fn the_resident_attach_relay_runs_as_the_machines_hosted_form() {
    use crate::wire::spec::{form_of, Form};
    let a: Vec<String> = ["--", relay_route_core::RESIDENT_ATTACH]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    match form_of(crate::stream::inbound::registry::FEATURES, &a) {
        Form::Hosted { feature, rest, .. } => {
            assert_eq!(feature, "machines");
            assert_eq!(rest, &a[1..]);
        }
        Form::Backend => {
            panic!("`-- --resident-attach` 还落在后端那一形（按核数开工作线程的运行时）")
        }
        Form::Clash(x, y) => panic!("`-- --resident-attach` 被 {x} · {y} 两个功能同时认"),
    }
}

/// 常驻握手那一行 attach 请求带着在看名单（`watch`：只是会话 id）：
/// 一台上万个会话时照真实形状造的那一行，常驻照 [`crate::wire::listen::ATTACH_LINE`] 读得进来（上限小了 ⇒ 整行丢弃、关连接，那台一直「离线 · 连接断开」）。
#[tokio::test]
async fn an_attach_line_watching_ten_thousand_sessions_fits_the_handshake_cap() {
    const SESSIONS: usize = 10_000;
    let watch: Vec<String> = (0..SESSIONS)
        .map(|i| format!("{i:08x}-1c2d-4e5f-8a9b-0c1d2e3f4a5b"))
        .collect();
    let line = cmd_wire::attach::AttachLine {
        tz: Some("Asia/Shanghai".into()),
        mine: Some("someone".into()),
        deflate: true,
        watch: Some(watch),
        folded: true,
        ..Default::default()
    }
    .line();
    assert!(
        line.len() > 100 * 1024,
        "造的这一行不够真（{} 字节）",
        line.len()
    );
    let mut r = tokio::io::BufReader::new(line.as_bytes());
    let mut buf = Vec::new();
    let got =
        comms_inward::line::read_capped_line(&mut r, &mut buf, crate::wire::listen::ATTACH_LINE)
            .await
            .expect("读得了");
    assert!(
        matches!(got, comms_inward::line::CappedLine::Line),
        "{SESSIONS} 个会话的 attach 行（{} 字节）被握手那一道当超长整行丢掉",
        line.len()
    );
}

/// 到点重读认按量号要这台的 key 表：入口起 `reread::watch_here` 时交一份 key 表口（照 `rotation_face::Ctx::row` 的读法：
/// 那一家（路由名）在这台 key 表里有没有这个号那一行，每问现读），重读那一发照它填 `Kinds.in_table`（只问那一家的行）。
#[test]
fn the_quota_reread_is_handed_this_machines_key_table() {
    let at = ENTRY
        .find("accounts::quota::reread::watch_here(")
        .expect("入口起到点重读那一处 —— 本条要跟着改");
    let call = &ENTRY[at..at + ENTRY[at..].find(");\n").expect("那一调有收尾")];
    assert!(
        call.contains("machine_rows()"),
        "入口起到点重读没交这台的 key 表：{call}"
    );
    let keys: crate::accounts::quota::reread::Keys =
        std::sync::Arc::new(|route: &str, account: &str| route == "claude" && account == "k1");
    let row = crate::accounts::quota::reread::in_table_of(&keys, "claude");
    assert!(row("k1"), "key 表里有那一行 ⇒ 认成按量号");
    assert!(!row("k2"), "key 表里没有那一行 ⇒ 不认");
    assert!(
        !crate::accounts::quota::reread::in_table_of(&keys, "codex")("k1"),
        "只问那一家的行"
    );
}
