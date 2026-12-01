//! 等交回（`wait_released`）：有人持有时不回；持有者正常交回 ⇒ 回；只攥锁不写记号的那一方（模拟持有者被杀）放掉 ⇒ 也回；家不在 ⇒ 回错。

use crate::hold::{try_hold, wait_released};
use crate::home::Home;
use crate::platform::fs::Own;
use std::sync::mpsc;
use std::time::Duration;

fn sandbox(tag: &str) -> Own {
    let data = test_home::scratch(&format!("hw{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("建沙箱数据目录");
    let d = data.to_string_lossy().into_owned();
    let home = test_home::sandbox_root()
        .join("home")
        .to_string_lossy()
        .into_owned();
    Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    })
}

/// 另起一条线程等交回，回 `(结局的收端)`。
fn waiting(own: &Own, id: &str) -> mpsc::Receiver<bool> {
    let (tx, rx) = mpsc::channel();
    let (own, id) = (own.clone(), id.to_string());
    std::thread::spawn(move || {
        tx.send(wait_released(&own, &id).is_ok()).ok();
    });
    rx
}

#[test]
fn it_waits_while_held_and_returns_once_handed_back() {
    let own = sandbox("back");
    let _home = Home::claim(&own, "w1").expect("占家");
    let held = try_hold(&own, "w1").expect("问得成").expect("拿得到");
    let rx = waiting(&own, "w1");
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "有人持有时不该回"
    );
    drop(held);
    assert_eq!(rx.recv_timeout(guard_core::wall::CEILING), Ok(true));
}

#[test]
fn a_holder_that_only_held_the_lock_and_vanished_is_noticed_too() {
    let own = sandbox("killed");
    let _home = Home::claim(&own, "w2").expect("占家");
    // 只攥锁、不写记号（像持有者被杀：内核放锁，记号一个字节都没动）。
    let dir = crate::home::hold_of(&own, "w2").expect("hold 目录");
    let raw = own.try_lock(&dir).expect("问得成").expect("拿得到");
    let rx = waiting(&own, "w2");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    drop(raw);
    assert_eq!(rx.recv_timeout(guard_core::wall::CEILING), Ok(true));
}

#[test]
fn no_home_is_an_error_not_a_hang() {
    let own = sandbox("none");
    let rx = waiting(&own, "nobody");
    assert_eq!(rx.recv_timeout(guard_core::wall::CEILING), Ok(false));
}
