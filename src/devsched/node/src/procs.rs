//! 进程：每趟一个进程组，组长是节点自己的垫片（`--shim`）；收尾 · 停作业 · 连接断都整组收掉；起来先清上次残留。
//!
//! 执法只发信号、读 `/proc`，不起新进程（账号线程满了的时候起不来）。
//!
//! 一趟的样子：节点 ─fork→ 垫片（`setsid` 当组长、父进程死亡信号 SIGTERM、收养孤儿）─fork→ 作业命令
//! （同组、父进程死亡信号 SIGKILL）。节点被 SIGKILL ⇒ 垫片收到 SIGTERM ⇒ 把同组与同记号的进程一个个 SIGKILL 再退。
//! 记号就是这趟 `DEVSCHED_JOB` 的值：`setsid` 出组的（私有 tmux server 一类）照它从 `/proc/<pid>/environ` 认出来。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};

use devsched_wire::JOB_VAR;

// ════════════════ /proc ════════════════

/// `/proc/<pid>/stat` 里要用的几格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcStat {
    pub pid: i32,
    pub state: u8,
    pub ppid: i32,
    pub pgrp: i32,
    pub session: i32,
    pub threads: u64,
    /// 起来的时刻（开机以来的时钟滴答）：组号被重用时靠它认出不是同一个。
    pub start: u64,
}

/// 读一个进程的 `/proc/<pid>/stat`：怎么切只在收场核心一处（`life_core::probe::parse_stat`），这里只换成节点用的整数宽度。
pub fn stat(pid: i32) -> Option<ProcStat> {
    let s = life_core::probe::stat(u32::try_from(pid).ok()?)?;
    Some(ProcStat {
        pid,
        state: u8::try_from(s.state).unwrap_or(b'?'),
        ppid: i32::try_from(s.ppid).ok()?,
        pgrp: i32::try_from(s.pgrp).ok()?,
        session: i32::try_from(s.session).ok()?,
        threads: s.threads,
        start: s.start,
    })
}

/// `/proc` 下此刻的各进程号。
pub fn pids() -> Vec<i32> {
    let Ok(rd) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

/// 属本账号的进程（`/proc/<pid>` 的属主）。
pub fn my_pids() -> Vec<i32> {
    let uid = unsafe { libc::getuid() };
    pids()
        .into_iter()
        .filter(|p| {
            fs::metadata(format!("/proc/{p}"))
                .map(|m| m.uid() == uid)
                .unwrap_or(false)
        })
        .collect()
}

/// 这个进程的环境里有没有 `键=值` 这一项（读不了的当没有）。
pub fn environ_has(pid: i32, entry: &[u8]) -> bool {
    match fs::read(format!("/proc/{pid}/environ")) {
        Ok(b) => b.split(|c| *c == 0).any(|e| e == entry),
        Err(_) => false,
    }
}

/// 一趟的记号：`DEVSCHED_JOB=<记号>`。
pub fn tag_entry(tag: &OsStr) -> Vec<u8> {
    let mut v = format!("{JOB_VAR}=").into_bytes();
    v.extend_from_slice(tag.as_bytes());
    v
}

// ════════════════ 发信号 ════════════════

fn kill(pid: i32, sig: i32) -> bool {
    unsafe { libc::kill(pid, sig) == 0 }
}

/// 停掉一组：组号上发 SIGKILL，再把同组 · 同记号的漏网的一个个停（不停 `except`，垫片停别人时把自己留下）。
/// 返回发了信号的进程数（不算组上那一下）。
pub fn kill_group(pgid: i32, tag: Option<&OsStr>, except: i32) -> usize {
    if pgid > 1 && except != pgid {
        kill(-pgid, libc::SIGKILL);
    }
    sweep(pgid, tag, except)
}

/// 本账号名下 组号 = `pgid` 或 环境里带这个记号的进程，一个个 SIGKILL（不碰 `except` 与自己）。
pub fn sweep(pgid: i32, tag: Option<&OsStr>, except: i32) -> usize {
    let me = std::process::id() as i32;
    let entry = tag.map(tag_entry);
    let mut n = 0;
    for p in my_pids() {
        if p == me || p == except {
            continue;
        }
        let Some(st) = stat(p) else { continue };
        if st.state == b'Z' {
            continue;
        }
        let hit =
            (pgid > 1 && st.pgrp == pgid) || entry.as_deref().is_some_and(|e| environ_has(p, e));
        if hit && kill(p, libc::SIGKILL) {
            n += 1;
        }
    }
    n
}

/// 节点名下此刻的进程数与线程数：组号或会话号是这几个组之一的（漏出组又没离开会话的也算）。
pub fn count_in_groups(pgids: &[i32]) -> (u64, u64) {
    if pgids.is_empty() {
        return (0, 0);
    }
    let (mut procs, mut threads) = (0, 0);
    for p in my_pids() {
        let Some(st) = stat(p) else { continue };
        if pgids.contains(&st.pgrp) || pgids.contains(&st.session) {
            procs += 1;
            threads += st.threads.max(1);
        }
    }
    (procs, threads)
}

// ════════════════ 回收 ════════════════

/// 退出法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
}

impl Exit {
    fn from_status(st: i32) -> Exit {
        if libc::WIFSIGNALED(st) {
            Exit::Signal(libc::WTERMSIG(st))
        } else {
            Exit::Code(libc::WEXITSTATUS(st))
        }
    }
    /// 照 shell 的写法折成一个退出码（信号 ⇒ 128 ＋ 信号）。
    pub fn code(self) -> i32 {
        match self {
            Exit::Code(c) => c,
            Exit::Signal(s) => 128 + s,
        }
    }
}

/// 等一个子进程（`nohang` ⇒ 不等，没退返回 None）。
pub fn wait_pid(pid: i32, nohang: bool) -> Option<Exit> {
    let mut st = 0;
    loop {
        let r = unsafe { libc::waitpid(pid, &mut st, if nohang { libc::WNOHANG } else { 0 }) };
        if r == pid {
            return Some(Exit::from_status(st));
        }
        if r == -1 && io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return None;
    }
}

/// 收掉此刻退了的任何子进程（节点主循环用；收养来的孤儿也在这里收）。返回 (pid, 退出法, 它连它收过的子孙用掉的 CPU 毫秒)：
/// 作业的组长是垫片，它收它底下的全部，所以垫片那一份就是这一趟整组的 CPU。
pub fn reap_any() -> Vec<(i32, Exit, u64)> {
    let mut out = Vec::new();
    loop {
        let mut st = 0;
        // SAFETY: wait4 只写我们给的两份
        let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::wait4(-1, &mut st, libc::WNOHANG, &mut ru) };
        if r <= 0 {
            return out;
        }
        let ms = |t: libc::timeval| t.tv_sec as u64 * 1000 + t.tv_usec as u64 / 1000;
        out.push((r, Exit::from_status(st), ms(ru.ru_utime) + ms(ru.ru_stime)));
    }
}

/// 这几个组（组号或会话号是它们的）此刻各占多少：（常驻内存 KiB（`/proc/<pid>/statm` 的常驻页 × 页大小），线程数），同组相加。
pub fn rss_in_groups(pgids: &[i32]) -> std::collections::HashMap<i32, (u64, u64)> {
    let mut out = std::collections::HashMap::new();
    if pgids.is_empty() {
        return out;
    }
    // SAFETY: sysconf 只读
    let page_kib = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) / 1024) as u64;
    for p in my_pids() {
        let Some(st) = stat(p) else { continue };
        let Some(g) = [st.pgrp, st.session]
            .into_iter()
            .find(|g| pgids.contains(g))
        else {
            continue;
        };
        let pages = fs::read_to_string(format!("/proc/{p}/statm"))
            .ok()
            .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
            .unwrap_or(0);
        let e = out.entry(g).or_insert((0, 0));
        e.0 += pages * page_kib;
        e.1 += st.threads.max(1);
    }
    out
}

/// 让这个进程收养子孙里的孤儿（它们退了由我们回收，不留僵尸）。
pub fn become_subreaper() {
    unsafe {
        libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0);
    }
}

// ════════════════ 起一趟 ════════════════

/// 起一趟要的。
#[derive(Debug, Clone)]
pub struct JobSpec {
    pub argv: Vec<OsString>,
    /// 叠在节点自己的环境上（作业帧的 · 节点设的三类），后写的盖前写的。
    pub env: Vec<(OsString, OsString)>,
    pub cwd: PathBuf,
    pub nice: i32,
    /// 作业的 RLIMIT_NPROC 软限（账号线程数到这里内核就不给它 fork）；None ⇒ 不改。
    pub nproc_soft: Option<u64>,
    /// 这趟的记号（`DEVSCHED_JOB` 的值）。
    pub tag: OsString,
    /// 作业的 CPU 亲和收窄到这几个核（照线程额度压并行，见 par.rs）；空 ⇒ 不改。
    pub cpus: Vec<usize>,
}

/// 起进程没成。
#[derive(Debug)]
pub enum SpawnError {
    /// 资源不够（EAGAIN · ENOMEM）：节点当警报，停掉自己的全部作业。
    NoProcess(io::Error),
    Other(io::Error),
}

impl std::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpawnError::NoProcess(e) => write!(f, "无法启动进程：{e}"),
            SpawnError::Other(e) => write!(f, "启动作业失败：{e}"),
        }
    }
}

pub fn classify_spawn_error(e: io::Error) -> SpawnError {
    match e.raw_os_error() {
        Some(libc::EAGAIN) | Some(libc::ENOMEM) => SpawnError::NoProcess(e),
        _ => SpawnError::Other(e),
    }
}

/// 垫片在子进程（fork 之后、exec 之前）里做的：新会话当组长 · 父进程死亡信号 · 线程软限 · nice。
fn child_setup(
    parent: i32,
    deathsig: i32,
    nproc_soft: Option<u64>,
    nice: i32,
    new_session: bool,
) -> io::Result<()> {
    unsafe {
        if new_session && libc::setsid() == -1 {
            return Err(io::Error::last_os_error());
        }
        libc::prctl(libc::PR_SET_PDEATHSIG, deathsig as libc::c_ulong, 0, 0, 0);
        // 父进程在 fork 与 prctl 之间就没了：信号不会再来 ⇒ 自己不起
        if libc::getppid() != parent {
            libc::_exit(1);
        }
        if let Some(n) = nproc_soft {
            let mut rl = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            if libc::getrlimit(libc::RLIMIT_NPROC, &mut rl) == 0 {
                let n = n as libc::rlim_t;
                if rl.rlim_cur == libc::RLIM_INFINITY || n < rl.rlim_cur {
                    rl.rlim_cur = if rl.rlim_max != libc::RLIM_INFINITY && n > rl.rlim_max {
                        rl.rlim_max
                    } else {
                        n
                    };
                    libc::setrlimit(libc::RLIMIT_NPROC, &rl);
                }
            }
        }
        if nice != 0 {
            libc::setpriority(libc::PRIO_PROCESS, 0, nice);
        }
    }
    Ok(())
}

/// 起一趟：`shim` 是节点自己的二进制（节点里用 `/proc/self/exe`），以 `--shim -- <命令…>` 起。
/// 返回垫片的进程号，也就是这趟的组号。垫片要从活得跟节点一样久的线程里起（父进程死亡信号认的是起它的那条线程）。
pub fn spawn_job(
    shim: &Path,
    spec: &JobSpec,
    stdout: Stdio,
    stderr: Stdio,
) -> Result<i32, SpawnError> {
    let parent = std::process::id() as i32;
    let mut c = Command::new(shim);
    c.arg("--shim").arg("--").args(&spec.argv);
    // 环境只有作业帧带来的与节点设的三类（不带节点自己的环境出去）
    c.env_clear()
        .current_dir(&spec.cwd)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    for (k, v) in &spec.env {
        c.env(k, v);
    }
    c.env(JOB_VAR, &spec.tag);
    let (soft, nice) = (spec.nproc_soft, spec.nice);
    // 亲和那一份在这里备好：子进程里只调一次系统调用，不分配
    let cpus = cpu_set(&spec.cpus);
    unsafe {
        c.pre_exec(move || {
            child_setup(parent, libc::SIGTERM, soft, nice, true)?;
            if let Some(set) = &cpus {
                // 设不成照原样跑
                libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), set);
            }
            Ok(())
        });
    }
    let child = c.spawn().map_err(classify_spawn_error)?;
    // 不经 std 的 Child 等：回收统一由 wait_pid / reap_any 做
    Ok(child.id() as i32)
}

/// 几个核号拼成一份亲和；空 ⇒ None（不改）。
fn cpu_set(cpus: &[usize]) -> Option<libc::cpu_set_t> {
    if cpus.is_empty() {
        return None;
    }
    // SAFETY: cpu_set_t 全零就是空集；CPU_SET 只写这一份
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in cpus.iter().filter(|c| **c < libc::CPU_SETSIZE as usize) {
            libc::CPU_SET(c, &mut set);
        }
        Some(set)
    }
}

/// 起一个跟着节点活的常驻服务：新会话当组长、父进程死亡信号 SIGTERM、线程软限压到 `nproc_soft`（同作业）、
/// 环境只放 `env`、不带任何一趟的记号。
/// 跟垫片一样要从活得跟节点一样久的线程里起。返回进程号（也是组号）；回收归 `reap_any`。
pub fn spawn_detached(
    argv: &[OsString],
    env: &[(OsString, OsString)],
    nproc_soft: Option<u64>,
    stdout: Stdio,
    stderr: Stdio,
) -> io::Result<i32> {
    let parent = std::process::id() as i32;
    let Some((exe, args)) = argv.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "命令数组为空"));
    };
    let mut c = Command::new(exe);
    c.args(args)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    for (k, v) in env {
        c.env(k, v);
    }
    unsafe {
        c.pre_exec(move || child_setup(parent, libc::SIGTERM, nproc_soft, 0, true));
    }
    Ok(c.spawn()?.id() as i32)
}

// ════════════════ 沙箱 ════════════════

/// 作业套沙箱时挂哪几处（作业帧带 `sandbox` 时由帧循环填，都是绝对路径）。起沙箱的程序认 bubblewrap 的那套参数；
/// 叫什么由主机表 `sandbox=<能力>` 给、照作业的 PATH 找，节点不认具体是哪个。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    /// 节点的登记根：整份只读挂回（根常在家目录底下）
    pub root: PathBuf,
    /// 要遮掉的家目录（换成空的 tmpfs）；None ⇒ 不遮
    pub home: Option<PathBuf>,
    /// 可写的几份：树与树外产物目录 · 这一趟的临时目录 · `<根>/cache` · 内存盘里这个项目那一份
    pub rw: Vec<PathBuf>,
}

/// 套上沙箱的命令：整台只读 → `/dev` 整个 · 新的 `/proc` → 私有的 `/tmp` · `/dev/shm` · `/run/user/<uid>`（空 tmpfs）→
/// 家目录换成空的 → 节点 PATH 里落在家目录底下的段只读挂回 → 根只读挂回 → 可写的几份挂回（后挂的盖先挂的）。
/// 根底下不在的可写目录先建；别的不在的源不挂（挂不在的源沙箱起不来）；家目录是 `/` 或不在 ⇒ 不遮。不开网络 · pid 命名空间
/// （预热要联网；漏出组的私有 tmux server 照记号收、`/proc` 数进程照旧；作业照样能给本账号的进程发信号）。`prog` ＝ 起沙箱的那个程序。
pub fn sandbox_argv(prog: &Path, sb: &Sandbox, cwd: &Path, argv: &[OsString]) -> Vec<OsString> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // SAFETY: getuid 不会失败
    let uid = unsafe { libc::getuid() };
    let host = SandboxHost {
        path: &path,
        run_user: Some(PathBuf::from(format!("/run/user/{uid}"))),
    };
    sandbox_argv_on(prog, sb, cwd, argv, &host)
}

/// 拼沙箱命令时照的宿主那几样（[`sandbox_argv`] 照节点自己的；测试直接给）。
pub struct SandboxHost<'a> {
    /// 节点自己的 PATH（作业 PATH 的尾巴；环境作业的探针也照它找程序）
    pub path: &'a OsStr,
    /// 本账号的 `/run/user/<uid>`；不在的不遮
    pub run_user: Option<PathBuf>,
}

/// [`sandbox_argv`] 照给定的宿主那几样拼。
pub fn sandbox_argv_on(
    prog: &Path,
    sb: &Sandbox,
    cwd: &Path,
    argv: &[OsString],
    host: &SandboxHost,
) -> Vec<OsString> {
    fn add(v: &mut Vec<OsString>, a: &[&OsStr]) {
        v.extend(a.iter().map(|s| s.to_os_string()));
    }
    let s = OsStr::new;
    let mut v: Vec<OsString> = vec![prog.into()];
    add(&mut v, &[s("--ro-bind"), s("/"), s("/")]);
    add(&mut v, &[s("--dev-bind"), s("/dev"), s("/dev")]);
    add(&mut v, &[s("--proc"), s("/proc")]);
    // 宿主的 /tmp · /dev/shm · 会话目录不给作业（那里有本账号 tmux · D-Bus 的套接字，只读挂载上也连得上）
    for d in [Path::new("/tmp"), Path::new("/dev/shm")]
        .into_iter()
        .chain(host.run_user.as_deref())
        .filter(|d| d.is_dir())
    {
        add(&mut v, &[s("--tmpfs"), d.as_os_str()]);
    }
    if let Some(h) = sb
        .home
        .as_deref()
        .filter(|h| h.is_dir() && *h != Path::new("/"))
    {
        add(&mut v, &[s("--tmpfs"), h.as_os_str()]);
        for (src, dest) in home_path_dirs(h, host.path) {
            add(&mut v, &[s("--ro-bind"), src.as_os_str(), dest.as_os_str()]);
        }
    }
    if sb.root.is_dir() {
        let r = sb.root.as_os_str();
        add(&mut v, &[s("--ro-bind"), r, r]);
    }
    // 根底下的可写目录（树外产物目录头一趟）这时还不在：根整份只读挂着，作业自己建不出来 ⇒ 挂之前先建
    for p in sb
        .rw
        .iter()
        .filter(|p| !p.exists() && p.starts_with(&sb.root))
    {
        let _ = fs::create_dir_all(p);
    }
    for p in sb.rw.iter().filter(|p| p.exists()) {
        add(&mut v, &[s("--bind"), p.as_os_str(), p.as_os_str()]);
    }
    add(
        &mut v,
        &[
            s("--die-with-parent"),
            s("--chdir"),
            cwd.as_os_str(),
            s("--"),
        ],
    );
    v.extend(argv.iter().cloned());
    v
}

/// PATH 里落在家目录底下（不是家目录本身）、此刻是目录的段，与段里的链接解开后落在家目录别处的那个目录：家目录换空之后只读挂回，
/// 装在 `~/.local/bin` 一类的程序作业里照样找得到。程序还要读家目录里别处的东西的（rustup 代理 · pipx 的 venv）照样读不到。
/// 一项 ＝（挂的源：解开后的路径, 挂到哪：PATH 里写的那条）。
fn home_path_dirs(home: &Path, path: &OsStr) -> Vec<(PathBuf, PathBuf)> {
    let home_real = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let in_home = |d: &Path| {
        (d.starts_with(home) && d != home) || (d.starts_with(&home_real) && d != home_real)
    };
    // 段本身也照解开后的比：字面在家目录底下、解开是家目录 · 它的上层 · 家目录外的（`<家>/..` · 指到 `/` 的链接）不挂
    let real_in_home = |d: &Path| {
        fs::canonicalize(d)
            .ok()
            .filter(|r| r.is_dir() && r.starts_with(&home_real) && *r != home_real)
    };
    let mut out: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (seg, real) in std::env::split_paths(path)
        .filter(|d| d.is_absolute() && in_home(d))
        .filter_map(|d| real_in_home(&d).map(|r| (d, r)))
    {
        let mut add = |src: PathBuf, dest: PathBuf| {
            if !out.iter().any(|(_, d)| *d == dest) {
                out.push((src, dest));
            }
        };
        add(real.clone(), seg.clone());
        for e in fs::read_dir(&seg).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_symlink()) {
                continue;
            }
            let Some(dir) = fs::canonicalize(e.path())
                .ok()
                .and_then(|r| r.parent().map(Path::to_path_buf))
            else {
                continue;
            };
            if in_home(&dir) && !dir.starts_with(&real) {
                add(dir.clone(), dir);
            }
        }
    }
    out
}

/// 照一串 PATH 找一个能执行的程序（作业的 PATH：声明装的那份排在前头）；只认绝对目录。
pub fn find_in_path(name: &str, path: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

// ════════════════ 垫片 ════════════════

static SHIM_SIG: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_sig(sig: libc::c_int) {
    SHIM_SIG.store(sig, Ordering::SeqCst);
}

/// 垫片起命令时 fork 失败（资源不够）留的记号文件：放在这趟临时目录里，节点收尾看它报「起不了进程」。
pub fn shim_nospawn_marker(tag: &OsStr) -> PathBuf {
    Path::new(tag).with_file_name("shim-nospawn")
}

/// 命令没跑成时账号离这趟的线（垫片的 RLIMIT_NPROC 软限）不到这么多条，就算它撞了线：
/// 命令撞线到垫片看见它退出那几毫秒里，账号里别的进程起落会让账号落回线下：一份多线程的进程（rustc · 测试二进制）一走就是二十几条。
pub const ATLINE_SLACK: u64 = 32;

/// 账号离这趟的线不到 `ATLINE_SLACK` 条吗：软限临时再压低那么多，试 fork 一下（子进程立刻退、当场收），EAGAIN ⇒ 是。
/// 软限无限（这趟没设线）⇒ 不是。垫片是单线程的，直接 fork 安全。
fn near_line() -> bool {
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::getrlimit(libc::RLIMIT_NPROC, &mut rl) } != 0
        || rl.rlim_cur == libc::RLIM_INFINITY
    {
        return false;
    }
    let lowered = libc::rlimit {
        rlim_cur: rl.rlim_cur.saturating_sub(ATLINE_SLACK as libc::rlim_t),
        rlim_max: rl.rlim_max,
    };
    unsafe { libc::setrlimit(libc::RLIMIT_NPROC, &lowered) };
    let refused = fork_refused();
    unsafe { libc::setrlimit(libc::RLIMIT_NPROC, &rl) };
    refused
}

/// 试 fork 一下：fork 一个立刻退出的子进程（不 exec，子进程里只调 `_exit`）、当场收掉；起不来回 fork 的错。
/// 节点（还起不起得了进程）与垫片（撞没撞这趟的软限）都用它。
pub fn try_fork() -> io::Result<()> {
    // SAFETY: 子进程里只调异步信号安全的 `_exit`
    unsafe {
        let p = libc::fork();
        if p == 0 {
            libc::_exit(0);
        }
        if p < 0 {
            return Err(io::Error::last_os_error());
        }
        libc::waitpid(p, std::ptr::null_mut(), 0);
    }
    Ok(())
}

/// EAGAIN ⇒ 账号已到这个进程的 RLIMIT_NPROC 软限。
fn fork_refused() -> bool {
    try_fork().is_err_and(|e| e.raw_os_error() == Some(libc::EAGAIN))
}

/// 命令没跑成、账号还贴着这趟的线（`near_line`）时留的记号：节点报「线程上限」。
pub fn shim_atline_marker(tag: &OsStr) -> PathBuf {
    Path::new(tag).with_file_name("shim-atline")
}

/// `devsched-node --shim -- <命令…>`：当组长、起命令、等它；收到信号或命令退了 ⇒ 停掉同组 · 同记号的其余进程，按命令的退出法退。
pub fn run_shim(argv: &[OsString]) -> i32 {
    let me = std::process::id() as i32;
    unsafe {
        for s in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_sig as *const () as usize;
            sa.sa_flags = 0; // 不带 SA_RESTART：waitpid 被打断才看得见
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(s, &sa, std::ptr::null_mut());
        }
    }
    become_subreaper();
    let tag = std::env::var_os(JOB_VAR);
    let Some((prog, args)) = argv.split_first() else {
        eprintln!("devsched-node --shim：缺少命令");
        return 2;
    };
    let mut c = Command::new(prog);
    c.args(args);
    unsafe {
        c.pre_exec(move || child_setup(me, libc::SIGKILL, None, 0, false));
    }
    let child = match c.spawn() {
        Ok(ch) => ch.id() as i32,
        Err(e) => {
            let code = match e.raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::ENOMEM) => {
                    if let Some(t) = &tag {
                        let _ = fs::write(shim_nospawn_marker(t), e.to_string());
                    }
                    126
                }
                Some(libc::ENOENT) => 127,
                _ => 126,
            };
            eprintln!("devsched-node：无法启动 {}：{e}", prog.to_string_lossy());
            return code;
        }
    };
    let exit = loop {
        if SHIM_SIG.load(Ordering::SeqCst) != 0 {
            break None;
        }
        // 先只看谁退了、不收（WNOWAIT）：命令退了时它的僵尸还占着账号的一个名额，下面试 fork 才和它撞线那一刻一样
        let mut si: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::waitid(libc::P_ALL, 0, &mut si, libc::WEXITED | libc::WNOWAIT) };
        if r == -1 {
            if SHIM_SIG.load(Ordering::SeqCst) != 0 {
                break None;
            }
            if io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            break None;
        }
        let pid = unsafe { si.si_pid() };
        if pid != child {
            // 收养来的孤儿：当场收掉，不留僵尸
            unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
            continue;
        }
        let failed = !(si.si_code == libc::CLD_EXITED && unsafe { si.si_status() } == 0);
        // 命令没跑成：此刻（它的僵尸与它起的进程都还在）账号还贴着这趟的线 ⇒ 是内核在这趟的软限上拒了它，留记号给节点报「线程上限」
        if failed && near_line() {
            if let Some(t) = &tag {
                let _ = fs::write(shim_atline_marker(t), "命令未能运行时账号线程数已达上限");
            }
        }
        let mut st = 0;
        unsafe { libc::waitpid(child, &mut st, 0) };
        break Some(Exit::from_status(st));
    };
    // 收尾：同组 · 同记号的其余进程停掉；收养来的孤儿收掉（停到没人为止，多扫几圈防扫的时候又生出来的）
    for _ in 0..20 {
        let n = kill_group(me, tag.as_deref(), me);
        unsafe { while libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) > 0 {} }
        if n == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    match exit {
        Some(Exit::Code(c)) => c,
        Some(Exit::Signal(s)) => unsafe {
            // 照命令的死法死（默认动作是退出的那几种）；不成再退 128 ＋ 信号
            libc::signal(s, libc::SIG_DFL);
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, s);
            libc::sigprocmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
            libc::kill(me, s);
            128 + s
        },
        None => 128 + SHIM_SIG.load(Ordering::SeqCst),
    }
}

// ════════════════ 进程记录与残留 ════════════════

/// `state/jobs/<短号>`：`组号 起来的时刻 记号`，一行。
pub fn write_record(jobs_dir: &Path, short: &str, pgid: i32, tag: &OsStr) -> io::Result<()> {
    let start = stat(pgid).map(|s| s.start).unwrap_or(0);
    let mut line = format!("{pgid} {start} ").into_bytes();
    line.extend_from_slice(tag.as_bytes());
    line.push(b'\n');
    fs::write(jobs_dir.join(short), line)
}

pub fn remove_record(jobs_dir: &Path, short: &str) {
    let _ = fs::remove_file(jobs_dir.join(short));
}

/// 起来先清上次残留：记录里还活着的组（组长起来的时刻对得上才算同一个）停掉、按记号扫一遍，记录删掉。返回停了几组。
pub fn clear_residue(jobs_dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(jobs_dir) else {
        return 0;
    };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if let Ok(b) = fs::read(&p) {
            let line = b.strip_suffix(b"\n").unwrap_or(&b);
            let mut it = line.splitn(3, |c| *c == b' ');
            let pgid: i32 = it
                .next()
                .and_then(|x| std::str::from_utf8(x).ok()?.parse().ok())
                .unwrap_or(0);
            let start: u64 = it
                .next()
                .and_then(|x| std::str::from_utf8(x).ok()?.parse().ok())
                .unwrap_or(0);
            let tag = it
                .next()
                .filter(|t| !t.is_empty())
                .map(|t| OsStr::from_bytes(t).to_os_string());
            let alive = pgid > 1 && stat(pgid).is_some_and(|s| s.start == start && s.pgrp == pgid);
            let swept = if alive {
                kill_group(pgid, tag.as_deref(), 0)
            } else {
                // 组长没了、组号可能已被别人用：只按记号扫
                sweep(0, tag.as_deref(), 0)
            };
            if alive || swept > 0 {
                n += 1;
            }
        }
        let _ = fs::remove_file(&p);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::testdir::TestDir;
    use std::time::{Duration, Instant};

    fn gone(pid: i32) -> bool {
        // 僵尸也算没了（等它的父进程收）
        stat(pid).map(|s| s.state == b'Z').unwrap_or(true)
    }

    fn wait_gone(pids: &[i32]) -> bool {
        let t = Instant::now();
        while t.elapsed() < devsched_wire::WALL_CEILING {
            if pids.iter().all(|p| gone(*p)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// 一组的常驻内存是组里各进程相加：组里另起一个占着 ~40M 的，合计就多出这一截；不在名单里的组不报。
    #[test]
    fn rss_adds_up_over_the_group() {
        let (lead, bg) = spawn_group(
            // dd 读满 40M 的缓冲、往没人读的管道写时卡住：那 40M 一直常驻
            "sleep 30 & a=$!; dd if=/dev/zero bs=40M count=1 2>/dev/null | sleep 30 & b=$!; echo $a $b; wait",
            &[],
        );
        let t = Instant::now();
        let mut got = 0;
        while t.elapsed() < Duration::from_secs(10) {
            got = rss_in_groups(&[lead]).get(&lead).map_or(0, |g| g.0);
            if got > 35 * 1024 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(got > 35 * 1024, "组里合计只有 {got} KiB");
        assert!(rss_in_groups(&[i32::MAX]).is_empty());
        kill_group(lead, None, 0);
        assert!(wait_gone(&bg));
    }

    /// 起一个自成一组的 `sh -c`，印出后台那几个的进程号；返回 (组长, 后台的)。
    fn spawn_group(script: &str, env: &[(&str, &OsStr)]) -> (i32, Vec<i32>) {
        let mut c = Command::new("sh");
        c.arg("-c")
            .arg(script)
            .stdout(Stdio::piped())
            .stdin(Stdio::null());
        for (k, v) in env {
            c.env(k, v);
        }
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let mut ch = c.spawn().unwrap();
        let mut out = ch.stdout.take().unwrap();
        let mut line = Vec::new();
        let mut b = [0u8; 1];
        use std::io::Read;
        while out.read(&mut b).unwrap() == 1 && b[0] != b'\n' {
            line.push(b[0]);
        }
        let kids = String::from_utf8(line)
            .unwrap()
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let pid = ch.id() as i32;
        std::mem::forget(ch);
        (pid, kids)
    }

    #[test]
    fn stat_reads_this_process_through_the_core() {
        let me = std::process::id() as i32;
        let st = stat(me).expect("读得到自己");
        assert_eq!(st.pid, me);
        assert!(st.threads >= 1 && st.start > 0);
        assert!(stat(-1).is_none());
    }

    #[test]
    fn kill_group_takes_whole_group_and_tagged_escapee() {
        // 记号带本进程号：几棵树同时跑这份测试时，别的那份按记号停的不是这一份的进程
        let tag = OsString::from(format!("/x/t/{}/job", std::process::id()));
        // 组里一个后台 sleep，另一个 setsid 出了组、只靠记号认
        let (leader, kids) = spawn_group(
            "sleep 300 & a=$!; setsid sleep 300 & b=$!; echo $a $b; wait",
            &[(JOB_VAR, tag.as_os_str())],
        );
        assert_eq!(kids.len(), 2);
        let escaped = kids[1];
        // setsid 可能还没生效，等它离开这一组
        let t = Instant::now();
        while stat(escaped).map(|s| s.pgrp) == Some(leader)
            && t.elapsed() < devsched_wire::WALL_CEILING
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        let (procs, _) = count_in_groups(&[leader]);
        assert!(procs >= 2, "组里至少组长和一个 sleep：{procs}");
        kill_group(leader, Some(&tag), 0);
        wait_pid(leader, false);
        assert!(wait_gone(&kids), "组里的与漏出组带记号的都该停掉");
    }

    #[test]
    fn residue_from_records_is_cleared() {
        let d = TestDir::new("residue");
        let jobs = d.0.join("jobs");
        fs::create_dir_all(&jobs).unwrap();
        let tag = OsString::from(d.0.join("t/zz01/job"));
        let (leader, kids) =
            spawn_group("sleep 300 & echo $!; wait", &[(JOB_VAR, tag.as_os_str())]);
        write_record(&jobs, "zz01", leader, &tag).unwrap();
        // 一份对不上的旧记录（组长早没了）也一并删掉
        fs::write(jobs.join("old1"), "999999 1 /nowhere/job\n").unwrap();
        assert!(clear_residue(&jobs) >= 1);
        wait_pid(leader, false);
        assert!(wait_gone(&kids));
        assert_eq!(fs::read_dir(&jobs).unwrap().count(), 0);
    }

    fn strs(v: &[OsString]) -> Vec<String> {
        v.iter().map(|s| s.to_string_lossy().into_owned()).collect()
    }

    /// 测试里照的宿主事实：PATH 空、没有 `/run/user/<uid>`。
    fn bare() -> SandboxHost<'static> {
        SandboxHost {
            path: OsStr::new(""),
            run_user: None,
        }
    }

    /// 挂的先后：整台只读 → /dev · /proc → 私有 /tmp ·（在就）/dev/shm → 家目录换空 → 根只读 → 可写的几份 → 命令。
    #[test]
    fn sandbox_argv_layers_home_root_and_rw_in_order() {
        let d = TestDir::new("sbx-argv");
        let (home, root) = (d.0.join("h"), d.0.join("h/r"));
        let (tree, tmp) = (root.join("projects/p/tr"), root.join("t/ab12"));
        for p in [&tree, &tmp] {
            fs::create_dir_all(p).unwrap();
        }
        let sb = Sandbox {
            root: root.clone(),
            home: Some(home.clone()),
            rw: vec![tree.clone(), tmp.clone()],
        };
        let mut got = strs(&sandbox_argv_on(
            Path::new("/b/bwrap"),
            &sb,
            &tree,
            &["cargo".into(), "test".into()],
            &bare(),
        ));
        // /dev/shm 只在这台有时才遮；比之前先拿掉那一层
        if Path::new("/dev/shm").is_dir() {
            let at = got
                .windows(2)
                .position(|w| w[0] == "--tmpfs" && w[1] == "/dev/shm")
                .expect("有 /dev/shm 就遮掉");
            got.drain(at..at + 2);
        }
        let (h, r, t, m) = (
            home.display().to_string(),
            root.display().to_string(),
            tree.display().to_string(),
            tmp.display().to_string(),
        );
        let want: Vec<String> = [
            "/b/bwrap",
            "--ro-bind",
            "/",
            "/",
            "--dev-bind",
            "/dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--tmpfs",
            &h,
            "--ro-bind",
            &r,
            &r,
            "--bind",
            &t,
            &t,
            "--bind",
            &m,
            &m,
            "--die-with-parent",
            "--chdir",
            &t,
            "--",
            "cargo",
            "test",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(got, want);
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 那一段 `--tmpfs <p>` 在不在命令里。
    fn tmpfs_of(got: &[String], p: &str) -> bool {
        got.windows(2).any(|w| w[0] == "--tmpfs" && w[1] == p)
    }

    /// 那一段 `<how> <p> <p>` 在不在命令里。
    fn mounted(got: &[String], how: &str, p: &Path) -> bool {
        let p = p.display().to_string();
        got.windows(3)
            .any(|w| w[0] == how && w[1] == p && w[2] == p)
    }

    /// 根外不在的可写目录不建、不挂；家目录是 `/` 或不在 ⇒ 不遮。
    #[test]
    fn sandbox_skips_missing_rw_and_root_home() {
        let d = TestDir::new("sbx-skip");
        let root = d.0.join("r");
        fs::create_dir_all(&root).unwrap();
        let sb = Sandbox {
            root: root.clone(),
            home: Some(PathBuf::from("/")),
            rw: vec![d.0.join("nope")],
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &d.0,
            &["true".into()],
            &bare(),
        ));
        assert!(got.contains(&"--ro-bind".to_string()), "{got:?}");
        assert!(!tmpfs_of(&got, "/"), "{got:?}");
        assert!(!got.iter().any(|a| a.ends_with("/nope")), "{got:?}");
        assert!(!d.0.join("nope").exists(), "根外的不替它建");
        let gone = d.0.join("gone");
        let sb = Sandbox {
            home: Some(gone.clone()),
            ..sb
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &d.0,
            &["true".into()],
            &bare(),
        ));
        assert!(!tmpfs_of(&got, &gone.display().to_string()), "{got:?}");
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 根底下不在的可写目录（树外产物目录头一趟）挂之前先建、照样挂成可写。
    #[test]
    fn sandbox_creates_missing_rw_under_root_and_binds_it() {
        let d = TestDir::new("sbx-mk");
        let root = d.0.join("r");
        let target = root.join("projects/p/target-ab");
        fs::create_dir_all(root.join("projects/p")).unwrap();
        let sb = Sandbox {
            root: root.clone(),
            home: None,
            rw: vec![target.clone()],
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &root,
            &["true".into()],
            &bare(),
        ));
        assert!(target.is_dir(), "挂之前建好");
        assert!(mounted(&got, "--bind", &target), "{got:?}");
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 宿主的 /tmp 不共用（私有一份）· /dev/shm 在就遮 · 给了 /run/user/<uid> 就遮；根 · 可写的几份挂在它们之后。
    #[test]
    fn sandbox_hides_host_tmp_shm_and_user_runtime() {
        let d = TestDir::new("sbx-tmp");
        let (root, run_user) = (d.0.join("r"), d.0.join("run-user"));
        for p in [&root, &run_user] {
            fs::create_dir_all(p).unwrap();
        }
        let sb = Sandbox {
            root: root.clone(),
            home: None,
            rw: vec![],
        };
        let host = SandboxHost {
            path: OsStr::new(""),
            run_user: Some(run_user.clone()),
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &root,
            &["true".into()],
            &host,
        ));
        assert!(tmpfs_of(&got, "/tmp"), "{got:?}");
        assert!(!mounted(&got, "--bind", Path::new("/tmp")), "{got:?}");
        assert!(tmpfs_of(&got, &run_user.display().to_string()), "{got:?}");
        assert_eq!(
            tmpfs_of(&got, "/dev/shm"),
            Path::new("/dev/shm").is_dir(),
            "{got:?}"
        );
        let at = |a: &str| got.iter().position(|x| x == a).unwrap();
        let r = root.display().to_string();
        assert!(
            at(&r) > at(&run_user.display().to_string()),
            "根挂在遮之后：{got:?}"
        );
        let _ = fs::remove_dir_all(&d.0);
    }

    /// PATH 段字面上在家目录底下、解开后是家目录本身 · 它的上层 · 家目录外的（`<家>/..` · 指到 `/` 或家目录的链接）：一份都不挂，
    /// 遮掉的家目录不会经它重新露出来。
    #[test]
    fn sandbox_path_dirs_never_reexpose_home() {
        let d = TestDir::new("sbx-esc");
        let home = d.0.join("h");
        fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink("/", home.join("up")).unwrap();
        std::os::unix::fs::symlink(&home, home.join("self")).unwrap();
        let root = d.0.join("r");
        fs::create_dir_all(&root).unwrap();
        let path =
            std::env::join_paths([home.join(".."), home.join("up"), home.join("self")]).unwrap();
        let sb = Sandbox {
            root: root.clone(),
            home: Some(home.clone()),
            rw: vec![],
        };
        let host = SandboxHost {
            path: &path,
            run_user: None,
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &root,
            &["true".into()],
            &host,
        ));
        let r = root.display().to_string();
        let extra: Vec<&[String]> = got
            .windows(3)
            .filter(|w| w[0] == "--ro-bind" && w[1] != "/" && w[1] != r)
            .collect();
        assert!(extra.is_empty(), "{got:?}");
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 节点 PATH 里落在家目录底下的段只读挂回（段里链接指到家目录别处的，连它所在的目录）；家目录本身 · 家目录外 · 不在的不挂。
    #[test]
    fn sandbox_rebinds_path_dirs_under_home_read_only() {
        let d = TestDir::new("sbx-path");
        let home = d.0.join("h");
        let (bin, opt) = (home.join("bin"), home.join("opt/t/bin"));
        for p in [&bin, &opt] {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(opt.join("t"), "").unwrap();
        std::os::unix::fs::symlink(opt.join("t"), bin.join("t")).unwrap();
        let root = d.0.join("r");
        fs::create_dir_all(&root).unwrap();
        let path = std::env::join_paths([
            bin.clone(),
            home.clone(),
            PathBuf::from("/usr/bin"),
            home.join("gone"),
        ])
        .unwrap();
        let sb = Sandbox {
            root: root.clone(),
            home: Some(home.clone()),
            rw: vec![],
        };
        let host = SandboxHost {
            path: &path,
            run_user: None,
        };
        let got = strs(&sandbox_argv_on(
            Path::new("bwrap"),
            &sb,
            &root,
            &["true".into()],
            &host,
        ));
        let opt_real = fs::canonicalize(&opt).unwrap();
        assert!(mounted(&got, "--ro-bind", &bin), "{got:?}");
        assert!(mounted(&got, "--ro-bind", &opt_real), "{got:?}");
        assert!(
            !mounted(&got, "--ro-bind", &home),
            "家目录本身不挂回：{got:?}"
        );
        assert!(
            !mounted(&got, "--ro-bind", Path::new("/usr/bin")),
            "{got:?}"
        );
        assert!(!got.iter().any(|a| a.ends_with("/gone")), "{got:?}");
        // 挂在家目录换空之后、根之前
        let at = |a: &str| got.iter().position(|x| x == a).unwrap();
        let (h, b, r) = (
            home.display().to_string(),
            bin.display().to_string(),
            root.display().to_string(),
        );
        assert!(at(&h) < at(&b) && at(&b) < at(&r), "{got:?}");
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 相对目录 · 不能执行的跳过，取头一份能执行的；没有 ⇒ 没有。
    #[test]
    fn find_in_path_takes_the_first_executable() {
        use std::os::unix::fs::PermissionsExt;
        let d = TestDir::new("sbx-path");
        let (r, a, b, c) = (d.0.join("r"), d.0.join("a"), d.0.join("b"), d.0.join("c"));
        for x in [&r, &a, &b, &c] {
            fs::create_dir_all(x).unwrap();
            fs::write(x.join("bw"), "").unwrap();
        }
        // 能执行的：相对目录里那份（排最前）· b · c；a 那份不能执行
        for x in [&r, &b, &c] {
            fs::set_permissions(x.join("bw"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        // 相对写法指到同一个 r（从哪个工作目录起都一路 `..` 退到 `/`）：不往仓里放东西
        let rel = PathBuf::from("../".repeat(64)).join(r.strip_prefix("/").unwrap());
        assert!(rel.is_relative() && rel.join("bw").is_file());
        let path = std::env::join_paths([&rel, &a, &b, &c]).unwrap();
        assert_eq!(find_in_path("bw", &path), Some(b.join("bw")));
        assert_eq!(find_in_path("nothere", &path), None);
        let _ = fs::remove_dir_all(&d.0);
    }

    /// 真起 bwrap：树里写得进；根里别处写不进；遮掉的家目录里的文件读不到；宿主 /tmp 里的读不到、沙箱里写 /tmp 宿主那边没有。起不来 ⇒ 失败说判不了。
    /// 门禁的测试格本身套在 bwrap 里，开了 AppArmor 限制的台上里面再起不了 bwrap ⇒ 平时不跑，在报 bwrap 能力的台上直接起：
    /// `devsched --req need=bwrap -- cargo test -p devsched-node --lib -- --ignored sandboxed_job`。
    #[test]
    #[ignore = "要真起 bwrap，不能套在门禁的沙箱里：在报 bwrap 能力的台上带 --ignored 跑"]
    fn sandboxed_job_cannot_write_outside_or_read_home() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let bwrap = find_in_path("bwrap", &path)
            .expect("判不了：PATH 里没有 bwrap（这条只在报 bwrap 能力的台判）");
        let d = TestDir::new("sbx-real");
        let (home, root) = (d.0.join("h"), d.0.join("h/r"));
        let (tree, other) = (root.join("projects/p/tr"), root.join("projects/p/other"));
        for p in [&tree, &other] {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(home.join("secret"), "s").unwrap();
        // 宿主 /tmp 里一份（不在根与家目录底下）：沙箱里读不到；沙箱里往 /tmp 写的宿主那边没有
        let host_tmp = d.0.join("hostfile");
        fs::write(&host_tmp, "h").unwrap();
        let inside_tmp = PathBuf::from(format!("/tmp/dn-sbx-{}", std::process::id()));
        let sb = Sandbox {
            root: root.clone(),
            home: Some(home.clone()),
            rw: vec![tree.clone()],
        };
        let script = format!(
            "echo x > {t}/in && echo tree-ok; echo x > {o}/out 2>/dev/null && echo other-written; \
             cat {h}/secret 2>/dev/null && echo home-read; cat {ht} 2>/dev/null && echo tmp-read; \
             echo x > {it} 2>/dev/null; echo done",
            t = tree.display(),
            o = other.display(),
            h = home.display(),
            ht = host_tmp.display(),
            it = inside_tmp.display()
        );
        let argv = sandbox_argv(
            &bwrap,
            &sb,
            &tree,
            &["sh".into(), "-c".into(), script.into()],
        );
        let out = Command::new(&argv[0]).args(&argv[1..]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            said.contains("done"),
            "判不了：bwrap 起不来（{}）：{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            said.contains("tree-ok") && tree.join("in").exists(),
            "{said}"
        );
        assert!(
            !said.contains("other-written") && !other.join("out").exists(),
            "{said}"
        );
        assert!(!said.contains("home-read"), "{said}");
        assert!(!said.contains("tmp-read"), "宿主的 /tmp 不共用：{said}");
        assert!(!inside_tmp.exists(), "沙箱里写的 /tmp 落在私有那一份");
        assert!(home.join("secret").exists(), "沙箱外的家目录照旧");
        let _ = fs::remove_dir_all(&d.0);
    }

    #[test]
    fn spawn_error_classes() {
        assert!(matches!(
            classify_spawn_error(io::Error::from_raw_os_error(libc::EAGAIN)),
            SpawnError::NoProcess(_)
        ));
        assert!(matches!(
            classify_spawn_error(io::Error::from_raw_os_error(libc::ENOENT)),
            SpawnError::Other(_)
        ));
    }

    #[test]
    fn exit_code_folds_signal() {
        assert_eq!(Exit::Code(3).code(), 3);
        assert_eq!(Exit::Signal(9).code(), 137);
    }
}
