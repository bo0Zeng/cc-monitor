//! 自家状态文件（不是用户文件）的原子写：后端 · monitor · 文件窗口三个写口只经 [`write_atomic`]。
//!
//! 一种语义（三份里最严的拼起来）：
//! 1. 旁名由调用方开（[`create_new_private`]：`O_EXCL`，unix 出生即 0600；后端交 `creds_core::perm::create_private`，
//!    Windows 上建出来就是只给本人的 DACL —— 那条安全性质只住 creds-core，开 `harden` 的只有后端）。
//!    开不出来 ⇒ 那个名字上的东西不是我们的，什么都不删。
//! 2. 正文由调用方往里写（流式写不用先攒整份）→ `sync_all`：换上去之前正文已落盘，崩在换名前后盘上都是完整的某一份。
//! 3. 换上去：目标已在 ⇒ Windows `ReplaceFileW`（保目标原有的 ACL、写穿；要只给本人的，调用方换上去之后自己收回）· unix `rename`；
//!    目标不在 ⇒ `rename`。换上去成了 ⇒ 目录项落盘（[`settle_dir`]：unix 只读打开父目录 `sync_all`，头一回建的那一份断电后不会整份不在；
//!    Windows 上那一步是空的，换到一半退回 `rename` 的那一臂不保证目录项落稳）。落不稳 ⇒ [`Stage::Settle`]：目标已是新正文、旁名不在。
//! 4. 2、3 失败 ⇒ 删掉自己建的旁名，目标原样；只有一种例外：换上去换到一半（Windows `ReplaceFileW` 回 1176 / 1177，
//!    原文件已没或被挪了名、新正文只剩旁名）⇒ 旁名不删，退回 `rename` 再换一次：成了算写成，不成回 [`Stage::Replace`]、旁名留着。
//! 5. 换上去一时被占（Windows 上别人开着目标、或另一个写者同时在换同一个目标：`ReplaceFileW` 回 1175 等，见 [`busy`]）
//!    ⇒ 稍等再换，有限几回（[`BUSY_TRIES`]）；还占着才照 4 回 [`Stage::Replace`]。
//!    判据在 Linux 上注入假的换上去钉这几种结局；并发两写那一条在 Windows 上真跑（ReplaceFileW 的 1175 · 1176 · 1177 都撞得到）。
//!
//! 旁名叫什么由调用方定（各家的旁名形状各有认它的一侧），必须与目标同目录（换名不跨盘）。
//! 用户的文件不在这里：经那台机器的后端文件管理面写。

use copy_core::{Discard as _, Why};
use std::fs::File;
use std::io;
use std::path::Path;

/// 卡在哪一步。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// 开旁名（没建出来：什么都没删）。
    CreateTmp,
    /// 写旁名 · 落盘（旁名已删）。
    WriteTmp,
    /// 换上去（旁名已删、目标原样；换到一半退回换名也没成的 ⇒ 旁名留着、里面是新正文，目标可能已不在）。
    Replace,
    /// 换上去之后目录项落盘（目标已是新正文、旁名不在；断电可能丢掉这一次换名）。
    Settle,
}

/// 原子写没成：卡在哪一步 ＋ 系统原话。除了换到一半那一种（见 [`Stage::Replace`]）与落盘那一步（[`Stage::Settle`]），目标都是原样。
#[derive(Debug)]
pub struct AtomicFail {
    pub stage: Stage,
    pub err: io::Error,
}

/// 新建一份只给本人的旁名（已在 ⇒ 拒）。unix 0600；别的平台照常建（ACL 按父目录继承，换上去时保目标原有的）。
pub fn create_new_private(at: &Path) -> io::Result<File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(at)
}

/// 整份原子写 `path`：开 `tmp`（`create_tmp`）→ `fill` 写正文 → 落盘 → 换上去；失败删旁名、目标原样（换到一半那一种见头注第 4 条）。
pub fn write_atomic(
    path: &Path,
    tmp: &Path,
    create_tmp: impl FnOnce(&Path) -> io::Result<File>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), AtomicFail> {
    write_atomic_via(path, tmp, create_tmp, fill, replace)
}

/// 同 [`write_atomic`]，只是不落盘：正文写满就换上去，不 `sync_all`、不落目录项（重算得出来的缓存用：崩了最多是旧的那一份，
/// 或读出半份、当没有）。旁名 · 换上去 · 失败删旁名同一套。
pub fn write_atomic_unsynced(
    path: &Path,
    tmp: &Path,
    create_tmp: impl FnOnce(&Path) -> io::Result<File>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), AtomicFail> {
    write_atomic_core(
        path,
        tmp,
        create_tmp,
        fill,
        replace,
        None::<fn(&Path) -> io::Result<()>>,
    )
}

/// [`write_atomic`] 本体，换上去那一步（`swap(旁名, 目标)`）由调用方给：生产段只给平台那一份 `replace`，判据注入假的。
pub(crate) fn write_atomic_via(
    path: &Path,
    tmp: &Path,
    create_tmp: impl FnOnce(&Path) -> io::Result<File>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
    swap: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), AtomicFail> {
    write_atomic_via_settled(path, tmp, create_tmp, fill, swap, settle_dir)
}

/// 同 [`write_atomic_via`]，换上去之后目录项落盘那一步（`settle(目标所在目录)`）也由调用方给：判据注入假的。
pub(crate) fn write_atomic_via_settled(
    path: &Path,
    tmp: &Path,
    create_tmp: impl FnOnce(&Path) -> io::Result<File>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
    swap: impl FnMut(&Path, &Path) -> io::Result<()>,
    settle: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), AtomicFail> {
    write_atomic_core(path, tmp, create_tmp, fill, swap, Some(settle))
}

/// 本体：给了 `settle` ⇒ 落盘那一档（正文 `sync_all`、换上去之后目录项落盘）；没给 ⇒ 不落盘那一档（[`write_atomic_unsynced`]）。
fn write_atomic_core(
    path: &Path,
    tmp: &Path,
    create_tmp: impl FnOnce(&Path) -> io::Result<File>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
    mut swap: impl FnMut(&Path, &Path) -> io::Result<()>,
    settle: Option<impl FnOnce(&Path) -> io::Result<()>>,
) -> Result<(), AtomicFail> {
    let synced = settle.is_some();
    let mut f = create_tmp(tmp).map_err(|err| AtomicFail {
        stage: Stage::CreateTmp,
        err,
    })?;
    let failed = |stage: Stage, err: io::Error| {
        std::fs::remove_file(tmp).discard(Why::CleanupAfterFailure); // 主错误已在回；删不掉只剩一份只给本人的旁名
        AtomicFail { stage, err }
    };
    let synced_fill = fill(&mut f).and_then(|()| if synced { f.sync_all() } else { Ok(()) });
    if let Err(err) = synced_fill {
        return Err(failed(Stage::WriteTmp, err));
    }
    drop(f);
    // 换到一半过一回 ⇒ 目标可能已不在、新正文只剩旁名：往后再失败也不删旁名。
    let mut halfway = false;
    let mut tries: u32 = 0;
    loop {
        let err = match swap(tmp, path) {
            Ok(()) => break,
            // 换到一半 ⇒ 旁名不删，退回换名再换一次。
            Err(e) if stopped_halfway(&e) => {
                halfway = true;
                match std::fs::rename(tmp, path) {
                    Ok(()) => break,
                    Err(err) => err,
                }
            }
            Err(err) => err,
        };
        if busy(&err) && tries < BUSY_TRIES {
            tries += 1;
            std::thread::sleep(std::time::Duration::from_millis(u64::from(tries.min(20))));
            continue;
        }
        return Err(if halfway {
            AtomicFail {
                stage: Stage::Replace,
                err,
            }
        } else {
            failed(Stage::Replace, err)
        });
    }
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    match settle {
        Some(settle) => settle(dir).map_err(|err| AtomicFail {
            stage: Stage::Settle,
            err,
        }),
        None => Ok(()),
    }
}

/// 目录项落盘：unix 只读打开 `dir`、`sync_all`（换名之后那一条目录项落到盘上）。文件系统不支持给目录落盘
/// （部分网络盘 · FUSE 回 `EINVAL` / `ENOTSUP`）⇒ 算成：那种盘上本来就没有这一步可做，不把每一次写都报成没成。
#[cfg(unix)]
pub fn settle_dir(dir: &Path) -> io::Result<()> {
    match File::open(dir)?.sync_all() {
        Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP)) => Ok(()),
        other => other,
    }
}

/// 目录项落盘：Windows 上这一层不做（`ReplaceFileW` 带写穿；目录句柄不在这一层开）⇒ `Ok`。
#[cfg(not(unix))]
pub fn settle_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// 换上去一时被占、稍等再换的次数上限（每回等 1、2 … 至多 20 毫秒，合起来不到 0.7 秒）。
const BUSY_TRIES: u32 = 40;

/// 换上去一时被占、稍等能换上的码。1175 `ERROR_UNABLE_TO_REMOVE_REPLACED`（要被替换的那一份此刻有别人开着、或另一个写者正换着；
/// 两份都还在原名上）；只在 Windows 上另认：2 `ERROR_FILE_NOT_FOUND`（目标正被另一个写者换着、这一刻不在）·
/// 5 `ERROR_ACCESS_DENIED`（目标正被删、还没删完）· 32 `ERROR_SHARING_VIOLATION` · 33 `ERROR_LOCK_VIOLATION`（别人开着没给共享删）。
/// 这几个在 unix 上是别的 errno（ENOENT · EIO · EPIPE · EDOM），不认；unix 的 errno 到不了 1175。
fn busy(e: &io::Error) -> bool {
    let code = e.raw_os_error();
    matches!(code, Some(1175)) || (cfg!(windows) && matches!(code, Some(2 | 5 | 32 | 33)))
}

/// `ReplaceFileW` 换到一半就停的两个码（没给备份名时）：1176 `ERROR_UNABLE_TO_MOVE_REPLACEMENT`（原文件已没、新正文只在旁名）·
/// 1177 `ERROR_UNABLE_TO_MOVE_REPLACEMENT_2`（原文件被挪成了别的名字、新正文只在旁名）。unix 的 errno 到不了这两个数。
fn stopped_halfway(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(1176 | 1177))
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn ReplaceFileW(
        replaced: *const u16,
        replacement: *const u16,
        backup: *const u16,
        flags: u32,
        exclude: *mut core::ffi::c_void,
        reserved: *mut core::ffi::c_void,
    ) -> i32;
}

/// 换上去：目标已在 ⇒ `ReplaceFileW`（保目标的 ACL、写穿）；不在 ⇒ `rename`（标准库自己给长路径加前缀）。
#[cfg(windows)]
fn replace(src: &Path, dst: &Path) -> io::Result<()> {
    /// `REPLACEFILE_WRITE_THROUGH`。
    const WRITE_THROUGH: u32 = 0x0000_0001;
    if !dst.exists() {
        return std::fs::rename(src, dst);
    }
    // 带长路径前缀：过 260 字符的路径照样换得上。
    let (src_w, dst_w) = (
        win_path_core::win32_path(src)?,
        win_path_core::win32_path(dst)?,
    );
    // SAFETY：两条路径以 0 结尾、活到调用结束；备份名给空 = 不留备份；后两格保留，给空。
    let ok = unsafe {
        ReplaceFileW(
            dst_w.as_ptr(),
            src_w.as_ptr(),
            std::ptr::null(),
            WRITE_THROUGH,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// 换上去：同目录 `rename` 本身就是原子的（目标已在 ⇒ 盖掉）。
#[cfg(not(windows))]
fn replace(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::rename(src, dst)
}
