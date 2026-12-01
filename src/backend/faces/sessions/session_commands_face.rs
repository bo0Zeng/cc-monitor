//! 帧面 `session-commands` 的宿主壳：一条会话能用的斜杠命令与 Skill（［+］面板 · 输入框打 `/` 那一份）。
//! 内置几条由适配层声明；住文件里的按那条会话的项目目录与它用的号的配置目录现扫（目录名 · 认法住适配层）；每格的字由这里写好。

use crate::agents::AssetFace;
use crate::common::said::Said;
use crate::wire::typed::{self, Command};
use copy_core::copy_text;
use std::path::{Path, PathBuf};

/// `session-commands` 的入参：线上形住 `cmd-wire::session`（名字与回包挂在 `cmd_wire::Call` 上）。
pub use cmd_wire::sessions::session::SessionCommandsReq;

/// `session-commands` 的回包与它引到的几样：线上形住 `cmd-wire::session`。
pub(crate) use cmd_wire::sessions::session::{
    CommandScope, SessionAct, SessionCommand, SessionCommands, SessionSkill,
};

typed::codes! {
    /// `session-commands` 的码。
    pub enum SessionCommandsErr {
        /// 这台找不到这条会话的记录。
        NoSuchSession = "no_such_session",
    }
}

/// `session-commands`：一条会话能用的命令与 Skill。阻塞档（读记录开头 · 扫几个目录）。
pub struct SessionCommandsCmd;

impl Command for SessionCommandsCmd {
    typed::by_call!(SessionCommandsReq);
    type Err = SessionCommandsErr;
}

impl crate::wire::typed::Handle for SessionCommandsCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: SessionCommandsReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<SessionCommands, SessionCommandsErr> {
        answer(&req).map_err(|f| typed::of_fail(f, SessionCommandsErr::NoSuchSession))
    }
}

/// 本机答这一条（`compose-hint` 拉本机那条会话的命令表也走这里）。
pub(crate) fn answer(req: &SessionCommandsReq) -> Result<SessionCommands, Said> {
    let home = crate::agents::local_homes();
    let at = crate::observe::query::locate::session_at(&home, &req.sid).map_err(|_| {
        crate::common::said::Said::new(
            "no_such_session",
            copy_text("beSessionCommands.session.noRecord", &[]),
        )
    })?;
    let registry = crate::agents::REGISTRY;
    let (kind, face) = asset_face_of(registry, &at);
    let record = at.file;
    let Some(face) = face else {
        let (compact, clear) = one_shots(kind);
        return Ok(SessionCommands {
            commands: Vec::new(),
            skills: Vec::new(),
            skills_slash: false,
            problems: Vec::new(),
            compact,
            clear,
            shell_prefix: shell_prefix(kind),
        });
    };
    let project = crate::agents::project_dir_among(registry, &record).map(PathBuf::from);
    let root = config_root_of(
        crate::accounts::launch_account_face::last_of(&req.sid).as_deref(),
        &crate::accounts::launch_account_face::list_of(kind),
        crate::agents::home_of_kind(kind).as_deref(),
        &cmd_wire::AgentKind::new(kind),
    );
    let mut out = match root {
        Some(root) => commands_of(kind, &face, project.as_deref(), &root),
        None => commands_of(kind, &face, project.as_deref(), Path::new("")),
    };
    (out.compact, out.clear) = one_shots(kind);
    out.shell_prefix = shell_prefix(kind);
    Ok(out)
}

/// 那一家的 shell 前缀（取注册表，[`crate::agents::shell_prefix_of`]）：`compose-hint` 照它判输入框的 shell 模式。
pub(crate) fn shell_prefix(kind: &str) -> Option<String> {
    crate::agents::shell_prefix_of(kind).map(str::to_string)
}

/// 按 sid 找到的那一条（`at`）那一家与它在 `registry` 里的资产面（没申报 ⇒ `None`）。
pub(crate) fn asset_face_of(
    registry: &[crate::agents::Adapter],
    at: &crate::agents::SessionAt,
) -> (&'static str, Option<AssetFace>) {
    (at.kind, crate::agents::asset_face_among(registry, at.kind))
}

/// 这条会话用哪个号的配置目录：照起会话「跟随」那一判（[`crate::control::sessions::launch::launch_account::pick`]，只认 `agent` 那一家的号）——
/// 上次用的号 → 这台默认号 → 账号 0（那一家自己的家，`zero`）。上次的号选不了 ⇒ 照没有上次的号再判一次
/// （这里只是挑扫哪份配置、不起会话，不拒）。
pub(crate) fn config_root_of(
    last: Option<&str>,
    list: &cmd_wire::accounts::AccountsList,
    zero: Option<&Path>,
    agent: &cmd_wire::AgentKind,
) -> Option<PathBuf> {
    use crate::control::sessions::launch::launch_account::{pick, AccountAsk, Settled};
    let follow = |last| pick(&AccountAsk::Follow, list, last, agent);
    match follow(last).or_else(|_| follow(None)) {
        Ok(Settled::Account(a)) if !a.config_dir.is_empty() => Some(PathBuf::from(a.config_dir)),
        _ => zero.map(Path::to_path_buf),
    }
}

/// 内置的一行：命令名 · 简介 · 要不要参数 · 先不先确认。
struct BuiltinRow {
    name: String,
    text: String,
    needs_args: bool,
    confirm: bool,
}

/// `kind` 那一家的内置那几行：先是注册表那两格派生的清空 · 压缩（[`one_shots`]：名字是那一句去掉 `/`，不是斜杠形 ⇒ 不出那一行；
/// 先不先确认就是那一格的），再是那一家申报的闭集（[`crate::agents::Builtin`]），简介 · 要不要参数都在这里写。
fn builtin_rows(kind: &str, face: &AssetFace) -> Vec<BuiltinRow> {
    let (compact, clear) = one_shots(kind);
    let row = |act: Option<SessionAct>, text: fn() -> String| {
        let act = act?;
        Some(BuiltinRow {
            name: act.say.strip_prefix('/')?.to_string(),
            text: text(),
            needs_args: false,
            confirm: act.confirm,
        })
    };
    let derived = [
        row(clear, || copy_text("beSessionCommands.builtin.clear", &[])),
        row(compact, || copy_text("mobPlus.row.compact", &[])),
    ]
    .into_iter()
    .flatten();
    let declared = face.builtin_commands.iter().map(|b| match b {
        crate::agents::Builtin::Init => BuiltinRow {
            name: "init".to_string(),
            text: copy_text("beSessionCommands.builtin.init", &[]),
            needs_args: false,
            confirm: false,
        },
        crate::agents::Builtin::Model => BuiltinRow {
            name: "model".to_string(),
            text: copy_text("beSessionCommands.builtin.model", &[]),
            needs_args: true,
            confirm: false,
        },
    });
    derived.chain(declared).collect()
}

/// 本体：内置 ＋ 那两处现扫的，写好字。`kind` ＝ 这条会话那一家（清空 · 压缩那两行照它的注册表那两格派生）。
pub(crate) fn commands_of(
    kind: &str,
    face: &AssetFace,
    project: Option<&Path>,
    root: &Path,
) -> SessionCommands {
    let seen = (face.session_scan)(project, root);
    let scope_text = |s: CommandScope| match s {
        CommandScope::Builtin => copy_text("beSessionCommands.scope.builtin", &[]),
        CommandScope::Project => copy_text("beSessionCommands.scope.project", &[]),
        CommandScope::User => copy_text("beSessionCommands.scope.user", &[]),
    };
    let builtin = builtin_rows(kind, face)
        .into_iter()
        .map(|b| SessionCommand {
            name: b.name,
            text: Some(b.text),
            scope: CommandScope::Builtin,
            scope_text: scope_text(CommandScope::Builtin),
            confirm: b.confirm,
            needs_args_text: b
                .needs_args
                .then(|| copy_text("beSessionCommands.mark.needsArgs", &[])),
            confirm_text: b
                .confirm
                .then(|| copy_text("beSessionCommands.mark.confirm", &[])),
        });
    let files = seen.commands.into_iter().map(|c| {
        let scope = if c.project {
            CommandScope::Project
        } else {
            CommandScope::User
        };
        SessionCommand {
            name: c.name,
            text: c.description,
            scope,
            scope_text: scope_text(scope),
            confirm: false,
            needs_args_text: c
                .needs_args
                .then(|| copy_text("beSessionCommands.mark.needsArgs", &[])),
            confirm_text: None,
        }
    });
    SessionCommands {
        commands: builtin.chain(files).collect(),
        skills: seen
            .skills
            .into_iter()
            .map(|s| SessionSkill {
                say: copy_text("beSessionCommands.skill.say", &[("name", &s.name)]),
                name: s.name,
                text: s.description,
            })
            .collect(),
        skills_slash: face.skills_slash,
        problems: seen.problems,
        compact: None,
        clear: None,
        shell_prefix: None,
    }
}

/// 那一家的两个一次性动作（压缩上下文 · 清空会话）：那一句取注册表（[`crate::agents::compact_request_of`] · [`crate::agents::clear_request_of`]）。
/// 压缩不先确认；清空先确认（原对话还在会话列表里，可确认框照样要：丢掉的是这条会话此刻的上下文）。
pub(crate) fn one_shots(kind: &str) -> (Option<SessionAct>, Option<SessionAct>) {
    let act = |say: &str, confirm: bool| SessionAct {
        say: say.to_string(),
        confirm,
    };
    (
        crate::agents::compact_request_of(kind).map(|s| act(s, false)),
        crate::agents::clear_request_of(kind).map(|s| act(s, true)),
    )
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/sessions/session_commands_face_tests.rs"]
mod tests;
