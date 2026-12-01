//! **状态点的显示样式**：形状（进程是否仍存在）· 颜色令牌（当前在做什么）· 是否呼吸动画，会话状态点与机器状态点各一张表。
//! 两端的样式只以这里为准：桌面 `kit/status-dot.ts` · 手机 `StatusDot` 读取生成文件（`dot-looks.ts` · `DotLooks.kt`，生成器
//! `tests/frontend/shell/dot_looks_export.rs`），不各自为每个类别写颜色。机器状态点的类别由各端按 `dot` 字段选择，选定后的样式也以这里为准。

use serde::Serialize;

use crate::frame::SessionDot;
use crate::machine::MachineDot;

/// 状态点的形状：存在 ⇒ 实心；已退出 · 已结束 ⇒ 圆环；未知 ⇒ 虚线圆环；记录已不存在 ⇒ 短横线。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DotForm {
    Solid,
    Ring,
    Dashed,
    Dash,
}

/// 颜色令牌（两端主题中的同名颜色）：线上字符串即该颜色的名称（[`DotInk::token`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotInk {
    Success,
    Warn,
    Bgwork,
    Text2,
    TextFaint,
    Error,
}

impl DotInk {
    /// 主题中该颜色的名称（桌面样式表 `--text-2` · 手机 `TEXT_2`）：令牌只定义在这里。
    /// `text-2` 这类连字符后接数字的名称无法由 `rename_all` 生成，所以按这张表输出线上字符串，不在变体上另行命名。
    pub const fn token(self) -> &'static str {
        match self {
            DotInk::Success => "success",
            DotInk::Warn => "warn",
            DotInk::Bgwork => "bgwork",
            DotInk::Text2 => "text-2",
            DotInk::TextFaint => "text-faint",
            DotInk::Error => "error",
        }
    }
}

impl Serialize for DotInk {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.token())
    }
}

/// 一个状态点的样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DotLook {
    pub form: DotForm,
    pub ink: DotInk,
    /// 呼吸动画（只用于运行中的会话；系统关闭动画 · 窗口不在前台时由各端自行停止）。
    pub breathe: bool,
}

const fn still(form: DotForm, ink: DotInk) -> DotLook {
    DotLook {
        form,
        ink,
        breathe: false,
    }
}

impl SessionDot {
    /// 会话状态点的样式。等待用户的两种（[`SessionDot::WAITING`]：可在此处回答 · 不可）使用同一琥珀色，不在这里单独区分；
    /// 后台任务单独一种颜色、无呼吸动画（静止画面中也能与运行中区分）。每种状态点的取值由 `dot_looks_export.rs` 逐一固定。
    pub fn look(self) -> DotLook {
        use DotForm::*;
        use DotInk::*;
        match self {
            SessionDot::Running => DotLook {
                form: Solid,
                ink: Success,
                breathe: true,
            },
            SessionDot::Background => still(Solid, Bgwork),
            SessionDot::Idle => still(Solid, Text2),
            SessionDot::Exited => still(Ring, Text2),
            SessionDot::Ended => still(Ring, TextFaint),
            SessionDot::Unknown => still(Dashed, Text2),
            SessionDot::Gone => still(Dash, TextFaint),
            waiting => {
                debug_assert!(waiting.waits_for_human());
                still(Solid, Warn)
            }
        }
    }
}

impl MachineDot {
    /// 机器状态点的样式：已连接 ⇒ 实心成功色、无呼吸动画；正在连接 · 未知 ⇒ 虚线圆环；版本较旧 ⇒ 琥珀色；未连接 ⇒ 错误色；已关闭 ⇒ 圆环。
    pub fn look(self) -> DotLook {
        use DotForm::*;
        use DotInk::*;
        match self {
            MachineDot::Up => still(Solid, Success),
            MachineDot::Pending => still(Dashed, Text2),
            MachineDot::Warn => still(Solid, Warn),
            MachineDot::Failed => still(Solid, Error),
            MachineDot::Off => still(Ring, Text2),
        }
    }
}
