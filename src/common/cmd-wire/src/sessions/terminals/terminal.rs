//! 有 Rust 客户端的几条终端命令：在一台机器上打开终端（`terminal-ssh`，本机与远程机器使用同一请求，由本机后端响应；主界面与桌面端发送同一条命令）·
//! 退订终端画面（`terminal-unfollow`，由桌面端代界面发送）。

use serde::{Deserialize, Serialize};

/// `terminal-ssh` 的请求参数：目标机器（名称；连接方式按本机后端的机器表组装）＋ 要在该机器上运行的命令。
/// `command`（主界面传入已拼好的命令）与 `cwd`（文件窗口「在此打开终端」只传意图，命令由后端拼接）**至多给一个**；都不给时打开该机器的登录 shell（命令面板「打开终端」）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalSshReq {
    /// 目标机器的名称。
    pub machine: crate::Machine,
    /// 要在该机器上运行的命令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub command: Option<String>,
    /// 在该机器的这个目录中打开登录 shell（字符串，或非 UTF-8 的 `{"b16": "<hex>"}`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, type = "string | { b16: string }")
    )]
    pub cwd: Option<serde_json::Value>,
    /// 该终端显示的会话（只与 `command` 搭配）：给出时在命令行前附加一段，让运行它的 shell 把自己的窗口标签记录到本机后端的数据目录，点击 ↗ 时先据此在本机查找。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sid: Option<crate::Sid>,
}

/// `terminal-unfollow` 的请求参数：退订终端画面的订阅票（monitor 代界面向目标机器退订）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct UnfollowReq {
    /// 退订未登记的票也返回 `ok`（并记录下来：订阅请求若仍在途中，到达后也不再建立订阅）。
    pub ticket: String,
}

/// `terminal-ssh` 的响应：打开窗口时运行的完整命令串 ＋ 命令行。打开窗口只运行 `window`；无法打开窗口时可复制的只有 `line`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SshCommand {
    /// cc-monitor 自己打开的窗口中运行的完整命令串，由本机后端拼好：请求参数给了 `sid` 且记录目录存在时，为前置段（让运行它的 shell 把窗口标签记录到本机后端的数据目录）
    /// ＋ `line` ＋ 收尾段（该命令行一退出就删除该记录；其中是本机数据目录的绝对路径与本机终端方言的写法）；否则就是 `line`。
    pub window: String,
    /// 在本机终端中运行的命令行（远程：Windows PowerShell `& '<ssh 全路径>' -t … -- 'bash -lic …'`，其他平台为同一组参数的 POSIX shell 命令行；本机：即该命令串本身）。
    pub line: String,
}

/// `terminals-list` 的请求参数。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalsListReq {
    /// 自报的前端（1–32 个 `[a-z0-9-]`）：决定每行的 `can` 与 `started_by.mine`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}

/// `terminal-preview` 的请求参数。目标恰好给一个：`terminal`（列表中的句柄）· `sid`（会话 id）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalPreviewReq {
    /// 目标：列表中的句柄（与 `sid` 恰好给一个）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub terminal: Option<String>,
    /// 目标：会话 id（与 `terminal` 恰好给一个）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sid: Option<String>,
    /// 是否需要颜色；默认 `true`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub color: Option<bool>,
    /// 额外回溯的行数；默认 0、上限 2000（超出时截到上限，响应带 `capped: true`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub scrollback: Option<u64>,
}

/// `terminal-input` 的请求参数。目标同 [`TerminalPreviewReq`]；发送内容恰好给一个：`text`（＋ `enter`）· `key`。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalInputReq {
    /// 目标：列表中的不透明句柄（前端不拼接、不解析）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub terminal: Option<String>,
    /// 目标：会话 id（与 `terminal` 恰好给一个）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sid: Option<String>,
    /// 发送文字：按字面原样发送，不解释成键名；多行按粘贴发送（与 `key` 恰好给一个）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub text: Option<String>,
    /// `text` 之后追加一个回车；默认 `true`（只与 `text` 搭配）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub enter: Option<bool>,
    /// 发送按键：`esc` · `ctrl-c` · `ctrl-d` · `up` · `down` · `left` · `right` · `tab` · `shift-tab` · `enter` · `backspace` · `page-up` · `page-down`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub key: Option<String>,
    /// 发送前看到的那一屏的指纹；画面已变化时不发送，返回 `refused` ＋ `screen_changed`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub seen_screen: Option<String>,
    /// 自报的前端（用于「哪个前端的会话」这一维判定）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}
