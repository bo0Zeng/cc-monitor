//! 计划审面退回那一半（`plan-return`）的帧面宿主：拼「人 · {编号} {标题}：{原话}」（对象是一格，或顶块 `project`：标题是片名），先判目标 ——
//! 认不出 ⇒ 只给这一行去复制；已结束 ⇒ 只给复制，人点了恢复（`resume`）⇒ 照投；能投就投进那条会话的输入队（`session-queue-put`
//! 那一半，同一个写口：在等人 · 一轮在跑都由投递等，已结束的由投递恢复它、这一行当第一句），
//! 排进去了 ⇒ 记一条「已退回」（[`backend_plan::review`] 的退回写口只从本文件进），
//! 之后 `plan-read` 里那一格带落没落地（[`backend_plan::needs::landing`]）。

use crate::common::said::Said;
use crate::faces::sessions::public::SessionQueuePutErr as PutErr;
use crate::wire::typed::{self, Codes as _, Command, Cx, Handle};
use backend_plan::needs::{self, Returned};
use cmd_wire::plan::{PlanRead, PlanReturnReply, PlanWho};
use cmd_wire::sessions::record::queue::{QueuePut, QueuePutOutcome, SessionQueuePutReq};
use copy_core::copy_text;

type Answer = Result<PlanReturnReply, Said>;

fn bad(what: &str) -> Said {
    crate::common::said::Said::new("bad_args", crate::common::contract::malformed_said(what))
}

/// 投进那条会话的输入队（生产 ＝ `session-queue-put` 在这台的那一半）。
pub(crate) type Put<'a> = &'a dyn Fn(&SessionQueuePutReq) -> Result<QueuePut, Said>;
/// 记一次退回（生产 ＝ [`backend_plan::review`] 的写口）。
pub(crate) type Record<'a> = &'a dyn Fn(&str, &str, &str, Returned) -> Result<(), Said>;

/// 发自哪一端：没自报 ⇒ 这一个。
const END: &str = "plan";

fn reply(
    line: &str,
    to: &PlanWho,
    result: &str,
    why: Option<&str>,
    said: Option<String>,
) -> PlanReturnReply {
    PlanReturnReply {
        line: line.to_string(),
        to: Some(to.clone()),
        result: result.to_string(),
        why: why.map(str::to_string),
        said,
    }
}

/// `key` 的值域：1–64 位 `[A-Za-z0-9_-]`（拼进输入队那一条的 id）。
fn key_ok(k: &str) -> bool {
    (1..=64).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `key` 不合值域 ⇒ `bad_args`，一条不投（进结局簿之前先判：簿的编号值域比它宽）。
fn checked_key(req: &PlanReturnReq) -> Result<(), Said> {
    if key_ok(&req.key) {
        return Ok(());
    }
    Err(bad("`key` must be 1..=64 of [A-Za-z0-9_-]"))
}

/// `plan-return` 的本体：`doc` 是此刻现读、标过的那一份；`now` 是这一刻（毫秒，记退回的时刻；不进投进队那一条的 id）。
pub(crate) fn return_with(
    req: &PlanReturnReq,
    doc: &PlanRead,
    put: Put,
    record: Record,
    now: u64,
) -> Answer {
    let (ws, slice, id) = (req.workspace.as_str(), req.slice.as_str(), req.id.as_str());
    let text = req.text.as_str();
    if text.trim().is_empty() {
        return Err(bad("`text` is empty"));
    }
    checked_key(req)?;
    let role = match req.to.as_deref() {
        None => "owner",
        Some(s) if s == "owner" || s == "signer" => s,
        Some(_) => return Err(bad("`to` must be `owner` or `signer`")),
    };
    let no_cell = || {
        crate::common::said::Said::new("no_such_cell", copy_text("bePlan.review.noSuchCell", &[]))
    };
    let sl = doc
        .slices
        .iter()
        .find(|s| s.name == slice)
        .ok_or_else(no_cell)?;
    // 一格，或顶块 `project`（[`needs::target`]）。
    let cell = needs::target(sl, id).ok_or_else(no_cell)?;
    let line = needs::line(id, cell.title.as_deref().unwrap_or_default(), text);
    let Some(to) = cell.who(role) else {
        return Err(crate::common::said::Said::new(
            "no_target",
            copy_text("bePlan.review.noTarget", &[("role", role)]),
        ));
    };
    let Some(sid) = to.sid.as_deref() else {
        return Ok(reply(
            &line,
            to,
            "copy",
            Some("unknown"),
            Some(copy_text("bePlan.return.unknown", &[])),
        ));
    };
    if needs::live_of(to).is_none() && req.resume != Some(true) {
        return Ok(reply(
            &line,
            to,
            "copy",
            Some("ended"),
            Some(copy_text("sessionState.planReturn.ended", &[])),
        ));
    }
    let put_got = match put(&SessionQueuePutReq {
        machine: cmd_wire::Machine::local(),
        sid: sid.parse().map_err(|_| bad("`sid` is not a session id"))?,
        id: format!("{END}-{}", req.key),
        end: req.client.clone().unwrap_or_else(|| END.to_string()),
        text: line.clone(),
        attachments: Vec::new(),
        rewind: None,
    }) {
        Ok(put) => put,
        // 输入队的码照 `session-queue-put` 的码表认：说 `plan-{key}` 用过、内容不同 ⇒ 同 `key` 的头一趟已投进
        // （之后格的标题改了，拼出的那一行不同）⇒ 当已见过；别的码原样往上交。
        Err(e) => {
            let Some(code) = e.code.clone() else {
                return Err(e);
            };
            match PutErr::of_code(&code, e) {
                Ok(PutErr::IdReused(_)) => QueuePut {
                    outcome: QueuePutOutcome::Seen,
                    seq: None,
                    said: crate::wire::outcome::replayed(),
                },
                Ok(other) => return Err(other.into_said()),
                Err(e) => return Err(e),
            }
        }
    };
    // 同 `key` 再交：输入队认出同一条 ⇒ 不再投，照实带回那一条此刻的样子（带键的重放）。前一趟投进了、记退回那一下没成
    // （io · 进程在两步之间没了）⇒ 那一格此刻没有记给这条会话的退回，补记一条；已记过 ⇒ 不再记（盖掉会把落没落地的底子换成此刻的）。
    let replay = put_got.outcome == QueuePutOutcome::Seen;
    // 认得出、又不是哪一格 ⇒ 是顶块：那一次记在片上。
    let prior = match sl.cells.iter().find(|c| c.id == id) {
        Some(c) => c.returned.as_ref(),
        None => sl.returned.as_ref(),
    };
    let kept = prior
        .and_then(|r| r.to.as_ref())
        .is_some_and(|w| w.sid.as_deref() == Some(sid));
    if !(replay && kept) {
        record(
            ws,
            slice,
            id,
            Returned {
                at: now,
                to: sid.to_string(),
                result: "queued".to_string(),
                children: cell.children.clone(),
                body: needs::body_digest(cell.body.as_deref()),
            },
        )?;
    }
    Ok(reply(
        &line,
        to,
        "queued",
        None,
        replay.then_some(put_got.said),
    ))
}

/// 经结局簿跑一趟退回（带键，编号 ＝ `key`）：做了 ⇒ 原样那份、那一句说已处理过，不投 · 不记；同号那一趟在跑 ⇒ `doing`；
/// 同号换了入参 ⇒ `id_reused`；没见过 · 断在半路 ⇒ 照新的一趟跑 `go`（每一步再做都无害：队按 `plan-{key}` 认出同一条不再投，
/// 退回只补记缺的那一笔）。出门：排进去了 ⇒ 记下结局；只给复制 · 一样都没动（`go` 没把 `moved` 置上）就错了 ⇒ 不留结局；
/// 投进了之后错了（记退回没成）⇒ 那一格留成断在半路，再交照新的一趟补齐。
pub(crate) fn through_book(
    own: &crate::platform::fs::Own,
    req: &PlanReturnReq,
    now_ms: i64,
    go: impl FnOnce(&std::cell::Cell<bool>) -> Answer,
) -> Answer {
    use crate::wire::outcome::{self, Entered};
    checked_key(req)?;
    let run = match outcome::enter::<PlanReturnReply>(
        own,
        <PlanReturnCmd as Command>::NAME,
        &req.key,
        req,
        now_ms,
    )? {
        Entered::Replay(mut r) => {
            r.said = Some(outcome::replayed());
            return Ok(r);
        }
        Entered::Doing => return Err(outcome::doing()),
        Entered::Fresh(run) | Entered::Cut(run) => run,
    };
    let moved = std::cell::Cell::new(false);
    let got = go(&moved);
    match &got {
        Ok(r) if r.result == "queued" => {
            if let Err(e) = run.done(r, now_ms) {
                tracing::warn!("[plan-return] {} 的结局没记上：{}", req.key, e.said);
            }
        }
        Ok(_) => run.failed(),
        Err(_) if !moved.get() => run.failed(),
        Err(_) => drop(run),
    }
    got
}

fn give_back(req: &PlanReturnReq, own: &crate::platform::fs::Own) -> Answer {
    through_book(own, req, crate::common::time::now_ms() as i64, |moved| {
        let ws = req.workspace.as_str();
        // 只拿此刻的接手与状态（不交出去），时刻的字用不上 ⇒ 按 UTC 写的那一份也行。
        let doc =
            crate::faces::plan::plan_face::read_fresh(ws, &crate::common::time::Tz::default())?;
        let put = |r: &SessionQueuePutReq| {
            use crate::sessions::public as face;
            let got = face::put_here(
                own,
                r,
                crate::common::time::now_ms() as i64,
                &face::cwd_here,
            );
            crate::history::session_queue::moved();
            moved.set(moved.get() || got.is_ok());
            got
        };
        let record = |ws: &str, sl: &str, id: &str, r: Returned| {
            backend_plan::review::answer_returned(own, ws, sl, id, r)
        };
        return_with(req, &doc, &put, &record, crate::common::time::now_ms())
    })
}

/// `plan-return` 的入参。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/plan/")))]
#[serde(deny_unknown_fields)]
pub struct PlanReturnReq {
    /// 工作区根。
    pub(crate) workspace: String,
    /// 片名。
    pub(crate) slice: String,
    /// 格的编号；顶块 ⇒ `project`（标题是片名，送给顶块接手）。
    pub(crate) id: String,
    /// 人的原话（换行并成空格）。
    pub(crate) text: String,
    /// 这一次退回的编号（带键）：界面开框时铸，一个框一个，再交照原样带；投进队那一条的 id 是 `plan-{key}`。1–64 位 `[A-Za-z0-9_-]`。
    pub(crate) key: String,
    /// `owner`（在长它的，缺省）· `signer`（签它的，pb 给了才有）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable, type = "\"owner\" | \"signer\""))]
    pub(crate) to: Option<String>,
    /// 自报的前端（投进队的那一条记作发自它；投递时过 `terminal-input` 那一道身份门）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub(crate) client: Option<String>,
    /// `true` ⇒ 目标会话已结束时照投（投递时在这台恢复它、这一行当它的第一句；人点了［恢复并退回］）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub(crate) resume: Option<bool>,
}

typed::codes! {
    /// `plan-return` 的码：现读计划（起 pb）· 判目标 · 投进那条会话的输入队 · 记一条退回。
    pub enum PlanReturnErr {
        AttachmentGone = "attachment_gone",
        ChildTimedOut = "child_timed_out",
        /// 投进输入队那一下断在半路、队里认不出（结局簿）。
        Cut = "cut",
        /// 同一编号那一趟正在跑（结局簿）。
        Doing = "doing",
        Failed = "failed",
        /// 同一编号交了别的内容（结局簿）。
        IdReused = "id_reused",
        IoFailed = "io_failed",
        NoPb = "no_pb",
        NoSuchCell = "no_such_cell",
        NoTarget = "no_target",
        NotWorkspace = "not_workspace",
        PbUnsupported = "pb_unsupported",
        QueueFull = "queue_full",
        QueueUnreadable = "queue_unreadable",
        ReviewUnreadable = "review_unreadable",
        TextTooLong = "text_too_long",
    }
}

/// `plan-return`：把人的话投给负责那一格的会话（起 pb ⇒ 阻塞档；投进队 · 记退回写自家状态）。
pub struct PlanReturnCmd;

impl Command for PlanReturnCmd {
    const NAME: &'static str = "plan-return";
    type Req = PlanReturnReq;
    type Reply = cmd_wire::plan::PlanReturnReply;
    type Err = PlanReturnErr;
}

impl Handle for PlanReturnCmd {
    type Needs = typed::needs::Own;
    async fn run(
        req: PlanReturnReq,
        cx: Cx<Self::Needs>,
    ) -> Result<cmd_wire::plan::PlanReturnReply, PlanReturnErr> {
        let (_, own) = cx.split();
        give_back(&req, &own).map_err(|f| typed::of_fail(f, PlanReturnErr::Failed))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/plan/plan_return_face_tests.rs"]
mod tests;
