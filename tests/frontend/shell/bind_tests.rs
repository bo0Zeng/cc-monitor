use super::*;
use crate::platform::console::{
    helper_argv, helper_request, look_line, parse_looks, parse_tab, refused_by, tab_line,
    window_of_console, ConsoleLook, HelperRequest,
};

/// 根在 `dir` 的数据目录句柄（经 `CCM_DATA_DIR` 喂成它；真数据目录不碰）。
fn own_in(dir: &Path) -> OwnState {
    let dir = dir.to_path_buf();
    OwnState::issue_with(&|k| {
        (k == crate::config::DATA_DIR_ENV).then(|| dir.clone().into_os_string())
    })
    .expect("临时目录是绝对路径")
}

#[test]
fn hwnd_entry_roundtrip() {
    let e = HwndEntry {
        ps_pid: 9692,
        hwnd: 0x12345,
        owner_pid: 37684,
        owner_proc_start: 132456789012345678,
        ps_proc_start: "639150434950992340".to_string(),
        title_at_bind: "✳ Claude Code".to_string(),
        registered_at: 1716393600000,
    };
    let s = serde_json::to_string(&e).unwrap();
    let parsed: HwndEntry = serde_json::from_str(&s).unwrap();
    assert_eq!(parsed, e);
}

/// 本机后端那一格成品原样反序列化（`start` 那一格本进程不用）：ssh → powershell → Windows Terminal。
fn ssh_chain() -> Vec<ChainLink> {
    serde_json::from_value(serde_json::json!([
        { "pid": 700, "name": "ssh.exe", "start": 4000 },
        { "pid": 600, "name": "powershell.exe", "start": 3000 },
        { "pid": 500, "name": "WindowsTerminal.exe", "start": 2000 },
    ]))
    .unwrap()
}

/// 窗口枚举的替身：pid ⇒ 它名下的可见顶层窗口（标题照句柄现编：`win 0x22`）。
fn wins(table: &'static [(u32, &'static [isize])]) -> impl Fn(u32) -> Vec<TopWindow> {
    move |pid: u32| {
        table
            .iter()
            .find(|(p, _)| *p == pid)
            .map(|(_, w)| {
                w.iter()
                    .map(|&hwnd| TopWindow {
                        hwnd,
                        title: format!("win {hwnd:#x}"),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// 候选窗口的期望值：属主 Windows Terminal（500）、标题照 [`wins`] 那样编。
fn candidate(hwnd: isize, start: u64) -> cmd_wire::front::FrontWindow {
    cmd_wire::front::FrontWindow {
        title: format!("win {hwnd:#x}"),
        program: "WindowsTerminal.exe".into(),
        hwnd: hwnd as i64,
        pid: 500,
        start: start.to_string(),
    }
}

fn found(hwnd: isize, owner_pid: u32, owner_proc_start: u64) -> FoundWindow {
    FoundWindow {
        hwnd,
        owner_pid,
        owner_proc_start,
    }
}

/// 「这一级显示在哪个窗口」的替身：只有 `pid` 那一级认得出，是窗口 `hwnd`（属主 `owner`）；别的级读到 `rest`。
fn shown_at(pid: u32, hwnd: isize, owner: u32, rest: Look) -> impl Fn(u32) -> Look {
    move |p: u32| {
        if p == pid {
            Look::Window(found(hwnd, owner, 777))
        } else {
            rest.clone()
        }
    }
}

fn known_at(pid: u32, hwnd: isize, owner: u32) -> impl Fn(u32) -> Look {
    shown_at(pid, hwnd, owner, Look::Denied)
}

/// 每一级都读到同一个样子。
fn every(l: Look) -> impl Fn(u32) -> Look {
    move |_| l.clone()
}

fn not_elevated(_: u32) -> bool {
    false
}

fn by_console(w: FoundWindow, pid: u32) -> Pick {
    Pick {
        window: w,
        via: Via::Shown(pid),
    }
}

fn by_owner(w: FoundWindow, elevated: bool) -> Pick {
    Pick {
        window: w,
        via: Via::Owner { elevated },
    }
}

/// 握手表里的一条（Linux bash / zsh 接入块那一份）：shell `ps_pid` 登记了窗口 `hwnd`（属主 `owner_pid`）。
fn entry(ps_pid: u32, hwnd: isize, owner_pid: u32) -> HwndEntry {
    HwndEntry {
        ps_pid,
        hwnd,
        owner_pid,
        owner_proc_start: 777,
        ps_proc_start: "639150434950992340".to_string(),
        title_at_bind: format!("ccm-bind-{ps_pid}-abcd1234"),
        registered_at: 1716393600000,
    }
}

/// ★ 那一幕（两个 Windows Terminal 窗口、从标签栏 resume 的远端会话、PowerShell 没登记）：
/// 链上开着连接的 ssh.exe 认得出它显示在哪个窗口（它的控制台挂在那个 Windows Terminal 窗口下）⇒ 就是那个窗口，
/// 不管 Windows Terminal 开着几个窗口、不要任何登记；记下是哪一级认出的（切标签页要借它的控制台）。
#[test]
fn the_window_showing_the_ssh_console_is_named_even_when_the_terminal_has_several() {
    let chain = ssh_chain();
    assert_eq!(
        pick_chain_window(
            &chain,
            known_at(700, 0x33, 500),
            wins(&[(500, &[0x22, 0x33])]),
            |_| 0,
            not_elevated
        ),
        Ok(by_console(found(0x33, 500, 777), 700))
    );
    // 开着连接的那一级认不出、外面那个 PowerShell 认得出 ⇒ 外面那个（同一个窗口）。
    assert_eq!(
        pick_chain_window(
            &chain,
            known_at(600, 0x22, 500),
            wins(&[(500, &[0x22, 0x33])]),
            |_| 0,
            not_elevated
        ),
        Ok(by_console(found(0x22, 500, 777), 600))
    );
}

/// 链上哪一级都认不出它显示在哪：沿进程链从下往上，第一个有可见顶层窗口的进程 —— 恰好一个 ⇒ 它；好几个 ⇒ 分不清（不挑）；
/// 整条链都没有 ⇒ 没有窗口（说开着连接的那个程序）。
#[test]
fn without_a_known_window_the_window_is_the_first_one_up_the_chain_and_only_if_it_is_alone() {
    let chain = ssh_chain();
    let start = |pid: u32| u64::from(pid) * 10;
    assert_eq!(
        pick_chain_window(
            &chain,
            every(Look::Denied),
            wins(&[(500, &[0x22])]),
            start,
            not_elevated
        ),
        Ok(by_owner(found(0x22, 500, 5000), false))
    );
    assert_eq!(
        pick_chain_window(
            &chain,
            every(Look::Denied),
            wins(&[(500, &[0x22])]),
            start,
            |p| p == 500
        ),
        Ok(by_owner(found(0x22, 500, 5000), true)),
        "属主那一级只有一个窗口 ⇒ 照旧拉它，记下它是提权的（标签页切不了）"
    );
    let two = pick_chain_window(
        &chain,
        every(Look::Denied),
        wins(&[(500, &[0x22, 0x33])]),
        start,
        not_elevated,
    )
    .unwrap_err();
    assert_eq!(
        two,
        FrontOutcome::Several {
            program: "WindowsTerminal.exe".into(),
            windows: vec![candidate(0x22, 5000), candidate(0x33, 5000)],
            why: SeveralWhy::ConsoleUnreachable,
        },
        "分不清 ⇒ 候选窗口逐个交出：标题 · 属主程序 · 指纹（句柄 · 属主进程号 · 属主起始时刻）"
    );
    let nowin =
        pick_chain_window(&chain, every(Look::Denied), wins(&[]), start, not_elevated).unwrap_err();
    assert_eq!(
        nowin,
        FrontOutcome::NoWindow {
            program: "ssh.exe".into()
        }
    );
}

/// ★ 分不清时说出为什么，按链上读到的样子判（读法是参数）：
/// - 有一级是「没登记」（Linux：握手表里没有它）⇒ 未登记；
/// - 终端那一级是提权的（借不到它名下的控制台）⇒ 提权；
/// - 有一级借控制台被拒 ⇒ 读不到本会话的控制台；
/// - 都借到了却不在任何可见窗口里 / 都没有控制台 ⇒ 这个程序不提供控制台（不把伪控制台挂到自己窗口下的程序，如 VS Code）。
#[test]
fn several_windows_say_why_the_console_did_not_name_one() {
    let chain = ssh_chain();
    let two = wins(&[(500, &[0x22, 0x33])]);
    let why = |look: &dyn Fn(u32) -> Look, elevated: &dyn Fn(u32) -> bool| match pick_chain_window(
        &chain,
        look,
        &two,
        |_| 0,
        elevated,
    ) {
        Err(FrontOutcome::Several { why, .. }) => why,
        other => panic!("应当分不清：{other:?}"),
    };
    assert_eq!(
        why(&every(Look::Unregistered), &not_elevated),
        SeveralWhy::Unregistered
    );
    assert_eq!(
        why(&every(Look::Denied), &|p| p == 500),
        SeveralWhy::Elevated
    );
    assert_eq!(
        why(&every(Look::Denied), &not_elevated),
        SeveralWhy::ConsoleUnreachable
    );
    assert_eq!(
        why(
            &|p| if p == 700 {
                Look::Denied
            } else {
                Look::NoConsole
            },
            &not_elevated
        ),
        SeveralWhy::ConsoleUnreachable
    );
    assert_eq!(
        why(&every(Look::Hidden), &not_elevated),
        SeveralWhy::Foreign
    );
    assert_eq!(
        why(&every(Look::NoConsole), &not_elevated),
        SeveralWhy::Foreign
    );
    // 提权只问终端那一级（链上别的级提权不算）。
    assert_eq!(
        why(&every(Look::Denied), &|p| p == 700),
        SeveralWhy::ConsoleUnreachable
    );
    assert_eq!(
        serde_json::to_value(FrontOutcome::Several {
            program: "WindowsTerminal.exe".into(),
            windows: vec![candidate(0x22, 5000)],
            why: SeveralWhy::ConsoleUnreachable
        })
        .unwrap(),
        serde_json::json!({ "kind": "several", "program": "WindowsTerminal.exe",
            "windows": [{ "title": "win 0x22", "program": "WindowsTerminal.exe", "hwnd": 0x22, "pid": 500, "start": "5000" }],
            "why": "console-unreachable" })
    );
}

/// ★ 终端窗口的属主以上的进程不在这个窗口里：Windows Terminal 是从某个认得出窗口的 PowerShell 里打开的，
/// 那个 PowerShell 显示在它自己那个窗口 ⇒ 不拿来用；这条连接这一侧谁都认不出、终端开着两个窗口 ⇒ 照实说分不清。
#[test]
fn a_known_window_above_the_terminal_window_is_not_this_window() {
    let chain: Vec<ChainLink> = serde_json::from_value(serde_json::json!([
        { "pid": 700, "name": "ssh.exe", "start": 4000 },
        { "pid": 650, "name": "pwsh.exe", "start": 3500 },
        { "pid": 500, "name": "WindowsTerminal.exe", "start": 2000 },
        { "pid": 400, "name": "powershell.exe", "start": 1000 },
    ]))
    .unwrap();
    let said = pick_chain_window(
        &chain,
        known_at(400, 0x99, 300),
        wins(&[(500, &[0x22, 0x33])]),
        |_| 0,
        not_elevated,
    )
    .unwrap_err();
    assert!(
        matches!(&said, FrontOutcome::Several { program, .. } if program == "WindowsTerminal.exe"),
        "{said:?}"
    );
}

/// ★ 握手表里那一条不作数就不用：登记的 shell 已经不是此刻这个进程（起始时刻对不上 / 读不到）、或那个窗口不作数了。
#[test]
fn a_registration_that_fails_its_check_is_not_used() {
    let e = entry(600, 0x33, 500);
    let ok = |_: &FoundWindow| true;
    assert!(registration_holds(&e, Some(639150434950992340), ok));
    assert!(!registration_holds(&e, Some(639150434950992341), ok));
    assert!(!registration_holds(&e, None, ok));
    assert!(!registration_holds(&e, Some(639150434950992340), |_| false));
}

/// ★ 本机会话与远端会话同一条规则：本机后端交来的链（本机会话从 tmux 客户端 · 它自己起）沿链认窗口；
/// claude 不是 shell 的直接子进程（中间隔着 ccm）⇒ 往上走到认得出窗口的那一级；整条链都没有窗口 ⇒ 真在后台（不另分本机那一种）。
#[test]
fn a_local_session_is_found_up_the_same_chain_rule() {
    let chain: Vec<ChainLink> = serde_json::from_value(serde_json::json!([
        { "pid": 900, "name": "claude.exe", "start": 9 },
        { "pid": 810, "name": "ccm.exe", "start": 8 },
        { "pid": 600, "name": "powershell.exe", "start": 6 },
        { "pid": 500, "name": "WindowsTerminal.exe", "start": 5 },
    ]))
    .unwrap();
    assert_eq!(
        pick_chain_window(
            &chain,
            known_at(900, 0x33, 500),
            wins(&[(500, &[0x22, 0x33])]),
            |_| 0,
            not_elevated
        ),
        Ok(by_console(found(0x33, 500, 777), 900))
    );
    assert_eq!(
        pick_chain_window(
            &chain,
            every(Look::NoConsole),
            wins(&[]),
            |_| 0,
            not_elevated
        ),
        Err(FrontOutcome::NoWindow {
            program: "claude.exe".into()
        })
    );
}

/// ★ 一条命令的先后：先按窗口标签找（对上 ⇒ 那一次的结局，不再沿链）；没对上 ⇒ 沿链；链也空 ⇒ `None`（界面摆后端那条原因）。
/// 这台切不了（Wayland · 不支持）⇒ 有东西可找时照实说，什么都没得找时也是 `None`。
#[test]
fn one_command_tries_the_labels_then_the_chain() {
    let labels = vec!["600-639150434950992340".to_string()];
    let chain = ssh_chain();
    let hit = |_: &[String]| Some(FrontOutcome::Switched);
    let miss = |_: &[String]| None;
    let walked = |c: &[ChainLink]| FrontOutcome::NoWindow {
        program: c[0].name.clone(),
    };
    let not_walked = |_: &[ChainLink]| -> FrontOutcome { panic!("按标签对上了还去沿链") };
    assert_eq!(
        front_by(&labels, &chain, None, hit, not_walked),
        Some(FrontOutcome::Switched)
    );
    assert_eq!(
        front_by(&labels, &chain, None, miss, walked),
        Some(FrontOutcome::NoWindow {
            program: "ssh.exe".into()
        })
    );
    assert_eq!(front_by(&labels, &[], None, miss, walked), None);
    assert_eq!(front_by(&[], &[], None, hit, walked), None);
    let wayland = FrontOutcome::DesktopWontSwitch {
        desktop: "GNOME".into(),
    };
    assert_eq!(
        front_by(&labels, &chain, Some(wayland.clone()), hit, walked),
        Some(wayland.clone())
    );
    assert_eq!(front_by(&[], &[], Some(wayland), hit, walked), None);
}

/// ★ 「切过去了」要核过前台：系统答应了、此刻前台也确实是它 ⇒ 切过去了；答应了前台却是别的窗口（真机见过）/ 读不到 ⇒
/// 系统不许抢前台（它在任务栏闪）；不答应 ⇒ 同上，不去读前台。
#[test]
fn switched_means_the_window_really_is_in_front() {
    assert_eq!(landed(true, || Some(0x33), 0x33), FrontOutcome::Switched);
    assert_eq!(landed(true, || Some(0x44), 0x33), FrontOutcome::Refused);
    assert_eq!(landed(true, || None, 0x33), FrontOutcome::Refused);
    assert_eq!(
        landed(false, || panic!("没答应就不读前台"), 0x33),
        FrontOutcome::Refused
    );
}

/// ★ 那台回显的窗口标签（`<进程号>-<起始时刻>`）⇒ 那个进程显示在哪个窗口：标签里的起始时刻要与此刻那个进程的对得上（进程号被复用不认）；
/// 几个标签按交来的顺序，第一个对上的就是它；形状不对 / 认不出 ⇒ 没有（接着沿链）。
#[test]
fn a_window_label_names_the_shell_window_only_when_its_start_time_matches() {
    let start = |pid: u32| match pid {
        600 => Some(639150434950992340),
        601 => Some(5),
        _ => None,
    };
    let ls = |v: &[&str]| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
    let hit = labeled_window(
        &ls(&["601-639150434950992340", "600-639150434950992340"]),
        start,
        |p| (p == 600 || p == 601).then(|| found(0x33, 500, 777)),
    );
    assert_eq!(hit, Some(found(0x33, 500, 777)));
    for bad in [
        "600-639150434950992341",
        "602-639150434950992340",
        "600",
        "x-639150434950992340",
    ] {
        assert_eq!(
            labeled_window(&ls(&[bad]), start, |_| Some(found(1, 1, 1))),
            None,
            "{bad}"
        );
    }
    assert_eq!(labeled_window(&[], start, |_| Some(found(1, 1, 1))), None);
}

/// ★ 「这个进程显示在哪个窗口」在控制台那一侧的规则（读法是参数）：控制台窗口有属主（Windows Terminal 那种伪控制台窗口，
/// 属主就是承载那个标签的终端窗口）⇒ 属主；没有属主 ⇒ 控制台窗口自己（经典控制台）；那个窗口不可见 ⇒ 隐藏；
/// 句柄为 0 ⇒ 没有控制台。借不到：被拒（错误码 5）⇒ 不给借；别的错误码 ⇒ 没有。
#[test]
fn a_console_is_shown_in_its_owner_window_or_in_itself() {
    let vis = |h: isize| h != 0x404;
    assert_eq!(
        window_of_console(0x101, |_| 0x202, vis),
        ConsoleLook::Shown(0x202)
    );
    assert_eq!(
        window_of_console(0x101, |_| 0, vis),
        ConsoleLook::Shown(0x101)
    );
    assert_eq!(window_of_console(0x404, |_| 0, vis), ConsoleLook::Hidden);
    assert_eq!(
        window_of_console(0x101, |_| 0x404, vis),
        ConsoleLook::Hidden
    );
    assert_eq!(window_of_console(0, |_| 0x202, vis), ConsoleLook::None);
    assert_eq!(refused_by(5), ConsoleLook::Denied);
    assert_eq!(refused_by(6), ConsoleLook::None);
    assert_eq!(refused_by(87), ConsoleLook::None);
}

/// ★ 每级都要先问「它显示在哪」再看它名下的窗口：一个进程（如 Windows Terminal）名下有窗口，却也认得出它自己在哪 ⇒ 用认出的那个。
#[test]
fn a_known_window_wins_over_the_owners_window_list() {
    let chain: Vec<ChainLink> = serde_json::from_value(serde_json::json!([
        { "pid": 500, "name": "WindowsTerminal.exe", "start": 0 },
    ]))
    .unwrap();
    assert_eq!(
        pick_chain_window(
            &chain,
            known_at(500, 0x33, 500),
            wins(&[(500, &[0x22, 0x33])]),
            |_| 0,
            not_elevated
        ),
        Ok(by_console(found(0x33, 500, 777), 500))
    );
}

/// ★ 会话由环境认：说了 Wayland 或挂着 `$WAYLAND_DISPLAY` ⇒ Wayland（哪怕也有 `$DISPLAY`：那是 Xwayland）；只有 `$DISPLAY` ⇒ X11；都没有 / 空串 ⇒ 不支持。
#[cfg(not(windows))]
#[test]
fn the_display_session_is_read_from_the_environment() {
    use crate::platform::hwnd::{session_from, DisplaySession as S};
    let wl = |d: &str| S::Wayland { desktop: d.into() };
    assert_eq!(
        session_from(Some("x11"), None, Some(":0"), Some("XFCE")),
        S::X11
    );
    assert_eq!(session_from(None, None, Some(":100"), None), S::X11);
    assert_eq!(
        session_from(
            Some("wayland"),
            Some("wayland-0"),
            Some(":0"),
            Some("GNOME")
        ),
        wl("GNOME")
    );
    assert_eq!(
        session_from(None, Some("wayland-1"), Some(":1"), Some("KDE")),
        wl("KDE")
    );
    assert_eq!(session_from(Some("wayland"), None, None, None), wl(""));
    assert_eq!(
        session_from(Some("wayland"), None, None, Some("ubuntu:GNOME")),
        wl("GNOME")
    );
    assert_eq!(
        session_from(Some("tty"), Some(""), Some(""), None),
        S::Unsupported
    );
    assert_eq!(session_from(None, None, None, None), S::Unsupported);
}

/// ★ Windows · X11 走得通；Wayland 照实说切不了（带桌面名）；别的不支持。
#[test]
fn each_session_kind_says_whether_front_can_work() {
    use crate::platform::hwnd::DisplaySession as S;
    assert_eq!(refusal_of(&S::Win32), None);
    assert_eq!(refusal_of(&S::X11), None);
    assert_eq!(
        refusal_of(&S::Wayland {
            desktop: "GNOME".into()
        }),
        Some(FrontOutcome::DesktopWontSwitch {
            desktop: "GNOME".into()
        })
    );
    assert_eq!(refusal_of(&S::Unsupported), Some(FrontOutcome::Unsupported));
    assert_eq!(
        serde_json::to_value(FrontOutcome::DesktopWontSwitch {
            desktop: "GNOME".into()
        })
        .unwrap(),
        serde_json::json!({ "kind": "desktop-wont-switch", "desktop": "GNOME" })
    );
}

fn tty_rec(pid: u32, start: &str, tty: &str) -> TtyRecord {
    serde_json::from_value(serde_json::json!({ "shell_pid": pid, "proc_start": start, "tty": tty }))
        .unwrap()
}

/// ★ bash / zsh 接入块留下的那一份：那个 shell 还是它（起始时刻对得上）、还没登记 ⇒ 在它的终端上挂记号标题找窗口：
/// 找到 ⇒ 一条登记（键是 shell 的进程号 ＋ 起始时刻，窗口属主与它的起始时刻现读）；没找到（那个标签页不在前面）⇒ 留着下次再认；
/// shell 没了 / 进程号被复用 / 已经登记过 / 终端设备不像终端 ⇒ 扔掉，不去碰终端。
#[test]
fn a_shell_terminal_record_is_claimed_kept_or_dropped() {
    let hit = || MarkerHit {
        hwnd: 0x2a00004,
        owner_pid: 4100,
        title: "ccm-bind-x".into(),
    };
    let rec = tty_rec(4242, "987654", "/dev/pts/3");
    let mut asked = Vec::new();
    let got = claim_tty(
        &rec,
        Some(987654),
        false,
        |tty, marker| {
            asked.push((tty.to_string(), marker.to_string()));
            Some(hit())
        },
        |pid| if pid == 4100 { 55 } else { 0 },
    );
    let TtyClaim::Registered(e) = got else {
        panic!("找到了应当登记：{got:?}")
    };
    assert_eq!(
        (
            e.ps_pid,
            e.hwnd,
            e.owner_pid,
            e.owner_proc_start,
            e.ps_proc_start.as_str()
        ),
        (4242, 0x2a00004, 4100, 55, "987654")
    );
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "/dev/pts/3");
    assert!(
        asked[0].1.starts_with("ccm-bind-4242-"),
        "记号带进程号：{:?}",
        asked[0].1
    );

    assert_eq!(
        claim_tty(&rec, Some(987654), false, |_, _| None, |_| 0),
        TtyClaim::Keep,
        "没找到 ⇒ 留着"
    );
    let never = |_: &str, _: &str| -> Option<MarkerHit> { panic!("不该去碰终端") };
    assert_eq!(
        claim_tty(&rec, Some(111), false, never, |_| 0),
        TtyClaim::Drop,
        "进程号被复用"
    );
    assert_eq!(
        claim_tty(&rec, None, false, never, |_| 0),
        TtyClaim::Drop,
        "shell 没了"
    );
    assert_eq!(
        claim_tty(&rec, Some(987654), true, never, |_| 0),
        TtyClaim::Drop,
        "已经登记过"
    );
    for bad in ["/tmp/x", "pts/3", "/dev/../etc/passwd", ""] {
        assert_eq!(
            claim_tty(
                &tty_rec(4242, "987654", bad),
                Some(987654),
                false,
                never,
                |_| 0
            ),
            TtyClaim::Drop,
            "{bad}"
        );
    }
    assert_eq!(
        claim_tty(
            &tty_rec(4242, "x", "/dev/pts/3"),
            Some(987654),
            false,
            never,
            |_| 0
        ),
        TtyClaim::Drop,
        "起始时刻认不出"
    );
}

/// ★ 借控制台交给本二进制的一次性小助手（隐藏子命令）：起它的那一行与它认的那一行两向相等；不是小助手那一形（照常起 monitor
/// · 子命令不认 · 进程号不是数）⇒ 不认，照常起。
#[test]
fn the_console_helper_command_line_round_trips() {
    let argv = |v: Vec<String>| {
        std::iter::once("cc-monitor.exe".to_string())
            .chain(v)
            .collect::<Vec<_>>()
    };
    for req in [
        HelperRequest::Windows(vec![700, 600, 500]),
        HelperRequest::Tab {
            pid: 700,
            hwnd: 0x2a0b4,
        },
    ] {
        assert_eq!(
            helper_request(&argv(helper_argv(&req))),
            Some(req.clone()),
            "{req:?}"
        );
    }
    let raw = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for bad in [
        raw(&["cc-monitor.exe"]),
        raw(&["cc-monitor.exe", "--background"]),
        raw(&["cc-monitor.exe", "--ccm-console"]),
        raw(&["cc-monitor.exe", "--ccm-console", "list", "1"]),
        raw(&["cc-monitor.exe", "--ccm-console", "windows", "x"]),
        raw(&["cc-monitor.exe", "--ccm-console", "windows"]),
        raw(&["cc-monitor.exe", "--ccm-console", "tab", "700"]),
        raw(&["cc-monitor.exe", "--ccm-console", "tab", "700", "2a0b4"]),
        raw(&[
            "cc-monitor.exe",
            "--ccm-console",
            "tab",
            "700",
            "0x2a0b4",
            "1",
        ]),
        raw(&[
            "cc-monitor.exe",
            "--background",
            "--ccm-console",
            "windows",
            "1",
        ]),
    ] {
        assert_eq!(helper_request(&bad), None, "{bad:?}");
    }
}

/// ★ 小助手每借一个进程印一行，monitor 按行读回（两向相等）；认不出的行不算，小助手没答的进程号不在表里
/// （调用方当「没借成」：`look_of` 读成被拒）。
#[test]
fn the_console_helper_answers_one_line_per_process() {
    let looks = [
        (700, ConsoleLook::Shown(0x2a0b4)),
        (600, ConsoleLook::Hidden),
        (500, ConsoleLook::Denied),
        (400, ConsoleLook::None),
    ];
    let out: String = looks
        .iter()
        .map(|(p, l)| look_line(*p, *l) + "\n")
        .collect();
    let got = parse_looks(&format!("{out}垃圾一行\n700x shown 0x1\n800 shown zz\n\n"));
    for (p, l) in looks {
        assert_eq!(got.get(&p), Some(&l), "{p}");
    }
    assert_eq!(got.len(), 4, "认不出的行不算：{got:?}");
}

/// 切标签页那一步读法的替身：记下每一次改标题、每一次选中；`names` 依次答出（答完了就一直答最后那一份）。
struct FakeTabs {
    answers: Vec<Option<Vec<String>>>,
    asked: usize,
    title: String,
    titles_set: Vec<String>,
    selected: Vec<usize>,
    can_mark: bool,
    can_select: bool,
    /// 等过几步之后时候就到了（`None` = 不限）；`waited` 是已经等过几步。
    time_after_waits: Option<usize>,
    waited: usize,
}

impl FakeTabs {
    fn new(answers: Vec<Option<Vec<&str>>>) -> Self {
        FakeTabs {
            answers: answers
                .into_iter()
                .map(|a| a.map(|v| v.into_iter().map(String::from).collect()))
                .collect(),
            asked: 0,
            title: "✳ claude".into(),
            titles_set: Vec::new(),
            selected: Vec::new(),
            can_mark: true,
            can_select: true,
            time_after_waits: None,
            waited: 0,
        }
    }
}

impl TabReader for FakeTabs {
    fn names(&mut self) -> Option<Vec<String>> {
        let i = self.asked.min(self.answers.len() - 1);
        self.asked += 1;
        self.answers[i].clone()
    }
    fn mark(&mut self, title: &str) -> Option<String> {
        if !self.can_mark {
            return None;
        }
        self.titles_set.push(title.to_string());
        Some(std::mem::replace(&mut self.title, title.to_string()))
    }
    fn restore(&mut self, old: &str) {
        self.titles_set.push(old.to_string());
        self.title = old.to_string();
    }
    fn select(&mut self, i: usize) -> bool {
        self.selected.push(i);
        self.can_select
    }
    fn wait(&mut self) {
        self.waited += 1;
    }
    fn time_left(&self) -> bool {
        self.time_after_waits.is_none_or(|n| self.waited < n)
    }
}

/// ★ 切到对的标签页：借那个会话的控制台挂一个记号标题，在那个窗口的标签页里找名字带记号的那一个、选中，标题一定写回。
/// 三个标签、记号出现在第 2 个 ⇒ 选第 2 个；标签名一时还没跟上 ⇒ 再读，直到跟上。
#[test]
fn the_tab_carrying_the_marker_is_selected_and_the_title_put_back() {
    let m = "ccm-front-1a2b3c4d";
    let mut t = FakeTabs::new(vec![
        Some(vec!["pwsh", "✳ claude", "cmd"]),
        Some(vec!["pwsh", "✳ claude", "cmd"]),
        Some(vec!["pwsh", m, "cmd"]),
    ]);
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Selected);
    assert_eq!(t.selected, vec![1]);
    assert_eq!(
        t.titles_set,
        vec![m.to_string(), "✳ claude".to_string()],
        "挂一次、写回一次"
    );
    assert_eq!(t.title, "✳ claude");
    // 记号可以只是标签名的一部分（终端往名字里加了别的）。
    let mut t = FakeTabs::new(vec![
        Some(vec!["a", "b", "c"]),
        Some(vec!["a", "b", &format!("管理员: {m}")]),
    ]);
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Selected);
    assert_eq!(t.selected, vec![2]);
}

/// ★ 认不出时照实说、标题照样写回：记号一直没出现在任何标签名上（标签名被固定 · 终端设置不显示程序标题）⇒ 标签名不随程序标题变化；
/// 选不了 ⇒ 读不到终端的标签页；标签页读不到 ⇒ 同上、不去碰标题；控制台挂不上记号 ⇒ 读不到控制台；
/// 窗口里只有一个标签（或没有标签栏）⇒ 不挂记号、算切过去了。
#[test]
fn a_tab_that_cannot_be_found_says_why_and_the_title_is_still_put_back() {
    let m = "ccm-front-1a2b3c4d";
    let mut t = FakeTabs::new(vec![Some(vec!["a", "b"])]);
    assert_eq!(
        pick_tab(&mut t, m, 12),
        TabPick::Miss(TabMiss::TitleIgnored)
    );
    assert_eq!(t.asked, 13, "先读一次，挂上记号后最多再读 12 次");
    assert_eq!(
        t.titles_set.last().map(String::as_str),
        Some("✳ claude"),
        "写回"
    );
    assert!(t.selected.is_empty());

    let mut t = FakeTabs::new(vec![Some(vec!["a", "b"]), Some(vec!["a", m])]);
    t.can_select = false;
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Miss(TabMiss::NoUia));
    assert_eq!(t.title, "✳ claude", "选不了也写回");

    let mut t = FakeTabs::new(vec![None]);
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Miss(TabMiss::NoUia));
    assert!(t.titles_set.is_empty(), "读不到标签页就不碰标题");

    // 标签页读得太慢、时候到了（真机：刚开的窗口头几次读要几秒）⇒ 停下、写回标题，说读不到标签页（不说标签名不跟随）。
    let mut t = FakeTabs::new(vec![Some(vec!["a", "b"])]);
    t.time_after_waits = Some(2);
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Miss(TabMiss::NoUia));
    assert_eq!(t.asked, 3, "先读一次，挂上记号后读到时候到为止");
    assert_eq!(t.title, "✳ claude", "时候到了也写回");
    // 头一次读就把时候用完了 ⇒ 不挂记号。
    let mut t = FakeTabs::new(vec![Some(vec!["a", "b"])]);
    t.time_after_waits = Some(0);
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Miss(TabMiss::NoUia));
    assert!(t.titles_set.is_empty(), "时候到了就不挂记号");

    let mut t = FakeTabs::new(vec![Some(vec!["a", "b"])]);
    t.can_mark = false;
    assert_eq!(pick_tab(&mut t, m, 12), TabPick::Miss(TabMiss::NoConsole));

    for one in [vec!["✳ claude"], vec![]] {
        let mut t = FakeTabs::new(vec![Some(one.clone())]);
        assert_eq!(pick_tab(&mut t, m, 12), TabPick::Single, "{one:?}");
        assert!(t.titles_set.is_empty(), "只有一个标签：不挂记号");
    }
}

/// ★ 记号每次现铸（`ccm-front-` ＋ 8 位），两次不同；空记号不认任何标签名。
/// 一个会卡住的标签页读法：挂上记号之后那一次读要 `stuck` 才回来（真机上 UI Automation 的一次调用能卡几秒）。
struct StuckTabs {
    reads: usize,
    /// 第二次起的读卡在这里，直到判据放行（关掉发送端；不按墙钟卡一段固定的时长）。
    stuck: std::sync::mpsc::Receiver<()>,
    title: std::sync::Arc<std::sync::Mutex<String>>,
}

impl TabReader for StuckTabs {
    fn names(&mut self) -> Option<Vec<String>> {
        self.reads += 1;
        if self.reads > 1 {
            let _ = self.stuck.recv();
        }
        Some(vec!["pwsh".into(), "✳ claude".into()])
    }
    fn mark(&mut self, title: &str) -> Option<String> {
        Some(std::mem::replace(
            &mut *self.title.lock().unwrap(),
            title.to_string(),
        ))
    }
    fn restore(&mut self, old: &str) {
        *self.title.lock().unwrap() = old.to_string();
    }
    fn select(&mut self, _i: usize) -> bool {
        true
    }
    fn wait(&mut self) {}
    fn time_left(&self) -> bool {
        true
    }
}

/// 🔴 **小助手超了预算也写回标题、照样答话**：挂上记号之后卡在一次读里（判据放行之前一直卡着），预算 300 毫秒 ⇒
/// 到点（主线程还卡着）标题已经写回原样、答的是「读不到标签页」；卡完回来不再写第二次、不再答第二句。
/// 「到点就答」靠先后判：答话到了的那一刻读法还卡着（放行在后），不拿墙钟量答得多快。
/// monitor 那一侧不掐它（`console::ask_helper` 那条判据），记号就不会因为被掐断留在标题上。
#[test]
fn an_overrun_tab_pick_still_puts_the_title_back_and_answers_once() {
    let title = std::sync::Arc::new(std::sync::Mutex::new("✳ claude".to_string()));
    let put = title.clone();
    let answers = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let said = answers.clone();
    let (release, stuck) = std::sync::mpsc::channel();
    let mut r = StuckTabs {
        reads: 0,
        stuck,
        title: title.clone(),
    };
    let t0 = std::time::Instant::now();
    let main = std::thread::spawn(move || {
        crate::platform::console::pick_tab_in_budget(
            &mut r,
            |r| pick_tab(r, "ccm-front-1a2b3c4d", 6),
            std::time::Duration::from_millis(300),
            std::sync::Arc::new(move |old: &str| *put.lock().unwrap() = old.to_string()),
            std::sync::Arc::new(move |p| said.lock().unwrap().push((p, t0.elapsed()))),
        )
    });
    for _ in guard_core::wall::rounds() {
        if !answers.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!main.is_finished(), "量具：读法该还卡着（还没放行）");
    assert_eq!(*title.lock().unwrap(), "✳ claude", "到点了标题还挂着记号");
    let got = answers.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "读法还卡着就该答话（到点答），没答：{got:?}");
    assert_eq!(got[0].0, TabPick::Miss(TabMiss::NoUia));
    drop(release); // 放行：之后每一次读都不再卡
    main.join().unwrap();
    assert_eq!(answers.lock().unwrap().len(), 1, "卡完回来又答了一句");
    assert_eq!(*title.lock().unwrap(), "✳ claude");
}

/// 正控：预算之内做完 ⇒ 照常答（选中），标题写回一次。
#[test]
fn a_tab_pick_within_budget_answers_its_own_result() {
    let m = "ccm-front-1a2b3c4d";
    let mut t = FakeTabs::new(vec![Some(vec!["pwsh", "✳ claude"]), Some(vec!["pwsh", m])]);
    let answers = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let said = answers.clone();
    crate::platform::console::pick_tab_in_budget(
        &mut t,
        |r| pick_tab(r, m, 6),
        std::time::Duration::from_secs(5),
        std::sync::Arc::new(|_: &str| panic!("预算之内不该由看门那一支写回")),
        std::sync::Arc::new(move |p| said.lock().unwrap().push(p)),
    );
    assert_eq!(*answers.lock().unwrap(), vec![TabPick::Selected]);
    assert_eq!(t.titles_set, vec![m.to_string(), "✳ claude".to_string()]);
}

/// 交给小助手的那条规则（`tab_rule`）每趟现铸一个记号挂上、照 `tries` 读满、标题写回：标签名一直没跟上 ⇒ 标签名不随程序标题变化，
/// 读了 1 ＋ `tries` 次（挂之前一次）。
#[test]
fn the_rule_handed_to_the_helper_mints_its_own_marker_and_reads_as_told() {
    let mut t = FakeTabs::new(vec![Some(vec!["pwsh", "✳ claude"])]);
    assert_eq!(tab_rule(&mut t, 3), TabPick::Miss(TabMiss::TitleIgnored));
    assert_eq!(t.asked, 4, "挂之前读一次 ＋ 照 tries 读三次");
    assert_eq!(t.titles_set.len(), 2, "{:?}", t.titles_set);
    assert!(
        t.titles_set[0].starts_with("ccm-front-"),
        "{:?}",
        t.titles_set
    );
    assert_eq!(t.titles_set[1], "✳ claude");
}

#[test]
fn front_markers_are_fresh_and_an_empty_marker_names_no_tab() {
    let (a, b) = (front_marker(), front_marker());
    assert!(
        a.starts_with("ccm-front-") && a.len() == "ccm-front-".len() + 8,
        "{a}"
    );
    assert_ne!(a, b);
    let names: Vec<String> = vec!["x".into(), "y".into()];
    assert_eq!(marked_tab(&names, ""), None);
    assert_eq!(marked_tab(&names, "y"), Some(1));
}

/// ★ 什么时候试切标签页：只在 Windows Terminal 的窗口、而且窗口是借某一级的控制台认出来的（记号要挂在那个控制台上）；
/// 不是 Windows Terminal（经典控制台没有标签、别的终端程序不试）⇒ 不试；终端那一级认出的窗口 ⇒ 不试、说为什么
/// （提权 ⇒ 无权切；否则 ⇒ 读不到控制台）。窗口切过去了、标签页没切成 ⇒ 已切到窗口 · 标签页未切换；窗口没切过去 ⇒ 照窗口那一句说。
/// 标签个数只在终端那一级认出窗口的那一支才数（[`owner_tab_step_counts_the_owner_s_tabs`]），别的分支不数（替身一数就炸）。
#[test]
fn tabs_are_tried_only_in_windows_terminal_through_the_console_that_named_the_window() {
    let uncounted = || -> usize { panic!("这一支不该数标签") };
    assert_eq!(
        tab_step(Via::Shown(700), true, uncounted),
        TabStep::Try(700)
    );
    assert_eq!(tab_step(Via::Shown(700), false, uncounted), TabStep::Skip);
    assert_eq!(
        tab_step(Via::Owner { elevated: true }, false, uncounted),
        TabStep::Skip
    );
    assert_eq!(
        tab_step(Via::Owner { elevated: true }, true, || 2),
        TabStep::Miss(TabMiss::Elevated)
    );
    assert_eq!(
        tab_step(Via::Owner { elevated: false }, true, || 2),
        TabStep::Miss(TabMiss::NoConsole)
    );
    assert_eq!(
        with_tab(FrontOutcome::Switched, Some(TabMiss::TitleIgnored)),
        FrontOutcome::SwitchedWindow {
            why: TabMiss::TitleIgnored
        }
    );
    assert_eq!(
        with_tab(FrontOutcome::Switched, None),
        FrontOutcome::Switched
    );
    assert_eq!(
        with_tab(FrontOutcome::Refused, Some(TabMiss::NoUia)),
        FrontOutcome::Refused
    );
    assert_eq!(
        serde_json::to_value(FrontOutcome::SwitchedWindow {
            why: TabMiss::TitleIgnored
        })
        .unwrap(),
        serde_json::json!({ "kind": "switched-window", "why": "title-ignored" })
    );
}

/// ★ 窗口是按「终端那一级只有这一个窗口」认出来的（提权 ⇒ 无权读标签页 · 不提权 ⇒ 读不到控制台）：标签页切不了，但标签有几个
/// 照进程树数得出（Windows Terminal 每个标签底下一个伪控制台宿主进程，非提权进程也看得见）。只有一个 ⇒ 前面显示的就是它 ⇒
/// 不用切、结局切成；两个以上（或数不出 = 0）⇒ 照旧「已切到窗口 · 标签页未切换」，原因照那一支说。两支同一处判。
#[test]
fn owner_tab_step_counts_the_owner_s_tabs() {
    let elevated = Via::Owner { elevated: true };
    let plain = Via::Owner { elevated: false };
    assert_eq!(tab_step(elevated, true, || 1), TabStep::Skip);
    assert_eq!(tab_step(plain, true, || 1), TabStep::Skip);
    for n in [0, 2, 3] {
        assert_eq!(
            tab_step(plain, true, || n),
            TabStep::Miss(TabMiss::NoConsole),
            "不提权 {n} 个"
        );
    }
    assert_eq!(
        with_tab(FrontOutcome::Switched, None),
        FrontOutcome::Switched
    );
    for n in [0, 2, 3] {
        assert_eq!(
            tab_step(elevated, true, || n),
            TabStep::Miss(TabMiss::Elevated),
            "{n} 个"
        );
    }
    // 个数的数法：终端进程名下直接挂着的伪控制台宿主（名字不分大小写）；孙辈 · 别的进程名下的 · 别的程序不算。
    let procs: Vec<(u32, u32, String)> = [
        (7884, 6692, "OpenConsole.exe"),
        (6732, 6692, "powershell.exe"),
        (10200, 6732, "claude.exe"),
        (9436, 6732, "OpenConsole.exe"),
        (5000, 4000, "OpenConsole.exe"),
    ]
    .into_iter()
    .map(|(p, pp, n)| (p, pp, n.to_string()))
    .collect();
    assert_eq!(crate::platform::wt_tabs::hosted_tabs(&procs, 6692), 1);
    let mut two = procs.clone();
    two.push((7900, 6692, "openconsole.EXE".into()));
    assert_eq!(crate::platform::wt_tabs::hosted_tabs(&two, 6692), 2);
    assert_eq!(crate::platform::wt_tabs::hosted_tabs(&procs, 1), 0);
    assert_eq!(
        serde_json::to_value(with_tab(FrontOutcome::Switched, Some(TabMiss::Elevated))).unwrap(),
        serde_json::json!({ "kind": "switched-window", "why": "elevated" })
    );
}

/// ★ 小助手切标签页那一件的答话一行，monitor 读回（两向相等）；读不出 ⇒ 当读不到终端的标签页。
#[test]
fn the_tab_answer_round_trips() {
    for p in [
        TabPick::Selected,
        TabPick::Single,
        TabPick::Miss(TabMiss::TitleIgnored),
        TabPick::Miss(TabMiss::NoUia),
        TabPick::Miss(TabMiss::Elevated),
        TabPick::Miss(TabMiss::NoConsole),
    ] {
        assert_eq!(parse_tab(&format!("{}\n", tab_line(p))), p, "{p:?}");
    }
    for bad in ["", "垃圾", "miss", "miss what"] {
        assert_eq!(parse_tab(bad), TabPick::Miss(TabMiss::NoUia), "{bad:?}");
    }
}

/// ★ 借别的进程的控制台只在小助手里：生产段里 `AttachConsole(` 只在 `platform/console.rs`（一次调用 ＋ 一行声明），那一次调用住
/// `borrow`，而 `borrow` 只被小助手那几个函数（`helper_` 开头）调；monitor 这边（`bind.rs`）一次 ↗ 只起一趟小助手问整条链
/// （`console_looks`），自己不借（挂控制台是整个进程的状态：monitor 自己挂着控制台时恒失败，开发构建就是这一形）。
#[test]
fn borrowing_another_process_console_lives_in_the_helper() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits: Vec<(String, usize)> = Vec::new();
    for (f, raw) in guard_core::scan_tree!(&root, &["rs"]) {
        let prod = guard_core::production_code(&raw);
        let n = prod.matches("AttachConsole(").count();
        if n > 0 {
            let rel = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            hits.push((rel, n));
        }
    }
    hits.sort();
    assert_eq!(
        hits,
        vec![("platform/console.rs".to_string(), 2)],
        "借控制台的调用点（每份文件里 `AttachConsole(` 几处；console.rs 那两处 = 一次调用 ＋ 一行声明）"
    );
    let console = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/platform/console.rs"
    ));
    let lines: Vec<&str> = console.lines().collect();
    let mut callers: Vec<String> = Vec::new();
    let mut current = String::new();
    for l in &lines {
        let t = l.trim_start();
        if let Some(rest) = t
            .strip_prefix("pub fn ")
            .or_else(|| t.strip_prefix("fn "))
            .or_else(|| t.strip_prefix("pub(crate) fn "))
        {
            current = rest.split(['(', '<']).next().unwrap_or("").to_string();
        }
        if l.contains("borrow(") && !t.starts_with("fn borrow") {
            callers.push(current.clone());
        }
    }
    assert!(!callers.is_empty(), "量具自检：应当找到借控制台的调用");
    assert!(
        callers.iter().all(|c| c.starts_with("helper_")),
        "借控制台只许在小助手里：{callers:?}"
    );
    assert!(
        console.contains("fn borrow<") && console.matches("AttachConsole(pid)").count() == 1,
        "那一次调用住 `borrow`"
    );
    let bind = guard_core::production_code(include_str!("../../../src/frontend/shell/src/bind.rs"));
    assert_eq!(
        bind.matches("platform::console::console_looks(").count(),
        1,
        "一次 ↗ 只起一趟小助手问整条链"
    );
    assert!(
        !bind.contains("console_window("),
        "monitor 这边不自己借控制台"
    );
}

/// ★ 真机诊断子命令 `--ccm-pick <pid>`（与 `--ccm-console` 同族，照 ↗ 本机那一格的真路子算一次结局、印成一行 JSON）：
/// 认得这一形 ⇒ 那个进程号；不是这一形（没参数 · 别的旗 · 没进程号 · 进程号不是数 · 多了参数）⇒ 不认，照常起 monitor。
#[test]
fn the_pick_probe_command_line_parses() {
    let raw = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        pick_request(&raw(&["cc-monitor.exe", "--ccm-pick", "1234"])),
        Some(1234)
    );
    for bad in [
        raw(&["cc-monitor.exe"]),
        raw(&["cc-monitor.exe", "--background"]),
        raw(&["cc-monitor.exe", "--ccm-pick"]),
        raw(&["cc-monitor.exe", "--ccm-pick", "x"]),
        raw(&["cc-monitor.exe", "--ccm-pick", "1234", "5"]),
        raw(&["cc-monitor.exe", "--ccm-console", "windows", "1"]),
    ] {
        assert_eq!(pick_request(&bad), None, "{bad:?}");
    }
}

/// ★ 登记着的那个 shell 一退，这一条当场就没了：内核在进程退出那一刻叫醒，不是隔一阵扫一遍。
/// 登记从盘上读回来（monitor 起来那一刻的那条路）；替身是一个 `sleep` 子进程，杀掉它之后等条件（上限只是兜底的那个数）；没有扫描间隔可等 —— 周期唤醒由 `src/frontend/clippy.toml` 的定时器那一组挡着。
#[cfg(target_os = "linux")]
#[test]
fn a_registration_goes_away_the_moment_its_shell_exits() {
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .expect("起 sleep 替身");
    let pid = child.id();
    let start = crate::platform::pid::start_stamp(pid).expect("替身的起始时刻");
    let dir = std::env::temp_dir().join(format!("bind-exit-{}-{pid}", std::process::id()));
    let reg = dir.join("ps-registry");
    std::fs::create_dir_all(&reg).unwrap();
    let mut e = entry(pid, 0x42, 1);
    e.ps_proc_start = start.to_string();
    let file = reg.join(format!("{pid}.json"));
    std::fs::write(&file, serde_json::to_string(&e).unwrap()).unwrap();

    let bind = BindRegistry::spawn(own_in(&dir));
    assert!(bind.lookup_hwnd_for_ps(pid).is_some(), "活着的那条读回来了");

    child.kill().unwrap();
    child.wait().unwrap();
    for _ in guard_core::wall::rounds() {
        if bind.lookup_hwnd_for_ps(pid).is_none() && !file.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let gone = bind.lookup_hwnd_for_ps(pid).is_none();
    let file_gone = !file.exists();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(gone, "shell 退了 1 秒，登记还在内存里");
    assert!(file_gone, "shell 退了 1 秒，登记还在盘上");
}
/// 登记读回来时那个 shell 已经不在（或进程号被别人复用了）⇒ 读回来那一刻就扔，`spawn` 一回来就已经没了（不等任何一圈）。
/// 登记读回来时那个 shell 已经不在（或进程号被别人复用了）⇒ 一读回来就扔，不留到下一次。
#[cfg(target_os = "linux")]
#[test]
fn a_registration_whose_shell_is_already_gone_is_dropped_on_load() {
    let dir = std::env::temp_dir().join(format!("bind-gone-{}", std::process::id()));
    let reg = dir.join("ps-registry");
    std::fs::create_dir_all(&reg).unwrap();
    // 自己这个进程号，但起始时刻对不上 = 进程号被复用了。
    let me = std::process::id();
    let mut e = entry(me, 0x43, 1);
    e.ps_proc_start = "1".to_string();
    let file = reg.join(format!("{me}.json"));
    std::fs::write(&file, serde_json::to_string(&e).unwrap()).unwrap();

    let bind = BindRegistry::spawn(own_in(&dir));
    let gone = bind.lookup_hwnd_for_ps(me).is_none() && !file.exists();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(gone, "起始时刻对不上的那条留下来了");
}

/// await 目录那道耳朵：自己读一下目录 · 读一份记录，不算「有新记录」。notify 7 起 inotify 也报「打开了」，不滤的话
/// `drain_await_dir` 一读目录就又叫醒自己，空转不停。「没叫醒」是个没发生 ⇒ 读完紧跟着写一份收尾记号，
/// 记号那一声到了就停（排在它前面的都过完了）。
#[cfg(target_os = "linux")]
#[test]
fn reading_the_await_dir_does_not_wake_its_watcher() {
    let dir = std::env::temp_dir().join(format!("bind-ears-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rec = dir.join("1.tty");
    std::fs::write(&rec, b"{}").unwrap();
    let (_ears, rx) = await_ears(&dir).expect("await 目录的耳朵起不来");

    // 打开目录（扫目录头一步就是它）· 读一份记录。
    drop(std::fs::File::open(&dir).unwrap());
    let _ = std::fs::read(&rec).unwrap();
    let settle = dir.join("zz-settle");
    std::fs::write(&settle, b"").unwrap();

    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut before = Vec::new();
    let mut settled = false;
    while !settled {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Ok(ev)) if ev.paths.contains(&settle) => settled = true,
            Ok(got) if wakes(&got) => before.push(format!("{got:?}")),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(settled, "收尾记号那一声没听见");
    assert!(before.is_empty(), "只读了一下就叫醒了：{before:?}");
}

// ── ↗ 交给界面的那一张：壳只照结局码在本机后端的回包里挑，不写字 ──

/// 本机后端那一份回包（夹具：每个结局码一张，标题就是码名；链空时那一张标题是 `face`）。
fn window_reply(face: bool) -> cmd_wire::sessions::session::SessionWindow {
    use cmd_wire::cells::{Tone, Words};
    use cmd_wire::front::{FrontCode, FrontFace, MissedFace};
    let card = |title: &str| FrontFace {
        title: Words(title.into()),
        body: Words(String::new()),
        hint: None,
        tone: Tone::Plain,
        acts: vec![],
    };
    cmd_wire::sessions::session::SessionWindow {
        labels: vec![],
        chain: vec![],
        face: face.then(|| card("face")),
        missed: FrontCode::ALL
            .into_iter()
            .map(|code| MissedFace {
                code,
                face: card(&format!("{code:?}")),
            })
            .collect(),
    }
}

fn title_of(t: Option<FrontTold>) -> String {
    match t {
        Some(FrontTold::Said(f)) => f.title.0,
        other => panic!("不是那一张：{other:?}"),
    }
}

#[test]
fn a_window_outcome_takes_the_backends_card_for_its_code() {
    let w = window_reply(true);
    assert_eq!(
        told(&w, Some(FrontOutcome::Switched)),
        Some(FrontTold::Switched)
    );
    for (o, title) in [
        (FrontOutcome::WindowGone, "Gone"),
        (FrontOutcome::Unclear, "Unclear"),
        (FrontOutcome::Refused, "Refused"),
        (FrontOutcome::TimedOut, "TimedOut"),
        (FrontOutcome::Unsupported, "Unsupported"),
        (
            FrontOutcome::NoWindow {
                program: "ssh".into(),
            },
            "NoWindow",
        ),
        (
            FrontOutcome::DesktopWontSwitch {
                desktop: "GNOME".into(),
            },
            "DesktopWontSwitch",
        ),
        (
            FrontOutcome::SwitchedWindow {
                why: TabMiss::TitleIgnored,
            },
            "TabTitleIgnored",
        ),
    ] {
        assert_eq!(title_of(told(&w, Some(o.clone()))), title, "{o:?}");
    }
}

/// ★ 分不清 ⇒ 那个码的那一张连候选窗口一起交（界面列出来挑），候选原样、一个不丢。
#[test]
fn several_windows_hand_over_the_card_with_the_candidates_to_pick_from() {
    let w = window_reply(true);
    let windows = vec![candidate(0x22, 5000), candidate(0x33, 5000)];
    let t = told(
        &w,
        Some(FrontOutcome::Several {
            program: "WindowsTerminal.exe".into(),
            windows: windows.clone(),
            why: SeveralWhy::Elevated,
        }),
    );
    match t {
        Some(FrontTold::Pick { face, windows: got }) => {
            assert_eq!(face.title.0, "SeveralElevated");
            assert_eq!(got, windows);
        }
        other => panic!("应当交候选：{other:?}"),
    }
    assert_eq!(
        serde_json::to_value(FrontTold::Pick {
            face: w.missed[0].face.clone(),
            windows: vec![candidate(0x22, 7)],
        })
        .unwrap()["windows"][0],
        serde_json::json!({ "title": "win 0x22", "program": "WindowsTerminal.exe", "hwnd": 0x22, "pid": 500, "start": "7" })
    );
}

/// ★ 挑回来的那个窗口 ⇒ 照它带的指纹校验的那一份（句柄 · 属主进程号 · 属主起始时刻）；起始时刻不是十进制数 ⇒ 认不出（不拿 0 混过校验）。
#[test]
fn a_picked_window_is_checked_by_the_fingerprint_it_carries() {
    let chain = ssh_chain();
    assert_eq!(
        found_of(&candidate(0x33, 132456789012345678), &chain),
        Some(found(0x33, 500, 132456789012345678)),
        "超出 JS 数精度的起始时刻原样回来"
    );
    let mut bad = candidate(0x33, 1);
    bad.start = "12x".into();
    assert_eq!(found_of(&bad, &chain), None);
    bad.start = String::new();
    assert_eq!(found_of(&bad, &chain), None);
    let mut stranger = candidate(0x33, 1);
    stranger.pid = 4242;
    assert_eq!(
        found_of(&stranger, &chain),
        None,
        "属主不在这条会话此刻的进程链上 ⇒ 不拉（界面交来的只能是这条会话的候选）"
    );
}

#[test]
fn nothing_to_look_for_shows_the_backends_reason_and_a_missing_card_is_unreadable() {
    assert_eq!(title_of(told(&window_reply(true), None)), "face");
    assert_eq!(
        told(&window_reply(false), None),
        None,
        "链空又没带那一张 ⇒ 回包认不出"
    );
    let mut w = window_reply(false);
    w.missed.clear();
    assert_eq!(
        told(&w, Some(FrontOutcome::Refused)),
        None,
        "缺那个码的那一张 ⇒ 回包认不出"
    );
}

#[test]
fn every_outcome_but_switched_has_a_distinct_code() {
    use std::collections::BTreeSet;
    let all = [
        FrontOutcome::WindowGone,
        FrontOutcome::Unclear,
        FrontOutcome::Refused,
        FrontOutcome::TimedOut,
        FrontOutcome::Unsupported,
        FrontOutcome::NoWindow {
            program: String::new(),
        },
        FrontOutcome::DesktopWontSwitch {
            desktop: String::new(),
        },
    ]
    .into_iter()
    .chain(
        [
            SeveralWhy::Unregistered,
            SeveralWhy::ConsoleUnreachable,
            SeveralWhy::Elevated,
            SeveralWhy::Foreign,
        ]
        .map(|why| FrontOutcome::Several {
            program: String::new(),
            windows: vec![],
            why,
        }),
    )
    .chain(
        [
            TabMiss::TitleIgnored,
            TabMiss::NoUia,
            TabMiss::Elevated,
            TabMiss::NoConsole,
        ]
        .map(|why| FrontOutcome::SwitchedWindow { why }),
    );
    let codes: BTreeSet<_> = all.map(|o| o.code().expect("没切过去的都有码")).collect();
    assert_eq!(
        codes.len(),
        cmd_wire::front::FrontCode::ALL.len(),
        "每个码恰好一个结局折到它"
    );
    assert_eq!(FrontOutcome::Switched.code(), None);
}

/// ★ 拉前那一段指纹校验（认出的 · 挑回来的同走）：句柄没了 ⇒ 窗口没了；属主进程号换了 ⇒ 认不准；
/// 属主起始时刻两边都拿得到又不一样 ⇒ 认不准；任一边拿不到（0 / 读不到）⇒ 这一格跳过；三样都对 ⇒ 过。
#[test]
fn the_fingerprint_is_checked_before_bringing_a_window_forward() {
    let ok = |_: u32| Some(77);
    assert_eq!(
        fingerprint_holds(false, || 5, ok, 5, 77),
        Err(VerifyMiss::Gone)
    );
    assert!(matches!(
        fingerprint_holds(true, || 6, ok, 5, 77),
        Err(VerifyMiss::Reused(_))
    ));
    assert!(matches!(
        fingerprint_holds(true, || 5, |_| Some(78), 5, 77),
        Err(VerifyMiss::Reused(_))
    ));
    assert_eq!(fingerprint_holds(true, || 5, |_| None, 5, 77), Ok(()));
    assert_eq!(fingerprint_holds(true, || 5, |_| Some(0), 5, 77), Ok(()));
    assert_eq!(
        fingerprint_holds(true, || 5, |_| panic!("绑的时候没拿到 ⇒ 不读"), 5, 0),
        Ok(())
    );
    assert_eq!(fingerprint_holds(true, || 5, ok, 5, 77), Ok(()));
    assert_eq!(
        fingerprint_holds(false, || panic!("句柄没了就不再读属主"), ok, 5, 77),
        Err(VerifyMiss::Gone)
    );
    assert_eq!(VerifyMiss::Gone.outcome(), FrontOutcome::WindowGone);
    assert_eq!(
        VerifyMiss::Reused("x".into()).outcome(),
        FrontOutcome::Unclear
    );
}
