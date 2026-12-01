//! `translate-want` · `translate-set` 的本体：判据自己 `Engine::new` 建引擎，经 [`want_with`] · [`set_with`] 打；
//! `ask` 用 `ask_with(替身)`（替身收得到 `AskOnce`），`clock` 交可控的钟、自己拨钟调 `tick`、手动 `run` 交回的 `Shot`；
//! `records` 交替身（按 id 交摆好的几条通用记录夹具）；`account` 交替身；`push` · `wake` 交数次数的替身。家目录是沙箱。

use super::{set_with, want_with};
use crate::control::translate::engine::{Engine, Hands};
use crate::control::translate::queue::QUIET_MS;
use crate::faces::translate::ask_face::{ask_with, DEADLINE};
use cmd_wire::translate::{CellState, TranslateAt, TranslateNow, TranslateUnit};
use copy_core::said::Said;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Fakes {
    now: AtomicU64,
    wakes: AtomicUsize,
    asks: AtomicUsize,
    tiers: Mutex<Vec<String>>,
    pushed: Mutex<Vec<TranslateNow>>,
    fail_next: std::sync::atomic::AtomicBool,
    /// `records` 替身交的那几条（判据可以改写一条，模拟记录被改写）。
    records: Mutex<Vec<Value>>,
}

fn reply(id: &str, text: &str) -> Value {
    json!({"agent": "claude", "id": id, "draw": "card", "human": false, "t": "reply", "autoReply": false,
        "blocks": [{"type": "prose", "doc": {"blocks": [{"t": "p", "k": [text]}], "segs": []}, "more": ""}]})
}

fn records() -> Vec<Value> {
    let mut v: Vec<Value> = (1..=5)
        .map(|k| reply(&format!("r{k}"), "Some English text."))
        .collect();
    v.push(reply("zh", "已经改好了，测试全过。"));
    v
}

fn engine(tag: &str) -> (Engine, Arc<Fakes>) {
    let own = crate::platform::fs::Own::issue_at(&test_home::scratch(tag));
    let f = Arc::new(Fakes::default());
    let (a, b, c, e) = (f.clone(), f.clone(), f.clone(), f.clone());
    *f.records.lock().unwrap() = records();
    let all = f.clone();
    let hands = Hands {
        clock: Box::new(move || a.now.load(Ordering::SeqCst)),
        wake: Box::new(move || {
            b.wakes.fetch_add(1, Ordering::SeqCst);
        }),
        ask: ask_with(Box::new(move |ask| {
            c.asks.fetch_add(1, Ordering::SeqCst);
            c.tiers
                .lock()
                .unwrap()
                .push(format!("{:?}/{:?}", ask.tier, ask.deadline == DEADLINE));
            if c.fail_next.swap(false, Ordering::SeqCst) {
                return Err(Said::new("quota", "号发不出去"));
            }
            let at = ask.prompt.rfind("{\"items\"").unwrap();
            let items: Value = serde_json::from_str(&ask.prompt[at..]).unwrap();
            let out: Vec<String> = items["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| format!("译-{}", s.as_str().unwrap()))
                .collect();
            Ok(json!({ "items": out }).to_string())
        })),
        records: Box::new(move |_, ids| {
            all.records
                .lock()
                .unwrap()
                .iter()
                .filter(|r| ids.iter().any(|i| r["id"] == json!(i)))
                .cloned()
                .collect()
        }),
        account: Box::new(|_| Some(("claude-code".to_string(), Some("work-2".to_string())))),
        push: Box::new(move |_, now| e.pushed.lock().unwrap().push(now)),
    };
    (Engine::new(own, hands), f)
}

fn unit(id: &str) -> TranslateUnit {
    TranslateUnit {
        id: id.into(),
        at: TranslateAt::Prose { b: 0, s: 0 },
    }
}

fn five() -> Vec<TranslateUnit> {
    (1..=5).map(|k| unit(&format!("r{k}"))).collect()
}

fn run_due(e: &Engine, f: &Fakes) {
    f.now.fetch_add(QUIET_MS, Ordering::SeqCst);
    for s in e.tick() {
        s.run(e);
    }
}

fn count(now: &TranslateNow, f: impl Fn(&CellState) -> bool) -> usize {
    now.cells.iter().filter(|c| f(&c.state)).count()
}

#[test]
fn off_answers_off_and_asks_nothing() {
    let (e, f) = engine("tr-want-off");
    let now = want_with(&e, "s", &five());
    assert!(!now.on);
    assert!(now.cells.is_empty());
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 0);
}

#[test]
fn five_english_segments_go_pending_then_ready_with_one_ask() {
    let (e, f) = engine("tr-want-five");
    set_with(&e, "s", true).unwrap();
    let now = want_with(&e, "s", &five());
    assert_eq!(count(&now, |s| matches!(s, CellState::Pending { .. })), 5);
    assert_eq!(f.asks.load(Ordering::SeqCst), 0);
    assert_eq!(f.wakes.load(Ordering::SeqCst), 1);
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 1);
    let pushed = f.pushed.lock().unwrap().clone();
    let last = pushed.last().unwrap();
    assert_eq!(count(last, |s| matches!(s, CellState::Ready { .. })), 5);
    // 回好之后再 want：存着的那一份，替身总数仍 1。
    let again = want_with(&e, "s", &five());
    assert_eq!(count(&again, |s| matches!(s, CellState::Ready { .. })), 5);
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 1);
}

#[test]
fn a_chinese_segment_is_same_and_not_sent() {
    let (e, f) = engine("tr-want-zh");
    set_with(&e, "s", true).unwrap();
    let now = want_with(&e, "s", &[unit("zh")]);
    assert_eq!(count(&now, |s| matches!(s, CellState::Same)), 1);
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 0);
}

#[test]
fn a_failure_sticks_until_translate_is_set_on_again() {
    let (e, f) = engine("tr-want-fail");
    set_with(&e, "s", true).unwrap();
    f.fail_next.store(true, Ordering::SeqCst);
    want_with(&e, "s", &five());
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 1);
    let again = want_with(&e, "s", &five());
    assert_eq!(
        count(
            &again,
            |s| matches!(s, CellState::Failed { said, .. } if said.said == "号发不出去")
        ),
        5
    );
    let note = copy_core::copy_text("beTranslate.cell.failed", &[("why", "号发不出去")]);
    assert!(
        again
            .cells
            .iter()
            .all(|c| matches!(&c.state, CellState::Failed { note: n, .. } if *n == note)),
        "段尾那一句由后端照文案表写好"
    );
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 1, "不自动重试");
    set_with(&e, "s", true).unwrap();
    let retry = want_with(&e, "s", &five());
    assert_eq!(count(&retry, |s| matches!(s, CellState::Pending { .. })), 5);
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 2);
}

#[test]
fn a_rewritten_record_does_not_keep_its_old_failure() {
    let (e, f) = engine("tr-want-rewritten");
    set_with(&e, "s", true).unwrap();
    f.fail_next.store(true, Ordering::SeqCst);
    want_with(&e, "s", &[unit("r1")]);
    run_due(&e, &f);
    let failed = want_with(&e, "s", &[unit("r1")]);
    assert_eq!(count(&failed, |s| matches!(s, CellState::Failed { .. })), 1);
    // 记录被改写（那一段的字变了）⇒ 原文摘要对不上，旧的没译成不认，照常排进批。
    f.records.lock().unwrap()[0] = reply("r1", "Some other English text.");
    let now = want_with(&e, "s", &[unit("r1")]);
    assert_eq!(
        count(&now, |s| matches!(s, CellState::Pending { .. })),
        1,
        "{now:?}"
    );
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 2);
}

#[test]
fn the_reply_holds_only_the_asked_segments() {
    let (e, _f) = engine("tr-want-only");
    set_with(&e, "s", true).unwrap();
    let now = want_with(
        &e,
        "s",
        &[
            unit("r1"),
            TranslateUnit {
                id: "r2".into(),
                at: TranslateAt::Prose { b: 9, s: 0 },
            },
            unit("gone"),
        ],
    );
    let ids: Vec<_> = now.cells.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["r1"], "越界的段 · 找不到的那条都不出");
}

#[test]
fn the_ask_gets_the_cheap_tier_and_the_deadline() {
    let (e, f) = engine("tr-want-tier");
    set_with(&e, "s", true).unwrap();
    want_with(&e, "s", &[unit("r1")]);
    run_due(&e, &f);
    assert_eq!(
        f.tiers.lock().unwrap().clone(),
        vec!["Cheap/true".to_string()]
    );
}

#[test]
fn set_pushes_one_frame_with_the_current_language() {
    let (e, f) = engine("tr-want-set");
    let now = set_with(&e, "s", true).unwrap();
    assert!(now.on);
    let pushed = f.pushed.lock().unwrap().clone();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].lang, cmd_wire::translate::Lang::Zh);
    assert!(pushed[0].cells.is_empty());
    assert_eq!(f.wakes.load(Ordering::SeqCst), 0);
}

#[test]
fn asking_again_while_in_flight_says_pending_and_does_not_ask_twice() {
    let (e, f) = engine("tr-want-twice");
    set_with(&e, "s", true).unwrap();
    want_with(&e, "s", &five());
    let again = want_with(&e, "s", &five());
    assert_eq!(
        count(&again, |s| matches!(s, CellState::Pending { .. })),
        5,
        "还在批里的照「在译」回"
    );
    run_due(&e, &f);
    assert_eq!(f.asks.load(Ordering::SeqCst), 1);
}
