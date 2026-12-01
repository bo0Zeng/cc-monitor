//! shell 方言知识只住这里（后端 OS 适配层）：哪种方言 · 引号 · 定义函数 · 导出 / 清除环境 · 以某命令替换进程 ·
//! rc 与 `$PROFILE` 在哪 · 落盘编码 · 内建别名探测 · 这台说哪几种。别名 · 起会话渲染 · 中转环境前缀 · `ccm` 计划都只调它。
//!
//! - [`dialect`]：别名那一族的方言
//! - [`posix`] / [`powershell`]：起会话 · 中转 · `ccm` 计划 · 观测探针要的那几句写法
//! - 本文件：把一串命令交给这台的 POSIX shell 那一跳
//!
//! 判据 `tests/backend/platform/shell_home_guard.rs`：方言专属语法字面量在本目录之外零命中（两向）。
//! 本层不往上依赖：通用层的东西（`ccm` 那个词 · `--` 分界 · 我们那块别名块的正文）作参数交进来。
//!
//! 非 unix 那一臂是 `None`，不是 `cmd /C`：经这条口送出去的是 POSIX shell 脚本（`command -v` 门控、`exec`、`2>/dev/null`），
//! 交给 `cmd.exe` / PowerShell 是另一种语言 ⇒ 诚实地说「本平台没有这一格」，由调用方决定怎么降级。

use crate::platform::child::Child;
pub mod dialect;
pub mod posix;
pub mod powershell;

/// 备一条 `sh -c <脚本>`。**非 unix 上回 `None`** —— 那里没有 `sh`。
///
/// 只负责「备好这条命令」，不起 —— 送出去那一下（`run` ＋ 期限）归调用方，
/// 它还要往上挂环境变量（`UTF8_CLIENT_ENV` 那一族）与决定怎么读回来。
///
/// ⚠ 本函数**不判脚本内容**：脚本是不是 POSIX 语法、跑不跑得动，那是调用方的事。
#[cfg_attr(
    unix,
    expect(
        clippy::disallowed_methods,
        reason = "全 crate 唯一一处把命令串交给 POSIX shell：今天只送 `observe/watcher.rs` 那两跳只读的探测，加第三种用途先回来重读这一句"
    )
)]
pub fn posix_shell(script: &str) -> Option<Child> {
    #[cfg(unix)]
    {
        Some(Child::new("sh").arg("-c").arg(script))
    }
    #[cfg(not(unix))]
    {
        let _ = script;
        None
    }
}

/// 起会话那个 shell 的 `PATH` 夹在这一对标记中间（rc 文件往标准输出打的杂话不算进去）。
pub(crate) const SESSION_PATH_MARK: &str = "@@ccm-session-path@@";

/// 问 `PATH` 那一趟的期限（交互 rc 卡住 ⇒ 到点连同整个进程组一起杀掉，算问不出来）。
pub(crate) const SESSION_PATH_WITHIN: crate::platform::child::Deadline =
    crate::platform::child::Deadline::secs(10);

/// **起会话那个 shell** 的 `PATH`：会话在 tmux 窗格里的用户登录 shell 里起（交互、登录；远端开窗那一形是 `bash -lic`），
/// agent 命令按那里的 `PATH` 找；后端进程自己的 `PATH` 不是那一份（经 ssh 非登录 shell 起时常常没有用户级 `bin`）。
/// 「装没装」（足迹）· 「这台能起哪几家」（起新会话框）· 待办「终端里的 ccm 是旧的一份」· 找 agent 程序（[`agent_launch`]）都经这一处问；
/// 起子进程的唯一出口（`platform::child::Child`）缺省也把这一份交给子进程。
///
/// **按进程生命周期只问一次**（缓存的是 `PATH`，不是答案：之后装进同一个目录的程序照样查得到；只问一次 ⇒ rc 里起 ssh-agent 那一类至多多起一个）。
/// 问法与防法见 [`fresh_terminal_path`]；问不出来 ⇒ `None`（调用方不许当成「没有」）。
/// 非 unix：会话在本机终端里起，环境与本进程同源 ⇒ 本进程的 `PATH`。
pub fn session_shell_path() -> Option<String> {
    #[cfg(unix)]
    {
        static ONE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        ONE.get_or_init(|| given_session_path().or_else(fresh_terminal_path))
            .clone()
    }
    #[cfg(not(unix))]
    {
        std::env::var("PATH").ok()
    }
}

/// 「这台有没有某程序」照的那一份 `PATH`：hello 的 tmux 在不在 · 判 agent 版本 · MCP 判命令在不在 · 找插件都只经这一处问，
/// 与起子进程用的是同一份（[`crate::platform::child::Child`] 缺省交的）：起会话那个 shell 的（[`session_shell_path`]），
/// 问不出 ⇒ 本进程的（子进程那时也继承本进程的）。两样都没有 ⇒ `None`（调用方不许当成「没有」）。
pub fn probe_path() -> Option<String> {
    session_shell_path().or_else(|| std::env::var("PATH").ok())
}

/// 起本进程的那一方交下来的 `PATH` 就是起会话那个 shell 的那一份（[`SESSION_PATH_GIVEN`] 是 `1`）⇒ 照它，不再问：
/// 常驻后端 → ccm → 托管进程 → 里面那一跳一条链只问一次登录 shell。
pub const SESSION_PATH_GIVEN: &str = "CCM_SESSION_PATH";

#[cfg(unix)]
fn given_session_path() -> Option<String> {
    (std::env::var(SESSION_PATH_GIVEN).ok().as_deref() == Some("1"))
        .then(|| std::env::var("PATH").ok())
        .flatten()
        .filter(|p| !p.trim().is_empty())
}

/// 现问一次「新开一个终端时的 `PATH`」，不缓存（`ccm-probe` 每问一次都要此刻的样子）。
///
/// unix：用 `$SHELL` 起一次 `-l -i -c` 打出 `PATH`。交互 rc 里的东西会被触发 ⇒ stdin 接空、`TERM=dumb`、离开本进程的终端（[`Child::off_terminal`]）、
/// 期限到了整组杀（没有控制终端 ⇒ 自动接 tmux 那一类接不上就退，卡住的到期限收手）。
/// Windows：新开的终端读注册表里机器级 ＋ 用户级（本进程继承的是起它那一刻的那一份）。
/// 没有 `$SHELL` / 起不来 / 超时 / 没打出来 ⇒ `None`。
pub fn fresh_terminal_path() -> Option<String> {
    #[cfg(unix)]
    {
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())?;
        ask_session_path(login_shell_asking_path(&shell), SESSION_PATH_WITHIN)
    }
    #[cfg(not(unix))]
    {
        let cmd = powershell_on(
            PsHost::Powershell,
            &powershell::fresh_path_query(SESSION_PATH_MARK),
        )?;
        ask_session_path(cmd, SESSION_PATH_WITHIN)
    }
}

/// 在起会话那个 shell 里敲裸名字 `prog`，`PATH` 上会起来的是哪个文件、该怎么起它（[`find_session_command`] 的答案）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCommand {
    /// `PATH` 问不出 / 空 —— 判不了，调用方不许当成「没有」。
    Unknown,
    /// 查了，没有。
    Absent,
    /// 找到了：起它就是 `program` ＋ `lead` ＋ 用户那几个参数。
    Found {
        /// 找到的那个文件（`.ps1` 那一形里是它，`program` 是 PowerShell）。
        file: std::path::PathBuf,
        program: std::ffi::OsString,
        lead: Vec<std::ffi::OsString>,
        by: StartBy,
    },
}

/// 一种装法的壳怎么起。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartBy {
    /// 直接起那个文件。`.cmd` / `.bat` 也走这一形：起进程原语（std）认得这两种后缀、自己经 `cmd.exe /c` 起并按它的规矩转义参数。
    Itself,
    /// `powershell.exe -NoProfile -File <文件>`（执行策略照这台的，不绕过）。
    PowerShellFile,
}

/// 「装没装」（足迹）· 「这台能起哪几家」（起新会话框）· `ccm` 最后起 agent 那一下 · 后端自己起 agent 程序（[`agent_launch`]）—— **只经这一处**找 agent 命令行，
/// 于是「认得出」就是「起得来」。
///
/// - unix：只认原名（直接起）。
/// - Windows：会话开在 PowerShell 里 ⇒ 照 `where.exe` 的顺序：`PATH` 逐目录、同一目录里按 `PATHEXT` 的默认次序
///   （`.com` · `.exe` 原生安装器 / winget / scoop · `.bat` · `.cmd` npm / pnpm / yarn）；这几种哪儿都没有时才认 PowerShell 自己的 `.ps1`。
///   **原名不算**：npm 全局目录里那份不带后缀的是给 Git Bash 的 sh 壳，PowerShell 起不了它。
///
/// 平台是入参（不碰 `cfg!`），`is_file` 是注入的（同名的目录不算）：Linux 上的判据能把 Windows 那一形当夹具跑。
pub fn find_session_command(
    prog: &str,
    path_env: Option<&str>,
    windows: bool,
    is_file: &dyn Fn(&std::path::Path) -> bool,
) -> SessionCommand {
    const UNIX: &[(&str, StartBy)] = &[("", StartBy::Itself)];
    const WINDOWS: &[(&str, StartBy)] = &[
        (".com", StartBy::Itself),
        (".exe", StartBy::Itself),
        (".bat", StartBy::Itself),
        (".cmd", StartBy::Itself),
    ];
    const WINDOWS_LAST: &[(&str, StartBy)] = &[(".ps1", StartBy::PowerShellFile)];
    let Some(pe) = path_env.filter(|p| !p.trim().is_empty()) else {
        return SessionCommand::Unknown;
    };
    let dirs = path_dirs(pe);
    let rounds: &[&[(&str, StartBy)]] = if windows {
        &[WINDOWS, WINDOWS_LAST]
    } else {
        &[UNIX]
    };
    for forms in rounds {
        for d in &dirs {
            for &(suffix, by) in *forms {
                let file = d.join(format!("{prog}{suffix}"));
                if !is_file(&file) {
                    continue;
                }
                let (program, lead) = match by {
                    StartBy::Itself => (file.clone().into_os_string(), Vec::new()),
                    StartBy::PowerShellFile => (
                        POWERSHELL_FILE_HOST.into(),
                        vec![
                            "-NoProfile".into(),
                            "-File".into(),
                            file.clone().into_os_string(),
                        ],
                    ),
                };
                return SessionCommand::Found {
                    file,
                    program,
                    lead,
                    by,
                };
            }
        }
    }
    SessionCommand::Absent
}

/// [`StartBy::PowerShellFile`] 那一形起的程序。
const POWERSHELL_FILE_HOST: &str = "powershell.exe";

/// [`find_session_command`] 找到的那一形起的 `program` 是不是在 agent 外面「包一层」（ccm 起它那一刻就知道）：Windows 上
/// `.cmd` · `.bat`（起进程原语经 `cmd.exe /c` 起，后缀不分大小写）与 [`StartBy::PowerShellFile`]（`powershell.exe -File`）—— 那一层只跑这一条，
/// 它的直接子进程才是 agent；`.exe` · `.com` 与 unix（就地 exec）⇒ 不包。托管终端在读不到终端的平台上照它认前台（`host::managed`）。
pub fn launch_wraps(program: &std::ffi::OsStr, windows: bool) -> bool {
    if !windows {
        return false;
    }
    if program == POWERSHELL_FILE_HOST {
        return true;
    }
    std::path::Path::new(program)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// `sh -c` 那一趟最后 `exec` 起的 `program` 是不是在 agent 外面「包一层」：Windows 上 `sh.exe` 的 `exec` 把它起成自己的直接子进程，
/// `sh.exe` 那一层只跑这一条 ⇒ `program` 是原生的就包一层；它自己又包一层（[`launch_wraps`]：`.cmd` · `.bat` · PowerShell）⇒ 两层，不算；
/// unix 上 `exec` 就地换、pid 不变 ⇒ 不包。
pub fn shell_launch_wraps(program: &std::ffi::OsStr, windows: bool) -> bool {
    windows && !launch_wraps(program, windows)
}

/// 终端里敲 `ccm` 走到哪（[`reach`] 的答案）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// 终端的 `PATH` 问不出 —— 判不了，不说成「没有」。
    Unknown,
    /// `PATH` 上没有 `ccm`。
    Absent,
    /// 走到的就是落点那一份（比解过链接的文件）。
    Ours,
    /// 走到别的文件。
    Other(std::path::PathBuf),
}

/// `PATH` 上敲 `ccm` 会起来的那个文件（找法只住 [`find_session_command`]）与落点那一份比：解过链接是同一个文件 ⇒ 是它。
/// 帧 `ccm-probe` 的 `onPath`（`control::sessions::launch::ccm::on_path`）与待办「终端里的 ccm 是旧的一份」（足迹）都只经这里判。
pub fn reach(
    path_env: Option<&str>,
    landing: &std::path::Path,
    windows: bool,
    is_file: &dyn Fn(&std::path::Path) -> bool,
) -> Reach {
    use crate::platform::fs::Ro;
    match find_session_command("ccm", path_env, windows, is_file) {
        SessionCommand::Unknown => Reach::Unknown,
        SessionCommand::Absent => Reach::Absent,
        SessionCommand::Found { file, .. } => {
            let canon =
                |p: &std::path::Path| Ro::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if canon(&file) == canon(landing) {
                Reach::Ours
            } else {
                Reach::Other(file)
            }
        }
    }
}

/// 起一个 agent 程序（`ccm` 最后那一跳 · 登录子命令 · 用量探针）怎么起：找到的那个文件 ＋ 前导参数 ＋ 它是哪一种装法。
/// 子进程拿哪份 `PATH` 不在这里：归起进程的唯一出口 [`crate::platform::child::Child`]。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLaunch {
    pub program: std::ffi::OsString,
    pub lead: Vec<std::ffi::OsString>,
    pub by: StartBy,
}

/// 起 agent 程序的那一下 —— **只经这一处**拿 `PATH`、找程序（`ccm` 最后那一跳在计划里就经它，后端自己起的登录子命令 · 用量探针也是）：
/// 照起会话那个 shell 的 `PATH`（[`session_shell_path`]）找。后端经 ssh 非登录 shell 起时它自己的 `PATH` 常常没有用户级 `bin` ⇒ 不能照它找。
/// `given` ＝ 判据交的那一份「起会话那个 shell 的 `PATH`」；生产 `None` ⇒ 现问（按进程生命周期缓存）。
/// 找不到 ⇒ `Err(查过哪一份 PATH、几个目录)`，不说「未装」（它可能装了、只是不在这一份上）。
/// 找到的是 `.ps1`、这台的执行策略不让跑本地脚本 ⇒ `Err(那一句)`，不起（执行策略只在这一形才问）。
pub fn agent_launch(prog: &str, given: Option<&str>) -> Result<AgentLaunch, String> {
    let asked = match given {
        Some(_) => None,
        None => session_shell_path(),
    };
    let found = agent_launch_in(
        prog,
        given.or(asked.as_deref()),
        std::env::var("PATH").ok().as_deref(),
        cfg!(windows),
        &|p| p.is_file(),
    )?;
    // 找到的那个文件：`.ps1` 那一形是交给 PowerShell 的最后一个前导参数，别的就是程序本身。
    let file = std::path::PathBuf::from(found.lead.last().unwrap_or(&found.program));
    let policy = || powershell::execution_policy(PsHost::Powershell).effective;
    let as_found = SessionCommand::Found {
        file: file.clone(),
        program: found.program.clone(),
        lead: found.lead.clone(),
        by: found.by,
    };
    match script_refused_by_policy(&as_found, &policy) {
        Some(word) => Err(copy_core::copy_text(
            "beCcm.execDirect.scriptRefused",
            &[("file", &file.display().to_string()), ("policy", &word)],
        )),
        None => Ok(found),
    }
}

/// [`agent_launch`] 的本体（两份 `PATH` · 平台 · 查文件都是参数）。起会话那个 shell 的 `PATH` 问不出 ⇒ 照本进程的找、`PATH` 不另给；
/// 问得出 ⇒ 只照它找（上面没有就是没有，不退回本进程那一份：起会话里敲它也起不来）。用户给的是路径（带分隔符）⇒ 不替他找，原样起。
pub fn agent_launch_in(
    prog: &str,
    session: Option<&str>,
    own: Option<&str>,
    windows: bool,
    is_file: &dyn Fn(&std::path::Path) -> bool,
) -> Result<AgentLaunch, String> {
    let session = session.filter(|p| !p.trim().is_empty());
    if prog.contains('/') || (windows && prog.contains('\\')) {
        return Ok(AgentLaunch {
            program: prog.into(),
            lead: Vec::new(),
            by: StartBy::Itself,
        });
    }
    let path = session.or(own);
    match find_session_command(prog, path, windows, is_file) {
        SessionCommand::Found {
            program, lead, by, ..
        } => Ok(AgentLaunch { program, lead, by }),
        SessionCommand::Absent => {
            let dirs = path.map_or(0, |p| path_dirs(p).len()).to_string();
            Err(match session {
                Some(_) => copy_core::copy_text("beAgentLaunch.absent.session", &[("dirs", &dirs)]),
                None => copy_core::copy_text("beAgentLaunch.absent.own", &[("dirs", &dirs)]),
            })
        }
        SessionCommand::Unknown => Err(copy_core::copy_text("beAgentLaunch.path.unknown", &[])),
    }
}

/// 找到的是 PowerShell 脚本（`.ps1` 那一形）、这台 PowerShell 的执行策略不运行本地未签名脚本（`Restricted` · `AllSigned`）
/// ⇒ `Some(那一档的原词)`：不起、照实说。**不加 `-ExecutionPolicy Bypass`**（那是替用户改这台的安全设置）。
/// 判法只此一处（「跑不跑」那张词表是 [`powershell::policy_loads_local_script`]）。
///
/// `policy` 只在脚本那一形才问：问一趟要起一个 PowerShell，不便宜 ⇒ 足迹与起新会话框不问，真要起的那一刻（`ccm`）才问；
/// 问不到 ⇒ `None`，照起（起不来时 PowerShell 自己报）。
pub fn script_refused_by_policy(
    found: &SessionCommand,
    policy: &dyn Fn() -> Option<String>,
) -> Option<String> {
    let SessionCommand::Found {
        by: StartBy::PowerShellFile,
        ..
    } = found
    else {
        return None;
    };
    let word = policy()?;
    (powershell::policy_loads_local_script(word.trim()) == Some(false))
        .then(|| word.trim().to_string())
}

/// `PATH` 切成目录（Windows 的 `;` 与盘符冒号走 `std::env::split_paths`；空项不算）。后端里切 `PATH` 只此一处：
/// 找命令一律经 [`find_session_command`]；别处只许拿它数一数查过几个目录（找不到时那句话里说）。
pub fn path_dirs(path_env: &str) -> Vec<std::path::PathBuf> {
    std::env::split_paths(path_env)
        .filter(|d| !d.as_os_str().is_empty())
        .collect()
}

/// `<shell> -l -i -c <打出 PATH>`，`TERM=dumb`（不起）。只 unix 那一臂问登录 shell（Windows 读注册表，见 [`fresh_terminal_path`]）。
#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "问起会话那个 shell 的 `PATH`：用户的登录 shell 跑一句只 `printf` 出 `PATH` 的固定脚本、有期限；它读写什么由用户的 rc 定，后端进程自身不写"
)]
pub(crate) fn login_shell_asking_path(shell: &str) -> Child {
    let ask = Child::new(shell)
        .args([
            "-l",
            "-i",
            "-c",
            &format!(
                "printf '%s%s%s' {m} \"$PATH\" {m}",
                m = shell_quote_core::posix_quote(SESSION_PATH_MARK)
            ),
        ])
        .env("TERM", "dumb")
        // 离开本进程的控制终端：挂着终端时交互 shell 落在后台组，一碰终端就被 SIGTTIN 停住、等满期限被杀。
        .off_terminal();
    // 子进程缺省拿的就是这一趟问出来的那一份（`Child` 的 `PATH` 那一格）⇒ 这一趟自己显式给本进程的，不递归。
    match std::env::var_os("PATH") {
        Some(p) => ask.env("PATH", p),
        None => ask.env_remove("PATH"),
    }
}

/// 起它（stdin 接空 · 到期限整组杀，都是 [`Child::run`] 的；离开终端是 [`login_shell_asking_path`] 交的）、从输出里认那一段。
pub(crate) fn ask_session_path(
    cmd: Child,
    within: crate::platform::child::Deadline,
) -> Option<String> {
    match cmd.run(within) {
        Ok(out) => parse_marked_path(&String::from_utf8_lossy(&out.stdout)),
        Err(e) => {
            tracing::warn!("问起会话那个 shell 的 PATH 没问成：{e}");
            None
        }
    }
}

/// 输出里最后一对标记中间那一段；没有 / 空 ⇒ `None`。
pub(crate) fn parse_marked_path(out: &str) -> Option<String> {
    let (head, _) = out.rsplit_once(SESSION_PATH_MARK)?;
    let (_, path) = head.rsplit_once(SESSION_PATH_MARK)?;
    (!path.trim().is_empty()).then(|| path.to_string())
}

/// 这台的哪一代 PowerShell：两代各读各的 profile 目录、各有一份执行策略（线上名 `powershell` / `pwsh`）。
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum PsHost {
    /// Windows 自带的 5.1。
    Powershell,
    /// PowerShell 7。
    Pwsh,
}

/// 备一条 `<那一代>.exe -NoProfile -NonInteractive -Command <脚本>`（不弹窗）。
/// **非 Windows 上回 `None`** —— 那里没有自带的 PowerShell（同 [`posix_shell`] 的反面，理由同）。
///
/// 只给**固定脚本**用（`Get-Alias` · 执行策略那两句）；`-NoProfile` 让结果不被用户 profile 左右，`-NonInteractive` 让它绝不等人回车。
/// 剥掉继承来的 `PSExecutionPolicyPreference`：那是父进程给的进程级策略，新开的 PowerShell 窗口没有它。
/// 不 `spawn`，送出去那一下归调用方。
pub(crate) fn powershell_on(host: PsHost, script: &str) -> Option<Child> {
    speaks_powershell().then(|| powershell_command(host, script))
}

#[expect(
    clippy::disallowed_methods,
    reason = "起 PowerShell 只跑固定脚本：问内建别名 · 问执行策略 · 问连接表与进程表（只读）；唯一一种写是用户点了确认后设当前用户 `RemoteSigned`（值写死，不收界面给的策略值）"
)]
fn powershell_command(host: PsHost, script: &str) -> Child {
    let c = match host {
        PsHost::Powershell => Child::new("powershell.exe"),
        PsHost::Pwsh => Child::new("pwsh.exe"),
    };
    c.args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env_remove("PSExecutionPolicyPreference")
        .no_console_window()
}

/// 这台 shell 里进 `dir` 那一行（Windows 上 PowerShell，别处 POSIX）；不跟别的命令。
pub fn enter_dir_line(dir: &str) -> String {
    let here = if speaks_powershell() {
        dialect::Shell::PowerShell
    } else {
        dialect::Shell::Posix
    };
    enter_dir_line_in(here, dir)
}

/// [`enter_dir_line`] 按给定方言写（两臂都在这台判得到）。
pub(crate) fn enter_dir_line_in(shell: dialect::Shell, dir: &str) -> String {
    match shell {
        dialect::Shell::Posix => posix::cd(&shell_quote_core::posix_quote(dir)),
        dialect::Shell::PowerShell => powershell::set_location(&dialect::ps_literal(dir))
            .trim_end_matches("; ")
            .to_string(),
    }
}

/// 这台后端**说不说 PowerShell** —— 别名方言那一道闸（`control/sessions/launch/aliases::dialect_here`）只问它。
/// 「本机」与「远端」对后端没有区别（本机＝不走 ssh 的远端）：PowerShell ⇔ 这台是 Windows。
pub fn speaks_powershell() -> bool {
    cfg!(windows)
}

/// 这台机器上「开一个终端窗口跑一串命令」那一串是哪种语言：Windows 是 PowerShell，别处是 POSIX shell
/// （本机起会话的渲染按它挑写法，`control/sessions/launch/launch_render/mod.rs` 的 `Host`）。
pub const LOCAL_TERMINAL_IS_POWERSHELL: bool = cfg!(windows);

/// 空终端（托管终端里不起 agent 那一形）里跑的那一串 argv：这台用户的登录 shell。POSIX 是「在此打开终端」那一句的登录 shell 半段
/// （[`posix::cd_then_login_shell`]，目录由起它的那一方给），交 `sh -c`；Windows 是 PowerShell。
pub fn bare_terminal_argv() -> Vec<String> {
    #[cfg(unix)]
    {
        vec!["sh".into(), "-c".into(), posix::cd_then_login_shell(None)]
    }
    #[cfg(not(unix))]
    {
        vec!["powershell.exe".into(), "-NoLogo".into()]
    }
}

/// 前台程序名是这几个之一 ⇒ 那是一个 shell（登录 shell 的 `-bash` 去掉前缀照认）。只比终端报的前台程序名，不起 shell。
const SHELLS: &str = "bash zsh fish sh dash ksh tcsh csh nu pwsh powershell";

/// `program`（终端报的前台程序名）是不是一个 shell。
pub fn is_shell_program(program: &str) -> bool {
    let p = program.trim_start_matches('-');
    SHELLS.split_whitespace().any(|s| s == p)
}

#[cfg(test)]
#[path = "../../../../tests/backend/platform/shell_tests.rs"]
mod tests;
// 方言专属语法字面量只住本目录（两向）。
#[cfg(test)]
#[path = "../../../../tests/backend/platform/shell_home_guard.rs"]
mod home_guard;
