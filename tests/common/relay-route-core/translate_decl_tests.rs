//! 翻译插件那一个目录与三份文件都登在家的契约里：足迹照 `OWN_HOME_ENTRIES` 列得出那个目录（关了插件照样列），三份文件的声明都进 `OWN_FILES`。

use super::*;

#[test]
fn the_translate_dir_and_its_files_are_declared() {
    assert!(OWN_HOME_ENTRIES
        .iter()
        .any(|(id, rel, dir, _)| *id == "translate" && *rel == TRANSLATE_DIR_REL && *dir));
    for d in [
        TRANSLATE_ALTS_FILE.row,
        TRANSLATE_ON_FILE.row,
        TRANSLATE_LANG_FILE.row,
    ] {
        assert!(d.rel.starts_with(TRANSLATE_DIR_REL), "{}", d.rel);
        assert!(OWN_FILES.iter().any(|r| r.rel == d.rel), "{}", d.rel);
    }
}
