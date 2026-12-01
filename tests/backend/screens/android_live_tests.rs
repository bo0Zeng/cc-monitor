//! 真机判据：模拟器是屏上的一个程序（调度申请 `need=screen,kvm,android` 那一类）。
//! 缺真屏的程序 · `/dev/kvm` 不可写 · `ANDROID_HOME` 底下缺 emulator · adb · android-36 google_apis x86_64 系统镜像 ⇒ 印一行缺什么、照实跳过。
//! AVD 写在 `/dev/shm` 的临时目录（两份 ini，不经 avdmanager），收尾删掉；模拟器在一块真屏上起，事实里登记它的 adb 与序列号。
//! 挡在门禁外（`#[ignore]`，真机层登记）。跑法：
//! `devsched --req "need=screen,kvm,android,cargo,tmuxnew cpus=8 mem=8" cargo test --manifest-path src/backend/Cargo.toml -p backend-screens --lib -- --ignored android_live`

use crate::android;
use crate::hold_tests::sandbox;
use crate::rig;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// 系统镜像在 SDK 里的相对目录。
const IMAGE: &str = "system-images/android-36/google_apis/x86_64";

struct Sdk {
    root: PathBuf,
    emulator: PathBuf,
    adb: PathBuf,
}

/// 这台缺的（真屏的程序 · kvm · SDK 里那几样）；不缺 ⇒ SDK 在哪。
fn sdk() -> Result<Sdk, Vec<String>> {
    let mut missing: Vec<String> = rig::missing().into_iter().map(str::to_string).collect();
    if !android::kvm_ok(Path::new(android::KVM)) {
        missing.push(format!("可写的 {}", android::KVM));
    }
    let root = std::env::var_os("ANDROID_HOME").map(PathBuf::from);
    let Some(root) = root else {
        missing.push("ANDROID_HOME".into());
        return Err(missing);
    };
    let emulator = root.join("emulator/emulator");
    let adb = root.join("platform-tools/adb");
    for p in [&emulator, &adb, &root.join(IMAGE)] {
        if !p.exists() {
            missing.push(p.display().to_string());
        }
    }
    if missing.is_empty() {
        Ok(Sdk {
            root,
            emulator,
            adb,
        })
    } else {
        Err(missing)
    }
}

/// 挑一对空口（模拟器的控制台口是偶数，adb 口是它加一）。
fn free_port() -> u16 {
    (5560..5680)
        .step_by(2)
        .find(|p| {
            std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()
                && std::net::TcpListener::bind(("127.0.0.1", *p + 1)).is_ok()
        })
        .expect("5560–5680 里有一对空口")
}

/// 一台跑着的模拟器：落地即关模拟器（`adb emu kill`，不走就杀它那一组）、删 AVD 目录；带着自己那一份 adb 服务口的，停掉它。
struct Emulator {
    child: std::process::Child,
    adb: PathBuf,
    serial: String,
    avd_home: PathBuf,
}

impl Emulator {
    fn adb(&self, args: &[&str]) -> String {
        let out = Command::new(&self.adb)
            .arg("-s")
            .arg(&self.serial)
            .args(args)
            // 头一趟起 adb 服务的就是这里：它的日志落 AVD 目录，不落 /tmp。
            .env("TMPDIR", &self.avd_home)
            .stderr(Stdio::null())
            .output()
            .expect("跑 adb");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.avd_home.join("emulator.log")).unwrap_or_default()
    }

    fn top_activity(&self) -> String {
        self.adb(&["shell", "dumpsys", "activity", "activities"])
            .lines()
            .find(|l| l.contains("topResumedActivity"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = Command::new(&self.adb)
            .args(["-s", &self.serial, "emu", "kill"])
            .output();
        for () in guard_core::wall::rounds() {
            if let Ok(Some(_)) = self.child.try_wait() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        // 自成一组：启动器先退了，它带起的（qemu · crashpad）也一起收；组空了这一下什么都不做。
        unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
        let _ = self.child.wait();
        // 这一趟自己那一份 adb 服务（口在本进程的 `ANDROID_ADB_SERVER_PORT`，见判据开头）。
        let _ = Command::new(&self.adb).arg("kill-server").output();
        let _ = std::fs::remove_dir_all(&self.avd_home);
    }
}

/// 上回被杀、来不及收的 AVD 目录（`/dev/shm/ccm-avd-<pid>-<口>`，那个 pid 已不在）：删掉，内存盘不越积越多。
fn sweep_stale_avds() {
    let Ok(rd) = crate::platform::fs::Ro::read_dir("/dev/shm") else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = name
            .strip_prefix("ccm-avd-")
            .and_then(|r| r.split('-').next())
        else {
            continue;
        };
        if !Path::new("/proc").join(pid).exists() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// 一块跑着的真屏：落地即杀 x11vnc、等屏进程收掉其余的、删家（判据半路红了也收）。
struct ScreenUp(Option<rig::Live>);

impl Drop for ScreenUp {
    fn drop(&mut self) {
        let Some(live) = self.0.take() else { return };
        if let Some(vnc) = live
            .children
            .iter()
            .find(|(n, _)| *n == "x11vnc")
            .map(|(_, p)| *p)
        {
            unsafe { libc::kill(vnc as i32, libc::SIGTERM) };
        }
        live.join();
    }
}

/// 在 `/dev/shm` 写一份 AVD（两份 ini），在屏上起模拟器。
fn start(sdk: &Sdk, display: u32, xauth: &str, port: u16) -> Emulator {
    let avd_home = PathBuf::from(format!("/dev/shm/ccm-avd-{}-{}", std::process::id(), port));
    let _ = std::fs::remove_dir_all(&avd_home);
    let avd = avd_home.join("t.avd");
    std::fs::create_dir_all(&avd).unwrap();
    std::fs::write(
        avd_home.join("t.ini"),
        format!(
            "avd.ini.encoding=UTF-8\npath={}\ntarget=android-36\n",
            avd.display()
        ),
    )
    .unwrap();
    std::fs::write(
        avd.join("config.ini"),
        format!(
            "image.sysdir.1={IMAGE}/\nabi.type=x86_64\nhw.cpu.arch=x86_64\nhw.cpu.ncore=2\nhw.ramSize=2048\n\
             disk.dataPartition.size=2G\nhw.lcd.width=720\nhw.lcd.height=1280\nhw.lcd.density=320\n\
             hw.keyboard=yes\ntag.id=google_apis\nPlayStore.enabled=false\n"
        ),
    )
    .unwrap();
    let log = std::fs::File::create(avd_home.join("emulator.log")).unwrap();
    use std::os::unix::process::CommandExt;
    let child = Command::new(&sdk.emulator)
        .args([
            "-avd",
            "t",
            "-port",
            &port.to_string(),
            "-gpu",
            "swiftshader_indirect",
            "-no-snapshot",
            "-wipe-data",
            "-no-audio",
            "-no-boot-anim",
        ])
        .env("DISPLAY", format!(":{display}"))
        .env("XAUTHORITY", xauth)
        .env("ANDROID_AVD_HOME", &avd_home)
        .env("ANDROID_SDK_ROOT", &sdk.root)
        .env("ANDROID_HOME", &sdk.root)
        // 模拟器的临时文件（崩溃库等）也落 AVD 目录，收尾一起删，不留在 /tmp。
        .env("ANDROID_TMP", &avd_home)
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .process_group(0)
        .spawn()
        .expect("起模拟器");
    Emulator {
        child,
        adb: sdk.adb.clone(),
        serial: format!("emulator-{port}"),
        avd_home,
    }
}

/// 一遍遍问，直到 `f` 给出值；兜底的上限是判据共用的那一个数（开机在共用机器上软渲染要一两分钟）。
fn poll<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    for () in guard_core::wall::rounds() {
        if let Some(v) = f() {
            return Some(v);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    None
}

/// 一张 PNG 里有几种颜色（到 2 种就停）。
fn colors(path: &str) -> usize {
    let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let bytes = &buf[..info.buffer_size()];
    let first = &bytes[..px];
    if bytes.chunks(px).any(|c| c != first) {
        2
    } else {
        1
    }
}

fn center(b: [i32; 4]) -> (u32, u32) {
    (((b[0] + b[2]) / 2) as u32, ((b[1] + b[3]) / 2) as u32)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "真机：起一台安卓模拟器，经调度派到报了 screen · kvm · android 的台跑（头注）"]
async fn android_live_an_emulator_on_a_screen_is_seen_tapped_typed_and_read() {
    let sdk = match sdk() {
        Ok(s) => s,
        Err(m) => {
            eprintln!("跳过 安卓真机：这台缺 {}", m.join(" · "));
            return;
        }
    };
    sweep_stale_avds();
    // 自己一份 adb 服务：共用的编译机上别人也可能有 5037 那一份。这条判据单独跑（`#[ignore]`、按名点），
    // 本进程里后端经 `Child` 起的 adb、模拟器、判据自己的 adb 都照这个口连同一份，收尾停掉它。
    let adb_port = (15037..15137)
        .find(|p| std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok())
        .expect("15037–15136 里有一个空口");
    std::env::set_var("ANDROID_ADB_SERVER_PORT", adb_port.to_string());
    let (own, _data) = sandbox("android-live");
    let port = free_port();
    let reg = crate::home::Android {
        adb: sdk.adb.display().to_string(),
        serial: format!("emulator-{port}"),
    };
    let screen = ScreenUp(Some(rig::open_with(
        &own,
        "droid1",
        1024,
        1400,
        Some(reg.clone()),
    )));
    let live = screen.0.as_ref().expect("屏在");
    let facts = crate::home::find(&own, "droid1").expect("屏起好了");
    assert_eq!(facts.android, Some(reg), "事实里登记了安卓");
    let emu = start(&sdk, live.display, &facts.xauth, port);

    let booted =
        poll(|| (emu.adb(&["shell", "getprop", "sys.boot_completed"]).trim() == "1").then_some(()));
    assert!(
        booted.is_some(),
        "期限内没开完机；模拟器的输出：\n{}",
        emu.log()
    );

    // 屏截图（RFB）：模拟器窗口画上去了。
    let screen_shot = poll(|| {
        let s = futures_block(crate::look::shot(&own, "droid1", None)).ok()?;
        (colors(&s.path) > 1).then_some(s)
    });
    assert!(screen_shot.is_some(), "屏上一直是一整块同一个颜色");

    // 安卓截图：宽高与 `wm size` 一致。
    let shot = android::shot(&own, "droid1").await.expect("安卓截图");
    let wm = emu.adb(&["shell", "wm", "size"]);
    assert!(
        wm.contains(&format!("Physical size: {}x{}", shot.width, shot.height)),
        "wm size 说 {wm}，截图 {}x{}",
        shot.width,
        shot.height
    );
    assert!(Path::new(&shot.path).exists());

    // 控件树：至少一个节点。
    // 刚开完机界面还在换，uiautomator 那一瞬可能交不出树（`adb_failed`）：期限内问到一棵非空的为止。
    let tree = poll(|| {
        futures_block(android::tree(&own, "droid1"))
            .ok()
            .filter(|t| !t.is_empty())
    });
    assert!(tree.is_some(), "期限内没问到一棵非空的控件树");

    // 点：设置首页「Network & internet」⇒ 前台活动换了。
    emu.adb(&[
        "shell",
        "am",
        "start",
        "-W",
        "-a",
        "android.settings.SETTINGS",
    ]);
    let find = |text: &'static str| {
        let own = own.clone();
        move || {
            futures_block(android::tree(&own, "droid1"))
                .ok()?
                .into_iter()
                .find(|n| n.text == text)
        }
    };
    let net = poll(find("Network & internet")).expect("设置首页有 Network & internet");
    let before = emu.top_activity();
    let (x, y) = center(net.bounds);
    android::tap(&own, "droid1", x, y).await.expect("点");
    let changed = poll(|| {
        let now = emu.top_activity();
        (now != before).then_some(now)
    });
    assert!(changed.is_some(), "点了之后前台活动没变：{before}");

    // 打字：设置首页的搜索 ⇒ 输入框里出现 abc。
    emu.adb(&[
        "shell",
        "am",
        "start",
        "-W",
        "-S",
        "-a",
        "android.settings.SETTINGS",
    ]);
    let search = poll(find("Search Settings")).unwrap_or_else(|| {
        let seen = futures_block(android::tree(&own, "droid1")).unwrap_or_default();
        panic!("设置首页没有 Search Settings；树里有：{seen:?}")
    });
    let (x, y) = center(search.bounds);
    android::tap(&own, "droid1", x, y).await.expect("点搜索");
    poll(|| {
        futures_block(android::tree(&own, "droid1"))
            .ok()?
            .into_iter()
            .find(|n| n.class == "android.widget.EditText")
    })
    .unwrap_or_else(|| {
        let seen = futures_block(android::tree(&own, "droid1")).unwrap_or_default();
        panic!(
            "搜索页的输入框没出来；前台 {}；树里有：{seen:?}",
            emu.top_activity()
        )
    });
    android::type_text(&own, "droid1", "abc")
        .await
        .expect("打字");
    assert!(poll(find("abc")).is_some(), "控件树里没有文字是 abc 的节点");

    drop(emu);
    // 收屏：杀 x11vnc，屏进程收掉其余的、删家。
    drop(screen);
    assert!(crate::home::find(&own, "droid1").is_none(), "屏收了");
}

/// 在同步的轮询里跑一个异步的问（测试线程上另起一个当前线程的运行时）。
fn futures_block<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}
