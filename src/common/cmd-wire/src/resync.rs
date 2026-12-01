//! `resync`（手动重新同步）的请求参数与响应：后端 `stream/resync_face.rs` 按它响应，桌面端的 `comms/resident-client` 按它读取该机器当前的能力信息。

use crate::frame::Unavailable;
use serde::{Deserialize, Serialize};

/// `resync` 的请求参数。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct ResyncReq {
    /// 可选：提供 ⇒ 只同步该会话（关卡 2「同步后重试」，不允许空串）；省略 / `null` ⇒ 整台机器。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub sid: Option<String>,
}

/// `resync` 的响应：本次同步的差异 ＋ 该机器**当前**的能力信息（与 hello 中的两个字段由同一函数生成、格式相同）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Resynced {
    /// 本次补发 `session_added` 通知的会话数。
    pub added: usize,
    /// 补发移除的会话数（各 watcher 取最大值：监视的是同一台机器）。
    pub removed: usize,
    /// 显示文案（补读的条数 ＋ 差异；无订阅者 ⇒ 对应文案）：后端按本次差异生成，界面原样显示。
    /// 写入的 `@ccm_sid` 数 · 补读的行数 · 完成的 watcher 数只体现在该文案中，不单独上线（没有读取方）。
    pub said: String,
    /// 该机器当前可接收但无法执行的命令（同 hello 中的对应字段）：握手之后才安装 tmux 的机器，通过「重新同步」让客户端识别。
    pub unavailable: Vec<Unavailable>,
}
