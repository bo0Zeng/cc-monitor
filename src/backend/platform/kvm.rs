//! 这台开不开得了安卓模拟器：那份设备（`/dev/kvm`，只 Linux 有）以读写打不打得开。只试开、开了就关，不建虚拟机。

use std::path::Path;

/// 开模拟器要的那份设备。
#[cfg(target_os = "linux")]
pub const KVM: &str = "/dev/kvm";

/// 别的平台没有这份设备：空路径，[`kvm_ok`] 照实交假。
#[cfg(not(target_os = "linux"))]
pub const KVM: &str = "";

/// 那份设备以读写打得开 ⇒ 真（只回真假，码由用它的那一层出）。
#[cfg(unix)]
pub fn kvm_ok(dev: &Path) -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "只试开 /dev/kvm 读写（不建虚拟机、开了就关）：开不开得了就是这台能不能起模拟器"
    )]
    let opened = std::fs::OpenOptions::new().read(true).write(true).open(dev);
    opened.is_ok()
}

/// 非 unix 没有 KVM：一律开不了（不试开）。
#[cfg(not(unix))]
pub fn kvm_ok(_dev: &Path) -> bool {
    false
}
