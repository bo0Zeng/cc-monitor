//! 保鲜的另一半：只给「用户正在浏览的那几个目录」挂 `inotify`。
//!
//! 全挂挂不住：`inotify` 一个 watch 盯一个目录，每用户上限（几十万）撑不住整个 home；全文件系统监听非特权拿不到
//! （`fanotify_init(2)`：非特权用户不许用 `FAN_MARK_MOUNT` / `FAN_MARK_FILESYSTEM`；后端以用户身份经 SSH 起）。
//! ⇒ 眼前那一块（用户正在看的几十个目录）由本模块盯着、秒级；别处由 `super::index::REWALK_INTERVAL_SECS` 那一档收敛。
//!
//! # 事件进来之后：重列那一个目录，不碰别人
//!
//! 一个目录里有动静 ⇒ 把那一个目录重列一遍，结果放进 [`overlay_snapshot`] 那份小表；查询时 overlay 里那几个目录的直接子项
//! 盖掉大索引里的对应条目（`super::index::find` 里那一句 `supersedes`）。不直接改那块大 blob：在中间插一条要搬 O(n) 字节；
//! overlay 的大小跟着用户在看什么走，不跟着盘的大小走。
//!
//! 代价都有上界：重列（读盘）在名单的锁外；一个目录至多收 [`MAX_DIR_CHILDREN`] 项，多了那个目录照大索引答；
//! overlay 名单一变拼一次（子项只数引用），查询取它只拿一个引用；判一条被不被盖住按父目录查一次表。
//!
//! # 买不到的
//!
//! - 只盯直接子项（`NonRecursive`）：浏览目录底下那棵子树里新建的东西仍然等重走那一档。
//! - 子项多过 [`MAX_DIR_CHILDREN`] 的目录：watch 照挂、动静照推，搜它里面的名字等重走那一档。
//! - watch 绑在 inode 上，不绑路径：浏览的目录被删掉再重建成同名的新 inode，watch 留在旧 inode 上，直到下一次 [`set_browsing`]。
//! - 事件可能丢（内核队列溢出、`IN_Q_OVERFLOW`）：溢出时不知道自己漏了什么，兜底仍然是重走那一档。
//! - 平台不对等：Linux `inotify` · Windows `ReadDirectoryChangesW` · macOS `FSEvents` 的语义（合并、延迟、丢事件的条件）不是一件事，
//!   Windows · macOS 两格没实测。

use crate::platform::fs::Ro;
use copy_core::{Discard, Why};
use std::path::{Path, PathBuf};

/// 同时挂着的 watch 上限。64 相对每用户上限（默认 262 144）是 1/4096；判据用绝对量比（`64 * 4096 <= 262144`），
/// 不写成百分比（`max_user_watches` 是个可以被管理员改小的整数）。
pub const MAX_BROWSE_WATCHES: usize = 64;

/// 一个被盯着的目录重列出来最多收几项进 overlay；多过它 ⇒ 那个目录不进 overlay、照大索引答（`warn!` 说出目录与项数）。
/// overlay 至多 `MAX_BROWSE_WATCHES × MAX_DIR_CHILDREN` 条，每趟查询都要走一遍它。
pub const MAX_DIR_CHILDREN: usize = 4096;

/// 一个目录的直接子项（全路径原始字节 ＋ 类型字节，按字节排好）。
type Children = Vec<(Vec<u8>, u8)>;

/// 一个被盯着的目录，以及它**最近一次重列**出来的直接子项。子项用 `Arc` 存：取 overlay 只数引用、不复制。
#[derive(Clone)]
pub(super) struct Watched {
    dir: Vec<u8>,
    children: std::sync::Arc<Children>,
    /// 这个目录的子项由 overlay 说话（盖掉大索引里的）。子项多过 [`MAX_DIR_CHILDREN`] ⇒ 假，照大索引答。
    covers: bool,
}

impl Watched {
    fn new(dir: Vec<u8>, listing: Listing) -> Self {
        let (children, covers) = match listing {
            Listing::Listed(c) => (c, true),
            // 打不开：照旧记成空的、照旧盖（`list_dir` 已出声）。
            Listing::Unlisted => (Vec::new(), true),
            Listing::TooMany => (Vec::new(), false),
        };
        Self {
            dir,
            children: std::sync::Arc::new(children),
            covers,
        }
    }
}

/// 盯着的那几个目录 ＋ 照它们拼好的那一份 overlay（名单一变就重拼一次；取的人只拿走一个引用）。
pub(super) struct WatchList {
    pub(super) dirs: Vec<Watched>,
    /// 还没拼过 ⇒ `None`（取的人拿一份空的）。
    pub(super) overlay: Option<std::sync::Arc<OverlayInner>>,
}

impl WatchList {
    const fn new() -> Self {
        Self {
            dirs: Vec::new(),
            overlay: None,
        }
    }

    /// 名单变了 ⇒ 重拼 overlay：只拷目录名（至多 [`MAX_BROWSE_WATCHES`] 个）与子项的引用。
    fn republish(&mut self) {
        self.overlay = Some(std::sync::Arc::new(OverlayInner {
            covering: self
                .dirs
                .iter()
                .filter(|w| w.covers)
                .map(|w| w.dir.clone())
                .collect(),
            lists: self.dirs.iter().map(|w| w.children.clone()).collect(),
        }));
    }
}

/// 眼下盯着的那几个目录。**进程里只有这一份。**
pub(super) static WATCHED: std::sync::RwLock<WatchList> = std::sync::RwLock::new(WatchList::new());

#[derive(Default)]
pub(super) struct OverlayInner {
    /// 子项由 overlay 说话的那几个目录（按父目录查）。
    covering: std::collections::HashSet<Vec<u8>>,
    lists: Vec<std::sync::Arc<Children>>,
}

/// 查询时拿的那一份 overlay（只读快照；同一版名单取几次都是同一份）。
pub struct Overlay(std::sync::Arc<OverlayInner>);

impl Overlay {
    /// 大索引里这一条，是不是已经被 overlay 里某个目录的重列结果盖掉了：它的父目录（最后一个分隔符之前那一段）在 overlay 里。
    /// 与 [`super::raw::is_direct_child`] 同一个判法（两种分隔符都认 · 末尾带分隔符的不算 · 父目录不能是空），只是按父目录查一次表。
    pub fn supersedes(&self, entry: &[u8]) -> bool {
        let Some(p) = entry.iter().rposition(|&c| c == b'/' || c == b'\\') else {
            return false;
        };
        if p == 0 || p + 1 == entry.len() {
            return false;
        }
        self.0.covering.contains(&entry[..p])
    }

    /// overlay 自己那些条目（路径 ＋ 类型字节）。
    pub fn iter(&self) -> impl Iterator<Item = (&[u8], u8)> + '_ {
        self.0
            .lists
            .iter()
            .flat_map(|l| l.iter())
            .map(|(c, k)| (c.as_slice(), *k))
    }
}

/// 取一份 overlay 快照。
pub fn overlay_snapshot() -> Overlay {
    let shared = WATCHED.read().ok().and_then(|g| g.overlay.clone());
    Overlay(shared.unwrap_or_default())
}

pub fn watched_count() -> usize {
    WATCHED.read().map(|g| g.dirs.len()).unwrap_or(0)
}

/// 重列一个目录的结果。
enum Listing {
    Listed(Children),
    /// 打不开（已 `warn!` 哪个目录 · 原因）。
    Unlisted,
    /// 子项多过 [`MAX_DIR_CHILDREN`]（已 `warn!` 哪个目录 · 一共几项）。
    TooMany,
}

/// 列一个目录的直接子项。打不开 ⇒ [`Listing::Unlisted`]；多过 [`MAX_DIR_CHILDREN`] ⇒ [`Listing::TooMany`]（都记一条 warn：哪个目录 · 为什么）。
/// 不在名单的锁里调（它读盘）。
///
/// ⚠ 它**不递归**、不跟 symlink、不 `stat` —— 只要名字与目录项自带的类型。
fn list_dir(dir: &Path) -> Listing {
    let rd = match Ro::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            tracing::warn!(target: "browse_watch", dir = ?dir, reason = %e, "watched dir not listed; kept as empty");
            return Listing::Unlisted;
        }
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        if out.len() == MAX_DIR_CHILDREN {
            // 数到多一个就停（不把大目录数完）。
            let at_least = MAX_DIR_CHILDREN + 1;
            tracing::warn!(target: "browse_watch", dir = ?dir, children_at_least = at_least, cap = MAX_DIR_CHILDREN, "watched dir has more children than the overlay takes; answered from the index");
            return Listing::TooMany;
        }
        let kind = e
            .file_type()
            .map(|t| super::query::kind_of(t.is_dir(), t.is_symlink(), t.is_file()))
            .unwrap_or(super::query::KIND_OTHER);
        out.push((super::raw::path_bytes(&e.path()).to_vec(), kind));
    }
    out.sort();
    Listing::Listed(out)
}

/// 一次 [`set_browsing`] 的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    /// 本次新挂上的。
    pub added: usize,
    /// 本次卸掉的（用户不再看它了）。
    pub removed: usize,
    /// 超过 [`MAX_BROWSE_WATCHES`] 被**拒掉**的。
    ///
    /// 🔴 它必须是个数、必须回给调用方：静默截断会让「这个目录我明明在看、
    /// 新建的文件却要 5 分钟才出现」变成一个查不出原因的现象。
    pub rejected: usize,
}

/// 每条连接交来的名单（连接号 → 那几个目录）：盯的是它们的并集。一条连接换自己那一份不动别人的；连接断了摘掉它那份（[`leave`]）。
static LISTS: std::sync::Mutex<std::collections::BTreeMap<u64, Vec<Vec<u8>>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// 一条连接换它那一份「用户正在浏览的目录」（整份；空 ＝ 它什么都不看了）。盯的是各条连接名单的并集，**差分**：新增的挂上、
/// 谁都不看了的卸掉；回数说的是并集那一份。
///
/// 并集超过上限的部分**拒掉并报数**（见 [`Applied::rejected`]），不静默丢。
pub fn set_browsing(conn: u64, dirs: &[PathBuf]) -> Applied {
    let mut mine: Vec<Vec<u8>> = Vec::new();
    for d in dirs {
        let bytes = super::raw::path_bytes(d).to_vec();
        if !mine.contains(&bytes) {
            mine.push(bytes);
        }
    }
    let mut lists = LISTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if mine.is_empty() {
        lists.remove(&conn);
    } else {
        lists.insert(conn, mine);
    }
    let all: Vec<Vec<u8>> = lists.values().flatten().cloned().collect();
    // 名单的锁攥到换完：两条连接同时换，后算出并集的那一趟不会被先算出的旧并集盖掉
    //（换的那一趟在锁外读盘，只挡别的换名单，不挡查询与事件）。
    let applied = watch_union(&all);
    drop(lists);
    applied
}

/// 一条连接断了：摘掉它那一份名单（别的连接也交了的目录照旧盯着），让监听器跟上。
pub fn leave(conn: u64) {
    let removed = LISTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&conn)
        .is_some();
    if removed {
        set_browsing(conn, &[]);
        keep_watching();
    }
}

/// 盯着的那一份换成这几个目录（去重、按先后截到上限）。
fn watch_union(all: &[Vec<u8>]) -> Applied {
    let mut keep: Vec<Vec<u8>> = Vec::new();
    let mut rejected = 0usize;
    for bytes in all {
        if keep.contains(bytes) {
            continue;
        }
        if keep.len() >= MAX_BROWSE_WATCHES {
            rejected += 1;
            continue;
        }
        keep.push(bytes.clone());
    }

    // 新来的那几个先在锁外列好（读盘）；锁里只换名单。
    let known: Vec<Vec<u8>> = WATCHED
        .read()
        .map(|g| g.dirs.iter().map(|w| w.dir.clone()).collect())
        .unwrap_or_default();
    let mut fresh: Vec<(Vec<u8>, Listing)> = keep
        .iter()
        .filter(|d| !known.contains(d))
        .map(|d| (d.clone(), list_dir(&super::raw::to_path_buf(d))))
        .collect();
    let Ok(mut g) = WATCHED.write() else {
        return Applied {
            added: 0,
            removed: 0,
            rejected,
        };
    };
    let removed = g.dirs.iter().filter(|w| !keep.contains(&w.dir)).count();
    let mut added = 0usize;
    let mut next: Vec<Watched> = Vec::new();
    for dir in keep {
        if let Some(old) = g.dirs.iter().find(|w| w.dir == dir) {
            next.push(old.clone());
            continue;
        }
        added += 1;
        let listing = match fresh.iter().position(|(d, _)| *d == dir) {
            Some(i) => fresh.swap_remove(i).1,
            // 锁外看的时候它还在名单上、这会儿被别的一趟摘了：少见，就在锁里列。
            None => list_dir(&super::raw::to_path_buf(&dir)),
        };
        next.push(Watched::new(dir, listing));
    }
    g.dirs = next;
    g.republish();
    Applied {
        added,
        removed,
        rejected,
    }
}

/// 一个被盯着的目录里有动静了 ⇒ **重列那一个**。
///
/// 返回 `true` = 这个目录在名单上、已经重列过（并说一声：[`dir_changes`]）。`false` = 不在名单上（事件与我们无关）。
pub fn on_change(dir_bytes: &[u8]) -> bool {
    on_change_with(dir_bytes, list_dir)
}

/// [`on_change`] 的本体，列目录的口由调用方给（判据看它列的时候名单的锁空不空着）。
/// 列（读盘）在锁外；列完再拿写锁换上那一项 —— 这中间它被摘了 ⇒ 当不在名单上。
fn on_change_with(dir_bytes: &[u8], list: impl Fn(&Path) -> Listing) -> bool {
    let watched = WATCHED
        .read()
        .is_ok_and(|g| g.dirs.iter().any(|w| w.dir == dir_bytes));
    if !watched {
        return false;
    }
    let listing = list(&super::raw::to_path_buf(dir_bytes));
    let Ok(mut g) = WATCHED.write() else {
        return false;
    };
    let Some(i) = g.dirs.iter().position(|w| w.dir == dir_bytes) else {
        return false;
    };
    g.dirs[i] = Watched::new(dir_bytes.to_vec(), listing);
    g.republish();
    drop(g);
    // 此刻没有流连接订它 ⇒ 发不出是正常的，目录在盘上，窗口重问就有
    dir_changes()
        .send(cmd_wire::files::WirePath(dir_bytes.to_vec()).key())
        .discard(Why::NotAnError);
    true
}

/// 盯着的某个目录有了动静、重列过 ⇒ 那个目录（[`cmd_wire::files::WirePath::key`]；流的 tap 订它推 `changed {files_dir, key}`）。
pub(crate) fn dir_changes() -> &'static tokio::sync::broadcast::Sender<String> {
    static TX: std::sync::OnceLock<tokio::sync::broadcast::Sender<String>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel::<String>(64).0)
}

/// 事件里那个路径属于名单上哪个目录 —— 事件给的可能是**目录本身**，
/// 也可能是它的某个直接子项。
pub fn dir_for_event(path_bytes: &[u8]) -> Option<Vec<u8>> {
    let g = WATCHED.read().ok()?;
    g.dirs
        .iter()
        .find(|w| w.dir == path_bytes || super::raw::is_direct_child(path_bytes, &w.dir))
        .map(|w| w.dir.clone())
}
// ══════════════════════ 真的挂上去那一跳 ══════════════════════

/// 一个活着的监听器（盯盘原语 [`crate::platform::watch_file`] 那一份）。它一被丢掉，watch 就跟着没了 —— 调用方要拿住它。
///
/// 一个时间窗都不传：去抖器要传时间窗，而零定时器护栏把秒级 `Duration` 构造钉成恰好等于登记表条数
/// （`clippy.toml` 的 `disallowed-methods`，就地放行）。原语把一阵动静并成一次回调；同一阵里同一个目录只重列一次（一次 `read_dir`，与盘的大小无关）。
pub struct BrowseWatcher {
    inner: crate::platform::watch_file::Watching,
}

impl BrowseWatcher {
    /// 起一个监听器（名单空着，[`Self::sync`] 再挂）。有动静 ⇒ 动过的路径各归到名单上的目录、每个目录调一次 [`on_change`]。
    ///
    /// ⚠ 回调跑在原语收的那条线程上（那条线程**不在** `no_timer_guard` 的人群里 ——
    /// 人群按「本 crate `src/` 的源码文本」画，同 `observe/watcher.rs` 那条已登记的先例）。
    pub fn start() -> Result<Self, String> {
        let inner = crate::platform::watch_file::watch(
            &[],
            |_| true,
            "browse-watch",
            |paths| {
                let mut dirs: Vec<Vec<u8>> = Vec::new();
                for p in paths {
                    if let Some(dir) = dir_for_event(super::raw::path_bytes(p)) {
                        if !dirs.contains(&dir) {
                            dirs.push(dir);
                        }
                    }
                }
                for d in dirs {
                    on_change(&d);
                }
            },
        )?;
        Ok(Self { inner })
    }

    /// 〔「要有人在后端进程里长期持有那个监听器」〕**跟着名单走**：
    /// 名单上新来的挂上、离开的卸掉（留下的那几个不重挂）。
    /// 返回 `(此刻真挂着的个数, 这一趟挂不上的逐条原因)`。卸不掉的不算失败（那个目录多半已经没了）。
    pub fn sync(&mut self) -> (usize, Vec<String>) {
        let want: Vec<crate::platform::watch_file::Dir> = match WATCHED.read() {
            Ok(g) => g
                .dirs
                .iter()
                .map(|w| (super::raw::to_path_buf(&w.dir), false))
                .collect(),
            Err(_) => Vec::new(),
        };
        let failures = self.inner.rearm(&want);
        (self.inner.armed(), failures)
    }
}

/// **进程里那一个监听器**（第一次 [`keep_watching`] 时起，此后一直持有 —— 它一被丢掉 watch 就没了）。
static LIVE: std::sync::Mutex<Option<BrowseWatcher>> = std::sync::Mutex::new(None);

/// 一趟 [`keep_watching`] 的读数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watching {
    /// 此刻真挂着 `inotify`（或那个平台的对应物）的目录数。
    pub watching: usize,
    /// 这一趟没挂上的条数（名单上登记了、当场重列过，但**不会**跟着新）。
    pub failed: usize,
    /// 第一条挂不上的原因（监听器本身起不来也落这里）。`None` ＝ 都挂上了。
    pub error: Option<String>,
}

/// 〔仍开着第一条〕让进程里那一个监听器跟上此刻的名单（[`set_browsing`] 之后调）。
///
/// 监听器起不来（例如 `inotify` 实例数到顶）⇒ `watching: 0`、`error` 说原因，下一趟再试 —— 不静默。
/// ⚠ 买不到的与本模块头注同：watch 绑 inode 不绑路径 · 内核队列溢出 · 非 Linux 平台没量。
pub fn keep_watching() -> Watching {
    let Ok(mut g) = LIVE.lock() else {
        return Watching {
            watching: 0,
            failed: 0,
            error: Some("watcher lock poisoned".to_string()),
        };
    };
    if g.is_none() {
        match BrowseWatcher::start() {
            Ok(w) => *g = Some(w),
            Err(e) => {
                return Watching {
                    watching: 0,
                    failed: watched_count(),
                    error: Some(e),
                }
            }
        }
    }
    let w = g.as_mut().expect("刚放进去");
    let (watching, failures) = w.sync();
    Watching {
        watching,
        failed: failures.len(),
        error: failures.into_iter().next(),
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/files/browse_watch_tests.rs"]
mod tests;
