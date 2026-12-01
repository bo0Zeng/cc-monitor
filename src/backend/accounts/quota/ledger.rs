//! 额度账：这台每个号最近一次看到的额度快照 ＋ 看到的时刻，落 `~/.cc-monitor/quota.json`。
//!
//! - 同一种事实两个来源：中转经手的回包头（上游选择的 `observe` 交到 [`record_seen`]，来源 `headers`）· 官方客户端报的用量
//!   （帧命令 `quota-probe` 交到 [`record_probe`]，来源 `usage`）。两者记进同一条账：**按窗口合并**（同名窗口新的盖旧的，只有用量同一窗里取大 —— 不退款，小的是后发先到；
//!   别的窗口留着），每个窗口记自己几点、从哪看到的；状态 · 被拒 · 卡在哪 · 超额那几格只有回包头说得出，只随它变 ——
//!   只有一处例外：官方客户端后来又报了一份带窗的用量 ⇒ 被拒那一记不再作数（上游这一回答过了，用满的那几窗照窗判）。
//! - 两个写者（常驻里的中转 · 一次性的 CLI）可能在两个进程里：「读盘 → 合并 → 原子替换」只在 [`merge_under`] 一处、在跨进程锁里做，
//!   谁也冲不掉谁的窗口（中转那一路只试那把锁、不等；本进程落的盯目录那一口认得出，[`landed_here`]）。常驻那份内存账在用的那一刻比一次盘上的戳（不定时）：别人写过就读进来合并。
//! - 「变了」只看显示得出来的几格（各窗口取整的百分比 · 重置时刻 · 状态 · 被拒 · 卡在哪 · 超额）：变了才推一帧、才立刻落盘；
//!   没变的观测只刷新内存里的时刻（本进程照落点记着没落的那几条，`quota-read` 叠着它读），盘上那份的时刻至多落后 [`SEEN_FLUSH`] 秒；
//!   正常退出时 [`flush_seen`] 落一次（状态文件不去抖）。
//! - 很久没流量的号照实只有「最后一次看到是几点」，不编。
//! - 每个窗口另记「1% ≈ 多少用量」（[`Observed::per_pct`]）：只有中转那一路量得出（[`super::spend`]），量出来那一刻记下；
//!   换了窗口照留（同一个号的 1% 一样大），量出来超过 [`PER_PCT_KEPT`] 秒就不作数（套餐可能换了）。

use crate::agents::{QuotaReading, QuotaStatus};
use crate::common::said::Said;
use crate::platform::fs::{Own, Ro, Stamp};
use copy_core::copy_text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE_NAME: &str = relay_route_core::file_name_of(relay_route_core::QUOTA_LEDGER_REL);

/// 显示没变时，盘上那份「看到的时刻」至多落后这么多秒（取声明那一层的 `SEEN_FLUSH_MS`）；没落的那几条另在正常退出时落（[`flush_seen`]）。
pub(crate) const SEEN_FLUSH: u64 = relay_route_core::SEEN_FLUSH_MS / 1000;

/// 一个号的一条账。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observed {
    /// 路由第 1 段（哪一家）。
    pub agent: String,
    /// 路由第 2 段（哪个号；`_` ＝ 起会话时没说是哪个号）。
    pub account: String,
    /// 最后一次看到这个号（任何一个来源）的时刻（unix 秒）。
    pub seen_at: u64,
    pub reading: QuotaReading,
    /// 各窗口最后一次几点、从哪看到的（窗口名 → …）；没列的窗口 ＝ 与 `seen_at` 同一刻、来自回包头。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub windows_seen: BTreeMap<String, WindowSeen>,
    /// 各窗口用量的走势（窗口名 → …）：估「几点到」只按它（[`Observed::eta`]）。只在账上，不上 `quota-read`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trend: BTreeMap<String, Trend>,
    /// 各窗口量出来的「1% ≈ 多少用量」（窗口名 → …）：读只经 [`Observed::tokens_per_pct`]。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub per_pct: BTreeMap<String, PerPct>,
    /// 各窗口换窗的历史（窗口名 → …）：周剩几点 · 开窗取整往哪边只按它（[`Observed::weekly_left_at_reset`] ·
    /// [`Observed::window_grid`]）。只在账上，不上 `quota-read`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub history: BTreeMap<String, History>,
    /// 到点重读没成的那几窗（窗口名 → 它过了的那个重置时刻）：显示照它写「未读到」、不再写「读取中」，到点那一处照 [`Self::reread_miss`] 退避再问。
    /// 只对那一刻作数：窗口读到了新的重置时刻 ⇒ 并账时那一记不留（[`merge`]）。只在账上，不上 `quota-read`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reread_failed: BTreeMap<String, u64>,
    /// 这号最近一次到点重读没成：几点 · 第几次 · 为什么（[`record_reread_failed`] 记的）。`reread_failed` 空了（读到新数）⇒ 一起消。
    /// 只在账上，不上 `quota-read`（显示态照它写「为什么」）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reread_miss: Option<RereadMiss>,
}

/// 到点重读为什么没成。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RereadWhy {
    /// 这号要重新登录（上游说令牌不认）。
    Login,
    /// 查用量那一发没在期限里说完（多半是网络不通）。
    Unreachable,
    /// 别的（退出码非零 · 读不懂 · 读回来那一窗没换）。
    Failed,
}

/// 这号最近一次到点重读没成。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RereadMiss {
    /// 没成那一刻（unix 秒）。
    pub at: u64,
    /// 连着没成了几次（读到新数归零）。
    pub tries: u32,
    pub why: RereadWhy,
}

/// 到点重读没成之后隔多久再问：5 分钟起、每次翻倍、至多 4 小时。
pub const REREAD_AGAIN_FIRST: u64 = 5 * 60;
/// 退避的上限。
pub const REREAD_AGAIN_MAX: u64 = 4 * 3600;

impl RereadMiss {
    /// ★ 下一次几点再问（唯一算法）。
    pub fn again_at(&self) -> u64 {
        let n = self.tries.saturating_sub(1).min(16);
        let wait = REREAD_AGAIN_FIRST
            .saturating_mul(1u64 << n)
            .min(REREAD_AGAIN_MAX);
        self.at.saturating_add(wait)
    }
}

/// 那一家（路由名）登记的窗口名 ⇒ 窗长；认不出那一家或那一窗 ⇒ 空。
pub(crate) fn family_span(agent: &str) -> impl Fn(&str) -> Option<u64> {
    let key = crate::agents::route_named(agent).and_then(crate::agents::window_key_of);
    move |n: &str| key.and_then(|f| f(n)).and_then(|k| span_of_key(&k))
}

/// 窗口键 ⇒ 窗长（分档的 `7d:<档>` 照 `7d`）。
pub(crate) fn span_of_key(key: &str) -> Option<u64> {
    crate::common::time::key_secs(super::facts::group_of(key))
}

/// 回看期的下限：周窗的窗长。
pub(crate) const LOOKBACK_FLOOR: u64 = 7 * 86_400;

/// ★ 这号的回看期（秒）：账上这号看到过的最长那一窗的窗长（读数里的 ＋ 离开读数还在留的），至少 [`LOOKBACK_FLOOR`]。
/// 额度账留「看到过」那一笔（[`merge`]）与事实判「这号有哪几窗」（[`super::facts::evidence`]）都照它，哪一窗在这段里都至少重置过一次。
pub(crate) fn lookback(o: &Observed, span: &dyn Fn(&str) -> Option<u64>) -> u64 {
    lookback_of(
        o.reading
            .windows
            .iter()
            .map(|w| w.name.as_str())
            .chain(o.windows_seen.keys().map(String::as_str)),
        span,
    )
}

/// [`lookback`] 的本体：账上这号看到过的那几窗（原名）。
pub(crate) fn lookback_of<'a>(
    names: impl Iterator<Item = &'a str>,
    span: &dyn Fn(&str) -> Option<u64>,
) -> u64 {
    names
        .filter_map(span)
        .max()
        .unwrap_or(0)
        .max(LOOKBACK_FLOOR)
}

/// 一个窗口换窗的历史：旧窗最后读到的用量（[`ENDS_KEPT`] 次）· 新窗头一次看到的时刻（[`OPENS_KEPT`] 次）；都照重置时刻排、旧的在前。
/// 只在单发读数推一步、看到重置时刻往后换了的那一下记（[`turnover`]）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) ends: Vec<End>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) opens: Vec<Open>,
}

/// 一窗走完：它的重置时刻 · 最后读到的用量（比例）· 那次读数几点看到的。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct End {
    pub(crate) resets: u64,
    pub(crate) used: f64,
    pub(crate) at: u64,
}

/// 一窗开了：它的重置时刻 · 头一次看到它的时刻。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Open {
    pub(crate) resets: u64,
    pub(crate) seen: u64,
}

/// 周剩几点留最近这么多次（估周重置时剩多少用）。
const ENDS_KEPT: usize = 4;
/// 开窗时刻留最近这么多次（判取整往哪边）。
const OPENS_KEPT: usize = 8;

/// 开窗时刻取整的格（秒）：重置时刻落在这个格上，开窗时刻照它往下或往上取。
pub(crate) const GRID_STEP: u64 = 600;
/// 头一次看到比格早这么多秒以上 ⇒ 开窗是往上取的（看到时刻前后差几秒不算）。
const GRID_EARLY: i64 = 60;
/// 往下取至少要这么多次作数的开窗。
const GRID_DOWN_MIN: usize = 3;

/// ★ 历史合并的唯一判法：按重置时刻并集（[`same_reset`] 算同一窗）；同一窗走完的取看到得晚的那次、开窗的取看到得早的那次；
/// 照重置时刻排、各留最近那几次。
fn absorb(into: &mut History, add: &History) {
    for e in &add.ends {
        match into
            .ends
            .iter_mut()
            .find(|x| same_reset(Some(x.resets), Some(e.resets)))
        {
            Some(x) if x.at < e.at => *x = *e,
            Some(_) => {}
            None => into.ends.push(*e),
        }
    }
    for o in &add.opens {
        match into
            .opens
            .iter_mut()
            .find(|x| same_reset(Some(x.resets), Some(o.resets)))
        {
            Some(x) if o.seen < x.seen => *x = *o,
            Some(_) => {}
            None => into.opens.push(*o),
        }
    }
    into.ends.sort_by_key(|e| e.resets);
    into.opens.sort_by_key(|o| o.resets);
    let n = into.ends.len().saturating_sub(ENDS_KEPT);
    into.ends.drain(..n);
    let n = into.opens.len().saturating_sub(OPENS_KEPT);
    into.opens.drain(..n);
}

/// 单发读数 `new`（`at` 看到的）接在旧读数 `old`（`old_at` 最后看到的）后面：重置时刻往后换了 ⇒ 旧窗走完、新窗开了各一笔；
/// 没换 · 说不出重置时刻 ⇒ 没有。
fn turnover(
    old: &crate::agents::QuotaWindow,
    old_at: u64,
    new: &crate::agents::QuotaWindow,
    at: u64,
) -> Option<History> {
    let (r0, r1) = (old.resets_at?, new.resets_at?);
    if same_window(old, new) || r1 <= r0 {
        return None;
    }
    Some(History {
        ends: old
            .used
            .map(|used| End {
                resets: r0,
                used,
                at: old_at,
            })
            .into_iter()
            .collect(),
        opens: vec![Open {
            resets: r1,
            seen: at,
        }],
    })
}

/// 量出来的「1% ≈ 多少用量」：折合输入 token（[`crate::agents::Spent`]）与量出来的时刻。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerPct {
    pub tokens: u64,
    pub at: u64,
}

/// 量出来的「1% ≈ 多少」过了这么多秒就不作数（套餐可能换了；再量到就换新的）。
pub(crate) const PER_PCT_KEPT: u64 = 7 * 86_400;

/// 一个窗口用量的走势：此刻这个值头一次看到的时刻 ＋ 同一窗口里此前**变过**的那几个值（旧的在前；只留离此刻这个值
/// [`EST_FRESH`] 以内的，至少留上一个；又看到一次同一个值不算新采样：说不出涨多快）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    pub(crate) since: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) steps: Vec<Sample>,
}

/// 一个窗口至多留这么多个变过的值（读数一跳一点，30 分钟里涨得再快也够用）。
const STEPS_KEPT: usize = 64;

/// 一次采样：用量（比例）与它头一次看到的时刻。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub(crate) used: f64,
    pub(crate) since: u64,
}

/// 估「几点到」只看最近这么多秒里头一次看到的值（再早的涨法不作数）。
pub(crate) const EST_FRESH: u64 = 30 * 60;

/// 两个读数的重置时刻差在这么多秒以内 ⇒ 同一个窗口（来源不同时重置时刻可能差几秒）。
const SAME_WINDOW_SLACK: u64 = 300;

fn same_window(a: &crate::agents::QuotaWindow, b: &crate::agents::QuotaWindow) -> bool {
    same_reset(a.resets_at, b.resets_at)
}

/// 两个重置时刻是不是同一个窗口的（唯一判法；说不出 ⇒ 不是）。
pub(crate) fn same_reset(a: Option<u64>, b: Option<u64>) -> bool {
    matches!((a, b), (Some(x), Some(y)) if x.abs_diff(y) <= SAME_WINDOW_SLACK)
}

/// 新读数 `new`（`at` 看到的）进来之后这个窗口的走势：值没变 ⇒ 照旧；同一窗口里值变了 ⇒ 旧值记进变过的那几个，
/// 离 `at` 超过 [`EST_FRESH`] 的丢掉（至少留上一个）；窗口换了 · 头一次看到 · 说不出用量 ⇒ 从这一刻重新记。
fn step(
    old: Option<(&crate::agents::QuotaWindow, Option<Trend>, u64)>,
    new: &crate::agents::QuotaWindow,
    at: u64,
) -> Trend {
    let fresh = Trend {
        since: at,
        steps: Vec::new(),
    };
    let Some((o, t, old_at)) = old else {
        return fresh;
    };
    let since = t.as_ref().map_or(old_at, |t| t.since);
    match (o.used, new.used) {
        (Some(u0), Some(u1)) if same_window(o, new) => {
            if (u0 - u1).abs() < 1e-9 {
                return t.unwrap_or(Trend {
                    since,
                    steps: Vec::new(),
                });
            }
            let mut steps = t.map(|t| t.steps).unwrap_or_default();
            steps.push(Sample { used: u0, since });
            let stale = steps
                .iter()
                .take_while(|s| at.saturating_sub(s.since) > EST_FRESH)
                .count()
                .min(steps.len() - 1)
                .max(steps.len().saturating_sub(STEPS_KEPT));
            steps.drain(..stale);
            Trend { since: at, steps }
        }
        _ => fresh,
    }
}

/// 一个窗口的数从哪来 · 那份文件读到的三态：线上形住 `cmd-wire`（`quota-read` 带它们）。
pub use cmd_wire::accounts::quota::{ReadState, Source};

/// 一个窗口几点、从哪看到的。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSeen {
    pub at: u64,
    pub from: Source,
}

impl Observed {
    /// ★ 用速（E2）：这个窗口里留着的最早那个变过的值（离此刻这个值至多 [`EST_FRESH`]）到此刻这个值的斜率，点 / 分
    /// （用量 0–100 那一种点）。读数按整点走、一跳常是几点，只看最后两次会把几秒里的一跳量成每分几十点。
    /// 只有一次采样 · 不涨 · 最近 30 分没变过 ⇒ `None`（没根据就不给，推演不外推）。
    pub(crate) fn rate(&self, name: &str, now: u64) -> Option<f64> {
        let w = self.reading.windows.iter().find(|w| w.name == name)?;
        let u1 = w.used?;
        let t = self.trend.get(name)?;
        let p = t.steps.first()?;
        if now.saturating_sub(t.since) > EST_FRESH || u1 <= p.used || t.since <= p.since {
            return None;
        }
        Some((u1 - p.used) * 100.0 / ((t.since - p.since) as f64 / 60.0))
    }

    /// ★ 号的总用速（点 / 分，别的会话那一份从它扣）：量得到 ⇒ [`Self::rate`]；最近 [`EST_FRESH`] 里还看到过这个窗口、
    /// 读数却已经超过 [`EST_FRESH`] 没动 ⇒ 0（量到没人在用）；其余（只有一次采样 · 好久没看到）⇒ `None`。
    pub(crate) fn load(&self, name: &str, now: u64) -> Option<f64> {
        if let Some(r) = self.rate(name, now) {
            return Some(r);
        }
        let t = self.trend.get(name)?;
        let seen = self.window_seen(name).at;
        (now.saturating_sub(seen) <= EST_FRESH && now.saturating_sub(t.since) > EST_FRESH)
            .then_some(0.0)
    }

    /// ★ 这个窗口「1% ≈ 多少用量」（折合输入 token）：量到过、还没过 [`PER_PCT_KEPT`] ⇒ 那个数；否则 `None`（不猜）。
    pub(crate) fn tokens_per_pct(&self, name: &str, now: u64) -> Option<u64> {
        self.per_pct
            .get(name)
            .filter(|p| now.saturating_sub(p.at) <= PER_PCT_KEPT)
            .map(|p| p.tokens)
    }

    /// ★ 这个窗口前几次走完时剩几点（0–100，旧的在前）：100 − 最后读到的用量；没记到 ⇒ 空。
    pub(crate) fn weekly_left_at_reset(&self, name: &str) -> Vec<f64> {
        self.history.get(name).map_or_else(Vec::new, |h| {
            h.ends
                .iter()
                .map(|e| ((1.0 - e.used) * 10_000.0).round().max(0.0) / 100.0)
                .collect()
        })
    }

    /// ★ 这一窗（窗长 `len` 秒）开窗时刻取到 [`GRID_STEP`] 格是往上（`Some(true)`）还是往下（`Some(false)`）：
    /// 格 ＝ 重置时刻取到最近的格 − 窗长；差 ＝ 头一次看到 − 格，差一个格以上的不作数（隔了好久才看到）；
    /// 有一次早于格 [`GRID_EARLY`] 秒以上 ⇒ 往上；作数的至少 [`GRID_DOWN_MIN`] 次、都不早 ⇒ 往下；其余说不出。
    pub(crate) fn window_grid(&self, name: &str, len: u64) -> Option<bool> {
        let opens = &self.history.get(name)?.opens;
        let step = GRID_STEP as i64;
        let near: Vec<i64> = opens
            .iter()
            .map(|o| {
                let grid = (o.resets as i64 + step / 2).div_euclid(step) * step - len as i64;
                o.seen as i64 - grid
            })
            .filter(|d| d.abs() < step)
            .collect();
        if near.iter().any(|d| *d < -GRID_EARLY) {
            Some(true)
        } else {
            (near.len() >= GRID_DOWN_MIN).then_some(false)
        }
    }

    /// 这一窗过了 `resets_at` 那一刻之后，到点重读没成（[`record_reread_failed`] 记的）。
    pub fn reread_failed_for(&self, name: &str, resets_at: Option<u64>) -> bool {
        resets_at.is_some_and(|t| self.reread_failed.get(name) == Some(&t))
    }

    /// 一个窗口几点、从哪看到的（没列 ⇒ 这一条的时刻、回包头）。
    pub fn window_seen(&self, name: &str) -> WindowSeen {
        self.windows_seen.get(name).copied().unwrap_or(WindowSeen {
            at: self.seen_at,
            from: Source::Headers,
        })
    }
}

/// 同一窗（[`same_window`]）里 `a` 的用量比 `b` 的小：同一窗用量只增不减（上游不退款），小的那份是读数先后错位
/// （几个会话同时发，后发先到），不作数。说不出用量 · 换了窗 ⇒ 否。
fn below(a: &crate::agents::QuotaWindow, b: &crate::agents::QuotaWindow) -> bool {
    matches!((a.used, b.used), (Some(u0), Some(u1)) if same_window(a, b) && u0 < u1 - 1e-9)
}

/// 这一份是回包头说拒了的（被拒那一记 · 状态拒）。
fn rejected(r: &QuotaReading) -> bool {
    r.refused || r.status == Some(QuotaStatus::Rejected)
}

/// ★ 合并的唯一判法：`add` 的窗口逐个并进 `into`（同名窗口看到得晚的那份留下，一样晚 ⇒ `add` 的；只有用量例外：
/// 同一窗里取大（[`below`]；被拒那一份的用量不当底，[`rejected`]），走势只记往上走的那一步；「1% ≈ 多少」同样量得晚的留下）；
/// `into` 里 `add` 没带的窗口照留，只有过了它自己的重置时刻、又不晚于 `add` 看到的那几格不留；
/// `headers` ⇒ 状态 · 被拒 · 卡在哪 · 超额那几格也换成 `add` 的（只有回包头说得出它们）。
pub(crate) fn merge(into: &mut Observed, add: &Observed, headers: bool) {
    // 被拒那一份（回包头说拒了）带的用量不当取大的底：它不可靠（被拒之后上游报的同窗用量常比它小），
    // 当底会把号压到换窗。这一边的数照「看到得晚的留下」。
    let floor = |o: &Observed| !rejected(&o.reading);
    let (into_floor, add_floor) = (floor(into), floor(add));
    let mut meta: BTreeMap<String, WindowSeen> = into
        .reading
        .windows
        .iter()
        .map(|w| (w.name.clone(), into.window_seen(&w.name)))
        .collect();
    // 已离开读数、还在留的那几笔（回看期，[`lookback`]）：两边都照带，同一窗看到得晚的留下。
    for (k, m) in into.windows_seen.iter().chain(&add.windows_seen) {
        let in_reading = |o: &Observed| o.reading.windows.iter().any(|w| w.name == *k);
        if in_reading(into) || in_reading(add) {
            continue;
        }
        if meta.get(k).is_none_or(|old| old.at < m.at) {
            meta.insert(k.clone(), *m);
        }
    }
    for w in &add.reading.windows {
        let m = add.window_seen(&w.name);
        // 带着走势来的（盘上那份 · 内存里那份）照它的；只有一发读数的照旧值推一步。
        let trend = |old: Option<(&crate::agents::QuotaWindow, Option<Trend>, u64)>| {
            add.trend
                .get(&w.name)
                .cloned()
                .unwrap_or_else(|| step(old, w, m.at))
        };
        match into.reading.windows.iter_mut().find(|x| x.name == w.name) {
            Some(x) if meta.get(&w.name).is_some_and(|old| old.at > m.at) => {
                // 看到得更早的那份：只收同一窗里更大的用量（同一窗只增不减），走势带着来的照它的；
                // 单发读数 ⇒ 这个值头一次看到在 `m.at`：已记的小值在它之前就看到了 ⇒ 记成往上那一步，之后才看到的是错位读数、不算一步。
                if add_floor && below(x, w) {
                    let t = add.trend.get(&w.name).cloned().unwrap_or_else(|| {
                        let old = into.trend.get(&w.name).cloned();
                        match old {
                            Some(t) if t.since < m.at => {
                                let old_at = meta.get(&w.name).map_or(into.seen_at, |o| o.at);
                                step(Some((x, Some(t), old_at)), w, m.at)
                            }
                            t => Trend {
                                since: m.at,
                                steps: t.map(|t| t.steps).unwrap_or_default(),
                            },
                        }
                    });
                    into.trend.insert(w.name.clone(), t);
                    x.used = w.used;
                }
            }
            Some(x) if into_floor && below(w, x) => {
                // 看到得晚、同一窗里却更小（后发先到的回包）：用量与走势照已记的，只换重置时刻与几点 · 从哪看到。
                let used = x.used;
                *x = w.clone();
                x.used = used;
                meta.insert(w.name.clone(), m);
            }
            Some(x) => {
                let old_at = meta.get(&w.name).map_or(into.seen_at, |o| o.at);
                let t = trend(Some((x, into.trend.get(&w.name).cloned(), old_at)));
                into.trend.insert(w.name.clone(), t);
                // 换窗只从单发读数看（带着历史来的已在上面并过）。
                if let Some(h) = (!add.trend.contains_key(&w.name))
                    .then(|| turnover(x, old_at, w, m.at))
                    .flatten()
                {
                    absorb(into.history.entry(w.name.clone()).or_default(), &h);
                }
                *x = w.clone();
                meta.insert(w.name.clone(), m);
            }
            None => {
                into.trend.insert(w.name.clone(), trend(None));
                into.reading.windows.push(w.clone());
                meta.insert(w.name.clone(), m);
            }
        }
    }
    // 过了它自己的重置时刻、这一份新读数里又没有的窗口不再留（之后也没再见到它）：
    // 误记进来的一格（别的号的回包头）不会变成永久状态；换窗的历史照留。这里只管账上存不存；
    // 显示与事实取哪几格只照 [`super::facts::current`]（照证据：回看期里看到过的、最近一份报用量是全集），不照这里。
    let gone: Vec<String> = into
        .reading
        .windows
        .iter()
        .filter(|w| !add.reading.windows.iter().any(|x| x.name == w.name))
        .filter(|w| super::reset_since_seen(w.resets_at, add.seen_at))
        .filter(|w| meta.get(&w.name).is_none_or(|m| m.at <= add.seen_at))
        .map(|w| w.name.clone())
        .collect();
    into.reading.windows.retain(|w| !gone.contains(&w.name));
    for n in &gone {
        into.trend.remove(n);
    }
    for (k, h) in &add.history {
        absorb(into.history.entry(k.clone()).or_default(), h);
    }
    // 「这一窗这一刻重读没成」只对那一刻作数：窗口换了重置时刻（读到了新数）· 不在了 ⇒ 那一记不留。
    for (k, at) in &add.reread_failed {
        into.reread_failed.insert(k.clone(), *at);
    }
    let windows = &into.reading.windows;
    into.reread_failed.retain(|k, at| {
        windows
            .iter()
            .any(|w| w.name == *k && w.resets_at == Some(*at))
    });
    // 最近一次没成那一记跟着：新记的盖旧的；没有一窗还记着没成（读到了新数）⇒ 一起消。
    if add.reread_miss.is_some() {
        into.reread_miss = add.reread_miss;
    }
    if into.reread_failed.is_empty() {
        into.reread_miss = None;
    }
    for (k, p) in &add.per_pct {
        if into.per_pct.get(k).is_none_or(|q| q.at <= p.at) {
            into.per_pct.insert(k.clone(), *p);
        }
    }
    if headers {
        let r = &add.reading;
        into.reading.status = r.status;
        into.reading.refused = r.refused;
        into.reading.limiting.clone_from(&r.limiting);
        into.reading.resets_at = r.resets_at;
        into.reading.overage.clone_from(&r.overage);
    } else if !add.reading.windows.is_empty() && add.seen_at > into.seen_at {
        // 官方客户端后来又报了一份带窗的用量：上游这一回答过了，被拒那一记不再作数（用满的那几窗照窗判）。
        into.reading.refused = false;
    }
    into.seen_at = into.seen_at.max(add.seen_at);
    let at = into.seen_at;
    let windows = &into.reading.windows;
    let kept = lookback_of(
        windows
            .iter()
            .map(|w| w.name.as_str())
            .chain(meta.keys().map(String::as_str)),
        &family_span(&into.agent),
    );
    into.windows_seen = meta
        .into_iter()
        .filter(|(k, m)| {
            if windows.iter().any(|w| w.name == *k) {
                // 读数里有的窗：与这一条同一刻、来自回包头的不写（没列 ＝ 这一样）。
                !(m.at == at && m.from == Source::Headers)
            } else {
                // 离开读数的窗：最后看到那一刻起再留这号的回看期（[`lookback`]）。
                at.saturating_sub(m.at) <= kept
            }
        })
        .collect();
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Book {
    pub(crate) accounts: Vec<Observed>,
}

type Key = (String, String);

/// 显示得出来的那几格（判「变了没」用）。
fn shown(r: &QuotaReading) -> String {
    let wins: Vec<String> = r
        .windows
        .iter()
        .map(|w| {
            format!(
                "{}:{:?}:{:?}",
                w.name,
                w.used.map(|u| (u * 100.0).round() as i64),
                w.resets_at
            )
        })
        .collect();
    format!(
        "{:?}|{}|{:?}|{:?}|{}|{:?}",
        r.status,
        r.refused,
        r.limiting,
        r.resets_at,
        wins.join(","),
        r.overage
            .as_ref()
            .map(|o| (o.status, o.in_use, &o.disabled))
    )
}

struct State {
    mem: BTreeMap<Key, Observed>,
    /// 盘上那一份每个号的 `seenAt`（判要不要落盘）。
    on_disk: BTreeMap<Key, u64>,
    /// 上一次读 / 写之后盘上那份文件的戳：变了 ＝ 别人（另一个进程）写过。
    stamp: Option<Stamp>,
}

/// 额度账本体。`path = None` ⇒ 家推不出来，只记在内存。
pub struct Ledger {
    path: Option<PathBuf>,
    state: Mutex<State>,
    /// 显示变了往哪发节点（生产是进程里那一条；判据各给自己的一条）。
    nodes: crate::rotation::nodes::Nodes,
    /// 每发用量的累计（生产是进程里那一本，tap 口往里记；判据各开各的）。
    spend: std::sync::Arc<super::spend::Spend>,
    /// 上游上一回说这号确定用不了（（家, 号）⇒ 哪一因，[`record_settled`] 记 · 清，[`record_answered`] 照答的那一发清，[`Ledger::settled`] 读）。只在内存：
    /// 后端重起后头一发再撞一次，上游照实再说、同一发里换号。
    settled: Mutex<BTreeMap<(String, String), crate::agents::Unusable>>,
}

impl Ledger {
    /// 在这个落点开账：盘上已有的读进内存（重启后被拒的号仍记得几点重置）。节点发到进程里那一条。
    pub fn at(path: Option<PathBuf>) -> Self {
        Self::open(
            path,
            crate::rotation::nodes::bus().clone(),
            super::spend::book().clone(),
        )
    }

    /// 在这个落点开账，节点发到给的那一条、用量记在给的那一本里（判据各给自己的，不跟并行的判据串）。
    pub(crate) fn open(
        path: Option<PathBuf>,
        nodes: crate::rotation::nodes::Nodes,
        spend: std::sync::Arc<super::spend::Spend>,
    ) -> Self {
        let mut mem = BTreeMap::new();
        if let Some(Read::Present(book)) = path.as_deref().map(read_at) {
            for e in book.accounts {
                mem.insert((e.agent.clone(), e.account.clone()), e);
            }
        }
        let on_disk = mem.iter().map(|(k, e)| (k.clone(), e.seen_at)).collect();
        let stamp = path.as_deref().and_then(Ro::stamp);
        Self {
            path,
            state: Mutex::new(State {
                mem,
                on_disk,
                stamp,
            }),
            nodes,
            spend,
            settled: Mutex::new(BTreeMap::new()),
        }
    }

    /// 上游上一回说这号确定用不了的那一因（没说 · 后来清掉了 ⇒ `None`；怎么清见 [`record_answered`]）。
    pub fn settled(&self, agent: &str, account: &str) -> Option<crate::agents::Unusable> {
        self.settled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(agent.to_string(), account.to_string()))
            .copied()
    }

    /// 用的那一刻比一次盘上的戳：别人写过 ⇒ 读进来、按窗口并进内存（内存里中转那几格照旧 —— 回包头只有中转这一个写者）。
    fn refresh(&self, g: &mut State) {
        let Some(p) = self.path.as_deref() else {
            return;
        };
        let s = Ro::stamp(p);
        if s.is_none() || s == g.stamp {
            return;
        }
        g.stamp = s;
        let Read::Present(book) = read_at(p) else {
            return;
        };
        for e in book.accounts {
            let key = (e.agent.clone(), e.account.clone());
            g.on_disk.insert(key.clone(), e.seen_at);
            match g.mem.get_mut(&key) {
                Some(m) => merge(m, &e, false),
                None => {
                    g.mem.insert(key, e);
                }
            }
        }
    }

    /// 发节点的那一条（判的缓存订它）。
    pub(crate) fn nodes(&self) -> &crate::rotation::nodes::Nodes {
        &self.nodes
    }

    /// 每发用量那一本（判要本会话量出来的 · 别的会话压在各号上的）。
    pub(crate) fn spend(&self) -> &std::sync::Arc<super::spend::Spend> {
        &self.spend
    }

    /// 发一件事实的节点（被拒 · 续期失败由换号那一路调；显示变了由记账这里自己调）。
    pub(crate) fn notify(&self, source: crate::rotation::nodes::Source, sid: Option<&str>) {
        crate::rotation::nodes::emit(&self.nodes, source, sid);
    }

    /// 那个号的最近一条（盘上别人写过 ⇒ 先并进来）。
    pub fn entry(&self, agent: &str, account: &str) -> Option<Observed> {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh(&mut g);
        g.mem
            .get(&(agent.to_string(), account.to_string()))
            .cloned()
    }

    /// 显示变了：哪个会话的回包带来的（官方客户端报的 ⇒ 空，算外来的）。
    fn ring(&self, sid: Option<&str>) {
        self.notify(crate::rotation::nodes::Source::Reading, sid);
    }

    /// 落了盘之后：戳跟上；内存那一条换成盘上合并好的那份（内存里那条没更新过才换）。
    fn landed(&self, written: Observed, at: Option<Stamp>) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if at.is_some() {
            g.stamp = at;
        }
        let key = (written.agent.clone(), written.account.clone());
        g.on_disk.insert(key.clone(), written.seen_at);
        let seen = written.seen_at;
        if g.mem.get(&key).is_none_or(|m| m.seen_at <= written.seen_at) {
            g.mem.insert(key.clone(), written);
        }
        // 没落的那一条：落下的不比它旧 ⇒ 不再算数；比它旧（到点重读没成那一记不推时刻）⇒ 换成内存里合并好的那条。
        if let Some(p) = self.path.as_deref() {
            let mut u = unsaved().lock().unwrap_or_else(|e| e.into_inner());
            if let Some(m) = u.get_mut(p) {
                match m.get(&key).map(|e| e.seen_at) {
                    Some(at) if at <= seen => {
                        m.remove(&key);
                    }
                    Some(_) => {
                        if let Some(e) = g.mem.get(&key) {
                            m.insert(key, e.clone());
                        }
                    }
                    None => {}
                }
                if m.is_empty() {
                    u.remove(p);
                }
            }
        }
    }

    /// 该落没落成：内存里那条记成没落的（退出时 [`flush_seen`] 再落）。
    fn unsaved_after_miss(&self, key: &Key) {
        let g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.keep_unsaved(&g, key);
    }

    /// 记下这个号还没落的那一条（内存里合并好的那条；只往后挪：已记着的更新就不换）。锁序：`state` → 没落的那一张。
    fn keep_unsaved(&self, g: &State, key: &Key) {
        let (Some(p), Some(e)) = (self.path.as_deref(), g.mem.get(key)) else {
            return;
        };
        let mut u = unsaved().lock().unwrap_or_else(|e| e.into_inner());
        let m = u.entry(p.to_path_buf()).or_default();
        if m.get(key).is_none_or(|old| old.seen_at <= e.seen_at) {
            m.insert(key.clone(), e.clone());
        }
    }

    /// 该落的那一回没落成（数据根锁被别人攥着）：盘上那个号的时刻还记着 `now` ⇒ 退回 `was`。
    fn unpersisted(&self, key: &Key, was: Option<u64>, now: u64) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if g.on_disk.get(key) == Some(&now) {
            match was {
                Some(at) => g.on_disk.insert(key.clone(), at),
                None => g.on_disk.remove(key),
            };
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// 本进程最后一回落在那个落点的：落完的戳 · 盯目录那一口该不该不响（中转回包那一路落的、落之前当中没别人写过）。
struct Landed {
    stamp: Option<Stamp>,
    quiet: bool,
}

fn landed_by_us() -> &'static Mutex<std::collections::HashMap<PathBuf, Landed>> {
    static LANDED: std::sync::OnceLock<Mutex<std::collections::HashMap<PathBuf, Landed>>> =
        std::sync::OnceLock::new();
    LANDED.get_or_init(Default::default)
}

/// ★ 此刻盘上那份是本进程中转回包那一路落的、落之前当中没别人写过：那一笔已发过读数节点，盯目录那一口照它不再当额度文件节点响
/// （同 `rotation::rescan` 按戳去重）。官方客户端报的用量 · 到点重读没成那一记是事实变了，本进程落的也照旧响。
pub fn landed_here(path: &Path) -> bool {
    let now = Ro::stamp(path);
    now.is_some()
        && landed_by_us()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(path)
            .is_some_and(|l| l.quiet && l.stamp == now)
}

/// 刚在锁里落完：记下这一回的戳；`was` ＝ 落之前盘上的戳，不是本进程上一回落的 ⇒ 当中有别人写过。
/// `reading` ＝ 中转回包那一路落的。回当中没别人写过。
fn note_landed(path: &Path, was: Option<Stamp>, reading: bool) -> bool {
    let mut g = landed_by_us().lock().unwrap_or_else(|e| e.into_inner());
    let alone = g.get(path).and_then(|l| l.stamp) == was;
    g.insert(
        path.to_path_buf(),
        Landed {
            stamp: Ro::stamp(path),
            quiet: alone && reading,
        },
    );
    alone
}

/// 本进程还没落的那几条（按落点 ⇒ 按号，每号最新合并好的那一条）：只差看见时刻的观测 · 该落没落成的。
fn unsaved() -> &'static Mutex<std::collections::HashMap<PathBuf, BTreeMap<Key, Observed>>> {
    static UNSAVED: std::sync::OnceLock<
        Mutex<std::collections::HashMap<PathBuf, BTreeMap<Key, Observed>>>,
    > = std::sync::OnceLock::new();
    UNSAVED.get_or_init(Default::default)
}

/// ★ 本进程没落的那几条各并进盘上那份一次（常驻正常退出时调）：数据根锁只试不等（收场不卡在别人手里的锁上），
/// 别人攥着 ⇒ `Err`、没落的照留。盘上那条已不比它旧（别的进程落过更新的）⇒ 不并。没有 ⇒ 不写、回 `false`；落了 ⇒ `true`。
/// 读不懂 ⇒ `Err`、照留。
pub fn flush_seen(own: &Own) -> Result<bool, Said> {
    let Some(dir) = own.root() else {
        return Ok(false);
    };
    let path = path_under(dir.as_path());
    let pending = unsaved()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&path)
        .unwrap_or_default();
    if pending.is_empty() {
        return Ok(false);
    }
    let disk: BTreeMap<Key, u64> = match read_at(&path) {
        Read::Present(b) => b
            .accounts
            .into_iter()
            .map(|e| ((e.agent, e.account), e.seen_at))
            .collect(),
        _ => BTreeMap::new(),
    };
    let mut wrote = false;
    let mut left = BTreeMap::new();
    let mut failed = None;
    for (key, e) in pending {
        if disk.get(&key).is_some_and(|at| *at >= e.seen_at) {
            continue;
        }
        if failed.is_some() {
            left.insert(key, e);
            continue;
        }
        match try_write_merged(own, &e, true) {
            Ok(Some(_)) => wrote = true,
            Ok(None) => {
                failed = Some(crate::rotation::lock_said(
                    &dir,
                    &std::io::ErrorKind::ResourceBusy.into(),
                ));
                left.insert(key, e);
            }
            Err(said) => {
                failed = Some(said);
                left.insert(key, e);
            }
        }
    }
    if !left.is_empty() {
        let mut g = unsaved().lock().unwrap_or_else(|e| e.into_inner());
        let m = g.entry(path).or_default();
        for (k, e) in left {
            m.entry(k).or_insert(e);
        }
    }
    failed.map_or(Ok(wrote), Err)
}

/// ★ 把 [`flush_seen`] 登进写回器的退出口（名字 `quota-seen`；常驻起来时那一段调）：正常退出那一下落没落的看见时刻，出错只打日志。
pub fn flush_seen_at_exit(own: &Own) {
    let held = own.clone();
    own.on_exit(
        "quota-seen",
        std::sync::Arc::new(move || {
            if let Err(e) = flush_seen(&held) {
                tracing::warn!("[quota] 退出时没落下额度账的看见时刻：{}", e.logged());
            }
        }),
    );
}

/// 落点：数据目录 `data` 底下的 `quota.json`（数据目录与 API key 凭据同一个出处；文件名只在这里拼）。
pub fn path_under(data: &Path) -> PathBuf {
    data.join(FILE_NAME)
}

/// 记一条观测（中转那一路的写口，来源 `headers`）。显示变了 ⇒ 发一件读数节点（带这一发的会话）、立刻落盘；没变 ⇒ 盘上的时刻落后够久才落。
/// 落盘失败只出声，不影响这一发（额度账不是请求的前提）。
pub fn record_seen(
    ledger: &Ledger,
    own: &Own,
    sid: Option<&str>,
    agent: &str,
    account: &str,
    reading: QuotaReading,
    now: u64,
) {
    let key = (agent.to_string(), account.to_string());
    ledger.spend.answered(sid, agent, account);
    let per_pct = reading
        .windows
        .iter()
        .filter_map(|w| {
            let tokens = ledger.spend.pace(agent, account, w)?;
            Some((w.name.clone(), PerPct { tokens, at: now }))
        })
        .collect();
    let heard = Observed {
        agent: key.0.clone(),
        account: key.1.clone(),
        seen_at: now,
        reading,
        windows_seen: BTreeMap::new(),
        trend: BTreeMap::new(),
        per_pct,
        history: BTreeMap::new(),
        reread_failed: BTreeMap::new(),
        reread_miss: None,
    };
    let (changed, persist, entry, was_on_disk) = {
        let mut g = ledger.state.lock().unwrap_or_else(|e| e.into_inner());
        ledger.refresh(&mut g);
        let old = g.mem.get(&key).cloned();
        let entry = match &old {
            Some(o) => {
                let mut m = o.clone();
                merge(&mut m, &heard, true);
                m
            }
            None => {
                let mut h = heard.clone();
                merge_trend_fresh(&mut h);
                h
            }
        };
        let changed = old.is_none_or(|o| shown(&o.reading) != shown(&entry.reading));
        g.mem.insert(key.clone(), entry.clone());
        let stale = g
            .on_disk
            .get(&key)
            .is_none_or(|at| now.saturating_sub(*at) >= SEEN_FLUSH);
        let persist = ledger.path.is_some() && (changed || stale);
        let was_on_disk = g.on_disk.get(&key).copied();
        if persist {
            g.on_disk.insert(key.clone(), now);
        } else {
            // 只差看见时刻：只记内存（退出时 [`flush_seen`] 落）。
            ledger.keep_unsaved(&g, &key);
        }
        (changed, persist, entry, was_on_disk)
    };
    if persist {
        // 中转回包那一路：数据根锁只试不等（锁序照调度那一侧的规矩），别人攥着 ⇒ 这一回不落，盘上的时刻退回去（下一发照旧该落就落）。
        match try_write_merged(own, &entry, true) {
            Ok(Some((written, at))) => ledger.landed(written, at),
            Ok(None) => {
                ledger.unpersisted(&key, was_on_disk, now);
                ledger.unsaved_after_miss(&key);
            }
            Err(e) => {
                tracing::warn!("[quota] {e}: {}", e.raw.as_deref().unwrap_or(""));
                ledger.unsaved_after_miss(&key);
            }
        }
    }
    if changed {
        ledger.ring(sid);
    }
}

/// 记上（`Some`）或清掉（`None`）上游说这号确定用不了的那一因（中转那一侧照这一家译的结局交）。变了 ⇒ 发节点，池子照新事实重判。
pub fn record_settled(
    ledger: &Ledger,
    agent: &str,
    account: &str,
    why: Option<crate::agents::Unusable>,
    sid: Option<&str>,
) {
    let key = (agent.to_string(), account.to_string());
    let before = {
        let mut g = ledger.settled.lock().unwrap_or_else(|e| e.into_inner());
        match why {
            Some(w) => g.insert(key, w),
            None => g.remove(&key),
        }
    };
    if before != why {
        ledger.ring(sid);
    }
}

/// 上游答了这个号（按量号那一路，这一家译的 `Answered { charged }`）：凭据不认那一因任一答了就清（哪个端点答了都证明凭据认得）；
/// 余额用完那一因只在扣费的那一发答了才清（不扣费的答了不证明扣得了费）。查与清在同一把锁里；变了 ⇒ 发节点。
pub fn record_answered(
    ledger: &Ledger,
    agent: &str,
    account: &str,
    charged: bool,
    sid: Option<&str>,
) {
    let key = (agent.to_string(), account.to_string());
    let cleared = {
        let mut g = ledger.settled.lock().unwrap_or_else(|e| e.into_inner());
        let clears = match g.get(&key) {
            Some(crate::agents::Unusable::Credentials) => true,
            Some(crate::agents::Unusable::Billing) => charged,
            None => false,
        };
        clears && g.remove(&key).is_some()
    };
    if cleared {
        ledger.ring(sid);
    }
}

/// 记一次官方客户端报的用量（`quota-probe` 那一路的写口，来源 `usage`）：只并窗口，不碰回包头那几格；一定落盘（落不了 ⇒ `Err`）。
/// 交回合并好的那一条。
pub fn record_probe(
    ledger: &Ledger,
    own: &Own,
    agent: &str,
    account: &str,
    windows: Vec<crate::agents::QuotaWindow>,
    now: u64,
) -> Result<Observed, Said> {
    if ledger.path.is_none() {
        return Err(Said::from(copy_text("beQuotaLedger.read.noHome", &[])));
    }
    let windows_seen = windows
        .iter()
        .map(|w| {
            (
                w.name.clone(),
                WindowSeen {
                    at: now,
                    from: Source::Usage,
                },
            )
        })
        .collect();
    let probed = Observed {
        agent: agent.to_string(),
        account: account.to_string(),
        seen_at: now,
        reading: QuotaReading {
            status: None,
            refused: false,
            limiting: None,
            resets_at: None,
            windows,
            overage: None,
        },
        windows_seen,
        trend: BTreeMap::new(),
        per_pct: BTreeMap::new(),
        history: BTreeMap::new(),
        reread_failed: BTreeMap::new(),
        reread_miss: None,
    };
    let before = ledger.entry(agent, account);
    let (written, at) = write_merged(own, &probed, false)?;
    let changed = before.is_none_or(|b| shown(&b.reading) != shown(&written.reading));
    ledger.landed(written.clone(), at);
    if changed {
        ledger.ring(None);
    }
    Ok(written)
}

/// 记「这几窗过了那一刻之后到点重读没成」（`reread` 那一处的写口）：窗口与数一格不动，只添那几记；一定落盘（落不了 ⇒ `Err`）。
/// 并账时把它当成看到于时刻 0 的一份（不带窗口）：不挤掉任何一窗、不推「看到的时刻」。
/// 这号另记最近一次没成（[`RereadMiss`]：`now` · 第几次（账上上一记的次数加一）· `why`），下一次几点再问照它退避。
pub fn record_reread_failed(
    ledger: &Ledger,
    own: &Own,
    agent: &str,
    account: &str,
    failed: BTreeMap<String, u64>,
    why: RereadWhy,
    now: u64,
) -> Result<(), Said> {
    if ledger.path.is_none() {
        return Err(Said::from(copy_text("beQuotaLedger.read.noHome", &[])));
    }
    // 账上已没有这个号（问着的时候删了）⇒ 不记：这一记只并进已有的那一条，不凭它造出一个号。
    let Some(was) = ledger.entry(agent, account) else {
        return Ok(());
    };
    let tries = was.reread_miss.map_or(0, |m| m.tries).saturating_add(1);
    let mark = Observed {
        agent: agent.to_string(),
        account: account.to_string(),
        seen_at: 0,
        reading: QuotaReading {
            status: None,
            refused: false,
            limiting: None,
            resets_at: None,
            windows: Vec::new(),
            overage: None,
        },
        windows_seen: BTreeMap::new(),
        trend: BTreeMap::new(),
        per_pct: BTreeMap::new(),
        history: BTreeMap::new(),
        reread_failed: failed,
        reread_miss: Some(RereadMiss {
            at: now,
            tries,
            why,
        }),
    };
    let (written, at) = write_merged(own, &mark, false)?;
    ledger.landed(written, at);
    ledger.ring(None);
    Ok(())
}

/// 读一次盘。三态：没有（还没看到过）/ 读得懂 / 读不懂（不覆盖）。
pub(crate) type Read = crate::common::own_state::Read<Book>;

/// 那一份：状态（读不懂不覆盖；版本照声明表，读写口管）。
const DOC: crate::common::own_state::Doc<Book> =
    crate::common::own_state::Doc::of(&relay_route_core::QUOTA_FILE);

pub(crate) fn read_at(path: &Path) -> Read {
    DOC.read(path)
}

/// 落之前那一步：数据目录（不在就建）。
fn data_dir(own: &Own) -> Result<crate::platform::fs::OwnPath, Said> {
    let dir = own
        .root()
        .ok_or_else(|| Said::from(copy_text("beQuotaLedger.read.noHome", &[])))?;
    own.ensure_dir(&dir).map_err(|e| {
        Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &path_under(dir.as_path()).display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    Ok(dir)
}

/// [`merge_under`]，等到拿到数据根锁为止（官方客户端那一路 · 到点重读没成那一记）。
fn write_merged(
    own: &Own,
    add: &Observed,
    headers: bool,
) -> Result<(Observed, Option<Stamp>), Said> {
    let dir = data_dir(own)?;
    let held = own.lock(&dir)?;
    merge_under(own, &dir, &held, add, headers)
}

/// [`merge_under`]，数据根锁只试不等（中转回包那一路）：别人攥着 ⇒ `None`，这一回不落。
fn try_write_merged(
    own: &Own,
    add: &Observed,
    headers: bool,
) -> Result<Option<(Observed, Option<Stamp>)>, Said> {
    let dir = data_dir(own)?;
    let held = own
        .try_lock(&dir)
        .map_err(|e| crate::rotation::lock_said(&dir, &e))?;
    match held {
        Some(held) => merge_under(own, &dir, &held, add, headers).map(Some),
        None => Ok(None),
    }
}

/// ★ 盘上那份的唯一写法（`held` 是数据目录那把锁）：读盘 → 那个号那一条按窗口并进 `add`（[`merge`]；`headers` 同它）→
/// `O_EXCL` 临时文件 → 写满 → 原子挪过去 → 记下新的戳（[`landed_here`] 照它认）。读不懂的那份不覆盖。
/// 交回落盘的那一条与戳；落之前当中有别人写过 ⇒ 戳不交（那本账下一用照戳重读，把别人写的并进来）。
fn merge_under(
    own: &Own,
    dir: &crate::platform::fs::OwnPath,
    held: &crate::platform::fs::OwnLock,
    add: &Observed,
    headers: bool,
) -> Result<(Observed, Option<Stamp>), Said> {
    let file = path_under(dir.as_path());
    let path = file.as_path();
    let was = Ro::stamp(path);
    let mut book = match read_at(path) {
        Read::Absent => Book::default(),
        Read::Present(b) => b,
        // 读不懂的那份不覆盖：那一句说清是哪份、没覆盖，读不懂的原因（已带原因词）与原话照它的。
        Read::Unreadable(e) => {
            return Err(e.wrap(|said| copy_text("beLineage.write.unreadable", &[("said", said)])))
        }
    };
    let entry = match book
        .accounts
        .iter()
        .position(|e| e.agent == add.agent && e.account == add.account)
    {
        Some(i) => {
            let mut e = book.accounts.remove(i);
            merge(&mut e, add, headers);
            e
        }
        None => {
            let mut a = add.clone();
            merge_trend_fresh(&mut a);
            a
        }
    };
    book.accounts.push(entry.clone());
    book.accounts
        .sort_by(|a, b| (&a.agent, &a.account).cmp(&(&b.agent, &b.account)));
    DOC.write(own, dir, held, &book)?;
    // 回包头那一来源（`headers`）只有中转回包那一路落：它记那一笔时已发过读数节点。
    let alone = note_landed(path, was, headers);
    Ok((entry, Ro::stamp(path).filter(|_| alone)))
}

/// 头一次看到的那一条：每个窗口从这一刻起记走势（已带着的照旧）。
fn merge_trend_fresh(o: &mut Observed) {
    for w in &o.reading.windows {
        let at = o.window_seen(&w.name).at;
        o.trend.entry(w.name.clone()).or_insert(Trend {
            since: at,
            steps: Vec::new(),
        });
    }
}

/// 帧命令 `quota-read` 的底子：现读这台的额度账（不读内存 —— 一次性 CLI 那一形里内存是空的），每个号的窗口照
/// [`super::facts::current`] 此刻取到的那几格；显示态由帧面宿主补上。
pub fn answer_of(path: Option<&Path>, now: u64) -> LedgerRead {
    let (state, why, accounts) = match path.map(read_at) {
        None => (
            ReadState::Unreadable,
            Some(Said::from(copy_text("beQuotaLedger.read.noHome", &[]))),
            vec![],
        ),
        Some(Read::Absent) => (ReadState::Absent, None, vec![]),
        Some(Read::Present(b)) => (ReadState::Present, None, b.accounts),
        Some(Read::Unreadable(e)) => (ReadState::Unreadable, Some(e), vec![]),
    };
    // 本进程还没落的那几条叠上去：同一进程里看到的时刻不因没落而显陈。
    let accounts = match path {
        Some(p) => {
            let g = unsaved().lock().unwrap_or_else(|e| e.into_inner());
            let pending = g.get(p);
            accounts
                .into_iter()
                .map(|mut o| {
                    if let Some(u) =
                        pending.and_then(|m| m.get(&(o.agent.clone(), o.account.clone())))
                    {
                        if u.seen_at > o.seen_at {
                            merge(&mut o, u, true);
                        }
                    }
                    o
                })
                .collect()
        }
        None => accounts,
    };
    let (reason, detail) = crate::wire::detail::unreadable("quota-read", why.as_ref());
    LedgerRead {
        state,
        reason,
        detail,
        path: path.map(|p| p.display().to_string()),
        now,
        // 每号那几窗只照事实的证据（[`super::facts::current`]：显示与事实不各判一份）；
        // 走势 · 历史只在账上（估「几点到」· 周剩几点 · 开窗取整用），不上线。
        accounts: accounts
            .into_iter()
            .map(|o| {
                let mut o = super::facts::current(&o, now);
                o.trend.clear();
                o.history.clear();
                o
            })
            .collect(),
    }
}

/// 额度账那份文件此刻读到的样子（`quota-read` 的底：文件三态 ＋ 每个号一条）。
#[derive(Debug, Serialize)]
pub struct LedgerRead {
    pub state: ReadState,
    pub reason: Option<String>,
    pub detail: Option<String>,
    pub path: Option<String>,
    pub now: u64,
    pub accounts: Vec<Observed>,
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/quota/ledger_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/quota/ledger_refusal_tests.rs"]
mod refusal_tests;
