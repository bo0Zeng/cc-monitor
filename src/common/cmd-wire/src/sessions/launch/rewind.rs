//! 编辑已发送的消息（长按编辑 · 发送时选择回退方式，等同于在终端里双击 Esc 回退）的线上格式。
//!
//! 所有改动都暂存在发送端：长按 · 编辑文字 · 选择回退方式都不触及会话，只有确认时随改好的消息附带一份 [`Rewind`]
//! 进入该会话的输入队列（待发送 · 收到回执才算发出 · 同编号重发，与普通消息相同）；之后打开回退菜单 · 核对 · 按键 · 发送文字 · 读回都在会话所在机器上进行。
//! 发送时的选项由会话所在机器根据该 agent 的声明给出（[`RewindOptions`]），界面不写死。判定只在后端（`control/sessions/launch/rewind.rs`）。

use crate::{Machine, Sid};
use serde::{Deserialize, Serialize};

/// 回退方式（通用的几种；各 agent 确认页上对应选项的名称由适配层识别）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum RewindHow {
    /// 只回退对话（代码不变），再发送改好的消息。
    Conversation,
    /// 对话和代码一起回退到该消息之前，再发送改好的消息。
    CodeAndConversation,
}

/// 主 agent 正在工作时的回退时机。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum RewindWhen {
    /// 等当前这一轮运行结束再回退（默认；在队列中排队，可取消）。
    AfterTurn,
    /// 立即停止当前这一轮再回退（会中断当前运行）。
    Now,
}

/// 确认时随改好的消息附带的信息：回退到哪条消息之前 · 回退方式 · 回退时机。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rewind {
    /// 被编辑的消息在记录中的 id（`history-user-inputs` 对应行的 `uuid`）：回退到它之前，改好的消息放在它原来的位置。
    pub to: String,
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub how: RewindHow,
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub when: RewindWhen,
}

/// `session-rewind-options` 的请求参数：`machine` 上 `sid` 会话回退到 `to` 消息之前时，当前发送时可选哪些项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct SessionRewindOptionsReq {
    pub machine: Machine,
    pub sid: Sid,
    /// 被编辑的消息在记录中的 id（同 [`Rewind::to`]）：哪些项可选，根据该消息之后发生的事判定。
    pub to: String,
}

/// 「回退方式」的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RewindChoiceRow {
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub how: RewindHow,
    /// 该项的文字（由会话所在机器写好）。
    pub text: String,
    /// 默认选中它（只会落在可选的项上）。
    pub default: bool,
    /// 当前是否可选；不可选时界面显示为灰色并写出 [`Self::why`]。
    pub enabled: bool,
    /// 不可选的原因（由会话所在机器写好）；可选时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
}

/// 「回退时机」的一项（只在主 agent 正在工作时给出）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RewindWhenRow {
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub when: RewindWhen,
    pub text: String,
    pub default: bool,
}

/// `session-rewind-options` 的响应：根据该 agent 的声明给出，界面原样显示（「取消」是界面自身的固定文字，不在这里）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RewindOptions {
    /// 「回退方式」的各项（通用的几种都列出，不可选的显示为灰色并附原因）；为空时表示该 agent 不支持从这里回退（原因见 `said`）。
    pub how: Vec<RewindChoiceRow>,
    /// 「回退时机」的各项；为空时表示主 agent 当前空闲（只有后台子 agent 在运行也算空闲），不显示这一行。
    pub when: Vec<RewindWhenRow>,
    /// 显示说明（由会话所在机器写好）：`how` 为空时说明为什么无法回退；有选项时说明回退前需要知道的事（这条消息之后启动的子 agent 仍在运行）；都没有时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
}
