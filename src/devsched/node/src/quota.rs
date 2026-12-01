//! 本账号在一条路径所在文件系统上的按用户配额：`quotactl_fd(Q_GETQUOTA, USRQUOTA, 本账号)`，不起进程。
//! 读不到（没开配额 · 内核太老 · 不支持）⇒ None；硬限为 0（不限）也当没有。

use std::os::fd::AsRawFd;
use std::path::Path;

/// 配额：硬限与已用（字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quota {
    pub hard: u64,
    pub used: u64,
}

impl Quota {
    /// 配额里还剩多少字节。
    pub fn room(&self) -> u64 {
        self.hard.saturating_sub(self.used)
    }
}

/// `QCMD(Q_GETQUOTA, USRQUOTA)`（`USRQUOTA` ＝ 0）。
const GETQUOTA_USR: u32 = 0x800007 << 8;
/// `dqb_bhardlimit` 的单位（`QIF_DQBLKSIZE`）。
const DQBLK: u64 = 1024;
/// `dqb_valid` 里「块限与已用都有效」那两位（`QIF_BLIMITS | QIF_SPACE`）。
const VALID_SPACE: u32 = 1 | 2;

/// 那条路径所在文件系统上本账号的块配额。
pub fn user_quota(p: &Path) -> Option<Quota> {
    let f = std::fs::File::open(p).ok()?;
    let mut q: libc::dqblk = unsafe { std::mem::zeroed() };
    // SAFETY: quotactl_fd 只写我们给的那份 dqblk
    let r = unsafe {
        libc::syscall(
            libc::SYS_quotactl_fd,
            f.as_raw_fd(),
            GETQUOTA_USR,
            libc::getuid(),
            &mut q as *mut libc::dqblk,
        )
    };
    if r != 0 || q.dqb_valid & VALID_SPACE != VALID_SPACE || q.dqb_bhardlimit == 0 {
        return None;
    }
    Some(Quota {
        hard: q.dqb_bhardlimit * DQBLK,
        used: q.dqb_curspace,
    })
}

/// 盘剩（statvfs 给非特权用户的）与配额剩取小；没配额 ⇒ 盘剩。
pub fn free_within(statvfs_free: Option<u64>, q: Option<Quota>) -> Option<u64> {
    match (statvfs_free, q) {
        (Some(f), Some(q)) => Some(f.min(q.room())),
        (f, _) => f,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_is_the_smaller_of_disk_and_quota_room() {
        let q = Quota {
            hard: 100,
            used: 70,
        };
        assert_eq!(q.room(), 30);
        assert_eq!(free_within(Some(500), Some(q)), Some(30));
        assert_eq!(free_within(Some(10), Some(q)), Some(10));
        assert_eq!(free_within(Some(500), None), Some(500));
        assert_eq!(free_within(None, Some(q)), None, "盘剩量不到 ⇒ 量不到");
        let over = Quota { hard: 10, used: 20 };
        assert_eq!(over.room(), 0);
    }

    #[test]
    fn unreadable_quota_is_none() {
        assert_eq!(user_quota(Path::new("/nonexistent/x")), None);
    }
}
