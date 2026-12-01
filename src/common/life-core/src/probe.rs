//! 此刻这台的数：触发的样本与各处报的资源事实共用这一份，只读 `/proc` 与 `statvfs`，不起进程。Linux 之外一律量不到（None）。

use std::path::Path;

/// 压力文件（`/proc/pressure/<资源>`）some 那一行的某一格，`key` 如 `"avg10"` · `"avg60"`。
pub fn psi_some(text: &str, key: &str) -> Option<f64> {
    let l = text.lines().find(|l| l.starts_with("some "))?;
    l.split_whitespace()
        .find_map(|f| f.strip_prefix(key)?.strip_prefix('='))?
        .parse()
        .ok()
}

/// 读一份压力文件的 some 那一格（内存压力取 avg10，io 压力取 avg60）。
pub fn psi(file: &str, key: &str) -> Option<f64> {
    psi_some(&std::fs::read_to_string(file).ok()?, key)
}

/// `/proc/meminfo` 的 `MemAvailable`（字节）。
pub fn parse_meminfo_available(s: &str) -> Option<u64> {
    let v = s.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let kb: u64 = v.trim().trim_end_matches("kB").trim().parse().ok()?;
    Some(kb * 1024)
}

/// 可用内存（字节）。
pub fn mem_available() -> Option<u64> {
    parse_meminfo_available(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// 内存总量（MiB）：`MemTotal` 与本进程所在 cgroup 的 `memory.max` 取小（`max` 或读不到 ⇒ 只看 MemTotal）。
pub fn mem_total_mib(meminfo: &str, cgroup_max: Option<&str>) -> Option<u64> {
    let kb: u64 = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    let total = kb / 1024;
    let cap = cgroup_max
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|b| b / (1024 * 1024));
    Some(cap.map_or(total, |c| c.min(total)))
}

/// `/proc/self/cgroup` 里 v2 那一行（`0::<路径>`）的路径。
pub fn cgroup_dir(proc_cgroup: &str) -> Option<String> {
    proc_cgroup
        .lines()
        .find_map(|l| l.strip_prefix("0::"))
        .map(|p| p.trim().to_string())
}

/// 这一刻本进程的两样总量：可用核数（亲和集合与 cgroup 的 CPU 配额都算进去）· 内存总量（MiB）。
pub fn totals() -> (Option<u64>, Option<u64>) {
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .ok();
    let cg_max = std::fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|s| cgroup_dir(&s))
        .and_then(|d| {
            let p = format!("/sys/fs/cgroup{}/memory.max", d.trim_end_matches('/'));
            std::fs::read_to_string(p).ok()
        });
    let mem = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|m| mem_total_mib(&m, cg_max.as_deref()));
    (cpus, mem)
}

/// 那条路径所在盘上非特权用户还能用的字节数。
#[cfg(unix)]
pub fn free_bytes(p: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs 只写我们给的那份结构
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

#[cfg(not(unix))]
pub fn free_bytes(_p: &Path) -> Option<u64> {
    None
}

/// 此刻的 RLIMIT_NPROC 软限；无限 ⇒ u64::MAX；读不到 ⇒ None。
#[cfg(unix)]
pub fn rlimit_nproc() -> Option<u64> {
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit 只写我们给的那份结构
    if unsafe { libc::getrlimit(libc::RLIMIT_NPROC, &mut rl) } != 0 {
        return None;
    }
    Some(if rl.rlim_cur == libc::RLIM_INFINITY {
        u64::MAX
    } else {
        rl.rlim_cur as u64
    })
}

#[cfg(not(unix))]
pub fn rlimit_nproc() -> Option<u64> {
    None
}

/// `/proc/<pid>/stat` 一行里要的几格（后端 · 壳 · 编译节点 · 按 pid 停都照这一份切）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stat {
    /// 状态（第 3 栏：`R` `S` `Z` …）。
    pub state: char,
    /// 父进程号（第 4 栏）。
    pub ppid: u32,
    /// 程序名（第 2 栏，去掉括号）。
    pub name: String,
    /// 进程组（第 5 栏）。
    pub pgrp: i64,
    /// 会话（第 6 栏：会话首领的进程号）。
    pub session: i64,
    /// 控制终端（第 7 栏；0 ＝ 没有）。
    pub tty_nr: i64,
    /// 控制终端此刻的前台进程组（第 8 栏；没有控制终端 ⇒ -1）。
    pub tpgid: i64,
    /// 线程数（第 20 栏）。
    pub threads: u64,
    /// 起始时刻，开机后的时钟滴答（第 22 栏）。
    pub start: u64,
}

impl Stat {
    /// 退了还没被收尸（僵尸）。
    pub fn zombie(&self) -> bool {
        self.state == 'Z'
    }
}

/// 切 `/proc/<pid>/stat` 一行。名字夹在第一个左括号与**最后一个**右括号之间（名字里可以有括号与空格），
/// 其余各栏从最后一个右括号之后数：第一格是第 3 栏 `state`。缺栏 · 不是数 ⇒ `None`。
pub fn parse_stat(line: &str) -> Option<Stat> {
    /// 右括号之后第 0 格是第 3 栏。
    const fn after_comm(field: usize) -> usize {
        field - 3
    }
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    if close <= open {
        return None;
    }
    let name = line.get(open + 1..close)?.to_string();
    let rest: Vec<&str> = line.get(close + 1..)?.split_whitespace().collect();
    let mut state = rest.get(after_comm(3))?.chars();
    Some(Stat {
        state: state.next().filter(|_| state.next().is_none())?,
        ppid: rest.get(after_comm(4))?.parse().ok()?,
        name,
        pgrp: rest.get(after_comm(5))?.parse().ok()?,
        session: rest.get(after_comm(6))?.parse().ok()?,
        tty_nr: rest.get(after_comm(7))?.parse().ok()?,
        tpgid: rest.get(after_comm(8))?.parse().ok()?,
        threads: rest.get(after_comm(20))?.parse().ok()?,
        start: rest.get(after_comm(22))?.parse().ok()?,
    })
}

/// 读一个进程的 `/proc/<pid>/stat` 切好；读不到 · 切不开 ⇒ None。
pub fn stat(pid: u32) -> Option<Stat> {
    parse_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// 账号此刻的线程数：`/proc` 下属本账号的各进程线程数之和（RLIMIT_NPROC 管的就是它）；一个都读不到 ⇒ None。
#[cfg(target_os = "linux")]
pub fn account_threads() -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid 不会失败
    let uid = unsafe { libc::getuid() };
    let mut total = 0u64;
    let mut seen = false;
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if !std::fs::metadata(e.path()).is_ok_and(|m| m.uid() == uid) {
            continue;
        }
        if let Some(s) = stat(pid) {
            seen = true;
            total += s.threads.max(1);
        }
    }
    seen.then_some(total)
}

#[cfg(not(target_os = "linux"))]
pub fn account_threads() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsers() {
        assert_eq!(
            parse_meminfo_available("MemTotal: 10 kB\nMemAvailable:    2048 kB\n"),
            Some(2048 * 1024)
        );
        assert_eq!(parse_meminfo_available("MemTotal: 10 kB\n"), None);
        assert_eq!(
            psi_some(
                "some avg10=1.50 avg60=2.00 avg300=0 total=1\nfull avg10=9",
                "avg60"
            ),
            Some(2.0)
        );
        assert_eq!(
            mem_total_mib("MemTotal: 2097152 kB\n", Some("1073741824\n")),
            Some(1024)
        );
        assert_eq!(
            mem_total_mib("MemTotal: 2097152 kB\n", Some("max")),
            Some(2048)
        );
        assert_eq!(
            cgroup_dir("1:x:/a\n0::/user.slice/x\n").as_deref(),
            Some("/user.slice/x")
        );
        let s = parse_stat(
            "4242 (my (odd) proc) Z 17 4240 4239 34816 4241 4194560 1 0 0 0 0 0 0 0 20 0 7 0 98765 1 1",
        )
        .unwrap();
        assert_eq!((s.state, s.threads, s.start, s.ppid), ('Z', 7, 98765, 17));
        assert!(s.zombie());
        assert!(
            parse_stat("1 (x) SS 1 1 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 5 0").is_none(),
            "state 只一个字"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn measures_this_account() {
        // 测试进程自己至少两条线程（主线程 ＋ 跑这条测试的）
        assert!(account_threads().is_some_and(|n| n >= 2));
        assert!(rlimit_nproc().is_some());
        assert!(mem_available().is_some_and(|m| m > 0));
        assert!(free_bytes(Path::new("/")).is_some());
    }
}
