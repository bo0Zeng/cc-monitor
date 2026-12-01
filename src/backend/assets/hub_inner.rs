//! 枢纽问各台的那 9 条内层命令（typed）：7 条的 `impl Command` 在这份文件里（线上名只写这一处，枢纽问的那一侧也照它），
//! 本体在 `skill_install` · `skill_flow` · `mcp_sync_flow` · `plugin_exec`；装整套 ccm skill 那两条（`ccm-skill-state` · `ccm-skill-install`）住 machines（`control::machines::ccm_skill`），枢纽照样问。写的那几条（两条装 · 装整套 ccm skill）走「文件管理面 ＋ 写句柄」那一档：
//! 写用户的文件经文件管理面、写装记录经写句柄；装插件那一条不经这台写文件，跑那一家自己的命令；其余几条只读（要读 MCP 配置的那两条经文件管理面读）。

use crate::assets::hub_wire as wire;
// 标记类型住 `assets::hub_wire`（枢纽按它们问）；命令表从这里认它们（`impl Command` 在这份文件里）。
pub use crate::assets::hub_wire::{
    McpApplyCmd, McpPreviewCmd, McpSourceCmd, PluginInstallCmd, SkillApplyCmd, SkillPlanCmd,
    SkillReadCmd,
};
use crate::common::said::Said;
use crate::control::machines::public::{CcmSkillInstallCmd, CcmSkillStateCmd};
use crate::wire::typed::{self, codes, Codes, Command};

/// 枢纽问得到的内层命令（来源那台读 · 被写那台判 / 写）：就是那 9 条，枢纽问这台自己那一跳只放它们（`stream::inbound::doors::LocalFrames`）。
pub const NAMES: &[&str] = &[
    CcmSkillStateCmd::NAME,
    CcmSkillInstallCmd::NAME,
    McpSourceCmd::NAME,
    McpPreviewCmd::NAME,
    McpApplyCmd::NAME,
    SkillReadCmd::NAME,
    SkillPlanCmd::NAME,
    SkillApplyCmd::NAME,
    PluginInstallCmd::NAME,
];

/// 下层那一份失败收进这一条的码表（码不在表里 ⇒ `fallback`）。
fn own_err<E: Codes>(fallback: fn(Said) -> E) -> impl Fn(Said) -> E {
    move |f| typed::of_fail(f, fallback)
}

/// 装记录的写口（本进程里记，写句柄由分派那一层递）。
fn record(
    own: &crate::platform::Own,
) -> impl Fn(
    &crate::control::machines::public::RecordReq,
) -> Result<crate::control::machines::public::RecordReply, Said>
       + '_ {
    move |a| record_here(a, own)
}

/// 资产那几处记装记录：写句柄由分派那一层递，skill 根照这台生产那一份现算（[`skill_install::skill_root_of`](crate::assets::skill_install::skill_root_of)）。
pub fn record_here(
    a: &crate::control::machines::public::RecordReq,
    own: &crate::platform::Own,
) -> Result<crate::control::machines::public::RecordReply, Said> {
    crate::control::machines::public::record_at(
        own,
        &crate::assets::skill_install::Roots::HERE.finder(),
        a,
    )
}

codes! {
    /// `skill-read` 的码。
    pub enum SkillReadErr {
        /// 这台找不到 skill 的根 · 走目录没成。
        IoFailed = "io_failed",
        /// 这台没有这个 skill。
        NotFound = "not_found",
        /// 文件数超了上限。
        TooLarge = "too_large",
    }
}

impl Command for SkillReadCmd {
    const NAME: &'static str = "skill-read";
    type Req = wire::SkillReadReq;
    type Reply = wire::SkillRead;
    type Err = SkillReadErr;
}

impl crate::wire::typed::Handle for SkillReadCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: wire::SkillReadReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<wire::SkillRead, SkillReadErr> {
        crate::assets::skill_install::answer_read(&req).map_err(own_err(SkillReadErr::IoFailed))
    }
}

codes! {
    /// `skill-install-plan` 的码。
    pub enum SkillPlanErr {
        /// 这台那一份盖不了（不是文本）却勾了。
        BadFile = "bad_file",
        /// 这台找不到 skill 的根 · 走目录没成。
        IoFailed = "io_failed",
        /// 不同的那几个没在 `overwrite` 里点名。
        NeedsConsent = "needs_consent",
        /// 文件数超了上限。
        TooLarge = "too_large",
    }
}

impl Command for SkillPlanCmd {
    const NAME: &'static str = "skill-install-plan";
    type Req = wire::SkillPlanReq;
    type Reply = wire::SkillPlan;
    type Err = SkillPlanErr;
}

impl crate::wire::typed::Handle for SkillPlanCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: wire::SkillPlanReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<wire::SkillPlan, SkillPlanErr> {
        crate::assets::skill_install::answer_plan(&req).map_err(own_err(SkillPlanErr::IoFailed))
    }
}

codes! {
    /// `skill-install-apply` 的码。
    pub enum SkillApplyErr {
        /// 这台那一份盖不了（不是文本）却勾了。
        BadFile = "bad_file",
        /// 这台找不到 skill 的根 · 走目录没成。
        IoFailed = "io_failed",
        /// 不同的那几个没在 `overwrite` 里点名。
        NeedsConsent = "needs_consent",
        /// 看过之后这台变了 · 写到一半停了。
        Stale = "stale",
        /// 文件数超了上限。
        TooLarge = "too_large",
    }
}

impl Command for SkillApplyCmd {
    const NAME: &'static str = "skill-install-apply";
    type Req = wire::SkillApplyReq;
    type Reply = wire::SkillApplied;
    type Err = SkillApplyErr;
}

impl crate::wire::typed::Handle for SkillApplyCmd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: wire::SkillApplyReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::SkillApplied, SkillApplyErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            crate::assets::skill_flow::answer_install(
                files,
                &crate::assets::mcp_sync::Live::from_env(),
                crate::assets::skill_install::Roots::HERE,
                &record(own),
                &req,
            )
            .map_err(own_err(SkillApplyErr::IoFailed))
        }
    }
}

codes! {
    /// `mcp-sync-source` 的码。
    pub enum McpSourceErr {
        /// 那份配置读不懂（照那一家的读法）/ 形状不对。
        BadFile = "bad_file",
        /// 项目目录不是这台上的绝对路径。
        BadPath = "bad_path",
        /// 这台找不到用户级那一份。
        IoFailed = "io_failed",
        /// 那份文件 · 那一条不在。
        Missing = "missing",
        /// 读那份文件没成。
        Refused = "refused",
    }
}

impl Command for McpSourceCmd {
    const NAME: &'static str = "mcp-sync-source";
    type Req = wire::McpSourceReq;
    type Reply = wire::McpSource;
    type Err = McpSourceErr;
}

impl crate::wire::typed::Handle for McpSourceCmd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: wire::McpSourceReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::McpSource, McpSourceErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let files = needs;

            // 用户级读请求那一家那一份（没写家照请求的规整；认不出的家由 `answer_source` 那一下拒）。
            let user_mcp = crate::assets::skill_install::family_among(
                crate::agents::REGISTRY,
                req.agent.as_ref().map(cmd_wire::AgentKind::as_str),
            )
            .ok()
            .flatten()
            .and_then(crate::accounts::manage::mcp_share_exec::user_mcp_file);
            crate::assets::mcp_sync_flow::answer_source(files, user_mcp.as_deref(), &req)
                .map_err(own_err(McpSourceErr::Refused))
        }
    }
}

codes! {
    /// `mcp-sync-preview` 的码。
    pub enum McpPreviewErr {
        /// 这台那份配置读不懂（照那一家的读法）/ 形状不对。
        BadFile = "bad_file",
        /// 项目目录不是这台上的绝对路径。
        BadPath = "bad_path",
        /// 用户级只读 · 读那份文件没成。
        Refused = "refused",
    }
}

impl Command for McpPreviewCmd {
    const NAME: &'static str = "mcp-sync-preview";
    type Req = wire::McpPreviewReq;
    type Reply = wire::McpPreview;
    type Err = McpPreviewErr;
}

impl crate::wire::typed::Handle for McpPreviewCmd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: wire::McpPreviewReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::McpPreview, McpPreviewErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let files = needs;

            crate::assets::mcp_sync_flow::answer_preview(
                files,
                &crate::assets::mcp_sync::Live::from_env(),
                &req,
            )
            .map_err(own_err(McpPreviewErr::Refused))
        }
    }
}

codes! {
    /// `mcp-sync-apply` 的码。
    pub enum McpApplyErr {
        /// 这台那份配置读不懂（照那一家的读法）/ 形状不对。
        BadFile = "bad_file",
        /// 项目目录不是这台上的绝对路径。
        BadPath = "bad_path",
        /// 有空位既没填、这台也没有原值。
        NeedsInput = "needs_input",
        /// 用户级只读 · 写没成。
        Refused = "refused",
        /// 看卡之后这台那份变了。
        Stale = "stale",
    }
}

impl Command for McpApplyCmd {
    const NAME: &'static str = "mcp-sync-apply";
    type Req = wire::McpApplyReq;
    type Reply = wire::McpApplied;
    type Err = McpApplyErr;
}

impl crate::wire::typed::Handle for McpApplyCmd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: wire::McpApplyReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<wire::McpApplied, McpApplyErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            crate::assets::mcp_sync_flow::answer_apply(files, &record(own), &req)
                .map_err(own_err(McpApplyErr::Refused))
        }
    }
}

codes! {
    /// `plugin-install` 的码。
    /// （家认不出那一形回 `bad_args`，每条命令都有、不在这里列。）
    pub enum PluginInstallErr {
        /// 那条命令过了期限没结束（已杀整组）。
        ChildTimedOut = "child_timed_out",
        /// 那条命令起不来 · 退出码非 0。
        IoFailed = "io_failed",
        /// 这一家没声明插件那一格（这台只读）。
        Refused = "refused",
    }
}

impl Command for PluginInstallCmd {
    const NAME: &'static str = "plugin-install";
    type Req = wire::PluginInstallReq;
    type Reply = crate::assets::ext::ExtDone;
    type Err = PluginInstallErr;
}

impl crate::wire::typed::Handle for PluginInstallCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: wire::PluginInstallReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<crate::assets::ext::ExtDone, PluginInstallErr> {
        // `req.name` 装的是那一家自己的写法（枢纽照来源那台目录里那一条的 `summary.key` 填），原样交那一家的装那一行，这里不拆不拼。
        crate::assets::plugin_exec::install(
            crate::agents::REGISTRY,
            req.agent.as_ref(),
            &req.name,
            &crate::assets::plugin_exec::run_here,
        )
        .map_err(own_err(PluginInstallErr::IoFailed))
    }
}
