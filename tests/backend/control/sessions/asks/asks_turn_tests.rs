//! 读屏代答在终端里按键之前攥的那一把（`screen_turn`）按会话排：别的会话不排这一把，同一条会话一前一后。
//! 判先后不判用时：两路各在拿到 / 放下那一下记一笔，比的是记下的先后；等那一笔的期限只是防这条判据自己挂死。
//! 另有收场那一格经需手动的铃那一路交到观测层（`needs_changed::ended_of`）的那一条。

use super::*;
use std::sync::{mpsc, Arc, Mutex};

/// 等另一路那一声最多多久：只防判据挂死，不是判多快（多快不判）—— 全仓兜底的那一个数。
const AT_MOST: std::time::Duration = guard_core::wall::CEILING;

/// 攥着会话甲那一把时，会话乙另起一路拿它自己那一把：乙拿到在甲放下之前。
#[test]
fn another_session_does_not_queue_behind_this_one() {
    let log = Arc::new(Mutex::new(Vec::<&str>::new()));
    let a = screen_turn("turn-test-a1");
    let (tx, rx) = mpsc::channel();
    let seen = Arc::clone(&log);
    let b = std::thread::spawn(move || {
        let _b = screen_turn("turn-test-b1");
        seen.lock().unwrap().push("b-in");
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(AT_MOST);
    log.lock().unwrap().push("a-out");
    drop(a);
    b.join().unwrap();
    assert_eq!(*log.lock().unwrap(), ["b-in", "a-out"], "乙排在了甲后面");
}

/// 同一条会话的第二路要等第一路放下才拿得到：第二路拿到在第一路放下之后。
#[test]
fn the_same_session_takes_turns() {
    let log = Arc::new(Mutex::new(Vec::<&str>::new()));
    let first = screen_turn("turn-test-a2");
    let (tx, rx) = mpsc::channel();
    let seen = Arc::clone(&log);
    let second = std::thread::spawn(move || {
        let _s = screen_turn("turn-test-a2");
        seen.lock().unwrap().push("second-in");
        let _ = tx.send(());
    });
    // 给第二路一点时间去抢（只当下限：抢得到就是错的，抢不到这里不算数）。
    let early = rx.recv_timeout(std::time::Duration::from_millis(200));
    log.lock().unwrap().push("first-out");
    drop(first);
    second.join().unwrap();
    assert!(early.is_err(), "第一路还攥着，第二路就拿到了");
    assert_eq!(*log.lock().unwrap(), ["first-out", "second-in"]);
}

/// 编的一条批准请求（只挂上 · 答掉用，正文是编的）。
fn approve(sid: &str) -> crate::agents::AskIn {
    crate::agents::AskIn {
        sid: sid.into(),
        kind: crate::agents::AskKind::Approve,
        tool: "Bash".into(),
        what: Some("ls".into()),
        detail: "ls".into(),
        suggestions: vec![],
        questions: vec![],
        agent_id: None,
        agent_type: None,
        blocks_terminal: false,
        input: serde_json::json!({"command": "ls"}),
    }
}

/// ★ 收场那一格交到观测层（`needs_changed::ended_of`，watcher 照它填活会话那张脸的 `askEnd`）：
/// 答掉之后读得到、与登记表那一格是同一份（带收的是哪一条）；这条会话又挂上请求那一下 ⇒ 没有。
#[test]
fn the_observing_side_reads_how_the_last_ask_ended() {
    use crate::history::needs_changed::ended_of;
    let sid = "turn-test-ended";
    let face = || crate::agents::ask_face("claude").expect("claude 有答题口");
    let _rx = open_id(face(), approve(sid), 9301).1;
    let a = pending(sid).pop().map(|a| a.ask).expect("挂上了");
    assert_eq!(ended_of(sid), None, "还没收过场");
    let req: AnswerReq =
        serde_json::from_value(serde_json::json!({"sid": sid, "ask": a.id, "choice": "allow"}))
            .unwrap();
    crate::control::sessions::asks::answer_needs(req).expect("答上了");
    let end = ended_of(sid).expect("收了场 ⇒ 观测层读得到");
    assert_eq!(end.id, a.id, "收的是这一条");
    assert_eq!(Some(end), ended(sid), "同登记表那一格");

    let _again = open_id(face(), approve(sid), 9302).1;
    assert_eq!(ended_of(sid), None, "又挂上请求 ⇒ 没有");
}
