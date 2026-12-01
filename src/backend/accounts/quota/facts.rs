//! ★ 轮换的**事实 F**：每个号的用量 · 重置 · 用速 · 1% ≈ 多少用量 · 被拒 · 超额 · 登录。
//! 只读额度账 ＋ 账号库 ＋ 登录，换一份策略不变；上限、余量、「能不能用」里跟设置有关的那一半不在这里（在判的那一层）。
//! 「事实上发不发得出去」不在这里判：照 [`crate::rotation::rules::standing`] 那一处出 `blocked`。
//!
//! 拼装只有一处（[`crate::accounts::relay::rotate::Hop::facts`]，它手上有额度账与账号库）；这里是形状与纯函数。

use super::ledger::{family_span, lookback, span_of_key, Observed, Source, WindowSeen};
use super::show::LoginState;
use crate::agents::{QuotaReading, QuotaWindow};
use crate::rotation::rules::{standing, Acct, Barred};

/// 号的种类（线上 `sub` · `api`）：线上形住 `cmd-wire`。
pub use cmd_wire::accounts::quota::Kind;
pub use cmd_wire::accounts::rotation::{FactBlocked, FactWhy};

/// 一个窗口的事实（后端的行：线上 [`cmd_wire::accounts::rotation::WinFact`] 那几格 ＋ 只给后端看的 `resets_text`）。
#[derive(Debug, Clone, PartialEq)]
pub struct WinFact {
    /// 窗口键（同额度行那一个；分档的 `7d:<档>` 并成 `7d`）。
    pub key: String,
    /// 窗长（秒）。
    pub span: u64,
    pub open: bool,
    pub used: f64,
    pub resets: Option<u64>,
    /// `resets` 写给人看的样子（按看的那一台的时区；写号行那一句读它，不上线）。
    pub resets_text: Option<String>,
    pub rate: Option<f64>,
    /// 这一窗的总用速（点 / 分，所有会话的用量都在里面）：量得到 ⇒ 同 `rate`；最近还看到过、读数却好久没动 ⇒ 0；其余 ⇒ 空。池外负载从它算。
    pub load: Option<f64>,
    pub tokens_per_pct: Option<u64>,
    /// 这一窗自己最后一次读到的时刻（[`Observed::window_seen`]；不上线，交给策略）；读数里已不留这一窗 ⇒ 空。
    pub seen: Option<u64>,
    /// 读数陈了（[`stale`]，只在那一处判；不上线，交给策略）。
    pub stale: bool,
}

/// 一个号此刻的事实（后端的行：线上 [`cmd_wire::accounts::rotation::Fact`] 那几格；窗口带只给后端看的重置的字）。
/// `rotation-view` · `rotation-facts` 出口那一下 [`Fact::wire`] 造线上那一份。
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub account: String,
    pub kind: Kind,
    /// 这个号有的每一窗（只照它自己回看期里的读数，[`evidence`]），照窗长从短到长；说不清 ⇒ 空。
    pub windows: Vec<WinFact>,
    pub login: LoginState,
    /// 此刻真正挡住它的那一样（挡着的那一因 · 用满先于被拒）；能用 ⇒ 缺。
    pub blocked: Option<FactBlocked>,
    /// 本地记的被拒到几点（还没到；不上线）：`blocked` 只说一样，同时被拒又用满 · 需登录时判照这一格还原被拒。
    pub refused_until: Option<u64>,
    /// 最后一次读到这号的时刻（任何来源，读数里没带窗也算；不上线）：开窗那一判照它分清「回看期里没读过」与「读过仍说不清」。
    pub read_at: Option<u64>,
}

impl WinFact {
    /// 出口那一下：造线上那一窗（只给后端看的那一格留下）。
    pub fn wire(self) -> cmd_wire::accounts::rotation::WinFact {
        let WinFact {
            key,
            span,
            open,
            used,
            resets,
            resets_text: _,
            load: _,
            seen: _,
            stale: _,
            rate,
            tokens_per_pct,
        } = self;
        cmd_wire::accounts::rotation::WinFact {
            key,
            span,
            open,
            used,
            resets,
            rate,
            tokens_per_pct,
        }
    }
}

impl Fact {
    /// 出口那一下：造线上的事实（每一窗各经 [`WinFact::wire`]）。
    pub fn wire(self) -> cmd_wire::accounts::rotation::Fact {
        let Fact {
            account,
            kind,
            windows,
            login,
            blocked,
            refused_until: _,
            read_at: _,
        } = self;
        cmd_wire::accounts::rotation::Fact {
            account,
            kind,
            windows: windows.into_iter().map(WinFact::wire).collect(),
            login,
            blocked,
        }
    }
}

fn live(t: Option<u64>, now: u64) -> bool {
    !super::reset_since_seen(t, now)
}

/// 「额度账上这个号此刻被拒着」的唯一判法：上次那一发被拒、它说的回来时刻还没到（说不出时刻的旧账 ⇒ 不算）。显示态同问这一处。
pub(crate) fn refused_at(r: &QuotaReading, now: u64) -> bool {
    r.refused && r.resets_at.is_some_and(|t| t > now)
}

/// 订阅号正在用付费超额、卡着的窗口还没重置。
pub(crate) fn overage_in_use(r: &QuotaReading, kind: Kind, now: u64) -> bool {
    kind == Kind::Sub && r.overage.as_ref().is_some_and(|o| o.in_use) && live(r.resets_at, now)
}

/// 一个窗口此刻的用量（已重置、未计时 ⇒ 0）。
pub(crate) fn used_now(w: &QuotaWindow, now: u64) -> f64 {
    if super::reset_since_seen(w.resets_at, now) {
        0.0
    } else {
        w.used.unwrap_or(0.0)
    }
}

/// 一个窗口此刻在计时：有用量、重置时刻还没到。
pub(crate) fn open(w: &QuotaWindow, now: u64) -> bool {
    w.used.is_some() && w.resets_at.is_some_and(|t| t > now)
}

/// ★ 一个语义位（`5h` / `7d`）此刻取哪个窗口（唯一的挑法：事实 · 显示态 · 别的会话的用速都照它）：
/// 那一位有几个窗口（`7d` 分档）⇒ 在计时的先，再取此刻用得最多的那个（[`used_now`]，已重置的算 0）。
pub(crate) fn pick<'a>(
    r: &'a QuotaReading,
    slot: &str,
    now: u64,
    slot_of: &dyn Fn(&str) -> Option<&'static str>,
) -> Option<&'a QuotaWindow> {
    pick_where(r, now, &|name| slot_of(name) == Some(slot))
}

/// [`pick`] 的挑法，窗口照 `is` 圈（事实照窗口键圈：[`group_of`]）。
fn pick_where<'a>(
    r: &'a QuotaReading,
    now: u64,
    is: &dyn Fn(&str) -> bool,
) -> Option<&'a QuotaWindow> {
    r.windows.iter().filter(|x| is(&x.name)).max_by(|a, b| {
        open(a, now)
            .cmp(&open(b, now))
            .then(used_now(a, now).total_cmp(&used_now(b, now)))
    })
}

/// ★ 显示 · 开窗回的重置 · 中转取窗都照这一处（窗长照那一家登记的窗口键读法，[`family_span`]）：账上这个号那一条，
/// 读数里只留证据上这号有的那几窗（[`evidence`]），出处照留；别的几格照账上那一条。
pub(crate) fn current(o: &Observed, now: u64) -> Observed {
    evident(o, now, &family_span(&o.agent))
}

/// [`current`] 的本体：窗长照 `span`（窗口原名 ⇒ 窗长）。
fn evident(o: &Observed, now: u64, span: &dyn Fn(&str) -> Option<u64>) -> Observed {
    let names = evidence(o, now, span);
    let mut c = o.clone();
    c.reading.windows.retain(|w| names.contains(&w.name));
    c.windows_seen.retain(|n, _| names.contains(n));
    c
}

/// ★ 一窗没新读数超过这么多秒（还没到重置）⇒ 陈：窗长的十分之一（整秒）。
pub(crate) const fn stale_after(span: u64) -> u64 {
    span / 10
}

/// ★ 一窗的读数陈了没有（唯一的判法：事实那一窗 · 显示态的数旧都问它）：在计时（[`open`]）、这一窗自己最后一次读到
/// （[`Observed::window_seen`]）离此刻超过 [`stale_after`]（窗长照调用方交的那一家窗口键读法）。过了重置的不标陈。
pub(crate) fn stale(o: &Observed, w: &QuotaWindow, span: u64, now: u64) -> bool {
    open(w, now) && now.saturating_sub(o.window_seen(&w.name).at) > stale_after(span)
}

/// 一个窗口在额度账上量出来的那几样（按窗口原名问；调用方交）：用速（点 / 分）· 1% ≈ 多少用量 · 总用速。
pub struct Measured<'a> {
    pub rate: &'a dyn Fn(&str) -> Option<f64>,
    pub per_pct: &'a dyn Fn(&str) -> Option<u64>,
    /// 总用速（[`WinFact::load`]）。
    pub load: &'a dyn Fn(&str) -> Option<f64>,
}

/// 事实里一窗的键：窗口键里分档的那一截去掉（`7d:opus` ⇒ `7d`，几档并成一格，照 [`pick`] 的挑法取一个）。
pub(crate) fn group_of(key: &str) -> &str {
    key.split(':').next().unwrap_or(key)
}

/// 窗口键是 `key` 的那一格此刻的窗口事实（[`pick_where`] 挑的那个在计时才算开着；量出来的那两样由调用方按窗口原名问额度账）。
/// 按天算的窗（周窗 · 30 天窗）不在计时 ⇒ 重置时刻照 [`next_fixed_reset`] 推。
fn win_of(
    o: &Observed,
    key: &str,
    span: u64,
    now: u64,
    key_of: &dyn Fn(&str) -> Option<String>,
    m: &Measured<'_>,
    when: &dyn Fn(u64) -> String,
) -> WinFact {
    let picked = pick_where(&o.reading, now, &|name| {
        key_of(name).is_some_and(|k| group_of(&k) == key)
    });
    let seen = picked.map(|x| o.window_seen(&x.name).at);
    match picked.filter(|x| open(x, now)) {
        None => {
            let resets = (span >= FIXED_FROM)
                .then(|| picked?.resets_at)
                .flatten()
                .map(|t| next_fixed_reset(t, span, now));
            WinFact {
                key: key.to_string(),
                span,
                open: false,
                used: 0.0,
                resets,
                resets_text: resets.map(when),
                rate: None,
                load: None,
                tokens_per_pct: None,
                seen,
                stale: false,
            }
        }
        Some(x) => WinFact {
            key: key.to_string(),
            span,
            open: true,
            used: used_now(x, now) * 100.0,
            resets: x.resets_at,
            resets_text: x.resets_at.map(when),
            rate: (m.rate)(&x.name),
            load: (m.load)(&x.name),
            tokens_per_pct: (m.per_pct)(&x.name),
            seen,
            stale: stale(o, x, span, now),
        },
    }
}

/// 窗口键是 `key` 的一格没开的窗（用量 0 · 不带重置 · 量不到的两样空着；窗长照键，认不出 ⇒ 空）。
fn closed(key: &str) -> Option<WinFact> {
    Some(WinFact {
        key: key.to_string(),
        span: crate::common::time::key_secs(key)?,
        open: false,
        used: 0.0,
        resets: None,
        resets_text: None,
        rate: None,
        load: None,
        tokens_per_pct: None,
        seen: None,
        stale: false,
    })
}

/// 窗长到一天及以上的窗（周窗 · 30 天窗）有固定的重置时刻、跟用不用无关（5 小时窗由用触发，没有这回事）。
const FIXED_FROM: u64 = 86_400;

/// 按天算的窗不在计时时交的重置：读数留着的那一刻还没到 ⇒ 照它；过了 ⇒ 往后推整几个窗长，取第一个在此刻之后的。
/// 事实里 `open = false` 而 `resets` 有值 ⇒ 这个时刻是推出来的，不是读到的。
fn next_fixed_reset(t: u64, span: u64, now: u64) -> u64 {
    if t > now {
        t
    } else {
        t + span * ((now - t) / span + 1)
    }
}

/// ★ 这号有哪几窗（窗口原名）：只照**这个号自己**回看期（[`lookback`]，额度账那一处）里的读数，不照哪一家的声明、不补格。
/// 每窗最后几点 · 从哪个来源看到的（读数里的 ＋ 离开读数还在留的那几笔）在这段里 ⇒ 有；最近一份官方客户端读数（`usage`）
/// 列出的窗是全集：比它早、它没列的那一窗算没有。回看期里一份读数都没有 ⇒ 空（说不清）。
pub(crate) fn evidence(o: &Observed, now: u64, span: &dyn Fn(&str) -> Option<u64>) -> Vec<String> {
    let kept = lookback(o, span);
    let mut names: Vec<&str> = o.reading.windows.iter().map(|w| w.name.as_str()).collect();
    names.extend(o.windows_seen.keys().map(String::as_str));
    names.sort_unstable();
    names.dedup();
    let seen: Vec<(&str, WindowSeen)> = names
        .into_iter()
        .map(|n| (n, o.window_seen(n)))
        .filter(|(_, m)| now.saturating_sub(m.at) <= kept)
        .collect();
    let usage = seen
        .iter()
        .filter(|(_, m)| m.from == Source::Usage)
        .map(|(_, m)| m.at)
        .max();
    seen.into_iter()
        .filter(|(_, m)| usage.is_none_or(|u| m.at > u || (m.at == u && m.from == Source::Usage)))
        .map(|(n, _)| n.to_string())
        .collect()
}

/// 有的那几窗（原名）的键与窗长（[`group_of`] 并过；认不出窗长的不算），照窗长从短到长。
fn keys_of(names: &[String], key_of: &dyn Fn(&str) -> Option<String>) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    for k in names.iter().filter_map(|n| key_of(n)) {
        let g = group_of(&k);
        if out.iter().any(|(x, _)| x == g) {
            continue;
        }
        if let Some(span) = crate::common::time::key_secs(g) {
            out.push((g.to_string(), span));
        }
    }
    out.sort_by_key(|(_, s)| *s);
    out
}

/// 跟窗口无关的「用不了」：超额在兜（到卡着的窗口重置）· 缺 key · 要重新登录 · 账号 0 过期又不归我方续 · 续令牌一时没成（`retry` ＝ 几点再试）。
fn barred_of(
    r: Option<&QuotaReading>,
    kind: Kind,
    login: LoginState,
    retry: Option<u64>,
    now: u64,
) -> Option<Barred> {
    if let Some(r) = r.filter(|r| overage_in_use(r, kind, now)) {
        return Some(Barred {
            why: FactWhy::Overage,
            until: r.resets_at,
        });
    }
    match login {
        LoginState::NeedsKey => Some(Barred {
            why: FactWhy::Key,
            until: None,
        }),
        LoginState::NeedsLogin => Some(Barred {
            why: FactWhy::Login,
            until: None,
        }),
        LoginState::BaseUntouched => Some(Barred {
            why: FactWhy::BaseUntouched,
            until: None,
        }),
        LoginState::Ok => retry.filter(|t| *t > now).map(|t| Barred {
            why: FactWhy::Login,
            until: Some(t),
        }),
    }
}

/// ★ 拼一个号的事实（唯一一处的纯函数部分）：额度账上这个号那一条（`o`）＋ 种类 ＋ 登录（`retry` ＝ 续令牌一时没成、几点再试）。
/// 按量号没有窗；订阅号有哪几窗只照 [`evidence`]；有的那一窗读数在计时 ⇒ 开着，否则没开（用量 0；按天算的窗照固定时刻推重置）。
/// 用不了照 [`standing::sendable`]；那一格说真正挡住它的那一样：挡着的那一因 · 用满到 [`standing::reachable_again`]，
/// 只剩被拒才说被拒、到 [`standing::sendable_again`]；被拒到几点另记 `refused_until`。`when` 把时刻写成给人看的样子。
#[expect(
    clippy::too_many_arguments,
    reason = "纯函数：一个号的几样事实（额度账那一条 · 种类 · 登录 · 再试时刻 · 此刻 · 窗口键 · 时刻写法）逐样交进来，判据照样逐样喂"
)]
pub fn fact_of(
    account: &str,
    o: Option<&Observed>,
    kind: Kind,
    login: LoginState,
    retry: Option<u64>,
    now: u64,
    key_of: &dyn Fn(&str) -> Option<String>,
    m: &Measured<'_>,
    when: &dyn Fn(u64) -> String,
) -> Fact {
    let r = o.map(|o| &o.reading);
    // 按量号没有窗：额度账里有它的读数也不出。
    let windows: Vec<WinFact> = o.filter(|_| kind != Kind::Api).map_or_else(Vec::new, |o| {
        let span = |n: &str| key_of(n).and_then(|k| span_of_key(&k));
        let names = evidence(o, now, &span);
        let has_o = evident(o, now, &span);
        keys_of(&names, key_of)
            .into_iter()
            .filter_map(|(k, span)| {
                let read = has_o
                    .reading
                    .windows
                    .iter()
                    .any(|w| key_of(&w.name).is_some_and(|x| group_of(&x) == k));
                if read {
                    Some(win_of(&has_o, &k, span, now, key_of, m, when))
                } else {
                    closed(&k)
                }
            })
            .collect()
    });
    // 只拿来判发不发得出去（不看是哪一家）。
    let a = Acct::of_fact(
        "",
        &Fact {
            account: account.to_string(),
            kind,
            windows: windows.clone(),
            login,
            blocked: None,
            refused_until: None,
            read_at: o.map(|o| o.seen_at),
        },
    );
    let a = Acct {
        refused_until: r.filter(|r| refused_at(r, now)).and_then(|r| r.resets_at),
        barred: barred_of(r, kind, login, retry, now),
        ..a
    };
    // 说真正挡住它的那一样：挡着的那一因 · 用满先于被拒（被拒挡不住用户点名的号，同时需登录的说需登录）；到几点照那一样。
    let blocked = (!standing::sendable(&a, now)).then(|| {
        let (why, until) = if standing::reachable(&a, now) {
            (FactWhy::Refused, standing::sendable_again(&a, now))
        } else {
            let why = a
                .barred
                .filter(|b| b.until.is_none_or(|u| u > now))
                .map_or(FactWhy::Used, |b| b.why);
            (why, standing::reachable_again(&a, now))
        };
        FactBlocked {
            why,
            until,
            text: blocked_text(why, until.map(when).as_deref()),
        }
    });
    Fact {
        account: account.to_string(),
        kind,
        windows,
        login,
        blocked,
        refused_until: a.refused_until,
        read_at: o.map(|o| o.seen_at),
    }
}

/// ★ 上游上一回说这号确定用不了（[`crate::accounts::quota::ledger::Ledger::settled`]）⇒ 事实照它说（拼事实那一处在 [`fact_of`] 之后套这一下）：
/// 只看按量号；登录态不是 `Ok`（没 key）· 已有别的挡着的因 · 用满 ⇒ 照那一样，不盖；被拒到几点照旧另记（`refused_until`）。
/// 说的是 `Billing`（需充值）· `KeyRejected`（key 失效），都不带时刻：判照它还原 `Barred`，自动挑号发不出去、用户点名照发得了（[`standing::reachable`]）。
pub fn with_settled(f: Fact, settled: Option<crate::agents::Unusable>) -> Fact {
    let Some(s) = settled else {
        return f;
    };
    if !open_metered(&f) {
        return f;
    }
    let why = match s {
        crate::agents::Unusable::Billing => FactWhy::Billing,
        crate::agents::Unusable::Credentials => FactWhy::KeyRejected,
    };
    Fact {
        blocked: Some(FactBlocked {
            why,
            until: None,
            text: blocked_text(why, None),
        }),
        ..f
    }
}

/// ★ 本地号（key 表那一行说的，`relay::table::local_of`）⇒ 事实说「本地模型 · 只点名用」（拼事实那一处在 [`with_settled`] 之后套这一下）：
/// 只看按量号；登录态不是 `Ok` · 已有别的挡着的因（上游说过的确定用不了更要紧）⇒ 照那一样，不盖；被拒到几点照旧另记。
/// 不带时刻：判照它还原 `Barred`，自动挑号不取、用户点名（起会话 · 现在用 · 钉号）照用（[`standing::reachable`]）。
pub fn with_local(f: Fact, local: bool) -> Fact {
    if !local || !open_metered(&f) {
        return f;
    }
    Fact {
        blocked: Some(FactBlocked {
            why: FactWhy::Local,
            until: None,
            text: blocked_text(FactWhy::Local, None),
        }),
        ..f
    }
}

/// 按量号、登录正常、没有别的挡着的因（只被拒到几点不算）：[`with_settled`] · [`with_local`] 只在这时才说它们那一句。
fn open_metered(f: &Fact) -> bool {
    f.kind == Kind::Api
        && f.login == LoginState::Ok
        && f.blocked.as_ref().is_none_or(|b| b.why == FactWhy::Refused)
}

/// 用不了的那一句。
fn blocked_text(why: FactWhy, at: Option<&str>) -> String {
    use copy_core::copy_text;
    match (why, at) {
        (FactWhy::Refused, Some(at)) => copy_text("beRotation.fact.refused", &[("at", at)]),
        (FactWhy::Refused, None) => copy_text("reason.code.refused", &[]),
        (FactWhy::Overage, _) => copy_text("beRotation.fact.overage", &[]),
        (FactWhy::Used, Some(at)) => copy_text("beRotation.fact.used", &[("at", at)]),
        (FactWhy::Used, None) => copy_text("beRotation.fact.usedOpen", &[]),
        (FactWhy::Login, Some(at)) => copy_text("beRotation.fact.loginRetry", &[("at", at)]),
        // 同徽标那一句：号用不了那一态只一个叫法。
        (FactWhy::Login, None) => copy_text("acct.tag.login", &[]),
        (FactWhy::Key, _) => copy_text("beRotation.fact.key", &[]),
        (FactWhy::BaseUntouched, _) => copy_text("beRotation.fact.baseUntouched", &[]),
        (FactWhy::Billing, _) => copy_text("beRotation.fact.billing", &[]),
        (FactWhy::KeyRejected, _) => copy_text("beRotation.fact.keyRejected", &[]),
        (FactWhy::Local, _) => copy_text("beRotation.fact.local", &[]),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/quota/facts_tests.rs"]
mod tests;
