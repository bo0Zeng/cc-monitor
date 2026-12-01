//! `files/size.rs` 的判据 —— **算目录大小**。
//!
//! 要求：「复制目录 · 批量复制 · 跨机复制 · **算目录大小** · 解压」＋ `§3.7`「不跨文件系统边界那一档没做
//! （设备号要走 `platform/`）」＋ 用户「我能连 ssh 对机器文件进行什么操作，后端就应该能进行什么操作」。
//!
//! | 判据 | 钉的那一形 | 两侧异源在哪 |
//! |---|---|---|
//! | [`a_planted_tree_measures_to_hand_counted_numbers`] | 一棵铺好的树 ⇒ 七个数逐格等于手数的（链接记数不算字节） | 期望手写 |
//! | [`a_directory_on_another_device_is_counted_as_skipped_and_not_entered`] | 注入「这个子目录在另一个设备上」⇒ 不进去、`skipped_mounts == 1`；正控：同一棵不注入 ⇒ 进去 | 期望手写；真挂载点造不出来（如实） |
//! | [`a_file_measures_as_itself`] | 顶上是文件 ⇒ `files: 1`、`bytes` == 它的长度 | 期望手写 |
//! | [`the_device_of_two_paths_on_one_filesystem_is_the_same`] | `platform::paths::device_of` 同一文件系统上两条路径相等且非空（unix） | 两次独立读 |
//! | [`the_command_face_answers_exactly_the_declared_fields`] | 读不到 ⇒ `unreadable`；没给 ⇒ `bad_args`；空的 ⇒ `bad_path` | 回包的键由类型管 |

use super::*;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("ccm-size-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&p).ok();
    std::fs::create_dir_all(&p).expect("建临时根");
    p
}

/// `t/{a.bin(3), d/{b.bin(5), e/{c.bin(7)}}, m/{z.bin(11)}}` ＋（unix）一条链接 `t/ln -> a.bin`。
fn plant(base: &std::path::Path) -> std::path::PathBuf {
    let t = base.join("t");
    std::fs::create_dir_all(t.join("d/e")).expect("铺");
    std::fs::create_dir_all(t.join("m")).expect("铺");
    std::fs::write(t.join("a.bin"), b"abc").expect("铺");
    std::fs::write(t.join("d/b.bin"), b"12345").expect("铺");
    std::fs::write(t.join("d/e/c.bin"), b"1234567").expect("铺");
    std::fs::write(t.join("m/z.bin"), b"12345678901").expect("铺");
    #[cfg(unix)]
    std::os::unix::fs::symlink(t.join("a.bin"), t.join("ln")).expect("铺链接");
    t
}

#[test]
#[cfg(unix)]
fn a_planted_tree_measures_to_hand_counted_numbers() {
    let base = temp_root("tree");
    let t = plant(&base);
    let m = measure(&t).expect("量不出来");
    assert_eq!(
        m,
        Measured {
            bytes: 3 + 5 + 7 + 11,
            files: 4,
            dirs: 4,
            links: 1,
            other: 0,
            skipped_mounts: 0,
            unreadable_dirs: 0,
        }
    );
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn a_directory_on_another_device_is_counted_as_skipped_and_not_entered() {
    let base = temp_root("mnt");
    let t = plant(&base);
    let mounted = t.join("m");
    let dev = |p: &std::path::Path| Some(if p == mounted { 2 } else { 1 });
    let m = measure_with(&t, dev).expect("量不出来");
    assert_eq!(
        (m.skipped_mounts, m.dirs, m.files, m.bytes),
        (1, 3, 3, 3 + 5 + 7),
        "挂着的那一格被走进去了（或者没记数）"
    );
    // 正控：不注入 ⇒ 同一棵全走进去。
    let all = measure_with(&t, |_| Some(1)).expect("量不出来");
    assert_eq!((all.skipped_mounts, all.dirs, all.files), (0, 4, 4));
    std::fs::remove_dir_all(&base).ok();
}

/// 一项算下来的那一句由这里写（出口只摆）：名字 · 人读的大小 · 字节数 · 文件数 · 目录数，链接 · 没走进的挂载点 ·
/// 读不进的目录非零才接上。两组数各一句，跨组缺席 —— 写死一组只会在一组上碰巧对。
#[test]
fn the_said_line_carries_the_measured_numbers_and_only_the_nonzero_extras() {
    let line = |name: &str, human: &str, bytes: &str, files: &str, dirs: &str| {
        copy_core::copy_text(
            "beFilesSize.outcome.line",
            &[
                ("name", name),
                ("human", human),
                ("bytes", bytes),
                ("files", files),
                ("dirs", dirs),
            ],
        )
    };
    let bare = Measured {
        bytes: 2048,
        files: 3,
        dirs: 2,
        ..Measured::default()
    };
    assert_eq!(
        said("报表", &bare),
        line("报表", &copy_core::size_text(2048), "2048", "3", "2")
    );
    let holes = Measured {
        bytes: 7,
        files: 1,
        dirs: 9,
        links: 4,
        other: 6,
        skipped_mounts: 5,
        unreadable_dirs: 8,
    };
    let want = [
        line("x", &copy_core::size_text(7), "7", "1", "9"),
        copy_core::copy_text("beFilesSize.outcome.links", &[("n", "4")]),
        copy_core::copy_text("beFilesSize.outcome.mounts", &[("n", "5")]),
        copy_core::copy_text("beFilesSize.outcome.unreadable", &[("n", "8")]),
    ]
    .concat();
    assert_eq!(said("x", &holes), want);
    assert!(!said("报表", &bare).contains(&copy_core::copy_text(
        "beFilesSize.outcome.links",
        &[("n", "0")]
    )));
}

#[test]
fn a_file_measures_as_itself() {
    let base = temp_root("file");
    let t = plant(&base);
    let m = measure(&t.join("d/b.bin")).expect("量不出来");
    assert_eq!(
        m,
        Measured {
            bytes: 5,
            files: 1,
            ..Measured::default()
        }
    );
    std::fs::remove_dir_all(&base).ok();
}

#[test]
#[cfg(unix)]
fn the_device_of_two_paths_on_one_filesystem_is_the_same() {
    let base = temp_root("dev");
    let t = plant(&base);
    let a = crate::platform::paths::device_of(&t);
    let b = crate::platform::paths::device_of(&t.join("d/e"));
    assert!(a.is_some(), "unix 上问不出设备号");
    assert_eq!(a, b, "同一个文件系统上两条路径的设备号不等");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn the_command_face_answers_exactly_the_declared_fields() {
    let base = temp_root("face");
    let t = plant(&base);
    let v = crate::files::test_support::answer_wire(
        "files-size",
        &serde_json::json!({ "path": t.to_string_lossy() }),
        &Default::default(),
    )
    .expect("一趟干净的算大小被拒了");
    assert_eq!(v["bytes"], 3 + 5 + 7 + 11);
    // 回包带写好的那一句，名字是这一项的末段。
    let m = measure(&t).expect("量不出来");
    assert_eq!(v["said"], said("t", &m));
    let e = crate::files::test_support::answer_wire(
        "files-size",
        &serde_json::json!({ "path": base.join("没有").to_string_lossy() }),
        &Default::default(),
    )
    .expect_err("不存在的路径算出了大小");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "unreadable"
    );
    // 原因说成原因词（全仓那一张表），系统原话不上句子、跟着进复制详情。
    let not_found = copy_core::io_reason(std::io::ErrorKind::NotFound);
    assert_eq!(
        e.said,
        copy_core::copy_text("beFilesRead.size.unreadable", &[("kind", &not_found)])
    );
    assert!(
        e.raw.as_deref().is_some_and(|r| !r.is_empty()),
        "系统原话丢了：{e:?}"
    );
    let e = crate::files::test_support::answer_wire(
        "files-size",
        &serde_json::json!({}),
        &Default::default(),
    )
    .expect_err("没给 path 竟然收了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "bad_args"
    );
    let e = crate::files::test_support::answer_wire(
        "files-size",
        &serde_json::json!({ "path": "" }),
        &Default::default(),
    )
    .expect_err("空路径竟然收了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "bad_path"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 要求：「不跨文件系统边界那一档没做（设备号要走 `platform/`）」。
///
/// 索引那一侧同一个判法：注入「这个子目录在另一个设备上」⇒ 那个目录本身在索引里、它底下的不在、`skipped_mounts == 1`；
/// 正控：不注入 ⇒ 底下的在、`skipped_mounts == 0`。期望手写（真挂载点造不出来，如实）。
#[test]
fn the_index_does_not_walk_into_another_filesystem() {
    let base = temp_root("idxmnt");
    let t = plant(&base);
    let mounted = t.join("m");
    let has = |snap: &crate::files::index::Snapshot, p: &std::path::Path| {
        let want = crate::files::raw::path_bytes(p).to_vec();
        (0..snap.entries()).any(|i| snap.get(i) == Some(want.as_slice()))
    };
    let snap = crate::files::index::build_with(&t, |p| Some(if p == mounted { 2 } else { 1 }));
    assert_eq!(snap.stats().skipped_mounts, 1);
    assert!(has(&snap, &mounted), "挂载点那个目录本身该在索引里");
    assert!(!has(&snap, &mounted.join("z.bin")), "走进了另一个文件系统");
    assert!(has(&snap, &t.join("d/e/c.bin")), "同一个文件系统里的丢了");
    let all = crate::files::index::build_with(&t, |_| Some(1));
    assert_eq!(all.stats().skipped_mounts, 0);
    assert!(
        has(&all, &mounted.join("z.bin")),
        "正控：不注入时底下的该在"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// `files-stat` 的属主与链接指向：普通文件 ⇒ `link_target` 为 `null`；路径本身是链接 ⇒ 目标原文（不解）；
/// 属主跟链接（链接与它指向的文件同一个属主），unix 上非空。
#[cfg(unix)]
#[test]
fn stat_reports_the_owner_and_where_a_link_points() {
    let base = temp_root("stat-owner");
    std::fs::write(base.join("a.bin"), b"abc").expect("铺");
    std::os::unix::fs::symlink("a.bin", base.join("ln")).expect("铺链接");
    let stat = |name: &str| {
        crate::files::test_support::answer_wire(
            "files-stat",
            &serde_json::json!({ "path": base.join(name).to_string_lossy() }),
            &Default::default(),
        )
        .expect("该答得出来")
    };
    let (f, l) = (stat("a.bin"), stat("ln"));
    assert_eq!(
        f["link_target"],
        serde_json::Value::Null,
        "普通文件不是链接"
    );
    assert_eq!(
        l["link_target"],
        serde_json::json!("a.bin"),
        "链接的目标要原文"
    );
    let owner = f["owner"].as_str().expect("unix 上属主该有");
    assert!(!owner.is_empty());
    assert_eq!(l["owner"], f["owner"], "属主跟链接，与它指向的那份同一个");
    std::fs::remove_dir_all(&base).ok();
}
