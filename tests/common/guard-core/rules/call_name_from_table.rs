//! **后端命令的名与码只从契约那一处取**：后端不另写一份契约里已有的字面量。
//!
//! - 命令名：cmd-wire `calls!` 表（`src/common/cmd-wire/src/call.rs`）是命令身份唯一的声明。后端那一块
//!   `impl … Command for X {` 写的命令在表里（名字在表里，或 `type Req = …` 的末段是表里的入参）⇒ 只许写 `by_call!(入参)`，
//!   不许再写字面 `const NAME: &'static str = "…"`：两份字面量只改一处，编译器不报，手机 · 壳照表发，后端照自己那份答。
//! - 码：faces 把下层交上来的失败翻成这一条的错码，经码表那一处（`typed::of_fail` · `Codes::of_code`），
//!   不在 `code.as_deref()` 后面自己拼字面码（下层改了拼写，这里静默落进兜底那一格）。还这么写的那几份登在 [`CODE_DEBT`]（只许减）。
//!
//! 认法（文本近似，如实写）：在剥了注释与测试段的生产代码里认；`impl … Command for X {` 那一块截到它后面第一个顶格的 `}`。

use super::{equal, none, rule};
use std::collections::BTreeSet;

/// `calls!` 表里的（入参类型名 · 命令名）。
fn table() -> (BTreeSet<String>, BTreeSet<String>) {
    let rows = guard_core::call_rows();
    assert!(
        rows.len() > 20,
        "`calls!` 表只读出 {} 行 —— 读法坏了",
        rows.len()
    );
    let reqs = rows.iter().map(|(r, _)| r.clone()).collect();
    let names = rows.into_iter().map(|(_, n)| n).collect();
    (reqs, names)
}

/// 一段生产代码里自己写了字面名、而命令在 `calls!` 表里的那几块：(实现它的类型名, 字面名)。
fn literal_names(
    code: &str,
    reqs: &BTreeSet<String>,
    names: &BTreeSet<String>,
) -> Vec<(String, String)> {
    const HEAD: &str = "Command for ";
    // `const NAME:` 之后头一个 `"` 起是名字（`&'static str` · `&str` 两种写法都认）。
    const KEY: &str = "const NAME:";
    let mut hits = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find(HEAD) {
        let start = from + at + HEAD.len();
        from = start;
        let Some(open) = code[start..].find('{') else {
            break;
        };
        let ty = code[start..start + open].trim().to_string();
        let body_from = start + open;
        let body_to = code[body_from..]
            .find("\n}")
            .map_or(code.len(), |n| body_from + n);
        let body = &code[body_from..body_to];
        let Some(k) = body.find(KEY) else {
            continue;
        };
        let decl = &body[k + KEY.len()..];
        let decl = &decl[..decl.find(';').unwrap_or(decl.len())];
        let Some(q) = decl.find('"') else {
            continue;
        };
        let name: String = decl[q + 1..].chars().take_while(|c| *c != '"').collect();
        let req = body.find("type Req =").map(|r| {
            let rest = &body[r + "type Req =".len()..];
            let rest = &rest[..rest.find(';').unwrap_or(rest.len())];
            rest.rsplit("::").next().unwrap_or(rest).trim().to_string()
        });
        if names.contains(&name) || req.is_some_and(|r| reqs.contains(&r)) {
            hits.push((ty, name));
        }
    }
    hits
}

#[test]
fn commands_in_the_call_table_take_their_name_by_call() {
    rule(|repo| {
        let (reqs, names) = table();
        let sample = r#"
impl Command for Literal {
    const NAME: &'static str = "session-arrive";
    type Req = ArriveAsk;
}
impl Command for ByReq {
    const NAME: &'static str = "made-up-name";
    type Req = cmd_wire::sessions::session::ArriveAsk;
}
impl Command for ByCall {
    typed::by_call!(ArriveAsk);
}
impl Command for OffTable {
    const NAME: &'static str = "made-up-name";
    type Req = NoArgs;
}
impl Command for ShortRef {
    const NAME: &str = "session-arrive";
    type Req = NoArgs;
}
"#;
        let control = literal_names(sample, &reqs, &names);
        assert_eq!(
            control,
            vec![
                ("Literal".to_string(), "session-arrive".to_string()),
                ("ByReq".to_string(), "made-up-name".to_string()),
                ("ShortRef".to_string(), "session-arrive".to_string()),
            ],
            "认法坏了"
        );
        let found: Vec<(String, String, String)> = repo
            .under(&["src/backend"], &["rs"])
            .into_iter()
            .flat_map(|f| {
                literal_names(f.prod(), &reqs, &names)
                    .into_iter()
                    .map(|(t, n)| (f.rel.clone(), t, n))
            })
            .collect();
        none(
            "`calls!` 表里的命令在后端又写了一份字面名（改写 `by_call!(入参)`）",
            found,
            control.len(),
        );
    });
}

/// faces 里还自己拼字面码翻下层失败的那几份（文件 → 处数）。改好一份就从这里删掉（两向相等）。
const CODE_DEBT: &[(&str, usize)] = &[
    (
        "src/backend/faces/machines/footprint/footprint_report_face.rs",
        1,
    ),
    ("src/backend/faces/sessions/launch/session_batch_face.rs", 1),
    ("src/backend/faces/sessions/session_send.rs", 1),
    (
        "src/backend/faces/sessions/terminals/terminals_board_face.rs",
        1,
    ),
];

/// 一段生产代码里 `code.as_deref()` 之后跟字面码的处数：`== Some("…")` · `!= Some("…")` · `, Some("…")`，
/// 或 `match ….code.as_deref() {` 那一块里出现 `Some("…")`（配括号不看字符串里的花括号；块里值位上的 `Some("…")` 也算一处）。
/// `if let Some("…") = ….code.as_deref()` 这种字面码在前的写法认不出。
fn literal_codes(code: &str) -> usize {
    const AT: &str = "code.as_deref()";
    let mut n = 0;
    let mut from = 0;
    while let Some(at) = code[from..].find(AT) {
        let after = from + at + AT.len();
        from = after;
        let rest = code[after..].trim_start();
        if let Some(r) = rest
            .strip_prefix("==")
            .or_else(|| rest.strip_prefix("!="))
            .or_else(|| rest.strip_prefix(','))
        {
            if r.trim_start().starts_with("Some(\"") {
                n += 1;
            }
            continue;
        }
        if rest.starts_with('{') {
            let mut depth = 0usize;
            let mut end = rest.len();
            let mut in_str = false;
            let mut escaped = false;
            for (i, c) in rest.char_indices() {
                if in_str {
                    match c {
                        _ if escaped => escaped = false,
                        '\\' => escaped = true,
                        '"' => in_str = false,
                        _ => {}
                    }
                    continue;
                }
                match c {
                    '"' => in_str = true,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = i;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if rest[..end].contains("Some(\"") {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn faces_turn_lower_codes_through_the_code_table() {
    rule(|repo| {
        let sample = r#"
if e.code.as_deref() == Some("id_reused") {}
match s.code.as_deref() {
    Some("bad_args") => 1,
    _ => 2,
}
match s.code.as_deref() {
    Some(cmd_wire::UNKNOWN_COMMAND) => 1,
    _ => 2,
}
debug_assert_eq!(s.code.as_deref(), Some("fork_failed"));
if f.code.as_deref() == Some(MALFORMED) {}
if f.code.as_deref() != Some("gone") {}
match f.code.as_deref() {
    Some(K) => "{",
    _ => "x",
}
"#;
        assert_eq!(literal_codes(sample), 4, "认法坏了");
        let found: Vec<(String, usize)> = repo
            .under(&["src/backend/faces"], &["rs"])
            .into_iter()
            .map(|f| (f.rel.clone(), literal_codes(f.prod())))
            .filter(|(_, n)| *n > 0)
            .collect();
        equal(
            "faces 里在 `code.as_deref()` 后面自己拼字面码的（改经 `typed::of_fail` / `Codes::of_code`）",
            found,
            CODE_DEBT.iter().map(|(f, n)| (f.to_string(), *n)),
        );
    });
}
