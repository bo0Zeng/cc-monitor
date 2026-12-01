//! **存储层计量表** —— 判据。不拿墙钟：照计数写上界。经 `Own` 写的那几条用只此一测用的文件名（表是进程里一张，各测并跑不串格）。
//!
//! | # | 判据 |
//! |---|---|
//! | M1 | 状态整份写 5 次各 10 B ⇒ `writes`＝5、`fsyncs`＝5、`write_bytes`＝50 |
//! | M2 | 缓存写 4 次各 3 B ⇒ `writes`＝4、`fsyncs`＝0 |
//! | M3 | 追加 3 次共 9 B ⇒ `appends`＝3、`append_bytes`＝9、`fsyncs`＝3 |
//! | M4 | 写回器同一份字节登记 6 次（次次到点）⇒ 只写 1 次、`same_skipped`＝5 |
//! | M5 | 到点 1 次后去抖窗里再登 4 次 ⇒ 写 1 次、`merged`＝4 |
//! | M6 | 声明表目录行底下 3 份 ⇒ 并成那个目录一格；根外路径照原路径一格（不是 UTF-8 的照字节同一格） |
//! | M7 | 没接钟 ⇒ 没有起点、不记时刻；接钟之后写 ⇒ 时刻是钟给的那一刻，读不改它 |
//! | M8 | 判据的三种造法造出来、一个字节没写 ⇒ 根底下的路径已记在 `.cc-monitor/…` 那一格（登根在造句柄那一下，记一笔不登） |

use super::*;
use crate::platform::fs::Own;
use std::sync::Arc;

fn own_in(tag: &str) -> (Own, crate::platform::fs::OwnPath, std::path::PathBuf) {
    let home = test_home::scratch(tag);
    let own = Own::issue_at(&home);
    let dir = own.home_dir().expect("家");
    own.ensure_dir(&dir).expect("建");
    (own, dir, home)
}

#[test]
fn m1_state_writes_count_each_with_one_fsync() {
    let (own, dir, home) = own_in("meter-m1");
    let file = dir.join("meter-m1.json").expect("名");
    let held = own.lock(&dir).expect("锁");
    for _ in 0..5 {
        own.write(&file, &held, b"0123456789").expect("写");
    }
    let t = meter().tally(file.as_path());
    assert_eq!(
        (t.writes, t.write_bytes, t.fsyncs, t.appends),
        (5, 50, 5, 0),
        "{t:?}"
    );
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn m2_cache_writes_take_no_fsync() {
    let (own, dir, home) = own_in("meter-m2");
    let file = dir.join("meter-m2.json").expect("名");
    let held = own.lock(&dir).expect("锁");
    for _ in 0..4 {
        own.write_cache(&file, &held, b"abc").expect("写");
    }
    let t = meter().tally(file.as_path());
    assert_eq!((t.writes, t.write_bytes, t.fsyncs), (4, 12, 0), "{t:?}");
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn m3_appends_count_bytes_and_one_fsync_each() {
    let (own, dir, home) = own_in("meter-m3");
    let file = dir.join("meter-m3.journal").expect("名");
    let held = own.lock(&dir).expect("锁");
    for line in [&b"a\n"[..], b"bb\n", b"ccc\n"] {
        own.append(&file, &held, line).expect("追加");
    }
    let t = meter().tally(file.as_path());
    assert_eq!(
        (t.appends, t.append_bytes, t.fsyncs, t.writes),
        (3, 9, 3, 0),
        "{t:?}"
    );
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn m4_same_bytes_through_the_write_back_land_once() {
    let (own, dir, home) = own_in("meter-m4");
    own.arm_write_back();
    let file = dir.join("meter-m4.json").expect("名");
    let body: crate::platform::fs::own::Body = Arc::new(|| Some(b"same".to_vec()));
    for i in 0..6u64 {
        own.write_back(
            std::slice::from_ref(&dir),
            &file,
            1_000,
            i * 10_000,
            Arc::clone(&body),
        );
    }
    let t = meter().tally(file.as_path());
    assert_eq!((t.writes, t.same_skipped, t.merged), (1, 5, 0), "{t:?}");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn m5_registrations_before_due_are_merged_not_written() {
    let (own, dir, home) = own_in("meter-m5");
    own.arm_write_back();
    let file = dir.join("meter-m5.json").expect("名");
    let body: crate::platform::fs::own::Body = Arc::new(|| Some(b"x".to_vec()));
    own.write_back(
        std::slice::from_ref(&dir),
        &file,
        60_000,
        1_000,
        Arc::clone(&body),
    );
    for i in 1..=4u64 {
        own.write_back(
            std::slice::from_ref(&dir),
            &file,
            60_000,
            1_000 + i,
            Arc::clone(&body),
        );
    }
    let t = meter().tally(file.as_path());
    assert_eq!((t.writes, t.merged), (1, 4), "{t:?}");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn m6_files_under_a_declared_dir_row_share_its_cell_and_strays_keep_their_path() {
    let m = Meter::new();
    let root = std::path::Path::new("/meter-m6-home/.cc-monitor");
    m.root(root);
    let q = relay_route_core::OWN_HOME_ENTRIES
        .iter()
        .find(|e| e.0 == "sessionQueue")
        .expect("会话队列那一行")
        .1;
    let under = |name: &str| {
        root.join(q.strip_prefix(".cc-monitor/").expect("在家里那一层"))
            .join(name)
    };
    for sid in ["a.json", "b.json", "c.json"] {
        m.note(
            &under(sid),
            Event::Wrote {
                bytes: 7,
                synced: true,
            },
        );
    }
    let table = m.table();
    assert_eq!(table.len(), 1, "按会话一份的几份该并成一格：{table:?}");
    assert_eq!(table[0].0, std::path::Path::new(q));
    assert_eq!((table[0].1.writes, table[0].1.write_bytes), (3, 21));
    let stray = std::path::Path::new("/meter-m6-elsewhere/x.json");
    m.note(stray, Event::Read { bytes: 4 });
    assert_eq!(m.key_of(stray), stray);
    assert_eq!(m.tally(stray).reads, 1);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::path::Path::new(std::ffi::OsStr::from_bytes(
            b"/meter-m6-elsewhere/\xff.json",
        ));
        m.note(odd, Event::Read { bytes: 2 });
        m.note(odd, Event::Read { bytes: 2 });
        assert_eq!(
            m.key_of(odd).as_os_str().as_bytes(),
            b"/meter-m6-elsewhere/\xff.json",
            "照字节，不有损拼"
        );
        assert_eq!(m.tally(odd).reads, 2);
        assert_eq!(m.tally(stray).reads, 1, "不同字节不串格");
    }
}

#[test]
fn m7_no_clock_no_times_then_the_clock_gives_them() {
    static NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5_000);
    fn now() -> u64 {
        NOW.load(std::sync::atomic::Ordering::Relaxed)
    }
    let m = Meter::new();
    let p = std::path::Path::new("/meter-m7/x.json");
    m.note(
        p,
        Event::Wrote {
            bytes: 1,
            synced: false,
        },
    );
    assert_eq!(m.since(), None);
    assert_eq!(m.tally(p).last_write_ms, None);
    m.clock(now);
    assert_eq!(m.since(), Some(5_000));
    NOW.store(9_000, std::sync::atomic::Ordering::Relaxed);
    m.note(
        p,
        Event::Appended {
            bytes: 1,
            synced: true,
        },
    );
    assert_eq!(m.tally(p).last_write_ms, Some(9_000));
    NOW.store(12_000, std::sync::atomic::Ordering::Relaxed);
    m.note(p, Event::Read { bytes: 1 });
    assert_eq!(
        m.tally(p).last_write_ms,
        Some(9_000),
        "读不改最后一次写的时刻"
    );
}

#[test]
fn m8_test_issuers_meet_their_roots_before_any_write() {
    let cell = std::path::Path::new(".cc-monitor/meter-m8.json");
    let home = test_home::scratch("meter-m8-at");
    let _own = Own::issue_at(&home);
    assert_eq!(
        meter().key_of(&home.join(".cc-monitor").join("meter-m8.json")),
        cell,
        "issue_at"
    );
    let data = test_home::scratch("meter-m8-data");
    let _own = Own::issue_data_at(&data);
    assert_eq!(
        meter().key_of(&data.join("meter-m8.json")),
        cell,
        "issue_data_at"
    );
    let (h, d) = (
        test_home::scratch("meter-m8-rh"),
        test_home::scratch("meter-m8-rd"),
    );
    let _own = Own::issue_roots(&h, &d);
    assert_eq!(
        meter().key_of(&h.join(".cc-monitor").join("meter-m8.json")),
        cell,
        "issue_roots 家里那一根"
    );
    assert_eq!(
        meter().key_of(&d.join("meter-m8.json")),
        cell,
        "issue_roots 数据目录那一根"
    );
    for p in [home, data, h, d] {
        std::fs::remove_dir_all(p).ok();
    }
}
