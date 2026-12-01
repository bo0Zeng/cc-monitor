//! X 显示号的占号规矩（与测试设施 `tests/scripts/xvfb-free.sh` 同一套）：挑号在 `/tmp/.X11-claim.lock` 的 flock 里做，
//! 号被占 ＝ `/tmp/.X<n>-lock` 在、里面写的进程还活着，或 `/tmp/.X11-unix/X<n>` 在、却没有锁文件。
//! 挑好号的那一方攥着占号锁，直到它起的 X 服务把套接字建出来（[`socket_of`]）才放：别的挑号的一方就不会挑到同一个。
//!
//! X 只在 Unix 上有：路径与占号都在 Unix 那一道门里；别的平台 [`claim`] 回 `Unsupported`、一个号都不空。

use std::path::PathBuf;

/// 攥着的占号锁：落地即放（锁本身是 `platform_core::dir` 那一把 flock：开那份文件、独占地拿）。
pub struct Claim {
    _held: platform_core::dir::DirLock,
}

#[cfg(unix)]
mod x11 {
    use super::Claim;
    use std::path::PathBuf;

    /// 占号锁那份文件（与 `xvfb-free.sh` 的 `exec 9> /tmp/.X11-claim.lock` 同一份）。
    pub const CLAIM_LOCK: &str = "/tmp/.X11-claim.lock";

    pub fn socket_of(n: u32) -> PathBuf {
        PathBuf::from(format!("/tmp/.X11-unix/X{n}"))
    }

    pub fn socket_dir() -> PathBuf {
        PathBuf::from("/tmp/.X11-unix")
    }

    pub fn lock_of(n: u32) -> PathBuf {
        PathBuf::from(format!("/tmp/.X{n}-lock"))
    }

    pub fn claim() -> std::io::Result<Claim> {
        // 没有那份文件就建一份空的（同 `exec 9>`）：只为拿锁，一个字节不写。
        #[expect(
            clippy::disallowed_methods,
            reason = "X 的占号锁：与 xvfb-free.sh 同一份 /tmp/.X11-claim.lock，没有就建空的，一个字节不写；不是用户数据"
        )]
        let made = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(CLAIM_LOCK);
        drop(made?);
        let held = platform_core::dir::hold(std::path::Path::new(CLAIM_LOCK)).map_err(|e| e.err)?;
        Ok(Claim { _held: held })
    }
}

#[cfg(not(unix))]
mod x11 {
    use super::Claim;
    use std::path::PathBuf;

    pub const CLAIM_LOCK: &str = "";

    pub fn socket_of(_n: u32) -> PathBuf {
        PathBuf::new()
    }

    pub fn socket_dir() -> PathBuf {
        PathBuf::new()
    }

    pub fn lock_of(_n: u32) -> PathBuf {
        PathBuf::new()
    }

    pub fn claim() -> std::io::Result<Claim> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

pub use x11::CLAIM_LOCK;

/// 那个号的 X 套接字（X 服务起好了就在）。
pub fn socket_of(n: u32) -> PathBuf {
    x11::socket_of(n)
}

/// X 套接字所在的目录（等套接字出来时盯它）。
pub fn socket_dir() -> PathBuf {
    x11::socket_dir()
}

/// 拿占号锁（阻塞到拿到：别的一方挑号 · 等套接字出来那一小段）。
pub fn claim() -> std::io::Result<Claim> {
    x11::claim()
}

/// 这个号此刻空着没有（照 `xvfb-free.sh` 的认法；要在 [`claim`] 拿着的时候问）。
pub fn free(n: u32) -> bool {
    if !cfg!(unix) {
        return false;
    }
    let lock = x11::lock_of(n);
    let cap = cap_core::Cap {
        bytes: 64,
        over: cap_core::Over::Reject,
    };
    match crate::fs::Ro::read_string_capped(&lock, cap) {
        Ok(held) => match held.trim().parse::<u32>() {
            Ok(pid) if crate::proc::pid_alive(pid) => false,
            // 写着的进程没了：陈旧的锁，X 服务起来时自己清掉。
            _ => true,
        },
        Err(_) => crate::fs::Ro::symlink_metadata(socket_of(n)).is_err(),
    }
}

/// 从 `from` 起往上挑第一个空号（到 `to` 为止，含）；没有 ⇒ `None`。要在 [`claim`] 拿着的时候问。
pub fn first_free(from: u32, to: u32) -> Option<u32> {
    (from..=to).find(|n| free(*n))
}
