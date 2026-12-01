//! 段的身份与原文摘要：一条通用记录里能译的那几段（[`units`]），一段的原文摘要（[`digest`]）。
//! 能译的只有 agent 说完的话：`reply` 记录（不是自动应答、不是上游报错那条）里的正文段（段界照 `Doc.segs`）。

use cmd_wire::sessions::record::md::MdBlock;
use cmd_wire::sessions::record::{Block, Body, Record};
use cmd_wire::translate::{Lang, TranslateAt};
use serde_json::Value;

/// 一段：哪条记录 · 在记录里哪 · 那一段原样。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub id: String,
    pub at: TranslateAt,
    pub body: UnitBody,
}

/// 那一段原样。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum UnitBody {
    /// 正文那一段的顶层块。
    Prose(Vec<MdBlock>),
}

/// 一条通用记录（原样的一团）里能译的那几段，照记录里的先后：正文块一段一段。
/// 不是 `reply` · 自动应答 · 上游报错那条 · 解不开 ⇒ 空。
pub fn units(record: &Value) -> Vec<Unit> {
    let Ok(rec) = serde_json::from_value::<Record>(record.clone()) else {
        return Vec::new();
    };
    let Body::Reply {
        blocks,
        auto_reply,
        error,
        ..
    } = rec.body
    else {
        return Vec::new();
    };
    if auto_reply || error.is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (b, block) in blocks.iter().enumerate() {
        let Block::Prose { doc, .. } = block else {
            continue;
        };
        let b = u32::try_from(b).unwrap_or(u32::MAX);
        for s in 0..=doc.segs.len() {
            let start = if s == 0 { 0 } else { doc.segs[s - 1] as usize };
            let end = doc.segs.get(s).map_or(doc.blocks.len(), |&e| e as usize);
            let seg = doc.blocks.get(start..end).unwrap_or(&[]);
            if seg.is_empty() {
                continue;
            }
            out.push(Unit {
                id: rec.id.clone(),
                at: TranslateAt::Prose {
                    b,
                    s: u32::try_from(s).unwrap_or(u32::MAX),
                },
                body: UnitBody::Prose(seg.to_vec()),
            });
        }
    }
    out
}

/// 一段的原文摘要（FNV-1a 64，十六进制）：算在那一段原样的规范 JSON ＋ 目标语言上。原文改一字 · 换目标语言 ⇒ 不同。
pub fn digest(unit: &Unit, lang: Lang) -> String {
    let body = serde_json::to_vec(&unit.body).unwrap_or_default();
    let h = cmd_wire::fnv::fnv1a64(&body);
    let code: &[u8] = match lang {
        Lang::Zh => b"zh",
        Lang::En => b"en",
    };
    let h = cmd_wire::fnv::fnv1a64_from(h, code);
    format!("{h:016x}")
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/translate/unit_tests.rs"]
mod unit_tests;
