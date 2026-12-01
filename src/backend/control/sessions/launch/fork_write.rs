//! 分叉（帧命令 `session-fork` 与起新会话带 `forkFrom` 的本体）：在**远端本地**把一个会话从指定消息处分叉出一个新会话文件。
//!
//! # 为什么这一步必须在后端里做
//!
//! 分叉要读 jsonl 里分叉点的祖先链（从尾往前逐行读到那一串的根为止，不整读）。真机会话动辄几十 MB 到几百 MB ——
//! 为了分叉把它拉过 ssh 再算完写回去，是两趟大文件传输。backend 就跑在会话所在那台机器上，读写都是本地。
//!
//! # ★ 本模块只会新建
//!
//! 写经 [`crate::platform::fs::NewFile`]：那只手只有一件事 —— `O_EXCL` 新建一份此前不存在的文件、一次写满；
//! 目标已存在直接失败。删、改名、复制、截断、追加、覆盖、建目录它都没有（projects 目录本来就在）。
//! 它由分叉那两条命令（`session-fork` · `session-open`）在各自的实现里领，别处拿不到。
//!
//! 这条边界背后的判据不是「backend 不许碰文件系统」，而是
//! **「backend 不许改动用户既有数据」**。`O_EXCL` 新建一个此前不存在的文件不违反后者
//! —— 详见 `src/doc/INVARIANTS.md` I7 与。
//!
//! # 变换逻辑不在这里
//!
//! 记录变换住适配层 `agents/claudecode/branch.rs`，经注册表那一格够它（`agents::build_branch_records`）。
//! 自己叉的那一家（`BranchFace::Own`）不经这里写：起会话那一条（[`fork_for_launch`]）把叉交给它，本模块一个文件都不写。
//!
//! # ★**「找文件」也不在这里**
//!
//! 定位源文件只有一份，入参是 sid：住适配层、经注册表那一格够（`agents::find_session_in`）。
//!
//! ⇒ 本模块只做：**从尾往前逐行读（[`TailFile`]）→ 调变换 → `O_EXCL` 落盘**。
//! 🔴 **写那一半刻意留在这里**（「找」归适配层，「写」不归）——
//! 写经分叉那只只会新建的手（`NewFile`）。

use crate::common::said::Said;
use crate::platform::fs::{NewFile, NewFileFail};
use cap_core::{Cap, Over};
use std::path::Path;

/// 本体落完盘的结果（帧面回包由它 ＋ `launch` 那三格拼成 [`Forked`]）。
#[derive(Debug)]
struct ForkResult {
    session_id: String,
    jsonl_path: String,
    /// 按 sid 找到的源会话（帧面拿它收「分叉之后起」的事实）。
    source: crate::agents::SessionAt,
}

/// `session-fork` 的入参：从 `sid` 那条会话的 `uuid` 那条消息处分叉。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct ForkReq {
    /// 源会话 id（只收 sid、不收路径：按 sid 在记录树里找那份文件）。
    pub(crate) sid: String,
    /// 从哪条消息处分叉。
    pub(crate) uuid: String,
}

/// `session-fork` 的回包。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct Forked {
    /// 新会话的 id。
    pub(crate) session_id: String,
    /// 新会话的落点（源文件同目录，`O_EXCL` 新建：撞了就失败，绝不覆盖）。
    pub(crate) jsonl_path: String,
    /// 起分叉出来的新会话要的三格。
    pub(crate) launch: super::fork_launch::Launch,
}

crate::wire::typed::codes! {
    /// `session-fork` 的码。
    pub enum ForkErr {
        /// 记录树读不出 · 源会话找不着 · 那条消息不在 · 落盘失败。
        ForkFailed = "fork_failed",
    }
}

/// 分叉时源会话 jsonl 的单行上限；有一行超了这一趟分叉整个失败（硬报错，原话写哪一行多长）。
///
/// 整份不设上限：从尾往前逐行读、读到分叉点那一串的根就停，内存只跟这一串的行数与最长的一行成正比
/// （带子 agent 结果的长会话整份过 256MB 在真机上出现过）。一行在内存里要整行放下，这一道挡的是那一行。
const MAX_RECORD_LINE_BYTES: Cap = Cap {
    bytes: 256 * 1024 * 1024,
    over: Over::HardError,
};

/// 从尾往前一次读多少字节（一行比它长时按已攒的长度翻倍读，拼接摊下来是线性的）。
const TAIL_BLOCK: u64 = 64 * 1024;

/// 源会话 jsonl 从尾往前逐行读的那只手（[`crate::agents::BackLines`]）：只认普通文件（跟链接，挡掉 FIFO / 设备）；
/// 只读打开那一刻的长度以内（会话还在长，后追加的不看）。每行去掉 BOM 与首尾空白（口径同整读：剥 BOM、跳空行、坏行由那一家忽略）。
struct TailFile {
    f: crate::platform::fs::RoFile,
    /// `buf` 是文件 `[start, start + buf.len())` 那一截，里面还没交出去的行。
    start: u64,
    buf: Vec<u8>,
    /// `buf` 开头这么多字节还没找过换行（之后的都找过、没有）。
    unsearched: usize,
    done: bool,
    cap: Cap,
    block: u64,
    /// 往前找行读过的字节数（判据数它：读到根就停，之前的不读）。
    scanned: u64,
}

impl TailFile {
    fn open(path: &Path, cap: Cap, block: u64) -> Result<TailFile, Said> {
        use crate::platform::fs::Ro;
        let io = |e: std::io::Error| Said::with_raw(copy_core::io_reason(e.kind()), e);
        let not_regular = || Said::from(copy_core::copy_text("reason.fs.notRegular", &[]));
        // 先看类型再打开：打开一个 FIFO 会卡住等写端。
        if !Ro::metadata(path).map_err(io)?.is_file() {
            return Err(not_regular());
        }
        let f = Ro::open(path).map_err(io)?;
        let meta = f.metadata().map_err(io)?;
        if !meta.is_file() {
            return Err(not_regular());
        }
        Ok(TailFile {
            f,
            start: meta.len(),
            buf: Vec::new(),
            unsearched: 0,
            done: false,
            cap,
            block: block.max(1),
            scanned: 0,
        })
    }

    fn read_at(&mut self, at: u64, len: u64) -> Result<Vec<u8>, Said> {
        use std::io::{Read as _, Seek as _};
        let io = |e: std::io::Error| Said::with_raw(copy_core::io_reason(e.kind()), e);
        self.f.seek(std::io::SeekFrom::Start(at)).map_err(io)?;
        let mut out = vec![0u8; usize::try_from(len).unwrap_or(usize::MAX)];
        self.f.read_exact(&mut out).map_err(io)?;
        Ok(out)
    }

    /// 超上限那一行：止于 `end`，往前找到它的起点（只找换行、不攒），报哪一行（起点）多长。
    fn over_line(&mut self, end: u64) -> Said {
        let mut at = self.start;
        let line_start = loop {
            if at == 0 {
                break 0;
            }
            let n = at.min(self.block);
            at -= n;
            let Ok(chunk) = self.read_at(at, n) else {
                break at;
            };
            self.scanned += n;
            if let Some(i) = chunk.iter().rposition(|&b| b == b'\n') {
                break at + i as u64 + 1;
            }
        };
        self.over_line_at(line_start, end - line_start)
    }

    /// 起点已知的那一行超上限：报哪一行（起点）多长。
    fn over_line_at(&self, at: u64, len: u64) -> Said {
        Said::with_raw(
            copy_core::over_cap_text(self.cap.bytes, Some(len)),
            format!("line at byte {at}: {len} bytes"),
        )
    }

    fn line(&self, at: u64, bytes: &[u8]) -> crate::agents::BackLine {
        let text = String::from_utf8_lossy(bytes);
        crate::agents::BackLine {
            pos: crate::agents::LinePos {
                at,
                len: bytes.len() as u64,
            },
            // 剥 BOM 与两端空白只有一份口径（通用记录的一行）。
            text: crate::agents::Line::new(&text, at).text().to_string(),
        }
    }
}

impl crate::agents::BackLines for TailFile {
    fn prev(&mut self) -> Result<Option<crate::agents::BackLine>, Said> {
        loop {
            if self.done {
                return Ok(None);
            }
            if let Some(i) = self.buf[..self.unsearched]
                .iter()
                .rposition(|&b| b == b'\n')
            {
                let at = self.start + i as u64 + 1;
                let bytes = self.buf.split_off(i + 1);
                self.buf.truncate(i);
                self.unsearched = i;
                if bytes.len() as u64 > self.cap.bytes {
                    return Err(self.over_line_at(at, bytes.len() as u64));
                }
                return Ok(Some(self.line(at, &bytes)));
            }
            if self.start == 0 {
                self.done = true;
                let bytes = std::mem::take(&mut self.buf);
                if bytes.len() as u64 > self.cap.bytes {
                    return Err(self.over_line_at(0, bytes.len() as u64));
                }
                return Ok(Some(self.line(0, &bytes)));
            }
            if self.buf.len() as u64 > self.cap.bytes {
                let end = self.start + self.buf.len() as u64;
                return Err(self.over_line(end));
            }
            let n = self.start.min(self.block.max(self.buf.len() as u64));
            self.start -= n;
            let mut chunk = self.read_at(self.start, n)?;
            self.scanned += n;
            chunk.extend_from_slice(&self.buf);
            self.buf = chunk;
            self.unsearched = usize::try_from(n).unwrap_or(usize::MAX);
        }
    }

    fn record_at(&mut self, pos: crate::agents::LinePos) -> Result<serde_json::Value, Said> {
        let bytes = self.read_at(pos.at, pos.len)?;
        let line = self.line(pos.at, &bytes);
        serde_json::from_str(&line.text).map_err(|e| {
            Said::with_raw(
                copy_core::copy_text("reason.content.unparsable", &[]),
                format!("line at byte {}: {e}", pos.at),
            )
        })
    }
}

/// 生成一个新 sid。**不引 uuid crate**（backend 依赖表刻意极简，见 Cargo.toml 抬头）：
/// 用「时间 + 进程 id + 源 sid 的哈希」拼一个 v4 形状的串。
///
/// 唯一性不靠这个串本身保证 —— **靠 `O_EXCL`**：撞了就直接失败，绝不覆盖。
fn new_session_id(source_sid: &str) -> String {
    use std::hash::{Hash, Hasher};
    let nanos = crate::common::time::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    source_sid.hash(&mut h);
    std::process::id().hash(&mut h);
    nanos.hash(&mut h);
    let a = h.finish();
    let mut h2 = std::collections::hash_map::DefaultHasher::new();
    a.hash(&mut h2);
    nanos.hash(&mut h2);
    let b = h2.finish();
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (a >> 32) as u32,
        (a >> 16) as u16,
        (a & 0x0fff) as u16,
        ((b >> 48) as u16 & 0x3fff) | 0x8000,
        b & 0xffff_ffff_ffff
    )
}

/// 帧面 `session-fork` 的本体：两个 id 过放行判定 → [`run_inner`]（读 → 适配层变换 → `O_EXCL` 落盘）。
///
/// 本机远端都经那台机器常驻后端的长连接说这一条。家目录由顶层壳 `fork_face` 交进来（本层自己找就得问 `observe::`，反向边）；
/// 判据直接喂夹具家目录。回包比本体多一格 `launch`：由入口按「按 sid 找到的源会话 ＋ 源 sid」收齐交回，本层不读观测层。
pub fn fork_at(
    nf: &NewFile,
    agent_home: impl crate::agents::IntoHomes,
    req: &ForkReq,
    launch: &dyn Fn(&crate::agents::SessionAt, &str) -> super::fork_launch::Launch,
) -> Result<Forked, ForkErr> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    let res = fork_checked(nf, agent_home, &req.sid, &req.uuid)
        .map_err(crate::wire::typed::of_fail_with(ForkErr::ForkFailed))?;
    Ok(Forked {
        launch: launch(&res.source, &req.sid),
        session_id: res.session_id,
        jsonl_path: res.jsonl_path,
    })
}

/// 源会话起在哪个目录：问按 sid 找到它的那一家（`at.kind`）的记录面，不照路径另认。那一家记录里没有这件事 ⇒ `None`。
pub fn source_cwd_among(
    registry: &[crate::agents::Adapter],
    at: &crate::agents::SessionAt,
) -> Option<String> {
    crate::agents::adapter_among(registry, at.kind)
        .and_then(|a| a.records)
        .and_then(|r| r.project_dir)
        .and_then(|f| f(&at.file))
}

/// [`source_cwd_among`] 照这个后端的注册表。
pub fn source_cwd(at: &crate::agents::SessionAt) -> Option<String> {
    source_cwd_among(crate::agents::REGISTRY, at)
}

/// 起新会话那一条（`session-open` 新起带 `fork`）叉：照源会话那一家的分叉面（[`crate::agents::BranchFace`]），回新会话的 sid。
pub fn fork_for_launch(
    nf: &NewFile,
    agent_home: impl crate::agents::IntoHomes,
    sid: &str,
    uuid: &str,
) -> Result<String, crate::common::said::Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    fork_for_launch_among(crate::agents::REGISTRY, nf, agent_home, sid, uuid)
}

/// [`fork_for_launch`] 的可喂夹具那一半。两个 id 先过放行判定，再按 sid 找源会话、问它归的那一家怎么叉：
/// 自己叉 ⇒ 交给它（入参是家目录 · 源 sid · 那条消息），回它交回的 sid，本层一个文件都不写；改写 ⇒ 同 [`fork_at`] 那一份本体。
pub fn fork_for_launch_among(
    registry: &[crate::agents::Adapter],
    nf: &NewFile,
    agent_home: impl crate::agents::IntoHomes,
    sid: &str,
    uuid: &str,
) -> Result<String, crate::common::said::Said> {
    use crate::agents::{BranchFace, OwnFork};
    let agent_home = agent_home.into_homes_among(registry);
    let agent_home: &[crate::agents::AgentHome] = &agent_home;
    ids_ok(sid, uuid)?;
    let failed = |m: String| crate::common::said::Said::new("fork_failed", m);
    let at = crate::agents::find_session_in_among(registry, agent_home, sid)
        .map_err(|m| not_found(sid, m).coded("fork_failed"))?;
    // 认家只照按 sid 找到的那一家（`SessionAt::kind`），不照路径另认。
    let branch = crate::agents::adapter_among(registry, at.kind)
        .and_then(|a| a.records)
        .and_then(|r| r.branch);
    match branch {
        Some(BranchFace::Own(own)) => own(&OwnFork {
            home: &at.home,
            sid,
            message: uuid,
        })
        // 〔`INVARIANTS §47` ①〕交回的 sid 要进恢复那一行与轮换的键：用它的这一侧在这里判，不像会话 id ⇒ 当没叉成。
        .and_then(|new| {
            if shell_quote_core::session_id_ok(&new) {
                Ok(new)
            } else {
                Err(crate::agents::ForkFail::Failed)
            }
        })
        .map_err(|f| failed(fork_fail_said(&f, sid)).coded(fork_fail_code(&f))),
        _ => rewrite(registry, nf, at, sid, uuid)
            .map(|r| r.session_id)
            .map_err(|s| s.coded("fork_failed")),
    }
}

/// 那一家自己叉不成交哪个码：叉了没等到回话（`Unsure`）⇒ `fork_unsure`（那一趟已收场、票不记：同一张票再交会再叉一次，界面不再核）；
/// 别的 ⇒ `fork_failed`。
fn fork_fail_code(f: &crate::agents::ForkFail) -> &'static str {
    match f {
        crate::agents::ForkFail::Unsure => "fork_unsure",
        crate::agents::ForkFail::NoTurn { .. } | crate::agents::ForkFail::Failed => "fork_failed",
    }
}

/// 那一家自己叉不成的码 ⇒ 文案表那一句。
fn fork_fail_said(f: &crate::agents::ForkFail, sid: &str) -> String {
    use crate::agents::ForkFail;
    match f {
        ForkFail::NoTurn { message } => {
            copy_core::copy_text("beSessionNew.fork.noTurn", &[("msgId", message)])
        }
        ForkFail::Failed => copy_core::copy_text("beSessionNew.fork.failed", &[("sid", sid)]),
        ForkFail::Unsure => copy_core::copy_text("beSessionNew.fork.unsure", &[("sid", sid)]),
    }
}

/// 两个 id 先过放行判定，再交 [`run_inner`]。
fn fork_checked(
    nf: &NewFile,
    agent_home: impl crate::agents::IntoHomes,
    sid: &str,
    uuid: &str,
) -> Result<ForkResult, crate::common::said::Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    ids_ok(sid, uuid)?;
    run_inner(nf, agent_home, sid, uuid).map_err(|s| s.coded("fork_failed"))
}

/// 源 sid 与消息 id 过放行判定；不过 ⇒ `bad_args` 与那一句。
fn ids_ok(sid: &str, uuid: &str) -> Result<(), crate::common::said::Said> {
    // 〔`INVARIANTS §47` ①〕两个 id 在这里先过放行判定（界面经通道直说、不再判；本侧 = 真去用它的这一侧）：
    //   判定只有共享那一份 `session_id_ok`，这里只把「长度不对」与「形状不对」分成两句话。
    for (what, id) in [
        (
            copy_core::copy_text("rsRemoteBranch.what.sourceId", &[]),
            sid,
        ),
        (
            copy_core::copy_text("rsRemoteBranch.what.messageId", &[]),
            uuid,
        ),
    ] {
        if !shell_quote_core::session_id_ok(id) {
            let said = if id.len() > shell_quote_core::SESSION_ID_MAX {
                copy_core::copy_text("rsRemoteBranch.forkId.badLength", &[("what", &what)])
            } else {
                copy_core::copy_text("rsRemoteBranch.forkId.badChar", &[("what", &what)])
            };
            return Err(crate::common::said::Said::new("bad_args", said));
        }
    }
    Ok(())
}

fn run_inner(
    nf: &NewFile,
    agent_home: impl crate::agents::IntoHomes,
    source_sid: &str,
    message_uuid: &str,
) -> Result<ForkResult, Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    // 🔴 「找文件」**这一句就是全部** —— 本模块只交家目录，每一家在自己的记录根下找（适配层的知识）。
    let at = crate::agents::find_session_in(agent_home, source_sid)
        .map_err(|m| not_found(source_sid, m))?;
    rewrite(crate::agents::REGISTRY, nf, at, source_sid, message_uuid)
}

/// 按 sid 找不到源会话 ⇒ 文案表那一句，适配层说的进原话。
fn not_found(sid: &str, m: String) -> Said {
    Said::with_raw(
        copy_core::copy_text("beSessionNew.fork.notFound", &[("sid", sid)]),
        m,
    )
}

/// 改写那一形：从尾往前读源记录 → 找到它的那一家（`at.kind`，不照路径另认）改写（自己叉的那一家照实拒）→ `O_EXCL` 落一份新记录。
/// 每种拒法上屏只出文案表那一句。
fn rewrite(
    registry: &[crate::agents::Adapter],
    nf: &NewFile,
    at: crate::agents::SessionAt,
    source_sid: &str,
    message_uuid: &str,
) -> Result<ForkResult, Said> {
    let forked = rewrite_with(
        registry,
        nf,
        at,
        source_sid,
        message_uuid,
        MAX_RECORD_LINE_BYTES,
    )?;
    Ok(forked)
}

/// [`rewrite`] 的单行上限可注入那一半。新记录在读完 · 改写完之后才一次建出来：读到一半失败（单行超上限 · 读不动）不留文件。
fn rewrite_with(
    registry: &[crate::agents::Adapter],
    nf: &NewFile,
    at: crate::agents::SessionAt,
    source_sid: &str,
    message_uuid: &str,
    line_cap: Cap,
) -> Result<ForkResult, Said> {
    use crate::agents::BranchFail;
    let kind = at.kind;
    let source = &at.file;
    // 每种拒法：文案表那一句（带源 sid），下层说的进原话（不上句子）。
    let read_failed = |e: Said| {
        Said::with_raw(
            copy_core::copy_text("beSessionNew.fork.readSource", &[("sid", source_sid)]),
            source.display(),
        )
        .and_raw(Some(&e.said))
        .and_raw(e.raw.as_deref())
    };
    let mut tail = TailFile::open(source, line_cap, TAIL_BLOCK).map_err(read_failed)?;
    let new_sid = new_session_id(source_sid);
    let records = crate::agents::build_branch_records(
        registry,
        kind,
        &mut tail,
        message_uuid,
        source_sid,
        &new_sid,
    )
    .map_err(|f| match f {
        BranchFail::Read(e) => read_failed(e),
        BranchFail::Refuse(m) => Said::with_raw(
            copy_core::copy_text("beSessionNew.fork.noBranch", &[("sid", source_sid)]),
            m,
        ),
    })?;

    // 落点 = 源文件同目录（那已是 projects 下某个项目目录），文件名 = 新 sid。
    let file_name = crate::agents::record_tree_among(registry, kind)
        .map(|t| (t.file_name)(&new_sid))
        .ok_or_else(|| {
            Said::with_raw(
                copy_core::copy_text("beSessionNew.fork.noFileName", &[("sid", source_sid)]),
                kind,
            )
        })?;
    let out_path = source.with_file_name(file_name);
    write_new_file(nf, &out_path, &records).map_err(|f| {
        let (said, e) = match f {
            NewFileFail::Create(e) => (
                copy_core::copy_text("beSessionNew.fork.create", &[("sid", source_sid)]),
                e,
            ),
            NewFileFail::Write(e) => (
                copy_core::copy_text("beSessionNew.fork.write", &[("sid", source_sid)]),
                e,
            ),
        };
        Said::with_raw(said, format!("{}: {e}", out_path.display()))
    })?;

    Ok(ForkResult {
        session_id: new_sid,
        jsonl_path: out_path.to_string_lossy().into_owned(),
        source: at,
    })
}

/// **唯一的写盘处**。`create_new(true)` = `O_EXCL`：
/// 目标已存在直接失败，既消掉 `exists()→write` 的 TOCTOU 窗口，
/// 也自证「绝不覆盖任何现存会话」——两个 monitor 同时分叉同一会话时，
/// 后到的那个会拿到错误而不是把先到的那份盖掉。
fn write_new_file(
    nf: &NewFile,
    out_path: &Path,
    records: &[serde_json::Value],
) -> Result<(), NewFileFail> {
    // 写失败（磁盘满等）也要把原因带回 UI —— 静默半截文件比报错糟得多（那一句由调用方照哪一步失败说）。
    nf.create(out_path, body_of(records).as_bytes())
}

/// 新记录落盘的字节：一条一行。
fn body_of(records: &[serde_json::Value]) -> String {
    let mut body = String::new();
    for rec in records {
        body.push_str(&rec.to_string());
        body.push('\n');
    }
    body
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/launch/fork_write_tests.rs"]
mod tests;
