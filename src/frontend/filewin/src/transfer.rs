//! **一组搬到另一台**：上传（本机 → 这一台）· 下载（这一台 → 本机）· 复制到另一台，都是同一条 `transfer-copy`。
//!
//! ```text
//! 交   一组 `BatchOrder::TransferCopy {from, to, items, to_dir, on_exists?}`（[`super::batch`]：`files-batch-run` 交本机后端）
//! 看   source::watch_cells(line, 本机, "files-batch/<票>", …)                                              → 一格一格的快照
//! 撤 · 同名那一问 · 结局   都走一组那一层（本机后端写好的字）
//! ```
//!
//! - 寻址恒是本机：编排（两头各选哪条腿 · 同名先探 · 撞 `stale` 重传 · 本机落名 · 剩多久）全在本机后端
//!   （`control/files/transfer_copy.rs`）；窗口只填两头是哪台、搬哪几项、落到哪个目录，一组一行「进度」（[`super::batch`]）。
//! - 路径一路是原始字节（`WirePath`）：有损名照字节搬，落到本机的那一段名字由本机后端改成这台认的合法名。

use super::source::Origin;
use cmd_wire::files::batch::{BatchJob, BatchOrder};
use cmd_wire::files::transfer::{CopyFrom, TransferCopyReq};
use cmd_wire::files::WirePath;

/// 一次「那儿有没有东西」的往返上限（调用方给的期限）。
pub const PROBE_BUDGET: std::time::Duration = std::time::Duration::from_secs(10);

/// 一组的入参：`from` 那台的 `items` 搬进 `to` 那台的 `to_dir`（票由看板铸，交在 `files-batch-run` 上）。
pub fn copy_req(
    from: &Origin,
    to: &Origin,
    items: Vec<CopyFrom>,
    to_dir: WirePath,
    on_exists: Option<cmd_wire::files::batch::OnExists>,
) -> TransferCopyReq {
    TransferCopyReq {
        from: from.clone(),
        to: to.clone(),
        items,
        to_dir,
        on_exists,
        decide: None,
        ticket: None,
    }
}

/// 一组交本机后端：两台之间搬那一条，`machine` 写远的那一台（断开那一行写它、等它连回来）。
pub fn job(machine: &Origin, req: TransferCopyReq) -> BatchJob {
    BatchJob {
        machine: cmd_wire::Machine::named(machine.to_string()),
        order: BatchOrder::TransferCopy(req),
    }
}

/// **上传**：本机那几份（拖进来的 · 选到的）放进 `here` 那台的 `dir`（`dir_raw` ＝ 目录名不是 UTF-8 时的原始字节）。
/// 拿不到末段名的（`/` · 空串）不进这一组、不编一个名字出来；一份都没有 ⇒ `None`。
pub fn upload_job(
    here: &Origin,
    local_paths: &[String],
    dir: &str,
    dir_raw: Option<&[u8]>,
) -> Option<BatchJob> {
    let items: Vec<CopyFrom> = local_paths
        .iter()
        .filter(|p| {
            std::path::Path::new(p.as_str())
                .file_name()
                .is_some_and(|s| !s.is_empty())
        })
        .map(|p| CopyFrom {
            path: WirePath::from(p.as_str()),
            name: None,
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    let to_dir = match dir_raw {
        Some(b) => WirePath(b.to_vec()),
        None => WirePath::from(dir),
    };
    Some(job(
        here,
        copy_req(&Origin::local(), here, items, to_dir, None),
    ))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/filewin/transfer_tests.rs"]
pub(crate) mod tests;
