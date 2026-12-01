//! 自家状态文件的原子写：一组行为夹具（首写 · 覆盖 · 写到一半失败 · 旁名名字被别人占着 · 换不上去 · 新文件只给本人）。
//! 每一格都看两样：目标是不是原样 / 新的那一份，旁名有没有留下。

use crate::atomic::{create_new_private, write_atomic, AtomicFail, Stage};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// 一格一个临时目录 ＋ 目标 ＋ 旁名。
fn scratch(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let d = test_home::scratch(tag);
    let at = d.join("state.json");
    let tmp = d.join(".state.json.tmp");
    (d, at, tmp)
}

fn put(path: &Path, tmp: &Path, body: &[u8]) -> Result<(), AtomicFail> {
    write_atomic(path, tmp, create_new_private, |f| f.write_all(body))
}

#[test]
fn first_write_creates_the_file_and_leaves_no_side_file() {
    let (d, at, tmp) = scratch("first");
    put(&at, &tmp, b"{\"v\":1}").expect("写");
    assert_eq!(std::fs::read(&at).expect("读"), b"{\"v\":1}");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn overwrite_replaces_the_whole_file() {
    let (d, at, tmp) = scratch("over");
    std::fs::write(&at, b"old old old old").expect("预置");
    put(&at, &tmp, b"new").expect("写");
    assert_eq!(std::fs::read(&at).expect("读"), b"new");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 写到一半失败（正文交了一截就出错，像写一半崩）：目标原样、旁名删掉。
#[test]
fn a_fill_that_fails_halfway_leaves_the_target_and_no_side_file() {
    let (d, at, tmp) = scratch("half");
    std::fs::write(&at, b"intact").expect("预置");
    let err = write_atomic(&at, &tmp, create_new_private, |f| {
        f.write_all(b"half of it")?;
        Err(std::io::Error::other("崩在一半"))
    })
    .err()
    .expect("该失败");
    assert_eq!(err.stage, Stage::WriteTmp);
    assert_eq!(std::fs::read(&at).expect("读"), b"intact");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 旁名那个名字上已经有一份（不是这一趟建的）：不碰它、不碰目标。
#[test]
fn a_side_name_already_taken_is_not_ours_and_is_left_alone() {
    let (d, at, tmp) = scratch("taken");
    std::fs::write(&at, b"intact").expect("预置");
    std::fs::write(&tmp, b"someone else").expect("预置旁名");
    let err = put(&at, &tmp, b"new").err().expect("该失败");
    assert_eq!(err.stage, Stage::CreateTmp);
    assert_eq!(std::fs::read(&tmp).expect("读"), b"someone else");
    assert_eq!(std::fs::read(&at).expect("读"), b"intact");
    std::fs::remove_dir_all(&d).ok();
}

/// 换不上去（目标是一个非空目录）：旁名删掉。
#[test]
fn a_replace_that_fails_removes_the_side_file() {
    let (d, at, tmp) = scratch("noreplace");
    std::fs::create_dir(&at).expect("预置目录");
    std::fs::write(at.join("inside"), b"x").expect("预置");
    let err = put(&at, &tmp, b"new").err().expect("该失败");
    assert_eq!(err.stage, Stage::Replace);
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 新文件只给本人（unix：旁名出生即 0600，换名上位后就是这份的权限）。
#[cfg(unix)]
#[test]
fn the_new_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt as _;
    let (d, at, tmp) = scratch("mode");
    put(&at, &tmp, b"x").expect("写");
    let m = std::fs::metadata(&at).expect("meta").permissions().mode() & 0o777;
    assert_eq!(m, 0o600);
    std::fs::remove_dir_all(&d).ok();
}

/// 用一份假的「换上去」写：`swap` 在换上去那一步替平台的那一份。
fn put_via(
    path: &Path,
    tmp: &Path,
    body: &[u8],
    swap: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), AtomicFail> {
    crate::atomic::write_atomic_via(path, tmp, create_new_private, |f| f.write_all(body), swap)
}

/// 换上去一时被占（Windows `ReplaceFileW` 回 1175：要被替换的那一份此刻有别人开着 · 另一个写者正换着；两份都还在原名上）
/// ⇒ 稍等再换，换上了算写成：目标是新正文、旁名不在。假的换上去头两回回 1175，第三回真换。
#[test]
fn a_busy_replace_is_tried_again_until_it_lands() {
    let (d, at, tmp) = scratch("busy-then-ok");
    std::fs::write(&at, b"old").expect("预置");
    let mut calls = 0;
    put_via(&at, &tmp, b"new", |src, dst| {
        calls += 1;
        if calls <= 2 {
            Err(std::io::Error::from_raw_os_error(1175))
        } else {
            std::fs::rename(src, dst)
        }
    })
    .expect("等一下该换上");
    assert_eq!(calls, 3);
    assert_eq!(std::fs::read(&at).expect("读"), b"new");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 一直被占 ⇒ 有限几回之后放弃：回 `Replace`，目标原样、旁名删掉。
#[test]
fn a_replace_that_stays_busy_gives_up_with_the_target_intact() {
    let (d, at, tmp) = scratch("busy-forever");
    std::fs::write(&at, b"intact").expect("预置");
    let mut calls = 0;
    let err = put_via(&at, &tmp, b"new", |_, _| {
        calls += 1;
        Err(std::io::Error::from_raw_os_error(1175))
    })
    .err()
    .expect("该失败");
    assert_eq!(err.stage, Stage::Replace);
    assert!(calls > 1, "被占的该再试");
    assert!(calls <= 100, "再试要有个数：{calls}");
    assert_eq!(std::fs::read(&at).expect("读"), b"intact");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 换上去换到一半（Windows `ReplaceFileW` 没给备份名回 1176：原文件已没、新正文只剩旁名）⇒ 不删旁名、退回换名再换一次：
/// 目标是新正文、旁名不在。假的换上去照那一刻的盘：删掉目标，再回 1176。
#[test]
fn a_replace_that_stops_halfway_falls_back_to_a_rename() {
    let (d, at, tmp) = scratch("half1176");
    std::fs::write(&at, b"old").expect("预置");
    put_via(&at, &tmp, b"new", |_, dst| {
        std::fs::remove_file(dst)?;
        Err(std::io::Error::from_raw_os_error(1176))
    })
    .expect("退回换名该换上");
    assert_eq!(std::fs::read(&at).expect("读"), b"new");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 换到一半（1177：原文件被挪了名）、退回换名也换不上 ⇒ 回 `Replace` 的错，旁名留着、里面是新正文（新正文只剩它）。
/// 假的换上去把目标挪走、在目标那个名字上放一个非空目录（退回的换名换不上），再回 1177。
#[test]
fn a_halfway_replace_that_cannot_be_finished_keeps_the_side_file() {
    let (d, at, tmp) = scratch("half1177");
    std::fs::write(&at, b"old").expect("预置");
    let err = put_via(&at, &tmp, b"new", |_, dst| {
        std::fs::rename(dst, dst.with_extension("moved"))?;
        std::fs::create_dir(dst)?;
        std::fs::write(dst.join("inside"), b"x")?;
        Err(std::io::Error::from_raw_os_error(1177))
    })
    .err()
    .expect("该失败");
    assert_eq!(err.stage, Stage::Replace);
    assert_eq!(std::fs::read(&tmp).expect("旁名该还在"), b"new");
    std::fs::remove_dir_all(&d).ok();
}

/// 别的码换不上（不是换到一半那两个）⇒ 照旧删掉旁名、目标原样。
#[test]
fn a_replace_refused_outright_removes_the_side_file() {
    let (d, at, tmp) = scratch("refused");
    std::fs::write(&at, b"intact").expect("预置");
    let err = put_via(&at, &tmp, b"new", |_, _| {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    })
    .err()
    .expect("该失败");
    assert_eq!(err.stage, Stage::Replace);
    assert_eq!(std::fs::read(&at).expect("读"), b"intact");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 用假的「换上去」与假的「落盘」写：`settle` 记下每次落盘给的目录，`fail` 为真 ⇒ 落盘回错。
fn put_settled(
    path: &Path,
    tmp: &Path,
    body: &[u8],
    swap: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    seen: &std::cell::RefCell<Vec<PathBuf>>,
    fail: bool,
) -> Result<(), AtomicFail> {
    crate::atomic::write_atomic_via_settled(
        path,
        tmp,
        create_new_private,
        |f| f.write_all(body),
        swap,
        |dir: &Path| {
            seen.borrow_mut().push(dir.to_path_buf());
            if fail {
                Err(std::io::Error::other("落不稳"))
            } else {
                Ok(())
            }
        },
    )
}

fn rename(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(src, dst)
}

/// 换上去成了 ⇒ 落盘恰好一次，给的是目标所在的目录。
#[test]
fn a_successful_replace_settles_the_parent_dir_once() {
    let (d, at, tmp) = scratch("settle-ok");
    let seen = std::cell::RefCell::new(Vec::new());
    put_settled(&at, &tmp, b"new", rename, &seen, false).expect("写");
    assert_eq!(*seen.borrow(), vec![d.clone()]);
    assert_eq!(std::fs::read(&at).expect("读"), b"new");
    std::fs::remove_dir_all(&d).ok();
}

/// 换到一半退回换名成了 ⇒ 也落盘一次。
#[test]
fn a_halfway_replace_that_falls_back_also_settles() {
    let (d, at, tmp) = scratch("settle-half");
    std::fs::write(&at, b"old").expect("预置");
    let seen = std::cell::RefCell::new(Vec::new());
    put_settled(
        &at,
        &tmp,
        b"new",
        |_, dst| {
            std::fs::remove_file(dst)?;
            Err(std::io::Error::from_raw_os_error(1176))
        },
        &seen,
        false,
    )
    .expect("退回换名该换上");
    assert_eq!(*seen.borrow(), vec![d.clone()]);
    std::fs::remove_dir_all(&d).ok();
}

/// 写满失败 · 换上去失败 ⇒ 不落盘。
#[test]
fn a_failed_write_or_replace_does_not_settle() {
    let (d, at, tmp) = scratch("settle-none");
    let seen = std::cell::RefCell::new(Vec::new());
    let err = crate::atomic::write_atomic_via_settled(
        &at,
        &tmp,
        create_new_private,
        |_| Err(std::io::Error::other("崩")),
        rename,
        |dir: &Path| {
            seen.borrow_mut().push(dir.to_path_buf());
            Ok(())
        },
    )
    .err()
    .expect("该失败");
    assert_eq!(err.stage, Stage::WriteTmp);
    put_settled(
        &at,
        &tmp,
        b"x",
        |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        &seen,
        false,
    )
    .err()
    .expect("该失败");
    assert!(
        seen.borrow().is_empty(),
        "失败的不该落盘：{:?}",
        seen.borrow()
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 落盘失败 ⇒ 回 `Settle`：目标已是新正文、旁名不在。
#[test]
fn a_settle_that_fails_reports_settle_with_the_new_body_in_place() {
    let (d, at, tmp) = scratch("settle-fail");
    std::fs::write(&at, b"old").expect("预置");
    let seen = std::cell::RefCell::new(Vec::new());
    let err = put_settled(&at, &tmp, b"new", rename, &seen, true)
        .err()
        .expect("该失败");
    assert_eq!(err.stage, Stage::Settle);
    assert_eq!(std::fs::read(&at).expect("读"), b"new");
    assert!(!tmp.exists(), "旁名留下了");
    std::fs::remove_dir_all(&d).ok();
}

/// 真的那一份落盘（unix 只读打开父目录 `sync_all`）在真目录上成。
#[test]
fn the_real_settle_works_on_a_real_dir() {
    let (d, _, _) = scratch("settle-real");
    crate::atomic::settle_dir(&d).expect("落盘");
    std::fs::remove_dir_all(&d).ok();
}

/// 并发两写：两条线程各用自己的旁名同写一个目标多轮 ⇒ 每轮之后目标都是其中一份的整份，旁名一个不留。
#[test]
fn two_concurrent_writers_never_leave_a_mixed_or_partial_target() {
    let (d, at, _) = scratch("race");
    let a = vec![b'a'; 64 * 1024];
    let b = vec![b'b'; 48 * 1024];
    std::thread::scope(|s| {
        for (tag, body) in [("a", &a), ("b", &b)] {
            let at = at.clone();
            let d = d.clone();
            s.spawn(move || {
                for i in 0..200 {
                    let tmp = d.join(format!(".state.json.{tag}.{i}.tmp"));
                    put(&at, &tmp, body).expect("写");
                }
            });
        }
        // 读的一方：读到的每一份都是整份 a 或整份 b。
        for _ in 0..400 {
            if let Ok(got) = std::fs::read(&at) {
                assert!(got == a || got == b, "读到拼的或半截的：{} 字节", got.len());
            }
        }
    });
    let got = std::fs::read(&at).expect("读");
    assert!(got == a || got == b);
    let left: Vec<String> = test_home::list(&d)
        .into_iter()
        .filter(|n| n != "state.json")
        .collect();
    assert!(left.is_empty(), "旁名留下了：{left:?}");
    std::fs::remove_dir_all(&d).ok();
}

/// 半截文件：`fill` 写了一半就 panic ⇒ 目标原样，只剩一份只给本人的旁名（不当目标读）。
#[test]
fn a_fill_that_panics_halfway_leaves_the_target_whole() {
    let (d, at, tmp) = scratch("panic");
    std::fs::write(&at, b"intact").expect("预置");
    let (at2, tmp2) = (at.clone(), tmp.clone());
    let r = std::panic::catch_unwind(move || {
        write_atomic(&at2, &tmp2, create_new_private, |f| {
            f.write_all(b"half of")?;
            panic!("崩在一半");
        })
    });
    assert!(r.is_err());
    assert_eq!(std::fs::read(&at).expect("读"), b"intact");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(&tmp)
            .expect("旁名在")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(m, 0o600);
    }
    std::fs::remove_dir_all(&d).ok();
}
