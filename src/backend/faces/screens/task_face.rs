//! 操作者与派活的帧面：`screen-task` · `screen-task-done` 两条的薄壳（本机 ⇒ `control::screens::task`，别台 ⇒ `there`），
//! 与开屏 · 关屏时起 · 停操作者会话那两下（经 sessions 的公开面：`SessionOpen` · `SessionsStop`）。

use super::{blocking, of, put_as, there};
use crate::control::screens::task as ops;
use crate::wire::typed::{self, Command, Cx, Handle};
use cmd_wire::screens::{ScreenTaskDone, ScreenTaskDoneReq, ScreenTaskReq, ScreenTasked};
use cmd_wire::Machine;
use copy_core::said::Said;

typed::codes! {
    /// `screen-task` 的码。
    pub enum ScreenTaskErr {
        NoScreen = "no_screen",
        /// 这块屏开的时候没起操作者。
        NoOperator = "no_operator",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-task-done` 的码。
    pub enum ScreenTaskDoneErr {
        NoScreen = "no_screen",
        /// 这块屏没有这一号。
        NoTask = "no_task",
        /// 这一件已经报过。
        TaskClosed = "task_closed",
        Failed = "failed",
    }
}

/// 投句那一下（屏那台的会话输入队）。
fn put(own: &crate::platform::fs::Own) -> impl Fn(&str, &str, &str) -> Result<(), Said> + '_ {
    move |sid, id, line| put_as(own, sid, id, line)
}

/// `screen-task`：派一件给这块屏的操作者。
pub struct ScreenTaskCmd;
impl Command for ScreenTaskCmd {
    const NAME: &'static str = "screen-task";
    type Req = ScreenTaskReq;
    type Reply = ScreenTasked;
    type Err = ScreenTaskErr;
}
impl Handle for ScreenTaskCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenTaskReq, cx: Cx<Self::Needs>) -> Result<ScreenTasked, ScreenTaskErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            blocking(move || {
                let now = i64::try_from(crate::common::time::now_ms()).unwrap_or(i64::MAX);
                ops::task(&own, &req, now, put(&own))
            })
            .await
        } else {
            let here = ScreenTaskReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenTaskErr::Failed))
    }
}

/// `screen-task-done`：操作者报回一件。
pub struct ScreenTaskDoneCmd;
impl Command for ScreenTaskDoneCmd {
    const NAME: &'static str = "screen-task-done";
    type Req = ScreenTaskDoneReq;
    type Reply = ScreenTaskDone;
    type Err = ScreenTaskDoneErr;
}
impl Handle for ScreenTaskDoneCmd {
    type Needs = typed::needs::Own;
    async fn run(
        req: ScreenTaskDoneReq,
        cx: Cx<Self::Needs>,
    ) -> Result<ScreenTaskDone, ScreenTaskDoneErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            blocking(move || {
                let now = i64::try_from(crate::common::time::now_ms()).unwrap_or(i64::MAX);
                ops::task_done(&own, &req, now, put(&own))
            })
            .await
        } else {
            let here = ScreenTaskDoneReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenTaskDoneErr::Failed))
    }
}

/// 起操作者会话那一下：经 sessions 公开面的 `session-open`（新起默认的那一家 · 托管终端 · 简报当第一句），回它的 sid。在阻塞线程上调（它在当前运行时上 `block_on`：异步线程上直接调会 panic）。
pub fn start_session(
    files: crate::wire::typed::Files,
    own: &crate::platform::fs::Own,
    tz: &crate::common::time::Tz,
    s: ops::Start<'_>,
) -> Result<String, Said> {
    use crate::sessions::public as face;
    let req = cmd_wire::open::SessionOpenReq {
        what: cmd_wire::open::OpenWhat::New(cmd_wire::open::NewOpen {
            agent: cmd_wire::AgentKind::new(crate::agents::default_kind()),
            cwd: s.cwd.display().to_string(),
            tmux_name: None,
            command: None,
            fork: None,
            prompt: Some(s.prompt),
            model: s.model.map(str::to_string),
            effort: None,
            permission_mode: None,
            no_rotation: false,
            alias: s.alias.map(str::to_string),
        }),
        account: None,
        run: Some(cmd_wire::sessions::session::Launch::Managed),
        local: true,
        ticket: None,
        client: None,
    };
    let cx = Cx::<typed::needs::FilesOwn> {
        tz: tz.clone(),
        called: None,
        until: None,
        needs: (files, own.clone()),
    };
    let opened = tokio::runtime::Handle::current()
        .block_on(<face::SessionOpen as Handle>::run(req, cx))
        .map_err(|e| e.0)?;
    opened.sid.ok_or_else(|| {
        Said::new(
            "failed",
            copy_core::copy_text("beScreens.operator.noSid", &[]),
        )
    })
}

/// 停操作者会话那一下：经 sessions 公开面的 `sessions-stop`。在阻塞线程上调（同 [`start_session`]）。
pub fn stop_session(tz: &crate::common::time::Tz, sid: &str) -> Result<(), Said> {
    use crate::sessions::public as face;
    let req = crate::control::sessions::public::SidsReq {
        sids: vec![sid.parse().map_err(|_| {
            Said::new(
                "bad_args",
                crate::common::contract::malformed_said("operator is not a session id"),
            )
        })?],
        client: None,
    };
    let cx = Cx::<typed::needs::Nothing> {
        tz: tz.clone(),
        called: None,
        until: None,
        needs: (),
    };
    tokio::runtime::Handle::current()
        .block_on(<face::SessionsStop as Handle>::run(req, cx))
        .map_err(typed::Codes::into_said)
        .and_then(|b| {
            match b
                .results
                .into_iter()
                .find_map(|r| r.why.map(|w| (w, r.said)))
            {
                // 逐条结果里那一条没停成（跳过 · 失败）⇒ 照它那一句回。
                Some((why, said)) => Err(Said::new(&why, said.unwrap_or_default())),
                None => Ok(()),
            }
        })
}

/// screens 插件常驻起来时跑的那一样（`screen-operator-watch`）：屏没了（不走 screen-close）也收它的操作者会话。
/// 捉住此刻的运行时句柄与时区，把 [`stop_session`] 包成停会话那一下交给 `control::screens::watch`（它在自己的线程上调）。
pub fn watch(own: &crate::platform::Own) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        tracing::warn!("盯屏没起：不在运行时里");
        return;
    };
    let tz = crate::common::time::Tz::here();
    let stop: crate::control::screens::watch::Stop = std::sync::Arc::new(move |sid: &str| {
        let _in = rt.enter();
        stop_session(&tz, sid)
    });
    crate::control::screens::watch::start(own, stop);
}
