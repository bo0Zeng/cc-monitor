//! **本机后端代窗口存大文本与拉图**（`files-text-part` · `files-text-save` · `files-pull` · `files-pull-part`）：
//! 字节在窗口进程里，过窗口与本机后端之间那一跳也有体上限（一帧 4 MiB）⇒ 窗口只按 [`RELAY_PART`] 截段装运；
//! 整份摘要 · 往那台分块（`chunk_core::stage`）· 提交（`files-commit-text`）· 逐块读回（`chunk_core::pull_capped`）都在这里。
//!
//! ```text
//! 存：窗口 ── files-text-part {ticket, seq} ＋ 体（一段）──▶ 这里攒着
//!     窗口 ── files-text-save {ticket, machine, root, rel, parts, bytes, expect} ──▶ 这里：chunk_core::stage ⇒ 那台 files-commit-text
//!          ◀── FilesWrittenReply（同 files-write-text）；摘要不符 ⇒ 那台回的 `stale` 原样交回
//! 拉：窗口 ── files-pull {ticket, machine, path, cap} ──▶ 这里：chunk_core::pull_capped（过 cap ⇒ `too_large`）
//!          ◀── {bytes, parts}；窗口再逐段 files-pull-part {ticket, seq} 取体，最后一段交出去就忘
//! ```
//!
//! 问那台那一口是 `transfer_copy` 的 [`Far`]（别台 ⇒ 它的常驻流；本机 ⇒ 入方向那一层装进来的门 [`Here`]）；判据给替身。
//! 攒着的那几份最多记 [`KEEP`] 张票（窗口一扇一份，过了扔最早的）。

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use cmd_wire::files::{
    Carries as _, FilesCommitTextReq, FilesPullPartReply, FilesPullPartReq, FilesPullReply,
    FilesPullReq, FilesTextPartReply, FilesTextPartReq, FilesTextSaveReq, FilesWrittenReply,
    RELAY_PART,
};
use cmd_wire::Machine;
use copy_core::copy_text;

use super::transfer_copy::{ask_body, By, Far, Feed, Fut};
use crate::common::said::Said;
use crate::wire::typed::{self, codes, Command};

/// 最多攒几张票（存的 · 拉的各算各的）。
pub const KEEP: usize = 8;

/// 攒着的一份：票 · 字节 · 下一段的号（存：下一段该是第几段；拉：交到第几段）。
struct Held {
    ticket: String,
    bytes: Vec<u8>,
    next: u64,
}

static TEXTS: Mutex<VecDeque<Held>> = Mutex::new(VecDeque::new());
static PULLS: Mutex<VecDeque<Held>> = Mutex::new(VecDeque::new());

fn lock(m: &'static Mutex<VecDeque<Held>>) -> MutexGuard<'static, VecDeque<Held>> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn keep(q: &mut VecDeque<Held>, h: Held) {
    q.retain(|x| x.ticket != h.ticket);
    while q.len() >= KEEP {
        q.pop_front();
    }
    q.push_back(h);
}

fn bad(why: &str) -> Said {
    crate::common::contract::malformed_said(why).coded("bad_args")
}

fn ticket_ok(t: &str) -> Result<(), Said> {
    if crate::common::batch_book::ticket_ok(t) {
        Ok(())
    } else {
        Err(bad("`ticket` must be 1-62 of [A-Za-z0-9-]"))
    }
}

/// 🔴 收一段（`files-text-part` 的本体）：段号从 0 连着来；第 0 段重起一份；接不上 ⇒ `bad_args`、已攒的不动。
pub fn text_part(req: FilesTextPartReq) -> Result<FilesTextPartReply, Said> {
    ticket_ok(&req.ticket)?;
    if req.content.is_empty() || req.content.len() > RELAY_PART {
        return Err(bad("a part carries 1..=RELAY_PART bytes"));
    }
    let mut q = lock(&TEXTS);
    if req.seq == 0 {
        let bytes = req.content.len() as u64;
        keep(
            &mut q,
            Held {
                ticket: req.ticket,
                bytes: req.content,
                next: 1,
            },
        );
        return Ok(FilesTextPartReply { bytes });
    }
    let Some(h) = q.iter_mut().find(|h| h.ticket == req.ticket) else {
        return Err(bad("no part 0 for this `ticket`"));
    };
    if h.next != req.seq {
        return Err(bad("`seq` out of order"));
    }
    h.bytes.extend_from_slice(&req.content);
    h.next += 1;
    Ok(FilesTextPartReply {
        bytes: h.bytes.len() as u64,
    })
}

/// 存盘分块那一圈不撤；送过几个字节记下来（断了时据它说第几段）。
struct Sent(u64);

impl chunk_core::Watch for Sent {
    fn stopped(&self) -> bool {
        false
    }
    fn moved(&mut self, done: u64, _total: Option<u64>) {
        self.0 = done;
    }
}

/// 一份暂存件的键：现造 16 个随机字节（同附件那一圈）。
fn fresh_key(ticket: &str) -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    let mut random = [0u8; 16];
    for (i, half) in random.chunks_mut(8).enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write(ticket.as_bytes());
        h.write_usize(i);
        h.write_u64(crate::common::time::now_ms());
        half.copy_from_slice(&h.finish().to_le_bytes());
    }
    chunk_core::key_of(random)
}

/// 🔴 交齐了，存到那台（`files-text-save` 的本体）。段数 · 字节对不上交的那几段 ⇒ `bad_args`、攒的留着；
/// 某一块没送进那台 ⇒ 那一句说第几段、共几段、原话，不发提交；提交那一步那台回的（`stale` …）原样交回。
pub async fn text_save(req: FilesTextSaveReq, far: &dyn Far) -> Result<FilesWrittenReply, Said> {
    ticket_ok(&req.ticket)?;
    let content = {
        let mut q = lock(&TEXTS);
        let Some(at) = q.iter().position(|h| h.ticket == req.ticket) else {
            return Err(bad("no parts for this `ticket`"));
        };
        let h = &q[at];
        if h.next != req.parts || h.bytes.len() as u64 != req.bytes {
            return Err(bad("`parts` / `bytes` do not match what came in"));
        }
        q.remove(at).map(|h| h.bytes).unwrap_or_default()
    };
    let total = content.len().div_ceil(chunk_core::CHUNK);
    let by = By(far);
    let mut sent = Sent(0);
    let staged = chunk_core::stage(
        &by,
        fresh_key(&req.ticket),
        content.as_slice(),
        Some(content.len() as u64),
        &mut sent,
        // 读的是内存里那一份、也不撤 ⇒ 这两口走不到；照样给一句，不 panic。
        || Said::from(String::new()).coded("cancelled"),
        |e| Said::with_raw(copy_text("reason.code.bug", &[]), e).coded("io_failed"),
    )
    .await
    .map_err(|s| {
        let seq = (sent.0 as usize) / chunk_core::CHUNK + 1;
        let said = copy_text(
            "beFilesText.chunkFailed.notice",
            &[
                ("seq", &seq.to_string()),
                ("total", &total.to_string()),
                ("why", &s.said),
            ],
        );
        s.retold(said)
    })?;
    let commit = FilesCommitTextReq {
        root: req.root,
        rel: req.rel,
        key: staged.key,
        chunks: staged.chunks,
        bytes: staged.bytes,
        expect: req.expect,
    };
    ask_body(far, &commit, None).await.map(|(r, _)| r)
}

/// 拉图那一圈不撤、进度不报（窗口那一侧等回包）。
struct Quiet;

impl chunk_core::Watch for Quiet {
    fn stopped(&self) -> bool {
        false
    }
    fn moved(&mut self, _done: u64, _total: Option<u64>) {}
}

/// 🔴 拉一份进来（`files-pull` 的本体）：攒过 `cap` 就停、码 `too_large`（那一句说上限）；拉齐了记在票名下，回字节与段数。
pub async fn pull(req: FilesPullReq, far: &dyn Far) -> Result<FilesPullReply, Said> {
    ticket_ok(&req.ticket)?;
    let cap = req.cap;
    let bytes = chunk_core::pull_capped(
        &By(far),
        req.path,
        cap,
        &mut Quiet,
        || Said::from(String::new()).coded("cancelled"),
        |t| Said::new(chunk_core::TooLarge::CODE, t.said()),
    )
    .await?;
    let reply = FilesPullReply {
        bytes: bytes.len() as u64,
        parts: bytes.len().div_ceil(RELAY_PART).max(1) as u64,
    };
    keep(
        &mut lock(&PULLS),
        Held {
            ticket: req.ticket,
            bytes,
            next: 0,
        },
    );
    Ok(reply)
}

/// 🔴 取拉齐那一份的一段（`files-pull-part` 的本体）：段号越界 · 没这张票 ⇒ `bad_args`；最后一段交出去就忘。
pub fn pull_part(req: &FilesPullPartReq) -> Result<FilesPullPartReply, Said> {
    let mut q = lock(&PULLS);
    let Some(at) = q.iter().position(|h| h.ticket == req.ticket) else {
        return Err(bad("nothing pulled for this `ticket`"));
    };
    let h = &mut q[at];
    let parts = h.bytes.len().div_ceil(RELAY_PART).max(1) as u64;
    if req.seq >= parts {
        return Err(bad("`seq` past the last part"));
    }
    let from = (req.seq as usize) * RELAY_PART;
    let to = (from + RELAY_PART).min(h.bytes.len());
    let content = h.bytes[from..to].to_vec();
    h.next = h.next.max(req.seq + 1);
    if req.seq + 1 == parts {
        q.remove(at);
    }
    Ok(FilesPullPartReply {
        seq: req.seq,
        content,
    })
}

// ═══ 生产那一份 ════════════════════════════════════════════════════════════════════════

/// 本机那一问的门：`files-stage-chunk` · `files-commit-text` · `files-read-chunk` 的本体在文件管理那一块（这一块引不到），
/// 由入方向那一层装进来（照命令名问那条命令的本体：带体进、带体出）。阻塞档：在阻塞线程上问。
pub trait Here: Send + Sync + 'static {
    fn ask(
        &self,
        cmd: &str,
        args: serde_json::Value,
        body: Option<Vec<u8>>,
    ) -> Result<cmd_wire::frame::Answer, Said>;
}

static HERE: OnceLock<Arc<dyn Here>> = OnceLock::new();

/// 装上问这台自己那一扇门（进程里第一次装的那一个算数）。
pub fn install_here(here: Arc<dyn Here>) {
    if HERE.set(here).is_err() {
        tracing::warn!("[text_relay] install_here 被调了第二次：照第一次那一份");
    }
}

/// 本机那一跳：经装进来的门，在阻塞线程上问。
struct HereFar;

impl Far for HereFar {
    fn ask<'a>(
        &'a self,
        cmd: &'static str,
        args: serde_json::Value,
        body: Option<Vec<u8>>,
    ) -> Fut<'a, Result<cmd_wire::frame::Answer, Said>> {
        let here = HERE.get().cloned();
        Box::pin(async move {
            let Some(here) = here else {
                return Err(Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()));
            };
            tokio::task::spawn_blocking(move || here.ask(cmd, args, body))
                .await
                .unwrap_or_else(|e| {
                    Err(Said::new(
                        "io_failed",
                        Said::with_raw(copy_text("reason.code.bug", &[]), e),
                    ))
                })
        })
    }
}

/// 问那台的那一口：本机 ⇒ 门；别台 ⇒ 它的常驻流。
fn far_of(machine: &Machine) -> Box<dyn Far> {
    if machine.is_local() {
        Box::new(HereFar)
    } else {
        Box::new(Feed {
            machine: machine.clone(),
        })
    }
}

// ═══ 四条命令 ══════════════════════════════════════════════════════════════════════════

codes! {
    /// `files-text-part` 只有入参不对那一种。
    pub enum FilesTextPartErr {}
}

/// `files-text-part`：收一段要存的全文。
pub struct FilesTextPart;

impl Command for FilesTextPart {
    crate::wire::typed::by_call!(FilesTextPartReq);
    type Err = FilesTextPartErr;
    fn body_in(req: &mut FilesTextPartReq, body: Option<Vec<u8>>) -> Result<(), Said> {
        typed::body_into(req, body)
    }
}

impl typed::Handle for FilesTextPart {
    type Needs = typed::needs::Nothing;
    fn run(
        req: FilesTextPartReq,
        _cx: typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<FilesTextPartReply, FilesTextPartErr>> + Send + 'static {
        async move { text_part(req).map_err(FilesTextPartErr::BadArgs) }
    }
}

codes! {
    /// `files-text-save`：那台回的码原样交（摘要不符 `stale` · 拒 `refused` · 够不到 `unreachable` · 名字认不得 `unknown_machine` · 别的 `io_failed`）。
    pub enum FilesTextSaveErr {
        Stale = "stale",
        Refused = "refused",
        Unreachable = "unreachable",
        UnknownMachine = "unknown_machine",
        IoFailed = "io_failed",
    }
}

/// 那台回的那一份 ⇒ 这条命令码表里的那一种（码表外的算 `io_failed`）。
fn save_err(s: Said) -> FilesTextSaveErr {
    let code = s.code.clone().unwrap_or_default();
    <FilesTextSaveErr as typed::Codes>::of_code(&code, s).unwrap_or_else(FilesTextSaveErr::IoFailed)
}

/// `files-text-save`：交齐了，存到那台。
pub struct FilesTextSave;

impl Command for FilesTextSave {
    crate::wire::typed::by_call!(FilesTextSaveReq);
    type Err = FilesTextSaveErr;
}

impl typed::Handle for FilesTextSave {
    type Needs = typed::needs::Nothing;
    fn run(
        req: FilesTextSaveReq,
        _cx: typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<FilesWrittenReply, FilesTextSaveErr>> + Send + 'static {
        async move {
            let far = far_of(&req.machine);
            text_save(req, &*far).await.map_err(save_err)
        }
    }
}

codes! {
    /// `files-pull`：攒过上限 `too_large`；那台回的码原样交（同 `files-text-save`）。
    pub enum FilesPullErr {
        TooLarge = "too_large",
        Refused = "refused",
        Unreachable = "unreachable",
        UnknownMachine = "unknown_machine",
        IoFailed = "io_failed",
    }
}

fn pull_err(s: Said) -> FilesPullErr {
    let code = s.code.clone().unwrap_or_default();
    <FilesPullErr as typed::Codes>::of_code(&code, s).unwrap_or_else(FilesPullErr::IoFailed)
}

/// `files-pull`：拉一份进本机后端。
pub struct FilesPull;

impl Command for FilesPull {
    crate::wire::typed::by_call!(FilesPullReq);
    type Err = FilesPullErr;
}

impl typed::Handle for FilesPull {
    type Needs = typed::needs::Nothing;
    fn run(
        req: FilesPullReq,
        _cx: typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<FilesPullReply, FilesPullErr>> + Send + 'static {
        async move {
            let far = far_of(&req.machine);
            pull(req, &*far).await.map_err(pull_err)
        }
    }
}

codes! {
    /// `files-pull-part` 只有入参不对那一种。
    pub enum FilesPullPartErr {}
}

/// `files-pull-part`：取拉齐那一份的一段（体）。
pub struct FilesPullPart;

impl Command for FilesPullPart {
    crate::wire::typed::by_call!(FilesPullPartReq);
    type Err = FilesPullPartErr;
    fn body_out(reply: &mut FilesPullPartReply) -> Option<Vec<u8>> {
        Some(reply.take_body())
    }
}

impl typed::Handle for FilesPullPart {
    type Needs = typed::needs::Nothing;
    fn run(
        req: FilesPullPartReq,
        _cx: typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<FilesPullPartReply, FilesPullPartErr>> + Send + 'static {
        async move { pull_part(&req).map_err(FilesPullPartErr::BadArgs) }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/files/text_relay_tests.rs"]
mod tests;
