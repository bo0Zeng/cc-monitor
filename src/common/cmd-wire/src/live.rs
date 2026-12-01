//! 实时卡片（`live_card` 帧）的线上格式 —— 两端共用同一份：后端按这里的类型发送（`observe::live` 生成的视图数据，`wire::Frame::LiveCard`），
//! 手机内嵌的 Rust 核心与界面按这里的类型解析（界面使用由此导出的类型，`src/frontend/ui/generated/`）。
//! 归一化流中块的种类（[`BlockKind`]）也定义在这里：卡片中每个块的种类即为它。
//! 文本块传输的是已解析的顶层块（[`MdBlock`]，后端只解析一次）；每收到一段文本只传输「前若干块不变 ＋ 尾部」（[`LiveOp::Text`]）。

use crate::sessions::record::md::MdBlock;
use serde::{Deserialize, Serialize};

/// 归一化流中块的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Text,
    Thinking,
    Tool,
    Other,
}

/// `live_card` 帧的消息体：哪个会话、哪个运行的哪张卡片，该卡片在本连接上的帧序号，以及本帧的操作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct LiveCard {
    /// 会话 id。
    pub sid: String,
    /// 所属的子 agent 运行；缺失 ＝ 主运行（主标签页只显示主运行）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub run: Option<String>,
    /// 卡片编号（本进程的段号，在整台机器内唯一）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub card: u64,
    /// 该卡片在本连接上的帧序号：`open` 从 0 开始，之后连续。与上一帧不连续 ⇒ 暂不显示该卡片，等待下一个 `open` / `close`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub n: u64,
    /// 本帧的操作。
    #[serde(flatten)]
    pub op: LiveOp,
}

/// 实时卡片单帧的操作（`op` 是标签）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LiveOp {
    /// 完整卡片（新建 · 本连接刚开始订阅该会话 · 发件队列曾满 · 正文曾截断头部）：按它整体替换。
    Open {
        /// 核对键（与该轮记录的 `rid` 相同）。
        rid: String,
        phase: LivePhase,
        /// 正文已截断头部（只保留尾部）。
        clipped: bool,
        /// 各块，按块编号排列。
        blocks: Vec<LiveBlock>,
    },
    /// 第 `i` 块开始（种类字段名为 `block`：`kind` 已用作帧的标签）。
    Block {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        i: u64,
        block: BlockKind,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        tool: Option<String>,
    },
    /// 第 `i` 块（文本块）追加一段文本：其顶层块的前 `keep` 块不变，从第 `keep` 块起替换为 `tail`
    /// （后端只重新解析最后一个顶层块之后的部分，`tail` 通常只有一两块）。
    Text {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        i: u64,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        keep: u64,
        tail: Vec<MdBlock>,
    },
    /// 上游输出已结束，等待写入记录。
    Awaiting,
    /// 移除卡片（原因见 [`LiveWhy`]；客户端对所有原因的处理相同：移除）。
    Close { why: LiveWhy },
}

/// 实时卡片当前所处的阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum LivePhase {
    /// 上游仍在输出。
    Streaming,
    /// 上游输出已结束，该轮记录尚未到达。
    Awaiting,
}

/// 实时卡片中的一个块。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct LiveBlock {
    pub kind: BlockKind,
    /// 文本块已到达正文解析出的顶层块（只有文本块有；思考不展开、工具参数不显示）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub md: Option<Vec<MdBlock>>,
    /// 工具块的工具名。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub tool: Option<String>,
}

/// 移除卡片的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum LiveWhy {
    /// 该轮记录已到达（整轮覆盖）。
    Record,
    /// 上游中途断开（Esc 中断 · 上游断开 · 流转发时缺少序号）。
    Broken,
    /// 上游以错误结束。
    Error,
    /// 达到上限被淘汰（同一运行 2 张 · 整台机器 16 张）。
    Evicted,
    /// 会话已移除 / 子 agent 运行已结束。
    Gone,
    /// 已不在本连接的订阅列表中。
    Unwatched,
}

// ───────────── 折好的成品（`face_core::live::Board` 折出来的那一形；本机后端替别台折好转来，界面 · Kotlin 照画） ─────────────

/// 实时卡片的当前状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct LiveCardNow {
    /// 卡片编号（在该机器内唯一）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub card: u64,
    /// 核对键（与该轮记录的 `rid` 相同）。
    pub rid: String,
    pub phase: LivePhase,
    /// 正文已截断头部（只保留尾部）。
    pub clipped: bool,
    /// 首行（生成中 · 已生成、等待写入记录）：由后端生成，两端原样显示。
    pub head: String,
    /// 正文，一组顶层块：截断过头部时先有一段说明 · 思考与工具块各一段 · 文本块为该机器解析好的块树；两端按块树排版。
    pub body: Vec<MdBlock>,
    /// 运行行中「最近：…」部分（仍在输出、且最后一块是文本 · 思考 · 工具时才有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last: Option<String>,
}

/// 某会话某运行当前的实时卡片（全量，先到的在前）：空 ⇒ 当前没有卡片。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct LiveCards {
    pub sid: String,
    /// 所属的子 agent 运行；缺失 ＝ 主运行。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub run: Option<String>,
    pub cards: Vec<LiveCardNow>,
}

/// 某张卡片只替换了正文尾部：前 `keep` 块不变，从第 `keep` 块起替换为 `blocks`；`last` 取新值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct LiveTail {
    pub sid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub run: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub card: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub keep: u64,
    pub blocks: Vec<MdBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last: Option<String>,
}

/// 归并一帧后发生变化的位置（`t` 是标签）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum LiveChange {
    /// 该位置的当前全量数据（按它整体替换）。
    Whole { whole: LiveCards },
    /// 某张卡片只替换了尾部（本地副本保留前 `keep` 块，追加 `blocks`）。
    Tail { tail: LiveTail },
}

impl LiveChange {
    /// 发生变化的位置。
    pub fn at(&self) -> Where {
        match self {
            LiveChange::Whole { whole } => (whole.sid.clone(), whole.run.clone()),
            LiveChange::Tail { tail } => (tail.sid.clone(), tail.run.clone()),
        }
    }
}

/// 会话及其运行（`None` ＝ 主运行）。
pub type Where = (String, Option<String>);
