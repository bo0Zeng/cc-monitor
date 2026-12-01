//! 按版本的程序副本（公共零件）：落在调用方给的那一层底下的 `.bin/<版本>/` · 有了不再复制 · 别的版本顺手删 · 版本名不是一个平名就拒。

use super::*;

fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::sandbox_root().join(format!("vb-{tag}"));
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

fn fake_me(dir: &std::path::Path, body: &[u8]) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).expect("建夹具目录");
    let p = dir.join(format!("me{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&p, body).expect("写夹具程序");
    p
}

#[test]
fn the_copy_lands_under_the_layer_the_caller_names_and_is_reused() {
    let (own, data) = sandbox("under");
    let me = fake_me(&data.join("fixture"), b"one");
    let under = own.path("screens").expect("那一层");
    let got = versioned_copy(&own, &under, "7.7.7", &me).expect("复制得了");
    let want = data
        .join("screens")
        .join(".bin")
        .join("7.7.7")
        .join(program_name());
    assert_eq!(got, want);
    std::fs::write(&me, b"two").expect("改夹具");
    assert_eq!(
        versioned_copy(&own, &under, "7.7.7", &me).expect("再要一次"),
        want
    );
    assert_eq!(
        std::fs::read(&want).expect("副本在"),
        b"one",
        "有了不再复制"
    );
}

#[test]
fn other_versions_under_the_same_layer_are_swept() {
    let (own, data) = sandbox("sweep");
    let me = fake_me(&data.join("fixture"), b"new");
    let old = data.join("screens").join(".bin").join("1.0.0");
    std::fs::create_dir_all(&old).expect("建旧版本目录");
    std::fs::write(old.join(program_name()), b"old").expect("写旧副本");
    let under = own.path("screens").expect("那一层");
    versioned_copy(&own, &under, "2.0.0", &me).expect("复制得了");
    assert!(!old.exists(), "没人用的旧版本删了");
}

#[test]
fn a_version_name_that_is_not_one_plain_name_is_refused() {
    let (own, data) = sandbox("bad");
    let me = fake_me(&data.join("fixture"), b"x");
    let under = own.path("screens").expect("那一层");
    assert!(versioned_copy(&own, &under, "../x", &me).is_err());
    assert!(versioned_copy(&own, &under, "", &me).is_err());
}

/// 攥着 `versioned_copy_held` 交回的锁（起托管那一段）：另一个版本扫旧版本时拿不到、跳过，副本还在；放了之后下一次扫除才删它。
#[test]
fn a_version_held_for_spawning_survives_another_versions_sweep() {
    let (own, data) = sandbox("pinned");
    let me = fake_me(&data.join("fixture"), b"mine");
    let under = own.path("screens").expect("那一层");
    let (mine, held) = versioned_copy_held(&own, &under, "3.0.0", &me).expect("复制得了");
    versioned_copy(&own, &under, "4.0.0", &me).expect("另一个版本");
    assert_eq!(std::fs::read(&mine).expect("攥着锁的那一份该还在"), b"mine");
    drop(held);
    versioned_copy(&own, &under, "4.0.0", &me).expect("再扫一次");
    assert!(!mine.exists(), "放了锁、没人用的旧版本该删了");
}

/// 同一版本两条线程同时首次调：都拿到同一条路径、副本是整份；连调不卡住（锁回来时已放）。
#[test]
fn the_same_version_twice_or_from_two_threads_neither_blocks_nor_tears() {
    let (own, data) = sandbox("twice");
    let body = vec![b'x'; 256 * 1024];
    let me = fake_me(&data.join("fixture"), &body);
    let under = own.path("screens").expect("那一层");
    let paths: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..2)
            .map(|_| s.spawn(|| versioned_copy(&own, &under, "5.0.0", &me).expect("复制得了")))
            .collect();
        hs.into_iter().map(|h| h.join().expect("线程")).collect()
    });
    assert_eq!(paths[0], paths[1]);
    assert_eq!(std::fs::read(&paths[0]).expect("读"), body, "副本是整份");
    assert_eq!(
        versioned_copy(&own, &under, "5.0.0", &me).expect("再要一次"),
        paths[0]
    );
}
