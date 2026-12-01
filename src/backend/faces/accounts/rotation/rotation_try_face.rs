//! 帧面 `rotation-try`（typed）：拿一份策略文件的原文（＋ 可选的设置 · 会话状态 · 时刻）照此刻的事实判一次、往后推演，不写盘不换号。
//! skill 试跑与测试台用它。

use crate::wire::typed::Command;
use backend_accounts::rotation::rules::decide::{self, Pick};
use backend_accounts::rotation::rules::simulate;
use backend_accounts::rotation::rules::{Acct, Member, Pool};
use backend_accounts::rotation::setup::{self, script};
pub(crate) use cmd_wire::accounts::rotation::{
    RotTryDecision, RotTryLane, RotTryRow, RotTrySeg, RotTrySwitch, RotTryTick, RotTryTimeline,
    RotTryUse, RotationTryReply, RotationTryReq,
};

crate::wire::typed::codes! {
    /// `rotation-try` 自己的码。
    pub enum RotationTryErr {
        /// 那份原文读不懂（头的形状 · 编不过 · 没有 `score`）。
        BadStrategy = "bad_strategy",
    }
}

/// `rotation-try`：读额度账与账号库、在沙箱里跑策略 ⇒ 阻塞档。
pub struct RotationTry;

impl Command for RotationTry {
    crate::wire::typed::by_call!(RotationTryReq);
    type Err = RotationTryErr;
}

impl crate::wire::typed::Handle for RotationTry {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: RotationTryReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotationTryReply, RotationTryErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            let ctx = crate::faces::accounts::rotation::rotation_face::Ctx::here();
            // 没写家 ⇒ 默认那一家（照请求的规整，`pick_route`）。
            let agent = crate::agents::pick_route(req.agent.as_ref())
                .map_err(|e| RotationTryErr::BadArgs(e.into()))?
                .id();
            let row = ctx.row(agent);
            let now = crate::common::time::now_secs();
            let mut facts: Vec<Acct> = ctx
                .hop
                .facts(agent, &row, now, &cx.tz)
                .iter()
                .map(|x| Acct::of_fact(agent, x))
                .collect();
            ctx.hop.with_past(agent, &mut facts, now);
            // 同真判：别家的号接在后面，策略选了别家的号试跑里也认得出。
            facts.extend(ctx.hop.elsewhere(agent, now));
            // 带了池子 ⇒ 这台此刻那一家池里的会话一起判。
            let members = match &req.pool {
                Some(pool) => {
                    let pool = crate::agents::pick_route(Some(pool))
                        .map_err(|e| RotationTryErr::BadArgs(e.into()))?
                        .id();
                    ctx.hop.members_here(pool, now)
                }
                None => Vec::new(),
            };
            try_pool(&req, agent, &facts, members, now, &cx.tz)
        }
    }
}

/// 试跑那一条会话在池里的 id。
const TRY_SID: &str = "try";

/// 只试跑那一条会话（[`try_pool`] 不带成员；判据用）。
#[cfg(test)]
pub(crate) fn try_with(
    req: &RotationTryReq,
    agent: &str,
    facts: &[Acct],
    now: u64,
    tz: &crate::common::time::Tz,
) -> Result<RotationTryReply, RotationTryErr> {
    try_pool(req, agent, facts, Vec::new(), now, tz)
}

/// 本体（测试给假的事实 · 成员与钟）。`members` 不空 ⇒ 池里就是它们（整池判一次、推演，回包每号一行，那一判照第一条交）；
/// 空 ⇒ 池里只有照请求拼的那一条试跑的会话。`tz` ＝ 看的那一台的时区（时刻的字照它写）。
pub(crate) fn try_pool(
    req: &RotationTryReq,
    agent: &str,
    facts: &[Acct],
    members: Vec<Member>,
    now: u64,
    tz: &crate::common::time::Tz,
) -> Result<RotationTryReply, RotationTryErr> {
    let file = script::parse(&req.source).map_err(|f| {
        let at = f.line.map(|l| format!("line {l}: ")).unwrap_or_default();
        RotationTryErr::BadStrategy(crate::common::contract::malformed_said(&format!(
            "{at}{}",
            f.msg
        )))
    })?;
    // 分时段照策略头里的时区算；时刻的字照看的那一台（`tz`）写。
    let plan = setup::adopted_of_file("", "", &file, req.settings.as_ref());
    let clock_of = |t: u64| backend_accounts::rotation::rules::clock_at(&plan.tz, t);
    let settings = &plan.settings;
    let start = req
        .start
        .clone()
        .or_else(|| {
            facts
                .iter()
                .find(|f| f.agent == agent)
                .map(|f| f.id.clone())
        })
        .unwrap_or_default();
    let mut member = Member {
        sid: TRY_SID.to_string(),
        current: req.current.clone().unwrap_or_else(|| start.clone()),
        start,
        temp: req.temp.clone(),
        ..Member::default()
    };
    let mut use_now_refused = None;
    if let Some(a) = req.use_now.as_deref() {
        match decide::use_now(&member, agent, facts, now, a) {
            Ok(m) => member = m,
            Err(at) => use_now_refused = Some(at),
        }
    }
    // 试跑的会话是 `agent` 那一家的（`facts` 本家的号在前、别家的号接在后）：带了成员 ⇒ 池里就是它们，否则只有试跑这一条。
    let whole = !members.is_empty();
    let members = if whole { members } else { vec![member] };
    let sid = members[0].sid.clone();
    let pool = Pool {
        agent: agent.to_string(),
        accounts: facts.to_vec(),
        members,
        settings: settings.clone(),
        memo: None,
        now,
        clock: clock_of(now),
    };
    let d = decide::turn(&pool, &plan);
    let hours = u64::from(req.hours.unwrap_or(12).clamp(1, 48));
    let budget = backend_accounts::rotation::rules::code::Budgeted::new(&plan);
    let tl = simulate::simulate(&pool, &budget, &clock_of, now + hours * 3600);
    let source = match &req.settings {
        Some(s) => {
            let mut head = file.head.clone();
            head.settings = s.clone();
            Some(
                script::with_head(&req.source, &head)
                    .map_err(|f| RotationTryErr::BadStrategy(f.msg.into()))?,
            )
        }
        None => None,
    };
    Ok(RotationTryReply {
        now,
        description: file.about.clone(),
        source,
        use_now_refused,
        // `turn` 每个成员恰交一条。
        decision: decision_of(agent, &d, d.seat(&sid).expect("池里的成员一条一条有结论")),
        timeline: timeline_of(&tl, &sid, agent, now, now + hours * 3600, tz),
        pool: if whole {
            crate::faces::accounts::rotation::rotation_view_face::pool_rows(
                &pool,
                &d,
                &tl,
                tz,
                &backend_accounts::manage::library::account_colors(),
            )
        } else {
            Vec::new()
        },
    })
}

/// ★ 理由写成一句（`rotation-try` · `rotation-view` 的 `seat.why` · `decision.why` · 换号记录的 `because` 都经这一处）：
/// 积木交的码 ＋ 数照码挑文案表里的一句，数写成「约 160 万」那样；策略自己写的那一句（`#{code: "text", text}`）照写；
/// 无法识别的码只说无法识别（原样在换号记录的复制详情里）。`at` ＝ 这一条落在的号（留 ⇒ 原号；换 ⇒ 新号）。
pub(crate) fn why_line(agent: &str, at: Option<&str>, r: &serde_json::Value) -> String {
    use backend_accounts::quota::name_words::account_text_of;
    let name = |a: Option<&str>| {
        a.map_or_else(
            || copy_core::copy_text("beRotation.reason.unknown", &[]),
            |a| account_text_of(agent, a),
        )
    };
    let num = |k: &str| amount(r.get(k).and_then(serde_json::Value::as_f64));
    let cost = |side: &str, k: &str| {
        r.get(side)
            .and_then(|c| c.get(k))
            .and_then(serde_json::Value::as_f64)
    };
    let diff = |a: Option<f64>, b: Option<f64>| amount(a.zip(b).map(|(a, b)| a - b));
    let to = name(r.get("to").and_then(serde_json::Value::as_str).or(at));
    let bar = amount(
        r.get("k")
            .and_then(serde_json::Value::as_f64)
            .zip(r.get("se").and_then(serde_json::Value::as_f64))
            .map(|(k, se)| k * se),
    );
    let stuck = diff(cost("stay", "stuck"), cost("move", "stuck"));
    let rewrite = diff(cost("move", "rewrite"), cost("stay", "rewrite"));
    let account = name(at);
    let (need, room) = (num("need"), num("room"));
    let other = || copy_core::copy_text("beRotation.reason.other", &[]);
    match decide::reason_code(r) {
        Some("text") => match r.get("text") {
            Some(serde_json::Value::String(t)) => t.clone(),
            _ => other(),
        },
        Some("stay") => copy_core::copy_text("beRotation.reason.stay", &[("account", &account)]),
        Some("forced") => copy_core::copy_text(
            "beRotation.reason.forced",
            &[("account", &account), ("need", &need), ("room", &room)],
        ),
        Some("new") => copy_core::copy_text(
            "beRotation.reason.new",
            &[("account", &account), ("need", &need), ("room", &room)],
        ),
        Some("no_room") => copy_core::copy_text(
            "beRotation.reason.noRoom",
            &[("account", &account), ("need", &need), ("room", &room)],
        ),
        Some("gain") => copy_core::copy_text(
            "beRotation.reason.gain",
            &[
                ("to", &to),
                ("stuck", &stuck),
                ("rewrite", &rewrite),
                ("gain", &num("gain")),
                ("bar", &bar),
            ],
        ),
        Some("under_bar") => copy_core::copy_text(
            "beRotation.reason.underBar",
            &[
                ("account", &account),
                ("to", &to),
                ("rewrite", &rewrite),
                ("stuck", &stuck),
                ("gain", &num("gain")),
                ("bar", &bar),
            ],
        ),
        _ => other(),
    }
}

/// 换号记录里存的那一格读成一句：账本里存的是码 ＋ 数原样（一行 JSON），照 [`why_line`] 写；
/// 不是那一形（旧账本里写好的字 · 停发那一句）⇒ 照原样。
pub(crate) fn why_logged(agent: &str, at: &str, w: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(w) {
        Ok(r) if decide::reason_code(&r).is_some() => why_line(agent, Some(at), &r),
        _ => w.to_string(),
    }
}

/// 一个用量（token 数）写成「1.2 万」「160 万」「3.4 亿」那样；说不出 ⇒「说不清」。
fn amount(n: Option<f64>) -> String {
    let Some(n) = n.filter(|n| n.is_finite()) else {
        return copy_core::copy_text("beRotation.reason.unknown", &[]);
    };
    let short = |x: f64| {
        let r = (x * 10.0).round() / 10.0;
        if r.fract() == 0.0 || r.abs() >= 100.0 {
            format!("{}", r.round() as i64)
        } else {
            format!("{r:.1}")
        }
    };
    let a = n.abs();
    if a >= 1e8 {
        copy_core::copy_text("beRotation.num.yi", &[("n", &short(n / 1e8))])
    } else if a >= 1e4 {
        copy_core::copy_text("beRotation.num.wan", &[("n", &short(n / 1e4))])
    } else {
        format!("{}", n.round() as i64)
    }
}

/// 一判里一个成员那一条写成线上的形（`rotation-try` · `rotation-view` 同用）：每号一行理由照策略给号的 `note`，
/// 分到的号那一行照它给这条会话的 `why`。
pub(crate) fn decision_of(agent: &str, d: &decide::Decision, s: &decide::Seat) -> RotTryDecision {
    let (pick, hold_until) = match &s.pick {
        Pick::Use(a) => (Some(a.clone()), None),
        Pick::Hold { until, .. } => (None, *until),
    };
    let mut why: Vec<RotTryRow> = d
        .note
        .iter()
        .map(|(a, r)| RotTryRow {
            account: a.clone(),
            why: why_line(agent, Some(a), r),
        })
        .collect();
    if let (Some(a), Some(r)) = (&pick, &s.why) {
        why.retain(|x| x.account != *a);
        why.push(RotTryRow {
            account: a.clone(),
            why: why_line(agent, Some(a), r),
        });
    }
    RotTryDecision {
        pick,
        hold_until,
        order: s.order.clone(),
        why,
        from_temp: s.from_temp,
        skipped: s.skipped.clone(),
        temp: s.temp.clone(),
        next_node: d.tn,
        strategy_error: d.strategy_error.as_ref().map(|e| e.msg.clone()),
    }
}

/// 推演写成线上的形（`rotation-try` · `rotation-view` 设置页那一形同用）。
/// 取整池推演里会话 `sid` 那一行（号那几行整池一份，它先不用的号整行写「不用」）。
/// `agent` 是推演的那条会话那一家（推演只换本家的号，号名照它问）；`[now, end)` 是推演的那一截；
/// `tz` 是看的那一台的时区（钟面都按它写）。刻度从此刻起，步长照往后推多久定。
pub(crate) fn timeline_of(
    tl: &simulate::Timeline,
    sid: &str,
    agent: &str,
    now: u64,
    end: u64,
    tz: &crate::common::time::Tz,
) -> RotTryTimeline {
    let face = |t: u64| crate::common::time::hm(tz.local(i64::try_from(t).unwrap_or(i64::MAX)));
    let line = tl.line(sid);
    let uses = line.map_or(&[][..], |l| l.uses.as_slice());
    let off = |a: &str| line.is_some_and(|l| l.off.iter().any(|o| o == a));
    RotTryTimeline {
        switches: line
            .map(simulate::Line::switches)
            .unwrap_or_default()
            .into_iter()
            .map(|(at, account)| RotTrySwitch {
                at,
                at_text: face(at),
                account,
            })
            .collect(),
        uses: uses
            .iter()
            .map(|u| {
                let account = match &u.pick {
                    Pick::Use(a) => Some(a.clone()),
                    Pick::Hold { .. } => None,
                };
                RotTryUse {
                    from: u.from,
                    to: u.to,
                    text: use_text(agent, account.as_deref()),
                    account,
                    from_temp: u.from_temp,
                    skipped: u.skipped.clone(),
                }
            })
            .collect(),
        lanes: tl
            .lanes
            .iter()
            .map(|(a, segs)| RotTryLane {
                account: a.clone(),
                segs: segs
                    .iter()
                    .enumerate()
                    .map(|(k, s)| RotTrySeg {
                        from: s.from,
                        to: s.to,
                        sendable: s.sendable,
                        reset: s.reset,
                        text: if off(a) {
                            copy_core::copy_text("rot.sim.off", &[])
                        } else {
                            // 此刻那段写剩多少（100 − 各窗里用得多的那个，不低于 0）。
                            let most = s.used.values().copied().fold(0.0, f64::max);
                            seg_text(
                                s.sendable,
                                s.reset,
                                &face(s.from),
                                (k == 0).then(|| (100.0 - most).max(0.0)),
                            )
                        },
                    })
                    .collect(),
            })
            .collect(),
        truncated: tl.truncated,
        ticks: ticks_of(now, end, end.saturating_sub(now) <= 12 * 3600, tz)
            .into_iter()
            .map(|at| RotTryTick { at, text: face(at) })
            .collect(),
    }
}

/// 最上那条一段写的字：用 `agent` 那一家哪个号 ⇒ 它的号名（同号牌那一格）；停发 ⇒ 「停下」那一句。
fn use_text(agent: &str, account: Option<&str>) -> String {
    match account {
        Some(a) => backend_accounts::quota::name_words::account_text_of(agent, a),
        None => copy_core::copy_text("rot.sim.hold", &[]),
    }
}

/// 时间轴上一段写的字：发不出去 ⇒ 空；开头刚开了新窗 ⇒ `↻HH:MM`；此刻那段（`left` 有）⇒ 剩多少；别的空。
fn seg_text(sendable: bool, reset: bool, at: &str, left: Option<f64>) -> String {
    match (sendable, reset, left) {
        (false, ..) => String::new(),
        (true, true, _) => copy_core::copy_text("acct.reset.at", &[("at", at)]),
        (true, false, Some(n)) => {
            copy_core::copy_text("rot.sim.left", &[("n", &format!("{}", n.round()))])
        }
        (true, false, None) => String::new(),
    }
}

/// 刻度落在哪几刻：`from` 之后、`end` 以内，看的那一台的整点；推 12 小时以内（`short`）每 2 小时，更长每 4 小时。
fn ticks_of(from: u64, end: u64, short: bool, tz: &crate::common::time::Tz) -> Vec<u64> {
    let step: i64 = if short { 2 } else { 4 };
    let mut out = Vec::new();
    let Ok(mut t) = i64::try_from(from) else {
        return out;
    };
    let end = i64::try_from(end).unwrap_or(i64::MAX);
    // 往后找第一个本地整点、且本地钟点是 step 的倍数的那一刻；之后每 step 小时一格（跨夏令时照那一刻的本地钟重对齐）。
    t = t - tz.local(t).rem_euclid(3600) + 3600;
    while t <= end {
        if (tz.local(t).rem_euclid(86_400) / 3600) % step == 0 {
            out.push(u64::try_from(t).unwrap_or(0));
            t += step * 3600;
        } else {
            t += 3600;
        }
    }
    out
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/accounts/rotation/rotation_try_face_tests.rs"]
mod tests;
