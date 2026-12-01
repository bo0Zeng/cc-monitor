//! 文案表各份并成一张：`src/shared/copy/table/` 底下按功能分的几份，各份 `entries` 互不相交，并起来就是那一张表。
//!
//! Rust 一侧的并法只此一处：`copy-table` 的构建脚本（`#[path]` 引这一份）把它并进 `OUT_DIR` 内嵌；
//! copy-core 没被装表时（各包的测试 · 例子）运行时读盘那一支也经它并。
//! 只用 `std` 与 `serde_json`：构建脚本与库两边都编得过。

/// 并好的那一张：键 ⇒ 条目。
pub(crate) type Entries = serde_json::Map<String, serde_json::Value>;

/// 几份 `(文件名, 文本)` 并成一张；同一个键在两份里 · 不是 JSON · 没有 `entries` ⇒ 交一句点名那一份的错。
pub(crate) fn merge_parts(parts: &[(String, String)]) -> Result<Entries, String> {
    let mut all = Entries::new();
    let mut from: std::collections::BTreeMap<String, &str> = std::collections::BTreeMap::new();
    for (name, text) in parts {
        let doc: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{name} 不是 JSON：{e}"))?;
        let entries = doc
            .get("entries")
            .and_then(|e| e.as_object())
            .ok_or_else(|| format!("{name} 没有 entries"))?;
        for (k, v) in entries {
            if let Some(prev) = from.insert(k.clone(), name) {
                return Err(format!(
                    "文案键 {k} 同时住在 {prev} 与 {name}（各份要互不相交）"
                ));
            }
            all.insert(k.clone(), v.clone());
        }
    }
    Ok(all)
}

/// 目录底下的 `*.json` 按文件名排好、逐份读成 `(文件名, 文本)`；读不成 · 一份都没有 ⇒ 错。
pub(crate) fn read_parts(dir: &std::path::Path) -> Result<Vec<(String, String)>, String> {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("读不到文案表目录 {}：{e}", dir.display()))?
        .map(|e| {
            e.map(|e| e.path())
                .map_err(|e| format!("文案表目录 {} 读到一半出错：{e}", dir.display()))
        })
        .collect::<Result<Vec<_>, String>>()?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("文案表目录 {} 底下一份都没有", dir.display()));
    }
    files
        .iter()
        .map(|f| {
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            std::fs::read_to_string(f)
                .map(|t| (name, t))
                .map_err(|e| format!("读不到 {}：{e}", f.display()))
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/common/copy-core/merge_tests.rs"]
mod tests;
