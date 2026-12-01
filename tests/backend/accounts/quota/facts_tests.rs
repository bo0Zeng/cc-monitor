//! 号的事实：每窗单独的被拒 · 按天算的窗照固定时刻往后推 · 窗口照窗口键通用（读数全是现编的）。

use super::*;
use crate::agents::{QuotaReading, QuotaWindow};

/// 10-23 22:00 UTC：上次周重置。
const LAST_WEEK_RESET: u64 = 1_792_792_800;
/// 10-30 10:00 UTC：此刻。
const NOW: u64 = 1_793_354_400;
const WEEK: u64 = 7 * 86_400;

fn win(name: &str, used: f64, resets_at: u64) -> QuotaWindow {
    QuotaWindow {
        name: name.to_string(),
        used: Some(used),
        resets_at: Some(resets_at),
        warned_at: None,
    }
}

fn reading(windows: Vec<QuotaWindow>) -> QuotaReading {
    QuotaReading {
        status: None,
        refused: false,
        limiting: None,
        resets_at: None,
        windows,
        overage: None,
    }
}

/// 照 `key_of`（那一家的窗口名 ⇒ 窗口键）拼一个号的事实：账上那一条照原样交（`kind` · `login` 由调用方给）。
fn fact_with(
    o: Option<&crate::accounts::quota::ledger::Observed>,
    kind: Kind,
    login: LoginState,
    now: u64,
    key_of: &dyn Fn(&str) -> Option<String>,
) -> Fact {
    let none_f = |_: &str| None;
    let none_u = |_: &str| Some(1_234);
    fact_of(
        "a",
        o,
        kind,
        login,
        None,
        now,
        key_of,
        &Measured {
            rate: &none_f,
            per_pct: &none_u,
            load: &|_| None,
        },
        &|t| t.to_string(),
    )
}

/// 一份读数此刻刚从回包头看到（账上只有这一条）⇒ 那个号的事实。
fn fact_by(r: Option<&QuotaReading>, now: u64, key_of: &dyn Fn(&str) -> Option<String>) -> Fact {
    let o = r.map(|r| observed(r.windows.clone(), now, &[]));
    let o = o.map(|mut o| {
        o.reading = r.cloned().unwrap_or(o.reading);
        o
    });
    fact_with(o.as_ref(), Kind::Sub, LoginState::Ok, now, key_of)
}

fn fact(r: Option<&QuotaReading>, now: u64) -> Fact {
    fact_by(r, now, &crate::agents::claudecode::quota::key_of)
}

/// 账上那一条照原样拼 Claude 订阅号的事实。
fn fact_on(o: &crate::accounts::quota::ledger::Observed, now: u64) -> Fact {
    fact_with(
        Some(o),
        Kind::Sub,
        LoginState::Ok,
        now,
        &crate::agents::claudecode::quota::key_of,
    )
}

fn keys(f: &Fact) -> Vec<&str> {
    f.windows.iter().map(|x| x.key.as_str()).collect()
}

/// 事实里窗口键 `k` 那一窗（没有 ⇒ 判据失败）。
fn w<'a>(f: &'a Fact, k: &str) -> &'a WinFact {
    win_at(f, k).unwrap_or_else(|| panic!("没有 {k} 那一窗：{f:?}"))
}

/// 事实里窗口键 `k` 那一窗（没有 ⇒ 空）。
fn win_at<'a>(f: &'a Fact, k: &str) -> Option<&'a WinFact> {
    f.windows.iter().find(|x| x.key == k)
}

/// ★ 周窗每个号有固定的每周重置时刻、跟用不用无关：窗不在计时、读数里留着上次的重置 ⇒ 交下一次 ＝ 上次 ＋ 7 天的整数倍里
/// 第一个在此刻之后的；窗照旧算没开（用量 0）。5 小时窗由用触发，不推。
#[test]
fn a_closed_week_projects_its_fixed_reset_forward() {
    let r = reading(vec![
        win("five_hour", 0.8, NOW - 3_600),
        win("seven_day", 0.6, LAST_WEEK_RESET),
    ]);
    let f = fact(Some(&r), NOW);
    assert!(!w(&f, "7d").open);
    assert_eq!(w(&f, "7d").used, 0.0);
    assert_eq!(
        w(&f, "7d").resets,
        Some(LAST_WEEK_RESET + WEEK),
        "10-30 22:00"
    );
    assert_eq!(w(&f, "7d").resets_text.as_deref(), Some("1793397600"));
    assert!(!w(&f, "5h").open);
    assert_eq!(w(&f, "5h").resets, None, "5 小时窗不推");
    // 隔了几周没读数 ⇒ 跳过整几周，落到此刻之后的第一个。
    let f = fact(Some(&r), NOW + 3 * WEEK);
    assert_eq!(w(&f, "7d").resets, Some(LAST_WEEK_RESET + 4 * WEEK));
    // 正好落在此刻 ⇒ 那一次已经过了，交下一周。
    let f = fact(Some(&r), LAST_WEEK_RESET + WEEK);
    assert_eq!(w(&f, "7d").resets, Some(LAST_WEEK_RESET + 2 * WEEK));
    // 在计时的照读到的交。
    let open = reading(vec![win("seven_day", 0.6, NOW + 600)]);
    let f = fact(Some(&open), NOW);
    assert!(w(&f, "7d").open);
    assert_eq!(w(&f, "7d").resets, Some(NOW + 600));
    // 读数里没留重置时刻 ⇒ 说不出，不编。
    let mut bare = reading(vec![win("seven_day", 0.6, 0)]);
    bare.windows[0].resets_at = None;
    assert_eq!(w(&fact(Some(&bare), NOW), "7d").resets, None);
    assert!(fact(None, NOW).windows.is_empty(), "没读数 ⇒ 一窗也没有");
}

/// ★ 推出来的重置不挡发：周窗没开 ⇒ 发得出去。
#[test]
fn a_projected_week_reset_does_not_block() {
    let r = reading(vec![win("seven_day", 0.99, LAST_WEEK_RESET)]);
    assert!(fact(Some(&r), NOW).blocked.is_none());
}

/// ★ 每窗单独被拒的号（周窗 97%、`7d-status: rejected`、没有总的 `reset`）：短期限过了以后仍被拒到周窗重置，不当成发得出去。
#[test]
fn a_week_refused_at_97_stays_refused_until_its_own_reset() {
    let week_reset = NOW + 2 * 86_400;
    let h = |pairs: &[(&str, String)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect()
    };
    let r = crate::agents::claudecode::quota::read(
        429,
        &h(&[
            ("anthropic-ratelimit-unified-status", "rejected".into()),
            ("anthropic-ratelimit-unified-5h-status", "allowed".into()),
            ("anthropic-ratelimit-unified-7d-status", "rejected".into()),
            ("anthropic-ratelimit-unified-7d-utilization", "0.97".into()),
            (
                "anthropic-ratelimit-unified-7d-reset",
                week_reset.to_string(),
            ),
        ]),
        NOW,
    )
    .expect("被拒");
    let later = NOW + 3_600;
    let b = fact(Some(&r), later).blocked.expect("被拒着");
    assert_eq!(b.why, FactWhy::Refused);
    assert_eq!(b.until, Some(week_reset));
}

/// ★ 那一家不归我方续的账号 0 令牌过期了（[`LoginState::BaseUntouched`]）⇒ 用不了、原因单列（不当要重新登录），
/// 那一句是后端写好的「不由 cc-monitor 续」；窗口有数也一样。
#[test]
fn an_account_zero_left_to_its_family_is_blocked_with_its_own_why() {
    let o = observed(vec![win("five_hour", 0.1, NOW + 600)], NOW, &[]);
    let f = fact_with(
        Some(&o),
        Kind::Sub,
        LoginState::BaseUntouched,
        NOW,
        &crate::agents::claudecode::quota::key_of,
    );
    assert_eq!(f.login, LoginState::BaseUntouched);
    let b = f.blocked.expect("用不了");
    assert_eq!(b.why, FactWhy::BaseUntouched);
    assert_eq!(b.until, None);
    assert_eq!(
        b.text,
        copy_core::copy_text("beRotation.fact.baseUntouched", &[])
    );
}

/// ★ 需登录 ⇒ 用不了、原因 `Login`、不带几点，那一句同徽标（`acct.tag.login`）；需 key ⇒ 原因 `Key`、`beRotation.fact.key`。
/// 窗口有数也一样（登录态不看读数）。
#[test]
fn needing_a_login_or_a_key_blocks_the_account_with_its_own_why() {
    let o = observed(vec![win("five_hour", 0.1, NOW + 600)], NOW, &[]);
    for (login, why, key) in [
        (LoginState::NeedsLogin, FactWhy::Login, "acct.tag.login"),
        (LoginState::NeedsKey, FactWhy::Key, "beRotation.fact.key"),
    ] {
        let f = fact_with(
            Some(&o),
            Kind::Sub,
            login,
            NOW,
            &crate::agents::claudecode::quota::key_of,
        );
        let b = f.blocked.expect("用不了");
        assert_eq!((b.why, b.until), (why, None), "{login:?}");
        assert_eq!(b.text, copy_core::copy_text(key, &[]), "{login:?}");
    }
}

/// 账上一个号那一条：`seen` ＝ 每个窗口几点、从哪看到的（没列的 ＝ 与 `seen_at` 同一刻、来自回包头）。
fn observed(
    windows: Vec<QuotaWindow>,
    seen_at: u64,
    seen: &[(&str, u64, crate::accounts::quota::ledger::Source)],
) -> crate::accounts::quota::ledger::Observed {
    crate::accounts::quota::ledger::Observed {
        agent: "claude-code".into(),
        account: "d".into(),
        seen_at,
        reading: reading(windows),
        windows_seen: seen
            .iter()
            .map(|&(n, at, from)| {
                (
                    n.to_string(),
                    crate::accounts::quota::ledger::WindowSeen { at, from },
                )
            })
            .collect(),
        trend: Default::default(),
        per_pct: Default::default(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    }
}

/// ★ 这号有哪几窗只照它自己回看期（只有 5h · 7d 的号 7 天）里的读数：一窗离开读数（过了重置、之后的读数没再带它），看到过的那一笔还在 7 天里 ⇒ 照有，
/// 态 `Closed`（用量 0）；那一笔早于 7 天 ⇒ 没有。分档周窗并成 `7d` 一格。
#[test]
fn a_window_seen_in_the_last_seven_days_is_one_the_account_has() {
    use crate::accounts::quota::ledger::Source;
    let left = observed(
        vec![win("five_hour", 0.2, NOW + 3_600)],
        NOW - 60,
        &[("seven_day", NOW - 3 * 86_400, Source::Headers)],
    );
    let f = fact_on(&left, NOW);
    assert_eq!(keys(&f), ["5h", "7d"], "{f:?}");
    assert!(!w(&f, "7d").open);
    assert_eq!(w(&f, "7d").used, 0.0);
    assert!(Acct::of_fact("claude-code", &f).known(), "{f:?}");

    let old = observed(
        vec![win("five_hour", 0.2, NOW + 3_600)],
        NOW - 60,
        &[("seven_day", NOW - WEEK - 1, Source::Headers)],
    );
    assert_eq!(keys(&fact_on(&old, NOW)), ["5h"]);

    let probed = observed(
        vec![
            win("five_hour", 0.3, NOW + 3_600),
            win("seven_day_fable", 0.1, NOW + 86_400),
        ],
        NOW - 60,
        &[("seven_day_fable", NOW - 600, Source::Usage)],
    );
    assert_eq!(
        keys(&fact_on(&probed, NOW)),
        ["5h", "7d"],
        "分档周窗并成 7d 一格"
    );
}

/// ★ 最近一份官方客户端读数列出的窗是全集：比它早的回包头里出现、它没列的那一窗算没有（还在计时也不算）；
/// 比它晚的回包头里出现的照有。
#[test]
fn the_latest_usage_report_is_the_whole_set() {
    use crate::accounts::quota::ledger::Source;
    let o = observed(
        vec![
            win("five_hour", 0.2, NOW + 3_600),
            win("seven_day", 0.3, NOW + 86_400),
        ],
        NOW - 60,
        &[
            ("five_hour", NOW - 3_600, Source::Headers),
            ("seven_day", NOW - 600, Source::Usage),
        ],
    );
    assert_eq!(
        keys(&fact_on(&o, NOW)),
        ["7d"],
        "回包头早于报用量、报用量没列 ⇒ 没有 5h"
    );
    let later = observed(
        vec![
            win("five_hour", 0.2, NOW + 3_600),
            win("seven_day", 0.3, NOW + 86_400),
        ],
        NOW - 60,
        &[("seven_day", NOW - 600, Source::Usage)],
    );
    assert_eq!(
        keys(&fact_on(&later, NOW)),
        ["5h", "7d"],
        "回包头晚于报用量 ⇒ 有"
    );
}

/// ★ 回看期（7 天）里这号一份读数都没有 ⇒ 说不清（`known` 假），一窗不列，不编用量与重置；开窗那一判发一句（发了才有事实）。
/// 一窗也没读到过的号同样。回看期里读到过、读数里却没带窗 ⇒ 照样说不清，带着那一刻：开窗那一判不再发。
#[test]
fn an_account_without_a_reading_in_seven_days_is_unknown() {
    use crate::rotation::rules::decide::{warm_verdict, WarmVerdict, WarmWhy};
    let o = observed(
        vec![win("five_hour", 0.2, NOW - 8 * 86_400 + 3_600)],
        NOW - 8 * 86_400,
        &[],
    );
    for f in [fact_on(&o, NOW), fact(None, NOW)] {
        assert!(f.windows.is_empty(), "{f:?}");
        assert!(!Acct::of_fact("claude-code", &f).known());
        assert_eq!(
            warm_verdict(&Acct::of_fact("claude-code", &f), NOW),
            WarmVerdict::Send(WarmWhy::Unknown),
            "回看期里没读过 ⇒ 发一句"
        );
    }
    assert_eq!(fact(None, NOW).read_at, None);
    let bare = observed(Vec::new(), NOW - 3_600, &[]);
    let f = fact_on(&bare, NOW);
    assert!(!Acct::of_fact("claude-code", &f).known(), "{f:?}");
    assert_eq!(f.read_at, Some(NOW - 3_600));
    assert!(
        !matches!(
            warm_verdict(&Acct::of_fact("claude-code", &f), NOW),
            WarmVerdict::Send(_)
        ),
        "读过仍说不清 ⇒ 不反复发"
    );
}

/// Codex 那一家注册着的「窗口名 ⇒ 窗口键」（照时长报的窗：`300m` ＝ 5 小时 · `43200m` ＝ 30 天）。
fn codex_key(n: &str) -> Option<String> {
    crate::agents::route_named(crate::agents::codex::AGENT_KIND)
        .and_then(crate::agents::window_key_of)
        .expect("Codex 登记了窗口键")(n)
}

/// 一条 Codex 号的账（窗口名照 Codex 的写法）。
fn codex_observed(
    windows: Vec<QuotaWindow>,
    seen_at: u64,
) -> crate::accounts::quota::ledger::Observed {
    crate::accounts::quota::ledger::Observed {
        agent: crate::agents::codex::AGENT_KIND.into(),
        ..observed(windows, seen_at, &[])
    }
}

/// ★ 回看期 ＝ 这号看到过的最长那一窗的窗长、至少 7 天：只有 5h · 7d 的号 7 天；有 30 天窗的号 30 天 ——
/// 10 天前那份带 30 天窗的读数仍作数（两窗都有），31 天前的不作数（说不清）。
#[test]
fn the_lookback_is_the_longest_window_the_account_has_shown() {
    const DAY: u64 = 86_400;
    let five_week = observed(
        vec![
            win("five_hour", 0.2, NOW + 3_600),
            win("seven_day", 0.3, NOW + DAY),
        ],
        NOW,
        &[],
    );
    let span = |o: &crate::accounts::quota::ledger::Observed| {
        crate::accounts::quota::ledger::lookback(o, &|n: &str| {
            crate::agents::claudecode::quota::key_of(n)
                .and_then(|k| crate::common::time::key_secs(&k))
        })
    };
    assert_eq!(span(&five_week), 7 * DAY);
    let five = observed(vec![win("five_hour", 0.2, NOW + 3_600)], NOW, &[]);
    assert_eq!(span(&five), 7 * DAY, "只有 5h 的号也是 7 天");

    let month = |read: u64| {
        codex_observed(
            vec![
                win("300m", 0.2, read + 3_600),
                win("43200m", 0.4, read + 30 * DAY),
            ],
            read,
        )
    };
    let span_codex = |o: &crate::accounts::quota::ledger::Observed| {
        crate::accounts::quota::ledger::lookback(o, &|n: &str| {
            codex_key(n).and_then(|k| crate::common::time::key_secs(&k))
        })
    };
    assert_eq!(span_codex(&month(NOW)), 30 * DAY);
    let ten = fact_with(
        Some(&month(NOW - 10 * DAY)),
        Kind::Sub,
        LoginState::Ok,
        NOW,
        &codex_key,
    );
    assert_eq!(keys(&ten), ["5h", "30d"], "{ten:?}");
    assert!(w(&ten, "30d").open, "30 天窗还在计时");
    let gone = fact_with(
        Some(&month(NOW - 31 * DAY)),
        Kind::Sub,
        LoginState::Ok,
        NOW,
        &codex_key,
    );
    assert!(gone.windows.is_empty(), "{gone:?}");
    assert!(!Acct::of_fact("codex", &gone).known());
}

/// ★ 「陈」的门槛是窗长的十分之一（整秒）：5h 窗 30 分钟 · 7d 窗 16 小时 48 分 · 30 天窗 3 天。
#[test]
fn a_window_goes_stale_after_a_tenth_of_its_span() {
    assert_eq!(stale_after(5 * 3_600), 30 * 60);
    assert_eq!(stale_after(7 * 86_400), 16 * 3_600 + 48 * 60);
    assert_eq!(stale_after(30 * 86_400), 3 * 86_400);
}

/// ★ 读数陈按窗标：没到重置、这一窗自己没新读数超过窗长的十分之一 ⇒ 那一窗标陈、带几点读到的；同一号另一窗新读到的不陈；
/// 过了重置（`Closed`）的不标陈。交给策略的那一份（`Acct` 的窗）带同样的两格。
#[test]
fn a_window_without_a_fresh_reading_goes_stale_on_its_own() {
    use crate::accounts::quota::ledger::Source;
    let both = |five_seen: u64| {
        observed(
            vec![
                win("five_hour", 0.2, NOW + 3_600),
                win("seven_day", 0.3, NOW + 86_400),
            ],
            NOW - 60,
            &[("five_hour", five_seen, Source::Headers)],
        )
    };
    let f = fact_on(&both(NOW - 31 * 60), NOW);
    assert!(w(&f, "5h").stale, "{f:?}");
    assert_eq!(w(&f, "5h").seen, Some(NOW - 31 * 60));
    assert!(!w(&f, "7d").stale, "{f:?}");
    assert_eq!(w(&f, "7d").seen, Some(NOW - 60));
    let a = Acct::of_fact("claude-code", &f);
    let five = a.win("5h").expect("5h");
    assert_eq!((five.stale, five.seen), (true, Some(NOW - 31 * 60)));
    assert!(!a.win("7d").expect("7d").stale);

    let fresh = fact_on(&both(NOW - 29 * 60), NOW);
    assert!(!w(&fresh, "5h").stale, "29 分钟还不陈");

    let lapsed = observed(vec![win("five_hour", 0.2, NOW - 60)], NOW - 3 * 3_600, &[]);
    let f = fact_on(&lapsed, NOW);
    assert!(!w(&f, "5h").open);
    assert!(!w(&f, "5h").stale, "过了重置的不标陈");
}

/// ★ 只有一窗 30 天的号（Codex 照时长报的窗，认不出语义位）：事实里有 `30d` 那一窗、窗长 30 天，不丢；
/// 用满了 ⇒ 用不了、到它重置才回来；它过了重置 ⇒ 照固定时刻往后推。
#[test]
fn an_account_with_only_a_30_day_window_keeps_it() {
    const MONTH: u64 = 30 * 86_400;
    // Codex 那一家注册着的「窗口名 ⇒ 窗口键」（照时长报的窗：`43200m` ＝ 30 天）。
    let of = crate::agents::route_named(crate::agents::codex::AGENT_KIND)
        .and_then(crate::agents::window_key_of)
        .expect("Codex 登记了窗口键");
    let key = |n: &str| of(n);
    let r = reading(vec![win("43200m", 0.42, NOW + 3 * 86_400)]);
    let f = fact_by(Some(&r), NOW, &key);
    assert_eq!(f.windows.len(), 1, "{f:?}");
    let m = w(&f, "30d");
    assert_eq!(m.span, MONTH);
    assert!(m.open);
    assert!((m.used - 42.0).abs() < 1e-9, "{}", m.used);
    assert!(f.blocked.is_none());
    let full = reading(vec![win("43200m", 1.0, NOW + 3 * 86_400)]);
    let b = fact_by(Some(&full), NOW, &key).blocked.expect("用满了");
    assert_eq!(b.why, FactWhy::Used);
    assert_eq!(b.until, Some(NOW + 3 * 86_400));
    let past = reading(vec![win("43200m", 0.42, NOW - 600)]);
    assert_eq!(
        w(&fact_by(Some(&past), NOW, &key), "30d").resets,
        Some(NOW - 600 + MONTH)
    );
}

/// ★ 出口那一下：后端行造线上的事实，每一格照原样搬过去（每一窗各归各位），只给后端看的重置的字留下不上线。
#[test]
fn the_exit_carries_every_wire_cell_and_leaves_the_backend_cell_behind() {
    let r = reading(vec![
        win("five_hour", 0.42, NOW + 600),
        win("seven_day", 0.27, NOW + 86_400),
    ]);
    let f = fact(Some(&r), NOW);
    assert_eq!(w(&f, "5h").resets_text.as_deref(), Some("1793355000"));
    let win_of = |w: &WinFact| cmd_wire::accounts::rotation::WinFact {
        key: w.key.clone(),
        span: w.span,
        open: w.open,
        used: w.used,
        resets: w.resets,
        rate: w.rate,
        tokens_per_pct: w.tokens_per_pct,
    };
    let want = cmd_wire::accounts::rotation::Fact {
        account: f.account.clone(),
        kind: f.kind,
        windows: f.windows.iter().map(win_of).collect(),
        login: f.login,
        blocked: f.blocked.clone(),
    };
    assert_eq!(want.windows.len(), 2);
    assert_ne!(
        want.windows[0], want.windows[1],
        "两窗得不一样，搬错位才看得出"
    );
    assert_eq!(f.wire(), want);
}

/// ★ 没有哪一家的声明能让一号多出一窗：订阅号只读到周窗（分档的也算）⇒ 事实里只有 `7d`，不补 `5h`；
/// 开窗那一判（照生产同一条路：账 ⇒ 事实 ⇒ `warm_verdict`）不发。Codex 同样。
#[test]
fn no_family_declaration_adds_a_window() {
    use crate::rotation::rules::decide::{warm_verdict, WarmVerdict};
    for week in ["seven_day", "seven_day_fable"] {
        let r = reading(vec![win(week, 0.09, NOW + 3 * 86_400)]);
        let f = fact(Some(&r), NOW);
        assert_eq!(keys(&f), ["7d"], "{week}：{f:?}");
        assert!(
            !matches!(
                warm_verdict(&Acct::of_fact("claude-code", &f), NOW),
                WarmVerdict::Send(_)
            ),
            "只有周窗的号没有 5 小时窗可开"
        );
    }
    let of = crate::agents::route_named(crate::agents::codex::AGENT_KIND)
        .and_then(crate::agents::window_key_of)
        .expect("Codex 登记了窗口键");
    let key = |n: &str| of(n);
    let week = reading(vec![win("10080m", 0.2, NOW + 3 * 86_400)]);
    assert_eq!(keys(&fact_by(Some(&week), NOW, &key)), ["7d"]);
    let both = reading(vec![
        win("five_hour", 0.3, NOW + 3_600),
        win("seven_day", 0.2, NOW + 86_400),
    ]);
    let f = fact(Some(&both), NOW);
    assert_eq!(keys(&f), ["5h", "7d"]);
    assert!(w(&f, "5h").open);
}

/// ★ 按量号没有窗：额度账里就算记着它的 5h · 7d 读数（在计时的），事实里也一窗不出；同一份读数记在订阅号名下照出两窗。
#[test]
fn a_key_account_has_no_windows_even_with_readings() {
    let r = reading(vec![
        win("five_hour", 0.4, NOW + 600),
        win("seven_day", 0.6, NOW + 3 * 86_400),
    ]);
    let o = observed(r.windows.clone(), NOW, &[]);
    let key_of = &crate::agents::claudecode::quota::key_of;
    let sub = fact_with(Some(&o), Kind::Sub, LoginState::Ok, NOW, key_of);
    assert_eq!(keys(&sub), vec!["5h", "7d"], "订阅号照读数出两窗");
    let api = fact_with(Some(&o), Kind::Api, LoginState::Ok, NOW, key_of);
    assert!(api.windows.is_empty(), "按量号一窗不出：{:?}", api.windows);
}

/// ★ 上游说确定用不了（余额 · key 不认）只落在按量号上：事实说需充值 / key 失效、不带时刻，判照它还原成挡着的那一因
/// （自动挑号发不出去、用户点名照发得了）；没 key 先说需 key；订阅号不看这一格；没说 ⇒ 照旧。
#[test]
fn an_upstream_saying_unusable_bars_a_metered_account_only() {
    use crate::agents::Unusable;
    let key_of = &crate::agents::claudecode::quota::key_of;
    let api = fact_with(None, Kind::Api, LoginState::Ok, NOW, key_of);
    let billed = with_settled(api.clone(), Some(Unusable::Billing));
    let b = billed.blocked.clone().expect("该挡着");
    assert_eq!((b.why, b.until), (FactWhy::Billing, None));
    assert_eq!(b.text, copy_core::copy_text("beRotation.fact.billing", &[]));
    assert_eq!(
        with_settled(api.clone(), Some(Unusable::Credentials))
            .blocked
            .map(|b| b.why),
        Some(FactWhy::KeyRejected)
    );
    let a = crate::rotation::rules::Acct::of_fact("claude-code", &billed);
    assert!(!crate::rotation::rules::standing::sendable(&a, NOW));
    assert!(crate::rotation::rules::standing::reachable(&a, NOW));

    assert_eq!(with_settled(api.clone(), None), api, "没说 ⇒ 照旧");
    let no_key = fact_with(None, Kind::Api, LoginState::NeedsKey, NOW, key_of);
    assert_eq!(
        with_settled(no_key, Some(Unusable::Billing))
            .blocked
            .map(|b| b.why),
        Some(FactWhy::Key),
        "没 key 先说需 key"
    );
    let sub = fact_with(None, Kind::Sub, LoginState::Ok, NOW, key_of);
    assert_eq!(with_settled(sub.clone(), Some(Unusable::Credentials)), sub);
}

/// ★ 本地号：按量号、登录正常、没有别的挡着的因 ⇒ 事实说「本地模型 · 只点名用」、不带时刻，判照它还原（自动挑号不取、点名照用）；
/// 上游说过确定用不了的照那一句（更要紧）；不是本地号 · 订阅号 ⇒ 照旧。
#[test]
fn a_local_model_account_says_it_is_only_used_when_named() {
    use crate::agents::Unusable;
    let key_of = &crate::agents::claudecode::quota::key_of;
    let api = fact_with(None, Kind::Api, LoginState::Ok, NOW, key_of);
    let local = with_local(api.clone(), true);
    let b = local.blocked.clone().expect("该挡着");
    assert_eq!((b.why, b.until), (FactWhy::Local, None));
    assert_eq!(b.text, copy_core::copy_text("beRotation.fact.local", &[]));
    let a = crate::rotation::rules::Acct::of_fact("claude-code", &local);
    assert!(!crate::rotation::rules::standing::sendable(&a, NOW));
    assert!(crate::rotation::rules::standing::reachable(&a, NOW));

    assert_eq!(with_local(api.clone(), false), api, "不是本地号 ⇒ 照旧");
    let billed = with_settled(api, Some(Unusable::Billing));
    assert_eq!(
        with_local(billed, true).blocked.map(|b| b.why),
        Some(FactWhy::Billing),
        "上游说过的照它说"
    );
    let no_key = fact_with(None, Kind::Api, LoginState::NeedsKey, NOW, key_of);
    assert_eq!(
        with_local(no_key, true).blocked.map(|b| b.why),
        Some(FactWhy::Key),
        "没 key 先说需 key"
    );
    let sub = fact_with(None, Kind::Sub, LoginState::Ok, NOW, key_of);
    assert_eq!(with_local(sub.clone(), true), sub);
}
