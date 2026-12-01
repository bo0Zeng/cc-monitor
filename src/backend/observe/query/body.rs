//! **按路径读会话正文、出成品** —— 后端读正文的冷路（旁路快照那一页 ·
//! 查看器整页 · 按偏移 · 按行号 · 子 agent）共用的那一个核。
//!
//! 它只做「通用的流式读取机器」那一半：切行 · 可计行编号（口径只住 `lines::counts`）· 挑哪一家来解释
//! （注册表 `agents::record_face_of`，按那份文件落在谁的根下）· 装成品。**一行在界面里是什么**住适配层（`agents/<名>/` 的 `RecordFace.parse`，出通用记录）。
//!
//! 这里**一家自己的字段一个都不读**；出口要哪几格由登记处照它交的声明统一投影（`faces/project.rs`），不在这里。
//!
//! 三种成品（都经一个 [`Reader`]）：
//! - **行摘要**（[`rows_of`]，给 monitor 旁路快照）：每个可计行 `{end, hash, record?, cwd?}` —— `end` 是这一行（含 `\n`）
//!   之后那个字节的偏移（后端读的是原始字节 ⇒ 永远说得准；没 `\n` 收尾的残尾 ⇒ `null`），`hash` 是这一行正文的摘要
//!   （续传前核「还是不是那一行」用，[`line_hash`]）。`record` 缺 ＝ 不进界面（照占号）。
//! - **记录行**（[`record_lines`]，给界面）：只装进界面的那些，`{session_id, path, seq, cwd, record}`（`JsonlLinePayload`
//!   去掉流机器那两格：`origin` 由问的那一方知道 · `skipped_from` 只属实时流）。
//! - **子运行那一页**（[`run_rows`]）：`{record, rid?}`。

use super::locate::validate_session_path;
use crate::agents::beat::contains;
use crate::agents::record::{Block, Body, Record};
use crate::agents::RecordFace;
use crate::common::said::Said;
use crate::observe::recognize::step_clock::StepClock;
use crate::platform::fs::Ro;
use crate::wire::stamp::RecordExt as _;
use cmd_wire::sessions::record::cells::RecordCell;
/// 行摘要 · 记录行的线上形住 `cmd-wire`（手机按同一份解）；记录那一格后端照原样的一团写（缺省 `Value`）。
pub use cmd_wire::sessions::record::{ReadRow, RecordLine};
use copy_core::copy_text;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// 一行正文（不含 `\n`、去掉行尾 `\r`）的摘要：FNV-1a 64。
///
/// 选它而不选 `DefaultHasher`：摘要要**跨进程**比（快照那一刻的后端与续传那一刻的后端可以是两个进程、两个版本），
/// 而 `DefaultHasher` 不承诺跨 Rust 版本稳定。不是安全用途（只防「断线期间文件被改写」那种非恶意的变化）。
pub fn line_hash(body: &[u8]) -> u64 {
    cmd_wire::fnv::fnv1a64(body)
}

/// 一页原始字节 ⇒ 逐行 `(正文, 起点, 末端)`：正文去掉 `\n` 与行尾 `\r`；起点 ＝ 这一行第一个字节的偏移；
/// 末端 ＝ 这一行（含 `\n`）之后那个字节的偏移，残尾 ⇒ `None`。
fn split_lines_full(offset: u64, bytes: &[u8]) -> Vec<(&[u8], u64, Option<u64>)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        let (seg, had_nl) = match bytes[at..].iter().position(|&b| b == b'\n') {
            Some(i) => (&bytes[at..at + i], true),
            None => (&bytes[at..], false),
        };
        let consumed = seg.len() + usize::from(had_nl);
        let end = had_nl.then(|| offset + (at + consumed) as u64);
        out.push((
            seg.strip_suffix(b"\r").unwrap_or(seg),
            offset + at as u64,
            end,
        ));
        at += consumed;
    }
    out
}

/// 一页的读法：适配层 ＋ 看的那一台的时区 ＋ 一步用时的配对表。要哪几格不归这里管：出口交的声明由登记处统一投影（`faces/project.rs`）。
///
/// 一步用时（工具调用与它的结果在两条记录上）在出页这一遍配：一页先整页解成通用记录，按文件序先 `note` 再 `time`
/// （[`StepClock`]），再序列化；同一个读法接着读的几块共用一份表。页里还有配不上的结果、又给了往回读的那一份文件
/// （[`Reader::back`]）⇒ 从这个读法头一页的起点往前读**一页的额度**，先按字节筛含那几个调用 id 的行，只解筛中的喂 `note`。
/// 再往前不读：读不到 ⇒ 那一格照没有用时的那一形（读不到就不写，不猜）。
pub struct Reader<'a> {
    face: &'a RecordFace,
    /// 看的那一台的时区（请求带来的）：成品的钟面按它写（[`crate::wire::stamp::RecordExt::stamp`]）。
    tz: crate::common::time::Tz,
    /// 没结果的调用记着的时刻。
    clock: StepClock,
    /// 这个读法见过的调用 id：一条结果的调用不在里面 ⇒ 要往回找。
    called: HashSet<String>,
    /// 往回读的那一份文件与额度；缺 ⇒ 只在读到的页里配。
    back: Option<Back>,
}

/// 往回读的那一段：哪份文件（已过围栏的真路径）· 一页的额度 · 这个读法头一页的起点（读头一页时记下）。
struct Back {
    file: PathBuf,
    page: usize,
    origin: Option<u64>,
}

/// 一页里逐行的成品：`(记录, cwd)`，不出成品的那一行 ⇒ `None`。
type Interpreted = Option<(Value, Option<String>)>;

impl<'a> Reader<'a> {
    pub fn new(face: &'a RecordFace, tz: crate::common::time::Tz) -> Self {
        Self {
            face,
            tz,
            clock: StepClock::default(),
            called: HashSet::new(),
            back: None,
        }
    }

    /// 配不上的结果往回读 `file`（已过围栏的真路径）里、这个读法头一页起点之前的 `page` 字节（一页的额度）。
    pub fn back(mut self, file: &Path, page: usize) -> Self {
        self.back = Some(Back {
            file: file.to_path_buf(),
            page,
            origin: None,
        });
        self
    }

    /// 一行交适配层解成通用记录（钟面写好）＋ cwd ＋ 读文件那一类结果的调用 id（[`crate::agents::Unsent::reads`]，配用时那一下用）：
    /// 解析不出（连 JSON 都不是）与不进界面同一个结局 —— 照占号、不出成品。
    fn parse(&self, body: &[u8], start: u64) -> Option<(Record, Option<String>, BTreeSet<String>)> {
        match (self.face.parse)(&crate::agents::Line::new(
            &String::from_utf8_lossy(body),
            start,
        )) {
            Ok(Some(t)) => Some((t.record?.stamp(&self.tz), t.cwd, t.unsent.reads)),
            Ok(None) => None,
            Err(e) => {
                tracing::debug!("record_page: 解析不出的一行（照占号、不出成品）: {e}");
                None
            }
        }
    }

    /// 一页的行（`(正文, 起点)`，文件序）⇒ 逐行的成品，与 `lines` 一一对齐：先整页解开、配好一步用时，再序列化。
    fn interpret_page(&mut self, lines: &[(&[u8], u64)]) -> Vec<Interpreted> {
        if let (Some(b), Some(&(_, start))) = (self.back.as_mut(), lines.first()) {
            b.origin.get_or_insert(start);
        }
        let mut recs: Vec<_> = lines.iter().map(|&(b, s)| self.parse(b, s)).collect();
        let mut missing: Vec<String> = Vec::new();
        for (r, _, _) in recs.iter().flatten() {
            match &r.body {
                Body::Reply { blocks, .. } => {
                    for b in blocks {
                        if let Block::ToolUse { id, .. } = b {
                            self.called.insert(id.clone());
                        }
                    }
                }
                Body::Said { blocks, .. } => {
                    for b in blocks {
                        if let Block::ToolResult { of, .. } = b {
                            if !self.called.contains(of) && !missing.contains(of) {
                                missing.push(of.clone());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !missing.is_empty() {
            self.look_back(&missing);
            self.called.extend(missing);
        }
        recs.iter_mut()
            .map(|slot| {
                let (mut rec, cwd, reads) = slot.take()?;
                self.clock.note(&rec);
                self.clock.time(&mut rec, &reads);
                Some((serde_json::to_value(rec).ok()?, cwd))
            })
            .collect()
    }

    /// 从头一页的起点往前读一页的额度：只解含 `ids` 里某个 id 的整行，把其中的调用记进表。读不动 ⇒ 不记。
    fn look_back(&mut self, ids: &[String]) {
        use std::io::{Read, Seek, SeekFrom};
        let Some(Back {
            file,
            page,
            origin: Some(origin),
        }) = &self.back
        else {
            return;
        };
        let origin = *origin;
        let lo = origin.saturating_sub(*page as u64);
        if lo >= origin {
            return;
        }
        // 带上 `lo` 前那一个字节：它是换行（或 `lo` ＝ 0）⇒ `lo` 就是行头；否则头一段是半行，丢掉。
        let from = lo.saturating_sub(1);
        let mut buf = vec![0u8; (origin - from) as usize];
        let read = Ro::open(file).and_then(|mut f| {
            f.seek(SeekFrom::Start(from))?;
            f.read_exact(&mut buf)
        });
        if let Err(e) = read {
            tracing::debug!("record_page: 往回读不动（不写用时）: {e}");
            return;
        }
        let skip = if lo == 0 {
            0
        } else {
            match buf.iter().position(|&b| b == b'\n') {
                Some(i) => i + 1,
                None => return,
            }
        };
        let hits: Vec<_> = split_starts(from + skip as u64, &buf[skip..])
            .into_iter()
            .filter(|(body, _)| ids.iter().any(|id| contains(body, id.as_bytes())))
            .filter_map(|(body, start)| self.parse(body, start))
            .collect();
        for (rec, _, _) in &hits {
            self.clock.note(rec);
        }
    }
}

/// 逐行 `(正文, 起点, 末端)` ⇒ `(正文, 起点)`（交 [`Reader::interpret_page`] 的那一形）。
fn starts_of<'b>(lines: &[(&'b [u8], u64, Option<u64>)]) -> Vec<(&'b [u8], u64)> {
    lines
        .iter()
        .map(|&(body, start, _)| (body, start))
        .collect()
}

/// 一页原始字节 ⇒ 逐行 `(正文, 起点)`（[`split_lines`] 的起点那一形）。
fn split_starts(offset: u64, bytes: &[u8]) -> Vec<(&[u8], u64)> {
    split_lines_full(offset, bytes)
        .into_iter()
        .map(|(body, start, _)| (body, start))
        .collect()
}

/// **行摘要**（旁路快照那一页，`history-read`）：页里每个可计行一条，次序同文件。
/// 相邻的认不出那几条并进前一条（[`fold_unread`]）：被并掉的那一行照占号、不再带记录。
pub fn rows_of(reader: &mut Reader<'_>, offset: u64, bytes: &[u8]) -> Vec<ReadRow> {
    let mut out: Vec<ReadRow> = Vec::new();
    let mut last: Option<usize> = None;
    let lines: Vec<_> = split_lines_full(offset, bytes)
        .into_iter()
        .filter(|(body, _, _)| super::super::lines::counts(body))
        .collect();
    let made = reader.interpret_page(&starts_of(&lines));
    for ((body, _, end), made) in lines.into_iter().zip(made) {
        let (mut record, mut cwd) = made.map_or((None, None), |(r, c)| (Some(r), c));
        if let (Some(r), Some(i)) = (&record, last) {
            if let Some(prev) = out[i].record.as_mut() {
                if fold_unread(prev, r) {
                    (record, cwd) = (None, None);
                }
            }
        }
        if record.is_some() {
            last = Some(out.len());
        }
        out.push(ReadRow {
            end,
            hash: line_hash(body),
            record,
            cwd,
            cells: Vec::new(),
        });
    }
    out
}

/// **相邻的认不出那几条并成一条**（适配层每行给一条 `unread`，并是出成品这一遍的事）：`into` 与 `next` 都是 `unread`、
/// 原因与类型都一样 ⇒ `count` 加上、`text` 照新的数重写（[`face_core::record::unread_text`]），回 `true`；否则不动、回 `false`。
/// 只看通用记录的格，不认哪一家。
pub fn fold_unread(into: &mut Value, next: &Value) -> bool {
    use crate::agents::record::Body;
    use face_core::record::unread_text;
    use serde::Deserialize as _;
    // 先按类别那一格挑（便宜）：两条都是认不出的那一类才解成通用记录看原因与类型（不按键名取字）。
    let is_unread = |v: &Value| v.get("t").and_then(Value::as_str) == Some("unread");
    if !is_unread(into) || !is_unread(next) {
        return false;
    }
    let unread = |v: &Value| match Body::deserialize(v) {
        Ok(Body::Unread {
            why, kind, count, ..
        }) => Some((why, kind, count)),
        _ => None,
    };
    let (Some((why, kind, a)), Some((why_next, kind_next, b))) = (unread(into), unread(next))
    else {
        return false;
    };
    if why != why_next || kind != kind_next {
        return false;
    }
    let count = a.saturating_add(b);
    into["count"] = json!(count);
    into["text"] = json!(unread_text(why, kind.as_deref(), count).0);
    true
}

/// 子运行那一页的一条（`history-run.rows[]`）。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct RunRow {
    /// 通用记录（同 [`RecordLine::record`]）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "crate::agents::record::Record"))]
    pub record: Value,
    /// 它的对账键（界面拿它撤那个子运行的活卡）；没有 ⇒ 这一格不出现。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rid: Option<String>,
    /// 开着的插件读记录时给这一行附的格（同 `ReadRow::cells`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<RecordCell>>")
    )]
    pub cells: Vec<RecordCell>,
}

/// **记录行**：`lines` 里第 k 个可计行的行号是 `seq + k`；只出进界面的那些；相邻的认不出那几条并进前一条（[`fold_unread`]，行号是前一条的）。`lines` 每条带它的起点字节偏移。回 `(成品, 下一个行号)`。
pub fn record_lines<'b>(
    reader: &mut Reader<'_>,
    path: &Path,
    seq: u64,
    lines: impl IntoIterator<Item = (&'b [u8], u64, Option<u64>)>,
) -> (Vec<RecordLine>, u64) {
    let sid = (reader.face.sid)(path).unwrap_or_default();
    let path_str = path.to_string_lossy();
    let mut next = seq;
    let mut out: Vec<RecordLine> = Vec::new();
    let lines: Vec<_> = lines
        .into_iter()
        .filter(|(body, _, _)| super::super::lines::counts(body))
        .collect();
    let made = reader.interpret_page(&starts_of(&lines));
    for ((_, _, end), made) in lines.into_iter().zip(made) {
        let at = next;
        next += 1;
        if let Some((record, cwd)) = made {
            if let Some(prev) = out.last_mut() {
                if fold_unread(&mut prev.record, &record) {
                    prev.end = end;
                    continue;
                }
            }
            out.push(RecordLine {
                session_id: sid.clone(),
                path: path_str.to_string(),
                seq: at,
                end,
                cwd,
                record,
                cells: Vec::new(),
            });
        }
    }
    (out, next)
}

/// [`record_lines`] 喂一页原始字节（`history-page`；`offset` 是这一页在文件里的起点）。
pub fn record_lines_of_page(
    reader: &mut Reader<'_>,
    path: &Path,
    seq: u64,
    offset: u64,
    bytes: &[u8],
) -> (Vec<RecordLine>, u64) {
    record_lines(reader, path, seq, split_lines_full(offset, bytes))
}

/// 一页子运行记录（`history-run`，`offset` 是这一页在文件里的起点）：出了记录的每一条给 `{record, rid?}`；
/// `rid` 是它的对账键（界面拿它撤那个子运行的活卡）。解析不出 / 不进界面的行跳过；相邻的认不出那几条并成一条（[`fold_unread`]）。
pub fn run_rows(reader: &mut Reader<'_>, offset: u64, bytes: &[u8]) -> Vec<RunRow> {
    let faces = crate::agents::RunFaces::of(reader.face);
    let mut out: Vec<RunRow> = Vec::new();
    let lines = split_starts(offset, bytes);
    let made = reader.interpret_page(&lines);
    for ((body, _), made) in lines.into_iter().zip(made) {
        let Some((record, _)) = made else {
            continue;
        };
        if let Some(prev) = out.last_mut() {
            if fold_unread(&mut prev.record, &record) {
                continue;
            }
        }
        let rid = super::super::lines::parse(body).and_then(|v| faces.response_id(&v));
        out.push(RunRow {
            record,
            rid,
            cells: Vec::new(),
        });
    }
    out
}

use super::locate::path_read_failed;

/// 读记录那几步（open · stat · seek · read）读不动 ⇒ `failed`：那一句与原话见 [`super::locate::unreadable`]。
fn read_failed<'p>(path: &'p Path, step: &'static str) -> impl Fn(std::io::Error) -> Said + 'p {
    let said = super::locate::unreadable(path, step);
    move |e| Said::new("failed", said(e))
}

/// 帧面按字节区间分页读一份会话的**一页**（`history-read`）。
///
/// # 为什么要分页（`C1` · 2026-09-24）
///
/// 一次性子命令把整份会话**流**回去（`io::copy`），连接关了就是 EOF；帧面是一问一答，
/// 一帧应答要整个进内存、整个过线 —— 而本仓见过 270 MB 的会话，monitor 那头单帧上限
/// 64 MiB。⇒ 调用方给 `[offset, until)`，本函数回**不超过 `page` 字节、切在行尾**的一页，
/// 外加续点 `next`；调用方循环到 `eof`。
///
/// # 切法
///
/// - 这一页之后区间里还有字节 ⇒ 切在**最后一个 `\n` 之后**，不把半行交出去；
/// - 一页里一个 `\n` 都没有（单行比 `page` 还长）⇒ 往后续读到那一行的 `\n`，
///   但**不超过 `line_cap`** —— 超了回 `oversized_line`（不许截半行冒充整行）；
/// - 区间到头（`until` 或读时的文件长度）⇒ 余下的全给，含 torn 残尾（残尾怎么处置由调用方定）。
///
/// 错误是整份 `Said`（码 ＋ 那一句 ＋ 原话）：`refused`（围栏拒）· `failed`（读失败，那一句见 [`read_failed`]）· `oversized_line`
/// （不叫 `line_too_long`：那是入方向信封的**协议级** code，命令级不许撞名）。
pub fn read_page(
    agent_home: impl crate::agents::IntoHomes,
    jsonl_path: &str,
    offset: u64,
    until: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<ReadPage, Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    use std::io::{Read, Seek, SeekFrom};
    let target =
        validate_session_path(agent_home, jsonl_path).map_err(|e| Said::new("refused", e))?;
    let mut f = Ro::open(&target).map_err(read_failed(&target, "open"))?;
    let len = f.metadata().map_err(read_failed(&target, "stat"))?.len();
    let limit = until.map_or(len, |u| u.min(len));
    if offset >= limit {
        return Ok(ReadPage {
            bytes: Vec::new(),
            next: offset,
            eof: true,
        });
    }
    f.seek(SeekFrom::Start(offset))
        .map_err(read_failed(&target, "seek"))?;
    let mut src = f.take(limit - offset);
    let mut bytes =
        cap_core::read_window(&mut src, page as u64).map_err(read_failed(&target, "read"))?;
    let reached_limit = offset + bytes.len() as u64 >= limit;
    if !reached_limit {
        match bytes.iter().rposition(|&b| b == b'\n') {
            Some(i) => bytes.truncate(i + 1),
            None => {
                // 单行比一页还长：续读到它的行尾，但不超过 `line_cap`。
                let mut more = [0u8; 64 * 1024];
                loop {
                    let k = src.read(&mut more).map_err(read_failed(&target, "read"))?;
                    if k == 0 {
                        break;
                    }
                    let done = match more[..k].iter().position(|&b| b == b'\n') {
                        Some(i) => {
                            bytes.extend_from_slice(&more[..=i]);
                            true
                        }
                        None => {
                            bytes.extend_from_slice(&more[..k]);
                            false
                        }
                    };
                    // ⚠ 上限在**每一次**续读之后判，包括找到行尾的那一次 ——
                    //   只在「没找到」那一支判的话，行尾恰好落在这一块里的超长行会被整行交出去。
                    if bytes.len() > line_cap {
                        return Err(Said::new(
                            "oversized_line",
                            copy_text(
                                "beHistoryQuery.readPage.lineTooLong",
                                &[
                                    ("lineCap", &line_cap.to_string()),
                                    ("offset", &offset.to_string()),
                                ],
                            ),
                        ));
                    }
                    if done {
                        break;
                    }
                }
            }
        }
    }
    let next = offset + bytes.len() as u64;
    Ok(ReadPage {
        bytes,
        next,
        eof: next >= limit,
    })
}

/// 从尾巴往前读**一页**（在跑的子运行从底部读起、往上翻再取上一页）：`[from, end)`，`end` ＝ `before`（缺 ⇒ 文件里最后一个整行之后，
/// 没写完的残尾不交）；`from` 切在行头、不超过 `page` 字节往前 —— 一页里连一个行头都没有（一行比 `page` 还长）⇒ 往前续读到那一行的行头，
/// 但那一行不超过 `line_cap`（超了回 `oversized_line`，同 [`read_page`]）。往前再读一页拿 `from` 当 `before`；`from` ＝ 0 ⇒ 到头了。
pub fn read_back(
    agent_home: impl crate::agents::IntoHomes,
    jsonl_path: &str,
    before: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<BackPage, Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    use std::io::{Read, Seek, SeekFrom};
    let target =
        validate_session_path(agent_home, jsonl_path).map_err(|e| Said::new("refused", e))?;
    let mut f = Ro::open(&target).map_err(read_failed(&target, "open"))?;
    let len = f.metadata().map_err(read_failed(&target, "stat"))?.len();
    // 读的都是文件长度以内、已知两头的一整段（多大由调用方的 `page` / `line_cap` 管）：读不满 ⇒ 文件在读的时候变短了，算读失败。
    let mut grab = |from: u64, to: u64| -> Result<Vec<u8>, Said> {
        let mut buf = vec![0u8; (to - from) as usize];
        f.seek(SeekFrom::Start(from))
            .map_err(read_failed(&target, "seek"))?;
        f.read_exact(&mut buf)
            .map_err(read_failed(&target, "read"))?;
        Ok(buf)
    };
    let too_long = |at: u64| {
        Said::new(
            "oversized_line",
            copy_text(
                "beHistoryQuery.readPage.lineTooLong",
                &[
                    ("lineCap", &line_cap.to_string()),
                    ("offset", &at.to_string()),
                ],
            ),
        )
    };
    let mut end = before.map_or(len, |b| b.min(len));
    if before.is_none() {
        // 残尾不交：切在最后一个整行之后（往前找那个换行，一块一块读）。
        let mut at = end;
        loop {
            if at == 0 {
                end = 0;
                break;
            }
            let lo = at.saturating_sub(64 * 1024);
            let chunk = grab(lo, at)?;
            if let Some(i) = chunk.iter().rposition(|&b| b == b'\n') {
                end = lo + i as u64 + 1;
                break;
            }
            at = lo;
        }
    }
    // 带上起点前那一个字节：它是换行（或起点 ＝ 0）⇒ 起点就是行头。
    let want = end.saturating_sub(page as u64);
    let mut lo = want.saturating_sub(1);
    let mut bytes = grab(lo, end)?;
    let line_head = |bytes: &[u8], lo: u64, s: u64| s == 0 || bytes[(s - 1 - lo) as usize] == b'\n';
    // 一页里第一个行头（不含末尾）：从 `want` 往后找。
    let first = (want..end).find(|&s| line_head(&bytes, lo, s));
    let from = match first {
        Some(s) => s,
        None => loop {
            // 一页里没有行头：那一行从更前面起，往前续读到它的行头。
            if let Some(s) = (lo..want)
                .rev()
                .find(|&s| s == 0 || (s > lo && line_head(&bytes, lo, s)))
            {
                break s;
            }
            if end - lo > line_cap as u64 {
                return Err(too_long(lo));
            }
            let earlier = lo.saturating_sub(64 * 1024);
            let mut more = grab(earlier, lo)?;
            more.extend_from_slice(&bytes);
            bytes = more;
            lo = earlier;
        },
    };
    if end - from > line_cap as u64 && first.is_none() {
        return Err(too_long(from));
    }
    bytes.drain(..(from - lo) as usize);
    Ok(BackPage {
        bytes,
        from,
        end,
        more: end < len,
    })
}

/// [`read_back`] 的一页。
#[derive(Debug, PartialEq, Eq)]
pub struct BackPage {
    /// 原始字节（整行）。
    pub bytes: Vec<u8>,
    /// 这一页从这里起（行头）；往前再读一页拿它当 `before`，0 ⇒ 到头了。
    pub from: u64,
    /// `end` 之后还有字节（往后从 `end` 接着读；残尾也算）。
    pub more: bool,
    /// 这一页到这里为止（最后一个整行之后）。
    pub end: u64,
}

/// [`read_page`] 的一页。
#[derive(Debug, PartialEq, Eq)]
pub struct ReadPage {
    /// 原始字节（调用方负责解码 —— 帧面那层用 `from_utf8_lossy`）。
    pub bytes: Vec<u8>,
    /// 下一页从这里起。
    pub next: u64,
    /// 区间到头了。
    pub eof: bool,
}

/// 帧面按**行号**取回一段（`history-lines`）：第 `[from, until)` 个可计行的原文。
///
/// # 为什么要有它
///
/// 按字节取正文（[`read_page`]）要调用方先知道字节边界 —— 那只有骨架索引给得出。
/// 没接骨架的会话（后台 tab · 老后端 · seq 对不上的）丢掉的正文就无处可回 ⇒ monitor 的重放缓冲
/// 不敢设上界（级 3）。本函数是**不依赖索引**的那条取回路：调用方只说行号。
///
/// # 口径
///
/// - 「第几行」只有一个家：[`super::super::lines::counts`]（BOM 与全空白不占号）＋ 没 `\n` 收尾的残尾不计 ——
///   与 [`tail_plan`] 的 `total` · 冷开扫描图的行号 · 实时 `line` 帧的 `seq` 同一个空间。
/// - 只交**可计行**（空行在号外，交出去调用方也不会给它编号）；第 k 条就是第 `from + k` 行。
/// - `until` 缺 ＝ 到最后一个完整行为止。
///
/// # 一帧装得下
///
/// 交出的原文累计达到 `page` 字节就停（至少交一行）；单行超过 `line_cap` ⇒ `oversized_line`
/// （同 [`read_page`]：不截半行）。停在中途时 `eof == false`、`next < until`，调用方接着要。
///
/// # 代价（写清楚）
///
/// **O(取的那一段)**：按行号照冷开那一张扫描图（[`super::locate::cold_scan`]：留着且没变 ⇒ 那一张；变长了只扫追加的那一截；
/// 不在了照骨架起步）找到要的那一段前一个可计行的起点，从那里读。不从文件头数：一份 990 MB 的记录上每次从头数，
/// 后端几天读掉几个 TB。
///
/// 错误同 [`read_page`]：`refused` · `failed` · `oversized_line`。
pub fn read_lines(
    agent_home: impl crate::agents::IntoHomes,
    jsonl_path: &str,
    from: u64,
    until: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<LinesPage, Said> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    read_lines_counted(&agent_home_v, jsonl_path, from, until, page, line_cap).map(|(p, _)| p)
}

/// [`read_lines`] 连同这一趟从记录文件里读了几个字节（判据数它）。
fn read_lines_counted(
    agent_home: &[crate::agents::AgentHome],
    jsonl_path: &str,
    from: u64,
    until: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<(LinesPage, u64), Said> {
    use super::locate::SeekError;
    // 从要的那一段前一个可计行（或它之前最近的那个行起点）起读（交出的 `end` 照它定：一行不交时 ＝ 那一行之后），行号从它数起。
    // 围栏只在取起点那一下校（它交回放行的那一份）。
    let (target, seek) =
        super::locate::line_seek(agent_home, jsonl_path, from.min(until.unwrap_or(u64::MAX)))
            .map_err(|e| match e {
                SeekError::Refused(e) => Said::new("refused", e),
                SeekError::Failed(e) => Said::new("failed", e),
            })?;
    read_lines_after(&target, seek, from, until, page, line_cap)
}

/// 照取到的起点 `(at, n0)` 读 `target`。记录只追加是前提；取图以后文件被截短或整份换掉，`at` 可能越过当前末尾或落在一行中间
/// ⇒ 那个起点作废、照实从文件头数（不从过时的起点读出错行）。
fn read_lines_after(
    target: &Path,
    (at, n0): (u64, u64),
    from: u64,
    until: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<(LinesPage, u64), Said> {
    let mut f = Ro::open(target).map_err(read_failed(target, "open"))?;
    let (at, n0) = if at_line_start(&mut f, at).map_err(read_failed(target, "read"))? {
        (at, n0)
    } else {
        (0, 0)
    };
    std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(at))
        .map_err(read_failed(target, "seek"))?;
    let mut counted = Counted { inner: f, read: 0 };
    let r = std::io::BufReader::new(&mut counted);
    // 扫描读坏了（`failed`）那一句只有原因词：这里补上是哪一份。
    let got = read_lines_at(r, (at, n0), from, until, page, line_cap).map_err(|s| {
        if s.code.as_deref() == Some("failed") {
            s.wrap(|why| path_read_failed(target, why))
        } else {
            s
        }
    })?;
    Ok((got, counted.read))
}

/// `at` 此刻还是 `f` 里的一个行起点（文件头 · 或前一个字节是 `\n`，且不越过末尾）。
fn at_line_start(f: &mut crate::platform::fs::RoFile, at: u64) -> std::io::Result<bool> {
    use std::io::{Read as _, Seek as _};
    if at == 0 {
        return Ok(true);
    }
    if f.metadata()?.len() < at {
        return Ok(false);
    }
    f.seek(std::io::SeekFrom::Start(at - 1))?;
    let mut b = [0u8; 1];
    f.read_exact(&mut b)?;
    Ok(b[0] == b'\n')
}

/// 数从里面读出了几个字节的读者。
struct Counted<R> {
    inner: R,
    read: u64,
}

impl<R: std::io::Read> std::io::Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}

/// [`read_lines`] 的内核：`r` 已定位在字节 `at`，那里起的头一个可计行是第 `n0` 行（`n0 <= from`；从文件头读 ＝ `(0, 0)`）。
/// **纯 I/O 泛型**，单测直接喂字节。读端读坏了 ⇒ `failed`，那一句只有原因词（这里不知道读的是哪一份），
/// 由手上有路径的调用方补成整句（[`read_lines_after`]）。
pub fn read_lines_at<R: std::io::BufRead>(
    r: R,
    (at, n0): (u64, u64),
    from: u64,
    until: Option<u64>,
    page: usize,
    line_cap: usize,
) -> Result<LinesPage, Said> {
    let until = until.unwrap_or(u64::MAX);
    let mut lines: Vec<String> = Vec::new();
    let mut starts: Vec<u64> = Vec::new();
    let mut ends: Vec<u64> = Vec::new();
    let mut bytes: usize = 0;
    let mut n: u64 = n0; // 下一个可计行的行号
    let mut end: u64 = at; // 最后一个数到的可计行之后
    let mut rows = super::super::lines::Lines::new(r, at);
    let eof = loop {
        if n >= until {
            break false;
        }
        let Some(row) = rows.next().map_err(|e| {
            Said::new(
                "failed",
                Said::with_raw(copy_core::io_reason(e.kind()), format!("scan failed: {e}")),
            )
        })?
        else {
            break true; // 文件到头；torn 残尾不计（同 `tail_plan`）
        };
        let (start, pos, body) = (row.at, row.at + row.whole.len() as u64, row.body());
        if !super::super::lines::counts(body) {
            continue;
        }
        let at = n;
        n += 1;
        end = pos;
        if at < from {
            continue;
        }
        if body.len() > line_cap {
            return Err(Said::new(
                "oversized_line",
                copy_text(
                    "beHistoryQuery.readLinesFrom.lineTooLong",
                    &[("at", &at.to_string()), ("lineCap", &line_cap.to_string())],
                ),
            ));
        }
        bytes += body.len();
        lines.push(String::from_utf8_lossy(body).into_owned());
        starts.push(start);
        ends.push(pos);
        if bytes >= page {
            break false;
        }
    };
    let next = from + lines.len() as u64;
    Ok(LinesPage {
        from,
        lines,
        starts,
        ends,
        next,
        end,
        eof,
    })
}

/// [`read_lines`] 的一段。不变量：`next == from + lines.len()`。
#[derive(Debug, PartialEq, Eq)]
pub struct LinesPage {
    /// 第一条的行号（＝ 请求里的 `from`）。
    pub from: u64,
    /// 可计行的原文（不含行尾 `\n`；`\r` 与 BOM 原样留着，调用方剥）。
    pub lines: Vec<String>,
    /// 每一条在文件里的起点字节偏移（与 `lines` 逐条对齐）。
    pub starts: Vec<u64>,
    /// 每一条（含 `\n`）之后那个字节（与 `lines` 逐条对齐）。
    pub ends: Vec<u64>,
    /// 下一段从这一行起。
    pub next: u64,
    /// 最后一个数到的可计行之后那个字节（交出的 · 跳过的都算；残尾不算）。
    pub end: u64,
    /// 读到了最后一个完整行之后（后面没有了）。
    pub eof: bool,
}

// 判据夹具（照记录树那一家读一页、成品摊成 JSON）：本包的判据与上层判据经 `test-support` 共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../tests/backend/observe/query/body_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../../tests/backend/observe/query/body_tests.rs"]
mod tests;
