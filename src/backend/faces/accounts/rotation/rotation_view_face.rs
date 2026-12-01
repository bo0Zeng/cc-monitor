//! 帧面 `rotation-strategies` · `rotation-view`（typed，配置编辑层）：轮换的两条读；事实 · 一判 · 推演问基础层，成品在这里拼。
//! 都只回成品：策略目录里每一份（名字 · 灰字 · 版本 · 读不懂的原因 · 哪几个会话在用）；一个会话（照它载入的副本）或设置页上的一份策略
//! （照文件此刻的）此刻的设置 · 每个号的事实 · 顺序 · 这一判 · 推演 · 提示。界面照画，不判、不排、不算时刻。

use crate::common::cells::Words;
use crate::faces::accounts::quota::quota_rows::window_label;
use crate::faces::accounts::rotation::rotation_act_face::{judged, Judged, Reach};
use crate::faces::accounts::rotation::rotation_face::Ctx;
use crate::faces::accounts::rotation::rotation_try_face::{
    decision_of, timeline_of, why_line, why_logged,
};
use crate::wire::typed::Command;
use backend_accounts::quota::facts::{Fact, WinFact};
use backend_accounts::rotation::rules::book::{self, Book};
use backend_accounts::rotation::rules::decide::{self, Pick};
use backend_accounts::rotation::rules::decide::{lineup_of, plain_lineup};
use backend_accounts::rotation::rules::{standing, Adopted};
use backend_accounts::rotation::setup::{self, form, script, shelf, uses};
use backend_accounts::rotation::strategy::FailWhy;
pub(crate) use cmd_wire::accounts::rotation::{
    RotAccount, RotBadCell, RotBoard, RotCan, RotCell, RotChoice, RotDaySeg, RotGroup, RotHint,
    RotHintAct, RotHintDo, RotJoin, RotJoinChoice, RotJoinRow, RotLine, RotLogRow, RotMark,
    RotMate, RotMeter, RotNote, RotOldFile, RotPlate, RotPoolRow, RotRefused, RotRemove, RotRow,
    RotSeat, RotStrategyError, RotStrategyItem, RotTarget, RotationStrategiesReply,
    RotationStrategiesReq, RotationViewReply, RotationViewReq,
};
use cmd_wire::cells::Tone;
use copy_core::copy_text;
use serde_json::Value;

crate::wire::typed::codes! {
    /// `rotation-strategies` 自己的码（只有入参不对那一种）。
    pub enum RotationStrategiesErr {}
}

/// `rotation-strategies`：读策略目录与 `rotation.json` ⇒ 阻塞档。
pub struct RotationStrategies;

impl Command for RotationStrategies {
    crate::wire::typed::by_call!(RotationStrategiesReq);
    type Err = RotationStrategiesErr;
}

impl crate::wire::typed::Handle for RotationStrategies {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: RotationStrategiesReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<RotationStrategiesReply, RotationStrategiesErr> {
        let ctx = Ctx::here();
        let live = (ctx.hop.live)();
        Ok(strategies_with(&ctx, &req, &|sid| live.contains(sid)))
    }
}

/// 还活着、用着 `id` 那份（哪一版都算；本机池 · 单人池都算）的会话。
pub(crate) fn users(book: &Book, id: &str, live: &dyn Fn(&str) -> bool) -> Vec<String> {
    uses::in_use(book, id, None, uses::Which::All)
        .into_iter()
        .filter(|sid| live(sid))
        .collect()
}

/// 一份策略能不能删（`rotation-strategy-delete` 照这一处拒）：活会话在用 ⇒ 不能，说几个 · 谁；本机用它 ⇒ 不能。
pub(crate) fn remove_of(users: &[String], here: bool) -> RotRemove {
    let why = if !users.is_empty() {
        Some(copy_core::copy_text(
            "beRotation.strategy.inUse",
            &[("n", &users.len().to_string())],
        ))
    } else if here {
        Some(copy_core::copy_text("beRotation.edit.planHere", &[]))
    } else {
        None
    };
    let who = (!users.is_empty()).then(|| {
        let annotations = annotations();
        users
            .iter()
            .map(|sid| crate::history::session_hidden::title_here(sid, &annotations))
            .collect::<Vec<_>>()
            .join(&copy_core::copy_text("kit.text.sep", &[]))
    });
    RotRemove {
        enabled: why.is_none(),
        why,
        who,
    }
}

/// 一份写成线上那一项。
pub(crate) fn item_of(
    s: &shelf::Shelved,
    book: &Book,
    plan_id: &str,
    live: &dyn Fn(&str) -> bool,
) -> RotStrategyItem {
    let head = s.file.as_ref().ok().map(|f| &f.head);
    let description = s
        .file
        .as_ref()
        .map_or_else(|_| String::new(), |f| f.about.clone());
    RotStrategyItem {
        id: s.id.clone(),
        summary: summary_of(&description),
        description,
        rev: s.rev.clone(),
        error: s.file.as_ref().err().map(error_of),
        remove: remove_of(&users(book, &s.id, live), plan_id == s.id),
        plan: plan_id == s.id,
        tz_unknown: head.is_some_and(|h| h.tz.is_none() || h.tz_unknown),
        hand: s.file.as_ref().is_ok_and(|f| !setup::editor::made_by(f)),
    }
}

/// 说明的第一行（不空的那一行）。
fn summary_of(description: &str) -> String {
    copy_core::first_line(description).unwrap_or("").to_string()
}

/// 本体（测试给假的账本 · 判活）。
pub(crate) fn strategies_with(
    ctx: &Ctx,
    _req: &RotationStrategiesReq,
    live: &dyn Fn(&str) -> bool,
) -> RotationStrategiesReply {
    let book = ctx.hop.store.shared();
    let plan_id = ctx.setup.plan_id();
    let dir = ctx.setup.dir();
    RotationStrategiesReply {
        strategies: shelf::all(dir.as_deref())
            .iter()
            .map(|s| item_of(s, &book, &plan_id, live))
            .collect(),
        plan: plan_id,
        old_scripts: shelf::old_count(dir.as_deref()),
    }
}

/// `agent` 那一家一个号的号牌：号色照账号库（库里没有 ⇒ 缺，画中性）· 号名（照那一家问）· 号牌字（与 `accounts-list` 那一行同一处写法）。
fn plate_of(agent: &str, id: &str, colors: &std::collections::BTreeMap<String, u8>) -> RotPlate {
    use backend_accounts::quota::name_words::{account_text_of, plate_text};
    RotPlate {
        color: colors.get(id).copied(),
        label: Words(account_text_of(agent, id)),
        text: Words(plate_text(id)),
    }
}

/// 视图里 `agent` 那一家的一个号：事实（出口那一下造线上那一份）· 号牌 · 每一窗一条小计量（用满照 [`standing::used_up`] 那一处判）。
fn account_of(
    agent: &str,
    fact: Fact,
    colors: &std::collections::BTreeMap<String, u8>,
) -> RotAccount {
    let meters = fact
        .windows
        .iter()
        .map(|w| RotMeter {
            key: w.key.clone(),
            label: window_label(&w.key).into(),
            used: w.used,
            full: standing::used_up(w.used),
        })
        .collect();
    RotAccount {
        plate: plate_of(agent, &fact.account, colors),
        fact: fact.wire(),
        meters,
    }
}

/// 读不懂的那一份为什么：第几行 · 原话（哪一种常见的错只拼提示那一句，不上线：[`why_text`]）。
pub(crate) fn error_of(f: &backend_accounts::rotation::strategy::Fail) -> RotStrategyError {
    RotStrategyError {
        line: f.line,
        msg: f.msg.clone(),
    }
}

/// 出错的那种说法（文案表里的）。
fn why_text(why: FailWhy) -> String {
    match why {
        FailWhy::DivZero => copy_core::copy_text("beRotation.why.divZero", &[]),
        FailWhy::NoFn => copy_core::copy_text("beRotation.why.noFn", &[]),
        FailWhy::Type => copy_core::copy_text("beRotation.why.type", &[]),
        FailWhy::Limit => copy_core::copy_text("beRotation.why.limit", &[]),
        FailWhy::Timeout => copy_core::copy_text("beRotation.why.timeout", &[]),
        FailWhy::Index => copy_core::copy_text("beRotation.why.index", &[]),
        FailWhy::Gone => copy_core::copy_text("beRotation.why.gone", &[]),
        FailWhy::OldCtx => copy_core::copy_text("beRotation.why.oldCtx", &[]),
        FailWhy::Other => copy_core::copy_text("beRotation.why.other", &[]),
    }
}

/// 停发那一条提示写字要的（不上线）：停到的那一刻的钟面（`HH:MM`，看的那一台的时区；不在今天带日期）· 距那一刻还有多久。
struct Held {
    at: String,
    dur: String,
}

/// 提示写成一句（字照文案表）。`held` ＝ 停发那一条到几点 · 还有多久（说不出 ⇒ 缺）；`name` ＝ 那份策略的标题；
/// `why` ＝ 出错那一条是哪一种常见的错（第几行 · 说法进那一句，原话进复制详情）。
fn note_of(hint: RotHint, held: Option<&Held>, name: &str, why: FailWhy) -> RotNote {
    let text = match &hint {
        RotHint::Hold { account } => match (account, held) {
            (Some(a), Some(Held { at, dur })) => copy_core::copy_text(
                "beRotation.hint.holdUntil",
                &[("at", at), ("account", a), ("dur", dur)],
            ),
            (None, Some(Held { at, dur })) => {
                copy_core::copy_text("beRotation.hint.holdAt", &[("at", at), ("dur", dur)])
            }
            (_, None) => copy_core::copy_text("beRotation.hint.hold", &[]),
        },
        RotHint::StrategyError { error, .. } => match error.line {
            Some(l) => copy_core::copy_text(
                "beRotation.hint.errorLine",
                &[
                    ("name", name),
                    ("line", &l.to_string()),
                    ("why", &why_text(why)),
                ],
            ),
            None => copy_core::copy_text(
                "beRotation.hint.error",
                &[("name", name), ("why", &why_text(why))],
            ),
        },
        RotHint::TzUnknown { .. } => copy_core::copy_text("beRotation.hint.tz", &[]),
        RotHint::Newer => copy_core::copy_text("beRotation.hint.newer", &[("name", name)]),
        RotHint::Older { n } => {
            copy_core::copy_text("beRotation.hint.older", &[("n", &n.to_string())])
        }
        RotHint::OldScripts { n, .. } => {
            copy_core::copy_text("beRotation.hint.old", &[("n", &n.to_string())])
        }
        RotHint::WordsBad => copy_core::copy_text("beRotation.hint.words", &[]),
        RotHint::BookUnreadable { text } => text.clone(),
    };
    let detail = match &hint {
        RotHint::StrategyError { error, .. } => Some(error.msg.clone()),
        _ => None,
    };
    let tone = match &hint {
        RotHint::StrategyError { .. } | RotHint::BookUnreadable { .. } => Tone::Fail,
        RotHint::Hold { .. } => Tone::Warn,
        RotHint::TzUnknown { .. } | RotHint::OldScripts { .. } => Tone::Need,
        RotHint::Newer | RotHint::Older { .. } | RotHint::WordsBad => Tone::Plain,
    };
    RotNote {
        hint,
        tone,
        text,
        detail,
        acts: Vec::new(),
    }
}

/// 出错那一条的按钮：文件在策略目录里（`path`）⇒［看代码］；再是旧的 ctx 写法 ⇒ 先出［照编辑器重写］（`rotation-strategy-rewrite`）。
fn error_acts_of(path: Option<String>, why: FailWhy) -> Vec<RotHintAct> {
    let Some(path) = path else {
        return Vec::new();
    };
    let mut acts = Vec::new();
    if why == FailWhy::OldCtx {
        acts.push(RotHintAct {
            does: RotHintDo::Rewrite,
            label: copy_core::copy_text("rot.hint.rewrite", &[]),
            tip: Some(copy_core::copy_text("rot.hint.rewriteTip", &[])),
        });
    }
    acts.push(RotHintAct {
        does: RotHintDo::Code { path },
        label: copy_core::copy_text("rot.hint.code", &[]),
        tip: None,
    });
    acts
}

/// `agent` 那一家一条会话的换号记录配上为什么那一句（号名照那一家问）。
fn log_rows(agent: &str, log: &[book::Log]) -> Vec<RotLogRow> {
    log.iter()
        .map(|h| RotLogRow {
            moved: {
                use backend_accounts::quota::name_words::account_text_of;
                copy_core::copy_text(
                    "rot.strip.move",
                    &[
                        ("from", &account_text_of(agent, &h.from)),
                        ("to", &account_text_of(agent, &h.to)),
                    ],
                )
            },
            because: match (&h.why, &h.cause) {
                (Some(w), _) if !w.is_empty() => why_logged(agent, &h.to, w),
                (_, book::Cause::Order) => copy_core::copy_text("beRotation.cause.order", &[]),
                (_, book::Cause::Unusable) => {
                    copy_core::copy_text("beRotation.cause.unusable", &[("account", &h.from)])
                }
                (_, book::Cause::Temp) => copy_core::copy_text("beRotation.cause.temp", &[]),
                (_, book::Cause::UseNow) => copy_core::copy_text("beRotation.cause.useNow", &[]),
                (_, book::Cause::Hold { .. }) => copy_core::copy_text("beRotation.cause.hold", &[]),
                (_, book::Cause::Error) => copy_core::copy_text("beRotation.cause.error", &[]),
            },
            log: h.clone(),
        })
        .collect()
}

/// 换号记录照问的那两格取（`limit` · `sawChanged`，照 [`book::log_tail`]）再出行。
fn log_out(agent: &str, log: &[book::Log], req: &RotationViewReq) -> Vec<RotLogRow> {
    let limit = req.limit.map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    log_rows(
        agent,
        &book::log_tail(log, limit, req.saw_changed == Some(true)),
    )
}

/// 会话那一形顶栏写的名字（[`RotationViewReply::title`]）。
fn title_of(target: &RotTarget) -> Option<String> {
    let RotTarget::Session { sid } = target else {
        return None;
    };
    Some(crate::history::session_hidden::title_here(
        sid,
        &annotations(),
    ))
}

/// 会话改过的名字那张表（读不出 ⇒ 空表：照标题 · 第一句 · id 前 8 位）。
fn annotations() -> crate::history::history_annotations::Table {
    match crate::history::history_annotations::load() {
        crate::history::history_annotations::Loaded::Read(t) => t,
        _ => Default::default(),
    }
}

crate::wire::typed::codes! {
    /// `rotation-view` 自己的码。
    pub enum RotationViewErr {
        /// 中转没见过这个会话。
        NoSession = "no_session",
        /// 策略目录里没有那一份。
        NoStrategy = "no_strategy",
    }
}

/// 照那份策略的声明校验一份设置：收不下 ⇒ 那几格。
pub(crate) fn checked(file: Option<&script::File>, settings: &Value) -> Result<(), RotRefused> {
    let form = file.map_or(&[][..], |f| f.head.form.as_slice());
    let bad = form::check(form, settings);
    if bad.is_empty() {
        Ok(())
    } else {
        Err(RotRefused {
            cells: bad
                .into_iter()
                .map(|b| RotBadCell {
                    cell: b.cell,
                    code: b.code.to_string(),
                })
                .collect(),
        })
    }
}

/// `rotation-view`：读额度账 · 账号库 · 策略目录、在沙箱里跑策略 ⇒ 阻塞档。
pub struct RotationView;

impl Command for RotationView {
    crate::wire::typed::by_call!(RotationViewReq);
    type Err = RotationViewErr;
}

impl crate::wire::typed::Handle for RotationView {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: RotationViewReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotationViewReply, RotationViewErr>> + Send + 'static
    {
        let (cx, ()) = cx.split();
        async move {
            let cx = &cx;

            let ctx = Ctx::here();
            let live = (ctx.hop.live)();
            view_with(
                &ctx,
                &req,
                crate::common::time::now_secs(),
                &cx.tz,
                &|sid| live.contains(sid),
            )
            .map_err(|e| match (e, &req.target) {
                // 账本里没有它：上游是自设的那种（中转直通、不进账本）⇒ 照实写那一句。
                (RotationViewErr::NoSession(_), RotTarget::Session { sid }) => {
                    session_gone(backend_accounts::relay::session_upstream::own_upstream_here(sid))
                }
                (e, _) => e,
            })
        }
    }
}

/// 一刻的钟面（`HH:MM`，看的那一台的时区）。
fn face(t: u64, tz: &crate::common::time::Tz) -> String {
    crate::common::time::hm(tz.local(i64::try_from(t).unwrap_or(i64::MAX)))
}

/// 会话那一形至多推多远：只为「下一个」那一格的钟点，推到这条会话第一次换号就停（不上线）。
const SESSION_HOURS: u64 = 12;
/// 池子那一形「几点满」推多远（不上线）。
const POOL_HOURS: u64 = 12;

/// 顺序后面那几格是什么：会话有策略 ⇒ 接下来先用谁（可拖）；不轮换 ⇒ 只是备着的号（不可拖，不写「下一个」）。
pub(crate) enum Ahead {
    /// `next_at` ＝ 推演里第一次换号换到谁、几点（钟面；推不准 · 马上就换 ⇒ 缺）：换到的正是第二格才写钟点。
    Strategy {
        next_at: Option<(String, String)>,
    },
    Plain,
}

/// 会话的顺序成行（`line` ＝ [`lineup_of`] 排好的先后，第一格是在用的号）：哪一组 · 右格的字 · 策略那一句 · 能不能拖。
/// `ready` ＝ 这一格排不排在接下来（[`decide::ready`]，同排先后那一处）。
pub(crate) fn lines_of(
    line: &[String],
    off: &[String],
    ready: &dyn Fn(&str) -> bool,
    blocked: &dyn Fn(&str) -> Option<String>,
    why: &[(String, String)],
    ahead: Ahead,
) -> Vec<RotLine> {
    let is_off = |a: &str| off.iter().any(|x| x == a);
    line.iter()
        .enumerate()
        .map(|(i, a)| {
            let group = match () {
                () if i == 0 => RotGroup::Use,
                () if is_off(a) => RotGroup::Off,
                () if !ready(a) => RotGroup::Out,
                () => RotGroup::Next,
            };
            let state = match group {
                RotGroup::Use if is_off(a) => copy_text("beRotation.line.offUse", &[]),
                RotGroup::Use => copy_text("beRotation.line.use", &[]),
                RotGroup::Next if i == 1 && matches!(ahead, Ahead::Strategy { .. }) => match &ahead
                {
                    Ahead::Strategy {
                        next_at: Some((to, at)),
                    } if to == a => copy_text("beRotation.line.nextAt", &[("at", at)]),
                    _ => copy_text("beRotation.line.next", &[]),
                },
                RotGroup::Next => copy_text("beRotation.line.spare", &[]),
                RotGroup::Out => blocked(a).unwrap_or_else(|| copy_text("rot.order.groupOut", &[])),
                RotGroup::Off => copy_text("rot.order.groupOff", &[]),
            };
            let stay = match group {
                RotGroup::Out => Some(copy_text("beRotation.edit.unusable", &[("acct", a)])),
                RotGroup::Off => Some(copy_text("beRotation.edit.offNow", &[("acct", a)])),
                RotGroup::Use | RotGroup::Next => None,
            };
            RotLine {
                account: a.clone(),
                group,
                state,
                why: why
                    .iter()
                    .find(|(x, _)| x == a)
                    .map(|(_, w)| w.clone())
                    .filter(|w| !w.is_empty()),
                movable: group == RotGroup::Next && matches!(ahead, Ahead::Strategy { .. }),
                stay,
            }
        })
        .collect()
}

/// 中转账本里没有这个会话（`no_session`）那一句：上游是自设的 ⇒ 额度看不到 · 换号不适用；不是 ⇒ 后端没见过它。
pub(crate) fn session_gone(own_upstream: bool) -> RotationViewErr {
    RotationViewErr::NoSession(if own_upstream {
        copy_core::copy_text("acct.own.line", &[]).into()
    } else {
        copy_core::copy_text("beRotation.session.gone", &[]).into()
    })
}

/// 本体（测试给假的账本 · 额度账 · 钟 · 判活）。
pub(crate) fn view_with(
    ctx: &Ctx,
    req: &RotationViewReq,
    now: u64,
    tz: &crate::common::time::Tz,
    live: &dyn Fn(&str) -> bool,
) -> Result<RotationViewReply, RotationViewErr> {
    let base = ctx.hop.store.shared();
    let plan_id = ctx.setup.plan_id();
    let dir = ctx.setup.dir();
    let all = shelf::all(dir.as_deref());
    // 会话 ⇒ 照它载入的副本；设置页 ⇒ 照文件此刻的。
    let (session, plan, shelved, form, agent) = match &req.target {
        RotTarget::Pool { pool } => {
            let agent = crate::agents::pick_route(pool.as_ref())
                .map_err(|e| RotationViewErr::BadArgs(e.into()))?
                .id();
            let mut reply = pool_view(ctx, agent, now, tz, live);
            reply.log_page = book::log_page(&[], req.limit);
            return Ok(reply);
        }
        RotTarget::Session { sid } => {
            let s = base
                .sessions
                .get(sid)
                .cloned()
                .ok_or_else(|| session_gone(false))?;
            let loaded = base.plan_for(&s);
            let shelved = loaded.and_then(|c| shelf::find(&all, &c.id));
            let form = loaded.map(setup::form_of).unwrap_or_default();
            let agent = s.agent.clone();
            let plan = Adopted::of(loaded);
            (s, plan, shelved, form, agent)
        }
        RotTarget::Strategy { strategy } => {
            let shelved = shelf::find(&all, strategy).ok_or_else(|| {
                RotationViewErr::NoStrategy(
                    copy_core::copy_text("beRotation.strategy.gone", &[("name", strategy)]).into(),
                )
            })?;
            let (plan, form) = match &shelved.file {
                Ok(f) => (
                    setup::adopted_of_file(strategy, &shelved.rev, f, None),
                    f.head.form.clone(),
                ),
                Err(e) => (
                    Adopted {
                        id: strategy.clone(),
                        rev: shelved.rev.clone(),
                        code: Err(e.clone()),
                        ..Adopted::of(None)
                    },
                    Vec::new(),
                ),
            };
            // 设置页没有会话、请求不写家 ⇒ 默认那一家（照请求的规整，`pick_route`）；一家都没有 ⇒ 空串。
            let agent = crate::agents::pick_route(None).map_or("", crate::agents::RouteId::id);
            let s = book::Session::fresh(agent, acct_core::BARE_ACCOUNT, now);
            (s, plan, Some(shelved), form, agent.to_string())
        }
    };
    let join = match &req.target {
        RotTarget::Session { .. } => Some(join_row(&session, &all, &plan_id)),
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => None,
    };
    let unreadable = || ctx.hop.store.unreadable();
    // 账号库 · 号牌 · 这一家的事实：一条命令各取一次（事实只在用得上的那几支取）。
    let row = ctx.row(&agent);
    let lib = ctx.hop.book();
    let colors = backend_accounts::manage::library::account_colors();
    let all_facts = std::cell::OnceCell::new();
    let facts_here = || all_facts.get_or_init(|| ctx.hop.facts(&agent, &row, now, tz));
    if plan.id.is_empty() {
        let mut hints = Vec::new();
        if let Some(e) = unreadable() {
            hints.push(note_of(
                RotHint::BookUnreadable { text: e.said },
                None,
                "",
                FailWhy::Other,
            ));
        }
        // 不轮换 ＝ 不自动换：会话那一形照样一号一行（手动换号照常），不判、不推演；号都不在号列表里。
        let (lineup, ids) = match &req.target {
            RotTarget::Session { .. } => {
                let facts =
                    ctx.hop
                        .accts(&agent, &[session.start.clone()], &plan.settings, &row, now);
                let line = plain_lineup(&agent, &session.current, &session.off, &facts, now);
                let ready = |a: &str| decide::ready(&agent, &session.off, &[], &facts, a, now);
                let all = facts_here();
                let blocked = |a: &str| {
                    all.iter()
                        .find(|f| f.account == a)
                        .and_then(|f| f.blocked.as_ref())
                        .map(|b| b.text.clone())
                };
                let lines = lines_of(&line, &session.off, &ready, &blocked, &[], Ahead::Plain);
                (lines, line)
            }
            RotTarget::Strategy { .. } | RotTarget::Pool { .. } => {
                (Vec::new(), vec![session.start.clone()])
            }
        };
        return Ok(RotationViewReply {
            now,
            now_text: face(now, tz),
            title: title_of(&req.target),
            strategy: None,
            board: RotBoard::default(),
            start: session.start.clone(),
            current: session.current.clone(),
            lineup,
            manual: false,
            off: session.off.clone(),
            accounts: ids
                .iter()
                .filter(|id| !id.is_empty())
                .map(|id| {
                    account_of(
                        &agent,
                        ctx.hop.fact_one(&agent, &lib, id, &row, now, tz),
                        &colors,
                    )
                })
                .collect(),
            listed: 0,
            decision: None,
            timeline: None,
            log: log_out(&agent, &session.log, req),
            log_page: book::log_page(&session.log, req.limit),
            hints,
            can: can_of(&req.target, false),
            foot: None,
            seat: None,
            join,
            pool: Vec::new(),
        });
    }
    let sid = match &req.target {
        RotTarget::Session { sid } => sid.as_str(),
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => "",
    };
    let (hours, reach) = match &req.target {
        RotTarget::Session { .. } => (
            SESSION_HOURS,
            Reach::FirstSwitch(now + SESSION_HOURS * 3600),
        ),
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => {
            let h = u64::from(req.hours.unwrap_or(12).clamp(1, 48));
            (h, Reach::Full(now + h * 3600))
        }
    };
    let Judged { facts, d, seat, tl } = judged(ctx, &base, sid, &session, &plan, &row, now, reach);
    let item = match &shelved {
        Some(s) => item_of(s, &base, &plan_id, live),
        None => RotStrategyItem {
            id: plan.id.clone(),
            description: String::new(),
            summary: String::new(),
            rev: String::new(),
            error: None,
            remove: remove_of(&users(&base, &plan.id, live), plan_id == plan.id),
            plan: plan_id == plan.id,
            tz_unknown: false,
            hand: false,
        },
    };
    let mut hints = Vec::new();
    let mut held = None;
    if let Pick::Hold { until, account } = &seat.pick {
        let clock = crate::common::time::TextClock::new(now, tz);
        // 「还有」后面只写时长（不带格子里「距今」那个加号），同距今一样向上取整到分钟；已到 ⇒ 说不出。
        held = until.filter(|&t| t > now).map(|t| Held {
            at: clock.text(t).0,
            dur: copy_core::short_duration((t - now).div_ceil(60) * 60_000),
        });
        hints.push(RotHint::Hold {
            account: account.clone(),
        });
    }
    let why = d.strategy_error.as_ref().map_or(FailWhy::Other, |e| e.why);
    let mut error_acts = Vec::new();
    if let Some(e) = &d.strategy_error {
        let path = shelved
            .as_ref()
            .and(dir.as_deref())
            .map(|d| shelf::path_of(d, &plan.id).display().to_string());
        error_acts = error_acts_of(path, e.why);
        hints.push(RotHint::StrategyError { error: error_of(e) });
    }
    match &req.target {
        // 文件在它载入之后改过（还读得懂）⇒ 这个会话还在用旧版。
        RotTarget::Session { .. } | RotTarget::Pool { .. } => {
            if item.error.is_none() && !item.rev.is_empty() && item.rev != plan.rev {
                hints.push(RotHint::Newer);
            }
        }
        // 「都载入新版」交 `rotation-plan`：只数本机池那几条（单人池的各在自己那一形说 `Newer`）。
        RotTarget::Strategy { strategy } => {
            let n = uses::in_use(&base, strategy, Some(&item.rev), uses::Which::Machine)
                .into_iter()
                .filter(|s| live(s))
                .count();
            if n > 0 {
                hints.push(RotHint::Older { n });
            }
        }
    }
    if item.tz_unknown {
        hints.push(RotHint::TzUnknown {
            zone: tz.viewer_zone().unwrap_or_else(|| "UTC".into()),
        });
    }
    if shelved
        .as_ref()
        .and_then(|s| s.file.as_ref().ok())
        .is_some_and(|f| form::words_bad(&f.head.form))
    {
        hints.push(RotHint::WordsBad);
    }
    // 账本读不懂：会话那一形自己说；设置页由池子那一形说（不说两遍）。
    if let (Some(e), RotTarget::Session { .. }) = (unreadable(), &req.target) {
        hints.push(RotHint::BookUnreadable { text: e.said });
    }
    let old = shelf::old_files(dir.as_deref());
    if !old.is_empty() {
        hints.push(RotHint::OldScripts {
            n: old.len(),
            files: old
                .iter()
                .map(|p| RotOldFile {
                    name: p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    path: p.display().to_string(),
                })
                .collect(),
        });
    }
    let all_facts = facts_here();
    // 设置行：号列表里一个号一行（同号只认头一次，同判那一处），各带它在列表里的行号；这台账号库没有的号照出。
    let mut rows: Vec<(usize, String)> = Vec::new();
    for (i, id) in backend_accounts::rotation::rules::listed_ids(&plan.settings, &session.start)
        .into_iter()
        .enumerate()
    {
        if !rows.iter().any(|(_, x)| x == id) {
            rows.push((i, id.to_string()));
        }
    }
    let listed = rows.len();
    let ids: Vec<String> = rows
        .iter()
        .map(|(_, id)| id.clone())
        .chain(
            decide::mine(&facts, &agent)
                .map(|a| a.id.clone())
                .filter(|id| !rows.iter().any(|(_, x)| x == id)),
        )
        .collect();
    let shown: Vec<Fact> = ids
        .iter()
        .map(|id| {
            all_facts
                .iter()
                .find(|f| f.account == *id)
                .cloned()
                .unwrap_or_else(|| ctx.hop.fact_one(&agent, &lib, id, &row, now, tz))
        })
        .collect();
    let accounts: Vec<RotAccount> = shown
        .iter()
        .map(|f| account_of(&agent, f.clone(), &colors))
        .collect();
    // 换号记录只有会话那一形有。
    let own_log: &[book::Log] = match &req.target {
        RotTarget::Session { .. } => &session.log,
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => &[],
    };
    let (lineup, timeline, log) = match &req.target {
        RotTarget::Session { .. } => {
            // 推演里第一次换号：在用的号推不准几点到上限 ⇒ 不写钟点；马上就换 ⇒ 也不写（接着此刻那段）。
            let line = tl.line(sid);
            let sure = line
                .and_then(|l| l.uses.first())
                .is_some_and(|u| !u.cap_unknown);
            let next_at = line
                .map(backend_accounts::rotation::rules::simulate::Line::switches)
                .unwrap_or_default()
                .into_iter()
                .next()
                .filter(|(at, _)| sure && *at > now)
                .map(|(at, a)| (a, face(at, tz)));
            let blocked = |a: &str| {
                accounts
                    .iter()
                    .find(|x| x.fact.account == a)
                    .and_then(|x| x.fact.blocked.as_ref())
                    .map(|b| b.text.clone())
            };
            let ready = |a: &str| decide::ready(&agent, &session.off, &seat.temp, &facts, a, now);
            (
                lines_of(
                    &lineup_of(&agent, &session.current, &session.off, &seat, &facts, now),
                    &session.off,
                    &ready,
                    &blocked,
                    &decision_of(&agent, &d, &seat)
                        .why
                        .into_iter()
                        .map(|r| (r.account, r.why))
                        .collect::<Vec<_>>(),
                    Ahead::Strategy { next_at },
                ),
                None,
                log_out(&agent, own_log, req),
            )
        }
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => (
            Vec::new(),
            Some(timeline_of(&tl, sid, &agent, now, now + hours * 3600, tz)),
            Vec::new(),
        ),
    };
    let name = item.id.clone();
    let used = item.remove.who.is_some();
    let notes: Vec<RotNote> = hints
        .into_iter()
        .map(|h| {
            let mut n = note_of(h, held.as_ref(), &name, why);
            if matches!(n.hint, RotHint::StrategyError { .. }) {
                n.acts = std::mem::take(&mut error_acts);
            }
            n
        })
        .collect();
    Ok(RotationViewReply {
        now,
        now_text: face(now, tz),
        title: title_of(&req.target),
        strategy: Some(item),
        board: board_of(
            &form,
            &plan.settings,
            &rows
                .iter()
                .zip(&shown)
                .map(|((i, id), f)| (*i, f, decide::fact(&facts, &agent, id).is_some()))
                .collect::<Vec<_>>(),
        ),
        start: session.start.clone(),
        current: session.current.clone(),
        lineup,
        manual: !session.temp.is_empty(),
        off: session.off.clone(),
        accounts,
        listed,
        decision: Some(decision_of(&agent, &d, &seat)),
        timeline,
        log,
        log_page: book::log_page(own_log, req.limit),
        foot: Some(foot_of(&name, &notes, used)),
        hints: notes,
        can: can_of(&req.target, true),
        seat: match &req.target {
            RotTarget::Session { sid } => Some(seat_of(&agent, &d, &seat, sid, tz)),
            RotTarget::Strategy { .. } | RotTarget::Pool { .. } => None,
        },
        join,
        pool: Vec::new(),
    })
}

/// 一条会话叫什么（同会话那一形的 `title`）。
fn title_for(sid: &str, notes: &crate::history::history_annotations::Table) -> String {
    crate::history::session_hidden::title_here(sid, notes)
}

/// 分到的号（停发 ⇒ 缺）。
fn account_in(p: &Pick) -> Option<String> {
    match p {
        Pick::Use(a) => Some(a.clone()),
        Pick::Hold { .. } => None,
    }
}

/// 会话那一形的 `seat`：这一判给它的号 · 理由 · 同池别的几条（照池里的先后）各在哪。
fn seat_of(
    agent: &str,
    d: &decide::Decision,
    seat: &decide::Seat,
    sid: &str,
    tz: &crate::common::time::Tz,
) -> RotSeat {
    let notes = annotations();
    RotSeat {
        account: account_in(&seat.pick),
        why: seat
            .why
            .as_ref()
            .map(|r| why_line(agent, account_in(&seat.pick).as_deref(), r)),
        mates: d
            .seats
            .iter()
            .filter(|s| s.sid != sid)
            .map(|s| RotMate {
                sid: s.sid.clone(),
                title: title_for(&s.sid, &notes),
                account: account_in(&s.pick),
            })
            .collect(),
        // 停发 ⇒ 开关旁那一句：几点恢复说得出 ⇒「停到 14:05」，说不出 ⇒「已停发」。
        hold: match &seat.pick {
            Pick::Hold { until: Some(t), .. } => Some(copy_core::copy_text(
                "beRotation.seat.holdAt",
                &[("at", &face(*t, tz))],
            )),
            Pick::Hold { until: None, .. } => {
                Some(copy_core::copy_text("beRotation.seat.hold", &[]))
            }
            Pick::Use(_) => None,
        },
    }
}

/// ★ 池子每号一行（`rotation-view {pool}` · `rotation-try {pool}` 同用）：号照池子那一排本家的号的先后；上面哪几条照这一判；
/// 几点满照整池推演里那个号头一回发不出去的那一刻（此刻就发不出去 ⇒ 此刻；推演到头都发得出去 ⇒ 缺）；几点重置照证据上最早那一窗。
/// 号牌照调用方那一份（同一条命令里只取一次）。
pub(crate) fn pool_rows(
    pool: &backend_accounts::rotation::rules::Pool,
    d: &decide::Decision,
    tl: &backend_accounts::rotation::rules::simulate::Timeline,
    tz: &crate::common::time::Tz,
    colors: &std::collections::BTreeMap<String, u8>,
) -> Vec<RotPoolRow> {
    let agent = pool.agent.as_str();
    let notes = annotations();
    decide::mine(&pool.accounts, agent)
        .map(|a| RotPoolRow {
            account: a.id.clone(),
            plate: plate_of(agent, &a.id, colors),
            sessions: d
                .seats
                .iter()
                .filter(|s| matches!(&s.pick, Pick::Use(x) if *x == a.id))
                .map(|s| RotMate {
                    sid: s.sid.clone(),
                    title: title_for(&s.sid, &notes),
                    account: Some(a.id.clone()),
                })
                .collect(),
            full_at: tl
                .lanes
                .iter()
                .find(|(id, _)| *id == a.id)
                .and_then(|(_, segs)| segs.iter().find(|s| !s.sendable))
                .map_or_else(
                    || copy_core::copy_text("beRotation.pool.notFull", &[]),
                    |s| {
                        if s.from <= pool.now {
                            copy_core::copy_text("beRotation.pool.fullNow", &[])
                        } else {
                            copy_core::copy_text(
                                "beRotation.pool.fullAt",
                                &[("at", &face(s.from, tz))],
                            )
                        }
                    },
                ),
            resets_at: a
                .windows
                .values()
                .filter_map(|w| w.resets.filter(|r| *r > pool.now))
                .min()
                .map_or_else(
                    || copy_core::copy_text("beRotation.reason.unknown", &[]),
                    |r| face(r, tz),
                ),
        })
        .collect()
}

/// 池子那一形（设置页那张卡）：这台此刻这一家的池子那一判（`Hop::look`）每号一行 ＋ 每号的事实与号牌；这台不轮换 ⇒ 没有行、没有策略。
fn pool_view(
    ctx: &Ctx,
    agent: &str,
    now: u64,
    tz: &crate::common::time::Tz,
    live: &dyn Fn(&str) -> bool,
) -> RotationViewReply {
    let base = ctx.hop.store.shared();
    let row = ctx.row(agent);
    // 池子那一形交设置页别处不说的那几条：账本读不懂 · 这台那份改过了（策略出错由看那一份策略的那一形说，不说两遍）。
    let mut hints = Vec::new();
    if let Some(e) = ctx.hop.store.unreadable() {
        hints.push(note_of(
            RotHint::BookUnreadable { text: e.said },
            None,
            "",
            FailWhy::Other,
        ));
    }
    let mut reply = RotationViewReply {
        now,
        now_text: face(now, tz),
        title: None,
        strategy: None,
        board: RotBoard::default(),
        start: String::new(),
        current: String::new(),
        lineup: Vec::new(),
        manual: false,
        off: Vec::new(),
        accounts: Vec::new(),
        listed: 0,
        decision: None,
        timeline: None,
        log: Vec::new(),
        log_page: None,
        hints: Vec::new(),
        can: None,
        foot: None,
        seat: None,
        join: None,
        pool: Vec::new(),
    };
    let machine = backend_accounts::rotation::rules::book::PoolId::Machine(agent.to_string());
    let Some(v) = ctx.hop.look(&machine, "", &row, now) else {
        reply.hints = hints;
        return reply;
    };
    let plan = Adopted::of(base.plan.as_deref());
    let all = shelf::all(ctx.setup.dir().as_deref());
    reply.strategy = shelf::find(&all, &plan.id).map(|s| item_of(&s, &base, &plan.id, live));
    // 文件在这台载入之后改过（还读得懂）⇒ 这台还在用旧版（同会话那一形那一条；按钮交 `rotation-plan` 同一份）。
    if reply
        .strategy
        .as_ref()
        .is_some_and(|i| i.error.is_none() && !i.rev.is_empty() && i.rev != plan.rev)
    {
        hints.push(note_of(RotHint::Newer, None, &plan.id, FailWhy::Other));
    }
    // 卡头：哪一家 · 池里几条会话（这一判里的成员）。
    reply.title = Some(copy_core::copy_text(
        "beRotation.pool.head",
        &[
            (
                "family",
                &crate::agents::family_said_among(
                    crate::agents::REGISTRY,
                    crate::agents::kind_of_route_among(crate::agents::REGISTRY, agent),
                ),
            ),
            ("n", &v.decision.seats.len().to_string()),
        ],
    ));
    let lib = ctx.hop.book();
    let facts = ctx.hop.facts(agent, &row, now, tz);
    let colors = backend_accounts::manage::library::account_colors();
    reply.accounts = decide::mine(&v.pool.accounts, agent)
        .map(|a| {
            let f = facts
                .iter()
                .find(|f| f.account == a.id)
                .cloned()
                .unwrap_or_else(|| ctx.hop.fact_one(agent, &lib, &a.id, &row, now, tz));
            account_of(agent, f, &colors)
        })
        .collect();
    let budget = backend_accounts::rotation::rules::code::Budgeted::new(&plan);
    let tl = backend_accounts::rotation::rules::simulate::simulate(
        &v.pool,
        &budget,
        &|t| backend_accounts::rotation::rules::clock_at(&plan.tz, t),
        now + POOL_HOURS * 3600,
    );
    reply.pool = pool_rows(&v.pool, &v.decision, &tl, tz, &colors);
    reply.hints = hints;
    reply
}

/// ★ 会话那一形「轮换」那一格：此刻选的（照账本那一条的 `pool`）· 每一项（不轮换 · 本机池 · 目录里每一份的自己一份；它载入的那份
/// 已不在目录里 ⇒ 接在末尾、灰着）。本机没载入策略 ⇒ 本机池灰着；读不懂的那份灰着。字都在这里照文案表写。
fn join_row(
    s: &book::Session,
    all: &[std::sync::Arc<shelf::Shelved>],
    plan_id: &str,
) -> RotJoinRow {
    let value = match &s.pool {
        None => None,
        Some(book::Join::Machine) => Some(RotJoin::Machine),
        Some(book::Join::Own(o)) => Some(RotJoin::Own(o.copy.id.clone())),
    };
    let off = copy_text("rot.none.label", &[]);
    let machine = copy_text("beRotation.join.machine", &[]);
    let mut choices = vec![
        RotJoinChoice {
            value: None,
            shown: off.clone(),
            label: off,
            enabled: true,
            why: None,
            head: None,
        },
        RotJoinChoice {
            value: Some(RotJoin::Machine),
            shown: if plan_id.is_empty() {
                machine.clone()
            } else {
                copy_text("beRotation.join.machineOf", &[("name", plan_id)])
            },
            label: machine,
            enabled: !plan_id.is_empty(),
            why: plan_id
                .is_empty()
                .then(|| copy_text("beRotation.join.noPlan", &[])),
            head: None,
        },
    ];
    let own = |id: &str, why: Option<String>| RotJoinChoice {
        value: Some(RotJoin::Own(id.to_string())),
        label: id.to_string(),
        shown: copy_text("beRotation.join.own", &[("name", id)]),
        enabled: why.is_none(),
        why,
        head: None,
    };
    choices.extend(all.iter().map(|x| {
        own(
            &x.id,
            x.file
                .is_err()
                .then(|| copy_text("rot.top.unreadable", &[])),
        )
    }));
    if let Some(RotJoin::Own(id)) = &value {
        if !all.iter().any(|x| x.id == *id) {
            choices.push(own(
                id,
                Some(copy_text("beRotation.strategy.gone", &[("name", id)])),
            ));
        }
    }
    // 「自己一份」那一组的组名带在它的头一项上，界面照摆。
    if let Some(first) = choices
        .iter_mut()
        .find(|c| matches!(c.value, Some(RotJoin::Own(_))))
    {
        first.head = Some(copy_text("rot.join.own", &[]));
    }
    RotJoinRow { value, choices }
}

/// 编辑小窗底行：改的是哪份 ＋（有会话还在用旧版 ⇒ 那一条提示的那一句；没有会话在用 ⇒ 说没有）。
fn foot_of(name: &str, notes: &[RotNote], used: bool) -> String {
    let older = notes
        .iter()
        .find(|n| matches!(n.hint, RotHint::Older { .. }))
        .map(|n| n.text.clone());
    let tail = older.or_else(|| (!used).then(|| copy_core::copy_text("rot.pane.noUse", &[])));
    std::iter::once(copy_core::copy_text("rot.pane.foot", &[("name", name)]))
        .chain(tail)
        .collect::<Vec<_>>()
        .join(&copy_core::copy_text("kit.text.sep", &[]))
}

/// 会话那一形能做的几样：轮换的会话才有先后可拖、才有「先不用」（不轮换只用开会话的号，手动换号照常）；设置页 ⇒ 缺。
fn can_of(target: &RotTarget, rotating: bool) -> Option<RotCan> {
    match target {
        RotTarget::Session { .. } => Some(RotCan {
            reorder: rotating,
            off: rotating,
        }),
        RotTarget::Strategy { .. } | RotTarget::Pool { .. } => None,
    }
}

/// 策略写的字（界面只有中文 ⇒ 取 `zh`）。
fn text_of(t: &script::Text) -> String {
    match t {
        script::Text::One(s) => s.clone(),
        script::Text::Langs { zh, .. } => zh.clone(),
    }
}

/// 一天里的分钟 ⇒ `HH:MM`（一整天的末尾写成 24:00）。
fn day_clock(min: u64) -> String {
    if min >= form::DAY_MIN {
        copy_text("rot.day.end", &[])
    } else {
        crate::common::time::hm(i64::try_from(min * 60).unwrap_or(i64::MAX))
    }
}

/// 24 小时条上的一段配上字（数照它的样子写：整数不带小数点）。
/// 设置格里的一个数写成字（规则摘要 · 24 小时条每段同此一处）：至多两位小数、去掉尾零（0.1 + 0.2 ⇒ `0.3`，80 ⇒ `80`）。
fn num_text(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn day_seg((from, to, v): (u64, u64, f64)) -> RotDaySeg {
    let n = num_text(v);
    RotDaySeg {
        from,
        to,
        from_text: day_clock(from).into(),
        to_text: day_clock(to).into(),
        v,
        text: if v == 0.0 {
            copy_text("rot.day.zero", &[])
        } else {
            copy_text("rot.day.v", &[("v", &n)])
        }
        .into(),
        tip: copy_text(
            "rot.day.seg",
            &[
                ("from", &day_clock(from)),
                ("to", &day_clock(to)),
                ("v", &n),
            ],
        )
        .into(),
    }
}

/// 一格（24 小时条 ⇒ 每窗一格）照声明解好。
fn cells_of(c: &form::Cell, settings: &Value, row: Option<usize>) -> Vec<RotCell> {
    let label = text_of(&c.label);
    let base = RotCell {
        key: c.key.clone(),
        kind: c.kind,
        window: None,
        label: label.clone().into(),
        help: c.help.as_ref().map(text_of).filter(|h| !h.is_empty()),
        v: Value::Null,
        num: None,
        from: form::RotFrom::Default,
        nullable: c.nullable.as_ref().map(text_of),
        choices: c
            .choices
            .iter()
            .map(|x| RotChoice {
                v: x.v.clone(),
                label: text_of(&x.label),
            })
            .collect(),
        min: c.min,
        max: c.max,
        segs: Vec::new(),
        lead: c.lead.as_ref().map(text_of),
        under: c.show_if.as_ref().map(|w| w.key.clone()),
        same: None,
        reset: false,
    };
    if c.kind == form::Kind::DaySegments {
        let win = |w: &str| window_label(w);
        let first = c.windows.first().map(|w| win(w)).unwrap_or_default();
        return c
            .windows
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let (segs, from) = form::day_of(c, settings, row, w);
                let same = c.follow && i > 0;
                RotCell {
                    window: Some(w.clone()),
                    label: copy_text("rot.cell.win", &[("label", &label), ("win", &win(w))]).into(),
                    from,
                    segs: segs.into_iter().map(day_seg).collect(),
                    same: same.then(|| copy_text("rot.cell.same", &[("win", &first)])),
                    reset: from == form::RotFrom::Own && !same,
                    ..base.clone()
                }
            })
            .collect();
    }
    let (v, from) = form::value_of(c, settings, row);
    let num = matches!(c.kind, form::Kind::Percent | form::Kind::Minutes).then(|| {
        v.as_f64()
            .or_else(|| c.default.as_f64())
            .or(c.min)
            .unwrap_or(0.0)
    });
    vec![RotCell {
        v,
        num,
        from,
        reset: from == form::RotFrom::Own,
        ..base
    }]
}

/// 一格写成一句（只看的规则摘要）：名字 · 此刻的值（选项名 · 可空的说法 · 24 小时条每段那一句）。
fn rule_of(c: &RotCell) -> String {
    let sep = copy_text("kit.text.sep", &[]);
    let v = match c.kind {
        form::Kind::Toggle if c.v == Value::Bool(true) => copy_text("beProfile.val.on", &[]),
        form::Kind::Toggle => copy_text("beAsk.auto.off", &[]),
        form::Kind::Choice => c
            .choices
            .iter()
            .find(|x| Value::String(x.v.clone()) == c.v)
            .map(|x| x.label.clone())
            .unwrap_or_default(),
        form::Kind::DaySegments if c.from == form::RotFrom::Same => {
            c.same.clone().unwrap_or_default()
        }
        form::Kind::DaySegments => c
            .segs
            .iter()
            .map(|g| g.tip.0.clone())
            .collect::<Vec<_>>()
            .join(&sep),
        form::Kind::Percent | form::Kind::Minutes => match (&c.v, &c.nullable) {
            (Value::Null, Some(n)) => n.clone(),
            _ if c.kind == form::Kind::Percent => {
                copy_text("rot.day.v", &[("v", &num_text(c.num.unwrap_or(0.0)))])
            }
            // 分钟数是时长：照时长那一处写（`N 分钟` · `N 小时 M 分`），不在这里拼单位。
            _ => {
                copy_core::format_duration((c.num.unwrap_or(0.0).max(0.0) * 60_000.0).round() as u64)
            }
        },
    };
    format!("{}{sep}{v}", c.label.0)
}

/// 设置那几块：总体（`scope: all`）· 号列表每一行（字 ＋ `scope: each` 那几格 ＋ 写成的句子）。
/// `listed` 一项一行：它在号列表里的行号（格照这一行画）· 那个号的事实（后端的行）· 这台账号库里有没有这个号（没有 ⇒ 头一句照实说）。
fn board_of(form: &[form::Cell], settings: &Value, listed: &[(usize, &Fact, bool)]) -> RotBoard {
    let of = |scope: form::Scope, row: Option<usize>| -> Vec<RotCell> {
        form.iter()
            .filter(|c| c.scope == scope && form::shown(form, c, settings, row))
            .flat_map(|c| cells_of(c, settings, row))
            .collect()
    };
    // 号名旁的记号：那一行每个几选一此刻取的那一项带的记号。
    let marks = |row: usize| -> Vec<RotMark> {
        form.iter()
            .filter(|c| c.scope == form::Scope::Each && c.kind == form::Kind::Choice)
            .filter_map(|c| {
                let v = form::value_of(c, settings, Some(row)).0;
                let o = c.choices.iter().find(|o| v == o.v.as_str())?;
                let m = o.mark.as_ref()?;
                Some(RotMark {
                    glyph: m.glyph.clone(),
                    dashed: m.dashed,
                    tip: copy_text(
                        "rot.mark.tip",
                        &[("label", &text_of(&c.label)), ("v", &text_of(&o.label))],
                    ),
                })
            })
            .collect()
    };
    let sep = copy_text("kit.text.sep", &[]);
    // 每一窗一截（照窗长从短到长）：`say` ＝ 那一截怎么写（窗名 · 用了几成）。
    let each = |f: &Fact, say: &dyn Fn(&str, &str) -> String| {
        f.windows
            .iter()
            .map(|w: &WinFact| say(&window_label(&w.key), &format!("{}", w.used.round())))
            .collect::<Vec<_>>()
            .join(&sep)
    };
    RotBoard {
        all: of(form::Scope::All, None),
        rows: listed
            .iter()
            .map(|&(i, f, here)| {
                let mut line = each(f, &|win, pct| {
                    copy_text("rot.acct.win", &[("win", win), ("pct", pct)])
                });
                // 最短那一窗几点重置。
                if let Some(at) = f.windows.first().and_then(|w| w.resets_text.as_ref()) {
                    if !line.is_empty() {
                        line.push_str(&sep);
                    }
                    line.push_str(&copy_text("acct.reset.at", &[("at", at)]));
                }
                let hover = each(f, &|win, pct| {
                    copy_text("rot.card.winHover", &[("win", win), ("pct", pct)])
                });
                let (line, hover) = if here {
                    (line, hover)
                } else {
                    let missing = copy_text("rot.acct.missing", &[]);
                    (missing.clone(), missing)
                };
                let cells = of(form::Scope::Each, Some(i));
                RotRow {
                    account: f.account.clone(),
                    row: i,
                    line,
                    hover,
                    rules: cells.iter().map(rule_of).collect(),
                    cells,
                    marks: marks(i),
                    missing: !here,
                }
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/accounts/rotation/rotation_view_face_tests.rs"]
pub(crate) mod tests;

/// 格目录的样本（登记处那一行 `products` 指着它）：照线上形写一份每格都填 · 每个列表不空 · 带数据的每一种变体各一项的 JSON，
/// 经 [`crate::faces::cells_catalog::from_wire`] 解成回包类型再走查（解不成 ⇒ 那一份样本报洞，格目录判据红）。
/// `rotation-view` 的成品。
pub fn specimens() -> Vec<crate::faces::cells_catalog::Specimen> {
    let cell = serde_json::json!({
        "key": "k", "kind": "percent", "window": "five_hour", "label": "l", "help": "h", "v": {},
        "num": 1.5, "from": "own", "nullable": "n", "choices": [{"v": "v", "label": "l"}],
        "min": 0.0, "max": 1.0,
        "segs": [{"from": 0, "to": 60, "fromText": "00:00", "toText": "01:00", "v": 0.5, "text": "t", "tip": "t"}],
        "lead": "l", "under": "u", "same": "s", "reset": true
    });
    let win = serde_json::json!({"key": "five_hour", "span": 18000, "open": true, "used": 0.5, "resets": 9, "rate": 0.1, "tokensPerPct": 7});
    let plate = serde_json::json!({"color": 1, "label": "W", "text": "work"});
    let mate = serde_json::json!({"sid": "s", "title": "t", "account": "a"});
    let log = |cause: serde_json::Value| {
        serde_json::json!({
            "at": 1, "from": "a", "to": "b", "cause": cause, "why": "w",
            "saw": {"accounts": [{"id": "a", "windows": [{
                "key": "five_hour", "span": 18000, "open": true, "used": 0.5, "resets": 9, "rate": 0.1,
                "tokensPerPct": 7, "away": 0.2
            }]}], "pace": 1.0, "spread": 0.1, "context": 3},
            "because": "b", "moved": "a → b"
        })
    };
    let note = |hint: serde_json::Value, does: serde_json::Value| {
        serde_json::json!({"hint": hint, "tone": "warn", "text": "t", "detail": "d",
               "acts": [{"does": does, "label": "l", "tip": "t"}]})
    };
    vec![crate::faces::cells_catalog::from_wire::<
        cmd_wire::accounts::rotation::RotationViewReply,
    >(serde_json::json!({
        "now": 1, "nowText": "00:00", "title": "t",
        "strategy": {"id": "s", "description": "d", "summary": "s", "rev": "r",
            "error": {"line": 1, "msg": "m"}, "remove": {"enabled": false, "why": "w", "who": "o"},
            "plan": true, "tzUnknown": true, "hand": true},
        "board": {"all": [cell.clone()], "rows": [{"account": "a", "row": 0, "line": "l", "hover": "h",
            "cells": [cell], "rules": ["r"], "marks": [{"glyph": "g", "dashed": true, "tip": "t"}], "missing": true}]},
        "start": "a", "current": "a",
        "lineup": [{"account": "a", "state": "s", "why": "w", "movable": true, "stay": "s", "group": "use"}],
        "manual": true, "off": ["b"],
        "accounts": [{"account": "a", "kind": "sub", "windows": [win], "login": "ok",
            "blocked": {"why": "refused", "until": 9, "text": "t"},
            "plate": plate.clone(), "meters": [{"key": "five_hour", "label": "l", "used": 0.5, "full": true}]}],
        "listed": 1,
        "decision": {"pick": "a", "holdUntil": 9, "order": ["a"], "why": [{"account": "a", "why": "w"}],
            "fromTemp": true, "skipped": ["b"], "temp": ["a"], "nextNode": 9, "strategyError": "e"},
        "timeline": {"switches": [{"at": 1, "atText": "00:00", "account": "a"}],
            "uses": [{"from": 0, "to": 1, "account": "a", "fromTemp": true, "skipped": ["b"], "text": "t"}],
            "lanes": [{"account": "a", "segs": [{"from": 0, "to": 1, "sendable": true, "reset": true, "text": "t"}]}],
            "truncated": true, "ticks": [{"at": 0, "text": "00:00"}]},
        "log": [
            log(serde_json::json!({"k": "order"})), log(serde_json::json!({"k": "unusable"})), log(serde_json::json!({"k": "temp"})),
            log(serde_json::json!({"k": "useNow"})), log(serde_json::json!({"k": "hold", "until": 9})), log(serde_json::json!({"k": "error"}))
        ],
        "logPage": {"total": 9, "exact": true, "next": 3},
        "hints": [
            note(serde_json::json!({"k": "hold", "account": "a"}), serde_json::json!({"k": "code", "path": "/s/a.rhai"})),
            note(serde_json::json!({"k": "strategyError", "error": {"line": 1, "msg": "m"}}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "tzUnknown", "zone": "UTC"}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "oldScripts", "n": 1, "files": [{"name": "a.rhai", "path": "/s/a.rhai"}]}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "newer"}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "older", "n": 2}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "wordsBad"}), serde_json::json!({"k": "rewrite"})),
            note(serde_json::json!({"k": "bookUnreadable", "text": "t"}), serde_json::json!({"k": "rewrite"}))
        ],
        "can": {"reorder": true, "off": true},
        "foot": "f",
        "seat": {"account": "a", "why": "w", "mates": [mate.clone()], "hold": "h"},
        "join": {"value": "machine", "choices": [
            {"value": "machine", "label": "l", "shown": "s", "enabled": true, "why": "w", "head": "h"},
            {"value": {"own": "o"}, "label": "l", "shown": "s", "enabled": true, "why": "w", "head": "h"}
        ]},
        "pool": [{"account": "a", "plate": plate, "sessions": [mate], "fullAt": "f", "resetsAt": "r"}]
    }))]
}
