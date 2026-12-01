//! 落进用户目录那一下（`staging::land`）就不就地写的那一判：纯函数，每种输入组合都在这里过一遍（Windows 那一格在 POSIX 上也测得到）。
use super::*;

/// ★ 落点在后端自家目录里（`~/.cc-monitor` 底下的自家状态）⇒ 一律原子换，不管有没有就地的原因、是不是 Windows；
/// 自家目录外照原样：Windows 或有原因（硬链接 · 属主不对）⇒ 就地，都没有 ⇒ 原子换。
#[test]
fn own_dir_targets_are_never_written_in_place() {
    for windows in [false, true] {
        for why in [None, Some("它有 2 个硬链接")] {
            assert!(
                !in_place(true, windows, why),
                "自家目录里就地写了：windows={windows} why={why:?}"
            );
            assert_eq!(
                in_place(false, windows, why),
                windows || why.is_some(),
                "自家目录外变了样：windows={windows} why={why:?}"
            );
        }
    }
}
