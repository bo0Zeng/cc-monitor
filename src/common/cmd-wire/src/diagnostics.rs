//! `diagnostics-report`：日志页「复制诊断信息」的完整文本，由本机后端生成（拼接、计数、判断都在后端 `faces/machines/diagnostics_face.rs`）。
//! 桌面端只提供自身的三项信息：monitor 当前版本号 · 日志文件路径 · `config.json` 原文的顶层键。

use serde::{Deserialize, Serialize};

/// `diagnostics-report` 的请求参数：桌面端自身的信息（后端无法获取的部分）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticsReportReq {
    /// monitor 当前版本号。
    pub version: String,
    /// 当天的日志文件（未写入文件 ⇒ 无）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub log_file: Option<String>,
    /// `config.json` 原文的顶层键（按文件中的顺序；无法读取 ⇒ 空）。
    #[serde(default)]
    pub config_keys: Vec<String>,
}

/// `diagnostics-report` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    /// 整段可复制的诊断文本。
    pub text: String,
    /// 日志页「未识别数据」一行的完整文本（无法读取的机器 · 有未识别数据的机器 · config.json 中的项数；都没有 ⇒ 无）：界面原样显示，不另行计数。
    pub unknown_said: String,
    /// config.json 中无法识别的顶层键（按文件中的顺序；已识别的不包含在内）：设置窗口顶部的提示条按它显示键名，界面不另行计算或计数。
    pub config_unknown_keys: Vec<String>,
}
