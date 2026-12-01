//! **桥上的原样字节流**：核心按一个拨号请求开一条用法（画面 · 长流），开成的那条通道接到 Kotlin 这一跳，两向搬原样字节。
//!
//! 一条流的两端与按字节给额度那一套是通道层同一份（`comms_inward::chan::wire`：`pair` · `Flows`）：核心这一侧拿进程内一端与通道两向对拷，
//! 另一端经 [`Flows`] 挂在 Kotlin 这一跳上（介质 ＝ `Core.Sink` 的三个流回调，[`UiLink`]）。
//!
//! 往 Kotlin 去的三样（[`ToUi`]）按序到、各一个回调，参数就是类型：原样字节（`Sink.streamBytes`）；额度（`Sink.streamCredit`，Kotlin 还能往这边写多少，
//! 累加）；结束（`Sink.streamEnd`，恰好一次：句子为空 ＝ 好好关了，否则是核心写好的那一句）。Kotlin 说的三样各一个口（[`stream_bytes`] · [`stream_credit`] · [`stream_shut`]）。
//!
//! 开（[`open`]）：请求读不动 ⇒ 当场拒，不开流、不交结束；读得动 ⇒ 回编号，之后开成 ＝ 头一回额度，没开成 ⇒ 一次结束带拨号核心那一句。
//!
//! 只搬字节：开成之后远端那头走了一律算好好关了。看一块远端屏（[`screen_view`]，`Core.screenView`）另有一步：那头说了第一句才算开成，
//! 之前就关了 ⇒ 结束那一句照那台 stderr 末行说（`Opened::carry` 交回的，读法 `face_core::screens::refusal`）。
//! 三个回调在核心的工作线程上调（运行时只两个 worker）：Kotlin 那一侧只许入队、不许阻塞。

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use comms_inward::chan::said::said;
use comms_inward::chan::wire::{
    pair, Body, CallError, Emit, Flows, HopFault, HopId, Link, OursFault, PeerFault, Piece, Reach,
    StreamEnd,
};
use comms_inward::origin::Origin;
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jlong, JNI_FALSE};
use jni::JNIEnv;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// 这一跳每个方向的空位（字节），也是往 Kotlin 交的一段的上限。
pub const ROOM: usize = 64 * 1024;

/// 往 Kotlin 去的一条（见模块头注）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToUi {
    /// 原样字节。
    Bytes(Vec<u8>),
    /// Kotlin 还能往这边写多少（累加）。
    Credit(u64),
    /// 结束，恰好一次：`None` ＝ 好好关了；否则是那一句。
    End(Option<String>),
}

/// 交一条给 Kotlin：`(编号, 那一条)`；`false` ＝ Kotlin 那头没了。
pub type OnUi = Arc<dyn Fn(i64, ToUi) -> bool + Send + Sync>;

/// 一条流此刻在哪一步。
enum Slot {
    /// 还在拨：Kotlin 这时关 ⇒ 收掉那一拨。
    Opening(Option<tokio::task::AbortHandle>),
    Open(Flows),
}

fn table() -> std::sync::MutexGuard<'static, HashMap<i64, Slot>> {
    static T: OnceLock<Mutex<HashMap<i64, Slot>>> = OnceLock::new();
    T.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 编号从 1 起（0 ＝ 没开）。
fn next_id() -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Kotlin 那头没了（回调答不上）：这一跳读的那一头断了。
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

/// 结束那一条（句子由核心写）。
fn end_of(r: &Result<(), CallError>, origin: &Origin) -> ToUi {
    ToUi::End(r.as_ref().err().map(|e| said(e, origin)))
}

/// 一条流的介质：Kotlin 那个回调。结束了 ⇒ 从表里摘；答不上 ⇒ 当介质没了。
struct UiLink {
    to_ui: OnUi,
    id: i64,
    origin: Origin,
}

impl Link for UiLink {
    fn emit(&self, _id: u64, what: Emit) -> Pin<Box<dyn Future<Output = bool> + Send + 'static>> {
        let (msg, ended) = match what {
            Emit::Bytes(b) => (ToUi::Bytes(b.0), false),
            Emit::Credit(n) => (ToUi::Credit(n), false),
            Emit::Shut(r) => (end_of(&r, &self.origin), true),
        };
        let ok = (self.to_ui)(self.id, msg);
        if ended {
            table().remove(&self.id);
        } else if !ok {
            self.give_up();
        }
        Box::pin(std::future::ready(ok))
    }
}

impl UiLink {
    /// 回调答不上：当介质没了收掉（核心那一侧恰好一次 `End(Dropped)`）；那一下也可能只是 Kotlin 抛了 ⇒ 再补交一次带原因的结束，
    /// 那头还在就不会一直等（摘表在前，只补一次）。
    fn give_up(&self) {
        let slot = table().remove(&self.id);
        if let Some(Slot::Open(f)) = slot {
            f.lost(&gone());
            let _ = (self.to_ui)(self.id, end_of(&Err(gone()), &self.origin));
        }
    }
}

/// 把一端挂到 Kotlin 这一跳上，编号 `id`：`credit` 是 Kotlin 开的时候给的额度。先记账、再交头一回额度、再起往外发的任务
/// （字节不抢在额度前头）。要在运行时里调。Kotlin 那头已经关了这一条（表里没有 `Opening`）⇒ 不挂，那一端随之丢掉。
pub fn attach(id: i64, end: StreamEnd, origin: Origin, credit: u64, to_ui: OnUi) {
    let link = Arc::new(UiLink { to_ui, id, origin });
    let flows = Flows::new(link.clone(), ROOM);
    let granted = end.tx.reserve_now();
    {
        let mut t = table();
        if !matches!(t.get(&id), Some(Slot::Opening(_))) {
            return;
        }
        t.insert(id, Slot::Open(flows.clone()));
    }
    let Some(parked) = flows.register(wire_id(id), end, credit, granted) else {
        return;
    };
    if !(link.to_ui)(id, ToUi::Credit(granted)) {
        link.give_up();
        return;
    }
    parked.start();
}

/// 介质上的编号：同一个数（编号从 1 起，不为负）。
fn wire_id(id: i64) -> u64 {
    u64::try_from(id).unwrap_or_default()
}

/// 占一个编号、记成「还在拨」（判据不拨号，自己造一端再 [`attach`]）。
pub fn reserve(task: Option<tokio::task::AbortHandle>) -> i64 {
    let id = next_id();
    table().insert(id, Slot::Opening(task));
    id
}

/// **开一条流**：`request` 是组好的拨号请求（同 `Core.open`），`machine` 是那台的名字（结束那一句里点名用）。
/// 请求读不动 ⇒ `None`（不开、不交结束）；读得动 ⇒ 编号，之后开成 ＝ 头一回额度，没开成 ⇒ 一次结束带拨号核心那一句。
pub fn open(machine: &str, request: &str, credit: u64, to_ui: OnUi) -> Option<i64> {
    let req: ssh_dial::DialRequest = serde_json::from_str(request).ok()?;
    let origin = Origin::named(machine);
    let rt = crate::runtime();
    // 先占号再起那一拨：拨得再快，挂上去那一下也找得到自己的号。
    let (go_tx, go_rx) = tokio::sync::oneshot::channel::<i64>();
    let task = rt.spawn(async move {
        let Ok(id) = go_rx.await else { return };
        dial_and_carry(id, req, origin, credit, to_ui).await;
    });
    let id = reserve(Some(task.abort_handle()));
    let _ = go_tx.send(id);
    Some(id)
}

/// 拨 → 挂 → 两向对拷，直到一头走了。
async fn dial_and_carry(
    id: i64,
    req: ssh_dial::DialRequest,
    origin: Origin,
    credit: u64,
    to_ui: OnUi,
) {
    let stages = ssh_dial::StageSink::new(false);
    let progress = resident_client::feed::Progress::default();
    let opened = crate::opened_within(
        &progress,
        ssh_dial::uses::open(&req, &stages, |_| progress.step()),
    )
    .await;
    let opened = match opened {
        Ok(o) => o,
        Err(f) => {
            let body = serde_json::json!({ "said": f.said, "detail": f.detail }).to_string();
            let e = CallError::Peer {
                why: PeerFault::Refused {
                    body: Body(body.into_bytes()),
                },
            };
            if table().remove(&id).is_some() {
                to_ui(id, end_of(&Err(e), &origin));
            }
            return;
        }
    };
    let (mine, theirs) = pair(ROOM);
    attach(id, theirs, origin, credit, to_ui);
    carry(opened, mine).await;
}

/// 开成的那条通道 ⇄ 核心这一端：通道读到头 ⇒ 好好关；这一端收到结束 ⇒ 通道上行 EOF、随之关。
async fn carry(opened: ssh_dial::uses::Opened, end: StreamEnd) {
    let (up_w, up_r) = tokio::io::duplex(ROOM);
    let (down_w, down_r) = tokio::io::duplex(ROOM);
    let pump = async move {
        opened.carry(up_r, down_w).await;
    };
    tokio::join!(shuttle(end, up_w, down_r, Vec::new()), pump);
}

/// 核心这一端 ⇄ 通道那一对管子：先交 `first`（已经从下行读出来的那一段），再两向对拷；下行到头 ⇒ 好好关。
async fn shuttle(
    end: StreamEnd,
    mut up_w: tokio::io::DuplexStream,
    mut down_r: tokio::io::DuplexStream,
    first: Vec<u8>,
) {
    let StreamEnd { tx, mut rx } = end;
    let up = async move {
        while let Some(Piece::Bytes(b)) = rx.recv().await {
            if up_w.write_all(&b.0).await.is_err() {
                return;
            }
        }
    };
    let down = async move {
        if !first.is_empty() && tx.send(Body(first)).await.is_err() {
            return;
        }
        let mut buf = vec![0u8; ROOM];
        loop {
            match down_r.read(&mut buf).await {
                Ok(0) | Err(_) => {
                    tx.shut(Ok(()));
                    return;
                }
                Ok(n) => {
                    if tx.send(Body(buf[..n].to_vec())).await.is_err() {
                        return;
                    }
                }
            }
        }
    };
    tokio::join!(up, down);
}

// ═══ 看一块远端屏（`Core.screenView`）══════════════════════════════════════════

/// 看屏那一条的拨号请求：那台此刻 SSH 那层的请求（`base`，不带用法）上填用法 `picture`（族里为画面单拨的小窗口那一条）、
/// 命令是那台落点跑 `--screen-attach <屏> [--hold]`（词与那一行各住一处：`face_core::screens` · `relay_route_core::backend_line`）。
/// 拼不成 ⇒ `None`。
pub fn view_request(
    base: &serde_json::Value,
    screen: &str,
    hold: bool,
) -> Option<ssh_dial::DialRequest> {
    let mut req = base.clone();
    let r = req.as_object_mut()?;
    r.insert("use".into(), "picture".into());
    r.insert(
        "command".into(),
        relay_route_core::backend_line(&face_core::screens::attach_argv(screen, hold)).into(),
    );
    r.insert("stages".into(), false.into());
    r.insert("probe".into(), false.into());
    serde_json::from_value(req).ok()
}

/// **看一块屏**：`h` 是那台的常驻编号（拨号请求 · 名字都从它取）。回流编号（之后同 [`open`]：开成 ＝ 头一回额度，没开成 ⇒ 一次结束带那一句）。
/// 那台 SSH 那层没通 ⇒ 不拨，一次结束带「链路断了」那一句。
pub fn screen_view(h: i64, screen: &str, hold: bool, credit: u64, to_ui: OnUi) -> i64 {
    let machine = crate::resident::feed(h)
        .map(|f| f.machine().to_string())
        .unwrap_or_default();
    let origin = Origin::named(&machine);
    let req = crate::resident::base(h).and_then(|b| view_request(&b, screen, hold));
    let screen = screen.to_string();
    let rt = crate::runtime();
    let (go_tx, go_rx) = tokio::sync::oneshot::channel::<i64>();
    let task = rt.spawn(async move {
        let Ok(id) = go_rx.await else { return };
        let Some(req) = req else {
            if table().remove(&id).is_some() {
                to_ui(
                    id,
                    ToUi::End(Some(copy_core::copy_text("reason.link.lost", &[]))),
                );
            }
            return;
        };
        let stages = ssh_dial::StageSink::new(false);
        let progress = resident_client::feed::Progress::default();
        let opened = crate::opened_within(
            &progress,
            ssh_dial::uses::open(&req, &stages, |_| progress.step()),
        )
        .await;
        match opened {
            Ok(o) => {
                view_settle(
                    id,
                    origin,
                    screen,
                    credit,
                    to_ui,
                    move |up, down| -> Pin<Box<dyn Future<Output = Vec<u8>> + Send>> {
                        Box::pin(o.carry(up, down))
                    },
                )
                .await
            }
            Err(f) => refuse(id, &origin, f.said, f.detail.unwrap_or_default(), &to_ui),
        }
    });
    let id = reserve(Some(task.abort_handle()));
    let _ = go_tx.send(id);
    id
}

/// 没开成：交一次结束，句子照拒绝体那一句（还在表里才交：Kotlin 先关了的不再说）。
fn refuse(id: i64, origin: &Origin, said: String, detail: String, to_ui: &OnUi) {
    let body = serde_json::json!({ "said": said, "detail": detail }).to_string();
    let e = CallError::Peer {
        why: PeerFault::Refused {
            body: Body(body.into_bytes()),
        },
    };
    if table().remove(&id).is_some() {
        to_ui(id, end_of(&Err(e), origin));
    }
}

/// 画面那一形开了之后等那头说第一句的期限（同桌面开流那一下的期限）。
pub const FIRST_WORD: std::time::Duration = std::time::Duration::from_secs(20);

/// 搬着那条通道的任务：被丢（Kotlin 在开成之前关了，外层那一拨被收）⇒ 一起收，通道随之关。
struct Abort(tokio::task::JoinHandle<Vec<u8>>);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 画面那一形搬起来之后（`carry` 拿上行读的那一头 · 下行写的那一头，搬到任一头走了交回那台 stderr 的末尾）：
/// 开成 ＝ 那头说了第一句（RFB 服务先说话）⇒ 挂上 Kotlin 这一跳、先交那一句再两向对拷；第一句之前就关了 ⇒ 一次结束，
/// 句子照那台 stderr 末行说（`face_core::screens::refusal`）。`id` 是 [`reserve`] 占好的号。
pub async fn view_settle<F>(
    id: i64,
    origin: Origin,
    screen: String,
    credit: u64,
    to_ui: OnUi,
    carry: F,
) where
    F: FnOnce(
            tokio::io::DuplexStream,
            tokio::io::DuplexStream,
        ) -> Pin<Box<dyn Future<Output = Vec<u8>> + Send>>
        + Send
        + 'static,
{
    let (up_far, up_near) = tokio::io::duplex(ROOM);
    let (down_far, mut down_near) = tokio::io::duplex(ROOM);
    let mut task = Abort(tokio::spawn(carry(up_far, down_far)));
    let mut first = vec![0u8; ROOM];
    let said = tokio::time::timeout(FIRST_WORD, down_near.read(&mut first)).await;
    let n = match said {
        Ok(r) => r.unwrap_or(0),
        Err(_) => {
            // 那头开了却一直不说话（屏的服务挂住）：收掉那条通道，照「连接已结束」说。
            drop(task);
            let s =
                face_core::screens::refusal(origin.host_name().unwrap_or_default(), &screen, b"");
            let detail = s.copy_detail().unwrap_or_default();
            refuse(id, &origin, s.said, detail, &to_ui);
            return;
        }
    };
    if n == 0 {
        let tail = (&mut task.0).await.unwrap_or_default();
        let s = face_core::screens::refusal(origin.host_name().unwrap_or_default(), &screen, &tail);
        let detail = s.copy_detail().unwrap_or_default();
        refuse(id, &origin, s.said, detail, &to_ui);
        return;
    }
    first.truncate(n);
    let (mine, theirs) = pair(ROOM);
    attach(id, theirs, origin, credit, to_ui);
    shuttle(mine, up_near, down_near, first).await;
    drop(task);
}

/// Kotlin 往这条流写了一段（不超过它手上的额度；超了 ⇒ 两头 `Ours{Broken}`，`Flows` 判）。
pub fn stream_bytes(id: i64, body: Vec<u8>) {
    // Kotlin 那几个口在它自己的线程上调：超额关流那一下要起任务告诉 Kotlin，先进运行时。
    let _rt = crate::runtime().enter();
    if let Some(f) = open_flows(id) {
        f.bytes(wire_id(id), Body(body));
    }
}

/// Kotlin 给了额度（累加）。
pub fn stream_credit(id: i64, more: u64) {
    let _rt = crate::runtime().enter();
    if let Some(f) = open_flows(id) {
        f.credit(wire_id(id), more);
    }
}

/// Kotlin 关了这条流：`ok` ⇒ 好好关；否则 ⇒ 撤了（`Ours{Cancelled}`）。还在拨 ⇒ 收掉那一拨。
pub fn stream_shut(id: i64, ok: bool) {
    let _rt = crate::runtime().enter();
    // 先摘下、放了表锁再收：收的那一下会回调 Kotlin、碰 `Flows` 的账。
    let slot = table().remove(&id);
    match slot {
        Some(Slot::Open(f)) => f.shut(
            wire_id(id),
            if ok {
                Ok(())
            } else {
                Err(OursFault::Cancelled.into())
            },
        ),
        Some(Slot::Opening(task)) => {
            if let Some(t) = task {
                t.abort();
            }
        }
        None => {}
    }
}

fn open_flows(id: i64) -> Option<Flows> {
    match table().get(&id) {
        Some(Slot::Open(f)) => Some(f.clone()),
        Some(Slot::Opening(_)) | None => None,
    }
}

// ═══ JNI 口（`Core.stream*`）与回调（`Core.Sink.stream*`）══════════════════════════════

impl crate::Sink {
    /// 交一条给 Kotlin；它答「不在了」或抛了 ⇒ `false`。
    fn stream(&self, handle: i64, m: &ToUi) -> bool {
        self.call(|env, obj| {
            let v = match m {
                ToUi::Bytes(b) => {
                    let arr = JObject::from(env.byte_array_from_slice(b)?);
                    env.call_method(
                        obj,
                        "streamBytes",
                        "(J[B)Z",
                        &[JValue::Long(handle), JValue::Object(&arr)],
                    )?
                }
                ToUi::Credit(n) => env.call_method(
                    obj,
                    "streamCredit",
                    "(JJ)Z",
                    &[
                        JValue::Long(handle),
                        JValue::Long(i64::try_from(*n).unwrap_or(i64::MAX)),
                    ],
                )?,
                ToUi::End(said) => {
                    let s = match said {
                        Some(s) => JObject::from(env.new_string(s)?),
                        None => JObject::null(),
                    };
                    env.call_method(
                        obj,
                        "streamEnd",
                        "(JLjava/lang/String;)Z",
                        &[JValue::Long(handle), JValue::Object(&s)],
                    )?
                }
            };
            v.z()
        })
        .unwrap_or(false)
    }
}

/// 往 Kotlin 交：经 `Core.Sink`（还没装 ⇒ 当它不在了）。
pub(crate) fn to_kotlin() -> OnUi {
    Arc::new(|id, m| crate::sink().is_some_and(|s| s.stream(id, &m)))
}

/// `Core.streamReserve()`：占一个流的编号（还没挂上，Kotlin 登记好再交给要往里写的那一口，如 `transferRead`）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_streamReserve<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
) -> jlong {
    crate::guarded(0, || reserve(None))
}

/// `Core.streamOpen(machine, request, credit)`：回编号；请求读不动 ⇒ 0。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_streamOpen<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    machine: JString<'l>,
    request: JString<'l>,
    credit: jlong,
) -> jlong {
    crate::guarded(0, || {
        let (Some(m), Some(r)) = (
            crate::string(&mut env, &machine),
            crate::string(&mut env, &request),
        ) else {
            return 0;
        };
        open(&m, &r, u64::try_from(credit).unwrap_or(0), to_kotlin()).unwrap_or(0)
    })
}

/// `Core.screenView(handle, screen, hold)`：`handle` 是那台的常驻编号；回流编号；屏名读不动 ⇒ 0。
/// 只往 Kotlin 送的这一条，头一回额度是核心这一侧的一段（[`ROOM`]），Kotlin 不另给数。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_screenView<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    screen: JString<'l>,
    hold: jboolean,
) -> jlong {
    crate::guarded(0, || {
        let Some(s) = crate::string(&mut env, &screen) else {
            return 0;
        };
        screen_view(handle, &s, hold != JNI_FALSE, ROOM as u64, to_kotlin())
    })
}

/// `Core.streamBytes(handle, bytes)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_streamBytes<'l>(
    env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    bytes: JByteArray<'l>,
) {
    crate::guarded((), || {
        if let Ok(b) = env.convert_byte_array(&bytes) {
            stream_bytes(handle, b);
        }
    });
}

/// `Core.streamCredit(handle, more)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_streamCredit<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    more: jlong,
) {
    crate::guarded((), || {
        stream_credit(handle, u64::try_from(more).unwrap_or(0))
    });
}

/// `Core.streamShut(handle, ok)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_streamShut<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    ok: jboolean,
) {
    crate::guarded((), || stream_shut(handle, ok != JNI_FALSE));
}

#[cfg(test)]
#[path = "../../../../tests/mobile/core-rs/stream_tests.rs"]
mod tests;
