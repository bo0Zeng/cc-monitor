//! 额度：账号域里用量的唯一住址（额度账）· 探 · 开窗。满了换号的规则（轮换）住隔壁 `rotation/`。
//!
//! 用量只记在额度账这一处；同一种事实两个来源：中转经手的回包头（读法住适配层，[`crate::agents::quota_read_of`]）·
//! 官方客户端报的用量（帧命令 `quota-probe`，本体 [`probe`]，读法同住适配层，[`crate::agents::usage_of`]）。

pub mod facts;
pub mod ledger;
pub mod name_words;
pub mod probe;
pub mod reread;
pub mod show;
pub mod spend;
pub mod warm;

/// 重置时刻之后再等这么久才当它换过窗（上游换窗按整点 / 十分对齐，留余量）：开窗那一判与到点重读都照它。
pub const RESET_MARGIN_S: u64 = 60;

/// ★ 派生事实「已重置、未计时」的唯一判法：这个窗口（或卡着的那一处）说的重置时刻已经过了 ⇒ 之后没再看到它，
/// 上次的数不再作数（用量当 0、窗口没开）。说不出几点重置 ⇒ 不算（还在那一期里）。
pub(crate) fn reset_since_seen(resets_at: Option<u64>, now: u64) -> bool {
    resets_at.is_some_and(|t| t <= now)
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/quota/layer_guard.rs"]
mod layer_guard;
