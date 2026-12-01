//! 帧面：会话侧的临时动作（typed，基础功能层）—— 拖出来的先后 · 先不用的号（`rotation-temp`）· 现在用（`rotation-use-now`）。
//! 都只这个会话、不改策略：只拿事实拦（策略的上限不拦），写进 `rotation.json` 会话那一条。

use crate::faces::accounts::rotation::rotation_face::Ctx;
use crate::wire::typed::Command;
use backend_accounts::rotation;
use backend_accounts::rotation::rules::book::{self, Session};
use backend_accounts::rotation::rules::decide::{self, Decision, Seat};
use backend_accounts::rotation::rules::{simulate, Acct, Adopted};
use backend_accounts::rotation::schedule;
pub(crate) use cmd_wire::accounts::rotation::{
    RotDone, RotTempOp, RotationTempReply, RotationTempReq, RotationUseNowReq,
};
use copy_core::copy_text;

fn no_session() -> String {
    copy_text("beRotation.session.gone", &[])
}

fn note(e: crate::common::said::Said) -> String {
    crate::common::said::IntoNote::into_note(e)
}

fn session_of(ctx: &Ctx, sid: &str) -> Option<Session> {
    ctx.hop.store.shared().sessions.get(sid).cloned()
}

// ── 判一次 · 推演（视图与临时动作同用） ────────────────────────────────────────────────────

/// 此刻那一判、推演到 `end`：事实 · 那一判 · 推演。
pub(crate) struct Judged {
    pub(crate) facts: Vec<Acct>,
    pub(crate) d: Decision,
    /// 这条会话那一条。
    pub(crate) seat: Seat,
    pub(crate) tl: simulate::Timeline,
}

/// 视图与会话侧的临时动作同照这一处判、推演：会话在一个池子里（本机池 · 单人池）⇒ 问那个池子（[`Hop::look`]：上一判还作数就是它，否则干判一次），整池推演；
/// 设置页（`sid` 空，看一份文件此刻的设置）· 会话不在池里 ⇒ 照那一份、只这一条判。
///
/// `book` 是调用方此刻拿的那一份账本（同一条命令里只拿一次：账本一大，拿一份就是整本拷一遍）。
///
/// [`Hop::look`]: backend_accounts::relay::rotate::Hop::look
#[expect(
    clippy::too_many_arguments,
    reason = "判一次要的几样（账本 · 会话 · 那一份 · key 表 · 钟 · 推到哪）各从调用方来"
)]
pub(crate) fn judged(
    ctx: &Ctx,
    book: &book::Book,
    sid: &str,
    session: &Session,
    plan: &Adopted,
    row: &dyn Fn(&str) -> Option<backend_accounts::relay::table::KeyRow>,
    now: u64,
    reach: Reach,
) -> Judged {
    let clock = |t| backend_accounts::rotation::rules::clock_at(&plan.tz, t);
    let budget = backend_accounts::rotation::rules::code::Budgeted::new(plan);
    let sim = |pool: &backend_accounts::rotation::rules::Pool| match reach {
        Reach::Full(end) => simulate::simulate(pool, &budget, &clock, end),
        Reach::FirstSwitch(end) => simulate::until_switch(pool, &budget, &clock, end, sid),
    };
    let pool = (!sid.is_empty()).then(|| book.pool_of(sid)).flatten();
    if let Some(v) = pool.as_ref().and_then(|p| ctx.hop.look(p, sid, row, now)) {
        if let Some(seat) = v.decision.seat(sid).cloned() {
            let tl = sim(&v.pool);
            return Judged {
                facts: v.pool.accounts,
                d: v.decision,
                seat,
                tl,
            };
        }
    }
    let facts = ctx.hop.accts(
        &session.agent,
        &[session.start.clone()],
        &plan.settings,
        row,
        now,
    );
    let memo = schedule::memo_of(
        book,
        &pool.unwrap_or_else(|| schedule::PoolId::Machine(session.agent.clone())),
    );
    let pool = ctx
        .hop
        .pool(sid, session, plan, facts.clone(), now, &[], memo);
    let d = decide::turn(&pool, plan);
    let tl = sim(&pool);
    // 池里只有这一条会话，`turn` 每个成员恰交一条。
    let seat = d.seat(sid).cloned().expect("池里的成员一条一条有结论");
    Judged { facts, d, seat, tl }
}

/// [`judged`] 推多远：推满到那一刻 · 推到这条会话第一次换号就停（至多到那一刻；只要它「下一个」的那几处用）。
#[derive(Clone, Copy)]
pub(crate) enum Reach {
    Full(u64),
    FirstSwitch(u64),
}

/// 这个会话照它判的那一份（本机池 ⇒ 这台载入的；自己一份 ⇒ 它的副本）判一次、推演到 `end`。
fn judged_session(ctx: &Ctx, sid: &str, s: &Session, now: u64, end: u64) -> Judged {
    let book = ctx.hop.store.shared();
    let plan = Adopted::of(book.plan_for(s));
    let row = ctx.row(&s.agent);
    judged(ctx, &book, sid, s, &plan, &row, now, Reach::Full(end))
}

// ── rotation-temp ─────────────────────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-temp` 自己的码。
    pub enum RotationTempErr {
        NoSession = "no_session",
        /// 那个号不在这台的账号里。
        NotListed = "not_listed",
        /// 拖到第一格（现在用它）而它事实上发不出去（同 `rotation-use-now`）。
        Unusable = "unusable",
        IoFailed = "io_failed",
    }
}

/// `rotation-temp`：用户拖出来的顺序（到策略说该换的那一刻先用它）· 先不用的号（一判当用不了）。
pub struct RotationTemp;

impl Command for RotationTemp {
    crate::wire::typed::by_call!(RotationTempReq);
    type Err = RotationTempErr;
}

impl crate::wire::typed::Handle for RotationTemp {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationTempReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotationTempReply, RotationTempErr>> + Send + 'static
    {
        let (cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            temp_with(
                &Ctx::here(),
                own,
                &req,
                crate::common::time::now_secs(),
                &cx.tz,
            )
        }
    }
}

/// 这个会话那一家交给判的那一排号（`Hop::accts`：本家的号 · 开会话用的号 · 接在后面的别家号）。
fn facts_of(ctx: &Ctx, s: &Session, now: u64) -> Vec<Acct> {
    let plan = Adopted::of(ctx.hop.store.shared().plan_for(s));
    ctx.hop.accts(
        &s.agent,
        std::slice::from_ref(&s.start),
        &plan.settings,
        &ctx.row(&s.agent),
        now,
    )
}

/// 这个号在这个会话那一家的号里吗：照交给判的那一排按（家, 号名）认（`decide::fact`；别家同名不算，开会话用的号算）。
fn listed(facts: &[Acct], s: &Session, account: &str) -> bool {
    decide::fact(facts, &s.agent, account).is_some()
}

/// 顺序 `line` 里把 `account` 拖到第 `to` 格之后，「接下来先用谁」那一串：第二格起到挪动那一截的尽头（第一格在用的号不在里头）。
/// 没挪 · 不在顺序里 · 越界 ⇒ 缺。
fn moved(line: &[String], account: &str, to: usize) -> Option<Vec<String>> {
    let i = line.iter().position(|a| a == account)?;
    if to >= line.len() || to == i {
        return None;
    }
    let mut next: Vec<String> = line.iter().filter(|a| *a != account).cloned().collect();
    next.insert(to, account.to_string());
    Some(next[1..=i.max(to)].to_vec())
}

pub(crate) fn temp_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationTempReq,
    now: u64,
    tz: &crate::common::time::Tz,
) -> Result<RotationTempReply, RotationTempErr> {
    let s =
        session_of(ctx, &req.sid).ok_or_else(|| RotationTempErr::NoSession(no_session().into()))?;
    let account = match &req.op {
        RotTempOp::Move { account, .. } | RotTempOp::Off { account, .. } => Some(account),
        RotTempOp::Clear => None,
    };
    if let Some(a) = account.filter(|a| !listed(&facts_of(ctx, &s, now), &s, a)) {
        return Err(RotationTempErr::NotListed(
            copy_text("beRotation.edit.notListed", &[("acct", a)]).into(),
        ));
    }
    // 拖到第一格 ⇒ 现在用它（同 `rotation-use-now`）。
    if let RotTempOp::Move { account, to: 0 } = &req.op {
        let use_now = RotationUseNowReq {
            sid: req.sid.clone(),
            account: account.clone(),
        };
        use_now_with(ctx, own, &use_now, now, tz).map_err(|e| match e {
            RotationUseNowErr::NoSession(t) => RotationTempErr::NoSession(t),
            RotationUseNowErr::NotListed(t) => RotationTempErr::NotListed(t),
            RotationUseNowErr::Unusable(t) => RotationTempErr::Unusable(t),
            RotationUseNowErr::IoFailed(t) => RotationTempErr::IoFailed(t),
            RotationUseNowErr::BadArgs(t) => RotationTempErr::BadArgs(t),
        })?;
        let s = session_of(ctx, &req.sid)
            .ok_or_else(|| RotationTempErr::NoSession(no_session().into()))?;
        return Ok(RotationTempReply {
            temp: s.temp,
            off: s.off,
        });
    }
    // 第几格照这个会话此刻的顺序认（写之前算好，写的那一下只动那一串）。
    let next = match &req.op {
        RotTempOp::Move { account, to } => {
            let j = judged_session(ctx, &req.sid, &s, now, now);
            moved(
                &decide::lineup_of(&s.agent, &s.current, &s.off, &j.seat, &j.facts, now),
                account,
                *to,
            )
        }
        _ => None,
    };
    let (temp, off) = rotation::face_change(&ctx.hop.store, own, |b| {
        let s = b.sessions.get_mut(&req.sid)?;
        match &req.op {
            RotTempOp::Move { .. } => {
                if let Some(all) = &next {
                    s.temp.clone_from(all);
                }
            }
            RotTempOp::Clear => s.temp.clear(),
            RotTempOp::Off { account, off } => {
                s.off.retain(|a| a != account);
                if *off {
                    s.off.push(account.clone());
                }
            }
        }
        Some((s.temp.clone(), s.off.clone()))
    })
    .map_err(|e| RotationTempErr::IoFailed(note(e).into()))?
    .ok_or_else(|| RotationTempErr::NoSession(no_session().into()))?;
    Ok(RotationTempReply { temp, off })
}

// ── rotation-use-now ──────────────────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-use-now` 自己的码。
    pub enum RotationUseNowErr {
        NoSession = "no_session",
        NotListed = "not_listed",
        /// 那个号事实上发不出去（被拒 · 没登录 · 没 key · 用满）。策略的上限不拦它。
        Unusable = "unusable",
        IoFailed = "io_failed",
    }
}

/// `rotation-use-now`：当场换到这个号、放进拖出来的顺序最前（用户的手动操作，只拿事实拦）。
pub struct RotationUseNow;

impl Command for RotationUseNow {
    crate::wire::typed::by_call!(RotationUseNowReq);
    type Err = RotationUseNowErr;
}

impl crate::wire::typed::Handle for RotationUseNow {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationUseNowReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotDone, RotationUseNowErr>> + Send + 'static
    {
        let (cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            use_now_with(
                &Ctx::here(),
                own,
                &req,
                crate::common::time::now_secs(),
                &cx.tz,
            )
        }
    }
}

/// 被拒那几句里的号名（同号牌那一格 · `accounts-list` 那一行）：交给判的那一排里别家有同名的号 ⇒ 带上这一家的叫法
/// （同「可发」那一行的号名，[`name_in`](crate::faces::accounts::quota::quota_read::name_in)），不然分不出说的是哪一家的。
fn label_of(facts: &[Acct], agent: &str, account: &str) -> String {
    let among: Vec<(String, String)> = facts
        .iter()
        .map(|a| (a.agent.clone(), a.id.clone()))
        .collect();
    crate::faces::accounts::quota::quota_read::name_in(
        crate::agents::REGISTRY,
        agent,
        account,
        &among,
    )
}

/// 换到 `account` 被拒的那一句：「号名 此刻不可用：事实那一句」；事实说不出 ⇒「号名 此刻无法发送」。
fn refused_line(facts: &[Acct], agent: &str, account: &str, why: Option<String>) -> String {
    let name = label_of(facts, agent, account);
    match why {
        Some(why) => copy_text("rot.acct.refused", &[("account", &name), ("why", &why)]),
        None => copy_text("beRotation.edit.unusable", &[("acct", &name)]),
    }
}

pub(crate) fn use_now_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationUseNowReq,
    now: u64,
    tz: &crate::common::time::Tz,
) -> Result<RotDone, RotationUseNowErr> {
    let s = session_of(ctx, &req.sid)
        .ok_or_else(|| RotationUseNowErr::NoSession(no_session().into()))?;
    let facts = facts_of(ctx, &s, now);
    if !listed(&facts, &s, &req.account) {
        return Err(RotationUseNowErr::NotListed(
            copy_text("beRotation.edit.notListed", &[("acct", &req.account)]).into(),
        ));
    }
    let row = ctx.row(&s.agent);
    let me = ctx.hop.member(&req.sid, &s, now);
    let member = match decide::use_now(&me, &s.agent, &facts, now, &req.account) {
        Ok(x) => x,
        // 被拒那一句整句在这里写（号名同号牌那一格 · 事实那一句按看的那一台的时区）：两端照摆。
        Err(_) if s.off.contains(&req.account) => {
            return Err(RotationUseNowErr::Unusable(
                copy_text(
                    "beRotation.edit.offNow",
                    &[("acct", &label_of(&facts, &s.agent, &req.account))],
                )
                .into(),
            ));
        }
        Err(_) => {
            let fact = ctx
                .hop
                .fact_one(&s.agent, &ctx.hop.book(), &req.account, &row, now, tz);
            return Err(RotationUseNowErr::Unusable(
                refused_line(&facts, &s.agent, &req.account, fact.blocked.map(|b| b.text)).into(),
            ));
        }
    };
    rotation::face_change(&ctx.hop.store, own, |b| {
        if let Some(x) = b.sessions.get_mut(&req.sid) {
            if x.current != req.account {
                let from = std::mem::replace(&mut x.current, req.account.clone());
                x.since = now;
                x.push_log(book::Log {
                    at: now,
                    from,
                    to: req.account.clone(),
                    cause: book::Cause::UseNow,
                    why: None,
                    saw: Some(schedule::saw_of(&s.agent, &me.me, &facts, now)),
                });
            }
            x.temp.clone_from(&member.temp);
        }
    })
    .map_err(|e| RotationUseNowErr::IoFailed(note(e).into()))?;
    Ok(RotDone {})
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/accounts/rotation/rotation_act_face_tests.rs"]
mod tests;
