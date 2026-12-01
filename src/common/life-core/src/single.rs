//! 只一个：文件锁（std 的 `File::try_lock` · `lock_shared`，Linux 是 flock、Windows 是 LockFileEx）。
//! 锁随持有的值或进程没了就放。锁什么文件由接的一方定；Linux 上也锁得了目录本身，Windows 上锁不了目录
//! （`LockFileEx` 不收目录句柄，普通打开目录先就被拒）⇒ 两个口都回错，不回「别人拿着」。

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// 拿着的一把锁；丢掉（或进程没了）就放。
#[derive(Debug)]
pub struct Held {
    _file: File,
}

fn open(p: &Path) -> io::Result<File> {
    if p.is_dir() {
        return File::open(p);
    }
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(p)
}

/// 试拿独占锁，不等：拿到 ⇒ Some；别人拿着（独占或共享）⇒ None；打不开 ⇒ 错。文件不在就建。
pub fn exclusive(p: &Path) -> io::Result<Option<Held>> {
    let f = open(p)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(Held { _file: f })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// 拿共享锁，等到拿到为止（别人独占着就等它放）。
pub fn shared(p: &Path) -> io::Result<Held> {
    let f = open(p)?;
    f.lock_shared()?;
    Ok(Held { _file: f })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("life-core-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 放了以后锁不一定当场空：同一进程里别的判据此刻 fork 出的子进程在 exec 之前攥着同一份打开的文件（锁跟着它走），
    /// exec 时才关。等那份真放开（有界），不看一次就判。
    fn wait_free(p: &Path) -> Held {
        let t0 = std::time::Instant::now();
        loop {
            if let Some(h) = exclusive(p).unwrap() {
                return h;
            }
            assert!(
                t0.elapsed() < guard_core::wall::CEILING,
                "锁放了，过了兜底期限还拿不到"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn one_exclusive_at_a_time_and_shared_blocks_exclusive() {
        let d = dir("lock");
        let p = d.join("x.lock");
        let a = wait_free(&p);
        assert!(exclusive(&p).unwrap().is_none(), "不许两个");
        drop(a);
        let s1 = shared(&p).unwrap();
        let s2 = shared(&p).unwrap();
        assert!(exclusive(&p).unwrap().is_none(), "有人共享着，独占拿不到");
        drop((s1, s2));
        drop(wait_free(&p));
        dir_lock(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Linux：目录本身也锁得了。
    #[cfg(unix)]
    fn dir_lock(d: &Path) {
        let s = shared(d).unwrap();
        assert!(exclusive(d).unwrap().is_none());
        drop(s);
        drop(wait_free(d));
    }

    /// Windows：目录锁不了 ⇒ 两个口都回错（不是「别人拿着」的 None，也不是拿到了）。
    #[cfg(windows)]
    fn dir_lock(d: &Path) {
        assert!(shared(d).is_err(), "Windows 上目录锁不了，该回错");
        assert!(exclusive(d).is_err(), "Windows 上目录锁不了，该回错");
    }

    #[test]
    fn unopenable_is_error() {
        assert!(exclusive(Path::new("/nonexistent-dir-lc/x.lock")).is_err());
    }
}
