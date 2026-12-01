//! **大记录的骨架落盘**：一份记录扫过一遍得出的东西存在数据目录的 `cache/skeleton/` 底下，
//! 后端重启 · 重连 · 冷开时照它接着读，不再整份重来。
//!
//! - 一份记录一个文件，写者只有冷开扫描图（[`crate::observe::record_scan`]：行起点 · 骨架索引 · 用户输入 · 轮次 ·
//!   还没收尾那一轮的扫描状态 · 事实 · 链索引 · 说到子运行的那几行说了什么（不是原文）· 最后一件说了的活动）；实时跟读（[`crate::observe::watcher`]）
//!   起步时照它接着读，不另落一份。
//! - 键 ＝ 路径 ＋ 长度 ＋ 修改时刻 ＋ 游标前 [`WITNESS`] 字节的见证（[`Mark`]）：
//!   长度与修改时刻都没变 ⇒ 不开文件（读 0 字节）；变长 ⇒ 读见证、对得上就从游标接着读（读 追加的 ＋ 见证）；其余 ⇒ 整份重扫。
//! - 格式带版本号（[`VERSION`]），认不出 · 解析不了 · 路径对不上 ⇒ 当没有，整份重扫（不迁移）。
//! - 只给大记录落（[`MIN_LEN`] 起）；落完收拾：每 [`SWEEP_EVERY`] 份清一回记录已不在的那几份，份数超了 [`MAX_FILES`] ·
//!   总字节超了 [`SKELETON_MAX_BYTES`] ⇒ 删最久没写的那些（刚落的不删）。它是从记录推出来的缓存：
//!   删了能从记录重建，足迹里归「能重建」一类（`relay_route_core::SKELETON_DIR_REL`）。
//! - 写只经 [`Own`]：建目录 · 拿目录锁 · 原子写（流式）· 删文件。
//! - **按块读写**：写的时候边序列化边往盘上流（缓冲一块 [`READ_BLOCK`]），每过一块在两项之间插一个换行（JSON 允许）⇒ 文件是一行行
//!   不长于约一块的；读的时候流式读（`own_state::Doc::read_stream`）、边读边解析 ⇒ 手里不再有整份原文，峰值 ≈ 一块缓冲 ＋ 解出来的那份结构。
//! - **键是规范化之后的路径**（[`crate::common::fence::real_path`]）：预读那一路拿的是走出来的路径（可能经符号链接），冷开扫描图拿的是
//!   围栏放行之后的路径 —— 同一份记录两种写法落到同一个键上，实时跟读起步时按这个键找得到冷开扫描图落的那一份。

use crate::common::append_read::READ_BLOCK;
use crate::platform::fs::{Own, OwnPath, Ro};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// 格式版本：骨架里任何一样的形状变了就在表里（`relay_route_core::SKELETON_FILE`）加一（旧的那几份读出来版本对不上 ⇒ 整份重扫、覆盖）。
pub(crate) const VERSION: u32 = DOC.version();

/// 见证多长：游标前这么多字节（续读核「游标之前没被改写」的那一段，watcher 的续读指纹也是这个数）。
pub(crate) const WITNESS: u64 = 64;

/// 多大的记录才落骨架（小记录整份读一遍比读骨架还快）。
pub(crate) const MIN_LEN: u64 = 1 << 20;

/// 目录里至多留几份 · 多少字节（超了删最久没写的）：取声明表骨架那一行的保留格（总量上限）。
const LIMITS: (usize, u64) = match relay_route_core::SKELETON_FILE.row.retain {
    relay_route_core::Retain::Total { bytes, files } => (files, bytes),
    _ => panic!("骨架那一行的保留要写成总量上限"),
};

/// 目录里至多留几份（[`LIMITS`]）。
pub(crate) const MAX_FILES: usize = LIMITS.0;

/// 目录里至多留多少字节（[`LIMITS`]）。
pub(crate) const SKELETON_MAX_BYTES: u64 = LIMITS.1;

/// 每落几份清一回「记录已不在」的那几份（清要开每一份读开头那一截；头一回落的时候必清）。
pub(crate) const SWEEP_EVERY: u32 = 32;

/// 认键路径读一份骨架开头多少字节（顶层 `version` · `path` 在最前）。
const HEAD_BYTES: u64 = 64 << 10;

/// 一份骨架：缓存（读不出来 · 版本或路径对不上 ⇒ 当没有，照记录整份重扫；落点 · 版本 · 读上限照表）。
/// 各份读成哪一形由 [`Skeletons::load`] 的调用方定；流式读写不经读写口的 `Value`，顶层 `version` 自己核。
const DOC: crate::common::own_state::Doc<serde_json::Value> =
    crate::common::own_state::Doc::of(&relay_route_core::SKELETON_FILE);

/// 一份骨架记的「读到哪了」：那一刻的长度 · 修改时刻 · 游标（最后一个整行之后）· 游标前那几个字节。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mark {
    pub(crate) len: u64,
    /// 修改时刻（自纪元起的纳秒）；问不到 ⇒ 缺（下一次就不算「没变」）。
    pub(crate) mtime: Option<u128>,
    pub(crate) cursor: u64,
    pub(crate) witness: Vec<u8>,
}

/// 此刻那份文件跟骨架比。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// 长度与修改时刻都没变：照骨架，不读。
    Same,
    /// 变长了：读见证，对得上就从游标接着读。
    Grown,
    /// 变短 · 同长改写 · 问不到修改时刻：整份重扫。
    Changed,
}

/// 修改时刻（纳秒）。
pub(crate) fn mtime_of(m: &crate::platform::fs::Metadata) -> Option<u128> {
    m.modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos())
}

impl Mark {
    pub(crate) fn look(&self, len: u64, mtime: Option<u128>) -> Look {
        if len == self.len && mtime.is_some() && mtime == self.mtime {
            Look::Same
        } else if len > self.len && self.cursor <= self.len {
            Look::Grown
        } else {
            Look::Changed
        }
    }
}

/// 盘上一份：版本 ＋ 路径（摘要撞了也认得出）＋ 那一样。
#[derive(Serialize, Deserialize)]
struct File<T> {
    version: u32,
    path: String,
    body: T,
}

/// 骨架的家（数据目录底下 `cache/skeleton/`）＋ 多大才落。克隆便宜。
#[derive(Clone, Debug)]
pub struct Skeletons {
    own: Own,
    min_len: u64,
    /// 目录总字节上限（[`SKELETON_MAX_BYTES`]；判据经测试模块里的 `bounded` 换小）。
    max_bytes: u64,
    /// 每落几份清一回记录已不在的（[`SWEEP_EVERY`]）。
    sweep_every: u32,
    /// 落过几份（克隆共用一个数）：第 1 · 1＋n · 1＋2n … 份落完清一回。
    stores: Arc<AtomicU32>,
}

/// 整台那一份（启动入口装：[`install`]）。冷开扫描图（全进程一份）经它找家。
static INSTALLED: OnceLock<Skeletons> = OnceLock::new();

/// 启动时装一次（拿启动时造的写句柄）。
pub fn install(own: &Own) {
    if INSTALLED.set(Skeletons::new(own.clone())).is_err() {
        tracing::debug!("skeleton home already installed; keeping the first one");
    }
}

pub(crate) fn installed() -> Option<&'static Skeletons> {
    INSTALLED.get()
}

/// 目录相对数据目录的那一截（契约常量相对家目录、以 `.cc-monitor/` 打头）。
fn dir_rel() -> &'static str {
    relay_route_core::SKELETON_DIR_REL
        .strip_prefix(".cc-monitor/")
        .unwrap_or(relay_route_core::SKELETON_DIR_REL)
}

/// 路径的摘要（两遍 FNV-1a 64，不同起点）：文件名用，跨版本稳定。
fn digest(path: &Path) -> String {
    let b = path.as_os_str().as_encoded_bytes();
    format!(
        "{:016x}{:016x}",
        cmd_wire::fnv::fnv1a64(b),
        cmd_wire::fnv::fnv1a64_from(0x6c62_272e_07bb_0142, b)
    )
}

impl Skeletons {
    pub(crate) fn new(own: Own) -> Self {
        Self::at(own, MIN_LEN)
    }

    /// 判据用：门槛另给（夹具的记录小）。
    pub fn at(own: Own, min_len: u64) -> Self {
        Skeletons {
            own,
            min_len,
            max_bytes: SKELETON_MAX_BYTES,
            sweep_every: SWEEP_EVERY,
            stores: Default::default(),
        }
    }

    /// 上一次落盘时读到 `stored`，之后读进来多少才再落一份（实时回写的门槛：落一份是整份重写，按长度的四分之一摊开 ⇒ 写的总量是读的常数倍）。
    pub(crate) fn rewrite_after(&self, stored: u64) -> u64 {
        self.min_len.max(stored / 4)
    }

    /// 这么长的记录落不落。
    pub(crate) fn wants(&self, len: u64) -> bool {
        len >= self.min_len
    }

    fn dir(&self) -> Option<OwnPath> {
        self.own.path(dir_rel()).ok()
    }

    fn file(&self, key: &Path) -> Option<OwnPath> {
        self.dir()?.join(&format!("{}.json", digest(key))).ok()
    }

    /// 盘上有没有 `path` 那一份（只看在不在，不读：版本或路径对不上的照样算有，读的时候才当没有）。
    pub(crate) fn has(&self, path: &Path) -> bool {
        self.file(&key_of(path))
            .is_some_and(|f| Ro::metadata(f.as_path()).is_ok_and(|m| m.is_file()))
    }

    /// 读 `path` 那一份。没有 · 读不出 · 版本或路径对不上 ⇒ `None`。
    pub(crate) fn load<T: DeserializeOwned>(&self, path: &Path) -> Option<T> {
        let key = key_of(path);
        let f = self.file(&key)?;
        // 不在 ⇒ 没落过（不出声）；别的读不出（超了上限 · 不是文件 · 读错）· 解析不了 ⇒ 说一声是哪一份，当没有、照记录整份重扫。
        let crate::common::own_state::Read::Present(got) = DOC.read_stream(f.as_path(), decode)
        else {
            return None;
        };
        (got.version == VERSION && Path::new(&got.path) == key).then_some(got.body)
    }

    /// 落 `path` 那一份（整份原子写）。写不成只记一笔调试日志：缓存，下一次照记录重扫。
    pub fn store<T: Serialize>(&self, path: &Path, body: &T) {
        if let Err(e) = self.try_store(path, body) {
            tracing::debug!("skeleton for {} not stored: {e}", path.display());
        }
    }

    fn try_store<T: Serialize>(&self, path: &Path, body: &T) -> Result<(), String> {
        let dir = self.dir().ok_or("no data dir")?;
        let mut at = self.own.root().ok_or("no data dir")?;
        for seg in dir_rel().split('/') {
            at = at.join(seg).map_err(|e| e.to_string())?;
            self.own.ensure_dir(&at).map_err(|e| e.to_string())?;
        }
        let key = key_of(path);
        let file = self.file(&key).ok_or("bad name")?;
        let held = self.own.lock(&dir).map_err(|e| format!("{e:?}"))?;
        // 缓存那一档：不落盘（崩了读出半份 ⇒ 当没有，照记录重扫）。
        self.own
            .write_streamed_cache(&file, &held, |f| {
                write_lined(
                    f,
                    &File {
                        version: VERSION,
                        path: key.to_string_lossy().into_owned(),
                        body,
                    },
                )
            })
            .map_err(|e| e.to_string())?;
        self.prune(&dir, &format!("{}.json", digest(&key)));
        Ok(())
    }

    /// 拿着目录锁时收拾（`kept` ＝ 刚落的那一份的文件名，不删）：写到一半就没了的旁名（进程在原子写当中被杀留下的，`.tmp` 结尾 ——
    /// 锁在手里 ⇒ 没有别人正在写）一律删；到了清的那一回（[`SWEEP_EVERY`]）⇒ 键路径已不在的那几份删；
    /// 再照最久没写的先删，删到份数 ≤ [`MAX_FILES`]、总字节 ≤ 上限（[`SKELETON_MAX_BYTES`]）。只删本目录里的骨架文件。
    fn prune(&self, dir: &OwnPath, kept: &str) {
        let Ok(rd) = Ro::read_dir(dir.as_path()) else {
            return;
        };
        let nth = self.stores.fetch_add(1, Ordering::Relaxed);
        let sweep = nth % self.sweep_every == 0;
        let mut v: Vec<(std::time::SystemTime, String, u64)> = Vec::new();
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".tmp") {
                self.drop_file(dir, &name);
                continue;
            }
            if !name.ends_with(".json") {
                continue;
            }
            let Ok(m) = e.metadata() else {
                continue;
            };
            let gone = || dir.join(&name).is_ok_and(|p| record_gone(p.as_path()));
            if sweep && name != kept && gone() && self.drop_file(dir, &name) {
                continue;
            }
            if let Ok(t) = m.modified() {
                v.push((t, name, m.len()));
            }
        }
        v.sort();
        let mut files = v.len();
        let mut bytes: u64 = v.iter().map(|(_, _, n)| n).sum();
        for (_, name, n) in v {
            if files <= MAX_FILES && bytes <= self.max_bytes {
                break;
            }
            if name == kept {
                continue;
            }
            if self.drop_file(dir, &name) {
                files -= 1;
                bytes = bytes.saturating_sub(n);
            }
        }
    }

    /// 删本目录里的一份；回：删掉了没有（删不掉的照旧算在份数 · 字节里）。
    fn drop_file(&self, dir: &OwnPath, name: &str) -> bool {
        let Ok(p) = dir.join(name) else {
            return false;
        };
        match self.own.delete_file(&p) {
            Ok(()) => true,
            Err(e) => {
                tracing::debug!("skeleton {name} not removed: {e}");
                false
            }
        }
    }
}

/// 这一份骨架记着的那份记录已经不在了（读开头 [`HEAD_BYTES`] 认出 `path`，问它只认「没有这个文件」；
/// 读不出 · 认不出 · 问它报别的错（没权限之类）⇒ 不算不在，留着）。
fn record_gone(file: &Path) -> bool {
    let Ok(f) = Ro::open(file) else {
        return false;
    };
    let Ok(head) = cap_core::read_window(f, HEAD_BYTES) else {
        return false;
    };
    head_path(&head).is_some_and(|p| {
        Ro::symlink_metadata(&p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    })
}

/// 骨架开头那一截里顶层 `path` 那一格（写的时候 `version` · `path` 排在 `body` 之前）。
fn head_path(head: &[u8]) -> Option<std::path::PathBuf> {
    const KEY: &[u8] = b"\"path\":";
    let at = head.windows(KEY.len()).position(|w| w == KEY)? + KEY.len();
    let mut de = serde_json::Deserializer::from_slice(&head[at..]);
    String::deserialize(&mut de).ok().map(Into::into)
}

/// 从流里解一份骨架。解析器逐字节取：直接读 `dyn Read` ⇒ 每个字节一次动态调用（比解析本身还慢）；
/// 套一层定型的缓冲 ⇒ 逐字节走缓冲里那一路，往下一块（[`READ_BLOCK`]）一读，手里仍只有一块。
fn decode<T: DeserializeOwned>(
    r: &mut dyn std::io::Read,
) -> Result<File<T>, crate::common::said::Said> {
    serde_json::from_reader(std::io::BufReader::with_capacity(READ_BLOCK, r))
        .map_err(|e| crate::common::said::Said::from(e.to_string()))
}

/// 一份骨架的键：规范化之后的路径（解不开 ⇒ 原样）。
fn key_of(path: &Path) -> std::path::PathBuf {
    crate::common::fence::real_path(path).unwrap_or_else(|| path.to_path_buf())
}

/// 边序列化边写：缓冲一块，写出去的字节每过一块就在下一个数组元素 / 对象键之前插一个换行 ⇒ 文件一行行不长于约一块（按行读的工具也读得动）。
fn write_lined<T: Serialize>(f: &mut dyn std::io::Write, v: &T) -> std::io::Result<()> {
    use std::io::Write as _;
    let since = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let mut w = Counting {
        inner: std::io::BufWriter::with_capacity(READ_BLOCK, f),
        since: since.clone(),
    };
    let mut ser = serde_json::Serializer::with_formatter(&mut w, Lined { since });
    v.serialize(&mut ser).map_err(std::io::Error::other)?;
    w.inner.flush()
}

/// 数着自上一个换行起写了多少字节的写者（[`Lined`] 看它决定插不插换行）。
struct Counting<W> {
    inner: W,
    since: std::rc::Rc<std::cell::Cell<usize>>,
}

impl<W: std::io::Write> std::io::Write for Counting<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        let at = buf[..n].iter().rposition(|&b| b == b'\n');
        self.since.set(match at {
            Some(i) => n - i - 1,
            None => self.since.get() + n,
        });
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// 紧凑写法，只在两项之间、自上一个换行起过了一块时插一个换行。
struct Lined {
    since: std::rc::Rc<std::cell::Cell<usize>>,
}

impl Lined {
    fn gap<W: ?Sized + std::io::Write>(&self, w: &mut W, first: bool) -> std::io::Result<()> {
        if !first {
            w.write_all(b",")?;
        }
        if self.since.get() >= READ_BLOCK {
            w.write_all(b"\n")?;
        }
        Ok(())
    }
}

impl serde_json::ser::Formatter for Lined {
    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.gap(w, first)
    }

    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.gap(w, first)
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/observe/skeleton_tests.rs"]
pub(crate) mod tests;
