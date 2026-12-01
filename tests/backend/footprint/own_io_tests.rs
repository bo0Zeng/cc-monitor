//! **`own-io`：这台后端自家文件写了多少** —— 判据。表另造一张（不碰进程里那一张），钟由判据给。
//!
//! | # | 判据 |
//! |---|---|
//! | O1 | 只出「文件与数据」认得的落点、带那一行的 `id`；根外的 · 不是 UTF-8 的不出 |
//! | O2 | 整份写 2 次各 100 B ＋ 追加 3 次各 10 B ⇒ `wrote` ＝ `data.io.wrote`（5 次 · 230 B） |
//! | O3 | 起点 0、此刻 120000 ms、2048 B ⇒ `rate` ＝ `data.io.rate`（1024 B）；不满一分钟 · 没起点 ⇒ `acct.val.none` |
//! | O4 | 入参多一格 ⇒ `bad_args` |

use super::*;
use crate::platform::fs::meter::{Event, Meter};
use serde_json::json;

fn size(n: u64) -> String {
    copy_core::size_text(n)
}

/// 「文件与数据」那一行（id ＋ 家里那一层底下的落点）。
fn entry(id: &str) -> (&'static str, &'static str) {
    relay_route_core::OWN_HOME_ENTRIES
        .iter()
        .find(|e| e.0 == id)
        .map(|e| (e.0, e.1))
        .expect("声明表里那一行")
}

/// 另造一张登了根 `/meter-oN/.cc-monitor` 的表。
fn meter_at(root: &Path) -> Meter {
    let m = Meter::new();
    m.root(root);
    m
}

fn under(root: &Path, rel: &str) -> std::path::PathBuf {
    root.join(rel.strip_prefix(".cc-monitor/").expect("家里那一层"))
}

#[test]
fn o1_only_known_rows_go_out_with_their_id() {
    let root = Path::new("/meter-o1/.cc-monitor");
    let m = meter_at(root);
    let (id, rel) = entry("chores");
    m.note(
        &under(root, rel),
        Event::Wrote {
            bytes: 3,
            synced: true,
        },
    );
    m.note(
        Path::new("/meter-o1-elsewhere/x.json"),
        Event::Read { bytes: 1 },
    );
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        m.note(
            Path::new(std::ffi::OsStr::from_bytes(b"/meter-o1-elsewhere/\xff")),
            Event::Read { bytes: 1 },
        );
    }
    let got = report_of(&m);
    assert_eq!(
        got.rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![id],
        "只出认得的那一行"
    );
    let wire = serde_json::to_value(&got).expect("序列化");
    assert_eq!(
        wire["rows"][0].as_object().map(|o| o.len()),
        Some(3),
        "一行只有 id · wrote · rate：{wire}"
    );
}

#[test]
fn o2_wrote_counts_whole_writes_and_appends_together() {
    let root = Path::new("/meter-o2/.cc-monitor");
    let m = meter_at(root);
    let p = under(root, entry("prefs").1);
    for _ in 0..2 {
        m.note(
            &p,
            Event::Wrote {
                bytes: 100,
                synced: true,
            },
        );
    }
    for _ in 0..3 {
        m.note(
            &p,
            Event::Appended {
                bytes: 10,
                synced: true,
            },
        );
    }
    let got = report_of(&m);
    let r = &got.rows[0];
    assert_eq!(
        r.wrote.0,
        copy_text("data.io.wrote", &[("count", "5"), ("size", &size(230))])
    );
    // 那一格真带着数（文案表里有这个键、照参数填）：只数整份写的那一种写法会写成另一句。
    assert_ne!(
        r.wrote.0,
        copy_text("data.io.wrote", &[("count", "2"), ("size", &size(230))])
    );
}

#[test]
fn o3_rate_folds_bytes_per_minute_and_says_nothing_before_a_minute_or_without_a_start() {
    let t = crate::platform::fs::meter::Tally {
        write_bytes: 2048,
        ..Default::default()
    };
    let r = row("prefs", t, Some(0), Some(120_000));
    assert_eq!(
        r.rate.0,
        copy_text("data.io.rate", &[("size", &size(1024))])
    );
    let none = copy_text("acct.val.none", &[]);
    assert_eq!(
        row("prefs", t, Some(0), Some(59_999)).rate.0,
        none,
        "不满一分钟不折算"
    );
    assert_eq!(
        row("prefs", t, None, Some(120_000)).rate.0,
        none,
        "没有起点不折算"
    );
    // 没接钟的表：rate 没有数。
    let root = Path::new("/meter-o3/.cc-monitor");
    let m = meter_at(root);
    m.note(
        &under(root, entry("prefs").1),
        Event::Wrote {
            bytes: 1,
            synced: false,
        },
    );
    assert_eq!(report_of(&m).rows[0].rate.0, none);
}

#[test]
fn o4_an_extra_key_is_bad_args() {
    assert!(crate::wire::typed::take::<crate::wire::typed::NoArgs>(&json!({})).is_ok());
    let refused =
        crate::wire::typed::take::<crate::wire::typed::NoArgs>(&json!({ "bogus": 1 })).unwrap_err();
    assert_eq!(refused.code.as_deref(), Some("bad_args"), "{refused:?}");
}
