//! 被拒那一记随上游下一回答：回包头照它自己说的盖掉；官方客户端报的用量（带窗、看到得更晚）清掉它，用满的照窗判；
//! 更早的用量 · 不带窗的那一记（到点重读没成）不动它。只并账（`merge`），不碰盘。

use super::*;
use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};

const T: u64 = 1_800_000_000;
const RESET: u64 = T + 3_600;

fn win(used: f64) -> QuotaWindow {
    QuotaWindow {
        name: "five_hour".into(),
        used: Some(used),
        resets_at: Some(RESET),
        warned_at: None,
    }
}

fn observed(at: u64, reading: QuotaReading, from: Source) -> Observed {
    let windows_seen = reading
        .windows
        .iter()
        .map(|w| (w.name.clone(), WindowSeen { at, from }))
        .collect();
    Observed {
        agent: "claude-code".into(),
        account: "a".into(),
        seen_at: at,
        reading,
        windows_seen,
        trend: BTreeMap::new(),
        per_pct: BTreeMap::new(),
        history: BTreeMap::new(),
        reread_failed: BTreeMap::new(),
        reread_miss: None,
    }
}

/// 回包头那一来源记下的被拒：5 小时窗用满、到它重置。
fn refused() -> Observed {
    observed(
        T,
        QuotaReading {
            status: Some(QuotaStatus::Rejected),
            refused: true,
            limiting: Some("five_hour".into()),
            resets_at: Some(RESET),
            windows: vec![win(1.0)],
            overage: None,
        },
        Source::Headers,
    )
}

/// 官方客户端报的用量（只带窗）。
fn usage(at: u64, used: f64) -> Observed {
    observed(
        at,
        QuotaReading {
            status: None,
            refused: false,
            limiting: None,
            resets_at: None,
            windows: vec![win(used)],
            overage: None,
        },
        Source::Usage,
    )
}

fn still_refused(o: &Observed, now: u64) -> bool {
    crate::accounts::quota::facts::refused_at(&o.reading, now)
}

#[test]
fn a_later_usage_reading_clears_the_refusal() {
    let mut o = refused();
    merge(&mut o, &usage(T + 60, 0.4), false);
    assert!(
        !still_refused(&o, T + 61),
        "上游后来报的用量没满 ⇒ 不再被拒"
    );
    assert_eq!(
        o.reading.windows[0].used,
        Some(0.4),
        "被拒那一份带的用量不当底：更晚的照收"
    );
}

/// 对照：没被拒的那一份同一窗 0.45，之后看到 0.44 ⇒ 仍是 0.45（取大只对被拒那一份让开）。
#[test]
fn a_later_smaller_reading_after_an_allowed_one_keeps_the_larger() {
    let mut o = observed(
        T,
        QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(RESET),
            windows: vec![win(0.45)],
            overage: None,
        },
        Source::Headers,
    );
    merge(&mut o, &usage(T + 60, 0.44), false);
    assert_eq!(o.reading.windows[0].used, Some(0.45));
}

#[test]
fn a_later_full_usage_reading_leaves_it_to_the_full_window() {
    let mut o = refused();
    merge(&mut o, &usage(T + 60, 1.0), false);
    assert!(!still_refused(&o, T + 61), "被拒那一记清掉");
    assert_eq!(o.reading.windows[0].used, Some(1.0), "用满照窗判");
}

#[test]
fn an_earlier_usage_reading_or_a_reread_mark_keeps_the_refusal() {
    let mut o = refused();
    merge(&mut o, &usage(T - 60, 0.4), false);
    assert!(still_refused(&o, T + 1), "比被拒那一记早的用量不动它");
    let mut mark = observed(
        0,
        QuotaReading {
            status: None,
            refused: false,
            limiting: None,
            resets_at: None,
            windows: Vec::new(),
            overage: None,
        },
        Source::Usage,
    );
    mark.reread_failed.insert("five_hour".into(), RESET);
    merge(&mut o, &mark, false);
    assert!(still_refused(&o, T + 1), "不带窗的那一记不动它");
}

#[test]
fn a_served_answer_on_the_headers_clears_the_refusal() {
    let mut o = refused();
    let served = observed(
        T + 60,
        QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(RESET),
            windows: vec![win(0.4)],
            overage: None,
        },
        Source::Headers,
    );
    merge(&mut o, &served, true);
    assert!(!still_refused(&o, T + 61));
}

// ── 认得出本进程落的 · 中转记读数不等锁（临时数据目录；「别人攥着锁」由子进程攥）────────────

/// 落在 `root` 的那本账（节点发到自己的一条，不往进程里那一条发）。
fn ledger_at(root: &Path) -> Ledger {
    let mut l = Ledger::at(Some(path_under(root)));
    l.nodes = tokio::sync::broadcast::channel(16).0;
    l
}

/// ★ 中转回包那一路落一笔 ⇒ 认得出是本进程落的（盯目录那一口不再响）；别的句柄整份换掉 ⇒ 不是；本进程再落、当中有别人写过 ⇒
/// 仍不是；再落一笔 ⇒ 是。官方客户端报的用量是事实变了：本进程落的也照旧响。
#[test]
fn a_write_of_our_own_is_not_heard_as_someone_elses() {
    let root = test_home::scratch("ledger-echo");
    let own = Own::issue_data_at(&root);
    let path = path_under(&root);
    let l = ledger_at(&root);
    let seen =
        |used: f64, at: u64| record_seen(&l, &own, None, "claude-code", "a", served(used), at);
    seen(10.0, T);
    assert!(landed_here(&path), "本进程刚落的认不出");
    let body = std::fs::read(&path).expect("读");
    let side = root.join("quota.json.elsewhere");
    std::fs::write(&side, &body).expect("写");
    std::fs::rename(&side, &path).expect("换");
    assert!(!landed_here(&path), "别人换掉的当成了本进程落的");
    seen(20.0, T + 1);
    assert!(
        !landed_here(&path),
        "当中有别人写过，本进程这一回落的当成了干净的"
    );
    seen(30.0, T + 2);
    assert!(landed_here(&path), "本进程接着落的认不出");
    record_probe(&l, &own, "claude-code", "a", vec![win(40.0)], T + 3).expect("落");
    assert!(!landed_here(&path), "官方客户端报的用量当成了不必响的回声");
    let _ = std::fs::remove_dir_all(&root);
}

/// 一个子进程攥着目录 `dir` 那把跨进程锁（同 `Own::lock` 那一把：只读打开目录 ＋ `flock`）；拿上了才回，关它的 stdin 才放。
#[cfg(unix)]
fn held_dir_elsewhere(dir: &Path) -> std::process::Child {
    use std::io::BufRead as _;
    let mut c = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg("exec 9<. && flock -x 9 && echo ok && read _")
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("起持锁的 sh");
    let mut said = String::new();
    std::io::BufReader::new(c.stdout.as_mut().expect("stdout"))
        .read_line(&mut said)
        .expect("读持锁的 sh");
    assert_eq!(said.trim(), "ok", "子进程没拿上目录锁");
    c
}

/// 回包头那一来源的一份读数：5 小时窗用到 `used`。
fn served(used: f64) -> QuotaReading {
    QuotaReading {
        status: Some(QuotaStatus::Allowed),
        refused: false,
        limiting: None,
        resets_at: None,
        windows: vec![win(used)],
        overage: None,
    }
}

/// ★ 子进程攥着数据根锁：中转记一笔读数在它放锁之前就回来、盘上不动；放锁之后再记一笔同样的读数 ⇒ 落了。
#[cfg(unix)]
#[test]
fn a_reading_is_not_held_up_by_a_lock_held_elsewhere() {
    use std::sync::Arc;
    let root = test_home::scratch("ledger-held");
    let own = Own::issue_data_at(&root);
    let path = path_under(&root);
    let l = Arc::new(ledger_at(&root));
    let mut theirs = held_dir_elsewhere(&root);
    let (tx, rx) = std::sync::mpsc::channel();
    {
        let (l, own) = (Arc::clone(&l), own.clone());
        std::thread::spawn(move || {
            record_seen(&l, &own, None, "claude-code", "a", served(10.0), T);
            tx.send(()).ok();
        });
    }
    // 回来之前不放锁：记读数要是在等这把锁，就要等到这里放锁（等的上限只为不卡死判据，不判时长）。
    let got = rx.recv_timeout(guard_core::wall::CEILING);
    let still = std::fs::read(&path).ok();
    drop(theirs.stdin.take());
    theirs.wait().expect("收持锁的 sh");
    assert!(got.is_ok(), "别人攥着数据根锁，记读数跟着等");
    assert_eq!(still, None, "别人攥着数据根锁时落了盘");
    record_seen(&l, &own, None, "claude-code", "a", served(10.0), T + 1);
    let Read::Present(book) = read_at(&path) else {
        panic!("放锁之后同样的读数没落");
    };
    assert_eq!(book.accounts.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}
