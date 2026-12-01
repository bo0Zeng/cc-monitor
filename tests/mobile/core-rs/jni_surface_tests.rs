//! 手机 JNI 一个口：Rust 导出只按 `Core` 那一个类起名，Kotlin 的 `external` 与 `System.loadLibrary` 只在 `core-rs` 的 `Core.kt`。
//! 别的模块要核心，经 `Core`（同模块）或经交进来的口（core-claude 的 `ResidentCore`），不自己认识那份 `.so`。
//! 本文件住 `tests/`、由 lib.rs 以 `#[path]` 挂进来：两棵扫的树（`rust/` · `src/mobile`）都不含它，不会在自己身上找到针。

use std::path::{Path, PathBuf};

/// 导出名的唯一前缀：`com.ccmonitor.mobile.core.rs.Core` 那一个类。
const PREFIX: &str = "Java_com_ccmonitor_mobile_core_rs_Core_";
/// Kotlin 里唯一认识那份 `.so` 的文件（相对 `src/mobile`）。
const HOME: &str = "core-rs/src/main/kotlin/com/ccmonitor/mobile/core/rs/Core.kt";

fn mobile() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 一行去掉 `//` 注释以后的代码。
fn code(line: &str) -> &str {
    line.split("//").next().unwrap_or("")
}

/// `rust/` 里每个 `extern "system" fn Java_…`：都以 [`PREFIX`] 起名。
#[test]
fn every_rust_export_is_named_after_core() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    let mut odd = Vec::new();
    for (f, text) in guard_core::scan_tree!(root, &["rs"]) {
        for (i, line) in text.lines().enumerate() {
            let c = code(line);
            let Some(at) = c.find("fn Java_") else {
                continue;
            };
            seen += 1;
            if !c[at + 3..].starts_with(PREFIX) {
                odd.push(format!("{}:{}", f.display(), i + 1));
            }
        }
    }
    assert!(seen > 0, "一个 Java_ 导出都没扫到：扫的目录不对");
    assert!(
        odd.is_empty(),
        "导出名不以 {PREFIX} 起头 {} 处：{odd:?}",
        odd.len()
    );
}

/// `src/mobile/**/src/main/**/*.kt` 里 `System.loadLibrary` 与 `external fun` 只在 [`HOME`]。
#[test]
fn only_core_kt_knows_the_native_library() {
    let root = mobile();
    let mut home_has = (false, false);
    let mut odd = Vec::new();
    for (f, text) in guard_core::scan_tree!(&root, &["kt"]) {
        if !f.to_string_lossy().contains("/src/main/") {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            let c = code(line);
            let load = c.contains("System.loadLibrary(");
            let ext = c
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| w == ["external", "fun"]);
            if !(load || ext) {
                continue;
            }
            if f.ends_with(HOME) {
                home_has.0 |= load;
                home_has.1 |= ext;
            } else {
                odd.push(format!(
                    "{}:{}",
                    f.strip_prefix(&root).unwrap_or(&f).display(),
                    i + 1
                ));
            }
        }
    }
    assert!(
        home_has.0 && home_has.1,
        "{HOME} 里没扫到 loadLibrary / external：扫法不对"
    );
    assert!(
        odd.is_empty(),
        "Core.kt 之外认识那份 .so 的 {} 处：{odd:?}",
        odd.len()
    );
}

/// `Core.kt` 里每个 `external fun`：名字 ⇒ 返回类型（`)` 之后 `:` 后面那一截，去掉空白；没写 ⇒ `Unit`）。
fn kotlin_returns(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("external fun ") {
        rest = &rest[at + "external fun ".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        // 参数表的括号配对（参数里可能有 `Array<String>` 这一类，不含括号）。
        let Some(open) = rest.find('(') else { break };
        let mut depth = 0;
        let mut close = open;
        for (i, c) in rest[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let tail = rest[close + 1..].lines().next().unwrap_or("").trim();
        let ty = tail
            .strip_prefix(':')
            .map_or("Unit".to_string(), |t| t.trim().to_string());
        out.push((name, ty));
    }
    out
}

/// `rust/` 里那个导出函数（`Java_…_Core_<name>`）的函数体：从那一行到下一个 `#[no_mangle]`（或文件尾）。
fn rust_body(name: &str) -> Option<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let needle = format!("fn {PREFIX}{name}<");
    for (_, text) in guard_core::scan_tree!(root, &["rs"]) {
        if let Some(at) = text.find(&needle) {
            let body = &text[at..];
            let end = body.find("#[no_mangle]").unwrap_or(body.len());
            return Some(body[..end].to_string());
        }
    }
    None
}

/// **Kotlin 声明非空 `String` 的口不回 null**：那几个口在 `rust/` 里的导出不许出现 `null_mut`、兜底经 `guarded_text`（panic ⇒ 空串）；
/// 声明 `String?` 的照旧可回 `null`。null 流进非空变量要到别处才抛 NPE，边界上接住 panic 就白接了。
#[test]
fn ports_kotlin_declares_non_null_never_return_null() {
    let kt = std::fs::read_to_string(mobile().join(HOME)).expect("读 Core.kt");
    let ports = kotlin_returns(&kt);
    let strings: Vec<&String> = ports
        .iter()
        .filter(|(_, ty)| ty == "String")
        .map(|(n, _)| n)
        .collect();
    assert!(
        strings.len() >= 10,
        "Core.kt 里返回非空 String 的口只扫到 {} 个：扫法不对（{ports:?}）",
        strings.len()
    );
    let mut odd = Vec::new();
    for n in strings {
        match rust_body(n) {
            None => odd.push(format!("{n}：rust/ 里没有那个导出")),
            Some(b) if b.contains("null_mut") || !b.contains("guarded_text") => {
                odd.push(format!("{n}：兜底不是 guarded_text（或还写着 null_mut）"))
            }
            Some(_) => {}
        }
    }
    assert!(
        odd.is_empty(),
        "{} 个口会把 null 交给非空 String：{odd:#?}",
        odd.len()
    );
}
