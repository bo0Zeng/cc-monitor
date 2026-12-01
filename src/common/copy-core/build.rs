//! 文案表在盘上是 `src/shared/copy/table/` 底下按功能分的几份（各份互不相交，并起来就是那一张表）。
//! 这里把各份的 `entries` 并成一份 `{"entries": …}` 写进 `OUT_DIR` 底下，`lib.rs` 的 `TABLE_JSON` 编译期内嵌它。
//! 目录里一份变了、多了、少了都重跑；同一个键在两份里 ⇒ 构建失败（各份互不相交）。
//! 读进来的那几份的文件名经 `COPY_TABLE_PARTS`（逗号分隔）交给测试：测试照名单逐份读盘对拍，不自己遍历目录。

use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/copy/table");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读不到文案表目录 {}：{e}", dir.display()))
        .map(|e| e.expect("文案表目录读到一半出错").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "文案表目录 {} 底下一份都没有",
        dir.display()
    );
    let mut all = serde_json::Map::new();
    let mut from = std::collections::BTreeMap::new();
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let text =
            std::fs::read_to_string(f).unwrap_or_else(|e| panic!("读不到 {}：{e}", f.display()));
        let doc: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{} 不是 JSON：{e}", f.display()));
        let entries = doc
            .get("entries")
            .and_then(|e| e.as_object())
            .unwrap_or_else(|| panic!("{} 没有 entries", f.display()));
        for (k, v) in entries {
            if let Some(prev) = from.insert(k.clone(), f.clone()) {
                panic!(
                    "文案键 {k} 同时住在 {} 与 {}（各份要互不相交）",
                    prev.display(),
                    f.display()
                );
            }
            all.insert(k.clone(), v.clone());
        }
    }
    let names: Vec<String> = files
        .iter()
        .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    println!("cargo:rustc-env=COPY_TABLE_PARTS={}", names.join(","));
    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo 没给 OUT_DIR")).join("table.json");
    let mut doc = serde_json::Map::new();
    doc.insert("entries".into(), serde_json::Value::Object(all));
    std::fs::write(&out, serde_json::Value::Object(doc).to_string())
        .unwrap_or_else(|e| panic!("写不出 {}：{e}", out.display()));
}
