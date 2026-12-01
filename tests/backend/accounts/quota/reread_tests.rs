//! 到点重读：过了重置时刻（再过余量）只问一次 · 没到不问 · 没成的记账、之后不再问 · 查不了的那一家与 `_` 不问。
use super::*;
use crate::accounts::quota::ledger::{RereadMiss, RereadWhy};
use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};

const NOW: u64 = 1_800_000_000;
const M: u64 = crate::accounts::quota::RESET_MARGIN_S;

fn win(name: &str, resets_at: u64) -> QuotaWindow {
    QuotaWindow {
        name: name.into(),
        used: Some(0.9),
        resets_at: Some(resets_at),
        warned_at: None,
    }
}

fn entry(account: &str, windows: Vec<QuotaWindow>) -> Observed {
    Observed {
        agent: "claude".into(),
        account: account.into(),
        seen_at: NOW - 3_600,
        reading: QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: None,
            resets_at: None,
            windows,
            overage: None,
        },
        windows_seen: Default::default(),
        trend: Default::default(),
        per_pct: Default::default(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    }
}

/// 跑一趟：交回（问了谁 · 记了哪几笔没成 · 下一次几点醒）。
fn run(
    entries: &[Observed],
    now: u64,
    can: bool,
    ok: bool,
    asked: &mut Asked,
) -> (Vec<String>, Vec<Due>, Option<u64>) {
    let mut probed = Vec::new();
    let mut failed = Vec::new();
    let next = tick(
        entries,
        now,
        &|_, _| can,
        asked,
        &mut |d: &Due| {
            probed.push(d.account.clone());
            (!ok).then_some(RereadWhy::Unreachable)
        },
        &mut |d: &Due, _why| failed.push(d.clone()),
    );
    (probed, failed, next)
}

#[test]
fn a_lapsed_window_is_asked_once() {
    let e = vec![entry(
        "a",
        vec![win("five_hour", NOW - M), win("seven_day", NOW + 86_400)],
    )];
    let mut asked = Asked::new();
    let (probed, failed, next) = run(&e, NOW, true, true, &mut asked);
    assert_eq!(probed, vec!["a".to_string()]);
    assert!(failed.is_empty());
    assert_eq!(
        next,
        Some(NOW + 86_400 + M),
        "下一次醒在下一个到点的时刻（再过余量）"
    );
    let (again, stuck, _) = run(&e, NOW + 30, true, true, &mut asked);
    assert!(again.is_empty(), "同一窗同一刻只问一次");
    assert_eq!(
        stuck.iter().map(|d| d.lapsed.clone()).collect::<Vec<_>>(),
        vec![[("five_hour".to_string(), NOW - M)].into()],
        "问过了、账上仍是过了的那一刻 ⇒ 记没成"
    );
}

#[test]
fn nothing_is_asked_before_the_reset_and_its_margin() {
    let e = vec![entry("a", vec![win("five_hour", NOW + 600)])];
    let (probed, _, next) = run(&e, NOW, true, true, &mut Asked::new());
    assert!(probed.is_empty());
    assert_eq!(next, Some(NOW + 600 + M));
    // 刚过重置、还没过余量（上游可能还没换窗）⇒ 不问，到余量那一刻再醒。
    let just = vec![entry("a", vec![win("five_hour", NOW - 1)])];
    let (probed, _, next) = run(&just, NOW, true, true, &mut Asked::new());
    assert!(probed.is_empty());
    assert_eq!(next, Some(NOW - 1 + M));
}

#[test]
fn a_failed_reread_is_recorded_and_not_asked_again() {
    let e = vec![entry("a", vec![win("five_hour", NOW - M)])];
    let (probed, failed, _) = run(&e, NOW, true, false, &mut Asked::new());
    assert_eq!(probed, vec!["a".to_string()]);
    assert_eq!(
        failed,
        vec![Due {
            agent: "claude".into(),
            account: "a".into(),
            lapsed: [("five_hour".to_string(), NOW - M)].into(),
        }]
    );
    // 重启之后（进程里问过的没了）照账上那一记退避：没到点不问，下一次醒在退避到的那一刻。
    let mut marked = e.clone();
    marked[0].reread_failed.insert("five_hour".into(), NOW - M);
    let miss = RereadMiss {
        at: NOW,
        tries: 1,
        why: RereadWhy::Unreachable,
    };
    marked[0].reread_miss = Some(miss);
    let (again, _, next) = run(&marked, NOW + 30, true, true, &mut Asked::new());
    assert!(again.is_empty(), "退避没到点不问");
    assert_eq!(next, Some(NOW + 300), "第一次没成之后 5 分钟再问");
}

/// ★ 没成之后照退避再问（5 分钟起、翻倍、至多 4 小时），不是永远不问；到点那一趟真问。
#[test]
fn a_failed_reread_is_asked_again_after_the_backoff() {
    let mut e = vec![entry("a", vec![win("five_hour", NOW - M)])];
    e[0].reread_failed.insert("five_hour".into(), NOW - M);
    e[0].reread_miss = Some(RereadMiss {
        at: NOW,
        tries: 2,
        why: RereadWhy::Failed,
    });
    let mut asked = Asked::new();
    let (probed, _, next) = run(&e, NOW + 599, true, false, &mut asked);
    assert!(probed.is_empty(), "第二次没成之后 10 分钟内不问");
    assert_eq!(next, Some(NOW + 600));
    let (probed, failed, _) = run(&e, NOW + 600, true, false, &mut asked);
    assert_eq!(probed, vec!["a".to_string()], "到点再问");
    assert_eq!(failed.len(), 1, "又没成照记");
    let far = RereadMiss {
        at: NOW,
        tries: 30,
        why: RereadWhy::Failed,
    };
    assert_eq!(far.again_at(), NOW + 4 * 3600, "至多 4 小时");
}

/// ★ 没读成的为什么：这号要重新登录（中转那一侧记的）⇒ 需登录，别的照查用量那一发的结局。
#[test]
fn a_miss_of_an_account_needing_login_says_login() {
    assert_eq!(miss_why(RereadWhy::Failed, true), RereadWhy::Login);
    assert_eq!(miss_why(RereadWhy::Unreachable, true), RereadWhy::Login);
    assert_eq!(
        miss_why(RereadWhy::Unreachable, false),
        RereadWhy::Unreachable
    );
    assert_eq!(miss_why(RereadWhy::Failed, false), RereadWhy::Failed);
}

#[test]
fn a_family_without_usage_is_never_asked() {
    let e = vec![entry("a", vec![win("five_hour", NOW - M)])];
    let (probed, _, next) = run(&e, NOW, false, true, &mut Asked::new());
    assert!(probed.is_empty());
    assert_eq!(next, None);
}

/// 「会不会到点重读」只判一处：查得了用量的那一家、号库里的号才算；`_` 不顶任何一份登录，不算。
#[test]
fn only_a_named_account_of_a_family_with_usage_is_reread() {
    assert!(rereadable("claude-code", "a"));
    assert!(!rereadable("claude-code", "_"));
    assert!(!rereadable("no-such-family", "a"));
}

/// ★ 一个号一趟至多记一笔没成：一窗问过了仍是那一刻（没读回新数）、另一窗这一趟问了又没成 ⇒ 并成一笔（退避不连跳两档）。
#[test]
fn one_account_records_at_most_one_miss_per_round() {
    let e = vec![entry(
        "a",
        vec![win("five_hour", NOW - M), win("seven_day", NOW - M - 10)],
    )];
    let mut asked = Asked::new();
    asked.insert(("claude".into(), "a".into(), "five_hour".into(), NOW - M, 0));
    let (probed, failed, _) = run(&e, NOW, true, false, &mut asked);
    assert_eq!(probed, vec!["a".to_string()]);
    assert_eq!(failed.len(), 1, "并成一笔：{failed:?}");
    assert_eq!(failed[0].lapsed.len(), 2, "两窗都在这一笔里");
}

/// ★ 查的那一发照宿主交的 key 表认按量号：只在 key 表里有那一行的号（清单没写 `authKind`、号目录里也没有 key）当按量号、
/// 当场答「按量号查不了」、不起客户端；表里没有那一行 ⇒ 照订阅号往下查（这里额度账没有落点，停在「没有落点」那一句）。
#[test]
fn a_reread_takes_an_account_only_in_the_key_table_as_metered() {
    let route = crate::agents::route_named("claude-code").expect("claude-code 那一家");
    let lib = acct_core::AccountBook {
        accounts: vec![crate::accounts::relay::rotate::test_support::book_row(
            "k1",
            Some(std::path::PathBuf::from("/nonexistent-ccm-reread/k1")),
            false,
        )],
    };
    let ledger = crate::accounts::quota::ledger::Ledger::at(None);
    let own =
        crate::platform::fs::Own::issue_data_at(std::path::Path::new("/nonexistent-ccm-reread"));
    let code = |rows: &'static [&'static str]| {
        let keys: Keys =
            std::sync::Arc::new(move |r: &str, a: &str| r == "claude-code" && rows.contains(&a));
        probe_in(&lib, None, &ledger, &own, &keys, route, "k1", NOW)
            .err()
            .and_then(|e| e.code)
    };
    assert_eq!(
        code(&["k1"]).as_deref(),
        Some("unsupported"),
        "key 表里有那一行 ⇒ 按量号"
    );
    assert_eq!(
        code(&[]).as_deref(),
        Some("io_failed"),
        "key 表里没有 ⇒ 照订阅号往下查"
    );
}
