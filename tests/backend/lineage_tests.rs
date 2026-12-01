//! 会话血缘（`lineage.rs`）的判据：中转那一处怎么认「谁起的谁」· 只记第一次 · 不写盘的那几种 · 清旧。

use super::*;

const T: &str = "0a1b2c3d4e5f6071";

fn o<'a>(token: &'a str, parent: Option<&'a str>) -> Option<Origin<'a>> {
    Some(Origin { token, parent })
}

/// 来处第一次被用 ⇒ 绑给发这一发的会话（它就是这条地址交给的那个），自己不记父；之后别的会话拿同一条地址来 ⇒ 父 ＝ 绑的那个。
#[test]
fn the_first_session_on_an_origin_owns_it_and_later_ones_are_its_children() {
    let mut b = Book::default();
    assert!(b.saw(o(T, None), "s-owner", "claude-code", 100));
    assert_eq!(
        b.parent_of("s-owner"),
        None,
        "地址交给的那个会话自己不是谁的孩子"
    );
    assert!(b.saw(o(T, None), "s-kid", "claude-code", 101));
    assert_eq!(b.parent_of("s-kid"), Some("s-owner"));
    assert_eq!(b.children_of("s-owner"), vec!["s-kid"]);
    assert!(b.children_of("s-kid").is_empty());
}

/// 子会话按记下的先后排（不按编号）：后起的在后。
#[test]
fn children_come_in_the_order_they_were_first_seen() {
    let mut b = Book::default();
    assert!(b.saw(o(T, None), "s-owner", "claude-code", 100));
    assert!(b.saw(o(T, None), "s-z", "claude-code", 101));
    assert!(b.saw(o(T, None), "s-a", "claude-code", 102));
    assert_eq!(b.children_of("s-owner"), vec!["s-z", "s-a"]);
}

/// 同一个会话再发（subagent 带的也是父会话的编号，同一格）⇒ 不改、不写盘。
#[test]
fn the_owner_sending_again_changes_nothing() {
    let mut b = Book::default();
    b.saw(o(T, None), "s-owner", "claude-code", 100);
    let before = b.clone();
    assert!(!b.saw(o(T, None), "s-owner", "claude-code", 102));
    assert_eq!(b, before);
}

/// 地址里带了父（`ccm` 在一个会话的 shell 里起的）⇒ 绑来处的那个会话的父 ＝ 它。
#[test]
fn a_parent_in_the_address_is_recorded_for_the_owner() {
    let mut b = Book::default();
    assert!(b.saw(o(T, Some("s-p")), "s-new", "claude-code", 100));
    assert_eq!(b.parent_of("s-new"), Some("s-p"));
    assert_eq!(
        b.parents.get("s-new").map(|p| p.agent.as_str()),
        Some("claude-code")
    );
}

/// 父只记第一次：之后换一条地址（续接时 `ccm` 新铸的来处）再来，父不改。
#[test]
fn a_parent_is_recorded_once_and_never_rewritten() {
    let mut b = Book::default();
    b.saw(o(T, Some("s-p")), "s-new", "claude-code", 100);
    assert!(b.saw(
        o("ffff000011112222", Some("s-q")),
        "s-new",
        "claude-code",
        200
    ));
    assert_eq!(b.parent_of("s-new"), Some("s-p"), "父被改写了");
}

/// 自己当自己的父 · 没有会话头 · 没有来处 ⇒ 不记、不写盘。
#[test]
fn self_parent_no_sid_and_no_origin_record_nothing() {
    let mut b = Book::default();
    assert!(
        b.saw(o(T, Some("s-x")), "s-x", "claude-code", 100),
        "来处照绑"
    );
    assert_eq!(b.parent_of("s-x"), None, "自己当自己的父");
    let mut c = Book::default();
    assert!(!c.saw(o(T, None), "", "claude-code", 100));
    assert!(!c.saw(None, "s-a", "claude-code", 100));
    assert_eq!(c, Book::default());
}

/// 每天头一次被用到刷新时刻（写一次盘），同一天不写；90 天没被用到的整条清掉。
#[test]
fn entries_are_refreshed_daily_and_dropped_after_thirty_days() {
    let mut b = Book::default();
    b.saw(o(T, None), "s-owner", "claude-code", 0);
    b.saw(o(T, None), "s-kid", "claude-code", 0);
    assert!(!b.saw(o(T, None), "s-kid", "claude-code", SEEN_REFRESH - 1));
    assert!(
        b.saw(o(T, None), "s-kid", "claude-code", SEEN_REFRESH),
        "隔一天第一发该刷新"
    );
    // 差一秒满 30 天：另一条地址绑新来处那一下不清。
    let almost = SEEN_REFRESH + 30 * 86_400 - 1;
    b.saw(o("eeee000011112222", None), "s-mid", "claude-code", almost);
    assert_eq!(b.parent_of("s-kid"), Some("s-owner"), "没满 30 天就清了");
    // 满 30 天没被用到 ⇒ 绑新来处那一下顺手清掉。
    let late = SEEN_REFRESH + 30 * 86_400;
    b.saw(o("ffff000011112222", None), "s-late", "claude-code", late);
    assert_eq!(b.parent_of("s-kid"), None, "30 天没被用到的父子没清");
    assert!(
        b.saw(o(T, None), "s-again", "claude-code", late),
        "来处没清：又能绑"
    );
    assert_eq!(
        b.parent_of("s-again"),
        None,
        "清掉的来处被当成新的：绑给它自己"
    );
}

/// 盘上那一份：写 → 读回同样的；读不懂的那一份不覆盖。
#[test]
fn the_store_round_trips_and_does_not_overwrite_an_unreadable_file() {
    let dir = std::env::temp_dir().join(format!("ccm-lineage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录：写落在它底下的 `lineage.json`。
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    store.saw(&own, o(T, Some("s-p")), "s-new", "claude-code", 100);
    let again = LineageStore::at(Some(path.clone()));
    assert_eq!(again.current().0.parent_of("s-new"), Some("s-p"));
    std::fs::write(&path, b"{not json").unwrap();
    let broken = LineageStore::at(Some(path.clone()));
    broken.saw(&own, o("ffff000011112222", None), "s-b", "claude-code", 100);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"{not json",
        "读不懂的被覆盖了"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 盘上那一份没有 `version`（换上表之前写的）⇒ 读成第 1 版；有新事实那一下压实成第 2 版（原文照字节留 `.v1`、不记日志行）。
/// 比声明新的那一份 ⇒ 读不懂、不覆盖。
#[test]
fn a_file_without_version_reads_as_format_1_and_is_compacted_into_format_2() {
    let dir = std::env::temp_dir().join(format!("ccm-lineage-v-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(FILE_NAME);
    let v0 =
        br#"{"origins":{},"parents":{"s-old":{"parent":"s-p","agent":"claude-code","at":100}}}"#;
    std::fs::write(&path, v0).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    assert_eq!(
        store.current().0.parent_of("s-old"),
        Some("s-p"),
        "没有版本那一份没读成第 1 版"
    );
    store.saw(&own, o(T, Some("s-q")), "s-new", "claude-code", 200);
    let back: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        back["version"],
        serde_json::json!(2),
        "旧版底本上的新事实没压实成第 2 版"
    );
    assert_eq!(back["parents"]["s-old"]["parent"], "s-p");
    assert_eq!(back["parents"]["s-new"]["parent"], "s-q");
    assert!(!LEDGER.journal_of(&path).exists(), "旧版底本上记了日志行");
    assert_eq!(
        std::fs::read(dir.join(format!("{FILE_NAME}.v1"))).unwrap(),
        v0,
        "原文没照字节留 .v1"
    );
    let newer = br#"{"version":3,"origins":{},"parents":{}}"#;
    std::fs::write(&path, newer).unwrap();
    LineageStore::at(Some(path.clone())).saw(
        &own,
        o("ffff000011112222", None),
        "s-b",
        "claude-code",
        300,
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        newer,
        "比声明新的那一份被盖了"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 盘上那一份读不懂时：中转一发接一发进来，只在第一次（印记变之前）说一行，之后不再拿锁读盘、不再报。
/// 印记变了（人把文件挪走 / 改好）⇒ 照常记、照常写。
#[test]
fn an_unreadable_file_is_reported_once_and_not_retried_on_every_request() {
    let dir = std::env::temp_dir().join(format!("ccm-lineage-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(FILE_NAME);
    std::fs::write(&path, b"{not json").unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    let said = test_meters::heard(|| {
        for n in 0..3 {
            relay_saw(
                &store,
                &own,
                o(T, None),
                &format!("s-{n}"),
                "claude-code",
                100,
            );
        }
    });
    let lineage: Vec<&String> = said.iter().filter(|l| l.contains("[lineage]")).collect();
    assert_eq!(
        lineage.len(),
        1,
        "读不懂的那一份每发都报一行（每发都拿锁读盘）：{lineage:?}"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"{not json",
        "读不懂的被覆盖了"
    );
    // 非空对照：印记变了之后照常记下、写回（不是从此不写）。
    std::fs::remove_file(&path).unwrap();
    relay_saw(&store, &own, o(T, None), "s-fixed", "claude-code", 200);
    assert!(
        std::fs::read(&path).is_ok(),
        "印记变了之后没写回：读不懂那一态没随印记清掉"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
fn node_of(p: &std::path::Path) -> u64 {
    std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).expect("meta"))
}
#[cfg(not(unix))]
fn node_of(p: &std::path::Path) -> Vec<u8> {
    std::fs::read(p).expect("read")
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ccm-lineage-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn len_of(p: &std::path::Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// 写的量：同一份事实重复来一个字节不写；N 次新事实只往日志加 N 行、底本不换；`read_at` 读得到还在日志里的事实；
/// 日志重放出来的与直接改内存那一份相同。
#[test]
fn repeated_facts_write_nothing_and_each_new_fact_appends_one_line() {
    let dir = scratch("w");
    let path = dir.join(FILE_NAME);
    let journal = LEDGER.journal_of(&path);
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    let mut mem = Book::default();
    let mut see = |sid: &str, at: u64| {
        mem.saw(o(T, None), sid, "claude-code", at);
        relay_saw(&store, &own, o(T, None), sid, "claude-code", at);
    };
    see("s-owner", 100);
    let node = node_of(&path);
    let base = std::fs::read(&path).unwrap();
    for n in 0..5 {
        see("s-owner", 101 + n);
    }
    assert!(!journal.exists(), "同一份事实重复来写了日志");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        base,
        "同一份事实重复来动了底本"
    );
    for n in 0..4u64 {
        see(&format!("s-kid{n}"), 200 + n);
        see(&format!("s-kid{n}"), 300 + n);
    }
    let lines = std::fs::read_to_string(&journal).unwrap();
    assert_eq!(lines.lines().count(), 4, "4 次新事实不是 4 行：{lines}");
    assert_eq!(node_of(&path), node, "有新事实时底本被整份换了");
    let crate::common::own_state::Read::Present(back) = read_at(&path) else {
        panic!("read_at 没读出");
    };
    assert_eq!(
        back.parent_of("s-kid3"),
        Some("s-owner"),
        "read_at 读不到日志里的事实"
    );
    assert_eq!(back, mem, "日志重放出来的与直接改内存那一份不同");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 一次变动写的字节有上界、与底本多长无关：底本小（几条）· 大（两万条来处）两种各做同样 N 次新事实，
/// 每次写的就是日志那一行、两种逐次相同（底本一次没重写）。
#[test]
fn bytes_written_per_fact_do_not_grow_with_the_base() {
    let run = |tag: &str, filler: usize| -> Vec<u64> {
        let dir = scratch(tag);
        let path = dir.join(FILE_NAME);
        let journal = LEDGER.journal_of(&path);
        let mut seed = Book::default();
        for i in 0..filler {
            seed.origins.insert(
                format!("{i:016x}"),
                Bound {
                    sid: format!("s-fill-{i:08}"),
                    at: 1_000,
                },
            );
        }
        let own = crate::platform::fs::Own::issue_data_at(&dir);
        let (d, held) = locked_dir(&own).unwrap();
        LEDGER.replace(&own, &d, &held, seed).unwrap();
        drop(held);
        let base = std::fs::read(&path).unwrap();
        let store = LineageStore::at(Some(path.clone()));
        relay_saw(&store, &own, o(T, None), "s-owner", "claude-code", 2_000);
        let mut wrote = vec![];
        for n in 0..20u64 {
            let before = len_of(&path) + len_of(&journal);
            relay_saw(
                &store,
                &own,
                o(T, None),
                &format!("s-kid{n:04}"),
                "claude-code",
                2_001 + n,
            );
            wrote.push(len_of(&path) + len_of(&journal) - before);
        }
        assert_eq!(std::fs::read(&path).unwrap(), base, "{tag}：底本被重写了");
        let _ = std::fs::remove_dir_all(&dir);
        wrote
    };
    let small = run("bytes-s", 3);
    let big = run("bytes-b", 20_000);
    assert!(
        small.iter().all(|n| *n > 0 && *n < 512),
        "一次新事实写的不是一行：{small:?}"
    );
    assert_eq!(small, big, "底本大了一次写的就多了");
}

/// 旧版后端（只认底本、声明第 1 版）碰上新版写的底本 ＋ 日志：读 ⇒ 读不懂；整份写 ⇒ 拒、一个字节不动；新版读回日志里的事实一条不少。
#[test]
fn an_old_backend_cannot_rewrite_the_base_and_lose_journalled_facts() {
    use relay_route_core::{Decl, Owner, State};
    const OLD: Decl<State> = Decl::<State>::json(
        relay_route_core::LINEAGE_REL,
        Owner::Session,
        1,
        1,
        cap_core::Cap {
            bytes: 16 << 20,
            over: cap_core::Over::Reject,
        },
    );
    let old: crate::common::own_state::Doc<Book> = crate::common::own_state::Doc::of(&OLD);
    let dir = scratch("old");
    let path = dir.join(FILE_NAME);
    let journal = LEDGER.journal_of(&path);
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    relay_saw(&store, &own, o(T, None), "s-owner", "claude-code", 100);
    relay_saw(&store, &own, o(T, None), "s-kid", "claude-code", 101);
    assert!(len_of(&journal) > 0, "新事实没进日志");
    let (base, lines) = (
        std::fs::read(&path).unwrap(),
        std::fs::read(&journal).unwrap(),
    );
    // 旧版后端读到的：读不懂（不当没有、不拿来整份写回）。
    assert!(
        matches!(
            old.read(&path),
            crate::common::own_state::Read::Unreadable(_)
        ),
        "旧版后端读得懂新版底本：会照它整份写回、丢日志里的事实"
    );
    // 旧版后端照它那一份整份写：拒。
    let (d, held) = locked_dir(&own).unwrap();
    let mut stale = Book::default();
    stale.saw(o(T, None), "s-owner", "claude-code", 100);
    assert!(
        old.write(&own, &d, &held, &stale).is_err(),
        "旧版后端盖了新版底本"
    );
    drop(held);
    assert_eq!(std::fs::read(&path).unwrap(), base, "底本被动了");
    assert_eq!(std::fs::read(&journal).unwrap(), lines, "日志被动了");
    let crate::common::own_state::Read::Present(back) = read_at(&path) else {
        panic!("新版读不回");
    };
    assert_eq!(back.parent_of("s-kid"), Some("s-owner"), "日志里的事实丢了");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 常驻起来时写回：第 1 版底本 ⇒ 写成第 2 版、原文照字节留 `.v1`、事实一条不少；再起一次不写。
#[test]
fn a_format_1_base_is_written_back_once_on_start() {
    let dir = scratch("up");
    let path = dir.join(FILE_NAME);
    let v1 = br#"{"version":1,"origins":{},"parents":{"s-old":{"parent":"s-p","agent":"claude-code","at":100}}}"#;
    std::fs::write(&path, v1).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    assert!(upgrade_on_start(&own).unwrap(), "第 1 版没写回");
    let back: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back["version"], serde_json::json!(2), "写回的不是第 2 版");
    assert_eq!(back["parents"]["s-old"]["parent"], "s-p", "写回丢了事实");
    assert_eq!(
        std::fs::read(dir.join(format!("{FILE_NAME}.v1"))).unwrap(),
        v1,
        "原文没照字节留 .v1"
    );
    let node = node_of(&path);
    assert!(!upgrade_on_start(&own).unwrap(), "已是这一版又写了一次");
    assert_eq!(node_of(&path), node);
    std::fs::remove_file(&path).unwrap();
    assert!(!upgrade_on_start(&own).unwrap(), "没有那一份也写了");
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// 读者那一口（`read_cached`）：盘上没动 ⇒ 问第二回不读盘；日志加了一行 ⇒ 读回新的那一份；没有底本 ⇒ 不在。
#[test]
fn the_cached_reader_does_not_touch_the_disk_while_nothing_moved() {
    let dir = scratch("cached");
    let path = dir.join(FILE_NAME);
    assert!(
        matches!(read_cached(&path), Read::Absent),
        "没有底本读成了在"
    );
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    relay_saw(&store, &own, o(T, None), "s-owner", "claude-code", 100);
    let Read::Present(first) = read_cached(&path) else {
        panic!("读不出");
    };
    assert_eq!(
        first.origins.get(T).map(|b| b.sid.as_str()),
        Some("s-owner")
    );
    let n = disk_loads();
    for _ in 0..5 {
        assert!(matches!(read_cached(&path), Read::Present(b) if b == first));
    }
    assert_eq!(disk_loads(), n, "盘上没动也去读了盘");
    relay_saw(&store, &own, o(T, None), "s-kid", "claude-code", 101);
    let Read::Present(after) = read_cached(&path) else {
        panic!("读不出");
    };
    assert_eq!(
        after.parent_of("s-kid"),
        Some("s-owner"),
        "日志加的那一行没读回"
    );
    assert_eq!(disk_loads(), n + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 不看版本的更早的后端（≤ 5.0）把第 2 版读成自己那一份、整份写回不带版本的：日志行指纹对不上。
/// 起来时写回 ⇒ 那几行里底本没有的来处 · 父补回，底本里已有的不改；事实一条不少。
#[test]
fn facts_journalled_before_an_unversioned_rewrite_are_filled_back_on_start() {
    let dir = scratch("unver");
    let path = dir.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    relay_saw(&store, &own, o(T, None), "s-owner", "claude-code", 100);
    relay_saw(&store, &own, o(T, None), "s-kid", "claude-code", 101);
    assert!(len_of(&LEDGER.journal_of(&path)) > 0, "新事实没进日志");
    // 旧后端读的只有底本（没有 s-kid），又自己记了一条，整份写回、不带版本。
    let mut old = Book::default();
    old.saw(o(T, None), "s-owner", "claude-code", 100);
    old.saw(
        o("ffff000011112222", Some("s-p")),
        "s-old",
        "claude-code",
        102,
    );
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(upgrade_on_start(&own).unwrap(), "不带版本的那一份没写回");
    let crate::common::own_state::Read::Present(back) = read_at(&path) else {
        panic!("读不回");
    };
    assert_eq!(back.parent_of("s-kid"), Some("s-owner"), "日志里的事实丢了");
    assert_eq!(back.parent_of("s-old"), Some("s-p"), "旧后端记的丢了");
    assert!(!LEDGER.journal_of(&path).exists(), "写回之后日志还在");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 不看版本的旧后端整份写回之后、起来时写回之前，中转先写了一发：底本是旧版 ⇒ 这一发当场压实。
/// 散行里底本没有的来处 · 父照样补回，底本里已有的（来处已绑给别的会话 · 会话已有别的父）不改；
/// 这一发的新事实也在、日志不在；之后起来时写回不再写。
#[test]
fn a_relay_write_before_the_start_write_back_keeps_the_stray_facts() {
    const U: &str = "1111222233334444";
    let dir = scratch("unver-relay");
    let path = dir.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&dir);
    let store = LineageStore::at(Some(path.clone()));
    relay_saw(&store, &own, o(T, None), "s-owner", "claude-code", 100);
    relay_saw(&store, &own, o(T, None), "s-kid", "claude-code", 101);
    relay_saw(&store, &own, o(T, None), "s-kid2", "claude-code", 101);
    relay_saw(&store, &own, o(U, None), "s-u", "claude-code", 101);
    assert!(len_of(&LEDGER.journal_of(&path)) > 0, "新事实没进日志");
    // 旧后端那一份：没有 s-kid；`U` 已绑给另一条会话、s-kid2 已有别的父（散行里的不改它们）。
    let mut old = Book::default();
    old.saw(o(T, None), "s-owner", "claude-code", 100);
    old.saw(o(U, None), "s-x", "claude-code", 100);
    old.saw(
        o("aaaa000011112222", Some("s-z")),
        "s-kid2",
        "claude-code",
        100,
    );
    old.saw(
        o("ffff000011112222", Some("s-p")),
        "s-old",
        "claude-code",
        102,
    );
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    relay_saw(
        &store,
        &own,
        o("eeee000011112222", Some("s-q")),
        "s-new",
        "claude-code",
        103,
    );
    assert!(
        !LEDGER.journal_of(&path).exists(),
        "旧版底本上的这一发没压实"
    );
    let crate::common::own_state::Read::Present(back) = read_at(&path) else {
        panic!("读不回");
    };
    assert_eq!(back.parent_of("s-kid"), Some("s-owner"), "散行里的事实丢了");
    assert_eq!(back.parent_of("s-old"), Some("s-p"), "旧后端记的丢了");
    assert_eq!(back.parent_of("s-new"), Some("s-q"), "这一发的新事实丢了");
    assert_eq!(
        back.parent_of("s-kid2"),
        Some("s-z"),
        "底本里已有的父被散行改了"
    );
    assert_eq!(
        back.origins.get(U).map(|b| b.sid.as_str()),
        Some("s-x"),
        "底本里已绑的来处被散行改了"
    );
    assert!(!upgrade_on_start(&own).unwrap(), "已是这一版又写回了");
    let _ = std::fs::remove_dir_all(&dir);
}
