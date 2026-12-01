//! **一组一条**那几条命令（同一台上的复制 · 删除 · 改权限，两台之间的复制）共用的：票 · 进度 · 撤 · 同名怎么答 · 结局那一行。
//!
//! - **票**：带了票 ⇒ 这台按票记这一组。连接断了照常做完；带同一张票再问 ⇒ 正在做就等它做完，做完了回那一份结局，不重做。
//!   记最多 [`KEEP`] 张，满了丢最早做完的（全在做 ⇒ 不丢）。还没开做就回了的（同名要问 · 入参不对）不记。
//!   做的那一趟没交回就落地（panic）⇒ 那张票记「断在半路」（`beOutcome.said.cut`、逐项结局空），同票再问拿到它、不永远等。
//!   这一份账是内存的，迁进结局簿那一趟删。
//! - **进度**：按票有人听（[`listen`]，帧面那一层每条连接挂一个）就把 `{done, total, current, bytes}` 交过去；交法由听的那一侧定。
//!   `bytes` 只有搬字节的那一种（两台之间的复制）报：整组按字节走到哪了，一份大文件传到一半也动。
//! - **撤**：[`stop`] 立旗；做的那一侧做完手上那一项就停，剩下的回 `cancelled`。
//!
//! 住 `common/`：文件管理那一块（同台三条）与原生那一块（两台之间的复制）各引各的，两块之间不互相引。

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use cmd_wire::files as wire;
use cmd_wire::files::batch::{BatchOutcome, BatchReply, Decide, ItemState};

/// 最多记几张票。
pub const KEEP: usize = 64;
/// 票的上限长度（界面给的是一个 UUID）。
const TICKET_MAX: usize = 64;

/// 一组此刻做到哪了。
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub ticket: String,
    pub done: u64,
    pub total: u64,
    /// 手上那一项（根底下的相对段，线上那一形）。
    pub current: Option<wire::WirePath>,
    /// 整组按字节：已传 · 一共（只有搬字节的那一种报）。
    pub bytes: Option<(u64, u64)>,
    /// 还要多久的成品字（[`left_text`]，照这一组开做到此刻的平均速度）；说不出 ⇒ 缺。
    pub left_text: Option<String>,
    /// 本机后端代窗口跑的那一组写好的字（标题 · 断开那一行 · 同名那一问，`control/files/batch_run.rs`）；别的缺。
    pub dress: Option<cmd_wire::files::batch::BatchDress>,
}

/// 进度那一格上线的那一帧（`files_batch`）：听的那一侧（帧面每条连接）照它推。
impl From<&Progress> for cmd_wire::frame::FilesBatch {
    fn from(p: &Progress) -> Self {
        Self {
            ticket: p.ticket.clone(),
            done: p.done,
            total: p.total,
            current: p.current.clone(),
            bytes_done: p.bytes.map(|b| b.0),
            bytes_total: p.bytes.map(|b| b.1),
            left_text: p.left_text.clone(),
            dress: p.dress.clone(),
        }
    }
}

/// 还要多久那一句：照这一组到此刻的平均速度（`got` 字节用了 `elapsed` 秒）。刚开头（不足 2 秒或一个字节都没走）· 已走满 ⇒ 不说。
/// 向上取整到这一档的单位（秒 / 分 / 时），再交短时长出字。
pub fn left_text(got: u64, total: u64, elapsed: f64) -> Option<String> {
    if got == 0 || got >= total || elapsed < 2.0 {
        return None;
    }
    let left = (total - got) as f64 / (got as f64 / elapsed);
    let secs = left.ceil() as u64;
    let up = if secs < 60 {
        secs.max(1)
    } else if secs < 3600 {
        secs.div_ceil(60) * 60
    } else {
        secs.div_ceil(3600) * 3600
    };
    Some(copy_core::copy_text(
        "rsFilewinProgress.eta.about",
        &[("dur", &copy_core::short_duration(up * 1000))],
    ))
}

/// 按票记的一组。
struct Job {
    stop: AtomicBool,
    progress: Mutex<Progress>,
    end: Mutex<Option<BatchReply>>,
    ended: Condvar,
    /// 撤时转一手（本机后端代跑的那一组：转给做的那一台）。
    on_stop: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// 开做之前那几问没过、这张票没记下（在 `end` 那把锁里置、叫醒等它的：它们照新的一趟重来）。
    gone: AtomicBool,
}

struct Book {
    jobs: Mutex<VecDeque<(String, Arc<Job>)>>,
    ears: Mutex<Vec<Ear>>,
}

/// 听一张票的进度的一位。
struct Ear {
    id: u64,
    ticket: String,
    tell: Box<dyn Fn(&Progress) + Send + Sync>,
}

static BOOK: Book = Book {
    jobs: Mutex::new(VecDeque::new()),
    ears: Mutex::new(Vec::new()),
};
static EAR_SEQ: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// 票合不合格：非空、有界、只许字母数字与 `-`（它会进日志与进度帧）。
pub fn ticket_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= TICKET_MAX
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// 听着的那一位：落了就不听了。
pub struct Listening(u64);

impl Drop for Listening {
    fn drop(&mut self) {
        lock(&BOOK.ears).retain(|e| e.id != self.0);
    }
}

/// 听一张票的进度（那一组正在做 ⇒ 当场先交一次此刻的样子）。
pub fn listen(ticket: &str, tell: Box<dyn Fn(&Progress) + Send + Sync>) -> Listening {
    let id = EAR_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(job) = find(ticket) {
        if lock(&job.end).is_none() {
            tell(&lock(&job.progress).clone());
        }
    }
    lock(&BOOK.ears).push(Ear {
        id,
        ticket: ticket.to_string(),
        tell,
    });
    Listening(id)
}

fn find(ticket: &str) -> Option<Arc<Job>> {
    lock(&BOOK.jobs)
        .iter()
        .find(|(k, _)| k == ticket)
        .map(|(_, j)| j.clone())
}

/// 撤一组：那一组还在做 ⇒ 立旗、回 `true`；没在做（做完了 · 没见过这张票）⇒ `false`。
pub fn stop(ticket: &str) -> bool {
    match find(ticket) {
        Some(job) if lock(&job.end).is_none() => {
            job.stop.store(true, Ordering::SeqCst);
            // 先抄出来再放锁：那一手里再碰这一组（撤 · 收场）不卡。
            let hook = lock(&job.on_stop).clone();
            if let Some(f) = hook {
                f();
            }
            true
        }
        _ => false,
    }
}

/// 记一组、不在这里做（本机后端代窗口跑的那一组：做在别处，这里只记票 · 推帧 · 立撤的旗）。
/// 票的形状不对 · 这张票已经记着 ⇒ `None`。收场经 [`Run::finish`]。
pub fn enroll(ticket: &str, total: usize) -> Option<Run> {
    if !ticket_ok(ticket) {
        return None;
    }
    let job = {
        let mut q = lock(&BOOK.jobs);
        if q.iter().any(|(k, _)| k == ticket) {
            return None;
        }
        make_room(&mut q);
        let j = new_job(ticket, total);
        q.push_back((ticket.to_string(), j.clone()));
        j
    };
    Some(Run::new(Some(job), ticket, total))
}

/// 满了 ⇒ 丢最早做完的那一张；都还在做 ⇒ 一张不丢（表暂时比 [`KEEP`] 长，在做的同票再问都等得到自己的结局）。
fn make_room(q: &mut VecDeque<(String, Arc<Job>)>) {
    while q.len() >= KEEP {
        match q.iter().position(|(_, j)| lock(&j.end).is_some()) {
            Some(at) => {
                q.remove(at);
            }
            None => break,
        }
    }
}

/// `work` 那一趟的落地守卫：没交回结局就落地（panic）⇒ 记下「断在半路」那一份、叫醒同票等着的那几问。
struct Landing(Arc<Job>);

impl Drop for Landing {
    fn drop(&mut self) {
        let mut end = lock(&self.0.end);
        if end.is_none() && !self.0.gone.load(Ordering::SeqCst) {
            *end = Some(BatchReply {
                outcomes: Vec::new(),
                said: copy_core::copy_text("beOutcome.said.cut", &[]),
            });
            self.0.ended.notify_all();
            drop(end);
            *lock(&self.0.on_stop) = None;
        }
    }
}

fn new_job(ticket: &str, total: usize) -> Arc<Job> {
    Arc::new(Job {
        stop: AtomicBool::new(false),
        progress: Mutex::new(Progress {
            ticket: ticket.to_string(),
            done: 0,
            total: total as u64,
            current: None,
            bytes: None,
            left_text: None,
            dress: None,
        }),
        end: Mutex::new(None),
        ended: Condvar::new(),
        on_stop: Mutex::new(None),
        gone: AtomicBool::new(false),
    })
}

/// 一组做的时候手里那一份：看旗 · 报进度。
pub struct Run {
    job: Option<Arc<Job>>,
    ticket: String,
    total: u64,
    /// 开做那一刻（剩余时间照它算平均速度）。
    began: std::time::SystemTime,
}

impl Run {
    fn new(job: Option<Arc<Job>>, ticket: &str, total: usize) -> Run {
        Run {
            job,
            ticket: ticket.to_string(),
            total: total as u64,
            began: crate::common::time::now(),
        }
    }

    pub fn stopped(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| j.stop.load(Ordering::SeqCst))
    }

    pub fn step(&self, done: usize, current: Option<&Path>) {
        self.tell(|p| {
            p.done = done as u64;
            p.current = current.map(|p| wire::WirePath(p.as_os_str().as_encoded_bytes().to_vec()));
        });
    }

    /// 整组按字节走到哪了（项数 · 手上那一项不动）；还要多久那一句跟着重算。
    pub fn sent(&self, done: u64, total: u64) {
        let done = done.min(total);
        let elapsed = crate::common::time::now()
            .duration_since(self.began)
            .map_or(0.0, |d| d.as_secs_f64());
        self.tell(|p| {
            p.bytes = Some((done, total));
            p.left_text = left_text(done, total, elapsed);
        });
    }

    /// 撤时转一手（[`stop`] 立旗之后调；只有记着的那一组装得上）。
    pub fn on_stop(&self, f: Arc<dyn Fn() + Send + Sync>) {
        if let Some(job) = &self.job {
            *lock(&job.on_stop) = Some(f);
        }
    }

    /// 收场（[`enroll`] 记的那一组）：记下结局，此后撤不动、同一张票再问回这一份。
    pub fn finish(&self, reply: BatchReply) {
        if let Some(job) = &self.job {
            *lock(&job.on_stop) = None;
            *lock(&job.end) = Some(reply);
            job.ended.notify_all();
        }
    }

    /// 改这一组此刻的样子，推给听这张票的每一位。
    pub fn tell(&self, change: impl FnOnce(&mut Progress)) {
        let Some(job) = &self.job else { return };
        let p = {
            let mut g = lock(&job.progress);
            change(&mut g);
            g.total = self.total;
            g.clone()
        };
        for e in lock(&BOOK.ears).iter().filter(|e| e.ticket == self.ticket) {
            (e.tell)(&p);
        }
    }
}

/// 带票做一组：`probe` 是开做之前那几问（入参 · 同名；不成 ⇒ 不记票、原样回）；`work` 逐项做、交回结局。
/// 见过这张票 ⇒ 正在做就等它做完；做完了 ⇒ 回那一份（两样都不跑）。票的形状不对 ⇒ 契约错那一份（码 `bad_args`）交给 `bad_ticket` 装进调用方的错。
pub fn ticketed<P, E>(
    ticket: Option<&str>,
    total: usize,
    bad_ticket: impl FnOnce(crate::common::said::Said) -> E,
    probe: impl FnOnce() -> Result<P, E>,
    work: impl FnOnce(P, &Run) -> BatchReply,
) -> Result<BatchReply, E> {
    let Some(t) = ticket else {
        let p = probe()?;
        let run = Run::new(None, "", total);
        return Ok(work(p, &run));
    };
    if !ticket_ok(t) {
        return Err(bad_ticket(
            crate::common::contract::malformed_said("`ticket` must be 1-64 of [A-Za-z0-9-]")
                .coded("bad_args"),
        ));
    }
    let job = loop {
        let mut q = lock(&BOOK.jobs);
        if let Some((_, j)) = q.iter().find(|(k, _)| k == t) {
            let j = j.clone();
            drop(q);
            match wait(&j) {
                Some(r) => return Ok(r),
                // 那一趟开做之前没过、票没记下：照新的一趟重来。
                None => continue,
            }
        }
        make_room(&mut q);
        let j = new_job(t, total);
        q.push_back((t.to_string(), j.clone()));
        break j;
    };
    // 守卫从记下票那一刻起攥着：探的那几问 · 做的那一趟哪一下崩了，同票再问都等得到一份结局。
    let landing = Landing(job.clone());
    let p = match probe() {
        Ok(p) => p,
        Err(f) => {
            lock(&BOOK.jobs).retain(|(_, j)| !Arc::ptr_eq(j, &job));
            let _end = lock(&job.end);
            job.gone.store(true, Ordering::SeqCst);
            job.ended.notify_all();
            return Err(f);
        }
    };
    let run = Run::new(Some(job.clone()), t, total);
    run.step(0, None);
    let reply = work(p, &run);
    *lock(&job.end) = Some(reply.clone());
    job.ended.notify_all();
    drop(landing);
    Ok(reply)
}

/// 等那一组的结局；它开做之前那几问没过、票没记下 ⇒ `None`（调用方照新的一趟重来）。
fn wait(job: &Job) -> Option<BatchReply> {
    let mut end = lock(&job.end);
    loop {
        if let Some(r) = end.as_ref() {
            return Some(r.clone());
        }
        if job.gone.load(Ordering::SeqCst) {
            return None;
        }
        end = job.ended.wait(end).unwrap_or_else(|p| p.into_inner());
    }
}

/// 一组里的一项，`decide` 给了它的那个答 ⇒ 照答；没给 ⇒ 照 `on_exists`（`ask` 而没答 ⇒ `None`：要先问）。
pub fn choice_of(
    key: &str,
    on_exists: cmd_wire::files::batch::OnExists,
    decide: Option<&std::collections::BTreeMap<String, Decide>>,
) -> Option<Decide> {
    if let Some(d) = decide.and_then(|m| m.get(key)) {
        return Some(*d);
    }
    match on_exists {
        cmd_wire::files::batch::OnExists::Ask => None,
        cmd_wire::files::batch::OnExists::Overwrite => Some(Decide::Overwrite),
        cmd_wire::files::batch::OnExists::Skip => Some(Decide::Skip),
        cmd_wire::files::batch::OnExists::KeepBoth => Some(Decide::KeepBoth),
    }
}

/// 同名清单里那两格时刻（文件的修改时刻，unix 秒）⇒ 写好的字：按此刻与看的那一台的时区（同额度与轮换那几处时刻的写法）。
pub fn moment_text(secs: Option<i64>, tz: &crate::common::time::Tz) -> Option<String> {
    secs.filter(|s| *s > 0)
        .map(|s| crate::common::time::fmt_at(s, crate::common::time::now_secs() as i64, tz))
}

/// 盘上那一格的修改时刻（`metadata.modified()` 那一格）⇒ unix 秒。
pub fn mtime_secs(t: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

/// 一项的键：它在 `items` 里的序号。
pub fn key_of(i: usize) -> String {
    i.to_string()
}

/// 撤了 ⇒ 剩下那几项都回 `cancelled`。
pub fn cancel_rest(out: &mut Vec<BatchOutcome>, from: usize, total: usize) {
    out.extend((from..total).map(|i| BatchOutcome::bare(key_of(i), ItemState::Cancelled)));
}

#[cfg(test)]
#[path = "../../../tests/backend/common/batch_book_tests.rs"]
mod tests;
