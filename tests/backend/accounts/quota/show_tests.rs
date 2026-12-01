//! 额度显示态：每一态一条（假额度账 ＋ 假时钟）；「快满」落 80%（线是策略的设置，后端说不出「到线」）；数旧照窗长十分之一的边界两侧各一条；订阅标识不含原值。

use super::*;
use crate::agents::{QuotaOverage, QuotaReading, QuotaStatus, QuotaWindow};

const NOW: u64 = 1_800_000_000;
const LATER: u64 = NOW + 3_600;
const EARLIER: u64 = NOW - 60;

fn slot(w: &str) -> Option<&'static str> {
    crate::agents::claudecode::quota::slot_of(w)
}

fn win(name: &str, used: f64, resets_at: u64) -> QuotaWindow {
    QuotaWindow {
        name: name.into(),
        used: Some(used),
        resets_at: Some(resets_at),
        warned_at: None,
    }
}

/// 一份订阅号的快照：5h 用 `used_5h`、7d 两个窗口（取用得多的那个）。
fn sub(used_5h: f64, resets_5h: u64) -> QuotaReading {
    QuotaReading {
        status: Some(QuotaStatus::Allowed),
        refused: false,
        limiting: Some("five_hour".into()),
        resets_at: Some(resets_5h),
        windows: vec![
            win("five_hour", used_5h, resets_5h),
            win("seven_day", 0.41, NOW + 5 * 86_400),
            win("seven_day_overage_included", 0.12, NOW + 5 * 86_400),
        ],
        overage: None,
    }
}

fn facts(kind: Kind) -> Facts {
    Facts {
        kind,
        login: LoginState::Ok,
        retry_at: None,
    }
}

fn state_of(r: &QuotaReading, kind: Kind) -> QuotaState {
    show(Some(&obs(r, NOW)), facts(kind), NOW, &slot).state
}

/// ★ 每一态各一条。
#[test]
fn every_state_comes_out_of_its_own_facts() {
    assert_eq!(
        show(None, facts(Kind::Sub), NOW, &slot).state,
        QuotaState::Unseen
    );
    assert_eq!(state_of(&sub(0.63, LATER), Kind::Sub), QuotaState::Ok);
    assert_eq!(state_of(&sub(0.86, LATER), Kind::Sub), QuotaState::Near);
    let mut refused = sub(1.0, LATER);
    refused.refused = true;
    refused.status = Some(QuotaStatus::Rejected);
    assert_eq!(state_of(&refused, Kind::Sub), QuotaState::Refused);
    let mut overage = sub(1.0, LATER);
    overage.status = Some(QuotaStatus::Rejected);
    overage.overage = Some(QuotaOverage {
        status: Some(QuotaStatus::Allowed),
        resets_at: None,
        disabled: None,
        in_use: true,
    });
    assert_eq!(state_of(&overage, Kind::Sub), QuotaState::OverageInUse);
    assert_eq!(
        state_of(&sub(0.63, EARLIER), Kind::Sub),
        QuotaState::ResetSinceSeen,
        "按钮那个窗口看到之后已重置"
    );
    refused.resets_at = Some(EARLIER);
    assert_eq!(
        state_of(&refused, Kind::Sub),
        QuotaState::Near,
        "被拒到的那一刻已过、窗口还没重置 ⇒ 不再画被拒，照窗口的数判"
    );
    let mut over = sub(1.0, EARLIER);
    over.refused = true;
    over.resets_at = Some(EARLIER);
    assert_eq!(
        state_of(&over, Kind::Sub),
        QuotaState::ResetSinceSeen,
        "被拒到的那一刻与卡着的窗口都已过"
    );
    // 按量号：没有分窗口的数；被拒照它说的回来时刻。
    let mut api_refused = QuotaReading {
        status: None,
        refused: true,
        limiting: None,
        resets_at: Some(LATER),
        windows: Vec::new(),
        overage: None,
    };
    let s = show(Some(&obs(&api_refused, NOW)), facts(Kind::Api), NOW, &slot);
    assert_eq!(
        (s.state, s.limiting, s.slots.len()),
        (QuotaState::Refused, None, 0)
    );
    // 说不出回来时刻的旧账（适配层今天不再出这一形）⇒ 不算被拒，与轮换同一个判法。
    api_refused.resets_at = None;
    assert_eq!(state_of(&api_refused, Kind::Api), QuotaState::Ok);
}

/// ★ 数旧 ＝ 有一窗陈了：没到重置的窗没新读数超过它窗长的十分之一（5h 窗恰好 30 分钟不旧、多一秒就旧；
/// 5h 窗过了重置（`Closed` 先、不标陈）⇒ 照周窗的 16 小时 48 分）；与态叠着出。
#[test]
fn stale_is_a_window_past_a_tenth_of_its_span() {
    let r = sub(0.63, NOW + 7_200);
    let at =
        |r: &QuotaReading, dt: u64| show(Some(&obs(r, NOW)), facts(Kind::Sub), NOW + dt, &slot);
    assert!(!at(&r, 30 * 60).stale);
    let s = at(&r, 30 * 60 + 1);
    assert!(s.stale);
    assert_eq!(s.state, QuotaState::Ok);
    let lapsed = sub(0.63, NOW + 600);
    assert!(
        !at(&lapsed, 3_600).stale,
        "5h 已过重置、周窗 1 小时没新读数 ⇒ 不旧"
    );
    assert!(!at(&lapsed, 16 * 3_600 + 48 * 60).stale);
    assert!(at(&lapsed, 16 * 3_600 + 48 * 60 + 1).stale);
}

/// 每窗取整、只出语义位；同一语义位取用得多的那个；按钮的窗口照回包说的那个。
#[test]
fn slots_are_rounded_and_named_by_their_semantic_position() {
    let s = show(
        Some(&obs(&sub(0.625, LATER), NOW)),
        facts(Kind::Sub),
        NOW,
        &slot,
    );
    assert_eq!(s.limiting.as_deref(), Some("5h"));
    assert_eq!(
        s.slots,
        vec![
            SlotShow {
                slot: "5h".into(),
                pct: Some(63),
                resets_at: Some(LATER),
                full: false,
                text: Words::default(),
                tone: crate::common::cells::Tone::Plain,
                per_pct_text: None,
                window: "five_hour".into(),
            },
            SlotShow {
                slot: "7d".into(),
                pct: Some(41),
                resets_at: Some(NOW + 5 * 86_400),
                full: false,
                text: Words::default(),
                tone: crate::common::cells::Tone::Plain,
                per_pct_text: None,
                window: "seven_day".into(),
            },
        ]
    );
}

/// ★ 用满与被拒分开：用到 100%、未重置才 `full`；被拒而没用满（短时限流）不 `full`；99.6% 取整成 100 也不算用满；窗口重置过了不算。
#[test]
fn full_is_a_window_at_a_hundred_not_a_refusal() {
    let full_of = |used: f64, resets: u64, refused: bool| {
        let mut r = sub(used, resets);
        r.refused = refused;
        r.resets_at = Some(LATER);
        show(Some(&obs(&r, NOW)), facts(Kind::Sub), NOW, &slot).slots[0].clone()
    };
    let s = full_of(1.0, LATER, true);
    assert_eq!((s.full, full_of(1.0, LATER, true).pct), (true, Some(100)));
    assert!(full_of(1.03, LATER, false).full, "用满不看被拒没有");
    let s = full_of(0.58, LATER, true);
    assert_eq!((s.full, s.pct), (false, Some(58)), "被拒而没用满");
    let s = full_of(0.996, LATER, false);
    assert_eq!((s.full, s.pct), (false, Some(100)));
    assert!(!full_of(1.0, EARLIER, false).full, "窗口已重置");
    let wire = serde_json::to_value(full_of(1.0, LATER, true).wire()).expect("json");
    assert_eq!(wire["full"], true);
    assert!(
        serde_json::to_value(full_of(0.5, LATER, false).wire())
            .expect("json")
            .get("full")
            .is_none(),
        "没用满 ⇒ 缺"
    );
}

/// 一份账：5h 用 30%、7d 两个窗口（`seven_day` 40% · `seven_day_opus` 85%），5h 与 opus 量过「1% ≈ 多少」。
fn observed() -> crate::accounts::quota::ledger::Observed {
    use crate::accounts::quota::ledger::{Observed, PerPct};
    let mut r = sub(0.3, LATER);
    r.windows = vec![
        win("five_hour", 0.3, LATER),
        win("seven_day", 0.4, LATER + 86_400),
        win("seven_day_opus", 0.85, LATER + 86_400),
    ];
    Observed {
        agent: "claude".into(),
        account: "a".into(),
        seen_at: NOW,
        reading: r,
        windows_seen: Default::default(),
        trend: Default::default(),
        per_pct: [
            (
                "five_hour".to_string(),
                PerPct {
                    tokens: 2_100_000,
                    at: NOW,
                },
            ),
            (
                "seven_day_opus".to_string(),
                PerPct {
                    tokens: 25_000,
                    at: NOW,
                },
            ),
        ]
        .into(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    }
}

/// ★ 语义位取哪个窗口与事实同一个挑法：用得多的那个已经重置 ⇒ 取还在计时的那个，用满也不照重置前的数判。
#[test]
fn a_slot_takes_the_live_window_not_one_already_reset() {
    let o = observed();
    let mut r = o.reading.clone();
    r.windows[2].used = Some(1.0);
    r.windows[2].resets_at = Some(EARLIER);
    let sh = show(Some(&obs(&r, o.seen_at)), facts(Kind::Sub), NOW, &slot);
    let s = &sh.slots[1];
    assert_eq!(
        (s.window.as_str(), s.pct, s.full),
        ("seven_day", Some(40), false)
    );
}

/// ★ 出口造线上那一下逐格照搬：后端的行每一格填不同的值，造出来的线上显示态与逐格写出的那一份相等（只给后端看的几格不带过去）。
#[test]
fn the_wire_show_carries_each_cell_from_the_row() {
    use cmd_wire::accounts::quota::Source;
    let w = |s: &str| Some(Words(s.into()));
    let row = QuotaShow {
        kind: Kind::Sub,
        state: QuotaState::Near,
        stale: true,
        unread: None,
        limiting: Some("7d".into()),
        slots: vec![SlotShow {
            slot: "5h".into(),
            pct: Some(41),
            resets_at: Some(LATER),
            full: true,
            text: Words("text".into()),
            tone: Tone::Warn,
            per_pct_text: w("per"),
            window: "five_hour".into(),
        }],
        login: LoginState::NeedsKey,
        windows: vec![WindowShow {
            name: "seven_day".into(),
            key: Some("7d".into()),
            pct: Some(42),
            resets_at: Some(LATER + 1),
            resets_at_text: w("后端那一格"),
            resets_at_rel_text: w("wrel"),
            seen_at: EARLIER,
            from: Source::Usage,
            tokens_per_pct: Some(25_000),
            per_pct_text: w("wper"),
            lapsed: Some(Lapsed::NotRead),
            full: true,
            near: true,
            tone: Tone::Fail,
            row: Some(2),
        }],
        usage: Usage {
            text: Words("usage".into()),
            ..Usage::default()
        },
    };
    let want = cmd_wire::accounts::quota::QuotaShow {
        kind: Kind::Sub,
        state: QuotaState::Near,
        stale: true,
        slots: vec![cmd_wire::accounts::quota::SlotShow {
            slot: "5h".into(),
            pct: Some(41),
            resets_at: Some(LATER),
            full: true,
            text: Words("text".into()),
            tone: Tone::Warn,
            per_pct_text: w("per"),
        }],
        login: LoginState::NeedsKey,
        windows: vec![cmd_wire::accounts::quota::WindowShow {
            name: "seven_day".into(),
            key: Some("7d".into()),
            pct: Some(42),
            resets_at: Some(LATER + 1),
            from: Source::Usage,
            tokens_per_pct: Some(25_000),
            per_pct_text: w("wper"),
            tone: Tone::Fail,
            row: Some(2),
        }],
        usage: Usage {
            text: Words("usage".into()),
            ..Usage::default()
        },
    };
    assert_eq!(row.wire(), want);
}

/// 额度账上的一条：Claude 那一家的号 `a`，这份快照在 `at` 看到（每窗都是那一刻）。
fn obs(r: &QuotaReading, at: u64) -> crate::accounts::quota::ledger::Observed {
    crate::accounts::quota::ledger::Observed {
        agent: "claude-code".into(),
        account: "a".into(),
        seen_at: at,
        reading: r.clone(),
        windows_seen: Default::default(),
        trend: Default::default(),
        per_pct: Default::default(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    }
}

/// ★ 数旧照每窗自己最后一次读数：只带 5h 的回包头一直刷着（整条账的时刻是新的），周窗 17 小时没新读数 ⇒ 陈；
/// 周窗 16 小时前读过 ⇒ 不陈。
#[test]
fn stale_goes_by_each_windows_own_last_reading() {
    use crate::accounts::quota::ledger::{Source, WindowSeen};
    let r = sub(0.2, NOW + 17 * 3_600 + 7_200);
    let at = |week_seen: u64| {
        let mut o = obs(&r, NOW + 17 * 3_600);
        for w in ["seven_day", "seven_day_overage_included"] {
            o.windows_seen.insert(
                w.into(),
                WindowSeen {
                    at: week_seen,
                    from: Source::Headers,
                },
            );
        }
        show(Some(&o), facts(Kind::Sub), NOW + 17 * 3_600, &slot).stale
    };
    assert!(at(NOW), "周窗 17 小时没新读数");
    assert!(!at(NOW + 3_600), "周窗 16 小时前读过");
}

/// ★ 窗长照那一家的窗口键读（不只认 5h · 7d 两个语义位）：Codex 的 30 天窗（`43200m`）3 天没新读数不陈、多一秒就陈。
#[test]
fn a_30_day_window_goes_stale_after_three_days() {
    let r = QuotaReading {
        status: Some(QuotaStatus::Allowed),
        refused: false,
        limiting: None,
        resets_at: Some(NOW + 20 * 86_400),
        windows: vec![win("43200m", 0.3, NOW + 20 * 86_400)],
        overage: None,
    };
    let mut o = obs(&r, NOW);
    o.agent = "codex".into();
    let at = |dt: u64| show(Some(&o), facts(Kind::Sub), NOW + dt, &slot).stale;
    assert!(!at(3 * 86_400));
    assert!(at(3 * 86_400 + 1));
}

/// ★ 重置后没读到的那一窗是「未读到」，不说「已重置」；读数没跟上 ⇒ `unread` 带这号最后读到的时刻与为什么
/// （号需登录 ⇒ 需登录，压过账上那一记；否则照账上那一记）；都正常 ⇒ 没有。
#[test]
fn a_window_not_read_after_its_reset_is_unread_and_says_why() {
    use crate::accounts::quota::ledger::{RereadMiss, RereadWhy};
    let key = |w: &str| crate::agents::claudecode::quota::key_of(w);
    let r = sub(0.9, EARLIER - 600);
    let mut o = obs(&r, EARLIER - 3_600);
    o.reread_failed.insert("five_hour".into(), EARLIER - 600);
    o.reread_miss = Some(RereadMiss {
        at: EARLIER,
        tries: 1,
        why: RereadWhy::Unreachable,
    });
    let shown = |login: LoginState| {
        let mut sh = show(
            Some(&o),
            Facts {
                login,
                ..facts(Kind::Sub)
            },
            NOW,
            &slot,
        );
        sh.windows = windows_of_with(&o, &key, NOW, true);
        sh
    };
    let sh = shown(LoginState::Ok);
    let five = sh
        .windows
        .iter()
        .find(|w| w.name == "five_hour")
        .expect("5h");
    assert_eq!(five.lapsed, Some(Lapsed::NotRead));
    assert_eq!(
        unread(&o, &sh, NOW),
        Some(Lagging {
            since: EARLIER - 3_600,
            why: Some(RereadWhy::Unreachable)
        })
    );
    let sh = shown(LoginState::NeedsLogin);
    assert_eq!(
        unread(&o, &sh, NOW).and_then(|u| u.why),
        Some(RereadWhy::Login)
    );
    // 读数正常（没陈、没有重置后没读到的窗）⇒ 没有那一句。
    let fresh = obs(&sub(0.2, NOW + 3_600), NOW);
    let mut sh = show(Some(&fresh), facts(Kind::Sub), NOW, &slot);
    sh.windows = windows_of_with(&fresh, &key, NOW, true);
    assert_eq!(unread(&fresh, &sh, NOW), None);
}
