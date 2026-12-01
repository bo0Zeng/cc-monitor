//! `ask_account`：这条会话此刻用哪一家的哪个号问一句。号跟 `session-account` 成品同一判（[`account_of`]）；
//! 号是账号 0（裸起）· 不知道 ⇒ 号 `None`（那台本来那份登录）；认不出是哪一家 ⇒ 整个 `None`。

use super::ask_account_of;
use crate::faces::accounts::session_account_face::Facts;

fn claude() -> String {
    crate::agents::claudecode::AGENT_KIND.to_string()
}

fn route() -> String {
    crate::agents::claudecode::UPSTREAM.route_id.to_string()
}

#[test]
fn a_live_session_asks_with_the_account_its_process_runs_under() {
    let f = Facts {
        agent: claude(),
        alive: true,
        live: Some("work-2".into()),
        last: Some("old".into()),
        ..Default::default()
    };
    assert_eq!(ask_account_of(&f), Some((route(), Some("work-2".into()))));
}

#[test]
fn the_relay_s_current_account_wins_over_the_process_one() {
    let f = Facts {
        agent: claude(),
        rot: Some(("start".into(), "now".into())),
        alive: true,
        live: Some("work-2".into()),
        ..Default::default()
    };
    assert_eq!(ask_account_of(&f), Some((route(), Some("now".into()))));
}

#[test]
fn an_ended_session_asks_with_its_last_account() {
    let f = Facts {
        agent: claude(),
        alive: false,
        live: Some("work-2".into()),
        last: Some("w1".into()),
        ..Default::default()
    };
    assert_eq!(ask_account_of(&f), Some((route(), Some("w1".into()))));
}

#[test]
fn no_known_account_or_the_unnamed_one_asks_with_the_base_login() {
    let f = Facts {
        agent: claude(),
        ..Default::default()
    };
    assert_eq!(ask_account_of(&f), Some((route(), None)));
    let f = Facts {
        agent: claude(),
        last: Some(acct_core::BARE_ACCOUNT.into()),
        ..Default::default()
    };
    assert_eq!(ask_account_of(&f), Some((route(), None)));
}

#[test]
fn an_unknown_agent_answers_nothing() {
    assert_eq!(ask_account_of(&Facts::default()), None);
}
