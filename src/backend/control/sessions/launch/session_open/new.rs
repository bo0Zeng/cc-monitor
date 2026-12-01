//! 新起那一支要的几样：分叉自哪 · 轮换用哪一份 · 起之前定 sid 那几下 · 失败信封的 `data` · 目录那一问（`session-open-dir`）。

use super::super::launch_account as la;
use super::super::session_batch::{carriers, Deps, NameBase, Standing};
use serde::{Deserialize, Serialize};

/// 哪一格不行（`data.field`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub enum OpenField {
    Agent,
    Command,
    Cwd,
    Account,
    Place,
    TmuxName,
}

/// 失败信封的 `data`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct OpenRefusal {
    /// 不行的那一格；整体的（起不来 · 分叉写不成 · 渲不出）⇒ `null`。
    pub field: Option<OpenField>,
    /// 选不了号（码 `account_unavailable`）⇒ 那一形；别的 ⇒ `null`。
    pub unavailable: Option<la::AccountUnavailable>,
}

/// 起之前定 sid 那几下（宿主给）：铸一个 sid（那一家认先定 sid 的新起都铸）· 这一条不进池子（`noRotation`）时起之前把那个会话记成「不轮换」· 起不成撤掉。
pub struct PreRotation<'a> {
    pub sid: &'a dyn Fn() -> String,
    pub write: &'a dyn Fn(&str, &str) -> Result<(), crate::common::said::Said>,
    pub forget: &'a dyn Fn(&str),
}

/// 写分支记录：`(源 sid, 消息 uuid)` ⇒ 新 sid；不成 ⇒ 码 ＋ 那一句。
pub type ForkWrite<'a> = &'a dyn Fn(&str, &str) -> Result<String, crate::common::said::Said>;

/// `~` / `~/…` ⇒ 这台的家目录下（界面显示的目录常写成 `~/…`）。家说不出 ⇒ 原样。
/// 工作目录要写成字（线上 · 终端那一行）：家名不是 UTF-8 ⇒ 照实拒，那一句只在 `platform::paths::expand_tilde_text` 说。
pub fn expand_home(cwd: &str, home: Option<&std::path::Path>) -> Result<String, String> {
    crate::platform::paths::expand_tilde_text(cwd, home)
}

/// 那一家起的时候收不收第一句（[`crate::agents::LaunchFace::first_prompt_arg`]）：不收 ⇒ 那句不行的话。
pub fn first_prompt_refused(face: &crate::agents::LaunchFace) -> Option<&'static str> {
    (!face.first_prompt_arg).then_some("this agent cannot take a first prompt at launch")
}

/// `session-open-dir` 的入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OpenDirReq {
    /// 工作目录（开头的 `~` 按这台的家目录读）。
    pub(crate) cwd: String,
    /// 分叉出来的那一条：源会话 sid（铸名按它此刻所在的终端名派生 `<…>-fork-cc`）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) fork_of: Option<String>,
}

/// `session-open-dir` 的应答。
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct DirChecked {
    /// 这个目录不在 ⇒ 写好的那一句（带用户敲的原样），两端照抄；在 ⇒ `null`。
    pub(crate) said: Option<crate::common::cells::Words>,
    /// 这台按自己的家目录写好的显示形（`~/…`），两端照抄。
    pub(crate) shown: String,
    /// 这台此刻会给它铸的终端名（没 tmux ⇒ `null`）。
    pub(crate) tmux_name: Option<String>,
}

crate::wire::typed::codes! {
    /// `session-open-dir` 自己没有别的码（`forkOf` 不是会话 id ⇒ `bad_args`）。
    pub enum OpenDirErr {}
}

/// `session-open-dir` 的本体：目录在不在 · 这台此刻会给它铸的终端名（没 tmux ⇒ `null`）。
pub fn dir_answer(
    req: &OpenDirReq,
    deps: &Deps,
    home: Option<&std::path::Path>,
) -> Result<DirChecked, OpenDirErr> {
    let fork_of = match req.fork_of.as_deref() {
        None => None,
        Some(s) if shell_quote_core::session_id_ok(s) => Some(s),
        Some(_) => {
            return Err(OpenDirErr::BadArgs(
                crate::common::contract::malformed_said("`forkOf` must be a session id"),
            ))
        }
    };
    let (cwd, said) = match expand_home(req.cwd.trim(), home) {
        Ok(cwd) => {
            let said = (cwd.is_empty() || !(deps.host.is_dir)(&cwd)).then(|| {
                crate::common::cells::Words(copy_core::copy_text(
                    "bePath.dir.missing",
                    &[("path", req.cwd.trim())],
                ))
            });
            (cwd, said)
        }
        Err(why) => (String::new(), Some(crate::common::cells::Words(why))),
    };
    let tmux_name = match (deps.list)() {
        Ok(super::Listed {
            tmux: true, rows, ..
        }) => {
            let base = match fork_of {
                Some(sid) => NameBase::ForkOf(match carriers(&rows, sid) {
                    Standing::Running(e) => e.name.as_str(),
                    Standing::Ambiguous(es) => es.first().map_or(cwd.as_str(), |e| e.name.as_str()),
                    Standing::Idle(_) | Standing::None => cwd.as_str(),
                }),
                None => NameBase::Cwd(&cwd),
            };
            (deps.mint)(base).ok()
        }
        Ok(super::Listed { tmux: false, .. }) | Err(_) => None,
    };
    let shown = crate::platform::paths::home_short(&cwd, home);
    Ok(DirChecked {
        said,
        shown,
        tmux_name,
    })
}
