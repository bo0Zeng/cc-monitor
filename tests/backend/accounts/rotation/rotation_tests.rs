//! `rotation.json` 的存取（底本 ＋ 追加日志）：读不懂（连比这一版新的）不覆盖、写一律拒 · 第一版 · 第二版当没有 · 新会话 · 清旧会话。临时家目录，不碰真文件。

use super::*;
use crate::accounts::rotation::rules::book;
use serde_json::{json, Value};

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ccm-rotstore-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("mkdir");
        Self(root)
    }
    fn own(&self) -> Own {
        Own::issue_data_at(&self.0)
    }
    fn file(&self) -> PathBuf {
        self.0.join(FILE_NAME)
    }
    fn store(&self) -> RotationStore {
        RotationStore::at(Some(self.file()))
    }
}

/// 盘上那一份（底本 ＋ 追加日志；不叠本进程内存里还没落的看见时刻）。
fn on_disk(home: &Home) -> Book {
    Book::clone(load(&home.file(), None).expect("读得懂").book())
}

/// ★ 读不懂的那一份：写不覆盖；读的一侧照上一份读懂的（没有过 ⇒ 新的那一份）接着用、说得出为什么。
#[test]
fn an_unreadable_book_is_never_overwritten() {
    let home = Home::new("unread");
    std::fs::write(home.file(), "{not json").expect("w");
    let store = home.store();
    assert!(face_change(&store, &home.own(), |b| b.saw(
        "s",
        "claude-code",
        "a",
        true,
        1
    ))
    .is_err());
    assert_eq!(
        std::fs::read_to_string(home.file()).expect("r"),
        "{not json"
    );
    assert!(store.now().sessions.is_empty());
    assert!(store.unreadable().is_some());
    let mut v = json!({"version": 7, "sessions": {}, "extra": 1});
    std::fs::write(home.file(), v.to_string()).expect("w");
    assert!(
        matches!(read_at(&home.file()), Disk::Unreadable(_)),
        "多一格该读不懂"
    );
    v.as_object_mut().expect("obj").remove("extra");
    std::fs::write(home.file(), v.to_string()).expect("w");
    assert!(matches!(read_at(&home.file()), Disk::Now));
}

/// ★ 比这一版新的：读不懂、写一律拒、盘上字节不变。
#[test]
fn a_newer_book_is_unreadable_and_left_as_is() {
    let home = Home::new("newer");
    let v = json!({"version": 8, "sessions": {}});
    std::fs::write(home.file(), v.to_string()).expect("w");
    assert!(matches!(read_at(&home.file()), Disk::Unreadable(_)));
    let store = home.store();
    assert!(store.unreadable().is_some());
    assert!(face_change(&store, &home.own(), |b| b.saw(
        "s",
        "claude-code",
        "a",
        true,
        1
    ))
    .is_err());
    assert_eq!(
        std::fs::read_to_string(home.file()).expect("r"),
        v.to_string()
    );
}

/// ★ 第一版（没有 `version`）· 第二版 · 第三版比下限老：不升级、不当没有 ⇒ 读不懂（那一句说格式太老：盘上第几版 · 此后端认的那一段），
/// 写一律拒，原文逐字节不动、旁边不多 `.v<N>`。
#[test]
fn an_old_book_is_unreadable_and_never_overwritten() {
    for (v, n) in [
        (json!({"rules": {}, "sessions": {}}), 1),
        (json!({"version": 2, "configs": {}, "sessions": {}}), 2),
        // 第三版：每个会话各带一份副本、拖过顺序、换过号 ⇒ 读进来那几格都是空的。
        (
            json!({"version": 3, "sessions": {"s-old": {
                "agent": "claude-code", "start": "a", "current": "b", "since": 1, "seen": 1,
                "uses": {"id": "mine", "rev": "h:1", "code": "fn decide(ctx) {}", "settings": {}},
                "temp": ["b"],
                "log": [{"at": 1, "from": "a", "to": "b", "cause": {"k": "useNow"}}]
            }}}),
            3,
        ),
    ] {
        let home = Home::new(&format!("old{n}"));
        std::fs::write(home.file(), v.to_string()).expect("w");
        let said = copy_text(
            "beRotation.read.older",
            &[
                ("path", &home.file().display().to_string()),
                ("theirs", &n.to_string()),
                ("mine", "4–7"),
            ],
        );
        assert!(matches!(read_at(&home.file()), Disk::Unreadable(e) if e.said == said));
        let store = home.store();
        assert!(store.now().sessions.is_empty());
        assert_eq!(store.unreadable().map(|e| e.said), Some(said));
        assert!(
            face_change(&store, &home.own(), |b| b.saw(
                "s",
                "claude-code",
                "a",
                true,
                1
            ))
            .is_err(),
            "写拒"
        );
        assert_eq!(
            std::fs::read_to_string(home.file()).expect("r"),
            v.to_string(),
            "原文不动"
        );
        assert!(!home.0.join(format!("{FILE_NAME}.v{n}")).exists());
        assert!(
            !upgrade_on_start(&home.own()).expect("起来那一下"),
            "起来也不写"
        );
    }
}

/// ★ 第四版：读照升级步读成这一版、读不变成写；常驻起来那一下写回成这一版一次、原文照字节留成 `.v4`；再起来不再写。
#[test]
fn a_v4_book_is_written_back_once_on_start_and_kept_as_v4() {
    let home = Home::new("v4");
    let raw = json!({"version": 4, "sessions": {"s": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1}}, "forNew": ""}).to_string();
    std::fs::write(home.file(), &raw).expect("w");
    let store = home.store();
    assert!(store.now().sessions.contains_key("s"), "照升级步读得懂");
    assert_eq!(
        std::fs::read_to_string(home.file()).expect("r"),
        raw,
        "读不该变成写"
    );
    assert!(upgrade_on_start(&home.own()).expect("写回"), "第四版该写回");
    let now: Value =
        serde_json::from_str(&std::fs::read_to_string(home.file()).expect("r")).expect("json");
    assert_eq!(now["version"], 7);
    assert!(now.get("forNew").is_none(), "{now:#}");
    let kept = home.0.join(format!("{FILE_NAME}.v4"));
    assert_eq!(std::fs::read_to_string(kept).expect("留了 .v4"), raw);
    let after = std::fs::read_to_string(home.file()).expect("r");
    assert!(
        !upgrade_on_start(&home.own()).expect("再起来"),
        "已是这一版不再写"
    );
    assert_eq!(std::fs::read_to_string(home.file()).expect("r"), after);
}

/// ★ 起来那一下：没有账本 · 读不懂 · 比下限老 ⇒ 不写（读不懂的不覆盖，太老的照旧当没有）。
#[test]
fn nothing_but_a_readable_older_book_is_written_on_start() {
    for (tag, body) in [
        ("none", None),
        ("bad", Some("{not json".to_string())),
        (
            "v3",
            Some(json!({"version": 3, "sessions": {}}).to_string()),
        ),
    ] {
        let home = Home::new(&format!("start-{tag}"));
        if let Some(b) = &body {
            std::fs::write(home.file(), b).expect("w");
        }
        assert!(!upgrade_on_start(&home.own()).expect(tag), "{tag}");
        assert_eq!(std::fs::read_to_string(home.file()).ok(), body, "{tag}");
    }
}

/// 换了开它的号 ⇒ 在用的号回到它、拖出来的顺序 · memo 清掉；没拖 · 没换过号、七天没见的清掉。
#[test]
fn new_sessions_are_kept_and_stale_ones_are_dropped() {
    let mut b = Book::default();
    assert!(b.saw("s1", "claude-code", "a", true, 100));
    b.sessions.get_mut("s1").expect("s1").temp = vec!["b".into()];
    b.sessions.get_mut("s1").expect("s1").current = "b".into();
    assert!(b.saw("s1", "claude-code", "c", true, 200));
    let s = &b.sessions["s1"];
    assert_eq!((s.current.as_str(), s.temp.len()), ("c", 0));
    assert!(
        !b.saw("s1", "claude-code", "c", true, 300),
        "同一天再看见不该改"
    );
    b.saw("s2", "claude-code", "a", true, 300);
    let later = 300 + book::DROP_AFTER + 1;
    b.saw("s3", "claude-code", "a", true, later);
    assert!(!b.sessions.contains_key("s1") && !b.sessions.contains_key("s2"));
    assert!(b.sessions.contains_key("s3"));
}

// ── 写盘量：只写改到的那一条 ──────────────────────────────────────────────────

/// 盘上两份（底本 · 日志）上回量到的样子：每写一次比一比，算这一次写了多少字节（换了一份新文件 ⇒ 整份；同一份变长 ⇒ 多出来的那一截）。
struct Meter {
    files: [PathBuf; 2],
    seen: [Option<crate::platform::fs::Stamp>; 2],
    written: u64,
}

impl Meter {
    fn new(home: &Home) -> Self {
        let files = [home.file(), home.0.join(JOURNAL_NAME)];
        let seen = [Ro::stamp(&files[0]), Ro::stamp(&files[1])];
        Meter {
            files,
            seen,
            written: 0,
        }
    }

    fn tick(&mut self) {
        for i in 0..2 {
            let now = Ro::stamp(&self.files[i]);
            if now != self.seen[i] {
                let len = now.map_or(0, |s| s.1);
                self.written += match (self.seen[i], now) {
                    (Some(was), Some(is)) if was.2 == is.2 && is.1 >= was.1 => is.1 - was.1,
                    _ => len,
                };
            }
            self.seen[i] = now;
        }
    }
}

/// 照真账本的形造一份：`n` 条会话，各带一条换号记录。
fn big_book(n: usize) -> Book {
    let mut b = Book::default();
    for i in 0..n {
        let sid = format!("{i:08}-e7f5-4f9d-a6d2-db7d960a1b91");
        b.saw(&sid, "claude-code", "con", true, 1_000);
        b.sessions
            .get_mut(&sid)
            .expect("记下了")
            .push_log(book::Log {
                at: 1_000,
                from: "con".into(),
                to: "y".into(),
                cause: book::Cause::Order,
                why: Some(r#"{"code":"gain","save":3.5,"bar":1.2}"#.into()),
                saw: None,
            });
    }
    b
}

/// ★ 3000 条会话的账本上逐条刷看见时刻 · 记新会话 · 换号各 300 次：盘上写的总字节 ≤ 改动那几条字节的 3 倍 ＋ 一份底本。
#[test]
fn each_change_writes_only_what_changed() {
    let home = Home::new("meter");
    let store = home.store();
    let own = home.own();
    let seed = big_book(3000);
    face_change(&store, &own, |b| *b = seed.clone()).expect("铺底");
    let base = std::fs::metadata(home.file()).expect("底本").len();
    let mut m = Meter::new(&home);
    let mut changed = 0u64;
    let sids: Vec<String> = seed.sessions.keys().cloned().collect();
    let later = 1_000 + book::SEEN_REFRESH;
    for (i, sid) in sids.iter().take(300).enumerate() {
        // 看见时刻：隔满一天再看见。
        face_change(&store, &own, |b| {
            b.saw(sid, "claude-code", "con", true, later + i as u64)
        })
        .expect("看见");
        m.tick();
        changed += serde_json::to_vec(&store.now().sessions[sid])
            .expect("一条")
            .len() as u64;
        // 新会话。
        let new = format!("new-{i}");
        face_change(&store, &own, |b| {
            b.saw(&new, "claude-code", "con", true, later + i as u64)
        })
        .expect("新会话");
        m.tick();
        changed += serde_json::to_vec(&store.now().sessions[&new])
            .expect("一条")
            .len() as u64;
        // 换号：在用的号换掉、记一条。
        let other = &sids[300 + i];
        face_change(&store, &own, |b| {
            let s = b.sessions.get_mut(other).expect("在");
            s.current = "b".into();
            s.push_log(book::Log {
                at: later,
                from: "y".into(),
                to: "b".into(),
                cause: book::Cause::Order,
                why: None,
                saw: None,
            });
        })
        .expect("换号");
        m.tick();
        changed += serde_json::to_vec(&store.now().sessions[other])
            .expect("一条")
            .len() as u64;
    }
    let cap = 3 * changed + base;
    println!(
        "写盘量：900 次改动写了 {} 字节（改动 {changed} · 底本 {base} · 上限 {cap}）",
        m.written
    );
    assert!(
        m.written <= cap,
        "900 次改动写了 {} 字节，上限 {cap}（改动 {changed} · 底本 {base}）",
        m.written
    );
    // 换一个句柄从盘上读：跟逐条改出来的一样。
    assert_eq!(home.store().now(), store.now());
}

/// ★ 只动叫醒的那一判（memo 没变）⇒ 一个字节不写；memo 变了 ⇒ 写。
#[test]
fn a_judgement_that_only_moves_the_wake_writes_nothing() {
    use crate::accounts::rotation::rules::book::PoolId;
    use crate::accounts::rotation::rules::decide::Decision;
    let home = Home::new("wake");
    let store = home.store();
    let own = home.own();
    let pool = PoolId::Machine("claude-code".into());
    let d = |memo: Value, wake: u64| Decision {
        seats: Vec::new(),
        note: Default::default(),
        tn: Some(wake),
        wake_when: Vec::new(),
        memo: Some(memo),
        strategy_error: None,
        warm: Vec::new(),
        guest: Vec::new(),
    };
    relay_change(&store, &own, |b| {
        b.saw("s", "claude-code", "a", true, 100);
        crate::accounts::rotation::schedule::note(b, &pool, &d(json!({"n": 1}), 200))
    })
    .expect("头一判");
    let mut m = Meter::new(&home);
    for t in 0..20u64 {
        relay_change(&store, &own, |b| {
            crate::accounts::rotation::schedule::note(b, &pool, &d(json!({"n": 1}), 300 + t))
        })
        .expect("一判");
        m.tick();
    }
    assert_eq!(m.written, 0, "只挪了叫醒，不该写");
    relay_change(&store, &own, |b| {
        crate::accounts::rotation::schedule::note(b, &pool, &d(json!({"n": 2}), 999))
    })
    .expect("memo 变了");
    m.tick();
    assert!(m.written > 0, "memo 变了该写");
    assert_eq!(
        home.store().now().pools["claude-code"].memo,
        Some(json!({"n": 2}))
    );
}

/// ★ 压实前后读的那一份一样；两个句柄交替写、各自读 ⇒ 跟逐条改出来的一样。
#[test]
fn compaction_and_two_writers_read_the_same_book() {
    let home = Home::new("compact");
    let own = home.own();
    let (a, b) = (home.store(), home.store());
    let mut want = Book::default();
    let mut base0 = None;
    for i in 0..2000u64 {
        let w = if i % 2 == 0 { &a } else { &b };
        let sid = format!("s{}", i % 300);
        face_change(w, &own, |bk| {
            bk.saw(&sid, "claude-code", "a", true, 100 + i * book::SEEN_REFRESH)
        })
        .expect("写");
        want.saw(&sid, "claude-code", "a", true, 100 + i * book::SEEN_REFRESH);
        base0 = base0.or(Ro::stamp(&home.file()));
        if i % 97 == 0 {
            assert_eq!(a.now(), want, "第 {i} 次之后 a 读到的");
        }
    }
    assert_ne!(
        Ro::stamp(&home.file()),
        base0,
        "日志该压实过（2000 次改动远超门槛）"
    );
    assert_eq!(home.store().now(), want);
    flush_touches(&own).expect("落下攒着的看见");
    assert_eq!(on_disk(&home), want, "盘上那一份（不叠内存里的看见）");
    assert_eq!(b.now(), a.now());
}

/// 日志头一回建出来就只给本人（两个平台都照凭据那一口判：unix 0600 · Windows 只给本人的 DACL）。
#[test]
fn the_journal_is_born_owner_only() {
    let home = Home::new("journal-perm");
    let own = home.own();
    let store = home.store();
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("底本");
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 100)).expect("一行");
    let journal = home.0.join(JOURNAL_NAME);
    assert!(journal.exists(), "第二次改动该进日志");
    assert_eq!(
        creds_core::perm::verdict_at(&journal),
        Some(creds_core::perm::Verdict::OwnerOnly)
    );
}

/// ★ 日志末尾写了一半的那一行不算；下一写压实（底本整份写、日志删掉），半行不跟着进来。
#[test]
fn a_half_written_last_line_does_not_count() {
    use std::io::Write as _;
    let home = Home::new("half");
    let own = home.own();
    let store = home.store();
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("底本");
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 100)).expect("一行");
    let journal = home.0.join(JOURNAL_NAME);
    assert!(journal.exists(), "第二次改动该进日志");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&journal)
        .expect("开");
    f.write_all(br#"{"gen":0,"changes":[{"session":{"sid":"half""#)
        .expect("写半行");
    drop(f);
    let fresh = home.store().now();
    assert!(fresh.sessions.contains_key("s2") && !fresh.sessions.contains_key("half"));
    face_change(&store, &own, |b| b.saw("s3", "claude-code", "a", true, 100)).expect("再写");
    assert!(!journal.exists(), "半行之后的一写该压实");
    let now = home.store().now();
    assert_eq!(
        now.sessions.keys().map(String::as_str).collect::<Vec<_>>(),
        ["s1", "s2", "s3"]
    );
}

/// ★ 日志里一整行读不懂 ⇒ 写一律拒、底本与日志字节不动；读的一侧说得出为什么。
#[test]
fn an_unreadable_journal_line_refuses_writes() {
    let home = Home::new("badline");
    let own = home.own();
    let store = home.store();
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("底本");
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 100)).expect("一行");
    let journal = home.0.join(JOURNAL_NAME);
    let mut raw = std::fs::read(&journal).expect("读");
    raw.extend_from_slice(b"{\"gen\":0,\"what\":1}\n");
    std::fs::write(&journal, &raw).expect("写坏一行");
    let base = std::fs::read(home.file()).expect("底本");
    let other = home.store();
    assert!(other.unreadable().is_some());
    assert!(face_change(&other, &own, |b| b.saw("s3", "claude-code", "a", true, 100)).is_err());
    assert_eq!(std::fs::read(&journal).expect("读"), raw);
    assert_eq!(std::fs::read(home.file()).expect("读"), base);
}

/// ★ 第五版：读照升级步读成这一版（池子的叫醒 · 上一判的时刻丢掉）、读不变成写；起来那一下写回一次、原文照字节留成 `.v5`。
#[test]
fn a_v5_book_is_written_back_once_on_start_and_kept_as_v5() {
    let home = Home::new("v5");
    let raw = json!({"version": 5,
        "pools": {"claude-code": {"memo": {"n": 1}, "wake": {"at": 900}, "last": 800}},
        "sessions": {"s": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1, "pool": "machine"}}})
    .to_string();
    std::fs::write(home.file(), &raw).expect("w");
    let store = home.store();
    assert_eq!(store.now().pools["claude-code"].memo, Some(json!({"n": 1})));
    assert_eq!(
        std::fs::read_to_string(home.file()).expect("r"),
        raw,
        "读不该变成写"
    );
    assert!(upgrade_on_start(&home.own()).expect("写回"));
    let now: Value =
        serde_json::from_str(&std::fs::read_to_string(home.file()).expect("r")).expect("json");
    assert_eq!(now["version"], 7);
    assert_eq!(
        now["pools"]["claude-code"],
        json!({"memo": {"n": 1}}),
        "{now:#}"
    );
    let kept = home.0.join(format!("{FILE_NAME}.v5"));
    assert_eq!(std::fs::read_to_string(kept).expect("留了 .v5"), raw);
    let after = std::fs::read_to_string(home.file()).expect("r");
    assert!(
        !upgrade_on_start(&home.own()).expect("再起来"),
        "已是这一版不再写"
    );
    assert_eq!(std::fs::read_to_string(home.file()).expect("r"), after);
}

/// ★ 一个句柄只读过日志的增量，跨过别的句柄的一次压实（底本换了 · 日志删了又重新长出来）⇒ 读到的跟盘上整份一样，不漏行、不重放旧行。
#[test]
fn a_cached_reader_follows_across_a_compaction() {
    let home = Home::new("cross");
    let own = home.own();
    let (writer, reader) = (home.store(), home.store());
    face_change(&writer, &own, |b| {
        b.saw("s0", "claude-code", "a", true, 100)
    })
    .expect("底本");
    let mut i = 0u64;
    let base0 = Ro::stamp(&home.file());
    while Ro::stamp(&home.file()) == base0 {
        i += 1;
        let sid = format!("s{}", i % 50);
        face_change(&writer, &own, |b| {
            b.saw(&sid, "claude-code", "a", true, 100 + i * book::SEEN_REFRESH)
        })
        .expect("写");
        if i % 7 == 0 {
            assert_eq!(reader.now(), writer.now(), "第 {i} 次之后");
        }
    }
    face_change(&writer, &own, |b| {
        b.saw("after", "claude-code", "a", true, 1)
    })
    .expect("压实之后再追加一行");
    assert!(home.0.join(JOURNAL_NAME).exists());
    assert_eq!(reader.now(), writer.now());
    assert_eq!(reader.now(), home.store().now());
}

/// ★ 已读过增量的句柄碰上日志里一行读不懂 ⇒ 写拒；把那一行删掉 ⇒ 读写都回来。
#[test]
fn a_bad_journal_line_refuses_until_it_is_gone() {
    let home = Home::new("recover");
    let own = home.own();
    let store = home.store();
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, 100)).expect("底本");
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 100)).expect("一行");
    let journal = home.0.join(JOURNAL_NAME);
    let good = std::fs::read(&journal).expect("读");
    let mut bad = good.clone();
    bad.extend_from_slice(b"{\"gen\":0,\"what\":1}\n");
    std::fs::write(&journal, &bad).expect("写坏一行");
    assert!(store.unreadable().is_some());
    assert!(face_change(&store, &own, |b| b.saw("s3", "claude-code", "a", true, 100)).is_err());
    std::fs::write(&journal, &good).expect("删掉坏行");
    assert!(store.unreadable().is_none());
    face_change(&store, &own, |b| b.saw("s3", "claude-code", "a", true, 100)).expect("回来了");
    assert_eq!(
        home.store()
            .now()
            .sessions
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["s1", "s2", "s3"]
    );
}

// ── 第六版底本 ＋ 第六版追加日志 ⇒ 第七版 ────────────────────────────────────

/// 一条第六版的会话（原文）。
fn v6_session(seen: u64) -> Value {
    json!({"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": seen, "pool": "machine"})
}

/// 一份第六版底本（第 3 代）与它旁边的第六版追加日志：同代两行（加 s2 · 池子 memo）、别代一行（s9，不认）。回底本原文。
fn v6_with_journal(home: &Home) -> String {
    let plan = json!({"id": "mine", "rev": "h:1", "code": "fn decide(ctx) {}", "settings": {}});
    let raw = json!({"version": 6, "plan": plan, "gen": 3,
        "sessions": {"s1": v6_session(1)}})
    .to_string();
    std::fs::write(home.file(), &raw).expect("底本");
    let lines = [
        json!({"gen": 3, "changes": [{"session": {"sid": "s2", "is": v6_session(2)}}]}),
        json!({"gen": 2, "changes": [{"session": {"sid": "s9", "is": v6_session(9)}}]}),
        json!({"gen": 3, "changes": [{"pools": {"claude-code": {"memo": {"n": 5}}}}]}),
    ];
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(home.0.join(JOURNAL_NAME), body).expect("日志");
    raw
}

/// ★ 第六版底本旁边有第六版的追加日志：读成的是同一代的行依次改上去再升级的那一份（别代的不认）、读不变成写；
/// 起来那一下写回成这一版一次（原文留 `.v6`、旧日志删掉），再起来不写。
#[test]
fn a_v6_book_with_its_journal_reads_and_is_written_back_once() {
    let home = Home::new("v6j");
    let raw = v6_with_journal(&home);
    let journal = home.0.join(JOURNAL_NAME);
    let jraw = std::fs::read(&journal).expect("日志");
    let store = home.store();
    assert!(store.unreadable().is_none(), "{:?}", store.unreadable());
    let b = store.now();
    assert_eq!(
        b.sessions.keys().map(String::as_str).collect::<Vec<_>>(),
        ["s1", "s2"]
    );
    assert_eq!(b.pools["claude-code"].memo, Some(json!({"n": 5})));
    assert_eq!(b.plan.as_deref().map(|c| c.id.as_str()), Some("mine"));
    assert_eq!(
        std::fs::read_to_string(home.file()).expect("r"),
        raw,
        "读不该变成写"
    );
    assert_eq!(std::fs::read(&journal).expect("r"), jraw);
    assert!(upgrade_on_start(&home.own()).expect("写回"));
    let now: Value =
        serde_json::from_str(&std::fs::read_to_string(home.file()).expect("r")).expect("json");
    assert_eq!(now["version"], 7);
    assert!(now.get("gen").is_none(), "{now:#}");
    assert!(!journal.exists(), "旧日志删掉");
    let kept = home.0.join(format!("{FILE_NAME}.v6"));
    assert_eq!(std::fs::read_to_string(kept).expect("留了 .v6"), raw);
    assert_eq!(home.store().now(), b, "写回前后读的一样");
    let after = std::fs::read_to_string(home.file()).expect("r");
    assert!(!upgrade_on_start(&home.own()).expect("再起来"));
    assert_eq!(std::fs::read_to_string(home.file()).expect("r"), after);
}

/// ★ 第六版底本 ＋ 第六版追加日志上直接来一笔写：先整份写成这一版（原文留 `.v6`），那一笔照落，旧日志里同代的行不丢。
#[test]
fn the_first_write_on_a_v6_book_with_its_journal_keeps_its_lines() {
    let home = Home::new("v6w");
    let raw = v6_with_journal(&home);
    let store = home.store();
    face_change(&store, &home.own(), |b| {
        b.saw("s3", "claude-code", "a", true, 100)
    })
    .expect("写");
    let disk = on_disk(&home);
    assert_eq!(
        disk.sessions.keys().map(String::as_str).collect::<Vec<_>>(),
        ["s1", "s2", "s3"]
    );
    assert_eq!(disk.pools["claude-code"].memo, Some(json!({"n": 5})));
    let kept = home.0.join(format!("{FILE_NAME}.v6"));
    assert_eq!(std::fs::read_to_string(kept).expect("留了 .v6"), raw);
}

/// ★ 旧形追加日志旁边已是新版底本（写回崩在写好底本与删旧日志之间）⇒ 读得懂、旧形行不认；写得进，写后旧日志没了。
/// 第六版底本先被读过（那时没有日志），之后旧版进程照旧形追加了一行 ⇒ 照旧形读进来、不当读不懂。
#[test]
fn an_old_form_journal_never_makes_the_book_unreadable() {
    let home = Home::new("stale");
    let own = home.own();
    face_change(&home.store(), &own, |b| {
        b.saw("s1", "claude-code", "a", true, 100)
    })
    .expect("底本");
    let journal = home.0.join(JOURNAL_NAME);
    let stale = json!({"gen": 3, "changes": [{"session": {"sid": "s9", "is": v6_session(9)}}]});
    std::fs::write(&journal, format!("{stale}\n")).expect("旧形日志");
    let store = home.store();
    assert!(store.unreadable().is_none(), "{:?}", store.unreadable());
    assert!(!store.now().sessions.contains_key("s9"), "旧形行不认");
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, 100)).expect("写得进");
    let disk = on_disk(&home);
    assert_eq!(
        disk.sessions.keys().map(String::as_str).collect::<Vec<_>>(),
        ["s1", "s2"]
    );
    let left = std::fs::read_to_string(&journal).unwrap_or_default();
    // 照结构判：日志里每一行都是一个对象，没有一行带旧形那一格顶层 `gen`。
    let old_form: Vec<&str> = left
        .lines()
        .filter(|l| {
            serde_json::from_str::<serde_json::Value>(l)
                .ok()
                .and_then(|v| v.as_object().map(|o| o.get("gen").is_some()))
                .unwrap_or(true)
        })
        .collect();
    assert!(old_form.is_empty(), "旧日志该删：{left}");

    let home = Home::new("late-old");
    let raw = json!({"version": 6, "gen": 3, "sessions": {"s1": v6_session(1)}}).to_string();
    std::fs::write(home.file(), &raw).expect("底本");
    let store = home.store();
    assert!(store.now().sessions.contains_key("s1"));
    let late = json!({"gen": 3, "changes": [{"session": {"sid": "s2", "is": v6_session(2)}}]});
    std::fs::write(home.0.join(JOURNAL_NAME), format!("{late}\n")).expect("旧版进程追加");
    assert!(store.unreadable().is_none(), "{:?}", store.unreadable());
    assert!(
        store.now().sessions.contains_key("s2"),
        "旧形行照旧形读进来"
    );
}

/// ★ 攒着看见时刻时，没改东西的中转写不再算改动：节点只在攒那一笔时发一回。
#[test]
fn idle_writes_while_touches_are_pending_ring_nothing() {
    let home = Home::new("idle");
    let own = home.own();
    let (tx, mut rx) = tokio::sync::broadcast::channel(64);
    let store = RotationStore::with_nodes(Some(home.file()), tx);
    face_change(&store, &own, |b| {
        b.saw("s1", "claude-code", "a", true, 1_000)
    })
    .expect("底");
    let drain = |rx: &mut tokio::sync::broadcast::Receiver<nodes::Node>| {
        let mut n = 0;
        while rx.try_recv().is_ok() {
            n += 1;
        }
        n
    };
    drain(&mut rx);
    let t1 = 1_000 + book::SEEN_REFRESH;
    relay_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, t1)).expect("看见");
    assert_eq!(drain(&mut rx), 1, "攒那一笔发一回");
    let view = store.shared();
    for _ in 0..3 {
        relay_change(&store, &own, |_| ()).expect("没改东西");
    }
    assert_eq!(drain(&mut rx), 0, "没改东西不发");
    assert!(Arc::ptr_eq(&view, &store.shared()), "叠好的那一份照旧");
}

// ── 副本只存一份 ─────────────────────────────────────────────────────────────

/// ★ 几条自己一份的会话用同一份副本：底本里那份代码只出现一次；之后改其中一条，追加日志里那一行不带代码。
#[test]
fn a_shared_copy_is_stored_once_and_lines_carry_its_key() {
    let home = Home::new("dedup");
    let own = home.own();
    let store = home.store();
    let marker = "x".repeat(4096);
    let copy = book::Copy {
        id: "solo".into(),
        rev: "h:7".into(),
        code: format!("fn decide(ctx) {{ /* {marker} */ }}"),
        settings: json!({}),
        tz: None,
        time_varying: false,
        form: Value::Null,
    };
    face_change(&store, &own, |b| {
        for i in 0..20 {
            let sid = format!("s{i}");
            b.saw(&sid, "claude-code", "a", true, 100);
            b.sessions.get_mut(&sid).expect("在").pool = Some(book::Join::Own(book::OwnPool {
                copy: copy.clone(),
                note: Default::default(),
            }));
        }
    })
    .expect("铺底");
    let base = std::fs::read_to_string(home.file()).expect("底本");
    assert_eq!(base.matches(&marker).count(), 1, "底本里那份代码只一份");
    face_change(&store, &own, |b| {
        b.sessions.get_mut("s3").expect("s3").current = "b".into();
    })
    .expect("改一条");
    let journal = std::fs::read_to_string(home.0.join(JOURNAL_NAME)).expect("该进日志");
    assert!(!journal.contains(&marker), "日志行不带代码");
    assert_eq!(home.store().now(), store.now());
    assert_eq!(on_disk(&home).sessions["s3"].current, "b");
}

// ── 看见时刻只记内存 ─────────────────────────────────────────────────────────

/// ★ 只刷看见时刻 ⇒ 一个字节不写，读得到新时刻；离攒着的头一笔满 6 小时的下一次看见 ⇒ 落一行；
/// `flush_touches` ⇒ 攒着的落一行、再调不写。
#[test]
fn seen_only_touches_stay_in_memory_until_due_or_flushed() {
    let home = Home::new("touch");
    let own = home.own();
    let store = home.store();
    let t0 = 1_000;
    face_change(&store, &own, |b| {
        b.saw("s1", "claude-code", "a", true, t0);
        b.saw("s2", "claude-code", "a", true, t0);
    })
    .expect("底");
    let mut m = Meter::new(&home);
    let t1 = t0 + book::SEEN_REFRESH;
    relay_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, t1)).expect("看见");
    m.tick();
    assert_eq!(m.written, 0, "只刷看见时刻不写");
    assert_eq!(store.shared().sessions["s1"].seen, t1, "读得到新时刻");
    assert_eq!(on_disk(&home).sessions["s1"].seen, t0, "盘上还是旧的");
    // 不到 6 小时：照旧不写。
    let t2 = t1 + TOUCH_FLUSH - 1;
    relay_change(&store, &own, |b| {
        b.sessions.get_mut("s2").expect("s2").seen = t2;
    })
    .expect("看见");
    m.tick();
    assert_eq!(m.written, 0);
    // 满 6 小时：攒着的合成一行落下。
    let t3 = t1 + TOUCH_FLUSH;
    relay_change(&store, &own, |b| {
        b.sessions.get_mut("s2").expect("s2").seen = t3;
    })
    .expect("看见");
    m.tick();
    assert!(m.written > 0, "满 6 小时该落");
    let disk = on_disk(&home);
    assert_eq!(
        (disk.sessions["s1"].seen, disk.sessions["s2"].seen),
        (t1, t3)
    );
    // 再攒一笔，退出时冲刷。
    let t4 = t3 + book::SEEN_REFRESH;
    relay_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, t4)).expect("看见");
    m.tick();
    let before = m.written;
    assert!(flush_touches(&own).expect("冲刷"), "有攒着的 ⇒ 落");
    m.tick();
    assert!(m.written > before);
    assert_eq!(on_disk(&home).sessions["s1"].seen, t4);
    let before = m.written;
    assert!(!flush_touches(&own).expect("再冲刷"), "没攒着的 ⇒ 不写");
    m.tick();
    assert_eq!(m.written, before);
}

/// ★ 退出口登进写回器：只刷看见时刻 N 次 ⇒ 写 0 次；写回器冲刷（正常退出那一下）⇒ 落 1 次、盘上是最新时刻；再冲刷 ⇒ 不写。
#[test]
fn the_exit_flush_lands_pending_touches_once() {
    let home = Home::new("exitflush");
    let own = home.own();
    own.arm_write_back();
    flush_touches_at_exit(&own);
    let store = home.store();
    let t0 = 1_000;
    face_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, t0)).expect("底");
    let mut m = Meter::new(&home);
    // 20 次，都在攒着的头一笔之后 6 小时以内。
    let first = t0 + book::SEEN_REFRESH;
    let mut last = first;
    for k in 0..20 {
        last = first + k * 600;
        relay_change(&store, &own, |b| {
            b.sessions.get_mut("s1").expect("s1").seen = last;
        })
        .expect("看见");
    }
    assert!(last - first < TOUCH_FLUSH);
    m.tick();
    assert_eq!(m.written, 0, "只刷看见时刻不写");
    own.flush_write_back();
    m.tick();
    assert!(m.written > 0, "退出冲刷落了");
    assert_eq!(on_disk(&home).sessions["s1"].seen, last);
    let before = m.written;
    own.flush_write_back();
    m.tick();
    assert_eq!(m.written, before, "没攒着的 ⇒ 不写");
}

/// ★ 真改动把攒着的看见时刻一起带进那一行。
#[test]
fn a_real_change_carries_the_pending_touches() {
    let home = Home::new("carry");
    let own = home.own();
    let store = home.store();
    face_change(&store, &own, |b| {
        b.saw("s1", "claude-code", "a", true, 1_000)
    })
    .expect("底");
    let t1 = 1_000 + book::SEEN_REFRESH;
    relay_change(&store, &own, |b| b.saw("s1", "claude-code", "a", true, t1)).expect("看见");
    assert_eq!(on_disk(&home).sessions["s1"].seen, 1_000);
    face_change(&store, &own, |b| b.saw("s2", "claude-code", "a", true, t1)).expect("新会话");
    let disk = on_disk(&home);
    assert_eq!(disk.sessions["s1"].seen, t1, "攒着的一起落了");
    assert!(disk.sessions.contains_key("s2"));
    assert!(!flush_touches(&own).expect("冲刷"), "已落过，没攒着的");
}
