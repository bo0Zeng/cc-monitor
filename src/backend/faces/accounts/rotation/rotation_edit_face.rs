//! 帧面：轮换配置的写（typed，配置编辑层）。改设置交一个意图（设一格 · 刷一段 · 拖号牌 · 加号 · 移出），后端照声明改完、校验形状（不认格的意思）、
//! 当场存成那份策略的新版（只重写头、代码一个字不动）；这台载入哪份（副本进 `rotation.json` 顶层 `plan`）· 会话进哪个池子。另住 `session-open` 起之前那一笔。

use crate::faces::accounts::rotation::rotation_face::Ctx;
use crate::faces::accounts::rotation::rotation_view_face::{checked, RotRefused};
use crate::wire::typed::Command;
use backend_accounts::rotation;
use backend_accounts::rotation::setup::uses;
use backend_accounts::rotation::setup::{self, form, script, shelf};
pub(crate) use cmd_wire::accounts::rotation::{
    RotBadStrategy, RotDone, RotInUse, RotStale, RotStrategyId, RotStrategyRev, RotationJoinReq,
    RotationPlanReq, RotationSettingsReq, RotationStrategyAddReq, RotationStrategyCopyReq,
    RotationStrategyDeleteReq, RotationStrategyRenameReq, RotationStrategyRewriteReq,
    RotationStrategyTzReq,
};
use copy_core::copy_text;
#[cfg(test)]
pub(crate) use form::RotEdit;
use std::sync::Arc;

fn gone(id: &str) -> String {
    copy_text("beRotation.strategy.gone", &[("name", id)])
}

fn no_session() -> String {
    copy_text("beRotation.session.gone", &[])
}

fn refused_said() -> String {
    copy_text("beRotation.edit.refused", &[])
}

fn note(e: crate::common::said::Said) -> String {
    crate::common::said::IntoNote::into_note(e)
}

/// 那一份（要读得懂）。
fn find(ctx: &Ctx, id: &str) -> Option<Arc<shelf::Shelved>> {
    shelf::find(&shelf::all(ctx.setup.dir().as_deref()), id).filter(|s| s.file.is_ok())
}

fn head_of(s: &shelf::Shelved) -> Option<&script::Head> {
    s.file.as_ref().ok().map(|f| &f.head)
}

/// 名字（＝ 文件名 ＝ id ＝ 标题，§2.1）的写法过不了 ⇒ 那一句话。
fn name_ok(name: &str) -> Result<String, String> {
    let n = name.trim();
    if shelf::id_ok(n) {
        Ok(n.to_string())
    } else {
        Err(copy_text("beRotation.edit.noName", &[]))
    }
}

/// 一份新文件的名字：照写法，策略目录里不撞（不分大小写，有的盘不分）。
fn fresh_name(ctx: &Ctx, name: &str) -> Result<String, String> {
    let n = name_ok(name)?;
    let all = shelf::all(ctx.setup.dir().as_deref());
    if all.iter().any(|s| s.id.to_lowercase() == n.to_lowercase()) {
        return Err(copy_text("beRotation.edit.nameTaken", &[]));
    }
    Ok(n)
}

// ── rotation-settings ─────────────────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-settings` 自己的码。
    pub enum RotationSettingsErr {
        NoStrategy = "no_strategy",
        Refused = "refused" => RotRefused,
        Stale = "stale" => RotStale,
        IoFailed = "io_failed",
    }
}

/// `rotation-settings`：照意图改那份策略的设置、当场存成新版（只重写头，说明与代码一个字不动）。在用旧版的会话不跟，各自「载入新版」。
pub struct RotationSettings;

impl Command for RotationSettings {
    crate::wire::typed::by_call!(RotationSettingsReq);
    type Err = RotationSettingsErr;
}

impl crate::wire::typed::Handle for RotationSettings {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationSettingsReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyRev, RotationSettingsErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            settings_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn settings_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationSettingsReq,
) -> Result<RotStrategyRev, RotationSettingsErr> {
    let id = &req.strategy;
    let sh = find(ctx, id).ok_or_else(|| RotationSettingsErr::NoStrategy(gone(id).into()))?;
    let Some(head) = head_of(&sh) else {
        return Err(RotationSettingsErr::NoStrategy(gone(id).into()));
    };
    let roster = ctx.hop.roster();
    let here = |a: &str| roster.iter().any(|x| x == a);
    let settings = form::apply(&head.form, &head.settings, &req.edit, &here)
        .map_err(|e| RotationSettingsErr::BadArgs(crate::common::contract::malformed_said(&e)))?;
    checked(sh.file.as_ref().ok(), &settings)
        .map_err(|r| RotationSettingsErr::Refused(refused_said().into(), r))?;
    if req.if_rev != sh.rev {
        return Err(RotationSettingsErr::Stale(
            copy_text("beRotation.edit.stale", &[]).into(),
            RotStale {
                rev: sh.rev.clone(),
            },
        ));
    }
    if settings == head.settings {
        return Ok(RotStrategyRev {
            rev: sh.rev.clone(),
        });
    }
    let mut h = head.clone();
    h.settings = settings;
    let text = script::with_head(&sh.source, &h)
        .map_err(|f| RotationSettingsErr::IoFailed(f.msg.into()))?;
    shelf::write_file(own, id, &text).map_err(|e| RotationSettingsErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyRev {
        rev: shelf::rev_of(&text),
    })
}

// ── rotation-plan ─────────────────────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-plan` 自己的码。
    pub enum RotationPlanErr {
        /// 策略目录里没有那一份 · 读不懂（载入不了）。
        NoStrategy = "no_strategy",
        IoFailed = "io_failed",
    }
}

/// `rotation-plan`：这台载入哪一份此刻的版本（`null` ⇒ 不轮换；同一份再设 ＝ 载入新版）。换了一份清池子的 memo。
pub struct RotationPlan;

impl Command for RotationPlan {
    crate::wire::typed::by_call!(RotationPlanReq);
    type Err = RotationPlanErr;
}

impl crate::wire::typed::Handle for RotationPlan {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationPlanReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotDone, RotationPlanErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            plan_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn plan_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationPlanReq,
) -> Result<RotDone, RotationPlanErr> {
    if let Some(id) = &req.strategy {
        find(ctx, id)
            .and_then(|s| setup::copy_of(&s))
            .ok_or_else(|| RotationPlanErr::NoStrategy(gone(id).into()))?;
    }
    ctx.setup
        .adopt(own, req.strategy.as_deref())
        .map_err(|e| RotationPlanErr::IoFailed(note(e).into()))?;
    Ok(RotDone {})
}

// ── rotation-join ─────────────────────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-join` 自己的码。
    pub enum RotationJoinErr {
        NoSession = "no_session",
        /// 自己一份的那一份没了 · 读不懂。
        NoStrategy = "no_strategy",
        IoFailed = "io_failed",
    }
}

/// `rotation-join`：这条会话进哪个池子（只改它那一条的 `pool`：不轮换 · 本机池 · 自己一份，自己一份载入那份此刻的版本）；
/// 池子下一判照新的成员判。
pub struct RotationJoin;

impl Command for RotationJoin {
    crate::wire::typed::by_call!(RotationJoinReq);
    type Err = RotationJoinErr;
}

impl crate::wire::typed::Handle for RotationJoin {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationJoinReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotDone, RotationJoinErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            join_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn join_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationJoinReq,
) -> Result<RotDone, RotationJoinErr> {
    let found = ctx
        .setup
        .join(own, &req.sid, req.pool.as_ref())
        .map_err(|e| match e {
            uses::JoinFail::NoStrategy(s) => RotationJoinErr::NoStrategy(note(s).into()),
            uses::JoinFail::Io(s) => RotationJoinErr::IoFailed(note(s).into()),
        })?;
    if !found {
        return Err(RotationJoinErr::NoSession(no_session().into()));
    }
    Ok(RotDone {})
}

// ── 策略文件：加 · 复制 · 改名 · 删 ─────────────────────────────────────────────────────────

crate::wire::typed::codes! {
    /// `rotation-strategy-add` 自己的码。
    pub enum RotationStrategyAddErr {
        /// 那份原文读不懂（头的形状 · 编不过 · 没有 `decide` · 设置不合声明）。
        BadStrategy = "bad_strategy" => RotBadStrategy,
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-add`：新建 · 从文件添加。
pub struct RotationStrategyAdd;

impl Command for RotationStrategyAdd {
    crate::wire::typed::by_call!(RotationStrategyAddReq);
    type Err = RotationStrategyAddErr;
}

impl crate::wire::typed::Handle for RotationStrategyAdd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyAddReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyId, RotationStrategyAddErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            add_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn add_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyAddReq,
) -> Result<RotStrategyId, RotationStrategyAddErr> {
    let bad = |f: backend_accounts::rotation::strategy::Fail| {
        RotationStrategyAddErr::BadStrategy(
            crate::common::contract::malformed_said(&f.msg),
            RotBadStrategy { line: f.line },
        )
    };
    let source = match &req.source {
        Some(s) => s.clone(),
        None => setup::editor::fresh(
            &ctx.hop.roster_auto(&ctx.rows),
            crate::common::time::Tz::here().viewer_zone(),
        ),
    };
    script::parse(&source).map_err(bad)?;
    let id = fresh_name(ctx, &req.name).map_err(|e| RotationStrategyAddErr::BadArgs(e.into()))?;
    shelf::write_file(own, &id, &source)
        .map_err(|e| RotationStrategyAddErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyId { id })
}

crate::wire::typed::codes! {
    /// `rotation-strategy-copy` 自己的码。
    pub enum RotationStrategyCopyErr {
        NoStrategy = "no_strategy",
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-copy`：复制一份（只换名字）。
pub struct RotationStrategyCopy;

impl Command for RotationStrategyCopy {
    crate::wire::typed::by_call!(RotationStrategyCopyReq);
    type Err = RotationStrategyCopyErr;
}

impl crate::wire::typed::Handle for RotationStrategyCopy {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyCopyReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyId, RotationStrategyCopyErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            copy_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn copy_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyCopyReq,
) -> Result<RotStrategyId, RotationStrategyCopyErr> {
    let sh = find(ctx, &req.id)
        .ok_or_else(|| RotationStrategyCopyErr::NoStrategy(gone(&req.id).into()))?;
    let id = fresh_name(ctx, &req.name).map_err(|e| RotationStrategyCopyErr::BadArgs(e.into()))?;
    shelf::write_file(own, &id, &sh.source)
        .map_err(|e| RotationStrategyCopyErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyId { id })
}

crate::wire::typed::codes! {
    /// `rotation-strategy-rename` 自己的码。
    pub enum RotationStrategyRenameErr {
        NoStrategy = "no_strategy",
        Stale = "stale" => RotStale,
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-rename`：改名 ＝ 换文件名（内容一个字不动）；「本机用」指着它就一起改过去。
pub struct RotationStrategyRename;

impl Command for RotationStrategyRename {
    crate::wire::typed::by_call!(RotationStrategyRenameReq);
    type Err = RotationStrategyRenameErr;
}

impl crate::wire::typed::Handle for RotationStrategyRename {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyRenameReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyId, RotationStrategyRenameErr>>
           + Send
           + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            rename_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn rename_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyRenameReq,
) -> Result<RotStrategyId, RotationStrategyRenameErr> {
    let sh = find(ctx, &req.id)
        .ok_or_else(|| RotationStrategyRenameErr::NoStrategy(gone(&req.id).into()))?;
    if req.if_rev != sh.rev {
        return Err(RotationStrategyRenameErr::Stale(
            copy_text("beRotation.edit.stale", &[]).into(),
            RotStale {
                rev: sh.rev.clone(),
            },
        ));
    }
    if name_ok(&req.name).map_err(|e| RotationStrategyRenameErr::BadArgs(e.into()))? == req.id {
        return Ok(RotStrategyId { id: req.id.clone() });
    }
    let id =
        fresh_name(ctx, &req.name).map_err(|e| RotationStrategyRenameErr::BadArgs(e.into()))?;
    shelf::write_file(own, &id, &sh.source)
        .map_err(|e| RotationStrategyRenameErr::IoFailed(note(e).into()))?;
    let (from, to) = (req.id.clone(), id.clone());
    rotation::face_change(&ctx.hop.store, own, |b| {
        if let Some(c) = b.plan.as_mut().map(std::sync::Arc::make_mut) {
            if c.id == from {
                c.id = to.clone();
            }
        }
        // 单人池载入的那一份跟着改名（副本的内容与版本不动）。
        for s in b.sessions.values_mut() {
            if let Some(rotation::rules::book::Join::Own(o)) = &mut s.pool {
                if o.copy.id == from {
                    o.copy.id = to.clone();
                }
            }
        }
    })
    .map_err(|e| RotationStrategyRenameErr::IoFailed(note(e).into()))?;
    shelf::remove_file(own, &req.id)
        .map_err(|e| RotationStrategyRenameErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyId { id })
}

crate::wire::typed::codes! {
    /// `rotation-strategy-tz` 自己的码。
    pub enum RotationStrategyTzErr {
        NoStrategy = "no_strategy",
        Stale = "stale" => RotStale,
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-tz`：只把设置块里的 `tz` 换掉（「时区不明」那一条也清掉），说明与代码一字不动。
pub struct RotationStrategyTz;

impl Command for RotationStrategyTz {
    crate::wire::typed::by_call!(RotationStrategyTzReq);
    type Err = RotationStrategyTzErr;
}

impl crate::wire::typed::Handle for RotationStrategyTz {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyTzReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyRev, RotationStrategyTzErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            tz_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn tz_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyTzReq,
) -> Result<RotStrategyRev, RotationStrategyTzErr> {
    let sh = find(ctx, &req.id)
        .ok_or_else(|| RotationStrategyTzErr::NoStrategy(gone(&req.id).into()))?;
    let Some(head) = head_of(&sh) else {
        return Err(RotationStrategyTzErr::NoStrategy(gone(&req.id).into()));
    };
    if crate::common::time::Tz::iana(&req.tz).is_none() {
        return Err(RotationStrategyTzErr::BadArgs(
            copy_text("beRotation.edit.badTz", &[("tz", &req.tz)]).into(),
        ));
    }
    if req.if_rev != sh.rev {
        return Err(RotationStrategyTzErr::Stale(
            copy_text("beRotation.edit.stale", &[]).into(),
            RotStale {
                rev: sh.rev.clone(),
            },
        ));
    }
    let mut h = head.clone();
    h.tz = Some(req.tz.clone());
    h.tz_unknown = false;
    let text = script::with_head(&sh.source, &h)
        .map_err(|f| RotationStrategyTzErr::IoFailed(f.msg.into()))?;
    shelf::write_file(own, &req.id, &text)
        .map_err(|e| RotationStrategyTzErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyRev {
        rev: shelf::rev_of(&text),
    })
}

crate::wire::typed::codes! {
    /// `rotation-strategy-rewrite` 自己的码。
    pub enum RotationStrategyRewriteErr {
        NoStrategy = "no_strategy",
        Stale = "stale" => RotStale,
        /// 头读不懂 · 留下的设置对不上编辑器此刻的声明：照编辑器重写不了，要手改。
        Unfit = "unfit",
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-rewrite`：照编辑器此刻那一份换掉说明与代码，头里的设置值 · 时区原样留（旧的 ctx 写法那几份照它换成此刻的写法）。
/// 代码读不懂的那一份也认（只读它的头）。
pub struct RotationStrategyRewrite;

impl Command for RotationStrategyRewrite {
    crate::wire::typed::by_call!(RotationStrategyRewriteReq);
    type Err = RotationStrategyRewriteErr;
}

impl crate::wire::typed::Handle for RotationStrategyRewrite {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyRewriteReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotStrategyRev, RotationStrategyRewriteErr>>
           + Send
           + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            rewrite_with(&Ctx::here(), own, &req)
        }
    }
}

pub(crate) fn rewrite_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyRewriteReq,
) -> Result<RotStrategyRev, RotationStrategyRewriteErr> {
    let sh = shelf::find(&shelf::all(ctx.setup.dir().as_deref()), &req.id)
        .ok_or_else(|| RotationStrategyRewriteErr::NoStrategy(gone(&req.id).into()))?;
    if req.if_rev != sh.rev {
        return Err(RotationStrategyRewriteErr::Stale(
            copy_text("beRotation.edit.stale", &[]).into(),
            RotStale {
                rev: sh.rev.clone(),
            },
        ));
    }
    let text = setup::editor::rewrite(&sh.source).map_err(|u| {
        RotationStrategyRewriteErr::Unfit(
            match u {
                setup::editor::Unfit::Head(_) => copy_text("beRotation.edit.rewriteUnfit", &[]),
                setup::editor::Unfit::Cell { bad, settings } => unfit_said(&bad, &settings),
            }
            .into(),
        )
    })?;
    shelf::write_file(own, &req.id, &text)
        .map_err(|e| RotationStrategyRewriteErr::IoFailed(note(e).into()))?;
    Ok(RotStrategyRev {
        rev: shelf::rev_of(&text),
    })
}

/// 照编辑器重写拒的那一句：哪一格（号那一行的写号名与格名 · 号那一行本身 · 号列表 · 总体那一格 · 整个设置）＋ 为什么。
/// 格名：编辑器声明里有这一格 ⇒ 它的标签，没有 ⇒ 键名。
pub(crate) fn unfit_said(bad: &form::Bad, settings: &serde_json::Value) -> String {
    let cell = |k: &str| {
        setup::editor::label_of(k).map_or_else(
            || k.to_string(),
            |t| match t {
                script::Text::One(s) => s.clone(),
                script::Text::Langs { zh, .. } => zh.clone(),
            },
        )
    };
    let at = match (bad.row(), bad.key()) {
        (Some(_), Some(k)) => {
            let who = bad
                .row_id(settings)
                .map_or_else(|| copy_text("beRotation.unfit.start", &[]), str::to_string);
            copy_text("beRotation.unfit.in", &[("name", &who), ("cell", &cell(k))])
        }
        (Some(i), None) => copy_text("beRotation.unfit.row", &[("n", &(i + 1).to_string())]),
        (None, Some(k)) => copy_text("beRotation.unfit.top", &[("cell", &cell(k))]),
        (None, None) if bad.cell.is_empty() => copy_text("beRotation.unfit.all", &[]),
        (None, None) => copy_text("beRotation.unfit.list", &[]),
    };
    copy_text(
        "beRotation.unfit.at",
        &[("at", &at), ("why", &unfit_why(bad.code))],
    )
}

/// 一格为什么对不上（照 [`form::Bad::code`]）。
fn unfit_why(code: &str) -> String {
    match code {
        "unknown" => copy_text("beRotation.unfitWhy.unknown", &[]),
        "range" => copy_text("beRotation.unfitWhy.range", &[]),
        "of" => copy_text("beRotation.unfitWhy.of", &[]),
        "dup" => copy_text("beRotation.unfitWhy.dup", &[]),
        "account" => copy_text("beRotation.unfitWhy.account", &[]),
        "overlap" => copy_text("beRotation.unfitWhy.overlap", &[]),
        _ => copy_text("beRotation.why.type", &[]),
    }
}

crate::wire::typed::codes! {
    /// `rotation-strategy-delete` 自己的码。
    pub enum RotationStrategyDeleteErr {
        NoStrategy = "no_strategy",
        /// 有活会话在用 · 是本机用的那份。
        InUse = "in_use" => RotInUse,
        IoFailed = "io_failed",
    }
}

/// `rotation-strategy-delete`：删一份（读不懂的也能删）。
pub struct RotationStrategyDelete;

impl Command for RotationStrategyDelete {
    crate::wire::typed::by_call!(RotationStrategyDeleteReq);
    type Err = RotationStrategyDeleteErr;
}

impl crate::wire::typed::Handle for RotationStrategyDelete {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: RotationStrategyDeleteReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<RotDone, RotationStrategyDeleteErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (_files, own) = (needs.0, &needs.1);

            let ctx = Ctx::here();
            let live = (ctx.hop.live)();
            delete_with(&ctx, own, &req, &|sid| live.contains(sid))
        }
    }
}

pub(crate) fn delete_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    req: &RotationStrategyDeleteReq,
    live: &dyn Fn(&str) -> bool,
) -> Result<RotDone, RotationStrategyDeleteErr> {
    let all = shelf::all(ctx.setup.dir().as_deref());
    shelf::find(&all, &req.id)
        .ok_or_else(|| RotationStrategyDeleteErr::NoStrategy(gone(&req.id).into()))?;
    // 能不能删与列表 · 视图里那一项同一处判（`remove_of`），拒的那一句也是它写的。
    let sids = crate::faces::accounts::rotation::rotation_view_face::users(
        &ctx.hop.store.shared(),
        &req.id,
        live,
    );
    let remove = crate::faces::accounts::rotation::rotation_view_face::remove_of(
        &sids,
        ctx.setup.plan_id() == req.id,
    );
    if let Some(why) = remove.why {
        return Err(RotationStrategyDeleteErr::InUse(
            why.into(),
            RotInUse { sids },
        ));
    }
    shelf::remove_file(own, &req.id)
        .map_err(|e| RotationStrategyDeleteErr::IoFailed(note(e).into()))?;
    Ok(RotDone {})
}

// ── session-open 起之前那一笔 ──────────────────────────────────────────────────────────────

/// `session-open` 带 `noRotation`：起之前在这台的账本里给那个定好的 sid 记一条「不轮换」（会话一报到就不进池子）。
/// `kind` ＝ 线上的那一家（记成它的路由名；认不出 ⇒ `bad_args`）。
pub(crate) fn preset_with(
    ctx: &Ctx,
    own: &crate::platform::Own,
    sid: &str,
    kind: &str,
    now: u64,
) -> Result<(), crate::common::said::Said> {
    if ctx.hop.store.path().is_none() {
        return Err(crate::common::said::Said::new(
            "io_failed",
            copy_text("beRotation.read.noHome", &[]),
        ));
    }
    let route = crate::agents::pick_route(Some(&crate::agents::AgentKind::new(kind)))
        .map_err(|say| crate::common::said::Said::new("bad_args", say))?;
    uses::preset(&ctx.setup, own, sid, route, false, now)
        .map_err(|e| crate::common::said::Said::new("io_failed", note(e)))
}

/// 起不成：撤掉 [`preset_with`] 记的那一条（只撤还没换过号的；写不成只出声）。
pub(crate) fn forget_preset_with(ctx: &Ctx, own: &crate::platform::Own, sid: &str) {
    uses::forget_preset(&ctx.setup, own, sid);
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/accounts/rotation/rotation_edit_face_tests.rs"]
mod tests;
