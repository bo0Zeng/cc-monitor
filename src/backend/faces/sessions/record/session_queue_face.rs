//! 会话输入队那三条（typed）：`session-queue-put`（投进队）· `session-queue-cancel`（撤）· `session-queue-read`（读名单）。
//! 本体在 `history/session_queue.rs`（判定与写都在那里）；会话不在这台 ⇒ 经 [`super::session_queue_hop`] 交给那台。
//! 这里只接上名字 · 入参 · 回包 · 码表与写句柄档：三条都读写后端自家状态（`~/.cc-monitor/`）⇒ 要写句柄那一档。

use super::session_queue_hop::route;
use crate::common::said::Said;
use crate::dial::remote_ask::{DialRemote, REACH};
use crate::history::session_queue as q;
use crate::platform::fs::Own;
use crate::wire::typed::{self, codes, Codes as _, Command};
use cmd_wire::sessions::record::queue::{
    QueueCancelled, QueueList, QueuePut, SessionQueueCancelReq, SessionQueuePutReq,
    SessionQueueReadReq,
};
use copy_core::copy_text;

codes! {
    /// `session-queue-put` 的码。
    pub enum SessionQueuePutErr {
        /// 那台的家目录解析不出来 · 建目录 · 拿锁 · 写没成。
        IoFailed = "io_failed",
        /// 盘上那一份读不懂 · 版本比这一版新（不覆盖）。
        QueueUnreadable = "queue_unreadable",
        /// 那条会话的队满了。
        QueueFull = "queue_full",
        /// 那一句太长。
        TextTooLong = "text_too_long",
        /// 编号不合值域（1–96 个 `[A-Za-z0-9_.-]`、首尾不是 `.`）：一个字节没写。
        BadKey = "bad_key",
        /// 同一编号交了别的内容：没投，不回别人的结局。
        IdReused = "id_reused",
        /// 同一编号那一趟正在投：稍后再交或读名单。
        Doing = "doing",
        /// 同一编号上一趟投到一半那台进程没了、队里也认不出：做没做说不清，读名单看。
        Cut = "cut",
        /// 带的附件里有那台已经不在的（过了七天清掉 · 撤过 · 会话记录里找不到工作目录）：一个字节没写，那一句列出编号。
        AttachmentGone = "attachment_gone",
        /// 会话所在那台够不到、那条命令没到那台（不在机器表 · 通道没开起来 · 常驻没在跑）：本机一个字节没写。
        Offline = "offline",
        /// 交出去之后没等到回话（链路断了 · 回话超时 · 那台答的认不出）：那台做没做不知道，本机一个字节没写。
        Unsure = "unsure",
    }
}

/// `session-queue-put`：往一条会话投一句（序号由会话所在那台发）。
pub struct SessionQueuePutCmd;

impl Command for SessionQueuePutCmd {
    typed::by_call!(SessionQueuePutReq);
    type Err = SessionQueuePutErr;
}

impl typed::Handle for SessionQueuePutCmd {
    type Needs = typed::needs::Own;
    fn run(
        req: SessionQueuePutReq,
        cx: typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<QueuePut, SessionQueuePutErr>> + Send + 'static
    {
        let (cx, own) = cx.split();
        async move {
            let r = req.clone();
            route::<Self, _>(
                &req,
                move || {
                    let put = owner_put(&own, &r, crate::common::time::now_ms() as i64, &cwd_here);
                    // 投进来了 ⇒ 叫一声这台的投递那一侧（这一个进程没起它 ⇒ 不做什么，常驻那一份由 watcher 看见队目录动了叫醒）。
                    q::moved();
                    put
                },
                SessionQueuePutErr::ALL,
                &cx.tz,
                cx.until,
                &REACH,
                &DialRemote,
            )
            .await
            .map_err(|f| typed::of_fail(f, SessionQueuePutErr::IoFailed))
        }
    }
}

/// 这台这条会话的工作目录（记录按 sid 在这台各家自己的记录根里找，工作目录从会话事实那一处读；同恢复那一支读的那一格）。
pub(crate) fn cwd_here(sid: &str) -> Option<std::path::PathBuf> {
    use crate::observe::query::locate as hq;
    let home = crate::agents::local_homes();
    let path = hq::session_record(&home, sid).ok()?;
    hq::facts_project_dir(&home, path.to_str()?).map(std::path::PathBuf::from)
}

/// 主人这台投一句，经结局簿进出（带键，编号 ＝ `id`）：
/// - 做了 ⇒ 不再投，回那一条此刻的样子（队里认得的照它，认不出 ⇒ 已送进），`Seen` 就是重放；同号那一趟在投 ⇒ `doing`；
///   同号换了内容 ⇒ `id_reused`；断在半路 ⇒ 队里认得 ⇒ 照它回、记下结局，认不出 ⇒ `cut`（做没做说不清，不猜）。
/// - 没见过 ⇒ 带附件先按会话工作目录（`cwd_of`，读不出 ⇒ 每一份都算不在）找，有不在的 ⇒ `attachment_gone`、一个字节不写；再投进队。
///   投成 ⇒ 记下结局；拒了（附件不在 · 队满 · 太长 · 读不出）⇒ 什么都没动、不留结局。
pub(crate) fn put_here(
    own: &Own,
    req: &SessionQueuePutReq,
    now_ms: i64,
    cwd_of: &dyn Fn(&str) -> Option<std::path::PathBuf>,
) -> Result<QueuePut, Said> {
    use crate::wire::outcome::{self, Entered};
    let sid = req.sid.as_str();
    let run = match outcome::enter::<QueuePut>(own, q::PUT_CMD, &req.id, req, now_ms)? {
        Entered::Replay(_) => {
            return Ok(q::recall(own, sid, &req.id, now_ms)?.unwrap_or_else(q::gone_receipt));
        }
        Entered::Doing => return Err(outcome::doing()),
        Entered::Cut(run) => {
            let Some(seen) = q::recall(own, sid, &req.id, now_ms)? else {
                return Err(outcome::cut());
            };
            if let Err(e) = run.done(&seen, now_ms) {
                tracing::warn!("[session-queue] {} 的结局没记上：{}", req.id, e.said);
            }
            return Ok(seen);
        }
        Entered::Fresh(run) => run,
    };
    let got = put_new(own, req, now_ms, cwd_of);
    match &got {
        Ok(put) => {
            if let Err(e) = run.done(put, now_ms) {
                tracing::warn!("[session-queue] {} 的结局没记上：{}", req.id, e.said);
            }
        }
        Err(_) => run.failed(),
    }
    got
}

/// 没见过的那一句：附件先查，再投进队。
fn put_new(
    own: &Own,
    req: &SessionQueuePutReq,
    now_ms: i64,
    cwd_of: &dyn Fn(&str) -> Option<std::path::PathBuf>,
) -> Result<QueuePut, Said> {
    if !req.attachments.is_empty() {
        let gone = match cwd_of(req.sid.as_str()) {
            Some(cwd) => crate::faces::sessions::session_send::missing(&cwd, &req.attachments),
            None => req.attachments.clone(),
        };
        if !gone.is_empty() {
            return Err(crate::common::said::Said::new(
                "attachment_gone",
                copy_text(
                    "beQueue.put.attachmentGone",
                    &[("ids", &gone.join(&copy_text("kit.text.sep", &[])))],
                ),
            ));
        }
    }
    q::put(own, req, now_ms)
}

/// `session-queue-put` 在主人这台的那一下：[`put_here`]，拒了 ⇒ 那一句换成发件端照摆的整句（未送达 · 原因 · 内容保留），码 · 原话不动。
/// 只在主人这台套：跨台那一跳原样转回那台写好的；够不到（`offline`）不是拒，不套。
pub(crate) fn owner_put(
    own: &Own,
    req: &SessionQueuePutReq,
    now_ms: i64,
    cwd_of: &dyn Fn(&str) -> Option<std::path::PathBuf>,
) -> Result<QueuePut, Said> {
    put_here(own, req, now_ms, cwd_of)
        .map_err(|no| no.wrap(|why| copy_text("terminal.input.failed", &[("why", why)])))
}

codes! {
    /// `session-queue-cancel` 的码。
    pub enum SessionQueueCancelErr {
        /// 同 `session-queue-put`。
        IoFailed = "io_failed",
        /// 同 `session-queue-put`。
        QueueUnreadable = "queue_unreadable",
        /// 同 `session-queue-put`。
        Offline = "offline",
        /// 同 `session-queue-put`。
        Unsure = "unsure",
    }
}

/// `session-queue-cancel`：撤一条还没送的（送过的 ⇒ `cancelled: false`），回撤完的整份名单。
pub struct SessionQueueCancelCmd;

impl Command for SessionQueueCancelCmd {
    typed::by_call!(SessionQueueCancelReq);
    type Err = SessionQueueCancelErr;
}

impl typed::Handle for SessionQueueCancelCmd {
    type Needs = typed::needs::Own;
    fn run(
        req: SessionQueueCancelReq,
        cx: typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<QueueCancelled, SessionQueueCancelErr>> + Send + 'static
    {
        let (cx, own) = cx.split();
        async move {
            let r = req.clone();
            route::<Self, _>(
                &req,
                move || q::cancel(&own, &r.sid, &r.id, crate::common::time::now_ms() as i64),
                SessionQueueCancelErr::ALL,
                &cx.tz,
                cx.until,
                &REACH,
                &DialRemote,
            )
            .await
            .map_err(|f| typed::of_fail(f, SessionQueueCancelErr::IoFailed))
        }
    }
}

codes! {
    /// `session-queue-read` 的码。
    pub enum SessionQueueReadErr {
        /// 同 `session-queue-put`。
        IoFailed = "io_failed",
        /// 同 `session-queue-put`。
        QueueUnreadable = "queue_unreadable",
        /// 同 `session-queue-put`。
        Offline = "offline",
        /// 同 `session-queue-put`。
        Unsure = "unsure",
    }
}

/// `session-queue-read`：一条会话此刻的名单（问会话所在那台）。
pub struct SessionQueueReadCmd;

impl Command for SessionQueueReadCmd {
    typed::by_call!(SessionQueueReadReq);
    type Err = SessionQueueReadErr;
}

impl typed::Handle for SessionQueueReadCmd {
    type Needs = typed::needs::Own;
    fn run(
        req: SessionQueueReadReq,
        cx: typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<QueueList, SessionQueueReadErr>> + Send + 'static
    {
        let (cx, own) = cx.split();
        async move {
            let r = req.clone();
            route::<Self, _>(
                &req,
                move || q::read(&own, &r.sid, crate::common::time::now_ms() as i64),
                SessionQueueReadErr::ALL,
                &cx.tz,
                cx.until,
                &REACH,
                &DialRemote,
            )
            .await
            .map_err(|f| typed::of_fail(f, SessionQueueReadErr::IoFailed))
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/record/session_queue_face_tests.rs"]
mod tests;
