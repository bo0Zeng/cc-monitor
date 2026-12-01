//! **一组一条命令**在手机这一侧的宿主：全过程是 `batch_core::run` 那一份（桌面文件窗口同一份），这里只接三根线 ——
//! 问那台（常驻流那一条，带票；断了 ⇒ 等流接上、同一张票再问）· 进度（`files_batch` 帧在核心里按票接，不交 Kotlin 的帧流）·
//! 往 Kotlin 交的事：`batch {id, phase, title, …}`，字全由核心写好（标题 · 断开那一行 · 结局句 · 没成的那几行 · 复制详情）；
//! 落盘那一份 `batch_keep {ticket, plan}`（进程没了再开，Kotlin 原样交回、这里照同一张票再问）。
//!
//! Kotlin 交的是「要做什么」（删 · 改权限 · 复制到 · 下到本机 · 上传 · 重试 · 撤销），入参由这里拼；同名那一问的答经 [`answer`]，「停」经 [`stop`]。
//!
//! 下到本机那一组（[`Verb::Download`]）也是 `batch_core::run` 那一圈：「问那台」那一口在这一侧是本机那一圈（[`PhoneBoard::pull_round`]），
//! 每项要本机那一份时交 `batch_local {open}`、等 Kotlin 经 [`answer`] 回描述符；Kotlin 只开 · 删本机那一份。
//!
//! 上传那一组（[`Verb::Upload`]）同样：本机那一圈是 [`PhoneBoard::put_round`] —— 逐项送块（`chunk_core::stage`）、再提交；
//! 撞了同名经 `batch_core::run` 问一次，答了只再提交、块不重送。本机那几份的描述符在起组那一下由 Kotlin 交来、归这里。

use crate::busy::Busy;
use crate::resident::{self, OnEvent};
use crate::transfer::{self, Halt};
use batch_core::{Board, Phase, Plan, Rebuff, Tick, Verb};
use chunk_core::Ask;
use cmd_wire::failed::Failed;
use cmd_wire::files::batch::{
    BatchOutcome, BatchReply, Conflict, Conflicts, Decide, ItemState, OnExists,
};
use cmd_wire::files::transfer::Staged;
use cmd_wire::files::{FilesCommitUploadReq, FilesCopyReq, Sha256Expect, Sha256Hex, WirePath};
use cmd_wire::frame::{FilesBatch, Frame};
use cmd_wire::phone::{
    BatchAnswer, BatchKeep, BatchLine, CallEnd, ClashRow, LocalAsk, LocalOpened,
};
use cmd_wire::Call;
use resident_client::client::CallError;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// 本机那一圈（下到本机 · 上传那两组）：逐项结局（没轮到 ⇒ `None`）· 手上那一项（名字 · 几成）· 在等 Kotlin 开的那一份 · 撤了没有；
/// 上传那一组另有本机那几份（送完就关）与送进暂存区的那几份（答了同名再提交照用）。
#[derive(Default)]
struct Leg {
    outcomes: Mutex<Vec<Option<BatchOutcome>>>,
    part: Mutex<Option<(String, f32)>>,
    opening: Mutex<Option<(String, tokio::sync::oneshot::Sender<LocalOpened>)>>,
    halt: Arc<Halt>,
    files: Mutex<Vec<Option<std::fs::File>>>,
    staged: Mutex<Vec<Option<Staged>>>,
}

/// 本机那一圈问那台一趟的结局（[`CallEnd`] 那一行：拉一项 · 送一项的块 · 提交一项同一种分法）。
enum Reached<T> {
    Done(T),
    /// 没成：码 · 那一句 · 详情 · `data`（提交撞了同名 ⇒ 同名清单在这里）。
    Failed(Failed),
    /// 断了 · 到点（连回来接着做）。
    Cut,
    /// 撤了（［停］）。
    Stopped,
}

/// [`CallEnd`] 那一行 ⇒ [`Reached`]（成了的那一份照 `decode` 解；解不开 · 读不懂 ⇒ 没成、那一句是「读不懂」）。
fn reached<T>(
    line: &str,
    halted: bool,
    decode: impl FnOnce(serde_json::Value) -> Result<T, serde_json::Error>,
) -> Reached<T> {
    let unreadable = |detail: String| {
        Reached::Failed(Failed {
            detail,
            ..Failed::local(copy_core::copy_text("reason.content.unparsable", &[]))
        })
    };
    match serde_json::from_str::<CallEnd>(line) {
        Ok(CallEnd::Ok { data, .. }) => match decode(data) {
            Ok(v) => Reached::Done(v),
            Err(e) => unreadable(e.to_string()),
        },
        Ok(CallEnd::Failed {
            code,
            said,
            detail,
            data,
            ..
        }) => Reached::Failed(Failed {
            code,
            said,
            detail,
            data,
        }),
        Ok(CallEnd::Cancelled { .. }) if halted => Reached::Stopped,
        Ok(
            CallEnd::Timeout { .. }
            | CallEnd::Down { .. }
            | CallEnd::Cancelled { .. }
            | CallEnd::Unsure { .. },
        ) => Reached::Cut,
        Ok(CallEnd::Unreadable { detail, .. }) => unreadable(detail),
        Err(e) => unreadable(format!("{e}: {line}")),
    }
}

/// 上传那一组的入参：`{root, shown, items: [{name}]}`（`shown` ＝ 落到的目录在屏上那一串）。
struct PutArgs {
    root: WirePath,
    names: Vec<String>,
}

impl PutArgs {
    fn of(args: &serde_json::Value) -> Option<Self> {
        Some(Self {
            root: serde_json::from_value(args.get("root")?.clone()).ok()?,
            names: args
                .get("items")?
                .as_array()?
                .iter()
                .map(|i| i.get("name")?.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?,
        })
    }
}

/// 下到本机那一组的入参：`{items: [{path, name}], folder, here}`。
struct PullArgs {
    items: Vec<(WirePath, String)>,
    folder: String,
    here: Vec<String>,
}

impl PullArgs {
    fn of(args: &serde_json::Value) -> Option<Self> {
        let items = args
            .get("items")?
            .as_array()?
            .iter()
            .map(|i| {
                Some((
                    serde_json::from_value::<WirePath>(i.get("path")?.clone()).ok()?,
                    i.get("name")?.as_str()?.to_string(),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let here = args
            .get("here")?
            .as_array()?
            .iter()
            .map(|h| h.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            items,
            folder: args.get("folder")?.as_str()?.to_string(),
            here,
        })
    }

    fn names(&self) -> Vec<String> {
        self.items.iter().map(|(_, n)| n.clone()).collect()
    }
}

/// 一组在手机上的样子：计划 · 票 · 最后一格进度 · 手上那一项 · 同名那一问的答送哪儿 · 结局。
pub struct PhoneBoard {
    pub id: i64,
    h: i64,
    plan: Plan,
    ticket: String,
    tick: Mutex<(Tick, Option<String>)>,
    answer: Mutex<Option<tokio::sync::oneshot::Sender<Option<BTreeMap<String, Decide>>>>>,
    asking: Mutex<Vec<Conflict>>,
    ended: Mutex<Option<BatchReply>>,
    /// 最后发出去的那一份入参（落盘的就是它）。
    sent: Mutex<Option<serde_json::Value>>,
    /// 从落盘那一份接回来的（进程没了再开）：交的每一行带 `kept`，屏上没起过它也照画。
    kept: bool,
    /// 下到本机 · 上传那两组才有（[`Verb::Download`] · [`Verb::Upload`]）。
    leg: Option<Leg>,
    on_event: OnEvent,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl PhoneBoard {
    pub fn new(id: i64, h: i64, plan: Plan, ticket: String, on_event: OnEvent) -> Self {
        let leg = matches!(plan.verb, Verb::Download | Verb::Upload).then(|| Leg {
            outcomes: Mutex::new(vec![None; plan.names.len()]),
            staged: Mutex::new(vec![None; plan.names.len()]),
            ..Leg::default()
        });
        Self {
            id,
            h,
            plan,
            ticket,
            tick: Mutex::default(),
            answer: Mutex::default(),
            asking: Mutex::default(),
            ended: Mutex::default(),
            sent: Mutex::default(),
            kept: false,
            leg,
            on_event,
        }
    }

    /// 落盘那一份（[`Self::keep`] 交的 `plan`）⇒ 接回来的那一组：同一张票、同一份入参、断开时的完成数。认不出 ⇒ `None`。
    pub fn resumed(id: i64, h: i64, kept: &str, machine: &str, on_event: OnEvent) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(kept).ok()?;
        let (cmd, verb) = [
            (
                <cmd_wire::files::FilesDeleteReq as Call>::NAME,
                Verb::Delete,
            ),
            (<cmd_wire::files::FilesChmodReq as Call>::NAME, Verb::Chmod),
            (<cmd_wire::files::FilesCopyReq as Call>::NAME, Verb::Copy),
            (
                <cmd_wire::files::ReadChunkReq as Call>::NAME,
                Verb::Download,
            ),
        ]
        .into_iter()
        .find(|(c, _)| v.get("cmd").and_then(|c| c.as_str()) == Some(*c))?;
        let args = v.get("args")?.clone();
        let ticket = args.get("ticket")?.as_str()?.to_string();
        let n = |k: &str| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0);
        let plan = Plan {
            verb,
            cmd,
            args: args.clone(),
            names: serde_json::from_value(v.get("names")?.clone()).ok()?,
            into: v.get("into").and_then(|i| i.as_str()).map(str::to_string),
            machine: machine.to_string(),
        };
        let b = Self::new(id, h, plan, ticket, on_event);
        if let Some(p) = &b.leg {
            // 做完的那几项照落盘的记着，接回来不重下。
            let kept: Vec<Option<BatchOutcome>> =
                serde_json::from_value(v.get("outcomes")?.clone()).ok()?;
            if kept.len() != b.plan.names.len() {
                return None;
            }
            *lock(&p.outcomes) = kept;
        }
        *lock(&b.sent) = Some(args);
        lock(&b.tick).0 = Tick {
            done: n("done"),
            total: n("total"),
            bytes: None,
        };
        Some(Self { kept: true, ..b })
    }

    /// 上传那一组（[`upload_plan`]）：`files` 是本机那几份，与 `plan.names` 一一对上（Kotlin 起组时交的描述符，归这里）。
    pub fn upload(
        id: i64,
        h: i64,
        plan: Plan,
        files: Vec<std::fs::File>,
        on_event: OnEvent,
    ) -> Self {
        let b = Self::new(id, h, plan, String::new(), on_event);
        if let Some(p) = &b.leg {
            *lock(&p.files) = files.into_iter().map(Some).collect();
        }
        b
    }

    fn uploads(&self) -> bool {
        self.plan.verb == Verb::Upload
    }

    /// 跑这一组（[`batch_core::run`]）：每次发之前入参变了 ⇒ 落盘那一份跟着换；收场 ⇒ 删。
    /// 一开工先摆「在做」那一格（那台可能很久才报第一格进度）；接回来的那一组先摆断开那一行。
    pub async fn go<C, CF, U, UF>(&self, call: C, wait_up: U)
    where
        C: Fn(serde_json::Value) -> CF,
        CF: std::future::Future<Output = Result<serde_json::Value, Rebuff>>,
        U: Fn() -> UF,
        UF: std::future::Future<Output = ()>,
    {
        self.emit(&if self.kept {
            Phase::Cut(batch_core::cut_line(&self.plan, &self.tick()))
        } else {
            Phase::Running
        });
        let sending = |args: serde_json::Value| {
            let changed = lock(&self.sent).as_ref() != Some(&args);
            if changed {
                *lock(&self.sent) = Some(args.clone());
                self.keep(true);
            }
            call(args)
        };
        batch_core::run(self, sending, wait_up).await;
        // 收场（成了 · 没成 · 取消都算）：上传那一组手上还攥着的本机那几份当场关掉。
        if let Some(p) = &self.leg {
            lock(&p.files).clear();
        }
        self.keep(false);
    }

    /// 交 Kotlin 落盘（`batch_keep {ticket, plan}`）：`plan` 是一串字，原样存、原样交回 [`start`]（`{kept: plan}`）；收场 ⇒ `plan: null`。
    /// 上传那一组不落盘：进程没了，本机那几份的描述符也没了，接不回来。
    fn keep(&self, on: bool) {
        if self.uploads() {
            return;
        }
        let plan = on.then(|| {
            let t = self.tick();
            let mut blob = serde_json::json!({
                "cmd": self.plan.cmd,
                "args": lock(&self.sent).clone(),
                "names": self.plan.names,
                "into": self.plan.into,
                "done": t.done,
                "total": t.total,
            });
            if let Some(p) = &self.leg {
                blob["outcomes"] = serde_json::to_value(&*lock(&p.outcomes)).unwrap_or_default();
            }
            blob.to_string()
        });
        let body = BatchKeep {
            ticket: self.ticket.clone(),
            plan,
        };
        (self.on_event)(
            self.h,
            "batch_keep",
            serde_json::to_string(&body).unwrap_or_default(),
        );
    }

    /// 一格进度（[`FilesBatch`] 帧）：手上那一项照显示形交（不是 UTF-8 的字节换成替代符）。
    pub fn progress(&self, f: &FilesBatch) {
        let t = Tick {
            done: f.done,
            total: f.total,
            bytes: f.bytes_done.zip(f.bytes_total),
        };
        let current = f
            .current
            .as_ref()
            .map(|c| String::from_utf8_lossy(c.bytes()).into_owned());
        *lock(&self.tick) = (t, current);
        self.emit(&Phase::Running);
    }

    /// 同名那一问答了（[`decided`] 那一形）· 本机那一份开好了（[`LocalOpened`]，下到本机那一组在等它）。回值 ＝ 真有人在等这一答。
    pub fn answer(&self, text: Option<&str>) -> bool {
        let opened = text.and_then(|t| serde_json::from_str::<LocalOpened>(t).ok());
        if let (Some(p), Some(got)) = (&self.leg, opened) {
            let for_key = match &got {
                LocalOpened::Fd { key, .. } | LocalOpened::Refused { key, .. } => key.clone(),
            };
            let tx = {
                let mut opening = lock(&p.opening);
                match opening.as_ref() {
                    Some((key, _)) if *key == for_key => opening.take().map(|(_, tx)| tx),
                    _ => None,
                }
            };
            let unsent = match tx {
                Some(tx) => match tx.send(got) {
                    Ok(()) => return true,
                    Err(got) => got,
                },
                None => got,
            };
            // 没人在等（撤了 · 不是这一项）：交来的描述符在这里关掉，不漏。
            if let LocalOpened::Fd { fd, .. } = unsent {
                drop(i32::try_from(fd).ok().and_then(crate::file_of));
            }
            return false;
        }
        let conflicts = std::mem::take(&mut *lock(&self.asking));
        let map = decided(conflicts.iter().map(|c| c.key.as_str()), text);
        lock(&self.answer)
            .take()
            .is_some_and(|tx| tx.send(map).is_ok())
    }

    fn emit(&self, phase: &Phase) {
        (self.on_event)(
            self.h,
            "batch",
            serde_json::to_string(&self.event(phase)).unwrap_or_default(),
        );
    }

    /// 下到本机 · 上传那两组：做完了几项（有结局的）· 其中成了几项。
    fn settled(&self) -> Option<(usize, usize)> {
        let p = self.leg.as_ref()?;
        let o = lock(&p.outcomes);
        let ok = o
            .iter()
            .flatten()
            .filter(|o| o.state == ItemState::Done)
            .count();
        Some((o.iter().flatten().count(), ok))
    }

    /// 交 Kotlin 的那一行（字全写好）。
    pub fn event(&self, phase: &Phase) -> BatchLine {
        let (t, current) = lock(&self.tick).clone();
        let (id, title, kept) = (self.id, batch_core::title_of(&self.plan), self.kept);
        let n = self.plan.names.len();
        match phase {
            Phase::Running => match (&self.leg, self.settled()) {
                // 下到本机：做完的项数连同手上那一项下到几成。
                (Some(p), Some((done, _))) => {
                    let part = lock(&p.part).clone();
                    BatchLine::Running {
                        id,
                        title,
                        kept,
                        frac: Some(
                            ((done as f32 + part.as_ref().map_or(0.0, |(_, f)| *f))
                                / n.max(1) as f32)
                                .min(1.0),
                        ),
                        current: part.map(|(name, _)| name),
                    }
                }
                _ => BatchLine::Running {
                    id,
                    title,
                    kept,
                    current,
                    frac: t.frac(),
                },
            },
            Phase::Asking => BatchLine::Asking {
                id,
                title,
                kept,
                conflicts: match PullArgs::of(&self.plan.args) {
                    Some(a) if self.plan.verb == Verb::Download => {
                        local_rows(&lock(&self.asking), &a.here)
                    }
                    _ => clash_rows(&lock(&self.asking)),
                },
                whole: batch_core::whole(&lock(&self.asking)),
                go: self.plan.verb.text(),
            },
            Phase::Cut(line) => BatchLine::Cut {
                id,
                title,
                kept,
                // 下到本机：完成几项 · 中断几项（没下完的连回来整份重下）。
                line: match self.settled() {
                    Some((done, ok)) => batch_core::cut_left_line(&self.plan, ok, n - done),
                    None => line.clone(),
                },
            },
            Phase::Ended(r) => {
                let failed = batch_core::failed_lines(&self.plan, r);
                BatchLine::Ended {
                    id,
                    title,
                    kept,
                    said: r.said.clone(),
                    failed_title: copy_core::copy_text(
                        "beFiles.batch.segBad",
                        &[("bad", &failed.len().to_string())],
                    ),
                    failed,
                    details: batch_core::copy_details(&self.plan, r),
                    // 上传那一组：本机那几份送过就关了，没有可再送的。
                    retry: !self.uploads() && batch_core::retry_plan(&self.plan, r).is_some(),
                    undo: batch_core::undo_plan(&self.plan, r).is_some(),
                }
            }
            Phase::Failed(f) => BatchLine::Failed {
                id,
                title,
                kept,
                said: f.said.clone(),
                // 只放下层原话：那一句在 `said`，［复制详情］拼一次。
                details: (!f.detail.trim().is_empty()).then(|| f.detail.clone()),
            },
            Phase::Dropped => BatchLine::Dropped { id, title, kept },
        }
    }
}

impl PhoneBoard {
    /// 交 Kotlin 一件本机那一侧的事（`batch_local`）。
    fn local(&self, ask: &LocalAsk) {
        (self.on_event)(
            self.h,
            "batch_local",
            serde_json::to_string(ask).unwrap_or_default(),
        );
    }

    /// 撤了（［停］）：下到本机那一组的那一圈当场停。
    fn halt(&self) -> Option<Arc<Halt>> {
        self.leg.as_ref().map(|p| p.halt.clone())
    }

    /// 一项有了结局 ⇒ 记下、落盘那一份跟着换（进程没了再开，做完的不重下）。
    fn settle(&self, i: usize, o: BatchOutcome) {
        if let Some(p) = &self.leg {
            if let Some(slot) = lock(&p.outcomes).get_mut(i) {
                *slot = Some(o);
            }
            *lock(&p.part) = None;
        }
        self.keep(true);
    }

    /// 向 Kotlin 要本机那一份（`batch_local {open}`），等它经 [`answer`] 回；撤了 ⇒ `Err(None)`，开不了 ⇒ 那一句 · 系统原话。
    async fn open(
        &self,
        p: &Leg,
        folder: &str,
        key: &str,
        name: &str,
        over: Option<String>,
    ) -> Result<std::fs::File, Option<(String, String)>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        *lock(&p.opening) = Some((key.to_string(), tx));
        self.local(&LocalAsk::Open {
            id: self.id,
            key: key.to_string(),
            folder: folder.to_string(),
            name: name.to_string(),
            over,
        });
        let got = tokio::select! {
            got = rx => got.ok(),
            () = p.halt.hit() => None,
        };
        lock(&p.opening).take();
        let said = || copy_core::copy_text("mobFiles.local.writeFailed", &[("path", name)]);
        match got {
            Some(LocalOpened::Fd { fd, .. }) => i32::try_from(fd)
                .ok()
                .and_then(crate::file_of)
                .ok_or_else(|| Some((said(), format!("fd {fd}")))),
            Some(LocalOpened::Refused { detail, .. }) => Err(Some((said(), detail))),
            None => {
                // 撤在开的路上：Kotlin 那一侧可能已经开了那一份 ⇒ 照删。
                self.local(&LocalAsk::Drop {
                    id: self.id,
                    key: key.to_string(),
                });
                Err(None)
            }
        }
    }

    /// 🔴 下到本机那一组「问一次」（[`batch_core::run`] 的 `ask`：入参带票，答过同名之后带 `decide`）——
    /// 本机有同名而还没答 ⇒ 照后端同名那一形拒（`exists` ＋ 同名清单，抽屉照画）；不然从第一项没结局的起逐项拉（`ask` 是逐块问那台的那一口）：
    /// 答了跳过 ⇒ 记跳过；开不了 · 拉不成 ⇒ 记失败（开了的那一份删）；断了 ⇒ 回「断了」（手上那一项删掉、连回来整份重下）；
    /// 撤了 ⇒ 手上那一项删掉、没轮到的记撤了。收场回一组的结局（结局句照 [`batch_core::said_of`]）。
    pub async fn pull_round<A: Ask<Err = String>>(
        &self,
        args: &serde_json::Value,
        ask: &A,
    ) -> Result<serde_json::Value, Rebuff> {
        let unreadable = |detail: String| Rebuff {
            failed: Failed {
                detail,
                ..Failed::local(copy_core::copy_text("reason.content.unparsable", &[]))
            },
            cut: false,
        };
        let (Some(p), Some(a)) = (&self.leg, PullArgs::of(args)) else {
            return Err(unreadable(args.to_string()));
        };
        let clashes = batch_core::local_clashes(&a.names(), &a.here, true);
        let decide: Option<BTreeMap<String, Decide>> = args
            .get("decide")
            .and_then(|d| serde_json::from_value(d.clone()).ok());
        let fresh = lock(&p.outcomes).iter().all(Option::is_none);
        if decide.is_none() && fresh && !clashes.is_empty() {
            return Err(Rebuff {
                failed: Failed {
                    code: batch_core::EXISTS.into(),
                    data: serde_json::to_value(Conflicts { conflicts: clashes }).ok(),
                    ..Failed::default()
                },
                cut: false,
            });
        }
        let one = |key: &str, state: ItemState| BatchOutcome::bare(key, state);
        // 保留两份起名要避开的：文件夹里已有的 · 这一组要落的 · 这一圈前面刚起的。
        let mut taken: Vec<String> = a.here.iter().cloned().chain(a.names()).collect();
        for (i, (path, name)) in a.items.iter().enumerate() {
            if lock(&p.outcomes).get(i).is_some_and(Option::is_some) {
                continue;
            }
            if p.halt.is() {
                break;
            }
            let key = i.to_string();
            let clash = clashes.iter().any(|c| c.key == key);
            let d = clash.then(|| decide.as_ref()?.get(&key).copied()).flatten();
            let (open_as, over) = match d {
                Some(Decide::Skip) => {
                    self.settle(i, one(&key, ItemState::Skipped));
                    continue;
                }
                Some(Decide::Overwrite) => (
                    name.clone(),
                    batch_core::taken_as(name, &a.here, true).map(str::to_string),
                ),
                Some(Decide::KeepBoth) => match batch_core::keep_both_name(name, &taken, true) {
                    Some(n) => {
                        taken.push(n.clone());
                        (n, None)
                    }
                    None => {
                        self.settle(
                            i,
                            BatchOutcome {
                                reason: Some(copy_core::copy_text("beFiles.batch.mintSpent", &[])),
                                ..one(&key, ItemState::Failed)
                            },
                        );
                        continue;
                    }
                },
                None => (name.clone(), None),
            };
            *lock(&p.part) = Some((name.clone(), 0.0));
            self.emit(&Phase::Running);
            let file = match self.open(p, &a.folder, &key, &open_as, over).await {
                Ok(f) => f,
                Err(Some((said, detail))) => {
                    self.settle(
                        i,
                        BatchOutcome {
                            reason: Some(said),
                            detail: Some(detail),
                            ..one(&key, ItemState::Failed)
                        },
                    );
                    continue;
                }
                Err(None) => break,
            };
            let mut moves = PartMoves {
                board: self,
                p,
                name,
            };
            let line =
                transfer::pull_with(ask, self.id, path.clone(), file, name, &mut moves).await;
            let got = reached(&line, p.halt.is(), |v| {
                serde_json::from_value::<cmd_wire::files::transfer::Pulled>(v).map(|p| p.bytes)
            });
            match got {
                Reached::Done(bytes) => self.settle(
                    i,
                    BatchOutcome {
                        bytes: Some(bytes),
                        ..one(&key, ItemState::Done)
                    },
                ),
                Reached::Failed(f) => {
                    self.local(&LocalAsk::Drop {
                        id: self.id,
                        key: key.clone(),
                    });
                    self.settle(
                        i,
                        BatchOutcome {
                            reason: Some(f.said),
                            detail: Some(f.detail),
                            ..one(&key, ItemState::Failed)
                        },
                    );
                }
                Reached::Cut => {
                    self.local(&LocalAsk::Drop { id: self.id, key });
                    *lock(&p.part) = None;
                    return Err(rebuff_of(
                        &self.plan.machine,
                        self.plan.cmd,
                        CallError::Disconnected,
                    ));
                }
                Reached::Stopped => {
                    self.local(&LocalAsk::Drop { id: self.id, key });
                    break;
                }
            }
        }
        let outcomes: Vec<BatchOutcome> = {
            let mut o = lock(&p.outcomes);
            for (i, slot) in o.iter_mut().enumerate() {
                if slot.is_none() {
                    *slot = Some(one(&i.to_string(), ItemState::Cancelled));
                }
            }
            o.iter().flatten().cloned().collect()
        };
        *lock(&p.part) = None;
        let said = batch_core::said_of(&self.plan.verb.text(), &outcomes, None);
        serde_json::to_value(BatchReply { outcomes, said }).map_err(|e| unreadable(e.to_string()))
    }
}

impl PhoneBoard {
    /// 🔴 上传那一组「问一次」（[`batch_core::run`] 的 `ask`：答过同名之后入参带 `decide`）—— 从第一项没结局的起：
    /// 还没送进暂存区 ⇒ 逐块送（断了 ⇒ 本机那一份倒回开头、回「断了」，连回来重送这一项）；送好了 ⇒ 提交（答了覆盖 · 保留两份 ⇒
    /// 带 `on_exists`，答了跳过 ⇒ 不交、记跳过）。提交回 `exists` ⇒ 这一项先放着，这一圈收尾照后端同名那一形拒（键换成项的序号），
    /// 答了再进这一圈：送好的不重送、只再提交。撤了 ⇒ 没轮到的记撤了。收场回一组的结局（结局句照 [`batch_core::said_of`]）。
    pub async fn put_round<A: Ask<Err = String>>(
        &self,
        args: &serde_json::Value,
        ask: &A,
    ) -> Result<serde_json::Value, Rebuff> {
        let unreadable = |detail: String| Rebuff {
            failed: Failed {
                detail,
                ..Failed::local(copy_core::copy_text("reason.content.unparsable", &[]))
            },
            cut: false,
        };
        let (Some(p), Some(a)) = (&self.leg, PutArgs::of(args)) else {
            return Err(unreadable(args.to_string()));
        };
        let decide: BTreeMap<String, Decide> = args
            .get("decide")
            .and_then(|d| serde_json::from_value(d.clone()).ok())
            .unwrap_or_default();
        let one = |key: &str, state: ItemState| BatchOutcome::bare(key, state);
        let failed = |key: &str, said: String, detail: String| BatchOutcome {
            reason: Some(said),
            detail: Some(detail),
            ..one(key, ItemState::Failed)
        };
        let mut clashes: Vec<Conflict> = Vec::new();
        for (i, name) in a.names.iter().enumerate() {
            if lock(&p.outcomes).get(i).is_some_and(Option::is_some) {
                continue;
            }
            if p.halt.is() {
                break;
            }
            let key = i.to_string();
            let staged = lock(&p.staged).get(i).cloned().flatten();
            let staged = match staged {
                Some(s) => s,
                None => match self.stage_one(p, i, name, ask).await {
                    Reached::Done(s) => {
                        if let Some(slot) = lock(&p.staged).get_mut(i) {
                            *slot = Some(s.clone());
                        }
                        s
                    }
                    Reached::Failed(f) => {
                        self.settle(i, failed(&key, f.said, f.detail));
                        continue;
                    }
                    Reached::Cut => {
                        *lock(&p.part) = None;
                        return Err(rebuff_of(
                            &self.plan.machine,
                            self.plan.cmd,
                            CallError::Disconnected,
                        ));
                    }
                    Reached::Stopped => break,
                },
            };
            let on_exists = match decide.get(&key) {
                Some(Decide::Skip) => {
                    self.settle(i, one(&key, ItemState::Skipped));
                    continue;
                }
                Some(Decide::Overwrite) => Some(OnExists::Overwrite),
                Some(Decide::KeepBoth) => Some(OnExists::KeepBoth),
                None => None,
            };
            let req = FilesCommitUploadReq {
                root: a.root.clone(),
                rel: WirePath(name.as_bytes().to_vec()),
                key: staged.key.clone(),
                on_exists,
                expect: Sha256Expect {
                    sha256: Sha256Hex(staged.sha256.clone()),
                },
                chunks: Some(staged.chunks),
                bytes: Some(staged.bytes),
                single: Some(true),
            };
            match ask.ask(&req).await {
                Ok(r) => self.settle(
                    i,
                    BatchOutcome {
                        bytes: Some(r.bytes),
                        path: Some(r.path),
                        ..one(&key, ItemState::Done)
                    },
                ),
                // 没成那一行（成了的那一形在上面 `Ok` 那一支；这里再见到「成了」⇒ 读不懂）。
                Err(line) => match reached(&line, p.halt.is(), Ok) {
                    Reached::Failed(f) if f.code == batch_core::EXISTS && on_exists.is_none() => {
                        let theirs = f
                            .data
                            .and_then(|d| serde_json::from_value::<Conflicts>(d).ok())
                            .map(|c| c.conflicts)
                            .unwrap_or_default();
                        // 一次提交只一项：那台的键换成这一项在组里的序号（答的时候照它认）。
                        clashes.extend(theirs.into_iter().map(|c| Conflict {
                            key: key.clone(),
                            ..c
                        }));
                    }
                    Reached::Failed(f) => self.settle(i, failed(&key, f.said, f.detail)),
                    Reached::Done(v) => self.settle(
                        i,
                        failed(
                            &key,
                            copy_core::copy_text("reason.content.unparsable", &[]),
                            v.to_string(),
                        ),
                    ),
                    Reached::Stopped => break,
                    Reached::Cut => {
                        return Err(rebuff_of(
                            &self.plan.machine,
                            self.plan.cmd,
                            CallError::Disconnected,
                        ));
                    }
                },
            }
        }
        if !clashes.is_empty() && !p.halt.is() {
            return Err(Rebuff {
                failed: Failed {
                    code: batch_core::EXISTS.into(),
                    data: serde_json::to_value(Conflicts { conflicts: clashes }).ok(),
                    ..Failed::default()
                },
                cut: false,
            });
        }
        let outcomes: Vec<BatchOutcome> = {
            let mut o = lock(&p.outcomes);
            for (i, slot) in o.iter_mut().enumerate() {
                if slot.is_none() {
                    *slot = Some(one(&i.to_string(), ItemState::Cancelled));
                }
            }
            o.iter().flatten().cloned().collect()
        };
        *lock(&p.part) = None;
        let said =
            batch_core::said_of(&self.plan.verb.text(), &outcomes, self.plan.into.as_deref());
        serde_json::to_value(BatchReply { outcomes, said }).map_err(|e| unreadable(e.to_string()))
    }

    /// 第 `i` 项送进那台的暂存区（新键）：送成了本机那一份关掉；断了 ⇒ 倒回开头留着（连回来重送）。
    async fn stage_one<A: Ask<Err = String>>(
        &self,
        p: &Leg,
        i: usize,
        name: &str,
        ask: &A,
    ) -> Reached<Staged> {
        let not_read = |detail: String| {
            Reached::Failed(Failed {
                detail,
                ..Failed::local(copy_core::copy_text(
                    "mobFiles.local.readFailed",
                    &[("name", name)],
                ))
            })
        };
        let Some(file) = lock(&p.files).get_mut(i).and_then(Option::take) else {
            return not_read(String::new());
        };
        *lock(&p.part) = Some((name.to_string(), 0.0));
        self.emit(&Phase::Running);
        let mut random = [0u8; 16];
        let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut random);
        let total = transfer::size_of(&file);
        let mut moves = PartMoves {
            board: self,
            p,
            name,
        };
        let line = transfer::stage_with(
            ask,
            self.id,
            chunk_core::key_of(random),
            (&file, total),
            name,
            &mut moves,
        )
        .await;
        match reached(&line, p.halt.is(), serde_json::from_value::<Staged>) {
            Reached::Cut => {
                use std::io::Seek as _;
                match (&file).rewind() {
                    Ok(()) => {
                        if let Some(slot) = lock(&p.files).get_mut(i) {
                            *slot = Some(file);
                        }
                        Reached::Cut
                    }
                    Err(e) => not_read(e.to_string()),
                }
            }
            other => other,
        }
    }
}

/// 手上那一项下到几成（每一块报一次 ⇒ 那一格跟着换）；撤了 ⇒ 下一块不问。
struct PartMoves<'a> {
    board: &'a PhoneBoard,
    p: &'a Leg,
    name: &'a str,
}

impl chunk_core::Watch for PartMoves<'_> {
    fn stopped(&self) -> bool {
        self.p.halt.is()
    }
    fn moved(&mut self, done: u64, total: Option<u64>) {
        if let Some(t) = total.filter(|t| *t > 0) {
            *lock(&self.p.part) = Some((self.name.to_string(), (done as f32 / t as f32).min(1.0)));
            self.board.emit(&Phase::Running);
        }
    }
}

impl Board for PhoneBoard {
    fn plan(&self) -> Plan {
        self.plan.clone()
    }

    fn ticket(&self) -> String {
        self.ticket.clone()
    }

    fn tick(&self) -> Tick {
        match self.settled() {
            Some((done, _)) => Tick {
                done: done as u64,
                total: self.plan.names.len() as u64,
                bytes: None,
            },
            None => lock(&self.tick).0,
        }
    }

    fn set(&self, phase: Phase) {
        match &phase {
            // 同名那一问由 [`Board::ask`] 带着那几项交（这一步先落、那几项还没摆上）。
            Phase::Asking => return,
            Phase::Ended(r) => *lock(&self.ended) = Some(r.clone()),
            // 断开时的完成数跟着落盘（进程没了再开，那一行照它写）。
            Phase::Cut(_) => self.keep(true),
            _ => {}
        }
        self.emit(&phase);
    }

    fn ask(
        &self,
        conflicts: Vec<Conflict>,
    ) -> impl std::future::Future<Output = Option<BTreeMap<String, Decide>>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        *lock(&self.asking) = conflicts;
        *lock(&self.answer) = Some(tx);
        self.emit(&Phase::Asking);
        async move { rx.await.ok().flatten() }
    }
}

/// 同名那一问的几行（抽屉照画）：键 · 名字 · 那一行的说明（核心写好）· 这一项能怎么答（那台给的，带字：[`batch_core::choices`]）。
fn clash_rows(conflicts: &[Conflict]) -> Vec<ClashRow> {
    conflicts
        .iter()
        .map(|c| ClashRow {
            key: c.key.clone(),
            name: String::from_utf8_lossy(c.name.bytes()).into_owned(),
            meta: batch_core::conflict_meta(c),
            choices: batch_core::choices(&c.answers),
            there: None,
        })
        .collect()
}

/// 本机同名那一问的几行（清单照 `batch_core::local_clashes`，不分大小写：手机的共享存储不分）：只有名字，
/// 不写大小 · 时刻那一行；带盘上撞的那一份叫什么。
fn local_rows(conflicts: &[Conflict], here: &[String]) -> Vec<ClashRow> {
    clash_rows(conflicts)
        .into_iter()
        .map(|r| ClashRow {
            there: batch_core::taken_as(&r.name, here, true).map(str::to_string),
            meta: String::new(),
            ..r
        })
        .collect()
}

/// 在做的 · 做完还留着（重试 · 撤销照它另起）的那几组，按编号。
fn boards() -> &'static Mutex<HashMap<i64, Arc<PhoneBoard>>> {
    static B: OnceLock<Mutex<HashMap<i64, Arc<PhoneBoard>>>> = OnceLock::new();
    B.get_or_init(Default::default)
}

/// 做完还留着几组（更早的那几组不再给重试 · 撤销）。
const KEPT: usize = 16;

fn board(id: i64) -> Option<Arc<PhoneBoard>> {
    lock(boards()).get(&id).cloned()
}

/// Kotlin 交的「要做什么」⇒ 一组的计划（入参在这里拼）。`machine` 写进断开那一行。读不动 · 那一组已经不在 ⇒ `None`。
///
/// - `{delete: {root, items: [{rel, name, dir}]}}`：删（目录整棵）；
/// - `{chmod: {root, items: [{rel, name}], mode}}`：改权限（八进制串）；
/// - `{copy: {from, names: [..], to}}`：复制到 `to`（公共根同桌面）；
/// - `{download: {folder, items: [{path, name}], here: [..]}}`：下到本机 `folder` 那一棵（`here` ＝ 那里已有的名字，同名照它问）；
/// - `{retry: id}` · `{undo: id}`：那一组没成的那几项再做一次 · 撤销那一组改的权限（撤销可能是几组：每个改之前的值一组，交第一组）。
pub fn plan_of(want: &serde_json::Value, machine: &str) -> Option<Vec<Plan>> {
    let o = want.as_object()?;
    let (k, v) = o.iter().next()?;
    let wire = |x: &serde_json::Value| serde_json::from_value::<WirePath>(x.clone()).ok();
    let root = || wire(v.get("root")?);
    // 删 · 改权限那几项：`{rel, name}` ⇒ (相对段, 名字)。
    let rows = || -> Option<Vec<(WirePath, String)>> {
        v.get("items")?
            .as_array()?
            .iter()
            .map(|i| {
                Some((
                    wire(i.get("rel")?)?,
                    i.get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or_default()
                        .to_string(),
                ))
            })
            .collect()
    };
    Some(match k.as_str() {
        "delete" => {
            let items = rows()?
                .into_iter()
                .zip(v.get("items")?.as_array()?)
                .map(|((rel, name), i)| {
                    (
                        rel,
                        name,
                        i.get("dir").and_then(|d| d.as_bool()) == Some(true),
                    )
                })
                .collect::<Vec<_>>();
            vec![batch_core::delete_plan(root()?, &items, machine)]
        }
        "chmod" => vec![batch_core::chmod_plan(
            root()?,
            &rows()?,
            v.get("mode")?.as_str()?,
            machine,
        )],
        "copy" => {
            let path = |k: &str| serde_json::from_value::<WirePath>(v.get(k)?.clone()).ok();
            let names: Vec<Vec<u8>> = v
                .get("names")?
                .as_array()?
                .iter()
                .map(|n| {
                    serde_json::from_value::<WirePath>(n.clone())
                        .ok()
                        .map(|p| p.0)
                })
                .collect::<Option<_>>()?;
            vec![copy_plan(&path("from")?.0, &names, &path("to")?.0, machine).ok()?]
        }
        "download" => {
            let a = PullArgs::of(v)?;
            vec![Plan {
                verb: Verb::Download,
                cmd: <cmd_wire::files::ReadChunkReq as Call>::NAME,
                args: serde_json::json!({
                    "items": a.items.iter().map(|(path, name)| serde_json::json!({ "path": path, "name": name })).collect::<Vec<_>>(),
                    "folder": a.folder,
                    "here": a.here,
                }),
                names: a.names(),
                into: None,
                machine: machine.to_string(),
            }]
        }
        "retry" | "undo" => {
            let b = board(v.as_i64()?)?;
            let ended = lock(&b.ended).clone()?;
            if k == "retry" {
                vec![batch_core::retry_plan(&b.plan, &ended)?]
            } else {
                batch_core::undo_plan(&b.plan, &ended)?
            }
        }
        _ => return None,
    })
}

/// 上传那一组：`{root, shown, items: [{name, fd}]}` ⇒ 计划（入参只留 `root` 与每项的名字，描述符不进入参）。读不动 ⇒ `None`。
pub fn upload_plan(v: &serde_json::Value, machine: &str) -> Option<Plan> {
    let a = PutArgs::of(v)?;
    Some(Plan {
        verb: Verb::Upload,
        cmd: <FilesCommitUploadReq as Call>::NAME,
        args: serde_json::json!({
            "root": a.root,
            "items": a.names.iter().map(|n| serde_json::json!({ "name": n })).collect::<Vec<_>>(),
        }),
        names: a.names,
        into: Some(v.get("shown")?.as_str()?.to_string()),
        machine: machine.to_string(),
    })
}

/// 改权限那一框：`{names: [..], modes: [权限位 | null]}`（逐项读回来的，`null` ＝ 那一项没读到）⇒ `{title, line, prefill}`
/// （字照 `batch_core::chmod_title` · `batch_core::mode_line`，桌面那一框同一份）。读不动 ⇒ 空串。
pub fn chmod_ask(want: &str) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(want) else {
        return String::new();
    };
    let names: Option<Vec<String>> = v
        .get("names")
        .and_then(|n| serde_json::from_value(n.clone()).ok());
    let modes: Option<Vec<Option<u32>>> = v
        .get("modes")
        .and_then(|m| serde_json::from_value(m.clone()).ok());
    let (Some(names), Some(modes)) = (names, modes) else {
        return String::new();
    };
    let batch_core::ModeLine { line, prefill } = batch_core::mode_line(&modes);
    serde_json::to_string(&cmd_wire::phone::ChmodAsk {
        title: batch_core::chmod_title(&names),
        line,
        prefill,
    })
    .unwrap_or_default()
}

/// 上传那一组每项的描述符 ⇒ 本机那几份（Kotlin `detachFd()` 交出的，此后归这里）；有一项读不出 ⇒ 读得出的也关掉、交空。
fn upload_files(v: &serde_json::Value) -> Vec<std::fs::File> {
    let fds: Vec<Option<i32>> = v
        .get("items")
        .and_then(|i| i.as_array())
        .map(|items| {
            items
                .iter()
                .map(|i| i.get("fd")?.as_i64().and_then(|fd| i32::try_from(fd).ok()))
                .collect()
        })
        .unwrap_or_default();
    let files: Vec<Option<std::fs::File>> = fds
        .into_iter()
        .map(|fd| fd.and_then(crate::file_of))
        .collect();
    if files.iter().any(Option::is_none) {
        return Vec::new();
    }
    files.into_iter().flatten().collect()
}

/// 问那台一次（带一个期限）：对端拒 ⇒ 码 · 那一句 · 详情 · `data`；流没通 · 到点 ⇒ 断了（同一张票再问）。
fn rebuff_of(machine: &str, cmd: &str, e: CallError) -> Rebuff {
    let cut = matches!(
        e,
        CallError::Disconnected | CallError::Timeout { .. } | CallError::Cancelled
    );
    if let CallError::Remote(failed) = e {
        return Rebuff { failed, cut: false };
    }
    // 别的没走通那几种：那一行的字照一问一答那一份（`reply_json`）。
    let line: serde_json::Value =
        serde_json::from_str(&resident::reply_json(0, machine, cmd, Err(e))).unwrap_or_default();
    let said = line
        .get("said")
        .and_then(|m| m.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| copy_core::offline(machine));
    Rebuff {
        failed: Failed {
            detail: line
                .get("detail")
                .and_then(|d| d.as_str())
                .unwrap_or_default()
                .to_string(),
            ..Failed::local(said)
        },
        cut,
    }
}

/// 起一组：回编号（进度 · 同名那一问 · 结局经 `on_event` 的 `batch` 那一种交，落盘那一份经 `batch_keep`）；
/// `{kept: plan}` ⇒ 接回落盘的那一组（同一张票再问）。这台不在 · 读不动 ⇒ 0。
pub fn start(h: i64, want: &str, on_event: OnEvent) -> i64 {
    let Ok(want) = serde_json::from_str::<serde_json::Value>(want) else {
        return 0;
    };
    // 上传那一组交来的描述符先收下（这台不在 · 读不动 · 对不上 ⇒ 随这一下当场关，不漏）。
    let files = want.get("upload").map(upload_files).unwrap_or_default();
    let Some(f) = resident::feed(h) else { return 0 };
    if let Some(kept) = want.get("kept").and_then(|k| k.as_str()) {
        let id = resident::next_call();
        return match PhoneBoard::resumed(id, h, kept, f.machine(), on_event) {
            Some(b) => launch(Arc::new(b)),
            None => 0,
        };
    }
    if let Some(v) = want.get("upload") {
        return match upload_plan(v, f.machine()) {
            Some(plan) if files.len() == plan.names.len() => launch(Arc::new(PhoneBoard::upload(
                resident::next_call(),
                h,
                plan,
                files,
                on_event,
            ))),
            _ => 0,
        };
    }
    let Some(plans) = plan_of(&want, f.machine()) else {
        return 0;
    };
    let mut first = 0;
    for plan in plans {
        let mut random = [0u8; 16];
        let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut random);
        let b = PhoneBoard::new(
            resident::next_call(),
            h,
            plan,
            chunk_core::key_of(random),
            on_event.clone(),
        );
        let id = launch(Arc::new(b));
        if first == 0 {
            first = id;
        }
    }
    first
}

/// 记下这一组（重试 · 撤销照它另起）、在运行时上跑起来（问那台走常驻流那一条）；回编号。
fn launch(b: Arc<PhoneBoard>) -> i64 {
    let (id, h) = (b.id, b.h);
    {
        let mut all = lock(boards());
        if all.len() >= KEPT {
            if let Some(old) = all.keys().min().copied() {
                all.remove(&old);
            }
        }
        all.insert(id, b.clone());
    }
    let busy = Busy::hold(h, b.on_event.clone());
    tokio::spawn(async move {
        let _busy = busy;
        let cmd = b.plan.cmd;
        // 等那台连回来（断开那一支）；下到本机那一组撤了也不再等。
        let wait_up = || {
            let halt = b.halt();
            async move {
                let up = async {
                    if let Some(f) = resident::feed(h) {
                        let far = tokio::time::Instant::now() + batch_core::BATCH_BUDGET;
                        let _ = f.client_by(far).await;
                    }
                };
                match halt {
                    Some(halt) => tokio::select! {
                        () = up => {},
                        () = halt.hit() => {},
                    },
                    None => up.await,
                }
            }
        };
        if let Some(halt) = b.halt() {
            // 下到本机 · 上传：「问那台」那一口是本机那一圈，逐块（与提交）问那台走常驻流那一条（每一问一个期限）。
            let ask = transfer::Halting {
                ask: transfer::over(h, b.id, PULL_CHUNK),
                halt,
                id: b.id,
            };
            let ask = &ask;
            let me = &b;
            if b.uploads() {
                b.go(
                    |args| async move { me.put_round(&args, ask).await },
                    wait_up,
                )
                .await;
            } else {
                b.go(
                    |args| async move { me.pull_round(&args, ask).await },
                    wait_up,
                )
                .await;
            }
            return;
        }
        b.go(
            |args| async move {
                let Some(f) = resident::feed(h) else {
                    return Err(rebuff_of("", cmd, CallError::Cancelled));
                };
                let deadline = tokio::time::Instant::now() + batch_core::BATCH_BUDGET;
                let got = match f.client_by(deadline).await {
                    Some(c) => c.call_until(cmd, args, deadline).await,
                    None => Err(CallError::Disconnected),
                };
                got.map(|v| v.unwrap_or_default())
                    .map_err(|e| rebuff_of(f.machine(), cmd, e))
            },
            wait_up,
        )
        .await;
    });
    id
}

/// 下到本机 · 上传那两组逐块（与提交）问那台，每一问等多久。
const PULL_CHUNK: std::time::Duration = std::time::Duration::from_secs(20);

/// 同名那一问的答（[`BatchAnswer`]：`{all: 答}` · `{each: {键: 答}}`；`null` · 读不动 ⇒ 取消）⇒ 每个键一格（`batch_core::answer_of`）。
pub fn decided<'a>(
    keys: impl IntoIterator<Item = &'a str>,
    text: Option<&str>,
) -> Option<BTreeMap<String, Decide>> {
    let answer = text.and_then(|t| serde_json::from_str::<BatchAnswer>(t).ok());
    let (all, each) = match &answer {
        Some(BatchAnswer::All(d)) => (Some(*d), None),
        Some(BatchAnswer::Each(m)) => (None, Some(m)),
        None => (None, None),
    };
    batch_core::answer_of(keys, all, each)
}

/// 核心跑的那几组的答（[`decided`] 那一形）；那一组不在 ⇒ `false`。
pub fn answer(id: i64, text: Option<&str>) -> bool {
    board(id).is_some_and(|b| b.answer(text))
}

/// 撤这一组（「停」）：同一张票发 `files-batch-stop`；那台做完手上那一项就停，剩下的回 `cancelled`。
/// 下到本机那一组：本机那一圈当场停（手上那一项删掉、没轮到的记撤了）；同名那一问摆着 ⇒ 当取消。
pub fn stop(id: i64) -> bool {
    let Some(b) = board(id) else { return false };
    if let Some(halt) = b.halt() {
        halt.set();
        if let Some(tx) = lock(&b.answer).take() {
            let _ = tx.send(None);
        }
        return true;
    }
    let Some(f) = resident::feed(b.h) else {
        return false;
    };
    let ticket = b.ticket.clone();
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
        if let Some(c) = f.client_by(deadline).await {
            let _ = c
                .call_until(
                    batch_core::CMD_STOP,
                    serde_json::json!({ "ticket": ticket }),
                    deadline,
                )
                .await;
        }
    });
    true
}

/// 流上来的一帧：是在做的某一组的进度（[`Frame::FilesBatch`]，按票）⇒ 这里接了、回 `true`（不交 Kotlin 的帧流）。
/// 先按字粗筛，再只切标签（`line` 帧带整条记录，不为它整行解），标签是 `files_batch` 的才照线上类型解；
/// 解不开的也不交 Kotlin（它不读这一种）。
pub fn took(line: &str) -> bool {
    const KIND: &str = "files_batch";
    if !line.contains(KIND) || cmd_wire::frame::kind_of(line).ok().as_deref() != Some(KIND) {
        return false;
    }
    if let Ok(Frame::FilesBatch(f)) =
        cmd_wire::frame::decode::<cmd_wire::sessions::record::Record>(line)
    {
        let hit = lock(boards())
            .values()
            .find(|b| b.ticket == f.ticket)
            .cloned();
        if let Some(b) = hit {
            b.progress(&f);
        }
    }
    true
}

/// 把 `from_dir` 底下的这几项复制进 `to_dir`（同名）：「复制到…」那一组（公共根照 `batch_core::copy_req` 算）。
fn copy_plan(
    from_dir: &[u8],
    names: &[Vec<u8>],
    to_dir: &[u8],
    machine: &str,
) -> Result<Plan, String> {
    let join = |d: &[u8], n: &[u8]| {
        let mut p = d.strip_suffix(b"/").unwrap_or(d).to_vec();
        p.push(b'/');
        p.extend_from_slice(n);
        p
    };
    let pairs: Vec<(Vec<u8>, Vec<u8>)> = names
        .iter()
        .map(|n| (join(from_dir, n), join(to_dir, n)))
        .collect();
    let req = batch_core::copy_req(&pairs)?;
    Ok(Plan {
        verb: Verb::Copy,
        cmd: <FilesCopyReq as Call>::NAME,
        args: serde_json::to_value(&req).map_err(|e| e.to_string())?,
        names: names
            .iter()
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .collect(),
        into: Some(String::from_utf8_lossy(to_dir).into_owned()),
        machine: machine.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 🔴 复制一组：同一个父目录 ⇒ 根是那个目录的上一级公共处；目标在别的分支 ⇒ 根是两边的公共上级，`from` / `to` 是根下相对段。
    #[test]
    fn a_copy_plan_roots_at_the_common_parent() {
        let p = copy_plan(
            b"/srv/a",
            &[b"x".to_vec(), b"d".to_vec()],
            b"/srv/a/sub",
            "devbox",
        )
        .unwrap();
        assert_eq!(
            p.args,
            serde_json::json!({"root": "/srv/a", "items": [{"from": "x", "to": "sub/x"}, {"from": "d", "to": "sub/d"}]})
        );
        assert_eq!(p.names, vec!["x", "d"]);
        assert_eq!(p.into.as_deref(), Some("/srv/a/sub"));
        let p = copy_plan(b"/srv/a/b", &[b"x".to_vec()], b"/srv/c/", "devbox").unwrap();
        assert_eq!(
            p.args,
            serde_json::json!({"root": "/srv", "items": [{"from": "a/b/x", "to": "c/x"}]})
        );
        let p = copy_plan(b"/a", &[b"x".to_vec()], b"/b", "devbox").unwrap();
        assert_eq!(
            p.args,
            serde_json::json!({"root": "/", "items": [{"from": "a/x", "to": "b/x"}]}),
            "只在根下相交"
        );
        let p = copy_plan(b"/w", &[b"d".to_vec()], b"/w/d", "devbox").unwrap();
        assert_eq!(
            p.args,
            serde_json::json!({"root": "/w", "items": [{"from": "d", "to": "d/d"}]}),
            "复制进它自己底下：根按上一级算"
        );
    }

    /// 🔴 一组没成：交 Kotlin 的那一句在 `said`，`details` 只放下层原话（不以那一句打头，按钮拼一次）；没有原话 ⇒ 缺。
    #[test]
    fn a_failed_group_hands_said_and_details_apart() {
        let p = copy_plan(b"/srv/a", &[b"x".to_vec()], b"/srv/b", "devbox").unwrap();
        let b = PhoneBoard::new(1, 1, p, "t".into(), Arc::new(|_, _, _| {}));
        let line = |f: Failed| serde_json::to_value(b.event(&Phase::Failed(f))).unwrap();
        let got = line(Failed {
            detail: "EACCES: permission denied".into(),
            ..Failed::local("复制没成".into())
        });
        assert_eq!(got["said"], "复制没成");
        assert_eq!(got["details"], "EACCES: permission denied");
        let bare = line(Failed::local("复制没成".into()));
        assert!(bare["details"].is_null(), "{bare}");
    }

    fn events() -> (OnEvent, Arc<Mutex<Vec<serde_json::Value>>>) {
        let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
        let s2 = seen.clone();
        let on: OnEvent = Arc::new(move |_, kind, body| {
            if kind == "batch" {
                lock(&s2).push(serde_json::from_str(&body).unwrap());
            }
        });
        (on, seen)
    }

    fn del(machine: &str) -> Plan {
        plan_of(
            &serde_json::json!({"delete": {"root": "/w", "items": [
                {"rel": "a.txt", "name": "a.txt"}, {"rel": {"b16": "2fff"}, "name": "d", "dir": true}]}}),
            machine,
        )
        .unwrap()
        .remove(0)
    }

    /// 删 · 改权限 · 复制：入参在核心里拼（Kotlin 只交要做什么）；目录那一项整棵删。
    #[test]
    fn the_wants_become_the_wire_args() {
        assert_eq!(
            del("devbox").args,
            serde_json::json!({"root": "/w", "items": [{"rel": "a.txt"}, {"rel": {"b16": "2fff"}, "recursive": true}]})
        );
        let c = plan_of(
            &serde_json::json!({"chmod": {"root": "/w", "items": [{"rel": "a", "name": "a"}], "mode": "644"}}),
            "devbox",
        )
        .unwrap()
        .remove(0);
        assert_eq!(
            c.args,
            serde_json::json!({"root": "/w", "items": [{"rel": "a"}], "mode": "644"})
        );
        assert_eq!(c.cmd, "files-chmod");
        let p = plan_of(
            &serde_json::json!({"copy": {"from": "/w/a", "names": ["x"], "to": "/w/b"}}),
            "devbox",
        )
        .unwrap()
        .remove(0);
        assert_eq!(
            p.args,
            serde_json::json!({"root": "/w", "items": [{"from": "a/x", "to": "b/x"}]})
        );
        assert!(plan_of(&serde_json::json!({"nope": {}}), "devbox").is_none());
        // 带上票（发出去的那一形）照后端的入参类型解得开。
        let ticketed = |p: &Plan| {
            let mut a = p.args.clone();
            a["ticket"] = "t-1".into();
            a
        };
        serde_json::from_value::<cmd_wire::files::FilesDeleteReq>(ticketed(&del("devbox")))
            .unwrap();
        serde_json::from_value::<cmd_wire::files::FilesChmodReq>(ticketed(&c)).unwrap();
        let mut answered = ticketed(&p);
        answered["decide"] = serde_json::json!({"0": "keep_both"});
        serde_json::from_value::<cmd_wire::files::FilesCopyReq>(answered).unwrap();
        serde_json::from_value::<cmd_wire::files::batch::FilesBatchStopReq>(
            serde_json::json!({"ticket": "t-1"}),
        )
        .unwrap();
    }

    fn reply(said: &str) -> serde_json::Value {
        serde_json::json!({"outcomes": [{"key": "0", "state": "done"}, {"key": "1", "state": "failed", "reason": "无权限"}], "said": said})
    }

    /// 🔴 带票发；回 `exists` ⇒ 交出 `asking`（每项那一行的字核心写好）、答了带 `decide` 同票再发；断了 ⇒ `cut` 那一行、连回来同票再问；
    /// 结局 ⇒ `ended` 带后端那一句与没成的那几行、给重试。
    #[tokio::test]
    async fn a_group_asks_once_waits_out_a_cut_and_keeps_its_ticket() {
        let (on, seen) = events();
        let b = Arc::new(PhoneBoard::new(7, 1, del("devbox"), "t-1".into(), on));
        let sent: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
        let (s2, b2) = (sent.clone(), b.clone());
        let answering = tokio::spawn(async move {
            for _ in 0..2000 {
                if lock(&b2.answer).is_some() {
                    assert!(b2.answer(Some(r#"{"all":"keep_both"}"#)));
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("等不到那一问");
        });
        batch_core::run(
            &*b,
            |args| {
                let n = {
                    let mut s = lock(&s2);
                    s.push(args);
                    s.len()
                };
                async move {
                    match n {
                        1 => Err(Rebuff {
                            failed: Failed { code: "exists".into(), said: "同名 1 项".into(), data: Some(serde_json::json!({"conflicts": [{"key": "0", "name": "a.txt", "kind": "file",
                                "size_text": "3 字节", "there": "file", "there_size_text": "1 字节", "answers": ["overwrite", "skip", "keep_both"]}]})), ..Failed::default() },
                            cut: false,
                        }),
                        2 => Err(rebuff_of("devbox", "files-delete", CallError::Disconnected)),
                        _ => Ok(reply("删除 2 项 · 完成 1 · 失败 ×1")),
                    }
                }
            },
            || async {},
        )
        .await;
        answering.await.unwrap();
        let sent = lock(&sent).clone();
        assert_eq!(sent.len(), 3);
        assert!(
            sent.iter().all(|a| a["ticket"] == "t-1"),
            "同一张票：{sent:?}"
        );
        assert_eq!(sent[0].get("decide"), None);
        assert_eq!(sent[1]["decide"], serde_json::json!({"0": "keep_both"}));
        assert_eq!(sent[2]["decide"], sent[1]["decide"], "断了再问照带那一答");
        let seen = lock(&seen).clone();
        let phases: Vec<&str> = seen.iter().map(|e| e["phase"].as_str().unwrap()).collect();
        assert_eq!(phases, ["asking", "running", "cut", "running", "ended"]);
        assert_eq!(seen[0]["conflicts"][0]["meta"], batch_core::conflict_meta(&serde_json::from_value(
            serde_json::json!({"key": "0", "name": "a.txt", "kind": "file", "size_text": "3 字节", "there": "file", "there_size_text": "1 字节", "answers": ["overwrite", "skip", "keep_both"]})).unwrap()));
        assert!(seen[2]["line"].as_str().unwrap().starts_with("devbox"));
        let end = &seen[4];
        assert_eq!(
            end["said"], "删除 2 项 · 完成 1 · 失败 ×1",
            "结局句照后端那一句"
        );
        assert_eq!(end["failed"].as_array().unwrap().len(), 1);
        assert_eq!(end["retry"], true);
        assert_eq!(end["undo"], false);
    }

    /// 🔴 上传那一组（生产那一形 [`PhoneBoard::upload`]）同别的组：本机那一圈交回一组的结局 ⇒ `batch_core::run` 落 `ended`（没有「开了哪几单」那一形）。
    #[tokio::test]
    async fn an_upload_group_ends_with_the_group_outcome() {
        let (on, seen) = events();
        let plan = upload_plan(
            &serde_json::json!({"root": "/w", "shown": "~/w", "items": [{"name": "a.txt", "fd": -1}]}),
            "devbox",
        )
        .unwrap();
        let b = PhoneBoard::upload(7, 1, plan, Vec::new(), on);
        let sent: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
        let s2 = sent.clone();
        batch_core::run(
            &b,
            |args| {
                lock(&s2).push(args);
                async { Ok(reply("上传 1 项 · 完成 1")) }
            },
            || async {},
        )
        .await;
        let sent = lock(&sent).clone();
        assert_eq!(sent.len(), 1);
        let seen = lock(&seen).clone();
        let phases: Vec<&str> = seen.iter().map(|e| e["phase"].as_str().unwrap()).collect();
        assert_eq!(phases, ["ended"]);
    }

    /// 🔴 一组的字只在核心里拼：手机 Kotlin 那几棵一个 `beFiles.batch.` 键都不取（正控：共用那一份里有）。
    #[test]
    fn kotlin_spells_no_batch_sentence() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut hits = Vec::new();
        let mut seen = 0usize;
        let mut stack = vec![src.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !matches!(
                        p.file_name().and_then(|n| n.to_str()),
                        Some("build" | ".gradle")
                    ) {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "kt")
                    && p.to_string_lossy().contains("/src/main/")
                {
                    seen += 1;
                    if std::fs::read_to_string(&p)
                        .unwrap_or_default()
                        .contains("beFiles.batch.")
                    {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
        assert!(seen > 50, "Kotlin 生产源码一份都没扫到 —— 本条在空转");
        assert!(hits.is_empty(), "Kotlin 里拼了一组的字：{hits:?}");
        let core = std::fs::read_to_string(src.join("../common/batch-core/src/lib.rs")).unwrap();
        assert!(
            core.contains("\"beFiles.batch.segBad\""),
            "正控：共用那一份取这几个键"
        );
    }

    /// Kotlin 生产源码里含 `needle` 的那几份（`build` · `.gradle` 不扫）＋ 扫到几份。
    fn kotlin_hits(needle: &str) -> (Vec<String>, usize) {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut hits, mut seen) = (Vec::new(), 0usize);
        let mut stack = vec![src];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !matches!(
                        p.file_name().and_then(|n| n.to_str()),
                        Some("build" | ".gradle")
                    ) {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "kt")
                    && p.to_string_lossy().contains("/src/main/")
                {
                    seen += 1;
                    if std::fs::read_to_string(&p)
                        .unwrap_or_default()
                        .contains(needle)
                    {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
        (hits, seen)
    }

    /// 🔴 点一行照菜单那一项走（灰着说它的 why）：Kotlin 不再自己兜「门不明」那一句。
    #[test]
    fn kotlin_spells_no_unlisted_gate() {
        let (hits, seen) = kotlin_hits("rsFilewinSource.gates.unlisted");
        assert!(seen > 50, "Kotlin 生产源码一份都没扫到 —— 本条在空转");
        assert!(hits.is_empty(), "Kotlin 里兜了门不明那一句：{hits:?}");
        let (pos, _) = kotlin_hits("vm.tapOf(");
        assert!(!pos.is_empty(), "正控：点一行那一处还在照核心的 tap 走");
    }

    /// 🔴 改权限那一框（几项名 ＋ 逐项权限位 ⇒ 标题 · 那一行 · 预填）由核心写：多选两项权限位不同 ⇒ mixed 那句、不预填。
    #[test]
    fn a_chmod_box_over_two_modes_says_mixed_and_leaves_it_blank() {
        let got: serde_json::Value =
            serde_json::from_str(&chmod_ask(r#"{"names":["a","b"],"modes":[420,493]}"#)).unwrap();
        assert_eq!(
            got["title"],
            copy_core::copy_text("rsFilewinSelect.label.chmodMany", &[("n", "2")])
        );
        assert_eq!(
            got["line"],
            copy_core::copy_text("rsFilewinWriteops.mode.mixed", &[])
        );
        assert!(got["prefill"].is_null());
        let one: serde_json::Value =
            serde_json::from_str(&chmod_ask(r#"{"names":["a"],"modes":[420]}"#)).unwrap();
        assert_eq!(one["prefill"], "644");
        let blind: serde_json::Value =
            serde_json::from_str(&chmod_ask(r#"{"names":["a"],"modes":[null]}"#)).unwrap();
        assert_eq!(
            blind["line"],
            copy_core::copy_text("rsFilewinWriteops.mode.unreadable", &[])
        );
        assert_eq!(chmod_ask("nope"), "");
    }

    /// 🔴 保留两份起的名也避开这一组里别的名字与前面刚起的名：文件夹有 a.txt，一组下 a.txt · a (2).txt ·
    /// a.txt，两个 a.txt 都答保留两份 ⇒ 起 a (3).txt · a (4).txt，a (2).txt 照原名落，不交给系统另起「(1)」。
    #[tokio::test]
    async fn a_keep_both_name_skips_names_in_the_same_group() {
        let dir = folder("keep-group");
        let (on, _seen, here, slot) = here_side(dir.clone(), &[]);
        let plan = plan_of(
            &serde_json::json!({"download": {"folder": dir.to_str().unwrap(), "here": ["a.txt"],
                "items": [{"path": "/w/a.txt", "name": "a.txt"}, {"path": "/w/a2", "name": "a (2).txt"},
                          {"path": "/w/a.txt", "name": "a.txt"}]}}),
            "devbox",
        )
        .unwrap()
        .remove(0);
        let b = Arc::new(PhoneBoard::new(9, 1, plan, "t".into(), on));
        *lock(&slot) = Some(b.clone());
        let b2 = b.clone();
        let answering = tokio::spawn(async move {
            for _ in 0..20_000 {
                if lock(&b2.answer).is_some() {
                    assert!(b2.answer(Some(r#"{"all":"keep_both"}"#)));
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("等不到那一问");
        });
        let there = There::of(&[("/w/a.txt", b"AAA"), ("/w/a2", b"BB")]);
        pull_go(b.clone(), Arc::new(there), false).await;
        answering.await.unwrap();
        let opened: Vec<String> = lock(&here.opens)
            .iter()
            .map(|(_, n, _)| n.clone())
            .collect();
        assert_eq!(opened, ["a (3).txt", "a (2).txt", "a (4).txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 🔴 冲突框整组那几颗由核心给：两行答不同 ⇒ `whole` 是两行给了的并起来，先后照核心（跳过 · 覆盖），Kotlin 不另并。
    #[test]
    fn the_whole_group_choices_come_with_the_asking_line() {
        let (on, _) = events();
        let b = PhoneBoard::new(3, 1, del("devbox"), "t".into(), on);
        *lock(&b.asking) = serde_json::from_value(serde_json::json!([
            {"key": "0", "name": "a", "kind": "file", "there": "file", "answers": ["overwrite"]},
            {"key": "1", "name": "b", "kind": "file", "there": "file", "answers": ["skip"]},
        ]))
        .unwrap();
        let line = serde_json::to_value(b.event(&Phase::Asking)).unwrap();
        let decides: Vec<&str> = line["whole"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["decide"].as_str().unwrap())
            .collect();
        assert_eq!(decides, ["skip", "overwrite"]);
    }

    /// 🔴 下到本机那一组是一组下载（命令照旧逐块读）。
    #[test]
    fn a_download_want_is_a_download_group() {
        let p = plan_of(
            &serde_json::json!({"download": {"folder": "content://t", "here": [], "items": [{"path": "/w/a", "name": "a"}]}}),
            "devbox",
        )
        .unwrap()
        .remove(0);
        assert_eq!(p.verb, Verb::Download);
        assert_eq!(p.cmd, <cmd_wire::files::ReadChunkReq as Call>::NAME);
    }

    /// 替身那台（下到本机那一组逐块问它）：每个路径一份内容；`cut_once` 里的路径头一回问就断；`hang` 里的一直不回。
    #[derive(Default)]
    struct There {
        files: HashMap<String, Vec<u8>>,
        cut_once: Mutex<Vec<String>>,
        hang: Vec<String>,
    }

    impl There {
        fn of(files: &[(&str, &[u8])]) -> Self {
            Self {
                files: files
                    .iter()
                    .map(|(p, b)| (p.to_string(), b.to_vec()))
                    .collect(),
                ..Self::default()
            }
        }
    }

    impl Ask for There {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            format!("{cmd}: {why}")
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            _body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            let r: cmd_wire::files::ReadChunkReq =
                serde_json::from_value(serde_json::to_value(req).unwrap()).unwrap();
            let path = String::from_utf8(r.path.0.clone()).unwrap();
            let cut = {
                let mut c = lock(&self.cut_once);
                let hit = c.iter().position(|p| *p == path);
                hit.map(|i| c.remove(i)).is_some()
            };
            if cut {
                return crate::transfer::typed::<C>(7, "devbox", Err(CallError::Disconnected));
            }
            if self.hang.contains(&path) {
                std::future::pending::<()>().await;
            }
            let body = self.files.get(&path).cloned().unwrap_or_default();
            let a = (r.offset as usize).min(body.len());
            let b = (a + r.len as usize).min(body.len());
            let reply = cmd_wire::files::ReadChunkReply {
                path: r.path,
                offset: r.offset,
                size: body.len() as u64,
                eof: b == body.len(),
                content: Vec::new(),
            };
            let back = body[a..b].to_vec();
            crate::transfer::typed::<C>(
                7,
                "devbox",
                Ok(serde_json::from_value(serde_json::to_value(reply).unwrap())
                    .map(|r| (r, Some(back)))),
            )
        }
    }

    /// Kotlin 那一侧的替身：收 `batch_local`，开 ⇒ 在 `dir` 里建那一份（盖 `over` 那一份 · 新建）、把描述符交回；删 ⇒ 删那一份。
    /// `refuse` 里的名字开不了。记下每一次开（键 · 名字 · 盖哪一份）与每一次删（键）。
    #[derive(Default)]
    struct Here {
        opens: Mutex<Vec<(String, String, Option<String>)>>,
        drops: Mutex<Vec<String>>,
        made: Mutex<HashMap<String, std::path::PathBuf>>,
    }

    fn here_side(
        dir: std::path::PathBuf,
        refuse: &'static [&'static str],
    ) -> (
        OnEvent,
        Arc<Mutex<Vec<(String, serde_json::Value)>>>,
        Arc<Here>,
        Arc<Mutex<Option<Arc<PhoneBoard>>>>,
    ) {
        let seen: Arc<Mutex<Vec<(String, serde_json::Value)>>> = Arc::default();
        let here = Arc::new(Here::default());
        let board: Arc<Mutex<Option<Arc<PhoneBoard>>>> = Arc::default();
        let (s2, h2, b2) = (seen.clone(), here.clone(), board.clone());
        let on: OnEvent = Arc::new(move |_, kind, body| {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            lock(&s2).push((kind.to_string(), v));
            if kind != "batch_local" {
                return;
            }
            match serde_json::from_str::<LocalAsk>(&body).unwrap() {
                LocalAsk::Open {
                    key, name, over, ..
                } => {
                    lock(&h2.opens).push((key.clone(), name.clone(), over.clone()));
                    let answer = if refuse.contains(&name.as_str()) {
                        LocalOpened::Refused {
                            key,
                            detail: "EACCES".into(),
                        }
                    } else {
                        let path = dir.join(over.unwrap_or(name));
                        let f = std::fs::File::create(&path).unwrap();
                        lock(&h2.made).insert(key.clone(), path);
                        LocalOpened::Fd { key, fd: fd_of(f) }
                    };
                    let b = lock(&b2).clone().unwrap();
                    // 回话在另一条线上到（Kotlin 那一侧在它自己的线程上开）。
                    std::thread::spawn(move || {
                        assert!(b.answer(Some(&serde_json::to_string(&answer).unwrap())))
                    });
                }
                LocalAsk::Drop { key, .. } => {
                    if let Some(p) = lock(&h2.made).remove(&key) {
                        let _ = std::fs::remove_file(p);
                    }
                    lock(&h2.drops).push(key);
                }
            }
        });
        (on, seen, here, board)
    }

    /// 替身交给核心的描述符（手机上是 Kotlin `detachFd()` 交来的那一个）；与 [`crate::file_of`] 一对：不是 unix ⇒ 没有这一说。
    #[cfg(unix)]
    fn fd_of(f: std::fs::File) -> i64 {
        use std::os::fd::IntoRawFd as _;
        i64::from(f.into_raw_fd())
    }
    #[cfg(not(unix))]
    fn fd_of(_: std::fs::File) -> i64 {
        -1
    }

    fn folder(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("pull-{tag}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn pull_plan(dir: &std::path::Path, here: &[&str]) -> Plan {
        plan_of(
            &serde_json::json!({"download": {"folder": dir.to_str().unwrap(), "here": here,
                "items": [{"path": "/w/a.txt", "name": "a.txt"}, {"path": "/w/b.md", "name": "b.md"}]}}),
            "devbox",
        )
        .expect("下到本机那一组读得懂")
        .remove(0)
    }

    /// 跑下到本机那一组（`batch_core::run` 那一圈，逐块问 `there`）；`wait_up` 不回 ⇒ 断了就停在那里（进程在这里被杀）。
    async fn pull_go(b: Arc<PhoneBoard>, there: Arc<There>, wait_up_never: bool) {
        let ask = Arc::new(crate::transfer::Halting {
            ask: ThereRef(there),
            halt: b.halt().unwrap(),
            id: b.id,
        });
        let b2 = b.clone();
        let call = move |args: serde_json::Value| {
            let (b3, ask) = (b2.clone(), ask.clone());
            async move { b3.pull_round(&args, &*ask).await }
        };
        if wait_up_never {
            b.go(call, std::future::pending::<()>).await;
        } else {
            b.go(call, || async {}).await;
        }
    }

    struct ThereRef(Arc<There>);

    impl Ask for ThereRef {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            self.0.misread(cmd, why)
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            self.0.ask_body(req, body).await
        }
    }

    fn of_phase(seen: &[(String, serde_json::Value)]) -> Vec<String> {
        seen.iter()
            .filter(|(k, _)| k == "batch")
            .map(|(_, v)| v["phase"].as_str().unwrap().to_string())
            .collect()
    }

    /// 🔴 下到本机那一组落盘、被杀了照落盘那一份接回：头一项拉完、第二项拉到一半断了（手上那一份删掉）、进程在等连回来时没了 ⇒
    /// 再开照那一串接回（同一张票），先摆断开那一行（完成 1 · 中断 1），只重拉第二项，收场两项都在本机。
    #[tokio::test]
    async fn a_download_group_picks_up_from_what_it_kept() {
        let dir = folder("resume");
        let there = There::of(&[("/w/a.txt", b"AAA"), ("/w/b.md", b"BBBB")]);
        lock(&there.cut_once).push("/w/b.md".into());
        let (on, seen, here, slot) = here_side(dir.clone(), &[]);
        let b = Arc::new(PhoneBoard::new(
            7,
            1,
            pull_plan(&dir, &[]),
            "t-1".into(),
            on,
        ));
        *lock(&slot) = Some(b.clone());
        let run = tokio::spawn(pull_go(b.clone(), Arc::new(there), true));
        // 按兜底时长等、不数让出次数：拉取经 tokio::fs 走阻塞线程池，慢机器上（快检只读那一段挂着 strace）两万次让出比它先用完
        for _ in guard_core::wall::rounds() {
            if of_phase(&lock(&seen)).iter().any(|p| p == "cut") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        run.abort();
        assert_eq!(*lock(&here.drops), ["1"], "断了 ⇒ 手上那一份删掉");
        let kept = lock(&seen)
            .iter()
            .rev()
            .find(|(k, _)| k == "batch_keep")
            .and_then(|(_, v)| v["plan"].as_str().map(str::to_string))
            .expect("落了盘");

        let (on, seen, here, slot) = here_side(dir.clone(), &[]);
        let r = Arc::new(PhoneBoard::resumed(8, 2, &kept, "devbox", on).expect("落盘那一份读得回"));
        *lock(&slot) = Some(r.clone());
        let there = There::of(&[("/w/a.txt", b"XXX"), ("/w/b.md", b"BBBB")]);
        pull_go(r.clone(), Arc::new(there), false).await;
        assert_eq!(
            *lock(&here.opens),
            [("1".to_string(), "b.md".to_string(), None)],
            "做完的那一项不重下"
        );
        let phases = of_phase(&lock(&seen));
        assert_eq!(phases.first().map(String::as_str), Some("cut"));
        assert_eq!(phases.last().map(String::as_str), Some("ended"));
        let shown = lock(&seen).clone();
        let first = &shown.iter().find(|(k, _)| k == "batch").unwrap().1;
        assert_eq!(
            first["line"],
            batch_core::cut_left_line(&r.plan, 1, 1),
            "完成 1 · 中断 1"
        );
        let end = lock(&r.ended).clone().unwrap();
        assert!(
            end.outcomes.iter().all(|o| o.state == ItemState::Done),
            "{end:?}"
        );
        assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"AAA");
        assert_eq!(std::fs::read(dir.join("b.md")).unwrap(), b"BBBB");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 🔴 本机同名问一次（抽屉那几行带盘上撞的那一份）：答了覆盖 ⇒ 开的时候盖那一份；没点的那一项照跳过；结局照后端那一形写。
    #[tokio::test]
    async fn a_local_clash_is_asked_once_and_its_answer_picks_what_to_open() {
        let dir = folder("clash");
        let (on, seen, here, slot) = here_side(dir.clone(), &[]);
        let b = Arc::new(PhoneBoard::new(
            7,
            1,
            pull_plan(&dir, &["A.TXT", "b.md"]),
            "t".into(),
            on,
        ));
        *lock(&slot) = Some(b.clone());
        let b2 = b.clone();
        let answering = tokio::spawn(async move {
            for _ in 0..20_000 {
                if lock(&b2.answer).is_some() {
                    assert!(b2.answer(Some(r#"{"each":{"0":"overwrite"}}"#)));
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("等不到那一问");
        });
        let there = There::of(&[("/w/a.txt", b"AAA"), ("/w/b.md", b"BBBB")]);
        pull_go(b.clone(), Arc::new(there), false).await;
        answering.await.unwrap();
        let shown = lock(&seen).clone();
        let ask = &shown
            .iter()
            .find(|(k, v)| k == "batch" && v["phase"] == "asking")
            .unwrap()
            .1;
        assert_eq!(ask["conflicts"][0]["there"], "A.TXT");
        assert_eq!(ask["conflicts"][1]["there"], "b.md");
        assert_eq!(ask["title"], "下载 2 项");
        assert_eq!(
            *lock(&here.opens),
            [(
                "0".to_string(),
                "a.txt".to_string(),
                Some("A.TXT".to_string())
            )]
        );
        let end = lock(&b.ended).clone().unwrap();
        assert_eq!(
            end.outcomes.iter().map(|o| o.state).collect::<Vec<_>>(),
            [ItemState::Done, ItemState::Skipped]
        );
        assert_eq!(
            end.said,
            batch_core::said_of(&Verb::Download.text(), &end.outcomes, None)
        );
        assert_eq!(std::fs::read(dir.join("A.TXT")).unwrap(), b"AAA");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 🔴 本机同名答了保留两份 ⇒ 核心起好「名 (2).ext」（跳过已占的）新建，不盖、不交给系统另起名。
    #[tokio::test]
    async fn a_local_keep_both_opens_the_name_the_core_minted() {
        let dir = folder("keep");
        let (on, _seen, here, slot) = here_side(dir.clone(), &[]);
        let mut plan = pull_plan(&dir, &["a.txt", "a (2).txt"]);
        plan.names.truncate(1);
        plan.args["items"].as_array_mut().unwrap().truncate(1);
        let b = Arc::new(PhoneBoard::new(8, 1, plan, "t".into(), on));
        *lock(&slot) = Some(b.clone());
        let b2 = b.clone();
        let answering = tokio::spawn(async move {
            for _ in 0..20_000 {
                if lock(&b2.answer).is_some() {
                    assert!(b2.answer(Some(r#"{"all":"keep_both"}"#)));
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("等不到那一问");
        });
        let there = There::of(&[("/w/a.txt", b"AAA")]);
        pull_go(b.clone(), Arc::new(there), false).await;
        answering.await.unwrap();
        assert_eq!(
            *lock(&here.opens),
            [("0".to_string(), "a (3).txt".to_string(), None)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 🔴 开不了的那一项记失败（那一句 · 系统原话进详情、给重试）；［停］⇒ 手上那一项删掉、没轮到的记撤了。
    #[tokio::test]
    async fn a_refused_open_fails_one_and_a_stop_cancels_the_rest() {
        let dir = folder("refuse");
        let (on, seen, here, slot) = here_side(dir.clone(), &["a.txt"]);
        let b = Arc::new(PhoneBoard::new(
            9300,
            1,
            pull_plan(&dir, &[]),
            "t".into(),
            on,
        ));
        *lock(&slot) = Some(b.clone());
        lock(boards()).insert(9300, b.clone());
        let there = There {
            hang: vec!["/w/b.md".into()],
            ..There::of(&[("/w/b.md", b"BBBB")])
        };
        let run = tokio::spawn(pull_go(b.clone(), Arc::new(there), false));
        // 按兜底时长等、不数让出次数（理由同上一条）
        for _ in guard_core::wall::rounds() {
            if lock(&here.opens).len() == 2 && lock(&here.made).contains_key("1") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        assert!(stop(9300), "那一组在");
        run.await.unwrap();
        lock(boards()).remove(&9300);
        assert_eq!(*lock(&here.drops), ["1"], "停了 ⇒ 手上那一份删掉");
        let end = lock(&b.ended).clone().unwrap();
        assert_eq!(
            end.outcomes.iter().map(|o| o.state).collect::<Vec<_>>(),
            [ItemState::Failed, ItemState::Cancelled]
        );
        let shown = lock(&seen).clone();
        let last = &shown.iter().rev().find(|(k, _)| k == "batch").unwrap().1;
        assert_eq!(last["phase"], "ended");
        assert_eq!(
            last["failed"],
            serde_json::json!([copy_core::copy_text(
                "rsFilewinProgress.detail.failedOne",
                &[
                    ("name", "a.txt"),
                    (
                        "why",
                        &copy_core::copy_text("mobFiles.local.writeFailed", &[("path", "a.txt")])
                    )
                ]
            )])
        );
        assert!(last["details"].as_str().unwrap().contains("EACCES"));
        assert_eq!(last["retry"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 🔴 同名那一问的答只在核心里认（[`answer`]）：整组一个答 · 逐项选、没点的照跳过 · 别的当取消。
    #[tokio::test]
    async fn one_clash_answer_decides_each_key() {
        let conflict = |k: &str| -> Conflict {
            serde_json::from_value(serde_json::json!({"key": k, "name": "a", "kind": "file", "there": "file", "answers": ["overwrite", "skip", "keep_both"]}))
                .unwrap()
        };
        let d = |v: &[(&str, Decide)]| {
            v.iter()
                .map(|(k, d)| (k.to_string(), *d))
                .collect::<BTreeMap<_, _>>()
        };
        let cases = [
            (
                Some(r#"{"all":"keep_both"}"#),
                Some(d(&[("0", Decide::KeepBoth), ("1", Decide::KeepBoth)])),
            ),
            (
                Some(r#"{"each":{"1":"overwrite"}}"#),
                Some(d(&[("0", Decide::Skip), ("1", Decide::Overwrite)])),
            ),
            (
                Some(r#"{"each":{}}"#),
                Some(d(&[("0", Decide::Skip), ("1", Decide::Skip)])),
            ),
            (None, None),
            (Some("{}"), None),
        ];
        for (n, (text, want)) in cases.into_iter().enumerate() {
            let id = 9100 + n as i64;
            let (on, _) = events();
            let b = Arc::new(PhoneBoard::new(id, 1, del("devbox"), "t".into(), on));
            lock(boards()).insert(id, b.clone());
            let asked = b.ask(vec![conflict("0"), conflict("1")]);
            assert!(answer(id, text), "{text:?}：有人在等这一答");
            lock(boards()).remove(&id);
            assert_eq!(asked.await, want, "{text:?}");
        }
    }

    /// 🔴 同名那一问的答只在核心里拆：手机 Kotlin 生产源里拆开一个答（`is` / `as` 到 `All` · `Each`）的只有交核心那一形（生成的编解码 `Generated.kt`）。
    #[test]
    fn kotlin_takes_a_clash_answer_apart_only_to_hand_it_over() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let marks = [
            "is All",
            "is Each",
            "is BatchAnswer.",
            "as BatchAnswer.",
            "as? BatchAnswer.",
        ];
        let mut hits = std::collections::BTreeSet::new();
        let mut stack = vec![src];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !matches!(
                        p.file_name().and_then(|n| n.to_str()),
                        Some("build" | ".gradle")
                    ) {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "kt")
                    && p.to_string_lossy().contains("/src/main/")
                {
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    // 记号后面得是个断点（`is All` 不算 `is Allow.No`）。
                    let whole = |m: &str| {
                        text.match_indices(m).any(|(i, _)| {
                            m.ends_with('.')
                                || !text[i + m.len()..]
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                        })
                    };
                    if marks.iter().any(|m| whole(m)) {
                        hits.insert(p.file_name().unwrap().to_string_lossy().into_owned());
                    }
                }
            }
        }
        assert_eq!(
            hits,
            std::collections::BTreeSet::from(["Generated.kt".to_string()]),
            "只许交核心那一形拆（它也得在：正控）"
        );
    }

    /// 🔴 `files_batch` 帧按票进那一组的进度（`running` 带手上那一项 · 几成），不交 Kotlin 的帧流；别的帧照交。
    #[test]
    fn a_batch_frame_goes_to_its_ticket_not_to_kotlin() {
        let (on, seen) = events();
        let b = Arc::new(PhoneBoard::new(
            9001,
            1,
            del("devbox"),
            "t-frame".into(),
            on,
        ));
        lock(boards()).insert(9001, b);
        // 样本由线上类型的序列化器造（后端发的就是这一形）。
        let frame = |ticket: &str, done: u64, current: Option<&[u8]>| {
            let f: Frame = Frame::FilesBatch(FilesBatch {
                ticket: ticket.into(),
                done,
                total: 4,
                current: current.map(WirePath::from),
                bytes_done: None,
                bytes_total: None,
                left_text: None,
                dress: None,
            });
            serde_json::to_string(&f).unwrap()
        };
        assert!(took(&frame("t-frame", 1, Some(b"a.txt"))));
        assert!(took(&frame("t-nobody", 1, None)), "没人认的票也不交 Kotlin");
        // 手上那一项不是 UTF-8（线上是 `{"b16": …}`）⇒ 照显示形交。
        assert!(took(&frame("t-frame", 2, Some(b"b\xff"))));
        // 标签不在行首也认；标签对、格解不开 ⇒ 也不交 Kotlin，进度不动。
        assert!(took(
            r#"{"ticket":"t-frame","kind":"files_batch","done":3,"total":4}"#
        ));
        assert!(took(r#"{"kind":"files_batch","ticket":"t-frame"}"#));
        // 别的帧里带着 `files_batch` 这几个字也照交。
        assert!(!took(r#"{"kind":"line","sid":"s","files_batch":1}"#));
        assert!(!took(
            r#"{"kind":"session_left","sid":"s","files_batch":1}"#
        ));
        lock(boards()).remove(&9001);
        let seen = lock(&seen).clone();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0]["current"], "a.txt");
        assert_eq!(seen[0]["frac"], 0.25);
        assert_eq!(seen[1]["current"], "b\u{fffd}");
        assert_eq!(seen[1]["frac"], 0.5);
        assert_eq!(seen[2]["frac"], 0.75);
    }

    /// 两种事都收（`batch` · `batch_keep`），照到达先后。
    fn kinds() -> (OnEvent, Arc<Mutex<Vec<(String, serde_json::Value)>>>) {
        let seen: Arc<Mutex<Vec<(String, serde_json::Value)>>> = Arc::default();
        let s2 = seen.clone();
        let on: OnEvent = Arc::new(move |_, kind, body| {
            lock(&s2).push((kind.to_string(), serde_json::from_str(&body).unwrap()));
        });
        (on, seen)
    }

    fn of_kind(seen: &[(String, serde_json::Value)], kind: &str) -> Vec<serde_json::Value> {
        seen.iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, v)| v.clone())
            .collect()
    }

    /// 🔴 一开工卡就在：那台还没回（删一棵大目录那一问可能几分钟不报一格进度）⇒ 屏上已经是「在做」那一格，不等第一格进度。
    #[tokio::test]
    async fn a_group_shows_running_before_the_first_reply() {
        let (on, seen) = events();
        let b = Arc::new(PhoneBoard::new(7, 1, del("devbox"), "t-1".into(), on));
        let b2 = b.clone();
        let run = tokio::spawn(async move {
            b2.go(
                |_args| std::future::pending::<Result<serde_json::Value, Rebuff>>(),
                || async {},
            )
            .await;
        });
        for _ in 0..2000 {
            if !lock(&seen).is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        run.abort();
        let seen = lock(&seen).clone();
        let first = seen.first().expect("那台没回之前一格都没交：屏上没有卡");
        assert_eq!(first["phase"], "running", "{seen:?}");
        assert_eq!(first["id"], 7);
        assert!(
            first["frac"].is_null(),
            "还没有一格进度 ⇒ 不写几成：{first}"
        );
    }

    /// 🔴 一组落盘的那一份 ＝ 最后发出去的入参（带票 · 带答过的 `decide`）＋ 断开时的完成数：开始时写、答了重写、断开重写、收场删；
    /// 进程没了再开 ⇒ 照那一份接回来：先摆「其余待核」那一行（完成数照落盘的），再问的入参逐字节等于落盘那一份，收场删掉。
    #[tokio::test]
    async fn a_kept_group_asks_again_with_the_bytes_it_kept() {
        let (on, seen) = kinds();
        let b = Arc::new(PhoneBoard::new(7, 1, del("devbox"), "t-1".into(), on));
        let b2 = b.clone();
        let run = tokio::spawn(async move {
            let n = Arc::new(Mutex::new(0usize));
            let b3 = b2.clone();
            b2.go(
                move |_args| {
                    let k = {
                        let mut n = lock(&n);
                        *n += 1;
                        *n
                    };
                    let b4 = b3.clone();
                    async move {
                        match k {
                            1 => Err(Rebuff {
                                failed: Failed { code: "exists".into(), said: "同名 1 项".into(), data: Some(serde_json::json!({"conflicts": [{"key": "0", "name": "a.txt", "kind": "file", "there": "file",
                                    "answers": ["overwrite", "skip", "keep_both"]}]})), ..Failed::default() },
                                cut: false,
                            }),
                            _ => {
                                b4.progress(&FilesBatch {
                                    ticket: "t-1".into(),
                                    done: 1,
                                    total: 2,
                                    current: None,
                                    bytes_done: None,
                                    bytes_total: None,
                                    left_text: None,
                                    dress: None,
                                });
                                Err(rebuff_of("devbox", "files-delete", CallError::Disconnected))
                            }
                        }
                    }
                },
                // 那台一直不回来：进程在这里被杀。
                std::future::pending::<()>,
            )
            .await;
        });
        for _ in 0..2000 {
            if lock(&b.answer).is_some() {
                assert!(b.answer(Some(r#"{"all":"keep_both"}"#)));
            }
            if of_kind(&lock(&seen), "batch")
                .iter()
                .any(|e| e["phase"] == "cut")
            {
                break;
            }
            tokio::task::yield_now().await;
        }
        run.abort();
        let keeps = of_kind(&lock(&seen), "batch_keep");
        assert_eq!(keeps.len(), 3, "开始 · 答了 · 断开各写一次：{keeps:?}");
        assert!(keeps.iter().all(|k| k["ticket"] == "t-1"));
        let blob = |k: &serde_json::Value| -> serde_json::Value {
            serde_json::from_str(k["plan"].as_str().expect("落盘那一份是一串字")).unwrap()
        };
        assert_eq!(blob(&keeps[0])["args"].get("decide"), None);
        assert_eq!(
            blob(&keeps[1])["args"]["decide"],
            serde_json::json!({"0": "keep_both"})
        );
        let kept = keeps[2]["plan"].as_str().unwrap().to_string();

        // 再开：只有落盘那一份。
        let (on, seen) = kinds();
        let r = Arc::new(PhoneBoard::resumed(8, 2, &kept, "devbox", on).expect("落盘那一份读得回"));
        let sent: Arc<Mutex<Vec<String>>> = Arc::default();
        let s2 = sent.clone();
        r.go(
            move |args| {
                lock(&s2).push(serde_json::to_string(&args).unwrap());
                async { Ok(reply("删除 2 项 · 完成 1 · 失败 ×1")) }
            },
            || async {},
        )
        .await;
        let sent = lock(&sent).clone();
        let want =
            serde_json::to_string(&blob(&serde_json::json!({ "plan": kept }))["args"]).unwrap();
        assert_eq!(sent, [want], "再问那一问的入参逐字节等于落盘那一份");
        assert!(kept.contains(&sent[0]), "落盘那一串里原样有这一份：{kept}");
        let seen = lock(&seen).clone();
        let shown = of_kind(&seen, "batch");
        let phases: Vec<&str> = shown.iter().map(|e| e["phase"].as_str().unwrap()).collect();
        assert_eq!(phases, ["cut", "ended"]);
        assert_eq!(
            shown[0]["line"],
            "devbox 连接已断开 · 删除 2 项 · 完成 1 · 其余待核"
        );
        assert!(
            shown.iter().all(|e| e["kept"] == true && e["id"] == 8),
            "接回来的那一组带记号：{shown:?}"
        );
        assert_eq!(
            of_kind(&seen, "batch_keep"),
            [serde_json::json!({"ticket": "t-1", "plan": null})],
            "入参没变不重写；收场删"
        );
        assert!(
            PhoneBoard::resumed(
                9,
                2,
                "{\"cmd\":\"files-nope\"}",
                "devbox",
                Arc::new(|_, _, _| {})
            )
            .is_none(),
            "认不出的那一份不接"
        );
    }

    /// 替身那台（上传那一组）：收块；提交那一问头一回回 `exists`（带同名清单，键是那台的 `0`），之后照收。
    /// `cut` ⇒ 送块那一问回回都断（连回来也一样）。
    #[derive(Default)]
    struct Shelf {
        chunks: Mutex<usize>,
        commits: Mutex<Vec<cmd_wire::files::FilesCommitUploadReq>>,
        cut: bool,
        /// 收到第几块时断一回（之后照收）。
        cut_once_at: Mutex<Option<usize>>,
        /// 收到的每一块：哪份暂存件 · 第几块。
        seqs: Mutex<Vec<(String, u64)>>,
    }

    impl Ask for Shelf {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            format!("{cmd}: {why}")
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            let v = serde_json::to_value(req).unwrap();
            if self.cut {
                return crate::transfer::typed::<C>(7, "devbox", Err(CallError::Disconnected));
            }
            let reply = if C::NAME == "files-stage-chunk" {
                let r: cmd_wire::files::FilesStageChunkReq = serde_json::from_value(v).unwrap();
                let cut_now = {
                    let mut at = lock(&self.cut_once_at);
                    let now = *at == Some(*lock(&self.chunks));
                    if now {
                        *at = None;
                    }
                    now
                };
                if cut_now {
                    return crate::transfer::typed::<C>(7, "devbox", Err(CallError::Disconnected));
                }
                lock(&self.seqs).push((r.key, r.seq));
                *lock(&self.chunks) += 1;
                serde_json::json!({ "bytes": body.expect("送块那一问带体").len() })
            } else {
                assert_eq!(C::NAME, "files-commit-upload");
                let r: cmd_wire::files::FilesCommitUploadReq = serde_json::from_value(v).unwrap();
                let first = {
                    let mut c = lock(&self.commits);
                    c.push(r.clone());
                    c.len() == 1
                };
                if first {
                    return crate::transfer::typed::<C>(
                        7,
                        "devbox",
                        Err(CallError::Remote(Failed {
                            code: "exists".into(),
                            said: "同名 1 项".into(),
                            detail: "d".into(),
                            // 那台的键是它那一问里的序号（一次只一项）；组里认的是项在组里的序号。
                            data: Some(
                                serde_json::json!({"conflicts": [{"key": "9", "name": "up.bin",
                                "kind": "file", "there": "file", "answers": ["overwrite", "keep_both"]}]}),
                            ),
                        })),
                    );
                }
                serde_json::json!({ "path": "/w/up.bin", "bytes": r.bytes })
            };
            crate::transfer::typed::<C>(
                7,
                "devbox",
                Ok(serde_json::from_value(reply).map(|r| (r, None))),
            )
        }
    }

    /// 上传那一组：`/w` 底下一份 `up.bin`（本机那一份是 `body`），答 `answer`；交回那一组与替身那台。
    async fn upload_go(
        tag: &str,
        body: &[u8],
        answer: &'static str,
    ) -> (
        Arc<PhoneBoard>,
        Arc<Shelf>,
        Vec<(String, serde_json::Value)>,
    ) {
        upload_to(tag, body, Some(answer), Shelf::default()).await
    }

    async fn upload_to(
        tag: &str,
        body: &[u8],
        answer: Option<&'static str>,
        shelf: Shelf,
    ) -> (
        Arc<PhoneBoard>,
        Arc<Shelf>,
        Vec<(String, serde_json::Value)>,
    ) {
        let dir = folder(tag);
        let src = dir.join("up.bin");
        std::fs::write(&src, body).unwrap();
        let file = std::fs::File::open(&src).unwrap();
        let (on, seen) = kinds();
        let plan = upload_plan(
            &serde_json::json!({"root": "/w", "shown": "~/w", "items": [{"name": "up.bin"}]}),
            "devbox",
        )
        .expect("上传那一组读得懂");
        let b = Arc::new(PhoneBoard::upload(7, 1, plan, vec![file], on));
        let shelf = Arc::new(shelf);
        let b2 = b.clone();
        let answering = tokio::spawn(async move {
            let Some(answer) = answer else { return };
            for _ in 0..20_000 {
                if lock(&b2.answer).is_some() {
                    assert!(b2.answer(Some(answer)));
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("等不到那一问");
        });
        let ask = Arc::new(crate::transfer::Halting {
            ask: ShelfRef(shelf.clone()),
            halt: b.halt().unwrap(),
            id: b.id,
        });
        let b3 = b.clone();
        b.go(
            move |args| {
                let (b4, ask) = (b3.clone(), ask.clone());
                async move { b4.put_round(&args, &*ask).await }
            },
            || async {},
        )
        .await;
        answering.await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let seen = lock(&seen).clone();
        (b, shelf, seen)
    }

    struct ShelfRef(Arc<Shelf>);

    impl Ask for ShelfRef {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            self.0.misread(cmd, why)
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            self.0.ask_body(req, body).await
        }
    }

    /// 🔴 一组 upload：替身那台第一次提交回 `exists` ⇒ 交出一次问答；答覆盖 ⇒ 第二次提交带 `on_exists: overwrite`、
    /// 同一份暂存件，`files-stage-chunk` 只发一轮；结局 `ended`、那一项做成、不给重试，不落盘。
    #[tokio::test]
    async fn an_upload_group_asks_once_on_a_clash_and_never_resends_the_chunks() {
        let body: Vec<u8> = (0..chunk_core::CHUNK + 7)
            .map(|i| (i % 199) as u8)
            .collect();
        let (b, shelf, seen) = upload_go("up-over", &body, r#"{"all":"overwrite"}"#).await;
        assert_eq!(*lock(&shelf.chunks), 2, "块只送一轮");
        let commits = lock(&shelf.commits).clone();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].on_exists, None, "头一回不说同名怎么办（那台问）");
        assert_eq!(
            commits[1].on_exists,
            Some(cmd_wire::files::batch::OnExists::Overwrite)
        );
        assert_eq!(commits[0].key, commits[1].key, "同一份暂存件");
        assert_eq!(commits[1].bytes, Some(body.len() as u64));
        assert_eq!(commits[1].single, Some(true));
        let shown = of_kind(&seen, "batch");
        let asks: Vec<_> = shown.iter().filter(|e| e["phase"] == "asking").collect();
        assert_eq!(asks.len(), 1, "只问一次：{shown:?}");
        assert_eq!(asks[0]["conflicts"][0]["key"], "0");
        assert_eq!(asks[0]["title"], batch_core::title_of(&b.plan));
        let end = shown.last().unwrap();
        assert_eq!(end["phase"], "ended", "{shown:?}");
        assert_eq!(end["retry"], false, "描述符送过就关了：不给重试");
        let ended = lock(&b.ended).clone().unwrap();
        assert_eq!(
            ended.outcomes.iter().map(|o| o.state).collect::<Vec<_>>(),
            [ItemState::Done]
        );
        assert!(of_kind(&seen, "batch_keep").is_empty(), "上传那一组不落盘");
    }

    /// 🔴 送块回回都断、断到不再等 ⇒ 一组没成，本机那一份当场关掉（不留到这一组被挤出表才关）。
    #[tokio::test]
    async fn an_upload_that_never_gets_through_lets_go_of_the_local_file() {
        let shelf = Shelf {
            cut: true,
            ..Shelf::default()
        };
        let (b, _, seen) = upload_to("up-cut", b"abc", None, shelf).await;
        let shown = of_kind(&seen, "batch");
        assert_eq!(shown.last().unwrap()["phase"], "failed", "{shown:?}");
        let p = b.leg.as_ref().unwrap();
        assert!(
            lock(&p.files).iter().all(Option::is_none),
            "本机那一份还攥着"
        );
    }

    /// 🔴 送块途中断了一回 ⇒ 接上之后那一份从头重送（新的暂存件、从第 0 块起），断之前送过的不接着送。
    #[tokio::test]
    async fn an_upload_cut_midway_resends_from_the_first_chunk() {
        let body: Vec<u8> = (0..chunk_core::CHUNK * 2 + 3)
            .map(|i| (i % 197) as u8)
            .collect();
        let shelf = Shelf {
            cut_once_at: Mutex::new(Some(1)),
            ..Shelf::default()
        };
        let (_, shelf, _) =
            upload_to("up-resend", &body, Some(r#"{"all":"overwrite"}"#), shelf).await;
        let seqs = lock(&shelf.seqs).clone();
        let got: Vec<u64> = seqs.iter().map(|(_, s)| *s).collect();
        assert_eq!(got, [0, 0, 1, 2], "断了从头重送：{seqs:?}");
        assert_ne!(seqs[0].0, seqs[1].0, "重送是另一份暂存件");
        let commits = lock(&shelf.commits).clone();
        assert!(
            commits.iter().all(|c| c.key == seqs[1].0),
            "提交的是重送那一份"
        );
    }

    /// 🔴 撞了同名答跳过 ⇒ 不再提交，那一项记跳过。
    #[tokio::test]
    async fn an_upload_clash_answered_skip_commits_nothing_more() {
        let (b, shelf, _) = upload_go("up-skip", b"abc", r#"{"all":"skip"}"#).await;
        assert_eq!(lock(&shelf.commits).len(), 1);
        assert_eq!(*lock(&shelf.chunks), 1);
        let ended = lock(&b.ended).clone().unwrap();
        assert_eq!(
            ended.outcomes.iter().map(|o| o.state).collect::<Vec<_>>(),
            [ItemState::Skipped]
        );
    }
}
