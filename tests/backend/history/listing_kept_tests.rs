//! 本台清单的成品缓存（`history/listing.rs` 的 [`kept_tree`]）与清单节点交来的那一份（`list_node::ListNode::take_moved`）：
//! 只重核响过的会话 · 目录建删才重列 · 整核兜底 · 落盘节流。每条判据各用自己那一组临时记录根（系统临时目录）。

use super::*;
use crate::history::list_node::{ListNode, Moved};
use std::time::{Duration, SystemTime};

/// 逐份核对（[`super::analyze_session_cached`]）每核一份记一笔；按记录分开记（别的判据同时在扫别的记录）。
static CHECKS: std::sync::Mutex<std::collections::BTreeMap<PathBuf, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// 产品那一侧（[`super::tally_check`]）只在测试构建里调它。
pub(super) fn tally_check(p: &Path) {
    let mut t = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    *t.entry(p.to_path_buf()).or_default() += 1;
}

/// `root` 底下各份记录被核了几次（只数自己那一组夹具），数完清零。
fn checks_under(root: &Path) -> std::collections::BTreeMap<String, u64> {
    let mut t = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    let mine: Vec<PathBuf> = t.keys().filter(|p| p.starts_with(root)).cloned().collect();
    mine.into_iter()
        .filter_map(|p| {
            let n = t.remove(&p)?;
            Some((p.file_stem()?.to_string_lossy().into_owned(), n))
        })
        .collect()
}

fn total(c: &std::collections::BTreeMap<String, u64>) -> u64 {
    c.values().sum()
}

/// 一组临时记录根：`<tmp>/projects/<目录>/<sid>.jsonl`，每一家的家都是 `<tmp>`。
struct Fixture {
    tmp: PathBuf,
    homes: Vec<AgentHome>,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let tmp = std::env::temp_dir().join(format!("ccm-kept-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("projects")).unwrap();
        let homes = crate::agents::IntoHomes::into_homes(tmp.as_path());
        Fixture { tmp, homes }
    }

    fn dir(&self, d: &str) -> PathBuf {
        let p = self.tmp.join("projects").join(d);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn write(&self, d: &str, sid: &str, lines: usize) -> PathBuf {
        let p = self.dir(d).join(format!("{sid}.jsonl"));
        std::fs::write(&p, (0..lines).map(|i| line(d, i)).collect::<String>()).unwrap();
        p
    }

    fn append(&self, d: &str, sid: &str) {
        use std::io::Write as _;
        let p = self.dir(d).join(format!("{sid}.jsonl"));
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(line(d, 99).as_bytes())
            .unwrap();
    }

    /// 各记录目录的修改时刻拨回同一个早先的时刻（夹具刚写的目录不算「刚动过、拿不准」；两组根里同名目录的修改时刻也一样）。
    fn backdate(&self) {
        let past = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 0);
        let projects = self.tmp.join("projects");
        for name in test_home::list(&projects) {
            std::fs::File::open(projects.join(name))
                .and_then(|d| d.set_modified(past))
                .unwrap();
        }
    }

    /// 问一次成品（`now` ＝ 这一问在哪一刻，毫秒）。
    fn ask(&self, kept: &mut KeptTree, moved: &Moved, now: u64) -> DirSessions {
        let at = At { now_ms: now };
        kept_tree(crate::agents::REGISTRY, &self.homes, moved, at, kept)
            .expect("读得了")
            .expect("记录树在")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

fn line(d: &str, i: usize) -> String {
    format!(
        "{{\"type\":\"user\",\"cwd\":\"/w/{d}\",\"timestamp\":\"2026-10-01T08:{:02}:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"第 {i} 句\"}}}}\n",
        i % 60
    )
}

fn rung(sids: &[&str]) -> Moved {
    Moved {
        all: false,
        sids: sids.iter().map(|s| s.to_string()).collect(),
    }
}

/// 成品里那一份的条数（没有 ⇒ `None`）。
fn count_of(tree: &DirSessions, sid: &str) -> Option<u32> {
    tree.iter()
        .filter_map(|(_, r)| r.as_ref().ok())
        .flatten()
        .find(|r| r.session_id == sid)
        .map(|r| r.message_count_approx)
}

fn sids_of(tree: &DirSessions) -> Vec<String> {
    let mut v: Vec<String> = tree
        .iter()
        .filter_map(|(_, r)| r.as_ref().ok())
        .flatten()
        .map(|r| r.session_id.clone())
        .collect();
    v.sort();
    v
}

/// 两个记录目录各三份，热过一遍。
fn two_dirs(name: &str) -> (Fixture, KeptTree, u64) {
    let f = Fixture::new(name);
    for d in ["proj-a", "proj-b"] {
        for i in 1..=3 {
            f.write(d, &format!("{d}-s{i}"), 1);
        }
    }
    f.backdate();
    let mut kept = KeptTree::default();
    let t0 = crate::common::time::now_ms();
    f.ask(&mut kept, &Moved::default(), t0);
    checks_under(&f.tmp);
    (f, kept, t0)
}

/// ★ 清单节点另记一份响过的会话：取走即清；`asked`（去重那一份）不吃掉它；`moved(None)` ⇒ `all`；取过再响进下一次。
#[test]
fn the_node_hands_over_what_rang_since_the_last_take() {
    let n = ListNode::default();
    n.moved(Some("a"));
    n.moved(Some("b"));
    n.moved(Some("a"));
    assert_eq!(n.take_moved(), rung(&["a", "b"]));
    assert_eq!(n.take_moved(), Moved::default(), "取走即清");
    n.moved(Some("a"));
    n.asked();
    assert_eq!(n.take_moved(), rung(&["a"]), "asked 不吃掉成品缓存那一份");
    n.moved(None);
    assert!(n.take_moved().all, "不分会话的那一下 ⇒ all");
    n.moved(Some("c"));
    assert_eq!(n.take_moved(), rung(&["c"]), "取过以后再响 ⇒ 进下一次取");
}

/// ★ 只响一个 sid、那一份长了一行 ⇒ 只核那一份（其余 0 次），那一行条数跟着变。
#[test]
fn only_the_rung_session_is_checked() {
    let (f, mut kept, t0) = two_dirs("one");
    f.append("proj-a", "proj-a-s2");
    let tree = f.ask(&mut kept, &rung(&["proj-a-s2"]), t0 + 1_000);
    let c = checks_under(&f.tmp);
    assert_eq!(c.get("proj-a-s2"), Some(&1), "{c:?}");
    assert_eq!(total(&c), 1, "别的会话也核了：{c:?}");
    assert_eq!(count_of(&tree, "proj-a-s2"), Some(2));
    assert_eq!(count_of(&tree, "proj-b-s1"), Some(1));
}

/// ★ 什么都没响 ⇒ 一份都不核，出的与上一份相同。
#[test]
fn nothing_rang_checks_nothing() {
    let (f, mut kept, t0) = two_dirs("none");
    let before = f.ask(&mut kept, &Moved::default(), t0);
    checks_under(&f.tmp);
    let after = f.ask(&mut kept, &Moved::default(), t0 + 1_000);
    assert_eq!(total(&checks_under(&f.tmp)), 0);
    assert_eq!(before, after);
}

/// ★ 一个目录里新建一份 · 删一份（没响）⇒ 只那一目录重列：新的在、删的不在，另一个目录一份都不核。
#[test]
fn a_file_made_or_removed_relists_only_its_dir() {
    let (f, mut kept, _) = two_dirs("struct");
    f.write("proj-a", "proj-a-new", 1);
    std::fs::remove_file(f.dir("proj-a").join("proj-a-s1.jsonl")).unwrap();
    // 问在建删之后 10 秒那一刻：目录的修改时刻已信得过，靠「变了」重列（不是靠刚动过不信）。
    let at = crate::common::time::now_ms() + 10_000;
    let tree = f.ask(&mut kept, &Moved::default(), at);
    let c = checks_under(&f.tmp);
    assert!(
        c.keys().all(|k| k.starts_with("proj-a")),
        "别的目录也核了：{c:?}"
    );
    let sids = sids_of(&tree);
    assert!(sids.contains(&"proj-a-new".to_string()), "{sids:?}");
    assert!(!sids.contains(&"proj-a-s1".to_string()), "{sids:?}");
    assert_eq!(sids.len(), 6);
}

/// ★ 目录刚动过（修改时刻离此刻不到拿不准的那一截）⇒ 不信它，每问都重列那一目录。
#[test]
fn a_dir_touched_just_now_is_not_trusted() {
    let (f, mut kept, t0) = two_dirs("racy");
    f.write("proj-a", "proj-a-new", 1);
    for k in 1..=2 {
        f.ask(&mut kept, &Moved::default(), t0 + k * 1_000);
        let c = checks_under(&f.tmp);
        assert_eq!(c.get("proj-a-new"), Some(&1), "刚动过的目录没重列：{c:?}");
    }
}

/// ★ 换一组记录根 ⇒ 出的只有新根的会话（新根里有同名 · 同修改时刻的目录也不拿旧根那一份顶）。
#[test]
fn another_set_of_roots_starts_over() {
    let (_f, mut kept, t0) = two_dirs("roots-a");
    let g = Fixture::new("roots-b");
    g.write("proj-a", "proj-z-s1", 1);
    g.backdate();
    let tree = g.ask(&mut kept, &Moved::default(), t0 + 1_000);
    assert_eq!(sids_of(&tree), vec!["proj-z-s1".to_string()]);
}

/// ★ `all` · 过了 `FULL_EVERY` ⇒ 每份核一遍。
#[test]
fn all_or_a_stale_cache_checks_every_session() {
    let (f, mut kept, t0) = two_dirs("full");
    let all = Moved {
        all: true,
        ..Moved::default()
    };
    f.ask(&mut kept, &all, t0 + 1_000);
    assert_eq!(total(&checks_under(&f.tmp)), 6);
    f.ask(&mut kept, &Moved::default(), t0 + 2_000);
    assert_eq!(total(&checks_under(&f.tmp)), 0, "整核之后又不核了");
    f.ask(&mut kept, &Moved::default(), t0 + FULL_EVERY + 2_000);
    assert_eq!(total(&checks_under(&f.tmp)), 6);
}

/// ★ N 份会话、K 次各长一行并响同一个 sid ⇒ 逐份核对一共 K 次，不随 N 涨（整台逐份扫那一形是 N·K 次，量给验收记录）。
#[test]
fn checks_grow_with_the_rings_not_with_the_sessions() {
    const N: usize = 40;
    const K: usize = 5;
    let f = Fixture::new("scale");
    for i in 0..N {
        f.write("proj-big", &format!("big-{i:02}"), 1);
    }
    f.backdate();
    let mut kept = KeptTree::default();
    let t0 = crate::common::time::now_ms();
    f.ask(&mut kept, &Moved::default(), t0);
    checks_under(&f.tmp);
    for k in 0..K {
        f.append("proj-big", "big-07");
        f.ask(&mut kept, &rung(&["big-07"]), t0 + (1 + k as u64) * 1_000);
    }
    let kept_n = total(&checks_under(&f.tmp));
    for _ in 0..K {
        f.append("proj-big", "big-07");
        sessions_by_dir_among(crate::agents::REGISTRY, &f.homes, None).unwrap();
    }
    let whole_n = total(&checks_under(&f.tmp));
    eprintln!(
        "同一批事件（{N} 份会话 · 响 {K} 次）：逐份核对 整台扫 {whole_n} 次 · 成品缓存 {kept_n} 次"
    );
    assert_eq!(kept_n, K as u64);
    assert_eq!(whole_n, (N * K) as u64);
}

/// ★ 清单缓存经缓存口落：没开写回器 ⇒ 一份不落；开着、去抖窗口里变 N 次 ⇒ 至多落 1 次（落了的那一份在盘上、带声明的版本）；
/// 窗口里留着的脏 ⇒ 冲刷时落。
#[test]
fn the_listing_cache_lands_at_most_once_per_window() {
    let base = test_home::scratch("listing-window");
    std::fs::create_dir_all(&base).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&base);
    let (_, file) = store_at(&own).expect("落点");
    DIRTY.store(true, Ordering::Relaxed);
    assert_eq!(write_to(&own, 0), None);
    assert!(!file.as_path().exists(), "没开写回器也落了");
    own.arm_write_back();
    let mut writes = 0;
    for i in 0..6 {
        DIRTY.store(true, Ordering::Relaxed);
        writes += u32::from(write_to(&own, 1_000 + i).is_some());
    }
    assert!(writes <= 1, "窗口里变 6 次落了 {writes} 次");
    DIRTY.store(true, Ordering::Relaxed);
    write_to(&own, 1_010);
    own.flush_write_back();
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file.as_path()).expect("落了")).unwrap();
    assert_eq!(saved["version"], serde_json::json!(STORE_VERSION));
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 装回的那一份记下了指纹：要写的与它逐字节相同 ⇒ 一次都不写（文件节点不换）；变了 ⇒ 写一次。
#[test]
fn an_unchanged_cache_body_is_not_written_again() {
    let base = test_home::scratch("listing-same");
    std::fs::create_dir_all(&base).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&base);
    own.arm_write_back();
    let (dirs, file) = store_at(&own).expect("落点");
    for d in &dirs {
        own.ensure_dir(d).unwrap();
    }
    std::fs::write(file.as_path(), b"{\"a\":1}").unwrap();
    #[cfg(unix)]
    let node = |p: &Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).unwrap());
    #[cfg(not(unix))]
    let node = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
    let first = node(file.as_path());
    STORE_CACHE.loaded(&own, &dirs, &file, b"{\"a\":1}");
    let same = STORE_CACHE.mark_dirty_at(&own, &dirs, &file, 0, || Some(b"{\"a\":1}".to_vec()));
    assert_eq!(same, None, "装回的没变也写了");
    assert_eq!(node(file.as_path()), first, "没变也换了文件");
    let changed = STORE_CACHE.mark_dirty_at(&own, &dirs, &file, 10_000_000, || {
        Some(b"{\"a\":2}".to_vec())
    });
    assert!(changed.is_some(), "变了没写");
    assert_eq!(std::fs::read(file.as_path()).unwrap(), b"{\"a\":2}");
    std::fs::remove_dir_all(&base).ok();
}

// ───────────────────────── 成品的架（`Shelf`）：锁里只取 · 换，扫在锁外 ─────────────────────────

/// 照架上那一份答：欠着的那几样 · 架上那个数（不换成品，原样放回）。
fn peek(shelf: &Shelf<u32>) -> (Moved, u32) {
    shelf
        .ask(Moved::default(), |n, owed| {
            Ok::<_, ()>((*n, (owed.clone(), *n)))
        })
        .unwrap()
}

/// ★ 一问正在扫（扫的那一步停住）⇒ 另一问照样扫完、答出来，不等前一问。
#[test]
fn a_second_ask_does_not_wait_for_a_scan_in_progress() {
    let shelf: Shelf<u32> = Shelf::default();
    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<u32>();
    let shelf = &shelf;
    std::thread::scope(|s| {
        s.spawn(move || {
            shelf
                .ask(Moved::default(), |_, _| {
                    started_tx.send(()).unwrap();
                    go_rx.recv().ok();
                    Ok::<_, ()>((1, ()))
                })
                .unwrap();
        });
        started_rx.recv().unwrap();
        s.spawn(move || {
            let got = shelf
                .ask(Moved::default(), |n, _| Ok::<_, ()>((*n + 10, *n + 10)))
                .unwrap();
            done_tx.send(got).unwrap();
        });
        let got = done_rx.recv_timeout(guard_core::wall::CEILING);
        go_tx.send(()).unwrap();
        assert_eq!(got, Ok(10), "后一问等着前一问扫完");
    });
}

/// ★ 一问取了响 x、扫失败 ⇒ 这一问照实失败，下一问欠着的里有 x，架上还是原来那一份。
#[test]
fn a_failed_scan_keeps_what_it_owed() {
    let shelf: Shelf<u32> = Shelf::default();
    let r = shelf.ask(rung(&["x"]), |_, owed| {
        assert_eq!(owed, &rung(&["x"]));
        Err::<(u32, ()), _>("读不了")
    });
    assert_eq!(r, Err("读不了"));
    assert_eq!(peek(&shelf), (rung(&["x"]), 0));
}

/// ★ 一问取了 x 正在扫，又响 x、被另一问取走 ⇒ 前一问先上架之后 x 照样欠着；后一问晚扫完不上架，架上是先上的那一份。
#[test]
fn a_ring_heard_during_a_scan_stays_owed() {
    let shelf: Shelf<u32> = Shelf::default();
    let (a_in_tx, a_in_rx) = std::sync::mpsc::channel::<()>();
    let (a_go_tx, a_go_rx) = std::sync::mpsc::channel::<()>();
    let (b_in_tx, b_in_rx) = std::sync::mpsc::channel::<()>();
    let (b_go_tx, b_go_rx) = std::sync::mpsc::channel::<()>();
    let shelf = &shelf;
    let b_in = std::thread::scope(|s| {
        let a = s.spawn(move || {
            shelf
                .ask(rung(&["x"]), |_, _| {
                    a_in_tx.send(()).unwrap();
                    a_go_rx.recv().ok();
                    Ok::<_, ()>((1, ()))
                })
                .unwrap();
        });
        a_in_rx.recv().unwrap();
        s.spawn(move || {
            shelf
                .ask(rung(&["x"]), |_, owed| {
                    assert!(owed.sids.contains("x"));
                    b_in_tx.send(()).unwrap();
                    b_go_rx.recv().ok();
                    Ok::<_, ()>((2, ()))
                })
                .unwrap();
        });
        let b_in = b_in_rx.recv_timeout(guard_core::wall::CEILING);
        a_go_tx.send(()).unwrap();
        a.join().unwrap();
        if b_in.is_err() {
            b_in_rx.recv().unwrap();
        }
        b_go_tx.send(()).unwrap();
        b_in
    });
    assert!(b_in.is_ok(), "后一问等着前一问扫完才扫");
    assert_eq!(peek(shelf), (rung(&["x"]), 1));
}

/// ★ 上架那一问核过的那几笔 ⇒ 下一问不再欠；架上是它那一份。
#[test]
fn what_a_shelved_scan_checked_is_no_longer_owed() {
    let shelf: Shelf<u32> = Shelf::default();
    shelf
        .ask(rung(&["x", "y"]), |n, _| Ok::<_, ()>((*n + 1, ())))
        .unwrap();
    assert_eq!(peek(&shelf), (Moved::default(), 1));
}

/// ★ 不分会话的那一下（`all`）同样欠着：扫失败 ⇒ 下一问还带 `all`；上架之后 ⇒ 不再欠。
#[test]
fn all_is_owed_until_a_scan_lands() {
    let shelf: Shelf<u32> = Shelf::default();
    let all = Moved {
        all: true,
        ..Moved::default()
    };
    let r = shelf.ask(all, |_, _| Err::<(u32, ()), _>("读不了"));
    assert_eq!(r, Err("读不了"));
    let owed = shelf
        .ask(Moved::default(), |n, owed| Ok::<_, ()>((*n + 1, owed.all)))
        .unwrap();
    assert!(owed, "扫失败之后 all 没欠着");
    assert_eq!(peek(&shelf), (Moved::default(), 1));
}
