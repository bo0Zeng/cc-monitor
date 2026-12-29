//! `ccm` —— **后端的原生终端命令**。
//!
//! 〔用户定，逐字〕「**ccm 应当就是后端的原生命令，跟起会话那些东西一样，
//! 后端不是有原生命令吗？后端的原生命令就是 ccm，然后加各种参数实现其他功能**」。
//! 〔用户定，逐字〕「后端**只有一个**……**不要有什么 bash 脚本**，
//! **不要有什么单独的 ccm**。**所有命令只许有一处**，其他都是**根据传参来调用**。」
//!
//! # 同一份实现两种模式
//!
//! - **常驻**：`cc-monitor-backend` 起来接流，别人连它（`stream/entry.rs` 的流模式）。
//! - **一次性**：在用户终端里认 argv，做完就走 —— **就是本模块**。
//!
//! # 怎么进到这里
//!
//! **只经 [`route`] 这一处**，分流看两样：
//! - **被叫成什么**（`argv[0]` 的名字）：是 ccm 自己（`ccm` / 后端本名，[`is_own_name`]）⇒ 往下看参数；
//!   是别的名字（`~/.cc-monitor/bin/<名>` 那条指向 ccm 的链接）⇒ 等同 `ccm @<名> …`，参数一律归 ccm 这一趟。
//! - **参数**：打头是 `--` 且紧跟一个后端词（认不认由入口交下来的那一问答）⇒ 后端（流 / 子命令）；其余一律是 ccm 这一趟
//!   （没有 `--` ⇒ 整行交给 claude；打头是 `@<名>` ⇒ 用配置文件里那一段，见 `control/sessions/launch/aliases/profile.rs`）。
//!
//! 实现只有这一处：链接、`@<名>`、直接敲的 `ccm …` 都落到同一个 [`run`]。
//!
//! ⚠ **它不是一条 wire 子命令**，所以**不进子命令闸门**（`stream::cli::is_subcommand`）、也不进
//! `src/doc/IPC-PROTOCOL.md` §10：那份文档是 monitor↔backend 的**冻结线上契约**，
//! 而这里是**用户终端**的命令面，两者的读者与兼容性义务都不同。
//! 这个决定不是靠「没人查」成立的 —— `protocol_doc_guard::TERMINAL_SURFACE_FILES`
//! 把它登记成一个受管例外，并**另立一格**（每个旗标都要能在 [`USAGE`] 里找到）。
//!
//! # **没有**做到的，逐条写在这里（别读成做到了）
//!
//! - **信任这个目录吗**：ccm 自己不替用户答 —— 不写 `~/.claude.json` / `~/.codex/config.toml`，
//!   也不往会话里按键；用户在终端里直接敲的那一趟照样由 agent 自己问。cc-monitor 经后端起 / 重启会话时，
//!   后端在起之前把工作目录标进要用的那个号（`accounts::manage::trust_share_exec::pretrust`），不在这里。
//! - **`--help` 的正文**：旧实现是 `sed` 自己的注释块；这里是 [`USAGE`] 常量，**文本不同**。

mod egress;
pub mod on_path;
pub mod plan;
pub mod user_path;

use crate::ccm_line::{argv, is_own_name, PROFILE_SIGIL, SUBCOMMAND_WORD};
use crate::platform::child::Child;
use argv::{Die, Early, Parsed};
use copy_core::copy_text;
use plan::{AccountsList, Env, Plan};

/// 这套 CLI 的版本号（`--ccm-probe` 的 `version=` · 帧 `ccm-probe` 的 `version`）。**行为变了就要动它**。
///
/// `4` 是最后一版 bash 实现；`5` 起是**后端的原生命令**（本模块）；`6` 起是 claude 的壳（
/// 位置动作取消、不认的词原样交 agent、诊断口改 `--ccm-*`）；`7` 起认 `@<名>` 与按被叫成的名字取配置文件里那一段。
pub(crate) const CCM_VERSION: &str = "7";

/// 认得的 agent。**闭集只有一处住址**：注册表里带起会话事实的那几家
/// （`agents::launchable_kinds`）。这里另写一份闭集常量，就是同一件事的两处。
pub(crate) fn agents() -> Vec<&'static str> {
    crate::agents::launchable_kinds()
}

/// 能力 token。消费者（`ccm_invocation.rs::CLI_REQUIRED_CAPS` / 前端）据此判断
/// 「这条命令渲出来对面认不认」。
///
/// # 加 / 删一个 token 之前：谁在数它
///
/// - `tests/common/guard-core/rules/plugin_class_registry.rs` —— 数**个数**：加 token ⇒ 那个数跟着改，否则当场红。
/// - `src/backend/control/sessions/launch/launch_render/ccm_invocation.rs` —— `CLI_REQUIRED_CAPS`
///   与判据自带的 `STATIC_CAPS_EXPECTED`，两处都是**子集检查** ⇒ 加 token 安全。
/// - `tests/e2e/ccm-contract-parity.sh` —— 数 `capabilities=` 覆不覆盖 TS 那一份，同样是**⊇**。
/// - `src/frontend/shell/build.rs` 的 `extract_capabilities` 抠的是 backend 流模式那个同名常量，与本常量无关。
///
/// # `base-url-across-tmux` 是怎么来的
///
/// 它声明的是「**我会把那一家的地址变量（`ANTHROPIC_BASE_URL` 那一类）带过 tmux 的进程边界**」——
/// tmux server 的 `update-environment` 默认列表不含它，外层那句 `export`
/// 在边界上会被整个吃掉（`plan.rs` 那段注释逐字「账号注入 100% 失效，**实测过**」）。
/// 带过去的只有用户自己的端点；我们的中转地址属于某个号，pane 里那一趟按目标账号自己问。
///
/// 🔴 **这件事我们早就做到了，只是一直没说**：`plan.rs` 的容器分支把它显式化进载荷内侧。
/// 当时本机起会话那边按「探不到就不放行」照旧挡着，**挡的却是一件我们自己已经做到的事** ——
/// 「实现与申报不一致，而守它的东西看不见那个字段」（那道挡板随起会话只交一行 `ccm …` 删了）。
/// 本 token 补的就是**申报**那一半；驱动它的判据是
/// [`tests::the_base_url_token_is_declared_because_the_tmux_path_really_forwards_it`]。
pub const CAPABILITIES: &[&str] = &[
    "new",
    "resume",
    "attach",
    "tmux",
    "account",
    "model",
    "cwd",
    "agent",
    "launcher",
    "print",
    "detach",
    "tmux-size",
    "tmux-base",
    "backend-discover",
    "account-via-backend",
    "base-url-across-tmux",
];

/// 上面那张 [`CAPABILITIES`] 里，**载体是 tmux** 的那几条 —— 一条一条的依据：
///
/// 没有 tmux 的平台上 `--ccm-probe` 自报时摘掉它们（[`ccm_launcher_with`]）。
/// 与「真靠 tmux 的那几条」两向相等，由 `target_parity_guard.rs` 的
/// `every_ccm_capability_that_rides_tmux_is_declared_tmux_carried` 用真解析器 ＋ 真计划现推钉着。
/// `attach` 不在这里：接回按宿主分 —— `--attach <名>` 先认托管名单（瘦客户端接上，哪个平台都做得到），认不到才落 `tmux attach`。
pub const CCM_TMUX_CARRIED: &[&str] = &[
    "base-url-across-tmux", // 名字就是「跨 tmux 的边界」
    "detach",               // 实现就是 `tmux detach`
    "tmux",                 // 它本身
    "tmux-base",            // tmux 的 `base-index`
    "tmux-size",            // tmux 窗格尺寸
];

/// `ccm --ccm-probe` 自报的能力：没有 tmux 的平台档上摘掉载体是 tmux 的那几条（[`CCM_TMUX_CARRIED`]）。
/// 平台档是入参，本机是 Linux 也能算出「Windows 那一份会吐什么」。
pub fn ccm_launcher_with(p: crate::platform::tmux::TmuxPlatform) -> Vec<&'static str> {
    let no_tmux = crate::platform::tmux::tmux_present(p, None) == Some(false);
    CAPABILITIES
        .iter()
        .copied()
        .filter(|c| !(no_tmux && CCM_TMUX_CARRIED.contains(c)))
        .collect()
}

/// 撞名时那句话的**唯一格式串**。
/// ⚠ 结尾那两个字符是**反斜杠 + n**，不是一个真换行 —— 它是一条 **`printf` 格式串**：
/// 要被原样拼进 `--ccm-print` 吐的那条 shell 里（`printf '<本串>' '<名字>'`），
/// 由**那个 shell 里的 printf** 去解释它。写成真换行的话，`--ccm-print` 吐出来的命令会断成两行。
/// 自己要打这句话时（`execute` 的撞名出口）记得把它译回真换行。
/// 句子住文案表（`beCcm.nameTaken.say`，占位符 `{name}` 在这里填成 printf 的 `%s`）。
pub(crate) static NAME_TAKEN_FMT: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.nameTaken.say", &[("name", "%s")]) + "\\n");

/// 撞名（[`NAME_TAKEN_FMT`] 那一句）时 ccm 退的码：真跑那一出口、`--ccm-print` 那一串、交那一行的一方（`session_open` 认它判「会话名被占」）都取它。
pub(crate) const NAME_TAKEN_EXIT: i32 = 3;

/// 容器里那条内层命令**自检没过**时的那句话。形状与理由同 [`NAME_TAKEN_FMT`]
/// （`printf` 格式串，结尾是反斜杠 + n）。退出码 `4`（起不来）；它前面一行是自检那一趟**自己的原话**。
///
/// 会话**留着不收**：pane 里有同一句原话，是用户看得见的唯一现场；收会话是破坏性动作，
/// 有它自己的三道门（`§34`），不在这条路上顺手做。
pub(crate) static SELF_CHECK_FAILED_FMT: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.selfCheckFailed.say", &[("name", "%s")]) + "\\n");

/// `--help` 的正文。**每个认得的旗标都要在这里有一行** ——
/// 由 `protocol_doc_guard` 那条受管例外的配套判据机检。
/// 正文住文案表（`beCcm.usage.body`）。
pub(crate) static USAGE: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.usage.body", &[]));

// 按哪一家起会有什么不同（默认启动器 · 嵌套标记 · cc-bus 身份 · 身份面 · pidfile）全是适配层那一格
// （`agents::LaunchFace`），`plan::build_among` 一处问完；本模块不认识任何一家的名字。

/// 入口注入的「这台的账号清单成品」（`accounts-list` 那一份，入参 = 家目录 · 起哪一家）：起会话用哪个号只经 `launch_account::pick` 判，
/// 它要的「能不能用」在观测层算（control 不引用 observe）。只在真要判号的时候读。
pub(crate) type AccountsScan = fn(&std::path::Path, &str) -> AccountsList;

/// 被叫成的那个名字若是一段配置的名字 ⇒ 那个名字（`argv[0]` 取最后一段；Windows 上去掉 `.exe`）。
/// 是 ccm 自己、或根本当不了配置名（形状不对）⇒ `None`，照 ccm 本身走。
pub(crate) fn profile_called(argv0: &str) -> Option<String> {
    let base = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
    let base = base
        .len()
        .checked_sub(4)
        .filter(|&k| base.is_char_boundary(k) && base[k..].eq_ignore_ascii_case(".exe"))
        .map_or(base, |k| &base[..k]);
    (!is_own_name(base)
        && crate::control::sessions::launch::aliases::profile::name_ok(base).is_ok())
    .then(|| base.to_string())
}

/// 这一趟交给谁：ccm（壳）还是后端 —— **唯一的分流口**（入口 `stream/entry.rs` 只认它）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// 当 `ccm` 用：交给 [`run`] 的那串 argv（`[@<名>] [交给 claude 的…] -- [ccm 自己的…]`）。
    Ccm(Vec<String>),
    /// 当后端用：一次性子命令或流模式的 argv（已去掉打头的 `--`）。
    Backend(Vec<String>),
}

/// ccm 那一串是不是托管终端那一跳：`-- --host-run …`（只许紧跟打头的 `--`）。交回 `--host-run` 之后那一串。
/// sessions 把它登成自己那一格托管进程那一形的「认参数」（`registry/sessions.rs`）；二进制入口照登记处分岔，认出来 ⇒
/// `host::managed::run::process`（自己的单线程运行时），不进 ccm 也不进后端。
pub fn host_run_args(args: &[String]) -> Option<&[String]> {
    (args.first().map(String::as_str) == Some(argv::flag::END)
        && args.get(1).map(String::as_str) == Some(argv::flag::HOST_RUN))
    .then(|| &args[2..])
}

/// 在入口那个运行时上跑完一段异步的（没有运行时 ⇒ 当场起一个单线程的）。
fn block_on(f: impl std::future::Future<Output = i32>) -> i32 {
    match tokio::runtime::Handle::try_current() {
        Ok(h) => tokio::task::block_in_place(|| h.block_on(f)),
        Err(_) => match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(f),
            Err(e) => die(&e.to_string()),
        },
    }
}

/// 分流：`argv0` 是这个进程被叫成的名字，`args` 是其后那一串。
/// - 被叫成一段配置的名字（[`profile_called`]）⇒ ccm，前面补上 `@<名>`（参数一个都不进后端）；
/// - 打头的 `--` 紧跟一个 `is_backend_word` 认的词 ⇒ 后端（argv = `--` 之后那一串；
///   第一个 `--` 就是分隔，后端子命令自己的参数里再出现 `--` 也不会被误切）。
///   后端认哪些词由入口交下来（`stream::entry::is_backend_word`）：本层不知道后端有哪些子命令；
/// - 其余一律当 ccm（[`parse_entry`] 切两半，没有 `--` 整行交 claude）。零参数是「起一个 claude」。
///
/// 🔴 **它必须排在 `split_stream_flags` 之前**：那一步会把 `--stream` / `--tz` 从 argv 里**任意位置**剥掉，
/// 而 `ccm --tz x` 里那个是要原样交给 agent 的。
pub fn route(argv0: &str, args: &[String], is_backend_word: impl Fn(&str) -> bool) -> Entry {
    if let Some(name) = profile_called(argv0) {
        let mut v = vec![format!("{PROFILE_SIGIL}{name}")];
        v.extend(args.iter().cloned());
        return Entry::Ccm(v);
    }
    if args.first().map(String::as_str) == Some(argv::flag::END)
        && args.get(1).is_some_and(|w| is_backend_word(w))
    {
        return Entry::Backend(args[1..].to_vec());
    }
    Entry::Ccm(args.to_vec())
}
/// 「我是被怎么叫进 `ccm` 模式的」—— 容器路要在 pane 里**把自己再叫一次**，叫法就是这一段 ＋ 内层参数（`plan::build` 那条 `inner`）。
/// 恒是 `[argv0]`；被叫成一段配置的名字时换成同一目录下的 `ccm`（内层参数已经是合并好的完整选项，再叫一次那个名字会把配置叠两遍）。
pub fn self_invocation(argv: &[String]) -> Vec<String> {
    argv.first()
        .map(|a0| match profile_called(a0) {
            Some(name) => format!("{}{SUBCOMMAND_WORD}", &a0[..a0.len() - name.len()]),
            None => a0.clone(),
        })
        .into_iter()
        .collect()
}

/// 这一趟的意图：`@<名>` 打头 ⇒ 配置文件里那一段合并上命令行当场给的（`book` 只在这一形才读）；否则照命令行（[`argv::parse_layered`] 不带配置层）。
/// `@` 后面那段当不了配置名（`@README.md 讲讲`）⇒ 不是配置，整行照旧交 agent。
/// 一并交回每一项来自哪一层（命令行那一层名字是空串；`--ccm-print` 的「来自」照它写）。
pub(crate) fn parse_entry(
    args: &[String],
    book: impl FnOnce() -> Result<crate::control::sessions::launch::aliases::profile::Book, String>,
) -> Result<(Parsed, Vec<argv::Origin>), Die> {
    use crate::control::sessions::launch::aliases::profile;
    let named = args
        .first()
        .and_then(|a| a.strip_prefix(PROFILE_SIGIL))
        .filter(|n| profile::name_ok(n).is_ok());
    match named {
        Some(name) => {
            let b = book().map_err(Die)?;
            // 托管入口（那一段合下来写了 `--hosted`，如 `cch`）：第一个词是它的（`ls` · `attach`）就归它，其余照那一段。
            if let Some(words) = argv::hosted_entry(&args[1..]) {
                let hosted = matches!(
                    profile::resolve(&b, name, &[]).map(|r| r.parsed),
                    Ok(Parsed::Opts(o)) if o.hosted
                );
                if hosted {
                    return argv::parse_layered(&[], &words?);
                }
            }
            profile::resolve(&b, name, &args[1..])
                .map(|r| (r.parsed, r.origins))
                .map_err(Die)
        }
        None => argv::parse_layered(&[], args),
    }
}

/// 没有终端可交互、又没有 `--` ⇒ 不起 claude 时的退出码（与下面 [`run`] 那四档分开）。
pub(crate) const EXIT_NO_TERMINAL: i32 = 5;

/// [`route`] 落进「起一个 claude」那一支之后的第一道判断（纯函数）：没有 `--`（整行要交给 claude）、
/// stdin 与 stdout 都不是终端 ⇒ 不起。被别的程序经管道驱动的裸调用多半是要叫后端却漏了 `--`，
/// 起一个没人能交互的 claude 只会白花钱。有 `--` 的（`--ccm-print` · `--ccm-tmux --detach` · 诊断口）不看终端。
pub(crate) fn refuses_without_terminal(args: &[String], stdin_tty: bool, stdout_tty: bool) -> bool {
    argv::last_end(args).is_none() && !stdin_tty && !stdout_tty
}

/// 一次性模式的入口。返回**退出码**。
///
/// 退出码的五档（前四档与旧实现逐字同义，消费者按码分支）：
/// `0` 正常 · `2` 用法错（`die`）· `3` 会话名被占 · `4` 起不来 · `5` 没有终端又没有 `--`（[`EXIT_NO_TERMINAL`]）。
/// `process_argv` ＝ 这个进程的整条 argv，由调用方交（argv 只在 `main.rs` 取一次，经 `stream/entry.rs::run` 递到这里）；
/// 本模块不自己读 `std::env::args`。
pub fn run(
    args: &[String],
    process_argv: &[String],
    own: &crate::platform::fs::Own,
    accounts: AccountsScan,
) -> i32 {
    use std::io::IsTerminal;
    // 托管名单的家：铸托管名避让 · resume 认托管那几行 · `--attach` 都凭它（`host::managed::installed`）。
    crate::host::managed::install(own);
    let env = Env::from_process(process_argv);
    let parsed = parse_entry(args, || {
        crate::control::sessions::launch::aliases::profile::read_at(&env.home)
    });
    // 真要起会话才看有没有终端：立即答完的（如 `cch ls`）· 用法错（照实说哪里错）不看。
    if matches!(parsed, Ok((Parsed::Opts(_), _)))
        && refuses_without_terminal(
            args,
            std::io::stdin().is_terminal(),
            std::io::stdout().is_terminal(),
        )
    {
        eprintln!("{}", copy_text("beCcm.noTerminal.say", &[]));
        return EXIT_NO_TERMINAL;
    }
    let (parsed, origins) = match parsed {
        Ok(p) => p,
        Err(Die(msg)) => return die(&msg),
    };
    match parsed {
        Parsed::Early(Early::Version) => {
            println!("ccm {CCM_VERSION}");
            0
        }
        Parsed::Early(Early::Help) => {
            print!("{}", *USAGE);
            0
        }
        Parsed::Early(Early::Hosts) => {
            use crate::host::managed::home;
            let now = i64::try_from(crate::common::time::now_secs()).unwrap_or(i64::MAX);
            print!(
                "{}",
                home::listing(&home::alive(own), now, &crate::common::time::Tz::here())
            );
            0
        }
        Parsed::Early(Early::Probe) => {
            // `self=` 答的是「怎么叫我」—— 按 `self_invocation` 原样报（整段 join，不私自只取 argv0）。
            let me = env
                .self_argv
                .iter()
                .map(|a| crate::platform::shell::dialect::posix_word(a))
                .collect::<Vec<_>>()
                .join(" ");
            print!("{}", probe_output(&me));
            0
        }
        Parsed::Opts(o) => {
            let Planned {
                plan,
                env,
                upstream,
            } = match plan_of(&o, env, true, accounts) {
                Ok(p) => p,
                Err(Die(msg)) => return die(&msg),
            };
            if o.print {
                // 那条命令进 stdout（照原样能交给 shell）；「来自」那一节进 stderr，每行是注释（混进去一起交给 shell 也不改那条命令）。
                println!("{}", plan::render_for(&plan, plan::terminal_shell()));
                eprint!(
                    "{}",
                    plan::render_from(&plan::from_rows(
                        &o,
                        &origins,
                        &env,
                        &|| accounts(&env.home, &o.agent),
                        &plan,
                    ))
                );
                return 0;
            }
            execute(plan, upstream.as_ref(), own)
        }
    }
}

/// 账号载体与找上游的那两个变量名只有**知道是哪一家**才问得出来 ⇒ 解析完 argv 再补这四格（名字问注册表那一家的格）。
/// `inherit` ＝ 读继承值的那只手（`None` ＝ 不继承：别名预览）；没有这一维的家 ⇒ 名字空串、继承值不读。
#[expect(
    clippy::type_complexity,
    reason = "读继承值的那只手只在这一处收，另起类型名只为过这条提示"
)]
fn agent_env(agent: &str, env: &mut Env, inherit: Option<&dyn Fn(&str) -> Option<String>>) {
    env.account_env = crate::agents::account_env_of(agent)
        .unwrap_or_default()
        .to_string();
    env.long_token_env = crate::agents::long_token_env_of(agent);
    env.base_url_env = crate::agents::base_url_env_of(agent)
        .unwrap_or_default()
        .to_string();
    let read = |k: &str| {
        inherit
            .filter(|_| !k.is_empty())
            .and_then(|g| g(k))
            .filter(|v| !v.is_empty())
    };
    env.inherited_config_dir = read(&env.account_env);
    env.inherited_base_url = read(&env.base_url_env);
}

/// 解析好的 argv ＋ 一份环境 ⇒ 那一条计划。**真跑、`--ccm-print`、别名预览（[`answer_print`]）都从这里拿计划**，
/// 三条路结构上不可能各算各的。
///
/// `inherit_account`：要不要读**这个进程**环境里继承来的账号目录变量。一次性模式（用户终端里敲的）要；
/// 别名预览不要 —— 那一问答的是「从一个新终端敲这条别名」，常驻后端进程身上的变量不是那个终端的。
fn plan_of(
    o: &argv::Opts,
    mut env: Env,
    inherit_account: bool,
    accounts: AccountsScan,
) -> Result<Planned, Die> {
    let get = |k: &str| std::env::var(k).ok();
    agent_env(
        &o.agent,
        &mut env,
        inherit_account.then_some(&get as &dyn Fn(&str) -> Option<String>),
    );
    // ★★ **铸名避让在这里就问那张唯一的会话快照**。
    //
    // 用户定，逐字：「不就是先校验冲突然后取名吗? **搞个 hash 表**不就好了」。
    // 那张表就是 `common::session_snapshot`（`TakenNames` 的字段模块私有 ⇒
    // 本文件造不出第二份）。⇒ `--ccm-print` 与真跑**吐同一个名字**，
    // 而「纯」的口径是**相对于快照**（`§0c`）。
    //
    // 问不到就 `None` ⇒ **不退让**（诚实降级，见 `plan::build` 头注）。
    // ⚠ 探测点仍然只有一个（快照那处），这里不多起进程。
    // 并上这台活着的托管终端（[`taken_here`]，起会话铸名同一份）：托管名与 tmux 名同一份避让，resume 也认托管那几行。
    // tmux 那一份列不成 ⇒ 只照托管那几个名字避让（tmux 那一臂照旧诚实降级）。
    let taken = taken_for(&env, || {
        let hosted = hosted_here();
        taken_here(crate::host::snapshot().taken_names(), hosted.clone())
            .unwrap_or_else(|_| crate::common::session_snapshot::TakenNames::hosted_only(hosted))
    });
    // 号那一格只在真要判的时候读成品（`--base` · 已继承号目录 · 这一家没有账号这一维都不读）。
    let mut plan = plan::build(o, &env, &|| accounts(&env.home, &o.agent), taken.as_ref())?;
    // 接管 agent 原本的出网设置（免代理表加中转口）：继承那一格同账号目录，别名预览不继承。
    let nothing = |_: &str| None;
    let upstream = egress::onto(
        &mut plan,
        crate::agents::proxy_of(&o.agent),
        crate::agents::bind_among(crate::agents::REGISTRY, &o.agent),
        if inherit_account { &get } else { &nothing },
    );
    if let Plan::Direct(d) = &mut plan {
        launcher_resolved(d, &|p| crate::platform::shell::agent_launch(p, None))?;
    }
    Ok(Planned {
        plan,
        env,
        upstream,
    })
}

/// 直路最后起的那个启动器**在计划里**就换成要起的那个文件（＋ 前导参数）：找法只一处（`find` 生产是
/// [`crate::platform::shell::agent_launch`]：照起会话那个 shell 的 `PATH` · Windows 的几种装法 · `.ps1` 的执行策略）。
/// `--ccm-print`、托管那一形的自检与真跑读的是同一份计划 ⇒ 找不到在计划里就拒、说清查过哪份 `PATH`，不等到起进程那一下。
pub fn launcher_resolved(
    d: &mut plan::Direct,
    find: &dyn Fn(&str) -> Result<crate::platform::shell::AgentLaunch, String>,
) -> Result<(), Die> {
    let Some(prog) = d.argv.first() else {
        return Ok(());
    };
    let at = find(prog).map_err(|why| {
        Die(copy_text(
            "beCcm.plan.launcherAbsent",
            &[("prog", prog), ("why", &why)],
        ))
    })?;
    let rest = d.argv.split_off(1);
    d.argv = std::iter::once(at.program)
        .chain(at.lead)
        .map(|s| s.to_string_lossy().into_owned())
        .chain(rest)
        .collect();
    Ok(())
}

/// [`plan_of`] 的成品：计划 ＋ 算它用的那份环境（`--ccm-print` 的「来自」按同一份写）＋ 这条会话要留的上游描述那一份。
struct Planned {
    plan: Plan,
    env: Env,
    upstream: Option<egress::Taken>,
}

/// 一条别名的预置参数最多几个词、每个词最长多少（帧面入参的上界；别名表单产出的远小于它）。
pub const PRINT_MAX_WORDS: usize = 64;
const PRINT_MAX_WORD_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 4096,
    over: cap_core::Over::Reject,
};

/// `ccm-probe` 的应答：这台的 `ccm` 是哪一版、认哪几种 agent（与名片 `ccm --ccm-probe` 同一组常量）＋ 终端里敲 `ccm` 走到哪。
/// 能力表不上帧：能力协商读的是名片的 `capabilities=` 那一行。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct CcmCard {
    /// CLI 契约版本（`CCM_VERSION`）。
    pub(crate) version: &'static str,
    /// 认得的 agent 种类。
    pub(crate) agents: Vec<&'static str>,
    /// 这一份的 `BUILD_ID`。
    pub(crate) build: &'static str,
    /// 终端里敲 `ccm` 走到的是不是这一份，与那一句。
    pub(crate) on_path: on_path::OnPath,
}

/// 帧命令 `ccm-probe` 的成品：与 `ccm --ccm-probe` 同一张名片（同一组常量，[`probe_output_for`]）＋ 终端里敲 `ccm` 走到哪那一格
/// （[`on_path::here`]）。`ccm` 就是这台后端本身，「它是哪一份」退化成问它自己。那一格是入参。
pub(crate) fn answer_probe_for(on_path: on_path::OnPath) -> CcmCard {
    CcmCard {
        version: CCM_VERSION,
        agents: agents(),
        build: crate::common::id::BUILD_ID,
        on_path,
    }
}

crate::wire::typed::codes! {
    /// `ccm-probe` 没有别的码。
    pub enum ProbeErr {}
}

/// `ccm-probe`：这台的 `ccm` 会哪些 ＋ 终端里敲它走到哪（起一次登录 shell 问 `PATH`，在 `spawn_blocking` 里等）。
pub struct CcmProbe;

impl crate::wire::typed::Command for CcmProbe {
    const NAME: &'static str = "ccm-probe";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = CcmCard;
    type Err = ProbeErr;
}

impl crate::wire::typed::Handle for CcmProbe {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<CcmCard, ProbeErr> {
        let here = tokio::task::spawn_blocking(on_path::here)
            .await
            .unwrap_or_else(|_| on_path::on_path(&crate::platform::shell::Reach::Unknown, ""));
        Ok(answer_probe_for(here))
    }
}

/// `ccm-print` 的入参：一条别名的预置参数（原样 ccm argv，`<交给 agent 的…> -- <ccm 的…>` 那一形）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct CcmPrintReq {
    /// 最多 64 个、每个最长 4096 字节。
    pub(crate) args: Vec<String>,
}

/// `ccm-print` 的应答：`ccm --ccm-print` 那一行。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct CcmLine {
    pub(crate) line: String,
}

crate::wire::typed::codes! {
    /// `ccm-print` 的码：ccm 自己拒了这组参数（原话带回）· 给的是 `--help` 这类不起会话的那一形。
    pub enum PrintErr {
        Refused = "refused",
    }
}

/// 帧命令 `ccm-print`：**一条别名实际会执行什么**（
/// 「`ccm --ccm-print` 不跑、吐出等价的一行 shell ⇒ 生成器旁边显示这条别名实际会执行什么，是真验证，不是前端拼串」）。
///
/// 入：`{ "args": [..] }`（一条别名的预置参数，原样 ccm argv）。出：`{ "line": "<--ccm-print 那一行>" }`。
/// 与 `ccm --ccm-print` 走**同一个** [`plan_of`] ＋ `plan::render`；差别只在环境 —— 用 [`Env::for_preview`]：
/// 「从这台机器家目录里的一个新终端敲这条别名」（叫的是 `ccm` · 不在 tmux 里 · 不继承账号目录；
/// 中转地址里的钥匙段只出掩码，这一帧上屏幕 · 剪贴板 · 手机，照抄去跑门上会拒），
/// 账号表与会话快照照这台机器的真值（撞名退让因此与真跑同一个名字）。
///
/// 错误码：`bad_args`（入参形状不对 / 超上界）· `refused`（ccm 自己拒了这组参数 —— 原话带回；
/// 或给的是 `--help` 这类不起会话的那一形）。只读：不起进程、不写盘。
/// `accounts` ＝ 这台的账号清单成品（宿主交：处理器住 `faces/accounts/launch_account_face.rs`）。
pub fn answer_print(
    req: &CcmPrintReq,
    accounts: AccountsScan,
) -> Result<CcmLine, crate::common::said::Said> {
    // 前两种拒是**契约错**（调用方是 monitor，用户手敲不出来）⇒ 英文诊断经 `contract::malformed`；
    // 「不起会话的那一形」是用户清单里真能出现的（手写进别名文件的 `--help`）⇒ 进表说人话。
    let words = &req.args;
    if words.len() > PRINT_MAX_WORDS {
        return Err(crate::common::contract::malformed_said(&format!(
            "too many args: {} (max {PRINT_MAX_WORDS})",
            words.len()
        ))
        .coded("bad_args"));
    }
    if let Some(w) = words
        .iter()
        .find(|w| w.len() > PRINT_MAX_WORD_BYTES.as_len())
    {
        return Err(crate::common::contract::malformed_said(&format!(
            "an arg is too long: {} bytes (max {})",
            w.len(),
            PRINT_MAX_WORD_BYTES.bytes
        ))
        .coded("bad_args"));
    }
    let argv = words.clone();
    let o = match parse_entry(&argv, || {
        crate::control::sessions::launch::aliases::profile::read_at(&Env::for_preview().home)
    }) {
        Ok((Parsed::Opts(o), _)) => o,
        Ok((Parsed::Early(_), _)) => {
            return Err(crate::common::said::Said::new(
                "refused",
                copy_core::copy_text("beCcm.preview.noSession", &[]),
            ))
        }
        Err(Die(msg)) => return Err(crate::common::said::Said::new("refused", msg)),
    };
    let plan = plan_of(&o, Env::for_preview(), false, accounts)
        .map_err(|Die(msg)| crate::common::said::Said::new("refused", msg))?
        .plan;
    Ok(CcmLine {
        line: plan::render_for(&plan, plan::terminal_shell()),
    })
}

/// 设置窗合并预览的「等于」那一行：合好的意图 ＋「假设在这个目录敲」（`at`：`~` 打头按这台家目录展开；空 ⇒ 家目录）。
/// 与 [`answer_print`] 同一个 [`plan_of`] ＋ `plan::render_for`，环境同 [`Env::for_preview`]，只换了敲的那个目录。
pub fn preview_resolved(
    p: Parsed,
    home: &str,
    at: Option<&str>,
    accounts: AccountsScan,
) -> Result<(String, String), String> {
    let Parsed::Opts(o) = p else {
        return Err(copy_text("beCcm.preview.noSession", &[]));
    };
    let mut env = Env::for_preview_in(home.into());
    if let Some(a) = at.map(str::trim).filter(|a| !a.is_empty()) {
        env.pwd = plan::expand_home(a, &env.home).map_err(|Die(m)| m)?;
    }
    let plan = plan_of(&o, env, false, accounts).map_err(|Die(m)| m)?.plan;
    Ok((
        plan::render_for(&plan, plan::terminal_shell()),
        plan::render_short(&plan, &home),
    ))
}

/// **起会话要一个终端名 —— 这台铸**（这一版宿主只有 tmux，铸的是 tmux 会话名）：工作目录 ⇒ `<项目名>-cc`，
/// 分叉 ⇒ `<…>-fork-cc`。避让问的是**这台**那张唯一的会话快照（[`crate::common::session_snapshot`]，问一次更新一次），
/// 与 `ccm` 起会话、`--ccm-print` 同一份 [`plan::mint_tmux_name`] ⇒ `session-open` 铸出来的名字与终端里敲 `ccm` 在同一目录铸的**同一个**。
/// 「已占用」与 ccm 算计划是同一份（[`taken_here`]：tmux 快照 ＋ 活着的托管终端）⇒ 铸出来的名字过得了起会话那一步的核对。
/// 托管终端照这台装好的家现读。
pub fn terminal_name_mint_with(
    base: crate::control::sessions::launch::session_batch::NameBase<'_>,
    snap: &crate::common::session_snapshot::SessionSnapshot,
) -> Result<String, crate::common::said::Said> {
    terminal_name_mint_among(base, snap, hosted_here())
}

/// 铸名的内核（快照与托管那几行是入参：测试拿脚本化探测器造一份）。快照那一层的失败原样交回（码只有 `child_timed_out`；没 tmux 不算失败）。
pub fn terminal_name_mint_among(
    base: crate::control::sessions::launch::session_batch::NameBase<'_>,
    snap: &crate::common::session_snapshot::SessionSnapshot,
    hosted: Vec<crate::common::session_snapshot::SessionRow>,
) -> Result<String, crate::common::said::Said> {
    let base = match base {
        crate::control::sessions::launch::session_batch::NameBase::Cwd(cwd) => {
            plan::derive_tmux_name(cwd)
        }
        crate::control::sessions::launch::session_batch::NameBase::ForkOf(source) => {
            plan::fork_tmux_base(source)
        }
    };
    let taken = taken_here(snap.taken_names(), hosted)?;
    Ok(plan::mint_tmux_name(&base, &taken))
}

/// 算计划用的那份「已占用」：tmux 那一形的自检（[`plan::Env::self_check`]）不问（`None` ＝ 问不到 ⇒ 不避让）——
/// 它算的是窗格里那一跳的直路那一份，用不着名单，也不为它去问 tmux server；别的照 `ask` 问一次。
fn taken_for(
    env: &Env,
    ask: impl FnOnce() -> crate::common::session_snapshot::TakenNames,
) -> Option<crate::common::session_snapshot::TakenNames> {
    (!env.self_check).then(ask)
}

/// 这台活着的托管终端（名字 ＋ 挂着的 sid），凭盘现读，家由入口装好；没装 ⇒ 一个都没有。
fn hosted_here() -> Vec<crate::common::session_snapshot::SessionRow> {
    crate::host::managed::installed()
        .map(crate::host::managed::home::alive)
        .unwrap_or_default()
        .into_iter()
        .map(|f| crate::common::session_snapshot::SessionRow {
            name: f.name,
            ccm_sid: f.sid,
        })
        .collect()
}

/// **这台此刻占着的终端名，只在这里算**：tmux 那一份（会话快照问一次的结果）＋ 活着的托管终端（两种宿主的名字不撞）。
/// ccm 算计划（[`plan_of`]）与起会话铸名（[`terminal_name_mint_among`]）都问它。
/// 这台没装 tmux ⇒ 只照托管那几个；tmux 列不成（别的失败）⇒ 原样交回，由调用方定降不降级。
fn taken_here(
    tmux: Result<crate::common::session_snapshot::TakenNames, crate::common::said::Said>,
    hosted: Vec<crate::common::session_snapshot::SessionRow>,
) -> Result<crate::common::session_snapshot::TakenNames, crate::common::said::Said> {
    match tmux {
        Ok(t) => Ok(t.with_hosted(hosted)),
        Err(e) if e.code.as_deref() == Some("no_tmux") => Ok(
            crate::common::session_snapshot::TakenNames::hosted_only(hosted),
        ),
        Err(e) => Err(e),
    }
}

/// `--ccm-probe` 那几行。**首行逐字 `name=ccm`**（认得出这是 ccm 的名片；调用方的能力协商读 `capabilities=` 那一行）。
///
/// # 🔴 `build=` 那一行答的是「**你是哪一份**」，与 `version=` 不是同一个问题
///
/// `version=` 是**这套 CLI 的契约版本**（[`CCM_VERSION`]：`4` 是最后一版 bash，`5` 起是
/// 后端本体）—— 它答「你认得哪些参数」，**答不出**「你是哪一次构建」。
/// 读它**旁边**那个 `.build_id` 文本文件也答不出：三个载体的 `.build_id` 全从同一处源码常量抠出来
/// ⇒ 恒等 ⇒ 零证据（现打）。
/// ⇒ 本行把身份接到**这个进程自己**身上：能跑它的人直接问它，不看它旁边任何文件。
/// 〔另一半给「跑不了它的人」——交叉编译出来的 musl 二进制在 Windows 上没法执行 ——
///  那一半是 `crate::CC_MONITOR_BUILD_STAMP`（扫字节）。两半同源于 `crate::common::id::BUILD_ID`。〕
///
/// # `capabilities=` 答的是「**在这台机器上**做得到哪几条」
///
/// 吐本二进制那一档平台上的那一份：[`ccm_launcher_with`]`(`[`crate::platform::tmux::TMUX_PLATFORM`]`)`
/// —— 没有 tmux 的平台上摘掉 [`CCM_TMUX_CARRIED`] 那几条，不在这里另写名单。
pub fn probe_output(self_path: &str) -> String {
    probe_output_for(self_path, crate::platform::tmux::TMUX_PLATFORM)
}

/// [`probe_output`] 的内核：平台档是入参 ⇒ 本机是 Linux 也能把「Windows 那一份会吐什么」算出来判。
pub(crate) fn probe_output_for(
    self_path: &str,
    platform: crate::platform::tmux::TmuxPlatform,
) -> String {
    format!(
        "name=ccm\nversion={CCM_VERSION}\nself={self_path}\ncapabilities={}\nagents={}\nbuild={}\n",
        ccm_launcher_with(platform).join(","),
        agents().join(","),
        crate::common::id::BUILD_ID
    )
}

fn die(msg: &str) -> i32 {
    eprintln!("ccm: {msg}");
    2
}

/// 接上一个托管终端（瘦客户端）。`ccm` 这一趟本身同步，入口那个多线程运行时还在 ⇒ 让出这条线、在它上面跑完。
fn attach_managed(own: &crate::platform::fs::Own, id: &str) -> i32 {
    block_on(crate::host::managed::attach::attach(own, id))
}

/// 真跑。
/// `upstream` ＝ 这条会话要留的上游描述那一份（[`egress::onto`]；只直路有）。
fn execute(plan: Plan, upstream: Option<&egress::Taken>, own: &crate::platform::fs::Own) -> i32 {
    match &plan {
        // attach / 容器路的收尾都是一条**已经渲好的命令串** ⇒ 交给 `sh -c`。
        // 它与 `--ccm-print` 吐的是**同一个渲染函数的产物**，两条路结构上不可能分叉。
        // `--attach <名|句柄>` 先在托管名单里认：认到 ⇒ 瘦客户端接上（`host/managed/attach.rs`）；认不到 ⇒ 照旧 `tmux attach`。
        Plan::Attach { name } if crate::host::managed::home::find(own, name).is_some() => {
            let id = crate::host::managed::home::find(own, name)
                .map(|f| f.id)
                .unwrap_or_default();
            attach_managed(own, &id)
        }
        // resume 的那条在一个托管终端里跑 ⇒ 瘦客户端接上它（`--detach` ⇒ 只报名字，照下一条的渲染）。
        Plan::Rejoin {
            name,
            sid,
            detach: false,
            host: plan::TerminalHost::Managed,
        } => {
            eprintln!(
                "{}",
                copy_text("beCcm.execute.rejoin", &[("sid", sid), ("name", name)])
            );
            let id = crate::host::managed::home::find(own, name)
                .map(|f| f.id)
                .unwrap_or_else(|| name.clone());
            attach_managed(own, &id)
        }
        Plan::Container(c) if c.host == plan::TerminalHost::Managed => execute_hosted(c, own),
        Plan::Attach { .. } | Plan::Rejoin { .. } => {
            if let Plan::Rejoin { name, sid, .. } = &plan {
                eprintln!(
                    "{}",
                    copy_text("beCcm.execute.rejoin", &[("sid", sid), ("name", name)])
                );
            }
            exec_shell(&plan::render(&plan), &WHY_SHELL_ATTACH, Note::NONE, own)
        }
        Plan::Container(c) => {
            // 🔴 **这里不许再退让**：退让在 `plan::build`（问同一张快照），
            //    计划里的 `name` 就是最终名 ⇒ **这里一个字都不许改它**。
            //    在这里加一段只发生在真跑这条路上的退让，`--ccm-print` 吐的名字与真跑起出来的名字就**可以不一样**：
            //    「产名」与「避让」变成两个人干的两件事 —— 那正是前端 `mintTmuxName` 那条纪律在后端这一侧的对侧。
            // 🔴 **走 `parse_request` 这道门，不许自己直接造 `LaunchRequest`。**
            //
            // 那道门上挂着字段校验（`check_field` 拒控制字符 · `check_size` 收窄宽高），
            // 而**校验只长在它身上** —— 直接构造结构体等于绕过去。
            // 跨进程那一形（编成 JSON 发给后端）走的也是这同一道门；同一个进程里**别把门丢了**。
            let req = match crate::control::sessions::launch::parse_request(launch_args(c)) {
                Ok(r) => r,
                // 命令行：码 ＋ 那一句 ＋ 原话一起上 stderr（终端里没有复制详情）。
                Err(f) => {
                    return die(&format!(
                        "{}: {}",
                        cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
                        f.logged()
                    ))
                }
            };
            match crate::control::sessions::launch::run(&req) {
                Ok(out) if out.created => {}
                Ok(_) => {
                    // 撞名 ⇒ **响亮失败**，绝不静默接回别人的会话。
                    eprint!(
                        "{}",
                        NAME_TAKEN_FMT
                            .replacen("%s", &c.name, 1)
                            .replace("\\n", "\n")
                    );
                    return NAME_TAKEN_EXIT;
                }
                Err(mut f) => {
                    // 命令行：那一句 ＋ tmux 原话一起上 stderr（终端里没有复制详情）。
                    let msg = f.fail.clone().logged();
                    let shape = f.untyped.as_ref().map(|(d, m)| (*d, m.is_some()));
                    let after = after_launch_fail(shape, c.detach);
                    // 明确没送进 ⇒ 先收掉本趟建的那个只剩 shell 的会话，再报（不留空会话）。
                    let made = f.untyped.take().and_then(|(_, m)| m);
                    let reaped = made
                        .filter(|_| after == AfterFail::ReapThenReport)
                        .map(crate::control::sessions::launch::reap);
                    eprintln!(
                        "{}",
                        copy_text(
                            "beCcm.execute.launchFailed",
                            &[
                                (
                                    "kind",
                                    &cmd_wire::failed::Failed::code_or_fallback(f.code.clone())
                                ),
                                ("message", &msg)
                            ]
                        )
                    );
                    match reaped {
                        Some(true) => eprintln!(
                            "{}",
                            copy_text("beCcm.execute.bareReaped", &[("name", &c.name)])
                        ),
                        Some(false) => eprintln!(
                            "{}",
                            copy_text("beCcm.execute.bareKept", &[("name", &c.name)])
                        ),
                        None => {}
                    }
                    // 送达未知、不带 `--detach` ⇒ 往下走收尾那一段（自检 → 接进会话），让人直接看画面。
                    if after != AfterFail::JoinAnyway {
                        return 4;
                    }
                }
            }
            finish_container(c, own)
        }
        Plan::Direct(d) => {
            // 不轮换、先定会话号的那一家：起之前在轮换账本里给它记好（同 `session-open` 选了「不轮换」那一形）；记不成就不起 ——
            // 起了就进池子、可能被分到别的号，正是这一发要避开的。按来处绑号的那一家记在上游描述里（`exec_direct` 留描述那一下）。
            if let Some(plan::NoRotation::Sid { agent, sid }) = &d.no_rotation {
                let route = match crate::agents::pick_route(Some(&crate::agents::AgentKind::new(
                    agent.as_str(),
                ))) {
                    Ok(r) => r,
                    Err(say) => return die(&say),
                };
                let setup = rotation_setup(own);
                if let Err(e) = crate::accounts::rotation::setup::uses::preset(
                    &setup,
                    own,
                    sid,
                    route,
                    false,
                    crate::common::time::now_secs(),
                ) {
                    return die(&copy_text(
                        "beCcm.execute.noRotationUnwritten",
                        &[("why", &e.logged())],
                    ));
                }
            }
            // 点了号起新会话、先定会话号的那一家：起之前钉在那个号上（发得了就一直用它，发不出去才照策略换）；记不成就不起 ——
            // 起了就照「新会话用」那一份轮换、可能被换走，正是点了号要避开的。
            // 按来处绑号那一形的钉记在上游描述里（`egress::onto` 交回的那一份，`exec_direct` 留描述那一下）。
            let pinned;
            let d = match &d.pin {
                None => d,
                Some(pin) => {
                    let Some((sid, launched)) = pin.sid_for_launch(d) else {
                        return exec_direct(d, upstream, own);
                    };
                    let route = match crate::agents::pick_route(Some(
                        &crate::agents::AgentKind::new(pin.agent.as_str()),
                    )) {
                        Ok(r) => r,
                        Err(say) => return die(&say),
                    };
                    let setup = rotation_setup(own);
                    if let Err(e) = crate::accounts::rotation::setup::uses::preset_pinned(
                        &setup,
                        own,
                        &sid,
                        route,
                        &pin.account,
                        crate::common::time::now_secs(),
                    ) {
                        return die(&e.logged());
                    }
                    pinned = launched;
                    &pinned
                }
            };
            exec_direct(d, upstream, own)
        }
    }
}

/// 托管容器真跑，各平台同一条、不经 shell：起托管进程并等它起好（[`spawn_hosted`]，[`plan::Container::host_run`] ·
/// [`plan::Container::unset`]）→ `--detach` ⇒ 报名字 → 自检（[`plan::Container::self_check_argv`] 原生跑一次）→
/// 不带 `--detach` ⇒ 瘦客户端接上（同 `--attach`）。`--ccm-print` 那一行是这几步的 POSIX 等价写法。
/// 那一串不成形 · 找不到程序 ⇒ 退 2；起不来 · 期限内没起来 · 自检没过 ⇒ 退 4。名字是计划里铸好的那一个（同 tmux 那一形：这里一个字都不改它）。
fn execute_hosted(c: &plan::Container, own: &crate::platform::fs::Own) -> i32 {
    match spawn_hosted(&c.host_run, &c.unset, &c.name, own) {
        Ok(()) => {}
        Err(HostSpawn::Refused(m)) => return die(&m),
        Err(HostSpawn::Failed(m)) => {
            eprintln!("{m}");
            return 4;
        }
    }
    if c.detach {
        println!("{SESSION_SAID}{}", c.name);
    }
    if let Err(said) = hosted_self_check(c) {
        if !said.trim().is_empty() {
            eprintln!("{}", said.trim_end());
        }
        eprint!(
            "{}",
            SELF_CHECK_FAILED_FMT
                .replacen("%s", &c.name, 1)
                .replace("\\n", "\n")
        );
        return 4;
    }
    if c.detach {
        return 0;
    }
    let id =
        crate::host::managed::home::find(own, &c.name).map_or_else(|| c.name.clone(), |f| f.id);
    attach_managed(own, &id)
}

/// 起托管进程没成：[`HostSpawn::Refused`] ＝ 那一串不成形 · 找不到要跑的那一份程序（`ccm` 照 [`die`] 退 2）；
/// [`HostSpawn::Failed`] ＝ 起不来 · 没起好就退了（码 ＋ 它的原话）· 期限内没起好（退 4）。都带写好的那一句。
pub(crate) enum HostSpawn {
    Refused(String),
    Failed(String),
}

/// **起一个托管终端的唯一一处**：脱离起托管进程（`host_run` 打头是自己、后面是 `--host-run` 那一串；自成一组、
/// 不继承 `TMUX`、摘 `unset` 那几个）→ 读它的回信管道等它说起好了（[`crate::platform::child::Child::detach_until_ready`]：
/// 托管口绑好、事实写好它才说；起不来它把原话写进来再退）。起会话（[`execute_hosted`]）与
/// 开空 shell（[`open_hosted_shell`]）都经它。托管进程与里面那一跳要一直跑着：跑着的程序文件盖不掉的平台上从按版本的副本跑
/// （[`crate::host::managed::bin::host_program`]）。
pub(crate) fn spawn_hosted(
    host_run: &[String],
    unset: &[String],
    name: &str,
    own: &crate::platform::fs::Own,
) -> Result<(), HostSpawn> {
    use crate::platform::child::Started;
    let failed = |why: &str| {
        copy_text(
            "beCcm.execute.hostSpawnFailed",
            &[("name", name), ("why", why)],
        )
    };
    let Some((called, rest)) = host_run.split_first() else {
        return Err(HostSpawn::Refused(failed("argv")));
    };
    let me = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from(called));
    // 按版本副本那一形交回那个版本目录的锁：攥到托管进程说起好了（本函数返回）才放，这中间别的版本那一趟的扫除删不掉它。
    let (program, _version_held) = crate::host::managed::bin::host_program(own, called, &me)
        .map_err(|s| HostSpawn::Refused(failed(&s.logged())))?;
    // 里面那一跳（`--host-run` 那几格之后、第二个 `--` 之后）打头的也是自己 ⇒ 同一个程序。
    let mut rest = rest.to_vec();
    if let Some(i) = rest.iter().skip(1).position(|a| a == argv::flag::END) {
        if rest.get(i + 2).is_some_and(|w| w == called) {
            rest[i + 2] = program.clone();
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "脱离起本二进制自己当托管进程（`-- --host-run …`，自成一组、只留一根回信管道）：被起的托管终端那一形照样归本仓的守法管"
    )]
    let mut spawn = crate::common::tmux_utf8::unnested(Child::new(&program).args(&rest));
    for k in unset {
        spawn = spawn.env_remove(k);
    }
    match spawn
        .detach_until_ready(HOST_UP_WITHIN)
        .map_err(|e| HostSpawn::Failed(failed(&e.to_string())))?
    {
        Started::Ready { .. } => Ok(()),
        // 没起好：怎么没起好（退了 · 码 / 期限内没说）＋ 它自己的原话（名字被占 · 托管口绑不上 · 子进程起不来，托管进程写进回信管道的）。
        other => Err(HostSpawn::Failed(failed(
            &other.not_up(HOST_UP_WITHIN).unwrap_or_default(),
        ))),
    }
}

/// 开一个空 shell 的托管终端（`session-open` 的 `shell {session}` 落在托管里那一形）：名字即句柄；已在 ⇒ 不动它（回 `false`）。
/// 里面跑这台用户的登录 shell（[`crate::platform::shell::bare_terminal_argv`]），工作目录 `cwd`（缺 ⇒ 家目录），记下是哪个前端建的。
/// 这台不能托管 · 起不来 ⇒ `start_failed`（那一句 ＋ 原因）。
pub fn open_hosted_shell(
    name: &str,
    cwd: Option<&str>,
    client: Option<&str>,
) -> Result<bool, crate::common::said::Said> {
    open_hosted(
        name,
        cwd,
        client,
        &crate::platform::shell::bare_terminal_argv(),
    )
}

/// 开一个托管终端跑 `argv`（名字即句柄；已在 ⇒ 不动它、回 `false`）：工作目录 `cwd`（缺 ⇒ 家目录），记下是哪个前端建的。
/// 空 shell 那一形（[`open_hosted_shell`]）与别的功能经 sessions 公开面起的（屏上起一个程序）都经它。
/// 这台不能托管 · 起不来 ⇒ `start_failed`（那一句 ＋ 原因）。
pub fn open_hosted(
    name: &str,
    cwd: Option<&str>,
    client: Option<&str>,
    argv: &[String],
) -> Result<bool, crate::common::said::Said> {
    let fail = |m: String| crate::common::said::Said::new("start_failed", m);
    let own = crate::host::managed::installed()
        .ok_or_else(|| fail(copy_text("beSessionNew.place.noManaged", &[])))?;
    if crate::host::managed::home::find(own, name).is_some() {
        return Ok(false);
    }
    let me = std::env::current_exe()
        .map_err(|e| fail(e.to_string()))?
        .to_string_lossy()
        .into_owned();
    let dir = cwd.map_or_else(
        || {
            crate::platform::paths::home_dir()
                .map(|h| h.to_string_lossy().into_owned())
                .unwrap_or_default()
        },
        str::to_string,
    );
    let run = plan::host_run_argv(
        &[me],
        &plan::HostRunAt {
            name,
            cwd: &dir,
            agent: "",
            account: "",
            client: client
                .unwrap_or(crate::control::sessions::terminals::gate_rules::CLIENT_TERMINAL),
        },
        None,
        argv,
    );
    match spawn_hosted(&run, &[], name, own) {
        Ok(()) => Ok(true),
        Err(HostSpawn::Refused(m) | HostSpawn::Failed(m)) => Err(fail(m)),
    }
}

/// 托管那一形自检那一趟的期限（`--ccm-print` 只算计划；到点算没过）。
const SELF_CHECK_WITHIN: crate::platform::child::Deadline =
    crate::platform::child::Deadline::secs(30);

/// 托管那一形的自检：里面那一跳的同一串加 `--ccm-print`，环境同托管进程那一份（摘同几个变量），原生跑一次。
/// 没过 ⇒ 交回它自己的原话（stderr；起不来 ⇒ 起不来的那句）。
fn hosted_self_check(c: &plan::Container) -> Result<(), String> {
    let Some(check) = hosted_self_check_child(c) else {
        return Ok(());
    };
    match check.run(SELF_CHECK_WITHIN) {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
        Err(e) => Err(e.to_string()),
    }
}

/// 自检那一趟要起的那个（[`hosted_self_check`]）：里面那一跳在托管终端里跑、环境里带着托管终端的标记
/// （`run::HOST_ENV`）⇒ 它算的是直路那一份计划（启动器在计划里就解析）；自检带上同一格，算的才是同一份计划
/// （不带就又算成「起一个托管终端」，启动器找不找得到它看不见）。没有那一串 ⇒ `None`。
pub(crate) fn hosted_self_check_child(c: &plan::Container) -> Option<Child> {
    let (exe, args) = c.self_check_argv.split_first()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "托管那一形的自检：里面那一跳的同一串加 `--ccm-print` 原生跑一次，只算计划、不起会话"
    )]
    let mut check = crate::common::tmux_utf8::unnested(
        Child::new(exe)
            .args(args)
            .env(crate::host::managed::run::HOST_ENV, &c.name),
    );
    for k in &c.unset {
        check = check.env_remove(k);
    }
    Some(check)
}

/// `--detach` 报名字那一行的前缀（[`finish_container`] 写、[`session_reported`] 读）。
const SESSION_SAID: &str = "ccm-session=";

/// `--detach` 那一趟 stdout 里报的终端名（最后一行 `ccm-session=<名>`；没有 ⇒ `None`）。后端替人起托管终端时读它。
pub(crate) fn session_reported(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(SESSION_SAID))
        .map(str::to_string)
        .filter(|n| !n.is_empty())
}

/// tmux 容器建好之后：`--detach` ⇒ 报名字；再跑收尾（自检 · 接进去，同 `--ccm-print` 那一段渲染）。托管那一形在 [`execute_hosted`] 里原生做。
fn finish_container(c: &plan::Container, own: &crate::platform::fs::Own) -> i32 {
    // 会话名必须由**建它的人**说出来（`--detach` 的既有契约）。
    if c.detach {
        println!("{SESSION_SAID}{}", c.name);
    }
    let tail = plan::render_container_tail(c);
    if tail.is_empty() {
        0
    } else {
        // 收尾片段以 ` && ` / `; ` 开头（它在 `--ccm-print` 里是接在建会话那段后面的）
        // ⇒ 单独跑时前面补一个 `:`，**不重写一份**（重写就是第二处住址）。
        exec_shell(
            &format!(":{tail}"),
            &WHY_SHELL_CONTAINER_TAIL,
            Note::NONE,
            own,
        )
    }
}

/// 等托管进程说起好了的期限（托管口绑好 · 事实写好之后它在回信管道里说）。
const HOST_UP_WITHIN: crate::platform::child::Deadline = crate::platform::child::Deadline::secs(10);

/// 容器路建会话 · 送启动命令没成之后怎么办。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterFail {
    /// 报那一句、退 4。
    Report,
    /// 送达未知（tmux 没应答）、要接进去：先报那一句，照样接进会话 —— 命令可能已经送到，让人直接看画面。
    JoinAnyway,
    /// 明确没送进、会话是本趟建的：收掉那个只剩 shell 的会话，再报那一句、退 4。
    ReapThenReport,
}

fn after_launch_fail(
    untyped: Option<(crate::control::sessions::launch::Delivery, bool)>,
    detach: bool,
) -> AfterFail {
    use crate::control::sessions::launch::Delivery;
    match untyped {
        Some((Delivery::Unknown, true)) if !detach => AfterFail::JoinAnyway,
        Some((Delivery::NotDelivered, true)) => AfterFail::ReapThenReport,
        _ => AfterFail::Report,
    }
}

/// 容器路 ⇒ `launch` 那道门认得的那份入参（同帧面那一形 [`crate::control::sessions::launch::LaunchReq`]：
/// 少一格编不过，不会再「静默丢掉」哪一件 —— `@ccm_agent` 就这么丢过一次）。
pub(crate) fn launch_args(c: &plan::Container) -> crate::control::sessions::launch::LaunchReq {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    crate::control::sessions::launch::LaunchReq {
        mode: crate::control::sessions::launch::Mode::CreateOrAttach,
        name: c.name.clone(),
        payload: c.payload.clone(),
        agent: Some(c.agent.clone()),
        cwd: some(&c.cwd),
        // 只有 `send-into` 认它（键入挂着那个 sid 的窗格）；建会话不写身份，事实标由 `identity_tag` 认过会话文件才打。
        ccm_sid: None,
        width: c.size.as_ref().map(|(w, _)| w.clone()),
        height: c.size.as_ref().map(|(_, h)| h.clone()),
        // ccm 起的会话是用户在终端里起的：不归任何一个前端（「哪个前端的会话」那一维，`gate_rules::CLIENT_TERMINAL`）。
        client: Some(crate::control::sessions::terminals::gate_rules::CLIENT_TERMINAL.to_string()),
    }
}

/// 「这一趟非得经 POSIX shell」的**归因**——四句，一句一处，**都在 [`needs_shell`] /
/// [`execute`] 的判定旁边取用**，不许在别处另写一句
///（「一句只许一处用」由 [`tests::every_reason_for_needing_a_shell_is_declared_once_and_used_once`]
/// 机检，人群从本文件生产段现打）。
///
/// 🔴 它们的用处不是好看：`sh` 不在这台机器上时，这句话就是用户唯一看得到的**原因**
///（`D7`：失败要显式、归因要准确）。只吐 `ccm: 起不来 —— program not found` 的话，
/// 真机读数**只能靠对比 `claude` 那趟 `EXIT=0` 反推**
/// 「找不到的不是 `hostname`，是 `sh`」—— 错的归因比失败本身更贵。
pub(crate) static WHY_SHELL_CCM_ENV: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.whyShell.ccmEnv", &[]));
/// 同上：`attach`。
pub(crate) static WHY_SHELL_ATTACH: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.whyShell.attach", &[]));
/// 同上：容器路的收尾片段。
pub(crate) static WHY_SHELL_CONTAINER_TAIL: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| copy_text("beCcm.whyShell.containerTail", &[]));

/// 🔴 **`P19`：直路这一趟非得经 `sh -c` 吗** —— 这个判定**只有这一处住址**。
///
/// 返回 `Some(why)` 时 `why` 就是报错时要说的那句归因（见上面那几条常量）。
///
/// 直路上 `export` 账号目录 / `unset` / `cd` / `exec argv` 逐条都有原生对应物 ⇒ 不要 shell；
/// 起会话不替 cc-bus 交身份（cc-bus 问 cc-monitor 的 `session-self`），所以 codex 与 claude 一样不要。
///
/// # 它**没有**买到什么
///
/// `CCM_ENV` **是真的要 shell**，本函数不假装它不要
/// ⇒ 在没有 `sh` 的机器上它照旧做不到，只是从今天起**说得出口**（`no_shell:`）。
pub(crate) fn needs_shell(d: &plan::Direct) -> Option<&'static str> {
    if !d.ccm_env.is_empty() {
        return Some(WHY_SHELL_CCM_ENV.as_str());
    }
    None
}

/// 把一条渲好的命令串交给 `sh -c` 并**替换掉自己**。`why` = 这一趟为什么非得经 shell。
fn exec_shell(line: &str, why: &str, account: Note<'_>, own: &crate::platform::fs::Own) -> i32 {
    exec_shell_with(line, &[], why, account, own)
}

/// 同 [`exec_shell`]，另给 sh 设几个环境：插好钥匙的中转地址经它交，不进 `sh -c` 的参数（[`plan::render_for_shell`]）。
#[expect(
    clippy::disallowed_methods,
    reason = "一次性 ccm 把一条已经渲好的命令串交给 POSIX shell 并换掉自己：同用户在自己终端里手敲同一条，常驻那条路走不到这里；不许往这一处加第二种用途"
)]
fn exec_shell_with(
    line: &str,
    env: &[(String, String)],
    why: &str,
    account: Note<'_>,
    own: &crate::platform::fs::Own,
) -> i32 {
    let sh = env.iter().fold(Child::new("sh"), |c, (k, v)| c.env(k, v));
    exec_or_spawn(
        sh.arg("-c").arg(line),
        &format!(
            "{NO_SHELL}: {}",
            copy_text("beCcm.execShell.needsSh", &[("why", why)])
        ),
        account,
        own,
    )
}

/// 命令级 code —— **「这台机器上没有 POSIX shell」**。
///
/// ⚠ 与 `crate::wire::NO_TMUX` 同形（`ccm: 起不来 —— <code>: <话>`），但**不是**一条 wire code：
/// 它只出现在 `ccm` 这条用户终端命令的 stderr 上，`commands_in(FEATURES)` 里没有它、
/// 也不该有 —— 那张表登记的是 monitor↔backend 帧面上的 code，而这里是一次性模式的出口。
pub(crate) const NO_SHELL: &str = "no_shell";

/// 起之前往这台轮换账本记那一笔的账本那一侧（照写句柄的数据根）。那一家的路由名由调用方照起法里记的那一家先挑好（`agents::pick_route`）。
fn rotation_setup(own: &crate::platform::fs::Own) -> crate::accounts::rotation::setup::uses::Setup {
    crate::accounts::rotation::setup::uses::Setup::of(std::sync::Arc::new(
        crate::accounts::rotation::RotationStore::at(
            own.root()
                .map(|d| crate::accounts::rotation::path_under(d.as_path())),
        ),
    ))
}

/// 在**本进程**里设好最终环境、`cd`，然后 `exec` 掉自己。
///
/// 🔴 这几步必须发生在**调用者那个进程**里：env 要落在最终 `exec` 的那个 shell 上，
/// 否则穿不过 tmux 的进程边界（旧 `cct` 正是死在这一步）。
fn exec_direct(
    d: &plan::Direct,
    upstream: Option<&egress::Taken>,
    own: &crate::platform::fs::Own,
) -> i32 {
    if let Some(Err(why)) = upstream.map(|t| leave_upstream(t, own)) {
        return die(&why);
    }
    if d.own_upstream.is_some() {
        eprintln!("{}", copy_text("beCcm.relay.userBaseUrl", &[]));
    }
    // 用的是账号库里一个说得出名字的号 ⇒ 最终那一跳给 agent 那个进程留张便条（观测侧据它记「这条会话用哪个号起的」）。
    let account =
        Some(d.account_name.as_str()).filter(|n| !n.is_empty() && !d.config_dir.is_empty());
    // 换了启动器那一支：插件目录先写好；写不成 ⇒ 不交那个变量、标挂不上（不让那一家拿到一个空目录）。
    let laid;
    let d = if d.plugin_dirs.is_some() {
        laid = lay_plugin(d, own);
        &laid
    } else {
        d
    };
    let note = Note {
        account,
        plugin: d.plugin_dirs.is_some(),
        tab: d.tab.clone(),
        alias: d.alias.clone(),
        host: host_here(|k| std::env::var(k).ok()),
        // `sh -c` 那一趟照它最后 exec 的那个程序判（[`shell_hop_wraps`]）；直起那一趟照起的那个程序判（下面）。
        wraps: shell_hop_wraps(d, cfg!(windows)),
    };
    // 号目录里的长期令牌（[`crate::accounts::oauth::long_token_at`]）：最终 exec 这一刻读盘、设进那个进程的环境 —— 不进打印的命令 · argv · `sh -c` 的参数；
    // 交它时一并摘掉那一家优先级压过它的那几个（[`crate::agents::LongTokenEnv::clears`]）。
    // 这个号没有 · 这一趟只用短期凭据（[`crate::agents::SHORT_LOGIN_ENV`]，查用量那一形）⇒ 摘掉继承来的那一格（外层会话可能是别的号起的、带着它的令牌，
    // 不摘就悄悄用了别的号）；读不出 ⇒ 不起，照实说。
    let short_only = std::env::var_os(crate::agents::SHORT_LOGIN_ENV).is_some();
    std::env::remove_var(crate::agents::SHORT_LOGIN_ENV);
    if let Some((lt, dir)) = &d.long_token {
        match crate::accounts::oauth::long_token_at(dir) {
            _ if short_only => std::env::remove_var(lt.var),
            Ok(Some(t)) => {
                for k in lt.clears {
                    std::env::remove_var(k);
                }
                std::env::set_var(lt.var, t.expose_for_session_env());
            }
            Ok(None) => std::env::remove_var(lt.var),
            Err(say) => return die(&say),
        }
    }
    let get = |k: &str| std::env::var(k).ok();
    // 非得要 shell 的那几趟（判定与归因都只住 `needs_shell` 一处）⇒ 整条走 `sh -c`（它最后一句 `exec`，pid 不变）。
    if let Some(why) = needs_shell(d) {
        let (line, env) = plan::render_for_shell(d);
        return exec_shell_with(&line, &env, why, note, own);
    }
    let (argv, ops) = match direct_launch(d, &get) {
        Ok(v) => v,
        Err(say) => return die(&say),
    };
    for (k, v) in &ops {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
    if !d.cwd.is_empty() && std::env::set_current_dir(&d.cwd).is_err() {
        return die(&copy_text(
            "beCcm.execDirect.noCwd",
            &[("cwd", &d.cwd.to_string())],
        ));
    }
    // 启动器在计划里已换成要起的那个文件（[`launcher_resolved`]）。
    let Some((prog, rest)) = argv.split_first() else {
        return die(&copy_text("beCcm.execDirect.noLauncher", &[]));
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "一次性 ccm 最后那一下换成用户要起的 agent（程序名来自这一趟的参数，argv 不过 shell）：它就是用户敲 `cc` 想要发生的那件事"
    )]
    let agent = Child::new(prog).args(rest);
    let note = Note {
        wraps: crate::platform::shell::launch_wraps(std::ffi::OsStr::new(prog), cfg!(windows)),
        ..note
    };
    exec_or_spawn(agent, &format!("'{prog}'"), note, own)
}

/// `sh -c` 那一趟的那一跳在 agent 外面包没包一层：照它最后 exec 的那个程序 —— 计划 argv 的头一个（启动器已换成要起的那个文件，
/// [`launcher_resolved`]）。sh -c 只跑这一条：Windows 上 sh.exe 的 exec 把那个程序起成它的直接子进程 ⇒ 包一层（那个程序自己又包一层 ⇒ 两层，不算）；
/// POSIX 上就地 exec、pid 不变，不包；argv 空着（没东西可起）⇒ 不包。
fn shell_hop_wraps(d: &plan::Direct, windows: bool) -> bool {
    d.argv.first().is_some_and(|p| {
        crate::platform::shell::shell_launch_wraps(std::ffi::OsStr::new(p), windows)
    })
}

/// 直路那一跳交给那个进程的 argv 与环境（照先后：`Some` 设、`None` 摘）：exec 掉自己那一趟（[`exec_direct`]）出这一处，
/// 打印那一行（`plan::render_direct`）说的是同一组。
/// 钥匙从这台的钥匙文件读进来、这一刻才插（不进打印出来的命令）；插哪一把按地址的路由，放哪按那一家的注入格；
/// 地址只能进参数的那一家走 `/s/` 不插（[`crate::accounts::relay::endpoint::key_rides_in_address`]）。
/// 读不到 ⇒ `Err(那一句)`：不起（钥匙文件读不到 ＝ 口上不是这个用户的中转，注进去每一发都被拒）。
/// `pub`：`ccm_plan_tests` 挂在主 crate（`cross_control`）里要叫它。
#[expect(
    clippy::type_complexity,
    reason = "（argv, 照先后的设 · 摘）只在这一处出、两处读，另起类型名只为过这条提示"
)]
pub fn direct_launch(
    d: &plan::Direct,
    get: &dyn Fn(&str) -> Option<String>,
) -> Result<(Vec<String>, Vec<(String, Option<String>)>), String> {
    let mut ops: Vec<(String, Option<String>)> = Vec::new();
    let mut set = |k: &str, v: Option<&str>| ops.push((k.to_string(), v.map(str::to_string)));
    for k in &d.nested {
        set(k, None);
    }
    let cfg_env = &d.account_env;
    if !d.config_dir.is_empty() {
        set(cfg_env, Some(d.config_dir.as_str()));
    }
    if let Some(off) = d.answer_hook_off {
        set(
            crate::agents::asks::ANSWER_HOOK_OFF_ENV,
            Some(off.env_value()),
        );
    }
    if let Some((var, value)) = &d.plugin_dirs {
        set(var, Some(value.as_str()));
    }
    // 没有账号载体的那一家：`--base` 什么都不做。
    if d.unset_config_dir && !cfg_env.is_empty() {
        set(cfg_env, None);
    }
    let mut argv = d.argv.clone();
    let keyed = match &d.relay {
        Some(url) => match crate::accounts::relay::endpoint::keyed_for_exec(url, get) {
            Some(keyed) => Some((url, keyed)),
            None => return Err(copy_text("beCcm.relay.noKey", &[])),
        },
        None => None,
    };
    match (keyed, &d.relay_via) {
        (Some((_, keyed)), plan::RelayVia::Env(var)) => set(var, Some(keyed.as_str())),
        (Some((url, keyed)), plan::RelayVia::Args)
            if crate::accounts::relay::endpoint::key_rides_in_address(url, true) =>
        {
            for a in argv.iter_mut() {
                if plan::split_at_key(a, url).is_some() {
                    *a = a.replacen(url.as_str(), &keyed, 1);
                }
            }
        }
        (None, plan::RelayVia::Env(var)) if d.clears_inherited_relay => set(var, None),
        _ => {}
    }
    // 随地址一起设的那几条（打印那一行同一份，`plan::render_direct`）。
    for (k, v) in &d.relay_env {
        set(k, Some(v.as_str()));
    }
    Ok((argv, ops))
}

/// 最后那一跳给那个进程留的便条里写什么：用的号（说得出名字才有）· 答题插件是不是经环境交下去的 · `--tab` · 经哪条别名起的 ·
/// 起在哪种宿主里。
#[derive(Clone)]
struct Note<'a> {
    account: Option<&'a str>,
    plugin: bool,
    tab: Option<crate::control::sessions::launch::launch_account::LaunchTab>,
    alias: Option<String>,
    host: Option<crate::wire::TerminalHost>,
    /// 那一跳在 agent 外面包一层（[`crate::platform::shell::launch_wraps`]）：住在托管终端里时随 pid 交给托管进程。
    wraps: bool,
}

impl Note<'_> {
    /// 不留便条。
    const NONE: Note<'static> = Note {
        account: None,
        plugin: false,
        tab: None,
        alias: None,
        host: None,
        wraps: false,
    };
}

/// exec 之前给这条会话留它的上游描述（[`egress::Taken`]，按来处存；中转开上游那一口 · 上游选择按来处读）。
/// 在 exec 之前写 ⇒ 第一发请求到中转时它已经在盘上。pid 是 ccm 自己的：Unix 上 exec 不换 pid，别处 ccm 等着子进程退。
/// 写不成：带用户自己的上游地址那一份 ⇒ `Err`（不起：中转找不到描述，agent 就带着用户网关的鉴权发去默认上游）；
/// 记着不轮换 · 记着钉的那一份 ⇒ `Err`（不起：起了就照策略轮换、可能被换号，同先定会话号那一形账本记不成就不起）；
/// 只有出网设置那一份 ⇒ 出声、照常起（中转照这台的出网描述）。
fn leave_upstream(t: &egress::Taken, own: &crate::platform::fs::Own) -> Result<(), String> {
    use crate::accounts::relay::session_upstream::{leave, UpstreamDesc};
    let desc = UpstreamDesc {
        egress: t.egress.clone(),
        base: t.base.clone(),
        account: t.account.clone(),
        rotate: t.rotate,
        pin: t.pin,
        pid: std::process::id(),
        at: crate::common::time::now_secs(),
    };
    match leave(own, &t.origin, &desc, &crate::platform::proc::pid_alive) {
        Ok(()) => Ok(()),
        Err(e) if t.base.is_some() || !t.rotate || t.pin => Err(e.logged()),
        Err(e) => {
            eprintln!("ccm: {}", e.logged());
            Ok(())
        }
    }
}

/// 最终那一跳自己在哪种宿主里（便条那一格，恢复照起时那一种读它）：托管进程给里面设了 `CCM_HOST`（它同时摘掉 `TMUX`）⇒ 托管；
/// `TMUX` ⇒ tmux；都没有（空值当没有）⇒ 直路。`get` ＝ 读环境。
pub(crate) fn host_here(get: impl Fn(&str) -> Option<String>) -> Option<crate::wire::TerminalHost> {
    let set = |k: &str| get(k).is_some_and(|v| !v.is_empty());
    if set(crate::host::managed::run::HOST_ENV) {
        Some(crate::wire::TerminalHost::Managed)
    } else if set("TMUX") {
        Some(crate::wire::TerminalHost::Tmux)
    } else {
        None
    }
}

/// 把答题插件那几份写进我们的目录（内容一样就不动）。写不成 ⇒ 说一声，换成不交那个变量、标挂不上的那一份。
fn lay_plugin(d: &plan::Direct, own: &crate::platform::fs::Own) -> plan::Direct {
    match write_plugin(&d.plugin_files, &d.plugin_family, own) {
        Ok(()) => d.clone(),
        Err(e) => {
            eprintln!("ccm: {}", e.logged());
            let mut d = d.clone();
            d.plugin_dirs = None;
            d.answer_hook_off = Some(crate::agents::asks::HookOff::Launcher);
            d
        }
    }
}

/// 答题插件的一份文件：缓存（照这一版现写；读不出来 ⇒ 当没有、重写；上限照声明表）。
const PLUGIN_FILE: crate::common::own_state::Doc<String> =
    crate::common::own_state::Doc::of(&relay_route_core::ANSWER_PLUGIN_FILE);

/// `family` ＝ 这条会话那一家给人看的叫法（写不进那一句照它说是谁的插件）。
fn write_plugin(
    files: &[(&'static str, String)],
    family: &str,
    own: &crate::platform::fs::Own,
) -> Result<(), crate::common::said::Said> {
    let failed = |p: &std::path::Path, e: &std::io::Error| {
        crate::common::said::Said::with_raw(
            copy_text(
                "beCcm.plugin.writeFailed",
                &[
                    ("family", family),
                    ("path", &p.display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            e,
        )
    };
    let home = own.home_dir()?;
    let root = own.at_home(relay_route_core::ANSWER_PLUGIN_DIR_REL)?;
    for d in [&home, &root] {
        own.ensure_dir(d).map_err(|e| failed(d.as_path(), &e))?;
    }
    for (rel, body) in files {
        let file = root.join(rel)?;
        let dir = match rel.rsplit_once('/') {
            Some((sub, _)) => root.join(sub)?,
            None => root.clone(),
        };
        own.ensure_dir(&dir)
            .map_err(|e| failed(dir.as_path(), &e))?;
        let text = |b: Vec<u8>| String::from_utf8(b).map_err(|e| e.to_string().into());
        if let crate::common::own_state::Read::Present(now) =
            PLUGIN_FILE.read_with(file.as_path(), text)
        {
            if now == *body {
                continue;
            }
        }
        let held = own.lock(&dir)?;
        own.write(&file, &held, body.as_bytes())?;
    }
    Ok(())
}

/// 住在托管终端里（[`host_here`] 认出托管，id 是 `CCM_HOST` 的值）：把起好的那一跳交给那个托管进程
/// （事实 `hop_pid` · `hop_wrapped`，**只这一处写**；读不到终端的平台照它认前台，`host::managed`）。只发不等回话（起 agent 不多等）：
/// 写没写成看事实，落了盘后端的观测侧当场重对一次打标；连接失败 · 写不出去只记一笔、照常起，那边照实落说不清。
fn tell_hop(own: &crate::platform::fs::Own, pid: u32, wraps: bool) {
    use crate::host::managed::{client, home, run::HOST_ENV};
    let Some(id) = std::env::var(HOST_ENV).ok() else {
        return;
    };
    let sent = home::sock_of(own, id.trim())
        .map_err(|s| s.logged())
        .and_then(|sock| {
            client::hop_started(&sock, std::process::id(), pid, wraps).map_err(|e| e.to_string())
        });
    match sent {
        Ok(()) => tracing::debug!("托管终端 {id}：那一跳（pid {pid}）已发出，不等回话"),
        Err(why) => tracing::warn!("托管终端 {id}：那一跳（pid {pid}）没交上：{why}"),
    }
}

/// 最终那一跳（`Child::exec_replace`：POSIX 就地 `exec`，Windows 起它、等它、交回退出码）。
///
/// `subject` = **起不来的是什么**。🔴 它不是装饰（`D7`）：只吐
/// `ccm: 起不来 —— {e}` 的话，`{e}` 在 Windows 上逐字是 `program not found`
/// ⇒ 那句话**指不出是哪个 program**。⇒ 两处调用点各自把主语带进来（`sh -c` 那条还带上「为什么非得经它」）。
///
/// `account` ＝ 这一趟用的号（账号库里说得出名字的那一形）：起好那一刻给那个 pid 留便条；写不成只出声、照常起。
fn exec_or_spawn(
    cmd: Child,
    subject: &str,
    leave: Note<'_>,
    own: &crate::platform::fs::Own,
) -> i32 {
    let note = |pid: u32| {
        if leave.host == Some(crate::wire::TerminalHost::Managed) {
            tell_hop(own, pid, leave.wraps);
        }
        let now = crate::common::time::now_secs();
        if leave.account.is_none()
            && !leave.plugin
            && leave.tab.is_none()
            && leave.alias.is_none()
            && leave.host.is_none()
        {
            return;
        }
        let left = crate::control::sessions::launch::launch_account::leave(
            own,
            pid,
            &crate::control::sessions::launch::launch_account::Note {
                account: leave.account.unwrap_or_default().to_string(),
                at: now,
                plugin: leave.plugin,
                tab: leave.tab.clone(),
                alias: leave.alias.clone(),
                host: leave.host,
            },
        );
        if let Err(e) = left {
            eprintln!("ccm: {}", e.logged());
        }
    };
    let e = match cmd.exec_replace(&note) {
        Ok(code) => return code,
        Err(e) => e,
    };
    eprintln!(
        "{}",
        copy_text(
            "beCcm.execOrSpawn.failed",
            &[("subject", subject), ("e", &e.to_string())]
        )
    );
    4
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/launch/ccm_tests.rs"]
mod tests;
