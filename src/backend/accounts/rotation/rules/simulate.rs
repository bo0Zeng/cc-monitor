//! ★ 推演：离散事件模拟，状态是池子（成员 ＋ 号的事实）的一份拷贝；每个事件点调的是和真用时同一个 [`turn`]。
//! 整池一份：每条会话一行（[`Line`]）、每个号一行；看一条会话的取它那一行。
//! 每个号照 [`rate_of`] 涨：池外压在它上面的 ＋ 池里此刻在它上面的那几条会话（谁换到哪，它那一份跟到哪）；量不到的不涨、不换算时刻。
//! 事件只有事实（重置 · 被拒到期 · 用到 100）和策略约的叫醒（时刻 · 读数 —— 量得到用速的号按用速换算成时刻，量不到不编数）。
//! 回放台架（判据那一侧，`replay_tests.rs`）用同一个 [`turn`] 与这里的开窗 · 作废两步。

use super::decide::{fact, fact_mut, mine, turn, Pick, Strategy};
use super::rollout::rate_of;
use super::standing;
use super::{Acct, Pool, WinState};

use std::collections::BTreeMap;

/// 一次推演最多几个事件。
pub(crate) const MAX_EVENTS: usize = 200;

/// 号用起来时窗口没开 ⇒ 从此刻起计时，窗长照那一窗的 `span`（推演与回放同此一处）。
fn open_windows(x: &mut Acct, t: u64) {
    if x.api {
        return;
    }
    for w in x.windows.values_mut() {
        if w.resets.is_none_or(|r| r <= t) {
            w.used = standing::used_now(w, t);
            w.resets = Some(t + w.span);
            w.state = WinState::Open;
        }
    }
}

/// 到 `te` 为止重置过的窗口归零、被拒到期的放开（推演与回放同此一处）；交回作废的那几窗（窗口键 · 作废时刻 · 那时的用量）。
fn expire(x: &mut Acct, te: u64) -> Vec<(String, u64, f64)> {
    let mut gone = Vec::new();
    for (k, w) in &mut x.windows {
        if let Some(r) = w.resets.filter(|r| *r <= te) {
            gone.push((k.clone(), r, w.used));
            w.used = 0.0;
            w.resets = None;
            w.state = WinState::Closed;
        }
    }
    if x.refused_until.is_some_and(|u| u <= te) {
        x.refused_until = None;
    }
    gone
}

/// 「用哪个号」那一条的一段。
#[derive(Debug, Clone, PartialEq)]
pub struct UseSeg {
    pub from: u64,
    pub to: u64,
    pub pick: Pick,
    /// 这一段的号来自用户拖出来的顺序。
    pub from_temp: bool,
    /// 在用的号用到上限的时刻还不知道（额度账里量不到它的用速）：这一段只排确定的事件。
    pub cap_unknown: bool,
    /// 这一判丢掉的拖出来的条目（画成「跳过」）。
    pub skipped: Vec<String>,
}

/// 每个号那一行一段：事实上发得出去吗，以及这一段开头每一窗的用量（窗口键 ⇒ 用量）。整池一份，跟哪条会话无关。
#[derive(Debug, Clone, PartialEq)]
pub struct LaneSeg {
    pub from: u64,
    pub to: u64,
    pub sendable: bool,
    pub used: BTreeMap<String, f64>,
    /// 这一段开头刚重置过。
    pub reset: bool,
}

/// 池里一条会话那一行：推演开始那一刻在用的号 · 「用哪个号」一段一段 · 它先不用的号。
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub sid: String,
    /// 推演开始那一刻在用的号（第一段要是换了号，它也是一次换号）。
    pub(crate) current: String,
    pub uses: Vec<UseSeg>,
    /// 这条会话先不用的号（画它那一行时整行「不用」）。
    pub off: Vec<String>,
}

impl Line {
    /// 将来每次换到别的号（时刻 · 号）：时间轴上方那几个「16:07 work」。
    pub fn switches(&self) -> Vec<(u64, String)> {
        let mut out = Vec::new();
        let mut last: Option<&str> = Some(self.current.as_str());
        for s in &self.uses {
            if let Pick::Use(a) = &s.pick {
                if last.is_some_and(|l| l != a) {
                    out.push((s.from, a.clone()));
                }
                last = Some(a);
            }
        }
        out
    }
}

/// 推演结果：整池一份（每条会话一行 · 每个号一行）；看一条会话的推演就取它那一行（[`Timeline::line`]），不另推。
#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub lines: Vec<Line>,
    pub lanes: Vec<(String, Vec<LaneSeg>)>,
    /// 到了事件上限 / 策略耗时用完，剩下的没画。
    pub truncated: bool,
    /// 判过的每一个事件点。
    pub(crate) nodes: Vec<u64>,
}

impl Timeline {
    /// 会话 `sid` 那一行（不在池里 ⇒ 空）。
    pub fn line(&self, sid: &str) -> Option<&Line> {
        self.lines.iter().find(|l| l.sid == sid)
    }
}

/// ★ 从 `pool.now` 推到 `t1`，画整池：每个事件点整池一判，每个号照在它上面的会话涨。`clock_of(t)` ＝ 策略时区里 t 是一天的第几分钟。
pub fn simulate(pool: &Pool, p: &dyn Strategy, clock_of: &dyn Fn(u64) -> u16, t1: u64) -> Timeline {
    run(pool, p, clock_of, t1, None)
}

/// ★ 同 [`simulate`]，只要会话 `sid` 下一次换号的：推到它第一次换到别的号（那一段推完）就停，至多推到 `t1`；
/// 停在换号上不算推不完（不带 `truncated`）。那一行到第一次换号为止与推满的一样。
pub fn until_switch(
    pool: &Pool,
    p: &dyn Strategy,
    clock_of: &dyn Fn(u64) -> u16,
    t1: u64,
    sid: &str,
) -> Timeline {
    run(pool, p, clock_of, t1, Some(sid))
}

/// 推演本体：`stop` ＝ 推到这条会话第一次换号就停。
fn run(
    pool: &Pool,
    p: &dyn Strategy,
    clock_of: &dyn Fn(u64) -> u16,
    t1: u64,
    stop: Option<&str>,
) -> Timeline {
    let agent = pool.agent.as_str();
    // 盯着的那一条：池里第几个 · 它此刻（之后是上一段）在用的号。
    let mut watch = stop.and_then(|sid| {
        let i = pool.members.iter().position(|m| m.sid == sid)?;
        Some((i, pool.members[i].current.clone()))
    });
    let mut s = pool.clone();
    let mut t = pool.now;
    let mut uses: Vec<Vec<UseSeg>> = vec![Vec::new(); pool.members.len()];
    let mut points: Vec<(u64, Vec<Acct>)> = Vec::new();
    let mut truncated = false;
    let mut n = 0;
    while t < t1 && !pool.members.is_empty() {
        if n >= MAX_EVENTS || p.exhausted() {
            truncated = true;
            break;
        }
        n += 1;
        (s.now, s.clock) = (t, clock_of(t));
        let d = turn(&s, p);
        // 每个成员这一段用哪个号（停发 ⇒ 空）。
        let using: Vec<Option<String>> = s
            .members
            .iter()
            .map(|m| match d.seat(&m.sid).map(|x| &x.pick) {
                Some(Pick::Use(a)) => Some(a.clone()),
                _ => None,
            })
            .collect();
        for a in using.iter().flatten() {
            if let Some(x) = fact_mut(&mut s.accounts, agent, a) {
                open_windows(x, t);
            }
        }
        points.push((t, s.accounts.clone()));
        // 在号 `id` 上的那几条会话的用速。
        let on = |id: &str| -> Vec<Option<f64>> {
            s.members
                .iter()
                .zip(&using)
                .filter(|(_, u)| u.as_deref() == Some(id))
                .map(|(m, _)| m.me.pace)
                .collect()
        };
        // 下一个事件：已知节点 · 用到 100 · 读数叫醒（按用速换算成时刻）· 视窗末尾。
        let mut ev: Vec<u64> = vec![t1];
        ev.extend(d.tn);
        // 用速照 [`rate_of`]：量得到的号照它涨、照它换算用到 100 · 读数叫醒的时刻；量不到 ⇒ 不编数，那一窗的这几个时刻不换算，
        // 只排确定的事件；有会话在上面的号量不到 ⇒ 那几条会话这一段标「用到上限的时刻还不知道」。
        let mut unknown: Vec<String> = Vec::new();
        // 只推池子那一家的号（别家的号只为认出策略选错家，推它白算）。
        for x in mine(&s.accounts, agent).filter(|x| !x.api) {
            let here = on(&x.id);
            let in_use = !here.is_empty();
            for (k, win) in &x.windows {
                let open = in_use || win.resets.is_some_and(|r| r > t);
                let mut ns: Vec<f64> = Vec::new();
                if open {
                    ns.push(100.0);
                }
                ns.extend(
                    d.wake_when
                        .iter()
                        .filter(|q| q.acct == x.id && q.w == *k)
                        .map(|q| q.used_at_least),
                );
                if ns.is_empty() {
                    continue;
                }
                match rate_of(x, k, &here) {
                    Some(r) if open && r > 0.0 => {
                        for n in ns {
                            let room = n - standing::used_now(win, t);
                            if room > 0.0 {
                                ev.push(t + ((room / r) * 60.0).ceil() as u64);
                            }
                        }
                    }
                    Some(_) => {}
                    None if in_use => unknown.push(x.id.clone()),
                    None => {}
                }
            }
        }
        let te = ev
            .into_iter()
            .filter(|x| *x > t)
            .min()
            .unwrap_or(t1)
            .min(t1)
            .max(t + 1);
        for (i, m) in s.members.iter().enumerate() {
            if let Some(seat) = d.seat(&m.sid) {
                uses[i].push(UseSeg {
                    from: t,
                    to: te,
                    pick: seat.pick.clone(),
                    from_temp: seat.from_temp,
                    cap_unknown: using[i].as_ref().is_some_and(|a| unknown.contains(a)),
                    skipped: seat.skipped.clone(),
                });
            }
        }
        // 推进到 te：量得到用速的号照它涨（窗口开着的；有会话在上面的号上面已经开窗）。
        let ons: Vec<(String, Vec<Option<f64>>)> = s
            .accounts
            .iter()
            .filter(|x| !x.api && x.agent == agent)
            .map(|x| (x.id.clone(), on(&x.id)))
            .collect();
        for (id, here) in ons {
            let Some(x) = fact_mut(&mut s.accounts, agent, &id) else {
                continue;
            };
            let rates: Vec<(String, Option<f64>)> = x
                .windows
                .keys()
                .map(|k| (k.clone(), rate_of(x, k, &here)))
                .collect();
            for (k, r) in rates {
                let Some(w) = x.windows.get_mut(&k) else {
                    continue;
                };
                if let (Some(r), true) = (r, w.resets.is_some_and(|r| r > t)) {
                    w.used = standing::used_now(w, t) + r * (te - t) as f64 / 60.0;
                }
            }
        }
        for x in &mut s.accounts {
            expire(x, te);
        }
        // 结论落进池子：每个成员在用的号 · 拖出来的顺序跟着这一判，memo 照它交的。
        for m in &mut s.members {
            if let Some(seat) = d.seat(&m.sid) {
                m.current.clone_from(&seat.current);
                m.temp.clone_from(&seat.temp);
            }
        }
        s.memo = d.memo;
        t = te;
        // 盯着的那一条这一段换到了别的号 ⇒ 推完这一段就停（停发不算换号，同 [`Line::switches`]）。
        if let Some((i, last)) = watch.as_mut() {
            if let Some(a) = &using[*i] {
                if a != last {
                    break;
                }
                last.clone_from(a);
            }
        }
    }
    // 每条会话合并相邻同样的「用哪个号」段。
    let lines = pool
        .members
        .iter()
        .zip(uses)
        .map(|(m, us)| {
            let mut merged: Vec<UseSeg> = Vec::new();
            for u in us {
                match merged.last_mut() {
                    Some(x)
                        if x.pick == u.pick
                            && x.from_temp == u.from_temp
                            && u.skipped.is_empty() =>
                    {
                        x.to = u.to;
                        x.cap_unknown |= u.cap_unknown;
                    }
                    _ => merged.push(u),
                }
            }
            Line {
                sid: m.sid.clone(),
                current: m.current.clone(),
                uses: merged,
                off: m.off.clone(),
            }
        })
        .collect();
    let end = t;
    // 只画池子那一家的号（号按（家, 号名）认）。
    let lanes = mine(&pool.accounts, agent)
        .map(|a0| {
            let a = &a0.id;
            let mut segs: Vec<LaneSeg> = Vec::new();
            let mut prev: Option<BTreeMap<String, f64>> = None;
            for (i, (at, fs)) in points.iter().enumerate() {
                let to = points.get(i + 1).map_or(end, |p| p.0);
                let Some(x) = fact(fs, &a0.agent, a) else {
                    continue;
                };
                let used: BTreeMap<String, f64> = x
                    .windows
                    .iter()
                    .map(|(k, w)| (k.clone(), standing::used_now(w, *at)))
                    .collect();
                let reset = prev
                    .as_ref()
                    .is_some_and(|p| used.iter().any(|(k, u)| p.get(k).is_some_and(|p| *u < *p)));
                prev = Some(used.clone());
                let ok = standing::sendable(x, *at);
                match segs.last_mut() {
                    Some(l) if l.sendable == ok && !reset => l.to = to,
                    _ => segs.push(LaneSeg {
                        from: *at,
                        to,
                        sendable: ok,
                        used,
                        reset,
                    }),
                }
            }
            (a.clone(), segs)
        })
        .collect();
    let nodes = points.iter().map(|p| p.0).collect();
    Timeline {
        lines,
        lanes,
        truncated,
        nodes,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/pool_replay_tests.rs"]
mod pool_replay_tests;
#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/replay_tests.rs"]
mod replay_tests;
