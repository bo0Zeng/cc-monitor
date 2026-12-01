//! 一份会话记录一张扫描图：冷开一条会话时界面问的那几样（尾段 · 骨架索引 · 用户输入 · 轮次 · 事实）一遍扫出来，
//! 按（路径 · 长度 · 修改时刻）留着，那几条帧命令（`history-tail` · `-index` · `-user-inputs` · `-turns` · `-facts`）从字节 0 问时共用。
//!
//! - 一遍：每个完整行只解析一次，同一个值喂给五样各自的那一步（各自的口径仍只住各自的模块：
//!   [`super::recognize::index_row::index_row_of`] · [`super::recognize::user_inputs::user_input_of`] · [`super::recognize::turns::TurnScan`] ·
//!   [`super::recognize::facts::note_record`] · [`super::lines::counts`]）。
//! - 留着：没变 ⇒ 那一张；变长了 ⇒ 核游标前那几个字节（见证），对得上就从那一张接着扫追加的那一截（还没收尾那一轮的扫描状态
//!   也留着；那一张没人攥着 ⇒ 整张拿过来就地接着扫、不抄，主线外清单没变时用户输入与轮次只滤追加的那一截；
//!   还有人攥着 ⇒ 抄一份接着扫、攥着的不动）、对不上 ⇒ 整份重扫；条数与估算字节各有上限，超了先淘汰最久没用的；单张比字节上限还大 ⇒ 不进缓存、一张都不挤
//!   （只留事实尾巴；装了骨架的家时下一问 [`RecordScans::get`] 照骨架起步 —— 每问解析一次骨架，没变不读记录，
//!   [`RecordScans::peek`] 拿不到它；没装 ⇒ 每问整份重扫）。
//!   缓存常驻上界 = 字节上限（取法见 [`MAX_BYTES`]）；超的那一张只在调用方用着 · 旁线程落骨架攥着时在内存里。
//! - 只有界面问的才留：收下在跑的会话那一路（预读）只借那一张（[`RecordScans::lend`]），取完就放、只留事实尾巴；
//!   之后界面再开照骨架起步。预读与界面撞在同一趟扫上 ⇒ 照界面的留。
//! - 落盘：大记录扫完落一份骨架（[`super::skeleton`]）；进程里没有那一张时照骨架起步 —— 没变 ⇒ 不读，变长了 ⇒ 只读追加的那一截。
//! - 同时冷开同一份（界面开一条会话几问是一齐发的）：先到的那一个扫，后到的等它扫完拿同一张 —— 那一张是它们发问之后才扫完的，
//!   每样都带着 `end`，续取从那里接。
//! - 只扫到问的那一刻的长度：之后写进来的不在这一张里（键对得上内容）。
//! - 事实尾巴：一张图被挤掉时按路径留下它的事实累加器（游标 · 见证 · 累加器），至多 [`TAIL_KEEP`] 条；
//!   之后问事实（[`RecordScans::facts`]）图不在、尾巴在且见证对得上 ⇒ 只认事实地接着读追加的那一截，不读骨架、不整份重扫。
//!   尾巴里另有一张稀疏的行起点表（每 [`MARK_EVERY`] 个可计行一个起点）：按行号取正文找起点（[`RecordScans::seek_line`]）照它跳，
//!   不为一个起点重建整张图（超字节上限那一份每问重建要照骨架整份解析一遍）。超字节上限那一份的尾巴另带轮次那一格（[`Turns`]）：
//!   问轮次（[`RecordScans::turns`]）照它只接着读追加的那一截。
//! - 冷开一份没骨架的大记录（[`RecordScans::cold`]）：先只数行（[`RecordScans::count`]，不解析），留下的尾巴只有行起点表、事实那一格空着；
//!   尾段照它切（[`RecordScans::tail`]），整份那一遍随后由预读借着扫（[`RecordScans::lend`]），扫完换成记着事实的尾巴。

use super::recognize::facts::{ContextLimits, SessionFacts};
use super::recognize::index_row::IndexRow;
use super::recognize::turns::{TurnRow, TurnScan};
use super::recognize::user_inputs::UserInputRow;
use super::skeleton::{Look, Mark, Skeletons};
use crate::agents::mainline::Chain;
use crate::platform::fs::{Ro, RoFile};
use cmd_wire::sessions::session::TailPlan;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

/// 一遍扫出来的那几样（都是从字节 0 起）。
#[derive(Debug, Default)]
pub struct ScanMap {
    /// 最后一个完整行之后的字节位置（残尾不算）。
    pub end: u64,
    /// 扫的那一刻的文件长度（进程里留着的那张续扫时认「变长了」用）。
    seen: u64,
    /// 每个可计行的字节起点（尾段按 `n` 现切）。
    starts: Vec<u64>,
    pub(crate) index: Vec<IndexRow>,
    pub inputs: Vec<UserInputRow>,
    pub(crate) turns: Vec<TurnRow>,
    /// 主线外清单（回退掉的那几条，文件序；`history-branch`）。用户输入与轮次已经不含它们。
    pub off: Vec<String>,
    /// 主线外清单分成的段（`off` 的下标区间，链索引分的：[`Chain::runs`]）。
    pub runs: Vec<std::ops::Range<usize>>,
    /// 定上下文上限之前的事实（上限按每次问的上限表现定，[`RecordScans::facts`]）。
    pub(crate) facts: SessionFacts,
    /// 接着扫要的那几样（骨架也落它）。
    rest: Rest,
    /// 估算的常驻字节（字节上限按它算）。
    bytes: usize,
    /// 盘上骨架照的是读到哪的这一份（没落过 ⇒ 0）：接着扫过了门槛才再落（[`super::skeleton::Skeletons::rewrite_after`]）。
    stored: u64,
    /// 收这一张时滤到了哪（就地接着扫只滤追加的那一截，[`Scan::done_counting`]）。
    kept: Kept,
}

/// 收一张图时滤到了哪：`rest` 里没滤的用户输入与轮次各收过几条 · 骨架索引几行 · 轮次末尾那一条是不是还开着那一轮的收尾 ·
/// 滤过的那几份的估算字节（不含还开着那一轮）。
#[derive(Debug, Default, Clone, Copy)]
struct Kept {
    inputs: usize,
    turns: usize,
    index: usize,
    open: bool,
    est: Est,
}

/// 骨架索引 · 滤过的用户输入 · 滤过的轮次各自的估算常驻字节之和（[`ScanMap::estimate`]）。
#[derive(Debug, Default, Clone, Copy)]
struct Est {
    index: usize,
    inputs: usize,
    turns: usize,
}

/// 就地接着扫时从那一张拿过来的滤过的那几份（轮次已摘掉还开着那一轮的收尾）与当时的主线外清单。
#[derive(Debug)]
struct Shown {
    inputs: Vec<UserInputRow>,
    turns: Vec<TurnRow>,
    off: Vec<String>,
    kept: Kept,
}

/// 接着扫要的：游标前的见证 · 没滤主线外的用户输入与收了尾的轮次 · 还没收尾那一轮 · 链索引；
/// 外加实时跟读起步要的两样：说到子运行的那几行说了什么（派出 · 对上 · 收场与时刻，不留原文，[`super::runs::said_of`]）·
/// 最后一件说了的「此刻在干什么」。
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Rest {
    witness: Vec<u8>,
    inputs: Vec<UserInputRow>,
    #[serde(with = "super::recognize::turns::skel::rows")]
    turns: Vec<TurnRow>,
    open: TurnScan,
    #[serde(with = "crate::agents::mainline::skel")]
    chain: Chain,
    #[serde(with = "super::runs::skel")]
    runs: Vec<super::runs::RunSaid>,
    activity: Option<crate::agents::SessionActivity>,
}

/// 扫到一半的样子：从它接着读（[`Scan::feed`]），读完收成一张图（[`Scan::done`]）。骨架落的也是它（[`ScanView`] 是借着写的那一形）。
#[derive(Debug, Default, Deserialize)]
struct Scan {
    end: u64,
    starts: Vec<u64>,
    index: Vec<IndexRow>,
    #[serde(deserialize_with = "super::recognize::facts::skel::deserialize")]
    facts: SessionFacts,
    rest: Rest,
    /// 从一张图就地接着扫的 ⇒ 那一张滤过的那几份（[`ScanMap::into_scan`]）；从 0 · 照骨架起步 ⇒ `None`。不落骨架。
    #[serde(skip)]
    shown: Option<Shown>,
}

/// 骨架里那一份（借着写）。字段名与 [`Scan`] 相同。
#[derive(Serialize)]
struct ScanView<'a> {
    end: u64,
    starts: &'a [u64],
    index: &'a [IndexRow],
    #[serde(serialize_with = "super::recognize::facts::skel::serialize")]
    facts: &'a SessionFacts,
    rest: &'a Rest,
}

/// 盘上那一份：读到哪了 ＋ 扫到一半的样子。
#[derive(Deserialize)]
struct Skel {
    mark: Mark,
    scan: Scan,
}

#[derive(Serialize)]
struct SkelView<'a> {
    mark: Mark,
    scan: ScanView<'a>,
}

/// 一份记录归的那一家：家名与它的记录面，从调用方手里那一根上一并取（同一个来源，扫描图里不再照路径另认）。
/// 实时那一路（watcher 手里那一根）· 按 sid 找到的那一条（[`crate::agents::SessionAt`]）· 过围栏的那个家各交各的。
#[derive(Clone, Copy)]
pub struct Family {
    pub(crate) kind: &'static str,
    pub(crate) face: crate::agents::RecordFace,
}

impl Family {
    /// 注册表上 `kind` 那一家（手里只有家名的调用方用）。注册表上没有它 ⇒ `None`。
    pub fn of(kind: &'static str) -> Option<Self> {
        crate::agents::record_face(kind).map(|face| Family { kind, face })
    }
}

/// 一行照那一家读（它不读的行只留它给的几格，[`crate::agents::Line::whole`]）；说不出是哪一家的 ⇒ 不问哪一家。
fn line_of<'a>(family: Option<&Family>, text: &'a str, start: u64) -> crate::agents::Line<'a> {
    crate::agents::Line::whole(family.map(|f| &f.face), text, start)
}

/// 这一行说主运行此刻在干什么（这一家的记录说才有）：子运行的记录不算（同实时那一路 `watcher::send_line`）。
/// 整份扫与冷开先数行时尾部那一截（[`RecordScans::count`]）同这一判。
fn said_by(
    face: Option<&crate::agents::RecordFace>,
    line: &crate::agents::Line<'_>,
) -> Option<crate::agents::SessionActivity> {
    let face = face?;
    let a = face.activity.and_then(|f| f(line))?;
    face.run_of
        .is_none_or(|f| line.value().and_then(f).is_none())
        .then_some(a)
}

/// 这一家那条把一行翻成通用记录的函数（[`crate::agents::RecordFace::parse`]）。
type Translate = fn(&crate::agents::Line<'_>) -> Result<Option<crate::agents::Translated>, String>;

/// 一行的骨架索引行（扫描图 · 从中间起的那一截同一处）：类 · 画法 · 人说的取自整条翻译出的那条通用记录（吃同一份解析）。
/// 不算一行（[`super::lines::counts`] 口径）⇒ `None`。那条通用记录一并交回（通知组吃它）。
/// 认不出是哪一家的（`kind` 缺）⇒ 不问哪一家：那一行只有起点与长度。
fn index_row(
    kind: Option<&str>,
    translate: Option<Translate>,
    line: &crate::agents::Line<'_>,
    beat: Option<&crate::agents::beat::Beat<'_>>,
    body: &[u8],
    read: u64,
) -> Option<(IndexRow, Option<crate::agents::record::Record>)> {
    if !super::lines::counts(body) {
        return None;
    }
    let Some(kind) = kind else {
        let row = IndexRow {
            o: line.start(),
            n: read,
            ..IndexRow::default()
        };
        return Some((row, None));
    };
    let rec = translate
        .and_then(|parse| parse(line).ok().flatten())
        .and_then(|t| t.record)
        .map(|b| b.rec);
    let row = super::recognize::index_row::index_row_of(
        kind,
        line.value(),
        beat,
        rec.as_ref(),
        line.start(),
        read,
    );
    Some((row, rec))
}

impl Scan {
    /// 从 `self.end` 接着读 `r`（`r` 已定位在那里），读到 `upto` 为止（之后的不读；残尾不计）。
    fn feed<R: std::io::BufRead>(
        &mut self,
        r: R,
        upto: u64,
        family: Option<Family>,
    ) -> std::io::Result<()> {
        // 家与面取自同一根（调用方手里那一根）：链 · 此刻在干什么 · 子运行 · 骨架行翻译 · 一拍照这张面；
        // 骨架行的类 · 用户输入 · 轮次 · 事实那几处仍照家名回注册表取那一家（`recognize` 那几问按家名问）。
        let kind = family.map(|f| f.kind);
        let face = family.map(|f| f.face);
        let chain = face.and_then(|f| f.chain);
        // 说不出是哪一家的（`family` 缺）⇒ 不问哪一家：每行只占一行骨架索引，别的一样不认。
        let runs = face
            .as_ref()
            .map_or(crate::agents::RunFaces::NONE, crate::agents::RunFaces::of);
        let translate = face.map(|f| f.parse);
        let mut lines = super::lines::Lines::new(r, self.end).upto(upto);
        while let Some(row) = lines.next()? {
            let (start, buf) = (row.at, row.whole);
            let read = buf.len();
            self.end = start + read as u64;
            slide(&mut self.rest.witness, buf);
            let body = row.body();
            // 一行只解一次：链事实与下面那四样吃同一份；那一家不读的行不整行建树（[`line_of`]）。
            let text = String::from_utf8_lossy(body);
            let line = line_of(family.as_ref(), &text, start);
            let v = line.value();
            if let Some(f) = chain.and_then(|c| c(&line)) {
                self.rest.chain.load(f);
            }
            self.rest
                .runs
                .extend(super::runs::said_of(&runs, line.text()));
            if let Some(a) = said_by(face.as_ref(), &line) {
                self.rest.activity = Some(a);
            }
            // 一拍也只算一次：骨架索引 · 用户输入 · 轮次 · 事实吃同一拍。
            let beat = face.zip(v).and_then(|(f, v)| f.beat(v));
            let row = index_row(kind, translate, &line, beat.as_ref(), body, read as u64);
            // 这一行的行号（不算一行的那几行与下一行同号，它们解析不出记录、用不上）。
            let line = self.starts.len() as u64;
            if let Some((row, rec)) = row {
                if let (Some(rec), true) = (rec.as_ref(), v.is_some()) {
                    super::recognize::facts::note_notice(&mut self.facts, rec, row.sc);
                }
                self.starts.push(start);
                self.index.push(row);
            }
            let (Some(kind), Some(v), Some(beat)) = (kind, v, beat) else {
                continue;
            };
            if let Some(mut row) = super::recognize::user_inputs::user_input_given(kind, v, &beat) {
                row.at = start;
                row.line = line;
                self.rest.inputs.push(row);
            }
            if let Some(row) = self.rest.open.line(start, line, kind, v, &beat) {
                self.rest.turns.push(row);
            }
            if super::recognize::facts::could_matter(kind, body, &self.facts) {
                super::recognize::facts::note_record(&mut self.facts, kind, v, &beat);
            }
        }
        Ok(())
    }

    /// 收成一张图（同 [`Self::done_counting`]，不要抄了几行）。
    fn done(self, seen: u64) -> ScanMap {
        self.done_counting(seen).0
    }

    /// 收成一张图：还开着的那一轮照收尾交出（扫描状态留着、续扫接着用）· 链索引算一次 · 用户输入与轮次照主线外清单滤。
    /// 另回：为它整份抄了几行（`RecordScans` 的 `copied` 那一格）。
    ///
    /// 从一张图就地接着扫的（[`Self::shown`] 在）且主线外清单没变 ⇒ 滤过的那两份只接上追加的那一截、估算字节只加那一截的；
    /// 别的（从 0 · 照骨架起步 · 清单变了）⇒ 整份重滤、整份重估。
    fn done_counting(mut self, seen: u64) -> (ScanMap, u64) {
        self.rest.chain.settle();
        let off_now = self.rest.chain.off();
        let runs = self.rest.chain.runs().to_vec();
        let gone: std::collections::HashSet<&str> = off_now.iter().map(String::as_str).collect();
        let shown = self.shown.take().filter(|s| s.off.as_slice() == off_now);
        let (off, mut turns, inputs, mut est, copied) = match shown {
            Some(s) => {
                let (mut inputs, mut turns, mut est) = (s.inputs, s.turns, s.kept.est);
                let new_inputs = &self.rest.inputs[s.kept.inputs..];
                let new_turns = &self.rest.turns[s.kept.turns..];
                for r in new_inputs
                    .iter()
                    .filter(|r| !gone.contains(r.uuid.as_str()))
                {
                    est.inputs += input_bytes(r);
                    inputs.push(r.clone());
                }
                for t in new_turns.iter().filter(|t| !gone.contains(t.uuid.as_str())) {
                    est.turns += turn_bytes(t);
                    turns.push(t.clone());
                }
                est.index += self.index[s.kept.index..]
                    .iter()
                    .map(index_bytes)
                    .sum::<usize>();
                let copied = (new_inputs.len() + new_turns.len()) as u64;
                (s.off, turns, inputs, est, copied)
            }
            None => {
                let mut inputs = self.rest.inputs.clone();
                let mut turns = self.rest.turns.clone();
                let copied = (inputs.len() + turns.len()) as u64;
                inputs.retain(|r| !gone.contains(r.uuid.as_str()));
                turns.retain(|t| !gone.contains(t.uuid.as_str()));
                let est = Est {
                    index: self.index.iter().map(index_bytes).sum(),
                    inputs: inputs.iter().map(input_bytes).sum(),
                    turns: turns.iter().map(turn_bytes).sum(),
                };
                (off_now.to_vec(), turns, inputs, est, copied)
            }
        };
        // 还开着的那一轮照收尾交出：它每趟都会变，不进 `kept.est`（估算字节另加）、续扫时先摘掉（[`ScanMap::into_scan`]）。
        let open = self
            .rest
            .open
            .clone()
            .finish()
            .filter(|row| !gone.contains(row.uuid.as_str()));
        let kept = Kept {
            inputs: self.rest.inputs.len(),
            turns: self.rest.turns.len(),
            index: self.index.len(),
            open: open.is_some(),
            est,
        };
        est.turns += open.as_ref().map_or(0, turn_bytes);
        turns.extend(open);
        if !gone.is_empty() {
            super::recognize::facts::drop_off_notices(&mut self.facts, &gone);
        }
        drop(gone);
        let mut map = ScanMap {
            end: self.end,
            seen,
            starts: self.starts,
            index: self.index,
            inputs,
            turns,
            off,
            runs,
            facts: self.facts,
            rest: self.rest,
            bytes: 0,
            stored: 0,
            kept,
        };
        map.bytes = map.estimate(&est);
        (map, copied)
    }
}

/// 一行骨架索引的估算常驻字节（[`ScanMap::estimate`] 那一路）。
fn index_bytes(r: &IndexRow) -> usize {
    let opt = |s: &Option<String>| s.as_ref().map_or(0, String::len);
    96 + opt(&r.u) + opt(&r.x) + opt(&r.ts)
}

/// 一条用户输入的估算常驻字节。
fn input_bytes(r: &UserInputRow) -> usize {
    72 + r.uuid.len() + r.timestamp.len() + r.excerpt.len()
}

/// 一轮的估算常驻字节。
fn turn_bytes(t: &TurnRow) -> usize {
    160 + t.uuid.len()
        + t.start.len()
        + t.end.len()
        + t.said.len()
        + t.reply.len()
        + t.shown.iter().map(|c| 24 + c.len()).sum::<usize>()
        + t.folds
            .iter()
            .map(|f| {
                120 + f.after.len()
                    + f.until.as_ref().map_or(0, String::len)
                    + f.span.text.len()
                    + f.parts.iter().map(|p| 24 + p.text.len()).sum::<usize>()
            })
            .sum::<usize>()
        + t.pending
            .iter()
            .map(|p| 64 + p.id.len() + p.name.len() + p.what.as_ref().map_or(0, String::len))
            .sum::<usize>()
}

impl ScanMap {
    /// 实时跟读从这一张起步要的那几样：读到哪（游标 · 当时的长度 · 游标前的见证）· 几个可计行 · 链索引 ·
    /// 说到子运行的那几行说了什么 · 最后一件说了的「此刻在干什么」。
    pub(crate) fn seen(&self) -> u64 {
        self.seen
    }

    pub(crate) fn witness(&self) -> &[u8] {
        &self.rest.witness
    }

    pub(crate) fn lines(&self) -> u64 {
        self.starts.len() as u64
    }

    pub(crate) fn chain(&self) -> &Chain {
        &self.rest.chain
    }

    pub(crate) fn runs(&self) -> &[super::runs::RunSaid] {
        &self.rest.runs
    }

    pub(crate) fn activity(&self) -> Option<crate::agents::SessionActivity> {
        self.rest.activity
    }

    /// 某一条记录（`uuid`）落在主线的第几轮、那一轮从何时起（分叉框顶上那一句）：数它之前起了几轮（轮次同 `history-turns`）。
    /// 找不到那一条 / 它在第一句之前 ⇒ `None`。
    pub fn turn_at(&self, uuid: &str) -> Option<(u64, String)> {
        let at = self.index.iter().find(|r| r.u.as_deref() == Some(uuid))?.o;
        let n = self.turns.partition_point(|t| t.at <= at);
        let t = self.turns.get(n.checked_sub(1)?)?;
        Some((n as u64, t.start.clone()))
    }

    /// 抄一份接着扫要抄几行（`RecordScans` 的 `copied` 那一格）。
    fn rows(&self) -> u64 {
        (self.starts.len() + self.index.len() + self.rest.inputs.len() + self.rest.turns.len())
            as u64
    }

    /// 接着扫，这一张别人还攥着（旁线程在落骨架 · 调用方还在用）：抄一份，从 `end` 往后读；攥着的那张一格不动。
    fn resume(&self) -> Scan {
        Scan {
            end: self.end,
            starts: self.starts.clone(),
            index: self.index.clone(),
            facts: self.facts.clone(),
            rest: self.rest.clone(),
            shown: None,
        }
    }

    /// 接着扫，这一张只剩调用方这一份：整张拿过来接着往后读，不抄（还开着那一轮的收尾先摘掉，收图时照新的状态再收）。
    fn into_scan(self) -> Scan {
        let mut turns = self.turns;
        if self.kept.open {
            turns.pop();
        }
        Scan {
            end: self.end,
            starts: self.starts,
            index: self.index,
            facts: self.facts,
            rest: self.rest,
            shown: Some(Shown {
                inputs: self.inputs,
                turns,
                off: self.off,
                kept: self.kept,
            }),
        }
    }

    fn view(&self) -> ScanView<'_> {
        ScanView {
            end: self.end,
            starts: &self.starts,
            index: &self.index,
            facts: &self.facts,
            rest: &self.rest,
        }
    }

    /// 尾段那张图：最后 `n` 个可计行从哪开始（与现数一遍行的 [`tail_plan_from`] 同口径）。
    pub(crate) fn tail(&self, n: usize) -> super::lines::Tail {
        let total = self.starts.len();
        let from = total - n.max(1).min(total);
        super::lines::Tail {
            plan: TailPlan {
                total: total as u64,
                tail_from: from as u64,
                split_at: self.starts.get(from).copied().unwrap_or(self.end),
                end: self.end,
            },
            last: self.starts.last().copied(),
        }
    }

    /// 粗估常驻字节：每行一份定长 ＋ 里面的串长。骨架索引 · 用户输入 · 轮次那三份的和由收图那一下交来（`est`，就地接着扫时只加了追加的那一截）。
    fn estimate(&self, est: &Est) -> usize {
        let off: usize =
            self.off.iter().map(|o| 24 + o.len()).sum::<usize>() + 16 * self.runs.len();
        let inputs = off + est.inputs;
        let (index, turns) = (est.index, est.turns);
        // 接着扫要的那几样：没滤的用户输入与轮次（与滤过的同量级）· 链索引每个节点几个短串。
        let chain = self.rest.chain.len() * 160
            + self
                .rest
                .runs
                .iter()
                .map(super::runs::RunSaid::bytes)
                .sum::<usize>();
        self.starts.len() * 8 + index + 2 * (inputs + turns) + chain + 1024
    }
}

/// 一份记录的键：长度 ＋ 修改时刻（路径在槽上）。
type Stamp = (u64, Option<SystemTime>);

struct Slot {
    path: PathBuf,
    stamp: Stamp,
    map: Arc<ScanMap>,
    used: u64,
}

/// 正在扫的那一份：后到的等它。
#[derive(Default)]
struct Flight {
    done: Mutex<Option<Result<Arc<ScanMap>, String>>>,
    cv: Condvar,
    /// 扫完留不留（界面问的 · 本来留着的 ⇒ 留；只有预读借 ⇒ 不留）：起的那一趟与后到的界面在 [`Inner`] 的锁里写，收尾在同一把锁里读。
    keep: std::sync::atomic::AtomicBool,
    /// 接着留着的那一张扫（它已从缓存摘下、交给这一趟）：问「留没留着这一份」的照留着答（[`RecordScans::held`]）。
    resumed: bool,
}

/// 一张图被挤掉 · 不留时留下的：事实累加器与稀疏的行起点表，从 `end` 接着读（读之前核游标前的见证）。
/// 冷开先数行（[`RecordScans::count`]）留下的也是它，只是事实那一格空着（整份解析过才定）。
#[derive(Clone)]
struct Tail {
    path: PathBuf,
    end: u64,
    /// 读到 `end` 那一趟看到的文件长度。
    seen: u64,
    witness: Vec<u8>,
    /// `None` ⇒ 只数过行、没解析过（问事实照整份扫）。
    facts: Option<SessionFacts>,
    /// 第 `i * MARK_EVERY` 个可计行的起点（[`MARK_EVERY`]）。
    marks: Vec<u64>,
    /// 到 `end` 为止一共几个可计行。
    lines: u64,
    /// 超字节上限那一份放下时另带的轮次那一格（[`Turns`]）；别的尾巴 ⇒ `None`。
    turns: Option<Arc<Turns>>,
    used: u64,
}

/// 超字节上限那一份（整张图不进缓存）放下时，事实尾巴另带的**轮次那一格**：没滤的轮次 · 还没收尾那一轮的扫描状态 · 链索引 ·
/// 滤过主线外的轮次与当时的主线外清单。问轮次（[`RecordScans::turns`]）照它接着读追加的那一截（随尾巴一起，[`RecordScans::follow`]），
/// 不为一问照骨架整份解析、也不整份重扫。常驻：轮次（没滤的与滤过的各一份）＋ 链索引（比整张图少骨架索引 · 行起点 · 用户输入 · 事实）；只有超上限的那几份带它，
/// 跟事实尾巴一样不算进 [`MAX_BYTES`]、条数随 [`TAIL_KEEP`] 封顶。
#[derive(Debug, Clone)]
pub(crate) struct Turns {
    /// 读到哪（同它所在那条尾巴的游标）。
    end: u64,
    /// 滤过主线外的轮次（还没收尾那一轮照收尾放在末尾，`open` 记着有没有）。
    shown: Vec<TurnRow>,
    open: bool,
    /// 滤 `shown` 时的主线外清单。
    off: Vec<String>,
    /// `raw` 里已滤进 `shown` 的条数。
    kept: usize,
    /// 收了尾的轮次（没滤主线外）。
    raw: Vec<TurnRow>,
    scan: TurnScan,
    chain: Chain,
}

impl Turns {
    /// 从一张收好的图上取（[`Scan::done_counting`] 收好的那几样原样带走）。
    fn of(map: &ScanMap) -> Self {
        Turns {
            end: map.end,
            shown: map.turns.clone(),
            open: map.kept.open,
            off: map.off.clone(),
            kept: map.kept.turns,
            raw: map.rest.turns.clone(),
            scan: map.rest.open.clone(),
            chain: map.rest.chain.clone(),
        }
    }

    /// 接着认一行（`n` ＝ 它的行号，同扫描图那一口径：不算一行的那几行与下一行同号）。认的那几样同 [`Scan::feed`]：链 · 轮次。
    fn feed(&mut self, family: &Family, text: &str, at: u64, n: u64) {
        let line = line_of(Some(family), text, at);
        if let Some(f) = family.face.chain.and_then(|c| c(&line)) {
            self.chain.load(f);
        }
        let Some(v) = line.value() else {
            return;
        };
        let Some(beat) = family.face.beat(v) else {
            return;
        };
        if let Some(row) = self.scan.line(at, n, family.kind, v, &beat) {
            self.raw.push(row);
        }
    }

    /// 读到 `end` 收一次：主线外清单没变 ⇒ 只滤新收尾的那几轮；变了 ⇒ 整份重滤（同 [`Scan::done_counting`] 那一滤）；
    /// 还没收尾那一轮照此刻的扫描状态收尾放在末尾。
    fn settle(&mut self, end: u64) {
        self.end = end;
        self.chain.settle();
        let off_now = self.chain.off();
        let gone: std::collections::HashSet<&str> = off_now.iter().map(String::as_str).collect();
        if self.open {
            self.shown.pop();
        }
        if off_now == self.off.as_slice() {
            self.shown.extend(
                self.raw[self.kept..]
                    .iter()
                    .filter(|t| !gone.contains(t.uuid.as_str()))
                    .cloned(),
            );
        } else {
            self.shown = self
                .raw
                .iter()
                .filter(|t| !gone.contains(t.uuid.as_str()))
                .cloned()
                .collect();
            self.off = off_now.to_vec();
        }
        self.kept = self.raw.len();
        let open = self
            .scan
            .clone()
            .finish()
            .filter(|r| !gone.contains(r.uuid.as_str()));
        self.open = open.is_some();
        self.shown.extend(open);
    }
}

impl Tail {
    /// 交出去的那一份：不带轮次那一格（那一格只由 [`RecordScans::follow`] 在锁里摘，别处不攥它的引用 ⇒ 接着认时不深拷）。
    fn bare(&self) -> Tail {
        Tail {
            path: self.path.clone(),
            end: self.end,
            seen: self.seen,
            witness: self.witness.clone(),
            facts: self.facts.clone(),
            marks: self.marks.clone(),
            lines: self.lines,
            turns: None,
            used: self.used,
        }
    }

    /// 一行都还没数的那一条（从字节 0 起）。
    fn empty(path: &Path) -> Self {
        Tail {
            path: path.to_path_buf(),
            end: 0,
            seen: 0,
            witness: Vec::new(),
            facts: None,
            marks: Vec::new(),
            lines: 0,
            turns: None,
            used: 0,
        }
    }

    /// 照行起点表答 [`RecordScans::seek_line`]：跳到不晚于第 `want - 1` 行的最近那个起点。
    fn seek(&self, want: u64) -> (u64, u64) {
        match want.min(self.lines).checked_sub(1) {
            Some(k) => {
                let i = k / MARK_EVERY;
                (self.marks[i as usize], i * MARK_EVERY)
            }
            None => (0, 0),
        }
    }
}

struct Inner {
    slots: Vec<Slot>,
    flights: Vec<(PathBuf, Arc<Flight>)>,
    tails: Vec<Tail>,
    tick: u64,
}

impl Inner {
    /// 按路径留下这一张的事实尾巴（同一份旧的那条换掉；满了挤掉最久没用的）。`turns` ⇒ 另带轮次那一格（超字节上限那一份，[`Turns`]）。
    fn leave_tail(&mut self, path: &Path, map: &ScanMap, turns: bool) {
        self.keep_tail(Tail {
            path: path.to_path_buf(),
            end: map.end,
            seen: map.seen,
            witness: map.rest.witness.clone(),
            facts: Some(map.facts.clone()),
            marks: map
                .starts
                .iter()
                .step_by(MARK_EVERY as usize)
                .copied()
                .collect(),
            lines: map.lines(),
            turns: turns.then(|| Arc::new(Turns::of(map))),
            used: self.tick,
        });
    }

    /// 换下同一份旧的那条、留下这一条；满了挤掉最久没用的。
    fn keep_tail(&mut self, t: Tail) {
        self.tails.retain(|x| x.path != t.path);
        self.tails.push(t);
        if self.tails.len() > TAIL_KEEP {
            if let Some(i) = (0..self.tails.len()).min_by_key(|&i| self.tails[i].used) {
                self.tails.remove(i);
            }
        }
    }
}

/// 扫描图的缓存。
pub struct RecordScans {
    max_entries: usize,
    max_bytes: usize,
    inner: Mutex<Inner>,
    /// 骨架的家（全进程那一张图用启动时装的那一份；`None` ⇒ 不读不落）。
    home: Option<Skeletons>,
    /// 到此刻为扫描图从记录里读了多少字节，逐行解析的也记在这里（判据数它，不按墙钟）。
    read: AtomicU64,
    /// 到此刻接着扫 · 收图为扫描图抄过几行（行起点 · 骨架索引 · 用户输入 · 轮次各算一行；判据数它）。
    copied: AtomicU64,
    /// 旁线程上正在落的骨架（哪一份 · 那条线程）。
    writes: Mutex<Vec<(PathBuf, std::thread::JoinHandle<()>)>>,
}

/// 全进程那一份的上限：条数（同时开着的大会话）与估算字节（[`ScanMap::bytes`] 那一路的估算，合起来算）。
///
/// 字节上限 64 MiB 的取法：这是后端给「留着的扫描图」划的常驻预算，按合起来许常驻多少定，不按最大那一份记录定 ——
/// 后端常驻里别的几样各有自己的一份（事实尾巴 [`TAIL_KEEP`] 条约 9 MB · 正文高亮缓存 8 MiB），扫描图这一份比它们大一档；
/// 摊到条数上限 [`MAX_ENTRIES`] 上是一张平均 4 MiB。一张就比整份预算还大的，留它就得把别的全挤掉、别的会话问事实只好回盘重读，
/// 所以它不进缓存（[`RecordScans::fetch`]）：问的那一趟照样整张交给调用方、用完就放；问事实走事实尾巴；
/// 下一问照骨架起步（每问解析一次骨架 · 没变不读记录 · 变长了只读骨架之后追加的；追加的攒够骨架的最小门槛才整份重落一次，
/// 写的量跟着读的量走、不跟着问的次数走）。没装骨架的家 ⇒ 每问整份重扫。
/// 不随单张调大：调大只是把「多大算超」往后推，常驻上界跟着最大那份记录涨。
const MAX_ENTRIES: usize = 16;
const MAX_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 64 << 20,
    over: cap_core::Over::IndexTrim,
};

/// 事实尾巴至多留几条：每个开着的 tab（桌面）/ 会话页（手机）占一条；一条最大约 140 KB（改动文件 1000 条封顶）
/// ＋ 行起点表每 [`MARK_EVERY`] 行 8 字节（30 万行的那份约 37 KB），64 条封顶约 9 MB 加上各份的行起点表。
pub(crate) const TAIL_KEEP: usize = 64;

/// 不留整张图的那一份，尾巴里每这么多个可计行记一个起点（[`RecordScans::seek_line`] 照它跳，跳到之后至多往后数这么多行）。
pub(crate) const MARK_EVERY: u64 = 64;

/// 冷开先数行时，从尾部往前解析这么多字节取「此刻在干什么」（[`RecordScans::count`]）：一块。
pub(crate) const SAID_WINDOW: u64 = crate::common::append_read::READ_BLOCK as u64;

/// 冷开先数行交出的那几样（[`RecordScans::count`]）：读到哪（最后一个完整行之后 · 数的那一刻的长度 · 游标前的见证）· 几个可计行 ·
/// 尾部那一截里最后说的「此刻在干什么」（那一截里没说 ⇒ `None`：整份读完再定）。
#[derive(Debug)]
pub(crate) struct Counted {
    pub(crate) end: u64,
    pub(crate) seen: u64,
    pub(crate) lines: u64,
    pub(crate) witness: Vec<u8>,
    pub(crate) said: Option<crate::agents::SessionActivity>,
}

/// 尾段那张图的数法：`reader` 停在字节 `at`（行首），那一行是第 `line` 个可计行；往后数到最后一个完整行，
/// 只留最近 `n` 个可计行的起点（环形，O(n) 内存，不把整份读进内存）。
pub(crate) fn tail_plan_from<R: std::io::BufRead>(
    reader: R,
    at: u64,
    line: u64,
    n: usize,
) -> std::io::Result<super::lines::Tail> {
    let mut recent: std::collections::VecDeque<u64> = std::collections::VecDeque::new();
    let keep = n.max(1);
    let mut total = line;
    let mut lines = super::lines::Lines::new(reader, at);
    while let Some(row) = lines.next()? {
        if !super::lines::counts(row.body()) {
            continue;
        }
        total += 1;
        recent.push_back(row.at);
        if recent.len() > keep {
            recent.pop_front();
        }
    }
    let end = lines.end();
    // 从中间起、数到的比 `n` 少 ⇒ 起点表给的起点不晚于要的那一行，`recent` 里就是要的那几个。
    let tail_from = total - recent.len() as u64;
    Ok(super::lines::Tail {
        plan: TailPlan {
            total,
            tail_from,
            split_at: recent.front().copied().unwrap_or(end),
            end,
        },
        last: recent.back().copied(),
    })
}

/// 全进程那一份。
pub fn global() -> &'static RecordScans {
    static G: std::sync::OnceLock<RecordScans> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        let scans = RecordScans::new(MAX_ENTRIES, MAX_BYTES.as_len());
        match super::skeleton::installed() {
            Some(home) => scans.with_skeletons(home.clone()),
            None => scans,
        }
    })
}

/// 读过一行之后，见证换成游标前那 [`super::skeleton::WITNESS`] 个字节。
fn slide(w: &mut Vec<u8>, line: &[u8]) {
    let probe = super::skeleton::WITNESS as usize;
    if line.len() >= probe {
        w.clear();
        w.extend_from_slice(&line[line.len() - probe..]);
    } else {
        w.extend_from_slice(line);
        let drop = w.len().saturating_sub(probe);
        w.drain(..drop);
    }
}

/// 读游标前那几个字节、跟见证比（`file` 读完停在 `end`）。回：对得上没有 · 读了几个字节。
fn witness_holds(file: &mut RoFile, end: u64, witness: &[u8]) -> std::io::Result<(bool, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let k = super::skeleton::WITNESS.min(end);
    let mut got = vec![0u8; k as usize];
    file.seek(SeekFrom::Start(end - k))?;
    file.read_exact(&mut got)?;
    Ok((got == witness, k))
}

impl RecordScans {
    pub(crate) fn new(max_entries: usize, max_bytes: usize) -> Self {
        RecordScans {
            max_entries,
            max_bytes,
            inner: Mutex::new(Inner {
                slots: Vec::new(),
                flights: Vec::new(),
                tails: Vec::new(),
                tick: 0,
            }),
            home: None,
            read: AtomicU64::new(0),
            copied: AtomicU64::new(0),
            writes: Mutex::new(Vec::new()),
        }
    }

    /// 骨架落在这个家里（大记录扫完落一份；进程里没有那一张时照它起步）。
    pub(crate) fn with_skeletons(mut self, s: Skeletons) -> Self {
        self.home = Some(s);
        self
    }

    /// 到此刻为扫描图从记录里读了多少字节（实时跟读起步那一趟照它记账；判据也数它）。
    pub(crate) fn bytes_read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    /// 这一趟要逐行解析 `n` 字节（从记录读的，记进读的账）。
    fn parsed_more(&self, n: u64) {
        self.read.fetch_add(n, Ordering::Relaxed);
    }

    /// `path` 此刻算不算冷开一份没骨架的大记录：装了骨架的家、够落骨架那么长、盘上没它的骨架、进程里也没它的图（没留 · 没在扫）
    /// ⇒ 整份解析一遍要的时间跟着记录长度涨。这时先数行交尾段（[`Self::count`]），整份那一遍随后再扫。
    pub(crate) fn cold(&self, path: &Path) -> bool {
        let Some(home) = self.skeletons() else {
            return false;
        };
        let Ok(meta) = Ro::metadata(path) else {
            return false;
        };
        if !home.wants(meta.len()) || home.has(path) {
            return false;
        }
        let g = self.lock();
        !(g.slots.iter().any(|s| s.path == path) || g.flights.iter().any(|(p, _)| p == path))
    }

    /// 冷开先交的那几样：只数行（同扫描图的口径，不解析），读到此刻的最后一个完整行；数出来的行起点表留在尾巴里，
    /// 之后切尾段 · 按行号找起点照它（[`Self::tail`] · [`Self::seek_line`]）。尾部那一截（[`SAID_WINDOW`]）另解析一遍取「此刻在干什么」。
    /// 进程里留着这一份的尾巴 ⇒ 从它接着数。
    pub(crate) fn count(&self, path: &Path, family: Option<Family>) -> std::io::Result<Counted> {
        let t = match self.marked(path) {
            Some(t) => self.follow(t, family)?,
            None => None,
        };
        let t = match t {
            Some(t) => t,
            None => self
                .follow(Tail::empty(path), family)?
                .ok_or_else(|| std::io::Error::other("record shrank while counting"))?,
        };
        let said = self.said_near(path, family, t.end)?;
        Ok(Counted {
            end: t.end,
            seen: t.seen.max(t.end),
            lines: t.lines,
            witness: t.witness,
            said,
        })
    }

    /// `[end - SAID_WINDOW, end)` 里最后说的「此刻在干什么」（从那一截的第一个整行起）；这一家的记录不说 ⇒ 不读。
    fn said_near(
        &self,
        path: &Path,
        family: Option<Family>,
        end: u64,
    ) -> std::io::Result<Option<crate::agents::SessionActivity>> {
        use std::io::{Seek, SeekFrom};
        let Some(face) = family.map(|f| f.face).filter(|f| f.activity.is_some()) else {
            return Ok(None);
        };
        // 从中间起 ⇒ 往前多读一个字节：头一截（到它之后第一个换行为止）不算 —— 起点恰在行首时头一截就只是那个换行。
        let from = end.saturating_sub(SAID_WINDOW + 1);
        let mut file = Ro::open(path)?;
        file.seek(SeekFrom::Start(from))?;
        self.parsed_more(end - from);
        let mut lines = super::lines::Lines::new(std::io::BufReader::new(file), from).upto(end);
        if from > 0 {
            lines.next()?;
        }
        let mut said = None;
        while let Some(row) = lines.next()? {
            let text = String::from_utf8_lossy(row.body());
            let line = crate::agents::Line::whole(Some(&face), &text, row.at);
            if let Some(a) = said_by(Some(&face), &line) {
                said = Some(a);
            }
        }
        Ok(said)
    }

    /// `path` 尾段那张图（最后 `n` 个可计行从哪起）：留着那张图且没变 ⇒ 从图上切；有行起点表（数过行 · 图被挤掉留下的）⇒
    /// 从不晚于第 `总数 - n` 行的那个起点往后数（追加的照数，表不动）；都没有 ⇒ 从 0 数一遍行（不解析，也不留表）。
    pub(crate) fn tail(&self, path: &Path, n: usize) -> std::io::Result<super::lines::Tail> {
        use std::io::{Seek, SeekFrom};
        if let Some(map) = self.peek(path) {
            return Ok(map.tail(n));
        }
        let mut file = Ro::open(path)?;
        if let Some(t) = self.marked(path) {
            let len = file.metadata()?.len();
            let (holds, k) = if len < t.end {
                (false, 0)
            } else {
                witness_holds(&mut file, t.end, &t.witness)?
            };
            self.read.fetch_add(k, Ordering::Relaxed);
            if holds {
                let want = t.lines.saturating_sub(n.max(1) as u64);
                let i = (want / MARK_EVERY) as usize;
                let (at, line) = t
                    .marks
                    .get(i)
                    .map_or((t.end, t.lines), |&at| (at, i as u64 * MARK_EVERY));
                file.seek(SeekFrom::Start(at))?;
                self.read.fetch_add(len - at, Ordering::Relaxed);
                return tail_plan_from(std::io::BufReader::new(file), at, line, n);
            }
        }
        let len = file.metadata()?.len();
        self.read.fetch_add(len, Ordering::Relaxed);
        tail_plan_from(std::io::BufReader::new(file), 0, 0, n)
    }

    /// `path` 里第 `want` 个可计行（行号从 0 数；比一共几行多 ⇒ 按一共几行算）的前一行从哪开始：回（起点字节 · 那一行的行号），
    /// 按行号取正文从它往后数。`want` 是 0 ⇒ `(0, 0)`。
    pub(crate) fn seek_line(
        &self,
        path: &Path,
        family: Option<Family>,
        want: u64,
    ) -> std::io::Result<(u64, u64)> {
        // 图不留的那一份（一张就超字节上限 · 冷开只数过行、整份那一遍还在扫）：照尾巴里的行起点表跳，追加了只读追加的那一截 ——
        // 不为找一个起点重建整张图、也不等整份那一遍。
        if let Some(t) = self.marked(path) {
            if let Some(t) = self.follow(t, family)? {
                return Ok(t.seek(want));
            }
        }
        let map = self.get(path, family)?;
        let k = want.min(map.lines());
        Ok(match k.checked_sub(1) {
            Some(k) => (map.starts[k as usize], k),
            None => (0, 0),
        })
    }

    fn skeletons(&self) -> Option<&Skeletons> {
        self.home.as_ref()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 进程里留着 `path` 那一张没有（没变 · 变长了都算；正接着它扫的那一趟里也算）。
    fn held(&self, path: &Path) -> bool {
        let g = self.lock();
        g.slots.iter().any(|s| s.path == path)
            || g.flights.iter().any(|(p, f)| p == path && f.resumed)
    }

    /// 只看不扫：留着、且 `path` 此刻没变 ⇒ 那一张；否则 `None`。
    pub(crate) fn peek(&self, path: &Path) -> Option<Arc<ScanMap>> {
        let meta = Ro::metadata(path).ok()?;
        let stamp: Stamp = (meta.len(), meta.modified().ok());
        let mut g = self.lock();
        g.tick += 1;
        let tick = g.tick;
        let s = g
            .slots
            .iter_mut()
            .find(|s| s.path == path && s.stamp == stamp)?;
        s.used = tick;
        Some(s.map.clone())
    }

    /// `path` 从字节 `from`（行首）起的骨架索引行，逐行交给 `take`，它回 `false` 就停（那一行不算收下）。
    /// 回：停在的那一行的起点；没停 ⇒ 最后一个完整行之后（残尾不计）。
    ///
    /// - `from == 0`，或进程里留着这一份的图（没变 · 变长了都算）⇒ 照图切（[`Self::get`]：没变不读、变长了只读追加的那一截）。
    /// - 别的（界面冷开先要尾段那一截）⇒ 不为它扫整份、不留图：只读 `[from, 末尾)`，逐行那一步与扫描图同一处（[`index_row`]）。
    ///   同一份的整份扫描正在跑也不等它（几百 MB 的记录要几十秒，尾段那一截不该排在它后面）。
    pub(crate) fn index_rows(
        &self,
        path: &Path,
        family: Option<Family>,
        from: u64,
        mut take: impl FnMut(&IndexRow) -> bool,
    ) -> std::io::Result<u64> {
        if from == 0 || self.held(path) {
            let map = self.get(path, family)?;
            let start = map.index.partition_point(|r| r.o < from);
            for r in &map.index[start..] {
                if !take(r) {
                    return Ok(r.o);
                }
            }
            return Ok(map.end);
        }
        use std::io::{Seek, SeekFrom};
        let mut file = Ro::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(from))?;
        self.parsed_more(len.saturating_sub(from));
        let kind = family.map(|f| f.kind);
        let translate = family.map(|f| f.face.parse);
        let mut lines = super::lines::Lines::new(std::io::BufReader::new(file), from).upto(len);
        while let Some(row) = lines.next()? {
            let (start, read) = (row.at, row.whole.len() as u64);
            let body = row.body();
            let text = String::from_utf8_lossy(body);
            let line = line_of(family.as_ref(), &text, start);
            let beat = family.zip(line.value()).and_then(|(f, v)| f.face.beat(v));
            if let Some((r, _)) = index_row(kind, translate, &line, beat.as_ref(), body, read) {
                if !take(&r) {
                    return Ok(start);
                }
            }
        }
        Ok(lines.end())
    }

    /// `path` 那一份此刻的扫描图（同 [`Self::get`]）借给 `f` 用一下：用完就放，缓存里不为它添一张 —— 只留事实尾巴
    /// （[`Inner::leave_tail`]）。收下在跑的会话那一路（预读）用它：没人开界面，整张图不该常驻。
    /// 进程里本来留着这一份（界面问过）⇒ 用的就是那一张、照样留着；同一趟扫有界面在等 ⇒ 照界面的留。
    pub(crate) fn lend<T>(
        &self,
        path: &Path,
        family: Option<Family>,
        f: impl FnOnce(&ScanMap) -> T,
    ) -> std::io::Result<T> {
        let read_before = self.bytes_read();
        let map = self.fetch(path, family, false)?;
        let out = f(&map);
        drop(map);
        // 借完放掉的那一张（几十 MB）还给系统；还在落骨架的那条旁线程落完自己放、自己还（[`Self::store_later`]）。
        crate::platform::proc::return_freed_memory(self.bytes_read() - read_before);
        Ok(out)
    }

    /// `path` 那一份此刻的扫描图：没变 ⇒ 留着的那张；变长了 ⇒ 从留着的那张（或盘上的骨架）接着扫追加的那一截；
    /// 别的 ⇒ 现扫整份（同一份正在扫 ⇒ 等它）。界面问的走这里：扫出来的那张留着（之后几问共用）。
    /// `family` ＝ 这份记录归的那一家（调用方手里那一根上取的，[`Family`]）；说不出 ⇒ `None`，不问哪一家。
    pub fn get(&self, path: &Path, family: Option<Family>) -> std::io::Result<Arc<ScanMap>> {
        self.fetch(path, family, true)
    }

    /// [`Self::get`] · [`Self::lend`] 共用的那一趟：`keep` ⇒ 扫出来的那张留在缓存里；不留 ⇒ 只留事实尾巴。
    fn fetch(
        &self,
        path: &Path,
        family: Option<Family>,
        keep: bool,
    ) -> std::io::Result<Arc<ScanMap>> {
        let file = Ro::open(path)?;
        let meta = file.metadata()?;
        let stamp: Stamp = (meta.len(), meta.modified().ok());
        let (flight, base) = {
            let mut g = self.lock();
            g.tick += 1;
            let tick = g.tick;
            if let Some(s) = g
                .slots
                .iter_mut()
                .find(|s| s.path == path && s.stamp == stamp)
            {
                s.used = tick;
                return Ok(s.map.clone());
            }
            if let Some((_, f)) = g.flights.iter().find(|(p, _)| p == path) {
                let f = f.clone();
                // 在锁里记下：扫的那一趟收尾也在锁里看它，记了就不会漏。
                if keep {
                    f.keep.store(true, Ordering::Relaxed);
                }
                drop(g);
                return wait(&f);
            }
            // 留着的那张（文件变了）从缓存里摘下来交给这一趟：收尾时本来就换掉它；摘下来没人攥着 ⇒ 就地接着扫、不抄（[`Self::build`]）。
            // 扫的这一趟里它算「留着」（[`Flight::resumed`]）。
            let base = g
                .slots
                .iter()
                .position(|s| s.path == path)
                .map(|i| g.slots.remove(i).map);
            let f = Arc::new(Flight {
                resumed: base.is_some(),
                ..Flight::default()
            });
            // 本来留着这一份（变长了，接着它扫）⇒ 新的那张照样留。
            f.keep.store(keep || base.is_some(), Ordering::Relaxed);
            g.flights.push((path.to_path_buf(), f.clone()));
            (f, base)
        };
        if base.is_none() {
            self.settle_write(path);
        }
        let read_before = self.bytes_read();
        let scanned = self
            .build(path, family, file, &meta, base, keep)
            .map(|(map, mark)| {
                let map = Arc::new(map);
                if let Some(mark) = mark {
                    self.store_later(path, mark, map.clone());
                }
                map
            });
        {
            let mut g = self.lock();
            g.flights.retain(|(p, _)| p != path);
            g.slots.retain(|s| s.path != path);
            // 不留：只有预读借 · 一张就比字节上限大（留它就得把别的全挤掉，取法见 [`MAX_BYTES`]）⇒ 只留事实尾巴；超上限的那一份尾巴另带轮次那一格（[`Turns`]，说得出是哪一家的才带）。
            let keep = |m: &ScanMap| flight.keep.load(Ordering::Relaxed) && self.fits(m);
            if let Some(map) = scanned.as_ref().ok().filter(|m| !keep(m)) {
                g.leave_tail(path, map, family.is_some() && !self.fits(map));
            } else if let Ok(map) = &scanned {
                let tick = g.tick;
                g.tails.retain(|t| t.path != path);
                g.slots.push(Slot {
                    path: path.to_path_buf(),
                    stamp,
                    map: map.clone(),
                    used: tick,
                });
                self.evict(&mut g, path);
            }
        }
        // 一遍扫了一大份（这一趟进程里为扫描图读的，含同时在扫的别几份）⇒ 扫的时候放掉的那些还给系统，常驻不停在扫的高水位。
        // 借的那一趟等借完放了那张图再还（[`Self::lend`]）。
        if keep {
            crate::platform::proc::return_freed_memory(self.bytes_read() - read_before);
        }
        let shared = scanned.as_ref().map(Arc::clone).map_err(|e| e.to_string());
        *flight.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(shared);
        flight.cv.notify_all();
        scanned
    }

    /// 造这一张（大记录另回一份要落的「读到哪了」）：起点按先后挑 —— 进程里留着的那张（文件变长了）· 盘上的骨架（没变 ⇒ 不读；变长了 ⇒ 接着读）· 从 0。
    /// 接着读之前先核游标前那几个字节，对不上 ⇒ 从 0。照骨架原样出的（没变）不再落。
    fn build(
        &self,
        path: &Path,
        family: Option<Family>,
        mut file: RoFile,
        meta: &crate::platform::fs::Metadata,
        base: Option<Arc<ScanMap>>,
        keep: bool,
    ) -> std::io::Result<(ScanMap, Option<Mark>)> {
        use std::io::{Seek, SeekFrom};
        let len = meta.len();
        let mtime = super::skeleton::mtime_of(meta);
        let home = self.skeletons().filter(|s| s.wants(len));
        let mut stored = base.as_ref().map_or(0, |b| b.stored);
        // 只剩这一份 ⇒ 整张拿过来接着扫；别人还攥着（旁线程在落骨架 · 调用方还在用）⇒ 抄一份，攥着的那张不动。
        let mut from = base
            .filter(|b| len > b.seen)
            .map(|b| match Arc::try_unwrap(b) {
                Ok(map) => map.into_scan(),
                Err(b) => {
                    self.copied.fetch_add(b.rows(), Ordering::Relaxed);
                    b.resume()
                }
            });
        if from.is_none() {
            stored = 0;
            if let Some(k) = home.and_then(|h| h.load::<Skel>(path)) {
                match k.mark.look(len, mtime) {
                    Look::Same => {
                        let mut map = k.scan.done(len);
                        map.stored = map.end;
                        return Ok((map, None));
                    }
                    Look::Grown => {
                        stored = k.mark.cursor;
                        from = Some(k.scan);
                    }
                    Look::Changed => {}
                }
            }
        }
        let mut scan = Scan::default();
        if let Some(s) = from {
            let (holds, k) = witness_holds(&mut file, s.end, &s.rest.witness)?;
            self.read.fetch_add(k, Ordering::Relaxed);
            if holds {
                scan = s;
            } else {
                stored = 0;
            }
        }
        file.seek(SeekFrom::Start(scan.end))?;
        self.parsed_more(len.saturating_sub(scan.end));
        scan.feed(std::io::BufReader::new(file), len, family)?;
        let (mut map, copied) = scan.done_counting(len);
        self.copied.fetch_add(copied, Ordering::Relaxed);
        map.stored = stored;
        // 盘上那份照的是 `stored`：没落过 · 接着扫过了门槛 ⇒ 落一份新的（落了就记成照到此刻）；没过门槛 ⇒ 不重写几十 MB。
        // 不留的（借完就放 · 一张就超字节上限）读过的攒够落盘的最小门槛（`rewrite_after(0)`）就落：进程里不留这一张，下一问只能照骨架起步，
        // 不落就要再读一遍这一截；不攒 ⇒ 每问都整份重写，写的量跟着问的次数涨。
        let keep = keep && self.fits(&map);
        let due = home.filter(|h| {
            stored == 0
                || map.end >= stored + h.rewrite_after(stored)
                || (!keep && map.end >= stored + h.rewrite_after(0).max(1))
        });
        let mark = due.map(|_| Mark {
            len,
            mtime,
            cursor: map.end,
            witness: map.rest.witness.clone(),
        });
        if mark.is_some() {
            map.stored = map.end;
        }
        Ok((map, mark))
    }

    /// 落骨架放到一条旁线程上（几十 MB 的写不挡这一问的应答）。同一份上一次还没落完 ⇒ 这一次不落：缓存，晚一步只是下一次多读一截。
    fn store_later(&self, path: &Path, mark: Mark, map: Arc<ScanMap>) {
        let Some(home) = self.skeletons().cloned() else {
            return;
        };
        let mut w = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        w.retain(|(_, h)| !h.is_finished());
        if w.iter().any(|(p, _)| p == path) {
            return;
        }
        let p = path.to_path_buf();
        let h = std::thread::spawn(move || {
            home.store(
                &p,
                &SkelView {
                    mark,
                    scan: map.view(),
                },
            );
            // 借出去的那张（[`Self::lend`]）落完骨架就只剩这里攥着 ⇒ 放掉、还给系统。
            if let Some(map) = Arc::into_inner(map) {
                let bytes = map.bytes as u64;
                drop(map);
                crate::platform::proc::return_freed_memory(bytes);
            }
        });
        w.push((path.to_path_buf(), h));
    }

    /// 这一份的骨架还在旁线程上落 ⇒ 等它落完（借完没留的那张，下一问照骨架起步；没落完就去读 ⇒ 读到旧的或没有，整份重扫）。
    fn settle_write(&self, path: &Path) {
        let pending: Vec<_> = {
            let mut w = self.writes.lock().unwrap_or_else(|e| e.into_inner());
            let (mine, rest) = std::mem::take(&mut *w)
                .into_iter()
                .partition(|(p, _)| p == path);
            *w = rest;
            mine
        };
        for (p, h) in pending {
            if h.join().is_err() {
                tracing::debug!("skeleton write for {} panicked", p.display());
            }
        }
    }

    /// 这一张单独放得进字节上限没有（放不进的不进缓存，见 [`MAX_BYTES`]）。
    fn fits(&self, map: &ScanMap) -> bool {
        map.bytes <= self.max_bytes
    }

    /// 条数或字节超了 ⇒ 从最久没用的开始扔；刚放进来的 `kept` 那张不扔（它单独放得进字节上限，[`Self::fits`]）。
    fn evict(&self, g: &mut Inner, kept: &Path) {
        loop {
            let bytes: usize = g.slots.iter().map(|s| s.map.bytes).sum();
            if g.slots.len() <= self.max_entries && bytes <= self.max_bytes {
                return;
            }
            let Some(oldest) = g
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.path != kept)
                .min_by_key(|(_, s)| s.used)
                .map(|(i, _)| i)
            else {
                return;
            };
            let gone = g.slots.remove(oldest);
            g.leave_tail(&gone.path, &gone.map, false);
        }
    }

    /// `path` 此刻的轮次（`history-turns`）：图留着 · 正在扫 ⇒ 照图（[`Self::get`]）；超字节上限那一份留下的尾巴带着轮次那一格、
    /// 见证对得上 ⇒ 只接着读追加的那一截（[`Turns`]）；都不成 ⇒ 照图（照骨架起步或整份扫）。
    pub(crate) fn turns(&self, path: &Path, family: Option<Family>) -> std::io::Result<TurnsOf> {
        if let Some(t) = self.turns_tail(path) {
            if let Some(ts) = self.follow(t, family)?.and_then(|t| t.turns) {
                return Ok(TurnsOf::Tail(ts));
            }
        }
        Ok(TurnsOf::Map(self.get(path, family)?))
    }

    /// 图不留着、也没在扫的那一份留下的、带轮次那一格的尾巴。
    fn turns_tail(&self, path: &Path) -> Option<Tail> {
        let g = self.lock();
        let held =
            g.slots.iter().any(|s| s.path == path) || g.flights.iter().any(|(p, _)| p == path);
        (!held)
            .then(|| {
                g.tails
                    .iter()
                    .find(|t| t.path == path && t.turns.is_some())
                    .map(Tail::bare)
            })
            .flatten()
    }

    /// `path` 此刻的会话事实（上下文上限按这一次的上限表与中转标记定）：图留着 · 正在扫 ⇒ 照图（[`Self::get`]）；
    /// 图不在、事实尾巴在且见证对得上 ⇒ 只认事实地接着读追加的那一截；都不成 ⇒ 现扫整份（[`Self::get`]）。
    pub(crate) fn facts(
        &self,
        path: &Path,
        family: Option<Family>,
        limits: &ContextLimits,
        relay: Option<bool>,
    ) -> std::io::Result<SessionFacts> {
        let followed = match self.loose_tail(path) {
            Some(t) => self.follow(t, family)?,
            None => None,
        };
        let mut facts = match followed.and_then(|t| t.facts) {
            Some(f) => f,
            None => self.get(path, family)?.facts.clone(),
        };
        super::recognize::facts::settle_limit(&mut facts, limits, relay);
        Ok(facts)
    }

    /// 图不留着、也没在扫的那一份留下的、记着事实的尾巴（有图 ⇒ 照图，不走尾巴；只数过行的 ⇒ 不算）。
    fn loose_tail(&self, path: &Path) -> Option<Tail> {
        let g = self.lock();
        let held =
            g.slots.iter().any(|s| s.path == path) || g.flights.iter().any(|(p, _)| p == path);
        (!held)
            .then(|| {
                g.tails
                    .iter()
                    .find(|t| t.path == path && t.facts.is_some())
                    .map(Tail::bare)
            })
            .flatten()
    }

    /// 图不留着的那一份留下的尾巴（行起点表只跟行走，正在扫整份也照用）。
    fn marked(&self, path: &Path) -> Option<Tail> {
        let g = self.lock();
        (!g.slots.iter().any(|s| s.path == path))
            .then(|| g.tails.iter().find(|t| t.path == path).map(Tail::bare))
            .flatten()
    }

    /// 从尾巴的游标接着读到此刻的长度（数可计行、记行起点 ＋ 记着事实的只认事实地接着记），读完换下那一条、交回读完的那一份；
    /// 变短了 · 见证对不上 ⇒ `None`。
    fn follow(&self, t: Tail, family: Option<Family>) -> std::io::Result<Option<Tail>> {
        // 轮次那一格在一把锁里从留着的那条上摘下来交给这一趟（找尾巴的那几处交出来的都不带它 ⇒ 只此一份，就地接着认、不抄）：
        // 只摘读到同一处的那一格（同一游标 · 同一见证，中间被换上的新尾巴不摘）；说不出是哪一家的 ⇒ 认不了，不摘。
        let mut turns = None;
        if family.is_some() {
            let mut g = self.lock();
            if let Some(x) = g
                .tails
                .iter_mut()
                .find(|x| x.path == t.path && x.end == t.end && x.witness == t.witness)
            {
                turns = x.turns.take();
            }
        }
        let (path, end, witness) = (t.path.clone(), t.end, t.witness.clone());
        let out = self.follow_with(t, family, &mut turns);
        // 开始接着认之前就读坏了（打不开 · 取不到长度 · 读不了见证）⇒ 那一格原样还在 `turns` 里，放回留着的那条
        // （还在原处、还没被别的换上）。接着认到一半读坏了的那一格已被拿走、丢掉（下一问照图重来）。
        if out.is_err() {
            if let Some(back) = turns.take() {
                let mut g = self.lock();
                if let Some(x) = g.tails.iter_mut().find(|x| {
                    x.path == path && x.end == end && x.witness == witness && x.turns.is_none()
                }) {
                    x.turns = Some(back);
                }
            }
        }
        out
    }

    /// [`Self::follow`] 的本体：`turns` ＝ 摘下来的轮次那一格（这一趟接着认它，读完放进交回的那一份）。
    fn follow_with(
        &self,
        mut t: Tail,
        family: Option<Family>,
        turns: &mut Option<Arc<Turns>>,
    ) -> std::io::Result<Option<Tail>> {
        let mut file = Ro::open(&t.path)?;
        let kind = family.map(|f| f.kind);
        let len = file.metadata()?.len();
        if len < t.end {
            return Ok(None);
        }
        let (holds, k) = witness_holds(&mut file, t.end, &t.witness)?;
        self.read.fetch_add(k, Ordering::Relaxed);
        if !holds {
            return Ok(None);
        }
        self.read.fetch_add(len - t.end, Ordering::Relaxed);
        // 从这里起接着认：那一格拿到手里（读到一半读坏了就随它丢掉，见 [`Self::follow`]）。
        let mut turns = turns.take();
        let mut lines = super::lines::Lines::new(std::io::BufReader::new(file), t.end).upto(len);
        while let Some(row) = lines.next()? {
            slide(&mut t.witness, row.whole);
            if let (Some(ts), Some(f)) = (turns.as_mut(), family.as_ref()) {
                Arc::make_mut(ts).feed(f, &String::from_utf8_lossy(row.body()), row.at, t.lines);
            }
            // 可计行同扫描图那一口径（[`index_row`]：`counts` 那一判）。
            if super::lines::counts(row.body()) {
                if t.lines % MARK_EVERY == 0 {
                    t.marks.push(row.at);
                }
                t.lines += 1;
            }
            if let Some(facts) = t.facts.as_mut() {
                super::recognize::facts::note_line(facts, kind, row.body(), row.at);
            }
        }
        t.end = lines.end();
        t.seen = len;
        if let Some(ts) = turns.as_mut() {
            Arc::make_mut(ts).settle(t.end);
        }
        t.turns = turns;
        let mut g = self.lock();
        if !g.slots.iter().any(|s| s.path == t.path) {
            g.tick += 1;
            t.used = g.tick;
            g.keep_tail(t.clone());
        }
        Ok(Some(t))
    }
}

/// [`RecordScans::turns`] 的答案：整张图上的那一份，或超上限那一份事实尾巴带的轮次那一格。
pub(crate) enum TurnsOf {
    Map(Arc<ScanMap>),
    Tail(Arc<Turns>),
}

impl TurnsOf {
    /// 滤过主线外的轮次（还开着那一轮照收尾放在末尾）。
    pub(crate) fn turns(&self) -> &[TurnRow] {
        match self {
            TurnsOf::Map(m) => &m.turns,
            TurnsOf::Tail(t) => &t.shown,
        }
    }

    /// 最后一个完整行之后的字节位置。
    pub(crate) fn end(&self) -> u64 {
        match self {
            TurnsOf::Map(m) => m.end,
            TurnsOf::Tail(t) => t.end,
        }
    }
}

/// 等正在扫的那一份扫完（阻塞等它的结果，不是定时醒）。
fn wait(f: &Flight) -> std::io::Result<Arc<ScanMap>> {
    let mut done = f.done.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        match done.as_ref() {
            Some(Ok(m)) => return Ok(m.clone()),
            Some(Err(e)) => return Err(std::io::Error::other(e.clone())),
            None => done = f.cv.wait(done).unwrap_or_else(|e| e.into_inner()),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/observe/record_scan_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/observe/record_scan_resume_tests.rs"]
mod resume_tests;
