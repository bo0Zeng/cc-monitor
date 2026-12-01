//! 目标语言：`~/.cc-monitor/translate/lang.json`（`{"lang": …}`）；没有 · 读不懂 · 超了读上限 ⇒ `zh`（界面语言只有中文），
//! 下一次整份写盖掉。

use crate::common::own_state::{Doc, Read};
use crate::common::said::Said;
use crate::platform::fs::Own;
use cmd_wire::translate::Lang;

/// 那份文件的声明。
pub(crate) const DOC: Doc<LangDoc> = Doc::of(&relay_route_core::TRANSLATE_LANG_FILE);

/// 盘上那一形。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangDoc {
    pub lang: Lang,
}

/// 此刻的目标语言。
pub fn lang(own: &Own) -> Lang {
    let Ok(dir) = super::store::dir(own) else {
        return Lang::Zh;
    };
    let path = dir.as_path().join(relay_route_core::file_name_of(DOC.rel));
    match DOC.read(&path) {
        Read::Present(s) => s.lang,
        Read::Absent | Read::Unreadable(_) => Lang::Zh,
    }
}

/// 换目标语言。
pub fn set_lang(own: &Own, lang: Lang) -> Result<(), Said> {
    let dir = super::store::made_dir(own)?;
    let held = own.lock(&dir)?;
    DOC.write(own, &dir, &held, &LangDoc { lang })
}
