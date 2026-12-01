//! **续成了、写回在等那一家放写锁**：新令牌不能因为碰上锁就丢（很多服务端一续就作废旧的刷新令牌）。
//!
//! - 续期那一发碰上那一家的整份写锁（它正在存盘，通常毫秒级）⇒ 续期锁还持着就把新令牌登记进进程内存（[`hold`]），这一发照用、不被挡；
//!   期间再来的请求照用内存里那份，不再续一次（[`served`]：拿续期锁之前查一次，拿到锁之后头一步再查一次 ——
//!   排在锁上的那一位进门看到的盘还是旧的，不认内存就会拿已经作废的刷新令牌再续）。内存里那份自己也快过期了 ⇒ 答 `Busy`，
//!   同样不拿盘上那个刷新令牌再续。
//! - 写回交给一条等待线程（[`wait_for`]，续期锁放了才起）：盯那个号的配置目录，写锁目录被删 / 凭据文件被换的文件事件一来，就照
//!   「重读 → 比对 → 只换那一节 → 整份原子写」写回（[`super::write_back`]，与当场写回同一处）。不睡、不轮询。
//! - 等有总期限（`LoginFace::write_wait_ms`，登记在零定时器的期限表里）：到期那一刻再试一次（持有方早不在的锁这时已过期、会被收回）；
//!   还写不回、或写回时盘读不出 · 句柄铸不成 · 拿锁出错 ⇒ 这一记放弃：记一行日志，下一次要这个号的令牌时照实报一次写回失败
//!   （带那一句原因，点名哪个号由调用方那一句带），报过就清。盘上那份已经没了（号被登出）⇒ 不放弃，照盘说。
//!
//! ⚠ 买不到的：后端进程在等的期间退出 ⇒ 内存里那份跟着没了（盘上还是旧的；服务端若已作废旧的刷新令牌，那个号要重新登录）。

use super::{Renewed, Unusable, WriteBack};
use crate::agents::{LoginFace, WriteLock};
use copy_core::{Discard, Why};
use creds_core::SecretKey;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// 一个号（按配置目录）此刻的样子。
enum State {
    /// 新令牌在内存里，写回在等。
    Waiting(Renewed),
    /// 这一记放弃（写锁到期没放开 · 盘读不出 · 句柄铸不成 · 拿锁出错）：下一次要这个号的令牌时报一次，带这一句原因格。
    GaveUp(crate::common::said::Said),
}

static PENDING: Mutex<BTreeMap<PathBuf, State>> = Mutex::new(BTreeMap::new());

fn pending() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, State>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// 这个号此刻有没有一份在等写回的新令牌：有、还没到快过期 ⇒ 照用它；有、却已快过期 ⇒ `Busy`（盘上那个刷新令牌
/// 已经发出去作废了，不拿它再续；写回落了地或放弃了再说）；放弃了 ⇒ 报一次写回失败。都不是 ⇒ `None`（照常看盘）。
pub(crate) fn served(
    dir: &Path,
    face: &LoginFace,
    now_ms: u64,
) -> Option<Result<SecretKey, Unusable>> {
    let mut g = pending();
    match g.get(dir)? {
        State::Waiting(r) => {
            let (access, expires_ms) = r.access();
            Some(if expires_ms > now_ms.saturating_add(face.margin_ms) {
                Ok(access.clone())
            } else {
                Err(Unusable::Busy)
            })
        }
        State::GaveUp(_) => match g.remove(dir) {
            Some(State::GaveUp(why)) => Some(Err(Unusable::WriteFailed(why))),
            _ => None,
        },
    }
}

/// 续期锁还持着时登记这一份新令牌（续成了、写回碰上写锁）：锁一放，排在续期锁上的下一位进门先认它（[`served`]），
/// 不拿已经发出去的刷新令牌再续一次。回 `true` ⇒ 这个号还没有等写回的那一位，锁放了要起一条（[`wait_for`]）；
/// 已经有一条在等 ⇒ 只换成这一份新的。
pub(crate) fn hold(dir: &Path, r: Renewed) -> bool {
    let mut g = pending();
    let waiting = matches!(g.get(dir), Some(State::Waiting(_)));
    g.insert(dir.to_path_buf(), State::Waiting(r));
    !waiting
}

/// 还在等的那一份记成放弃（这一句原因格）；已经不在等（写回了 · 让位了）⇒ 不动。
fn give_up(dir: &Path, why: crate::common::said::Said) {
    let mut g = pending();
    if matches!(g.get(dir), Some(State::Waiting(_))) {
        g.insert(dir.to_path_buf(), State::GaveUp(why));
    }
}

/// 是不是同一份新令牌（同一次续期：发出去的刷新令牌与拿回的访问令牌都相同）。
fn same(a: &Renewed, b: &Renewed) -> bool {
    a.posted.same_secret(&b.posted) && a.access.same_secret(&b.access)
}

/// 试写回一次。写进去了 · 让位给盘上更新的 · 放弃了 · 没有在等的 ⇒ `true`（这个号不再等）；写锁还在 ⇒ `false`。
/// 试的那一份收尾前被更新的一份换掉了 ⇒ 接着试新的那一份，不替它收尾。眼下走不到（`hold` 只在续期锁里调，锁里头一步
/// 认得 Waiting 就不再续，[`served`]），只是兜底：哪天 `hold` 多了一个调用处，也不会把新的那一份悄悄删掉。
fn attempt(own: &crate::platform::fs::Own, dir: &Path, face: &LoginFace, account: &str) -> bool {
    loop {
        let Some(r) = (match pending().get(dir) {
            Some(State::Waiting(r)) => Some(r.clone()),
            _ => None,
        }) else {
            return true;
        };
        let done = super::store::creds_of(own, dir, face).and_then(|creds| {
            let held = creds.lock()?;
            super::write_back(&creds, face, &held, &r)
        });
        let next = match done {
            Ok(super::store::Locked::Busy) => return false,
            Ok(super::store::Locked::Held(Ok(WriteBack::Written))) => {
                tracing::info!("[auth] 续期：号 {account} · 等写锁放开之后写回了");
                None
            }
            Ok(super::store::Locked::Held(Ok(WriteBack::Yielded(_)))) => {
                tracing::info!("[auth] 续期：号 {account} · 等写锁放开之后让位（盘上已是更新的）");
                None
            }
            // 盘读不出 · 句柄铸不成 · 拿锁出错 · 整份原子写没成：内存里那份不悄悄丢，记成放弃、下一次要令牌时照实报一次。
            Ok(super::store::Locked::Held(Err(Unusable::Unreadable(why)))) | Err(why) => {
                tracing::warn!(
                    "[auth] 续期：号 {account} · 等写锁放开之后写回失败 · 新令牌没写回 · 这个号可能要重新登录：{}",
                    why.logged()
                );
                Some(why)
            }
            // 盘上那份已经没有令牌（号被登出）：照盘说，不替它写回。
            Ok(super::store::Locked::Held(Err(Unusable::NotLoggedIn))) => {
                tracing::warn!(
                    "[auth] 续期：号 {account} · 等写锁放开之后盘上已没有登录信息，新令牌不写回"
                );
                None
            }
            // 读盘那一判（`now_of`）只交上面两种；多出来的一律当写回失败报，不当登出。
            Ok(super::store::Locked::Held(Err(other))) => {
                let why = other.said(account);
                tracing::warn!(
                    "[auth] 续期：号 {account} · 等写锁放开之后写回失败：{}",
                    why.logged()
                );
                Some(why)
            }
        };
        let mut g = pending();
        match g.get(dir) {
            Some(State::Waiting(now)) if same(now, &r) => {
                match next {
                    Some(why) => g.insert(dir.to_path_buf(), State::GaveUp(why)),
                    None => g.remove(dir),
                };
                return true;
            }
            Some(State::Waiting(_)) => {}
            _ => return true,
        }
    }
}

/// 续期锁放了之后：起一条等待线程写回 [`hold`] 登记的那一份（`hold` 回了 `true` 才调）。
pub(crate) fn wait_for(
    own: &crate::platform::fs::Own,
    dir: &Path,
    face: &LoginFace,
    account: &str,
) {
    let dir_of_failed = dir.to_path_buf();
    let (own, dir, face, account) = (own.clone(), dir.to_path_buf(), *face, account.to_string());
    let spawned = std::thread::Builder::new()
        .name("oauth-writeback".to_string())
        .spawn(move || wait_and_write(own, dir, face, account));
    if let Err(e) = spawned {
        tracing::warn!("[auth] 续期：等写锁的线程起不来：{e}");
        // 没人等写回 ⇒ 这一记放弃，下一次要令牌时照实报一次（不让那一份一直挂着）。
        give_up(
            &dir_of_failed,
            crate::common::said::Said::with_raw(copy_core::io_reason(e.kind()), &e),
        );
    }
}

/// 等待线程本体：先装耳朵再试一次（装好之前就放开了的也认得出）→ 事件里每来一批试一次 → 期限到再试最后一次。
fn wait_and_write(own: crate::platform::fs::Own, dir: PathBuf, face: LoginFace, account: String) {
    let try_once: Arc<dyn Fn() -> bool + Send + Sync> = {
        let (own, dir, account) = (own.clone(), dir.clone(), account.clone());
        Arc::new(move || attempt(&own, &dir, &face, &account))
    };
    // 文件锁那一形放开时不出文件事件：只盯凭据文件（那一家写完总会改它），到期那一下兜底再试。
    let dir_lock = face
        .write_lock
        .filter(|w| matches!(w, WriteLock::Mkdir(_)))
        .map(WriteLock::name);
    let watched: Vec<PathBuf> = [dir_lock, Some(face.creds_file)]
        .into_iter()
        .flatten()
        .map(|n| dir.join(n))
        .collect();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let on_event = Arc::clone(&try_once);
    let ears = crate::platform::watch_file::watch(
        &[(dir.clone(), false)],
        move |p| watched.iter().any(|w| w == p),
        "oauth-writeback-ears",
        move |_| {
            if on_event() {
                // 等写锁放开的线程已经到期走了（照实报了写回失败）
                tx.send(()).discard(Why::PeerGone);
            }
        },
    );
    if let Err(e) = &ears {
        tracing::warn!("[auth] 续期：号 {account} 的配置目录盯不上，只在期限到时再试一次：{e}");
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "续成了、写回在等那一家放整份写锁时那一次有界等待的期限（`LoginFace::write_wait_ms`，交给 `rx.recv_timeout(within)`）：锁一放由文件事件当场叫醒，到期只再试一次写…"
    )]
    let within = std::time::Duration::from_millis(face.write_wait_ms);
    #[expect(
        clippy::disallowed_methods,
        reason = "续期写回碰上那一家的整份写锁时那一次有界等待（`writeback::wait_and_write`）：新令牌先留在内存里照用，写锁目录被删 / 凭据文件被换的文件事件当场叫醒写回；一直没放开就要有个头，到期再试一次、照…"
    )]
    let done = try_once() || (ears.is_ok() && rx.recv_timeout(within).is_ok()) || try_once();
    drop(ears);
    if !done {
        give_up(
            &dir,
            crate::common::said::Said::from(copy_core::copy_text(
                "beOauth.writeback.timedOut",
                &[],
            )),
        );
        tracing::warn!(
            "[auth] 续期：号 {account} · 写锁一直没放开 · 新令牌没写回 · 这个号可能要重新登录"
        );
    }
}
