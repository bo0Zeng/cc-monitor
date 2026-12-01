//! 后端自家目录名（`.cc-monitor`）在生产段里只写一处：`platform/fs/own.rs` 的 `Own::HOME_DIR_NAME`，`own_dir::DIR_NAME` 取它。
//! 还没收的几处列在 [`NOT_YET`]（只许减：每一格此刻真还有，收掉了就得划掉）。

/// 字面量本身（带两边引号：`".cc-monitor/"` 这类带斜杠的前缀不算，那是另一种写法）。
const NEEDLE: &str = "\".cc-monitor\"";

/// 唯一写它的那一份。
const HOME: &str = "platform/fs/own.rs";

/// 还没收的（别的施工块手里的文件）。
const NOT_YET: &[&str] = &["control/files/transfer.rs"];

/// 生产段里写着那个字面量的文件（模块地址，排好序）。
fn files_with_literal(sources: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = sources
        .iter()
        .filter(|(_, prod)| prod.contains(NEEDLE))
        .map(|(rel, _)| rel.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

fn backend_production() -> Vec<(String, String)> {
    let root = guard_core::addr::backend_src_root();
    guard_core::scan_tree_excluding(&root, &["rs"], &[])
        .into_iter()
        .map(|(path, src)| {
            let rel = guard_core::module_address(&root, &path);
            let prod = guard_core::addr::production_side_of(&path, &src);
            (rel, prod)
        })
        .collect()
}

#[test]
fn the_home_dir_name_is_written_once_in_production() {
    let got = files_with_literal(&backend_production());
    let mut want: Vec<String> = std::iter::once(HOME)
        .chain(NOT_YET.iter().copied())
        .map(String::from)
        .collect();
    want.sort();
    assert_eq!(
        got, want,
        "生产段里写 `.cc-monitor` 字面量的文件不对：只许 {HOME}（其余取 `Own::HOME_DIR_NAME`）；\
         名单 NOT_YET 里的收掉了就划掉"
    );
}

#[test]
fn a_planted_copy_is_seen() {
    let sources = vec![
        (HOME.to_string(), format!("pub const X: &str = {NEEDLE};")),
        (
            "common/sneaky.rs".to_string(),
            format!("let d = home.join({NEEDLE});"),
        ),
        (
            "common/fine.rs".to_string(),
            "let d = home.join(DIR_NAME);".to_string(),
        ),
    ];
    assert_eq!(
        files_with_literal(&sources),
        vec!["common/sneaky.rs".to_string(), HOME.to_string()]
    );
}
