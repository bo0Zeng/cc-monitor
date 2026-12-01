//! **结局簿**：带键的写命令按（命令名，编号）记结局的那一口。带键的处理器都经它进出：
//!
//! - [`enter`] ⇒ [`Entered`]：没见过 ⇒ [`Entered::Fresh`]（已记下「在做」与入参摘要、攥着这个编号的那张凭条 [`Run`]）；
//!   记过结局 ⇒ [`Entered::Replay`]（原样那份回包，处理器自己标重放）；别人正攥着 ⇒ [`Entered::Doing`]（不等，当场回）；
//!   记着「在做」却没人攥着 ⇒ [`Entered::Cut`]（断在半路：主人也说不清做没做；凭条照样交出——每一步再做都无害的处理器照新的一趟跑完，
//!   别的处理器放下它、照实回 [`cut`]）。同一编号、入参摘要对不上 ⇒ 码 `id_reused`。
//! - 凭条出门只有两种说法：[`Run::done`] 在同一把锁里写下结局；[`Run::failed`]（主人说没做成）清掉这一格，同号再交照新的一趟跑。
//!   两样都没说就落地（panic · 处理器那一趟被撤掉 · 进程没了）⇒ 留着「在做」，读成断在半路。
//! - [`ask`] ⇒ [`Asked`]：`outcome` 命令（[`ask`] 子模块）经它；只读，不等编号的锁。
//!
//! 落点：数据目录 `outcomes/<命令名>/<编号>/entry.json`（声明 `relay_route_core::OUTCOME_FILE`）。
//! 锁：编号那一格目录的锁（`Own::try_lock`，攥着跑；同一进程再试攥也攥不到）；
//! 建格 · 攥格 · 读格 · 清格这几步另在命令那一层目录的锁里做（短，不跑处理器），清理删目录与进门攥目录不交错。不同编号互不等。
//! 保留期是契约那一份 [`SEEN_KEEP_MS`]（两端待发照原编号重交的上限）；清理只靠事件（[`Run::done`] 顺手清同一条命令底下过期的格），后端零定时器。

pub mod ask;

use crate::common::own_state::{Doc, Read};
use crate::common::said::Said;
use crate::platform::fs::{Own, OwnLock, OwnPath};
use cmd_wire::sessions::record::queue::SEEN_KEEP_MS;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::sync::Mutex;

/// 一个进程里同一条命令至多多久清一回过期的格（毫秒）。
pub const SWEEP_EVERY_MS: i64 = 3_600_000;
/// 数据目录底下这一层。
const DIR: &str = relay_route_core::file_name_of(relay_route_core::OUTCOMES_DIR_REL);
/// 编号最长几个字节。
const KEY_MAX: usize = 96;
/// 命令名最长几个字节。
const CMD_MAX: usize = 64;

/// 一格：编号 · 入参摘要 · 记下那一刻（主人的钟）· 回包（没有 ⇒ 在做）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    key: String,
    digest: String,
    at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply: Option<serde_json::Value>,
}

const ENTRY: Doc<Entry> = Doc::of(&relay_route_core::OUTCOME_FILE);
const ENTRY_NAME: &str = relay_route_core::file_name_of(ENTRY.rel);

/// 编号合不合值域：1–96 字节 `[A-Za-z0-9_.-]`、首尾不是 `.`（拿它当目录名）。
fn key_ok(key: &str) -> bool {
    (1..=KEY_MAX).contains(&key.len())
        && !key.starts_with('.')
        && !key.ends_with('.')
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// 命令名合不合值域：1–64 字节小写字母 · 数字 · `-`。
fn cmd_ok(cmd: &str) -> bool {
    (1..=CMD_MAX).contains(&cmd.len())
        && cmd
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// 编号或命令名不合值域 ⇒ `bad_key`。
fn checked(cmd: &str, key: &str) -> Result<(), Said> {
    if !cmd_ok(cmd) {
        return Err(bad_key(&format!("not a command name: {cmd:?}")));
    }
    if !key_ok(key) {
        return Err(bad_key(&format!(
            "a key is 1-{KEY_MAX} of [A-Za-z0-9_.-], not starting or ending with '.': {key:?}"
        )));
    }
    Ok(())
}

/// 编号 · 命令名是发起方铸的、不是用户手敲的：不合值域是契约错（那一句照文案表，英文诊断只进原话），码 `bad_key`。
fn bad_key(detail: &str) -> Said {
    crate::common::contract::malformed_said(detail).coded("bad_key")
}

/// 那一格记的编号不是这一个（大小写不分的盘上两个编号落进同一格）⇒ `bad_key`。
fn same_key(e: &Entry, key: &str) -> Result<(), Said> {
    if e.key == key {
        return Ok(());
    }
    Err(bad_key(&format!(
        "key {key:?} lands on the slot of {:?} on this disk",
        e.key
    )))
}

/// 入参摘要：入参 JSON 的 sha256（十六进制）。
fn digest_of<Q: Serialize + ?Sized>(req: &Q) -> Result<String, Said> {
    serde_json::to_vec(req)
        .map(|b| crate::common::digest::sha256_hex(&b))
        .map_err(|e| Said::new("io_failed", format!("the request does not serialize: {e}")))
}

/// 那一格记的入参摘要不是这一份（发起方拿用过的编号交了别的内容）⇒ `id_reused`。
fn same_request(e: &Entry, digest: &str) -> Result<(), Said> {
    if e.digest == digest {
        return Ok(());
    }
    Err(Said::new(
        "id_reused",
        copy_core::copy_text("beOutcome.said.reused", &[]),
    ))
}

/// [`Entered::Doing`] 回给发起方的那一句（码 `doing`）。
pub fn doing() -> Said {
    Said::new("doing", copy_core::copy_text("beOutcome.said.doing", &[]))
}

/// [`Entered::Cut`] 放下凭条时回给发起方的那一句（码 `cut`）。
pub fn cut() -> Said {
    Said::new("cut", copy_core::copy_text("beOutcome.said.cut", &[]))
}

/// 重放时回包里没有重放那一格的处理器写的那一句。
pub fn replayed() -> String {
    copy_core::copy_text("beOutcome.said.replayed", &[])
}

fn io(at: &std::path::Path, e: &std::io::Error) -> Said {
    Said::with_raw(
        copy_core::copy_text(
            "reason.fs.writeFailed",
            &[
                ("path", &at.display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        ),
        e,
    )
    .coded("io_failed")
}

/// 没带码的失败（下层读写那几口交上来的）⇒ 照 `io_failed` 交。
fn io_coded(s: Said) -> Said {
    if s.code.is_some() {
        return s;
    }
    s.coded("io_failed")
}

/// 这条命令那一层（`make` ⇒ 一层层建出来）。
fn cmd_dir(own: &Own, cmd: &str, make: bool) -> Result<OwnPath, Said> {
    let root = own
        .root()
        .ok_or_else(|| Said::from(copy_core::copy_text("beOwnState.path.noHome", &[])))?;
    let top = root.join(DIR)?;
    let dir = top.join(cmd)?;
    if make {
        for d in [&root, &top, &dir] {
            own.ensure_dir(d).map_err(|e| io(d.as_path(), &e))?;
        }
    }
    Ok(dir)
}

/// 命令那一层的锁（建格 · 攥格 · 读格 · 清格都在它里面做；短，不跑处理器）。那一层不在 ⇒ 先建。
fn hold_cmd(own: &Own, cmd: &str) -> Result<(OwnPath, OwnLock), Said> {
    let dir = cmd_dir(own, cmd, true)?;
    let held = own.lock(&dir)?;
    Ok((dir, held))
}

/// 读那一格：不在 ⇒ `None`。
fn read(slot: &OwnPath) -> Result<Option<Entry>, Said> {
    match ENTRY.read(&slot.as_path().join(ENTRY_NAME)) {
        Read::Absent => Ok(None),
        Read::Present(e) => Ok(Some(e)),
        Read::Unreadable(s) => Err(s),
    }
}

/// 过了保留期没有（记下那一刻起满 [`SEEN_KEEP_MS`] 还记着，过了才算）。
fn expired(e: &Entry, now_ms: i64) -> bool {
    now_ms.saturating_sub(e.at_ms) > SEEN_KEEP_MS
}

/// 读出来的一格算什么（[`enter`] · [`ask`] 同一处判）。
enum Slot {
    /// 不在 · 过了保留期。
    Unseen,
    /// 记着「在做」（有没有人在跑另看锁）。
    Doing,
    /// 做了。
    Done {
        reply: serde_json::Value,
        at_ms: i64,
    },
}

/// 一格 ⇒ [`Slot`]：先判过期，再核编号（记的不是这一个 ⇒ `bad_key`），再看有没有回包。
fn judge(e: Option<Entry>, key: &str, now_ms: i64) -> Result<Slot, Said> {
    let Some(e) = e.filter(|e| !expired(e, now_ms)) else {
        return Ok(Slot::Unseen);
    };
    same_key(&e, key)?;
    Ok(match e.reply {
        None => Slot::Doing,
        Some(reply) => Slot::Done {
            reply,
            at_ms: e.at_ms,
        },
    })
}

/// [`enter`] 的结局。
#[derive(Debug)]
pub enum Entered<R> {
    /// 没见过：这一趟跑，跑完 [`Run::done`] 或 [`Run::failed`]。
    Fresh(Run),
    /// 记过结局：原样那份回包（处理器自己标重放）。
    Replay(R),
    /// 别人正攥着这个编号（同号那一趟还在跑）。
    Doing,
    /// 记着「在做」却没人攥着：断在半路，主人也说不清做没做。凭条照样攥着：每一步再做都无害的处理器照新的一趟跑完、
    /// `done` 记下；别的处理器放下它（那一格照旧断在半路）、照实回 [`cut`]。
    Cut(Run),
}

/// 「在跑」的凭条：攥着这个编号的锁（同一进程再试攥也攥不到：unix 的锁挂在每一次打开上，Windows 那一臂平台层记着本进程攥着的）。
/// 没说 `done` / `failed` 就落地 ⇒ 锁放了、那一格留着「在做」。
pub struct Run {
    own: Own,
    cmd: String,
    key: String,
    digest: String,
    slot: OwnPath,
    held: OwnLock,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Run({} {})", self.cmd, self.key)
    }
}

/// 带键的处理器进门：先按（命令名，编号）查，见 [`Entered`]。`req` 是这一趟的入参（记它的摘要，同号换了内容 ⇒ `id_reused`）；
/// `now_ms` 是这台此刻的钟。编号 · 命令名不合值域 ⇒ `bad_key`，一个字节不写。
pub fn enter<R: DeserializeOwned>(
    own: &Own,
    cmd: &str,
    key: &str,
    req: &(impl Serialize + ?Sized),
    now_ms: i64,
) -> Result<Entered<R>, Said> {
    checked(cmd, key)?;
    let digest = digest_of(req)?;
    enter_in(own, cmd, key, digest, now_ms).map_err(io_coded)
}

fn enter_in<R: DeserializeOwned>(
    own: &Own,
    cmd: &str,
    key: &str,
    digest: String,
    now_ms: i64,
) -> Result<Entered<R>, Said> {
    let (dir, _cmd_held) = hold_cmd(own, cmd)?;
    let slot = dir.join(key)?;
    own.ensure_dir(&slot).map_err(|e| io(slot.as_path(), &e))?;
    // 先核内容（在做的那一格也核：命令那一层的锁里，「在做」那一笔要么已写下、要么这一格还空着）。
    let prior = read(&slot)?.filter(|e| !expired(e, now_ms));
    if let Some(e) = &prior {
        same_key(e, key)?;
        same_request(e, &digest)?;
    }
    let Some(held) = own.try_lock(&slot).map_err(|e| io(slot.as_path(), &e))? else {
        return Ok(Entered::Doing);
    };
    let run = |held| Run {
        own: own.clone(),
        cmd: cmd.to_string(),
        key: key.to_string(),
        digest: digest.clone(),
        slot: slot.clone(),
        held,
    };
    match judge(prior, key, now_ms)? {
        Slot::Unseen => {}
        Slot::Doing => return Ok(Entered::Cut(run(held))),
        Slot::Done { reply, .. } => {
            return serde_json::from_value(reply)
                .map(Entered::Replay)
                .map_err(|e| {
                    Said::new(
                        "io_failed",
                        format!(
                            "outcome of {cmd} {key} does not read as this command's reply: {e}"
                        ),
                    )
                });
        }
    }
    let doing = Entry {
        key: key.to_string(),
        digest: digest.clone(),
        at_ms: now_ms,
        reply: None,
    };
    ENTRY.write_named(own, &slot, ENTRY_NAME, &held, &doing)?;
    Ok(Entered::Fresh(run(held)))
}

impl Run {
    /// 这一趟做成了：在同一把锁里写下结局（`reply` 原样）再放锁；顺手清同一条命令底下过期的格（[`SWEEP_EVERY_MS`] 一回）。
    /// 记不上 ⇒ 那一格留成断在半路，`Err` 交回那一句（处理器照常回它的回包，记一行日志）。
    pub fn done<R: Serialize>(self, reply: &R, now_ms: i64) -> Result<(), Said> {
        let written = serde_json::to_value(reply)
            .map_err(|e| {
                Said::new(
                    "io_failed",
                    format!(
                        "the reply of {} {} does not serialize: {e}",
                        self.cmd, self.key
                    ),
                )
            })
            .and_then(|v| {
                let e = Entry {
                    key: self.key.clone(),
                    digest: self.digest.clone(),
                    at_ms: now_ms,
                    reply: Some(v),
                };
                ENTRY
                    .write_named(&self.own, &self.slot, ENTRY_NAME, &self.held, &e)
                    .map_err(io_coded)
            });
        let (own, cmd) = (self.own.clone(), self.cmd.clone());
        drop(self);
        if sweep_due(&cmd, now_ms) {
            sweep(&own, &cmd, now_ms);
        }
        written
    }

    /// 主人说没做成（处理器回了失败、什么都没动）：清掉这一格，同号再交照新的一趟跑。清不掉 ⇒ 那一格留成断在半路、记一行日志。
    pub fn failed(self) {
        let cleared = hold_cmd(&self.own, &self.cmd)
            .map_err(|s| s.said)
            .and_then(|_cmd_held| {
                self.own
                    .clear_dir(&self.slot, &self.held)
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = cleared {
            tracing::warn!(
                "[outcome] {} {} 没做成，那一格没清掉：{e}",
                self.cmd,
                self.key
            );
        }
    }
}

/// 每条命令上次清的那一刻（这个进程里）。
static SWEPT: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());

/// 这条命令该清了没有（该清 ⇒ 顺手记下这一刻）。
fn sweep_due(cmd: &str, now_ms: i64) -> bool {
    let mut swept = SWEPT.lock().unwrap_or_else(|e| e.into_inner());
    match swept.iter_mut().find(|(c, _)| c == cmd) {
        Some((_, at)) if now_ms.saturating_sub(*at) < SWEEP_EVERY_MS => false,
        Some((_, at)) => {
            *at = now_ms;
            true
        }
        None => {
            swept.push((cmd.to_string(), now_ms));
            true
        }
    }
}

/// 清掉这条命令底下过了保留期的格（做了的 · 断在半路的都按 `atMs` 算），连同建了格却没记上「在做」的空格；
/// 正被攥着的 · 读不出的不碰。在锁外列，一格一格在命令那一层的锁里判、删（锁每回只攥一格那么久）。尽力而为。
fn sweep(own: &Own, cmd: &str, now_ms: i64) {
    let Ok(dir) = cmd_dir(own, cmd, false) else {
        return;
    };
    let Ok(rd) = crate::platform::fs::Ro::read_dir(dir.as_path()) else {
        return;
    };
    let keys: Vec<String> = rd
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|k| key_ok(k))
        .collect();
    for key in keys {
        let Ok((dir, _cmd_held)) = hold_cmd(own, cmd) else {
            return;
        };
        let Ok(slot) = dir.join(&key) else {
            continue;
        };
        let Ok(Some(held)) = own.try_lock(&slot) else {
            continue;
        };
        let gone = match read(&slot) {
            Ok(Some(e)) => expired(&e, now_ms),
            Ok(None) => true,
            Err(_) => false,
        };
        if !gone {
            continue;
        }
        if let Err(e) = own.clear_dir(&slot, &held) {
            tracing::debug!("[outcome] {cmd} {key} 过期那一格没清掉：{e}");
        }
    }
}

/// [`ask`] 的结局（`outcome` 命令照它回）。
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    /// 做了：原回包 ＋ 记下那一刻。
    Done {
        reply: serde_json::Value,
        at_ms: i64,
    },
    /// 主人这里没有这个编号做成的结局（没见过 · 过了保留期 · 没做成）：再交无害。
    Unseen,
    /// 同号那一趟正在跑。
    Doing,
    /// 断在半路：主人也说不清做没做。
    Cut,
}

/// 按（命令名，编号）问结局。只读：在命令那一层的锁里读那一格；读到「在做」再试攥一下编号的锁（不等）——
/// 攥不到 ⇒ 在跑；攥到了再读一遍（刚记下结局的那一趟已放锁）⇒ 做了，还是「在做」⇒ 断在半路。
pub fn ask(own: &Own, cmd: &str, key: &str, now_ms: i64) -> Result<Asked, Said> {
    checked(cmd, key)?;
    ask_in(own, cmd, key, now_ms).map_err(io_coded)
}

fn ask_in(own: &Own, cmd: &str, key: &str, now_ms: i64) -> Result<Asked, Said> {
    // 定了的 ⇒ `Some`；「在做」⇒ `None`（另看锁）。
    let settled = |e: Option<Entry>| -> Result<Option<Asked>, Said> {
        Ok(match judge(e, key, now_ms)? {
            Slot::Unseen => Some(Asked::Unseen),
            Slot::Doing => None,
            Slot::Done { reply, at_ms } => Some(Asked::Done { reply, at_ms }),
        })
    };
    // 那条命令一格都没记过 ⇒ 没见过（问不建目录）；看不了那一层（权限 · 盘坏）⇒ 照实失败，不说没见过。
    let dir = cmd_dir(own, cmd, false)?;
    match crate::platform::fs::Ro::metadata(dir.as_path()) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Asked::Unseen),
        Err(e) => return Err(io(dir.as_path(), &e)),
    }
    let _cmd_held = own.lock(&dir)?;
    let slot = dir.join(key)?;
    if let Some(a) = settled(read(&slot)?)? {
        return Ok(a);
    }
    // 读到了「在做」：删格都要命令那一层的锁，此刻那一格一定还在。
    let Some(held) = own.try_lock(&slot).map_err(|e| io(slot.as_path(), &e))? else {
        return Ok(Asked::Doing);
    };
    let again = settled(read(&slot)?)?;
    drop(held);
    Ok(again.unwrap_or(Asked::Cut))
}

#[cfg(test)]
#[path = "../../../../tests/backend/wire/outcome/book_tests.rs"]
mod book_tests;

#[cfg(test)]
#[path = "../../../../tests/backend/wire/outcome/keyed_scan_tests.rs"]
mod keyed_scan_tests;
