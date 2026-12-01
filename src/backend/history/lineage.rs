//! **会话血缘：谁起的谁。** 只在这里认、只存这一份 `~/.cc-monitor/lineage.json`（底本）＋ `lineage.journal`（追加日志）；
//! 轮换（跟随父会话）、帧面、日后的 cc-bus 名册与计划页都只经 [`Book::parent_of`] / [`Book::children_of`] 读它。
//!
//! # 怎么认（唯一认的地方：中转那一路，上游选择对中转的那个口里、换号之前）
//!
//! 起会话的地址尾上带一段来处 `~<来处>[~<父>]`（语法住 `relay_route_core::parse_origin`）：`ccm` 起会话时现铸来处，
//! 被一个会话的 shell 调用时把那个会话的编号写成父。这个会话里再起的任何东西（直接敲的 claude · 脚本）
//! 原样继承这条地址。一发请求：头里的会话 `X`、地址里的来处 `T`（可带父 `P`）——
//!
//! 1. `T` 还没绑 ⇒ 绑给 `X`（`X` 就是这条地址交给的那个会话：它里面的进程要等它先发过请求才可能被起）；带 `P` 且 `P ≠ X` ⇒ `X` 的父 ＝ `P`。
//! 2. `T` 绑的就是 `X` ⇒ 不记（subagent 带的也是父会话的编号，走这一格）。
//! 3. `T` 绑的是别的会话 `O` ⇒ `X` 的父 ＝ `O`。
//! 4. 一个会话的父只记第一次，之后不改。没有会话头 / 没有来处 ⇒ 不记。
//!
//! 不翻进程树：只看地址与请求头，Linux / Windows 一样。哪一家（`agent`）照路由第 1 段记下，跟随父会话只在同一家之间成立（轮换那边判）。
//!
//! # 落盘
//!
//! 账本型（`own_state::Ledger`）：只在有新事实时写（新来处第一次被用 · 新会话第一次带着父被看见 · 每天头一次被用到刷新时刻），
//! 一次只往日志追加那几件改动（[`Change`]），攒够了整份压实进底本；平常一发零写盘。
//! [`DROP_AFTER`] 没被用到的整条清掉（绑新来处时顺手清）。跨进程锁里读 → 改；读不懂的那一份不覆盖。
//!
//! 底本第 2 版（第 1 版解码原样，读时不写）：不认日志的旧后端声明的是第 1 版，读到第 2 版当「比它新」、不整份重写。
//! 日志行只挂在第 2 版底本上（底本是第 1 版 ⇒ 第一写就压实）；整份写只在压实与常驻起来时写回（[`upgrade_on_start`]，原文留 `.v1`）。
//!
//! # 读
//!
//! 别的读者（隐藏判定 · 上游描述）只经 [`read_cached`]：照路径共用一份缓存，盘上两份的戳没动 ⇒ 不读盘；日志只变长 ⇒ 只读新加的那截。

use crate::common::own_state::{Doc, Fold, Ledger, Loaded};
use crate::common::said::Said;
use crate::platform::fs::{Own, OwnLock, OwnPath, Ro, Stamp};
use copy_core::copy_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub use relay_route_core::Origin;

pub const FILE_NAME: &str = relay_route_core::file_name_of(relay_route_core::LINEAGE_REL);

/// 一条被用到的时刻隔多久才刷新一次（秒）。
pub(crate) const SEEN_REFRESH: u64 = 86_400;
/// 多久没被用到就整条清掉（秒）：取声明表血缘那一行的保留格（按条龄）。
pub(crate) const DROP_AFTER: u64 = match relay_route_core::LINEAGE_FILE.row.retain {
    relay_route_core::Retain::EntryAge { ms } => ms / 1000,
    _ => panic!("血缘那一行的保留要写成按条龄"),
};

/// 一个来处绑给了哪个会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bound {
    pub sid: String,
    pub at: u64,
}

/// 一个会话的父。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parent {
    pub parent: String,
    /// 这个会话是哪一家（路由第 1 段）。
    pub agent: String,
    pub at: u64,
}

/// 整份底本 `lineage.json`（日志行依次重放上去就是此刻那一份）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    #[serde(default)]
    pub origins: BTreeMap<String, Bound>,
    #[serde(default)]
    pub parents: BTreeMap<String, Parent>,
}

/// 一次改动（日志里一格）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// 来处 `origin` 绑给 `sid`。
    Bind {
        origin: String,
        sid: String,
        at: u64,
    },
    /// `sid` 的父是 `parent`。
    Parent {
        sid: String,
        parent: String,
        agent: String,
        at: u64,
    },
    /// 来处 `origin` 在 `at` 又被用到。
    SeenOrigin { origin: String, at: u64 },
    /// 会话 `sid`（有父的）在 `at` 又被看见。
    SeenSid { sid: String, at: u64 },
    /// 清掉到 `now` 已 [`DROP_AFTER`] 没被用到的来处与父子。
    Drop { now: u64 },
}

impl Fold for Book {
    type Change = Change;

    fn apply(&mut self, c: Change) {
        match c {
            Change::Bind { origin, sid, at } => {
                self.origins.insert(origin, Bound { sid, at });
            }
            Change::Parent {
                sid,
                parent,
                agent,
                at,
            } => {
                self.parents.insert(sid, Parent { parent, agent, at });
            }
            Change::SeenOrigin { origin, at } => {
                if let Some(b) = self.origins.get_mut(&origin) {
                    b.at = at;
                }
            }
            Change::SeenSid { sid, at } => {
                if let Some(p) = self.parents.get_mut(&sid) {
                    p.at = at;
                }
            }
            Change::Drop { now } => {
                self.origins.retain(|_, b| !stale(b.at, now));
                self.parents.retain(|_, p| !stale(p.at, now));
            }
        }
    }

    /// 压实前收散行（不看版本的旧后端整份写回过底本留下的）：只补缺的 —— 来处还没绑 ⇒ 绑、会话还没有父 ⇒ 记，
    /// 已有的不改；刷新时刻 · 清旧不补（改动都是后写为准，补缺不会改错）。每次压实都走这里。
    fn take_stray(&mut self, stray: Vec<Change>) {
        stray.into_iter().for_each(|c| self.fill(c));
    }
}

/// `at` 到 `now` 已 [`DROP_AFTER`] 没被用到。
fn stale(at: u64, now: u64) -> bool {
    now.saturating_sub(at) >= DROP_AFTER
}

impl Book {
    /// 一发请求被看见：`origin` 是地址里的来处段，`sid` 是头里的会话，`agent` 是路由第 1 段。
    /// 回这一发带来的新事实（空 ⇒ 什么都不记、不写盘）；只看此刻那一份，不改它。
    pub(crate) fn changes(
        &self,
        origin: Option<Origin<'_>>,
        sid: &str,
        agent: &str,
        now: u64,
    ) -> Vec<Change> {
        let Some(o) = origin else {
            return vec![];
        };
        if sid.is_empty() {
            return vec![];
        }
        let mut out = vec![];
        // 绑新来处那一下顺手清旧的：清掉的那几条在下面当已经不在。
        let mut dropping = false;
        let parent = match self.origins.get(o.token) {
            None => {
                dropping = self.origins.values().any(|b| stale(b.at, now))
                    || self.parents.values().any(|p| stale(p.at, now));
                if dropping {
                    out.push(Change::Drop { now });
                }
                out.push(Change::Bind {
                    origin: o.token.to_string(),
                    sid: sid.to_string(),
                    at: now,
                });
                o.parent
            }
            Some(b) => {
                if now.saturating_sub(b.at) >= SEEN_REFRESH {
                    out.push(Change::SeenOrigin {
                        origin: o.token.to_string(),
                        at: now,
                    });
                }
                (b.sid != sid).then_some(b.sid.as_str())
            }
        };
        let parent = parent.filter(|p| *p != sid);
        match self
            .parents
            .get(sid)
            .filter(|p| !(dropping && stale(p.at, now)))
        {
            Some(p) => {
                if now.saturating_sub(p.at) >= SEEN_REFRESH {
                    out.push(Change::SeenSid {
                        sid: sid.to_string(),
                        at: now,
                    });
                }
            }
            None => {
                if let Some(parent) = parent {
                    out.push(Change::Parent {
                        sid: sid.to_string(),
                        parent: parent.to_string(),
                        agent: agent.to_string(),
                        at: now,
                    });
                }
            }
        }
        out
    }

    /// 同 [`Book::changes`]，并照它改这一份。有新事实 ⇒ `true`。
    pub(crate) fn saw(
        &mut self,
        origin: Option<Origin<'_>>,
        sid: &str,
        agent: &str,
        now: u64,
    ) -> bool {
        let cs = self.changes(origin, sid, agent, now);
        let moved = !cs.is_empty();
        cs.into_iter().for_each(|c| self.apply(c));
        moved
    }

    /// 这个会话的父（没记过 ⇒ `None`）：隐藏的判定（有主会话那一档）· 会话事实的「由谁启动」读它。
    pub fn parent_of(&self, sid: &str) -> Option<&str> {
        self.parents.get(sid).map(|p| p.parent.as_str())
    }

    /// 这个会话起的那几个，按记下的先后（同一刻按会话编号）：会话事实的「子会话」读它。
    pub fn children_of(&self, sid: &str) -> Vec<&str> {
        let mut kids: Vec<(u64, &str)> = self
            .parents
            .iter()
            .filter(|(_, p)| p.parent == sid)
            .map(|(k, p)| (p.at, k.as_str()))
            .collect();
        kids.sort();
        kids.into_iter().map(|(_, k)| k).collect()
    }
}

// ── 落盘 ─────────────────────────────────────────────────────────────────

type Read = crate::common::own_state::Read<Book>;

/// 第 1 版 ⇒ 第 2 版：形状不变（第 2 版只为让不认日志的旧后端读到它当「比它新」、不整份重写）。
fn v1_to_v2(v: serde_json::Value) -> Result<serde_json::Value, Said> {
    Ok(v)
}

/// 底本的声明（落点 · 版本 · 读上限照表；读不懂不覆盖）。
const DOC: Doc<Book> = backend_common::upgrade!(relay_route_core::LINEAGE_FILE, [v1_to_v2]);

/// 那一份：底本 ＋ 日志。
const LEDGER: Ledger<Book> = Ledger::with(DOC, &relay_route_core::LINEAGE_JOURNAL_FILE);

/// 读盘上那一份（底本 ＋ 日志），不经缓存：判据看盘上的就是这一口。别的读者经 [`read_cached`]。
/// 底本不在 ⇒ `Absent`（日志不认）。
pub fn read_at(path: &Path) -> Read {
    DISK_LOADS.with(|n| n.set(n.get() + 1));
    match LEDGER.load(path, None) {
        Ok(l) if l.has_base() => Read::Present(Book::clone(&l.book)),
        Ok(_) => Read::Absent,
        Err(e) => Read::Unreadable(e),
    }
}

/// ★ 读者那一口（隐藏判定 · 上游描述）：照路径共用一份缓存，盘上两份的戳没动 ⇒ 不读盘。
/// 底本不在 ⇒ `Absent`；读不懂 ⇒ `Unreadable`（戳没动就交上一回那一句，不再读）。
pub fn read_cached(path: &Path) -> Read {
    LineageStore::shared(path).read()
}

thread_local! {
    static DISK_LOADS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 本线程里血缘真去读盘的次数（[`read_at`] 每次都算；[`read_cached`] 只算戳变了的那几回；判据数它，生产不看：
/// 本包的判据与账号那一包的判据经 `test-support` 读）。
#[cfg(any(test, feature = "test-support"))]
pub fn disk_loads() -> u64 {
    DISK_LOADS.with(std::cell::Cell::get)
}

/// 盘上那一份 ＋ 一份缓存（盘上的戳变了才重读）。`path = None` ⇒ 家推不出来，只在内存里。
pub struct LineageStore {
    path: Option<PathBuf>,
    cache: Mutex<Cached>,
}

/// 两份（底本 · 日志）的戳。
type Stamps = (Option<Stamp>, Option<Stamp>);

/// 缓存：上一回读到的那一份（连读到哪了）· 读不懂的那一回两份的戳与那一句（没再动 ⇒ 不再读、不再报、不再写）。
#[derive(Default)]
struct Cached {
    loaded: Loaded<Book>,
    failed: Option<(Stamps, Said)>,
}

impl LineageStore {
    pub fn at(path: Option<PathBuf>) -> Self {
        Self {
            path,
            cache: Mutex::new(Cached::default()),
        }
    }

    /// 这个路径在本进程里共用的那一份（读者都经它）。
    pub fn shared(path: &Path) -> Arc<LineageStore> {
        static ALL: OnceLock<Mutex<HashMap<PathBuf, Arc<LineageStore>>>> = OnceLock::new();
        let mut all = ALL
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        Arc::clone(
            all.entry(path.to_path_buf())
                .or_insert_with(|| Arc::new(LineageStore::at(Some(path.to_path_buf())))),
        )
    }

    /// 照盘上刷新缓存：两份的戳没动 ⇒ 不读盘；读不懂 ⇒ `Err`（第二格真 ＝ 这一回才读出来的；戳不变的下几回交同一句、不再读）。
    fn refresh(g: &mut Cached, p: &Path) -> Result<(), (Said, bool)> {
        let st: Stamps = (Ro::stamp(p), Ro::stamp(&LEDGER.journal_of(p)));
        if let Some((at, said)) = &g.failed {
            if *at == st {
                return Err((said.clone(), false));
            }
        }
        if g.failed.is_none() && g.loaded.stamps() == st {
            return Ok(());
        }
        DISK_LOADS.with(|n| n.set(n.get() + 1));
        let prev = g.failed.is_none().then_some(&g.loaded);
        match LEDGER.load(p, prev) {
            Ok(l) => {
                g.loaded = l;
                g.failed = None;
                Ok(())
            }
            Err(e) => {
                g.loaded = Loaded::default();
                g.failed = Some((st, e.clone()));
                Err((e, true))
            }
        }
    }

    /// 读者那一口（[`read_cached`]）。
    fn read(&self) -> Read {
        let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let Some(p) = self.path.as_deref() else {
            return Read::Present(Book::clone(&g.loaded.book));
        };
        match Self::refresh(&mut g, p) {
            Ok(()) if g.loaded.has_base() => Read::Present(Book::clone(&g.loaded.book)),
            Ok(()) => Read::Absent,
            Err((e, _)) => Read::Unreadable(e),
        }
    }

    /// 此刻那一份 ＋ 盘上那一份读不读得懂。读不懂在重读那一下说一次（戳不变就不再读、不再说）。
    fn current(&self) -> (Arc<Book>, bool) {
        let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let Some(p) = self.path.as_deref() else {
            return (Arc::clone(&g.loaded.book), false);
        };
        match Self::refresh(&mut g, p) {
            Ok(()) => (Arc::clone(&g.loaded.book), false),
            Err((e, fresh)) => {
                if fresh {
                    let said =
                        e.wrap(|said| copy_text("beLineage.write.unreadable", &[("said", said)]));
                    tracing::warn!("[lineage] {}", said.logged());
                }
                (Arc::new(Book::default()), true)
            }
        }
    }

    /// 一发请求被看见。先按缓存判有没有新事实，有才拿锁读盘再判一次、往日志追加。写不成只出声，不影响这一发（血缘不是请求的前提）。
    /// 盘上那一份读不懂 ⇒ 不写（反正不覆盖），也就不每发拿一次锁、读一遍盘、报一行；戳变了再看。
    /// 外面只经 [`relay_saw`] 进来。
    fn saw(&self, own: &Own, origin: Option<Origin<'_>>, sid: &str, agent: &str, now: u64) {
        if origin.is_none() || sid.is_empty() {
            return;
        }
        let (book, unreadable) = self.current();
        if unreadable || book.changes(origin, sid, agent, now).is_empty() {
            return;
        }
        let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if self.path.is_none() {
            Arc::make_mut(&mut g.loaded.book).saw(origin, sid, agent, now);
            return;
        }
        let prev = g.loaded.clone();
        match write_locked(own, &prev, |b| b.changes(origin, sid, agent, now)) {
            Ok(after) => g.loaded = after,
            Err(e) => tracing::warn!("[lineage] {}", e.logged()),
        }
    }
}

/// **唯一的写口**（门是上游选择对中转的那个口）：中转那一路每一发认一次「谁起的谁」。
pub fn relay_saw(
    store: &LineageStore,
    own: &Own,
    origin: Option<Origin<'_>>,
    sid: &str,
    agent: &str,
    now: u64,
) {
    store.saw(own, origin, sid, agent, now);
}

/// 数据目录那一根（建好）与它的锁。
fn locked_dir(own: &Own) -> Result<(OwnPath, OwnLock), Said> {
    let dir = own
        .root()
        .ok_or_else(|| Said::from(copy_text("beOwnState.path.noHome", &[])))?;
    own.ensure_dir(&dir).map_err(|e| {
        Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    let held = own.lock(&dir)?;
    Ok((dir, held))
}

/// 锁里读 → 照改动追加（经 `Own`，数据目录那一根）：落点是数据目录底下的 [`FILE_NAME`] 与它旁边的日志。
fn write_locked(
    own: &Own,
    prev: &Loaded<Book>,
    f: impl FnOnce(&Book) -> Vec<Change>,
) -> Result<Loaded<Book>, Said> {
    let (dir, held) = locked_dir(own)?;
    let ((), after, _) = LEDGER
        .change(own, &dir, &held, Some(prev), |b| ((), f(b)))
        .map_err(|e| e.wrap(|said| copy_text("beLineage.write.unreadable", &[("said", said)])))?;
    Ok(after)
}

/// ★ 常驻起来那一下（读不变成写）：底本是读得懂的旧版 ⇒ 锁里连日志一起读成此刻那一份、整份写成这一版一次
/// （原文照字节留成 `.v<N>`、删日志）。没有 · 已是这一版 ⇒ 不写；读不懂 ⇒ `Err`、不写。回写了没有。
/// 不看版本的更早的后端会把第 2 版读成自己那一份、整份写回不带版本的（即第 1 版），日志里的行因此指纹对不上：
/// 那几行由 `replace` 压实前交给 [`Fold::take_stray`]（`Book` 只补缺的，见那一处）。
pub fn upgrade_on_start(own: &Own) -> Result<bool, Said> {
    let file = own.path(FILE_NAME)?;
    let path = file.as_path();
    if DOC.behind(path).is_none() {
        return Ok(false);
    }
    let (dir, held) = locked_dir(own)?;
    // 锁里再看一眼：等锁那一会儿别的进程可能已写回。
    if DOC.behind(path).is_none() {
        return Ok(false);
    }
    let cur = LEDGER
        .load(path, None)
        .map_err(|e| e.wrap(|said| copy_text("beLineage.write.unreadable", &[("said", said)])))?;
    LEDGER.replace(own, &dir, &held, Book::clone(&cur.book))?;
    Ok(true)
}

impl Book {
    /// 只补缺的：来处还没绑 ⇒ 绑；会话还没有父 ⇒ 记；别的（刷新时刻 · 清旧）不补。
    fn fill(&mut self, c: Change) {
        let missing = match &c {
            Change::Bind { origin, .. } => !self.origins.contains_key(origin),
            Change::Parent { sid, .. } => !self.parents.contains_key(sid),
            _ => false,
        };
        if missing {
            self.apply(c);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/lineage_tests.rs"]
mod tests;
