//! 读一份会话记录的那几条帧命令（typed，`wire/typed.rs`）：按字节分页（`history-read` · `history-page`）·
//! 按行号（`history-lines`）· 一个子运行（`history-run`）· 尾段在哪（`history-tail`）· 主线外（`history-branch`）·
//! 记录还在不在（`history-record`）· 这台上需手动的会话（`sessions-needs`）· 会话事实（`history-facts`）· 骨架索引等几条扫描。
//!
//! 查询本体住 `observe/query/`，这里只有线上那三个类型和接线；家目录是参数（判据拿夹具喂 `*_at`）。
//! 入方向不许出现 `observe::` 的那条线照旧：本文件住 `faces/`，与 `read_face` 同一层。

use crate::observe::query::body::{fold_unread, ReadRow, RecordLine, RunRow};
use crate::observe::query::branch::{branch_page, Branch, BranchReq};
use crate::observe::query::index::{index_page, HistoryIndex, HistoryIndexReq};
use crate::observe::query::inputs::{user_inputs_page, UserInputs, UserInputsReq};
use crate::observe::query::locate::{self, RecordProbe};
use crate::observe::query::tail::TailPlan;
use crate::observe::query::turns::{HistoryTurns, HistoryTurnsReq};
use crate::observe::query::{body, jlen, tail, ENVELOPE_BYTES};
use crate::wire::typed::{self, codes, of_fail_with, Command};
use crate::wire::SessionFaceExt as _;
pub(crate) use cmd_wire::sessions::asks::needs::{NeedsList, SessionsNeedsReq};
/// 这两条的回包住 `cmd-wire`（手机按同一份解，记录那一格按完整记录）；后端写的那一份记录是原样的一团（缺省 `Value`）。
pub(crate) use cmd_wire::sessions::record::{
    HistoryImage, HistoryLines, HistoryRead, HistoryReadReq,
};
pub(crate) use cmd_wire::sessions::session::{Held, HistoryTail, HistoryTailReq, TailHow};
use std::path::Path;

use crate::sessions::record::read_face::{
    answer_off_of, dress_ask, reader, record_face, too_large, LINES_CAP_BYTES, LINE_CAP_BYTES,
    READ_PAGE_BYTES,
};
use crate::wire::REPLY_PAGE_BYTES;

/// 整份回包过 [`LINES_CAP_BYTES`] ⇒ `too_large` 那一句（不截断：截断的清单会被当成完整的用）。
fn over_cap<T: serde::Serialize>(reply: &T) -> Option<String> {
    let size = serde_json::to_vec(reply).map_or(0, |b| b.len());
    (size > LINES_CAP_BYTES.as_len()).then(|| too_large(size).said)
}

/// 这台各家的家（有本机布局的每一家，[`crate::agents::local_homes`]）。
fn home() -> Vec<crate::agents::AgentHome> {
    crate::agents::local_homes()
}

/// 按字节分页那几条的码：围栏外 ⇒ `refused`；一行比续读上限还长 ⇒ `oversized_line`；读不动 ⇒ `failed`。
macro_rules! page_codes {
    ($(#[$m:meta])* $name:ident) => {
        codes! {
            $(#[$m])*
            pub enum $name {
                /// 读不动（打不开 · 没有一家认得这份记录）。
                Failed = "failed",
                /// 一行比续读上限还长（不截断）。
                OversizedLine = "oversized_line",
                /// 路径在记录树的围栏外。
                Refused = "refused",
            }
        }
    };
}

// ───────────────────────── history-read ─────────────────────────

page_codes!(
    /// `history-read` 的码。
    HistoryReadErr
);

/// `history-read`：按字节分页读一份会话，出行摘要。
pub struct HistoryReadCmd;

impl Command for HistoryReadCmd {
    typed::by_call!(HistoryReadReq);
    type Err = HistoryReadErr;
}

impl crate::wire::typed::Handle for HistoryReadCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryReadReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryRead, HistoryReadErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            read_at(&home(), req, &cx.tz)
        }
    }
}

/// [`HistoryReadCmd`] 的本体，家目录是参数；行上的格问装上的那一个（`record_cells`）。
pub(crate) fn read_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryReadReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryRead, HistoryReadErr> {
    read_with(home, req, tz, record_cells::installed())
}

/// [`read_at`]，行上的格问 `cells`（判据交替身）。
pub(crate) fn read_with(
    home: impl crate::agents::IntoHomes,
    req: HistoryReadReq,
    tz: &crate::common::time::Tz,
    cells: &Cells,
) -> Result<HistoryRead, HistoryReadErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let lower = of_fail_with(HistoryReadErr::Failed);
    let fixed = jlen(&HistoryRead::<serde_json::Value> {
        rows: Vec::new(),
        next: u64::MAX,
        eof: false,
    });
    let (rows, next, eof) = read_rows(
        home,
        &req.path,
        req.offset.unwrap_or(0),
        req.until,
        tz,
        fixed,
        cells,
    )
    .map_err(&lower)?;
    Ok(HistoryRead { rows, next, eof })
}

/// 读记录出成品前问插件附格的那一个（`record_cells` 那一口装的，判据交替身）。
type Cells =
    dyn Fn(&crate::wire::spec::CellAsk<'_>) -> Vec<cmd_wire::sessions::record::cells::RecordCell>;
use crate::faces::sessions::record::record_cells;

/// `history-read` · `history-tail` 的一页：从 `offset` 起往 `until`（缺 ⇒ 文件尾）读，回（行 · 续点 · 到头了没有）。
///
/// 一页按**交出去的字节**封顶：回包里不随行变的那一截（`fixed`）＋ 信封占住之后，一行一行加它序列化后的字节，
/// 加满 [`READ_PAGE_BYTES`] 就停，装不下的那一行是下一页的头；一行单独比一页大 ⇒ 那一页只有它。
/// 源字节照一页一块读、同一个读法接着解（相邻的认不出那几条跨块照样并成一条）；一页最多扫 [`LINE_CAP_BYTES`] 源字节：
/// 一行超长时一页本来就要续读到这么多，最坏的一页不比按源字节封顶时更重。
fn read_rows(
    home: &[crate::agents::AgentHome],
    path: &str,
    offset: u64,
    until: Option<u64>,
    tz: &crate::common::time::Tz,
    fixed: usize,
    cells: &Cells,
) -> Result<(Vec<ReadRow>, u64, bool), crate::common::said::Said> {
    let (target, face) = record_face(home, path)?;
    let sid = (face.sid)(&target).unwrap_or_default();
    let mut reader = reader(&face, tz).back(&target, READ_PAGE_BYTES.as_len());
    let room = READ_PAGE_BYTES
        .as_len()
        .saturating_sub(fixed + ENVELOPE_BYTES);
    let (mut rows, mut used, mut at) = (Vec::<ReadRow>::new(), 0usize, offset);
    // 上一块里最后一条带记录的行：这一块第一条带记录的行可能要并进它。
    let mut last: Option<usize> = None;
    loop {
        let chunk = body::read_page(
            home,
            path,
            at,
            until,
            READ_PAGE_BYTES.as_len(),
            LINE_CAP_BYTES.as_len(),
        )?;
        let mut first = true;
        for mut row in body::rows_of(&mut reader, at, &chunk.bytes) {
            // 块内的 `rows_of` 已经并过；只剩这一块第一条带记录的行与上一块最后一条之间那一处。
            let mut folded = None;
            if let (true, Some(r)) = (first, row.record.as_ref()) {
                first = false;
                if let Some(i) = last {
                    let mut into = rows[i].clone();
                    if into.record.as_mut().is_some_and(|p| fold_unread(p, r)) {
                        let grow = jlen(&into).saturating_sub(jlen(&rows[i]));
                        folded = Some((i, into, grow));
                    }
                }
            }
            if folded.is_some() {
                (row.record, row.cwd) = (None, None);
            }
            record_cells::fill_row(cells, &sid, &mut row);
            let cost = jlen(&row) + 1 + folded.as_ref().map_or(0, |f| f.2);
            if !rows.is_empty() && used + cost > room {
                let next = rows.last().and_then(|r| r.end).unwrap_or(at);
                return Ok((rows, next, false));
            }
            if let Some((i, into, _)) = folded {
                rows[i] = into;
            }
            if row.record.is_some() {
                last = Some(rows.len());
            }
            used += cost;
            rows.push(row);
        }
        at = chunk.next;
        if chunk.eof || at - offset >= LINE_CAP_BYTES.bytes {
            return Ok((rows, at, chunk.eof));
        }
    }
}

// ───────────────────────── history-page ─────────────────────────

/// `history-page` 的入参：同 `history-read`，另带 `offset` 那一行的行号。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryPageReq {
    /// jsonl 路径（围栏同 `history-read`）。
    pub(crate) path: String,
    /// 从这个字节起（缺 ⇒ 0）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) offset: Option<u64>,
    /// 可选右端（半开区间）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) until: Option<u64>,
    /// `offset` 那一行的行号（缺 ⇒ 0）；续页交上一页的 `nextSeq`。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) seq: Option<u64>,
}

/// `history-page` 的回包。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    /// 只装进界面的记录行（第 k 个可计行 ＝ `seq + k`）。
    pub(crate) lines: Vec<RecordLine>,
    /// 同 `history-read`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) next: u64,
    /// 下一页第一行的行号。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) next_seq: u64,
    /// 同 `history-read`。
    pub(crate) eof: bool,
}

page_codes!(
    /// `history-page` 的码。
    HistoryPageErr
);

/// `history-page`：按字节分页读，出记录行。
pub struct HistoryPageCmd;

impl Command for HistoryPageCmd {
    const NAME: &'static str = "history-page";
    type Req = HistoryPageReq;
    type Reply = HistoryPage;
    type Err = HistoryPageErr;
}

impl crate::wire::typed::Handle for HistoryPageCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryPageReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryPage, HistoryPageErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            page_at(&home(), req, &cx.tz)
        }
    }
}

/// [`HistoryPageCmd`] 的本体，家目录是参数。
pub(crate) fn page_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryPageReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryPage, HistoryPageErr> {
    page_with(home, req, tz, record_cells::installed())
}

/// [`page_at`]，行上的格问 `cells`（判据交替身）。
pub(crate) fn page_with(
    home: impl crate::agents::IntoHomes,
    req: HistoryPageReq,
    tz: &crate::common::time::Tz,
    cells: &Cells,
) -> Result<HistoryPage, HistoryPageErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let lower = of_fail_with(HistoryPageErr::Failed);
    let offset = req.offset.unwrap_or(0);
    let (target, face) = record_face(home, &req.path).map_err(&lower)?;
    let page = body::read_page(
        home,
        &req.path,
        offset,
        req.until,
        READ_PAGE_BYTES.as_len(),
        LINE_CAP_BYTES.as_len(),
    )
    .map_err(&lower)?;
    let (mut lines, next_seq) = crate::observe::query::body::record_lines_of_page(
        &mut reader(&face, tz).back(&target, READ_PAGE_BYTES.as_len()),
        &target,
        req.seq.unwrap_or(0),
        offset,
        &page.bytes,
    );
    record_cells::fill_lines(cells, &mut lines);
    Ok(HistoryPage {
        lines,
        next: page.next,
        next_seq,
        eof: page.eof,
    })
}

// ───────────────────────── history-lines ─────────────────────────

/// `history-lines` 的入参：线上形住 `cmd-wire::record`（名字与回包挂在 `cmd_wire::Call` 上）。
pub(crate) use cmd_wire::sessions::record::HistoryLinesReq;

page_codes!(
    /// `history-lines` 的码。
    HistoryLinesErr
);

/// `history-lines`：按行号取回一段。
pub struct HistoryLinesCmd;

impl Command for HistoryLinesCmd {
    crate::wire::typed::by_call!(HistoryLinesReq);
    type Err = HistoryLinesErr;
}

impl crate::wire::typed::Handle for HistoryLinesCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryLinesReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryLines, HistoryLinesErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            lines_at(&home(), req, &cx.tz)
        }
    }
}

/// [`HistoryLinesCmd`] 的本体，家目录是参数。
pub(crate) fn lines_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryLinesReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryLines, HistoryLinesErr> {
    lines_with(home, req, tz, record_cells::installed())
}

/// [`lines_at`]，行上的格问 `cells`（判据交替身）。
pub(crate) fn lines_with(
    home: impl crate::agents::IntoHomes,
    req: HistoryLinesReq,
    tz: &crate::common::time::Tz,
    cells: &Cells,
) -> Result<HistoryLines, HistoryLinesErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let lower = of_fail_with(HistoryLinesErr::Failed);
    let (target, face) = record_face(home, &req.path).map_err(&lower)?;
    let page = body::read_lines(
        home,
        &req.path,
        req.from.unwrap_or(0),
        req.until,
        READ_PAGE_BYTES.as_len(),
        LINE_CAP_BYTES.as_len(),
    )
    .map_err(&lower)?;
    let (mut lines, _) = crate::observe::query::body::record_lines(
        &mut reader(&face, tz).back(&target, READ_PAGE_BYTES.as_len()),
        &target,
        page.from,
        page.lines
            .iter()
            .zip(page.starts.iter().copied())
            .zip(page.ends.iter().copied())
            .map(|((l, at), end)| (l.as_bytes(), at, Some(end))),
    );
    record_cells::fill_lines(cells, &mut lines);
    Ok(HistoryLines {
        from: page.from,
        next: page.next,
        eof: page.eof,
        end: page.end,
        lines,
    })
}

// ───────────────────────── history-image ─────────────────────────

/// `history-image` 的入参：记录行里那一张图的引用（[`cmd_wire::sessions::record::Block::Image`] 的 `at` · `n`）＋ 那一条的身份。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryImageReq {
    /// jsonl 路径（围栏同 `history-read`）。
    pub(crate) path: String,
    /// 那一行的起点字节（引用里的 `at`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) at: u64,
    /// 这一行里第几张（引用里的 `n`）。
    pub(crate) n: u32,
    /// 那一条记录的 `id`：起点上读出来的不是它 ⇒ `not_found`（记录被改写过也不给错的图）。
    pub(crate) id: String,
}

codes! {
    /// `history-image` 的码。
    pub enum HistoryImageErr {
        /// 读不动（打不开 · 没有一家认得这份记录）。
        Failed = "failed",
        /// 那一行比续读上限还长。
        OversizedLine = "oversized_line",
        /// 路径在记录树的围栏外。
        Refused = "refused",
        /// 起点上不是那一条 · 那一条里没有第 `n` 张。
        NotFound = "not_found",
    }
}

/// `history-image`：按引用取回一张图（界面 · 手机画到它那一格时才问）。
pub struct HistoryImageCmd;

impl Command for HistoryImageCmd {
    const NAME: &'static str = "history-image";
    type Req = HistoryImageReq;
    type Reply = HistoryImage;
    type Err = HistoryImageErr;
}

impl crate::wire::typed::Handle for HistoryImageCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistoryImageReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<HistoryImage, HistoryImageErr> {
        image_at(&home(), req)
    }
}

/// [`HistoryImageCmd`] 的本体，家目录是参数。读 `at` 起的那一行、走同一份翻译（与 `history-lines` · 流上的 `line` 同一个口），
/// 认身份，按块的先后深度优先找第 `n` 张。
pub(crate) fn image_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryImageReq,
) -> Result<HistoryImage, HistoryImageErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    use cmd_wire::sessions::record::{Block, Body};
    let lower = of_fail_with(HistoryImageErr::Failed);
    let missing = || {
        HistoryImageErr::NotFound(crate::common::said::Said::with_raw(
            copy_core::copy_text("beHistoryImage.ref.notFound", &[]),
            format!("no image {} in record {} at byte {}", req.n, req.id, req.at),
        ))
    };
    let (_, face) = record_face(home, &req.path).map_err(&lower)?;
    // 一页只要一个字节：续读到那一行的行尾为止（不多读后面的行）。
    let page = body::read_page(home, &req.path, req.at, None, 1, LINE_CAP_BYTES.as_len())
        .map_err(&lower)?;
    let line = page.bytes.split(|&b| b == b'\n').next().unwrap_or_default();
    let line = String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line));
    let (record, mut images) = (face.parse)(&crate::agents::Line::new(&line, req.at))
        .ok()
        .flatten()
        .and_then(|t| Some((t.record?.rec, t.unsent.images)))
        .filter(|(r, _)| r.id == req.id)
        .ok_or_else(missing)?;
    let blocks = match record.body {
        Body::Said { blocks, .. } | Body::Reply { blocks, .. } => blocks,
        _ => return Err(missing()),
    };
    // 媒体类型在线上那一块里，字节在只给后端看的那一份里（按 `n` 排）。
    fn media_of(blocks: Vec<Block>, n: u32) -> Option<String> {
        blocks.into_iter().find_map(|b| match b {
            Block::Image {
                n: k, media_type, ..
            } if k == n => Some(media_type),
            Block::ToolResult { content, .. } => media_of(content, n),
            _ => None,
        })
    }
    let media_type = media_of(blocks, req.n).ok_or_else(missing)?;
    let data = usize::try_from(req.n)
        .ok()
        .filter(|&i| i < images.len())
        .map(|i| images.swap_remove(i))
        .ok_or_else(missing)?;
    Ok(HistoryImage { media_type, data })
}

// ───────────────────────── history-run ─────────────────────────

/// `history-run` 的入参：父记录 ＋（子运行 ‖ 派出它的那次工具调用），从 `from` 起一页。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryRunReq {
    /// 父会话的记录路径（围栏照旧；越界 ⇒ `path_refused`）。
    pub(crate) parent: String,
    /// 子运行标识（运行表里那一格）；与 `tool` 至少给一个，都给以它为准。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) run: Option<String>,
    /// 派出它的那次工具调用的 id。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) tool: Option<String>,
    /// 从这个字节起读（缺 ⇒ 0）；续读拿上一次的 `end`。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) from: Option<u64>,
    /// 从尾巴读（在跑的那一个从底部读起）：回记录里最后一页；与 `from` 都给以它为准。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "boolean | null"))]
    pub(crate) tail: Option<bool>,
    /// 往前再读一页：读到这个字节为止（拿上一页的 `from`）；给了就是往前读，与 `from` 都给以它为准。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) before: Option<u64>,
}

/// `history-run` 的回包。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryRun {
    /// 读的是哪个子运行。
    pub(crate) run: String,
    /// 那份子运行记录（不透明，给查看器整份打开用）。
    pub(crate) path: String,
    /// 这一页里每一条进界面的记录。
    pub(crate) rows: Vec<RunRow>,
    /// 这一页从哪个字节起（行头）：往前再读一页拿它当 `before`；0 ⇒ 前面没有了。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) from: u64,
    /// 读到哪了（最后一个整行之后）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) end: u64,
    /// 这一页没读到头（再从 `end` 读）。
    pub(crate) more: bool,
}

codes! {
    /// `history-run` 的码。
    pub enum HistoryRunErr {
        /// 读不动。
        Failed = "failed",
        /// 还没对上是哪一个子运行（前台子运行跑完才写明）。
        NotFound = "not_found",
        /// 父记录在围栏外。
        PathRefused = "path_refused",
        /// 子运行记录在围栏外。
        Refused = "refused",
        /// 整份回包过了上限。
        TooLarge = "too_large",
    }
}

/// `history-run`：一个子运行的记录（按运行读，不认任何一家的目录 / 字段）。
pub struct HistoryRunCmd;

impl Command for HistoryRunCmd {
    const NAME: &'static str = "history-run";
    type Req = HistoryRunReq;
    type Reply = HistoryRun;
    type Err = HistoryRunErr;
}

impl crate::wire::typed::Handle for HistoryRunCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryRunReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryRun, HistoryRunErr>> + Send + 'static {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            run_at(&home(), req, &cx.tz)
        }
    }
}

/// [`HistoryRunCmd`] 的本体，家目录是参数。
pub(crate) fn run_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryRunReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryRun, HistoryRunErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let lower = of_fail_with(HistoryRunErr::Failed);
    let from = req.from.unwrap_or(0);
    let (source, run) =
        locate::run_source(home, &req.parent, req.run.as_deref(), req.tool.as_deref())
            .map_err(&lower)?;
    let path = source.to_string_lossy().into_owned();
    let (target, face) = record_face(home, &path).map_err(&lower)?;
    let (from, bytes, end, more) = if req.tail == Some(true) || req.before.is_some() {
        let page = body::read_back(
            home,
            &path,
            req.before,
            READ_PAGE_BYTES.as_len(),
            LINE_CAP_BYTES.as_len(),
        )
        .map_err(&lower)?;
        (page.from, page.bytes, page.end, page.more)
    } else {
        let page = body::read_page(
            home,
            &path,
            from,
            None,
            READ_PAGE_BYTES.as_len(),
            LINE_CAP_BYTES.as_len(),
        )
        .map_err(&lower)?;
        (from, page.bytes, page.next, !page.eof)
    };
    let mut rows = crate::observe::query::body::run_rows(
        &mut reader(&face, tz).back(&target, READ_PAGE_BYTES.as_len()),
        from,
        &bytes,
    );
    record_cells::fill_runs(
        record_cells::installed(),
        &(face.sid)(&target).unwrap_or_default(),
        &mut rows,
    );
    let reply = HistoryRun {
        run,
        path,
        rows,
        from,
        end,
        more,
    };
    match over_cap(&reply) {
        Some(said) => Err(HistoryRunErr::TooLarge(said.into())),
        None => Ok(reply),
    }
}

// ───────────────────────── history-branch ─────────────────────────

codes! {
    /// `history-branch` 的码。
    pub enum HistoryBranchErr {
        /// 读不动（含围栏外）。
        Failed = "failed",
    }
}

/// `history-branch`：主线外清单（冷读一次；实时那一路是帧 `session_branch`）。
pub struct HistoryBranchCmd;

impl Command for HistoryBranchCmd {
    const NAME: &'static str = "history-branch";
    type Req = BranchReq;
    type Reply = Branch;
    type Err = HistoryBranchErr;
}

impl crate::wire::typed::Handle for HistoryBranchCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: BranchReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<Branch, HistoryBranchErr> {
        branch_at(&home(), req)
    }
}

/// [`HistoryBranchCmd`] 的本体，家目录是参数。
pub(crate) fn branch_at(
    home: impl crate::agents::IntoHomes,
    req: BranchReq,
) -> Result<Branch, HistoryBranchErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    branch_page(home, req, REPLY_PAGE_BYTES.as_len())
        .map_err(|e| HistoryBranchErr::Failed(e.into()))
}

// ───────────────────────── history-tail ─────────────────────────

codes! {
    /// `history-tail` 的码。
    pub enum HistoryTailErr {
        /// 读不动（含围栏外 · 一行比续读上限还长）。
        Failed = "failed",
    }
}

/// `history-tail`：一份会话的尾段在哪、手上那一份续不续得上，连同那一段的第一页正文一问交回（再往后走 `history-read` 分页）。
pub struct HistoryTailCmd;

impl Command for HistoryTailCmd {
    typed::by_call!(HistoryTailReq);
    type Err = HistoryTailErr;
}

impl crate::wire::typed::Handle for HistoryTailCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryTailReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryTail, HistoryTailErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move { tail_at(&home(), req, &cx.tz) }
    }
}

/// 手上那一份 × 这一次的图 ⇒ 怎么接。`holds` 核记号（只在要核时调）。**纯函数**。
///
/// 没交 · 换了路径 ⇒ 尾段；比这一次的图长（行数 / 字节任一越过）⇒ 变短了；记号那一段不再是那一段 ⇒ 被改写；
/// 缺的比 `n` 还多 ⇒ 不读那一截；其余从 `held.next` 接着读。记号是空串（那一刻一行都没有 · 那一行太长）⇒ 不核。
pub(crate) fn how_of(
    held: Option<&Held>,
    path: &str,
    plan: &TailPlan,
    n: u64,
    holds: impl FnOnce(&str) -> bool,
) -> TailHow {
    let Some(h) = held.filter(|h| h.path == path) else {
        return TailHow::Tail;
    };
    if h.next > plan.total || h.next_byte > plan.end {
        return TailHow::Truncated;
    }
    if !h.mark.is_empty() && !holds(&h.mark) {
        return TailHow::Rewritten;
    }
    if plan.total - h.next > n {
        return TailHow::Handoff;
    }
    TailHow::Resume
}

/// [`HistoryTailCmd`] 的本体，家目录是参数。
pub(crate) fn tail_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryTailReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryTail, HistoryTailErr> {
    tail_with(home, req, tz, record_cells::installed())
}

/// [`tail_at`]，行上的格问 `cells`（判据交替身）。
pub(crate) fn tail_with(
    home: impl crate::agents::IntoHomes,
    req: HistoryTailReq,
    tz: &crate::common::time::Tz,
    cells: &Cells,
) -> Result<HistoryTail, HistoryTailErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let failed = HistoryTailErr::Failed;
    let path = req.path;
    let tail = tail::tail_now(home, &path, usize::try_from(req.n).unwrap_or(usize::MAX))
        .map_err(|e| failed(e.into()))?;
    let plan = tail.plan;
    let mark = |start: u64, end: u64| {
        tail::mark_at(home, &path, start, end, LINE_CAP_BYTES.as_len())
            .map_err(|e| failed(e.into()))
    };
    let how = how_of(req.held.as_ref(), &path, &plan, req.n, |m| {
        tail::mark_span(m)
            .and_then(|(s, e)| mark(s, e).ok().flatten())
            .is_some_and(|now| now == m)
    });
    let (from, at) = match (how, req.held.as_ref()) {
        (TailHow::Resume, Some(h)) => (h.next, h.next_byte),
        (TailHow::Handoff, _) => (plan.total, plan.end),
        _ => (plan.tail_from, plan.split_at),
    };
    let mark = match tail.last {
        Some(last) => mark(last, plan.end)?.unwrap_or_default(),
        None => String::new(),
    };
    let end = plan.end;
    let mut reply = HistoryTail {
        held: Held {
            path,
            next: plan.total,
            next_byte: plan.end,
            mark,
        },
        plan,
        how,
        said: match how {
            TailHow::Truncated => Some(crate::observe::watcher::reread_said(
                crate::wire::RereadWhy::Truncated,
            )),
            TailHow::Rewritten => Some(crate::observe::watcher::reread_said(
                crate::wire::RereadWhy::Rewritten,
            )),
            TailHow::Tail | TailHow::Resume | TailHow::Handoff => None,
        },
        from,
        rows: Vec::new(),
        next: u64::MAX,
        eof: false,
    };
    (reply.rows, reply.next, reply.eof) = read_rows(
        home,
        &reply.held.path,
        at,
        Some(end),
        tz,
        jlen(&reply),
        cells,
    )
    .map_err(|s| failed(s))?;
    Ok(reply)
}

// ───────────────────────── history-record ─────────────────────────

/// `history-record` 的入参（resume 之前问；只收 sid）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HistoryRecordReq {
    /// 会话 id。
    pub(crate) sid: String,
    /// 这次 resume 要用的账号配置目录（缺 / `null` ⇒ 这台的家目录）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) config_dir: Option<String>,
}

codes! {
    /// `history-record` 自己没有别的码（sid 形状不对 · 账号根不认 ⇒ `bad_args`）。
    pub enum HistoryRecordErr {}
}

/// `history-record`：这条会话的记录还在不在。
pub struct HistoryRecordCmd;

impl Command for HistoryRecordCmd {
    const NAME: &'static str = "history-record";
    type Req = HistoryRecordReq;
    type Reply = RecordProbe;
    type Err = HistoryRecordErr;
}

impl crate::wire::typed::Handle for HistoryRecordCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistoryRecordReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<RecordProbe, HistoryRecordErr> {
        record_at(&home(), req)
    }
}

/// [`HistoryRecordCmd`] 的本体，家目录是参数。
pub(crate) fn record_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryRecordReq,
) -> Result<RecordProbe, HistoryRecordErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    locate::record_for(home, req.config_dir.as_deref(), &req.sid).map_err(HistoryRecordErr::BadArgs)
}

// ───────────────────────── sessions-needs ─────────────────────────

codes! {
    /// `sessions-needs` 自己没有别的码。
    pub enum SessionsNeedsErr {}
}

/// `sessions-needs`：这台上需手动的整份（在等的会话 · 计划格 · 会话外的，一次问一台）。
pub struct SessionsNeedsCmd;

impl Command for SessionsNeedsCmd {
    crate::wire::typed::by_call!(SessionsNeedsReq);
    const TAKES_INPUT: bool = false;
    type Err = SessionsNeedsErr;
}

impl crate::wire::typed::Handle for SessionsNeedsCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: SessionsNeedsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<NeedsList, SessionsNeedsErr> {
        Ok(needs_at(
            &home(),
            &super::need_items::installed()(&cx.tz),
            crate::faces::accounts::login_face::manual_here(),
        ))
    }
}

/// [`SessionsNeedsCmd`] 的本体：家目录 · 这台计划里要人看的每一条（工作区 · 片名 · 落在哪一格）· 会话外的清单（读不出 ⇒ 那一句）是参数。
pub(crate) fn needs_at(
    home: impl crate::agents::IntoHomes,
    plan: &[crate::wire::needs::NeedAt],
    manual: Result<Vec<cmd_wire::sessions::asks::needs::ManualItem>, String>,
) -> NeedsList {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let annotations = match crate::history::history_annotations::load() {
        crate::history::history_annotations::Loaded::Read(t) => t,
        _ => Default::default(),
    };
    needs_with(
        home,
        &crate::history::session_hidden::Here::read_now(),
        &annotations,
        plan,
        manual,
    )
}

/// [`needs_at`]；隐藏要的这台那几样 · 注解由调用方给（判据喂夹具）。
pub(crate) fn needs_with(
    home: impl crate::agents::IntoHomes,
    here: &crate::history::session_hidden::Here,
    annotations: &crate::history::history_annotations::Table,
    plan: &[crate::wire::needs::NeedAt],
    manual: Result<Vec<cmd_wire::sessions::asks::needs::ManualItem>, String>,
) -> NeedsList {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    crate::observe::recognize::facts::needs_list(
        crate::observe::accounts_query::live_needs(
            home,
            &|n, sid| {
                let path = locate::session_record(home, sid)
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned());
                let off = path.as_deref().and_then(|path| {
                    answer_off_of(
                        &locate::facts_holders(home, path).unwrap_or_default(),
                        locate::facts_agent(home, path).as_deref(),
                    )
                });
                dress_ask(n, sid, off.as_ref())
            },
            // 需手动只列此刻活着的：分身照活会话表交，一次性由 `here` 并上活会话表那一份。
            &|sid, bg| {
                let own = crate::history::session_hidden::Own {
                    bg,
                    ..Default::default()
                };
                crate::history::session_hidden::hidden_here(here, annotations, sid, own, &|p| {
                    crate::history::session_hidden::title_here(p, annotations)
                })
            },
        ),
        plan,
        manual,
        // 这台家里的会话才列（登记表是进程里一份）。
        crate::control::sessions::asks::ended_rows()
            .into_iter()
            .filter(|r| locate::session_record(home, &r.sid).is_ok())
            .collect(),
    )
}

// ───────────────────────── sessions-needs-merge ─────────────────────────

/// `sessions-needs-merge` 的入参：空的（问哪几台照本机后端自己的机器表，`Table::asked`）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct NeedsMergeReq {}

codes! {
    /// `sessions-needs-merge` 自己没有别的码（哪台没问到只进回包的 `down`）。
    pub enum NeedsMergeErr {}
}

/// `sessions-needs-merge`：本机后端自己问到各台的需手动整份（本机同进程答、别的台经 `--resident-call` 问它的常驻 `sessions-needs`），
/// 合成一份 ＋ 总数再答（桌面入口 · 浮层 · `Ctrl+J` · 窗口标题走它）。没问到的那几台照实进 `down`、不计，别台照常。
pub struct NeedsMergeCmd;

impl Command for NeedsMergeCmd {
    const NAME: &'static str = "sessions-needs-merge";
    type Req = NeedsMergeReq;
    type Reply = cmd_wire::sessions::asks::needs::NeedsMerged;
    type Err = NeedsMergeErr;
}

impl crate::wire::typed::Handle for NeedsMergeCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: NeedsMergeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<cmd_wire::sessions::asks::needs::NeedsMerged, NeedsMergeErr> {
        let tz = cx.tz.clone();
        let local = async move {
            tokio::task::spawn_blocking(move || {
                needs_at(
                    &home(),
                    &super::need_items::installed()(&tz),
                    crate::faces::accounts::login_face::manual_here(),
                )
            })
            .await
            .map_err(|e| {
                crate::common::said::Said::with_raw(copy_core::copy_text("reason.code.bug", &[]), e)
            })
        };
        needs_merge_with(
            &crate::dial::remote_ask::REACH.asked(),
            local,
            &cx.tz,
            cx.until,
            &crate::dial::remote_ask::REACH,
            &crate::dial::remote_ask::DialRemote,
        )
        .await
    }
}

/// [`NeedsMergeCmd`] 的本体（问哪几台 · 本机那一台怎么答 · 可达表 · 对面由调用方给；生产问的是 `REACH.asked()`）。
pub(crate) async fn needs_merge_with(
    machines: &[cmd_wire::Machine],
    local: impl std::future::Future<Output = Result<NeedsList, crate::common::said::Said>> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn crate::dial::remote_ask::Remote,
) -> Result<cmd_wire::sessions::asks::needs::NeedsMerged, NeedsMergeErr> {
    let got = crate::dial::remote_ask::ask_each::<SessionsNeedsCmd, _>(
        machines,
        &SessionsNeedsReq {},
        local,
        tz,
        until,
        table,
        remote,
    )
    .await
    .map_err(NeedsMergeErr::BadArgs)?;
    let mut answered = Vec::new();
    let mut down = Vec::new();
    // 收下各台那一份这一刻换成本机起点（`cmd_wire::frame::received_needs`）：合好的不带那台的 `sentAt`，界面只算「此刻 − from」。
    let now = crate::common::time::now_ms();
    for (origin, r) in got {
        match r {
            Ok(mut list) => {
                cmd_wire::frame::received_needs(&mut list, now);
                answered.push((origin, list));
            }
            Err(s) => {
                let name = copy_core::machine_word(&origin);
                down.extend(face_core::needs::needs_reply(origin, &name, said_end(s)).err());
            }
        }
    }
    // 没问到的那几台不计、数说不准：合的那一下照 `down` 判（这里没有还在读的）。
    Ok(face_core::needs::merge_needs(
        answered,
        down,
        false,
        copy_core::machine_word,
    ))
}

/// 扇出问一台没问成的那一句 ⇒ 生成的一问结局（[`cmd_wire::phone::CallEnd`]，手机核心交 Kotlin 的同一形），
/// 那一句怎么说由 `face_core::needs::missed` 照它定：到期（常驻那一层写好的、已叫出那台）⇒ `Timeout`；别的 ⇒ `Failed` 照码。
/// 扇出这边没有一问一号 ⇒ `call` 恒 0。
pub(crate) fn said_end(s: crate::common::said::Said) -> cmd_wire::phone::CallEnd {
    let detail = s.copy_detail().unwrap_or_default();
    match s.code {
        Some(c) if c == crate::wire::listen::CALL_TIMED_OUT => cmd_wire::phone::CallEnd::Timeout {
            call: 0,
            said: s.said,
            detail,
        },
        code => cmd_wire::phone::CallEnd::Failed {
            call: 0,
            code: cmd_wire::failed::Failed::code_or_fallback(code),
            said: s.said,
            detail,
            data: None,
        },
    }
}

// ───────────────────────── 出成品那几条的收集器 ─────────────────────────

/// 逐条收成品，整份（按序列化字节计）过 [`LINES_CAP_BYTES`] ⇒ 当场停下扫描、回 `too_large`
/// （不截断：截断的清单会被当成完整的用）—— 同全文搜索那一份上限（`search_face::search_at`）。
pub(crate) struct Capped<T> {
    pub(crate) rows: Vec<T>,
    seen: usize,
    over: bool,
}

impl<T> Default for Capped<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            seen: 0,
            over: false,
        }
    }
}

impl<T: serde::Serialize + Clone> Capped<T> {
    pub(crate) fn push(&mut self, row: &T) -> std::io::Result<()> {
        self.seen += serde_json::to_vec(row).map_or(0, |b| b.len()) + 1;
        if self.seen > LINES_CAP_BYTES.as_len() {
            self.over = true;
            return Err(std::io::Error::other("reply cap reached"));
        }
        self.rows.push(row.clone());
        Ok(())
    }

    /// 扫描 `target` 的结局：超了上限的那一次停下，原因是「超了」（`Err(Ok(那一份))`），不是扫描函数报的那个 I/O 错（`Err(Err(那一份))`：
    /// 那一句 `reason.fs.readFailed`，下层的错误文字进原话）。
    pub(crate) fn finish<R>(
        &self,
        res: std::io::Result<R>,
        target: &Path,
    ) -> Result<R, Result<crate::common::said::Said, crate::common::said::Said>> {
        if self.over {
            return Err(Ok(too_large(self.seen)));
        }
        res.map_err(|e| {
            Err(crate::common::said::Said::with_raw(
                copy_core::copy_text(
                    "reason.fs.readFailed",
                    &[
                        ("path", &target.display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                format!("stream failed: {e}"),
            ))
        })
    }
}

/// 读成品那几条的码：读不动 ⇒ `failed`；整份装不下一帧 ⇒ `too_large`。
macro_rules! scan_codes {
    ($(#[$m:meta])* $name:ident) => {
        codes! {
            $(#[$m])*
            pub enum $name {
                /// 读不动（路径在围栏外 · 打不开 · 续点越过文件尾 / 不在行边界）。
                Failed = "failed",
                /// 整份装不下一帧（不截断）。
                TooLarge = "too_large",
            }
        }
        impl From<Result<crate::common::said::Said, crate::common::said::Said>> for $name {
            fn from(r: Result<crate::common::said::Said, crate::common::said::Said>) -> Self {
                match r {
                    Ok(said) => $name::TooLarge(said),
                    Err(said) => $name::Failed(said),
                }
            }
        }
    };
}

// ───────────────────────── history-index ─────────────────────────

scan_codes!(
    /// `history-index` 的码。
    HistoryIndexErr
);

/// `history-index`：会话骨架索引。
pub struct HistoryIndexCmd;

impl Command for HistoryIndexCmd {
    const NAME: &'static str = "history-index";
    type Req = HistoryIndexReq;
    type Reply = HistoryIndex;
    type Err = HistoryIndexErr;
}

impl crate::wire::typed::Handle for HistoryIndexCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistoryIndexReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<HistoryIndex, HistoryIndexErr> {
        index_at(&home(), req)
    }
}

/// [`HistoryIndexCmd`] 的本体，家目录是参数。
pub(crate) fn index_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryIndexReq,
) -> Result<HistoryIndex, HistoryIndexErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    index_page(home, req, REPLY_PAGE_BYTES.as_len()).map_err(|e| HistoryIndexErr::Failed(e.into()))
}

// ───────────────────────── history-user-inputs ─────────────────────────

scan_codes!(
    /// `history-user-inputs` 的码。
    UserInputsErr
);

/// `history-user-inputs`：「人说过的话」清单。
pub struct UserInputsCmd;

impl Command for UserInputsCmd {
    const NAME: &'static str = "history-user-inputs";
    type Req = UserInputsReq;
    type Reply = UserInputs;
    type Err = UserInputsErr;
}

impl crate::wire::typed::Handle for UserInputsCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: UserInputsReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<UserInputs, UserInputsErr> {
        user_inputs_at(&home(), req)
    }
}

/// [`UserInputsCmd`] 的本体，家目录是参数。
pub(crate) fn user_inputs_at(
    home: impl crate::agents::IntoHomes,
    req: UserInputsReq,
) -> Result<UserInputs, UserInputsErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    user_inputs_page(home, req, REPLY_PAGE_BYTES.as_len())
        .map_err(|e| UserInputsErr::Failed(e.into()))
}

// ───────────────────────── history-turns ─────────────────────────

scan_codes!(
    /// `history-turns` 的码。
    HistoryTurnsErr
);

/// `history-turns`：每轮的摘要。
pub struct HistoryTurnsCmd;

impl Command for HistoryTurnsCmd {
    const NAME: &'static str = "history-turns";
    type Req = HistoryTurnsReq;
    type Reply = HistoryTurns;
    type Err = HistoryTurnsErr;
}

impl crate::wire::typed::Handle for HistoryTurnsCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryTurnsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryTurns, HistoryTurnsErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;
            // 答出这一页那一刻盖上（过程行右端那一截是这台的钟，别台收下照它换成本机起点：`cmd_wire::frame::received_turns`）。
            turns_at(&home(), req, &cx.tz).map(|r| HistoryTurns {
                sent_at: Some(crate::common::time::now_ms()),
                ..r
            })
        }
    }
}

/// [`HistoryTurnsCmd`] 的本体，家目录是参数。还在跑的最后一轮下次从它的 `at` 再取。
pub(crate) fn turns_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryTurnsReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryTurns, HistoryTurnsErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    turns_page(home, req, tz, REPLY_PAGE_BYTES.as_len())
}

/// [`turns_at`] 的本体，一页的上限是参数：从扫描图上切（[`crate::observe::query::turns::turns_page`]），
/// 还没收尾的最后一轮按这台此刻的会话事实拼进过程行（判定同 `history-facts`）；整份过上限 ⇒ `too_large`。
pub(crate) fn turns_page(
    home: impl crate::agents::IntoHomes,
    req: HistoryTurnsReq,
    tz: &crate::common::time::Tz,
    cap: usize,
) -> Result<HistoryTurns, HistoryTurnsErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let path = req.path.clone();
    let reply = crate::observe::query::turns::turns_page(home, req, tz, cap, &|last| {
        dress_open_turn(home, &path, last)
    })
    .map_err(|e| HistoryTurnsErr::Failed(e.into()))?;
    match over_cap(&reply) {
        Some(said) => Err(HistoryTurnsErr::TooLarge(said.into())),
        None => Ok(reply),
    }
}

/// 还没收尾那一轮的「现在在做哪一步 / 在等什么」：此刻谁持着它 · 答题口接没接上 · pidfile 说在等什么。
fn dress_open_turn(
    home: impl crate::agents::IntoHomes,
    path: &str,
    last: &mut crate::observe::recognize::turns::TurnRow,
) {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let sid = crate::agents::sid_of(Path::new(path)).unwrap_or_default();
    let sid = sid.as_str();
    let holders = locate::facts_holders(home, path).unwrap_or_default();
    let off = answer_off_of(&holders, locate::facts_agent(home, path).as_deref());
    let needs = dress_ask(
        crate::observe::recognize::facts::needs_of(
            crate::agents::record_kind_of(Path::new(path)),
            &last.pending,
            crate::history::live_table::now(home).wait_of(sid).as_ref(),
        ),
        sid,
        off.as_ref(),
    );
    crate::observe::recognize::turns::dress_live(last, needs.as_ref(), !holders.is_empty());
}

// ───────────────────────── history-find ─────────────────────────

/// `history-find` 的入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryFindReq {
    /// jsonl 路径（围栏同 `history-read`）。
    pub(crate) path: String,
    /// 查询串（原样；以 `--` 起头也照样是查询，不是选项）。
    pub(crate) query: String,
    /// 工具结果也搜（缺 ⇒ 不搜）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) include_tools: Option<bool>,
    /// 只留谁说的，同 `history-search` 同名同义（`user` 时工具内容不搜）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) scope: Option<crate::sessions::history::search_face::SearchScope>,
    /// 最多列几条（缺 ⇒ 500，封顶 2000）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) limit: Option<u64>,
    /// 跳过前几条（续下一页；缺 ⇒ 0）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub(crate) skip: Option<u64>,
}

/// `history-find` 的回包。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryFind {
    /// 全量命中数（≥ 条数；大于 ⇒ 被上限砍过）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) total: u64,
    /// 这一页的命中，文件序；只搜流里画的那几张卡（自动写的应答不搜）。
    pub(crate) hits: Vec<crate::observe::search_query::FindHit>,
    /// 结果头那一句，照「这一页之后已交多少 · 全量多少 · 搜的哪一类」写好（界面照摆）：零条 ⇒ 无匹配（只搜用户时说「仅用户」）；
    /// 全量大于已交 ⇒「前 n · 共 total」；否则「匹配 n」。
    pub(crate) head: String,
    /// 只搜用户、零条 ⇒ 结果头旁给一颗［搜全部］。
    pub(crate) widen: bool,
}

/// [`HistoryFind::head`] · [`HistoryFind::widen`]：`shown` 是这一页之后已交的条数（跳过的 ＋ 这一页的）。
fn find_head(shown: u64, total: u64, user_only: bool, q: &str) -> (String, bool) {
    if shown == 0 && user_only {
        return (
            copy_core::copy_text("sessionFind.status.noneScoped", &[("q", q)]),
            true,
        );
    }
    let head = if shown == 0 {
        copy_core::copy_text("kit.menu.noMatch", &[("q", q)])
    } else if total > shown {
        copy_core::copy_text(
            "findStrip.status.truncated",
            &[("n", &shown.to_string()), ("total", &total.to_string())],
        )
    } else {
        copy_core::copy_text("findStrip.status.count", &[("n", &shown.to_string())])
    };
    (head, false)
}

scan_codes!(
    /// `history-find` 的码。
    HistoryFindErr
);

/// `history-find`：会话内查找。
pub struct HistoryFindCmd;

impl Command for HistoryFindCmd {
    const NAME: &'static str = "history-find";
    type Req = HistoryFindReq;
    type Reply = HistoryFind;
    type Err = HistoryFindErr;
}

impl crate::wire::typed::Handle for HistoryFindCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryFindReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<HistoryFind, HistoryFindErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            find_at(&home(), req, &cx.tz)
        }
    }
}

/// [`HistoryFindCmd`] 的本体，家目录是参数。先走常驻索引（不再每次从头扫）；不归它管 ⇒ 现扫。
pub fn find_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryFindReq,
    tz: &crate::common::time::Tz,
) -> Result<HistoryFind, HistoryFindErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    use crate::observe::search_query::{self, FindPage, FIND_DEFAULT_LIMIT, FIND_MAX_LIMIT};
    let limit = req.limit.map_or(FIND_DEFAULT_LIMIT, |n| {
        usize::try_from(n).unwrap_or(usize::MAX).min(FIND_MAX_LIMIT)
    });
    let page = FindPage {
        skip: usize::try_from(req.skip.unwrap_or(0)).unwrap_or(usize::MAX),
        limit,
    };
    let user_only = matches!(
        req.scope,
        Some(crate::sessions::history::search_face::SearchScope::User)
    );
    let scope = req
        .scope
        .map(crate::sessions::history::search_face::SearchScope::word);
    let include_tools = req.include_tools.unwrap_or(false);
    let target =
        locate::session_path_at(home, &req.path).map_err(|e| HistoryFindErr::Failed(e.into()))?;
    let mut hits = Capped::default();
    let scanned = match search_query::find_indexed(
        home,
        &target,
        &req.query,
        include_tools,
        scope,
        page,
        |h| hits.push(&search_query::with_hit_text(h, tz, user_only)),
    ) {
        Some(r) => r,
        None => {
            let r = locate::open_session_at(home, &req.path, 0)
                .map_err(|e| HistoryFindErr::Failed(e.into()))?;
            // 哪一家跟着这份记录走（照它落在哪棵树下认）；认不出 ⇒ 文本怎么抽没有那一家可问，照实说认不出是哪一家的。
            let kind = crate::agents::record_kind_of(&target).ok_or_else(|| {
                HistoryFindErr::Failed(copy_core::copy_text("rsAgents.family.unknown", &[]).into())
            })?;
            search_query::scan_session_find(kind, r, &req.query, include_tools, scope, page, |h| {
                hits.push(&search_query::with_hit_text(h, tz, user_only))
            })
        }
    };
    let (_, total) = hits.finish(scanned, &target)?;
    let shown = u64::try_from(page.skip.saturating_add(hits.rows.len()))
        .unwrap_or(u64::MAX)
        .min(total);
    let (head, widen) = find_head(shown, total, user_only, &req.query);
    Ok(HistoryFind {
        total,
        hits: hits.rows,
        head,
        widen,
    })
}

// ───────────────────────── history-facts ─────────────────────────

/// `history-facts` 的入参：认哪一份记录，二选一 —— 交记录路径（手上有路径的那一端），或交会话 id（那台在自己的家目录里找那份记录）。
/// 接着上一次算由后端按路径留着（`observe::record_scan`），调用方什么都不带。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(untagged)]
pub enum HistoryFactsReq {
    Path(FactsByPath),
    Sid(FactsBySid),
}

/// [`HistoryFactsReq`] 交路径的那一形。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct FactsByPath {
    /// jsonl 路径（围栏同 `history-read`）。
    pub(crate) path: String,
    /// 只要 `children` · `notices` · `touchedFiles` 每张的至多几项（1 起）；给了它或 `after` ⇒ 回包带 `pages`。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) limit: Option<u64>,
    /// 各张从哪起（原样交回上一页 `pages.<那张>.next`；缺的那张从 0 起）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) after: Option<FactsAfter>,
}

/// `history-facts` 三张列表各自的续页游标：键与回包里那张列表 · `pages.<那张>` 同名（`touchedFiles`），照回包的名字交回。
#[derive(Debug, Clone, Copy, Default, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FactsAfter {
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) children: Option<u64>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) notices: Option<u64>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) touched_files: Option<u64>,
}

/// 分页问的 `history-facts` 回包里那三张各一段（[`cmd_wire::sessions::history::search::ListPage`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct FactsPages {
    pub(crate) children: cmd_wire::sessions::history::search::ListPage,
    pub(crate) notices: cmd_wire::sessions::history::search::ListPage,
    pub(crate) touched_files: cmd_wire::sessions::history::search::ListPage,
}

/// [`HistoryFactsReq`] 交会话 id 的那一形。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct FactsBySid {
    /// 会话 id（那台按它在自己的记录树里找，同 `session-commands`）。
    pub(crate) sid: String,
    /// 同 [`FactsByPath::limit`]。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) limit: Option<u64>,
    /// 同 [`FactsByPath::after`]。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) after: Option<FactsAfter>,
}

/// `history-facts` 的回包：会话事实 ＋ 按 sid 问时找到的那份记录（那一端拿它接着读正文；按路径问的不带：就是交来的那一份）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct FactsReply {
    /// 按 sid 找到的那份记录（全路径）；按路径问的 ⇒ 缺。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) path: Option<String>,
    #[serde(flatten)]
    pub(crate) facts: crate::observe::recognize::facts::SessionFacts,
    /// 问的带了 `limit` 或 `after` ⇒ `children` · `notices` · `touchedFiles` 是切过的那一页，这一格说各张整张几项、怎么续；没带 ⇒ 缺（三张整份）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) pages: Option<FactsPages>,
}

codes! {
    /// `history-facts` 的码。
    pub enum HistoryFactsErr {
        /// 读不动（围栏外 · 打不开）。
        Failed = "failed",
        /// 整份回包过上限（不截断）。
        TooLarge = "too_large",
        /// 按 sid 问的：这台找不到那条会话的记录。
        NoSuchSession = "no_such_session",
    }
}

/// `history-facts`：会话事实（分叉血缘 · 改动文件集 · 最新 usage 与上下文上限 · 项目目录 · 此刻在写它的进程 · 没结果的调用 · 最后一句 · 需手动）。
pub struct HistoryFactsCmd;

impl Command for HistoryFactsCmd {
    const NAME: &'static str = "history-facts";
    type Req = HistoryFactsReq;
    type Reply = FactsReply;
    type Err = HistoryFactsErr;
}

impl crate::wire::typed::Handle for HistoryFactsCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: HistoryFactsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<FactsReply, HistoryFactsErr>> + Send + 'static
    {
        let crate::wire::typed::Cx { tz, called, .. } = cx;
        async move {
            // 上下文上限表住这台的偏好（`prefs.json`），要用的那一刻现读。
            let limits = crate::common::machine_prefs::read_now().prefs().limits();
            facts_at(&home(), req, &limits, &tz, called.as_deref())
        }
    }
}

/// [`HistoryFactsCmd`] 的本体，家目录是参数；`tz` ＝ 看的那一台的时区（通知组头的钟面照它写）；
/// `called` ＝ 看的那一端怎么称呼这台（「在哪」那一句照它写，没交 ⇒ 不编名字）。目录的显示形照这台用户的家目录写（[`facts_in`]）。
pub(crate) fn facts_at(
    home: impl crate::agents::IntoHomes,
    req: HistoryFactsReq,
    limits: &crate::observe::recognize::facts::ContextLimits,
    tz: &crate::common::time::Tz,
    called: Option<&str>,
) -> Result<FactsReply, HistoryFactsErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let user_home = crate::platform::paths::home_dir();
    facts_in(home, user_home.as_deref(), req, limits, tz, called)
}

/// 同 [`facts_at`]，用户的家目录也是参数（`cwdShown` 与「在哪」那一句里的目录照它写成 `~/…`；`None` ⇒ 原样）。
pub(crate) fn facts_in(
    home: impl crate::agents::IntoHomes,
    user_home: Option<&Path>,
    req: HistoryFactsReq,
    limits: &crate::observe::recognize::facts::ContextLimits,
    tz: &crate::common::time::Tz,
    called: Option<&str>,
) -> Result<FactsReply, HistoryFactsErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    use crate::observe::recognize::facts;
    let (limit, after) = match &req {
        HistoryFactsReq::Path(r) => (r.limit, r.after),
        HistoryFactsReq::Sid(r) => (r.limit, r.after),
    };
    if limit == Some(0) {
        return Err(HistoryFactsErr::BadArgs(
            "`limit` must be at least 1".to_string().into(),
        ));
    }
    let (path, found) = match req {
        HistoryFactsReq::Path(FactsByPath { path, .. }) => (path, false),
        HistoryFactsReq::Sid(FactsBySid { sid, .. }) => {
            let at = locate::session_record(home, &sid).map_err(|_| {
                HistoryFactsErr::NoSuchSession(
                    copy_core::copy_text("beSessionCommands.session.noRecord", &[]).into(),
                )
            })?;
            (at.to_string_lossy().into_owned(), true)
        }
    };
    let path = path.as_str();
    // 中转看见过这个会话的请求 ⇒ 它带没带扩展上下文那一项（会话 id 照那一家的文件命名，中转的流标签就是它）。
    let sid = crate::agents::sid_of(Path::new(path)).unwrap_or_default();
    let sid = sid.as_str();
    let relay = crate::observe::relay_marks::seen(sid);
    let mut facts =
        locate::facts(home, path, limits, relay).map_err(|e| HistoryFactsErr::Failed(e.into()))?;
    if facts.project_dir.is_none() {
        facts.project_dir = locate::facts_project_dir(home, path);
    }
    facts.cwd_shown = facts
        .project_dir
        .as_deref()
        .map(|d| crate::common::cells::Words(crate::platform::paths::home_short(d, user_home)));
    facts.project_name = facts
        .project_dir
        .as_deref()
        .and_then(plain_path_core::last_segment)
        .map(str::to_string);
    facts.where_line = facts::where_line(called, facts.cwd_shown.as_ref().map(|w| w.0.as_str()));
    if facts.agent.is_none() {
        facts.agent = locate::facts_agent(home, path).map(Into::into);
    }
    // 此刻谁持着它：判活只问这一处（照那一家声明的方式判；判不了 ⇒ 没有人、且「状态不明」说是判不了）。
    let holders = locate::facts_holders(home, path);
    facts.writers = holders.clone().unwrap_or_default();
    facts.writers_line = facts::writers_line(&facts.writers);
    // 分叉来的 ⇒ 那一句照父会话那份记录起名（与标签页 · 历史清单同一个函数）；父会话的记录不在 ⇒ 名字退到会话号头 8 位。
    facts.forked_line = facts.forked_from.as_deref().map(|parent| {
        let label = match locate::session_record(home, parent) {
            Ok(p) => crate::history::listing::label_facts_of(&p),
            Err(_) => crate::history::search_rules::LabelFacts::unread(parent, None),
        };
        facts::forked_line(&crate::history::search_rules::session_label(&label).0)
    });
    dress_words_among(&mut facts, crate::agents::REGISTRY);
    dress_kept(
        &mut facts,
        crate::history::history_annotations::kept_for_resume(
            crate::history::history_annotations::resume_with_of(sid),
            Path::new(path),
        ),
    );
    // 需手动：那台 pidfile 此刻说在等 ⇒ 配上记录里没结果的那一步判种类（不累加）。
    // 答题口没接上 ⇒ 那一句（[`answer_off_of`]，每次按持着它的进程现查）；配上挂着的待答请求（`needs.ask`：可以怎么答；
    // 挡着终端的那种 pidfile 不说在等，照它补出一份），没有挂着的 ⇒「只能在终端里答」换成它为什么（[`dress_ask`]）。
    facts.answer_off = answer_off_of(&facts.writers, facts.agent.as_deref());
    // 无人答时自动答：注解里那一格 · 上一条替人答过的那一句（判定与记录都住 `control::sessions::asks`）。
    facts.auto_answer =
        crate::history::history_annotations::auto_answer_of(sid).map(|a| a.after_min);
    facts.auto_answer_choices = crate::control::sessions::asks::auto_choices(facts.auto_answer);
    facts.ask_end = crate::control::sessions::asks::ended(sid);
    // 需手动的种类 · 后台那一句：照这台活会话表配（与状态一句的读口同一处，`locate::dress_live`）；需手动再配上挂着的待答请求。
    let live = crate::history::live_table::now(home);
    let needs = locate::dress_live(
        &mut facts,
        &live,
        sid,
        Path::new(path),
        crate::common::time::now_ms(),
    );
    facts.needs = dress_ask(needs, sid, facts.answer_off.as_ref());
    // 每一步还没结果时的样子：在等你 · 在跑 · 状态不明（界面只读这一格）。判不了活 ⇒ 状态不明说的是判不了。
    facts::settle_pending(&mut facts, holders.is_some());
    // 通知组：照此刻的交回定哪几条不露、写组头（钟面照看的那一台）。
    facts::settle_notices(&mut facts, tz);
    // 重试串：照结局写整句（钟面照看的那一台）。
    facts::settle_retries(&mut facts, tz);
    // 会话血缘：由谁启动 · 起了哪几个（不累加，每次现查；子会话隐不隐藏照同一处判）连同那两句。
    let (parent, children) = kin_of(home, sid, &crate::history::session_hidden::Here::read_now());
    facts::set_kin(&mut facts, parent, children);
    // 分页 ⇒ 判定与写好的句都照整张算过了，这里只切交出去的那一份；回包上限照切过的量。
    let pages = (limit.is_some() || after.is_some()).then(|| {
        use cmd_wire::sessions::history::search::ListPage;
        let after = after.unwrap_or_default();
        let notices_exact = !facts.notices_at_bound();
        let touched_exact = !facts.touched_at_bound();
        FactsPages {
            children: ListPage::window(&mut facts.children, after.children, limit, true),
            notices: ListPage::window(&mut facts.notices, after.notices, limit, notices_exact),
            touched_files: ListPage::window(
                &mut facts.touched_files,
                after.touched_files,
                limit,
                touched_exact,
            ),
        }
    });
    let reply = FactsReply {
        path: found.then(|| path.to_string()),
        facts,
        pages,
    };
    match over_cap(&reply) {
        Some(said) => Err(HistoryFactsErr::TooLarge(said.into())),
        None => Ok(reply),
    }
}

/// 权限档 · 模型那几格的字：照 `registry` 里那一家的起会话面问（认不出是哪一家 · 那一家没有那一格 · 认不出那个值 ⇒ 那一格 `null`，不借别家的）。
pub(crate) fn dress_words_among(
    facts: &mut crate::observe::recognize::facts::SessionFacts,
    registry: &[crate::agents::Adapter],
) {
    let face = facts
        .agent
        .as_deref()
        .and_then(|kind| crate::agents::launch_face_among(registry, kind));
    // 权限档的字：那一家的权限档那一处给（同 `session-permission` 回包的 `modeText`）。
    facts.permission_mode_text = face
        .as_ref()
        .and_then(|face| face.permission.as_ref())
        .zip(facts.permission_mode.as_deref())
        .and_then(|(permission, mode)| permission.text_of(mode))
        .map(crate::common::cells::Words);
    // 模型的字：那一家的模型那一处给（同起会话的那张表的系列名）。
    let model = facts.usage.as_ref().and_then(|u| u.model.as_deref());
    facts.model_text = face
        .as_ref()
        .and_then(|face| face.model_text)
        .zip(model)
        .and_then(|(text, model)| text(model))
        .map(crate::common::cells::Words);
    facts.model_pick = face
        .as_ref()
        .and_then(|face| face.model_pick)
        .zip(model)
        .and_then(|(pick, model)| pick(model))
        .map(str::to_string);
}

/// 终端没了时换的那一项还算数（[`crate::history::history_annotations::kept_for_resume`]，恢复读同一份）⇒ 模型 · 权限档那几格写它：下次恢复就照它起。
pub(crate) fn dress_kept(
    facts: &mut crate::observe::recognize::facts::SessionFacts,
    kept: Option<cmd_wire::sessions::history::listing::ResumeWith>,
) {
    let Some(k) = kept else { return };
    // 认不出是哪一家的 ⇒ 那两格的字没有那一家可问（缺），换的那一项照记。
    let face = facts
        .agent
        .as_deref()
        .and_then(|kind| crate::agents::launch_face_among(crate::agents::REGISTRY, kind));
    if let Some(m) = k.permission_mode {
        facts.permission_mode_text = face
            .as_ref()
            .and_then(|face| face.permission.as_ref())
            .and_then(|permission| permission.text_of(&m))
            .map(crate::common::cells::Words);
        facts.permission_mode = Some(m);
    }
    if let Some(m) = k.model {
        facts.model_text = face
            .as_ref()
            .and_then(|face| {
                face.model_word(
                    &m,
                    crate::sessions::launch::session_open_face::listed_models(&face).as_deref(),
                )
            })
            .map(crate::common::cells::Words);
        facts.model_pick = Some(m);
    }
}

/// 这条会话的主会话与子会话（`here` ＝ 这台的会话血缘 · 启动台账 · 偏好；注解现读）：会话事实那两格。
pub(crate) fn kin_of(
    home: impl crate::agents::IntoHomes,
    sid: &str,
    here: &crate::history::session_hidden::Here,
) -> (
    Option<crate::observe::recognize::facts::Kin>,
    Vec<crate::observe::recognize::facts::Kin>,
) {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    use crate::history::session_hidden::title_here;
    use crate::observe::recognize::facts::Kin;
    let annotations = match crate::history::history_annotations::load() {
        crate::history::history_annotations::Loaded::Read(t) => t,
        _ => Default::default(),
    };
    let live = crate::history::live_table::now(home);
    let bg = live.background();
    let housing = crate::host::Housing::here();
    let face = |k: &str| {
        let life = live.life_of(k);
        crate::wire::SessionFace::listed(&life, housing.live(k, &life).as_ref())
    };
    let kin = |k: &str| Kin {
        sid: k.to_string(),
        title: title_here(k, &annotations),
        face: face(k),
        hidden: crate::history::session_hidden::hidden_here(
            here,
            &annotations,
            k,
            crate::history::session_hidden::recorded_live(home, &bg, k),
            &|p| title_here(p, &annotations),
        ),
    };
    let parent = here.parent_of(sid).map(kin);
    let children = here.lineage.children_of(sid).into_iter().map(kin).collect();
    (parent, children)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/history_paging_tests.rs"]
mod paging_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/needs_merge_tests.rs"]
mod needs_merge_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/history_bytes_tests.rs"]
mod bytes_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/history_read_cap_tests.rs"]
mod read_cap_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/history/facts_by_sid_tests.rs"]
mod facts_by_sid_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/facts_where_tests.rs"]
mod facts_where_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/facts_shown_tests.rs"]
mod facts_shown_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/history_image_tests.rs"]
mod image_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/list_page_tests.rs"]
mod list_page_tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/history_find_head_tests.rs"]
mod find_head_tests;
