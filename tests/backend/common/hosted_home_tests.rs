//! 托管进程的家（公共零件）：照「种」分目录 · 0700 · 占着的拒第二个 · 活着的列得出 · 陈旧的（有标记 · 锁拿得到）扫掉、没标记的不碰。

use super::*;

/// 沙箱数据目录（`CCM_DATA_DIR`）与只认它的 `Own`。
fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::sandbox_root().join(format!("hh-{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("建沙箱数据目录");
    let d = data.to_string_lossy().into_owned();
    let home = test_home::sandbox_root()
        .join("home")
        .to_string_lossy()
        .into_owned();
    let own = Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(home.clone()),
        _ => None,
    });
    (own, data)
}

#[test]
fn the_same_id_under_two_kinds_is_two_homes() {
    let (own, data) = sandbox("kinds");
    let a = Hosted::claim(&own, "hosts", "x1", &[]).expect("占 hosts 底下那一个");
    let b = Hosted::claim(&own, "screens", "x1", &[]).expect("同一个 id 在另一种底下照样占得到");
    assert_eq!(a.dir().as_path(), data.join("hosts").join("x1"));
    assert_eq!(b.dir().as_path(), data.join("screens").join("x1"));
    a.clear();
    b.clear();
    assert!(!data.join("hosts").join("x1").exists(), "收尾删整个家");
}

#[cfg(unix)]
#[test]
fn a_new_home_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let (own, data) = sandbox("mode");
    let h = Hosted::claim(&own, "hosts", "m1", &[]).expect("占家");
    let mode = std::fs::metadata(data.join("hosts").join("m1"))
        .expect("家在")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    h.clear();
}

#[test]
fn a_held_home_refuses_a_second_claim_and_is_listed_alive() {
    let (own, _data) = sandbox("held");
    let h = Hosted::claim(&own, "hosts", "h1", &[]).expect("占家");
    assert!(
        Hosted::claim(&own, "hosts", "h1", &[]).is_err(),
        "第二个来占的被拒"
    );
    let ids: Vec<String> = live(&own, "hosts").into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, vec!["h1".to_string()]);
    assert!(live(&own, "screens").is_empty(), "别的种底下没有它");
    h.clear();
    assert!(live(&own, "hosts").is_empty(), "放了就不再列");
}

#[test]
fn a_stale_home_with_the_marker_is_swept_and_one_without_is_left() {
    let (own, data) = sandbox("sweep");
    let stale = data.join("hosts").join("old");
    let fresh = data.join("hosts").join("young");
    std::fs::create_dir_all(&stale).expect("建陈旧的家");
    std::fs::create_dir_all(&fresh).expect("建还没写标记的家");
    std::fs::write(stale.join("facts.json"), b"{}").expect("留标记");
    sweep_stale(&own, "hosts", "facts.json");
    assert!(!stale.exists(), "有标记 · 锁拿得到 ⇒ 扫掉");
    assert!(fresh.exists(), "没标记的不碰（正在占家的那一方还没写）");
}

#[test]
fn a_held_home_is_not_swept() {
    let (own, data) = sandbox("held-sweep");
    let h = Hosted::claim(&own, "hosts", "busy", &[]).expect("占家");
    std::fs::write(data.join("hosts").join("busy").join("facts.json"), b"{}").expect("写标记");
    sweep_stale(&own, "hosts", "facts.json");
    assert!(
        data.join("hosts").join("busy").exists(),
        "锁有人攥着 ⇒ 不扫"
    );
    h.clear();
}

#[test]
fn leftovers_named_by_the_claimer_are_removed_on_claim() {
    let (own, data) = sandbox("left");
    let dir = data.join("hosts").join("l1");
    std::fs::create_dir_all(&dir).expect("建上一个的家");
    std::fs::write(dir.join("sock"), b"").expect("留下上一个的口");
    let h = Hosted::claim(&own, "hosts", "l1", &["sock"]).expect("占家");
    assert!(!dir.join("sock").exists(), "上一个留下的删掉");
    h.clear();
}

#[test]
fn an_id_that_is_not_one_plain_name_is_refused() {
    let (own, _data) = sandbox("bad");
    for bad in ["", ".bin", "../x", "a/b"] {
        assert!(!id_ok(bad), "{bad:?}");
        assert!(Hosted::claim(&own, "hosts", bad, &[]).is_err(), "{bad:?}");
    }
    assert!(id_ok("h-1_a.b"));
}
