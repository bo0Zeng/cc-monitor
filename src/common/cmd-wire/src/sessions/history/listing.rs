//! `history-list` 的响应线上格式（已合并 · 已筛选 · 已排序的结果）与 `history-listing` 的格式（单台机器自己的列表，按带键集合同步：`crate::sync`）
//! 以及它们引用的几种类型 —— 两端共用同一份定义：后端按这里的类型写入（扫描 · 合并 · 筛选 · 排序在后端 `history/`），手机内嵌的 Rust 核心按这里的类型解码。

use crate::cells::Words;
use crate::sessions::session::{Hidden, Hide, LaunchTab, Rules};
use crate::Machine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一台机器当前是否读取成功（历史页对应列的列头 · 会话组请求中各机器的结果都使用该字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum HistoryMachineRead {
    /// 读取成功；注解未能合并时附说明。
    Ok { notice: Option<String> },
    /// 读取失败、本地有上一次的副本：行按副本输出，`at` ＝ 副本的读取时刻（已写成文字），不冒充读取成功。
    Stale {
        why: String,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
        at: Words,
    },
    /// 读取失败、从未读取成功过：附说明（没有行）。
    Failed { why: String },
    /// 远程机器尚未同步过，本次请求也未带它的 `fresh`。
    Unread,
}

/// `history-list` 结果的头部（行之外的几个字段；总数在 `cmd_wire::sync::Head`）：按项目查看时的分组 · 注解未能合并时的说明。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryHead {
    pub groups: Vec<HistoryGroup>,
    /// 注解未能合并时的说明；合并成功时为 `null`。
    pub notice: Option<String>,
}

/// 结果中的一行。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    /// agent 类型（线上的 kind）；无法识别 agent 类型时省略（小标签显示说明，恢复项为 `no`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    pub session_id: String,
    pub project_path: String,
    pub project_name: String,
    pub ai_title: Option<String>,
    pub first_user_excerpt: String,
    pub title: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub started_at: i64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub updated_at: i64,
    pub jsonl_path: String,
    pub message_count_approx: u32,
    pub is_bg: bool,
    pub starred: bool,
    pub custom_title: Option<String>,
    /// 隐藏字段（判定只在后端 `history/session_hidden.rs`）；不隐藏时为 `null`（该字段始终存在）。
    pub hidden: Option<Hidden>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub forked_from_session_id: Option<String>,
    pub project_dir: String,
    pub group: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last_account: Option<String>,
    /// 显示标题：用户改过的标题 ＞ 标题 ＞ 第一句。
    pub label: Words,
    /// 改过的标题 · 标题 · 第一句都没有（界面显示「没有说过话的会话」）。
    pub untitled: bool,
    /// 该机器当前对这一行的说明（存活的会话按其进程状态文件判断正在做什么；无法判断存活时为状态不明）。
    pub face: crate::frame::SessionFace,
    pub can: Can,
    /// 菜单中的归档项（后端 `history/listing.rs::archive_item` 按该 agent 的归档接口写好）；该 agent 不支持归档时为 `null`（不显示该项）。
    pub archive: Option<RowArchive>,
    /// 行上的 agent 小标签（面向用户的名称）；默认 agent 时为 `null`。
    pub agent_tag: Option<Words>,
    /// 本被筛掉、只为挂住分叉子会话才带上的父会话（界面淡色显示）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub context: Option<bool>,
    /// 排序键（`activity` 为最后活动时刻，`created` 为开始时刻；毫秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: i64,
    pub at_text: Words,
    pub section_text: Words,
    pub span_text: Words,
    /// 请求的目标机器（与请求参数 `origin` 是同一个机器名；本机为字面量 `"<local>"`）。
    pub origin: Machine,
    /// 这一行的项目目录能否在请求端打开（由 `face_core::history_asks::reveal_of` 判定）。
    pub reveal: bool,
    /// 删除确认的正文（由 `face_core::history_asks::delete_ask` 写好）。
    pub delete_ask: Words,
}

/// 一行的归档项：当前是否已归档（决定点击后发送哪条命令）· 菜单中该项的文字 · 失败说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RowArchive {
    /// 已归档时点击为取消归档；未归档时点击为归档。
    pub archived: bool,
    pub label: Words,
    pub failed: Words,
}

/// 按项目查看时的一组。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct HistoryGroup {
    pub key: String,
    /// agent 类型；无法识别时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    pub project_name: String,
    pub project_path: String,
    pub project_dir: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub count: u64,
    /// 组头的「会话 N」字段（后端按 `count` 写好，界面原样显示）。
    #[serde(default)]
    pub count_text: Words,
    /// 有运行中的会话时为 `true`；有无法判断的时为 `null`；都未运行时为 `false`。
    pub has_live: Option<bool>,
    pub starred: bool,
    /// 组内最近一次活动的文字（与行尾字段写法相同）；无法读取的组为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub at_text: Option<Words>,
    /// 多台机器的组合并为一列时按它排序（大的在前）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub order: i64,
    /// 无法读取的记录目录：原因。
    pub failed: Option<String>,
    /// 请求的目标机器（与请求参数 `origin` 是同一个机器名；本机为字面量 `"<local>"`）。
    pub origin: Machine,
}

/// 一台机器自己的列表（`raw` 格式，也是远程分支带回的数据）：行 · 无法读取的记录目录 · 该机器自己的注解（或无法读取注解的说明）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub rows: Vec<RawRow>,
    pub failed: Vec<FailedDir>,
    /// 该机器自己的注解（sid ⇒ 注解）；无法读取时省略，`annotationsNotice` 说明原因。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations_notice: Option<String>,
    /// 该机器偏好中子会话 · 分叉会话是否进入标签页（隐藏判定按该机器的设置）。
    #[serde(default)]
    pub rules: Rules,
}

/// 单台机器列表中行以外的字段（`history-listing` 请求的「头部」）：无法读取的目录 · 注解 · 隐藏规则。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryListingHead",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct ListingHead {
    pub failed: Vec<FailedDir>,
    pub annotations: Option<Table>,
    pub annotations_notice: Option<String>,
    pub rules: Rules,
}

impl Listing {
    /// 拆分为头部与行（行按列表中的顺序）。
    pub fn split(self) -> (ListingHead, Vec<RawRow>) {
        let head = ListingHead {
            failed: self.failed,
            annotations: self.annotations,
            annotations_notice: self.annotations_notice,
            rules: self.rules,
        };
        (head, self.rows)
    }

    /// 把头部与行拼回一份。
    pub fn join(head: ListingHead, rows: Vec<RawRow>) -> Listing {
        Listing {
            rows,
            failed: head.failed,
            annotations: head.annotations,
            annotations_notice: head.annotations_notice,
            rules: head.rules,
        }
    }
}

/// 无法读取的一个记录目录（带上扫描时所用的 agent 类型：多个 agent 的目录树下有同名目录时也能区分）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryFailedDir",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct FailedDir {
    pub agent: crate::AgentKind,
    pub project_dir: String,
    pub error: String,
}

/// 列表中的一行（本机已判定存活状态，注解字段先按无注解填写）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryRawRow",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct RawRow {
    /// agent 类型（按记录文件所在的目录树识别）；无法识别时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    pub session_id: String,
    pub project_path: String,
    pub project_name: String,
    pub ai_title: Option<String>,
    pub first_user_excerpt: String,
    /// 显示标题（用户改过的另存于 `customTitle`）：与全文搜索使用同一条规则。
    pub title: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub started_at: i64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub updated_at: i64,
    pub jsonl_path: String,
    /// 本机判定的该会话生命周期状态（无法判定：合成历史没有 pidfile 时为不确定）。
    pub life: crate::frame::Life,
    /// 本机判定的该会话所在位置（会话存活且挂在本机终端列表中时才有）；省略表示未知。查看端据此生成这一行的会话视图（不另行判定）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub housed: Option<crate::frame::SessionContainer>,
    /// 本机判定：该会话挂着的请求当前可以在界面中处理（登记表中最早挂上的那一条，后端 `wire::answerable`）。
    /// 查看端据此生成这一行的会话视图（等待用户处理时为待处理请求），不查询自己的登记表（远程机器的请求只挂在该机器上）。省略表示否。
    #[serde(default)]
    pub asks: bool,
    pub message_count_approx: u32,
    pub is_bg: bool,
    /// 一次性会话（`claude -p` 一类）：由该机器的记录或该机器当前存活的进程给出；隐藏判定依据它。
    #[serde(default)]
    pub once: bool,
    pub starred: bool,
    pub custom_title: Option<String>,
    /// 启动会话时给出的 `--tab` 字段（该机器的启动记录）；未给出时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub launch_tab: Option<LaunchTab>,
    /// 主会话（该机器记录的会话派生关系）；没有时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub forked_from_session_id: Option<String>,
    /// 读取该组所用的键（记录目录名 · 合成历史 `<kind>:<cwd>`）。
    pub project_dir: String,
    /// 分组键：agent 类型 ＋ 真实目录。
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last_account: Option<String>,
}

/// `history-list` 每行（以及全文搜索每个会话）的「这一行可执行的操作」（[`can_of`] 的结果）：闭集取值 · 两个开关 · 不提供恢复时的说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Can {
    /// `yes` 可恢复 · `switch` 运行中（切换过去）· `bg` 分叉会话（恢复主会话）· `no` 无法识别 agent 类型（不能恢复）。
    pub resume: CanResume,
    /// 不提供恢复时的原因（`bg` · `no` 的说明，由后端写好、界面原样显示）；提供时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub resume_why: Option<Words>,
    /// 恢复时能否选择账号。
    pub accounts: bool,
    /// 能否从某一轮分叉。
    pub fork: bool,
    /// `yes` · `live` 运行中（需先结束）· `unsure` 无法确定是否在运行。
    pub delete: CanDelete,
}

/// [`Can::resume`] 的四个取值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum CanResume {
    Yes,
    Switch,
    Bg,
    /// 无法识别 agent 类型：没有可启动的 agent，不能恢复。
    No,
}

/// [`Can::delete`] 的三个取值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum CanDelete {
    Yes,
    Live,
    Unsure,
}

/// 一条注解（别名与默认值见各字段）。
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default)]
    pub starred: bool,
    #[serde(default, alias = "custom_title")]
    pub custom_title: Option<String>,
    /// 单个会话的设置：`on` 隐藏 · `off` 不隐藏 · 缺省 ＝ 按规则。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hide: Option<Hide>,
    /// 无人回答的提问等待几分钟后自动代答一句（判定在后端 `control::sessions::asks`）；缺省 ＝ 关闭。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub auto_answer: Option<crate::sessions::asks::needs::AutoAnswer>,
    /// 终端关闭时切换的模型 / 权限模式，下次恢复时据此启动（只由那两条切换命令写入）；缺省 ＝ 未记录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub resume_with: Option<ResumeWith>,
    /// 该会话所在的组（组 id；组名等复制在本机注解文件的 `groups` 一节，每台机器只记录自己有组员的组）。一条会话可属于多个组；为空 ＝ 不在组中。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub groups: Vec<String>,
    /// 固定（随组一起跨端同步）；缺省 ＝ 未固定。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub pinned: bool,
    /// 会话栏上的顺序（分数索引字符串，比较与生成方法在 `face_core::bar`）；缺省 ＝ 未调整过。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rank: Option<String>,
    /// 在会话栏上关闭的时刻（毫秒，本机时钟）：此后未再改动则不在会话栏上；缺省 ＝ 未关闭过。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub dismissed: Option<i64>,
    #[serde(default, alias = "updated_at")]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub updated_at: i64,
}

/// 下次恢复使用的设置（[`Entry::resume_with`]）：原值与 `session-model` · `session-permission` 传入的字段相同。
/// `end` ＝ 记录当时记录文件的字节长度：记录文件超过该长度（恢复过 · 又写入过）时这份设置作废，以记录为准。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct ResumeWith {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub permission_mode: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub end: u64,
}

/// sid → 注解。
pub type Table = BTreeMap<String, Entry>;

/// `history-list` 的排序方式：按最后活动（默认）· 按开始时间。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum HistorySort {
    #[default]
    Activity,
    Created,
}

/// `history-list` 的请求参数（`origin` 必填，其余均可缺省）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryListReq {
    /// 请求的目标机器（行与组都标注它）：本机为字面量 `"<local>"`，其他机器为机器表中的名称。查询其他机器时必须带期限（请求信封 `within_ms`）：等待时长由发起方决定，未带时返回 `bad_args`。
    pub origin: Machine,
    /// 只要该会话的那一行（独立查看窗口；其他筛选条件一概忽略、不补父会话）。格式同 `history-record`（`[A-Za-z0-9-]`，1..=64）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sid: Option<String>,
    /// 只保留显示标题 · 第一句 · 项目名中包含这些文字的（不区分大小写，子串匹配；不匹配路径、不搜索内容 —— 内容搜索使用 `history-search`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub query: Option<String>,
    /// 缺省为按最后活动排序。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sort: Option<HistorySort>,
    /// 只保留该键（同 `sort`）落在最近 N 天内的（1–3650）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub within_days: Option<u64>,
    /// `true` 时也输出隐藏的会话（默认不输出）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hidden: Option<bool>,
    /// 上次请求响应的版本标记（原样传回）：匹配时表示无变化 · 只返回变化的行；缺省 · 不匹配（该机器重启过 · 请求条件已变）时返回全量。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub held: Option<crate::sync::Held>,
    /// 只要排序后的一个窗口（`limit` 1–20000）；缺省为前 2000 行。总数在响应的头部。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub range: Option<crate::sync::Range>,
}

impl HistoryListReq {
    /// 请求 `origin` 机器的全量列表（其他字段都缺省）。
    pub fn on(origin: Machine) -> Self {
        Self {
            origin,
            sid: None,
            query: None,
            sort: None,
            within_days: None,
            hidden: None,
            held: None,
            range: None,
        }
    }
}
