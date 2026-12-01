//! 后端**自己的**状态（数据目录 `~/.cc-monitor` 底下）的写：[`Own`] · [`OwnPath`] · [`OwnLock`]。
//!
//! - [`Own`] 在后端启动时造一次（[`Own::issue`]，根取 `platform::paths::data_home`），顺着入口递给写自家状态的那几处；
//!   别处拿不到这个值，也就写不出来。谁许造它由后端 `clippy.toml` 那份名单管（只在启动入口放行）。
//! - [`OwnPath`] 只能由 [`Own`] 从根往下拼（相对名、不许 `..`、不许绝对路径）⇒ 方法收的路径落不到根外。
//! - 方法只有这几件：建一层目录（0700，已在不动）· 拿目录的跨进程锁 · 原子写（要那个目录的锁）· 删文件 ·
//!   把暂存区里的一份后端换进落点（[`Own::place_staged`]，部署那一趟由新传上去的那一份自己做）· 删落点那一份（[`Own::clear_landing`]，卸载那一趟）·
//!   留存区（落点旁边那层 `kept`）里留一份被盖掉的后端 · 列 · 删（[`Own::keep_backend`] · [`Own::kept_backends`] · [`Own::drop_kept_backend`]）。
//!   原子写：旁名出生即只给本人（`O_EXCL` ＋ 0600）→ 写满 → `sync_all` → 原子挪过去；挪不过去就删掉自己建的旁名。
//!   旁名带 pid ＋ 线程 ＋ 进程内序号，同一进程几个线程同时写同一份也不撞。

use super::Ro;
use copy_core::copy_text;
use copy_core::said::Said;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// 写自家状态的句柄。克隆便宜（两个根 ＋ 共用的写回器）；造只经 [`Own::issue`]。
///
/// 两个根，都是后端自己的家：
/// - 家目录底下的 `.cc-monitor`（[`Own::at_home`]，收 `relay_route_core` 那张表里「相对家目录」的名字，如 `.cc-monitor/chores.json`）；
/// - 数据目录（[`Own::root`] / [`Own::path`]，`CCM_DATA_DIR` 覆盖、否则同上那一个；历史注解 · 凭据文件 · 起会话账号记录住这里）。
#[derive(Clone, Debug)]
pub struct Own {
    /// 用户家目录；`None` = 这台没有家目录（`HOME` / `USERPROFILE` 都没有）。
    home: Option<PathBuf>,
    /// 数据目录；没有 ⇒ `None`，各写口照它们自己的「无主目录」那一句报。
    data: Option<PathBuf>,
    /// 写回器（克隆共用一份；[`Own::write_back`]）。
    back: Arc<WriteBack>,
}

impl Own {
    /// 家目录底下后端那一层的名字（`at_home` 收的名字必须以它打头）。后端生产段里这个名字只在这里写一次（`common::own_dir::DIR_NAME` 取它）。
    pub const HOME_DIR_NAME: &'static str = ".cc-monitor";
}

/// 本文件里的简写。
const HOME_DIR_NAME: &str = Own::HOME_DIR_NAME;

/// 目录锁放不掉时的回报（进日志）：本包造 `Own` 那一下登（先登的算）。
fn lock_release_failed(e: &std::io::Error) {
    tracing::warn!("目录锁没放掉（多半是换了线程落地，锁攥到那条线程退出为止）：{e}");
}

/// 数据目录底下的一条路径。只能由 [`Own::root`] / [`Own::path`] / [`OwnPath::join`] 拼出来。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnPath(PathBuf);

/// 持着的那个目录的跨进程锁。原子写要它，而且要的是**那份文件所在目录**的这一把。
/// 同一把锁的两种拿法：等到拿到为止（[`Own::lock`]，`platform::lock`）· 拿不到就算（[`Own::try_lock`]，常驻后端抢门牌那一把，随进程活着）。
pub struct OwnLock {
    dir: PathBuf,
    /// 锁本体（落地即放：只为它的 `Drop` 拿着，不读）。
    _held: crate::platform::lock::DirLock,
}

/// 相对名：至少一段、每段都是普通名字（没有 `..` · `.` · 根 · 盘符）。
fn relative_ok(rel: &str) -> bool {
    let p = Path::new(rel);
    p.components().next().is_some() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

impl OwnPath {
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// 往下拼一段相对名；不是相对名（空 · 绝对 · 含 `..`）⇒ 拒。
    pub fn join(&self, rel: &str) -> Result<OwnPath, Said> {
        if !relative_ok(rel) {
            return Err(copy_text("beOwnState.path.notRelative", &[("rel", rel)]).into());
        }
        Ok(OwnPath(crate::platform::paths::home_join(&self.0, rel)))
    }
}

impl Own {
    /// 启动时造一次：两个根取这台的家目录与数据目录（照进程环境）。
    #[expect(
        clippy::disallowed_methods,
        reason = "照进程环境那一形转给注入环境那一形：同一个造口，只许启动入口调"
    )]
    pub fn issue() -> Own {
        Own::issue_with(&|k| std::env::var(k).ok())
    }

    /// 同 [`Own::issue`]，环境由 `get` 答（启动入口的判据喂注入的环境；只许启动入口调，同一份名单管）。
    pub fn issue_with(get: &dyn Fn(&str) -> Option<String>) -> Own {
        platform_core::dir::on_release_failed(lock_release_failed);
        let own = Own {
            data: crate::platform::paths::data_home_from(get),
            home: crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into)),
            back: Arc::default(),
        };
        // 计量表先认得这两个根（数据层只按路径记读的那几笔，要先认得根才并得成 `.cc-monitor/…` 那一格）。
        own.meet_roots();
        own
    }

    /// 数据目录本身；这台没有家目录 ⇒ `None`。
    pub fn root(&self) -> Option<OwnPath> {
        self.data.clone().map(OwnPath)
    }

    /// 数据目录底下的 `rel`。没有家目录 ⇒ 拒（`beOwnState.path.noHome`）；`rel` 不是相对名 ⇒ 拒。
    pub fn path(&self, rel: &str) -> Result<OwnPath, Said> {
        self.root()
            .ok_or_else(|| Said::from(copy_text("beOwnState.path.noHome", &[])))?
            .join(rel)
    }

    /// 家目录底下的 `rel`（`relay_route_core` 那张表的写法）：必须以 `.cc-monitor` 那一段打头、往下全是普通名字。
    /// 家目录那一层本身不给（`.cc-monitor` 之外一个字节都写不到）。家说不出（没有 · 空串；判只在 `platform::paths::under_home`）⇒ 拒。
    pub fn at_home(&self, rel: &str) -> Result<OwnPath, Said> {
        let first = Path::new(rel).components().next();
        if !relative_ok(rel) || first != Some(Component::Normal(HOME_DIR_NAME.as_ref())) {
            return Err(copy_text("beOwnState.path.notRelative", &[("rel", rel)]).into());
        }
        crate::platform::paths::under_home(self.home.as_deref(), rel)
            .map(OwnPath)
            .map_err(|_| Said::from(copy_text("beOwnState.path.noHome", &[])))
    }

    /// 家目录底下后端那一层本身（`~/.cc-monitor`）。
    pub fn home_dir(&self) -> Result<OwnPath, Said> {
        self.at_home(HOME_DIR_NAME)
    }

    /// 建**一层**目录，建的那一下就是 0700；已在的不动；父目录不在 ⇒ 照实报错。
    pub fn ensure_dir(&self, dir: &OwnPath) -> std::io::Result<()> {
        create_dir_private(dir.as_path())
    }

    /// 后端自家目录那一层（[`own_dir`]：建的那一下 0700；已在 ⇒ 必须是本人的真目录，放宽了收回 0700，不合 ⇒ 拒、出声）。
    pub fn own_dir(&self, dir: &OwnPath) -> Result<(), Said> {
        own_dir(dir.as_path())
    }

    /// 拿 `dir` 的跨进程锁（阻塞到拿到为止；`dir` 要先在）。
    pub fn lock(&self, dir: &OwnPath) -> Result<OwnLock, Said> {
        Ok(OwnLock {
            dir: dir.0.clone(),
            _held: hold(dir.as_path())?,
        })
    }

    /// 试拿 `dir` 的独占锁、不等：别人持着 ⇒ `Ok(None)`。常驻后端抢门牌用（拿到的那一把随进程活着）。
    pub fn try_lock(&self, dir: &OwnPath) -> std::io::Result<Option<OwnLock>> {
        Ok(own_chan::try_hold(dir.as_path())?.map(|h| OwnLock {
            dir: dir.0.clone(),
            _held: h,
        }))
    }

    /// 整份原子写 `body`。`held` 必须是 `path` 所在那个目录的锁，不是 ⇒ 拒、一个字节不落。
    pub fn write(&self, path: &OwnPath, held: &OwnLock, body: &[u8]) -> Result<(), Said> {
        self.write_streamed(path, held, |f| f.write_all(body))
    }

    /// 同 [`Self::write`]，正文由 `fill` 流式往里写（大的缓存文件不先攒成整份；骨架落盘 `observe/skeleton.rs`）。
    pub fn write_streamed(
        &self,
        path: &OwnPath,
        held: &OwnLock,
        fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
    ) -> Result<(), Said> {
        self.write_metered(path, held, Synced::Yes, fill)
    }

    /// 两档整份写共用：写成了 ⇒ 照写下的字节数记一笔计量（状态那一档另记一次落盘）。
    fn write_metered(
        &self,
        path: &OwnPath,
        held: &OwnLock,
        synced: Synced,
        fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
    ) -> Result<(), Said> {
        let mut n = 0u64;
        write_streamed_as(path, held, synced, |f| {
            fill(&mut Counted {
                inner: f,
                n: &mut n,
            })
        })?;
        self.metered(
            path,
            super::meter::Event::Wrote {
                bytes: n,
                synced: synced == Synced::Yes,
            },
        );
        Ok(())
    }

    /// 记一笔计量（两个根在造句柄那一下已登）。
    fn metered(&self, path: &OwnPath, e: super::meter::Event) {
        super::meter::meter().note(path.as_path(), e);
    }

    /// 计量表登这个句柄的两个根：家里那一层 · 数据目录（已登的不重登）。造句柄的几处（`issue_with` 与判据的造法）各调一次。
    fn meet_roots(&self) {
        let m = super::meter::meter();
        if let Ok(h) = self.home_dir() {
            m.root(h.as_path());
        }
        if let Some(d) = &self.data {
            m.root(d);
        }
    }

    /// 同 [`Self::write`]，缓存那一档：不落盘（写满就换上去，不 `sync_all`、不落目录项；崩了最多旧的那一份或读出半份、当没有）。
    pub fn write_cache(&self, path: &OwnPath, held: &OwnLock, body: &[u8]) -> Result<(), Said> {
        self.write_streamed_cache(path, held, |f| f.write_all(body))
    }

    /// 同 [`Self::write_streamed`]，缓存那一档（同 [`Self::write_cache`]）。
    pub fn write_streamed_cache(
        &self,
        path: &OwnPath,
        held: &OwnLock,
        fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
    ) -> Result<(), Said> {
        self.write_metered(path, held, Synced::No, fill)
    }

    /// 往 `path` 末尾追加 `body`（不在就建，只给本人）。`held` 必须是 `path` 所在那个目录的锁，不是 ⇒ 拒、一个字节不落。
    /// 一次 `O_APPEND` 写：读者可能看到写了一半的末尾，调用方的格式要认得出半截（账本日志：没有收尾换行的那一行不算）。
    #[expect(
        clippy::disallowed_methods,
        reason = "自家状态的写：只追加开 `Own` 发的那一份（0600）"
    )]
    pub fn append(&self, path: &OwnPath, held: &OwnLock, body: &[u8]) -> Result<(), Said> {
        if path.0.parent() != Some(held.dir.as_path()) {
            return Err(copy_text(
                "beOwnState.write.lockMismatch",
                &[("path", &path.0.display().to_string())],
            )
            .into());
        }
        // 在就只追加打开；不在 ⇒ 经 `create_private` 建（出生即只给本人：unix 0600 · Windows 只给本人的 DACL），
        // 建的那一下撞上别人刚建好的 ⇒ 回头追加打开。锁攥着，没有第二个写者，新建的那份从头写就是追加。
        let open = || std::fs::OpenOptions::new().append(true).open(&path.0);
        open()
            .or_else(|e| match e.kind() {
                // 新建的那一份：目录项也落盘（断电后整份不在的那一种），同原子写换上去之后那一步。
                std::io::ErrorKind::NotFound => creds_core::perm::create_private(&path.0)
                    .and_then(|f| platform_core::atomic::settle_dir(&held.dir).map(|()| f))
                    .or_else(|e| match e.kind() {
                        std::io::ErrorKind::AlreadyExists => open(),
                        _ => Err(e),
                    }),
                _ => Err(e),
            })
            .and_then(|mut f| f.write_all(body).and_then(|()| f.sync_data()))
            .inspect(|()| {
                self.metered(
                    path,
                    super::meter::Event::Appended {
                        bytes: body.len() as u64,
                        synced: true,
                    },
                );
            })
            .map_err(|e| {
                Said::with_raw(
                    copy_text(
                        "reason.fs.writeFailed",
                        &[
                            ("path", &path.0.display().to_string()),
                            ("why", &copy_core::io_reason(e.kind())),
                        ],
                    ),
                    &e,
                )
            })
    }

    /// 删一份文件（不删目录）。方法名刻意不叫 `remove_file` / `rename`：那两个方法形是远端写那一层动词网的锚点
    /// （`readonly_guard::remote_write_layer`），本机这一层同名会被认成第二份远端写。
    #[expect(
        clippy::disallowed_methods,
        reason = "自家状态的写：删 `Own` 发的那一份"
    )]
    pub fn delete_file(&self, path: &OwnPath) -> std::io::Result<()> {
        std::fs::remove_file(&path.0)
    }

    /// 收掉一个自家目录：里面那一层的文件（套接字 · 事实文件 · 旁名）删掉，再删目录本身；不往下钻（里面有子目录 ⇒ 删目录那一下照实报错）。
    /// `held` 必须是这个目录自己的锁（托管终端收尾时攥着的那一把），不是 ⇒ 拒、一个字节不动。
    #[expect(
        clippy::disallowed_methods,
        reason = "自家状态的写：收掉 `Own` 发的那一个自家目录（攥着它自己的锁）"
    )]
    pub fn clear_dir(&self, dir: &OwnPath, held: &OwnLock) -> std::io::Result<()> {
        if held.dir != dir.0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "lock is not this directory's",
            ));
        }
        for e in Ro::read_dir(&dir.0)? {
            let e = e?;
            if e.file_type().is_ok_and(|t| !t.is_dir()) {
                std::fs::remove_file(e.path())?;
            }
        }
        std::fs::remove_dir(&dir.0)
    }

    /// 把暂存区里的一份（`~/.cc-monitor/staging/<name>`，`name` 只许一段名字）原子换进后端落点（`~/.cc-monitor/bin/ccm`）：
    /// 落点那层目录不在就建（0700），再 `rename(2)` 盖掉旧的（同在 `~/.cc-monitor` 下 ⇒ 同一块盘，落点在换的全程都在）。
    /// Windows 远端不承诺 ⇒ `Unsupported`。
    #[expect(
        clippy::disallowed_methods,
        reason = "自家状态的写：暂存区那一份换进后端落点，两头都在 `~/.cc-monitor` 下"
    )]
    pub fn place_staged(&self, name: &str) -> std::io::Result<()> {
        if cfg!(windows) {
            return Err(std::io::ErrorKind::Unsupported.into());
        }
        let bad = || std::io::Error::from(std::io::ErrorKind::InvalidInput);
        if !one_name(name) {
            return Err(bad());
        }
        let staged = self
            .at_home(&format!("{}/{name}", relay_route_core::STAGING_DIR_REL))
            .map_err(|_| bad())?;
        let landing = self
            .at_home(relay_route_core::BACKEND_LANDING_REL)
            .map_err(|_| bad())?;
        let bin = landing.0.parent().ok_or_else(bad)?;
        if let Some(home_dir) = bin.parent() {
            create_dir_private(home_dir)?;
        }
        create_dir_private(bin)?;
        std::fs::rename(&staged.0, &landing.0)
    }
}

impl Own {
    /// 删掉后端落点那一份（`~/.cc-monitor/bin/ccm`；是链接就删链接本身，不跟）：删了 ⇒ `true`，本来不在 ⇒ `false`。卸载那一趟用。
    #[expect(clippy::disallowed_methods, reason = "自家状态的写：删后端落点那一份")]
    pub fn clear_landing(&self) -> std::io::Result<bool> {
        let landing = self
            .at_home(relay_route_core::BACKEND_LANDING_REL)
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        match std::fs::remove_file(&landing.0) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// 留存区那一层：落点那层 `bin` 底下的 [`relay_route_core::BACKEND_KEPT_DIR_NAME`]。
    fn kept_dir(&self) -> Result<OwnPath, Said> {
        let bin = Path::new(relay_route_core::BACKEND_LANDING_REL)
            .parent()
            .and_then(Path::to_str)
            .unwrap_or_default();
        self.at_home(bin)?
            .join(relay_route_core::BACKEND_KEPT_DIR_NAME)
    }

    /// 把一份被盖掉的后端字节整份原子写进留存区的 `name`（一段名字；已在 ⇒ 盖掉；0600，修改时间就是留下的那一刻）。
    /// 留存区那层目录照自家目录建 / 核（[`Self::own_dir`]）；落点那层 `bin` 要先在。
    pub fn keep_backend(&self, name: &str, bytes: &[u8]) -> Result<(), Said> {
        if !one_name(name) {
            return Err(copy_text("beOwnState.path.notRelative", &[("rel", name)]).into());
        }
        let dir = self.kept_dir()?;
        self.own_dir(&dir)?;
        let held = self.lock(&dir)?;
        self.write(&dir.join(name)?, &held, bytes)
    }

    /// 留存区里那几份：`(名字, 修改时间)`；留存区不在 · 列不出 ⇒ 空。只认普通文件。
    pub fn kept_backends(&self) -> Vec<(String, std::time::SystemTime)> {
        let Ok(dir) = self.kept_dir() else {
            return Vec::new();
        };
        let Ok(entries) = Ro::read_dir(dir.as_path()) else {
            return Vec::new();
        };
        entries
            .filter_map(|e| {
                let e = e.ok()?;
                let m = e.metadata().ok().filter(|m| m.is_file())?;
                Some((e.file_name().into_string().ok()?, m.modified().ok()?))
            })
            .collect()
    }

    /// 删留存区里的一份（`name` 只许一段名字）。
    pub fn drop_kept_backend(&self, name: &str) -> std::io::Result<()> {
        if !one_name(name) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let dir = self
            .kept_dir()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        self.delete_file(&OwnPath(dir.0.join(name)))
    }
}

/// **订阅号凭据的窄句柄**：一个号的配置目录里那一份凭据文件 ＋ 那一家写它、续它时拿的几把 `mkdir` 锁目录
/// （续期：配置目录里一把 · 旁边一把；整份写：配置目录里一把）。
/// 能写的只有这几处：整份原子写那份文件（要配置目录的跨进程锁）· 建 / 删那几把锁目录。配置目录本身与里面别的文件一个都碰不到。
/// 只能由 [`Own::account_creds`] 造（写自家状态的句柄才铸得出它）；名字由登记那一家的那一形给（一段名字，不许带分隔符）。
pub struct AccountCreds {
    dir: PathBuf,
    file: PathBuf,
    inside: Option<PathBuf>,
    beside: Option<PathBuf>,
    write: Option<(PathBuf, WriteLockForm)>,
}

/// 整份写锁是哪一形：`mkdir` 锁目录 · 那份文件上的排他文件锁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteLockForm {
    Dir,
    File,
}

/// 持着的那把文件锁（[`AccountCreds::try_file_lock`] · [`McpLoginsFile::try_file_lock`]）：落地即放（关掉描述符，系统放锁）。
pub struct FileLockHeld {
    _file: std::fs::File,
}

/// 配置目录的跨进程锁（[`AccountCreds::lock`]）：写那份凭据要它。
pub struct CredsLock {
    _held: crate::platform::lock::DirLock,
}

/// 那几把锁目录里的哪一把。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenewLock {
    /// 配置目录里那一把续期锁（`<目录>/<inside>`）。
    Inside,
    /// 配置目录旁边那一把续期锁（`<目录><beside>`）。
    Beside,
    /// 配置目录里那一把整份写锁（`<目录>/<write>`；`mkdir` 那一形才建 / 删，文件锁那一形经 [`AccountCreds::try_file_lock`]）。
    Write,
}

/// 一段名字：非空、只一段普通名字（没有分隔符 · `..` · `.`）。
fn one_name(n: &str) -> bool {
    let mut c = Path::new(n).components();
    matches!(c.next(), Some(Component::Normal(_))) && c.next().is_none() && !n.contains(['/', '\\'])
}

impl Own {
    /// 铸一个号的凭据窄句柄：`dir` 是那个号的配置目录，`file` / `inside` / `write` 是那一家登记的凭据文件名与里面那几把锁的名字
    /// （一段名字），`beside` 是旁边那把锁接在目录名后面的后缀（不许带分隔符）。名字不合 ⇒ 拒。
    pub fn account_creds(
        &self,
        dir: &Path,
        file: &str,
        inside: Option<&str>,
        beside: Option<&str>,
        write: Option<(&str, WriteLockForm)>,
    ) -> Result<AccountCreds, Said> {
        let bad = |n: &str| Said::from(copy_text("beOwnState.path.notRelative", &[("rel", n)]));
        for n in [Some(file), inside, write.map(|(n, _)| n)]
            .into_iter()
            .flatten()
        {
            if !one_name(n) {
                return Err(bad(n));
            }
        }
        if let Some(sfx) = beside {
            if sfx.is_empty() || sfx.contains(['/', '\\']) {
                return Err(bad(sfx));
            }
        }
        Ok(AccountCreds {
            dir: dir.to_path_buf(),
            file: dir.join(file),
            inside: inside.map(|n| dir.join(n)),
            beside: beside.map(|sfx| {
                let mut s = dir.as_os_str().to_os_string();
                s.push(sfx);
                PathBuf::from(s)
            }),
            write: write.map(|(n, form)| (dir.join(n), form)),
        })
    }
}

impl AccountCreds {
    /// 那份凭据文件（读用）。
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// 那一把锁目录在哪（读它的修改时刻用；没登记 · 名字不是一段名字 ⇒ `None`）。
    pub fn lock_path(&self, which: &RenewLock) -> Option<PathBuf> {
        match which {
            RenewLock::Inside => self.inside.clone(),
            RenewLock::Beside => self.beside.clone(),
            RenewLock::Write => self.write.as_ref().map(|(p, _)| p.clone()),
        }
    }

    /// 拿配置目录的跨进程锁（阻塞到拿到为止）。
    pub fn lock(&self) -> Result<CredsLock, Said> {
        Ok(CredsLock {
            _held: hold(&self.dir)?,
        })
    }

    /// 建那一把锁目录：建成 ⇒ `true`（持有）；已在 ⇒ `false`；那一把没登记 ⇒ `false`；整份写锁登记的是文件锁那一形 ⇒ `Err`。
    pub fn make_lock(&self, which: &RenewLock) -> std::io::Result<bool> {
        // 文件锁那一形不建目录（建了就成了那一家认不得的东西）。
        if *which == RenewLock::Write && self.write_lock_form() == Some(WriteLockForm::File) {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
        }
        let Some(p) = self.lock_path(which) else {
            return Ok(false);
        };
        make_lock(&p)
    }

    /// 整份写锁登记的是哪一形；没登记 ⇒ `None`。
    pub fn write_lock_form(&self) -> Option<WriteLockForm> {
        self.write.as_ref().map(|(_, f)| *f)
    }

    /// 拿整份写锁（文件锁那一形）：那份锁文件不在就建（只给本人），拿排他锁、不等。
    /// 拿到 ⇒ `Some`（落地即放）；别人持着 ⇒ `None`；没登记 · 登记的是 `mkdir` 那一形 ⇒ `Err(InvalidInput)`。
    pub fn try_file_lock(&self) -> std::io::Result<Option<FileLockHeld>> {
        let Some((p, WriteLockForm::File)) = &self.write else {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
        };
        try_lock_file(p)
    }

    /// 删那一把锁目录（只删空目录）。
    #[expect(
        clippy::disallowed_methods,
        reason = "凭据窄句柄续期那把 `mkdir` 锁：删空的锁目录"
    )]
    pub fn drop_lock(&self, which: &RenewLock) -> std::io::Result<()> {
        match self.lock_path(which) {
            Some(p) => std::fs::remove_dir(p),
            None => Ok(()),
        }
    }

    /// 整份原子写那份凭据（agent 的文件：权限照原样，原来不在 ⇒ 出生即只给本人）。`held` 是配置目录那一把（[`AccountCreds::lock`]）。
    /// 那份是符号链接 ⇒ 写到它指着的那一份，链接原样留着（[`link_target`]）。
    pub fn write(&self, _held: &CredsLock, body: &[u8]) -> Result<(), Said> {
        agent_write(&link_target(&self.file), body)
    }
}

/// **MCP 登录文件的窄句柄**：一个号的配置目录里那一份 MCP 登录文件（那一家登记的 `McpLogins.file`）＋ 这一下要拿的那几把锁
/// （铸的那一下就定死：`mkdir` 锁目录是配置目录里一段名字；文件锁是配置目录里一段名字，或一层子目录里的一段名字）。
/// 能写的只有这几处：整份原子写那份文件（要配置目录的跨进程锁）· 建 / 删铸时登记的那几把锁目录 · 建铸时登记的那几份锁文件
/// （与它们那一层子目录）。配置目录本身与里面别的文件一个都碰不到。只能由 [`Own::mcp_logins_file`] 造；锁按登记的序号点。
pub struct McpLoginsFile {
    dir: PathBuf,
    file: PathBuf,
    locks: Vec<(PathBuf, LoginLockForm)>,
}

/// MCP 登录文件那一把锁是哪一形：`mkdir` 锁目录 · 一份文件上的排他文件锁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginLockForm {
    Dir,
    File,
}

/// 一把文件锁的相对名字：一段名字，或「一层子目录 / 一段名字」。
fn lock_rel(n: &str) -> bool {
    let parts: Vec<&str> = n.split('/').collect();
    !n.contains('\\') && (1..=2).contains(&parts.len()) && parts.iter().all(|p| one_name(p))
}

impl Own {
    /// 铸一个号的 MCP 登录文件窄句柄：`dir` 是那个号的配置目录，`file` 是那一家登记的文件名（一段名字），
    /// `locks` 是这一下要拿的那几把（相对名字 ＋ 形；`mkdir` 那一形只许一段名字）。名字不合 ⇒ 拒。
    pub fn mcp_logins_file(
        &self,
        dir: &Path,
        file: &str,
        locks: &[(String, LoginLockForm)],
    ) -> Result<McpLoginsFile, Said> {
        let bad = |n: &str| Said::from(copy_text("beOwnState.path.notRelative", &[("rel", n)]));
        if !one_name(file) {
            return Err(bad(file));
        }
        for (n, form) in locks {
            let ok = match form {
                LoginLockForm::Dir => one_name(n),
                LoginLockForm::File => lock_rel(n),
            };
            if !ok {
                return Err(bad(n));
            }
        }
        Ok(McpLoginsFile {
            dir: dir.to_path_buf(),
            file: dir.join(file),
            locks: locks.iter().map(|(n, f)| (dir.join(n), *f)).collect(),
        })
    }
}

impl McpLoginsFile {
    /// 那份 MCP 登录文件（读用）。
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// 铸时登记的第 `i` 把锁在哪、是哪一形（读它的修改时刻用；没有这一把 ⇒ `None`）。
    pub fn lock_at(&self, i: usize) -> Option<(&Path, LoginLockForm)> {
        self.locks.get(i).map(|(p, f)| (p.as_path(), *f))
    }

    /// 拿配置目录的跨进程锁（阻塞到拿到为止）。
    pub fn lock(&self) -> Result<CredsLock, Said> {
        Ok(CredsLock {
            _held: hold(&self.dir)?,
        })
    }

    /// 第 `i` 把那一形不对 / 没有这一把 ⇒ `Err(InvalidInput)`。
    fn form_at(&self, i: usize, want: LoginLockForm) -> std::io::Result<&Path> {
        match self.lock_at(i) {
            Some((p, f)) if f == want => Ok(p),
            _ => Err(std::io::Error::from(std::io::ErrorKind::InvalidInput)),
        }
    }

    /// 建第 `i` 把 `mkdir` 锁：建成 ⇒ `true`（持有）；已在 ⇒ `false`。
    pub fn make_dir_lock(&self, i: usize) -> std::io::Result<bool> {
        make_lock(self.form_at(i, LoginLockForm::Dir)?)
    }

    /// 删第 `i` 把 `mkdir` 锁（只删空目录）。
    #[expect(
        clippy::disallowed_methods,
        reason = "MCP 登录文件窄句柄：那一家定的 `mkdir` 锁，删空的锁目录"
    )]
    pub fn drop_dir_lock(&self, i: usize) -> std::io::Result<()> {
        std::fs::remove_dir(self.form_at(i, LoginLockForm::Dir)?)
    }

    /// 拿第 `i` 把文件锁、不等：子目录不在就建（只给本人），锁文件不在就建（只给本人、不截断）。
    /// 拿到 ⇒ `Some`（落地即放）；别人持着 ⇒ `None`。
    pub fn try_file_lock(&self, i: usize) -> std::io::Result<Option<FileLockHeld>> {
        let p = self.form_at(i, LoginLockForm::File)?;
        if let Some(sub) = p.parent().filter(|d| *d != self.dir) {
            match create_dir_private(sub) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        try_lock_file(p)
    }

    /// 整份原子写那份文件（agent 的文件：权限照原样，原来不在 ⇒ 出生即只给本人）。`held` 是配置目录那一把（[`McpLoginsFile::lock`]）。
    /// 那份是符号链接 ⇒ 写到它指着的那一份，链接原样留着（[`link_target`]）。
    pub fn write(&self, _held: &CredsLock, body: &[u8]) -> Result<(), Said> {
        agent_write(&link_target(&self.file), body)
    }
}

/// 打开（不在就建、只给本人、不截断）一份锁文件，拿排他锁、不等：拿到 ⇒ `Some`（落地即放）；别人持着 ⇒ `None`。
/// 两只凭据 · 登录窄句柄的文件锁都经这一处。
#[expect(
    clippy::disallowed_methods,
    reason = "凭据窄句柄 · MCP 登录文件窄句柄的文件锁：打开（不在就建、0600、不截断）那一份锁文件，拿排他锁（那一家定的锁协议）"
)]
fn try_lock_file(p: &Path) -> std::io::Result<Option<FileLockHeld>> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    let file = o.open(p)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(FileLockHeld { _file: file })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// **诊断文件的窄句柄**：宿主交的那一份（`CCM_BACKEND_STDERR_LOG`，或一次性模式落的家里那一份）＋ 旁边那份旧的。
/// 能做的只有三件：`O_EXCL` 新建当前那份 · 把当前那份原子挪成旧的（盖掉上一份旧的）· 只追加一整行（不在就新建、只给本人）。
/// 不建目录、不截断、别的文件一个都碰不到。造只经 [`DiagLog::issue`]（只许启动入口，同一份名单管）。
#[derive(Clone, Debug)]
pub struct DiagLog {
    cur: PathBuf,
    old: PathBuf,
}

/// 新建出来的当前那份：只会写、只交得出 fd（给 fd 2 指过去用）。
#[derive(Debug)]
pub struct DiagFile(std::fs::File);

impl DiagLog {
    /// 认下交来的那一份（旧的那份落在同目录：`stderr.log` ⇒ `stderr.old.log`）。
    pub fn issue(cur: PathBuf) -> DiagLog {
        let old = cur.with_extension("old.log");
        DiagLog { cur, old }
    }

    /// 当前那份。
    pub fn cur(&self) -> &Path {
        &self.cur
    }

    /// 旧的那份。
    pub fn old(&self) -> &Path {
        &self.old
    }

    /// 当前那份原子挪成旧的：挪了 ⇒ `true`；当前那份不在 ⇒ `false`。
    #[expect(
        clippy::disallowed_methods,
        reason = "诊断文件窄句柄：当前那份挪成旧的（同目录两个名字）"
    )]
    pub fn roll(&self) -> std::io::Result<bool> {
        match std::fs::rename(&self.cur, &self.old) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// 诊断文件的打开选项与落地：unix 上 0600（只给本人）。两口共用这一处。
    #[expect(
        clippy::disallowed_methods,
        reason = "诊断文件窄句柄：`O_EXCL` 新建 · 只追加两种开法（0600）"
    )]
    fn open_cur(&self, create_new: bool, append: bool) -> std::io::Result<DiagFile> {
        let mut o = std::fs::OpenOptions::new();
        if create_new {
            o.write(true).create_new(true);
        }
        if append {
            o.append(true).create(true);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            o.mode(0o600);
        }
        o.open(&self.cur).map(DiagFile)
    }

    /// `O_EXCL` 新建当前那份（已在 ⇒ 照实报错，不截断；只给本人）。
    pub fn create(&self) -> std::io::Result<DiagFile> {
        self.open_cur(true, false)
    }

    /// 只追加一整行（`O_APPEND`，不在就新建、只给本人；目录不在 ⇒ `Err`，不替它建）。
    pub fn append_line(&self, line: &[u8]) -> std::io::Result<()> {
        let mut f = self.open_cur(false, true)?;
        f.write_all(line)
    }
}

impl std::io::Write for DiagFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

#[cfg(unix)]
impl std::os::fd::AsFd for DiagFile {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

/// 后端自家目录**建的那一下**给的权限位：只给本人（远端 SFTP 部署建目录用同一个数；值住 `platform_core::dir`，monitor 同一个）。
pub const PRIVATE_DIR_MODE: u32 = platform_core::dir::PRIVATE_DIR_MODE;

/// 建**一层**目录、建的那一下就是 0700；已在的不动；父目录不在 ⇒ 照实报错。建法只有一处（`platform_core::dir::private_dir`，
/// monitor 同一份）。[`Own::ensure_dir`] 与 [`own_dir`] 的本体。
fn create_dir_private(dir: &Path) -> std::io::Result<()> {
    platform_core::dir::private_dir(dir)
}

/// 建一把 `mkdir` 锁目录（那一家定的锁协议）：建成 ⇒ `true`（持有）；已在 ⇒ `false`。两只凭据 · 登录窄句柄都经这一处。
#[expect(
    clippy::disallowed_methods,
    reason = "凭据窄句柄 · MCP 登录文件窄句柄那几把 `mkdir` 锁：建一层锁目录（那一家定的锁协议）"
)]
fn make_lock(p: &Path) -> std::io::Result<bool> {
    match std::fs::create_dir(p) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// **后端自家目录**（一处实现）：建一层，建的那一下 0700；已在 ⇒ 核它是本人的真目录：`lstat` 不是链接（定死这一条：
/// 不认「解开后仍在家下」）· 是目录 · 属主是本人；组 / 他人有权 ⇒ 当场收回 0700（自家目录，收紧不丢东西）。
/// 链接 · 不是目录 · 不是本人的 ⇒ 拒、出声，盘上一个字节不改。
/// 两种写句柄都经这里：`Own` 发的路径（[`Own::own_dir`]：门牌那一层 · 换装锁）· 文件管理面的暂存区（`Face::own_dir`）——
/// 收在两者共用的这一层，不收进哪一个句柄。远端那一份（`ssh-dial/sftp.rs::own_root`）是同一条规矩的 SFTP 版（不是链接 · 解开仍在家下）。
/// 非 unix：只核链接与目录（属主 · 权限位那两问在 Windows 上是 ACL，这里不量）。
#[cfg_attr(
    unix,
    expect(
        clippy::disallowed_methods,
        reason = "后端自家目录组 / 他人有权 ⇒ 收回 0700（收紧，不丢东西）"
    )
)]
pub(crate) fn own_dir(dir: &Path) -> Result<(), Said> {
    let shown = dir.display().to_string();
    let io = |e: std::io::Error| {
        Said::with_raw(
            copy_text(
                "beOwnState.dir.unreadable",
                &[("dir", &shown), ("why", &copy_core::io_reason(e.kind()))],
            ),
            &e,
        )
    };
    // 「已在」不在这里回错：那里是链接 · 文件 · 别人的目录，各有一句，照下面逐项判（建目录那一口只在那里是目录时才把「已在」算成）。
    match create_dir_private(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        r => r.map_err(io)?,
    }
    let md = Ro::symlink_metadata(dir).map_err(io)?;
    if md.file_type().is_symlink() {
        return Err(copy_text("beOwnState.dir.link", &[("dir", &shown)]).into());
    }
    if !md.is_dir() {
        return Err(copy_text("beOwnState.dir.notDir", &[("dir", &shown)]).into());
    }
    #[cfg(unix)]
    {
        // SAFETY：`geteuid` 没有参数、不会失败。
        if Ro::uid(&md) != Some(unsafe { libc::geteuid() }) {
            return Err(copy_text("beOwnState.dir.notMine", &[("dir", &shown)]).into());
        }
        let mode = Ro::mode(&md).unwrap_or(0);
        if mode & 0o077 != 0 {
            let private = Ro::perms_from_mode(PRIVATE_DIR_MODE).expect("unix 有权限位");
            std::fs::set_permissions(dir, private).map_err(|e| {
                Said::with_raw(
                    copy_text(
                        "beOwnState.dir.tooWide",
                        &[
                            ("dir", &shown),
                            ("mode", &format!("{:04o}", mode & 0o7777)),
                            ("why", &copy_core::io_reason(e.kind())),
                        ],
                    ),
                    &e,
                )
            })?;
            tracing::info!(
                "后端自家目录 {shown} 权限 {:04o} ⇒ 收回 0700",
                mode & 0o7777
            );
        }
    }
    Ok(())
}

/// `at` 在不在这台的后端自家目录（`<家>/.cc-monitor`，家解开再比；`at` 由调用方解开）底下、且那个目录是本人的真目录（不是链接）。
/// 答不出家在哪 · 那一层不在 / 是链接 ⇒ `false`。文件管理面新建的东西收不收紧按它判。
pub fn inside_own_dir(at: &Path) -> bool {
    let Some(home) = crate::platform::paths::home_dir() else {
        return false;
    };
    let home = Ro::canonicalize(&home).unwrap_or(home);
    let dir = home.join(HOME_DIR_NAME);
    at.starts_with(&dir)
        && Ro::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

/// 拿一个目录的跨进程锁（阻塞到拿到为止）：本文件里两种句柄（[`Own::lock`] · [`AccountCreds::lock`]）都经这一处。
#[expect(
    clippy::disallowed_methods,
    reason = "自家状态写句柄 `Own::lock` 与凭据窄句柄 `AccountCreds::lock` 的本体（同一处拿）：原子写的签名要这把锁的守卫 ⇒ 写自家状态的每一份都在锁里写；它自己不读—改—写任何一份"
)]
fn hold(dir: &Path) -> Result<crate::platform::lock::DirLock, Said> {
    crate::platform::lock::hold(dir)
}

/// 一个号的凭据 · MCP 登录文件真正落在哪：不是链接（含不在）⇒ 它自己；是链接 ⇒ 一跳跳解到不是链接的那一份
/// （相对链接照链接所在目录解；指着的那一份不在 ⇒ 就写那里）。原子写换的是那一份，号目录里的链接不动。
/// 解不动（读不出链接 · 跳满 [`LINK_HOPS`] 还是链接，多半成环）⇒ 停在那一跳，原子写照常写或照实报错。
fn link_target(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    for _ in 0..LINK_HOPS {
        if !Ro::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            break;
        }
        let Ok(to) = Ro::read_link(&at) else {
            break;
        };
        at = match at.parent() {
            Some(dir) if to.is_relative() => dir.join(to),
            _ => to,
        };
    }
    at
}

/// 解链接最多跳几跳（同 Linux 解路径的上限）。
const LINK_HOPS: usize = 40;

/// 进程内序号：同一线程连写两次也换一个旁名。
static SEQ: AtomicU64 = AtomicU64::new(0);

/// 原子写卡在哪一步 ⇒ 那一句（只有路径与原因词，系统原话进 `raw`）：建 · 写旁名报旁名；换上去报两头；
/// 落盘那一步（换上去了、目录项没落稳：正文已在目标上，断电可能丢掉这一次）报目标。
fn write_failed(
    path: &Path,
    tmp: &Path,
    platform_core::atomic::AtomicFail { stage, err }: platform_core::atomic::AtomicFail,
) -> Said {
    use platform_core::atomic::Stage;
    let tmp_s = tmp.display().to_string();
    let w = copy_core::io_reason(err.kind());
    let said = match stage {
        Stage::CreateTmp | Stage::WriteTmp => copy_text(
            "beOwnState.write.tmpWriteFailed",
            &[("tmp", &tmp_s), ("why", &w)],
        ),
        Stage::Replace => copy_text(
            "beOwnState.write.renameFailed",
            &[
                ("tmp", &tmp_s),
                ("path", &path.display().to_string()),
                ("why", &w),
            ],
        ),
        Stage::Settle => copy_text(
            "reason.fs.writeFailed",
            &[("path", &path.display().to_string()), ("why", &w)],
        ),
    };
    Said::with_raw(said, &err)
}

/// 整份原子写一份自家文件（[`atomic_write_with`] 的正文是一段现成字节；判据直接调它）。
#[cfg(test)]
fn atomic_write(path: &Path, body: &[u8]) -> Result<(), Said> {
    atomic_write_with(path, Whose::Ours, |f| f.write_all(body))
}

/// 整份原子写一份 agent 的文件（凭据 · MCP 登录文件）：权限照目标原样（agent 的文件，只写内容、不动权限）。
fn agent_write(path: &Path, body: &[u8]) -> Result<(), Said> {
    atomic_write_with(path, Whose::Agents, |f| f.write_all(body))
}

/// 写的是谁的文件：决定换上去之后收不收回只给本人。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// cc-monitor 自己家里的：换上去之后收回只给本人。
    Ours,
    /// agent / 用户的：不收回 —— Windows 上换上去保目标原有的 ACL（换到一半退回换名那一形例外：旁名的 DACL 上去了）；
    /// unix 上只保模式位（读写执行那九位；属主 · 属组 · POSIX ACL 跟着新 inode 走）；目标不在 ⇒ 出生即只给本人。
    Agents,
}

/// 开旁名（出生即只给本人）；写 agent 的文件、目标在 ⇒ unix 上旁名改成目标原来的读写执行九位（换上去之后模式不变）。
/// 目标的元数据先读、再建旁名：读不动（不是「不在」）⇒ 不建，照实报错，不悄悄收成只给本人。
#[cfg_attr(
    unix,
    expect(
        clippy::disallowed_methods,
        reason = "原子写的旁名：这一下自己建的那一份设不上模式 ⇒ 删掉自己建的旁名"
    )
)]
fn open_side(tmp: &Path, path: &Path, whose: Whose) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    let keep = match (whose, Ro::metadata(path)) {
        (Whose::Agents, Ok(m)) => {
            use std::os::unix::fs::PermissionsExt as _;
            Some(std::fs::Permissions::from_mode(
                m.permissions().mode() & 0o777,
            ))
        }
        (Whose::Agents, Err(e)) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => None,
    };
    #[cfg(not(unix))]
    let _ = (path, whose);
    let f = creds_core::perm::create_private(tmp)?;
    #[cfg(unix)]
    if let Some(p) = keep {
        if let Err(e) = f.set_permissions(p) {
            drop(f);
            // 旁名是这一下自己建的：设不上模式 ⇒ 删掉它再回错（主错误已在回；删不掉只剩一份只给本人的旁名）。
            if let Err(r) = std::fs::remove_file(tmp) {
                tracing::warn!("旁名 {} 没删掉：{r}", tmp.display());
            }
            return Err(e);
        }
    }
    Ok(f)
}

/// 原子写（全后端一份）：旁名在这里起（`side_name::own_tmp`），建法交 `creds_core::perm::create_private`（Windows 上出生即只给本人的 DACL），
/// 「写满 → 落盘 → 换上去（Windows 保目标 ACL）→ 失败删旁名」只经 `platform_core::atomic::write_atomic`（monitor 同一份）。
/// 正文由 `fill` 往里写（流式写的那一形不用先攒整份）。那一句只有路径与原因词，系统原话进 `raw`；都不带内容。
fn atomic_write_with(
    path: &Path,
    whose: Whose,
    fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
) -> Result<(), Said> {
    atomic_write_as(path, whose, Synced::Yes, fill)
}

/// 落盘那一档：状态 `sync_all`（`write_atomic`）· 缓存不落盘（`write_atomic_unsynced`）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Synced {
    Yes,
    No,
}

/// 往里写的时候顺手数字节（计量那一笔照它记）。
struct Counted<'a> {
    inner: &'a mut dyn std::io::Write,
    n: &'a mut u64,
}

impl std::io::Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let k = self.inner.write(buf)?;
        *self.n += k as u64;
        Ok(k)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// 自家文件那两档写口共用：先核 `held` 是那份文件所在目录的锁，不是 ⇒ 拒、一个字节不落。
fn write_streamed_as(
    path: &OwnPath,
    held: &OwnLock,
    synced: Synced,
    fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
) -> Result<(), Said> {
    if path.0.parent() != Some(held.dir.as_path()) {
        return Err(copy_text(
            "beOwnState.write.lockMismatch",
            &[("path", &path.0.display().to_string())],
        )
        .into());
    }
    atomic_write_as(&path.0, Whose::Ours, synced, fill)
}

/// [`atomic_write_with`] 的本体，落盘那一档由 `synced` 定。
fn atomic_write_as(
    path: &Path,
    whose: Whose,
    synced: Synced,
    fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
) -> Result<(), Said> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(copy_text(
            "beOwnState.write.noParent",
            &[("path", &path.display().to_string())],
        )
        .into());
    };
    let tmp = dir.join(super::side_name::own_tmp(
        name,
        std::process::id(),
        std::thread::current().id(),
        SEQ.fetch_add(1, Ordering::Relaxed),
    ));
    let side = |t: &Path| open_side(t, path, whose);
    let wrote = match synced {
        Synced::Yes => platform_core::atomic::write_atomic(path, &tmp, side, |f| fill(f)),
        Synced::No => platform_core::atomic::write_atomic_unsynced(path, &tmp, side, |f| fill(f)),
    };
    wrote.map_err(|fail| write_failed(path, &tmp, fail))?;
    if whose == Whose::Agents {
        return Ok(());
    }
    // 自家文件：换上去那一下 Windows 保的是目标原来的 ACL（手放宽过的收不回来）⇒ 再收回一次只给本人。收不回只进日志：
    // 正文已换上，读的那一侧照权限判报宽。
    if let Err(e) = creds_core::perm::restrict_private(path) {
        tracing::warn!("自家状态 {} 写好了，没收回只给本人：{e}", path.display());
    }
    Ok(())
}

// ── 写回器：缓存去抖合写 · 指纹一样跳过 · 正常退出冲刷 · 按名登记的退出口 ──────────────────────────

/// 出这一份要写下的整份字节的那一手（写的那一刻才调：内存那一份此刻什么样就写什么；出不来 ⇒ 这一回不写）。
pub type Body = Arc<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

/// 正常退出时调的那一手。
pub type AtExit = Arc<dyn Fn() + Send + Sync>;

/// 写回器（每个 [`Own`] 一份，克隆共用）：只有开了的（[`Own::arm_write_back`]）才落盘；没开的照收登记、一个字节不落。
#[derive(Default)]
struct WriteBack {
    armed: AtomicBool,
    /// 按文件路径一格（各格自己一把锁：出字节 → 比指纹 → 写都在那一格的锁里，同一份不会旧的盖新的）。
    slots: Mutex<BTreeMap<PathBuf, Arc<Mutex<Slot>>>>,
    /// 按名登记的退出口（登记的先后；同名换掉那一手、位置不动）。
    flushes: Mutex<Vec<(String, AtExit)>>,
    /// 退出压实的账本（按日志路径一格）。
    compacts: Mutex<BTreeMap<PathBuf, AtExit>>,
}

impl std::fmt::Debug for WriteBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriteBack")
            .field("armed", &self.armed.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// 一份缓存那一格：从根往下要先在的那几层（最后一层是它所在那层）· 它 · 去抖多久 · 上一回落在哪一刻 ·
/// 上一回写下（或装回）的指纹 · 脏没脏 · 出字节的那一手（落过就放掉，下一次登记再给）。
struct Slot {
    dirs: Vec<OwnPath>,
    file: OwnPath,
    every_ms: u64,
    last_at: Option<u64>,
    last_fp: Option<u64>,
    dirty: bool,
    body: Option<Body>,
}

/// 进程里开着的那一个（正常退出冲刷照它；只有 [`Own::arm_write_back`] 登，先登的算）。
static ARMED: std::sync::OnceLock<Own> = std::sync::OnceLock::new();

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 一份字节的指纹（只在本进程里比「跟上一回写下的一样不一样」，不落盘）。
fn fingerprint(body: &[u8]) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    body.hash(&mut h);
    h.finish()
}

impl Slot {
    /// 出字节 → 与上一回写下的指纹比 → 不同就建好那几层、在它那一层的锁里写（缓存那一档）。回写了几字节；
    /// 一样 · 出不来 · 写不成 ⇒ `None`（写不成记一行日志：缓存）。落过这一下就不再脏、放掉出字节那一手。
    /// 正常退出那一下（`now` 没给）锁只试不等：别人攥着 ⇒ 这一份不落（缓存，下次起来照源头重算），不让收场卡在锁上。
    fn land(&mut self, own: &Own, now: Option<u64>) -> Option<u64> {
        self.dirty = false;
        if now.is_some() {
            self.last_at = now;
        }
        let body = (self.body.take()?)()?;
        let fp = fingerprint(&body);
        if self.last_fp == Some(fp) {
            own.metered(&self.file, super::meter::Event::SameSkipped);
            return None;
        }
        let dir = self.dirs.last()?;
        for d in &self.dirs {
            if let Err(e) = own.ensure_dir(d) {
                tracing::debug!("cache dir {} not made: {e}", d.0.display());
                return None;
            }
        }
        let held = match now {
            Some(_) => own.lock(dir).map(Some),
            None => own.try_lock(dir).map_err(|e| Said::from(e.to_string())),
        };
        let written = match held {
            Ok(Some(held)) => own.write_cache(&self.file, &held, &body),
            Ok(None) => {
                tracing::debug!("cache {} not flushed: dir locked", self.file.0.display());
                return None;
            }
            Err(e) => Err(e),
        };
        match written {
            Ok(()) => {
                self.last_fp = Some(fp);
                Some(body.len() as u64)
            }
            Err(e) => {
                tracing::debug!(
                    "cache {} not written back: {}",
                    self.file.0.display(),
                    e.logged()
                );
                None
            }
        }
    }
}

impl Own {
    /// 开写回器（流模式起来时那一下；一次性 · ccm 不开）：之后登记的缓存照去抖落盘、正常退出时冲刷。进程里先开的那一个算。
    pub fn arm_write_back(&self) {
        self.back.armed.store(true, Ordering::Relaxed);
        if ARMED.set(self.clone()).is_err() {
            tracing::debug!("write-back already armed in this process; keeping the first one");
        }
    }

    /// 写回器开着没有。
    pub fn write_back_armed(&self) -> bool {
        self.back.armed.load(Ordering::Relaxed)
    }

    /// 登记「`file` 这一份脏了」（`dirs` 是从根往下要先在的那几层，最后一层是它所在那层；落的那一下才建），换上最新出字节的那一手：
    /// 开着、头一回或离上一回落过了 `every_ms` ⇒ 当场出字节，与上一回写下（或 [`Own::write_back_seen`] 记的装回那一份）指纹一样不写、
    /// 不一样整份写（缓存那一档）；没到点 ⇒ 留着脏（等下一次登记或正常退出冲刷）。不开定时器。回这一下写了几字节（没写 ⇒ `None`）。
    pub fn write_back(
        &self,
        dirs: &[OwnPath],
        file: &OwnPath,
        every_ms: u64,
        now_ms: u64,
        body: Body,
    ) -> Option<u64> {
        let slot = self.slot(dirs, file, every_ms);
        let mut s = locked(&slot);
        s.body = Some(body);
        s.dirty = true;
        if !self.write_back_armed() {
            return None;
        }
        let due = s
            .last_at
            .is_none_or(|t| now_ms < t || now_ms - t >= s.every_ms);
        if !due {
            self.metered(file, super::meter::Event::Merged);
            return None;
        }
        s.land(self, Some(now_ms))
    }

    /// 记下 `file` 盘上那一份（装回的）字节：之后要写的与它一样 ⇒ 不写。
    pub fn write_back_seen(&self, dirs: &[OwnPath], file: &OwnPath, every_ms: u64, body: &[u8]) {
        let slot = self.slot(dirs, file, every_ms);
        locked(&slot).last_fp = Some(fingerprint(body));
    }

    fn slot(&self, dirs: &[OwnPath], file: &OwnPath, every_ms: u64) -> Arc<Mutex<Slot>> {
        let mut slots = locked(&self.back.slots);
        Arc::clone(slots.entry(file.0.clone()).or_insert_with(|| {
            Arc::new(Mutex::new(Slot {
                dirs: dirs.to_vec(),
                file: file.clone(),
                every_ms,
                last_at: None,
                last_fp: None,
                dirty: false,
                body: None,
            }))
        }))
    }

    /// 按名登记一手正常退出时调的（同名换掉那一手、先后不动）：要在退出时把只在内存里的那一笔落下的模块用。收场不认识登记的是谁。
    pub fn on_exit(&self, name: &str, run: AtExit) {
        let mut f = locked(&self.back.flushes);
        match f.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = run,
            None => f.push((name.to_string(), run)),
        }
    }

    /// 登记一份账本正常退出时压实（按日志路径一格，同一份只一格）。
    pub fn compact_at_exit(&self, journal: &OwnPath, run: AtExit) {
        locked(&self.back.compacts).insert(journal.0.clone(), run);
    }

    /// 冲刷（不看钟）：先依次调按名登记的 → 再把脏的缓存各落一次 → 最后压实登记过的账本。没开 ⇒ 什么都不做。回缓存写了几份。
    pub fn flush_write_back(&self) -> usize {
        if !self.write_back_armed() {
            return 0;
        }
        let flushes: Vec<AtExit> = locked(&self.back.flushes)
            .iter()
            .map(|(_, r)| Arc::clone(r))
            .collect();
        flushes.iter().for_each(|r| r());
        let slots: Vec<Arc<Mutex<Slot>>> = locked(&self.back.slots).values().cloned().collect();
        let mut wrote = 0;
        for slot in slots {
            let mut s = locked(&slot);
            if s.dirty && s.land(self, None).is_some() {
                wrote += 1;
            }
        }
        let compacts: Vec<AtExit> = locked(&self.back.compacts).values().cloned().collect();
        compacts.iter().for_each(|r| r());
        wrote
    }

    /// 正常退出前那一下（收场只经这里）：冲刷这个进程开着的那一个写回器；没开过 ⇒ 什么都不做。
    pub fn flush_armed() -> usize {
        ARMED.get().map_or(0, Own::flush_write_back)
    }
}

// 判据用的几种造法（临时家目录 · 只给数据目录 · 两个根各一处）：本包的判据与上层的测试档共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../tests/backend/platform/fs/own_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../../tests/backend/platform/fs/own_tests.rs"]
mod tests;
