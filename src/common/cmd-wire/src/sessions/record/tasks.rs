//! `tasks-list` 的响应线上格式（一个会话的任务列表；也是 `changed {tasks}` 携带的数据体）。各 agent 任务文件的字段如何读取由适配层决定
//! （Claude：`agents/claudecode/tasks.rs`），渲染文字由后端 `observe/tasks_query.rs` 生成。

use serde::{Deserialize, Serialize};

/// `tasks-list` 的响应（渲染结果）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct TasksList {
    /// `<tasks>/<sid>/<数字>.json` 中每个任务一项，按该数字升序。
    pub tasks: Vec<Task>,
    /// 状态栏标记的文字（「任务 完成数/总数」）；没有任务时为空串。
    pub chip: String,
    /// 该标记的悬停分项（完成 · 进行 · 未开始）；没有任务时为空串。
    pub hint: String,
}

/// 任务的状态（闭集；agent 写入的值无法识别时为 `Other`，原始字符串不越过边界）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress,
    Completed,
    Deleted,
    Other,
}

/// `tasks-list` 响应 `tasks[]` 中的一项（渲染结果：由适配层从该 agent 的任务文件中读取）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Task {
    /// 每项必有，且为字符串（缺失或不是字符串的对象不算任务，跳过）。
    pub id: String,
    /// 同上。
    pub subject: String,
    /// 状态（原文缺失或不是字符串时该对象不算任务）。
    pub status: TaskStatus,
    /// `status` 的显示文字（供读屏朗读；界面原样显示，不自行映射）。
    pub status_text: String,
    /// 字符串数组；原文缺失时为 `[]`（原文为 `null` / 其他类型时该对象不算任务）。
    pub blocks: Vec<String>,
    /// 可缺省（原文缺失或为 `null` 时不出现该字段），出现时为字符串。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub description: Option<String>,
    /// 正在进行的说明：只在进行中时给出（其他状态下原文即使带有也不输出）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub active_form: Option<String>,
}
