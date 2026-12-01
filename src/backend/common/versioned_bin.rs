//! 托管进程从哪个程序跑：按版本的副本。
//!
//! 跑着的程序文件在 Windows 上不能被覆盖；托管进程一直攥着它，装新版时安装器就换不掉 ccm.exe。⇒ 在那样的平台上，托管进程从按版本的
//! 副本跑：`<那一层>/.bin/<版本>/ccm.exe`（那一层由用的一方给），起托管的那一方没有就把自己复制一份过去；别的版本目录由它顺手删，
//! 删不掉（有托管进程正从那里跑，系统不许删）就留着，等下一次。
//!
//! 目录名以 `.` 打头：托管 id 不许以 `.` 打头（[`super::hosted_home::id_ok`]），名单与陈旧清扫都不会把它当成一个家。

use crate::platform::fs::{Own, OwnLock, OwnPath, Ro};
use copy_core::said::Said;
use std::path::PathBuf;

/// 那一层底下放副本的那一格。
const BIN: &str = ".bin";

/// 副本那一份的声明：缓存（没有 · 坏了 ⇒ 起托管时照自己再复制一份；后端不读它，只交给系统去跑）。
const PROGRAM_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::HOSTED_PROGRAM_FILE);

/// 副本的文件名（Windows `ccm.exe`）。
pub fn program_name() -> String {
    format!("ccm{}", std::env::consts::EXE_SUFFIX)
}

/// `<under>/.bin/<version>/ccm(.exe)`：没有就把 `me` 复制过去（锁着那个版本目录、先写旁名再换名，几方同时起也不坏）；
/// 已有就用它（不再复制：正跑着的那一份盖不掉，同一个版本也不该变）。然后把别的版本目录删掉，别人攥着的 · 删不掉的留着。
/// 回来时锁已放：拿到路径到起托管那一下之间，另一个版本的扫除可能删掉它 —— 要起托管的用 [`versioned_copy_held`]。
pub fn versioned_copy(
    own: &Own,
    under: &OwnPath,
    version: &str,
    me: &std::path::Path,
) -> Result<PathBuf, Said> {
    versioned_copy_held(own, under, version, me).map(|(p, _)| p)
}

/// 同 [`versioned_copy`]，连那个版本目录的锁一起交回：调用方攥着它起托管（起好再放），这中间别的版本的扫除拿不到锁、跳过它。
/// 同一版本的另一方要等的只是这一段。锁是等的那一种（Windows 上归拿它的线程）⇒ 在调它的那条线程上起、在那条线程上放。
pub fn versioned_copy_held(
    own: &Own,
    under: &OwnPath,
    version: &str,
    me: &std::path::Path,
) -> Result<(PathBuf, OwnLock), Said> {
    let root = under.join(BIN)?;
    let dir = root.join(version)?;
    if let Some(top) = own.root() {
        own.own_dir(&top)?;
    }
    own.own_dir(under)?;
    own.own_dir(&root)?;
    own.own_dir(&dir)?;
    let program = dir.join(&program_name())?;
    let held = own.lock(&dir)?;
    if Ro::symlink_metadata(program.as_path()).is_err() {
        own.write_streamed(&program, &held, |out| {
            let mut src = Ro::open(me)?;
            std::io::copy(&mut src, out).map(|_| ())
        })?;
        tracing::info!(
            "托管进程的副本复制好了：{}（{}）",
            program.as_path().display(),
            PROGRAM_DOC.rel
        );
    }
    sweep_other_versions(own, &root, version);
    Ok((program.as_path().to_path_buf(), held))
}

/// 删掉 `root` 底下除 `keep` 以外的版本目录：锁拿不到（另一个后端正用着那个版本）⇒ 跳过，不等；
/// 删不掉（里面的程序正跑着）⇒ 留着，记一行。
fn sweep_other_versions(own: &Own, root: &OwnPath, keep: &str) {
    let Ok(rd) = Ro::read_dir(root.as_path()) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == keep || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(old) = root.join(&name) else { continue };
        let cleared = match own.try_lock(&old) {
            Ok(Some(held)) => own.clear_dir(&old, &held),
            Ok(None) => continue, // 有一个后端攥着它：那个版本还要从这里起托管
            Err(e) => Err(e),
        };
        if let Err(e) = cleared {
            tracing::info!(
                "托管进程的旧副本 {} 这次没删（多半还有托管进程从那里跑）：{e}",
                old.as_path().display()
            );
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/common/versioned_bin_tests.rs"]
mod tests;
