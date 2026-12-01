//! 按记录 id 取通用记录（sessions 公开面 `records_of` 的本体）：从那份记录的文件尾往前一页一页读，要的都凑齐就停。
//! 屏上正在看的多半在尾巴上，凑齐了不往前读；有的 id 不在这份记录里（实时行 · 子运行行）⇒ 找到过之后连读 [`MISS_PAGES`] 页没新命中就停，
//! 不拖到文件头。这台家里找不到那条会话 · 读不动 ⇒ 空（调用方照「找不到」办）。

/// 找到过之后，连着这么多页没有新命中就不再往前读。
pub const MISS_PAGES: usize = 2;

use crate::observe::query::body;
use crate::sessions::record::read_face::{reader, record_face, LINE_CAP_BYTES, READ_PAGE_BYTES};
use serde_json::Value;

/// 这台家里那条会话（`sid`）里 id 在 `ids` 中的通用记录，照 `ids` 的先后（找不到的不出）。
pub fn records_of(home: impl crate::agents::IntoHomes, sid: &str, ids: &[String]) -> Vec<Value> {
    records_in(home, sid, ids, READ_PAGE_BYTES.as_len()).0
}

/// [`records_of`]，一页多大是参数；另回读了几页（判据量「凑齐就停」）。
pub(crate) fn records_in(
    home: impl crate::agents::IntoHomes,
    sid: &str,
    ids: &[String],
    page: usize,
) -> (Vec<Value>, usize) {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let mut found: std::collections::BTreeMap<&str, Value> = std::collections::BTreeMap::new();
    let mut pages = 0usize;
    let Ok(file) = crate::observe::query::locate::session_record(home, sid) else {
        return (Vec::new(), pages);
    };
    let path = file.to_string_lossy().into_owned();
    let Ok((target, face)) = record_face(home, &path) else {
        return (Vec::new(), pages);
    };
    let tz = crate::common::time::Tz::default();
    let mut before = None;
    // 找到过之后连着几页没有新命中（`MISS_PAGES`）⇒ 停：要的那几条在屏上是连着的一片，过了那一片再往前不会有。
    let mut dry = 0usize;
    while found.len() < ids.len() && (found.is_empty() || dry < MISS_PAGES) {
        let had = found.len();
        let Ok(back) = body::read_back(home, &path, before, page, LINE_CAP_BYTES.as_len()) else {
            break;
        };
        pages += 1;
        let mut rd = reader(&face, &tz).back(&target, page);
        for row in body::rows_of(&mut rd, back.from, &back.bytes) {
            let Some(record) = row.record else { continue };
            let Some(id) = record.get("id").and_then(Value::as_str) else {
                continue;
            };
            if let Some(want) = ids.iter().find(|w| w.as_str() == id) {
                found.entry(want.as_str()).or_insert(record);
            }
        }
        if back.from == 0 || back.bytes.is_empty() {
            break;
        }
        dry = if found.len() > had { 0 } else { dry + 1 };
        before = Some(back.from);
    }
    let out = ids
        .iter()
        .filter_map(|id| found.remove(id.as_str()))
        .collect();
    (out, pages)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/record_pick_tests.rs"]
mod record_pick_tests;
