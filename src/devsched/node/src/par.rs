//! 照账号线程额度定这一趟的并行数（宁慢不崩）：线程软限只挡 fork、不让作业少开，
//! 在账号线程上限小的机器上 cargo 照整台核数开一趟就撞线、rustc 起不了线程当场崩。
//! 这里只算：额度 → 几路 → `DEVSCHED_CPUS` 取几 · CPU 亲和挑哪几个核；量 · 起由帧循环与起法做。节点不认工具（R6）。

use std::collections::BTreeMap;

/// 每一路算几条线程（不连链接器）：rustc 自己四五条 ＋ 它的代码生成 ＋ cargo 那一条 ＋ 测试线程。
pub const PER_LANE: u64 = 8;

/// 照路数取小的那个变量（调度设的这一趟申请的核数）。
pub const CPUS_VAR: &str = "DEVSCHED_CPUS";

/// 这一趟压到几路、当时剩多少额度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cap {
    pub room: u64,
    pub lanes: u64,
}

/// n 路要的线程：每路 `PER_LANE` 条，再加 n 条链接线程（n 路同时链、每个链接器 n 条）。
pub fn need(n: u64) -> u64 {
    n.saturating_mul(n.saturating_add(PER_LANE))
}

/// 额度：线 − 此刻账号线程数 − 在跑各趟还没用到的那一截（`running`：各趟拿到的路数 · 它组里此刻的线程数）。
/// 账号线程数量不到 ⇒ 0。
pub fn room(line: u64, threads: Option<u64>, running: &[(u64, u64)]) -> u64 {
    let Some(t) = threads else { return 0 };
    let ahead: u64 = running
        .iter()
        .map(|&(lanes, now)| need(lanes).saturating_sub(now))
        .fold(0, u64::saturating_add);
    line.saturating_sub(t).saturating_sub(ahead)
}

/// 这一趟压不压、压到几路。`line`：线程触发里 `refuse` 最低那条，没写 ⇒ 账号上限；None（无限）⇒ 不压。
/// `cpus`：那台的核数；撑得到它 ⇒ 不压。
pub fn plan(
    line: Option<u64>,
    threads: Option<u64>,
    running: &[(u64, u64)],
    cpus: Option<u64>,
) -> Option<Cap> {
    let line = line?;
    let room = room(line, threads, running);
    let top = cpus.unwrap_or(u64::MAX).max(1);
    let mut n = 1;
    while n < top && need(n + 1) <= room {
        n += 1;
    }
    (n < top).then_some(Cap { room, lanes: n })
}

/// 压到 `n` 路时这一趟实际拿到的路数：帧带的 `DEVSCHED_CPUS`（这一趟申请的核数）与 n 取小，没带 · 认不得的就是 n。
/// 亲和挑几个核 · `DEVSCHED_CPUS` 设几 · 记账算几路都用它，三处不各算各的。
pub fn lanes(n: u64, frame: &BTreeMap<String, String>) -> u64 {
    asked(frame).map_or(n, |g| g.min(n))
}

/// 作业帧里申请的核数（`DEVSCHED_CPUS`）；没带 · 认不得 · 0 ⇒ None。
fn asked(frame: &BTreeMap<String, String>) -> Option<u64> {
    frame
        .get(CPUS_VAR)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
}

/// 从节点自己的亲和（`avail`，核号升序）里挑 `n` 个，从第 `offset` 个起轮着挑（几趟并着跑时别挤在同几个核上）。
pub fn pick(avail: &[usize], n: u64, offset: u64) -> Vec<usize> {
    if avail.is_empty() {
        return Vec::new();
    }
    let len = avail.len();
    let n = (n as usize).clamp(1, len);
    let start = (offset as usize) % len;
    let mut v: Vec<usize> = (0..n).map(|i| avail[(start + i) % len]).collect();
    v.sort_unstable();
    v
}

/// 节点此刻的 CPU 亲和（核号升序）；读不到 ⇒ 空。
pub fn current_cpus() -> Vec<usize> {
    // SAFETY: sched_getaffinity 只写我们给的那份 cpu_set_t
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &mut set) != 0 {
            return Vec::new();
        }
        (0..libc::CPU_SETSIZE as usize)
            .filter(|c| libc::CPU_ISSET(*c, &set))
            .collect()
    }
}

/// 标准错误先印的那一行（`c.lanes` 已照 [`lanes`] 取小）：没带申请的核数 ⇒ 压了才有 `Cap`，照说；带了 ⇒ 比申请的少才说。
pub fn said(c: Cap, frame: &BTreeMap<String, String>) -> Option<String> {
    if asked(frame).is_some_and(|a| c.lanes >= a) {
        return None;
    }
    Some(format!(
        "[devsched 途中] 线程余量 {}：本次作业并行数降为 {}\n",
        c.room, c.lanes
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_only_when_it_caps() {
        let c = Cap {
            room: 100,
            lanes: 10,
        };
        let asked = |n: &str| BTreeMap::from([(CPUS_VAR.to_string(), n.to_string())]);
        let at = |f: &BTreeMap<String, String>| {
            said(
                Cap {
                    lanes: lanes(c.lanes, f),
                    ..c
                },
                f,
            )
        };
        assert_eq!(at(&asked("4")), None, "申请 4 核、额度够 10 路：没压");
        assert!(at(&asked("16")).is_some_and(|s| s.contains("并行数降为 10")));
        assert!(
            at(&BTreeMap::new()).is_some_and(|s| s.contains("并行数降为 10")),
            "没带申请"
        );
    }

    #[test]
    fn room_to_lanes() {
        let at = |room| plan(Some(room), Some(0), &[], Some(64)).map(|c| c.lanes);
        assert_eq!(at(0), Some(1), "额度 0 也照跑一路");
        assert_eq!(at(9), Some(1));
        assert_eq!(at(19), Some(1));
        assert_eq!(at(20), Some(2));
        assert_eq!(at(128), Some(8));
        assert_eq!(at(140), Some(8));
        assert_eq!(need(64), 64 * 72);
        assert_eq!(at(64 * 72), None, "撑得到可用核数 ⇒ 不压");
        assert_eq!(at(64 * 72 - 1), Some(63), "差一条 ⇒ 少一路");
        assert_eq!(plan(None, Some(0), &[], Some(64)), None, "没有线 ⇒ 不压");
        assert_eq!(
            plan(Some(10_000), None, &[], Some(64)).map(|c| c.lanes),
            Some(1),
            "账号线程量不到 ⇒ 额度当 0"
        );
        assert_eq!(
            plan(Some(5), Some(0), &[], Some(1)),
            None,
            "一核的台本来就一路"
        );
    }

    #[test]
    fn line_minus_threads_minus_what_running_jobs_have_yet_to_use() {
        assert_eq!(room(170, Some(30), &[]), 140);
        // 在跑一趟拿了 4 路（要 48 条），此刻组里 20 条 ⇒ 还要 28 条
        assert_eq!(room(170, Some(30), &[(4, 20)]), 112);
        // 用过了头的不倒找
        assert_eq!(room(170, Some(30), &[(1, 50)]), 140);
        assert_eq!(room(20, Some(30), &[]), 0, "已过线 ⇒ 0");
    }

    fn m(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn lanes_take_the_smaller_and_default_to_the_cap() {
        assert_eq!(lanes(3, &m(&[("DEVSCHED_CPUS", "8")])), 3);
        assert_eq!(
            lanes(3, &m(&[("DEVSCHED_CPUS", "2")])),
            2,
            "帧带的更小 ⇒ 照帧"
        );
        assert_eq!(lanes(3, &m(&[])), 3, "没带 ⇒ 设成路数");
        assert_eq!(lanes(2, &m(&[("DEVSCHED_CPUS", "x")])), 2, "认不得的照设");
        assert_eq!(lanes(2, &m(&[("DEVSCHED_CPUS", "0")])), 2);
    }

    #[test]
    fn pick_rotates_within_the_mask() {
        assert_eq!(pick(&[0, 1, 2, 3, 4, 5], 2, 0), vec![0, 1]);
        assert_eq!(pick(&[0, 1, 2, 3, 4, 5], 2, 5), vec![0, 5]);
        assert_eq!(pick(&[3, 7, 9], 5, 1), vec![3, 7, 9], "多要的照有的给");
        assert_eq!(pick(&[3, 7, 9], 0, 0), vec![3], "至少一个");
        assert!(pick(&[], 2, 0).is_empty());
    }

    #[test]
    fn reads_own_affinity() {
        let c = current_cpus();
        assert!(!c.is_empty());
        assert!(c.windows(2).all(|w| w[0] < w[1]));
    }
}
