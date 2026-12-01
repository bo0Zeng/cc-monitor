//! 路径的平台语义（`path_key` 处理 NTFS 的大小写不敏感 · 临时根 · uid · 设备号 · 文档目录 · 保留设备名）。
//! 与 [`super::proc`] 分开：这些既不是 `/proc` 也不是进程身份，两边各自长平台分支。

use crate::platform::fs::Ro;
use std::path::{Path, PathBuf};

/// 这台认路径照不照 Windows 的规矩（NTFS 不分大小写 · 扩展长度前缀 `\\?\` 与平常那一形是同一处）。
const WINDOWS_RULES: bool = cfg!(windows);

/// 认路径用的键：Windows 上折大小写（notify 在 NTFS 上大小写会变，不折就重复报）、扩展长度那一形（`canonicalize` 交回的
/// `\\?\C:\…` · `\\?\UNC\…`）换成平常那一形；别的平台原样。只当键用，不拿去显示。
pub fn path_key(p: &Path) -> PathBuf {
    key_as(p, WINDOWS_RULES)
}

/// `p` 落不落在 `root` 底下（按段比）。两边先照同一种规范化（[`path_key`]）再比：原样的、折过的键、解开链接的扩展长度那一形都对得上 ——
/// 认路径归属只许经这里，别拿一边规范化过的去 `starts_with` 另一边原样的（Windows 上对不上）。
pub fn is_under(p: &Path, root: &Path) -> bool {
    under_as(p, root, WINDOWS_RULES)
}

/// [`path_key`] 两臂都能喂的那一形（`windows` ＝ 照 Windows 的规矩）；判据直接喂 `true` 测 Windows 那一臂。
pub fn key_as(p: &Path, windows: bool) -> PathBuf {
    if !windows {
        return p.to_path_buf();
    }
    let s = p.to_string_lossy().to_ascii_lowercase();
    let sep = |c: u8| c == b'\\' || c == b'/';
    let b = s.as_bytes();
    if !(b.len() >= 4 && sep(b[0]) && sep(b[1]) && b[2] == b'?' && sep(b[3])) {
        return PathBuf::from(s);
    }
    // 扩展长度前缀：`\\?\UNC\服务器\…` ⇒ `\\服务器\…`；`\\?\C:\…` ⇒ `C:\…`（已折成小写）。
    let rest = &s[4..];
    match rest.strip_prefix("unc") {
        Some(r) if r.bytes().next().is_some_and(sep) => {
            PathBuf::from(format!("{}{}", &s[..2], &r[1..]))
        }
        _ => PathBuf::from(rest),
    }
}

fn under_as(p: &Path, root: &Path, windows: bool) -> bool {
    key_as(p, windows).starts_with(key_as(root, windows))
}

/// 本平台放「每用户临时文件」的那个根目录（与 [`current_uid`] 一起是平台原语）。
/// `observe/tmux_observe.rs::tmux_socket_dir`（读 `TMUX_TMPDIR`、拼 `tmux-<uid>`）是 tmux 的约定，留在 `observe/`。
/// 非 unix 那一臂给 `std::env::temp_dir()`：那里没有 tmux、这条路走不到，给一个真实的根目录只为别撒谎。
#[cfg(unix)]
pub fn temp_root() -> PathBuf {
    PathBuf::from("/tmp")
}

#[cfg(not(unix))]
pub fn temp_root() -> PathBuf {
    std::env::temp_dir()
}

/// 跑着的这个进程的 uid。**非 unix 上没有这个概念 ⇒ 给 `0`**。
///
/// ⚠⚠ **两条 cfg 臂缺一不可**：只写 `unsafe { libc::getuid() }` 的话本机 cargo test 全绿、
/// Windows 侧编不过。它和 [`temp_root`] 住同一处：两半合起来才是一条路径。
#[cfg(unix)]
pub fn current_uid() -> u32 {
    // SAFETY: `getuid` 无副作用、不会失败。
    unsafe { libc::getuid() }
}

#[cfg(not(unix))]
pub fn current_uid() -> u32 {
    0
}

/// 本账号在账号数据库里登记的家目录（`getpwuid_r`），**不看 `$HOME`**：测试与台架会改 `$HOME`，这一格要的正是「改之前那一个」。
/// 查不到 ⇒ `None`；非 unix ⇒ `None`（那里没有常驻这一形，问它的只有常驻后端起来那一刻）。
#[cfg(unix)]
pub fn account_home() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    // SAFETY: `pwd` 由 `getpwuid_r` 填；`buf` 活到读完 `pw_dir`；返回的 `out` 只在非空时解引用。
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(
            libc::getuid(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut out,
        );
        if rc != 0 || out.is_null() || pwd.pw_dir.is_null() {
            return None;
        }
        let dir = std::ffi::CStr::from_ptr(pwd.pw_dir);
        let p = PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes()));
        (!p.as_os_str().is_empty()).then_some(p)
    }
}

#[cfg(not(unix))]
pub fn account_home() -> Option<PathBuf> {
    None
}

/// 一个路径（跟链接）所在文件系统的设备号 —— 走一棵树时「这一层是不是挂着另一个文件系统」那一判用它
/// （`files::index::build` · `files::size`）。调用方只把它用在「不跟链接地看过、确是目录」的条目上，跟不跟链接在那里没有差别。
/// 非 unix ⇒ `None`：那一判在那个平台上不开口（全当同一个文件系统），不编一个数。
pub fn device_of(p: &Path) -> Option<u64> {
    Ro::dev(&Ro::metadata(p).ok()?)
}

/// 一个路径（**跟链接**，与 `files-stat` 其余几格同源）的属主：用户名；查不到名字 ⇒ uid 的数字串。
/// 非 unix ⇒ `None`（那边的属主是另一套东西，不编一个）。
#[cfg(unix)]
pub fn owner_of(p: &Path) -> Option<String> {
    let uid = Ro::uid(&Ro::metadata(p).ok()?)?;
    Some(user_name(uid).unwrap_or_else(|| uid.to_string()))
}

#[cfg(not(unix))]
pub fn owner_of(_p: &Path) -> Option<String> {
    None
}

/// uid → 用户名（`getpwuid_r`，可重入；查不到 / 名字不是 UTF-8 ⇒ `None`）。
#[cfg(unix)]
fn user_name(uid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: `pwd` 由 libc 填；`buf` 活过本函数、长度如实交出；`out` 只在回 0 且非空时读。
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pwd.pw_name.is_null() {
        return None;
    }
    // SAFETY: 上面判过非空；`pw_name` 指进 `buf`，以 NUL 收尾。
    let name = unsafe { std::ffi::CStr::from_ptr(pwd.pw_name) };
    name.to_str().ok().map(str::to_string)
}

/// 路径**本身**是符号链接 ⇒ 它的目标原文（`readlink`，不解、不跟）；不是链接 / 读不到 ⇒ `None`。
pub fn link_target_of(p: &Path) -> Option<std::path::PathBuf> {
    Ro::read_link(p).ok()
}

/// 这台机器的「文档」目录（Windows 上 OneDrive 会把它挪走 ⇒ 问系统 `SHGetKnownFolderPath`）。`$PROFILE` 在哪由那台后端问它自己的系统。
/// 非 Windows ⇒ `None`（那里没有 `$PROFILE` 要找，调用方退回 `home/Documents`）。
#[cfg(windows)]
pub(crate) fn documents_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;
    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    /// `FOLDERID_Documents` = `{FDD39AD0-238F-46AF-ADB4-6C85480369C7}`。
    const FOLDERID_DOCUMENTS: Guid = Guid {
        d1: 0xFDD3_9AD0,
        d2: 0x238F,
        d3: 0x46AF,
        d4: [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7],
    };
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            flags: u32,
            token: *mut core::ffi::c_void,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(pv: *mut core::ffi::c_void);
    }
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: 出参是一个指针槽；成功时系统分配、我们按约定用 `CoTaskMemFree` 还回去（失败时也可能分配，同样还）。
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_DOCUMENTS, 0, std::ptr::null_mut(), &mut p) };
    let out = if hr >= 0 && !p.is_null() {
        // SAFETY: 成功时 `p` 指向一个以 0 结尾的 UTF-16 串。
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        let wide = unsafe { std::slice::from_raw_parts(p, len) };
        Some(PathBuf::from(std::ffi::OsString::from_wide(wide)))
    } else {
        None
    };
    if !p.is_null() {
        // SAFETY: `p` 由 `SHGetKnownFolderPath` 分配。
        unsafe { CoTaskMemFree(p.cast()) };
    }
    out
}

#[cfg(not(windows))]
pub(crate) fn documents_dir() -> Option<PathBuf> {
    None
}

/// 这台的文件系统**有没有可执行位**（unix 有；Windows 没有 —— 那边写口的改权限如实回失败，调用方据此不发）。
pub fn has_exec_bits() -> bool {
    cfg!(unix)
}

/// 〔原 `assets/door.rs`，今住 `common/door.rs`〕`rel`（`/` 或 `\` 分隔）接在 `home` 底下：分隔符跟 `home` 自己的写法走
/// （`home` 里只有 `\` ⇒ `\`，否则 `/`）—— 那台机器的 home 是什么写法由它自己的后端答，这里只照着拼。
/// 只拼、不判家说不出（空家会拼成根上的 `/<rel>`）：家可能说不出的读者先问 [`under_home`]。
pub fn join_under(home: &str, rel: &str) -> String {
    let sep = if home.contains('\\') && !home.contains('/') {
        '\\'
    } else {
        '/'
    };
    let mut out = home.trim_end_matches(['/', '\\']).to_string();
    for seg in rel.split(['/', '\\']).filter(|s| !s.is_empty()) {
        out.push(sep);
        out.push_str(seg);
    }
    out
}

/// 家目录底下一段 `/` 写的相对路径（契约 crate 里那些 `.cc-monitor/…`）⇒ 完整路径，分隔符照家目录自己的写法（[`join_under`]）：
/// `Path::join` 不拆 `rel` 里的 `/`，Windows 上会拼成 `…\.cc-monitor/accounts`。
/// 家目录名不是 UTF-8 ⇒ 不转字符串，逐段 `join`（转一道会把那几个字节换成替换字符、拼出另一个目录）。
/// 不判家说不出：要判的经 [`under_home`]。
pub fn home_join(home: &Path, rel: &str) -> PathBuf {
    match home.to_str() {
        Some(h) => PathBuf::from(join_under(h, rel)),
        None => rel
            .split(['/', '\\'])
            .filter(|s| !s.is_empty())
            .fold(home.to_path_buf(), |p, seg| p.join(seg)),
    }
}

/// 🔴 **「家说不出」的唯一判法**：家没有（`None`）或是空串 ⇒ 照实拒（`bePaths.underHome.noHome`），
/// 不拿根目录兜底成 `/<rel>`、不碰盘；否则 `rel` 接在家底下（[`home_join`]）。
/// 后端写自家状态的句柄（`platform::fs::Own` 家那一根）· 账号库 · ccm（清单 · 钥匙文件）都问这里；各自那一句由调用方自己说。
pub fn under_home(home: Option<&Path>, rel: &str) -> Result<PathBuf, String> {
    match home.filter(|h| !h.as_os_str().is_empty()) {
        Some(h) => Ok(home_join(h, rel)),
        None => Err(copy_core::copy_text(
            "bePaths.underHome.noHome",
            &[("rel", rel)],
        )),
    }
}

/// 🔴 **打头的 `~` 展开（唯一一处）**：`~` · `~/…` · `~\…`（Windows）⇒ `home` 底下（[`home_join`]，分隔符照家目录）；
/// 别的形（`~别人/…` · 绝对 · 相对）或家目录说不出（判只在 [`under_home`]）⇒ 原样。给人看的那一形由调用方留着原样，这里只管读盘用的那一份。
/// 照家原样拼：家名不是 UTF-8 也不转字符串一道（转一道会把那几个字节换成替换字符、指到另一个目录）；要写成字的读者经 [`expand_tilde_text`]。
pub fn expand_tilde_from(p: &str, home: Option<&Path>) -> PathBuf {
    match p.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            match (under_home(home, rest), home) {
                // 裸 `~` 就是家本身（拼一道会剥掉尾上的分隔符：家是 `/` 会剥成空串）。
                (Ok(_), Some(h)) if rest.is_empty() => h.to_path_buf(),
                (Ok(full), _) => full,
                (Err(_), _) => PathBuf::from(p),
            }
        }
        _ => PathBuf::from(p),
    }
}

/// 🔴 **展开后要写成字的那一形（唯一一处判）**：同 [`expand_tilde_from`]；家名不是 UTF-8、展开后写不成字 ⇒ 照实拒
/// （`bePaths.expandTilde.notUtf8`，带用户写的那一串），不有损拼。argv · 环境变量的值 · 线上的路径都经这里。
pub fn expand_tilde_text(p: &str, home: Option<&Path>) -> Result<String, String> {
    expand_tilde_from(p, home)
        .into_os_string()
        .into_string()
        .map_err(|_| copy_core::copy_text("bePaths.expandTilde.notUtf8", &[("path", p)]))
}

/// 路径的显示形（`home` 那一截写成 `~`）：实现住 `copy_core::path`（后端与壳同一份），这里转出给后端各处调。
pub use copy_core::{home_short, home_short_bytes};

/// 同 [`expand_tilde_from`]，家目录取这台的（[`home_dir`]）。
pub fn expand_tilde(p: &str) -> PathBuf {
    expand_tilde_from(p, home_dir().as_deref())
}

/// **这台后端的家目录只在这里答** ——规矩（哪个环境变量算家、按平台的先后）是两侧的契约，
/// 住契约包 `relay_route_core::home_dir_on`（monitor 同调它）；都没有 ⇒ `None`（调用方明说）。判据 `shell_home_guard.rs::the_home_directory_is_read_in_one_place`。
pub fn home_dir() -> Option<PathBuf> {
    relay_route_core::home_dir()
}

/// 这台后端自己在盘上的入口 `<家>/.cc-monitor/bin/ccm[.exe]`（后端落点，本机远端同一处）。起会话那一行直接叫它：
/// 终端里交互 shell 的 `PATH` 上未必有 `ccm`（没装接入块的远端就没有）。家目录说不出 ⇒ `None`。
pub fn installed_ccm_entry() -> Option<String> {
    Some(
        ccm_entry_under(&home_dir()?, cfg!(windows))
            .to_string_lossy()
            .into_owned(),
    )
}

/// 家目录 `home` 底下那台后端的入口（后端落点 `relay_route_core::BACKEND_LANDING_REL`，逐段接在家目录上）；
/// `windows` ⇒ 那台把扩展名当身份，带 `.exe`。拼法只在这里（平台是入参：扩展名照它）。
pub fn ccm_entry_under(home: &Path, windows: bool) -> PathBuf {
    let mut p = home.to_path_buf();
    for seg in relay_route_core::BACKEND_LANDING_REL.split('/') {
        p.push(seg);
    }
    if windows {
        p.set_extension("exe");
    }
    p
}

/// 这台 `ccm` 所在的目录（[`installed_ccm_entry`] 的上一级）；家目录说不出 ⇒ `None`。
pub fn installed_ccm_dir() -> Option<String> {
    let entry = installed_ccm_entry()?;
    Path::new(&entry).parent().map(|d| d.display().to_string())
}

/// 这台后端的数据目录（`CCM_DATA_DIR` 优先，否则 `<家>/.cc-monitor`；规矩住 `relay_route_core::monitor_data_dir`）。
pub fn data_home() -> Option<PathBuf> {
    data_home_of(
        std::env::var(relay_route_core::DATA_DIR_ENV).ok(),
        home_dir(),
    )
}

/// 同上，环境由 `get` 答（启动入口 · 判据喂注入的环境）。
pub fn data_home_from(get: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    data_home_of(
        get(relay_route_core::DATA_DIR_ENV),
        home_dir_from(&|k| get(k).map(Into::into)),
    )
}

/// 交来的家底下的数据目录，不读覆盖变量（`CCM_DATA_DIR`）：对照「这个账号真家里的那一份」时用（沙箱拒起）。
pub fn data_home_in(home: PathBuf) -> Option<PathBuf> {
    data_home_of(None, Some(home))
}

/// **后端推数据目录只在这里**（判据 `shell_home_guard.rs::the_data_home_is_derived_in_one_place`）：覆盖变量的值 ＋ 家 ⇒ 数据目录。
fn data_home_of(env_val: Option<String>, home: Option<PathBuf>) -> Option<PathBuf> {
    relay_route_core::monitor_data_dir(env_val.as_deref(), home)
}

/// 同 [`home_dir`]，环境由 `get` 答（判据喂夹具、不改进程环境的那几个调用方用）。
pub fn home_dir_from(get: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    relay_route_core::home_dir_from(get)
}

/// 一段名字（不是路径）为什么不能在这台当名字用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    /// Windows 的保留设备名（`CON` · `NUL` · `COM1` …，不分大小写，带扩展名也算）。
    Reserved,
    /// 含这台不许的字符（Windows `< > : " / \ | ? *` 与控制字符；别处 `/` 与 NUL）。
    BadChar(char),
    /// 以点或空格结尾（Windows 会悄悄去掉）。
    Trailing,
}

/// 这一段名字在**这台**的文件系统上能不能用；不能 ⇒ 为什么。两套规则都在这里，按这台选一套。
pub fn name_problem(name: &std::ffi::OsStr) -> Option<NameProblem> {
    if cfg!(windows) {
        windows_name_problem(&name.to_string_lossy())
    } else {
        unix_name_problem(name.as_encoded_bytes())
    }
}

/// Windows 那一套。
pub fn windows_name_problem(name: &str) -> Option<NameProblem> {
    if let Some(c) = name
        .chars()
        .find(|c| (*c as u32) < 0x20 || r#"<>:"/\|?*"#.contains(*c))
    {
        return Some(NameProblem::BadChar(c));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some(NameProblem::Trailing);
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|d| matches!(d.as_bytes(), [b'1'..=b'9']))
    };
    (matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT"))
        .then_some(NameProblem::Reserved)
}

/// unix 那一套：只有 `/` 与 NUL 不行。
pub fn unix_name_problem(name: &[u8]) -> Option<NameProblem> {
    name.iter()
        .find(|b| **b == b'/' || **b == 0)
        .map(|b| NameProblem::BadChar(char::from(*b)))
}

/// 别处来的一段名字（另一台的原始字节）⇒ **这台**落得下的名字：照 [`name_problem`] 那两套改，不拒。
/// unix：字节原样（`/` 与 NUL 换 `_`）；Windows：先按 UTF-8 有损读，再过 [`windows_legal_name`]。
pub fn legal_name(name: &[u8]) -> std::ffi::OsString {
    let fixed = |b: &u8| if *b == b'/' || *b == 0 { b'_' } else { *b };
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        std::ffi::OsString::from_vec(name.iter().map(fixed).collect())
    }
    #[cfg(not(unix))]
    {
        let _ = fixed;
        windows_legal_name(&String::from_utf8_lossy(name)).into()
    }
}

/// Windows 那一套的改法（[`windows_name_problem`] 拒的那三样各改一下）：不认的字换 `_` · 去掉结尾的点与空格（剩空 ⇒ `_`）·
/// 保留设备名前加 `_`。
pub fn windows_legal_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match windows_name_problem(&c.to_string()) {
            Some(NameProblem::BadChar(_)) => '_',
            _ => c,
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    if out.is_empty() {
        out.push('_');
    }
    if windows_name_problem(&out) == Some(NameProblem::Reserved) {
        out.insert(0, '_');
    }
    out
}

#[cfg(test)]
#[path = "../../../tests/backend/platform/paths_tests.rs"]
mod paths_tests;
