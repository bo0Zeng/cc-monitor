//! 轮换账本：这台载入的那份策略副本（`plan`；空 ⇒ 本机池不轮换）· 每家一个本机池跨判记的（`pools.<家>`：
//! 策略交的 memo）· 每个会话（在用哪个号 · 进哪个池子 `pool`（不轮换 · 本机池 · 自己一份：副本 ＋ 它记的）·
//! 会话侧的临时动作（拖出来的顺序 · 先不用的号）· 上一次自愿换的时刻 · 换号记录）。会话属于哪个池子只问 [`Book::pool_of`]。
//! 盘上策略副本按内容只存一份（顶层 `copies`，键见 [`key_of`]），`plan` 与自己一份只写键；内存里副本照值挂在原处。
//! [`Book::saw`] 记新会话 · [`Session::push_log`] 记换号 · [`Book::changes`] / [`Book::apply`] 是追加日志里那一行的改动（账本型的 `Fold`）。
//! 旧版 ⇒ 这一版只在升级步 [`v4_to_v5`] · [`v5_to_v6`] · [`v6_to_v7`]（纯）；版本那一格归读写口（声明 `relay_route_core::ROTATION_FILE`）。

/// 换号记录（盘上那一份 · `rotation-view` 带的同一形）：线上形住 `cmd-wire`。
pub use cmd_wire::accounts::rotation::{
    RotLog as Log, RotLogCause as Cause, RotSaw as Saw, RotSawAcct as SawAcct, RotSawWin as SawWin,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// 换号记录每个会话至多几条。
pub(crate) const LOG_KEPT: usize = 50;

/// 读那一侧取换号记录（纯，盘上那一份不动；`rotation-view` 的 `limit` · `sawChanged` 交进来）：
/// `limit` 缺 ⇒ 整份；给了 ⇒ 最近那几条，先后照旧。`changed` ⇒ 交出去的头一条 `saw` 整份，往后每条
/// 只留跟交出去的前一条同号那一项不一样的号；前一条没有 `saw`、或前一条有的号这一条没了（省掉会读成「没变」）⇒ 这一条整份。
pub fn log_tail(log: &[Log], limit: Option<usize>, changed: bool) -> Vec<Log> {
    let from = limit.map_or(0, |n| log.len().saturating_sub(n));
    let mut out = log[from..].to_vec();
    if changed {
        // 从后往前：比的那一条（前一条）还没被省过。
        for i in (1..out.len()).rev() {
            let (before, here) = out.split_at_mut(i);
            let (Some(prev), Some(now)) = (before[i - 1].saw.as_ref(), here[0].saw.as_mut()) else {
                continue;
            };
            let gone = prev
                .accounts
                .iter()
                .any(|p| !now.accounts.iter().any(|a| a.id == p.id));
            if !gone {
                now.accounts.retain(|a| !prev.accounts.contains(a));
            }
        }
    }
    out
}

/// 截过的那一段怎么说（`rotation-view` 的 `logPage`）：`limit` 缺 ⇒ 缺；`exact` ＝ 没到 [`LOG_KEPT`]；
/// `next` ＝ 往更早续时交的 `limit`（上限加一页、上限 0 当一条，至多 `total`），已到最早那条 ⇒ 空。
pub fn log_page(
    log: &[Log],
    limit: Option<u64>,
) -> Option<cmd_wire::accounts::rotation::RotLogPage> {
    let n = limit?;
    let total = log.len() as u64;
    Some(cmd_wire::accounts::rotation::RotLogPage {
        total,
        exact: log.len() < LOG_KEPT,
        next: (n < total).then(|| n.saturating_add(n.max(1)).min(total)),
    })
}

/// 整份账本（盘上那一形见 [`Disk`]）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(try_from = "Disk", into = "Disk")]
pub struct Book {
    /// 这台载入的那份（载入之后文件再改也不跟，再载入一次才换）；空 ⇒ 这台不轮换。内存里共用一份。
    pub plan: Option<Arc<Copy>>,
    /// 每家一个池子跨判记的（键是那一家的路由名）。
    pub pools: BTreeMap<String, PoolNote>,
    pub sessions: BTreeMap<String, Session>,
    /// 认得的副本（键 ⇒ 副本）：底本 `copies` 里的 ＋ 追加日志里添的；只为解改动里的键，不算进相等。
    known: BTreeMap<String, Arc<Copy>>,
}

/// 相等只看账本本身（认得的副本表不算）。
impl PartialEq for Book {
    fn eq(&self, o: &Self) -> bool {
        self.plan == o.plan && self.pools == o.pools && self.sessions == o.sessions
    }
}

/// 盘上那一形：副本按内容只存一份在 `copies`，`plan` 与自己一份只写键。
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Disk {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    copies: BTreeMap<String, Copy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pools: BTreeMap<String, PoolNote>,
    #[serde(default)]
    sessions: BTreeMap<String, Session<String>>,
}

/// ★ 一份副本在 `copies` 里的键：整份副本 JSON 的 FNV-1a 64（16 位十六进制）。内容一样 ⇒ 键一样（同一份同一版就是）。
pub fn key_of(c: &Copy) -> String {
    let bytes = serde_json::to_vec(c).unwrap_or_default();
    format!("{:016x}", cmd_wire::fnv::fnv1a64(&bytes))
}

impl From<Book> for Disk {
    fn from(b: Book) -> Self {
        let mut copies = BTreeMap::new();
        let mut keep = |c: &Copy| {
            let k = key_of(c);
            copies.entry(k.clone()).or_insert_with(|| c.clone());
            k
        };
        let plan = b.plan.as_deref().map(&mut keep);
        let sessions = b
            .sessions
            .iter()
            .map(|(sid, s)| (sid.clone(), s.keyed(&mut keep)))
            .collect();
        Disk {
            copies,
            plan,
            pools: b.pools,
            sessions,
        }
    }
}

impl TryFrom<Disk> for Book {
    type Error = String;
    fn try_from(d: Disk) -> Result<Self, String> {
        let known: BTreeMap<String, Arc<Copy>> = d
            .copies
            .into_iter()
            .map(|(k, c)| (k, Arc::new(c)))
            .collect();
        let find = |k: &str| {
            known
                .get(k)
                .map(|c| Copy::clone(c))
                .ok_or_else(|| format!("copy `{k}` is not in `copies`"))
        };
        let plan = d.plan.as_deref().map(find).transpose()?.map(Arc::new);
        let sessions = d
            .sessions
            .into_iter()
            .map(|(sid, s)| Ok((sid, s.resolved(&find)?)))
            .collect::<Result<_, String>>()?;
        Ok(Book {
            plan,
            pools: d.pools,
            sessions,
            known,
        })
    }
}

/// 一个池子跨判记的：策略上一判交的 memo（原样存、下一判原样交回）。约的叫醒只在调度进程里作数，不落盘。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PoolNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<Value>,
}

/// 两份账本之间的一条改动（追加日志里一行带几条；[`Book::changes`] 列 · [`Book::apply`] 照它改）。
/// 副本在改动里只写键（[`key_of`]）；头一回被引用的副本先有一条 [`Change::Copy`]。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// 添一份副本（之后的改动照键引用它）。
    Copy(Copy),
    /// 一条会话换成这一份（`is` 空 ⇒ 删掉）。
    Session {
        sid: String,
        #[serde(default)]
        is: Option<Session<String>>,
    },
    /// 几条会话只是看见时刻变了：会话号 ⇒ 时刻。
    Seen(BTreeMap<String, u64>),
    /// 各池子记的整份。
    Pools(BTreeMap<String, PoolNote>),
    /// 载入的那份的键（空 ⇒ 不轮换）。
    Strategy(Option<String>),
}

impl PoolNote {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// 一条会话进哪个池子（不轮换 ⇒ [`Session::pool`] 缺）：本机池 · 自己一份（只有它一个成员的池子）。
/// `C` 是副本那一格：内存里照值（[`Copy`]），盘上 · 改动里是键（`String`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Join<C = Copy> {
    Machine,
    Own(OwnPool<C>),
}

/// 自己一份：它载入的那份副本（之后文件再改也不跟，再选一次同一份才换）· 这个单人池跨判记的（随这一条存，换一份 · 载入新版清掉）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnPool<C = Copy> {
    pub copy: C,
    #[serde(default, skip_serializing_if = "PoolNote::is_empty")]
    pub note: PoolNote,
}

/// 一个池子是哪一个：本机池（这一家）· 单人池（那一条会话）。判 · 缓存 · 记的都照它分。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PoolId {
    Machine(String),
    Own(String),
}

/// 一个会话（`C` 同 [`Join`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Session<C = Copy> {
    pub agent: String,
    /// 起会话的号（路由第 2 段）。
    pub start: String,
    pub current: String,
    pub since: u64,
    #[serde(default)]
    pub seen: u64,
    /// 上一次自愿换的时刻（没有 ⇒ 空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_voluntary: Option<u64>,
    /// 进哪个池子（缺 ⇒ 不轮换：只用在用的号，不由策略分）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool: Option<Join<C>>,
    /// 用户拖出来的「接下来先用谁」。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temp: Vec<String>,
    /// 这个会话先不用的号（会话侧的临时动作：策略不变，会话没了就没了）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<Log>,
}

/// 一份策略的副本：哪份文件 · 那时的内容版本 · 代码 · 设置 · 时区。`form` 原样存（本层不认，配置编辑层照它画）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Copy {
    pub id: String,
    pub rev: String,
    /// 代码那一段，前面垫着空行（报第几行时与文件对得上）。
    pub code: String,
    pub settings: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tz: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) time_varying: bool,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub(crate) form: Value,
}

/// 「看见」的时刻隔多久才刷新一次（秒）。
pub const SEEN_REFRESH: u64 = 86_400;
/// 会话多久没被看见就从账本里清掉（秒）：取声明表轮换底本那一行的保留格（按条龄）。
pub(crate) const DROP_AFTER: u64 = match relay_route_core::ROTATION_FILE.row.retain {
    relay_route_core::Retain::EntryAge { ms } => ms / 1000,
    _ => panic!("轮换底本那一行的保留要写成按条龄"),
};

impl Session {
    /// 一个新会话：从开会话用的号起，进本机池。
    pub fn fresh(agent: &str, start: &str, now: u64) -> Self {
        Self {
            agent: agent.to_string(),
            start: start.to_string(),
            current: start.to_string(),
            since: now,
            seen: now,
            last_voluntary: None,
            pool: Some(Join::Machine),
            temp: Vec::new(),
            off: Vec::new(),
            log: Vec::new(),
        }
    }

    /// 最后一次看见它的时刻（没记过 ⇒ 按 `since`）。
    pub fn last_seen(&self) -> u64 {
        self.seen.max(self.since)
    }

    /// 记一条换号（至多留 [`LOG_KEPT`] 条，最早的先丢）。
    pub fn push_log(&mut self, l: Log) {
        self.log.push(l);
        let n = self.log.len();
        if n > LOG_KEPT {
            self.log.drain(..n - LOG_KEPT);
        }
    }

    /// 盘上那一形：自己一份的副本换成键（`key` 交键，顺手记下那份副本）。
    fn keyed(&self, key: &mut impl FnMut(&Copy) -> String) -> Session<String> {
        let pool = self.pool.as_ref().map(|j| match j {
            Join::Machine => Join::Machine,
            Join::Own(o) => Join::Own(OwnPool {
                copy: key(&o.copy),
                note: o.note.clone(),
            }),
        });
        self.with_pool(pool)
    }

    /// 除了看见时刻，跟 `o` 一样。
    fn same_but_seen(&self, o: &Session) -> bool {
        self.seen != o.seen
            && Session {
                seen: o.seen,
                ..self.clone()
            } == *o
    }
}

impl<C> Session<C> {
    /// 同一条会话，池子那一格换成 `pool`。
    fn with_pool<D>(&self, pool: Option<Join<D>>) -> Session<D> {
        Session {
            agent: self.agent.clone(),
            start: self.start.clone(),
            current: self.current.clone(),
            since: self.since,
            seen: self.seen,
            last_voluntary: self.last_voluntary,
            pool,
            temp: self.temp.clone(),
            off: self.off.clone(),
            log: self.log.clone(),
        }
    }
}

impl Session<String> {
    /// 照键找回副本（`find` 找不到 ⇒ 那一句）。
    fn resolved(&self, find: &impl Fn(&str) -> Result<Copy, String>) -> Result<Session, String> {
        let pool = match &self.pool {
            None => None,
            Some(Join::Machine) => Some(Join::Machine),
            Some(Join::Own(o)) => Some(Join::Own(OwnPool {
                copy: find(&o.copy)?,
                note: o.note.clone(),
            })),
        };
        Ok(self.with_pool(pool))
    }
}

impl crate::common::own_state::Fold for Book {
    type Change = Change;
    fn apply(&mut self, c: Change) {
        Book::apply(self, c)
    }
}

impl Book {
    /// ★ `before` ⇒ `after` 改了哪几条（没变 ⇒ 空）：删了的会话各一条（`is` 空）· 头一回被引用的副本各一条（排在引用它的前面）·
    /// 改到的会话各一条（副本只写键）· 只差看见时刻的那几条并成一条 `seen` · 池子记的变了一条 · 载入的那份变了一条。
    /// `before` 照这几条逐条 [`Book::apply`] 之后等于 `after`（`before` 是读回来的那一份：它引用的副本都认得）。
    pub fn changes(before: &Book, after: &Book) -> Vec<Change> {
        let mut out: Vec<Change> = before
            .sessions
            .keys()
            .filter(|sid| !after.sessions.contains_key(*sid))
            .map(|sid| Change::Session {
                sid: sid.clone(),
                is: None,
            })
            .collect();
        // 前一份里有人引用的副本的键：用到了才算一次。
        let mut referenced: Option<std::collections::BTreeSet<String>> = None;
        let mut adds = vec![];
        let mut key = |c: &Copy, had: bool, adds: &mut Vec<Change>| {
            let k = key_of(c);
            if !had
                && referenced
                    .get_or_insert_with(|| before.referenced_keys())
                    .insert(k.clone())
            {
                adds.push(Change::Copy(c.clone()));
            }
            k
        };
        let mut set = vec![];
        let mut seen = BTreeMap::new();
        for (sid, s) in &after.sessions {
            let was = before.sessions.get(sid);
            if was == Some(s) {
                continue;
            }
            if was.is_some_and(|w| w.same_but_seen(s)) {
                seen.insert(sid.clone(), s.seen);
                continue;
            }
            let had = was.and_then(|w| match &w.pool {
                Some(Join::Own(o)) => Some(&o.copy),
                _ => None,
            });
            let is = s.keyed(&mut |c| key(c, had == Some(c), &mut adds));
            set.push(Change::Session {
                sid: sid.clone(),
                is: Some(is),
            });
        }
        let strategy = (before.plan != after.plan)
            .then(|| Change::Strategy(after.plan.as_deref().map(|c| key(c, false, &mut adds))));
        out.extend(adds);
        out.extend(set);
        if !seen.is_empty() {
            out.push(Change::Seen(seen));
        }
        if before.pools != after.pools {
            out.push(Change::Pools(after.pools.clone()));
        }
        out.extend(strategy);
        out
    }

    /// 这一份引用着的副本的键（`plan` · 各自己一份）。
    fn referenced_keys(&self) -> std::collections::BTreeSet<String> {
        self.plan
            .as_deref()
            .into_iter()
            .chain(self.sessions.values().filter_map(|s| match &s.pool {
                Some(Join::Own(o)) => Some(&o.copy),
                _ => None,
            }))
            .map(key_of)
            .collect()
    }

    /// 照键找副本：认得的表里 · 再不然这一份此刻引用着的（照内容算键）。
    fn find_copy(&self, k: &str) -> Option<Copy> {
        if let Some(c) = self.known.get(k) {
            return Some(Copy::clone(c));
        }
        self.plan
            .as_deref()
            .into_iter()
            .chain(self.sessions.values().filter_map(|s| match &s.pool {
                Some(Join::Own(o)) => Some(&o.copy),
                _ => None,
            }))
            .find(|c| key_of(c) == k)
            .cloned()
    }

    /// 照一条改动改这一份。键找不到副本（不该有：引用之前总先添）⇒ 那一格当没有、打一条运行日志。
    pub fn apply(&mut self, c: Change) {
        let lost = |k: &str| tracing::warn!("[rotation] 改动里的副本 {k} 找不到，当没有");
        match c {
            Change::Copy(c) => {
                self.known.insert(key_of(&c), Arc::new(c));
            }
            Change::Session { sid, is: Some(s) } => {
                let s = s
                    .resolved(&|k| self.find_copy(k).ok_or_else(|| k.to_string()))
                    .unwrap_or_else(|k| {
                        lost(&k);
                        s.with_pool(None)
                    });
                self.sessions.insert(sid, s);
            }
            Change::Session { sid, is: None } => {
                self.sessions.remove(&sid);
            }
            Change::Seen(m) => {
                for (sid, at) in m {
                    if let Some(s) = self.sessions.get_mut(&sid) {
                        s.seen = at;
                    }
                }
            }
            Change::Pools(p) => self.pools = p,
            Change::Strategy(k) => {
                self.plan = k.and_then(|k| {
                    let c = self.find_copy(&k);
                    if c.is_none() {
                        lost(&k);
                    }
                    c.map(Arc::new)
                });
            }
        }
    }

    /// 会话 `s` 此刻照哪份判：进本机池 ⇒ 这台载入的那一份（没载入 ⇒ 不轮换）；自己一份 ⇒ 它载入的副本；不轮换 ⇒ 缺。
    pub fn plan_for<'a>(&'a self, s: &'a Session) -> Option<&'a Copy> {
        match &s.pool {
            Some(Join::Machine) => self.plan.as_deref(),
            Some(Join::Own(o)) => Some(&o.copy),
            None => None,
        }
    }

    /// ★ 会话 `sid` 在哪个池子里判（唯一一处）：本机池（这台载入了一份）⇒ 它那一家的本机池；自己一份 ⇒ 它自己的单人池；否则不轮换。
    pub fn pool_of(&self, sid: &str) -> Option<PoolId> {
        let s = self.sessions.get(sid)?;
        self.plan_for(s)?;
        Some(match &s.pool {
            Some(Join::Own(_)) => PoolId::Own(sid.to_string()),
            _ => PoolId::Machine(s.agent.clone()),
        })
    }

    /// 那个池子照哪份判（本机池 ⇒ `plan`；单人池 ⇒ 那一条的副本；那一条已不是自己一份 ⇒ 缺）。
    pub fn plan_of(&self, id: &PoolId) -> Option<&Copy> {
        match id {
            PoolId::Machine(_) => self.plan.as_deref(),
            PoolId::Own(sid) => match &self.sessions.get(sid)?.pool {
                Some(Join::Own(o)) => Some(&o.copy),
                _ => None,
            },
        }
    }

    /// 那个池子是哪一家的（本机池 ⇒ 它的键；单人池 ⇒ 那一条的家；那一条没了 ⇒ 空串）。
    pub fn agent_of(&self, id: &PoolId) -> String {
        match id {
            PoolId::Machine(agent) => agent.clone(),
            PoolId::Own(sid) => self
                .sessions
                .get(sid)
                .map(|s| s.agent.clone())
                .unwrap_or_default(),
        }
    }

    /// 那个池子跨判记的（没记过 ⇒ 缺）。
    pub fn note(&self, id: &PoolId) -> Option<&PoolNote> {
        match id {
            PoolId::Machine(agent) => self.pools.get(agent),
            PoolId::Own(sid) => match &self.sessions.get(sid)?.pool {
                Some(Join::Own(o)) => Some(&o.note),
                _ => None,
            },
        }
    }

    /// 那个池子跨判记的那一格，改得动（本机池没记过 ⇒ 记一格空的；单人池那一条已不是自己一份 ⇒ 缺）。
    pub fn note_mut(&mut self, id: &PoolId) -> Option<&mut PoolNote> {
        match id {
            PoolId::Machine(agent) => Some(self.pools.entry(agent.clone()).or_default()),
            PoolId::Own(sid) => match &mut self.sessions.get_mut(sid)?.pool {
                Some(Join::Own(o)) => Some(&mut o.note),
                _ => None,
            },
        }
    }

    /// 把那个池子记的换回 `note`（`None` ⇒ 本机池那一格删掉、单人池清空）：撤回一笔换号用。
    pub fn set_note(&mut self, id: &PoolId, note: Option<PoolNote>) {
        match (id, note) {
            (PoolId::Machine(agent), None) => {
                self.pools.remove(agent);
            }
            (_, note) => {
                if let Some(n) = self.note_mut(id) {
                    *n = note.unwrap_or_default();
                }
            }
        }
    }

    /// ★ 钉在点名的 `account` 上（唯一的钉法；起之前那一笔 `setup::uses::preset_pinned` · 中转首见按来处绑号那一下 `Hop::pin_new` 都经它）：
    /// 没有这一条 ⇒ 照它新记一条（进本机池）；开会话的号 · 在用的号是它、拖出来的先后第一格是它（[`super::pinned_on`] ⇒ 算钉住）。
    /// 已有这一条（恢复）⇒ 进哪个池子 · 先不用的 · 记录照留，只换开会话的号 · 在用的号与第一格。
    pub fn pin(&mut self, sid: &str, agent: &str, account: &str, now: u64) {
        let s = self
            .sessions
            .entry(sid.to_string())
            .or_insert_with(|| Session::fresh(agent, account, now));
        if s.current != account {
            s.current = account.to_string();
            s.since = now;
        }
        s.agent = agent.to_string();
        s.start = account.to_string();
        s.seen = now;
        s.temp.retain(|a| a != account);
        s.temp.insert(0, account.to_string());
    }

    /// 〔继承表〕轮换那一格：中转第一次看见这个会话 ⇒ 记下（`rotate` ⇒ 进本机池，不看起它的那条会话进没进；假 ⇒ 不轮换：起会话那一刻钉了号）；会话换了开它的号 ⇒ 在用的号 · 临时动作 · 上一次自愿换清掉（进哪个池子照留）。
    /// 每天头一次看见已知的会话 ⇒ 刷新「看见」的时刻；新会话被看见时顺手清旧会话。改了 ⇒ `true`。
    pub fn saw(&mut self, sid: &str, agent: &str, start: &str, rotate: bool, now: u64) -> bool {
        match self.sessions.get_mut(sid) {
            None => {
                self.drop_stale(now);
                self.sessions.insert(
                    sid.to_string(),
                    Session {
                        pool: rotate.then_some(Join::Machine),
                        ..Session::fresh(agent, start, now)
                    },
                );
                true
            }
            Some(s) if s.start != start || s.agent != agent => {
                s.agent = agent.to_string();
                s.start = start.to_string();
                s.current = start.to_string();
                s.since = now;
                s.seen = now;
                s.last_voluntary = None;
                s.temp.clear();
                s.off.clear();
                true
            }
            Some(s) if now.saturating_sub(s.last_seen()) >= SEEN_REFRESH => {
                s.seen = now;
                true
            }
            Some(_) => false,
        }
    }

    /// 清旧会话：超过 [`DROP_AFTER`] 没被看见 ⇒ 删，换过号 · 拖过顺序 · 去掉过号的也一样（再来一发照新会话记回来）。
    /// 账本因此只装近来的会话：换号记录每会话至多 [`LOG_KEPT`] 条，整份不随用的日子越积越大。
    pub(crate) fn drop_stale(&mut self, now: u64) -> usize {
        let before = self.sessions.len();
        self.sessions
            .retain(|_, s| now.saturating_sub(s.last_seen()) <= DROP_AFTER);
        before - self.sessions.len()
    }
}

/// ★ 升级步：第四版原文 ⇒ 第五版原文（纯，只记一行日志；读口照它读、常驻起来时照它写回一次）。
/// `plan` 取 `forNew` 那份在 `copies` 里最近载入的那一版（后到在用的号的那条会话载入的；同时到的照键大的）；
/// `forNew` 空 · 账本里没有那份的副本 ⇒ 空（这台不轮换）。会话的 `uses` 是 `forNew` 那一份（或账本里没有它的副本）⇒ 本机池，
/// 是别的一份 ⇒ 自己一份（副本照它载入的那一版，它记的从零起）；`copies` · `forNew` 与会话上的
/// `memo` · `wake` 丢掉（那是每会话各判时记的，池子从零起）；换号记录照留，记录上只带 5 小时窗的事实摘要丢掉。
pub fn v4_to_v5(mut v: Value) -> Result<Value, crate::common::said::Said> {
    // 形状不对的原样交回：读成第五版那一下照形状报读不懂。
    let Some(top) = v.as_object_mut() else {
        return Ok(v);
    };
    let copies = top.remove("copies").unwrap_or(Value::Null);
    let for_new = top
        .remove("forNew")
        .and_then(|f| f.as_str().map(str::to_string))
        .unwrap_or_default();
    let mut newest: Option<(u64, String)> = None;
    if let Some(sessions) = top.get_mut("sessions").and_then(Value::as_object_mut) {
        for s in sessions.values_mut() {
            let Some(s) = s.as_object_mut() else {
                continue;
            };
            let uses = s.remove("uses");
            s.remove("memo");
            s.remove("wake");
            // 第四版换号记录上的事实摘要只带 5 小时窗（`used5h` …），第五版每号每窗：旧摘要还原不出窗长与态，丢掉。
            for l in s
                .get_mut("log")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(l) = l.as_object_mut() {
                    l.remove("saw");
                }
            }
            let key = uses.as_ref().and_then(Value::as_str).map(str::to_string);
            // 载入的是 `forNew` 那一份（或账本里没有它的副本）⇒ 本机池；是别的一份 ⇒ 自己一份，副本照它载入的那一版。
            let loaded = key.as_ref().and_then(|k| copies.get(k));
            let own =
                loaded.filter(|c| c.get("id").and_then(Value::as_str) != Some(for_new.as_str()));
            match (&key, own) {
                (None, _) => {}
                (Some(_), Some(c)) => {
                    s.insert("pool".into(), serde_json::json!({"own": {"copy": c}}));
                }
                (Some(_), None) => {
                    s.insert("pool".into(), Value::String("machine".into()));
                }
            }
            let of_plan = key.filter(|k| {
                !for_new.is_empty()
                    && copies
                        .get(k)
                        .and_then(|c| c.get("id"))
                        .and_then(Value::as_str)
                        == Some(for_new.as_str())
            });
            if let Some(k) = of_plan {
                let since = s.get("since").and_then(Value::as_u64).unwrap_or(0);
                if newest.as_ref().is_none_or(|(t, n)| (since, &k) > (*t, n)) {
                    newest = Some((since, k));
                }
            }
        }
    }
    match newest.and_then(|(_, k)| copies.get(&k).cloned()) {
        Some(c) => {
            top.insert("plan".into(), c);
        }
        None if !for_new.is_empty() => tracing::warn!(
            "[rotation] 第四版的 forNew「{for_new}」在账本里没有副本：升级成第五版后这台不轮换，载入一份才轮换"
        ),
        None => {}
    }
    Ok(v)
}

/// ★ 升级步：第五版原文 ⇒ 第六版原文（纯）。各本机池与自己一份记的 `wake` · `last` 丢掉（约的叫醒只在调度进程里作数）；
/// `gen` 缺 ⇒ 0；别的原样。
pub fn v5_to_v6(mut v: Value) -> Result<Value, crate::common::said::Said> {
    let drop_clock = |n: &mut Value| {
        if let Some(n) = n.as_object_mut() {
            n.remove("wake");
            n.remove("last");
        }
    };
    if let Some(pools) = v.get_mut("pools").and_then(Value::as_object_mut) {
        pools.values_mut().for_each(drop_clock);
    }
    if let Some(sessions) = v.get_mut("sessions").and_then(Value::as_object_mut) {
        for s in sessions.values_mut() {
            if let Some(n) = s.pointer_mut("/pool/own/note") {
                drop_clock(n);
            }
        }
    }
    Ok(v)
}

/// ★ 升级步：第六版原文 ⇒ 第七版原文（纯）。`plan` 与各会话 `pool.own.copy` 里的整份副本搬进顶层 `copies`
/// （键照 [`key_of`]，内容一样的只一份），原处换成键；`gen` 丢掉；别的原样。读不成副本的那一格原样留（读成这一版那一下照形状报读不懂）。
pub fn v6_to_v7(mut v: Value) -> Result<Value, crate::common::said::Said> {
    let Some(top) = v.as_object_mut() else {
        return Ok(v);
    };
    top.remove("gen");
    let mut copies = serde_json::Map::new();
    let mut keyed = |c: Value| match serde_json::from_value::<Copy>(c.clone()) {
        Ok(copy) => {
            let k = key_of(&copy);
            copies
                .entry(k.clone())
                .or_insert_with(|| serde_json::to_value(&copy).unwrap_or(c));
            Value::String(k)
        }
        Err(_) => c,
    };
    if let Some(p) = top.remove("plan") {
        if !p.is_null() {
            top.insert("plan".into(), keyed(p));
        }
    }
    if let Some(sessions) = top.get_mut("sessions").and_then(Value::as_object_mut) {
        for s in sessions.values_mut() {
            if let Some(c) = s.pointer_mut("/pool/own/copy") {
                *c = keyed(c.take());
            }
        }
    }
    if !copies.is_empty() {
        top.insert("copies".into(), Value::Object(copies));
    }
    Ok(v)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/book_tests.rs"]
mod tests;
