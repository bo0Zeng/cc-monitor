//! **本机后端代窗口跑一组**（`files-batch-run` · `files-batch-answer`）：桌面文件窗口只交「在哪台做 ＋ 那条命令的入参 ＋ 窗口铸的票」，
//! 一组的全过程（带票发 · 同名问一次 · 断了等连回同票再问 · 结局）照 `batch_core::run` 在这里跑，看板（`batch_core::Board`）也在这里。
//!
//! ```text
//! 窗口 ── files-batch-run {ticket, job} ──▶ 这里：照 batch_core::run 问那台（派生票 `<票>-r`）
//!                                            ├─ 那台的进度（派生票）＋ 这里写好的字（dress）⇒ 按窗口那张票推 `files_batch`
//!                                            ├─ 同名 ⇒ 帧里摆出那一问，等 files-batch-answer
//!                                            └─ 断了 ⇒ 帧里出断开那一行，等那台连回来、同票再问
//!      ◀── BatchRun（结局那一句 · 没成的几行 · 复制详情 · 重试 · 撤销那几组现成的入参）
//! ```
//!
//! - 派生票：那台流上原样的进度帧带的是派生票，不撞窗口订的那一张（各台的流都经本机后端转给壳，壳按票交）。
//! - 撤：窗口照旧对本机后端发 `files-batch-stop`（窗口那张票）⇒ 这里这一组的旗立上、转一手撤那台的派生票（`batch_book` 的撤时那一手）。
//! - 同一张票再问：正在跑 ⇒ 等它跑完；跑完了 ⇒ 回那一份，不重做。最多记 `batch_book::KEEP` 张。
//! - 那台的几口（问 · 等连回来 · 撤 · 听进度）是 [`There`]：生产那一份 [`Live`]，判据给替身。

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use batch_core::{Phase, Plan, Rebuff, Tick, Verb};
use cmd_wire::failed::Failed;
use cmd_wire::files::batch::{
    AskRow, BatchAsk, BatchDress, BatchEnd, BatchJob, BatchOrder, BatchRun, Conflict, Decide,
    FilesBatchAnswerReply, FilesBatchAnswerReq, FilesBatchRunReq, FilesBatchStopReq,
};
use cmd_wire::files::transfer::TransferCopyReq;
use cmd_wire::files::{FileKind, FilesChmodReq, FilesCopyReq, FilesDeleteReq, WirePath};
use cmd_wire::frame::FilesBatch;
use cmd_wire::{Call, Machine};
use copy_core::copy_text;

use crate::common::batch_book;
use crate::common::said::Said;
use crate::common::time::Tz;
use crate::wire::typed::{codes, Command};

/// 那几口的未来（装箱：生产 · 替身两种实现）。
pub type Fut<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// 那台的一格进度交给谁。
pub type Tell = Arc<dyn Fn(&FilesBatch) + Send + Sync>;

/// 做那一组的那台：问 · 等连回来 · 撤 · 听进度。
pub trait There: Send + Sync + 'static {
    /// 问那台一条一组的命令（入参里已有派生票，答过同名之后多 `decide`）。通道那一跳没走通 ⇒ `cut`。
    fn ask(
        &self,
        machine: &Machine,
        cmd: &'static str,
        args: serde_json::Value,
        tz: &Tz,
    ) -> Fut<Result<serde_json::Value, Rebuff>>;
    /// 等那台连回来。
    fn up(&self, machine: &Machine) -> Fut<()>;
    /// 撤那台的那一组（派生票）。
    fn stop(&self, machine: &Machine, ticket: String) -> Fut<()>;
    /// 听那台那张票的进度；回来的那一份落了就不听了。
    fn listen(&self, machine: &Machine, ticket: &str, tell: Tell) -> Box<dyn Send>;
}

/// 往那台发的派生票（窗口那张票是 UUID，加两个字还在票的上限里）。
pub fn inner_ticket(ticket: &str) -> String {
    format!("{ticket}-r")
}

/// 一组此刻摆着的那几样（帧里 `dress` 那一格的来源 ＋ 同名那一问的答往哪送）。
#[derive(Default)]
struct Inside {
    tick: Tick,
    cut: Option<String>,
    ask: Option<(Vec<Conflict>, BatchAsk)>,
    answer: Option<tokio::sync::oneshot::Sender<Option<BTreeMap<String, Decide>>>>,
    end: Option<Phase>,
}

/// 一组：计划 · 派生票 · 记在 `batch_book` 里的那一份（推帧 · 撤的旗）。
struct Desk {
    plan: Plan,
    machine: Machine,
    inner: String,
    book: batch_book::Run,
    stopped: tokio::sync::Notify,
    inside: Mutex<Inside>,
}

impl Desk {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 此刻那几样 ⇒ 帧里 `dress` 那一格，推一帧。
    fn show(&self) {
        let dress = {
            let g = self.lock();
            BatchDress {
                title: batch_core::title_of(&self.plan),
                cut: g.cut.clone(),
                ask: g.ask.as_ref().map(|(_, a)| a.clone()),
            }
        };
        self.book.tell(|p| p.dress = Some(dress));
    }

    /// 那台推来一格进度 ⇒ 照抄进这一组（项数 · 手上那一项 · 字节 · 还要多久），连同此刻的 `dress`。
    fn mirror(&self, f: &FilesBatch) {
        let tick = Tick {
            done: f.done,
            total: f.total,
            bytes: f.bytes_done.zip(f.bytes_total),
        };
        self.lock().tick = tick;
        self.book.tell(|p| {
            p.done = f.done;
            p.current = f.current.clone();
            p.bytes = tick.bytes;
            p.left_text = f.left_text.clone();
        });
    }

    /// 同名那一问的答：没在问 ⇒ `false`。
    fn answer(&self, req: &FilesBatchAnswerReq) -> bool {
        let (tx, map) = {
            let mut g = self.lock();
            let Some(tx) = g.answer.take() else {
                return false;
            };
            let keys: Vec<String> = g
                .ask
                .as_ref()
                .map(|(c, _)| c.iter().map(|c| c.key.clone()).collect())
                .unwrap_or_default();
            let map = batch_core::answer_of(
                keys.iter().map(String::as_str),
                req.answer,
                req.picks.as_ref(),
            );
            (tx, map)
        };
        tx.send(map).is_ok()
    }
}

impl batch_core::Board for Desk {
    fn plan(&self) -> Plan {
        self.plan.clone()
    }

    fn ticket(&self) -> String {
        self.inner.clone()
    }

    fn tick(&self) -> Tick {
        self.lock().tick
    }

    fn set(&self, phase: Phase) {
        match phase {
            Phase::Running => {
                {
                    let mut g = self.lock();
                    g.cut = None;
                    g.ask = None;
                }
                self.show();
            }
            Phase::Cut(line) => {
                self.lock().cut = Some(line);
                self.show();
            }
            Phase::Asking => {}
            end => self.lock().end = Some(end),
        }
    }

    fn ask(
        &self,
        conflicts: Vec<Conflict>,
    ) -> impl Future<Output = Option<BTreeMap<String, Decide>>> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Option<BTreeMap<String, Decide>>>();
        {
            let mut g = self.lock();
            let shown = ask_of(&self.plan, &conflicts);
            g.ask = Some((conflicts, shown));
            g.answer = Some(tx);
        }
        self.show();
        async move { rx.await.ok().flatten() }
    }
}

/// 同名那一问摆出去的样子（字全照 `batch_core`）。
fn ask_of(plan: &Plan, conflicts: &[Conflict]) -> BatchAsk {
    BatchAsk {
        title: batch_core::title_of(plan),
        count: copy_text(
            "beFiles.batch.clash",
            &[("n", &conflicts.len().to_string())],
        ),
        rows: conflicts
            .iter()
            .map(|c| AskRow {
                key: c.key.clone(),
                name: String::from_utf8_lossy(c.name.bytes()).into_owned(),
                dir: c.kind == FileKind::Dir,
                meta: batch_core::conflict_meta(c),
                choices: batch_core::choices(&c.answers),
            })
            .collect(),
        whole: batch_core::whole(conflicts),
        act: plan.verb.text(),
    }
}

/// 路径最后一段（给人看）。
fn last_of(p: &WirePath) -> String {
    let b = p.bytes();
    let b = b.strip_suffix(b"/").unwrap_or(b);
    let tail = b.rsplit(|c| *c == b'/').next().unwrap_or(b);
    String::from_utf8_lossy(tail).into_owned()
}

/// 复制那一组落在哪：各项落点的上级是同一个目录 ⇒ 那个目录（给人看）；不是 ⇒ 不写。
fn into_of(r: &FilesCopyReq) -> Option<String> {
    let root = r.root.bytes();
    let mut dirs = r.items.iter().map(|i| {
        let to = i.to.bytes();
        match to.iter().rposition(|c| *c == b'/') {
            None => root.to_vec(),
            Some(k) if root == b"/" => [b"/".as_slice(), &to[..k]].concat(),
            Some(k) => [root, b"/", &to[..k]].concat(),
        }
    });
    let first = dirs.next()?;
    dirs.all(|d| d == first)
        .then(|| String::from_utf8_lossy(&first).into_owned())
}

/// 两台之间搬那一组：落到本机 ⇒ 下载；从本机起 ⇒ 上传；别的 ⇒ 复制到另一台。标题里「到哪」：下载一项另起了名 ⇒ 落点那一份；
/// 复制到另一台 ⇒ `那台:目录`；别的 ⇒ 落点目录（给人看）。
fn transfer_of(r: &TransferCopyReq, names: &[String]) -> (Verb, String) {
    let dir = String::from_utf8_lossy(r.to_dir.bytes()).into_owned();
    if r.to.is_local() && !r.from.is_local() {
        let into = match (r.items.as_slice(), names) {
            ([one], [name]) if one.name.is_some() => {
                format!("{}/{name}", dir.trim_end_matches('/'))
            }
            _ => dir,
        };
        (Verb::Download, into)
    } else if r.from.is_local() && !r.to.is_local() {
        (Verb::Upload, dir)
    } else {
        (
            Verb::Copy,
            format!("{}:{dir}", copy_core::machine_word(&r.to)),
        )
    }
}

/// 这一组在哪台问：两台之间搬由本机后端自己做；别的在 `machine` 那台。
fn ask_at(job: &BatchJob) -> Machine {
    match job.order {
        BatchOrder::TransferCopy(_) => Machine::local(),
        _ => job.machine.clone(),
    }
}

/// 窗口交来的那一组 ⇒ `batch_core` 的计划（入参里的票与 `decide` 摘掉：票由这里换成派生票，`decide` 由同名那一问交）。
pub fn plan_of(job: &BatchJob) -> Result<Plan, Said> {
    let (verb, cmd, args, names, into) = match &job.order {
        BatchOrder::FilesCopy(r) => {
            let r = FilesCopyReq {
                ticket: None,
                decide: None,
                ..r.clone()
            };
            let names = r.items.iter().map(|i| last_of(&i.from)).collect();
            let into = into_of(&r);
            (
                Verb::Copy,
                <FilesCopyReq as Call>::NAME,
                json_of(&r),
                names,
                into,
            )
        }
        BatchOrder::TransferCopy(r) => {
            let r = TransferCopyReq {
                ticket: None,
                decide: None,
                ..r.clone()
            };
            let names: Vec<String> = r
                .items
                .iter()
                .map(|i| last_of(i.name.as_ref().unwrap_or(&i.path)))
                .collect();
            let (verb, into) = transfer_of(&r, &names);
            (
                verb,
                <TransferCopyReq as Call>::NAME,
                json_of(&r),
                names,
                Some(into),
            )
        }
        BatchOrder::FilesDelete(r) => {
            let r = FilesDeleteReq {
                ticket: None,
                ..r.clone()
            };
            let names = r.items.iter().map(|i| last_of(&i.rel)).collect();
            (
                Verb::Delete,
                <FilesDeleteReq as Call>::NAME,
                json_of(&r),
                names,
                None,
            )
        }
        BatchOrder::FilesChmod(r) => {
            let r = FilesChmodReq {
                ticket: None,
                ..r.clone()
            };
            let names = r.items.iter().map(|i| last_of(&i.rel)).collect();
            (
                Verb::Chmod,
                <FilesChmodReq as Call>::NAME,
                json_of(&r),
                names,
                None,
            )
        }
    };
    let names: Vec<String> = names;
    if names.is_empty() {
        return Err(
            crate::common::contract::malformed_said("`items` must not be empty").coded("bad_args"),
        );
    }
    Ok(Plan {
        verb,
        cmd,
        args,
        names,
        into,
        machine: job.machine.to_string(),
    })
}

fn json_of<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or_default()
}

/// 计划（`retry_plan` · `undo_plan` 交出来的那一份）⇒ 窗口换新票再交的那一组。
fn job_of(machine: &Machine, p: &Plan) -> Option<BatchJob> {
    let order = match p.cmd {
        c if c == <FilesCopyReq as Call>::NAME => {
            BatchOrder::FilesCopy(serde_json::from_value(p.args.clone()).ok()?)
        }
        c if c == <FilesDeleteReq as Call>::NAME => {
            BatchOrder::FilesDelete(serde_json::from_value(p.args.clone()).ok()?)
        }
        c if c == <FilesChmodReq as Call>::NAME => {
            BatchOrder::FilesChmod(serde_json::from_value(p.args.clone()).ok()?)
        }
        c if c == <TransferCopyReq as Call>::NAME => {
            BatchOrder::TransferCopy(serde_json::from_value(p.args.clone()).ok()?)
        }
        _ => return None,
    };
    Some(BatchJob {
        machine: machine.clone(),
        order,
    })
}

/// 一组落地那一步 ⇒ 回包（字全照 `batch_core`）。
fn compose(plan: &Plan, machine: &Machine, end: Option<Phase>) -> BatchRun {
    let title = batch_core::title_of(plan);
    match end {
        Some(Phase::Ended(r)) => BatchRun {
            said: r.said.clone(),
            lines: batch_core::failed_lines(plan, &r),
            copy: batch_core::copy_details(plan, &r),
            retry: batch_core::retry_plan(plan, &r).and_then(|p| job_of(machine, &p)),
            undo: batch_core::undo_plan(plan, &r)
                .unwrap_or_default()
                .iter()
                .filter_map(|p| job_of(machine, p))
                .collect(),
            title,
            end: BatchEnd::Done { reply: r },
        },
        Some(Phase::Failed(f)) => BatchRun {
            said: f.said.clone(),
            lines: Vec::new(),
            copy: batch_core::copy_body(&format!("{title}\n{}", f.said), &f.detail),
            retry: None,
            undo: Vec::new(),
            title,
            end: BatchEnd::Failed { failed: f },
        },
        // 同名那一问取消了（没落地就收场也照它：一项都没做）。
        _ => BatchRun {
            said: String::new(),
            lines: Vec::new(),
            copy: None,
            retry: None,
            undo: Vec::new(),
            title,
            end: BatchEnd::Dropped,
        },
    }
}

/// 记着的一组：它的看板 · 落地那一份（跑完了才有）。
struct Slot {
    ticket: String,
    desk: Arc<Desk>,
    end: tokio::sync::watch::Sender<Option<BatchRun>>,
}

static SLOTS: Mutex<VecDeque<Arc<Slot>>> = Mutex::new(VecDeque::new());

fn slots() -> std::sync::MutexGuard<'static, VecDeque<Arc<Slot>>> {
    SLOTS.lock().unwrap_or_else(|p| p.into_inner())
}

fn find(ticket: &str) -> Option<Arc<Slot>> {
    slots().iter().find(|s| s.ticket == ticket).cloned()
}

async fn wait(slot: &Slot) -> BatchRun {
    let mut rx = slot.end.subscribe();
    loop {
        if let Some(r) = rx.borrow_and_update().clone() {
            return r;
        }
        if rx.changed().await.is_err() {
            return compose(&slot.desk.plan, &slot.desk.machine, None);
        }
    }
}

/// 🔴 跑一组到落地（`files-batch-run` 的本体）。票的形状不对 · 入参是空的 ⇒ `bad_args`。
pub async fn run(req: FilesBatchRunReq, there: Arc<dyn There>, tz: Tz) -> Result<BatchRun, Said> {
    let inner = inner_ticket(&req.ticket);
    if !batch_book::ticket_ok(&req.ticket) || !batch_book::ticket_ok(&inner) {
        return Err(crate::common::contract::malformed_said(
            "`ticket` must be 1-62 of [A-Za-z0-9-]",
        )
        .coded("bad_args"));
    }
    let plan = plan_of(&req.job)?;
    let machine = req.job.machine.clone();
    // 问 · 撤 · 听在哪台（两台之间搬 ⇒ 本机）；等连回来 · 断开那一行 · 重试那一组照 `machine`。
    let at = ask_at(&req.job);
    // 查票 · 记票在同一把锁里：同一张票并发的两问只有一问跑，另一问等它。
    // 锁只在这个同步块里（不跨 await）：见过 ⇒ `Err(那一份)`，等它在锁外。
    let took: Result<Arc<Slot>, Arc<Slot>> = {
        let mut q = slots();
        if let Some(slot) = q.iter().find(|s| s.ticket == req.ticket).cloned() {
            Err(slot)
        } else {
            let Some(book) = batch_book::enroll(&req.ticket, plan.names.len()) else {
                // 这张票这台记过、这一侧却已淘汰：说不出那一份结局，照实拒。
                return Err(crate::common::contract::malformed_said(
                    "`ticket` was used before; mint a new one",
                )
                .coded("bad_args"));
            };
            if q.len() >= batch_book::KEEP {
                let at = q.iter().position(|s| s.end.borrow().is_some()).unwrap_or(0);
                q.remove(at);
            }
            let slot = Arc::new(Slot {
                ticket: req.ticket.clone(),
                desk: Arc::new(Desk {
                    plan,
                    machine: machine.clone(),
                    inner: inner.clone(),
                    book,
                    stopped: tokio::sync::Notify::new(),
                    inside: Mutex::new(Inside::default()),
                }),
                end: tokio::sync::watch::channel::<Option<BatchRun>>(None).0,
            });
            q.push_back(slot.clone());
            Ok(slot)
        }
    };
    let slot = match took {
        Ok(slot) => slot,
        Err(seen) => return Ok(wait(&seen).await),
    };
    // 本体单独起一个任务跑到落地：问的这一头被撤（窗口到点放弃、壳补发 `cancel`）只丢等的那一头，
    // 那一组照跑、照推帧，同票再问等到它的结局。撤一组只认 `files-batch-stop`。
    let body = tokio::spawn(drive(slot.clone(), there, at, machine, inner, tz));
    {
        let slot = slot.clone();
        tokio::spawn(async move {
            if let Err(e) = body.await {
                // 本体崩了：落一个「没落地」的结局，等着的那几问不挂着。
                tracing::warn!("[batch_run] 一组的本体没跑到落地：{e}");
                let out = compose(&slot.desk.plan, &slot.desk.machine, None);
                // 票那一份也收场：撤不动、进度不再推、记满时挤得掉它。
                slot.desk.book.finish(cmd_wire::files::batch::BatchReply {
                    outcomes: Vec::new(),
                    said: copy_text("beOutcome.said.cut", &[]),
                });
                slot.end.send_replace(Some(out));
            }
        });
    }
    Ok(wait(&slot).await)
}

/// 一组的本体：装撤的那一手、听那台的进度、照 `batch_core::run` 跑到落地，结局记进 `slot.end`。
async fn drive(
    slot: Arc<Slot>,
    there: Arc<dyn There>,
    at: Machine,
    machine: Machine,
    inner: String,
    tz: Tz,
) {
    let desk = slot.desk.clone();
    {
        let (there, machine, inner, weak) = (
            there.clone(),
            at.clone(),
            inner.clone(),
            Arc::downgrade(&desk),
        );
        desk.book.on_stop(Arc::new(move || {
            if let Some(d) = weak.upgrade() {
                // 留一张许可：等连回来的那一步此刻没在等也收得到。
                d.stopped.notify_one();
                // 正摆着同名那一问 ⇒ 当取消答。
                if let Some(tx) = d.lock().answer.take() {
                    if tx.send(None).is_err() {
                        tracing::trace!("[batch_run] 同名那一问已收场，撤时不用再答");
                    }
                }
            }
            let f = there.stop(&machine, inner.clone());
            match tokio::runtime::Handle::try_current() {
                Ok(h) => {
                    h.spawn(f);
                }
                Err(_) => tracing::warn!("[batch_run] 撤那一手不在运行时里，没转给那台"),
            }
        }));
    }
    desk.show();
    let ear = {
        let d = desk.clone();
        there.listen(&at, &inner, Arc::new(move |f: &FilesBatch| d.mirror(f)))
    };
    let cmd = desk.plan.cmd;
    batch_core::run(
        &*desk,
        |args| {
            // 撤了之后不再问那台（断着时撤那一手可能没送到，同票再问那台会接着做），照撤了收场。
            if desk.book.stopped() {
                let said = Said::new(cmd_wire::CANCELLED, copy_text("reason.op.cancelled", &[]));
                let r: Fut<Result<serde_json::Value, Rebuff>> =
                    Box::pin(async move { Err(rebuff_of(said)) });
                return r;
            }
            there.ask(&at, cmd, args, &tz)
        },
        || {
            let (up, d) = (there.up(&machine), desk.clone());
            async move {
                if d.book.stopped() {
                    return;
                }
                tokio::select! {
                    () = up => {}
                    () = d.stopped.notified() => {}
                }
            }
        },
    )
    .await;
    drop(ear);
    let end = desk.lock().end.take();
    let reply = match &end {
        Some(Phase::Ended(r)) => r.clone(),
        _ => cmd_wire::files::batch::BatchReply {
            outcomes: Vec::new(),
            said: String::new(),
        },
    };
    let out = compose(&desk.plan, &machine, end);
    desk.book.finish(reply);
    slot.end.send_replace(Some(out));
}

/// 同名那一问的答（`files-batch-answer` 的本体）：那一组没在问 · 没见过这张票 ⇒ `taken: false`。
pub fn answer(req: &FilesBatchAnswerReq) -> FilesBatchAnswerReply {
    FilesBatchAnswerReply {
        taken: find(&req.ticket).is_some_and(|s| s.desk.answer(req)),
    }
}

// ═══ 生产那一份 ════════════════════════════════════════════════════════════════════════

/// 生产那一份：本机 ⇒ 同进程（阻塞线程上照文件管理写面那一份本体）；别台 ⇒ 它的常驻流；等连回来照机器状态。
pub struct Live;

/// 一问没成的码 ⇒ 断了（够不到 · 断开 · 超时：那台可能已经在做 ⇒ 同票再问）还是那台的错。
pub fn rebuff_of(s: Said) -> Rebuff {
    let cut = matches!(
        s.code.as_deref(),
        Some(crate::dial::remote_ask::UNREACHABLE | cmd_wire::DISCONNECTED | cmd_wire::TIMEOUT)
    );
    let detail = s.copy_detail().unwrap_or_default();
    Rebuff {
        failed: Failed {
            code: Failed::code_or_fallback(s.code),
            said: s.said,
            detail,
            data: s.data,
        },
        cut,
    }
}

/// 本机那一问的门：同一台上那三条（`files-copy` · `files-delete` · `files-chmod`）的本体在文件管理那一块（独立的包，这一块引不到），
/// 由入方向那一层装进来（照命令名问那条命令的本体、写句柄由它领；`exists` 带同名清单）。阻塞档：在阻塞线程上问。
pub trait Here: Send + Sync + 'static {
    fn ask(&self, cmd: &str, args: serde_json::Value, tz: &Tz) -> Result<serde_json::Value, Said>;
}

static HERE: std::sync::OnceLock<Arc<dyn Here>> = std::sync::OnceLock::new();

/// 装上问这台自己那一扇门（进程里第一次装的那一个算数）。
pub fn install_here(here: Arc<dyn Here>) {
    if HERE.set(here).is_err() {
        tracing::warn!("[batch_run] install_here 被调了第二次：照第一次那一份");
    }
}

impl There for Live {
    fn ask(
        &self,
        machine: &Machine,
        cmd: &'static str,
        args: serde_json::Value,
        tz: &Tz,
    ) -> Fut<Result<serde_json::Value, Rebuff>> {
        if !machine.is_local() {
            let asked = crate::control::feeds::ask_there(machine, cmd, args, None);
            return Box::pin(async move { asked.await.map_err(rebuff_of) });
        }
        let tz = tz.clone();
        let here = HERE.get().cloned();
        Box::pin(async move {
            let Some(here) = here else {
                return Err(rebuff_of(Said::new(
                    cmd_wire::UNKNOWN_COMMAND,
                    cmd.to_string(),
                )));
            };
            tokio::task::spawn_blocking(move || here.ask(cmd, args, &tz).map_err(rebuff_of))
                .await
                .unwrap_or_else(|e| {
                    Err(rebuff_of(Said::new(
                        "io_failed",
                        Said::with_raw(copy_text("reason.code.bug", &[]), e),
                    )))
                })
        })
    }

    fn up(&self, machine: &Machine) -> Fut<()> {
        let Some(name) = machine.host_name().map(str::to_string) else {
            return Box::pin(async {});
        };
        Box::pin(async move {
            // 先订再读：读完到订上之间那台连回来的那一格不丢。
            let mut rx = crate::control::machine_state::changes().subscribe();
            loop {
                if crate::control::machine_state::read()
                    .get(&name)
                    .is_some_and(|s| s.linked)
                {
                    return;
                }
                match rx.recv().await {
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        })
    }

    fn stop(&self, machine: &Machine, ticket: String) -> Fut<()> {
        if machine.is_local() {
            batch_book::stop(&ticket);
            return Box::pin(async {});
        }
        let asked = crate::control::feeds::ask_there(
            machine,
            <FilesBatchStopReq as Call>::NAME,
            json_of(&FilesBatchStopReq { ticket }),
            None,
        );
        Box::pin(async move {
            if let Err(s) = asked.await {
                tracing::warn!("[batch_run] 撤那台那一组没送到：{}", s.logged());
            }
        })
    }

    fn listen(&self, machine: &Machine, ticket: &str, tell: Tell) -> Box<dyn Send> {
        if machine.is_local() {
            return Box::new(batch_book::listen(
                ticket,
                Box::new(move |p| tell(&FilesBatch::from(p))),
            ));
        }
        Box::new(far_ears::hear(
            machine.to_string(),
            ticket.to_string(),
            tell,
        ))
    }
}

/// files 插件登的流上挂钩（`Feature.relay_tap`）：别台那一组的进度那一行交给听着的那一位。
pub fn far_seen(_own: &crate::platform::fs::Own, r: &cmd_wire::frame::Relayed) {
    far_ears::seen(r);
}

/// 别台那一组的进度：files 插件登的流上挂钩（`Feature.relay_tap` ＝ [`far_seen`]）按派生票认 `files_batch` 那一行。
mod far_ears {
    use super::Tell;
    use cmd_wire::frame::{Frame, Relayed};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    struct Ear {
        id: u64,
        machine: String,
        ticket: String,
        tell: Tell,
    }

    static EARS: Mutex<Vec<Ear>> = Mutex::new(Vec::new());
    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn ears() -> std::sync::MutexGuard<'static, Vec<Ear>> {
        EARS.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 听着的那一位：落了就不听了。
    pub struct Hearing(u64);

    impl Drop for Hearing {
        fn drop(&mut self) {
            ears().retain(|e| e.id != self.0);
        }
    }

    pub fn hear(machine: String, ticket: String, tell: Tell) -> Hearing {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        ears().push(Ear {
            id,
            machine,
            ticket,
            tell,
        });
        Hearing(id)
    }

    /// 那台流上的一格：是有人听的那张票的 `files_batch` ⇒ 交过去（先按字粗筛，只解 `files_batch` 那一行）。
    pub fn seen(r: &Relayed) {
        let Relayed::Line { machine, line } = r else {
            return;
        };
        if !line.contains("files_batch") {
            return;
        }
        let now: Vec<(String, Tell)> = ears()
            .iter()
            .filter(|e| &e.machine == machine && line.contains(e.ticket.as_str()))
            .map(|e| (e.ticket.clone(), e.tell.clone()))
            .collect();
        if now.is_empty() {
            return;
        }
        if let Ok(Frame::FilesBatch(f)) = serde_json::from_str::<Frame>(line) {
            for (t, tell) in &now {
                if *t == f.ticket {
                    tell(&f);
                }
            }
        }
    }
}

// ═══ 两条命令 ══════════════════════════════════════════════════════════════════════════

codes! {
    /// `files-batch-run` 自己没有别的码（那台没成的进回包的 `end`）。
    pub enum FilesBatchRunErr {}
}

/// `files-batch-run`：本机后端代窗口跑一组。
pub struct FilesBatchRun;

impl Command for FilesBatchRun {
    crate::wire::typed::by_call!(FilesBatchRunReq);
    type Err = FilesBatchRunErr;
}

impl crate::wire::typed::Handle for FilesBatchRun {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: FilesBatchRunReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<BatchRun, FilesBatchRunErr>> + Send + 'static {
        let (envelope, _) = cx.split();
        async move {
            run(req, Arc::new(Live), envelope.tz.clone())
                .await
                .map_err(FilesBatchRunErr::BadArgs)
        }
    }
}

codes! {
    /// `files-batch-answer` 没有别的码（没在问 ⇒ `taken: false`）。
    pub enum FilesBatchAnswerErr {}
}

/// `files-batch-answer`：同名那一问的答（取消也是一答）。
pub struct FilesBatchAnswer;

impl Command for FilesBatchAnswer {
    crate::wire::typed::by_call!(FilesBatchAnswerReq);
    type Err = FilesBatchAnswerErr;
}

impl crate::wire::typed::Handle for FilesBatchAnswer {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: FilesBatchAnswerReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl Future<Output = Result<FilesBatchAnswerReply, FilesBatchAnswerErr>> + Send + 'static
    {
        async move { Ok(answer(&req)) }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/files/batch_run_tests.rs"]
mod tests;
