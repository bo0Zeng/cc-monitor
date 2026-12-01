//! 屏那几条命令在这台的本体：开 · 关 · 列 · 在屏上起程序 · 看 · 截（可投给主人会话）· 动 · 等；安卓屏的截 · 点 · 打 · 读控件树。
//! 屏本身（屏进程 · 家 · RFB 客户端 · 接手门）住整包 `backend-screens`；这里只把它接成命令（入参 → 那一下 → 回包），
//! 在屏上起程序经 sessions 的公开面起一个托管终端。

use backend_screens as screens;
use cmd_wire::screens::{
    AndroidNode, AndroidShot, AndroidTree, ScreenActed, ScreenAction, ScreenButton, ScreenHands,
    ScreenHandsRow, ScreenLaunchReq, ScreenLook, ScreenOpenReq, ScreenRegion, ScreenReplayReq,
    ScreenReplayed, ScreenRow, ScreenShot, ScreenUntil,
};
use copy_core::copy_text;
use copy_core::said::Said;

use crate::platform::child::{Child, Deadline, Started};
use crate::platform::fs::Own;

pub mod task; // 操作者与派活：起 · 收操作者会话，screen-task · screen-task-done 的本体
pub mod watch; // 常驻盯屏：屏没了（不走 screen-close）就收它的操作者会话

/// 屏不在。
pub const NO_SCREEN: &str = "no_screen";
/// 屏没有主人会话（截图投不出去）。
pub const NO_OWNER: &str = "no_owner";
/// 要开安卓屏，这台 `/dev/kvm` 不可写。
pub const NO_KVM: &str = "no_kvm";
/// 开安卓屏要可写的那份设备（帧面开屏时传它）。
pub const KVM: &str = screens::android::KVM;
/// 起屏进程等它说起好了的期限。
const UP_WITHIN: Deadline = Deadline::secs(30);
/// 关屏等家没了的期限。
const DOWN_WITHIN_MS: u64 = 15_000;

fn no_screen(id: &str) -> Said {
    Said::new(NO_SCREEN, copy_text("beScreens.screen.none", &[("id", id)]))
}

/// 带码 · 带原话（原话进复制详情，不进那一句）。
fn coded(code: &str, said: String, raw: impl std::fmt::Display) -> Said {
    let mut s = Said::with_raw(said, raw);
    s.code = Some(code.to_string());
    s
}

fn row(own: &Own, f: screens::home::Facts) -> ScreenRow {
    let operator = task::operator_of(own, &f.id).map(|o| o.sid);
    ScreenRow {
        held: screens::hold::held(own, &f.id),
        size: copy_text(
            "beScreens.row.size",
            &[
                ("width", &f.width.to_string()),
                ("height", &f.height.to_string()),
            ],
        ),
        screen: f.id,
        display: f.display,
        width: f.width,
        height: f.height,
        owner: f.owner,
        operator,
        opened_ms: f.opened_ms,
    }
}

/// 这台此刻活着的屏。
pub fn list(own: &Own) -> Vec<ScreenRow> {
    screens::home::alive(own)
        .into_iter()
        .map(|f| row(own, f))
        .collect()
}

/// 起屏进程的那一串：`-- --screen-run <id> [宽x高] [owner=…] [adb=… serial=…]`。屏名 · 尺寸不合 ⇒ `bad_args`。
pub fn run_args(req: &ScreenOpenReq, id: &str) -> Result<Vec<String>, Said> {
    if !screens::home::id_ok(id) {
        return Err(Said::new(
            "bad_args",
            copy_text("beHosted.home.badId", &[("id", id)]),
        ));
    }
    let mut args = vec![
        "--".to_string(),
        screens::flag::RUN.to_string(),
        id.to_string(),
    ];
    if let Some(size) = &req.size {
        if screens::run::size_of(size).is_none() {
            return Err(Said::new(
                "bad_args",
                copy_text("beScreens.open.badSize", &[("size", size)]),
            ));
        }
        args.push(size.clone());
    }
    if let Some(owner) = &req.owner {
        args.push(format!("owner={owner}"));
    }
    if let Some(a) = &req.android {
        if !std::path::Path::new(&a.adb).is_absolute() || a.serial.is_empty() {
            return Err(Said::new(
                "bad_args",
                copy_text("beScreens.android.badAdb", &[]),
            ));
        }
        args.push(format!("adb={}", a.adb));
        args.push(format!("serial={}", a.serial));
    }
    Ok(args)
}

/// 开一块屏：缺开屏要的程序（照 `path` 那一份 PATH）⇒ `no_screen_tools`（原话列出缺的）；登记了安卓、`kvm` 那份设备不可写 ⇒ `no_kvm`；
/// 起屏进程（脱离），等它说起好了。
pub fn open(
    own: &Own,
    req: &ScreenOpenReq,
    now_ms: u64,
    path: Option<&std::ffi::OsStr>,
    kvm: &std::path::Path,
) -> Result<ScreenRow, Said> {
    let missing = screens::run::missing_tools(path);
    if !missing.is_empty() {
        return Err(Said::new(
            screens::run::NO_TOOLS,
            copy_text(
                "beScreens.open.noTools",
                &[("missing", &missing.join(&copy_text("kit.text.sep", &[])))],
            ),
        ));
    }
    if req.android.is_some() && !screens::android::kvm_ok(kvm) {
        return Err(Said::new(
            NO_KVM,
            copy_text(
                "beScreens.android.noKvm",
                &[("dev", &kvm.display().to_string())],
            ),
        ));
    }
    let id = req.name.clone().unwrap_or_else(|| format!("s{now_ms}"));
    let args = run_args(req, &id)?;
    let me = std::env::current_exe().map_err(|e| {
        coded(
            "failed",
            copy_text("beScreens.open.notUp", &[("id", &id)]),
            e,
        )
    })?;
    #[expect(
        clippy::disallowed_methods,
        reason = "开屏：脱离起本二进制自己当屏进程（`-- --screen-run …`）；屏进程只写它自己的家与 X 的锁文件"
    )]
    let started = Child::new(&me).args(&args).detach_until_ready(UP_WITHIN);
    match started {
        Ok(Started::Ready { .. }) => {}
        Ok(other) => {
            let why = other.not_up(UP_WITHIN).unwrap_or_default();
            return Err(coded(
                "failed",
                copy_text("beScreens.open.notUp", &[("id", &id)]),
                why,
            ));
        }
        Err(e) => {
            return Err(coded(
                "failed",
                copy_text("beScreens.open.notUp", &[("id", &id)]),
                e,
            ))
        }
    }
    screens::home::find(own, &id)
        .map(|f| row(own, f))
        .ok_or_else(|| no_screen(&id))
}

/// 关一块屏：给屏进程 SIGTERM，等家没了。
pub fn close(own: &Own, id: &str) -> Result<(), Said> {
    let facts = screens::home::find(own, id).ok_or_else(|| no_screen(id))?;
    // 发信号之前核一下那个 pid 还是这块屏的屏进程（命令行里有 `--screen-run <id>`）：屏进程刚退、pid 被别的进程拿去时不误杀。
    let run = format!("{} {id}", screens::flag::RUN);
    let ours = crate::platform::proc::proc_cmdline(facts.pid).is_some_and(|c| c.contains(&run));
    if !ours {
        return if gone_within(own, id, DOWN_WITHIN_MS) {
            Ok(())
        } else {
            Err(no_screen(id))
        };
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "关屏：给屏进程发 SIGTERM（`kill -TERM <pid>`，pid 是屏自己写进事实的那一个，家的锁还有人攥着才走到这里）"
    )]
    let sent = Child::new("kill")
        .args(["-TERM", &facts.pid.to_string()])
        .run(Deadline::secs(5));
    sent.map_err(|e| {
        coded(
            "failed",
            copy_text("beScreens.close.failed", &[("id", id)]),
            e,
        )
    })?;
    if gone_within(own, id, DOWN_WITHIN_MS) {
        Ok(())
    } else {
        Err(Said::new(
            "failed",
            copy_text("beScreens.close.stuck", &[("id", id)]),
        ))
    }
}

/// 等这块屏的家没了（盯 `screens/` 那一层）。
fn gone_within(own: &Own, id: &str, within_ms: u64) -> bool {
    let Ok(layer) = screens::home::screens_dir(own) else {
        return true;
    };
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let _w = crate::platform::watch_file::watch(
        &[(layer.as_path().to_path_buf(), true)],
        |_| true,
        "screen-close",
        move |_| {
            use copy_core::Discard as _;
            tx.send(()).discard(copy_core::Why::PeerGone);
        },
    );
    let Some(until) = crate::platform::child::Until::after(Deadline::millis(within_ms)) else {
        return screens::home::find(own, id).is_none();
    };
    loop {
        if screens::home::find(own, id).is_none() {
            return true;
        }
        let left = until.left_ms();
        if left == 0 {
            return false;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "关屏等家没了的有界等待：盯着那一层，一有动静就再看一眼，期限到就止（不是节拍）"
        )]
        let heard = rx.recv_timeout(std::time::Duration::from_millis(left));
        if heard.is_err() {
            return screens::home::find(own, id).is_none();
        }
    }
}

/// 在屏上起程序要垫在 argv 前面的那一段：`env DISPLAY=:<n> GTK_MODULES=gail:atk-bridge [DBUS_SESSION_BUS_ADDRESS=…]`。
pub fn launch_argv(facts: &screens::home::Facts, argv: &[String]) -> Vec<String> {
    // 只开到这块屏上：摘掉 Wayland、GTK · Qt 指定走 X；屏没起自己的总线时摘掉继承来的那一条（单实例程序不会把窗口交给真桌面上那一个）。
    let mut v = vec![
        "env".to_string(),
        "-u".to_string(),
        "WAYLAND_DISPLAY".to_string(),
    ];
    if facts.bus.is_empty() {
        v.extend(["-u".to_string(), "DBUS_SESSION_BUS_ADDRESS".to_string()]);
    }
    v.extend([
        format!("DISPLAY=:{}", facts.display),
        "GDK_BACKEND=x11".to_string(),
        "QT_QPA_PLATFORM=xcb".to_string(),
        "GTK_MODULES=gail:atk-bridge".to_string(),
        // 无障碍树：Chromium 系 · Qt 默认不建，录语义与控件清单要它（AT-SPI 经屏的会话总线读）。
        "ACCESSIBILITY_ENABLED=1".to_string(),
        "QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1".to_string(),
    ]);
    if !facts.xauth.is_empty() {
        v.push(format!("XAUTHORITY={}", facts.xauth));
    }
    if !facts.bus.is_empty() {
        v.push(format!("DBUS_SESSION_BUS_ADDRESS={}", facts.bus));
    }
    // `--` 之后才是程序：argv[0] 带 `=` 或以 `-` 打头也不会被 env 当成赋值或选项。
    v.push("--".to_string());
    v.extend(argv.iter().cloned());
    v
}

/// 在屏上起一个程序：经 sessions 的公开面起一个托管终端，交回它的名。
pub fn launch(own: &Own, req: &ScreenLaunchReq, now_ms: u64) -> Result<String, Said> {
    let facts = screens::home::find(own, &req.screen).ok_or_else(|| no_screen(&req.screen))?;
    if req.argv.is_empty() {
        return Err(Said::new(
            "bad_args",
            copy_text("beScreens.launch.noArgv", &[]),
        ));
    }
    let name = format!("{}-{now_ms}", req.screen);
    crate::sessions::public::open_hosted(
        &name,
        req.cwd.as_deref(),
        None,
        &launch_argv(&facts, &req.argv),
    )?;
    Ok(name)
}

fn region_of(r: ScreenRegion) -> screens::look::Region {
    screens::look::Region {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

fn shot_of(s: screens::look::Shot) -> ScreenShot {
    ScreenShot {
        path: s.path,
        width: s.width,
        height: s.height,
        given: false,
    }
}

/// 截一张。
pub async fn shot(own: &Own, id: &str, region: Option<ScreenRegion>) -> Result<ScreenShot, Said> {
    screens::look::shot(own, id, region.map(region_of))
        .await
        .map(shot_of)
}

/// 截一张、投给这块屏的主人会话（事实里的 `owner`）：`put(会话, 那一句)` 是投句那一下（帧面交 sessions 公开面的 `put_here`）。
/// 截图先落盘；没有主人 ⇒ `no_owner`（截图照留）。
pub async fn give(
    own: &Own,
    id: &str,
    region: Option<ScreenRegion>,
    put: impl Fn(&str, &str) -> Result<(), Said>,
) -> Result<ScreenShot, Said> {
    let mut s = shot(own, id, region).await?;
    let owner = screens::home::find(own, id)
        .map(|f| f.owner)
        .unwrap_or_default();
    if owner.is_empty() {
        return Err(Said::new(
            NO_OWNER,
            copy_text("beScreens.shot.noOwner", &[("id", id)]),
        ));
    }
    put(
        &owner,
        &copy_text("beScreens.shot.given", &[("id", id), ("path", &s.path)]),
    )?;
    s.given = true;
    Ok(s)
}

/// 看一眼：整屏截图 · 有没有人持有。
pub async fn look(own: &Own, id: &str) -> Result<ScreenLook, Said> {
    let s = shot(own, id, None).await?;
    let seen = screens::hands::look(own, id).await?;
    Ok(ScreenLook {
        shot: s,
        held: screens::hold::held(own, id),
        adapter: seen.adapter,
        widgets: seen.rows,
    })
}

/// 线上那一下 → 屏本体的那一下。`at`：按编号找到的那一点（盖掉动作里的坐标；拖是起点）。
/// 点 · 滚既没给编号也没给坐标 ⇒ `bad_args`（不默认点左上角）。
pub fn act_of(a: &ScreenAction, at: Option<(u16, u16)>) -> Result<screens::act::Act, Said> {
    use screens::act::{Act, Button};
    let point = |x: &Option<u16>, y: &Option<u16>| match (at, *x, *y) {
        (Some(p), _, _) => Ok(p),
        (None, Some(x), Some(y)) => Ok((x, y)),
        _ => Err(Said::new(
            "bad_args",
            copy_text("beScreens.act.noPoint", &[]),
        )),
    };
    Ok(match a {
        ScreenAction::Click {
            x,
            y,
            button,
            double,
        } => {
            let (x, y) = point(x, y)?;
            Act::Click {
                x,
                y,
                button: match button {
                    ScreenButton::Left => Button::Left,
                    ScreenButton::Middle => Button::Middle,
                    ScreenButton::Right => Button::Right,
                },
                double: *double,
            }
        }
        ScreenAction::Drag { x, y, to_x, to_y } => Act::Drag {
            from: at.unwrap_or((*x, *y)),
            to: (*to_x, *to_y),
        },
        ScreenAction::Scroll { x, y, down, steps } => {
            let (x, y) = point(x, y)?;
            Act::Scroll {
                x,
                y,
                down: *down,
                steps: *steps,
            }
        }
        ScreenAction::Keys { keys } => Act::Keys(keys.clone()),
        ScreenAction::Type { text } => Act::Type(text.clone()),
    })
}

/// 这一下落在哪：给了 `#编号` ⇒ 上一次 `screen-look` 那个框的中心；没有这一号 ⇒ `no_target`。
pub fn resolve_act(
    own: &Own,
    id: &str,
    target: Option<&str>,
    a: &ScreenAction,
) -> Result<screens::act::Act, Said> {
    let at = match target {
        None => None,
        Some(t) => Some(screens::hands::point_of(own, id, t).ok_or_else(|| {
            Said::new(
                "no_target",
                copy_text("beScreens.act.noTarget", &[("target", t)]),
            )
        })?),
    };
    act_of(a, at)
}

/// 动一下（先过接手门；找 xdotool 照 `path` 那一份 PATH），回效果：画面变了的那一块 · 稳了没有 · 焦点落在哪个控件。
pub async fn act(
    own: &Own,
    id: &str,
    target: Option<&str>,
    a: &ScreenAction,
    path: Option<&std::ffi::OsStr>,
) -> Result<ScreenActed, Said> {
    if screens::home::find(own, id).is_none() {
        return Err(no_screen(id));
    }
    let act = resolve_act(own, id, target, a)?;
    let seen = screens::act::act_seen(own, id, &act, path).await?;
    Ok(ScreenActed {
        changed: seen.changed.map(|r| ScreenRegion {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }),
        settled: seen.settled,
        focus: screens::hands::focus(own, id).await,
    })
}

/// `screen-hands`：这块屏人录下的几份（给 `n` 只列那一份）。
pub fn hands(own: &Own, id: &str, n: Option<u32>) -> Result<ScreenHands, Said> {
    if screens::home::find(own, id).is_none() {
        return Err(no_screen(id));
    }
    let hands = screens::hands::list(own, id, n)
        .into_iter()
        .map(|r| ScreenHandsRow {
            n: r.n,
            steps: u32::try_from(r.steps).unwrap_or(u32::MAX),
            params: r.params,
            steps_path: r.steps_path,
            sop_path: r.sop_path,
            closed: r.closed,
            delivered: r.delivered,
        })
        .collect();
    Ok(ScreenHands { hands })
}

/// `screen-replay`：照第 n 份回放。
pub async fn replay(own: &Own, req: &ScreenReplayReq) -> Result<ScreenReplayed, Said> {
    use screens::hands::replay::Replayed;
    let got = screens::hands::replay(
        own,
        &req.screen,
        req.hands,
        &req.params,
        req.from,
        req.until,
    )
    .await?;
    Ok(match got {
        Replayed::Done { steps } => ScreenReplayed::Done { steps },
        Replayed::Stuck {
            step,
            why,
            shot,
            widgets,
            candidates,
        } => ScreenReplayed::Stuck {
            step,
            why: why.code().to_string(),
            shot,
            widgets,
            candidates,
        },
        Replayed::Paused { step } => ScreenReplayed::Paused { step },
    })
}

/// 安卓：截一张设备截图（存进家的 `shots/`），回路径与宽高。
pub async fn android_shot(own: &Own, id: &str) -> Result<AndroidShot, Said> {
    let s = screens::android::shot(own, id).await?;
    Ok(AndroidShot {
        path: s.path,
        width: s.width,
        height: s.height,
    })
}

/// 安卓：在设备像素 (x, y) 点一下（有人接手 ⇒ `held_elsewhere`）。
pub async fn android_tap(own: &Own, id: &str, x: u32, y: u32) -> Result<(), Said> {
    screens::android::tap(own, id, x, y).await
}

/// 安卓：打一段字（只收可打印 ASCII；有人接手 ⇒ `held_elsewhere`）。
pub async fn android_type(own: &Own, id: &str, text: &str) -> Result<(), Said> {
    screens::android::type_text(own, id, text).await
}

/// 安卓：读控件树。
pub async fn android_tree(own: &Own, id: &str) -> Result<AndroidTree, Said> {
    let nodes = screens::android::tree(own, id).await?;
    Ok(AndroidTree {
        nodes: nodes
            .into_iter()
            .map(|n| AndroidNode {
                text: n.text,
                id: n.id,
                desc: n.desc,
                class: n.class,
                bounds: n.bounds,
                clickable: n.clickable,
            })
            .collect(),
    })
}

/// 起会话用的那一份 PATH（找开屏要的程序 · xdotool 都照它）。
pub fn session_path() -> Option<std::ffi::OsString> {
    crate::platform::shell::probe_path().map(std::ffi::OsString::from)
}

#[cfg(test)]
#[path = "../../../../tests/backend/screens/commands_tests.rs"]
mod tests;

/// 等：到了 ⇒ `Ok`；到期 ⇒ `timed_out`。
pub async fn wait(
    own: &Own,
    id: &str,
    until: &ScreenUntil,
    within_ms: Option<u64>,
) -> Result<(), Said> {
    use screens::look::{Waited, QUIET_DEFAULT_MS, TOLERANCE_DEFAULT, WAIT_DEFAULT_MS};
    let within = within_ms.unwrap_or(WAIT_DEFAULT_MS);
    let got = match until {
        ScreenUntil::Stable { quiet_ms } => {
            screens::look::wait_stable(own, id, quiet_ms.unwrap_or(QUIET_DEFAULT_MS), within)
                .await?
        }
        ScreenUntil::Like { image, tolerance } => {
            let cap = cap_core::Cap {
                bytes: 64 << 20,
                over: cap_core::Over::Reject,
            };
            let png = crate::platform::fs::Ro::read_capped(image, cap)?;
            screens::look::wait_like(
                own,
                id,
                &png,
                tolerance.unwrap_or(TOLERANCE_DEFAULT),
                within,
            )
            .await?
        }
    };
    match got {
        Waited::Met => Ok(()),
        Waited::TimedOut => Err(Said::new(
            "timed_out",
            copy_text("beScreens.wait.timedOut", &[("id", id)]),
        )),
    }
}
