//! 读存认格：ready 与 same 只这一判。填 `record_cells` 那一格（[`translate_cells`]）与 `translate-want` 都先过它（[`known`]）。
//! 「译」没开 ⇒ 不出格；开着 ⇒ 存着且原文摘要对得上 ⇒ ready（永不重翻；对不上即记录被改写过，当没译过）；
//! 没存着 · 摘要对不上、而 `skip` 判为不送 ⇒ same；别的段不出（读记录不排、不翻）。

use crate::control::translate::extract::extract;
use crate::control::translate::skip::skip;
use crate::control::translate::store::{alts, Row};
use crate::control::translate::unit::{digest, units, Unit};
use crate::control::translate::{lang, on};
use crate::platform::fs::Own;
use crate::wire::spec::CellAsk;
use cmd_wire::sessions::record::cells::RecordCell;
use cmd_wire::translate::{CellState, Lang, TranslateCell};
use serde_json::Value;

/// 一段此刻存着的 · 不送的那一判（ready · same）；都不是 ⇒ `None`。
pub(crate) fn known(u: &Unit, lang: Lang, stored: &[Row]) -> Option<CellState> {
    let d = digest(u, lang);
    if let Some(r) = stored
        .iter()
        .rev()
        .find(|r| r.id == u.id && r.at == u.at && r.lang == lang && r.d == d)
    {
        return Some(CellState::Ready { alt: r.alt.clone() });
    }
    skip(&extract(u), lang).then_some(CellState::Same)
}

/// 这一行的格（`own` 是这台的家）：没开 · 一格都没有 ⇒ `None`。
pub(crate) fn cells_in(own: &Own, sid: &str, record: &Value) -> Option<RecordCell> {
    if !on::is_on(own, sid) {
        return None;
    }
    let us = units(record);
    if us.is_empty() {
        return None;
    }
    let lang = lang::lang(own);
    let stored = alts(own, sid);
    let cells: Vec<TranslateCell> = us
        .iter()
        .filter_map(|u| {
            known(u, lang, &stored).map(|state| TranslateCell {
                id: u.id.clone(),
                at: u.at.clone(),
                state,
            })
        })
        .collect();
    (!cells.is_empty()).then_some(RecordCell::Translate(cells))
}

/// 扩展点 `record_cells` 那一格（登记处登它）：`own` 是入口造的那一个，读的是这台的家。
pub fn translate_cells(own: &Own, ask: &CellAsk<'_>) -> Option<RecordCell> {
    cells_in(own, ask.sid, ask.record)
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/translate/cells_face_tests.rs"]
mod cells_face_tests;
