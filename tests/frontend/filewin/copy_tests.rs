use super::*;

fn row(name: &str, is_dir: bool, lossy: bool) -> Row {
    Row {
        name: name.to_string(),
        path: format!("/srv/data/{name}"),
        is_dir,
        size: 7,
        lossy_name: lossy,
    }
}

// ════════════════════════════════════════════════════════════════════════
// 「复制为」：根 ＝ 当前目录，源 ＝ 那一行的名字，目标 ＝ 框里的名字原样（那台判）
// ════════════════════════════════════════════════════════════════════════

/// 「复制为」框里的缺省名原样是交进来的那一个（本机后端随菜单交的 `copy_as`；拆扩展名那一套的判据在后端 `menu_tests`）：窗口不另起名字。
#[test]
fn the_copy_box_starts_with_the_name_it_was_given() {
    let p = CopyPrompt::for_row(
        "/srv/data",
        &row("n1.txt", false, false),
        "合成那一名".into(),
    );
    assert_eq!(p.new_name, "合成那一名");
    assert_eq!(p.src_name, "n1.txt");
    assert!(CopyPrompt::for_row("/srv/data", &row("d", true, false), String::new()).is_dir);
}

/// 线上那一条逐字（期望手写）：名字去两头空白、别的一个字不改（带 `/` 的也原样交出去），带 `single: true`。
#[test]
fn the_copy_box_sends_the_typed_name_as_is_with_single() {
    let mut p = CopyPrompt::for_row("/srv/data", &row("big.bin", false, false), String::new());
    assert_eq!(p.from, "/srv/data/big.bin");
    p.new_name = "big.bin.copy".into();
    let wire = |p: &CopyPrompt| serde_json::to_value(p.to_req()).unwrap();
    assert_eq!(
        wire(&p),
        serde_json::json!({ "root": "/srv/data", "items": [{ "from": "big.bin", "to": "big.bin.copy" }], "single": true })
    );
    p.new_name = "  ../x  ".into();
    assert_eq!(
        wire(&p),
        serde_json::json!({ "root": "/srv/data", "items": [{ "from": "big.bin", "to": "../x" }], "single": true })
    );
    // 有损名：根与源按字节发。
    p.dir_raw = Some(b"/srv/d\xe9".to_vec());
    p.from_raw = Some(b"/srv/d\xe9/b\xe9".to_vec());
    p.new_name = "c".into();
    assert_eq!(
        wire(&p),
        serde_json::json!({ "root": { "b16": "2f7372762f64e9" }, "items": [{ "from": { "b16": "62e9" }, "to": "c" }], "single": true })
    );
}
