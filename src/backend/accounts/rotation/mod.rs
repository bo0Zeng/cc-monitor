//! 轮换账本的存取（[`book`] 定形）：数据层的账本型（`own_state::Ledger`）——底本 `rotation.json`（声明 `relay_route_core::ROTATION_FILE`）
//! ＋ 追加日志 `rotation.journal`（声明 `relay_route_core::ROTATION_JOURNAL_FILE`）。读 · 追加 · 压实 · 半行都照 `Ledger`，这里只交「改了什么」。
//!
//! - 读不懂的那一份（底本 · 日志里一整行，连比这一版新的）不覆盖、写一律拒：照上一份读懂的接着用。比下限老的也是读不懂（那一句说格式太老，需手动那一页列它，[`older_at`]）。
//! - 读得懂的旧版：读照升级步读成这一版、读不变成写；常驻起来那一下写回成这一版一次（[`upgrade_on_start`]，原文留成 `.v<N>`）。
//!   第六版底本旁边的追加日志是第六版那一形（`{gen, changes}`），照旧形合起来再升级（[`legacy`]）。
//! - 写在跨进程锁里读 → 改 → 交改动（[`Book::changes`]）；没改到不写。改到的各发一件节点（[`ring`]）。写只经两扇门：中转那一路（[`relay_change`]）与帧面那一路（[`face_change`]）。
//! - 看见时刻是软改动：只差看见时刻的改动只记在内存（本进程照底本路径一份，[`touches`]），读的一侧叠着它；
//!   下一次真改动一起带进那一行，离攒着的头一笔满 [`TOUCH_FLUSH`] 的下一次看见合成一行落下，退出时 [`flush_touches`]。
//!
//! [`book`]: self::rules::book
//! [`Book::changes`]: self::rules::book::Book::changes

// ── 轮换的子模块（本文件自己是轮换账本的存取）──
pub mod nodes;
pub mod rules;
pub mod schedule;
pub mod setup;
pub mod strategy;

use self::rules::book::{Book, Change};
use crate::common::own_state::{Doc, Ledger, Loaded};
use crate::common::said::Said;
use crate::platform::fs::{Own, Ro, Stamp};
use copy_core::copy_text;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const FILE_NAME: &str = relay_route_core::file_name_of(relay_route_core::ROTATION_REL);
/// 追加日志的文件名（同底本那一层）。
pub const JOURNAL_NAME: &str =
    relay_route_core::file_name_of(relay_route_core::ROTATION_JOURNAL_REL);

/// 底本的声明（落点 · 读上限 · 状态 · 版本）。
const DOC: Doc<Book> = backend_common::upgrade!(
    relay_route_core::ROTATION_FILE,
    [
        self::rules::book::v4_to_v5,
        self::rules::book::v5_to_v6,
        self::rules::book::v6_to_v7
    ]
);

/// 那一份：底本 ＋ 追加日志。
const LEDGER: Ledger<Book> = Ledger::with(DOC, &relay_route_core::ROTATION_JOURNAL_FILE);

/// 追加日志还是旧形（`{gen, changes}`）的那一版底本。
const LEGACY_JOURNAL_VERSION: u64 = 6;

/// 攒着的看见时刻离头一笔满这么久（秒）⇒ 下一次看见合成一行落下（取声明那一层的 `SEEN_FLUSH_MS`）。
pub const TOUCH_FLUSH: u64 = relay_route_core::SEEN_FLUSH_MS / 1000;

static ID_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 起新会话先定好的 sid（UUID v4 的样子：那一家 `--session-id` 只收这一形）。
pub fn new_session_id() -> String {
    use std::hash::{BuildHasher, Hash, Hasher};
    let seed = std::collections::hash_map::RandomState::new();
    let half = |salt: u8| {
        let mut h = seed.build_hasher();
        salt.hash(&mut h);
        crate::common::time::now().hash(&mut h);
        std::process::id().hash(&mut h);
        ID_SEQ
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .hash(&mut h);
        h.finish()
    };
    let (a, b) = (half(1), half(2));
    let a = (a & !0xF000) | 0x4000; // 版本 4
    let b = (b & !(0xC000 << 48)) | (0x8000 << 48); // 变体 10xx
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xFFFF,
        a & 0xFFFF,
        b >> 48,
        b & 0xFFFF_FFFF_FFFF
    )
}

// ── 落盘 ─────────────────────────────────────────────────────────────────

/// 落点：数据目录 `data` 底下的 `rotation.json`（同额度账那一层；文件名只在这里拼）。
pub fn path_under(data: &Path) -> PathBuf {
    data.join(FILE_NAME)
}

/// 底本 `path` 旁边那份追加日志。
fn journal_of(path: &Path) -> PathBuf {
    LEDGER.journal_of(path)
}

/// 两份（底本 · 追加日志）的戳。
type Stamps = (Option<Stamp>, Option<Stamp>);

fn stamps_of(path: &Path) -> Stamps {
    (Ro::stamp(path), Ro::stamp(&journal_of(path)))
}

/// 盘上那一份读到哪了：账本型读回来的那一份（连读到哪了）· 照旧形读成的（第六版底本 ＋ 旧形日志：那一刻两份的戳）。
#[derive(Clone, Debug)]
struct OnDisk {
    loaded: Loaded<Book>,
    legacy: Option<Stamps>,
}

impl OnDisk {
    fn empty() -> Self {
        OnDisk {
            loaded: Loaded::default(),
            legacy: None,
        }
    }

    fn stamps(&self) -> Stamps {
        self.legacy.unwrap_or_else(|| self.loaded.stamps())
    }

    /// 读成的那一份（共享：读的一侧照借用读、不拷）。
    fn book(&self) -> &Arc<Book> {
        &self.loaded.book
    }
}

/// 此后端认的最老一版。
fn floor() -> u64 {
    match relay_route_core::ROTATION_FILE.row.format {
        relay_route_core::Format::Json { floor, .. } => u64::from(floor),
        relay_route_core::Format::Foreign => 0,
    }
}

/// 盘上底本自称第几版（缺 ⇒ 1）；不在 · 读不成 · 不是 JSON ⇒ `None`（交给读口照实判）。
fn base_version(path: &Path) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(default)]
        version: Option<Value>,
    }
    let b = Ro::read_capped(path, relay_route_core::ROTATION_FILE.row.cap).ok()?;
    match serde_json::from_slice::<Head>(&b).ok()?.version {
        None => Some(1),
        Some(n) => n.as_u64(),
    }
}

/// ★ 读一次盘。`prev` 是上一回读到的：两份都没动 ⇒ 照它；底本动了 ⇒ 先看它自称第几版，比下限老 ⇒ 读不懂（照实说格式太老；
/// 账本型那一口会当没有）；旁边的追加日志是旧形（第六版那一形）⇒ 照旧形读（[`legacy`]）；别的 ⇒ 账本型那一口（日志只变长就只读新加的那截）。
/// 读不懂（底本 · 日志里一整行）⇒ `Err`。
fn load(path: &Path, prev: Option<&OnDisk>) -> Result<OnDisk, Said> {
    let st = stamps_of(path);
    if let Some(p) = prev {
        if p.stamps() == st {
            return Ok(p.clone());
        }
    }
    let base_moved = prev.is_none_or(|p| p.legacy.is_some() || p.loaded.stamps().0 != st.0);
    if base_moved && st.0.is_some() && base_version(path).is_some_and(|n| n < floor()) {
        if let Disk::Unreadable(e) = read_at(path) {
            return Err(e);
        }
    }
    if st.1.is_some() && old_form_journal(&journal_of(path)) {
        return legacy(path, st);
    }
    let prev = prev.filter(|p| p.legacy.is_none()).map(|p| &p.loaded);
    LEDGER.load(path, prev).map(|loaded| OnDisk {
        loaded,
        legacy: None,
    })
}

/// 追加日志头一整行是不是旧形（带 `gen`：第六版底本那时写的）。读不成 · 没有整行 ⇒ 否（交给账本型那一口照实判）。
fn old_form_journal(jpath: &Path) -> bool {
    use std::io::{BufRead as _, Read as _};
    let Ok(f) = Ro::open(jpath) else {
        return false;
    };
    let mut line = Vec::new();
    let cap = relay_route_core::ROTATION_JOURNAL_FILE.row.cap.bytes;
    if std::io::BufReader::new(f.take(cap))
        .read_until(b'\n', &mut line)
        .is_err()
        || line.last() != Some(&b'\n')
    {
        return false;
    }
    serde_json::from_slice::<Value>(&line)
        .ok()
        .and_then(|v| v.as_object().map(|o| o.contains_key("gen")))
        .unwrap_or(false)
}

/// 旁边是旧形追加日志：底本是第六版 ⇒ 底本原文上依次改同一代的整行（会话换成 · 删掉 · 池子整份 · 载入的那份），再过 `v6_to_v7` 读成这一版，
/// 别代的行不认；底本已是别的版（写回崩在写好底本与删旧日志之间）⇒ 那几行都不认，只读底本。
/// 下一写整份写回、删掉这份日志。底本 · 日志里一整行读不懂 ⇒ `Err`。
fn legacy(path: &Path, st: Stamps) -> Result<OnDisk, Said> {
    let not_json = |at: &Path, raw: String| {
        Said::with_raw(
            copy_text(
                "beOwnState.read.notJson",
                &[("path", &at.display().to_string())],
            ),
            raw,
        )
    };
    let raw = Ro::read_capped(path, relay_route_core::ROTATION_FILE.row.cap)?;
    let mut v: Value = serde_json::from_slice(&raw).map_err(|e| not_json(path, e.to_string()))?;
    let at = |book: Book| {
        let mut loaded = Loaded::default();
        loaded.book = Arc::new(book);
        OnDisk {
            loaded,
            legacy: Some(st),
        }
    };
    if v.get("version").and_then(Value::as_u64) != Some(LEGACY_JOURNAL_VERSION) {
        return match DOC.read(path) {
            crate::common::own_state::Read::Present(b) => Ok(at(b)),
            crate::common::own_state::Read::Absent => Ok(at(Book::default())),
            crate::common::own_state::Read::Unreadable(e) => Err(e),
        };
    }
    let gen = v.get("gen").and_then(Value::as_u64).unwrap_or(0);
    let jpath = journal_of(path);
    let rows = match LEDGER.journal.read_lines(&jpath) {
        crate::common::own_state::Read::Present(rows) => rows,
        crate::common::own_state::Read::Absent => vec![],
        crate::common::own_state::Read::Unreadable(e) => return Err(e),
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct OldLine {
        gen: u64,
        changes: Vec<Value>,
    }
    for row in rows.iter().filter(|r| !r.is_empty()) {
        let line: OldLine =
            serde_json::from_str(row).map_err(|e| not_json(&jpath, e.to_string()))?;
        if line.gen == gen {
            for c in line.changes {
                apply_v6(&mut v, c).map_err(|e| not_json(&jpath, e))?;
            }
        }
    }
    let mut v = self::rules::book::v6_to_v7(v)?;
    if let Some(o) = v.as_object_mut() {
        o.remove("version");
    }
    let book: Book = serde_json::from_value(v).map_err(|e| not_json(path, e.to_string()))?;
    Ok(at(book))
}

/// 第六版的一条改动（原文）改到第六版底本原文上。认不出的 ⇒ 那一句。
fn apply_v6(v: &mut Value, c: Value) -> Result<(), String> {
    let Some(top) = v.as_object_mut() else {
        return Err("rotation book is not an object".into());
    };
    let Some((k, body)) = c.as_object().and_then(|o| o.iter().next()) else {
        return Err(format!("not a change: {c}"));
    };
    match k.as_str() {
        "session" => {
            let sid = body
                .get("sid")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("session change without sid: {c}"))?;
            let sessions = top
                .entry("sessions")
                .or_insert_with(|| Value::Object(Default::default()));
            let Some(sessions) = sessions.as_object_mut() else {
                return Err("`sessions` is not an object".into());
            };
            match body.get("is").filter(|s| !s.is_null()) {
                Some(s) => {
                    sessions.insert(sid.to_string(), s.clone());
                }
                None => {
                    sessions.remove(sid);
                }
            }
        }
        "pools" => {
            top.insert("pools".into(), body.clone());
        }
        "strategy" if body.is_null() => {
            top.remove("plan");
        }
        "strategy" => {
            top.insert("plan".into(), body.clone());
        }
        _ => return Err(format!("unknown change: {k}")),
    }
    Ok(())
}

/// 本进程最后见过的盘上那一份（按路径）。别的进程写了 ⇒ 戳对不上 ⇒ 重扫时比对它发节点。
type DiskSeen = HashMap<PathBuf, OnDisk>;

fn seen() -> &'static Mutex<DiskSeen> {
    static SEEN: std::sync::OnceLock<Mutex<DiskSeen>> = std::sync::OnceLock::new();
    SEEN.get_or_init(Default::default)
}

/// 还没落盘的看见时刻（一条底本一份）：会话 ⇒ 时刻 · 攒着的头一笔的时刻 · 动过几回（读的一侧照它认叠好的那一份还作不作数）。
#[derive(Default, Clone)]
struct Touches {
    at: BTreeMap<String, u64>,
    since: Option<u64>,
    rev: u64,
}

/// 本进程各底本攒着的看见时刻（同一份底本的几个句柄共用）。锁的先后：缓存 → 这一把。
fn touches() -> &'static Mutex<HashMap<PathBuf, Touches>> {
    static T: std::sync::OnceLock<Mutex<HashMap<PathBuf, Touches>>> = std::sync::OnceLock::new();
    T.get_or_init(Default::default)
}

fn touches_of(path: &Path) -> Touches {
    touches()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned()
        .unwrap_or_default()
}

/// `b` 叠上攒着的看见时刻（只往后挪）。
fn overlay(b: &Book, t: &BTreeMap<String, u64>) -> Book {
    let mut b = b.clone();
    for (sid, at) in t {
        if let Some(s) = b.sessions.get_mut(sid) {
            s.seen = s.seen.max(*at);
        }
    }
    b
}

/// 改了以后发哪几件：改到的会话各发一件（它那一条变了）；池子记的变了 ⇒ 账本一件；载入的那份变了 ⇒ 策略那一侧一件。
fn ring(tx: &self::nodes::Nodes, before: &Book, after: &Book) {
    use self::nodes::{emit, Source};
    for c in Book::changes(before, after) {
        match c {
            Change::Session { sid, .. } => emit(tx, Source::Book, Some(&sid)),
            Change::Seen(m) => m.keys().for_each(|sid| emit(tx, Source::Book, Some(sid))),
            Change::Pools(_) => emit(tx, Source::Book, None),
            Change::Strategy(_) => emit(tx, Source::Strategies, None),
            Change::Copy(_) => {}
        }
    }
}

/// 底本那一份。
#[derive(Debug)]
pub(crate) enum Disk {
    Absent,
    Now,
    Unreadable(Said),
}

/// ★ 读一次底本：照声明（这一版照形状读，多一格 ⇒ 读不懂；比这一版新 ⇒ 读不懂；比下限老 ⇒ 也读不懂，照实说格式太老，
/// 不当没有：读口照上一份读懂的、写口一律拒，原文不动）。追加日志另读（[`load`]）。
pub(crate) fn read_at(path: &Path) -> Disk {
    use crate::common::own_state::Read;
    match DOC.read_noting_older(path) {
        (_, Some(o)) => Disk::Unreadable(Said::with_raw(
            copy_text(
                "beRotation.read.older",
                &[
                    ("path", &path.display().to_string()),
                    ("theirs", &o.found.to_string()),
                    ("mine", &o.readable()),
                ],
            ),
            o,
        )),
        (Read::Absent, None) => Disk::Absent,
        (Read::Present(_), None) => Disk::Now,
        (Read::Unreadable(e), None) => Disk::Unreadable(e),
    }
}

/// 盘上那份底本比此后端认的下限还老 ⇒ 那几个数（需手动那一页照它说）；不在 · 读得懂 · 读不懂 ⇒ `None`。每问一次现读。
pub fn older_at(path: &Path) -> Option<crate::common::own_state::Older> {
    DOC.read_noting_older(path).1
}

struct Held {
    /// 上一份读懂的。
    loaded: OnDisk,
    unreadable: Option<Said>,
    /// 读不懂的那一回两份的戳（没再动 ⇒ 不再读、不再出声）。
    failed: Stamps,
    /// `loaded` 叠上攒着的看见时刻的那一份，与叠的时候那两样（盘上那一份 · 看见时刻动过几回）：都没变 ⇒ 照它，不再叠。
    view: Option<(Arc<Book>, u64, Arc<Book>)>,
}

impl Held {
    /// 此刻那一份：没攒着看见时刻 ⇒ 盘上那一份本身；否则叠好的那一份（盘上那一份与看见时刻都没变 ⇒ 不再叠）。
    fn view(&mut self, t: &Touches) -> Arc<Book> {
        let base = Arc::clone(self.loaded.book());
        if t.at.is_empty() {
            return base;
        }
        if let Some((b, rev, v)) = &self.view {
            if Arc::ptr_eq(b, &base) && *rev == t.rev {
                return Arc::clone(v);
            }
        }
        let v = Arc::new(overlay(&base, &t.at));
        self.view = Some((base, t.rev, Arc::clone(&v)));
        v
    }
}

/// 盘上那一份 ＋ 一份缓存（盘上的戳变了才重读）。`path = None` ⇒ 家推不出来，只在内存里。
pub struct RotationStore {
    path: Option<PathBuf>,
    /// 改到的往哪发节点（生产是进程里那一条；判据各给自己的一条）。
    nodes: self::nodes::Nodes,
    cache: Mutex<Held>,
}

impl RotationStore {
    pub fn at(path: Option<PathBuf>) -> Self {
        Self::with_nodes(path, self::nodes::bus().clone())
    }

    pub(crate) fn with_nodes(path: Option<PathBuf>, nodes: self::nodes::Nodes) -> Self {
        Self {
            path,
            nodes,
            cache: Mutex::new(Held {
                loaded: OnDisk::empty(),
                unreadable: None,
                failed: (None, None),
                view: None,
            }),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 此刻那一份，自己一份（要拿去改的那几处用；只读的照 [`Self::shared`]）。
    pub fn now(&self) -> Book {
        Book::clone(&self.shared())
    }

    /// ★ 此刻那一份，共享只读（盘上动过就重读；读不懂 ⇒ 照上一份读懂的；叠着攒着的看见时刻）：
    /// 盘上两份的戳与看见时刻都没动 ⇒ 交缓存里那一份本身，不拷。
    pub fn shared(&self) -> Arc<Book> {
        let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let Some(p) = self.path.as_deref() else {
            return Arc::clone(g.loaded.book());
        };
        let st = stamps_of(p);
        if g.unreadable.is_none() || g.failed != st {
            match load(p, Some(&g.loaded)) {
                Ok(l) => {
                    g.loaded = l;
                    g.unreadable = None;
                }
                Err(e) => {
                    tracing::warn!(
                        "[rotation] {} 读不懂，照上一份读懂的接着用：{}",
                        p.display(),
                        e.logged()
                    );
                    g.failed = st;
                    g.unreadable = Some(e);
                }
            }
        }
        let t = touches_of(p);
        g.view(&t)
    }

    /// 盘上那份此刻读不懂 ⇒ 为什么；读得懂 · 没有 ⇒ `None`。
    pub fn unreadable(&self) -> Option<Said> {
        self.shared();
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unreadable
            .clone()
    }

    /// 读盘 → 改 → 交改动（只差看见时刻的只记内存，见模块头）→ 缓存跟上；改到的各发一件节点。读不懂的那一份不覆盖。
    /// 数据根那把跨进程锁：`wait` ⇒ 等到拿到为止；否则只试一下，别人攥着 ⇒ 交错、一个字节不写。`flush` ⇒ 攒着的看见时刻照落。
    /// 等锁时不攥缓存那把 Mutex（只先拷出上回读到的那一份）；缓存跟上 · 比对上回见过的都在数据根锁里做
    /// （锁的先后照调度那一侧的规矩：数据根锁 → 缓存 → 看见时刻 → 上回见过的）。
    fn change<R>(
        &self,
        own: &Own,
        wait: bool,
        flush: bool,
        f: impl FnOnce(&mut Book) -> R,
    ) -> Result<R, Said> {
        let Some(path) = self.path.as_deref() else {
            let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            let before = Arc::clone(g.loaded.book());
            let r = f(Arc::make_mut(&mut g.loaded.loaded.book));
            g.view = None;
            let after = Arc::clone(g.loaded.book());
            drop(g);
            ring(&self.nodes, &before, &after);
            return Ok(r);
        };
        let prev = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .loaded
            .clone();
        let mut base = None;
        let soft = std::cell::RefCell::new(BTreeMap::<String, u64>::new());
        let (r, before, now) = write_locked(
            own,
            &prev,
            wait,
            |disk| {
                let t = touches_of(path);
                let mut view = overlay(disk, &t.at);
                let r = f(&mut view);
                let cs = Book::changes(disk, &view);
                if flush || !cs.iter().all(|c| matches!(c, Change::Seen(_))) {
                    return (r, cs);
                }
                // 只差看见时刻：这一下新挪的那几条（已攒着的不算；一条都没有 ⇒ 什么都不记）。
                let new: BTreeMap<String, u64> = cs
                    .iter()
                    .flat_map(|c| match c {
                        Change::Seen(m) => m.clone(),
                        _ => BTreeMap::new(),
                    })
                    .filter(|(sid, at)| t.at.get(sid) != Some(at))
                    .collect();
                let Some(latest) = new.values().copied().max() else {
                    return (r, vec![]);
                };
                let first = t.since.unwrap_or(latest).min(latest);
                if latest.saturating_sub(first) < TOUCH_FLUSH {
                    *soft.borrow_mut() = new;
                    return (r, vec![]);
                }
                (r, cs)
            },
            |now, wrote| {
                let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
                g.loaded = now.clone();
                g.unreadable = None;
                let mut all = touches().lock().unwrap_or_else(|e| e.into_inner());
                if wrote || flush {
                    // 攒着的都随这一行落了（冲刷时盘上已不比它旧的也不再留）。
                    all.remove(path);
                } else if !soft.borrow().is_empty() {
                    let t = all.entry(path.to_path_buf()).or_default();
                    for (sid, at) in soft.borrow().iter() {
                        let e = t.at.entry(sid.clone()).or_insert(*at);
                        *e = (*e).max(*at);
                    }
                    let first = soft.borrow().values().copied().min().unwrap_or(0);
                    t.since = Some(t.since.map_or(first, |s| s.min(first)));
                    // 全进程只往上数：删掉再攒出来的那一份，修订号也不与删掉的那一份重。
                    static REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    t.rev = REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                }
                drop(all);
                drop(g);
                base = seen_swap(path, now);
            },
        )?;
        ring(&self.nodes, &base.unwrap_or(before), now.book());
        for sid in soft.borrow().keys() {
            self::nodes::emit(&self.nodes, self::nodes::Source::Book, Some(sid));
        }
        Ok(r)
    }
}

/// 记下这一份，回上一份（没见过 ⇒ `None`）。
fn seen_swap(path: &Path, now: &OnDisk) -> Option<Arc<Book>> {
    let mut g = seen().lock().unwrap_or_else(|e| e.into_inner());
    g.insert(path.to_path_buf(), now.clone())
        .map(|l| Arc::clone(l.book()))
}

/// 重扫一次盘：戳与上回见过的不同（别的进程写了）⇒ 重读（日志只读新加的）、比对、改到的各发一件节点。第一次 ⇒ 只记下。读不懂 ⇒ 不动。
pub(crate) fn rescan(path: &Path) {
    let known = seen()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned();
    if known.as_ref().map(OnDisk::stamps) == Some(stamps_of(path)) {
        return;
    }
    let now = match load(path, known.as_ref()) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("[rotation] 重扫 {} 读不懂：{e}", path.display());
            return;
        }
    };
    if let Some(prev) = seen_swap(path, &now) {
        if known.is_some() {
            ring(self::nodes::bus(), &prev, now.book());
        }
    }
}

pub(crate) fn io_said(path: &Path, e: &std::io::Error) -> Said {
    Said::with_raw(
        copy_text(
            "reason.fs.writeFailed",
            &[
                ("path", &path.display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        ),
        e,
    )
}

/// 中转那一路的写口（第一次看见会话 · 换号 · 记一条 · 存 memo）：数据根锁只试不等，别人攥着 ⇒ 交错、一个字节不写
/// （中转那一发不为写账本卡住，调用方照锁外那一份接着走）。
pub fn relay_change<R>(
    store: &RotationStore,
    own: &Own,
    f: impl FnOnce(&mut Book) -> R,
) -> Result<R, Said> {
    store.change(own, false, false, f)
}

/// 帧面那一路的写口（拖出来的顺序 · 现在用 · 会话进哪个池子 · 载入策略、换了一份清池子的 memo）：等到拿到数据根锁为止。
pub fn face_change<R>(
    store: &RotationStore,
    own: &Own,
    f: impl FnOnce(&mut Book) -> R,
) -> Result<R, Said> {
    store.change(own, true, false, f)
}

/// ★ 本进程攒着的看见时刻落一行（常驻正常退出时调）：数据根锁只试不等（收场不卡在别人手里的锁上），别人攥着 ⇒ `Err`、不落、攒着的照留。
/// 没攒着的 ⇒ 不写、回 `false`；落了 ⇒ `true`。盘上那份读不懂 ⇒ `Err`、一个字节不写（攒着的照留）。
pub fn flush_touches(own: &Own) -> Result<bool, Said> {
    let file = own.path(FILE_NAME)?;
    let path = file.as_path();
    if touches_of(path).at.is_empty() {
        return Ok(false);
    }
    let was = stamps_of(path);
    RotationStore::at(Some(path.to_path_buf())).change(own, false, true, |_| ())?;
    Ok(stamps_of(path) != was)
}

/// ★ 把 [`flush_touches`] 登进写回器的退出口（名字 `rotation-touches`；常驻起来时那一段调）：正常退出那一下落攒着的看见时刻，出错只打日志。
pub fn flush_touches_at_exit(own: &Own) {
    let held = own.clone();
    own.on_exit(
        "rotation-touches",
        Arc::new(move || {
            if let Err(e) = flush_touches(&held) {
                tracing::warn!("[rotation] 退出时没落下攒着的看见时刻：{}", e.logged());
            }
        }),
    );
}

/// 数据根锁没拿上（`e`：别人攥着 ⇒ `ResourceBusy`）。
pub(crate) fn lock_said(dir: &crate::platform::fs::OwnPath, e: &std::io::Error) -> Said {
    Said::with_raw(
        copy_text(
            "bePlatformLock.hold.lockFailed",
            &[
                ("dir", &dir.as_path().display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        ),
        e,
    )
}

/// ★ 常驻起来那一下（读不变成写；别的写碰上旧版也照升级步写成这一版）：底本是读得懂的旧版 ⇒ 在锁里连追加日志读成这一版、
/// 整份写回一次（原文照字节留成 `.v<N>`、删追加日志）。没有 · 读不懂 · 比下限老 · 已是这一版 ⇒ 不写。回写了没有。
pub fn upgrade_on_start(own: &Own) -> Result<bool, Said> {
    let file = own.path(FILE_NAME)?;
    let path = file.as_path();
    if DOC.behind(path).is_none() {
        return Ok(false);
    }
    let dir = own
        .root()
        .ok_or_else(|| Said::from(copy_text("beRotation.read.noHome", &[])))?;
    let held = own.lock(&dir)?;
    // 锁里再看一眼：等锁那一会儿别的进程可能已写回。
    if DOC.behind(path).is_none() {
        return Ok(false);
    }
    let Ok(cur) = load(path, None) else {
        return Ok(false);
    };
    LEDGER.replace(own, &dir, &held, Book::clone(cur.book()))?;
    Ok(true)
}

/// 锁里读 → `f` 看着盘上那一份交改动 → 账本型那一口落（没改动 ⇒ 一个字节不写）。底本是第六版带旧形日志 ⇒ 先整份写成这一版。
/// `wait` 假 ⇒ 数据根锁只试不等（别人攥着 ⇒ 交错）。写完（连没改到）在放锁之前交 `landed` 写完之后读到的那一份与写了没有。
/// 回（`f` 的结果, 改之前, 写完之后读到的那一份）。
fn write_locked<R>(
    own: &Own,
    prev: &OnDisk,
    wait: bool,
    f: impl FnOnce(&Book) -> (R, Vec<Change>),
    landed: impl FnOnce(&OnDisk, bool),
) -> Result<(R, Arc<Book>, OnDisk), Said> {
    let file = own.path(FILE_NAME)?;
    let dir = own
        .root()
        .ok_or_else(|| Said::from(copy_text("beRotation.read.noHome", &[])))?;
    let path = file.as_path();
    own.ensure_dir(&dir).map_err(|e| io_said(path, &e))?;
    let held = if wait {
        own.lock(&dir)?
    } else {
        own.try_lock(&dir)
            .map_err(|e| lock_said(&dir, &e))?
            .ok_or_else(|| lock_said(&dir, &std::io::ErrorKind::ResourceBusy.into()))?
        // ↑ 别人攥着：不等。
    };
    let unreadable =
        |e: Said| e.wrap(|said| copy_text("beLineage.write.unreadable", &[("said", said)]));
    let cur = load(path, Some(prev)).map_err(unreadable)?;
    let cur = match cur.legacy {
        Some(_) => {
            let (loaded, _) = LEDGER.replace(own, &dir, &held, Book::clone(cur.book()))?;
            OnDisk {
                loaded,
                legacy: None,
            }
        }
        None => cur,
    };
    let before = Arc::clone(cur.book());
    let (r, after, wrote) = LEDGER
        .change(own, &dir, &held, Some(&cur.loaded), f)
        .map_err(unreadable)?;
    let now = OnDisk {
        loaded: after,
        legacy: None,
    };
    landed(&now, wrote.bytes() > 0);
    drop(held);
    Ok((r, before, now))
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/rotation/rotation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/rotation/store_share_tests.rs"]
mod share_tests;
