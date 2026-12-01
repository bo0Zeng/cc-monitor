//! 计划读取接口的线上格式：`plan-list` · `plan-read` · `plan-command` 等命令的响应，以及计划反查 `plan-files` 的响应
//! （该目录属于哪个 pb 仓库、每个文件归属哪个节点、哪些文件无归属）。
//! 各端共用同一份定义：后端视图数据（`plan::product` · `book` · `needs` · `review` · `owners`）直接构造这里的类型，经帧协议原样发送；
//! 界面的类型由此经 ts-rs 生成，文件窗口与手机内嵌的核心按这里的类型解码（不手写 JSON 解析）。
//!
//! 类型名与字段名中的 slice · block · cell（片 · 块 · 格）对应 pb 的仓库 · 权力范围 · 节点；下文注释直接使用 pb 的叫法，显示文案在文案表中。

use serde::{Deserialize, Serialize};

/// 节点是否计入进度、是否已签收（后端 `plan::product` 按领域表计算：完成值 ＝ 表中 update 规则添加 · 移除的那个值，
/// 节点的类允许记录它 ⇒ 计入进度）：已记录 ⇒ `Done`，未记录 ⇒ `Open`；类不允许记录它（测试 · 规矩 · 原话 …）⇒ 字段为 `null`。
/// TS 端在字段上写成字面量联合类型（不另外生成文件）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanStatusCode {
    Done,
    Open,
}

/// 节点的显示类别（图标 · 颜色），由后端按状态码与待定状态判定：`Done` · `Open` 同 [`PlanStatusCode`]；
/// 待定且尚未决定 ⇒ `Undecided`；类不允许记录完成值 ⇒ `None`（不计入进度，淡色显示）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub enum PlanLook {
    Done,
    Open,
    Undecided,
    None,
}

/// 文件的核对码（pb 的 `file_check`：present · uncommitted · missing · empty · invalid）。TS 端同上，写在字段上。
/// `Uncommitted`：仓库是 git 仓库，该文件有未提交的修改或未被跟踪（具体情况与时长见 pb 的说明文本）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanFileState {
    Ok,
    Uncommitted,
    Missing,
    Empty,
    Broken,
}

/// 审图的发起方（pb 的 `audits[].by`：person · agent）。TS 端写在字段上。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanAuditBy {
    Person,
    Agent,
}

/// 审图的结果（pb 的 `audits[].status`：done 已完成 · failed 审图 agent 无法启动 · unfinished 尚未完成）。TS 端写在字段上。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanAuditStatus {
    Done,
    Failed,
    Unfinished,
}

/// `plan-files` 中的一个文件（文件窗口「节点」一列与预览头部）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanFileOwner {
    /// 文件名（目录中的条目）。
    pub name: String,
    /// 归属的节点（排期中最先声明它的节点）。
    pub id: String,
    /// 「编号 标题」（没有标题 ⇒ 只写编号），由后端拼接。
    pub label: String,
    pub title: Option<String>,
    /// 类不允许记录完成值 ⇒ `null`（不计入进度）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"done\" | \"open\" | null"))]
    pub status_code: Option<PlanStatusCode>,
    /// 状态行文本（后端按 pb 记录的值生成，如「已签收 2」）；没有任何记录 ⇒ `null`。
    pub status: Option<String>,
    /// 节点所在的权力范围（权力范围根节点的标题）；位于最上层 ⇒ `null`。
    pub block: Option<String>,
    /// 核对码；无法识别 ⇒ `null`。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"ok\" | \"uncommitted\" | \"missing\" | \"empty\" | \"broken\" | null")
    )]
    pub file_state: Option<PlanFileState>,
    pub file_note: Option<String>,
    /// 同样声明它的其他节点（pb 校验报「两个节点声明同一个文件」）。
    pub dup: Vec<PlanFileDup>,
}

/// 同样声明该文件的另一个节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanFileDup {
    pub id: String,
    /// 「编号 标题」，由后端拼接。
    pub label: String,
    pub title: Option<String>,
}

/// `plan-list` 的请求参数。查询哪些目录由目标机器决定（运行中会话的工作目录 ∪ 该机器偏好中手动添加的目录），不由请求方提供。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanListReq {
    /// `true` ⇒ 已识别过的目录也重新查询 pb。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub fresh: Option<bool>,
}

/// `plan-read` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanReadReq {
    /// 工作区根目录（`plan-list` 返回的值）。
    pub workspace: String,
}

/// `plan-cell-view` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCellViewReq {
    /// 工作区根目录。
    pub workspace: String,
    /// 仓库名。
    pub slice: String,
    /// 节点编号。
    pub id: String,
}

/// `plan-cell-view` 的响应：pb 为站在该节点上的 agent 输出的内容，原样返回。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCellView {
    pub view: String,
}

/// `plan-files` 的请求参数：文件窗口正在浏览的目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanFilesReq {
    /// 目标机器上的绝对路径。
    pub dir: String,
}

/// `plan-files` 的响应：该目录属于哪个 pb 仓库（不属于任何仓库 ⇒ `slice: null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanFiles {
    pub workspace: Option<String>,
    pub slice: Option<String>,
    /// 该仓库当前无法读取时的说明文本（此时条目为空）。
    pub unreadable: Option<String>,
    pub entries: Vec<PlanFileOwner>,
    /// 该目录中无归属的文件（文件名）；不属于任何仓库 · 仓库无法读取 · 代码仓库无法读取 ⇒ `null`。
    pub unowned: Option<Vec<String>>,
    /// 代码仓库无法读取、无法判断无归属文件时的说明文本（pb 原文）；可以判断 ⇒ `null`。
    pub unowned_why: Option<String>,
}

// ───────────────────────────── 计划读面（plan-list · plan-read · plan-command …）─────────────────────────────

/// 一个 id（权力范围的负责人 · 节点的负责人 · 签收者）对应的会话。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanWho {
    pub id: String,
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"session\" | \"subagent\" | \"unknown\"")
    )]
    pub kind: String,
    /// 主会话 ⇒ 其自身；子 agent ⇒ 其所在的主会话；无法识别 ⇒ `null`。
    pub sid: Option<String>,
    /// 等待用户处理时的类别（批准 · 回答 · 计划 · 未知）。
    pub needs: Option<String>,
    /// 该会话当前的完整视图数据（无法识别 ⇒ 状态未知）。
    pub face: crate::frame::SessionFace,
    /// 由后端生成的名称，两端原样显示：会话本身 ⇒ 该会话的标题（与标签页 · 会话列表使用同一规则）；
    /// 子 agent ⇒「{主会话} 的 agent」；无法识别 ⇒ 无法识别的说明文本（id 截取首尾几位）。
    pub label: String,
}

/// 仓库级随数据变化的文案（由后端按该机器的文案表生成）：桌面整页与手机逐层显示的是同一份，两端不拼接。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanSliceSaid {
    /// 无法读取 ＋ 数据过期的说明：整体无法读取在前，该仓库无法读取在后；都没有 ⇒ `null`。
    pub strip: Option<String>,
    /// 该仓库无法读取、只显示名称时的说明文本；可以读取 ⇒ `null`。
    pub bare: Option<String>,
    /// 读取时刻的文本；时刻文本尚未生成 ⇒ `null`。
    pub read_at: Option<String>,
    /// 顶层已签收的节点数（总览头部）；没有完成值 ⇒ `null`。
    pub top: Option<String>,
    /// 大纲根行右端的「已完成/总数」；没有完成值 ⇒ `null`。
    pub root: Option<String>,
}

/// 权力范围级随数据变化的两条文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanBlockSaid {
    /// 权力范围名：最上层 ⇒ 顶层文案；否则为根节点的标题（没有 ⇒ 根节点编号 ⇒ 块编号）。
    pub name: String,
    /// 根节点下已签收的节点数（权力范围表的「里面」一列 · 手机本会话区块）；`inside` 为 `null` ⇒ `null`。
    pub inside: Option<String>,
}

/// 节点级随数据变化的两条文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCellSaid {
    /// 上层各级的「编号 标题」，从顶层向下拼接；顶层 ⇒ `null`。
    pub trail: Option<String>,
    /// 根节点 ⇒ 完整文本「权力范围名 · 负责人名称 · 阶段」（没有负责人 · 阶段时省略对应部分）；不是根节点 ⇒ `null`。
    pub block_root: Option<String>,
}

/// 会话接手的权力范围随数据变化的两条文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanSessionSaid {
    /// 权力范围名：同该权力范围的 [`PlanBlockSaid::name`]。
    pub name: String,
    /// 会话头部的标签：仓库 · 权力范围名 · 阶段。
    pub mark: String,
}

/// 节点声明的一个文件（pb 的 `file_check`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanFile {
    pub path: String,
    /// 核对码；pb 返回无法识别的值 ⇒ `null`。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"ok\" | \"uncommitted\" | \"missing\" | \"empty\" | \"broken\" | null")
    )]
    pub state_code: Option<PlanFileState>,
    /// pb 的说明文本（长度 · 损坏位置）。
    pub note: Option<String>,
    /// 文件核对列的文本（存在 · 缺失 · 为空 · 损坏，由后端按核对码生成；无法识别的码 ⇒ `null`）。
    pub check_text: Option<String>,
    /// 同一文件还被哪些节点声明（编号）。
    pub also_by: Vec<String>,
}

/// 文本中引用的节点：`[start, end)` 按 UTF-16 下标，`ids` 为这些节点（简写已展开）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanRef {
    pub start: u32,
    pub end: u32,
    pub ids: Vec<String>,
}

/// 标题与正文中分别引用的节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanRefs {
    pub title: Vec<PlanRef>,
    pub body: Vec<PlanRef>,
}

/// 状态中记录的一个值及其次数（pb 原样）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanState {
    pub value: String,
    pub count: u32,
}

/// 节点自身写的、尚未执行的 sets。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanSetsTo {
    pub target: Option<String>,
    pub value: Option<String>,
    /// 添加一次 · 移除一次。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"add\" | \"remove\""))]
    pub op: String,
}

/// 仓库中一条尚未执行的 sets：来源 · 目标 · 该次记录的文本 · 未执行的原因（检查均通过 ⇒ `null`：该权力范围下一次 update 时执行）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanPendingSet {
    pub source: Option<String>,
    pub target: Option<String>,
    /// 该次记录的文本：值（pb 的协议值转为文本）；移除一次 ⇒ `-值`。没有值 ⇒ `null`。
    pub said: Option<String>,
    /// pb 的说明文本。
    pub blocked_reason: Option<String>,
}

/// 已划出、尚未创建的权力范围（下一次 update 时创建）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanUnbuilt {
    pub id: Option<String>,
    pub cells: Vec<String>,
}

/// 无归属文件：`paths` 为 null ⇒ 代码仓库无法读取、无法判断（`why` 说明原因），并非没有无归属文件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanUnowned {
    pub paths: Option<Vec<String>>,
    pub why: Option<String>,
}

/// 一个可选的领域（`pb repo` 支持的）：类 · 阶段；领域表无法读取 ⇒ `error`、两项为空。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanDomain {
    pub name: Option<String>,
    pub error: Option<String>,
    pub kinds: Vec<PlanKind>,
}

/// 以连线显示的四种边（指向 · 关联 · 排在后面 · 替换），各为一列编号。covers 显示为圆圈、sets 显示为虚线、file 列在节点上，不在此处。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanEdges {
    pub to: Vec<String>,
    pub with: Vec<String>,
    pub after: Vec<String>,
    pub replaces: Vec<String>,
}

/// 行末的原因短词（已生成的文本）；`wait` ⇒ 等待上一级（使用正文颜色）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanWhyShort {
    pub text: String,
    pub wait: bool,
}

/// 节点下计入进度的直接子节点中已签收数 / 总数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanKids {
    pub done: u32,
    pub of: u32,
}

/// 退回处理完成时新增的节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanReturnedChild {
    pub id: String,
    pub title: Option<String>,
}

/// 节点的退回状态（由后端记录、由后端判断是否处理完成）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanReturned {
    /// 退回时刻（epoch ms）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at_text: Option<String>,
    pub to: Option<PlanWho>,
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"returned\" | \"unsure\" | \"landed\"")
    )]
    pub state: String,
    /// 处理完成的方式：新增子节点 · 正文已修改。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"child\" | \"body\" | null"))]
    pub by: Option<String>,
    pub child: Option<PlanReturnedChild>,
}

/// 一个节点（pb 的节点；只包含 permanent 类图中的节点）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCell {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub body: Option<String>,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub edges: PlanEdges,
    pub pointed_by: PlanEdges,
    pub files: Vec<PlanFile>,
    /// 状态中记录的值，每个值一项并带次数（pb 原样，按类中登记的顺序）。
    pub state: Vec<PlanState>,
    /// 状态行文本（「已签收 2 · decided」，同 `pb render`）；没有任何记录 ⇒ `null`。
    pub state_line: Option<String>,
    /// 以它为依据的节点（pb 提供）。
    pub evidenced_by: Vec<String>,
    /// 计入进度的：已记录完成值 ⇒ `done`，未记录 ⇒ `open`；类不允许记录完成值 ⇒ `null`（不计入任何分母）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"done\" | \"open\" | null"))]
    pub status_code: Option<PlanStatusCode>,
    /// 类为待定、尚未记录 decided。
    pub undecided: bool,
    /// 显示类别（图标 · 颜色）：按上面两个字段判定，两端据此选择。
    pub look: PlanLook,
    /// 行右端的文本：状态行 ＋ 原因短词，以分隔符连接；都没有 ⇒ `null`。
    pub end: Option<String>,
    /// 状态部分为空（未记录值、也没有指向它的未执行 sets）时的文本：计入进度且有子节点 ⇒ 随子节点状态；其他 ⇒ 未记录状态。
    /// 有内容可显示 ⇒ `null`。
    pub quiet: Option<String>,
    /// 行末的原因短词；没有原因 ⇒ `null`。
    pub why_short: Option<PlanWhyShort>,
    /// 节点自身写的、尚未执行的 sets。
    pub sets: Vec<PlanSetsTo>,
    /// 在其下添加节点需在哪个权力范围内进行（pb 的 `children_in`；最上层 ⇒ `project`）。
    pub block: Option<String>,
    /// 是某个块的根节点 ⇒ 该块的编号（同 `blocks[].id`）；`project` 的根节点与非根节点 ⇒ `null`。
    pub root_of: Option<String>,
    /// 该权力范围的负责人（需要修改它时应联系的对象）。
    pub owner: Option<PlanWho>,
    /// 有权修改其元数据的一方（pb 的 `signer`）。
    pub signer: Option<PlanWho>,
    /// 其声明的 covers（节点编号或 `project`）。
    pub covers: Vec<String>,
    /// 通过 covers 管辖它的节点（由 pb 计算）。
    pub covered_by: Vec<String>,
    pub refs: PlanRefs,
    /// 曾被退回 ⇒ 该次退回的状态；没有 ⇒ `null`。
    #[serde(default)]
    pub returned: Option<PlanReturned>,
    pub said: PlanCellSaid,
}

/// 一条待审阅事项（后端判定的四种之一）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanNeed {
    pub key: String,
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"top\" | \"red\" | \"ended\" | \"ask\"")
    )]
    pub kind: String,
    pub block: Option<String>,
    pub cell: Option<String>,
    /// 该事项关联的会话（提问的 · 已停止的会话）。
    pub sid: Option<String>,
    /// 未通过的校验项在 `check.red` 中的位置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub red: Option<u32>,
    /// 该事项的标题（由后端按种类生成）。
    pub title: String,
    /// 标题下方的文本行（顶层已签收数 · pb 的说明与修复方法 · 子节点已签收数 · 子 agent 由主会话接收）；负责人标签由出口附加，不在此处。
    pub lines: Vec<String>,
    /// 「第几条 / 共几条」（按确认记录去除已确认的事项后，剩余事项按顺序编号；尚未按确认记录标记 ⇒ `null`）。
    pub pos: Option<String>,
    /// 负责人行（负责人名称，由后端生成）：提问 · 负责人已停止两种事项有此行；顶层全部签收 · 校验未通过 ⇒ `null`。
    pub who: Option<String>,
}

/// 一个已创建的权力范围（pb 的 `scopes[]`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanBlock {
    pub id: String,
    /// 根节点（最上层 ⇒ `project`）。
    pub cells: Vec<String>,
    /// 根节点下计入进度的直接子节点中已签收的数量；根节点不在仓库中 · 没有计入进度的子节点 ⇒ `null`。
    pub inside: Option<PlanKids>,
    pub dir: Option<String>,
    pub owner: Option<PlanWho>,
    pub phase: Option<String>,
    /// 当前站位节点（编号）；`null` ⇒ 起点。
    pub at: Option<String>,
    /// 划出它的排期项是否仍存在（false ⇒ 已删除，下一次 update 时并回）。
    pub listed: bool,
    /// 交接说明（pb 原文，不含认领码：认领码位置写作 `<认领码>`，句末说明从哪里获取）；无法提供 ⇒ `null`。
    pub handoff: Option<String>,
    /// 无法提供的原因；已提供 ⇒ `null`。
    pub handoff_error: Option<String>,
    /// 「新会话接手」字段（由后端判定，界面原样显示；文案在 `handoff` · `handoffError`）。
    pub takeover: PlanTakeover,
    /// 接手会话当前所在的分组（帧协议响应之前实时标注，见后端 `plan::groups`；pb 不知道分组）。
    pub groups: PlanBlockGroups,
    pub said: PlanBlockSaid,
}

/// 一个权力范围的接手会话所在的分组（权力范围表的「组」一列，文案由后端生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanBlockGroups {
    /// 分组模块已响应 ⇒ 该会话所在的分组（按分组顺序；不在任何分组中 ⇒ 空）；没有接手会话 · 分组模块未响应 ⇒ 空。
    pub groups: Vec<PlanGroup>,
    /// 该列的文本：按顺序排列的分组名；没有任何分组（不在分组中 · 没有接手会话 · 未响应）⇒「—」。
    pub text: String,
    /// 分组模块未响应 ⇒ 说明文本（「读取组失败 · …」，悬停查看）；已响应 · 无需查询 ⇒ `null`。
    pub unread: Option<String>,
}

/// 一个分组：id（全局唯一，界面按它筛选）· 名称（由分组模块生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanGroup {
    pub id: String,
    pub title: String,
}

/// 已创建的权力范围当前是否提供「新会话接手」。尚未划出（`unbuiltBlocks`）⇒ 禁用：该列本身即表示此判定，不另设字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub enum PlanTakeover {
    /// 提供：划出它的排期项存在、没有负责人或负责人的会话已停止；提示文案为 `handoff`。
    Open,
    /// 应提供但无法获取交接说明：写入 `handoffError`。
    NoLine,
    /// 不提供：负责人的会话仍在运行。
    Running,
    /// 不提供：负责人与该机器上的任何会话都不对应，无法确定是否已停止（更换负责人不可撤销，无法判定时不提供）。
    Unsure,
    /// 不提供：划出它的排期项已删除，下一次 update 时并回。
    Merging,
}

/// 四种以连线显示的边在该类中的名称（pb 领域表的 `edge_labels`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanEdgeWords {
    pub to: Option<String>,
    pub with: Option<String>,
    pub after: Option<String>,
    pub replaces: Option<String>,
}

/// 领域表里的一类。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanKind {
    pub name: Option<String>,
    pub edge_words: PlanEdgeWords,
    /// 该类允许记录的状态值（按表中顺序）。
    pub values: Vec<String>,
}

/// 校验不通过的一条（pb 的 `failures[]`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanRed {
    pub rule: Option<String>,
    pub what: Option<String>,
    /// 应由哪个权力范围修改。
    pub block: Option<String>,
    pub fix: Option<String>,
    /// `what` 中引用的节点（UTF-16 下标）。
    pub refs: Vec<PlanRef>,
}

/// 一处读取失败：文件 · 行号（无法确定 ⇒ `null`）· 原因。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanReadError {
    pub file: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub line: Option<u64>,
    pub message: Option<String>,
}

/// 校验部分。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCheck {
    pub unreadable: Vec<PlanReadError>,
    /// 元数据损坏但编号仍可识别的节点：无法判定，不包含在 `cells` 中。
    pub unparsed: Vec<String>,
    pub red: Vec<PlanRed>,
}

/// 顶层进度：顶层计入进度的节点中已签收数 / 总数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanProgress {
    pub done: u32,
    pub of: u32,
}

/// 读取失败、返回的是上一次的结果：说明文本 ＋ 原始错误信息 ＋ 该结果的读取时刻。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanStale {
    pub said: Option<String>,
    pub raw: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub since: u64,
}

/// 一份审图的显示文案（由后端按文案表生成，两端原样显示）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanAuditSaid {
    /// 审图范围：带编号 ⇒ 该子树（「编号 标题」）· 整个仓库；不带 ⇒ 上次审图后修改过的节点。
    pub what: String,
    /// 由人发起 ⇒ 说明文本；由 agent 发起 ⇒ `null`（按 `who` 显示标签）。
    pub by: Option<String>,
    /// 结果：审图完成并报告的条数 · 未完成 · 无法启动的原因。
    pub result: String,
    /// 发起时刻的文本（按查看端的时区）；pb 返回无法识别的值 ⇒ 原样显示。
    pub at: Option<String>,
}

/// 一份审图（pb 的 `repos[].audits[]`，`pb audit` 写入 `.临时/审图/` 的报告）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanAudit {
    /// 报告路径，相对于工作区根目录。
    pub file: String,
    /// 发起方；无法识别 ⇒ `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"person\" | \"agent\" | null"))]
    pub by: Option<PlanAuditBy>,
    /// 由 agent 发起 ⇒ 该身份对应的会话（同负责人字段）；由人发起 ⇒ `null`。
    pub who: Option<PlanWho>,
    /// 发起时刻（pb 原样：带时区的 ISO 8601）。
    pub started_at: Option<String>,
    /// 带编号发起 ⇒ 该编号（`project` ＝ 整个仓库）；不带 ⇒ `null`（审阅上次之后修改过的节点）。
    pub tree: Option<String>,
    /// 应审阅的节点数。
    pub due: u32,
    /// 本次审阅的节点（编号，按顺序）。
    pub nodes: Vec<String>,
    /// 结果；无法识别 ⇒ `null`。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"done\" | \"failed\" | \"unfinished\" | null")
    )]
    pub status: Option<PlanAuditStatus>,
    /// 校验结果中涉及这些节点的未通过项数。
    pub check: u32,
    pub said: PlanAuditSaid,
}

/// 一个仓库（pb 的仓库）。无法读取且从未成功读取过 ⇒ `bare`（只有前几个字段有值，其余为空）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanSlice {
    pub name: String,
    pub domain: Option<String>,
    /// 仓库相对于工作区根目录的路径（pb 提供，原样使用；pb 未提供 ⇒ `null`）。
    pub path: Option<String>,
    pub current: bool,
    /// 只做计划：用户尚未执行 `pb adopt`（由 `plan-command adopt` 执行）。
    pub docs_only: bool,
    /// 当前无法读取时的说明文本（pb 原样）。
    pub error: Option<String>,
    pub stale: Option<PlanStale>,
    pub bare: bool,
    pub kinds: Vec<PlanKind>,
    pub top: Vec<String>,
    /// 顶层进度；没有完成值 ⇒ `null`。
    pub progress: Option<PlanProgress>,
    /// 计入进度、尚未签收的节点数。
    pub open_cells: u32,
    pub blocks: Vec<PlanBlock>,
    /// 已划出、尚未创建的权力范围。
    pub unbuilt_blocks: Vec<PlanUnbuilt>,
    /// 无归属文件（代码仓库无法读取 ⇒ `paths` 为 null、`why` 说明原因）。
    pub unowned: PlanUnowned,
    /// 尚未执行的 sets（显示为虚线，原因写在目标节点上）。
    pub pending_sets: Vec<PlanPendingSet>,
    pub check: PlanCheck,
    /// 编号 ⇒「编号 标题」（图中的每个节点，包括排期中的 ＋ 归档中的；由后端拼接，界面凡显示编号处都使用它）。
    pub labels: std::collections::BTreeMap<String, String>,
    pub cells: Vec<PlanCell>,
    /// 审图报告，每份一项，按发起顺序排列。
    pub audits: Vec<PlanAudit>,
    pub needs: Vec<PlanNeed>,
    /// 该仓库的待审阅数（未确认的，不含提问）。
    pub need_count: u32,
    /// 最上层权力范围（`project`）曾被退回 ⇒ 该次退回的当前状态；从未退回 ⇒ `null`（缺失 ⇒ 同）。
    #[serde(default)]
    pub returned: Option<PlanReturned>,
    pub said: PlanSliceSaid,
}

/// 会话 ⇒ 其负责的权力范围（会话头部的标签）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanSessionBlock {
    pub slice: String,
    pub block: String,
    /// 根节点（编号；点击会话头部的标签时选中它）。
    pub cell: Option<String>,
    /// 根节点的标题；最上层 ⇒ `null`。
    pub title: Option<String>,
    pub top: bool,
    pub phase: Option<String>,
    pub at: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"session\" | \"subagent\""))]
    pub via: String,
    pub said: PlanSessionSaid,
}

/// `plan-read` 的响应：一个工作区的视图数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanRead {
    pub pb: Option<String>,
    pub workspace: String,
    /// 当前仓库（pb 的 `current_repo`）。
    pub repo: Option<String>,
    /// 自动继续开没开（pb 的 `auto_continue`）。
    pub auto: bool,
    /// 可选的领域（`pb repo` 支持的每一种）。
    pub domains: Vec<PlanDomain>,
    pub slices: Vec<PlanSlice>,
    pub by_session: std::collections::BTreeMap<String, PlanSessionBlock>,
    /// 该输出的摘要：摘要变化才视为计划已变化。
    pub rev: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub read_at: u64,
    /// 上次采样字段（与读取时刻文本使用同一时钟）：该机器离线时，计划条据此显示该数据的读取时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub seen: Option<crate::cells::SeenAt>,
    pub stale: Option<PlanStale>,
    pub need_count: u32,
}

/// `plan-list` 中一个仓库的行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanListSlice {
    pub name: String,
    pub domain: Option<String>,
    pub current: bool,
    pub progress: Option<PlanProgress>,
    pub need_count: u32,
    pub error: Option<String>,
    pub stale: Option<PlanStale>,
    /// 与该仓库视图数据中的值相同（原样复制）。
    pub said: PlanSliceSaid,
}

/// `plan-list` 中的一个工作区。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanListWorkspace {
    pub workspace: String,
    pub repo: Option<String>,
    pub auto: bool,
    pub rev: String,
    pub stale: Option<PlanStale>,
    pub need_count: u32,
    pub by_session: std::collections::BTreeMap<String, PlanSessionBlock>,
    pub slices: Vec<PlanListSlice>,
}

/// pb 是否已安装、其输出能否识别。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanPb {
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"ok\" | \"missing\" | \"unsupported\"")
    )]
    pub state: String,
    /// 不是 `ok` 时的说明文本（一行）。
    pub said: Option<String>,
    /// 下一步（原因 · 处理方法，一行）；没有 ⇒ 缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub version: Option<String>,
}

/// `plan-list` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanList {
    pub pb: PlanPb,
    pub workspaces: Vec<PlanListWorkspace>,
}

/// `plan-command` 的响应：pb 的退出码 · 说明文本 · `render` 生成的页面路径 · `adopt` 接管的仓库。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanCmdReply {
    pub rc: i32,
    pub said: Option<String>,
    pub path: Option<String>,
    /// 仅 `adopt` 时有：接管的仓库。
    pub adopted: Option<PlanAdopted>,
}

/// `plan-command adopt` 接管的仓库。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanAdopted {
    pub slice: String,
    /// 仓库相对于工作区根目录的路径。
    pub path: String,
    /// `true` ⇒ 已先将当前仓库切换为它（pb 的 `adopt` 只接管当前仓库）。
    pub switched: bool,
}

/// `plan-new` 的响应：在该目录新建仓库时可选的领域 · 创建位置 · 是否重名 · 需要运行的命令（后端 `plan::new_slice`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanNewForm {
    /// 找不到 pb ⇒ `missing`；pb 不支持 `dump --domains` ⇒ `unsupported`（两者都带说明文本）。
    pub pb: PlanPb,
    /// pb 向上查找到的工作区根目录；找不到 ⇒ `null`（`root` 即成为工作区根目录）。
    pub workspace: Option<String>,
    /// 在哪个目录中运行 `pb repo`（＝ `workspace`，没有 ⇒ 请求中的目录）。
    pub root: String,
    /// 注册后的仓库名（路径最后一段 ＝ 仓库名；重名 ⇒ 已有的仓库）；路径为空 ⇒ `null`。
    pub slice: Option<String>,
    /// 可选的领域（格式同 `PlanRead.domains`）。
    pub domains: Vec<PlanDomain>,
    /// 路径最后一段重名的已有仓库（领域创建后不可修改）。
    pub existing: Option<PlanNewExisting>,
    /// 仓库的创建位置（绝对路径）；路径为空 ⇒ `null`。
    pub repo_dir: Option<String>,
    /// 路径下方的说明文本（「仓库 …」· 重名 ⇒「已有此片 · 软件 · 只切换」）；路径为空 ⇒ `null`。
    pub note: Option<String>,
    /// 需要运行的命令；路径为空 ⇒ `null`。
    pub line: Option<String>,
    /// 启动 pb 失败（超时 · 输出无法解析 · 其他退出码）：说明文本。
    pub failed: Option<String>,
}

/// 重名的已有仓库：名称 · 领域。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanNewExisting {
    pub slice: String,
    pub domain: Option<String>,
}

/// `plan-pb-check` 的响应：该路径能否作为 pb 使用 ＋ 显示文案。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanPbCheck {
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"ok\" | \"missing\" | \"no_entry\" | \"not_runnable\"")
    )]
    pub state: String,
    pub said: String,
}

/// `plan-ack` / `plan-unack` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanAckReply {
    pub key: String,
    /// 该工作区当前的待审阅数。
    pub need_count: u32,
}

/// `plan-return` 的响应：拼接好的文本行（由后端拼接）· 接收方 · 结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanReturnReply {
    pub line: String,
    pub to: Option<PlanWho>,
    /// `queued`（已放入该会话的输入队列，目标机器已持久化；在会话可接收时投递，已结束的会话先恢复）· `copy`（无法投递，只返回该行供复制）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"queued\" | \"copy\""))]
    pub result: String,
    /// `copy` 的原因：`unknown`（无法识别接手会话）· `ended`（已结束、未选择恢复）。
    pub why: Option<String>,
    pub said: Option<String>,
}

/// 会话消息中的一处引用：`[start, end)` 按 UTF-16 下标（编号原样保留在正文中），`label` 是紧随其后的淡色文本
/// （`ids` 中各节点的标题按顺序拼接；由后端生成，界面原样排版）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanMsgRef {
    pub start: u32,
    pub end: u32,
    pub ids: Vec<String>,
    pub label: String,
}

/// `plan-refs` 的响应：按哪个仓库识别（无法识别 ⇒ 两项均为 `null`、每段为空）；`refs[i]` 对应 `texts[i]`（用户消息，原文由界面持有）；
/// `docs[i]` 对应请求参数的 `docs[i]`（回复正文的块树）：有引用 ⇒ 已标注引用节点的块树（[`crate::sessions::record::md::InlNode::Ref`]），没有 ⇒ `null`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
pub struct PlanMsgRefs {
    pub workspace: Option<String>,
    pub slice: Option<String>,
    pub refs: Vec<Vec<PlanMsgRef>>,
    pub docs: Vec<Option<crate::sessions::record::md::Doc>>,
}

#[cfg(test)]
mod said_tests {
    use super::*;
    use serde_json::{json, Value};

    /// 一份 `plan-list` 响应：仓库行与会话接手的权力范围都带有已生成的 `said`（值为可识别的夹具文本）。
    fn list_json() -> Value {
        json!({
            "pb": { "state": "ok", "said": null },
            "workspaces": [{
                "workspace": "/w", "repo": null, "auto": false, "rev": "r0", "stale": null, "needCount": 0,
                "bySession": { "s1": {
                    "slice": "ledger", "block": "B1", "cell": "A1", "title": "导出", "top": false,
                    "phase": "回看", "at": null, "via": "session",
                    "said": { "name": "后端·块名", "mark": "后端·标" } } },
                "slices": [{
                    "name": "ledger", "domain": null, "current": true, "progress": null, "needCount": 0,
                    "error": null, "stale": null,
                    "said": { "strip": "后端·读不成", "bare": null, "readAt": "后端·读到", "top": "后端·顶层", "root": "后端·几/几" } }],
            }],
        })
    }

    #[test]
    fn said_round_trips_word_for_word() {
        let v = list_json();
        let back: PlanList = serde_json::from_value(v.clone()).expect("照契约的形状");
        assert_eq!(serde_json::to_value(&back).expect("序列化"), v);
    }

    /// 需手动处理事项带后端生成的负责人名称（提问 · 已停止两种）或 `null`（另两种），按文本往返编解码。
    #[test]
    fn a_need_carries_its_owner_line_word_for_word() {
        for who in [json!("后端·负责人"), Value::Null] {
            let v = json!({
                "key": "ask:B1@s1", "kind": "ask", "block": "B1", "cell": "A1", "sid": "s1",
                "title": "后端·问人", "lines": [], "pos": "1/1", "who": who,
            });
            let back: PlanNeed = serde_json::from_value(v.clone()).expect("照契约的形状");
            assert_eq!(serde_json::to_value(&back).expect("序列化"), v);
        }
    }

    /// `plan-list` 的请求参数只有 `fresh`：手动添加的目录存储在目标机器的偏好中，带 `dirs` 会解码失败。
    #[test]
    fn a_list_request_takes_no_dirs() {
        let ok: PlanListReq = serde_json::from_value(json!({ "fresh": true })).expect("只带 fresh");
        assert_eq!(ok.fresh, Some(true));
        serde_json::from_value::<PlanListReq>(json!({})).expect("什么都不带");
        serde_json::from_value::<PlanListReq>(json!({ "dirs": ["/w"] })).expect_err("dirs 已删");
    }

    /// 必填：响应缺少 `said` ⇒ 解码失败，错误指向该字段（两端契约不一致，不静默视为空）。
    #[test]
    fn a_reply_without_said_does_not_decode() {
        let mut v = list_json();
        v["workspaces"][0]["slices"][0]
            .as_object_mut()
            .expect("片")
            .remove("said");
        let e = serde_json::from_value::<PlanList>(v).expect_err("缺必填格");
        assert!(e.to_string().contains("said"), "{e}");
        let mut v = list_json();
        v["workspaces"][0]["bySession"]["s1"]
            .as_object_mut()
            .expect("会话块")
            .remove("said");
        let e = serde_json::from_value::<PlanList>(v).expect_err("缺必填格");
        assert!(e.to_string().contains("said"), "{e}");
    }
}
