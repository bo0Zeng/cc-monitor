//! 文案表在盘上是 `src/shared/copy/table/` 底下按功能分的几份（各份互不相交，并起来就是那一张表）。
//! 这里照 copy-core 的 `merge.rs`（并法只那一份）把各份的 `entries` 并成 `{"entries": …}` 写进 `OUT_DIR`，`lib.rs` 的 `TABLE_JSON` 编译期内嵌它。
//! 目录里一份变了、多了、少了都重跑；同一个键在两份里 ⇒ 构建失败。
//! 读进来的那几份的文件名经 `COPY_TABLE_PARTS`（逗号分隔）交给测试：测试照名单逐份读盘对拍，不自己遍历目录。

#[path = "../copy-core/src/merge.rs"]
mod merge;

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=../copy-core/src/merge.rs");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/copy/table");
    println!("cargo:rerun-if-changed={}", dir.display());
    let parts = merge::read_parts(&dir).unwrap_or_else(|e| panic!("{e}"));
    for (name, _) in &parts {
        println!("cargo:rerun-if-changed={}", dir.join(name).display());
    }
    let all = merge::merge_parts(&parts).unwrap_or_else(|e| panic!("{e}"));
    let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
    println!("cargo:rustc-env=COPY_TABLE_PARTS={}", names.join(","));
    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo 没给 OUT_DIR")).join("table.json");
    let mut doc = serde_json::Map::new();
    doc.insert("entries".into(), serde_json::Value::Object(all));
    std::fs::write(&out, serde_json::Value::Object(doc).to_string())
        .unwrap_or_else(|e| panic!("写不出 {}：{e}", out.display()));
}
