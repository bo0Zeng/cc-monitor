//! **cc-monitor 那份主机钥匙库**（`<家>/.cc-monitor/known_hosts`，OpenSSH 的格式）：拨号核心按它认每台的钥匙
//! （读 · 记 · 忘的规矩在 `ssh_dial::known_hosts`，这里只有文件、锁与落盘）；开终端那一行经 [`super::ssh_config`] 交给 `ssh`，
//! 目标与每台跳板认同一份、不再问一遍，也不往用户自己的 `~/.ssh/known_hosts` 写。

use std::path::PathBuf;

/// 这份文件在哪（家目录说不出 ⇒ `None`）。
pub(crate) fn path() -> Option<PathBuf> {
    let mut p = crate::platform::paths::home_dir()?;
    for seg in relay_route_core::KNOWN_HOSTS_REL.split('/') {
        p.push(seg);
    }
    Some(p)
}

/// 改这份库的那只手：写句柄（家目录那一根）只装在这里面，对外只有 [`Writer::rewrite`]。
///
/// 记钥匙那一刻（拨号核心鉴权过了，经 [`KnownHostsFile`] 进来）在哪条拨号路上都可能发生（开链路 · 远端问话 · 探针 · 传输），
/// 那些路大多只读 ⇒ 不顺着它们递写句柄（递了就把写能力交给了只读的那几条），而是启动入口装一次（[`install`]），
/// 拨号那一层只取得到这只只会改这份库的手（[`installed`]）。
#[derive(Clone)]
pub struct Writer(crate::platform::fs::Own);

static INSTALLED: std::sync::OnceLock<Writer> = std::sync::OnceLock::new();

/// 进程入口（`stream/entry.rs`）装一次：此后记 · 忘都经这份句柄。再装 ⇒ 不动（第一份为准）。
pub fn install(own: &crate::platform::fs::Own) {
    INSTALLED.get_or_init(|| Writer(own.clone()));
}

/// 指着某个家的那一只：只收本端写句柄（`host-keys-forget` 递来的那一只，只由能力 `needs::End` 交出 ⇒ 别台转来的连接上拿不到）；不装。
pub fn writer_at(end: &crate::wire::spec::EndOwn) -> Writer {
    Writer(end.own().clone())
}

/// 装了的那一只（没装 ⇒ `None`：一次性子命令 · 判据，照读、不记）。
pub(crate) fn installed() -> Option<Writer> {
    INSTALLED.get().cloned()
}

impl Writer {
    /// 在那个目录的跨进程锁里现读 → `edit` → 有变化就写（两个后端同时记钥匙时，后写的不盖掉先写的那一台）。**本模块唯一的写口**。
    pub fn rewrite(
        &self,
        edit: &mut dyn FnMut(&str) -> Option<String>,
    ) -> Result<(), crate::common::said::Said> {
        let own = &self.0;
        let file = own.at_home(KNOWN_HOSTS.rel)?;
        let dir = own.home_dir()?;
        own.ensure_dir(&dir).map_err(|e| e.to_string())?;
        let held = own.lock(&dir)?;
        let existing = read_at(file.as_path())?;
        let Some(body) = edit(&existing) else {
            return Ok(());
        };
        own.write(&file, &held, body.as_bytes())
    }
}

/// 读那份文件（没有 ⇒ 空串）。读不出来的那份不当空的（当空的写回会把别的几台记下的钥匙一起抹掉）。
pub fn read_at(file: &std::path::Path) -> Result<String, crate::common::said::Said> {
    use crate::common::own_state::Read;
    match KNOWN_HOSTS.read_with(file, utf8) {
        Read::Absent => Ok(String::new()),
        Read::Present(s) => Ok(s),
        Read::Unreadable(why) => Err(why),
    }
}

fn utf8(b: Vec<u8>) -> Result<String, crate::common::said::Said> {
    String::from_utf8(b).map_err(|e| e.to_string().into())
}

/// 拨号核心的那份库（[`ssh_dial::env::HostKeys`]）：哪个进程都读那份文件；写只经启动时装的那只手（[`installed`]），
/// 没装（一次性子命令 · 判据）⇒ 照读、不记。
pub(crate) struct KnownHostsFile;

impl ssh_dial::env::HostKeys for KnownHostsFile {
    fn read(&self) -> Result<String, ssh_dial::Said> {
        match path() {
            Some(p) => read_at(&p),
            None => Ok(String::new()),
        }
    }

    fn rewrite(&self, edit: &mut dyn FnMut(&str) -> Option<String>) -> Result<(), ssh_dial::Said> {
        match installed() {
            Some(w) => w.rewrite(edit),
            None => Ok(()),
        }
    }
}

/// 开终端那一行 `ssh -F` 用的那份配置（[`relay_route_core::SSH_CONFIG_REL`]）的路径，经装了的那只手写好（[`Writer::terminal_config`]）。
/// 没装写句柄 / 写不成 ⇒ `None`（终端那一行照 ssh 自己的默认；写不成记一行日志）。
pub fn terminal_config() -> Option<PathBuf> {
    match installed()?.terminal_config() {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!(
                "ssh_config：{} 没写成：{}",
                relay_route_core::SSH_CONFIG_REL,
                e.logged()
            );
            None
        }
    }
}

impl Writer {
    /// 那份配置内容不对就在锁里写成对的（内容没变不写盘），回它的路径。
    pub fn terminal_config(&self) -> Result<PathBuf, crate::common::said::Said> {
        let own = &self.0;
        let known = own.at_home(KNOWN_HOSTS.rel)?;
        let file = own.at_home(SSH_CONFIG.rel)?;
        let body = config_text(
            path_bytes(known.as_path())?,
            USER_CONFIG,
            &crate::platform::ssh_client::system_config(),
        );
        let dir = own.home_dir()?;
        own.ensure_dir(&dir).map_err(|e| e.to_string())?;
        let held = own.lock(&dir)?;
        let now = match SSH_CONFIG.read_with(file.as_path(), Ok) {
            crate::common::own_state::Read::Present(s) => Some(s),
            _ => None,
        };
        if now.as_ref() != Some(&body) {
            own.write(&file, &held, &body)?;
        }
        Ok(file.as_path().to_path_buf())
    }
}

/// 钥匙库路径写进那份配置的字节：unix 上就是路径本身的字节（家名不是 UTF-8 也照原样）；
/// 别的平台路径不是合法 Unicode ⇒ 写不出 ssh 认得的那串，照实拒（不写一份指着不存在文件的配置）。
fn path_bytes(p: &std::path::Path) -> Result<&[u8], crate::common::said::Said> {
    #[cfg(unix)]
    {
        Ok(std::os::unix::ffi::OsStrExt::as_bytes(p.as_os_str()))
    }
    #[cfg(not(unix))]
    {
        p.to_str().map(str::as_bytes).ok_or_else(|| {
            crate::common::said::Said::new(
                "refused",
                copy_core::copy_text("beAssets.door.homeNotUtf8", &[]),
            )
        })
    }
}

/// 用户自己那份 ssh 配置（ssh 自己按它的家展开 `~`）。
const USER_CONFIG: &str = "~/.ssh/config";

/// 那份配置的全文：主机钥匙认这一份（在前 ⇒ ssh 取先读到的值，这一格算数），之后照读用户与系统的 ssh 配置（同 ssh 自己的先后）。
/// 钥匙库路径照字节交（ssh 读配置按字节切词）：家名不是 UTF-8 也照原字节写，不有损。
pub(crate) fn config_text(known_hosts: &[u8], user: &str, system: &str) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(known_hosts.len());
    for &b in known_hosts {
        if b == b'%' {
            escaped.push(b'%');
        }
        escaped.push(b);
    }
    let mut out = b"UserKnownHostsFile ".to_vec();
    out.extend(config_word(&escaped));
    out.extend_from_slice(b"\nInclude ");
    out.extend(config_word(user.as_bytes()));
    out.extend_from_slice(b"\nInclude ");
    out.extend(config_word(system.as_bytes()));
    out.push(b'\n');
    out
}

/// ssh 配置里的一个值：含 ASCII 空白就加双引号（ssh 读配置按字节切词）。
fn config_word(v: &[u8]) -> Vec<u8> {
    if v.iter().any(u8::is_ascii_whitespace) {
        [b"\"", v, b"\""].concat()
    } else {
        v.to_vec()
    }
}

/// 主机钥匙库：状态、OpenSSH 的格式（读不懂不覆盖）。照声明表取。
pub const KNOWN_HOSTS: crate::common::own_state::Doc<String> =
    crate::common::own_state::Doc::of(&relay_route_core::KNOWN_HOSTS_FILE);

/// 开终端那一行用的配置：缓存、`ssh -F` 的格式（照钥匙库的路径照字节现写、照字节比对；超了读上限 ⇒ 当没有、重写）。照声明表取。
const SSH_CONFIG: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SSH_CONFIG_FILE);

#[cfg(test)]
#[path = "../../../tests/backend/dial_known_hosts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/dial_known_hosts_disk_tests.rs"]
mod disk_tests;
