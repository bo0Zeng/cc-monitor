//! 「流」：真客户端 ↔ 真路由器 ↔ 合成句柄，回环那条上搬原样字节 —— 两头逐字节相等 · 额度按字节、不续就停 ·
//! 一头关 ⇒ 另一头收一次结束带原因 · 连接断 · 开不成 · 超额。句柄那一头交给判据自己驱动，夹具全是合成的。
use super::*;
use crate::chan::client::Client;
use crate::chan::wire::{
    pair, read_frame, write_frame, Budget, Comms, Gone, PeerFault, Piece, StreamEnd, WireErr,
};
use futures::FutureExt as _;
use std::time::Instant;
use tokio::io::{duplex, DuplexStream};

/// 帧头 / 帧体上限（宿主交的那个数在判据里的替身）。
const FRAME: usize = 64 * 1024;
/// 句柄那一对管的容量。
const HANDLE_CAP: usize = 16 * 1024;
/// 等一件事发生的兜底（不判快慢）。
const WAIT: Duration = guard_core::wall::CEILING;
const MIB8: usize = 8 << 20;

/// 合成的随机字节（xorshift，种子定死 ⇒ 两头算得出同一份）。
fn noise(seed: u64, n: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn budget() -> Budget {
    Budget::new(Instant::now() + WAIT, CancelToken::new())
}

/// 合成句柄：`refuse` ⇒ 开不成、对端拒（体 `no`）；别的 op ⇒ 开一对管，句柄那一头交给判据（`ends`）。
struct Fake {
    ends: mpsc::UnboundedSender<StreamEnd>,
    /// `hang` 那几下的撤单手柄（永远开不成，看期限到了有没有拨下它）。
    hung: Mutex<Vec<CancelToken>>,
}

impl Backends for Fake {
    fn call(
        &self,
        _origin: Origin,
        _op: Op,
        payload: Body,
        _view: Option<serde_json::Value>,
        _left: Duration,
        _cancel: CancelToken,
    ) -> BoxFuture<'static, Result<Body, CallError>> {
        async move { Ok(payload) }.boxed()
    }

    fn subscribe(
        &self,
        _origin: Origin,
        _kind: Kind,
        _from: Option<Cursor>,
    ) -> BoxStream<'static, Item> {
        futures::stream::empty().boxed()
    }

    fn stream(
        &self,
        _origin: Origin,
        op: Op,
        _payload: Body,
        _left: Duration,
        cancel: CancelToken,
    ) -> BoxFuture<'static, Result<StreamEnd, CallError>> {
        if op.0 == "hang" {
            lock(&self.hung).push(cancel);
            return futures::future::pending().boxed();
        }
        if op.0 == "refuse" {
            return async {
                Err(CallError::Peer {
                    why: PeerFault::Refused {
                        body: Body(b"no".to_vec()),
                    },
                })
            }
            .boxed();
        }
        let (mine, theirs) = pair(HANDLE_CAP);
        self.ends.send(mine).unwrap();
        async move { Ok(theirs) }.boxed()
    }
}

/// 不接「流」的句柄（`Backends::stream` 用默认那一份）。
struct NoStream;

impl Backends for NoStream {
    fn call(
        &self,
        _origin: Origin,
        _op: Op,
        payload: Body,
        _view: Option<serde_json::Value>,
        _left: Duration,
        _cancel: CancelToken,
    ) -> BoxFuture<'static, Result<Body, CallError>> {
        async move { Ok(payload) }.boxed()
    }

    fn subscribe(
        &self,
        _origin: Origin,
        _kind: Kind,
        _from: Option<Cursor>,
    ) -> BoxStream<'static, Item> {
        futures::stream::empty().boxed()
    }
}

fn fake() -> (Arc<Fake>, mpsc::UnboundedReceiver<StreamEnd>) {
    let (ends, rx) = mpsc::unbounded_channel();
    (
        Arc::new(Fake {
            ends,
            hung: Mutex::default(),
        }),
        rx,
    )
}

/// 路由器起在一条回环上，返回「客户端那一端」的原始字节流与路由器那个任务。
fn router(b: Arc<dyn Backends>, frame: usize) -> (DuplexStream, tokio::task::JoinHandle<Ended>) {
    let (ours, theirs) = duplex(FRAME);
    let (rd, wr) = tokio::io::split(theirs);
    (ours, tokio::spawn(serve(rd, wr, Terms { frame }, b)))
}

/// 真客户端接真路由器。
fn loopback(b: Arc<dyn Backends>) -> (Client, tokio::task::JoinHandle<Ended>) {
    let (ours, task) = router(b, FRAME);
    let (rd, wr) = tokio::io::split(ours);
    (Client::over(rd, wr, FRAME), task)
}

async fn within<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(WAIT, f).await.expect("该发生的没发生")
}

/// 收到一共 `n` 字节为止（中途收到结束 ⇒ 红）。
async fn take(rx: &mut crate::chan::wire::StreamRx, n: usize) -> Vec<u8> {
    let mut got = Vec::with_capacity(n);
    while got.len() < n {
        match within(rx.recv()).await {
            Some(Piece::Bytes(b)) => got.extend_from_slice(&b.0),
            other => panic!("收到 {} 字节时流就停了：{other:?}", got.len()),
        }
    }
    assert_eq!(got.len(), n, "多收了");
    got
}

/// 一段一段写完（段长故意不整齐，跨帧 · 跨额度切）。
async fn put_all(tx: &crate::chan::wire::StreamTx, data: &[u8]) {
    for c in data.chunks(100_003) {
        tx.send(Body(c.to_vec())).await.expect("对端还开着");
    }
}

/// 双向各送 8 MiB 随机字节 ⇒ 两头逐字节相等；之后客户端关 ⇒ 句柄那头恰好收一次「好好关了」，之后再没有。
#[tokio::test]
async fn eight_mib_each_way_arrive_byte_for_byte() {
    let (f, mut ends) = fake();
    let (client, _task) = loopback(f);
    let near = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body(b"open-args".to_vec()),
        32 * 1024,
        budget(),
    ))
    .await
    .expect("开得成");
    let far = within(ends.recv()).await.unwrap();
    let (a, b) = (noise(1, MIB8), noise(2, MIB8));
    let StreamEnd {
        tx: ntx,
        rx: mut nrx,
    } = near;
    let StreamEnd {
        tx: ftx,
        rx: mut frx,
    } = far;
    let (a2, b2) = (a.clone(), b.clone());
    let up = tokio::spawn(async move {
        put_all(&ntx, &a2).await;
        ntx
    });
    let down = tokio::spawn(async move {
        put_all(&ftx, &b2).await;
        ftx
    });
    let at_far = tokio::spawn(async move {
        let got = take(&mut frx, MIB8).await;
        (got, frx)
    });
    let got_near = take(&mut nrx, MIB8).await;
    let (got_far, mut frx) = within(at_far).await.unwrap();
    assert!(got_near == b, "客户端收到的与句柄发的不逐字节相等");
    assert!(got_far == a, "句柄收到的与客户端发的不逐字节相等");
    let ntx = within(up).await.unwrap();
    let _ftx = within(down).await.unwrap();

    ntx.shut(Ok(()));
    assert!(matches!(within(frx.recv()).await, Some(Piece::End(Ok(())))));
    assert!(within(frx.recv()).await.is_none(), "结束只给一次");
}

/// 路由器给客户端的头一回额度就是「开成了」；客户端给 64 KiB 不续 ⇒ 句柄那头写再多，线上也恰好停在 64 KiB；
/// 再给 1 字节 ⇒ 恰好再来 1 字节；每一帧体不过宿主交的帧上限。
#[tokio::test]
async fn sender_stops_at_the_credit_it_was_given() {
    const SMALL: usize = 4096;
    let (f, mut ends) = fake();
    let (mut c, _task) = router(f, SMALL);
    let head = Head::Stream {
        id: 1,
        origin: Origin::local(),
        op: "screen".into(),
        left: WAIT,
        credit: 64 * 1024,
    };
    write_frame(&mut c, &head, b"").await.unwrap();
    let (h, _) = within(read_frame(&mut c, FRAME)).await.unwrap();
    assert!(
        matches!(h, Head::Credit { id: 1, bytes } if bytes > 0),
        "{h:?}"
    );
    let far = within(ends.recv()).await.unwrap();
    let StreamEnd { tx: ftx, rx: _frx } = far;
    let _src = tokio::spawn(async move { put_all(&ftx, &noise(3, MIB8)).await });

    let mut seen = 0usize;
    while seen < 64 * 1024 {
        let (h, body) = within(read_frame(&mut c, FRAME)).await.unwrap();
        assert!(matches!(h, Head::Bytes { id: 1 }), "{h:?}");
        assert!(body.len() <= SMALL, "一帧 {} 字节，过了帧上限", body.len());
        seen += body.len();
    }
    assert_eq!(seen, 64 * 1024, "越过了额度");
    write_frame(&mut c, &Head::Credit { id: 1, bytes: 1 }, b"")
        .await
        .unwrap();
    let (h, body) = within(read_frame(&mut c, FRAME)).await.unwrap();
    assert!(matches!(h, Head::Bytes { id: 1 }), "{h:?}");
    assert_eq!(body.len(), 1, "多给 1 字节额度 ⇒ 恰好再来 1 字节");
}

/// 对端（句柄那头）带原因关 ⇒ 客户端这头恰好收一次结束、原因原样（`Refused` 的体也在），之后再没有、也写不进。
#[tokio::test]
async fn peer_shut_arrives_once_with_its_reason() {
    let (f, mut ends) = fake();
    let (client, _task) = loopback(f);
    let near = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await
    .unwrap();
    let far = within(ends.recv()).await.unwrap();
    let why = CallError::Peer {
        why: PeerFault::Refused {
            body: Body(b"\x00bye".to_vec()),
        },
    };
    far.tx.shut(Err(why.clone()));
    let StreamEnd {
        tx: ntx,
        rx: mut nrx,
    } = near;
    match within(nrx.recv()).await {
        Some(Piece::End(Err(e))) => assert_eq!(e, why),
        other => panic!("{other:?}"),
    }
    assert!(within(nrx.recv()).await.is_none(), "结束只给一次");
    assert!(matches!(ntx.send(Body(b"x".to_vec())).await, Err(Gone)));
}

/// 客户端把自己那一端整个丢掉 ⇒ 句柄那头收一次「本侧撤了」。
#[tokio::test]
async fn dropping_the_end_reads_as_cancelled_on_the_other_side() {
    let (f, mut ends) = fake();
    let (client, _task) = loopback(f);
    let near = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await
    .unwrap();
    let mut far = within(ends.recv()).await.unwrap();
    drop(near);
    match within(far.rx.recv()).await {
        Some(Piece::End(Err(e))) => assert_eq!(e, OursFault::Cancelled.into()),
        other => panic!("{other:?}"),
    }
}

/// 连接断了 ⇒ 客户端这头收一次「断在读那一跳」，句柄那头也收一次结束。
#[tokio::test]
async fn a_dropped_connection_ends_both_sides_once() {
    let (f, mut ends) = fake();
    let (client, task) = loopback(f);
    let mut near = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await
    .unwrap();
    let mut far = within(ends.recv()).await.unwrap();
    task.abort();
    match within(near.rx.recv()).await {
        Some(Piece::End(Err(CallError::Hop { at, reach, why }))) => {
            assert_eq!(
                (at.idx, at.tag, reach, why),
                (0, "read", Reach::Unknown, HopFault::Dropped)
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(within(near.rx.recv()).await.is_none());
    assert!(matches!(
        within(far.rx.recv()).await,
        Some(Piece::End(Err(_)))
    ));
    assert!(within(far.rx.recv()).await.is_none());
}

/// 开不成：句柄拒 ⇒ 原因原样；句柄不接「流」⇒ `Peer{Unsupported}`。
#[tokio::test]
async fn an_open_the_handle_cannot_serve_fails_with_its_reason() {
    let (f, _ends) = fake();
    let (client, _task) = loopback(f);
    let r = within(client.stream(
        &Origin::local(),
        &Op("refuse".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await;
    assert_eq!(
        r.err(),
        Some(CallError::Peer {
            why: PeerFault::Refused {
                body: Body(b"no".to_vec())
            }
        })
    );
    let (client, _task) = loopback(Arc::new(NoStream));
    let r = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await;
    assert_eq!(
        r.err(),
        Some(CallError::Peer {
            why: PeerFault::Unsupported
        })
    );
}

/// 客户端越过路由器给的额度 ⇒ 路由器回 `Shut{Ours(Broken)}`，句柄那头也收一次 `Ours{Broken}`。
#[tokio::test]
async fn bytes_beyond_the_credit_break_the_stream_on_both_sides() {
    let (f, mut ends) = fake();
    let (mut c, _task) = router(f, FRAME);
    let head = Head::Stream {
        id: 7,
        origin: Origin::local(),
        op: "screen".into(),
        left: WAIT,
        credit: 4096,
    };
    write_frame(&mut c, &head, b"").await.unwrap();
    let (h, _) = within(read_frame(&mut c, FRAME)).await.unwrap();
    let Head::Credit { id: 7, bytes } = h else {
        panic!("{h:?}")
    };
    let mut far = within(ends.recv()).await.unwrap();
    let over = [0u8].repeat(usize::try_from(bytes).unwrap() + 1);
    write_frame(&mut c, &Head::Bytes { id: 7 }, &over)
        .await
        .unwrap();
    let (h, _) = within(read_frame(&mut c, FRAME)).await.unwrap();
    assert!(
        matches!(
            h,
            Head::Shut {
                id: 7,
                err: Some(WireErr::Ours(OursFault::Broken))
            }
        ),
        "{h:?}"
    );
    match within(far.rx.recv()).await {
        Some(Piece::End(Err(e))) => assert_eq!(e, OursFault::Broken.into()),
        other => panic!("{other:?}"),
    }
}

/// 客户端：开那一下过了期限（对面扮路由器、一声不吭）⇒ `Hop{0 wait, Sent, Overrun}`，并补一帧 `Shut{Ours(Cancelled)}`。
#[tokio::test]
async fn an_open_past_its_budget_overruns_and_withdraws() {
    let (ours, mut theirs) = duplex(FRAME);
    let (rd, wr) = tokio::io::split(ours);
    let client = Client::over(rd, wr, FRAME);
    let short = Budget::new(
        Instant::now() + Duration::from_millis(200),
        CancelToken::new(),
    );
    let open = tokio::spawn(async move {
        client
            .stream(
                &Origin::local(),
                &Op("screen".into()),
                Body::default(),
                4096,
                short,
            )
            .await
    });
    let (h, _) = within(read_frame(&mut theirs, FRAME)).await.unwrap();
    let Head::Stream { id, credit, .. } = h else {
        panic!("{h:?}")
    };
    assert_eq!(credit, 4096, "开的那一下就给出本端的额度");
    match within(open).await.unwrap() {
        Err(CallError::Hop { at, reach, why }) => {
            assert_eq!(
                (at.idx, at.tag, reach, why),
                (0, "wait", Reach::Sent, HopFault::Overrun)
            );
        }
        other => panic!("{:?}", other.err()),
    }
    let (h, _) = within(read_frame(&mut theirs, FRAME)).await.unwrap();
    assert_eq!(
        h,
        Head::Shut {
            id,
            err: Some(WireErr::Ours(OursFault::Cancelled))
        }
    );
}

/// 路由器：句柄那一下过了「还剩多少」⇒ 回 `Shut{Hop{1 wait, Unknown, Overrun}}`，句柄的撤单手柄被拨下。
#[tokio::test]
async fn a_handle_past_its_left_is_withdrawn() {
    let (f, _ends) = fake();
    let (mut c, _task) = router(f.clone(), FRAME);
    let head = Head::Stream {
        id: 3,
        origin: Origin::local(),
        op: "hang".into(),
        left: Duration::from_millis(100),
        credit: 4096,
    };
    write_frame(&mut c, &head, b"").await.unwrap();
    let (h, _) = within(read_frame(&mut c, FRAME)).await.unwrap();
    assert_eq!(
        h,
        Head::Shut {
            id: 3,
            err: Some(WireErr::Hop {
                idx: 1,
                tag: "wait".into(),
                reach: Reach::Unknown,
                why: HopFault::Overrun
            })
        }
    );
    let token = lock(&f.hung).first().cloned().expect("句柄该被问过");
    assert!(token.is_cancelled());
}

/// 写完、好好关、再把整个端丢掉（函数结束时的自然顺序）⇒ 对端收齐全部字节，再恰好一次 `End(Ok)`：
/// 丢掉读的那一半只说本端不再收，不连带截掉还没发出去的尾巴、也不把原因改成「撤了」。
#[tokio::test]
async fn shut_then_drop_still_delivers_the_tail_and_the_reason() {
    let (f, mut ends) = fake();
    let (client, _task) = loopback(f);
    let near = within(client.stream(
        &Origin::local(),
        &Op("screen".into()),
        Body::default(),
        4096,
        budget(),
    ))
    .await
    .unwrap();
    let mut far = within(ends.recv()).await.unwrap();
    // 比路由器那头的缓冲（句柄那对管）大、句柄先不读 ⇒ 关的那一下尾巴还压在客户端这一侧等额度。
    let data = noise(4, 18 * 1024);
    let sent = data.clone();
    let writer = tokio::spawn(async move {
        put_all(&near.tx, &sent).await;
        near.tx.shut(Ok(()));
        drop(near);
    });
    within(writer).await.unwrap();
    let got = take(&mut far.rx, data.len()).await;
    assert!(got == data, "尾巴丢了或变了");
    assert!(matches!(
        within(far.rx.recv()).await,
        Some(Piece::End(Ok(())))
    ));
}

/// 同一个编号还开着又来一次 ⇒ 这条连接结束，原因是类型（哪个编号重了），不是一句人话（只进宿主的日志）。
#[tokio::test]
async fn a_reused_id_ends_the_connection_with_a_typed_reason() {
    let (f, _ends) = fake();
    let (mut c, task) = router(f, FRAME);
    let head = Head::Stream {
        id: 5,
        origin: Origin::local(),
        op: "hang".into(),
        left: WAIT,
        credit: 4096,
    };
    write_frame(&mut c, &head, b"").await.unwrap();
    write_frame(&mut c, &head, b"").await.unwrap();
    let ended = within(task).await.unwrap();
    let Ended::Broken(Broke::Reused { id }) = ended else {
        panic!("{ended:?}")
    };
    assert_eq!(id, 5);
}
