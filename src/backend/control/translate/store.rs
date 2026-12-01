//! 译文账：`~/.cc-monitor/translate/<会话 id>.json`，一条会话一份，一行一段 `{id, at, d, lang, alt}`；同 (id, at, lang) 后写的盖先写的。
//! 整份原子写（经 `own_state`）；声明是会话注解（状态）：读不懂 · 超了读上限 ⇒ 读口当没有（卡上照原文），写口照实拒（不盖掉读不懂的那一份）。
//! 满了不失败：写之前并好的那一份放不下读上限 ⇒ 从最早写进的那一行丢起，写出去的那一份永远读得回。
//! 读口按文件的长度与修改时刻记一份在内存里，没变不重读（读记录时每条都要问一遍，一页几十条）。

use crate::common::own_state::{Doc, Read};
use crate::common::said::Said;
use crate::platform::fs::{Own, OwnPath};
use cmd_wire::translate::{Alt, Lang, TranslateAt};
use copy_core::copy_text;

/// 那份文件的声明。
pub(crate) const DOC: Doc<Alts> = Doc::of(&relay_route_core::TRANSLATE_ALTS_FILE);

/// 盘上那一形。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alts {
    pub alts: Vec<Row>,
}

/// 一段的译文。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: String,
    pub at: TranslateAt,
    /// 原文摘要（`unit::digest`）。
    pub d: String,
    pub lang: Lang,
    pub alt: Alt,
}

/// 会话 id 当文件名用：只许字母 · 数字 · `-` · `_` · `.`（不以 `.` 打头）。
pub(crate) fn file_name(sid: &str) -> Result<String, Said> {
    let ok = !sid.is_empty()
        && !sid.starts_with('.')
        && sid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(format!("{sid}.json"))
    } else {
        Err(Said::new(
            "bad_args",
            copy_text("beTranslate.sid.bad", &[("sid", sid)]),
        ))
    }
}

/// 这台的译文目录（家里那一层）。
pub(crate) fn dir(own: &Own) -> Result<OwnPath, Said> {
    own.at_home(relay_route_core::TRANSLATE_DIR_REL)
}

/// 目录不在就建（连家目录那一层）。
pub(crate) fn made_dir(own: &Own) -> Result<OwnPath, Said> {
    let home = own.home_dir()?;
    let dir = dir(own)?;
    for d in [&home, &dir] {
        own.ensure_dir(d).map_err(|e| {
            Said::with_raw(
                copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &d.as_path().display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                e,
            )
        })?;
    }
    Ok(dir)
}

type Seen = (u64, Option<std::time::SystemTime>);

fn cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (Seen, Vec<Row>)>> {
    static C: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (Seen, Vec<Row>)>>,
    > = std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

fn seen(p: &std::path::Path) -> Option<Seen> {
    crate::platform::fs::Ro::metadata(p)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// 这条会话存着的译文（不在 · 读不懂 ⇒ 空）。
pub fn alts(own: &Own, sid: &str) -> Vec<Row> {
    let (Ok(dir), Ok(name)) = (dir(own), file_name(sid)) else {
        return Vec::new();
    };
    let path = dir.as_path().join(name);
    let Some(now) = seen(&path) else {
        return Vec::new();
    };
    let mut c = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, rows)) = c.get(&path) {
        if *at == now {
            return rows.clone();
        }
    }
    let rows = match DOC.read(&path) {
        Read::Present(a) => a.alts,
        Read::Absent | Read::Unreadable(_) => Vec::new(),
    };
    c.insert(path, (now, rows.clone()));
    rows
}

/// 写进几段（同 (id, at, lang) 的盖掉旧的）。锁里现读 → 并 → 整份写。
pub fn put_alts(own: &Own, sid: &str, rows: Vec<Row>) -> Result<(), Said> {
    if rows.is_empty() {
        return Ok(());
    }
    let name = file_name(sid)?;
    let dir = made_dir(own)?;
    let held = own.lock(&dir)?;
    let path = dir.as_path().join(&name);
    let mut all = match DOC.read(&path) {
        Read::Present(a) => a.alts,
        Read::Absent => Vec::new(),
        Read::Unreadable(why) => return Err(why),
    };
    for r in rows {
        all.retain(|o| !(o.id == r.id && o.at == r.at && o.lang == r.lang));
        all.push(r);
    }
    let all = within_cap(all, relay_route_core::TRANSLATE_ALTS_FILE.row.cap.bytes);
    DOC.write_named(own, &dir, &name, &held, &Alts { alts: all })
}

/// 外壳（`{"alts":[…],"version":N}` 与末尾换行）留的字节。
const SHELL_BYTES: u64 = 64;

/// 整份写出去要放得下读上限 `cap`：从最前（最早写进、之后没再被盖过的）一行起丢，丢到放得下为止。
fn within_cap(rows: Vec<Row>, cap: u64) -> Vec<Row> {
    let lens: Vec<u64> = rows
        .iter()
        .map(|r| {
            serde_json::to_vec(r).map_or(u64::MAX, |b| {
                u64::try_from(b.len()).unwrap_or(u64::MAX).saturating_add(1)
            })
        })
        .collect();
    let mut total = lens.iter().fold(SHELL_BYTES, |a, &l| a.saturating_add(l));
    let mut drop = 0;
    while total > cap && drop < lens.len() {
        total = total.saturating_sub(lens[drop]);
        drop += 1;
    }
    rows.into_iter().skip(drop).collect()
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/translate/store_tests.rs"]
mod store_tests;
