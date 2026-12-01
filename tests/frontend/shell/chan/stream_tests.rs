//! 壳把一条「流」交给本机后端（`chan/stream.rs`）的判据：对面是一个假后端（一对套接字的另一头：先写 hello、读一行 `FlowLine`、回一行，
//! 之后照各条的戏码搬字节）。
//!
//! | 性质 | 判据 |
//! |---|---|
//! | `opened` ⇒ 两向对拷，对面关 ⇒ 本端恰好一次 `End(Ok)` | [`opened_carries_both_ways_and_a_closed_backend_ends_it_ok`] |
//! | 流那一行照原样带 `origin` · `op` · 入参 | 同上 |
//! | 读坏 ⇒ `Hop{1 read, Unknown, Dropped}` | [`a_broken_read_ends_it_with_a_dropped_hop`] |
//! | 本端关 ⇒ 对面读到头 | [`closing_our_end_closes_the_socket`] |
//! | `refused` ⇒ `Peer{Refused}`，体是那一份 `Failed` 原样 | [`a_refusal_comes_back_with_its_failed_as_is`] |
//! | 没人在听 ⇒ `layer_no_channel`（第 1 跳 open · 没发出 · 够不着） | [`nobody_listening_is_no_channel`] |
//!
//! 假后端是一对 Unix 套接字 ⇒ 整份只在 unix 上编（Windows 交叉编译 winchk · winlink 不收它）。
#![cfg(unix)]

use super::super::wire::{Body, CallError, HopFault, HopId, Op, Origin, PeerFault, Piece, Reach};
use super::{open_at, open_on};
use cmd_wire::attach::{FlowLine, FlowReply};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf,
};

/// 假后端：写 hello、读一行（交回）、回 `reply`；交回读写两半给戏码接着用。
async fn backend(
    sock: tokio::net::UnixStream,
    reply: FlowReply,
) -> (
    FlowLine,
    BufReader<tokio::net::unix::OwnedReadHalf>,
    tokio::net::unix::OwnedWriteHalf,
) {
    let (r, mut w) = sock.into_split();
    w.write_all(b"{\"hello\":{\"build\":\"x\"}}\n")
        .await
        .unwrap();
    let mut r = BufReader::new(r);
    let mut line = String::new();
    r.read_line(&mut line).await.unwrap();
    let flow: FlowLine = serde_json::from_str(line.trim()).expect("流那一行认得出");
    w.write_all(reply.line().as_bytes()).await.unwrap();
    (flow, r, w)
}

fn payload() -> Body {
    Body(br#"{"screen":"s1","hold":true}"#.to_vec())
}

async fn next(rx: &mut super::super::wire::StreamRx) -> Piece {
    tokio::time::timeout(guard_core::wall::CEILING, rx.recv())
        .await
        .expect("兜底上限内收到一格")
        .expect("还没结束就没了")
}

#[tokio::test]
async fn opened_carries_both_ways_and_a_closed_backend_ends_it_ok() {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let far = tokio::spawn(async move {
        let (flow, mut r, mut w) = backend(theirs, FlowReply::Opened).await;
        let mut got = [0u8; 4];
        r.read_exact(&mut got).await.unwrap();
        w.write_all(b"pong").await.unwrap();
        (flow, got)
    });
    let mut end = open_on(
        ours,
        Origin::named("devbox"),
        Op("screen-view".into()),
        payload(),
    )
    .await
    .expect("开成");
    end.tx.send(Body(b"ping".to_vec())).await.unwrap();
    let (flow, got) = far.await.unwrap();
    assert_eq!(&got, b"ping", "本端写的到了后端");
    assert_eq!(flow.origin, Origin::named("devbox"));
    assert_eq!(flow.op, "screen-view");
    assert_eq!(flow.args, serde_json::json!({"screen": "s1", "hold": true}));
    assert_eq!(
        next(&mut end.rx).await,
        Piece::Bytes(Body(b"pong".to_vec()))
    );
    assert_eq!(
        next(&mut end.rx).await,
        Piece::End(Ok(())),
        "后端关了 ⇒ 好好关了"
    );
    assert!(end.rx.recv().await.is_none(), "恰好一次");
}

/// 读坏的那一形：读到 `armed` 拨下之后，下一回读回错。
struct Faulty {
    inner: tokio::net::UnixStream,
    armed: Arc<AtomicBool>,
}

impl AsyncRead for Faulty {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.armed.load(Ordering::SeqCst) {
            return Poll::Ready(Err(std::io::ErrorKind::ConnectionReset.into()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Faulty {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[tokio::test]
async fn a_broken_read_ends_it_with_a_dropped_hop() {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let armed = Arc::new(AtomicBool::new(false));
    let far = tokio::spawn(async move { backend(theirs, FlowReply::Opened).await });
    let mut end = open_on(
        Faulty {
            inner: ours,
            armed: Arc::clone(&armed),
        },
        Origin::local(),
        Op("screen-view".into()),
        payload(),
    )
    .await
    .expect("开成");
    armed.store(true, Ordering::SeqCst);
    let (_flow, _r, mut w) = far.await.unwrap();
    // 叫醒本端那一读（它此刻在等字节）：读回错。
    w.write_all(b"x").await.unwrap();
    assert_eq!(
        next(&mut end.rx).await,
        Piece::End(Err(CallError::Hop {
            at: HopId {
                idx: 1,
                tag: "read"
            },
            reach: Reach::Unknown,
            why: HopFault::Dropped,
        }))
    );
}

#[tokio::test]
async fn closing_our_end_closes_the_socket() {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let far = tokio::spawn(async move {
        let (_flow, mut r, _w) = backend(theirs, FlowReply::Opened).await;
        let mut rest = Vec::new();
        tokio::time::timeout(guard_core::wall::CEILING, r.read_to_end(&mut rest))
            .await
            .expect("兜底上限内读到头")
            .unwrap();
        rest
    });
    let end = open_on(ours, Origin::local(), Op("screen-view".into()), payload())
        .await
        .expect("开成");
    end.tx.send(Body(b"last".to_vec())).await.unwrap();
    end.tx.shut(Ok(()));
    drop(end);
    assert_eq!(far.await.unwrap(), b"last", "关之前写的到了，之后读到头");
}

#[tokio::test]
async fn a_refusal_comes_back_with_its_failed_as_is() {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let failed = cmd_wire::failed::Failed {
        code: "no_screen".into(),
        said: "屏 s1 不在".into(),
        detail: "d".into(),
        data: None,
    };
    let f2 = failed.clone();
    tokio::spawn(async move { backend(theirs, FlowReply::Refused(f2)).await });
    let e = open_on(ours, Origin::local(), Op("screen-view".into()), payload())
        .await
        .err()
        .expect("拒了");
    match e {
        CallError::Peer {
            why: PeerFault::Refused { body },
        } => {
            let got: cmd_wire::failed::Failed = serde_json::from_slice(&body.0).unwrap();
            assert_eq!(got, failed);
        }
        other => panic!("该是 Refused：{other:?}"),
    }
}

#[tokio::test]
async fn nobody_listening_is_no_channel() {
    let dir = test_home::scratch("chan-stream-nobody");
    let e = open_at(
        &dir.join("backend.sock"),
        Origin::local(),
        Op("screen-view".into()),
        payload(),
    )
    .await
    .err()
    .expect("没人在听");
    assert_eq!(e, comms_inward::backend_route::layer_no_channel(1));
}

/// 旧的本机后端认不出流那一行，回的是 attach 那一档的拒绝行 ⇒ `Peer{Unsupported}`（它不接流），不说坏了。
#[tokio::test]
async fn an_old_backend_that_refuses_the_line_does_not_take_streams() {
    let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    tokio::spawn(async move {
        let (r, mut w) = theirs.into_split();
        w.write_all(b"{\"hello\":{}}\n").await.unwrap();
        let mut r = BufReader::new(r);
        let mut line = String::new();
        r.read_line(&mut line).await.unwrap();
        w.write_all(b"{\"attach\":\"refused\",\"reason\":\"malformed-attach\"}\n")
            .await
            .unwrap();
    });
    let e = open_on(ours, Origin::local(), Op("screen-view".into()), payload())
        .await
        .err()
        .expect("不接");
    assert_eq!(
        e,
        CallError::Peer {
            why: PeerFault::Unsupported
        }
    );
}
