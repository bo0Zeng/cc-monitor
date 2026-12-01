//! 帧面 `hooks-diag` 的宿主：cc-bus 钩子诊断（这台自己的钩子文件 ＋ stat ⇒ 诊断 ＋ 要加的内容）。
//! 本体在 `control::bus::hooks`；本机远端同一条命令，界面按 origin 问那一台。不拨号、不起进程、不写盘。

use crate::control::bus::hooks::{answer, HooksReport};
use crate::wire::typed::{codes, Command};

codes! {
    /// `hooks-diag` 的码（只有整份过上限那一种；读不到 / 坏 JSON 是回包里的 `note`）。
    pub enum HooksDiagErr {
        /// 整份超过上限（不截断）。
        TooLarge = "too_large",
    }
}

/// `hooks-diag`：cc-bus 钩子诊断。
pub struct HooksDiagCmd;

impl Command for HooksDiagCmd {
    const NAME: &'static str = "hooks-diag";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = HooksReport;
    type Err = HooksDiagErr;
}

impl crate::wire::typed::Handle for HooksDiagCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<HooksReport, HooksDiagErr> {
        crate::faces::feature_face::capped(answer()).map_err(|e| HooksDiagErr::TooLarge(e.into()))
    }
}
