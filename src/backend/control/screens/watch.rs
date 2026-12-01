//! 常驻盯屏：屏没了（屏进程自己收场 · 崩 · 被杀 · 那台重启过）就收它的操作者会话，跟 screen-close 走同一处收尾（`task.rs` 那几样：停 · 删 `operator.json`）。
//! 屏在不在只看家目录的锁：有操作者的屏记进常驻缓存（[`task::remember`]），起一条线程阻塞着拿那个家的锁，拿到 ＝ 屏进程没了（内核放的锁）。
//! 只在常驻那一个进程里起（screens 插件的 `start`）；停会话由调用方交进来，这里不认 faces。

use super::task;
use backend_screens as screens;
use copy_core::said::Said;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crate::platform::fs::Own;
use crate::platform::watch_file::{Dir, Watching};

/// 停一条会话（经 sessions 公开面，调用方接上；会在本模块自己起的线程上调）。
pub type Stop = Arc<dyn Fn(&str) -> Result<(), Said> + Send + Sync>;

/// 扫一遍：有 `operator.json` 的家，锁没人攥（陈旧：崩了 · 那台重启过）⇒ 当场收；锁有人攥（活着）、常驻缓存里没有 ⇒ 记进去、盯它的家锁。
/// 没有 `operator.json` 的家不碰它的锁（正在占家的那一方先建目录、后抢锁）。
pub(crate) fn sweep(own: &Own, stop: &Stop) {
    let _turn = task::turn();
    for id in screens::home::ids(own) {
        let Some(op) = task::operator_of(own, &id) else {
            continue;
        };
        let Ok(home) = screens::home::dir_of(own, &id) else {
            continue;
        };
        match own.try_lock(&home) {
            Ok(Some(held)) => {
                drop(held);
                task::forget(own, &id);
                task::reap_gone(own, &id, &op, |sid| stop(sid));
            }
            Ok(None) => {
                if task::remember(own, &id, op) {
                    arm(own, &id, stop);
                }
            }
            Err(e) => tracing::warn!("屏 {id} 的家锁看不了，这一遍不管它：{e}"),
        }
    }
}

/// 起一条线程等这块屏的家锁；拿到（或家已经没了）⇒ 当场放掉，走「屏没了」那一下。
fn arm(own: &Own, id: &str, stop: &Stop) {
    let Ok(home) = screens::home::dir_of(own, id) else {
        task::forget(own, id);
        return;
    };
    let (o, i, s) = (own.clone(), id.to_string(), stop.clone());
    let spawned = std::thread::Builder::new()
        .name("screen-gone".to_string())
        .spawn(move || {
            // 拿到 ＝ 屏进程没了，当场放掉（别处认它活不活只看这把锁）；拿不到 ＝ 家已经没了（屏收场删掉了），一样是屏没了。
            if let Err(e) = o.lock(&home) {
                tracing::debug!("屏 {i} 的家已不在：{}", e.logged());
            }
            gone(&o, &i, &s);
        });
    if let Err(e) = spawned {
        tracing::warn!("屏 {id} 起不了盯家锁的线程：{e}");
        task::forget(own, id);
    }
}

/// 屏没了：常驻缓存里那一条还在（screen-close 没摘掉）⇒ 交同一处收尾。
pub(crate) fn gone(own: &Own, id: &str, stop: &Stop) {
    let _turn = task::turn();
    if let Some(op) = task::forget(own, id) {
        task::reap_gone(own, id, &op, |sid| stop(sid));
    }
}

/// 盯着的那几份（一个数据目录一份；活到常驻退出）。
static WATCHING: Mutex<Vec<(PathBuf, Watching)>> = Mutex::new(Vec::new());

/// 盯哪几个目录：`screens/` 那一层 · 每个家 · 每个家的 `tasks/`（都不连子目录；`operator/` 里会话写什么不盯）。
fn dirs(own: &Own, layer: &std::path::Path) -> Vec<Dir> {
    let mut v = vec![(layer.to_path_buf(), false)];
    for id in screens::home::ids(own) {
        v.push((layer.join(&id), false));
        let Ok(tasks) = screens::home::tasks_dir(own, &id) else {
            continue;
        };
        if crate::platform::fs::Ro::symlink_metadata(tasks.as_path()).is_ok_and(|m| m.is_dir()) {
            v.push((tasks.as_path().to_path_buf(), false));
        }
    }
    v
}

fn rearm(own: &Own, layer: &std::path::Path) {
    let want = dirs(own, layer);
    let mut all = WATCHING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, w)) = all.iter_mut().find(|(l, _)| l == layer) {
        for why in w.rearm(&want) {
            tracing::debug!("屏那一层有一处没盯上：{why}");
        }
    }
}

/// 常驻起来时那一下：另起一条线程挂上盯、扫一遍（扫的时候可能要停会话，不在调用方那条运行时线程上做）；之后一有动静再扫、盯的名单跟上。
pub fn start(own: &Own, stop: Stop) {
    let own = own.clone();
    let spawned = std::thread::Builder::new()
        .name("screen-operator-watch".to_string())
        .spawn(move || watch(&own, &stop));
    if let Err(e) = spawned {
        tracing::warn!("盯屏的线程起不来，屏没了不会跟着收操作者：{e}");
    }
}

fn watch(own: &Own, stop: &Stop) {
    let layer = screens::home::screens_dir(own).and_then(|l| own.own_dir(&l).map(|()| l));
    let layer = match layer {
        Ok(l) => l.as_path().to_path_buf(),
        Err(e) => {
            tracing::warn!("屏那一层建不了，屏没了不会跟着收操作者：{}", e.logged());
            return;
        }
    };
    let (o, s, l) = (own.clone(), stop.clone(), layer.clone());
    let watching = crate::platform::watch_file::watch(
        &[(layer.clone(), false)],
        |_| true,
        "screen-operator-watch",
        move |_| {
            rearm(&o, &l);
            sweep(&o, &s);
        },
    );
    match watching {
        Ok(w) => {
            let mut all = WATCHING.lock().unwrap_or_else(PoisonError::into_inner);
            all.retain(|(l, _)| l != &layer);
            all.push((layer.clone(), w));
        }
        Err(e) => tracing::warn!("屏那一层盯不上，只在起来时扫一遍：{e}"),
    }
    rearm(own, &layer);
    sweep(own, stop);
}

#[cfg(test)]
#[path = "../../../../tests/backend/screens/watch_tests.rs"]
mod tests;
