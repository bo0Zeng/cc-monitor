//! 按 pid 停一个进程，不靠 pidfd（内核早于 5.3 没有）：拿把手那一刻记下它的启动时刻（`/proc/<pid>/stat` 第 22 栏），
//! 每次发信号 · 看退没退之前复核——对不上 ＝ 它已经不在、pid 换了人，一个信号都不打；僵尸（第 3 栏 `Z`）算已经退了。
//! 复核与 kill 之间那一瞬被复用的窗口，没有 pidfd 就没有把手堵得上。常驻后端（pidfd 那一形之外的退路）与编译节点共用这一份。
//! Linux 之外一律当不在。

/// 看它退没退的间隔（毫秒）：没有内核事件可等，隔这么久读一回 `/proc/<pid>/stat`。读一份小文件花销可以不计；
/// 等的是一次性子命令的宽限期，20 毫秒就看得见它退了。
pub const POLL_MS: u32 = 20;

/// 一个要被停的进程的把手：pid 与拿把手那一刻读到的启动时刻。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByPid {
    pub pid: u32,
    start: u64,
}

/// 启动时刻（`/proc/<pid>/stat` 第 22 栏，切法照 [`crate::probe::parse_stat`]）；读不到 · 是僵尸 ⇒ None（当它已经退了）。
fn start_time(pid: u32) -> Option<u64> {
    crate::probe::stat(pid)
        .filter(|s| !s.zombie())
        .map(|s| s.start)
}

impl ByPid {
    /// 拿把手；进程不在（或已是僵尸）⇒ None。
    pub fn open(pid: u32) -> Option<ByPid> {
        start_time(pid).map(|start| ByPid { pid, start })
    }

    /// 照给定的启动时刻拿把手（判据拿它造一个「pid 换了人」的把手）。
    #[cfg(test)]
    fn at(pid: u32, start: u64) -> ByPid {
        ByPid { pid, start }
    }

    /// 还是拿把手时的那一个进程、还没退：启动时刻读得到且相同。
    pub fn same(&self) -> bool {
        start_time(self.pid) == Some(self.start)
    }

    /// 发一个信号：先复核，不是那一个了 ⇒ 不打、当发到了（它本来就不在了）；发的时候它刚退（`ESRCH`）也当发到了。
    #[cfg(unix)]
    pub fn signal(&self, sig: i32) -> std::io::Result<()> {
        if !self.same() {
            return Ok(());
        }
        // SAFETY：kill(2)，pid 刚复核过是拿把手时的那一个进程
        if unsafe { libc::kill(self.pid as libc::pid_t, sig) } == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        Err(e)
    }

    /// 至多等 `ms` 毫秒看它退没退：每 [`POLL_MS`] 复核一次，期限到了最后再看一次。
    pub fn gone_within(&self, ms: u32) -> bool {
        let mut waited = 0u32;
        loop {
            if !self.same() {
                return true;
            }
            if waited >= ms {
                return false;
            }
            let step = POLL_MS.min(ms - waited);
            std::thread::sleep(std::time::Duration::from_millis(u64::from(step)));
            waited += step;
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// 起一个脱离出去的真进程（起它的那一层先退，退了由 init 收尸），回它的 pid。
    /// `ignore_term`：它不理 SIGTERM（忽略的处置在 fork 之前就设好，跨 fork · exec 保留 ⇒ 拿到 pid 那一刻已经在忽略）。
    fn detached_sleeper(ignore_term: bool) -> u32 {
        let script = if ignore_term {
            "trap '' TERM; sleep 30 >/dev/null 2>&1 </dev/null & echo $!"
        } else {
            "sleep 30 >/dev/null 2>&1 </dev/null & echo $!"
        };
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .output()
            .expect("起 sh");
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .expect("sh 回的 pid")
    }

    fn still_there(pid: u32) -> bool {
        start_time(pid).is_some()
    }

    /// 判据收场：没停掉的别留在机器上。
    fn reap(pid: u32) {
        // SAFETY：kill(2)，pid 是本判据刚起的那一个
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGKILL);
        }
    }

    /// 请它收尾，期限内报退了。
    #[test]
    fn a_polite_stop_is_seen_through() {
        let pid = detached_sleeper(false);
        let t = ByPid::open(pid).expect("进程在");
        t.signal(libc::SIGTERM).expect("SIGTERM 发得出去");
        let gone = t.gone_within(5_000);
        reap(pid);
        assert!(gone, "请它收尾之后 5 秒内该看到它退了");
    }

    /// 不理 SIGTERM 的 ⇒ 期限到报还在；强杀之后报退了。
    #[test]
    fn a_stubborn_one_is_killed() {
        let pid = detached_sleeper(true);
        let t = ByPid::open(pid).unwrap();
        t.signal(libc::SIGTERM).unwrap();
        let after_term = t.gone_within(300);
        t.signal(libc::SIGKILL).expect("SIGKILL 发得出去");
        let after_kill = t.gone_within(5_000);
        reap(pid);
        assert!(!after_term, "不理 SIGTERM 的，期限到该报还在");
        assert!(after_kill, "强杀之后该报退了");
    }

    /// 拿把手之后启动时刻对不上（pid 换了人）⇒ 当不在：不发信号，那个进程还活着。
    #[test]
    fn a_reused_pid_is_never_signalled() {
        let pid = detached_sleeper(false);
        let start = start_time(pid).expect("读得到启动时刻");
        let t = ByPid::at(pid, start + 1);
        let gone = t.gone_within(0);
        t.signal(libc::SIGKILL).unwrap();
        let alive = still_there(pid);
        reap(pid);
        assert!(gone, "启动时刻对不上 ⇒ 当它已经不在");
        assert!(alive, "pid 换了人 ⇒ 一个信号都不许打到它");
    }

    /// 已经不在的 pid ⇒ 没有把手。
    #[test]
    fn a_gone_pid_has_no_handle() {
        let pid = detached_sleeper(false);
        reap(pid);
        // 等 init 收尸：/proc 那一项没了（或成了僵尸）才算不在（兜底期限内）
        for _ in guard_core::wall::rounds() {
            if !still_there(pid) {
                break;
            }
        }
        assert!(ByPid::open(pid).is_none());
    }

    /// 僵尸（退了还没被收尸）算已经退了：自己的子进程退了先不收，看它。
    #[test]
    fn a_zombie_counts_as_gone() {
        let mut c = std::process::Command::new("sh")
            .args(["-c", "sleep 30"])
            .spawn()
            .unwrap();
        let t = ByPid::open(c.id()).expect("进程在");
        t.signal(libc::SIGKILL).unwrap();
        let gone = t.gone_within(5_000);
        assert!(gone, "退了没收尸 ⇒ 当已经退了");
        let _ = c.wait();
    }
}
