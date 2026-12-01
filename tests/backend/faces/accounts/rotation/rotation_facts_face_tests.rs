//! `rotation-facts`：每个号此刻的事实，逐字段对得上；入参多一格 ⇒ `bad_args`。临时家目录、假凭据、不起中转。

use super::*;
use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};
use backend_accounts::quota::facts::{FactBlocked, FactWhy};
use backend_accounts::quota::ledger::{self, Ledger};
use backend_accounts::quota::show::LoginState;
use backend_accounts::relay::rotate::Hop;
use backend_accounts::rotation::{self, RotationStore};
use std::sync::Arc;

const NOW: u64 = 4_000_000_000;

fn home(tag: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("ccm-rotfacts-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let b = root.join("accts").join("b");
    std::fs::create_dir_all(&b).expect("mkdir");
    std::fs::write(
        b.join(".credentials.json"),
        "{\"claudeAiOauth\":{\"accessToken\":\"fake\",\"refreshToken\":\"fake-r\",\"expiresAt\":9999999999999}}",
    )
    .expect("creds");
    std::fs::write(
        b.join(".claude.json"),
        "{\"oauthAccount\":{\"accountUuid\":\"bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb\"}}",
    )
    .expect("identity");
    std::fs::create_dir_all(root.join("accts").join("c")).expect("mkdir");
    root
}

/// 账号库：b（有登录）· c（没登录）· api（按量号，key 表里有）。
fn ctx(root: &std::path::Path) -> crate::faces::accounts::rotation::rotation_face::Ctx {
    let accts = root.join("accts");
    crate::faces::accounts::rotation::rotation_face::Ctx {
        setup: Arc::new(backend_accounts::rotation::setup::uses::Setup::of(
            Arc::new(RotationStore::at(Some(root.join(rotation::FILE_NAME)))),
        )),
        hop: Hop::new(
            Arc::new(RotationStore::at(Some(root.join(rotation::FILE_NAME)))),
            Arc::new(Ledger::at(Some(root.join(ledger::FILE_NAME)))),
            Some(root.to_path_buf()),
            Arc::new(move |_| {
                Some(acct_core::AccountBook {
                    accounts: [("b", false), ("c", false), ("api", true)]
                        .iter()
                        .map(|(id, api)| {
                            backend_accounts::relay::rotate::test_support::book_row(
                                id,
                                Some(accts.join(id)),
                                *api,
                            )
                        })
                        .collect(),
                })
            }),
            backend_accounts::relay::rotate::HistoryPorts {
                live: Arc::new(Default::default),
                once: std::sync::Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            None,
        ),
        rows: Box::new(|_, a| {
            (a == "api").then_some(crate::faces::accounts::rotation::rotation_face::KeyRow::REACH)
        }),
    }
}

fn reading(used_5h: f64, refused: bool) -> QuotaReading {
    QuotaReading {
        status: Some(if refused {
            QuotaStatus::Rejected
        } else {
            QuotaStatus::Allowed
        }),
        refused,
        limiting: Some("five_hour".into()),
        resets_at: Some(NOW + 3_600),
        windows: vec![QuotaWindow {
            name: "five_hour".into(),
            used: Some(used_5h),
            resets_at: Some(NOW + 3_600),
            warned_at: None,
        }],
        overage: None,
    }
}

/// ★ 三个号各一种：b 有登录、5 小时用了 42%；c 没登录；api 按量号。号照账号库的先后。
#[test]
fn each_account_comes_back_with_its_facts_field_for_field() {
    let root = home("fields");
    let c = ctx(&root);
    let own = crate::platform::fs::Own::issue_data_at(&root);
    ledger::record_seen(
        &c.hop.quota,
        &own,
        None,
        "claude-code",
        "b",
        reading(0.42, false),
        NOW,
    );
    let got = facts_with(
        &c,
        &RotationFactsReq {
            agent: Some(crate::agents::AgentKind::new(
                crate::agents::claudecode::AGENT_KIND,
            )),
        },
        NOW,
        &crate::common::time::Tz::default(),
    )
    .expect("认得的 kind");
    assert_eq!(got.now, NOW);
    let names: Vec<&str> = got.accounts.iter().map(|f| f.account.as_str()).collect();
    assert_eq!(names, ["b", "c", "api"]);
    let b = &got.accounts[0];
    assert_eq!(
        (b.kind, b.login, &b.blocked),
        (
            backend_accounts::quota::facts::Kind::Sub,
            LoginState::Ok,
            &None
        )
    );
    // 读数里只有 5 小时那一窗 ⇒ 事实里只那一格（收到几窗列几窗）。
    assert_eq!(b.windows.len(), 1, "{:?}", b.windows);
    let w5 = &b.windows[0];
    assert_eq!((w5.key.as_str(), w5.span), ("5h", 18_000));
    assert!(w5.open);
    assert!((w5.used - 42.0).abs() < 1e-9, "{}", w5.used);
    assert_eq!(w5.resets, Some(NOW + 3_600));
    // 只给后端看的重置的字在后端的行上（不上线）。
    let row = |a: &str| (c.rows)("claude-code", a);
    let rows = c.hop.facts(
        "claude-code",
        &row,
        NOW,
        &crate::common::time::Tz::default(),
    );
    assert_eq!(rows[0].account, "b");
    assert!(
        rows[0].windows[0].resets_text.is_some(),
        "重置时刻带写好的字"
    );
    let cc = &got.accounts[1];
    assert_eq!(cc.login, LoginState::NeedsLogin);
    assert_eq!(
        cc.blocked,
        Some(FactBlocked {
            why: FactWhy::Login,
            until: None,
            text: copy_core::copy_text("acct.tag.login", &[]),
        })
    );
    let api = &got.accounts[2];
    assert_eq!(
        (api.kind, api.login, &api.blocked),
        (
            backend_accounts::quota::facts::Kind::Api,
            LoginState::Ok,
            &None
        )
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ★ 被拒又挡着：那一格说挡着的那一样（c 没登录 ⇒ 需登录；b 用满 ⇒ 用满），交给判的那一份（`Acct::of_fact`）两样都还原：
/// 用满那一窗重置之后 b 仍记着被拒（自动挑号不用），点名照发；c 仍需登录、也仍记着被拒。
#[test]
fn a_refused_account_that_is_also_blocked_says_the_block_and_keeps_both() {
    use backend_accounts::rotation::rules::{standing, Acct};
    let root = home("blocked-both");
    let c = ctx(&root);
    let own = crate::platform::fs::Own::issue_data_at(&root);
    let refused_until = NOW + 7_200;
    for a in ["b", "c"] {
        ledger::record_seen(
            &c.hop.quota,
            &own,
            None,
            "claude-code",
            a,
            reading(1.0, false),
            NOW,
        );
        ledger::record_seen(
            &c.hop.quota,
            &own,
            None,
            "claude-code",
            a,
            QuotaReading {
                status: Some(QuotaStatus::Rejected),
                refused: true,
                limiting: None,
                resets_at: Some(refused_until),
                windows: Vec::new(),
                overage: None,
            },
            NOW,
        );
    }
    let row = |a: &str| (c.rows)("claude-code", a);
    let rows = c.hop.facts(
        "claude-code",
        &row,
        NOW,
        &crate::common::time::Tz::default(),
    );
    let of = |a: &str| rows.iter().find(|f| f.account == a).expect("在").clone();
    let (b, cc) = (of("b"), of("c"));
    let why =
        |f: &backend_accounts::quota::facts::Fact| f.blocked.as_ref().map(|x| (x.why, x.until));
    assert_eq!(why(&b), Some((FactWhy::Used, Some(NOW + 3_600))), "{b:?}");
    assert_eq!(why(&cc), Some((FactWhy::Login, None)), "{cc:?}");
    let after = NOW + 3_601;
    let b = Acct::of_fact("claude-code", &b);
    assert!(!standing::sendable(&b, after), "被拒还没到期：自动挑号不用");
    assert!(standing::reachable(&b, after), "用满那一窗重置了：点名照发");
    let cc = Acct::of_fact("claude-code", &cc);
    assert!(!standing::reachable(&cc, after), "需登录照挡");
    assert_eq!(cc.refused_until, Some(refused_until));
    let _ = std::fs::remove_dir_all(&root);
}

/// ★ 被拒：原因 `refused`、几点恢复、那一句带写好的时刻；用到 100% ⇒ `used`。
#[test]
fn a_refused_or_used_up_account_says_why_and_until_when() {
    let root = home("blocked");
    let c = ctx(&root);
    let own = crate::platform::fs::Own::issue_data_at(&root);
    ledger::record_seen(
        &c.hop.quota,
        &own,
        None,
        "claude-code",
        "b",
        reading(0.5, true),
        NOW,
    );
    let got = facts_with(
        &c,
        &RotationFactsReq::default(),
        NOW,
        &crate::common::time::Tz::default(),
    )
    .unwrap();
    let b = got.accounts[0].blocked.clone().expect("被拒");
    assert_eq!((b.why, b.until), (FactWhy::Refused, Some(NOW + 3_600)));
    let at = crate::common::time::fmt_at(
        (NOW + 3_600) as i64,
        NOW as i64,
        &crate::common::time::Tz::default(),
    );
    assert_eq!(
        b.text,
        copy_core::copy_text("beRotation.fact.refused", &[("at", &at)])
    );
    // 被拒又用满：说真正挡住它的用满（被拒挡不住用户点名的号），到那一窗重置。
    ledger::record_seen(
        &c.hop.quota,
        &own,
        None,
        "claude-code",
        "b",
        reading(1.02, true),
        NOW,
    );
    let got = facts_with(
        &c,
        &RotationFactsReq::default(),
        NOW,
        &crate::common::time::Tz::default(),
    )
    .unwrap();
    let b = got.accounts[0].blocked.clone().expect("用满又被拒");
    assert_eq!((b.why, b.until), (FactWhy::Used, Some(NOW + 3_600)));
    ledger::record_seen(
        &c.hop.quota,
        &own,
        None,
        "claude-code",
        "b",
        reading(1.0, false),
        NOW + 1,
    );
    let got = facts_with(
        &c,
        &RotationFactsReq::default(),
        NOW + 1,
        &crate::common::time::Tz::default(),
    )
    .unwrap();
    let b = got.accounts[0].blocked.clone().expect("用满");
    assert_eq!(b.why, FactWhy::Used);
    let _ = std::fs::remove_dir_all(&root);
}

/// ★ 入参多一格 ⇒ 解不出（解入参那一步回 `bad_args`，不往下走）。登记表里的码 · 路由名当 `agent` 交来那两条读命令表 ⇒ `on_upper_tests`。
#[test]
fn it_refuses_fields_it_does_not_use() {
    assert!(
        serde_json::from_value::<RotationFactsReq>(serde_json::json!({"sid": "x"})).is_err(),
        "多一格该拒（解入参那一步回 bad_args）"
    );
}
