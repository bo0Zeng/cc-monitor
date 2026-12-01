//! `win-manifest` 的判据。要求：「两个前端包每一个链接产物都带『通用控件 v6』的进程清单；清单与编法只一处」。
//! 读回真程序那一条住各包自己的测试程序里（Windows 上）；这里判各平台都编的那几件。

use super::*;

/// 清单本身点名通用控件 v6，判法认它；不点名的判法不认。
#[test]
fn the_one_manifest_names_common_controls_v6() {
    let text = std::fs::read_to_string(manifest_path()).expect("读本 crate 的 app.manifest");
    assert!(names_common_controls_v6(&text));
    assert!(!names_common_controls_v6("<assembly/>"));
}

/// `.rc` 那一行：资源号 1、类型 24，Windows 路径里的反斜杠成对。
#[test]
fn the_rc_line_doubles_backslashes() {
    assert_eq!(
        rc_line(r"C:\a\app.manifest"),
        "1 24 \"C:\\\\a\\\\app.manifest\"\n"
    );
}

#[test]
fn the_icon_rc_line_doubles_backslashes() {
    assert_eq!(
        icon_rc_line(r"C:\a\icon.ico"),
        "1 ICON \"C:\\\\a\\\\icon.ico\"\n"
    );
}

/// 程序图标只进程序、不进测试程序：[`embed_icon_for_bins`] 走只交 `[[bin]]` 的 `embed_resource::compile`，
/// 不走清单那一形的 `compile_for_everything`；文件窗口包的构建脚本恰调它一次，monitor 那一份不调（图标由 Tauri 给）。
/// 资源表里真有没有住门禁 `winlink`；这里判编法与调用面。
#[test]
fn the_icon_goes_to_the_filewin_program_only() {
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"))
        .expect("读本 crate 的 lib.rs");
    let at = src
        .find("pub fn embed_icon_for_bins(")
        .expect("编图标那一口在");
    let end = src[at..].find("\n}\n").expect("那一口的收尾");
    let body = &src[at..at + end];
    assert!(
        body.contains("embed_resource::compile(&rc"),
        "图标没走只交程序的那一形：{body}"
    );
    assert!(
        !body.contains("compile_for_everything"),
        "图标交给了每一个链接产物（连测试程序）：{body}"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let calls = |pkg: &str| {
        std::fs::read_to_string(root.join(pkg).join("build.rs"))
            .unwrap_or_else(|e| panic!("{pkg}/build.rs：{e}"))
            .matches("win_manifest::embed_icon_for_bins(")
            .count()
    };
    assert_eq!(calls("src/frontend/filewin"), 1, "文件窗口程序没带图标");
    assert_eq!(
        calls("src/frontend/shell"),
        0,
        "monitor 的图标由 Tauri 给，不另编一份"
    );
}

/// 两个前端包的构建脚本都调这一处编法，自己不另写一份（没有第二份 `.rc`、不直接调 embed-resource）。
#[test]
fn both_frontend_build_scripts_call_this_one_and_write_no_second_copy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for pkg in ["src/frontend/shell", "src/frontend/filewin"] {
        let b = std::fs::read_to_string(root.join(pkg).join("build.rs"))
            .unwrap_or_else(|e| panic!("{pkg}/build.rs：{e}"));
        assert!(
            b.contains("win_manifest::embed_for_every_artifact()"),
            "{pkg}/build.rs 没调 `win_manifest::embed_for_every_artifact()` —— 那个包在 Windows 上的测试程序会 0xc0000139 起不来"
        );
        assert!(
            !b.contains("embed_resource::") && !b.contains(".rc\""),
            "{pkg}/build.rs 自己又编了一份清单资源"
        );
    }
}
