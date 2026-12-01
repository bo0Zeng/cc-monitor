//! 批引擎 `Engine`：持有这台的写句柄 · 调用方交进来的六样（[`Hands`]）· 一本没译成的账 · 一本排队与在飞的账（`queue::Queue`）。
//! 引擎不起线程：到点的批由调用方 `tick` 取出、拿 `Shot::run` 去跑；外头的事（问一句 · 取记录 · 找号 · 推一帧 · 时刻 · 叫醒）都经 `Hands`。

use super::failed::FailBook;
use super::queue::Queue;
use crate::common::said::Said;
use crate::platform::fs::Own;
use cmd_wire::translate::TranslateNow;
use serde_json::Value;

/// 问一句：（路由, 号, 那一句）⇒ 回话。
pub type Ask = Box<dyn Fn(&str, Option<&str>, &str) -> Result<String, Said> + Send + Sync>;

/// 调用方交进来的六样（生产由帧面接线，判据换替身）。
pub struct Hands {
    /// 此刻（毫秒）。
    pub clock: Box<dyn Fn() -> u64 + Send + Sync>,
    /// 排进了新的一批 · 一批提前到点 · 在飞那一发跑完还有排着的 ⇒ 叫醒发的那一边重看 `next_due`。
    pub wake: Box<dyn Fn() + Send + Sync>,
    pub ask: Ask,
    /// 按记录 id 取这条会话的通用记录。
    pub records: Box<dyn Fn(&str, &[String]) -> Vec<Value> + Send + Sync>,
    /// 这条会话此刻用哪一家（路由名）的哪个号问。
    pub account: Box<dyn Fn(&str) -> Option<(String, Option<String>)> + Send + Sync>,
    /// 推一帧 `translate` 主题（`key` ＝ sid）。
    pub push: Box<dyn Fn(&str, TranslateNow) + Send + Sync>,
}

/// 一台一个（生产）；判据各建各的。
pub struct Engine {
    pub(crate) own: Own,
    pub(crate) hands: Hands,
    pub(crate) queue: std::sync::Mutex<Queue>,
    pub fails: FailBook,
}

impl Engine {
    pub fn new(own: Own, hands: Hands) -> Self {
        Self {
            own,
            hands,
            queue: std::sync::Mutex::new(Queue::default()),
            fails: FailBook::default(),
        }
    }

    /// 写句柄（命令那一层改「译」开关 · 目标语言经它）。
    pub fn own(&self) -> &Own {
        &self.own
    }

    /// 照 `Hands.push` 推一帧。
    pub fn push(&self, sid: &str, now: TranslateNow) {
        (self.hands.push)(sid, now);
    }

    /// 照 `Hands.records` 取记录。
    pub fn records(&self, sid: &str, ids: &[String]) -> Vec<Value> {
        (self.hands.records)(sid, ids)
    }

    pub(crate) fn queue(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/translate/batch_tests.rs"]
mod batch_tests;
