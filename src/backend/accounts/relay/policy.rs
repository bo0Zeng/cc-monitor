//! 上游选择的**热重载**（Reload）。
//!
//! 「那张表什么时候重读」是**上游选择的私事**：中转认识「凭据文件」这个东西本身就是越界。

use crate::platform::fs::Ro;

/// 一份文件**这一刻**的印记：`(mtime, 字节数)`。读不到就是 `None`。
pub(super) type Imprint = Option<(std::time::SystemTime, u64)>;

/// 那份文件**这一刻**的印记。
///
/// ⚠ 两样一起取是有意的，理由见 `Accounts::refresh_if_changed` 的「它买不到什么」。
pub(super) fn stamp_of(path: &std::path::Path) -> Imprint {
    let m = Ro::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// 那张表从哪儿重读：key 表那一份 ＋ 表里各行的 key 住的那几份（号目录里那一家存 key 的文件，`super::keys_from_dirs`）。
/// 默认上游那张表（`super::Upstreams`，每 agent 一行）归 `Accounts` 自己持有，重载与首次装表读同一份；
/// 本结构体只有「从哪儿读、上次读到什么样」两样。
pub(crate) struct Reload {
    path: std::path::PathBuf,
    /// 上次读到的：key 表的印记在前，接着照 `keys` 的次序各一份。
    seen: std::sync::Mutex<Vec<Imprint>>,
    /// 上次装表时各行的 key 读自哪几份文件。
    keys: std::sync::Mutex<Vec<std::path::PathBuf>>,
}

impl Reload {
    /// `seen` ＝ 读 key 表之前那一刻它的印记；`keys` ＝ 各行的 key 读自哪几份 ＋ 读之前那一刻的印记。
    pub(crate) fn new(
        path: std::path::PathBuf,
        seen: Imprint,
        keys: Vec<(std::path::PathBuf, Imprint)>,
    ) -> Self {
        let r = Self {
            path,
            seen: std::sync::Mutex::new(Vec::new()),
            keys: std::sync::Mutex::new(Vec::new()),
        };
        r.remember(seen, keys);
        r
    }

    pub(super) fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// 这一刻的印记：key 表那一份在前，接着上次装表读过的那几份 key 文件。
    pub(super) fn now(&self) -> Vec<Imprint> {
        let keys = self.keys.lock().expect("lock");
        std::iter::once(stamp_of(&self.path))
            .chain(keys.iter().map(|p| stamp_of(p)))
            .collect()
    }

    /// 这一刻的印记与上次读到的**一样吗**。一样 ⇒ 那几份文件都没动过，不必重读。
    pub(super) fn seen_is(&self, now: &[Imprint]) -> bool {
        *self.seen.lock().expect("lock") == now
    }

    /// 记下这一次装表读的那几份与它们读之前的印记。⚠ 只在**真的换过表**之后才叫它：解析坏了那一支**不更新**，
    /// 下次请求进来还会再试一次，人把文件改回来就自动恢复。
    pub(super) fn remember(&self, table: Imprint, keys: Vec<(std::path::PathBuf, Imprint)>) {
        let (paths, stamps): (Vec<_>, Vec<_>) = keys.into_iter().unzip();
        *self.seen.lock().expect("lock") = std::iter::once(table).chain(stamps).collect();
        *self.keys.lock().expect("lock") = paths;
    }
}
