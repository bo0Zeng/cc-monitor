//! `outcome {cmd, key}`：按编号问结局（结局不明时去问主人的那条路）。问的是收到它的那一台自家那份结局簿
//! （[`super::ask`]）；发起方照原命令发给的那一台问。纯读，阻塞档（读盘 · 试攥一下锁）。
//! 这里住入参 · 回包 · 码与本体 [`answer`]；标记类型与登记行在 sessions 的帧面（`faces/sessions/outcome_face.rs`）。

use crate::common::said::Said;
use crate::wire::typed;

/// `outcome` 的入参：哪条命令 · 发起方铸的哪个编号。还没有 Rust 客户端（壳 · 手机）问它，入参回包住这里（同 `conn.rs` 那几条）；
/// 哪一端要问了再挪进 `cmd-wire`。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct OutcomeReq {
    /// 原命令的线上名（如 `bus-send`）。
    pub cmd: String,
    /// 发起方铸的那个编号（原命令入参里带键的那一格）。
    pub key: String,
}

/// `outcome` 的回包：按 `state` 分四态。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OutcomeReply {
    /// 做了：原命令那一回的回包原样 ＋ 主人记下那一刻（UNIX 毫秒，主人的钟）。
    Done {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        reply: serde_json::Value,
        #[cfg_attr(any(test, feature = "ts"), ts(rename = "atMs", type = "number"))]
        at_ms: i64,
    },
    /// 主人这里没有这个编号做成的结局（没见过 · 过了保留期 · 没做成）：再交无害。
    Unseen,
    /// 同号那一趟正在跑：稍后再问。
    Doing,
    /// 断在半路（主人重启前没跑完，做没做主人也说不清）：冷读主人那一份，不重交。
    Cut,
}

typed::codes! {
    /// `outcome` 的码。
    pub enum OutcomeErr {
        /// 编号或命令名不合值域。
        BadKey = "bad_key",
        /// 那一格读不出来（坏了 · 比这一版新）。
        Failed = "io_failed",
    }
}

/// 本体（判据注入此刻）：`outcome` 的处理器（`faces/sessions/outcome_face.rs`）照这台的钟调它。
pub fn answer(
    own: &crate::platform::Own,
    req: &OutcomeReq,
    now_ms: i64,
) -> Result<OutcomeReply, OutcomeErr> {
    let asked = super::ask(own, &req.cmd, &req.key, now_ms).map_err(err)?;
    Ok(match asked {
        super::Asked::Done { reply, at_ms } => OutcomeReply::Done { reply, at_ms },
        super::Asked::Unseen => OutcomeReply::Unseen,
        super::Asked::Doing => OutcomeReply::Doing,
        super::Asked::Cut => OutcomeReply::Cut,
    })
}

fn err(s: Said) -> OutcomeErr {
    match s.code.as_deref() {
        Some("bad_key") => OutcomeErr::BadKey(s),
        _ => OutcomeErr::Failed(s),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/wire/outcome/ask_tests.rs"]
mod tests;
