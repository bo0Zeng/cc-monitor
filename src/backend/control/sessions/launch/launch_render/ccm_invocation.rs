//! **起会话那一行 `ccm …` 的渲染器** —— 起会话那一行只此一份，也是 monitor 每一条起会话路径交给终端的唯一形状。
//! 问一句 · 查额度那一发（不起会话、本程序自己当 ccm）的右半截不归这里，住 `history::ask_once::ccm_tail`：
//! `history` · `accounts` 两个包排在 `control` 底下，够不着这里；两处共用的只是 `ccm_line::argv::flag` 那一份旗标写法。
//!
//! 环境、中转地址都由那台机器上的 `ccm` 自己做；这里只把「起什么」说成 `ccm` 的参数
//! （`ccm [交给 agent 的…] -- [ccm 自己的…]`）。键进已有 tmux 会话的也只是这一行（那台后端自己键）。
//!
//! 渲不出来带理由（[`Refusal`]）：某个维度说不成 ccm 参数 ⇒ 整条放弃，不渲一条丢了修饰的命令。
//! 独立说法：本文件的自测（判据自带清单）与那一行的字节表（`ccm_invocation_support.rs::cells`，手写期望）。

use crate::ccm_line::argv::flag;
use crate::control::sessions::launch::launch_account::Settled;
use copy_core::copy_text;
use std::collections::BTreeSet;

/// 渲染不出 ccm 调用行时的**理由**。它是一等返回值，不是 `None`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    MissingCap(String),
    /// 没说是哪一家 / 说的那一家注册表里没有 ⇒ 不猜（那一句列出认得的几家）。
    UnknownAgent(String),
    /// 这一家没有账号这一维，却要了一个具名账号（`agent` = 它对用户的叫法）。
    AgentNoAccounts {
        agent: String,
    },
    AttachNeedsTmux,
    /// 某个维度在当前上下文里说不出 CLI 语法 ⇒ 整条放弃。
    DimensionCannotSpeak(String),
    /// 已触发的维度要求的能力这台 ccm 没有（这个维度触发了才要）。
    DimensionNeedsCap {
        dim: String,
        cap: String,
    },
    /// 一个自由文本值过不了拼进命令之前的放行判定。`value` = 原值（`{:?}` 形）。
    FreeTextRefused {
        slot: FreeTextSlot,
        value: String,
    },
    /// 一个**标识符**值过不了拼进命令之前的放行判定（判定住共享 crate，全仓唯一一份）。`value` = 原值（`{:?}` 形）。
    IdentifierRefused {
        slot: IdentifierSlot,
        value: String,
    },
}

/// [`Refusal::IdentifierRefused`] 是哪一格（各有各的一句话，文案走表）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdentifierSlot {
    /// `--resume <sid>`（`shell_quote_core::session_id_ok`）。
    Sid,
    /// 模型名：照那一家 `model_args` 出参数之前先过 `shell_quote_core::model_name_ok`。
    Model,
    /// `--account <名>`（`shell_quote_core::account_name_ok`）。
    Account,
    /// `--ccm-tmux=<名>`：要**新建**的会话名（`crate::control::sessions::terminals::gate_rules::new_tmux_name_issue`）。
    TmuxName,
}

/// [`Refusal::FreeTextRefused`] 是哪一格（各有各的一句话，文案走表）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FreeTextSlot {
    Cwd,
    AgentArg,
    /// 一个**已有**会话的名字（`--attach <名>` 的目标；`gate_rules::existing_tmux_name_issue`）。
    AttachTarget,
}

impl Refusal {
    /// 降级理由。那一行的字节表里拒的那几格逐字节比它（表里是手写期望）。
    pub(crate) fn reason(&self) -> String {
        match self {
            Refusal::MissingCap(c) => copy_text(
                "rsCcmInvocation.refusal.missingCap",
                &[("c", &c.to_string())],
            ),
            Refusal::AttachNeedsTmux => copy_text("rsCcmInvocation.refusal.attachNeedsTmux", &[]),
            Refusal::UnknownAgent(said) => said.clone(),
            Refusal::AgentNoAccounts { agent } => copy_text(
                "rsCcmInvocation.refusal.agentNoAccounts",
                &[("agent", &agent.to_string())],
            ),
            Refusal::DimensionCannotSpeak(id) => copy_text(
                "rsCcmInvocation.refusal.cannotSpeak",
                &[("id", &id.to_string())],
            ),
            Refusal::DimensionNeedsCap { dim, cap } => copy_text(
                "rsCcmInvocation.refusal.dimensionNeedsCap",
                &[("dim", &dim.to_string()), ("cap", &cap.to_string())],
            ),
            Refusal::FreeTextRefused { slot, value } => match slot {
                FreeTextSlot::Cwd => {
                    copy_text("rsCcmInvocation.refusal.freeTextCwd", &[("value", value)])
                }
                FreeTextSlot::AgentArg => {
                    copy_text("rsCcmInvocation.refusal.freeTextArg", &[("value", value)])
                }
                FreeTextSlot::AttachTarget => copy_text(
                    "rsCcmInvocation.refusal.freeTextAttach",
                    &[("value", value)],
                ),
            },
            Refusal::IdentifierRefused { slot, value } => match slot {
                IdentifierSlot::Sid => {
                    copy_text("rsCcmInvocation.refusal.idSid", &[("value", value)])
                }
                IdentifierSlot::Model => {
                    copy_text("rsCcmInvocation.refusal.idModel", &[("value", value)])
                }
                IdentifierSlot::Account => {
                    copy_text("rsCcmInvocation.refusal.idAccount", &[("value", value)])
                }
                IdentifierSlot::TmuxName => copy_text(
                    "rsCcmInvocation.refusal.idTmuxName",
                    &[
                        ("value", value),
                        (
                            "refused",
                            crate::control::sessions::terminals::gate_rules::NEW_TMUX_NAME_REFUSED,
                        ),
                        (
                            "max",
                            &crate::control::sessions::terminals::gate_rules::NEW_TMUX_NAME_MAX
                                .to_string(),
                        ),
                    ],
                ),
            },
        }
    }
}

/// CLI 语法覆盖面 —— **每次调用都无条件要求**的能力（`tests/e2e/ccm-contract-parity.sh` 从本文件抽它去比真
/// `ccm --ccm-probe` 的 `capabilities=`）。只放与容器、平台无关的那几条；`tmux` / `attach` 只在用到时才要，
/// 维度触发了才要的由各自维度声明（`agent` · `account` · `model`）。
pub(crate) const CLI_REQUIRED_CAPS: &[&str] = &["new", "resume", "cwd", "launcher"];

/// 动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action<'a> {
    New,
    Resume { sid: &'a str },
    Attach { name: &'a str },
}

/// 容器：直路 · 建进一个新的 tmux 会话（接回那一形是接进去的那个）· 建一个托管终端。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Container<'a> {
    None,
    Tmux {
        name: &'a str,
    },
    /// `--hosted`（名字由 ccm 铸）：后端替人起、不接进去时带 `--detach`。
    Hosted,
}

/// 渲染 ccm 调用行所需的全部输入。
#[derive(Debug, Clone)]
pub(crate) struct CliSpec<'a> {
    /// 起哪一家（线上的 kind）：resume 怎么写、能不能选号都按它；`--ccm-agent` 恒显式写出。
    pub agent: &'a str,
    pub action: Action<'a>,
    pub container: Container<'a>,
    pub cwd: Option<&'a str>,
    /// 判好的号（`launch_account::Settled`，与起会话那一步同一个类型）：账号库里的一个号 ⇒ `--account <名> --ccm-no-pin`（起在它上面、不钉）· 账号 0 ⇒ `--base` ·
    /// 没表态（继承）⇒ 一个旗标都不吐（省略在 ccm 上有确定语义：`plan.rs::account_for`；只有本机那条路交它，远端那台的继承态不是 monitor 的环境）。
    pub(crate) account: &'a Settled,
    pub model: Option<&'a str>,
    /// 等于默认启动器时**不吐** `--launcher`。
    pub launcher: &'a str,
    pub default_launcher: &'a str,
    pub args: &'a [&'a str],
    pub ccm_path: &'a str,
    /// 经哪条别名起（`ccm @别名 …`：那一段合下来的几格在 ccm 那一侧合，这里给的旗标盖过它）；`None` ⇒ 不经别名。
    pub alias: Option<&'a str>,
    /// 建进 tmux 之后不接进去（`--detach`，只对新建 tmux 容器那一形有意义）：后端自己替人起会话时用（tab 栏批量在 tmux 里起）。
    pub detach: bool,
    /// 那一行在 Windows 本机跑（PowerShell）：工作目录照 Windows 认绝对路径（`shell_quote_core::windows_free_path_ok`），别处照 POSIX。
    pub windows: bool,
}

/// 一个维度在 CLI 语境下要说的话。`None` = **说不出** ⇒ 整条放弃。
type Flags = Option<Vec<String>>;

/// 维度表的 `applies` + `cli_flags` + `caps`，**顺序即契约**（与命令里各旗标的先后同序）。
/// `face` 是 [`launch_face`] 已经认出的那一家（不另认一次）。
fn dimension_flags(
    spec: &CliSpec,
    face: &crate::agents::LaunchFace,
    caps: &BTreeSet<String>,
) -> Result<Vec<(&'static str, Vec<String>)>, Refusal> {
    let mut out = Vec::new();
    // 能力检查与 flags 逐维度交错：「缺能力」与「说不出」同时成立时理由取先到的那一维。
    for dim in DIMENSION_ORDER {
        if !(dim.applies)(spec) {
            continue;
        }
        for cap in dim.caps {
            if !caps.contains(*cap) {
                return Err(Refusal::DimensionNeedsCap {
                    dim: dim.id.to_string(),
                    cap: cap.to_string(),
                });
            }
        }
        match (dim.cli_flags)(spec, face) {
            None => return Err(Refusal::DimensionCannotSpeak(dim.id.to_string())),
            Some(f) => out.push((dim.id, f)),
        }
    }
    Ok(out)
}

/// 一个维度在 CLI 侧的三个钩子。`caps` 只向**已触发**的维度收集。
struct Dim {
    id: &'static str,
    applies: fn(&CliSpec) -> bool,
    cli_flags: fn(&CliSpec, &crate::agents::LaunchFace) -> Flags,
    caps: &'static [&'static str],
}

/// **顺序即契约**：`agent` < `account` < `model`。
/// 由 `a_fully_loaded_invocation_emits_every_part_in_registry_order`（全触发、逐字节比整条命令）钉住。
const DIMENSION_ORDER: &[Dim] = &[
    Dim {
        id: "agent",
        // **恒真** —— 同账号维度：不说是哪一家 ＝ ccm 落默认那一家，起错家也不报错。
        applies: |_| true,
        cli_flags: |s, _| Some(vec![flag::AGENT.into(), s.agent.to_string()]),
        caps: &["agent"],
    },
    Dim {
        id: "account",
        // **恒真** —— 账号维度必须永远显式表态（沉默 = 意外身份切换）；继承是「表了态的省略」。
        applies: |_| true,
        cli_flags: |s, _| match s.account {
            Settled::Base => Some(vec![flag::BASE.into()]),
            // 后端渲的这一行（起会话框 · 恢复 · 换号重启 · 一组起）起在这个号上、一律不钉：钉只给命令行显式点名的 `--account`（`plan::asks_pin`）。
            Settled::Account(a) => Some(vec![
                flag::ACCOUNT.into(),
                a.name.to_string(),
                flag::NO_PIN.into(),
            ]),
            Settled::Unsaid => Some(vec![]),
        },
        caps: &["account"],
    },
    Dim {
        id: "model",
        // 条件式：没配偏好时 agent 用它自己的默认模型 —— 那正是用户的期望。
        // 说法照那一家的 `model_args`（交给 agent 的那一侧，ccm 原样透传）；那一家起会话选不了模型 ⇒ 说不出。
        applies: |s| s.model.is_some(),
        cli_flags: |s, face| Some((face.model_args?)(s.model.unwrap_or_default(), None)),
        caps: &["model"],
    },
];

/// `spec → ccm 调用行`。`caps` = 这台 ccm 会哪些（渲染就在那台后端里，问的是它自己）。
pub(crate) fn render_ccm_invocation(
    spec: &CliSpec,
    caps: &BTreeSet<String>,
) -> Result<String, Refusal> {
    Ok(ccm_argv(spec, caps)?
        .iter()
        .map(|t| crate::platform::shell::dialect::posix_word(t))
        .collect::<Vec<_>>()
        .join(" "))
}

/// 同一行给 PowerShell（Windows 本机终端）：`argv[0]` 是入口的绝对路径 ⇒ `& '<路径>' …`
/// （PowerShell 里带引号的命令名要 `&` 才叫得起来）。
///
/// 每个词都经 [`ps_literal`](crate::platform::shell::dialect::ps_literal) 写成单引号字面量，不照 POSIX 的「安全字符裸放」：
/// 裸的 `--` 是 PowerShell 自己的「参数到此为止」记号、会被吃掉（同别名那一形的 `PS_END`）；`@名` 是摊开变量；
/// `--%` 停止解析 · `--x=a.b` 在 `.` 处被劈开；POSIX 引号 `'\''` 在 PowerShell 里会断开字面量、后面的字当语句跑。
/// 交给原生程序那一下 PowerShell 5.1 会劈开或丢掉的词照那一格拒（[`ps_word_ok`]）。
pub(crate) fn render_ccm_invocation_ps(
    spec: &CliSpec,
    caps: &BTreeSet<String>,
) -> Result<String, Refusal> {
    let tokens = ccm_argv(spec, caps)?;
    let (head, rest) = tokens.split_first().ok_or(Refusal::AttachNeedsTmux)?;
    for t in rest {
        ps_word_ok(spec, t)?;
    }
    Ok(std::iter::once(format!(
        "& {}",
        crate::platform::shell::dialect::ps_literal(head)
    ))
    .chain(
        rest.iter()
            .map(|t| crate::platform::shell::dialect::ps_literal(t)),
    )
    .collect::<Vec<_>>()
    .join(" "))
}

/// PowerShell 那一行里的一个词（入口之后的每一个）：PowerShell 5.1 交给原生程序时自己拼命令行，有三形会被劈开或丢掉 ⇒ 拒：
/// 带 `"`（不转义，参数从那里断开）· 带空白又以 `\` 结尾（补的那个收尾 `"` 被 `\` 转成字面引号，后面几个词并进来）·
/// 空串（整个丢掉，后面的错位一格）。拒的那一格照词是哪一格写：工作目录 · 接回的名字 · 新建的会话名 · 其余算交给 agent 的参数。
/// POSIX 那一行不过这一道：单引号里这几形都只是字。
fn ps_word_ok(spec: &CliSpec, t: &str) -> Result<(), Refusal> {
    let splits =
        t.is_empty() || t.contains('"') || (t.contains(char::is_whitespace) && t.ends_with('\\'));
    if !splits {
        return Ok(());
    }
    let value = format!("{t:?}");
    let attach = matches!(spec.action, Action::Attach { .. });
    Err(match spec.container {
        Container::Tmux { name } if attach && t == name => Refusal::FreeTextRefused {
            slot: FreeTextSlot::AttachTarget,
            value,
        },
        Container::Tmux { .. } if t.starts_with(&format!("{}=", flag::TMUX)) => {
            Refusal::IdentifierRefused {
                slot: IdentifierSlot::TmuxName,
                value,
            }
        }
        _ if spec.cwd == Some(t) => Refusal::FreeTextRefused {
            slot: FreeTextSlot::Cwd,
            value,
        },
        _ => Refusal::FreeTextRefused {
            slot: FreeTextSlot::AgentArg,
            value,
        },
    })
}

/// 同一行的 argv 形（不过 shell，`argv[0]` 是 `ccm_path`）：后端自己起这一趟时用它（[`render_ccm_invocation`] 就是把它逐个引号化连起来）。
pub(crate) fn ccm_argv(spec: &CliSpec, caps: &BTreeSet<String>) -> Result<Vec<String>, Refusal> {
    ccm_argv_among(crate::agents::REGISTRY, spec, caps)
}

/// [`ccm_argv`] 的可喂夹具那一半：认是哪一家 · 那一家有没有账号这一维都问 `registry`。
pub(crate) fn ccm_argv_among(
    registry: &[crate::agents::Adapter],
    spec: &CliSpec,
    caps: &BTreeSet<String>,
) -> Result<Vec<String>, Refusal> {
    for c in CLI_REQUIRED_CAPS {
        if !caps.contains(*c) {
            return Err(Refusal::MissingCap((*c).to_string()));
        }
    }
    let need = |c: &str| -> Result<(), Refusal> {
        if caps.contains(c) {
            Ok(())
        } else {
            Err(Refusal::MissingCap(c.to_string()))
        }
    };

    // `ccm [交给 agent 的…] -- [ccm 自己的…]`：两半分开收，最后按 [`join_halves`] 拼。
    let mut tokens: Vec<String> = vec![spec.ccm_path.to_string()];
    let mut ours: Vec<String> = Vec::new();

    // attach 不起 agent：`ccm -- --attach <名>` 不接受任何修饰 flag，也不问是哪一家。
    if let Action::Attach { .. } = spec.action {
        let Container::Tmux { name, .. } = spec.container else {
            return Err(Refusal::AttachNeedsTmux);
        };
        need("attach")?;
        existing_name_ok(name)?;
        ours.push(flag::ATTACH.into());
        ours.push(name.to_string());
        return Ok(join_halves(tokens, ours));
    }
    let face = launch_face(registry, spec.agent)?;
    // `@别名` 只许打头（ccm 只认第一个词是 `@名`）。
    if let Some(a) = spec.alias {
        tokens.push(format!("@{a}"));
    }

    match spec.action {
        Action::Resume { sid } => {
            if !shell_quote_core::session_id_ok(sid) {
                return Err(Refusal::IdentifierRefused {
                    slot: IdentifierSlot::Sid,
                    value: format!("{sid:?}"),
                });
            }
            // resume 怎么写是那一家的事（`--resume <sid>` 旗标形 · `resume <sid>` 子命令形），写在 `--` 左边、ccm 原样交过去。
            tokens.push(face.resume_token.to_string());
            tokens.push(sid.to_string());
        }
        // 起新会话是 ccm 自己的位置词 `new`，写在 `--` 右边第一个（`ccm -- new …`）。
        Action::New => ours.push("new".into()),
        Action::Attach { .. } => {}
    }
    identifiers_ok(spec)?;
    if matches!(spec.account, Settled::Account(_))
        && crate::agents::account_env_among(registry, spec.agent).is_none()
    {
        return Err(Refusal::AgentNoAccounts {
            agent: crate::agents::family_said_among(registry, spec.agent),
        });
    }
    if let Container::Tmux { name, .. } = spec.container {
        need("tmux")?;
        if crate::control::sessions::terminals::gate_rules::new_tmux_name_issue(name).is_some() {
            return Err(Refusal::IdentifierRefused {
                slot: IdentifierSlot::TmuxName,
                value: format!("{name:?}"),
            });
        }
        ours.push(format!("{}={name}", flag::TMUX));
        if spec.detach {
            ours.push(flag::DETACH.into());
        }
    }
    if spec.container == Container::Hosted {
        ours.push(flag::HOSTED.into());
        if spec.detach {
            ours.push(flag::DETACH.into());
        }
    }

    // 维度吐的旗标分两半：模型那一维（照那一家 `model_args` 出）是 agent 的，其余是 ccm 的。
    for (dim, flags) in dimension_flags(spec, &face, caps)? {
        if dim == "model" {
            tokens.extend(flags);
        } else {
            ours.extend(flags);
        }
    }

    if let Some(cwd) = spec.cwd {
        let form_ok = if spec.windows {
            shell_quote_core::windows_free_path_ok(cwd)
        } else {
            shell_quote_core::posix_free_path_ok(cwd)
        };
        if !form_ok {
            return Err(Refusal::FreeTextRefused {
                slot: FreeTextSlot::Cwd,
                value: format!("{cwd:?}"),
            });
        }
        ours.push(flag::CWD.into());
        ours.push(cwd.to_string());
    }
    if spec.launcher != spec.default_launcher {
        ours.push(flag::LAUNCHER.into());
        ours.push(spec.launcher.to_string());
    }
    if let Some(a) = spec.args.iter().find(|a| !shell_quote_core::arg_text_ok(a)) {
        return Err(Refusal::FreeTextRefused {
            slot: FreeTextSlot::AgentArg,
            value: format!("{a:?}"),
        });
    }
    tokens.extend(spec.args.iter().map(|a| (*a).to_string()));
    Ok(join_halves(tokens, ours))
}

/// 起哪一家：只经 [`crate::agents::pick_kind_among`] 认。这一行要的是那一家的 kind 原样：认出的那一家不是
/// 写的那个名字（空 ⇒ 落了默认那一家 · 带空白 ⇒ 去掉空白才认出）⇒ 拒（起错家比起不来更坏）。拒的那句都照同一份 `registry` 列。
fn launch_face(
    registry: &[crate::agents::Adapter],
    agent: &str,
) -> Result<crate::agents::LaunchFace, Refusal> {
    match crate::agents::pick_kind_among(registry, Some(agent)) {
        Ok((kind, face)) if kind == agent => Ok(face),
        Ok(_) => Err(Refusal::UnknownAgent(crate::agents::unknown_agent_said(
            registry, agent,
        ))),
        Err(said) => Err(Refusal::UnknownAgent(said)),
    }
}

/// 一个**已有**会话的名字：拒绝集（控制符 · 欺骗字符 · `:`）＋ 非空（`control/sessions/terminals/gate_rules.rs`，全仓唯一一份）。
fn existing_name_ok(name: &str) -> Result<(), Refusal> {
    match crate::control::sessions::terminals::gate_rules::existing_tmux_name_issue(name) {
        None => Ok(()),
        Some(_) => Err(Refusal::FreeTextRefused {
            slot: FreeTextSlot::AttachTarget,
            value: format!("{name:?}"),
        }),
    }
}

/// 拼进命令之前，几个标识符与账号目录各过各的那一条（判定都住共享 crate）。
fn identifiers_ok(spec: &CliSpec) -> Result<(), Refusal> {
    let bad = |slot, v: &str| {
        Err(Refusal::IdentifierRefused {
            slot,
            value: format!("{v:?}"),
        })
    };
    if let Settled::Account(a) = spec.account {
        if !shell_quote_core::account_name_ok(&a.name) {
            return bad(IdentifierSlot::Account, &a.name);
        }
    }
    if let Some(m) = spec.model.filter(|m| !shell_quote_core::model_name_ok(m)) {
        return bad(IdentifierSlot::Model, m);
    }
    Ok(())
}

/// `<ccm> <交给 agent 的…> -- <ccm 自己的…>`：ccm 那一半空、而 agent 那一半里没有 `--` ⇒ 不写 `--`；
/// agent 那一半里有它自己的 `--` ⇒ 末尾照样补一个（按最后一个 `--` 切，空的 ccm 部分也得标出来）。
fn join_halves(mut agent: Vec<String>, ours: Vec<String>) -> Vec<String> {
    if !ours.is_empty() || agent.iter().skip(1).any(|a| a == flag::END) {
        agent.push(flag::END.into());
        agent.extend(ours);
    }
    agent
}

// 那一行的字节表（本包的渲染判据与拨号那一侧的远端命令判据共用）。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../../../tests/backend/control/sessions/launch/launch_render/ccm_invocation_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/launch/launch_render/ccm_invocation_tests.rs"]
mod tests;
