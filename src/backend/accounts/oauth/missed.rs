//! **续不上那一下成了事实**：一个号续令牌没成 ⇒ 按它的配置目录记下（连同那一刻凭据文件的戳），
//! 换号那一侧问 [`missed`] 就知道它此刻接不接得上，不再每一发去续一次。
//!
//! - 端点不收刷新令牌 · 过期又没有刷新令牌 · 里面没有令牌 ⇒ [`Unrenewed::Manual`]（要重新登录）；
//!   没连上 · 回包读不懂 · 写不回 ⇒ [`Unrenewed::RetryAt`]（到点再试）；别的进程正在续（锁有人持着）· 那一家声明不归我方续的账号 0 不记。
//! - 凭据文件一动（重新登录了 · 那个号自己续过）⇒ 这一条不作数；续成了 ⇒ 删掉。
//! - 要重新登录的那几条另落一份盘（[`save`] · [`load`]，声明表 `LOGIN_REFUSED_FILE`）：后端重启不忘，凭据文件一动照样作废；
//!   一时没续上的只在进程内存里（同 [`super::writeback`]）。

use super::Unusable;
use crate::agents::LoginFace;
use crate::common::said::Said;
use crate::platform::fs::{Ro, Stamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 一时没续上之后隔多久再试（秒）。
const AGAIN_AFTER: u64 = 5 * 60;

/// 续不上之后那个号此刻的样子。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unrenewed {
    /// 要重新登录（需手动）。
    Manual,
    /// 一时没续上：到这一刻（unix 秒）再试。
    RetryAt(u64),
}

static MISSED: Mutex<BTreeMap<PathBuf, (Option<Stamp>, Unrenewed)>> = Mutex::new(BTreeMap::new());

fn book() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, (Option<Stamp>, Unrenewed)>> {
    MISSED.lock().unwrap_or_else(|e| e.into_inner())
}

/// 号目录 ⇒ 它那一份凭据文件（记账那几下顺手记下，落盘时照它核戳）。
static CREDS: Mutex<BTreeMap<PathBuf, PathBuf>> = Mutex::new(BTreeMap::new());

fn stamp(dir: &Path, face: &LoginFace) -> Option<Stamp> {
    Ro::stamp(&super::store::creds_path(dir, face))
}

/// 记账那两下（[`note`] · [`upstream_refused`]）先记下这个号那一份凭据文件在哪（落盘时照它核戳）。
/// 不在账本锁里拿：锁的先后只有一种（`CREDS` 先、`MISSED` 后，[`load`] · [`save`] 同）。
fn remember_creds(dir: &Path, face: &LoginFace) {
    CREDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(dir.to_path_buf(), super::store::creds_path(dir, face));
}

/// ★ 这个号此刻是不是续不上（唯一的问法）：记着、凭据文件没动过、（一时没续上的）还没到再试的时刻 ⇒ 那一条。
pub(crate) fn missed(dir: &Path, face: &LoginFace, now: u64) -> Option<Unrenewed> {
    let mut g = book();
    let (at, m) = *g.get(dir)?;
    let live = at == stamp(dir, face)
        && match m {
            Unrenewed::Manual => true,
            Unrenewed::RetryAt(t) => t > now,
        };
    if !live {
        g.remove(dir);
    }
    live.then_some(m)
}

/// 续了一次之后记账（[`super::access_token`] 唯一调）：成了 ⇒ 删；没成 ⇒ 记成哪一种。
pub(super) fn note(
    dir: &Path,
    face: &LoginFace,
    now: u64,
    r: &Result<creds_core::SecretKey, Unusable>,
) {
    let m = match r {
        // 不算那个号的事实的（[`Unusable::is_account_fact`]）不记，照实说过就算。
        Ok(_) => None,
        Err(u) if !u.is_account_fact() => None,
        Err(Unusable::Refused(_) | Unusable::Expired | Unusable::NotLoggedIn) => {
            Some(Unrenewed::Manual)
        }
        // 余下的（续期那一发没成 · 写不回 · 读不出）：一时的，过一阵再试。
        Err(_) => Some(Unrenewed::RetryAt(now.saturating_add(AGAIN_AFTER))),
    };
    remember_creds(dir, face);
    let mut g = book();
    match m {
        Some(m) => {
            g.insert(dir.to_path_buf(), (stamp(dir, face), m));
        }
        None if r.is_ok() => {
            g.remove(dir);
        }
        None => {}
    }
}

/// ★ 上游以令牌无效拒了这个号的一发（401）⇒ 记成要重新登录（同续令牌被拒，[`Unrenewed::Manual`]）；凭据文件一动就不作数。
/// 那一家声明不归我方续的账号 0 不记（同 [`note`] 那一侧：令牌归它自己续）。交回这一下是不是新记上的（之前没记着同一份凭据要重新登录）。
pub(crate) fn upstream_refused(dir: &Path, face: &LoginFace, when: super::When) -> bool {
    if super::left_to_itself(face, when) {
        return false;
    }
    remember_creds(dir, face);
    let at = stamp(dir, face);
    let before = book().insert(dir.to_path_buf(), (at, Unrenewed::Manual));
    before != Some((at, Unrenewed::Manual))
}

// ── 落盘 ────────────────────────────────────────────────────────────────────────

/// 盘上那一份：要重新登录的号一条一个。
#[derive(Debug, Default, Serialize, Deserialize)]
struct Refused {
    #[serde(default)]
    accounts: Vec<RefusedRow>,
}

/// 一条：配置目录 · 它那一份凭据文件 · 记下那一刻那份文件的戳（改动时刻的秒 · 纳秒 · 长度 · 节点号；读不到 ⇒ 缺）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RefusedRow {
    dir: PathBuf,
    creds: PathBuf,
    stamp: Option<[u64; 4]>,
}

impl RefusedRow {
    /// 凭据文件还是记下那一刻那一份（戳对得上）。
    fn holds(&self) -> bool {
        packed(Ro::stamp(&self.creds)) == self.stamp
    }
}

/// 状态（读不懂不覆盖；落点 · 版本 · 读上限照表）。
const DOC: crate::common::own_state::Doc<Refused> =
    crate::common::own_state::Doc::of(&relay_route_core::LOGIN_REFUSED_FILE);

/// 落点所在的那一层（数据目录底下的账号库目录）。
const LIBRARY_DIR: &str = relay_route_core::file_name_of(relay_route_core::ACCOUNTS_DIR_REL);

/// 落点的文件名。
const NAME: &str = relay_route_core::file_name_of(relay_route_core::LOGIN_REFUSED_FILE.row.rel);

/// 数据目录 `data` 底下那一份的路径（唯一拼法）。
pub(crate) fn path_under(data: &Path) -> PathBuf {
    data.join(LIBRARY_DIR).join(NAME)
}

fn packed(s: Option<Stamp>) -> Option<[u64; 4]> {
    let (t, len, node) = s?;
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some([d.as_secs(), u64::from(d.subsec_nanos()), len, node])
}

fn unpacked(p: Option<[u64; 4]>) -> Option<Stamp> {
    let [secs, nanos, len, node] = p?;
    let t = std::time::UNIX_EPOCH
        .checked_add(std::time::Duration::new(secs, u32::try_from(nanos).ok()?))?;
    Some((t, len, node))
}

/// ★ 照盘上那一份并进进程里那一本（已有的不盖；凭据文件已动过的那几条不并）。不在 ⇒ 什么都不并；读不懂 ⇒ 照没有、那一句进日志。
pub(crate) fn load(path: &Path) {
    let rows = match DOC.read(path) {
        crate::common::own_state::Read::Present(r) => r.accounts,
        crate::common::own_state::Read::Absent => return,
        crate::common::own_state::Read::Unreadable(e) => {
            tracing::warn!("[auth] 需登录那一份读不懂，照没有：{}", e.logged());
            return;
        }
    };
    let mut where_ = CREDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut g = book();
    for r in rows.into_iter().filter(RefusedRow::holds) {
        where_.entry(r.dir.clone()).or_insert(r.creds);
        g.entry(r.dir)
            .or_insert((unpacked(r.stamp), Unrenewed::Manual));
    }
}

/// ★ 把进程里要重新登录的那几条存进数据目录底下那一份（锁里读盘 → 并上 → 剪掉凭据已动过的 → 整份写）。
/// 写不成只出声：这一记照旧在进程里作数。
pub(crate) fn save(own: &crate::platform::fs::Own) {
    if let Err(e) = save_or(own) {
        tracing::warn!(
            "[auth] 需登录那一记没落盘（进程里照旧作数）：{}",
            e.logged()
        );
    }
}

fn save_or(own: &crate::platform::fs::Own) -> Result<(), Said> {
    let data = own
        .root()
        .ok_or_else(|| Said::from(copy_core::copy_text("beOwnState.path.noHome", &[])))?;
    let dir = data.join(LIBRARY_DIR)?;
    for d in [&data, &dir] {
        own.ensure_dir(d).map_err(|e| {
            Said::from(copy_core::io_reason(e.kind())).and_raw(Some(&e.to_string()))
        })?;
    }
    let held = own.lock(&dir)?;
    let mut rows: BTreeMap<PathBuf, RefusedRow> = match DOC.read(&path_under(data.as_path())) {
        crate::common::own_state::Read::Present(r) => {
            r.accounts.into_iter().map(|r| (r.dir.clone(), r)).collect()
        }
        crate::common::own_state::Read::Absent => BTreeMap::new(),
        crate::common::own_state::Read::Unreadable(e) => return Err(e),
    };
    {
        let where_ = CREDS.lock().unwrap_or_else(|e| e.into_inner());
        let g = book();
        for (d, (at, m)) in g.iter() {
            match (m, where_.get(d)) {
                (Unrenewed::Manual, Some(creds)) => {
                    let row = RefusedRow {
                        dir: d.clone(),
                        creds: creds.clone(),
                        stamp: packed(*at),
                    };
                    // 进程里那一条的戳已对不上（凭据动过）⇒ 不拿它盖盘上别的进程刚记的那一条。
                    if row.holds() {
                        rows.insert(d.clone(), row);
                    }
                }
                // 进程里记成一时没续上 ⇒ 不再是要重新登录。
                (Unrenewed::RetryAt(_), _) => {
                    rows.remove(d);
                }
                _ => {}
            }
        }
    }
    // 凭据文件已动过（重新登录了 · 续成了）的那几条剪掉。
    let doc = Refused {
        accounts: rows.into_values().filter(RefusedRow::holds).collect(),
    };
    DOC.write(own, &dir, &held, &doc)
}
