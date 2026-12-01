//! 拼问话与解回话：一批几条字 ⇒ 问「问一句」的那一句（[`build`]）；回话 ⇒ 同样条数的译文（[`parse`]）。
//! 问话是固定说明 ＋ `{"items":[…]}`；回话取第一个 `{` 到最后一个 `}` 解成 `{"items":[…]}`，条数要对得上。

use crate::common::said::Said;
use cmd_wire::translate::Lang;
use copy_core::copy_text;

/// 回话截给复制详情的那一截多长（字符）。
const RAW_CHARS: usize = 200;

/// 目标语言在问话里的叫法（给模型看的，不上界面）。
fn lang_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "Simplified Chinese",
        Lang::En => "English",
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Items {
    items: Vec<String>,
}

/// 问话。
pub fn build(lang: Lang, items: &[String]) -> String {
    let body = serde_json::to_string(&Items {
        items: items.to_vec(),
    })
    .unwrap_or_default();
    format!(
        "Translate every string in the JSON array `items` into {}. \
Keep each placeholder like ⟦3⟧ and ⟦/3⟧ exactly as written, in a sensible position; keep Markdown marks. \
Do not translate code, paths or identifiers. Reply with JSON only, in the same shape and order: {{\"items\": [...]}} \
with exactly {} strings.\n\n{body}",
        lang_name(lang),
        items.len()
    )
}

/// 回话 ⇒ `n` 条译文；解不开 · 条数不对 ⇒ 「回话对不上」（回话头一截进复制详情）。
pub fn parse(text: &str, n: usize) -> Result<Vec<String>, Said> {
    let bad = || {
        let raw: String = text.chars().take(RAW_CHARS).collect();
        Said::new("mismatch", copy_text("beTranslate.reply.mismatch", &[])).and_raw(Some(&raw))
    };
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err(bad());
    };
    if b < a {
        return Err(bad());
    }
    let got: Items = serde_json::from_str(&text[a..=b]).map_err(|_| bad())?;
    if got.items.len() != n {
        return Err(bad());
    }
    Ok(got.items)
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/translate/prompt_tests.rs"]
mod prompt_tests;
