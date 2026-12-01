//! 会话侧只读查询的帧面宿主 —— 任务列表 · 会话的终端；整份上限那一判（[`capped`]）各功能的帧面共用。
//! 本机远端同一个二进制，monitor 按 origin 问那一台（本机也走这里）。
//!
//! 不并进 `read_face`：monitor 侧有一条两向相等判据（`frame_query_tests::the_moved_table_is_what_the_backend_registers`）
//! 数的正是「把活交给 `read_face::answer` 的帧命令」，本族不在那张表里。
//!
//! - 住顶层、不住 `observe/`：`stream/inbound/` 不许出现 `observe::`；本文件只做换壳，读的本体在 `observe/`。
//! - 应答都是成品：`tasks-list` → `{tasks: [...]}`（任务文件读法在 `agents/claudecode/tasks.rs`，成品句在 `observe/tasks_query.rs`），界面经通道直接问、按形状收。
//!   整份超过 [`crate::faces::sessions::record::read_face::LINES_CAP_BYTES`] ⇒ `too_large`（不截断）。
//! - 不拨号、不起进程、不写盘。

use crate::wire::typed::{codes, of_fail_with, Command};
use copy_core::copy_text;

// ───────────────────────── tasks-list（typed）─────────────────────────

/// `tasks-list` 的入参。
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct TasksListReq {
    /// 会话 id（围栏在本体里：走出任务根 ⇒ `bad_args`）。
    pub sid: String,
}

/// `tasks-list` 的回包（成品；线上形住 cmd-wire，`changed {tasks}` 带的也是这一份）。
pub(crate) use cmd_wire::sessions::record::tasks::TasksList;

codes! {
    /// `tasks-list` 的码。
    pub enum TasksListErr {
        /// 任务目录读不动。
        Failed = "failed",
        /// 整份过 [`crate::faces::sessions::record::read_face::LINES_CAP_BYTES`]（不截断）。
        TooLarge = "too_large",
    }
}

/// `tasks-list`：一个会话的任务列表。
pub struct TasksListCmd;

impl Command for TasksListCmd {
    const NAME: &'static str = "tasks-list";
    type Req = TasksListReq;
    type Reply = TasksList;
    type Err = TasksListErr;
}

impl crate::wire::typed::Handle for TasksListCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: TasksListReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<TasksList, TasksListErr> {
        tasks_at(&crate::agents::local_homes(), req)
    }
}

/// [`TasksListCmd`] 的本体，家目录是参数。
pub(crate) fn tasks_at(
    home: impl crate::agents::IntoHomes,
    req: TasksListReq,
) -> Result<TasksList, TasksListErr> {
    let fail = of_fail_with(TasksListErr::Failed);
    let tasks = crate::observe::tasks_query::session_tasks(home, &req.sid).map_err(&fail)?;
    capped(crate::observe::tasks_query::tasks_list(tasks))
        .map_err(|e| TasksListErr::TooLarge(e.into()))
}

/// 整份过 [`crate::faces::sessions::record::read_face::LINES_CAP_BYTES`]（不截断）：过了 ⇒ 那一句。
pub(crate) fn capped<T: serde::Serialize>(v: T) -> Result<T, String> {
    capped_at(
        v,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
    )
}

/// 同 [`capped`]，上限（`cap` 字节）是参数：过了 ⇒ 说出整份多大 · 上限多少的那一句。
pub(crate) fn capped_at<T: serde::Serialize>(v: T, cap: usize) -> Result<T, String> {
    let size = serde_json::to_vec(&v).map_or(0, |b| b.len());
    if size > cap {
        return Err(copy_text(
            "beFeatureFace.answerAt.tooLarge",
            &[("size", &size.to_string()), ("cap", &cap.to_string())],
        ));
    }
    Ok(v)
}

#[cfg(test)]
#[path = "../../../tests/backend/faces/feature_face_tests.rs"]
mod tests;

/// `session-terminals`：此刻是哪个终端在显示这个会话（↗ 点那一刻问一次）。阻塞档：读 `/proc` ＋ 在 tmux 里时起一次 `tmux list-clients`。
pub struct SessionTerminals;

crate::wire::typed::codes! {
    /// `session-terminals` 自己的码。
    pub enum SessionTerminalsErr {
        /// 这台没有在跑的这个会话。
        NoSuchSession = "no_such_session",
        /// 问 tmux 那一发没成（起不来 / 报错）。
        Failed = "failed",
        /// 问 tmux 那一发过了期限。
        ChildTimedOut = "child_timed_out",
    }
}

impl crate::wire::typed::Command for SessionTerminals {
    const NAME: &'static str = "session-terminals";
    type Req = crate::observe::session_terminals::SidReq;
    type Reply = crate::observe::session_terminals::Showing;
    type Err = SessionTerminalsErr;
}

impl crate::wire::typed::Handle for SessionTerminals {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: crate::observe::session_terminals::SidReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<crate::observe::session_terminals::Showing, SessionTerminalsErr> {
        // 下层的码照这一条的码表翻（`bad_args` · `no_such_session` · `child_timed_out`），表外的落 `failed`。
        crate::observe::session_terminals::answer_at(&crate::agents::local_homes(), &req)
            .map_err(of_fail_with(SessionTerminalsErr::Failed))
    }
}
