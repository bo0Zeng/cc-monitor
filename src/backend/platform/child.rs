//! 后端起子进程的**唯一原语**：生产段的 `Command::new` 只住这里。
//!
//! 五种用法：[`Child::run`]（起它、等它，**期限必填**）· [`Child::detach_until_ready`]（脱离起、读回信管道等它说起好了）·
//! [`Child::exec_replace`]（ccm 最终那一跳：POSIX 就地 exec，Windows 起它、等它、透传退出码）·
//! [`Child::stream`]（长寿、读它的输出流，拿着的那一方放手 ⇒ 杀整组、收尸：终端实时预览的 tmux 控制模式客户端）·
//! [`Child::converse`]（一问一答：stdin 写一行、两条输出逐行收，放手 ⇒ 杀整组：在 app 里登录一个号的官方登录子命令）。
//!
//! # 环境
//!
//! 继承来的 [`OWN_ENVS`]（起常驻后端的那一方只交给它自己用的那几格）**无条件摘掉**，没有开关。
//! 显式往下交自有格只有 [`Child::pass_own`] 一个口；通用的 [`Child::env`] 遇到自有键拒收。
//!
//! # 期限
//!
//! `run` 把子进程放进它自己的进程组（Windows：一个 Job）。等退出与读两条输出分在不同线程；
//! 发起的那一侧只做**一次有界等待**。到点 ⇒ 杀整组 / 终止整个 Job ⇒ 直接子进程被收尸 ⇒ 回 [`ChildFail::TimedOut`]。
//! 逃出组的孙进程（自己 `setsid` 的）若攥着输出管道，读线程放手、记一行日志，不拖住发起方。
//! 期限值归发起方：常量住调用点模块，类型是 [`Deadline`]（只交给 `run`，不对外换成时长）。
//!
//! # 整条命令的总期限
//!
//! 一条阻塞档命令里连发几发时，分派那一层装一个 [`Budget`]：各发共用剩下的时间（`run` 取「自己的期限」与「剩下的」里小的那个），
//! 没剩 ⇒ 不起、直接回超时。总期限 ＝ 后端登记的上限与发起方给的截止时刻（[`Until`]）里早的那个：发起方放手之前，先答的是后端那句准话。
//! 异步档的命令不占线程，同一个总期限经 [`bounded`] 执行（测试连接：到点丢掉那一趟，结局照这个数说）。

use crate::platform::child_env::OWN_ENVS;
use copy_core::copy_text;
use copy_core::{Discard, Why};
use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::marker::PhantomData;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 一次 [`Child::run`] 的期限。只由 [`Deadline::secs`] / [`Deadline::millis`] 造，只在本模块里换成时长。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadline(Duration);

impl Deadline {
    #[expect(
        clippy::disallowed_methods,
        reason = "起子进程原语的期限类型 `Deadline` 唯一造时长的地方：`Deadline` 只交给 `Child::run` 那一次有界等待，模块外拿不到它的时长（没有取值口），拿去做节拍做不到"
    )]
    pub const fn millis(n: u64) -> Deadline {
        Deadline(Duration::from_millis(n))
    }

    pub const fn secs(n: u64) -> Deadline {
        Deadline::millis(n * 1000)
    }

    /// 按上限 `cap` 与发起方截止时刻取小的那个（已过 ⇒ 零）：[`Budget::capped`] 与 [`bounded`] 同一个算法。
    pub fn within(cap: Deadline, until: Option<Until>) -> Deadline {
        match until {
            Some(Until(t)) => Deadline(cap.0.min(t.saturating_duration_since(now()))),
            None => cap,
        }
    }

    /// 交给下一跳的期限口（`--within-ms` · 请求信封 `within_ms`）的毫秒数：发起方的期限原样往下带，不在这里造新的。
    pub fn as_ms(self) -> u64 {
        u64::try_from(self.0.as_millis()).unwrap_or(u64::MAX)
    }

    /// 给文案用的秒数（向上取整）。
    pub fn shown_secs(self) -> u64 {
        u64::try_from(self.0.as_millis().div_ceil(1000)).unwrap_or(u64::MAX)
    }
}

/// 一条阻塞档命令的**总期限**：这条命令里各发子进程共用剩下的时间。
///
/// 挂在执行这条命令的线程上（阻塞档一条命令占一根线程），**只由分派那一层装**（[`Budget::capped`]），命令本身不装；
/// 守卫掉了就还原成装之前的样子（线程池复用这根线程跑下一条命令时不残留）。嵌套只收紧、不放宽。
#[must_use] // 总期限只在守卫活着时有效
pub struct Budget {
    prev: Option<Span>,
    /// 不许跨线程交出去（还原的是装它的那根线程）。
    _here: PhantomData<*const ()>,
}

/// 这根线程此刻的总期限：报给人看的总长 · 到点时刻。
#[derive(Debug, Clone, Copy)]
struct Span {
    total: Deadline,
    ends: Instant,
}

thread_local! {
    static SPAN: Cell<Option<Span>> = const { Cell::new(None) };
}

/// 发起方给的截止时刻：分派那一层收到请求时把「发起方期限 − 余量」换成的绝对时刻（之后只收紧、不重新计时）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Until(Instant);

impl Until {
    /// 从现在起 `d`；远到钟面装不下 ⇒ `None`（等于没给）。
    pub fn after(d: Deadline) -> Option<Until> {
        now().checked_add(d.0).map(Until)
    }

    /// 到那一刻还剩几毫秒（已过 ⇒ 0）。
    pub fn left_ms(self) -> u64 {
        u64::try_from(self.0.saturating_duration_since(now()).as_millis()).unwrap_or(u64::MAX)
    }
}

impl Budget {
    /// 按上限 `cap` 装；发起方给了截止时刻 ⇒ 取上限与「到那一刻还剩多少」里小的那个（已过 ⇒ 零：一发都不起）。
    pub fn capped(cap: Deadline, until: Option<Until>) -> Budget {
        Budget::start(Deadline::within(cap, until))
    }

    /// 从现在起 `total`。这根线程上已有更紧的 ⇒ 沿用那个（只收紧、不放宽）。
    fn start(total: Deadline) -> Budget {
        let mine = Span {
            total,
            ends: now() + total.0,
        };
        let prev = SPAN.get();
        SPAN.set(Some(match prev {
            Some(p) if p.ends <= mine.ends => p,
            _ => mine,
        }));
        Budget {
            prev,
            _here: PhantomData,
        }
    }
}

/// 这根线程上装着的总期限剩时为 0（没装 ⇒ 否）：下层把「这一发到点」交上来时，调用方凭它分「这条命令的期限用完了」
/// 与「那一发自己卡住、期限还有剩」。
pub fn budget_spent() -> bool {
    Span::here().is_some_and(|s| s.remaining().is_none())
}

impl Drop for Budget {
    fn drop(&mut self) {
        SPAN.set(self.prev);
    }
}

impl Span {
    /// 这根线程上装着的那一个（没装 ⇒ `None`）。
    fn here() -> Option<Span> {
        SPAN.get()
    }

    /// 还剩多少；没剩 ⇒ `None`。
    fn remaining(self) -> Option<Deadline> {
        self.ends
            .checked_duration_since(now())
            .filter(|d| !d.is_zero())
            .map(Deadline)
    }
}

/// 异步档那一条命令的一次有界等待（总期限 `total`，由 [`Deadline::within`] 算）：到点 ⇒ 丢掉 `f`（它持有的一并收）、回 `Err(total)`。
#[expect(
    clippy::disallowed_methods,
    reason = "异步档命令的总期限（`child::bounded`）：发起方给的截止时刻与后端登记的上限里早的那个，只交给这一次有界等待，不驱动循环"
)]
pub async fn bounded<F: std::future::Future>(total: Deadline, f: F) -> Result<F::Output, Deadline> {
    tokio::time::timeout(total.0, f).await.map_err(|_| total)
}

/// 读一次单调钟（后端生产段唯一一处）：只用来算总期限还剩多少，不驱动任何等待。
#[expect(
    clippy::disallowed_methods,
    reason = "起子进程原语的总期限（`Budget`）：一条阻塞档命令里连发几发时，各发共用剩下的时间 —— 装总期限时读一次、每发起之前读一次，只用来把那一次有界等待截短，不驱动任何循环、不产生节拍"
)]
fn now() -> Instant {
    std::time::Instant::now()
}

/// 超时杀组之后，等读线程收尾的宽限：过了仍没收尾 ⇒ 输出管道被逃出组的进程攥着，放手。
const DRAIN_AFTER_KILL: Deadline = Deadline::millis(1_000);

/// 起不成 / 等不到。
#[derive(Debug)]
pub enum ChildFail {
    /// 程序不在（`ENOENT` 一类）。
    NotFound(std::io::Error),
    /// 到了期限仍没结束：整组已杀、直接子进程已收。
    TimedOut { program: String, after: Deadline },
    /// 其余 IO 错（含本平台没有这一格：`ErrorKind::Unsupported`）。
    Io(std::io::Error),
}

impl std::fmt::Display for ChildFail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChildFail::NotFound(e) | ChildFail::Io(e) => write!(f, "{e}"),
            ChildFail::TimedOut { program, after } => f.write_str(&copy_text(
                "beChild.run.timedOut",
                &[
                    ("program", program.as_str()),
                    (
                        "dur",
                        &copy_core::format_duration(after.shown_secs().saturating_mul(1000)),
                    ),
                ],
            )),
        }
    }
}

impl ChildFail {
    fn of_spawn(e: std::io::Error) -> ChildFail {
        if e.kind() == std::io::ErrorKind::NotFound {
            ChildFail::NotFound(e)
        } else {
            ChildFail::Io(e)
        }
    }

    pub fn is_timed_out(&self) -> bool {
        matches!(self, ChildFail::TimedOut { .. })
    }

    /// 阻塞档命令把这次失败交成命令级的码 ＋ 话：超时 ⇒ [`TIMED_OUT`] ＋ 原语的话；其余 ⇒ `other` ＋ 调用方的话。
    pub fn into_cmd_err(
        self,
        other: &str,
        said: impl FnOnce(&ChildFail) -> String,
    ) -> copy_core::said::Said {
        match self {
            ChildFail::TimedOut { .. } => copy_core::said::Said::new(TIMED_OUT, self.to_string()),
            _ => copy_core::said::Said::new(other, said(&self)),
        }
    }
}

impl ChildFail {
    /// 同 [`ChildFail::into_cmd_err`]，但句子里只给原因词（经 [`spawn_said`]，`said` 拿到的是 [`copy_core::spawn_reason`] 那一词），
    /// 系统原话另带（进复制详情）。超时那一档照旧：原语那句就是成品，没有原话。
    pub fn into_cmd_said(
        self,
        other: &'static str,
        said: impl FnOnce(&str) -> String,
    ) -> (&'static str, copy_core::said::Said) {
        match self {
            ChildFail::TimedOut { .. } => {
                (TIMED_OUT, copy_core::said::Said::from(self.to_string()))
            }
            ChildFail::NotFound(e) | ChildFail::Io(e) => (other, spawn_said(&e, said)),
        }
    }
}

/// ★ 起不来那一句只这一处取原因词（[`copy_core::spawn_reason`]）：`said` 拿那一词写句子，系统原话另带。
/// [`ChildFail::into_cmd_said`] 与调用方自己起不来的那几下（取本程序路径 · 起线程）都经它。
pub fn spawn_said(e: &std::io::Error, said: impl FnOnce(&str) -> String) -> copy_core::said::Said {
    copy_core::said::Said::with_raw(said(&copy_core::spawn_reason(e.kind())), e)
}

/// 命令级码：这条命令起的子进程过了期限没结束（已杀整组）。
pub const TIMED_OUT: &str = "child_timed_out";

/// 起子进程前最后一道：生产构建里是空的；测试构建（连上层的测试档，经 `test-support`）换成 `tests/` 那一份（裸名 `tmux` 落到本进程自己的空 socket 目录）。
#[cfg_attr(
    any(test, feature = "test-support"),
    path = "../../../tests/backend/platform/child_tmux_fence.rs"
)]
#[cfg_attr(
    any(test, feature = "test-support"),
    expect(
        clippy::disallowed_methods,
        reason = "测试档那一份先建 socket 目录（同各包测试段放开的那几样）"
    )
)]
mod tmux_fence;

/// 要起的那个子进程（程序 · argv · 显式环境）。stdin 默认是空设备；[`Child::stdin_bytes`] 给了 ⇒ [`Child::run`] 把那几个字节喂进去、写完就关。
pub struct Child {
    program: OsString,
    args: Vec<OsString>,
    /// `Some(键)` ⇒ 先清空，只从宿主继承这几键（自有格列了也不继承）。
    inherit_only: Option<Vec<&'static str>>,
    /// 显式交的：`Some` 设、`None` 摘。排在继承之后（显式压过继承）。
    envs: Vec<(OsString, Option<OsString>)>,
    no_console_window: bool,
    /// [`Child::run`] 时自成一个会话、离开本进程的控制终端（只有问登录 shell 要 `PATH` 那一趟要，见 [`Child::off_terminal`]）。
    off_terminal: bool,
    /// 工作目录；`None` ＝ 照宿主的。
    cwd: Option<std::path::PathBuf>,
    /// 喂给它 stdin 的字节（只 [`Child::run`] 认）；`None` ＝ 空设备。
    stdin: Option<Vec<u8>>,
}

impl Child {
    pub fn new(program: impl AsRef<OsStr>) -> Child {
        Child {
            program: program.as_ref().to_os_string(),
            args: Vec::new(),
            inherit_only: None,
            envs: Vec::new(),
            no_console_window: false,
            off_terminal: false,
            cwd: None,
            stdin: None,
        }
    }

    /// [`Child::run`] 把这几个字节喂进它的 stdin（另一条线写，写完就关：大过管道缓冲也不与读输出互等）。
    pub fn stdin_bytes(mut self, bytes: Vec<u8>) -> Child {
        self.stdin = Some(bytes);
        self
    }

    /// 在这个目录里起它。
    pub fn current_dir(mut self, dir: impl AsRef<std::path::Path>) -> Child {
        self.cwd = Some(dir.as_ref().to_path_buf());
        self
    }

    pub fn arg(mut self, a: impl AsRef<OsStr>) -> Child {
        self.args.push(a.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(mut self, it: I) -> Child
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(it.into_iter().map(|a| a.as_ref().to_os_string()));
        self
    }

    /// 显式交一格环境。自有格（[`OWN_ENVS`]）不收：那一类只经 [`Child::pass_own`]。
    pub fn env(mut self, k: impl AsRef<OsStr>, v: impl AsRef<OsStr>) -> Child {
        let k = k.as_ref();
        if is_own(k) {
            debug_assert!(false, "自有环境 {k:?} 只经 pass_own 交");
            tracing::warn!("起 {:?}：自有环境 {k:?} 经通用口交，已忽略", self.program);
            return self;
        }
        self.envs
            .push((k.to_os_string(), Some(v.as_ref().to_os_string())));
        self
    }

    pub fn env_remove(mut self, k: impl AsRef<OsStr>) -> Child {
        self.envs.push((k.as_ref().to_os_string(), None));
        self
    }

    /// 显式往下交一格**自有**环境（只有起常驻后端那一处要）。`key` 必须在 [`OWN_ENVS`] 里。
    pub fn pass_own(mut self, key: &str, value: impl AsRef<OsStr>) -> Child {
        if !OWN_ENVS.contains(&key) {
            debug_assert!(false, "{key} 不是自有环境");
            tracing::warn!("起 {:?}：{key} 不是自有环境，pass_own 忽略", self.program);
            return self;
        }
        self.envs
            .push((OsString::from(key), Some(value.as_ref().to_os_string())));
        self
    }

    /// 清空环境，只从宿主继承 `keys` 里的这几键（自有格列了也不继承）。显式交的照旧排在后面。
    pub fn inherit_only(mut self, keys: &[&'static str]) -> Child {
        self.inherit_only = Some(keys.to_vec());
        self
    }

    /// Windows：不给控制台程序新开黑框（`CREATE_NO_WINDOW`）。别处什么都不做。
    pub(crate) fn no_console_window(mut self) -> Child {
        self.no_console_window = true;
        self
    }

    /// Unix：[`Child::run`] 起它时自成一个会话（`setsid`），离开本进程的控制终端；组号仍即 pid，到期限整组杀照旧。别处什么都不做。
    /// 只给问登录 shell 要 `PATH` 那一趟（`platform::shell::login_shell_asking_path`）：本进程挂在用户终端上时（ssh 会话里敲 `ccm`），
    /// 只自成一组的子进程落在那个终端的后台组，交互 shell 一碰终端就被 SIGTTIN 停住、等满期限被杀，问不出 ⇒ 链上每一跳再问再停。
    pub(crate) fn off_terminal(mut self) -> Child {
        self.off_terminal = true;
        self
    }

    fn label(&self) -> String {
        std::path::Path::new(&self.program)
            .file_name()
            .unwrap_or(&self.program)
            .to_string_lossy()
            .into_owned()
    }

    /// 判据看要起的那条命令（程序 · argv · 环境）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn built(&self) -> Command {
        self.command()
    }

    /// 子进程照哪份 `PATH` —— **只在这里定**：调用方显式给了（设或摘）⇒ 照它；只继承几键（[`Child::inherit_only`]：白名单那一形，
    /// 插件）⇒ 照白名单（列了 `PATH` 就是本进程的那一份）；
    /// 别的 ⇒ unix 上给起会话那个 shell 的那一份（[`crate::platform::shell::session_shell_path`]：经 ssh 非登录 shell 起的后端
    /// 自己的 `PATH` 常没有用户级 `bin`，会话里敲得到的程序它起不来）；问不出 ⇒ 照本进程的。问 `PATH` 的那一趟自己显式给，不递归。
    /// 非 unix：会话的环境与本进程同源，照本进程的。
    fn default_path(&self) -> Option<String> {
        if !cfg!(unix) || self.inherit_only.is_some() || self.envs.iter().any(|(k, _)| k == "PATH")
        {
            return None;
        }
        crate::platform::shell::session_shell_path()
    }

    /// 每一个口（`run` · `detach` · `stream` · `converse` · 伪终端 · `exec_replace`）起子进程前都经这里造 `Command`；
    /// 先把本进程从上一层继承来的三格标准句柄设成不可继承（[`os::keep_own_stdio`]），这一层起的谁都不顺带攥着它们。
    fn command(&self) -> Command {
        os::keep_own_stdio();
        #[expect(
            clippy::disallowed_methods,
            reason = "起子进程原语：后端生产段起子进程只在这一处造 `Command`（期限 · 杀整组 · 环境都在这一层做）"
        )]
        let mut c = Command::new(&self.program);
        c.args(&self.args);
        if let Some(keys) = &self.inherit_only {
            c.env_clear();
            for k in keys.iter().filter(|k| !is_internal_name(k)) {
                if let Some(v) = std::env::var_os(k) {
                    c.env(k, v);
                }
            }
        }
        for k in OWN_ENVS {
            c.env_remove(k);
        }
        // 后端内部那几族（不论谁交的、是不是本进程自己的）一律不往下传。
        for (k, _) in std::env::vars_os() {
            if is_internal_name(&k.to_string_lossy()) {
                c.env_remove(&k);
            }
        }
        // 给的是起会话那个 shell 的 `PATH` ⇒ 带上那一格，子进程不再问（[`crate::platform::shell::SESSION_PATH_GIVEN`]）；
        // 别的（显式给的 · 只继承几键 · 非 unix）⇒ 摘掉，继承来的那一格不替这一份作保。
        match self.default_path() {
            Some(p) => {
                c.env("PATH", p);
                c.env(crate::platform::shell::SESSION_PATH_GIVEN, "1");
            }
            None => {
                c.env_remove(crate::platform::shell::SESSION_PATH_GIVEN);
            }
        }
        for (k, v) in &self.envs {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        if let Some(d) = &self.cwd {
            c.current_dir(d);
        }
        if self.no_console_window {
            os::no_console_window(&mut c);
        }
        tmux_fence::apply(&self.program, &self.args, &self.envs, &mut c);
        c
    }

    /// 起它、等它、收两条输出；**期限必填**。到点 ⇒ 杀整组（Windows：终止 Job）、收尸、回 `TimedOut`。
    /// 装着总期限（[`Budget`]）⇒ 只等「自己的期限」与「剩下的」里小的那个；没剩 ⇒ 不起、直接回 `TimedOut`。
    /// 被总期限截短的那一次超时，话里报总期限（整条命令等了这么久）。
    /// 每条输出超了 [`PIPE_CAP`] ⇒ 这一趟回错。
    pub fn run(self, within: Deadline) -> Result<Output, ChildFail> {
        let c = self.run_stdout_capped(within, PIPE_CAP)?;
        use cap_core::CappedAll::All;
        match (c.stdout, c.stderr) {
            (All(stdout), All(stderr)) => Ok(Output {
                status: c.status,
                stdout,
                stderr,
            }),
            _ => Err(ChildFail::Io(too_big(PIPE_CAP))),
        }
    }

    /// 同 [`Child::run`]，只是标准输出照 `out_cap` 收、stderr 照 [`STDERR_CAP`] 收；哪一路超了都一样：余下的照读掉、那一路交 `OverCap`，
    /// 退出码照交，不当这一趟失败（一次性跑一件活那一口：结果超了上限照实说没有）。[`Child::run`] 也走这一份。
    #[expect(
        clippy::disallowed_methods,
        reason = "超时杀组之后，等读输出的线程收尾的宽限：过了仍没收尾 ⇒ 输出管道被逃出组的进程攥着，放手并记一行日志；起子进程原语（`Child::run`）等子进程结束的一次有界等待：阻塞档命令起的 tmux / ssh / PowerShell 卡住时，没有它整条命令（或 watcher 的事件循环）就一直挂着"
    )]
    pub fn run_stdout_capped(
        self,
        within: Deadline,
        out_cap: cap_core::Cap,
    ) -> Result<Capped, ChildFail> {
        let program = self.label();
        let (within, said) = match Span::here() {
            None => (within, within),
            Some(s) => match s.remaining() {
                None => {
                    return Err(ChildFail::TimedOut {
                        program,
                        after: s.total,
                    })
                }
                Some(left) if left.0 < within.0 => (left, s.total),
                Some(_) => (within, within),
            },
        };
        let mut cmd = self.command();
        cmd.stdin(if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        if self.off_terminal {
            os::own_session(&mut cmd);
        } else {
            os::own_group(&mut cmd);
        }
        let mut child = cmd.spawn().map_err(ChildFail::of_spawn)?;
        let group = os::Group::adopt(&child);
        if let (Some(bytes), Some(mut pipe)) = (self.stdin, child.stdin.take()) {
            // 它先退了 · 不读 stdin ⇒ 写的那一下报管道断：照它退出的结局交，不当起不来。写完 `pipe` 落地 ⇒ 它读到头。
            let label = program.clone();
            std::thread::spawn(move || {
                use std::io::Write as _;
                if let Err(e) = pipe.write_all(&bytes) {
                    tracing::debug!("{label} 没读完喂给它的 stdin（{e}）⇒ 照它退出的结局交");
                }
            });
        }

        // 读两条输出（一个线程一条），读完交 `Ev::Piped`。
        let (ev_tx, ev_rx) = mpsc::channel::<Ev>();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let piped_tx = ev_tx.clone();
        std::thread::spawn(move || {
            let e = std::thread::spawn(move || read_capped(err, STDERR_CAP));
            let o = read_capped(out, out_cap);
            let e = e
                .join()
                .unwrap_or_else(|_| Ok(cap_core::CappedAll::All(Vec::new())));
            piped_tx.send(Ev::Piped(o, e)).discard(Why::PeerGone); // 等待线程已按放手收尾 ⇒ 读完的输出没人收
        });

        // 等退出（不收尸）→ 等输出读完或发起方放弃 → 收尸。收尸与杀组互斥：收尸之前 pid 仍被占着，杀组不会误伤。
        let reaped = Arc::new(Mutex::new(false));
        let (done_tx, done_rx) = mpsc::channel::<std::io::Result<Capped>>();
        let reaped_w = Arc::clone(&reaped);
        let label = program.clone();
        std::thread::spawn(move || {
            os::exited_unreaped(&mut child);
            let ev = ev_rx.recv();
            let status = {
                let mut r = reaped_w.lock().unwrap_or_else(|p| p.into_inner());
                *r = true;
                child.wait()
            };
            match ev {
                Ok(Ev::Piped(o, e)) => {
                    // 发起方过了期限已放手、回了超时 ⇒ 这份结果没人收
                    done_tx
                        .send(status.and_then(|s| {
                            Ok(Capped {
                                status: s,
                                stdout: o?,
                                stderr: e?,
                            })
                        }))
                        .discard(Why::PeerGone);
                }
                Ok(Ev::GaveUp) | Err(_) => {
                    if !matches!(ev_rx.recv_timeout(DRAIN_AFTER_KILL.0), Ok(Ev::Piped(..))) {
                        tracing::warn!(
                            "{label} 超时已杀组，输出管道仍被逃出组的进程攥着 ⇒ 读线程放手"
                        );
                    }
                }
            }
        });

        match done_rx.recv_timeout(within.0) {
            Ok(r) => r.map_err(ChildFail::Io),
            Err(RecvTimeoutError::Timeout) => {
                {
                    let r = reaped.lock().unwrap_or_else(|p| p.into_inner());
                    // 已收尸 ⇒ 等待线程已拿到输出、答案正在路上；不再杀（组号可能已不归它）。
                    if !*r {
                        group.kill();
                        ev_tx.send(Ev::GaveUp).discard(Why::PeerGone); // 等待线程已收尾退出 ⇒ 放手那一声没人收
                    }
                }
                Err(ChildFail::TimedOut {
                    program,
                    after: said,
                })
            }
            Err(RecvTimeoutError::Disconnected) => Err(ChildFail::Io(std::io::Error::other(
                copy_text("beChild.run.lost", &[("program", program.as_str())]),
            ))),
        }
    }

    /// 脱离起一个**会回信**的后台进程（托管终端 · 常驻后端）：自成进程组 · stdin 与 stderr 空（Windows 另不要控制台、脱离起它的那个 Job），
    /// 它的 stdout 换成一根回信管道。
    /// 被起的那一方起好了写一行 [`READY_LINE`]（[`say_ready`]）；起不来就把原话写进去再退出（[`say_not_up`]）。起的那一方读到哪样算哪样：
    /// - 读到那一行 ⇒ [`Started::Ready`]，当场放手（读端关掉；之后它往 stdout 写只会写错，[`say_ready`] 那一类都不管写错）；
    /// - 读到头（它关了回信管道 · 退了）⇒ 有界地等它的退出码 ⇒ [`Started::Exited`]，原话是它写过的全部；
    /// - 期限内两样都没有 ⇒ 看它退没退：退了同上；没退 ⇒ [`Started::Stuck`]（照实说卡住，不杀它）。
    #[expect(
        clippy::disallowed_methods,
        reason = "起后台进程那一下等它回信的一次有界等待（起好就止，不是节拍）；它退了之后等退出码的一次宽限"
    )]
    pub fn detach_until_ready(self, within: Deadline) -> Result<Started, ChildFail> {
        let mut cmd = self.command();
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = os::spawn_detached(&mut cmd).map_err(ChildFail::of_spawn)?;
        let pid = child.id();
        let Some(reply) = child.stdout.take() else {
            return Ok(Started::Stuck {
                pid,
                said: String::new(),
            });
        };
        let (tx, rx) = mpsc::channel::<Reply>();
        std::thread::spawn(move || {
            use std::io::BufRead as _;
            let mut r = std::io::BufReader::new(reply);
            let mut line = String::new();
            loop {
                line.clear();
                match r.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        tx.send(Reply::End).discard(Why::PeerGone); // 起的那一方已放手
                        return;
                    }
                    Ok(_) if line.trim_end() == READY_LINE => {
                        tx.send(Reply::Ready).discard(Why::PeerGone);
                        return; // 读端随这条线一起关掉
                    }
                    Ok(_) => {
                        if tx.send(Reply::Said(line.clone())).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let ends = now() + within.0;
        let mut said = String::new();
        let ended = loop {
            match rx.recv_timeout(ends.saturating_duration_since(now())) {
                Ok(Reply::Ready) => {
                    reap_later(child);
                    return Ok(Started::Ready { pid });
                }
                Ok(Reply::Said(s)) => said.push_str(&s),
                Ok(Reply::End) | Err(RecvTimeoutError::Disconnected) => break true,
                Err(RecvTimeoutError::Timeout) => break false,
            }
        };
        if !ended {
            return Ok(match child.try_wait() {
                Ok(Some(st)) => Started::Exited {
                    code: st.code(),
                    said,
                },
                _ => {
                    reap_later(child);
                    Started::Stuck { pid, said }
                }
            });
        }
        // 回信管道读到头：它在退（或自己关了管道还跑着 ⇒ 宽限内等不到就算卡住）。
        let (wtx, wrx) = mpsc::channel::<Option<Option<i32>>>();
        std::thread::spawn(move || {
            wtx.send(child.wait().ok().map(|s| s.code()))
                .discard(Why::PeerGone);
        });
        Ok(match wrx.recv_timeout(DRAIN_AFTER_KILL.0) {
            Ok(Some(code)) => Started::Exited { code, said },
            _ => Started::Stuck { pid, said },
        })
    }

    /// ccm 最终那一跳：POSIX 就地 exec（成功不返回）；Windows 起它、等它、交回它的退出码（由 `main` 退，模块里不退进程）。
    /// 起不来 ⇒ `Err`（调用方用自己的主语说）。stdio 照旧继承。
    /// `started(pid)`：将要跑这个程序的那个进程的 pid —— POSIX 是自己（exec 之前调），Windows 是起好的子进程（等它之前调）。
    pub fn exec_replace(self, started: &dyn Fn(u32)) -> Result<i32, ChildFail> {
        os::exec_replace(self.command(), started)
    }
}

/// 放手的那一个（[`Started::Ready`] · [`Started::Stuck`]）由一条线程等它退、收尸（结果不要）：起的那一方活着，它退了就不会留成僵尸。
/// 等的是它退出那一下本身（不是节拍、不设期限）；这条线程随它退而退。
fn reap_later(mut child: std::process::Child) {
    std::thread::spawn(move || {
        child.wait().discard(Why::Reap);
    });
}

/// [`Child::detach_until_ready`] 的回信管道里「起好了」那一行。
pub const READY_LINE: &str = "ccm-ready";

/// [`Child::detach_until_ready`] 的结局。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    /// 说了起好了。
    Ready { pid: u32 },
    /// 没说起好就退了：退出码（被信号收掉 ⇒ `None`）与它在回信管道里写过的原话。
    Exited { code: Option<i32>, said: String },
    /// 期限内既没说起好、也没退（它写过的原话照带）。
    Stuck { pid: u32, said: String },
}

impl Started {
    /// 没起好那两种的那一句（怎么没起好；它写过的原话另起一行跟在后面）；起好了 ⇒ `None`。`within` ＝ 起的那一方给的期限。
    /// 起的那一方各自把它放进自己那一句里（起不来的是什么）。
    pub fn not_up(&self, within: Deadline) -> Option<String> {
        let (head, said) = match self {
            Started::Ready { .. } => return None,
            Started::Exited {
                code: Some(c),
                said,
            } => (
                copy_text("beChild.started.exited", &[("exit", &c.to_string())]),
                said,
            ),
            Started::Exited { code: None, said } => {
                (copy_text("beChild.started.killed", &[]), said)
            }
            Started::Stuck { said, .. } => (
                copy_text(
                    "beChild.started.stuck",
                    &[(
                        "dur",
                        &copy_core::format_duration(within.shown_secs().saturating_mul(1000)),
                    )],
                ),
                said,
            ),
        };
        Some(match said.trim() {
            "" => head,
            said => format!("{head}\n{said}"),
        })
    }
}

enum Reply {
    Ready,
    Said(String),
    End,
}

/// 被 [`Child::detach_until_ready`] 起的那一方：起好了，写那一行；随后把本进程的 stdout 换成 stderr 那一份（起的那一方读完那一行
/// 就放手，之后再往那根管道写只会写错）。起的那一方已经不在了 ⇒ 不管（写错不 panic）。
pub fn say_ready() {
    say_on_reply(&format!("{READY_LINE}\n"));
    os::stdout_after_ready();
}

/// 被 [`Child::detach_until_ready`] 起的那一方：起不来，把原话写进回信管道（随后由调用方以那个码退出）。写错不管。
pub fn say_not_up(words: &str) {
    say_on_reply(&format!("{}\n", words.trim_end()));
}

fn say_on_reply(s: &str) {
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    out.write_all(s.as_bytes())
        .and_then(|()| out.flush())
        .discard(Why::Diag);
}

/// 跑着的程序文件能不能被覆盖 · 删掉：Windows 上不能（系统攥着它的映像），Unix 上能（换的是目录项，跑着的那一份照跑）。
/// 托管进程从按版本的副本跑就看它（`host/managed/bin.rs`）。
pub const RUNNING_PROGRAM_IS_LOCKED: bool = cfg!(windows);

/// [`Child::stream`] 起的那个长寿子进程：stdout 交给读的那一方，stdin 一直开着（有的程序见 stdin 关了就退），
/// 拿着它的那一方可以先关（[`Streaming::close_stdin`]）请它自己退。
/// **放手即收**：`Drop` ⇒ 杀整组（Windows：终止 Job）、收尸。没有期限 —— 它活多久由拿着它的那一方定，不是节拍。
pub struct Streaming {
    child: std::process::Child,
    group: os::Group,
    stdin: Option<std::process::ChildStdin>,
}

impl Streaming {
    /// 它的输出流（只给一次）。读到头 ＝ 它退了。
    pub fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.child.stdout.take()
    }

    /// 关掉它的 stdin（再调什么也不做）：读到 stdin 头就自己收尾的程序据此自己退，它的输出随之读到头。
    /// 之后照旧放手即杀组收尸（它已经退了时组里没人，收尸之前组号仍被它占着、不会落到别的组上）。
    pub fn close_stdin(&mut self) {
        self.stdin = None;
    }
}

// Windows 的 `Group` 里是两个内核句柄（Job · 直接子进程，后者归同一结构里的 `child`），裸指针让它不是 Send；
// 内核句柄不认线程，整个 `Streaming` 一起挪到读它的线程上用、在那边 Drop 是安全的（终端订阅就这么用）。
unsafe impl Send for Streaming {}

impl Drop for Streaming {
    fn drop(&mut self) {
        // 收尸之前它的 pid 一直占着 ⇒ 杀组不会落到别的组上（它自己先退了也一样：僵尸照样占着）。
        self.group.kill();
        self.child.wait().discard(Why::Reap); // 组已杀，收不了尸也没有更好的补救
    }
}

impl Child {
    /// 起一个长寿子进程、读它的输出流（stderr 丢掉、stdin 开着不写）；自成进程组（Windows：一个 Job）。
    /// 回来的 [`Streaming`] 一放手就杀组收尸。
    pub fn stream(self) -> Result<Streaming, ChildFail> {
        let mut cmd = self.command();
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        os::own_group(&mut cmd);
        let mut child = cmd.spawn().map_err(ChildFail::of_spawn)?;
        let group = os::Group::adopt(&child);
        let stdin = child.stdin.take();
        Ok(Streaming {
            child,
            group,
            stdin,
        })
    }
}

/// [`Child::bound`] 起的那个长寿子进程：自成进程组 · 三格标准句柄都空 · 起它的那一方没了它跟着没（Linux 父进程死亡信号）。
/// 拿着它的那一方一直在：等它退（[`Bound::exited`]，不收尸）、请它收（[`Bound::terminate`]）、收尸（[`Bound::reap`]）。
/// **放手即收**：`Drop` ⇒ 杀整组、收尸（同 [`Streaming`]）。只在 Linux 上起得来（屏那一家只在 Linux 开）。
pub struct Bound {
    child: std::process::Child,
    group: os::Group,
    /// 收过尸没有：收过之后组号可能已不归它，不再对它发信号。
    reaped: bool,
}

// 见 [`Streaming`] 那一句：Windows 的组里是内核句柄，不认线程。
unsafe impl Send for Bound {}

impl Child {
    /// 起一个跟着本进程活的长寿子进程（屏进程带着的 Xvfb · openbox · x11vnc）。起它的那条线程要活到它收掉为止：
    /// 父进程死亡信号认的是起它的那条线程。非 Linux ⇒ `Unsupported`，不起。
    pub fn bound(self) -> Result<Bound, ChildFail> {
        if !cfg!(target_os = "linux") {
            return Err(ChildFail::of_spawn(std::io::ErrorKind::Unsupported.into()));
        }
        let mut cmd = self.command();
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        os::own_group(&mut cmd);
        die_with_parent(&mut cmd);
        let child = cmd.spawn().map_err(ChildFail::of_spawn)?;
        let group = os::Group::adopt(&child);
        Ok(Bound {
            child,
            group,
            reaped: false,
        })
    }
}

impl Bound {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// 一个只等它退出（不收尸）的口：交给另一条线程阻塞调（它退了就回）；收尸仍归拿着 [`Bound`] 的那一方。
    pub fn exited(&self) -> impl FnOnce() + Send + 'static {
        let pid = self.child.id();
        move || exited_unreaped_pid(pid)
    }

    /// 请整组收尾（SIGTERM）。收过尸的不发。
    pub fn terminate(&self) {
        if !self.reaped {
            terminate_group(self.child.id());
        }
    }

    /// 整组 SIGKILL（请它收过了、宽限之后还在的那一下）。收过尸的不发。
    pub fn kill(&self) {
        if !self.reaped {
            self.group.kill();
        }
    }

    /// 收尸：等它退，交回退出码（被信号收掉 ⇒ `None`）。先 [`Bound::terminate`] 再调就是「请它收、等它收」。
    pub fn reap(&mut self) -> Option<i32> {
        let code = self.child.wait().ok().and_then(|s| s.code());
        self.reaped = true;
        code
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        if !self.reaped {
            self.group.kill();
            self.child.wait().discard(Why::Reap); // 组已杀，收不了尸也没有更好的补救
        }
    }
}

/// 起它的那一方（那条线程）没了 ⇒ 内核给它 SIGKILL（Linux `PR_SET_PDEATHSIG`）；别的平台什么都不做。
#[cfg(target_os = "linux")]
fn die_with_parent(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // 起它的那一方的 pid（fork 之前取）：设好信号之后父进程已经换了 ⇒ 父进程在 fork 与 prctl 之间没了，不起。
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: 钩子在 fork 之后、exec 之前的子进程里跑，只调异步信号安全的 `prctl` · `getppid`，不分配、不碰锁。
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            Ok(())
        })
    };
}

#[cfg(not(target_os = "linux"))]
fn die_with_parent(_cmd: &mut Command) {}

#[cfg(unix)]
fn exited_unreaped_pid(pid: u32) {
    os::exited_unreaped_pid(pid);
}

#[cfg(not(unix))]
fn exited_unreaped_pid(_pid: u32) {}

#[cfg(unix)]
fn terminate_group(pid: u32) {
    // SAFETY: 对一个还没收尸的直接子进程的组发 SIGTERM（组号仍被它占着，不会落到别的组上）。
    unsafe {
        libc::kill(-(pid as libc::pid_t), libc::SIGTERM);
    }
}

#[cfg(not(unix))]
fn terminate_group(_pid: u32) {}

enum Ev {
    Piped(
        std::io::Result<cap_core::CappedAll>,
        std::io::Result<cap_core::CappedAll>,
    ),
    GaveUp,
}

/// [`Child::run_stdout_capped`] 交回的：退出状态 · 标准输出（超了给的上限 ⇒ `OverCap`）· stderr（超了 [`STDERR_CAP`] ⇒ `OverCap`）。
/// 两路同一形：超了是哪一种「没有」写在类型上，不拿 `None` 暗指。
#[derive(Debug)]
pub struct Capped {
    pub status: std::process::ExitStatus,
    pub stdout: cap_core::CappedAll,
    pub stderr: cap_core::CappedAll,
}

/// [`Child::run`] 每一根输出管子收多少（stdout · stderr 各算）：它收的是一问一答的输出（tmux · ssh · git · 一行脚本），
/// 远到不了这么多；超了 ⇒ 这一趟回错，不交前一截当整份。
const PIPE_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024 * 1024,
    over: cap_core::Over::HardError,
};

/// [`Child::run_stdout_capped`] 的 stderr 收多少：数同 [`PIPE_CAP`]；超了 ⇒ 一个字节不收、那一路交 `OverCap`，不当这一趟失败
/// （[`Child::run`] 再照 [`PIPE_CAP`] 回错）。
const STDERR_CAP: cap_core::Cap = cap_core::Cap {
    bytes: PIPE_CAP.bytes,
    over: cap_core::Over::Reject,
};

/// 读一根管子到它关，至多 `cap`；超了 ⇒ 余下的照读掉、不存（不读完，它会卡在写上、等到期限被杀），交 `OverCap`。
fn read_capped(r: Option<impl Read>, cap: cap_core::Cap) -> std::io::Result<cap_core::CappedAll> {
    let Some(mut r) = r else {
        return Ok(cap_core::CappedAll::All(Vec::new()));
    };
    let got = cap_core::read_capped_from(&mut r, cap)?;
    if got == cap_core::CappedAll::OverCap {
        std::io::copy(&mut r, &mut std::io::sink()).discard(Why::Drain); // 只为让它写得完：读错了它照样会退
    }
    Ok(got)
}

/// 一根输出管子超了 `cap` 那一句。
fn too_big(cap: cap_core::Cap) -> std::io::Error {
    std::io::Error::other(copy_text(
        "beFs.readRegularCapped.tooBig",
        &[("cap", &cap.bytes.to_string())],
    ))
}

fn is_own(k: &OsStr) -> bool {
    k.to_str().is_some_and(|k| {
        OWN_ENVS
            .iter()
            .any(|o| crate::platform::child_env::same_name(o, k))
    })
}

fn is_internal_name(k: &str) -> bool {
    crate::platform::child_env::is_internal(k)
}

#[cfg(unix)]
mod os {
    use super::ChildFail;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    pub(super) fn own_group(cmd: &mut Command) {
        cmd.process_group(0);
    }

    /// 自成一个会话（[`super::Child::off_terminal`]）：组号 = 会话号 = 它的 pid，离开本进程的控制终端。
    /// 不同时 `process_group(0)`：std 先 `setpgid` 再跑钩子，已是组长的进程 `setsid` 会失败。
    /// fork 与 exec 之间只这一个系统调用（异步信号安全）；起的是用户的登录 shell，不是刚写进盘的程序。
    pub(super) fn own_session(cmd: &mut Command) {
        // SAFETY: 钩子在 fork 之后、exec 之前的子进程里跑，只调一次异步信号安全的 `setsid`，不分配、不碰锁。
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(())
                }
            })
        };
    }

    /// 这一组的组号（= 直接子进程的 pid，`process_group(0)` 的结果）。
    pub(super) struct Group(libc::pid_t);

    impl Group {
        pub(super) fn adopt(child: &std::process::Child) -> Group {
            Group::of_pid(child.id())
        }

        /// 放手即收整棵的那一种（一问一答那一类）。Unix 上同 [`Group::adopt`]：组本来就是整棵
        /// （逃出组的、自己 `setsid` 的不算）；收尸之后组号可能已不归它 ⇒ 那时不杀（调用方守着）。
        pub(super) fn adopt_tree(child: &std::process::Child) -> Group {
            Group::adopt(child)
        }

        /// 自成一组的那个进程（组号 = 它的 pid：`process_group(0)` 或会话首进程）。
        pub(super) fn of_pid(pid: u32) -> Group {
            Group(pid as libc::pid_t)
        }

        /// 整组 SIGKILL。只在直接子进程还没被收尸时调（组号仍被它占着，不会落到别的组上）。
        pub(super) fn kill(&self) {
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }

        /// 整组 SIGHUP（终端关了的那一下：程序自己收尾）。同 [`Group::kill`]，只在直接子进程还没被收尸时调。
        pub(super) fn hangup(&self) {
            unsafe {
                libc::kill(-self.0, libc::SIGHUP);
            }
        }
    }

    /// 等直接子进程退出但**不收尸**（`WNOWAIT`）：收尸之前它的 pid 一直占着，杀组那一下不会误伤。
    pub(super) fn exited_unreaped(child: &mut std::process::Child) {
        exited_unreaped_pid(child.id());
    }

    /// 伪终端起的那一个：按 pid 不收尸地等（它不是 `std::process::Child`）。
    pub(super) fn terminal_exited_unreaped(
        _child: &(dyn portable_pty::Child + Send + Sync),
        pid: Option<u32>,
    ) {
        if let Some(pid) = pid {
            exited_unreaped_pid(pid);
        }
    }

    /// 同 [`exited_unreaped`]，按 pid 等（伪终端起的那一个不是 `std::process::Child`）。
    pub(super) fn exited_unreaped_pid(pid: u32) {
        let pid = pid as libc::id_t;
        loop {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let r =
                unsafe { libc::waitid(libc::P_PID, pid, &mut info, libc::WEXITED | libc::WNOWAIT) };
            if r == 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                return;
            }
        }
    }

    pub(super) fn spawn_detached(cmd: &mut Command) -> std::io::Result<std::process::Child> {
        cmd.process_group(0);
        cmd.spawn()
    }

    pub(super) fn exec_replace(mut cmd: Command, started: &dyn Fn(u32)) -> Result<i32, ChildFail> {
        started(std::process::id());
        Err(ChildFail::of_spawn(cmd.exec()))
    }

    pub(super) fn no_console_window(_cmd: &mut Command) {}

    /// POSIX 上本进程的三格标准句柄就是 0 · 1 · 2，起子进程时被换成指定的那一份，不会另外跟着交下去 ⇒ 不用做。
    pub(super) fn keep_own_stdio() {}

    /// 本进程的 stdout（fd 1）换成 stderr 那一份（fd 2）：说完「起好了」之后回信管道没人读了（[`super::say_ready`]）。
    /// 被 [`super::Child::detach_until_ready`] 起的 stderr 是空设备；常驻那一形这时 stderr 已接到诊断文件，漏写进 stdout 的落在那里。
    pub(super) fn stdout_after_ready() {
        // SAFETY: dup2(2, 1)：对本进程 fd 表的一次普通系统调用，不碰别的内存；失败 ⇒ fd 1 照旧（之后写它只会写错）。
        unsafe {
            libc::dup2(2, 1);
        }
    }
}

#[cfg(windows)]
mod os {
    use super::ChildFail;
    use copy_core::{Discard, Why};
    use std::os::windows::io::{AsRawHandle, RawHandle};
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attrs: *mut core::ffi::c_void, name: *const u16) -> RawHandle;
        fn SetInformationJobObject(
            job: RawHandle,
            class: i32,
            info: *const core::ffi::c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
        // 句柄写成 `isize`：同一个函数在 `win_term.rs` 里也这么声明（两处不一致编译器报冲突）。
        fn GetStdHandle(which: u32) -> isize;
        fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
    }
    use crate::platform::win_proc::{CloseHandle, TerminateProcess};
    use platform_core::proc::CREATE_NO_WINDOW;
    /// `SetInformationJobObject` 的信息类 `JobObjectExtendedLimitInformation`。
    const EXTENDED_INFO_CLASS: i32 = 9;
    /// 标志位 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`：最后一个 Job 句柄关掉 ⇒ 系统终止 Job 里的每一个进程。
    const KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    /// 标志位 `JOB_OBJECT_LIMIT_BREAKAWAY_OK`：Job 里的进程带 `CREATE_BREAKAWAY_FROM_JOB` 起的子进程可以不进这个 Job
    /// （[`spawn_detached`] 起的那一类；别的照旧留在里面）。
    const BREAKAWAY_OK: u32 = 0x0000_0800;

    /// `JOBOBJECT_BASIC_LIMIT_INFORMATION`（字段照 winnt.h 的次序与宽度）。
    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    /// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`（`IoInfo` 是六个 u64 的 `IO_COUNTERS`）。
    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_info: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    // 64 位上 winnt.h 那份是 144 字节；对不上 ⇒ 系统按长度拒收、退成不设「关句柄即杀」，这里先在编译期拦住。
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<ExtendedLimits>() == 144);

    pub(super) fn own_group(_cmd: &mut Command) {}

    /// Windows 没有控制终端那一说：同 [`own_group`]（`run` 的 Job 照旧收整棵）。
    pub(super) fn own_session(_cmd: &mut Command) {}

    /// 一个 Job（子进程起来后放进去，它再起的默认都在里面）。两种：
    /// - [`Group::adopt`]（`run` · `stream`）：不设「关句柄即杀」—— 正常结束后留下的后台进程（如第一次起的 tmux server）
    ///   不跟着没；只在到点 / 放手时终止整个 Job。
    /// - [`Group::adopt_tree`] · [`Group::tree_of_handle`]（一问一答那一类）：设「关句柄即杀」—— 放手时直接子进程已经退了、
    ///   孙进程还在（`claude` 起的那一类）也跟着收；我们这边整个进程没了（句柄随之关）也一样。
    ///
    /// 两种都许脱离：里面的进程脱离起的（[`spawn_detached`]）不进这个 Job，到点 · 放手收 Job 时不跟着没。
    /// 放进去之前那一小段里它已经起的孙进程不在 Job 里（起子进程之后才放：`std` 与伪终端库都不给先挂起再放）。
    /// 放不进去（老系统不许嵌套 Job）⇒ 退成只杀直接子进程。
    pub(super) struct Group {
        job: Option<RawHandle>,
        /// 直接子进程的句柄（归等待线程里的那个子进程所有；只在它还没被收尸时用）。
        process: RawHandle,
    }

    impl Group {
        pub(super) fn adopt(child: &std::process::Child) -> Group {
            Group::of_handle(child.as_raw_handle(), OnClose::Leave)
        }

        pub(super) fn adopt_tree(child: &std::process::Child) -> Group {
            Group::of_handle(child.as_raw_handle(), OnClose::KillAll)
        }

        /// 同 [`Group::adopt_tree`]，按进程句柄（伪终端起的那一个不是 `std::process::Child`）。
        pub(super) fn tree_of_handle(process: RawHandle) -> Group {
            Group::of_handle(process, OnClose::KillAll)
        }

        fn of_handle(process: RawHandle, on_close: OnClose) -> Group {
            let job = unsafe { CreateJobObjectW(core::ptr::null_mut(), core::ptr::null()) };
            let job = (!job.is_null()).then_some(job).filter(|&j| {
                let ok =
                    set_limits(j, on_close) && unsafe { AssignProcessToJobObject(j, process) } != 0;
                if !ok {
                    unsafe { CloseHandle(j) };
                }
                ok
            });
            Group { job, process }
        }

        pub(super) fn kill(&self) {
            match self.job {
                Some(j) => unsafe {
                    TerminateJobObject(j, 1);
                },
                None => unsafe {
                    TerminateProcess(self.process, 1);
                },
            }
        }

        /// Windows 没有挂断信号：关伪终端那一下 ConPTY 自己通知里面；这里退成终止整组（A3-3-9 再细做）。
        pub(super) fn hangup(&self) {
            self.kill();
        }
    }

    /// Job 句柄关掉时 Job 里还活着的那些怎么办。
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum OnClose {
        /// 留着（`run` · `stream`）。
        Leave,
        /// 系统全部终止（一问一答那一类）。
        KillAll,
    }

    /// 许脱离 · （[`OnClose::KillAll`]）关句柄即杀。设不上 ⇒ `false`（调用方据此不用这个 Job、退成只杀直接子进程）。
    fn set_limits(job: RawHandle, on_close: OnClose) -> bool {
        let kill = match on_close {
            OnClose::Leave => 0,
            OnClose::KillAll => KILL_ON_JOB_CLOSE,
        };
        let info = ExtendedLimits {
            basic: BasicLimits {
                limit_flags: BREAKAWAY_OK | kill,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            SetInformationJobObject(
                job,
                EXTENDED_INFO_CLASS,
                (&info as *const ExtendedLimits).cast(),
                std::mem::size_of::<ExtendedLimits>() as u32,
            ) != 0
        }
    }

    impl Drop for Group {
        fn drop(&mut self) {
            if let Some(j) = self.job {
                unsafe { CloseHandle(j) };
            }
        }
    }

    /// Windows 上句柄占着 pid，不存在收尸前后的误伤 ⇒ 直接等它退出。
    pub(super) fn exited_unreaped(child: &mut std::process::Child) {
        child.wait().discard(Why::Reap); // 只等它退出；退出码由随后那一下 `wait` 取
    }

    /// 伪终端起的那一个：等它的进程句柄有信号（＝ 它退了），不取退出码（取在锁里）。
    pub(super) fn terminal_exited_unreaped(
        child: &(dyn portable_pty::Child + Send + Sync),
        _pid: Option<u32>,
    ) {
        if let Some(h) = child.as_raw_handle() {
            // SAFETY：句柄归 `child`，它活过这一次等待。
            let h = unsafe { std::os::windows::io::BorrowedHandle::borrow_raw(h) };
            crate::platform::win_proc::wait_exited(h);
        }
    }

    /// 脱离起：不要控制台（`DETACHED_PROCESS`：关掉起它的那个窗口不连它一起关）· 自成进程组（起它的那一方的 Ctrl+C 不传给它）·
    /// 脱离起它的那个 Job（`CREATE_BREAKAWAY_FROM_JOB`：那个 Job 被收掉时它不跟着没）。
    /// 本进程所在的 Job 不许脱离 ⇒ 系统拒（拒绝访问）⇒ 去掉脱离 Job 那一位再起一次，照实记一行：那时它留在 Job 里，Job 收掉它也没。
    pub(super) fn spawn_detached(cmd: &mut Command) -> std::io::Result<std::process::Child> {
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        const ERROR_ACCESS_DENIED: i32 = 5;
        let stay = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        cmd.creation_flags(stay | CREATE_BREAKAWAY_FROM_JOB);
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
                tracing::warn!(
                    "脱离起 {:?}：本进程所在的 Job 不许脱离，它留在这个 Job 里（Job 收掉时它跟着没）",
                    cmd.get_program()
                );
                cmd.creation_flags(stay);
                cmd.spawn()
            }
            other => other,
        }
    }

    /// 本进程自己的三格标准句柄设成不可继承（起每一个子进程之前，[`super::Child`] 造 `Command` 那一处调）。
    /// `std` 起子进程一律许继承（`bInheritHandles`）：本进程里**每一个**可继承的句柄都跟着交下去，不只交给它的那三格。
    /// `std` 自己开的句柄都不可继承（给子进程那几端只在起的那一下可继承），可继承的只剩从起本进程的那一方继承来的标准句柄。
    /// 只在脱离起之前设不够：中间那一层（`run` 起的那一个）照旧把它们当普通句柄交给下一层，下一层再脱离起时清的只是它自己那三格 ——
    /// 桌面 PowerShell `$out = … | & ccm.exe` 收输出的那根管道就这样经两层落到托管进程手里，PowerShell 读不到头。
    /// 之后照旧继承标准句柄的子进程不受影响：`Stdio::inherit` 交的是复制出来的一份。设不上（句柄是空的 · 不是内核句柄）⇒ 不管。
    pub(super) fn keep_own_stdio() {
        // `STD_INPUT_HANDLE` · `STD_OUTPUT_HANDLE` · `STD_ERROR_HANDLE`（-10 · -11 · -12 的 u32 形）。
        const STD_HANDLES: [u32; 3] = [0xFFFF_FFF6, 0xFFFF_FFF5, 0xFFFF_FFF4];
        const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
        for which in STD_HANDLES {
            let h = unsafe { GetStdHandle(which) };
            // 空 · `INVALID_HANDLE_VALUE`（全 1）⇒ 没有这一格。
            if h != 0 && h != -1 {
                unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0) };
            }
        }
    }

    /// Windows：说完「起好了」之后只剩托管进程，它此后不写 stdout（写也只会写错，经 [`super::say_on_reply`] 的那几处都不 panic）⇒ 不换。
    pub(super) fn stdout_after_ready() {}

    pub(super) fn exec_replace(mut cmd: Command, started: &dyn Fn(u32)) -> Result<i32, ChildFail> {
        let mut child = cmd.spawn().map_err(ChildFail::of_spawn)?;
        started(child.id());
        child
            .wait()
            .map(|s| s.code().unwrap_or(1))
            .map_err(ChildFail::of_spawn)
    }

    pub(super) fn no_console_window(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/platform/child_tests.rs"]
mod tests;

/// [`Child::converse`] 起的那个子进程说了什么（逐行；两条输出并成一条通道，各行带是哪一条）· 它退了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// stdout 的一行（去掉行尾）。
    Out(String),
    /// stderr 的一行（去掉行尾）。
    Err(String),
    /// 它退了：退出码（被信号杀的 ⇒ `None`）。两条输出都读到头之后才报，所以它是最后一件。
    Exited(Option<i32>),
}

/// 一问一答的子进程（官方登录那一类：打印一段、等 stdin 一行、再打印结局）：stdin 能写一行；两条输出逐行进 [`Conversation::heard`]。
/// **放手即收**：`Drop` ⇒ 它还没退就杀整组（Windows：终止 Job）。收尸在等待线程里，与杀组互斥（同 [`Child::run`]）。没有期限 —— 活多久由拿着它的那一方定。
pub struct Conversation {
    stdin: Option<Box<dyn std::io::Write + Send>>,
    /// 放手时收的那一整棵（Unix：自成一组 —— 管道那一种 `process_group(0)`、终端那一种是会话首进程，组号即 pid；
    /// Windows：设了「关句柄即杀」的 Job，见 `os::Group`）。
    group: os::Group,
    reaped: Arc<Mutex<bool>>,
    heard: Option<mpsc::Receiver<Heard>>,
    /// 一行收尾用什么：管道 ⇒ `\n`；终端 ⇒ `\r`（终端里的回车）。
    eol: &'static [u8],
}

// 同 [`Streaming`]：Windows 的 `Group` 里是内核句柄（裸指针 ⇒ 不是 Send），内核句柄不认线程，挪到别的线程上用、在那边 Drop 是安全的。
unsafe impl Send for Conversation {}

impl Conversation {
    /// 往它的 stdin 写一行（自带换行）。它已经关了 stdin / 退了 ⇒ 那一句系统报错。
    pub fn say(&mut self, line: &str) -> std::io::Result<()> {
        use std::io::Write;
        let w = self
            .stdin
            .as_mut()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        w.write_all(line.as_bytes())?;
        w.write_all(self.eol)?;
        w.flush()
    }

    /// 它说的话（只给一次：交给读它的那一方）。
    pub fn take_heard(&mut self) -> Option<mpsc::Receiver<Heard>> {
        self.heard.take()
    }
}

impl Drop for Conversation {
    fn drop(&mut self) {
        self.stdin = None;
        let r = self.reaped.lock().unwrap_or_else(|p| p.into_inner());
        // 已收尸 ⇒ 组号可能已不归它，不杀。
        if !*r {
            self.group.kill();
        }
    }
}

fn read_lines(r: impl Read, tx: mpsc::Sender<Heard>, wrap: fn(String) -> Heard) {
    use std::io::BufRead;
    for line in std::io::BufReader::new(r).lines() {
        let Ok(line) = line else { return };
        if tx.send(wrap(line)).is_err() {
            return;
        }
    }
}

impl Child {
    /// 起一个一问一答的子进程（自成进程组；stdin · stdout · stderr 三条都接上）。见 [`Conversation`]。
    pub fn converse(self) -> Result<Conversation, ChildFail> {
        let mut cmd = self.command();
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        os::own_group(&mut cmd);
        let mut child = cmd.spawn().map_err(ChildFail::of_spawn)?;
        let group = os::Group::adopt_tree(&child);
        let stdin = child.stdin.take();
        let (tx, rx) = mpsc::channel::<Heard>();
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || read_lines(out, tx, Heard::Out)));
        }
        if let Some(err) = child.stderr.take() {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || read_lines(err, tx, Heard::Err)));
        }
        let reaped = Arc::new(Mutex::new(false));
        let reaped_w = Arc::clone(&reaped);
        std::thread::spawn(move || {
            os::exited_unreaped(&mut child);
            let status = {
                let mut r = reaped_w.lock().unwrap_or_else(|p| p.into_inner());
                *r = true;
                child.wait()
            };
            // 两条输出读完再报「退了」：它最后说的那几行（`Login failed: …` 那一类）先进通道。
            //   输出管道被逃出组的进程攥着 ⇒ 读不到头、不报 —— 拿着它的那一方照旧能放手收掉（不靠这一件）。
            for r in readers {
                r.join().discard(Why::Reap); // 读线程只往通道里送行、不会 panic；join 失败没有更好的补救
            }
            // 拿着它的那一方已放手（作业收了）⇒ 「退了」那一件没人收
            tx.send(Heard::Exited(status.ok().and_then(|s| s.code())))
                .discard(Why::PeerGone);
        });
        Ok(Conversation {
            stdin: stdin.map(|w| Box::new(w) as Box<dyn std::io::Write + Send>),
            group,
            reaped,
            heard: Some(rx),
            eol: b"\n",
        })
    }
}

/// 伪终端的大小：列数放宽，长链接（几百字）不被那一家按屏宽折行。
const TERMINAL_SIZE: portable_pty::PtySize = portable_pty::PtySize {
    rows: 50,
    cols: 4000,
    pixel_width: 0,
    pixel_height: 0,
};

impl Child {
    /// 同 [`Child::converse`]，但起在一个伪终端里（stdin · stdout · stderr 都是那个终端：要终端才肯问的官方子命令，
    /// 如 `claude mcp login`）。输出逐行交成 [`Heard::Out`]，只留人看得见的字（[`plain_line`]）；[`Conversation::say`] 以回车收尾。
    /// 环境与 [`Child::run`] 同一套（自有格 · 内部格照摘）；程序照交给它的 `PATH` 找。
    pub fn converse_in_terminal(self) -> Result<Conversation, ChildFail> {
        let (master, mut child) = self.spawn_in_pty(TERMINAL_SIZE)?;
        let reader = master.try_clone_reader().map_err(pty_fail)?;
        // 写口两头共用：`say` 写话 · 读的那一侧答光标位置（见 [`read_terminal`]）。
        let writer = TerminalWriter(Arc::new(Mutex::new(
            master.take_writer().map_err(pty_fail)?,
        )));
        // Windows 上句柄占着进程，不用 pid 去等、去杀 ⇒ 只在 Unix 上取。
        #[cfg(unix)]
        let pid = child.process_id();
        // 说不出 pid（Windows：句柄）⇒ 杀不准它那一组（组号 0 会落到我们自己头上）⇒ 当场收掉、照实报起不来。
        #[cfg(unix)]
        let group = pid.filter(|&p| p > 0).map(os::Group::of_pid);
        // Windows：按它的进程句柄放进一个「关句柄即杀」的 Job（伪终端库那一把只杀直接子进程，孙进程会留下）。
        #[cfg(windows)]
        let group = child.as_raw_handle().map(os::Group::tree_of_handle);
        let Some(group) = group else {
            // 起不来已照实报；杀 / 收失败没有更好的补救
            child.kill().discard(Why::Reap);
            child.wait().discard(Why::Reap);
            return Err(pty_fail("no pid"));
        };
        let (tx, rx) = mpsc::channel::<Heard>();
        let reader = {
            let tx = tx.clone();
            let answer = writer.clone();
            std::thread::spawn(move || read_terminal(reader, tx, answer))
        };
        let reaped = Arc::new(Mutex::new(false));
        let reaped_w = Arc::clone(&reaped);
        std::thread::spawn(move || {
            let pid = child.process_id();
            let status = reap_terminal_child(&mut child, pid, &reaped_w);
            // Windows 的伪终端它退了也不给读的那一端读到头 ⇒ 先关终端；Unix 上先读完再关（关早了会丢它最后那几行）。
            #[cfg(windows)]
            drop(master);
            reader.join().discard(Why::Reap); // 读线程只往通道里送行、不会 panic；join 失败没有更好的补救
            #[cfg(unix)]
            drop(master);
            // 拿着它的那一方已放手（作业收了）⇒ 「退了」那一件没人收
            tx.send(Heard::Exited(
                status
                    .ok()
                    .map(|s| i32::try_from(s.exit_code()).unwrap_or(i32::MAX)),
            ))
            .discard(Why::PeerGone);
        });
        Ok(Conversation {
            stdin: Some(Box::new(writer)),
            group,
            reaped,
            heard: Some(rx),
            eol: b"\r",
        })
    }

    /// 托管终端那一形（`host/managed/run.rs`）：起在一个伪终端里、长寿、不读不判它说什么 —— 主端的读写原样交出去，
    /// 改尺寸 · 挂断 · 等它退经 [`Terminal`] / [`TerminalChild`]。它是那个伪终端的会话首进程（伪终端库替它 `setsid`），
    /// 组号 ＝ 它的 pid。环境同 [`Child::run`] 那一套。
    pub fn in_terminal(
        self,
        rows: u16,
        cols: u16,
    ) -> Result<(Terminal, TerminalIo, TerminalChild), ChildFail> {
        let size = portable_pty::PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let (master, mut child) = self.spawn_in_pty(size)?;
        let reader = master.try_clone_reader().map_err(pty_fail)?;
        let writer = master.take_writer().map_err(pty_fail)?;
        let pid = child.process_id();
        #[cfg(unix)]
        let group = pid.filter(|&p| p > 0).map(os::Group::of_pid);
        #[cfg(windows)]
        let group = child.as_raw_handle().map(os::Group::tree_of_handle);
        let Some(group) = group else {
            // 同上
            child.kill().discard(Why::Reap);
            child.wait().discard(Why::Reap);
            return Err(pty_fail("no pid"));
        };
        let reaped = Arc::new(Mutex::new(false));
        Ok((
            Terminal {
                master: Mutex::new(master),
                group,
                pid,
                reaped: Arc::clone(&reaped),
            },
            TerminalIo { reader, writer },
            TerminalChild { child, pid, reaped },
        ))
    }

    /// 开一对伪终端、在从端起它；交回主端与子进程（我们这边的从端已关：它退了之后主端才读得到头）。
    fn spawn_in_pty(&self, size: portable_pty::PtySize) -> Result<PtyPair, ChildFail> {
        let cmd = self.command();
        let mut b = portable_pty::CommandBuilder::new(cmd.get_program());
        b.args(cmd.get_args());
        // 环境算全再交：继承的（`inherit_only` ⇒ 不继承）叠上 `command()` 里显式设 · 摘的那几格。
        let mut env: std::collections::BTreeMap<OsString, OsString> = if self.inherit_only.is_some()
        {
            Default::default()
        } else {
            std::env::vars_os().collect()
        };
        for (k, v) in cmd.get_envs() {
            match v {
                Some(v) => env.insert(k.to_os_string(), v.to_os_string()),
                None => env.remove(k),
            };
        }
        b.env_clear();
        for (k, v) in &env {
            b.env(k, v);
        }
        if let Some(d) = cmd.get_current_dir() {
            b.cwd(d);
        }
        let pair = portable_pty::native_pty_system()
            .openpty(size)
            .map_err(pty_fail)?;
        let child = pair.slave.spawn_command(b).map_err(|e| {
            // 找不到程序那一形照 `run` 那一套报（调用方据此说「没装」）。
            let s = e.to_string();
            if s.contains("does not exist") || s.contains("No such file") || s.contains("not found")
            {
                ChildFail::of_spawn(std::io::Error::from(std::io::ErrorKind::NotFound))
            } else {
                pty_fail(e)
            }
        })?;
        drop(pair.slave);
        Ok((pair.master, child))
    }
}

/// 开好的伪终端主端，连同在从端起的那个子进程。
type PtyPair = (
    Box<dyn portable_pty::MasterPty + Send>,
    Box<dyn portable_pty::Child + Send + Sync>,
);

/// 托管终端的伪终端那一侧（[`Child::in_terminal`]）：改尺寸 · 挂断。
pub struct Terminal {
    master: Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    group: os::Group,
    pid: Option<u32>,
    reaped: Arc<Mutex<bool>>,
}

// SAFETY: Windows 那一臂的 `Group` 攥着两个内核句柄（裸指针），只读不改；用它的两样（终止 Job · 终止进程）系统许多线程同时调。
// 主端在锁里。Unix 那一臂本来就是两个整数。
unsafe impl Send for Terminal {}
unsafe impl Sync for Terminal {}

impl Terminal {
    /// 子进程的 pid（Windows 上伪终端库给得出就有）。
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// 改伪终端尺寸（里面的程序收到 SIGWINCH）。
    pub fn resize(&self, rows: u16, cols: u16) -> std::io::Result<()> {
        self.master
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .resize(portable_pty::PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// 给它那一组发 SIGHUP（终端关了）；已收尸 ⇒ 什么都不做（组号可能已不归它）。
    pub fn hangup(&self) {
        let r = self.reaped.lock().unwrap_or_else(|p| p.into_inner());
        if !*r {
            self.group.hangup();
        }
    }
}

/// 伪终端主端的读写：读 ＝ 里面的程序写出来的，写 ＝ 送进去的键。
pub struct TerminalIo {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn std::io::Write + Send>,
}

/// 等托管终端里的子进程退出。
pub struct TerminalChild {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    /// 等它退那一下按 pid 不收尸地等（只 Unix 用；Windows 上句柄占着进程）。
    pid: Option<u32>,
    reaped: Arc<Mutex<bool>>,
}

impl TerminalChild {
    /// 等它退（阻塞）：交回退出码（被信号杀的 ⇒ 伪终端库给的那个数）。
    pub fn wait(mut self) -> Option<i32> {
        reap_terminal_child(&mut self.child, self.pid, &self.reaped)
            .ok()
            .map(|s| i32::try_from(s.exit_code()).unwrap_or(i32::MAX))
    }
}

/// 等伪终端里的那个子进程退、收尸，记下「已收尸」（挂断 · 杀组那一下照它判还动不动手）。
/// 先不拿锁、不收尸地等它退（[`os::terminal_exited_unreaped`]），再在锁里收尸：杀组与收尸互斥，不会杀到复用了那个号的别人；
/// 拿着锁等就不行 —— 挂断那一下要拿同一把锁，就得等它自己退，永远等不到。
fn reap_terminal_child(
    child: &mut Box<dyn portable_pty::Child + Send + Sync>,
    pid: Option<u32>,
    reaped: &Mutex<bool>,
) -> std::io::Result<portable_pty::ExitStatus> {
    os::terminal_exited_unreaped(child.as_ref(), pid);
    let mut r = reaped.lock().unwrap_or_else(|p| p.into_inner());
    *r = true;
    child.wait()
}

fn pty_fail(e: impl std::fmt::Display) -> ChildFail {
    ChildFail::Io(std::io::Error::other(e.to_string()))
}

/// 一问一答那一种伪终端的写口（[`Child::converse_in_terminal`]）：`say` 与读的那一侧各拿一份，一把锁。
#[derive(Clone)]
struct TerminalWriter(Arc<Mutex<Box<dyn std::io::Write + Send>>>);

impl std::io::Write for TerminalWriter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).flush()
    }
}

/// 光标位置查询（DSR 6）。
const CURSOR_QUERY: &[u8] = b"\x1b[6n";
/// 答它的那一句：光标在第 1 行第 1 列（只是要个答复；这一头不画屏，不记真位置）。
const CURSOR_REPORT: &[u8] = b"\x1b[1;1R";

/// 终端那一端逐行读（按 `\n` 切），每行交 [`plain_line`] 之后的样子；读到头时没收尾的那半行也交（提示符那一类）。
/// 这一头就是它的终端：它问光标在哪（[`CURSOR_QUERY`]）⇒ 经 `answer` 答一句 —— Windows 的伪终端（ConPTY）一起来先问，
/// 不答就压着它的全部输出不放。
fn read_terminal(mut r: impl Read, tx: mpsc::Sender<Heard>, mut answer: TerminalWriter) {
    use std::io::Write;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    // 上一块的尾巴（比一句查询短一字节）：查询被两次读切开也认得出，又不会认两回。
    let mut tail: Vec<u8> = Vec::new();
    loop {
        let n = match r.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        tail.extend_from_slice(&chunk[..n]);
        let asked = tail
            .windows(CURSOR_QUERY.len())
            .filter(|w| *w == CURSOR_QUERY)
            .count();
        for _ in 0..asked {
            // 它已经退了 · 终端关了 ⇒ 没人等这一句
            answer
                .write_all(CURSOR_REPORT)
                .and_then(|()| answer.flush())
                .discard(Why::PeerGone);
        }
        tail.drain(..tail.len().saturating_sub(CURSOR_QUERY.len() - 1));
        buf.extend_from_slice(&chunk[..n]);
        while let Some(at) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=at).collect();
            if tx.send(Heard::Out(plain_line(&line[..at]))).is_err() {
                return;
            }
        }
    }
    if !buf.is_empty() {
        tx.send(Heard::Out(plain_line(&buf))).discard(Why::PeerGone); // 没收尾的那半行：拿着它的那一方已放手 ⇒ 没人收
    }
}

/// 终端输出的一行 ⇒ 人看得见的字：去掉 CSI（`ESC [ … 终字`）· OSC（`ESC ] … BEL` 或 `ESC \\`；OSC 8 超链接的目标在这里面，
/// 可见的那段字留下）· 别的两字节转义（`ESC X`，字符集选择那种再吞一个字）· 回车 · 其余控制字（制表符留下）。
pub(crate) fn plain_line(raw: &[u8]) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b == 0x1b {
            match raw.get(i + 1) {
                Some(b'[') => {
                    i += 2;
                    while i < raw.len() && !(0x40..=0x7e).contains(&raw[i]) {
                        i += 1;
                    }
                    i += 1;
                }
                Some(b']') => {
                    i += 2;
                    while i < raw.len() {
                        if raw[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if raw[i] == 0x1b && raw.get(i + 1) == Some(&b'\\') {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                Some(b'(' | b')' | b'*' | b'+') => i += 3,
                Some(_) => i += 2,
                None => i += 1,
            }
            continue;
        }
        if b < 0x20 && b != b'\t' || b == 0x7f {
            i += 1;
            continue;
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../../tests/backend/platform/child_reap_tests.rs"]
mod reap_tests;
