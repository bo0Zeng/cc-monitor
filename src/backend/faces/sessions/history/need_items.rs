//! 扩展点 `need_items` 在 sessions 这一侧的那一口：`sessions-needs` · `sessions-needs-merge` 拼需手动清单时，
//! 问开着的插件这台计划里要人看的条目（[`NeedAt`]，一台一份）。
//! 本模块不认任何插件：要问谁由进程入口经 [`install`] 装上登记处照开着的名单汇成的那一个（没装 ⇒ 空，判据进程照此）。

use crate::common::time::Tz;
use crate::wire::needs::NeedAt;

/// 汇好的那一个：照看的那一台的时区，交各插件填的条目（照登记处的先后）。
pub type Items = Box<dyn Fn(&Tz) -> Vec<NeedAt> + Send + Sync>;

/// 装那一个的槽：装一次，没装 ⇒ 空。
pub struct Slot(std::sync::OnceLock<Items>);

impl Slot {
    pub const fn new() -> Self {
        Self(std::sync::OnceLock::new())
    }

    /// 装上那一个；装过一次 ⇒ `Err`（第一次那一个留着）。
    pub fn install(&self, f: Items) -> Result<(), Items> {
        self.0.set(f)
    }

    /// 装上的那一个；没装 ⇒ 一条不交。
    pub fn installed(&self) -> &(dyn Fn(&Tz) -> Vec<NeedAt> + Send + Sync) {
        fn none(_: &Tz) -> Vec<NeedAt> {
            Vec::new()
        }
        match self.0.get() {
            Some(f) => f.as_ref(),
            None => &none,
        }
    }
}

static ITEMS: Slot = Slot::new();

/// 进程入口装上那一个；装过一次 ⇒ `Err`（第一次那一个留着）。
pub fn install(f: Items) -> Result<(), Items> {
    ITEMS.install(f)
}

/// 装上的那一个；没装 ⇒ 一条不交。
pub(crate) fn installed() -> &'static (dyn Fn(&Tz) -> Vec<NeedAt> + Send + Sync) {
    ITEMS.installed()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/need_items_tests.rs"]
mod need_items_tests;
