//! 通道 · webview 那一侧的宿主：主界面（webview 里的 TS）经 Tauri IPC 说 `call` 的那一跳。主界面不在进程外，它与后端之间隔的是 Tauri IPC，
//! 用不着绑口、钥匙、拆帧、编号配对：
//!
//! ```text
//! webview (src/comms/inward/chan.ts)  ──Tauri IPC──▶  chan_call（本文件）──▶ router::settle ──▶ 注入的 Backends
//! 第 0 跳：webview ↔ monitor                                      第 1 跳：monitor ↔ 后端
//! ```
//!
//! 跳号与回环那条同一张读法表（`wire::HopId` 头注）。第 0 跳的期限 TS 那一侧换成还剩多少（过期交 0），本文件见 0 就不交句柄、一个字节都不发；第 1 跳的上界由 [`super::router::settle`] 执行（与回环那条同一份）。
//! 不是通信层成员（与 `host.rs` 同一条理由）：它碰 Tauri、按生产注入句柄（[`super::host::InboundBackends`]）、给「空白名」那一档当场拒；成员那一半是 TS 的 `src/comms/inward/chan.ts`。
//!
//! 载荷原样：请求体在 IPC 上是一个字节数组，应答走 `tauri::ipc::Response`（原样字节，TS 拿 `ArrayBuffer`）—— 两个方向都不把载荷当 JSON 读。
//! 失败时回 `{ err, body }`：`err` 是 [`super::wire::err_to_wire`] 给的线上形状（回环那条同一份），`body` 是 `Refused` 那份不透明体；TS 那侧按它解回三层。
//!
//! # `subscribe` 那一半
//!
//! ```text
//! webview (src/comms/inward/chan.ts)  ── chan_subscribe(origin, kind, from, want, id) ──▶ 本文件 ──▶ 注入的句柄（event_replay·rs）
//! events.ts 的流          ◀── Tauri 事件 `chan-items` {sub, items} ─────────── WebviewSink（emit_to 那个 webview）
//! ── chan_want(id, more) / chan_stop(id) ────────────▶
//! ```
//!
//! - 传输选 Tauri 事件，不选 `tauri::ipc::Channel`：前端那一条 queue 的顺序（行 · `ended` 格 · 宣告 …）靠「同一个 webview 上按 emit 先后执行」；
//!   `Channel` 的大消息走「先存、再让 JS `fetch` 回来」，会被之后 `eval` 出去的起停事件超车（Tauri 2.11.6 的 `ipc::channel` 模块）。
//! - 编号由 webview 那一侧给（每页从 1 起）：格可能先于 `chan_subscribe` 的应答到达，编号先登记在 TS 那侧才不丢。同一个 `(webview, 编号)` 再订一次 ⇒ 旧的那条作废（页面重载）。
//! - 体在这一跳是文本：Tauri 事件是 JSON，二进制过不来；体原样按 UTF-8 装成字符串（不解析、不改写），不是 UTF-8 ⇒ 那一格换成 `Closed{Ours(Broken)}`。
//! - 句柄只有一种：会话内容（`kind` 前缀 `session-lines`，[`crate::event_replay::SESSION_LINES_KIND`]）。认不出的 `kind` 原位回 `Closed{Peer(no_such_stream)}`。
//!
//! # 「流」那一半
//!
//! 一条流一条 `tauri::ipc::Channel`（`chan_stream`）：往 webview 去的字节 · 额度 · 结束都在这一条里按序到；webview 说的三样各一条命令
//! （`chan_stream_bytes` · `chan_stream_credit` · `chan_stream_shut`）。消息格式见下面「流」那一段（字节原样 · 额度与结束是一小段 JSON）。

use super::host::InboundBackends;
use super::router::{self, Backends};
use super::wire::{
    err_to_wire, Body, By, CallError, CancelToken, Cursor, HopFault, HopId, Item, Op, OursFault,
    Reach, WireErr,
};
use serde::Serialize;
use std::time::Duration;

/// 失败时交回 webview 的那一格：线上形状 ＋ `Refused` 的不透明体 ＋ 给人看的那一句（[`super::said::said`]）＋ 「复制详情」那几行（[`crate::detail`]：
/// 对端说「不行」⇒ 那台写的那份（远端时「本机」那一行通道宿主已经补上，`InboundBackends::call`）；别的层 ⇒ 壳写）。
#[derive(Debug, Serialize)]
pub struct Fail {
    err: WireErr,
    body: Vec<u8>,
    said: String,
    detail: String,
}

pub(crate) fn fail(origin: &crate::origin::Origin, op: &str, e: CallError) -> Fail {
    let detail = match &e {
        CallError::Peer {
            why: super::wire::PeerFault::Refused { body },
        } => crate::detail::of_refusal_body(&body.0),
        other => crate::detail::of_channel(origin, op, other),
    };
    let said = super::said::said(&e, origin);
    let (err, body) = err_to_wire(e);
    Fail {
        err,
        body,
        said,
        detail,
    }
}

/// 经给定句柄走一次 `call`（第 1 跳）。判据用它喂合成句柄；生产由 [`chan_call`] 喂 [`InboundBackends`]。
/// 期限已过（`left` 为 0）⇒ 不碰句柄，答第 0 跳没发出去就超时。
pub(crate) async fn call_via(
    backends: &dyn Backends,
    origin: super::wire::Origin,
    op: String,
    payload: Vec<u8>,
    view: Option<serde_json::Value>,
    left: Duration,
) -> Result<Body, CallError> {
    if left.is_zero() {
        return Err(CallError::Hop {
            at: HopId {
                idx: 0,
                tag: "write",
            },
            reach: Reach::NotSent,
            why: HopFault::Overrun,
        });
    }
    let cancel = CancelToken::new();
    let fut = backends.call(origin, Op(op), Body(payload), view, left, cancel.clone());
    router::settle(fut, left, cancel).await
}

/// 主界面说 `call` 的那一条命令。`left_ms` = 这一跳还剩多少（TS 那侧由绝对时刻换算，过期交 0）。
/// `view` = 出口的声明（`chan.ts::call` 的那一格），原样交给句柄、进后端的请求信封；不进载荷。
///
/// 空白名当场按「用法错」拒（`Origin::route` 那道闸，同全仓吃 `Origin` 的命令）：
/// 空名交给句柄只会得到一句「没有控制通道」，那与真实原因（调用方没说哪台）毫无关系。
#[tauri::command]
pub async fn chan_call(
    origin: crate::origin::Origin,
    op: String,
    payload: Vec<u8>,
    view: Option<serde_json::Value>,
    left_ms: u64,
) -> Result<tauri::ipc::Response, Fail> {
    if origin.route("chan_call").is_err() {
        return Err(fail(&origin, &op, OursFault::Misuse.into()));
    }
    match call_via(
        &InboundBackends,
        origin.clone(),
        op.clone(),
        payload,
        view,
        Duration::from_millis(left_ms),
    )
    .await
    {
        Ok(body) => Ok(tauri::ipc::Response::new(body.0)),
        Err(e) => Err(fail(&origin, &op, e)),
    }
}

/// webview 手里那份能力事实：判断已在这边做完（`Offer` 的方法），TS 只查成员、不另算。
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct OfferView {
    /// 那台认的 op。
    ops: Vec<String>,
    /// `[op, 码, 那一句]`：这台做不到（码与那台事后会回的同一个；那一句是本机后端写好的置灰句，原样转）。
    unavailable: Vec<(String, String, String)>,
}

/// `Offer` ⇒ webview 那一份（照 op 的次序排，那一句原样转）。
pub fn offer_view(o: &super::wire::Offer) -> OfferView {
    let ops = o.ops().to_vec();
    OfferView {
        unavailable: ops
            .iter()
            .filter_map(|op| o.gap(op))
            .map(|u| (u.command.clone(), u.code.clone(), u.said.clone()))
            .collect(),
        ops,
    }
}

/// 主界面要那台机器的能力事实。与回环那条同一个句柄（`InboundBackends::offer`）；
/// `None` = 今天没有控制通道 / 空白名。
#[tauri::command]
pub fn chan_offer(origin: crate::origin::Origin) -> Option<OfferView> {
    origin.route("chan_offer").ok()?;
    InboundBackends.offer(&origin).as_ref().map(offer_view)
}

// ════════════════════════════════════════════════════════════════════════════
// `subscribe`
// ════════════════════════════════════════════════════════════════════════════

/// 交给 webview 的事件名（`src/comms/inward/chan.ts` 按窗口作用域听它；名字住 `ui_contract::events`，生成进 `shell-names.ts`）。
pub const ITEMS_EVENT: &str = crate::ui_contract::events::CHAN_ITEMS;

/// 流里一格在 webview 这一跳上的样子（`src/comms/inward/chan.ts::decodeItem` 按它解；跨语言金样
/// `tests/__fixtures__/chan-webview-items.golden.json`）。体是文本（见模块头注）。
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(crate) enum WebviewItem {
    Frame {
        seq: u64,
        body: String,
    },
    /// `to_seq` 缺 = 知道丢了、不知道丢到哪（`Item::Gap` 头注）。
    Gap {
        from_seq: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_seq: Option<u64>,
    },
    Unseen {
        idx: u8,
        tag: String,
        why: HopFault,
    },
    Seen {
        from: Option<Vec<u8>>,
    },
    ClosedByPeer {
        body: String,
    },
    ClosedByOurs {
        why: OursFault,
    },
}

/// 一次投递：哪条订阅 ＋ 一串格。
#[derive(Debug, Serialize)]
pub(crate) struct Delivery {
    pub sub: u64,
    pub items: Vec<WebviewItem>,
}

/// `Item` ⇒ webview 这一跳的格。体不是 UTF-8 ⇒ `Closed{Ours(Broken)}`（**穷尽**，`X1` 同一条纪律）。
pub(crate) fn webview_item(i: Item) -> WebviewItem {
    let broken = WebviewItem::ClosedByOurs {
        why: OursFault::Broken,
    };
    match i {
        Item::Frame { seq, body } => match String::from_utf8(body.0) {
            Ok(body) => WebviewItem::Frame { seq, body },
            Err(_) => broken,
        },
        Item::Gap { from_seq, to_seq } => WebviewItem::Gap { from_seq, to_seq },
        Item::Unseen { at, why } => WebviewItem::Unseen {
            idx: at.idx,
            tag: at.tag.to_string(),
            why,
        },
        Item::Seen { from } => WebviewItem::Seen {
            from: from.map(|c: Cursor| c.0),
        },
        Item::Closed { by: By::Peer(b) } => match String::from_utf8(b.0) {
            Ok(body) => WebviewItem::ClosedByPeer { body },
            Err(_) => broken,
        },
        Item::Closed { by: By::Ours(why) } => WebviewItem::ClosedByOurs { why },
    }
}

/// 生产的出口：`emit_to` 那个 webview（窗口作用域），与起停事件同一条投递队列。
pub struct WebviewSink(pub tauri::AppHandle);

impl crate::event_replay::ItemSink for WebviewSink {
    fn deliver(&self, label: &str, sub: u64, items: Vec<Item>) {
        use tauri::Emitter;
        let d = Delivery {
            sub,
            items: items.into_iter().map(webview_item).collect(),
        };
        // 目标必须是 `EventTarget::webview_window`（`INVARIANTS §22` 第 2 条：裸串目标命不中窗口作用域的监听）。
        let target = tauri::EventTarget::webview_window(label.to_string());
        if let Err(e) = self.0.emit_to(target, ITEMS_EVENT, &d) {
            tracing::warn!("通道：交格给 [{label}] 第 {sub} 条订阅失败：{e}");
        }
    }
}

/// 主界面说 `subscribe` 的那一条命令。**不回错**：说不了的在流里原位说。
/// `id` 由 webview 那一侧给（见模块头注）；`from` 是不透明游标（本句柄不支持，原位说用法错）。
#[tauri::command]
pub fn chan_subscribe(
    webview: tauri::Webview,
    origin: crate::origin::Origin,
    kind: String,
    from: Option<Vec<u8>>,
    want: u32,
    id: u64,
    replay: tauri::State<'_, std::sync::Arc<crate::event_replay::EventReplay>>,
) {
    // 空白名：`route` 那道闸拒 ⇒ 交给句柄一个空名，它原位回 `Closed{Ours(Misuse)}`（同 `chan_call` 那一格）。
    let origin = match origin.route("chan_subscribe") {
        Ok(_) => origin,
        Err(_) => crate::origin::Origin::named(String::new()),
    };
    replay.subscribe(webview.label(), id, &origin, &kind, from.map(Cursor), want);
}

/// 订阅方的 credit（累加）。
#[tauri::command]
pub fn chan_want(
    webview: tauri::Webview,
    id: u64,
    more: u32,
    replay: tauri::State<'_, std::sync::Arc<crate::event_replay::EventReplay>>,
) {
    replay.want(webview.label(), id, more);
}

/// 撤订阅（本地撤单）。
#[tauri::command]
pub fn chan_stop(
    webview: tauri::Webview,
    id: u64,
    replay: tauri::State<'_, std::sync::Arc<crate::event_replay::EventReplay>>,
) {
    replay.stop(webview.label(), id);
}

// ════════════════════════════════════════════════════════════════════════════
// 「流」：一条流一条 Channel
// ════════════════════════════════════════════════════════════════════════════
//
// webview 交来一条 `tauri::ipc::Channel`，这条流往 webview 去的全部（字节 · 额度 · 结束）都走它、按序到；webview 往这边说的三样
// （字节 · 额度 · 关）各是一条命令，按 `(webview, id)` 找这条流挂着的那一份 `Flows`。订阅照旧走事件（模块头注）。
//
// Channel 上的消息格式只住这里（TS 那一侧 `chan.ts::stream` 照它解）：字节 ⇒ 原样字节（`ArrayBuffer`，不过 JSON）；
// 额度 ⇒ `{"credit": n}`（webview 还能往这边写多少，累加）；结束 ⇒ `{"end": null}`（好好关了）/ `{"end": <Fail>}`（带原因关）。

/// Channel 上的一条（见上）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ToView {
    Bytes(Vec<u8>),
    Said(serde_json::Value),
}

/// 一条流往 webview 去的那一头：交一条消息，`false` ＝ Channel 没了。
type ToWebview = std::sync::Arc<dyn Fn(ToView) -> bool + Send + Sync>;

/// 一条流在这一跳的一帧体上限（壳那一段的缓冲，`stream::ROOM`）。
const STREAM_CHUNK: usize = super::stream::ROOM;

/// 此刻挂着的流：`(webview, id)` ⇒ 它那一份 `Flows`。
fn streams() -> std::sync::MutexGuard<
    'static,
    std::collections::HashMap<(String, u64), (u64, super::wire::Flows)>,
> {
    static STREAMS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, u64), (u64, super::wire::Flows)>>,
    > = std::sync::OnceLock::new();
    STREAMS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 每开一条流取一个号（进程内不重复）。
static NEXT_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// 介质没了那一句（页面重载 · 窗口关了 · Channel 发不出去）：第 0 跳读的那一头断了。
fn gone() -> CallError {
    CallError::Hop {
        at: HopId {
            idx: 0,
            tag: "read",
        },
        reach: Reach::Unknown,
        why: HopFault::Dropped,
    }
}

/// 表里那一格还是 `serial` 那一条 ⇒ 摘下交回；已被顶掉（同一个编号又开了一条）⇒ 不动。
fn take_own(key: &(String, u64), serial: u64) -> Option<super::wire::Flows> {
    let mut t = streams();
    match t.get(key) {
        Some((s, _)) if *s == serial => t.remove(key).map(|(_, f)| f),
        _ => None,
    }
}

/// 那个 webview 没了（页面重载 · 窗口关了）：它开着的每一条流当介质没了收掉（句柄那头恰好收一次结束，本机后端那条连接随之关）。
pub(crate) fn drop_streams(label: &str) {
    let gone_ones: Vec<super::wire::Flows> = {
        let mut t = streams();
        let keys: Vec<(String, u64)> = t.keys().filter(|(l, _)| l == label).cloned().collect();
        keys.into_iter()
            .filter_map(|k| t.remove(&k))
            .map(|(_, f)| f)
            .collect()
    };
    for f in gone_ones {
        f.lost(&gone());
    }
}

/// 一条流的介质：这条 Channel。关了（哪一头关都算）⇒ 从表里摘掉；发不出去 ⇒ 当介质没了。
struct ChannelLink {
    send: ToWebview,
    key: (String, u64),
    /// 这一条自己的号（同一个 `(webview, id)` 被顶掉之后，旧的那条只摘得掉它自己）。
    serial: u64,
    origin: crate::origin::Origin,
    op: String,
}

impl super::wire::Link for ChannelLink {
    fn emit(&self, _id: u64, what: super::wire::Emit) -> futures::future::BoxFuture<'static, bool> {
        use super::wire::Emit;
        let (msg, ended) = match what {
            Emit::Bytes(b) => (ToView::Bytes(b.0), false),
            Emit::Credit(n) => (ToView::Said(serde_json::json!({ "credit": n })), false),
            Emit::Shut(Ok(())) => (ToView::Said(serde_json::json!({ "end": null })), true),
            Emit::Shut(Err(e)) => (
                ToView::Said(serde_json::json!({ "end": fail(&self.origin, &self.op, e) })),
                true,
            ),
        };
        let ok = (self.send)(msg);
        if ended {
            take_own(&self.key, self.serial);
        } else if !ok {
            // Channel 没了（页面重载 · 窗口关了）：这条流当介质没了收掉，句柄那头恰好收一次结束。
            if let Some(f) = take_own(&self.key, self.serial) {
                f.lost(&gone());
            }
        }
        Box::pin(futures::future::ready(ok))
    }
}

/// 经给定句柄开一条流（第 1 跳），挂到 `send` 那条 Channel 上。判据用它喂合成句柄 ＋ 假 Channel；生产由 [`chan_stream`] 喂。
/// 开成 ⇒ 先经 Channel 发头一回额度、再起往外发的任务；开不成 ⇒ 那一份 [`Fail`]（同 `chan_call`）。
#[expect(
    clippy::too_many_arguments,
    reason = "开一条流要的几样各是一格，捆成结构体也只在这一处拆开"
)]
pub(crate) async fn stream_via(
    backends: &dyn Backends,
    label: &str,
    origin: crate::origin::Origin,
    op: String,
    payload: Vec<u8>,
    left: Duration,
    credit: u64,
    id: u64,
    send: ToWebview,
) -> Result<(), Fail> {
    if left.is_zero() {
        return Err(fail(
            &origin,
            &op,
            CallError::Hop {
                at: HopId {
                    idx: 0,
                    tag: "write",
                },
                reach: Reach::NotSent,
                why: HopFault::Overrun,
            },
        ));
    }
    let cancel = CancelToken::new();
    let opening = backends.stream(
        origin.clone(),
        Op(op.clone()),
        Body(payload),
        left,
        cancel.clone(),
    );
    let end = router::settle(opening, left, cancel)
        .await
        .map_err(|e| fail(&origin, &op, e))?;
    let key = (label.to_string(), id);
    let serial = NEXT_SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let link = std::sync::Arc::new(ChannelLink {
        send,
        key: key.clone(),
        serial,
        origin,
        op,
    });
    let flows = super::wire::Flows::new(link.clone(), STREAM_CHUNK);
    let granted = end.tx.reserve_now();
    // 先记账（webview 一见额度就会写）、再发额度、再起往外发的任务（字节不抢在额度前头）。
    let Some(parked) = flows.register(id, end, credit, granted) else {
        return Ok(());
    };
    // 同一个 `(webview, id)` 再开一次（页面重载）⇒ 旧的那条当介质没了收掉。
    if let Some((_, old)) = streams().insert(key, (serial, flows.clone())) {
        old.lost(&gone());
    }
    if !super::wire::Link::emit(&*link, id, super::wire::Emit::Credit(granted)).await {
        return Ok(());
    }
    parked.start();
    Ok(())
}

/// 那一条流挂着的 `Flows`（关了的 · 没有的 ⇒ `None`，迟到的话不理）。
fn flows_of(label: &str, id: u64) -> Option<super::wire::Flows> {
    streams()
        .get(&(label.to_string(), id))
        .map(|(_, f)| f.clone())
}

/// webview 往这条流写了一段字节（不超过它手上的额度；超了 ⇒ 两头 `Ours{Broken}`，`Flows` 判）。
pub(crate) fn stream_bytes(label: &str, id: u64, body: Vec<u8>) {
    if let Some(f) = flows_of(label, id) {
        f.bytes(id, Body(body));
    }
}

/// webview 给了额度（累加）。
pub(crate) fn stream_credit(label: &str, id: u64, more: u64) {
    if let Some(f) = flows_of(label, id) {
        f.credit(id, more);
    }
}

/// webview 关了这条流：`ok` ⇒ 好好关；否则 ⇒ 撤了（`Ours{Cancelled}`）。
pub(crate) fn stream_shut(label: &str, id: u64, ok: bool) {
    let flows = streams().remove(&(label.to_string(), id));
    if let Some((_, f)) = flows {
        f.shut(
            id,
            if ok {
                Ok(())
            } else {
                Err(OursFault::Cancelled.into())
            },
        );
    }
}

/// 主界面开一条流。`on` 是这条流往 webview 去的那一条 Channel（见上）；`credit` 是 webview 一开始能收多少字节；`id` 由 webview 给（每页从 1 起）。
/// 空白名当场按「用法错」拒（同 `chan_call`）。
#[expect(clippy::too_many_arguments, reason = "IPC 命令的实参即线上那几格")]
#[tauri::command]
pub async fn chan_stream(
    webview: tauri::Webview,
    origin: crate::origin::Origin,
    op: String,
    payload: Vec<u8>,
    left_ms: u64,
    credit: u64,
    id: u64,
    on: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), Fail> {
    if origin.route("chan_stream").is_err() {
        return Err(fail(&origin, &op, OursFault::Misuse.into()));
    }
    let send: ToWebview = std::sync::Arc::new(move |m: ToView| {
        let body = match m {
            ToView::Bytes(b) => tauri::ipc::InvokeResponseBody::Raw(b),
            ToView::Said(v) => tauri::ipc::InvokeResponseBody::Json(v.to_string()),
        };
        on.send(body).is_ok()
    });
    stream_via(
        &InboundBackends,
        webview.label(),
        origin,
        op,
        payload,
        Duration::from_millis(left_ms),
        credit,
        id,
        send,
    )
    .await
}

/// webview 往那一条流写一段字节。
#[tauri::command]
pub fn chan_stream_bytes(webview: tauri::Webview, id: u64, body: Vec<u8>) {
    stream_bytes(webview.label(), id, body);
}

/// webview 给那一条流的额度（累加）。
#[tauri::command]
pub fn chan_stream_credit(webview: tauri::Webview, id: u64, more: u64) {
    stream_credit(webview.label(), id, more);
}

/// webview 关那一条流（`ok` = 好好关；否则 = 撤了）。
#[tauri::command]
pub fn chan_stream_shut(webview: tauri::Webview, id: u64, ok: bool) {
    stream_shut(webview.label(), id, ok);
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/shell/chan/webview_tests.rs"]
mod tests;
