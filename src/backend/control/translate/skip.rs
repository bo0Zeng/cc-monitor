//! 不送（[`skip`]，只住这里）：已是目标语言，或没有可译的字。按字母类数：
//! 目标 `zh` 且汉字占（汉字 ＋ 拉丁字母）≥ 30% ⇒ 已是；目标 `en` 且一个汉字都没有 ⇒ 已是；
//! 抽完没有字 · 汉字 ＋ 拉丁字母一共 0 个（只剩占位 · 数字 · 标点）⇒ 没有可译的字。

use super::extract::Extracted;
use cmd_wire::translate::Lang;

/// 汉字占比到这个百分数就算已是中文。
const ZH_PERCENT: usize = 30;

/// 这一段不送。
pub fn skip(x: &Extracted, lang: Lang) -> bool {
    let (mut han, mut latin) = (0usize, 0usize);
    for c in x.items.iter().flat_map(|s| s.chars()) {
        if is_han(c) {
            han += 1;
        } else if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) {
            latin += 1;
        }
    }
    if han + latin == 0 {
        return true;
    }
    match lang {
        Lang::Zh => han * 100 >= (han + latin) * ZH_PERCENT,
        Lang::En => han == 0,
    }
}

/// 汉字（CJK 统一表意文字及扩展 A 与兼容区）。
fn is_han(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{f900}'..='\u{FAFF}')
}
