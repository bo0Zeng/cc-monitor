//! 测试源码里经 std 直接给文件设可执行位只在 `test_home::write_exe` 一处。
//!
//! 为什么：判据在本进程里直接写一份小程序、紧接着 exec 它，旁边别的判据线程正 fork 时，子进程在 fork 到 exec 之间也攥着那份写 fd
//! ⇒ exec ＝ ETXTBSY，偶发红。`write_exe` 由 `cp` 子进程落盘，本进程从没有过它的写端。目录改权限位（只读 · 进不去 · 改回来）
//! 经 `test_home::set_dir_mode`，它不收文件 —— 所以「带 x 位的权限」在别处出现，就是又有人自己给文件上了执行位。
//!
//! 认法（注释先抹掉；串的内容只在认 `chmod` 时看）：
//! - 设权限的口 —— `set_permissions(…)`（`fs::` 形 · 方法形 · 裸名）· `set_mode(…)` · `.mode(…)`（`OpenOptions` · `DirBuilder`）——
//!   实参里有带 x 位（`& 0o111 != 0`）的八进制字面量；或实参里的名字在同一个函数里由 `let` / 赋值绑到带 x 位的字面量上；
//!   或那个名字是所在函数的第 n 个形参、同一份文件里裸调它那一处的第 n 个实参带 x 位字面量。紧跟在 `!`（摘 x 位）· `&`（掩码）
//!   后面的字面量不算。
//! - 起 `chmod` 子进程：串字面量整串是 `chmod`（或 `/bin/chmod` 一类带路径的）、紧跟在 `Command::new(` 后面（程序名那一形，
//!   权限词在别的实参里、这里不看，一律算）；或串里一句命令行的 `chmod` 跳过开关后那个权限词设出 x 位（八进制有奇数位 ·
//!   符号形某一段 `+` / `=` 带 `x`）。只说「`chmod 600`」这一句修法的 · 摘 x 位的（`a-x` · `go-rwx`）不算。
//! - `fs::copy(…)`：连源文件的权限位一起抄，抄出来的是不是可执行的这里判不出 ⇒ 一律算（抄数据的改 `fs::read` ＋ `fs::write`）。
//!
//! 看不见的：十进制或十六进制写的权限值、模块级 `const` 里的权限值、闭包形参、经别的文件里的助手或跨两层形参传进去的、
//! `use std::fs::copy` 之后裸调的 `copy(…)`、`libc::chmod` 一类 FFI。
//! 产品自己改权限的判据（`platform::fs` 面的 `set_permissions`）也在人群里：判它改得上用不带 x 位的值，判的东西不变。
//! 人群：`tests/` 下的 `.rs`（含本目录），摘掉 `tests/devsched/`：开发调度是独立工作区、按设计不链 `test-home`，
//! 它那一份 `write_exe` 由它自己的 `support.rs` 收着。
//!
//! 5.1.5 立。可以删它的时候：本仓的判据不再自己起子进程 exec 现写的文件；或测试源码里 `write_exe` 以外再没有设可执行位的写法
//! （那时连 `write_exe` 一并删）。

use super::{equal, none, rule, Repo};

/// 唯一设可执行位的住处。
const HOME: &str = "src/common/test-home/src/lib.rs";

/// 摘掉的子树（理由见头注）。
const OUTSIDE: &str = "tests/devsched/";

/// 八进制字面量（`0o` 起头，去下划线、去类型后缀）的值；不是八进制 ⇒ `None`。
fn octal_at(b: &[u8], i: usize) -> Option<(u32, usize)> {
    let starts = b.get(i) == Some(&b'0')
        && b.get(i + 1) == Some(&b'o')
        && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'));
    if !starts {
        return None;
    }
    let mut j = i + 2;
    let mut digits = String::new();
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'_') {
        if b[j] != b'_' {
            digits.push(char::from(b[j]));
        }
        j += 1;
    }
    u32::from_str_radix(&digits, 8).ok().map(|v| (v, j))
}

/// `b[open]` 是 `(`：到配对的 `)` 为止那一段（不含两头）。配不上 ⇒ 到尾。
fn args_from(b: &[u8], open: usize) -> &[u8] {
    let mut depth = 0usize;
    for (k, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return &b[open + 1..k];
                }
            }
            _ => {}
        }
    }
    &b[open + 1..]
}

/// 带 x 位的八进制字面量。前面紧挨着 `!`（摘 x 位）或 `&`（拿它当掩码截取）的不算：两样都设不出 x 位。
fn has_exec_bits(seg: &[u8]) -> bool {
    (0..seg.len()).any(|i| {
        let prev = seg[..i].iter().rev().find(|c| !c.is_ascii_whitespace());
        !matches!(prev, Some(b'!' | b'&')) && octal_at(seg, i).is_some_and(|(v, _)| v & 0o111 != 0)
    })
}

/// 一段实参在顶层逗号处切开（括号 · 方括号里的逗号不切）。
fn split_args(seg: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (k, &c) in seg.iter().enumerate() {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&seg[start..k]);
                start = k + 1;
            }
            _ => {}
        }
    }
    out.push(&seg[start..]);
    out
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `b[at..]` 起头的那个词前后都不连着别的标识符字符。
fn word_at(b: &[u8], at: usize, len: usize) -> bool {
    (at == 0 || !is_ident(b[at - 1])) && b.get(at + len).is_none_or(|&c| !is_ident(c))
}

/// 一段里的标识符（去重，照出现序）。
fn idents(seg: &[u8]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < seg.len() {
        if (seg[i].is_ascii_alphabetic() || seg[i] == b'_') && (i == 0 || !is_ident(seg[i - 1])) {
            let start = i;
            while i < seg.len() && is_ident(seg[i]) {
                i += 1;
            }
            let w = std::str::from_utf8(&seg[start..i]).unwrap_or("");
            if !out.contains(&w) {
                out.push(w);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// `at` 所在的那个函数：（`fn` 那个词的偏移, 函数名）。不在函数里 ⇒ `None`。
fn fn_head(code: &str, at: usize) -> Option<(usize, String)> {
    let b = code.as_bytes();
    let mut head = &code[..at];
    while let Some(k) = head.rfind("fn ") {
        if k == 0 || !is_ident(b[k - 1]) {
            let name = code[k + 3..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            return Some((k, name));
        }
        head = &head[..k];
    }
    None
}

/// `body` 里 `name` 被绑上的那几句（`let [mut] name … ;` · `name = …;` · `name |= …;`）里有带 x 位的字面量。
fn bound_with_exec_bits(body: &[u8], name: &str) -> bool {
    let n = name.as_bytes();
    let mut from = 0;
    while let Some(k) = find(&body[from..], n).map(|k| from + k) {
        from = k + 1;
        if !word_at(body, k, n.len()) {
            continue;
        }
        let before = std::str::from_utf8(&body[..k]).unwrap_or("").trim_end();
        let is_let = before.ends_with("let") || before.ends_with("let mut");
        let after = std::str::from_utf8(&body[k + n.len()..])
            .unwrap_or("")
            .trim_start();
        let assigns = (after.starts_with('=') && !after.starts_with("=="))
            || after.starts_with("|=")
            || (is_let && after.starts_with(':'));
        if (is_let || assigns) && {
            let rest = &body[k..];
            let end = rest.iter().position(|&c| c == b';').unwrap_or(rest.len());
            has_exec_bits(&rest[..end])
        } {
            return true;
        }
    }
    false
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// `name` 是 `head` 那个函数的第几个形参；同一份文件里裸调它（`<函数名>(`：不是 `fn <函数名>(` 那一处、不是 `.<函数名>(` 方法形）
/// 那一处、同一个位置上的实参带 x 位字面量。
fn param_fed_exec_bits(code: &str, head: usize, fname: &str, name: &str) -> bool {
    let b = code.as_bytes();
    let Some(open) = code[head..].find('(').map(|k| head + k) else {
        return false;
    };
    let Some(at) = split_args(args_from(b, open)).iter().position(|p| {
        std::str::from_utf8(p)
            .unwrap_or("")
            .split_once(':')
            .is_some_and(|(n, _)| n.trim().trim_start_matches("mut ").trim() == name)
    }) else {
        return false;
    };
    if fname.is_empty() {
        return false;
    }
    let call = format!("{fname}(");
    let mut from = 0;
    while let Some(k) = code[from..].find(&call).map(|k| from + k) {
        from = k + 1;
        let is_def = code[..k].trim_end().ends_with("fn");
        let is_method = k > 0 && b[k - 1] == b'.';
        if word_at(b, k, fname.len())
            && !is_def
            && !is_method
            && split_args(args_from(b, k + fname.len()))
                .get(at)
                .is_some_and(|a| has_exec_bits(a))
        {
            return true;
        }
    }
    false
}

/// 设权限那几个口里设出带 x 位的那几处（偏移）。`code` 是只留代码的那一份（[`crate::code_only`]）。
fn perm_hits(code: &str) -> Vec<usize> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    for needle in ["set_permissions(", "set_mode(", ".mode("] {
        let mut from = 0;
        while let Some(at) = code[from..].find(needle).map(|k| from + k) {
            let open = at + needle.len() - 1;
            from = open + 1;
            let word = needle.trim_start_matches('.').trim_end_matches('(');
            let w_at = open - word.len();
            if !word_at(b, w_at, word.len()) {
                continue;
            }
            let args = args_from(b, open);
            let fed = has_exec_bits(args)
                || fn_head(code, at).is_some_and(|(head, fname)| {
                    idents(args).into_iter().any(|id| {
                        bound_with_exec_bits(&b[head..at], id)
                            || param_fed_exec_bits(code, head, &fname, id)
                    })
                });
            if fed {
                out.push(w_at);
            }
        }
    }
    out
}

/// 起 `chmod` 子进程的那几处（偏移）。去掉注释、串留着的那一份里，串字面量里的 `chmod` 是：
/// 整串就是它、串前紧挨着 `Command::new(`（程序名）；或一句命令行里的一个词（前面是串头或空白 · `;` · `&` · `|` · `(`，后面跟空白）。
fn chmod_hits(src: &str) -> Vec<usize> {
    let kept: Vec<char> = crate::code_and_strings(src, crate::Lang::Rust)
        .chars()
        .collect();
    let quoted: Vec<char> = crate::code_only_quoted(src, crate::Lang::Rust)
        .chars()
        .collect();
    let offsets: Vec<usize> = src.char_indices().map(|(o, _)| o).collect();
    let mut out = Vec::new();
    for i in 1..kept.len().saturating_sub(5) {
        let in_literal = quoted.get(i) == Some(&' ') && kept[i] != ' ';
        if !in_literal || kept[i..i + 5].iter().collect::<String>() != "chmod" {
            continue;
        }
        let opens = quoted[i - 1] == '"';
        let closes = quoted[i + 5] == '"';
        // 程序名那一形：串头（往回越过 `/bin/` 一类路径）到 `chmod` 收尾，串前紧挨着 `Command::new(`。
        let start = (0..i).rev().find(|&j| quoted[j] == '"');
        let program = closes
            && start.is_some_and(|j| {
                let path: String = kept[j + 1..i].iter().collect();
                let before: String = quoted[..j].iter().collect();
                (path.is_empty() || (path.starts_with('/') && path.ends_with('/')))
                    && !path.contains(char::is_whitespace)
                    && before.trim_end().ends_with("Command::new(")
            });
        let shell_word = (opens || matches!(kept[i - 1], ' ' | '\t' | ';' | '&' | '|' | '('))
            && !closes
            && kept[i + 5].is_whitespace()
            && sets_exec_bits(&kept[i + 5..]);
        if program || shell_word {
            out.push(offsets.get(i).copied().unwrap_or(0));
        }
    }
    out
}

/// 命令行里 `chmod` 之后那一截：跳过开关（`--…` · `-R` `-v` 一类只由 `Rcfhv` 拼的），头一个权限词设出 x 位：
/// 八进制形有奇数位；符号形逗号分开的某一段是 `+` / `=`，后面的权限里有 `x` / `X`（`-x` · `go-rwx` 是摘，不算）。
fn sets_exec_bits(rest: &[char]) -> bool {
    let line: String = rest
        .iter()
        .take_while(|c| **c != '"' && **c != '\n')
        .collect();
    let is_switch = |w: &&str| {
        w.starts_with("--")
            || (w.len() > 1 && w.starts_with('-') && w[1..].chars().all(|c| "Rcfhv".contains(c)))
    };
    line.split_whitespace()
        .find(|w| !is_switch(w))
        .is_some_and(|w| {
            if w.chars().all(|c| c.is_digit(8)) {
                return w.chars().any(|c| c.to_digit(8).is_some_and(|d| d % 2 == 1));
            }
            w.split(',').any(|clause| {
                clause
                    .find(['+', '='])
                    .is_some_and(|k| clause[k + 1..].contains(['x', 'X']))
                    && !clause[..clause.find(['+', '=']).unwrap_or(0)].contains('-')
            })
        })
}

/// `fs::copy(…)` 那几处（偏移）。
fn copy_hits(code: &str) -> Vec<usize> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find("fs::copy(").map(|k| from + k) {
        from = at + 1;
        if at == 0 || !is_ident(b[at - 1]) {
            out.push(at);
        }
    }
    out
}

/// 一段源码里设出带 x 位权限 · 起 `chmod` · 连权限抄文件的那几处：各给起点的字节偏移。
fn hits(src: &str) -> Vec<usize> {
    let code = crate::code_only(src);
    let mut out = perm_hits(&code);
    out.extend(chmod_hits(src));
    out.extend(copy_hits(&code));
    out.sort_unstable();
    out.dedup();
    out
}

/// `at` 落在哪个函数里（往前找最近的 `fn <名>`）。
fn fn_around(code: &str, at: usize) -> String {
    fn_head(code, at).map(|(_, name)| name).unwrap_or_default()
}

/// `tests/`（摘掉 [`OUTSIDE`]）里设出带 x 位权限的那几处：`<住址> · fn <函数名>`。
fn found(repo: &Repo) -> Vec<String> {
    repo.with_rules()
        .under(&["tests"], &["rs"])
        .into_iter()
        .filter(|f| !super::is_under(&f.rel, OUTSIDE))
        .flat_map(|f| {
            let text = f.text();
            let code = crate::code_only(text);
            hits(text)
                .into_iter()
                .map(|at| format!("{} · fn {}", f.rel, fn_around(&code, at)))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn only_write_exe_sets_exec_bits_in_tests() {
    rule(|repo| {
        let home = repo.file(HOME).text();
        let code = crate::code_only(home);
        let homes: Vec<String> = hits(home)
            .into_iter()
            .map(|at| fn_around(&code, at))
            .collect();
        equal(
            "test-home 里设可执行位的函数",
            homes,
            ["write_exe".to_string()],
        );

        // 正控：在别处直写一份，每一形各一处，当场认得出（a 字面量 · b 补上 x 位再设回去 · c 经 let 绑的变量 · d 经形参、
        // 同一份文件里调它那一处带 x 位 · e 方法形 · f 裸名 · g `OpenOptions` 的 `.mode` · h `DirBuilder` 的 `.mode` ·
        // i / i2 起 `chmod` 程序（裸名 · 带路径）· j / j2 `sh -c` 那一句里的 `chmod`（`+x` · 跳过开关后的 `u=rx`）· k `fs::copy`）。
        // 反控：经 write_exe / set_dir_mode 的、各口不带 x 位的（字面量形 · 方法形 · 裸名 · `DirBuilder` · `OpenOptions`）、
        // 摘 x 位或拿它当掩码的、读权限来比的、变量绑着 x 位却没交给设权限的口的、形参那一位只喂过不带 x 位的值（同名方法形喂的不算）、
        // 串里只是名字叫 chmod 的 · 只说修法的 · 摘 x 位的 chmod、写在串里 · 注释里的、devsched 那棵里的不算。
        let planted = Repo::synthetic(&[
            (
                "tests/backend/planted_tests.rs",
                "fn a(p: &Path) {\n\
                 \x20   std::fs::write(p, \"#!/bin/sh\\n\").unwrap();\n\
                 \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
                 }\n\
                 fn b(p: &Path) {\n\
                 \x20   let mut perm = std::fs::metadata(p).unwrap().permissions();\n\
                 \x20   perm.set_mode(perm.mode() | 0o100);\n\
                 \x20   std::fs::set_permissions(p, perm).unwrap();\n\
                 }\n\
                 fn c(p: &Path) {\n\
                 \x20   let bits = 0o750;\n\
                 \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(bits)).unwrap();\n\
                 }\n\
                 fn d(p: &Path, m: u32) {\n\
                 \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();\n\
                 }\n\
                 fn d_caller(p: &Path) {\n\
                 \x20   d(p, 0o700);\n\
                 }\n\
                 fn e(p: &Path) {\n\
                 \x20   let f = std::fs::File::open(p).unwrap();\n\
                 \x20   f.set_permissions(std::fs::Permissions::from_mode(0o755)).unwrap();\n\
                 }\n\
                 fn f(p: &Path) {\n\
                 \x20   set_permissions(p, Permissions::from_mode(0o711)).unwrap();\n\
                 }\n\
                 fn g(p: &Path) {\n\
                 \x20   std::fs::OpenOptions::new().write(true).create(true).mode(0o755).open(p).unwrap();\n\
                 }\n\
                 fn h(p: &Path) {\n\
                 \x20   std::fs::DirBuilder::new().mode(0o700).create(p).unwrap();\n\
                 }\n\
                 fn i(p: &Path) {\n\
                 \x20   std::process::Command::new(\"chmod\").arg(\"+x\").arg(p).status().unwrap();\n\
                 }\n\
                 fn i2(p: &Path) {\n\
                 \x20   std::process::Command::new(\"/bin/chmod\").arg(\"u=rwx\").arg(p).status().unwrap();\n\
                 }\n\
                 fn j(p: &str) {\n\
                 \x20   std::process::Command::new(\"sh\").args([\"-c\", &format!(\"chmod +x {p}\")]).status().unwrap();\n\
                 }\n\
                 fn j2(p: &str) {\n\
                 \x20   std::process::Command::new(\"sh\").args([\"-c\", &format!(\"chmod -R go-w,u=rx {p}\")]).status().unwrap();\n\
                 }\n\
                 fn k(from: &Path, to: &Path) {\n\
                 \x20   std::fs::copy(from, to).unwrap();\n\
                 }\n",
            ),
            (
                "tests/backend/clean_tests.rs",
                "fn c(p: &Path, d: &Path) {\n\
                 \x20   test_home::write_exe(p, \"#!/bin/sh\\n\");\n\
                 \x20   test_home::set_dir_mode(d, 0o755);\n\
                 \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();\n\
                 \x20   let s = \"std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))\";\n\
                 \x20   // std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755));\n\
                 \x20   reset_mode(0o755);\n\
                 }\n\
                 fn m(p: &Path) {\n\
                 \x20   let want = 0o755;\n\
                 \x20   let mut perm = std::fs::metadata(p).unwrap().permissions();\n\
                 \x20   assert_eq!(perm.mode() & 0o777, want);\n\
                 \x20   perm.set_mode(perm.mode() & !0o111);\n\
                 \x20   std::fs::OpenOptions::new().write(true).mode(0o600).open(p).unwrap();\n\
                 }\n\
                 fn q(p: &Path, m: u32) {\n\
                 \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();\n\
                 }\n\
                 fn q_callers(p: &Path, x: &X) {\n\
                 \x20   q(p, 0o644);\n\
                 \x20   x.q(p, 0o755);\n\
                 \x20   let f = std::fs::File::open(p).unwrap();\n\
                 \x20   f.set_permissions(std::fs::Permissions::from_mode(0o644)).unwrap();\n\
                 \x20   set_permissions(p, Permissions::from_mode(0o600)).unwrap();\n\
                 \x20   std::fs::DirBuilder::new().mode(0o600).create(p).unwrap();\n\
                 \x20   perm.set_mode(perm.mode() & 0o777 & !0o111);\n\
                 }\n\
                 fn n(scene: &str) -> String {\n\
                 \x20   if scene == \"chmod\" { return copy_text(\"x.op.chmod\"); }\n\
                 \x20   assert!(scene.contains(\"chmod 600\"));\n\
                 \x20   sh(\"chmod a-x f; chmod go-rwx f; chmod -x f\");\n\
                 \x20   face.copy(scene)\n\
                 }\n",
            ),
            (
                "tests/devsched/support.rs",
                "fn w(p: &Path) { std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap(); }\n",
            ),
        ]);
        let control = found(&planted);
        assert_eq!(
            control,
            [
                "tests/backend/planted_tests.rs · fn a",
                "tests/backend/planted_tests.rs · fn b",
                "tests/backend/planted_tests.rs · fn c",
                "tests/backend/planted_tests.rs · fn d",
                "tests/backend/planted_tests.rs · fn e",
                "tests/backend/planted_tests.rs · fn f",
                "tests/backend/planted_tests.rs · fn g",
                "tests/backend/planted_tests.rs · fn h",
                "tests/backend/planted_tests.rs · fn i",
                "tests/backend/planted_tests.rs · fn i2",
                "tests/backend/planted_tests.rs · fn j",
                "tests/backend/planted_tests.rs · fn j2",
                "tests/backend/planted_tests.rs · fn k",
            ],
            "正控认错了：直写的每一形各该认出一处、别的一处都不该认"
        );
        none(
            "测试源码在 `test_home::write_exe` 之外给文件设了可执行位（现写现 exec 的改经 `write_exe`；目录改经 `test_home::set_dir_mode`）",
            found(repo),
            control.len(),
        );
    });
}
