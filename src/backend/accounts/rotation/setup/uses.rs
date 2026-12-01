//! 配置编辑层那一侧：这台载入哪份（`rotation.json` 顶层的 `plan`）· 会话进哪个池子（会话的 `pool`：不轮换 · 本机池 · 自己一份）。
//! 载入只经这里（[`Setup::adopt`] · [`Setup::join`]：照那份文件此刻的版本；同一份再载入一次 ＝ 载入新版）· 起会话之前那一笔 [`preset`]。
//! 存取同 `rotation.json` 一处（[`RotationStore`]）。另住盯目录（[`watch_here`]）。

use crate::accounts::rotation::nodes::{self, Source};
use crate::accounts::rotation::rules::book::{self, Book};
use crate::accounts::rotation::{self, RotationStore};
use crate::common::said::Said;
use crate::platform::fs::Own;
use copy_core::copy_text;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// 数「在用」的会话数哪几种：都算（删不得那一判）· 只数本机池的（设置页「都载入新版」那一条：按钮交 `rotation-plan`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    All,
    Machine,
}

/// 照 `id` 那份判的会话（`older_than` ⇒ 只算载入的版本不是 `rev` 的）：本机池的（这台载入的是它）· 单人池载入的是它的（`which` 是 `All` 才算）。
pub fn in_use(book: &Book, id: &str, older_than: Option<&str>, which: Which) -> Vec<String> {
    let of = |c: &book::Copy| c.id == id && older_than.is_none_or(|r| c.rev != r);
    book.sessions
        .iter()
        .filter(|(_, s)| match &s.pool {
            Some(book::Join::Machine) => book.plan.as_deref().is_some_and(of),
            Some(book::Join::Own(o)) => which == Which::All && of(&o.copy),
            None => false,
        })
        .map(|(sid, _)| sid.clone())
        .collect()
}

/// 会话那一格要换成的（帧面递进来的）：进本机池 · 自己一份（照那份此刻的版本载入）。不轮换 ⇒ 缺。
pub use cmd_wire::accounts::rotation::RotJoin;

/// 选不成：自己一份那一份没了 · 读不懂 ⇒ 那一句；写不成 ⇒ 那一句。
#[derive(Debug)]
pub enum JoinFail {
    NoStrategy(Said),
    Io(Said),
}

/// 这台的配置那一侧：拿着这台那份 `rotation.json`（载入哪份 · 会话进哪个池子 · 起之前那一笔都写它）＋ 策略目录。
pub struct Setup {
    pub book: Arc<RotationStore>,
}

impl Setup {
    /// 跟着这份 `rotation.json`（策略目录在同一层家）。
    pub fn of(book: Arc<RotationStore>) -> Self {
        Self { book }
    }

    /// 本机策略目录（家推不出 ⇒ `None`）。
    pub fn dir(&self) -> Option<PathBuf> {
        self.book.path().and_then(super::shelf::dir_from)
    }

    /// 这台载入的那份（空 ⇒ 不轮换）。
    pub fn plan_id(&self) -> String {
        self.book
            .shared()
            .plan
            .as_ref()
            .map(|c| c.id.clone())
            .unwrap_or_default()
    }

    /// 帧面那一路的写口。
    pub fn change<R>(&self, own: &Own, f: impl FnOnce(&mut Book) -> R) -> Result<R, Said> {
        rotation::face_change(&self.book, own, f)
    }

    /// ★ 这台载入 `id` 那份此刻的版本（`None` ⇒ 不轮换）；载入的跟原来那份不一样 ⇒ 各池子的 memo 清掉（那是上一份记的）。
    /// 那份没了 · 读不懂 ⇒ 拒、原来那份照留。
    pub fn adopt(&self, own: &Own, id: Option<&str>) -> Result<(), Said> {
        let copy = match id {
            None => None,
            Some(id) => Some(super::copy_at(self.dir().as_deref(), id).ok_or_else(|| {
                Said::from(copy_text("beRotation.strategy.gone", &[("name", id)]))
            })?),
        };
        self.change(own, |b| {
            if b.plan.as_deref() != copy.as_ref() {
                for p in b.pools.values_mut() {
                    p.memo = None;
                }
                b.plan = copy.map(Arc::new);
            }
        })
    }

    /// ★ 这条会话进哪个池子（`None` ⇒ 不轮换）。自己一份 ⇒ 载入那份此刻的版本；跟它手上的副本不一样（换了一份 · 载入新版）⇒
    /// 它记的清掉，一样 ⇒ 照留。那一份没了 · 读不懂 ⇒ 拒、原样留。账本里没有这条 ⇒ `false`。
    pub fn join(&self, own: &Own, sid: &str, pool: Option<&RotJoin>) -> Result<bool, JoinFail> {
        let want = match pool {
            None => None,
            Some(RotJoin::Machine) => Some(book::Join::Machine),
            Some(RotJoin::Own(id)) => Some(book::Join::Own(book::OwnPool {
                copy: super::copy_at(self.dir().as_deref(), id).ok_or_else(|| {
                    JoinFail::NoStrategy(Said::from(copy_text(
                        "beRotation.strategy.gone",
                        &[("name", id)],
                    )))
                })?,
                note: book::PoolNote::default(),
            })),
        };
        self.change(own, |b| {
            let Some(s) = b.sessions.get_mut(sid) else {
                return false;
            };
            let same = matches!(
                (&s.pool, &want),
                (Some(book::Join::Own(had)), Some(book::Join::Own(new))) if had.copy == new.copy
            );
            if !same {
                s.pool = want;
            }
            true
        })
        .map_err(JoinFail::Io)
    }
}

/// 起之前那一笔：给定好的 `sid` 记一条（`rotate` ⇒ 进本机池；`--no-rotation` ⇒ 不轮换），会话一报到前界面就看得见它。
/// 面上的 `session-open` 与 ccm 的 `--no-rotation` 都走这一下。
pub fn preset(
    setup: &Setup,
    own: &Own,
    sid: &str,
    route: crate::agents::RouteId,
    rotate: bool,
    now: u64,
) -> Result<(), Said> {
    rotation::face_change(&setup.book, own, |b| {
        b.sessions.insert(
            sid.to_string(),
            book::Session {
                pool: rotate.then_some(book::Join::Machine),
                ..book::Session::fresh(route.id(), acct_core::BARE_ACCOUNT, now)
            },
        );
    })
}

/// 起之前那一笔、点了号的那一形：给定好的 `sid` 记一条、钉在点名的 `account` 上 —— 开会话的号 · 在用的号都是它，
/// 拖出来的先后第一格是它（[`pinned_on`](crate::accounts::rotation::rules::pinned_on) ⇒ 这条会话算钉住，留不留照 `decide::keeps`），进本机池。
/// 账本里已有这一条（恢复）⇒ 进哪个池子 · 先不用的 · 记录照留，只把开会话的号 · 在用的号与第一格换成它。
/// 会话真起来那一下中转照同一个号看见它 ⇒ `Book::saw` 不重写，钉照留。
pub fn preset_pinned(
    setup: &Setup,
    own: &Own,
    sid: &str,
    route: crate::agents::RouteId,
    account: &str,
    now: u64,
) -> Result<(), Said> {
    rotation::face_change(&setup.book, own, |b| b.pin(sid, route.id(), account, now))
}

/// 起不成：撤掉 [`preset`] 记的那一条（只撤还没换过号的；写不成只出声）。
pub fn forget_preset(setup: &Setup, own: &Own, sid: &str) {
    let r = rotation::face_change(&setup.book, own, |b| {
        if b.sessions.get(sid).is_some_and(|s| s.log.is_empty()) {
            b.sessions.remove(sid);
        }
    });
    if let Err(e) = r {
        tracing::warn!("[rotation] 撤不掉起之前记的那一条 {sid}：{}", e.logged());
    }
}

// ── 盯目录 ─────────────────────────────────────────────────────────────────

/// 盯账本所在的目录（只认账本底本 · 账本日志与额度账三个文件名）与策略目录：别的进程写了 ⇒ 重扫；策略文件变了 ⇒ 策略那一侧的节点。
/// 返回的那一份活着就一直盯。那两层目录不在就经写句柄建。
pub(crate) fn watch(own: &Own) -> Result<crate::platform::watch_file::Watching, String> {
    let no_home = || copy_text("beRotation.read.noHome", &[]);
    let root = own.root().ok_or_else(no_home)?;
    let sub = own.path(super::shelf::DIR_NAME).map_err(|e| e.said)?;
    let base = own.path(rotation::FILE_NAME).map_err(|e| e.said)?;
    own.ensure_dir(&root).map_err(|e| e.to_string())?;
    own.ensure_dir(&sub).map_err(|e| e.to_string())?;
    let dir = root.as_path().to_path_buf();
    let sdir = sub.as_path().to_path_buf();
    let base = base.as_path().to_path_buf();
    rotation::rescan(&base);
    let sdir_for = sdir.clone();
    let ledger = crate::accounts::quota::ledger::FILE_NAME;
    let ledger_at = crate::accounts::quota::ledger::path_under(&dir);
    crate::platform::watch_file::watch(
        &[(dir, false), (sdir.clone(), false)],
        move |p| {
            let name = p.file_name().and_then(|n| n.to_str());
            [rotation::FILE_NAME, rotation::JOURNAL_NAME, ledger]
                .iter()
                .any(|n| name == Some(n))
                || (p.parent() == Some(sdir_for.as_path())
                    && p.extension().and_then(|x| x.to_str()) == Some(super::shelf::EXT))
        },
        "rotation-watch",
        move |hit| {
            let named = |n: &str| {
                hit.iter()
                    .any(|p| p.file_name().and_then(|x| x.to_str()) == Some(n))
            };
            // 额度账被写了：此刻盘上那份是本进程自己落的（记那一笔时已发过读数节点）⇒ 不响；别的进程写的（CLI 的
            // quota-probe 等）· 本进程落之前当中有别人写过 ⇒ 发额度文件节点。
            if named(ledger) && !crate::accounts::quota::ledger::landed_here(&ledger_at) {
                nodes::emit(nodes::bus(), Source::QuotaFile, None);
            }
            if hit
                .iter()
                .any(|p| p.extension().and_then(|x| x.to_str()) == Some(super::shelf::EXT))
            {
                nodes::emit(nodes::bus(), Source::Strategies, None);
            }
            rotation::rescan(&base);
        },
    )
}

/// 常驻 / 流那一路的后端起来时调一次：盯这台的轮换账本与策略目录，进程活着就一直盯。盯不上只出声。
pub fn watch_here(own: &Own) {
    static HELD: Mutex<Option<crate::platform::watch_file::Watching>> = Mutex::new(None);
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some() {
        return;
    }
    match watch(own) {
        Ok(w) => *g = Some(w),
        Err(e) => {
            tracing::warn!("[rotation] 盯不上轮换账本：{e}（别处写的轮换要等面板重开才看得见）")
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/setup/uses_tests.rs"]
mod tests;
