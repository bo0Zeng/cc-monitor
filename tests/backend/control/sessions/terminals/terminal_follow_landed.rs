//! 看屏读线（tmux · 托管两形）的「落下几次『变了』」可等口（测试档，连上层测试开的 `test-support`）：读线每落下一次「变了」记一笔，
//! 判据等它涨了再往下（不睡、不看墙钟）。发布构建里 `Landed` 是 `control/sessions/terminals/terminal_follow.rs` 里那一份空的。

use super::Watch;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone)]
pub(crate) struct Landed(Arc<(Mutex<u64>, Condvar)>);

impl Landed {
    pub(crate) fn new() -> Landed {
        Landed(Arc::default())
    }

    pub(crate) fn mark(&self) {
        let (n, cv) = &*self.0;
        *n.lock().unwrap_or_else(|p| p.into_inner()) += 1;
        cv.notify_all();
    }
}

impl Watch {
    /// 读线（tmux · 托管两形）到此刻落下了几次「变了」（已交进通道，或并进了还没取走的那一笔）。
    pub fn landed(&self) -> u64 {
        *self.landed.0 .0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 等到读线落下的帧数到 `n`（至多兜底那一刻，[`guard_core::wall::CEILING`]）；到了 ⇒ `true`。
    #[cfg(test)]
    pub(crate) fn wait_landed(&self, n: u64) -> bool {
        self.wait_landed_within(n, guard_core::wall::CEILING)
    }

    /// 同 `wait_landed`，兜底期限由调的一方给（上层测试传 `guard_core::wall::CEILING`：guard-core 只进测试档，不进这个包的依赖）。
    #[expect(
        clippy::disallowed_methods,
        reason = "判据等读线落下第 n 次「变了」：由读线 `mark` 当场叫醒，期限只是防挂死的兜底（上层测试档 `test-support` 才编进来）"
    )]
    pub fn wait_landed_within(&self, n: u64, ceiling: std::time::Duration) -> bool {
        let (count, cv) = &*self.landed.0;
        let g = count.lock().unwrap_or_else(|p| p.into_inner());
        let (g, _) = cv
            .wait_timeout_while(g, ceiling, |c| *c < n)
            .unwrap_or_else(|p| p.into_inner());
        *g >= n
    }
}

/// 记一笔就涨一，几份拷贝记的是同一个数（读线拿一份、看屏那一头拿一份）。
#[test]
fn each_mark_counts_once_and_the_copies_share_the_count() {
    let l = Landed::new();
    let reader = l.clone();
    reader.mark();
    reader.mark();
    assert_eq!(*l.0 .0.lock().unwrap(), 2);
}
