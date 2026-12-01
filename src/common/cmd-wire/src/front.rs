//! **↗ 切换到终端**的线上类型：浮层数据（[`FrontFace`]）· 按钮（[`FrontAct`]）· 桌面端前置窗口一次后传给出口的结果（[`FrontTold`]）·
//! 桌面端窗口跳转失败的结果码（[`FrontCode`]）与本机后端据此生成的浮层数据（[`MissedFace`]，随 `session-window` 的响应返回）。
//!
//! 此处只有类型（TS 导出到 `frontend/ui/generated/`）；按原因与结果码生成文案的代码在 `face_core::front`（只由本机后端调用）。出口按 [`FrontFace`] 显示，
//! 按钮文字按 [`FrontAct`] 取，不由出口按结果自行选择。

use crate::cells::{Tone, Words};
use serde::{Deserialize, Serialize};

/// 浮层上的一个按钮（具体动作由出口处理；文字按 kind 取，属于界面骨架文案）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FrontAct {
    /// ［终端集成］。
    Connect,
    /// ［在终端里打开］（附加到 tmux 会话）。
    OpenInTerminal,
    /// ［在 cc-monitor 里打开］。
    OpenHere,
    /// ［复制详情］：复制 `detail` 的原始文本。
    Copy { detail: String },
    /// ［更新］该机器的后端。
    Update,
    /// ［重试］。
    Retry,
    /// ［重新连接］。
    Reconnect,
}

/// ↗ 浮层数据：标题 · 正文（空 ⇒ 不显示）· 灰色提示文字 · 语气 · 按钮。出口按原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct FrontFace {
    pub title: Words,
    pub body: Words,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hint: Option<Words>,
    pub tone: Tone,
    pub acts: Vec<FrontAct>,
}

/// 桌面端前置窗口一次后传给出口的结果：已切换（不显示任何内容，终端到前台即为确认）· 浮层数据 · 无法确定窗口时的浮层数据及候选窗口。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FrontTold {
    Switched,
    Said(FrontFace),
    /// 无法确定是哪个窗口：浮层数据（说明原因）＋ 候选窗口，由出口列出供用户选择；选择后传回桌面端再前置一次。
    Pick {
        face: FrontFace,
        windows: Vec<FrontWindow>,
    },
}

/// 无法确定时的一个候选窗口：识别信息（标题 · 所属程序）＋ 传回桌面端前置它所需的标识（句柄 · 所属进程号 · 所属进程启动时刻）。
/// 启动时刻是系统原始值、可能超出 JS number 的精度 ⇒ 使用十进制字符串；出口原样传回、不解析。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct FrontWindow {
    /// 窗口标题（无法读取 ⇒ 空）。
    pub title: String,
    /// 所属程序名（终端程序）。
    pub program: String,
    /// 窗口句柄（Windows 的 HWND · X11 的窗口号）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub hwnd: i64,
    /// 所属进程号。
    pub pid: u32,
    /// 所属进程的启动时刻（系统原始值，十进制；无法获取 ⇒ "0"）。
    pub start: String,
}

/// 桌面端窗口跳转失败的结果码（闭集）：桌面端只判断属于哪一种，浮层数据由本机后端据此生成、随 `session-window` 的响应返回（[`MissedFace`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "kebab-case")]
pub enum FrontCode {
    /// 已识别的窗口已不存在。
    Gone,
    /// 句柄或进程号已被其他进程复用 ⇒ 无法准确识别。
    Unclear,
    /// 已找到，但系统不允许抢占前台（任务栏图标闪烁），或系统接受了前置请求却未切换。
    Refused,
    /// 进程链上任何一级都没有窗口：确实在后台运行。
    NoWindow,
    /// Wayland 会话：其他程序的窗口不可见，也无法切换过去。
    DesktopWontSwitch,
    /// 该系统不支持「按句柄查找 / 校验 / 前置窗口」这类接口。
    Unsupported,
    /// 无法确定是哪个窗口：本会话的 shell 未注册（Linux）。
    SeveralUnregistered,
    /// 无法确定：附加到本会话的控制台被系统拒绝（Windows）。
    SeveralConsole,
    /// 无法确定：终端以管理员身份运行（Windows）。
    SeveralElevated,
    /// 无法确定：终端程序不提供控制台（Windows）。
    SeveralForeign,
    /// 窗口已到前台，但标签页切换失败：标签名不随程序标题变化。
    TabTitleIgnored,
    /// 窗口已到前台，但标签页切换失败：无法读取 / 无法点击标签页。
    TabNoUia,
    /// 窗口已到前台，但标签页切换失败：终端以管理员身份运行。
    TabElevated,
    /// 窗口已到前台，但标签页切换失败：无法读取本会话的控制台。
    TabNoConsole,
    /// 窗口跳转未在期限内返回（系统调用阻塞）。
    TimedOut,
}

impl FrontCode {
    /// 全部结果码（后端为每个生成一份浮层数据）。
    pub const ALL: [FrontCode; 15] = [
        FrontCode::Gone,
        FrontCode::Unclear,
        FrontCode::Refused,
        FrontCode::NoWindow,
        FrontCode::DesktopWontSwitch,
        FrontCode::Unsupported,
        FrontCode::SeveralUnregistered,
        FrontCode::SeveralConsole,
        FrontCode::SeveralElevated,
        FrontCode::SeveralForeign,
        FrontCode::TabTitleIgnored,
        FrontCode::TabNoUia,
        FrontCode::TabElevated,
        FrontCode::TabNoConsole,
        FrontCode::TimedOut,
    ];
}

/// 结果码 ⇒ 本机后端生成的浮层数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MissedFace {
    pub code: FrontCode,
    pub face: FrontFace,
}
