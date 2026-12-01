//! ★ 中转发之前那一问：只问池子调度要号（[`crate::accounts::rotation::schedule::Pools::pick`]），照它交的备料。
//! 这里不判、不缓存结论、不数别的会话在哪个号；号的事实 · 活会话 · 一次性会话 · 会话量出来的照 [`Ground`] 交给调度。
//! 换到的号接不上 ⇒ 把它当这一发试过的号再问一次；上游拒了这一发 ⇒ 叫池子带着那个号重判（[`Hop::on_refused`]）。

use super::rotate::{Go, Hop, Turn, Unready};
use super::table::KeyRow;
use crate::accounts::rotation::nodes::Source;
use crate::accounts::rotation::rules::book::Session;
use crate::accounts::rotation::rules::decide::{self, Pick};
use crate::accounts::rotation::rules::{listed_ids, Acct, Adopted, Member, Pool};
use crate::accounts::rotation::schedule::{self, Ask};
use crate::agents::QuotaReading;
use crate::platform::fs::Own;
use acct_core::AccountBook;
use serde_json::Value;
use std::collections::BTreeSet;

/// 交给判的号：先照设置里的号列表（`{start: true}` ＝ 开会话用的号；号名认的是 `agent` 那一家的号），再接其余的号（照账号库的先后）。兜底取的就是这个先后。
pub(crate) fn listed(settings: &Value, agent: &str, start: &str, mut all: Vec<Acct>) -> Vec<Acct> {
    let mut out: Vec<Acct> = Vec::new();
    for id in listed_ids(settings, start) {
        if let Some(i) = decide::fact_at(&all, agent, id) {
            out.push(all.remove(i));
        }
    }
    out.extend(all);
    out
}

/// 换号这一发的结局：照哪儿发 ＋ 这一路换不过去的号各为什么（照试的先后；换成了 · 没试别的号 ⇒ 空）。
pub(crate) struct Swap {
    pub(crate) go: Go,
    pub(crate) missed: Vec<(String, Unready)>,
}

impl Swap {
    /// 交给中转的那一个去处；这一路换不过去的号各一行进日志（只有号名与原因码，不带令牌）。
    pub(crate) fn go(self) -> Go {
        for (account, why) in &self.missed {
            tracing::info!("[rotate] 换到 {account} 没换成：{why:?}");
        }
        self.go
    }
}

/// 备料最多试几个号（每试不成一个就记进 `tried` 再问一次）。
const PREPARE_TRIES: usize = 8;

/// 这一发交给调度的宿主那几口：号的事实照中转这一侧读（key 表那一行跟着这一发）。
struct RelayGround<'a> {
    hop: &'a Hop,
    row: &'a dyn Fn(&str) -> Option<KeyRow>,
    /// 写自家状态的句柄：帧面看池子那一份不给 ⇒ 不开窗。
    own: Option<&'a Own>,
}

impl schedule::Ground for RelayGround<'_> {
    fn accounts(&self, agent: &str, starts: &[String], settings: &Value, now: u64) -> Vec<Acct> {
        self.hop.accts(agent, starts, settings, self.row, now)
    }

    fn me(&self, sid: &str, now: u64) -> decide::Me {
        self.hop.quota.spend().me(sid, now)
    }

    fn live(&self) -> BTreeSet<String> {
        (self.hop.live)()
    }

    fn once(&self, sid: &str) -> bool {
        (self.hop.once)(sid)
    }

    fn resumes_within(&self, agent: &str) -> Option<u64> {
        self.hop.upstream(agent).and_then(|u| u.resumes_within)
    }

    fn warm(&self, agent: &str, ids: &[String], now: u64) {
        if let Some(own) = self.own {
            (self.hop.warm)(agent, ids, own, now);
        }
    }
}

impl Hop {
    /// ★ 交给判的那一排事实（照 [`listed`] 的先后，号列表里 `{start: true}` 照 `starts` 的第一个；`starts` 里开会话用的号不在账号库里也带上）。
    /// 用速是每个号自己在额度账里量出来的，量不到就空着；池外负载不在这里填（调度照成员算，`schedule::members`）。
    pub fn accts(
        &self,
        agent: &str,
        starts: &[String],
        settings: &Value,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        now: u64,
    ) -> Vec<Acct> {
        let lib = self.book();
        let tz = crate::common::time::Tz::default();
        let mut all: Vec<Acct> = self
            .facts(agent, row, now, &tz)
            .iter()
            .map(|f| Acct::of_fact(agent, f))
            .collect();
        for start in starts {
            if !all.iter().any(|a| a.id == *start) {
                all.push(Acct::of_fact(
                    agent,
                    &self.fact_one(agent, &lib, start, row, now, &tz),
                ));
            }
            // 开会话用的号发的是那个会话自己带的登录（同备料那一处：起会话的号恒接得上），不看账号库里那一份登录在不在、
            // 也不看那一家自己续的账号 0 此刻过没过期。
            if let Some(x) = all.iter_mut().find(|a| a.id == *start) {
                if x.barred.is_some_and(|b| {
                    matches!(
                        b.why,
                        crate::accounts::quota::facts::FactWhy::Login
                            | crate::accounts::quota::facts::FactWhy::BaseUntouched
                    )
                }) {
                    x.barred = None;
                }
            }
        }
        self.with_past(agent, &mut all, now);
        // 别家的号接在后面（判只在本家的号里排；策略选了别家的号 ⇒ 判认得出、当策略出错）。
        all.extend(self.elsewhere(agent, now));
        let first = starts.first().map_or("", String::as_str);
        listed(settings, agent, first, all)
    }

    /// 池里的这条会话：会话那一条 ＋ 本会话此刻量出来的。
    pub fn member(&self, sid: &str, s: &Session, now: u64) -> Member {
        Member {
            me: self.quota.spend().me(sid, now),
            ..schedule::members::member_of(sid, s)
        }
    }

    /// ★ 帧面看一个池子（[`schedule::Pools::view`]：本机池 · 单人池）：上一判还作数 ⇒ 那一判；否则照账本此刻的成员干判一次（`asking` 恒算活着），
    /// 事实照中转这一侧读，不写、不缓存、不开窗。那个池子没有可判的那一份 ⇒ `None`。
    pub fn look(
        &self,
        pool: &schedule::PoolId,
        asking: &str,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        now: u64,
    ) -> Option<schedule::View> {
        let here = RelayGround {
            hop: self,
            row,
            own: None,
        };
        self.pools.view(&here, pool, asking, now)
    }

    /// 这台此刻 `agent` 那一家本机池里的会话（成员照 [`schedule::members::of`]，各带它量出来的）：试跑整池用。
    pub fn members_here(&self, agent: &str, now: u64) -> Vec<Member> {
        let b = self.store.shared();
        let live = (self.live)();
        let pool = schedule::PoolId::Machine(agent.to_string());
        schedule::members::of(&b, &pool, &live, "", &|x| (self.once)(x))
            .into_iter()
            .map(|(sid, s)| self.member(sid, s, now))
            .collect()
    }

    /// 帧面看一条会话用的池子：只有这一条一个成员（别的会话都算池外负载）。判它：`decide::turn(&pool, plan)`（纯）。
    #[expect(
        clippy::too_many_arguments,
        reason = "拼一个成员的池子要的几样（会话 · 那一份 · 事实 · 此刻 · 试过的 · memo）各从不同处来"
    )]
    pub fn pool(
        &self,
        sid: &str,
        s: &Session,
        plan: &Adopted,
        mut facts: Vec<Acct>,
        now: u64,
        tried: &[String],
        memo: Option<Value>,
    ) -> Pool {
        let members = vec![Member {
            tried: tried.to_vec(),
            ..self.member(sid, s, now)
        }];
        schedule::members::fill_away(&s.agent, &mut facts, &members);
        Pool {
            agent: s.agent.clone(),
            accounts: facts,
            members,
            settings: plan.settings.clone(),
            memo,
            now,
            clock: crate::accounts::rotation::rules::clock_at(&plan.tz, now),
        }
    }

    /// 照调度交的备料：停发 ⇒ 这一家的「用满」回包；换到的号接不上 ⇒ 记进 `tried` 再问调度，还是没有 ⇒ 照开会话用的号走。
    fn go_for(
        &self,
        own: &Own,
        a: &Turn<'_>,
        lib: &AccountBook,
        mut pick: Pick,
        mut tried: Vec<String>,
        missed: &mut Vec<(String, Unready)>,
    ) -> Go {
        let here = RelayGround {
            hop: self,
            row: a.row,
            own: Some(own),
        };
        for _ in 0..PREPARE_TRIES {
            match pick {
                Pick::Hold {
                    until: Some(at),
                    account,
                } => {
                    let Some(reply) = self.upstream(a.agent).and_then(|u| u.limit_reply) else {
                        return Go::Start;
                    };
                    // 回包里卡着的那个窗口：在这一刻重置的那一窗（先看到时最早恢复的那个号）。
                    let facts =
                        self.accts(a.agent, &[a.start.to_string()], &Value::Null, a.row, a.now);
                    let win = |f: &Acct| {
                        f.windows
                            .iter()
                            .find(|(_, w)| w.resets == Some(at))
                            .map(|(k, _)| k.clone())
                    };
                    let w = account
                        .as_deref()
                        .and_then(|x| decide::fact(&facts, a.agent, x))
                        .and_then(win)
                        .or_else(|| decide::mine(&facts, a.agent).find_map(win));
                    return Go::Hold {
                        reply: reply(at, a.now, w.as_deref()),
                    };
                }
                Pick::Hold { until: None, .. } => return Go::Start,
                Pick::Use(x) => match self.prepare(own, a, lib, &x) {
                    Ok(go) => return go,
                    Err(why) => {
                        missed.push((x.clone(), why));
                        tried.push(x);
                        pick = self.pools.pick(&here, own, &ask(a, &tried));
                    }
                },
            }
        }
        Go::Start
    }

    /// 起会话的号是按量号 ⇒ 这一发当不轮换交给池子（[`Hop::metered`]）：照在用的号走，手动换号照常作数。
    fn unless_metered<'a>(&self, a: &Turn<'a>, lib: &AccountBook) -> Turn<'a> {
        Turn {
            rotate: a.rotate && !self.metered(a, lib),
            ..*a
        }
    }

    /// ★ 发之前：问池子要号，照它备料。结局里带着这一路换不过去的号各为什么（[`Swap::missed`]）。
    pub(crate) fn steer(&self, a: &Turn<'_>, own: &Own) -> Swap {
        let mut missed = Vec::new();
        let go = self.steer_go(a, own, &mut missed);
        Swap { go, missed }
    }

    fn steer_go(&self, a: &Turn<'_>, own: &Own, missed: &mut Vec<(String, Unready)>) -> Go {
        if a.sid.is_empty() || self.login_face(a.agent).is_none() {
            return Go::Start;
        }
        let Some(lib) = self.book_here() else {
            return Go::Start;
        };
        let a = &self.unless_metered(a, &lib);
        let here = RelayGround {
            hop: self,
            row: a.row,
            own: Some(own),
        };
        let pick = self.pools.pick(&here, own, &ask(a, &[]));
        self.go_for(own, a, &lib, pick, Vec::new(), missed)
    }

    /// ★ 回包被拒：叫池子带着这一发已经发过的号（`tried` ＋ 刚拒的那个）在同一发里重判。
    /// 一个号事实上都发不出去 ⇒ `None`（上游那份拒绝就是真的「用满」，中转原样交回）。
    pub(crate) fn on_refused(
        &self,
        a: &Turn<'_>,
        heard_from: &str,
        heard: &QuotaReading,
        tried: &[String],
        own: &Own,
    ) -> Option<Swap> {
        self.quota.notify(Source::Refused, Some(a.sid));
        if a.sid.is_empty() || self.login_face(a.agent).is_none() {
            return None;
        }
        let lib = self.book_here()?;
        let a = &self.unless_metered(a, &lib);
        let here = RelayGround {
            hop: self,
            row: a.row,
            own: Some(own),
        };
        // 刚回来的那一发被拒：额度账未必已经记下，照它把那个号记成被拒。
        let until = heard.resets_at.unwrap_or(a.now + 60).max(a.now + 1);
        let pick = self
            .pools
            .refused(&here, own, &ask(a, tried), heard_from, until)?;
        let mut tried = tried.to_vec();
        if !tried.iter().any(|t| t == heard_from) {
            tried.push(heard_from.to_string());
        }
        let mut missed = Vec::new();
        let go = self.go_for(own, a, &lib, pick, tried, &mut missed);
        Some(Swap { go, missed })
    }
}

/// 这一发向池子要号的那一问。
fn ask<'a>(a: &Turn<'a>, tried: &'a [String]) -> Ask<'a> {
    Ask {
        sid: a.sid,
        agent: a.agent,
        start: a.start,
        rotate: a.rotate,
        tried,
        now: a.now,
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/turn_tests.rs"]
mod tests;
