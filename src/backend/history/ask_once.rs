//! ★ 问一句：用某一家的某个号起一次性会话问一句、回它答的那段字。实现只这一处。
//!
//! - **怎么起**：本程序当 ccm 跑 `<那一形的 args> <那一档的参数>` ＋ [`ccm_tail`]，那一句只经 stdin、不进 argv；
//!   参数 · 档名翻成哪个模型 · 回话怎么读都住适配层（[`crate::agents::once_of`]），这里不认家名、不认模型名。
//! - **不出记录 · 不进历史**：那一形自己不落会话记录；工作目录是家里不出会话的目录（[`hidden_work_dir`]）。
//! - **不轮换 · 记账**：`--no-rotation` 钉住号；这里不写额度账。那一家声明了默认上游、本机中转在跑时，ccm 照常把它指到中转，
//!   中转照每一发记在点名的号名下；中转不在 ⇒ 这一发照样问，只是不进额度账。
//! - 住 `history` 这个包：它在依赖次序上排在 accounts 底下，accounts（开窗）能直接引；control 之上的功能经 `control/sessions/public.rs` 转出的那一行用。

use crate::common::said::Said;
use crate::platform::child::{Child, ChildFail, Deadline};
use crate::platform::fs::{Own, OwnPath};
use copy_core::copy_text;

/// 哪一档。只有一档：那一家最便宜的那一档（翻成哪个模型照适配层）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Cheap,
}

/// 问哪一句：哪一家（路由名，`claude-code` 一类）· 号（账号库里的号名；`None` ＝ 这台本来那一份登录）· 哪一档 · 那一句 · 期限（到期杀整组）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskOnce<'a> {
    pub route: &'a str,
    pub account: Option<&'a str>,
    pub tier: Tier,
    pub prompt: &'a str,
    pub deadline: Deadline,
}

/// 报错原话里带它的输出至多这么多个字（截了接「…」）。
const SAID_CHARS: usize = 200;

/// 判据交了 `PATH` 时到那里面找的 ccm 的名字。
const CCM: &str = "ccm";

/// ★ 家里不出会话的目录（数据目录底下一层，没有就经写句柄建；只在这里建）。家推不出来 · 建不了 ⇒ `io_failed`。
pub fn hidden_work_dir(own: &Own) -> Result<OwnPath, Said> {
    let cwd = own
        .path(crate::common::own_dir::HIDDEN_WORK_DIR)
        .map_err(|_| Said::new("io_failed", copy_text("beAskOnce.workDir.noHome", &[])))?;
    own.ensure_dir(&cwd).map_err(|e| {
        crate::common::said::Said::new(
            "io_failed",
            copy_text(
                "beAskOnce.workDir.failed",
                &[("why", &copy_core::io_reason(e.kind()))],
            ),
        )
        .and_raw(Some(&e.to_string()))
    })?;
    Ok(cwd)
}

/// ★ 交给 ccm 那一行的右半截（只在这里拼）：`-- --ccm-agent <kind> --account <号>（None ⇒ --base）--cwd <目录> --no-rotation`；
/// `kind` 照注册表 `reg` 由路由名 `route` 认出（只在这里认）。
/// 每一家都钉号不轮换（怎么钉照那一家的绑号形，ccm 办）：这一发只走这个号，用量记在它名下。
pub fn ccm_tail(
    reg: &[crate::agents::Adapter],
    route: &str,
    account: Option<&str>,
    cwd: &std::path::Path,
) -> Vec<std::ffi::OsString> {
    use crate::wire::ccm_line::argv::flag;
    let kind = crate::agents::kind_of_route_among(reg, route);
    let mut v: Vec<std::ffi::OsString> = [flag::END, flag::AGENT, kind].map(Into::into).into();
    match account {
        Some(a) => v.extend([flag::ACCOUNT, a].map(Into::into)),
        None => v.push(flag::BASE.into()),
    }
    v.push(flag::CWD.into());
    v.push(cwd.into());
    v.push(flag::NO_ROTATION.into());
    v
}

/// ★ 当 ccm 的那个程序（连垫在最前面的参数）：给了 `path` ⇒ 只在那一份 `PATH` 里找 `ccm`（判据放假 ccm 的目录，不退回本进程的 PATH）；
/// 没给 ⇒ 本程序。找不到 · 取不到 ⇒ `failed`，句子由 `failed` 拿原因词写。「问一句」与查额度那一发共用。
pub fn ccm_program(
    path: Option<&str>,
    failed: &dyn Fn(&str) -> String,
) -> Result<(std::ffi::OsString, Vec<std::ffi::OsString>), Said> {
    match path {
        Some(p) => {
            crate::platform::shell::agent_launch_in(CCM, Some(p), None, cfg!(windows), &|f| {
                f.is_file()
            })
            .map(|at| (at.program, at.lead))
            .map_err(|why| crate::common::said::Said::new("failed", failed(&why)))
        }
        None => std::env::current_exe()
            .map(|me| (me.into_os_string(), Vec::new()))
            .map_err(|e| {
                crate::common::said::Said::new(
                    "failed",
                    crate::platform::child::spawn_said(&e, failed),
                )
            }),
    }
}

/// ★ 退出码非零时的原话：`exit <码>: <标准错误第一行，没有 ⇒ 标准输出第一行>`（截到 [`SAID_CHARS`] 个字）。进复制详情，不上句子。
pub fn exit_raw(code: Option<i32>, stdout: &str, stderr: &str) -> String {
    let code = code.map_or_else(|| "-".to_string(), |c| c.to_string());
    let said = copy_core::clip(
        copy_core::first_line(stderr)
            .or_else(|| copy_core::first_line(stdout))
            .unwrap_or(""),
        SAID_CHARS,
    );
    format!("exit {code}: {said}")
}

/// 路由 `route` 那一家没有「问一句」那一形时的那一句：照 `registry` 说那一家的叫法（认不出 ⇒ 照实那一句，不露路由名）。
pub fn unsupported_among(registry: &[crate::agents::Adapter], route: &str) -> Said {
    crate::common::said::Said::new(
        "unsupported",
        copy_text(
            "beAskOnce.agent.unsupported",
            &[(
                "agent",
                &crate::agents::family_said_among(
                    registry,
                    crate::agents::kind_of_route_among(registry, route),
                ),
            )],
        ),
    )
}

/// ★ 问一句：那一家的「问一句」那一形照注册表找；回它答的那段字。
pub fn ask_once(own: &Own, ask: &AskOnce<'_>) -> Result<String, Said> {
    let face = crate::agents::route_named(ask.route)
        .and_then(crate::agents::once_of)
        .ok_or_else(|| unsupported_among(crate::agents::REGISTRY, ask.route))?;
    ask_once_by(crate::agents::REGISTRY, own, &face, ask, None)
}

/// 照 `face` 那一形问一句（判据拿不进注册表的那一家直接交它那一形与一张替身注册表）；
/// `path`：到那一份 `PATH` 里找 ccm（判据交一个放着假 ccm 的目录；生产 `None` ＝ 本程序当 ccm）。
pub fn ask_once_by(
    reg: &[crate::agents::Adapter],
    own: &Own,
    face: &crate::agents::OnceFace,
    ask: &AskOnce<'_>,
    path: Option<&str>,
) -> Result<String, Said> {
    let cwd = hidden_work_dir(own)?;
    let failed = |why: &str| copy_text("beAskOnce.run.failed", &[("why", why)]);
    let (me, lead) = ccm_program(path, &failed)?;
    let tiered = match ask.tier {
        Tier::Cheap => face.cheap,
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "问一句：起本二进制自己当 ccm 跑那一家适配层登记的一次性会话（点名号 · 不轮换 · 不落记录 · 经本机中转，argv 不过 shell，那一句只从 stdin 进，期限由调用方给）；不许加第二种用途"
    )]
    let mut child = crate::common::tmux_utf8::unnested(
        Child::new(me)
            .args(lead)
            .args(face.args.iter().chain(tiered))
            .args(ccm_tail(reg, ask.route, ask.account, cwd.as_path()))
            .current_dir(cwd.as_path()),
    );
    for (k, v) in face.env_set {
        child = child.env(k, v);
    }
    let out = child
        .stdin_bytes(ask.prompt.as_bytes().to_vec())
        .run(ask.deadline)
        .map_err(|e: ChildFail| {
            let (code, said) = e.into_cmd_said("failed", failed);
            crate::common::said::Said::new(code, said)
        })?;
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    if !out.status.success() {
        return Err(
            crate::common::said::Said::new("failed", copy_text("beAskOnce.run.exit", &[]))
                .and_raw(Some(&exit_raw(out.status.code(), &stdout, &stderr))),
        );
    }
    (face.read)(&stdout).map_err(|why| {
        crate::common::said::Said::new("unreadable", copy_text("beAskOnce.reply.unreadable", &[]))
            .and_raw(Some(&why))
    })
}

#[cfg(test)]
#[path = "../../../tests/backend/history/ask_once_tests.rs"]
mod tests;
