//! 屏进程：`ccm -- --screen-run <id> [宽x高] [owner=<会话>]`。占家 → 照占号规矩挑显示号、起 Xvfb → 会话 D-Bus（有才起）→ openbox →
//! x11vnc（只听家里的 `vnc.sock`）→ 写事实 → 对起它的那一方说起好了 → 等：任何一个子进程退了、或收到 SIGTERM ⇒ 请其余的收、删家、退出。
//! 三个子进程都跟着本进程活（`Child::bound`：父进程死亡信号）：屏进程被杀，它们跟着没；家留成陈旧的，下一个开屏的那一方扫掉。

use crate::home::{Facts, Home};
use crate::platform::child::{Bound, Child};
use crate::platform::fs::Own;
use copy_core::copy_text;
use copy_core::said::Said;
use copy_core::{Discard, Why};
use std::path::{Path, PathBuf};

/// 开屏要的程序（缺任何一样 ⇒ 这台开不了屏）。
pub const TOOLS: [&str; 3] = ["Xvfb", "x11vnc", "openbox"];
/// 这台缺开屏要的程序：hello 的 `unavailable` 与 `screen-open` 当场拒都用这个码。
pub const NO_TOOLS: &str = "no_screen_tools";
/// 没给尺寸时的样子。
pub const DEFAULT_SIZE: (u16, u16) = (1280, 800);
/// 屏挑显示号从这里起（:100–:899 归测试设施，`tests/scripts/xvfb-free.sh`）。
pub const FIRST_DISPLAY: u32 = 900;
const LAST_DISPLAY: u32 = 999;
/// 等 Xvfb · x11vnc 把套接字建出来的期限。
const UP_WITHIN_MS: u64 = 15_000;

/// 照这份 PATH（起会话用的那一份）缺哪几样；PATH 问不出 ⇒ 当全缺（判不了不当有）。
pub fn missing_tools(path: Option<&std::ffi::OsStr>) -> Vec<&'static str> {
    TOOLS
        .iter()
        .copied()
        .filter(|t| !on_path(t, path))
        .collect()
}

/// `name` 在不在 PATH 上（只 stat，不 exec）。
pub fn on_path(name: &str, path: Option<&std::ffi::OsStr>) -> bool {
    matches!(
        crate::platform::shell::find_session_command(
            name,
            path.and_then(std::ffi::OsStr::to_str),
            false,
            &|p| crate::platform::fs::is_executable(p),
        ),
        crate::platform::shell::SessionCommand::Found { .. }
    )
}

/// 屏进程的入参。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub id: String,
    pub width: u16,
    pub height: u16,
    pub owner: String,
    /// 这块屏是安卓：开屏时登记的 adb 与序列号，写进事实。
    pub android: Option<crate::home::Android>,
}

/// `<id> [宽x高] [owner=<会话>] [adb=<路径> serial=<序列号>]`（`adb=` · `serial=` 要么都给要么都不给）。
pub fn parse(args: &[String]) -> Result<Spec, Said> {
    let bad = |what: &str| -> Said { copy_text("beScreens.run.badArgs", &[("what", what)]).into() };
    let mut it = args.iter();
    let id = it.next().ok_or_else(|| bad("id"))?.clone();
    if !crate::home::id_ok(&id) {
        return Err(copy_text("beHosted.home.badId", &[("id", &id)]).into());
    }
    let mut spec = Spec {
        id,
        width: DEFAULT_SIZE.0,
        height: DEFAULT_SIZE.1,
        owner: String::new(),
        android: None,
    };
    let (mut adb, mut serial) = (None, None);
    for a in it {
        if let Some(o) = a.strip_prefix("owner=") {
            spec.owner = o.to_string();
        } else if let Some(p) = a.strip_prefix("adb=") {
            adb = Some(p.to_string());
        } else if let Some(s) = a.strip_prefix("serial=") {
            serial = Some(s.to_string());
        } else {
            let (w, h) = size_of(a).ok_or_else(|| bad(a))?;
            spec.width = w;
            spec.height = h;
        }
    }
    spec.android = match (adb, serial) {
        (Some(adb), Some(serial)) => Some(crate::home::Android { adb, serial }),
        (None, None) => None,
        (Some(_), None) => return Err(bad("serial=")),
        (None, Some(_)) => return Err(bad("adb=")),
    };
    Ok(spec)
}

/// `宽x高`。
pub fn size_of(s: &str) -> Option<(u16, u16)> {
    let (w, h) = s.split_once('x')?;
    let (w, h) = (w.parse::<u16>().ok()?, h.parse::<u16>().ok()?);
    (w >= 64 && h >= 64 && w <= 8192 && h <= 8192).then_some((w, h))
}

/// 托管进程那一形的整个身子：起好了说一行（起它的那一方经回信管道等它），起不来把原话写进去退 2；收掉退 0。
pub fn process(args: &[String], own: &Own) -> i32 {
    let spec = match parse(args) {
        Ok(s) => s,
        Err(s) => {
            crate::platform::child::say_not_up(&format!("ccm: {}", s.logged()));
            return 2;
        }
    };
    let missing = missing_tools(
        crate::platform::shell::probe_path()
            .as_deref()
            .map(std::ffi::OsStr::new),
    );
    if !missing.is_empty() {
        crate::platform::child::say_not_up(&copy_text(
            "beScreens.open.noTools",
            &[("missing", &missing.join(&copy_text("kit.text.sep", &[])))],
        ));
        return 2;
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            crate::platform::child::say_not_up(&format!("ccm: {e}"));
            return 2;
        }
    };
    let screen = match up(&spec, own) {
        Ok(s) => s,
        Err(s) => {
            crate::platform::child::say_not_up(&format!("ccm: {}", s.logged()));
            return 2;
        }
    };
    crate::platform::child::say_ready();
    // 收信号那一口要在运行时里造（它当场向运行时登记）。
    let code = rt.block_on(async {
        screen
            .serve(crate::platform::signal::shutdown_listener())
            .await
    });
    rt.shutdown_background();
    code
}

/// 起好了的一块屏：家 · 带起的子进程（Xvfb · dbus-daemon（有才起）· openbox · x11vnc）。
/// 起它的那条线程要一直在到 [`Screen::serve`] 收完（子进程的父进程死亡信号认那条线程）。
pub struct Screen {
    home: Home,
    children: Vec<(&'static str, Bound)>,
}

/// 占家 · 挑号起 Xvfb · 起其余的 · 写事实。哪一步起不来 ⇒ 已起的随 `Bound` 落地收掉、家删掉，交回那一句。
pub fn up(spec: &Spec, own: &Own) -> Result<Screen, Said> {
    let home = Home::claim(own, &spec.id)?;
    match start(spec, &home) {
        Ok((children, facts)) => {
            if let Err(s) = home.write_facts(&facts) {
                home.clear();
                return Err(s);
            }
            Ok(Screen { home, children })
        }
        Err(s) => {
            home.clear();
            Err(s)
        }
    }
}

/// 带起的那几个子进程（名 · 拿着它）。
type Children = Vec<(&'static str, Bound)>;

fn start(spec: &Spec, home: &Home) -> Result<(Children, Facts), Said> {
    let mut children = Vec::new();
    let (display, xvfb, xauth) = xvfb(spec, home)?;
    children.push(("Xvfb", xvfb));
    let disp = format!(":{display}");
    let path = crate::platform::shell::probe_path();
    let bus = if on_path("dbus-daemon", path.as_deref().map(std::ffi::OsStr::new)) {
        let addr = format!("unix:path={}", home.dir().join(crate::home::BUS).display());
        let args = vec![
            "--session".into(),
            "--nofork".into(),
            "--nopidfile".into(),
            format!("--address={addr}").into(),
        ];
        children.push(("dbus-daemon", bound("dbus-daemon", args, &[])?));
        addr
    } else {
        String::new()
    };
    let xauth_s = xauth.to_string_lossy().into_owned();
    let mut env = vec![("DISPLAY", disp.clone()), ("XAUTHORITY", xauth_s.clone())];
    if !bus.is_empty() {
        env.push(("DBUS_SESSION_BUS_ADDRESS", bus.clone()));
    }
    children.push(("openbox", bound("openbox", Vec::new(), &env)?));
    let sock = home.sock().to_path_buf();
    let args: Vec<std::ffi::OsString> = vec![
        "-display".into(),
        disp.clone().into(),
        "-unixsock".into(),
        sock.clone().into_os_string(),
        "-rfbport".into(),
        "0".into(),
        "-shared".into(),
        "-forever".into(),
        "-nopw".into(),
        "-auth".into(),
        xauth.clone().into_os_string(),
        "-q".into(),
    ];
    let vnc = bound("x11vnc", args, &env)?;
    let vnc_exited = vnc.exited();
    children.push(("x11vnc", vnc));
    appears(&sock, home.dir(), vnc_exited, "x11vnc")?;
    let facts = Facts {
        id: spec.id.clone(),
        display,
        width: spec.width,
        height: spec.height,
        owner: spec.owner.clone(),
        pid: std::process::id(),
        opened_ms: crate::common::time::now_ms() as i64,
        bus,
        xauth: xauth_s,
        android: spec.android.clone(),
    };
    Ok((children, facts))
}

/// 起一个跟着本进程活的子进程（程序名是固定的那几个）；起不来 ⇒ 那一句。
fn bound(
    program: &'static str,
    args: Vec<std::ffi::OsString>,
    env: &[(&str, String)],
) -> Result<Bound, Said> {
    #[expect(
        clippy::disallowed_methods,
        reason = "屏进程带起它的子进程（Xvfb · dbus-daemon · openbox · x11vnc，跟着屏进程活）：程序名是固定的那几个，环境只加 DISPLAY 与会话总线；它们只写 X 自己的锁文件与家里的套接字"
    )]
    let mut c = Child::new(program).args(args);
    for (k, v) in env {
        c = c.env(k, v);
    }
    c.bound().map_err(|e| {
        Said::with_raw(
            copy_text("beScreens.run.spawnFailed", &[("what", program)]),
            e,
        )
    })
}

/// 照占号规矩（与测试设施同一把锁）挑号、起 Xvfb，攥着占号锁到它的套接字出来。
fn xvfb(spec: &Spec, home: &Home) -> Result<(u32, Bound, PathBuf), Said> {
    let claim = crate::platform::x_display::claim()
        .map_err(|e| Said::with_raw(copy_text("beScreens.run.claimFailed", &[]), &e))?;
    let n = crate::platform::x_display::first_free(FIRST_DISPLAY, LAST_DISPLAY)
        .ok_or_else(|| Said::from(copy_text("beScreens.run.noDisplay", &[])))?;
    // 屏只给带口令的连：先写好这块屏的 Xauthority，Xvfb 照它认人。
    let xauth = home.write_xauth(n, &crate::home::new_cookie()?)?;
    let x = bound(
        "Xvfb",
        vec![
            format!(":{n}").into(),
            "-screen".into(),
            "0".into(),
            format!("{}x{}x24", spec.width, spec.height).into(),
            "-nolisten".into(),
            "tcp".into(),
            "-noreset".into(),
            "-auth".into(),
            xauth.clone().into_os_string(),
        ],
        &[],
    )?;
    appears(
        &crate::platform::x_display::socket_of(n),
        &crate::platform::x_display::socket_dir(),
        x.exited(),
        "Xvfb",
    )?;
    drop(claim);
    Ok((n, x, xauth))
}
/// 等 `path` 那个套接字连得上：盯套接字所在的目录，有变化就再试；接受不了连接的残留套接字不算。
/// 目录不在时先盯父目录，目录建出来后两个一起盯。超过期限、或那个子进程先退出 ⇒ 报错。
pub(crate) fn appears(
    path: &Path,
    dir: &Path,
    exited: impl FnOnce() + Send + 'static,
    what: &str,
) -> Result<(), Said> {
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let seen = tx.clone();
    let target: PathBuf = path.to_path_buf();
    let (watched, dir_owned) = (target.clone(), dir.to_path_buf());
    let parent = dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.to_path_buf());
    let dirs = |d: &Path| -> Vec<crate::platform::watch_file::Dir> {
        if crate::platform::fs::Ro::symlink_metadata(d).is_ok() {
            vec![(d.to_path_buf(), false), (parent.clone(), false)]
        } else {
            vec![(parent.clone(), false)]
        }
    };
    let mut watch = crate::platform::watch_file::watch(
        &dirs(dir),
        move |p| p == watched.as_path() || p == dir_owned.as_path(),
        "screen-up",
        move |_| {
            seen.send(true).discard(Why::PeerGone);
        },
    )
    .map_err(|e| Said::with_raw(copy_text("beScreens.run.notUp", &[("what", what)]), e))?;
    std::thread::spawn(move || {
        exited();
        tx.send(false).discard(Why::PeerGone);
    });
    let ready = || own_chan::connect_blocking(&target).is_ok();
    let until = crate::platform::child::Until::after(crate::platform::child::Deadline::millis(
        UP_WITHIN_MS,
    ));
    loop {
        // 挂上监听之前它可能已经在了；每一阵动静之后再试一次（目录刚建出来就把它也挂上）。
        for e in watch.rearm(&dirs(dir)) {
            tracing::debug!("screen-up watch: {e}");
        }
        if ready() {
            return Ok(());
        }
        let left = until.map_or(0, |u| u.left_ms());
        if left == 0 {
            return Err(copy_text("beScreens.run.notUp", &[("what", what)]).into());
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "起屏那一下等子进程把套接字建出来的有界等待（盯着目录，一有动静就再试，期限到就止，不是节拍）"
        )]
        let got = rx.recv_timeout(std::time::Duration::from_millis(left));
        match got {
            Ok(true) => continue,
            Ok(false) => return Err(copy_text("beScreens.run.exited", &[("what", what)]).into()),
            Err(_) => {
                return if ready() {
                    Ok(())
                } else {
                    Err(copy_text("beScreens.run.notUp", &[("what", what)]).into())
                }
            }
        }
    }
}

/// 收尾时等子进程自己收的宽限；过了还没退的整组 SIGKILL。
const DOWN_GRACE_MS: u64 = 5_000;

impl Screen {
    /// 带起的那几个子进程（名 · pid）。
    pub fn children(&self) -> Vec<(&'static str, u32)> {
        self.children.iter().map(|(n, c)| (*n, c.pid())).collect()
    }

    /// 等：任何一个子进程退了、或 `stop` 到了（屏进程收到 SIGTERM）⇒ 请其余的收（宽限之后还在的整组杀掉）、收尸、删家。
    pub async fn serve(mut self, stop: impl std::future::Future<Output = ()>) -> i32 {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<&'static str>();
        for (name, c) in &self.children {
            let (tx, name, exited) = (tx.clone(), *name, c.exited());
            std::thread::spawn(move || {
                exited();
                tx.send(name).discard(Why::PeerGone);
            });
        }
        drop(tx);
        let mut gone: Vec<&'static str> = Vec::new();
        let code = tokio::select! {
            Some(name) = rx.recv() => {
                tracing::warn!("屏 {}：{name} 退了，整块屏收掉", self.home.dir().display());
                gone.push(name);
                1
            }
            () = stop => 0,
        };
        for (_, c) in &self.children {
            c.terminate();
        }
        let all = self.children.len();
        let grace = async {
            while gone.len() < all {
                match rx.recv().await {
                    Some(n) => gone.push(n),
                    None => return,
                }
            }
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "收尾等子进程自己收的宽限（一次有界等待，过了就整组杀）"
        )]
        let waited =
            tokio::time::timeout(std::time::Duration::from_millis(DOWN_GRACE_MS), grace).await;
        if waited.is_err() {
            for (_, c) in &self.children {
                c.kill();
            }
        }
        for (_, c) in &mut self.children {
            c.reap();
        }
        self.home.clear();
        code
    }
}
