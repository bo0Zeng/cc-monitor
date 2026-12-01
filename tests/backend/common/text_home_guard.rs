//! **截断加省略号 · 取首个非空行 · 压空白，Rust 生产代码只住 `copy-core/src/text.rs`** —— 扫描型判据。
//!
//! | # | 判据 | 正控 |
//! |---|---|---|
//! | T1 | 手写压空白（`split_whitespace()` 收集后 `.join(`）零处 | 写一处 ⇒ 红 |
//! | T2 | 手写首个非空行（`.lines()` 后 `.find(` 判 `is_empty()`）零处 | 写一处 ⇒ 红 |
//! | T3 | 「接一个省略号」的写法（`push('…')` · 字面量里占位符紧跟「…」收尾，如 `"{}…"`）只在豁免名单那几份、数目恰如登记（两向：名单那份没了那一处也红） | 手写一处截断加省略号 ⇒ 红 |
//!
//! 人群：整个产品的 Rust 生产代码（去注释、去测试段）——`src/` 底下的 `.rs`，除外三样（[`excluded`]）：三样写法的家 [`HOME`]、
//! 判据自己的库 `common/guard-core/`、`devsched/`（架构上只许依赖 life-core，见 `src/devsched/Cargo.toml` 头注，引不到 copy-core）；
//! 每一棵都有份、总份数不低于 [`MIN_FILES`] 由
//! [`the_population_is_every_product_rust_tree`] 钉。豁免名单的处数之和记在 [`ELLIPSIS_EXEMPT_CAP`]，那个上限登在
//! guard-core 的 `exit_debt_base_tests::CEILINGS`，对着与 main 的分叉点只许变小。文案句里的「…」（理由 · 提示）不是截断，T3 不认；
//! 盲区：省略号经变量拼进来、或另写成 `\u{2026}` 的，T3 看不见。T2 认不出 `.filter(…is_empty()).next()` · 判空写成
//! `len() > 0` / `!= ""` · 迭代器先存进变量、下一条语句再 `.find(` 的；「同一条表达式」不看字面量里的括号（[`statement`]）。

use std::collections::BTreeMap;

/// 三样的家（只有它许写）。
const HOME: &str = "common/copy-core/src/text.rs";

/// 有「接一个省略号」写法、但不是「截到几个字再接省略号」的那几份（份 · 处数 · 为什么）。
const ELLIPSIS_EXEMPT: &[(&str, usize, &str)] = &[
    (
        "backend/agents/beat.rs",
        1,
        "命令概要里省掉后半截（`cd …`），不按字数截",
    ),
    (
        "backend/footprint/chores/mod.rs",
        1,
        "上游地址里的密钥那一段换成省略号（遮，不截）",
    ),
];

/// [`ELLIPSIS_EXEMPT`] 的处数之和：同一张名单的上限，登在 guard-core 的 `exit_debt_base_tests::CEILINGS`，比分叉点只许变小。
const ELLIPSIS_EXEMPT_CAP: usize = 2;

/// 人群除外的三样（`src/` 下的相对路径前缀）：三样写法的家 · 判据自己的库 · `devsched/`（架构上只许依赖 life-core，引不到 copy-core）。
const EXCLUDED: &[&str] = &[HOME, "common/guard-core/", "devsched/"];

fn excluded(rel: &str) -> bool {
    EXCLUDED.iter().any(|e| rel.starts_with(e))
}

/// 整棵 `src/` 的 `.rs`（`src/` 下的相对路径 · 去注释、去测试段的生产代码），还没除外。
fn every_rust_file() -> Vec<(String, String)> {
    let src = guard_core::addr::repo_src_root();
    guard_core::scan_tree_excluding(&src, &["rs"], &[])
        .into_iter()
        .map(|(p, code)| {
            let rel = p
                .strip_prefix(&src)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            (rel, guard_core::production_code(&code))
        })
        .collect()
}

/// 人群：[`every_rust_file`] 除外 [`excluded`] 那三样。
fn production_files() -> Vec<(String, String)> {
    every_rust_file()
        .into_iter()
        .filter(|(rel, _)| !excluded(rel))
        .collect()
}

fn squeezed(src: &str) -> String {
    src.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `rest` 里这一条表达式到哪收尾：同层的 `;` · `,`（match 分支 · 结构体字段 · 实参之间）、同层开的块（`for … {` · `if … {` 的体）、或收掉外层的那个右括号
/// （函数尾的 `}` · 实参尾的 `)`），先到的那个。括号里的块（闭包体）照常算在里面。
fn statement(rest: &str) -> &str {
    let mut depth = 0usize;
    for (i, c) in rest.char_indices() {
        match c {
            '{' if depth == 0 => return &rest[..i],
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return &rest[..i],
            ')' | ']' | '}' => depth -= 1,
            ';' | ',' if depth == 0 => return &rest[..i],
            _ => {}
        }
    }
    rest
}

/// 每一处 `from` 之后、这一条语句（[`statement`]）里，有没有 `then`（同一条表达式里）。
fn chained(code: &str, from: &str, then: &[&str]) -> usize {
    code.match_indices(from)
        .filter(|(i, _)| {
            let stmt = statement(&code[i + from.len()..]);
            then.iter().all(|t| stmt.contains(t))
        })
        .count()
}

/// 手写压空白的开头：按空白切开、直接收集（中间 `take(n)` 取头几个词的不算，那是挑词）。
const COLLAPSE_HEAD: &str = "split_whitespace().collect";

/// 「接一个省略号」的写法处数（注释已剥、空白已去）：`push('…')`，或字面量里占位符紧跟「…」收尾（`"{}…"` · `"{cut}…"`）。
fn ellipsis_appends(squeezed: &str) -> usize {
    squeezed.matches("push('…')").count() + squeezed.matches("}…\"").count()
}

#[test]
fn t1_no_hand_written_whitespace_collapse() {
    let hits: Vec<String> = production_files()
        .iter()
        .filter(|(_, c)| chained(&squeezed(c), COLLAPSE_HEAD, &[".join("]) > 0)
        .map(|(rel, _)| rel.clone())
        .collect();
    assert!(
        hits.is_empty(),
        "手写压空白（应调 copy_core::collapse_ws / clip_flat）：{hits:?}"
    );
}

#[test]
fn t2_no_hand_written_first_line() {
    let hits: Vec<String> = production_files()
        .iter()
        .filter(|(_, c)| chained(&squeezed(c), ".lines()", &[".find(", "is_empty()"]) > 0)
        .map(|(rel, _)| rel.clone())
        .collect();
    assert!(
        hits.is_empty(),
        "手写首个非空行（应调 copy_core::first_line）：{hits:?}"
    );
}

#[test]
fn t3_ellipsis_only_where_registered() {
    let found: BTreeMap<String, usize> = production_files()
        .into_iter()
        .map(|(rel, c)| (rel, ellipsis_appends(&squeezed(&c))))
        .filter(|(_, n)| *n > 0)
        .collect();
    let want: BTreeMap<String, usize> = ELLIPSIS_EXEMPT
        .iter()
        .map(|(f, n, _)| ((*f).to_string(), *n))
        .collect();
    assert_eq!(
        found, want,
        "「接一个省略号」的写法与豁免名单对不上：多出的是手写截断（应调 copy_core::clip / clip_flat），少了的那条从名单删掉"
    );
}

/// 人群至少这么多份（遍历坏了 · 剥过头 ⇒ 三条在空转）。
const MIN_FILES: usize = 600;

/// 人群里必须各有文件的那几棵（相对 `src/`）：产品里写 Rust 的每一棵。
const TREES: &[&str] = &["backend/", "common/", "comms/", "frontend/", "mobile/"];

/// 人群是整个产品的 Rust 生产树：上面那几棵各有文件、总份数不低于下限（除外的三样只由 [`excluded`] 一处判）。
#[test]
fn the_population_is_every_product_rust_tree() {
    let files = production_files();
    assert!(
        files.len() >= MIN_FILES,
        "人群只有 {} 份（下限 {MIN_FILES}）—— 遍历坏了",
        files.len()
    );
    for tree in TREES {
        assert!(
            files.iter().any(|(rel, _)| rel.starts_with(tree)),
            "人群里没有 `src/{tree}` 的文件 —— 那一棵的手写截断看不见"
        );
    }
    // 除外的每一样都真摘到东西（改了名却没跟上 ⇒ 那一样悄悄回到人群里）。
    let all = every_rust_file();
    for e in EXCLUDED {
        assert!(
            all.iter().any(|(rel, _)| rel.starts_with(e)),
            "除外的 `src/{e}` 一份都没摘到 —— 它搬家了，`EXCLUDED` 跟着改"
        );
    }
}

/// 豁免名单的处数之和与上限相等（上限对分叉点只许变小，在 guard-core 的 `exit_debt_base_tests` 判）。
#[test]
fn the_exempt_list_matches_its_cap() {
    let sum: usize = ELLIPSIS_EXEMPT.iter().map(|(_, n, _)| n).sum();
    assert_eq!(
        sum, ELLIPSIS_EXEMPT_CAP,
        "`ELLIPSIS_EXEMPT` 共 {sum} 处、`ELLIPSIS_EXEMPT_CAP` 记 {ELLIPSIS_EXEMPT_CAP}：名单改短了就把上限一起改小（上限只许变小）"
    );
}

/// 正控：三条判法认得出手写的那几形（判法坏了会零命中地绿）。
#[test]
fn the_scans_recognise_the_hand_written_shapes() {
    let collapse = "let t = s.split_whitespace().collect::<Vec<_>>().join(\" \");";
    assert_eq!(chained(&squeezed(collapse), COLLAPSE_HEAD, &[".join("]), 1);
    let two = "Some(l.split_whitespace().take(2).collect::<Vec<_>>().join(\" \"))";
    assert_eq!(chained(&squeezed(two), COLLAPSE_HEAD, &[".join("]), 0);
    let first = "let l = s.lines().map(str::trim).find(|l| !l.is_empty())?;";
    assert_eq!(
        chained(&squeezed(first), ".lines()", &[".find(", "is_empty()"]),
        1
    );
    let first2 = "s.lines().find(|l| !l.trim().is_empty()).unwrap_or(\"\");";
    assert_eq!(
        chained(&squeezed(first2), ".lines()", &[".find(", "is_empty()"]),
        1
    );
    // 反控：取所有非空行的函数收在尾部的 `}`，不越过它去下一个函数里凑 `.find(`（devsched `config.rs` 那一形）。
    let two_fns = "fn reqs(&self) -> Vec<Row> { self.get(\"req\").lines().filter(|l| !l.trim().is_empty()).map(Row::parse).collect() }\n\
                   fn check(&self) { let r = KEYS.iter().find(|k| k.is_empty()); }";
    assert_eq!(
        chained(&squeezed(two_fns), ".lines()", &[".find(", "is_empty()"]),
        0
    );
    // 反控：`for` 头上的 `.lines()` 收在块的 `{`，不读进循环体（`screens/hands/canvas.rs` 那一形）。
    let for_head =
        "for l in tsv.lines().skip(1) { let c = l.split('\\t').find(|x| x.is_empty()); }";
    assert_eq!(
        chained(&squeezed(for_head), ".lines()", &[".find(", "is_empty()"]),
        0
    );
    // 正控：闭包体在括号里，照常算在这一条里。
    let closure_body = "let l = s.lines().find(|l| { !l.trim().is_empty() });";
    assert_eq!(
        chained(
            &squeezed(closure_body),
            ".lines()",
            &[".find(", "is_empty()"]
        ),
        1
    );
    // 正控：`if let` · `match` 头上与不带 `;` 的函数尾表达式，照常认得出。
    for hit in [
        "if let Some(l) = s.lines().find(|l| !l.is_empty()) { f(l) }",
        "match s.lines().find(|l| !l.trim().is_empty()) { Some(l) => l, None => \"\" }",
        "fn head(s: &str) -> Option<&str> { s.lines().map(str::trim).find(|l| !l.is_empty()) }",
    ] {
        assert_eq!(
            chained(&squeezed(hit), ".lines()", &[".find(", "is_empty()"]),
            1,
            "{hit}"
        );
    }
    // 反控：实参尾的 `)` · 同层的 `,`（match 分支 · 结构体字段）收尾，不读进旁边那一项。
    for miss in [
        "f(s.lines().count()); g(v.iter().find(|x| x.is_empty()))",
        "match k { A => s.lines().count(), B => v.iter().find(|x| x.is_empty()).is_some() }",
        "Foo { a: s.lines().count(), b: v.iter().find(|x| x.is_empty()) }",
    ] {
        assert_eq!(
            chained(&squeezed(miss), ".lines()", &[".find(", "is_empty()"]),
            0,
            "{miss}"
        );
    }
    let words = "let f: Vec<&str> = line.split_whitespace().collect();";
    assert_eq!(chained(&squeezed(words), COLLAPSE_HEAD, &[".join("]), 0);
    assert_eq!(ellipsis_appends(&squeezed("format!(\"{}…\", &s[..i])")), 1);
    assert_eq!(ellipsis_appends(&squeezed("format!(\"{cut}…\")")), 1);
    assert_eq!(ellipsis_appends(&squeezed("out.push('…');")), 1);
    // 文案句里的省略号不是截断。
    assert_eq!(
        ellipsis_appends(&squeezed("reason = \"等那一下（…）再说\"")),
        0
    );
}
