//! 会话组类命令的线上格式（`groups-here` 单台机器的分片 · `groups-read` 多台合并后的结果）。
//! 「多台合并」这一步连同组头的几句说明定义在 `face_core::groups::merge`（本机后端与手机内嵌的 Rust 核心调用同一份）；这里只保留类型。

use crate::cells::Words;
use crate::frame::{Allow, SessionDot, SessionFace};
use crate::sessions::history::listing::HistoryMachineRead;
use crate::Machine;
use serde::{Deserialize, Serialize};

// ───────────────────────── 一台那一片：groups-here ─────────────────────────

/// 该分片中的一组：id · 名称 · 创建时刻 · 该名称的设定时刻（毫秒）· 父组。加入组 · 嵌入组链时整份复制到组员所在机器。
/// 可修改的两项属性（名称 · 父组）各带该分片记录的修改计数与修改时刻（该机器的时钟）；合并时先比较计数再比较时刻（`face_core::groups::merge`）。
/// 后四个字段缺省时表示顶层 · 0（旧版后端不报告这几个字段的分片）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct HereGroup {
    pub id: String,
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub made: i64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub named: i64,
    /// 名称的修改次数（该分片记录的）。
    #[serde(default, skip_serializing_if = "zero")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<u32>"))]
    pub name_rev: u32,
    /// 父组 id（缺省为顶层）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub parent: Option<String>,
    /// 父组的修改时刻（毫秒，该机器的时钟；未修改过为 0）。
    #[serde(default, skip_serializing_if = "zero_ms")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub parented: i64,
    /// 父组的修改次数（该分片记录的）。
    #[serde(default, skip_serializing_if = "zero")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<u32>"))]
    pub parent_rev: u32,
}

fn zero(n: &u32) -> bool {
    *n == 0
}

fn zero_ms(n: &i64) -> bool {
    *n == 0
}

/// `bar` 缺省表示在会话栏上（旧版后端不报告该字段的分片照旧显示；5.4.0 改为必填并删除这条缺省规则）。
fn on_bar() -> bool {
    true
}

fn is_on(b: &bool) -> bool {
    *b
}

/// 恢复一个标签所需的字段（重启后该会话没有存活进程，据此生成灰色标签）：由该机器根据自己列表中的对应行给出。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct MemberFacts {
    /// 显示标题（改过的名称 ＞ 标题 ＞ 第一句 ＞ 列表中的「没名字」）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub title: Words,
    /// 项目目录（列表中没有该会话时省略）。
    pub cwd: Option<String>,
    /// 记录文件（resume 据此恢复；列表中没有时省略）。
    pub record: Option<String>,
    /// 上次运行所用的账号（未记录时省略）。
    pub account: Option<String>,
    /// 后台会话。
    pub bg: bool,
    /// 最后活动时刻（毫秒；列表中没有时省略）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub at: Option<i64>,
}

/// 该机器上一条带组 · 已固定 · 调整过位置 · 关闭过 · 在会话栏上的会话：所在的组 · 是否固定 · 该机器当前给出的显示状态 · 恢复所需字段 ·
/// 会话栏上的顺序（`rank`）· 该机器上的启动时刻 · 该机器判定其当前是否在会话栏上（`bar`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HereMember {
    pub sid: String,
    pub groups: Vec<String>,
    pub pinned: bool,
    pub face: SessionFace,
    pub facts: MemberFacts,
    /// 会话栏上的顺序（分数索引字符串，存储在会话所在机器的注解中；未调整过时省略）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rank: Option<String>,
    /// 启动时刻（毫秒，取自该机器列表中的对应行；列表中没有时省略）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub started: Option<i64>,
    /// 该机器判定其当前是否在会话栏上（只因组 · 固定而带上、不在会话栏上的为假）。
    #[serde(default = "on_bar", skip_serializing_if = "is_on")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub bar: bool,
}

/// `groups-here` 的响应：该机器的分片。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupsHere {
    pub groups: Vec<HereGroup>,
    pub members: Vec<HereMember>,
}

// ───────────────────────── 写一台那一片：groups-here-write ─────────────────────────

/// `groups-here-write` 的请求参数：本机后端把重命名 · 解散分发给各分片（补发此前未送达该机器的改动也用它）；目标机器只写自己的分片。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroupsHereWriteReq {
    Rename {
        id: String,
        name: String,
    },
    Dissolve {
        id: String,
    },
    /// 把该组嵌入 `chain[0]`（`chain` ＝ 目标组及其向上各级祖先的记录，近的在前；为空表示移到顶层）。
    Nest {
        id: String,
        chain: Vec<HereGroup>,
    },
    /// 本机这几条会话在会话栏上的位置：各自的 rank · 加入或移出的组（加入的组的记录是 `chain[0]`，连同祖先一起复制过来）。
    Place {
        items: Vec<Placed>,
        chain: Vec<HereGroup>,
    },
    /// 关闭本机这几条会话（记录关闭时刻 · 取消固定 · 移除 rank）。
    Dismiss {
        sids: Vec<String>,
    },
}

/// 会话栏上拖动的对象：几条会话 · 整个组（连同子组）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
pub enum BarWhat {
    Tabs {
        items: Vec<crate::files::batch::SessionItem>,
    },
    Group {
        id: String,
    },
}

/// 会话栏上的放置位置：某条之前 · 某条之后（与它同层、同组）· 某组末尾 · 放在某条上（两条组成一个新组）· 顶层末尾。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
pub enum BarTo {
    Before {
        item: crate::files::batch::SessionItem,
    },
    After {
        item: crate::files::batch::SessionItem,
    },
    Into {
        group: String,
    },
    Onto {
        item: crate::files::batch::SessionItem,
    },
    Top,
}

/// `place` 的一条：哪条会话 · 设为哪个 rank（缺省为不变）· 加入哪个组 · 移出哪个组。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct Placed {
    pub sid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rank: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub join: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub leave: Option<String>,
}

/// `groups-here-write` 的响应：解散时该分片移除的那几条会话对应的撤销请求（用该分片原来的记录写回，同一个 id；其他写入方式为空）·
/// 重命名写入后该分片中该组记录的 `named`（该机器自己的时钟；该分片没有该组的记录 · 解散时没有）。
/// 发起方机器据此更新上次已知状态，之后未送达该机器的重命名据此判定（`history/groups_owed.rs` 的条件写入）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct GroupsHereWritten {
    pub undo: Vec<crate::files::batch::SessionsBatchReq>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub named: Option<i64>,
    /// 嵌套写入后该分片中该组的父组计数（该分片没有该组的记录 · 其他写入方式时没有）：之后未送达该机器的嵌套据此判定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub parent_rev: Option<u32>,
}

// ───────────────────────── 几台并成一份：groups-read ─────────────────────────

/// 一个组当前名称的来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum GroupKnown {
    /// 名称取自本次请求中已响应的分片。
    Now,
    /// 名称取自该机器上一次响应的分片（该机器本次未响应；`at` ＝ 那份数据的读取时刻，已写成文字）。
    Before {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
        at: Words,
    },
    /// 所有分片都没有该组的记录（只有组员指向它）：名称省略。
    Unknown,
}

/// 组中的一条会话：机器 · 会话 · 是否固定 · 会话视图（该机器本次未响应时为不可见的那一种）· 恢复所需字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupMember {
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub origin: Machine,
    pub sid: String,
    pub pinned: bool,
    pub face: SessionFace,
    pub facts: MemberFacts,
}

/// 组头的状态点：数量 ＋ 状态点的名称（取自组员会话视图上的文字）。只输出有的几项，顺序：需手动 · 运行中 · 后台。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupCount {
    pub dot: SessionDot,
    pub n: u32,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub word: Words,
    /// 组头的说明（例如「需手动 2」，前端原样显示）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: Words,
}

/// 隐藏组的 id（保留字）：每台机器的 `groups-here` 都带它（不落盘），组员是该机器判定为隐藏且当前存活的会话；新建组不会得到它，重命名 · 解散遇到它返回 `bad_args`。
pub const HIDDEN_GROUP: &str = "hidden";

/// 组的类别：用户创建的 · 隐藏组（始终存在；前端只据此切换显示方式）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    User,
    Hidden,
}

/// 组上两项操作当前是否可用（前端据此决定是否置灰，不判断 id）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupCan {
    pub rename: Allow,
    pub dissolve: Allow,
    /// 能否嵌入其他组（可嵌入哪些组见 [`GroupRead::into`]）。
    pub nest: Allow,
    /// 移到顶层：只有嵌在其他组中的用户组才有（取值同 `nest`）；顶层组 · 隐藏组时省略（前端不显示该项）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub top: Option<Allow>,
}

/// 合并后的一组。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupRead {
    pub id: String,
    pub kind: GroupKind,
    pub can: GroupCan,
    /// 名称：各分片中 `named` 最新的那一份（所有分片都没有记录时省略）。
    pub name: Option<String>,
    /// 显示名称（前端原样显示）：有名称时为名称；没有时如实说明未知。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub title: Words,
    /// 各分片中最早的建组时刻（没有记录时省略）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub made: Option<i64>,
    /// 所取名称的设定时刻（没有记录时省略）：加入组时与名称一起复制到组员所在机器。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub named: Option<i64>,
    pub known: GroupKnown,
    /// 父组（已合并、已断环 · 已截断深度；顶层时省略）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub parent: Option<String>,
    /// 层级（顶层为 1）。
    pub depth: u8,
    /// 当前可嵌入的组（按先序）。
    pub into: Vec<String>,
    /// 直属组员：按请求中的机器顺序、再按 sid 排列（子组的组员不在这里）。
    pub members: Vec<GroupMember>,
    /// 组头计数：整棵子树中的（同一条只计一次）。
    pub counts: Vec<GroupCount>,
}

/// 一台机器本次请求的结果（同历史页对应列的字段：已响应 · 上次已知 · 无法读取）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupsMachine {
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub origin: Machine,
    pub read: HistoryMachineRead,
}

/// `groups-read` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupsRead {
    /// 各组：按先序（兄弟组按创建顺序、再按 id）；隐藏组始终在最后。
    pub groups: Vec<GroupRead>,
    /// 各机器上已固定的会话（无论是否在组中），格式同组员。
    pub pinned: Vec<GroupMember>,
    /// 所请求的每台机器本次的结果（按请求顺序）。
    pub machines: Vec<GroupsMachine>,
    /// 会话栏：按显示顺序平铺（`face_core::bar::lay`）。
    pub bar: Vec<BarRow>,
}

/// 会话栏的一行：组头 · 标签。`indent` ＝ 缩进层数（顶层为 0；组的层级见 `GroupRead.depth`，顶层为 1）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum BarRow {
    /// 组头：哪个组（名称 · 计数取自 `GroupsRead.groups` 中的该组）· 是否默认折叠（隐藏组）。
    Group {
        id: String,
        indent: u8,
        folded: bool,
    },
    Tab(Box<BarTab>),
}

/// 会话栏上的一条会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct BarTab {
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub origin: Machine,
    pub sid: String,
    pub indent: u8,
    /// 显示在哪个组下（只显示在一处；顶层时省略）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub group: Option<String>,
    /// 机器标签（会话栏跨越多台机器、且这条会话在其他机器上时为该机器的名称）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub machine: Option<String>,
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rank: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub started: Option<i64>,
    pub face: SessionFace,
    pub facts: MemberFacts,
}
