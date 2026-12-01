//! 屏这一段（`stream_face`），对着假 RFB 服务（`backend_screens::fake_rfb`）：
//! 本机直连：屏到查看器逐字节相等；别人持有时这一条的输入被丢；带 hold 的这一条输入照过、收了之后锁当场就放。
//! 远端那一形（替身通道）：那头先说一句 ⇒ 开成；先关 ⇒ 照 stderr 末行说。

use super::{open, settle_there};
use crate::platform::fs::Own;
use backend_screens::fake_rfb;
use backend_screens::home::{Facts, Home};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::scratch(&format!("f{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let d = data.to_string_lossy().into_owned();
    let home = test_home::sandbox_root()
        .join("home")
        .to_string_lossy()
        .into_owned();
    let own = Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    });
    (own, data)
}

async fn fake_screen(own: &Own, id: &str) -> (Home, fake_rfb::Heard) {
    let home = Home::claim(own, id).unwrap();
    home.write_facts(&Facts {
        id: id.into(),
        display: 998,
        width: fake_rfb::SIDE,
        height: fake_rfb::SIDE,
        pid: std::process::id(),
        ..Facts::default()
    })
    .unwrap();
    let heard = fake_rfb::serve(home.sock()).await;
    (home, heard)
}

fn view_args(id: &str, hold: bool) -> serde_json::Value {
    serde_json::json!({ "screen": id, "hold": hold })
}

/// 查看器发的：握手 ＋ 一条画面请求 ＋ 一条指针 ＋ 末尾一条画面请求当哨兵。
fn viewer_says() -> Vec<u8> {
    let mut msgs = b"RFB 003.008\n".to_vec();
    msgs.extend_from_slice(&[1, 1]);
    msgs.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0, 4, 0, 4]);
    msgs.extend_from_slice(&[5, 1, 0, 1, 0, 1]);
    msgs.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0, 4, 0, 4]);
    msgs
}

/// 查看器那一头（`viewer`）跑一趟：发 [`viewer_says`]，收头 `n` 个字节；交回收到的与服务那头见到的消息类型（哨兵去掉）。
async fn converse<V>(viewer: &mut V, heard: &fake_rfb::Heard, n: usize) -> (Vec<u8>, Vec<u8>)
where
    V: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let before = heard.types().len();
    viewer.write_all(&viewer_says()).await.unwrap();
    let mut got = vec![0u8; n];
    tokio::time::timeout(guard_core::wall::CEILING, viewer.read_exact(&mut got))
        .await
        .expect("兜底上限内收到服务那头的字节")
        .unwrap();
    // 同一条连接按先后：见到第二条画面请求（哨兵），它前面那几条就都到了。
    let mut k = before + 2;
    let types = loop {
        let t = heard.wait_types(k).await;
        if t[before..].iter().filter(|&&x| x == 3).count() >= 2 {
            break t;
        }
        k += 1;
    };
    let mut seen = types[before..].to_vec();
    assert_eq!(seen.pop(), Some(3), "末尾是哨兵");
    (got, seen)
}

/// 本机直连一趟（经 `stream_face::open` 本机那一支）。
async fn session(
    own: &Own,
    id: &str,
    hold: bool,
    heard: &fake_rfb::Heard,
    n: usize,
) -> (Vec<u8>, Vec<u8>) {
    let (mut viewer, far) = tokio::io::duplex(1 << 16);
    let (r, w) = tokio::io::split(far);
    let run = open(own.clone(), cmd_wire::Machine::local(), view_args(id, hold))
        .await
        .expect("开成");
    let run = tokio::spawn(run(Box::new(r), Box::new(w)));
    let out = converse(&mut viewer, heard, n).await;
    drop(viewer);
    let ended = tokio::time::timeout(guard_core::wall::CEILING, run).await;
    assert!(
        matches!(ended, Ok(Ok(Ok(())))),
        "查看器那头断了，这一条收尾：{ended:?}"
    );
    out
}

/// 假服务发给查看器的头一段：版本 · 安全类型 · 结果 · ServerInit（4×4 · 名字 fake）· 一帧。
fn served() -> Vec<u8> {
    let mut v = b"RFB 003.008\n".to_vec();
    v.extend_from_slice(&[1, 1]);
    v.extend_from_slice(&0u32.to_be_bytes());
    v.extend_from_slice(&fake_rfb::SIDE.to_be_bytes());
    v.extend_from_slice(&fake_rfb::SIDE.to_be_bytes());
    v.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
    v.extend_from_slice(&4u32.to_be_bytes());
    v.extend_from_slice(b"fake");
    v.extend(fake_rfb::frame());
    v
}

/// 这块屏的持有锁此刻放着（试拿得到、当场放）：不等。
fn released(own: &Own, id: &str) -> bool {
    matches!(backend_screens::hold::try_hold(own, id), Ok(Some(_)))
}

#[tokio::test(flavor = "multi_thread")]
async fn server_bytes_reach_the_viewer_as_they_are_and_input_waits_on_the_holder() {
    let (own, _) = sandbox("plain");
    let (_home, heard) = fake_screen(&own, "v1").await;
    let want = served();
    let human = backend_screens::hold::Gate::holder(&own, "v1")
        .unwrap()
        .expect("人先接手");
    let (got, types) = session(&own, "v1", false, &heard, want.len()).await;
    assert_eq!(got, want, "屏到查看器逐字节相等");
    assert_eq!(types, vec![3], "别人持有时指针被丢，画面请求照过");
    drop(human);
    assert!(released(&own, "v1"), "交回之后锁当场就放");
    let (_, types) = session(&own, "v1", false, &heard, want.len()).await;
    assert_eq!(types, vec![3, 5], "没人持有时指针照过");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_holding_viewer_passes_input_and_hands_back_when_it_ends() {
    let (own, _) = sandbox("hold");
    let (_home, heard) = fake_screen(&own, "v2").await;
    let n = served().len();
    let before = heard.types().len();
    let (_, _) = session(&own, "v2", true, &heard, n).await;
    // 持有那一条会录制：按下那一刻另开一条连接截整屏，那条连接自己的几条消息也记进假服务。
    // 这里只看查看器那一条该过的：画面请求照过，那一下指针照过、只过一次。
    let types = tokio::time::timeout(guard_core::wall::CEILING, async {
        let mut t = heard.types();
        while !t[before..].contains(&5) {
            t = heard.wait_types(t.len() + 1).await;
        }
        t[before..].to_vec()
    })
    .await
    .expect("兜底上限内指针到了");
    assert!(types.contains(&3), "画面请求照过：{types:?}");
    assert_eq!(
        types.iter().filter(|&&t| t == 5).count(),
        1,
        "持有的那一条输入照过：{types:?}"
    );
    assert!(released(&own, "v2"), "那一条收了，锁当场就放");
}

/// 远端那一形的替身通道：先写 `first`（空 ⇒ 不写），之后回显上行，上行关了 ⇒ 收工交回 `stderr`。
fn fake_channel(
    first: &'static [u8],
    stderr: &'static str,
) -> impl FnOnce(
    tokio::io::DuplexStream,
    tokio::io::DuplexStream,
) -> crate::wire::spec::FlowFuture<Vec<u8>>
       + Send
       + 'static {
    move |mut up, mut down| {
        Box::pin(async move {
            if !first.is_empty() {
                down.write_all(first).await.unwrap();
                let mut buf = [0u8; 256];
                loop {
                    match up.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if down.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            }
            stderr.as_bytes().to_vec()
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_far_side_opens_once_it_says_its_first_word_and_then_carries_both_ways() {
    let run = settle_there("devbox", "s1", fake_channel(b"RFB 003.008\n", ""))
        .await
        .expect("那头先说了一句 ⇒ 开成");
    let (mut viewer, far) = tokio::io::duplex(1 << 16);
    let (r, w) = tokio::io::split(far);
    let run = tokio::spawn(run(Box::new(r), Box::new(w)));
    let mut first = [0u8; 12];
    viewer.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"RFB 003.008\n");
    viewer.write_all(b"ping").await.unwrap();
    let mut echo = [0u8; 4];
    viewer.read_exact(&mut echo).await.unwrap();
    assert_eq!(&echo, b"ping", "上行到了那头");
    drop(viewer);
    let ended = tokio::time::timeout(guard_core::wall::CEILING, run).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_far_side_closing_before_a_word_says_why_from_its_stderr() {
    let coded = "noise\nccm: held_elsewhere\t屏 s1 有人接手\tlock busy\n";
    let e = settle_there("devbox", "s1", fake_channel(b"", coded))
        .await
        .err()
        .expect("没说一句就关了 ⇒ 没开成");
    assert_eq!(e.code.as_deref(), Some("held_elsewhere"));
    assert_eq!(e.said, "屏 s1 有人接手");
    assert!(
        e.copy_detail().unwrap_or_default().contains("lock busy"),
        "那台的原话进复制详情"
    );

    let e = settle_there("devbox", "s1", fake_channel(b"", "ccm: something odd\n"))
        .await
        .err()
        .expect("没开成");
    assert_eq!(
        e.said,
        copy_core::copy_text("beScreens.attach.ended", &[("id", "s1")])
    );
    assert!(
        e.copy_detail()
            .unwrap_or_default()
            .contains("something odd"),
        "那台的原话进复制详情：{e:?}"
    );
}

/// `--screen-attach` 写的那一行（`attach::failed_line`）与这边拆它的照同一形：码 · 那一句 · 原话（原话里的换行压平）来回一趟原样。
#[tokio::test(flavor = "multi_thread")]
async fn what_the_far_side_writes_is_what_this_side_reads() {
    let said = copy_core::said::Said::new("no_screen", "屏 x 不在".to_string())
        .and_raw(Some("first\nsecond"));
    let line: &'static str =
        Box::leak(format!("{}\n", backend_screens::attach::failed_line(&said)).into_boxed_str());
    let e = settle_there("devbox", "x", fake_channel(b"", line))
        .await
        .err()
        .expect("没开成");
    assert_eq!(e.code.as_deref(), Some("no_screen"));
    assert_eq!(e.said, "屏 x 不在");
    assert!(e.copy_detail().unwrap_or_default().contains("first second"));
}

/// 那台写的那一行原话是空的（`failed_line` 以制表结尾，读的一侧剥掉末尾空白后只剩两格）⇒ 照样原码原句，不落成「屏的连接已结束」。
#[tokio::test(flavor = "multi_thread")]
async fn a_far_side_line_without_raw_still_reads_its_code_and_sentence() {
    let e = settle_there(
        "devbox",
        "x",
        fake_channel(b"", "ccm: no_screen\t屏 x 不在\t\n"),
    )
    .await
    .err()
    .expect("没开成");
    assert_eq!(e.code.as_deref(), Some("no_screen"));
    assert_eq!(e.said, "屏 x 不在");
}

/// 开的那一下被丢（开流的那一方在那头说第一句之前走了）⇒ 搬那条通道的那一趟随之收掉，不留着占格 · 攥持有。
#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_opening_takes_the_far_side_down_with_it() {
    struct Dropped(Option<tokio::sync::oneshot::Sender<()>>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            if let Some(t) = self.0.take() {
                let _ = t.send(());
            }
        }
    }
    let (tell, told) = tokio::sync::oneshot::channel();
    let (started_tx, started) = tokio::sync::oneshot::channel::<()>();
    let opening = tokio::spawn(settle_there("devbox", "s1", move |_up, _down| {
        Box::pin(async move {
            let _guard = Dropped(Some(tell));
            let _ = started_tx.send(());
            std::future::pending::<Vec<u8>>().await
        })
    }));
    started.await.expect("那头的通道搬起来了");
    opening.abort();
    tokio::time::timeout(guard_core::wall::CEILING, told)
        .await
        .expect("兜底上限内那一趟收掉")
        .expect("收掉时放了那一声");
}
