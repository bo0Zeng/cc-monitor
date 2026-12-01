//! **数据层往存储层计量表里记的那几处** —— 判据（表本身的判据住 `platform/fs/meter.rs` 的测试）。
//! 表是进程里一张：各条用只此一测用的文件名，判的是这一测前后的差。
//!
//! | # | 判据 |
//! |---|---|
//! | D1 | 整读 3 次 ⇒ `reads` 加 3、`read_bytes` 加 3×长 |
//! | D2 | 流式读 1 次 ⇒ `reads` 加 1、`read_bytes` 加文件长 |
//! | D3 | 账本：按戳没动再读 ⇒ `stamp_hits` 加 1；日志只变长再读 ⇒ 日志那一格 `reads` 加 1、`read_bytes` 加新那截长；
//! |    | 日志在时整份换底本 ⇒ `compactions` 加 1；底本字节一样 ⇒ 不重写、`same_skipped` 加 1 |

use super::*;
use crate::platform::fs::meter::{meter, Tally};

fn own_in(tag: &str) -> (Own, OwnPath, std::path::PathBuf) {
    let home = test_home::scratch(tag);
    let own = Own::issue_at(&home);
    let dir = own.home_dir().expect("家");
    own.ensure_dir(&dir).expect("建");
    (own, dir, home)
}

fn tally(p: &Path) -> Tally {
    meter().tally(p)
}

const fn cap(bytes: u64) -> Cap {
    Cap {
        bytes,
        over: cap_core::Over::Reject,
    }
}

#[test]
fn r1_whole_reads_count_bytes() {
    let (own, dir, home) = own_in("meter-r1");
    let file = dir.join("meter-r1.json").expect("名");
    let held = own.lock(&dir).expect("锁");
    own.write(&file, &held, b"{\"a\":1}").expect("写");
    let before = tally(file.as_path());
    for _ in 0..3 {
        assert!(matches!(
            read_bytes(file.as_path(), cap(1024)),
            Read::Present(_)
        ));
    }
    let after = tally(file.as_path());
    assert_eq!(after.reads - before.reads, 3, "{after:?}");
    assert_eq!(after.read_bytes - before.read_bytes, 21, "{after:?}");
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn r2_a_streamed_read_counts_the_file_length() {
    let (own, dir, home) = own_in("meter-r2");
    let file = dir.join("meter-r2.json").expect("名");
    let held = own.lock(&dir).expect("锁");
    own.write(&file, &held, b"0123456789abcdef").expect("写");
    let doc: Doc<serde_json::Value> =
        Doc::of(&relay_route_core::Decl::<relay_route_core::Cache>::foreign(
            ".cc-monitor/meter-r2.json",
            cap(1024),
        ));
    let before = tally(file.as_path());
    let got = doc.read_stream(file.as_path(), |r| {
        let mut buf = vec![];
        std::io::Read::read_to_end(r, &mut buf).map_err(|e| Said::from(e.to_string()))?;
        Ok(buf.len())
    });
    assert!(matches!(got, Read::Present(16)));
    let after = tally(file.as_path());
    assert_eq!(
        (
            after.reads - before.reads,
            after.read_bytes - before.read_bytes
        ),
        (1, 16),
        "{after:?}"
    );
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Book {
    #[serde(default)]
    n: std::collections::BTreeMap<String, u64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
enum Put {
    Set(String, u64),
}

impl Fold for Book {
    type Change = Put;
    fn apply(&mut self, c: Put) {
        match c {
            Put::Set(k, v) => {
                self.n.insert(k, v);
            }
        }
    }
}

const B_BASE: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::json(
        ".cc-monitor/meter-r3.json",
        relay_route_core::Owner::Machine,
        1,
        1,
        cap(1 << 20),
    );
const B_JOURNAL: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::foreign(
        ".cc-monitor/meter-r3.journal",
        relay_route_core::Owner::Machine,
        cap(1 << 20),
    );
const BL: Ledger<Book> = Ledger::of(&B_BASE, &B_JOURNAL);

fn put(own: &Own, dir: &OwnPath, prev: Option<&Loaded<Book>>, k: &str, v: u64) -> Loaded<Book> {
    let held = own.lock(dir).expect("锁");
    let ((), now, _) = BL
        .change(own, dir, &held, prev, |_| ((), vec![Put::Set(k.into(), v)]))
        .expect("改");
    now
}

#[test]
fn r3_ledger_stamp_hits_tail_reads_compactions_and_same_bytes() {
    let (own, dir, home) = own_in("meter-r3");
    let base = dir.as_path().join("meter-r3.json");
    let journal = BL.journal_of(&base);
    // 头一回：底本不在 ⇒ 整份写底本（日志不在，不算压实）。
    let l0 = put(&own, &dir, None, "a", 1);
    assert!(base.exists() && !journal.exists());
    // 第二回：追加一行日志。
    let l1 = put(&own, &dir, Some(&l0), "b", 2);
    assert!(journal.exists());

    // 按戳没动再读 ⇒ 命中、不读。
    let before = (tally(&base), tally(&journal));
    let same = BL.load(&base, Some(&l1)).expect("读");
    assert_eq!(same.book, l1.book);
    let after = (tally(&base), tally(&journal));
    assert_eq!(after.0.stamp_hits - before.0.stamp_hits, 1, "{after:?}");
    assert_eq!(
        (after.0.reads, after.1.reads),
        (before.0.reads, before.1.reads),
        "命中还读了盘"
    );

    // 日志只变长（另一手追加了一行）⇒ 只读新加的那截。
    let l2 = put(&own, &dir, Some(&l1), "c", 3);
    let grown = std::fs::metadata(&journal).expect("日志").len() - l1.consumed;
    let before = tally(&journal);
    let got = BL.load(&base, Some(&l1)).expect("读");
    assert_eq!(got.book, l2.book);
    let after = tally(&journal);
    assert_eq!(
        (
            after.reads - before.reads,
            after.read_bytes - before.read_bytes
        ),
        (1, grown),
        "{after:?}"
    );

    // 日志在时整份换底本 ⇒ 压实一次。
    let before = tally(&base);
    let held = own.lock(&dir).expect("锁");
    let (now, _) = BL
        .replace(&own, &dir, &held, Book::clone(&l2.book))
        .expect("压实");
    assert!(!journal.exists());
    let after = tally(&base);
    assert_eq!(
        (
            after.compactions - before.compactions,
            after.writes - before.writes
        ),
        (1, 1),
        "{after:?}"
    );

    // 底本已逐字节是这一份 ⇒ 不重写、记一次跳过；日志不在 ⇒ 不算压实。
    let before = tally(&base);
    BL.replace(&own, &dir, &held, Book::clone(&now.book))
        .expect("再换");
    let after = tally(&base);
    assert_eq!(
        (
            after.same_skipped - before.same_skipped,
            after.writes - before.writes,
            after.compactions - before.compactions
        ),
        (1, 0, 0),
        "{after:?}"
    );
    drop(held);
    std::fs::remove_dir_all(&home).ok();
}
