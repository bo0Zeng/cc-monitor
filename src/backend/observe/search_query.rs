//! issue #28：全文搜索（帧命令 `history-search`，宿主 `faces/sessions/record/read_face.rs`）与会话内查找的内核。
//!
//! backend 在会话所在那台的 CPU 上扫记录树与各家合成历史面的根（[`Trees`]）、做服务端搜索（避免拉
//! 整库回本地），输出**每命中会话一行** camelCase JSON（与 monitor `search::SessionHits`
//! 形状严格一致，可直接反序列化）：
//! `{agent,sessionId,projectPath,projectName,jsonlPath,title,updatedAt,moreHits,hits:[{uuid,who,before,matched,after,…}]}`
//!
//! 🔴 口径只有一个家：抽取 / 匹配 / snippet 的助手、口径常量、snippet 预算与预算顺序 —— 通用那一半住
//! `history/search_rules.rs`，记录文本那一半（正文 / 工具内容怎么抽 · 注入怎么剥）住适配层（经注册表 `agents::TextFace` 够）。
//! 本文件不再写一遍那几个：两份逐字相同的实现没有判据拦着就会漂开。守它的判据是
//! `tests/backend/history/search_rules_tests.rs::the_search_kou_jing_has_exactly_one_home`。
//! 一条记录是谁说的 · 何时 · 消息 id 只照适配层翻好的那一行（`agents::session_line_of`），
//! sid 只照那一家的文件命名（`RecordFace.sid`）；本模块不读记录的原文格名，只把已解析的那一条交适配层取正文 / 工具内容。
//!
//! 安全：路径严格限在走的那几棵下（各过 observe 唯一那道围栏 `common/fence.rs::Fence`，不在这里内联第二份）；
//! 只读铁律（cc-monitor 不写远端）成立——本模块只 read_dir / read。

use crate::common::append_read::{Blocks, Step, Tailed};
use crate::common::fence::Fence;
use crate::history::listing_scan::SessionScan;
use crate::history::search_rules::{self, SnippetBudget, SnippetVerdict, MAIN_CAP, TOOL_CAP};
use crate::platform::fs::Ro;
use crate::wire::SessionFaceExt as _;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// 🔴 口径常量**一个都不在这里**——它们就是口径本身，本文件再写一个同样的
// 字面量 = 又开了第二份。`MAIN_CAP` / `TOOL_CAP` / `SNIPPET_CTX` / `PER_SESSION_CAP` /
// `DEFAULT_LIMIT` 住 `history/search_rules.rs`。

/// 查询选项（帧面 `history-search` 的入参按类型收好以后交进来，`faces/sessions/history/search_face.rs`）。
pub struct SearchOpts {
    pub include_tools: bool,
    /// None=全部；Some("user")/Some("assistant")/Some("report")=只搜该类型。
    pub scope: Option<&'static str>,
    pub after_ms: i64,
    /// 全局返回 snippet 上限（没给的照样记进 `moreHits`）。
    pub limit: usize,
    /// 只比会话标题与第一句（不搜内容）：命中的会话照样一行，`hits` 空、`moreHits` 0。
    pub titles: bool,
}

impl SearchOpts {
    /// 请求里给的上限 ⇒ 夹进口径里那一档（`search_rules::clamp_limit`；没给 ⇒ 缺省那一个）。
    pub fn limit_of(given: Option<u64>) -> usize {
        given.map_or(search_rules::DEFAULT_LIMIT, |n| {
            search_rules::clamp_limit(usize::try_from(n).unwrap_or(usize::MAX))
        })
    }
}

// 一个命中会话的那一行 · 一条命中：线上形住 `cmd_wire::sessions::history::search`（手机核心合几台的结果按同一份解）。
pub(crate) use cmd_wire::sessions::history::search::{SearchHit, SessionHits};

/// 帧面那条（`history-search`）的入口：每命中会话一行交给 `push`，连同那份记录说这条会话的那两样
/// （判隐藏那一格要，[`crate::history::session_hidden::Own`]；不上线）。回「读不动、没搜到」的会话数（帧面那条把它交给界面说出来）。
pub fn search_into(
    agent_home: impl crate::agents::IntoHomes,
    query: &str,
    opts: &SearchOpts,
    push: &mut dyn FnMut(SessionHits, crate::history::session_hidden::Own) -> Result<(), String>,
) -> Result<usize, String> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    let unreadable = search_counting(agent_home, query, opts, push)?;
    if let Some(note) = unreadable_note(unreadable) {
        tracing::warn!("{note}");
    }
    Ok(unreadable)
}

/// 〔E 吞错普查点名〕扫完一趟，有几个会话文件**读不动**（权限 / IO 错 / 不是合法 UTF-8）、因此没搜到。
/// 原先读不动的那一份 `.ok()?` 折成「无命中」—— 从结果里**静默消失、不计数**。
/// 结果的行形状不动（界面那一半要改前端与协议，登记为买不到）；逐份在读的那一刻 `warn`，扫完再出一行总数。
pub(crate) fn unreadable_note(n: usize) -> Option<String> {
    (n > 0)
        .then(|| format!("全文搜索：{n} 个会话文件读不动，这一趟没搜到它们（逐份原因见上面几行）"))
}

/// [`search`] 的本体：回「读不动、没搜到」的会话数（判据直接看这个数，不看日志）。
/// 走进程级常驻索引（本机常驻后端 / 远端流后端同一条路）；只在内存、随进程死 ——。
pub(crate) fn search_counting(
    agent_home: impl crate::agents::IntoHomes,
    query: &str,
    opts: &SearchOpts,
    push: &mut dyn FnMut(SessionHits, crate::history::session_hidden::Own) -> Result<(), String>,
) -> Result<usize, String> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    let q = query.trim().to_lowercase();
    let Some(trees) = Trees::at(agent_home).filter(|t| !t.is_empty()) else {
        return Ok(0); // 一棵都没有 → 无输出（exit 0）
    };
    if q.is_empty() {
        return Ok(0);
    }
    // 锁只管取放：借出那一棵就放锁，读盘 · 逐份搜 · 交行都在锁外，同时来的会话内查找不排在这一问后面。
    // 那一棵已被前一问全文搜索借走 ⇒ 这一问等它还回再借（[`lend_when_back`]），不拿一棵空的整份冷读。
    let root = trees.key.clone();
    let borrowed = lend_when_back(resident(), &root);
    let mut held = Lent::of(borrowed, |back| hand_back(&mut resident(), &root, back));
    let index = &mut held.index;
    let live = crate::history::live_table::now(agent_home);
    let unreadable = index.search_in(&trees, &q, opts, &live, push)?;
    let r = index.last;
    // 〔perfC2〕这一问整份重读过一大批（含工具时常驻装不下的那几份）⇒ 读完放掉的那些空洞还给系统，常驻不停在这一问的高水位。
    crate::platform::proc::return_freed_memory(r.bytes);
    tracing::debug!(
        "history-search index: full={} appended={} reused={} bytes={}",
        r.full,
        r.appended,
        r.reused,
        r.bytes
    );
    Ok(unreadable)
}

/// 会话内查找走同一份常驻索引：这一份 (mtime, 长度) 没变不读、变长只读尾巴。
/// 回 `None` = 这一份不归索引管（不在走的那几棵下 / 读不动）⇒ 调用方退回现扫（[`scan_session_find`]，口径同一套）。
pub fn find_indexed(
    agent_home: impl crate::agents::IntoHomes,
    target: &Path,
    query: &str,
    include_tools: bool,
    scope: Option<&str>,
    page: FindPage,
    on_hit: impl FnMut(&FindHit) -> std::io::Result<()>,
) -> Option<std::io::Result<(u64, u64)>> {
    let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
    let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
    let include_tools = tools_in(scope, include_tools);
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(Ok((0, 0)));
    }
    let trees = Trees::at(agent_home)?;
    let path = trees.admit(target)?;
    // 只读这一份：在锁里读（短）。那一棵正借给一问全文搜索 ⇒ 不等它，交调用方现扫。
    let mut resident = resident();
    let index = resident.entry(trees.key.clone()).or_default();
    if index.lent {
        return None;
    }
    index.find(&path, &q, include_tools, scope, page, on_hit)
}

/// 全文搜索走的那几棵：这台的记录树（`<项目>/<会话>` 两层，一份记录归哪一家照它认，[`crate::agents::record_kind_of`]）
/// ＋ 注册表里各家合成历史面的根（布局由那一家定 ⇒ 往下不限层，里面的记录都归那一家）。
/// 每一棵各过自己那道围栏（observe 唯一那道，`common/fence.rs`）：读的文件解开链接之后仍须在那一棵下。
pub(crate) struct Trees {
    /// 常驻表上这几棵那一格的键：各家记录树的根（规范化过的那一形；不在 ⇒ 原样），逐行接起来。
    key: PathBuf,
    /// 住记录树的每一家在它家下那一棵（那一家 · 围栏）；不在的不算。
    trees: Vec<(&'static str, Fence)>,
    synth: Vec<(&'static str, Fence)>,
}

impl Trees {
    /// 这台：记录树 ＋ 根表上各家合成历史面的那几个根（各号 · 日期树与归档根，[`crate::agents::history_roots_among`]）。`agent_home` 里哪一家都不住记录树 ⇒ `None`。
    pub(crate) fn at(agent_home: impl crate::agents::IntoHomes) -> Option<Trees> {
        let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
        let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
        Self::among(
            agent_home,
            &crate::agents::history_roots_among(crate::agents::REGISTRY),
        )
    }

    /// [`Self::at`] 的本体，合成历史面的那几个根（`(那一家, 根)`）是参数；不在的根不算。
    pub(crate) fn among(
        agent_home: impl crate::agents::IntoHomes,
        synth: &[(&'static str, PathBuf)],
    ) -> Option<Trees> {
        let agent_home_v = crate::agents::IntoHomes::into_homes(agent_home);
        let agent_home: &[crate::agents::AgentHome] = &agent_home_v;
        let roots: Vec<(&'static str, PathBuf)> = agent_home
            .iter()
            .filter_map(|h| Some((h.kind, h.records_root()?)))
            .collect();
        if roots.is_empty() {
            return None;
        }
        let mut key = std::ffi::OsString::new();
        let mut trees = Vec::new();
        for (kind, root) in roots {
            let fence = root.is_dir().then(|| Fence::at(&root).ok()).flatten();
            if !key.is_empty() {
                key.push("\n");
            }
            key.push(
                fence
                    .as_ref()
                    .map_or(root.as_os_str(), |f| f.root().as_os_str()),
            );
            trees.extend(fence.map(|f| (kind, f)));
        }
        Some(Trees {
            key: PathBuf::from(key),
            trees,
            synth: synth
                .iter()
                .filter(|(_, r)| r.is_dir())
                .filter_map(|(kind, r)| Some((*kind, Fence::at(r).ok()?)))
                .collect(),
        })
    }

    fn is_empty(&self) -> bool {
        self.trees.is_empty() && self.synth.is_empty()
    }

    /// 这份记录过得了哪一棵的围栏 ⇒ 解开之后的路径；哪一棵都不在 ⇒ `None`。
    fn admit(&self, target: &Path) -> Option<PathBuf> {
        self.trees
            .iter()
            .chain(self.synth.iter())
            .find_map(|(_, f)| f.admit(target).ok())
    }

    /// 这几棵下的会话文件与它们归哪一家，按最近优先排。防 symlink 逃逸：解开之后仍须在那一棵下；解不开 / 越界 ⇒ 跳过这一份。
    fn files(&self) -> Vec<(PathBuf, i64, &'static str)> {
        let mut files: Vec<(PathBuf, i64, &'static str)> = Vec::new();
        for (kind, f) in &self.trees {
            for (p, m) in session_files(kind, f) {
                if f.admit(&p).is_ok() {
                    files.push((p, m, *kind));
                }
            }
        }
        for (kind, f) in &self.synth {
            let found = crate::platform::fs::walk(f.root())
                .into_iter()
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_type().is_file()
                        && crate::agents::is_session_file_among(
                            crate::agents::REGISTRY,
                            kind,
                            e.path(),
                        )
                        && f.admit(e.path()).is_ok()
                });
            for e in found {
                let p = e.into_path();
                let m = Ro::mtime_ms(&p);
                files.push((p, m, *kind));
            }
        }
        // 🔴 **snippet 预算按最近优先花**（`search_rules::sort_by_recency`，理由在它的文档注释里）：几棵并成一列再排。
        search_rules::sort_by_recency(&mut files, |(_, m, _)| *m);
        files
    }
}

/// 从常驻表借出 `root` 那一棵：表上留一格「借出去了」，借的人在锁外用；已借出 ⇒ `None`。
fn lend(table: &mut BTreeMap<PathBuf, SearchIndex>, root: &Path) -> Option<SearchIndex> {
    let slot = table.entry(root.to_path_buf()).or_default();
    (!slot.lent).then(|| {
        let away = SearchIndex {
            lent: true,
            ..SearchIndex::with_budget(slot.budget)
        };
        std::mem::replace(slot, away)
    })
}

/// 借出的那一棵还回表上；`None`（借的那一问半路 panic）⇒ 那一格丢掉，下一问重建，不带着半截状态答。
/// 还回 · 丢掉都叫醒等着借的那几问（[`lend_when_back`]）。
fn hand_back(table: &mut BTreeMap<PathBuf, SearchIndex>, root: &Path, back: Option<SearchIndex>) {
    match back {
        Some(index) => table.insert(root.to_path_buf(), index),
        None => table.remove(root),
    };
    LENT_BACK.notify_all();
}

/// 全文搜索借 `root` 那一棵（`table` 是入口拿着的那张表）：借出去了 ⇒ 等前一问还回（或半路 panic 丢掉那一格）再借。
/// 会话内查找不走这里、不等。
fn lend_when_back(
    mut table: std::sync::MutexGuard<'static, BTreeMap<PathBuf, SearchIndex>>,
    root: &Path,
) -> Option<SearchIndex> {
    loop {
        if let Some(index) = lend(&mut table, root) {
            return Some(index);
        }
        LEND_WAITING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        table = LENT_BACK.wait(table).unwrap_or_else(cleared);
        LEND_WAITING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// 还回 · 丢掉那一格时叫醒等着借的。
static LENT_BACK: std::sync::Condvar = std::sync::Condvar::new();

/// 此刻几问全文搜索在等借出的那一棵还回（判据看它认「在等」）。
static LEND_WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// 一问手里的那一棵：借来的落下时交给 `back`（正常 ⇒ 那一棵，panic 中 ⇒ `None`）；没借到的是一棵空的，用完就丢。
struct Lent<B: FnMut(Option<SearchIndex>)> {
    index: SearchIndex,
    back: Option<B>,
}

impl<B: FnMut(Option<SearchIndex>)> Lent<B> {
    fn of(borrowed: Option<SearchIndex>, back: B) -> Self {
        Self {
            back: borrowed.is_some().then_some(back),
            index: borrowed.unwrap_or_default(),
        }
    }
}

impl<B: FnMut(Option<SearchIndex>)> Drop for Lent<B> {
    fn drop(&mut self) {
        if let Some(back) = self.back.as_mut() {
            let index = std::mem::take(&mut self.index);
            back((!std::thread::panicking()).then_some(index));
        }
    }
}

/// 进程级常驻索引：规范化的 projects 根 → 那一棵的索引。第一问来时建、建好留着；没人问的那台不占这份内存、不为它读盘。
static RESIDENT: std::sync::Mutex<BTreeMap<PathBuf, SearchIndex>> =
    std::sync::Mutex::new(BTreeMap::new());

/// 〔第二问〕常驻索引最多留这么多字节的可搜文本（[`FileEntry::weight`] 的和）。按最近优先留、正文层优先（[`SearchIndex::retain`]）；
/// 留不下的那几份照样读、照样搜，只是不留（下一问再读）⇒ 答案与不设上界逐字相等，变的只是那几份的读盘。
/// 〔perfC2〕读数（680 MB 合成世界，`tests/shots/perf/backend/drive.mjs --only search`）：正文一共约 79 MB ⇒ 128 MB 整份装得下
/// （不含工具每问 0.2–0.4 s CPU，64 MB 时 0.5–0.8 s）；含工具的文本约 400 MB，128 / 256 都装不下、只差在常驻多少 ⇒
/// 不为它再往上调（它靠并行重读与正文层优先，不靠上界）。
pub(crate) const RESIDENT_MAX_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 128 << 20,
    over: cap_core::Over::IndexTrim,
};

/// 中毒（某一问 panic 在半路）⇒ 整张表丢掉重建，不带着半截状态答。
fn resident() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, SearchIndex>> {
    RESIDENT.lock().unwrap_or_else(cleared)
}

/// 中毒的那张表：整张清掉、解毒，接着用。
fn cleared(
    p: std::sync::PoisonError<std::sync::MutexGuard<'static, BTreeMap<PathBuf, SearchIndex>>>,
) -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, SearchIndex>> {
    let mut g = p.into_inner();
    g.clear();
    RESIDENT.clear_poison();
    g
}

/// 一棵 projects 下的会话文件（不排序：[`Trees::files`] 几棵并成一列后统一按最近优先排）。
fn session_files(kind: &str, fence: &Fence) -> Vec<(PathBuf, i64)> {
    crate::platform::fs::walk(fence.root())
        .max_depth(2)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type().is_file()
                && crate::agents::is_session_file_among(crate::agents::REGISTRY, kind, e.path())
        })
        .map(|e| {
            let p = e.into_path();
            let m = Ro::mtime_ms(&p);
            (p, m)
        })
        .collect()
}

/// 一棵 projects 的索引：每份会话文件一格，按 (mtime, 长度) 增量读。
pub(crate) struct SearchIndex {
    files: BTreeMap<PathBuf, FileEntry>,
    /// 上一问读盘的账（判据 J3 看它）。
    last: Refresh,
    /// 常驻上界（生产恒为 [`RESIDENT_MAX_BYTES`]；判据用小的量「留不下」那一格）。
    budget: usize,
    /// 表上这一格是空位：真那一棵正借给一问全文搜索（[`lend`]），还回来之前别处不用它。
    lent: bool,
}

impl Default for SearchIndex {
    fn default() -> Self {
        Self::with_budget(RESIDENT_MAX_BYTES.as_len())
    }
}

/// 一问里读盘的账：整份读几份 · 追加读几份 · 没读几份 · 一共读了多少字节。
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Refresh {
    pub(crate) full: usize,
    pub(crate) appended: usize,
    pub(crate) reused: usize,
    pub(crate) bytes: u64,
}

/// 一份会话文件在索引里的样子。`[0, read.consumed())` 是已读进 `done` 的完整行；其后没写完的那截在 `tail`（旧现扫也把它当一行看）。
struct FileEntry {
    /// 读到哪了（没变不读 · 变长只读尾巴那本账，与历史清单的缓存共用 [`Tailed`]）。
    read: Tailed,
    done: Facts,
    tail: Facts,
    /// 这份记录是哪一家的（`agents::record_kind_of`，跟着这份文件走）：会话级那几格 · 文本怎么抽照它问。
    kind: &'static str,
    /// 读不动（不是合法 UTF-8）：坏在完整行里 ⇒ 下次变了就整份重读；坏在残尾里 ⇒ 追加读会重看它。
    bad: Option<(BadAt, String)>,
    /// 记录里抽没抽工具文本。
    tools: bool,
    /// 这一格常驻的字节（估算：可搜文本 ＋ 每条记录的定长开销 ＋ 见证）；每次 [`FileEntry::take`] 之后重算。
    weight: usize,
    /// 其中正文层的字节（放掉工具层之后还剩的；没抽工具文本时 ＝ `weight`）。
    plain_weight: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BadAt {
    Done,
    Tail,
}

/// 一段完整行 / 残尾里抽出的会话事实：会话级那几格（与历史清单同一个扫描器 [`SessionScan`]：cwd 取第一个非空 · 标题取最后一个 ·
/// 首条人说的话取第一个 · 后台标记 · 分叉来源）＋ 可搜的记录。
#[derive(Default)]
struct Facts {
    session: SessionScan,
    records: Vec<Rec>,
    /// 这一段里算一行的行数（[`super::lines::counts`]；后一段的行号接着上一段的这个数往下数）。
    lines: u64,
}

/// 一条 user / assistant 记录。工具文本**按需**抽：第一次有 `include_tools` 的那一问才整份重读补上（它要把整块工具输入 / 输出串起来，贵）。
struct Rec {
    rt: RecordText,
    ts_ms: i64,
    uuid: String,
    /// 这一行在记录文件里的起点（字节）。
    offset: u64,
    /// 这一行的行号。
    line: u64,
    /// 这一条是你说的一句（一轮的开头；口径同大纲 `user_inputs::user_input_of`）。
    opens_turn: bool,
}

impl Rec {
    /// 这一条只因工具文本才进索引（没正文、不开一轮）：不搜工具时它不在。
    fn tools_only(r: &Rec) -> bool {
        r.rt.main.is_empty() && !r.opens_turn
    }
}

impl Facts {
    /// 逐行吸收一段文本（与旧现扫逐行那段同一套分支，只是不看查询）。`base` ＝ 这段文本在记录文件里的起点（字节），
    /// `first` ＝ 它第一行的行号。
    fn absorb(&mut self, kind: &str, text: &str, tools: bool, base: u64, first: u64) {
        let mut at = base;
        for raw in text.split_inclusive('\n') {
            let start = at;
            at += raw.len() as u64;
            let line = first + self.lines;
            if super::lines::counts(raw.as_bytes()) {
                self.lines += 1;
            }
            let text = raw.strip_suffix('\n').unwrap_or(raw);
            let text = text.strip_suffix('\r').unwrap_or(text);
            // 那一家不读的行不整行建树（[`crate::agents::Line::of`]）：它们不进索引，只吸收身份那几格。
            let Some(v) = crate::agents::Line::of(Some(kind), text, 0).into_value() else {
                continue;
            };
            let said = self.session.absorb_value(kind, &v);
            let Some(role) = said.role else {
                continue;
            };
            let opens_turn = super::recognize::user_inputs::user_input_of(kind, &v).is_some();
            let Some(rt) = record_text(kind, &v, role, tools).or_else(|| {
                opens_turn.then(|| RecordText {
                    is_assistant: false,
                    report: false,
                    main: String::new(),
                    tool: String::new(),
                    lands_in: None,
                })
            }) else {
                continue;
            };
            // 〔perfC〕既没有正文也没有工具文本、又不开一轮的（不搜工具时的工具调用 / 工具结果）永远命中不了、
            //   也不进轮次 ⇒ 不进常驻索引（搜与会话内查找的答案不变，常驻字节省下来留给更多会话）。
            if rt.main.is_empty() && rt.tool.is_empty() && !opens_turn {
                continue;
            }
            self.records.push(Rec {
                rt,
                ts_ms: said.at_ms.unwrap_or(0),
                uuid: said.id.unwrap_or_default(),
                offset: start,
                line,
                opens_turn,
            });
        }
    }

    /// `(正文层, 整格)` 的常驻字节：正文层 ＝ 放掉工具层（[`Facts::drop_tools`]）之后还剩的那些。
    fn weights(&self) -> (usize, usize) {
        let s = &self.session;
        let head = s.cwd().map_or(0, str::len) + s.title().map_or(0, str::len) + s.excerpt().len();
        let (mut plain, mut all) = (head, head);
        for r in &self.records {
            let rec = std::mem::size_of::<Rec>() + r.rt.main.len() + r.uuid.len();
            all += rec + r.rt.tool.len();
            if !Rec::tools_only(r) {
                plain += rec;
            }
        }
        (plain, all)
    }

    /// 放掉工具层：工具文本清空，只因工具文本才进来的记录（没正文、不开一轮）整条拿掉 ——
    /// 剩下的与不抽工具文本整份读出来的那一格一模一样（[`Facts::absorb`] 的进不进同一条线）。
    ///
    /// 剩下的那些**另抄一份**、按正文层的大小分配，再放掉原来那一整格（原地清掉会留着整份记录表的容量与一片片空洞）。
    fn drop_tools(&mut self) {
        let records: Vec<Rec> = self
            .records
            .iter()
            .filter(|r| !Rec::tools_only(r))
            .map(|r| Rec {
                rt: RecordText {
                    is_assistant: r.rt.is_assistant,
                    report: r.rt.report,
                    main: r.rt.main.clone(),
                    tool: String::new(),
                    lands_in: r.rt.lands_in.clone(),
                },
                ts_ms: r.ts_ms,
                uuid: r.uuid.clone(),
                offset: r.offset,
                line: r.line,
                opens_turn: r.opens_turn,
            })
            .collect();
        *self = Facts {
            lines: self.lines,
            session: self.session.clone(),
            records,
        };
    }

    /// 把**后面**那一段并进来：按段序合并与整份顺扫相等。
    fn extend(&mut self, later: Facts) {
        self.session = self.session.joined(&later.session);
        self.records.extend(later.records);
        self.lines += later.lines;
    }
}

impl FileEntry {
    /// 整份的会话级那几格（完整行那一段接上残尾那一段）。
    fn session(&self) -> SessionScan {
        self.done.session.joined(&self.tail.session)
    }

    fn empty(kind: &'static str, tools: bool) -> Self {
        Self {
            read: Tailed::default(),
            done: Facts::default(),
            tail: Facts::default(),
            kind,
            bad: None,
            tools,
            weight: 0,
            plain_weight: 0,
        }
    }

    /// 从 `consumed` 起按块读到尾、并进来：每块整行进 `done`，读到尾时没写完的那截整个换掉 `tail`。
    /// 块切在 `\n`（ASCII）之后 ⇒ 每块是不是合法 UTF-8 与整段同一个答案；某块不是 ⇒ 整格清空、记「坏在完整行里」，
    /// 后面的块只读不吸（读到尾，长度照记）。读出错 ⇒ `Err(原因)`（这一格调用方丢掉）。
    fn take<R: std::io::Read>(
        &mut self,
        mtime: Option<std::time::SystemTime>,
        blocks: &mut Blocks<R>,
    ) -> Result<(), String> {
        let base = self.read.consumed();
        self.bad = None;
        self.tail = Facts::default();
        let mut at = 0usize;
        while let Some(whole) = blocks.next().map_err(|e| e.to_string())? {
            if self.bad.is_none() {
                match std::str::from_utf8(&whole) {
                    Ok(s) => {
                        let mut seg = Facts::default();
                        seg.absorb(
                            self.kind,
                            s,
                            self.tools,
                            self.read.consumed(),
                            self.done.lines,
                        );
                        self.done.extend(seg);
                        self.read.took(&whole);
                    }
                    Err(e) => {
                        *self = Self::empty(self.kind, self.tools);
                        self.bad = Some((BadAt::Done, utf8_why(&e, at)));
                    }
                }
            }
            at += whole.len();
        }
        let rest = blocks.rest();
        self.read.saw((mtime, base + blocks.read()));
        if self.bad.is_none() {
            match std::str::from_utf8(&rest) {
                Ok(s) => self.tail.absorb(
                    self.kind,
                    s,
                    self.tools,
                    self.read.consumed(),
                    self.done.lines,
                ),
                Err(e) => self.bad = Some((BadAt::Tail, e.to_string())),
            }
        }
        let ((dp, da), (tp, ta)) = (self.done.weights(), self.tail.weights());
        self.weight = self.read.witness_len() + da + ta;
        self.plain_weight = self.read.witness_len() + dp + tp;
        Ok(())
    }

    /// 放掉工具层（〔perfC2〕常驻装不下时先放它）：之后这一格与不抽工具文本整份读出来的一样，
    /// 不含工具的问法照旧不读盘；含工具的那一问见它没抽过就整份重读（[`bring_up`]）。
    fn drop_tools(&mut self) {
        if self.tools {
            self.done.drop_tools();
            self.tail.drop_tools();
            self.tools = false;
            self.weight = self.plain_weight;
        }
    }
}

impl SearchIndex {
    pub(crate) fn with_budget(budget: usize) -> Self {
        Self {
            files: BTreeMap::new(),
            last: Refresh::default(),
            budget,
            lent: false,
        }
    }

    /// 常驻的字节（每格 [`FileEntry::weight`] 的和）。
    pub(crate) fn kept(&self) -> usize {
        self.files.values().map(|e| e.weight).sum()
    }

    /// 留得下就留（会话内查找那一臂；全局搜索那一臂按最近优先整趟重排）：整格装不下先放掉工具层再试。
    fn keep(&mut self, path: &Path, mut entry: FileEntry) {
        if self.kept() + entry.weight > self.budget {
            entry.drop_tools();
        }
        if self.kept() + entry.weight <= self.budget {
            self.files.insert(path.to_path_buf(), entry);
        }
    }

    /// 全局搜索那一臂（按最近优先逐份交来）：〔perfC2〕正文层优先 —— 这一份的正文装不下时，先从最旧的那一层起放掉
    /// 已留的工具层腾地方；工具层只用正文层剩下的地方、按最近优先连着留（有一份留不下，往后的工具层这一趟都不留）。
    /// ⇒ 问过一次含工具，不含工具的那一问照旧整份在内存里（工具层先被挤掉，正文层不会）。
    fn retain(&mut self, r: &mut Retained, path: PathBuf, mut e: FileEntry) {
        if e.tools && (r.tools_closed || r.kept + e.weight > self.budget) {
            e.drop_tools();
            r.tools_closed = true;
        }
        while r.kept + e.weight > self.budget {
            let Some(old) = r.tooled.pop() else {
                break;
            };
            if let Some(o) = self.files.get_mut(&old) {
                let before = o.weight;
                o.drop_tools();
                r.kept -= before - o.weight;
            }
        }
        if r.kept + e.weight <= self.budget {
            if e.tools {
                r.tooled.push(path.clone());
            }
            r.kept += e.weight;
            self.files.insert(path, e);
        } else {
            r.tools_closed = true;
        }
    }

    /// 一份会话里按文件序出命中：只看完整行（`done`，与 [`scan_session_find`] 同）、跳过没 uuid 的。`q` 已小写、已 trim。
    fn find(
        &mut self,
        path: &Path,
        q: &str,
        include_tools: bool,
        scope: Option<&str>,
        page: FindPage,
        mut on_hit: impl FnMut(&FindHit) -> std::io::Result<()>,
    ) -> Option<std::io::Result<(u64, u64)>> {
        self.last = Refresh::default();
        let prev = self.files.remove(path);
        let entry = bring_up(path, prev, include_tools, &mut self.last).ok()?;
        if entry.bad.is_some() {
            self.keep(path, entry);
            return None; // 读不动：现扫那一臂是 lossy 读，口径不许在这里变
        }
        let mut pager = FindPager::new(page);
        let mut result = Ok(());
        let mut turn: u64 = 0;
        // 会话内查找（主窗口与查看器的查找面板）也收 agent 回报（子 agent 交回 / 发来的话 · 另一个会话发来的话），种类 `report` 单列。
        for rec in entry.done.records.iter() {
            if rec.opens_turn {
                turn += 1;
            }
            if rec.uuid.is_empty() || !scope.is_none_or(|s| in_scope(s, &rec.rt)) {
                continue;
            }
            let Some((kind, hit)) = record_hit(&rec.rt, q, include_tools) else {
                continue;
            };
            if pager.take() && result.is_ok() {
                result = on_hit(&find_hit(
                    &rec.rt,
                    (&rec.uuid, rec.line),
                    who_of(entry.kind, kind),
                    hit,
                    q,
                    turn,
                    rec.ts_ms,
                ));
            }
        }
        let (count, total) = pager.finish();
        self.keep(path, entry);
        Some(result.map(|()| (count, total)))
    }

    /// 扫那几棵下的会话记录（[`Trees::files`]：各过各的围栏、并成一列按最近优先），每命中会话输出一行 JSON。`q` 已小写、已 trim。
    pub(crate) fn search_in(
        &mut self,
        trees: &Trees,
        q: &str,
        opts: &SearchOpts,
        live: &crate::history::live_table::LiveTable,
        push: &mut dyn FnMut(
            SessionHits,
            crate::history::session_hidden::Own,
        ) -> Result<(), String>,
    ) -> Result<usize, String> {
        let files = trees.files();

        // 这一趟 walk 没走到的（删了 / 改名）随旧表一起丢掉。
        let mut prev = std::mem::take(&mut self.files);
        self.last = Refresh::default();
        let mut budget = SnippetBudget::new(opts.limit);
        let mut unreadable = 0usize;
        // 按最近优先留到上界（`files` 已是这个序；正文层优先，见 [`SearchIndex::retain`]）；留不下的这一问照样搜，只是不留。
        let mut kept = Retained::default();
        let mut found: Vec<(SessionHits, crate::history::session_hidden::Own)> = Vec::new();
        // 命中的活会话住在哪（这一问至多列一次名单，一条活的都没命中就不列）。
        let housing = crate::host::Housing::here();
        // 〔perfC2〕一批批带到这一问：每批在几条线程上同时读（常驻装不下的那几份每问整份重读重解，这是大头），再按最近优先逐份搜。
        for batch in files.chunks(SEARCH_BATCH) {
            let work: Vec<(&'static str, PathBuf, Option<FileEntry>)> = batch
                .iter()
                .map(|(path, _, kind)| (*kind, path.clone(), prev.remove(path)))
                .collect();
            let tools = opts.include_tools;
            let brought = crate::common::par::par_in_order(work, |(kind, path, prev)| {
                let mut last = Refresh::default();
                let got = bring_up_as(kind, &path, prev, tools, &mut last);
                (got, last)
            });
            for ((path, updated_at, _), (got, last)) in batch.iter().zip(brought) {
                self.last.add(last);
                let (path, updated_at) = (path.clone(), *updated_at);
                // 读不动 ⇒ 说出来、记一笔（原先 `.ok()?` 折成「无命中」静默消失）。
                // 打不开 / 读不了 ⇒ 这一格丢掉；不是合法 UTF-8 ⇒ 这一格留着（没变就不再读），照样说、照样数。
                let (entry, bad) = match got {
                    Ok(e) => {
                        let bad = e.bad.as_ref().map(|(_, why)| why.clone());
                        (Some(e), bad)
                    }
                    Err(why) => (None, Some(why)),
                };
                let session = match (&entry, &bad) {
                    (Some(e), None) if opts.titles => session_title_row(&path, e, q, updated_at),
                    (Some(e), None) => session_hits_in(&path, e, q, opts, &mut budget, updated_at),
                    _ => None,
                };
                let own = entry
                    .as_ref()
                    .map(|e| e.session().own())
                    .unwrap_or_default();
                if let Some(e) = entry {
                    self.retain(&mut kept, path.clone(), e);
                }
                if let Some(e) = bad {
                    unreadable += 1;
                    tracing::warn!("全文搜索：读不动 {}（{e}），这一份没搜", path.display());
                    continue;
                }
                if let Some(mut session) = session {
                    // 能不能恢复由这台判（活不活看这台的 pidfile），与历史清单的行同一个函数。
                    let life = live.life_of(&session.session_id);
                    session.face = crate::wire::SessionFace::listed(
                        &life,
                        housing.live(&session.session_id, &life).as_ref(),
                    );
                    session.is_bg = own.bg;
                    session.can =
                        crate::history::listing::can_of(Some(&session.agent), &life, own.bg);
                    found.push((session, own));
                }
            }
        }
        for (session, own) in found {
            push(session, own)?;
        }
        Ok(unreadable)
    }
}

/// 这一份带到这一问：(mtime, 长度) 没变不读 · 变长且见证对得上只读尾巴 · 其余整份重读（[`Tailed::step`]）。打不开 / 读不了 ⇒ `Err(原因)`。
/// 读盘的账记进 `last`（不碰索引本身 ⇒ 几份可以在几条线程上同时带，见 [`SearchIndex::search`]）。
/// 这一份归哪一家照它落在哪棵树下认（[`crate::agents::record_kind_of`]）；认不出是哪一家的 ⇒ `Err`（文本怎么抽没有那一家可问，不进索引）。
fn bring_up(
    path: &Path,
    prev: Option<FileEntry>,
    tools: bool,
    last: &mut Refresh,
) -> Result<FileEntry, String> {
    let kind = crate::agents::record_kind_of(path)
        .ok_or_else(|| copy_core::copy_text("rsAgents.family.unknown", &[]))?;
    bring_up_as(kind, path, prev, tools, last)
}

/// [`bring_up`] 的本体，这一份归哪一家（`kind`）由调用方给（走到它的那一棵知道）。
fn bring_up_as(
    kind: &'static str,
    path: &Path,
    prev: Option<FileEntry>,
    tools: bool,
    last: &mut Refresh,
) -> Result<FileEntry, String> {
    // 这一问要工具文本而这一格没抽过 ⇒ 整份重读。
    let prev = prev.filter(|e| e.tools || !tools);
    // 坏在完整行里 ⇒ 不追加读（整份重读）；坏在残尾里 ⇒ 追加读会重看它。
    let may_append = prev
        .as_ref()
        .is_some_and(|e| e.bad.as_ref().is_none_or(|(at, _)| *at == BadAt::Tail));
    let (step, seen) = Tailed::step(
        prev.as_ref().map(|e| &e.read),
        path,
        may_append,
        &mut last.bytes,
    )?;
    // 「没变」与「只读尾巴」只在有上一次那本账时出（[`Tailed::step`]）；没有那本账 ⇒ 一律整份读。
    match (step, prev) {
        (Step::Same, Some(e)) => {
            last.reused += 1;
            Ok(e)
        }
        (Step::Appended(mut new), Some(mut e)) => {
            last.appended += 1;
            let got = e.take(seen.0, &mut new);
            last.bytes += new.read();
            got.map(|()| e)
        }
        (Step::Same | Step::Appended(_), None) | (Step::Whole, _) => {
            let mut blocks = Blocks::open(path)?;
            last.full += 1;
            let mut e = FileEntry::empty(kind, tools);
            let got = e.take(seen.0, &mut blocks);
            last.bytes += blocks.read();
            got.map(|()| e)
        }
    }
}

/// 一段里某块不是合法 UTF-8 的那一句：位置按这一趟读到的整段算（块从段里第 `at` 字节起），与整段一次判的同一句。
fn utf8_why(e: &std::str::Utf8Error, at: usize) -> String {
    let from = at + e.valid_up_to();
    match e.error_len() {
        Some(n) => format!("invalid utf-8 sequence of {n} bytes from index {from}"),
        None => format!("incomplete utf-8 byte sequence from index {from}"),
    }
}

/// 全局搜索这一趟留下来的账（[`SearchIndex::retain`]）。
#[derive(Default)]
struct Retained {
    kept: usize,
    /// 留着工具层的那几份，按最近优先（放的时候从尾巴放）。
    tooled: Vec<PathBuf>,
    /// 有一份的工具层 / 正文层留不下了 ⇒ 往后的工具层这一趟都不留。
    tools_closed: bool,
}

impl Refresh {
    fn add(&mut self, o: Refresh) {
        self.full += o.full;
        self.appended += o.appended;
        self.reused += o.reused;
        self.bytes += o.bytes;
    }
}

/// 全局搜索一次交给几条线程同时带的份数（[`SearchIndex::search`]）：常驻装不下的那几份每问整份重读重解，
/// 一批批地并行带、再按最近优先逐份搜 —— 批小，同时在手里的整格（含工具文本）就少。
const SEARCH_BATCH: usize = 32;

/// 一个会话（索引里那一格）的命中 JSON（无命中 → None）。`budget` 跨会话累计已构造
/// snippet 数，达到 `opts.limit` 后只计数不再构造 snippet（贵活封顶）——
/// 🔴 判定在 `search_rules::SnippetBudget`（只此一份），且它**分得清**
/// 「全局预算用完」（`hitsTruncated`）与「单会话满 `PER_SESSION_CAP` 条」。
/// `updated_at` 由调用方传入（排序时已 stat 过一次，别再 stat 第二次）。
fn session_hits_in(
    path: &Path,
    entry: &FileEntry,
    q_lc: &str,
    opts: &SearchOpts,
    budget: &mut SnippetBudget,
    updated_at: i64,
) -> Option<SessionHits> {
    let session_id = sid_in(entry, path)?;

    let mut hits: Vec<SearchHit> = Vec::new();
    let mut hit_count: u32 = 0;
    // 本会话有命中因**全局预算用完**而拿不到 snippet（≠ 单会话超 PER_SESSION_CAP）。
    let mut session_starved = false;
    for rec in entry.done.records.iter().chain(entry.tail.records.iter()) {
        // scope 过滤：想要 user 却是 assistant（或反之）→ 跳过。
        if let Some(s) = opts.scope {
            if !in_scope(s, &rec.rt) {
                continue;
            }
        }
        // 时间过滤。
        if opts.after_ms > 0 && rec.ts_ms < opts.after_ms {
            continue;
        }
        let Some((hkind, text)) = record_hit(&rec.rt, q_lc, opts.include_tools) else {
            continue;
        };
        hit_count += 1;
        match budget.take(hits.len()) {
            SnippetVerdict::Give => {
                let (before, matched, after) = search_rules::make_snippet(text, q_lc);
                hits.push(SearchHit {
                    uuid: rec.uuid.clone(),
                    who: who_of(entry.kind, hkind),
                    before,
                    matched,
                    after,
                    // 落点同会话内查找（[`find_hit`]）：收在某次工具调用那一块里 ⇒ 带那次调用的 id。
                    tool: rec.rt.lands_in.clone(),
                    offset: rec.offset,
                    line: rec.line,
                });
            }
            SnippetVerdict::BudgetExhausted => session_starved = true,
            SnippetVerdict::SessionCapped => {}
        }
    }

    if hit_count == 0 {
        return None;
    }
    Some(session_row(
        path,
        entry,
        session_id,
        updated_at,
        hit_count - hits.len() as u32,
        hits,
        session_starved,
    ))
}

/// 这份记录的 sid：照它归的那一家（索引格建起来时就定了）的文件命名（[`crate::agents::RecordFace::sid`]）。
fn sid_in(entry: &FileEntry, path: &Path) -> Option<String> {
    crate::agents::record_face(entry.kind).and_then(|r| (r.sid)(path))
}

/// 只比标题与第一句（帧面的 `titles`）：标题 ／ 第一句里有这几个字 ⇒ 一行（`hits` 空、`moreHits` 0）。
fn session_title_row(
    path: &Path,
    entry: &FileEntry,
    q_lc: &str,
    updated_at: i64,
) -> Option<SessionHits> {
    let session_id = sid_in(entry, path)?;
    let s = entry.session();
    let (title, excerpt) = (s.title(), s.excerpt());
    let found = title.is_some_and(|t| t.to_lowercase().contains(q_lc))
        || excerpt.to_lowercase().contains(q_lc);
    found.then(|| session_row(path, entry, session_id, updated_at, 0, Vec::new(), false))
}

/// 一个会话的那一行（命中那几格由调用方给）。
fn session_row(
    path: &Path,
    entry: &FileEntry,
    session_id: String,
    updated_at: i64,
    more_hits: u32,
    hits: Vec<SearchHit>,
    session_starved: bool,
) -> SessionHits {
    let s = entry.session();
    let project_path = s.cwd().unwrap_or_default().to_string();
    // 项目名只这一种切法（与历史清单 · 会话事实同一个函数）：Windows 目录在 Linux 上的后端也切得开。
    let project_name = plain_path_core::last_segment(&project_path)
        .unwrap_or(&project_path)
        .to_string();
    let title = label_of(entry);
    // 哪一家跟着这份记录走（索引格建起来时照它落在哪棵树下认的）。
    let agent = entry.kind.to_string();
    SessionHits {
        // 活不活 · 分身 · 能做什么由扫的那一层按这台的 pidfile 补（[`SearchIndex::search`]）；这里先按「已结束、不是分身」占位。
        can: crate::history::listing::can_of(
            Some(entry.kind),
            &crate::wire::WireLife::Ended { by: None },
            false,
        ),
        face: crate::wire::SessionFace::of(crate::wire::Life::Ended),
        agent: agent.into(),
        session_id,
        project_path,
        project_name,
        jsonl_path: path.to_string_lossy().into_owned(),
        title,
        updated_at,
        hits,
        more_hits,
        hits_truncated: session_starved,
        is_bg: false,
    }
}

/// 一个会话的显示标题（标题 / 首条 user 摘要 / 「没有说过话」之一）。全文搜索只扫记录 ⇒ 没有注解那一档（改过的名在界面并清单时盖上）。
fn label_of(entry: &FileEntry) -> String {
    let s = entry.session();
    search_rules::session_label(&search_rules::LabelFacts {
        title: s.title().map(str::to_string),
        first: s.excerpt().to_string(),
        ..Default::default()
    })
    .0
}

/// 一条 user / assistant 记录拿去搜的两段文本（从 `session_hits_in` 里拆出来）。
pub(crate) struct RecordText {
    pub(crate) is_assistant: bool,
    /// user 那侧的这一条是 agent 回报（同一会话里子 agent 交回 / 发来的话 · 另一个会话发来的话），不是人说的。
    pub(crate) report: bool,
    /// 正文：assistant 是文本块；user 那侧只有人说的话（`agents::human_speech`）。按 `MAIN_CAP` 截断。
    pub(crate) main: String,
    /// 工具内容（tool_use 入参 / tool_result 输出 / thinking），按 `TOOL_CAP` 截断；不搜工具时空串。
    pub(crate) tool: String,
    /// 这一条在流里收在哪次工具调用的那一块里（调用 id，[`crate::agents::Lands::InTool`]）；落在自己那张卡上 ⇒ `None`。
    pub(crate) lands_in: Option<String>,
}

/// 一条已解析的记录（`role` ＝ 适配层翻好的那一行说它是人那一侧的 / 回话）→ 拿去搜的文本；流里不画它 ⇒ `None`。
///
/// 🔴 **全局搜索（`history-search`）与会话内查找（`history-find`）的口径只有这一个住址**；
/// 抽取 / 「谁说的」住适配层（经注册表 `agents::main_text` · `tool_text` · `human_speech`），截断住 `history/search_rules.rs`。
pub(crate) fn record_text(
    kind: &str,
    v: &Value,
    role: crate::agents::LineRole,
    include_tools: bool,
) -> Option<RecordText> {
    let is_assistant = role == crate::agents::LineRole::Replied;
    // 查找 · 搜索的单位就是流里画的那几张卡：流里不画的不搜，收在某次调用那一块里的记下那次调用。
    let lands_in = match crate::agents::lands_of(kind, v) {
        crate::agents::Lands::Nowhere => return None,
        crate::agents::Lands::InTool(id) => Some(id),
        crate::agents::Lands::Own => None,
    };
    // user 那侧：人说的话是 user 命中；agent 回报（子 agent 交回 / 发来的话 · 另一个会话发来的话）单列一种（`report`）；
    //   后台通知 · 系统注入都不搜。谁说的由适配层判（`agents::user_text_of` 的 `speaker`）。
    let (raw_main, report) = if is_assistant {
        (crate::agents::main_text(kind, v), false)
    } else {
        match crate::agents::human_speech(kind, v) {
            Some(said) => (said, false),
            None => match crate::agents::user_text_of(kind, v).and_then(report_text) {
                Some(said) => (said, true),
                None => (String::new(), false),
            },
        }
    };
    let main = search_rules::truncate_plain(&raw_main, MAIN_CAP);
    let tool = if include_tools {
        search_rules::truncate_plain(&crate::agents::tool_text(kind, v, is_assistant), TOOL_CAP)
    } else {
        String::new()
    };
    Some(RecordText {
        is_assistant,
        report,
        main,
        tool,
        lands_in,
    })
}

/// 这一条来话是 agent 回报（搜索里单列的那一种）⇒ 搜它的正文（框里那一段，适配层给的 `Heard::body`；没有就原文）。
fn report_text(h: crate::agents::record::Heard) -> Option<String> {
    match h.who.speaker {
        crate::agents::Speaker::AgentMessage { .. }
        | crate::agents::Speaker::PeerSession { .. } => Some(h.body.unwrap_or(h.who.text)),
        _ => None,
    }
}

/// 会话内查找在这个范围里搜不搜工具内容：只搜人说的 ⇒ 不搜（人说的话没有工具输出），别的照调用方。
fn tools_in(scope: Option<&str>, include_tools: bool) -> bool {
    include_tools && scope != Some("user")
}

/// `scope` 留不留这一条：`user` 人说的 · `assistant` 那一家说的 · `report` agent 回报。
pub(crate) fn in_scope(scope: &str, rt: &RecordText) -> bool {
    match scope {
        "user" => !rt.is_assistant && !rt.report,
        "assistant" => rt.is_assistant,
        "report" => rt.report,
        _ => true,
    }
}

/// 命中判定：先看正文、再看工具内容（大小写不敏感子串）。命中 ⇒ `(种类, 命中的那段文本)`，
/// 种类是 `"user"` / `"assistant"` / `"report"` / `"tool"`（谁说的那个词照它与这条会话是哪一家写，[`who_of`]）。`q_lc` 已小写、已 trim。
/// 工具内容只在 `include_tools` 时看（索引里的那一格可能抽过工具文本，不看时当它是空串）。
pub(crate) fn record_hit<'a>(
    rt: &'a RecordText,
    q_lc: &str,
    include_tools: bool,
) -> Option<(&'static str, &'a str)> {
    if search_rules::contains_lc(&rt.main, q_lc) {
        let kind = if rt.is_assistant {
            "assistant"
        } else if rt.report {
            "report"
        } else {
            "user"
        };
        return Some((kind, &rt.main));
    }
    if include_tools && !rt.tool.is_empty() && search_rules::contains_lc(&rt.tool, q_lc) {
        return Some(("tool", &rt.tool));
    }
    None
}

/// 会话内查找一次最多列多少条（缺省）。尾行照报**全量**命中数。
pub const FIND_DEFAULT_LIMIT: usize = 500;
/// 会话内查找的上限封顶（调用方要得再多也只列这么多）。
pub const FIND_MAX_LIMIT: usize = 2000;

/// 会话内查找要哪一页：跳过前 `skip` 条命中，再列至多 `limit` 条（滚到底续下一页时 `skip` ＝ 已拿到的条数）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindPage {
    pub skip: usize,
    pub limit: usize,
}

/// 一页的账：每条命中都记进全量数，只有落在这一页里的才交出去。
struct FindPager {
    page: FindPage,
    count: u64,
    total: u64,
}

impl FindPager {
    fn new(page: FindPage) -> Self {
        Self {
            page,
            count: 0,
            total: 0,
        }
    }

    /// 又一条命中：落在这一页里 ⇒ `true`（调用方把它交出去）。
    fn take(&mut self) -> bool {
        self.total += 1;
        let inside =
            self.total as usize > self.page.skip && (self.count as usize) < self.page.limit;
        if inside {
            self.count += 1;
        }
        inside
    }

    fn finish(self) -> (u64, u64) {
        (self.count, self.total)
    }
}

/// 一条命中的成品：片段三段 ＋ 第几轮（你说的第几句之后；第一句之前 ＝ 0）＋ 那条记录的时刻（毫秒，读不出 ＝ 0）
/// （按看的那一台的钟写好的时刻在出口那一下写进头一行 `meta`，[`with_hit_text`]）。
/// 收在某次工具调用那一块里的（[`RecordText::lands_in`]）再带 `tool`（调用 id）：界面按它落到那一块上。
fn find_hit(
    rt: &RecordText,
    (uuid, line): (&str, u64),
    who: String,
    hit: &str,
    q: &str,
    turn: u64,
    ts_ms: i64,
) -> FindHit {
    let (before, matched, after) = search_rules::make_snippet(hit, q);
    FindHit {
        uuid: uuid.to_string(),
        line,
        who,
        before,
        matched,
        after,
        turn,
        ts_ms,
        meta: String::new(),
        tool: rt.lands_in.clone(),
    }
}

/// 会话内查找的一条命中（`history-find` 的 `hits[]`）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct FindHit {
    /// 命中的那条记录的 uuid（界面按它找卡）。
    pub uuid: String,
    /// 它的行号（与实时行的 `seq` 同一个空间；界面按它物化那一段）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) line: u64,
    /// 谁说的那个词（[`who_of`]：照这条会话是哪一家 · 命中落在哪一侧）：写 `meta` 头上那一格用，不上线（界面只照 `meta` 摆）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub who: String,
    /// 片段三段（同全局搜索的 `Hit`）。
    pub(crate) before: String,
    pub(crate) matched: String,
    pub(crate) after: String,
    /// 第几轮（这条之前含它人说过几句；第一句之前 ＝ 0）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) turn: u64,
    /// 那条记录的时刻（毫秒；读不出 ＝ 0）：后端写 `meta` 里那一格时刻用，不上线。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub(crate) ts_ms: i64,
    /// 命中行头一行（谁 · 第几轮 · 时刻，按问的范围写好）：出口那一下添（[`with_hit_text`]），界面照抄。
    pub(crate) meta: String,
    /// 它收在哪次工具调用的那一块里（调用 id；工具结果流里不自己成卡）；落在自己那张卡上 ⇒ 缺。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) tool: Option<String>,
}

/// 命中种类（`user` · `assistant` · `tool` · `report`）⇒ 谁说的那个词：全文搜索的 `who`、会话内查找 `meta` 头上那一格同这一判。
/// agent 那一侧（`assistant`）写这条会话那一家（`agent`，注册表里的 kind）说话一方的短名，只经 [`crate::agents::speaker_said_among`]
/// （没有起会话面 · 认不出 ⇒ 那一家对人的叫法或照实那一句，不露 kind）。
pub fn who_of(agent: &str, kind: &str) -> String {
    who_of_among(crate::agents::REGISTRY, agent, kind)
}

/// [`who_of`] 照一份注册表判（判据喂替身家）。
pub(crate) fn who_of_among(registry: &[crate::agents::Adapter], agent: &str, kind: &str) -> String {
    use copy_core::copy_text;
    match kind {
        "user" => copy_text("machineForm.field.user", &[]),
        "tool" => copy_text("sessionFind.who.tool", &[]),
        "report" => copy_text("sessionFind.who.report", &[]),
        _ => crate::agents::speaker_said_among(registry, agent),
    }
}

/// 出口那一下：一条命中添上头一行 `meta`（谁 · 第几轮 · 时刻：时刻照 `ts_ms` 按看的那一台的时区写，[`crate::common::time::hit_text`]；第一句之前的不写轮；`user_only` ＝ 范围「用户」，整张都是用户的 ⇒ 不写谁）。界面照抄。
pub fn with_hit_text(hit: &FindHit, tz: &crate::common::time::Tz, user_only: bool) -> FindHit {
    use copy_core::copy_text;
    let time = crate::common::time::hit_text(hit.ts_ms, tz);
    let n = hit.turn.to_string();
    let meta = if user_only {
        if hit.turn > 0 && !time.is_empty() {
            copy_text("sessionFind.hit.metaNoWho", &[("n", &n), ("time", &time)])
        } else {
            time
        }
    } else {
        let who = hit.who.clone();
        match (hit.turn > 0, time.is_empty()) {
            (true, false) => copy_text(
                "sessionFind.hit.meta",
                &[("who", &who), ("n", &n), ("time", &time)],
            ),
            (true, true) => copy_text("sessionFind.hit.metaNoTime", &[("who", &who), ("n", &n)]),
            (false, false) => copy_text(
                "sessionFind.hit.metaNoTurn",
                &[("who", &who), ("time", &time)],
            ),
            (false, true) => who,
        }
    };
    FindHit {
        meta,
        ..hit.clone()
    }
}

/// 会话内查找的现扫：**逐条命中交给 `on_hit`**（按文件序、只交 `page` 那一页），回 `(count, total)`
/// （`total` = 全量命中数）。帧面 `history-find`（`read_face.rs`）不归常驻索引管时跑它，把命中装成成品 `{total, hits}`。
/// 第几轮：每遇到你说的一句（口径同大纲 `user_inputs::user_input_of`）加一，与常驻索引那一臂同一个数法。
/// `on_hit` 回错 ⇒ 扫描当场停、错原样上抛（帧面那一臂靠它在整份超上限时停下）。
pub fn scan_session_find<R: std::io::BufRead>(
    agent: &str,
    r: R,
    query: &str,
    include_tools: bool,
    scope: Option<&str>,
    page: FindPage,
    mut on_hit: impl FnMut(&FindHit) -> std::io::Result<()>,
) -> std::io::Result<(u64, u64)> {
    let include_tools = tools_in(scope, include_tools);
    let q = query.trim().to_lowercase();
    let mut pager = FindPager::new(page);
    let mut turn: u64 = 0;
    let mut lines = super::lines::Lines::new(r, 0);
    let mut counted: u64 = 0;
    while !q.is_empty() {
        let Some(row) = lines.next()? else {
            break;
        };
        let line = counted;
        if super::lines::counts(row.body()) {
            counted += 1;
        }
        let text = String::from_utf8_lossy(row.body());
        let Some(v) = crate::agents::Line::of(Some(agent), &text, 0).into_value() else {
            continue;
        };
        // 是谁说的 · 何时 · 消息 id 都照适配层翻好的那一行（不在这里读原文的格）。
        let said = crate::agents::session_line_of(agent, &v);
        let Some(role) = said.role else {
            continue;
        };
        if super::recognize::user_inputs::user_input_of(agent, &v).is_some() {
            turn += 1;
        }
        let Some(uuid) = said.id.as_deref() else {
            continue;
        };
        let Some(rt) = record_text(agent, &v, role, include_tools) else {
            continue;
        };
        if !scope.is_none_or(|s| in_scope(s, &rt)) {
            continue;
        }
        let Some((kind, hit)) = record_hit(&rt, &q, include_tools) else {
            continue;
        };
        if pager.take() {
            let ts_ms = said.at_ms.unwrap_or(0);
            on_hit(&find_hit(
                &rt,
                (uuid, line),
                who_of(agent, kind),
                hit,
                &q,
                turn,
                ts_ms,
            ))?;
        }
    }
    Ok(pager.finish())
}

// === 文本抽取 / snippet / 截断：**一份都不在这里** ===
//
// 🔴 那几个助手（`extract_text_blocks` · `extract_tool_text` · `stringify_json` ·
// `user_text` · `make_snippet` · `find_ci` · `tail_chars` · `truncate_plain`；截断 · 压空白本身住 `copy-core`）
// 与它们的单元测试只有一个家：通用的住 `search_rules.rs`，Claude 记录文本那三个住 `agents/claudecode/text.rs`
// —— **同一份**。别在这里「顺手再写一个小的」：那就是收口前的形状（两份、逐字同、零判据）。

// 判据用的几样（照选项词造选项 · 逐行写进缓冲 · 会话内查找的夹具）住测试树：本包的几份判据与上层判据经 `test-support` 共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/observe/search_query_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../tests/backend/observe/search_query_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/observe/search_query_find_tests.rs"]
mod find_tests;

// J1：应答 == 起步树现扫实现冻结下来的金样（逐问逐行逐字节）。
#[cfg(test)]
#[path = "../../../tests/backend/observe/search_query_golden_tests.rs"]
mod golden_tests;

// J2 增量 == 整份重读 · J3 帧面那一臂只读变了的字节。
#[cfg(test)]
#[path = "../../../tests/backend/observe/search_query_index_tests.rs"]
mod index_tests;

// 秤（真规模本机历史上的冷首趟 / 热态，`#[ignore]` 读数）经登记表跑帧面那一问 ⇒ 挂主 crate（`cross/observe.rs`）。
