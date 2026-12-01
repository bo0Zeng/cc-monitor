//! 守卫包只链 `guard-core` 与测试沙箱：它挂的守卫只读源码文本，引了后端哪一层，改一句文档又得编那一层往下的整棵。
//! 引上层编不过由编译器挡；这一条挡的是清单里悄悄多出一条依赖。删的时机：守卫包不再存在。

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    const OURS: &str = include_str!("../../src/backend/text-guards/Cargo.toml");
    const MAIN: &str = include_str!("../../src/backend/Cargo.toml");

    /// 清单里 `[<段>]` 那一段写下的依赖名（`名 = …` · `名.workspace = …`），注释行不算。
    fn deps_in(manifest: &str, section: &str) -> BTreeSet<String> {
        let head = format!("[{section}]");
        let mut on = false;
        let mut out = BTreeSet::new();
        for line in guard_core::strip_hash_comment_lines(manifest).lines() {
            let t = line.trim();
            if t.starts_with('[') {
                on = t == head;
                continue;
            }
            if !on || t.is_empty() {
                continue;
            }
            if let Some((key, _)) = t.split_once('=') {
                let name = key.trim().trim_end_matches(".workspace");
                if !name.is_empty() && !name.contains(' ') {
                    out.insert(name.to_string());
                }
            }
        }
        out
    }

    /// 守卫包挂的每一份都住 `tests/backend/`：`#[path]` 直接挂后端某一层的源文件，等于不经依赖引了那一层。
    #[test]
    fn the_guard_crate_mounts_only_files_under_the_backend_tests_tree() {
        const LIB: &str = include_str!("../../src/backend/text-guards/lib.rs");
        let targets: Vec<&str> = LIB
            .lines()
            .filter_map(|l| l.trim().strip_prefix("#[path = \""))
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert!(targets.len() >= 2, "尺子读不出守卫包挂的文件：{targets:?}");
        let outside: Vec<&&str> = targets
            .iter()
            .filter(|t| {
                !t.strip_prefix("../../../tests/backend/")
                    .is_some_and(|rest| !rest.contains(".."))
            })
            .collect();
        assert!(
            outside.is_empty(),
            "守卫包挂了 `tests/backend/` 以外的文件：{outside:?}"
        );
    }

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_guard_crate_links_only_guard_core_and_the_test_home() {
        // 正控：同一把尺子读主 crate 的清单，两段都数得到。
        assert!(
            deps_in(MAIN, "dependencies").contains("backend-common"),
            "尺子读不出主 crate 的 `[dependencies]`"
        );
        assert!(
            deps_in(MAIN, "dev-dependencies").contains("guard-core"),
            "尺子读不出主 crate 的 `[dev-dependencies]`"
        );
        let extra: Vec<&str> = OURS
            .lines()
            .map(str::trim)
            .filter(|t| t.starts_with('[') && t.contains("dependencies"))
            .filter(|t| !matches!(*t, "[dependencies]" | "[dev-dependencies]"))
            .collect();
        assert!(extra.is_empty(), "守卫包多出依赖段：{extra:?}");
        assert_eq!(
            deps_in(OURS, "dependencies"),
            BTreeSet::new(),
            "守卫包的 `[dependencies]` 要空：守卫只在测试档"
        );
        assert_eq!(
            deps_in(OURS, "dev-dependencies"),
            set(&["guard-core", "test-home"]),
            "守卫包只链 `guard-core` 与 `test-home`；要引后端哪一层的守卫挂回那一层（或主 crate），别挂这里"
        );
    }
}
