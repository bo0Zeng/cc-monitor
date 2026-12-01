//! 「译」开没开：`~/.cc-monitor/translate/on.json`（`{"on": [会话 id…]}`，整份写）；不在里面 ⇒ 没开；
//! 读不懂 · 超了读上限 ⇒ 当全关（下一次整份写盖掉）。

use crate::common::own_state::{Doc, Read};
use crate::common::said::Said;
use crate::platform::fs::Own;

/// 那份文件的声明。
pub(crate) const DOC: Doc<On> = Doc::of(&relay_route_core::TRANSLATE_ON_FILE);

/// 盘上那一形。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct On {
    pub on: Vec<String>,
}

fn read(own: &Own) -> On {
    let Ok(dir) = super::store::dir(own) else {
        return On::default();
    };
    let path = dir.as_path().join(relay_route_core::file_name_of(DOC.rel));
    match DOC.read(&path) {
        Read::Present(on) => on,
        Read::Absent | Read::Unreadable(_) => On::default(),
    }
}

/// 这条会话「译」开着。
pub fn is_on(own: &Own, sid: &str) -> bool {
    read(own).on.iter().any(|s| s == sid)
}

/// 开着的那几条会话。
pub fn on_sids(own: &Own) -> Vec<String> {
    read(own).on
}

/// 开 · 关这条会话。没变 ⇒ 不写。
pub fn set_on(own: &Own, sid: &str, on: bool) -> Result<(), Said> {
    // 开 · 关之前先认会话名（同存译文那一份的规矩）：坏名字不进账、也不会去问。
    super::store::file_name(sid)?;
    let dir = super::store::made_dir(own)?;
    let held = own.lock(&dir)?;
    let mut now = read(own);
    let had = now.on.iter().any(|s| s == sid);
    if had == on {
        return Ok(());
    }
    if on {
        now.on.push(sid.to_string());
    } else {
        now.on.retain(|s| s != sid);
    }
    DOC.write(own, &dir, &held, &now)
}
