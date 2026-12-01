//! 尾段那张图（`history-tail`）：最新 N 可计行从哪个字节起 · 记号。

use super::locate::validate_session_path;
use crate::platform::fs::Ro;

/// 尾段那张图（冷开时界面最先要它）：扫描图那一层出（图留着 ⇒ 从图上切；冷开数过行 ⇒ 照行起点表；都没有 ⇒ 现数一遍行，不解析），
/// 不等整份那一遍扫描（[`super::super::record_scan::RecordScans::tail`]）。
pub fn tail_now(
    agent_home: impl crate::agents::IntoHomes,
    jsonl_path: &str,
    n: usize,
) -> Result<Tail, crate::common::said::Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    let target = validate_session_path(agent_home, jsonl_path)?;
    super::super::record_scan::global()
        .tail(&target, n)
        .map_err(super::locate::unreadable(&target, "scan"))
}

/// 记号（`history-tail` 的 `held.mark`）：`[start, end)` 那一段原始字节的位置与摘要。
/// 文件不到 `end` ⇒ `None`；那一段比一行的上限还长 ⇒ 空串（不记，下一次不核）。核的时候按同一个函数重算、比相等。
pub fn mark_at(
    agent_home: impl crate::agents::IntoHomes,
    jsonl_path: &str,
    start: u64,
    end: u64,
    cap: usize,
) -> Result<Option<String>, crate::common::said::Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    use std::io::{Read, Seek, SeekFrom};
    let target = validate_session_path(agent_home, jsonl_path)?;
    let failed = |step| super::locate::unreadable(&target, step);
    let mut f = Ro::open(&target).map_err(failed("open"))?;
    let len = f.metadata().map_err(failed("stat"))?.len();
    if end > len || start > end {
        return Ok(None);
    }
    if end - start > cap as u64 {
        return Ok(Some(String::new()));
    }
    f.seek(SeekFrom::Start(start)).map_err(failed("seek"))?;
    let mut bytes = vec![0; (end - start) as usize];
    f.read_exact(&mut bytes).map_err(failed("read"))?;
    Ok(Some(format!(
        "{start}-{end}-{:016x}",
        super::body::line_hash(&bytes)
    )))
}

/// 记号里的那一段 `[start, end)`；认不出 ⇒ `None`。
pub fn mark_span(mark: &str) -> Option<(u64, u64)> {
    let mut it = mark.splitn(3, '-');
    let start = it.next()?.parse().ok()?;
    let end = it.next()?.parse().ok()?;
    it.next()?;
    Some((start, end))
}

/// 尾段那一趟扫描的结果：线上形住 `cmd-wire::session`（`history-tail` 的回包里那一块）。
pub use cmd_wire::sessions::session::TailPlan;

/// 尾段那张图 ＋ 最后一个可计行的起点：住读行那一层（扫描图也出它，扫描图在查询之下）。
pub(crate) use super::super::lines::Tail;

/// 纯函数：把文件字节按"最新 N 可计行优先"切成 (meta 行, 尾段, 头段)。
/// 只处理到最后一个 `\n`（torn 残尾不进任何段——F14 口径）。
/// 生产路径已流式化（read_session_tail，审计 D 内存修订）；本函数保留为
/// 口径锚点（tail_tests 锚定语义），流式版与它的等价性由本机行为验证对账
/// （真实 18MB 会话：meta/字节输出逐段一致，见 Batch9 feature 留档）。
/// **仅测**（生产走流式版、不调本函数）→ `#[cfg(test)]` 不进生产二进制。
#[cfg(test)]
pub(crate) fn split_tail(bytes: &[u8], n: usize) -> (String, &[u8], &[u8]) {
    let complete_end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let complete = &bytes[..complete_end];
    // 收集每个可计行的起始字节偏移（口径 = watcher::read_new_lines：BOM/全空白跳过）
    let mut starts: Vec<usize> = Vec::new();
    let mut pos = 0usize;
    for line in complete.split_inclusive(|&b| b == b'\n') {
        if super::super::lines::counts(&line[..line.len() - 1]) {
            starts.push(pos);
        }
        pos += line.len();
    }
    let total = starts.len();
    let tail_from = total.saturating_sub(n.max(1));
    let meta =
        format!("{{\"kind\":\"snapshot_meta\",\"total\":{total},\"tail_from\":{tail_from}}}\n");
    let split_at = starts.get(tail_from).copied().unwrap_or(complete_end);
    (meta, &complete[split_at..], &complete[..split_at])
}

#[cfg(test)]
#[path = "../../../../tests/backend/observe/query/tail_tests.rs"]
mod tests;
