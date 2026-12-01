//! 一发（`Shot`）：`tick` 取出的一批，调用方拿 [`Shot::run`] 去跑：找号 → 拼问话 → 问一句 → 解回话 → 逐段回填 → 写存 · 记没译成 → 推一帧 → `done`。
//! 只从 `Shot` 取数：每段带着它的键 · 原文摘要 · 抽好的那一份。

use super::engine::Engine;
use super::extract::{fill, Extracted};
use super::store::{put_alts, Row};
use crate::common::said::Said;
use cmd_wire::translate::{CellState, Lang, TranslateAt, TranslateCell, TranslateNow};
use copy_core::copy_text;

/// 排着的一段。
pub struct Seg {
    pub id: String,
    pub at: TranslateAt,
    /// 原文摘要（排进去那一刻照排进去的语言算）。
    pub d: String,
    pub x: Extracted,
}

/// 一发。
pub struct Shot {
    pub sid: String,
    pub lang: Lang,
    /// 这一批各段抽出的字按段的顺序接成一列（直接交 `prompt::build`）。
    pub items: Vec<String>,
    /// 每段与它那几条字在 `items` 里的起止。
    segs: Vec<(Seg, std::ops::Range<usize>)>,
}

impl Shot {
    pub(crate) fn of(sid: String, lang: Lang, segs: Vec<Seg>) -> Self {
        let mut items = Vec::new();
        let segs = segs
            .into_iter()
            .map(|s| {
                let from = items.len();
                items.extend(s.x.items.iter().cloned());
                let to = items.len();
                (s, from..to)
            })
            .collect();
        Self {
            sid,
            lang,
            items,
            segs,
        }
    }

    /// 这一发里有哪几段：(记录 id, at, 排进去时的原文摘要)。
    pub fn keys(&self) -> Vec<(String, TranslateAt, String)> {
        self.segs
            .iter()
            .map(|(s, _)| (s.id.clone(), s.at.clone(), s.d.clone()))
            .collect()
    }

    /// 跑这一发（阻塞：问一句要几秒到几十秒）。
    pub fn run(self, e: &Engine) {
        let (sid, lang) = (self.sid.clone(), self.lang);
        // 跑完 · 跑到一半崩了，都要放掉这一发占着的在飞账（不然这条会话这一语言再也排不出去）。
        let _done = Release { e, sid: &sid, lang };
        let mut cells = Vec::new();
        match self.texts(e) {
            Err(why) => self.fail_all(e, &why, &mut cells),
            Ok(texts) => {
                let mut rows = Vec::new();
                for (s, r) in &self.segs {
                    match fill(&s.x, &texts[r.clone()]) {
                        Ok(alt) => rows.push(Row {
                            id: s.id.clone(),
                            at: s.at.clone(),
                            d: s.d.clone(),
                            lang,
                            alt,
                        }),
                        Err(why) => {
                            e.fails.fail(
                                &sid,
                                &[(s.id.clone(), s.at.clone(), s.d.clone())],
                                lang,
                                &why,
                            );
                            cells.push(failed_cell(s, &why));
                        }
                    }
                }
                let ready: Vec<TranslateCell> = rows
                    .iter()
                    .map(|r| TranslateCell {
                        id: r.id.clone(),
                        at: r.at.clone(),
                        state: CellState::Ready { alt: r.alt.clone() },
                    })
                    .collect();
                let keys: Vec<_> = rows
                    .iter()
                    .map(|r| (r.id.clone(), r.at.clone(), r.d.clone()))
                    .collect();
                match put_alts(&e.own, &sid, rows) {
                    Ok(()) => cells.extend(ready),
                    Err(why) => {
                        e.fails.fail(&sid, &keys, lang, &why);
                        cells.extend(ready.into_iter().map(|c| TranslateCell {
                            state: super::failed::failed_state(&why),
                            ..c
                        }));
                    }
                }
            }
        }
        // 目标语言在这一发跑的时候换了：译文照存（换回来不用重翻），帧不推（界面不闪回旧语言）。
        if super::lang::lang(&e.own) == lang {
            e.push(
                &sid,
                TranslateNow {
                    on: super::on::is_on(&e.own, &sid),
                    lang,
                    cells,
                },
            );
        }
    }

    /// 找号 · 问 · 解。
    fn texts(&self, e: &Engine) -> Result<Vec<String>, Said> {
        let Some((route, account)) = (e.hands.account)(&self.sid) else {
            return Err(Said::new(
                "no_agent",
                copy_text("beTranslate.account.unknown", &[]),
            ));
        };
        let prompt = super::prompt::build(self.lang, &self.items);
        let reply = (e.hands.ask)(&route, account.as_deref(), &prompt)?;
        super::prompt::parse(&reply, self.items.len())
    }

    fn fail_all(&self, e: &Engine, why: &Said, cells: &mut Vec<TranslateCell>) {
        e.fails.fail(&self.sid, &self.keys(), self.lang, why);
        cells.extend(self.segs.iter().map(|(s, _)| failed_cell(s, why)));
    }
}

fn failed_cell(s: &Seg, why: &Said) -> TranslateCell {
    TranslateCell {
        id: s.id.clone(),
        at: s.at.clone(),
        state: super::failed::failed_state(why),
    }
}

/// 一发占着的在飞账：出作用域（跑完 · 崩了）就放掉（[`Engine::done`]）。
struct Release<'a> {
    e: &'a Engine,
    sid: &'a str,
    lang: Lang,
}

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.e.done(self.sid, self.lang);
    }
}
