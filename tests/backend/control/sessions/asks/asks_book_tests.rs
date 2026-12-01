//! 登记表本身（另起一份，不碰进程里那一份、不响铃）：挂着的那几条照挂上的先后存。夹具正文都是编的。
//! 什么时候删：挂着的请求不再有先后（名单不再照挂上的先后交）时。
//! 另有读屏那一下要选框里哪一种（`screen_want` 是这一层私有的）：什么时候删：app 里不再经读屏答挡着终端的那一条时。

use super::{Book, Waits};
use crate::agents::{AskIn, AskKind};
use serde_json::json;

/// 编的一份认框：拒绝那一下不停这一轮。
const SCREEN: crate::agents::OnScreen = crate::agents::OnScreen {
    covers: |_| true,
    read: |_, _| None,
    queued: |_| None,
    keys: crate::agents::BoxKeys {
        confirm: crate::agents::Keystroke::Key("enter"),
        cancel: crate::agents::Keystroke::Key("esc"),
        up: crate::agents::Keystroke::Key("up"),
        down: crate::agents::Keystroke::Key("down"),
    },
    deny_stops: false,
    unhooked: None,
};

/// 读屏那一下照选的那一项要选框里哪一种：「允许」⇒ 允许；拒绝那一下不停这一轮的家只认「拒绝」⇒ 拒绝；
/// 拒绝那一下这一轮也停的家只认「拒绝并停下」⇒ 拒绝，不认「拒绝」（说不出只拒这一条）；别的都不认。不交键。
#[test]
fn the_screen_want_follows_whether_deny_also_stops_the_turn() {
    use crate::agents::Meaning::{Allow, Deny};
    let stops = crate::agents::OnScreen {
        deny_stops: true,
        ..SCREEN
    };
    assert_eq!(super::screen_want(&SCREEN, "allow"), Some(Allow));
    assert_eq!(super::screen_want(&SCREEN, "deny"), Some(Deny));
    assert_eq!(super::screen_want(&SCREEN, "deny-stop"), None);
    assert_eq!(super::screen_want(&stops, "allow"), Some(Allow));
    assert_eq!(super::screen_want(&stops, "deny-stop"), Some(Deny));
    assert_eq!(super::screen_want(&stops, "deny"), None);
    for other in ["deny-note", "always-0", "answer"] {
        assert_eq!(super::screen_want(&stops, other), None, "{other}");
        assert_eq!(super::screen_want(&SCREEN, other), None, "{other}");
    }
}

fn run(sid: &str) -> AskIn {
    AskIn {
        sid: sid.into(),
        kind: AskKind::Approve,
        tool: "Run".into(),
        what: Some("touch a".into()),
        detail: "touch a".into(),
        suggestions: vec![],
        questions: vec![],
        agent_id: None,
        agent_type: None,
        blocks_terminal: false,
        input: json!({"command": "touch a"}),
    }
}

/// ★ 两条会话交错着挂、一共过十条（号跨过 10），每条会话的名单都照它挂上的先后出。
/// 另起一份登记表，号从 1 起：字串序（`ask-10` 排在 `ask-2` 前面）与挂上的先后必然不同。
#[test]
fn hung_asks_come_out_in_the_order_hung_past_ten() {
    let face = crate::agents::fake::ASK;
    let mut book = Book::default();
    let mut hung: [Vec<String>; 2] = [vec![], vec![]];
    for who in [1, 0, 0, 1, 0, 1, 1, 0, 0, 0, 1, 0] {
        let id = book.hang(
            face,
            run(["a", "b"][who]),
            None,
            Waits::Terminal { _watch: None },
        );
        hung[who].push(id);
    }
    for (who, sid) in ["a", "b"].into_iter().enumerate() {
        assert_eq!(
            book.pending(sid)
                .iter()
                .map(|a| a.ask.id.clone())
                .collect::<Vec<_>>(),
            hung[who],
            "{sid} 的名单照挂上的先后"
        );
    }
}

/// ★ 补记过的那几步只记最近 `UNHOOKED_SEEN_KEEP` 个（另起一份登记表，不碰进程里那一份）：同一步头一回算新、再来不算；
/// 再往后记满了，最早那一步挤出去、又算新。
#[test]
fn only_the_latest_unhooked_steps_are_remembered() {
    let mut b = Book::default();
    assert!(b.first_seen("toolu-0"));
    assert!(!b.first_seen("toolu-0"), "同一步再来不算新");
    for i in 1..super::UNHOOKED_SEEN_KEEP {
        assert!(b.first_seen(&format!("toolu-{i}")));
    }
    assert!(!b.first_seen("toolu-0"), "还没记满，仍记着");
    assert!(b.first_seen("toolu-last"));
    assert!(b.first_seen("toolu-0"), "挤出去了 ⇒ 又算新");
}
