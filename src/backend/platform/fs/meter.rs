//! 存储层计量表：后端自家文件每个声明落点一格计数，只在内存、从进程起来算（不落盘、不设线、不拦）。
//!
//! - 记的口子只在存储层与数据层：[`super::Own`] 的整份写 · 缓存写 · 追加 · 写回器（没到点合掉 · 字节一样跳过）；
//!   `common::own_state` 的读 · 账本按戳命中 · 压实 · 底本字节一样不重写。模块不自己记。
//! - 一格一个落点，键照字节存（[`PathBuf`]）：路径落在登过的根（`Own` 的家里那一层 `~/.cc-monitor` 与数据目录）底下 ⇒
//!   `.cc-monitor/…`；落在声明表 `OWN_HOME_ENTRIES` 某个目录行底下的并进那一行（按会话一份的不一份一格，表不随会话数长）；
//!   不在根底下的照原路径记。
//! - 平台层不取墙钟：时刻由启动入口经 [`on_clock`] 接上后端那一只钟；没接 ⇒ 照记次数与字节、不记时刻、没有起点。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 一格：自起点（接上钟那一刻；没接 ⇒ 这张表头一回记账）以来的累计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// 整份写（原子换上去）几次 · 几字节。
    pub writes: u64,
    pub write_bytes: u64,
    /// 追加几次 · 几字节。
    pub appends: u64,
    pub append_bytes: u64,
    /// 账本压实（日志在时整份写底本、删日志）几次。
    pub compactions: u64,
    /// 落盘（`sync_all` · `sync_data`）几次。
    pub fsyncs: u64,
    /// 写回器没到点、留着等下一次合写的登记几次。
    pub merged: u64,
    /// 字节与上一回写下的一样、没写的几次。
    pub same_skipped: u64,
    /// 最后一次写（整份或追加）的时刻（unix 毫秒）；没接钟 · 没写过 ⇒ `None`。
    pub last_write_ms: Option<u64>,
    /// 读几次 · 几字节。
    pub reads: u64,
    pub read_bytes: u64,
    /// 按戳没动、直接用上一份的几次。
    pub stamp_hits: u64,
}

/// 记一笔的是哪一样。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// 整份写了 `bytes` 字节；`synced` ＝ 落了盘（状态那一档）。
    Wrote {
        bytes: u64,
        synced: bool,
    },
    /// 追加了 `bytes` 字节；`synced` ＝ 落了盘。
    Appended {
        bytes: u64,
        synced: bool,
    },
    Compacted,
    Merged,
    SameSkipped,
    Read {
        bytes: u64,
    },
    StampHit,
}

/// 计量表。进程里用的是 [`meter`] 那一张；判据可以另造一张。
pub struct Meter {
    /// 登过的根：每一个都代表 `.cc-monitor` 那一层（家里那一层 · 数据目录）。
    roots: Mutex<Vec<PathBuf>>,
    cells: Mutex<BTreeMap<PathBuf, Tally>>,
    /// 起点（unix 毫秒）：接上钟那一刻。
    since: OnceLock<u64>,
    clock: OnceLock<fn() -> u64>,
}

static METER: Meter = Meter::new();

/// 进程里那一张。
pub fn meter() -> &'static Meter {
    &METER
}

/// 启动入口接上后端那一只钟（先接的算）：起点就是这一刻。
pub fn on_clock(now_ms: fn() -> u64) {
    METER.clock(now_ms);
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Default for Meter {
    fn default() -> Self {
        Meter::new()
    }
}

impl Meter {
    pub const fn new() -> Meter {
        Meter {
            roots: Mutex::new(Vec::new()),
            cells: Mutex::new(BTreeMap::new()),
            since: OnceLock::new(),
            clock: OnceLock::new(),
        }
    }

    /// 接上钟（先接的算；起点取接上那一刻）。
    pub fn clock(&self, now_ms: fn() -> u64) {
        if self.clock.set(now_ms).is_ok() {
            self.since.get_or_init(now_ms);
        }
    }

    /// 起点（unix 毫秒）；没接钟 ⇒ `None`。
    pub fn since(&self) -> Option<u64> {
        self.since.get().copied()
    }

    /// 接上的那只钟此刻读几（unix 毫秒）；没接 ⇒ `None`。
    pub fn clock_reading(&self) -> Option<u64> {
        self.clock.get().map(|f| f())
    }

    /// 登一个代表 `.cc-monitor` 那一层的根（已登的不重登）。
    pub fn root(&self, at: &Path) {
        let mut r = locked(&self.roots);
        if !r.iter().any(|p| p == at) {
            r.push(at.to_path_buf());
        }
    }

    /// 这条路径记在哪一格（照字节，不换成字）。
    pub fn key_of(&self, path: &Path) -> PathBuf {
        let rest: Option<PathBuf> = locked(&self.roots)
            .iter()
            .filter_map(|r| path.strip_prefix(r).ok())
            .min_by_key(|rest| rest.components().count())
            .map(Path::to_path_buf);
        let Some(rest) = rest else {
            return path.to_path_buf();
        };
        let rel = Path::new(super::Own::HOME_DIR_NAME).join(rest);
        relay_route_core::OWN_HOME_ENTRIES
            .iter()
            .filter(|e| e.2)
            .map(|e| Path::new(e.1))
            .filter(|d| rel.starts_with(d) && rel.as_path() != *d)
            .max_by_key(|d| d.components().count())
            .map_or(rel.clone(), Path::to_path_buf)
    }

    /// 记一笔。
    pub fn note(&self, path: &Path, e: Event) {
        let key = self.key_of(path);
        let now = match e {
            Event::Wrote { .. } | Event::Appended { .. } => self.clock_reading(),
            _ => None,
        };
        let mut cells = locked(&self.cells);
        let t = cells.entry(key).or_default();
        match e {
            Event::Wrote { bytes, synced } => {
                t.writes += 1;
                t.write_bytes += bytes;
                t.fsyncs += u64::from(synced);
            }
            Event::Appended { bytes, synced } => {
                t.appends += 1;
                t.append_bytes += bytes;
                t.fsyncs += u64::from(synced);
            }
            Event::Compacted => t.compactions += 1,
            Event::Merged => t.merged += 1,
            Event::SameSkipped => t.same_skipped += 1,
            Event::Read { bytes } => {
                t.reads += 1;
                t.read_bytes += bytes;
            }
            Event::StampHit => t.stamp_hits += 1,
        }
        if now.is_some() {
            t.last_write_ms = now;
        }
    }

    /// 那一格此刻的数（没记过 ⇒ 全零）。
    pub fn tally(&self, path: &Path) -> Tally {
        let key = self.key_of(path);
        locked(&self.cells).get(&key).copied().unwrap_or_default()
    }

    /// 整张表（按落点的字节排）。
    pub fn table(&self) -> Vec<(PathBuf, Tally)> {
        locked(&self.cells)
            .iter()
            .map(|(k, t)| (k.clone(), *t))
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/platform/fs/meter_tests.rs"]
mod tests;
