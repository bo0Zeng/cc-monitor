//! ★ 池子调度：池子两种来源（[`PoolId`]）—— 本机池（这台机器上这一家进本机池、此刻活着的会话，照这台载入的那份判）·
//! 单人池（选了自己一份的那一条，照它载入的副本判）；两种走同一套拼 · 判 · 缓存 · 节点。一个池子一份状态（上一判每个成员的号 ＋ 它作数到哪），
//! 要号的一发进来，上一判还作数就直接取（`Pools.state` 只在取 · 换上一判那一下拿）；不作数就过这个池子的判门判一次（[`decide::turn`]），
//! 同一池的别的成员等这一判、不各判一遍，别的池子不等。拼池子 · 跑策略都在锁外；写账本（改了号的成员 · 池子的 memo · 换号记录，
//! 只写变了的）走中转那扇门、只试数据根锁，锁里先比这一判读过的那几格变没变，变了重判；没写成的那一判只给这一发。那一判的 `warm` 交开窗。
//!
//! 对中转只开一口：[`Pools::pick`]（这一发用哪个号 · 停到几点；被拒那一发走 [`Pools::refused`]）；对帧面开 [`Pools::view`]。
//! 不认中转的备料、不认 history：号的事实 · 活会话表 · 一次性会话 · 会话量出来的都由宿主经 [`Ground`] 递进来。
//!
//! - [`members`]：谁是成员、池外负载；
//! - [`when`]：什么时候判。

pub(crate) mod members;
pub(crate) mod when;

use crate::accounts::rotation::nodes::{self, Node, Nodes, Source};
pub use crate::accounts::rotation::rules::book::PoolId;
use crate::accounts::rotation::rules::book::{self, Book, Session};
use crate::accounts::rotation::rules::decide::{self, Decision, Me, Pick, Seat};
use crate::accounts::rotation::rules::{
    clock_at, listed_ids, standing, Acct, Adopted, Pool, WinState,
};
use crate::accounts::rotation::{self as rotation, RotationStore};
use crate::platform::fs::Own;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// 宿主递进来的那几样（调度不认中转、不认 history）。
pub trait Ground {
    /// `agent` 那一家每个号此刻的事实：本家的号在前（`starts` 里开会话的号不在账号库里也带上），别家的接在后面；`away` 不填。
    fn accounts(&self, agent: &str, starts: &[String], settings: &Value, now: u64) -> Vec<Acct>;
    /// 会话 `sid` 此刻量出来的。
    fn me(&self, sid: &str, now: u64) -> Me;
    /// 这台此刻活着的会话。
    fn live(&self) -> BTreeSet<String>;
    /// `sid` 是一次性会话（`-p`）。
    fn once(&self, sid: &str) -> bool;
    /// 那一家的客户端自己等到重置再续的最远时长（停发超过它 ⇒ 记一句它不会自己续）。
    fn resumes_within(&self, agent: &str) -> Option<u64>;
    /// 这一判要开窗的号交给开窗那一口。
    fn warm(&self, agent: &str, ids: &[String], now: u64);
}

/// 一发要号：哪条会话 · 哪一家 · 开会话的号 · 起会话那一刻有没有钉号（`rotate` 假 ⇒ 头一回记这条会话时记成不轮换）·
/// 这一发已经试过、接不上的号 · 此刻。
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub sid: &'a str,
    pub agent: &'a str,
    pub start: &'a str,
    pub rotate: bool,
    pub tried: &'a [String],
    pub now: u64,
}

/// 帧面看的池子全貌：上一判看的池子与它的结论。
#[derive(Debug, Clone)]
pub struct View {
    pub pool: Pool,
    pub decision: Decision,
}

/// 一家的池子上一判：作数到哪 · 每个成员的号 · 全貌（判完就不再改，换就整份换）。
struct Held {
    mark: when::Mark,
    picks: BTreeMap<String, Pick>,
    view: View,
}

/// 一个池子此刻记着的：上一判 ＋ 它之后攒下的节点。
struct Slot {
    held: Arc<Held>,
    heard: when::Heard,
}

/// 一判把一条会话换到的号还没发成过：备料失败（下一问带着它当 `tried`）⇒ 撤回那一笔。
struct Fresh {
    to: String,
    pool: PoolId,
    before: Session,
    after: Session,
    notes: (Option<book::PoolNote>, Option<book::PoolNote>),
}

struct State {
    rx: tokio::sync::broadcast::Receiver<Node>,
    pools: HashMap<PoolId, Slot>,
    /// 正在判的池子：判的当中来的节点记在这里，判完装进新的那一份上一判。
    judging: HashMap<PoolId, when::Heard>,
    fresh: HashMap<String, Fresh>,
    /// 没写成的那一判把这条会话换到的号（账本里还是原来那个）：这一发拿它被拒时不当成「别的请求刚把它换走了」。
    unwritten: HashMap<String, String>,
    runs: u64,
}

impl State {
    /// 把攒下的节点过一遍（落后丢了几件 ⇒ 当事实变了）。
    fn drain(&mut self) {
        use tokio::sync::broadcast::error::TryRecvError;
        loop {
            match self.rx.try_recv() {
                Ok(n) => self
                    .pools
                    .values_mut()
                    .map(|s| &mut s.heard)
                    .chain(self.judging.values_mut())
                    .for_each(|h| h.node(&n)),
                Err(TryRecvError::Lagged(_)) => self
                    .pools
                    .values_mut()
                    .map(|s| &mut s.heard)
                    .chain(self.judging.values_mut())
                    .for_each(|h| h.facts = true),
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
    }
}

/// 一判的结果：要号那一条的结论 ＋ 这一判 · 它看的池子 ＋ 落账前后（撤回用）＋ 判完那一刻的成员 ＋ 落没落进账本。
struct Judged {
    pick: Pick,
    d: Decision,
    pool: Pool,
    plan: when::PlanKey,
    before: Option<Session>,
    after: Option<Session>,
    notes: (Option<book::PoolNote>, Option<book::PoolNote>),
    snaps: BTreeMap<String, when::Snap>,
    written: bool,
}

/// 一判落进一份账本的那几样（[`settle`]）。
struct Settled {
    pick: Pick,
    before: Option<Session>,
    after: Option<Session>,
    notes: (Option<book::PoolNote>, Option<book::PoolNote>),
    snaps: BTreeMap<String, when::Snap>,
}

/// 一判在锁外判好之后，锁里比的那几样至多比几回（对不上就照新的那一份重判）。
const TRIES: u32 = 3;

/// 这台的池子调度（每个数据目录一份：中转与帧面各条命令共用同一份，`relay::rotate::HopShared`）。
pub struct Pools {
    store: Arc<RotationStore>,
    nodes: Nodes,
    state: Mutex<State>,
    /// 每个池子一把判门：同一个池子同一刻只判一次。
    gates: Mutex<HashMap<PoolId, Arc<Mutex<()>>>>,
}

fn key(p: &Adopted) -> when::PlanKey {
    (p.id.clone(), p.rev.clone(), p.settings.clone())
}

impl Pools {
    pub fn new(store: Arc<RotationStore>, nodes: &Nodes) -> Self {
        Self {
            store,
            nodes: nodes.clone(),
            state: Mutex::new(State {
                rx: nodes.subscribe(),
                pools: HashMap::new(),
                judging: HashMap::new(),
                fresh: HashMap::new(),
                unwritten: HashMap::new(),
                runs: 0,
            }),
            gates: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.drain();
        st
    }

    /// 那个池子的判门。
    fn gate(&self, pool: &PoolId) -> Arc<Mutex<()>> {
        let mut g = self.gates.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(g.entry(pool.clone()).or_default())
    }

    /// 这个进程里判过几次（判据数「节点之间不重判」）。
    pub fn runs(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).runs
    }

    /// ★ 帧面看一个池子：上一判还作数 ⇒ 就是那一判；否则照账本此刻的成员（`asking` 那一条恒算活着）干判一次 ——
    /// 策略照跑，不写账本、不记成这一池的上一判、不开窗、不算判过一次。那个池子没有可判的那一份（本机没载入 · 那一条已不是自己一份）⇒ `None`。
    pub fn view(&self, g: &dyn Ground, pool: &PoolId, asking: &str, now: u64) -> Option<View> {
        let b = self.store.shared();
        let plan = Adopted::of(b.plan_of(pool));
        if plan.id.is_empty() {
            return None;
        }
        let agent = b.agent_of(pool);
        let live = g.live();
        let snaps = snaps_of(&b, pool, &live, asking, g);
        let held = {
            let st = self.lock();
            st.pools
                .get(pool)
                .filter(|s| {
                    matches!(
                        when::due(&s.held.mark, s.heard, now, &key(&plan), &snaps),
                        when::Due::Holds
                    )
                })
                .map(|s| Arc::clone(&s.held))
        };
        if let Some(h) = held {
            return Some(h.view.clone());
        }
        let ask = Ask {
            sid: asking,
            agent: &agent,
            start: "",
            rotate: true,
            tried: &[],
            now,
        };
        let pool = assemble(&b, g, pool, &ask, &live, &plan, None);
        let decision = decide::turn(&pool, &plan);
        Some(View { pool, decision })
    }

    /// 这条会话那一条（第一次看见 / 换了开它的号 / 一天头一次看见 ⇒ 记下）；写不成（连数据根锁被别人攥着）⇒ 照内存里那一份。
    fn entry(&self, own: &Own, a: &Ask<'_>) -> Option<Session> {
        let b = self.store.shared();
        let need = b.sessions.get(a.sid).is_none_or(|s| {
            s.start != a.start
                || s.agent != a.agent
                || a.now.saturating_sub(s.last_seen()) >= book::SEEN_REFRESH
        });
        if !need {
            return b.sessions.get(a.sid).cloned();
        }
        let saw = |b: &mut Book| {
            b.saw(a.sid, a.agent, a.start, a.rotate, a.now);
            b.sessions.get(a.sid).cloned()
        };
        rotation::relay_change(&self.store, own, saw).unwrap_or_else(|e| {
            tracing::warn!("[rotate] {}", e.logged());
            saw(&mut Book::clone(&b))
        })
    }

    /// ★ 这一发用哪个号 · 停到几点。上一判还作数 ⇒ 照它（不叫策略）；不作数 ⇒ 过这个池子的判门、整池判一次（判在锁外）。
    /// `tried` 不空（这一发备料失败过）⇒ 先撤回把它换到那个号的那一笔，再带着 `tried` 为它判一次：只给这一发，不缓存、不改别人的号。
    /// 会话不轮换 ⇒ 照它在用的号（那个号也接不上 ⇒ 开会话的号）。
    pub fn pick(&self, g: &dyn Ground, own: &Own, a: &Ask<'_>) -> Pick {
        let Some(s) = self.entry(own, a) else {
            return Pick::Use(a.start.to_string());
        };
        let b = self.store.shared();
        let pool = b.pool_of(a.sid);
        {
            let mut st = self.lock();
            // 这条已不是自己一份 ⇒ 它那个单人池的上一判作废（再选回来照新载入的从头判，也不在常驻进程里越攒越多）。
            let mine = PoolId::Own(a.sid.to_string());
            if pool.as_ref() != Some(&mine) && st.pools.remove(&mine).is_some() {
                drop(st);
                // 判门同样不留（`Pools.state` 放了再拿判门那张表）。
                self.gates
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&mine);
                st = self.lock();
            }
            if pool.is_some() && a.tried.is_empty() {
                st.fresh.remove(a.sid);
            }
        }
        let Some(pool) = pool else {
            return manual(&s, a.tried);
        };
        if a.tried.is_empty() {
            if let Some(p) = self.cached(g, a, &b, &pool) {
                return p;
            }
        } else {
            self.undo(own, a);
        }
        let gate = self.gate(&pool);
        let _turn = match gate.try_lock() {
            Ok(t) => t,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let t = gate.lock().unwrap_or_else(|e| e.into_inner());
                // 等判门的当中前一判刚判完 ⇒ 照它。
                if a.tried.is_empty() {
                    if let Some(p) = self.cached(g, a, &self.store.shared(), &pool) {
                        return p;
                    }
                }
                t
            }
        };
        self.judge(g, own, a, &pool, None)
            .map_or_else(|| Pick::Use(s.current.clone()), |j| j.pick)
    }

    /// ★ 这一发被上游拒了（`from` 拒到 `until`）：别的请求刚把这条会话换走了 ⇒ 跟上它；否则把 `from` 记成被拒、带着它当发再判一次。
    /// 号列表里的号事实上一个都发不出去 ⇒ `None`（上游那份拒绝就是真的用满，原样交回）。
    pub fn refused(
        &self,
        g: &dyn Ground,
        own: &Own,
        a: &Ask<'_>,
        from: &str,
        until: u64,
    ) -> Option<Pick> {
        let s = self.entry(own, a)?;
        let pool = self.store.shared().pool_of(a.sid)?;
        let ours = self
            .lock()
            .unwritten
            .get(a.sid)
            .is_some_and(|to| to == from);
        if s.current != from && !a.tried.contains(&s.current) && !ours {
            return Some(Pick::Use(s.current));
        }
        self.lock().fresh.remove(a.sid);
        let mut tried = a.tried.to_vec();
        if !tried.iter().any(|t| t == from) {
            tried.push(from.to_string());
        }
        let ask = Ask {
            tried: &tried,
            ..*a
        };
        let gate = self.gate(&pool);
        let _turn = gate.lock().unwrap_or_else(|e| e.into_inner());
        let j = self.judge(g, own, &ask, &pool, Some((from, until)))?;
        let ids = listed_ids(&j.pool.settings, &s.start);
        let shut = matches!(j.pick, Pick::Hold { .. })
            && decide::mine(&j.pool.accounts, a.agent)
                .filter(|x| ids.is_empty() || ids.contains(&x.id.as_str()))
                .all(|x| tried.contains(&x.id) || !standing::sendable(x, a.now));
        (!shut).then_some(j.pick)
    }

    /// 上一判还作数 ⇒ 这条会话的号（一次性会话照上一判的 `guest`）；不作数 ⇒ `None`。
    /// `Pools.state` 只在取上一判 · 记看到哪了那两下拿；看事实在锁外。
    fn cached(&self, g: &dyn Ground, a: &Ask<'_>, b: &Book, pool: &PoolId) -> Option<Pick> {
        let plan = Adopted::of(b.plan_of(pool));
        let live = g.live();
        let guest = g.once(a.sid);
        let snaps = snaps_of(b, pool, &live, a.sid, g);
        let (held, look, seen) = {
            let st = self.lock();
            let slot = st.pools.get(pool)?;
            let look = match when::due(&slot.held.mark, slot.heard, a.now, &key(&plan), &snaps) {
                when::Due::Rejudge => return None,
                when::Due::Look => true,
                when::Due::Holds => false,
            };
            (Arc::clone(&slot.held), look, slot.heard.readings)
        };
        let facts = (look || guest)
            .then(|| g.accounts(a.agent, &starts(&held.view.pool, a), &plan.settings, a.now));
        if let Some(f) = facts.as_deref().filter(|_| look) {
            // 每个成员在用的号 · 是不是钉住的（上一判之后拖出来的先后第一格就是它）。
            let d = &held.view.decision;
            let using = held.picks.iter().filter_map(|(sid, p)| match p {
                Pick::Use(x) => Some((
                    x.as_str(),
                    d.seat(sid)
                        .is_some_and(|s| crate::accounts::rotation::rules::pinned_on(&s.temp, x)),
                )),
                Pick::Hold { .. } => None,
            });
            if when::crossed(&held.mark, a.agent, using, f, a.now) {
                return None;
            }
            let mut st = self.lock();
            if let Some(slot) = st
                .pools
                .get_mut(pool)
                .filter(|s| Arc::ptr_eq(&s.held, &held))
            {
                slot.heard.looked(seen);
            }
        }
        match facts.filter(|_| guest) {
            Some(f) => Some(guest_pick(&held.view.decision.guest, &f, a)),
            None => held.picks.get(a.sid).cloned(),
        }
    }

    /// 撤回把这条会话换到 `tried` 里那个号的那一笔（会话那一条 · 池子记的还是落账后的样子才换回；别人又改过 ⇒ 不动）。
    fn undo(&self, own: &Own, a: &Ask<'_>) {
        let fresh = self.lock().fresh.remove(a.sid);
        let Some(f) = fresh.filter(|f| a.tried.contains(&f.to)) else {
            return;
        };
        if let Err(e) = rotation::relay_change(&self.store, own, |b| {
            if b.sessions.get(a.sid) == Some(&f.after) {
                b.sessions.insert(a.sid.to_string(), f.before.clone());
            }
            if b.note(&f.pool) == f.notes.1.as_ref() {
                b.set_note(&f.pool, f.notes.0.clone());
            }
        }) {
            tracing::warn!("[rotate] {}", e.logged());
        }
    }

    /// ★ 整池判一次（唯一一处；调用方攥着这个池子的判门）：照此刻共享的那一份读成员 → 拼池子 → [`decide::turn`]，都在锁外；
    /// 再经中转那扇写门（只试数据根锁、不等）在锁里比这一判读过的那几格（[`same_inputs`]）：没变 ⇒ 只写变了的那几条与池子记的；
    /// 变了 ⇒ 照新的那一份重判（至多 [`TRIES`] 回）。带着 `tried` · 被拒的那一判只落要号那一条、不缓存；平常那一判写成了 ⇒ 记成这一池的上一判。
    /// 没写成（数据根锁被别人攥着 · 写不成 · 回回对不上）⇒ 结论照给这一发，不记成上一判（下一发重判再写）。
    fn judge(
        &self,
        g: &dyn Ground,
        own: &Own,
        a: &Ask<'_>,
        id: &PoolId,
        refused: Option<(&str, u64)>,
    ) -> Option<Judged> {
        let live = g.live();
        let within = g.resumes_within(a.agent);
        let lone = !a.tried.is_empty() || refused.is_some();
        self.lock()
            .judging
            .insert(id.clone(), when::Heard::default());
        let mut tries = 0;
        let j = loop {
            tries += 1;
            let b = self.store.shared();
            // 认的池子刚变了（刚换了进哪个池子）⇒ 这一发不判，照它在用的号。
            if b.pool_of(a.sid).as_ref() != Some(id) {
                break None;
            }
            let plan = Adopted::of(b.plan_of(id));
            if plan.id.is_empty() {
                break None;
            }
            let pool = assemble(&b, g, id, a, &live, &plan, refused);
            let d = decide::turn(&pool, &plan);
            let land = |bk: &mut Book| settle(bk, a, id, &pool, &d, lone, within);
            let written = rotation::relay_change(&self.store, own, |bk| {
                same_inputs(bk, &b, id, a.sid, &live).then(|| land(bk))
            });
            let (s, written) = match written {
                Ok(Some(s)) => (s, true),
                Ok(None) if tries < TRIES => continue,
                Ok(None) => (land(&mut Book::clone(&b)), false),
                Err(e) => {
                    tracing::warn!("[rotate] 这一判没写进账本：{}", e.logged());
                    (land(&mut Book::clone(&b)), false)
                }
            };
            break Some(Judged {
                pick: s.pick,
                plan: key(&plan),
                before: s.before,
                after: s.after,
                notes: s.notes,
                snaps: s.snaps,
                written,
                d,
                pool,
            });
        };
        let mut st = self.lock();
        let heard = st.judging.remove(id).unwrap_or_default();
        let j = j?;
        st.runs += 1;
        match (&j.before, &j.pick) {
            (Some(before), Pick::Use(to)) if !j.written && *to != before.current => {
                st.unwritten.insert(a.sid.to_string(), to.clone());
            }
            _ => {
                st.unwritten.remove(a.sid);
            }
        }
        if j.written {
            if let (Some(before), Some(after), Pick::Use(to)) = (&j.before, &j.after, &j.pick) {
                if *to != before.current {
                    st.fresh.insert(
                        a.sid.to_string(),
                        Fresh {
                            to: to.clone(),
                            pool: id.clone(),
                            before: before.clone(),
                            after: after.clone(),
                            notes: j.notes.clone(),
                        },
                    );
                }
            }
        }
        if lone || !j.written {
            if let Some(h) = st.pools.get(id) {
                if lone && h.held.picks.contains_key(a.sid) {
                    // 上一判给这条的号这一发接不上 ⇒ 那一判对这条不再作数。
                    let mut picks = h.held.picks.clone();
                    picks.remove(a.sid);
                    let held = Arc::new(Held {
                        mark: h.held.mark.clone(),
                        picks,
                        view: h.held.view.clone(),
                    });
                    let heard = h.heard;
                    st.pools.insert(id.clone(), Slot { held, heard });
                }
            }
        } else {
            let was: Option<BTreeSet<&String>> = st
                .pools
                .get(id)
                .map(|h| h.held.mark.members.keys().collect());
            let moved = was != Some(j.snaps.keys().collect());
            st.pools.insert(
                id.clone(),
                Slot {
                    held: Arc::new(Held {
                        mark: when::Mark {
                            tn: j.d.tn,
                            when: j.d.wake_when.clone(),
                            plan: j.plan.clone(),
                            members: j.snaps.clone(),
                        },
                        picks: j
                            .d
                            .seats
                            .iter()
                            .map(|s| (s.sid.clone(), s.pick.clone()))
                            .collect(),
                        view: View {
                            pool: j.pool.clone(),
                            decision: j.d.clone(),
                        },
                    }),
                    heard,
                },
            );
            drop(st);
            if moved {
                nodes::emit(&self.nodes, Source::Members, None);
            }
        }
        if let Some(e) = &j.d.strategy_error {
            tracing::warn!("[rotate] 策略「{}」这一判走了兜底：{}", j.plan.0, e.msg);
        }
        g.warm(a.agent, &j.d.warm, a.now);
        Some(j)
    }
}

/// 一个池子此刻的成员那几格（[`when::due`] 比它）。
fn snaps_of(
    b: &Book,
    pool: &PoolId,
    live: &BTreeSet<String>,
    asking: &str,
    g: &dyn Ground,
) -> BTreeMap<String, when::Snap> {
    members::of(b, pool, live, asking, &|x| g.once(x))
        .into_iter()
        .map(|(k, s)| (k.clone(), when::snap(s)))
        .collect()
}

/// 锁里那一份与锁外判时读的那一份，这一判读过的那几格还一样不一样：要号那一条（连它进哪个池子）· 载入的那一份 · 池子记的 ·
/// 每个可能的成员那一条（不问是不是一次性会话：宁可多比）。
fn same_inputs(
    now: &Book,
    then: &Book,
    id: &PoolId,
    asking: &str,
    live: &BTreeSet<String>,
) -> bool {
    let no_guest = |_: &str| false;
    now.sessions.get(asking) == then.sessions.get(asking)
        && now.pool_of(asking) == then.pool_of(asking)
        && now.plan_of(id) == then.plan_of(id)
        && now.note(id) == then.note(id)
        && members::of(now, id, live, asking, &no_guest)
            == members::of(then, id, live, asking, &no_guest)
}

/// 一判落进账本 `b`（锁里那一份，或写不成时的一份拷贝）：每个成员照它的结论（带着 `tried` · 被拒的那一判只落要号那一条）· 池子记的 ·
/// 判完那一刻的成员 · 要号那一条的结论。
fn settle(
    b: &mut Book,
    a: &Ask<'_>,
    id: &PoolId,
    pool: &Pool,
    d: &Decision,
    lone: bool,
    within: Option<u64>,
) -> Settled {
    let before = b.sessions.get(a.sid).cloned();
    let notes_before = b.note(id).cloned();
    for (m, seat) in pool.members.iter().zip(&d.seats) {
        if lone && m.sid != a.sid {
            continue;
        }
        if let Some(s) = b.sessions.get_mut(&m.sid) {
            apply(s, seat, d, pool, &m.me, within);
        }
    }
    note(b, id, d);
    let snaps = pool
        .members
        .iter()
        .filter_map(|m| Some((m.sid.clone(), when::snap(b.sessions.get(&m.sid)?))))
        .collect();
    let pick = match d.seat(a.sid) {
        Some(s) => s.pick.clone(),
        None => guest_pick(&d.guest, &pool.accounts, a),
    };
    Settled {
        pick,
        after: b.sessions.get(a.sid).cloned(),
        notes: (notes_before, b.note(id).cloned()),
        before,
        snaps,
    }
}

/// ★ 拼一个池子（唯一一处：本机池 · 单人池、真判与帧面的干判都照它）：成员照账本（`a.sid` 恒算活着）· 号的事实照宿主（开会话的号都带上）·
/// 被拒的那个号记上到几点 · 要号那一条带着它试过的号 · 池外负载 · memo 与钟照账本与那一份。
fn assemble(
    b: &Book,
    g: &dyn Ground,
    id: &PoolId,
    a: &Ask<'_>,
    live: &BTreeSet<String>,
    plan: &Adopted,
    refused: Option<(&str, u64)>,
) -> Pool {
    let ms: Vec<(&String, &Session)> = members::of(b, id, live, a.sid, &|x| g.once(x));
    let mut starts: Vec<String> = Vec::new();
    for s in std::iter::once(a.start).chain(ms.iter().map(|(_, s)| s.start.as_str())) {
        if !s.is_empty() && !starts.iter().any(|x| x == s) {
            starts.push(s.to_string());
        }
    }
    let mut accounts = g.accounts(a.agent, &starts, &plan.settings, a.now);
    if let Some((id, until)) = refused {
        if let Some(x) = decide::fact_mut(&mut accounts, a.agent, id) {
            x.refused_until = Some(until);
        }
    }
    let seats: Vec<_> = ms
        .iter()
        .map(|(sid, s)| crate::accounts::rotation::rules::Member {
            me: g.me(sid, a.now),
            tried: if *sid == a.sid {
                a.tried.to_vec()
            } else {
                Vec::new()
            },
            ..members::member_of(sid, s)
        })
        .collect();
    members::fill_away(a.agent, &mut accounts, &seats);
    Pool {
        agent: a.agent.to_string(),
        accounts,
        members: seats,
        settings: plan.settings.clone(),
        memo: memo_of(b, id),
        now: a.now,
        clock: clock_at(&plan.tz, a.now),
    }
}

/// 判时交给宿主的开会话的号：要号那一条的 ＋ 上一判的成员的。
fn starts(pool: &Pool, a: &Ask<'_>) -> Vec<String> {
    let mut out = vec![a.start.to_string()];
    for m in &pool.members {
        if !out.contains(&m.start) {
            out.push(m.start.clone());
        }
    }
    out
}

/// 不轮换的会话：照它在用的号（这一发那个号接不上 ⇒ 开会话的号）。
fn manual(s: &Session, tried: &[String]) -> Pick {
    if tried.contains(&s.current) {
        Pick::Use(s.start.clone())
    } else {
        Pick::Use(s.current.clone())
    }
}

/// 一次性会话照 `guest` 的先后取第一个对它发得出去的号（这一发试过的跳过）；都没有 ⇒ 停到最早有号又发得出去的时刻。
fn guest_pick(order: &[String], facts: &[Acct], a: &Ask<'_>) -> Pick {
    if let Some(x) = order
        .iter()
        .find(|x| !a.tried.contains(x) && decide::usable(a.agent, &[], facts, x, a.now))
    {
        return Pick::Use(x.clone());
    }
    let best = decide::mine(facts, a.agent)
        .filter_map(|x| Some((standing::sendable_again(x, a.now)?, x.id.clone())))
        .min();
    Pick::Hold {
        until: best.as_ref().map(|b| b.0),
        account: best.map(|b| b.1),
    }
}

/// 那个池子此刻记着的 memo（上一判交的）。
pub fn memo_of(b: &Book, pool: &PoolId) -> Option<Value> {
    b.note(pool).and_then(|p| p.memo.clone())
}

/// 一判之后那个池子记的：memo 变了 ⇒ 照新的；没变 ⇒ 不动（约的叫醒只在这一判的 `when::Mark` 里作数，不为它写盘）。
pub(crate) fn note(b: &mut Book, pool: &PoolId, d: &Decision) {
    if b.note(pool).and_then(|p| p.memo.as_ref()) == d.memo.as_ref() {
        return;
    }
    if let Some(p) = b.note_mut(pool) {
        p.memo.clone_from(&d.memo);
    }
}

/// 一判看的事实摘要（记进换号那一条）：`agent` 那一家的号此刻证据上有的每一窗，照窗长从短到长（用量已重置的算 0、重置时刻过了的
/// 不给），小数截到够核对的位数。
pub fn saw_of(agent: &str, me: &Me, facts: &[Acct], now: u64) -> book::Saw {
    let round = |x: f64, places: i32| {
        let k = 10f64.powi(places);
        (x * k).round() / k
    };
    book::Saw {
        accounts: decide::mine(facts, agent)
            .map(|a| {
                let mut windows: Vec<book::SawWin> = a
                    .windows
                    .iter()
                    .map(|(key, w)| book::SawWin {
                        win: cmd_wire::accounts::rotation::WinFact {
                            key: key.clone(),
                            span: w.span,
                            open: w.state == WinState::Open,
                            used: round(standing::used_now(w, now), 2),
                            resets: w.resets.filter(|r| *r > now),
                            rate: w.rate.map(|x| round(x, 4)),
                            tokens_per_pct: w.per_pct,
                        },
                        away: w.away.map(|x| round(x, 4)),
                    })
                    .collect();
                windows.sort_by_key(|w| w.win.span);
                book::SawAcct {
                    id: a.id.clone(),
                    windows,
                }
            })
            .collect(),
        pace: me.pace.map(|x| round(x, 0)),
        spread: me.spread.map(|x| round(x, 3)),
        context: me.context,
    }
}

/// ★ 一个成员的结论落进它那一条（换了号记一条，自愿换的记下时刻；停发记一条，同一个 `until` 不重记；拖出来的顺序照新的）。
/// `within` ＝ 那一家的客户端自己等到重置再续的最远时长。
pub(crate) fn apply(
    s: &mut Session,
    seat: &Seat,
    d: &Decision,
    pool: &Pool,
    me: &Me,
    within: Option<u64>,
) {
    let (facts, now) = (pool.accounts.as_slice(), pool.now);
    match &seat.pick {
        Pick::Use(a) if *a != s.current => {
            let cause = if d.strategy_error.is_some() || seat.fault.is_some() {
                book::Cause::Error
            } else if seat.from_temp {
                book::Cause::Temp
            } else if decide::fact(facts, &s.agent, &s.current)
                .is_none_or(|x| !standing::sendable(x, now))
            {
                book::Cause::Unusable
            } else {
                book::Cause::Order
            };
            // 码 ＋ 数原样存（一行 JSON）；读的时候帧面那一处照文案表写成一句。
            let why = seat.why.as_ref().map(serde_json::Value::to_string);
            let from = std::mem::replace(&mut s.current, a.clone());
            s.since = now;
            if seat.why.as_ref().and_then(decide::reason_code)
                == Some(crate::accounts::rotation::rules::share::Code::Gain.as_str())
            {
                s.last_voluntary = Some(now);
            }
            s.push_log(book::Log {
                at: now,
                from,
                to: a.clone(),
                cause,
                why,
                saw: Some(saw_of(&s.agent, me, facts, now)),
            });
        }
        Pick::Hold { until, .. } => {
            let same = s
                .log
                .last()
                .is_some_and(|l| l.cause == book::Cause::Hold { until: *until });
            if !same {
                s.push_log(book::Log {
                    at: now,
                    from: s.current.clone(),
                    to: s.current.clone(),
                    cause: book::Cause::Hold { until: *until },
                    // 那一家的客户端只在重置落在它等得到的时长内才自己续（适配层登记）：停得更久 ⇒ 照实说它不会自己续。
                    why: until
                        .zip(within)
                        .filter(|(u, within)| u.saturating_sub(now) > *within)
                        .map(|(_, within)| {
                            let dur = copy_core::format_duration(within.saturating_mul(1000));
                            copy_core::copy_text("beRotation.hold.noAutoResume", &[("dur", &dur)])
                        }),
                    saw: Some(saw_of(&s.agent, me, facts, now)),
                });
            }
        }
        Pick::Use(_) => {}
    }
    s.temp.clone_from(&seat.temp);
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/schedule_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/schedule/own_pool_tests.rs"]
mod own_pool_tests;
