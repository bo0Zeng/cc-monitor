//! 扩展点 `record_cells` 在 sessions 这一侧的那一口：读记录（`history-read` · `history-lines` · `history-run`）出成品前，
//! 每一行问一遍开着的插件要不要附一格（[`cmd_wire::sessions::record::cells::RecordCell`]）。
//! 本模块不认任何插件：要问谁由进程入口经 [`install`] 装上登记处照开着的名单汇成的那一个（没装 ⇒ 一格不附，判据进程照此）。
//! 实时那条（watcher 的行帧）也问这一口（[`live`]，进程入口接进 `observe::watcher::Reactions::record_cells`）；出不出格由插件判。

use crate::observe::query::body::{ReadRow, RecordLine, RunRow};
use crate::wire::spec::CellAsk;
use cmd_wire::sessions::record::cells::RecordCell;

/// 汇好的那一个：问一行，交各插件的格（照登记处的先后）。
pub type Cells = Box<dyn Fn(&CellAsk<'_>) -> Vec<RecordCell> + Send + Sync>;

static CELLS: std::sync::OnceLock<Cells> = std::sync::OnceLock::new();

/// 进程入口装上那一个；装过一次 ⇒ `Err`（第一次那一个留着）。
pub fn install(f: Cells) -> Result<(), Cells> {
    CELLS.set(f)
}

/// 装上的那一个；没装 ⇒ 一格不附。
pub(crate) fn installed() -> &'static (dyn Fn(&CellAsk<'_>) -> Vec<RecordCell> + Send + Sync) {
    fn none(_: &CellAsk<'_>) -> Vec<RecordCell> {
        Vec::new()
    }
    match CELLS.get() {
        Some(f) => f.as_ref(),
        None => &none,
    }
}

/// 实时那条行帧的那一行（watcher 出行帧之前经 `Reactions::record_cells` 问）：没装 ⇒ 一格不附、记录也不转。
pub fn live(sid: &str, record: &crate::agents::record::Record) -> Vec<RecordCell> {
    match CELLS.get() {
        Some(f) => live_with(f.as_ref(), sid, record),
        None => Vec::new(),
    }
}

/// [`live`] 的本体（判据交替身）：那条记录照线上那一形转成原样的一团再问。
pub(crate) fn live_with(
    cells: &dyn Fn(&CellAsk<'_>) -> Vec<RecordCell>,
    sid: &str,
    record: &crate::agents::record::Record,
) -> Vec<RecordCell> {
    match serde_json::to_value(record) {
        Ok(record) => cells(&CellAsk {
            sid,
            record: &record,
        }),
        Err(_) => Vec::new(),
    }
}

/// `history-read` · `history-tail` 那一页的一行（带记录才问；`sid` 是那份记录的会话）。逐行问：一页照交出去的字节封顶，格算进去。
pub(crate) fn fill_row(
    cells: &dyn Fn(&CellAsk<'_>) -> Vec<RecordCell>,
    sid: &str,
    row: &mut ReadRow,
) {
    if let Some(record) = &row.record {
        row.cells = cells(&CellAsk { sid, record });
    }
}

/// `history-lines` 那一段：每一行自己带着会话。
pub(crate) fn fill_lines(
    cells: &dyn Fn(&CellAsk<'_>) -> Vec<RecordCell>,
    lines: &mut [RecordLine],
) {
    for line in lines {
        line.cells = cells(&CellAsk {
            sid: &line.session_id,
            record: &line.record,
        });
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/record/record_cells_tests.rs"]
mod record_cells_tests;

/// `history-run` 那一页：子运行那份记录的会话。
pub(crate) fn fill_runs(
    cells: &dyn Fn(&CellAsk<'_>) -> Vec<RecordCell>,
    sid: &str,
    rows: &mut [RunRow],
) {
    for row in rows {
        row.cells = cells(&CellAsk {
            sid,
            record: &row.record,
        });
    }
}
