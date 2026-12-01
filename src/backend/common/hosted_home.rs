//! 托管进程的家：数据目录底下 `<种>/<id>/`（`0700`）。种（托管终端的 `hosts` …）与家里放什么由用它的那一方定。
//!
//! 活不活只看这个目录的独占锁（`Own::try_lock`：Unix 目录 `flock` · Windows 有名互斥体；托管进程攥着，进程没了内核放锁）——
//! 不留陈旧锁、不靠 pid。锁拿得到 ⇒ 那个托管进程已经没了（机器重启过 · 被杀），目录是陈旧的：不列；起新托管进程的那一方顺手扫掉。
//! 写只经 `Own`：建目录 · 删上一个留下的 · 收尾删整个目录。

use crate::platform::fs::{Own, OwnLock, OwnPath, Ro};
use copy_core::copy_text;
use copy_core::said::Said;

/// 句柄 · 名只许这些字（进路径、进名单、进命令行都不用转义）；不许以 `.` 打头（`.bin` 这类同层的非家目录不会被认成一个家）。
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !id.starts_with('.')
}

/// 一种托管进程那一层（`<数据目录>/<种>`）。
pub fn kind_dir(own: &Own, kind: &str) -> Result<OwnPath, Said> {
    own.path(kind)
}

/// 一个家的目录（不建）；id 不合 [`id_ok`] ⇒ 拒。
pub fn dir_of(own: &Own, kind: &str, id: &str) -> Result<OwnPath, Said> {
    if !id_ok(id) {
        return Err(copy_text("beHosted.home.badId", &[("id", id)]).into());
    }
    kind_dir(own, kind)?.join(id)
}

/// 托管进程攥着的那个家。
pub struct Hosted {
    own: Own,
    dir: OwnPath,
    lock: OwnLock,
}

// SAFETY：Unix 上家的锁是目录 `flock`，不认线程，在哪条线程上落地都放得对。Windows 上那把是归拿它的线程所有的互斥量
// （`platform_core::dir` 头注），放必须在拿它的那条线程上：托管进程跑在单线程运行时上（`host::managed::run::runtime`），
// 占家（`claim`）与收尾（`clear`）都在调它的那一条线程上；别的线程（读伪终端 · 阻塞池）只借引用、不让它在那里落地。
unsafe impl Send for Hosted {}

impl Hosted {
    /// 占一个家：建 `<种>/` 与 `<种>/<id>/`（0700，本人的真目录），抢它的锁；抢不到 ⇒ 这个 id 有人在用。
    /// `leftovers` 是用的一方家里放的那几份：锁在这一个手里，它们只可能是上一个没收尾就没了时留下的 ⇒ 删掉，删不掉的记一行
    /// （用的一方下一步写它那一下照实报起不来）。
    pub fn claim(own: &Own, kind: &str, id: &str, leftovers: &[&str]) -> Result<Hosted, Said> {
        let layer = kind_dir(own, kind)?;
        if let Some(root) = own.root() {
            own.own_dir(&root)?;
        }
        own.own_dir(&layer)?;
        let dir = dir_of(own, kind, id)?;
        own.own_dir(&dir)?;
        let lock = match own.try_lock(&dir) {
            Ok(Some(l)) => l,
            Ok(None) => return Err(copy_text("beHosted.home.taken", &[("id", id)]).into()),
            Err(e) => {
                return Err(Said::with_raw(
                    copy_text("beHosted.home.lockFailed", &[("id", id)]),
                    &e,
                ))
            }
        };
        for name in leftovers {
            let stale = dir.join(name)?;
            if Ro::symlink_metadata(stale.as_path()).is_ok() {
                if let Err(e) = own.delete_file(&stale) {
                    tracing::warn!(
                        "托管进程：上一个留下的 {} 没删掉：{e}",
                        stale.as_path().display()
                    );
                }
            }
        }
        Ok(Hosted {
            own: own.clone(),
            dir,
            lock,
        })
    }

    pub fn own(&self) -> &Own {
        &self.own
    }

    pub fn dir(&self) -> &OwnPath {
        &self.dir
    }

    /// 家的锁（写家里的文件经 `Own` 的写口要它）。
    pub fn lock(&self) -> &OwnLock {
        &self.lock
    }

    /// 收尾：删整个目录（锁随之放）。
    pub fn clear(self) {
        if let Err(e) = self.own.clear_dir(&self.dir, &self.lock) {
            tracing::warn!(
                "托管进程收尾：删 {} 没删成：{e}",
                self.dir.as_path().display()
            );
        }
    }
}

/// `<种>/` 底下此刻活着的家（锁有人攥着的那几个）：`(id, 目录)`，次序照读目录。陈旧的不列、也不在这里删（写只在起托管的那一处）。
pub fn live(own: &Own, kind: &str) -> Vec<(String, OwnPath)> {
    homes(own, kind)
        .into_iter()
        .filter(|(_, dir)| matches!(own.try_lock(dir), Ok(None)))
        .collect()
}

/// 删掉 `<种>/` 底下陈旧的家（目录还在、锁没人攥）。只由起托管进程的那一方调（写只在托管那一处）。
///
/// 只删有标记文件（`marker`，用的一方占好家之后才写的那一份）的：正在占家的那一方先建目录、再抢锁、后写标记 ⇒
/// 没标记的目录可能正被占着，不碰；有标记却拿得到锁的，那个托管进程已经没了。
pub fn sweep_stale(own: &Own, kind: &str, marker: &str) {
    for (_, dir) in homes(own, kind) {
        if Ro::symlink_metadata(dir.as_path().join(marker)).is_err() {
            continue;
        }
        let Ok(Some(lock)) = own.try_lock(&dir) else {
            continue;
        };
        match own.clear_dir(&dir, &lock) {
            Ok(()) => tracing::info!("托管进程：删了陈旧的 {}", dir.as_path().display()),
            Err(e) => tracing::warn!("托管进程：陈旧的 {} 没删成：{e}", dir.as_path().display()),
        }
    }
}

/// `<种>/` 底下名字合 [`id_ok`] 的子目录（不看锁）。
fn homes(own: &Own, kind: &str) -> Vec<(String, OwnPath)> {
    let Ok(layer) = kind_dir(own, kind) else {
        return Vec::new();
    };
    let Ok(rd) = Ro::read_dir(layer.as_path()) else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !id_ok(&name) || !e.file_type().is_ok_and(|t| t.is_dir()) {
                return None;
            }
            let dir = layer.join(&name).ok()?;
            Some((name, dir))
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/backend/common/hosted_home_tests.rs"]
mod tests;
