//! `os_open` 起什么（[`os_open_plan`]）：交来的那一样 ⇒ 哪个程序 · 什么实参，或不起；日志那一份与总线那一问由判据注入。

use super::*;

/// 绝对路径：这台上一条，Windows 上带盘符（`is_absolute` 照这台的规矩判）。
fn abs() -> String {
    if cfg!(windows) {
        r"C:\u\a b.txt".to_string()
    } else {
        "/u/a b.txt".to_string()
    }
}

fn no_log() -> Option<std::path::PathBuf> {
    None
}

fn bus_never(_: &str) -> bool {
    false
}

/// 打开 · 显示交相对路径 ⇒ 拒，总线一下都不问。
#[test]
fn relative_paths_are_refused() {
    for what in [
        OsOpen::Path {
            path: "a b.txt".into(),
        },
        OsOpen::Reveal { path: "./a".into() },
    ] {
        let asked = std::cell::Cell::new(false);
        let got = os_open_plan(what, no_log, |_| {
            asked.set(true);
            true
        });
        assert!(got.is_err(), "相对路径放行了");
        assert!(!asked.get(), "相对路径还问了总线");
    }
}

/// 绝对路径的打开 ⇒ `os_opener` 那一挑。
#[test]
fn an_absolute_path_opens_with_the_opener() {
    let got = os_open_plan(OsOpen::Path { path: abs() }, no_log, bus_never).expect("放行");
    assert_eq!(got, Some(platform::proc::os_opener(&abs())));
}

/// 显示：总线答得上 ⇒ 不起任何程序；答不上 ⇒ `os_revealer` 那一挑。总线问的就是那条路径。
#[test]
fn reveal_asks_the_bus_first_and_falls_back_to_the_revealer() {
    let asked = std::cell::RefCell::new(Vec::<String>::new());
    let answered = os_open_plan(OsOpen::Reveal { path: abs() }, no_log, |p| {
        asked.borrow_mut().push(p.to_string());
        true
    })
    .expect("放行");
    assert_eq!(answered, None, "总线答上了还起了程序");
    assert_eq!(asked.borrow().as_slice(), [abs()]);
    let fell_back = os_open_plan(OsOpen::Reveal { path: abs() }, no_log, bus_never).expect("放行");
    assert_eq!(fell_back, Some(platform::proc::os_revealer(&abs())));
}

/// 网址照 `openable_url`：收的 ⇒ `os_opener`；不收的 ⇒ 拒。
#[test]
fn urls_go_through_openable_url() {
    let url = "https://example.com/a?b=1&c=2".to_string();
    assert_eq!(
        os_open_plan(OsOpen::Url { url: url.clone() }, no_log, bus_never).expect("收"),
        Some(platform::proc::os_opener(&url))
    );
    assert!(os_open_plan(
        OsOpen::Url {
            url: "file:///etc/passwd".into()
        },
        no_log,
        bus_never
    )
    .is_err());
}

/// 日志那一样：交来那一份 ⇒ 打开它；没有 ⇒ 拒。
#[test]
fn the_log_file_opens_the_one_handed_in() {
    let log = std::path::PathBuf::from(abs());
    assert_eq!(
        os_open_plan(OsOpen::LogFile, || Some(log.clone()), bus_never).expect("有日志"),
        Some(platform::proc::os_opener(&abs()))
    );
    assert!(os_open_plan(OsOpen::LogFile, no_log, bus_never).is_err());
}
