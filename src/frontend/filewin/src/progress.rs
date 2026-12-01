//! 窗口底部那张「进度」表：**一趟一行**（上传一摞 · 下载 · 机器上复制 · 复制到另一台 · 解压 · 算大小 · 删除），
//! 各自独立、可同时几趟、互不清掉。
//!
//! - 住**窗口那一级**：所有标签页与两栏共用一份（[`super::workspace::Workspace`] 交给每个目录视图同一个 [`Progress`]）。
//!   关掉一个还有一趟在跑的标签页 ⇒ 那一趟照跑，结局照样落在这张表上（每一趟的状态住它自己那块看板里，不住标签页上）。
//! - 每一趟一块**自己的**看板（`BatchBoard` · `SizeBoard` · …，开一趟就新建一块）—— 一类只有一块的话，
//!   第二趟起来会把第一趟的取消、进度与结局一起清掉。
//! - 表里每一行的字、进度、按钮全从那一块看板的读数现算（[`Job::view`]），这里不记第二份；剩多久是本机后端写好的那一句。
//! - 停得了停不了：一组（上传 · 下载 · 复制到另一台也是）撤是 `files-batch-stop`；解压 · 算大小是那台后端的阻塞档，
//!   它在握手时说了哪几条撤不动（`Offer::withdraw`）⇒「停」灰着、悬停说那台撤不动。
//! - 有失败 ⇒ 表自动展开，状态栏「进度」上一个红点；收起后红点留着，直到人自己再点开看过。已完成的只留最近 50 行。

use std::sync::{Arc, Mutex};

use copy_core::copy_text;

use super::batch::BatchBoard;
use super::batch::{Kind, Phase};
use super::extract::ExtractBoard;
use super::size::SizeBoard;
use super::trip::{End, Landing};
use cmd_wire::files::batch::BatchEnd;

/// 已完成的行最多留几行（更早的自动清掉）。
pub const KEEP_FINISHED: usize = 50;

/// 一趟是什么、它那块看板在哪。
#[derive(Clone)]
pub enum Trip {
    /// 一组一条命令（复制为 · 复制到另一栏 · 删除 · 改权限 · 上传 · 下载 · 复制到另一台）：那块看板带着票、进度、冲突框与结局。
    Batch {
        board: BatchBoard,
        icon: &'static str,
    },
    /// 算大小。
    Size { board: SizeBoard, name: String },
    /// 解压到这里。
    Extract { board: ExtractBoard, name: String },
}

impl Trip {
    /// 这一趟开头那一问摆着吗（同名冲突 · 解压撞名）。
    pub fn is_asking(&self) -> bool {
        match self {
            Trip::Batch { board, .. } => board.is_asking(),
            Trip::Extract { board, .. } => board.is_asking(),
            Trip::Size { .. } => false,
        }
    }

    /// 画这一趟开头那一问（模态；没在问 ⇒ 什么都不画）。挂在开它的那个标签页上画。
    pub fn ask_ui(&self, ui: &mut egui::Ui) {
        match self {
            Trip::Batch { board, .. } => super::batch::ask_ui(ui, board),
            Trip::Extract { board, .. } => board.ui(ui),
            Trip::Size { .. } => {}
        }
    }
}

/// 一行此刻的状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

/// 一行上那颗按钮按下去做什么。
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// 停这一趟。
    Stop(u64),
    /// 一组里没成的那几项另起一组（回包里现成的那一组，换一张新票）：`at` ＝ 窗口看着的那台（同原来那一组）。
    RetryBatch {
        job: cmd_wire::files::batch::BatchJob,
        kind: Kind,
        icon: &'static str,
        at: super::source::Origin,
    },
}

/// 一行画成什么（全从看板读数现算，判据与界面看同一份）。
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub state: State,
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    /// `None` ＝ 不画进度条；`Some(None)` ＝ 不确定进度；`Some(Some(f))` ＝ 走到几成。
    pub frac: Option<Option<f32>>,
    /// 右边那一格（已传 / 共 · 约多久 · 结束的时刻）。
    pub nums: String,
    /// 那颗按钮：字 ＋ 按下做什么；`Err(为什么)` ＝ 灰着、悬停说为什么。
    pub button: Option<(String, Result<Act, String>)>,
    /// ［复制详情］复制出去的整段（首行是标题；没成的那几件各带出错那一端写的详情）；`None` ＝ 不出按钮。
    pub copy: Option<String>,
}

/// 表里的一行。
#[derive(Clone)]
pub struct Job {
    pub id: u64,
    pub trip: Trip,
    /// 这一趟落在哪个远端目录（跑完要重列它）；`None` ＝ 不碰任何目录（下载 · 算大小）。
    pub dir: Option<String>,
    /// 跑完那一刻（UNIX 秒）；`None` ＝ 还在跑。
    pub ended: Option<u64>,
    /// 失败了还没被看过（展开过表就算看过）。
    pub unseen_fail: bool,
    /// 这一趟落地后由窗口这一级重列目录（开它的那个标签页已经不在了 / 已经换了一块看板）。
    pub orphan: bool,
    /// 那台撤不动这一类 ⇒ 「停」灰着时悬停说的那句（握手那一刻交来的事实）。
    pub no_stop: Option<String>,
}

#[derive(Default)]
struct Inner {
    jobs: Vec<Job>,
    next: u64,
    /// 表摊开着吗。
    open: bool,
}

/// 那张表（一扇窗一份，所有目录视图共用）。
#[derive(Clone, Default)]
pub struct Progress(Arc<Mutex<Inner>>);

impl Progress {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        match self.0.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    /// 开一行。回它的号。
    pub fn add(&self, trip: Trip, dir: Option<String>, no_stop: Option<String>) -> u64 {
        let mut g = self.lock();
        g.next += 1;
        let id = g.next;
        g.jobs.push(Job {
            id,
            trip,
            dir,
            ended: None,
            unseen_fail: false,
            orphan: false,
            no_stop,
        });
        id
    }

    /// 这一行改由窗口这一级在落地时重列目录（开它的标签页关了 / 那个标签页又开了同一类的下一趟）。
    pub fn orphan(&self, id: u64) {
        if let Some(j) = self.lock().jobs.iter_mut().find(|j| j.id == id) {
            j.orphan = true;
        }
    }

    /// 一份快照（判据与画表用）。
    pub fn jobs(&self) -> Vec<Job> {
        self.lock().jobs.clone()
    }

    /// 摊开着吗。
    pub fn is_open(&self) -> bool {
        self.lock().open
    }

    /// 人点了状态栏那一颗：摊开 / 收起。人自己摊开 ⇒ 失败都算看过了（表自己因失败摊开的那一下不算，[`Self::settle`]）。
    pub fn set_open(&self, on: bool) {
        let mut g = self.lock();
        g.open = on;
        if on {
            for j in &mut g.jobs {
                j.unseen_fail = false;
            }
        }
    }

    /// 在跑的有几趟。
    pub fn running(&self) -> usize {
        self.lock()
            .jobs
            .iter()
            .filter(|j| j.state() == State::Running && j.shown())
            .count()
    }

    /// 表里有没有一行（没有 ⇒ 状态栏那颗「进度」不画）。
    pub fn is_empty(&self) -> bool {
        !self.lock().jobs.iter().any(Job::shown)
    }

    /// 有没有没看过的失败（状态栏那颗上的红点）。
    pub fn unseen_fail(&self) -> bool {
        self.lock().jobs.iter().any(|j| j.unseen_fail)
    }

    /// 在跑的那几趟合起来走到几成（状态栏那颗上的小进度条；说不出 ⇒ `None`）。
    pub fn overall(&self) -> Option<f32> {
        let g = self.lock();
        let (mut got, mut total) = (0u64, 0u64);
        for j in g.jobs.iter().filter(|j| j.state() == State::Running) {
            let (a, b) = j.amounts();
            got += a;
            total += b;
        }
        (total > 0).then(|| got as f32 / total as f32)
    }

    /// 清掉已完成的（成了 · 失败 · 停了）。
    pub fn clear_finished(&self) {
        self.lock().jobs.retain(|j| j.state() == State::Running);
    }

    /// 关窗那一问用：还在跑的那几趟，按族（传输中 · 删除中 · 解压中 · 计算大小中），每行 `(图标, 名字, 右端那一格)`。
    pub fn running_for_close(&self) -> Vec<(String, Vec<(&'static str, String, String)>)> {
        use egui_phosphor::regular as ph;
        let g = self.lock();
        let mut groups: Vec<(String, Vec<(&'static str, String, String)>)> = Vec::new();
        let mut put = |group: String, row: (&'static str, String, String)| match groups
            .iter_mut()
            .find(|(t, _)| *t == group)
        {
            Some((_, rows)) => rows.push(row),
            None => groups.push((group, vec![row])),
        };
        let pct = |j: &Job| {
            let (got, total) = j.amounts();
            if total == 0 {
                0
            } else {
                got * 100 / total
            }
        };
        for j in g
            .jobs
            .iter()
            .filter(|j| j.state() == State::Running && j.shown())
        {
            let transfers = copy_text("attach.chip.sending", &[]);
            match &j.trip {
                Trip::Batch { board, icon } => {
                    // 名字是本机后端写好的那一组的标题；右端那一格照用户点的是哪一样。
                    let name = board.title();
                    let pct = pct(j).to_string();
                    match board.kind() {
                        Kind::Copy => {
                            let right =
                                copy_text("rsFilewinWorkspace.closeAsk.copy", &[("pct", &pct)]);
                            put(transfers, (*icon, name, right))
                        }
                        Kind::Upload => {
                            let right =
                                copy_text("rsFilewinWorkspace.closeAsk.up", &[("pct", &pct)]);
                            put(transfers, (*icon, name, right))
                        }
                        Kind::Download => {
                            let right =
                                copy_text("rsFilewinWorkspace.closeAsk.down", &[("pct", &pct)]);
                            put(transfers, (*icon, name, right))
                        }
                        Kind::Delete => put(
                            copy_text("rsFilewinWorkspace.closeAsk.deleting", &[]),
                            (*icon, name, String::new()),
                        ),
                        Kind::Chmod => put(transfers, (*icon, name, String::new())),
                    }
                }
                Trip::Extract { name, .. } => put(
                    copy_text("rsFilewinWorkspace.closeAsk.extracting", &[]),
                    (ph::FILE_ZIP, name.clone(), String::new()),
                ),
                Trip::Size { name, .. } => put(
                    copy_text("rsFilewinWorkspace.closeAsk.sizing", &[]),
                    (ph::RULER, name.clone(), String::new()),
                ),
            }
        }
        groups
    }

    /// 停第 `id` 趟。回值 ＝ 真的拨下了。
    pub fn stop(&self, id: u64) -> bool {
        let g = self.lock();
        let Some(j) = g.jobs.iter().find(|j| j.id == id) else {
            return false;
        };
        match &j.trip {
            Trip::Batch { board, .. } => board.stop(),
            _ => false,
        }
    }

    /// 每帧一次：新落地的那几趟记下时刻；失败的 ⇒ 摊开表（摊开着就算看过）；超出的已完成行清掉；
    /// 取消了的删除那一问（人答了「取消」）整行拿掉。回**要由窗口这一级重列的那几个目录**（它们的标签页已经不管了）。
    pub fn settle(&self, now_secs: u64) -> Vec<String> {
        let mut g = self.lock();
        let mut reload = Vec::new();
        let mut opened = false;
        g.jobs.retain(|j| !j.dropped());
        for j in &mut g.jobs {
            if j.ended.is_some() || j.state() == State::Running {
                continue;
            }
            j.ended = Some(now_secs);
            if j.state() == State::Failed {
                opened = true;
                j.unseen_fail = true;
            }
            if j.orphan {
                if let Some(d) = &j.dir {
                    reload.push(d.clone());
                }
            }
        }
        // 有失败 ⇒ 表自己摊开（不算「看过」：红点留着，到人自己收起又点开、或清掉那一行为止）。
        if opened {
            g.open = true;
        }
        let finished = g.jobs.iter().filter(|j| j.ended.is_some()).count();
        if finished > KEEP_FINISHED {
            let mut drop = finished - KEEP_FINISHED;
            g.jobs.retain(|j| {
                if drop > 0 && j.ended.is_some() {
                    drop -= 1;
                    false
                } else {
                    true
                }
            });
        }
        reload
    }
}

impl Job {
    /// 这一行画不画：那一趟开头那一问（同名要不要盖 · 删除 n 项？· 撞名另起一个？）摆着时还不算开跑。
    pub fn shown(&self) -> bool {
        match &self.trip {
            Trip::Batch { board, .. } => !board.is_asking() && !self.dropped(),
            Trip::Extract { board, .. } => !board.is_asking(),
            Trip::Size { .. } => true,
        }
    }

    /// 这一趟没开过，整行拿掉：人在那一问上答了「取消」。
    pub fn dropped(&self) -> bool {
        match &self.trip {
            Trip::Batch { board, .. } => matches!(
                board.phase(),
                Phase::Ended(cmd_wire::files::batch::BatchRun {
                    end: BatchEnd::Dropped,
                    ..
                })
            ),
            _ => false,
        }
    }

    /// 🔴 **这一趟落地了没、落成什么** —— 只在这里判一次（[`super::trip::Landing`]）：
    /// 表里那一行的状态（[`Self::state`]）与开它的那个标签页收场（回执 · 重列，`FileWindow::settle_trips`）都读它。
    /// 还在跑 ⇒ `None`。
    pub fn landing(&self) -> Option<Landing> {
        use cmd_wire::files::batch::ItemState;
        let land = |end, receipt| Some(Landing { end, receipt });
        match &self.trip {
            Trip::Batch { board, .. } => match board.phase() {
                Phase::Running => None,
                Phase::Ended(run) => match run.end {
                    BatchEnd::Done { reply }
                        if reply
                            .outcomes
                            .iter()
                            .any(|o| o.state == ItemState::Cancelled) =>
                    {
                        land(End::Stopped, None)
                    }
                    BatchEnd::Done { reply }
                        if reply
                            .outcomes
                            .iter()
                            .any(|o| matches!(o.state, ItemState::Failed | ItemState::Exists)) =>
                    {
                        land(End::Failed, None)
                    }
                    // 成了（连照答跳过的那几项）⇒ 回执是本机后端写好的那一句，原样。
                    BatchEnd::Done { .. } => land(End::Done, Some(run.said)),
                    BatchEnd::Dropped => land(End::Done, None),
                    BatchEnd::Failed { .. } => land(End::Failed, None),
                },
                Phase::Refused(_) => land(End::Failed, None),
            },
            Trip::Size { board, .. } => match (board.rounds(), board.last()) {
                (0, _) => None,
                (_, Some(r)) if r.iter().any(Result::is_err) => land(End::Failed, None),
                _ => land(End::Done, None),
            },
            Trip::Extract { board, .. } => match (board.rounds(), board.last()) {
                (0, _) => None,
                (_, Some((_, super::extract::Outcome::Failed(_)))) => land(End::Failed, None),
                _ => land(End::Done, None),
            },
        }
    }

    /// 此刻的状态（[`Self::landing`] 那一个结局；没落地 ⇒ 在跑）。
    pub fn state(&self) -> State {
        match self.landing().map(|l| l.end) {
            None => State::Running,
            Some(End::Done) => State::Done,
            Some(End::Failed) => State::Failed,
            Some(End::Stopped) => State::Stopped,
        }
    }

    /// 这一趟的字节读数 `(已走, 共)`（说不出 ⇒ `(0, 0)`）。
    pub fn amounts(&self) -> (u64, u64) {
        match &self.trip {
            Trip::Batch { board, .. } => board.tick().bytes.unwrap_or((0, 0)),
            _ => (0, 0),
        }
    }

    /// 那一行的标题（在跑时那一句）。
    pub fn title(&self) -> String {
        match &self.trip {
            Trip::Batch { board, .. } => board.title(),
            Trip::Size { name, .. } => {
                copy_text("rsFilewinProgress.size.running", &[("name", name)])
            }
            Trip::Extract { name, .. } => {
                copy_text("rsFilewinProgress.extract.running", &[("name", name)])
            }
        }
    }

    /// 一行画成什么。
    pub fn view(&self) -> View {
        use egui_phosphor::regular as ph;
        let state = self.state();
        let ended = self
            .ended
            .map(|t| super::source::mtime_text(t).short)
            .unwrap_or_default();
        let stop_button = |me: &Job| -> Option<(String, Result<Act, String>)> {
            let label = copy_text("rsFilewinProgress.action.stop", &[]);
            Some(match &me.no_stop {
                Some(why) => (label, Err(why.clone())),
                None => (label, Ok(Act::Stop(me.id))),
            })
        };
        // 剩多久是本机后端写好的那一句（`files_batch` 帧的 `left_text`），这里只拼在字节数后面。
        let bytes_nums = |got: u64, total: u64, left: Option<String>| -> String {
            if total == 0 {
                return String::new();
            }
            let base = copy_text(
                "rsFilewinProgress.nums.bytes",
                &[
                    ("got", &copy_core::size_text(got)),
                    ("total", &copy_core::size_text(total)),
                ],
            );
            match left {
                Some(left) => copy_text(
                    "rsFilewinProgress.nums.eta",
                    &[("bytes", &base), ("left", &left)],
                ),
                None => base,
            }
        };
        let icon_for = |running: &'static str| match state {
            State::Running => running,
            State::Done => ph::CHECK,
            State::Failed => ph::X_CIRCLE,
            State::Stopped => ph::STOP_CIRCLE,
        };
        let sep = copy_text("kit.text.sep", &[]);
        match &self.trip {
            Trip::Batch { board, icon } => {
                let tick = board.tick();
                match board.phase() {
                    Phase::Running if board.cut().is_some() => View {
                        state,
                        icon,
                        title: board.cut().unwrap_or_default(),
                        detail: String::new(),
                        frac: Some(tick.frac()),
                        nums: String::new(),
                        copy: None,
                        button: stop_button(self),
                    },
                    // 结局整份照回包摆：成了 ⇒ 那一句在标题、没成的那几行在下面；没成 ⇒ 标题 ＋ 那一句。
                    Phase::Ended(run) => View {
                        state,
                        icon: icon_for(icon),
                        title: match run.end {
                            BatchEnd::Done { .. } => run.said.clone(),
                            _ => run.title.clone(),
                        },
                        detail: match run.end {
                            BatchEnd::Done { .. } => run.lines.join(&sep),
                            _ => run.said.clone(),
                        },
                        frac: None,
                        nums: ended,
                        copy: run.copy.clone(),
                        button: run.retry.clone().zip(board.at()).map(|(job, at)| {
                            (
                                copy_text("rsFilewinBatch.btn.retry", &[]),
                                Ok(Act::RetryBatch {
                                    job,
                                    kind: board.kind(),
                                    icon,
                                    at,
                                }),
                            )
                        }),
                    },
                    // 交不进本机后端：那一句 ＋ 它的详情（窗口这一跳的原话）。
                    Phase::Refused(f) => View {
                        state,
                        icon: icon_for(icon),
                        title: board.title(),
                        detail: f.said.clone(),
                        frac: None,
                        nums: ended,
                        copy: super::kit::detail_body(&f.said, &f.detail),
                        button: None,
                    },
                    Phase::Running => {
                        let (got, total) = tick.bytes.unwrap_or((0, 0));
                        View {
                            state,
                            icon,
                            title: self.title(),
                            detail: if tick.total > 0 {
                                copy_text(
                                    "rsFilewinBatch.row.items",
                                    &[
                                        ("done", &tick.done.to_string()),
                                        ("total", &tick.total.to_string()),
                                    ],
                                )
                            } else {
                                String::new()
                            },
                            frac: Some(tick.frac()),
                            nums: bytes_nums(got, total, board.left()),
                            copy: None,
                            button: if board.stopping() {
                                None
                            } else {
                                stop_button(self)
                            },
                        }
                    }
                }
            }
            Trip::Size { board, .. } => match (state, board.last()) {
                (State::Running, _) => View {
                    state,
                    icon: ph::RULER,
                    title: self.title(),
                    detail: board.running().unwrap_or_default(),
                    frac: Some(None),
                    nums: String::new(),
                    copy: None,
                    button: stop_button(self),
                },
                (_, r) => View {
                    state,
                    icon: icon_for(ph::RULER),
                    title: r
                        .as_deref()
                        .map(super::size::outcome_text)
                        .unwrap_or_default(),
                    detail: String::new(),
                    frac: None,
                    nums: ended,
                    copy: None,
                    button: None,
                },
            },
            Trip::Extract { board, .. } => match (state, board.last()) {
                (State::Running, _) => View {
                    state,
                    icon: ph::FILE_ZIP,
                    title: self.title(),
                    detail: String::new(),
                    frac: Some(None),
                    nums: String::new(),
                    copy: None,
                    button: stop_button(self),
                },
                (_, last) => View {
                    state,
                    icon: icon_for(ph::FILE_ZIP),
                    title: last
                        .as_ref()
                        .map(|(n, o)| super::extract::outcome_text(n, o))
                        .unwrap_or_default(),
                    detail: String::new(),
                    frac: None,
                    nums: ended,
                    copy: last
                        .as_ref()
                        .and_then(|(n, o)| super::extract::outcome_copy(n, o)),
                    button: None,
                },
            },
        }
    }
}

/// 画那张表（窗口底部一块）。回这一帧按了哪颗按钮。
/// 表里一行此刻画成什么：断线时在跑的那几行写「等待重连」（不报失败）。
fn row_view(j: &Job, offline: bool) -> View {
    let mut v = j.view();
    if offline && v.state == State::Running {
        v.detail = copy_text("rsFilewinProgress.row.waitLink", &[]);
    }
    v
}

/// 画那张表，回这一帧按了哪颗按钮 ＋ 各行比表的可见区高出多少（这一帧真排出来的；负 ＝ 有空余。调用方下一帧照它改表高、夹到上限，超了在表里滚）。
pub fn table_ui(ui: &mut egui::Ui, progress: &Progress, offline: bool) -> (Option<Act>, f32) {
    let jobs = progress.jobs();
    let mut act = None;
    let mut clear = false;
    let mut collapse = false;
    super::kit::table_head(
        ui,
        &copy_text("rsFilewinProgress.head.title", &[]),
        &copy_text("rsFilewinProgress.head.clear", &[]),
        &mut clear,
        &mut collapse,
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let rows = egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for j in jobs.iter().filter(|j| j.shown()) {
                let v = row_view(j, offline);
                let top = ui.cursor().top();
                if let Some(a) = super::kit::task_row(ui, j.id, &v) {
                    act = Some(a);
                }
                // 刚失败的那一行（自动摊开表的那一下）滚进视野、整行看得见。
                if v.state == State::Failed && j.ended.is_some_and(|t| now.saturating_sub(t) <= 2) {
                    let r = egui::Rect::from_x_y_ranges(
                        ui.max_rect().x_range(),
                        top..=ui.cursor().top(),
                    );
                    ui.scroll_to_rect(r, None);
                }
            }
        });
    if clear {
        progress.clear_finished();
    }
    if collapse {
        progress.set_open(false);
    }
    (act, rows.content_size.y - rows.inner_rect.height())
}

#[cfg(test)]
#[path = "../../../../tests/frontend/filewin/progress_tests.rs"]
mod tests;
