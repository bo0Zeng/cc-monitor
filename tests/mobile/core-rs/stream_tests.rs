//! 桥上的原样字节流（`rust/stream.rs`）：Kotlin 那一头换成一个记下每一条的假回调，核心这一侧的另一端由判据自己握着（不拨号）；
//! 开那一下（`open`）另拨一个绑着不听的本机口，看没开成时恰好一条结束。时序照事件等（[`until`]），只判下限。

use super::*;
use comms_inward::chan::wire::{pair, Body, CallError, HopFault, OursFault, Piece};
use std::sync::atomic::AtomicBool;

/// 假的 Kotlin 那一头：记下交来的每一条；`alive` 为假 ⇒ 回「不在了」。
struct Ui {
    got: Mutex<Vec<(i64, ToUi)>>,
    alive: AtomicBool,
}

fn ui() -> (Arc<Ui>, OnUi) {
    let u = Arc::new(Ui {
        got: Mutex::new(Vec::new()),
        alive: AtomicBool::new(true),
    });
    let r = Arc::clone(&u);
    let on: OnUi = Arc::new(move |id, m| {
        r.got.lock().unwrap().push((id, m));
        r.alive.load(Ordering::SeqCst)
    });
    (u, on)
}

impl Ui {
    fn all(&self) -> Vec<ToUi> {
        self.got
            .lock()
            .unwrap()
            .iter()
            .map(|(_, m)| m.clone())
            .collect()
    }
    fn bytes(&self) -> usize {
        self.all()
            .iter()
            .map(|m| match m {
                ToUi::Bytes(b) => b.len(),
                _ => 0,
            })
            .sum()
    }
    fn ends(&self) -> Vec<Option<String>> {
        self.all()
            .into_iter()
            .filter_map(|m| match m {
                ToUi::End(s) => Some(s),
                _ => None,
            })
            .collect()
    }
}

/// 等到 `f` 成立；到兜底上限还不成立 ⇒ 回假，让断言说清。
async fn until(mut f: impl FnMut() -> bool) -> bool {
    let step = std::time::Duration::from_millis(5);
    let mut waited = std::time::Duration::ZERO;
    while !f() {
        if waited >= guard_core::wall::CEILING {
            return false;
        }
        tokio::time::sleep(step).await;
        waited += step;
    }
    true
}

/// 让在跑的几个任务都走一走（判「没再来」用：之前该到的都到了）。
async fn settle() {
    for _ in 0..500 {
        tokio::task::yield_now().await;
    }
}

/// 挂好一条：回编号与判据握着的那一端（远端那一侧）。
fn hooked(credit: u64, on: OnUi) -> (i64, StreamEnd) {
    let (theirs, far) = pair(ROOM);
    let id = reserve(None);
    attach(id, theirs, Origin::named("box"), credit, on);
    (id, far)
}

#[tokio::test(flavor = "multi_thread")]
async fn kotlin_gets_bytes_only_within_the_credit_it_gave() {
    let (u, on) = ui();
    let (id, far) = hooked(10, on);
    assert_eq!(
        u.all().first(),
        Some(&ToUi::Credit(ROOM as u64)),
        "开成 ＝ 头一回额度"
    );
    far.tx.send(Body(vec![7u8; 100])).await.expect("写");
    assert!(
        until(|| u.bytes() >= 10).await,
        "给了 10 字节额度，一个字节都没到"
    );
    settle().await;
    assert_eq!(u.bytes(), 10, "只给了 10 字节额度");
    stream_credit(id, 90);
    assert!(until(|| u.bytes() >= 100).await, "续了额度，剩下的没来");
    settle().await;
    assert_eq!(u.bytes(), 100);
    drop(far);
}

#[tokio::test(flavor = "multi_thread")]
async fn kotlin_bytes_reach_the_far_end_in_order() {
    let (u, on) = ui();
    let (id, mut far) = hooked(0, on);
    stream_bytes(id, b"ab".to_vec());
    stream_bytes(id, b"cd".to_vec());
    let mut got = Vec::new();
    while got.len() < 4 {
        match far.rx.recv().await {
            Some(Piece::Bytes(b)) => got.extend(b.0),
            other => panic!("没收到字节：{other:?}"),
        }
    }
    assert_eq!(got, b"abcd");
    // 读走了 ⇒ 核心再给 Kotlin 额度。
    assert!(
        until(|| u
            .all()
            .iter()
            .filter(|m| matches!(m, ToUi::Credit(_)))
            .count()
            >= 2)
        .await,
        "读走了却没续额度：{:?}",
        u.all()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn writing_past_the_credit_breaks_both_ends_once() {
    let (u, on) = ui();
    let (id, mut far) = hooked(0, on);
    // Kotlin 那几个口在它自己的线程上调（不在运行时里）：照样调。
    std::thread::spawn(move || stream_bytes(id, vec![1u8; ROOM + 1]))
        .join()
        .expect("在运行时外调写口 panic 了");
    match far.rx.recv().await {
        Some(Piece::End(Err(CallError::Ours { why, .. }))) => assert_eq!(why, OursFault::Broken),
        other => panic!("远端那一侧该收 Broken：{other:?}"),
    }
    assert!(until(|| !u.ends().is_empty()).await, "Kotlin 没收到结束");
    settle().await;
    let ends = u.ends();
    assert_eq!(ends.len(), 1, "结束要恰好一次：{ends:?}");
    assert!(
        ends[0].as_deref().is_some_and(|s| !s.is_empty()),
        "带原因关要有那一句：{ends:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn far_end_closing_well_tells_kotlin_once_and_later_calls_are_ignored() {
    let (u, on) = ui();
    let (id, far) = hooked(100, on);
    far.tx.send(Body(b"hi".to_vec())).await.expect("写");
    far.tx.shut(Ok(()));
    assert!(until(|| !u.ends().is_empty()).await, "Kotlin 没收到结束");
    stream_bytes(id, b"late".to_vec());
    stream_credit(id, 5);
    stream_shut(id, true);
    settle().await;
    assert_eq!(u.ends(), vec![None], "好好关了 ⇒ 恰好一条、不带句子");
    assert_eq!(u.bytes(), 2, "关之前写的要先到");
    assert!(
        matches!(u.all().last(), Some(ToUi::End(None))),
        "结束要在字节后面：{:?}",
        u.all()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn kotlin_closing_ends_the_far_side_once() {
    let (u, on) = ui();
    let (id, mut far) = hooked(0, on);
    stream_shut(id, true);
    assert_eq!(far.rx.recv().await, Some(Piece::End(Ok(()))));
    assert_eq!(far.rx.recv().await, None);
    settle().await;
    assert!(
        u.ends().is_empty(),
        "Kotlin 自己关的，不再交结束：{:?}",
        u.all()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn kotlin_gone_counts_as_the_medium_dropping() {
    let (u, on) = ui();
    let (_id, mut far) = hooked(100, on);
    u.alive.store(false, Ordering::SeqCst);
    far.tx.send(Body(b"x".to_vec())).await.expect("写");
    match far.rx.recv().await {
        Some(Piece::End(Err(CallError::Hop { why, .. }))) => assert_eq!(why, HopFault::Dropped),
        other => panic!("Kotlin 不在了，远端那一侧该收 Dropped：{other:?}"),
    }
    // 回调答不上也可能只是那一下抛了：照样补交一次带原因的结束，Kotlin 那头还在就不会一直等。
    assert!(
        until(|| !u.ends().is_empty()).await,
        "没补交结束：{:?}",
        u.all()
    );
    settle().await;
    let ends = u.ends();
    assert_eq!(ends.len(), 1, "结束要恰好一次：{ends:?}");
    assert!(
        ends[0].as_deref().is_some_and(|s| !s.is_empty()),
        "{ends:?}"
    );
}

#[test]
fn an_unreadable_request_is_refused_on_the_spot() {
    let (u, on) = ui();
    assert_eq!(open("box", "{not json", 0, on), None);
    assert!(u.all().is_empty(), "读不动 ⇒ 什么都不交：{:?}", u.all());
}

/// 绑着、不听的本机口：拨它当场被拒，口一直占着。
fn refusing_port() -> u16 {
    let sock = tokio::net::TcpSocket::new_v4().expect("开 socket");
    sock.bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
        .expect("绑口");
    let port = sock.local_addr().expect("口").port();
    std::mem::forget(sock);
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dial_that_fails_ends_once_with_the_dial_said() {
    let (u, on) = ui();
    let port = refusing_port();
    let req = serde_json::json!({
        "host": "127.0.0.1", "port": port, "user": "u", "key_path": "none", "use": "picture",
    })
    .to_string();
    let id = open("box", &req, 0, on).expect("请求读得动");
    assert!(id > 0);
    assert!(until(|| !u.ends().is_empty()).await, "没开成却没交结束");
    settle().await;
    let all = u.all();
    assert_eq!(u.ends().len(), 1, "恰好一条结束：{all:?}");
    assert!(
        !all.iter().any(|m| matches!(m, ToUi::Credit(_))),
        "没开成不该有额度：{all:?}"
    );
    assert!(
        u.ends()[0].as_deref().is_some_and(|s| !s.is_empty()),
        "要带拨号核心那一句：{all:?}"
    );
}

/// Kotlin 在开成之前就关了：拨完挂不上去，核心那一端随之丢掉（远端那一侧收一次撤了），Kotlin 什么都不收。
#[tokio::test(flavor = "multi_thread")]
async fn closing_before_it_opens_drops_the_core_end_and_tells_kotlin_nothing() {
    let (u, on) = ui();
    let (theirs, mut far) = pair(ROOM);
    let id = reserve(None);
    std::thread::spawn(move || stream_shut(id, true))
        .join()
        .expect("在运行时外调关口 panic 了");
    attach(id, theirs, Origin::named("box"), 10, on);
    match far.rx.recv().await {
        Some(Piece::End(Err(CallError::Ours { why, .. }))) => {
            assert_eq!(why, OursFault::Cancelled)
        }
        other => panic!("远端那一侧该收撤了：{other:?}"),
    }
    settle().await;
    assert!(u.all().is_empty(), "关过的不该再交东西：{:?}", u.all());
}

// ═══ 看屏那一条（`screen_view`）══════════════════════════════════════════════

/// 假的画面那一形：照 `Opened::carry` 的样子拿上行读的那一头 · 下行写的那一头。先往下写 `says`；`echo` ⇒ 之后把上行来的原样记进 `heard`，
/// 上行到头收工；交回 `stderr`（那台 stderr 的末尾）。
fn fake_picture(
    says: &'static [u8],
    stderr: &'static str,
    heard: Arc<Mutex<Vec<u8>>>,
) -> impl FnOnce(
    tokio::io::DuplexStream,
    tokio::io::DuplexStream,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<u8>> + Send>> {
    move |mut up, mut down| {
        Box::pin(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            if !says.is_empty() {
                let _ = down.write_all(says).await;
                let mut buf = vec![0u8; 1024];
                while let Ok(n) = up.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    heard.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            }
            drop(down);
            stderr.as_bytes().to_vec()
        })
    }
}

#[test]
fn the_view_request_runs_the_attach_hop_on_the_picture_use() {
    let base = serde_json::json!({ "host": "h", "port": 22, "user": "u", "key_path": "k", "stages": true });
    let req = view_request(&base, "s1", true).expect("拼得成");
    assert_eq!(req.use_, ssh_dial::Use::Picture);
    assert!(!req.stages);
    assert_eq!(
        req.command,
        "\"$HOME\"/.cc-monitor/bin/ccm -- '--screen-attach' 's1' '--hold'"
    );
    let plain = view_request(&base, "it's", false).expect("拼得成");
    assert_eq!(
        plain.command,
        "\"$HOME\"/.cc-monitor/bin/ccm -- '--screen-attach' 'it'\\''s'"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_view_opens_once_the_far_side_says_its_first_word_and_then_carries_both_ways() {
    let (u, on) = ui();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let id = reserve(None);
    let run = tokio::spawn(view_settle(
        id,
        Origin::named("box"),
        "s1".into(),
        ROOM as u64,
        on,
        fake_picture(b"RFB 003.008\n", "", Arc::clone(&heard)),
    ));
    assert!(
        until(|| u.bytes() >= 12).await,
        "第一句没交到 Kotlin：{:?}",
        u.all()
    );
    let all = u.all();
    assert!(
        matches!(all.first(), Some(ToUi::Credit(_))),
        "开成 ＝ 头一回额度、在字节之前：{all:?}"
    );
    assert_eq!(all.get(1), Some(&ToUi::Bytes(b"RFB 003.008\n".to_vec())));
    stream_bytes(id, b"RFB 003.008\n".to_vec());
    assert!(
        until(|| heard.lock().unwrap().len() >= 12).await,
        "Kotlin 写的没到那一头"
    );
    stream_shut(id, true);
    let _ = run.await;
    assert!(u.ends().is_empty(), "本端关的不再交结束：{:?}", u.all());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_view_closing_before_a_word_ends_once_with_why_from_the_far_stderr() {
    let (u, on) = ui();
    let line =
        face_core::screens::failed_line(&copy_core::said::Said::new("no_screen", "屏 s1 不存在"));
    let stderr: &'static str = Box::leak(format!("{line}\n").into_boxed_str());
    let id = reserve(None);
    view_settle(
        id,
        Origin::named("box"),
        "s1".into(),
        ROOM as u64,
        on,
        fake_picture(b"", stderr, Arc::default()),
    )
    .await;
    let all = u.all();
    assert_eq!(
        all,
        vec![ToUi::End(Some("屏 s1 不存在".into()))],
        "恰好一条结束、不交额度"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_far_stderr_says_the_link_ended() {
    let (u, on) = ui();
    let id = reserve(None);
    view_settle(
        id,
        Origin::named("box"),
        "s1".into(),
        ROOM as u64,
        on,
        fake_picture(b"", "bash: ccm: not found\n", Arc::default()),
    )
    .await;
    assert_eq!(
        u.ends(),
        vec![Some(copy_core::copy_text(
            "beScreens.attach.ended",
            &[("id", "s1")]
        ))]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_on_a_machine_without_ssh_ends_once_with_the_link_lost() {
    let (u, on) = ui();
    let id = screen_view(-77, "s1", false, ROOM as u64, on);
    assert!(id > 0);
    assert!(until(|| !u.ends().is_empty()).await, "没交结束");
    settle().await;
    assert_eq!(
        u.all(),
        vec![ToUi::End(Some(copy_core::copy_text(
            "reason.link.lost",
            &[]
        )))]
    );
}

#[tokio::test(start_paused = true)]
async fn a_far_side_that_never_says_its_first_word_ends_once_after_the_deadline() {
    let (u, on) = ui();
    let id = reserve(None);
    view_settle(
        id,
        Origin::named("box"),
        "s1".into(),
        ROOM as u64,
        on,
        |up, down| {
            Box::pin(async move {
                let _held = (up, down);
                std::future::pending::<Vec<u8>>().await
            })
        },
    )
    .await;
    assert_eq!(
        u.all(),
        vec![ToUi::End(Some(copy_core::copy_text(
            "beScreens.attach.ended",
            &[("id", "s1")]
        )))],
        "等不到第一句 ⇒ 恰好一条结束、不交额度"
    );
}
