//! 一组的票：做的那一趟崩了也落结局、不让同票再问永远等；记满了只挤掉做完的。

use super::*;

fn reply(said: &str) -> BatchReply {
    BatchReply {
        outcomes: Vec::new(),
        said: said.to_string(),
    }
}

/// 同票再问（在另一条线程上，至多等兜底的那个数）：等到 ⇒ 那一份结局；等不到 ⇒ `None`。
fn ask_again(ticket: &'static str) -> Option<BatchReply> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let got = ticketed::<(), String>(
            Some(ticket),
            1,
            |s| s.said,
            || panic!("同票再问不该再探"),
            |_, _| panic!("同票再问不该再做"),
        );
        let _ = tx.send(got);
    });
    rx.recv_timeout(guard_core::wall::CEILING)
        .ok()
        .map(|r| r.expect("同票再问回了错"))
}

/// `work` 里 panic ⇒ 这张票落「断在半路」那一份结局，同票再问立刻拿到它、不挂着。
#[test]
fn a_work_that_panics_still_lands_an_end_for_the_same_ticket() {
    let t = "bb-panic-1";
    let crashed = std::thread::spawn(move || {
        ticketed::<(), String>(
            Some(t),
            2,
            |s| s.said,
            || Ok(()),
            |_, _| panic!("合成·崩了"),
        )
    })
    .join();
    assert!(crashed.is_err(), "该崩");
    let end = ask_again(t).expect("同票再问一直在等");
    assert_eq!(end.said, copy_core::copy_text("beOutcome.said.cut", &[]));
    assert!(end.outcomes.is_empty());
}

fn book_of(states: &[(&str, bool)]) -> VecDeque<(String, Arc<Job>)> {
    states
        .iter()
        .map(|(t, ended)| {
            let j = new_job(t, 1);
            if *ended {
                *lock(&j.end) = Some(reply(t));
            }
            (t.to_string(), j)
        })
        .collect()
}

fn tickets(q: &VecDeque<(String, Arc<Job>)>) -> Vec<String> {
    q.iter().map(|(t, _)| t.clone()).collect()
}

/// 记满了 ⇒ 挤掉最早做完的那一张，在做的不动（哪怕它更早）。
#[test]
fn a_full_book_drops_the_oldest_finished_ticket_not_a_running_one() {
    let mut names: Vec<String> = (0..KEEP).map(|i| format!("t{i}")).collect();
    names[0] = "running".into();
    let states: Vec<(&str, bool)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i != 0))
        .collect();
    let mut q = book_of(&states);
    make_room(&mut q);
    let left = tickets(&q);
    assert_eq!(left.len(), KEEP - 1);
    assert!(
        left.contains(&"running".to_string()),
        "在做的那一张被挤掉了"
    );
    assert!(
        !left.contains(&"t1".to_string()),
        "挤掉的不是最早做完的那一张"
    );
}

/// 记满了、全在做 ⇒ 一张都不挤（同票再问都还等得到自己的结局）。
#[test]
fn a_full_book_of_running_tickets_drops_none() {
    let names: Vec<String> = (0..KEEP).map(|i| format!("r{i}")).collect();
    let states: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), false)).collect();
    let mut q = book_of(&states);
    make_room(&mut q);
    assert_eq!(tickets(&q), names);
}

/// 开做之前那几问（`probe`）里 panic ⇒ 同票再问也拿到「断在半路」那一份、不挂着。
#[test]
fn a_probe_that_panics_still_lands_an_end_for_the_same_ticket() {
    let t = "bb-probe-panic-1";
    let crashed = std::thread::spawn(move || {
        ticketed::<(), String>(
            Some(t),
            1,
            |s| s.said,
            || panic!("合成·探的时候崩了"),
            |_, _| reply("不该做"),
        )
    })
    .join();
    assert!(crashed.is_err(), "该崩");
    let end = ask_again(t).expect("同票再问一直在等");
    assert_eq!(end.said, copy_core::copy_text("beOutcome.said.cut", &[]));
}

/// 开做之前那几问没过（`probe` 回错）⇒ 票不记下；同票再问照新的一趟探、做。
#[test]
fn a_refused_probe_leaves_the_ticket_free_for_a_fresh_try() {
    let t = "bb-probe-refused-1";
    let refused = ticketed::<(), String>(
        Some(t),
        1,
        |s| s.said,
        || Err("合成·同名要问".into()),
        |_, _| reply("不该做"),
    );
    assert_eq!(refused, Err("合成·同名要问".into()));
    let again = ticketed::<(), String>(Some(t), 1, |s| s.said, || Ok(()), |_, _| reply("这回做了"));
    assert_eq!(again.map(|r| r.said), Ok("这回做了".into()));
}

/// 表比 `KEEP` 长、又都做完了 ⇒ 一次挤回 `KEEP` 以下（不停在历史最高点）。
#[test]
fn an_overgrown_book_shrinks_back_once_its_tickets_are_done() {
    let names: Vec<String> = (0..KEEP + 5).map(|i| format!("d{i}")).collect();
    let states: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
    let mut q = book_of(&states);
    make_room(&mut q);
    assert_eq!(q.len(), KEEP - 1);
    assert_eq!(tickets(&q)[0], "d6", "挤掉的不是最早那几张");
}
