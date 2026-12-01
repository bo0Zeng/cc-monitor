//! 足迹那一族的五条小命令（typed）：`agent-home-check` · `chores-mark` · `last-seen-read` · `last-seen-write` · `own-io`。
//! 本体在 `footprint/`（判定与写都在那里），这里只接上名字 · 入参 · 回包 · 码表与写句柄档：
//! 只读的三条 ⇒ 阻塞档；写后端自家状态（`~/.cc-monitor/`）的两条 ⇒ 只要写句柄那一档。
//! `first-run` 不在这份文件里（`first_run_face.rs`）：它读启动文件那一路够得到别名那一族，引用图按文件算，放一起会把这五条也判成「够得着 tmux」。

use crate::footprint::agent_home_check;
use crate::footprint::chores::marks;
use crate::footprint::last_seen;
use crate::wire::typed::{self, codes, Command};

codes! {
    /// `agent-home-check` 自己的码（只有入参不对那一种：判出来的四态都是回包）。
    pub enum AgentHomeCheckErr {}
}

/// `agent-home-check`：那个目录能不能当 agent 家目录。
pub struct AgentHomeCheckCmd;

impl Command for AgentHomeCheckCmd {
    const NAME: &'static str = "agent-home-check";
    type Req = agent_home_check::AgentHomeCheckReq;
    type Reply = agent_home_check::AgentHomeCheck;
    type Err = AgentHomeCheckErr;
}

impl crate::wire::typed::Handle for AgentHomeCheckCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: agent_home_check::AgentHomeCheckReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<agent_home_check::AgentHomeCheck, AgentHomeCheckErr> {
        agent_home_check::answer_check(&req)
            .map_err(typed::of_fail_with(AgentHomeCheckErr::BadArgs))
    }
}

codes! {
    /// `chores-mark` 的码。
    pub enum ChoresMarkErr {
        /// 建那一层目录 · 拿锁 · 写没成。
        IoFailed = "io_failed",
        /// 盘上那一份读不懂（不覆盖）。
        MarksUnreadable = "marks_unreadable",
    }
}

/// `chores-mark`：记下「待办」里的一个选择。
pub struct ChoresMarkCmd;

impl Command for ChoresMarkCmd {
    const NAME: &'static str = "chores-mark";
    type Req = marks::ChoresMarkReq;
    type Reply = marks::Marks;
    type Err = ChoresMarkErr;
}

impl crate::wire::typed::Handle for ChoresMarkCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: marks::ChoresMarkReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<marks::Marks, ChoresMarkErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let own = &needs;

            marks::answer_mark(&req, own).map_err(|f| typed::of_fail(f, ChoresMarkErr::IoFailed))
        }
    }
}

codes! {
    /// `last-seen-read` 的码。
    pub enum LastSeenReadErr {
        /// 这台的家目录解析不出来。
        IoFailed = "io_failed",
    }
}

/// `last-seen-read`：读离线那台的上次值。
pub struct LastSeenReadCmd;

impl Command for LastSeenReadCmd {
    const NAME: &'static str = "last-seen-read";
    type Req = last_seen::LastSeenReadReq;
    type Reply = last_seen::LastSeen;
    type Err = LastSeenReadErr;
}

impl crate::wire::typed::Handle for LastSeenReadCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: last_seen::LastSeenReadReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<last_seen::LastSeen, LastSeenReadErr> {
        last_seen::answer_read(&req, &cx.tz)
            .map_err(|f| typed::of_fail(f, LastSeenReadErr::IoFailed))
    }
}

codes! {
    /// `last-seen-write` 的码。
    pub enum LastSeenWriteErr {
        /// 建那一层目录 · 拿锁 · 写没成。
        IoFailed = "io_failed",
        /// 那一份序列化后超过 256 KiB。
        TooLarge = "too_large",
    }
}

/// `last-seen-write`：记下一台这一次读成的那一份（或清掉那台）。
pub struct LastSeenWriteCmd;

impl Command for LastSeenWriteCmd {
    const NAME: &'static str = "last-seen-write";
    type Req = last_seen::LastSeenWriteReq;
    type Reply = last_seen::LastSeenWritten;
    type Err = LastSeenWriteErr;
}

impl crate::wire::typed::Handle for LastSeenWriteCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: last_seen::LastSeenWriteReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<last_seen::LastSeenWritten, LastSeenWriteErr>>
           + Send
           + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let own = &needs;

            last_seen::answer_write(&req, own)
                .map_err(|f| typed::of_fail(f, LastSeenWriteErr::IoFailed))
        }
    }
}

codes! {
    /// `own-io` 自己没有别的码（只有入参不对那一种）。
    pub enum OwnIoErr {}
}

/// `own-io`：这台后端自家文件写了多少（存储层那张计量表，`footprint/own_io.rs`）。
pub struct OwnIoCmd;

impl Command for OwnIoCmd {
    const NAME: &'static str = "own-io";
    type Req = crate::wire::typed::NoArgs;
    type Reply = crate::footprint::own_io::OwnIo;
    type Err = OwnIoErr;
}

impl crate::wire::typed::Handle for OwnIoCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<crate::footprint::own_io::OwnIo, OwnIoErr> {
        Ok(crate::footprint::own_io::answer())
    }
}
