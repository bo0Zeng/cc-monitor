//! 盯盘的唯一原语：在几个目录上挂监听（`notify`），滤掉只读访问，路径过了调用方给的过滤才算一次「有动静」；
//! 另起一条线程收，一阵动静（一次处理期间又来的）并成一次回调、交出这一阵动过的路径。返回的那一份活着就一直盯，一丢 ⇒ 线程跟着退出；
//! 名单换得动（盯的目录跟着账号清单 / 浏览名单走的那几处）、踢得醒（自己做完一件事要同步一趟的那一处）。
//!
//! 合并不靠定时器（后端零定时器）：回调本身的耗时就是合并窗口。调用方只给「盯哪几个目录 · 哪些路径算数 · 有动静做什么」。
//! 用它的：轮换 · 计划 · 一次性等待 · 各号 MCP 与信任同步 · 浏览目录保鲜。生产段里挂 `notify` 监听只此一处
//! （会话流那一份 `observe/watcher.rs` 除外：它是流本身，盯整棵记录树、按批读到尾、自己分派）——判据 `only_this_primitive_hangs_a_notify_watcher`。

use copy_core::{Discard, Why};
use std::path::{Path, PathBuf};

/// 盯一个目录：要不要连子目录一起。
pub type Dir = (PathBuf, bool);

/// 此刻真挂着的那几个目录：[`Watching`] 与收 notify 事件的 [`Hear`] 共用一份。
/// 谁都不攥着它去调 notify（notify 挂 · 卸要等它自己那条线程答，那条线程跑的正是 [`Hear`]）。
type Armed = std::sync::Arc<std::sync::Mutex<Vec<Dir>>>;

fn lock(a: &Armed) -> std::sync::MutexGuard<'_, Vec<Dir>> {
    a.lock().unwrap_or_else(|e| e.into_inner())
}

/// 一份活着的监听：名单换得动（[`Watching::rearm`]）、踢得醒（[`Watching::kick`]）。一丢 ⇒ 监听卸掉、收的线程跟着退出。
pub struct Watching {
    inner: notify::RecommendedWatcher,
    /// 此刻真挂着的那几个目录。
    armed: Armed,
    /// 通往收的线程那一头：`Some(路径)` ＝ 一条过了过滤的动静 · `None` ＝ 踢一下。
    tx: std::sync::mpsc::Sender<Option<PathBuf>>,
}

impl Watching {
    /// 名单跟上 `dirs`：新来的挂上、离开的卸掉（留下的不重挂）。回这一趟挂不上的逐条原因（「目录：原话」）。
    pub fn rearm(&mut self, dirs: &[Dir]) -> Vec<String> {
        use notify::Watcher;
        let gone: Vec<Dir> = {
            let mut armed = lock(&self.armed);
            let gone = armed
                .iter()
                .filter(|d| !dirs.contains(d))
                .cloned()
                .collect();
            armed.retain(|d| dirs.contains(d));
            gone
        };
        for d in &gone {
            // 卸不掉多半是那个目录已经没了（watch 跟着 inode 一起走了）：名单照样摘。
            self.inner.unwatch(&d.0).discard(Why::Reap);
        }
        let mut failed = Vec::new();
        for d in dirs {
            {
                let mut armed = lock(&self.armed);
                if armed.contains(d) {
                    continue;
                }
                // 先记上再挂：挂上那一刻就被删的，收事件那一头认得出、摘得掉。
                armed.push(d.clone());
            }
            if let Err(e) = self.inner.watch(&d.0, mode(d.1)) {
                lock(&self.armed).retain(|x| x != d);
                failed.push(format!("{}: {e}", d.0.display()));
            }
        }
        failed
    }

    /// 此刻真挂着的目录数。
    pub fn armed(&self) -> usize {
        lock(&self.armed).len()
    }

    /// 踢一下：没有文件动静也回调一次（路径为空）—— 调用方自己做完了一件事、要同步一趟时用。
    pub fn kick(&self) {
        self.tx.send(None).discard(Why::PeerGone); // 收的线程不在了就没人要这一下
    }
}

/// 收 notify 事件的那一头（在 notify 自己的线程里跑）：滤掉只读访问，过了 `concerns` 的路径交给收的线程。
struct Hear<C> {
    concerns: C,
    /// 通往收的线程：`Some(路径)` ＝ 一条过了过滤的动静 · `None` ＝ 回调一次、不带路径。
    events: std::sync::mpsc::Sender<Option<PathBuf>>,
    armed: Armed,
}

impl<C: Fn(&Path) -> bool + Send + 'static> notify::EventHandler for Hear<C> {
    fn handle_event(&mut self, res: notify::Result<notify::Event>) {
        let ev = match res {
            Ok(ev) if !ev.need_rescan() => ev,
            // 溢出（notify 交一条带 Rescan 标、paths 为空的事件）· notify 报错：这一阵漏了什么说不清 ⇒ 回调一次、不带路径，调用方全量重判。
            _ => {
                self.events.send(None).discard(Why::PeerGone); // 收的线程不在了就没人要这一下
                return;
            }
        };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        if matches!(ev.kind, notify::EventKind::Remove(_)) {
            // 挂着的根自己被删了（notify 那一格 watch 跟着旧 inode 一起没了）⇒ 摘掉：`armed()` 照实少一个，
            // 下一趟 `rearm` 见它（重建回来的那一个）在就重挂。
            lock(&self.armed).retain(|d| !ev.paths.contains(&d.0));
        }
        for p in ev.paths.into_iter().filter(|p| (self.concerns)(p)) {
            self.events.send(Some(p)).discard(Why::PeerGone); // 收的线程不在了就没人要这一下
        }
    }
}

fn mode(deep: bool) -> notify::RecursiveMode {
    if deep {
        notify::RecursiveMode::Recursive
    } else {
        notify::RecursiveMode::NonRecursive
    }
}

/// 挂监听、起那条收的线程（名字 `thread`）。`concerns` 认一条路径算不算数；`on_change` 每阵动静调一次，
/// 交出这一阵里过了过滤的路径（去重；踢一下那一次为空）。`dirs` 里任何一个挂不上 ⇒ `Err`（要容忍的调用方传空名单、再 [`Watching::rearm`]）。
pub fn watch(
    dirs: &[Dir],
    concerns: impl Fn(&Path) -> bool + Send + 'static,
    thread: &str,
    mut on_change: impl FnMut(&[PathBuf]) + Send + 'static,
) -> Result<Watching, String> {
    use notify::Watcher;
    let (tx, rx) = std::sync::mpsc::channel::<Option<PathBuf>>();
    let armed: Armed = std::sync::Arc::new(std::sync::Mutex::new(dirs.to_vec()));
    let mut inner = notify::recommended_watcher(Hear {
        concerns,
        events: tx.clone(),
        armed: armed.clone(),
    })
    .map_err(|e| e.to_string())?;
    for (d, deep) in dirs {
        inner
            .watch(d, mode(*deep))
            .map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::thread::Builder::new()
        .name(thread.to_string())
        .spawn(move || {
            // 监听器一丢（两个发端随它走）⇒ 收不到 ⇒ 线程退出。
            while let Ok(first) = rx.recv() {
                let mut batch: Vec<PathBuf> = Vec::new();
                for p in std::iter::once(first)
                    .chain(std::iter::from_fn(|| rx.try_recv().ok()))
                    .flatten()
                {
                    if !batch.contains(&p) {
                        batch.push(p);
                    }
                }
                on_change(&batch);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Watching { inner, armed, tx })
}

#[cfg(test)]
#[path = "../../../tests/backend/platform/watch_file_tests.rs"]
mod tests;
