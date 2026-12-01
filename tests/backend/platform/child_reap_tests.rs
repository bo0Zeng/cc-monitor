//! 脱离起的后台进程放手之后有人收尸：说了起好了随即退出的 · 期限内没说起好、随后自己退的，放手后都从进程表里没了
//! （不是留在那里的僵尸）。

use super::*;

/// `/proc/<pid>/stat` 的状态那一格；不在 ⇒ `None`。
fn proc_state(pid: u32) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(") ")
        .and_then(|(_, rest)| rest.chars().next())
}

/// 等它从进程表里没了（至多兜底的那个数）；到了还在 ⇒ 交回此刻的状态（`Z` = 没人收尸）。
fn reaped(pid: u32) -> Result<(), Option<char>> {
    for () in guard_core::wall::rounds() {
        match proc_state(pid) {
            None => return Ok(()),
            Some(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    Err(proc_state(pid))
}

#[test]
fn a_child_that_said_ready_and_quit_is_reaped() {
    let started = Child::new("sh")
        .args(["-c", &format!("echo {READY_LINE}; exit 0")])
        .detach_until_ready(Deadline::secs(20))
        .expect("脱离起");
    let Started::Ready { pid } = started else {
        panic!("没说起好：{started:?}");
    };
    assert_eq!(reaped(pid), Ok(()), "说了起好了退了的那一个没人收尸");
}

#[test]
fn a_child_left_stuck_that_quits_later_is_reaped() {
    let started = Child::new("sh")
        .args(["-c", "sleep 1; exit 0"])
        .detach_until_ready(Deadline::millis(200))
        .expect("脱离起");
    let Started::Stuck { pid, .. } = started else {
        panic!("该是卡住：{started:?}");
    };
    assert_eq!(reaped(pid), Ok(()), "卡住放手后自己退的那一个没人收尸");
}
