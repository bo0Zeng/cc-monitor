//! ★ 推演的内核（原生，只此一处）：一份份额度 · 守着的人 · 池子最先作废先用 · 换号重写从额度里扣，推到视野末尾，
//! 交几份原始量（卡住的 · 一路换号重写的 · 每个号用掉的周上限卡着的额度 · 推完各份还剩多少），不收系数、不合成一个代价：
//! 怎么加权由调它的定（换号代价 `lib::weigh` 是一种定法）。
//! 积木库里的入口 `lib::rollout(pool, plan)`：读整池（判那一口交的 `decide(pool)` 那一形），推 `plan.sid` 那一条会话（没写 ⇒ 池里第一条）
//! 的几种走法；池里别的会话照固定分号（`plan.assign`，没写 ⇒ 在用的号）守在各自的号上，池外负载照每窗的 `away`。
//! 份数照事实搭：份接在号最短的那一窗上（5 小时窗；只有 30 天窗的号就是那一窗），空着的用了才开、取到 10 分钟格，
//! 之后一份接一份；再长一级的那一窗（周窗）在固定时刻重置、两窗同扣；窗长都照那一窗的 `span`；
//! 本会话用速走两态路径，别的会话的用速上下各一档，各走法共用同一组路径。
//! 另有时间轴推演（`simulate`）与它共用的「号的动态」：号每分钟涨几点（[`rate_of`]）。

use super::Acct;
use cmd_wire::accounts::quota::{SLOT_5H, SLOT_7D};
use rhai::{Array, Dynamic, EvalAltResult, Map};
use std::collections::BTreeMap;

/// 推演里号 `x` 窗口键 `key` 那一窗每分钟涨几点。`on` ＝ 池里此刻在这个号上的每条会话的用速（折合输入 token / 分；量不到 ⇒ 空），
/// 按这一窗「1% ≈ 多少」折成点，加起来是池里压在它上面的那一份：
/// - 量得到池外压在这一窗上的（`away`）⇒ 它，再加池里那一份（池里那一份说不出 ⇒ 号自己量出来的用速）；
/// - 量不到 ⇒ 号自己在额度账里量出来的用速（在它上面的会话的用量都在里面，不再加）；这也量不到、池里那一份说得出 ⇒ 只算池里那一份；
/// - 都量不到 · 这号没有这一窗 ⇒ 空（不编数）。
pub(crate) fn rate_of(x: &Acct, key: &str, on: &[Option<f64>]) -> Option<f64> {
    let w = x.win(key)?;
    let t = w.per_pct.filter(|t| *t > 0).map(|t| t as f64);
    let mine: Option<f64> = on.iter().map(|p| p.zip(t).map(|(p, t)| p / t)).sum();
    match (w.away, on.is_empty(), mine) {
        (Some(o), true, _) => Some(o),
        (Some(o), false, Some(m)) => Some(o + m),
        (None, false, Some(m)) if w.rate.is_none() => Some(m),
        _ => w.rate,
    }
}

/// 5 小时窗的长（秒）：没写视野时至少推这么长。
const WIN5: i64 = 18_000;
/// 会话没说写缓存比读缓存多几倍时照的倍数（推演的重写与分号的「离开要多重写多少」同用这一个）。
pub(crate) const WRITE_EXTRA: f64 = 1.9;
/// 本会话用速路径的一步（秒）：同会话用量分段的一格（`session.bins` 每格 10 分钟）。
const STEP: i64 = 600;
/// 开窗时刻取到的格（秒）。
const GRID: i64 = crate::accounts::quota::ledger::GRID_STEP as i64;
/// 还没开窗的那份的作废时刻：用了才开，开了才知道。
pub(crate) const SHUT: i64 = i64::MAX;
/// 一遍推演里至多几份（接上来的份到这里就不再接）：排队键按 [`SLOT`] 编第几份。
const MAX_PIECES: usize = 1000;

/// 一份额度：数量（折合输入 token）· 几点起能用 · 几点作废（[`SHUT`] ＝ 还没开窗）· 哪个号 · 周上限卡着 · 延迟切入的号 ·
/// 接在哪个号的 [`Chain`] 上（空 ⇒ 这一份用完或作废就没了）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    pub(crate) amt: f64,
    pub(crate) start: i64,
    pub(crate) exp: i64,
    pub(crate) who: String,
    pub(crate) weekly: bool,
    pub(crate) late: bool,
    pub(crate) chain: Option<usize>,
}

impl Piece {
    /// 一份还没开窗的：`start` 起能用，头一次用的那一刻开窗，数量照那一刻的分段上限定。
    pub(crate) fn shut(who: &str, start: i64, chain: usize, late: bool) -> Self {
        Self {
            amt: f64::INFINITY,
            start,
            exp: SHUT,
            who: who.into(),
            weekly: false,
            late,
            chain: Some(chain),
        }
    }

    fn is_shut(&self) -> bool {
        self.exp == SHUT
    }
}

/// 分段上限：一天里的分钟 `[from, to)` ⇒ 百分点，照先后取头一段；落空 ⇒ `dflt`。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Caps {
    pub(crate) segs: Vec<(i64, i64, f64)>,
    pub(crate) dflt: f64,
}

impl Caps {
    pub(crate) fn at(&self, clock: i64) -> f64 {
        self.segs
            .iter()
            .find(|(f, t, _)| *f <= clock && clock < *t)
            .map_or(self.dflt, |s| s.2)
    }

    /// 一天里平均的上限。
    fn mean(&self) -> f64 {
        (0..1440).map(|m| self.at(m)).sum::<f64>() / 1440.0
    }
}

/// 一个号的周窗（号的长窗：短窗之外窗长最短的那一窗，周窗 · 30 天窗都照它）：剩多少（折合输入 token）·
/// 下一次重置（固定时刻）· 重置后满额多少 · 窗长（秒，每次重置往后推这么久）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Week {
    pub(crate) left: f64,
    pub(crate) until: i64,
    pub(crate) full: f64,
    pub(crate) span: i64,
    /// 这一窗是号证据上的 7d 窗：从它扣的记进周额度（30 天窗这类长窗只卡着、不算周额度）。
    pub(crate) weekly: bool,
}

/// 一个号的份怎么接上（份接在号最短的那一窗上：5 小时窗；只有 30 天窗的号就是那一窗）：每份作废以后下一份就能用，用了才开窗；
/// 1% ≈ 多少 · 这一窗的分段上限 · 窗长（秒）· 推演起点那一刻策略时区的钟点（一天里第几分钟）· 开窗取整往上（否则往下）·
/// 周窗（没有更长的窗 ⇒ 空）。每一份用的同时也从周窗里扣（两窗同扣）；周窗扣光了，这个号到周重置之前哪一份都用不了。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chain {
    pub(crate) k: f64,
    pub(crate) cap: Caps,
    pub(crate) span: i64,
    pub(crate) clock: i64,
    pub(crate) up: bool,
    pub(crate) week: Option<Week>,
}

/// 一个守着号的别的会话：守在哪个号 · 那份在第几格（说不出 ⇒ 空：一开始就并进池子）· 用速（token / 分，未乘档位倍数）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Guard {
    pub(crate) acct: String,
    pub(crate) at: Option<usize>,
    pub(crate) rate: f64,
}

/// 一种走法：别的会话用速的倍数 · 本会话要守的那份在第几格 · 本会话用速 · 别的会话也守在这个号上的用速 · 本会话守的号 ·
/// 现在换过去当场重写的量 · 整段重写的量 · 每分钟多出的重写量 · 本会话在各号上的缓存到几点 · 缓存留几秒 · 此刻 · 视野末尾 ·
/// 本会话每一步（[`STEP`] 秒）的用速（空 ⇒ 一直是 `rho`；排完了照最后一步）· 此刻要开窗的那几份 · 停发（不守哪一份，
/// 等到不是延迟切入的哪一份能用才并进池子，之前要的都算卡住）· 一起守的别的会话（`share`）在那份用完或作废时照它们的用速
/// 并进池子（`rejoin`；不并 ⇒ 它们的用量从那一刻起不算）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Walk {
    pub(crate) m: f64,
    pub(crate) at: Option<usize>,
    pub(crate) rho: f64,
    pub(crate) share: Option<f64>,
    pub(crate) mine: String,
    pub(crate) lump: f64,
    pub(crate) kfull: f64,
    pub(crate) grow: f64,
    pub(crate) cache: BTreeMap<String, i64>,
    pub(crate) ttl: i64,
    pub(crate) now: i64,
    pub(crate) end: i64,
    pub(crate) steps: Vec<f64>,
    pub(crate) warm: Vec<usize>,
    pub(crate) hold: bool,
    pub(crate) rejoin: bool,
}

impl Walk {
    /// 本会话在 `t` 那一刻的用速。
    fn rate_at(&self, t: i64) -> f64 {
        match self.steps.len() {
            0 => self.rho,
            n => self.steps[(((t - self.now).max(0) / STEP) as usize).min(n - 1)],
        }
    }

    /// 本会话用速的最高一步。
    fn peak(&self) -> f64 {
        self.steps
            .iter()
            .copied()
            .fold(if self.steps.is_empty() { self.rho } else { 0.0 }, f64::max)
    }

    /// 本会话 `[a, b)` 里要的量。
    fn demand(&self, a: i64, b: i64) -> f64 {
        if self.steps.is_empty() {
            return self.rho * (b - a).max(0) as f64 / 60.0;
        }
        let mut t = a;
        let mut sum = 0.0;
        while t < b {
            let j = (t - self.now).max(0) / STEP;
            let seg_end = if j as usize + 1 >= self.steps.len() {
                b
            } else {
                (self.now + (j + 1) * STEP).min(b)
            };
            sum += self.rate_at(t) * (seg_end - t) as f64 / 60.0;
            t = seg_end;
        }
        sum
    }

    /// 本会话（连同 `share`）头一次要用的那一刻。
    fn first_use(&self, share: f64) -> i64 {
        self.steps
            .iter()
            .position(|r| r + share > 0.0)
            .map_or(self.now, |j| self.now + j as i64 * STEP)
    }

    /// 本会话（连同 `share`）守着一份 `need` 用到用完或 `exp` 作废：交用了几秒 · 本会话自己用掉多少。
    fn guard(&self, need: f64, share: f64, exp: i64) -> (f64, f64) {
        if self.steps.is_empty() {
            let dt = hold_out(need, self.rho + share, exp, self.now);
            return (dt, self.rho * dt / 60.0);
        }
        let lim_all = (exp - self.now) as f64;
        let n = self.steps.len();
        let (mut left, mut t, mut mine) = (need, 0.0_f64, 0.0_f64);
        for j in 0..n {
            let seg = if j + 1 == n {
                f64::INFINITY
            } else {
                ((j as i64 + 1) * STEP) as f64
            };
            let lim = seg.min(lim_all);
            if lim <= t {
                break;
            }
            let r = self.steps[j] + share;
            if r > 0.0 {
                let dur = left / r * 60.0;
                if t + dur <= lim {
                    return (t + dur, mine + self.steps[j] * dur / 60.0);
                }
                left -= r * (lim - t) / 60.0;
            }
            mine += self.steps[j] * (lim - t) / 60.0;
            t = lim;
        }
        (t, mine)
    }
}

/// 推完的几份原始量（折合输入 token）。`left` ＝ 推完还剩的每一份（开了窗的）：号 · 剩多少 · 几点作废，照作废先后排。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Raw {
    pub(crate) stuck: f64,
    pub(crate) rewrite: f64,
    pub(crate) weekly: BTreeMap<String, f64>,
    pub(crate) left: Vec<(String, f64, i64)>,
}

impl Raw {
    fn spend_weekly(&mut self, who: &str, x: f64) {
        *self.weekly.entry(who.to_string()).or_insert(0.0) += x;
    }
}

/// 事件与排队的编码：时刻 × 1024 ＋ 第几条（同一时刻照先后）。
const SLOT: i64 = 1024;
/// 延迟切入的号排在最后：排队键上加这么多。
const LATE: i64 = 4_000_000_000_000_000;
/// 没开窗的那几份排在开着的后面（照几点起能用）。
const DORM: i64 = 2_000_000_000_000_000;

/// 进池子的那几条：时刻编码 · 用速（换步那几条是本会话用速的增量）· 带进来要先付的重写 · 是不是本会话 · 是不是换步。
#[derive(Default)]
struct Joins {
    at: Vec<i64>,
    rho: Vec<f64>,
    lump: Vec<f64>,
    me: Vec<bool>,
    step: Vec<bool>,
}

impl Joins {
    fn push(&mut self, t: i64, rho: f64, lump: f64, me: bool) {
        self.add(t, rho, lump, me, false);
    }

    fn add(&mut self, t: i64, rho: f64, lump: f64, me: bool, step: bool) {
        if self.rho.len() as i64 >= SLOT {
            return;
        }
        self.at.push(t * SLOT + self.rho.len() as i64);
        self.rho.push(rho);
        self.lump.push(lump);
        self.me.push(me);
        self.step.push(step);
    }
}

/// 守着自己那份的人从此刻用到用完或作废：交用了几秒。
fn hold_out(amt: f64, rate: f64, exp: i64, now: i64) -> f64 {
    let dt = amt / rate * 60.0;
    if ((exp - now) as f64) < dt {
        (exp - now) as f64
    } else {
        dt
    }
}

/// 排队键：延迟切入的最后 · 没开窗的在开着的后面（照几点起能用）· 开着的照作废先后。
fn key(p: &Piece, i: usize) -> i64 {
    (if p.late { LATE } else { 0 })
        + if p.is_shut() {
            DORM + p.start * SLOT
        } else {
            p.exp * SLOT
        }
        + i as i64
}

/// 一遍推演里在变的：每份还剩多少 · 每个号的周窗剩多少、几点重置 · 推出来的原始量。
struct World<'a> {
    pieces: Vec<Piece>,
    amt: Vec<f64>,
    chains: &'a [Chain],
    week: Vec<Option<(f64, i64)>>,
    first: Vec<i64>,
    now: i64,
    end: i64,
    out: Raw,
}

impl World<'_> {
    /// 过了周重置 ⇒ 周窗满额重来。
    fn roll(&mut self, c: usize, tau: i64) {
        if let (Some((left, until)), Some(w)) = (self.week[c].as_mut(), &self.chains[c].week) {
            if tau >= *until {
                *left = w.full;
                *until = after(*until, w.span, tau);
            }
        }
    }

    /// 这一份此刻用得上的：周窗卡着 ⇒ 两样取小。
    fn eff(&mut self, k: usize, tau: i64) -> f64 {
        let a = self.amt[k];
        match self.pieces[k].chain {
            Some(c) => {
                self.roll(c, tau);
                self.week[c].map_or(a, |(l, _)| a.min(l.max(0.0)))
            }
            None => a,
        }
    }

    /// 此刻能用：用得上的还有，没开窗的还要此刻的上限不是 0。
    fn usable(&mut self, k: usize, tau: i64) -> bool {
        if self.eff(k, tau) <= 0.0 {
            return false;
        }
        match (self.pieces[k].is_shut(), self.pieces[k].chain) {
            (true, Some(c)) => {
                let ch = &self.chains[c];
                ch.cap.at(clock_at(ch.clock, self.now, tau)) > 0.0
            }
            _ => true,
        }
    }

    /// 从这一份用掉 `x`（数量由调用方扣）：周窗跟着扣；周上限卡着的份 · 周重置之前用的周窗 ⇒ 记进 `weekly`。
    fn spend(&mut self, k: usize, x: f64, tau: i64) {
        let mut count = self.pieces[k].weekly;
        if let Some(c) = self.pieces[k].chain {
            self.roll(c, tau);
            if let Some((left, _)) = self.week[c].as_mut() {
                *left -= x;
                count |=
                    self.chains[c].week.as_ref().is_some_and(|w| w.weekly) && tau < self.first[c];
            }
        }
        if count {
            let who = self.pieces[k].who.clone();
            self.out.spend_weekly(&who, x);
        }
    }

    /// 只从周窗里扣（别的会话跟本会话守同一份时他那部分）。
    fn drain(&mut self, k: usize, x: f64, tau: i64) {
        if let Some(c) = self.pieces[k].chain {
            self.roll(c, tau);
            if let Some((left, _)) = self.week[c].as_mut() {
                *left -= x;
            }
        }
    }

    /// 在 `t` 给没开窗的那份开窗：作废 ＝ `t` 取到格 ＋ 那一窗的窗长，数量照那一刻的上限；下一份接上。此刻上限是 0 ⇒ 不开。
    fn open(&mut self, k: usize, t: i64, pend: &mut Vec<i64>) -> bool {
        let Some(c) = self.pieces[k].chain.filter(|_| self.pieces[k].is_shut()) else {
            return false;
        };
        let ch = &self.chains[c];
        let cap = ch.cap.at(clock_at(ch.clock, self.now, t));
        if cap <= 0.0 {
            return false;
        }
        let g = if ch.up {
            (t + GRID - 1).div_euclid(GRID) * GRID
        } else {
            t.div_euclid(GRID) * GRID
        };
        self.pieces[k].exp = g + ch.span;
        self.amt[k] = cap * ch.k;
        self.renew(k, pend);
        true
    }

    /// 开着的一份作废以后，同一个号的下一份就能用（用了才开窗）。
    fn renew(&mut self, k: usize, pend: &mut Vec<i64>) {
        let p = &self.pieces[k];
        let Some(c) = p.chain else { return };
        if p.is_shut() || p.exp >= self.end || self.pieces.len() >= MAX_PIECES {
            return;
        }
        let next = Piece::shut(&p.who, p.exp, c, p.late);
        let i = self.pieces.len();
        pend.push(next.start * SLOT + i as i64);
        self.pieces.push(next);
        self.amt.push(f64::INFINITY);
    }
}

/// 起点钟点 `clock`（一天里第几分钟，对应 `now`）推到 `t`。
fn clock_at(clock: i64, now: i64, t: i64) -> i64 {
    (clock + (t - now).div_euclid(60)).rem_euclid(1440)
}

/// ★ 推一遍：别的会话各守着自己那份，用完或作废的那一刻并进池子；本会话守着 `w.at` 那份，用完再并进；池子照最先作废的那份用
/// （没开窗的排在开着的后面、头一次用时开窗；延迟切入的最后、还没开始的到点才进）。本会话并进池子以后跟着池子走：池子每换一个号
/// 本会话就换一次，缓存期内用过的号只补写新长的那段，否则整段重写；重写的量也从那个号的额度里出。没有一份能用的那几段，池子要的量
/// 整份算卡住。接在 [`Chain`] 上的份作废了就接下一份；周窗扣光了，那个号到周重置之前用不了。
pub(crate) fn run(pieces: &[Piece], chains: &[Chain], others: &[Guard], w: &Walk) -> Raw {
    let now = w.now;
    let t_end = w.end;
    let mut s = World {
        pieces: pieces.to_vec(),
        amt: pieces.iter().map(|p| p.amt).collect(),
        chains,
        week: chains
            .iter()
            .map(|c| c.week.as_ref().map(|x| (x.left, x.until)))
            .collect(),
        first: chains
            .iter()
            .map(|c| c.week.as_ref().map_or(i64::MIN, |x| x.until))
            .collect(),
        now,
        end: t_end,
        out: Raw {
            rewrite: w.lump,
            ..Raw::default()
        },
    };
    let mut pend: Vec<i64> = Vec::new();
    for k in 0..pieces.len() {
        s.renew(k, &mut pend);
    }
    for &k in &w.warm {
        if k < s.pieces.len() {
            s.open(k, now, &mut pend);
        }
    }
    let mut cache = w.cache.clone();
    let mut ev = Joins::default();
    // 守到视野末尾还没用完的那几份：到末尾还剩多少（交在 `left` 里）。
    let span = (t_end - now) as f64;
    let mut held: Vec<(usize, f64)> = Vec::new();
    for j in 1..w.steps.len() {
        let t = now + j as i64 * STEP;
        if t >= t_end {
            break;
        }
        ev.add(t, w.steps[j] - w.steps[j - 1], 0.0, false, true);
    }
    for g in others {
        let r = g.rate * w.m;
        if g.acct == w.mine || r <= 0.0 {
            continue;
        }
        let mut tt = now;
        if let Some(z) = g.at {
            if s.pieces[z].is_shut() {
                s.open(z, now, &mut pend);
            }
            if !s.pieces[z].is_shut() {
                let a = s.eff(z, now);
                let dt = hold_out(a, r, s.pieces[z].exp, now);
                s.spend(z, r * dt / 60.0, now);
                s.amt[z] = 0.0;
                if dt >= span && s.pieces[z].exp > t_end {
                    held.push((z, a - r * span / 60.0));
                }
                tt = now + dt as i64;
            }
        }
        if tt < t_end {
            ev.push(tt, r, 0.0, false);
        }
    }
    let share = w.share.unwrap_or(0.0);
    let rho = w.peak() + share;
    // 一起守的别的会话几点离开那份、并进池子（守不住 ⇒ 此刻）。
    let mut part = now;
    match w.at {
        _ if w.hold => {
            let back = (0..s.pieces.len())
                .filter(|&i| !s.pieces[i].late && s.amt[i] > 0.0 && s.pieces[i].exp > now)
                .map(|i| s.pieces[i].start.max(now))
                .min()
                .unwrap_or(t_end)
                .min(t_end);
            s.out.stuck += w.demand(now, back);
            if back < t_end {
                ev.push(back, w.rate_at(back), w.lump, true);
            }
        }
        Some(k) if rho > 0.0 => {
            if s.pieces[k].is_shut() {
                s.open(k, w.first_use(share).max(now), &mut pend);
            }
            if s.pieces[k].is_shut() {
                ev.push(now, w.rate_at(now), w.lump, true);
            } else {
                let need = s.eff(k, now) - w.lump;
                s.spend(k, w.lump, now);
                s.amt[k] = 0.0;
                if need <= 0.0 {
                    ev.push(now, w.rate_at(now), -need, true);
                } else {
                    let (dt, mine) = w.guard(need, share, s.pieces[k].exp);
                    s.spend(k, mine, now);
                    s.drain(k, share * dt / 60.0, now);
                    if dt >= span && s.pieces[k].exp > t_end {
                        held.push((k, need - w.demand(now, t_end) - share * span / 60.0));
                    }
                    let t = now + dt as i64;
                    part = t;
                    if t < t_end {
                        ev.push(t, w.rate_at(t), 0.0, true);
                    }
                }
            }
        }
        _ => ev.push(now, w.rate_at(now), w.lump, true),
    }
    if w.rejoin && !w.hold && share > 0.0 && part < t_end {
        ev.push(part, share, 0.0, false);
    }
    let mut evt = ev.at.clone();
    evt.sort_unstable();
    let mut avail: Vec<i64> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        if s.amt[i] > 0.0 && s.pieces[i].exp > now {
            if p.start > now {
                pend.push(p.start * SLOT + i as i64);
            } else {
                avail.push(key(&s.pieces[i], i));
            }
        }
    }
    pend.sort_unstable();
    avail.sort_unstable();
    let mut wakes: Vec<i64> = chains
        .iter()
        .filter_map(|c| c.week.as_ref())
        .flat_map(|x| {
            (0..)
                .map(move |n| x.until + n * x.span)
                .take_while(move |t| *t < t_end)
        })
        .collect();
    wakes.sort_unstable();
    let at_of = |code: i64| (code % SLOT) as usize;
    let (mut d, mut due, mut tau) = (0.0_f64, 0.0_f64, now);
    let (mut ei, mut pi, mut wi) = (0usize, 0usize, 0usize);
    let mut me_in = false;
    let mut my = w.mine.clone();
    // 每一步至少挪掉一样（并进一条 · 进一份 · 开一份 · 用完或作废一份 · 到下一个时刻），封顶照份数与条数。
    let spawn: usize = chains
        .iter()
        .map(|c| ((t_end - now).max(0) / c.span.max(1) + 2) as usize)
        .sum();
    let cap = 4 * (pieces.len() + spawn) + 4 * evt.len() + 16 + 4 * (wakes.len() + spawn);
    let mut steps = 0usize;
    while tau < t_end && steps < cap {
        steps += 1;
        while ei < evt.len() && evt[ei] / SLOT <= tau {
            let q = at_of(evt[ei]);
            if ev.step[q] {
                if me_in {
                    d += ev.rho[q];
                }
            } else {
                d += ev.rho[q];
                due += ev.lump[q];
                me_in |= ev.me[q];
            }
            ei += 1;
        }
        let mut moved = false;
        while pi < pend.len() && pend[pi] / SLOT <= tau {
            let i = at_of(pend[pi]);
            avail.push(key(&s.pieces[i], i));
            pi += 1;
            moved = true;
        }
        if moved {
            avail.sort_unstable();
        }
        while wi < wakes.len() && wakes[wi] <= tau {
            wi += 1;
        }
        let mut head = None;
        let mut p = 0;
        while p < avail.len() {
            let j = at_of(avail[p]);
            if s.amt[j] <= 0.0 || s.pieces[j].exp <= tau {
                avail.remove(p);
                continue;
            }
            if s.usable(j, tau) {
                head = Some(p);
                break;
            }
            p += 1;
        }
        let mut nxt = if ei < evt.len() {
            evt[ei] / SLOT
        } else {
            t_end
        };
        if pi < pend.len() && pend[pi] / SLOT < nxt {
            nxt = pend[pi] / SLOT;
        }
        if wi < wakes.len() && wakes[wi] < nxt {
            nxt = wakes[wi];
        }
        if d <= 0.0 && due <= 0.0 {
            tau = nxt;
            continue;
        }
        let Some(h) = head else {
            s.out.stuck += d * (nxt - tau) as f64 / 60.0 + due;
            due = 0.0;
            tau = nxt;
            continue;
        };
        let k = at_of(avail[h]);
        if s.pieces[k].is_shut() {
            avail.remove(h);
            if s.open(k, tau, &mut pend) {
                avail.push(key(&s.pieces[k], k));
                avail.sort_unstable();
                pend[pi..].sort_unstable();
            }
            continue;
        }
        let who = s.pieces[k].who.clone();
        if me_in && who != my {
            let r = match cache.get(&who) {
                Some(&c) if c > tau => w.grow * (tau - now) as f64 / 60.0,
                _ => w.kfull,
            };
            s.out.rewrite += r;
            due += r;
            cache.insert(my.clone(), tau + w.ttl);
            my.clone_from(&who);
        }
        let a = s.eff(k, tau);
        if due > 0.0 {
            let take = due.min(a);
            s.amt[k] -= take;
            due -= take;
            s.spend(k, take, tau);
            continue;
        }
        let mut end = s.pieces[k].exp.min(nxt);
        let e2 = tau + (a / d * 60.0).ceil() as i64;
        if e2 < end {
            end = e2;
        }
        if end <= tau {
            end = tau + 1;
        }
        let used = (d * (end - tau) as f64 / 60.0).min(a);
        s.amt[k] -= used;
        s.spend(k, used, tau);
        tau = end;
    }
    let mut left: Vec<(String, f64, i64)> = held
        .into_iter()
        .filter(|(_, a)| *a > 0.0)
        .map(|(k, a)| (s.pieces[k].who.clone(), a, s.pieces[k].exp))
        .collect();
    for k in 0..s.pieces.len() {
        if s.pieces[k].is_shut() {
            continue;
        }
        let a = s.eff(k, t_end);
        if a > 0.0 {
            left.push((s.pieces[k].who.clone(), a, s.pieces[k].exp));
        }
    }
    left.sort_by_key(|x| x.2);
    let mut out = s.out;
    out.left = left;
    out
}

// ───────────── 挂进积木库（`lib::rollout`）─────────────

type Bad = Box<EvalAltResult>;

/// 推完的原始量交回策略的样子：`#{stuck, rewrite, weekly: #{号: tok}, left: [[号, tok, 作废时刻]]}`。
pub(crate) fn raw_dynamic(r: &Raw) -> Map {
    let mut weekly = Map::new();
    for (k, v) in &r.weekly {
        weekly.insert(k.as_str().into(), Dynamic::from(*v));
    }
    let left: Array = r
        .left
        .iter()
        .map(|(who, a, exp)| {
            Dynamic::from(vec![
                Dynamic::from(who.clone()),
                Dynamic::from(*a),
                Dynamic::from(*exp),
            ])
        })
        .collect();
    let mut m = Map::new();
    m.insert("stuck".into(), Dynamic::from(r.stuck));
    m.insert("rewrite".into(), Dynamic::from(r.rewrite));
    m.insert("weekly".into(), Dynamic::from(weekly));
    m.insert("left".into(), Dynamic::from(left));
    m
}

// ───────────── `lib::rollout(ctx, plan)`：份数照 ctx 的事实搭 ─────────────

fn rbad(what: &str) -> Bad {
    format!("lib::rollout: {what}").into()
}

/// 表里一格：没有 · `()` ⇒ 空。
fn opt<'a>(m: &'a Map, k: &str) -> Option<&'a Dynamic> {
    m.get(k).filter(|v| !v.is_unit())
}

fn fnum(d: Option<&Dynamic>) -> Option<f64> {
    d.and_then(|d| {
        d.as_float()
            .ok()
            .or_else(|| d.as_int().ok().map(|i| i as f64))
    })
}

/// 一窗按窗长 `span` 一下一下重置：`until` 不在 `t` 之后 ⇒ 一步算到 `t` 之后的那一次重置（不逐窗往后挪）；已在之后 ⇒ 原样。
fn after(until: i64, span: i64, t: i64) -> i64 {
    if until > t {
        return until;
    }
    let span = span.max(1);
    until.saturating_add((t.saturating_sub(until) / span + 1).saturating_mul(span))
}

fn fint(d: Option<&Dynamic>) -> Option<i64> {
    d.and_then(|d| d.as_int().ok())
}

fn fmap(d: Option<&Dynamic>) -> Option<Map> {
    d.and_then(|d| d.clone().try_cast::<Map>())
}

/// 号的长窗（份之外另卡着的那一窗）：证据上有 7d 窗 ⇒ 它（只有 7d 的号也是它自己，从它扣的都记周额度）；
/// 没有 ⇒ 比最短那一窗长一级的那一窗（30 天窗这类，只卡着、不算周额度）；都没有 ⇒ 空。
fn long_of(ws: &[(String, Map, i64)]) -> Option<&(String, Map, i64)> {
    ws.iter().find(|w| w.0 == SLOT_7D).or_else(|| ws.get(1))
}

/// 一个号在 ctx 里的每一窗（`a.windows`：窗口键 ⇒ 那一窗），照窗长（`span`，秒）从短到长；窗长说不出的不算。
fn windows_of(a: &Map) -> Vec<(String, Map, i64)> {
    let mut v: Vec<(String, Map, i64)> = fmap(opt(a, "windows"))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, w)| {
            let w = w.try_cast::<Map>()?;
            let span = fint(opt(&w, "span")).filter(|s| *s > 0)?;
            Some((k.to_string(), w, span))
        })
        .collect();
    v.sort_by_key(|x| x.2);
    v
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

/// 一格上限：数 ⇒ 整天一样；`[#{from, to, v}]` ⇒ 分段，落空取 `dflt`。
fn caps_of(d: &Dynamic, dflt: f64) -> Result<Caps, Bad> {
    if let Some(v) = fnum(Some(d)) {
        return Ok(Caps {
            segs: Vec::new(),
            dflt: v,
        });
    }
    let segs = d
        .clone()
        .try_cast::<Array>()
        .ok_or_else(|| rbad("plan.caps must give a number or segments per window"))?
        .into_iter()
        .map(|s| {
            let m = s
                .try_cast::<Map>()
                .ok_or_else(|| rbad("a cap segment must be a map"))?;
            match (fint(m.get("from")), fint(m.get("to")), fnum(m.get("v"))) {
                (Some(f), Some(t), Some(v)) => Ok((f, t, v)),
                _ => Err(rbad("a cap segment needs from, to and v")),
            }
        })
        .collect::<Result<Vec<_>, Bad>>()?;
    Ok(Caps { segs, dflt })
}

/// 本会话的用速：常态 ＝ `pace`；猛涨 ＝ `bins` 里高过中位数 1.5 倍的那几格的均值（有那几格才有这一态），进出的概率从 `bins` 前后两格数；
/// 此刻在不在猛涨看 `paceShort` · `inflight`。
struct Load {
    pace: f64,
    burst: Option<(f64, f64, f64)>,
    hot: bool,
}

/// `session.bins` 每格几分钟。
const BIN_MIN: f64 = STEP as f64 / 60.0;

impl Load {
    fn of(s: &Map) -> Option<Self> {
        let bins: Vec<Option<f64>> = opt(s, "bins")
            .and_then(|b| b.clone().try_cast::<Array>())
            .map(|a| a.iter().map(|x| fnum(Some(x))).collect())
            .unwrap_or_default();
        let seen: Vec<f64> = bins.iter().flatten().copied().collect();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let pace =
            fnum(opt(s, "pace")).or_else(|| (!seen.is_empty()).then(|| mean(&seen) / BIN_MIN))?;
        let mut load = Load {
            pace,
            burst: None,
            hot: false,
        };
        if seen.len() < 6 {
            return Some(load);
        }
        let base = median(seen.clone())
            .filter(|m| *m > 0.0)
            .unwrap_or(mean(&seen));
        if base <= 0.0 {
            return Some(load);
        }
        let theta = 1.5 * base;
        let highs: Vec<f64> = seen.iter().copied().filter(|b| *b > theta).collect();
        if highs.is_empty() || mean(&highs) / BIN_MIN <= pace {
            return Some(load);
        }
        let (mut nn, mut nb, mut bn, mut bb) = (0.0, 0.0, 0.0, 0.0);
        for pair in bins.windows(2) {
            if let [Some(a), Some(b)] = pair {
                match (*a > theta, *b > theta) {
                    (false, false) => nn += 1.0,
                    (false, true) => nb += 1.0,
                    (true, false) => bn += 1.0,
                    (true, true) => bb += 1.0,
                }
            }
        }
        let up = (nb + 0.5) / (nn + nb + 1.0);
        let down = (bn + 0.5) / (bn + bb + 1.0);
        load.burst = Some((mean(&highs) / BIN_MIN, up, down));
        load.hot = fnum(opt(s, "paceShort")).is_some_and(|p| p > theta / BIN_MIN)
            || fnum(opt(s, "inflight")).is_some_and(|f| f >= 2.0);
        Some(load)
    }

    /// 第 `p` 条路径的每一步用速（`n` 步）。没有猛涨那一态 ⇒ 每一步都是常态。
    fn path(&self, n: usize, p: usize) -> Vec<f64> {
        let Some((hi, up, down)) = self.burst else {
            return vec![self.pace; n];
        };
        let mut x = 0x9E37_79B9_7F4A_7C15_u64 ^ (p as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03);
        let mut uniform = || {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut hot = self.hot;
        (0..n)
            .map(|_| {
                let r = if hot { hi } else { self.pace };
                let u = uniform();
                hot = if hot { u >= down } else { u < up };
                r
            })
            .collect()
    }
}

/// 一种走法：换到（或留在）这个号 · 停发 · 留着、此刻给这个号开窗。
enum Way {
    To(String),
    Hold,
    Warm(String),
}

/// 别的会话用速的几档（照路径轮着取）：量到的值、往下一档、往上一档。
const OTHERS: [f64; 3] = [1.0, 0.5, 1.5];
/// 交回的原始量至多这么大（数组元素 ＋ 表项，照路径减）：沙箱的数组 / 表上限按一个值里所有层加起来算。
const BUDGET: usize = 6000;
/// 视野至多多长（秒）。
const MAX_HORIZON: i64 = 86_400;
/// 交回说不清那一列的原因：这号一窗也没读到过（不补窗、不估 1% ≈ 多少）。
const UNREAD: &str = "unread";

/// 一个号交给定价的几样：1% ≈ 是估的 · 每分钟能供多少（5 小时窗的上限按一天平均，周剩的摊到周重置）· 此刻开着那份剩多少 ·
/// 周剩多少 · 周重置。
struct Summary {
    est: bool,
    rate: f64,
    open: f64,
    week: Option<f64>,
    reset7: Option<i64>,
}

/// ★ `lib::rollout(ctx, plan)`：照 ctx 搭份数，每种走法、每条路径各推一遍，交原始量（不定价）。
/// 量不到本会话的用速（`pace` 与 `bins` 都空）· 一个号的 1% ≈ 都量不到 ⇒ `()`。
pub(crate) fn rollout_entry(pool: &Map, plan: &Map) -> Result<Dynamic, Bad> {
    let ctx = pool;
    let now = fint(opt(ctx, "now")).ok_or_else(|| rbad("pool.now must be an integer"))?;
    let clock = fint(opt(ctx, "clock")).unwrap_or(now.div_euclid(60).rem_euclid(1440));
    let sstr = |m: &Map, k: &str| opt(m, k).and_then(|c| c.clone().into_string().ok());
    let members: Vec<Map> = opt(ctx, "sessions")
        .and_then(|a| a.clone().try_cast::<Array>())
        .ok_or_else(|| rbad("pool.sessions must be an array"))?
        .into_iter()
        .filter_map(|s| s.try_cast::<Map>())
        .filter(|s| opt(s, "once").and_then(|o| o.as_bool().ok()) != Some(true))
        .collect();
    let focus = match sstr(plan, "sid") {
        Some(sid) => members
            .iter()
            .position(|s| sstr(s, "sid").as_deref() == Some(sid.as_str()))
            .ok_or_else(|| rbad(&format!("plan.sid {sid} is not a session in the pool")))?,
        None if members.is_empty() => return Ok(Dynamic::UNIT),
        None => 0,
    };
    let session = members[focus].clone();
    let current = sstr(&session, "current").unwrap_or_default();
    // 固定分号：池里别的会话各在哪个号上（`plan.assign` 没写 ⇒ 在用的号）、用速多少（量不到 ⇒ 池里量到的中位数）。
    let assign = fmap(opt(plan, "assign")).unwrap_or_default();
    let mid_pace = median(
        members
            .iter()
            .filter_map(|s| fnum(opt(s, "pace")))
            .collect(),
    );
    let mut others: BTreeMap<String, f64> = BTreeMap::new();
    for (i, s) in members.iter().enumerate() {
        if i == focus {
            continue;
        }
        let at = sstr(s, "sid")
            .and_then(|sid| sstr(&assign, &sid))
            .or_else(|| sstr(s, "current"));
        if let (Some(at), Some(p)) = (at, fnum(opt(s, "pace")).or(mid_pace)) {
            if p > 0.0 {
                *others.entry(at).or_default() += p;
            }
        }
    }
    let caps = fmap(opt(plan, "caps")).ok_or_else(|| rbad("plan.caps must be a map"))?;
    let dflt = fnum(opt(plan, "dflt")).unwrap_or(100.0);
    let late: Vec<String> = opt(plan, "late")
        .and_then(|l| l.clone().try_cast::<Array>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| x.into_string().ok())
        .collect();
    let ways = opt(plan, "walks")
        .and_then(|l| l.clone().try_cast::<Array>())
        .ok_or_else(|| rbad("plan.walks must be an array"))?
        .into_iter()
        .map(|x| {
            if let Some(m) = x.clone().try_cast::<Map>() {
                return opt(&m, "warm")
                    .and_then(|a| a.clone().into_string().ok())
                    .map(Way::Warm)
                    .ok_or_else(|| rbad("a walk map must be #{warm: account}"));
            }
            match x.into_string() {
                Ok(h) if h == "hold" => Ok(Way::Hold),
                Ok(id) => Ok(Way::To(id)),
                Err(_) => Err(rbad(
                    "each walk is an account, \"hold\" or #{warm: account}",
                )),
            }
        })
        .collect::<Result<Vec<_>, Bad>>()?;
    let want = fint(opt(plan, "paths")).unwrap_or(8).clamp(1, 32) as usize;
    let Some(load) = Load::of(&session) else {
        return Ok(Dynamic::UNIT);
    };
    let accounts: Vec<Map> = opt(ctx, "accounts")
        .and_then(|a| a.clone().try_cast::<Array>())
        .ok_or_else(|| rbad("pool.accounts must be an array"))?
        .into_iter()
        .filter_map(|a| a.try_cast::<Map>())
        .filter(|a| {
            opt(a, "id")
                .and_then(|i| i.clone().into_string().ok())
                .is_some_and(|id| caps.contains_key(id.as_str()))
                && opt(a, "kind")
                    .and_then(|k| k.clone().into_string().ok())
                    .as_deref()
                    != Some("api")
        })
        .collect();
    // 每号的短窗（最短那一窗，份接在它上面）与长窗（再长一级的那一窗，周窗 · 30 天窗）；一窗也没读到过 ⇒ 说不清（不补窗）。
    let wins: Vec<Vec<(String, Map, i64)>> = accounts.iter().map(windows_of).collect();
    let tpp = |w: Option<&(String, Map, i64)>| {
        w.and_then(|w| fnum(opt(&w.1, "tokensPerPct")))
            .filter(|t| *t > 0.0)
    };
    let Some(mid_short) = median(wins.iter().filter_map(|w| tpp(w.first())).collect()) else {
        return Ok(Dynamic::UNIT);
    };
    let mid_long = median(wins.iter().filter_map(|w| tpp(long_of(w))).collect());
    let used_of = |w: &Map| {
        let r = fint(opt(w, "resets"));
        if r.is_some_and(|r| r <= now) {
            0.0
        } else {
            fnum(opt(w, "used")).unwrap_or(0.0)
        }
    };
    let mut pieces = Vec::new();
    let mut chains = Vec::new();
    let mut first: BTreeMap<String, usize> = BTreeMap::new();
    let mut sums: BTreeMap<String, Summary> = BTreeMap::new();
    let mut est = Vec::new();
    let mut unclear: Vec<String> = Vec::new();
    for (a, ws) in accounts.iter().zip(&wins) {
        let id = opt(a, "id")
            .and_then(|i| i.clone().into_string().ok())
            .unwrap_or_default();
        if first.contains_key(&id) {
            continue;
        }
        let refused = fint(opt(a, "refusedUntil")).filter(|r| *r > now);
        if opt(a, "sendable").and_then(|s| s.as_bool().ok()) != Some(true) && refused.is_none() {
            continue;
        }
        let Some(short) = ws.first() else {
            if !unclear.contains(&id) {
                unclear.push(id);
            }
            continue;
        };
        let start = refused.unwrap_or(now);
        let row =
            fmap(caps.get(id.as_str())).ok_or_else(|| rbad("plan.caps.<account> must be a map"))?;
        let span = short.2;
        // 短窗没给上限 ⇒ dflt；长窗没给 ⇒ 同短窗。
        let c5 = match opt(&row, &short.0) {
            Some(d) => caps_of(d, dflt)?,
            None => Caps {
                segs: Vec::new(),
                dflt,
            },
        };
        let k5 = tpp(Some(short)).unwrap_or_else(|| {
            est.push(id.clone());
            mid_short
        });
        let week = match long_of(ws) {
            Some(long) => {
                let c7 = match opt(&row, &long.0) {
                    Some(d) => caps_of(d, dflt)?,
                    None => c5.clone(),
                };
                let k7 = tpp(Some(long)).or(mid_long).unwrap_or(k5);
                let until = after(
                    fint(opt(&long.1, "resets")).unwrap_or(now + long.2),
                    long.2,
                    now,
                );
                let c = c7.at(clock);
                Some(Week {
                    left: (c - used_of(&long.1)).max(0.0) * k7,
                    until,
                    full: c * k7,
                    span: long.2,
                    weekly: long.0 == SLOT_7D,
                })
            }
            None => None,
        };
        let ci = chains.len();
        let lt = late.contains(&id);
        let r5 = fint(opt(&short.1, "resets")).filter(|r| *r > now);
        let piece = match r5 {
            Some(r) => Piece {
                amt: (c5.at(clock) - used_of(&short.1)).max(0.0) * k5,
                start,
                exp: r,
                who: id.clone(),
                weekly: false,
                late: lt,
                chain: Some(ci),
            },
            None => Piece::shut(&id, start, ci, lt),
        };
        let open = if piece.is_shut() {
            0.0
        } else {
            week.as_ref().map_or(piece.amt, |w| piece.amt.min(w.left))
        };
        let rate5 = c5.mean() * k5 / (span as f64 / 60.0);
        let rate = match &week {
            Some(w) => rate5.min(w.left / (((w.until - now) as f64 / 60.0).max(1.0))),
            None => rate5,
        };
        sums.insert(
            id.clone(),
            Summary {
                est: est.last() == Some(&id),
                rate,
                open,
                week: week.as_ref().filter(|w| w.weekly).map(|w| w.left),
                reset7: week.as_ref().filter(|w| w.weekly).map(|w| w.until),
            },
        );
        // 开窗取整挂在 5 小时那一窗下；池外负载照份接着的那一窗的 `away`（点 / 分）。
        let five = ws.iter().find(|w| w.0 == SLOT_5H).map(|w| &w.1);
        let up = five
            .and_then(|w| fmap(opt(w, "windowGrid")))
            .and_then(|g| opt(&g, "up").and_then(|u| u.as_bool().ok()))
            == Some(true);
        chains.push(Chain {
            k: k5,
            cap: c5,
            span,
            clock,
            up,
            week,
        });
        if let Some(o) = fnum(opt(&short.1, "away")).filter(|o| *o > 0.0) {
            *others.entry(id.clone()).or_default() += o * k5;
        }
        first.insert(id, pieces.len());
        pieces.push(piece);
    }
    let horizon = fint(opt(plan, "horizon")).map_or_else(
        || {
            pieces
                .iter()
                .filter(|p| !p.is_shut())
                .map(|p| p.exp + p.chain.map_or(WIN5, |c| chains[c].span))
                .max()
                .unwrap_or(0)
                .max(now + WIN5)
                - now
        },
        |h| h.max(STEP),
    );
    let end = now + horizon.min(MAX_HORIZON);
    let n_steps = ((end - now + STEP - 1) / STEP).max(1) as usize;
    // 守在没推的号上（不在 `plan.caps` · 发不出去）的那几条不进来：它们不吃这里的份。
    others.retain(|id, _| first.contains_key(id));
    let guards: Vec<Guard> = others
        .iter()
        .map(|(id, r)| Guard {
            acct: id.clone(),
            at: first.get(id).copied(),
            rate: *r,
        })
        .collect();
    let we = fnum(opt(&session, "writeExtra")).unwrap_or(WRITE_EXTRA);
    let context = fnum(opt(&session, "context")).unwrap_or(0.0);
    let ttl = fint(opt(&session, "ttl")).unwrap_or(3600);
    let kfull = we * context;
    let grow = we * fnum(opt(&session, "grow")).unwrap_or(0.0);
    let cached = fmap(opt(&session, "cached")).unwrap_or_default();
    let mut cache: BTreeMap<String, i64> = cached
        .iter()
        .filter_map(|(k, v)| {
            fmap(Some(v))
                .and_then(|c| fint(opt(&c, "until")))
                .map(|u| (k.to_string(), u))
        })
        .collect();
    cache.insert(current.clone(), now + ttl);
    let lump = |x: &str| {
        if x == current {
            return 0.0;
        }
        match fmap(cached.get(x)) {
            Some(c)
                if fint(opt(&c, "until")).is_some_and(|u| u > now)
                    && fnum(opt(&c, "tokens")).is_some() =>
            {
                we * (context - fnum(opt(&c, "tokens")).unwrap_or(0.0)).max(0.0)
            }
            _ => kfull,
        }
    };
    // 份数 × 路径 × 走法封顶：先照份数估一条路径交回多大，推之前就减路径；推完照实际大小再减一次。
    let per_path = ways.len() * (6 + sums.len() + 4 * (pieces.len() + chains.len()));
    let room = BUDGET.saturating_sub(8 * sums.len() + ways.len() + 8);
    let n_paths = if load.burst.is_none() && guards.is_empty() {
        1
    } else {
        want.min((room / per_path.max(1)).max(1))
    };
    let paths: Vec<Vec<f64>> = (0..n_paths).map(|p| load.path(n_steps, p)).collect();
    let at_of = |id: &str| {
        first
            .get(id)
            .copied()
            .ok_or_else(|| rbad(&format!("walk account {id} is not usable in this rollout")))
    };
    // 往说不清的号走（换到 · 留在 · 开窗）⇒ 这一种走法不推，交 `()`。
    let blind = |x: &str| unclear.iter().any(|u| u == x);
    let mut runs: Vec<Option<Vec<Raw>>> = Vec::new();
    for way in &ways {
        let skip = match way {
            Way::To(x) => blind(x),
            Way::Hold => false,
            Way::Warm(x) => blind(x) || blind(&current),
        };
        if skip {
            runs.push(None);
            continue;
        }
        let mut per = Vec::new();
        for (p, steps) in paths.iter().enumerate() {
            let m = if guards.is_empty() {
                1.0
            } else {
                OTHERS[p % OTHERS.len()]
            };
            let (target, hold, warm) = match way {
                Way::To(x) => (Some(x.as_str()), false, Vec::new()),
                Way::Hold => (None, true, Vec::new()),
                Way::Warm(x) => (Some(current.as_str()), false, vec![at_of(x)?]),
            };
            let walk = Walk {
                m,
                at: target.map(at_of).transpose()?,
                rho: steps[0],
                share: target.and_then(|x| others.get(x)).map(|o| o * m),
                mine: target.unwrap_or("").to_string(),
                lump: target.map_or(0.0, lump),
                kfull,
                grow,
                cache: cache.clone(),
                ttl,
                now,
                end,
                steps: steps.clone(),
                warm,
                hold,
                rejoin: true,
            };
            per.push(run(&pieces, &chains, &guards, &walk));
        }
        runs.push(Some(per));
    }
    // 交回的原始量撞不了沙箱的上限：照路径算大小，超了就减路径（至少一条）。
    let size = |p: usize| -> usize {
        runs.iter()
            .flatten()
            .map(|r| 6 + r[p].weekly.len() + 4 * r[p].left.len())
            .sum()
    };
    let mut keep = 0;
    let mut total = 8 * sums.len() + ways.len() + 8 + 3 * unclear.len();
    while keep < n_paths && (keep == 0 || total + size(keep) <= BUDGET) {
        total += size(keep);
        keep += 1;
    }
    let base = ways
        .iter()
        .position(|w| matches!(w, Way::To(x) if *x == current))
        .map_or(Dynamic::UNIT, |i| Dynamic::from(i as i64));
    let mut accts = Map::new();
    for (id, s) in &sums {
        let mut m = Map::new();
        m.insert("est".into(), Dynamic::from(s.est));
        m.insert("rate".into(), Dynamic::from(s.rate));
        m.insert("open".into(), Dynamic::from(s.open));
        m.insert("week".into(), s.week.map_or(Dynamic::UNIT, Dynamic::from));
        m.insert(
            "reset7".into(),
            s.reset7.map_or(Dynamic::UNIT, Dynamic::from),
        );
        accts.insert(id.as_str().into(), Dynamic::from(m));
    }
    let mut out = Map::new();
    out.insert("now".into(), Dynamic::from(now));
    out.insert("end".into(), Dynamic::from(end));
    out.insert("paths".into(), Dynamic::from(keep as i64));
    out.insert("base".into(), base);
    out.insert("accts".into(), Dynamic::from(accts));
    out.insert(
        "unclear".into(),
        Dynamic::from(
            unclear
                .iter()
                .map(|id| Dynamic::from(vec![Dynamic::from(id.clone()), Dynamic::from(UNREAD)]))
                .collect::<Array>(),
        ),
    );
    out.insert(
        "runs".into(),
        Dynamic::from(
            runs.iter()
                .map(|r| {
                    r.as_ref().map_or(Dynamic::UNIT, |r| {
                        Dynamic::from(
                            r[..keep]
                                .iter()
                                .map(|x| Dynamic::from(raw_dynamic(x)))
                                .collect::<Array>(),
                        )
                    })
                })
                .collect::<Array>(),
        ),
    );
    Ok(Dynamic::from(out))
}

/// 挂进积木库那一份模块：`lib::rollout(pool, plan)` 与分号那三块（[`super::share::install`]）；注册只在这一处。
pub(crate) fn install(m: &mut rhai::Module) {
    super::share::install(m);
    super::weigh::install(m);
    m.set_native_fn("rollout", |pool: Map, plan: Map| -> Result<Dynamic, Bad> {
        rollout_entry(&pool, &plan)
    });
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/rollout_tests.rs"]
mod tests;
