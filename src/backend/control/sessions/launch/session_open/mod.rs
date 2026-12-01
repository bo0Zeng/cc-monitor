//! **起会话 · 恢复 · 接回 · 开 shell —— 全产品一个请求**（帧命令 `session-open`）：意图进去，这台判完、做完，回「落在哪 ＋ 要开终端就跑这一行」。
//!
//! 这台自己判：用哪个号（选不了 ⇒ 不起、带替代号）· 放在哪（没说 ⇒ [`default_run`]；说了 tmux 而这台没有 ⇒ 拒，不改道）·
//! 记录在不在 · 已有进程在写就不起（直路一样）· 在跑不另起 · 空 tmux 就地起 · 都不是就铸名新开。界面与手机只开窗口、等会话出现。
//!
//! 起会话的本体只在这一个模块里（[`start_one`] 一族模块外不可见）：`session-say` 恢复那一支经 [`resume_saying`]
//! 进来，判定与渲那一行都是同一份。
//! 要动 tmux / 读记录 / 起 ccm 的几样由入口经 [`Deps`] 交进来（control 不引用 observe），判据交替身。

use super::launch_account::{self as la, AccountAsk, LaunchedAccount, Settled};
use super::launch_render::{self as lr, Act, Here};
use super::session_batch::{
    carriers, listed, pids_said, pretrust, Deps, Listed, NameBase, Standing, TermEntry,
};
use crate::common::said::Said;
pub mod new;
use crate::platform::child::{Child, Deadline};
use crate::wire::TerminalHost;
pub use cmd_wire::sessions::session::{ArriveAsk, ArriveBy, Landed, Launch, Opened};
use new::{expand_home, first_prompt_refused, OpenField as Field, OpenRefusal as Refusal};
pub use new::{ForkWrite, PreRotation};

/// `session-open` 的入参与它引到的几样：线上形住 `cmd-wire::open`（名字与回包挂在 `cmd_wire::Call` 上）。
pub use cmd_wire::open::{NewOpen, OpenWhat as Open, SessionOpenReq};

/// `session-open` 会回的码（`bad_args` 打头）。
pub const OPEN_CODES: &[&str] = &[
    "bad_args",
    "unknown_agent",
    "bad_command",
    "no_dir",
    "account_unavailable",
    "place_unavailable",
    "bad_tmux_name",
    "tmux_taken",
    "record_gone",
    "already_live",
    "not_hosted",
    "wrong_owner",
    "unobservable",
    "fork_failed",
    "fork_unsure",
    "refused",
    "start_failed",
    "child_timed_out",
    "launch_pending",
    "io_failed",
];

/// `session-open` 的失败（码表封闭：下层交上来的码不在表里 ⇒ 测试档当场红）。
#[derive(Debug)]
pub struct SessionOpenErr(pub Said);

impl crate::wire::typed::Codes for SessionOpenErr {
    const ALL: &'static [&'static str] = OPEN_CODES;
    fn into_said(self) -> Said {
        let code = cmd_wire::failed::Failed::code_or_fallback(self.0.code.clone());
        debug_assert!(
            OPEN_CODES.contains(&code.as_str()),
            "session-open 回了码表里没有的码 `{code}`"
        );
        self.0
    }
    /// 每一种都带 [`Refusal`]（哪一格 · 选不了号那一形；整体的 `field: null`）。
    const DATA: &'static [&'static str] = OPEN_CODES;
    type Data = crate::wire::typed::Each<Refusal>;
    fn of_code(code: &str, said: Said) -> Result<Self, Said> {
        match OPEN_CODES.iter().find(|c| **c == code) {
            Some(c) => Ok(SessionOpenErr(said.coded(c))),
            None => Err(said),
        }
    }
}

/// 失败：码 ＋ 那一句 ＋ `data`（[`Refusal`]：哪一格 · 选不了号那一形）；下层原话由调用处接 `.and_raw(…)`（不进那一句，进复制详情）。
pub(crate) fn fail(code: &'static str, said: String, field: Option<Field>) -> Said {
    refused(
        Said::new(code, said),
        Refusal {
            field,
            unavailable: None,
        },
    )
}

/// 下层交上来的整体失败（不指哪一格：`field: null`）⇒ 带上 `session-open` 的那一份 [`Refusal`]，码与那一句照旧。
pub fn whole(s: Said) -> Said {
    refused(
        s,
        Refusal {
            field: None,
            unavailable: None,
        },
    )
}

/// 那一份 [`Refusal`] 进 `data`。
fn refused(s: Said, data: Refusal) -> Said {
    match serde_json::to_value(data) {
        Ok(v) => s.with_data(v),
        Err(_) => s,
    }
}

/// 契约错（`m`：英文诊断进原话）⇒ 整体失败（不指哪一格），码 `bad_args`。
pub fn malformed(m: &str) -> Said {
    whole(crate::common::contract::malformed_said(m).coded("bad_args"))
}

/// 下层（列名单 · 铸名 · 起 ccm · 就地键入）交上来的失败 ⇒ 码表里的那一个：认得的照码，下层原话照带；
/// 别的收成 `start_failed`，原码与那一句进复制详情。
fn lower(f: Said) -> Said {
    let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
    match OPEN_CODES.iter().find(|c| **c == code) {
        Some(c) => fail(c, f.said, None).and_raw(f.raw.as_deref()),
        None => fail(
            "start_failed",
            copy_core::copy_text("beSessionNew.start.failed", &[]),
            None,
        )
        .and_raw(Some(&format!("{code}: {}", f.said))),
    }
}

/// 起会话的意图（只看「放在哪」那一维）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// 新起；`fork_tmux` ＝ 分叉的源会话此刻在不在 tmux 里（不是分叉 / 说不出 ⇒ `None`）。
    New {
        fork_tmux: Option<bool>,
    },
    Resume,
}

/// **默认放在哪**（`run` 缺时照它；`sessions-where` · 起新会话框要画勾的那两处读它）。规则住这一处：
/// 想进 tmux（新起：分叉的源会话在 tmux 里；不是分叉 ⇒ 这台不能托管时才想；恢复：偏好「恢复时放在哪」说的，
/// `machine_prefs::Prefs::resume_wants_tmux`）且有 tmux ⇒ tmux；
/// 否则这台能托管（`managed`）⇒ 托管；都不能 ⇒ 直路（A3-3-19：Windows 托管做完那一版删）。
pub fn default_run(intent: Intent, resume_wants_tmux: bool, tmux: bool, managed: bool) -> Launch {
    let want_tmux = match intent {
        Intent::New { fork_tmux } => fork_tmux.unwrap_or(!managed),
        Intent::Resume => resume_wants_tmux,
    };
    if want_tmux && tmux {
        Launch::Tmux
    } else if managed {
        Launch::Managed
    } else {
        Launch::Direct
    }
}

/// 一个要起的会话（恢复那一形，已过形状关）。
pub struct Item {
    pub sid: String,
    pub cwd: String,
    pub account: AccountAsk,
    /// 起的时候就交的第一句（`session-say` 终端没了、恢复再送那一项）。
    pub say: Option<String>,
    /// 这一趟用的模型（会话记录里最后那一个）；缺 ＝ 跟随偏好表。
    pub model: Option<String>,
    /// 起在哪一个权限档（会话记录里最后那一档）；缺 ＝ 跟随那一家自己的默认。
    pub permission_mode: Option<String>,
}

/// 恢复要从记录里读的那几样（宿主读，[`answer`] 只收结果）。
pub struct ResumeOf {
    pub agent: String,
    pub cwd: String,
    pub model: Option<String>,
    pub permission_mode: Option<String>,
}

/// 宿主交进来的事实：恢复那一条读出来的记录（`None` ＝ 读不到 ⇒ `record_gone`）· 分叉源会话此刻在不在 tmux 里 ·
/// 起之前这台报到的序号（回包的 `arrival.since`）。
pub struct Facts {
    pub resume: Option<ResumeOf>,
    pub fork_tmux: Option<bool>,
    pub since: u64,
}

/// 那一家的几样（启动命令 · 模型表 · 起会话的说法）。
struct Batch {
    agent: String,
    launcher: String,
    default_launcher: String,
    models: std::collections::BTreeMap<String, String>,
    face: Option<crate::agents::LaunchFace>,
}

impl Batch {
    fn of(agent: &str, prefs: &crate::common::machine_prefs::Prefs) -> Batch {
        let (launcher, default_launcher) = lr::Launch::launchers(agent, prefs);
        Batch {
            agent: agent.to_string(),
            launcher,
            default_launcher,
            models: prefs.models.clone(),
            face: crate::agents::launch_face_among(crate::agents::REGISTRY, agent),
        }
    }
    fn takes_first_say(&self) -> bool {
        self.face.is_some_and(|f| f.first_prompt_arg)
    }
}

fn here_of(local: bool, deps: &Deps) -> Here {
    if local {
        Here::Local {
            windows: deps.host.windows,
        }
    } else {
        Here::Remote
    }
}

/// `session-open` 的本体（入参已按类型解好，恢复那一条的记录宿主已读）。`home` ＝ 这台的家目录（展开 `~`）。
pub fn answer(
    req: SessionOpenReq,
    facts: Facts,
    deps: &Deps,
    fork: ForkWrite,
    pre: &PreRotation,
    home: Option<&std::path::Path>,
) -> Result<Opened, Said> {
    let ticket = req.ticket.clone();
    if ticket
        .as_deref()
        .is_some_and(|t| !super::session_new_ticket::ticket_ok(t))
    {
        return Err(malformed("`ticket` must be 1..=64 chars of [A-Za-z0-9-]"));
    }
    super::session_new_ticket::TICKETS.with(
        ticket.as_deref(),
        || {
            fail(
                "launch_pending",
                copy_core::copy_text("beSessionNew.ticket.pending", &[]),
                None,
            )
        },
        || {
            let since = facts.since;
            dispatch(req, facts, deps, fork, pre, home).map(|o| with_arrival(o, since))
        },
    )
}

/// 落成的样子，后端自己用的那一份：线上那一份 ＋ `session` 那个终端住在哪种宿主里（`window` ⇒ 缺）。
/// 宿主只给等报到那一问照抄（[`with_arrival`] 写进 `arrival.host`），不上线。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub opened: Opened,
    pub host: Option<TerminalHost>,
}

impl Opening {
    /// 改线上那一份的几格（宿主照旧）。
    pub fn map(self, f: impl FnOnce(Opened) -> Opened) -> Opening {
        Opening {
            opened: f(self.opened),
            host: self.host,
        }
    }
}

/// 出口那一下：起了一家 ⇒ 带上等它报到那一问（宿主照 [`Opening::host`] 抄）：有 sid（恢复 · 先定好的新起）按 sid，否则按目录。
/// 在跑 · 只剩空 shell · 没起 agent 的 ⇒ 不等。回线上那一份。
pub fn with_arrival(o: Opening, since: u64) -> Opened {
    let Opening { opened: o, host } = o;
    let starts =
        matches!(o.landed, Landed::Started | Landed::InPlace | Landed::Window) && o.agent.is_some();
    let by = match (&o.sid, &o.cwd) {
        (Some(sid), _) => sid.parse().ok().map(|sid| ArriveBy::Sid { sid }),
        (None, Some(cwd)) => Some(ArriveBy::Cwd { cwd: cwd.clone() }),
        (None, None) => None,
    };
    let arrival = by.filter(|_| starts).map(|by| ArriveAsk {
        by,
        since,
        session: o.session.clone(),
        host,
    });
    Opened { arrival, ..o }
}

fn dispatch(
    req: SessionOpenReq,
    facts: Facts,
    deps: &Deps,
    fork: ForkWrite,
    pre: &PreRotation,
    home: Option<&std::path::Path>,
) -> Result<Opening, Said> {
    let here = here_of(req.local, deps);
    let account = req.account.clone().unwrap_or(AccountAsk::Follow);
    match req.what {
        Open::New(n) => start_new(
            n,
            &account,
            req.run,
            here,
            facts.fork_tmux,
            deps,
            fork,
            pre,
            home,
        ),
        Open::Resume { sid } => {
            let Some(r) = facts.resume else {
                return Err(fail(
                    "record_gone",
                    copy_core::copy_text("beSessionOpen.record.gone", &[]),
                    None,
                ));
            };
            let it = Item {
                sid: sid.to_string(),
                cwd: r.cwd,
                account,
                say: None,
                model: r.model,
                permission_mode: r.permission_mode,
            };
            let run = req.run.map_or_else(|| resume_default(&it.sid, deps), Ok)?;
            start_one(&it, &Batch::of(&r.agent, deps.prefs), run, here, deps)
        }
        Open::Look { sid, session } => {
            if req.run.is_some() || req.account.is_some() {
                return Err(malformed("`look` takes neither `run` nor `account`"));
            }
            look(sid.as_deref(), session.as_deref(), here, deps)
        }
        Open::Shell { session, cwd } => {
            if req.run.is_some() || req.account.is_some() {
                return Err(malformed("`shell` takes neither `run` nor `account`"));
            }
            shell(session.as_deref(), cwd.as_deref(), here, deps, home)
        }
    }
}

/// 恢复没说放在哪 ⇒ 照这台的偏好 × 那条起在哪 × 有没有 tmux。
fn resume_default(sid: &str, deps: &Deps) -> Result<Launch, Said> {
    let listed = listed(deps).map_err(lower)?;
    Ok(default_run(
        Intent::Resume,
        deps.prefs.resume_wants_tmux((deps.started)(sid)),
        listed.tmux,
        listed.managed,
    ))
}

/// 这台不能托管 ⇒ `place_unavailable`（给了托管不悄悄改道）。
fn managed_ok(listed: &Listed) -> Result<(), Said> {
    if listed.managed {
        Ok(())
    } else {
        Err(fail(
            "place_unavailable",
            copy_core::copy_text("beSessionNew.place.noManaged", &[]),
            Some(Field::Place),
        ))
    }
}

/// 交那一行 ccm 起一个托管终端（`--hosted --detach`：名字由 ccm 铸、避让这台的 tmux 会话名与托管终端），读回它报的名字。
/// 后端替人起 ⇒ 工作目录随行（[`lr::hosted_argv_of`]）。
fn start_hosted(
    l: &lr::Launch,
    account: &Settled,
    here: Here,
    deps: &Deps,
) -> Result<String, Said> {
    let argv = own_entry(deps)
        .and_then(|entry| lr::hosted_argv_of(l, account, here, deps.caps, &entry))
        .map_err(|m| fail("refused", m, None))?;
    match (deps.run_ccm)(&argv) {
        Ok((0, out, err)) => crate::control::sessions::launch::ccm::session_reported(&out)
            .ok_or_else(|| {
                fail(
                    "start_failed",
                    copy_core::copy_text("beSessionNew.hosted.noName", &[]),
                    None,
                )
                .and_raw(Some(&format!("{}\n{}", out.trim(), err.trim())))
            }),
        Ok((rc, _, err)) => Err(fail(
            "start_failed",
            copy_core::copy_text("beSessionNew.start.failed", &[]),
            None,
        )
        .and_raw(Some(&format!("exit {rc}\n{}", err.trim())))),
        Err(e) => Err(lower(e)),
    }
}

/// 在托管终端里恢复：在跑（哪种宿主里都算）⇒ 接回那一行；已有活进程在写 ⇒ 不起；都不是 ⇒ 起一个托管终端。
/// 「空 tmux 就地键入」只给 tmux（托管终端里那一家一退终端就收，没有空着的托管终端）。
fn start_in_hosted(
    it: &Item,
    b: &Batch,
    account: &Settled,
    rows: &[TermEntry],
    here: Here,
    live: &[u32],
    deps: &Deps,
) -> Result<Opening, Said> {
    let (landed, (name, host), note) = match carriers(rows, &it.sid) {
        Standing::Running(e) => (Landed::Running, (e.name.clone(), e.host), None),
        Standing::Ambiguous(es) => {
            let first = es[0].name.clone();
            let note = copy_core::copy_text(
                "beSessionOpen.look.many",
                &[("n", &es.len().to_string()), ("name", &first)],
            );
            (Landed::Running, (first, es[0].host), Some(note))
        }
        _ if !live.is_empty() => return Err(already_live(live)),
        Standing::Idle(_) | Standing::None => {
            pretrust(account, &it.cwd, deps);
            let name = start_hosted(&resume_launch(it, b, None), account, here, deps)?;
            (Landed::Started, (name, TerminalHost::Managed), None)
        }
    };
    let line = attach_line(&name, here, deps)?;
    Ok(opened(landed, Some((name, host)), Some(line)).map(|o| Opened { note, ..o }))
}

/// 这台的名单；没 tmux ⇒ `place_unavailable`（给了 tmux 不悄悄改直路）。
fn tmux_rows(deps: &Deps) -> Result<Vec<TermEntry>, Said> {
    match listed(deps).map_err(lower)? {
        Listed {
            tmux: true, rows, ..
        } => Ok(rows),
        Listed { tmux: false, .. } => Err(fail(
            "place_unavailable",
            copy_core::copy_text("beSessionNew.place.noTmux", &[]),
            Some(Field::Place),
        )),
    }
}

/// 接进 `name` 那个终端那一行（tmux 会话名 · 托管终端的句柄；`ccm --attach` 先认托管名单，再落 tmux）。
fn attach_line(name: &str, here: Here, deps: &Deps) -> Result<String, Said> {
    let l = lr::Launch {
        agent: String::new(),
        act: Act::Attach(name.to_string()),
        tmux: Some(name.to_string()),
        cwd: None,
        model: None,
        launcher: String::new(),
        default_launcher: String::new(),
        preset_args: Vec::new(),
        alias: None,
    };
    let entry = own_entry(deps).map_err(|m| fail("refused", m, None))?;
    lr::line_of(&l, &Settled::Unsaid, here, deps.caps, &entry).map_err(|m| fail("refused", m, None))
}

/// 落成的样子：`at` ＝ 落在的那个终端（名字 ＋ 住在哪种宿主里；`window` ⇒ `None`）。
/// 接上的那个终端照宿主写成的那一截（[`Opened::at`]，出口照摆）。
pub fn opened(landed: Landed, at: Option<(String, TerminalHost)>, line: Option<String>) -> Opening {
    let said = at.as_ref().map(|(n, h)| {
        cmd_wire::cells::Words(match h {
            TerminalHost::Tmux => copy_core::copy_text("sessionOpen.at.tmux", &[("name", n)]),
            TerminalHost::Managed => copy_core::copy_text("sessionOpen.at.managed", &[("name", n)]),
        })
    });
    let (session, host) = at.map_or((None, None), |(n, h)| (Some(n), Some(h)));
    Opening {
        opened: Opened {
            landed,
            session,
            at: said,
            line,
            sid: None,
            agent: None,
            cwd: None,
            account: None,
            note: None,
            prompt: None,
            arrival: None,
        },
        host,
    }
}

/// 接回：按会话（挂着它的那个；命中多个接第一个、`note` 说一句）或按终端名。两种宿主都认（名单是入口交的那一份）：
/// tmux 那一行接会话名，托管那一行接句柄（瘦客户端 `--attach <句柄>`）。一个都没认到、这台又没 tmux ⇒ `place_unavailable`。
fn look(
    sid: Option<&str>,
    session: Option<&str>,
    here: Here,
    deps: &Deps,
) -> Result<Opening, Said> {
    let listed = listed(deps).map_err(lower)?;
    let rows = &listed.rows;
    // 没认到：那一句由调用处取好（这台没 tmux ⇒ 改说放不了）。
    let missing = |said: String| -> Said {
        if listed.tmux {
            fail("not_hosted", said, None)
        } else {
            fail(
                "place_unavailable",
                copy_core::copy_text("beSessionNew.place.noTmux", &[]),
                Some(Field::Place),
            )
        }
    };
    let (landed, at, note) = match (sid, session) {
        (Some(sid), None) if shell_quote_core::session_id_ok(sid) => match carriers(rows, sid) {
            Standing::Running(e) => (Landed::Running, e, None),
            Standing::Ambiguous(es) => {
                let n = es.len().to_string();
                let note = copy_core::copy_text(
                    "beSessionOpen.look.many",
                    &[("n", &n), ("name", &es[0].name)],
                );
                (Landed::Running, es[0], Some(note))
            }
            Standing::Idle(e) => (Landed::Idle, e, None),
            Standing::None => {
                return Err(missing(copy_core::copy_text(
                    "beSessionOpen.look.notHosted",
                    &[],
                )))
            }
        },
        (None, Some(name)) => match rows.iter().find(|r| r.name == name) {
            Some(r) => (
                if r.agent {
                    Landed::Running
                } else {
                    Landed::Idle
                },
                r,
                None,
            ),
            None => {
                return Err(missing(copy_core::copy_text(
                    "beSessionOpen.look.noSession",
                    &[("name", name)],
                )))
            }
        },
        _ => {
            return Err(malformed(
                "`look` takes exactly one of `sid` (a session id) and `session`",
            ))
        }
    };
    let target = match at.host {
        crate::wire::TerminalHost::Tmux => &at.name,
        crate::wire::TerminalHost::Managed => &at.terminal,
    };
    let name = at.name.clone();
    let line = attach_line(target, here, deps)?;
    Ok(
        opened(landed, Some((name, at.host)), Some(line)).map(|o| Opened {
            sid: sid.map(str::to_string),
            note,
            ..o
        }),
    )
}

/// 开一个 shell：给了名字 ⇒ 不在（两种宿主的名单都查）就在 `cwd` 里建一个空的（`idle`；宿主同新起照 [`default_run`]：
/// 能托管 ⇒ 托管终端，只有 tmux ⇒ tmux 会话）、已在 ⇒ 照它此刻的样子，回接进去那一行（托管那一行接句柄）；
/// 只给目录 ⇒ 这台 shell 里进那个目录那一行（`window`）。目录先展开 `~`、核在不在。
fn shell(
    session: Option<&str>,
    cwd: Option<&str>,
    here: Here,
    deps: &Deps,
    home: Option<&std::path::Path>,
) -> Result<Opening, Said> {
    let dir = match cwd.map(str::trim) {
        None => None,
        Some(raw) if !shell_quote_core::free_text_ok(raw) => {
            return Err(malformed("`cwd` must not hold NUL, CR or LF"))
        }
        Some(raw) => {
            let d = expand_home(raw, home).map_err(|why| fail("no_dir", why, Some(Field::Cwd)))?;
            if d.is_empty() || !(deps.host.is_dir)(&d) {
                return Err(fail(
                    "no_dir",
                    copy_core::copy_text("beSessionNew.cwd.missing", &[("cwd", raw)]),
                    Some(Field::Cwd),
                ));
            }
            Some(d)
        }
    };
    let Some(name) = session.map(str::trim) else {
        let Some(d) = dir else {
            return Err(malformed("`shell` needs `session` or `cwd`"));
        };
        let line = crate::platform::shell::enter_dir_line(&d);
        return Ok(opened(Landed::Window, None, Some(line)).map(|o| Opened { cwd: Some(d), ..o }));
    };
    let listed = listed(deps).map_err(lower)?;
    let (landed, cwd, target, host) = match listed.rows.iter().find(|r| r.name == name) {
        Some(r) => (
            if r.agent {
                Landed::Running
            } else {
                Landed::Idle
            },
            None,
            match r.host {
                crate::wire::TerminalHost::Tmux => r.name.clone(),
                crate::wire::TerminalHost::Managed => r.terminal.clone(),
            },
            r.host,
        ),
        None => {
            // 放在哪同新起（[`default_run`]）：能托管 ⇒ 托管；只有 tmux ⇒ tmux；都没有 ⇒ 建不了。
            let host = match default_run(
                Intent::New { fork_tmux: None },
                false,
                listed.tmux,
                listed.managed,
            ) {
                Launch::Tmux => crate::wire::TerminalHost::Tmux,
                Launch::Managed => crate::wire::TerminalHost::Managed,
                Launch::Direct => {
                    return Err(fail(
                        "place_unavailable",
                        copy_core::copy_text("beSessionNew.place.noTmux", &[]),
                        Some(Field::Place),
                    ))
                }
            };
            let bad_name =
                crate::control::sessions::terminals::gate_rules::new_tmux_name_issue(name)
                    .is_some()
                    || (host == crate::wire::TerminalHost::Managed
                        && !crate::host::managed::home::id_ok(name));
            if bad_name {
                return Err(fail(
                    "bad_tmux_name",
                    copy_core::copy_text("beSessionNew.tmux.badName", &[("name", name)]),
                    Some(Field::TmuxName),
                ));
            }
            (deps.open_shell)(name, dir.as_deref(), host).map_err(lower)?;
            // 托管终端的句柄就是名字。
            (Landed::Idle, dir, name.to_string(), host)
        }
    };
    let line = attach_line(&target, here, deps)?;
    Ok(opened(landed, Some((name.to_string(), host)), Some(line)).map(|o| Opened { cwd, ..o }))
}

/// 起在 `mode` 这一档 · 用 `model` 这个模型（＋ `effort` 这一档推理，只跟模型）交给那一家的那几个参数，照那一家的表出
/// （权限档「档名 ⇒ 一组参数」· 模型与推理档 `model_args`），不认哪一家。推理档不是档名 ⇒ 不带。
/// 恢复那一形照记录起：那一家不认的档（只认不选的也算）· 起会话选不了模型 · 不是模型名 ⇒ 那一样不带、跟随那一家自己的默认。
/// crate 里各家起会话那一串的集成判据也走它（不在测试里照表自拼）。
pub(crate) fn launch_args(
    face: Option<&crate::agents::LaunchFace>,
    mode: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(m), Some(p)) = (mode, face.and_then(|f| f.permission)) {
        out.extend(p.args_of(m).unwrap_or_default());
    }
    if let (Some(m), Some(args)) = (
        model.filter(|m| shell_quote_core::model_name_ok(m)),
        face.and_then(|f| f.model_args),
    ) {
        out.extend(args(
            m,
            effort.filter(|e| shell_quote_core::model_name_ok(e)),
        ));
    }
    out
}

/// 起新会话那一形：人选的（或这台偏好里的）权限档那一家不给选 ⇒ 拒，说清是哪一格（参数照旧由 [`launch_args`] 出）。
fn new_mode_ok(face: &crate::agents::LaunchFace, mode: Option<&str>) -> Result<(), Said> {
    match (mode, face.permission) {
        (None, _) => Ok(()),
        (Some(m), Some(p)) if p.offered(m).is_some() => Ok(()),
        (Some(_), Some(_)) => Err(malformed("`permissionMode` is not one this agent offers")),
        (Some(_), None) => Err(malformed("this agent has no permission modes")),
    }
}

/// 判好的号拆成「交给渲染那一步的号」（不带这个号的偏好模型）与那个偏好模型：模型参数只由 [`launch_args`] 照那一家的表出，同一样不出两遍。
fn model_apart(account: &Settled) -> (Settled, Option<String>) {
    match account {
        Settled::Account(a) => {
            let mut a = a.clone();
            let model = a.model.take();
            (Settled::Account(a), model)
        }
        other => (other.clone(), None),
    }
}

/// 这一项交给那一家的那一半末尾：权限档 · 模型的参数（[`launch_args`]）＋ `--` ＋ 那一句。
fn tail_args(it: &Item, b: &Batch) -> Vec<String> {
    let mut out = launch_args(
        b.face.as_ref(),
        it.permission_mode.as_deref(),
        it.model.as_deref(),
        None,
    );
    if let Some(text) = it.say.as_ref().filter(|_| b.takes_first_say()) {
        out.extend([crate::ccm_line::argv::flag::END.to_string(), text.clone()]);
    }
    out
}

/// 恢复那一项的那一行：`tmux` ＝ 要新建的会话名（`None` ＝ 直路）。
fn resume_launch(it: &Item, b: &Batch, tmux: Option<&str>) -> lr::Launch {
    lr::Launch {
        agent: b.agent.clone(),
        act: Act::Resume(it.sid.clone()),
        tmux: tmux.map(str::to_string),
        cwd: Some(it.cwd.clone()),
        // 模型照那一家的 `model_args` 在 [`tail_args`] 里出。
        model: None,
        launcher: b.launcher.clone(),
        default_launcher: b.default_launcher.clone(),
        preset_args: tail_args(it, b),
        alias: None,
    }
}

/// 这台 `ccm` 的入口（那几行直接叫它，不靠 `PATH`）。
fn own_entry(deps: &Deps) -> Result<String, String> {
    (deps.host.entry)().ok_or_else(|| copy_core::copy_text("beLaunchRender.entry.noHome", &[]))
}

/// 应答里的 `account`：实际用的号（账号库里的那一形；别的 ⇒ `None`）。
fn launched(account: &Settled) -> Option<LaunchedAccount> {
    match account {
        Settled::Account(a) => Some(a.clone()),
        _ => None,
    }
}

/// 选不了号 ⇒ `account_unavailable`，`data` 带要的号与替代。
fn unavailable(u: la::AccountUnavailable) -> Said {
    let said = la::unavailable_said(&u);
    let data = Refusal {
        field: Some(Field::Account),
        unavailable: Some(u),
    };
    refused(Said::new("account_unavailable", said), data)
}

/// **恢复一个**：先判号（选不了 ⇒ 不起），再问记录在不在（查这个号那棵树），已有进程在写 ⇒ 不起（直路也一样），再按放在哪做。
fn start_one(it: &Item, b: &Batch, run: Launch, here: Here, deps: &Deps) -> Result<Opening, Said> {
    let settled =
        la::settle(&it.account, Some(&it.sid), &b.models, deps.accounts).map_err(unavailable)?;
    // 记录里的模型 ⇒ 没有就这个号的偏好模型：都照那一家的 `model_args` 出（[`tail_args`]）。
    let (account, picked) = model_apart(&settled);
    let it = &Item {
        sid: it.sid.clone(),
        cwd: it.cwd.clone(),
        account: it.account.clone(),
        say: it.say.clone(),
        model: it.model.clone().or(picked),
        permission_mode: it.permission_mode.clone(),
    };
    let root = match &account {
        Settled::Account(a) => Some(a.config_dir.as_str()),
        Settled::Base | Settled::Unsaid => None,
    };
    match (deps.record)(&it.sid, root) {
        Err(e) => return Err(whole(e.coded("bad_args"))),
        Ok((false, root)) => {
            return Err(fail(
                "record_gone",
                copy_core::copy_text("beSessionOpen.record.gone", &[]),
                None,
            )
            .and_raw(Some(&root)));
        }
        Ok((true, _)) => {}
    }
    let live = (deps.writers)(&it.sid);
    let out = match run {
        Launch::Tmux => start_in_tmux(it, b, &account, &tmux_rows(deps)?, here, &live, deps)?,
        Launch::Managed => {
            let listed = listed(deps).map_err(lower)?;
            managed_ok(&listed)?;
            start_in_hosted(it, b, &account, &listed.rows, here, &live, deps)?
        }
        Launch::Direct => {
            if !live.is_empty() {
                return Err(already_live(&live));
            }
            pretrust(&account, &it.cwd, deps);
            let entry = own_entry(deps).map_err(|m| fail("refused", m, None))?;
            let line = lr::line_of(
                &resume_launch(it, b, None),
                &account,
                here,
                deps.caps,
                &entry,
            )
            .map_err(|m| fail("refused", m, None))?;
            opened(Landed::Window, None, Some(line))
        }
    };
    Ok(out.map(|o| Opened {
        sid: Some(it.sid.clone()),
        agent: Some(crate::agents::AgentKind::new(b.agent.as_str())),
        cwd: Some(it.cwd.clone()),
        account: launched(&settled).filter(|_| o.landed != Landed::Running),
        ..o
    }))
}

/// 已有活进程在写 ⇒ 不起（再起一个就是两个进程同写一份记录）；`raw` 是那几个 pid。
fn already_live(live: &[u32]) -> Said {
    let pids = pids_said(live);
    fail(
        "already_live",
        copy_core::copy_text(
            "beSessionOpen.live.writing",
            &[("n", &live.len().to_string()), ("pids", &pids)],
        ),
        None,
    )
    .and_raw(Some(&pids))
}

/// 在 tmux 里起：在跑 ⇒ 不另起（接进去那一行）；已有活进程在写（不在这台的 tmux 里）⇒ 不起；
/// 空 tmux ⇒ 就地键入直路那一行；都不是 ⇒ 铸名、交那一行 ccm（`--detach`）。
fn start_in_tmux(
    it: &Item,
    b: &Batch,
    account: &Settled,
    rows: &[TermEntry],
    here: Here,
    live: &[u32],
    deps: &Deps,
) -> Result<Opening, Said> {
    let (landed, (name, host), note) = match carriers(rows, &it.sid) {
        Standing::Running(e) => (Landed::Running, (e.name.clone(), e.host), None),
        Standing::Ambiguous(es) => {
            let first = es[0].name.clone();
            let note = copy_core::copy_text(
                "beSessionOpen.look.many",
                &[("n", &es.len().to_string()), ("name", &first)],
            );
            (Landed::Running, (first, es[0].host), Some(note))
        }
        _ if !live.is_empty() => return Err(already_live(live)),
        Standing::Idle(e) => {
            let entry = own_entry(deps).map_err(|m| fail("refused", m, None))?;
            // 键进那个窗格的直路那一行：窗格里已经在那个目录，不带 `--cwd`。
            let l = lr::Launch {
                cwd: None,
                ..resume_launch(it, b, None)
            };
            let line = lr::line_of(&l, account, Here::Remote, deps.caps, &entry)
                .map_err(|m| fail("refused", m, None))?;
            pretrust(account, &it.cwd, deps);
            (deps.send_into)(&e.name, &it.sid, &line).map_err(lower)?;
            (Landed::InPlace, (e.name.clone(), e.host), None)
        }
        Standing::None => {
            let name = (deps.mint)(NameBase::Cwd(&it.cwd)).map_err(lower)?;
            start_named(it, b, account, &name, here, deps)?;
            (Landed::Started, (name, TerminalHost::Tmux), None)
        }
    };
    let line = attach_line(&name, here, deps)?;
    Ok(opened(landed, Some((name, host)), Some(line)).map(|o| Opened { note, ..o }))
}

/// 必铸新终端名：问这台铸，再核一遍不落在名单里任何一个上（父会话那个名字绝不复用）。落上了 ⇒ `tmux_taken`，不起。
fn fresh_name(base: NameBase, rows: &[TermEntry], deps: &Deps) -> Result<String, Said> {
    let name = (deps.mint)(base).map_err(lower)?;
    if rows.iter().any(|r| r.name == name) {
        return Err(taken(&name));
    }
    Ok(name)
}

/// 会话名被占 ⇒ `tmux_taken`，原话格是那个名字。
fn taken(name: &str) -> Said {
    fail(
        "tmux_taken",
        copy_core::copy_text("beSessionNew.tmux.taken", &[("name", name)]),
        Some(Field::TmuxName),
    )
    .and_raw(Some(name))
}

fn source_terminal<'a>(rows: &'a [TermEntry], sid: Option<&str>) -> Option<&'a str> {
    match carriers(rows, sid?) {
        Standing::Running(e) => Some(e.name.as_str()),
        Standing::Ambiguous(es) => es.first().map(|e| e.name.as_str()),
        Standing::Idle(_) | Standing::None => None,
    }
}

/// 以 `name` 新建一个 tmux 会话、在里面起这一个（交一行 ccm，`--detach`）。
fn start_named(
    it: &Item,
    b: &Batch,
    account: &Settled,
    name: &str,
    here: Here,
    deps: &Deps,
) -> Result<(), Said> {
    let argv = own_entry(deps)
        .and_then(|entry| {
            lr::argv_of(
                &resume_launch(it, b, Some(name)),
                account,
                here,
                true,
                deps.caps,
                &entry,
            )
        })
        .map_err(|m| fail("refused", m, None))?;
    pretrust(account, &it.cwd, deps);
    run_ccm(&argv, name, deps)
}

/// 交那一行 ccm：退出码 `ccm::NAME_TAKEN_EXIT` ＝ 会话名被占（ccm 响亮失败，不接回别人的会话）；别的非零 ⇒ `start_failed`，退出码与 stderr 进复制详情。
fn run_ccm(argv: &[String], name: &str, deps: &Deps) -> Result<(), Said> {
    match (deps.run_ccm)(argv) {
        Ok((0, _, _)) => Ok(()),
        Ok((rc, _, _)) if rc == crate::control::sessions::launch::ccm::NAME_TAKEN_EXIT => {
            Err(taken(name))
        }
        Ok((rc, _, err)) => Err(fail(
            "start_failed",
            copy_core::copy_text("beSessionNew.start.failed", &[]),
            None,
        )
        .and_raw(Some(&format!("exit {rc}\n{}", err.trim())))),
        Err(e) => Err(lower(e)),
    }
}

/// 当 ccm 起自己那一趟的期限。
const SELF_AS_CCM_SECS: u64 = 15;
const SELF_AS_CCM_WITHIN: Deadline = Deadline::secs(SELF_AS_CCM_SECS);

/// `session-open` 一条的总期限：列一次名单（同 `sessions-where` 的 8 s）＋ 当 ccm 起一趟。
pub const OPEN_CAP: Deadline = Deadline::secs(8 + SELF_AS_CCM_SECS);

/// 交一行 ccm：这台后端自己就是 ccm（同一个二进制，argv 不过 shell）。不接进去（`--detach`），等它退出、收它的话。
/// 去掉 `TMUX` / `TMUX_PANE`：单个那一项是在一个新开的终端里跑这一行，那里不在 tmux 里。
/// 失败 ⇒ 单个那一条的码 ＋ 原话：起不来 ⇒ `start_failed`；过了期限 ⇒ `child_timed_out`。
pub fn run_self_as_ccm(argv: &[String]) -> Result<(i32, String, String), Said> {
    let me = std::env::current_exe().map_err(|e| Said::new("start_failed", e.to_string()))?;
    #[expect(
        clippy::disallowed_methods,
        reason = "在 tmux 里后台起会话：起本二进制自己当 ccm 跑界面那一行（只多 `--detach`，argv 不过 shell、stdin 空），被起的那一趟照样归本仓的守法管；不许加第二种用途"
    )]
    let out = crate::common::tmux_utf8::unnested(Child::new(me).args(argv.iter().skip(1)))
        .run(SELF_AS_CCM_WITHIN)
        .map_err(|e| e.into_cmd_err("start_failed", |e| e.to_string()))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// 原因码：那一家起的时候不收第一句（恢复再送那一项起不了）。
pub const NO_FIRST_PROMPT: &str = "no_first_prompt";

/// **恢复再送**（`session-say` 送的时候终端已经没了）：在 tmux 里恢复一项，那一句随行交给那一家；那一家不收第一句 ⇒ 不起。
/// 起法用远端那一行（这台后端自己当 ccm 跑，工作目录随行）。回线上那一份（送一句那一道不等报到，宿主用不上）。
pub fn resume_saying(it: &Item, agent: &str, deps: &Deps) -> Result<Opened, Said> {
    let b = Batch::of(agent, deps.prefs);
    if it.say.is_some() && !b.takes_first_say() {
        return Err(Said::new(NO_FIRST_PROMPT, agent.to_string()));
    }
    // 这台后端自己起、不开窗 ⇒ 落在容器里：照恢复的缺省（偏好 × 有没有 tmux × 能不能托管），直路那一形改 tmux（没有 tmux 照拒）。
    let run = match resume_default(&it.sid, deps)? {
        Launch::Direct => Launch::Tmux,
        r => r,
    };
    start_one(it, &b, run, Here::Remote, deps).map(|o| o.opened)
}

/// 新起：认那一家 · 启动命令 · 目录 · 号 · 放在哪 · 终端名 · 分叉（前面几格全过了才叉：照源会话那一家的分叉面，自己叉 ⇒ 它交回 sid；改写 ⇒ 写一份新记录）· 起。
#[expect(
    clippy::too_many_arguments,
    reason = "新起一个会话那几格（请求 · 号 · 启动命令 · 放在哪 · 终端 · 依赖 · 分叉 · 换号前置 · 家目录）由开会话的入口逐样判好递下来"
)]
fn start_new(
    req: NewOpen,
    asked: &AccountAsk,
    run: Option<Launch>,
    here: Here,
    fork_tmux: Option<bool>,
    deps: &Deps,
    fork: ForkWrite,
    pre: &PreRotation,
    home: Option<&std::path::Path>,
) -> Result<Opening, Said> {
    if req.agent.as_str().trim().is_empty() {
        return Err(fail(
            "unknown_agent",
            copy_core::copy_text("beSessionNew.agent.missing", &[]),
            Some(Field::Agent),
        ));
    }
    let (kind, face) = crate::agents::pick_kind(Some(req.agent.as_str()))
        .map_err(|m| fail("unknown_agent", m, Some(Field::Agent)))?;
    let off = req.no_rotation;
    // 绑号那一格：先定会话号 ⇒ 那个旗标（回包说得出 sid · 不轮换照 sid 先记）。这一形要回包就说得出 sid、起之前照它记好「不轮换」：
    // 按来处绑号的那一家定不了 sid ⇒ 不收（分叉的 sid 由叉那一下定）；没声明默认上游的那一家不经中转、本来不轮换，什么都不用记。
    let preset_flag = crate::agents::preset_flag_among(crate::agents::REGISTRY, kind);
    let by_origin = crate::agents::bind_among(crate::agents::REGISTRY, kind)
        == Some(crate::agents::Bind::Origin);
    if off && req.fork.is_none() && by_origin {
        return Err(malformed(
            "this agent cannot be started outside the rotation pool",
        ));
    }
    // 放在哪：没说 ⇒ 这台定；说了 tmux 而这台没有 ⇒ 拒（下面铸名那一步说）。
    let listed = listed(deps).map_err(lower)?;
    let run = run.unwrap_or_else(|| {
        default_run(
            Intent::New { fork_tmux },
            false,
            listed.tmux,
            listed.managed,
        )
    });
    if run == Launch::Managed {
        managed_ok(&listed)?;
        if req.tmux_name.is_some() {
            return Err(malformed("`tmuxName` goes only with `run: tmux`"));
        }
    }
    // 第一句：只跟容器（tmux · 托管；直路那一形的终端在界面那一侧）；空的不收；那一家声明不认起的时候带 ⇒ 不收。
    let prompt = match req.prompt.as_deref().map(str::trim) {
        None => None,
        Some("") => return Err(malformed("`prompt` must not be empty")),
        Some(_) if run == Launch::Direct => {
            return Err(malformed(
                "`prompt` goes only with `run: tmux` or `run: managed`",
            ))
        }
        Some(_) if first_prompt_refused(&face).is_some() => {
            return Err(malformed(first_prompt_refused(&face).unwrap_or_default()))
        }
        Some(_) => req.prompt.clone(),
    };
    if req
        .model
        .as_deref()
        .is_some_and(|m| !shell_quote_core::model_name_ok(m))
    {
        return Err(malformed("`model` is not a model name"));
    }
    if req.model.is_some() && face.model_args.is_none() {
        return Err(malformed("this agent cannot take a model at launch"));
    }
    // 推理档只跟模型（是那个模型 `efforts` 里的一档；参数照那一家的 `model_args` 出）。
    match (req.effort.as_deref(), req.model.is_some()) {
        (None, _) => {}
        (Some(_), false) => return Err(malformed("`effort` goes only with `model`")),
        (Some(e), true) if !shell_quote_core::model_name_ok(e) => {
            return Err(malformed("`effort` is not an effort name"))
        }
        (Some(_), true) => {}
    }
    let alias = match req.alias.as_deref().map(str::trim) {
        None => None,
        Some(a) if crate::control::sessions::launch::aliases::profile::name_ok(a).is_ok() => {
            Some(a.to_string())
        }
        Some(_) => return Err(malformed("`alias` is not an alias name")),
    };
    // 没给 ⇒ 这台偏好里那一家的那一档（那一家已不认 ⇒ 不带）。
    let asked_mode = req
        .permission_mode
        .clone()
        .or_else(|| crate::control::machine_prefs::permission_mode_for(deps.prefs, kind));
    // 先核过（不认 ⇒ 不起）；参数与模型的一起在判好号之后出（[`launch_args`]）。
    new_mode_ok(&face, asked_mode.as_deref())?;
    let command = req
        .command
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    // 照那一行在哪台跑认（本机 Windows ⇒ Windows 那一形），同 `launch_render` 判工作目录那一格。
    let windows = here == Here::Local { windows: true };
    if let Some(c) = command.and_then(|c| shell_quote_core::launcher_refused_char(c, windows)) {
        return Err(fail(
            "bad_command",
            copy_core::copy_text(
                "rsHistory.launcher.badChars",
                &[
                    ("launcher", &format!("{:?}", command.unwrap_or_default())),
                    ("c", &format!("{c:?}")),
                ],
            ),
            Some(Field::Command),
        ));
    }
    let launcher = command.map_or_else(
        || deps.prefs.launcher_for(kind, face.default_launcher),
        str::to_string,
    );
    let cwd =
        expand_home(req.cwd.trim(), home).map_err(|why| fail("no_dir", why, Some(Field::Cwd)))?;
    if cwd.is_empty() || !(deps.host.is_dir)(&cwd) {
        return Err(fail(
            "no_dir",
            copy_core::copy_text("beSessionNew.cwd.missing", &[("cwd", req.cwd.trim())]),
            Some(Field::Cwd),
        ));
    }
    if let Some(f) = &req.fork {
        if [&f.sid, &f.uuid]
            .iter()
            .any(|id| !shell_quote_core::session_id_ok(id))
        {
            return Err(malformed("`fork` needs a session id and a message id"));
        }
        if req.tmux_name.is_some() {
            return Err(malformed(
                "`tmuxName` does not go with `fork` (the fork mints its own)",
            ));
        }
    }
    let source = req.fork.as_ref().map(|f| f.sid.as_str());
    let settled =
        la::settle(asked, source, &deps.prefs.models, deps.accounts).map_err(unavailable)?;
    // 人选的模型 ⇒ 没选就这个号的偏好模型：都照那一家的 `model_args` 出（[`launch_args`]）。
    let (account, picked) = model_apart(&settled);
    let model = req.model.clone().or(picked);
    // tmux 那一形这台先铸名；托管那一形名字由 ccm 铸（起好之后读回）。
    let name = match run {
        Launch::Direct | Launch::Managed => None,
        Launch::Tmux => {
            let Listed {
                tmux: true, rows, ..
            } = listed
            else {
                return Err(fail(
                    "place_unavailable",
                    copy_core::copy_text("beSessionNew.place.noTmux", &[]),
                    Some(Field::Place),
                ));
            };
            Some(new_tmux_name(&req, &cwd, &rows, deps)?)
        }
    };
    // 前面几格全过了才叉（某格不行都不叫那一家叉、不留东西）。
    let forked = match &req.fork {
        Some(f) => Some(fork(&f.sid, &f.uuid).map_err(whole)?),
        None => None,
    };
    // 新起的会话：那一家认先定 sid ⇒ 这台先定（交给那一家的那一串里带它），回包就说得出 sid。
    let preset = match (&forked, preset_flag) {
        (None, Some(_)) => Some((pre.sid)()),
        _ => None,
    };
    let mut preset_args: Vec<String> = match (&preset, preset_flag) {
        (Some(s), Some(flag)) => vec![flag.to_string(), s.clone()],
        _ => Vec::new(),
    };
    preset_args.extend(launch_args(
        Some(&face),
        asked_mode.as_deref(),
        model.as_deref(),
        req.effort.as_deref(),
    ));
    if let Some(text) = &prompt {
        preset_args.extend([crate::ccm_line::argv::flag::END.to_string(), text.clone()]);
    }
    let sid = forked.clone().or_else(|| preset.clone());
    let wrote = match (off, &sid) {
        (true, Some(s)) => {
            (pre.write)(s, kind).map_err(whole)?;
            Some(s.clone())
        }
        _ => None,
    };
    let undo = |e: Said| -> Said {
        if let Some(s) = &wrote {
            (pre.forget)(s);
        }
        e
    };
    let l = lr::Launch {
        agent: kind.to_string(),
        act: match &forked {
            Some(s) => Act::Resume(s.clone()),
            None => Act::New,
        },
        tmux: name.clone(),
        cwd: Some(cwd.clone()),
        // 模型照那一家的 `model_args` 在 `preset_args` 里出。
        model: None,
        launcher,
        default_launcher: face.default_launcher.to_string(),
        preset_args,
        alias,
    };
    pretrust(&account, &cwd, deps);
    let launch = || -> Result<Opening, Said> {
        let entry = own_entry(deps).map_err(|m| fail("refused", m, None))?;
        Ok(match &name {
            Some(name) => {
                let argv = lr::argv_of(&l, &account, here, true, deps.caps, &entry)
                    .map_err(|m| fail("refused", m, None))?;
                run_ccm(&argv, name, deps)?;
                let line = attach_line(name, here, deps)?;
                opened(
                    Landed::Started,
                    Some((name.clone(), TerminalHost::Tmux)),
                    Some(line),
                )
            }
            None if run == Launch::Managed => {
                let name = start_hosted(&l, &account, here, deps)?;
                let line = attach_line(&name, here, deps)?;
                opened(
                    Landed::Started,
                    Some((name, TerminalHost::Managed)),
                    Some(line),
                )
            }
            None => {
                let line = lr::line_of(&l, &account, here, deps.caps, &entry)
                    .map_err(|m| fail("refused", m, None))?;
                opened(Landed::Window, None, Some(line))
            }
        })
    };
    let out = launch().map_err(undo)?;
    Ok(out.map(|o| Opened {
        sid,
        agent: Some(crate::agents::AgentKind::new(kind)),
        cwd: Some(cwd),
        account: launched(&settled),
        // 第一句起的时候已经交给那一家了 ⇒ 交到了。
        prompt: prompt.map(|_| {
            crate::control::sessions::terminals::input_reply(
                crate::control::sessions::terminals::terminals_wire::SentResult::Delivered,
                None,
                None,
            )
        }),
        ..o
    }))
}

/// 新起 tmux 那一形的会话名：给了 ⇒ 核写法与不占用；没给 ⇒ 这台铸（分叉从源会话此刻的终端名铸）。
fn new_tmux_name(
    req: &NewOpen,
    cwd: &str,
    rows: &[TermEntry],
    deps: &Deps,
) -> Result<String, Said> {
    if let Some(n) = req
        .tmux_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        if crate::control::sessions::terminals::gate_rules::new_tmux_name_issue(n).is_some() {
            return Err(fail(
                "bad_tmux_name",
                copy_core::copy_text("beSessionNew.tmux.badName", &[("name", n)]),
                Some(Field::TmuxName),
            ));
        }
        if rows.iter().any(|r| r.name == n) {
            return Err(taken(n));
        }
        return Ok(n.to_string());
    }
    let base = match &req.fork {
        Some(f) => NameBase::ForkOf(source_terminal(rows, Some(&f.sid)).unwrap_or(cwd)),
        None => NameBase::Cwd(cwd),
    };
    fresh_name(base, rows, deps)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/launch/session_open/launch_args_tests.rs"]
mod launch_args_tests;
