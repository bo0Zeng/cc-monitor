//! 托管终端从哪个程序跑（A3-3-23 照推荐）：跑着的程序文件不能被覆盖的平台（Windows）上是按版本的副本
//! `<数据目录>/hosts/.bin/<版本>/ccm.exe`（复制 · 删旧版本住公共零件 [`crate::common::versioned_bin`]），别的平台上就是自己。
//!
//! 「版本」是这份后端的身份 [`crate::common::id::BUILD_ID`]（远端判该不该换后端也是它）；包版本恒 0.0.0，分不出构建。
//! 起托管那一下（`control::sessions::launch::ccm` 的 `execute_hosted`）调 [`host_program`]。

use crate::platform::fs::{Own, OwnLock};
use copy_core::said::Said;
use std::path::Path;

#[cfg(test)]
use crate::common::versioned_bin::program_name;

/// 托管进程（与它里面那一跳）要跑的那个程序：跑着的程序文件不能被覆盖的平台上是按版本的副本（从 `me` —— 本程序自己 —— 复制），
/// 连那个版本目录的锁一起交回（`versioned_copy_held`）：调用方攥着它起托管、起好了再放，这中间别的版本那一趟的扫除删不掉它；
/// 别处就是这一趟被叫成的那个词（`called`），没有锁。
pub fn host_program(own: &Own, called: &str, me: &Path) -> Result<(String, Option<OwnLock>), Said> {
    program_where(
        own,
        called,
        me,
        crate::platform::child::RUNNING_PROGRAM_IS_LOCKED,
    )
}

/// [`host_program`] 的本体：`locked` 是「跑着的程序文件盖不掉」那一格，平台常量由 [`host_program`] 递进来，判据在哪个平台上都走得到两条路。
fn program_where(
    own: &Own,
    called: &str,
    me: &Path,
    locked: bool,
) -> Result<(String, Option<OwnLock>), Said> {
    if locked {
        let under = super::home::hosts_dir(own)?;
        crate::common::versioned_bin::versioned_copy_held(
            own,
            &under,
            crate::common::id::BUILD_ID,
            me,
        )
        .map(|(p, held)| (p.to_string_lossy().into_owned(), Some(held)))
    } else {
        Ok((called.to_string(), None))
    }
}

/// 托管终端那一层（`hosts/`）底下的按版本副本（判据造「别的版本那一趟起托管」用；生产段起托管走 [`host_program`]）。
#[cfg(test)]
pub(crate) fn versioned_copy(
    own: &Own,
    version: &str,
    me: &Path,
) -> Result<std::path::PathBuf, Said> {
    crate::common::versioned_bin::versioned_copy(own, &super::home::hosts_dir(own)?, version, me)
}

#[cfg(test)]
#[path = "../../../../tests/backend/host/bin_tests.rs"]
mod tests;
