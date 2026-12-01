//! 「这条流在订阅哪些会话」的请求（`stream-watch`）的请求参数与响应；attach 行的 `watch` 字段使用同一份请求参数（附加即生效）。
//! 后端 · 桌面 · 手机共用同一份定义。

use serde::{Deserialize, Serialize};

/// `stream-watch` 响应中的一项：该会话刚加入这条流的订阅列表，它的记录从第 `seq` 行起推送
/// （`seq` 与行帧使用同一个行号空间）；`[0, seq)` 一段由客户端按骨架补齐（`history-index` 从上次的末尾续读）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct WatchFrom {
    /// 会话 id。
    pub sid: String,
    /// 该会话记录在所在机器上的绝对路径。
    pub path: String,
    /// 这条流从这一行起推送它。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
}

/// `stream-watch` 的请求参数：订阅哪些会话（全量替换）＋ 需要哪些会话的主线外列表、本地各已有什么（`branch`；不提供 ＝ 一份都不要）
/// ＋ 本地仍保留、需要该机器说明去向的会话（`kept`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct WatchAsk {
    /// 订阅的会话 id（为空 ＝ 不订阅任何会话）。
    pub sids: Vec<String>,
    /// 需要哪些会话的主线外列表、本地各已有什么（可缺省 ＝ 一份都不要）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub branch: Vec<BranchHeld>,
    /// 本地仍保留记录、需要该机器说明其去向的会话 id：该机器报完列表后仍未提及的，这条连接收到一帧「已结束」（可缺省 ＝ 一个都没有）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub kept: Vec<String>,
}

/// `stream-watch.branch` 的一项：这条连接需要该会话的主线外列表；本地已有该记录（`path`）的前 `at` 条、摘要 `sum`（来自上一帧 `session_branch`）。
/// 本地什么都没有时为 `at: 0`、不带 `path` / `sum`。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct BranchHeld {
    pub sid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub path: Option<String>,
    /// 本地副本的前几条（取本地最后一帧 `session_branch` 的 `at + off.len()`；本地没有时为 `0`）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub sum: Option<String>,
}

/// `stream-watch` 的响应。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct WatchReply {
    /// 刚加入订阅列表的会话，每份记录一项（已在列表中的不返回）。
    pub from: Vec<WatchFrom>,
}
