//! 存量名单的上限只许变小：此刻的上限不比基线上那一版（[`crate::baseline_text`]，与 main 分叉点）大。
//! 上限与名单住同一个改动面，同一次提交就能一起抬；对着分叉点判，抬的那一次在这条分支上一直红，提交了也不变绿。
//!
//! 管的几个上限登在 [`CEILINGS`]：退出债名单（`tests/frontend/ui/exit-debt.json` 的 `ceiling`）· 功能判据的两张公共欠账
//! （后端 `feature_edges_guard.rs` · 界面 `public-no-feature.vitest.ts` 的 `PUBLIC_DEBT_CAP`）· 登记点名的实现不在自己功能里的欠账
//! （后端 `registry_owner_guard.rs` 的 `REGISTRY_DEBT_CAP`）· 多功能包里越过对方公开面的欠账（后端 `feature_public_guard.rs` 的 `PAST_PUBLIC_CAP`）·
//! 后端三张逐处登记的名单的处数（`adapter_among_guard.rs` 的 `REASONED_CAP` · `text_home_guard.rs` 的 `ELLIPSIS_EXEMPT_CAP` ·
//! `no_timer_guard.rs` 的 `STALE_FALLBACK_CAP`；各自那份判名单与上限相等）· 失败那一句直接用下层原话的登记（`raw_said_guard.rs` 的 `LEDGER_CAP`）·
//! 语料变量上的裸匹配欠账（`needle_anchor_debt.txt` 的行数）。基线上那份文件还没有那个 const ⇒ 那一项没有可比的，过。
//! 名单自身（条数 == 上限 · 两向相等 · 每条带理由）在各自那份判据里判；「对着基线只许变小」与别的存量名单一样只在这里判，基线读法只此一份。

use std::path::Path;

/// 一个上限怎么读：JSON 名单顶层的 `"ceiling"`，或源码里 `const <名字>` 的整数值。
#[derive(Clone, Copy)]
enum Reader {
    /// 按格分组的退出债名单（没有 `"groups"` 的是换成两句之前的旧形，不是同一张名单 ⇒ 基线上不算）。
    ExitDebtCeiling,
    /// `const <名字>[: 类型] = <数>;`（Rust · TS 同一形）。
    Const(&'static str),
    /// 一行一处的欠账名单：非空、不以 `#` 打头的行数。
    Lines,
}

/// 只许变小的上限：`(住址, 怎么读)`。
const CEILINGS: &[(&str, Reader)] = &[
    ("tests/frontend/ui/exit-debt.json", Reader::ExitDebtCeiling),
    (
        "tests/backend/stream/feature_edges_guard.rs",
        Reader::Const("PUBLIC_DEBT_CAP"),
    ),
    (
        "tests/frontend/ui/public-no-feature.vitest.ts",
        Reader::Const("PUBLIC_DEBT_CAP"),
    ),
    (
        "tests/backend/stream/registry_owner_guard.rs",
        Reader::Const("REGISTRY_DEBT_CAP"),
    ),
    (
        "tests/backend/stream/feature_public_guard.rs",
        Reader::Const("PAST_PUBLIC_CAP"),
    ),
    (
        "tests/backend/adapter_among_guard.rs",
        Reader::Const("REASONED_CAP"),
    ),
    (
        "tests/backend/common/text_home_guard.rs",
        Reader::Const("ELLIPSIS_EXEMPT_CAP"),
    ),
    (
        "tests/backend/no_timer_guard.rs",
        Reader::Const("STALE_FALLBACK_CAP"),
    ),
    (
        "tests/common/guard-core/rules/raw_said_guard.rs",
        Reader::Const("LEDGER_CAP"),
    ),
    (
        "tests/common/guard-core/rules/needle_anchor_debt.txt",
        Reader::Lines,
    ),
];

/// 名单正文里顶层那一格 `"ceiling": <数>`；没有那一格（不是这一形的名单）⇒ `None`。
fn ceiling_of(text: &str) -> Option<u64> {
    let at = text.find("\"ceiling\"")? + "\"ceiling\"".len();
    let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// 源码里 `const <名字>[: 类型] = <数>` 的数：`const <名字>` 后面紧跟（不接着名字字符）的 `= <数>`；没有那一句 ⇒ `None`。
fn const_of(text: &str, name: &str) -> Option<u64> {
    let needle = format!("const {name}");
    let mut from = 0;
    while let Some(k) = text[from..].find(&needle) {
        let at = from + k + needle.len();
        from = at;
        let rest = &text[at..];
        if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let Some(eq) = rest.find('=') else { continue };
        if rest[..eq].contains(['\n', ';']) {
            continue;
        }
        let digits: String = rest[eq + 1..]
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(n) = digits.parse() {
            return Some(n);
        }
    }
    None
}

/// 一版正文里那个上限；读不出 ⇒ `None`。
fn read(text: &str, reader: Reader) -> Option<u64> {
    match reader {
        Reader::ExitDebtCeiling => ceiling_of(text),
        Reader::Const(name) => const_of(text, name),
        Reader::Lines => Some(
            text.lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .count() as u64,
        ),
    }
}

/// 此刻那一版比基线那一版的上限大 ⇒ 那一句。基线上没有这份 · 读不出 · （退出债）不是按格分组的名单 ⇒ 没有可比的上限，过。
/// 此刻那一版读不出 ⇒ 当场抛（读法与名单脱钩了，不许当成过）。
fn grown(what: &str, now: &str, base: Option<&str>, reader: Reader) -> Option<String> {
    let now_c = read(now, reader).unwrap_or_else(|| panic!("{what} 里读不出上限"));
    let base_c = base
        .filter(|b| !matches!(reader, Reader::ExitDebtCeiling) || b.contains("\"groups\""))
        .and_then(|b| read(b, reader))?;
    (now_c > base_c).then(|| format!("{what}：上限 {now_c} 比基线上的 {base_c} 大 —— 名单只许删"))
}

/// 一个上限登记的名字（报错用）。
fn label(path: &str, reader: Reader) -> String {
    match reader {
        Reader::ExitDebtCeiling => format!("{path} 的 ceiling"),
        Reader::Const(name) => format!("{path} 的 {name}"),
        Reader::Lines => format!("{path} 的行数"),
    }
}

#[test]
fn the_ceilings_never_grow_past_the_baseline() {
    let root: &Path = &crate::addr::repo_root();
    let mut bad = Vec::new();
    for (path, reader) in CEILINGS {
        let what = label(path, *reader);
        let now = std::fs::read_to_string(root.join(path))
            .unwrap_or_else(|e| panic!("{path} 读不动：{e}"));
        let base =
            crate::baseline_text(root, path).unwrap_or_else(|e| panic!("`{path}` 读不到基线：{e}"));
        bad.extend(grown(&what, &now, base.as_deref(), *reader));
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// 判法自己：长了 ⇒ 红；持平 · 变小 ⇒ 过；基线上没有这份或没有那一格 ⇒ 过；读法认得出空白与别处的同名词。
#[test]
fn growing_is_red_and_shrinking_or_no_baseline_is_not() {
    let e = Reader::ExitDebtCeiling;
    let at = |n: u64| {
        format!(
            "{{\n  \"why\": \"ceiling = 各格之和\",\n  \"ceiling\" :  {n},\n  \"groups\": []\n}}\n"
        )
    };
    assert!(grown("x", &at(11), Some(&at(10)), e).is_some());
    assert_eq!(grown("x", &at(10), Some(&at(10)), e), None);
    assert_eq!(grown("x", &at(9), Some(&at(10)), e), None);
    assert_eq!(grown("x", &at(9), None, e), None);
    assert_eq!(grown("x", &at(9), Some("{\"groups\": []}"), e), None);
    assert_eq!(
        grown("x", &at(500), Some("{\"rows\": [], \"ceiling\": 121}"), e),
        None,
        "旧形的名单不是同一张"
    );
    assert_eq!(ceiling_of(&at(1712)), Some(1712));

    let c = Reader::Const("PUBLIC_DEBT_CAP");
    let rs = |n: u64| {
        format!(
            "/// `PUBLIC_DEBT_CAP` = 上限\nconst PUBLIC_DEBT_CAP_X: usize = 99;\nconst PUBLIC_DEBT_CAP: usize = {n};\n"
        )
    };
    let ts = |n: u64| format!("const PUBLIC_DEBT_CAP = {n};\n");
    assert!(grown("x", &rs(17), Some(&rs(16)), c).is_some());
    assert!(grown("x", &ts(14), Some(&ts(13)), c).is_some());
    assert_eq!(grown("x", &rs(16), Some(&rs(16)), c), None);
    assert_eq!(grown("x", &ts(12), Some(&ts(13)), c), None);
    assert_eq!(grown("x", &ts(13), Some("没有那一句"), c), None);
    assert_eq!(const_of(&rs(16), "PUBLIC_DEBT_CAP"), Some(16));
    assert_eq!(
        const_of("const PAST_PUBLIC_CAP: usize = 20;", "PAST_PUBLIC_CAP"),
        Some(20)
    );

    // 一行一处的欠账名单：数非空、不以 `#` 打头的行。
    let l = Reader::Lines;
    let debt = |n: usize| {
        let mut t = String::from("# 头注\n\n");
        for i in 0..n {
            t.push_str(&format!("a.rs\tx.contains(\"{i}\"\n"));
        }
        t
    };
    assert_eq!(read(&debt(3), l), Some(3));
    assert!(grown("x", &debt(4), Some(&debt(3)), l).is_some());
    assert_eq!(grown("x", &debt(3), Some(&debt(3)), l), None);
    assert_eq!(grown("x", &debt(2), Some(&debt(3)), l), None);
    assert_eq!(grown("x", &debt(2), None, l), None);
}
