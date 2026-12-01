//! **对外文案表的 Rust 取文口** —— 全仓 Rust 一侧唯一的一份实现，各宿主直接调它。
//!
//! 要求：「**所有对外文案与报错都从一张表来**（结构化的 key → 文本，插值点留在表里）」；
//! 决定 2 逐字「**一份文件，两侧各读，零转换**」。
//!
//! # 为什么住共享 crate、不住某一个宿主里
//!
//! 读它的有三方：monitor（界面进程）· 常驻后端（`src/backend`，自己出句子）
//! · `creds-core`（被上面两方同时链接，自己也有要对人说的话）。
//! 住在任一宿主里，`creds-core` 就够不着它，只能各写一份取文实现。
//!
//! # 纪律（与 TS 那一侧 `src/frontend/ui/copy-table.ts::copyText` 同一套，判据住 `tests/copy/copy-table.vitest.ts`）
//!
//! - key 必须是字面量（判据按调用形状从 `.rs` 里抠 `copy_text("…", &[…])`，与表两向相等）；
//! - 参数是 `&[("名", 值)]` 的数组字面量，名的集合 == 表里那一条的 `args`；
//! - 占位符只许具名 `{name}`。
//!
//! # 表从哪来
//!
//! 表的内容由叶子交进来（[`install`]）：编译期内嵌只在 `copy-table` 那一包，叶子（后端二进制 · monitor · 文件窗口 ·
//! 手机核心）入口头一件事 `copy_table::install()`。本包与链它的几十个包不读表的内容 ⇒ 改一句文案只重编 copy-table 与那几个叶子。
//! 远端那台后端说的是它自己那一版的话（与它的行为同版）。
//! 没装（各包的测试 · 例子）⇒ 运行时读盘上那几份（[`table_on_disk`]，目录路径编译期定、内容不进编译），读不到 ⇒ 空表、每句 `〔键〕`。
//!
//! 另住失败时不说话的那一类理由（[`Why`]，经 [`Discard`] 丢掉一个 `Result`），与 [`said::Said`] 是一对：
//! 失败了说什么 / 为什么不说。

use std::sync::OnceLock;

/// 过渡：还没改成装表的叶子（后端二进制 · 手机核心）照旧取本包内嵌的那一张，读它的那份测试（`read_face_tests.rs`）还没换成 [`table`]；
/// 那几处改好之后连同 `build.rs` 一起删。判据 `tests/common/copy-table/lib_tests.rs` 的 `NOT_YET_*` 名单钉着它只许减。
pub const TABLE_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/table.json"));

/// 文案表那几份住的目录（编译期定的是路径，不是内容）：没装表时 [`table_on_disk`] 读它。
const TABLE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../shared/copy/table");

static INSTALLED: OnceLock<&'static str> = OnceLock::new();

/// 叶子把内嵌的那一张（形状 `{"entries": {键: 条目}}`）交进来，之后取文都取它（装得比第一次取文晚也照样换过来）。
/// 再调一次不换（头一次交的那一张作数）。
pub fn install(table_json: &'static str) {
    let _first = INSTALLED.set(table_json);
}

/// 叶子交进来的那一张原文；没装 ⇒ `None`。判据核「装上的就是内嵌的那一份」用它。
pub fn installed() -> Option<&'static str> {
    INSTALLED.get().copied()
}

/// 盘上 [`TABLE_DIR`] 底下那几份并成的一张（并法 [`merge::merge_parts`]）；读不成 · 并不成 ⇒ 那一句错。
pub fn table_on_disk() -> Result<serde_json::Map<String, serde_json::Value>, String> {
    merge::merge_parts(&merge::read_parts(std::path::Path::new(TABLE_DIR))?)
}

/// 取文用的那一张：装了 ⇒ 叶子交来的；没装 ⇒ 盘上读的（过渡期：本包内嵌的）。判据对拍键集合用它。
pub fn table() -> &'static serde_json::Map<String, serde_json::Value> {
    entries()
}

fn parse_table(json: &str) -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("entries").and_then(|e| e.as_object()).cloned())
        .unwrap_or_default()
}

mod civil;
mod count;
mod duration;
mod path;
mod peer;
mod size;
mod text;
pub use civil::civil_from_days;
pub use count::{count_short, count_text};
pub use discard::{Discard, Why};
pub use duration::{clock, format_duration, format_elapsed, rel_duration, short_duration};
pub use path::{home_short, home_short_bytes};
pub use peer::{
    backend_differs, backend_old, local_machine, machine_word, offline, peer_machine,
    reply_unreadable, unavailable, write_refused,
};
pub use reason::{code_reason, io_reason, sftp_status_reason, spawn_reason};
pub use size::size_text;
pub use text::{clip, clip_flat, collapse_ws, first_line};
pub mod detail;
pub mod discard;
pub mod machine;
mod merge;
pub mod reason;
pub mod said;

/// 装了 ⇒ 装进来的那一张（解析一次）；没装 ⇒ 没装时那一张（解析一次）。每次先看装没装，
/// 所以第一次取文早于 `install` 也不会把没装时那一张定死。
fn entries() -> &'static serde_json::Map<String, serde_json::Value> {
    static FROM_LEAF: OnceLock<serde_json::Map<String, serde_json::Value>> = OnceLock::new();
    static UNINSTALLED: OnceLock<serde_json::Map<String, serde_json::Value>> = OnceLock::new();
    match INSTALLED.get() {
        Some(json) => FROM_LEAF.get_or_init(|| parse_table(json)),
        None => UNINSTALLED.get_or_init(|| parse_table(TABLE_JSON)),
    }
}

/// 取一条文案并填上具名占位符。
///
/// 表里没有这个 key ⇒ 回 `〔key〕`（走不到：`copy-table.vitest.ts` 把 `.rs` 的每个调用点与表两向对拍；
/// 但不许 panic —— 一句话缺了不该拖垮它所在的那条路）。
///
/// 表里那一条登记的参数少给了 ⇒ 调试档当场 panic（[`args_short`]；测试都在这一档：判据里少传一个参
/// 不再出一句带 `{名}` 的半成品混过去）；发行档照填给了的、没给的原样留 `{名}`（金样 `_differences` 登记着）。多给的不用。
///
/// **单趟**：从左到右扫一遍模板，`{名}` 且这个名给了值 ⇒ 换成值，**值本身不再被扫**。
/// 不逐个参数对整串 `replace`：那样前一个参数的值里若含 `{后一个参数名}`，会被后一个再换一遍：插值重新解释了值。
/// 与前端填插值那一趟 `copy-fill.ts::fillCopy` 同形（金样 `tests/__fixtures__/copy-interpolation.golden.json` 两侧各对）。
///
/// 〔`rules.json` C-L5〕值与相邻汉字之间的空格随值定（[`join_seams`]）：「{machine}上」与「{machine} 上」同一个意思。
pub fn copy_text(key: &str, args: &[(&str, &str)]) -> String {
    let Some(zh) = entries()
        .get(key)
        .and_then(|e| e.get("zh"))
        .and_then(|z| z.as_str())
    else {
        return format!("〔{key}〕");
    };
    if cfg!(debug_assertions) {
        if let Some(why) = args_short(key, args) {
            panic!("{why}");
        }
    }
    // 「字面 · 值 · 字面 · 值 … 字面」交替；没给值的 `{x}` 算字面。
    let mut parts: Vec<String> = vec![String::new()];
    let mut rest = zh;
    while let Some(open) = rest.find('{') {
        parts
            .last_mut()
            .expect("parts 恒非空")
            .push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let given = after.find('}').and_then(|close| {
            let name = &after[..close];
            args.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (close, *v))
        });
        match given {
            Some((close, value)) => {
                parts.push(value.to_string());
                parts.push(String::new());
                rest = &after[close + 1..];
            }
            // 不是一个给了值的占位符 ⇒ 这个 `{` 原样留下，从它后面接着扫（`{a{b}` 里的 `{b}` 照样认）。
            None => {
                parts.last_mut().expect("parts 恒非空").push('{');
                rest = after;
            }
        }
    }
    parts.last_mut().expect("parts 恒非空").push_str(rest);
    join_seams(&parts)
}

/// 「少给了参数」只判这一处：表里那一条登记的 `args` 都给了 ⇒ `None`；否则说是哪条、少了哪个。
/// 多给的不判（共用一套参数的几处照给全集，用不上的那几个不进句子）；表里那一条不在 ⇒ `None`（缺键另有它的处置）。
fn args_short(key: &str, args: &[(&str, &str)]) -> Option<String> {
    let short: Vec<&str> = entries()
        .get(key)?
        .get("args")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|w| !args.iter().any(|(n, _)| n == w))
        .collect();
    // 程序员错（调用方是我们自己的代码）⇒ 英文诊断，不进文案表。
    (!short.is_empty()).then(|| format!("copy_text({key}): missing args {}", short.join(", ")))
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

fn is_ascii_visible(c: char) -> bool {
    matches!(c, '!'..='~')
}

/// 一道接缝两边的字：汉字挨着 ASCII 可见字符 ⇒ 要一个空格（`Some(true)`）；汉字挨着汉字 ⇒ 不要（`Some(false)`）；别的（全角标点 · 空白 · 其它文字）⇒ 不管。
fn seam_wants(a: char, b: char) -> Option<bool> {
    let (ha, hb) = (is_han(a), is_han(b));
    if (ha && is_ascii_visible(b)) || (is_ascii_visible(a) && hb) {
        Some(true)
    } else if ha && hb {
        Some(false)
    } else {
        None
    }
}

/// 拼回一句：`parts` 是「字面 · 值 · 字面 · 值 … 字面」交替（字面可为空）。每个非空的值与它两边的**模板字**之间
/// 按 [`seam_wants`] 补上或拿掉**一个**空格；接缝上两个以上空格是排版，照留；两个值之间只隔空格的那一段不动。
/// 与前端 `copy-fill.ts::joinSeams` 同形（两侧各对插值金样）。
fn join_seams(parts: &[String]) -> String {
    let mut lit: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| if i % 2 == 0 { p.clone() } else { String::new() })
        .collect();
    let mut i = 1;
    while i < parts.len() {
        let v = &parts[i];
        let (Some(first), Some(last)) = (v.chars().next(), v.chars().next_back()) else {
            i += 2;
            continue;
        };
        // 左边：前一段字面的尾巴
        let l: Vec<char> = lit[i - 1].chars().collect();
        let l_space = l.len() >= 2 && l[l.len() - 1] == ' ' && l[l.len() - 2] != ' ';
        let lc = if l_space {
            l.get(l.len() - 2)
        } else {
            l.last()
        };
        if let Some(&lc) = lc {
            match seam_wants(lc, first) {
                Some(true) if !l_space => lit[i - 1].push(' '),
                Some(false) if l_space => {
                    lit[i - 1].pop();
                }
                _ => {}
            }
        }
        // 右边：后一段字面的开头
        if i + 1 < lit.len() {
            let r: Vec<char> = lit[i + 1].chars().collect();
            let r_space = r.len() >= 2 && r[0] == ' ' && r[1] != ' ';
            let rc = if r_space { r.get(1) } else { r.first() };
            if let Some(&rc) = rc {
                match seam_wants(last, rc) {
                    Some(true) if !r_space => lit[i + 1].insert(0, ' '),
                    Some(false) if r_space => {
                        lit[i + 1].remove(0);
                    }
                    _ => {}
                }
            }
        }
        i += 2;
    }
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i % 2 == 0 {
                lit[i].as_str()
            } else {
                p.as_str()
            }
        })
        .collect()
}

/// 同一条文案，但要一个 `&'static str`（**没有参数**的那种）。
///
/// 后端有几处的类型刻意是 `&'static str`（例：`accounts::relay::table::Rejected::why` ——
/// 「进日志是安全的由类型兜着，不是由记得别把文件内容塞进来兜着」）。句子进表之后不许为了它
/// 把类型放宽成 `String`：每个调用点展开成一个自己的 `static LazyLock<String>`，取一次、住一辈子。
///
/// 判据（`tests/copy/copy-table.vitest.ts::rustRefsIn`）把 `copy_static!("…")` 与 `copy_text("…", &[…])`
/// 一样收进「引用」一侧：key 必须是紧跟的字符串字面量，没有参数。
#[macro_export]
macro_rules! copy_static {
    ($key:literal) => {{
        static TEXT: ::std::sync::LazyLock<::std::string::String> =
            ::std::sync::LazyLock::new(|| $crate::copy_text($key, &[]));
        TEXT.as_str()
    }};
}

/// 带上限整读一份超了上限那一句（唯一一处）：`cap` 是上限的字节数；量得出实际大小（`size`）⇒ 一并说，量不出（读的途中长过上限）⇒ 只说上限。
/// 后端碰盘那一口与手机核心读本机文件都调它，不各拼一份。
pub fn over_cap_text(cap: u64, size: Option<u64>) -> String {
    let c = cap.to_string();
    match size {
        Some(n) => copy_text(
            "beFs.readRegularCapped.tooBigSized",
            &[("cap", &c), ("size", &n.to_string())],
        ),
        None => copy_text("beFs.readRegularCapped.tooBig", &[("cap", &c)]),
    }
}

/// 一段文字里有没有表里那一条（占位处任意值；取文口在接缝上补 / 删的那一个空格可有可无）。
///
/// 给测试按文案键断言用：值事先算不出、只要那一句在 ⇒ `assert!(copy_matches("键", &text))`，
/// 改表值不撞，改键 / 删键撞。表里没有这个键 ⇒ `false`。
pub fn copy_matches(key: &str, text: &str) -> bool {
    copy_matches_with(key, &[], text)
}

/// 同 [`copy_matches`]，但给出的那几个占位值要按位置出现在文字里（没给的占位处仍是任意值）。
///
/// 给「那一句在、而且那一格是这个数」的断言用（例：`PATH 上的 {pathDirs} 个目录` 里那个数是 0）。
pub fn copy_matches_with(key: &str, known: &[(&str, &str)], text: &str) -> bool {
    let Some(zh) = entries()
        .get(key)
        .and_then(|e| e.get("zh"))
        .and_then(|z| z.as_str())
    else {
        return false;
    };
    // 固定段与给了值的占位交替成一串，各自按顺序找；没给值的占位是两段之间的任意字。
    let mut frags: Vec<&str> = Vec::new();
    let mut rest = zh;
    while let Some(open) = rest.find('{') {
        match rest[open..].find('}') {
            Some(close)
                if rest[open + 1..open + close]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric())
                    && close > 1 =>
            {
                frags.push(&rest[..open]);
                let name = &rest[open + 1..open + close];
                if let Some((_, v)) = known.iter().find(|(k, _)| *k == name) {
                    frags.push(v);
                }
                rest = &rest[open + close + 1..];
            }
            _ => break,
        }
    }
    frags.push(rest);
    let last = frags.len() - 1;
    let mut at = 0;
    for (i, f) in frags.iter().enumerate() {
        let mut f = *f;
        if i > 0 {
            f = f.strip_prefix(' ').unwrap_or(f);
        }
        if i < last {
            f = f.strip_suffix(' ').unwrap_or(f);
        }
        if f.is_empty() {
            continue;
        }
        match text[at..].find(f) {
            Some(p) => at += p + f.len(),
            None => return false,
        }
    }
    true
}

#[cfg(test)]
#[path = "../../../../tests/common/copy-core/lib_tests.rs"]
mod tests;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
