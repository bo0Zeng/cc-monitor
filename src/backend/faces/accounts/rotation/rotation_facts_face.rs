//! 帧面 `rotation-facts`（typed）：这台这一家每个号此刻的事实（用量 · 重置 · 用速 · 被拒 · 超额 · 登录 · 用不了的那一句）。
//! 只读；拼装只在 [`backend_accounts::relay::rotate::Hop::facts`] 一处。

use crate::wire::typed::Command;
pub(crate) use cmd_wire::accounts::rotation::{RotationFactsReply, RotationFactsReq};

crate::wire::typed::codes! {
    /// `rotation-facts` 自己的码（只有入参不对那一种）。
    pub enum RotationFactsErr {}
}

/// `rotation-facts`：读额度账与账号库 ⇒ 阻塞档。
pub struct RotationFacts;

impl Command for RotationFacts {
    crate::wire::typed::by_call!(RotationFactsReq);
    type Err = RotationFactsErr;
}

impl crate::wire::typed::Handle for RotationFacts {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: RotationFactsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotationFactsReply, RotationFactsErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            let ctx = crate::faces::accounts::rotation::rotation_face::Ctx::here();
            facts_with(&ctx, &req, crate::common::time::now_secs(), &cx.tz)
        }
    }
}

/// 本体（测试给假的账号库 · 额度账 · 钟）。认不出的 kind ⇒ `bad_args`。
pub(crate) fn facts_with(
    ctx: &crate::faces::accounts::rotation::rotation_face::Ctx,
    req: &RotationFactsReq,
    now: u64,
    tz: &crate::common::time::Tz,
) -> Result<RotationFactsReply, RotationFactsErr> {
    // 没写家 ⇒ 默认那一家（照请求的规整，`pick_route`）。
    let agent = crate::agents::pick_route(req.agent.as_ref())
        .map_err(|e| RotationFactsErr::BadArgs(e.into()))?
        .id();
    let row = |a: &str| (ctx.rows)(agent, a);
    Ok(RotationFactsReply {
        now,
        accounts: ctx
            .hop
            .facts(agent, &row, now, tz)
            .into_iter()
            .map(backend_accounts::quota::facts::Fact::wire)
            .collect(),
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/accounts/rotation/rotation_facts_face_tests.rs"]
mod tests;
