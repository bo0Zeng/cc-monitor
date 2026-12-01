//! 通道 · **路由器**：一条已经接进来的连接 ⇒ 按 `origin` 把 `call` / `subscribe` 转给注入的句柄。
//! 谁能连上由宿主那一侧的系统给（今天是 monitor 起的窗口进程的父子管道），本文件不认证、没有钥匙。
//!
//! # 🔴 纯路由器：它**不做**的事，逐条
//!
//! - **不起进程、不接管子**（`C5`）：宿主把那一对读写半边交给 [`serve`]。
//! - **不读盘、不读环境变量**（`C4`）：帧长上限在 [`Terms`] 里，由宿主交进来。
//! - **不解释 `op` / `kind` / 载荷**（`C1`）：它们只被原样交给 [`Backends`]。
//!   「这个 `origin` 今天由谁服务」「那台机器看不看得见」也不在这里判 —— 那是句柄的活。
//! - **不排队、不重试**（通信层不知道重发一次安不安全）。
//!
//! # 它做的事
//!
//! 1. **配对**：客户端给每个 `call` / `subscribe` 一个编号，路由器只拿它配对应答。
//! 2. **撤单**：`Cancel{id}` / `Stop{id}` / 连接断开 ⇒ 对应的撤单手柄拨下去（句柄那一侧是尽力）。
//! 3. **期限执行**（「执行归通信层」）：线上来的是「还剩多少」，路由器按它给
//!    句柄的那一跳装一个上界；超了回 `Hop{at: 第 1 跳 wait, reach: Unknown, why: Overrun}`。
//!    🔴 路由器**不造**绝对时刻往下传 —— 它交给句柄的就是那段「还剩多少」。
//! 4. **背压**（级 1）：订阅流按客户端给的 credit（`want`）取，credit 用完就**不取**，
//!    句柄那一侧的流于是被回推；**零处丢弃**，也就不需要 `Gap`（`Gap` 只在句柄自己丢了时由它原位给出）。
//!
//! # 买到什么
//!
//! - 一条**进程外**的前端第一次能用 `call` / `subscribe` 两个动作走到后端，
//!   而路由器身上零业务、零读盘、零起进程、零期限常量（十一条判据现打）。
//!
//! # 买不到什么
//!
//! - **不买「那个 `origin` 真的有人服务」** —— 句柄说没有，就是 `Hop{第 1 跳 open, NotSent, Unreachable}`。
//! - **不买对端撤活成功**（只是尽力）。
//! - **不买连接级重连** —— 这条连接一断，客户端那一侧的订阅得到 `Unseen`，之后不会自己回来；
//!   重起归起外部前端的那一方（宿主），不归本文件。

use super::wire::{
    emit_to_wire, err_to_wire, item_to_wire, read_frame, shut_from_wire, shut_to_wire, write_frame,
    Body, By, CallError, CancelToken, Cursor, Emit, Flows, Head, HopFault, HopId, Item, Kind, Link,
    Offer, Op, Origin, OursFault, PeerFault, Reach, ReadFault, StreamEnd,
};
use copy_core::discard::{Discard, Why};
use futures::future::BoxFuture;
use futures::stream::{BoxStream, StreamExt};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, Semaphore};

/// 宿主注入的**后端句柄** —— 路由器按 `origin` 把两个动作交给它。
///
/// 🔴 `left` 是**这一跳还剩多少**，不是绝对时刻：跨进程那一段线上传的就是它，
/// 句柄拿它给自己的下一跳装期限。路由器自己另外按同一个值装了一个上界。
pub trait Backends: Send + Sync {
    /// 一次性请求。失败一定是一个 `CallError`，不许回一个空答案冒充。
    /// `view`：出口的声明（`Head::Call.view`），原样交给句柄、由它搬进后端的请求信封；路由器不读它。
    fn call(
        &self,
        origin: Origin,
        op: Op,
        payload: Body,
        view: Option<serde_json::Value>,
        left: Duration,
        cancel: CancelToken,
    ) -> BoxFuture<'static, Result<Body, CallError>>;

    /// 订阅。**不返回 `Result`**：看不见的机器在流里给 `Unseen`。
    /// 句柄的流**应当**以 `Closed` 结尾；没说 `Closed` 就结束了，路由器补一个 `Closed{Ours(Broken)}`。
    fn subscribe(
        &self,
        origin: Origin,
        kind: Kind,
        from: Option<Cursor>,
    ) -> BoxStream<'static, Item>;
    /// 那台机器的能力事实（`Offer`）的一份拷贝。`None` = 今天没有控制通道（默认）。
    fn offer(&self, _origin: &Origin) -> Option<Offer> {
        None
    }

    /// 开一条流：开成 ⇒ 交回句柄那一侧造的一对里给路由器的那一端（[`super::wire::pair`]），路由器把它接到连接上；
    /// 开不成 ⇒ 那个 `CallError`。`left` · `cancel` 与 `call` 同义，只管开那一下。默认 ⇒ 这个句柄不接流（`Peer{Unsupported}`）。
    fn stream(
        &self,
        _origin: Origin,
        _op: Op,
        _payload: Body,
        _left: Duration,
        _cancel: CancelToken,
    ) -> BoxFuture<'static, Result<StreamEnd, CallError>> {
        Box::pin(async {
            Err(CallError::Peer {
                why: PeerFault::Unsupported,
            })
        })
    }
}

/// 回环那条的介质：流要写的三样换成帧、进写队列（与别的帧同一条队列，按序）。
struct Wire(mpsc::Sender<Out>);

impl Link for Wire {
    fn emit(&self, id: u64, what: Emit) -> BoxFuture<'static, bool> {
        let tx = self.0.clone();
        Box::pin(async move { tx.send(emit_to_wire(id, what)).await.is_ok() })
    }
}

/// 宿主交进来的全部条件（`C4`：一个都不由路由器自己去拿）。
#[derive(Clone)]
pub struct Terms {
    /// 帧头 / 帧体各自的字节上限。
    pub frame: usize,
}

/// 一条连接为什么结束了（给宿主记一行日志用）。
#[derive(Debug)]
pub enum Ended {
    /// 对面正常走了。
    Left,
    /// 对面没按协议说话，或读写出错。装的是类型，不是人话：宿主记日志时照 `Debug` 打。
    Broken(Broke),
}

/// 连接坏在哪（[`Ended::Broken`]）。
#[derive(Debug)]
pub enum Broke {
    /// 读到一半断了 / 读出错。
    Read(std::io::ErrorKind),
    /// 帧长过了上限，或头解不出来（拆帧那一层给的那一句，取自文案表）。
    Frame(String),
    /// 编号还在飞（在等答的 · 开着的流）又来了一次：客户端的编号必须在连接内唯一。
    Reused { id: u64 },
    /// 客户端发来了一帧只该由路由器发的头。
    RouterHead,
}

/// 写出去的一帧。
type Out = (Head, Vec<u8>);

/// 在飞的那些编号 ⇒ 各自的撤单手柄。
type Inflight = Arc<Mutex<HashMap<u64, Slot>>>;

/// 一个编号上挂着的东西。
struct Slot {
    cancel: CancelToken,
    /// 订阅才有：它的 credit。
    credit: Option<Arc<Semaphore>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// **服务一条已经接进来的连接**，直到它结束。
///
/// 宿主把那一对读写半边交进来（`C5`）；每条连接各跑一份，彼此不共享状态。
pub async fn serve<R, W>(mut rd: R, mut wr: W, terms: Terms, backends: Arc<dyn Backends>) -> Ended
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    // ── ② 写出去的一律经这一条队列（只有写任务碰写半边，帧不会交错）。
    //    队列满了发送方**等**（回推），不丢。
    let (tx, mut rx) = mpsc::channel::<Out>(16);
    let writer = tokio::spawn(async move {
        while let Some((head, body)) = rx.recv().await {
            if write_frame(&mut wr, &head, &body).await.is_err() {
                break;
            }
        }
    });

    // ── ③ 读循环：配对、撤单、credit。
    let inflight: Inflight = Arc::new(Mutex::new(HashMap::new()));
    let flows = Flows::new(Arc::new(Wire(tx.clone())), terms.frame);
    // 本函数无论怎么结束（正常返回，或宿主把这个 future 整个丢掉），收尾都由它做。
    let _teardown = Teardown {
        inflight: Arc::clone(&inflight),
        flows: flows.clone(),
        writer,
    };
    let ended = loop {
        let (head, body) = match read_frame(&mut rd, terms.frame).await {
            Ok(f) => f,
            Err(ReadFault::Eof) => break Ended::Left,
            Err(ReadFault::Io(e)) => break Ended::Broken(Broke::Read(e.kind())),
            Err(ReadFault::Bad(why)) => break Ended::Broken(Broke::Frame(why)),
        };
        match head {
            Head::Call {
                id,
                origin,
                op,
                left,
                view,
            } => {
                let cancel = match open_slot(&inflight, &flows, id, None) {
                    Ok(c) => c,
                    Err(e) => break e,
                };
                let call = backends.call(origin, Op(op), Body(body), view, left, cancel.clone());
                tokio::spawn(run_call(
                    id,
                    call,
                    left,
                    cancel,
                    tx.clone(),
                    inflight.clone(),
                ));
            }
            Head::Subscribe {
                id,
                origin,
                kind,
                from,
                want,
            } => {
                let credit = Arc::new(Semaphore::new(want as usize));
                let cancel = match open_slot(&inflight, &flows, id, Some(credit.clone())) {
                    Ok(c) => c,
                    Err(e) => break e,
                };
                let stream = backends.subscribe(origin, Kind(kind), from);
                tokio::spawn(pump(
                    id,
                    stream,
                    credit,
                    cancel,
                    tx.clone(),
                    inflight.clone(),
                ));
            }
            Head::OfferOf { id, origin } => {
                // 原样转交：体是那份 `Option<Offer>` 的 JSON，路由器不读它。
                let body = serde_json::to_vec(&backends.offer(&origin)).unwrap_or_default();
                let tx = tx.clone();
                tokio::spawn(async move { tx.send((Head::Done { id }, body)).await.ok() });
            }
            Head::Cancel { id } | Head::Stop { id } => {
                // 已经答完的编号再撤是合法的（竞态），什么都不用做。
                if let Some(slot) = lock(&inflight).get(&id) {
                    slot.cancel.cancel();
                }
            }
            Head::Want { id, more } => {
                if let Some(credit) = lock(&inflight).get(&id).and_then(|s| s.credit.clone()) {
                    credit.add_permits(more as usize);
                }
            }
            Head::Stream {
                id,
                origin,
                op,
                left,
                credit,
            } => {
                let cancel = match open_slot(&inflight, &flows, id, None) {
                    Ok(c) => c,
                    Err(e) => break e,
                };
                let open = backends.stream(origin, Op(op), Body(body), left, cancel.clone());
                tokio::spawn(run_open(
                    id,
                    open,
                    left,
                    cancel,
                    credit,
                    flows.clone(),
                    tx.clone(),
                    inflight.clone(),
                ));
            }
            Head::Bytes { id } => flows.bytes(id, Body(body)),
            Head::Credit { id, bytes } => flows.credit(id, bytes),
            Head::Shut { id, err } => {
                if flows.has(id) {
                    flows.shut(id, shut_from_wire(err, body));
                } else if let Some(slot) = lock(&inflight).get(&id) {
                    // 还在开：撤掉开的那一下（开成之后 `run_open` 看见撤了，当场关）。
                    slot.cancel.cancel();
                }
            }
            Head::Done { .. } | Head::Failed { .. } | Head::Next { .. } => {
                break Ended::Broken(Broke::RouterHead);
            }
        }
    };

    // ── ④ 连接没了：收尾交给 `_teardown` 的析构（见 [`Teardown`]）。
    ended
}

/// 一条连接的收尾：所有在飞的一律本地撤单（句柄那一侧尽力停）＋ 写任务直接收掉。
///
/// 🔴 写成析构而不是 [`serve`] 末尾的几行：宿主把 `serve` 这个 future **整个丢掉**时
/// （运行时关停、任务被 abort），末尾那几行根本不跑 —— 而写任务与句柄那一侧的活
/// 是另外 `spawn` 出去的，没人收它们就一直握着这条连接的写半边。
/// 写任务**不等排空**：对面已经走了（或说了坏话），没有哪一帧还值得送；
/// 而一个「不读也不关」的对面会让排空那一下永远等下去。
struct Teardown {
    inflight: Inflight,
    flows: Flows,
    writer: tokio::task::JoinHandle<()>,
}

impl Drop for Teardown {
    fn drop(&mut self) {
        for slot in lock(&self.inflight).values() {
            slot.cancel.cancel();
        }
        // 句柄那头的每条流恰好收一次结束：客户端那一跳断了。
        self.flows.lost(&dropped());
        self.writer.abort();
    }
}

/// 客户端那一跳（第 0 跳）断了：流在句柄那头收的那一句。
fn dropped() -> CallError {
    CallError::Hop {
        at: HopId {
            idx: 0,
            tag: "read",
        },
        reach: Reach::Unknown,
        why: HopFault::Dropped,
    }
}

/// 登记一个编号。已在飞（连同开成了的流）⇒ 这条连接按「对面没按协议说话」结束（客户端的编号必须在连接内唯一）。
fn open_slot(
    inflight: &Inflight,
    flows: &Flows,
    id: u64,
    credit: Option<Arc<Semaphore>>,
) -> Result<CancelToken, Ended> {
    let mut map = lock(inflight);
    if map.contains_key(&id) || flows.has(id) {
        return Err(Ended::Broken(Broke::Reused { id }));
    }
    let cancel = CancelToken::new();
    map.insert(
        id,
        Slot {
            cancel: cancel.clone(),
            credit,
        },
    );
    Ok(cancel)
}

/// 句柄那一跳超了期限：拨下它的撤单手柄，回那一格。
fn overrun(cancel: &CancelToken) -> CallError {
    cancel.cancel();
    CallError::Hop {
        at: HopId {
            idx: 1,
            tag: "wait",
        },
        reach: Reach::Unknown,
        why: HopFault::Overrun,
    }
}

/// 句柄那一跳的**期限执行 ＋ 本地撤单** —— 一次 `call` 在第 1 跳上的全部结局。
///
/// 从 [`run_call`] 里抽出来，让第二条进来的路（webview 那一侧，`chan/webview.rs`）
/// **用同一份**：两处各写一份 `timeout(left, …)` ＋「超了拨撤单、回 `Hop{1 wait, Unknown, Overrun}`」，
/// 迟早一份改了另一份没改（`D1`：一个判定只有一个家）。它不认识帧、编号、连接 —— 只认句柄那一跳。
pub async fn settle<T>(
    call: BoxFuture<'static, Result<T, CallError>>,
    left: Duration,
    cancel: CancelToken,
) -> Result<T, CallError> {
    tokio::select! {
        r = tokio::time::timeout(left, call) => match r {
            Ok(r) => r,
            // 句柄那一跳在「还剩多少」之内没回来：它收到了没有、做了没有，路由器都不知道。
            // 它的撤单手柄同时拨下去（对端撤活，尽力）—— 客户端随后补发的那一帧撤单
            // 到的时候这个编号已经摘掉了，不靠这一下就没人通知句柄。
            Err(_elapsed) => Err(overrun(&cancel)),
        },
        () = cancel.cancelled() => Err(OursFault::Cancelled.into()),
    }
}

/// 跑一次 `call` 并把结局送回去。
async fn run_call(
    id: u64,
    call: BoxFuture<'static, Result<Body, CallError>>,
    left: Duration,
    cancel: CancelToken,
    tx: mpsc::Sender<Out>,
    inflight: Inflight,
) {
    let outcome = settle(call, left, cancel).await;
    lock(&inflight).remove(&id);
    let out = match outcome {
        Ok(body) => (Head::Done { id }, body.0),
        Err(e) => {
            let (err, body) = err_to_wire(e);
            (Head::Failed { id, err }, body)
        }
    };
    // 连接已经没了 ⇒ 写不出去；这一格的结局本来也没人收了。
    tx.send(out).await.discard(Why::PeerGone);
}

/// 开一条流：期限与撤单照 `call` 那一份（[`settle`]）。开成 ⇒ 先回头一回额度（＝ 开成了），再把句柄那一端接到连接上；
/// 开不成 ⇒ 回 `Shut` 带原因。
#[expect(
    clippy::too_many_arguments,
    reason = "开一条流要的几样各是一格，捆成结构体也只在这一处拆开"
)]
async fn run_open(
    id: u64,
    open: BoxFuture<'static, Result<StreamEnd, CallError>>,
    left: Duration,
    cancel: CancelToken,
    credit: u64,
    flows: Flows,
    tx: mpsc::Sender<Out>,
    inflight: Inflight,
) {
    match settle(open, left, cancel.clone()).await {
        Ok(end) => {
            let granted = end.tx.reserve_now();
            // 先记账、再回「开成了」、再起往外发的任务：客户端一见额度就会写，早到的字节与额度要认得；
            // 往外的字节又不许抢在「开成了」前头。连接已经没了 ⇒ `register` 当场照那一句关。
            let parked = flows.register(id, end, credit, granted);
            lock(&inflight).remove(&id);
            let Some(parked) = parked else { return };
            if tx
                .send((Head::Credit { id, bytes: granted }, Vec::new()))
                .await
                .is_err()
            {
                flows.shut(id, Err(dropped()));
                return;
            }
            parked.start();
            if cancel.is_cancelled() {
                // 开成的那一下客户端已经说了关：照它关（对端已经关了，不再回）。
                flows.shut(id, Err(OursFault::Cancelled.into()));
            }
        }
        Err(e) => {
            lock(&inflight).remove(&id);
            let (err, body) = shut_to_wire(Err(e));
            tx.send((Head::Shut { id, err }, body))
                .await
                .discard(Why::PeerGone);
        }
    }
}

/// 按 credit 把句柄的流抽到连接上。credit 用完就停下不取 —— 回推给句柄那一侧。
async fn pump(
    id: u64,
    mut stream: BoxStream<'static, Item>,
    credit: Arc<Semaphore>,
    cancel: CancelToken,
    tx: mpsc::Sender<Out>,
    inflight: Inflight,
) {
    loop {
        let step = tokio::select! {
            permit = credit.acquire() => match permit {
                Ok(p) => {
                    p.forget();
                    tokio::select! {
                        next = stream.next() => Some(next),
                        () = cancel.cancelled() => None,
                    }
                }
                // 信号量只在被关时出错，本文件从不关它。
                Err(_closed) => None,
            },
            () = cancel.cancelled() => None,
        };
        let Some(next) = step else {
            // 客户端撤了订阅（或连接没了）：不再多发一格。
            break;
        };
        let item = next.unwrap_or(Item::Closed {
            by: By::Ours(OursFault::Broken),
        });
        let last = matches!(item, Item::Closed { .. });
        let (w, body) = item_to_wire(item);
        if tx.send((Head::Next { id, item: w }, body)).await.is_err() {
            break;
        }
        if last {
            break;
        }
    }
    lock(&inflight).remove(&id);
}

#[cfg(test)]
#[path = "../../../../tests/comms/inward/chan/router_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/comms/inward/chan/stream_tests.rs"]
mod stream_tests;
