//! ★ 池子一判：整池交策略 `decide(pool)` 一次，照它交的 `plan` 给每个成员做动作。后端没有任何换号的想法 ——
//! 上限、软硬、启用延迟、怎么分号都在策略里（策略调积木库 `src/shared/accounts/rotation/lib.rhai`）。
//! 后端只认事实上发不发得出去（策略挑的照 [`usable`]（[`standing::sendable`]）；用户点名的号照 [`named`]（[`standing::reachable`]，本地记的被拒不挡））、
//! 用户拖出来的顺序、停发、出错兜底。
//! 纯函数：不读钟、不写盘；真用与推演调的都是 [`turn`]。

use super::standing;
use super::{Acct, Member, Pool};
use crate::accounts::rotation::strategy::Fail;
use serde_json::Value;
use std::collections::BTreeMap;

/// 某号某窗读数到 n 再来问（按读数叫醒）。
#[derive(Debug, Clone, PartialEq)]
pub struct WakeWhen {
    pub(crate) acct: String,
    /// 窗口键（这号有的哪一窗：`5h` · `7d` · `30d` …）。
    pub(crate) w: String,
    pub(crate) used_at_least: f64,
}

/// 策略这一判交出的（整池一份）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Verdict {
    /// 每条会话的先后：先后即想用的先后；不在里面 ＝ 此刻不给它用。
    pub(crate) plan: BTreeMap<String, Vec<String>>,
    /// 一次性会话取号的先后。
    pub(crate) guest: Vec<String>,
    /// 每条会话一个理由（`#{code, …}`）。
    pub(crate) why: BTreeMap<String, Value>,
    /// 每个号一个理由。
    pub(crate) note: BTreeMap<String, Value>,
    /// `plan[sid]` 里一个都用不了时那条停到几点（不给 ⇒ 停到最早有号事实上发得出去的时刻）。
    pub(crate) hold_until: BTreeMap<String, u64>,
    /// 几点再来问（按时刻叫醒）。
    pub(crate) wake_at: Option<u64>,
    /// 读数到哪再来问（按读数叫醒）。
    pub(crate) wake_when: Vec<WakeWhen>,
    /// 策略要跨判记的小东西（整池一份；后端原样存回、下一判原样交回）。
    pub(crate) memo: Option<Value>,
}

/// 策略那一侧（沙箱里的脚本，或判据里的假策略）。
pub trait Strategy {
    /// 出错 · 超时 · 形状不对 ⇒ `Err`（这一判整池走兜底）。
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail>;
    /// 声明了「结论会随时间变」：没约时刻时后端每 [`FALLBACK_STEP`] 来问一次。
    fn time_varying(&self) -> bool {
        false
    }
    /// 这一趟推演给策略的耗时用完了（推演停在那里）。
    fn exhausted(&self) -> bool {
        false
    }
}

/// 一条会话此刻量出来的（交给策略的那条 `sessions[i]` 里；量不到的空着）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Me {
    /// 用速：折合输入 token / 分（最近半小时的平均）。
    pub(crate) pace: Option<f64>,
    /// 短窗用速：同一口径，最近 5 分钟（会话记满 2 分钟才给）。
    pub(crate) pace_short: Option<f64>,
    /// 在途：最近 5 分钟平均几发同时在途（子 agent · 工作流的请求带本会话标识，一并算）。
    pub(crate) inflight: Option<f64>,
    /// 最近 6 小时每 10 分钟用了多少（折合输入 token），36 格、旧的在前；会话记到之前的格空着。
    pub(crate) bins: Vec<Option<f64>>,
    /// 起伏：一段一段比的 σ/μ。
    pub(crate) spread: Option<f64>,
    /// 上下文：最近一发的 输入 ＋ 写缓存 ＋ 读缓存（token）。
    pub(crate) context: Option<u64>,
    /// 写缓存比读缓存多的倍数（写缓存那一档的）。
    pub(crate) write_extra: Option<f64>,
    /// 缓存留多久（秒，同一档）。
    pub(crate) ttl: Option<u64>,
    /// 上下文每分钟长多少（token / 分）。
    pub(crate) grow: Option<f64>,
    /// 本会话在各号上的缓存（还没过期的；照号名排）。
    pub(crate) cached: Vec<PromptCache>,
}

/// 本会话在一个号上的缓存：留到几点 · 当时的上下文多长。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PromptCache {
    pub(crate) account: String,
    pub(crate) until: u64,
    pub(crate) tokens: u64,
}

/// 结论。
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Use(String),
    /// 停发到 `until`；`account` 是到时最早恢复的那个号（说得出才有）。
    Hold {
        until: Option<u64>,
        account: Option<String>,
    },
}

/// 策略交的那一条会话的先后没法照用、只那一条兜底的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// `plan` 里没有这条会话（一次性会话：没给 `guest`）。
    Missing,
    /// 给了别家的号（一个会话只用本家的号）。
    Foreign(String),
    /// 给了这条会话先不用的号。
    Off(String),
}

/// 一个成员这一判的结论。
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
    pub sid: String,
    pub pick: Pick,
    /// 这一判之后在用的号（停发 ⇒ 不变）。
    pub current: String,
    /// 这一判之后拖出来的顺序（轮到时用不了的丢掉）。
    pub temp: Vec<String>,
    /// 这一判丢掉的拖出来的条目。
    pub skipped: Vec<String>,
    /// 照它执行的那一份先后（策略交的；兜底 ⇒ 兜底那一份）。
    pub order: Vec<String>,
    /// 策略给这一条的理由。
    pub why: Option<Value>,
    /// 这一号来自用户拖出来的顺序。
    pub from_temp: bool,
    /// 只这一条兜底的原因（整池兜底不在这里，在 [`Decision::strategy_error`]）。
    pub fault: Option<Fault>,
}

/// 整池一判的结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// 每个成员一条，照池里成员的先后。
    pub seats: Vec<Seat>,
    /// 策略给号的理由。
    pub note: BTreeMap<String, Value>,
    /// 下一个已知节点（重置 · 被拒到期 · 挡着的到期 · 策略约的时刻 · 停发到期）。
    pub tn: Option<u64>,
    /// 策略约的读数。
    pub wake_when: Vec<WakeWhen>,
    /// 策略交的 memo（出错 ⇒ 池子原来那一份）。
    pub memo: Option<Value>,
    pub strategy_error: Option<Fail>,
    /// 这一判要开窗的号（[`warm_list`]：照事实，策略不交）；执行这一判的那一处交开窗那一处发一句。
    pub(crate) warm: Vec<String>,
    /// 一次性会话取号的先后（策略交的；出错 ⇒ 空）：调度记下，一次性会话进来照它取、不重判。
    pub(crate) guest: Vec<String>,
}

/// 理由结构里的码（`#{code, …}` 那一格；不是这一形 ⇒ 空）。
pub fn reason_code(r: &Value) -> Option<&str> {
    r.get("code").and_then(Value::as_str)
}

impl Decision {
    /// 会话 `sid` 那一条。
    pub fn seat(&self, sid: &str) -> Option<&Seat> {
        self.seats.iter().find(|s| s.sid == sid)
    }
}

/// 策略声明了结论随时间变、又没约时刻 ⇒ 每隔这么久来问一次。
pub(crate) const FALLBACK_STEP: u64 = 15 * 60;

/// ★ `agent` 那一家号名 `a` 的那一行在事实里第几个（号按（家, 号名）认的唯一一处：两家可以有同名的号）。
/// 判 · 推演 · 中转那一侧 · 出口找号都照它（[`fact`] · [`fact_mut`]）。
pub fn fact_at(f: &[Acct], agent: &str, a: &str) -> Option<usize> {
    f.iter().position(|x| x.agent == agent && x.id == a)
}

/// `agent` 那一家的号 `a`（[`fact_at`]）。
pub fn fact<'a>(f: &'a [Acct], agent: &str, a: &str) -> Option<&'a Acct> {
    fact_at(f, agent, a).map(|i| &f[i])
}

/// [`fact`] 那一行，改得动。
pub fn fact_mut<'a>(f: &'a mut [Acct], agent: &str, a: &str) -> Option<&'a mut Acct> {
    fact_at(f, agent, a).map(move |i| &mut f[i])
}

/// 号表那一侧：号表里一个号走哪个路由名（同会话那一条与事实的 `agent`；说家的是 [`of_kind`]）：清单那一格（缺 ⇒ 缺省那一家，
/// [`crate::agents::account_kind_among`]）那一家起会话那一面的路由名；说不出 ⇒ `None`。注册表照参数交（判据交替身家）。
pub fn route_among(
    reg: &[crate::agents::Adapter],
    m: &acct_core::ManifestAccount,
) -> Option<&'static str> {
    let kind = crate::agents::account_kind_among(reg, m.agent.as_deref())?;
    crate::agents::launch_face_among(reg, kind).map(|f| f.adapter_id)
}

/// ★ 号表里一个号属不属于 `kind` 那一家（按家认的唯一一处）：清单那一格（缺 ⇒ 缺省那一家，[`crate::agents::account_kind_among`]）
/// 是这一家 ⇒ 属；账号 0（不设号目录 ＝ 每一家各自本来那一份登录）哪一家都算。
pub fn of_kind(reg: &[crate::agents::Adapter], m: &acct_core::ManifestAccount, kind: &str) -> bool {
    m.config_dir.is_none()
        || crate::agents::account_kind_among(reg, m.agent.as_deref()) == Some(kind)
}

/// ★ 号表那一侧的（路由名, 号名）找号（唯一一处；探测 · 换号那一侧都照它）：路由名 `agent` 那一家号名 `id` 的那一条
/// （路由名先换成家，[`crate::agents::kind_of_route_among`]，再照 [`of_kind`] 认；认不出的路由名原样当家名比）。
pub fn in_route_among<'a>(
    reg: &[crate::agents::Adapter],
    lib: &'a acct_core::AccountBook,
    agent: &str,
    id: &str,
) -> Option<&'a acct_core::ManifestAccount> {
    let kind = crate::agents::kind_of_route_among(reg, agent);
    lib.accounts
        .iter()
        .find(|m| of_kind(reg, m, kind) && m.route_id().as_deref() == Some(id))
}

/// `agent` 那一家的号（照事实的先后）：一个会话只在这几个里判。
pub fn mine<'a>(f: &'a [Acct], agent: &'a str) -> impl Iterator<Item = &'a Acct> + Clone + 'a {
    f.iter().filter(move |x| x.agent == agent)
}

/// 策略交的先后里头一个只属别家的号（本家没有这个号名、别家有）。
fn foreign<'a>(order: &'a [String], f: &[Acct], agent: &str) -> Option<&'a String> {
    order
        .iter()
        .find(|a| fact(f, agent, a).is_none() && f.iter().any(|x| x.id == **a))
}

/// 开窗那一判为什么这样（码；那一句由出口照码写）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarmWhy {
    /// 按量号：没有窗可开。
    Api,
    /// 订阅号证据上没有 5 小时窗（只有周窗 · 30 天窗）：没有窗可开。
    NoFive,
    /// 被拒着。
    Refused,
    /// 要重新登录（续令牌一时没成也算，那时带几点再试）。
    Login,
    /// 缺 key。
    Key,
    /// 那一家不归我方续的账号 0、令牌快过期 / 过期了（等那一家自己续）。
    BaseUntouched,
    /// 在超额上兜着。
    Overage,
    /// 用满了：0 ＝ 这号最短的那一窗（5 小时）· 1 ＝ 更长的窗（周窗 · 30 天窗）。
    Full(usize),
    /// 5 小时窗在计时。
    Ticking,
    /// 5 小时窗没在计时（已过重置时刻 · 没开过；事实里两者都没有重置时刻，那一句由出口照显示态挑）。
    NoWindow,
    /// 说不清（订阅号回看期里一份带窗的读数都没有）：发 ⇒ 回看期里没读过这号，发一句才有事实；等 ⇒ 读过仍说不清，等那一份满 7 天（说不清的号没有一窗可量窗长，取回看期的下限）。
    Unknown,
}

/// 开窗那一判：发一句 · 等（`until` ＝ 几点又该看；说不出 ⇒ 空，出口自己定过多久再看）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarmVerdict {
    Send(WarmWhy),
    Wait { until: Option<u64>, why: WarmWhy },
}

/// ★ 一个号此刻要不要发一句让 5 小时窗开始计时（唯一一处：一判交的 `warm` 照它挑，`quota-read` 每号的 `warm` 照它写）。
/// 只发这样的号：订阅号 · 此刻发得出去 · 5 小时窗没在计时（没见过重置时刻 · 重置时刻已过），或说不清、回看期里没读过。
/// 号的 5 小时窗由第一发触发：在计时的窗不会因多发一句提前或推后，发了白花。
/// 发不出去的等到它又发得出去（[`standing::sendable_again`]）。
pub fn warm_verdict(x: &Acct, t: u64) -> WarmVerdict {
    use crate::quota::facts::FactWhy;
    if !standing::sendable(x, t) {
        let barred = x
            .barred
            .filter(|b| b.until.is_none_or(|u| u > t))
            .map(|b| b.why);
        let why = if x.refused_until.is_some_and(|u| u > t) {
            WarmWhy::Refused
        } else {
            match barred {
                Some(FactWhy::Login) => WarmWhy::Login,
                Some(FactWhy::Key) => WarmWhy::Key,
                Some(FactWhy::BaseUntouched) => WarmWhy::BaseUntouched,
                Some(FactWhy::Overage) => WarmWhy::Overage,
                // 上游说的确定用不了 · 本地号只落在按量号上：按量号没有窗可开。
                Some(FactWhy::Billing | FactWhy::KeyRejected | FactWhy::Local) => WarmWhy::Api,
                Some(FactWhy::Refused) => WarmWhy::Refused,
                Some(FactWhy::Used) | None => {
                    // 用满的里有比最短那一窗长的 ⇒ 1。
                    let shortest = x.windows.values().map(|w| w.span).min();
                    let long = standing::full_at(x, t).any(|(_, w)| Some(w.span) > shortest);
                    WarmWhy::Full(usize::from(long))
                }
            }
        };
        return WarmVerdict::Wait {
            until: standing::sendable_again(x, t),
            why,
        };
    }
    if x.api {
        return WarmVerdict::Wait {
            until: None,
            why: WarmWhy::Api,
        };
    }
    // 说不清的订阅号照发一次：回看期里没读过 ⇒ 发（读回来就有了事实）；读过仍说不清 ⇒ 等那一份读数满 7 天，不反复发。
    if !x.known() {
        let kept = crate::quota::ledger::LOOKBACK_FLOOR;
        return match x.read_at.filter(|r| t.saturating_sub(*r) <= kept) {
            Some(r) => WarmVerdict::Wait {
                until: Some(r + kept),
                why: WarmWhy::Unknown,
            },
            None => WarmVerdict::Send(WarmWhy::Unknown),
        };
    }
    // 证据上没有 5 小时窗（只有周窗 · 30 天窗）：没有窗可开。
    if x.win(super::FIVE_H).is_none() {
        return WarmVerdict::Wait {
            until: None,
            why: WarmWhy::NoFive,
        };
    }
    match x.win(super::FIVE_H).and_then(|w| w.resets) {
        Some(r) if r > t => WarmVerdict::Wait {
            until: Some(r),
            why: WarmWhy::Ticking,
        },
        _ => WarmVerdict::Send(WarmWhy::NoWindow),
    }
}

/// 这个号此刻该开窗：[`warm_verdict`] 说发。
pub(crate) fn warmable(x: &Acct, t: u64) -> bool {
    matches!(warm_verdict(x, t), WarmVerdict::Send(_))
}

/// ★ `agent` 那一家的会话此刻用得了 `a`（唯一一处：判的候选与会话顺序都照它）：会话没把它先去掉 · 本家的号里有它 · 事实上发得出去。
pub(crate) fn usable(agent: &str, off: &[String], facts: &[Acct], a: &str, t: u64) -> bool {
    !off.iter().any(|x| x == a) && fact(facts, agent, a).is_some_and(|x| standing::sendable(x, t))
}

/// ★ `agent` 那一家的会话此刻照发得了用户点名的 `a`（唯一一处：钉住的号 · 拖出来的先后 · 「现在用」照它）：会话没把它先去掉 · 本家的号里有它 ·
/// [`standing::reachable`]（本地记的被拒到几点不挡）。
pub(crate) fn named(agent: &str, off: &[String], facts: &[Acct], a: &str, t: u64) -> bool {
    !off.iter().any(|x| x == a) && fact(facts, agent, a).is_some_and(|x| standing::reachable(x, t))
}

/// ★ 会话顺序里一格排在「接下来」（唯一一处：[`lineup_of`] 的先后与帧面分组都照它）：在拖出来的先后 `temp` 里 ⇒ [`named`]
/// （一判执行时正是照它挑）；否则 [`usable`]。
pub fn ready(
    agent: &str,
    off: &[String],
    temp: &[String],
    facts: &[Acct],
    a: &str,
    t: u64,
) -> bool {
    if temp.iter().any(|x| x == a) {
        named(agent, off, facts, a, t)
    } else {
        usable(agent, off, facts, a, t)
    }
}

/// ★ 这个成员钉住的号这一判留不留（唯一一处：[`choose`] 与交给策略的 `keep` 都照它）：钉住了 · 这一发没试过它 · [`named`]。
pub(crate) fn keeps(m: &Member, agent: &str, facts: &[Acct], t: u64) -> bool {
    m.pinned() && asked(m, agent, facts, &m.current, t)
}

/// 这个成员这一发照发得了点名的 `a`：这一发没试过它 · [`named`]（钉住的号与拖出来的先后在一判执行时都照它）。
fn asked(m: &Member, agent: &str, facts: &[Acct], a: &str, t: u64) -> bool {
    !m.tried.iter().any(|x| x == a) && named(agent, &m.off, facts, a, t)
}

/// 会话的顺序：第一格 ＝ 在用的号，往下照拖出来的 · 策略交的先后（各照 [`ready`]），余下的与先不用的沉底（照号的先后）；只排会话那一家的号。
pub fn lineup_of(
    agent: &str,
    current: &str,
    off: &[String],
    s: &Seat,
    facts: &[Acct],
    t: u64,
) -> Vec<String> {
    lineup_by(agent, current, off, &s.temp, s.order.iter(), facts, t)
}

/// 不轮换的会话的顺序：第一格 ＝ 在用的号，往下照号的先后，此刻用不了的与先不用的沉底（没有策略交的先后）；只排 `agent` 那一家的号。
pub fn plain_lineup(
    agent: &str,
    current: &str,
    off: &[String],
    facts: &[Acct],
    t: u64,
) -> Vec<String> {
    lineup_by(agent, current, off, &[], std::iter::empty(), facts, t)
}

/// 第一格在用的号，往下拖出来的 `temp` · `prefer` 里 [`ready`] 的，再照本家号的先后：排得上的在前，余下的沉底。
fn lineup_by<'a>(
    agent: &'a str,
    current: &str,
    off: &[String],
    temp: &'a [String],
    prefer: impl Iterator<Item = &'a String>,
    facts: &'a [Acct],
    t: u64,
) -> Vec<String> {
    let mut out = vec![current.to_string()];
    let ids: Vec<&String> = mine(facts, agent).map(|x| &x.id).collect();
    let ok = temp
        .iter()
        .chain(prefer)
        .chain(ids.iter().copied())
        .filter(|a| ready(agent, off, temp, facts, a, t));
    for a in ok.chain(ids.iter().copied()) {
        if !out.contains(a) {
            out.push(a.clone());
        }
    }
    out
}

/// ★ 这一判要开窗的号（开窗什么时候发只在这里定，策略不交）：池子那一家的号里 [`warmable`] 的，
/// 池里每个成员此刻上限都是 0 的号不算（[`super::zero_cap`]：用户说了不用）。照事实的先后。
fn warm_list(pool: &Pool) -> Vec<String> {
    let (agent, t) = (pool.agent.as_str(), pool.now);
    mine(&pool.accounts, agent)
        .filter(|x| warmable(x, t))
        .filter(|x| {
            !pool
                .members
                .iter()
                .all(|m| super::zero_cap(&pool.settings, &m.start, &x.id, pool.clock))
        })
        .map(|x| x.id.clone())
        .collect()
}

/// `agent` 那一家（去掉 `off` 的）里最早又发得出去的号与时刻（停发照它）；说不出 ⇒ 空。
fn earliest<'a>(
    facts: &'a [Acct],
    agent: &'a str,
    off: &[String],
    t: u64,
) -> Option<(u64, &'a str)> {
    let mut best: Option<(u64, &str)> = None;
    for x in mine(facts, agent).filter(|x| !off.contains(&x.id)) {
        if let Some(at) = standing::sendable_again(x, t) {
            if best.is_none_or(|(b, _)| at < b) {
                best = Some((at, &x.id));
            }
        }
    }
    best
}

/// 一个成员照它那一份先后定下的：结论 · 之后在用的号与拖出来的顺序 · 丢掉的拖出来的条目 · 是不是拖出来的那个。
struct Chosen {
    pick: Pick,
    current: String,
    temp: Vec<String>,
    skipped: Vec<String>,
    from_temp: bool,
}

/// ★ 一个成员的执行（唯一一处）：钉住的号照 [`keeps`] 留；该换时（钉住的留不住了 ·
/// 没钉住又不在候选里）先照拖出来的先后，第一个照发得了的被选中（排在它前面的丢掉）；否则取 `order` 里第一个对它发得出去的（`send`）；
/// 都没有 ⇒ 停到 `hold_until` 或最早恢复。
#[expect(
    clippy::too_many_arguments,
    reason = "一个成员 · 策略那一份先后与停到几点 · 事实与此刻 · 两种「用得了」（策略挑的 · 用户点名的）各从不同处来"
)]
fn choose(
    m: &Member,
    order: &[String],
    hold_until: Option<u64>,
    facts: &[Acct],
    agent: &str,
    t: u64,
    send: &dyn Fn(&str) -> bool,
    named: &dyn Fn(&str) -> bool,
) -> Chosen {
    let cands: Vec<&String> = order.iter().filter(|a| send(a)).collect();
    let c = m.current.as_str();
    let mut temp = m.temp.clone();
    let mut skipped = Vec::new();
    let keep = keeps(m, agent, facts, t);
    let mut chosen: Option<String> = keep.then(|| c.to_string());
    if !keep && !cands.iter().any(|a| *a == c) {
        temp.retain(|a| a != c);
        if let Some(i) = temp.iter().position(|a| named(a)) {
            skipped = temp[..i].to_vec();
            temp.drain(..i);
            chosen = Some(temp[0].clone());
        }
    }
    let from_temp = chosen.is_some();
    let pick = match chosen.or_else(|| cands.first().map(|a| (*a).clone())) {
        Some(a) => Pick::Use(a),
        None => {
            let best = earliest(facts, agent, &m.off, t);
            Pick::Hold {
                until: hold_until.or(best.map(|b| b.0)),
                account: best.map(|b| b.1.to_string()),
            }
        }
    };
    // 留着拖出来的那个号（它排在拖出来的顺序最前）也算来自拖出来的顺序。
    let from_temp = from_temp
        || (pick == Pick::Use(c.to_string()) && temp.first().map(String::as_str) == Some(c));
    let current = match &pick {
        Pick::Use(a) => a.clone(),
        Pick::Hold { .. } => m.current.clone(),
    };
    Chosen {
        pick,
        current,
        temp,
        skipped,
        from_temp,
    }
}

/// 兜底那一份先后：在用的号，再照设置的号列表、再照本家号的先后；只排本家的号，
/// 头里此刻上限为 0 的号不列（[`super::zero_cap`]：用户说了不用的号，不因策略出错用上）。
fn fallback_order(m: &Member, pool: &Pool) -> Vec<String> {
    let (agent, facts) = (pool.agent.as_str(), pool.accounts.as_slice());
    let mut order: Vec<String> = Vec::new();
    let ids = std::iter::once(m.current.as_str())
        .chain(super::listed_ids(&pool.settings, &m.start))
        .chain(mine(facts, agent).map(|x| x.id.as_str()));
    for a in ids {
        if fact(facts, agent, a).is_some()
            && !order.iter().any(|x| x == a)
            && !super::zero_cap(&pool.settings, &m.start, a, pool.clock)
        {
            order.push(a.to_string());
        }
    }
    order
}

/// 策略给这条会话的先后照用不了的原因（头一个出问题的号）：别家的号 · 这条先不用的号。
fn fault_of(order: &[String], m: &Member, facts: &[Acct], agent: &str) -> Option<Fault> {
    if let Some(a) = foreign(order, facts, agent) {
        return Some(Fault::Foreign(a.clone()));
    }
    order
        .iter()
        .find(|a| m.off.contains(a))
        .map(|a| Fault::Off(a.clone()))
}

/// ★ 池子一判（唯一一处）：整池交策略一次，照它交的 `plan` 给每个成员执行（[`choose`]）。
/// 策略出错 · 超时 · 形状不对 ⇒ 每个成员兜底（[`fallback_order`]），带 `strategy_error`；
/// `plan` 漏了某条 · 给了别家或先不用的号 ⇒ 只那一条兜底，带 [`Fault`]。一次性会话照 `guest` 取。
pub fn turn(pool: &Pool, p: &dyn Strategy) -> Decision {
    let (agent, facts, t) = (pool.agent.as_str(), pool.accounts.as_slice(), pool.now);
    let (v, strategy_error) = match p.decide(pool) {
        Ok(v) => (v, None),
        Err(e) => (
            Verdict {
                memo: pool.memo.clone(),
                ..Verdict::default()
            },
            Some(e),
        ),
    };
    let mut tn: Vec<u64> = Vec::new();
    let mut seats = Vec::new();
    for m in &pool.members {
        let given = if m.once {
            (!v.guest.is_empty()).then_some(&v.guest)
        } else {
            v.plan.get(&m.sid)
        };
        let fault = match (&strategy_error, given) {
            (Some(_), _) => None,
            (None, None) => Some(Fault::Missing),
            (None, Some(o)) => fault_of(o, m, facts, agent),
        };
        let (order, hold) = match given {
            Some(o) if strategy_error.is_none() && fault.is_none() => {
                (o.clone(), v.hold_until.get(&m.sid).copied())
            }
            _ => (fallback_order(m, pool), None),
        };
        let send = |a: &str| !m.tried.iter().any(|x| x == a) && usable(agent, &m.off, facts, a, t);
        let ask = |a: &str| asked(m, agent, facts, a, t);
        let c = choose(m, &order, hold, facts, agent, t, &send, &ask);
        if let Pick::Hold { until: Some(u), .. } = &c.pick {
            tn.push(*u);
        }
        seats.push(Seat {
            sid: m.sid.clone(),
            pick: c.pick,
            current: c.current,
            temp: c.temp,
            skipped: c.skipped,
            order,
            why: v.why.get(&m.sid).cloned(),
            from_temp: c.from_temp,
            fault,
        });
    }
    // 下一个已知节点。
    for x in mine(facts, agent) {
        tn.extend(x.windows.values().filter_map(|w| w.resets));
        tn.extend(x.refused_until);
        tn.extend(x.barred.and_then(|b| b.until));
    }
    match v.wake_at {
        Some(n) if n > t => tn.push(n.max(t + 60)),
        _ if p.time_varying() => tn.push(t + FALLBACK_STEP),
        _ => {}
    }
    let warm = warm_list(pool);
    Decision {
        seats,
        note: v.note,
        tn: tn.into_iter().filter(|x| *x > t).min(),
        wake_when: v.wake_when,
        memo: v.memo,
        strategy_error,
        warm,
        guest: v.guest,
    }
}

/// 「现在用 a」（用户的手动操作）：[`named`] 认得 ⇒ 放到拖出来的顺序最前、换过去；
/// 认不得 ⇒ 不改：不是本家的号 · 这条会话先不用它 ⇒ 不回时刻，不 `reachable` ⇒ 回 [`standing::reachable_again`]。策略的上限不拦它。
pub fn use_now(
    m: &Member,
    agent: &str,
    facts: &[Acct],
    t: u64,
    a: &str,
) -> Result<Member, Option<u64>> {
    if !named(agent, &m.off, facts, a, t) {
        return Err(fact(facts, agent, a)
            .filter(|_| !m.off.iter().any(|b| b == a))
            .and_then(|x| standing::reachable_again(x, t)));
    }
    let mut s = m.clone();
    s.temp.retain(|b| b != a);
    s.temp.insert(0, a.to_string());
    s.current = a.to_string();
    Ok(s)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/decide_tests.rs"]
mod tests;
