//! 轮换后端两块的方向：配置编辑层（`accounts/rotation/setup/` ＋ 配置那几份面）可以问基础功能层，基础功能层一处都不许引配置编辑层。
//! 基础层 ＝ `accounts/quota/` 全部 · `accounts/rotation/` 里除 `setup/` 外的全部 · `accounts/relay/`（上游选择）全部 · 基础层那几份面。
//! 两块的接线只在 `faces/accounts/rotation/rotation_face.rs`（`Ctx` · 交给中转的那一份），不算任何一层；
//! `accounts/rotation/mod.rs` 算基础层，只它挂配置层的那一行 `pub mod setup;` 不算。
//! 只看生产段（测试跨层造夹具是正常的）；把符号先 `pub use` 到第三处再引那种间接扫不到。

use guard_core::production_code;
use std::path::{Path, PathBuf};

/// 配置编辑层的名字：模块 `setup` 与配置那几份面。基础层生产段里这几个词一个都不许出现（不管怎么拼进来）。
const CONFIG_NAMES: &[&str] = &[
    "setup",
    "rotation_view_face",
    "rotation_edit_face",
    "rotation_try_face",
];

/// 基础层那几份面（`src/backend/faces/accounts/rotation/` 下）。
const BASE_FACES: &[&str] = &["rotation_facts_face.rs", "rotation_act_face.rs"];

/// 两块的接线（`src/backend/` 下）。
const WIRING: &[&str] = &["faces/accounts/rotation/rotation_face.rs"];

/// 树上 `dir` 下全部 `.rs`（绝对路径）。
fn walk(dir: &Path) -> Vec<PathBuf> {
    guard_core::scan_tree!(dir, &["rs"])
        .into_iter()
        .map(|(p, _)| p)
        .collect()
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// `code` 里以整词出现的配置层名字（`setup_dir` · `rotation_view_face_tests` 不算）。
fn config_hits(code: &str) -> Vec<&'static str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    CONFIG_NAMES
        .iter()
        .copied()
        .filter(|n| {
            code.match_indices(n).any(|(i, _)| {
                let before = code[..i].chars().next_back();
                let after = code[i + n.len()..].chars().next();
                !before.is_some_and(word) && !after.is_some_and(word)
            })
        })
        .collect()
}

/// 基础层的文件（相对 `src/backend/`）· `accounts/quota/` ＋ `accounts/rotation/` 下按层分的两份 ＋ 接线，与树上数出来的比。
fn base_files(root: &Path) -> Vec<String> {
    // `quota/` 与 `rotation/` 两棵（模块路径 == 住址，各走各的）。
    let mut all = walk(&root.join("accounts/quota"));
    all.extend(walk(&root.join("accounts/rotation")));
    let setup = root.join("accounts/rotation/setup");
    let mut base: Vec<String> = all
        .iter()
        .filter(|p| !p.starts_with(&setup))
        .map(|p| rel(root, p))
        .filter(|r| !WIRING.contains(&r.as_str()))
        .collect();
    let config = walk(&setup);
    let wired = all
        .iter()
        .filter(|p| WIRING.contains(&rel(root, p).as_str()))
        .count();
    assert_eq!(
        base.len() + config.len() + wired,
        all.len(),
        "accounts/quota/ ＋ accounts/rotation/ 下的文件没分干净：基础层 {} ＋ 配置层 {} ＋ 接线 {wired} ≠ 树上 {}",
        base.len(),
        config.len(),
        all.len()
    );
    assert!(
        !config.is_empty(),
        "accounts/rotation/setup/ 里一个 .rs 都没有 —— 配置编辑层是不是挪走了？"
    );
    let up = walk(&root.join("accounts/relay"));
    base.extend(up.iter().map(|p| rel(root, p)));
    for f in BASE_FACES {
        let p = root.join("faces/accounts/rotation").join(f);
        assert!(p.is_file(), "基础层的面 {f} 不在了：表跟着改");
        base.push(rel(root, &p));
    }
    base.sort();
    base
}

#[test]
fn the_needle_sees_every_way_in() {
    for code in [
        "use crate::accounts::rotation::setup::shelf;",
        "use super::super::setup;",
        "use crate::accounts::quota::{rules, setup};",
        "let x = super::setup::plan_at(None, \"\", None);",
        "crate::faces::accounts::rotation::rotation_view_face::view_with(&c)",
    ] {
        assert!(!config_hits(code).is_empty(), "该抓的没抓到：{code}");
    }
    for code in [
        "let setup_dir = 1;",
        "mod rotation_view_face_tests;",
        "fn resetup() {}",
    ] {
        assert!(config_hits(code).is_empty(), "不该抓的抓了：{code}");
    }
}

#[test]
fn the_base_layer_never_names_the_config_layer() {
    let root = guard_core::addr::backend_src_root();
    let mut bad = Vec::new();
    for f in base_files(&root) {
        let src = std::fs::read_to_string(root.join(&f)).expect("read rs");
        let mut prod = production_code(&src);
        guard_core::assert_no_test_code(&f, &prod);
        // 轮换那一层的 `mod.rs` 挂配置层的那一行只是挂法：摘掉那一行再判（摘不到 ⇒ 它不挂了，表跟着改）。
        if f == "accounts/rotation/mod.rs" {
            let mounted = prod.replacen("pub mod setup;", "", 1);
            assert_ne!(
                mounted, prod,
                "`accounts/rotation/mod.rs` 不再挂 `setup` 了：本条的说法跟着改"
            );
            prod = mounted;
        }
        for n in config_hits(&prod) {
            bad.push(format!("{f} → {n}"));
        }
    }
    assert!(
        bad.is_empty(),
        "基础功能层引了配置编辑层（只许配置层问基础层）：\n{}",
        bad.join("\n")
    );
}

/// 额度 · 上游选择不许经 history 取的那两样。
const HISTORY_REACH: &[&str] = &["live_table", "needs_changed"];

/// 一段代码切成词：标识符一个词 · `::` 一个词 · 别的标点一个字符一个词；注释与串先抹掉（[`guard_core::code_only`]），空白不算。
fn tokens(code: &str) -> Vec<String> {
    let code = guard_core::code_only(code);
    let mut out: Vec<String> = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() || c == '_' {
            let mut w = c.to_string();
            while let Some(&d) = chars.peek().filter(|d| d.is_alphanumeric() || **d == '_') {
                w.push(d);
                chars.next();
            }
            out.push(w);
        } else if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            out.push("::".into());
        } else if !c.is_whitespace() {
            out.push(c.to_string());
        }
    }
    out
}

/// `code` 里经 `history` 那一段点名的 [`HISTORY_REACH`]，按路径这个语法单元认：
/// `history::x` · `history::{a, x}`（跨行 · 嵌套）· `history::x as y` · `use …::history as h;` 之后的 `h::x` ·
/// `use …::history::*;` 之后裸写的 `x`。空白与换行随意。把符号先 `pub use` 到第三处再引那种仍然认不出。
fn history_reaches(code: &str) -> Vec<&'static str> {
    let t = tokens(code);
    let is = |i: usize, s: &str| t.get(i).is_some_and(|w| w == s);
    // 指着 history 那个模块的名字：它自己，加上 `history as h` 起的别名。
    let mut heads: Vec<String> = vec!["history".into()];
    let mut glob = false;
    for i in 0..t.len() {
        if is(i, "history") && is(i + 1, "as") {
            if let Some(a) = t.get(i + 2) {
                heads.push(a.clone());
            }
        }
        if is(i, "history") && is(i + 1, "::") && is(i + 2, "*") {
            glob = true;
        }
    }
    let mut named: Vec<&str> = Vec::new();
    for i in 0..t.len() {
        if !heads.contains(&t[i]) || !is(i + 1, "::") || (i > 0 && is(i - 1, ".")) {
            continue;
        }
        if is(i + 2, "{") {
            let mut depth = 0;
            for w in &t[i + 2..] {
                match w.as_str() {
                    "{" => depth += 1,
                    "}" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => named.push(w),
                }
            }
        } else if let Some(w) = t.get(i + 2) {
            named.push(w);
        }
    }
    if glob {
        named.extend(t.iter().map(String::as_str));
    }
    HISTORY_REACH
        .iter()
        .copied()
        .filter(|n| named.contains(n))
        .collect()
}

#[test]
fn the_history_needle_sees_every_way_in() {
    for code in [
        "let t = crate::history::live_table();",
        "use crate::history::{self, live_table};",
        "use crate::history::{\n    needs_changed,\n    other,\n};",
        "let t = crate::history ::\n    live_table();",
        "use crate::history::live_table as rows;",
        "use crate::history as h;\nlet t = h::live_table();",
        "use crate::history::*;\nlet t = live_table();",
    ] {
        assert!(!history_reaches(code).is_empty(), "该抓的没抓到：{code}");
    }
    for code in [
        "let t = self.live_table();",
        "let history_live_table = 1;",
        "use crate::history::lineage;\nfn live_table() {}",
        "use crate::histories::live_table;",
        "// use crate::history::live_table;",
    ] {
        assert!(history_reaches(code).is_empty(), "不该抓的抓了：{code}");
    }
}

/// 换号要问的两样 history 的事（这台活着的会话 · 需手动的铃）由宿主递进 `Hop`：额度 · 上游选择的生产段一处都不引 history 的这两份
/// （账号血缘那一处 `lineage` 这次不动，不在这根针里）。认法见 [`history_reaches`]，正控在 `the_history_needle_sees_every_way_in`。
#[test]
fn quota_and_upstream_select_never_reach_into_history_for_live_or_ring() {
    let root = guard_core::addr::backend_src_root();
    let mut files = walk(&root.join("accounts/quota"));
    files.extend(walk(&root.join("accounts/rotation")));
    files.extend(walk(&root.join("accounts/relay")));
    assert!(!files.is_empty(), "三棵树里一个 .rs 都没有 —— 住址坏了");
    let mut bad = Vec::new();
    for p in files {
        let src = std::fs::read_to_string(&p).expect("read rs");
        let prod = production_code(&src);
        for n in history_reaches(&prod) {
            bad.push(format!("{} → history::{n}", rel(&root, &p)));
        }
    }
    assert!(
        bad.is_empty(),
        "额度 · 上游选择自己去 history 拿活会话 / 敲铃（该由宿主递进 Hop）：\n{}",
        bad.join("\n")
    );
}
