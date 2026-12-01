//! 此刻那一份共享、不深拷：盘上没动 ⇒ 连问两次是同一份；别的句柄写了一笔 ⇒ 下一问是新的一份，之前拿着的那一份不变。临时家目录。
//! 中转写不等锁 · 等锁的写不挡读：数据根那把锁由一个子进程攥着（本进程开的锁描述会被同进程别的判据 fork 带走，判「别人攥着」不用它）。

use super::*;
use std::sync::Arc;

/// 一个子进程攥着目录 `dir` 那把跨进程锁（同 `Own::lock` 那一把：只读打开目录 ＋ `flock`）；拿上了才回，[`let_go`] 才放。
#[cfg(unix)]
pub(crate) fn held_dir_elsewhere(dir: &Path) -> std::process::Child {
    use std::io::BufRead as _;
    let mut c = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg("exec 9<. && flock -x 9 && echo ok && read _")
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("起持锁的 sh");
    let mut said = String::new();
    std::io::BufReader::new(c.stdout.as_mut().expect("stdout"))
        .read_line(&mut said)
        .expect("读持锁的 sh");
    assert_eq!(said.trim(), "ok", "子进程没拿上目录锁");
    c
}

/// 放掉 [`held_dir_elsewhere`] 那把锁：关它的 stdin、收尸。
#[cfg(unix)]
pub(crate) fn let_go(mut c: std::process::Child) {
    drop(c.stdin.take());
    c.wait().expect("收持锁的 sh");
}

/// ★ 子进程攥着数据根锁：中转那扇门当场交错、盘上不动；帧面那扇门在等，等的当中别的线程 `shared()` 照样回来；
/// 放锁之后帧面那一笔落了。
#[cfg(unix)]
#[test]
fn a_write_waiting_on_the_lock_does_not_block_reads() {
    use std::sync::mpsc;
    use std::time::Duration;
    let root = test_home::scratch("rot-lock");
    let own = Own::issue_data_at(&root);
    let file = root.join(FILE_NAME);
    let store = Arc::new(RotationStore::with_nodes(
        Some(file.clone()),
        tokio::sync::broadcast::channel(16).0,
    ));
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("写");
    let disk = || {
        (
            std::fs::read(&file).ok(),
            std::fs::read(root.join(JOURNAL_NAME)).ok(),
        )
    };
    let theirs = held_dir_elsewhere(&root);
    let was = disk();
    // 中转那扇门：在一条线程里试，交回之前不放锁（等的上限只为不卡死判据，不判时长）。
    let (tried, tried_rx) = mpsc::channel();
    {
        let (store, own) = (Arc::clone(&store), own.clone());
        std::thread::spawn(move || {
            let r = relay_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 200));
            tried.send(r.is_err()).ok();
        });
    }
    let relay = tried_rx.recv_timeout(guard_core::wall::CEILING);
    let after_relay = disk();
    let (wrote, wrote_rx) = mpsc::channel();
    let writer = {
        let (store, own) = (Arc::clone(&store), own.clone());
        std::thread::spawn(move || {
            let r = face_change(&store, &own, |b| b.saw("s3", "claude-code", "a", true, 300));
            wrote.send(()).ok();
            r
        })
    };
    let waited = wrote_rx.recv_timeout(Duration::from_millis(200)).is_err();
    let (read, read_rx) = mpsc::channel();
    {
        let store = Arc::clone(&store);
        std::thread::spawn(move || {
            read.send(store.shared().sessions.contains_key("s1")).ok();
        });
    }
    // 读回来之前不放锁：读要是排在等锁的那一写后面，就要等到这里放锁。
    let got = read_rx.recv_timeout(guard_core::wall::CEILING);
    let_go(theirs);
    assert_eq!(
        relay,
        Ok(true),
        "别人攥着数据根锁，中转那扇门等了它 / 写成了"
    );
    assert_eq!(after_relay, was, "中转那扇门在别人攥着锁时动了盘");
    assert!(waited, "别人攥着数据根锁，帧面那扇门没等");
    assert_eq!(got, Ok(true), "帧面那一写等锁的当中，读也跟着等");
    writer
        .join()
        .expect("写线程")
        .expect("放锁之后帧面那一笔落了");
    assert!(store.shared().sessions.contains_key("s3"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unchanged_disk_hands_out_the_same_book_and_a_write_a_new_one() {
    let root = test_home::scratch("rot-share");
    let own = Own::issue_data_at(&root);
    let file = root.join(FILE_NAME);
    // 自己的节点通道：不往进程里那一条总线上发（别的判据在那一条上数节点）。
    let bus = || tokio::sync::broadcast::channel(16).0;
    let store = RotationStore::with_nodes(Some(file.clone()), bus());
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("写");
    let first = store.shared();
    let again = store.shared();
    assert!(Arc::ptr_eq(&first, &again), "盘上没动 ⇒ 同一份，不拷");
    let other = RotationStore::with_nodes(Some(file), bus());
    face_change(&other, &own, |b| b.saw("s2", "claude-code", "a", true, 200)).expect("写");
    let after = store.shared();
    assert!(!Arc::ptr_eq(&first, &after), "别人写了 ⇒ 新的一份");
    assert!(after.sessions.contains_key("s2"), "读得到那一笔");
    assert!(!first.sessions.contains_key("s2"), "之前拿着的那一份不变");
    let _ = std::fs::remove_dir_all(&root);
}

/// ★ 盘上的底本比下限老（第 3 版）⇒ 当读不懂，不当没有：`unreadable()` 是那一句（路径 · 盘上第几版 · 此后端认的那一段）；
/// 帧面那扇门写拒，原文逐字节不变、旁边不多 `.v3`；`older_at` 答是（需手动那一页问它）。
#[test]
fn a_book_older_than_the_floor_is_unreadable_and_never_overwritten() {
    let root = test_home::scratch("rot-older");
    let own = Own::issue_data_at(&root);
    let file = root.join(FILE_NAME);
    let raw = br#"{"version":3,"sessions":{}}"#;
    std::fs::write(&file, raw).unwrap();
    let store =
        RotationStore::with_nodes(Some(file.clone()), tokio::sync::broadcast::channel(16).0);
    let said = store.unreadable().expect("比下限老 ⇒ 读不懂");
    assert_eq!(
        said.said,
        copy_text(
            "beRotation.read.older",
            &[
                ("path", &file.display().to_string()),
                ("theirs", "3"),
                ("mine", "4–7")
            ]
        )
    );
    assert!(
        face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).is_err(),
        "写拒"
    );
    assert_eq!(std::fs::read(&file).unwrap(), raw, "原文不动");
    let mut keep = file.as_os_str().to_owned();
    keep.push(".v3");
    assert!(!std::path::Path::new(&keep).exists(), "不另留 .v3（没盖）");
    assert!(older_at(&file).is_some_and(|o| o.found == 3));
}
