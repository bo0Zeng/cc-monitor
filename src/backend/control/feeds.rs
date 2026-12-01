//! **各台的常驻流归本机后端**：机器表里要连的那几台各起一条（`resident_client::feed`，手机同一条循环），
//! 循环交的那一态直接进机器状态（`control/machine_state.rs`，推 `changed {machine}`）—— 没有谁再从外面交「这一轮怎么了」。
//!
//! - 怎么够到一台只看这一端的机器表（按名字组请求，[`crate::dial::dial_named`]），链路是池里那条 SSH（[`Pool`]）。
//! - 装后端只在 connect 那一支里（[`Transport::install`]）：接不上或接上的不是这一版 ⇒ 先 `deploy-install` 那一趟
//!   （`control/machines/deploy_plan.rs::answer_install`，每一步记进机器状态），再 `--resident-ensure [--replace]`。
//!   带着哪几格后端字节是 monitor 落在盘上的那一份清单（[`deploy_contract::SLOTS_MANIFEST`]）。
//! - 机器表一改（`machines::ring`）就对齐（[`align`]）：新来的起、没了的收；机器页「停」那一台停着（[`hold`]），「起」/［重试］叫醒（[`resume`]）。
//! - 版本号：那台 hello 自报的那一格（`version`；没带 ⇒ 空）。
//! - 那台流上的事原样转给连着本机后端的每条流连接（[`Relay`]，生产 ＝ 每一份 watcher 的出方向，由 `stream/entry.rs` 接上）：
//!   每条连接先它的 hello、再流上的帧、丢了一行一格 `gap`、断了一帧 `ended`（`relayed` 帧，`cmd_wire::frame::Relayed`）。
//!   断的那一刻先给那台活的 · 可重连的每一条转一帧 `session_left`（说不清），这一端记着那台说过的会话（共享核心的会话簿）。
//!   转出去之前，每一格 `relayed` 先交挂着的每一只看（`wire::relay_tap`；谁挂、挂来做什么 feeds 不认得）。
//! - 那台的会话簿 · 活卡板由这一端折（[`Folds`]，壳不折）：每一行会话帧原样转，改整条的那几种（宣告 · 状态 · 离开 · 运行表 · 清单报完了）紧跟一格 `seats`（那一条此刻整条）；
//!   `live_card` 不原样转、折好转一格 `live`（[`fold_line`]）；断的那一刻板清空、清单报完了作废（[`ended_now`]）。
//!   新连上来的流先收此刻接着的各台的 hello、紧跟那台整本（[`attached_hellos`]），不然它收不到那台这一条连接的开头。
//!   那台接上 · 断了（断了排在 `ended` 之后）还从同一个口推一帧 `changed {groups}`：两端照它重问组，断了那台那一半照上次所知出。
//! - 在看名单：每台一张名单台（[`Desk`]，随这个进程一直留着，那台换连接重报）；连着本机后端的各条流报那台的名单
//!   （`stream-watch` 信封带 `machine`，[`watch_at`]），并起来交那张台；那条流走了它那一份摘掉（[`Watching`]）。

use crate::common::time::Tz;
use crate::wire::stamp::Received as _;
use crate::wire::{Frame, FrameMake as _};
use cmd_wire::frame::SessionSeats;
use cmd_wire::frame::{Changed, Relayed};
use cmd_wire::machine::{MachineState, MachineStopReq, MachineStopped, MachineWakeReq};
use cmd_wire::machines::dial::Captured;
use cmd_wire::sessions::record::watch::{BranchHeld, WatchAsk, WatchFrom};
use face_core::book::SessionBook;
use face_core::live::Board;
use resident_client::feed::{self, Boxed, Config, Event, Feed, Problem, Progress, Transport};
use resident_client::watch::Desk;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::dial::probe::Dial as _;
pub(crate) use crate::dial::probe::Pipe;

/// 握手每一行等多久（同测试连接 · 手机：冷启要起常驻、读盘，给足）。
#[expect(
    clippy::disallowed_methods,
    reason = "不是本后端的定时器：交给连常驻那一层（客户端那一侧）当握手每一行的期限"
)]
const HANDSHAKE: Duration = Duration::from_secs(60);

/// 下面那条 SSH 与装后端那一步（生产 = [`Pool`]；判据用替身）。
pub(crate) trait Ssh: Send + Sync + 'static {
    /// 开一条长 exec（拨号核心每过一步报 `progress`）。
    fn open(
        &self,
        machine: &str,
        command: String,
        progress: Progress,
    ) -> Boxed<'_, Result<Pipe, Problem>>;
    /// 跑一次收全。
    fn capture(&self, machine: &str, command: String) -> Boxed<'_, Result<Captured, Problem>>;
    /// 把这一版的后端放到那台的落点，回放成没有（成没成另记进机器状态）。
    fn install(&self, machine: &str) -> Boxed<'_, bool>;
    /// 到那台的这一跳远不远（池里那条连接的读数，`dial::links::far`；常驻流照它定要不要那台压）。
    fn far(&self, machine: &str) -> bool;
}

/// 那台流上的事转到哪（生产 ＝ 每一份 watcher 的出方向，`stream/entry.rs` 起常驻时交进来，[`start`]；判据收下来看）。
pub(crate) type Relay = Arc<dyn Fn(Frame) + Send + Sync>;

/// 生产那一份转出口（[`start`] 交进来的；还没起 ⇒ 不转）。
fn relay_out() -> Relay {
    RELAY.get().cloned().unwrap_or_else(|| Arc::new(|_| {}))
}

static RELAY: std::sync::OnceLock<Relay> = std::sync::OnceLock::new();

/// 转出口外面套一层：`relayed` 那几格先交挂着的每一只看（`wire::relay_tap`），再转出去。
fn tapped(relay: &Relay) -> Relay {
    let relay = Arc::clone(relay);
    Arc::new(move |f: Frame| {
        if let Frame::Relayed(r) = &f {
            crate::wire::relay_tap::seen(r);
        }
        relay(f)
    })
}

/// 一台的链路：名字 ＋ 下面那条 SSH。本机后端自己装后端（`install` 回这一轮放成没有）。
struct Link {
    machine: String,
    ssh: Arc<dyn Ssh>,
}

impl Transport for Link {
    type Stream = Pipe;

    fn stream(&self, command: String, progress: Progress) -> Boxed<'_, Result<Pipe, Problem>> {
        self.ssh.open(&self.machine, command, progress)
    }

    fn capture(&self, command: String) -> Boxed<'_, Result<Captured, Problem>> {
        self.ssh.capture(&self.machine, command)
    }

    fn install(&self) -> Boxed<'_, bool> {
        self.ssh.install(&self.machine)
    }

    fn far(&self) -> bool {
        self.ssh.far(&self.machine)
    }
}

/// 此刻在跑的那几条（按名字）。
fn table() -> &'static Mutex<HashMap<String, Arc<Feed<Link>>>> {
    static T: std::sync::OnceLock<Mutex<HashMap<String, Arc<Feed<Link>>>>> =
        std::sync::OnceLock::new();
    T.get_or_init(Default::default)
}

/// 机器页「停」过、还没「起」的那几台（对齐机器表时不起）。
fn stopped() -> &'static Mutex<BTreeSet<String>> {
    static S: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    &S
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 照 `wanted`（要连的那几台的名字）对齐：没了的 · 停着的收掉，新来的起；其余不碰（在跑的不断）。
/// 新起的那几条 attach 行带 `tz`（看的人的时区，生产 ＝ [`viewer`]）：那台照它写推送帧的钟面。
pub(crate) fn align_in(wanted: &[String], ssh: &Arc<dyn Ssh>, relay: &Relay, tz: &Tz) {
    let held = lock(stopped()).clone();
    let mut t = lock(table());
    t.retain(|name, f| {
        let keep = wanted.contains(name) && !held.contains(name);
        if !keep {
            close(name, f);
        }
        keep
    });
    for name in wanted {
        if held.contains(name) || t.contains_key(name) {
            continue;
        }
        t.insert(name.clone(), start_one(name, ssh, relay, tz));
    }
}

/// 这个进程是常驻那一位、各台的常驻流由它持有（[`start`] 之后）。
static HOSTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 常驻那一位起来时调一次：之后持有各台的常驻流，机器表一改就对齐；那台流上的事交 `relay`（[`Relay`]）。
pub fn start(relay: Relay) {
    if RELAY.set(relay).is_err() {
        tracing::warn!("[feeds] start 被调了第二次：转出口照第一次那一份");
    }
    HOSTED.store(true, std::sync::atomic::Ordering::SeqCst);
    // 之后本进程问那几台的常驻（`remote_ask::ask_resident` · `hop`）先经这几条流，不另开 exec。
    crate::dial::remote_ask::REACH.hold_streams(Arc::new(Held));
    align();
}

/// [`start`] 过没有（一次性进程里改机器表不起流）。
pub(crate) fn hosted() -> bool {
    HOSTED.load(std::sync::atomic::Ordering::SeqCst)
}

/// 看各台会话的人的时区：本机后端的看客就在这台上 ⇒ 这台的时区（本机后端这一侧接各台常驻流只从这里取）。
fn viewer() -> Tz {
    Tz::here()
}

/// 照这一端的机器表此刻那一张对齐（常驻起来时一次 · 机器表每改一次）。
pub(crate) fn align() {
    let pool: Arc<dyn Ssh> = Arc::new(Pool);
    align_in(&wanted_now(), &pool, &relay_out(), &viewer());
}

/// 机器表里要连的那几台。
fn wanted_now() -> Vec<String> {
    crate::dial::machines_now()
        .iter()
        .filter(|h| h.connect)
        .map(|h| h.name().to_string())
        .collect()
}

/// 「停」：那一条收掉、记成停着（对齐机器表时不再起）。
pub(crate) fn hold(machine: &str) {
    lock(stopped()).insert(machine.to_string());
    if let Some(f) = lock(table()).remove(machine) {
        close(machine, &f);
    }
}

/// 收掉一台那一条：新连上的流不再先收它那一条的 hello。
fn close(machine: &str, f: &Feed<Link>) {
    f.close();
    lock(hellos()).remove(machine);
}

/// 「起」/［重试］（[`resume_in`] 的生产那一份）。
pub(crate) fn resume(machine: &str) {
    let pool: Arc<dyn Ssh> = Arc::new(Pool);
    resume_in(machine, &wanted_now(), &pool, &relay_out(), &viewer());
}

/// 不再停着；在跑 ⇒ 叫醒（断着时不等退避马上再接）；不在跑而机器表要连 ⇒ 起。
pub(crate) fn resume_in(
    machine: &str,
    wanted: &[String],
    ssh: &Arc<dyn Ssh>,
    relay: &Relay,
    tz: &Tz,
) {
    lock(stopped()).remove(machine);
    let running = lock(table()).get(machine).cloned();
    match running {
        Some(f) => f.wake(),
        None => align_in(wanted, ssh, relay, tz),
    }
}

/// 一台那条流上此刻的那几样（循环交事那一口记）。
#[derive(Default)]
struct Seen {
    /// 上一态是不是接着（翻成接着的那一下推 `changed {groups}`）。
    up: bool,
    /// 这一条连接的 hello 转出去了、还没断（断了要转一帧 `ended`）。
    attached: bool,
    /// 那台 hello 自报的版本号（最近一次接上的那一份）。
    version: Option<String>,
}

/// **那台说过的会话 · 活卡，这一端替连着它的各条流折好**（共享核心的会话簿 · 活卡板，[`folds`] 一台一份）：
/// 簿随这一台的 feed 活着、换连接不丢 —— 断的那一刻照它说哪几条说不清（[`ended_now`]），重连之后那台重报的帧把它们一条条换掉；
/// 板随这一条连接（卡号是那条连接上的），断了清空。转出去的是成品（`relayed` 的 `seats` · `live`），壳不折。
#[derive(Default)]
pub(crate) struct Folds {
    pub(crate) book: SessionBook,
    board: Board,
}

/// 各台那一份（[`start_one`] 起一台时换一份新的；新连上来的流照它补整本，[`attached_hellos`]）。收掉一台不摘：
/// 收掉之后那一条断的那一刻还要照它说说不清；随这个进程留着，一台一份（同 [`desks`]）。
fn folds() -> &'static Mutex<HashMap<String, Folds>> {
    static F: std::sync::OnceLock<Mutex<HashMap<String, Folds>>> = std::sync::OnceLock::new();
    F.get_or_init(Default::default)
}

/// **那台流上一行 ⇒ 转出去哪几件**：会话帧折进簿、那一行（带 `sentAt` 的运行表是换成本机起点后重编的那一行，别的原样）之后紧跟一格 `seats`
/// （那一条此刻整条；清单报完了那一帧只带 `listed`）；
/// `live_card` 折进板、变了转一格 `live`（变了的那一处 ＋ 那一处整份），原样那一行不转；别的原样。
/// 回的 `bool` ＝ 这一行是「活会话清单报完了」（调用方记进机器状态：首屏那一句照它）。`now` ＝ 收到这一行那一刻（本机的钟）。
pub(crate) fn fold_line(
    f: &mut Folds,
    machine: &str,
    line: &str,
    now: u64,
) -> (Vec<Relayed>, bool) {
    use cmd_wire::frame::Frame as F;
    let as_is = || Relayed::Line {
        machine: machine.to_string(),
        line: line.to_string(),
    };
    let Ok(kind) = cmd_wire::frame::kind_of(line) else {
        return (vec![as_is()], false);
    };
    if kind != "live_card" && !kind.starts_with("session") {
        return (vec![as_is()], false);
    }
    // 解不开 ⇒ 原样转（收的那一头照实说认不出）。
    let Ok(frame) = cmd_wire::frame::decode::<serde::de::IgnoredAny>(line) else {
        return (vec![as_is()], false);
    };
    if let F::LiveCard(c) = &frame {
        let Some(live) = f.board.step(c) else {
            return (Vec::new(), false);
        };
        return (
            vec![Relayed::Live {
                machine: machine.to_string(),
                live,
            }],
            false,
        );
    }
    // 机器那一枚：会话三帧盖那台的名字（`stamp::Received::from_machine`）；收下这一刻换成本机起点（`cmd_wire::frame`，`now` ＝ 收到这一行那一刻）。
    // 转出去的那一行 · 簿里存的 · `seats` 交出去的都是换过的那一份：不带那台的 `sentAt`，界面只算「此刻 − from」。
    let runs_there = matches!(&frame, F::SessionRuns(r) if r.sent_at.is_some());
    let frame = frame.from_machine(machine).received_at(now);
    let line_of = |line: String| Relayed::Line {
        machine: machine.to_string(),
        line,
    };
    // 会话三帧（盖过名字）与带过 `sentAt` 的运行表重编成行转出去；别的照原样那一行。
    let relay = || {
        let typed = match &frame {
            F::SessionAdded(x) => serde_json::to_string(&F::<()>::SessionAdded(x.clone())).ok(),
            F::SessionStatus(x) => serde_json::to_string(&F::<()>::SessionStatus(x.clone())).ok(),
            F::SessionLeft(x) => serde_json::to_string(&F::<()>::SessionLeft(x.clone())).ok(),
            F::SessionRuns(r) if runs_there => {
                serde_json::to_string(&F::<()>::SessionRuns(r.clone())).ok()
            }
            _ => None,
        };
        typed.map_or_else(as_is, line_of)
    };
    let Some(seats) = f.book.step(&frame) else {
        // 别的会话帧（预读完了 · 主线外清单 · 记录文件怎么了）不改整条：折进簿、原样转。
        return (vec![relay()], false);
    };
    (
        vec![
            relay(),
            Relayed::Seats {
                machine: machine.to_string(),
                seats,
            },
        ],
        matches!(frame, F::SessionsReplayed(_)),
    )
}

/// **那台这一条连接断的那一刻**：板清空（卡号随这一条连接）、清单报完了作废；簿里活的 · 可重连的每一条落成说不清
/// （[`SessionBook::unseen_now`]，簿里先折好），交回要转出去的那几件：每一条那一行 ＋ 紧跟它此刻的整条（按 sid 排）。
pub(crate) fn ended_now(f: &mut Folds, machine: &str) -> Vec<Relayed> {
    f.board.clear();
    f.book.listed = false;
    let offline = cmd_wire::cells::Words(copy_core::offline(machine));
    // 未读是那条连接上数的：簿里整份作废（`unseen_now`），不说说不清的那几条（已结束 · 记录已不在）也各补一格整条，壳那一格跟着摘。
    let had_unread: Vec<String> = f.book.unread.keys().cloned().collect();
    let left = f.book.unseen_now(offline);
    let mut out = Vec::new();
    let quiet: Vec<String> = had_unread
        .into_iter()
        .filter(|sid| !left.iter().any(|l| &l.sid == sid))
        .collect();
    for l in left {
        let sid = l.sid.clone();
        // 机器那一枚：说不清那一张是这一端造的，同收下的会话三帧一样盖那台的名字，折回簿（整条也带）再转。
        let frame =
            cmd_wire::frame::Frame::<serde_json::Value>::SessionLeft(l).from_machine(machine);
        let seats = f
            .book
            .step(&frame)
            .map_or_else(|| vec![f.book.seat_now(&sid)], |s| s.seats);
        let Ok(line) = serde_json::to_string(&frame) else {
            continue;
        };
        out.push(Relayed::Line {
            machine: machine.to_string(),
            line,
        });
        out.push(Relayed::Seats {
            machine: machine.to_string(),
            seats: SessionSeats {
                seats,
                listed: false,
                whole: false,
            },
        });
    }
    if !quiet.is_empty() {
        out.push(Relayed::Seats {
            machine: machine.to_string(),
            seats: SessionSeats {
                seats: quiet.iter().map(|sid| f.book.seat_now(sid)).collect(),
                listed: false,
                whole: false,
            },
        });
    }
    out
}

/// 起一台的那一条：循环交的那一态原样进机器状态；那台流上的事原样转出去（[`Relay`]）。
fn start_one(machine: &str, ssh: &Arc<dyn Ssh>, relay: &Relay, tz: &Tz) -> Arc<Feed<Link>> {
    let name = machine.to_string();
    let seen: Mutex<Seen> = Mutex::new(Seen::default());
    // 起一台 ⇒ 那台的簿与板从空的起（机器表里摘了又加回来的那一台不接旧的）。
    lock(folds()).insert(name.clone(), Folds::default());
    let relay = tapped(relay);
    Feed::start(
        Config {
            machine: name.clone(),
            mine: Some(crate::common::id::BUILD_ID.to_string()),
            // 那台照这一格写推送帧的钟面、本机原样转给壳（这台说不出时区名 ⇒ `UTC` 明说）。
            tz: tz.iana_name(),
            handshake: HANDSHAKE,
        },
        Some(Arc::new(Link {
            machine: name.clone(),
            ssh: Arc::clone(ssh),
        })),
        desk_of(&name),
        feed::sink(move |e| {
            let machine = name.clone();
            match e {
                Event::Attached { hello, .. } => {
                    let hello = name_gaps(&hello, &machine);
                    let mut s = lock(&seen);
                    s.version = serde_json::from_str::<cmd_wire::frame::Hello>(&hello)
                        .ok()
                        .and_then(|h| h.version);
                    s.attached = true;
                    lock(hellos()).insert(machine.clone(), hello.clone());
                    relay(Frame::Relayed(Relayed::Line {
                        machine,
                        line: hello,
                    }));
                }
                Event::Frame(line) => {
                    let (out, listed) = fold_line(
                        lock(folds()).entry(machine.clone()).or_default(),
                        &machine,
                        &line,
                        crate::common::time::now_ms(),
                    );
                    if listed {
                        crate::control::machine_state::note(&name, deploy::machine::Fact::Listed);
                    }
                    for r in out {
                        relay(Frame::Relayed(r));
                    }
                }
                Event::Gap => relay(Frame::Relayed(Relayed::Gap { machine })),
                Event::State(st) => {
                    let up = matches!(st, feed::State::Up { .. });
                    let (version, ended, unclear, came_up) = {
                        let mut s = lock(&seen);
                        let was_up = std::mem::replace(&mut s.up, up);
                        let came_up = up && !was_up;
                        let ended = !up && std::mem::take(&mut s.attached);
                        let unclear = if ended {
                            ended_now(lock(folds()).entry(name.clone()).or_default(), &name)
                        } else {
                            Vec::new()
                        };
                        (s.version.clone(), ended, unclear, came_up)
                    };
                    if ended {
                        lock(hellos()).remove(&machine);
                        // 断了 ≠ 会话死了：那台活的 · 可重连的由这一端说说不清（排在 `ended` 之前，各跟它此刻的整条），壳不合成。
                        for r in unclear {
                            relay(Frame::Relayed(r));
                        }
                        relay(Frame::Relayed(Relayed::Ended { machine }));
                    }
                    crate::control::machine_state::note(
                        &name,
                        deploy::machine::Fact::Round {
                            round: st.round(),
                            version,
                        },
                    );
                    // 那台够不够得着翻了（接上 · 断了，断了排在 `ended` 之后）⇒ 推一帧 `changed {groups}`（出方向，不可丢）：
                    // 两端照它重问 `groups-read`，断了那台那一半照上次所知出。两端不各自在断开 · 接上时重问。
                    if came_up || ended {
                        relay(Frame::changed(Changed::Groups {}));
                    }
                }
                Event::Ssh(_) => {}
            }
        }),
    )
}

/// 那台的 hello 转出去之前：做不到的每一项，置灰那一句按那台的名字重写（那台自己写的是它称呼自己的那一句）。
/// 没有做不到的 · 解不开（那一格不是这一版的形状）⇒ 原样（字节不动）。
pub(crate) fn name_gaps(hello: &str, machine: &str) -> String {
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(hello) else {
        return hello.to_string();
    };
    if !name_in(&mut v, machine) {
        return hello.to_string();
    }
    serde_json::to_string(&v).unwrap_or_else(|_| hello.to_string())
}

/// 那台的回包转回来之前按那台的名字补写：`resync`（它带那台当下的 `unavailable`，与 hello 同形）同 [`name_gaps`] 重写置灰句；
/// `session-arrive` 没报到那一份（`kind: missed`）盖机器那一枚（`machine`，同会话脸那一格）。别的命令的回包不碰。
pub(crate) fn name_reply(cmd: &str, data: &mut Option<serde_json::Value>, machine: &str) {
    let Some(v) = data else {
        return;
    };
    if cmd == resident_client::client::RESYNC_OP {
        name_in(v, machine);
    } else if cmd == <cmd_wire::sessions::session::ArriveAsk as cmd_wire::call::Call>::NAME
        && v.get("kind").and_then(|k| k.as_str()) == Some("missed")
    {
        if let Some(o) = v.as_object_mut() {
            o.insert("machine".into(), serde_json::Value::String(machine.into()));
        }
    }
}

/// `v.unavailable` 每一项的置灰句按 `machine` 重写；没有那一格 · 空 · 不是这一版的形状 ⇒ 不动、回 `false`。
fn name_in(v: &mut serde_json::Value, machine: &str) -> bool {
    let Some(slot) = v.get_mut("unavailable") else {
        return false;
    };
    let Ok(mut gaps) = serde_json::from_value::<Vec<cmd_wire::frame::Unavailable>>(slot.clone())
    else {
        return false;
    };
    if gaps.is_empty() {
        return false;
    }
    for g in &mut gaps {
        g.said = copy_core::unavailable(&g.code, machine);
    }
    let Ok(named) = serde_json::to_value(gaps) else {
        return false;
    };
    *slot = named;
    true
}

/// 此刻接着的各台那一条连接的 hello（那台换连接就换，断了就摘）。
fn hellos() -> &'static Mutex<HashMap<String, String>> {
    static H: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();
    H.get_or_init(Default::default)
}

/// 此刻接着的各台（按名字排）那一条连接的 hello 原样那一行（只要 hello 的那几处读它，不拼整本）。
pub fn hellos_now() -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = lock(hellos())
        .iter()
        .map(|(m, h)| (m.clone(), h.clone()))
        .collect();
    all.sort();
    all
}

/// 那台此刻的整本（那台流上挤丢过一格、补 `gap` 时紧跟它；没起过那台 ⇒ `None`）。
pub fn whole_now(machine: &str) -> Option<SessionSeats> {
    lock(folds()).get(machine).map(|f| f.book.whole())
}

/// 新连上来的一条流要先收的那几帧：此刻接着的各台（按名字排）那一条连接的 hello，紧跟那台此刻的整本（`seats` 带 `whole`）。
/// 之后那台流上的帧照常转来（新流在 watcher 上接好之后才取这一份 ⇒ 不会漏开头；同一台的 hello 至多重一次，收的那一头当换了一条）。
pub fn attached_hellos() -> Vec<Frame> {
    let all = hellos_now();
    let books = lock(folds());
    let mut out = Vec::new();
    for (machine, line) in all {
        let whole = books.get(&machine).map(|f| f.book.whole());
        out.push(Frame::Relayed(Relayed::Line {
            machine: machine.clone(),
            line,
        }));
        if let Some(seats) = whole {
            out.push(Frame::Relayed(Relayed::Seats { machine, seats }));
        }
    }
    out
}

/// 各台的名单台（随这个进程一直留着：那台的常驻流断了又起，名单照旧）。
fn desks() -> &'static Mutex<HashMap<String, Arc<Desk>>> {
    static D: std::sync::OnceLock<Mutex<HashMap<String, Arc<Desk>>>> = std::sync::OnceLock::new();
    D.get_or_init(Default::default)
}

/// 连着本机后端的各条流报来的各台名单：那台 → 连接号 → 那条流报的那一份。
fn asked() -> &'static Mutex<HashMap<String, HashMap<u64, WatchAsk>>> {
    static A: std::sync::OnceLock<Mutex<HashMap<String, HashMap<u64, WatchAsk>>>> =
        std::sync::OnceLock::new();
    A.get_or_init(Default::default)
}

/// 那台的名单台（没有就起一张）：手上各份主线外清单照各条流报的交（同一个会话先报的那一份）。
fn desk_of(machine: &str) -> Arc<Desk> {
    let mut t = lock(desks());
    if let Some(d) = t.get(machine) {
        return Arc::clone(d);
    }
    let at = machine.to_string();
    let d = Desk::new(move |sids| held_of(&at, sids), |_| {});
    t.insert(machine.to_string(), Arc::clone(&d));
    d
}

/// 各条流报来的那台的主线外清单里，名单里那几条的那一份（同一个会话先报的那一份）。
fn held_of(machine: &str, sids: &BTreeSet<String>) -> Vec<BranchHeld> {
    let all = lock(asked());
    let mut out: Vec<BranchHeld> = Vec::new();
    let mut conns: Vec<_> = all.get(machine).into_iter().flatten().collect();
    conns.sort_by_key(|(c, _)| **c);
    for (_, ask) in conns {
        for b in &ask.branch {
            if sids.contains(&b.sid) && !out.iter().any(|o| o.sid == b.sid) {
                out.push(b.clone());
            }
        }
    }
    out
}

/// 那台此刻各条流并起来的那一份（在看的 · 手上留着的）。
fn union_of(machine: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let all = lock(asked());
    let mut sids = BTreeSet::new();
    let mut kept = BTreeSet::new();
    for ask in all.get(machine).into_iter().flat_map(|m| m.values()) {
        sids.extend(ask.sids.iter().cloned());
        kept.extend(ask.kept.iter().cloned());
    }
    (sids, kept)
}

/// **一条流报那台的在看名单**（`stream-watch` 信封带 `machine`，分派在 `stream/inbound`）：记在这条流名下、并起来交那台的名单台；
/// 回那一趟报上去之后那台说的 `from[]` 里这条流名单里的那几条（那台此刻没接着 ⇒ 空的，下一条连接的 attach 行照样带上）。
pub fn watch_at(
    machine: &str,
    conn: u64,
    ask: WatchAsk,
) -> impl std::future::Future<Output = Vec<WatchFrom>> + Send + 'static {
    let mine: BTreeSet<String> = ask.sids.iter().cloned().collect();
    lock(asked())
        .entry(machine.to_string())
        .or_default()
        .insert(conn, ask);
    let (sids, kept) = union_of(machine);
    let heard = desk_of(machine).set_and_hear(sids, kept);
    async move {
        heard
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|f| mine.contains(&f.sid))
            .collect()
    }
}

/// 一条流在各台报过的名单：随它的读循环活着，读循环收了就从各台摘掉、各台的名单台照剩下的那几份重报。
pub struct Watching(pub u64);

impl Drop for Watching {
    fn drop(&mut self) {
        let touched: Vec<String> = {
            let mut all = lock(asked());
            let touched = all
                .iter_mut()
                .filter_map(|(m, by)| by.remove(&self.0).map(|_| m.clone()))
                .collect();
            all.retain(|_, by| !by.is_empty());
            touched
        };
        for m in touched {
            let (sids, kept) = union_of(&m);
            desk_of(&m).set(sids, kept);
        }
    }
}

/// 生产那一侧：池里那条 SSH（照这一端的机器表按名字组请求），装后端走 `deploy-install` 那一趟。
struct Pool;

impl Pool {
    fn request(
        machine: &str,
        use_: &str,
        extra: serde_json::Value,
    ) -> Result<crate::dial::DialRequest, Problem> {
        crate::dial::dial_named(&crate::dial::machines_now(), machine, use_, extra)
            .map_err(|f| Problem::new(f.said, f.raw.unwrap_or_default()))
    }
}

impl Ssh for Pool {
    fn open(
        &self,
        machine: &str,
        command: String,
        progress: Progress,
    ) -> Boxed<'_, Result<Pipe, Problem>> {
        let req = Self::request(machine, "stream", serde_json::json!({}));
        Box::pin(async move {
            let mut req = req?;
            req.command = command;
            // 这一条不报阶段（只有测试连接要）：收的那一头随手丢。
            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            crate::dial::probe::real()
                .open(req, tx, progress)
                .await
                .map_err(crate::dial::probe::problem_of)
        })
    }

    fn capture(&self, machine: &str, command: String) -> Boxed<'_, Result<Captured, Problem>> {
        // 一次性 exec 只经问远端那一跳（`remote_ask::capture_full`：上限 · 老后端见到 hello 就收都在那里）。
        let dial = crate::dial::request_named(
            &crate::dial::machines_now(),
            machine,
            "capture",
            serde_json::json!({}),
        )
        .map_err(|f| Problem::new(f.said, f.raw.unwrap_or_default()));
        Box::pin(async move {
            crate::dial::remote_ask::capture_full(&dial?, command)
                .await
                .map_err(|said| Problem::new(said, ""))
        })
    }

    fn install(&self, machine: &str) -> Boxed<'_, bool> {
        let machine = machine.to_string();
        Box::pin(async move {
            // 带着哪几个槽由那一趟自己照这台的槽目录读（读不了 ⇒ 那一句照实记进那台的成品，照样接已有的后端）。
            let req = crate::control::machines::deploy_plan::DeployInstallReq {
                machine: machine.clone(),
            };
            match crate::control::machines::deploy_plan::answer_install(req).await {
                Ok(_) => true,
                Err(e) => {
                    tracing::warn!("[feeds] {machine} 没装上（照样接已有的后端）：{e:?}");
                    false
                }
            }
        })
    }

    /// 照这台的拨号请求问池里那几条连接的读数；请求组不成 ⇒ 远（宁可压）。
    fn far(&self, machine: &str) -> bool {
        Self::request(machine, "stream", serde_json::json!({}))
            .map_or(true, |req| crate::dial::links::far(&req))
    }
}

/// `machine-wake` · `machine-stop` 入参里那台的名字（空白 ⇒ 契约错，诊断在原话）。
fn named(machine: &str) -> Result<&str, crate::common::said::Said> {
    let m = machine.trim();
    if m.is_empty() {
        return Err(crate::common::contract::malformed_said(
            "missing `machine` (non-empty string)",
        ));
    }
    Ok(m)
}

/// 起停那一台名字认不得：同问远端那一跳认不得那一份（码 `cmd_wire::failed::UNKNOWN_MACHINE`，那一句只经
/// `remote_ask::unknown_machine_said` 写）；可选的是那一刻成品表里的各台（键序），本机不在其中（起停只认别台）。
fn unknown_in(
    machine: &str,
    states: &std::collections::BTreeMap<String, MachineState>,
) -> crate::common::said::Said {
    let names: Vec<&str> = states
        .keys()
        .map(String::as_str)
        .filter(|k| *k != cmd_wire::machine::LOCAL)
        .collect();
    crate::dial::remote_ask::unknown_machine_said(machine, &names)
}

crate::wire::typed::codes! {
    /// `machine-wake` 的码：机器表里没有那台 · 那台停用着（「连接这台」关着）· 正在连 / 装 / 更新（带那一刻的成品）。
    /// `unknown_machine` 那一码的值即 `cmd_wire::failed::UNKNOWN_MACHINE`（码表只收字面量）。
    pub enum MachineWakeErr {
        UnknownMachine = "unknown_machine",
        Disabled = "disabled",
        Busy = "busy" => MachineState,
    }
}

/// `machine-wake`：重新连接一台（机器条 · 新建会话框 · 会话头 · 机器页「起」/［重试］都是这一条）——
/// 那台不再停着；断着 ⇒ 不等退避马上再接。回那台此刻的成品（多半之后照常推 `changed {machine}`）。
pub struct MachineWake;

impl crate::wire::typed::Command for MachineWake {
    crate::wire::typed::by_call!(MachineWakeReq);
    type Err = MachineWakeErr;
}

impl crate::wire::typed::Handle for MachineWake {
    type Needs = crate::wire::typed::needs::Nothing;
    #[expect(
        clippy::result_large_err,
        reason = "叫醒那一条的错带着那台此刻的整份成品回给界面，一趟一次，不值得装箱"
    )]
    fn run(
        req: MachineWakeReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<MachineState, MachineWakeErr>> + Send + 'static
    {
        std::future::ready(
            named(&req.machine)
                .map_err(MachineWakeErr::BadArgs)
                .and_then(|m| wake_in(m, &crate::control::machine_state::read(), resume)),
        )
    }
}

/// [`MachineWake`] 的本体（各台此刻的成品与「叫醒」由调用方给）：先照那台的成品判拒不拒，不拒才叫醒。
#[expect(
    clippy::result_large_err,
    reason = "叫醒那一条的错带着那台此刻的整份成品回给界面，一趟一次，不值得装箱"
)]
pub(crate) fn wake_in(
    machine: &str,
    states: &std::collections::BTreeMap<String, MachineState>,
    wake: impl FnOnce(&str),
) -> Result<MachineState, MachineWakeErr> {
    use cmd_wire::machine::MachineStateKind as K;
    let Some(m) = states
        .get(machine)
        .filter(|_| machine != cmd_wire::machine::LOCAL)
    else {
        return Err(MachineWakeErr::UnknownMachine(unknown_in(machine, states)));
    };
    match m.state {
        K::Disabled => Err(MachineWakeErr::Disabled(m.said.clone().into())),
        K::Connecting | K::Installing | K::Updating => {
            Err(MachineWakeErr::Busy(m.said.clone().into(), m.clone()))
        }
        _ => {
            wake(machine);
            Ok(m.clone())
        }
    }
}

crate::wire::typed::codes! {
    /// `machine-stop` 的码：机器表里没有那台（同 `machine-wake` 那一码那一句，值即 `cmd_wire::failed::UNKNOWN_MACHINE`）· 在那台上停没成（够不到 · 那台说的那一句）。
    pub enum MachineStopErr {
        UnknownMachine = "unknown_machine",
        StopFailed = "stop_failed",
    }
}

/// [`MachineStop`] 先查表的那一步（各台此刻的成品与「hold」由调用方给）：表里没有 · 是本机 ⇒ 拒、不 hold；有（停用的也算）⇒ hold。
pub(crate) fn stop_in(
    machine: &str,
    states: &std::collections::BTreeMap<String, MachineState>,
    hold: impl FnOnce(&str),
) -> Result<(), MachineStopErr> {
    if machine == cmd_wire::machine::LOCAL || !states.contains_key(machine) {
        return Err(MachineStopErr::UnknownMachine(unknown_in(machine, states)));
    }
    hold(machine);
    Ok(())
}

/// `machine-stop`：机器页「停」—— 先查表（[`stop_in`]），再停这一端那一条（不然转眼又 ensure 起来），再在那台跑一次 `--resident-stop`、回它的结局。
pub struct MachineStop;

impl crate::wire::typed::Command for MachineStop {
    crate::wire::typed::by_call!(MachineStopReq);
    type Err = MachineStopErr;
}

impl crate::wire::typed::Handle for MachineStop {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: MachineStopReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<MachineStopped, MachineStopErr> {
        let machine = named(&req.machine)
            .map_err(MachineStopErr::BadArgs)?
            .to_string();
        stop_in(&machine, &crate::control::machine_state::read(), hold)?;
        stop_with(&Pool, &machine)
            .await
            .map_err(|f| crate::wire::typed::of_fail(f, MachineStopErr::StopFailed))
    }
}

/// 在那台上跑一次 `--resident-stop`，读它那一行结局（读法同接常驻那一层的一次性回话，[`feed::read_one_shot`]）。
pub(crate) async fn stop_with(
    ssh: &dyn Ssh,
    machine: &str,
) -> Result<MachineStopped, crate::common::said::Said> {
    let fail = |p: Problem| {
        let s = crate::common::said::Said::new("stop_failed", p.said.clone()).and_raw(Some(&p.raw));
        match p.copy_detail() {
            Some(d) => s.with_written(d),
            None => s,
        }
    };
    let exec = ssh
        .capture(
            machine,
            feed::backend_command(&[relay_route_core::RESIDENT_STOP]),
        )
        .await
        .map_err(fail)?;
    let v = feed::read_one_shot(&exec, machine).map_err(|f| fail(f.problem))?;
    Ok(MachineStopped {
        stopped: v["stopped"].as_str().unwrap_or_default().to_string(),
        pid: v["pid"].as_u64().and_then(|p| u32::try_from(p).ok()),
        said: v["said"].as_str().unwrap_or_default().to_string(),
    })
}

/// 本进程持有的各台常驻流交给问远端那一跳的那一份（[`start`] 交进 `remote_ask::REACH`；[`forward`] 也经它）：
/// 只管找到那台的那一条、等它接上、经它发出去；码 · 三态 · 那一句都在 `remote_ask::over_stream`。
struct Held;

impl crate::dial::remote_ask::Streams for Held {
    fn ask<'a>(
        &'a self,
        machine: &'a str,
        ask: crate::dial::remote_ask::StreamAsk<'a>,
        deadline: tokio::time::Instant,
    ) -> Option<crate::dial::remote_ask::StreamGot<'a>> {
        use crate::dial::remote_ask::StreamFail;
        let feed = lock(table()).get(machine).cloned()?;
        Some(Box::pin(async move {
            let client = feed.client_by(deadline).await.ok_or(StreamFail::NotUp)?;
            client
                .relay_until(ask.cmd, ask.args, ask.body, ask.view, ask.tz, deadline)
                .await
                .map_err(StreamFail::Call)
        }))
    }
}

/// **问那台的一问经它的常驻流转过去**（请求信封带 `machine` 的那一形，分派在 `stream/inbound`）：命令 · 入参 · 出口声明原样交那台，
/// 那台的回包原样回来；那台拒了 ⇒ 码 · 那一句 · 那台写好的复制详情 · 按码定形的 `data` 原样交回。能不能发（那台认不认 · 形状对不对得上）
/// 由这一端连那台的客户端判（`InboundClient::relay_until`），判下来的那几种照码说。期限 · 时区都是发起方那一份（`within_ms` · `tz`）；
/// 截止时刻（没带期限时的兜底）在问远端那一跳算（`remote_ask::stream_deadline_of`）。
pub async fn forward(machine: String, req: crate::wire::Request) -> crate::wire::spec::Outcome {
    forward_on(&crate::dial::remote_ask::REACH, machine, req).await
}

/// [`forward`] 的本体，认名字照给的那张可达表（生产 ＝ `remote_ask::REACH`；判据给一张固定的）。
async fn forward_on(
    reach: &crate::dial::remote_ask::Table,
    machine: String,
    req: crate::wire::Request,
) -> crate::wire::spec::Outcome {
    let deadline = crate::dial::remote_ask::stream_deadline_of(req.until);
    // 看的人的时区照请求交下去：那台照它写回包里的「几点」（这条连那台的客户端自己没登记时区）。
    let view = (!req.view.is_null()).then_some(&req.view);
    let zone = req.tz.iana_name();
    // 请求那一行后面跟着的体照带过去，那台应答后面跟着的体照带回来（行协议的原样体）。
    let ask = crate::dial::remote_ask::StreamAsk {
        cmd: &req.cmd,
        args: req.args,
        body: req.body,
        view,
        tz: &zone,
    };
    // 找流 · 等接上 · 没问成换成三态都在问远端那一跳（`over_stream`）；本进程没有那台的流 ⇒ 不发：
    //   名字认不得 ⇒ 说认不得、列出可选的名字（`Table::unknown`），认得 ⇒ 同没接上那一码那一句。
    let mut a = crate::dial::remote_ask::over_stream(&Held, &machine, ask, deadline)
        .await
        .unwrap_or_else(|| {
            Err(reach
                .unknown(&machine)
                .unwrap_or_else(|| crate::dial::remote_ask::not_up(&machine)))
        })?;
    name_reply(&req.cmd, &mut a.data, &machine);
    // 带 `sentAt` 的回包（那台答出那一刻）收下这一刻换成本机起点（`cmd_wire::frame::received_turns`），界面拿到的不带那台的钟。
    if let Some(v) = &mut a.data {
        cmd_wire::frame::received_turns(v, crate::common::time::now_ms());
    }
    Ok(a)
}

/// **本机后端自己问那台一条有类型的命令**（并好再答的那几条用它：界面只问本机后端一次）：与 [`forward`] 同一条路
/// （经那台的常驻流），入参 · 回包照那条命令的类型；期限是发起方那一份（`until`）。那台的回包对不上类型 ⇒ 同问远端常驻那一跳
/// （`remote_ask::reply_of`）：码 `backend_differs`、说那台后端版本不同，解码器那一句进原话。
pub async fn call<C>(
    machine: &str,
    req: &C::Req,
    until: Option<crate::platform::child::Until>,
) -> Result<C::Reply, crate::common::said::Said>
where
    C: crate::wire::typed::Command,
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let got = call_passing::<C>(machine, req, until).await?;
    crate::dial::remote_ask::reply_of(machine, C::NAME, got)
}

/// 问那台一条命令（名字 · 入参 · 跟在那一行后面的原样体）经它的常驻流（[`forward`]），回包的 `data` 原样交回：
/// 只按名字问、不按类型的那几处用（聊天附件草稿 · 代窗口跑一组）。
pub fn ask_there(
    machine: &cmd_wire::Machine,
    cmd: &'static str,
    args: serde_json::Value,
    body: Option<Vec<u8>>,
) -> std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<serde_json::Value, crate::common::said::Said>>
            + Send
            + 'static,
    >,
> {
    let name = machine.host_name().unwrap_or_default().to_string();
    Box::pin(async move {
        let line = serde_json::json!({ "id": "", "cmd": cmd, "args": args });
        let mut req: crate::wire::Request = serde_json::from_value(line).map_err(|_| {
            crate::common::said::Said::new("failed", copy_core::reply_unreadable(&name))
        })?;
        req.body = body;
        let got = forward(name, req).await?;
        Ok(got.data.unwrap_or(serde_json::Value::Null))
    })
}

/// [`call`] 那一问，回包不收成类型、原样交回：这一侧只转交、不读的那几条用（`ext-list` 带各台那一格 `mcp-read`）。
pub async fn call_passing<C>(
    machine: &str,
    req: &C::Req,
    until: Option<crate::platform::child::Until>,
) -> Result<serde_json::Value, crate::common::said::Said>
where
    C: crate::wire::typed::Command,
    C::Req: serde::Serialize,
{
    let line = serde_json::json!({
        "id": "",
        "cmd": C::NAME,
        "args": serde_json::to_value(req).map_err(|_| unreadable(machine))?,
        "within_ms": until.map(|u| u.left_ms()),
    });
    let mut asked: crate::wire::Request =
        serde_json::from_value(line).map_err(|_| unreadable(machine))?;
    asked.until = until;
    let got = forward(machine.to_string(), asked).await?;
    Ok(got.data.unwrap_or(serde_json::Value::Null))
}

/// 这一问在本端就拼不成（入参转不成线上那一形 · 组不成请求信封，[`call_passing`] 用）：码 `failed`，那一句照文案表那一条
/// （`reply_unreadable`）。那台的回包对不上类型不走这里，走 `remote_ask::reply_of`（[`call`]）。
fn unreadable(machine: &str) -> crate::common::said::Said {
    crate::common::said::Said::new("failed", copy_core::reply_unreadable(machine))
}

#[cfg(test)]
#[path = "../../../tests/backend/control/feeds_tests.rs"]
mod tests;
