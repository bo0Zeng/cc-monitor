//! 资源事实（按帧报）：只读 `/proc` 与 `statvfs`，不起进程。io 压力取 `/proc/pressure/io` 的 some avg60：
//! some 看得出有人在等盘（full 会被吃 CPU 的活冲低），avg60 不随十几秒的突发写来回停作业。
//! 根所在文件系统有按用户配额、读得到 ⇒ 盘剩与配额剩取小（门槛与停线因此跟着看配额）。
//! 节点不探能力：那台有哪些能力由调度端照项目的环境声明，交一趟环境作业探（节点不认任何具体工具）。

use std::path::Path;

use life_core::probe;

use crate::root::Root;

/// 这一刻的资源事实。量不到的那一格是 None（调度端当最紧看）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Facts {
    /// 可用内存（字节，`MemAvailable`）。
    pub mem_available: Option<u64>,
    /// 内存压力（`/proc/pressure/memory` 的 some avg10，百分比）。
    pub mem_pressure: Option<f64>,
    /// 根目录所在盘剩余（字节，非特权用户可用的；有按用户配额、读得到 ⇒ 与配额剩取小）。
    pub disk_free: Option<u64>,
    /// 根所在文件系统上本账号配额剩多少（字节）；没配额 · 读不到 ⇒ None。
    pub disk_quota: Option<u64>,
    /// `/tmp` 剩余（字节）。
    pub tmp_free: Option<u64>,
    /// 账号此刻的线程数。
    pub account_threads: Option<u64>,
    /// RLIMIT_NPROC（无限 ⇒ u64::MAX）。
    pub nproc_limit: Option<u64>,
    /// io 压力（`/proc/pressure/io` 的 some avg60，百分比）。
    pub io_pressure: Option<f64>,
    /// 可用核数（读法在收场核心 `probe::totals` 一处，本机那一支同一份）。
    pub cpus: Option<u64>,
    /// 内存总量，MiB。
    pub mem_total: Option<u64>,
}

/// 核数从哪来（照实报、不归因）：整台在线核数 · 亲和集合 · 节点所在的 cgroup 与它往上各级的限额与用量。
pub fn cpu_origin() -> (
    Option<u64>,
    Option<String>,
    Option<String>,
    Vec<devsched_wire::CgLevel>,
) {
    // SAFETY: sysconf 只读
    let online = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    let cg = std::fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|s| probe::cgroup_dir(&s));
    let levels = cg
        .as_deref()
        .map(|p| cg_levels(Path::new("/sys/fs/cgroup"), p))
        .unwrap_or_default();
    (
        (online > 0).then_some(online as u64),
        affinity(),
        cg,
        levels,
    )
}

/// 本进程的 CPU 亲和集合写成 `0-63,96`；读不到 ⇒ None。
fn affinity() -> Option<String> {
    // SAFETY: sched_getaffinity 只写我们给的那份集合
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    if unsafe { libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &mut set) } != 0
    {
        return None;
    }
    let cpus: Vec<usize> = (0..libc::CPU_SETSIZE as usize)
        .filter(|i| unsafe { libc::CPU_ISSET(*i, &set) })
        .collect();
    Some(ranges(&cpus))
}

/// 升序的号写成区间：`[0,1,2,5,7,8]` ⇒ `0-2,5,7-8`。
fn ranges(v: &[usize]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        out.push(if i == j {
            v[i].to_string()
        } else {
            format!("{}-{}", v[i], v[j])
        });
        i = j + 1;
    }
    out.join(",")
}

/// 从 `path` 那一级往上到根，各级的 `cpu.max` · `memory.high` · `memory.max` · `memory.current`（`sys` 是 cgroup 挂载点）。
fn cg_levels(sys: &Path, path: &str) -> Vec<devsched_wire::CgLevel> {
    let read = |dir: &Path, f: &str| {
        std::fs::read_to_string(dir.join(f))
            .ok()
            .map(|s| s.trim().to_string())
    };
    let mut v = Vec::new();
    let mut p = Path::new(path);
    loop {
        let dir = sys.join(p.strip_prefix("/").unwrap_or(p));
        v.push(devsched_wire::CgLevel {
            path: p.display().to_string(),
            cpu_max: read(&dir, "cpu.max"),
            memory_high: read(&dir, "memory.high"),
            memory_max: read(&dir, "memory.max"),
            memory_current: read(&dir, "memory.current").and_then(|s| s.parse().ok()),
        });
        match p.parent() {
            Some(up) => p = up,
            None => break,
        }
    }
    v
}

pub fn measure(root: &Root) -> Facts {
    let (cpus, mem_total) = probe::totals();
    let quota = crate::quota::user_quota(root.base());
    Facts {
        disk_quota: quota.map(|q| q.room()),
        cpus,
        mem_total,
        mem_available: probe::mem_available(),
        mem_pressure: probe::psi("/proc/pressure/memory", "avg10"),
        disk_free: crate::quota::free_within(probe::free_bytes(root.base()), quota),
        tmp_free: probe::free_bytes(Path::new("/tmp")),
        account_threads: probe::account_threads(),
        nproc_limit: probe::rlimit_nproc(),
        io_pressure: probe::psi("/proc/pressure/io", "avg60"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_ranges_and_cgroup_levels_are_said_as_read() {
        assert_eq!(ranges(&[0, 1, 2, 5, 7, 8]), "0-2,5,7-8");
        assert_eq!(ranges(&[3]), "3");
        let d = crate::root::testdir::TestDir::new("cg");
        let sys = d.0.join("sys");
        std::fs::create_dir_all(sys.join("ccm.slice/run-1.scope")).unwrap();
        std::fs::write(sys.join("ccm.slice/cpu.max"), "12800000 100000\n").unwrap();
        std::fs::write(sys.join("ccm.slice/memory.max"), "max\n").unwrap();
        std::fs::write(sys.join("ccm.slice/run-1.scope/memory.current"), "4096\n").unwrap();
        let v = cg_levels(&sys, "/ccm.slice/run-1.scope");
        let paths: Vec<&str> = v.iter().map(|l| l.path.as_str()).collect();
        assert_eq!(paths, ["/ccm.slice/run-1.scope", "/ccm.slice", "/"]);
        assert_eq!(v[0].memory_current, Some(4096));
        assert_eq!(v[0].cpu_max, None, "没有这份文件 ⇒ null");
        assert_eq!(v[1].cpu_max.as_deref(), Some("12800000 100000"));
        assert_eq!(v[1].memory_max.as_deref(), Some("max"));
        let (online, aff, _, _) = cpu_origin();
        assert!(online.is_some_and(|n| n >= 1));
        assert!(aff.is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn measures_here() {
        let r = Root::new(std::env::temp_dir());
        let f = measure(&r);
        assert!(f.mem_available.is_some_and(|m| m > 0));
        assert!(f.disk_free.is_some());
        assert!(f.account_threads.is_some_and(|n| n >= 1));
        assert_eq!(
            f.cpus,
            std::thread::available_parallelism()
                .map(|n| n.get() as u64)
                .ok()
        );
        assert!(f.mem_total.is_some_and(|m| m > 0));
    }
}
