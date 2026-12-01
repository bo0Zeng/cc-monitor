//! 策略目录：目录变了只重读变了的那几份，没变的照用上回那一份。

use super::*;

/// ★ 目录里两份，改其中一份 ⇒ 没改的那一份与上回是同一份（`Arc::ptr_eq`），改的那份是新内容；删掉的不再列。
#[test]
fn a_changed_directory_rereads_only_the_files_that_changed() {
    let dir = std::env::temp_dir().join(format!("ccm-shelf-reuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("keep.rhai"), "fn decide(pool) { #{} }\n").unwrap();
    std::fs::write(dir.join("edit.rhai"), "fn decide(pool) { #{} }\n").unwrap();
    let first = all(Some(&dir));
    assert_eq!(first.len(), 2, "{first:?}");
    std::fs::write(dir.join("edit.rhai"), "// 改过\nfn decide(pool) { #{} }\n").unwrap();
    let second = all(Some(&dir));
    let pick = |v: &[Arc<Shelved>], id: &str| find(v, id).unwrap_or_else(|| panic!("{id}"));
    assert!(
        Arc::ptr_eq(&pick(&first, "keep"), &pick(&second, "keep")),
        "没改的照用上回那一份"
    );
    assert!(
        pick(&second, "edit").source.starts_with("// 改过"),
        "改的那份是新内容"
    );
    std::fs::remove_file(dir.join("keep.rhai")).unwrap();
    let third = all(Some(&dir));
    assert!(find(&third, "keep").is_none(), "删掉的不再列：{third:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
