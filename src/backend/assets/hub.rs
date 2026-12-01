//! **两台之间「装」那一件的枢纽**：`ext-hub-preview` / `ext-hub-apply`，skill 与 MCP 同一对命令。
//!
//! 界面只 `call(<local>, …)` 一次（带 `kind` · `name` · `from` / `to` · `scope`），**本机常驻后端当枢纽**：向来源那台取、
//! 交被写那台判与写（被写那台照旧自己判 CAS、`stale` 就停）。种类在这里分派到原来那两条内层路：
//! skill = `skill-read` → `skill-install-plan` / `skill-install-apply`；MCP = `mcp-sync-source` → `mcp-sync-preview` / `mcp-sync-apply`；
//! cc-monitor 自带的那一套（ccm skill）不从别的机器拿：被写那台用它自己二进制里那一套（`ccm-skill-state` / `ccm-skill-install`）。
//! 落点先过 `ext::builtin_refused`（自带的只装全局），不行就拒、一跳都不发；用户级 MCP 能不能写由被写那台自己判（有账号库 ⇒ 写进各账号共用的那一份）。
//! 本机那一跳就是「不走 ssh 的远端」—— 同一条内层命令，本机经 [`Here`]（本进程编进来的命令的 `run`），远端经
//! `remote_ask`（池里那条 SSH 上多开一个 capture，跑那台 CLI 面的同名子命令）。
//!
//! ```text
//!  界面 ── call(<local>, ext-hub-preview {kind, name, from, to, scope:{from, to}}) ──▶ 本机后端（枢纽）
//!        ① from: 读来源那一份（MCP：那一条，密钥值在来源那台就换成空位）
//!        ② to:   被写那台判 ──▶ 枢纽拼成确认卡（带两个记号：来源那一份 · 被写那台那一份）
//!  界面 ── call(<local>, ext-hub-apply {…同上, tokens, fill?})
//!        ① from 再取一次：记号对不上 ⇒ `stale`（一个字节不写）
//!        ② to:   再判一次、记号对不上 ⇒ `stale`；对得上才交被写那台写（它自己再 CAS 一次）
//! ```
//!
//! 记号只在后端比：界面拿到什么原样交回，不解读。
//!
//! # `from` / `to` 的线上形
//!
//! 可达表的键（monitor 交来的那台的名字，本后端只当不透明的键），**`null` = 这台自己**。后端不认「本机」这个名字
//! （`<local>` 是 monitor 那一侧的具名 origin，界面在发之前换成 `null`）—— 于是这里没有第二份「本机叫什么」。
//!
//! # 诚实边界
//!
//! 远端那一跳失败时码随原话一起交回（`Said` 带码，别压成一个）：被写那台答 `stale` 就是 `stale`；
//! 够不着 · 写出去之后断 · 那台太旧的码由问远端那一跳（`remote_ask`）判，这里照交、不补；读不出码的照缺着交 ＋ 原话。本机那一跳的码原样保留。
//! 装到几台时，写那一跳写出去之后断 ⇒ 那一台那一行 `unsure`（不知道），不说成没成。

use copy_core::copy_text;
use serde_json::{json, Value};
use std::sync::Arc;

use super::asset_catalog::ExtKind;
use super::ext::{
    builtin_refused, is_builtin, same_place, token_of, ExtBring, ExtCard, ExtDone, ExtList, ExtLoc,
    ExtTarget, ExtTokens,
};
use super::hub_wire::{
    Fill, HubApplied, HubApplyReq, HubMachineCard, HubMachineDone, HubPreview, HubReq, HubSlot,
    McpApplyCmd, McpApplyReq, McpPreview, McpPreviewCmd, McpPreviewReq, McpSource, McpSourceCmd,
    McpSourceReq, PluginInstallCmd, PluginInstallReq, SkillApplyCmd, SkillApplyReq, SkillPlan,
    SkillPlanCmd, SkillPlanReq, SkillRead, SkillReadCmd, SkillReadReq, SkillSourceFile,
};
use crate::common::said::Said;
use crate::control::machines::public::{CcmSkillInstallCmd, CcmSkillState, CcmSkillStateCmd};
use crate::dial::remote_ask::{Remote, Table};
use crate::wire::typed::NoArgs;

/// 这台自己的那几条内层命令那一口住协议零件那一层（[`crate::wire::typed::Here`]，命令表那一行递进来）。
use crate::wire::typed::{Command, Here};

/// 枢纽要问的一台：`None` = 这台自己。
fn machine_of(args: &Value, k: &str) -> Result<Option<String>, Said> {
    match args.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        _ => Err(bad(&format!(
            "`{k}` must be a machine key or null (= this backend)"
        ))),
    }
}

fn bad(msg: &str) -> Said {
    crate::common::contract::malformed_said(msg).coded("bad_args")
}

fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, Said> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(&format!("missing `{k}`")))
}

/// 问一台跑一条内层命令：这台自己 ⇒ [`Here`]（阻塞档，挪到阻塞线程上跑）；别的台 ⇒ 可达表 ＋ capture。
/// 发出去的是入参类型序列化的那一份，收回来按回包类型解；解不出（那台后端版本不同）⇒ `backend_differs`、说是哪台，解码器那一句进原话。
async fn ask_one<C: Command>(
    here: &Arc<dyn Here>,
    machine: Option<&str>,
    req: &C::Req,
    table: &Table,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let Some(m) = machine else {
        let args = serde_json::to_value(req).map_err(|e| {
            crate::common::contract::malformed_said("request does not serialize")
                .coded("io_failed")
                .and_raw(Some(&e.to_string()))
        })?;
        let h = Arc::clone(here);
        let got = tokio::task::spawn_blocking(move || h.ask(C::NAME, args))
            .await
            .map_err(|e| {
                crate::common::contract::malformed_said("hub task did not finish")
                    .coded("io_failed")
                    .and_raw(Some(&e.to_string()))
            })??;
        return crate::dial::remote_ask::reply_of(&machine_name(None), C::NAME, got);
    };
    // 码随原话一起交回（`stale` / `refused` / …照那台的原码；够不着 `unreachable` · 写出去之后断 `unsure` 由问远端那一跳自己判），这里不补码。
    crate::dial::remote_ask::ask_json::<C>(m, req, &here.viewer_tz(), table, remote).await
}

/// 只读的那一问（取来源 · 判被写那台 · 看自带那一套）：同 [`ask_one`]，读的时候链路中途断（`unsure`）⇒ `unreachable`、
/// 那一句只说链路中途中断（读不写，没读回来就是没够着，不说结果未知）。写那一问不走这里：它断了才是不知道。
async fn look_one<C: Command>(
    here: &Arc<dyn Here>,
    machine: Option<&str>,
    req: &C::Req,
    table: &Table,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    ask_one::<C>(here, machine, req, table, remote)
        .await
        .map_err(|s| match s.code.as_deref() {
            Some(crate::dial::remote_ask::UNSURE) => s
                .recoded(crate::dial::remote_ask::UNREACHABLE)
                .retold(copy_text("beRemoteAsk.run.hopDropped", &[])),
            _ => s,
        })
}

/// 给人看的那台的名字（`null` = 本机后端这一台）：只经 `copy_core::machine_word`。
fn machine_name(m: Option<&str>) -> String {
    copy_core::machine_word(&m.map_or_else(cmd_wire::Machine::local, cmd_wire::Machine::named))
}

/// `scope` 的两头：只认形状。项目目录是不是绝对路径由它所属的那台判（来源 / 被写那台的内层命令各判各的），
/// 枢纽按自己这台的写法判会把别台的路径错拒（Windows 上的枢纽不认 `/home/…`）。
fn scope_of(args: &Value) -> Result<(ExtLoc, ExtLoc), Said> {
    let s = args.get("scope");
    Ok((
        ExtLoc::shape_of(s.and_then(|s| s.get("from")), "scope.from")?,
        ExtLoc::shape_of(s.and_then(|s| s.get("to")), "scope.to")?,
    ))
}

/// 来源那台 `skill-read` 的 `files` → 装那一跳要的三格（`path` · `text` · `exec`），按路径排好（比较用同一个形）。
fn source_files(read: &SkillRead) -> Vec<SkillSourceFile> {
    let mut v: Vec<SkillSourceFile> = read
        .files
        .iter()
        .map(|f| SkillSourceFile {
            path: f.path.clone(),
            text: f.text.clone(),
            exec: f.exec,
        })
        .collect();
    v.sort_by(|a, b| a.path.cmp(&b.path));
    v
}

/// 一趟「装」要的全部：两头 · 名字 · 种类。
struct Ask<'a> {
    kind: ExtKind,
    name: &'a str,
    /// 经那一家插件命令装的插件：表那一行的来源键（那一家的写法，装那一行交它）；
    /// 缺（旧对端 · 没取到）⇒ 那一跳不发。别的种类不看它。
    key: Option<&'a str>,
    /// 哪一家的（规整后的：默认那一家 ⇒ 缺）：skill · MCP 那几跳都照它问两头。
    agent: Option<cmd_wire::AgentKind>,
    from: Option<String>,
    to: Option<String>,
    at_from: ExtLoc,
    at_to: ExtLoc,
}

/// 入参 ⇒ 一趟「装」：家先规整（认不出 ⇒ `bad_args`），之后照带家的那一样判（自带的 · 自己发版的只属默认那一家；
/// 别家的 MCP 来源或落点在全局那一级 ⇒ 拒，不悄悄读写默认那一家那一份）。不行就拒、一跳都不发。
fn ask_of<'v>(reg: &[crate::agents::Adapter], args: &'v Value) -> Result<Ask<'v>, Said> {
    let kind = super::ext::kind_from_arg(args)?;
    let name = str_arg(args, "name")?;
    let agent: Option<cmd_wire::AgentKind> =
        serde_json::from_value(args.get("agent").cloned().unwrap_or(Value::Null))
            .map_err(|_| bad("`agent` must be an agent kind or null"))?;
    let agent = super::skill_install::family_of(reg, agent.as_ref())?;
    let (from, to) = (machine_of(args, "from")?, machine_of(args, "to")?);
    let (at_from, at_to) = scope_of(args)?;
    // 别家的 MCP：项目级照那一家走（各跳带家）；全局那一份（来源 · 落点）只认默认那一家 ⇒ 拒。
    if let Some(why) = [&at_from, &at_to]
        .into_iter()
        .find_map(|at| super::ext::family_refused(kind, agent.as_ref(), at))
    {
        return Err(Said::new("refused", why));
    }
    if let Some(why) = builtin_refused(kind, name, agent.as_ref(), &at_to) {
        return Err(Said::new("refused", why));
    }
    // 插件照表上同一处判（[`super::ext::target_refused_among`]）：自己发版的照 skill 那条路拷进用户级 skills 目录；
    // 别的插件经那一家自己的命令装、只到用户级，那一家没声明插件那一格 ⇒ 只读、拒。
    if kind == ExtKind::Plugin {
        if let Some(why) =
            super::ext::target_refused_among(reg, kind, name, agent.as_ref(), &at_to, true)
        {
            return Err(Said::new("refused", why));
        }
    }
    if !is_builtin(kind, name, agent.as_ref())
        && same_place(from.as_deref(), &at_from, to.as_deref(), &at_to)
    {
        return Err(Said::new(
            "refused",
            copy_text("beExt.card.sameMachine", &[]),
        ));
    }
    Ok(Ask {
        kind,
        name,
        key: args.get("key").and_then(Value::as_str),
        agent,
        from,
        to,
        at_from,
        at_to,
    })
}

fn project_arg(at: &ExtLoc) -> Option<String> {
    at.project().map(str::to_string)
}

/// skill 两跳：来源读一趟、被写那台判一趟。回（来源那几份, 被写那台的判定）。
async fn skill_look(
    here: &Arc<dyn Here>,
    a: &Ask<'_>,
    table: &Table,
    remote: &dyn Remote,
) -> Result<(Vec<SkillSourceFile>, SkillPlan), Said> {
    let read = look_one::<SkillReadCmd>(
        here,
        a.from.as_deref(),
        &SkillReadReq {
            name: a.name.to_string(),
            project: project_arg(&a.at_from),
            agent: a.agent.clone(),
        },
        table,
        remote,
    )
    .await?;
    let source = source_files(&read);
    let plan = look_one::<SkillPlanCmd>(
        here,
        a.to.as_deref(),
        &SkillPlanReq {
            name: a.name.to_string(),
            source: source.clone(),
            project: project_arg(&a.at_to),
            take: None,
            overwrite: None,
            agent: a.agent.clone(),
        },
        table,
        remote,
    )
    .await?;
    Ok((source, plan))
}

/// MCP 两跳：来源交那一条（空位）、被写那台判。
async fn mcp_look(
    here: &Arc<dyn Here>,
    a: &Ask<'_>,
    table: &Table,
    remote: &dyn Remote,
) -> Result<(McpSource, McpPreview), Said> {
    let src = look_one::<McpSourceCmd>(
        here,
        a.from.as_deref(),
        &McpSourceReq {
            name: a.name.to_string(),
            at: a.at_from.clone(),
            agent: a.agent.clone(),
        },
        table,
        remote,
    )
    .await?;
    let pre = look_one::<McpPreviewCmd>(
        here,
        a.to.as_deref(),
        &McpPreviewReq {
            name: a.name.to_string(),
            at: a.at_to.clone(),
            def: src.def.clone(),
            agent: a.agent.clone(),
        },
        table,
        remote,
    )
    .await?;
    Ok((src, pre))
}

/// skill 的确认卡：写哪几个 · 可疑项 · 装不了的原因（来源读不出原文 · 这台那一份盖不了 · 非文本）。
fn skill_card(a: &Ask<'_>, source: &[SkillSourceFile], plan: &SkillPlan) -> ExtCard {
    let to = machine_name(a.to.as_deref());
    let writes: Vec<String> = plan
        .rows
        .iter()
        .filter(|r| r.state == "new" || r.state == "differs")
        .map(|r| r.path.clone())
        .collect();
    let mut suspects = Vec::new();
    let mut stop = None;
    for r in &plan.rows {
        for s in &r.suspects {
            suspects.push(format!(
                "{}{}",
                copy_text("beExt.card.fileLead", &[("path", &r.path)]),
                super::ext::suspect_said(&s.kind, "", &s.value, s.there.as_deref(), &to)
            ));
            if s.kind == "binary" && stop.is_none() {
                stop = Some(copy_text("beExt.card.binary", &[("path", &r.path)]));
            }
        }
        if let Some(why) = &r.blocked {
            stop.get_or_insert_with(|| {
                copy_text("beExt.card.blocked", &[("path", &r.path), ("why", why)])
            });
        }
    }
    if let Some(p) = source.iter().find(|f| f.text.is_none()) {
        stop.get_or_insert_with(|| copy_text("beExt.card.binary", &[("path", &p.path)]));
    }
    ExtCard {
        kind: a.kind,
        name: a.name.to_string(),
        path: plan.dir.clone(),
        unchanged: writes.is_empty(),
        writes,
        suspects,
        stop,
        config: None,
        slots: Vec::new(),
        tokens: ExtTokens {
            source: token_of(&json!(source)),
            target: Some(token_of(&json!(plan.target))),
        },
    }
}

fn mcp_card(a: &Ask<'_>, src: &McpSource, pre: &McpPreview) -> ExtCard {
    let to = machine_name(a.to.as_deref());
    let mut suspects: Vec<String> = pre
        .suspects
        .iter()
        .map(|s| super::ext::suspect_said(&s.kind, &s.field, &s.value, s.there.as_deref(), &to))
        .collect();
    if a.at_to == ExtLoc::User {
        // 全局 = 这台各账号共用的那一份：卡上说清删除只有一条路、什么时候用上。
        suspects.push(copy_text("beExt.card.sharedDeleteHere", &[]));
        suspects.push(copy_text("beExt.card.sharedNewSessions", &[]));
    }
    ExtCard {
        kind: ExtKind::Mcp,
        name: a.name.to_string(),
        unchanged: pre.state == "same" && pre.slots.is_empty(),
        writes: vec![pre.path.clone()],
        path: pre.path.clone(),
        suspects,
        stop: None,
        config: serde_json::to_string_pretty(&json!({ a.name: pre.def })).ok(),
        slots: pre.slots.clone(),
        tokens: ExtTokens {
            source: src.token.clone(),
            target: pre.target.clone(),
        },
    }
}

/// 自带的那一套（ccm skill）：不从别的机器拿 —— 被写那台用它自己二进制里那一套装（`ccm-skill-state` / `ccm-skill-install`）。
async fn builtin_look(
    here: &Arc<dyn Here>,
    a: &Ask<'_>,
    table: &Table,
    remote: &dyn Remote,
) -> Result<CcmSkillState, Said> {
    look_one::<CcmSkillStateCmd>(here, a.to.as_deref(), &NoArgs {}, table, remote).await
}

/// 自带的那一套的确认卡：写哪几个（内容会变的）· 那台已有的那几份 ⇒ 装之前整个改名留作备份 · 手拷的旧名还在 ⇒ 需手动删。
fn builtin_card(a: &Ask<'_>, st: &CcmSkillState) -> ExtCard {
    let writes = st.writes.clone();
    let mut suspects = Vec::new();
    if !st.existing.is_empty() {
        suspects.push(copy_text(
            "beExt.card.builtinBackup",
            &[("names", &st.existing.join(&copy_text("kit.text.sep", &[])))],
        ));
    }
    if !st.retired.is_empty() {
        suspects.push(copy_text(
            "beExt.card.retiredSkills",
            &[("paths", &st.retired.join(&copy_text("kit.text.sep", &[])))],
        ));
    }
    ExtCard {
        kind: a.kind,
        name: a.name.to_string(),
        path: st.dest.clone(),
        unchanged: writes.is_empty(),
        writes,
        suspects,
        stop: None,
        config: None,
        slots: Vec::new(),
        tokens: ExtTokens {
            source: st.version.clone(),
            target: Some(token_of(&json!(st))),
        },
    }
}

/// `ext-hub-preview {kind, name, from, to, scope}` → 确认卡（[`ExtCard`]）。只读。
pub(crate) async fn ext_preview(
    reg: &[crate::agents::Adapter],
    here: &Arc<dyn Here>,
    args: &Value,
    table: &Table,
    remote: &dyn Remote,
) -> Result<ExtCard, Said> {
    let a = ask_of(reg, args)?;
    if is_builtin(a.kind, a.name, a.agent.as_ref()) {
        let st = builtin_look(here, &a, table, remote).await?;
        return Ok(builtin_card(&a, &st));
    }
    Ok(match a.kind {
        // 别的插件经那一家自己的命令装（[`ask_of`] 已拒掉没声明插件那一格的家）：卡上说被写那台跑哪一行。
        ExtKind::Plugin if !super::ext::is_release(a.kind, a.name, a.agent.as_ref()) => {
            plugin_card(reg, &a)?
        }
        // 自己发版的插件：整个目录照 skill 拷。
        ExtKind::Skill | ExtKind::Plugin => {
            let (source, plan) = skill_look(here, &a, table, remote).await?;
            skill_card(&a, &source, &plan)
        }
        ExtKind::Mcp => {
            let (src, pre) = mcp_look(here, &a, table, remote).await?;
            mcp_card(&a, &src, &pre)
        }
    })
}

/// 来源那一条上那一家的写法；没有（旧对端）⇒ 拒、照实说列不出（同表上那一句）。
fn plugin_key<'a>(a: &Ask<'a>) -> Result<&'a str, Said> {
    a.key
        .ok_or_else(|| Said::new("refused", copy_text("beExt.plugin.unlisted", &[])))
}

/// 经那一家自己的命令装的插件那张卡：落点写被写那台要跑的那一行（交那一家的写法），记号只认名字（装前那台有没有它由那台的命令自己判）。
fn plugin_card(reg: &[crate::agents::Adapter], a: &Ask<'_>) -> Result<ExtCard, Said> {
    Ok(ExtCard {
        kind: a.kind,
        name: a.name.to_string(),
        path: super::plugin_exec::install_line(reg, a.agent.as_ref(), plugin_key(a)?)?,
        writes: vec![a.name.to_string()],
        unchanged: false,
        suspects: Vec::new(),
        stop: None,
        config: None,
        slots: Vec::new(),
        tokens: ExtTokens {
            source: token_of(&json!({ "plugin": a.name })),
            target: None,
        },
    })
}

fn changed_since() -> Said {
    Said::new("stale", copy_text("beExt.apply.changed", &[]))
}

/// 装一台：`{kind, name, from, to, scope}` ＋ 那张卡上的记号 ＋ 用户填的值（`{field: {key: 值}}`；`None` ⇒ 没填）→ [`ExtDone`]。
/// 两头都再看一次：记号对不上 ⇒ `stale`、一个字节不写。
pub(crate) async fn ext_apply(
    reg: &[crate::agents::Adapter],
    here: &Arc<dyn Here>,
    args: &Value,
    tokens: &ExtTokens,
    fill: Option<&Fill>,
    table: &Table,
    remote: &dyn Remote,
) -> Result<ExtDone, Said> {
    let a = ask_of(reg, args)?;
    let done = match a.kind {
        _ if is_builtin(a.kind, a.name, a.agent.as_ref()) => {
            let st = builtin_look(here, &a, table, remote).await?;
            if builtin_card(&a, &st).tokens != *tokens {
                return Err(changed_since());
            }
            let out =
                ask_one::<CcmSkillInstallCmd>(here, a.to.as_deref(), &NoArgs {}, table, remote)
                    .await?;
            let note: Vec<String> = [
                (!out.backups.is_empty()).then(|| {
                    copy_text(
                        "beExt.done.builtinBackup",
                        &[("path", &out.backups.join(&copy_text("kit.text.sep", &[])))],
                    )
                }),
                (!out.retired.is_empty()).then(|| {
                    copy_text(
                        "beExt.card.retiredSkills",
                        &[("paths", &out.retired.join(&copy_text("kit.text.sep", &[])))],
                    )
                }),
                out.record_failed,
            ]
            .into_iter()
            .flatten()
            .collect();
            ExtDone {
                path: out.dest,
                changed: out.written,
                note: (!note.is_empty()).then(|| note.join(" ")),
            }
        }
        // 卡上的记号只认名字（装前那台有没有它由那台的命令判）⇒ 不比记号，照问被写那台一跳（交那一家的写法）。
        ExtKind::Plugin if !super::ext::is_release(a.kind, a.name, a.agent.as_ref()) => {
            ask_one::<PluginInstallCmd>(
                here,
                a.to.as_deref(),
                &PluginInstallReq {
                    name: plugin_key(&a)?.to_string(),
                    agent: a.agent.clone(),
                },
                table,
                remote,
            )
            .await?
        }
        ExtKind::Skill | ExtKind::Plugin => {
            let (source, plan) = skill_look(here, &a, table, remote).await?;
            let card = skill_card(&a, &source, &plan);
            if card.tokens != *tokens {
                return Err(changed_since());
            }
            if let Some(why) = card.stop {
                return Err(Said::new("refused", why));
            }
            let overwrite: Vec<String> = plan
                .rows
                .iter()
                .filter(|r| r.state == "differs")
                .map(|r| r.path.clone())
                .collect();
            let out = ask_one::<SkillApplyCmd>(
                here,
                a.to.as_deref(),
                &SkillApplyReq {
                    name: a.name.to_string(),
                    project: project_arg(&a.at_to),
                    source,
                    target: plan.target,
                    take: Some(card.writes),
                    overwrite: Some(overwrite),
                    agent: a.agent.clone(),
                },
                table,
                remote,
            )
            .await?;
            let mut note: Vec<String> = Vec::new();
            if !out.chmod_failed.is_empty() {
                note.push(copy_text(
                    "beExt.done.chmodFailed",
                    &[("list", &out.chmod_failed.join(", "))],
                ));
            }
            note.extend(out.record_failed);
            ExtDone {
                path: out.dir,
                changed: out.written,
                note: (!note.is_empty()).then(|| note.join(" ")),
            }
        }
        ExtKind::Mcp => {
            let (src, pre) = mcp_look(here, &a, table, remote).await?;
            let card = mcp_card(&a, &src, &pre);
            if card.tokens != *tokens {
                return Err(changed_since());
            }
            let out = ask_one::<McpApplyCmd>(
                here,
                a.to.as_deref(),
                &McpApplyReq {
                    name: a.name.to_string(),
                    at: a.at_to.clone(),
                    def: pre.def,
                    fill: fill.cloned(),
                    target: pre.target,
                    agent: a.agent.clone(),
                },
                table,
                remote,
            )
            .await?;
            ExtDone {
                path: out.path,
                changed: if out.written {
                    vec![a.name.to_string()]
                } else {
                    Vec::new()
                },
                note: out.record_failed,
            }
        }
    };
    Ok(done)
}

// ═══════════════════════════════════════════════════════════════════════════
// 一次装到几台（`ext-hub-preview` / `ext-hub-apply` 收一组机器）：落点取交集 · 要填格并成一份 · 各台各自结局
// ═══════════════════════════════════════════════════════════════════════════

/// 勾上的一台：那一格的「装到…」（表里那台那一格；没有 ⇒ 那台装不了，逐台说）。
#[derive(Debug, Clone)]
pub(crate) struct Pick {
    pub to: Option<String>,
    pub name: String,
    pub bring: Option<ExtBring>,
}

/// 那一组的落点与各台。
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    /// 各台能装的各处并起来：每一处只有勾上的每台都能装才可选（不行的照列、说第一台为什么不行）。
    pub places: Vec<ExtTarget>,
    /// 共用的那一处：要的那一处对每台都行就用它；否则第一台建议的那一处（对每台都行时）；再否则第一处对每台都行的；都没有 ⇒ `None`。
    pub place: Option<ExtLoc>,
    pub picks: Vec<Pick>,
    /// 规整后的家（默认那一家 ⇒ 缺）：各台那一跳照它带。
    pub agent: Option<cmd_wire::AgentKind>,
    /// 那一行的来源键（插件：那一家的写法，装那一跳交它）；行上没有 ⇒ 缺。
    pub source: Option<String>,
}

/// 那张表（`ext-list` 同一份）⇒ 那一组的落点与各台。**纯函数**，判定只在这里。
pub(crate) fn plan_many(
    reg: &[crate::agents::Adapter],
    list: &ExtList,
    agent: Option<&cmd_wire::AgentKind>,
    kind: ExtKind,
    name: &str,
    source: Option<&str>,
    to: &[Option<String>],
    want: Option<ExtLoc>,
) -> Result<Plan, Said> {
    if to.is_empty() {
        return Err(bad("`to` must list at least one machine"));
    }
    // 家先规整（行上默认那一家记成缺；认不出 ⇒ `bad_args`），再照（种类, 名字, 家, 来源键）找那一行。
    let agent = super::skill_install::family_of(reg, agent)?;
    let row = list
        .rows
        .iter()
        .find(|r| {
            r.kind == kind
                && r.name == name
                && r.agent == agent
                && r.source.as_ref().and_then(|s| s.key.as_deref()) == source
        })
        .ok_or_else(|| Said::new("missing", copy_text("beExt.many.noRow", &[("name", name)])))?;
    let picks: Vec<Pick> = to
        .iter()
        .map(|t| {
            let col = list.machines.iter().position(|m| match t {
                None => m.here,
                Some(k) => m.key.as_deref() == Some(k.as_str()),
            });
            // 表里那一台的 `name` 已是成品（本机经 `machine_word`，`ext.rs::columns`）。
            let name = col
                .map(|i| list.machines[i].name.clone())
                .unwrap_or_else(|| machine_name(t.as_deref()));
            Pick {
                to: t.clone(),
                name,
                bring: col
                    .and_then(|i| row.cells.get(i))
                    .and_then(|c| c.bring.clone()),
            }
        })
        .collect();
    let mut places: Vec<ExtTarget> = Vec::new();
    for p in &picks {
        for t in p.bring.iter().flat_map(|b| b.targets.iter()) {
            if !places.iter().any(|x| x.at == t.at) {
                places.push(ExtTarget {
                    at: t.at.clone(),
                    ok: true,
                    note: None,
                });
            }
        }
    }
    for x in &mut places {
        for p in &picks {
            let hit = p
                .bring
                .as_ref()
                .and_then(|b| b.targets.iter().find(|t| t.at == x.at));
            let why = match hit {
                Some(t) if t.ok => None,
                Some(t) => Some(t.note.clone().unwrap_or_default()),
                None => Some(copy_text("beExt.many.notThere", &[("machine", &p.name)])),
            };
            if let Some(w) = why {
                x.ok = false;
                if x.note.is_none() {
                    x.note = Some(w);
                }
            }
        }
    }
    let ok_all = |at: &ExtLoc| places.iter().any(|x| x.ok && x.at == *at);
    let place = want
        .filter(|w| ok_all(w))
        .or_else(|| {
            picks
                .iter()
                .find_map(|p| p.bring.as_ref())
                .map(|b| b.scope.to.clone())
                .filter(|w| ok_all(w))
        })
        .or_else(|| places.iter().find(|x| x.ok).map(|x| x.at.clone()));
    Ok(Plan {
        places,
        place,
        picks,
        agent,
        source: source.map(str::to_string),
    })
}

/// 几张卡的要填格并成一份：每格一次，`kept` ＝ 哪几台那一格已经有值（不填就沿用）。**纯函数**。
pub(crate) fn merge_slots(cards: &[(String, &ExtCard)]) -> Vec<HubSlot> {
    let mut out: Vec<HubSlot> = Vec::new();
    for (name, c) in cards {
        for s in &c.slots {
            let i = match out
                .iter()
                .position(|o| o.field == s.field && o.key == s.key)
            {
                Some(i) => i,
                None => {
                    out.push(HubSlot {
                        field: s.field.clone(),
                        key: s.key.clone(),
                        kept: Vec::new(),
                    });
                    out.len() - 1
                }
            };
            if s.kept {
                out[i].kept.push(name.clone());
            }
        }
    }
    out
}

/// 会写的文件那一行（给人看）：MCP ＝ 那份配置文件 ＋ 那一个键；skill ＝ 那个目录 ＋ 目录里要写的几个。**纯函数**。
pub(crate) fn files_of(c: &ExtCard) -> Vec<String> {
    match c.kind {
        ExtKind::Mcp => vec![format!("{} · mcpServers", c.path)],
        ExtKind::Skill | ExtKind::Plugin => {
            vec![format!("{} · {}", c.path, c.writes.join(", "))]
        }
    }
}

/// 一台那一跳的参数（与单台那一对同形）。插件另带表那一行的来源键（[`Plan::source`]：那一家的写法，装那一行交它）；
/// 行上没有（旧对端 · 别的种类）⇒ `null`（插件那一跳不发）。
fn ask_for(
    key: Option<&str>,
    kind: ExtKind,
    name: &str,
    agent: Option<&cmd_wire::AgentKind>,
    p: &Pick,
    b: &ExtBring,
    place: &ExtLoc,
) -> Value {
    json!({
        "kind": kind,
        "name": name,
        "key": key,
        "agent": agent,
        "from": b.from,
        "to": p.to,
        "scope": {"from": b.scope.from, "to": place},
    })
}

/// 勾上的几台：空的不行、键不许是空串（`null` = 这台自己）。
fn picked(to: &[Option<String>]) -> Result<(), Said> {
    if to.iter().any(|t| t.as_deref() == Some("")) {
        return Err(bad("`to` entries must be a machine key or null"));
    }
    Ok(())
}

/// 一台没成那一行的两格：`error` 是那一句（给人看，不带原话）；`detail` 进那一行的复制详情 ——
/// 那台写好的详情在 ⇒ 照它、原话那一项它没有才补进去；不在 ⇒ 原话（契约错的诊断就在原话里）。
fn said_of(s: Said) -> (String, Option<String>) {
    let detail = s.copy_detail();
    (s.said, detail)
}

/// 目录那一份的读口（生产 = `asset_catalog::answer_current` 带上那份写句柄，由命令表那扇门递进来）；`Sync` ⇒ 跨 await 送得出去。
pub(crate) type CurrentFn<'a> =
    &'a (dyn Fn(bool) -> Result<(super::asset_catalog::Catalog, Vec<String>), Said> + Sync);

/// 那张表现拼一次（`ext-list` 同一份目录 ＋ 可达表）；目录那一份由命令表那扇门递进来（同 `ext-list`）。
fn current_list(table: &Table, current: CurrentFn<'_>) -> Result<ExtList, Said> {
    let (cat, _) = current(false)?;
    Ok(super::ext::table(&cat, &super::ext::reach_of(table)))
}

/// `ext-hub-preview {kind, name, to: [机器…], place?}` → [`HubPreview`]。只读。
pub async fn ext_preview_many(
    here: &Arc<dyn Here>,
    req: &HubReq,
    table: &Table,
    remote: &dyn Remote,
    current: CurrentFn<'_>,
) -> Result<HubPreview, Said> {
    let (kind, name) = (req.kind, req.name.as_str());
    picked(&req.to)?;
    let list = current_list(table, current)?;
    let plan = plan_many(
        crate::agents::REGISTRY,
        &list,
        req.agent.as_ref(),
        kind,
        name,
        req.source.as_deref(),
        &req.to,
        req.place.clone(),
    )?;
    let mut machines = Vec::new();
    let mut cards: Vec<(String, ExtCard)> = Vec::new();
    for p in &plan.picks {
        let got = match (&p.bring, &plan.place) {
            (None, _) => Err(Said::new(
                "refused",
                copy_text("beExt.many.noBring", &[("machine", &p.name)]),
            )),
            (Some(_), None) => Err(Said::new("refused", copy_text("beExt.many.noPlace", &[]))),
            (Some(b), Some(place)) => {
                let ask = ask_for(
                    plan.source.as_deref(),
                    kind,
                    name,
                    plan.agent.as_ref(),
                    p,
                    b,
                    place,
                );
                ext_preview(crate::agents::REGISTRY, here, &ask, table, remote).await
            }
        };
        match got {
            Ok(card) => {
                machines.push(HubMachineCard {
                    to: p.to.clone(),
                    name: p.name.clone(),
                    files: files_of(&card),
                    card: Some(card.clone()),
                    error: None,
                    detail: None,
                });
                cards.push((p.name.clone(), card));
            }
            Err(e) => {
                let (said, detail) = said_of(e);
                machines.push(HubMachineCard {
                    to: p.to.clone(),
                    name: p.name.clone(),
                    card: None,
                    files: Vec::new(),
                    error: Some(said),
                    detail,
                })
            }
        }
    }
    let refs: Vec<(String, &ExtCard)> = cards.iter().map(|(n, c)| (n.clone(), c)).collect();
    Ok(HubPreview {
        places: plan.places,
        place: plan.place,
        slots: merge_slots(&refs),
        machines,
    })
}

/// 那一台那张卡要的几格：取共用那一份里填了的（空的不交 ⇒ 沿用那台已有的）。
fn fill_for(card: &ExtCard, fill: &Fill) -> Fill {
    let mut mine = Fill::new();
    for s in &card.slots {
        if let Some(v) = fill
            .get(&s.field)
            .and_then(|f| f.get(&s.key))
            .filter(|v| !v.is_empty())
        {
            mine.entry(s.field.clone())
                .or_default()
                .entry(s.key.clone())
                .or_insert_with(|| v.clone());
        }
    }
    mine
}

/// `ext-hub-apply {kind, name, to: [机器…], place, tokens: {机器: 记号}, fill}` → [`HubApplied`]。
/// 各台照它那张卡装（值取共用那一份里那张卡要的几格；没填的不交 ⇒ 沿用那台已有的）；一台没成不挡别台。
pub async fn ext_apply_many(
    here: &Arc<dyn Here>,
    req: &HubApplyReq,
    table: &Table,
    remote: &dyn Remote,
    current: CurrentFn<'_>,
) -> Result<HubApplied, Said> {
    let (kind, name, want) = (req.kind, req.name.as_str(), req.place.clone());
    picked(&req.to)?;
    let list = current_list(table, current)?;
    let plan = plan_many(
        crate::agents::REGISTRY,
        &list,
        req.agent.as_ref(),
        kind,
        name,
        req.source.as_deref(),
        &req.to,
        want.clone(),
    )?;
    let mut machines = Vec::new();
    for p in &plan.picks {
        let key = p.to.clone().unwrap_or_default();
        let done = match (&p.bring, &plan.place) {
            (Some(b), Some(place)) if want.as_ref() == Some(place) => {
                // 界面交回的记号里没有这台（看卡时它没出卡）⇒ 这台的卡没被看过：同「又有变动」，重看再装。
                match req.tokens.get(&key) {
                    None => Err(changed_since()),
                    Some(tokens) => {
                        async {
                            let ask = ask_for(
                                plan.source.as_deref(),
                                kind,
                                name,
                                plan.agent.as_ref(),
                                p,
                                b,
                                place,
                            );
                            let card =
                                ext_preview(crate::agents::REGISTRY, here, &ask, table, remote)
                                    .await?;
                            let fill = fill_for(&card, &req.fill);
                            ext_apply(
                                crate::agents::REGISTRY,
                                here,
                                &ask,
                                tokens,
                                Some(&fill),
                                table,
                                remote,
                            )
                            .await
                        }
                        .await
                    }
                }
            }
            (None, _) => Err(Said::new(
                "refused",
                copy_text("beExt.many.noBring", &[("machine", &p.name)]),
            )),
            _ => Err(changed_since()),
        };
        machines.push(done_row(p.to.clone(), p.name.clone(), done));
    }
    Ok(HubApplied { machines })
}

/// 一台那一行：成了 ⇒ `done`；没成 ⇒ 那一句 ＋ 复制详情。码 `unsure` ⇒ `unsure` 为真（那台做没做说不清）、`error` 是写好的整句：
/// 读的那几问断了已在 [`look_one`] 换成 `unreachable`，还是 `unsure` 的只能是写那一问写出去之后断。
pub(crate) fn done_row(
    to: Option<String>,
    name: String,
    done: Result<ExtDone, Said>,
) -> HubMachineDone {
    match done {
        Ok(d) => HubMachineDone {
            to,
            name,
            done: Some(d),
            error: None,
            detail: None,
            unsure: false,
        },
        Err(e) => {
            let unsure = e.code.as_deref() == Some(crate::dial::remote_ask::UNSURE);
            let (said, detail) = said_of(e);
            // 说不清那一行整句在这里写好（界面照摆，不再套「安装失败」）。
            let said = if unsure {
                copy_text("beExt.many.unsure", &[("machine", &name), ("said", &said)])
            } else {
                said
            };
            HubMachineDone {
                to,
                name,
                done: None,
                error: Some(said),
                detail,
                unsure,
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/assets/hub_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/assets/hub_inner_wire_tests.rs"]
mod inner_wire_tests;
