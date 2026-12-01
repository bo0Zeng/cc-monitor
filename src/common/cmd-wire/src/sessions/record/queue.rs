//! 会话输入队列三条命令（`session-queue-put` · `-cancel` · `-read`）的线上格式；队列列表（[`QueueList`]）也是 `changed {session_queue}` 的数据体。
//! 发往一条会话的每一句消息都排进该会话的队列，队列存储在会话所在机器（所属机器）上，序号由所属机器分配。判定（去重 · 单端保序 · 分配序号 · 取消 · 未送达）只在后端
//! `history/session_queue.rs`；这里只定义结构。

use crate::{Machine, Sid};
use serde::{Deserialize, Serialize};

/// 所属机器记住已见过 · 已取消的编号的时长（毫秒，所属机器的时钟；用于重发去重）：按时间、不按条数 —— 两端的待发送消息可能挂好几天（离线、回执丢失），
/// 重新连接后按原编号重新提交，所属机器必须仍能识别它。两端待发送消息的有效期就是它：挂得比它久的不再按原编号自动重新提交（界面经生成的 `judgment-rules.ts` 读取，不另写一份）。
pub const SEEN_KEEP_MS: i64 = 30 * 24 * 3600 * 1000;

/// 发送一句（`session-queue-put`）时目标机器返回的错误码中算作**无回执**的几个（不确定不说成失败）：留在待发送队列，重新连接后按原编号重新提交（带幂等键，可安全重试）。
/// 无法连接该机器（`offline`）· 已提交但未等到响应（`unsure`）· 同编号的请求正在投递（`doing`）。码名定义在后端 `SessionQueuePutErr` 码表；
/// 两端经生成的那一份读取（界面 `judgment-rules.ts`、手机 `gen/Generated.kt`），不另写。
pub const PUT_NO_RECEIPT: [&str; 3] = ["offline", "unsure", "doing"];

/// 发送一句时目标机器返回的错误码中需要**读取所属机器的队列列表**才能确定的几个：上一次投递中途断开（`cut`）。不重新提交、不标为拒绝：
/// 列表 `sent` 或队列中有该编号表示已送达；都没有表示无法确定是否送达。不在这张表与 [`PUT_NO_RECEIPT`] 中的错误码表示该机器拒绝了。
pub const PUT_READ_LIST: [&str; 1] = ["cut"];

/// 发送一句时等待目标机器响应的时长（毫秒）：超时视为无回执，重新连接后按原编号重新提交。
pub const PUT_WAIT_MS: i64 = 20_000;

/// 队列中一条消息的当前状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum QueueState {
    /// 排队中（已有序号，等待投递）。
    Queued,
    /// 已送达：已投递到终端，但尚未在会话记录中识别到（识别到之后才移出列表、进入 `sent`）。
    Handed,
    /// 会话结束时仍未发送 · 无法送达：保留在列表中供发送方查看，取消后才消失。
    Undelivered,
}

/// 列表中的一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueueItem {
    /// 所属机器分配的序号（放入队列时分配，按到达顺序）。顺序只看它。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub seq: Option<u64>,
    /// 发送端给出的唯一 id（用于重发去重）。
    pub id: String,
    /// 发送端。
    pub end: String,
    /// 消息文字。
    pub text: String,
    /// 随这条消息发送的附件编号（`session-attachment-commit` 返回的，按顺序）；没有时省略。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub attachments: Vec<String>,
    /// 这条消息是对已发送消息的编辑（发送时选择的回退方式）：投递时先回退到那条消息之前再发送它；普通消息时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rewind: Option<crate::sessions::launch::rewind::Rewind>,
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub state: QueueState,
    /// 这条消息当前在等待什么，由会话所在机器写好（发送中 · 等确认 · 等回答 · 回答后发送 · 未送达会话 · {原因}；与回执说明相同）：
    /// 不写序位、不写发送端；各端原样显示，不按 `state` 自行选择文字。
    pub said: String,
}

/// 一条会话当前的队列列表：已送达的按序号在前，排队中的按序号，未送达的按序号在最后。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct QueueList {
    pub items: Vec<QueueItem>,
    /// 最近在会话记录中识别到的几条消息的 id（包括已送达后被撤回的；先识别到的在前，只保留最近几条）。出现在 `sent` 中表示该消息已出队、
    /// 消息流中已有对应记录，两端据此收起待发送项（与收到回执的结果相同）。
    pub sent: Vec<String>,
}

/// `session-queue-put` 的请求参数：向 `machine` 上 `sid` 会话发送一句消息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionQueuePutReq {
    /// 会话所在的机器（本机为 `<local>`）。
    pub machine: Machine,
    pub sid: Sid,
    /// 发送端给出的唯一 id（该端待发送队列中这条消息的编号）：同一 id 重复发送只入队一次。
    pub id: String,
    /// 发送端。
    pub end: String,
    pub text: String,
    /// 随这条消息发送的附件编号（按顺序）。会话所在机器当场按会话工作目录查找：有一份不存在时拒绝（`attachment_gone`），不写入任何字节。缺省为不带。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub attachments: Vec<String>,
    /// 对已发送消息的编辑（确认时才带）：投递时先在会话中回退到 `rewind.to` 那条消息之前，再发送 `text`。普通消息不带。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rewind: Option<crate::sessions::launch::rewind::Rewind>,
}

/// `session-queue-put` 本次的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum QueuePutOutcome {
    /// 已入队（已有序号）。
    Queued,
    /// 该 id 已接收过：不再入队（该消息当前状态见 `seq` · `said`；已发送或已取消时没有 `seq`）。
    Seen,
}

/// `session-queue-put` 的回执：会话所在机器已落盘。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueuePut {
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub outcome: QueuePutOutcome,
    /// 该消息的序号（已发送 · 已取消的没有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub seq: Option<u64>,
    /// 该消息当前状态，由会话所在机器写好（发送中 · 等确认 · 等回答 · 回答后发送 · 已送达 · 已取消），与列表说明相同。
    pub said: String,
}

/// `session-queue-cancel` 的请求参数：取消 `machine` 上 `sid` 会话队列中的 `id`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct SessionQueueCancelReq {
    pub machine: Machine,
    pub sid: Sid,
    pub id: String,
}

/// `session-queue-cancel` 的响应：是否取消成功 ＋ 取消后的完整队列列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct QueueCancelled {
    /// `true` 表示这条消息不会再送达会话（已取消 · 此前已取消 · 先取消后到达记为已取消）；`false` 表示已送达会话或正在发送，无法撤回，未做任何改动。
    pub cancelled: bool,
    /// 会话所在机器写好的说明（已取消 · 正在发送 · 已送达会话各一句），两端原样显示。
    pub said: String,
    pub queue: QueueList,
}

/// `session-queue-read` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct SessionQueueReadReq {
    pub machine: Machine,
    pub sid: Sid,
}

// ── 桌面那一端的待发（本机后端替界面管：`control/sessions/record/outbox_desk.rs`；怎么判只住 `face_core::outbox`）──
// 界面只问本机这几条、只订 `changed {outbox}`；投一句（`session-queue-put`）由本机后端交，界面不交。

/// `outbox-say` 的请求参数：向 `machine` 上 `sid` 会话发送一句消息（编号 · 时刻由本机后端生成，不由发送端提供）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxSayReq {
    pub machine: Machine,
    pub sid: Sid,
    pub text: String,
    /// 随这条消息发送的附件编号（按顺序）；缺省为不带。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub attachments: Vec<String>,
    /// 对已发送消息的编辑：投递时先回退到 `rewind.to` 之前；普通消息不带。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rewind: Option<crate::sessions::launch::rewind::Rewind>,
}

/// `outbox-say` 的响应：该消息本次的结果。进行中时若它已先离开待发送队列（列表显示已发送为 `sent`；取消成功为 `cancelled`），立即返回。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum OutboxEnd {
    /// 收到回执（该机器写好的说明）。
    Receipt { said: String },
    /// 该机器报告已送达会话。
    Sent,
    /// 该机器拒绝（该机器写好的说明）：保留在待发送队列，可撤回或重新发送。
    Refused { said: String },
    /// 无回执：保留在待发送队列，该机器重新连接后按原编号重新提交（说明来自本次请求的响应）。线上字 `none` 按变体名输出，不另加重命名。
    None { said: String },
    /// 无法确定是否送达：保留在待发送队列，不再提交。
    Unclear,
    /// 进行中时已取消成功。
    Cancelled,
}

/// `outbox-withdraw` 的请求参数：撤回待发送队列中的一条消息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxWithdrawReq {
    pub machine: Machine,
    pub sid: Sid,
    pub id: String,
}

/// `outbox-withdraw` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum OutboxWithdrawn {
    /// 撤回成功（被拒过的 · 从未提交过的不查询该机器，因此没有列表）：文字回到输入框。
    Back {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        queue: Option<QueueList>,
    },
    /// 撤回失败（正在发送 · 已发送）：视为已送达，`said` 是撤回响应中该机器的说明。
    In { said: String, queue: QueueList },
    /// 撤回请求未获响应 · 无法确定是否送达：文字不回到输入框，`said` 照常显示、`detail` 放入可复制详情。
    Lost { said: String, detail: String },
    /// 忽略：撤回请求仍在途中 · 不在待发送队列中 · 随启动会话一起提交中。
    Ignored,
}

/// `outbox-listed` 的请求参数：该机器上该会话队列列表中的编号（已送达的 `sent` · 队列中的 `queued`），不是列表本身。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxListedReq {
    pub machine: Machine,
    pub sid: Sid,
    pub sent: Vec<String>,
    pub queued: Vec<String>,
}

/// `outbox-view` 的请求参数：该会话当前的待发送视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxViewReq {
    pub machine: Machine,
    pub sid: Sid,
}

/// `outbox-ack` 的请求参数：该会话尚未确认的结果，本端已处理到第几号（含）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxAckReq {
    pub machine: Machine,
    pub sid: Sid,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub upto: u64,
}

/// `outbox-adopt` 的请求参数：旧版界面本地存储中的待发送数据，原样传入（`<机器>\0<sid>` ⇒ 消息列表）。5.2.0 起提供，5.4.0 删除。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxAdoptReq {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub pending: serde_json::Value,
}

/// `outbox-adopt` 的响应：接收了几句 · 因格式不对丢弃了几句（同编号已存在的两种都不计）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxAdopted {
    pub took: u32,
    pub dropped: u32,
}

/// 待发送栏中一条消息的色调。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum OutboxTone {
    /// 进行中。
    Plain,
    /// 已提交但无回执 · 撤回中 · 无法确定 · 超过有效期：淡色显示。
    Faint,
    /// 该机器拒绝：错误色。
    Refused,
}

/// 待发送栏中的一条消息（按 `face_core::outbox::row` 写好）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxRow {
    pub id: String,
    pub text: String,
    /// 该消息当前状态。
    pub said: String,
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub tone: OutboxTone,
    /// 是否显示［撤回］。
    pub withdrawable: bool,
}

/// 已收到回执、但该机器的列表中尚未出现的消息（消息流末尾按回执说明继续显示，列表中出现后即移除）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct OutboxLanded {
    pub id: String,
    pub text: String,
    pub said: String,
}

/// 一条结果的类别（发送消息的 · 撤回消息的）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum OutboxNoteAt {
    Receipt {
        said: String,
    },
    Sent,
    Refused {
        said: String,
    },
    Unclear,
    /// 撤回成功：文字回到输入框。
    Back {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        queue: Option<QueueList>,
    },
    /// 撤回失败：视为已送达。
    In {
        said: String,
        queue: QueueList,
    },
    /// 撤回请求未获响应 · 无法确定的消息从本地移除。
    Lost {
        said: String,
        detail: String,
    },
}

/// 一条尚未确认的结果：`n` 按记录表单调递增（确认进度见 `outbox-ack`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxNote {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub n: u64,
    pub id: String,
    pub text: String,
    /// 对已发送消息的编辑：回退到哪条消息之前（草稿据此记录）；普通消息时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rewind_to: Option<String>,
    /// 这条消息带有附件。
    pub carried: bool,
    pub what: OutboxNoteAt,
}

/// 一条会话当前的待发送视图（`outbox-view` 的响应，也是 `changed {outbox}` 的数据体）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxShown {
    pub machine: Machine,
    pub sid: Sid,
    /// 输入框上方的待发送栏（先提交的在前）。
    pub rows: Vec<OutboxRow>,
    pub landed: Vec<OutboxLanded>,
    /// 编辑框中［回退并发送］应置灰的几个 `to`：上一版仍在撤回中 · 无法确定。
    pub edit_held: Vec<String>,
    pub edit_unclear: Vec<String>,
    /// 尚未确认的结果（先产生的在前）。
    pub ends: Vec<OutboxNote>,
}
