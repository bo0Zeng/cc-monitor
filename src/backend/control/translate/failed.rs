//! 没译成的账：只在后端内存里（不落盘），(会话 id, 记录 id, at, lang) → (原文摘要, 原因那一句)。同一个后端里不自动重试，后端重开算重来。
//! 摘要对不上（记录改写过）⇒ 不认那一条，那一段当没译过。一个引擎一本（`engine::Engine` 持有）。

use crate::common::said::Said;
use cmd_wire::translate::{CellState, Lang, TranslateAt};
use copy_core::copy_text;

type Key = (String, String, TranslateAt, Lang);

/// 一本没译成的账。
#[derive(Default)]
pub struct FailBook {
    rows: std::sync::Mutex<std::collections::HashMap<Key, (String, Said)>>,
}

impl FailBook {
    fn rows(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<Key, (String, Said)>> {
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 这一段（此刻原文摘要 `d`）在这一语言下记着没译成 ⇒ 那一句；记的时候的摘要与 `d` 不同 ⇒ 没有。
    pub fn failed(
        &self,
        sid: &str,
        id: &str,
        at: &TranslateAt,
        lang: Lang,
        d: &str,
    ) -> Option<Said> {
        self.rows()
            .get(&(sid.to_string(), id.to_string(), at.clone(), lang))
            .filter(|(was, _)| was == d)
            .map(|(_, why)| why.clone())
    }

    /// 记下几段没译成（同一句）：每段带它排进去时的原文摘要。
    pub fn fail(&self, sid: &str, keys: &[(String, TranslateAt, String)], lang: Lang, why: &Said) {
        let mut rows = self.rows();
        for (id, at, d) in keys {
            rows.insert(
                (sid.to_string(), id.clone(), at.clone(), lang),
                (d.clone(), why.clone()),
            );
        }
    }

    /// 清掉这条会话的全部（再点「译」重来）。
    pub fn clear_failed(&self, sid: &str) {
        self.rows().retain(|(s, ..), _| s != sid);
    }
}

/// 「在译」那一格：段尾那一句由这里照文案表写。
pub fn pending_state() -> CellState {
    CellState::Pending {
        note: copy_text("beTranslate.cell.pending", &[]),
    }
}

/// 「没译成」那一格：原因交成品，段尾那一句（「翻译失败 · 原因」）由这里写。没译成的格只经这一口出。
pub fn failed_state(why: &Said) -> CellState {
    let said = crate::wire::detail::failed_said(
        Some("translate"),
        why.code
            .as_deref()
            .unwrap_or(cmd_wire::failed::FALLBACK_CODE),
        why.clone(),
    );
    let note = copy_text("beTranslate.cell.failed", &[("why", &said.said)]);
    CellState::Failed { said, note }
}
