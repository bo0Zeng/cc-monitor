//! cc-bus 的收件箱：住这台后端的数据目录 `cc-bus/`，读写都只在这里。
//!
//! - `<会话 id>.jsonl`：那条会话的收件箱，一行一封规范信封（`bus-send` 盖好的那一份），往后加；读过的至多留 [`READ_KEEP`] 行。
//! - `state.json`：各会话的已读位置 ＋ 发信规矩的账（[`super::rules::Ledger`]）。
//!
//! 写：拿 `cc-bus/` 那一把目录锁。状态文件读—改—整份原子写；收件箱是数据层的 `Journal`（追加一行 · 末尾半行不算 · 整份换只在压实）。
//! 投一封 ＝ 锁里判规矩 → 写账（记下信件编号）→ 收件箱追加那一行；
//! 收件箱没写成 ⇒ 账写回投之前那一份；写回也不成 ⇒ 回 `unsure`（同号再投判成重放，不多投）。
//! 推已读位置 ＝ 锁里比令牌（CAS）→ 读过的超过 [`READ_KEEP`] 行就裁掉前面那些、记下裁了几行（`base`）→ 写账。
//! 位置与令牌里的行号都是绝对的（从这条会话第一封信算起），裁不改它们。
//! 读：不拿锁（状态文件整份原子换；收件箱只认整行，追加到一半的那一行不算）。

use super::rules::Ledger;
use super::wire::BusEnvelope;
use crate::common::said::Said;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 数据目录底下那一层。
pub(crate) const DIR: &str = "cc-bus";

/// 状态文件（已读位置 ＋ 账）：版本 · 上限照声明表。
const STATE: crate::common::own_state::Doc<State> =
    crate::common::own_state::Doc::of(&relay_route_core::CC_BUS_STATE_FILE);
const STATE_NAME: &str = relay_route_core::file_name_of(STATE.rel);

/// 一份收件箱：只有日志一份的账本（一行一封，不带版本，上限照声明表；追加 · 半行 · 压实都在数据层那一口）。
const INBOX: crate::common::own_state::Journal =
    crate::common::own_state::Journal::of(&relay_route_core::CC_BUS_INBOX_FILE);

/// 状态文件那一形（顶层 `version` 归读写口）。
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct State {
    /// 各会话读到第几行（行号从 1 起、从这条会话第一封信算起，裁掉的那些也算；0 ＝ 一行没读）。
    #[serde(default)]
    pub(crate) pos: BTreeMap<String, u64>,
    /// 各会话的收件箱前面裁掉了几行（读过的超过 [`READ_KEEP`] 那些）：盘上第 1 行是第 `base + 1` 封。缺 ⇒ 0。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) base: BTreeMap<String, u64>,
    #[serde(default)]
    pub(crate) ledger: Ledger,
}

/// 这台的收件箱目录（只读那几处用；写经 `Own`）。这台没有数据目录 ⇒ `None`。
pub(crate) fn dir_here() -> Option<PathBuf> {
    crate::platform::paths::data_home().map(|d| d.join(DIR))
}

/// 读出来的一段新信：令牌三格 ＋ 那几行原文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Peeked {
    /// 读那一刻的已读位置（令牌的 from，与盘上那个值逐字相等）。
    pub(crate) from: u64,
    /// 这一段的末行行号。
    pub(crate) to: u64,
    /// 末行的指纹。
    pub(crate) anchor: u64,
    /// 这一段的每一行（原文）。
    pub(crate) lines: Vec<String>,
}

impl Peeked {
    /// 两阶段读的令牌：`<from>.<to>.<末行指纹>`。
    pub(crate) fn token(&self) -> String {
        format!("{}.{}.{:016x}", self.from, self.to, self.anchor)
    }
}

/// 一行的指纹（令牌的末一格；与它比的是 commit 那一刻同一行现算的）。
fn anchor(line: &str) -> u64 {
    cmd_wire::fnv::fnv1a64(line.as_bytes())
}

/// 收件箱的路径。`sid` 先过了形状（会话 id，或读面那几条的 `bus_id_ok`），拼不出目录外。
fn inbox_of(dir: &Path, sid: &str) -> PathBuf {
    dir.join(format!("{sid}.jsonl"))
}

/// 读一份收件箱的每一整行（末尾没换行的半行是追加崩在半截，不算一封）。不在 ⇒ 空。
fn lines(dir: &Path, sid: &str) -> Result<Vec<String>, String> {
    use crate::common::own_state::Read;
    match INBOX.read_lines(&inbox_of(dir, sid)) {
        Read::Absent => Ok(vec![]),
        Read::Present(rows) => Ok(rows),
        Read::Unreadable(why) => Err(why.said),
    }
}

/// 读状态文件。不在 ⇒ 空的那一份；读不出来 ⇒ 那一句（写的那几处据此不覆盖）。
fn state(dir: &Path) -> Result<State, String> {
    use crate::common::own_state::Read;
    match STATE.read(&dir.join(STATE_NAME)) {
        Read::Absent => Ok(State::default()),
        Read::Present(s) => Ok(s),
        Read::Unreadable(why) => Err(why.said),
    }
}

/// 起点：已读位置不在 `base..=total` 里（收件箱被截短 · 换过）⇒ 从盘上第一行（`base`）读。行号都是绝对的。
fn start(pos: u64, base: u64, total: u64) -> u64 {
    if pos > total || pos < base {
        base
    } else {
        pos
    }
}

/// 一条会话此刻的位置 · 裁掉了几行（状态里没记 ⇒ 0）。
fn at_of(s: &State, sid: &str) -> (u64, u64) {
    let get = |m: &BTreeMap<String, u64>| m.get(sid).copied().unwrap_or(0);
    (get(&s.pos), get(&s.base))
}

fn io(why: impl Into<String>) -> Said {
    Said::new("io_failed", Into::<String>::into(why))
}

/// 拿 `cc-bus/` 那一把锁（目录不在先建：数据目录 ＋ 这一层）。
fn locked(
    own: &crate::platform::Own,
) -> Result<(crate::platform::fs::OwnPath, crate::platform::fs::OwnLock), Said> {
    let root = own
        .root()
        .ok_or_else(|| io(copy_core::copy_text("beOwnState.path.noHome", &[])))?;
    let dir = root.join(DIR).map_err(|e| io(e.said))?;
    for d in [&root, &dir] {
        own.ensure_dir(d).map_err(|e| {
            io(copy_core::copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &d.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ))
        })?;
    }
    let held = own.lock(&dir).map_err(|e| io(e.said))?;
    Ok((dir, held))
}

/// 读过的行至多留几行（`tail` 看得到最近读过的那些；更早的在 commit 时裁掉）。
pub(crate) const READ_KEEP: usize = 200;

/// 判据排好这一次写不成 ⇒ 真；生产恒假（排法住判据那一份：`tests::broken_now`）。
fn broken() -> bool {
    #[cfg(test)]
    let hit = tests::broken_now();
    #[cfg(not(test))]
    let hit = false;
    hit
}

/// 锁里写回状态文件。
fn put_state(
    own: &crate::platform::Own,
    dir: &crate::platform::fs::OwnPath,
    held: &crate::platform::fs::OwnLock,
    s: &State,
) -> Result<(), Said> {
    if broken() {
        return Err(io("broken by the test"));
    }
    STATE.write(own, dir, held, s).map_err(|e| io(e.said))
}

/// 锁里给一份收件箱追加一封（一行，不带换行）。
fn add_to_inbox(
    own: &crate::platform::Own,
    dir: &crate::platform::fs::OwnPath,
    held: &crate::platform::fs::OwnLock,
    sid: &str,
    line: &str,
) -> Result<(), Said> {
    if broken() {
        return Err(io("broken by the test"));
    }
    let inbox = dir.join(&format!("{sid}.jsonl")).map_err(|e| io(e.said))?;
    INBOX
        .record(own, &inbox, held, line.as_bytes())
        .map(drop)
        .map_err(|e| io(e.said))
}

/// 锁里整份换一份收件箱（压实：裁读过的 · 换回原样）。
fn put_inbox(
    own: &crate::platform::Own,
    dir: &crate::platform::fs::OwnPath,
    held: &crate::platform::fs::OwnLock,
    sid: &str,
    rows: &[String],
) -> Result<(), Said> {
    if broken() {
        return Err(io("broken by the test"));
    }
    let inbox = dir.join(&format!("{sid}.jsonl")).map_err(|e| io(e.said))?;
    INBOX
        .replace(own, &inbox, held, rows)
        .map(drop)
        .map_err(|e| io(e.said))
}

/// 这个信件编号收过没有（锁外读一遍账，判重放用；投的那一下 [`deliver`] 在锁里再判）。读不成 ⇒ 当没收过（投的那一下照实报）。
pub(crate) fn known(own: &crate::platform::Own, id: &str, now_ms: i64) -> bool {
    let Some(dir) = own
        .root()
        .and_then(|r| r.join(DIR).ok())
        .map(|d| d.as_path().to_path_buf())
    else {
        return false;
    };
    state(&dir).is_ok_and(|s| super::rules::known(&s.ledger, id, now_ms))
}

/// 投一封：锁里判规矩，收 ⇒ 收件人的收件箱加一行、记账；规矩说要敲 ⇒ 放锁之后敲门（[`super::knock`]），敲不进去信照收。
/// 重放（这个信件编号收过）⇒ 一个字节不写、不敲。拒 ⇒ 码 ＋ 原话，一个字节不写。
pub(crate) fn deliver(
    own: &crate::platform::Own,
    env: &BusEnvelope,
    now_ms: i64,
) -> Result<super::rules::Admitted, Said> {
    use super::rules::Admitted;
    let (dir, held) = locked(own)?;
    let mut s = state(dir.as_path()).map_err(io)?;
    let prior = s.clone();
    let admitted = super::rules::admit(&mut s.ledger, env, now_ms)?;
    let Admitted::Fresh { knock } = admitted else {
        return Ok(admitted);
    };
    let line = serde_json::to_string(env).map_err(|e| io(e.to_string()))?;
    // 先记账（记下信件编号）再落信：落信没成 ⇒ 账写回投之前那一份（信确实没收，同号再投照新的收）。
    put_state(own, &dir, &held, &s)?;
    if let Err(e) = add_to_inbox(own, &dir, &held, &env.to, &line) {
        return Err(match put_state(own, &dir, &held, &prior) {
            Ok(()) => e,
            Err(back) => {
                // 账里有这个编号、收件箱里没有这封：同号再投会判成重放（不多投一封），说不出真话的那一半只在这一行里。
                tracing::error!(
                    "[cc-bus] letter {} not in the inbox of {} ({}); ledger not rolled back ({})",
                    env.id,
                    env.to,
                    e.said,
                    back.said
                );
                Said::new(
                    "unsure",
                    copy_core::copy_text("beCcBus.envelope.unsure", &[]),
                )
            }
        });
    }
    drop(held);
    if knock {
        super::knock(own, env, now_ms);
    }
    Ok(admitted)
}

/// 拆令牌：`<from>.<to>.<16 位十六进制>`，`to` 至少是 1。
fn parse_token(t: &str) -> Option<(u64, u64, u64)> {
    let mut it = t.split('.');
    let from = it.next()?.parse().ok()?;
    let to: u64 = it.next()?.parse().ok()?;
    let a = it.next()?;
    if it.next().is_some() || a.len() != 16 || to == 0 {
        return None;
    }
    Some((from, to, u64::from_str_radix(a, 16).ok()?))
}

/// 两阶段读的第二跳：令牌对得上 ⇒ 把那条会话的已读位置推到 `to`，回推到了第几行。
/// 盘上的位置不是令牌的 from ⇒ `stale`（别人推过了：手上那段照常处理）；第 to 行变了 ⇒ `changed`；令牌坏 ⇒ `bad_token`。
pub(crate) fn commit(own: &crate::platform::Own, sid: &str, token: &str) -> Result<u64, Said> {
    let (from, to, want) = parse_token(token)
        .ok_or_else(|| Said::new("bad_token", format!("not a peek token: {token:?}")))?;
    let (dir, held) = locked(own)?;
    let mut s = state(dir.as_path()).map_err(io)?;
    let rows = lines(dir.as_path(), sid).map_err(io)?;
    let (cur, base) = at_of(&s, sid);
    let total = base + rows.len() as u64;
    if cur != from {
        return Err(Said::new(
            "stale",
            format!("token says from={from}, the position is already {cur}"),
        ));
    }
    let now = to
        .checked_sub(base + 1)
        .and_then(|i| rows.get(i as usize))
        .map(|l| anchor(l));
    if now != Some(want) {
        return Err(Said::new(
            "changed",
            format!("line {to} is not the one the token saw (inbox has {total} lines)"),
        ));
    }
    if to <= cur && cur <= total {
        return Err(Said::new(
            "bad_token",
            format!("to={to} is not past from={cur} and the inbox ({total} lines) was not cut"),
        ));
    }
    // 读过的至多留 `READ_KEEP` 行：更早的从盘上裁掉、`base` 加同样的行数（位置 · 令牌里的行号都是绝对的，不跟着变）。
    // 先换收件箱，账写不成 ⇒ 收件箱换回原样。
    let cut = ((to - base) as usize).saturating_sub(READ_KEEP);
    s.pos.insert(sid.to_string(), to);
    if cut == 0 {
        put_state(own, &dir, &held, &s)?;
        return Ok(to);
    }
    s.base.insert(sid.to_string(), base + cut as u64);
    put_inbox(own, &dir, &held, sid, &rows[cut..])?;
    if let Err(e) = put_state(own, &dir, &held, &s) {
        if let Err(back) = put_inbox(own, &dir, &held, sid, &rows) {
            tracing::error!(
                "[cc-bus] {sid} 的收件箱裁过、位置没写成（{}），收件箱也没换回（{}）",
                e.said,
                back.said
            );
        }
        return Err(e);
    }
    Ok(to)
}

/// 两阶段读的第一跳：纯读。没有新的 ⇒ `None`。`max` ＝ 这一段最多几行。
pub(crate) fn peek(dir: &Path, sid: &str, max: Option<usize>) -> Result<Option<Peeked>, String> {
    let rows = lines(dir, sid)?;
    let (pos, base) = at_of(&state(dir)?, sid);
    let total = base + rows.len() as u64;
    let begin = start(pos, base, total);
    if total <= begin {
        return Ok(None);
    }
    let to = match max {
        Some(m) => (begin + m as u64).min(total),
        None => total,
    };
    let lines = rows[(begin - base) as usize..(to - base) as usize].to_vec();
    Ok(Some(Peeked {
        from: pos,
        to,
        anchor: anchor(&rows[(to - base) as usize - 1]),
        lines,
    }))
}

/// 未读几封（收件箱到第几行 − 已读位置；位置不在盘上那一段里 ⇒ 整份都算未读）。
fn unread_in(rows: usize, pos: u64, base: u64) -> u64 {
    let total = base + rows as u64;
    total - start(pos, base, total)
}

/// 未读几封。
pub(crate) fn unread(dir: &Path, sid: &str) -> Result<u64, String> {
    let rows = lines(dir, sid)?.len();
    let (pos, base) = at_of(&state(dir)?, sid);
    Ok(unread_in(rows, pos, base))
}

/// 名单：每个会话 id 形状的收件箱一行（会话 id · 未读）。目录不在 ⇒ 空。
pub(crate) fn inboxes(dir: &Path) -> Result<Vec<(String, u64)>, String> {
    let rd = match crate::platform::fs::Ro::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => {
            return Err(copy_core::copy_text(
                "reason.fs.readFailed",
                &[
                    ("path", &dir.display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ))
        }
    };
    let s = state(dir)?;
    let mut out = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(sid) = name.strip_suffix(".jsonl") else {
            continue;
        };
        if cmd_wire::Sid::try_from(sid.to_string()).is_err() {
            continue;
        }
        // 一份读不出 ⇒ 那一份不进名单（名单那一格没有「读不出」这一态，不拿 0 冒充），别的照列。
        match lines(dir, sid) {
            Ok(rows) => {
                let (pos, base) = at_of(&s, sid);
                out.push((sid.to_string(), unread_in(rows.len(), pos, base)));
            }
            Err(why) => tracing::warn!("[cc-bus] {sid} 的收件箱读不出，名单不列它：{why}"),
        }
    }
    Ok(out)
}

/// 收件箱末 `n` 行（原文，只读，不推位置）。
pub(crate) fn tail(dir: &Path, sid: &str, n: usize) -> Result<Vec<String>, String> {
    let rows = lines(dir, sid)?;
    Ok(rows[rows.len().saturating_sub(n)..].to_vec())
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/bus/cc_bus_store_tests.rs"]
mod tests;
