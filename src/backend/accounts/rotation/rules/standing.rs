//! 事实上发不发得出去（后端唯一认的「能不能用」）：没被拒 · 登录 · key · 超额不挡 ·（订阅号）这号有的每一窗都没用到 100。
//! 上限、软硬这些「想不想用」都在策略里（积木库 `src/shared/accounts/rotation/lib.rhai`）。

use super::{Acct, Win};

/// 这一刻一窗的用量（重置时刻过了 ⇒ 0）。
pub(crate) fn used_now(w: &Win, t: u64) -> f64 {
    match w.resets {
        Some(r) if r <= t => 0.0,
        _ => w.used,
    }
}

/// 这一刻某号某窗的用量（这号没有这一窗 ⇒ 0）。
pub(crate) fn used_at(a: &Acct, key: &str, t: u64) -> f64 {
    a.win(key).map_or(0.0, |w| used_now(w, t))
}

/// ★ 用户点名的号照发得了（唯一一处：「现在用」· 钉住的号 · 拖出来的先后照它）：同 [`sendable`]，只是本地记的被拒到几点不挡 ——
/// 那是上游上一回说的，只给自动挑号当参考；发出去上游会照实再说一遍、额度账跟着记。
/// 上游上一回说的确定用不了（余额用完 · key 不认）· 本地号同被拒一样只挡自动挑号（[`named_only`]）。
pub fn reachable(a: &Acct, t: u64) -> bool {
    !a.barred
        .is_some_and(|b| !named_only(b) && b.until.is_none_or(|u| u > t))
        && (a.api || full_at(a, t).next().is_none())
}

/// 挡着的这一因只挡自动挑号、不挡用户点名：上游上一回说的确定用不了（余额用完 · key 不认：点名照发、上游会照实再说一遍）·
/// 本地号（只在用户点名时用）。
fn named_only(b: super::Barred) -> bool {
    use crate::quota::facts::FactWhy;
    matches!(
        b.why,
        FactWhy::Billing | FactWhy::KeyRejected | FactWhy::Local
    )
}

/// ★ 用满的唯一判法：一窗此刻的用量（0–100，已重置的算 0）到了 100。显示那一侧（`show.rs`）也问这一处。
pub fn used_up(pct: f64) -> bool {
    pct >= 100.0
}

/// 此刻用满的那几窗（照窗长从短到长）。
pub(crate) fn full_at(a: &Acct, t: u64) -> impl Iterator<Item = (&String, &Win)> {
    let mut v: Vec<(&String, &Win)> = a
        .windows
        .iter()
        .filter(|(_, w)| used_up(used_now(w, t)))
        .collect();
    v.sort_by_key(|(_, w)| w.span);
    v.into_iter()
}

/// ★ 事实上发得出去（唯一一处）：事实的 `blocked` · `quota-read` 的「可发」· 判 · 推演都照它。
pub fn sendable(a: &Acct, t: u64) -> bool {
    reachable(a, t)
        && a.refused_until.is_none_or(|u| u <= t)
        && !a
            .barred
            .is_some_and(|b| named_only(b) && b.until.is_none_or(|u| u > t))
}

/// 不再用它时几点又发得出去（被拒到期 · 挡着的到期 · 用满的那一窗重置）；说不出 ⇒ 空。
pub(crate) fn sendable_again(a: &Acct, t: u64) -> Option<u64> {
    again(a, t, sendable)
}

/// 几点又照发得了（[`reachable`]：挡着的到期 · 用满的那一窗重置；本地记的被拒到几点不算）；说不出 ⇒ 空。
pub(crate) fn reachable_again(a: &Acct, t: u64) -> Option<u64> {
    again(a, t, reachable)
}

/// 从 `t` 起头一个 `ok` 成立的时刻：此刻 · 被拒到期 · 挡着的到期 · 各窗重置里取。
fn again(a: &Acct, t: u64, ok: fn(&Acct, u64) -> bool) -> Option<u64> {
    if ok(a, t) {
        return Some(t);
    }
    let mut cands: Vec<u64> = Vec::new();
    cands.extend(a.refused_until.filter(|u| *u > t));
    cands.extend(a.barred.and_then(|b| b.until).filter(|u| *u > t));
    cands.extend(
        a.windows
            .values()
            .filter_map(|w| w.resets)
            .filter(|x| *x > t),
    );
    cands.sort_unstable();
    cands.into_iter().find(|at| ok(a, *at))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/standing_tests.rs"]
mod tests;
