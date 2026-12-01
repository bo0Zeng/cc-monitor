//! 发不发得出去：上游说的确定用不了只挡自动挑号、不挡用户点名；别的挡着的因两样都挡。

use super::*;
use crate::accounts::rotation::rules::{Barred, Past};
use crate::quota::facts::FactWhy;

const NOW: u64 = 1_800_000_000;

fn metered(why: FactWhy) -> Acct {
    Acct {
        agent: "claude-code".to_string(),
        id: "k".to_string(),
        api: true,
        windows: std::collections::BTreeMap::new(),
        refused_until: None,
        barred: Some(Barred { why, until: None }),
        read_at: None,
        past: Past::default(),
    }
}

/// ★ 余额用完 · key 不认：自动挑号发不出去、几点又发得出去说不出；用户点名照发得了（发出去上游会照实再说）。
#[test]
fn what_the_upstream_said_holds_auto_picks_but_not_a_named_one() {
    for why in [FactWhy::Billing, FactWhy::KeyRejected] {
        let a = metered(why);
        assert!(!sendable(&a, NOW), "{why:?}：自动挑号该挡着");
        assert!(reachable(&a, NOW), "{why:?}：用户点名该照发得了");
        assert_eq!(sendable_again(&a, NOW), None, "{why:?}：说不出几点");
        assert_eq!(reachable_again(&a, NOW), Some(NOW));
    }
}

/// ★ 本地号（key 表那一行接第三方端点又带模型名映射）：自动挑号不取、几点也说不出；用户点名（起会话 · 现在用 · 钉号）照用。
#[test]
fn a_local_model_account_is_only_used_when_named() {
    let a = metered(FactWhy::Local);
    assert!(!sendable(&a, NOW), "自动挑号不取本地号");
    assert!(reachable(&a, NOW), "点名照用");
    assert_eq!(sendable_again(&a, NOW), None, "自动挑号几点都不取");
}

/// 对照：缺 key（这台没有 key）两样都挡。
#[test]
fn a_missing_key_holds_both() {
    let a = metered(FactWhy::Key);
    assert!(!sendable(&a, NOW));
    assert!(!reachable(&a, NOW));
}
