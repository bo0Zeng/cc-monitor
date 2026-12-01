//! 扩展点 `relay_tap` 在流上那一侧的口：各台常驻流上每一格 `relayed` 转出去之前交装上的那一个看（转的那一处是主 crate 的
//! `control/feeds.rs`，经 [`seen`]）。本模块不认任何插件：看的是谁由进程入口经 [`install`] 装上登记处照开着的名单汇成的那一个
//! （`Feature.relay_tap`，关掉的插件不登 ⇒ 流上没有它）；没装 ⇒ 谁都不看。

use cmd_wire::frame::Relayed;

/// 汇好的那一个：一格交开着的插件逐个看（照登记处的先后）。
pub type Taps = Box<dyn Fn(&Relayed) + Send + Sync>;

static TAPS: std::sync::OnceLock<Taps> = std::sync::OnceLock::new();

/// 进程入口装上那一个；装过一次 ⇒ `Err`（第一次那一个留着）。
pub fn install(t: Taps) -> Result<(), Taps> {
    TAPS.set(t)
}

/// 一格 `relayed` 转出去之前交装上的那一个看；没装 ⇒ 不看。
pub fn seen(r: &Relayed) {
    if let Some(t) = TAPS.get() {
        t(r);
    }
}
