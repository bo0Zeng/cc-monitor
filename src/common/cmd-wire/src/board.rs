//! 「终端」视图列表的线上格式（`terminals-board-here` 每台机器一份 · `terminals-board` 各机器合并为一份）：
//! 列表与状态全部由后端生成，出口原样显示（按 `key` 识别行 · 按 `tags` 筛选 · 按 `find` 搜索）。
//! 监控面板的两条命令（`monitor-board-here` 每台机器一份 · `monitor-board` 各机器合并）也定义在这里：分组 · 组内顺序 · 组标题 · 汇总文本均由后端生成。

use crate::cells::Words;
use crate::frame::SessionDot;
use crate::sessions::session::Ability;
use crate::Machine;
use serde::{Deserialize, Serialize};

/// 四个筛选项（闭集）：全部 · 有会话的 · 无会话的 · 后台。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum BoardTag {
    All,
    Session,
    Bare,
    Background,
}

/// 列表中的一行（一个终端）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BoardRow {
    /// 该行在整个列表中的键（不透明、多次查询之间保持稳定）：出口按它识别行。
    pub key: String,
    /// 终端句柄（`terminals-list` 的对应字段；截屏 · 订阅画面 · 发送文本时传回）。
    pub terminal: String,
    /// 终端名称（`terminals-list` 中该行的 `name`：tmux 为会话名，托管终端为 `ccm --attach <名称>` 识别的名称）。
    pub name: String,
    /// 其中运行的会话。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sid: Option<String>,
    pub dot: SessionDot,
    /// 状态点的名称（屏幕阅读器 · 悬停提示）。
    pub dot_name: Words,
    pub title: Words,
    /// 独立终端窗口的系统标题（标题 · 终端 · 机器名）：在合并各机器结果时写入（合并时才知道机器名），单台机器的结果中为空。
    pub window_title: Words,
    /// 标题为命令原文、以等宽字体显示（无会话的终端）。
    pub mono: bool,
    /// 标题旁的徽标（等待用户处理 ⇒ 该状态的短名称）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub badge: Option<Words>,
    /// 第二行（账号或「无会话」· 目录）。
    pub meta: Words,
    /// 第二行末尾的标签（后台 · 终端窗口 ×n · 已退出）。
    pub chips: Vec<Words>,
    /// 行末字段（现在 · 1m · 2h）。
    pub at_text: Words,
    /// 该行属于哪些筛选项（不含 `all`）。
    pub tags: Vec<BoardTag>,
    /// 搜索时用于匹配的字符串（标题 · 目录 · 终端名，已转小写）。
    pub find: String,
    /// 是否可以结束。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(
            type = "true | { no: \"not_yours\" | \"not_managed\" | \"other_windows\", said: string }"
        )
    )]
    pub can_end: Ability,
}

/// `terminals-board-here` 的响应：该机器的各行（已排序）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BoardHere {
    pub rows: Vec<BoardRow>,
    /// `false` ＝ 列表中有无法解析的行。
    pub complete: bool,
}

/// 某台机器无响应：说明文本（＋ 上次响应的列表的时间）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BoardDown {
    pub said: Words,
}

/// 每台机器一组。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BoardGroup {
    pub machine: Machine,
    pub name: Words,
    /// 组标题（n 个终端 · m 个后台）。
    pub sub: Words,
    /// 该机器无响应 ⇒ 说明文本；`rows` 为上次响应的结果（状态点一律为 unknown）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub down: Option<BoardDown>,
    /// `false` ＝ 该机器的列表中有无法解析的行。
    pub complete: bool,
    pub rows: Vec<BoardRow>,
}

/// 一个筛选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BoardFilter {
    pub tag: BoardTag,
    pub label: Words,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub count: u32,
}

/// `terminals-board` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct TerminalsBoard {
    pub filters: Vec<BoardFilter>,
    pub groups: Vec<BoardGroup>,
}

/// `monitor-board-here` 每台机器一行：该机器上该会话当前的排序 · 是否运行中 · 运行中的 agent 数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MonitorHereRow {
    pub sid: String,
    /// 该机器发出的视图数据中的排序（`face.order`）。
    pub order: u8,
    /// 该视图数据的生命周期状态为「运行中」。
    pub live: bool,
    /// 该机器运行记录中该会话当前运行中的子 agent 数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub running: u32,
}

/// `monitor-board-here` 的响应：所查询会话中该机器能识别的（无法识别的不包含在内）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MonitorHere {
    pub rows: Vec<MonitorHereRow>,
}

/// 监控面板的一组（一台机器）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MonitorGroup {
    pub machine: Machine,
    /// 组标题（机器名 ＋ 会话数）。
    pub title: Words,
    /// 组内顺序（已排序）。
    pub sids: Vec<String>,
    /// 该机器无响应 ⇒ 离线说明文本（`sids` 按请求中的顺序）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub down: Option<Words>,
}

/// `monitor-board` 的响应：顶部汇总文本 ＋ 每台机器一组（已排序）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MonitorBoard {
    /// 机器数 · 运行中的会话数 · 运行中的 agent 数；没有任何组 ⇒ 空。
    pub summary: Words,
    pub groups: Vec<MonitorGroup>,
}

/// 「结束所选」批量操作中的一项：哪台机器列表中的哪个终端（句柄）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalsEndItem {
    pub machine: Machine,
    /// 列表中的句柄（`terminals-list` · 列表行的 `terminal`）。
    pub terminal: String,
}

/// `terminals-end`：批量结束跨多台机器的终端（按列表句柄；有无会话处理相同）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct TerminalsEndReq {
    /// 各项（1–64 个，按选中顺序）。
    pub items: Vec<TerminalsEndItem>,
    /// 请求方自报的前端（用于「哪个前端的会话」这一维度，同 `terminal-end`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}

/// 单个终端结果的线上格式：每台机器的响应与本机合并后的响应格式相同。可选字段一律输出 `null`，不省略键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalOutcome {
    /// 目标机器（各机器响应中为其自身 ⇒ 本机；本机合并时替换为该项所属的机器）。
    pub machine: Machine,
    pub terminal: String,
    pub outcome: crate::files::batch::SessionState,
    /// 失败的原因码；成功 ⇒ `null`。
    pub why: Option<String>,
    /// 该机器生成的说明文本；成功 ⇒ `null`。
    pub said: Option<String>,
    /// 失败项的复制详情（错误码 ＋ 原始错误信息；其他 ⇒ 空串）。
    pub copy_detail: String,
    /// 该机器列表行的标题（远程机器附加机器名）。
    pub title: String,
}

/// `terminals-end` 的响应：逐项结果与请求参数顺序一致，汇总文本 · 逐项文本 · 复制详情均已生成（同 `SessionsBatchReply` 的四个字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalsEndReply {
    pub results: Vec<TerminalOutcome>,
    pub said: String,
    pub failed: bool,
    pub lines: Vec<String>,
    pub copy_detail: String,
}
