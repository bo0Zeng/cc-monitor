//! 帧面 `outcome`（结局不明时按编号问主人）：问的是收到它的这一台自家那份结局簿。
//! 入参 · 回包 · 码与本体 `answer` 住协议零件那一层 `wire/outcome/ask.rs`；标记类型住这里，登记行点的是 sessions 自己的帧面。

use crate::wire::outcome::ask::{answer, OutcomeErr, OutcomeReply, OutcomeReq};

/// `outcome`：按（命令名，编号）问这台结局簿里那一格。纯读（读盘 · 试攥一下锁）⇒ 阻塞档。
pub struct OutcomeCmd;

impl crate::wire::typed::Command for OutcomeCmd {
    const NAME: &'static str = "outcome";
    type Req = OutcomeReq;
    type Reply = OutcomeReply;
    type Err = OutcomeErr;
}

impl crate::wire::typed::Handle for OutcomeCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: OutcomeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<OutcomeReply, OutcomeErr>> + Send + 'static {
        let (_cx, own) = cx.split();
        async move {
            let now_ms = i64::try_from(crate::common::time::now_ms()).unwrap_or(i64::MAX);
            answer(&own, &req, now_ms)
        }
    }
}
