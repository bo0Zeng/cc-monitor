//! 目录锁的两种拿法（`hold` 等 · `try_hold` 不等）是同一把：同一目录互斥，放了就拿得到。

use crate::dir::{hold, try_hold, LockStage};

/// 拿着 `hold` 的时候 `try_hold` 拿不到；放了就拿得到。
#[test]
fn try_hold_is_refused_while_hold_has_the_dir() {
    let base = test_home::scratch("lock-two-ways");
    let held = hold(&base).expect("拿锁");
    assert!(
        try_hold(&base).expect("抢锁").is_none(),
        "hold 攥着时 try_hold 还拿得到"
    );
    drop(held);
    assert!(
        try_hold(&base).expect("抢锁").is_some(),
        "hold 放了 try_hold 还拿不到"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// `try_hold` 拿着的时候再 `try_hold` 同一目录拿不到（同一线程也一样）；放了就拿得到。
#[test]
fn try_hold_twice_on_one_dir_gets_it_once() {
    let base = test_home::scratch("lock-try-twice");
    let first = try_hold(&base).expect("抢锁").expect("第一个该拿到");
    assert!(
        try_hold(&base).expect("抢锁").is_none(),
        "攥着时第二个还拿得到"
    );
    drop(first);
    assert!(
        try_hold(&base).expect("抢锁").is_some(),
        "放了第二个还拿不到"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 目录不在 ⇒ 卡在打开那一步（不建目录）。
#[test]
fn try_hold_on_a_missing_dir_fails_at_open() {
    let base = test_home::scratch("lock-try-missing");
    let err = try_hold(&base.join("nope"))
        .err()
        .expect("目录不在还拿到了锁");
    assert_eq!(err.stage, LockStage::Open);
    std::fs::remove_dir_all(&base).ok();
}

/// 放锁当场就放：另一条线程正起一个子进程、它停在 fork 之后 exec 之前（抄着本进程全部描述符），这时放锁 ⇒ 当场拿得到。
/// 只关描述不解锁时，锁跟着子进程抄走的那一份描述多攥一段（屏的持有锁：人刚交回、agent 一动回 `held_elsewhere` 那一段）。
#[cfg(unix)]
#[test]
fn letting_go_frees_the_lock_even_while_a_child_sits_between_fork_and_exec() {
    use std::os::unix::process::CommandExt as _;
    let base = test_home::scratch("lock-fork-exec");
    let held = try_hold(&base).expect("抢锁").expect("先攥着");
    let (mut forked, tell) = std::os::unix::net::UnixStream::pair().expect("一对套接字");
    let tell_fd = std::os::fd::AsRawFd::as_raw_fd(&tell);
    let child = std::thread::spawn(move || {
        let mut c = std::process::Command::new("true");
        // SAFETY：子进程里只调 async-signal-safe 的 `write` 与 `read`：说一声「停在 exec 之前了」，再等这边回一个字节才往下走。
        unsafe {
            c.pre_exec(move || {
                let mut b = 0u8;
                libc::write(tell_fd, b"f".as_ptr().cast(), 1);
                libc::read(tell_fd, (&raw mut b).cast(), 1);
                Ok(())
            });
        }
        c.status().expect("起子进程")
    });
    let mut b = [0u8; 1];
    std::io::Read::read_exact(&mut forked, &mut b).expect("子进程停在 exec 之前");
    drop(held);
    let again = try_hold(&base).expect("抢锁");
    let got = again.is_some();
    drop(again);
    // 放子进程往下走（先放再判：判红了也不留一个停着的子进程）。
    std::io::Write::write_all(&mut forked, b"g").expect("放子进程");
    assert!(got, "子进程还停在 exec 之前，放了的锁也当场拿得到");
    drop(tell);
    child.join().expect("等子进程");
    std::fs::remove_dir_all(&base).ok();
}

/// 放锁失败交给登记的回报口、带系统原话；放成了不叫它；先登的算，再登的不顶替。
#[test]
fn a_failed_release_goes_to_the_registered_reporter() {
    use std::sync::Mutex;
    static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());
    fn first(e: &std::io::Error) {
        HEARD.lock().unwrap().push(format!("first:{e}"));
    }
    fn second(e: &std::io::Error) {
        HEARD.lock().unwrap().push(format!("second:{e}"));
    }
    crate::dir::on_release_failed(first);
    crate::dir::on_release_failed(second);
    crate::dir::released(true, || std::io::Error::other("不该叫"));
    assert!(HEARD.lock().unwrap().is_empty());
    crate::dir::released(false, || std::io::Error::other("放不掉"));
    assert_eq!(*HEARD.lock().unwrap(), vec!["first:放不掉".to_string()]);
}
