//! 「你说过的话」清单：会话里每一条主线用户输入，按文件顺序。大纲的数据源，判定（四条口径）全仓只这一个住址；
//! 冷开扫描图（`record_scan`）逐行问它；帧命令 `history-user-inputs` 从那张图上切页（`faces/sessions/history/history_face.rs`），本机与远端同一条路。
//!
//! # 口径
//!
//! 「一条用户输入」＝ 同时满足的 jsonl 记录：
//! 1. 是 user 记录，且人在这里说了话（适配层判「谁说的」，即那一家一拍里的 `Said`；人打的 · 粘贴的 ·
//!    斜杠命令 · `!` 输入算，agent 发来的 · 后台通知 · 系统注入 · 压缩摘要 · 中断标记 · 工具结果 · 输出回显都不算）；
//! 2. 不属于任何子运行（适配层 `RecordFace::run_of` 答不出）—— 子运行里的话是主线派下去的活，不是人在这个会话里说的；
//! 3. 有 id（列出来要跳得过去）。

use crate::agents::beat::Beat;
use crate::agents::UserTextExt as _;
use serde_json::Value;

/// 清单上一条显示多少字（Unicode 标量计）。超出截断加省略号。
pub(crate) const EXCERPT_MAX: usize = 80;

/// 一条可点的清单项。键名全称（一个会话最多几百条，省字节不值得牺牲可读）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct UserInputRow {
    /// 这一句那一行在记录里的字节起点（分页的续点按它给；逐条认的那一处不知道位置时是 0，由扫的那一处填）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    /// 这一句的行号（与实时行的 `seq` 同一个空间；跳过去时按它物化）。同 `at`，由扫的那一处填。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) line: u64,
    pub uuid: String,
    /// 记录的 `timestamp`；没有 ⇒ 空串。
    pub timestamp: String,
    /// 摘要：多行/多空白压成一行，截到 [`EXCERPT_MAX`]。
    pub excerpt: String,
}

/// 一条**已解析**的记录（`kind` 那一家的）→ 是用户输入就给一条 [`UserInputRow`]（一拍现算；手上已有一拍的走 [`user_input_given`]）。
pub(crate) fn user_input_of(kind: &str, v: &Value) -> Option<UserInputRow> {
    user_input_given(kind, v, &crate::agents::beat_of(kind, v)?)
}

/// 一条**已解析**的记录（`kind` 那一家的，`beat` 是它的一拍）→ 是用户输入就给一条 [`UserInputRow`]。**口径的唯一住址**（见头注）。
///
/// 冷开扫描图（[`super::super::record_scan`]）每行解析一次、一拍算一次，轮次 · 骨架索引 · 这里吃同一拍；**判定没有第二份**。
pub(crate) fn user_input_given(kind: &str, v: &Value, beat: &Beat) -> Option<UserInputRow> {
    if crate::agents::run_of_record(kind, v).is_some() {
        return None;
    }
    let uuid = beat.id.as_deref().filter(|u| !u.is_empty())?;
    let body = beat.said()?.speech()?;
    let body = body.as_str();
    Some(UserInputRow {
        at: 0,
        line: 0,
        uuid: uuid.to_string(),
        timestamp: beat.at.as_deref().unwrap_or("").to_string(),
        excerpt: excerpt(body),
    })
}

/// 摘要：压过空白、截到 [`EXCERPT_MAX`] 字（`copy_core::clip_flat` 只走到够数为止，44 万字的一条不整段压）。
pub(crate) fn excerpt(text: &str) -> String {
    copy_core::clip_flat(text, EXCERPT_MAX)
}

#[cfg(test)]
#[path = "../../../../tests/backend/observe/recognize/user_inputs_tests.rs"]
mod tests;
