//! 读存认格：「译」关着 ⇒ 没有格；目标 zh 存着且摘要对 ⇒ ready、交出的译文与存着的那一份逐字节相等；改写过的英文段不出、中文段 same；
//! 换了目标语言旧的那一份不算；记录不是 `reply` · 每一段都不出 ⇒ 没有格。家目录是沙箱。夹具只造结构，正文是占位字。

use super::cells_in;
use crate::control::translate::lang::set_lang;
use crate::control::translate::on::set_on;
use crate::control::translate::store::{put_alts, Row};
use crate::control::translate::unit::{digest, units};
use crate::platform::fs::Own;
use cmd_wire::sessions::record::cells::RecordCell;
use cmd_wire::sessions::record::md::{Inl, MdBlock};
use cmd_wire::translate::{Alt, CellState, Lang};
use serde_json::{json, Value};

fn reply(id: &str, text: &str) -> Value {
    json!({"agent": "claude", "id": id, "draw": "card", "human": false, "t": "reply", "autoReply": false,
        "blocks": [{"type": "prose", "doc": {"blocks": [{"t": "p", "k": [text]}], "segs": []}, "more": ""}]})
}

fn alt(text: &str) -> Alt {
    Alt::Prose {
        blocks: vec![MdBlock::P {
            k: vec![Inl::S(text.into())],
        }],
    }
}

/// 照这条记录那一段的摘要存一份译文。
fn store(own: &Own, rec: &Value, lang: Lang, text: &str) {
    let u = &units(rec)[0];
    put_alts(
        own,
        "s",
        vec![Row {
            id: u.id.clone(),
            at: u.at.clone(),
            d: digest(u, lang),
            lang,
            alt: alt(text),
        }],
    )
    .unwrap();
}

fn states(c: Option<RecordCell>) -> Vec<(String, CellState)> {
    match c {
        Some(RecordCell::Translate(cells)) => cells.into_iter().map(|c| (c.id, c.state)).collect(),
        None => Vec::new(),
    }
}

fn own(tag: &str) -> Own {
    Own::issue_at(&test_home::scratch(tag))
}

#[test]
fn off_means_no_cell() {
    let own = own("tr-cells-off");
    let r = reply("r1", "Hello there.");
    store(&own, &r, Lang::Zh, "你好。");
    assert!(cells_in(&own, "s", &r).is_none());
}

#[test]
fn stored_and_matching_is_ready_with_the_stored_alt() {
    let own = own("tr-cells-ready");
    set_on(&own, "s", true).unwrap();
    let r = reply("r1", "Hello there.");
    store(&own, &r, Lang::Zh, "你好。");
    assert_eq!(
        states(cells_in(&own, "s", &r)),
        vec![(
            "r1".to_string(),
            CellState::Ready {
                alt: alt("你好。")
            }
        )]
    );
}

#[test]
fn a_rewritten_english_segment_shows_nothing_a_chinese_one_is_same() {
    let own = own("tr-cells-rewritten");
    set_on(&own, "s", true).unwrap();
    store(&own, &reply("r1", "Hello there."), Lang::Zh, "你好。");
    assert!(states(cells_in(&own, "s", &reply("r1", "Hello again."))).is_empty());
    store(&own, &reply("r2", "原来是英文 old"), Lang::Zh, "x");
    assert_eq!(
        states(cells_in(&own, "s", &reply("r2", "已经改好了，测试全过。"))),
        vec![("r2".to_string(), CellState::Same)]
    );
    assert_eq!(
        states(cells_in(&own, "s", &reply("r3", "没存过的中文段。"))),
        vec![("r3".to_string(), CellState::Same)]
    );
}

#[test]
fn a_new_target_language_does_not_reuse_the_old_one() {
    let own = own("tr-cells-lang");
    set_on(&own, "s", true).unwrap();
    let r = reply("r1", "Hello there.");
    store(&own, &r, Lang::Zh, "你好。");
    set_lang(&own, Lang::En).unwrap();
    assert_eq!(
        states(cells_in(&own, "s", &r)),
        vec![("r1".to_string(), CellState::Same)],
        "英文段在目标 en 下是 same，不是存着的那份 zh"
    );
    set_lang(&own, Lang::Zh).unwrap();
}

#[test]
fn not_a_reply_or_nothing_to_show_means_no_cell() {
    let own = own("tr-cells-none");
    set_on(&own, "s", true).unwrap();
    let said = json!({"agent": "claude", "id": "u1", "draw": "card", "human": true, "t": "said",
        "who": {"kind": "human", "text": "hi"}, "blocks": []});
    assert!(cells_in(&own, "s", &said).is_none());
    assert!(cells_in(&own, "s", &reply("r1", "Untranslated English.")).is_none());
}
