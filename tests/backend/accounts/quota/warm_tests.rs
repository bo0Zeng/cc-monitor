//! 开窗：判完照事实挑要开窗的号（策略不交）——只挑订阅号 · 发得出去 · 5 小时窗没在计时的；同一个号 15 分钟内只发一次。
//! 判走后端的 `turn`（策略是一段 Rhai），发那一下只认号（[`Warm::claim`]），不起进程、不往真号发一句。

use super::*;
use crate::accounts::rotation::rules::code;
use crate::accounts::rotation::rules::decide::{self, Strategy, Verdict};
use crate::accounts::rotation::rules::{Acct, Member, Pool};
use crate::accounts::rotation::strategy::Fail;

const T: u64 = 1_800_000_000;
const AGENT: &str = "claude-code";

struct Script(code::Code);

impl Strategy for Script {
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        self.0.decide(pool)
    }
}

fn script(body: &str) -> Script {
    Script(code::compile(&format!("fn decide(pool) {{ {body} }}")).expect("编得过"))
}

fn acct(id: &str, api: bool, resets5h: Option<u64>) -> Acct {
    let mut a = Acct {
        agent: String::new(),
        id: id.into(),
        api,
        windows: Default::default(),
        refused_until: None,
        barred: None,
        read_at: None,
        past: Default::default(),
    };
    a.w("5h").resets = resets5h;
    a
}

fn judge(p: &Script, facts: &[Acct], t: u64) -> decide::Decision {
    decide::turn(&pool_of(facts, t), p)
}

/// 只有会话 `s`（开会话 · 在用的都是 an）一个成员的池子。
fn pool_of(facts: &[Acct], t: u64) -> Pool {
    Pool {
        accounts: facts.to_vec(),
        members: vec![Member {
            sid: "s".into(),
            start: "an".into(),
            current: "an".into(),
            ..Member::default()
        }],
        now: t,
        ..Pool::default()
    }
}

/// ★ an 窗关着 ⇒ 挑、发一句；q 窗开着 ⇒ 不挑；15 分钟内再判一次 ⇒ 不再发，过了 15 分钟又发。
#[test]
fn only_closed_windows_are_warmed_and_once_in_fifteen_minutes() {
    let p = script(r#"#{ plan: #{ s: ["an"] } }"#);
    let facts = [acct("an", false, None), acct("q", false, Some(T + 3600))];
    let d = judge(&p, &facts, T);
    assert_eq!(d.warm, ["an"]);
    let w = Warm::default();
    assert_eq!(w.claim(AGENT, &d.warm, T), ["an"], "头一次 ⇒ 发");
    let again = judge(&p, &facts, T + 600);
    assert_eq!(again.warm, ["an"], "判那一侧照事实挑");
    assert!(
        w.claim(AGENT, &again.warm, T + 600).is_empty(),
        "15 分钟内 ⇒ 不再发"
    );
    assert!(w.claim(AGENT, &again.warm, T + AGAIN - 1).is_empty());
    assert_eq!(
        w.claim(AGENT, &again.warm, T + AGAIN),
        ["an"],
        "过了 15 分钟 ⇒ 又发"
    );
    assert!(
        w.claim("codex", &again.warm, T + 1).len() == 1,
        "另一家的同名号另算"
    );
}

/// ★ 不挑的几种：按量号 · 被拒（发不出去）；重置时刻已过的窗算关着、挑。
#[test]
fn api_keys_and_refused_accounts_are_not_warmed() {
    let p = script(r#"#{ plan: #{ s: ["an"] } }"#);
    let mut r = acct("r", false, None);
    r.refused_until = Some(T + 600);
    let facts = [
        acct("an", false, Some(T + 60)),
        acct("k", true, None),
        r,
        acct("old", false, Some(T - 1)),
    ];
    assert_eq!(judge(&p, &facts, T).warm, ["old"]);
}

/// ★ 开窗不归策略：交回里带 `warm`（哪种形状都一样）不起作用，照事实挑。
#[test]
fn a_strategy_cannot_ask_for_a_warm() {
    let facts = [acct("an", false, None), acct("q", false, Some(T + 3600))];
    for body in [
        r#"#{ plan: #{ s: ["an"] }, warm: ["q"] }"#,
        r#"#{ plan: #{ s: ["an"] }, warm: "q" }"#,
        r#"#{ plan: #{ s: ["an"] }, warm: [] }"#,
    ] {
        let d = judge(&script(body), &facts, T);
        assert!(d.strategy_error.is_none(), "{body}");
        assert_eq!(d.warm, ["an"], "{body}");
    }
}

/// ★ 那一发回来了 ⇒ 记下回来的重置时刻；发出的时刻是认下的那一刻。
#[test]
fn a_landed_send_keeps_when_it_went_and_the_reset_it_brought() {
    let w = Warm::default();
    assert_eq!(w.sent(AGENT, "an"), None);
    w.claim(AGENT, &["an".to_string()], T);
    assert_eq!(
        w.sent(AGENT, "an"),
        Some(Sent {
            at: T,
            resets_at: None
        })
    );
    w.landed(AGENT, "an", Some(T + 5 * 3600));
    assert_eq!(
        w.sent(AGENT, "an"),
        Some(Sent {
            at: T,
            resets_at: Some(T + 5 * 3600)
        })
    );
}

/// ★ 那一发没成 ⇒ 当场放开（不占 15 分钟）、记下几点 · 为什么；不自动重发，下一次谁叫谁发。
/// 正在发的那一发照样挡着另一次；成了才占，成了之后「上次没成」那一条不再说。
#[test]
fn a_failed_send_does_not_hold_and_is_told_as_failed() {
    let w = Warm::default();
    let an = ["an".to_string()];
    assert_eq!(w.claim(AGENT, &an, T), ["an"]);
    assert!(w.claim(AGENT, &an, T + 1).is_empty(), "正在发 ⇒ 不另发一次");
    let why = Said::new("failed", "起不来").and_raw(Some("exit 1: boom"));
    w.failed(AGENT, "an", T + 30, &why);
    assert_eq!(
        w.last_failed(AGENT, "an"),
        Some(WarmFailed {
            at: T + 30,
            why: crate::common::cells::Words("起不来".into()),
            raw: Some("exit 1: boom".into()),
        })
    );
    assert_eq!(w.sent(AGENT, "an"), None, "没成的不当发过");
    assert_eq!(w.claim(AGENT, &an, T + 31), ["an"], "没成的不占：再叫就发");
    w.landed(AGENT, "an", Some(T + 5 * 3600));
    assert_eq!(w.last_failed(AGENT, "an"), None, "成了 ⇒ 不再说上次没成");
    assert!(w.claim(AGENT, &an, T + 60).is_empty(), "成了才占");
}

/// ★ 认下那一发怎么收场只记一处（`booked`；`kick` 与命令经 [`send_booked`] 交给它）：没成 ⇒ 回错照旧、那一本记下没成、不占。
/// 这一家没有「问一句」那一形 ⇒ 不起进程就没成，拿它当没成的那一发；回的错就是「问一句」那一句（开窗经它走）。
#[test]
fn a_send_that_fails_is_booked_as_failed() {
    let home = std::env::temp_dir().join(format!("ccm-warm-booked-{}", std::process::id()));
    let own = crate::platform::fs::Own::issue_data_at(&home);
    let acct = format!("booked-{}", std::process::id());
    assert_eq!(
        book().claim("nobody", std::slice::from_ref(&acct), T),
        [acct.clone()]
    );
    let err = send_booked("nobody", &acct, &own).expect_err("没有「问一句」那一形");
    assert_eq!(
        err,
        crate::history::ask_once::unsupported_among(crate::agents::REGISTRY, "nobody")
    );
    let f = book().last_failed("nobody", &acct).expect("记下没成");
    assert_eq!(f.why.0, err.said);
    assert_eq!(book().sent("nobody", &acct), None, "没成的不占");
}

/// 替身「问一句」收到的那一问（路由名 · 号 · 档 · 那一句 · 期限）。
type Asked = (
    String,
    Option<String>,
    crate::history::ask_once::Tier,
    String,
    crate::platform::child::Deadline,
);

fn asked_of(a: &crate::history::ask_once::AskOnce<'_>) -> Asked {
    (
        a.route.to_string(),
        a.account.map(str::to_string),
        a.tier,
        a.prompt.to_string(),
        a.deadline,
    )
}

/// ★ 开窗那一发只问「问一句」：交出去的是收到的路由名 · 点名的号 · 最便宜那一档 · 那一句 · 120 秒；账号 0 交 `None`（这台本来那一份登录）。
/// 成了 ⇒ 回额度账里那个号 5 小时窗的重置时刻（这台家里的额度账先垫一条还在计时的）；没成 ⇒ 错原样回。
#[test]
fn a_warm_asks_once_on_the_cheapest_tier_and_reads_the_5h_reset_back() {
    use crate::agents::{QuotaReading, QuotaWindow};
    use crate::history::ask_once::Tier;
    let d = test_home::scratch("warm-ask-once");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = super::super::ledger::Ledger::at(Some(super::super::ledger::path_under(&d)));
    let reset = crate::common::time::now_secs() + 3_600;
    super::super::ledger::record_seen(
        &l,
        &own,
        None,
        AGENT,
        "an",
        QuotaReading {
            status: None,
            refused: false,
            limiting: None,
            resets_at: None,
            windows: vec![QuotaWindow {
                name: "five_hour".into(),
                used: Some(0.1),
                resets_at: Some(reset),
                warned_at: None,
            }],
            overage: None,
        },
        crate::common::time::now_secs(),
    );
    let mut seen: Vec<Asked> = Vec::new();
    let got = send_by(AGENT, "an", &own, |a| {
        seen.push(asked_of(a));
        Ok("a".into())
    });
    assert_eq!(got, Ok(Some(reset)));
    let within = crate::platform::child::Deadline::secs(120);
    assert_eq!(
        seen,
        [(
            AGENT.to_string(),
            Some("an".to_string()),
            Tier::Cheap,
            "Reply with the single letter a.".to_string(),
            within
        )]
    );
    // 账号 0 ⇒ 交 `None`；没成 ⇒ 错原样回。
    let refused = crate::common::said::Said::new("failed", "x".to_string());
    let mut seen: Vec<Asked> = Vec::new();
    let got = send_by(AGENT, acct_core::BARE_ACCOUNT, &own, |a| {
        seen.push(asked_of(a));
        Err(refused.clone())
    });
    assert_eq!(got, Err(refused));
    assert_eq!(seen[0].1, None);
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 认号同轮换那一个谓词（`relay_route_core::account_ok`）：过不了路由段闸的 · 「没说是哪个号」那一段（`_`）都当入参不对，不起进程。
#[test]
fn an_account_id_rotation_would_refuse_is_bad_args() {
    let home = std::env::temp_dir().join(format!("ccm-warm-ids-{}", std::process::id()));
    let own = crate::platform::fs::Own::issue_data_at(&home);
    for bad in ["_", "", "../x", "a/b"] {
        let req = QuotaWarmReq {
            agent: crate::agents::AgentKind::new("claude"),
            account: bad.into(),
        };
        let err = answer(&req, &own, T).expect_err(bad);
        assert_eq!(
            cmd_wire::failed::Failed::code_or_fallback(err.code.clone()),
            "bad_args",
            "{bad:?}"
        );
    }
}

/// ★ 开窗回的 5 小时重置时刻照事实的证据取窗口（[`crate::accounts::quota::facts::current`] ＋ `pick`，过了重置的不回）：
/// 过了自己的重置时刻 ⇒ 不回；没过 ⇒ 照它回；最近一份报用量没列的不回。
#[test]
fn the_5h_reset_after_a_warm_is_taken_like_the_facts_take_it() {
    use crate::agents::{QuotaReading, QuotaWindow};
    let reading = |names: &[(&str, u64)]| QuotaReading {
        status: None,
        refused: false,
        limiting: None,
        resets_at: None,
        windows: names
            .iter()
            .map(|(n, r)| QuotaWindow {
                name: (*n).to_string(),
                used: Some(0.1),
                resets_at: Some(*r),
                warned_at: None,
            })
            .collect(),
        overage: None,
    };
    let l = super::super::ledger::Ledger::at(None);
    let own = crate::platform::fs::Own::for_tests();
    let rec = |r: QuotaReading, at: u64| {
        super::super::ledger::record_seen(&l, &own, None, AGENT, "q", r, at);
    };
    rec(
        reading(&[("five_hour", T + 1_000), ("seven_day", T + 90_000)]),
        T,
    );
    rec(reading(&[("seven_day", T + 90_000)]), T + 600);
    assert_eq!(resets_5h(&l, AGENT, "q", T + 900), Some(T + 1_000));
    assert_eq!(resets_5h(&l, AGENT, "q", T + 2_000), None);
    // 最近一份报用量是全集：它只列周窗 ⇒ 比它早的回包头里还在计时的 5 小时也不回。
    let d = test_home::scratch("warm-usage-set");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = super::super::ledger::Ledger::at(Some(d.join(super::super::ledger::FILE_NAME)));
    super::super::ledger::record_seen(
        &l,
        &own,
        None,
        AGENT,
        "q",
        reading(&[("five_hour", T + 9_000), ("seven_day", T + 90_000)]),
        T,
    );
    super::super::ledger::record_probe(
        &l,
        &own,
        AGENT,
        "q",
        reading(&[("seven_day", T + 90_000)]).windows,
        T + 600,
    )
    .expect("落得下");
    assert_eq!(resets_5h(&l, AGENT, "q", T + 900), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 「问一句」交上来的每个码都在开窗的码表里，照原样回：回话读不懂 ⇒ `unreadable`，不落 `failed`。
#[test]
fn every_ask_once_code_comes_back_as_itself() {
    use crate::wire::typed::Codes as _;
    for code in [
        "child_timed_out",
        "failed",
        "io_failed",
        "unsupported",
        "unreadable",
    ] {
        let got =
            crate::wire::typed::of_fail(Said::new(code, "那一句"), WarmErr::NotSent).into_said();
        assert_eq!(got.code.as_deref(), Some(code), "{code} 没照原样回");
        assert_eq!(got.said, "那一句");
    }
}
