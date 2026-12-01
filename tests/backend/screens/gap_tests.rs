//! hello 报这台开不了屏：PATH 指着一个临时目录，三样都在 ⇒ 不报；缺任一样 ⇒ 报 `no_screen_tools`、缺的那几样列得对；
//! hello 那一张里声明了这个码的命令一条不漏、没声明的一条不进。

// 假的三样程序落成可执行文件（`test_home::write_exe` 只在 unix 上有）：Windows 上整份不编。
#![cfg(unix)]

use super::*;

/// 一个临时目录当 PATH，里面放这几样（空的可执行文件）。
fn path_with(tag: &str, tools: &[&str]) -> std::path::PathBuf {
    let dir = test_home::scratch(&format!("g{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        let p = dir.join(t);
        test_home::write_exe(&p, "");
    }
    dir
}

/// 声明了 `code` 的命令名（照登记处）。
fn declaring(code: &str) -> std::collections::BTreeSet<String> {
    crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
        .filter(|s| s.codes.contains(&code))
        .map(|s| s.name.to_string())
        .collect()
}

#[test]
fn all_three_there_reports_nothing() {
    let p = path_with("all", &["Xvfb", "x11vnc", "openbox"]);
    assert!(hosted_gaps(super::registry::FEATURES, Some(p.as_os_str())).is_empty());
}

#[test]
fn one_missing_greys_exactly_the_commands_declaring_the_code() {
    let p = path_with("one", &["Xvfb", "openbox"]);
    assert_eq!(
        crate::screens::run::missing_tools(Some(p.as_os_str())),
        vec!["x11vnc"],
        "缺的那几样列得对"
    );
    let got: std::collections::BTreeSet<String> =
        hosted_gaps(super::registry::FEATURES, Some(p.as_os_str()))
            .into_iter()
            .map(|u| {
                assert_eq!(u.code, "no_screen_tools");
                u.command
            })
            .collect();
    let want = declaring("no_screen_tools");
    assert!(!want.is_empty(), "前提：有命令声明这个码");
    assert_eq!(got, want);
}
