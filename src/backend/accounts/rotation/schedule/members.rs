//! 成员 · 一次性会话 · 池外负载：池子里有谁、`away` 怎么算，都只在这里。

use crate::accounts::rotation::rules::book::{Book, Join, PoolId, Session};
use crate::accounts::rotation::rules::{Acct, Member, WinState};
use std::collections::BTreeSet;

/// ★ 一个池子的成员（唯一一处）：活着（宿主递进来的活会话表；正在要号的那一条恒算活着）∧ 不是一次性会话 ∧
/// 本机池 ⇒ 这一家、账本里进本机池的；单人池 ⇒ 只那一条、它还是自己一份。照会话 id 的先后。
/// 隐藏的长会话照常是成员；`--no-rotation` 起的（不轮换）· 选了自己一份的都不是本机池的成员。
pub(crate) fn of<'a>(
    book: &'a Book,
    pool: &PoolId,
    live: &BTreeSet<String>,
    asking: &str,
    guest: &dyn Fn(&str) -> bool,
) -> Vec<(&'a String, &'a Session)> {
    book.sessions
        .iter()
        .filter(|(sid, s)| {
            let mine = match pool {
                PoolId::Machine(agent) => s.agent == *agent && s.pool == Some(Join::Machine),
                PoolId::Own(own) => *sid == own && matches!(s.pool, Some(Join::Own(_))),
            };
            mine && (live.contains(sid.as_str()) || sid.as_str() == asking) && !guest(sid)
        })
        .collect()
}

/// 账本里的一条 ⇒ 池里的成员（量出来的那几样另填）。
pub(crate) fn member_of(sid: &str, s: &Session) -> Member {
    Member {
        sid: sid.to_string(),
        start: s.start.clone(),
        current: s.current.clone(),
        since: s.since,
        last_voluntary: s.last_voluntary,
        temp: s.temp.clone(),
        off: s.off.clone(),
        ..Member::default()
    }
}

/// ★ 池外负载 `away`（每号每窗，点 / 分；唯一一处）：那一窗额度账量出的总用速 − 本池成员此刻在它上面的用速（按那一窗的
/// 「1% ≈ 多少」折点）。别的机器 · 本台不进池子的会话都落在里面。量不到总用速 · 1% ≈ 多少 · 窗没在计时 ⇒ 空。
pub(crate) fn fill_away(agent: &str, accounts: &mut [Acct], members: &[Member]) {
    for x in accounts.iter_mut().filter(|x| x.agent == agent) {
        let id = x.id.clone();
        for w in x.windows.values_mut() {
            w.away = match (w.state, w.load, w.per_pct.filter(|t| *t > 0)) {
                (WinState::Open, Some(total), Some(tpp)) => {
                    let here: f64 = members
                        .iter()
                        .filter(|m| m.current == id)
                        .filter_map(|m| m.me.pace)
                        .map(|p| p / tpp as f64)
                        .sum();
                    Some((total - here).max(0.0))
                }
                _ => None,
            };
        }
    }
}
