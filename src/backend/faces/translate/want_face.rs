//! `translate-want` · `translate-set`：本体收一个引擎（[`want_with`] · [`set_with`]），命令那一层交进程里那一个（`ask_face::engine`）。
//! 两条的回包与推出去的帧，`lang` 都填此刻的目标语言。

use super::cells_face::known;
use super::route::{blocking, of, TranslateErr};
use crate::control::translate::engine::Engine;
use crate::control::translate::failed::{failed_state, pending_state};
use crate::control::translate::store::alts;
use crate::control::translate::unit::{digest, units};
use crate::control::translate::{lang, on};
use crate::wire::typed::{self, Command, Cx, Handle};
use cmd_wire::translate::{
    TranslateCell, TranslateNow, TranslateSet, TranslateUnit, TranslateWant,
};

/// `translate-want` 的本体：屏上正在看的那几段此刻的样子；没译过的排进批。回包只放请求里那几段。
pub fn want_with(e: &Engine, sid: &str, want: &[TranslateUnit]) -> TranslateNow {
    let own = e.own();
    let lang = lang::lang(own);
    if !on::is_on(own, sid) {
        return TranslateNow {
            on: false,
            lang,
            cells: Vec::new(),
        };
    }
    let mut ids: Vec<String> = want.iter().map(|u| u.id.clone()).collect();
    ids.sort();
    ids.dedup();
    let records = e.records(sid, &ids);
    let stored = alts(own, sid);
    let mut cells = Vec::new();
    let mut fresh = Vec::new();
    for u in records.iter().flat_map(units) {
        if !want.iter().any(|w| w.id == u.id && w.at == u.at) {
            continue;
        }
        let state = if let Some(s) = known(&u, lang, &stored) {
            Some(s)
        } else if e.is_pending(sid, &u.id, &u.at, lang) {
            Some(pending_state())
        } else {
            e.fails
                .failed(sid, &u.id, &u.at, lang, &digest(&u, lang))
                .map(|why| failed_state(&why))
        };
        match state {
            Some(state) => cells.push(TranslateCell {
                id: u.id,
                at: u.at,
                state,
            }),
            None => fresh.push(TranslateUnit { id: u.id, at: u.at }),
        }
    }
    // 先读存、后查在飞：两步之间正好有一发写完放掉 ⇒ 存里没读到、在飞里也没有。排之前照存再认一遍，不重翻。
    if !fresh.is_empty() {
        let again = alts(own, sid);
        for u in records.iter().flat_map(units) {
            let Some(i) = fresh.iter().position(|f| f.id == u.id && f.at == u.at) else {
                continue;
            };
            if let Some(state) = known(&u, lang, &again) {
                fresh.remove(i);
                cells.push(TranslateCell {
                    id: u.id,
                    at: u.at,
                    state,
                });
            }
        }
    }
    for (id, at) in e.enqueue(sid, lang, &records, &fresh) {
        cells.push(TranslateCell {
            id,
            at,
            state: pending_state(),
        });
    }
    TranslateNow {
        on: true,
        lang,
        cells,
    }
}

/// `translate-set` 的本体：开 · 关这条会话；开 ⇒ 同时清掉它记着的没译成（再点「译」重来）；推一帧。
pub fn set_with(e: &Engine, sid: &str, on: bool) -> Result<TranslateNow, copy_core::said::Said> {
    on::set_on(e.own(), sid, on)?;
    if on {
        e.fails.clear_failed(sid);
    }
    let now = TranslateNow {
        on,
        lang: lang::lang(e.own()),
        cells: Vec::new(),
    };
    e.push(sid, now.clone());
    Ok(now)
}

/// `translate-want`：屏上正在看的那几段。
pub struct TranslateWantCmd;
impl Command for TranslateWantCmd {
    const NAME: &'static str = "translate-want";
    type Req = TranslateWant;
    type Reply = TranslateNow;
    type Err = TranslateErr;
}
impl Handle for TranslateWantCmd {
    type Needs = typed::needs::Own;
    async fn run(req: TranslateWant, cx: Cx<Self::Needs>) -> Result<TranslateNow, TranslateErr> {
        let (_cx, own) = cx.split();
        blocking(move || {
            Ok(want_with(
                super::ask_face::engine(&own),
                &req.sid,
                &req.units,
            ))
        })
        .await
        .map_err(of)
    }
}

/// `translate-set`：这条会话「译」开 · 关。
pub struct TranslateSetCmd;
impl Command for TranslateSetCmd {
    const NAME: &'static str = "translate-set";
    type Req = TranslateSet;
    type Reply = TranslateNow;
    type Err = TranslateErr;
}
impl Handle for TranslateSetCmd {
    type Needs = typed::needs::Own;
    async fn run(req: TranslateSet, cx: Cx<Self::Needs>) -> Result<TranslateNow, TranslateErr> {
        let (_cx, own) = cx.split();
        blocking(move || set_with(super::ask_face::engine(&own), &req.sid, req.on))
            .await
            .map_err(of)
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/translate/want_face_tests.rs"]
mod want_face_tests;
