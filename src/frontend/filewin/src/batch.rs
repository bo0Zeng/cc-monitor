//! **一组一条命令**在窗口里的那一层：复制到另一栏 · 复制为 · 删除 · 改权限 · 搬到另一台（上传 · 下载 · 复制到另一台，[`super::transfer`]）。
//!
//! 一组的全过程（带票发 · 同名问一次 · 断了等那台连回同票再问 · 结局）与它的字都在本机后端（`files-batch-run`）；窗口只剩：
//! 铸票（一组一张 UUID）· 交那一组（[`go`]：哪台 ＋ 照请求类型拼的入参）· 订本机后端的 `files-batch/<票>`、照帧摆（进度 · 剩多久 ·
//! `dress` 的标题 · 断开那一行 · 同名那一问）· 同名的答交 `files-batch-answer` · 撤交 `files-batch-stop` · 结局照回包 `BatchRun` 摆。
//! 看板（[`BatchBoard`]）egui 那条线程画、tokio 那条写；冲突框（[`ask_ui`]）只画帧里那一问。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use cmd_wire::failed::Failed;
use cmd_wire::files::batch::{
    BatchAsk, BatchDress, BatchJob, BatchRun, Decide, FilesBatchAnswerReq, FilesBatchRunReq,
    FilesBatchStopReq,
};
use copy_core::copy_text;

/// 交一组那一问一回等多久（到点 ⇒ 同一张票再问、不算断：本机后端那一组照跑，同票再问等它做完）。
pub const RUN_BUDGET: std::time::Duration = std::time::Duration::from_secs(600);

/// 窗口到本机后端那一跳断了再问最多几次（每次都先等本机连回来）。
pub const CUTS_MAX: usize = 8;

/// 用户点的是哪一样（窗口自己的那一下：图标 · 关窗那一问按族排 · 落地后重不重列这一栏）。字与判定都不在这里。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Delete,
    Chmod,
    Upload,
    Download,
}

/// 一组的进度（`files_batch` 帧那几格）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub done: u64,
    pub total: u64,
    pub bytes: Option<(u64, u64)>,
}

impl Tick {
    /// 走到几成：报了字节就照字节，不然照项数；说不出 ⇒ `None`。
    pub fn frac(&self) -> Option<f32> {
        match self.bytes {
            Some((d, t)) if t > 0 => Some(d as f32 / t as f32),
            _ if self.total > 0 => Some(self.done as f32 / self.total as f32),
            _ => None,
        }
    }
}

/// 这一组此刻在哪一步。
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// 交出去了，本机后端在跑（断开 · 同名那一问照帧里的 `dress`）。
    Running,
    /// 本机后端回了这一组的结局（成 · 失败 · 同名那一问取消都在回包里）。
    Ended(BatchRun),
    /// 交不进本机后端（它拒了 · 断了太多回）：那一份失败。
    Refused(Failed),
}

type Hand<T> = Option<Arc<dyn Fn(T) + Send + Sync>>;

struct Desk {
    job: BatchJob,
    kind: Kind,
    ticket: String,
    phase: Phase,
    tick: Tick,
    /// 还要多久（本机后端写好的那一句，帧里的 `left_text`；说不出 ⇒ `None`）。
    left: Option<String>,
    /// 帧里最近那一格的 `dress`。
    dress: Option<BatchDress>,
    /// 逐项选展开着吗 · 逐项选点了哪几颗。
    each: bool,
    picks: BTreeMap<String, Decide>,
    stopper: Hand<()>,
    answerer: Hand<(FilesBatchAnswerReq, u64)>,
    stopping: bool,
    /// 窗口看着的那台（「重试」照它找标签页）。
    at: Option<super::source::Origin>,
    /// 来过几格帧（交了答之后有没有来过新帧）。
    frames: u64,
    /// 交过几回答（每回一个号，交答那一手拿着它回来认是不是最近那一回）。
    answers: u64,
    /// 最近交出去的那一问（第几回 · 交时来过几格帧 · 那一问）：没送到 · 没收下时摆回去。
    sent: Option<(u64, u64, BatchAsk)>,
    /// 交答没送到时通道那一句（摆回去的那一问底下画；下一格帧来了就收）。
    notice: Option<String>,
}

/// 一组在窗口上的样子（UI 线程画、tokio 那条写）。
#[derive(Clone)]
pub struct BatchBoard {
    inner: Arc<Mutex<Desk>>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl BatchBoard {
    /// 新的一组：铸一张票。
    pub fn new(job: BatchJob, kind: Kind) -> BatchBoard {
        BatchBoard {
            inner: Arc::new(Mutex::new(Desk {
                job,
                kind,
                ticket: uuid::Uuid::new_v4().to_string(),
                phase: Phase::Running,
                tick: Tick::default(),
                left: None,
                dress: None,
                each: false,
                picks: BTreeMap::new(),
                stopper: None,
                answerer: None,
                stopping: false,
                at: None,
                frames: 0,
                answers: 0,
                sent: None,
                notice: None,
            })),
            ctx: Arc::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Desk> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn attach(&self, ctx: Option<egui::Context>) {
        *self.ctx.lock().unwrap_or_else(|p| p.into_inner()) = ctx;
    }

    fn poke(&self) {
        if let Some(c) = self.ctx.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            c.request_repaint();
        }
    }

    pub fn ticket(&self) -> String {
        self.lock().ticket.clone()
    }

    pub fn job(&self) -> BatchJob {
        self.lock().job.clone()
    }

    pub fn kind(&self) -> Kind {
        self.lock().kind
    }

    pub fn phase(&self) -> Phase {
        self.lock().phase.clone()
    }

    pub fn tick(&self) -> Tick {
        self.lock().tick
    }

    /// 同名那一问摆着吗（还在跑、帧里带着那一问）。
    pub fn is_asking(&self) -> bool {
        let d = self.lock();
        d.phase == Phase::Running && d.dress.as_ref().is_some_and(|x| x.ask.is_some())
    }

    /// 同名那一问（帧里那一份）。
    pub fn asking(&self) -> Option<BatchAsk> {
        let d = self.lock();
        (d.phase == Phase::Running)
            .then(|| d.dress.as_ref().and_then(|x| x.ask.clone()))
            .flatten()
    }

    /// 断开那一行（帧里那一句；连回来就缺）。
    pub fn cut(&self) -> Option<String> {
        let d = self.lock();
        (d.phase == Phase::Running)
            .then(|| d.dress.as_ref().and_then(|x| x.cut.clone()))
            .flatten()
    }

    /// 落一步（[`go`] 走它；截图台架也用它摆出那几态）。
    pub(crate) fn set(&self, phase: Phase) {
        self.lock().phase = phase;
        self.poke();
    }

    /// 帧来了一格（订阅那一侧调）：进度 · 剩多久 · `dress` 照抄。
    pub fn frame(&self, f: cmd_wire::frame::FilesBatch) {
        {
            let mut d = self.lock();
            d.tick = Tick {
                done: f.done,
                total: f.total,
                bytes: f.bytes_done.zip(f.bytes_total),
            };
            d.left = f.left_text;
            d.frames += 1;
            d.notice = None;
            if f.dress.as_ref().is_none_or(|x| x.ask.is_none()) {
                d.each = false;
                d.picks.clear();
            }
            if f.dress.is_some() {
                d.dress = f.dress;
            }
        }
        self.poke();
    }

    /// 还要多久（最后一格带的那一句）。
    pub fn left(&self) -> Option<String> {
        self.lock().left.clone()
    }

    /// 冲突框上答了：`all` ＝ 整组那一颗（`None` ＝ 取消）；`each` ⇒ 交逐项的答（没点的那几项本机后端照跳过）。
    /// 回值 ＝ 真的交了。交了就先收起那一问（下一格帧照本机后端此刻的样子）。
    pub fn answer(&self, all: Option<Decide>, each: bool) -> bool {
        let (f, req) = {
            let mut d = self.lock();
            let Some(ask) = d.dress.as_mut().and_then(|x| x.ask.take()) else {
                return false;
            };
            d.answers += 1;
            d.sent = Some((d.answers, d.frames, ask));
            d.notice = None;
            let req = FilesBatchAnswerReq {
                ticket: d.ticket.clone(),
                answer: if each { None } else { all },
                picks: each.then(|| d.picks.clone()),
            };
            d.each = false;
            d.picks.clear();
            (d.answerer.clone(), (req, d.answers))
        };
        self.poke();
        match f {
            Some(f) => {
                f(req);
                true
            }
            None => false,
        }
    }

    /// 交的答没送到（`why` ＝ 通道那一句）· 本机后端没收下（`None`）⇒ 那一问摆回去：交出之后没来过新帧、还在跑才摆
    /// （来过新帧 ⇒ 那一格就是本机后端此刻的样子）。
    pub(crate) fn unsent(&self, nth: u64, why: Option<String>) {
        {
            let mut d = self.lock();
            // 只认最近交的那一回；交出之后来过新帧 · 落了地 · 点了停（停把那一问当取消收走）⇒ 不摆。
            if d.sent.as_ref().is_none_or(|(n, ..)| *n != nth) {
                return;
            }
            let Some((_, at, ask)) = d.sent.take() else {
                return;
            };
            if at != d.frames || d.phase != Phase::Running || d.stopping {
                return;
            }
            let Some(x) = d.dress.as_mut() else {
                return;
            };
            x.ask = Some(ask);
            d.notice = why;
        }
        self.poke();
    }

    fn downgrade(&self) -> WeakBoard {
        WeakBoard {
            inner: Arc::downgrade(&self.inner),
            ctx: self.ctx.clone(),
        }
    }

    /// 逐项选展开 / 收起。
    pub fn each(&self, on: bool) {
        self.lock().each = on;
        self.poke();
    }

    /// 逐项选那一格点了一下。
    pub fn pick(&self, key: &str, d: Decide) {
        self.lock().picks.insert(key.to_string(), d);
    }

    /// 装撤的那一手（起跑那一侧装）。
    pub fn set_stopper(&self, f: Arc<dyn Fn(()) + Send + Sync>) {
        self.lock().stopper = Some(f);
    }

    /// 装交答的那一手（起跑那一侧装）。
    pub fn set_answerer(&self, f: Arc<dyn Fn((FilesBatchAnswerReq, u64)) + Send + Sync>) {
        self.lock().answerer = Some(f);
    }

    /// 撤这一组（「停」那颗）：回值 ＝ 真的发了。
    pub fn stop(&self) -> bool {
        let f = {
            let mut d = self.lock();
            if d.phase != Phase::Running || d.stopping {
                return false;
            }
            d.stopping = true;
            d.stopper.clone()
        };
        match f {
            Some(f) => {
                f(());
                true
            }
            None => false,
        }
    }

    pub fn stopping(&self) -> bool {
        self.lock().stopping
    }

    /// 记下窗口看着的那台（[`go`] 起跑时记；截图台架摆结局那几态也用它）。
    pub(crate) fn set_at(&self, at: super::source::Origin) {
        self.lock().at = Some(at);
    }

    /// 窗口看着的那台（还没起跑 ⇒ `None`）。
    pub fn at(&self) -> Option<super::source::Origin> {
        self.lock().at.clone()
    }

    /// 一行的标题：本机后端写好的那一句（结局的回包 · 帧里的 `dress`；还没来 ⇒ 空串）。
    pub fn title(&self) -> String {
        let d = self.lock();
        match &d.phase {
            Phase::Ended(r) => r.title.clone(),
            _ => d
                .dress
                .as_ref()
                .map(|x| x.title.clone())
                .unwrap_or_default(),
        }
    }
}

/// 看板的弱引用（交答那一手装在看板里，回头摆回那一问时不让看板自己攥住自己）。
#[derive(Clone)]
struct WeakBoard {
    inner: std::sync::Weak<Mutex<Desk>>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl WeakBoard {
    fn upgrade(&self) -> Option<BatchBoard> {
        Some(BatchBoard {
            inner: self.inner.upgrade()?,
            ctx: self.ctx.clone(),
        })
    }
}

/// 起一组（UI 线程调，[`go`] 扔给 tokio）。
pub fn spawn(
    h: &tokio::runtime::Handle,
    line: super::source::Line,
    at: super::source::Origin,
    board: BatchBoard,
) {
    h.spawn(go(line, at, board));
}

/// 做一组到落地：订本机后端的进度、装撤与交答的那两手、交 `files-batch-run`。`at` ＝ 窗口看着的那台（「重试」照它找标签页）。
/// 窗口到本机后端那一跳断了 ⇒ 等本机连回来、同一张票再问（本机后端回同一份结局，不重做）。要在 tokio 运行时里调。
pub async fn go(line: super::source::Line, at: super::source::Origin, board: BatchBoard) {
    let here = super::source::Origin::local();
    let ticket = board.ticket();
    board.set_at(at);
    let rt = tokio::runtime::Handle::current();
    {
        let (line, here, ticket, rt) = (line.clone(), here.clone(), ticket.clone(), rt.clone());
        board.set_stopper(Arc::new(move |()| {
            let (line, here) = (line.clone(), here.clone());
            let req = FilesBatchStopReq {
                ticket: ticket.clone(),
            };
            rt.spawn(async move {
                if let Err(f) =
                    super::source::ask_typed(&line, &here, &req, super::writeops::WRITE_BUDGET)
                        .await
                {
                    tracing::warn!("files-batch-stop not delivered: {}", f.said);
                }
            });
        }));
    }
    {
        let (line, here, rt, weak) = (line.clone(), here.clone(), rt.clone(), board.downgrade());
        board.set_answerer(Arc::new(move |(req, nth)| {
            let (line, here) = (line.clone(), here.clone());
            let weak = weak.clone();
            rt.spawn(async move {
                // 没送到 · 没收下 ⇒ 那一问摆回去（本机后端还在等答，不会再推帧把它摆回来）。
                let back = match super::source::ask_typed(
                    &line,
                    &here,
                    &req,
                    super::writeops::WRITE_BUDGET,
                )
                .await
                {
                    Ok(r) if r.taken => return,
                    Ok(_) => None,
                    Err(f) => {
                        tracing::warn!("files-batch-answer not delivered: {}", f.said);
                        Some(f.said)
                    }
                };
                if let Some(b) = weak.upgrade() {
                    b.unsent(nth, back);
                }
            });
        }));
    }
    // 订阅当场上管道（先于下面交的那一组），读格的那一圈另起任务。
    let watcher = {
        let board = board.clone();
        let kind = format!("{}{ticket}", filewin_contract::FILES_BATCH_KIND_PREFIX);
        rt.spawn(super::source::watch_cells(&line, &here, &kind, move |v| {
            match serde_json::from_value::<cmd_wire::frame::FilesBatch>(v) {
                Ok(f) => board.frame(f),
                Err(e) => tracing::warn!("files_batch cell unreadable: {e}"),
            }
        }))
    };
    let req = FilesBatchRunReq {
        ticket,
        job: board.job(),
    };
    let end = settle(
        || super::source::ask_cut(&line, &here, &req, RUN_BUDGET),
        || super::source::link_up(&line, &here),
    )
    .await;
    board.set(end);
    watcher.abort();
}

/// 交一组那一圈：`ask` 问一回（每回同一份入参 ⇒ 同一张票），`up` 等本机连回来。
/// 断了 ⇒ 等连回、再问，最多 [`CUTS_MAX`] 回，再断 ⇒ 落那一份失败；到点（[`RUN_BUDGET`]）⇒ 同票再问，不计数。
pub async fn settle<A, AF, U, UF>(mut ask: A, mut up: U) -> Phase
where
    A: FnMut() -> AF,
    AF: std::future::Future<Output = Result<BatchRun, super::source::Rebuff>>,
    U: FnMut() -> UF,
    UF: std::future::Future<Output = ()>,
{
    let mut cuts = 0;
    loop {
        match ask().await {
            Ok(run) => return Phase::Ended(run),
            // 到点不算断：本机后端那一组还在跑（被撤的只是这一问），同票再问、不等连回、不计数。
            Err(r) if r.overrun => {}
            Err(r) if r.cut && cuts < CUTS_MAX => {
                cuts += 1;
                up().await;
            }
            Err(r) => return Phase::Refused(r.failed),
        }
    }
}

/// 画冲突框（有一组在问时）：标题 · `同名 3 项` · 清单（名字 ｜ 说明那一行）·［逐项选］· 整组那几颗（取消在最前，跳过是缺省）。
/// 逐项选展开 ⇒ 每行那几颗 ·［取消］［动作本身］。字全是帧里那一问的。
pub fn ask_ui(ui: &mut egui::Ui, board: &BatchBoard) {
    let Some(ask) = board.asking() else {
        return;
    };
    let (each, picks, notice) = {
        let d = board.lock();
        (d.each, d.picks.clone(), d.notice.clone())
    };
    let mut toggle = false;
    let body = |ui: &mut egui::Ui| {
        ui.label(egui::RichText::new(&ask.count).color(super::theme::palette(ui.ctx()).text2));
        if let Some(n) = &notice {
            ui.label(egui::RichText::new(n).color(super::theme::palette(ui.ctx()).error_text));
        }
        ui.add_space(6.0);
        if each {
            for r in &ask.rows {
                ui.horizontal(|ui| {
                    ui.label(&r.name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let now = picks.get(&r.key).copied().unwrap_or(Decide::Skip);
                        for o in r.choices.iter().rev() {
                            if ui.selectable_label(now == o.decide, &o.pick).clicked() {
                                board.pick(&r.key, o.decide);
                            }
                        }
                    });
                });
            }
        } else {
            let rows: Vec<super::kit::ListRow> = ask.rows.iter().map(ask_row).collect();
            super::kit::list_box(ui, &rows, None);
        }
        ui.add_space(6.0);
        if ui
            .selectable_label(each, copy_text("rsFilewinBatch.btn.each", &[]))
            .clicked()
        {
            toggle = true;
        }
    };
    use super::kit::Btn;
    let cancel = copy_text("kit.dialog.cancel", &[]);
    if each {
        let hit = super::kit::dialog(
            ui.ctx(),
            "filewin-batch-ask",
            &ask.title,
            body,
            &[(cancel, Btn::Plain), (ask.act.clone(), Btn::Primary)],
            1,
            0,
        );
        if toggle {
            board.each(false);
        } else if let Some(k) = hit {
            if k == 1 {
                board.answer(None, true);
            } else {
                board.answer(None, false);
            }
        }
        return;
    }
    let mut answers: Vec<(Option<Decide>, String, Btn)> = vec![(None, cancel, Btn::Plain)];
    for o in &ask.whole {
        let btn = match o.decide {
            Decide::Skip => Btn::Primary,
            Decide::KeepBoth => Btn::Plain,
            Decide::Overwrite => Btn::Danger,
        };
        answers.push((Some(o.decide), o.label.clone(), btn));
    }
    let buttons: Vec<(String, Btn)> = answers.iter().map(|(_, t, b)| (t.clone(), *b)).collect();
    let hit = super::kit::dialog(
        ui.ctx(),
        "filewin-batch-ask",
        &ask.title,
        body,
        &buttons,
        DEFAULT_ANSWER.min(buttons.len() - 1),
        0,
    );
    if toggle {
        board.each(true);
        return;
    }
    if let Some(k) = hit {
        board.answer(answers.get(k).and_then(|(d, ..)| *d), false);
    }
}

/// 冲突框打开时焦点落在哪一颗：「跳过同名」（不毁东西的那一个）。
pub const DEFAULT_ANSWER: usize = 1;

/// 冲突框清单的一行：名字 ｜ 本机后端写好的说明那一行。
pub fn ask_row(r: &cmd_wire::files::batch::AskRow) -> super::kit::ListRow {
    super::kit::ListRow {
        icon: if r.dir {
            egui_phosphor::regular::FOLDER
        } else {
            egui_phosphor::regular::FILE
        },
        name: r.name.clone(),
        meta: r.meta.clone(),
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/filewin/batch_tests.rs"]
mod tests;
