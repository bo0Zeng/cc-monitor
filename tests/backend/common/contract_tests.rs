use super::tests::diag;
use super::*;

/// 契约错交整份 `Said`：那一句只有「请求格式不对」（不夹控制字符、不夹诊断），英文诊断进原话，码由调用处定；
/// 诊断照记一行 warn 日志。
#[test]
fn a_contract_error_is_a_said_with_the_diagnostic_as_raw() {
    let (got, heard) = diag(|| malformed_said("missing `to` (string)"));
    assert_eq!(
        got.said,
        copy_core::copy_text("beContract.malformed.say", &[])
    );
    assert_eq!(got.raw.as_deref(), Some("missing `to` (string)"));
    assert_eq!(got.code, None);
    assert!(
        heard.contains("missing `to` (string)"),
        "诊断没记进日志：{heard}"
    );
    assert_eq!(
        malformed_said("d").coded("bad_args").code.as_deref(),
        Some("bad_args")
    );
}

/// `malformed_said`（与包着它的 `session_open::malformed`）有副作用（记一行 warn）⇒ 它只许在真错了的那条路上被调。
/// 写成急求值的实参（`.ok_or((码, malformed_said(..)))` · `.unwrap_or(..)` · `.map_or(默认, ..)` · `.or(..)` · `.and(..)`）的话，
/// 成功的那一趟也会记一行「请求格式不对」—— 日志说假话，一次性模式里还会混进 stderr。要写 `ok_or_else(|| ..)` 这类惰性形。
/// 人群：后端生产段全部 `.rs`；对账：扫到的 `malformed(` · `malformed_said(` 调用数要过一个下限（扫了个空集 ⇒ 红，不是绿）。
#[test]
fn malformed_is_never_an_eager_argument_guard() {
    const EAGER: &[&str] = &["ok_or", "unwrap_or", "map_or", "or", "and"];
    const CALLS: &[&str] = &["malformed(", "malformed_said("];
    let mut seen = 0usize;
    let mut bad = Vec::new();
    for (path, src) in
        guard_core::scan_tree_excluding(&guard_core::addr::backend_src_root(), &["rs"], &[])
    {
        let code = guard_core::addr::production_side_of(&path, &src);
        seen += CALLS.iter().map(|c| code.matches(c).count()).sum::<usize>();
        let b = code.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] != b'.' {
                i += 1;
                continue;
            }
            let name_end = b[i + 1..]
                .iter()
                .position(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
                .map_or(b.len(), |p| i + 1 + p);
            let name = &code[i + 1..name_end];
            if !EAGER.contains(&name) || b.get(name_end) != Some(&b'(') {
                i += 1;
                continue;
            }
            for arg in top_level_args(&code[name_end + 1..]) {
                let a = arg.trim_start();
                let lazy = a.starts_with('|') || a.starts_with("move |") || a.starts_with("move||");
                if !lazy && CALLS.iter().any(|c| a.contains(c)) {
                    let line = code[..i].matches('\n').count() + 1;
                    bad.push(format!("{}:{line} .{name}(…malformed(…)…)", path.display()));
                }
            }
            i = name_end;
        }
    }
    assert!(
        seen >= 100,
        "只扫到 {seen} 处 malformed( · malformed_said( —— 人群不对（树搬了？）"
    );
    assert!(
        bad.is_empty(),
        "malformed( · malformed_said( 写成了急求值的实参（成功那一趟也记一行日志），改 ok_or_else / unwrap_or_else / map_or_else 这类惰性形：\n{}",
        bad.join("\n")
    );
}

/// `s` 从左括号后一个字节起：回到配对的右括号为止、按顶层逗号切开的几个实参（跳过字符串 · 字符字面量里的括号）。
fn top_level_args(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut depth, mut start, mut i) = (0i32, 0usize, 0usize);
    let mut out = Vec::new();
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'\'' if b.get(i + 2) == Some(&b'\'') => i += 2,
            b'\'' if b.get(i + 1) == Some(&b'\\') => {
                while i + 1 < b.len() && b[i + 1] != b'\'' {
                    i += 1;
                }
                i += 1;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => {
                out.push(&s[start..i]);
                return out;
            }
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// 契约错那一串住共用的 `copy_core::said`、相对路径词法住 `plain-path-core` ⇒ 最底下这一层不认识拨号核心：
/// 清单的 `[dependencies]` 里没有 `ssh-dial`（它之上的每个包也就不再经这里传递依赖它）。
#[test]
fn the_common_layer_does_not_depend_on_the_dial_core() {
    let manifest = include_str!("../../../src/backend/common/Cargo.toml");
    let deps: Vec<&str> = manifest
        .split("\n[")
        .find(|s| s.starts_with("dependencies]"))
        .expect("清单里有 [dependencies]")
        .lines()
        .skip(1)
        .filter_map(|l| l.split(['=', '.']).next().map(str::trim))
        .filter(|n| !n.is_empty() && !n.starts_with('#'))
        .collect();
    assert!(deps.contains(&"copy-core"), "本条在空转：{deps:?}");
    assert!(
        !deps.contains(&"ssh-dial"),
        "`backend-common` 还依赖 `ssh-dial`：{deps:?}"
    );
}
