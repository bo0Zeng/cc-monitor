//! 批引擎的接线：把 `Engine` 要的六样（`Hands`）接到这台：
//! - `ask` ⇒ [`ask_with`]：补上档 `Cheap` · 期限 [`DEADLINE`] 建 `AskOnce`，交「问一句」（生产绑着这台的写句柄调 sessions 公开面的 `ask_once`）；
//! - `records` ⇒ sessions 公开面的 `records_of`；`account` ⇒ accounts 公开面的 `ask_account`；`push` ⇒ 插件推的 `changed`（`translate` 主题）；
//! - `clock` ⇒ 真钟；`wake` ⇒ 叫醒发的那条线程：它照 `next_due` 睡到点（被叫醒就重看），`tick` 出的每一发各起一条线程去跑，几条会话同时在飞。
//!
//! 生产进程里一个引擎，头一次用到时建（[`engine`]）。

use crate::control::sessions::public::{ask_once, AskOnce, Tier};
use crate::control::translate::engine::{Ask, Engine, Hands};
use crate::platform::child::Deadline;
use crate::platform::fs::Own;
use copy_core::said::Said;

/// 一发「问一句」的期限。
pub const DEADLINE: Deadline = Deadline::secs(120);

/// 问一句那一下（收一份建好的 `AskOnce`）。
pub type Once = Box<dyn Fn(&AskOnce<'_>) -> Result<String, Said> + Send + Sync>;

/// 补上档与期限，交给 `once`。
pub fn ask_with(once: Once) -> Ask {
    Box::new(move |route, account, prompt| {
        once(&AskOnce {
            route,
            account,
            tier: Tier::Cheap,
            prompt,
            deadline: DEADLINE,
        })
    })
}

/// 进程里那一个引擎（头一次用到时照这台的写句柄建、起发它的那条线程）。
pub fn engine(own: &Own) -> &'static Engine {
    static E: std::sync::OnceLock<Engine> = std::sync::OnceLock::new();
    static WAKE: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<()>>> =
        std::sync::OnceLock::new();
    let mut fresh = None;
    let e = E.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        WAKE.get_or_init(|| std::sync::Mutex::new(tx));
        fresh = Some(rx);
        let asker = own.clone();
        Engine::new(
            own.clone(),
            Hands {
                clock: Box::new(crate::common::time::now_ms),
                wake: Box::new(|| {
                    if let Some(tx) = WAKE.get() {
                        let tx = tx.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        if tx.send(()).is_err() {
                            tracing::warn!("[translate] 发译文的那条线程不在了");
                        }
                    }
                }),
                ask: ask_with(Box::new(move |a| ask_once(&asker, a))),
                records: Box::new(|sid, ids| {
                    crate::faces::sessions::public::records_of(
                        &crate::agents::local_homes(),
                        sid,
                        ids,
                    )
                }),
                account: Box::new(crate::faces::accounts::public::ask_account),
                push: Box::new(|sid, now| {
                    crate::wire::pushed::push(crate::wire::Changed::Translate {
                        key: sid.to_string(),
                        body: Some(now),
                    });
                }),
            },
        )
    });
    if let Some(rx) = fresh {
        let spawned = std::thread::Builder::new()
            .name("translate".into())
            .spawn(move || pump(e, &rx));
        if let Err(err) = spawned {
            tracing::error!("[translate] 发译文的线程起不来：{err}");
        }
    }
    e
}

/// 发译文的那条线程：照 `next_due` 睡到点（被叫醒就重看），到点的每一发各起一条线程去跑。叫醒的那一头没了 ⇒ 收。
fn pump(e: &'static Engine, rx: &std::sync::mpsc::Receiver<()>) {
    loop {
        for shot in e.tick() {
            let (sid, lang) = (shot.sid.clone(), shot.lang);
            let spawned = std::thread::Builder::new()
                .name("translate-shot".into())
                .spawn(move || shot.run(e));
            if let Err(err) = spawned {
                // 这一发没跑：放掉它占着的在飞账，那几段下一回 want 再排。
                tracing::error!("[translate] 一发起不来：{err}");
                e.done(&sid, lang);
            }
        }
        if !wait(rx, e.next_due()) {
            return;
        }
    }
}

/// 睡到被叫醒，或到 `due` 那一刻（毫秒，有的话）。叫醒的那一头没了 ⇒ `false`。
#[expect(
    clippy::disallowed_methods,
    reason = "排着的那一批静了 300 毫秒就该发：攒批要的那一下没有事件来，不到点再看就一直攒着不发；没有排着的就只等叫醒"
)]
fn wait(rx: &std::sync::mpsc::Receiver<()>, due: Option<u64>) -> bool {
    use std::sync::mpsc::RecvTimeoutError;
    let Some(at) = due else {
        return rx.recv().is_ok();
    };
    let ms = at.saturating_sub(crate::common::time::now_ms());
    !matches!(
        rx.recv_timeout(std::time::Duration::from_millis(ms)),
        Err(RecvTimeoutError::Disconnected)
    )
}
