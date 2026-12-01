//! 登记根下的布局：只认 `--root` 给的一个目录，节点的一切都在它下面。
//!
//! ```text
//! <根>/env/<名>-<摘要>/   项目环境声明里的各项（调度端装、删；节点只在 `tree` 为空的作业里把它当工作目录）
//! <根>/projects/<项目>/<树>/   工作树与产物（项目之间不串）
//! <根>/cache/        环境声明各项的缓存（调度端给作业的变量指进来）
//! <根>/t/<4 位短号>/  每趟的临时目录
//! <根>/log/          节点日志（上限 50 MB，超了从最旧的删）
//! <根>/state/        锁 · 进程记录 · 套接字 · 节点程序本身（锁 · 套接字 · 记录都带协议指纹：新旧两版各管各的）
//! <根>/state/ramdisk 用过的内存盘目录与它的主机表上限，一行 `<目录>\t<上限 MiB>`（上限随作业帧记下，还没来过 ⇒ 只写目录；起来时照它清 · 收）
//! <根>/state/usage   上回量的根与各项目占用（见 usage.rs）
//! <内存盘目录>/<项目>/<树>/…   作业帧 `ramdisk` 点名的产物目录在内存盘里的那份；树里那个路径是指过来的链接
//! ```
//! 节点不认任何具体工具：作业的变量与 PATH 段、常驻的服务都由作业帧给。

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

/// Unix 套接字路径的上限（`sun_path` 108 字节，连结尾的 0）。
pub const SUN_PATH_MAX: usize = 108;
/// 测试在每趟临时目录下起私有 tmux 等，预计最深的 socket 后缀有这么长（带 tmux 的测试路径一超 108 字节就全红）。
pub const SOCKET_SUFFIX_RESERVE: usize = 80;
/// `log/` 的上限。
pub const LOG_CAP_BYTES: u64 = 50 * 1024 * 1024;
/// 这一份节点程序的构建：`<协议指纹>-<程序文件整份摘要前 8 位>`（读 `/proc/self/exe`，调度端推之前照同一个算法摘本机那一份）；
/// 读不了自己 ⇒ 只用协议指纹。同协议指纹、只改了节点的两份程序各当各的主节点。
pub fn build() -> &'static str {
    static B: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    B.get_or_init(|| match fs::read("/proc/self/exe") {
        Ok(b) => devsched_wire::build(&b),
        Err(_) => devsched_wire::proto().to_string(),
    })
}

/// 这条路径当得了 Unix 套接字地址（< 108 字节）。
pub fn unix_path_ok(p: &Path) -> bool {
    p.as_os_str().as_bytes().len() < SUN_PATH_MAX
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    base: PathBuf,
    /// 那台是 `trust=own` 的自家机器（`--own`）：查根时上级粘滞位那一条不查
    own: bool,
}

/// 建每趟临时目录没成。
#[derive(Debug)]
pub enum TmpError {
    /// 「临时目录 ＋ 预计最深的 socket 后缀」≥ 108 字节：停因「临时目录路径超长」。
    TooLong {
        path: PathBuf,
        len: usize,
    },
    Io(io::Error),
}

impl std::fmt::Display for TmpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TmpError::TooLong { path, len } => write!(
                f,
                "临时目录 {} 长 {len} 字节，加上 {SOCKET_SUFFIX_RESERVE} 字节的 socket 后缀将达到上限 {SUN_PATH_MAX}",
                path.display()
            ),
            TmpError::Io(e) => write!(f, "创建临时目录失败：{e}"),
        }
    }
}

/// 一趟的临时目录：`<根>/t/<短号>`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTmp {
    pub short: String,
    pub dir: PathBuf,
}

impl RunTmp {
    /// 这趟的记号：作业环境里 `DEVSCHED_JOB` 的值（扫漏出组的进程照它认；垫片的标记文件挨着它放）。
    pub fn tag(&self) -> PathBuf {
        self.dir.join("job")
    }

    pub fn remove(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// 另起一个线程删掉这个目录（删大树不挡帧循环）；起不了线程（撞了线程线）就当场删。
pub fn remove_in_background(p: PathBuf) {
    let q = p.clone();
    if std::thread::Builder::new()
        .name("del".into())
        .spawn(move || {
            let _ = fs::remove_dir_all(&q);
        })
        .is_err()
    {
        let _ = fs::remove_dir_all(&p);
    }
}

/// 这一项自己（不跟链接、不往下）实占的字节，按块算；读不了 ⇒ 0。
pub fn own_size(p: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(p).map_or(0, |m| m.blocks() * 512)
}

/// 这个目录（不跟链接）底下文件实占的字节（按块算：内存盘里占的就是这么多内存）。读不了的跳过。
pub fn tree_size(p: &Path) -> u64 {
    let own = own_size(p);
    if !fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
        return own;
    }
    own + fs::read_dir(p)
        .into_iter()
        .flat_map(|rd| rd.flatten())
        .map(|e| tree_size(&e.path()))
        .sum::<u64>()
}

/// 内存盘里的一份（`<项目>/<名>`：树的那份 · 树外产物目录的那份）。
#[derive(Debug, Clone, PartialEq)]
pub struct RamCopy {
    /// 相对内存盘目录：`<项目>/<名>`
    pub rel: PathBuf,
    pub bytes: u64,
    /// 最近一回用它的时刻（那份目录的修改时刻：放上去 · 收尾时摸成此刻）
    pub used: SystemTime,
}

/// 量一回内存盘目录的结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RamMeasure {
    /// 目录里我们的东西合计（字节；没删完的 `.del-*` 不算）
    pub total: u64,
    pub copies: Vec<RamCopy>,
    /// 目录所在文件系统上本账号的配额（读得到才有）
    pub quota: Option<crate::quota::Quota>,
}

impl RamMeasure {
    /// 生效上限（字节）：主机表上限与「配额硬限的九成 − 本账号在那里别的占用」取小。
    /// 配额留一成：照硬限收，要等已用超过硬限才收得动，可配额本来就不让超（写满了才停 ⇒ 永远收不动）。
    pub fn limit(&self, max: u64) -> u64 {
        match self.quota {
            Some(q) => {
                let others = q.used.saturating_sub(self.total);
                max.min((q.hard - q.hard / 10).saturating_sub(others))
            }
            None => max,
        }
    }
}

/// 量内存盘目录：合计与每一份（`<项目>/<名>`）的大小 · 修改时刻，再读配额。逐个文件加，不起进程。
pub fn measure_ram(dir: &Path) -> RamMeasure {
    let blocks = own_size;
    let mut m = RamMeasure {
        total: blocks(dir),
        ..Default::default()
    };
    for e in fs::read_dir(dir).into_iter().flat_map(|rd| rd.flatten()) {
        // 没删完的 `.del-*` 正在删、标记那份不占地方：都不算（算上的话收的时候会为正在消失的东西多删一份）
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            m.total += tree_size(&e.path());
            continue;
        }
        m.total += blocks(&e.path());
        for c in fs::read_dir(e.path())
            .into_iter()
            .flat_map(|rd| rd.flatten())
        {
            let bytes = tree_size(&c.path());
            m.total += bytes;
            let copy = c.file_type().is_ok_and(|t| t.is_dir())
                && !c.file_name().to_string_lossy().starts_with('.');
            if let (true, Ok(meta)) = (copy, c.metadata()) {
                m.copies.push(RamCopy {
                    rel: Path::new(&e.file_name()).join(c.file_name()),
                    bytes,
                    used: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                });
            }
        }
    }
    m.quota = crate::quota::user_quota(dir);
    m
}

/// 合计超了上限 ⇒ 照最近一回用的时刻从旧到新挑要删的（在用的跳过），挑到合计 ≤ 上限为止；返回 `copies` 里的下标。
pub fn pick_evictions(
    copies: &[RamCopy],
    in_use: &dyn Fn(&Path) -> bool,
    total: u64,
    limit: u64,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..copies.len()).collect();
    order.sort_by(|a, b| {
        (copies[*a].used, &copies[*a].rel).cmp(&(copies[*b].used, &copies[*b].rel))
    });
    let mut left = total;
    let mut out = Vec::new();
    for i in order {
        if left <= limit {
            break;
        }
        if in_use(&copies[i].rel) {
            continue;
        }
        left = left.saturating_sub(copies[i].bytes);
        out.push(i);
    }
    out
}

/// 各内存盘目录占了多少：经量线程（[`crate::usage::Sizes`]）量，起作业那一下只读记下的数；量完一回就算新的（照上限收）。
pub type RamSizes = crate::usage::Sizes<RamMeasure>;

impl Default for RamSizes {
    fn default() -> Self {
        Self::with_measure(measure_ram)
    }
}

impl RamSizes {
    pub fn with_measure(f: impl Fn(&Path) -> RamMeasure + Send + Sync + 'static) -> RamSizes {
        crate::usage::Sizes::new("ramsize", f)
    }

    /// 上一回量出的合计（MiB）；还没量完过 ⇒ None。
    pub fn mib(&self, dir: &Path) -> Option<u64> {
        self.measured(dir).map(|m| m.total / MIB)
    }

    /// 上一回量出的整份结果（删过的已减掉）；还没量完过 ⇒ None。
    pub fn measured(&self, dir: &Path) -> Option<RamMeasure> {
        self.get(dir)
    }

    /// 删掉了一份：从记着的结果里去掉它、合计减掉它的大小。
    pub fn forget(&self, dir: &Path, rel: &Path) {
        self.update(dir, |m| {
            if let Some(i) = m.copies.iter().position(|c| c.rel == rel) {
                let c = m.copies.remove(i);
                m.total = m.total.saturating_sub(c.bytes);
                // 配额已用里也有它：只减合计会把它算成「别的占用」，生效上限白白变小
                if let Some(q) = m.quota.as_mut() {
                    q.used = q.used.saturating_sub(c.bytes);
                }
            }
        });
    }
}

/// 一 MiB 的字节数。
pub const MIB: u64 = 1024 * 1024;

/// 收内存盘这一下的结果。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trimmed {
    /// 删掉的那几份（`<项目>/<名>`，字节）
    pub dropped: Vec<(PathBuf, u64)>,
    /// 删完以后的合计 · 生效上限（字节）
    pub left: u64,
    pub limit: u64,
}

/// 把那份目录摸成此刻（最近一回用的时刻）。
fn touch(p: &Path) {
    if let Ok(f) = fs::File::open(p) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// 放内存盘这一下的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// 要往作业标准错误先说的几行（落盘的那几个）
    pub said: Vec<String>,
}

/// 内存盘目录里认属主的那份：内容是根的路径。
pub(crate) const RAMDISK_MARK: &str = ".devsched-root";

/// `state/on-<格式>` · `state/watch-<格式>.lock` 的格式号：`--on` 的写法里加了旧版读不懂的种类就加一。
pub const ON_FORMAT: u32 = 2;

/// 只给自己的目录：不在 ⇒ 以 0700 建（上层照常建）；在 ⇒ 不跟链接看它本身：是链接 · 不是目录 · 属主不是 `uid` ⇒ 不用；
/// 是自己的 ⇒ 改成 0700，再看一回组与其他人都没有写权限。
pub(crate) fn own_dir(p: &Path) -> Result<(), String> {
    // SAFETY: geteuid 没有前置条件
    own_dir_as(p, unsafe { libc::geteuid() })
}

/// 在用户命名空间里（`uid_map` 不是整段原样映射），映射不到的属主显示成溢出号：上级照 root 算（`/` 本身就是这样）。
fn overflow_uid() -> Option<u32> {
    overflow_from(
        fs::read_to_string("/proc/self/uid_map").ok().as_deref(),
        fs::read_to_string("/proc/sys/fs/overflowuid")
            .ok()
            .as_deref(),
    )
}

/// 照 `uid_map` 与 `overflowuid` 的内容（读不到 ⇒ None）认溢出号：`uid_map` 读不到 · 是整段原样映射（含 4294967295）⇒ 不认。
/// 判法同调度端那道 sh 检查（`devsched_wire::guard::OVERFLOW_SH`），判例表 `OVERFLOW_CASES` 两边各跑一遍。
fn overflow_from(map: Option<&str>, over: Option<&str>) -> Option<u32> {
    if map?.contains("4294967295") {
        return None;
    }
    over?.trim().parse().ok()
}

/// 上级可以是谁的：本账号 · root · 用户命名空间里的溢出号。
fn trusted_owner(owner: u32, uid: u32) -> bool {
    owner == uid || owner == 0 || Some(owner) == overflow_uid()
}

/// 根只认本账号独占的：上级照 [`own_dir`] 那样查（不在的以 0700 建；`make` 为假 ⇒ 不建，根不在就报）；
/// 根本身是本账号或 root 的链接 · 上级里有链接 ⇒ 照真正指着的那条路径再从头查一遍；根与 `state/`（在的话）是真目录、
/// 属主是本账号，收成 0700。`own`（那台是 `trust=own`）⇒ 上级粘滞位那一条不查，别的照查。调度端那一边的 sh 检查同判法（`devsched_wire::guard`）。
pub(crate) fn own_root(p: &Path, make: bool, own: bool) -> Result<(), String> {
    // SAFETY: geteuid 没有前置条件
    own_root_as(p, unsafe { libc::geteuid() }, make, own)
}

fn own_root_as(p: &Path, uid: u32, make: bool, own: bool) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    if !make && fs::symlink_metadata(p).is_err() {
        return Err(format!("{} 不存在", p.display()));
    }
    check_ups(p, uid, own)?;
    match fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_symlink() => {
            if !trusted_owner(m.uid(), uid) {
                return Err(format!("{} 是其他用户的链接", p.display()));
            }
        }
        Ok(_) => {}
        Err(_) => match fs::DirBuilder::new().mode(0o700).create(p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("创建 {} 失败：{e}", p.display())),
        },
    }
    let real = fs::canonicalize(p).map_err(|e| format!("无法读取 {}：{e}", p.display()))?;
    if real != p {
        check_ups(&real, uid, own)?;
    }
    for d in [real.clone(), real.join("state")] {
        let Ok(m) = fs::symlink_metadata(&d) else {
            continue; // state/ 还没有：之后以 0700 建
        };
        if m.file_type().is_symlink() || !m.is_dir() || m.uid() != uid {
            return Err(format!("{} 不是本账号的目录（不接受链接）", d.display()));
        }
        fs::set_permissions(&d, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("{} 无法改为 0700：{e}", d.display()))?;
    }
    Ok(())
}

/// 上面各层：在的那几层要是本账号或 root 的，组或其他人能写的（本账号自己的也算）得有粘滞位（不然最后一层随时能被换掉；`own` 那台是 `trust=own` ⇒
/// 这一条不查）；不在的以 0700 建。
/// 每一层本身看（不跟链接）：是链接的看链接的属主（别人在 /tmp 里建的链接随时能改指向），链接自己的权限位不算。
fn check_ups(p: &Path, uid: u32, own: bool) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let ups: Vec<&Path> = p.ancestors().skip(1).collect();
    for up in ups.iter().rev() {
        match fs::symlink_metadata(up) {
            Ok(m) if m.file_type().is_symlink() => {
                if !trusted_owner(m.uid(), uid) {
                    return Err(format!(
                        "{} 的上级目录 {} 是其他用户的链接",
                        p.display(),
                        up.display()
                    ));
                }
            }
            Ok(m) => {
                if !trusted_owner(m.uid(), uid) {
                    return Err(format!(
                        "{} 的上级目录 {} 不属于本账号或 root",
                        p.display(),
                        up.display()
                    ));
                }
                // 本账号自己的上级也一样：组可写认不出组里还有没有别人（主组可能是共享组）
                if !own && m.is_dir() && m.mode() & 0o022 != 0 && m.mode() & 0o1000 == 0 {
                    return Err(format!(
                        "{} 的上级目录 {} 对组或其他用户可写且无粘滞位（本账号自己的目录也算，可用 `chmod g-w` 修正）",
                        p.display(),
                        up.display()
                    ));
                }
            }
            Err(_) => fs::DirBuilder::new()
                .mode(0o700)
                .create(up)
                .map_err(|e| format!("创建 {} 失败：{e}", up.display()))?,
        }
    }
    // 上层里有链接：链接只看了它自己是谁的，它指着的那条路径另查一遍（真路径里没有链接，查一回就到头）
    if let Some(parent) = p.parent() {
        if let Ok(real) = fs::canonicalize(parent) {
            if real != parent {
                return check_ups(&real.join("x"), uid, own);
            }
        }
    }
    Ok(())
}

fn own_dir_as(p: &Path, uid: u32) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    check_ups(p, uid, false)?;
    if fs::symlink_metadata(p).is_err() {
        match fs::DirBuilder::new().mode(0o700).create(p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("创建 {} 失败：{e}", p.display())),
        }
    }
    let m = fs::symlink_metadata(p).map_err(|e| format!("无法读取 {}：{e}", p.display()))?;
    if m.file_type().is_symlink() || !m.is_dir() {
        return Err(format!("{} 不是目录（不接受链接）", p.display()));
    }
    if m.uid() != uid {
        return Err(format!(
            "{} 的属主不是本账号（挂载点等不属于本账号的目录，应在主机表 ramdisk= 中写成其下的一个子目录）",
            p.display()
        ));
    }
    fs::set_permissions(p, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("{} 无法改为 0700：{e}", p.display()))?;
    let m = fs::symlink_metadata(p).map_err(|e| format!("无法读取 {}：{e}", p.display()))?;
    if m.mode() & 0o022 != 0 {
        return Err(format!("{} 仍对组或其他用户可写", p.display()));
    }
    Ok(())
}

/// 这个内存盘目录是这个根的吗：有标记且写的是它 ⇒ 是；不在或空的 ⇒ 建好、写上标记再算是；别的 ⇒ 不是（别人的或共用目录）。
/// 是链接的先不认；认下来（本根的 · 空的 · 不在的）才过 [`own_dir`] 收成 0700，不是本根的一律不动它的权限。
fn claim_ramdisk(dir: &Path, root: &Path) -> Result<(), String> {
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink() || !m.is_dir()) {
        return Err(format!("{} 不是目录（不接受链接）", dir.display()));
    }
    if ramdisk_is_ours(dir, root) {
        return own_dir(dir);
    }
    let mark = dir.join(RAMDISK_MARK);
    if let Ok(s) = fs::read_to_string(&mark) {
        return Err(format!(
            "内存盘目录 {} 属于另一个根目录（{}）",
            dir.display(),
            s.trim()
        ));
    }
    let empty = fs::read_dir(dir).map(|mut d| d.next().is_none());
    match empty {
        Ok(false) => Err(format!(
            "内存盘目录 {} 非空且没有本节点的标记：不使用（不要与其他程序共用同一目录）",
            dir.display()
        )),
        _ => {
            own_dir(dir)?;
            fs::write(&mark, root.display().to_string())
                .map_err(|e| format!("写入 {} 失败：{e}", mark.display()))
        }
    }
}

/// 这个内存盘目录有本根的标记吗（起来清理只动有标记的）。
pub(crate) fn ramdisk_is_ours(dir: &Path, root: &Path) -> bool {
    fs::read_to_string(dir.join(RAMDISK_MARK)).is_ok_and(|s| s.trim() == root.display().to_string())
}

/// 那条路径是指向 `base` 底下的链接吗（我们放内存盘留下的）。
fn our_link(p: &Path, base: &Path) -> bool {
    fs::read_link(p).is_ok_and(|t| t.starts_with(base))
}

/// `p` 本身与往下 `depth` 层里，指向 `bases` 之一底下、目标已不在的链接（按上限收掉了 · 重启）去掉；不顺着链接往下走。
fn drop_dangling_links(p: &Path, bases: &[PathBuf], depth: u32) {
    let Ok(m) = fs::symlink_metadata(p) else {
        return;
    };
    if m.file_type().is_symlink() {
        if bases.iter().any(|b| our_link(p, b)) && !p.exists() {
            let _ = fs::remove_file(p);
        }
        return;
    }
    if depth == 0 || !m.is_dir() {
        return;
    }
    for e in fs::read_dir(p).into_iter().flatten().flatten() {
        drop_dangling_links(&e.path(), bases, depth - 1);
    }
}

/// 内存盘那份 `r` 往下 `depth` 层里，有没有一层在树里（`p` 那边）是指过来的链接（下层产物目录已在内存盘里）。
fn has_linked_below(r: &Path, p: &Path, depth: u32) -> bool {
    if depth == 0 {
        return false;
    }
    fs::read_dir(r)
        .into_iter()
        .flat_map(|d| d.flatten())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .any(|e| {
            let (rr, pp) = (e.path(), p.join(e.file_name()));
            fs::read_link(&pp).is_ok_and(|t| t == rr) || has_linked_below(&rr, &pp, depth - 1)
        })
}

static SEQ: AtomicU32 = AtomicU32::new(0);

/// 4 位三十六进制短号（不是路径字节的编码，只是每趟临时目录的名字）。
/// 名字只许一段目录名（不空、不带 `/`、不是 `.` `..`）。
fn one_segment(what: &str, name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('/') || name == "." || name == ".." {
        return Err(format!("{what}「{name}」不是单段目录名"));
    }
    Ok(())
}

fn short_id(n: u32) -> String {
    let mut v = n % (36 * 36 * 36 * 36);
    let mut s = ['0'; 4];
    for c in s.iter_mut().rev() {
        *c = char::from_digit(v % 36, 36).unwrap_or('0');
        v /= 36;
    }
    s.iter().collect()
}

impl Root {
    pub fn new(base: impl Into<PathBuf>) -> Root {
        Root {
            base: base.into(),
            own: false,
        }
    }
    /// 那台是不是 `trust=own`（`--own`）。
    pub fn with_own(mut self, own: bool) -> Root {
        self.own = own;
        self
    }
    pub fn own(&self) -> bool {
        self.own
    }
    pub fn base(&self) -> &Path {
        &self.base
    }
    pub fn env_dir(&self) -> PathBuf {
        self.base.join(devsched_wire::ENV_DIR)
    }
    pub fn projects(&self) -> PathBuf {
        self.base.join("projects")
    }
    pub fn cache(&self) -> PathBuf {
        self.base.join("cache")
    }
    /// `clean` · `clean_cache` 要删的那一份先改名成的地方：同一层目录下 `.del-<名>.<节点进程号>.<序号>`（`.` 起头，调度端列树 · 量缓存时不算）。
    pub fn trash_for(&self, tree_dir: &Path, seq: u64) -> PathBuf {
        let name = tree_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // 带节点进程号：节点重启后序号从头数，也不撞上回没删完的那份
        tree_dir.with_file_name(format!(".del-{name}.{}.{seq}", std::process::id()))
    }
    /// 各项目目录下 · `cache/` 下 · 根下（清根清到一半）上回没删完的 `.del-*`。
    pub fn leftover_trash(&self) -> Vec<PathBuf> {
        let projects = fs::read_dir(self.projects())
            .into_iter()
            .flat_map(|rd| rd.flatten())
            .map(|p| p.path());
        projects
            .chain([self.cache(), self.base.clone()])
            .filter_map(|d| fs::read_dir(d).ok())
            .flat_map(|d| d.flatten())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".del-"))
            .map(|e| e.path())
            .collect()
    }
    pub fn tmp(&self) -> PathBuf {
        self.base.join("t")
    }
    pub fn log(&self) -> PathBuf {
        self.base.join("log")
    }
    pub fn state(&self) -> PathBuf {
        self.base.join("state")
    }
    /// 主节点锁：带这一份程序的构建（[`build`]），新旧两份同在一台时各是各的主节点。
    pub fn lock_file(&self) -> PathBuf {
        self.state().join(format!("node-{}.lock", build()))
    }
    pub fn socket(&self) -> PathBuf {
        self.state().join(format!("n-{}.sock", build()))
    }
    pub fn jobs_dir(&self) -> PathBuf {
        self.state().join(format!("jobs-{}", build()))
    }

    /// 根的认属主标记（相对根）：内容是根的随机号，`hello.root_id` 报它。
    pub const ROOT_ID: &'static str = "state/root-id";
    /// 根下第一层我们的那几项（认属主 · 清根都照它）。
    pub const ENTRIES: &'static [&'static str] = &[
        devsched_wire::ENV_DIR,
        "projects",
        "cache",
        "t",
        "log",
        "state",
    ];

    /// 认属主：根不在或空 ⇒ 建好、写标记；有标记 ⇒ 是；没标记而第一层只有我们的那几项（旧根）⇒ 补标记；别的 ⇒ 不是（返回为什么）。
    pub fn adopt(&self) -> io::Result<Result<String, String>> {
        Ok(
            match life_core::wipe::adopt(&self.base, Self::ROOT_ID, Self::ENTRIES)? {
                life_core::wipe::Owner::Ours(id) => Ok(id),
                life_core::wipe::Owner::NotOurs(strangers) => Err(format!(
                    "{} 中有不属于 devsched 的文件（{}）",
                    self.base.display(),
                    strangers.join(" · ")
                )),
            },
        )
    }
    /// 此刻标记里的号（没了 ⇒ None：根刚被清过）。
    pub fn root_id(&self) -> Option<String> {
        fs::read_to_string(self.base.join(Self::ROOT_ID))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
    /// 上回用过的时刻（修改时刻）：经 ssh 起的节点进程起来 · 每趟收尾 · 主节点退时摸它；守着的照它算闲了多久。
    pub fn used_stamp(&self) -> PathBuf {
        self.state().join("used")
    }
    pub fn touch_used(&self) {
        let p = self.used_stamp();
        if fs::write(&p, b"").is_err() {
            touch(&p);
        }
    }
    /// 断了的那一刻（修改时刻）：连接超过心跳时限没动静、或断的时候上面还有作业 ⇒ 记；有新连接 ⇒ 删。守着的照它算断了多久（`lost`）。
    pub fn lost_stamp(&self) -> PathBuf {
        self.state().join("lost")
    }
    /// 记断了：已有就不动（留最早那一刻）。
    pub fn mark_lost(&self) {
        let _ = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.lost_stamp());
    }
    pub fn clear_lost(&self) {
        let _ = fs::remove_file(self.lost_stamp());
    }
    /// 断了多久（没记 ⇒ None）。
    pub fn lost_for(&self) -> Option<std::time::Duration> {
        let at = fs::metadata(self.lost_stamp())
            .and_then(|m| m.modified())
            .ok()?;
        Some(SystemTime::now().duration_since(at).unwrap_or_default())
    }
    /// 此刻的收场触发（`--on` 合好的写法，经 ssh 起的节点进程起来时写）：主节点看门 · 守着的那一个都读它。
    /// 带格式号（[`ON_FORMAT`]）：旧版读不懂的写法不进旧版读的那一份路径，各版的守着的各守各的。
    pub fn on_file(&self) -> PathBuf {
        self.state().join(format!("on-{ON_FORMAT}"))
    }
    /// 没带格式号的那一版节点程序的守着的读的那一份：照样写一份给它（读得懂就照新的判、读不懂就自己退）。
    /// 那一版从各台退净的下一版删。
    pub fn legacy_on_file(&self) -> PathBuf {
        self.state().join("on")
    }
    /// 守着的那一个的锁：同一个根、同一个格式只一个。
    pub fn watch_lock(&self) -> PathBuf {
        self.state().join(format!("watch-{ON_FORMAT}.lock"))
    }

    /// 根只认本账号独占的（[`own_root`]）：根不在就以 0700 建。
    pub fn guard(&self) -> Result<(), String> {
        own_root(&self.base, true, self.own)
    }

    /// 建齐各目录；先过 [`Root::guard`]，根与 `state/` 只给自己。
    pub fn ensure(&self) -> io::Result<()> {
        self.guard().map_err(io::Error::other)?;
        for d in [
            self.env_dir(),
            self.projects(),
            self.cache(),
            self.tmp(),
            self.log(),
            self.state(),
            self.jobs_dir(),
        ] {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(d)?;
        }
        Ok(())
    }

    /// 作业的工作目录 `<根>/projects/<项目>/<树>/<相对目录>`；名字里带 `..`、绝对路径、`/` 的拒。
    /// 树名为空 ⇒ `<根>/env`（环境对账 · 补装的作业），不看项目与相对目录。
    pub fn job_cwd(&self, project: &str, tree: &str, rel: &str) -> Result<PathBuf, String> {
        if tree.is_empty() {
            return Ok(self.env_dir());
        }
        one_segment("项目名", project)?;
        one_segment("树名", tree)?;
        let relp = Path::new(rel);
        if relp
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(format!("相对目录「{rel}」超出了树"));
        }
        Ok(self.projects().join(project).join(tree).join(relp))
    }

    /// 一项的缓存目录 `<根>/cache/<项名>`；项名不是一段目录名的拒。
    pub fn cache_item(&self, name: &str) -> Result<PathBuf, String> {
        one_segment("缓存项名", name)?;
        Ok(self.cache().join(name))
    }

    /// 一项环境的目录 `<根>/env/<项名>`；项名不是一段目录名、或点开头（`env/` 里点开头的是记账用的）的拒。
    pub fn env_item(&self, name: &str) -> Result<PathBuf, String> {
        one_segment("环境项", name)?;
        if name.starts_with('.') {
            return Err(format!("环境项「{name}」不是单段目录名"));
        }
        Ok(self.env_dir().join(name))
    }

    /// 建这一趟的临时目录 `<根>/t/<4 位短号>`；路径太长 ⇒ 不建、报超长。
    pub fn make_run_tmp(&self) -> Result<RunTmp, TmpError> {
        let probe = self.tmp().join("xxxx");
        let len = probe.as_os_str().as_bytes().len();
        if len + SOCKET_SUFFIX_RESERVE >= SUN_PATH_MAX {
            return Err(TmpError::TooLong { path: probe, len });
        }
        fs::create_dir_all(self.tmp()).map_err(TmpError::Io)?;
        let seed = std::process::id().wrapping_mul(2654435761)
            ^ std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
        for _ in 0..64 {
            let short = short_id(seed.wrapping_add(SEQ.fetch_add(7919, Ordering::Relaxed)));
            let dir = self.tmp().join(&short);
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
                    return Ok(RunTmp { short, dir });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(TmpError::Io(e)),
            }
        }
        Err(TmpError::Io(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "短编号已用尽",
        )))
    }

    /// 作业与服务的 PATH：`front`（作业帧给的段）在前，再接 `base`（作业帧带的 PATH；没带就是节点自己的）。
    pub fn job_path(&self, front: &[String], base: Option<&std::ffi::OsStr>) -> OsString {
        let mut p = OsString::new();
        for seg in front.iter().filter(|s| !s.is_empty()) {
            if !p.is_empty() {
                p.push(":");
            }
            p.push(seg);
        }
        let node_path = std::env::var_os("PATH");
        if let Some(b) = base.or(node_path.as_deref()).filter(|b| !b.is_empty()) {
            if !p.is_empty() {
                p.push(":");
            }
            p.push(b);
        }
        p
    }

    /// 节点替作业设的变量（其余照作业帧原样）：TMPDIR 与 HOME（这趟的临时目录）· PATH（作业帧给的段在前）·
    /// 这趟带的服务的套接字变量 · DEVSCHED_JOB（这趟的记号）。`frame_path` 是作业帧 env 里带的 PATH。
    pub fn job_env(
        &self,
        run: &RunTmp,
        frame_path: Option<&std::ffi::OsStr>,
        front: &[String],
        socks: &[(String, PathBuf)],
    ) -> Vec<(String, OsString)> {
        // HOME 也指这趟的临时目录：很多工具默认要它；不带开发机的家目录出去，帧里带了也盖掉
        let mut v: Vec<(String, OsString)> = vec![
            ("TMPDIR".into(), run.dir.clone().into()),
            ("HOME".into(), run.dir.clone().into()),
            ("PATH".into(), self.job_path(front, frame_path)),
        ];
        for (k, p) in socks {
            v.push((k.clone(), p.clone().into()));
        }
        v.push((devsched_wire::JOB_VAR.into(), run.tag().into()));
        v
    }

    /// 删掉 `t/` 下这几趟的临时目录（起来清上次残留用：只删 `state/jobs/` 记着的，不整个清 `t/`，
    /// 共用这个根的别的东西正在用的不误删）。短号带 `/` 或 `..` 的不认。返回删了几个。
    pub fn clear_tmp_of(&self, shorts: &[String]) -> usize {
        let mut n = 0;
        for s in shorts {
            if s.is_empty() || s.contains('/') || s == "." || s == ".." {
                continue;
            }
            let p = self.tmp().join(s);
            if p.is_dir() && !p.is_symlink() && fs::remove_dir_all(&p).is_ok() {
                n += 1;
            }
        }
        n
    }

    /// `log/` 超了上限 ⇒ 从最旧的删，删到不超；`keep`（正写着的那一份）不删。返回删了几份。
    pub fn prune_logs_except(&self, cap: u64, keep: &Path) -> usize {
        let Ok(rd) = fs::read_dir(self.log()) else {
            return 0;
        };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                m.is_file().then(|| {
                    (
                        m.modified().unwrap_or(std::time::UNIX_EPOCH),
                        m.len(),
                        e.path(),
                    )
                })
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        let mut n = 0;
        for (_, len, p) in files {
            if total <= cap {
                break;
            }
            if p != keep && fs::remove_file(&p).is_ok() {
                total -= len;
                n += 1;
            }
        }
        n
    }

    /// 用过的内存盘目录与它的主机表上限（MiB；未知 ⇒ None），照 `state/ramdisk`：一行 `<目录>\t<上限>` 或只有 `<目录>`，不重。
    pub fn ramdisk_records(&self) -> Vec<(PathBuf, Option<u64>)> {
        let mut out: Vec<(PathBuf, Option<u64>)> = Vec::new();
        for l in fs::read_to_string(self.state().join("ramdisk"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with('/'))
        {
            let (d, m) = match l.rsplit_once('\t').map(|(d, m)| (d, m.trim().parse().ok())) {
                Some((d, Some(m))) => (PathBuf::from(d), Some(m)),
                _ => (PathBuf::from(l), None),
            };
            match out.iter_mut().find(|(o, _)| *o == d) {
                Some((_, known)) => *known = known.or(m),
                None => out.push((d, m)),
            }
        }
        out
    }

    /// 用过的内存盘目录（`state/ramdisk`）。
    pub fn ramdisk_dirs(&self) -> Vec<PathBuf> {
        self.ramdisk_records().into_iter().map(|(d, _)| d).collect()
    }

    /// 清的时候认的内存盘目录：记录里带本根标记的，加上记录里各目录与根自己的上一级里、第一层带本根标记的目录
    ///（树清空了从记录里去掉的 · 主机表换了 `ramdisk` 路径的，标记还在就还认）。只认真目录，不跟链接。
    pub fn marked_ramdisk_dirs(&self) -> Vec<PathBuf> {
        let base = self.base();
        let mut out: Vec<PathBuf> = self
            .ramdisk_dirs()
            .into_iter()
            .filter(|d| ramdisk_is_ours(d, base))
            .collect();
        let mut parents: Vec<PathBuf> = out
            .iter()
            .map(|d| d.as_path())
            .chain(std::iter::once(base))
            .filter_map(|d| d.parent().map(Path::to_path_buf))
            .collect();
        parents.sort();
        parents.dedup();
        for p in parents {
            let Ok(rd) = fs::read_dir(&p) else { continue };
            for e in rd.flatten() {
                let d = e.path();
                if d != base
                    && !out.contains(&d)
                    && e.file_type().is_ok_and(|t| t.is_dir())
                    && ramdisk_is_ours(&d, base)
                {
                    out.push(d);
                }
            }
        }
        out
    }

    fn write_ramdisk_records(&self, recs: &[(PathBuf, Option<u64>)]) -> io::Result<()> {
        let lines: String = recs
            .iter()
            .map(|(d, m)| match m {
                Some(m) => format!("{}\t{m}\n", d.display()),
                None => format!("{}\n", d.display()),
            })
            .collect();
        fs::write(self.state().join("ramdisk"), lines)
    }

    fn remember_ramdisk(&self, dir: &Path, max_mib: u64) -> io::Result<()> {
        let mut recs = self.ramdisk_records();
        match recs.iter_mut().find(|(d, _)| d == dir) {
            Some((_, m)) if *m == Some(max_mib) => return Ok(()),
            Some((_, m)) => *m = Some(max_mib),
            None => recs.push((dir.to_path_buf(), Some(max_mib))),
        }
        self.write_ramdisk_records(&recs)
    }

    /// 收一个内存盘目录：照上一回量的（`sizes`），合计超了生效上限（`max_mib` 与配额取小）⇒ 从最久没用的那份起删到线下，
    /// `in_use` 认的那几份（`<项目>/<名>`）不删。目录不是本根的 · 还没量过 ⇒ 不收。删掉的改名进 `<目录>/.del-*`、另起线程删。
    pub fn trim_ramdisk(
        &self,
        dir: &Path,
        max_mib: u64,
        sizes: &RamSizes,
        in_use: &dyn Fn(&Path) -> bool,
        seq: &mut u64,
    ) -> Option<Trimmed> {
        if !ramdisk_is_ours(dir, self.base()) {
            return None;
        }
        let m = sizes.measured(dir)?;
        let limit = m.limit(max_mib.saturating_mul(MIB));
        let mut t = Trimmed {
            dropped: vec![],
            left: m.total,
            limit,
        };
        for i in pick_evictions(&m.copies, in_use, m.total, limit) {
            let c = &m.copies[i];
            *seq += 1;
            if self.drop_ramdisk_copy_in(dir, &dir.join(&c.rel), *seq) {
                sizes.forget(dir, &c.rel);
                t.left = t.left.saturating_sub(c.bytes);
                t.dropped.push((c.rel.clone(), c.bytes));
            }
        }
        Some(t)
    }

    /// 这几份（`<内存盘目录>/<项目>/<名>`）摸成此刻用过。
    pub fn touch_ramdisk_copies(&self, dir: &Path, rels: &[PathBuf]) {
        for r in rels {
            touch(&dir.join(r));
        }
    }

    /// 起作业前把作业帧点名的产物目录放上内存盘（换成指向 `<dir>/<项目>/<同一个相对路径>` 的链接）。
    /// 目录要是这个根的（`.devsched-root`；不在或空的就认下）；只换我们的链接（指向 `<dir>/<项目>/` 底下的），别人的不动。
    /// 已是我们的链接、内存盘那份在 ⇒ 照用；树里那个路径不在而内存盘那份在 ⇒ 直接链回去；
    /// 其余算新放上去：调用方已照上限收过（[`Root::trim_ramdisk`]）；记着的合计（`sizes` 里上一回量出的，量在另一条线程上，删过的已减掉）
    /// 仍 ≥ 生效上限（主机表上限与配额取小，余下的都在用）⇒ 这一趟落盘（树里建成真目录）、说一句；
    /// 还没量完过（节点刚起来 · 头一回用）⇒ 照放：为等一个数卡住帧循环不值，量完就照上限收。放完再要一回量。
    /// 上层已是链接（我们的 ⇒ 下层本来就在内存盘里；别人的 ⇒ 顺着它下去的不归我们动）⇒ 不再换；树里是真目录、内存盘那份往下 `Ramdisk::DEPTH` 层有我们的链接（下层在内存盘里）⇒ 这一趟照旧落盘、不说；
    /// 下层没有 ⇒ 内存盘那份当丢了删掉、照新放上去处理。
    /// 盘上原来那份真目录改名进 `<根>/projects/<项目>/.del-*`、另起线程删。
    pub fn place_builds(
        &self,
        project: &str,
        rd: &devsched_wire::Ramdisk,
        sizes: &RamSizes,
        seq: &mut u64,
    ) -> Result<Placed, String> {
        one_segment("项目名", project)?;
        let dir = Path::new(&rd.dir);
        if !dir.is_absolute() {
            return Err(format!("内存盘目录「{}」不是绝对路径", rd.dir));
        }
        claim_ramdisk(dir, self.base())?;
        let base = dir.join(project);
        own_dir(&base)?;
        self.remember_ramdisk(dir, rd.max)
            .map_err(|e| format!("无法记录用过的内存盘目录：{e}"))?;
        // 合计与生效上限（主机表上限与配额取小），MiB
        let used = sizes
            .measured(dir)
            .map(|m| (m.total / MIB, m.limit(rd.max.saturating_mul(MIB)) / MIB));
        sizes.request(dir);
        let gib = |m: u64| m as f64 / 1024.0;
        let proj = self.projects().join(project);
        let mut said = Vec::new();
        for b in &rd.builds {
            if !devsched_wire::Ramdisk::build_ok(b) {
                return Err(format!(
                    "构建产物目录「{b}」无法放入内存盘（须为 <树>/<目录> 或 target-*）"
                ));
            }
            let rel = Path::new(b.as_str());
            let p = proj.join(rel);
            let r = base.join(rel);
            let ancestor_linked = rel
                .ancestors()
                .skip(1)
                .filter(|a| !a.as_os_str().is_empty())
                .any(|a| {
                    fs::symlink_metadata(proj.join(a)).is_ok_and(|m| m.file_type().is_symlink())
                });
            if ancestor_linked {
                continue;
            }
            let meta = fs::symlink_metadata(&p).ok();
            let is_link = meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
            if is_link && !our_link(&p, &base) {
                continue; // 别人的链接
            }
            if is_link && fs::read_link(&p).is_ok_and(|t| t == r) && r.is_dir() {
                continue;
            }
            if meta.is_none() && r.is_dir() {
                // 链接被 clean 掉了，内存盘那份还在：链回去（它本来就算在合计里）
                if let Some(up) = p.parent() {
                    let _ = fs::create_dir_all(up);
                }
                std::os::unix::fs::symlink(&r, &p)
                    .map_err(|e| format!("创建链接 {} 失败：{e}", p.display()))?;
                continue;
            }
            if !is_link && r.exists() {
                if has_linked_below(&r, &p, devsched_wire::Ramdisk::DEPTH) {
                    continue;
                }
                *seq += 1;
                self.drop_ramdisk_copy_in(dir, &r, *seq);
            }
            if let Some((u, lim)) = used.filter(|(u, lim)| u >= lim) {
                if is_link {
                    let _ = fs::remove_file(&p);
                }
                let _ = fs::create_dir_all(&p);
                said.push(format!(
                    "[devsched 途中] 内存盘 {} 已占用 {:.1}G，达到上限 {:.1}G：{b} 本次作业改用磁盘\n",
                    rd.dir,
                    gib(u),
                    gib(lim)
                ));
                continue;
            }
            fs::create_dir_all(&r).map_err(|e| format!("创建 {} 失败：{e}", r.display()))?;
            if is_link {
                let _ = fs::remove_file(&p);
            } else if meta.is_some() {
                *seq += 1;
                let trash = proj.join(format!(".del-ram.{}.{seq}", std::process::id()));
                fs::rename(&p, &trash).map_err(|e| format!("移走 {} 失败：{e}", p.display()))?;
                remove_in_background(trash);
            }
            if let Some(up) = p.parent() {
                let _ = fs::create_dir_all(up);
            }
            std::os::unix::fs::symlink(&r, &p)
                .map_err(|e| format!("创建链接 {} 失败：{e}", p.display()))?;
        }
        Ok(Placed { said })
    }

    /// 起作业前收拾悬空的：这棵树与这一趟点名的树外 `target-*` 本身与往下 [`devsched_wire::Ramdisk::DEPTH`] 层里（产物目录最深就到那儿），指向记着的各内存盘目录（与这一趟帧带的那个）
    /// `<目录>/<项目>/` 底下、目标已不在的链接（按上限收掉了 · 重启）一律去掉：点名的随后照新放上去，没点名的工具照常在盘上建。
    pub fn drop_dangling_ramdisk_links(
        &self,
        project: &str,
        tree: &str,
        rd: Option<&devsched_wire::Ramdisk>,
    ) {
        if one_segment("项目名", project).is_err() {
            return;
        }
        let mut dirs = self.ramdisk_dirs();
        if let Some(d) = rd.map(|rd| PathBuf::from(&rd.dir)) {
            if d.is_absolute() && !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        if dirs.is_empty() {
            return;
        }
        let bases: Vec<PathBuf> = dirs.iter().map(|d| d.join(project)).collect();
        let mut heads: Vec<&str> = vec![tree];
        heads.extend(
            rd.into_iter()
                .flat_map(|rd| rd.builds.iter().filter_map(|b| b.split('/').next())),
        );
        heads.sort_unstable();
        heads.dedup();
        let proj = self.projects().join(project);
        for h in heads
            .into_iter()
            .filter(|h| one_segment("构建产物目录", h).is_ok())
        {
            drop_dangling_links(&proj.join(h), &bases, devsched_wire::Ramdisk::DEPTH);
        }
    }

    /// 这棵树（或树外产物目录）在各内存盘目录里的那份：删树时一起删。
    pub fn ramdisk_copies(&self, project: &str, tree: &str) -> Vec<PathBuf> {
        if one_segment("项目名", project).is_err() || one_segment("树名", tree).is_err() {
            return vec![];
        }
        self.ramdisk_dirs()
            .into_iter()
            .filter(|d| ramdisk_is_ours(d, self.base()))
            .map(|d| d.join(project).join(tree))
            .filter(|p| fs::symlink_metadata(p).is_ok())
            .collect()
    }

    /// 内存盘那份（`<内存盘目录>/<项目>/<树>`）改名进 `<内存盘目录>/.del-*`（同一盘，瞬时），另起线程删。
    pub fn drop_ramdisk_copy(&self, copy: &Path, seq: u64) {
        if let Some(dir) = copy.parent().and_then(Path::parent) {
            self.drop_ramdisk_copy_in(dir, copy, seq);
        }
    }

    fn drop_ramdisk_copy_in(&self, dir: &Path, copy: &Path, seq: u64) -> bool {
        let trash = dir.join(format!(".del-ram.{}.{seq}", std::process::id()));
        let moved = fs::rename(copy, &trash).is_ok();
        if moved {
            remove_in_background(trash);
        }
        moved
    }

    /// 起来时清各内存盘目录（只清有本根标记的）里没有树记着的（`<项目>/<树>` 在 `<根>/projects/<项目>/<树>` 已不在）
    /// 与没删完的 `.del-*`。一份树都不剩的目录连标记整个挪开删掉、与不再是我们的目录（标记没了 · 别人的）一起从 `state/ramdisk` 去掉
    /// （主机表换了或去掉了 `ramdisk`，记录不只增）；主机表还写着它的，下一趟放内存盘时再记上。
    pub fn clear_ramdisk_orphans(&self) -> usize {
        let mut n = 0;
        let mut keep = Vec::new();
        let recs = self.ramdisk_records();
        for (dir, max) in &recs {
            if !ramdisk_is_ours(dir, self.base()) {
                continue;
            }
            let (mut kept, mut gone) = (0, Vec::new());
            for p in fs::read_dir(dir).into_iter().flat_map(|rd| rd.flatten()) {
                let name = p.file_name();
                if !p.file_type().is_ok_and(|t| t.is_dir()) {
                    continue; // 标记那份
                }
                if name.to_string_lossy().starts_with(".del-") {
                    gone.push(p.path());
                    continue;
                }
                for t in fs::read_dir(p.path())
                    .into_iter()
                    .flat_map(|rd| rd.flatten())
                {
                    let owner = self.projects().join(&name).join(t.file_name());
                    if fs::symlink_metadata(&owner).is_err() {
                        gone.push(t.path());
                    } else {
                        kept += 1;
                    }
                }
            }
            n += gone.len();
            if kept > 0 {
                gone.into_iter().for_each(remove_in_background);
                keep.push((dir.clone(), *max));
                continue;
            }
            // 一份树都不剩：连标记整个挪开删掉、去记录（记录去掉时目录已不在，wipe 只扫根的上一级也漏不下它）
            let aside = dir.with_file_name(format!(
                ".del-{}.{}",
                dir.file_name().unwrap_or_default().to_string_lossy(),
                std::process::id()
            ));
            match fs::rename(dir, &aside) {
                Ok(()) => remove_in_background(aside),
                Err(_) => {
                    let _ = fs::remove_dir_all(dir);
                }
            }
        }
        if keep != recs {
            // 记录一去，起作业前那一道（只认记着的目录）就认不出指进它的链接：先删各树里悬空的
            for (dir, _) in recs.iter().filter(|r| !keep.contains(r)) {
                self.drop_dangling_links_into(dir);
            }
            let _ = self.write_ramdisk_records(&keep);
        }
        n
    }

    /// 各项目下各树（连树外产物目录）里指进内存盘目录 `dir`、已经悬空的链接删掉（往下 `Ramdisk::DEPTH` 层）。
    fn drop_dangling_links_into(&self, dir: &Path) {
        for p in fs::read_dir(self.projects())
            .into_iter()
            .flatten()
            .flatten()
        {
            let base = [dir.join(p.file_name())];
            for t in fs::read_dir(p.path()).into_iter().flatten().flatten() {
                drop_dangling_links(&t.path(), &base, devsched_wire::Ramdisk::DEPTH);
            }
        }
    }
}

#[cfg(test)]
pub mod testdir {
    use std::path::PathBuf;

    /// 测试用的私有临时目录（`/tmp/dn<4 位>`，只给自己，测完删）。名字要短：根下 `t/xxxx` 再接 80 字节要 < 108，
    /// 经调度跑时 TMPDIR 本身就是远端的 `<根>/t/xxxx`，在它下面再套一层就超了 ⇒ 直接放 `/tmp`。
    pub struct TestDir(pub PathBuf);
    impl TestDir {
        pub fn new(_tag: &str) -> TestDir {
            use std::os::unix::fs::PermissionsExt;
            loop {
                let n = super::SEQ
                    .fetch_add(1, super::Ordering::Relaxed)
                    .wrapping_add(std::process::id().wrapping_mul(7919));
                let p = PathBuf::from(format!("/tmp/dn{}", super::short_id(n)));
                match std::fs::create_dir(&p) {
                    Ok(()) => {
                        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700))
                            .unwrap();
                        return TestDir(p);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("建测试目录 {}：{e}", p.display()),
                }
            }
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testdir::TestDir;
    use super::*;

    /// 触发写法里认的种类与级跟 `ON_FORMAT` 钉在一起：名单一变这条就红——改名单的人同时给 `ON_FORMAT` 加一（旧版守着的读不懂新写法），
    /// 再把这里记的名单与格式号一起改。
    #[test]
    fn on_format_follows_kinds() {
        let kinds: Vec<&str> = life_core::Kind::ALL.iter().map(|k| k.name()).collect();
        let levels: Vec<&str> = life_core::Level::ALL.iter().map(|l| l.name()).collect();
        assert_eq!(
            (ON_FORMAT, kinds, levels),
            (
                2,
                vec!["idle", "lost", "threads", "procs", "mem", "psi", "disk", "io"],
                vec!["refuse", "shed", "exit", "clear", "wipe"],
            )
        );
    }

    fn copy(rel: &str, bytes: u64, hours_ago: u64) -> RamCopy {
        RamCopy {
            rel: PathBuf::from(rel),
            bytes,
            used: SystemTime::now() - std::time::Duration::from_secs(3600 * hours_ago),
        }
    }

    /// 超了上限从最久没用的挑起、在用的跳过、到线下就停；没超一份不挑。
    #[test]
    fn evictions_go_oldest_first_skip_in_use_and_stop_below_the_line() {
        let c = [
            copy("p/new", 10, 1),
            copy("p/old", 10, 3),
            copy("p/mid", 10, 2),
        ];
        let none = |_: &Path| false;
        assert_eq!(
            pick_evictions(&c, &none, 30, 20),
            [1],
            "删最旧的一份就到线下"
        );
        assert_eq!(pick_evictions(&c, &none, 30, 5), [1, 2, 0]);
        assert!(pick_evictions(&c, &none, 30, 30).is_empty(), "没超不删");
        let old_busy = |p: &Path| p == Path::new("p/old");
        assert_eq!(
            pick_evictions(&c, &old_busy, 30, 20),
            [2],
            "在用的跳过、删下一份"
        );
    }

    /// 重启后内存盘目录整个没了：起来清一遍时先删各树里指进它的悬空链接，再把它从记录里去掉；
    /// 不悬空的、指别处的链接不动。（hn 那次：记录先去了，起作业前那一道认不出这些链接，构建目录一直建不起来）
    #[test]
    fn a_vanished_ramdisk_takes_its_dangling_links_with_its_record() {
        let d = TestDir::new("rdgone");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let rd = d.0.join("shm");
        fs::create_dir_all(rd.join("p/t1/target")).unwrap();
        fs::write(rd.join(RAMDISK_MARK), format!("{}\n", r.base().display())).unwrap();
        r.remember_ramdisk(&rd, 8).unwrap();
        let tree = r.projects().join("p/t1");
        fs::create_dir_all(tree.join("sub")).unwrap();
        std::os::unix::fs::symlink(rd.join("p/t1/target"), tree.join("target")).unwrap();
        std::os::unix::fs::symlink(d.0.join("elsewhere"), tree.join("sub/other")).unwrap();
        let out = r.projects().join("p/target-ab");
        std::os::unix::fs::symlink(rd.join("p/target-ab"), &out).unwrap();
        fs::remove_dir_all(&rd).unwrap();
        r.clear_ramdisk_orphans();
        assert!(
            fs::symlink_metadata(tree.join("target")).is_err(),
            "树里指进去的悬空链接删了"
        );
        assert!(
            fs::symlink_metadata(&out).is_err(),
            "树外产物目录那条也删了"
        );
        assert!(
            fs::symlink_metadata(tree.join("sub/other")).is_ok(),
            "不指进内存盘的链接不动"
        );
        assert!(r.ramdisk_dirs().is_empty(), "记录去掉了");
    }

    /// 起来清过、一份树都不剩的内存盘目录：连标记整个删掉再去记录（记录去掉时目录已不在，wipe 只扫根的上一级也漏不下它）；
    /// 还有树的照留、照记。
    #[test]
    fn an_emptied_ramdisk_dir_goes_with_its_record() {
        let d = TestDir::new("rdempty");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let empty = d.0.join("far/shm-a");
        let busy = d.0.join("far/shm-b");
        for rd in [&empty, &busy] {
            fs::create_dir_all(rd.join("p/t1/target")).unwrap();
            fs::write(rd.join(RAMDISK_MARK), format!("{}\n", r.base().display())).unwrap();
            r.remember_ramdisk(rd, 8).unwrap();
        }
        fs::create_dir_all(r.projects().join("p/t1")).unwrap();
        fs::remove_dir_all(busy.join("p/t1")).unwrap();
        fs::create_dir_all(busy.join("p/t1/target")).unwrap();
        // empty 那份记的树 t9 在根里已不在；busy 那份的 t1 还在
        fs::rename(empty.join("p/t1"), empty.join("p/t9")).unwrap();
        r.clear_ramdisk_orphans();
        let deadline = std::time::Instant::now() + devsched_wire::WALL_CEILING;
        while empty.join("p/t9").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        r.clear_ramdisk_orphans();
        assert!(!empty.exists(), "空了的内存盘目录连标记删掉");
        assert!(busy.join(RAMDISK_MARK).exists(), "还有树的照留");
        assert_eq!(
            r.ramdisk_dirs(),
            std::slice::from_ref(&busy),
            "记录只剩还有树的"
        );
    }

    /// 内存盘目录与它下面的 `<项目>/` 只给自己：自己的放完是 0700（原来 0777 的也收紧、新建的也一样）；
    /// 是链接的不认（别人能拿它把我们的产物引到他的目录）。
    #[test]
    fn ramdisk_dirs_are_ours_alone() {
        let d = TestDir::new("rdown");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let mode = |p: &Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
        let rd_of = |dir: &Path| devsched_wire::Ramdisk {
            dir: dir.display().to_string(),
            max: 64,
            builds: vec!["t1/target".into()],
        };
        let sizes = RamSizes::with_measure(|_| RamMeasure::default());
        let mut seq = 0;
        // 自己的 0777 目录 ⇒ 收紧
        let open = d.0.join("open");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
        r.place_builds("p", &rd_of(&open), &sizes, &mut seq)
            .unwrap();
        assert_eq!(mode(&open), 0o700, "自己的内存盘目录收成 0700");
        assert_eq!(mode(&open.join("p")), 0o700, "<项目>/ 也是 0700");
        // 还没有的 ⇒ 以 0700 建
        let fresh = d.0.join("a/fresh");
        r.place_builds("p", &rd_of(&fresh), &sizes, &mut seq)
            .unwrap();
        assert_eq!(mode(&fresh), 0o700);
        assert_eq!(mode(&fresh.join("p")), 0o700);
        // 指向一个空目录的链接 ⇒ 不认
        let real = d.0.join("real");
        fs::create_dir(&real).unwrap();
        let link = d.0.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(r
            .place_builds("p", &rd_of(&link), &sizes, &mut seq)
            .is_err());
        assert!(
            !real.join(RAMDISK_MARK).exists(),
            "链接后面那个目录一个字都不写"
        );
        // 不是本根的（不空又没标记）⇒ 不认，权限也不动
        let shared = d.0.join("shared");
        fs::create_dir(&shared).unwrap();
        fs::write(shared.join("x"), "").unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(r
            .place_builds("p", &rd_of(&shared), &sizes, &mut seq)
            .is_err());
        assert_eq!(mode(&shared), 0o755, "不是本根的目录权限不动");
        // 属主不是本账号 ⇒ 不认（换一个 uid 来看同一个目录）；不是目录 ⇒ 不认
        // SAFETY: geteuid 没有前置条件
        let me = unsafe { libc::geteuid() };
        assert!(own_dir_as(&real, me.wrapping_add(1)).is_err());
        assert!(own_dir_as(&real, me).is_ok());
        fs::write(d.0.join("f"), "").unwrap();
        assert!(own_dir_as(&d.0.join("f"), me).is_err());
        // 上层别人也能写、又没有粘滞位 ⇒ 最后一层随时能被换掉：不认；有粘滞位（/dev/shm · /tmp 那样）⇒ 照用
        let open_up = d.0.join("openup");
        fs::create_dir(&open_up).unwrap();
        fs::set_permissions(&open_up, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(own_dir_as(&open_up.join("rd"), me).is_err());
        assert!(!open_up.join("rd").exists(), "不认的不建");
        fs::set_permissions(&open_up, fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(own_dir_as(&open_up.join("rd"), me).is_ok());
        // 上层是自己的链接、指着别人可写又没有粘滞位的目录 ⇒ 照指着的查出来、不用
        fs::set_permissions(&open_up, fs::Permissions::from_mode(0o777)).unwrap();
        let via = d.0.join("via");
        std::os::unix::fs::symlink(&open_up, &via).unwrap();
        assert!(own_dir_as(&via.join("rd2"), me).is_err());
        fs::set_permissions(&open_up, fs::Permissions::from_mode(0o1777)).unwrap();
        // 中间几层由我们建的也只给自己
        assert!(own_dir_as(&d.0.join("mid/a/rd"), me).is_ok());
        assert_eq!(mode(&d.0.join("mid/a")), 0o700);
        // 根下各项也是 0700
        assert_eq!(mode(&r.state()), 0o700);
        assert_eq!(mode(&r.projects()), 0o700);
    }

    /// 溢出号：跟调度端 sh 那一截跑同一张判例表（`uid_map` 读不到 ⇒ 不认）。
    #[test]
    fn overflow_cases_hold_for_rust() {
        for (i, (map, over, want)) in devsched_wire::guard::OVERFLOW_CASES.iter().enumerate() {
            assert_eq!(
                overflow_from(*map, *over),
                *want,
                "判例 {i}：{map:?} {over:?}"
            );
        }
    }

    /// 上级组或其他人能写那一截：跟调度端 sh 那一段跑同一张判例表（`trust=own` 的台不查粘滞位）。
    #[test]
    fn open_up_cases_hold_for_rust() {
        for (i, (own, up, pass)) in devsched_wire::guard::OPEN_UP_CASES.iter().enumerate() {
            let d = TestDir::new("openup");
            let up_dir = d.0.join("up");
            fs::create_dir_all(up_dir.join("root/state")).unwrap();
            fs::set_permissions(&up_dir, fs::Permissions::from_mode(*up)).unwrap();
            let r = Root::new(up_dir.join("root")).with_own(*own);
            assert_eq!(r.guard().is_ok(), *pass, "判例 {i}：可信 {own} 上级 {up:o}");
            fs::set_permissions(&up_dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        // 可信台照查的：`state/` 是链接 · 根不是本账号的 ⇒ 照旧拒
        let d = TestDir::new("ownstill");
        let other = d.0.join("other");
        fs::create_dir_all(d.0.join("r")).unwrap();
        fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&other, d.0.join("r/state")).unwrap();
        assert!(Root::new(d.0.join("r")).with_own(true).guard().is_err());
        assert!(own_root(Path::new("/usr"), false, true).is_err());
    }

    /// 根只认本账号独占的：上级组或其他人能写又没粘滞位 ⇒ 拒、根不建；有粘滞位 ⇒ 照用；
    /// 根是自己的链接 ⇒ 照指着的查；`state/` 是链接 ⇒ 拒。
    #[test]
    fn root_must_be_ours_alone() {
        let d = TestDir::new("rootown");
        let open = d.0.join("open");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
        let r = Root::new(open.join("root"));
        assert!(r.ensure().is_err(), "上级 0777 无粘滞位 ⇒ 拒");
        assert!(!open.join("root").exists(), "拒了就不建");
        // 根是自己的链接，指着的那个上级 0777 无粘滞位 ⇒ 照指着的查出来
        fs::create_dir(open.join("root")).unwrap();
        let l = d.0.join("link");
        std::os::unix::fs::symlink(open.join("root"), &l).unwrap();
        assert!(Root::new(&l).ensure().is_err(), "链接指着的那条也查");
        fs::set_permissions(&open, fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(r.ensure().is_ok(), "有粘滞位 ⇒ 照用");
        assert!(Root::new(&l).ensure().is_ok(), "自己的链接 ⇒ 照指着的用");
        // state 是链接（别人抢建的根里那样）⇒ 拒
        let other = d.0.join("other");
        fs::create_dir(&other).unwrap();
        fs::create_dir(d.0.join("r2")).unwrap();
        std::os::unix::fs::symlink(&other, d.0.join("r2/state")).unwrap();
        assert!(
            Root::new(d.0.join("r2")).ensure().is_err(),
            "state 是链接 ⇒ 拒"
        );
    }

    /// 断了的那一刻只记最早的一回，删了就量不到。
    #[test]
    fn lost_keeps_the_first_moment_until_cleared() {
        let d = TestDir::new("lost");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        assert_eq!(r.lost_for(), None);
        r.mark_lost();
        let first = fs::metadata(r.lost_stamp()).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        r.mark_lost();
        assert_eq!(
            fs::metadata(r.lost_stamp()).unwrap().modified().unwrap(),
            first,
            "再记不挪那一刻"
        );
        assert!(r.lost_for().is_some());
        r.clear_lost();
        assert_eq!(r.lost_for(), None);
    }

    /// 内存盘目录与它的上限只记在 `state/ramdisk` 一份里：一行 `<目录>\t<上限 MiB>`，上限还不知道的只写目录。
    #[test]
    fn ramdisk_record_keeps_dir_and_limit_on_one_line() {
        let d = TestDir::new("rdrec");
        let r = Root::new(&d.0);
        r.ensure().unwrap();
        fs::write(r.state().join("ramdisk"), "/dev/shm/a\t64\n/dev/shm/b\n").unwrap();
        assert_eq!(
            r.ramdisk_records(),
            [
                (PathBuf::from("/dev/shm/a"), Some(64)),
                (PathBuf::from("/dev/shm/b"), None)
            ]
        );
        r.remember_ramdisk(Path::new("/dev/shm/b"), 8).unwrap();
        assert_eq!(
            fs::read_to_string(r.state().join("ramdisk")).unwrap(),
            "/dev/shm/a\t64\n/dev/shm/b\t8\n"
        );
        assert!(!r.state().join("ramdisk.max").exists(), "上限不另放一份");
        // 同一目录两行、上限在后一行 ⇒ 照认上限；目录名里带制表符 ⇒ 只有末段是数才当上限
        fs::write(
            r.state().join("ramdisk"),
            "/dev/shm/a\n/dev/shm/a\t64\n/dev/shm/t\tx\n/dev/shm/t\tx\t8\n",
        )
        .unwrap();
        assert_eq!(
            r.ramdisk_records(),
            [
                (PathBuf::from("/dev/shm/a"), Some(64)),
                (PathBuf::from("/dev/shm/t\tx"), Some(8))
            ]
        );
    }

    /// 量内存盘：每一份 `<项目>/<名>` 报大小；正在删的 `.del-*` 不算进合计（不然收的时候为它多删一份在用的旁边那份）。
    #[test]
    fn ram_measure_lists_copies_and_skips_trash_being_deleted() {
        let t = TestDir::new("rm");
        let d = &t.0;
        fs::create_dir_all(d.join("p/w/.build")).unwrap();
        fs::write(d.join("p/w/.build/f"), vec![1u8; 64 << 10]).unwrap();
        fs::create_dir_all(d.join(".del-ram.1.1")).unwrap();
        fs::write(d.join(".del-ram.1.1/f"), vec![1u8; 1 << 20]).unwrap();
        let m = measure_ram(d);
        assert_eq!(m.copies.len(), 1);
        assert_eq!(m.copies[0].rel, Path::new("p/w"));
        assert!(m.copies[0].bytes >= 64 << 10);
        assert!(m.total < 1 << 20, "{}", m.total);
    }

    /// 生效上限：配额读得到 ⇒ 与「硬限 − 本账号在那里别的占用」取小。
    #[test]
    fn effective_limit_takes_the_quota_room_into_account() {
        let mut m = RamMeasure {
            total: 100,
            ..Default::default()
        };
        assert_eq!(m.limit(64), 64, "没配额 ⇒ 主机表上限");
        m.quota = Some(crate::quota::Quota {
            hard: 200,
            used: 130,
        });
        // 别的占用 30 ⇒ 我们最多 180 − 30 ＝ 150；主机表 64 更小
        assert_eq!(m.limit(64), 64);
        m.quota = Some(crate::quota::Quota {
            hard: 200,
            used: 200,
        });
        // 配额写满（我们 100 · 别的 100）⇒ 我们最多 180 − 100 ＝ 80 < 100：收得动
        assert_eq!(m.limit(1000), 80);
        assert!(m.total > m.limit(1000), "配额写满时合计超生效上限、要收");
    }

    /// 删掉一份：合计与配额已用一起减，生效上限不因它变小。
    #[test]
    fn forgetting_a_copy_lowers_total_and_quota_use_together() {
        let sizes = RamSizes::with_measure(|_| RamMeasure {
            total: 100,
            copies: vec![copy("p/a", 40, 1)],
            quota: Some(crate::quota::Quota {
                hard: 200,
                used: 150,
            }),
        });
        let d = Path::new("/nowhere/rd");
        sizes.request(d);
        let t = std::time::Instant::now();
        while sizes.measured(d).is_none() && t.elapsed() < devsched_wire::WALL_CEILING {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let before = sizes.measured(d).unwrap().limit(1000);
        sizes.forget(d, Path::new("p/a"));
        let m = sizes.measured(d).unwrap();
        assert_eq!((m.total, m.quota.unwrap().used), (60, 110));
        assert_eq!(m.limit(1000), before);
    }

    #[test]
    fn too_long_root_refuses_run_tmp() {
        let d = TestDir::new("root-long");
        // 根本身就占掉 ≥ 108 − 80 − "/t/xxxx" 的字节
        let mut base = d.0.clone();
        while base.as_os_str().len() + "/t/xxxx".len() + SOCKET_SUFFIX_RESERVE < SUN_PATH_MAX {
            base = base.join("deeper");
        }
        let r = Root::new(&base);
        match r.make_run_tmp() {
            Err(TmpError::TooLong { .. }) => {}
            other => panic!("该报超长：{other:?}"),
        }
        assert!(!r.tmp().exists(), "超长时不该建 t/");
    }

    #[test]
    fn short_root_makes_four_char_tmp_and_env() {
        let d = TestDir::new("root-ok");
        let r = Root::new(&d.0);
        r.ensure().unwrap();
        let a = r.make_run_tmp().unwrap();
        let b = r.make_run_tmp().unwrap();
        assert_eq!(a.short.len(), 4);
        assert_ne!(a.short, b.short);
        assert!(a.dir.is_dir());
        assert_eq!(a.dir.parent().unwrap(), r.tmp());
        let front = vec!["/e/a/bin".to_string(), "/e/b/bin".to_string()];
        let env = r.job_env(
            &a,
            Some(std::ffi::OsStr::new("/usr/bin")),
            &front,
            &[("Q_SOCK".into(), PathBuf::from("/r/state/svc-q.sock"))],
        );
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| PathBuf::from(v))
        };
        assert_eq!(get("TMPDIR").unwrap(), a.dir);
        assert_eq!(get("HOME").unwrap(), a.dir, "HOME 是这趟的临时目录");
        assert_eq!(get(devsched_wire::JOB_VAR).unwrap(), a.tag());
        assert_eq!(
            get("PATH").unwrap(),
            PathBuf::from("/e/a/bin:/e/b/bin:/usr/bin")
        );
        assert_eq!(get("Q_SOCK").unwrap(), PathBuf::from("/r/state/svc-q.sock"));
        // 节点自己一个变量都不多设：只有这几样
        let mut names: Vec<&str> = env.iter().map(|(n, _)| n.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            [devsched_wire::JOB_VAR, "HOME", "PATH", "Q_SOCK", "TMPDIR"]
        );
        assert!(r.env_dir().is_dir() && !r.base().join("toolchains").exists());
        assert_eq!(
            r.clear_tmp_of(&[a.short.clone(), "..".into(), "nope".into()]),
            1
        );
        assert!(b.dir.exists(), "没点名的不删");
        assert!(!a.dir.exists());
    }

    #[test]
    fn job_cwd_stays_in_tree() {
        let r = Root::new("/r");
        assert_eq!(
            r.job_cwd("p", "w", "a/b").unwrap(),
            PathBuf::from("/r/projects/p/w/a/b")
        );
        assert_eq!(
            r.job_cwd("p", "w", "").unwrap(),
            PathBuf::from("/r/projects/p/w")
        );
        assert!(r.job_cwd("p", "w", "../x").is_err());
        assert!(r.job_cwd("p", "w", "/etc").is_err());
        assert!(r.job_cwd("..", "w", "").is_err());
        assert!(r.job_cwd("p", "a/b", "").is_err());
    }

    #[test]
    fn logs_pruned_oldest_first() {
        let d = TestDir::new("root-log");
        let r = Root::new(&d.0);
        r.ensure().unwrap();
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let p = r.log().join(name);
            fs::write(&p, vec![b'x'; 100]).unwrap();
            let t =
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + i as u64 * 10);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        let keep = r.log().join("a");
        assert_eq!(
            r.prune_logs_except(150, &keep),
            2,
            "正写着的最旧那份不删，删 b · c"
        );
        assert!(keep.exists());
        assert!(!r.log().join("b").exists() && !r.log().join("c").exists());
        assert_eq!(r.prune_logs_except(150, &keep), 0);
    }

    #[test]
    fn job_path_is_front_then_frame_or_node_path_and_tree_less_jobs_run_in_env() {
        let d = TestDir::new("root-path");
        let r = Root::new(&d.0);
        // 根下随便有什么目录，PATH 只照帧给的段
        fs::create_dir_all(r.base().join("toolchains/x/bin")).unwrap();
        assert_eq!(
            r.job_path(&["/f/bin".into()], Some(std::ffi::OsStr::new("/usr/bin"))),
            OsString::from("/f/bin:/usr/bin")
        );
        assert_eq!(
            r.job_path(&[], Some(std::ffi::OsStr::new("/usr/bin"))),
            OsString::from("/usr/bin")
        );
        assert_eq!(r.job_cwd("p", "", "../../x").unwrap(), r.env_dir());
    }

    #[test]
    fn env_item_is_one_segment_not_starting_with_a_dot() {
        let r = Root::new("/r");
        for bad in ["a/b", "..", ".", "", ".x", "a/", "a/.", "../x"] {
            let e = r.env_item(bad).expect_err(bad);
            assert_eq!(e, format!("环境项「{bad}」不是单段目录名"));
        }
        assert_eq!(r.env_item("qz-0123").unwrap(), r.env_dir().join("qz-0123"));
    }

    #[test]
    fn socket_path_limit() {
        assert!(unix_path_ok(Path::new("/short/n.sock")));
        let long = "/".to_string() + &"x".repeat(SUN_PATH_MAX);
        assert!(!unix_path_ok(Path::new(&long)));
    }
}
