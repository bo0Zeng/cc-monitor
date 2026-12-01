//! 存：译文账写了另起一份读读得回、同 (id, at, lang) 后写的盖先写的、读不懂当没有下一次写盖掉；「译」开关 · 目标语言读不懂当全关 · `zh`；
//! 没译成的账记了查得到、按会话清掉。家目录在临时目录里。

use super::{alts, put_alts, Row};
use crate::control::translate::failed::FailBook;
use crate::control::translate::lang::{lang, set_lang};
use crate::control::translate::on::{is_on, on_sids, set_on};
use crate::platform::fs::Own;
use cmd_wire::sessions::record::md::{Inl, MdBlock};
use cmd_wire::translate::{Alt, Lang, TranslateAt};

fn row(id: &str, s: u32, text: &str, lang: Lang) -> Row {
    Row {
        id: id.into(),
        at: TranslateAt::Prose { b: 0, s },
        d: format!("d-{id}-{s}"),
        lang,
        alt: Alt::Prose {
            blocks: vec![MdBlock::P {
                k: vec![Inl::S(text.into())],
            }],
        },
    }
}

fn own(tag: &str) -> (std::path::PathBuf, Own) {
    let home = test_home::scratch(tag);
    let own = Own::issue_at(&home);
    (home, own)
}

#[test]
fn written_rows_read_back_and_the_last_write_wins() {
    let (home, own) = own("tr-store-rows");
    put_alts(
        &own,
        "s-1",
        vec![row("r1", 0, "一", Lang::Zh), row("r2", 0, "二", Lang::Zh)],
    )
    .unwrap();
    put_alts(
        &own,
        "s-1",
        vec![row("r1", 0, "壹", Lang::Zh), row("r1", 0, "one", Lang::En)],
    )
    .unwrap();
    // 另起一份读（同一个家）：读的是盘上那一份。
    let again = Own::issue_at(&home);
    let mut got = alts(&again, "s-1");
    got.sort_by(|a, b| (&a.id, a.lang).cmp(&(&b.id, b.lang)));
    let words: Vec<_> = got
        .iter()
        .map(|r| {
            let Alt::Prose { blocks } = &r.alt;
            format!("{}:{:?}:{:?}", r.id, r.lang, blocks[0])
        })
        .collect();
    assert_eq!(got.len(), 3, "{words:?}");
    assert!(words[0].contains("壹"), "{words:?}");
    assert!(alts(&again, "s-other").is_empty());
}

#[test]
fn an_unreadable_file_reads_as_nothing_and_is_not_overwritten() {
    let (home, own) = own("tr-store-bad");
    let dir = home.join(".cc-monitor").join("translate");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("s-2.json"), "not json").unwrap();
    assert!(alts(&own, "s-2").is_empty());
    assert!(
        put_alts(&own, "s-2", vec![row("r1", 0, "一", Lang::Zh)]).is_err(),
        "读不懂的那一份照实拒、不盖掉"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("s-2.json")).unwrap(),
        "not json"
    );
}

#[test]
fn a_bad_session_id_is_refused() {
    let (_home, own) = own("tr-store-sid");
    assert!(put_alts(&own, "../x", vec![row("r1", 0, "一", Lang::Zh)]).is_err());
    assert!(alts(&own, "../x").is_empty());
}

#[test]
fn the_on_switch_and_the_language_default_and_persist() {
    let (home, own) = own("tr-store-on");
    assert!(!is_on(&own, "s-3"));
    assert_eq!(lang(&own), Lang::Zh);
    set_on(&own, "s-3", true).unwrap();
    set_on(&own, "s-4", true).unwrap();
    set_on(&own, "s-4", false).unwrap();
    set_lang(&own, Lang::En).unwrap();
    let again = Own::issue_at(&home);
    assert!(is_on(&again, "s-3"));
    assert_eq!(on_sids(&again), vec!["s-3".to_string()]);
    assert_eq!(lang(&again), Lang::En);
    let dir = home.join(".cc-monitor").join("translate");
    std::fs::write(dir.join("on.json"), "{").unwrap();
    std::fs::write(dir.join("lang.json"), "{").unwrap();
    assert!(!is_on(&again, "s-3"), "读不懂当全关");
    assert_eq!(lang(&again), Lang::Zh, "读不懂当 zh");
}

#[test]
fn failures_are_kept_per_key_and_cleared_per_session() {
    let book = FailBook::default();
    let at = TranslateAt::Prose { b: 0, s: 0 };
    let why = crate::common::said::Said::new("x", "号发不出去");
    book.fail(
        "s-5",
        &[("r1".into(), at.clone(), "d1".into())],
        Lang::Zh,
        &why,
    );
    book.fail(
        "s-6",
        &[("r1".into(), at.clone(), "d1".into())],
        Lang::Zh,
        &why,
    );
    assert_eq!(
        book.failed("s-5", "r1", &at, Lang::Zh, "d1"),
        Some(why.clone())
    );
    assert_eq!(
        book.failed("s-5", "r1", &at, Lang::En, "d1"),
        None,
        "换了语言自然对不上"
    );
    assert_eq!(
        book.failed("s-5", "r1", &at, Lang::Zh, "d2"),
        None,
        "原文摘要变了（记录改写过）⇒ 不认旧的没译成"
    );
    book.clear_failed("s-5");
    assert_eq!(book.failed("s-5", "r1", &at, Lang::Zh, "d1"), None);
    assert!(book.failed("s-6", "r1", &at, Lang::Zh, "d1").is_some());
}

#[test]
fn a_bad_session_id_cannot_be_switched_on() {
    let (_home, own) = own("tr-store-on-bad");
    assert!(set_on(&own, "../x", true).is_err());
    assert!(!is_on(&own, "../x"));
    assert!(on_sids(&own).is_empty());
}

#[test]
fn a_full_ledger_drops_its_oldest_rows_and_still_reads_and_writes() {
    let (home, own) = own("tr-store-full");
    // 每行约 1 MB，连写 10 行 ⇒ 并起来超过 8 MB 的读上限：写都要成，最早那几行丢掉，最后那行在。
    let big = "x".repeat(1024 * 1024);
    for k in 0..10 {
        put_alts(
            &own,
            "s-full",
            vec![row(&format!("r{k}"), 0, &big, Lang::Zh)],
        )
        .unwrap_or_else(|e| panic!("第 {k} 行写被拒：{}", e.said));
    }
    let file = home.join(".cc-monitor/translate/s-full.json");
    let len = std::fs::metadata(&file).unwrap().len();
    assert!(len <= 8 * 1024 * 1024, "写出去的那一份超了读上限：{len}");
    let again = Own::issue_at(&home);
    let ids: Vec<_> = alts(&again, "s-full").into_iter().map(|r| r.id).collect();
    assert!(ids.contains(&"r9".to_string()), "最后写的那行要在：{ids:?}");
    assert!(!ids.contains(&"r0".to_string()), "最早那行该丢：{ids:?}");
    assert!(ids.len() >= 6, "只丢到放得下为止：{ids:?}");
}
