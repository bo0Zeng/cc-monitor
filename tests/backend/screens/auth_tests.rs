//! 屏只给带口令的连：Xvfb 照家里那份 Xauthority 认人（`-auth`），那份文件一条通配项、MIT-MAGIC-COOKIE-1、16 字节口令；
//! 等 X 套接字出来时，套接字所在的目录（`/tmp/.X11-unix`）事先不在也照样等得到。

use std::os::unix::net::UnixListener;

#[test]
fn the_xauthority_entry_is_one_wildcard_magic_cookie_for_that_display() {
    let cookie = [7u8; 16];
    let b = crate::home::xauth_entry(905, &cookie);
    let mut want = vec![0xff, 0xff, 0, 0, 0, 3];
    want.extend_from_slice(b"905");
    want.extend_from_slice(&[0, 18]);
    want.extend_from_slice(b"MIT-MAGIC-COOKIE-1");
    want.extend_from_slice(&[0, 16]);
    want.extend_from_slice(&cookie);
    assert_eq!(b, want);
}

#[test]
fn two_cookies_are_not_the_same() {
    assert_ne!(
        crate::home::new_cookie().unwrap(),
        crate::home::new_cookie().unwrap()
    );
}

#[test]
fn a_socket_whose_directory_does_not_exist_yet_is_still_waited_for() {
    let root = test_home::scratch("late");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join("x11");
    let sock = dir.join("X1");
    // 「那个子进程」那一口在监听挂好之后才被调：它一被调就叫造的那一方建目录 · 绑套接字，自己一直不退。
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let (stay_tx, stay_rx) = std::sync::mpsc::channel::<()>();
    let (d, s) = (dir.clone(), sock.clone());
    let maker = std::thread::spawn(move || {
        go_rx.recv().unwrap();
        std::fs::create_dir_all(&d).unwrap();
        UnixListener::bind(&s).unwrap()
    });
    let got = crate::run::appears(
        &sock,
        &dir,
        move || {
            go_tx.send(()).unwrap();
            let _ = stay_rx.recv();
        },
        "x",
    );
    let _listener = maker.join().unwrap();
    drop(stay_tx);
    assert!(got.is_ok(), "目录后来才建出来也等得到：{got:?}");
}
