//! 通道 · **线上词汇与拆帧**：`call` / `subscribe` / 流三个动作要用到的全部类型，以及它们在一条字节流上的样子；
//! 流的一端在进程里的样子（[`StreamEnd`]）与把它接到介质上的那一份（[`Flows`]）也住这里（第八节）。
//!
//! # 线上长什么样
//!
//! ```text
//! 一帧 = [u32 头长 BE][头：一段 JSON][u32 体长 BE][体：原样字节]
//! ```
//!
//! - **头**只装地址、名字、编号、错误分层这些**小东西**；
//! - **体**装那份不透明载荷 —— 它从不进 JSON，一个字节都不改写（`§2`：载荷是不透明字节）。
//! - 两段各有一个上限，**上限的值由宿主交进来**（`C4`：配置由后端交给它），本文件一个尺寸常量都没有。
//!
//! # 期限在线上是「还剩多少」
//!
//! `§3.3.2` 逐字：「跨机那一段线上传的当然是"还剩多少"（对端没有我们的钟），
//! 但**总时限由我们这侧的绝对时刻兜底**」。⇒ 客户端手里的 [`Budget`] 是绝对时刻，
//! 过线时换成 [`Budget::remaining`]；对端拿到的是一段时长，它**不许**把它当成新的绝对时刻往下传放宽。
//!
//! # 买到什么
//!
//! - 通道的签名在盘上有了类型：`Budget`（绝对时刻 ＋ 撤单手柄）·
//!   `CallError` 三层 · `Reach` 三档 · `Item` 五个变体（`Unseen` 与 `Closed` 是两个不同的变体）。
//! - 载荷不进 JSON ⇒ 通道对载荷的形状**零假设**。
//! - 能力协商的家（`Offer` · `Withdraw`）：对端握手交出的 op 集只在这里被问；
//!   撤单也是其中一条能力，不认就本地照撤并说出来（`§3.3.3`）。
//!
//! # 买不到什么
//!
//! - **不买「对端一定按这份协议说话」**：解不出来的头一律是 [`OursFault::Broken`]，
//!   不猜、不补默认值。
//! - **不买版本协商**：头里没有协议版本号。两端都编自同一个 `comms-inward`；
//!   将来两端能分开升级那一天要补 —— 登记为欠账，不假装已有。
//! - **不买 `HopId.tag` 的开放集合**：线上只认 `open | auth | write | read | wait` 这五个
//!   （`§3.3.0` 逐字），认不出的标签当作协议坏了，不当作新标签收下。

use copy_core::copy_text;
use copy_core::discard::{Discard, Why};
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, watch, Semaphore};

pub use crate::origin::Origin;

// ════════════════════════════════════════════════════════════════════════════
//  一、五个不透明类型—— 通信层自己也不解释它们的内容
// ════════════════════════════════════════════════════════════════════════════

/// 操作名 —— 不透明串。路由器只拿它当键转交，从不比较它的内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Op(pub String);

/// 流标签 —— 不透明串。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind(pub String);

/// 载荷 —— 不透明字节。线上走帧体，不进 JSON。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Body(pub Vec<u8>);

/// 续传游标 —— 上层给、原样带回（「按字节偏移续传」在这里是不透明的）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor(pub Vec<u8>);

// ════════════════════════════════════════════════════════════════════════════
//  二、期限与撤单：一次调用一个手柄
// ════════════════════════════════════════════════════════════════════════════

/// **本地撤单**的手柄。克隆出去的每一份都指同一个开关，任何一份拨下去全体可见。
///
/// ⚠ 它只管**本地**：拨下去 ⇒ 在飞的那一格当场回收、调用方拿到 `Ours{Cancelled}`。
/// 「对端停没停」是另一件事（`§3.3.3`：对端撤活只是尽力），不在这个类型里。
#[derive(Clone, Debug)]
pub struct CancelToken(Arc<watch::Sender<bool>>);

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelToken {
    /// 一个还没拨下去的开关。
    pub fn new() -> Self {
        Self(Arc::new(watch::channel(false).0))
    }

    /// 拨下去。重复拨无副作用。
    pub fn cancel(&self) {
        self.0.send_replace(true);
    }

    /// 拨下去了没有。
    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    /// 等到它被拨下去。**拨之前永不返回**（发送端在 `self` 里握着，不会先于它消失）。
    pub async fn cancelled(&self) {
        let mut rx = self.0.subscribe();
        // `wait_for` 只在发送端没了时出错 —— 而发送端就在 `self` 里，这一支到不了。
        rx.wait_for(|c| *c).await.discard(Why::Signal);
    }
}

/// 一次调用的**全部**时间与撤单预算。
///
/// 🔴 `until` 是**绝对时刻**，不是 `Duration`（`§3.3.2`：`Duration` 跨跳传递时每一跳都会
/// 重新开始计时 —— 那正是「无总时限」那条病的机制）。**调用者给，通信层不造**。
///
/// 两样都收在类型里：造只经 [`Budget::new`]，改期限只经 [`Budget::narrow`]（只许收紧），
/// 读走 [`Budget::remaining`] · [`Budget::deadline`] · [`Budget::cancel`]。外面直接写字段编不过：
///
/// ```compile_fail
/// use comms_inward::chan::wire::{Budget, CancelToken};
/// let t = std::time::Instant::now();
/// let mut b = Budget::new(t, CancelToken::new());
/// b.until = t;
/// ```
///
/// ```compile_fail
/// use comms_inward::chan::wire::{Budget, CancelToken};
/// let b = Budget { until: std::time::Instant::now(), cancel: CancelToken::new() };
/// ```
#[derive(Clone, Debug)]
pub struct Budget {
    /// 过了这一刻，这次调用一定已经回来了（成功或 `Overrun`）。
    until: Instant,
    /// 本地撤单。
    cancel: CancelToken,
}

impl Budget {
    /// 到 `until` 这一刻为止、由 `cancel` 撤单的一份预算。
    pub fn new(until: Instant, cancel: CancelToken) -> Self {
        Self { until, cancel }
    }

    /// 期限取小：新期限只在比原来早时生效，**只收紧、不放宽**；撤单手柄照旧。
    #[must_use]
    pub fn narrow(self, until: Instant) -> Self {
        Self {
            until: self.until.min(until),
            cancel: self.cancel,
        }
    }

    /// 这次调用的撤单手柄。
    pub fn cancel(&self) -> &CancelToken {
        &self.cancel
    }

    /// 离期限还剩多少（已过则为零）。**只在过线那一下用**：线上传的是「还剩多少」。
    pub fn remaining(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    /// 同一个绝对时刻，换成 tokio 的钟面（给 `timeout_at` 用）。**不改时刻，只换类型。**
    pub fn deadline(&self) -> tokio::time::Instant {
        tokio::time::Instant::from_std(self.until)
    }
}

// ════════════════════════════════════════════════════════════════════════════
//  三、每一跳的身份 ＋ 错误三层
// ════════════════════════════════════════════════════════════════════════════

/// 每一跳的身份 —— 位置 ＋ 传输动作，没有业务名。
///
/// `idx` 在本通道上的读法：`0` = 外部前端 ↔ 路由器那一跳（这条回环连接）；
/// `1` = 路由器 ↔ 后端那一跳（经宿主注入的句柄）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HopId {
    /// 第几跳。
    pub idx: u8,
    /// 卡在这一跳的哪个动作上：`open | auth | write | read | wait`。
    pub tag: &'static str,
}

/// `HopId.tag` 的全部合法取值（那五个）。
pub const HOP_TAGS: [&str; 5] = ["open", "auth", "write", "read", "wait"];

/// 线上的标签串 ⇒ 静态串。认不出 ⇒ `None`（协议坏了，不是一个新标签）。
fn tag_of(s: &str) -> Option<&'static str> {
    HOP_TAGS.into_iter().find(|t| *t == s)
}

/// 一次调用失败的原因 —— **三层，穷尽 `match`，不许 `_ =>`**（`X1`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// ① 传输错 —— 我们与那台机器之间的通道出了事。
    Hop {
        at: HopId,
        reach: Reach,
        why: HopFault,
    },
    /// ② 对端错 —— 通道是通的；它收到了并答了「不行」，或它事前就说不认。
    Peer { why: PeerFault },
    /// ③ 我们自己错 —— 与对面无关。
    /// `runs_on`：本地撤单（`Cancelled`）时那台对这一条不认撤 ⇒ 那件事可能还在跑（「在结果里说明」）。
    /// 由手里有那台 `Offer` 的一方填（回环客户端 · TS）；别的 `why` 恒 `false`。
    Ours { why: OursFault, runs_on: bool },
}

/// 🔴 只答「我们发没发出去」，不答「对面做没做」。**拿不准一律 `Unknown`。**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    NotSent,
    Sent,
    Unknown,
}

/// 复制详情里通道这一跳那几项（壳 · 文件窗口进程各自写详情时同一份取法）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HopFacts {
    /// 没够着那台：没发出去、而且断在路上（`Unreachable` · `Dropped`）⇒ 机器那一项后面标「未连接」。
    /// 期限已过（`Overrun`）· 本侧在等的满了（`Full`）也没发出去，可那台不一定够不着，不算。
    pub unreached: bool,
    /// 断在哪一跳：`<跳号>:<动作> <发没发出>`；不是传输错 ⇒ `None`。
    pub hop: Option<String>,
    /// 码：传输错的那一种 · `unsupported` · `refused` · 本侧那一种（那台对撤单不认 ⇒ 后接 ` runs_on`）。
    pub code: String,
}

impl CallError {
    /// 这次失败在复制详情里的通道那几项（对端拒了那一形的详情由那台写，这里只给码 `refused`）。
    pub fn hop_facts(&self) -> HopFacts {
        match self {
            CallError::Hop { at, reach, why } => HopFacts {
                unreached: *reach == Reach::NotSent
                    && match why {
                        HopFault::Unreachable | HopFault::Dropped => true,
                        HopFault::Overrun | HopFault::Full => false,
                    },
                hop: Some(format!("{}:{} {reach:?}", at.idx, at.tag)),
                code: format!("{why:?}"),
            },
            CallError::Peer {
                why: PeerFault::Unsupported,
            } => HopFacts {
                unreached: false,
                hop: None,
                code: "unsupported".to_string(),
            },
            CallError::Peer {
                why: PeerFault::Refused { .. },
            } => HopFacts {
                unreached: false,
                hop: None,
                code: "refused".to_string(),
            },
            CallError::Ours { why, runs_on } => HopFacts {
                unreached: false,
                hop: None,
                code: if *runs_on {
                    format!("{why:?} runs_on")
                } else {
                    format!("{why:?}")
                },
            },
        }
    }
}

/// 传输错的四种。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HopFault {
    /// 断开 / 没有这条路。
    Unreachable,
    /// 路断在半途。
    Dropped,
    /// 期限到了。
    Overrun,
    /// 本侧在等答的满了：这一问当场拒，一个字节没发（恒与 `Reach::NotSent` 一起出）。
    Full,
}

/// 对端错的两种。`body` 不透明，原样上交 —— 通信层一解释就撞 `C1`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerFault {
    Unsupported,
    Refused { body: Body },
}

/// 我们自己错的三种。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OursFault {
    /// 本地撤单。**不是回滚**：那次 `op` 的副作用状态是 `Unknown`。
    Cancelled,
    /// 用法错。
    Misuse,
    /// 内部不变量破了（含：对端说的话解不出来）。
    Broken,
}

/// 「我们自己错」那一层的简写：`OursFault::Misuse.into()`。
impl From<OursFault> for CallError {
    fn from(why: OursFault) -> Self {
        CallError::Ours {
            why,
            runs_on: false,
        }
    }
}

/// 那一句（[`super::said::said`]）；这一层不知道是哪台，称呼「该机」。
impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&super::said::said(
            self,
            &Origin::named(copy_core::peer_machine()),
        ))
    }
}

impl std::error::Error for CallError {}

// ════════════════════════════════════════════════════════════════════════════
//  四、流里走的东西
// ════════════════════════════════════════════════════════════════════════════

/// 订阅流里的一格。🔴 `Unseen` **不是终点**，通信层里没有任何一条路径把它变成 `Closed`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// 不透明载荷。
    Frame { seq: u64, body: Body },
    /// 丢在哪两个序号之间 —— **原位**出现，不是旁路通知。
    /// `to_seq == None`：知道这里丢了、不知道丢到哪（例：一行超长、整行没读进来，
    /// 说不出是哪个会话的哪一行）；不占序号。接收侧的补法：从已见最大 seq ＋ 1 往后取。
    Gap { from_seq: u64, to_seq: Option<u64> },
    /// 那台机器现在看不见。
    Unseen { at: HopId, why: HopFault },
    /// 又看得见了，以及它从哪续上。
    Seen { from: Option<Cursor> },
    /// 真的结束了。
    Closed { by: By },
}

/// 谁把流关了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    Peer(Body),
    Ours(OursFault),
}

// ════════════════════════════════════════════════════════════════════════════
//  四b、前端的三个动作（`Comms` / `Sub`；`call` · `subscribe` 参数名与顺序一字不改）
// ════════════════════════════════════════════════════════════════════════════

/// 前端对通信层的**全部**说法。
///
/// ⚠ 与对照：参数名与顺序一字不改；`async fn` 写成
/// 「返回一个 `Send` 的 `Future`」—— 同一个签名，只是让它能被多线程运行时驱动。
pub trait Comms: Send + Sync {
    /// 一次性请求。失败一定是一个 `CallError`，永远不会是「返回一个空答案」。
    fn call(
        &self,
        origin: &Origin,
        op: &Op,
        payload: Body,
        budget: Budget,
    ) -> impl std::future::Future<Output = Result<Body, CallError>> + Send;

    /// 订阅。🔴 **它不返回 `Result`** —— 订阅一台「现在看不见」的机器是合法的。
    /// ⚠ 返回的流**不借**任何实参（`use<Self>`）：订阅是长期意向，不该被一次调用的借用拴住。
    fn subscribe(
        &self,
        origin: &Origin,
        kind: &Kind,
        from: Option<Cursor>,
        want: u32,
    ) -> impl Sub + use<Self>;

    /// 开一条流（第八节）：`payload` 是开的参数，`cap` 是本端每个方向的缓冲字节数。
    /// `budget` 只管开那一下；开成之后流不受它管，结束只在流里说（`Piece::End`）。
    fn stream(
        &self,
        origin: &Origin,
        op: &Op,
        payload: Body,
        cap: usize,
        budget: Budget,
    ) -> impl std::future::Future<Output = Result<StreamEnd, CallError>> + Send;
}

/// 一条订阅：一条 `Item` 流 ＋ 两个往回说的动作。
pub trait Sub: futures::Stream<Item = Item> + Send {
    /// 背压信号：订阅方报「我还能吃多少」（credit，累加）。
    fn want(&self, more: u32);
    /// 撤订阅 —— 与 `call` 的撤单同义。
    fn stop(&self);
}

// ════════════════════════════════════════════════════════════════════════════
//  五b、能力协商—— 面 A 上「对端认不认」的唯一答处
// ════════════════════════════════════════════════════════════════════════════

/// 撤单那条 op 的名字（对端握手时交出的 op 集里有它 ⇒ 认撤单）。
pub const WITHDRAW_OP: &str = "cancel";

/// 对端对补发的撤单回这个码 ⇒ 那一条它停不下来（阻塞档），会照跑完。
pub const WITHDRAW_REFUSED: &str = "not_cancellable";

/// 对端握手时交出的能力事实：接哪些 op · 哪几条在这台做不到（附码）· typed 命令的形状指纹。
/// 一条连接一份；「认不认 / 做不做得到 / 撤不撤得动」只问它。外部前端与 webview 拿的是它的拷贝（序列化形）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Offer {
    ops: Vec<String>,
    /// 接得下、这台做不到的那几条：码与对端事后会回的同一个，那一句是本机后端写好的（原样交出去）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unavailable: Vec<cmd_wire::frame::Unavailable>,
    /// typed 命令的形状指纹 `(op, 指纹)`（`hello.shapes`）：跟本侧编进来的那一张（`cmd_wire::SHAPES`）比，对不上的 op 不发（[`Offer::shape_differs`]）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shapes: Vec<(String, String)>,
    /// 帧种里形状跟本侧编进来的那一张（`cmd_wire::frame_shapes::FRAMES`）对不上的那几种（对端没交 ⇒ 全部）：这几种的帧不解、不交。
    /// 只住本连接，不进拷贝（外部前端不读帧门）。
    #[serde(skip)]
    frames_differ: Vec<String>,
}

/// 本地撤单之后，对端那一半怎样了（本地照撤；对端不认要说出来）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withdraw {
    /// 请求还没出本侧，对端没见过它 —— 没什么可撤。
    Unsent,
    /// 对端认撤这一条，已补发（尽力；旧对端没说哪几条撤不动，停不下的那一条由它回 [`WITHDRAW_REFUSED`] 说）。
    Asked,
    /// 🔴 对端不认撤这一条（没交出撤单 op，或它在撤不动那一栏）⇒ 一帧都不补，那件事可能照跑完。
    NotOffered,
}

impl Offer {
    /// 对端握手时交出的两格，原样收下。
    pub fn new(ops: Vec<String>, unavailable: Vec<cmd_wire::frame::Unavailable>) -> Self {
        Self {
            ops,
            unavailable,
            shapes: Vec::new(),
            frames_differ: Vec::new(),
        }
    }

    /// 对端那一帧 hello 交的全部能力事实：接哪些命令 · 做不到的 · 命令与帧两张形状表（帧那一张当场跟本侧比出对不上的那几种）。
    pub fn of(hello: &cmd_wire::frame::Hello) -> Self {
        let mut o = Self::new(hello.commands.clone(), hello.unavailable.clone()).with_shapes(
            hello
                .shapes
                .iter()
                .map(|(op, h)| (op.clone(), h.clone()))
                .collect(),
        );
        o.frames_differ = cmd_wire::frame_shapes::FRAMES
            .iter()
            .filter(|(kind, mine)| hello.frames.get(*kind).map(String::as_str) != Some(*mine))
            .map(|(kind, _)| kind.to_string())
            .collect();
        o
    }

    /// 这种帧形状对不上（对端那一张里它的指纹跟本侧不同 / 没有），或本侧根本不认这种 ⇒ 不解、不交。`hello` 不过这道门。
    pub fn frame_differs(&self, kind: &str) -> bool {
        self.frames_differ.iter().any(|k| k == kind)
            || !cmd_wire::frame_shapes::FRAMES
                .iter()
                .any(|(k, _)| *k == kind)
    }

    /// 握手那一刻就知道对不上的那几种帧（按 kind 排）。
    pub fn frames_differ(&self) -> &[String] {
        &self.frames_differ
    }

    /// 带上对端握手时交的形状指纹（`hello.shapes`）。
    pub fn with_shapes(mut self, shapes: Vec<(String, String)>) -> Self {
        self.shapes = shapes;
        self
    }

    /// 这个 op 是对端接的 typed 命令、对端交的形状指纹跟本侧编进来的那一份不一样（或对端没交：它比这一版早）⇒ 发了也解不对，不发。
    pub fn shape_differs(&self, op: &str) -> bool {
        self.admits(op) && self.shape_differs_raw(op)
    }

    fn shape_differs_raw(&self, op: &str) -> bool {
        cmd_wire::shapes::shape_of(op).is_some_and(|mine| {
            !self
                .shapes
                .iter()
                .any(|(o, theirs)| o == op && theirs == mine)
        })
    }

    /// 对端认不认这个 op。
    pub fn admits(&self, op: &str) -> bool {
        self.ops.iter().any(|o| o == op)
    }

    /// 对端交出的全部 op（报「不认」时附上，给人看它认什么）。
    pub fn ops(&self) -> &[String] {
        &self.ops
    }

    /// 这台做不到的那几个 op。
    pub fn unavailable_ops(&self) -> Vec<String> {
        self.unavailable.iter().map(|u| u.command.clone()).collect()
    }

    /// 这台做不到这个 op ⇒ 那个码（与对端事后会回的同一个）；做得到 / 没把握 ⇒ `None`。
    pub fn unavailable(&self, op: &str) -> Option<&str> {
        self.gap(op).map(|u| u.code.as_str())
    }

    /// 这台做不到这个 op ⇒ 那一项（码 ＋ 本机后端写好的那一句）；做得到 / 没把握 ⇒ `None`。
    pub fn gap(&self, op: &str) -> Option<&cmd_wire::frame::Unavailable> {
        self.unavailable.iter().find(|u| u.command == op)
    }

    /// 这个 op 的请求**已发出**、被本地撤掉之后，对端那一半的处置。
    /// 撤不撤得动看本侧编进来的那张表（`cmd_wire::shapes::UNCANCELLABLE`；它算进了指纹，指纹对得上才会发 ⇒ 两边一致）。
    pub fn withdraw(&self, op: &str) -> Withdraw {
        let stuck = cmd_wire::shapes::UNCANCELLABLE.contains(&op);
        if self.admits(WITHDRAW_OP) && !stuck {
            Withdraw::Asked
        } else {
            Withdraw::NotOffered
        }
    }

    /// 「重新对齐」时那台交回的**当下**能力事实换掉握手那一刻的（例：握手后才装上 tmux）。
    /// 接哪些 op 不变（还是同一个二进制、同一条连接）。
    pub fn refresh_facts(&mut self, unavailable: &[cmd_wire::frame::Unavailable]) {
        self.unavailable = unavailable.to_vec();
    }
}

// ════════════════════════════════════════════════════════════════════════════
//  六、帧头（线上形状）—— 只在本通道两半之间用
// ════════════════════════════════════════════════════════════════════════════

/// 一帧的头。体（若有）跟在后面，见模块头注。
///
/// ⚠ 编号（`id`）由**客户端**发，一条连接内单调；路由器只拿它配对，不解释。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Head {
    // ── 客户端 → 路由器 ──
    Call {
        id: u64,
        origin: Origin,
        op: String,
        left: Duration,
        /// 出口的声明（要哪几格 · 哪几格不要），原样搬进后端的请求信封（`view`）；路由器不解释它，也不进载荷。
        /// 没有 ⇒ 头里不写这一格（全量）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<serde_json::Value>,
    },
    Cancel {
        id: u64,
    },
    Subscribe {
        id: u64,
        origin: Origin,
        kind: String,
        from: Option<Cursor>,
        want: u32,
    },
    Want {
        id: u64,
        more: u32,
    },
    Stop {
        id: u64,
    },
    /// 要那台机器的能力事实（`Offer`）；路由器回 `Done{id}`，体是 `Option<Offer>` 的 JSON。
    OfferOf {
        id: u64,
        origin: Origin,
    },
    /// 开一条流（第八节）：目标是机器 ＋ `op`，体是开的参数；`credit` ＝ 开的一方此刻能收多少字节。
    /// 开成 ＝ 路由器头一回回 `Credit`；开不成 ＝ 回 `Shut` 带原因。
    Stream {
        id: u64,
        origin: Origin,
        op: String,
        left: Duration,
        credit: u64,
    },
    // ── 流上两个方向都走 ──
    /// 体是原样字节，不超过对端给的额度。
    Bytes {
        id: u64,
    },
    /// 收的一方还能再收这么多字节（累加）。
    Credit {
        id: u64,
        bytes: u64,
    },
    /// 关这条流：`err` 缺 ＝ 好好关了；有 ⇒ `CallError` 的线上形，`Refused` 的体走帧体。
    Shut {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        err: Option<WireErr>,
    },
    // ── 路由器 → 客户端 ──
    Done {
        id: u64,
    },
    Failed {
        id: u64,
        err: WireErr,
    },
    Next {
        id: u64,
        item: WireItem,
    },
}

/// `CallError` 的线上形状。`Refused` 的那份不透明体走帧体，不进 JSON。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireErr {
    Hop {
        idx: u8,
        tag: String,
        reach: Reach,
        why: HopFault,
    },
    Unsupported,
    Refused,
    Ours(OursFault),
    /// `Ours` 且那台对这一条不认撤（`CallError::Ours.runs_on`）。
    OursRunsOn(OursFault),
}

/// `Item` 的线上形状。`Frame` 与 `Closed{by: Peer}` 的体走帧体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireItem {
    Frame {
        seq: u64,
    },
    Gap {
        from_seq: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_seq: Option<u64>,
    },
    Unseen {
        idx: u8,
        tag: String,
        why: HopFault,
    },
    Seen {
        from: Option<Cursor>,
    },
    ClosedByPeer,
    ClosedByOurs(OursFault),
}

/// `CallError` ⇒ 线上头 ＋ 帧体。**穷尽**（`X1`）。
pub fn err_to_wire(e: CallError) -> (WireErr, Vec<u8>) {
    match e {
        CallError::Hop { at, reach, why } => (
            WireErr::Hop {
                idx: at.idx,
                tag: at.tag.to_string(),
                reach,
                why,
            },
            Vec::new(),
        ),
        CallError::Peer {
            why: PeerFault::Unsupported,
        } => (WireErr::Unsupported, Vec::new()),
        CallError::Peer {
            why: PeerFault::Refused { body },
        } => (WireErr::Refused, body.0),
        CallError::Ours {
            why,
            runs_on: false,
        } => (WireErr::Ours(why), Vec::new()),
        CallError::Ours { why, runs_on: true } => (WireErr::OursRunsOn(why), Vec::new()),
    }
}

/// 线上头 ＋ 帧体 ⇒ `CallError`。认不出的跳号标签 ⇒ `Ours{Broken}`（协议坏了，不猜）。
pub fn err_from_wire(w: WireErr, body: Vec<u8>) -> CallError {
    match w {
        WireErr::Hop {
            idx,
            tag,
            reach,
            why,
        } => match tag_of(&tag) {
            Some(tag) => CallError::Hop {
                at: HopId { idx, tag },
                reach,
                why,
            },
            None => OursFault::Broken.into(),
        },
        WireErr::Unsupported => CallError::Peer {
            why: PeerFault::Unsupported,
        },
        WireErr::Refused => CallError::Peer {
            why: PeerFault::Refused { body: Body(body) },
        },
        WireErr::Ours(why) => why.into(),
        WireErr::OursRunsOn(why) => CallError::Ours { why, runs_on: true },
    }
}

/// `Item` ⇒ 线上头 ＋ 帧体。**穷尽**（`X1`）。
pub fn item_to_wire(i: Item) -> (WireItem, Vec<u8>) {
    match i {
        Item::Frame { seq, body } => (WireItem::Frame { seq }, body.0),
        Item::Gap { from_seq, to_seq } => (WireItem::Gap { from_seq, to_seq }, Vec::new()),
        Item::Unseen { at, why } => (
            WireItem::Unseen {
                idx: at.idx,
                tag: at.tag.to_string(),
                why,
            },
            Vec::new(),
        ),
        Item::Seen { from } => (WireItem::Seen { from }, Vec::new()),
        Item::Closed { by: By::Peer(b) } => (WireItem::ClosedByPeer, b.0),
        Item::Closed { by: By::Ours(why) } => (WireItem::ClosedByOurs(why), Vec::new()),
    }
}

/// 线上头 ＋ 帧体 ⇒ `Item`。认不出的跳号标签 ⇒ `None`（调用方按协议坏了处置）。
pub fn item_from_wire(w: WireItem, body: Vec<u8>) -> Option<Item> {
    Some(match w {
        WireItem::Frame { seq } => Item::Frame {
            seq,
            body: Body(body),
        },
        WireItem::Gap { from_seq, to_seq } => Item::Gap { from_seq, to_seq },
        WireItem::Unseen { idx, tag, why } => Item::Unseen {
            at: HopId {
                idx,
                tag: tag_of(&tag)?,
            },
            why,
        },
        WireItem::Seen { from } => Item::Seen { from },
        WireItem::ClosedByPeer => Item::Closed {
            by: By::Peer(Body(body)),
        },
        WireItem::ClosedByOurs(why) => Item::Closed { by: By::Ours(why) },
    })
}

// ════════════════════════════════════════════════════════════════════════════
//  七、拆帧 / 封帧
// ════════════════════════════════════════════════════════════════════════════

/// 读一帧失败的三种。
#[derive(Debug)]
pub enum ReadFault {
    /// 在帧边界上干净地读到了 EOF —— 对面走了。
    Eof,
    /// 读到一半断了 / 读出错。
    Io(std::io::Error),
    /// 长度超过宿主交进来的上限，或头解不出来 —— 对面没按协议说话。
    Bad(String),
}

/// 读一段「u32 长度 ＋ 那么多字节」。`cap` 由调用方给（宿主交进来的值）。
async fn read_segment<R: AsyncRead + Unpin>(
    r: &mut R,
    cap: usize,
    first: bool,
) -> Result<Vec<u8>, ReadFault> {
    let mut len = [0u8; 4];
    if let Err(e) = r.read_exact(&mut len).await {
        return Err(if first && e.kind() == std::io::ErrorKind::UnexpectedEof {
            ReadFault::Eof
        } else {
            ReadFault::Io(e)
        });
    }
    let n = u32::from_be_bytes(len) as usize;
    if n > cap {
        return Err(ReadFault::Bad(copy_text(
            "rsChanWire.segment.tooLong",
            &[("n", &n.to_string()), ("cap", &cap.to_string())],
        )));
    }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).await.map_err(ReadFault::Io)?;
    Ok(buf)
}

/// 读一整帧：头 ＋ 体。
pub async fn read_frame<R: AsyncRead + Unpin>(
    r: &mut R,
    cap: usize,
) -> Result<(Head, Vec<u8>), ReadFault> {
    let head = read_segment(r, cap, true).await?;
    let body = read_segment(r, cap, false).await?;
    let head: Head = serde_json::from_slice(&head).map_err(|e| {
        // 解析器的原话记一行日志；这一格交的是一句话（链路断的原因）。
        tracing::warn!("chan: frame head unreadable: {e}");
        ReadFault::Bad(copy_text("rsChanWire.frame.badHead", &[]))
    })?;
    Ok((head, body))
}

/// 写一整帧并冲刷。
pub async fn write_frame<W: AsyncWrite + Unpin>(
    w: &mut W,
    head: &Head,
    body: &[u8],
) -> std::io::Result<()> {
    let h = serde_json::to_vec(head).map_err(std::io::Error::other)?;
    let too_long = |n: usize| {
        u32::try_from(n).map_err(|_| {
            std::io::Error::other(copy_text(
                "rsChanWire.frame.tooLong",
                &[("n", &n.to_string())],
            ))
        })
    };
    let mut out = Vec::with_capacity(8 + h.len() + body.len());
    out.extend_from_slice(&too_long(h.len())?.to_be_bytes());
    out.extend_from_slice(&h);
    out.extend_from_slice(&too_long(body.len())?.to_be_bytes());
    out.extend_from_slice(body);
    w.write_all(&out).await?;
    w.flush().await
}

// ════════════════════════════════════════════════════════════════════════════
//  八、流：一条能长时间双向搬原样字节的流
// ════════════════════════════════════════════════════════════════════════════
//
// 一端在进程里是一个 [`StreamEnd`]（[`pair`] 造一对有界的进程内字节管）；把一端接到某种介质上（回环那条的帧 ·
// webview 的 Channel）只经 [`Flows`] 这一份：发出去时等对端给的额度、超了不发；收进来时额度只按本端那条管腾出来的空位给。
// 一头关 ＝ 整条关：另一头恰好收一次 `End` 带原因。

/// 流里收到的一格：原样字节，或恰好一次的结束（好好关了 ＝ `Ok`；别的照 `CallError` 三层说）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Bytes(Body),
    End(Result<(), CallError>),
}

/// 写不进：这条流已经关了（原因在收的那一半上，一次）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

/// 一个方向的写的一半。空位按字节算（读的一方读走多少还回多少），满了 `send` 就等。
/// 丢掉它而没 `shut` ⇒ 读的一方收 `End(Err(Ours{Cancelled}))`。
pub struct StreamTx {
    room: Arc<Semaphore>,
    q: mpsc::UnboundedSender<Piece>,
    cap: usize,
    shut: AtomicBool,
}

/// 一个方向的读的一半。丢掉它 ⇒ 写的一方当场写不进（`Gone`）。
pub struct StreamRx {
    room: Arc<Semaphore>,
    q: mpsc::UnboundedReceiver<Piece>,
    over: bool,
}

/// 一条流在进程里的一端：往对面写的那一半 ＋ 从对面读的那一半。
pub struct StreamEnd {
    pub tx: StreamTx,
    pub rx: StreamRx,
}

impl std::fmt::Debug for StreamEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StreamEnd")
    }
}

/// 一个方向的管：容量 `cap` 字节。
fn lane(cap: usize) -> (StreamTx, StreamRx) {
    let cap = cap.clamp(1, u32::MAX as usize);
    let room = Arc::new(Semaphore::new(cap));
    let (tx, rx) = mpsc::unbounded_channel();
    (
        StreamTx {
            room: Arc::clone(&room),
            q: tx,
            cap,
            shut: AtomicBool::new(false),
        },
        StreamRx {
            room,
            q: rx,
            over: false,
        },
    )
}

/// 一对接好的进程内端：一头写的另一头读，每个方向各有 `cap` 字节的空位（至少 1）。
pub fn pair(cap: usize) -> (StreamEnd, StreamEnd) {
    let (a_tx, b_rx) = lane(cap);
    let (b_tx, a_rx) = lane(cap);
    (
        StreamEnd { tx: a_tx, rx: a_rx },
        StreamEnd { tx: b_tx, rx: b_rx },
    )
}

impl StreamTx {
    /// 写一段原样字节：按字节等空位（超过容量的切开写），整段进了管才回。流关了 ⇒ `Gone`。
    pub async fn send(&self, body: Body) -> Result<(), Gone> {
        if body.0.len() <= self.cap {
            return self.send_one(body).await;
        }
        for c in body.0.chunks(self.cap) {
            self.send_one(Body(c.to_vec())).await?;
        }
        Ok(())
    }

    /// 一段（不超过容量）。
    async fn send_one(&self, body: Body) -> Result<(), Gone> {
        if body.0.is_empty() {
            return Ok(());
        }
        if self.shut.load(Ordering::Acquire) {
            return Err(Gone);
        }
        let n = u32::try_from(body.0.len()).map_err(|_| Gone)?;
        self.room.acquire_many(n).await.map_err(|_| Gone)?.forget();
        self.q.send(Piece::Bytes(body)).map_err(|_| Gone)
    }

    /// 关这条流：读的一方收到这里之前写的全部，再恰好一次 `End(r)`。重复关只算头一次。
    pub fn shut(&self, r: Result<(), CallError>) {
        if !self.shut.swap(true, Ordering::AcqRel) {
            // 读的一方已经没了：没人收这一句。
            self.q.send(Piece::End(r)).discard(Why::PeerGone);
        }
        // 正等空位的写当场 `Gone`（不然它醒来照放，字节排在 `End` 后面、没人读，写的一方却拿到 `Ok`）。
        self.room.close();
    }

    /// 接介质那一份用：等到至少 1 字节空位，把此刻的空位全数占下（之后经 [`StreamTx::put`] 放，不再等）。读的一方没了 ⇒ `None`。
    async fn reserve(&self) -> Option<u64> {
        self.room.acquire().await.ok()?.forget();
        Some(1 + self.reserve_now())
    }

    /// 接介质那一份用（开成那一下头一回给对端的额度）：不等，此刻有多少空位占多少，之后经 [`Flows::attach`] 的 `granted` 记账。
    pub fn reserve_now(&self) -> u64 {
        let free = u32::try_from(self.room.available_permits()).unwrap_or(u32::MAX);
        match self.room.try_acquire_many(free) {
            Ok(p) if free > 0 => {
                p.forget();
                u64::from(free)
            }
            Ok(_) | Err(_) => 0,
        }
    }

    /// 放进已经占好空位的一段（不等）。
    fn put(&self, body: Body) {
        if !self.shut.load(Ordering::Acquire) {
            self.q.send(Piece::Bytes(body)).discard(Why::PeerGone);
        }
    }
}

impl Drop for StreamTx {
    fn drop(&mut self) {
        self.shut(Err(OursFault::Cancelled.into()));
    }
}

impl StreamRx {
    /// 下一格：原样字节，最后恰好一次 `End`，之后 `None`。
    pub async fn recv(&mut self) -> Option<Piece> {
        if self.over {
            return None;
        }
        match self.q.recv().await {
            Some(Piece::Bytes(b)) => {
                self.room.add_permits(b.0.len());
                Some(Piece::Bytes(b))
            }
            Some(Piece::End(r)) => {
                self.over = true;
                self.room.close();
                Some(Piece::End(r))
            }
            // 写的一半丢掉时总会先说 `End`：到这里是写的一半连同这一句都没了，照「结束过了」答。
            None => {
                self.over = true;
                None
            }
        }
    }
}

impl Drop for StreamRx {
    fn drop(&mut self) {
        self.room.close();
    }
}

/// 往介质上写的三样（一条流上）。
#[derive(Debug)]
pub enum Emit {
    /// 原样字节（不超过对端给的额度，也不超过帧上限）。
    Bytes(Body),
    /// 本端还能再收这么多字节（累加）。
    Credit(u64),
    /// 关。
    Shut(Result<(), CallError>),
}

/// 一种介质：把 [`Emit`] 写到对端去。回环那条是写帧的队列（客户端 · 路由器），webview 那一跳是 Tauri Channel。
pub trait Link: Send + Sync + 'static {
    /// 按序写出一样；`false` ＝ 介质已经没了（没了那一下由介质自己的读那一侧报 [`Flows::lost`]）。
    fn emit(&self, id: u64, what: Emit) -> BoxFuture<'static, bool>;
}

/// 一条流挂在介质上时的账。
struct Slot {
    /// 介质来的字节放进这里（交给本端的用户）。
    to_user: Arc<StreamTx>,
    /// 用户往外写的那条管的空位：关掉 ⇒ 用户当场写不进。
    from_room: Arc<Semaphore>,
    /// 本端给出去、对端还没用掉的额度。
    owed: u64,
    /// 往外发的两个任务的收工信号。
    done: CancelToken,
}

struct FlowsInner {
    link: Arc<dyn Link>,
    /// 一帧体的上限（宿主交进来的那个）。
    chunk: usize,
    map: Mutex<HashMap<u64, (Slot, Arc<Semaphore>)>>,
    /// 介质没了那一句（[`Flows::lost`] 记下）：之后挂上来的当场照它关。
    lost: Mutex<Option<CallError>>,
}

/// 一条介质上的全部流：把进程内的一端接到介质上的**唯一**那一份。克隆便宜。
#[derive(Clone)]
pub struct Flows(Arc<FlowsInner>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Flows {
    /// 一条介质：`chunk` 是一帧体的上限（宿主交进来的）。
    pub fn new(link: Arc<dyn Link>, chunk: usize) -> Self {
        Self(Arc::new(FlowsInner {
            link,
            chunk: chunk.max(1),
            map: Mutex::new(HashMap::new()),
            lost: Mutex::new(None),
        }))
    }

    /// 把一端挂到介质上，编号 `id`：`credit` 是对端已经给的额度，`granted` 是本端已经给对端的（开那一下里说过的）。
    /// 要在 tokio 运行时里调（起往外发与续额度两个任务）。
    pub fn attach(&self, id: u64, end: StreamEnd, credit: u64, granted: u64) {
        if let Some(p) = self.register(id, end, credit, granted) {
            p.start();
        }
    }

    /// 挂的头一半：先记账（之后对端来的字节 · 额度当场认得），往外发的两个任务等 [`Parked::start`] 再起。
    /// 开成的一方要先回「开成了」那一句、再起任务时用：记账在回之前，早到的帧不丢；字节在回之后，不抢在「开成了」前头。
    /// 介质已经没了（[`Flows::lost`] 之后）⇒ 当场照那一句关，`None`。
    pub fn register(&self, id: u64, end: StreamEnd, credit: u64, granted: u64) -> Option<Parked> {
        let StreamEnd { tx, rx } = end;
        let to_user = Arc::new(tx);
        let credit = Arc::new(Semaphore::new(
            usize::try_from(credit)
                .map_or(Semaphore::MAX_PERMITS, |c| c.min(Semaphore::MAX_PERMITS)),
        ));
        let done = CancelToken::new();
        {
            let mut map = lock(&self.0.map);
            if let Some(why) = lock(&self.0.lost).clone() {
                drop(map);
                to_user.shut(Err(why));
                return None;
            }
            map.insert(
                id,
                (
                    Slot {
                        to_user: Arc::clone(&to_user),
                        from_room: Arc::clone(&rx.room),
                        owed: granted,
                        done: done.clone(),
                    },
                    Arc::clone(&credit),
                ),
            );
        }
        Some(Parked {
            flows: self.clone(),
            id,
            rx,
            to_user,
            credit,
            done,
        })
    }
    /// 这个编号此刻挂着。
    pub fn has(&self, id: u64) -> bool {
        lock(&self.0.map).contains_key(&id)
    }

    /// 介质上来了这条流的一段字节。超了本端给的额度 ⇒ 两头都收 `Ours{Broken}`。不认得的编号（关了之后迟到的）不理。
    pub fn bytes(&self, id: u64, body: Body) {
        let n = body.0.len() as u64;
        let over = {
            let mut map = lock(&self.0.map);
            let Some((slot, _)) = map.get_mut(&id) else {
                return;
            };
            if n > slot.owed {
                true
            } else {
                slot.owed -= n;
                slot.to_user.put(body);
                false
            }
        };
        if over {
            self.close_and_tell(id, Err(OursFault::Broken.into()));
        }
    }

    /// 对端给了额度（累加）。
    pub fn credit(&self, id: u64, more: u64) {
        let sem = lock(&self.0.map).get(&id).map(|(_, c)| Arc::clone(c));
        let Some(sem) = sem else { return };
        match usize::try_from(more) {
            Ok(m) if m <= Semaphore::MAX_PERMITS - sem.available_permits() => sem.add_permits(m),
            Ok(_) | Err(_) => self.close_and_tell(id, Err(OursFault::Broken.into())),
        }
    }

    /// 对端关了这条流。
    pub fn shut(&self, id: u64, r: Result<(), CallError>) {
        self.close(id, r);
    }

    /// 介质没了：每条流恰好收一次 `End(Err(why))`。
    /// 之后才挂上来的（开成得晚的）当场照同一句关（[`Flows::register`]）。
    pub fn lost(&self, why: &CallError) {
        let ids: Vec<u64> = {
            let map = lock(&self.0.map);
            *lock(&self.0.lost) = Some(why.clone());
            map.keys().copied().collect()
        };
        for id in ids {
            self.close(id, Err(why.clone()));
        }
    }

    /// 本端这一侧收尾：摘账、两个任务收工、用户写不进、用户收一次 `End(r)`。已经摘过 ⇒ `false`。
    fn close(&self, id: u64, r: Result<(), CallError>) -> bool {
        let Some((slot, _)) = lock(&self.0.map).remove(&id) else {
            return false;
        };
        slot.done.cancel();
        slot.from_room.close();
        slot.to_user.shut(r);
        true
    }

    /// 同上，再告诉对端（另起一个任务写，调用处可以不在异步里）。
    fn close_and_tell(&self, id: u64, r: Result<(), CallError>) {
        if self.close(id, r.clone()) {
            let link = Arc::clone(&self.0.link);
            tokio::spawn(async move { link.emit(id, Emit::Shut(r)).await });
        }
    }

    /// 往外发：用户写进来的字节按对端的额度切帧写出去；用户关了 ⇒ 告诉对端。
    async fn outward(
        self,
        id: u64,
        mut from_user: StreamRx,
        credit: Arc<Semaphore>,
        done: CancelToken,
    ) {
        let link = Arc::clone(&self.0.link);
        loop {
            let piece = tokio::select! {
                p = from_user.recv() => p,
                () = done.cancelled() => return,
            };
            match piece {
                Some(Piece::Bytes(b)) => {
                    let mut rest: &[u8] = &b.0;
                    while !rest.is_empty() {
                        tokio::select! {
                            p = credit.acquire() => match p {
                                Ok(p) => p.forget(),
                                // 信号量只在被关时出错，本文件从不关它。
                                Err(_closed) => return,
                            },
                            () = done.cancelled() => return,
                        }
                        let want = rest.len().min(self.0.chunk) - 1;
                        let extra =
                            u32::try_from(credit.available_permits().min(want)).unwrap_or(0);
                        let extra = match credit.try_acquire_many(extra) {
                            Ok(p) => {
                                p.forget();
                                extra as usize
                            }
                            Err(_) => 0,
                        };
                        let (now, later) = rest.split_at(1 + extra);
                        if !link.emit(id, Emit::Bytes(Body(now.to_vec()))).await {
                            return;
                        }
                        rest = later;
                    }
                }
                Some(Piece::End(r)) => {
                    if self.close(id, r.clone()) {
                        link.emit(id, Emit::Shut(r)).await;
                    }
                    return;
                }
                None => return,
            }
        }
    }

    /// 续额度：用户读走多少，本端那条管就腾出多少，照数告诉对端；用户不读了（丢了读的一半）⇒ 关。
    async fn regrant(self, id: u64, to_user: Arc<StreamTx>, done: CancelToken) {
        let link = Arc::clone(&self.0.link);
        loop {
            let got = tokio::select! {
                k = to_user.reserve() => k,
                () = done.cancelled() => return,
            };
            // 用户丢了读的那一半：本端不再收，只是不再续额度（对端已给的照记账、到了丢掉）。
            // 整条什么时候关只由往外那一半说（读到 `End`）：不然先 `shut` 再丢端，还压着的尾巴与原因会被截掉。
            let Some(k) = got else { return };
            match lock(&self.0.map).get_mut(&id) {
                Some((slot, _)) => slot.owed += k,
                None => return,
            }
            if !link.emit(id, Emit::Credit(k)).await {
                return;
            }
        }
    }
}

/// 记了账、往外发的任务还没起的一条流（[`Flows::register`]）。丢掉它不起任务：照旧在账上，由对端的 `Shut` 或介质没了收掉。
pub struct Parked {
    flows: Flows,
    id: u64,
    rx: StreamRx,
    to_user: Arc<StreamTx>,
    credit: Arc<Semaphore>,
    done: CancelToken,
}

impl Parked {
    /// 起往外发与续额度两个任务。要在 tokio 运行时里调。
    pub fn start(self) {
        let Parked {
            flows,
            id,
            rx,
            to_user,
            credit,
            done,
        } = self;
        tokio::spawn(flows.clone().outward(id, rx, credit, done.clone()));
        tokio::spawn(flows.regrant(id, to_user, done));
    }
}

/// 关的原因 ⇒ `Shut` 头里那一格 ＋ 帧体（`Refused` 的体）。
pub fn shut_to_wire(r: Result<(), CallError>) -> (Option<WireErr>, Vec<u8>) {
    match r {
        Ok(()) => (None, Vec::new()),
        Err(e) => {
            let (w, body) = err_to_wire(e);
            (Some(w), body)
        }
    }
}

/// `Shut` 头里那一格 ＋ 帧体 ⇒ 关的原因。
pub fn shut_from_wire(err: Option<WireErr>, body: Vec<u8>) -> Result<(), CallError> {
    match err {
        None => Ok(()),
        Some(w) => Err(err_from_wire(w, body)),
    }
}

/// 一样 [`Emit`] 在回环那条上的帧。
pub fn emit_to_wire(id: u64, what: Emit) -> (Head, Vec<u8>) {
    match what {
        Emit::Bytes(b) => (Head::Bytes { id }, b.0),
        Emit::Credit(bytes) => (Head::Credit { id, bytes }, Vec::new()),
        Emit::Shut(r) => {
            let (err, body) = shut_to_wire(r);
            (Head::Shut { id, err }, body)
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/comms/inward/chan/wire_tests.rs"]
mod tests;
