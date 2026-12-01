//! 批引擎：控制钟喂事件，不靠墙钟上限；家目录是沙箱，存落在那里；`ask` · `account` · `push` · `wake` 用替身来数。
//! 夹具只造结构（记录的形），正文是占位字。

use super::{Engine, Hands};
use crate::common::said::Said;
use crate::control::translate::on::set_on;
use crate::control::translate::queue::{QUIET_MS, SEAL_BYTES};
use crate::control::translate::store::alts;
use crate::control::translate::unit::{digest, units};
use cmd_wire::translate::{CellState, Lang, TranslateAt, TranslateNow, TranslateUnit};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// 替身们的账。
#[derive(Default)]
struct Fakes {
    now: AtomicU64,
    wakes: AtomicUsize,
    asks: Mutex<Vec<String>>,
    pushed: Mutex<Vec<TranslateNow>>,
    /// 下一回 `ask` 交什么：`None` ⇒ 照问话里的条数回「译-<原文>」。
    reply: Mutex<Option<Result<String, Said>>>,
    no_account: std::sync::atomic::AtomicBool,
    /// 下一回 `ask` 直接崩（一发跑到一半出事）。
    panic_next: std::sync::atomic::AtomicBool,
}

fn engine(tag: &str) -> (Arc<Engine>, Arc<Fakes>) {
    let home = test_home::scratch(tag);
    let own = crate::platform::fs::Own::issue_at(&home);
    let f = Arc::new(Fakes::default());
    let (a, b, c, d, e) = (f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
    let hands = Hands {
        clock: Box::new(move || a.now.load(Ordering::SeqCst)),
        wake: Box::new(move || {
            b.wakes.fetch_add(1, Ordering::SeqCst);
        }),
        ask: Box::new(move |_route, _acct, prompt| {
            c.asks.lock().unwrap().push(prompt.to_string());
            assert!(!c.panic_next.swap(false, Ordering::SeqCst), "替身照吩咐崩");
            if let Some(r) = c.reply.lock().unwrap().take() {
                return r;
            }
            let at = prompt.rfind("{\"items\"").unwrap();
            let items: Value = serde_json::from_str(&prompt[at..]).unwrap();
            let out: Vec<String> = items["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| format!("译-{}", s.as_str().unwrap()))
                .collect();
            Ok(json!({ "items": out }).to_string())
        }),
        records: Box::new(|_, _| Vec::new()),
        account: Box::new(move |_| {
            (!d.no_account.load(Ordering::SeqCst)).then(|| ("claude-code".to_string(), None))
        }),
        push: Box::new(move |_, now| e.pushed.lock().unwrap().push(now)),
    };
    let eng = Arc::new(Engine::new(own, hands));
    (eng, f)
}

fn reply(id: &str, texts: &[&str]) -> Value {
    let blocks: Vec<Value> = texts.iter().map(|t| json!({"t": "p", "k": [t]})).collect();
    json!({"agent": "claude", "id": id, "draw": "card", "human": false, "t": "reply", "autoReply": false,
        "blocks": [{"type": "prose", "doc": {"blocks": blocks, "segs": []}, "more": ""}]})
}

fn want(id: &str) -> TranslateUnit {
    TranslateUnit {
        id: id.into(),
        at: TranslateAt::Prose { b: 0, s: 0 },
    }
}

fn five() -> (Vec<Value>, Vec<TranslateUnit>) {
    let ids = ["r1", "r2", "r3", "r4", "r5"];
    (
        ids.iter()
            .map(|i| reply(i, &["Some English text."]))
            .collect(),
        ids.iter().map(|i| want(i)).collect(),
    )
}

fn run_all(e: &Engine) -> usize {
    let shots = e.tick();
    let n = shots.len();
    for s in shots {
        s.run(e);
    }
    n
}

fn advance(f: &Fakes, ms: u64) {
    f.now.fetch_add(ms, Ordering::SeqCst);
}

#[test]
fn five_untranslated_segments_go_out_as_one_ask() {
    let (e, f) = engine("tr-batch-five");
    set_on(e.own(), "s", true).unwrap();
    let (recs, w) = five();
    assert_eq!(e.enqueue("s", Lang::Zh, &recs, &w).len(), 5);
    assert_eq!(f.wakes.load(Ordering::SeqCst), 1);
    assert_eq!(run_all(&e), 0, "还没到点");
    advance(&f, QUIET_MS);
    assert_eq!(run_all(&e), 1);
    let asks = f.asks.lock().unwrap();
    assert_eq!(asks.len(), 1);
    assert!(asks[0].contains("\"items\":[\""), "{}", asks[0]);
    let pushed = f.pushed.lock().unwrap();
    assert_eq!(pushed.len(), 1);
    assert!(pushed[0].on);
    assert_eq!(pushed[0].cells.len(), 5);
    assert!(pushed[0]
        .cells
        .iter()
        .all(|c| matches!(c.state, CellState::Ready { .. })));
    assert_eq!(alts(e.own(), "s").len(), 5);
    assert!(!e.is_pending("s", "r1", &TranslateAt::Prose { b: 0, s: 0 }, Lang::Zh));
}

#[test]
fn quiet_and_seal_decide_when_a_batch_is_due() {
    let (e, f) = engine("tr-batch-due");
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a b c"])], &[want("r1")]);
    advance(&f, QUIET_MS - 1);
    e.enqueue("s", Lang::Zh, &[reply("r2", &["d e f"])], &[want("r2")]);
    advance(&f, QUIET_MS - 1);
    assert_eq!(e.tick().len(), 0, "又来了一段，安静期重算");
    assert_eq!(e.next_due(), Some(f.now.load(Ordering::SeqCst) + 1));
    advance(&f, 1);
    assert_eq!(e.tick().len(), 1);

    // 攒到正好 12288 字节 ⇒ 封口、不等；12287 ⇒ 等。
    let (e, f) = engine("tr-batch-seal");
    let big = "x".repeat(SEAL_BYTES - 1);
    e.enqueue("s", Lang::Zh, &[reply("b1", &[&big])], &[want("b1")]);
    assert_eq!(e.tick().len(), 0, "12287 字节还等");
    let wakes = f.wakes.load(Ordering::SeqCst);
    e.enqueue("s", Lang::Zh, &[reply("b2", &["y"])], &[want("b2")]);
    assert_eq!(f.wakes.load(Ordering::SeqCst), wakes + 1, "封口那一下叫醒");
    assert_eq!(e.next_due(), Some(0));
    assert_eq!(e.tick().len(), 1, "正好 12288 不等就发");
}

#[test]
fn wake_once_per_new_batch_not_per_added_segment() {
    let (e, f) = engine("tr-batch-wake");
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]);
    assert_eq!(f.wakes.load(Ordering::SeqCst), 1);
    e.enqueue("s", Lang::Zh, &[reply("r2", &["b"])], &[want("r2")]);
    assert_eq!(f.wakes.load(Ordering::SeqCst), 1, "往排着的批里加不叫醒");
}

#[test]
fn pending_covers_queued_and_flying_per_language() {
    let (e, f) = engine("tr-batch-pending");
    let at = TranslateAt::Prose { b: 0, s: 0 };
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]);
    assert!(e.is_pending("s", "r1", &at, Lang::Zh));
    assert!(!e.is_pending("s", "r1", &at, Lang::En));
    advance(&f, QUIET_MS);
    let shots = e.tick();
    assert!(e.is_pending("s", "r1", &at, Lang::Zh), "在飞仍算");
    for s in shots {
        s.run(&e);
    }
    assert!(!e.is_pending("s", "r1", &at, Lang::Zh));
}

#[test]
fn one_ask_in_flight_per_session_and_language() {
    let (e, f) = engine("tr-batch-flying");
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]);
    advance(&f, QUIET_MS);
    let shots = e.tick();
    assert_eq!(shots.len(), 1);
    // 在飞时：同 lang 别的段 ⇒ 排着、不另起一发；正在飞的那几段 ⇒ 交回空。
    assert_eq!(
        e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]),
        vec![]
    );
    e.enqueue("s", Lang::Zh, &[reply("r2", &["b"])], &[want("r2")]);
    advance(&f, QUIET_MS);
    assert_eq!(e.tick().len(), 0, "在飞挡住");
    assert_eq!(e.next_due(), None, "被挡住的不算");
    // 另一种语言同几段 ⇒ 另起一批。
    e.enqueue("s", Lang::En, &[reply("r1", &["a"])], &[want("r1")]);
    advance(&f, QUIET_MS);
    let other = e.tick();
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].lang, Lang::En);
    let wakes = f.wakes.load(Ordering::SeqCst);
    for s in shots {
        s.run(&e);
    }
    assert_eq!(
        f.wakes.load(Ordering::SeqCst),
        wakes + 1,
        "跑完还有排着的 ⇒ 叫醒"
    );
    let next = e.tick();
    assert_eq!(next.len(), 1);
    let keys: Vec<_> = next[0]
        .keys()
        .into_iter()
        .map(|(id, at, _)| (id, at))
        .collect();
    assert_eq!(
        keys,
        vec![("r2".to_string(), TranslateAt::Prose { b: 0, s: 0 })]
    );
    // 在飞那一发照它自己的语言写存。
    for s in other {
        s.run(&e);
    }
    assert!(alts(e.own(), "s")
        .iter()
        .any(|r| r.id == "r1" && r.lang == Lang::En));
}

#[test]
fn a_failed_ask_marks_the_batch_and_is_not_retried() {
    let (e, f) = engine("tr-batch-fail");
    let at = TranslateAt::Prose { b: 0, s: 0 };
    *f.reply.lock().unwrap() = Some(Err(Said::new("quota", "号发不出去")));
    let (recs, w) = five();
    e.enqueue("s", Lang::Zh, &recs, &w);
    advance(&f, QUIET_MS);
    run_all(&e);
    let pushed = f.pushed.lock().unwrap().clone();
    assert!(pushed[0]
        .cells
        .iter()
        .all(|c| matches!(&c.state, CellState::Failed { said, .. } if said.said == "号发不出去")));
    let d = digest(&units(&recs[0])[0], Lang::Zh);
    assert_eq!(
        e.fails.failed("s", "r1", &at, Lang::Zh, &d).map(|s| s.said),
        Some("号发不出去".to_string()),
        "记的是排进去那一刻的原文摘要"
    );
}

#[test]
fn a_reply_that_does_not_fit_fails_with_its_own_words() {
    let (e, f) = engine("tr-batch-bad");
    *f.reply.lock().unwrap() = Some(Ok("not json".into()));
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]);
    advance(&f, QUIET_MS);
    run_all(&e);
    let p = f.pushed.lock().unwrap().clone();
    assert!(
        matches!(&p[0].cells[0].state, CellState::Failed { said, .. } if said.code == "mismatch")
    );

    // 回填没成的那一段 ⇒ 那一段 failed，别的照写。
    let (e, f) = engine("tr-batch-fill");
    let r1 = json!({"agent": "claude", "id": "r1", "draw": "card", "human": false, "t": "reply", "autoReply": false,
        "blocks": [{"type": "prose", "doc": {"blocks": [{"t": "p", "k": ["see ", {"t": "c", "x": "code"}]}], "segs": []}, "more": ""}]});
    *f.reply.lock().unwrap() = Some(Ok(json!({"items": ["没有占位", "好"]}).to_string()));
    e.enqueue(
        "s",
        Lang::Zh,
        &[r1, reply("r2", &["fine"])],
        &[want("r1"), want("r2")],
    );
    advance(&f, QUIET_MS);
    run_all(&e);
    let p = f.pushed.lock().unwrap().clone();
    let states: Vec<_> = p[0]
        .cells
        .iter()
        .map(|c| (c.id.clone(), matches!(c.state, CellState::Ready { .. })))
        .collect();
    assert!(states.contains(&("r1".to_string(), false)), "{states:?}");
    assert!(states.contains(&("r2".to_string(), true)), "{states:?}");
}

#[test]
fn no_known_agent_fails_the_batch() {
    let (e, f) = engine("tr-batch-noagent");
    f.no_account.store(true, Ordering::SeqCst);
    e.enqueue("s", Lang::Zh, &[reply("r1", &["a"])], &[want("r1")]);
    advance(&f, QUIET_MS);
    run_all(&e);
    let p = f.pushed.lock().unwrap().clone();
    assert!(
        matches!(&p[0].cells[0].state, CellState::Failed { said, .. } if said.code == "no_agent")
    );
    assert!(f.asks.lock().unwrap().is_empty());
}

#[test]
fn records_missing_from_the_call_are_neither_queued_nor_failed() {
    let (e, _f) = engine("tr-batch-missing");
    let got = e.enqueue(
        "s",
        Lang::Zh,
        &[reply("r1", &["a"])],
        &[want("r1"), want("gone")],
    );
    assert_eq!(
        got,
        vec![("r1".to_string(), TranslateAt::Prose { b: 0, s: 0 })]
    );
    let at = TranslateAt::Prose { b: 0, s: 0 };
    assert!(!e.is_pending("s", "gone", &at, Lang::Zh));
    let d = digest(&units(&reply("gone", &["a"]))[0], Lang::Zh);
    assert!(e.fails.failed("s", "gone", &at, Lang::Zh, &d).is_none());
}

#[test]
fn a_shot_that_panics_still_lets_go_of_its_segments() {
    let (e, f) = engine("tr-batch-panic");
    f.panic_next.store(true, Ordering::SeqCst);
    let (recs, w) = five();
    e.enqueue("s", Lang::Zh, &recs, &w);
    advance(&f, QUIET_MS);
    let shots = e.tick();
    assert_eq!(shots.len(), 1);
    assert!(e.is_pending("s", "r1", &TranslateAt::Prose { b: 0, s: 0 }, Lang::Zh));
    // 跑到一半崩了（替身在问的那一下炸）：这一发占着的段要放回去，下一回 want 能再排。
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for s in shots {
            s.run(&e);
        }
    }));
    assert!(r.is_err(), "替身该崩");
    assert!(
        !e.is_pending("s", "r1", &TranslateAt::Prose { b: 0, s: 0 }, Lang::Zh),
        "崩了也要放掉在飞的账"
    );
    assert_eq!(
        e.enqueue("s", Lang::Zh, &recs, &w).len(),
        5,
        "放掉之后能再排"
    );
}

#[test]
fn a_shot_for_a_language_no_longer_wanted_writes_but_does_not_push() {
    let (e, f) = engine("tr-batch-relang");
    set_on(e.own(), "s", true).unwrap();
    let (recs, w) = five();
    e.enqueue("s", Lang::Zh, &recs, &w);
    advance(&f, QUIET_MS);
    let shots = e.tick();
    crate::control::translate::lang::set_lang(e.own(), Lang::En).unwrap();
    for s in shots {
        s.run(&e);
    }
    assert!(
        f.pushed.lock().unwrap().is_empty(),
        "目标语言换了：旧语言那一发不推（界面不闪回旧语言）"
    );
    assert_eq!(alts(e.own(), "s").len(), 5, "译文照存（换回来不用重翻）");
}
