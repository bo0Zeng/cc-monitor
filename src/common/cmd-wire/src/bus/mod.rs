//! cc-bus 信封中传输的值：[`BusAct`]（消息的用途）。线上是英文码，显示文案由各端按码从文案表获取。

use serde::{Deserialize, Serialize};

/// 消息的用途（线上码；显示为 问 · 答 · 请 · 告知 · 交回 · 更正，文案在文案表 `ccBus.act.*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/bus/"))
)]
#[serde(rename_all = "snake_case")]
pub enum BusAct {
    /// 提问。
    Ask,
    /// 回答（回复某条提问）。
    Answer,
    /// 请求（要求对方执行某项任务）。
    Request,
    /// 告知。
    Inform,
    /// 交回（handback：任务完成，回复对应的请求）。
    Handback,
    /// 更正（修正之前发送的某条消息）。
    Correct,
}

impl BusAct {
    /// 该用途是否必须指明回复的消息（`re`）：回答 · 交回 · 更正。判定只在此处（后端信封校验调用它）。
    pub fn needs_re(self) -> bool {
        matches!(self, BusAct::Answer | BusAct::Handback | BusAct::Correct)
    }
}
