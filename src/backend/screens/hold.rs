//! 接手门：一块屏同一时刻至多一个持有者。持有 ＝ 攥着家里 `hold/` 那个目录的独占锁（`Own::try_lock`：进程没了内核放锁，
//! 不留陈旧的持有）。问「别人持有吗」＝ 试拿一下，拿得到当场放（只问，不留记号）。
//!
//! 持有者只有自己攥着锁的那一条：带 hold 的 `--screen-attach` · 本机直连带 hold 的那一条（[`Gate::holder`]）；那一端断了 ⇒ 锁放、自动交回。
//! 真拿到 · 放掉持有那一下各改写一次 `hold/` 里的记号（[`MARK`]）：锁本身不出文件事件，盯屏那一层的耳朵靠它听见「持有变了」。
//! 输入消息（按键 · 指针 · 剪贴板 · QEMU）在不是持有者、又有别人持有时整条丢掉（[`Gate`]）；别的照过。

use crate::platform::fs::{Own, OwnLock, OwnPath};
use copy_core::said::Said;

/// 输入那几类客户端消息的类型号（RFB：4 按键 · 5 指针 · 6 剪贴板 · 255 QEMU 扩展键）。
pub const INPUT_TYPES: [u8; 4] = [4, 5, 6, 255];

/// `hold/` 里那一份记号的声明：拿到 · 放掉持有那一下各改写一次（内容不当事实读；有没有人持有只看锁）。
const MARK_DOC: crate::common::own_state::Doc<()> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_HOLD_MARK_FILE);

/// 那份记号的文件名（照声明的落点）。
pub const MARK: &str =
    relay_route_core::file_name_of(relay_route_core::SCREEN_HOLD_MARK_FILE.row.rel);

/// 攥着的持有：落地即交回（先改写记号、再放锁）。
pub struct Held {
    own: Own,
    /// `hold/` 那个目录（锁也攥在它上面）。
    dir: OwnPath,
    lock: Option<OwnLock>,
}

// SAFETY：屏只在 Linux 上开（`platform::x_display` 非 Linux 起不来；安卓模拟器那一形也跑在同一块 X 屏上、要 Linux 的 kvm），
// 持有那把锁是目录 `flock`，不认线程，在哪条线程上落地都放得对；
// 归线程的 Windows 互斥量那一臂（`platform_core::dir` 头注）这里走不到。
unsafe impl Send for Held {}

impl Held {
    /// 改写记号（写不成只进日志：持有照常，耳朵听不见那一下，下一次变化或重问补上）。
    fn ping(&self) {
        if let Some(lock) = &self.lock {
            if let Err(s) = MARK_DOC.write(&self.own, &self.dir, lock, &()) {
                tracing::warn!("屏的持有记号没写成：{}", s.logged());
            }
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.ping();
        self.lock = None;
    }
}

/// 只试拿锁（不留记号）：别人攥着 ⇒ `Ok(None)`。
fn lock(own: &Own, id: &str) -> Result<Option<OwnLock>, Said> {
    let dir = crate::home::hold_of(own, id)?;
    own.try_lock(&dir).map_err(|e| {
        Said::with_raw(
            copy_core::copy_text("beScreens.hold.failed", &[("id", id)]),
            &e,
        )
    })
}

/// 拿持有：别人攥着 ⇒ `Ok(None)`。屏不在（家没了）⇒ 错。拿到那一下改写记号。
pub fn try_hold(own: &Own, id: &str) -> Result<Option<Held>, Said> {
    let Some(l) = lock(own, id)? else {
        return Ok(None);
    };
    let held = Held {
        own: own.clone(),
        dir: crate::home::hold_of(own, id)?,
        lock: Some(l),
    };
    held.ping();
    Ok(Some(held))
}

/// 此刻有没有人持有（试拿一下，拿得到当场放）。问不成 ⇒ 当有人持有（宁可不送）。
/// 别的问的一方恰好也在试拿的那一瞬会撞上（独占锁），连试几次，次次都拿不到才算有人持有。
pub fn held(own: &Own, id: &str) -> bool {
    (0..3).all(|_| !matches!(lock(own, id), Ok(Some(_))))
}

/// 等交回：阻塞拿一次 `hold/` 那把锁（等的那一种）、拿到当场放 ⇒ 此刻没人持有了。同试锁那一问，不写记号。
/// 持有者正常交回 · 被杀（内核放锁、记号没动）都等得到。家不在 ⇒ 打开目录时回错。只在阻塞线程上调（会一直等到锁放）。
/// 拿到到放掉那一瞬间，别人试拿（`held` · `try_hold`）会撞上、当成有人持有（`held` 连试几次就是为这一种）。
pub fn wait_released(own: &Own, id: &str) -> Result<(), Said> {
    let dir = crate::home::hold_of(own, id)?;
    own.lock(&dir).map(drop)
}

/// 一条连着屏的路上的门：这一条是不是持有者（是 ⇒ 攥着 [`Held`]）。
pub struct Gate {
    own: Own,
    id: String,
    mine: Option<Held>,
}

impl Gate {
    /// 不持有的一条：别人持有时输入丢。
    pub fn viewer(own: &Own, id: &str) -> Gate {
        Gate {
            own: own.clone(),
            id: id.to_string(),
            mine: None,
        }
    }

    /// 持有的一条：别人攥着 ⇒ `Ok(None)`。
    pub fn holder(own: &Own, id: &str) -> Result<Option<Gate>, Said> {
        Ok(try_hold(own, id)?.map(|h| Gate {
            own: own.clone(),
            id: id.to_string(),
            mine: Some(h),
        }))
    }

    pub fn is_holder(&self) -> bool {
        self.mine.is_some()
    }

    /// 这一条客户端消息（整条，打头是类型号）送不送。松键（按键消息的 down 格为 0）总放过：
    /// 别人接手的那一刻这一条正按着键，松开那一下丢了，屏上就卡着键。
    pub fn pass(&self, msg: &[u8]) -> bool {
        let Some(&kind) = msg.first() else {
            return true;
        };
        let key_up = kind == 4 && msg.get(1) == Some(&0);
        self.is_holder() || key_up || !INPUT_TYPES.contains(&kind) || !held(&self.own, &self.id)
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/screens/hold_wait_tests.rs"]
mod wait_tests;
