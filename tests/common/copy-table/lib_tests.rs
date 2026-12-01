//! `copy-table`（文案表的编译期内嵌）的判据：内嵌的就是盘上那几份的并；常变的输入（文案表 · `package.json`）只进叶子。
//!
//! 「只进叶子」是编译边界上的事：一份 `build.rs` 盯着文案表或 `package.json`、或一处 `include_str!` 引了它们，
//! 那个包与链它的全部包就跟着那份文件重编。叶子的名单只住 [`LEAVES`]（出可运行产物、没人再链它的那几个入口）。

use super::*;
use std::path::{Path, PathBuf};

/// 叶子：（包目录, 入口文件），都相对仓根。只这几个包依赖 copy-table，各入口头一件事 `copy_table::install()`
/// （monitor 包的截图台架 `[[example]] ccm-shots-shell` 也是一个入口：它在编译机上编、拿回来跑，读不到编译那台的源码目录）。
const LEAVES: &[(&str, &str)] = &[
    ("src/frontend/shell", "tests/shots/real/shell_main.rs"),
    ("src/backend", "src/backend/main.rs"),
    ("src/frontend/shell", "src/frontend/shell/src/main.rs"),
    ("src/frontend/filewin", "src/frontend/filewin/src/main.rs"),
    ("src/mobile/core-rs/rust", "src/mobile/core-rs/rust/lib.rs"),
];

/// 构建脚本里提到常变输入的只许住这一包：（输入的记号, 唯一许读它的包）。
/// 文案表只 copy-table 内嵌；`package.json` 只后端主包（二进制所在那一包）取版本号。
const VOLATILE: &[(&str, &str)] = &[
    ("copy/table", "src/common/copy-table"),
    ("package.json", "src/backend"),
];

/// 过渡：还没改成装表的叶子与还留着的旧构建脚本。只许减：
/// 登在这里的必须真的还没改（改了就从这里删），没登的照上面判。
const NOT_YET_LEAVES: &[&str] = &[
    "src/backend/main.rs",
    "src/mobile/core-rs/rust/lib.rs",
    "tests/shots/real/shell_main.rs",
];
const NOT_YET_BUILDS: &[&str] = &[
    "src/common/copy-core/build.rs",
    "src/backend/common/build.rs",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("读不到 {rel}：{e}"))
}

/// `src/` 底下后缀是 `ext`、名字合 `keep` 的文件（遍历口径同全仓判据那一份：`guard_core::walk_tree`），相对仓根、`/` 分隔、排好。
fn files_under_src(ext: &str, keep: &dyn Fn(&str) -> bool) -> Vec<String> {
    let root = repo_root();
    let mut out: Vec<String> = guard_core::walk_tree(&root.join("src"), &[ext])
        .into_iter()
        .filter(|(p, _)| p.file_name().and_then(|n| n.to_str()).is_some_and(keep))
        .map(|(p, _)| {
            p.strip_prefix(&root)
                .expect("在仓根底下")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    out.sort();
    out
}

fn mentions_volatile(text: &str) -> bool {
    VOLATILE.iter().any(|(mark, _)| text.contains(mark))
}

/// 内嵌的就是盘上那几份的并（同一批文件，不是副本）；copy-core 没装表时读盘得的那一张与它相等；装上的就是内嵌的那一份原文。
#[test]
fn it_embeds_the_one_table_on_disk() {
    let dir = repo_root().join("src/shared/copy/table");
    let mut on_disk = serde_json::Map::new();
    let mut parts = 0;
    for name in env!("COPY_TABLE_PARTS").split(',') {
        parts += 1;
        let text = std::fs::read_to_string(dir.join(name))
            .unwrap_or_else(|e| panic!("读不到文案表的一份 {name}：{e}"));
        let doc: serde_json::Value = serde_json::from_str(&text).expect("不是 JSON");
        on_disk.extend(doc["entries"].as_object().expect("没有 entries").clone());
    }
    assert!(
        parts > 1,
        "src/shared/copy/table/ 底下只有 {parts} 份 —— 没按功能分"
    );
    let embedded: serde_json::Value = serde_json::from_str(TABLE_JSON).expect("内嵌的不是 JSON");
    let embedded = embedded["entries"].as_object().expect("内嵌的没有 entries");
    assert_eq!(embedded, &on_disk, "内嵌的那一张与盘上各份的并不是同一张");
    assert!(!embedded.is_empty(), "表解析出 0 条");
    assert_eq!(
        &copy_core::table_on_disk().expect("copy-core 读不成盘上那几份"),
        embedded,
        "copy-core 没装表时读盘得的那一张与内嵌的不是同一张"
    );
    install();
    assert!(
        copy_core::installed() == Some(TABLE_JSON),
        "install() 之后 copy-core 收着的不是内嵌的那一份"
    );
    assert_eq!(copy_core::table(), embedded, "装了以后取的不是内嵌的那一张");
}

/// 一份源码里 `include_str!` / `include_bytes!` 的实参（跨行也认），注释行不算。
fn included_paths(text: &str) -> Vec<String> {
    let code = guard_core::strip_comment_lines(text);
    let mut out = Vec::new();
    for mac in ["include_str!", "include_bytes!"] {
        let mut rest = code.as_str();
        while let Some(at) = rest.find(mac) {
            let after = &rest[at + mac.len()..];
            let end = after.find(')').map_or(after.len(), |e| e + 1);
            out.push(after[..end].to_string());
            rest = &after[end..];
        }
    }
    out
}

/// 盯着文案表或 `package.json` 的构建脚本只住登记的那一包；`src/` 底下别处的源码不 `include_*!` 它们。
#[test]
fn volatile_inputs_reach_only_the_leaves() {
    let mut bad = Vec::new();
    let mut still = Vec::new();
    for rel in files_under_src("rs", &|_| true) {
        let text = read(&rel);
        if rel.ends_with("/build.rs") {
            let pkg = rel.trim_end_matches("/build.rs");
            let wrong: Vec<&str> = VOLATILE
                .iter()
                .filter(|(mark, home)| text.contains(mark) && pkg != *home)
                .map(|(mark, _)| *mark)
                .collect();
            if wrong.is_empty() {
                continue;
            }
            if NOT_YET_BUILDS.contains(&rel.as_str()) {
                still.push(rel.clone());
                continue;
            }
            bad.push(format!(
                "{rel}：构建脚本读 {wrong:?}（各只许 {VOLATILE:?} 里登的那一包）"
            ));
        } else {
            for arg in included_paths(&text) {
                if mentions_volatile(&arg) {
                    bad.push(format!("{rel}：编译期内嵌 {arg}"));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "常变的输入进了叶子以外的包：\n{}",
        bad.join("\n")
    );
    let mut gone: Vec<&str> = NOT_YET_BUILDS
        .iter()
        .copied()
        .filter(|r| !still.iter().any(|s| s == r))
        .collect();
    gone.sort();
    assert!(
        gone.is_empty(),
        "过渡名单 NOT_YET_BUILDS 里这几份已经不读了，从名单里删掉：{gone:?}"
    );
}

/// 入口函数（`fn main` · `fn JNI_OnLoad`）体里头一条语句是不是 `copy_table::install();`（注释行跳过）。
fn installs_first(entry: &str) -> bool {
    ["fn main(", "fn JNI_OnLoad("].iter().any(|head| {
        let Some(at) = entry.find(head) else {
            return false;
        };
        let Some(open) = entry[at..].find('{') else {
            return false;
        };
        entry[at + open + 1..]
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("//"))
            .is_some_and(|first| first == "copy_table::install();")
    })
}

/// 登记的叶子入口头一件事 `copy_table::install()`；生产依赖里写 copy-table 的包恰好是那几个叶子。
#[test]
fn every_leaf_installs_the_table_and_only_leaves_link_it() {
    let mut bad = Vec::new();
    for (pkg, entry) in LEAVES {
        let installs = installs_first(&read(entry));
        let links = depends_on_copy_table(&read(&format!("{pkg}/Cargo.toml")));
        let pending = NOT_YET_LEAVES.contains(entry);
        match (installs && links, pending) {
            (true, false) | (false, true) => {}
            (true, true) => bad.push(format!(
                "{entry} 已经装表了，从过渡名单 NOT_YET_LEAVES 里删掉"
            )),
            (false, false) => bad.push(format!(
                "{pkg}：入口 {entry} {} · Cargo.toml {}",
                if installs {
                    "头一件事装了表"
                } else {
                    "头一件事不是 copy_table::install()"
                },
                if links {
                    "依赖了 copy-table"
                } else {
                    "没依赖 copy-table"
                }
            )),
        }
    }
    for rel in files_under_src("toml", &|n| n == "Cargo.toml") {
        let pkg = rel.trim_end_matches("/Cargo.toml");
        if pkg == "src/common/copy-table" || LEAVES.iter().any(|(p, _)| *p == pkg) {
            continue;
        }
        if depends_on_copy_table(&read(&rel)) {
            bad.push(format!(
                "{rel}：不是登记的叶子，却依赖 copy-table（改一句文案它和链它的就都重编）"
            ));
        }
    }
    assert!(bad.is_empty(), "叶子装表对不上：\n{}", bad.join("\n"));
}

/// 生产依赖（`[dependencies]` · `[target.….dependencies]` · `[dependencies.copy-table]` 这种表头）里有没有 copy-table：
/// 键名是它（`copy-table = …` · `copy-table.workspace = …`），或改了名、`package = "copy-table"`。dev / build 依赖不算。
fn depends_on_copy_table(manifest: &str) -> bool {
    let mut in_deps = false;
    for line in manifest.lines() {
        let t = line.split('#').next().unwrap_or("").trim();
        if t.starts_with('[') {
            let h = t.trim_matches(|c| c == '[' || c == ']');
            if h == "dependencies.copy-table"
                || (h.starts_with("target.") && h.ends_with(".dependencies.copy-table"))
            {
                return true;
            }
            in_deps =
                h == "dependencies" || (h.starts_with("target.") && h.ends_with(".dependencies"));
            continue;
        }
        if !in_deps {
            continue;
        }
        let key_is_it = t
            .strip_prefix("copy-table")
            .is_some_and(|r| r.trim_start().starts_with('=') || r.starts_with('.'));
        let renamed =
            t.contains("package = \"copy-table\"") || t.contains("package=\"copy-table\"");
        if key_is_it || renamed {
            return true;
        }
    }
    false
}
