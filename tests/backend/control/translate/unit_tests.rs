//! 段的身份与摘要：只认 agent 说完的话（`reply`，不认自动应答 · 报错那条 · 人说的）；正文照 `Doc.segs` 分段，答题调用不出段；
//! 同一段同一语言摘要相同，改一字 · 换语言就不同。夹具只造结构，正文是占位字。

use super::{digest, units, UnitBody};
use cmd_wire::translate::{Lang, TranslateAt};
use serde_json::{json, Value};

fn p(text: &str) -> Value {
    json!({"t": "p", "k": [text]})
}

fn reply(id: &str, blocks: Value) -> Value {
    json!({"agent": "claude", "id": id, "draw": "card", "human": false, "t": "reply", "blocks": blocks, "autoReply": false})
}

fn prose(blocks: Vec<Value>, segs: Vec<u32>) -> Value {
    json!({"type": "prose", "doc": {"blocks": blocks, "segs": segs}, "more": ""})
}

#[test]
fn a_reply_yields_one_unit_per_prose_segment() {
    let r = reply(
        "r1",
        json!([
            prose(vec![p("a"), p("b"), p("c")], vec![2]),
            {"type": "thinking", "text": "x", "preview": "x"},
            prose(vec![p("d")], vec![])
        ]),
    );
    let got = units(&r);
    let at: Vec<_> = got.iter().map(|u| (u.id.as_str(), u.at.clone())).collect();
    assert_eq!(
        at,
        vec![
            ("r1", TranslateAt::Prose { b: 0, s: 0 }),
            ("r1", TranslateAt::Prose { b: 0, s: 1 }),
            ("r1", TranslateAt::Prose { b: 2, s: 0 }),
        ]
    );
    let UnitBody::Prose(blocks) = &got[0].body;
    assert_eq!(blocks.len(), 2);
}

#[test]
fn an_ask_call_is_not_a_unit() {
    let mut r = reply("r2", json!([prose(vec![p("a")], vec![])]));
    r["steps"] = json!({"call-1": {"tool": "AskUserQuestion", "path": false, "known": true,
        "ask": {"kind": "questions", "questions": [{"question": "Pick one", "multi": false, "options": [{"label": "Yes"}]}]}}});
    let at: Vec<_> = units(&r).into_iter().map(|u| u.at).collect();
    assert_eq!(
        at,
        vec![TranslateAt::Prose { b: 0, s: 0 }],
        "只认正文段，答题调用不出段"
    );
}

#[test]
fn auto_replies_errors_and_human_lines_have_no_units() {
    let mut auto = reply("r3", json!([prose(vec![p("a")], vec![])]));
    auto["autoReply"] = json!(true);
    assert!(units(&auto).is_empty());
    let mut err = reply("r4", json!([prose(vec![p("a")], vec![])]));
    err["error"] = json!({"title": "x"});
    assert!(units(&err).is_empty());
    let said = json!({"agent": "claude", "id": "u1", "draw": "card", "human": true, "t": "said",
        "who": {"kind": "human", "text": "hi"}, "blocks": []});
    assert!(units(&said).is_empty());
    assert!(units(&json!({"nope": 1})).is_empty());
}

#[test]
fn the_digest_follows_the_text_and_the_language() {
    let a = &units(&reply("r5", json!([prose(vec![p("hello")], vec![])])))[0];
    let a2 = &units(&reply("r5", json!([prose(vec![p("hello")], vec![])])))[0];
    let b = &units(&reply("r5", json!([prose(vec![p("hellp")], vec![])])))[0];
    assert_eq!(digest(a, Lang::Zh), digest(a2, Lang::Zh));
    assert_ne!(digest(a, Lang::Zh), digest(b, Lang::Zh));
    assert_ne!(digest(a, Lang::Zh), digest(a, Lang::En));
}
