//! **每份落盘文件一处 [`Doc`](super::Doc) 声明** —— 扫描型判据（读三态 · 状态 / 缓存两种的行为本身由 `own_state_tests` 的 S6 · S7 钉）。
//!
//! | # | 判据 | 正控 |
//! |---|---|---|
//! | D1 | 经 `Own` 写（`own.write(` · `own.write_streamed(`，空白不计）的生产文件里都有 `Doc` 声明（从声明表取的 `Doc::of(` · 挂升级步的 `upgrade!(`） | 写了没声明的一份 ⇒ 红 |
//! | D2 | 声明只住 `const` 条目（`const X: Doc<…> = Doc::…(`），落点 `rel` 全仓不重名 | 声明写在调用里 · 两份同名 ⇒ 红 |
//! | D3 | 账本型（`Ledger` · `Journal`）声明只住 `const` 条目、声明了它的文件不直接 `own.write(`；一次变动写的字节有上界、与文件总长无关（4 KiB 与 4 MiB 两种底本同样 N 次变动：不压实的每次只写那一行，总写 ≤ 3 × 行长之和 ＋ 初始底本） | 写在调用里 · 声明了还整份写 ⇒ 红 |
//!
//! 盲区：写句柄不叫 `own` 的那一处 D1 看不见（今天全仓写句柄都叫 `own` / `self.own`）。

/// 声明的写法：从表取（`Doc::of(` · 挂升级步的 `upgrade!(`）。
const CTORS: [&str; 2] = ["Doc::of(", "upgrade!("];

fn production_files() -> Vec<(String, String)> {
    let root = guard_core::addr::backend_src_root();
    guard_core::scan_tree_excluding(&root, &["rs"], &[])
        .into_iter()
        .map(|(p, src)| {
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            (rel, guard_core::production_code(&src))
        })
        .collect()
}

fn squeezed(src: &str) -> String {
    src.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 经 `Own` 写、却没有 `Doc` 声明的那几份。
fn writers_without_doc(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        // 原子写的本体与读写口（`Doc::write`）本身：它们就是声明住的那一层。
        .filter(|(rel, _)| rel != "platform/fs/own.rs" && rel != "common/own_state.rs")
        .filter_map(|(rel, src)| {
            let s = squeezed(src);
            let writes = s.contains("own.write(") || s.contains("own.write_streamed(");
            let declares = CTORS.iter().any(|c| s.contains(c));
            (writes && !declares).then(|| rel.clone())
        })
        .collect()
}

/// 每一处声明：（文件, 落点那一格的原文）；不在 `const` 条目里的那几处进第二张表。
fn declarations(files: &[(String, String)]) -> (Vec<(String, String)>, Vec<String>) {
    let mut decls = vec![];
    let mut loose = vec![];
    for (rel, src) in files {
        if rel == "common/own_state.rs" {
            continue;
        }
        let s = squeezed(src);
        for ctor in CTORS {
            let mut from = 0;
            while let Some(i) = s[from..].find(ctor).map(|i| i + from) {
                from = i + ctor.len();
                let head = &s[..i];
                let item = head.rfind([';', '}', '{']).map_or(head, |j| &head[j + 1..]);
                let item = item.trim_start_matches(|c| c != 'c');
                if !(item.starts_with("const") || item.contains(")const"))
                    || !item.contains(":Doc<")
                {
                    loose.push(format!(
                        "{rel}：…{}",
                        &item[item.len().saturating_sub(60)..]
                    ));
                    continue;
                }
                let arg = s[from..].split(',').next().unwrap_or("").to_string();
                decls.push((rel.clone(), arg));
            }
        }
    }
    (decls, loose)
}

fn duplicated(decls: &[(String, String)]) -> Vec<String> {
    let mut seen = std::collections::BTreeMap::<&str, &str>::new();
    let mut dup = vec![];
    for (rel, arg) in decls {
        if let Some(first) = seen.insert(arg, rel) {
            dup.push(format!("{arg}：{first} · {rel}"));
        }
    }
    dup
}

#[test]
fn d1_every_file_written_through_own_declares_its_doc() {
    let files = production_files();
    let writers = files
        .iter()
        .filter(|(_, s)| squeezed(s).contains("own.write"))
        .count();
    // 下限只防扫法坏：整份经 `Doc::write` 写的那几份不再直接 `own.write`，不在这群里。
    assert!(
        writers >= 12,
        "经 Own 写的文件只扫到 {writers} 份：扫法坏了"
    );
    let missing = writers_without_doc(&files);
    assert!(
        missing.is_empty(),
        "经 Own 写、没有 Doc 声明（读上限 · 状态还是缓存说不清）：{missing:#?}"
    );
}

#[test]
fn d1_positive_control_a_writer_without_doc_is_caught() {
    let fake = |src: &str| vec![("x/y.rs".to_string(), src.to_string())];
    let bare = "fn f(own: &Own) { self.own\n    .write_streamed(&file, &held, |f| Ok(())); }";
    assert_eq!(writers_without_doc(&fake(bare)), vec!["x/y.rs".to_string()]);
    let declared = "const D: Doc<X> = Doc::of(&R);\nfn f() { own.write(&f, &h, &b); }";
    assert!(writers_without_doc(&fake(declared)).is_empty());
}

#[test]
fn d2_docs_are_const_items_and_their_places_are_unique() {
    let (decls, loose) = declarations(&production_files());
    assert!(decls.len() >= 19, "声明只扫到 {} 份：扫法坏了", decls.len());
    assert!(loose.is_empty(), "Doc 声明不在 const 条目里：{loose:#?}");
    let dup = duplicated(&decls);
    assert!(dup.is_empty(), "两份声明落点同名：{dup:#?}");
}

#[test]
fn d2_positive_control_loose_and_duplicated_docs_are_caught() {
    let fake = |src: &str| vec![("x/y.rs".to_string(), src.to_string())];
    let (_, loose) = declarations(&fake("fn f() { let d: Doc<X> = Doc::of(&R); }"));
    assert_eq!(loose.len(), 1, "写在调用里的那一份没认出来");
    let (decls, loose) = declarations(&fake(
        "pub(crate) const A: Doc<X> = upgrade!(R, [s]);\nconst B: Doc<Y> = upgrade!(R, [t]);",
    ));
    assert!(loose.is_empty(), "{loose:?}");
    assert_eq!(duplicated(&decls).len(), 1, "同名落点没认出来");
}

// ── D3：账本型的一次变动写的字节有上界，与文件总长无关 ───────────────────────────

/// 声明了账本型（`Ledger::of(` · `Ledger::with(` · `Journal::of(`）却直接 `own.write(` 的那几份（整份写只许经声明那一口）。
fn ledgers_writing_whole(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(rel, _)| rel != "common/own_state.rs")
        .filter_map(|(rel, src)| {
            let s = squeezed(src);
            let ledger = LEDGER_CTORS.iter().any(|c| s.contains(c));
            (ledger && (s.contains("own.write(") || s.contains("own.append("))).then(|| rel.clone())
        })
        .collect()
}

/// 账本型声明的写法。
const LEDGER_CTORS: [&str; 3] = ["Ledger::of(", "Ledger::with(", "Journal::of("];

/// 账本型声明只住 `const` 条目（`const X: Ledger<…> = …` · `const X: Journal = …`）。
fn loose_ledgers(files: &[(String, String)]) -> Vec<String> {
    let mut loose = vec![];
    for (rel, src) in files {
        if rel == "common/own_state.rs" {
            continue;
        }
        let s = squeezed(src);
        for ctor in LEDGER_CTORS {
            let mut from = 0;
            while let Some(i) = s[from..].find(ctor).map(|i| i + from) {
                from = i + ctor.len();
                let head = &s[..i];
                let item = head.rfind([';', '}', '{']).map_or(head, |j| &head[j + 1..]);
                let item = item.trim_start_matches(|c| c != 'c');
                let typed = item.contains(":Ledger<") || item.contains(":Journal=");
                if !(item.starts_with("const") || item.contains(")const")) || !typed {
                    loose.push(format!(
                        "{rel}：…{}",
                        &item[item.len().saturating_sub(60)..]
                    ));
                }
            }
        }
    }
    loose
}

#[test]
fn d3_ledgers_are_const_items_and_never_written_whole_by_hand() {
    let files = production_files();
    let declared = files
        .iter()
        .filter(|(rel, s)| {
            rel != "common/own_state.rs" && LEDGER_CTORS.iter().any(|c| squeezed(s).contains(c))
        })
        .count();
    assert!(declared >= 2, "账本型声明只扫到 {declared} 份：扫法坏了");
    let loose = loose_ledgers(&files);
    assert!(loose.is_empty(), "账本型声明不在 const 条目里：{loose:#?}");
    let whole = ledgers_writing_whole(&files);
    assert!(whole.is_empty(), "声明了账本型却直接整份写：{whole:#?}");
}

#[test]
fn d3_positive_control_loose_and_whole_writing_ledgers_are_caught() {
    let fake = |src: &str| vec![("x/y.rs".to_string(), src.to_string())];
    assert_eq!(
        loose_ledgers(&fake("fn f() { let j = Journal::of(&R); }")).len(),
        1
    );
    assert!(loose_ledgers(&fake("const J: Journal = Journal::of(&R);")).is_empty());
    assert!(loose_ledgers(&fake("const L: Ledger<B> = Ledger::of(&R, &S);")).is_empty());
    let bad = "const J: Journal = Journal::of(&R);\nfn f() { own.write(&a, &h, &b); }";
    assert_eq!(
        ledgers_writing_whole(&fake(bad)),
        vec!["x/y.rs".to_string()]
    );
}

/// 一份底本垫到 `pad` 字节，做 `n` 次各改一个键（键等宽 ⇒ 每行等长）：回（初始底本字节, 每行字节, 追加的那几次各写几字节, 总写字节）。
fn run_ledger(name: &str, pad: usize, n: u64) -> (u64, u64, Vec<u64>, u64) {
    use super::tests::{set, Tally, TL};
    let base = test_home::scratch(name);
    std::fs::create_dir_all(base.join("data")).expect("data");
    let own = crate::platform::fs::Own::issue_roots(&base, &base.join("data"));
    let dir = own.path("v").expect("dir");
    own.ensure_dir(&dir).expect("mkdir");
    let held = own.lock(&dir).expect("lock");
    let seed = Tally {
        pad: "x".repeat(pad),
        ..Tally::default()
    };
    let (mut l, first) = TL.replace(&own, &dir, &held, seed).expect("seed");
    drop(held);
    let (mut appends, mut total, mut line) = (vec![], 0, 0);
    for i in 0..n {
        let (next, w) = set(
            &own,
            &dir,
            Some(&l),
            &format!("key-{i:06}-{}", "y".repeat(600)),
            1_000_000 + i,
        );
        if w.rewrote == 0 {
            appends.push(w.appended);
            line = w.appended;
        }
        total += w.bytes();
        l = next;
    }
    std::fs::remove_dir_all(&base).ok();
    (first.rewrote, line, appends, total)
}

#[test]
fn d3_a_ledger_change_writes_bytes_bounded_by_the_change_not_the_file() {
    const N: u64 = 150;
    let (small0, small_line, small_appends, small_total) = run_ledger("d3-small", 4 << 10, N);
    let (big0, big_line, big_appends, big_total) = run_ledger("d3-big", 4 << 20, N);
    assert!(
        big0 > 1000 * small0 / 2,
        "两份底本没拉开：{small0} · {big0}"
    );
    // 不压实的那几次：每次写的就是那一行，与底本多大无关。
    assert_eq!(
        small_line, big_line,
        "同样的变动、底本大小不同，每行字节不同"
    );
    assert!(small_appends
        .iter()
        .chain(&big_appends)
        .all(|w| *w == small_line));
    // 小底本攒过压实线压实过；大底本 N 行都没到线，一次没压实。
    assert!(
        small_appends.len() < N as usize,
        "小底本一次都没压实（判据没走到压实那一支）"
    );
    assert_eq!(big_appends.len(), N as usize, "大底本没到压实线也整份写了");
    assert_eq!(big_total, N * big_line, "大底本写的总字节不是 N 行之和");
    // 总写 ≤ 3 × 行长之和 ＋ 一份初始底本。
    for (base0, total) in [(small0, small_total), (big0, big_total)] {
        assert!(
            total <= 3 * N * small_line + base0,
            "写的总字节 {total} 超过 3 × {N} × {small_line} + {base0}"
        );
    }
}
