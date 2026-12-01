//! 后端自有落盘文件的声明、读三态与编码。写经 `platform::fs::Own`（原子写的本体只住那里）；读只经这里。
//!
//! - 声明：每份落盘文件一处 [`Doc`]（落点 `rel` · 读上限 `cap` · 它是哪一种 [`Kind`] · 格式与版本），只从声明表取
//!   （[`Doc::of`] · 挂升级步的 [`upgrade!`]，表住 `relay_route_core::OWN_FILES`），住写它的那个模块；经 `Own` 写的模块都得有（判据扫）。
//! - 读：[`Doc::read`] / [`Doc::read_with`] / [`Doc::read_stream`] 交三态 —— 不在 / 读得到 / 读不出来。只读常规文件、限量读。
//!   **状态**读不出来 ⇒ `Unreadable`（调用方不覆盖、照实说出来）；**缓存**读不出来 ⇒ 当没有（`Absent`，记一行日志）。
//! - 版本（从表取的、格式是 JSON 的那几份；[`Doc::read`] · [`Doc::read_as`]）：顶层整数 `version`，缺了当 1。
//!   比声明新 ⇒ 读不出来（状态不覆盖、缓存当没有）；比下限老 ⇒ 当没有（同一份只记一行日志；要照实说的调用方经 [`Doc::read_noting_older`] 拿 [`Older`]）；
//!   中间的依次过升级步；`version` 那一格摘掉再交给 `T`。
//!   流式读写的大缓存不经 `Value`：自己核顶层 `version`，值取 [`Doc::version`]。
//! - 写：[`Doc::write`] 整份写、顶层自动带 `version`；盘上那份状态比声明新 · 在却读不懂 ⇒ 拒（与读那一侧同一句；
//!   要盖由调用方先删再写）；盖旧版 ⇒ 原文先照字节留成 `<名>.v<N>`。
//!   一类多份的那几样文件名另给：[`Doc::write_named`]。字节是 [`json_body`]（紧凑 JSON ＋ 收尾换行）。
//! - 账本型（一份大、每次只改一点的状态）：[`Ledger`] ＝ 底本（[`Doc`]）＋ 追加日志，一次变动追加一行、没变不写、攒够整份压实；
//!   只有日志一份的那一种是 [`Journal`]（行就是记录）。半行 · 压实写到一半都读得回（见各自那一处）。
//!   开着写回器的进程里追加过 ⇒ 正常退出时压成整份底本（[`Ledger::compact`]）。
//! - 缓存型（内存为主、能重算的）：[`Cached`]，模块改内存、`mark_dirty`，落盘归写回器（声明那一格的去抖 · 字节一样不写 · 退出冲刷 · 不落盘档）。
//!   缓存经 [`Doc::write`] 写的也走不落盘那一档。

use crate::common::said::Said;
use crate::platform::fs::meter::Event;
use crate::platform::fs::{Own, OwnLock, OwnPath, Ro, Stamp};
use cap_core::Cap;
use copy_core::copy_text;
use relay_route_core::{Class, Decl, Format, Shape, Timing, Upgradable};
use std::io::Read as _;
use std::marker::PhantomData;
use std::path::Path;

/// 一份落盘文件是哪一种：决定读不出来时怎么办（同声明表那一格）。
pub(crate) use relay_route_core::Kind;

/// 一步升级：第 `N` 版的原文 ⇒ 第 `N + 1` 版（纯函数）。
pub(crate) type Step = fn(serde_json::Value) -> Result<serde_json::Value, Said>;

/// 一份落盘文件的声明。`T` 是读成的那一形。
pub struct Doc<T> {
    /// 落点（家目录底下 `.cc-monitor/` 那一层起；一类多份的写成那一类的样子，如 `…/<pid>.json`；不住那一层的写成它住哪）。
    pub rel: &'static str,
    /// 读上限（字节与超了怎么办，声明表那一格）：超了当读不出来。
    pub(crate) cap: Cap,
    pub(crate) kind: Kind,
    /// 格式与版本（声明表那一格）。
    format: Format,
    /// 升级步：第 `floor + i` 版 ⇒ 下一版。
    steps: &'static [Step],
    of: PhantomData<fn() -> T>,
}

impl<T> Clone for Doc<T> {
    fn clone(&self) -> Self {
        self.kind_of()
    }
}

/// 挂升级步：`upgrade!(声明, [第 floor 版 ⇒ 下一版, …])`。只收状态（缓存挂不上，编不过）；步数要等于 `version - floor`。
/// 包根导出（`crate::common::upgrade!`）：上层的状态文件也挂升级步；调用处要能写 `relay_route_core::…`。
#[macro_export]
macro_rules! upgrade {
    ($decl:expr, [$($step:expr),+ $(,)?]) => {
        $crate::own_state::Doc::upgraded(
            relay_route_core::upgradable(&$decl),
            &[$($step),+],
        )
    };
}

impl<T> Doc<T> {
    /// 从声明表的一行取。读得懂的不止这一版（下限低于版本）⇒ 要挂升级步，用 [`upgrade!`]。
    pub const fn of<K: Class>(d: &Decl<K>) -> Self {
        Self::upgraded_any(d, &[])
    }

    /// [`upgrade!`] 展开成它（种类的闸在 `relay_route_core::upgradable`）。
    pub const fn upgraded<K: Upgradable>(d: &Decl<K>, steps: &'static [Step]) -> Self {
        Self::upgraded_any(d, steps)
    }

    const fn upgraded_any<K: Class>(d: &Decl<K>, steps: &'static [Step]) -> Self {
        let span = match d.row.format {
            Format::Json { version, floor } => (version - floor) as usize,
            Format::Foreign => 0,
        };
        assert!(steps.len() == span, "升级步数要等于 version - floor");
        Doc {
            rel: d.row.rel,
            cap: d.row.cap,
            kind: d.row.kind(),
            format: d.row.format,
            steps,
            of: PhantomData,
        }
    }

    /// 声明的版本（格式是 JSON 的那几份；别的在编译期就拒）。流式读写的那几份大缓存自己核这一格，值只从这里来。
    pub const fn version(&self) -> u32 {
        match self.format {
            Format::Json { version, .. } => version,
            Format::Foreign => panic!("只有 JSON 那几份有版本"),
        }
    }

    /// 读整份字节、由 `decode` 解成 `T`（JSON 之外的格式 · 解之前要先动一下原文的）。
    pub fn read_with(
        &self,
        path: &Path,
        decode: impl FnOnce(Vec<u8>) -> Result<T, Said>,
    ) -> Read<T> {
        self.settle(
            path,
            read_bytes(path, self.cap).and_then(|b| decoded(decode(b))),
        )
    }

    /// 流式读（大的缓存不先攒成整份）：`decode` 从限量的读者里读。读成哪一形由 `decode` 定（一类多份、各份形状不同的那几处）。
    pub fn read_stream<U>(
        &self,
        path: &Path,
        decode: impl FnOnce(&mut dyn std::io::Read) -> Result<U, Said>,
    ) -> Read<U> {
        let got = match opened(path, self.cap) {
            Read::Absent => Read::Absent,
            Read::Unreadable(e) => Read::Unreadable(e),
            Read::Present(f) => {
                let mut r = std::io::BufReader::new(f.take(self.cap.bytes));
                decoded(decode(&mut r))
            }
        };
        self.kind_of::<U>().settle(path, got)
    }

    /// 按 JSON 读成另一形（换形那几处读原文 `Value`；读上限 · 哪一种 · 版本照这份声明）。
    pub fn read_as<U: serde::de::DeserializeOwned>(&self, path: &Path) -> Read<U> {
        self.kind_of::<U>().read(path)
    }

    fn kind_of<U>(&self) -> Doc<U> {
        Doc {
            rel: self.rel,
            cap: self.cap,
            kind: self.kind,
            format: self.format,
            steps: self.steps,
            of: PhantomData,
        }
    }

    /// 盘上那一份原文 ⇒ 这一版的原文（`version` 那一格已摘掉）：比声明新 ⇒ 读不出来；比下限老 ⇒ 当没有；中间的依次过升级步。
    fn current(
        &self,
        path: &Path,
        mut v: serde_json::Value,
        version: u32,
        floor: u32,
        older: &mut Option<Older>,
    ) -> Read<serde_json::Value> {
        let found = match on_disk_version(path, &v) {
            Ok(n) => n,
            Err(e) => return Read::Unreadable(e),
        };
        if found > u64::from(version) {
            return Read::Unreadable(newer(path, found, version));
        }
        if found < u64::from(floor) {
            let o = Older {
                found,
                floor,
                version,
            };
            // 现读的那几份（偏好每次用都读）同一份只记一次，不每读一回刷一行。
            if first_time_older(path) {
                tracing::warn!("{} is {o}; treated as absent", path.display());
            }
            *older = Some(o);
            return Read::Absent;
        }
        let from = (found - u64::from(floor)) as usize;
        for step in &self.steps[from..] {
            v = match step(v) {
                Ok(v) => v,
                Err(e) => return Read::Unreadable(e),
            };
        }
        if let Some(o) = v.as_object_mut() {
            o.remove(VERSION_KEY);
        }
        Read::Present(v)
    }

    /// 盘上那一份是读得懂的旧版（不比下限老、比这一版老）⇒ 它的版本；不在 · 读不出来 · 比下限老 · 已是这一版 · 不是带版本的 JSON ⇒ `None`。
    /// 常驻起来时照它把旧版写回成这一版一次（升级只在读口那几步；读不变成写，写回只此一问）。
    pub fn behind(&self, path: &Path) -> Option<u64> {
        let Format::Json { version, floor } = self.format else {
            return None;
        };
        let Read::Present(v) = read_json::<serde_json::Value>(path, self.cap) else {
            return None;
        };
        on_disk_version(path, &v)
            .ok()
            .filter(|n| *n >= u64::from(floor) && *n < u64::from(version))
    }

    /// 盘上第 `found` 版比这一版老（不带版本的那几份 ⇒ 否）。
    fn behind_at(&self, found: u64) -> bool {
        matches!(self.format, Format::Json { version, .. } if found < u64::from(version))
    }

    /// 照这份是哪一种落定：缓存读不出来 ⇒ 当没有（记一行日志）。
    fn settle(&self, path: &Path, got: Read<T>) -> Read<T> {
        match (self.kind, got) {
            (Kind::Cache, Read::Unreadable(e)) => {
                tracing::warn!(
                    "cache {} unreadable, treated as absent: {}",
                    path.display(),
                    e.logged()
                );
                Read::Absent
            }
            (_, got) => got,
        }
    }
}

impl<T: serde::de::DeserializeOwned> Doc<T> {
    /// 读整份并按 JSON 解成 `T`（JSON 那几份照版本，见模块头）。
    pub fn read(&self, path: &Path) -> Read<T> {
        self.read_noting_older(path).0
    }

    /// 同 [`Doc::read`]，另交「当没有」是不是因为比下限老（[`Older`]）：要把这一种照实说出来的调用方用它，不自己再判一遍。
    pub fn read_noting_older(&self, path: &Path) -> (Read<T>, Option<Older>) {
        let mut older = None;
        let got = read_bytes(path, self.cap).and_then(|b| {
            let (got, o, _) = self.decode(path, &b);
            older = o;
            got
        });
        (self.settle(path, got), older)
    }

    /// 一份原文 ⇒ 这一版（JSON 那几份照版本过升级步）：读成的 · 比下限老的那几个数 · 盘上第几版（不带版本的 ⇒ 0）。
    fn decode(&self, path: &Path, bytes: &[u8]) -> (Read<T>, Option<Older>, u64) {
        let Format::Json { version, floor } = self.format else {
            let got = match serde_json::from_slice::<T>(bytes) {
                Ok(t) => Read::Present(t),
                Err(e) => Read::Unreadable(not_json(path, e)),
            };
            return (got, None, 0);
        };
        let v = match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(v) => v,
            Err(e) => return (Read::Unreadable(not_json(path, e)), None, 0),
        };
        let found = on_disk_version(path, &v).unwrap_or(0);
        let mut older = None;
        let got = self
            .current(path, v, version, floor, &mut older)
            .and_then(|v| match serde_json::from_value::<T>(v) {
                Ok(t) => Read::Present(t),
                Err(e) => Read::Unreadable(not_json(path, e)),
            });
        (got, older, found)
    }
}

/// 盘上那一份比下限老、读口当没有：盘上第几版 · 这一版读得懂的那一段（`floor..=version`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Older {
    pub found: u64,
    pub floor: u32,
    pub version: u32,
}

impl Older {
    /// 读得懂的那一段，写给人看（只一版 ⇒ 那一版；否则 `floor–version`）。
    pub fn readable(&self) -> String {
        if self.floor == self.version {
            self.version.to_string()
        } else {
            format!("{}–{}", self.floor, self.version)
        }
    }
}

impl std::fmt::Display for Older {
    /// 原话那一截（复制详情里的）。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "format {}, older than this backend reads ({}..={})",
            self.found, self.floor, self.version
        )
    }
}

impl<T: serde::Serialize> Doc<T> {
    /// 整份写进 `dir` 底下这份（名字是落点的最后一截），`held` 是 `dir` 的锁。从表取的 JSON：顶层带 `version`；
    /// 盘上那一份是状态且比声明新 · 在却读不懂 ⇒ 拒、一个字节不动；比声明老 ⇒ 原文先照字节留成 `<名>.v<N>`（已有不动）。
    pub fn write(&self, own: &Own, dir: &OwnPath, held: &OwnLock, v: &T) -> Result<(), Said> {
        self.write_named(own, dir, relay_route_core::file_name_of(self.rel), held, v)
    }

    /// 同 [`Doc::write`]，文件名另给：一类多份的那几样（落点只写得出那一类的样子，如 `…/<sid>.json`）。
    pub fn write_named(
        &self,
        own: &Own,
        dir: &OwnPath,
        name: &str,
        held: &OwnLock,
        v: &T,
    ) -> Result<(), Said> {
        let at = dir.join(name)?;
        let body = self.encode(own, dir, name, held, v)?;
        // 落盘档照种类：状态落盘（`sync_all`），缓存不落盘。
        match self.kind {
            Kind::State => own.write(&at, held, &body),
            Kind::Cache => own.write_cache(&at, held, &body),
        }
    }

    /// 要写下的那一份字节（[`Doc::write_named`] 与账本型的压实同用）：从表取的 JSON 顶层带 `version`；
    /// 状态盖旧版 ⇒ 原文先留成 `<名>.v<N>`，盖新版 · 读不懂的 ⇒ 拒。
    fn encode(
        &self,
        own: &Own,
        dir: &OwnPath,
        name: &str,
        held: &OwnLock,
        v: &T,
    ) -> Result<Vec<u8>, Said> {
        let at = dir.join(name)?;
        match self.format {
            Format::Json { version, .. } => {
                if self.kind == Kind::State {
                    self.keep_older(own, dir, name, &at, held, version)?;
                }
                versioned_body(at.as_path(), v, version)
            }
            Format::Foreign => json_body(at.as_path(), v),
        }
    }

    /// 盖之前看一眼盘上那一份：不在 ⇒ 照写；新版 · 读不懂 ⇒ 拒，与读那一侧同一句（要盖一份读不懂的 ⇒ 调用方先删再写）；
    /// 旧版 ⇒ 留一份 `<名>.v<N>`。
    fn keep_older(
        &self,
        own: &Own,
        dir: &OwnPath,
        name: &str,
        at: &OwnPath,
        held: &OwnLock,
        version: u32,
    ) -> Result<(), Said> {
        let bytes = match read_bytes(at.as_path(), self.cap) {
            Read::Absent => return Ok(()),
            Read::Unreadable(e) => return Err(e),
            Read::Present(b) => b,
        };
        let v = serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|e| not_json(at.as_path(), e))?;
        let found = on_disk_version(at.as_path(), &v)?;
        if found > u64::from(version) {
            return Err(newer(at.as_path(), found, version));
        }
        if found < u64::from(version) {
            let keep = dir.join(&format!("{name}.v{found}"))?;
            if matches!(read_bytes(keep.as_path(), self.cap), Read::Absent) {
                own.write(&keep, held, &bytes)?;
            }
        }
        Ok(())
    }
}

/// 版本那一格的名字（顶层）。
const VERSION_KEY: &str = "version";

/// 盘上那一份的版本：缺了当 1；不是非负整数 ⇒ 读不懂。
fn on_disk_version(path: &Path, v: &serde_json::Value) -> Result<u64, Said> {
    match v.get(VERSION_KEY) {
        None => Ok(1),
        Some(n) => n
            .as_u64()
            .ok_or_else(|| not_json(path, format!("`{VERSION_KEY}` is not an integer: {n}"))),
    }
}

/// 这一份「比下限老、当没有」是不是本进程头一回见（是 ⇒ 记下、该记那一行日志）。
fn first_time_older(path: &Path) -> bool {
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<std::path::PathBuf>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    SEEN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(path.to_path_buf())
}

/// 比这一版新的那一句（读 · 写同一句）。
fn newer(path: &Path, found: u64, version: u32) -> Said {
    copy_text(
        "beOwnState.read.newer",
        &[
            ("path", &path.display().to_string()),
            ("mine", &version.to_string()),
            ("theirs", &found.to_string()),
        ],
    )
    .into()
}

fn not_json(path: &Path, raw: impl std::fmt::Display) -> Said {
    Said::with_raw(
        copy_text(
            "beOwnState.read.notJson",
            &[("path", &path.display().to_string())],
        ),
        raw,
    )
}

/// 带版本的那一份字节：整份须是一个对象，顶层 `version` 换成这一版。
fn versioned_body<T: serde::Serialize + ?Sized>(
    path: &Path,
    v: &T,
    version: u32,
) -> Result<Vec<u8>, Said> {
    let encode_failed = |raw: String| {
        Said::with_raw(
            copy_text(
                "beOwnState.write.encodeFailed",
                &[("path", &path.display().to_string())],
            ),
            raw,
        )
    };
    let mut value = serde_json::to_value(v).map_err(|e| encode_failed(e.to_string()))?;
    let Some(o) = value.as_object_mut() else {
        return Err(encode_failed(
            "a versioned document must be a JSON object".into(),
        ));
    };
    o.insert(VERSION_KEY.into(), serde_json::json!(version));
    json_body(path, &value)
}

fn decoded<T>(r: Result<T, Said>) -> Read<T> {
    match r {
        Ok(t) => Read::Present(t),
        Err(e) => Read::Unreadable(e),
    }
}

/// 读一次的结果。三态，不许合并：「不在」与「读不出来」对调用方是两件事（后者不覆盖）。
/// 读不出来那一形带那一句（路径 ＋ 原因词）与下层原话（[`Said`]）：读答里放 `reason` ＋ `detail` 两格（`wire::detail::unreadable`）。
#[derive(Debug)]
pub enum Read<T> {
    Absent,
    Present(T),
    Unreadable(Said),
}

impl<T> Read<T> {
    /// 读得到时换个形状；另两态原样。
    pub fn and_then<U>(self, f: impl FnOnce(T) -> Read<U>) -> Read<U> {
        match self {
            Read::Absent => Read::Absent,
            Read::Present(t) => f(t),
            Read::Unreadable(e) => Read::Unreadable(e),
        }
    }
}

/// 读整份字节（上限 `cap`）。不在 ⇒ `Absent`；不是常规文件 / 超上限 / 读失败 ⇒ `Unreadable`（原因带路径）。
fn read_bytes(path: &Path, cap: Cap) -> Read<Vec<u8>> {
    match crate::platform::fs::Ro::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Read::Absent,
        _ => {}
    }
    match crate::platform::fs::Ro::read_capped(path, cap) {
        Ok(b) => {
            metered(
                path,
                Event::Read {
                    bytes: b.len() as u64,
                },
            );
            Read::Present(b)
        }
        Err(e) => Read::Unreadable(failed(path, e)),
    }
}

/// 记一笔进存储层计量表（数据层记的那几样：读 · 按戳命中 · 压实 · 底本字节一样不重写）。
fn metered(path: &Path, e: Event) {
    crate::platform::fs::meter::meter().note(path, e);
}

/// 打开来流式读（同 [`read_bytes`] 的三态与上限：先认常规文件、先看长度；读的那一侧再 `take(cap)`）。
fn opened(path: &Path, cap: Cap) -> Read<crate::platform::fs::RoFile> {
    let Cap { bytes: cap, .. } = cap;
    let meta = match crate::platform::fs::Ro::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Read::Absent,
        Err(e) => {
            return Read::Unreadable(failed(
                path,
                Said::with_raw(copy_core::io_reason(e.kind()), e),
            ))
        }
        Ok(m) => m,
    };
    if !meta.is_file() {
        return Read::Unreadable(failed(path, copy_text("reason.fs.notRegular", &[]).into()));
    }
    if meta.len() > cap {
        return Read::Unreadable(over_cap(path, cap, meta.len()));
    }
    match crate::platform::fs::Ro::open(path) {
        Ok(f) => {
            // 流式读按开的那一刻的长度记（读者限量读到它为止）。
            metered(path, Event::Read { bytes: meta.len() });
            Read::Present(f)
        }
        Err(e) => Read::Unreadable(failed(
            path,
            Said::with_raw(copy_core::io_reason(e.kind()), e),
        )),
    }
}

/// 超读上限的那一句：路径 ＋ 上限 ＋ 实际长度（打开 · 记一条 · 读日志新加那截都调它）。
fn over_cap(path: &Path, cap: u64, size: u64) -> Said {
    failed(
        path,
        copy_text(
            "beFs.readRegularCapped.tooBigSized",
            &[("cap", &cap.to_string()), ("size", &size.to_string())],
        )
        .into(),
    )
}

/// 读不出来的那一句：路径 ＋ 原因词；下层原话照留。
fn failed(path: &Path, e: Said) -> Said {
    e.wrap(|why| {
        copy_text(
            "reason.fs.readFailed",
            &[("path", &path.display().to_string()), ("why", why)],
        )
    })
}

/// 读整份并按 JSON 解成 `T`。解不开 ⇒ `Unreadable`。
fn read_json<T: serde::de::DeserializeOwned>(path: &Path, cap: Cap) -> Read<T> {
    read_bytes(path, cap).and_then(|b| match serde_json::from_slice::<T>(&b) {
        Ok(t) => Read::Present(t),
        Err(e) => Read::Unreadable(not_json(path, e)),
    })
}

/// 整份写成紧凑 JSON、收尾一个换行：交回要写的那一份字节（经 `Own::write` 落盘）。
pub fn json_body<T: serde::Serialize + ?Sized>(path: &Path, v: &T) -> Result<Vec<u8>, Said> {
    let mut body = serde_json::to_vec(v).map_err(|e| {
        Said::with_raw(
            copy_text(
                "beOwnState.write.encodeFailed",
                &[("path", &path.display().to_string())],
            ),
            e,
        )
    })?;
    body.push(b'\n');
    Ok(body)
}

// ── 账本型：底本 ＋ 追加日志 ────────────────────────────────────────────────

/// 账本型那一份：一次改动怎么重放到它身上（日志一行带几件改动，读的时候依次 `apply`；`apply` 只看状态与改动，不碰盘）。
///
/// 写盘归这一层管：模块只交「改了什么」（[`Ledger::change`] 的改动列表 · [`Journal::record`] 的一条）或「此刻整份」
/// （[`Ledger::replace`] · [`Journal::replace`]）；整份写还是追加、什么时候压实，由这一层照声明定，模块不调 `Own::write` / `Own::append`。
pub trait Fold {
    /// 一次改动（日志里那一格的形）。
    type Change: serde::Serialize + serde::de::DeserializeOwned;
    fn apply(&mut self, c: Self::Change);
    /// 压实前收散行：[`Ledger::replace`] 整份写之前，日志里有指纹对不上此刻底本的行（[`Ledger::stray`]）⇒ 依次交来；
    /// 补不补、怎么补是这一形自己的规矩。缺省什么都不做。
    fn take_stray(&mut self, _stray: Vec<Self::Change>) {}
}

/// 只有日志一份的那一种：一行一条记录（JSON ＋ 换行），往后加；末尾没换行的那半行（追加崩在半截）不算。
/// 模块记一条（[`Journal::record`]）⇒ 这一层追加（`Own::append`）；末尾有半行 ⇒ 这一下整份换成整行 ＋ 这一条（`Own::write`）。
/// 模块交此刻整份（[`Journal::replace`]，如裁掉读过的）⇒ 整份换。
/// 声明从表取（格式是「不带版本」的那一种），只住 `const` 条目：`Journal::of(&表里那一行)`。
#[derive(Clone)]
pub struct Journal {
    pub rel: &'static str,
    cap: Cap,
}

impl Journal {
    pub const fn of<K: Class>(d: &Decl<K>) -> Self {
        assert!(
            matches!(d.row.format, Format::Foreign),
            "日志不带版本：表里那一行写成 foreign"
        );
        Journal {
            rel: d.row.rel,
            cap: d.row.cap,
        }
    }

    /// 读整行（末尾半行不算）。不在 ⇒ `Absent`；超上限 · 是目录 · 读失败 ⇒ `Unreadable`。
    pub fn read_lines(&self, path: &Path) -> Read<Vec<String>> {
        read_bytes(path, self.cap).and_then(|b| {
            let end = b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
            Read::Present(
                String::from_utf8_lossy(&b[..end])
                    .split_terminator('\n')
                    .map(str::to_string)
                    .collect(),
            )
        })
    }

    /// 记一条 `line`（不带换行）。`held` 是 `at` 所在目录的锁。平常追加那一行；
    /// 末尾有半行 ⇒ 整份换成那几整行 ＋ 这一行（丢那半行）。回这一下写了几字节。
    pub fn record(
        &self,
        own: &Own,
        at: &OwnPath,
        held: &OwnLock,
        line: &[u8],
    ) -> Result<Landed, Said> {
        let mut body = line.to_vec();
        body.push(b'\n');
        let len0 = Ro::stamp(at.as_path()).map_or(0, |s| s.1);
        // 加上这一行超过读上限 ⇒ 拒（不然这一份从此读不出、也裁不了）。
        if len0 + body.len() as u64 > self.cap.bytes {
            return Err(over_cap(
                at.as_path(),
                self.cap.bytes,
                len0 + body.len() as u64,
            ));
        }
        if ends_mid_line(at.as_path()) {
            let mut whole = match self.read_lines(at.as_path()) {
                Read::Present(rows) => rows.join("\n").into_bytes(),
                Read::Absent => vec![],
                Read::Unreadable(e) => return Err(e),
            };
            if !whole.is_empty() {
                whole.push(b'\n');
            }
            whole.extend_from_slice(&body);
            own.write(at, held, &whole)?;
            return Ok(Landed::rewrote(whole.len()));
        }
        if let Err(e) = own.append(at, held, &body) {
            // 写进去了、只是刷盘那一下报错（整行已在末尾）⇒ 当落下了：调用方据此回滚别的账会多投一份。
            if !landed_at_end(at.as_path(), len0, &body) {
                return Err(e);
            }
            tracing::warn!(
                "{} appended but sync failed: {}",
                at.as_path().display(),
                e.logged()
            );
        }
        Ok(Landed::appended(body.len()))
    }

    /// 此刻整份就是 `rows`（各不带换行）：整份换。回写了几字节。
    pub fn replace(
        &self,
        own: &Own,
        at: &OwnPath,
        held: &OwnLock,
        rows: &[String],
    ) -> Result<Landed, Said> {
        let mut body = rows.join("\n").into_bytes();
        if !body.is_empty() {
            body.push(b'\n');
        }
        own.write(at, held, &body)?;
        Ok(Landed::rewrote(body.len()))
    }
}

/// 从 `len0` 起正好是 `body`、到文件末尾为止（追加那一行整行落下了）。
fn landed_at_end(p: &Path, len0: u64, body: &[u8]) -> bool {
    use std::io::{Read as _, Seek as _, SeekFrom};
    if Ro::stamp(p).map(|s| s.1) != Some(len0 + body.len() as u64) {
        return false;
    }
    let Ok(mut f) = Ro::open(p) else {
        return false;
    };
    let mut got = vec![0u8; body.len()];
    f.seek(SeekFrom::Start(len0)).is_ok() && f.read_exact(&mut got).is_ok() && got == body
}

/// 这份文件末尾是不是半行（在、不空、最后一个字节不是换行）。读不出 ⇒ 当不是（追加那一下照实报）。
fn ends_mid_line(p: &Path) -> bool {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let Some((_, len, _)) = Ro::stamp(p) else {
        return false;
    };
    if len == 0 {
        return false;
    }
    let Ok(mut f) = Ro::open(p) else {
        return false;
    };
    let mut last = [0u8; 1];
    f.seek(SeekFrom::Start(len - 1)).is_ok() && f.read_exact(&mut last).is_ok() && last[0] != b'\n'
}

/// 一下写了几字节：追加的 · 整份写的（判据数它，生产不看）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Landed {
    pub appended: u64,
    pub rewrote: u64,
}

impl Landed {
    fn appended(n: usize) -> Self {
        Landed {
            appended: n as u64,
            rewrote: 0,
        }
    }
    fn rewrote(n: usize) -> Self {
        Landed {
            appended: 0,
            rewrote: n as u64,
        }
    }
    /// 一共写了几字节。
    pub fn bytes(&self) -> u64 {
        self.appended + self.rewrote
    }
}

/// 账本型的声明：底本（[`Doc`]，从表取，可挂升级步）＋ 日志（[`Journal`]，同一层目录）。
/// 只住 `const` 条目：`Ledger::of(&底本那一行, &日志那一行)`；底本挂升级步的写 `Ledger::with(upgrade!(…), &日志那一行)`。
pub struct Ledger<T> {
    pub base: Doc<T>,
    pub journal: Journal,
}

impl<T> Clone for Ledger<T> {
    fn clone(&self) -> Self {
        Ledger {
            base: self.base.clone(),
            journal: self.journal.clone(),
        }
    }
}

impl<T> Ledger<T> {
    pub const fn of<K: Class>(base: &Decl<K>, journal: &Decl<K>) -> Self {
        Self::with(Doc::of(base), journal)
    }

    pub const fn with<K: Class>(base: Doc<T>, journal: &Decl<K>) -> Self {
        assert!(
            matches!(base.kind, Kind::State),
            "账本型只给状态（缓存整份重建就是）"
        );
        Ledger {
            base,
            journal: Journal::of(journal),
        }
    }

    /// 底本 `path` 旁边那份日志。
    pub fn journal_of(&self, path: &Path) -> std::path::PathBuf {
        path.with_file_name(relay_route_core::file_name_of(self.journal.rel))
    }
}

/// 日志攒到多长就压实：64 KiB 与底本一半里大的那个 ⇒ 写的总字节不超过改动字节的 3 倍加一份底本。
pub fn compact_after(base_len: u64) -> u64 {
    (64 * 1024).max(base_len / 2)
}

/// 读回来的那一份连同读到哪了（下一回照它只读新加的）：底本与日志的戳 · 底本原文的指纹与长度 · 日志读到的整行处 ·
/// 底本是不是旧版 · 读成的那一份（底本 ＋ 指纹对得上的日志行）。
#[derive(Debug)]
pub struct Loaded<T> {
    base: Option<Stamp>,
    journal: Option<Stamp>,
    fp: Option<u64>,
    base_len: u64,
    consumed: u64,
    old_base: bool,
    pub book: std::sync::Arc<T>,
}

impl<T> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        Loaded {
            base: self.base,
            journal: self.journal,
            fp: self.fp,
            base_len: self.base_len,
            consumed: self.consumed,
            old_base: self.old_base,
            book: std::sync::Arc::clone(&self.book),
        }
    }
}

impl<T: Default> Default for Loaded<T> {
    fn default() -> Self {
        Loaded {
            base: None,
            journal: None,
            fp: None,
            base_len: 0,
            consumed: 0,
            old_base: false,
            book: std::sync::Arc::new(T::default()),
        }
    }
}

impl<T> Loaded<T> {
    /// 读的那一刻两份的戳（没动 ⇒ 照这一份）。
    pub fn stamps(&self) -> (Option<Stamp>, Option<Stamp>) {
        (self.base, self.journal)
    }

    /// 底本在不在。
    pub fn has_base(&self) -> bool {
        self.fp.is_some()
    }
}

/// 日志里的一行（读的那一形）。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LineIn {
    base: String,
    /// 指纹对上了才解成改动（对不上的旧行连形状都不看：换过版本的旧行不拖成读不懂）。
    changes: serde_json::Value,
}

/// 日志里的一行（写的那一形）。
#[derive(serde::Serialize)]
struct LineOut<'a, C> {
    base: String,
    changes: &'a [C],
}

/// 底本指纹写进日志的那一形：16 位十六进制（定长：一行多长只看改动）。
fn fp_text(fp: u64) -> String {
    format!("{fp:016x}")
}

impl<T> Ledger<T>
where
    T: Fold
        + Default
        + Clone
        + serde::Serialize
        + serde::de::DeserializeOwned
        + Send
        + Sync
        + 'static,
{
    /// ★ 读（不拿锁也行）：`prev` 是上一回读到的。两份都没动 ⇒ 照它；底本没动、日志还是同一份只变长 ⇒ 只读新加的那截
    /// （读不通 ⇒ 整份重读再判）；别的 ⇒ 整份重读。整份读完再看一眼底本的戳：读的当中被换过 ⇒ 再读。
    /// 读不懂（底本 · 日志里一整行）⇒ `Err`（调用方不覆盖）。
    pub fn load(&self, path: &Path, prev: Option<&Loaded<T>>) -> Result<Loaded<T>, Said> {
        let jpath = self.journal_of(path);
        let (bs, js) = (Ro::stamp(path), Ro::stamp(&jpath));
        if let Some(p) = prev {
            if p.stamps() == (bs, js) {
                metered(path, Event::StampHit);
                return Ok(p.clone());
            }
            if bs.is_some() && p.base == bs {
                if let (Some(was), Some(is)) = (p.journal, js) {
                    if was.2 == is.2 && is.1 >= p.consumed {
                        let mut next = p.clone();
                        next.journal = js;
                        if self.tail(&jpath, &mut next).is_ok() {
                            return Ok(next);
                        }
                    }
                }
            }
        }
        let mut tries = 0;
        loop {
            let l = self.load_whole(path, &jpath)?;
            tries += 1;
            if Ro::stamp(path) == l.base || tries >= 3 {
                return Ok(l);
            }
        }
    }

    fn load_whole(&self, path: &Path, jpath: &Path) -> Result<Loaded<T>, Said> {
        let (bs, js) = (Ro::stamp(path), Ro::stamp(jpath));
        let bytes = match read_bytes(path, self.base.cap) {
            // 不在：日志不认；读的当中才冒出来的那一份当旧版，下一写整份盖（原文照留 `.v<N>`）。
            Read::Absent => {
                return Ok(Loaded {
                    base: bs,
                    journal: js,
                    old_base: bs.is_some(),
                    ..Loaded::default()
                })
            }
            Read::Unreadable(e) => return Err(e),
            Read::Present(b) => b,
        };
        let fp = cmd_wire::fnv::fnv1a64(&bytes);
        let base_len = bytes.len() as u64;
        let (got, older, found) = self.base.decode(path, &bytes);
        let (book, old_base) = match got {
            Read::Unreadable(e) => return Err(e),
            // 比下限老 ⇒ 当没有（同 `Doc::read`），下一写整份盖、原文照留。
            Read::Absent => (T::default(), true),
            Read::Present(b) => (b, older.is_some() || self.base.behind_at(found)),
        };
        let mut l = Loaded {
            base: bs,
            journal: js,
            fp: Some(fp),
            base_len,
            consumed: 0,
            old_base,
            book: std::sync::Arc::new(book),
        };
        if js.is_some() {
            self.tail(jpath, &mut l)?;
        }
        Ok(l)
    }

    /// 从 `l.consumed` 起读日志到末尾：每一整行，指纹对得上底本的照它改 `l.book`，对不上的（底本整份换过之前的）不认；
    /// 末尾没换行的半行不算。
    fn tail(&self, at: &Path, l: &mut Loaded<T>) -> Result<(), Said> {
        use std::io::{Seek as _, SeekFrom};
        let cap = self.journal.cap.bytes;
        let read_failed =
            |e: std::io::Error| failed(at, Said::with_raw(copy_core::io_reason(e.kind()), e));
        let mut f = match Ro::open(at) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(read_failed(e)),
        };
        let size = f.metadata().map_err(read_failed)?.len();
        if size > cap {
            return Err(over_cap(at, cap, size));
        }
        f.seek(SeekFrom::Start(l.consumed)).map_err(read_failed)?;
        let buf = cap_core::read_window(&mut f, cap - l.consumed.min(cap)).map_err(read_failed)?;
        metered(
            at,
            Event::Read {
                bytes: buf.len() as u64,
            },
        );
        let Some(end) = buf.iter().rposition(|b| *b == b'\n') else {
            return Ok(());
        };
        let mut changed = vec![];
        for line in buf[..end].split(|b| *b == b'\n').filter(|x| !x.is_empty()) {
            let LineIn { base, changes } =
                serde_json::from_slice::<LineIn>(line).map_err(|e| not_json(at, e))?;
            if l.fp.map(fp_text).as_deref() == Some(base.as_str()) {
                let cs = serde_json::from_value::<Vec<T::Change>>(changes)
                    .map_err(|e| not_json(at, e))?;
                changed.extend(cs);
            }
        }
        if !changed.is_empty() {
            let book = std::sync::Arc::make_mut(&mut l.book);
            changed.into_iter().for_each(|c| book.apply(c));
        }
        l.consumed += end as u64 + 1;
        Ok(())
    }

    /// ★ 改（攥着 `dir` 的锁，`dir` 是底本与日志住的那一层）：读盘 → `f` 看着此刻那一份交出改动 → 空 ⇒ 一个字节不写；
    /// 不空 ⇒ 照改动改（盘上那一行与内存里是同一份改动）、往日志追加一行；该压实（底本不在 · 底本是旧版 ·
    /// 日志末尾有半行 · 加上这一行超过 [`compact_after`]）⇒ 整份写底本、删日志。读不懂 ⇒ `Err`、一个字节不写。
    /// 回（`f` 的结果, 写完之后的那一份, 这一下写了几字节）。
    pub fn change<R>(
        &self,
        own: &Own,
        dir: &OwnPath,
        held: &OwnLock,
        prev: Option<&Loaded<T>>,
        f: impl FnOnce(&T) -> (R, Vec<T::Change>),
    ) -> Result<(R, Loaded<T>, Landed), Said> {
        let file = dir.join(relay_route_core::file_name_of(self.base.rel))?;
        let jfile = dir.join(relay_route_core::file_name_of(self.journal.rel))?;
        let cur = self.load(file.as_path(), prev)?;
        let (r, changes) = f(&cur.book);
        if changes.is_empty() {
            return Ok((r, cur, Landed::default()));
        }
        let line = serde_json::to_vec(&LineOut {
            base: fp_text(cur.fp.unwrap_or(0)),
            changes: &changes,
        })
        .map_err(|e| {
            Said::with_raw(
                copy_text(
                    "beOwnState.write.encodeFailed",
                    &[("path", &jfile.as_path().display().to_string())],
                ),
                e,
            )
        })?;
        let mut after = T::clone(&cur.book);
        changes.into_iter().for_each(|c| after.apply(c));
        let jlen = Ro::stamp(jfile.as_path()).map_or(0, |s| s.1);
        let size = line.len() as u64 + 1;
        let compact = cur.fp.is_none()
            || cur.old_base
            || jlen > cur.consumed
            || jlen + size > compact_after(cur.base_len).min(self.journal.cap.bytes);
        if compact {
            let (now, landed) = self.replace(own, dir, held, after)?;
            return Ok((r, now, landed));
        }
        // 末尾没有半行（上面判过）：日志那一口只追加这一行。
        let landed = self.journal.record(own, &jfile, held, &line)?;
        // 开着写回器的进程（流模式）：正常退出时压成整份底本（回退到只认底本的旧后端也不丢这几行）。
        if own.write_back_armed() {
            let (me, at_exit, dir_at) = (self.clone(), own.clone(), dir.clone());
            own.compact_at_exit(
                &jfile,
                std::sync::Arc::new(move || me.compact(&at_exit, &dir_at)),
            );
        }
        let now = Loaded {
            journal: Ro::stamp(jfile.as_path()),
            consumed: jlen + size,
            book: std::sync::Arc::new(after),
            ..cur
        };
        Ok((r, now, landed))
    }

    /// 压实（正常退出那一下由写回器调；拿 `dir` 的锁）：日志在 ⇒ 读出此刻那一份、整份写成底本、删日志；日志不在 ⇒ 一个字节不写。
    /// 读不懂 · 写不成只记一行日志（盘上照旧是底本 ＋ 日志，下一次起来照常读）。
    pub fn compact(&self, own: &Own, dir: &OwnPath) {
        let done = (|| -> Result<(), Said> {
            let jfile = dir.join(relay_route_core::file_name_of(self.journal.rel))?;
            if Ro::stamp(jfile.as_path()).is_none() {
                return Ok(());
            }
            let held = own.lock(dir)?;
            let file = dir.join(relay_route_core::file_name_of(self.base.rel))?;
            let cur = self.load(file.as_path(), None)?;
            self.replace(own, dir, &held, T::clone(&cur.book))?;
            Ok(())
        })();
        if let Err(e) = done {
            tracing::warn!(
                "ledger {} not compacted at exit: {}",
                self.base.rel,
                e.logged()
            );
        }
    }

    /// 日志里指纹对不上此刻底本的那几行的改动，依次（底本被不认日志的旧后端整份换过时留下的；
    /// 读不出 · 读不懂的行跳过）。只读，不拿锁也行；[`Ledger::replace`] 压实前调它交给 [`Fold::take_stray`]。
    pub fn stray(&self, path: &Path) -> Vec<T::Change> {
        let fp = match read_bytes(path, self.base.cap) {
            Read::Present(b) => Some(fp_text(cmd_wire::fnv::fnv1a64(&b))),
            _ => None,
        };
        let Read::Present(rows) = self.journal.read_lines(&self.journal_of(path)) else {
            return vec![];
        };
        rows.iter()
            .filter_map(|r| serde_json::from_str::<LineIn>(r).ok())
            .filter(|l| fp.as_deref() != Some(l.base.as_str()))
            .filter_map(|l| serde_json::from_value::<Vec<T::Change>>(l.changes).ok())
            .flatten()
            .collect()
    }

    /// ★ 此刻整份（压实 · 起来时写回 · 模块交整份都经这一处）：`book` 整份写成这一版的底本（盖旧版时原文照留 `.v<N>`），再删日志。
    /// 写之前日志里有散行（[`Ledger::stray`]）⇒ 先交给 [`Fold::take_stray`]。
    /// 先写底本后删日志：当中断了 ⇒ 剩下的日志行指纹对不上新底本，读时不认；它们成了散行，下一次压实照样交给
    /// [`Fold::take_stray`]（照那一形的规矩补，如血缘只补缺的）。
    pub fn replace(
        &self,
        own: &Own,
        dir: &OwnPath,
        held: &OwnLock,
        mut book: T,
    ) -> Result<(Loaded<T>, Landed), Said> {
        let name = relay_route_core::file_name_of(self.base.rel);
        let file = dir.join(name)?;
        let jfile = dir.join(relay_route_core::file_name_of(self.journal.rel))?;
        // 压实前收散行：日志里指纹对不上此刻底本的行，删日志之前交给这一形（补不补是它的规矩）。
        let stray = self.stray(file.as_path());
        if !stray.is_empty() {
            book.take_stray(stray);
        }
        let body = self.base.encode(own, dir, name, held, &book)?;
        // 盘上底本已逐字节是这一份（日志里的改动正好抵消）⇒ 不重写底本、只删日志：指纹没变，先写后删会让崩在当中的旧行再认一遍。
        let same =
            matches!(read_bytes(file.as_path(), self.base.cap), Read::Present(b) if b == body);
        if same {
            metered(file.as_path(), Event::SameSkipped);
        } else {
            own.write(&file, held, &body)?;
        }
        // 日志在 ⇒ 这一下是压实（整份成底本、删日志）。
        if Ro::stamp(jfile.as_path()).is_some() {
            metered(file.as_path(), Event::Compacted);
        }
        match own.delete_file(&jfile) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(Said::with_raw(
                    copy_text(
                        "reason.fs.writeFailed",
                        &[
                            ("path", &jfile.as_path().display().to_string()),
                            ("why", &copy_core::io_reason(e.kind())),
                        ],
                    ),
                    e,
                ))
            }
            _ => {}
        }
        let now = Loaded {
            base: Ro::stamp(file.as_path()),
            journal: None,
            fp: Some(cmd_wire::fnv::fnv1a64(&body)),
            base_len: body.len() as u64,
            consumed: 0,
            old_base: false,
            book: std::sync::Arc::new(book),
        };
        let landed = if same {
            Landed::default()
        } else {
            Landed::rewrote(body.len())
        };
        Ok((now, landed))
    }
}

// ── 缓存型：内存为主 · 写回器去抖落盘 · 不落盘档 ────────────────────────────────────

/// 缓存型的声明：内存那一份是主，模块改了就 [`Cached::mark_dirty`]；落盘归写回器（`Own::write_back`）：去抖取声明那一格、
/// 字节与上一回写下（或装回）的一样不写、正常退出冲刷一次、只在开了写回器的进程落、不 fsync。
/// 只收写法是缓存 · 时机是去抖的那几行（`const` 里 `assert`，进不来的编不过）。读照 [`Cached::doc`]（读三态 · 版本同 [`Doc`]）。
pub struct Cached<T> {
    pub doc: Doc<T>,
    every_ms: u64,
}

impl<T> Cached<T> {
    pub const fn of(d: &Decl<relay_route_core::Cache>) -> Self {
        assert!(
            matches!(d.row.shape, Shape::Cached),
            "缓存口只收写法是缓存的那几行"
        );
        let every_ms = match d.row.timing {
            Timing::Debounce { ms } => ms,
            Timing::Through => panic!("缓存口只收去抖的那几行：表里那一行写 `.debounced(…)`"),
        };
        Cached {
            doc: Doc::of(d),
            every_ms,
        }
    }

    /// 内存那一份变了：`dirs` 是从根往下要先在的那几层（最后一层是 `file` 所在那层），`body` 出此刻要写下的整份字节。
    /// 此刻取 `common::time`。回这一下写了几字节（没写 ⇒ `None`）。
    pub fn mark_dirty(
        &self,
        own: &Own,
        dirs: &[OwnPath],
        file: &OwnPath,
        body: impl Fn() -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Option<u64> {
        self.mark_dirty_at(own, dirs, file, crate::common::time::now_ms(), body)
    }

    /// 同 [`Cached::mark_dirty`]，此刻由调用方给（判据按计数量，不拿墙钟）。
    pub fn mark_dirty_at(
        &self,
        own: &Own,
        dirs: &[OwnPath],
        file: &OwnPath,
        now_ms: u64,
        body: impl Fn() -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Option<u64> {
        own.write_back(dirs, file, self.every_ms, now_ms, std::sync::Arc::new(body))
    }

    /// 盘上那一份（装回的）字节：之后要写的与它一样 ⇒ 不写。`dirs` 同 [`Cached::mark_dirty`]。
    pub fn loaded(&self, own: &Own, dirs: &[OwnPath], file: &OwnPath, body: &[u8]) {
        own.write_back_seen(dirs, file, self.every_ms, body);
    }
}

impl<T: serde::Serialize> Cached<T> {
    /// 要写下的那一份字节（我们的 JSON 顶层带 `version`；缓存不留旧版）。
    pub fn body(&self, path: &Path, v: &T) -> Result<Vec<u8>, Said> {
        match self.doc.format {
            Format::Json { version, .. } => versioned_body(path, v, version),
            Format::Foreign => json_body(path, v),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/common/own_state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/common/own_doc_guard.rs"]
mod doc_guard;

#[cfg(test)]
#[path = "../../../tests/backend/common/own_state_meter_tests.rs"]
mod meter_tests;
