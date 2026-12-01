//! 这台后端自家文件写了多少（帧面 `own-io`）：照存储层那张计量表（`platform::fs::meter`，只在内存、从进程起来算），
//! 「文件与数据」认得的那几行（`relay_route_core::OWN_HOME_ENTRIES`）各一行、两格写好的字（写了多少 · 每分钟）。
//! 只读，不设线、不拦。细的各项计数只住计量表，不上线（线上只有界面读的那几格）。

use crate::common::cells::Words;
use crate::platform::fs::meter::{Meter, Tally};
use copy_core::copy_text;
use serde::Serialize;
use std::path::Path;

/// 「文件与数据」的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct OwnIoRow {
    /// 那一行的 `id`（同 `data-report` 的 `own[].id`）。
    pub(crate) id: &'static str,
    /// 写了多少（写好的字：次数 ＝ 整份写 ＋ 追加，大小 ＝ 两样字节相加）。
    pub(crate) wrote: Words,
    /// 同一份字节按起点到此刻的分钟折算（写好的字）；没有数 ⇒ `acct.val.none`。
    pub(crate) rate: Words,
}

/// `own-io` 的回包：计量表里有数、又是「文件与数据」那一行的落点，各一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct OwnIo {
    pub(crate) rows: Vec<OwnIoRow>,
}

/// 落点 ⇒ 「文件与数据」那一行的 `id`（照字节比；不是那张表里的一行 ⇒ `None`）。
fn id_of(key: &Path) -> Option<&'static str> {
    relay_route_core::OWN_HOME_ENTRIES
        .iter()
        .find(|e| Path::new(e.1) == key)
        .map(|e| e.0)
}

/// 一分钟几毫秒。
const MINUTE_MS: u64 = 60_000;

/// 写好的「每分钟」：字节按 `since` 到 `now` 的分钟折算；没有数（没有起点 · 起点到此刻不满一分钟：刚起来的折算不作数）⇒ `acct.val.none`。
pub(crate) fn rate_text(bytes: u64, since: Option<u64>, now: Option<u64>) -> String {
    match (since, now) {
        (Some(s), Some(n)) if n >= s.saturating_add(MINUTE_MS) => {
            let per_min = u128::from(bytes) * u128::from(MINUTE_MS) / u128::from(n - s);
            let per_min = u64::try_from(per_min).unwrap_or(u64::MAX);
            copy_text("data.io.rate", &[("size", &copy_core::size_text(per_min))])
        }
        _ => copy_text("acct.val.none", &[]),
    }
}

/// 一格成一行（`id` 由调用方认过）。
pub(crate) fn row(id: &'static str, t: Tally, since: Option<u64>, now: Option<u64>) -> OwnIoRow {
    let bytes = t.write_bytes.saturating_add(t.append_bytes);
    let count = t.writes.saturating_add(t.appends);
    OwnIoRow {
        id,
        wrote: Words(copy_text(
            "data.io.wrote",
            &[
                ("count", &count.to_string()),
                ("size", &copy_core::size_text(bytes)),
            ],
        )),
        rate: Words(rate_text(bytes, since, now)),
    }
}

/// 照一张计量表出整份（此刻照那张表接上的钟）。
pub fn report_of(m: &Meter) -> OwnIo {
    let (since, now) = (m.since(), m.clock_reading());
    OwnIo {
        rows: m
            .table()
            .into_iter()
            .filter_map(|(k, t)| id_of(&k).map(|id| row(id, t, since, now)))
            .collect(),
    }
}

/// 这个进程那一张。
pub fn answer() -> OwnIo {
    report_of(crate::platform::fs::meter::meter())
}

#[cfg(test)]
#[path = "../../../tests/backend/footprint/own_io_tests.rs"]
mod tests;
