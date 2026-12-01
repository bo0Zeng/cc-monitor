//! 目标语言：读回全集与此刻那一个；换成 en ⇒ 每条「译」开着的会话各推 1 帧（`cells` 空、`lang` 是新的），关着的不推；
//! 闭集外的语言在入参那一层就解不出来（拒）。家目录是沙箱。

use super::{read_with, set_with};
use crate::control::translate::engine::{Engine, Hands};
use crate::control::translate::on::set_on;
use cmd_wire::translate::{Lang, TranslateLangSet, TranslateNow};
use std::sync::{Arc, Mutex};

fn engine(tag: &str) -> (Engine, Arc<Mutex<Vec<(String, TranslateNow)>>>) {
    let own = crate::platform::fs::Own::issue_at(&test_home::scratch(tag));
    let pushed = Arc::new(Mutex::new(Vec::new()));
    let p = pushed.clone();
    let hands = Hands {
        clock: Box::new(|| 0),
        wake: Box::new(|| {}),
        ask: Box::new(|_, _, _| Ok(String::new())),
        records: Box::new(|_, _| Vec::new()),
        account: Box::new(|_| None),
        push: Box::new(move |sid, now| p.lock().unwrap().push((sid.to_string(), now))),
    };
    (Engine::new(own, hands), pushed)
}

#[test]
fn read_answers_the_current_language_and_the_whole_set() {
    let (e, _) = engine("tr-lang-read");
    let got = read_with(&e);
    assert_eq!(got.lang, Lang::Zh);
    assert_eq!(
        got.choices.iter().map(|c| c.lang).collect::<Vec<_>>(),
        vec![Lang::Zh, Lang::En]
    );
    assert!(
        got.choices.iter().all(|c| !c.label.is_empty()),
        "标签由后端写好"
    );
}

#[test]
fn setting_a_language_pushes_once_per_session_that_is_on() {
    let (e, pushed) = engine("tr-lang-set");
    set_on(e.own(), "on-1", true).unwrap();
    set_on(e.own(), "on-2", true).unwrap();
    set_on(e.own(), "off-1", true).unwrap();
    set_on(e.own(), "off-1", false).unwrap();
    let got = set_with(&e, Lang::En).unwrap();
    assert_eq!(got.lang, Lang::En);
    assert_eq!(read_with(&e).lang, Lang::En);
    let mut sids: Vec<_> = pushed
        .lock()
        .unwrap()
        .iter()
        .map(|(s, n)| {
            assert!(n.on && n.cells.is_empty() && n.lang == Lang::En);
            s.clone()
        })
        .collect();
    sids.sort();
    assert_eq!(sids, vec!["on-1", "on-2"]);
}

#[test]
fn a_language_outside_the_set_does_not_decode() {
    let bad = serde_json::json!({"lang": "fr"});
    assert!(serde_json::from_value::<TranslateLangSet>(bad).is_err());
}

/// ★ 问哪台只照请求信封：四条入参都不带 `machine`，带了 ⇒ 解不开；不带 ⇒ 解得开。
#[test]
fn the_four_requests_carry_no_machine() {
    use cmd_wire::translate::{TranslateLangRead, TranslateSet, TranslateWant};
    use serde_json::json;
    let m = json!("<local>");
    assert!(serde_json::from_value::<TranslateWant>(json!({"sid": "s", "units": []})).is_ok());
    assert!(serde_json::from_value::<TranslateWant>(
        json!({"machine": m, "sid": "s", "units": []})
    )
    .is_err());
    assert!(serde_json::from_value::<TranslateSet>(json!({"sid": "s", "on": true})).is_ok());
    assert!(
        serde_json::from_value::<TranslateSet>(json!({"machine": m, "sid": "s", "on": true}))
            .is_err()
    );
    assert!(serde_json::from_value::<TranslateLangRead>(json!({})).is_ok());
    assert!(serde_json::from_value::<TranslateLangRead>(json!({"machine": m})).is_err());
    assert!(serde_json::from_value::<TranslateLangSet>(json!({"lang": "zh"})).is_ok());
    assert!(
        serde_json::from_value::<TranslateLangSet>(json!({"machine": m, "lang": "zh"})).is_err()
    );
}
