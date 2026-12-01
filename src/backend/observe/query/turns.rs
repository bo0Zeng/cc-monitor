//! `history-turns`：一轮的摘要，从扫描图上切一页；还没收尾的最后一轮由调用方按此刻的会话事实补字。

use super::locate;
use super::{jlen, Pager};

/// `history-turns` 的入参。
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryTurnsReq {
    /// jsonl 路径（围栏同 `history-read`）。
    pub path: String,
    /// 从这个字节起扫（缺 ⇒ 0；续取传还在跑的那一轮的 `at`）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub from: Option<u64>,
    /// 任一字节：从包着它的那一轮起（只拉了记录后半截的一端拿已拉到的最上面那一行问）；与 `from` 都给以它为准。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub cover: Option<u64>,
    /// 只出开头在这个字节之前的轮（缺 ⇒ 到文件尾）；截在这里 ⇒ 没有下一页、`end` ＝ 它。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub to: Option<u64>,
    /// 可选：一页最多几轮（一页另有字节上限 `REPLY_PAGE_BYTES`，先到哪个算哪个）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub limit: Option<u64>,
}

/// `history-turns` 的回包。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct HistoryTurns {
    /// 起点字节（＝ 请求的 `from`；问的是 `cover` ⇒ 包着它的那一轮的 `at`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    /// 这一页管到哪个字节（有下一页 ⇒ ＝ `next`；最后一页 ⇒ 最后一个完整行的末字节，残尾不计）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub end: u64,
    /// 下一页从哪个字节起（＝ 下一页第一轮的 `at`）；没有下一页 ⇒ `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub next: Option<u64>,
    /// 这一段里的每一轮，文件序；`startText` 是看的那一台钟上的 `HH:MM`（界面照抄；解不出 ⇒ 空串）。
    pub turns: Vec<crate::observe::recognize::turns::TurnRow>,
    /// 答出这一页那一刻（答的那一台的钟，毫秒）：`history-turns` 答那一下盖；本机后端把别台的这一页转回来那一下照它把过程行右端那一截
    /// （`folds[].span`）换成本机起点、去掉它（`cmd_wire::frame::received_turns`）⇒ 别台的那一页经本机后端拿到的不带；本机自己答的带本机那一刻
    /// （与本机钟同一个，界面不读它）；直连那台的一端照它换。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub sent_at: Option<u64>,
}

/// `history-turns` 的一页，上限是参数。来源同 [`super::index::index_page`]。每一轮先按看的那一台的钟写好再算字节；
/// 还没收尾的最后一轮只在最后一页、交 `dress` 补字（补完超了这一页 ⇒ 挪到下一页）。
pub fn turns_page(
    home: impl crate::agents::IntoHomes,
    req: HistoryTurnsReq,
    tz: &crate::common::time::Tz,
    cap: usize,
    dress: &dyn Fn(&mut crate::observe::recognize::turns::TurnRow),
) -> Result<HistoryTurns, crate::common::said::Said> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let path = req.path.as_str();
    let to = req.to;
    let fixed = jlen(&HistoryTurns {
        from: u64::MAX,
        end: u64::MAX,
        next: Some(u64::MAX),
        turns: Vec::new(),
        sent_at: Some(u64::MAX),
    });
    let mut pager = Pager::new(cap, fixed, req.limit);
    let mut turns: Vec<crate::observe::recognize::turns::TurnRow> = Vec::new();
    let mut costs: Vec<usize> = Vec::new();
    let mut next = None;
    let mut take =
        |row: &crate::observe::recognize::turns::TurnRow, n: u64, next: &mut Option<u64>| -> bool {
            let mut t = row.clone();
            t.stamp(tz);
            t.tip(n);
            let c = jlen(&t) + 1;
            if !pager.admit(c) {
                *next = Some(t.at);
                return false;
            }
            turns.push(t);
            costs.push(c);
            true
        };
    let asked = req.cover.or(req.from).unwrap_or(0);
    let map = locate::turns_from(home, path, asked)?;
    // `cover` ⇒ 包着它的那一轮（开头在它之前的最后一轮）；`from` ⇒ 开头不早于它的第一轮。
    let (start, from) = match req.cover {
        Some(c) => {
            let i = map.turns().partition_point(|t| t.at <= c).saturating_sub(1);
            (i, map.turns().get(i).map_or(0, |t| t.at.min(c)))
        }
        None => (map.turns().partition_point(|t| t.at < asked), asked),
    };
    // 第几轮照扫描图里的位置数（1 起；同 `turn_at`：回退掉的那几句不算一轮）。
    for (i, t) in map.turns().iter().enumerate().skip(start) {
        if to.is_some_and(|to| t.at >= to) || !take(t, i as u64 + 1, &mut next) {
            break;
        }
    }
    let end = to.map_or(map.end(), |to| to.min(map.end()));
    // 还没收尾的最后一轮（只会在最后一页）：「现在在做哪一步 / 在等什么」由 `dress` 按这台此刻的会话事实拼进过程行；拼完超了这一页 ⇒ 挪到下一页。
    if next.is_none() {
        if let Some(last) = turns.last_mut().filter(|t| !t.done) {
            dress(last);
            let old = costs.last().copied().unwrap_or(0);
            if !pager.redo_last(old, jlen(&*last) + 1) {
                next = turns.pop().map(|t| t.at);
            }
        }
    }
    let reply = HistoryTurns {
        from,
        end: next.unwrap_or(end),
        next,
        turns,
        sent_at: None,
    };
    Ok(reply)
}
