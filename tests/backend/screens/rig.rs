//! 真 X 的架子：这台有没有 Xvfb · x11vnc · openbox（与屏的测试小程序 `xev`）；缺了照实跳过（印一行缺什么）。
//! 起一块真屏在测试线程上跑（子进程的父进程死亡信号认起它的那条线程），收用一根停的线。
//! 挑号：测试那边先占着 :900（照占号规矩建一份 :900 的锁文件、写本进程的 pid），屏就挑 :901。

use crate::platform::fs::Own;
use std::path::PathBuf;

/// 这台缺的（按本进程的 PATH）。
pub fn missing() -> Vec<&'static str> {
    let path = std::env::var_os("PATH");
    ["Xvfb", "x11vnc", "openbox", "xev"]
        .into_iter()
        .filter(|t| !crate::run::on_path(t, path.as_deref()))
        .collect()
}

/// 缺了 ⇒ 印一行、交回 `true`（调用方当场返回，算跳过）。
pub fn skip(test: &str) -> bool {
    let m = missing();
    if m.is_empty() {
        return false;
    }
    eprintln!("跳过 {test}：这台缺 {}", m.join(" · "));
    true
}

/// 一块跑着的真屏：显示号 · 带起的子进程 · 跑它的那条线程。
pub struct Live {
    pub display: u32,
    pub children: Vec<(&'static str, u32)>,
    done: std::thread::JoinHandle<i32>,
}

impl Live {
    /// 等它自己收完（子进程被杀那一类），交回屏进程的码。
    pub fn join(self) -> i32 {
        self.done.join().unwrap()
    }
}

/// 测试那边占住 :900（照占号规矩：在占号锁里、:900 空着才写锁文件，写本进程 pid；陈旧的锁照规矩算空、盖掉）。
/// 被别人活着占着 ⇒ `None`（那时屏本来就挑不到 :900）。
pub fn hold_900() -> Option<PathBuf> {
    let _claim = crate::platform::x_display::claim().ok()?;
    if !crate::platform::x_display::free(900) {
        return None;
    }
    let lock = PathBuf::from("/tmp/.X900-lock");
    // 陈旧的锁（X 服务建的那一份是只读的）先删掉再写：同 `xvfb-free.sh` 的 `rm -f` 再 `noclobber` 写。
    let _ = std::fs::remove_file(&lock);
    std::fs::write(&lock, format!("{:>10}\n", std::process::id())).ok()?;
    Some(lock)
}

/// 起一块真屏（在自己那条线程上；收靠它的子进程退）。
pub fn open(own: &Own, id: &str, w: u16, h: u16) -> Live {
    open_with(own, id, w, h, None)
}

/// 同 [`open`]，事实里带上登记的安卓。
pub fn open_with(
    own: &Own,
    id: &str,
    w: u16,
    h: u16,
    android: Option<crate::home::Android>,
) -> Live {
    let spec = crate::run::Spec {
        id: id.into(),
        width: w,
        height: h,
        owner: "test".into(),
        android,
    };
    let own = own.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let done = std::thread::spawn(move || {
        let screen = match crate::run::up(&spec, &own) {
            Ok(s) => s,
            Err(e) => {
                tx.send(Err(e.logged())).unwrap();
                return 2;
            }
        };
        let facts = crate::home::find(&own, &spec.id).expect("起好了列得出");
        tx.send(Ok((facts.display, screen.children()))).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(screen.serve(std::future::pending()))
    });
    let (display, children) = rx.recv().unwrap().expect("开屏");
    Live {
        display,
        children,
        done,
    }
}

/// 在屏上起测试小程序 `xev`：铺满屏的一个窗口，收按键与鼠标按钮；交回它的输出流。
pub fn xev(display: u32, xauth: &str, w: u16, h: u16) -> std::process::Child {
    std::process::Command::new("xev")
        .args([
            "-geometry",
            &format!("{w}x{h}+0+0"),
            "-event",
            "keyboard",
            "-event",
            "button",
        ])
        .env("DISPLAY", format!(":{display}"))
        .env("XAUTHORITY", xauth)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("起 xev")
}
