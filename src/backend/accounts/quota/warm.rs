//! ★ 开窗：号的 5 小时窗由第一发触发 —— 用那个号发一句最短的话，让它开始计时。实现只这一处，两个入口：
//! 一判照事实挑出的 `warm`（执行那一判的那一处经开窗那一口交来 [`kick`]，另起线程发、不等、不挡这一发）·
//! 帧命令 `quota-warm`（quota-warm skill 经 `--resident-call` · AI 按需调，等那一发说完再答；只在常驻里答，命令行面没有它）。
//!
//! - **怎么发**：问一句（[`crate::history::ask_once`]，最便宜那一档 · [`send_by`] 说问什么）⇒ 中转在跑时经它走（额度账由中转记下）·
//!   这一发不轮换 · 不进历史页与会话列表；这里不起进程。
//! - **同一个号 15 分钟内只发成一次**（[`AGAIN`]，判与命令共用常驻进程里这一本 [`book`]；命令因此列在 `stream::cli::STREAM_ONLY`）：认下就记「发出的时刻」，
//!   发完再记「回来的重置时刻」（额度账里那个号 5 小时窗的重置时刻；没读到 ⇒ 空）。**成了才占**：那一发没成 ⇒ 当场放开、记下几点 · 为什么
//!   （命令回包的 `failed` 照它说），不自动重发，下一次谁叫谁发。
//! - 收哪几个号（订阅号 · 发得出去 · 5 小时窗没在计时）由判那一侧定（[`crate::accounts::rotation::rules::decide::warm_verdict`]）；
//!   命令那一形不判这一条：人或 AI 点名要发就发（15 分钟那一条照样管）。

use crate::platform::child::Deadline;
use crate::platform::fs::Own;
use std::collections::HashMap;
use std::sync::Mutex;

/// 同一个号两次开窗至少隔这么久。
pub(crate) const AGAIN: u64 = 15 * 60;

/// 那一问的期限（起 ccm、它起那一家的程序、问一次上游）。
const SEND_WITHIN: Deadline = Deadline::secs(120);

/// 命令那一形的总期限（分派那一层装；略长于那一发）。
pub const WARM_CAP: Deadline = Deadline::secs(125);

/// 一个号最近一次开窗：发出的时刻 · 回来的重置时刻（还没回来 · 没读到 ⇒ 空）。正在发的与发成了的记在这里、都占 [`AGAIN`]；没成的不记在这里。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sent {
    pub(crate) at: u64,
    pub(crate) resets_at: Option<u64>,
}

/// 一个号在那一本里的一行：正在发 · 发成了的那一次（占着）· 这之后最近一次没成的那一发（不占；成了一次就清掉）。
#[derive(Debug, Clone, Default)]
struct WarmMark {
    sent: Option<Sent>,
    failed: Option<WarmFailed>,
}

/// 开窗那一本：(哪一家的路由名, 号) ⇒ 那一行。
#[derive(Default)]
pub(crate) struct Warm {
    sent: Mutex<HashMap<(String, String), WarmMark>>,
}

impl Warm {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), WarmMark>> {
        self.sent.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 认下这几个号此刻开窗：正在发的 · [`AGAIN`] 之内发成过的跳过（没成的不挡）；回认下的（照交的先后、同一个号一次），认下即记发出的时刻。
    pub(crate) fn claim(&self, agent: &str, accts: &[String], now: u64) -> Vec<String> {
        let mut g = self.lock();
        let mut out: Vec<String> = Vec::new();
        for a in accts {
            let e = g.entry((agent.to_string(), a.clone())).or_default();
            if out.contains(a) || e.sent.is_some_and(|s| now < s.at + AGAIN) {
                continue;
            }
            e.sent = Some(Sent {
                at: now,
                resets_at: None,
            });
            out.push(a.clone());
        }
        out
    }

    /// 那一发回来了：记下额度账里那个号此刻的 5 小时窗重置时刻；之前没成的那一条不再说。
    pub(crate) fn landed(&self, agent: &str, acct: &str, resets_at: Option<u64>) {
        if let Some(e) = self.lock().get_mut(&(agent.to_string(), acct.to_string())) {
            if let Some(s) = e.sent.as_mut() {
                s.resets_at = resets_at;
            }
            e.failed = None;
        }
    }

    /// 那一发没成：当场放开（不占 [`AGAIN`]），记下几点 · 为什么；不自动重发，下一次谁叫谁发。
    pub(crate) fn failed(&self, agent: &str, acct: &str, at: u64, why: &Said) {
        let mut g = self.lock();
        let e = g.entry((agent.to_string(), acct.to_string())).or_default();
        e.sent = None;
        e.failed = Some(WarmFailed {
            at,
            why: crate::common::cells::Words(why.said.clone()),
            raw: why.raw.clone(),
        });
    }

    /// 那个号最近一次没成的那一发（之后发成过 ⇒ 缺）。
    pub(crate) fn last_failed(&self, agent: &str, acct: &str) -> Option<WarmFailed> {
        self.lock()
            .get(&(agent.to_string(), acct.to_string()))
            .and_then(|e| e.failed.clone())
    }

    /// 那个号最近一次开窗（正在发 · 发成了的；没成的不算）。
    pub(crate) fn sent(&self, agent: &str, acct: &str) -> Option<Sent> {
        self.lock()
            .get(&(agent.to_string(), acct.to_string()))
            .and_then(|e| e.sent)
    }
}

/// 进程里那一本。
pub(crate) fn book() -> &'static Warm {
    static BOOK: std::sync::OnceLock<Warm> = std::sync::OnceLock::new();
    BOOK.get_or_init(Default::default)
}

/// ★ 判完交来的 `warm`（判那一侧照事实挑的）：认下的各另起一条线程发一句，不等。
pub(crate) fn kick(agent: &str, accts: &[String], own: &Own, now: u64) {
    for a in book().claim(agent, accts, now) {
        let (route, acct, own) = (agent.to_string(), a.clone(), own.clone());
        let spawned = std::thread::Builder::new()
            .name("quota-warm".into())
            .spawn(move || match send_booked(&route, &acct, &own) {
                Ok(at) => tracing::info!("[warm] {route}/{acct} 开窗一发已回 · 重置 {at:?}"),
                Err(e) => tracing::warn!(
                    "[warm] {route}/{acct} 开窗一发未成（已放开，不自动重发）：{}",
                    e.logged()
                ),
            });
        if let Err(e) = spawned {
            // 线程起不来 ＝ 这一发没成：照样经 `booked` 放开、记下。
            if let Err(said) = booked(agent, &a, Err(run_failed(&e))) {
                tracing::warn!("[warm] 开窗线程起不来：{}", said.logged());
            }
        }
    }
}

// 发不成的那一句（码 · 句子 · 原话）。
use crate::common::said::Said;

/// 认下之后发那一句、记账（`kick` 的线程与命令都经它）。
pub(crate) fn send_booked(agent: &str, account: &str, own: &Own) -> Result<Option<u64>, Said> {
    booked(agent, account, send(agent, account, own))
}

/// ★ 认下的那一发怎么收场，记进那一本（唯一一处）：成了 ⇒ 记回来的重置时刻（占着）；没成 ⇒ 当场放开、记下几点 · 为什么，错照原样回。
fn booked(agent: &str, account: &str, r: Result<Option<u64>, Said>) -> Result<Option<u64>, Said> {
    match &r {
        Ok(at) => book().landed(agent, account, *at),
        Err(e) => book().failed(agent, account, crate::common::time::now_secs(), e),
    }
    r
}

/// 开窗线程起不来那一句：`beQuotaWarm.run.failed` 带原因词，原话经 [`crate::platform::child::spawn_said`]。
fn run_failed(e: &std::io::Error) -> Said {
    crate::common::said::Said::new(
        "failed",
        crate::platform::child::spawn_said(e, |why| {
            copy_core::copy_text("beQuotaWarm.run.failed", &[("why", why)])
        }),
    )
}

/// 开窗那一句。
const PROMPT: &str = "Reply with the single letter a.";

/// 用 `account` 问一句（[`crate::history::ask_once`]）、等它说完；回额度账里那个号此刻的 5 小时窗重置时刻（没读到 ⇒ 空）。
/// `route` ＝ 路由名（`claude-code` 一类）。这一家没有「问一句」那一形 ⇒ 不发；号不在账号库里 ⇒ ccm 自己拒（照它的原话报）。
pub(crate) fn send(route: &str, account: &str, own: &Own) -> Result<Option<u64>, Said> {
    send_by(route, account, own, |ask| {
        crate::history::ask_once::ask_once(own, ask)
    })
}

/// [`send`] 交出去问的那一口换成 `ask`（生产只 [`send`] 一处，交 `history::ask_once`；判据交替身）：
/// 那一问是 路由名 · 号（账号 0 ⇒ 这台本来那一份登录）· 最便宜那一档 · [`PROMPT`] · [`SEND_WITHIN`]。
pub(crate) fn send_by(
    route: &str,
    account: &str,
    own: &Own,
    ask: impl FnOnce(&crate::history::ask_once::AskOnce<'_>) -> Result<String, Said>,
) -> Result<Option<u64>, Said> {
    ask(&crate::history::ask_once::AskOnce {
        route,
        account: (account != acct_core::BARE_ACCOUNT).then_some(account),
        tier: crate::history::ask_once::Tier::Cheap,
        prompt: PROMPT,
        deadline: SEND_WITHIN,
    })?;
    let quota =
        super::ledger::Ledger::at(own.root().map(|d| super::ledger::path_under(d.as_path())));
    Ok(resets_5h(
        &quota,
        route,
        account,
        crate::common::time::now_secs(),
    ))
}

/// 额度账里那个号 5 小时窗的重置时刻：窗口只照事实的证据（[`super::facts::current`] ＋ [`super::facts::pick`]；
/// 窗口名 → 语义位照适配层）；那一窗过了重置（`Closed`，事实里不带重置）⇒ 不回。
fn resets_5h(quota: &super::ledger::Ledger, agent: &str, account: &str, now: u64) -> Option<u64> {
    let slot = crate::agents::route_named(agent).and_then(crate::agents::window_slot_of)?;
    let o = super::facts::current(&quota.entry(agent, account)?, now);
    super::facts::pick(&o.reading, cmd_wire::accounts::quota::SLOT_5H, now, &slot)?
        .resets_at
        .filter(|t| *t > now)
}

/// `quota-warm` 的入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(deny_unknown_fields)]
pub struct QuotaWarmReq {
    /// 哪一家（线上的 kind）。
    pub(crate) agent: crate::agents::AgentKind,
    /// 账号库里的号（配置目录末段；账号 0 是 `0`）。
    pub(crate) account: String,
}

/// `quota-warm` 的回包。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct Warmed {
    /// 哪一家（同入参）。
    pub(crate) agent: crate::agents::AgentKind,
    /// 号（同入参）。
    pub(crate) account: String,
    /// 这一趟真发了（`false` ＝ 15 分钟内发成过 · 正在发，照那一次答；没成的那一发不算，不挡这一趟）。
    pub(crate) sent: bool,
    /// 那一发发出的时刻（unix 秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) at: u64,
    /// 回来的重置时刻（额度账里那个号的 5 小时窗；没读到 ⇒ `null`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub(crate) resets_at: Option<u64>,
    /// 这一趟之前最近那一发没成（几点 · 为什么）；之后发成过 · 从没没成过 ⇒ `null`。没成的那一发不占 15 分钟。
    pub(crate) failed: Option<WarmFailed>,
}

/// 没成的那一发：几点 · 为什么（那一句只带原因词）· 下层原话。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct WarmFailed {
    /// 没成的那一刻（unix 秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) at: u64,
    /// 为什么没成（给人看的那一句）。
    pub(crate) why: crate::common::cells::Words,
    /// 下层原话（起不来 · 退出码与它那一行；没有 ⇒ `null`）。
    pub(crate) raw: Option<String>,
}

crate::wire::typed::codes! {
    /// `quota-warm` 的码。
    pub enum WarmErr {
        /// 那一发没在期限里说完。
        ChildTimedOut = "child_timed_out",
        /// 起不来 · 退出码非零（它自己那句话进原话）。
        NotSent = "failed",
        /// 工作目录建不了。
        IoFailed = "io_failed",
        /// 这一家没有「问一句」那一形。
        Unsupported = "unsupported",
        /// 回话读不懂（那一形的 `read` 说的那一处进原话）。
        Unreadable = "unreadable",
    }
}

/// `quota-warm`：用某个号发一句、让它的 5 小时窗开始计时（等那一发说完 ⇒ 阻塞档，总期限登记在 `caps.rs`）。
pub struct QuotaWarm;

impl crate::wire::typed::Command for QuotaWarm {
    const NAME: &'static str = "quota-warm";
    type Req = QuotaWarmReq;
    type Reply = Warmed;
    type Err = WarmErr;
}

impl crate::wire::typed::Handle for QuotaWarm {
    type Needs = crate::wire::typed::needs::Own;
    async fn run(
        req: QuotaWarmReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<Warmed, WarmErr> {
        answer(&req, &cx.needs, crate::common::time::now_secs())
            .map_err(|f| crate::wire::typed::of_fail(f, WarmErr::NotSent))
    }
}

/// `quota-warm` 本体：15 分钟内发成过 · 正在发 ⇒ 照那一次答、不发；否则发、等它说完（没成的那一发不挡）。
fn answer(req: &QuotaWarmReq, own: &Own, now: u64) -> Result<Warmed, Said> {
    let route = crate::agents::pick_route(Some(&req.agent)).map_err(|_| {
        crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said(
                "`agent` must be an agent kind such as \"claude\"",
            ),
        )
    })?;
    let agent = route.id();
    if !relay_route_core::account_ok(&req.account) {
        return Err(crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said("`account` must be an account id"),
        ));
    }
    // 这一趟之前最近那一发没成的那一条（成了一次就清掉），照实带上。
    let failed = book().last_failed(agent, &req.account);
    let reply = |sent, s: Sent| Warmed {
        agent: req.agent.clone(),
        account: req.account.clone(),
        sent,
        at: s.at,
        resets_at: s.resets_at,
        failed: failed.clone(),
    };
    if book()
        .claim(agent, std::slice::from_ref(&req.account), now)
        .is_empty()
    {
        let s = book().sent(agent, &req.account).unwrap_or(Sent {
            at: now,
            resets_at: None,
        });
        return Ok(reply(false, s));
    }
    // 这一趟自己没成 ⇒ 照旧回错（原因原样带上）；那一本由 `send_booked` 放开、记下。
    let at = send_booked(agent, &req.account, own)?;
    Ok(reply(
        true,
        Sent {
            at: now,
            resets_at: at,
        },
    ))
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/quota/warm_tests.rs"]
mod tests;
