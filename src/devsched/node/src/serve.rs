//! 帧循环：启动参数 · 主节点与转发 · 每条连接的 hello / 作业 / 心跳 · 看门狗。
//!
//! 主节点的主线程跑事件循环，作业一律从主线程起（垫片的父进程死亡信号认的是起它的那条线程）。
//! 读连接 · 读作业输出各一条线程，经通道把事件交给主线程；作业的输出由读的那条线程直接写回连接，
//! 退出帧由主线程在两路输出都读完之后写，所以退出帧总在最后一截输出之后。

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use devsched_wire as wire;
use life_core::{single, Kind, Level, Sample, Trigger, Watch, Why};
use wire::{Frame, StopReason};

use crate::facts;
use crate::par;
use crate::procs::{self, Exit, SpawnError};
use crate::root::{self, Root, RunTmp, TmpError};
use crate::services;
use crate::usage;
use crate::watch;

/// 心跳时限默认（`--heartbeat-timeout`，秒）。
pub const DEFAULT_HEARTBEAT_TIMEOUT_S: u64 = 30;
/// 看门狗量一次的间隔（收场触发「连着两回」按它数）。
pub const WATCH_EVERY: Duration = Duration::from_secs(2);
/// 作业退了之后等它两路输出读完的时限（漏出组又清了环境的进程攥着管道时不一直等）。
const DRAIN_GRACE: Duration = Duration::from_secs(2);
use root::MIB;
/// 下档线程的栈（TLS 握手 · 解码比读帧的线程吃栈）。
const FETCH_STACK: usize = 4 << 20;

// ════════════════ 启动参数 ════════════════

/// 没给 `--on` ⇒ 一条触发都不判（缺省是策略，只住调度端那一处：它总会给合好的一份）。
pub const DEFAULT_ON: &str = "";

#[derive(Debug, Clone, PartialEq)]
pub struct Opts {
    pub root: PathBuf,
    /// 收场触发（`--on`，合好的写法；没给 ⇒ [`DEFAULT_ON`]）
    pub on: Vec<Trigger>,
    /// 测试压低的 RLIMIT_NPROC（`--nproc-limit`）：线程触发的 `nproc-<N>` 照它与真软限小的那个算
    pub nproc_cap: Option<u64>,
    /// 已经换过身（`--in-wrap`，只由换身那一下加）：环境照 `state/wrap-env` 换回来过了，守着的那一个在换身之前起过了，这里不再起
    pub in_wrap: bool,
    pub heartbeat_timeout: Duration,
    /// `--wrap <命令数组，逗号分隔>`：当上主节点时把自己起在这个前缀后面
    pub wrap: Option<Wrap>,
    /// `--own`：那台是 `trust=own` 的自家机器（查根时上级粘滞位那一条不查，守着的那一个跟着带）
    pub own: bool,
}

/// 换身重起自己要的：前缀（命令数组），与去掉 `--wrap` 的原参数。
#[derive(Debug, Clone, PartialEq)]
pub struct Wrap {
    pub prefix: Vec<String>,
    pub inner_args: Vec<String>,
}

pub const USAGE: &str = "用法：devsched-node [--own] --root <根目录> [--on <终止条件>] [--heartbeat-timeout 秒] [--nproc-limit N] [--wrap <切换身份前缀，逗号分隔>]；devsched-node [--own] --watch --root <根目录>；devsched-node --audit --root <根目录>；devsched-node [--own] --boot on|off|status --root <根目录>（`--own`：该主机为 `trust=own`；`--in-wrap` 仅由切换运行身份时自动附带）";

pub fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut root = None;
    let mut on = DEFAULT_ON.to_string();
    let mut cap = None;
    let mut in_wrap = false;
    let mut own = false;
    let mut hb = DEFAULT_HEARTBEAT_TIMEOUT_S;
    // `--wrap` 那一对先摘出来：剩下的就是在前缀后面重起自己时的参数
    let mut prefix = None;
    let mut inner_args = Vec::new();
    let mut all = args.iter();
    while let Some(a) = all.next() {
        if a == "--wrap" {
            let v = all.next().ok_or("--wrap 缺少参数值")?;
            let s: Vec<String> = v
                .split(',')
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if s.is_empty() {
                return Err("--wrap 的值为空".into());
            }
            prefix = Some(s);
        } else {
            inner_args.push(a.clone());
        }
    }
    let mut it = inner_args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} 缺少参数值"))
        };
        let num = |name: &str, v: String| {
            v.parse::<u64>()
                .map_err(|_| format!("{name} 需要非负整数：{v}"))
        };
        match a.as_str() {
            "--root" => root = Some(PathBuf::from(val("--root")?)),
            "--on" => on = val("--on")?,
            "--in-wrap" => in_wrap = true,
            "--own" => own = true,
            "--heartbeat-timeout" => hb = num("--heartbeat-timeout", val("--heartbeat-timeout")?)?,
            "--nproc-limit" => cap = Some(num("--nproc-limit", val("--nproc-limit")?)?),
            other => return Err(format!("无法识别的参数：{other}")),
        }
    }
    let root = root.ok_or("缺少 --root")?;
    if !root.is_absolute() {
        return Err(format!("--root 必须是绝对路径：{}", root.display()));
    }
    if hb == 0 {
        return Err("--heartbeat-timeout 不能为 0".into());
    }
    let on = life_core::parse(&on)
        .map(|items| life_core::merge(&[], &items))
        .map_err(|e| format!("--on 格式错误：{}", wire::on_error_words(&e)))?;
    let wrap = prefix.map(|prefix| Wrap {
        prefix,
        inner_args: inner_args.clone(),
    });
    Ok(Opts {
        root,
        on,
        nproc_cap: cap,
        in_wrap,
        heartbeat_timeout: Duration::from_secs(hb),
        wrap,
        own,
    })
}

/// 打头的 `--own` 摘下来：（那台是不是 `trust=own`，余下的参数）。
fn split_own(args: &[String]) -> (bool, &[String]) {
    match args.split_first() {
        Some((a, rest)) if a == "--own" => (true, rest),
        _ => (false, args),
    }
}

// ════════════════ 入口 ════════════════

static NODE_SIG: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_node_sig(sig: libc::c_int) {
    NODE_SIG.store(sig, Ordering::SeqCst);
}

fn install_node_signals() {
    unsafe {
        for s in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_node_sig as *const () as usize;
            sa.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(s, &sa, std::ptr::null_mut());
        }
    }
}

/// 起节点：拿到锁就当主节点，拿不到就转发。返回退出码。
pub fn run(opts: Opts) -> i32 {
    let root = Root::new(&opts.root).with_own(opts.own);
    // 换身后的那一份：前缀（如 sudo）重置过环境，照换身之前写下的那一份换回来
    if opts.in_wrap {
        if let Err(e) = restore_env(&wrap_env_file(&root)) {
            eprintln!("devsched-node：切换运行身份后无法读回环境：{e}");
        }
    }
    // 根只认本账号独占的（别人抢建的同名根不进）
    if let Err(why) = root.guard() {
        eprintln!("devsched-node：{why}：不将其用作根目录");
        return 2;
    }
    // 再认属主：根里有不是我们的东西就一份都不写（免得把配错的目录当根，到点清掉）
    let id = match root.adopt() {
        Ok(Ok(id)) => id,
        Ok(Err(why)) => {
            eprintln!("devsched-node：{why}：不将其用作根目录（根目录仅供节点使用）");
            return 2;
        }
        Err(e) => {
            eprintln!(
                "devsched-node：识别根目录 {} 失败：{e}",
                root.base().display()
            );
            return 2;
        }
    };
    if let Err(e) = root.ensure() {
        eprintln!(
            "devsched-node：创建根目录 {} 失败：{e}",
            root.base().display()
        );
        return 2;
    }
    let on = life_core::render(&opts.on);
    let _ = fs::write(root.on_file(), &on);
    let _ = fs::write(root.legacy_on_file(), &on);
    root.touch_used();
    // 根目录的共享锁随进程拿着：守着的那一个拿不到独占锁 ⇒ 有人在用、不清；它正在清 ⇒ 这里等它清完
    let in_use = match single::shared(root.base()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!(
                "devsched-node：锁定根目录 {} 失败：{e}",
                root.base().display()
            );
            return 2;
        }
    };
    if root.root_id().as_deref() != Some(id.as_str()) {
        eprintln!(
            "devsched-node：根目录 {} 刚被清理：需重新推送节点程序后再连接",
            root.base().display()
        );
        return 2;
    }
    // 守着的那一个起在换身前缀之外（跟 ssh 那一头同一份资源）：换身之后的那一份不起
    if !opts.in_wrap {
        if let Some(why) = watch::ensure_running(&root, &opts.on) {
            eprintln!("devsched-node：{why}");
        }
        // 开机那一行跟着此刻的 trust 走（台的 trust 改了，烧在那一行里的放宽跟着改）
        if let Some(why) = crate::boot::resync("crontab", root.base(), root.own()) {
            eprintln!("devsched-node：{why}");
        }
    }
    // 主节点刚退、锁还没放 · 套接字还没建好：几秒里来回试
    let mut t0 = Instant::now();
    loop {
        match single::exclusive(&root.lock_file()) {
            Ok(Some(lock)) => match &opts.wrap {
                // 换身：放掉锁、把自己起在前缀后面（它再拿锁当主节点）；转发不走这里
                Some(w) => {
                    drop(lock);
                    return run_behind_wrap(&root, w);
                }
                None => {
                    let (code, quit) = Main::new(root.clone(), opts, lock, id).serve();
                    if let Some(level) = quit.filter(|l| *l >= Level::Clear) {
                        clean_after_exit(&root, in_use, level);
                    }
                    return code;
                }
            },
            Ok(None) => match UnixStream::connect(root.socket()) {
                Ok(s) => match forward(s) {
                    Some(code) => return code,
                    // 主节点一个字节都没回就断了（正赶上它要退）：回去重新拿锁
                    None => {
                        t0 = Instant::now();
                        std::thread::sleep(Duration::from_millis(50));
                    }
                },
                Err(e) if t0.elapsed() > Duration::from_secs(10) => {
                    eprintln!(
                        "devsched-node：已有主节点，但无法连接其套接字 {}：{e}",
                        root.socket().display()
                    );
                    return 2;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            },
            Err(e) => {
                eprintln!(
                    "devsched-node：获取锁 {} 失败：{e}",
                    root.lock_file().display()
                );
                return 2;
            }
        }
    }
}

/// 触发判到 `clear` · `wipe`：主节点退了以后，放掉自己的共享锁、等别的节点进程（转发）走光再清；
/// 拿不到根的独占锁（别的版本 · 别的调度端还连着）⇒ 不清。
fn clean_after_exit(root: &Root, in_use: single::Held, level: Level) {
    drop(in_use);
    let t = Instant::now();
    let lock = loop {
        if let Some(l) = watch::hold_if_unused(root) {
            break l;
        }
        if t.elapsed() >= Duration::from_secs(5) {
            eprintln!("devsched-node：仍有其他节点进程在使用根目录，不清理");
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (pending, mut said) = watch::set_aside(root, level);
    drop(lock);
    said.extend(watch::remove_aside(pending));
    for l in said {
        eprintln!("devsched-node：{l}");
    }
}

/// 换身前写下环境的那一份（带构建：新旧两份程序各是各的）。
fn wrap_env_file(root: &Root) -> PathBuf {
    root.state().join(format!("wrap-env-{}", root::build()))
}

/// 本进程的环境整份写进 `p`（`键=值` 一项一个 NUL；0600，写临时一份再改名）。
fn save_env(p: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    let mut b = Vec::new();
    for (k, v) in std::env::vars_os() {
        b.extend_from_slice(k.as_bytes());
        b.push(b'=');
        b.extend_from_slice(v.as_bytes());
        b.push(0);
    }
    let tmp = p.with_extension(format!("tmp.{}", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(&b)?;
    drop(f);
    fs::rename(&tmp, p)
}

/// 环境换成 `p` 里写下的那一份（换身前缀重置过的去掉，写下的照设）。只在起来那一下、还没起别的线程时调。
fn restore_env(p: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let b = fs::read(p)?;
    let saved: Vec<(OsString, OsString)> = b
        .split(|c| *c == 0)
        .filter_map(|e| {
            let i = e.iter().position(|c| *c == b'=')?;
            (i > 0).then(|| {
                (
                    std::ffi::OsStr::from_bytes(&e[..i]).to_os_string(),
                    std::ffi::OsStr::from_bytes(&e[i + 1..]).to_os_string(),
                )
            })
        })
        .collect();
    for (k, _) in std::env::vars_os() {
        std::env::remove_var(k);
    }
    for (k, v) in saved {
        std::env::set_var(k, v);
    }
    Ok(())
}

/// 前缀起不来时随错误帧带回它标准错误的末尾，至多这么多字节。
const WRAP_SAID_MAX: usize = 2000;

/// 把自己起在换身前缀后面：`<前缀…> <自己> <去掉 --wrap 的原参数> --in-wrap`。标准输入直接给它，标准输出 · 标准错误经本进程原样转出；
/// 它一个字节都没往标准输出写就退了（前缀没起来）⇒ 替它发一帧 error「换身没成：`<前缀>` 退 <码>：<它标准错误的末尾>」、退 2，
/// 不退回到前缀外面跑。不然退它的退出码。
fn run_behind_wrap(root: &Root, w: &Wrap) -> i32 {
    let said = |msg: String| -> i32 {
        eprintln!("devsched-node：{msg}");
        let _ = wire::write_frame(
            &mut io::stdout().lock(),
            &Frame::Error(wire::ErrorFrame { job: None, msg }),
        );
        2
    };
    let shown = w.prefix.join(" ");
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return said(format!("切换运行身份失败：无法识别自身路径：{e}")),
    };
    if let Err(e) = save_env(&wrap_env_file(root)) {
        return said(format!("切换运行身份失败：写入环境失败：{e}"));
    }
    let mut child = match std::process::Command::new(&w.prefix[0])
        .args(&w.prefix[1..])
        .arg(exe)
        .args(&w.inner_args)
        .arg("--in-wrap")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return said(format!("切换运行身份失败：启动 `{shown}` 失败：{e}")),
    };
    let mut err = child.stderr.take().expect("piped");
    let tail = std::thread::spawn(move || {
        let mut keep: Vec<u8> = Vec::new();
        let mut buf = [0u8; 8192];
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = io::stderr().write_all(&buf[..n]);
            keep.extend_from_slice(&buf[..n]);
            if keep.len() > WRAP_SAID_MAX {
                keep.drain(..keep.len() - WRAP_SAID_MAX);
            }
        }
        keep
    });
    let mut out = child.stdout.take().expect("piped");
    let mut wrote = false;
    let mut buf = [0u8; 64 * 1024];
    let mut stdout = io::stdout();
    while let Ok(n) = out.read(&mut buf) {
        if n == 0 {
            break;
        }
        wrote = true;
        if stdout
            .write_all(&buf[..n])
            .and_then(|_| stdout.flush())
            .is_err()
        {
            break;
        }
    }
    drop(out);
    let status = child.wait();
    let keep = tail.join().unwrap_or_default();
    let code = status.as_ref().ok().and_then(|s| s.code());
    if wrote {
        return code.unwrap_or(2);
    }
    let how = match status {
        Ok(s) => match (s.code(), std::os::unix::process::ExitStatusExt::signal(&s)) {
            (Some(c), _) => format!("退出码 {c}"),
            (None, Some(sig)) => format!("被信号 {sig} 终止"),
            _ => "已退出".to_string(),
        },
        Err(e) => format!("等待其退出失败：{e}"),
    };
    said(format!(
        "切换运行身份失败：`{shown}` {how}：{}",
        String::from_utf8_lossy(&keep).trim()
    ))
}

/// 转发：标准输入 / 输出原样接到主节点的套接字上；哪一头到了结尾就收。自己不起作业。
/// 先等主节点回第一段字节（hello）才接自己的标准输入：一个字节都没等到就断了 ⇒ `None`（调用方回去重新拿锁），
/// 这时标准输入一个字节都还没读，换谁接都不丢。
fn forward(sock: UnixStream) -> Option<i32> {
    let mut from_main = sock;
    let mut out = io::stdout().lock();
    let mut buf = [0u8; 64 * 1024];
    match from_main.read(&mut buf) {
        Ok(0) | Err(_) => return None,
        Ok(n) => {
            if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
                return Some(0);
            }
        }
    }
    let Ok(mut to_main) = from_main.try_clone() else {
        return Some(2);
    };
    let up = std::thread::Builder::new().spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut to_main);
        let _ = to_main.shutdown(std::net::Shutdown::Write);
    });
    if up.is_err() {
        return Some(2);
    }
    loop {
        match from_main.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
                    break;
                }
            }
        }
    }
    Some(0)
}

// ════════════════ 主节点 ════════════════

type ConnId = u32;
type SharedW = Arc<Outbox>;

/// 一条连接攒着没写出去的字节过了这么多，读作业输出的线程就等写线程写走。
pub const SEND_QUEUE_BYTES: usize = 4 << 20;

/// 自节点起来的毫秒数（写线程记「上回写成」用）。
fn now_ms() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// 写线程与排队的几方共看的：队里攒着几个字节 · 上回写成一帧（或队从空变不空）的时刻 · 写坏了没有。
#[derive(Default)]
struct OutState {
    queued: AtomicUsize,
    since: AtomicU64,
    broken: AtomicBool,
}

/// 一条连接往外写的那一头：帧排进这条连接自己的队，由它自己的写线程写；排队的一方（主线程 · 读输出的线程）从不等写。
/// 对端不读时只这一条写线程卡着，主线程照 [`Outbox::stalled`] 认出来、关这条连接。
struct Outbox {
    tx: Mutex<Sender<Vec<u8>>>,
    st: Arc<OutState>,
}

impl Outbox {
    fn new(mut w: Box<dyn Write + Send>) -> io::Result<SharedW> {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let st = Arc::new(OutState::default());
        st.since.store(now_ms(), Ordering::SeqCst);
        let mine = st.clone();
        spawn_thread(move || {
            for b in rx {
                let ok = w.write_all(&b).and_then(|_| w.flush()).is_ok();
                mine.queued.fetch_sub(b.len(), Ordering::SeqCst);
                mine.since.store(now_ms(), Ordering::SeqCst);
                if !ok {
                    mine.broken.store(true, Ordering::SeqCst);
                    return;
                }
            }
        })?;
        Ok(Arc::new(Outbox {
            tx: Mutex::new(tx),
            st,
        }))
    }

    /// 排进队；写坏了 · 不要了 ⇒ 不排、返回 false。
    fn push(&self, f: &Frame) -> bool {
        if self.st.broken.load(Ordering::SeqCst) {
            return false;
        }
        let mut b = Vec::new();
        if wire::write_frame(&mut b, f).is_err() {
            return false;
        }
        let n = b.len();
        if self.st.queued.fetch_add(n, Ordering::SeqCst) == 0 {
            self.st.since.store(now_ms(), Ordering::SeqCst);
        }
        let sent = self.tx.lock().is_ok_and(|tx| tx.send(b).is_ok());
        if !sent {
            self.st.queued.fetch_sub(n, Ordering::SeqCst);
            self.st.broken.store(true, Ordering::SeqCst);
        }
        sent
    }

    /// 写坏了，或队里有东西却过了 `limit` 没写成一帧（对端不读）。
    fn stalled(&self, limit: Duration) -> bool {
        self.st.broken.load(Ordering::SeqCst)
            || (self.st.queued.load(Ordering::SeqCst) > 0
                && now_ms().saturating_sub(self.st.since.load(Ordering::SeqCst))
                    > limit.as_millis() as u64)
    }

    /// 队里的都写完了，或写不动了：可以整条关掉。
    fn settled(&self, limit: Duration) -> bool {
        self.st.queued.load(Ordering::SeqCst) == 0 || self.stalled(limit)
    }

    /// 不要这条连接了：之后不再排，等着排的读输出线程也不再等。
    fn abandon(&self) {
        self.st.broken.store(true, Ordering::SeqCst);
    }
}
type JobKey = (ConnId, u64);

enum Ev {
    Conn(ConnId, SharedW, Option<UnixStream>),
    Frame(ConnId, Box<Frame>),
    Bad(ConnId, String),
    Closed(ConnId),
    StreamDone(JobKey),
}

struct ConnState {
    w: SharedW,
    last: Instant,
    /// 套接字来的连接：收完它上面的作业后整条关掉（转发的那一头读到结尾就退）。
    sock: Option<UnixStream>,
    /// 调度端发过 `cancel`（不要这条连接上的作业了）：之后断开 · 心跳超时都不算断了（不记 `state/lost`）
    cancelled: bool,
    /// 这条连接上 `feed` 的那几个 fetch：号 → 交给下档线程的通道与还剩几份没送完（连接一断通道跟着断，那一份算没送完）
    feeds: HashMap<u64, (FeedTx, usize)>,
}

/// 交给下档线程的一截字节（空的一截 ＝ 这一份完了）或送的那头说的送不成。
type FeedTx = std::sync::mpsc::SyncSender<Result<Vec<u8>, String>>;
/// 节点收 feed 的通道至多攒这么多截（下档线程慢了，帧循环在塞那一截时等它取走，字节不在节点里攒）。
pub const FEED_QUEUE: usize = 8;

struct JobState {
    pgid: i32,
    /// 作业帧的项目名与树名：clean 拿它判那棵树上有没有作业在跑
    tree: (String, String),
    /// 作业帧带的变量值：clean_cache 拿它判那一项缓存有没有作业在用
    uses: Vec<String>,
    run: RunTmp,
    exit: Option<Exit>,
    exited_at: Option<Instant>,
    streams_open: u8,
    stop: Option<(StopReason, Option<Kind>)>,
    seq: u64,
    /// 跑着的时候看门判到过账号线程到了线：命令没跑成就算撞了线（它可能早撞了、等别的子进程收完才退）。
    touched_line: bool,
    /// 这趟的产物目录放的内存盘目录：收尾时再量一回（这一趟写进去的算上）
    ramdisk: Option<PathBuf>,
    /// 这趟用着的内存盘那几份（`<项目>/<名>`）：收内存盘时不删，收尾时摸成用过
    ram_names: Vec<PathBuf>,
    /// 这趟拿到的并行路数（没压 ⇒ 可用核数）：后起的那一趟算额度时按它扣还没用到的那一截
    lanes: u64,
    /// 实测：垫片收尾时整组用掉的 CPU 毫秒（收了垫片才有）· 看门时量到的整组常驻内存最大值（KiB）
    cpu_ms: Option<u64>,
    peak_kib: u64,
    /// 实测：看门时量到的整组线程数最大值
    peak_threads: u64,
}

/// 作业帧 `ramdisk.builds` 落在内存盘里的那几份（`<项目>/<头一段>`）。
fn ram_names(project: &str, rd: &wire::Ramdisk) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = rd
        .builds
        .iter()
        .filter_map(|b| Path::new(b).components().next())
        .map(|c| Path::new(project).join(c.as_os_str()))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// 命令退了、节点没停过它：算不算撞了这趟的线。垫片留了记号 ⇒ 算；跑着时到过线、命令没跑成（非 0 · 被信号打死）⇒ 算。
fn hit_line(marker: bool, touched_line: bool, exit: Option<Exit>) -> bool {
    marker || (touched_line && exit.is_some_and(|e| e.code() != 0))
}

struct Main {
    root: Root,
    opts: Opts,
    _lock: single::Held,
    /// 根的认属主号（hello 报）
    root_id: String,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    conns: HashMap<ConnId, ConnState>,
    /// 断了（读到结尾 · 心跳超时）、上面还有作业在收尾的连接：退出帧照写，写不出不管；作业收完就关。
    closing: HashMap<ConnId, ConnState>,
    jobs: HashMap<JobKey, JobState>,
    by_pid: HashMap<i32, JobKey>,
    seq: u64,
    /// 收场触发的判（`state/on-<格式>` 变了就换一份）
    watch: Watch,
    /// 那份 `state/on-<格式>` 的原文
    on_text: String,
    /// 触发判到 `exit` 及以上：停全部、退（`clear` · `wipe` 退了再清）
    quit: Option<Level>,
    alarm: bool,
    log: Option<fs::File>,
    /// 作业帧要的常驻服务（跨作业常驻；只主节点起）。
    services: services::Services,
    /// 各服务（键）的变量值：clean_cache 拿起着的那几份判缓存有没有服务在用
    service_uses: HashMap<String, Vec<String>>,
    /// 正在自己下的环境项目录名（fetch 的线程下完就去掉）
    fetching: Arc<Mutex<std::collections::HashSet<String>>>,
    /// 各内存盘目录占了多少：另起线程量、这里只读记下的数（帧循环不被量卡住）
    ram_sizes: root::RamSizes,
    /// 根与各项目占了多少：同上，另起线程量、距上回过了 10 分钟才再量
    usage: usage::UsageCache,
}

/// 往一条连接发一帧：只排队，不等写。
fn send(w: &SharedW, f: &Frame) -> bool {
    w.push(f)
}

/// 读作业输出的线程发一截：这条连接攒过 [`SEND_QUEUE_BYTES`] 就等写线程写走（写坏了 · 不要了就不等、丢掉）。
fn send_out(w: &SharedW, f: &Frame) -> bool {
    while w.st.queued.load(Ordering::SeqCst) > SEND_QUEUE_BYTES {
        if w.st.broken.load(Ordering::SeqCst) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    w.push(f)
}

fn spawn_thread(f: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(f)
        .map(|_| ())
}

/// 读一条连接的帧，交给主线程。
fn reader_thread(id: ConnId, r: impl Read + Send + 'static, tx: Sender<Ev>) -> io::Result<()> {
    spawn_thread(move || {
        let mut fr = wire::FrameReader::new(r);
        loop {
            let ev = match fr.read_frame() {
                Ok(Some(f)) => Ev::Frame(id, Box::new(f)),
                Ok(None) | Err(wire::WireError::Io(_)) => break,
                Err(e) => Ev::Bad(id, e.to_string()),
            };
            if tx.send(ev).is_err() {
                return;
            }
        }
        let _ = tx.send(Ev::Closed(id));
    })
}

/// 读作业的一路输出，一截一帧写回连接；不完整的 UTF-8 尾巴留给下一截。
fn output_thread(
    key: JobKey,
    stream: wire::Stream,
    mut r: io::PipeReader,
    w: SharedW,
    tx: Sender<Ev>,
) -> io::Result<()> {
    spawn_thread(move || {
        let mut buf = vec![0u8; 64 * 1024];
        let mut carry: Vec<u8> = Vec::new();
        loop {
            let n = match r.read(&mut buf) {
                Ok(0) | Err(_) => 0,
                Ok(n) => n,
            };
            if n == 0 {
                if !carry.is_empty() {
                    let data = String::from_utf8_lossy(&carry).into_owned();
                    send_out(
                        &w,
                        &Frame::Out(wire::Out {
                            job: key.1,
                            stream,
                            data,
                        }),
                    );
                }
                break;
            }
            carry.extend_from_slice(&buf[..n]);
            let cut = utf8_cut(&carry);
            if cut > 0 {
                let data = String::from_utf8_lossy(&carry[..cut]).into_owned();
                carry.drain(..cut);
                send_out(
                    &w,
                    &Frame::Out(wire::Out {
                        job: key.1,
                        stream,
                        data,
                    }),
                );
            }
        }
        let _ = tx.send(Ev::StreamDone(key));
    })
}

/// 到哪里为止是完整的 UTF-8（尾巴上最多 3 个字节可能是半个字）。
pub fn utf8_cut(b: &[u8]) -> usize {
    match std::str::from_utf8(b) {
        Ok(_) => b.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => b.len(), // 中间有坏字节：照替换字符写出去
    }
}

impl Main {
    fn new(root: Root, opts: Opts, lock: single::Held, root_id: String) -> Main {
        let watch = Watch::new(opts.on.clone());
        let on_text = life_core::render(&opts.on);
        let (tx, rx) = mpsc::channel();
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.log().join("node.log"))
            .ok();
        let usage = usage::UsageCache::load(&root);
        Main {
            usage,
            root,
            opts,
            watch,
            on_text,
            _lock: lock,
            root_id,
            quit: None,
            tx,
            rx,
            conns: HashMap::new(),
            closing: HashMap::new(),
            jobs: HashMap::new(),
            by_pid: HashMap::new(),
            seq: 0,
            alarm: false,
            log,
            services: services::Services::default(),
            service_uses: HashMap::new(),
            fetching: Arc::default(),
            ram_sizes: root::RamSizes::default(),
        }
    }

    fn logline(&mut self, s: &str) {
        if let Some(f) = self.log.as_mut() {
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "{t}\t{s}");
        }
    }

    /// 返回（退出码, 触发判到的 `exit` 及以上那一级）。
    fn serve(mut self) -> (i32, Option<Level>) {
        install_node_signals();
        procs::become_subreaper();
        // 起来先清上次残留
        let mine: Vec<String> = fs::read_dir(self.root.jobs_dir())
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        let groups = procs::clear_residue(&self.root.jobs_dir());
        let tmps = self.root.clear_tmp_of(&mine);
        // 上回 clean 改了名、没删完就退了的
        for t in self.root.leftover_trash() {
            root::remove_in_background(t);
        }
        // 内存盘里没有树记着的（树删了 · 手删了）
        let rams = self.root.clear_ramdisk_orphans();
        // 还记着的内存盘目录先量一回（另一条线程上），起作业时就有数可读
        for d in self.root.ramdisk_dirs() {
            self.ram_sizes.request(&d);
        }
        self.usage.request();
        self.rotate_log();
        self.logline(&format!(
            "已启动 pid {}，清理上次残留：{groups} 个进程组、{tmps} 个临时目录、内存盘中无记录的 {rams} 份",
            std::process::id()
        ));
        self.listen();
        // 第 0 条连接：本进程的标准输入 / 输出
        let Ok(w) = Outbox::new(Box::new(io::stdout())) else {
            return (2, None);
        };
        if reader_thread(0, io::stdin(), self.tx.clone()).is_err() {
            return (2, None);
        }
        self.open_conn(0, w, None);

        let mut last_watch = Instant::now();
        loop {
            match self.rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ev) => self.on_event(ev),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.reap();
            if NODE_SIG.load(Ordering::SeqCst) != 0 {
                self.logline("收到信号：停止全部作业并退出");
                // 还有作业时被收掉（logind 收会话 · pkill · 关机）也算断了（`lost` 照它计时）
                if !self.jobs.is_empty() {
                    self.root.mark_lost();
                }
                self.stop_all(StopReason::Stopped);
                break;
            }
            if self.alarm || self.quit.is_some() {
                break;
            }
            self.check_heartbeats();
            if last_watch.elapsed() >= WATCH_EVERY {
                last_watch = Instant::now();
                self.watchdog();
            }
            self.finish_ready();
            // 量完一回（起来时 · 每趟收尾）就照上限收
            for d in self.ram_sizes.take_fresh() {
                self.trim_ram(&d, None, &[]);
            }
            // 没连接也没作业就当场退：调度端读到退出帧关了输入，ssh 跟着收
            if self.conns.is_empty() && self.jobs.is_empty() && self.closing.is_empty() {
                break;
            }
        }
        self.shutdown();
        let code = if self.alarm { 3 } else { 0 };
        (code, self.quit)
    }

    /// 在 `state/n.sock` 上收后来的连接（路径超 108 字节就不收，后来的转发连接不成、自己退）。
    fn listen(&mut self) {
        let p = self.root.socket();
        if !root::unix_path_ok(&p) {
            self.logline(&format!(
                "套接字路径 {} 超过 {} 字节：不接受后续连接",
                p.display(),
                root::SUN_PATH_MAX
            ));
            return;
        }
        let _ = fs::remove_file(&p); // 拿着锁 ⇒ 留下的是上次的
        let l = match UnixListener::bind(&p) {
            Ok(l) => l,
            Err(e) => {
                self.logline(&format!("创建套接字 {} 失败：{e}", p.display()));
                return;
            }
        };
        let tx = self.tx.clone();
        let _ = spawn_thread(move || {
            let mut next: ConnId = 1;
            for s in l.incoming() {
                let Ok(s) = s else { continue };
                let Ok(r) = s.try_clone() else { continue };
                let id = next;
                next += 1;
                let Ok(closer) = s.try_clone() else { continue };
                let Ok(w) = Outbox::new(Box::new(s)) else {
                    continue;
                };
                if tx.send(Ev::Conn(id, w, Some(closer))).is_err() {
                    return;
                }
                if reader_thread(id, r, tx.clone()).is_err() {
                    let _ = tx.send(Ev::Closed(id));
                }
            }
        });
    }

    fn open_conn(&mut self, id: ConnId, w: SharedW, sock: Option<UnixStream>) {
        // 又连上了：断了的计时作废
        self.root.clear_lost();
        let hello = Frame::Hello(wire::Hello {
            proto: wire::proto().to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            root: self.root.base().to_string_lossy().into_owned(),
            heartbeat_timeout_s: self.opts.heartbeat_timeout.as_secs(),
            root_id: self.root_id.clone(),
        });
        send(&w, &hello);
        send(&w, &self.facts_frame());
        self.conns.insert(
            id,
            ConnState {
                w,
                last: Instant::now(),
                sock,
                cancelled: false,
                feeds: HashMap::new(),
            },
        );
    }

    fn facts_frame(&self) -> Frame {
        let f = facts::measure(&self.root);
        let (_, threads) = procs::count_in_groups(&self.pgids());
        let me = procs::stat(std::process::id() as i32)
            .map(|s| s.threads)
            .unwrap_or(1);
        let u = self.usage.get();
        Frame::Facts(Box::new(wire::Facts {
            ours: Some(me + threads),
            jobs: self.jobs.len() as u64,
            ramdisk_used: self.ramdisk_used(),
            ramdisk_max: self.ramdisk_max(),
            root_used: u.as_ref().map(|u| u.root / MIB),
            usage_s: u.as_ref().map(|u| u.age_s(std::time::SystemTime::now())),
            projects: self.project_use(u.as_ref()),
            ..wire_facts(&f)
        }))
    }

    /// 各内存盘目录生效上限之和（MiB），跟 `ramdisk_used` 同一组目录（量过的）：上限照 `state/ramdisk` 记着的、与配额取小；
    /// 上限还不知道的目录照它的占用算（不让它显得超了，也不让别的目录显得宽了）；一个目录的上限都不知道 ⇒ None。
    fn ramdisk_max(&self) -> Option<u64> {
        let recs = self.root.ramdisk_records();
        if recs.iter().all(|(_, m)| m.is_none()) {
            return None;
        }
        let sum = recs
            .into_iter()
            .filter_map(|(d, m)| {
                let r = self.ram_sizes.measured(&d);
                match (m, r) {
                    (Some(m), Some(r)) => Some(r.limit(m.saturating_mul(MIB)) / MIB),
                    // 还没量过的目录 `ramdisk_used` 不算它，这里也不算
                    (_, None) => None,
                    (None, Some(r)) => Some(r.total / MIB),
                }
            })
            .sum();
        Some(sum)
    }

    /// 各项目：盘上（上回量的根与各项目）与各内存盘目录里的（上回量的每一份按项目加）。
    fn project_use(&self, u: Option<&usage::Usage>) -> Vec<wire::ProjectUse> {
        let mut m: std::collections::BTreeMap<String, wire::ProjectUse> = Default::default();
        for (p, b) in u.map(|u| u.projects.iter()).into_iter().flatten() {
            let e = m.entry(p.clone()).or_default();
            e.name = p.clone();
            e.disk_used = Some(b / MIB);
        }
        for d in self.root.ramdisk_dirs() {
            let Some(r) = self.ram_sizes.measured(&d) else {
                continue;
            };
            for c in &r.copies {
                let Some(p) = c.rel.components().next() else {
                    continue;
                };
                let p = p.as_os_str().to_string_lossy().into_owned();
                let e = m.entry(p.clone()).or_default();
                e.name = p;
                e.ramdisk_used = Some(e.ramdisk_used.unwrap_or(0) + c.bytes);
            }
        }
        m.into_values()
            .map(|mut e| {
                e.ramdisk_used = e.ramdisk_used.map(|b| b / MIB);
                e
            })
            .collect()
    }

    /// 收一个内存盘目录：上限（MiB）是 `max`，没给照 `state/ramdisk` 记着的，都没有 ⇒ 不收；
    /// 在跑的作业用着的那几份与 `extra` 不删。删了的一份记一行。
    fn trim_ram(&mut self, dir: &Path, max: Option<u64>, extra: &[PathBuf]) {
        let recorded = || {
            self.root
                .ramdisk_records()
                .into_iter()
                .find(|(d, _)| d == dir)
                .and_then(|(_, m)| m)
        };
        let Some(max) = max.or_else(recorded) else {
            return;
        };
        let busy: Vec<PathBuf> = self
            .jobs
            .values()
            .filter(|j| j.ramdisk.as_deref() == Some(dir))
            .flat_map(|j| j.ram_names.iter().cloned())
            .chain(extra.iter().cloned())
            .collect();
        let in_use = |p: &Path| busy.iter().any(|b| b == p);
        let mut seq = self.seq;
        let t = self
            .root
            .trim_ramdisk(dir, max, &self.ram_sizes, &in_use, &mut seq);
        self.seq = seq;
        let Some(t) = t else {
            return;
        };
        let g = |b: u64| b as f64 / (1024.0 * 1024.0 * 1024.0);
        for (rel, bytes) in &t.dropped {
            self.logline(&format!(
                "内存盘 {} 超出上限：已删除 {}（{:.1}G，最久未使用）",
                dir.display(),
                rel.display(),
                g(*bytes)
            ));
        }
        if t.left > t.limit {
            self.logline(&format!(
                "内存盘 {} 合计 {:.1}G，仍超出上限 {:.1}G：其余均在使用中",
                dir.display(),
                g(t.left),
                g(t.limit)
            ));
        }
    }

    /// 记着的各内存盘目录上一回量出的合计（MiB）；一个都还没量完过 ⇒ None。
    fn ramdisk_used(&self) -> Option<u64> {
        self.root
            .ramdisk_dirs()
            .iter()
            .filter_map(|d| self.ram_sizes.mib(d))
            .reduce(|a, b| a + b)
    }

    /// 这趟要的服务此刻没起着 ⇒ 起一份（撞停线停掉之后下一趟就再起）；返回起着的那几份的套接字变量与路径。
    /// 起不来 ⇒ 记一行（只头一回），照常接活。
    /// 带它的作业要的服务都起着（起不来的照给只给自己的套接字路径）；那条路径都给不出（过 108 字节）⇒ `Err(为什么)`，这一趟拒。
    fn ensure_services(
        &mut self,
        want: &[wire::Service],
    ) -> Result<Vec<(String, PathBuf)>, String> {
        let mut socks = Vec::new();
        for s in want {
            if !self.services.running.contains_key(&s.key) {
                // 没写线程触发 ⇒ 不压（软限只往低里设）
                let line = self.thread_line(&self.sample()).unwrap_or(u64::MAX);
                match services::start(&self.root, s, line) {
                    Ok(r) => {
                        self.logline(&format!(
                            "已启动服务 {} pid {}{}",
                            s.key,
                            r.pid,
                            r.sock
                                .as_ref()
                                .map(|(v, p)| format!(" · {v}={}", p.display()))
                                .unwrap_or_default()
                        ));
                        self.services.failing.remove(&s.key);
                        self.services.running.insert(s.key.clone(), r);
                        self.service_uses
                            .insert(s.key.clone(), s.env.values().cloned().collect());
                    }
                    Err(e) => {
                        if self.services.failing.insert(s.key.clone()) {
                            self.logline(&format!(
                                "服务 {} 启动失败：{e}（套接字变量仍设为节点专用路径，继续接受作业）",
                                s.key
                            ));
                        }
                        // 客户端连不到服务会在这条套接字上自己起一份，不退回人人连得上的回环 TCP 端口
                        match services::sock_for(&self.root, s) {
                            Some(p) => socks.push(p),
                            None if s.sock.is_some() => {
                                return Err(format!(
                                    "服务 {} 启动失败，且无法分配套接字路径：{e}",
                                    s.key
                                ))
                            }
                            None => {}
                        }
                        continue;
                    }
                }
            }
            if let Some(p) = self.services.running[&s.key].sock.clone() {
                socks.push(p);
            }
        }
        Ok(socks)
    }

    /// 节点名下的组：各趟作业，加各服务那一组（它们起的子进程也是我们的）。
    fn pgids(&self) -> Vec<i32> {
        self.jobs
            .values()
            .map(|j| j.pgid)
            .chain(self.services.pids())
            .collect()
    }

    fn conn_send(&self, id: ConnId, f: &Frame) {
        if let Some(c) = self.conns.get(&id) {
            send(&c.w, f);
        }
    }

    fn error(&self, id: ConnId, job: Option<u64>, msg: String) {
        self.conn_send(id, &Frame::Error(wire::ErrorFrame { job, msg }));
    }

    fn on_event(&mut self, ev: Ev) {
        match ev {
            Ev::Conn(id, w, sock) => self.open_conn(id, w, sock),
            Ev::Frame(id, f) => {
                // 断了的连接（心跳超时 · 关着收尾的）上后来的帧不收：作业不起、输出没处去
                let Some(c) = self.conns.get_mut(&id) else {
                    return;
                };
                c.last = Instant::now();
                self.on_frame(id, *f);
            }
            Ev::Bad(id, why) => self.error(id, None, why),
            Ev::Closed(id) => self.close_conn(id, "连接已断开", false),
            Ev::StreamDone(key) => {
                if let Some(j) = self.jobs.get_mut(&key) {
                    j.streams_open = j.streams_open.saturating_sub(1);
                }
            }
        }
    }

    fn on_frame(&mut self, id: ConnId, f: Frame) {
        match f {
            Frame::Beat => {
                let ff = self.facts_frame();
                self.conn_send(id, &ff);
            }
            Frame::Job(j) => {
                // 有活来了：断了的计时作废（别的连接断过、这一条照常交活）
                self.root.clear_lost();
                self.start_job(id, *j)
            }
            Frame::Cancel => self.cancel_conn(id),
            Frame::Stop(s) => {
                if self.jobs.contains_key(&(id, s.job)) {
                    self.stop_job((id, s.job), StopReason::Stopped, None);
                } else {
                    self.error(id, Some(s.job), "无此作业".into());
                }
            }
            Frame::Clean(c) => self.clean(id, c),
            Frame::CleanCache(c) => self.clean_cache(id, &c.name),
            Frame::Fetch(f) => self.fetch(id, f),
            Frame::Feed(f) => self.feed(id, f),
            Frame::Error(e) => self.logline(&format!("连接 {id} 报告错误：{}", e.msg)),
            other => self.error(id, None, format!("节点不接受 {} 帧", other.name())),
        }
    }

    fn clean(&mut self, id: ConnId, c: wire::Clean) {
        let dir = match self.root.job_cwd(&c.project, &c.tree, "") {
            Ok(d) => d,
            Err(e) => return self.error(id, None, e),
        };
        let busy = self
            .jobs
            .values()
            .any(|j| j.tree.0 == c.project && j.tree.1 == c.tree);
        if busy {
            return self.error(
                id,
                None,
                format!("{}/{} 有作业正在运行，不删除", c.project, c.tree),
            );
        }
        self.move_aside(id, &dir);
        // 它在内存盘里的那份一起删
        for copy in self.root.ramdisk_copies(&c.project, &c.tree) {
            self.seq += 1;
            self.root.drop_ramdisk_copy(&copy, self.seq);
        }
    }

    /// 自己下一项的档进 `<根>/env/<dir>/`：另起一条线程跑（帧循环不停、心跳照回），完了在这条连接上回 fetched。
    /// `dir` 不是环境项名（`Root::env_item` 判）⇒ 当场回原因。
    fn fetch(&mut self, id: ConnId, f: wire::Fetch) {
        let reply = |error: String| {
            Frame::Fetched(wire::Fetched {
                id: f.id,
                error: Some(error),
            })
        };
        let dir = match self.root.env_item(&f.dir) {
            Ok(d) => d,
            Err(e) => return self.conn_send(id, &reply(e)),
        };
        let Some(w) = self.conns.get(&id).map(|c| c.w.clone()) else {
            return;
        };
        // 同一个目录同一时刻只一条线程在下（上一条连接断了、它的那条还没下完时，新来的不跟它抢）
        if !self
            .fetching
            .lock()
            .map(|mut s| s.insert(f.dir.clone()))
            .unwrap_or(false)
        {
            return self.conn_send(
                id,
                &reply(format!("环境项 {} 正在下载，本次不重复下载", f.dir)),
            );
        }
        let (fid, name, archives) = (f.id, f.dir.clone(), f.archives.clone());
        let fetching = self.fetching.clone();
        // feed ⇒ 字节由调度端经这条连接送来：通道交给下档线程，feed 帧往里塞；核 · 解 · 换前缀同自己下的那一路
        let fed = if f.feed {
            let (tx, rx) = std::sync::mpsc::sync_channel(FEED_QUEUE);
            if let Some(c) = self.conns.get_mut(&id) {
                c.feeds.insert(f.id, (tx, f.archives.len()));
            }
            Some(rx)
        } else {
            None
        };
        let spawned = std::thread::Builder::new()
            .stack_size(FETCH_STACK)
            .spawn(move || {
                let error = match &fed {
                    Some(rx) => devsched_fetch::fetch_into_with(&archives, &dir, |_| {
                        Ok(Box::new(devsched_fetch::Fed::new(rx)))
                    }),
                    None => devsched_fetch::fetch_into(&archives, &dir),
                }
                .err();
                if let Ok(mut s) = fetching.lock() {
                    s.remove(&name);
                }
                send(&w, &Frame::Fetched(wire::Fetched { id: fid, error }));
            });
        if let Err(e) = spawned {
            if let Ok(mut s) = self.fetching.lock() {
                s.remove(&f.dir);
            }
            if let Some(c) = self.conns.get_mut(&id) {
                c.feeds.remove(&f.id);
            }
            self.conn_send(id, &reply(format!("无法启动下载线程：{e}")));
        }
    }

    /// 调度端送来 `feed` 的那个 fetch 的一截：交给它的下档线程；送完最后一份 · 那头送不成 · 线程已经不收了 ⇒ 不再记它。
    /// 不认得的号（没有 · 已经收完）照丢：下档线程那边早回过 fetched。
    fn feed(&mut self, id: ConnId, f: wire::Feed) {
        let Some(c) = self.conns.get_mut(&id) else {
            return;
        };
        let Some((tx, left)) = c.feeds.get_mut(&f.id) else {
            return;
        };
        let mut msgs = Vec::new();
        match wire::b64_decode(&f.data) {
            Some(b) if !b.is_empty() => msgs.push(Ok(b)),
            Some(_) => {}
            None => msgs.push(Err("feed 帧的 data 字段不是 base64".to_string())),
        }
        match f.end.as_deref() {
            None => {}
            Some("") => msgs.push(Ok(Vec::new())),
            Some(why) => msgs.push(Err(why.to_string())),
        }
        let mut drop_it = false;
        for m in msgs {
            let (end, err) = (matches!(&m, Ok(b) if b.is_empty()), m.is_err());
            if tx.send(m).is_err() || err {
                drop_it = true;
                break;
            }
            if end {
                *left = left.saturating_sub(1);
                drop_it = *left == 0;
            }
        }
        if drop_it {
            c.feeds.remove(&f.id);
        }
    }

    /// 删一项缓存：有在跑的作业或起着的服务，它的变量值是这个目录或在它底下 ⇒ 不删、回错误。
    fn clean_cache(&mut self, id: ConnId, name: &str) {
        let dir = match self.root.cache_item(name) {
            Ok(d) => d,
            Err(e) => return self.error(id, None, e),
        };
        let d = dir.to_string_lossy().into_owned();
        let under = |v: &String| v == &d || v.starts_with(&format!("{d}/"));
        let by_job = self.jobs.values().any(|j| j.uses.iter().any(under));
        let by_service = self
            .services
            .running
            .keys()
            .filter_map(|k| self.service_uses.get(k))
            .any(|u| u.iter().any(under));
        if by_job || by_service {
            return self.error(id, None, format!("缓存 {name} 仍有作业或服务在用，不删除"));
        }
        self.move_aside(id, &dir);
    }

    /// 当场只改名进 `.del-*`（同一盘，瞬时）、另起线程删：删一大份不停住帧循环（别的连接的心跳照收）。
    fn move_aside(&mut self, id: ConnId, dir: &Path) {
        self.seq += 1;
        let trash = self.root.trash_for(dir, self.seq);
        match fs::rename(dir, &trash) {
            Ok(()) => root::remove_in_background(trash),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => self.error(id, None, format!("删除 {} 失败：{e}", dir.display())),
        }
    }

    /// 不起进程就收尾的一趟（拒掉的）。
    fn refuse(&self, id: ConnId, job: u64, stop: StopReason) {
        self.refuse_by(id, job, stop, None)
    }

    fn refuse_by(&self, id: ConnId, job: u64, stop: StopReason, breach: Option<Kind>) {
        self.conn_send(
            id,
            &Frame::Exit(wire::Exit {
                job,
                code: None,
                stop,
                breach,
                cpu_ms: None,
                mem_mib: None,
                threads: None,
            }),
        );
    }

    /// 此刻喂收场触发的样本（闲多久不在主节点判）。
    fn sample(&self) -> Sample {
        let f = facts::measure(&self.root);
        self.sample_of(&f)
    }

    fn sample_of(&self, f: &facts::Facts) -> Sample {
        let (ours, _) = procs::count_in_groups(&self.pgids());
        let nproc = match (f.nproc_limit, self.opts.nproc_cap) {
            (Some(r), Some(c)) => Some(r.min(c)),
            (r, None) => r,
            (None, c) => c,
        };
        Sample {
            idle: None,
            lost: None,
            threads: f.account_threads,
            nproc,
            // 连节点自己
            procs: Some(ours + 1),
            mem_mib: f.mem_available.map(|b| b / MIB),
            psi: f.mem_pressure,
            disk_mib: f.disk_free.map(|b| b / MIB),
            io: f.io_pressure,
        }
    }

    /// 作业与服务的线程软限：线程触发里 `refuse` 那几条最低的那条线（内核在拒新的那条线上挡 fork，用户的 shell 不受它管）；
    /// 没写 ⇒ 不压。
    fn thread_line(&self, s: &Sample) -> Option<u64> {
        self.watch
            .triggers()
            .iter()
            .filter(|t| t.kind == Kind::Threads && t.level == Level::Refuse)
            .map(|t| t.threshold(s) as u64)
            .min()
    }

    /// 这一趟压不压并行、压到几路：线是作业的软限与账号上限取小（软限压不过上限），
    /// 都没有 · 无限 ⇒ 不压。
    fn thread_cap(&self, s: &Sample, cpus: Option<u64>) -> Option<par::Cap> {
        let limit = s.nproc.filter(|n| *n != u64::MAX);
        let line = match (self.thread_line(s), limit) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let running: Vec<(u64, u64)> = self
            .jobs
            .values()
            .filter(|j| j.exit.is_none())
            .map(|j| (j.lanes, procs::count_in_groups(&[j.pgid]).1))
            .collect();
        par::plan(line, s.threads, &running, cpus)
    }

    /// `state/on-<格式>` 变了（后来的连接带了新的主机表）⇒ 照新的判。
    fn reload_on(&mut self) {
        let Ok(text) = fs::read_to_string(self.root.on_file()) else {
            return;
        };
        if text == self.on_text {
            return;
        }
        if let Some(ts) = watch::parse_on(&text) {
            self.logline(&format!("终止条件已更新为 {text}"));
            self.watch = Watch::new(ts);
        }
        self.on_text = text;
    }

    fn start_job(&mut self, id: ConnId, j: wire::Job) {
        let key = (id, j.job);
        if self.jobs.contains_key(&key) {
            return self.error(id, Some(j.job), "该编号的作业仍在运行".into());
        }
        // 收场触发里 refuse 那几条：此刻成立就不接
        let f = facts::measure(&self.root);
        let sample = self.sample_of(&f);
        if let Some(f) = self.watch.refuses(&sample) {
            self.logline(&format!("拒绝作业 {}：{}", j.job, wire::fired_words(&f)));
            let (why, kind) = stop_reason(f.trigger.kind);
            return self.refuse_by(id, j.job, why, Some(kind));
        }
        let cwd = match self.root.job_cwd(&j.project, &j.tree, &j.rel) {
            Ok(d) => d,
            Err(e) => {
                self.error(id, Some(j.job), e);
                return self.refuse(id, j.job, StopReason::Spawn);
            }
        };
        if j.argv.is_empty() {
            self.error(id, Some(j.job), "命令数组为空".into());
            return self.refuse(id, j.job, StopReason::Spawn);
        }
        // 树里指向内存盘、那份已收掉的悬空链接先去掉（这一趟带不带内存盘都做）
        if !j.tree.is_empty() {
            self.root
                .drop_dangling_ramdisk_links(&j.project, &j.tree, j.ramdisk.as_ref());
        }
        // 产物目录放内存盘：放不成（写坏 · 建不了）只说一句，这一趟照样在盘上跑
        if let Some(rd) = j.ramdisk.as_ref().filter(|_| !j.tree.is_empty()) {
            // 放上去之前照上一回量的先收（这一趟自己的那几份算在用）
            let dir = PathBuf::from(&rd.dir);
            let mine = ram_names(&j.project, rd);
            if dir.is_absolute() {
                self.trim_ram(&dir, Some(rd.max), &mine);
            }
            let mut seq = self.seq;
            match self
                .root
                .place_builds(&j.project, rd, &self.ram_sizes, &mut seq)
            {
                Ok(p) => {
                    for line in p.said {
                        self.conn_send(
                            id,
                            &Frame::Out(wire::Out {
                                job: j.job,
                                stream: wire::Stream::Stderr,
                                data: line,
                            }),
                        );
                    }
                }
                Err(e) => {
                    self.logline(&format!("作业 {} 放入内存盘失败：{e}", j.job));
                    self.error(
                        id,
                        Some(j.job),
                        format!("放入内存盘失败（本次作业改用磁盘）：{e}"),
                    );
                }
            }
            self.seq = seq;
            self.root.touch_ramdisk_copies(&dir, &mine);
        }
        let run = match self.root.make_run_tmp() {
            Ok(r) => r,
            Err(e @ TmpError::TooLong { .. }) => {
                self.error(id, Some(j.job), e.to_string());
                return self.refuse(id, j.job, StopReason::TmpPath);
            }
            Err(e) => {
                self.error(id, Some(j.job), e.to_string());
                return self.refuse(id, j.job, StopReason::Spawn);
            }
        };
        let socks = match self.ensure_services(&j.services) {
            Ok(s) => s,
            Err(e) => {
                run.remove();
                self.error(id, Some(j.job), e);
                return self.refuse(id, j.job, StopReason::Spawn);
            }
        };
        let mut env: Vec<(OsString, OsString)> =
            j.env.iter().map(|(k, v)| (k.into(), v.into())).collect();
        let frame_path = j.env.get("PATH").map(std::ffi::OsStr::new);
        env.extend(
            self.root
                .job_env(&run, frame_path, &j.path, &socks)
                .into_iter()
                .map(|(k, v)| (OsString::from(k), v)),
        );
        // 照线程额度压并行：亲和 · DEVSCHED_CPUS · 记账用同一个路数（压到的与帧申请的取小，算法在 par.rs）
        let cap = self.thread_cap(&sample, f.cpus).map(|c| par::Cap {
            lanes: par::lanes(c.lanes, &j.env),
            ..c
        });
        let mut cpus = Vec::new();
        if let Some(c) = cap {
            env.push((par::CPUS_VAR.into(), c.lanes.to_string().into()));
            cpus = par::pick(
                &par::current_cpus(),
                c.lanes,
                self.seq.wrapping_mul(c.lanes),
            );
            if let Some(data) = par::said(c, &j.env) {
                self.conn_send(
                    id,
                    &Frame::Out(wire::Out {
                        job: j.job,
                        stream: wire::Stream::Stderr,
                        data,
                    }),
                );
            }
        }
        let lanes = cap.map_or(f.cpus.unwrap_or(1), |c| c.lanes);
        let mut argv: Vec<OsString> = j.argv.iter().map(OsString::from).collect();
        // 作业帧带沙箱：照作业的 PATH 找那个程序，套着命令起；找不到 ⇒ 这一趟拒。环境作业带了也套（探针照沙箱里看得见的报能力），
        // 找不到那个程序 ⇒ 照原样起：对账正是装它的那一趟（装上之前那台报不出这样能力，不会有作业派来）
        let path = env
            .iter()
            .rev()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let found = j
            .sandbox
            .as_ref()
            .map(|sb| (sb, procs::find_in_path(&sb.prog, &path)))
            .filter(|(_, prog)| !j.tree.is_empty() || prog.is_some());
        if let Some((sb, prog)) = found {
            let Some(prog) = prog else {
                run.remove();
                self.error(
                    id,
                    Some(j.job),
                    format!("在作业的 PATH 中找不到沙箱程序 {}", sb.prog),
                );
                return self.refuse(id, j.job, StopReason::Spawn);
            };
            let rw = sandbox_rw(
                &self.root,
                &j.project,
                &j.tree,
                &sb.rw,
                &run.dir,
                j.ramdisk.as_ref().map(|rd| Path::new(&rd.dir)),
            );
            let sandbox = procs::Sandbox {
                root: self.root.base().to_path_buf(),
                home: std::env::var_os("HOME").map(PathBuf::from),
                rw,
            };
            argv = procs::sandbox_argv(&prog, &sandbox, &cwd, &argv);
        }
        let spec = procs::JobSpec {
            argv,
            env,
            cwd,
            nice: j.nice.unwrap_or(0),
            nproc_soft: self.thread_line(&sample),
            tag: run.tag().into(),
            cpus,
        };
        let pipes = io::pipe().and_then(|o| io::pipe().map(|e| (o, e)));
        let ((out_r, out_w), (err_r, err_w)) = match pipes {
            Ok(p) => p,
            Err(e) => {
                run.remove();
                return self.spawn_alarm(id, j.job, &e.to_string(), false);
            }
        };
        let pgid =
            match procs::spawn_job(&shim_exe(), &spec, Stdio::from(out_w), Stdio::from(err_w)) {
                Ok(p) => p,
                Err(SpawnError::NoProcess(e)) => {
                    run.remove();
                    // 节点自己（不带这趟的软限）还起得了进程 ⇒ 挡住的是这趟的线（门槛判过之后别人把账号线程推过了线）：
                    // 照门槛拒那样报线程上限，不警报；自己也起不了 ⇒ 账号真满了，照旧警报
                    if can_fork() {
                        self.logline(&format!(
                            "拒绝作业 {}：启动作业时达到线程上限（{e}）",
                            j.job
                        ));
                        return self.refuse(id, j.job, StopReason::Threads);
                    }
                    return self.spawn_alarm(id, j.job, &e.to_string(), false);
                }
                Err(SpawnError::Other(e)) => {
                    run.remove();
                    self.error(id, Some(j.job), format!("启动作业失败：{e}"));
                    return self.refuse(id, j.job, StopReason::Spawn);
                }
            };
        let _ = procs::write_record(&self.root.jobs_dir(), &run.short, pgid, &spec.tag);
        self.seq += 1;
        self.jobs.insert(
            key,
            JobState {
                pgid,
                tree: (j.project.clone(), j.tree.clone()),
                uses: j.env.values().cloned().collect(),
                run,
                exit: None,
                exited_at: None,
                streams_open: 2,
                stop: None,
                seq: self.seq,
                touched_line: false,
                ramdisk: j
                    .ramdisk
                    .as_ref()
                    .filter(|_| !j.tree.is_empty())
                    .map(|rd| PathBuf::from(&rd.dir)),
                ram_names: j
                    .ramdisk
                    .as_ref()
                    .filter(|_| !j.tree.is_empty())
                    .map(|rd| ram_names(&j.project, rd))
                    .unwrap_or_default(),
                lanes,
                cpu_ms: None,
                peak_kib: 0,
                peak_threads: 0,
            },
        );
        self.by_pid.insert(pgid, key);
        let Some(w) = self.conns.get(&id).map(|c| c.w.clone()) else {
            return;
        };
        let ok = output_thread(key, wire::Stream::Stdout, out_r, w.clone(), self.tx.clone())
            .is_ok()
            && output_thread(key, wire::Stream::Stderr, err_r, w, self.tx.clone()).is_ok();
        if !ok {
            self.spawn_alarm(id, j.job, "无法启动读取输出的线程", true);
        }
    }

    /// 起进程失败：立刻停掉自己的全部作业、报一句、让位（节点退出）。
    /// `answered`：这一趟已在作业表里（退出帧随收尾发）或已经发过；否则这里补发一帧。
    fn spawn_alarm(&mut self, id: ConnId, job: u64, why: &str, answered: bool) {
        let msg = format!("无法启动进程（{why}）：停止全部作业，节点退出");
        self.logline(&msg);
        for c in self.conns.values() {
            send(
                &c.w,
                &Frame::Error(wire::ErrorFrame {
                    job: Some(job),
                    msg: msg.clone(),
                }),
            );
        }
        if !answered {
            self.refuse(id, job, StopReason::Spawn);
        }
        self.stop_all(StopReason::Spawn);
        self.alarm = true;
    }

    fn stop_job(&mut self, key: JobKey, why: StopReason, breach: Option<Kind>) {
        let Some(j) = self.jobs.get_mut(&key) else {
            return;
        };
        if j.stop.is_none() {
            j.stop = Some((why, breach));
        }
        procs::kill_group(j.pgid, Some(j.run.tag().as_os_str()), 0);
    }

    fn stop_all(&mut self, why: StopReason) {
        let keys: Vec<JobKey> = self.jobs.keys().copied().collect();
        for k in keys {
            self.stop_job(k, why, None);
        }
    }

    /// 调度端不要这条连接上的作业了（调用方没了 · 调度进程收到信号）：照停作业停掉它们，记下这条连接是取消了。
    fn cancel_conn(&mut self, id: ConnId) {
        if let Some(c) = self.conns.get_mut(&id) {
            c.cancelled = true;
        }
        let keys: Vec<JobKey> = self.jobs.keys().filter(|k| k.0 == id).copied().collect();
        self.logline(&format!(
            "连接 {id} 已取消：停止其上的 {} 个作业",
            keys.len()
        ));
        for k in keys {
            self.stop_job(k, StopReason::Stopped, None);
        }
    }

    /// 一条连接断了（读到结尾 · 心跳超时）：停它上面的作业；作业收完再整条关掉。
    /// 心跳超时、或断的时候上面还有作业 ⇒ 记断了（`state/lost`，守着的照它算 `lost`）；没有作业时正常关的 · 发过 `cancel` 的不记。
    fn close_conn(&mut self, id: ConnId, why: &str, timed_out: bool) {
        let Some(c) = self.conns.remove(&id) else {
            return;
        };
        let keys: Vec<JobKey> = self.jobs.keys().filter(|k| k.0 == id).copied().collect();
        self.logline(&format!(
            "连接 {id} {why}：停止其上的 {} 个作业",
            keys.len()
        ));
        if !c.cancelled && (timed_out || !keys.is_empty()) {
            self.root.mark_lost();
        }
        for k in keys {
            self.stop_job(k, StopReason::Heartbeat, None);
        }
        // 连接没了，经它送的那几份字节也就送不完了：放掉通道，下档线程当场收尾、让出那个目录
        let mut c = c;
        c.feeds.clear();
        self.closing.insert(id, c);
    }

    fn check_heartbeats(&mut self) {
        let dead: Vec<ConnId> = self
            .conns
            .iter()
            .filter(|(_, c)| c.last.elapsed() > self.opts.heartbeat_timeout)
            .map(|(id, _)| *id)
            .collect();
        for id in dead {
            self.close_conn(id, "超过心跳时限无响应", true);
        }
        // 写不动（对端不读 · 写坏了）：同心跳超时那样关，读输出的线程不再等它
        //（写坏了 ＝ 对端关了：照读到结尾那样关，不算超时；队里有东西却过了时限写不成一帧才照超时关）
        let stuck: Vec<(ConnId, bool)> = self
            .conns
            .iter()
            .filter(|(_, c)| c.w.stalled(self.opts.heartbeat_timeout))
            .map(|(id, c)| (*id, c.w.st.broken.load(Ordering::SeqCst)))
            .collect();
        for (id, broken) in stuck {
            if let Some(c) = self.conns.get(&id) {
                c.w.abandon();
            }
            if broken {
                self.close_conn(id, "写入失败（对端已关闭）", false);
            } else {
                self.close_conn(id, "写入阻塞", true);
            }
        }
    }

    /// 断了的连接上作业都收完了、队里的写完了（或写不动了）⇒ 关掉（套接字两头都关，转发的那一头读到结尾退出）。
    fn drop_closed(&mut self) {
        let live: Vec<ConnId> = self.jobs.keys().map(|k| k.0).collect();
        let limit = self.opts.heartbeat_timeout;
        self.closing.retain(|id, c| {
            if live.contains(id) || !c.w.settled(limit) {
                return true;
            }
            c.w.abandon();
            if let Some(s) = &c.sock {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            false
        });
    }

    fn reap(&mut self) {
        for (pid, exit, cpu_ms) in procs::reap_any() {
            if let Some(k) = self.services.key_of(pid) {
                self.services.stop(&self.root, &k);
                self.logline(&format!(
                    "服务 {k} pid {pid} 已退出（{exit:?}）：下次有作业需要它时再启动"
                ));
                continue;
            }
            if let Some(key) = self.by_pid.remove(&pid) {
                if let Some(j) = self.jobs.get_mut(&key) {
                    j.exit = Some(exit);
                    j.exited_at = Some(Instant::now());
                    j.cpu_ms = Some(cpu_ms);
                    // 垫片退了 ⇒ 组里该停的它停过了；再扫一遍兜底
                    procs::kill_group(j.pgid, Some(j.run.tag().as_os_str()), 0);
                }
            }
        }
    }

    fn watchdog(&mut self) {
        self.reload_on();
        let f = facts::measure(&self.root);
        let s = self.sample_of(&f);
        // 账号线程到了线：在跑的每一趟记一笔，命令之后没跑成就报线程上限
        let at_line = self
            .watch
            .triggers()
            .iter()
            .any(|t| t.kind == Kind::Threads && t.holds(&s));
        if at_line {
            for j in self.jobs.values_mut().filter(|j| j.exit.is_none()) {
                j.touched_line = true;
            }
        }
        // 实测：每回看门量一遍各趟整组的常驻内存，记最大的（收尾帧带给调度端，它照近来实测装箱）
        let rss = procs::rss_in_groups(&self.pgids());
        for j in self.jobs.values_mut().filter(|j| j.exit.is_none()) {
            let (kib, threads) = rss.get(&j.pgid).copied().unwrap_or((0, 0));
            j.peak_kib = j.peak_kib.max(kib);
            j.peak_threads = j.peak_threads.max(threads);
        }
        if let Some(fired) = self.watch.observe(&s) {
            life_core::wind_down(&Why::fired(&fired, wire::fired_words(&fired)), self);
        }
        self.rotate_log();
    }

    /// 日志：node.log 过了上限的一半就换一份新的，再从最旧的删到不超上限。
    fn rotate_log(&mut self) {
        let cur = self.root.log().join("node.log");
        if fs::metadata(&cur)
            .map(|m| m.len() > root::LOG_CAP_BYTES / 2)
            .unwrap_or(false)
        {
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = fs::rename(&cur, self.root.log().join(format!("node.{t}.log")));
            self.log = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&cur)
                .ok();
        }
        self.root.prune_logs_except(root::LOG_CAP_BYTES, &cur);
    }

    /// 退了、两路输出也读完（或等过了时限）的作业：清记录与临时目录，再写退出帧。
    fn finish_ready(&mut self) {
        let ready: Vec<JobKey> = self
            .jobs
            .iter()
            .filter(|(_, j)| {
                j.exit.is_some()
                    && (j.streams_open == 0
                        || j.exited_at.is_some_and(|t| t.elapsed() > DRAIN_GRACE))
            })
            .map(|(k, _)| *k)
            .collect();
        for key in ready {
            let Some(j) = self.jobs.remove(&key) else {
                continue;
            };
            // 垫片（压在这趟的软限下）起不了命令，节点自己却还起得了进程 ⇒ 挡住它的是这趟的线：算撞线，不警报
            let shim_blocked = procs::shim_nospawn_marker(j.run.tag().as_os_str()).exists();
            let nospawn = shim_blocked && !can_fork();
            let atline = shim_blocked
                || hit_line(
                    procs::shim_atline_marker(j.run.tag().as_os_str()).exists(),
                    j.touched_line,
                    j.exit,
                );
            let (stop, breach) = match j.stop {
                Some(s) => s,
                None if nospawn => (StopReason::Spawn, None),
                None if atline => (StopReason::Threads, None),
                None => (StopReason::Done, None),
            };
            // 跟本机一样：命令被信号打死折成 128 ＋ 信号；节点停掉的（stop ≠ done）没有退出码
            let code = match (stop, j.exit) {
                (StopReason::Done, Some(e)) => Some(e.code()),
                _ => None,
            };
            // 先清记录与临时目录、再发退出帧：读到退出帧 ⇒ 这一趟在这台留下的临时东西已经没了
            procs::remove_record(&self.root.jobs_dir(), &j.run.short);
            j.run.remove();
            self.root.touch_used();
            if let Some(d) = &j.ramdisk {
                self.root.touch_ramdisk_copies(d, &j.ram_names);
                self.ram_sizes.request(d);
            }
            self.usage.request();
            let f = Frame::Exit(wire::Exit {
                job: key.1,
                code,
                stop,
                breach,
                cpu_ms: j.cpu_ms,
                mem_mib: (j.peak_kib > 0).then_some(j.peak_kib / 1024),
                threads: (j.peak_threads > 0).then_some(j.peak_threads),
            });
            if let Some(c) = self.conns.get(&key.0).or_else(|| self.closing.get(&key.0)) {
                send(&c.w, &f);
            }
            if nospawn && j.stop.is_none() {
                let id = key.0;
                self.spawn_alarm(id, key.1, "作业中启动子进程失败", true);
            }
        }
        self.drop_closed();
    }

    /// 退出前：停掉全部作业、等它们收掉、清记录与套接字。
    fn shutdown(&mut self) {
        // 先删套接字：之后来的转发连接不成、等锁放了自己当主节点；已经连上却没等到 hello 的回去重新拿锁
        let _ = fs::remove_file(self.root.socket());
        if !self.jobs.is_empty() {
            self.stop_all(StopReason::Stopped);
            let t = Instant::now();
            while !self.jobs.is_empty() && t.elapsed() < Duration::from_secs(5) {
                while let Ok(ev) = self.rx.try_recv() {
                    if let Ev::StreamDone(_) = ev {
                        self.on_event(ev);
                    }
                }
                self.reap();
                self.finish_ready();
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        for (_, pid) in self.services.stop_all(&self.root) {
            let _ = procs::wait_pid(pid, false);
        }
        // 收养来的孤儿也收掉
        let _ = procs::reap_any();
        // 各条连接队里的（最后的退出帧）写完再走；写不动的至多等心跳时限
        let limit = self.opts.heartbeat_timeout;
        let t = Instant::now();
        while t.elapsed() < limit
            && self
                .conns
                .values()
                .chain(self.closing.values())
                .any(|c| !c.w.settled(limit))
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        // 闲的时长从真退的这一刻起算
        self.root.touch_used();
        self.logline("退出");
    }
}

/// 主节点的手：`shed` 停最新的一趟；`exit` 及以上停全部、退出帧循环（`clear` · `wipe` 由 `run` 等转发走光后照 `quit` 清）。
impl life_core::Hands for Main {
    fn shed(&mut self, why: &Why) {
        let kind = why.kind.unwrap_or(Kind::Threads);
        let newest = self
            .jobs
            .iter()
            .filter(|(_, j)| j.stop.is_none() && j.exit.is_none())
            .max_by_key(|(_, j)| j.seq)
            .map(|(k, _)| *k);
        if let Some(k) = newest {
            self.logline(&format!("{}：停止作业 {}", why.text, k.1));
            self.stop_job(k, stop_reason(kind).0, why.kind);
        }
        // 内存 · 内存压力：服务替作业做的活也在吃，连它们一起停（下一趟带它的作业起时再起一份）；
        // 盘 · io 压力 · 线程不连服务（停服务省的是内存）
        if matches!(kind, Kind::Mem | Kind::Psi) {
            for (k, pid) in self.services.stop_all(&self.root) {
                self.logline(&format!("{}：服务 {k} pid {pid} 一并停止", why.text));
            }
        }
    }

    fn exit(&mut self, why: &Why) {
        self.logline(&format!("{}：停止全部作业并退出", why.text));
        let reason = why.kind.map_or(StopReason::Stopped, |k| stop_reason(k).0);
        let keys: Vec<JobKey> = self.jobs.keys().copied().collect();
        for k in keys {
            self.stop_job(k, reason, why.kind);
        }
        self.quit = Some(why.level);
    }

    fn clear(&mut self, _why: &Why) {}

    fn wipe(&mut self, _why: &Why) {}
}

/// 撞了哪一种触发 ⇒ 停因：线程 · 进程数报线程上限，别的报撞资源触发。
fn stop_reason(kind: Kind) -> (StopReason, Kind) {
    match kind {
        Kind::Threads | Kind::Procs => (StopReason::Threads, kind),
        _ => (StopReason::Breach, kind),
    }
}

/// 本机量的（字节）折成帧的单位（MiB）：报出去的与停线判的是同一份。
fn wire_facts(f: &facts::Facts) -> wire::Facts {
    let (cpus_online, affinity, cgroup, cgroups) = facts::cpu_origin();
    wire::Facts {
        cpus_online,
        affinity,
        cgroup,
        cgroups,
        mem: f.mem_available.map(|b| b / MIB),
        psi: f.mem_pressure,
        disk: f.disk_free.map(|b| b / MIB),
        tmp: f.tmp_free.map(|b| b / MIB),
        threads: f.account_threads,
        nproc: f.nproc_limit,
        ours: None,
        jobs: 0,
        io: f.io_pressure,
        ramdisk_used: None,
        cpus: f.cpus,
        mem_total: f.mem_total,
        disk_quota: f.disk_quota.map(|b| b / MIB),
        ramdisk_max: None,
        root_used: None,
        projects: vec![],
        usage_s: None,
    }
}

/// 节点自己此刻还起得了进程吗。
fn can_fork() -> bool {
    procs::try_fork().is_ok()
}

/// 垫片就是节点自己：`/proc/self/exe` 在二进制被替换 · 删掉之后照样起得来。
/// 套沙箱时可写的几份：帧里 `rw` 的每一份拼上 `<根>/projects/<项目>/`（只认项目目录底下的相对路径，绝对的 · 带 `..` 的不挂）·
/// 这一趟的临时目录 · `<根>/cache` · 内存盘里这个项目那一份。环境作业（`tree` 为空，在 `<根>/env` 里起）另有 `<根>/env`
///（装的那一截写它）与 `<根>/projects/<项目>`（对账记这棵树用着的项；项目名不是一段的不给）。
fn sandbox_rw(
    root: &Root,
    project: &str,
    tree: &str,
    rw: &[String],
    run_dir: &Path,
    ramdisk: Option<&Path>,
) -> Vec<PathBuf> {
    let proj = root.projects().join(project);
    let one_seg = {
        let mut c = Path::new(project).components();
        matches!(c.next(), Some(std::path::Component::Normal(_))) && c.next().is_none()
    };
    let mut v: Vec<PathBuf> = Vec::new();
    if tree.is_empty() {
        v.push(root.env_dir());
        if one_seg {
            v.push(proj.clone());
        }
    }
    v.extend(
        rw.iter()
            .map(Path::new)
            .filter(|r| {
                r.components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            })
            .filter(|_| one_seg)
            .map(|r| proj.join(r)),
    );
    v.push(run_dir.to_path_buf());
    v.push(root.cache());
    if let Some(rd) = ramdisk {
        v.push(rd.join(project));
    }
    v
}

fn shim_exe() -> PathBuf {
    PathBuf::from("/proc/self/exe")
}

/// 节点入口（`main` 转调这里）。
pub fn main_with(args: Vec<String>) -> i32 {
    let (own, rest) = split_own(&args);
    if let [w, r, root] = rest {
        if w == "--watch" && r == "--root" && Path::new(root).is_absolute() {
            return watch::run(PathBuf::from(root), own);
        }
        if w == "--audit" && r == "--root" && Path::new(root).is_absolute() {
            return crate::audit::run(PathBuf::from(root));
        }
    }
    if let [b, what, r, root] = rest {
        if b == "--boot" && r == "--root" && Path::new(root).is_absolute() {
            return crate::boot::run(Path::new(root), what, own);
        }
    }
    if args.first().map(String::as_str) == Some("--shim") {
        let rest = if args.get(1).map(String::as_str) == Some("--") {
            &args[2..]
        } else {
            &args[1..]
        };
        let rest: Vec<OsString> = rest.iter().map(OsString::from).collect();
        return procs::run_shim(&rest);
    }
    if args.iter().any(|a| a == "--version") {
        println!(
            "devsched-node {} proto {}",
            env!("CARGO_PKG_VERSION"),
            wire::proto()
        );
        return 0;
    }
    match parse_args(&args) {
        Ok(o) => run(o),
        Err(e) => {
            eprintln!("devsched-node：{e}\n{USAGE}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// 套沙箱时可写的几份：树的作业照帧里的 `rw`；环境作业（树为空）另有 `<根>/env` 与 `<根>/projects/<项目>`，项目名只认一段。
    #[test]
    fn sandbox_rw_of_env_job_has_env_and_project_dirs() {
        let r = Root::new("/r");
        let run = Path::new("/r/t/ab12");
        let tree = sandbox_rw(&r, "p", "w", &s(&["w", "../x", "/etc"]), run, None);
        assert_eq!(
            tree,
            [
                PathBuf::from("/r/projects/p/w"),
                run.to_path_buf(),
                PathBuf::from("/r/cache")
            ]
        );
        assert!(!tree.contains(&r.env_dir()), "树的作业 <根>/env 只读");
        let env = sandbox_rw(&r, "p", "", &[], run, None);
        assert!(env.contains(&r.env_dir()), "{env:?}");
        assert!(env.contains(&PathBuf::from("/r/projects/p")), "{env:?}");
        assert!(env.contains(&run.to_path_buf()) && env.contains(&PathBuf::from("/r/cache")));
        for bad in ["..", "a/b", ""] {
            let v = sandbox_rw(&r, bad, "", &[], run, None);
            assert!(
                !v.iter()
                    .any(|p| p.starts_with("/r/projects") || p.starts_with("/r/..")),
                "项目名 {bad:?} ⇒ {v:?}"
            );
        }
    }

    /// `USAGE` 里出现的旗与进协议指纹的那份名单恰好一致（加旗不改名单 ⇒ 旧节点程序收到认不得的旗）。
    #[test]
    fn node_flags_are_the_wire_list() {
        let mut in_usage: Vec<&str> = USAGE
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter(|w| w.starts_with("--") && w.len() > 2)
            .collect();
        in_usage.sort_unstable();
        in_usage.dedup();
        let mut wire = devsched_wire::NODE_FLAGS.to_vec();
        wire.sort_unstable();
        assert_eq!(in_usage, wire);
    }

    #[test]
    fn args_parse() {
        let o = parse_args(&s(&[
            "--root",
            "/r",
            "--on",
            "threads>=nproc-3:shed,idle>=1h:wipe",
            "--heartbeat-timeout",
            "4",
            "--nproc-limit",
            "100",
        ]))
        .unwrap();
        assert_eq!(o.root, PathBuf::from("/r"));
        assert_eq!(
            life_core::render(&o.on),
            "threads>=nproc-3:shed,idle>=3600s:wipe"
        );
        assert_eq!(o.nproc_cap, Some(100));
        assert_eq!(o.heartbeat_timeout, Duration::from_secs(4));
        let d = parse_args(&s(&["--root", "/r"])).unwrap();
        assert_eq!(life_core::render(&d.on), DEFAULT_ON);
        for gone in ["--user-margin", "--max-procs"] {
            let e = parse_args(&s(&["--root", "/r", gone, "3"])).unwrap_err();
            assert_eq!(e, format!("无法识别的参数：{gone}"));
        }
        assert!(parse_args(&s(&["--root", "/r", "--on", "cpu>1:exit"])).is_err());
        assert!(parse_args(&s(&[])).is_err());
        assert!(parse_args(&s(&["--root", "rel"])).is_err());
        assert!(parse_args(&s(&["--root", "/r", "--bogus"])).is_err());
        assert!(parse_args(&s(&["--root", "/r", "--nproc-limit", "x"])).is_err());
        assert!(parse_args(&s(&["--root", "/r", "--heartbeat-timeout", "0"])).is_err());
        // `--own`：那台是 `trust=own`；没写 ⇒ 不是
        assert!(!d.own);
        assert!(parse_args(&s(&["--own", "--root", "/r"])).unwrap().own);
        // 换身重起照带
        let w = parse_args(&s(&["--own", "--root", "/r", "--wrap", "sudo,-n,/x"]))
            .unwrap()
            .wrap
            .unwrap();
        assert_eq!(w.prefix, s(&["sudo", "-n", "/x"]));
        assert!(w.inner_args.contains(&"--own".to_string()));
        assert!(!w.inner_args.contains(&"--wrap".to_string()));
        assert!(
            parse_args(&s(&["--root", "/r", "--in-wrap"]))
                .unwrap()
                .in_wrap
        );
    }

    /// `--own` 打头：守着的 · 开机装卸照它认可信台，别的照旧。
    #[test]
    fn own_prefix_is_split_off_for_watch_and_boot() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            split_own(&s(&["--own", "--watch", "--root", "/r"])),
            (true, &s(&["--watch", "--root", "/r"])[..])
        );
        assert_eq!(
            split_own(&s(&["--watch", "--root", "/r"])),
            (false, &s(&["--watch", "--root", "/r"])[..])
        );
    }

    #[test]
    fn touched_line_counts_only_when_the_command_failed() {
        assert!(hit_line(true, false, Some(Exit::Code(0))));
        assert!(hit_line(false, true, Some(Exit::Code(101))));
        assert!(hit_line(false, true, Some(Exit::Signal(9))));
        assert!(!hit_line(false, true, Some(Exit::Code(0))));
        assert!(!hit_line(false, false, Some(Exit::Code(2))));
    }

    #[test]
    fn utf8_cut_keeps_half_char() {
        let b = "一二".as_bytes();
        assert_eq!(utf8_cut(&b[..4]), 3);
        assert_eq!(utf8_cut(b), 6);
        assert_eq!(utf8_cut(b"ab\xffcd"), 5);
    }

    #[test]
    fn facts_go_out_in_mib() {
        let f = facts::Facts {
            mem_available: Some(3 * MIB + 5),
            disk_free: Some(2 * MIB),
            ..facts::Facts::default()
        };
        let w = wire_facts(&f);
        assert_eq!((w.mem, w.disk), (Some(3), Some(2)));
    }

    /// 节点与线上形对人说的字用标准技术用语：生产段的字面量与 FRAMES.md 里不出现退役的口语说法（术语决定 11-29）。
    #[test]
    fn outward_words_are_standard() {
        const RETIRED: &[&str] = &[
            "那台",
            "这台",
            "远端",
            "趟",
            "认不得",
            "只认",
            "没成",
            "不成",
            "量不到",
            "没量过",
            "我们",
            "收场",
            "换身没成",
            "换身后",
            "换身前缀",
            "登记根",
            "守着的",
            "那一行",
            "没装",
            "装着",
            "起不了",
            "起不来",
            "写不回",
            "看不了",
            "建不了",
            "进不去",
            "删不掉",
            "挪不开",
            "写不动",
            "改不成",
            "放不了",
            "短号",
            "这个号",
            "一截",
            "下档",
            "份档",
            "的格",
            "贴着线",
        ];
        let files: &[(&str, &str)] = &[
            ("serve.rs", include_str!("serve.rs")),
            ("root.rs", include_str!("root.rs")),
            ("audit.rs", include_str!("audit.rs")),
            ("boot.rs", include_str!("boot.rs")),
            ("watch.rs", include_str!("watch.rs")),
            ("par.rs", include_str!("par.rs")),
            ("procs.rs", include_str!("procs.rs")),
            ("services.rs", include_str!("services.rs")),
            ("usage.rs", include_str!("usage.rs")),
            ("facts.rs", include_str!("facts.rs")),
            ("quota.rs", include_str!("quota.rs")),
            ("wire/lib.rs", include_str!("../../wire/src/lib.rs")),
            ("wire/line.rs", include_str!("../../wire/src/line.rs")),
            ("wire/conn.rs", include_str!("../../wire/src/conn.rs")),
            ("wire/shape.rs", include_str!("../../wire/src/shape.rs")),
            ("wire/guard.rs", include_str!("../../wire/src/guard.rs")),
            ("wire/FRAMES.md", include_str!("../../wire/FRAMES.md")),
        ];
        let mut hits = Vec::new();
        for (name, text) in files {
            let prod = text.split("#[cfg(test)]").next().unwrap_or(text);
            for (i, line) in prod.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                // 字面量：一行里第一个引号到最后一个引号之间；FRAMES.md 整行都算
                let lit = if name.ends_with(".md") {
                    line
                } else {
                    match (line.find('"'), line.rfind('"')) {
                        (Some(a), Some(b)) if b > a => &line[a..=b],
                        _ => continue,
                    }
                };
                for w in RETIRED {
                    if lit.contains(w) {
                        hits.push(format!("{name}:{} 「{w}」 {}", i + 1, line.trim()));
                    }
                }
            }
        }
        assert!(hits.is_empty(), "{} 处：\n{}", hits.len(), hits.join("\n"));
    }
}
