//! **桌面那一端的待发**，本机后端替界面管（同附件草稿那一排 `attach_upload.rs` 的分法：宿主那几口 ＋ 一张桌子）——
//! 说出去、会话那台还没回执的那几句：怎么判一律调 `face_core::outbox`（投一句的结局 · `cut` 读名单 · 结局落到那一句上 ·
//! 接上重交哪几句 · 撤问不问 · 同一句再说认哪一条 · 那一行怎么画）；这里只做宿主那一半：问那台 · 落盘 · 等接上 · 推成品。
//!
//! ```text
//! 界面 outbox.ts ──outbox-say / -withdraw / -listed / -ack / -view / -adopt──▶ 本文件 ──session-queue-put / -cancel / -read──▶ 那台
//!        ◀── changed/outbox {key: sid, body: OutboxShown} ──
//! ```
//!
//! - 落盘：`~/.cc-monitor/outbox.json`（[`relay_route_core::OUTBOX_FILE`]）整份，每变一次锁里写回；读不懂 ⇒ 不覆盖，命令一律拒 `outbox_unreadable`。
//!   在路上的两格（`Live`）· 在飞时已离开的那几句为什么离开（`Where`）· 回执先到的那几句 · 还没认的结局只在内存。
//! - 接上：跟着机器状态（`linked` 由假变真）· 桌子头一次起来那一下（本机 ＋ 此刻连着的各台）⇒ 照 `due` 重交 · 接着问撤；不挂在界面开没开哪条会话上。
//! - 结局（落地 · 已送进 · 拒了 · 说不清 · 撤的结局）记进那条会话还没认的那一串（一条会话至多 [`ENDS_KEEP`] 条），随成品推，界面 `outbox-ack` 认了才丢。

use crate::common::said::Said;
use crate::platform::fs::Own;
use cmd_wire::sessions::launch::rewind::Rewind;
use cmd_wire::sessions::record::queue::{
    OutboxAckReq, OutboxAdoptReq, OutboxAdopted, OutboxEnd, OutboxLanded, OutboxListedReq,
    OutboxNote, OutboxNoteAt, OutboxRow, OutboxSayReq, OutboxShown, OutboxTone, OutboxViewReq,
    OutboxWithdrawReq, OutboxWithdrawn, QueueCancelled, QueueList, QueuePut, SessionQueueCancelReq,
    SessionQueuePutReq, SessionQueueReadReq,
};
use cmd_wire::{Machine, Sid};
use face_core::outbox::{
    self as core, Due, Line, Live, PutEnd, PutReply, Settle, Tone, Where, WithdrawEnd, WithdrawPlan,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};

/// 宿主那几口的未来（装箱：生产 · 替身两种实现）。
pub type Fut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 这一端交给那台时自报的那一端（同输入队那一条的 `end`）。
const END: &str = "monitor";

/// 一条会话至多留几条还没认的结局（多的丢最早的）。
pub const ENDS_KEEP: usize = 32;

/// 桌子够外面的几口（生产那一份见 [`Prod`]；判据给替身）。
pub trait Host: Send + Sync + 'static {
    /// 投一句（`session-queue-put`：本机就地，别台经它的常驻；码与那一句原样交回）。
    fn put(&self, req: SessionQueuePutReq) -> Fut<'static, Result<QueuePut, Said>>;
    /// 撤一句（`session-queue-cancel`）。
    fn cancel(&self, req: SessionQueueCancelReq) -> Fut<'static, Result<QueueCancelled, Said>>;
    /// 读那条会话的名单（`session-queue-read`）。
    fn read(&self, req: SessionQueueReadReq) -> Fut<'static, Result<QueueList, Said>>;
    /// 一条会话的成品变了：推给看着的界面。
    fn push(&self, shown: OutboxShown);
    /// 那台此刻断着 ⇒ 它机器成品里的 `heldSaid` · `withdrawHeld`；连着 · 本机 ⇒ `None`。
    fn down(&self, machine: &Machine) -> Option<(String, String)>;
    /// 此刻（本机钟，unix 毫秒）：只记铸那一刻、判寿命。
    fn now(&self) -> i64;
}

/// 输入队那三条在这一个进程里的那一扇门（三条命令本身的处理器，跨台那一跳在它们里面）：生产那一份住进程入口
/// （`stream/entry.rs`，那一层才够得到命令本体），起来时装一次（[`install_door`]）。
pub trait Door: Send + Sync + 'static {
    fn put(&self, req: SessionQueuePutReq) -> Fut<'static, Result<QueuePut, Said>>;
    fn cancel(&self, req: SessionQueueCancelReq) -> Fut<'static, Result<QueueCancelled, Said>>;
    fn read(&self, req: SessionQueueReadReq) -> Fut<'static, Result<QueueList, Said>>;
}

static DOOR: std::sync::OnceLock<Arc<dyn Door>> = std::sync::OnceLock::new();

/// 装上输入队那三条的门（进程里第一次装的那一个算数）。
pub fn install_door(door: Arc<dyn Door>) {
    if DOOR.set(door).is_err() {
        tracing::warn!("[outbox] install_door 被调了第二次：照第一次那一份");
    }
}

/// 门没装上（这个进程不服务界面）⇒ 那一问没到那台：同够不到。
fn no_door() -> Said {
    // `offline`：能证明那一问没到那台（同 `remote_ask` 够不到那一档），算没回执、接上照原编号再交，不说成那台拒了。
    Said::new("offline", copy_core::copy_text("reason.code.bug", &[]))
}

/// 生产那一份宿主：问那台经装上的门；推经进程里那条 `changed` 通道；断没断照机器状态。
struct Prod;

impl Host for Prod {
    fn put(&self, req: SessionQueuePutReq) -> Fut<'static, Result<QueuePut, Said>> {
        match DOOR.get() {
            Some(d) => d.put(req),
            None => Box::pin(async { Err(no_door()) }),
        }
    }
    fn cancel(&self, req: SessionQueueCancelReq) -> Fut<'static, Result<QueueCancelled, Said>> {
        match DOOR.get() {
            Some(d) => d.cancel(req),
            None => Box::pin(async { Err(no_door()) }),
        }
    }
    fn read(&self, req: SessionQueueReadReq) -> Fut<'static, Result<QueueList, Said>> {
        match DOOR.get() {
            Some(d) => d.read(req),
            None => Box::pin(async { Err(no_door()) }),
        }
    }
    fn push(&self, shown: OutboxShown) {
        crate::wire::pushed::push(cmd_wire::frame::Changed::Outbox {
            key: shown.sid.to_string(),
            body: Some(shown),
        });
    }
    fn down(&self, machine: &Machine) -> Option<(String, String)> {
        let name = machine.host_name()?;
        let all = crate::control::machine_state::read();
        let m = all.get(name)?;
        (!m.linked).then(|| (m.held_said.clone(), m.withdraw_held.clone()))
    }
    fn now(&self) -> i64 {
        i64::try_from(crate::common::time::now_ms()).unwrap_or(i64::MAX)
    }
}

/// 落盘的一句：核心那几格 ＋ 那台 ＋ 附件编号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Held {
    machine: Machine,
    #[serde(flatten)]
    line: Line,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<String>,
}

/// 整份（第 1 版）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    lines: Vec<Held>,
}

const DOC: crate::common::own_state::Doc<Saved> =
    crate::common::own_state::Doc::of(&relay_route_core::OUTBOX_FILE);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 一条会话：那台 ＋ sid。
type Key = (Machine, String);

#[derive(Default)]
struct State {
    lines: Vec<Held>,
    live: HashMap<String, Live>,
    /// 在飞时已离开待发的那几句为什么离开 ＋ 离开时那一句（那一问回来照它 `settle`、照它记结局）。
    gone: HashMap<String, (Where, Held)>,
    landed: Vec<(Key, OutboxLanded)>,
    ends: Vec<(Key, OutboxNote)>,
    next_n: u64,
    /// 说一句那一问在等的（那一句先有了结局就当场回）。
    waiters: HashMap<String, Vec<tokio::sync::oneshot::Sender<OutboxEnd>>>,
    /// 盘上那一份读不懂（不覆盖，命令一律拒）。
    broken: Option<Said>,
    /// 各台上一次所知连没连着（接上 ＝ 由假变真）。
    linked: HashMap<String, bool>,
}

impl State {
    fn at(&self, id: &str) -> Option<usize> {
        self.lines.iter().position(|h| h.line.id == id)
    }
    fn live_of(&self, id: &str) -> Live {
        self.live.get(id).copied().unwrap_or_default()
    }
    fn lines_of(&self, k: &Key) -> Vec<Line> {
        self.lines
            .iter()
            .filter(|h| h.machine == k.0 && h.line.sid == k.1)
            .map(|h| h.line.clone())
            .collect()
    }
    /// 那一句离开待发；在飞 ⇒ 记下为什么离开（那一问回来照它）。原来不在 ⇒ `None`。
    fn leave(&mut self, id: &str, why: Where) -> Option<Held> {
        let i = self.at(id)?;
        let h = self.lines.remove(i);
        if self.live_of(id).flying {
            self.gone.insert(id.to_string(), (why, h.clone()));
        }
        Some(h)
    }
    fn note(&mut self, k: &Key, h: &Held, what: OutboxNoteAt) {
        self.push_note(
            k,
            h.line.id.clone(),
            h.line.text.clone(),
            h.line.rewind.as_ref().map(|r| r.to.clone()),
            !h.attachments.is_empty(),
            what,
        );
    }
    /// 已离开待发、还在回执先到那几句里的那一句的结局（它的回退 · 附件随回执那一刻已不在）。
    fn note_landed(&mut self, k: &Key, l: &OutboxLanded, what: OutboxNoteAt) {
        self.push_note(k, l.id.clone(), l.text.clone(), None, false, what);
    }
    fn push_note(
        &mut self,
        k: &Key,
        id: String,
        text: String,
        rewind_to: Option<String>,
        carried: bool,
        what: OutboxNoteAt,
    ) {
        self.next_n += 1;
        let n = OutboxNote {
            n: self.next_n,
            id,
            text,
            rewind_to,
            carried,
            what,
        };
        self.ends.push((k.clone(), n));
        let mine = self.ends.iter().filter(|(x, _)| x == k).count();
        if mine > ENDS_KEEP {
            if let Some(i) = self.ends.iter().position(|(x, _)| x == k) {
                self.ends.remove(i);
            }
        }
    }
    fn resolve(&mut self, id: &str, end: &OutboxEnd) {
        for tx in self.waiters.remove(id).unwrap_or_default() {
            if tx.send(end.clone()).is_err() {
                tracing::trace!("[outbox] {id} 的结局到了，等它的那一问已经走了");
            }
        }
    }
    fn unland(&mut self, k: &Key, gone: impl Fn(&str) -> bool) {
        self.landed.retain(|(x, l)| !(x == k && gone(&l.id)));
    }
}

fn key_of(machine: &Machine, sid: &Sid) -> Key {
    (machine.clone(), sid.to_string())
}

fn sid_of(k: &Key) -> Sid {
    Sid::try_from(k.1.clone()).expect("待发里的 sid 收进来（说 · 迁 · 读盘）时都核过")
}

/// 结局簿那一格的写法里那一句的码：读不懂。
fn unreadable(why: &Said) -> Said {
    Said::new("outbox_unreadable", why.clone())
}

/// 铸一个编号：`monitor-` ＋ 32 位十六进制（合输入队编号的值域）。
fn mint(text: &str) -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    let mut out = String::from("monitor-");
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write(text.as_bytes());
        h.write_u64(i);
        h.write_u64(crate::common::time::now_ms());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// 那一问回来的 ⇒ 核心认的那一形。
fn reply_of<'a>(got: &'a Result<QueuePut, Said>) -> PutReply<'a> {
    match got {
        Ok(p) => PutReply::Receipt { said: &p.said },
        Err(s) => match s.code.as_deref() {
            Some(code) => PutReply::Code {
                code,
                said: &s.said,
            },
            None => PutReply::NoAnswer { said: &s.said },
        },
    }
}

fn detail_of(s: &Said) -> String {
    s.written
        .clone()
        .or_else(|| s.raw.clone())
        .unwrap_or_default()
}

/// 这台的那张桌子。
pub struct Desk {
    host: Arc<dyn Host>,
    own: Own,
    st: Mutex<State>,
}

static DESK: std::sync::OnceLock<Arc<Desk>> = std::sync::OnceLock::new();

/// 头一条命令来时起（读盘 · 跟着机器状态 · 照此刻连着的各台与本机接上一次）。
fn desk_with(own: &Own) -> Arc<Desk> {
    DESK.get_or_init(|| {
        let d = Desk::open(Arc::new(Prod), own.clone());
        d.follow();
        d.wake();
        d
    })
    .clone()
}

impl Desk {
    /// 读盘起一张桌子（不跟机器状态；判据直接用）。
    pub fn open(host: Arc<dyn Host>, own: Own) -> Arc<Desk> {
        // 结局的号从此刻起数（不落盘：后端重启后也比重启前的大，界面认到的号不会吞掉新的）。
        let mut st = State {
            next_n: u64::try_from(host.now()).unwrap_or(0).saturating_mul(1000),
            ..State::default()
        };
        match own.at_home(DOC.rel) {
            Ok(file) => {
                use crate::common::own_state::Read;
                match DOC.read(file.as_path()) {
                    Read::Absent => {}
                    Read::Present(s) => {
                        st.lines = s
                            .lines
                            .into_iter()
                            .filter(|h| Sid::try_from(h.line.sid.clone()).is_ok())
                            .collect();
                    }
                    Read::Unreadable(why) => {
                        tracing::warn!(target: "outbox", reason = %why.said, "outbox unreadable; not overwriting");
                        st.broken = Some(why);
                    }
                }
            }
            Err(why) => st.broken = Some(why),
        }
        Arc::new(Desk {
            host,
            own,
            st: Mutex::new(st),
        })
    }

    fn check(&self) -> Result<(), Said> {
        match &lock(&self.st).broken {
            Some(why) => Err(unreadable(why)),
            None => Ok(()),
        }
    }

    /// 整份写回（锁里；读不懂的那一份不覆盖）。
    fn save(&self, st: &State) {
        if st.broken.is_some() {
            return;
        }
        if let Err(e) = self.write(&Saved {
            lines: st.lines.clone(),
        }) {
            tracing::warn!("[outbox] 待发没落上盘：{}", e.logged());
        }
    }

    fn write(&self, s: &Saved) -> Result<(), Said> {
        let own = &self.own;
        let dir = own.home_dir()?;
        own.ensure_dir(&dir).map_err(|e| {
            Said::with_raw(
                copy_core::copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &dir.as_path().display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            )
        })?;
        let held = own.lock(&dir)?;
        DOC.write(own, &dir, &held, s)
    }

    /// 那条会话此刻的成品（连还没认的结局）。
    fn shown(&self, st: &State, k: &Key) -> OutboxShown {
        let now = self.host.now();
        let down = self.host.down(&k.0);
        let lines = st.lines_of(k);
        let rows = lines
            .iter()
            .map(|l| {
                let d = down.as_ref().map(|(h, w)| core::Down {
                    held_said: h,
                    withdraw_held: w,
                });
                let r = core::row(l, st.live_of(&l.id), d, now);
                OutboxRow {
                    id: r.id,
                    text: r.text,
                    said: r.said,
                    tone: match r.tone {
                        Tone::Plain => OutboxTone::Plain,
                        Tone::Faint => OutboxTone::Faint,
                        Tone::Refused => OutboxTone::Refused,
                    },
                    withdrawable: r.withdrawable,
                }
            })
            .collect();
        let mut edit_held = Vec::new();
        let mut edit_unclear = Vec::new();
        for to in lines
            .iter()
            .filter_map(|l| l.rewind.as_ref().map(|r| r.to.clone()))
        {
            if core::edit_held(&lines, &to) && !edit_held.contains(&to) {
                edit_held.push(to.clone());
            }
            if core::edit_unclear(&lines, &to) && !edit_unclear.contains(&to) {
                edit_unclear.push(to);
            }
        }
        OutboxShown {
            machine: k.0.clone(),
            sid: sid_of(k),
            rows,
            landed: st
                .landed
                .iter()
                .filter(|(x, _)| x == k)
                .map(|(_, l)| l.clone())
                .collect(),
            edit_held,
            edit_unclear,
            ends: st
                .ends
                .iter()
                .filter(|(x, _)| x == k)
                .map(|(_, n)| n.clone())
                .collect(),
        }
    }

    fn push(&self, st: &State, k: &Key) {
        self.host.push(self.shown(st, k));
    }

    /// `outbox-view`。
    pub fn view(&self, req: OutboxViewReq) -> Result<OutboxShown, Said> {
        self.check()?;
        let st = lock(&self.st);
        Ok(self.shown(&st, &key_of(&req.machine, &req.sid)))
    }

    /// `outbox-ack`：认到第几号（含）的那几条结局丢掉。
    pub fn ack(&self, req: OutboxAckReq) -> Result<(), Said> {
        self.check()?;
        let k = key_of(&req.machine, &req.sid);
        let mut st = lock(&self.st);
        let before = st.ends.len();
        st.ends.retain(|(x, n)| !(x == &k && n.n <= req.upto));
        if st.ends.len() != before {
            self.push(&st, &k);
        }
        Ok(())
    }

    /// `outbox-say`：认同一句或铸一句，交一次（那一句正在飞 ⇒ 等它那一问），回这一次的结局。
    pub async fn say(self: &Arc<Self>, req: OutboxSayReq) -> Result<OutboxEnd, Said> {
        self.check()?;
        let k = key_of(&req.machine, &req.sid);
        let (id, rx, fly) = {
            let mut st = lock(&self.st);
            let now = self.host.now();
            let lines = st.lines_of(&k);
            let same =
                core::same_as(&lines, &req.text, req.rewind.as_ref(), now).map(|l| l.id.clone());
            let id = match same {
                Some(id) => {
                    if let Some(i) = st.at(&id) {
                        st.lines[i].line.refused = None;
                    }
                    id
                }
                None => {
                    let id = mint(&req.text);
                    st.lines.push(Held {
                        machine: req.machine.clone(),
                        line: Line {
                            id: id.clone(),
                            sid: req.sid.to_string(),
                            text: req.text.clone(),
                            rewind: req.rewind.clone(),
                            born_ms: Some(now),
                            ..Line::default()
                        },
                        attachments: req.attachments.clone(),
                    });
                    id
                }
            };
            let (tx, rx) = tokio::sync::oneshot::channel::<OutboxEnd>();
            st.waiters.entry(id.clone()).or_default().push(tx);
            let fly = !st.live_of(&id).flying;
            if fly {
                // 收进待发、头一问还没交出去的那一下也算在飞。
                st.live.entry(id.clone()).or_default().flying = true;
            }
            self.save(&st);
            self.push(&st, &k);
            (id, rx, fly)
        };
        if fly {
            let me = self.clone();
            let id = id.clone();
            tokio::spawn(async move { me.deliver(&id).await });
        }
        Ok(rx.await.unwrap_or(OutboxEnd::None {
            said: copy_core::copy_text("beQueue.said.noAnswer", &[]),
        }))
    }

    /// 交一次（照原编号）：记在飞 · 交出去过，问 put；`cut` ⇒ 读名单；结局落到那一句上、落盘、推、回给在等的。
    async fn deliver(self: &Arc<Self>, id: &str) {
        let (req, k) = {
            let mut st = lock(&self.st);
            let Some(i) = st.at(id) else {
                // 头一问还没交出去它就离开了（撤成了 · 本地拿掉）：没交出去过，在等的照它为什么离开回。
                st.live.remove(id);
                let end = match st.gone.remove(id) {
                    Some((Where::WentIn, _)) => OutboxEnd::Sent,
                    Some((Where::Recalled, _)) => OutboxEnd::Cancelled,
                    _ => OutboxEnd::None {
                        said: copy_core::copy_text("beQueue.said.noAnswer", &[]),
                    },
                };
                st.resolve(id, &end);
                return;
            };
            st.live.entry(id.to_string()).or_default().flying = true;
            st.lines[i].line.handed = true;
            let h = st.lines[i].clone();
            let k: Key = (h.machine.clone(), h.line.sid.clone());
            self.save(&st);
            self.push(&st, &k);
            let req = SessionQueuePutReq {
                machine: h.machine.clone(),
                sid: sid_of(&k),
                id: h.line.id.clone(),
                end: END.to_string(),
                text: h.line.text.clone(),
                attachments: h.attachments.clone(),
                rewind: h.line.rewind.clone(),
            };
            (req, k)
        };
        let got = self.host.put(req).await;
        let end = match core::put_try(reply_of(&got)).end() {
            Some(e) => e,
            None => {
                let read = self
                    .host
                    .read(SessionQueueReadReq {
                        machine: k.0.clone(),
                        sid: sid_of(&k),
                    })
                    .await;
                core::after_cut(read.as_ref().map_err(|s| s.said.as_str()), id)
            }
        };
        let mut st = lock(&self.st);
        if let Some(l) = st.live.get_mut(id) {
            l.flying = false;
        }
        let left = st.gone.remove(id);
        let (at, was) = if st.at(id).is_some() {
            (Where::Here, None)
        } else {
            match left {
                Some((w, h)) => (w, Some(h)),
                None => (Where::Dropped, None),
            }
        };
        let reply = self.settle(&mut st, &k, id, at, end, was);
        st.live.retain(|_, l| l.flying || l.asking);
        st.resolve(id, &reply);
        self.save(&st);
        self.push(&st, &k);
    }

    /// 交一次的结局落到那一句上 ⇒ 回给在等的那一个结局。
    fn settle(
        &self,
        st: &mut State,
        k: &Key,
        id: &str,
        at: Where,
        end: PutEnd,
        was: Option<Held>,
    ) -> OutboxEnd {
        let reply = match &end {
            PutEnd::Receipt { said } => OutboxEnd::Receipt { said: said.clone() },
            PutEnd::Sent => OutboxEnd::Sent,
            PutEnd::Refused { said } => OutboxEnd::Refused { said: said.clone() },
            PutEnd::NoReceipt { said } => OutboxEnd::None { said: said.clone() },
            PutEnd::Unclear => OutboxEnd::Unclear,
        };
        let note_of = |end: &PutEnd| match end {
            PutEnd::Receipt { said } => Some(OutboxNoteAt::Receipt { said: said.clone() }),
            PutEnd::Sent => Some(OutboxNoteAt::Sent),
            PutEnd::Refused { said } => Some(OutboxNoteAt::Refused { said: said.clone() }),
            PutEnd::Unclear => Some(OutboxNoteAt::Unclear),
            PutEnd::NoReceipt { .. } => None,
        };
        match core::settle(at, end.clone()) {
            Settle::Land { said } => {
                if let Some(h) = st.leave(id, Where::WentIn) {
                    st.landed.push((
                        k.clone(),
                        OutboxLanded {
                            id: h.line.id.clone(),
                            text: h.line.text.clone(),
                            said: said.clone(),
                        },
                    ));
                    st.note(k, &h, OutboxNoteAt::Receipt { said });
                }
                reply
            }
            Settle::Sent => {
                if let Some(h) = st.leave(id, Where::WentIn) {
                    st.note(k, &h, OutboxNoteAt::Sent);
                }
                reply
            }
            Settle::Refuse { said } => {
                if let Some(i) = st.at(id) {
                    st.lines[i].line.refused = Some(said.clone());
                    let h = st.lines[i].clone();
                    st.note(k, &h, OutboxNoteAt::Refused { said });
                }
                reply
            }
            Settle::Unclear => {
                if let Some(i) = st.at(id) {
                    st.lines[i].line.unclear = true;
                    let h = st.lines[i].clone();
                    st.note(k, &h, OutboxNoteAt::Unclear);
                }
                reply
            }
            Settle::Keep { .. } => reply,
            Settle::Gone { announce, .. } => {
                // 那一句已不在待发里：结局照常交的（首问撤没答复本地拿掉）照离开时那一句记一条。
                if let (true, Some(what), Some(h)) = (announce, note_of(&end), was.as_ref()) {
                    st.note(k, h, what);
                }
                match at {
                    Where::WentIn => OutboxEnd::Sent,
                    Where::Recalled => OutboxEnd::Cancelled,
                    _ => reply,
                }
            }
        }
    }

    /// 那台说这几个编号已送进那条会话：离开待发、记结局 `sent`、在等的当场回。
    fn went_in(&self, st: &mut State, k: &Key, ids: &[String]) {
        let lines = st.lines_of(k);
        let gone: Vec<String> = core::went_in(&lines, ids)
            .into_iter()
            .map(String::from)
            .collect();
        for id in &gone {
            if let Some(h) = st.leave(id, Where::WentIn) {
                st.note(k, &h, OutboxNoteAt::Sent);
                st.resolve(id, &OutboxEnd::Sent);
            }
        }
        st.unland(k, |x| ids.iter().any(|i| i == x));
    }

    /// `outbox-listed`：名单里的编号。
    pub fn listed(&self, req: OutboxListedReq) -> Result<(), Said> {
        self.check()?;
        let k = key_of(&req.machine, &req.sid);
        let mut st = lock(&self.st);
        self.went_in(&mut st, &k, &req.sent);
        st.unland(&k, |x| req.queued.iter().any(|i| i == x));
        self.save(&st);
        self.push(&st, &k);
        Ok(())
    }

    /// `outbox-withdraw`：照核心问不问那台；问了照答复收。
    pub async fn withdraw(
        self: &Arc<Self>,
        req: OutboxWithdrawReq,
    ) -> Result<OutboxWithdrawn, Said> {
        self.check()?;
        let k = key_of(&req.machine, &req.sid);
        let id = req.id.clone();
        let resumed = {
            let mut st = lock(&self.st);
            let Some(i) = st
                .at(&id)
                .filter(|&i| st.lines[i].machine == k.0 && st.lines[i].line.sid == k.1)
            else {
                return Ok(OutboxWithdrawn::Ignored);
            };
            let plan = core::withdraw_plan(&st.lines[i].line, st.live_of(&id));
            match plan {
                WithdrawPlan::Ignore => return Ok(OutboxWithdrawn::Ignored),
                WithdrawPlan::Back => {
                    let h = st.leave(&id, Where::Recalled).expect("刚找到它");
                    st.note(&k, &h, OutboxNoteAt::Back { queue: None });
                    st.resolve(&id, &OutboxEnd::Cancelled);
                    self.save(&st);
                    self.push(&st, &k);
                    return Ok(OutboxWithdrawn::Back { queue: None });
                }
                WithdrawPlan::LostUnclear => {
                    let h = st.leave(&id, Where::Dropped).expect("刚找到它");
                    let said = copy_core::copy_text("beQueue.said.unclear", &[]);
                    st.note(
                        &k,
                        &h,
                        OutboxNoteAt::Lost {
                            said: said.clone(),
                            detail: String::new(),
                        },
                    );
                    self.save(&st);
                    self.push(&st, &k);
                    return Ok(OutboxWithdrawn::Lost {
                        said,
                        detail: String::new(),
                    });
                }
                WithdrawPlan::Ask { resumed } => {
                    st.lines[i].line.withdrawing = true;
                    st.live.entry(id.clone()).or_default().asking = true;
                    self.save(&st);
                    self.push(&st, &k);
                    resumed
                }
            }
        };
        let got = self
            .host
            .cancel(SessionQueueCancelReq {
                machine: k.0.clone(),
                sid: sid_of(&k),
                id: id.clone(),
            })
            .await;
        let mut st = lock(&self.st);
        if let Some(l) = st.live.get_mut(&id) {
            l.asking = false;
        }
        let out = match core::withdraw_end(resumed, got.as_ref().map_err(|s| s.said.as_str())) {
            WithdrawEnd::Back => {
                let queue = got.as_ref().ok().map(|c| c.queue.clone());
                if let Some(h) = st.leave(&id, Where::Recalled) {
                    st.note(
                        &k,
                        &h,
                        OutboxNoteAt::Back {
                            queue: queue.clone(),
                        },
                    );
                    st.resolve(&id, &OutboxEnd::Cancelled);
                } else if let Some(l) = st
                    .landed
                    .iter()
                    .find(|(x, l)| x == &k && l.id == id)
                    .map(|(_, l)| l.clone())
                {
                    // 撤那一问在路上时回执先到（已挪进回执先到的那几句、记了回执）：那台答撤成了 ⇒ 照样记一条撤成了，
                    //   界面照它把字放回框（编辑那一句的回退随回执那一刻已不在，字回输入框，同「草稿已不在」）。
                    st.note_landed(
                        &k,
                        &l,
                        OutboxNoteAt::Back {
                            queue: queue.clone(),
                        },
                    );
                }
                st.unland(&k, |x| x == id);
                OutboxWithdrawn::Back { queue }
            }
            WithdrawEnd::In { said } => {
                let queue = got.as_ref().map(|c| c.queue.clone()).unwrap_or_default();
                let h = st.at(&id).map(|i| st.lines[i].clone());
                self.went_in(&mut st, &k, std::slice::from_ref(&id));
                if let Some(h) = h {
                    st.note(
                        &k,
                        &h,
                        OutboxNoteAt::In {
                            said: said.clone(),
                            queue: queue.clone(),
                        },
                    );
                }
                OutboxWithdrawn::In { said, queue }
            }
            WithdrawEnd::Lost { said, keep } => {
                let detail = got.as_ref().err().map(detail_of).unwrap_or_default();
                let h = if keep {
                    st.at(&id).map(|i| st.lines[i].clone())
                } else {
                    st.leave(&id, Where::Dropped)
                };
                if let Some(h) = h {
                    st.note(
                        &k,
                        &h,
                        OutboxNoteAt::Lost {
                            said: said.clone(),
                            detail: detail.clone(),
                        },
                    );
                }
                OutboxWithdrawn::Lost { said, detail }
            }
        };
        st.live.retain(|_, l| l.flying || l.asking);
        self.save(&st);
        self.push(&st, &k);
        Ok(out)
    }

    /// 那台接上了：它名下每一句照 `due` 重交 · 接着问撤。
    pub fn up(self: &Arc<Self>, machine: &Machine) {
        let (resend, ask) = {
            let mut st = lock(&self.st);
            if st.broken.is_some() {
                return;
            }
            let now = self.host.now();
            let mut resend = Vec::new();
            let mut ask = Vec::new();
            for h in st.lines.iter().filter(|h| &h.machine == machine) {
                match core::due(&h.line, st.live_of(&h.line.id), now) {
                    Due::Resend => resend.push(h.line.id.clone()),
                    Due::AskWithdraw => ask.push((h.line.sid.clone(), h.line.id.clone())),
                    Due::Leave => {}
                }
            }
            for id in &resend {
                st.live.entry(id.clone()).or_default().flying = true;
            }
            (resend, ask)
        };
        for id in resend {
            let me = self.clone();
            tokio::spawn(async move { me.deliver(&id).await });
        }
        for (sid, id) in ask {
            let Ok(sid) = Sid::try_from(sid) else {
                continue;
            };
            let me = self.clone();
            let req = OutboxWithdrawReq {
                machine: machine.clone(),
                sid,
                id,
            };
            tokio::spawn(async move {
                if let Err(e) = me.withdraw(req).await {
                    tracing::warn!("[outbox] 接上接着问撤没成：{}", e.logged());
                }
            });
        }
    }

    /// 那台的机器状态变了：连没连着翻了 ⇒ 由假变真接上一次；它名下各会话的成品都重推（断着那一行照它成品的那两句）。
    pub fn moved(self: &Arc<Self>, machine: &str, linked: bool) {
        let at = Machine::named(machine);
        let came_up = {
            let mut st = lock(&self.st);
            let was = st
                .linked
                .insert(machine.to_string(), linked)
                .unwrap_or(false);
            let mut keys: Vec<Key> = st
                .lines
                .iter()
                .filter(|h| h.machine == at)
                .map(|h| (h.machine.clone(), h.line.sid.clone()))
                .collect();
            keys.dedup();
            for k in &keys {
                self.push(&st, k);
            }
            linked && !was
        };
        if came_up {
            self.up(&at);
        }
    }

    /// 起来那一下：本机 ＋ 此刻连着的各台各接上一次。
    fn wake(self: &Arc<Self>) {
        self.up(&Machine::local());
        for (name, m) in crate::control::machine_state::read() {
            lock(&self.st).linked.insert(name.clone(), m.linked);
            if m.linked {
                self.up(&Machine::named(name));
            }
        }
    }

    /// 跟着机器状态（落后丢了几件 ⇒ 照此刻那张表各台再看一次）。在异步运行时里调一次。
    fn follow(self: &Arc<Self>) {
        let me = self.clone();
        let mut rx = crate::control::machine_state::changes().subscribe();
        tokio::spawn(async move {
            use tokio::sync::broadcast::error::RecvError;
            loop {
                match rx.recv().await {
                    Ok(m) => me.moved(&m.machine, m.state.linked),
                    Err(RecvError::Lagged(_)) => {
                        for (name, m) in crate::control::machine_state::read() {
                            me.moved(&name, m.linked);
                        }
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
    }

    /// `outbox-adopt`：旧版界面本地存储那一格逐句核形收下（5.2.0 起有，5.4.0 删）。
    pub fn adopt(self: &Arc<Self>, req: OutboxAdoptReq) -> Result<OutboxAdopted, Said> {
        self.check()?;
        let mut took = 0u32;
        let mut dropped = 0u32;
        let mut keys: Vec<Key> = Vec::new();
        let mut st = lock(&self.st);
        let Some(map) = req.pending.as_object() else {
            return Ok(OutboxAdopted { took, dropped });
        };
        for (key, list) in map {
            let Some((machine, _)) = key.split_once('\u{0}') else {
                tracing::warn!("[outbox] 旧版待发那一格的键认不出（没有那台），丢掉：{key}");
                dropped += list.as_array().map_or(1, |l| l.len() as u32);
                continue;
            };
            let machine = Machine::named(machine);
            for v in list.as_array().map(Vec::as_slice).unwrap_or_default() {
                let old = match old_line(v) {
                    Ok(l) => l,
                    Err(field) => {
                        tracing::warn!("[outbox] 旧版的一句待发 {field} 那一格形状不对，丢掉：{v}");
                        dropped += 1;
                        continue;
                    }
                };
                if st.at(&old.0.id).is_some() {
                    continue;
                }
                let k: Key = (machine.clone(), old.0.sid.clone());
                if !keys.contains(&k) {
                    keys.push(k);
                }
                st.lines.push(Held {
                    machine: machine.clone(),
                    line: old.0,
                    attachments: old.1,
                });
                took += 1;
            }
        }
        if took > 0 {
            self.save(&st);
            for k in &keys {
                self.push(&st, k);
            }
        }
        drop(st);
        // 收下的那几台：本机 · 此刻连着的当场接上一次（桌子起来那一下它们还不在待发里）。
        let mut machines: Vec<Machine> = keys.into_iter().map(|k| k.0).collect();
        machines.dedup();
        for m in machines {
            let linked = lock(&self.st)
                .linked
                .get(&m.to_string())
                .copied()
                .unwrap_or(false);
            if m.is_local() || linked {
                self.up(&m);
            }
        }
        Ok(OutboxAdopted { took, dropped })
    }
}

/// 旧版一句待发 ⇒ 核心那几格 ＋ 附件；哪一格形状不对 ⇒ 那一格的名字（旧版界面 `badField` 那一套：
/// id · sid · text · attachments · bornMs 必有；refused · withdrawing · unclear · rewind 可缺、有就得对）。旧版没记交没交出去过 ⇒ 当交出去过。
fn old_line(v: &serde_json::Value) -> Result<(Line, Vec<String>), &'static str> {
    let o = v.as_object().ok_or("item")?;
    let s = |k: &'static str| o.get(k).and_then(|x| x.as_str()).map(String::from).ok_or(k);
    let id = s("id")?;
    let sid = s("sid")?;
    if Sid::try_from(sid.clone()).is_err() {
        return Err("sid");
    }
    let text = s("text")?;
    let attachments = o
        .get("attachments")
        .and_then(|a| a.as_array())
        .and_then(|a| {
            a.iter()
                .map(|x| x.as_str().map(String::from))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or("attachments")?;
    let refused = match o.get("refused") {
        None => None,
        Some(x) => Some(x.as_str().ok_or("refused")?.to_string()),
    };
    let flag = |k: &'static str| match o.get(k) {
        None => Ok(false),
        Some(serde_json::Value::Bool(true)) => Ok(true),
        Some(_) => Err(k),
    };
    let withdrawing = flag("withdrawing")?;
    let unclear = flag("unclear")?;
    let born_ms = o
        .get("bornMs")
        .and_then(|x| x.as_f64())
        .filter(|f| f.is_finite())
        .ok_or("bornMs")? as i64;
    let rewind = match o.get("rewind") {
        None => None,
        Some(r) => Some(serde_json::from_value::<Rewind>(r.clone()).map_err(|_| "rewind")?),
    };
    Ok((
        Line {
            id,
            sid,
            text,
            rewind,
            born_ms: Some(born_ms),
            refused,
            withdrawing,
            unclear,
            handed: true,
            opening: false,
        },
        attachments,
    ))
}

// ── 六条 typed 命令：只有界面问、没有 Rust 客户端 ⇒ 名字写在这一处（类型住 `cmd_wire::sessions::record::queue`）──

crate::wire::typed::codes! {
    /// outbox-* 那几条的码。
    pub enum OutboxErr {
        /// 那台的家目录解析不出来 · 写没成。
        IoFailed = "io_failed",
        /// 盘上那一份待发读不懂（不覆盖）。
        OutboxUnreadable = "outbox_unreadable",
    }
}

use crate::wire::typed::{needs, of_fail, Command, Cx, Handle};

fn fail(s: Said) -> OutboxErr {
    of_fail(s, OutboxErr::IoFailed)
}

/// `outbox-say`。
pub struct OutboxSay;
impl Command for OutboxSay {
    const NAME: &'static str = "outbox-say";
    type Req = OutboxSayReq;
    type Reply = OutboxEnd;
    type Err = OutboxErr;
}
impl Handle for OutboxSay {
    type Needs = needs::Own;
    async fn run(req: OutboxSayReq, cx: Cx<Self::Needs>) -> Result<OutboxEnd, OutboxErr> {
        desk_with(&cx.needs).say(req).await.map_err(fail)
    }
}

/// `outbox-withdraw`。
pub struct OutboxWithdraw;
impl Command for OutboxWithdraw {
    const NAME: &'static str = "outbox-withdraw";
    type Req = OutboxWithdrawReq;
    type Reply = OutboxWithdrawn;
    type Err = OutboxErr;
}
impl Handle for OutboxWithdraw {
    type Needs = needs::Own;
    async fn run(
        req: OutboxWithdrawReq,
        cx: Cx<Self::Needs>,
    ) -> Result<OutboxWithdrawn, OutboxErr> {
        desk_with(&cx.needs).withdraw(req).await.map_err(fail)
    }
}

/// `outbox-listed`。
pub struct OutboxListed;
impl Command for OutboxListed {
    const NAME: &'static str = "outbox-listed";
    type Req = OutboxListedReq;
    type Reply = ();
    type Err = OutboxErr;
}
impl Handle for OutboxListed {
    type Needs = needs::Own;
    async fn run(req: OutboxListedReq, cx: Cx<Self::Needs>) -> Result<(), OutboxErr> {
        desk_with(&cx.needs).listed(req).map_err(fail)
    }
}

/// `outbox-ack`。
pub struct OutboxAck;
impl Command for OutboxAck {
    const NAME: &'static str = "outbox-ack";
    type Req = OutboxAckReq;
    type Reply = ();
    type Err = OutboxErr;
}
impl Handle for OutboxAck {
    type Needs = needs::Own;
    async fn run(req: OutboxAckReq, cx: Cx<Self::Needs>) -> Result<(), OutboxErr> {
        desk_with(&cx.needs).ack(req).map_err(fail)
    }
}

/// `outbox-view`。
pub struct OutboxView;
impl Command for OutboxView {
    const NAME: &'static str = "outbox-view";
    type Req = OutboxViewReq;
    type Reply = OutboxShown;
    type Err = OutboxErr;
}
impl Handle for OutboxView {
    type Needs = needs::Own;
    async fn run(req: OutboxViewReq, cx: Cx<Self::Needs>) -> Result<OutboxShown, OutboxErr> {
        desk_with(&cx.needs).view(req).map_err(fail)
    }
}

/// `outbox-adopt`（5.2.0 起有，5.4.0 删）。
pub struct OutboxAdopt;
impl Command for OutboxAdopt {
    const NAME: &'static str = "outbox-adopt";
    type Req = OutboxAdoptReq;
    type Reply = OutboxAdopted;
    type Err = OutboxErr;
}
impl Handle for OutboxAdopt {
    type Needs = needs::Own;
    async fn run(req: OutboxAdoptReq, cx: Cx<Self::Needs>) -> Result<OutboxAdopted, OutboxErr> {
        desk_with(&cx.needs).adopt(req).map_err(fail)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/record/outbox_desk_tests.rs"]
mod tests;
