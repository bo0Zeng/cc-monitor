//! Phase-0 backend watcher: tails every followed agent's session records (the record-tree agent's
//! `projects/**.jsonl` with its `sessions/<PID>.json` pidfiles, plus every root on the root table
//! `agents::record_roots_among` for each agent × account — dated and archive roots alike, including the agents whose
//! sessions are alive while a process holds their record open for writing — 「开着即活」那一路) and turns filesystem activity into
//! [`Frame`]s on a bounded channel. 各家的差别只在适配层（记录住哪 · 怎么切行 · 怎么判一轮 · 靠什么判活）。
//!
//! # Architecture (the §5.4 slow-consumer guard)
//!
//! This module is split into two halves joined by a **bounded** `mpsc` channel
//! (see [`spawn`]):
//!
//! - the **reader** ([`watch_loop`]) owns the `notify` watcher（不经计时器合并：[`FsSink`]）,
//!   does the incremental per-file offset reads, assigns `seq`s, and *sends*
//!   [`Frame`]s into the channel via [`FrameSink`]. It uses `try_send`, so a full
//!   channel drops the frame rather than ever blocking the notify callback — but
//!   it **counts** the dropped frames and emits a [`Frame::Overflow`] signal once
//!   the channel drains (#32)；丢的是行以外的，紧跟着在同一条连接上整份重报一次（[`report_to`]）。
//! - the **writer** (the stdout task of the process entry, `stream/writer.rs::writer_task`) drains the channel and
//!   writes one wire line per frame. A slow SSH pipe back-pressures the channel
//!   (the writer awaits on a full pipe), and the bound on the channel means
//!   that back-pressure stops at the channel — it never reaches the inotify
//!   reader, so the kernel inotify queue is the only thing that can overflow.
//!
//! 〔read8a〕**整台一份**：一个进程只起一份 reader（会话账本 · 每份记录的读者 · 运行簿都只一份）；
//! 每条流连接经 [`WatcherPoke::attach`] 拿一条自己的有界通道（[`Sub`]：名单 · 丢帧账按连接），reader 逐条连接投帧。
//! 记录的预读不在 reader 线程上做：宣告先发，预读交线程池（[`PrimePool`]），读完交回再接着出那条会话的行。
//!
//! The reader runs on a dedicated blocking thread (it waits on a
//! synchronous `std::sync::mpsc` channel) and talks to the async writer
//! through `tokio::sync::mpsc`.
//!
//! # 增量读的规则（今天全仓只有这一份）
//!
//! 〔CF1 起 monitor 自己那份 jsonl 读者删了：本机会话内容也走本机后端的 `line` 帧。
//!  这一节原先叫「Parity with 那份 monitor 读者」、逐条与它对拍；对拍的另一边没了，下面的规则就是唯一一份。〕
//!
//! The incremental read: a per-file [`ReadCursor`],
//! read from `cursor.consumed` up to the **last `\n`** in the new region — a
//! torn tail without a trailing `\n` is deferred to the next event, never
//! emitted half-way. BOM strip via
//! `trim_start_matches('\u{feff}')`, skip blank lines; only active sessions' own record
//! files stream as `line` frames (sub-run records feed the run book instead, see
//! [`crate::observe::runs`]). Truncation is detected
//! against `cursor.seen_len` (the observed EOF high-water mark, which covers a
//! deferred torn tail); on truncation the cursor resets to byte 0 and
//! [`process_jsonl`] restarts the per-file seq after announcing the
//! re-read (`session_file_reread`) — seq is the line number in the file as it is
//! now, never a number past it (see [`process_jsonl`]).
//!
//! 读在块上（8a d，[`NewLines`]）：一趟从起读处按块读到尾，一块一块地出行，不把那一截一次读进内存。
//! 读到一半出错 ⇒ 这一趟停在已经交出去的最后一块之后（交出去的行不再发一遍），其余的下一趟接着读；
//! 读的那一下文件缩了 ⇒ 游标留旧高水位，下一趟按截短从 0 重读并出声。
//!
//! ⚠ tail 只读新字节（`read_tail_from` + `read_new_lines_at`，按块读，见上），
//! 由 `the_two_tail_readers_do_not_slurp_the_whole_session_file` 钉住：
//! 每个 debounce 事件把整份 jsonl 读进内存的话，257 MB 的活跃会话 ⇒ 每次读 257 MB，
//! 只为提取约 500 字节的新行 —— 而 backend 常跑在树莓派那类小机器上。

// 两道耳朵的「归不归我 · 动了推什么」住各自主人：任务目录 · 会话输入队。
use super::tasks_query::tasks_touched;
use crate::history::session_queue::changed as queue_changed;
use crate::platform::fs::{Ro, RoFile};
use crate::wire::{Changed, Frame, RereadWhy, SeqCounter, Topic};
use crate::wire::{FrameMake as _, FrameRules as _, TopicExt as _};
use cmd_wire::frame::{HiddenNow, Relayed};
use copy_core::discard::{Discard, Why};
use face_core::book::SessionBook;
use notify::{RecursiveMode, Watcher as _};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

// U2：平台原语搬进 `platform/`（§1.1 第一条解耦线）。这里 re-import 回来，
// 调用点一处未改 —— 纯重构，行为逐字不变。
use crate::platform::paths::{is_under, path_key};
use crate::platform::proc::pid_alive;
// 只在测试段用到的几个（生产段的调用点随函数一起搬走了）。分开写而不是给整条 `use`
// 加 `#[cfg(test)]`：上面那一个生产段真在用，混在一起会让「谁是生产依赖」看不出来。
// U4a：`pidfd_open` 只在 Linux 上存在（`pidwatch-core` 的 `linux.rs`）。
// 少这个 cfg 会让 `cargo check --all-targets --target …windows-msvc` 红 —— 而那正是
// §1.1 第一条解耦线的**唯一真判据**（计划自审 §0.5-3：cfg 位置扫描抓不到 pidfd）。
use super::tmux_observe::{
    classify_with_server_state, diff_closed, observation_parts, run_tmux_probe, tmux_socket_dir,
    ServerState, TmuxObservation, TmuxProbe,
};
#[cfg(test)]
use crate::platform::liveness::is_same_live_process;
#[cfg(any(test, feature = "test-support"))]
use crate::platform::proc::proc_starttime;
#[cfg(test)]
use crate::platform::proc::{parse_btime, session_alive, start_epoch_from_ticks};
#[cfg(all(test, target_os = "linux"))]
use pidwatch_core::pidfd_open;
use tokio::sync::mpsc;

// ============ 统一事件 channel + pidfd 判活 ============
//
// `watch_loop` 只等**一个** `mpsc<WatchEvent>`：所有事件源（notify / pidfd / tmux 探测 / 外部戳 …）都往这一个 channel 发，
// 等的期限只有「久未动静」与主运行心跳那两个到点时刻（见主循环）。没有轮询、没有定时器。
// 加事件源 ＝ 加一个 `WatchEvent` 变体 ＋ 一个发送方；不另挂独立线程 ＋ 定时器。

/// `watch_loop` 消费的统一事件。
enum WatchEvent {
    /// 这台问过一条会话的记录在不在（[`record_seen`]）。
    RecordSeen { sid: String, present: bool },
    /// 需手动的铃响了一声：此刻挂着待答请求的那几条 · 哪条会话（`None` ＝ 整份；[`hear_asks`]）。
    Asked {
        now: std::collections::BTreeSet<String>,
        moved: Option<String>,
    },
    /// 文件系统那道耳朵有新路径了（[`FsSink`] 叫醒；路径在 [`FsPending`] 里，reader 醒来整份取走）。
    Notify,
    /// 那道耳朵报了错（notify 后端的错）。
    NotifyFailed(notify::Error),
    /// **P3：tmux server 的 pidfd 醒了** —— 那个 server 进程实例已退出 ⇒ 等价于零会话。
    ///
    /// 带 `pid` 同样是为了挡陈旧唤醒（server 复活后是**新** pid，旧看守迟到的事件要被忽略）。
    TmuxServerGone { pid: u32 },
    /// **pidfd 醒了**：这个 pidfile 当时追踪的那个进程实例已退出。
    ///
    /// 带 `pid` 是为了挡**陈旧唤醒**：同一 pidfile 路径可能已换成别的 pid
    /// （`/clear` 原地换 sid、PID 复用写同路径），或已被移除。消费侧比对
    /// `state.sessions[key].pid == pid` 才退休 ⇒ 天然幂等。
    PidDied { key: PathBuf, pid: u32 },
    /// 一次性 `tmux ls` 探测线程的结果。
    TmuxObserved(TmuxProbe),
    /// 起来时探一次 tmux（[`initial_tmux_probe`] 发，只此一次）。
    TmuxProbeDue,
    /// 外部戳一下：与 [`WatchEvent::TmuxProbeDue`] 走同一段（立刻重探 tmux、同一条差分 / 发帧路径），
    /// 来源是事件（tmux hook → `--tmux-notify` → `SIGUSR1` → 这里）。分成两个变体是为了分得出来源：
    /// 「还有没有人在戳」是判 hook 通路活着没有的唯一线索。事件源 `SIGUSR1` 只在 unix 上有，它跟着只在那一臂存在。
    #[cfg(unix)]
    Poke,
    /// 显式停机：`stream/entry.rs` 在 writer 结束 / 收到停机信号后经 [`WatcherPoke::shutdown`] 发它。
    /// 主循环没有定期醒来复查 `sink.is_closed()`，没有它 reader 线程会一直等在 `recv()` 上，「没人听就停读」这条性质就丢了。
    Shutdown,
    /// 别台那条常驻流上的事（本机后端那几条 feed 交的，[`relay`]）：投给每条连接。
    Relay(Frame),
    /// 「开着即活」那几家的记录根下，一批文件被新建 / 打开 / 写完关闭（`platform::writers::watch_opens` 交的一批）。
    Writers(crate::platform::writers::OpenBatch),
    /// 用户按了「重新对齐」，或文件耳朵溢出 · 报错（[`FsSink`] 投的整机那一份，没人等回话）：与起步同一套（耳朵重挂 · pidfile 对表 · 重探 tmux · 账号清单），
    /// 做完把差异回给 `done`。`only` = 只对这一个 sid（关卡 2「对齐后重试」：重验 ＋ 重打）。
    Resync {
        only: Option<String>,
        done: std::sync::mpsc::Sender<Reconciled>,
    },
    /// 这条流报了它此刻在看哪几个会话（`stream-watch`，整份换）：回刚进名单的那几个从第几行起上流（[`watch_sessions`]）。
    Watch {
        /// 哪条连接报的（[`Attachment`] 的号）。
        sub: u64,
        ask: crate::wire::WatchAsk,
        done: tokio::sync::oneshot::Sender<Vec<crate::wire::WatchFrom>>,
    },
    /// 一条流连接接上来了：从这一刻起它收这台的帧（先收一份此刻的样子，[`join`]）；带着 attach 行里的名单（没带 ⇒ 全看）。
    Join(Sub, Option<crate::wire::WatchAsk>),
    /// 那条流连接走了（[`Attachment`] 丢了）。
    Leave(u64),
    /// 等一条起好的会话报到（[`expect_arrival`]，`session-arrive` 交的）：`since` 之后报到、`by` 认得出的那一条 ⇒ 交 `tell`。
    Arrive {
        by: cmd_wire::sessions::session::ArriveBy,
        since: u64,
        tell: crate::observe::arrivals::Tell,
    },
    /// 一条会话的后台预读做完了 · 冷开的那几份补齐了（线程池交回，[`landed`] 装回）。
    Primed(Landed),
}

/// 文件系统那道耳朵报过、reader 还没取走的路径（先后照到达，同一条只记一次）。
/// 不经计时器合并：reader 醒来整份取走、照此刻的盘读到尾；它读的时候再来的事件只并进这里（「还要再读一次」），不另叫醒。
/// 溢出 · 报错要的整机对齐同样并：投出去的那一份 reader 还没接手 ⇒ 不另投（`realign`）。
#[derive(Default)]
pub(crate) struct FsPending(
    std::sync::Mutex<Vec<PathBuf>>,
    std::sync::atomic::AtomicBool,
);

impl FsPending {
    /// 并进几条路径；回：名单是不是从空变成了非空（⇒ 该叫醒 reader 一次）。
    fn add(&self, paths: Vec<PathBuf>) -> bool {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let wake = g.is_empty();
        for p in paths {
            if !g.contains(&p) {
                g.push(p);
            }
        }
        wake && !g.is_empty()
    }

    /// 整份取走（之后再来的另叫醒）。
    fn take(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// 要一趟整机对齐；回：之前没有一份在等 reader 接手（⇒ 该投一份）。
    fn realign_wanted(&self) -> bool {
        !self.1.swap(true, std::sync::atomic::Ordering::SeqCst)
    }

    /// reader 接手了一趟整机对齐：之后再溢出 · 再报错的另投一份。
    fn realign_begun(&self) {
        self.1.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// P2：notify 的事件并进 [`FsPending`]、名单从空变非空才往统一 channel 投一声（零额外线程 —— `notify` 本来就在自己的
/// 线程里回调 handler）。
struct FsSink {
    pending: std::sync::Arc<FsPending>,
    tx: std::sync::mpsc::Sender<WatchEvent>,
}

impl notify::EventHandler for FsSink {
    fn handle_event(&mut self, event: notify::Result<notify::Event>) {
        // 接收端已走（reader 退出）⇒ 丢弃即可，不 panic。
        match event {
            // 溢出（inotify 队列满了：notify 交一条带 Rescan 标、paths 为空的事件）：这一阵漏了哪些说不清 ⇒ 整机对齐一趟。
            Ok(ev) if ev.need_rescan() => self.realign(),
            // notify 7 起 inotify 也报「打开了」：本进程自己读一下被监视的目录 · 文件就又叫醒自己（重挂时 `read_dir`
            // 那一下 ⇒ 账号目录「变了」⇒ 再重挂 …）。打开不是改动，不进名单。
            Ok(ev) if is_open(&ev.kind) => {}
            Ok(ev) => {
                if self.pending.add(ev.paths) {
                    self.tx.send(WatchEvent::Notify).discard(Why::PeerGone);
                }
            }
            // 耳朵报了错：同样说不清漏了什么 ⇒ 记一声，再整机对齐一趟。
            Err(e) => {
                self.tx
                    .send(WatchEvent::NotifyFailed(e))
                    .discard(Why::PeerGone);
                self.realign();
            }
        }
    }
}

impl FsSink {
    /// 投一份整机的「重新对齐」（耳朵重挂 · 对表 · 补读，与人点的那一臂同一段）。没人等回话：应答端当场丢掉，那一臂回不去就算了。
    /// 已有一份投出去、reader 还没接手 ⇒ 不另投。
    fn realign(&self) {
        if !self.pending.realign_wanted() {
            return;
        }
        let (done, _) = std::sync::mpsc::channel::<Reconciled>();
        self.tx
            .send(WatchEvent::Resync { only: None, done })
            .discard(Why::PeerGone);
    }
}

fn is_open(kind: &notify::EventKind) -> bool {
    matches!(
        kind,
        notify::EventKind::Access(notify::event::AccessKind::Open(_))
    )
}

/// 文件系统那道耳朵：notify 原生监听 ＋ 它报过还没取走的那张名单。
fn fs_ears(
    tx: std::sync::mpsc::Sender<WatchEvent>,
) -> notify::Result<(notify::RecommendedWatcher, std::sync::Arc<FsPending>)> {
    let pending = std::sync::Arc::new(FsPending::default());
    let w = notify::recommended_watcher(FsSink {
        pending: pending.clone(),
        tx,
    })?;
    Ok((w, pending))
}

/// P3：pidfd 看守的目标——决定醒了之后发哪个事件。**让 `spawn_pid_watcher` 一份实现服务
/// 两种目标 ⇒ 全 crate 只有一处 pidfd 的 `unsafe`。**
#[derive(Debug, Clone, PartialEq, Eq)]
enum PidWatchTarget {
    /// 会话进程（P2）：醒了发 `PidDied { key, pid }`。
    Session { key: PathBuf },
    /// tmux server（P3）：醒了发 `TmuxServerGone { pid }`。
    TmuxServer,
}

impl PidWatchTarget {
    fn death_event(&self, pid: u32) -> WatchEvent {
        match self {
            PidWatchTarget::Session { key } => WatchEvent::PidDied {
                key: key.clone(),
                pid,
            },
            PidWatchTarget::TmuxServer => WatchEvent::TmuxServerGone { pid },
        }
    }
}

/// **薄包装**：把 `pidwatch_core::watch_pid_until_exit` 的「判死」回调
/// 落成本模块的域事件。U2 切分后本函数**只剩这一件事** —— 平台那半（pidfd_open /
/// poll / 起线程）在 `pidwatch-core`，它不知道 `WatchEvent` 是什么；身份复核问的是本 crate 的 `session_alive`。
fn spawn_pid_watcher(
    target: PidWatchTarget,
    pid: u32,
    expected_start: Option<u64>,
    tx: std::sync::mpsc::Sender<WatchEvent>,
) {
    pidwatch_core::watch_pid_until_exit(
        pid,
        || crate::platform::proc::session_alive(pid, expected_start),
        move || {
            tx.send(target.death_event(pid)).discard(Why::PeerGone);
        },
    );
}

/// watcher 看见、控制面去做的那三件事 —— 改世界的不在观测侧，watcher 只在那一刻报一声（起 watcher 时由 `stream/entry.rs` 接上控制面那三个函数）。
/// 三件的时机都只有观测侧有：「tmux server 起来了」是 socket 目录 inotify 看到的；`(pid, sid)` 只在 pidfile 出现 / 改写那一刻同时在手。
#[derive(Clone, Copy)]
pub struct Reactions {
    /// tmux server（重新）起来了 ⇒ 给它装通知 hook（hook 活在 server 内存里，server 每次起来都要重装；`control::sessions::terminals::tmux_hook::install_for_this_process`）。
    pub tmux_server_up: fn(),
    /// pidfile 出现 / 改写：`ccm` 给这个 pid 留过便条 ⇒ 记下 `sid → 号`（`control::sessions::launch::launch_account::adopt_seen`；写句柄是起 watcher 时交进来的那一份）。
    pub session_seen: fn(&crate::platform::fs::Own, u32, &str),
    /// 给这个 pid 的窗格打身份标（`control::sessions::terminals::identity_tag::tag_seen`）：回（这条会话住在什么容器里，这次真写了没有，这个进程有没有控制终端）——
    /// 容器随 `session_added` 报出去，写了几个进对账的回数，没控制终端的当后台宣告。
    pub tag: Tag,
    /// 一条刚宣告的会话跑在哪个号下（`accounts::manage::library::account_of_process_here`）：观测侧不认识账号库，只在宣告那一刻问一声。
    pub account_of: AccountOf,
    /// 读记录那一路一行解出官方客户端自报的额度（[`crate::agents::Translated::quota_said`]）⇒ 当场交上层认号进账
    /// （`accounts::manage::library::quota_said_here`）：观测侧只交（那一家, 记录路径, 那几窗），不认号、不碰额度账。
    pub quota_said: QuotaSaid,
    /// 实时那条行帧出去之前问开着的插件要附哪几格（扩展点 `record_cells` 实时那一口，`faces::sessions::record::record_cells::live`）：
    /// 观测侧只交（会话 id, 那条记录），不认插件；出不出格由插件判。
    pub record_cells: LiveCells,
}

/// 实时行问格那一手的形状（[`Reactions::record_cells`]）：会话 id · 那条记录 ⇒ 各插件的格（照登记处的先后）。
pub type LiveCells =
    fn(&str, &crate::agents::record::Record) -> Vec<cmd_wire::sessions::record::cells::RecordCell>;

/// 交自报额度那一手的形状（[`Reactions::quota_said`]）：写句柄 · 那一家 · 记录路径 · 自报的窗。
pub type QuotaSaid =
    fn(&crate::platform::fs::Own, &'static str, &Path, Vec<crate::agents::QuotaWindow>);

/// 打身份标那一手的形状（[`Reactions::tag`]）。
pub(crate) type Tag = fn(u32, &str) -> crate::host::managed::Tagged;

/// 宣告时判号那一手的形状（[`Reactions::account_of`]）：pid ＋ 写那份记录的那一家 ⇒ 号名（照那一家的号载体对那一家的号）；判不了 ⇒ `None`。
pub type AccountOf = fn(u32, &'static str) -> Option<String>;

/// 打标托管那一臂的形状（[`ReaderState::hosted`]）：住在托管终端里 ⇒ 结局；不住 ⇒ `None`（交 [`Tag`] 那一手）。
pub(crate) type Hosted = fn(u32, &str) -> Option<crate::host::managed::Tagged>;

/// 没接上打标的那一手（夹具）：不打、不写。
fn untagged(_: u32, _: &str) -> crate::host::managed::Tagged {
    crate::host::managed::Tagged::default()
}

/// 没接上判号的那一手（夹具）：不说是哪个号。
fn unjudged(_: u32, _: &'static str) -> Option<String> {
    None
}

/// 这台的账号库目录（`<家>/` ＋ 契约常量 `ACCOUNTS_DIR_REL`）：watcher 盯清单与各号凭据文件用。
/// 家说不出（判只在 [`crate::platform::paths::under_home`]）⇒ `None`：不盯，不落到相对路径。
fn accts_dir_here(home: Option<&Path>) -> Option<PathBuf> {
    crate::platform::paths::under_home(home, relay_route_core::ACCOUNTS_DIR_REL).ok()
}

/// 这台的配置文件（`<家>/` ＋ 契约常量 `PROFILES_REL`）：watcher 盯它翻 `changed {profiles}`。家说不出 ⇒ `None`，不盯。
fn profiles_file_here(home: Option<&Path>) -> Option<PathBuf> {
    crate::platform::paths::under_home(home, relay_route_core::PROFILES_REL).ok()
}

/// 这一批文件事件里有没有那份账号 manifest。**抽出来是为了判据**：
/// 事件循环本身要起 tmux 探测，单测不许碰用户真实的 tmux server（`C7i`）。家说不出（`manifest` 缺）⇒ 不算。
fn manifest_touched<'a>(
    mut paths: impl Iterator<Item = &'a Path>,
    manifest: Option<&Path>,
) -> bool {
    manifest.is_some_and(|m| paths.any(|p| p == m))
}

/// 这一批文件事件里有没有哪个号记「MCP 要登录」的那份文件（`files`：注册表里各家的那个名字）：在那一家的家目录里，
/// （`homes` 里哪一家的），或在账号库里某个号的目录里（都只认直接子项：watcher 盯的就是这两层，不递归）。同 [`manifest_touched`] 抽出来给判据。
fn needs_login_touched<'a>(
    mut paths: impl Iterator<Item = &'a Path>,
    accts_dir: Option<&Path>,
    homes: &[crate::agents::AgentHome],
    files: &[&str],
) -> bool {
    paths.any(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| files.contains(&n))
            && (homes.iter().any(|h| p.parent() == Some(h.home.as_path()))
                || accts_dir.is_some_and(|a| p.parent().and_then(Path::parent) == Some(a)))
    })
}

/// P2：挂 pidfd 看守的幂等入口。`events_tx` 为 `None`（单元测试）时什么都不做。
fn arm_pid_watcher(key: &Path, pid: u32, expected_start: Option<u64>, state: &mut ReaderState) {
    let Some(tx) = state.events_tx.clone() else {
        return;
    };
    // F11：键含 `expected_start` ⇒ **同 pid 但换了进程实例（PID 复用）也会重新挂**。
    if !state
        .pid_watched
        .insert((key.to_path_buf(), pid, expected_start))
    {
        return; // 这个 (pidfile, pid, starttime) 已经挂过了
    }
    // ★★ **这一步打一行日志**：「pidfd 看守到底有没有挂上」从外面**看不见**，
    // 不打就只能推断、不能读数（全链里杀掉 claude 一帧 removed 都没有时，要靠它分清是不是这一跳）。
    // ⚠ 量级：每个会话一次（`pid_watched` 挡住重复），不会淹日志。
    tracing::info!(
        "pidfd 看守已挂: pid={pid} start={expected_start:?} key={}",
        key.display()
    );
    spawn_pid_watcher(
        PidWatchTarget::Session {
            key: key.to_path_buf(),
        },
        pid,
        expected_start,
        tx,
    );
}

/// **P5：一次性初探**（取代 P2 那个 8s ticker 线程）。
///
/// **删 ticker 时差点顺手删掉的东西**：它除了打节拍，还承担「**首轮立即发一拍**」——
/// monitor 一连上就该拿到 tmux 状态。全删的话，backend 要等到第一个 hook 触发才会探，
/// 空闲机器上可能是**永远**。所以节拍没了，但这一下要留下。
///
/// 之后的每一拍都由事件驱动：tmux hook → `--tmux-notify` → SIGUSR1 → `WatchEvent::Poke`
/// （P4），server 生死由 pidfd / socket inotify 管（P3）。**零定时器。**
fn initial_tmux_probe(tx: &std::sync::mpsc::Sender<WatchEvent>) {
    // send 失败 = reader 已经走了 ⇒ 无所谓。
    tx.send(WatchEvent::TmuxProbeDue).discard(Why::PeerGone);
}

/// tmux 探测的在途账：同时最多一个探测线程（`inflight`）；在途时又来的触发不丢，记成 `again`，
/// 那一份回来后补探一次（在途那一份是触发之前起的，读到的可能是旧的）。
#[derive(Default)]
struct ProbeGate {
    inflight: bool,
    again: bool,
}

/// 起一次 tmux 探测（一次性后台线程，结果回 `TmuxObserved`）。已有在途的就不起、记下回来再探 —— `inflight` 只在这里置位、
/// 只在收到 `TmuxObserved` 时清。回真 = 这次真起了（会话账本据此知道「摘除之后才起」的那一份在路上了）。
fn start_tmux_probe(
    probe: &mut ProbeGate,
    tx: &std::sync::mpsc::Sender<WatchEvent>,
    sink: &mut FrameSink,
) -> bool {
    if probe.inflight {
        probe.again = true;
        return false;
    }
    probe.inflight = true;
    sink.observing();
    let tx = tx.clone();
    std::thread::spawn(move || {
        tx.send(WatchEvent::TmuxObserved(run_tmux_probe()))
            .discard(Why::PeerGone);
    });
    true
}

/// 一条流连接的出方向通道最多压住多少字节（帧按序列化的大小记账：进通道时记上，写出那一头取走时还回）。
///
/// 挡的是写出那一头跟不上时内存无界增长；一帧装不下就丢、记账，排空后先出 `Overflow`（[`Sub::push`]）。
pub const CHANNEL_MAX_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 32 << 20,
    over: cap_core::Over::DropAndReport,
};

/// 造一条出方向通道，最多压住 `cap` 字节（生产只用 [`CHANNEL_MAX_BYTES`]，夹具给小的）。
pub fn frame_channel(cap: usize) -> (FrameTx, FrameRx) {
    let (tx, rx) = mpsc::unbounded_channel::<(Frame, usize)>();
    let held = std::sync::Arc::new(AtomicUsize::new(0));
    (
        FrameTx {
            tx,
            held: held.clone(),
            cap,
        },
        FrameRx { rx, held },
    )
}

/// 出方向通道的发送端（reader 那一头）：压住的字节再加这一帧会过上限 ⇒ 不收、把帧交回。
pub struct FrameTx {
    tx: mpsc::UnboundedSender<(Frame, usize)>,
    held: std::sync::Arc<AtomicUsize>,
    cap: usize,
}

impl FrameTx {
    #[expect(
        clippy::result_large_err,
        reason = "回的是 tokio 的 `TrySendError<Frame>`：满了要把那一帧原样交还调用方（它定丢不丢、记不记账），装箱只为过这条会多一次分配"
    )]
    pub fn try_send(&self, frame: Frame) -> Result<(), mpsc::error::TrySendError<Frame>> {
        let n = wire_bytes(&frame);
        if self.held.load(Ordering::Acquire) + n > self.cap {
            return Err(mpsc::error::TrySendError::Full(frame));
        }
        self.held.fetch_add(n, Ordering::AcqRel);
        self.tx.send((frame, n)).map_err(|e| {
            self.held.fetch_sub(n, Ordering::AcqRel);
            mpsc::error::TrySendError::Closed(e.0 .0)
        })
    }

    fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }
}

/// 出方向通道的接收端（写出那一头）：取走一帧就把它的字节还回去。
pub struct FrameRx {
    rx: mpsc::UnboundedReceiver<(Frame, usize)>,
    held: std::sync::Arc<AtomicUsize>,
}

impl FrameRx {
    pub async fn recv(&mut self) -> Option<Frame> {
        let (frame, n) = self.rx.recv().await?;
        self.held.fetch_sub(n, Ordering::AcqRel);
        Some(frame)
    }
}

/// 一帧序列化之后多少字节（只数，不攒）。
fn wire_bytes(frame: &Frame) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut c = Count(0);
    serde_json::to_writer(&mut c, frame).map_or(0, |()| c.0)
}

/// 把 watch 挂到某个目录上，**可重入**：目录没了就翻记账，在就先 `unwatch` 再 `watch`。
///
/// # 为什么每个挂点都要这一套
///
/// inotify 的 watch 绑在 **inode** 上。本仓 08-13 一天之内在**三处**踩到同一个形状：
/// `sessions/`（第十拍）· tmux socket 目录（第二十二拍）· `projects/`（最后一拍）——
/// 症状都是「目录被删掉再重建之后，那一路的帧永远不来，而且没有任何错误」。
/// ⇒ 与其每处各写一遍，不如**只有一份**：改一处漏两处正是本仓一路在收的那族。
///
/// ⚠ 不做重扫：`sessions/` 那侧需要「挂上顺带把已有 pidfile 过一遍」，那是它**特有**的
/// （见 `rewatch_sessions`）；`projects/` 的历史由 `process_jsonl` 按 sid 决定要不要读，
/// 在这里重扫会把**整棵历史**拉一遍 —— 那正是 `P0` 立件时要消灭的行为。
fn rewatch_dir(
    fs_watch: &mut impl notify::Watcher,
    dir: &Path,
    watched: &mut bool,
    mode: RecursiveMode,
) {
    if !dir.is_dir() {
        if *watched {
            tracing::info!("目录消失了 {} —— 解除记账，等它回来再挂", dir.display());
            fs_watch.unwatch(dir).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
            *watched = false;
        }
        return;
    }
    fs_watch.unwatch(dir).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
    match fs_watch.watch(dir, mode) {
        Ok(()) => {
            if !*watched {
                tracing::info!("已（重新）挂上 watch: {}", dir.display());
            }
            *watched = true;
        }
        Err(e) => {
            *watched = false;
            tracing::warn!("挂 watch 失败 {}: {e}（下次事件再试）", dir.display());
        }
    }
}

/// 可重入地挂 `agent_home` 本身；不在 ⇒ 退一层挂它的上一层（同 tmux socket 目录）。回 `true` = 这次刚挂上它本身。
/// 上一层挂上不摘：它可能与别的挂点同一目录（`unwatch` 会连带摘掉），留着也听得见 `agent_home` 被删后重建。
/// `what` = 日志里怎么称呼它（账号目录也走这一个函数）。
fn rewatch_agent_home(
    fs_watch: &mut impl notify::Watcher,
    agent_home: &Path,
    what: &str,
    home_watched: &mut bool,
    parent_watched: &mut bool,
) -> bool {
    if agent_home.is_dir() {
        let was = *home_watched;
        // 无条件先 unwatch 再 watch：分不清「同 inode 的普通事件」与「换了 inode」（`rewatch_dir` 同一条纪律）。
        fs_watch.unwatch(agent_home).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
        return match fs_watch.watch(agent_home, RecursiveMode::NonRecursive) {
            Ok(()) => {
                *home_watched = true;
                if !was {
                    tracing::info!("已挂上 {what}: {}", agent_home.display());
                }
                !was
            }
            Err(e) => {
                *home_watched = false;
                // 挂不上不致命（退回「起来时是什么样就什么样」），但**要说出来**。
                tracing::warn!(
                    "watch failed for {}: {e} —— 子目录若被重建，本后端将听不见（下次事件再试）",
                    agent_home.display()
                );
                false
            }
        };
    }
    if *home_watched {
        tracing::info!(
            "{what} 消失了 {} —— 解除记账，等它回来再挂",
            agent_home.display()
        );
        fs_watch.unwatch(agent_home).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
        *home_watched = false;
    }
    if *parent_watched {
        return false;
    }
    match agent_home.parent().filter(|d| d.is_dir()) {
        Some(parent) => match fs_watch
            .watch(parent, RecursiveMode::NonRecursive)
        {
            Ok(()) => {
                *parent_watched = true;
                tracing::warn!(
                    "{what} 还没有：{} —— 先盯着它的上一层 {}，出现时自动挂上",
                    agent_home.display(),
                    parent.display()
                );
            }
            Err(e) => tracing::warn!(
                "{what} 还没有：{}，它的上一层 {} 挂不上 watch（{e}）—— 它之后被建出来，本后端看不见，要重启后端",
                agent_home.display(),
                parent.display()
            ),
        },
        // 设计只退一层（与 tmux socket 目录那条同形）；上一层也不在 ⇒ 说真话，不再往上爬。
        None => tracing::warn!(
            "{what} 还没有：{}，它的上一层也不在 —— 本后端不会看见它，建出来之后要重启后端",
            agent_home.display()
        ),
    }
    false
}

/// 这台的会话注解表 ＋ 这台有组员的那几片组（读不了 · 推不出家目录 ⇒ 两样都空：当没有改过名；历史清单 · `groups-read` 那一路照旧说为什么）。
fn annotations_table() -> (
    crate::history::history_annotations::Table,
    crate::history::history_annotations::Book,
) {
    match crate::history::history_annotations::load_all() {
        Some(Ok(both)) => both,
        _ => Default::default(),
    }
}

/// 配置文件（`~/.cc-monitor/profiles.toml`）那道耳朵：盯它所在的目录（不递归；写它是「写旁名再换名上位」，盯文件本身换名之后就聋了）。
/// 目录起步不在 ⇒ 先挂上一层，出现时重挂（与 `agent_home` 同一个函数）。
pub(crate) struct ProfilesEar {
    file: PathBuf,
    dir: PathBuf,
    watched: bool,
    parent_watched: bool,
}

impl ProfilesEar {
    pub(crate) fn new(file: PathBuf) -> Option<Self> {
        let dir = file.parent()?.to_path_buf();
        Some(ProfilesEar {
            file,
            dir,
            watched: false,
            parent_watched: false,
        })
    }

    pub(crate) fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        rewatch_agent_home(
            fs_watch,
            &self.dir,
            "profiles dir",
            &mut self.watched,
            &mut self.parent_watched,
        );
    }

    /// 一批事件里配置文件动没动。目录自己出现 / 消失 ⇒ 重挂，也算动了（里面的配置文件可能跟着来了 / 没了）。
    pub(crate) fn touched<'a>(
        &mut self,
        fs_watch: &mut impl notify::Watcher,
        paths: impl Iterator<Item = &'a Path>,
    ) -> bool {
        let mut hit = false;
        let mut dir_moved = false;
        for p in paths {
            hit |= p == self.file;
            dir_moved |= p == self.dir;
        }
        if dir_moved {
            self.arm(fs_watch);
        }
        hit || dir_moved
    }
}

/// 会话输入队那一层（`~/.cc-monitor/session-queue/`）那道耳朵：盯这个目录（不递归），起步不在 ⇒ 先挂上一层、出现时重挂（同配置文件那道）。
/// 一批里动过的每一份 `<sid>.json` ⇒ 那条会话的队变了（别的进程投的也算），叫一声投递那一侧（[`crate::history::session_queue::moved`]）。
struct QueueEar {
    dir: PathBuf,
    watched: bool,
    parent_watched: bool,
}

impl QueueEar {
    fn new() -> Option<Self> {
        Some(QueueEar {
            dir: crate::history::session_queue::dir_here()?,
            watched: false,
            parent_watched: false,
        })
    }

    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        rewatch_agent_home(
            fs_watch,
            &self.dir,
            "session queue dir",
            &mut self.watched,
            &mut self.parent_watched,
        );
    }

    /// 一批事件里动过的那几条会话的队（`None` ＝ 没动）：目录自己出现 / 消失 ⇒ 重挂，也算动了，盘上此刻有的每一条都算
    /// （重挂之前写进去的那几份听不见）；否则是动过的那几份 `<sid>.json`。
    fn touched<'a>(
        &mut self,
        fs_watch: &mut impl notify::Watcher,
        paths: impl Iterator<Item = &'a Path> + Clone,
        own: Option<&crate::platform::fs::Own>,
    ) -> Option<Vec<String>> {
        if paths.clone().any(|p| p == self.dir) {
            self.arm(fs_watch);
            return Some(
                own.map(crate::history::session_queue::sids)
                    .unwrap_or_default(),
            );
        }
        let sids = crate::history::session_queue::sids_touched(paths, &self.dir);
        (!sids.is_empty()).then_some(sids)
    }
}

/// 一个目录 ＋ 它下面每个子目录（都不递归）那道耳朵：目录起步不在 ⇒ 挂它的上一层；
/// 它出现 / 被删重建（它自己路径上的事件）⇒ 按盘上此刻重挂（与 `agent_home` 同一个函数，VIS2 S3 同法）；
/// 它里面多了 / 少了一项 ⇒ 按盘上此刻重挂各子目录（[`Self::arm_subs`]）。账号目录（[`AccountsEar`]）· 托管终端那一层（[`HostsEar`]）都是它。
struct SubdirsEar {
    dir: PathBuf,
    /// 日志里怎么称呼它。
    what: &'static str,
    watched: bool,
    parent_watched: bool,
    /// 此刻挂着的各子目录。
    subs: std::collections::BTreeSet<PathBuf>,
}

/// 一个事件路径落在 [`SubdirsEar`] 的哪一层。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubdirsHit {
    /// 目录自己（出现 / 消失 / 换了 inode）：整个重挂过了。
    Dir,
    /// 目录里的一项（多了 / 少了一个子目录）：各子目录重挂过了。
    Entry,
}

impl SubdirsEar {
    fn new(dir: &Path, what: &'static str) -> Self {
        SubdirsEar {
            dir: dir.to_path_buf(),
            what,
            watched: false,
            parent_watched: false,
            subs: std::collections::BTreeSet::new(),
        }
    }

    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        rewatch_agent_home(
            fs_watch,
            &self.dir,
            self.what,
            &mut self.watched,
            &mut self.parent_watched,
        );
        self.arm_subs(fs_watch);
    }

    /// 目录自己 · 它里面的一项上的事件 ⇒ 按盘上此刻重挂、说是哪一层；别处 ⇒ `None`（交各耳朵自己认）。
    fn on_path(&mut self, fs_watch: &mut impl notify::Watcher, p: &Path) -> Option<SubdirsHit> {
        if p == self.dir.as_path() {
            self.arm(fs_watch);
            return Some(SubdirsHit::Dir);
        }
        if p.parent() == Some(self.dir.as_path()) {
            self.arm_subs(fs_watch);
            return Some(SubdirsHit::Entry);
        }
        None
    }

    /// 按盘上此刻挂各子目录：新出现的挂上，不在了的摘掉（符号链接不跟）。
    fn arm_subs(&mut self, fs_watch: &mut impl notify::Watcher) {
        let now: std::collections::BTreeSet<PathBuf> = Ro::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        for gone in self.subs.difference(&now) {
            fs_watch.unwatch(gone).discard(Why::Reap); // 不在了的子目录撤掉 watch：目录已删时 unwatch 本来就会失败
        }
        let fresh: Vec<PathBuf> = now.difference(&self.subs).cloned().collect();
        self.subs.retain(|p| now.contains(p));
        for d in fresh {
            match fs_watch.watch(&d, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.subs.insert(d);
                }
                Err(e) => tracing::warn!("监视 {} 底下的 {} 失败: {e}", self.what, d.display()),
            }
        }
    }
}

/// 账号 manifest 所在目录那道耳朵（[`SubdirsEar`]）：另挂它下面每个号的目录：号的凭据文件出现 / 变了 ⇒ 也算「清单可能变了」
/// （登录完成那一刻界面自己变「已登录」）。
struct AccountsEar(SubdirsEar);

impl AccountsEar {
    fn new(dir: &Path) -> Self {
        AccountsEar(SubdirsEar::new(dir, "accounts dir"))
    }

    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        self.0.arm(fs_watch);
    }

    /// 一个事件路径 ⇒ 要不要发「清单可能变了」：账号目录自己出现 / 消失（重挂）· 某个号的凭据文件动了 ⇒ `true`；
    /// 账号目录里多了 / 少了一项 ⇒ 重挂各号目录（清单本身动没动由调用方看 manifest）。
    fn on_path(&mut self, fs_watch: &mut impl notify::Watcher, p: &Path) -> bool {
        match self.0.on_path(fs_watch, p) {
            Some(SubdirsHit::Dir) => true,
            Some(SubdirsHit::Entry) => false,
            None => credentials_touched_among(crate::agents::REGISTRY, p, &self.0.dir),
        }
    }
}

/// 托管终端那一层（数据目录底下 `hosts/`，[`crate::host::managed::home::hosts_dir`]）那道耳朵（[`SubdirsEar`]：各托管终端的家各挂一道）。
/// 哪个托管终端的事实（`facts.json`）一改 ⇒ 在跟的会话当场重对一次打标（[`retag_hosted`]）：里面那个 ccm 交来的那一跳
/// 与会话 pidfile 谁先落盘没有保证，那一跳后到时不等下一次 pidfile 改写 · `resync`。
/// 新来一个托管终端的家（它里面的事实可能在挂上之前就写了）· 这一层自己出现也算一改：挂好再按盘上此刻对。
struct HostsEar(SubdirsEar);

impl HostsEar {
    fn new(own: &crate::platform::fs::Own) -> Option<Self> {
        match crate::host::managed::home::hosts_dir(own) {
            Ok(dir) => Some(HostsEar(SubdirsEar::new(dir.as_path(), "hosts dir"))),
            // 开发日志：这台的数据目录说不出 ⇒ 托管终端的事实改了听不见（打标照 pidfile 改写 · resync 补）。
            Err(s) => {
                tracing::warn!("托管终端那一层说不出在哪（事实改了听不见）：{}", s.logged());
                None
            }
        }
    }

    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        self.0.arm(fs_watch);
    }

    /// 一批事件里有没有哪个托管终端的事实可能改了（批内合并：一批只对一次）。
    fn touched<'a>(
        &mut self,
        fs_watch: &mut impl notify::Watcher,
        paths: impl Iterator<Item = &'a Path>,
    ) -> bool {
        let mut hit = false;
        for p in paths {
            hit |= match self.0.on_path(fs_watch, p) {
                Some(_) => true,
                None => {
                    p.file_name() == Some(std::ffi::OsStr::new(crate::host::managed::home::FACTS))
                        && p.parent().and_then(Path::parent) == Some(self.0.dir.as_path())
                }
            };
        }
        hit
    }
}

/// 屏那一层（数据目录底下 `screens/`，托管进程公共层的家那一种）那道耳朵：这一层与各块屏的家走 [`SubdirsEar`]，
/// 另挂每个家里的子目录（都不递归；接手门的 `hold/` 在里面）。家来去 · 家里的事实写好 · 持有拿放（接手门改写 `hold/` 里那份记号）
/// ⇒ 这台的屏名单可能变了：一批合一帧 `changed {screens}`（不带体，客户端重问 `screen-list`）。
/// 不认家里各项叫什么（那是屏本体的事）：家里 · 家里子目录里的动静一律算。
struct ScreensEar {
    homes: SubdirsEar,
    /// 此刻挂着的各家里的子目录。
    inner: BTreeSet<PathBuf>,
}

impl ScreensEar {
    fn new(own: &crate::platform::fs::Own) -> Option<Self> {
        let kind = relay_route_core::file_name_of(relay_route_core::SCREENS_DIR_REL);
        match crate::common::hosted_home::kind_dir(own, kind) {
            Ok(dir) => Some(ScreensEar {
                homes: SubdirsEar::new(dir.as_path(), "screens dir"),
                inner: BTreeSet::new(),
            }),
            // 开发日志：这台的数据目录说不出 ⇒ 屏名单变了听不见（界面打开那一格时照问）。
            Err(s) => {
                tracing::warn!("屏那一层说不出在哪（名单变了听不见）：{}", s.logged());
                None
            }
        }
    }

    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        self.homes.arm(fs_watch);
        self.arm_inner(fs_watch);
    }

    /// 按盘上此刻挂各家里的子目录：新的挂上，不在了的摘掉（符号链接不跟）。
    fn arm_inner(&mut self, fs_watch: &mut impl notify::Watcher) {
        let now: BTreeSet<PathBuf> = self
            .homes
            .subs
            .iter()
            .flat_map(|h| {
                Ro::read_dir(h)
                    .map(|rd| {
                        rd.flatten()
                            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                            .map(|e| e.path())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .collect();
        for gone in self.inner.difference(&now) {
            fs_watch.unwatch(gone).discard(Why::Reap); // 已删时 unwatch 本来就会失败
        }
        let fresh: Vec<PathBuf> = now.difference(&self.inner).cloned().collect();
        self.inner.retain(|p| now.contains(p));
        // 挂法走可重入的 [`rewatch_dir`]：子目录被删重建（换 inode）⇒ 家那一层的事件到 `touched` ⇒ 按盘上此刻重挂。
        for d in fresh {
            let mut watched = false;
            rewatch_dir(fs_watch, &d, &mut watched, RecursiveMode::NonRecursive);
            if watched {
                self.inner.insert(d);
            }
        }
    }

    /// 一批事件里这台的屏名单可能变了没有（批内合并：一批只报一次）。
    fn touched<'a>(
        &mut self,
        fs_watch: &mut impl notify::Watcher,
        paths: impl Iterator<Item = &'a Path>,
    ) -> bool {
        let dir = self.homes.dir.clone();
        let mut hit = false;
        let mut rearm = false;
        for p in paths {
            if self.homes.on_path(fs_watch, p).is_some() {
                hit = true;
                rearm = true;
                continue;
            }
            let up2 = p.parent().and_then(Path::parent);
            if up2 == Some(dir.as_path()) {
                // 家里的一项（事实写好 · 子目录出现 / 没了 ⇒ 重挂家里的子目录）。
                hit = true;
                rearm = true;
            } else if up2.and_then(Path::parent) == Some(dir.as_path()) {
                // 家里子目录里的一项（`hold/` 里那份记号：持有拿放）。
                hit = true;
            }
        }
        if rearm {
            self.arm_inner(fs_watch);
        }
        hit
    }
}

/// `p` 是 `<账号目录>/<某号>/` 下那份凭据文件：文件名是注册表里某一家声明的凭据文件名（号表判「已登录」问的同一格，
/// `agents::creds_file_names_among`）。
fn credentials_touched_among(
    registry: &[crate::agents::Adapter],
    p: &Path,
    accts_dir: &Path,
) -> bool {
    p.file_name().is_some_and(|n| {
        n == crate::agents::LONG_TOKEN_FILE
            || crate::agents::creds_file_names_among(registry)
                .iter()
                .any(|c| n == *c)
    }) && p.parent().and_then(Path::parent) == Some(accts_dir)
}

/// `agent_home` · `projects/` · `sessions/` 三道耳朵：起步 [`Self::arm`]，之后每个事件路径交 [`Self::on_path`]。
/// 抽出来是为了真 inotify 判据与 `watch_loop` 走同一段代码。
struct HomeEars {
    agent_home: PathBuf,
    projects: PathBuf,
    sessions: PathBuf,
    /// `<agent 家>/tasks/`（递归）：会话的任务清单变了 ⇒ 一帧 `changed {tasks, key: sid}`。
    tasks: PathBuf,
    tasks_watched: bool,
    /// `agent_home` **本身**此刻挂上了没有。
    home_watched: bool,
    /// `agent_home` 不在时退一层挂的那道（它的上一层）挂过没有。挂上之后不摘（[`rewatch_agent_home`] 头注）。
    parent_watched: bool,
    projects_watched: bool,
    /// `sessions/` 的「**当前这个 inode** 我挂上了没有」。事件循环里靠它决定要不要重挂。
    sessions_watched: bool,
}

impl HomeEars {
    fn new(home: &crate::agents::AgentHome, projects: &Path, sessions: &Path) -> Self {
        HomeEars {
            agent_home: home.home.clone(),
            projects: projects.to_path_buf(),
            sessions: sessions.to_path_buf(),
            tasks: crate::observe::tasks_query::tasks_root(home),
            tasks_watched: false,
            home_watched: false,
            parent_watched: false,
            projects_watched: false,
            sessions_watched: false,
        }
    }

    /// 起步挂一次：`agent_home`（不在 ⇒ 它的上一层）· `projects/`（可重入挂法）· `sessions/`。
    fn arm(&mut self, fs_watch: &mut impl notify::Watcher) {
        // ★★ **监视 `agent_home` 本身** —— 这是「子目录出现/被换掉」的唯一耳朵。
        //
        // inotify 的 watch 绑在 **inode** 上，不是路径上。`sessions/` 被 `rm -rf` 再 `mkdir`
        // 之后是**另一个 inode**，旧 watch 还挂在那个已删的 inode 上 ⇒ 新目录里发生什么都听不见，
        // **而且不会有任何错误**（backend 活着、不吭声）。
        // 监视父目录之后，`sessions` 的创建/删除会作为**父目录里的一个事件**送到，我们据此重挂。
        rewatch_agent_home(
            fs_watch,
            &self.agent_home,
            "agent home",
            &mut self.home_watched,
            &mut self.parent_watched,
        );
        // ★★ `projects/` 也走**可重入**挂法：它是 jsonl 的来源，
        //    被换 inode 之后**行帧再也不来**（实测：删掉重建后写入，line 帧停在 1）。
        //    这是 `sessions/`（第十拍）与 socket 目录（第二十二拍）之后的**同族第三个**。
        rewatch_dir(
            fs_watch,
            &self.projects,
            &mut self.projects_watched,
            RecursiveMode::Recursive,
        );
        // `tasks/` 同一套可重入挂法（不在 ⇒ 等它作为 `agent_home` 里的一个事件出现再挂）。
        rewatch_dir(
            fs_watch,
            &self.tasks,
            &mut self.tasks_watched,
            RecursiveMode::Recursive,
        );
        // Watch sessions (flat) for PID.json add/remove. 起步挂一次，之后归 `rewatch_sessions`。
        if self.sessions.is_dir() {
            match fs_watch.watch(&self.sessions, RecursiveMode::NonRecursive) {
                Ok(()) => self.sessions_watched = true,
                Err(e) => tracing::error!("watch failed for {}: {e}", self.sessions.display()),
            }
        } else if self.home_watched {
            // 它出现时是 `agent_home` 里的一个事件 ⇒ `on_path` 重挂 ＋ 重扫（原来那句「不会再重试」是假话）。
            tracing::warn!(
                "sessions 目录还没有：{} —— 出现时自动挂上",
                self.sessions.display()
            );
        }
        // `agent_home` 自己不在那一形，`rewatch_agent_home` 已经说过了（挂没挂上它的上一层各一句）。
    }

    /// 一个事件路径：是这三个目录之一就按**盘上此刻的样子**重挂（不看事件类型 —— notify 会合并事件，
    /// 「删了又建」很可能只到一个事件，靠 kind 去分辨是猜）。
    fn on_path(
        &mut self,
        fs_watch: &mut impl notify::Watcher,
        p: &Path,
        state: &mut ReaderState,
        sink: &mut FrameSink,
    ) {
        // `agent_home` 刚出现 ⇒ 挂上它本身，再把它下面此刻已在的两个目录挂上（`sessions/` 带重扫）。
        if p == self.agent_home.as_path()
            && rewatch_agent_home(
                fs_watch,
                &self.agent_home,
                "agent home",
                &mut self.home_watched,
                &mut self.parent_watched,
            )
        {
            rewatch_dir(
                fs_watch,
                &self.projects,
                &mut self.projects_watched,
                RecursiveMode::Recursive,
            );
            rewatch_dir(
                fs_watch,
                &self.tasks,
                &mut self.tasks_watched,
                RecursiveMode::Recursive,
            );
            rewatch_sessions(
                fs_watch,
                &self.sessions,
                &mut self.sessions_watched,
                state,
                sink,
            );
        }
        // ★ `projects/` 换 inode 时也要重挂（同族第三个，见 `rewatch_dir` 头注）。
        if p == self.projects.as_path() {
            rewatch_dir(
                fs_watch,
                &self.projects,
                &mut self.projects_watched,
                RecursiveMode::Recursive,
            );
        }
        // `tasks/` 刚出现 / 换了 inode ⇒ 重挂（同族第四个）。
        if p == self.tasks.as_path() {
            rewatch_dir(
                fs_watch,
                &self.tasks,
                &mut self.tasks_watched,
                RecursiveMode::Recursive,
            );
        }
        // ★★ **`sessions/` 换了 inode 或刚出现 ⇒ 重挂 + 重扫。**
        if p == self.sessions.as_path() {
            rewatch_sessions(
                fs_watch,
                &self.sessions,
                &mut self.sessions_watched,
                state,
                sink,
            );
        }
    }
}

/// ★★ **tmux socket 目录的推算规则**（零 server 时唯一的耳朵）。
///
/// # 病（`#60` 的根因）
///
/// `P5` 删掉 8s ticker 之后 backend **零定时器**，之后每一拍都靠事件。而两条唤醒路
/// **都以「已经见过 server」为前提**：tmux hook 是**观测到 server 那一刻**才装的；
/// socket 目录的 inotify 路径是从 `probe.socket_path` 里拿的 —— 没 server 就没有路径。
///
/// ⇒ **backend 起得比 tmux server 早 = 永远不再探**。08-13 全链实测：`tmux_sessions` 帧
/// 只有一帧且内容是 `zero_sessions`，`已给 tmux server … 挂 pidfd 看守` 与 `tmux hook 已装`
/// 一行都没有；后来建的会话它一无所知 ⇒ `@ccm_sid` 到不了 monitor ⇒ 死亡一律判归档，
/// **灰灯永不出现**（`#60` 现象 1）。
///
/// # 规则按 tmux 自己的来
///
/// tmux 的 socket 落在 `${TMUX_TMPDIR:-/tmp}/tmux-<uid>/`。**不硬编码 `/tmp`** ——
/// 那会在设了 `TMUX_TMPDIR` 的机器上监视错目录，而且失败是静默的。
/// ⚠ 这里只**读**（挂 inotify），不发任何 tmux 命令 ⇒ 与 `C7i` 无关
/// （那条红线管的是我们自己发 tmux 命令时必须带 socket 选择器）。
/// 把 watch 挂到 socket 目录**本身**（目录在才挂，幂等）。见调用点的两段头注。
fn watch_sock_dir_if_present(
    fs_watch: &mut impl notify::Watcher,
    sock_dir: &Path,
    watched: &mut bool,
) {
    // ★★ **目录没了要把记账翻回去**〔08-13 实测补〕：socket 目录**整个被删掉再重建**
    //    之后是**另一个 inode**，而我们的 watch 还挂在已删的那个上 ——
    //    与 `sessions/` 那个 inode bug **同型，只是高一层**。
    //    实测：删掉目录、再起一个新 tmux server ⇒ backend **一帧都收不到**（`sid-two` 命中 0）。
    //    ⇒ `*watched` 必须跟着盘上的事实走，否则下面那个 `if *watched` 会永远短路。
    if !sock_dir.is_dir() {
        if *watched {
            tracing::info!(
                "tmux socket 目录消失了 {} —— 解除记账，等它回来再挂",
                sock_dir.display()
            );
            fs_watch.unwatch(sock_dir).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
            *watched = false;
        }
        return;
    }
    // 目录在。**无条件先 unwatch 再 watch**（分辨不出「同 inode 的普通事件」与「换了 inode」，
    // 而重挂同一个 inode 无害、漏挂新 inode 致命）——与 `rewatch_sessions` 同一条纪律。
    fs_watch.unwatch(sock_dir).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
    match fs_watch.watch(sock_dir, RecursiveMode::NonRecursive) {
        Ok(()) => {
            let first = !*watched;
            *watched = true;
            let _ = first;
            tracing::info!(
                "已监视 tmux socket 目录 {}（零 server 时的唯一耳朵）",
                sock_dir.display()
            );
        }
        Err(e) => tracing::warn!("监视 {} 失败: {e}", sock_dir.display()),
    }
}

/// Spawn the watcher reader on a dedicated blocking thread and return the
/// receiving half of the bounded frame channel for the stdout writer to drain.
///
/// `agent_home` is the resolved `~/.claude` (or `$CLAUDE_CONFIG_DIR`). The
/// reader watches `<claude_dir>/projects/` recursively and
/// `<claude_dir>/sessions/`.
/// **P4：戳一下 watcher 的句柄** —— 故意是个**窄类型**而不是把
/// `Sender<WatchEvent>` 整个交出去：外部只拿得到停机与接连接这几样，催重探走 [`poke_all`]
/// （SIGUSR1 处理器认名单，不认句柄），不能伪造 `PidDied` / `TmuxObserved` 这类带载荷的内部事件。
///
/// 这是账本第 1 行那条「只加事件源、不加定时器」的自然延伸：新来源经**同一个** channel。
#[derive(Clone)]
pub struct WatcherPoke(std::sync::mpsc::Sender<WatchEvent>);

impl WatcherPoke {
    /// **P5：显式停机。** 删掉 8s ticker 之后，`sink.is_closed()` 那道复查再没有定期
    /// 醒来的机会 ⇒ 必须由 `stream/entry.rs` 在 writer 结束时主动说一声，reader 线程才会退出
    /// `recv()`。**这件事漏做不会红任何测试**（进程退出时线程随之消亡），
    /// 所以它和删 ticker 是同一步、不许拆开。
    pub fn shutdown(&self) {
        self.0.send(WatchEvent::Shutdown).discard(Why::PeerGone);
    }

    /// 接上一条流连接：回它的出方向通道（这台的帧从这里来；先来一份此刻的样子）与它在这台 watcher 上的那一份（丢了 ＝ 走了）。
    /// 这条连接要的时区（attach 行 / 流模式起参的 `tz`）给按连接现写的那几帧用（任务清单变了那一帧的体）。
    /// `watch` ＝ attach 行带的名单：从那一份此刻的样子起就照它发（没带 ⇒ 全看，等 `stream-watch`）。
    /// `folded` ＝ attach 行要了折好的成品（桌面壳）：会话帧之后紧跟 `session_seats`（[`Sub::book`]）。
    pub fn attach(
        &self,
        tz: &crate::common::time::Tz,
        watch: Option<crate::wire::WatchAsk>,
        folded: bool,
    ) -> (FrameRx, Attachment) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let sub = Sub::new(id, tx, tz.clone());
        let sub = if folded { sub.folded() } else { sub };
        self.0
            .send(WatchEvent::Join(sub, watch))
            .discard(Why::PeerGone); // watcher 已停：这条连接的出方向通道随即读到关闭，按「流结束」收场
        (
            rx,
            Attachment(WatchHandle {
                id,
                tx: self.0.clone(),
            }),
        )
    }
}

/// 一条流连接在这台 watcher 上的那一份：丢了 ⇒ watcher 把它摘掉（它的通道 · 名单 · 欠的丢帧账一起走）。
pub struct Attachment(WatchHandle);

impl Attachment {
    /// 这条连接报「在看哪几个」的口（可以有好几份，丢了不算走）。
    pub fn handle(&self) -> WatchHandle {
        self.0.clone()
    }
}

impl Drop for Attachment {
    fn drop(&mut self) {
        self.0
            .tx
            .send(WatchEvent::Leave(self.0.id))
            .discard(Why::PeerGone); // watcher 已停：连接本来就不在它的名单上了
    }
}

/// 一条流连接报名单的口（[`Attachment::handle`]）。
#[derive(Clone)]
pub struct WatchHandle {
    id: u64,
    tx: std::sync::mpsc::Sender<WatchEvent>,
}

impl WatchHandle {
    /// 这条流此刻在看哪几个会话（整份换）；回刚进名单的那几个从第几行起上流。watcher 已停 ⇒ 回的那一头直接断。
    pub fn watch(
        &self,
        ask: crate::wire::WatchAsk,
    ) -> tokio::sync::oneshot::Receiver<Vec<crate::wire::WatchFrom>> {
        let (done, rx) = tokio::sync::oneshot::channel::<Vec<crate::wire::WatchFrom>>();
        self.tx
            .send(WatchEvent::Watch {
                sub: self.id,
                ask,
                done,
            })
            .discard(Why::PeerGone);
        rx
    }
}

/// 这台那一本运行簿（[`spawn`] 记下的；没起 watcher ⇒ `None`）。只读着用：编辑已发的一句发送那一下数「这句之后派出、还在跑的子 agent」。
pub fn run_book() -> Option<std::sync::Arc<crate::observe::runs::RunBook>> {
    RUN_BOOK.get().cloned()
}

static RUN_BOOK: std::sync::OnceLock<std::sync::Arc<crate::observe::runs::RunBook>> =
    std::sync::OnceLock::new();

/// 这台发出去的会话成品折成的那一本（[`FrameSink`] 扇出那一个出口折，与客户端同一折法 `SessionBook::fold`；没起过发帧口 ⇒ `None`）。
/// 只读着用：`monitor-board-here` 照它答这台那几条会话的序与活不活。
pub fn faces_here() -> Option<std::sync::Arc<std::sync::Mutex<Faces>>> {
    FACES.get().cloned()
}

/// 这台在管的会话数（[`faces_here`] 那一本里 `live` 的条数）：那一本折一帧、这个数变了才推，不现扫。
/// 常驻后端闲多久退照它喂（`stream/entry.rs::serve_listening`，[`spawn`] 之后接）。发帧口在 watcher 线程里造、可能晚于这一下 ⇒
/// 那一本先在这里建（发帧口造的时候接的是同一本），推送不漏开头那几帧。
pub fn sessions_here() -> tokio::sync::watch::Receiver<usize> {
    FACES
        .get_or_init(std::sync::Arc::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .here()
}

static FACES: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<Faces>>> =
    std::sync::OnceLock::new();

/// [`Faces`] 最多记几条会话（条数，不是字节）：收场那一帧就摘，这一格只兜漏摘的底。
const FACES_MAX: usize = 4096;

/// 这台那一本（[`faces_here`]）：只记此刻在场的会话。收场（`session_left`）那一帧就摘，与运行簿收场同一下；
/// 漏摘的超了 [`FACES_MAX`] ⇒ 先挤最久没动静的那几条（收场的在前），`warn!` 说挤了哪条。
#[derive(Default)]
pub struct Faces {
    book: SessionBook,
    /// 每条会话最近一次有动静是第几帧。
    touched: HashMap<String, u64>,
    tick: u64,
    /// 在管的会话数往外推的那一头（[`Faces::here`]）。
    here: tokio::sync::watch::Sender<usize>,
}

impl Faces {
    pub fn book(&self) -> &SessionBook {
        &self.book
    }

    /// 在管的会话数（`live` 的条数）的推送：折一帧、这个数变了才推。
    pub fn here(&self) -> tokio::sync::watch::Receiver<usize> {
        self.here.subscribe()
    }

    /// 扇出去的一帧：折进那一本（[`Faces::fold`]）；在管的会话数变了 ⇒ 推。上层判据照它喂一本自己的（`no_timer_guard`）。
    pub fn take(&mut self, frame: &Frame) {
        self.fold(frame);
        let live = self.book.live.len();
        self.here
            .send_if_modified(|n| std::mem::replace(n, live) != live);
    }

    /// 折进那一本；收场的摘掉；超了 [`FACES_MAX`] 挤最久没动静的。
    fn fold(&mut self, frame: &Frame) {
        if !self.book.fold(frame) {
            return;
        }
        let sid = match frame {
            Frame::SessionRuns(r) => Some(r.sid.as_str()),
            f => row_moved_by(f),
        };
        let Some(sid) = sid.map(str::to_string) else {
            return;
        };
        if matches!(frame, Frame::SessionLeft(_)) {
            self.forget(&sid);
            return;
        }
        if self.book.seat(&sid).is_none() {
            // 没宣告过的那条（重读计数之类）：不记。
            self.forget(&sid);
            return;
        }
        self.tick += 1;
        self.touched.insert(sid, self.tick);
        while self.book.live.len() + self.book.left.len() > FACES_MAX {
            let Some(out) = self.stalest() else {
                break;
            };
            tracing::warn!(sid = %out, cap = FACES_MAX, "faces book over its cap: dropping the stalest session");
            self.forget(&out);
        }
    }

    /// 最久没动静的那一条：收场的在前，再到在场的。
    fn stalest(&self) -> Option<String> {
        let stalest = |m: &mut dyn Iterator<Item = &String>| {
            m.min_by_key(|s| self.touched.get(*s).copied().unwrap_or(0))
                .cloned()
        };
        stalest(&mut self.book.left.keys()).or_else(|| stalest(&mut self.book.live.keys()))
    }

    fn forget(&mut self, sid: &str) {
        self.book.forget(sid);
        self.book.successors.remove(sid);
        self.book.rereads.remove(sid);
        self.touched.remove(sid);
    }
}

/// 起这台的 watcher（**一个进程一份**：本机远端、stdio 与常驻都只起这一份；各条流连接经 [`WatcherPoke::attach`] 接上来）。
/// 回戳它的句柄 ＋ 这台的运行簿（整台一本：watcher 写、各连接的流归位读）。
/// `own`：写自家状态的句柄（启动时造的那一份）—— 认起会话便条、记 `sid → 号` 经它写。
pub fn spawn(
    homes: Vec<crate::agents::AgentHome>,
    own: crate::platform::fs::Own,
    reactions: Reactions,
) -> (WatcherPoke, std::sync::Arc<crate::observe::runs::RunBook>) {
    crate::observe::record_hook::install(record_seen);
    // 托管名单与打标那一臂的家（`hosts/` 在这个数据目录底下）：看守起来这一下装上。
    crate::host::managed::install(&own);
    let book = std::sync::Arc::new(crate::observe::runs::RunBook::default());
    // 进程里第一份 watcher 的那一本记下来，给只读着用的那几处（[`run_book`]）。
    RUN_BOOK.get_or_init(|| book.clone());
    // P4：事件 channel 从 `watch_loop` 内部**上提到这里**造 —— 因为 poke 句柄必须在线程
    // 起来之前就能交给 `stream/entry.rs`。**仍然只有这一条 channel**（账本第 1 行不许再开第二条）：
    // 交出去的是同一个 sender 的 clone，`watch_loop` 收的是同一条的 receiver。
    let (events_tx, events_rx) = std::sync::mpsc::channel::<WatchEvent>();
    let poke = WatcherPoke(events_tx.clone());
    // 登记在起线程之前：刚 spawn 完的那一刻来的 SIGUSR1 / `resync` 也够得着它。
    let me = live_enter(events_tx.clone());
    hear_asks(events_tx.clone());
    let b = book.clone();
    std::thread::Builder::new()
        .name("jsonl-watcher".into())
        .spawn(move || {
            watch_loop(homes, b, events_tx, events_rx, own, reactions);
            live_leave(me);
        })
        .expect("spawn jsonl-watcher thread");
    (poke, book)
}

/// 此刻在跑的 watcher（一个进程一份，见 [`spawn`]；判据在同一进程里会起好几份）—— **唯一的名单**：
/// SIGUSR1（[`poke_all`]）与 `resync` 都按它找人。`spawn` 登记、`watch_loop` 返回即摘
/// ⇒ 不会去 poke 一个已经退掉的 watcher（那不报错，它只是再也不响应 tmux hook）。
static LIVE: std::sync::Mutex<Vec<(u64, std::sync::mpsc::Sender<WatchEvent>)>> =
    std::sync::Mutex::new(Vec::new());

fn live_enter(tx: std::sync::mpsc::Sender<WatchEvent>) -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((id, tx));
    id
}

fn live_leave(id: u64) {
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(k, _)| *k != id);
}

/// 别台此刻的整本从哪取（`stream/entry.rs` 起常驻时装上 `control::feeds::whole_now`：观测面不引控制面）。
static RELAYED_WHOLE: std::sync::OnceLock<fn(&str) -> Option<cmd_wire::frame::SessionSeats>> =
    std::sync::OnceLock::new();

/// 装「别台此刻的整本」那个口：一条连接挤丢过那台一格、补 `gap` 时紧跟那台整本（[`Sub::push`]），不用等重连。只装一次。
pub fn relayed_wholes(f: fn(&str) -> Option<cmd_wire::frame::SessionSeats>) {
    if RELAYED_WHOLE.set(f).is_err() {
        tracing::warn!("[watcher] relayed_wholes 被调了第二次：照第一次那一份");
    }
}

/// 别台那条常驻流上的一件事（`control/feeds.rs` 那几条 feed 交的 `relayed` 帧）：交每一份在跑的 watcher，投给连着它的每条流连接
/// （同出方向那条大通道：字节封顶，挤丢了那台欠一格，[`Sub::push`]）。没有在跑的 watcher ＝ 没人连着，不交。
pub fn relay(frame: Frame) {
    for (_, w) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        w.send(WatchEvent::Relay(frame.clone()))
            .discard(Why::PeerGone); // 别台那条流上的一件投给名单上的每一份 watcher：那一份正在退出 ⇒ 它的连接也没了，没人要这一件
    }
}

/// **P4：SIGUSR1 = 「tmux 那边有事，赶紧重探一次」** —— 名单上每一份 watcher 都戳一下。
/// 只在 unix 上有：调它的只有 `stream/entry.rs` 的 SIGUSR1 处理器。
#[cfg(unix)]
pub fn poke_all() {
    for (_, w) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        w.send(WatchEvent::Poke).discard(Why::PeerGone);
    }
}

/// 这台刚问过一条会话的记录在不在（`history-record` · `session-open` 恢复那一问答完）：交每一份在跑的 watcher 的会话账本。
pub(crate) fn record_seen(sid: &str, present: bool) {
    for (_, w) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        w.send(WatchEvent::RecordSeen {
            sid: sid.to_string(),
            present,
        })
        .discard(Why::PeerGone);
    }
}

/// 等一条起好的会话报到：交每一份在跑的 watcher 的报到那一本（头一个见到的交 `tell`）；一份都没在跑 ⇒ `tell` 随之丢掉、等的那一头当场断。
pub(crate) fn expect_arrival(
    by: &cmd_wire::sessions::session::ArriveBy,
    since: u64,
    tell: &crate::observe::arrivals::Tell,
) {
    for (_, w) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        w.send(WatchEvent::Arrive {
            by: by.clone(),
            since,
            tell: tell.clone(),
        })
        .discard(Why::PeerGone);
    }
}

/// **手动对齐**：每一份在跑的 watcher 都做一次与起步同一套的对齐，等它们都做完。
/// 回（差异，几份 watcher 答了）。增删取各份最大（每份看的是同一台机器），标签写入相加（只有第一份真写），补读行数相加（各份交的是各自的帧）。
/// 中途退掉的那份丢了 `done` ⇒ 这里不会挂住。
pub fn resync(only: Option<&str>) -> (Reconciled, usize) {
    let (tx, rx) = std::sync::mpsc::channel::<Reconciled>();
    let live: Vec<_> = LIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(_, w)| w.clone())
        .collect();
    for w in &live {
        w.send(WatchEvent::Resync {
            only: only.map(str::to_string),
            done: tx.clone(),
        })
        .discard(Why::PeerGone);
    }
    drop(tx);
    let mut n = 0;
    let sum = rx.iter().fold(Reconciled::default(), |acc, r| {
        n += 1;
        Reconciled {
            added: acc.added.max(r.added),
            removed: acc.removed.max(r.removed),
            retagged: acc.retagged + r.retagged,
            caught_up: acc.caught_up + r.caught_up,
        }
    });
    (sum, n)
}

/// 挂全部耳朵：`agent_home` / `projects/` / `sessions/`（[`HomeEars::arm`]）· tmux socket 目录 · 账号目录。
/// 起步一次；「重新对齐」再调同一个（各挂法都先摘再挂，重挂无害、漏挂新 inode 致命）。
fn arm_ears(
    fs_watch: &mut impl notify::Watcher,
    ears: &mut [HomeEars],
    sock_dir: &Path,
    sock_dir_watched: &mut bool,
    accounts_ear: Option<&mut AccountsEar>,
) {
    for ears in ears.iter_mut() {
        ears.arm(fs_watch);
    }
    // ★★ **零 server 时也要有耳朵** —— 监视 tmux socket 目录本身。
    // 目录不在（本机从没起过 tmux）⇒ 退一层监视它的父，等目录被创建出来。
    // 两种情况都只当「该重新探一次」的触发器，绝不拿文件存在性判活（沿用 P3 的既定纪律）。
    if let Some(parent) = sock_dir.parent() {
        if parent.is_dir() {
            if let Err(e) = fs_watch.watch(parent, RecursiveMode::NonRecursive) {
                tracing::warn!("监视 {} 失败: {e}", parent.display());
            }
        }
    }
    watch_sock_dir_if_present(fs_watch, sock_dir, sock_dir_watched);
    // **账号清单变了 ⇒ 一帧 `changed {accounts}`**。监视 manifest 所在目录
    // （NonRecursive；写 manifest 常是「写临时文件再 rename」，盯文件本身会在 rename 之后失聪）。
    // 目录起步不在 / 被删重建 ⇒ 由 `AccountsEar` 挂上一层等它、出现时重挂（原先这里失聪）。
    if let Some(ear) = accounts_ear {
        ear.arm(fs_watch);
    }
}

/// The reader half: initial walkdir scan, then the live fs_watch loop.
///
/// Runs on its own OS thread. `tx` is the bounded sender; it is wrapped in a
/// [`FrameSink`] whose [`FrameSink::send`] never blocks the notify callback and
/// turns dropped frames into an [`Frame::Overflow`] signal (#32).
fn watch_loop(
    homes: Vec<crate::agents::AgentHome>,
    book: std::sync::Arc<crate::observe::runs::RunBook>,
    events_tx: std::sync::mpsc::Sender<WatchEvent>,
    events_rx: std::sync::mpsc::Receiver<WatchEvent>,
    own: crate::platform::fs::Own,
    reactions: Reactions,
) {
    // 住记录树、有本机布局的每一家各盯它家下那棵树与 pidfile 目录（`RecordFace.tree` · `LocalFace`）；一家都没有 ⇒ 不盯。
    let trees: Vec<(crate::agents::AgentHome, PathBuf, PathBuf)> = homes
        .iter()
        .filter_map(|h| Some((h.clone(), h.records_root()?, h.pidfile_dir()?)))
        .collect();
    if trees.is_empty() {
        tracing::error!("no agent here keeps a record tree with a local layout; nothing to watch");
        return;
    }
    let sessions: Vec<PathBuf> = trees.iter().map(|(_, _, s)| s.clone()).collect();
    // 账号库与它的 manifest（「账号清单变了」一帧）；家说不出 ⇒ 都不盯。
    let accts_dir = accts_dir_here(crate::platform::paths::home_dir().as_deref());
    let accounts_manifest = accts_dir
        .as_ref()
        .map(|d| d.join(relay_route_core::ACCOUNTS_MANIFEST_NAME));

    let mut state = ReaderState::of_homes(&homes);
    state.asked = crate::history::needs_changed::asked_sids();
    // 根表上各家各号的记录根（日期根 · 归档根）：起步跟上一次，清单动了再对齐（见下面 `manifest_touched` 那一处）。
    state.follow_accounts(crate::agents::REGISTRY, &crate::agents::homes_among);
    // 根表上挂的那几根（各家各号）：行由 fs_watch 那道耳朵读（与记录树同一条路，递归挂）；
    // 谁在写由 `writers` 那道耳朵报（只「开着即活」的那几个根挂它）。
    let writer_roots: Vec<PathBuf> = state
        .roots
        .iter()
        .filter(|r| r.by_writer || r.account)
        .map(|r| r.root.clone())
        .collect();
    let ear_roots: Vec<PathBuf> = state
        .roots
        .iter()
        .filter(|r| r.by_writer)
        .map(|r| r.root.clone())
        .collect();
    state.scans = Some(crate::observe::record_scan::global());
    state.tag = reactions.tag;
    state.account_of = reactions.account_of;
    state.launch = Some((reactions, own));
    // 这台的会话注解（改过的名）：起步读一次，那份文件动了再读（耳朵见下面 `notes_ear`）。读不了 ⇒ 当没有改过名。
    let notes_path = crate::history::history_annotations::path();
    let (table, groups_here) = annotations_table();
    state.annotations = table;
    state.groups_book = groups_here;
    state.groups_mark = Some(state.publish_groups());
    // 运行簿：整台一本，与各连接的流归位共用（流按它定归哪个运行）。
    state.set_book(book);
    // 预读交线程池（各会话并行、上限按 CPU 数；同一会话内部照顺序读）：做完经事件通道交回本线程装回（[`primed`]）。
    state.pool = Some(PrimePool::start(events_tx.clone()));
    // All frames go out through a FrameSink: 整台一份会话账本 ＋ 每条连接一份有界通道（各自记丢帧、各自的名单）。
    // 连接经 `Join` / `Leave` 进出；没有连接时帧照算、发不出去（会话账本 · 打标照常）。Never blocks this reader.
    let mut sink = FrameSink::hub();

    // P2：**唯一**的事件 channel（账本第 1 行最终形态）。notify / pidfd / tmux 全走它。
    //
    // **刻意建在 Phase 1 之前**：`process_session_added` 会顺手挂 pidfd 看守，而 Phase 1 的
    // 初始扫描就在调它。若把 channel 建在 Phase 2（本功能初版就是这么写的、被 clippy 的
    // 「field `start` is never read」间接暴露），**backend 启动时就活着的会话会一个看守都没有**
    // ——而原先那条 2s 判活轮询是覆盖它们的 ⇒ 那是回归。Phase 1 期间发出的 `PidDied` 只是
    // 在 channel 里排队，主循环起来后照常消费。
    // P4：channel 已由 `spawn` 造好传进来（poke 句柄要在线程起来前就交出去）。
    // **顺序仍然关键**（P2 那个静默回归的教训）：`state.events_tx` 必须在 Phase 1 之前设好，
    // 否则后端启动时就活着的会话一个 pidfd 看守都拿不到。
    state.events_tx = Some(events_tx.clone());

    // --- 先挂耳朵（Phase 2 的那几道），再做 Phase 1 的初扫 ---
    // 🔴 顺序是承重的（10-07 修）：原先先扫 `sessions/`、再建 fs_watch 挂耳朵 ⇒ 扫完到挂上之间落下的
    //   pidfile 两头都看不见，那条会话一直不报（之后的记录文件也被「只认活会话」筛掉），死了也不报。
    //   后端起来那一刻正在起的 claude 就落在这个窗里（e2e `resume-frames` 间歇红的根因）。
    //   ⇒ 先挂：挂上之后落下的由事件接（扫的过程中来的事件在 channel 里排队，初扫完再消费；
    //   `process_session_added` 幂等，`process_session_removed` 只摘在跟的 ⇒ 排队的那几件重复 / 落空都不出帧）；
    //   挂上之前落下的由初扫接。`sessions_replayed` 仍排在初扫的全部 `session_added` 之后。
    //
    // Phase 1 mirrors the LOCAL watcher's `active_filter` (`session_map.is_session_active`):
    // only stream sessions whose PID is alive (sessions/<PID>.json + /proc/<pid>).
    // We scan sessions/ FIRST to build the active set; process_session_added marks
    // the sid active and rescans its jsonl so an already-running session snapshots
    // on startup. We deliberately do NOT walk projects/ unconditionally — pulling
    // every historical jsonl as a Tab is the bug this fixes; browsing history is
    // the Ctrl+H history browser's job (Phase 1 for remote).
    let sock_dir = tmux_socket_dir();
    // 托管终端那一层：事实一改重对打标（那一跳与 pidfile 谁先落盘都对得上）。挂在初扫之前：挂上之后改的由事件接，之前的初扫照盘上读。
    let mut hosts_ear = state
        .launch
        .as_ref()
        .and_then(|(_, own)| HostsEar::new(own));
    // 屏那一层：家来去 · 事实 · 持有拿放 ⇒ 推 `changed {screens}`。
    let mut screens_ear = state
        .launch
        .as_ref()
        .and_then(|(_, own)| ScreensEar::new(own));
    let armed = arm_then_scan(&sessions, &mut state, &mut sink, || {
        let (mut fs_watch, fs_pending) = match fs_ears(events_tx.clone()) {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("file watcher init failed: {e}");
                return None;
            }
        };
        // 三道耳朵（`agent_home` 不在 ⇒ 先挂它的上一层）＋ tmux socket 目录 ＋ 账号目录：起步与 `resync` 都经 [`arm_ears`]。
        let mut ears: Vec<HomeEars> = trees
            .iter()
            .map(|(h, projects, sessions)| HomeEars::new(h, projects, sessions))
            .collect();
        // `sock_dir_watched` = 目录**本身**挂上了没有（没挂上时 `arm_ears` 退一层监视它的父）。
        let mut sock_dir_watched = false;
        let mut accounts_ear = accts_dir.as_deref().map(AccountsEar::new);
        let mut profiles_ear = profiles_file_here(crate::platform::paths::home_dir().as_deref())
            .and_then(ProfilesEar::new);
        if let Some(ear) = profiles_ear.as_mut() {
            ear.arm(&mut fs_watch);
        }
        // 会话注解那份文件（改过的名）：与配置文件同一种耳朵（盯它所在的目录）。
        let mut notes_ear = notes_path.clone().and_then(ProfilesEar::new);
        if let Some(ear) = notes_ear.as_mut() {
            ear.arm(&mut fs_watch);
        }
        // 隐藏要的另两份（这台偏好 · 会话血缘）：动了 ⇒ 活会话重判隐藏（同一种耳朵）。
        let mut hide_ears: Vec<ProfilesEar> = crate::history::session_hidden::rule_files()
            .into_iter()
            .filter_map(ProfilesEar::new)
            .collect();
        for ear in &mut hide_ears {
            ear.arm(&mut fs_watch);
        }
        // 会话输入队那一层：动了 ⇒ 叫一声投递那一侧。
        let mut queue_ear = QueueEar::new();
        if let Some(ear) = queue_ear.as_mut() {
            ear.arm(&mut fs_watch);
        }
        if let Some(ear) = hosts_ear.as_mut() {
            ear.arm(&mut fs_watch);
        }
        if let Some(ear) = screens_ear.as_mut() {
            ear.arm(&mut fs_watch);
        }
        // 根表上挂的那几根：挂上 fs_watch（读行；根还不在 ⇒ 等写者那道耳朵报它出现时再挂）；「开着即活」那几家的另挂写者那道耳朵。
        let mut writer_watch: Vec<(PathBuf, bool)> =
            writer_roots.iter().map(|r| (r.clone(), false)).collect();
        for (root, watched) in &mut writer_watch {
            rewatch_dir(&mut fs_watch, root, watched, RecursiveMode::Recursive);
        }
        let writer_ears: Vec<(PathBuf, crate::platform::writers::OpenEar)> = ear_roots
            .iter()
            .filter_map(|r| {
                let tx = events_tx.clone();
                crate::platform::writers::watch_opens(r, move |b| {
                    tx.send(WatchEvent::Writers(b)).is_ok()
                })
                .map(|ear| (r.clone(), ear))
            })
            .collect();
        arm_ears(
            &mut fs_watch,
            &mut ears,
            &sock_dir,
            &mut sock_dir_watched,
            accounts_ear.as_mut(),
        );
        Some((
            (fs_watch, fs_pending),
            ears,
            sock_dir_watched,
            accounts_ear,
            (
                profiles_ear,
                notes_ear,
                hide_ears,
                queue_ear,
                hosts_ear,
                screens_ear,
            ),
            (writer_watch, writer_ears),
        ))
    });
    // --- Phase 2: live watch. ---
    let Some((
        (mut fs_watch, fs_pending),
        mut ears,
        mut sock_dir_watched,
        mut accounts_ear,
        (
            mut profiles_ear,
            mut notes_ear,
            mut hide_ears,
            mut queue_ear,
            mut hosts_ear,
            mut screens_ear,
        ),
        (mut writer_watch, mut writer_ears),
    )) = armed
    else {
        return;
    };
    // B2 审计（`run_tmux_ls` 无超时 → 阻塞会冻结整个 reader）：`tmux ls` 一律跑在**一次性后台
    // 线程**里，主循环只收结果。gate 在「无在途探测」上 → 最多同时一个探测线程；即便远端 tmux
    // 卡死（D-state/socket 卡住/NFS home），也只泄漏这一个后台线程，reader 永不冻结。
    let mut tmux_inflight = ProbeGate::default();
    // S0：本批 notify 事件里是否发生过「pidfile 绑的 sid 变了」。见下方使用处。
    let mut sid_drifted = false;
    // P5：上一份 `tmux ls` 的会话名集合。`None` = 还没成功观测过（第一次不报死亡）。
    // 纯 reader 线程内部状态，不进 `ReaderState`（那是 per-file 记账，语义不同）。
    let mut last_names: Option<std::collections::BTreeSet<String>> = None;
    // P3：对 tmux server 的认知 + 已挂过的 socket 目录 watch（只加一次）。
    let mut server = ServerState::Unknown;
    let mut watched_socket: Option<PathBuf> = None;
    initial_tmux_probe(&events_tx);

    // 本循环没有节拍。期限两个，取早的那个（`runs::next_event`）：会话账本里最早那个「久未动静」的时刻 ·
    // 主运行心跳的到点时刻（`beat_due`）；到点回循环头判一次、重算期限；两个都没有 ⇒ 无超时等。
    // 事件源：notify（经 FsSink）· pidfd 看守线程 · 一次性 tmux 探测线程 · 外部戳。
    // 加事件源只往 `WatchEvent` 加变体 ＋ 加发送方，不另挂独立定时器。
    // 所有发送端都掉了就结束。
    loop {
        // 每一拍（事件之后 · 到点）都按此刻把全部会话的「久未动静」判一遍，表变了的才发帧。
        let now = crate::common::time::now();
        for f in state.book.due_frames(now) {
            sink.send(f);
        }
        // 主运行的心跳同一个期限（#43）：说在跑、久未动静 ⇒ 状态不明。
        judge_beats(&mut state, &mut sink, now);
        // 进程状态文件 · 冻住那几样变过 ⇒ 整份重造活会话表、发布（冷路都读它）。
        publish_and_resay(&mut state, &mut sink);
        let due = [state.book.next_due(), state.beat_due(now)]
            .into_iter()
            .flatten()
            .min();
        let event =
            match crate::observe::runs::next_event(&events_rx, due, crate::common::time::now()) {
                Ok(Some(e)) => e,
                Ok(None) => continue,
                Err(_) => break,
            };
        match event {
            WatchEvent::Notify => {
                // 名单整份取走、照此刻的盘读到尾；读的时候再来的另叫醒（[`FsPending`]）。
                let events = fs_pending.take();
                // 账号目录自己出现 / 消失 ⇒ 先重挂；它也算「清单可能变了」。
                let mut dir_moved = false;
                if let Some(ear) = accounts_ear.as_mut() {
                    for ev in &events {
                        dir_moved |= ear.on_path(&mut fs_watch, ev);
                    }
                }
                // 一批里 manifest 动了几次都只报一帧（批内合并；下一批再动再报）。
                if manifest_touched(
                    events.iter().map(PathBuf::as_path),
                    accounts_manifest.as_deref(),
                ) || dir_moved
                {
                    sink.send(Frame::changed(Changed::Accounts {}));
                    // 账号清单动了 ⇒ 需登录的那几个号可能变了。
                    crate::history::needs_changed::ring();
                    // 号表变了 ⇒ 各号的记录根照新根表补挂 · 摘掉。
                    realign_accounts(
                        &mut state,
                        &mut sink,
                        &mut fs_watch,
                        (&mut writer_watch, &mut writer_ears),
                        &events_tx,
                    );
                }
                // 哪个号记「MCP 要登录」的那份文件翻了（那一家连它碰到要登录 · 登完自己删掉那一条）⇒ 需手动清单可能变了。
                if needs_login_touched(
                    events.iter().map(PathBuf::as_path),
                    accts_dir.as_deref(),
                    &homes,
                    &crate::agents::mcp_needs_login_files(),
                ) {
                    crate::history::needs_changed::ring();
                }
                // 配置文件动了 ⇒ 一帧 `changed {profiles}`（批内合并）。
                if let Some(ear) = profiles_ear.as_mut() {
                    if ear.touched(&mut fs_watch, events.iter().map(PathBuf::as_path)) {
                        sink.send(Frame::changed(Changed::Profiles {}));
                    }
                }
                // 注解动了 ⇒ 重读，改了名的活会话各一帧 `session_status`、隐不隐藏变了的各一帧 `changed {session_hidden}`。
                if let Some(ear) = notes_ear.as_mut() {
                    if ear.touched(&mut fs_watch, events.iter().map(PathBuf::as_path)) {
                        state.reload_annotations(annotations_table(), &mut sink);
                    }
                }
                // 这台偏好 · 会话血缘动了 ⇒ 活会话重判隐藏（批内合并）。
                let mut rules_moved = false;
                for ear in &mut hide_ears {
                    rules_moved |= ear.touched(&mut fs_watch, events.iter().map(PathBuf::as_path));
                }
                if rules_moved {
                    state.rejudge_hidden(&mut sink);
                }
                // 会话输入队动了 ⇒ 叫一声投递那一侧（批内合并成一声），动过的每条会话一帧 `changed {session_queue, key: sid}` 带整份名单。
                if let Some(ear) = queue_ear.as_mut() {
                    let own = state.launch.as_ref().map(|(_, own)| own.clone());
                    if let Some(sids) = ear.touched(
                        &mut fs_watch,
                        events.iter().map(PathBuf::as_path),
                        own.as_ref(),
                    ) {
                        crate::history::session_queue::moved();
                        let now = crate::common::time::now_ms() as i64;
                        for sid in sids {
                            sink.send(Frame::changed(match own.as_ref() {
                                Some(own) => queue_changed(own, &sid, now),
                                None => Changed::SessionQueue {
                                    key: sid,
                                    body: None,
                                },
                            }));
                        }
                    }
                }
                // 哪个托管终端的事实改了（里面那个 ccm 交来的那一跳落了盘）⇒ 在跟的会话当场重对一次打标（批内合并）。
                if let Some(ear) = hosts_ear.as_mut() {
                    hosts_moved(ear, &mut fs_watch, &events, &mut state, &mut sink);
                }
                // 这台的屏名单可能变了 ⇒ 一帧 `changed {screens}`（批内合并；客户端重问 `screen-list`）。
                if let Some(ear) = screens_ear.as_mut() {
                    if ear.touched(&mut fs_watch, events.iter().map(PathBuf::as_path)) {
                        sink.send(Frame::changed(Changed::Screens {}));
                    }
                }
                // 任务目录里的动静 ⇒ 每个动过的会话一帧 `changed {tasks, key: sid}`（批内合并）。
                let touched: std::collections::BTreeSet<String> = ears
                    .iter()
                    .flat_map(|e| tasks_touched(events.iter().map(PathBuf::as_path), &e.tasks))
                    .collect();
                for sid in touched {
                    // 体按各连接看的那一台的时区现写。
                    sink.send_each(|tz| {
                        let c = crate::wire::topic_hook::body(Topic::Tasks, Some(&sid), tz);
                        Frame::changed(c.unwrap_or_else(|| Changed::Tasks {
                            key: sid.clone(),
                            body: None,
                        }))
                    });
                }
                // 记录文件的表先跟上这一批（同一批里 pidfile 先到、记录文件后到时，宣告也查得到它）。
                for ev in &events {
                    note_jsonl(&mut state, ev);
                }
                // 子运行记录动过的会话（批内合并：一批里同一个会话的运行表只发一帧）。
                let mut runs_touched = std::collections::BTreeSet::new();
                for ev in events {
                    let p = ev.as_path();
                    // ★★ **`sessions/` 换了 inode 或刚出现 ⇒ 重挂 + 重扫**；`projects/` 同族；
                    // `agent_home` 自己刚出现 ⇒ 挂上它、再挂它下面那两个。
                    // 触发面刻意宽：这三个路径上任何动静都来这儿判一次（判的是盘上此刻的样子）。
                    for ears in &mut ears {
                        ears.on_path(&mut fs_watch, p, &mut state, &mut sink);
                    }
                    // P3：**tmux socket 复活**——我们监视的正是它所在目录，socket 被
                    // unlink+create 时（P0 实测 inode 会变）这里就会命中。
                    // 只当"该重新探一次"的触发器：立刻起一次探测（若无在途），
                    // 由探测结果去重挂 pidfd / 重同步。**绝不拿文件存在性判活。**
                    // ★ 第十六拍：**已知 socket 文件**或 **socket 目录里的任何动静**都触发重探。
                    //   后者覆盖「零 server 起步、server 后来才出现」那一族 —— 那时我们还
                    //   不知道 socket 叫什么，只知道它会出现在这个目录里。
                    let in_sock_dir =
                        p.parent() == Some(sock_dir.as_path()) || p == sock_dir.as_path();
                    // ★ **目录后来才出现**（本机第一次起 tmux）⇒ 从「监视父」升级成「监视目录」。
                    //   不升级的话：目录创建那一下能探到一次，但**那一瞬 server 往往还没就绪**，
                    //   而随后 socket 文件落在一个**没被监视的目录**里 ⇒ 再无事件、永远漏掉。
                    //   （e2e 第 3 格 `TMUX_TMPDIR` 实测就是这么红的。）
                    // ⚠ 去掉 `&& !sock_dir_watched`：目录**被删掉再重建**时
                    //   `sock_dir_watched` 仍是 true ⇒ 那个条件会把重挂整个短路掉，
                    //   于是新 inode 永远没人听（实测：新起的 server 一帧都收不到）。
                    if p == sock_dir.as_path() || p.parent() == Some(sock_dir.as_path()) {
                        watch_sock_dir_if_present(&mut fs_watch, &sock_dir, &mut sock_dir_watched);
                    }
                    if watched_socket.as_deref() == Some(p) || in_sock_dir {
                        start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
                        continue;
                    }
                    if let Some((sid, changed)) = record_moved(p, &mut state, &mut sink) {
                        if changed {
                            runs_touched.insert(sid);
                        }
                    } else if state.root_of(p).is_none() && is_session_json(p) {
                        // notify coalesces to "something happened to this path";
                        // decide add vs remove by current existence on disk.
                        //
                        // ★ S0：顺带记「这个 pidfile 绑的 sid 有没有真的变」。变了就该重探
                        // tmux —— 因为 `tmux ls` 快照里的 `@ccm_sid` 此刻已经过期。
                        // **只认 sid 变化，不认「有 .json 事件」**：CC 状态转换时会重写
                        // pidfile（红绿灯就靠它），拿那个当触发器等于把探测变成变相轮询。
                        let key = path_key(p);
                        let sid_before = state.sessions.get(&key).map(|e| e.sid.clone());
                        if p.exists() {
                            process_session_added(p, &mut state, &mut sink);
                        } else {
                            process_session_removed(p, &mut state, &mut sink);
                        }
                        if state.sessions.get(&key).map(|e| e.sid.clone()) != sid_before {
                            sid_drifted = true;
                        }
                    }
                }
                for sid in runs_touched {
                    sink.send(state.runs_frame(&sid));
                }
                // ★ S0：一批事件处理完再决定探不探（批内多次漂移只探一次；`tmux_inflight`
                // 再兜一层去重）。**注意这只让快照更新鲜，不是本 bug 的修复** ——
                // 真正的修复是离开那一帧带 `by`（被顶替）（让 monitor 不必依赖这份快照）。
                //
                // `@ccm_sid` 由后端自己写（`process_session_added` 里经 `Reactions::tag` 交控制面打），
                //   而 `tag()` 是**同步**跑完的、在重探线程 spawn 之前 ⇒ 这次探测
                //     **必然**抓到**新** tag，不是「很可能仍是旧的」。
                // ⚠ 留这条订正是因为那句话不是无害的陈账：`tests/e2e/graylight-backend-frames.sh`
                // 就是照着它写的（「本 fixture 没有那个 poller ⇒ 标签恒为最初 sid」），
                // 于是那套夹具从 08-14 起一格红一格恒真，而云端从 08-05 起没跑到过这一步
                // ⇒ 09-09 才被逮到。**一句过期的注释，教出了一套错的判据。**
                if sid_drifted {
                    // 在途那一份是漂移之前起的 ⇒ `start_tmux_probe` 记下、回来后补探一次。
                    start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
                    sid_drifted = false;
                }
            }
            WatchEvent::NotifyFailed(e) => tracing::warn!("file watcher failed: {e:?}"),
            // 「开着即活」那几家：根刚出现 ⇒ 挂上读行那道耳朵；这一批候选扫一趟进程表对上账。
            WatchEvent::Writers(batch) => {
                for (root, watched) in writer_watch.iter_mut().filter(|(_, w)| !*w) {
                    rewatch_dir(&mut fs_watch, root, watched, RecursiveMode::Recursive);
                }
                on_writers(batch, &mut state, &mut sink);
            }
            // P2：pidfd 醒了 = 该 pidfile 当时追踪的**那个进程实例**已退出。取代原先
            // 每 2s 遍历 `state.sessions` 调 `session_alive` 的判活扫描。
            // **pid 比对挡陈旧唤醒**（同路径已换 pid / 已被移除）⇒ 幂等。
            // 引用计数语义：经 `retire_sid_if_unreferenced`，
            // 同 sid 多 pidfile（resume 时原进程未死）任一 PID 死亡不误杀整个 sid。
            WatchEvent::PidDied { key, pid } => {
                // ★ 同上：醒没醒、醒了之后那道 `sessions` 对账过没过，都要看得见。
                //   两者分开报 —— 「没醒」与「醒了但被对账挡掉」是两个完全不同的诊断。
                tracing::info!(
                    "PidDied 醒了: pid={pid} key={} 账上是 {:?}",
                    key.display(),
                    state.sessions.get(&key).map(|e| e.pid)
                );
                state.table_dirty = true;
                if state.sessions.get(&key).map(|e| e.pid) == Some(pid) {
                    if let Some(e) = state.sessions.remove(&key) {
                        // pidfd 醒了 = 那个进程实例真的退了。
                        let_go(&e, None, &mut state, &mut sink);
                    }
                }
            }
            // P4：`Poke` 与 `TmuxProbeDue` 走**同一段**——`tmux_inflight` 那道去重顺带
            // 免疫了「信号合并 / 一串 hook 同时打进来」：多次戳只会落一次探测。
            //   `Poke` 只在 unix 上有 ⇒ 别处这一臂只剩 `TmuxProbeDue`。
            #[cfg(unix)]
            WatchEvent::TmuxProbeDue | WatchEvent::Poke => {
                start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
            }
            #[cfg(not(unix))]
            WatchEvent::TmuxProbeDue => {
                start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
            }
            WatchEvent::TmuxObserved(probe) => {
                tmux_inflight.inflight = false;
                let mut again = std::mem::take(&mut tmux_inflight.again);
                // P3：先按「我们对 server 的认知」收紧判据，再发帧。
                let obs = classify_with_server_state(probe.obs, server);
                // P3：探到了 server ⇒ 挂 pidfd 看守（换了 pid 也要重挂：server 复活是新进程）。
                match probe.server_pid {
                    Some(pid) if server != ServerState::Alive(pid) => {
                        server = ServerState::Alive(pid);
                        // server 的 procStart 基线我们没有（不是从 pidfile 读的）⇒ 传 None，
                        // 判据 2 退化成存在性（`is_same_live_process` 的 `_ => true` 臂）。
                        spawn_pid_watcher(PidWatchTarget::TmuxServer, pid, None, events_tx.clone());
                        tracing::info!("已给 tmux server pid {pid} 挂 pidfd 看守（零轮询判死）");
                        // P4b：**这里就是「该（重）装 hook」的时机** —— hook 活在 server
                        // 内存里，server 每次起来都要重装，而 P3 把「server 起来了」变成了事件。
                        // 装不上不致命（退回定时探测），但会 warn ⇒ 不静默降级。装的那一半在控制面（[`Reactions::tmux_server_up`]）。
                        (reactions.tmux_server_up)();
                        // 这一探到装好 hook 之间新建或改了的会话没有事件报 ⇒ 装好再探一次。
                        again = true;
                    }
                    None if matches!(obs, TmuxObservation::NoServer) => {
                        server = ServerState::Gone;
                    }
                    _ => {}
                }
                // P3：第一次知道 socket 路径就给它**所在目录**加 inotify——server 复活时
                // tmux 会 unlink+create 那个 socket 文件（P0 实测 inode 会变）⇒ `IN_CREATE`
                // 能感知。**注意「socket 文件存在」≠「server 活着」**（P0 实测：server 死后
                // 文件仍留着）⇒ 只把它当"该重新探一次"的触发器，绝不用它判活。
                if let Some(sock) = probe.socket_path.as_ref() {
                    if watched_socket.as_ref() != Some(sock) {
                        if let Some(dir) = sock.parent() {
                            match fs_watch.watch(dir, RecursiveMode::NonRecursive) {
                                Ok(()) => {
                                    tracing::info!("已监视 tmux socket 目录 {}", dir.display());
                                    watched_socket = Some(sock.clone());
                                }
                                Err(e) => tracing::warn!(
                                    "监视 tmux socket 目录失败 {}: {e}（复活仍由 ticker 兜）",
                                    dir.display()
                                ),
                            }
                        }
                    }
                }
                // P5：**先**差分发死亡帧、**再**发快照帧。顺序有意：monitor 那边死亡帧是
                // 「直接 retire」，快照帧是「对账」；先 retire 再对账，两者对同一 sid 的结论
                // 一致（retire 幂等）。反过来则会出现「快照说它不在 → miss+1」这种多余一跳。
                for name in diff_closed(&mut last_names, &obs) {
                    tracing::info!("tmux 会话 {name} 已关闭（快照差分）");
                }
                // 四态观测只喂这条流的会话账本（成品帧由它发），快照本身不上线。
                sink.tmux(obs);
                // 探测结果到达 ⇒ 顺手对账身份标签（hook 不报选项变化）。
                // 真改了 ⇒ 刚发的那份快照里的 `@ccm_sid` 已过期 ⇒ 再探一次。标签打在各自的窗格上（一个会话里几个 claude
                // 互不覆盖）⇒ 下一次全是 AlreadyCurrent，不会连环。
                if retag_tracked(&mut state, &mut sink, None) > 0 {
                    start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
                }
                // 在途时来过触发 · 刚装好 hook ⇒ 补探一次（上面已经起了一份就不叠）。
                if again && !tmux_inflight.inflight {
                    start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
                }
            }
            // P3：tmux server 的 pidfd 醒了 ⇒ 立刻等价于零会话，**不等下一个 8s 节拍**。
            // pid 比对挡陈旧唤醒（复活后是新 pid，旧看守迟到的事件要忽略）。
            WatchEvent::TmuxServerGone { pid } => {
                if server == ServerState::Alive(pid) {
                    server = ServerState::Gone;
                    tracing::info!("tmux server pid {pid} 已退出（pidfd）⇒ 发零会话帧");
                    // P5：server 没了 = 它上面的会话全没了 ⇒ 逐个报死亡，别只发一个零会话帧
                    // 就指望 monitor 自己推断（那又回到「靠快照 + miss 计数」那条慢路）。
                    for name in diff_closed(&mut last_names, &TmuxObservation::NoServer) {
                        tracing::info!("tmux 会话 {name} 随 server 退出关闭");
                    }
                    // server 死在此刻：这一份比任何在等裁的摘除都新。
                    sink.observing();
                    sink.tmux(TmuxObservation::NoServer);
                }
            }
            // 与起步同一套：耳朵重挂 · 账号清单重读（整机时）· pidfile 对表（顺手对账标签）· 重探 tmux。
            WatchEvent::Watch { sub, ask, done } => {
                done.send(watch_sessions(sub, ask, &mut state, &mut sink))
                    .discard(Why::PeerGone);
            }
            WatchEvent::Join(sub, watch) => join(sub, watch, &mut state, &mut sink),
            WatchEvent::Leave(id) => sink.leave(id),
            WatchEvent::Relay(f) => sink.fan(f),
            WatchEvent::Arrive { by, since, tell } => sink.arrivals.expect(by, since, tell),
            WatchEvent::RecordSeen { sid, present } => sink.record_seen(&sid, present),
            WatchEvent::Asked { now, moved } => needs_rang(
                now,
                moved,
                &mut state,
                &mut sink,
                &crate::history::needs_changed::pending_of,
            ),
            WatchEvent::Primed(done) => landed(done, &mut state, &mut sink),
            WatchEvent::Resync { only, done } => {
                if only.is_none() {
                    // 这一趟起耳朵再溢出 · 再报错的另投一份（这一趟之前漏的由这一趟补）。
                    fs_pending.realign_begun();
                    // 整机重对表：记录文件的表作废，下一次宣告整棵走一遍重建（事件可能丢过）。
                    state.sid_files = None;
                    arm_ears(
                        &mut fs_watch,
                        &mut ears,
                        &sock_dir,
                        &mut sock_dir_watched,
                        accounts_ear.as_mut(),
                    );
                    if let Some(ear) = profiles_ear.as_mut() {
                        ear.arm(&mut fs_watch);
                    }
                    if let Some(ear) = notes_ear.as_mut() {
                        ear.arm(&mut fs_watch);
                    }
                    for ear in &mut hide_ears {
                        ear.arm(&mut fs_watch);
                    }
                    if let Some(ear) = queue_ear.as_mut() {
                        ear.arm(&mut fs_watch);
                    }
                    if let Some(ear) = hosts_ear.as_mut() {
                        ear.arm(&mut fs_watch);
                    }
                    if let Some(ear) = screens_ear.as_mut() {
                        ear.arm(&mut fs_watch);
                    }
                    state.reload_annotations(annotations_table(), &mut sink);
                    sink.send(Frame::changed(Changed::Accounts {}));
                    // 账号清单动了 ⇒ 需登录的那几个号可能变了。
                    crate::history::needs_changed::ring();
                    // 号表变了 ⇒ 各号的记录根照新根表补挂 · 摘掉。
                    realign_accounts(
                        &mut state,
                        &mut sink,
                        &mut fs_watch,
                        (&mut writer_watch, &mut writer_ears),
                        &events_tx,
                    );
                }
                state.table_dirty = true;
                let got = resync_sessions(&sessions, &mut state, &mut sink, only.as_deref());
                start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
                done.send(got).discard(Why::PeerGone);
            }
            WatchEvent::Shutdown => break,
        }
        // 这一件读完：各条连接的未读字变了的给一帧（一批一帧，不随行）。
        sink.settle_unread();
        // 这一件里通道又通了、欠着重报的连接：就地重报。
        report_owed(&mut state, &mut sink);
        // 有摘除了的会话在等一份「摘除之后才起」的 tmux 观测来裁去向 ⇒ 起一份（在途的那份是摘除之前起的，它回来再起）。
        if sink.awaits_observation() {
            start_tmux_probe(&mut tmux_inflight, &events_tx, &mut sink);
        }
    }
}

/// Reader-side bookkeeping shared across `process_*` calls.
///
/// Not behind a lock: the reader is single-threaded (one OS thread), so all
/// access is serialized by construction.
struct ReaderState {
    /// 「sid → 它的记录文件」那张表：第一次宣告会话时整棵 `projects/` 走一遍建起来，之后跟着记录文件的事件改
    /// （[`note_jsonl`]）；整机重对表时作废（下一次宣告再建）。`None` = 还没建。
    sid_files: Option<HashMap<String, HashSet<PathBuf>>>,
    /// Per-file consumed byte offset, keyed by [`path_key`]. Reset to 0 on
    /// truncation; the seq lives separately in [`Self::seqs`] and is restarted
    /// together with it by [`process_jsonl`] (seq = 当前文件里的行号).
    offsets: HashMap<PathBuf, ReadCursor>,
    /// 每份 jsonl **已消费前缀的末尾那几个字节**（至多 [`TAIL_PROBE`]）。
    /// 续读之前核一遍：对不上 ⇒ 这份文件在游标之前被原地改写过（整份覆盖、长度没变短）⇒ 当截断办：从 0 重读并出声。
    /// 与 `offsets` 同键、同生同灭（丢游标时一起丢）。
    tails: HashMap<PathBuf, Vec<u8>>,
    /// 已经说过「记录文件不见了」的那几份（每次「在 → 不在」只说一次；再出现就摘掉）。
    gone: HashSet<PathBuf>,
    /// 判成从 0 重读、还没长回旧高水位的那几份（键同 `offsets`）→（旧高水位, 为什么）：长回去之前照读照数、一行都不上流，
    /// 到了交一帧快照（[`process_jsonl`]）；一直没长回去的由会话补读收尾（[`settle_rewind`]）。丢游标时一起丢。
    rewinds: HashMap<PathBuf, (u64, RereadWhy)>,
    /// 认新会话那一道闸判为子运行、没宣告的那几份记录（键同 [`path_key`]）：选候选时跟在跟的一样跳过，不再问那一家的 `owner`
    /// （是不是子运行由开头那一行定，定了不变）。文件没了就摘（[`note_jsonl`]）；owner 答不出的（孤儿）照会话宣告、不进这里。
    child_runs: HashSet<PathBuf>,
    /// 开头那一行还没到齐（空文件 · 第一行没写完）、认新会话那一道闸先不判的那几份记录（键同 [`path_key`]）→ 认它那一路的那份文件
    /// （pidfile，或开着写的那份记录）。那份记录再动一下、开头那一行到齐了 ⇒ 照那一路重判（[`recheck_head`]）；文件没了就摘（[`note_jsonl`]）。
    head_wait: HashMap<PathBuf, PathBuf>,
    /// Per-file seq source. 只在「从 0 重读、且已先发出 `session_file_reread`」那一刻归零
    /// （[`process_jsonl`] · [`prime_file_cursor`]）⇒ seq 恒是当前文件内容里的行号。
    seqs: SeqCounter,
    /// PID-file path → [`SessionEntry`] for sessions currently considered ACTIVE
    /// (announced via `SessionAdded`). The pid + captured procStart let the
    /// liveness poll detect both a dead process AND a **reused PID** (#34); the
    /// cached sid lets a file-delete still emit the right `SessionLeft`.
    sessions: HashMap<PathBuf, SessionEntry>,
    /// P2：统一事件 channel 的发送端，由 `watch_loop` 注入。
    /// **测试里为 `None`** ⇒ 不起 pidfd 看守线程（11 处 `ReaderState::new` 因此无需改签名；
    /// pidfd 本身由专门的双向验收测试覆盖，见 `pidfd_*` 那几条）。
    events_tx: Option<std::sync::mpsc::Sender<WatchEvent>>,
    /// P2：已挂过 pidfd 看守的 **(pidfile, pid) 对**——防同一进程重复起线程。
    /// **按对而不是按路径**：同路径换了 pid（`/clear` 原地换 sid、PID 复用写同路径）
    /// 要能重新挂；而按对存就不必在任何移除路径上做清理（陈旧条目至多一个/对，
    /// 且后端生命周期 ⊆ 一次 SSH 连接）。
    /// 已挂过 pidfd 看守的 **(pidfile 路径, pid, 进程启动时刻)**〔audit-0805 F11 / 报告 I-7〕。
    ///
    /// ⚠ 第三元 `start` 是 F11 补的。此前键是 `(路径, pid)` 两元 ——
    /// 「同路径换 pid」能重新挂（有测试钉着），**而「同路径、同 pid、不同进程实例」落进去重、
    /// 不再挂**。那恰好就是 **PID 复用**本身，也正是 `spawn_pid_watcher` 头注声称要处理的那格。
    /// 区分进程实例的东西（`starttime`）本来就在 `arm_pid_watcher` 的参数里，只是没进键。
    pid_watched: HashSet<(PathBuf, u32, Option<u64>)>,
    /// Fast membership for the active-session filter: sids currently streaming.
    /// Only sessions whose PID is alive on this host stream; historical jsonl is
    /// NOT pulled (that is the Ctrl+H history browser's job).
    active_sids: HashSet<String>,
    /// 这条流跟的那几家（[`Root`]）：住记录树的那几家在 [`ReaderState::new`] 里就有；根表上各家各号的由 [`ReaderState::follow_accounts`] 加。
    roots: Vec<Root>,
    /// 这条流盯的那几家的家（pidfile 照哪一家读、活会话表照哪几家造）。
    homes: Vec<crate::agents::AgentHome>,
    /// 判据夹具那一形（[`ReaderState::new`]）：pidfile 不住 `homes` 哪一家的 pidfile 目录时照这一家读。只在测试档有。
    #[cfg(any(test, feature = "test-support"))]
    loose_pidfiles: Option<crate::agents::AgentHome>,
    /// 这条连接的运行簿（[`watch_loop`] 换成 `spawn` 交进来的那一本，[`ReaderState::set_book`]；夹具用自带的一本）。各家的子运行跟踪共用它。
    book: std::sync::Arc<crate::observe::runs::RunBook>,
    /// 每份活会话记录的链索引（主线外清单从它出；键同 `offsets`）。只记链上几个短串，不留正文。
    branches: HashMap<PathBuf, crate::agents::mainline::Chain>,
    /// 打身份标那一手（[`Reactions::tag`]）：生产由 [`watch_loop`] 接上；默认不打（夹具要打标就自己接上）。
    tag: Tag,
    /// 打标托管那一臂（[`crate::host::managed::tag_pid`]；判据换成替身）：[`identify`] 先问它，托管终端的事实一改只重对它（[`retag_hosted`]）。
    hosted: Hosted,
    /// 认起会话便条、记账号：控制面那一手 ＋ 写句柄（便条与记录住它的数据目录那一根；`None` ⇒ 不认便条）。
    /// 默认 `None`、不进 `new` 的签名（夹具不碰真家目录）；生产由 [`watch_loop`] 注入启动时造的那一份。
    launch: Option<(Reactions, crate::platform::fs::Own)>,
    /// 这台的会话注解（在 monitor 里改的名住这里；叫会话什么的第一档）。默认空、不进 `new` 的签名；生产由 [`watch_loop`] 读、那份文件动了重读。
    annotations: crate::history::history_annotations::Table,
    /// 这台的组那一半上一次是什么样（[`crate::history::groups::mark`]，连这台活着的隐藏组员）：注解文件重读 · 会话起落 · 重判隐藏时
    /// 变了 ⇒ 推 `changed {groups}`（[`Self::regroup`]）。`None` ＝ 还没读过（头一次只记下、不推）。
    groups_mark: Option<u64>,
    /// 这台那一片的组那一本（注解文件 `groups` 那一节；与 `annotations` 一起读、一起换）。
    groups_book: crate::history::history_annotations::Book,
    /// 冷开扫描图（生产由 [`watch_loop`] 装上全进程那一份）：一份记录头一次宣告时预读照它起步（[`prime_file_cursor`]）。
    /// `None`（夹具）⇒ 预读自己按块数行。
    scans: Option<&'static crate::observe::record_scan::RecordScans>,
    /// 预读的线程池（生产由 [`watch_loop`] 装上）。`None`（夹具）⇒ 同一个任务就地跑、就地装回（[`announce`]）。
    pool: Option<PrimePool>,
    /// 预读还没交回的会话 → 那一趟的代号（会话退休 / 重新宣告 ⇒ 旧的那一趟交回时认不上、丢掉）。
    priming: HashMap<String, u64>,
    /// 冷开只数过行、整份那一遍还没补齐的会话 → 那一趟的代号（[`primed`] 加、[`filled`] 摘；退休 · 重新宣告 ⇒ 补齐交回时认不上、丢掉）。
    /// 这期间它的内容帧照常出，状态一句不说（[`ReaderState::said_now`]）、主线外清单不答（[`branch_starting`]）。
    filling: HashMap<String, u64>,
    /// 补齐之前读到的链事实（键同 `offsets`）：整份扫出的链交回时照文件序接上（[`filled`]）；这期间不另起一条链、不发清单。
    later: HashMap<PathBuf, Vec<crate::agents::mainline::ChainFact>>,
    next_prime: u64,
    /// 装回过的预读一共读了多少字节（判据数它：同一份记录接几条连接都只预读一次）。
    prime_bytes: u64,
    /// 每个宣告过的活会话那一份宣告（[`Added`]：线上那一帧 ＋ 接进去有没有意义；接上来的连接拿它的现值补一份，[`join`]）。
    added: HashMap<String, Added>,
    /// 宣告时说的是「读记录中」的会话（此刻在干什么只有记录说、记录还没读完）：读完必说一次判出来的那一态（判不出 ⇒ 说不清）。
    reading: HashSet<String>,
    /// 宣告时判会话跑在哪个号下（[`Reactions::account_of`]）：生产由 [`watch_loop`] 接上；默认不判（夹具要判就自己接上）。
    account_of: AccountOf,
    /// 此刻有待答请求挂着的会话（活会话表每换一次经 [`WatchEvent::Asked`] 交来；夹具直接写）。
    asked: std::collections::BTreeSet<String>,
    /// 进程状态文件 · 冻住那几样变过、活会话表还没重造（[`publish_table`]）。
    table_dirty: bool,
    /// 每条会话一份一步用时的配对表（sid → 表）：[`send_line`] 每行先记调用、再给结果配上。按 sid 记、不放 [`SessionEntry`]：
    /// 同一 sid 两份进程状态文件共用一份；退休时 entry 先摘、之后才收尾补读，收尾那几行照样配。
    /// 起步照冷开扫描图的事实种（[`primed`]）；会话退休收尾之后丢掉（[`retire_sid_if_unreferenced`]）。
    clocks: HashMap<String, crate::observe::recognize::step_clock::StepClock>,
    /// 每条活会话上一次造进脸里的状态一句（sid → 定格的字 · 会走的 · 悬停句；[`ReaderState::live_face`] 造一次记一次）：
    /// 一批记录行读完，照它判那一句变没变、变了才补推（[`note_said`]）。会话退休时丢掉。
    said: std::cell::RefCell<HashMap<String, Option<crate::wire::StateLine>>>,
}

impl ReaderState {
    /// 这台注解里给这条会话改的名。
    fn custom_title(&self, sid: &str) -> Option<String> {
        self.annotations
            .get(sid)
            .and_then(|e| e.custom_title.clone())
    }

    /// 活会话此刻的整份脸，格分两类：状态那一类（那一态 · 状态一句）照这条会话的每一份 pidfile 一起判（[`ReaderState::heard`]）；
    /// 身份那一类（容器 · 号 · 接进去有没有意义）照宣告那一帧、跟认定的那个进程（判不了 ⇒ 不知道在不在 tmux 里 · 不带号）。
    /// 此刻在干什么只有记录说、预读还没交回（[`ReaderState::reading`]）⇒「读记录中」，钩子事件先到也一样（同宣告那一帧，[`announced_face`]）。
    /// 推出去的那一张经这里：造完记下这一句（[`note_said`] 照它判变没变、变了推给所有连接）。
    fn live_face(&self, sid: &str) -> crate::wire::SessionFace {
        let (face, said) = self.face_and_said(sid);
        self.said.borrow_mut().insert(sid.to_string(), said);
        face
    }

    /// 同 [`ReaderState::live_face`] 造的那一张，不记这一句：只给一条连接的那一份（[`report_to`]）用 ——
    /// 记了，之后 watcher 读到的行说的正是这一句时就当推过了，别的连接收不到。
    fn face_for_one(&self, sid: &str) -> crate::wire::SessionFace {
        self.face_and_said(sid).0
    }

    fn face_and_said(
        &self,
        sid: &str,
    ) -> (crate::wire::SessionFace, Option<crate::wire::StateLine>) {
        use crate::wire::SessionFaceExt as _;
        let (container, account, attachable) = match self.added.get(sid) {
            Some(a) => (
                a.wire.container.as_ref(),
                a.wire.face.account.clone(),
                a.attachable,
            ),
            None => (None, None, None),
        };
        let activity = self.heard(sid);
        let said = self.said_now(sid, activity);
        let face = announced_face(
            self.reading.contains(sid),
            activity,
            container,
            account,
            attachable,
        )
        .saying(said.clone())
        // 收场那一格：控制面登记表经需手动的铃那一路交的读法；收场那一下登记表敲 `moved(sid)`，这张脸跟着重推。
        .ended(crate::history::needs_changed::ended_of(sid));
        (face, said)
    }

    /// 这条活会话此刻的状态一句（[`crate::observe::query::locate::live_line`]，与 `history-facts` 读同一份扫描图）：
    /// 预读还没交回（记录还没读完，不在本线程现扫整份）· 记录路径还没定 · 不在哪一家的记录根下 ⇒ 没有，脸照那一态的那一句。
    fn said_now(
        &self,
        sid: &str,
        activity: Option<crate::agents::SessionActivity>,
    ) -> Option<crate::wire::StateLine> {
        // 还在补齐 ⇒ 会话事实要整份才定（不在本线程等整份那一遍）。
        if self.priming.contains_key(sid) || self.filling.contains_key(sid) {
            return None;
        }
        let path = self
            .bound(sid)
            .and_then(|e| e.path.clone())
            .or_else(|| self.added.get(sid).and_then(|a| a.wire.path.clone()))?;
        let root = &self.roots[self.root_of(Path::new(&path))?];
        let home = [crate::agents::AgentHome {
            kind: root.kind,
            home: root.home.clone(),
        }];
        // 判活认 pidfile 的那一家照它发布的活会话表配在等 · 后台；认写者的那一家没有 pidfile，给空表（不为它现扫一遍）。
        let live = if root.by_writer {
            std::sync::Arc::default()
        } else {
            crate::history::live_table::now(&home)
        };
        crate::observe::query::locate::live_line(&home, sid, &path, activity, &live)
    }

    /// 这条会话此刻交出去的那一态 —— 与活会话表同一处判（[`crate::history::live_table::doing_heard`]）：持着它的每一份 pidfile
    /// 各交它那一态（说在跑、冻住了 ⇒ 说不清，[`judge_beats`]，#43）与从何时起，取最要紧的；有待答请求挂着 ⇒ 等人。
    fn heard(&self, sid: &str) -> Option<crate::agents::SessionActivity> {
        self.heard_with(sid, None)
    }

    /// [`ReaderState::heard`]，账上的几份之外再算上 `gone` 那一份（刚摘下的：比摘下前后那一态变没变）。
    fn heard_with(
        &self,
        sid: &str,
        gone: Option<&SessionEntry>,
    ) -> Option<crate::agents::SessionActivity> {
        let frozen = self.frozen_pids();
        // 账上的照此刻活不活；刚摘下的那一份是「摘下之前」那一面，照活着算。
        let fed = |e: &SessionEntry, alive: bool| e.feed(&frozen, alive).said();
        crate::history::live_table::doing_heard(
            self.mine(sid)
                .filter_map(|(k, e)| fed(e, e.alive(k)))
                .chain(gone.and_then(|g| fed(g, true))),
            self.asked.contains(sid),
            crate::history::live_table::heard_of(sid),
        )
    }

    /// 冻住的进程（账上有一份冻住 ⇒ 那个进程冻住）：活会话表与 watcher 自己喂判法都照这一份（冻住按进程）。
    fn frozen_pids(&self) -> std::collections::BTreeSet<u32> {
        self.sessions
            .values()
            .filter(|e| e.frozen)
            .map(|e| e.pid)
            .collect()
    }

    /// 持着这条会话的每一份（认它的那份文件 · 账上那一份）。
    fn mine<'a>(
        &'a self,
        sid: &'a str,
    ) -> impl Iterator<Item = (&'a PathBuf, &'a SessionEntry)> + 'a {
        self.sessions.iter().filter(move |(_, e)| e.sid == sid)
    }

    /// 认定的那个进程那一份 pidfile —— 身份那一类（号 · 容器 · 接进去有没有意义）与叫它什么 · 记录路径跟它：
    /// 宣告认定的那个进程（它退了才改认，[`rebind`]）；还没宣告 ⇒ pid 最小的那一份。
    fn bound(&self, sid: &str) -> Option<&SessionEntry> {
        let announced = self.added.get(sid).map(|a| a.wire.pid);
        let mine = self.sessions.values().filter(|e| e.sid == sid);
        mine.clone()
            .find(|e| Some(e.pid) == announced)
            .or_else(|| mine.min_by_key(|e| e.pid))
    }

    /// 最早那条该有心跳、还没冻住的会话到时限的时刻（已过了的不算：那几条有在跑的子运行撑着，子运行自己的期限会叫醒）。
    fn beat_due(&self, now: std::time::SystemTime) -> Option<std::time::SystemTime> {
        self.sessions
            .values()
            .filter(|e| wants_beat(e.activity) && !e.frozen)
            .map(|e| e.beat + crate::observe::runs::STALE_AFTER)
            .filter(|d| *d > now)
            .min()
    }

    /// 此刻叫这条会话什么（[`crate::wire::NameFace`]）；没记着它（没宣告过）⇒ 只凭 sid（记录没读到那一档）。
    fn name_face(&self, sid: &str) -> crate::wire::NameFace {
        let facts = self
            .bound(sid)
            .map(|e| e.facts.clone())
            .unwrap_or_else(|| crate::history::search_rules::LabelFacts::unread(sid, None));
        crate::history::search_rules::name_face(&facts)
    }

    /// 改这条会话叫什么的那几样（`change` 回真 = 改了）；名字真变了 ⇒ 一帧 `session_status`（活动那几格照记着的带全），回真。
    fn renamed(
        &mut self,
        sid: &str,
        mut change: impl FnMut(&mut crate::history::search_rules::LabelFacts) -> bool,
        sink: &mut FrameSink,
    ) -> bool {
        let before = self.name_face(sid);
        let mut changed = false;
        for e in self.sessions.values_mut().filter(|e| e.sid == sid) {
            changed |= change(&mut e.facts);
        }
        let told = changed && self.name_face(sid) != before;
        if told {
            send_face(self, sink, sid, false);
        }
        told
    }

    /// 这条会话此刻隐不隐藏（`here` ＝ 这台此刻那几样；`own` ＝ 宣告时那一份说的分身 · 一次性；主会话叫什么照它在这里的名字，不在跟 ⇒ 照记录）。
    fn hidden_of(
        &self,
        here: &crate::history::session_hidden::Here,
        sid: &str,
        own: crate::history::session_hidden::Own,
    ) -> Option<cmd_wire::sessions::session::Hidden> {
        crate::history::session_hidden::hidden_here(here, &self.annotations, sid, own, &|p| {
            match self.bound(p) {
                Some(e) => crate::history::search_rules::session_label(&e.facts).0,
                None => crate::history::session_hidden::title_here(p, &self.annotations),
            }
        })
    }

    /// 注解 · 这台偏好 · 会话血缘动了 ⇒ 每个活会话重判一次隐藏，变了的各推一帧 `changed {session_hidden, key: sid, body: {hidden}}`，
    /// 记着的那一帧 `session_added` 一起换（之后接上来的连接拿到的是新的）。
    fn rejudge_hidden(&mut self, sink: &mut FrameSink) {
        // 不在跟的那几行也照这几样判：清单整份可能变了。
        sink.list.moved(None);
        let here = crate::history::session_hidden::Here::read_now();
        let mut sids: Vec<String> = self.added.keys().cloned().collect();
        sids.sort_unstable();
        for sid in sids {
            let Some(a) = self.added.get(&sid) else {
                continue;
            };
            let now = self.hidden_of(&here, &sid, Self::own_of(a.wire.background));
            if now == a.wire.hidden {
                continue;
            }
            if let Some(a) = self.added.get_mut(&sid) {
                a.wire.hidden.clone_from(&now);
            }
            sink.send(Frame::changed(Changed::SessionHidden {
                key: sid.clone(),
                body: Some(HiddenNow { hidden: now }),
            }));
        }
        self.regroup(sink);
    }

    /// 一条宣告过的会话自己说的那两样：`bg` ＝ 宣告的那一格；一次性恒假（一次性会话两条宣告路都不宣告：pidfile 那一路 [`process_session_added`]，两路共用的那道闸 [`announce`]）。
    fn own_of(bg: bool) -> crate::history::session_hidden::Own {
        crate::history::session_hidden::Own { bg, once: false }
    }

    /// 这台活着、判为隐藏的交互会话（隐藏组的组员，只这一处算）先交给 groups-here 读的那一份（[`crate::history::groups::publish_hidden`]），
    /// 再回此刻的组那一半记号（注解 · 组那一本 ＋ 那几位）：推 `changed {groups}` 之前交，界面回问读到的就是推的那一份。
    fn publish_groups(&self) -> u64 {
        let hidden: std::collections::BTreeSet<String> = self
            .added
            .iter()
            .filter(|(_, a)| !a.wire.background && a.wire.hidden.is_some())
            .map(|(sid, _)| sid.clone())
            .collect();
        let mark = crate::history::groups::mark(&self.annotations, &self.groups_book, &hidden);
        crate::history::groups::publish_hidden(&self.homes, hidden);
        mark
    }

    /// 组那一半变了 ⇒ 推一帧 `changed {groups}`（头一次只记下）。
    fn regroup(&mut self, sink: &mut FrameSink) {
        let mark = self.publish_groups();
        if self
            .groups_mark
            .replace(mark)
            .is_some_and(|old| old != mark)
        {
            sink.send(Frame::changed(Changed::Groups {}));
        }
    }

    /// 注解那份文件动了 ⇒ 换上新读的那张表，改了名的活会话各发一帧 `session_status`、隐不隐藏变了的各推一帧（[`Self::rejudge_hidden`]）；
    /// 这台的组那一半（这台那几片的组 · 会话进出组 · 固定）变了 ⇒ 推一帧 `changed {groups}`。
    fn reload_annotations(
        &mut self,
        (table, book): (
            crate::history::history_annotations::Table,
            crate::history::history_annotations::Book,
        ),
        sink: &mut FrameSink,
    ) {
        self.annotations = table;
        self.groups_book = book;
        // 重判隐藏的末尾照新的注解 · 组那一本 · 隐藏组员判一次组那一半变没变（[`Self::regroup`]）。
        self.rejudge_hidden(sink);
        let sids: std::collections::BTreeSet<String> =
            self.sessions.values().map(|e| e.sid.clone()).collect();
        for sid in sids {
            let custom = self.custom_title(&sid);
            self.renamed(
                &sid,
                |f| {
                    let changed = f.custom != custom;
                    f.custom = custom.clone();
                    changed
                },
                sink,
            );
        }
    }

    /// 住记录树的每一家（`homes` 里的）在它家下那棵树（判活认 pidfile）：根是 [`crate::agents::AgentHome::records_root`]，
    /// 那几家的 pidfile 照它们各自的家读（[`Self::pidfile_home`]）。
    fn of_homes(homes: &[crate::agents::AgentHome]) -> Self {
        let mut st = Self::bare();
        for h in homes {
            if let (Some(projects), Some(face)) =
                (h.records_root(), crate::agents::record_face(h.kind))
            {
                st.add_root(h.kind, h.home.clone(), projects, face, false);
            }
        }
        st.homes = homes.to_vec();
        st
    }

    /// 判据夹具：`projects` 是一棵记录树的根，它的上一层当家（有本机布局的每一家都住那里，[`crate::agents::IntoHomes`]）。
    #[cfg(any(test, feature = "test-support"))]
    fn new(projects: PathBuf) -> Self {
        let home = projects.parent().map(Path::to_path_buf).unwrap_or_default();
        let homes = crate::agents::IntoHomes::into_homes(&home);
        let mut st = Self::bare();
        for h in &homes {
            if let Some(face) = crate::agents::record_face(h.kind) {
                st.add_root(h.kind, h.home.clone(), projects.clone(), face, false);
            }
        }
        st.loose_pidfiles = homes.first().cloned();
        st.homes = homes;
        st
    }

    /// 这份 pidfile 是 `homes` 里哪一家的：住在那一家的 pidfile 目录里。
    fn pidfile_home(&self, p: &Path) -> Option<&crate::agents::AgentHome> {
        let at = self
            .homes
            .iter()
            .find(|h| h.pidfile_dir().as_deref() == p.parent());
        #[cfg(any(test, feature = "test-support"))]
        let at = at.or(self.loose_pidfiles.as_ref());
        at
    }

    /// 各家各号的记录根（日期根 · 归档根都算）照根表对齐：`homes` 给各家各号的家（生产上 [`crate::agents::homes_among`]，
    /// 与认家同一条读法）；新的补上、不在了的摘掉。根怎么算 · 几根链成同一处 · 链回已在跟的根（家目录那棵树之类）的不重挂，
    /// 都在 [`crate::agents::watched_roots_among`]。回（补上的根 · 判活认不认写者，摘掉的根），耳朵由调用方照它挂 · 摘。
    fn follow_accounts(
        &mut self,
        registry: &[crate::agents::Adapter],
        homes: &dyn Fn(&crate::agents::Adapter) -> Vec<crate::agents::AccountHome>,
    ) -> AccountRoots {
        let known: Vec<PathBuf> = self
            .roots
            .iter()
            .filter(|r| !r.account)
            .map(|r| r.root.clone())
            .collect();
        let want = crate::agents::watched_roots_among(registry, homes, &known);
        let mut out = AccountRoots::default();
        self.roots.retain(|r| {
            let keep = !r.account || want.iter().any(|w| w.root == r.root);
            if !keep {
                out.removed.push(r.root.clone());
            }
            keep
        });
        for r in want {
            if self.roots.iter().any(|have| have.root == r.root) {
                continue;
            }
            let by_writer = r.live == crate::agents::LiveBy::HeldOpen;
            self.add_root(r.kind, r.home.clone(), r.root.clone(), r.face, by_writer);
            if let Some(last) = self.roots.last_mut() {
                last.account = true;
            }
            out.added.push((r.root, by_writer));
        }
        out
    }

    fn add_root(
        &mut self,
        kind: &'static str,
        home: PathBuf,
        root: PathBuf,
        face: crate::agents::RecordFace,
        by_writer: bool,
    ) {
        let runs = crate::observe::runs::RunTrack::new(
            crate::agents::RunFaces::of(&face),
            self.book.clone(),
        );
        self.roots.push(Root {
            kind,
            home,
            root,
            face,
            by_writer,
            runs,
            account: false,
        });
    }

    /// 换上这条连接的运行簿（各家的子运行跟踪一起换）。
    fn set_book(&mut self, book: std::sync::Arc<crate::observe::runs::RunBook>) {
        for r in &mut self.roots {
            r.runs.book = book.clone();
        }
        self.book = book;
    }

    /// 这份路径是哪一家的一份会话记录（落在它的根下、形态也对）。
    fn root_of(&self, p: &Path) -> Option<usize> {
        self.roots
            .iter()
            .position(|r| r.holds(p) && (r.face.is_session_file)(p))
    }

    /// 这份是不是子运行的记录：它那一家答得出它的父（[`crate::agents::RunFaces::owner`]；不认哪一家、不看目录形状）。
    fn child_record(&self, p: &Path) -> bool {
        self.root_of(p)
            .is_some_and(|i| self.roots[i].runs.faces.owner(p).is_some())
    }

    /// 这份记录已被认新会话那一道闸判为子运行（[`Self::child_runs`]）。
    fn child_run(&self, p: &Path) -> bool {
        self.child_runs.contains(&path_key(p))
    }

    /// 这份会话记录的 sid（那一家的文件命名）。
    fn sid_of(&self, p: &Path) -> Option<String> {
        let r = &self.roots[self.root_of(p)?];
        (r.face.sid)(p)
    }

    /// 这份路径是不是某一家「开着即活」的会话记录。
    fn writer_record(&self, p: &Path) -> bool {
        self.root_of(p).is_some_and(|i| self.roots[i].by_writer)
    }

    /// 这个会话此刻的运行表那一帧。
    fn runs_frame(&self, sid: &str) -> Frame {
        self.book.frame(sid)
    }

    /// 会话退休：还算在跑的子运行改成状态不明（表变了就回那一帧），各家的子运行跟踪一起忘掉它。
    fn retire_runs(&mut self, sid: &str) -> Option<Frame> {
        let f = self.book.retire(sid);
        for r in &mut self.roots {
            r.runs.forget(sid);
        }
        f
    }

    fn bare() -> Self {
        ReaderState {
            sid_files: None,
            offsets: HashMap::new(),
            tails: HashMap::new(),
            gone: HashSet::new(),
            rewinds: HashMap::new(),
            child_runs: HashSet::new(),
            head_wait: HashMap::new(),
            seqs: SeqCounter::new(),
            sessions: HashMap::new(),
            events_tx: None,
            pid_watched: HashSet::new(),
            active_sids: HashSet::new(),
            roots: Vec::new(),
            homes: Vec::new(),
            #[cfg(any(test, feature = "test-support"))]
            loose_pidfiles: None,
            book: std::sync::Arc::default(),
            launch: None,
            tag: untagged,
            hosted: crate::host::managed::tag_pid,
            scans: None,
            branches: HashMap::new(),
            annotations: Default::default(),
            groups_mark: None,
            groups_book: Default::default(),
            pool: None,
            priming: HashMap::new(),
            filling: HashMap::new(),
            later: HashMap::new(),
            next_prime: 0,
            prime_bytes: 0,
            added: HashMap::new(),
            reading: HashSet::new(),
            account_of: unjudged,
            asked: std::collections::BTreeSet::new(),
            table_dirty: true,
            clocks: HashMap::new(),
            said: std::cell::RefCell::new(HashMap::new()),
        }
    }
}

/// [`ReaderState::follow_accounts`] 那一趟补上 · 摘掉的记录根。
#[derive(Debug, Default, PartialEq, Eq)]
struct AccountRoots {
    /// （记录根，判活认不认写者）。
    added: Vec<(PathBuf, bool)>,
    removed: Vec<PathBuf>,
}

/// 流跟的一家在这条流上的那一根：记录根 · 解释面 · 判活认不认写者 · 它的子运行跟踪。
struct Root {
    kind: &'static str,
    /// 那一家那个号的家（这一根在它底下）。
    home: PathBuf,
    root: PathBuf,
    face: crate::agents::RecordFace,
    /// 判活认写者（没有 pidfile 的那一家，[`crate::agents::LiveBy::HeldOpen`]）。
    by_writer: bool,
    runs: crate::observe::runs::RunTrack,
    /// 根表上某家某号的一根（[`ReaderState::follow_accounts`] 挂的）：号表变了只补 · 摘这几个。
    account: bool,
}

impl Root {
    /// `p` 落在这一家的记录根下（原样路径与折过的游标键都认，[`is_under`]）。
    fn holds(&self, p: &Path) -> bool {
        is_under(p, &self.root)
    }

    /// 这一根那一家（家名与记录面同一个来源）：交给冷开扫描图照它读。
    fn family(&self) -> crate::observe::record_scan::Family {
        crate::observe::record_scan::Family {
            kind: self.kind,
            face: self.face,
        }
    }
}

/// An ACTIVE session tracked by the reader, keyed in [`ReaderState::sessions`]
/// by its `sessions/<PID>.json` path.
///
/// `start` is the PID's procStart captured at session-add time (#34): on Linux
/// the `/proc/<pid>/stat` starttime (jiffies since boot). The liveness poll
/// compares the *current* procStart against this captured value so a PID that
/// the OS reused for an unrelated process is detected as dead (the original
/// session ended) rather than masquerading as still-live. `None` = procStart
/// unavailable (non-Linux smoke / read failure) → liveness degrades to plain
/// `/proc/<pid>` existence, matching the Phase-0 behaviour.
///
/// **Residual limitation (#, by design)**: `start` is captured at add-time
/// and never persisted. A backend **restart** re-baselines `start` from the
/// *current* `/proc` on the next scan, so a PID that was reused *before* the
/// restart is indistinguishable from the original session. Probability is low
/// (restart ∧ PID-reuse ∧ reused-proc-still-alive) and this matches the local
/// watcher's identical non-persisted `proc_start`.
struct SessionEntry {
    pid: u32,
    sid: String,
    // P2：原先这里有个 `start: Option<u64>`——**那是 2s 判活轮询的 procStart 基线**
    // （每轮拿它跟 /proc 现值比对判 PID 复用）。pidfd 取代轮询后基线只在**挂看守那一刻**
    // 用一次（`arm_pid_watcher` 的实参），之后身份由内核保证 ⇒ 不必再存在 entry 里。
    // 删它是"轮询消失 ⇒ 它的状态也消失"，不是丢信息。
    /// pidfile 的官方 status（busy/idle/shell/waiting）——modify 事件 diff，变了发 session_status 帧（远端红绿灯）。
    status: Option<String>,
    /// 此刻在干什么（名字变了要再发 `session_status`，那一帧带全）。
    activity: Option<crate::agents::SessionActivity>,
    /// `activity` 从何时起（epoch ms）：pidfile 那一态照它的 `statusUpdatedAt`，记录说的照读到那一刻；
    /// 与钩子交来的事件比新旧（[`crate::history::live_table::doing_heard`]）。
    since: Option<u64>,
    /// 叫这条会话什么的那几样（[`crate::wire::NameFace`]）：宣告时从清单缓存与注解取，之后跟着读到的标题记录 · 第一句 · 注解改。
    /// 不在看的会话行照读（只是不上流），这几样照记。
    facts: crate::history::search_rules::LabelFacts,
    /// 客户端手里这条会话的记录路径（宣告时那一份；之后记录出现 · 换了一份就跟上，并发一帧 `session_status` 带它）。
    path: Option<String>,
    /// 最后一次听见它（#43 心跳那一维）：宣告时取这份进程状态文件与它的记录的修改时刻里最晚那个；之后状态文件重写 · 记录读到新字节记成此刻。
    beat: std::time::SystemTime,
    /// 说在跑、可过了时限没再听见它（[`judge_beats`] 判）⇒ 交出去的不说在跑（[`ReaderState::heard`]）。
    frozen: bool,
    /// 这份 pidfile 说接进去有没有意义（`Some(false)` ⇒ 没有）：认定的是这个进程时，宣告照它（[`bind`]）。
    attachable: Option<bool>,
    /// 凭什么认它活着（[`SessionEntry::alive`]）。
    held: Held,
}

/// 账上这一份凭什么认它活着。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held {
    /// pidfile 那一路：哪一家 · 那份 pidfile 记的启动时刻（每读到它一次跟上一次）。活不活与活会话表那一行同一判。
    Pidfile {
        kind: &'static str,
        recorded: Option<u64>,
    },
    /// 开着写的记录那一路（没有 pidfile，活会话表里也没有这一行）：进程在就算（换了进程由 pidfd 看守摘下）。
    Writer,
}

impl SessionEntry {
    /// **账上这一份此刻活不活**（watcher 问活不活只经这里）：pidfile 那一路照活会话表那一个判活口
    /// （[`crate::history::live_table::author_check`]：进程在 · 是写它的那一条）；`key` ＝ 认它的那份文件。
    fn alive(&self, key: &Path) -> bool {
        match self.held {
            Held::Pidfile { kind, recorded } => {
                crate::history::live_table::author_check(kind, self.pid, recorded, key).is_ok()
            }
            Held::Writer => pid_alive(self.pid),
        }
    }

    /// 这一份喂进判法的那一份（同活会话表的一行，[`crate::history::live_table::Feed`]）：冻住按进程（`frozen` ＝ 账上冻住的进程号；
    /// 刚摘下、已不在账上的那一份照它自己那一格）· 活不活由调用方给。
    fn feed(
        &self,
        frozen: &std::collections::BTreeSet<u32>,
        alive: bool,
    ) -> crate::history::live_table::Feed {
        crate::history::live_table::Feed {
            activity: self.activity,
            since: self.since,
            frozen: self.frozen || frozen.contains(&self.pid),
            alive,
        }
    }
}

/// One line read out of a JSONL file, with its assigned per-file seq.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLine {
    pub seq: u64,
    pub raw: String,
    /// 本行末尾（含 `\n`）的累计**原始字节** offset ＝ 下一行的起点（两端拿它续读；计 `\r`、含 `\n`、残行不计）。**在原始字节上算**（非解码后串），故非法 UTF-8/CRLF 不错。
    pub byte_offset: u64,
    /// 本行第一个字节在文件里的偏移（没有自己身份的记录拿它合成 id，`agents::line_id`）。
    pub start: u64,
}

/// Per-file read cursor, mirroring the monitor watcher's `FileCursor`.
///
/// - `consumed`: bytes of **complete lines** already emitted — the next
///   incremental read starts here. A deferred torn tail is not included.
/// - `seen_len`: high-water mark of the observed file length. Truncation must
///   be judged against this, not `consumed`: while a torn tail is pending,
///   `consumed < real EOF`, so a non-append rewrite whose new length lands in
///   `[consumed, seen_len)` would slip past a `len < consumed` check and read
///   garbage from a stale offset — silently, bypassing the truncation warn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadCursor {
    pub consumed: u64,
    pub seen_len: u64,
}

/// Pure bookkeeping core, factored out so it is unit-testable without a real
/// filesystem watcher.
///
/// Given the file's *full current bytes*, the prior [`ReadCursor`], the file's
/// `key` and the shared [`SeqCounter`], return the newly-appeared lines (with
/// seqs assigned) and the updated cursor. The seq for each kept line comes
/// from `seqs.next(key)`, so it is per-path monotonic and **never reset**.
///
/// Rules (the monitor copy this used to mirror was deleted by CF1 — these are the only ones):
///
/// - read from `cursor.consumed`, but only consume **complete lines** — bytes
///   up to and including the last `\n` in the new region. A torn tail without
///   a trailing `\n` (the CLI caught mid-write) stays in the file: it is
///   neither emitted nor skipped over, and `consumed` stops right before it,
///   so the next event re-reads it once completed (emitting the half line would
///   lose the record for good after the JSON parse failure, and a torn multibyte
///   tail would decay into U+FFFD).
///   A final line that is complete JSON but never gets its `\n` (writer killed
///   between the two writes) is handed out once the session retires
///   ([`catch_up_session`]), never while the writer is alive;
/// - **truncation**: judged against the high-water mark
///   (`len < cursor.seen_len`), so a rewrite landing inside a pending torn-tail
///   window `[consumed, seen_len)` is still caught → start over from byte 0;
/// - on truncation the byte cursor resets; this pure core does not touch the
///   seq counter — the production caller ([`process_jsonl`]) restarts it right
///   after announcing the re-read (seq = line number in the file now);
/// - strip a leading UTF-8 BOM (`\u{feff}`) and skip blank lines;
/// - the returned `raw` is the original (untrimmed) line, exactly as
///   `watcher.rs` pushes `line` (not `trimmed`) into the batch.
///
/// 这是 **test-only** 的：两个生产调用点都走 [`read_new_lines_at`]。
///
/// 留着它不是为了兼容，而是因为它是那条等价性判据
/// (`the_chunked_entry_agrees_with_the_whole_file_entry_byte_for_byte`) 的一半：
/// 「分块读」与「整读」得出同样结果，这件事只有两条路都在才证得了。
/// 它今天的身份是参照实现；删了它，那条判据就只剩一条路、无从对拍。
#[cfg(test)]
pub fn read_new_lines(
    bytes: &[u8],
    cursor: ReadCursor,
    key: &str,
    seqs: &mut SeqCounter,
) -> (Vec<ReadLine>, ReadCursor) {
    let len = bytes.len() as u64;
    read_new_lines_at(bytes, 0, len, cursor, key, seqs)
}

/// 同上，但**文件长度是显式入参**，`chunk` 只需覆盖 `[chunk_start, file_len)`
///
/// # 为什么必须先有这个入口
///
/// 上面那个入口的契约是「给我**整个文件**的字节」，而它把 `bytes.len()` **当成文件长度**用 ——
/// 截断高水位判定 `len < cursor.seen_len` 整个压在这一点上。
/// ⇒ **直接给它喂一段「只有新字节」的切片会当场把它骗坏**：`len` 变成增量长度、必然小于
/// `seen_len`、于是每次都判「文件被截断」、`start` 归零、按 `INVARIANTS §25` 重发全部 seq。
/// **那不是慢，是行为错，比整读更糟。** 所以「改成 seek 只读新字节」这件事的第一步
/// 不是改调用点，是把「文件长度」从切片长度里摘出来。
///
/// # 调用方的义务（**违反即 panic，不静默**）
///
/// `chunk` 必须一直覆盖到 **EOF**：`chunk_start + chunk.len() == file_len`。
/// 少一截会让 torn-tail 判定把「还没读到的字节」误当成「写了一半」，
/// 于是游标停在半路且**再也不前进**（下一次又从同一处读起、又差同一截）。
/// ⚠ 这类错**无声且自洽** —— 所以这里用 `assert!` 而不是 `debug_assert!`。
pub(crate) fn read_new_lines_at(
    chunk: &[u8],
    chunk_start: u64,
    file_len: u64,
    cursor: ReadCursor,
    key: &str,
    seqs: &mut SeqCounter,
) -> (Vec<ReadLine>, ReadCursor) {
    let (lines, _, cursor) = scan_new_lines(chunk, chunk_start, file_len, cursor, key, seqs, true);
    (lines, cursor)
}

/// 同上，但**只数不建**。
///
/// `prime_file_cursor` 要的只有「有多少行」——它把每行单独 `to_string` 建成 `Vec<ReadLine>`，
/// 然后**只用了 `.len()`**（一条 `tracing::debug!`）。首次 prime 时「新增那一段」就是整份文件，
/// 于是一份 257 MB 的会话会被物化成另一份 257 MB 的 `String` 堆，用完即扔。
///
/// ⚠ 它与 [`read_new_lines_at`] **共用同一段扫描逻辑**（`scan_new_lines`），不是抄一份 ——
/// torn-tail 延后、`seen_len` 高水位、seq 推进这些语义抄一份迟早漂。
pub(crate) fn count_new_lines_at(
    chunk: &[u8],
    chunk_start: u64,
    file_len: u64,
    cursor: ReadCursor,
    key: &str,
    seqs: &mut SeqCounter,
) -> (usize, ReadCursor) {
    let (_, n, cursor) = scan_new_lines(chunk, chunk_start, file_len, cursor, key, seqs, false);
    (n, cursor)
}

fn scan_new_lines(
    chunk: &[u8],
    chunk_start: u64,
    file_len: u64,
    cursor: ReadCursor,
    key: &str,
    seqs: &mut SeqCounter,
    collect: bool,
) -> (Vec<ReadLine>, usize, ReadCursor) {
    assert_eq!(
        chunk_start + chunk.len() as u64,
        file_len,
        "read_new_lines_at: chunk 必须覆盖到 EOF（chunk_start {chunk_start} + len {} != file_len {file_len}）\n\
         少一截会让 torn-tail 判定把「还没读到的字节」误当成「写了一半」，游标就此永远停在半路。",
        chunk.len()
    );
    let len = file_len;
    // Truncation guard against the high-water mark (see ReadCursor docs).
    let truncated = len < cursor.seen_len;
    let start = if truncated { 0 } else { cursor.consumed };
    assert!(
        !truncated || chunk_start == 0,
        "read_new_lines_at: 判定为截断（file_len {len} < seen_len {}）时要从头重读，\n\
         但 chunk 从 {chunk_start} 起 —— 调用方必须在这种情况下整读。",
        cursor.seen_len
    );
    if truncated && len > 0 {
        // Truncation warn (INVARIANTS §25: re-reads hand out new seqs — must
        // leave a trace; silence made an old mis-folding bug near-impossible to
        // diagnose). len == 0 re-reads nothing, so stay quiet.
        tracing::warn!(
            "jsonl truncated (len {len} < seen_len {}), full re-read with new seqs: {key}",
            cursor.seen_len
        );
    }

    let mut out = Vec::new();
    let mut n_lines: usize = 0;
    let mut consumed: u64 = 0;
    if start < len {
        let slice = &chunk[(start - chunk_start) as usize..];
        // Only the region ending at the last '\n' is complete; a torn tail
        // (mid-write, possibly mid-multibyte) is deferred to the next event.
        let complete_end = slice.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        consumed = complete_end as u64;
        // **在原始字节上逐行切**（非先解码整段再 `.lines()`）——因为 `byte_offset` 必须是
        // 累计原始字节（计 `\r`、含 `\n`），而解码后串的字节位在非法 UTF-8（U+FFFD 替换
        // 3 字节换 1 字节）会漂。每行的原始内容单独 lossy 解码（残行已在 tail 外，故整行 multibyte 完整、安全）。
        let mut pos = 0usize; // 相对 slice 的原始字节游标
        while pos < complete_end {
            // 完整区内必有 '\n'（complete_end 到最后一个 '\n' 之后）。
            let nl = slice[pos..complete_end]
                .iter()
                .position(|&b| b == b'\n')
                .expect("complete region ends at a '\\n'");
            let content = &slice[pos..pos + nl]; // 行内容原始字节（不含 '\n'，可能尾随 '\r'）
            let line_end = pos + nl + 1; // 本行末尾（含 '\n'）在 slice 内的原始字节位
                                         // raw = 内容解码 + 剥尾随 '\r'（对齐手机端：raw 无 CRLF/无尾 \n；但 offset **计** `\r`）。
            let text = String::from_utf8_lossy(content);
            let raw = text.strip_suffix('\r').unwrap_or(&text);
            if super::lines::counts(content) {
                // Seq from the never-reset per-path counter. Blank lines do not
                // call `next`, so they do not consume a seq.
                // seq **必须照常推进**（哪怕不收集）——它是 per-path 单调且永不重置的，
                // 少推一次会让后续所有行的 seq 与整读那条路错开。
                let seq = seqs.next(key);
                n_lines += 1;
                if collect {
                    out.push(ReadLine {
                        seq,
                        raw: raw.to_string(),
                        byte_offset: start + line_end as u64,
                        start: start + pos as u64,
                    });
                }
            }
            pos = line_end;
        }
    }
    // `consumed` advances only past complete lines (from the possibly
    // truncation-reset `start`), never past a deferred torn tail; `seen_len`
    // records the full observed length so a later rewrite inside the torn-tail
    // window is still detected as truncation.
    (
        out,
        n_lines,
        ReadCursor {
            consumed: start + consumed,
            seen_len: len,
        },
    )
}

/// 游标旁记多少个字节的「末尾指纹」。
///
/// 它防的是**对不齐**：游标之前的内容被原地改写、长度变了（编辑器整份覆盖多了 / 少了几个字）⇒ 从旧偏移读会读到半行。
/// 任何改了前缀长度的改写都会让「游标之前那一截」整体平移 d 个字节；平移后仍逐字节相同，要求这一截以 d 为周期 ——
/// jsonl 每行尾巴上是 uuid / 时间戳（`"uuid":"…"` 36 个字 ＋ 引号），64 字节必然盖得住一整个，没有这种周期。
/// 取更多只是多读几个字节，取更少（< 36）就可能只落在行尾那几个常见的 `"}` 上。
/// ⚠ 买不到的（如实登记）：**长度一字不差**的原地改写（只改了已读过的几行里的同长字）⇒ 对得齐、后面照读，
///   那几行已经画出去的旧样子不会变（「看的，不是管的」）。
pub(crate) const TAIL_PROBE: u64 = crate::observe::skeleton::WITNESS;

/// 一次续读前看到的那一份。
enum Look {
    /// 盘上不在了（删了 / 改名走了）。
    Gone,
    /// 在，但这一趟开不了 / 核指纹那一下读不出（权限 · 出错）—— 静默跳过这一趟（游标不动）。读到一半出错的见 [`NewLines`]。
    Unreadable,
    /// 看过了、停在起读处：按块读到尾（[`NewLines`]）。
    Read(NewLines),
}

/// 只读新字节＋先认出「不在了 / 被截短 / 被原地改写」三形，**读之前**就判定，交回停在起读处的块读者
/// （[`NewLines`]，按块读到尾，不把那一截一次读进内存）。
///
/// - 截短：`metadata` 的长度 < 高水位 ⇒ 从 0 读、`reread = Truncated`、行号从 0 数。
/// - 续读：先读游标前 `k = min(TAIL_PROBE, consumed)` 字节与 `tail`（上一趟记下的）逐字节比；对不上 ⇒ 从 0 读、游标归零、
///   `reread = Rewritten`。`tail` 为 `None`（第一次读 / 刚丢过游标）⇒ 不核。
/// - ★ 这一趟看到的文件长度用「真读到多少」算（`metadata` 与读之间文件还在长；多读到的字节这一趟一起处理掉），见 [`NewLines::finish`]。
fn read_tail_from(path: &Path, cursor: ReadCursor, tail: Option<&[u8]>) -> Look {
    read_tail_in_blocks(path, cursor, tail, crate::common::append_read::READ_BLOCK)
}

/// [`read_tail_from`] 的本体（块多大是参数：判据拿小块验「按块扫 == 一整块扫」）。
fn read_tail_in_blocks(path: &Path, cursor: ReadCursor, tail: Option<&[u8]>, block: usize) -> Look {
    use std::io::{Read, Seek, SeekFrom};
    let meta_len = match Ro::metadata(path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Look::Gone,
        Err(_) => return Look::Unreadable,
    };
    let Ok(mut f) = Ro::open(path) else {
        return Look::Unreadable;
    };
    let from_zero = |f: RoFile, from: ReadCursor, why: RereadWhy| {
        Look::Read(NewLines::new(f, block, 0, Vec::new(), from, Some(why)))
    };
    if meta_len < cursor.seen_len {
        // 截短：从 0 起、行号从 0 数（读的那一下文件又长回去了也照样从 0：这一趟已经判定）。
        if meta_len > 0 {
            tracing::warn!(
                "jsonl truncated (len {meta_len} < seen_len {}), full re-read with new seqs: {}",
                cursor.seen_len,
                path.display()
            );
        }
        return from_zero(f, cursor, RereadWhy::Truncated);
    }
    let consumed = cursor.consumed.min(meta_len);
    let k = TAIL_PROBE.min(consumed);
    let mut probe = vec![0u8; k as usize];
    // 读不满（读的那一下文件缩了）也算读不出：下一趟按 `metadata` 长度判截短。
    let read = f
        .seek(SeekFrom::Start(consumed - k))
        .and_then(|_| f.read_exact(&mut probe));
    if read.is_err() {
        return Look::Unreadable;
    }
    if tail.is_some_and(|t| t != probe.as_slice()) {
        return match f.seek(SeekFrom::Start(0)) {
            Ok(_) => from_zero(f, ReadCursor::default(), RereadWhy::Rewritten),
            Err(_) => Look::Unreadable,
        };
    }
    if f.seek(SeekFrom::Start(cursor.consumed)).is_err() {
        return Look::Unreadable;
    }
    Look::Read(NewLines::new(
        f,
        block,
        cursor.consumed,
        probe,
        cursor,
        None,
    ))
}

/// 一趟续读：从起读处按块读到尾，每块止于一个 `\n`，交给同一段扫描（[`read_new_lines_at`]）出行；
/// 末尾没写完的那截不交（留给下一趟）。手里最多 ≈ 一块 ＋ 正在读的那一行。
struct NewLines {
    blocks: crate::common::append_read::Blocks<RoFile>,
    /// 下一块在文件里的起点（起读处 ＋ 已交出的块）。
    at: u64,
    /// 起读处。
    start: u64,
    /// 这一趟接着的游标（被改写 ⇒ 归零）。
    from: ReadCursor,
    /// 这一趟要从 0 重读、以及为什么（读之前就判定了）。
    reread: Option<RereadWhy>,
    /// 新游标之前那 `TAIL_PROBE` 字节（滚动着记；起读处之前那几字节打底）。
    tail: Vec<u8>,
    /// 读到一半出错了：这一趟停在已交出的最后一块之后。
    broke: bool,
}

impl NewLines {
    fn new(
        f: RoFile,
        block: usize,
        start: u64,
        tail: Vec<u8>,
        from: ReadCursor,
        reread: Option<RereadWhy>,
    ) -> Self {
        Self {
            blocks: crate::common::append_read::Blocks::new(f, block),
            at: start,
            start,
            from,
            reread,
            tail,
            broke: false,
        }
    }

    /// 下一块里的行（号从 `seqs` 接着发）；读到尾 / 读出错 ⇒ `None`。
    fn next(&mut self, key: &str, seqs: &mut SeqCounter) -> Option<Vec<ReadLine>> {
        let whole = match self.blocks.next() {
            Ok(Some(b)) => b,
            Ok(None) => return None,
            Err(_) => {
                self.broke = true;
                return None;
            }
        };
        let at = self.at;
        let end = at + whole.len() as u64;
        // 每块当一段「读到这里为止」的完整区扫：起点就是这块的起点、没有高水位 ⇒ 号 · 字节位与整段扫的逐个相同。
        let here = ReadCursor {
            consumed: at,
            seen_len: 0,
        };
        let (lines, _) = read_new_lines_at(&whole, at, end, here, key, seqs);
        let keep = TAIL_PROBE as usize;
        if whole.len() >= keep {
            self.tail.clear();
            self.tail.extend_from_slice(&whole[whole.len() - keep..]);
        } else {
            self.tail.extend_from_slice(&whole);
            let over = self.tail.len().saturating_sub(keep);
            self.tail.drain(..over);
        }
        self.at = end;
        Some(lines)
    }

    /// 读完：（新游标, 新游标之前那几个指纹字节）。`seen_len` ＝ 这一趟真读到的长度；比旧的高水位还短（读的那一下文件缩了 ·
    /// 读到一半出错）而这一趟不是从 0 读的 ⇒ 留旧的高水位：下一趟按截短从 0 重读并出声。
    fn finish(self) -> (ReadCursor, Vec<u8>) {
        let seen = self.start + self.blocks.read();
        let seen_len = if (seen < self.from.seen_len || self.broke) && self.reread.is_none() {
            seen.max(self.from.seen_len)
        } else {
            seen
        };
        (
            ReadCursor {
                consumed: self.at,
                seen_len,
            },
            self.tail,
        )
    }
}

/// 跟着一份记录往下读（一次性等待用）：与续读同一套读法 —— 只读新字节 · 截短 / 改写从 0 重读 · 残行等 `\n` · 不在了丢游标。
pub(crate) struct Follow {
    path: PathBuf,
    cursor: ReadCursor,
    tail: Vec<u8>,
    seqs: SeqCounter,
}

impl Follow {
    /// 从此刻最后一个完整行之后接着读（已有的行不交出）。
    pub(crate) fn from_end(path: &Path) -> Follow {
        let mut f = Follow {
            path: path.to_path_buf(),
            cursor: ReadCursor::default(),
            tail: Vec::new(),
            seqs: SeqCounter::new(),
        };
        f.more();
        f
    }

    /// 上一趟之后新长出来的完整行（原文）。不在 / 这一趟读不出 ⇒ 空。
    pub(crate) fn more(&mut self) -> Vec<String> {
        let tail = (!self.tail.is_empty()).then_some(self.tail.as_slice());
        match read_tail_from(&self.path, self.cursor, tail) {
            Look::Gone => {
                self.cursor = ReadCursor::default();
                self.tail.clear();
                Vec::new()
            }
            Look::Unreadable => Vec::new(),
            Look::Read(mut new) => {
                let mut out = Vec::new();
                while let Some(lines) = new.next("", &mut self.seqs) {
                    out.extend(lines.into_iter().map(|l| l.raw));
                }
                (self.cursor, self.tail) = new.finish();
                out
            }
        }
    }
}

/// 这份文件的游标、指纹一起丢（不在了 ⇒ 同名再出现从 0 读；那一趟当改写办：先出声、行号从 0 重数）。
fn forget_cursor(state: &mut ReaderState, key: &Path) {
    state.offsets.remove(key);
    state.tails.remove(key);
    state.rewinds.remove(key);
    state.branches.remove(key);
    state.later.remove(key);
}

/// 记录文件不见了那一句（`session_file_gone` 带它；两端照摆）。
pub fn gone_said() -> crate::common::cells::Words {
    crate::common::cells::Words(copy_core::copy_text("sessionState.recordFile.gone", &[]))
}

/// 记录文件被改短 / 改过、已从头重显那一句（`session_file_reread` 帧与 `history-tail` 回包都带它；两端照摆）。
pub fn reread_said(why: RereadWhy) -> crate::common::cells::Words {
    crate::common::cells::Words(match why {
        RereadWhy::Truncated => copy_core::copy_text("sessionState.recordFile.truncated", &[]),
        RereadWhy::Rewritten => copy_core::copy_text("sessionState.recordFile.rewritten", &[]),
    })
}

/// 「已从头重读」那一帧（判成从 0 重读那一趟 · 长回旧高水位那一趟 · 补读收尾那一下同一形）：行数照此刻。
fn send_reread(sink: &mut FrameSink, sid: &str, path: &str, why: RereadWhy, lines: u64) {
    sink.send(Frame::SessionFileReread(crate::wire::SessionFileReread {
        session_id: sid.to_string(),
        path: path.to_string(),
        why,
        lines,
        said: reread_said(why),
    }));
}

/// 还在等长回旧高水位的那一份就此收尾：交一帧快照（行数照此刻），之后照常出行。不在等的 ⇒ 什么都不做；
/// 这条会话还在预读（游标在那一趟手里、行数此刻说不准）⇒ 也不做：预读交回那一帧就是快照（[`primed`] 连这一格一起清）。
fn settle_rewind(path: &Path, sid: &str, state: &mut ReaderState, sink: &mut FrameSink) {
    if state.priming.contains_key(sid) {
        return;
    }
    let key = path_key(path);
    let Some((_, why)) = state.rewinds.remove(&key) else {
        return;
    };
    let lines = state.seqs.peek(&key.to_string_lossy());
    send_reread(sink, sid, &path.to_string_lossy(), why, lines);
}

/// Read a JSONL file incrementally and send a [`Frame::Line`] per new line. 回交出去几行（补读计数用）。
fn process_jsonl(path: &Path, state: &mut ReaderState, sink: &mut FrameSink) -> usize {
    let Some(session_id) = state.sid_of(path) else {
        return 0;
    };
    // Active-session filter: only stream sessions whose PID is alive.
    // Historical jsonl is never pulled.
    if !state.active_sids.contains(&session_id) {
        return 0;
    }
    // 预读还没交回：游标在那一趟手里，这一截等它交回时接着读（[`primed`]）⇒ 先宣告、读完之前一行都不出。
    if state.priming.contains_key(&session_id) {
        return 0;
    }
    let key = path_key(path);
    let key_str = key.to_string_lossy().into_owned();
    let prev_cursor = state.offsets.get(&key).copied().unwrap_or_default();
    let path_str = path.to_string_lossy().into_owned();
    // 只读新字节（截断 / 改写时 `read_tail_from` 判成从 0 读）；按块读、一块一块地出行，不把那一截一次读进内存。
    // 活会话的 jsonl 是「看的，不是管的」（之后文件管理器改得动它）：
    //   不在了 ⇒ 出声一次、丢游标（同名再出现从 0 读）；截短 / 原地改写 ⇒ 从 0 重读并出声。都不碰判活。
    let mut new = match read_tail_from(path, prev_cursor, state.tails.get(&key).map(Vec::as_slice))
    {
        Look::Gone => {
            forget_cursor(state, &key);
            if state.gone.insert(key) {
                sink.send(Frame::SessionFileGone(crate::wire::SessionFileGone {
                    session_id,
                    path: path_str,
                    said: gone_said(),
                }));
            }
            return 0;
        }
        Look::Unreadable => return 0,
        Look::Read(new) => new,
    };
    // 这一趟要从 0 重读 ⇒ 行号从 0 重数（seq ＝ 当前文件里的行号），读完出声。
    //   来路：`read_tail_from` 认出的截短 / 改写 · 删了之后同名又长出来（读的那一下文件又缩了的，下一趟按截短办，见 [`NewLines::finish`]）。
    let reappeared = state.gone.remove(&key);
    let reread = new
        .reread
        .or_else(|| reappeared.then_some(RereadWhy::Rewritten));
    if let Some(why) = reread {
        state.seqs.restart(&key_str);
        // 旧高水位：已经在等长回去的 ⇒ 取两者大的那一个（截短之后又被改写，要长回的还是最早看到的那个长度）。
        let was = state
            .rewinds
            .get(&key)
            .map_or(prev_cursor.seen_len, |&(hw, _)| {
                hw.max(prev_cursor.seen_len)
            });
        state.rewinds.insert(key.clone(), (was, why));
        // 从 0 重读那一趟本来就从头记链 ⇒ 冷开那一份不再等补齐（补齐交回时认不上这一份）。
        state.later.remove(&key);
    }
    // 从 0 重读 ⇒ 链从头记；上一次说过有主线外的 ⇒ 重读完这一趟一定再说一次（哪怕变成空）。
    let mut branch_changed = reread.is_some()
        && state
            .branches
            .remove(&key)
            .is_some_and(|c| !c.off().is_empty());
    // 从 0 重读那一趟、以及之后还没长回旧高水位的每一趟照读照数（行号 · 链 · 运行簿推进到此刻），一行都不上流：
    //   客户端收到出声那一帧照宣告那样从尾段取；截短再一截截写回原样时不逐行冲通道（出声一帧 ＋ 长回去那一帧快照）。
    let quiet = state.rewinds.contains_key(&key);
    let mut n = 0;
    let mut runs_changed = adopt_runs(state, &session_id, path);
    while let Some(lines) = new.next(&key_str, &mut state.seqs) {
        if !quiet {
            n += lines.len();
        }
        for line in lines {
            runs_changed |= send_line(&session_id, &path_str, line, state, sink, quiet);
        }
    }
    let (new_cursor, tail) = new.finish();
    state.tails.insert(key.clone(), tail);
    state.offsets.insert(key.clone(), new_cursor);
    // 记录长了 · 被改写 ⇒ 它此刻还在写（#43 心跳那一维）。
    if new_cursor.seen_len > prev_cursor.seen_len || reread.is_some() {
        heard_from(state, sink, &session_id, crate::common::time::now());
    }
    // 出声：判成从 0 重读的那一趟当场说一次；长回旧高水位那一趟再交一帧快照（当场就长过的只这一帧）。
    let back = match state.rewinds.get(&key) {
        Some(&(hw, why)) if new_cursor.seen_len >= hw => Some(why),
        _ => None,
    };
    if back.is_some() {
        state.rewinds.remove(&key);
    }
    if let Some(why) = reread.or(back) {
        send_reread(sink, &session_id, &path_str, why, state.seqs.peek(&key_str));
    }
    branch_changed |= settle_chain(state, path);
    if runs_changed {
        sink.send(state.runs_frame(&session_id));
    }
    if branch_changed {
        // 长回旧高水位那一趟也是一份快照 ⇒ 主线外清单同样整份交。
        send_branch(state, sink, &session_id, path, reread.or(back).is_some());
    }
    if n > 0 {
        note_said(&session_id, state, sink);
    }
    n
}

/// 这份主记录交给它那一家的子运行跟踪收（宣告 / 每次读到它时都说）。回：运行表变没变。
fn adopt_runs(state: &mut ReaderState, sid: &str, path: &Path) -> bool {
    match state.root_of(path) {
        Some(i) => state.roots[i].runs.adopt(sid, path),
        None => false,
    }
}

/// **流只发要看的会话**：这条流报了它此刻在看 `ask.sids`（整份换）、要其中哪几个的主线外清单（`ask.branch`，带上它手上各有什么）。
///
/// 刚进名单的会话（上一份名单里没有、这一份里有的；没报过 ＝ 全在流上，谁都不算刚进）：补一帧运行表，并回它的每份记录从第几行起上流 ——
/// 号取游标此刻的值：之前读过的那些没上流，之后读到的（含已落盘、还没读到的）都上流 ⇒ 客户端按骨架补 `[0, seq)`、接实时 `[seq, …)`，不重复也不漏。
/// 刚要起主线外清单的会话（这一次的 `branch` 里有、在看，上一次没有 —— 换了一条连接的头一次报都算）：照它手上那份只补缺的那一截
/// （[`FrameSink::branch_to`]）。不要清单的会话（`branch` 里没有）一帧清单都不收。
/// 在看的会话照读照数（行号与运行表、链索引都照常推进），只是那几种帧不上这条流（拦在 [`FrameSink::send`]）。
/// 手上留着的（`ask.kept`）里新报上来、账上没有的，答已结束（[`FrameSink::settle_kept`]）。
/// 名单是按连接的（`sub` ＝ 那条连接的号）：补发的帧只给它。预读还没交回的会话不补（读完那一帧之后照名单发，[`primed`]）、也不回续点（它的续点由 `session_primed` 给）。
fn watch_sessions(
    sub: u64,
    ask: crate::wire::WatchAsk,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) -> Vec<crate::wire::WatchFrom> {
    let Some((fresh, starting)) = take_ask(sub, ask, state, sink) else {
        return Vec::new();
    };
    sink.settle_kept(sub);
    let mut from = Vec::new();
    for sid in fresh {
        sink.send_to(sub, state.runs_frame(&sid));
        for p in paths_of(state, &sid) {
            from.push(crate::wire::WatchFrom {
                sid: sid.clone(),
                path: p.to_string_lossy().into_owned(),
                seq: state.seqs.peek(&p.to_string_lossy()),
            });
        }
    }
    branch_starting(sub, &starting, state, sink);
    from
}

/// 这条连接的名单换成 `ask`：回刚进名单的（上一份名单里没有、这一份里有的）与刚要起主线外清单的（排好序；预读没交回的不算刚进）。没这条连接 ⇒ `None`。
fn take_ask(
    sub: u64,
    ask: crate::wire::WatchAsk,
    state: &ReaderState,
    sink: &mut FrameSink,
) -> Option<(Vec<String>, Vec<String>)> {
    let next: HashSet<String> = ask.sids.into_iter().collect();
    let me = sink.subs.iter_mut().find(|s| s.id == sub)?;
    let fresh: Vec<String> = match &me.watching {
        None => Vec::new(),
        Some(old) => {
            let mut v: Vec<String> = next
                .difference(old)
                .filter(|s| !state.priming.contains_key(*s))
                .cloned()
                .collect();
            v.sort_unstable();
            v
        }
    };
    // 要清单的：只算在看的那几个（不在看的清单本来就不上流）。
    let held: HashMap<String, crate::wire::BranchHeld> = ask
        .branch
        .into_iter()
        .filter(|h| next.contains(&h.sid))
        .map(|h| (h.sid.clone(), h))
        .collect();
    let mut starting: Vec<String> = held
        .keys()
        .filter(|sid| !me.branching.contains(*sid))
        .cloned()
        .collect();
    starting.sort_unstable();
    me.branching = held.keys().cloned().collect();
    me.branch_held = held
        .into_iter()
        .filter(|(sid, _)| starting.contains(sid))
        .filter_map(|(_, h)| Some((h.path?, (h.at, h.sum?))))
        .collect();
    me.seen(&next);
    me.watching = Some(next);
    me.kept = ask.kept.into_iter().collect();
    me.kept_answered.retain(|sid| me.kept.contains(sid));
    Some((fresh, starting))
}

/// 这台上这个会话的每份记录（排好序）。
fn paths_of(state: &ReaderState, sid: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = state
        .offsets
        .keys()
        .filter(|k| state.sid_of(k).as_deref() == Some(sid))
        .cloned()
        .collect();
    v.sort();
    v
}

/// 刚要起清单的那几个：照它交回的手上那份只补缺的（预读没交回的读完那一帧之后再给，[`primed`]；冷开还在补齐的那一份补齐之后再给，[`branch_to`]）。
fn branch_starting(sub: u64, starting: &[String], state: &ReaderState, sink: &mut FrameSink) {
    for sid in starting.iter().filter(|s| !state.priming.contains_key(*s)) {
        for p in paths_of(state, sid) {
            branch_to(state, sink, sub, sid, &p);
        }
    }
}

/// 一条流连接接上来了：先给它一份这台此刻的样子（[`report_to`]），之后它与别的连接一样收每一帧。
/// attach 行带了名单 ⇒ 先照它定这条连接的名单，那一份里的运行表只发名单里的（同之后的每一帧）。
/// 主线外清单只给要了的连接、照它手上的只补缺的（`stream-watch` 带的 `branch`；attach 行不带），跟在那一份后面。
fn join(
    sub: Sub,
    watch: Option<crate::wire::WatchAsk>,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    let id = sub.id;
    sink.subs.push(sub);
    let starting = watch
        .and_then(|ask| take_ask(id, ask, state, sink))
        .map(|(_, starting)| starting)
        .unwrap_or_default();
    report_to(id, state, sink);
    branch_starting(id, &starting, state, sink);
}

/// 给一条连接一份这台此刻的样子（接上那一刻 · 拥塞丢过会话状态那一类帧之后就地重报，同一份）。
///
/// 那一份 ＝ 每个活会话一帧 `session_added`（宣告那一帧，脸 · 名字 · 记录路径换成现值；脸与推出去的同一处造，带状态一句，[`ReaderState::face_for_one`]）·
/// 已读完的再一帧 `session_primed`（`lines` ＝ 此刻已计完的行数：之后的行从这里接）· 有子运行的运行表 ·
/// 会话账本的那一份（可重连的 · 清单报完了没有）· 手上留着的（`kept`）里账上没有的答已结束（[`FrameSink::settle_kept`]）。
/// 运行表只发名单里的。**不重读记录**：预读整台只做一次（状态一句照扫描图那一层取）。
fn report_to(id: u64, state: &mut ReaderState, sink: &mut FrameSink) {
    let mut sids: Vec<String> = state.active_sids.iter().cloned().collect();
    sids.sort_unstable();
    for sid in sids {
        let Some(Added {
            wire: mut added, ..
        }) = state.added.get(&sid).cloned()
        else {
            continue;
        };
        if let Some(e) = state.bound(&sid) {
            // 脸与推出去的那一张同一处造（带状态一句）：预读交回之后才接上的连接，那一句之后不一定再推。
            added.face = state.face_for_one(&sid);
            added.name_face = crate::history::search_rules::name_face(&e.facts);
            if e.path.is_some() {
                added.path.clone_from(&e.path);
            }
        }
        let path = added.path.clone();
        sink.send_to(id, Frame::SessionAdded(added));
        if state.priming.contains_key(&sid) {
            continue;
        }
        sink.send_to(
            id,
            Frame::SessionPrimed(crate::wire::SessionPrimed {
                sid: sid.clone(),
                lines: path
                    .as_ref()
                    .map(|p| state.seqs.peek(&path_key(Path::new(p)).to_string_lossy())),
                path,
            }),
        );
        if state.book.has_runs(&sid) {
            sink.send_wanted(id, state.runs_frame(&sid));
        }
    }
    for f in sink
        .ledger
        .as_ref()
        .map(|l| l.snapshot())
        .unwrap_or_default()
    {
        sink.send_to(id, f);
    }
    // 这条连接此刻的未读（挤丢过的那一帧补得回来；刚接上的连接还没有）。
    let unread = sink
        .subs
        .iter()
        .find(|s| s.id == id)
        .map(Sub::unread_now)
        .unwrap_or_default();
    for f in unread {
        sink.send_to(id, f);
    }
    sink.settle_kept(id);
}

/// 拥塞丢过行以外的帧、`overflow` 已推出去的那几条连接：各在原连接上就地重报一次 —— 此刻的样子（[`report_to`]，
/// 手上留着的全部重答：丢的可能正是那一帧）· 丢了的 `changed` 各再发一帧（不带体，客户端照常重问）·
/// 丢过一帧的主线外清单给整份。重报时又堵 ⇒ 下一次照样 `overflow` ＋ 重报，通了就停。
fn report_owed(state: &mut ReaderState, sink: &mut FrameSink) {
    for id in sink.take_realign() {
        let Some(s) = sink.subs.iter_mut().find(|s| s.id == id) else {
            continue;
        };
        s.kept_answered.clear();
        let mut changed: Vec<(Topic, Option<String>)> = s.changed_lost.drain().collect();
        changed.sort_by(|a, b| (a.0.name(), &a.1).cmp(&(b.0.name(), &b.1)));
        let mut stale: Vec<(String, PathBuf)> = s
            .branching
            .iter()
            .flat_map(|sid| {
                paths_of(state, sid)
                    .into_iter()
                    .map(move |p| (sid.clone(), p))
            })
            .filter(|(_, p)| s.branch_stale.contains(&*p.to_string_lossy()))
            .collect();
        stale.sort();
        report_to(id, state, sink);
        // 丢掉的那一帧只补报「这一样变过」（不带 `rev` 与体，客户端重问）。
        for c in changed
            .into_iter()
            .filter_map(|(t, k)| crate::wire::bare_changed(t, k))
        {
            sink.send_to(id, Frame::changed(c));
        }
        for (sid, p) in stale {
            branch_to(state, sink, id, &sid, &p);
        }
    }
}

/// 这份记录的主线外清单变了 ⇒ 发变了的那一截（`whole` ⇒ 从头整份：从 0 重读 · 读完那一刻）。
/// 从上一次发起清单前几条没动由链索引记着（[`crate::agents::mainline::Chain::take_kept`]）；丢过它一帧的连接拿整份（[`FrameSink::branch`]）。
fn send_branch(state: &mut ReaderState, sink: &mut FrameSink, sid: &str, path: &Path, whole: bool) {
    let (off, runs, kept) = match state.branches.get_mut(&path_key(path)) {
        Some(c) => {
            let kept = c.take_kept();
            let kept = crate::wire::run_head(c.runs(), kept);
            (c.off(), c.runs(), if whole { 0 } else { kept })
        }
        None => (&[][..], &[][..], 0),
    };
    sink.branch(sid, &path.to_string_lossy(), (off, runs), kept);
}

/// 给一条连接这份记录此刻的主线外清单（它刚要起这份清单：照它交回的手上那份只补缺的）。
fn branch_to(state: &ReaderState, sink: &mut FrameSink, id: u64, sid: &str, path: &Path) {
    // 冷开还在补齐：链整份才定，不拿空清单冒充「全在主线上」（补齐时整份发，[`filled`]）。
    if state.later.contains_key(&path_key(path)) {
        return;
    }
    let list = state
        .branches
        .get(&path_key(path))
        .map_or((&[][..], &[][..]), |c| (c.off(), c.runs()));
    sink.branch_to(id, sid, &path.to_string_lossy(), list);
}

/// 一份主线外清单：那几条的 `id` ＋ 分好的段（[`crate::agents::mainline::Chain::runs`]）。
type BranchList<'a> = (&'a [String], &'a [std::ops::Range<usize>]);

/// 一行记进这份记录的链索引（这一家有链才记）；不算 —— 这一趟读的行都记完了由 [`settle_chain`] 算一次。
fn feed_chain(state: &mut ReaderState, path: &Path, line: &crate::agents::Line<'_>) {
    let Some(fact) = state
        .root_of(path)
        .and_then(|i| state.roots[i].face.chain)
        .and_then(|c| c(line))
    else {
        return;
    };
    let key = path_key(path);
    // 冷开那一份还在补齐：先攒着，整份扫出的链交回时接上（[`filled`]）。
    if let Some(later) = state.later.get_mut(&key) {
        later.push(fact);
        return;
    }
    state.branches.entry(key).or_default().load(fact);
}

/// 这份记录的链索引把记下的一次算掉；回：主线外清单变没变。一趟读进多少行都只算这一次（逐行算是平方：hot1）。
fn settle_chain(state: &mut ReaderState, path: &Path) -> bool {
    state
        .branches
        .get_mut(&path_key(path))
        .is_some_and(crate::agents::mainline::Chain::settle)
}

/// 这条会话的记录路径定下来了 / 换了一份（读到的这一行不在客户端手里那份上）⇒ 记下，发一帧 `session_status` 带上它（活动那几格照记着的带全）。
fn note_path(session_id: &str, path_str: &str, state: &mut ReaderState, sink: &mut FrameSink) {
    let mut moved = false;
    for e in state.sessions.values_mut().filter(|e| e.sid == session_id) {
        if e.path.as_deref() != Some(path_str) {
            e.path = Some(path_str.to_string());
            moved = true;
        }
    }
    if moved {
        send_face(state, sink, session_id, true);
    }
}

/// 一行交出去：`Line` 帧。增量读与写端死后收尾（[`catch_up_session`]）共用这一份。
///
/// 这一行在渲染模型里是什么，问它所在那一根（watcher 手里的那一根）那一家的记录解释面；
/// 本函数只搬。解析不出 ⇒ 帧照发（占号）、不带成品。对账键与派出链接记进运行簿，链事实记进链索引（不算：调用方读完这一趟再 `settle_chain`）。回：运行表变没变。
/// `quiet` ⇒ 只记账（链 · 运行簿 · 此刻在干什么），不出行帧（从 0 重读那一趟）。
fn send_line(
    session_id: &str,
    path_str: &str,
    line: ReadLine,
    state: &mut ReaderState,
    sink: &mut FrameSink,
    quiet: bool,
) -> bool {
    // 一行只从文本解一次（瓶颈 #8）：成品 · 链事实 · 运行簿 · 此刻在干什么都吃这一份；
    //   这一路几问都要整行 ⇒ 先解好（只要几格的那几问从这一份里取，不再各自解文本）。
    //   哪一家照手里那一根（与记录面 · 交额度的那一家同一个来源，不另照路径认）；不在手里哪一根下 ⇒ 不问哪一家。
    let root = state.root_of(Path::new(path_str));
    let face = root.map(|i| state.roots[i].face);
    let parsed = crate::agents::Line::whole(face.as_ref(), &line.raw, line.start);
    feed_chain(state, Path::new(path_str), &parsed);
    let rec = root
        .map(|i| state.roots[i].runs.main_record(session_id, &parsed))
        .unwrap_or_default();
    // 子运行的记录（适配层 `run_of` 答得出）不说主运行此刻在干什么。
    let activity = face
        .and_then(|f| f.activity)
        .and_then(|f| f(&parsed))
        .filter(|_| !rec.in_run);
    if quiet {
        if let Some(a) = activity {
            note_activity(session_id, a, state, sink);
        }
        return rec.changed;
    }
    let translated = face.and_then(|f| (f.parse)(&parsed).ok().flatten());
    // 冷开还在补齐：名字随补齐那一趟交（整份里的第一句），这期间读到的一句不是第一句。
    if let Some(body) = translated
        .as_ref()
        .and_then(|t| t.record.as_ref())
        .map(|r| &r.rec.body)
        .filter(|_| !state.filling.contains_key(session_id))
    {
        let forked = || {
            parsed
                .value()
                .zip(face.as_ref())
                .and_then(|(v, f)| f.beat(v))
                .is_some_and(|b| b.forked_from.is_some())
        };
        note_name(session_id, body, &forked, state, sink);
    }
    note_path(session_id, path_str, state, sink);
    let (mut record, cwd, quota_said, reads) = match translated {
        Some(t) => (t.record, t.cwd, t.quota_said, t.unsent.reads),
        None => (None, None, None, Default::default()),
    };
    // 这一行自报了额度 ⇒ 当场交上层认号进账（不等会话停）；没接上层那一手（夹具）⇒ 不交。
    if let (Some(windows), Some(i), Some((r, own))) = (quota_said, root, state.launch.as_ref()) {
        (r.quota_said)(own, state.roots[i].kind, Path::new(path_str), windows);
    }
    // 人说的一句 ⇒ 交会话输入队认已送进的那一条（送进终端之后，记录里认出它才离队；认法住队旁）。子运行里的不算这条会话的。
    if let Some((speech, at)) = record
        .as_ref()
        .filter(|_| !rec.in_run)
        .and_then(|r| human_said(&r.rec))
    {
        crate::history::session_queue::heard_line(session_id, &speech, at);
    }
    // 一步用时：这一行的调用记下、这一行的结果配上那条调用的时刻，连那一句一起写（[`crate::observe::recognize::step_clock::said`]）。
    if let Some(r) = record.as_mut() {
        let clock = state.clocks.entry(session_id.to_string()).or_default();
        clock.note(&r.rec);
        clock.time(&mut r.rec, &reads);
    }
    // 开着的插件给这一行附的格（扩展点 `record_cells` 实时那一口）：没接上层那一手（夹具）⇒ 不问。
    let cells = match (record.as_ref(), state.launch.as_ref()) {
        (Some(r), Some((reactions, _))) => (reactions.record_cells)(session_id, &r.rec),
        _ => Vec::new(),
    };

    sink.send(Frame::Line(crate::wire::Line {
        session_id: session_id.to_string(),
        path: path_str.to_string(),
        seq: line.seq,
        record,
        cwd,
        byte_offset: line.byte_offset, // 累计原始字节 ＝ 下一行的起点
        rid: rec.rid,
        cells,
    }));
    // 这一行说此刻进到哪一态（没有进程状态文件的那一家，适配层照记录事件翻）⇒ 变了才发一帧 `session_status`。
    if let Some(a) = activity {
        note_activity(session_id, a, state, sink);
    }
    rec.changed
}

/// 一条记录是人说的（人打的字 · 斜杠命令 · `!` 命令）、带得出时刻 ⇒（那一句, 那一刻的毫秒）；别的 ⇒ `None`。
fn human_said(r: &crate::agents::record::Record) -> Option<(String, i64)> {
    use crate::agents::UserTextExt as _;
    let crate::agents::record::Body::Said { who, .. } = &r.body else {
        return None;
    };
    if !r.human {
        return None;
    }
    let at =
        r.at.as_deref()
            .and_then(crate::common::time::parse_iso8601_ms)?;
    Some((who.speech()?, at))
}

/// 一批记录行读完（或预读交回）：这条活会话的状态一句与上一次造进脸里的不一样了 ⇒ 一帧 `session_status`（带全，与别的几路同一形）。
/// 比的是定格的字 · 会走的那一截（字与起点）· 悬停句，不比时长：一步一换至多一帧，不比行帧密。不活 ⇒ 不发。
fn note_said(sid: &str, state: &ReaderState, sink: &mut FrameSink) {
    let said = |s: &ReaderState| s.said.borrow().get(sid).cloned().flatten();
    let before = said(state);
    let Some(face) = face_now(state, sid) else {
        return;
    };
    if said(state) == before {
        return;
    }
    tell(state, sink, sid, face, true);
}

/// 记录说这条会话此刻进到 `a` 这一态 ⇒ 记账；真变了 ⇒ 一帧 `session_status`（带全，与进程状态文件那一路同一形）。
/// 只记在开着写的那份记录认出来的那几份上（没有 pidfile 的那一家，起始时刻记成此刻）：有 pidfile 的那一份，那一态与起始时刻只由 pidfile 写
/// （同活会话表读的那一份）。
fn note_activity(
    sid: &str,
    a: crate::agents::SessionActivity,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    let held: Vec<PathBuf> = state
        .sessions
        .iter()
        .filter(|(k, e)| e.sid == sid && state.root_of(k).is_some())
        .map(|(k, _)| k.clone())
        .collect();
    // 冷开还在补齐、记录说了一态 ⇒ 不再「读记录中」（补齐之前实时读到的那一行就是最新的）。
    let mut changed = state.filling.contains_key(sid) && state.reading.remove(sid);
    for k in &held {
        let Some(e) = state.sessions.get_mut(k) else {
            continue;
        };
        if e.activity != Some(a) {
            e.activity = Some(a);
            e.since = Some(crate::common::time::now_ms());
            changed = true;
        }
    }
    if changed {
        send_face(state, sink, sid, true);
    }
}

/// 读到的一条记录若改了叫这条会话什么（判法住 [`crate::history::search_rules::heard`]）⇒ 记账；名字真变了 ⇒ 一帧 `session_status`（带全）。
/// 子运行的记录也经这里：子运行里的人话不是这条会话的第一句 —— 它们的记录在子运行自己的文件里、sid 认不到这条会话的账上。
/// 还没读到第一句时，`forked` 问这一行说没说是分叉来的（分叉来的记录头几条就写着；读到第一句之后不再问，省得每行解一拍）。
fn note_name(
    sid: &str,
    body: &crate::agents::record::Body,
    forked: &dyn Fn() -> bool,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    state.renamed(
        sid,
        |f| {
            let probe = !f.forked && f.first.is_empty();
            let mut changed = crate::history::search_rules::heard(f, body);
            if probe && forked() {
                f.forked = true;
                changed = true;
            }
            changed
        },
        sink,
    );
}

/// **从游标补读这个会话的 jsonl**（与文件事件同一个 [`process_jsonl`]，不另写一条路）。
///
/// `writer_dead`（只由会话退休那一刻传真）⇒ 补读完之后，游标之后那截没 `\n` 收尾、但本身是**一整个 JSON 对象**的残行
/// 当一行交出去：写端写完 JSON、没来得及写 `\n` 就被杀，这一行从此不会再有文件事件。活着的写端照旧等 `\n`。
/// 这一行**不推进游标、不占计数器**：同一文件日后被续写时，残行与新字节拼成的那一行仍是这个号（冷读的行号空间里它也是
/// 这个号），前端按 seq 去重吸收；冷读（`lines::counts` 口径）不数这截残行 —— 会话已死、没人再写，差的只是它自己。
/// 退休之前先补读还有一层用处：pidfd 可能比文件事件先到，死前最后几行的文件事件可能在退休之后才到、被判活过滤挡掉。
/// 回补读出几行（`resync` 应答的 `caught_up`；不数收尾残行 —— `resync` 那一路写端活着、不收尾）。
fn catch_up_session(
    sid: &str,
    writer_dead: bool,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) -> usize {
    let mine: Vec<PathBuf> = state
        .offsets
        .keys()
        .filter(|k| state.sid_of(k).as_deref() == Some(sid))
        .cloned()
        .collect();
    let mut n = 0;
    for path in mine {
        n += process_jsonl(&path, state, sink);
        // 截短之后一直没长回旧高水位的：补读这一下收尾、交快照（之后的行照常上流）。
        settle_rewind(&path, sid, state, sink);
        if writer_dead {
            flush_final_line(&path, sid, state, sink);
        }
    }
    n
}

/// [`catch_up_session`] 的收尾那一半：`[consumed, EOF)` 是一整个 JSON 对象 ⇒ 交出去（号 = 计数器现值，不推进）。
fn flush_final_line(path: &Path, sid: &str, state: &mut ReaderState, sink: &mut FrameSink) {
    use std::io::{Seek, SeekFrom};
    let key = path_key(path);
    let Some(cursor) = state.offsets.get(&key).copied() else {
        return;
    };
    // 按块读：读出一整块（有 `\n`）就不往下读了 —— 只剩一截半行时才真读到尾。
    let Ok(mut f) = Ro::open(path) else {
        return;
    };
    if f.seek(SeekFrom::Start(cursor.consumed)).is_err() {
        return;
    }
    let mut blocks =
        crate::common::append_read::Blocks::new(f, crate::common::append_read::READ_BLOCK);
    if !matches!(blocks.next(), Ok(None)) {
        return; // 读不动 / 还有完整行没消费（补读那一步没读动）⇒ 不猜
    }
    let rest = blocks.rest();
    let text = String::from_utf8_lossy(&rest);
    let raw = text.trim_start_matches('\u{feff}').trim_end_matches('\r');
    if !raw.trim_start().starts_with('{')
        || serde_json::from_str::<serde::de::IgnoredAny>(raw).is_err()
    {
        return; // 半行 / 空白 / 不是对象 ⇒ 永不误发
    }
    let key_str = key.to_string_lossy().into_owned();
    let line = ReadLine {
        seq: state.seqs.peek(&key_str),
        raw: raw.to_string(),
        byte_offset: cursor.consumed + rest.len() as u64,
        start: cursor.consumed,
    };
    let runs_changed = send_line(sid, &path.to_string_lossy(), line, state, sink, false);
    let branch_changed = settle_chain(state, path);
    if runs_changed {
        sink.send(state.runs_frame(sid));
    }
    if branch_changed {
        send_branch(state, sink, sid, path, false);
    }
}

/// ★★ `<claude_dir>/sessions/` **换了 inode 或刚出现**，重新挂上并重扫。
///
/// # 为什么必须有这一步（九拍排除链的终点）
///
/// inotify 的 watch 绑在 **inode** 上。`rm -rf sessions && mkdir sessions` 之后是另一个
/// inode，旧 watch 还挂在已删的那个上 ⇒ **新目录里发生什么都听不见，且没有任何错误**。
/// 症状是后端「活着、不吭声」—— 08-13 离线对照实测：
///
/// | 组 | 帧 |
/// |---|---|
/// | 控制（不动 `sessions/`） | `hello · line · session_added · session_left · tmux_sessions×2` |
/// | **删掉再建** | **`hello · tmux_sessions`** |
///
/// 下面那一行**与 `#60` 全链台架量到的 app 路径签名逐字相同**，而台架自己在 backend
/// 已经开始盯之后跑了 `rm -rf -- "$CLAUDE_DIR/sessions"`（`graylight-suite.sh`）。
///
/// # 为什么重挂之后**必须重扫**
///
/// 「重建目录」与「往里写第一个文件」之间有窗口期：那次写发生在我们挂上之前的话，
/// 事件永远不会来。⇒ 挂上就把当下的 pidfile 全过一遍（`process_session_added` 幂等：
/// 同 sid 重复宣告会被 `active_sids` 挡掉）。
///
/// # 射程（如实写）
///
/// 这修的是**「盯着的目录被换掉/还没出现」**这一族。它是 `#60` 台架九拍拿不到读数的原因，
/// **但「它是否也是 `#60` 本身的根因」要等台架跑出第一份可信读数才能说** —— 见 `P0b §1c`：
/// 不拿到可信读数不写根因。
fn rewatch_sessions(
    fs_watch: &mut impl notify::Watcher,
    sessions: &Path,
    watched: &mut bool,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    if !sessions.is_dir() {
        // 目录没了：把记账翻回去，等它回来时再挂（**不再是「永不重试」**）。
        if *watched {
            tracing::info!(
                "sessions 目录消失了 {} —— 解除记账，等它回来再挂",
                sessions.display()
            );
            fs_watch.unwatch(sessions).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
            *watched = false;
        }
        return;
    }
    // 目录在。**无条件先 unwatch 再 watch**：我们分辨不出「同一个 inode 的普通事件」与
    // 「换了 inode」——而重挂同一个 inode 是无害的（notify 幂等），漏挂新 inode 是致命的。
    // ⇒ 宁可多挂一次。`unwatch` 在没挂过时会报错，忽略它。
    fs_watch.unwatch(sessions).discard(Why::Reap); // 撤旧 inode 上的 watch：目录被删 / 换过 inode 时 unwatch 本来就会失败
    match fs_watch.watch(sessions, RecursiveMode::NonRecursive) {
        Ok(()) => {
            if !*watched {
                tracing::info!("sessions 目录已（重新）挂上 watch: {}", sessions.display());
            }
            *watched = true;
            // 重扫：补上「重建 → 挂上」之间那段窗口期里写进去的东西。
            for entry in crate::platform::fs::walk(sessions)
                .into_iter()
                .filter_map(Result::ok)
            {
                let p = entry.path();
                if is_session_json(p) {
                    process_session_added(p, state, sink);
                }
            }
        }
        Err(e) => {
            *watched = false;
            tracing::warn!(
                "重挂 sessions watch 失败 {}: {e}（下次事件再试）",
                sessions.display()
            );
        }
    }
}

/// A `sessions/<PID>.json` appeared (or was already present): read it, extract
/// `sessionId`, cache PID→sid, emit [`Frame::SessionAdded`].
///
/// Idempotent: if we already cached the same sid for this path, skip the emit
/// so a modify event does not re-announce an existing session.
/// 回真 = 这一次真往 tmux 里写了身份标签（首次宣告或对账纠正）。
fn process_session_added(path: &Path, state: &mut ReaderState, sink: &mut FrameSink) -> bool {
    // 盘上这份 pidfile 被读了一回（事件 · 后建目录挂上时的重扫 · 起步初扫 · 对齐都经这里）⇒ 活会话表照盘上重造。
    state.table_dirty = true;
    let key = path_key(path);
    // pidfile 只读一次、读法只活会话表那一处（pid 是文件名；status diff 与后面的宣告帧共用这一份）。
    let Some((pid, fact)) = state
        .pidfile_home(path)
        .and_then(|h| crate::history::live_table::read_pidfile(h, path))
    else {
        return false;
    };
    let Some(sid) = fact.sid.clone() else {
        return false;
    };
    // 判活只有活会话表那一个判活口（`history::live_table::author_check`：身份证据 · 时刻 · cmdline 三态），每读到一次 pidfile 判一次：
    // `/proc/<pid>` 在还不够 —— 陈旧的 pidfile（强杀 · tmux server 被杀 · 断电，没人清 sessions/）加上被长命进程复用的 PID，
    // 会把整条死会话当活的推出来，而且 #34 的基线是从冒名者身上取的、永远自愈不了。
    // #34：pid 看守的基线就用判决刚看过的那个启动时刻 —— 不再读一次 /proc，判决与基线之间没有空窗。
    let start = match crate::history::live_table::author_check(
        fact.kind,
        pid,
        fact.proc_start,
        path,
    ) {
        Ok(ticks) => ticks,
        Err(reason) => {
            tracing::warn!(
                "stale sessions json ignored ({reason}): {} pid {pid} is not the process that wrote it",
                path.display()
            );
            // 在账上的那一份同一判摘下（不等对账）。
            if state.sessions.contains_key(&key) {
                process_session_removed(path, state, sink);
            }
            return false;
        }
    };
    // 工作目录是这台家里不出会话的那个目录 ⇒ 不成 tab —— 判据与历史页同一处。
    if fact
        .cwd
        .as_deref()
        .is_some_and(crate::history::listing::hidden_cwd)
    {
        return false;
    }
    // 一次性会话（适配层判，`ProcFact::once`：非交互入口起的，跑完一问就走）不是会话列表里的一条：不宣告、不进账、不打标、不挂看守；
    // 这份 pidfile 上面已标脏，活会话表照样有它（认一次性的那几处问活会话表）。
    if fact.once {
        return false;
    }
    // 后台会话（适配层判，`ProcFact::background`）照宣告，帧带 `background: true`；成不成 tab 由客户端按这一格定。
    let background = fact.background;
    // Idempotent: a modify of an already-tracked session re-announces
    // nothing —— 但「在干什么 / 在等什么」变了要发 session_status 帧
    // （远端红绿灯的唯一数据源；CC 仅在状态转换时重写 pidfile，天然稀疏）。
    if state.sessions.get(&key).map(|e| e.sid.as_str()) == Some(sid.as_str()) {
        let new_status = fact.status_word.clone();
        let before = state.heard(&sid);
        let entry = state.sessions.get_mut(&key).expect("just checked");
        // 状态文件重写过（修改时刻往后挪了）⇒ 听见它了（重扫读到同一份不算）。
        let rewrote = Ro::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .filter(|t| *t > entry.beat);
        if let Some(t) = rewrote {
            entry.beat = t;
            entry.frozen = false;
        }
        let status_changed = entry.status != new_status;
        // 每次重写都跟上那一家写的时刻（与活会话表读同一份；状态字没变也可能重写了时刻）。
        entry.since = fact.status_since_ms;
        entry.attachable = fact.attachable;
        entry.held = Held::Pidfile {
            kind: fact.kind,
            recorded: fact.proc_start,
        };
        if status_changed {
            entry.status = new_status;
            entry.activity = fact.activity;
        }
        // pidfile 重写（sid 没变）顺手认一次身份：外部改掉的 `@ccm_sid` 在这里被纠正，
        // 便条也再认一次（Windows 上起好进程才写便条，可能晚于第一次宣告），容器跟上。
        let t = identify(state, pid, &sid, Arm::Any, true).unwrap_or_default();
        let rehoused = rehouse(state, sink, pid, &sid, t.container);
        // 一次认定一帧（哪一份改写都一样：那一态照每一份一起判，容器只跟认定的那个进程，[`rehouse`]）：状态字 · 容器 ·
        // 接进去有没有意义变了 ⇒ 只推这一帧，记录路径没变不上线；都没变（只是回来了 · 那一态的时刻挪过了钩子事件）⇒ 脸上那一态真变了才推。
        if status_changed || rehoused || state.heard(&sid) != before {
            send_face(state, sink, &sid, false);
        }
        return t.wrote;
    }
    // 同 pidfile 原地换 sid（/clear 等重写 sessionId）——旧 sid
    // 必须走 removed 路径：直接 insert 覆盖 entry 的话，旧 sid 既不清
    // active_sids 也永不发离开那一帧、还被挤出活性 poll 遍历 → 假 live 到断连。
    // 引用计数感知：其它 pidfile 仍持旧 sid 时只解绑本 entry、不发帧。
    if let Some(old) = state.sessions.remove(&key) {
        // ★ S0：**同 pidfile 原地换 sid** —— 旧 sid 不是死了，是被顶替了。
        // monitor 若不知道这点，就会去查自己那份会陈旧的 tmux 快照、把它判成灰点。
        let_go(&old, Some(sid.as_str()), state, sink);
    }
    announce(
        key,
        Announce {
            pid,
            start,
            sid,
            kind: fact.kind,
            held: Held::Pidfile {
                kind: fact.kind,
                recorded: fact.proc_start,
            },
            background,
            // E73：pidfile 的 `attachable`。**只认真正的布尔**（适配层翻好的）—— 缺席 = true = 照旧，
            // 宁可少一次门控也不要把一个拼错的值当成"不可 attach"。
            attachable: fact.attachable,
            cwd: fact.cwd,
            name: fact.name,
            status: fact.status_word,
            activity: fact.activity,
            since: fact.status_since_ms,
        },
        state,
        sink,
    )
}

/// 一条活会话宣告的那一份，后端自己用的：线上那一帧 ＋ pidfile 说接进去有没有意义（`Some(false)` ⇒ 没有；造脸用，不上线）。
#[derive(Debug, Clone)]
struct Added {
    wire: crate::wire::SessionAdded,
    attachable: Option<bool>,
    /// 这条会话是哪一家（宣告那一刻认的；改认时照它给新进程判号，[`follows`]）。
    kind: &'static str,
}

/// 一条会话的宣告要的事实（判活那一路各自读出来的；之后的事都走 [`announce`] 这一份）。
struct Announce {
    pid: u32,
    /// 那个进程的启动时刻（挂 pidfd 看守时挡 PID 复用）。
    start: Option<u64>,
    sid: String,
    /// 这条会话是哪一家的（线上 `agent_kind`）。
    kind: &'static str,
    /// 凭什么认它活着（记进账上那一份）。
    held: Held,
    background: bool,
    attachable: Option<bool>,
    cwd: Option<String>,
    name: Option<String>,
    status: Option<String>,
    activity: Option<crate::agents::SessionActivity>,
    /// `activity` 从何时起（pidfile 的 `statusUpdatedAt`；没有 ⇒ `None`）。
    since: Option<u64>,
}

/// 记一条活会话 ＋ 宣告它（判活那一路已经认定它活着）：记账 · 打标 · 挂 pidfd 看守 · 找它的记录 · `session_added` · 已有的行 / 运行表 / 主线外清单。
/// `key` 是判活那一路认它的那份文件（pidfile，或开着写的那份记录）。同一个 sid 已经宣告过 ⇒ 只记账、打标、挂看守。回真 = 这一次真往 tmux 里写了身份标签。
fn announce(key: PathBuf, a: Announce, state: &mut ReaderState, sink: &mut FrameSink) -> bool {
    let Announce {
        pid, start, sid, ..
    } = a;
    // 认这条会话照哪一份注册表（项目目录 · 读不读记录两处同一份）：watcher 不往下传注册表，生产那一份只在这里取。
    let registry = crate::agents::REGISTRY;
    // P2：`key` 下面被 insert 消耗掉，先留一份给 pidfd 看守用。
    let key_for_watch = key.clone();
    // 先定位该 sid 的记录（帧要带 path 供 monitor 旁路快照；mtime 降序，first=当前活跃文件。
    // 会话刚起还没写首行时为空 → path=None，此时无历史可拉，后续行天然从 tail 全量到达）。项目目录也从它来，没有记录 ⇒ cwd。
    // 认新会话那一道闸（pidfile · 开着写的记录两路都经这里）：这个 sid 的记录全是那一家答得出父的子运行记录（[`ReaderState::child_record`]）⇒
    // 不是会话、不宣告（它由父会话的运行跟踪收，[`adopt_runs`]），记下免得再问（[`ReaderState::child_runs`]）。
    // 开头那一行还没到齐的记录说不出它是不是子运行（那一家的 `owner` 读不出父 ≠ 不是子运行）⇒ 此刻先不判、不宣告，
    // 等它开头那一行到齐那一下再判（[`ReaderState::head_wait`]）。
    let jsonls = sid_jsonls(state, &sid);
    let unlanded: Vec<PathBuf> = jsonls
        .iter()
        .filter(|p| !head_landed(p))
        .map(|p| path_key(p))
        .collect();
    if !unlanded.is_empty() {
        for p in unlanded {
            state.head_wait.insert(p, key.clone());
        }
        return false;
    }
    if !jsonls.is_empty() && jsonls.iter().all(|p| state.child_record(p)) {
        state.child_runs.extend(jsonls.iter().map(|p| path_key(p)));
        return false;
    }
    // 一次性会话：pidfile 那一路只照 `ProcFact.once`（此刻这个进程，[`process_session_added`] 早一步拦）；
    // 开着写那一路没有进程事实，只问记录开头一行（`SessionLine.once`，适配层翻好的）。记录头说的是头一回起它的那一下：
    // 先一次性跑、后来交互续上的会话记录头仍说一次性，pidfile 那一路不照它。
    if matches!(a.held, Held::Writer) && jsonls.iter().any(|p| head_says_once(a.kind, p)) {
        return false;
    }
    // `U-NP④`：身份打标（`@ccm_sid`）由后端打，见
    // [`Reactions::tag`]（控制面那一手，`stream/entry.rs` 接上）。放在冒名检查**之后**。
    //
    // 这一次探测的**结局**不再丢：它同时就是「这条会话住在什么容器里」的答案
    // （回值的头一格，随下面的 `session_added` 报出去）—— 零新进程、零新节拍。
    // 打不上的那两形（tmux 报错 / sid 形状不对）**说出来** —— 标没写上的会话
    // 之后过不了身份门，而「为什么」原先整条链零线索。
    // 排在认名字之前：打标那一下也说出这个进程有没有控制终端（判法只在控制面），没有 ⇒ 它不是谁的终端会话，当后台宣告（不成 tab）。
    let crate::host::managed::Tagged {
        container,
        wrote,
        detached,
    } = identify(state, pid, &sid, Arm::Any, true).unwrap_or_default();
    let background = a.background || detached;
    let project_dir = jsonls
        .first()
        .and_then(|p| crate::agents::project_dir_among(registry, p))
        .or_else(|| a.cwd.clone());
    // 叫它什么：同一个 sid 已经记着 ⇒ 接着用那一份（第二份 pidfile 不重扫）；否则此刻只有项目目录与注解 ——
    // 记录里的标题 · 第一句（清单缓存冷时要整份扫）交给后台预读那一趟一起做，做完名字变了再发一帧 `session_status`。
    let known = state.bound(&sid).map(|e| e.facts.clone());
    let fresh_name = known.is_none();
    let facts = known.unwrap_or_else(|| crate::history::search_rules::LabelFacts {
        project_dir: project_dir.clone(),
        custom: state.custom_title(&sid),
        // 头一份是后台的 ⇒ 叫它 pidfile 名（排在改过的名之后，[`crate::history::search_rules::session_label`]）、整行带后台那个记号。
        bg_name: a.name.clone().filter(|_| background),
        background,
        ..Default::default()
    });
    let name_face = crate::history::search_rules::name_face(&facts);
    // 最后一次听见它：这份进程状态文件与它的记录里最晚的修改时刻（一份都读不出 ⇒ 此刻：没有证据不判它挂住）。
    let now = crate::common::time::now();
    let beat = std::iter::once(key.as_path())
        .chain(jsonls.iter().map(PathBuf::as_path))
        .filter_map(|p| Ro::metadata(p).ok()?.modified().ok())
        .max()
        .unwrap_or(now);
    let mut entry = SessionEntry {
        pid,
        sid: sid.clone(),
        status: a.status,
        activity: a.activity,
        since: a.since,
        facts,
        path: jsonls.first().map(|p| p.to_string_lossy().into_owned()),
        beat,
        frozen: false,
        attachable: a.attachable,
        held: a.held,
    };
    entry.frozen = frozen_at(&entry, &state.book, now);
    let before = state.heard(&sid);
    state.sessions.insert(key, entry);
    // 同一 sid 来了人坐着的那一份 ⇒ 不再是后台（交互压过后台，反向不降）：pidfile 名与后台那个记号去掉，名字变了推一帧。
    let renamed = !background
        && state.renamed(
            &sid,
            |f| f.bg_name.take().is_some() | std::mem::take(&mut f.background),
            sink,
        );
    // 同一个 sid 已由另一份 pidfile 宣告过（resume 时原进程还活着）⇒ 只记账、打标、挂看守，不再宣告第二次。
    let announced = !state.active_sids.insert(sid.clone());
    // 隐不隐藏（启动台账要在认完便条之后读：便条在上面认身份那一下已认过）：判定住 `history/session_hidden.rs`。
    let here = crate::history::session_hidden::Here::read_now();
    let hidden = state.hidden_of(&here, &sid, ReaderState::own_of(background));
    // P2：给这个进程实例挂 pidfd 看守（取代原先每 2s 一遍的判活扫描）。
    arm_pid_watcher(&key_for_watch, pid, start, state);
    if announced {
        // 接上它的是一个新进程（换号重启时旧的可能还没走）⇒ 报到那一本记一次；同一个进程的另一份文件不算。
        let holders = state
            .sessions
            .values()
            .filter(|e| e.sid == sid && e.pid == pid);
        if holders.count() == 1 {
            sink.arrivals.again(&sid);
        }
        // 那一态照每一份一起判：多了这一份、脸上那一态变了 ⇒ 推一帧（改名那一帧已照此刻推过就不再推；身份那一类仍跟认定的那个进程，不动）。
        if !renamed && state.heard(&sid) != before {
            send_face(state, sink, &sid, false);
        }
        return wrote;
    }
    // **先宣告、后读**（read8a）：认出来就报，不等记录。记录交后台预读（推进游标 / 行号到此刻的完整行数 L，零行帧），
    // 读完发 `session_primed` 带 L —— 之后的新行 seq 从 L 起；`[0, L)` 由客户端经骨架 / 尾段补。读完之前这条会话的行帧一帧不出。
    // 此刻在干什么只有记录说（这一家声明没有进程状态文件、它的记录说得出那一态）、而记录还没读 ⇒ 照实说「读记录中」，
    // 读完再说判出来的那一态（[`primed`]）；预读交回之前推出去的每一帧同此（[`ReaderState::live_face`]），钩子事件先到也不改。
    let reading = crate::agents::adapter_among(registry, a.kind).is_some_and(|f| {
        f.live != crate::agents::LiveBy::Pidfiles
            && f.records.as_ref().is_some_and(|r| r.activity.is_some())
    });
    if reading {
        state.reading.insert(sid.clone());
    }
    // 进程环境里那一家的号载体对上账号库里那一家的哪个号（判法连「那一家有没有账号面」都在账号库那一侧，经 `account_of` 问）。
    // 脸上跟进程走的那几格（号 · 接进去有没有意义）照认定的这个进程，与改认同一处（[`follows`]）。
    let (account, attachable) = follows(state, &sid, pid, a.kind);
    let face = announced_face(
        reading,
        state.heard(&sid),
        container.as_ref(),
        account,
        attachable,
    );
    let added = Added {
        wire: crate::wire::SessionAdded {
            sid: sid.clone(),
            agent_kind: a.kind.to_string(),
            background,
            cwd: a.cwd.clone(),
            project_dir,
            name: a.name,
            path: jsonls.first().map(|p| p.to_string_lossy().into_owned()),
            face,
            name_face,
            hidden,
            // 判不了 ⇒ `None` ⇒ 不上线（与本字段加进来之前逐字节相同）。
            container,
            // pid 与 verdict 核过的是同一个进程（见 `wire::Frame::SessionAdded::pid`）。
            pid,
        },
        attachable,
        kind: a.kind,
    };
    state.added.insert(sid.clone(), added.clone());
    sink.announce(added);
    // 一条隐藏的会话起来 ⇒ 隐藏组多一位。
    state.regroup(sink);
    start_prime(&sid, &jsonls, fresh_name, state, sink);
    wrote
}

/// 这一态要不要一直听得见它（#43）：一轮在跑就该有动静（记录在写 · 子运行在跑 · 状态文件在改）；
/// 等人 · 闲着 · 后台命令在跑本来就安静，不判。时限同子运行的「久未动静」（[`crate::observe::runs::STALE_AFTER`]）。
fn wants_beat(a: Option<crate::agents::SessionActivity>) -> bool {
    a == Some(crate::agents::SessionActivity::Working)
}

/// 这一份说在跑的会话此刻算不算冻住：过了时限没听见它、也没有在跑的子运行（子运行的记录在写就是它还活着）。
fn frozen_at(
    e: &SessionEntry,
    book: &crate::observe::runs::RunBook,
    now: std::time::SystemTime,
) -> bool {
    wants_beat(e.activity)
        && !crate::platform::liveness::heard_within(e.beat, now, crate::observe::runs::STALE_AFTER)
        && book.running(&e.sid) == 0
}

/// 按此刻把每条会话的心跳判一遍（主循环每一拍 · 到点）：有一份冻住 / 又听见了、脸上那一态因此变了的那几条各发一帧
/// `session_status`（脸照 [`ReaderState::heard`]；同一 sid 另一份还说着同一态 ⇒ 脸没变、不推）。
fn judge_beats(state: &mut ReaderState, sink: &mut FrameSink, now: std::time::SystemTime) {
    let book = state.book.clone();
    let flips: Vec<(PathBuf, String)> = state
        .sessions
        .iter()
        .filter(|(_, e)| frozen_at(e, &book, now) != e.frozen)
        .map(|(k, e)| (k.clone(), e.sid.clone()))
        .collect();
    if flips.is_empty() {
        return;
    }
    state.table_dirty = true;
    let before: std::collections::BTreeMap<String, Option<crate::agents::SessionActivity>> = flips
        .iter()
        .map(|(_, sid)| (sid.clone(), state.heard(sid)))
        .collect();
    for (k, _) in &flips {
        if let Some(e) = state.sessions.get_mut(k) {
            e.frozen = !e.frozen;
        }
    }
    for (sid, was) in &before {
        if state.heard(sid) != *was {
            send_face(state, sink, sid, true);
        }
    }
}

/// 待答登记表此刻挂着请求的会话（活会话表换上的那一份）：挂上 · 撤掉了的那几条各发一帧（脸照 [`ReaderState::heard`]）。
fn asked_now(
    now: std::collections::BTreeSet<String>,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    let moved: Vec<String> = now.symmetric_difference(&state.asked).cloned().collect();
    state.asked = now;
    for sid in &moved {
        send_face(state, sink, sid, true);
    }
}

/// 需手动的铃响了一声（[`hear_asks`] 交来：此刻挂着请求的那几条 · 哪条会话，`None` ＝ 整份）：改点 · 给运行表配 needs，
/// 再从出方向推一帧 `changed {needs, key?}`（不可丢：丢了记主题与 key、重报时补发）。
fn needs_rang(
    now: std::collections::BTreeSet<String>,
    moved: Option<String>,
    state: &mut ReaderState,
    sink: &mut FrameSink,
    pending: &dyn Fn(&str) -> Vec<crate::agents::asks::Asked>,
) {
    // 响的那条挂没挂请求没变（钩子交来一件事件 · pidfile 进出等人）⇒ asked_now 不推它，这里照此刻补推一帧。
    let same = moved
        .as_deref()
        .filter(|s| now.contains(*s) == state.asked.contains(*s))
        .map(str::to_string);
    asked_now(now, state, sink);
    if let Some(sid) = same {
        send_face(state, sink, &sid, true);
    }
    dress_run_needs(state, sink, pending);
    sink.send(Frame::changed(Changed::Needs { key: moved }));
}

/// 需手动变了 ⇒ 有运行表的每条会话照此刻挂着的请求（`pending`：按会话读，登记表交的那一个读法）给运行表那几项配 needs，
/// 配的变了的那几条各发一帧运行表。
fn dress_run_needs(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    pending: &dyn Fn(&str) -> Vec<crate::agents::asks::Asked>,
) {
    for sid in state.book.sids() {
        if state.book.dress_needs(&sid, pending(&sid)) {
            sink.send(state.runs_frame(&sid));
        }
    }
}

/// 活会话表重造发布（[`publish_table`]）；真发布了 ⇒ 在等 · 后台的活会话照新表把状态一句重算一次、变了补推（[`note_said`]）：
/// pidfile 刚变的那一下，造脸用的还是之前发布的那张表（读不到在等什么 · 后台从何时起），等人的时候记录不长、别处不会再补。
fn publish_and_resay(state: &mut ReaderState, sink: &mut FrameSink) {
    use crate::agents::SessionActivity as A;
    if !publish_table(state) {
        return;
    }
    let mut sids: Vec<String> = state
        .sessions
        .values()
        .filter(|e| matches!(e.activity, Some(A::NeedsYou | A::BackgroundWork)))
        .map(|e| e.sid.clone())
        .collect();
    sids.sort_unstable();
    sids.dedup();
    for sid in sids {
        note_said(&sid, state, sink);
    }
}

/// 活会话表变过 ⇒ 用表的构造函数现扫这台那一家的 pidfile、盖上冻住的那几个进程，整份发布。回：这一下真重造发布了（之前标了脏）。
fn publish_table(state: &mut ReaderState) -> bool {
    if !std::mem::take(&mut state.table_dirty) {
        return false;
    }
    crate::history::live_table::publish(table_of(state));
    true
}

/// 照这台那一家的 pidfile 现扫一张活会话表、盖上 watcher 判的冻住那几个进程（[`ReaderState::frozen_pids`]，与 watcher 自己喂判法的同一份）。
fn table_of(state: &ReaderState) -> crate::history::live_table::LiveTable {
    let mut table = crate::history::live_table::LiveTable::scan(&state.homes);
    table.freeze(&state.frozen_pids());
    table
}

/// 需手动的铃每响一声（`history::needs_changed` 那一个；漏听了几声 ⇒ 当整份变了）⇒ 把此刻挂着请求的那几条与哪条会话交给 watcher（[`WatchEvent::Asked`]）。
/// 那一声的发端没了 · watcher 已退 ⇒ 这条线程跟着收。
fn hear_asks(tx: std::sync::mpsc::Sender<WatchEvent>) {
    let mut rx = crate::history::needs_changed::moved_rx();
    let spawned = std::thread::Builder::new()
        .name("asks-moved".into())
        .spawn(move || loop {
            use tokio::sync::broadcast::error::RecvError;
            let moved = match rx.blocking_recv() {
                Ok(m) => m,
                // 漏听了几声：不知道是哪几条 ⇒ 当整份变了。
                Err(RecvError::Lagged(_)) => None,
                Err(RecvError::Closed) => break,
            };
            if tx
                .send(WatchEvent::Asked {
                    now: crate::history::needs_changed::asked_sids(),
                    moved,
                })
                .is_err()
            {
                break;
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("起不了听待答请求的线程（挂着请求的会话不改点）：{e}");
    }
}

/// 记录读到新字节 ⇒ 这条会话此刻听得见；冻住过的回到它说的那一态、发一帧。
fn heard_from(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    sid: &str,
    now: std::time::SystemTime,
) {
    let before = state.heard(sid);
    let mut thawed = false;
    for e in state.sessions.values_mut().filter(|e| e.sid == sid) {
        e.beat = e.beat.max(now);
        thawed |= std::mem::take(&mut e.frozen);
    }
    if thawed {
        state.table_dirty = true;
        if state.heard(sid) != before {
            send_face(state, sink, sid, true);
        }
    }
}

/// 一帧 `session_status`（那一态变了 · 冻住 / 回来 · pidfile 改写 · 改名 · 记录路径换了 · 改认 · 容器变了都经它）：
/// 照此刻造脸（[`face_now`]）交 [`tell`]；`path` ⇒ 带上认定那一份的记录路径（pidfile 改写那一路路径没变，不带）。
fn send_face(state: &ReaderState, sink: &mut FrameSink, sid: &str, path: bool) {
    if let Some(face) = face_now(state, sid) {
        tell(state, sink, sid, face, path);
    }
}

/// 这条会话此刻那张脸（[`ReaderState::live_face`]）；还没宣告 · 已没有哪一份 pidfile 持着它 ⇒ 没有、不发。
fn face_now(state: &ReaderState, sid: &str) -> Option<crate::wire::SessionFace> {
    (state.active_sids.contains(sid) && state.bound(sid).is_some()).then(|| state.live_face(sid))
}

/// **拼 `session_status` 只此一处**：脸（[`face_now`] 造的）· 叫它什么 · 记录路径跟认定的那一份（[`ReaderState::bound`]）。
fn tell(
    state: &ReaderState,
    sink: &mut FrameSink,
    sid: &str,
    face: crate::wire::SessionFace,
    path: bool,
) {
    let path = path
        .then(|| state.bound(sid).and_then(|e| e.path.clone()))
        .flatten();
    sink.send(Frame::SessionStatus(crate::wire::SessionStatus {
        sid: sid.to_string(),
        face,
        name_face: state.name_face(sid),
        path,
    }));
}

/// 活会话那张脸的状态那一半（宣告那一帧与之后推的每一帧都经它，[`ReaderState::live_face`]）：记录还没读完、此刻在干什么只有记录说 ⇒「读记录中」；否则照那一家说的那一态。
fn announced_face(
    reading: bool,
    activity: Option<crate::agents::SessionActivity>,
    container: Option<&crate::wire::SessionContainer>,
    account: Option<String>,
    attachable: Option<bool>,
) -> crate::wire::SessionFace {
    use crate::wire::{Life, SessionFaceExt as _};
    crate::wire::SessionFace::of(if reading {
        Life::reading(container)
    } else {
        Life::live(activity, container)
    })
    .under(account)
    .attachable(attachable)
    .housed_in(container)
}

/// 给一条刚宣告的会话起一趟预读：记下代号、这条会话的内容帧从此刻拦下（[`FrameSink::send`]），交线程池（夹具没有池 ⇒ 就地跑、就地装回）。
/// 这几份记录的游标 · 指纹 · 链索引交给那一趟带走，读完连同新的一起交回 ⇒ 读的过程中本线程不碰它们（它们的文件事件也不读，[`process_jsonl`]）。
fn start_prime(
    sid: &str,
    jsonls: &[PathBuf],
    fresh_name: bool,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    state.next_prime += 1;
    let gen = state.next_prime;
    state.priming.insert(sid.to_string(), gen);
    // 上一趟冷开还没补齐 ⇒ 作废（记录清单换了的那几份也清，不留一直攒着的链事实）。
    if state.filling.remove(sid).is_some() {
        for k in paths_of(state, sid) {
            state.later.remove(&k);
        }
    }
    sink.priming.insert(sid.to_string());
    let files = jsonls
        .iter()
        .map(|p| {
            let key = path_key(p);
            let key_str = key.to_string_lossy().into_owned();
            // 上一趟冷开还没补齐的那一份作废（这一趟从此刻的游标重来）。
            state.later.remove(&key);
            FilePrime {
                path: p.clone(),
                prev: state.offsets.get(&key).copied().unwrap_or_default(),
                tail: state.tails.get(&key).cloned(),
                seq: state.seqs.peek(&key_str),
                chain: state.branches.remove(&key),
                family: state.root_of(p).map(|i| state.roots[i].family()),
                runs: state.root_of(p).map(|i| {
                    crate::observe::runs::RunTrack::new(
                        state.roots[i].runs.faces,
                        state.book.clone(),
                    )
                }),
                scans: state.scans,
                key,
            }
        })
        .collect();
    let job = PrimeJob {
        sid: sid.to_string(),
        gen,
        files,
        label: fresh_name.then(|| jsonls.first().cloned()).flatten(),
    };
    match state.pool.as_mut() {
        Some(pool) => {
            pool.queue.push_back(job);
            dispatch_primes(state, sink);
        }
        None => {
            run_prime(job, &mut |l| landed(l, state, sink));
        }
    }
}

/// **先读正在看的**（read8a ②）：池子有空位就从排着的预读里挑下一份交出去 —— 有连接在看（`stream-watch` 名单里点了名）的先，
/// 其余照排队的先后。挑在交出去那一刻（名单一变，下一个空位就按新名单挑）；已经在读的不撤。
/// 排着的那一份对应的会话已退休 / 又被重新宣告（代号对不上）⇒ 扔掉（它带走的游标与链本来就作废了）。
/// 名单是「点了名」才算：没报过名单的连接（＝ 全看）不把谁顶到前面。
fn dispatch_primes(state: &mut ReaderState, sink: &FrameSink) {
    let watched = |sid: &str| {
        sink.subs
            .iter()
            .any(|s| s.watching.as_ref().is_some_and(|w| w.contains(sid)))
    };
    let Some(pool) = state.pool.as_mut() else {
        return;
    };
    pool.queue
        .retain(|j| state.priming.get(&j.sid) == Some(&j.gen));
    while pool.in_flight < pool.pool.size() {
        let at = pool.queue.iter().position(|j| watched(&j.sid)).unwrap_or(0);
        let Some(job) = pool.queue.remove(at) else {
            break;
        };
        pool.in_flight += 1;
        pool.pool.submit(job);
    }
}

// ============ 「开着即活」那一路：没有 pidfile 的那几家 ============
//
// 有进程开着一份会话记录写 ⇒ 这条会话活着（适配层 `Adapter::live` ＝ `LiveBy::HeldOpen` 声明这一家是这样）。认写者看打开方式（`platform::writers`），
// 不看进程名。扫进程表只在三种时候：记录根下新建 / 打开了一份还没认的记录（耳朵交的一批，一批一趟）· 起步与对齐（整树一趟）·
// 内核事件队列溢出过（整树一趟）。摘除：写的那个进程退了（pidfd，与 pidfile 那一路同一个 `PidDied`）· 那份记录被写完关闭、
// 复核已没人开着写。本平台认不出写者（`writers_of` 答 `None`）⇒ 什么都不宣告、什么都不摘（判不了，不冒充判过）。

/// 号表变了：各家各号的记录根照新根表对齐（[`ReaderState::follow_accounts`]）—— 补上的递归挂上读行那道耳朵（「开着即活」那一家的再挂写者耳朵、
/// 整树对一趟写者），摘掉的从 fs_watch 摘下。
fn realign_accounts(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    fs_watch: &mut impl notify::Watcher,
    (watch, ears): (
        &mut Vec<(PathBuf, bool)>,
        &mut Vec<(PathBuf, crate::platform::writers::OpenEar)>,
    ),
    events_tx: &std::sync::mpsc::Sender<WatchEvent>,
) {
    let delta = state.follow_accounts(crate::agents::REGISTRY, &crate::agents::homes_among);
    for root in &delta.removed {
        watch.retain(|(r, _)| r != root);
        // 写者那道耳朵随之放下（丢掉就摘）。
        ears.retain(|(r, _)| r != root);
        if let Err(e) = fs_watch.unwatch(root) {
            tracing::debug!("摘下 {} 的耳朵：{e}", root.display());
        }
    }
    let mut writers = false;
    for (root, by_writer) in delta.added {
        let mut watched = false;
        rewatch_dir(fs_watch, &root, &mut watched, RecursiveMode::Recursive);
        if by_writer {
            writers = true;
            let tx = events_tx.clone();
            if let Some(ear) = crate::platform::writers::watch_opens(&root, move |b| {
                tx.send(WatchEvent::Writers(b)).is_ok()
            }) {
                ears.push((root.clone(), ear));
            }
        }
        watch.push((root, watched));
    }
    if writers {
        settle_all_writers(state, sink, None);
    }
}

/// 耳朵交的一批：没认的打开了 ⇒ 候选；认了的被写完关闭 ⇒ 复核。一批只扫一趟进程表。溢出过 ⇒ 整树一趟。
fn on_writers(
    batch: crate::platform::writers::OpenBatch,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    if batch.overflowed {
        settle_all_writers(state, sink, None);
        return;
    }
    let tracked = |st: &ReaderState, p: &Path| st.sessions.contains_key(&path_key(p));
    let mut cands: Vec<PathBuf> = batch
        .opened
        .into_iter()
        .filter(|p| state.writer_record(p) && !tracked(state, p) && !state.child_run(p))
        .collect();
    cands.extend(
        batch
            .closed
            .into_iter()
            .filter(|p| state.writer_record(p) && tracked(state, p)),
    );
    if cands.is_empty() {
        return;
    }
    cands.sort();
    cands.dedup();
    let wanted: HashSet<PathBuf> = cands.iter().cloned().collect();
    let Some(found) = crate::platform::writers::writers_of(&|p| wanted.contains(p)) else {
        return;
    };
    for p in cands {
        let w = found.get(&p).and_then(|v| v.first().copied());
        settle_writer(&p, w, state, sink);
    }
}

/// 整树一趟（起步 · 对齐 · 溢出）：各家「开着即活」的记录根下此刻被开着写的 ∪ 在跟的，逐份对上。`only` = 只对这一个 sid。
fn settle_all_writers(state: &mut ReaderState, sink: &mut FrameSink, only: Option<&str>) {
    let roots: Vec<PathBuf> = state
        .roots
        .iter()
        .filter(|r| r.by_writer)
        .map(|r| r.root.clone())
        .collect();
    if roots.is_empty() {
        return;
    }
    let Some(found) =
        crate::platform::writers::writers_of(&|p| roots.iter().any(|r| is_under(p, r)))
    else {
        return;
    };
    let mut paths: Vec<PathBuf> = found
        .keys()
        .filter(|p| state.writer_record(p) && !state.child_run(p))
        .cloned()
        .collect();
    paths.extend(
        state
            .sessions
            .keys()
            .filter(|k| state.writer_record(k))
            .cloned(),
    );
    paths.sort();
    paths.dedup();
    for p in paths {
        if only.is_some_and(|o| state.sid_of(&p).as_deref() != Some(o)) {
            continue;
        }
        let w = found.get(&p).and_then(|v| v.first().copied());
        settle_writer(&p, w, state, sink);
    }
}

/// 一份记录此刻的写者（`None` ＝ 没人开着它写）对上账：没认 ＋ 有写者 ⇒ 宣告；认了 ＋ 没写者 ⇒ 摘；认了 ＋ 换了个写者 ⇒ 改看那一个。
fn settle_writer(
    p: &Path,
    w: Option<crate::platform::writers::Writer>,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) {
    let key = path_key(p);
    match (state.sessions.get(&key).map(|e| e.pid), w) {
        (None, Some(w)) => {
            announce_writer(p, w, state, sink);
        }
        (Some(_), None) => process_session_removed(p, state, sink),
        (Some(pid), Some(w)) if pid != w.pid => {
            if let Some(e) = state.sessions.get_mut(&key) {
                e.pid = w.pid;
            }
            arm_pid_watcher(&key, w.pid, w.start, state);
        }
        _ => {}
    }
}

/// 一份有人开着写的记录 ⇒ 宣告它那条会话（工作目录是这台家里不出会话的那个目录 ⇒ 不成 tab，与 pidfile 那一路同一处判）。
fn announce_writer(
    p: &Path,
    w: crate::platform::writers::Writer,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) -> bool {
    let Some(i) = state.root_of(p) else {
        return false;
    };
    let (kind, face) = (state.roots[i].kind, state.roots[i].face);
    let Some(sid) = (face.sid)(p) else {
        return false;
    };
    let dir = face.project_dir.and_then(|f| f(p));
    if dir
        .as_deref()
        .is_some_and(crate::history::listing::hidden_cwd)
    {
        return false;
    }
    announce(
        path_key(p),
        Announce {
            pid: w.pid,
            start: w.start,
            sid,
            kind,
            held: Held::Writer,
            background: false,
            attachable: None,
            cwd: dir,
            name: None,
            status: None,
            activity: None,
            since: None,
        },
        state,
        sink,
    )
}

/// 记录根底下一份路径动了（事件）：子运行的记录（适配层说住哪）⇒ 读新行进运行簿，回（父会话 · 运行表变没变），不发 `line`（不属于主时间线）；
/// 会话记录 ⇒ 续读（`process_jsonl` 只读已宣告的）。
fn record_moved(p: &Path, state: &mut ReaderState, sink: &mut FrameSink) -> Option<(String, bool)> {
    recheck_head(p, state, sink);
    let child = state
        .roots
        .iter_mut()
        .find(|r| r.holds(p))
        .and_then(|r| r.runs.on_path(p));
    if child.is_none() && state.root_of(p).is_some() {
        process_jsonl(p, state, sink);
    }
    child
}

/// 这份记录开头那一行，`kind` 那一家说它是一次性会话（`SessionLine.once`；认词在适配层，这里只问）。
/// 开头那一行读不出 · 不是 JSON ⇒ 不是（照常宣告，不猜）；只读到 [`crate::agents::HEAD_CAP`] 为止。
/// 不是普通文件 ⇒ 不读（同 [`head_landed`]：管道一类一开就等写的那一端、读了就被取走）。
fn head_says_once(kind: &str, p: &Path) -> bool {
    use std::io::{BufRead as _, Read as _};
    if !Ro::metadata(p).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let Ok(f) = Ro::open(p) else {
        return false;
    };
    let mut line = Vec::new();
    if std::io::BufReader::new(f.take(crate::agents::HEAD_CAP.bytes))
        .read_until(b'\n', &mut line)
        .is_err()
    {
        return false;
    }
    let one = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&line);
    serde_json::from_slice::<serde_json::Value>(one)
        .is_ok_and(|v| crate::agents::session_line_of(kind, &v).once)
}

/// 这份记录开头那一行写完了没有（有一整行，带换行）。空文件 · 第一行还没写完 ⇒ 没有；读不出 · 不是普通文件 ⇒ 不拦（交给那一家照常判；
/// 管道一类读了就被取走，不碰）。
fn head_landed(p: &Path) -> bool {
    use std::io::BufRead as _;
    let Ok(m) = Ro::metadata(p) else {
        return true;
    };
    if !m.is_file() {
        return true;
    }
    if m.len() == 0 {
        return false;
    }
    let Ok(f) = Ro::open(p) else {
        return true;
    };
    let mut r = std::io::BufReader::new(f);
    loop {
        let Ok(buf) = r.fill_buf() else {
            return true;
        };
        if buf.is_empty() {
            return false;
        }
        if buf.contains(&b'\n') {
            return true;
        }
        let n = buf.len();
        r.consume(n);
    }
}

/// 一份等开头那一行的记录（[`ReaderState::head_wait`]）动了：开头那一行到齐了 ⇒ 照认它的那一路重判一次（pidfile ⇒ 重读那份 pidfile；
/// 开着写的记录 ⇒ 重查它此刻的写者）。还没到齐 ⇒ 接着等。
fn recheck_head(p: &Path, state: &mut ReaderState, sink: &mut FrameSink) {
    let rec = path_key(p);
    if !state.head_wait.contains_key(&rec) || !head_landed(p) {
        return;
    }
    let Some(key) = state.head_wait.remove(&rec) else {
        return;
    };
    if state.sessions.contains_key(&key) {
        return;
    }
    if state.writer_record(&key) {
        let Some(found) = crate::platform::writers::writers_of(&|q| q == key.as_path()) else {
            return;
        };
        let w = found.get(&key).and_then(|v| v.first().copied());
        settle_writer(&key, w, state, sink);
    } else {
        process_session_added(&key, state, sink);
    }
}

/// 「这条会话用哪个号起的」：报给控制面（[`Reactions::session_seen`]，`ccm` 给这个 pid 留过便条 ⇒ 记下 `sid → 号`）。
/// 只经 [`identify`]（打标之后那一下）：pidfile 出现 / 改写 · 托管终端的事实一改那一刻，`(pid, sid)` 同时在手。
fn adopt_launch_note(state: &ReaderState, pid: u32, sid: &str) {
    if let Some((reactions, own)) = state.launch.as_ref() {
        (reactions.session_seen)(own, pid, sid);
    }
}

/// 认一次身份问哪一臂（[`identify`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arm {
    /// 两种宿主在这里分：住在托管终端里的交托管那一臂（[`ReaderState::hosted`]），别的交控制面那一手（[`Reactions::tag`]，tmux）。
    Any,
    /// 只问托管那一臂（托管终端的事实改了：不住在托管终端里的不问 tmux）。
    Hosted,
}

/// **认一次身份 —— 打标与认起会话便条的唯一调用点，次序只此一处**（首次宣告 · pidfile 改写 · 托管终端的事实一改 · tmux 探测到达 · `resync` 都经它）：
/// 先打标，再认便条（`notes`）。`Arm::Hosted`（托管终端的事实一改，每一改都来一遍）只给那里前台的那一个认（容器说得出），
/// 后台的 · 说不清的不随每一改都再认；别的路（首次宣告 · pidfile 改写）照认（后台起的 ccm 也给它 exec 的那个进程留便条）。
/// 回打标的结局（容器 · 这次真写了没有 · 没控制终端）；`Arm::Hosted` 而它不住在托管终端里 ⇒ `None`、什么都不做。
/// 两臂都自带「值一样就不动」⇒ 对账不多写一次。
fn identify(
    state: &ReaderState,
    pid: u32,
    sid: &str,
    arm: Arm,
    notes: bool,
) -> Option<crate::host::managed::Tagged> {
    let t = match (state.hosted)(pid, sid) {
        Some(t) => t,
        None if arm == Arm::Hosted => return None,
        None => (state.tag)(pid, sid),
    };
    if notes && (arm == Arm::Any || t.container.is_some()) {
        adopt_launch_note(state, pid, sid);
    }
    Some(t)
}

/// 已宣告的会话又认了一次身份 ⇒ 记着的那份宣告的容器照这一回的结局（说不清 ⇒ 照实落说不清，不留上一次的）；回改了没有
/// （改了 ⇒ 调用方推那一帧脸，[`send_face`]：一次认定只推一帧）—— 标晚补上，标签页那张脸当场跟上，不等 `resync`。
/// 只认宣告认定的那个进程（`pid` 不是它 ⇒ 不动）：同一个 sid 另一份 pidfile（resume 时原进程还活着）的结局不来回翻它。
fn rehouse(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    pid: u32,
    sid: &str,
    container: Option<crate::wire::SessionContainer>,
) -> bool {
    // 同一个进程的号不变；它的 pidfile 改写了「接进去有没有意义」⇒ 跟着改（同 [`follows`] 那一格）。
    let attachable = attachable_of(state, sid, pid);
    let Some(a) = state.added.get_mut(sid).filter(|a| a.wire.pid == pid) else {
        return false;
    };
    if a.wire.container == container && a.attachable == attachable {
        return false;
    }
    a.wire.container = container;
    a.attachable = attachable;
    sink.rebound(a);
    true
}

/// 那一份 pidfile（`sid` 下进程 `pid` 那一份）说接进去有没有意义。
fn attachable_of(state: &ReaderState, sid: &str, pid: u32) -> Option<bool> {
    state
        .sessions
        .values()
        .find(|e| e.sid == sid && e.pid == pid)
        .and_then(|e| e.attachable)
}

/// 认定的那个进程带出的、脸上跟进程走的那几格（号 · 接进去有没有意义）：宣告与改认都从这一处取（容器另由 [`identify`] 认）。
fn follows(
    state: &ReaderState,
    sid: &str,
    pid: u32,
    kind: &'static str,
) -> (Option<String>, Option<bool>) {
    (
        (state.account_of)(pid, kind),
        attachable_of(state, sid, pid),
    )
}

/// **改认**宣告认定的那个进程（它先退了、sid 还挂在另一份 pidfile 上）：跟进程走的那几格一起照 `heir` 换（[`follows`] ·
/// 容器照它认一次身份），会话账本跟上；变了 ⇒ 推一帧脸（一次认定一帧），回真。
fn rebind(state: &mut ReaderState, sink: &mut FrameSink, sid: &str, heir: u32) -> bool {
    let Some(kind) = state.added.get(sid).map(|a| a.kind) else {
        return false;
    };
    let (account, attachable) = follows(state, sid, heir, kind);
    let t = identify(state, heir, sid, Arm::Any, false).unwrap_or_default();
    let Some(a) = state.added.get_mut(sid) else {
        return false;
    };
    let moved = a.wire.face.account != account
        || a.attachable != attachable
        || a.wire.container != t.container;
    a.wire.pid = heir;
    a.wire.face.account = account;
    a.attachable = attachable;
    a.wire.container = t.container;
    if moved {
        sink.rebound(a);
        send_face(state, sink, sid, true);
    }
    moved
}

/// 在跟的会话（`only` 给了就只对那个 sid）各认一次身份（[`identify`]，便条不认）、容器变了（[`rehouse`]）由这里推一帧脸；回真写了几个标。
fn retag(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    arm: Arm,
    notes: bool,
    only: Option<&str>,
) -> usize {
    let tracked: Vec<(u32, String)> = state
        .sessions
        .values()
        .filter(|e| only.is_none_or(|s| s == e.sid))
        .map(|e| (e.pid, e.sid.clone()))
        .collect();
    let mut wrote = 0;
    for (pid, sid) in tracked {
        let Some(t) = identify(state, pid, &sid, arm, notes) else {
            continue;
        };
        wrote += usize::from(t.wrote);
        if rehouse(state, sink, pid, &sid, t.container) {
            send_face(state, sink, &sid, true);
        }
    }
    wrote
}

/// 托管终端的事实改了（[`HostsEar`]）⇒ 在跟的每个会话问一次托管那一臂（不住在托管终端里的不问 tmux）、便条也再认一次
/// （同 pidfile 改写那一路：便条认的是那一跳的 pid，那一跳晚到时第一次宣告认不上）。回真写了几个标。
fn retag_hosted(state: &mut ReaderState, sink: &mut FrameSink) -> usize {
    retag(state, sink, Arm::Hosted, true, None)
}

/// 一批事件交托管终端那道耳朵：有哪个托管终端的事实可能改了 ⇒ 当场重对一次（[`retag_hosted`]），回真写了几个；没有 ⇒ `None`。
fn hosts_moved(
    ear: &mut HostsEar,
    fs_watch: &mut impl notify::Watcher,
    events: &[PathBuf],
    state: &mut ReaderState,
    sink: &mut FrameSink,
) -> Option<usize> {
    ear.touched(fs_watch, events.iter().map(PathBuf::as_path))
        .then(|| retag_hosted(state, sink))
}

/// 对在跟的每个会话（`only` 给了就只对那个 sid）重比一次标签（tmux 探测到达 · `resync`；便条不认）；回真写了几个。
fn retag_tracked(state: &mut ReaderState, sink: &mut FrameSink, only: Option<&str>) -> usize {
    retag(state, sink, Arm::Any, false, only)
}

/// Phase 1 的本体：逐个活 pidfile 发 `session_added`，**然后**发一帧 `sessions_replayed`。
///
/// 从 `watch_loop` 里抽出来，为的是「清单报完了」那一帧的**位置**能被直接验
/// （`watcher_tests::sessions_replayed_follows_every_initial_session_added_exactly_once`）——
/// 起整条 `watch_loop` 要挂 inotify、探真机 tmux、装 hook，判据不许碰那些。
///
/// `sessions_replayed` **无条件发**：`sessions/` 不在 = 清单是空的，也是一个说完了的答案。
/// 它排在本函数所有 `session_added` 之后；调用方在 Phase 2 起来之前调本函数（同一个 sink、同一条线程）
/// ⇒ 客户端收到它时，这台机器此刻全部的活会话都已经报过了 —— 靠它把「固定、却没被报过」的会话
/// 从「说不清」落到「已结束」。
fn initial_session_scan(sessions: &Path, state: &mut ReaderState, sink: &mut FrameSink) {
    reconcile_sessions(sessions, state, sink, None);
    sink.send(Frame::SessionsReplayed(crate::wire::SessionsReplayed {}));
}

/// 起步那一下：先 `arm`（挂好事件耳朵），**再** [`initial_session_scan`]。回 `arm` 的结果（挂不上也照样扫完）。
///
/// 收成一个函数是为了让「挂耳朵在初扫之前」这件事能被直接验
/// （`watcher_tests::a_pidfile_landing_once_the_ears_are_up_is_announced_by_the_initial_scan`）：
/// 挂上之后落下的由事件接、挂上之前落下的由初扫接 ⇒ 两头之间没有谁都看不见的窗。顺序反过来就有（见 `watch_loop` 那段）。
fn arm_then_scan<T>(
    sessions: &[PathBuf],
    state: &mut ReaderState,
    sink: &mut FrameSink,
    arm: impl FnOnce() -> T,
) -> T {
    let armed = arm();
    for dir in sessions {
        initial_session_scan(dir, state, sink);
    }
    armed
}

/// 一次对齐的差异（`resync` 的应答）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reconciled {
    pub added: usize,
    pub removed: usize,
    pub retagged: usize,
    /// 这一趟从游标补读出几行（[`catch_up_session`] 的合计）。
    pub caught_up: usize,
}

/// 「重新对齐」那一趟的会话部分：对表（与起步同一个 [`reconcile_sessions`]）＋ 每个在跟的会话从游标补读
/// （tab「重新读取」：`only` = 那一个 sid；与退休前那一次补读同一个 [`catch_up_session`]，写端活着 ⇒ 不收尾残行）。
fn resync_sessions(
    sessions: &[PathBuf],
    state: &mut ReaderState,
    sink: &mut FrameSink,
    only: Option<&str>,
) -> Reconciled {
    let mut got = Reconciled::default();
    for dir in sessions {
        let one = reconcile_sessions(dir, state, sink, only);
        got.added += one.added;
        got.removed += one.removed;
        got.retagged += one.retagged;
    }
    let sids: Vec<String> = state
        .active_sids
        .iter()
        .filter(|s| only.is_none_or(|o| o == s.as_str()))
        .cloned()
        .collect();
    for sid in sids {
        got.caught_up += catch_up_session(&sid, false, state, sink);
    }
    got
}

/// **pidfile 目录对后端的表**：起步初扫与 `resync` 是这同一个函数（「与初探同一个函数」）。
/// 表里有、盘上没了或进程没了 ⇒ 补移除；盘上有 ⇒ `process_session_added`（没跟的补宣告，在跟的走 sid 没变那一支 ⇒ 顺手对账标签）。
/// 只对差异发帧。`only` = 只对这一个 sid（关卡 2「对齐后重试」）。
fn reconcile_sessions(
    sessions: &Path,
    state: &mut ReaderState,
    sink: &mut FrameSink,
    only: Option<&str>,
) -> Reconciled {
    let before = state.active_sids.clone();
    let stale: Vec<PathBuf> = state
        .sessions
        .iter()
        .filter(|(k, e)| only.is_none_or(|s| s == e.sid) && (!k.exists() || !e.alive(k)))
        .map(|(k, _)| k.clone())
        .collect();
    for k in &stale {
        process_session_removed(k, state, sink);
    }
    let mut retagged = 0;
    if sessions.is_dir() {
        for entry in crate::platform::fs::walk(sessions)
            .into_iter()
            .filter_map(Result::ok)
        {
            let p = entry.path();
            if !is_session_json(p) {
                continue;
            }
            if let Some(want) = only {
                let sid = state
                    .pidfile_home(p)
                    .and_then(|h| crate::history::live_table::read_pidfile(h, p))
                    .and_then(|(_, f)| f.sid);
                if sid.as_deref() != Some(want) {
                    continue;
                }
            }
            if process_session_added(p, state, sink) {
                retagged += 1;
            }
        }
    }
    // 没有 pidfile 的那几家：整树一趟（起步与对齐同一个）。
    settle_all_writers(state, sink, only);
    let after = &state.active_sids;
    Reconciled {
        added: after.difference(&before).count(),
        removed: before.difference(after).count(),
        retagged,
        caught_up: 0,
    }
}

/// A `sessions/<PID>.json` was deleted: look up the cached sid (the file is
/// gone, so we cannot read it now) and retire the sid if unreferenced.
fn process_session_removed(path: &Path, state: &mut ReaderState, sink: &mut FrameSink) {
    state.table_dirty = true;
    let key = path_key(path);
    if let Some(e) = state.sessions.remove(&key) {
        // pidfile 从盘上没了 = 真死。
        let_go(&e, None, state, sink);
    }
}

/// 一份 pidfile 从账上摘下了（`gone`，已从 `state.sessions` remove）：照 [`retire_sid_if_unreferenced`] 退休 · 改认；sid 还挂着、
/// 那里没推帧、少了这一份脸上那一态变了 ⇒ 推一帧（那一态照剩下的几份重判）。
fn let_go(gone: &SessionEntry, by: Option<&str>, state: &mut ReaderState, sink: &mut FrameSink) {
    let before = state.heard_with(&gone.sid, Some(gone));
    if !retire_sid_if_unreferenced(&gone.sid, by, state, sink) && state.heard(&gone.sid) != before {
        send_face(state, sink, &gone.sid, true);
    }
}

/// sid 退休的**唯一**出口——`sessions` 表中已无任何存活 entry 持有
/// 该 sid 时才清 active_sids + 发离开那一帧 [`Frame::SessionLeft`]（会话账本拦下它、裁好去向再发）。同 sid 多 pidfile
/// （resume 时原进程未死）场景下，先死的那个只解绑、不误杀整个 tab。
/// 调用方约定：先从 `state.sessions` remove 掉当事 entry 再调本函数（生产经 [`let_go`]）。回：给这个 sid 推了帧（改认推的脸 · 离开那一帧）。
fn retire_sid_if_unreferenced(
    sid: &str,
    by: Option<&str>,
    state: &mut ReaderState,
    sink: &mut FrameSink,
) -> bool {
    let left: Vec<u32> = state
        .sessions
        .values()
        .filter(|e| e.sid == sid)
        .map(|e| e.pid)
        .collect();
    if let Some(&heir) = left.iter().min() {
        tracing::debug!("sid {sid} still referenced by another pidfile; not retiring");
        // 退的正是宣告认定的那个进程 ⇒ 改认活着的那一份（[`rebind`]）。
        return state
            .added
            .get(sid)
            .is_some_and(|a| !left.contains(&a.wire.pid))
            && rebind(state, sink, sid, heir);
    }
    catch_up_session(sid, true, state, sink); // 写端已死：补读 ＋ 收尾残行（D 块）
    state.clocks.remove(sid);
    state.said.borrow_mut().remove(sid);
    state.active_sids.remove(sid);
    state.added.remove(sid);
    // 一条隐藏的会话结束 ⇒ 隐藏组少一位。
    state.regroup(sink);
    state.reading.remove(sid);
    // 预读还在跑 · 还在补齐 ⇒ 那一趟交回时认不上、丢掉（[`primed`] · [`filled`]）。
    state.priming.remove(sid);
    sink.priming.remove(sid);
    if state.filling.remove(sid).is_some() {
        for k in paths_of(state, sid) {
            state.later.remove(&k);
        }
    }
    if let Some(f) = state.retire_runs(sid) {
        sink.send(f);
    }
    // 离开那一帧：被顶替 ⇒ 带顶替它的那条；去向（可重连 · 已结束 · 记录已不在）由会话账本裁好再发（[`FrameSink::send`]）。
    sink.send(Frame::session_left(
        sid.to_string(),
        crate::wire::Life::Ended,
        by.map(str::to_string),
        None,
    ));
    true
}

/// 每一家的记录根走一遍，找这个 sid 的记录文件（宣告会话时把它已有的那几行带上）。
/// 同 sid 多份（项目目录改名后 resume）时修改时刻新的在前（帧的 `path` / `lines` 取第一份，快照拉错陈文件 = 当前历史全缺）。
fn find_sid_jsonls(state: &ReaderState, sid: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = record_files(state)
        .filter(|p| state.sid_of(p).as_deref() == Some(sid))
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(Ro::metadata(p).and_then(|m| m.modified()).ok()));
    v
}

/// 每一家记录根下此刻的全部会话记录文件。
fn record_files(state: &ReaderState) -> impl Iterator<Item = PathBuf> + '_ {
    state
        .roots
        .iter()
        .filter(|r| r.root.is_dir())
        .flat_map(|r| {
            crate::platform::fs::walk(&r.root)
                .into_iter()
                .filter_map(Result::ok)
        })
        .map(|e| e.into_path())
        .filter(|p| state.root_of(p).is_some())
}

/// 宣告会话时找它的记录文件：先查 [`ReaderState::sid_files`]（没建 ⇒ 各家的根整棵走一遍建起来）；表里没有这个 sid ⇒ 再走一遍
/// （会话刚起、记录文件的事件还没到）。交出来的同 [`find_sid_jsonls`]：此刻还在的那几份，修改时刻新的在前。
fn sid_jsonls(state: &mut ReaderState, sid: &str) -> Vec<std::path::PathBuf> {
    if state.sid_files.is_none() {
        state.sid_files = Some(walk_sid_files(state));
    }
    let mut v: Vec<std::path::PathBuf> = state
        .sid_files
        .as_ref()
        .and_then(|t| t.get(sid))
        .map(|set| set.iter().filter(|p| p.is_file()).cloned().collect())
        .unwrap_or_default();
    if v.is_empty() {
        let found = find_sid_jsonls(state, sid);
        if let (false, Some(t)) = (found.is_empty(), state.sid_files.as_mut()) {
            t.insert(sid.to_string(), found.iter().cloned().collect());
        }
        return found;
    }
    v.sort_by_key(|p| std::cmp::Reverse(Ro::metadata(p).and_then(|m| m.modified()).ok()));
    v
}

/// 各家的根整棵走一遍：每个 sid 的记录文件。
fn walk_sid_files(state: &ReaderState) -> HashMap<String, HashSet<PathBuf>> {
    let mut t: HashMap<String, HashSet<PathBuf>> = HashMap::new();
    for p in record_files(state) {
        if let Some(sid) = state.sid_of(&p) {
            t.entry(sid).or_default().insert(p);
        }
    }
    t
}

/// 一份路径动了（事件）：是某一家的会话记录 ⇒ 表跟上（在 ⇒ 记下；不在 ⇒ 摘掉）。表还没建 ⇒ 不管（建的时候整棵走）。
fn note_jsonl(state: &mut ReaderState, p: &Path) {
    if !p.exists() {
        state.child_runs.remove(&path_key(p));
        state.head_wait.remove(&path_key(p));
    }
    let Some(sid) = state.sid_of(p) else {
        return;
    };
    let Some(table) = state.sid_files.as_mut() else {
        return;
    };
    if p.exists() {
        table.entry(sid).or_default().insert(p.to_path_buf());
    } else if let Some(set) = table.get_mut(&sid) {
        set.remove(p);
        if set.is_empty() {
            table.remove(&sid);
        }
    }
}

/// 一份记录的预读那一份（[`start_prime`] 从本线程的账上取下来、交给线程池带走）：起点是此刻记着的游标 · 指纹 · 行号 · 链索引。
pub(crate) struct FilePrime {
    path: PathBuf,
    key: PathBuf,
    prev: ReadCursor,
    tail: Option<Vec<u8>>,
    /// 行号计数器此刻的值（这一趟从 0 起 ⇒ 不用它，从 0 数）。
    seq: u64,
    /// 这份记录此刻的链索引（这一趟从 0 起 ⇒ 扔掉、从头记）。
    chain: Option<crate::agents::mainline::Chain>,
    /// 那一家：家名与记录面，取它所在那一根（链事实 · 活动 · 子运行归属 · 冷开扫描图都照它，同一个来源）。
    family: Option<crate::observe::record_scan::Family>,
    /// 子运行补记那一半（只用它的运行面与整台那本运行簿，[`crate::observe::runs::RunTrack::prime`]）。
    runs: Option<crate::observe::runs::RunTrack>,
    /// 冷开扫描图（进程里还没有这份的游标时：借它留着的那张或盘上的骨架起步，借完不留；`None` ⇒ 只轻读）。
    scans: Option<&'static crate::observe::record_scan::RecordScans>,
}

/// 一条会话的预读任务：会话里的几份记录照顺序读（新的在前，同 `session_added.path` 那一格的取法）。
pub(crate) struct PrimeJob {
    sid: String,
    gen: u64,
    files: Vec<FilePrime>,
    /// 要不要顺手取名字那几样（这条会话头一次宣告 ⇒ 第一份记录的标题 · 第一句，走历史清单缓存）。
    label: Option<PathBuf>,
}

/// 一份记录预读完交回的：读到了 ⇒ 新游标 · 指纹 · 行号 · 链索引；不在了 ⇒ `gone`；读不出 ⇒ 都没有（游标不装，下一趟再来）。
pub(crate) struct FileDone {
    /// 盘上那一份（原样写法）：读完之后往下走的那几步（续读 · 帧里的 `path`）用它。
    path: PathBuf,
    /// 账上认它的键（[`path_key`]），只当键用。
    key: PathBuf,
    read: Option<FileRead>,
    gone: bool,
    /// 只数过行（冷开）：链 · 运行表 · 还没结果的调用随后补（[`filled`]）。
    filling: bool,
    /// 这一趟读了多少字节。
    bytes: u64,
}

pub(crate) struct FileRead {
    cursor: ReadCursor,
    tail: Vec<u8>,
    /// 读完时行号计数器该是的值（＝ 完整行数）。
    seq: u64,
    chain: Option<crate::agents::mainline::Chain>,
    /// 读到游标为止还没结果的调用（id · 调用那一条的 `at_ms`，文件序）：照冷开扫描图起步时取图事实里的 `pending`，
    /// 装回时种进这条会话的配对表（之后实时来的结果配得上）；自己按块数行的那一路不取（续读时表本来就在）。
    calls: Vec<(String, i64)>,
}

/// 一条会话预读完交回本线程的（[`primed`] 装回）。
pub(crate) struct PrimeDone {
    sid: String,
    gen: u64,
    files: Vec<FileDone>,
    /// 第一份记录里最后一件说了「此刻在干什么」的事（这一家的记录说这件事才有）。
    activity: Option<crate::agents::SessionActivity>,
    /// 名字那几样（[`PrimeJob::label`] 要了才有；有补齐那一趟 ⇒ 随它交）。
    facts: Option<crate::history::search_rules::LabelFacts>,
    /// 后面还有补齐那一趟（[`FillDone`]）。
    more: bool,
}

/// 一趟预读交回的：读完（冷开的只数过行）· 冷开那几份补齐了。
pub(crate) enum Landed {
    Primed(PrimeDone),
    Filled(FillDone),
}

/// 线程池里跑的那一趟（夹具没有池时就地跑同一个函数）：几份记录照顺序预读，交回（`land`）；
/// 有冷开的那几份 ⇒ 接着整份扫补齐，再交一次。名字随最后那一次交。只读盘、不碰 watcher 的账。
fn run_prime(job: PrimeJob, land: &mut dyn FnMut(Landed)) {
    let PrimeJob {
        sid,
        gen,
        files,
        label,
    } = job;
    let mut activity = None;
    let mut out = Vec::with_capacity(files.len());
    let mut fills = Vec::new();
    for (i, f) in files.into_iter().enumerate() {
        let (done, said, fill) = prime_file_cursor(&sid, f);
        if i == 0 {
            activity = said;
        }
        // 第一份是冷开的 ⇒ 它整份扫出的那一态补齐时才交。
        fills.extend(fill.map(|f| (i == 0, f)));
        out.push(done);
    }
    let name = |l: Option<PathBuf>| l.map(|p| crate::history::listing::label_facts_of(&p));
    if fills.is_empty() {
        land(Landed::Primed(PrimeDone {
            sid,
            gen,
            files: out,
            activity,
            facts: name(label),
            more: false,
        }));
        return;
    }
    land(Landed::Primed(PrimeDone {
        sid: sid.clone(),
        gen,
        files: out,
        activity,
        facts: None,
        more: true,
    }));
    let mut first = None;
    let files = fills
        .into_iter()
        .map(|(head, f)| {
            let (done, said) = fill_file(&sid, f);
            if head {
                first = said;
            }
            done
        })
        .collect();
    land(Landed::Filled(FillDone {
        sid,
        gen,
        files,
        activity: first,
        facts: name(label),
    }));
}

/// 宣告之后的预读——把 cursor 与 seq 计数器推进到当前
/// **最后一个完整行**（torn-line 语义：残行不计数、留给 tail 阶段），
/// 不发任何行帧。之后 notify 到来的新行 seq == 此刻完整行数 L（行号语义），
/// 与 monitor 快照侧的 0..L'-1 编号同处一个行号空间，重叠区被 (sid,seq)
/// 去重精确吸收（-batch8 §2）。read8a 起它跑在线程池里：入参是从账上取下来的那一份，交回新的一份。
fn prime_file_cursor(
    session_id: &str,
    job: FilePrime,
) -> (
    FileDone,
    Option<crate::agents::SessionActivity>,
    Option<FileFill>,
) {
    let FilePrime {
        path,
        key,
        prev,
        tail: probe,
        seq,
        chain: prev_chain,
        family,
        runs,
        scans,
    } = job;
    let face = family.map(|f| f.face);
    let chain = face.and_then(|f| f.chain);
    let said_activity = face.and_then(|f| f.activity);
    let key_str = key.to_string_lossy().into_owned();
    let none = |key: PathBuf, gone: bool| FileDone {
        path: path.clone(),
        key,
        read: None,
        gone,
        filling: false,
        bytes: 0,
    };
    // 进程里还没有这份的游标（重启 · 头一次宣告）⇒ 照冷开扫描图起步，只借不留（[`RecordScans::lend`]）：游标 · 行数 · 链 · 子运行 · 活动
    // 全从那一张取，取完就放 —— 没人开界面，整张图不常驻；界面随后开照它落的骨架起步，跟预读撞在同一趟上就共用那一张。
    // 留着那张图 · 盘上落过骨架 ⇒ 没变不读、变长了只读追加的那一截；同一份正在扫 ⇒ 等它。
    let fresh = prev == ReadCursor::default() && probe.is_none();
    if let Some(scans) = scans.filter(|_| fresh) {
        // 冷开一份没骨架的大记录（[`RecordScans::cold`]）：整份解析一遍要的时间跟着长度涨 ⇒ 先只数行交回（游标 · 行号 · 尾部说的那一态），
        // 内容帧就此放行；链 · 运行表 · 还没结果的调用整份扫完再补（[`fill_file`] → [`filled`]）。
        if scans.cold(&path) {
            let c = match scans.count(&path, family) {
                Ok(c) => c,
                Err(e) => {
                    return (
                        none(key, e.kind() == std::io::ErrorKind::NotFound),
                        None,
                        None,
                    )
                }
            };
            let done = FileDone {
                path: path.clone(),
                key: key.clone(),
                read: Some(FileRead {
                    cursor: ReadCursor {
                        consumed: c.end,
                        seen_len: c.seen,
                    },
                    tail: c.witness,
                    seq: c.lines,
                    chain: None,
                    calls: Vec::new(),
                }),
                gone: false,
                filling: true,
                bytes: 0,
            };
            let fill = FileFill {
                path,
                key,
                family,
                runs,
                scans,
            };
            return (done, c.said, Some(fill));
        }
        let lent = scans.lend(&path, family, |map| {
            read_of(map, session_id, runs.as_ref(), chain.is_some())
        });
        let (read, activity) = match lent {
            Ok(got) => got,
            Err(e) => {
                return (
                    none(key, e.kind() == std::io::ErrorKind::NotFound),
                    None,
                    None,
                )
            }
        };
        let done = FileDone {
            path: path.clone(),
            key,
            read: Some(read),
            gone: false,
            filling: false,
            // 扫描图读的记在它自己的账上（[`RecordScans::bytes_read`]）。
            bytes: 0,
        };
        return (done, activity, None);
    }
    // 接着此刻的游标读（重新宣告；没有扫描图的夹具从 0 读）⇒ 按块读（[`PrimeReader`]），不攒整份 —— 要的只是行数与说到子运行的那几行。
    // 「不在 ⇒ 丢游标 · 变短 / 改写 ⇒ 从 0 重数」与续读同一套；这里不出声：那句话由之后的 `process_jsonl` 说。
    let mut reader = match PrimeReader::open(&path, prev, probe.as_deref()) {
        Ok(r) => r,
        Err(Look::Gone) => return (none(key, true), None, None),
        Err(_) => return (none(key, false), None, None),
    };
    let from_zero = reader.from == 0;
    // 从 0 起 ⇒ 行号从 0 数、链从头记；否则接着此刻的计数与链。
    let start = if from_zero && (prev.consumed > 0 || prev.seen_len > 0) {
        0
    } else {
        seq
    };
    let mut c = if from_zero {
        crate::agents::mainline::Chain::default()
    } else {
        prev_chain.unwrap_or_default()
    };
    let mut seqs = SeqCounter::new();
    let mut cursor = ReadCursor {
        consumed: reader.from,
        seen_len: reader.from,
    };
    let mut tail = std::mem::take(&mut reader.probe);
    let mut n_lines = 0;
    // 到这一趟读完为止最后一件说了「此刻在干什么」的事（这一家的记录说这件事才问）。
    let mut activity = None;
    while let Some(block) = reader.next_block() {
        let Ok(block) = block else {
            // 读到一半出错：游标不装（至少一次语义，下一趟再来）；这一趟记的链一起扔掉。
            return (none(key, false), None, None);
        };
        // 每块恰好止于一个 `\n` ⇒ 当它是「读到这里为止」交给续读同一个扫描（数行），不会有残行。
        let (n, next) = count_new_lines_at(
            &block,
            cursor.consumed,
            cursor.consumed + block.len() as u64,
            cursor,
            &key_str,
            &mut seqs,
        );
        n_lines += n;
        cursor = next;
        // 这一块里派出 / 收场过的子运行补进运行簿（读完之后那一帧运行表带出去）。
        if let Some(r) = runs.as_ref() {
            r.prime(session_id, &block);
        }
        // 链事实补进链索引（读完之后那一帧主线外清单带出去）。
        if let Some(chain) = chain {
            for line in block.split(|&b| b == b'\n') {
                if let Some(f) = std::str::from_utf8(line)
                    .ok()
                    .and_then(|t| chain(&crate::agents::Line::new(t, 0)))
                {
                    c.load(f);
                }
            }
        }
        if let Some(said) = said_activity {
            // 子运行的记录不说主运行此刻在干什么（与续读那一路同一条：`send_line`）。
            let run_of = face.and_then(|f| f.run_of);
            let main = |line: &crate::agents::Line<'_>| {
                run_of.is_none_or(|f| line.value().and_then(f).is_none())
            };
            for line in block
                .split(|&b| b == b'\n')
                .filter_map(|l| std::str::from_utf8(l).ok())
            {
                let line = crate::agents::Line::new(line, 0);
                if let Some(a) = said(&line).filter(|_| main(&line)) {
                    activity = Some(a);
                }
            }
        }
        tail.extend_from_slice(&block);
        let drop = tail.len().saturating_sub(TAIL_PROBE as usize);
        tail.drain(..drop);
    }
    // 链事实整份记完才算一次（逐条算是平方：hot1）。
    c.settle();
    cursor.seen_len = reader.len.max(cursor.consumed);
    tracing::debug!(
        "primed {key_str}: cursor→{} (+{n_lines} lines suppressed, tail seq starts here; chain walked {})",
        cursor.consumed,
        c.walked()
    );
    let bytes = reader.probed + (reader.len - reader.from);
    (
        FileDone {
            path: path.clone(),
            key,
            read: Some(FileRead {
                cursor,
                tail,
                seq: start + n_lines as u64,
                chain: chain.map(|_| c),
                calls: Vec::new(),
            }),
            gone: false,
            filling: false,
            bytes,
        },
        activity,
        None,
    )
}

/// 从一张扫描图取预读要的那几样（照它起步那一路与冷开补齐那一路同一处）：游标 · 行号 · 链（这一家有链才要）·
/// 还没结果的调用 · 说到的子运行补进运行簿 · 最后说的那一态。
fn read_of(
    map: &crate::observe::record_scan::ScanMap,
    session_id: &str,
    runs: Option<&crate::observe::runs::RunTrack>,
    chain: bool,
) -> (FileRead, Option<crate::agents::SessionActivity>) {
    if let Some(r) = runs {
        r.prime_said(session_id, map.runs());
    }
    let read = FileRead {
        cursor: ReadCursor {
            consumed: map.end,
            seen_len: map.seen().max(map.end),
        },
        tail: map.witness().to_vec(),
        seq: map.lines(),
        chain: chain.then(|| map.chain().clone()),
        calls: map
            .facts
            .pending
            .iter()
            .filter_map(|p| Some((p.id.clone(), p.at_ms?)))
            .collect(),
    };
    (read, map.activity())
}

/// 冷开先数行那一趟留下的另一半（[`prime_file_cursor`] 交出、同一趟预读接着做）：整份扫一遍补链 · 运行表 · 还没结果的调用。
pub(crate) struct FileFill {
    path: PathBuf,
    key: PathBuf,
    family: Option<crate::observe::record_scan::Family>,
    runs: Option<crate::observe::runs::RunTrack>,
    scans: &'static crate::observe::record_scan::RecordScans,
}

/// 一份记录补齐交回的（[`filled`] 装回）：整份扫出的链（读不出 · 这一家没有链 ⇒ 没有）· 读到那一刻还没结果的调用。
pub(crate) struct FilledFile {
    path: PathBuf,
    key: PathBuf,
    chain: Option<crate::agents::mainline::Chain>,
    calls: Vec<(String, i64)>,
    /// 整份那一遍没扫成（读盘出错）。
    failed: bool,
}

/// 一条会话补齐交回本线程的（[`filled`] 装回）。
pub(crate) struct FillDone {
    sid: String,
    gen: u64,
    files: Vec<FilledFile>,
    /// 第一份记录整份扫出的最后说的那一态（第一份不是冷开的 ⇒ 数行那一趟已交过，这里没有）。
    activity: Option<crate::agents::SessionActivity>,
    facts: Option<crate::history::search_rules::LabelFacts>,
}

/// 补齐一份：整份扫（借着扫描图，借完不留 —— 界面同时在问就共用那一趟）。
fn fill_file(
    session_id: &str,
    f: FileFill,
) -> (FilledFile, Option<crate::agents::SessionActivity>) {
    let chain = f.family.and_then(|fam| fam.face.chain).is_some();
    let lent = f.scans.lend(&f.path, f.family, |map| {
        read_of(map, session_id, f.runs.as_ref(), chain)
    });
    match lent {
        Ok((read, activity)) => (
            FilledFile {
                path: f.path,
                key: f.key,
                chain: read.chain,
                calls: read.calls,
                failed: false,
            },
            activity,
        ),
        Err(e) => {
            tracing::debug!("fill of {} failed: {e}", f.path.display());
            (
                FilledFile {
                    path: f.path,
                    key: f.key,
                    chain: None,
                    calls: Vec::new(),
                    failed: true,
                },
                None,
            )
        }
    }
}

/// 预读交回了（本线程）：装回游标 · 指纹 · 行号 · 链索引，然后按这个次序出帧 ——
/// ① `session_primed`（读完了、从第几行起）② 名字 / 活动变了的 `session_status` ③ 运行表 · 主线外清单
/// ④ 预读期间长出来的行（对这几份记录当场续读一次：从预读停下处接着读 ⇒ 第一帧 `line` 的 `seq` ＝ ① 的 `lines`，之后连续）。
/// 这条会话已退休 / 又被重新宣告（代号对不上）⇒ 丢掉这一趟（它补进运行簿的那几笔一起摘）。
/// 冷开的那几份只数过行（`more`）⇒ 它们的链 · 运行表 · 主线外清单 · 还没结果的调用等补齐那一趟（[`filled`]），
/// 这期间读到的链事实先攒着（[`ReaderState::later`]）、状态一句不说；尾部那一截没说此刻在干什么 ⇒ 仍说「读记录中」。
fn primed(done: PrimeDone, state: &mut ReaderState, sink: &mut FrameSink) {
    let PrimeDone {
        sid,
        gen,
        files,
        activity,
        facts,
        more,
    } = done;
    // 池子空出一位（还有补齐那一趟 ⇒ 那一位它还占着，补齐交回时才空）。
    if !more {
        free_slot(state, sink);
    }
    if state.priming.get(&sid) != Some(&gen) {
        if !state.active_sids.contains(&sid) {
            state.book.forget(&sid);
        }
        return;
    }
    state.priming.remove(&sid);
    sink.priming.remove(&sid);
    if more {
        state.filling.insert(sid.clone(), gen);
    }
    if let Some(pool) = state.pool.as_ref() {
        let load = pool.pool.load();
        tracing::debug!(
            "prime landed for {sid}: {} still priming here, {} running now (high {}, pool {})",
            state.priming.len(),
            load.running(),
            load.high(),
            pool.pool.size()
        );
    }
    let mut paths = Vec::new();
    let mut calls = Vec::new();
    for f in files {
        state.prime_bytes += f.bytes;
        let key_str = f.key.to_string_lossy().into_owned();
        match f.read {
            Some(r) => {
                state.seqs.set(&key_str, r.seq);
                state.tails.insert(f.key.clone(), r.tail);
                state.offsets.insert(f.key.clone(), r.cursor);
                // 预读交回的就是一份快照（`session_primed`）：还在等长回旧高水位的那一格就此作废，之后的行照常上流。
                state.rewinds.remove(&f.key);
                if let Some(c) = r.chain {
                    state.branches.insert(f.key.clone(), c);
                }
                if f.filling {
                    state.later.insert(f.key.clone(), Vec::new());
                }
                calls.push(r.calls);
            }
            None if f.gone => forget_cursor(state, &f.key),
            None => {}
        }
        paths.push(f.path);
    }
    seed_calls(state, &sid, &calls);
    let path = state.bound(&sid).and_then(|e| e.path.clone());
    let lines = path
        .as_ref()
        .map(|p| state.seqs.peek(&path_key(Path::new(p)).to_string_lossy()));
    sink.send(Frame::SessionPrimed(crate::wire::SessionPrimed {
        sid: sid.clone(),
        path,
        lines,
    }));
    take_name(state, sink, &sid, facts);
    // 尾部那一截没说、整份还没扫 ⇒ 不改口（补齐时再说）。
    if !more || activity.is_some() {
        say_activity(state, sink, &sid, activity);
    }
    // 记录读完了：状态一句照记录写得出来了（宣告那一帧还没有）⇒ 补推一帧（还在补齐 ⇒ 补齐时再说，[`ReaderState::said_now`]）。
    note_said(&sid, state, sink);
    let jsonls: Vec<PathBuf> = paths
        .iter()
        .filter(|p| state.offsets.contains_key(&path_key(p)))
        .cloned()
        .collect();
    let ready: Vec<PathBuf> = jsonls
        .iter()
        .filter(|p| !state.later.contains_key(&path_key(p)))
        .cloned()
        .collect();
    runs_and_branches(state, sink, &sid, &ready);
    // 预读期间长出来的那一截（文件事件那时没读）。
    for p in &jsonls {
        process_jsonl(p, state, sink);
    }
}

/// 冷开那几份补齐了（本线程）：整份扫出的链接上数行之后攒着的那几条事实、算一次 · 还没结果的调用种上 · 名字 ·
/// 还在说「读记录中」的改口 · 状态一句 · 运行表与主线外清单补发。已出的行帧一帧不重发（行号从数行那一趟起就定了）。
/// 这条会话已退休 / 又被重新宣告（代号对不上）⇒ 丢掉这一趟。
fn filled(done: FillDone, state: &mut ReaderState, sink: &mut FrameSink) {
    let FillDone {
        sid,
        gen,
        files,
        activity,
        facts,
    } = done;
    free_slot(state, sink);
    if state.filling.get(&sid) != Some(&gen) {
        if !state.active_sids.contains(&sid) {
            state.book.forget(&sid);
        }
        return;
    }
    state.filling.remove(&sid);
    let mut paths = Vec::new();
    let mut calls = Vec::new();
    for f in files {
        // 整份那一遍没扫成：链整份才定 ⇒ 这一份的主线外清单照旧不答（攒着的留着，不从中段另起一条链冒充整份的）。
        if f.failed {
            continue;
        }
        // 攒着的不在了（文件不见了 · 从 0 重读过：链已照重读那一趟从头记）⇒ 这一份不补。
        let Some(later) = state.later.remove(&f.key) else {
            continue;
        };
        if let Some(mut c) = f.chain {
            // 整份扫可能读过了数行那一刻：重叠的那几条链上已有（保首见），之后的照文件序接上。
            for fact in later {
                c.load(fact);
            }
            c.settle();
            state.branches.insert(f.key.clone(), c);
        }
        calls.push(f.calls);
        paths.push(f.path);
    }
    seed_calls(state, &sid, &calls);
    take_name(state, sink, &sid, facts);
    if state.reading.contains(&sid) {
        say_activity(state, sink, &sid, activity);
    }
    note_said(&sid, state, sink);
    runs_and_branches(state, sink, &sid, &paths);
}

/// 预读交回的那一趟分到哪：读完（冷开的只数过行）[`primed`] · 补齐 [`filled`]。
fn landed(l: Landed, state: &mut ReaderState, sink: &mut FrameSink) {
    match l {
        Landed::Primed(d) => primed(d, state, sink),
        Landed::Filled(d) => filled(d, state, sink),
    }
}

/// 池子空出一位 ⇒ 按此刻的名单交下一份（不论这一趟认不认得上）。
fn free_slot(state: &mut ReaderState, sink: &FrameSink) {
    if let Some(pool) = state.pool.as_mut() {
        pool.in_flight = pool.in_flight.saturating_sub(1);
    }
    dispatch_primes(state, sink);
}

/// 读到游标时还没结果的调用种进这条会话的配对表：记录新的在前 ⇒ 倒着种，满了丢的是最早那份里最早的。
fn seed_calls(state: &mut ReaderState, sid: &str, calls: &[Vec<(String, i64)>]) {
    let clock = state.clocks.entry(sid.to_string()).or_default();
    for (id, at) in calls.iter().rev().flatten() {
        clock.seed(id, *at);
    }
}

/// 记录里读出的名字那几样换上（变了推一帧）。
fn take_name(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    sid: &str,
    facts: Option<crate::history::search_rules::LabelFacts>,
) {
    let Some(mut f) = facts else {
        return;
    };
    let custom = state.custom_title(sid);
    state.renamed(
        sid,
        |e| {
            f.project_dir = f.project_dir.take().or_else(|| e.project_dir.clone());
            f.custom = custom.clone();
            f.bg_name = e.bg_name.clone();
            // 是不是后台照进程状态文件（宣告那一下判的），不照记录；分叉来的记录里说了 ⇒ 记上，读到过的不丢。
            f.background = e.background;
            f.forked |= e.forked;
            let changed = *e != f;
            *e = f.clone();
            changed
        },
        sink,
    );
}

/// 那一家没有进程状态文件说此刻在干什么 ⇒ 当前那份记录里最后一件说了的事（适配层 `RecordFace.activity` 翻）。
fn say_activity(
    state: &mut ReaderState,
    sink: &mut FrameSink,
    sid: &str,
    activity: Option<crate::agents::SessionActivity>,
) {
    let unsaid = state
        .sessions
        .values()
        .filter(|e| e.sid == sid)
        .all(|e| e.activity.is_none());
    let was_reading = state.reading.remove(sid);
    match (activity, unsaid) {
        (Some(a), true) => note_activity(sid, a, state, sink),
        // 宣告时说的是「读记录中」、读完记录也没说 ⇒ 改口说不清（不留着一句已经不成立的话）。
        (None, true) if was_reading => send_face(state, sink, sid, true),
        _ => {}
    }
}

/// 这个会话此刻已有的子运行（宣告之前就派出去的那几个）：收进来、从头读一遍，有就发一帧运行表；
/// 历史里已经有主线外的 ⇒ 整份发一次（之后变了才发）。
fn runs_and_branches(state: &mut ReaderState, sink: &mut FrameSink, sid: &str, paths: &[PathBuf]) {
    let mut runs_changed = false;
    for p in paths {
        runs_changed |= adopt_runs(state, sid, p);
    }
    if runs_changed || state.book.has_runs(sid) {
        sink.send(state.runs_frame(sid));
    }
    for p in paths {
        if state
            .branches
            .get(&path_key(p))
            .is_some_and(|c| !c.off().is_empty())
        {
            send_branch(state, sink, sid, p, true);
        }
    }
}

/// 预读的线程池：各会话并行（上限按 CPU 数），一条会话一趟、趟内照顺序读。做完经 watcher 的事件通道交回（`WatchEvent::Primed`）。
/// 池子里的线程只阻塞在任务队列上（[`crate::common::par::Pool`]），不睡、不定时。
/// 排队在本线程（[`dispatch_primes`] 按名单挑），池子里同时至多线程数那么多份 ⇒ 名单一变就能改先后，已交出去的不撤。
pub(crate) struct PrimePool {
    pool: crate::common::par::Pool<PrimeJob>,
    /// 还没交出去的（宣告的先后）。
    queue: std::collections::VecDeque<PrimeJob>,
    /// 交出去了、还没交回的份数。
    in_flight: usize,
}

impl PrimePool {
    fn start(events: std::sync::mpsc::Sender<WatchEvent>) -> Self {
        PrimePool {
            pool: crate::common::par::Pool::new("record-prime", move |job| {
                run_prime(job, &mut |l| {
                    events.send(WatchEvent::Primed(l)).discard(Why::PeerGone); // watcher 已停：这一趟预读的结果没人要
                });
            }),
            queue: std::collections::VecDeque::new(),
            in_flight: 0,
        }
    }
}

/// 冷接宣告那一趟每次至多读多少字节（一行比它长就接着读，直到那一行读完）。
const PRIME_BLOCK: usize = 1 << 20;

/// 冷接宣告那一趟的读者：从游标读到最后一个整行，**按块交出**（每块止于一个 `\n`；末尾的残行不交，留给续读）。
/// 起读处与续读（[`read_tail_from`]）同一套：变短 ⇒ 从 0；游标之前的末尾指纹对不上 ⇒ 从 0。
struct PrimeReader {
    file: RoFile,
    /// 从哪一处起读。
    from: u64,
    /// 起读处之前那几个指纹字节（从 0 起 ⇒ 空）。
    probe: Vec<u8>,
    /// 核指纹读了几个字节（对不上也读了）。
    probed: u64,
    /// 到此刻读到的长度（读完才是这一趟看到的文件长度）。
    len: u64,
    carry: Vec<u8>,
    done: bool,
}

impl PrimeReader {
    /// 不在 ⇒ `Err(Look::Gone)`；读不出 ⇒ `Err(Look::Unreadable)`。
    fn open(path: &Path, cursor: ReadCursor, tail: Option<&[u8]>) -> Result<Self, Look> {
        use std::io::{Read, Seek, SeekFrom};
        let meta_len = match Ro::metadata(path) {
            Ok(m) => m.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Look::Gone),
            Err(_) => return Err(Look::Unreadable),
        };
        let mut file = Ro::open(path).map_err(|_| Look::Unreadable)?;
        let mut from = 0;
        let mut probe = Vec::new();
        let mut probed = 0;
        if meta_len >= cursor.seen_len {
            let consumed = cursor.consumed.min(meta_len);
            let k = TAIL_PROBE.min(consumed);
            let mut got = vec![0u8; k as usize];
            file.seek(SeekFrom::Start(consumed - k))
                .and_then(|_| file.read_exact(&mut got))
                .map_err(|_| Look::Unreadable)?;
            probed = k;
            if tail.is_none_or(|t| t == got.as_slice()) {
                from = consumed;
                probe = got;
            }
        }
        file.seek(SeekFrom::Start(from))
            .map_err(|_| Look::Unreadable)?;
        Ok(Self {
            file,
            from,
            probe,
            probed,
            len: from,
            carry: Vec::new(),
            done: false,
        })
    }

    /// 下一块整行（读出错 ⇒ `Err`，之后不再有块）；读完 ⇒ `None`。
    fn next_block(&mut self) -> Option<Result<Vec<u8>, ()>> {
        use std::io::Read;
        let mut buf = vec![0u8; PRIME_BLOCK];
        while !self.done {
            let n = match self.file.read(&mut buf) {
                Ok(0) => {
                    self.done = true;
                    break;
                }
                Ok(n) => n,
                Err(_) => {
                    self.done = true;
                    return Some(Err(()));
                }
            };
            self.len += n as u64;
            self.carry.extend_from_slice(&buf[..n]);
            if let Some(last) = self.carry.iter().rposition(|&b| b == b'\n') {
                let rest = self.carry.split_off(last + 1);
                return Some(Ok(std::mem::replace(&mut self.carry, rest)));
            }
        }
        None
    }
}

/// 这台 watcher 的发帧口：**整台一份**的那几样（会话账本 · 预读还没交回的会话）＋ **每条连接一份**的投影（[`Sub`]）。
///
/// 每一帧先过整台那一层一次（预读没交回的会话的内容帧拦下；会话账本决定它自己发不发、紧跟着补发哪几帧），
/// 再逐条连接按那条连接的名单投进它自己的有界通道（各自记丢帧，`Overflow` 按连接说）。
struct FrameSink {
    /// 此刻接着的连接（[`join`] 加、`Leave` 摘；通道关了的投帧时顺手摘）。
    subs: Vec<Sub>,
    /// 整台的会话账本（`observe::session_ledger`）：每一帧发出去之前过它，
    /// 它补发可重连 / 已结束的成品帧、压住 `sessions_replayed` 直到第一份 tmux 快照。生产由 [`watch_loop`] 装上；
    /// 夹具走 [`FrameSink::new`] 不装（它们钉的是 watcher 自己发的帧）。
    ledger: Option<crate::observe::session_ledger::SessionLedger>,
    /// 预读还没交回的会话：它们的整行帧（[`Frame::content_of`]）一帧不发（[`start_prime`] 加、[`primed`] 摘）。
    priming: HashSet<String>,
    /// 起好的会话报到没有（`observe::arrivals`）：每一帧发出去之前过它。
    arrivals: crate::observe::arrivals::Arrivals,
    /// 这台会话清单的节点（`history::list_node`）：扇出去的帧说的事让清单里某一行变了 ⇒ 响它（生产 ＝ 本进程那一份；夹具各一份）。
    list: std::sync::Arc<crate::history::list_node::ListNode>,
    /// 扇出去的会话帧折成的那一本（生产 ＝ 本进程那一份，[`faces_here`] 读它；夹具各一份）。
    faces: std::sync::Arc<std::sync::Mutex<Faces>>,
}

/// 一条流连接在这台 watcher 上的投影：它的有界通道 · 它的名单 · 它欠的丢帧账。
///
/// 通道满（写端 / SSH 管道堵了）⇒ 照样 `try_send`、不阻塞读循环，丢了的记账：行只计数（还在记录里，重开可看）；
/// 别的（会话状态 · 清单报完 · 运行表 · 主线外清单 · `changed` …）一次差分的结果、别处没有 ⇒ 记「要重新对齐」。
/// 通道一通，先推一帧 [`Frame::Overflow`]（那一句），要对齐的再欠一次就地重报（[`FrameSink::take_realign`] → [`report_to`]）。
pub(crate) struct Sub {
    id: u64,
    tx: FrameTx,
    /// 这条连接看的那一台的时区（按连接现写的那几帧用）。
    tz: crate::common::time::Tz,
    /// 上一次 `overflow` 之后丢了几行。
    lines_lost: u64,
    /// 上一次 `overflow` 之后丢过行以外的帧（重报才对得上）。
    realign: bool,
    /// 丢过的 `changed`（主题 · 键）：重报里各再发一帧（不带体，客户端照常重问）。
    changed_lost: HashSet<(Topic, Option<String>)>,
    /// `overflow` 已推出去、欠这条连接一次就地重报。
    owes_report: bool,
    /// 这条流此刻在看哪几个会话（`stream-watch` 报的）：`None` ＝ 没报过 ＝ 全看。
    /// 不在名单里的会话，它的整行帧（[`Frame::content_of`]）不投给这条连接，别的帧不挑。
    watching: Option<HashSet<String>>,
    /// 这条连接要哪几个会话的主线外清单（`stream-watch.branch`，只算在看的）：不在里面的会话，清单一帧不投给它。
    branching: HashSet<String>,
    /// 丢过它一帧 `session_branch` 的那几份记录（路径）：只发变了的那一截，丢了一帧手上的就对不上 ⇒ 下一次给整份（[`FrameSink::branch`]）。
    branch_stale: HashSet<String>,
    /// 刚要起清单、还没给它发过的那几份记录：它交回的手上那份（路径 ⇒ 条数 · 摘要）。头一次给它这份时照它只补缺的那一截，用完即摘。
    branch_held: HashMap<String, (u64, String)>,
    /// 它手上留着、要说清去向的会话（`stream-watch.kept`，整份换）。
    kept: BTreeSet<String>,
    /// 其中已经答过已结束的（[`FrameSink::settle_kept`]；不在 `kept` 里了就摘）。
    kept_answered: BTreeSet<String>,
    /// 别台那条流上挤丢过帧、欠一格的那几台（那台 ⇒ 欠的是 `ended`）：下一帧之前先补（[`Sub::push`]）。
    relays_owed: BTreeMap<String, bool>,
    /// 这条连接要折好的成品（attach 行 `folded`，桌面壳）⇒ 推给它的帧折成的那一本（这条连接收到什么，这一本就折什么）：
    /// 改整条的那几种之后紧跟一帧 `session_seats`（[`SessionBook::step`]）。不要 ⇒ `None`，一帧不多。
    /// 不是整台一本：清单报完后答已结束（[`FrameSink::settle_kept`]）、接上来那一份（[`report_to`]）都是只给这一条的帧。
    book: Option<SessionBook>,
    /// 一帧 `session_seats` 挤丢了：欠这条连接一份整本，下一帧之前先补。
    seats_owed: bool,
    /// 这条连接的未读：不在它名单里的会话、从离开名单（或接上）那一刻起扇过几行该建卡的记录；进名单清零。
    unseen: HashMap<String, u64>,
    /// 上一次给它的那几句未读（没有的不在）：字变了才再给。
    unread_told: HashMap<String, crate::common::cells::Words>,
    /// 这一批里未读数动过的那几个（[`Sub::settle_unread`] 一批末了照它给）。
    unread_moved: BTreeSet<String>,
}

impl FrameSink {
    /// 生产那一份：带会话账本，起步没有连接（[`join`] 接上来）。
    fn hub() -> Self {
        FrameSink {
            subs: Vec::new(),
            ledger: Some(crate::observe::session_ledger::SessionLedger::new()),
            priming: HashSet::new(),
            arrivals: crate::observe::arrivals::Arrivals::default(),
            list: crate::history::list_node::node().clone(),
            faces: FACES.get_or_init(std::sync::Arc::default).clone(),
        }
    }

    /// 一份 tmux 观测从这一刻起了（交会话账本：此前摘除的等它回来裁去向）。
    fn observing(&mut self) {
        if let Some(l) = self.ledger.as_mut() {
            l.observing();
        }
    }

    /// 会话账本在等一份还没起的 tmux 观测。
    fn awaits_observation(&self) -> bool {
        self.ledger.as_ref().is_some_and(|l| l.awaits_observation())
    }

    /// 一份 tmux 观测：只交会话账本（有的话），它补发的成品帧照常发；观测本身不上线。
    fn tmux(&mut self, obs: TmuxObservation) {
        let Some(l) = self.ledger.as_mut() else {
            return;
        };
        let (raw, observation) = observation_parts(obs);
        let out = l.on_tmux(&raw, observation);
        crate::history::live_table::set_reconnectable(l.reconnectable());
        let released = out.iter().any(|f| matches!(f, Frame::SessionsReplayed(_)));
        for f in out {
            self.fan(f);
        }
        // 清单这一刻才放出去：之前报上来的手上留着的，现在答得了（排在清单后面）。
        if released {
            let ids: Vec<u64> = self.subs.iter().map(|s| s.id).collect();
            for id in ids {
                self.settle_kept(id);
            }
        }
    }

    /// 这条连接手上留着、还没答过的会话：那台清单已报完、账上没有它（不活 · 不可重连 · 不在等裁）⇒ 只给它一帧已结束
    /// （与别处发的已结束同一句）。活的 · 可重连的接上那一份里已说过；等裁的裁了照常扇给每条连接。清单没报完 ⇒ 等放出那一刻再答。
    fn settle_kept(&mut self, id: u64) {
        let Some(l) = self.ledger.as_mut().filter(|l| l.listed()) else {
            return;
        };
        let Some(s) = self.subs.iter_mut().find(|s| s.id == id) else {
            return;
        };
        let due: Vec<String> = s
            .kept
            .iter()
            .filter(|sid| !s.kept_answered.contains(*sid) && !l.knows(sid))
            .cloned()
            .collect();
        for sid in due {
            s.kept_answered.insert(sid.clone());
            l.said_ended(&sid);
            s.push(Frame::session_left(
                sid,
                crate::wire::Life::Ended,
                None,
                None,
            ));
        }
    }

    /// 问过一条的记录在不在：交会话账本，它翻了的那一帧给每条连接。
    fn record_seen(&mut self, sid: &str, present: bool) {
        let out = match self.ledger.as_mut() {
            Some(l) => l.on_record(sid, present),
            None => Vec::new(),
        };
        for f in out {
            self.fan(f);
        }
    }

    /// 宣告一条活会话：接进去有没有意义先交会话账本（它离开「活」的那几张脸照它），再发线上那一帧。
    fn announce(&mut self, a: Added) {
        if let Some(l) = self.ledger.as_mut() {
            l.announced(&a.wire.sid, a.attachable);
        }
        self.send(Frame::SessionAdded(a.wire));
    }

    /// 认定的那个进程带出的那几格变了（改认 [`rebind`] · 容器 / 接进去有没有意义变了 [`rehouse`]）：交会话账本（离开「活」的那几张脸照它）。不发帧。
    fn rebound(&mut self, a: &Added) {
        if let Some(l) = self.ledger.as_mut() {
            l.announced(&a.wire.sid, a.attachable);
            l.held(
                &a.wire.sid,
                a.wire.container.as_ref(),
                a.wire.face.account.as_deref(),
            );
        }
    }

    /// 发一帧：预读没交回的会话的内容帧拦下；再过会话账本（有的话）—— 它决定这一帧自己发不发、紧跟着补发哪几帧。
    fn send(&mut self, frame: Frame) {
        if frame
            .content_of()
            .is_some_and(|sid| self.priming.contains(sid))
        {
            return;
        }
        self.arrivals.on_frame(&frame);
        let (pass, extra) = match self.ledger.as_mut() {
            Some(l) => {
                let got = l.on_frame(&frame);
                crate::history::live_table::set_reconnectable(l.reconnectable());
                got
            }
            None => (true, Vec::new()),
        };
        if pass {
            self.fan(frame);
        }
        for f in extra {
            self.fan(f);
        }
    }

    /// 按连接现写的一帧（体按各连接的时区写，如任务清单变了那一帧）：不过会话账本（它只看会话那几帧）。
    fn send_each(&mut self, make: impl Fn(&crate::common::time::Tz) -> Frame) {
        for s in &mut self.subs {
            let f = make(&s.tz);
            if s.wants(&f) {
                s.push(f);
            }
        }
        self.subs.retain(|s| !s.tx.is_closed());
    }

    /// 只给一条连接（名单补发 · 接上来那一份）：不过会话账本、不看名单。
    fn send_to(&mut self, id: u64, frame: Frame) {
        if let Some(s) = self.subs.iter_mut().find(|s| s.id == id) {
            s.push(frame);
        }
    }

    /// 只给一条连接、照它的名单（接上来那一份里的运行表）：不过会话账本。
    fn send_wanted(&mut self, id: u64, frame: Frame) {
        if let Some(s) = self.subs.iter_mut().find(|s| s.id == id && s.wants(&frame)) {
            s.push(frame);
        }
    }

    /// 逐条连接按名单投（最后一条拿原帧，前面的拿副本）；通道关了的连接顺手摘掉。说的事让清单里那一行变了 ⇒ 先响清单的节点（没人连着也响）；
    /// 会话那几帧折进这台那一本（[`faces_here`]，没人连着也折；收场那一帧就摘）。
    fn fan(&mut self, frame: Frame) {
        if let Some(sid) = row_moved_by(&frame) {
            self.list.moved(Some(sid));
        }
        self.faces
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take(&frame);
        for s in &mut self.subs {
            s.count_unseen(&frame);
        }
        let to: Vec<usize> = (0..self.subs.len())
            .filter(|&i| self.subs[i].wants(&frame))
            .collect();
        if let Some((&last, rest)) = to.split_last() {
            for &i in rest {
                self.subs[i].push(frame.clone());
            }
            self.subs[last].push(frame);
        }
        self.subs.retain(|s| !s.tx.is_closed());
    }

    /// 一份记录的主线外清单变了：给在看它的每条连接发「前 `kept` 条照旧，其后是这些」（`kept` 是段首；按页切几帧，[`Frame::branch_pages`]）；
    /// 丢过这份一帧的连接（[`Sub::push`] 记下的）手上的对不上 ⇒ 给它整份。预读没交回的会话不发（同 [`Self::send`]）。
    fn branch(&mut self, sid: &str, path: &str, (off, runs): BranchList<'_>, kept: usize) {
        if self.priming.contains(sid) {
            return;
        }
        let delta = Frame::branch_pages(sid, path, off, runs, kept);
        let mut whole: Option<Vec<Frame>> = None;
        for s in &mut self.subs {
            if !delta.first().is_some_and(|f| s.wants(f)) {
                continue;
            }
            let frames = if s.branch_held.contains_key(path) {
                // 刚要起这份、预读那会儿没发成：照它交回的手上那份补（[`Sub::held_at`]）。
                let at = s.held_at(path, (off, runs));
                Frame::branch_pages(sid, path, off, runs, at)
            } else if s.branch_stale.remove(path) {
                whole
                    .get_or_insert_with(|| Frame::branch_pages(sid, path, off, runs, 0))
                    .clone()
            } else {
                delta.clone()
            };
            for f in frames {
                s.push(f);
            }
        }
        self.subs.retain(|s| !s.tx.is_closed());
    }

    /// 给那一条连接这份记录的主线外清单（它刚要起这份）：它交回的手上那份前缀没动、也没丢过帧 ⇒ 只发它缺的那一截
    /// （`at` ＝ 它手上的条数）；否则整份。
    fn branch_to(&mut self, id: u64, sid: &str, path: &str, (off, runs): BranchList<'_>) {
        if let Some(s) = self.subs.iter_mut().find(|s| s.id == id) {
            let at = s.held_at(path, (off, runs));
            for f in Frame::branch_pages(sid, path, off, runs, at) {
                s.push(f);
            }
        }
    }

    /// 一批末了（watcher 每处理完一件）：各条连接未读动过的那几个，字变了给它一帧。
    fn settle_unread(&mut self) {
        for s in &mut self.subs {
            s.settle_unread();
        }
        self.subs.retain(|s| !s.tx.is_closed());
    }

    /// `overflow` 已推出去、欠一次就地重报的那几条连接（取走即清）。
    fn take_realign(&mut self) -> Vec<u64> {
        self.subs
            .iter_mut()
            .filter_map(|s| std::mem::take(&mut s.owes_report).then_some(s.id))
            .collect()
    }

    /// 那条连接走了。
    fn leave(&mut self, id: u64) {
        self.subs.retain(|s| s.id != id);
    }
}

/// 这一帧说的事会让这台会话清单里哪一行变（宣告 · 结束 · 名字 / 状态 · 记录长了 · 记录没了 / 从头重读）；别的帧 ⇒ `None`。
fn row_moved_by(frame: &Frame) -> Option<&str> {
    match frame {
        Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })
        | Frame::SessionStatus(crate::wire::SessionStatus { sid, .. })
        | Frame::SessionLeft(crate::wire::SessionLeft { sid, .. }) => Some(sid),
        Frame::Line(crate::wire::Line { session_id, .. })
        | Frame::SessionFileGone(crate::wire::SessionFileGone { session_id, .. })
        | Frame::SessionFileReread(crate::wire::SessionFileReread { session_id, .. }) => {
            Some(session_id)
        }
        _ => None,
    }
}

impl Sub {
    pub(crate) fn new(id: u64, tx: FrameTx, tz: crate::common::time::Tz) -> Self {
        Sub {
            id,
            tx,
            tz,
            lines_lost: 0,
            realign: false,
            changed_lost: HashSet::new(),
            owes_report: false,
            watching: None,
            branching: HashSet::new(),
            branch_stale: HashSet::new(),
            branch_held: HashMap::new(),
            kept: BTreeSet::new(),
            kept_answered: BTreeSet::new(),
            relays_owed: BTreeMap::new(),
            book: None,
            seats_owed: false,
            unseen: HashMap::new(),
            unread_told: HashMap::new(),
            unread_moved: BTreeSet::new(),
        }
    }

    /// 这条连接要折好的成品（[`Sub::book`]）。
    pub(crate) fn folded(mut self) -> Self {
        self.book = Some(SessionBook::default());
        self
    }

    /// 这条连接手上这份记录的主线外清单从第几条起要补：它交回的那份（[`Self::branch_held`]，用完即摘）前缀摘要对得上、
    /// 这条连接也没丢过它的帧 ⇒ 它手上的条数（不到全长 ⇒ 挪到段首：最后那一段可能长了，[`crate::wire::run_head`]）；否则 0（整份）。
    fn held_at(&mut self, path: &str, (off, runs): BranchList<'_>) -> usize {
        let stale = self.branch_stale.remove(path);
        match self.branch_held.remove(path) {
            Some((n, sum)) if !stale => usize::try_from(n)
                .ok()
                .filter(|&n| n <= off.len() && crate::wire::branch_sum(&off[..n]) == sum)
                .map_or(0, |n| {
                    if n == off.len() {
                        n
                    } else {
                        crate::wire::run_head(runs, n)
                    }
                }),
            _ => 0,
        }
    }

    /// 这条连接要不要这一帧（只挑整行帧：名单外的会话不投）。
    fn wants(&self, frame: &Frame) -> bool {
        if let Frame::SessionBranch(crate::wire::SessionBranch { sid, .. }) = frame {
            return self.branching.contains(sid);
        }
        match (&self.watching, frame.content_of()) {
            (Some(w), Some(sid)) => w.contains(sid),
            _ => true,
        }
    }

    /// 扇出来一行（[`FrameSink::fan`]，不论投不投给它）：该建卡、那个会话又不在它名单里 ⇒ 它的未读加一。没报过名单（全看）⇒ 不数。
    fn count_unseen(&mut self, frame: &Frame) {
        let Frame::Line(crate::wire::Line {
            session_id,
            record: Some(r),
            ..
        }) = frame
        else {
            return;
        };
        if r.rec.draw != cmd_wire::sessions::record::Draw::Card {
            return;
        }
        if self
            .watching
            .as_ref()
            .is_none_or(|w| w.contains(session_id))
        {
            return;
        }
        *self.unseen.entry(session_id.clone()).or_default() += 1;
        self.unread_moved.insert(session_id.clone());
    }

    /// 名单换成 `next`：在里面的那几个清零（离开名单那一刻起从 0 数，不另记）。
    fn seen(&mut self, next: &HashSet<String>) {
        for sid in next {
            if self.unseen.remove(sid).is_some() || self.unread_told.contains_key(sid) {
                self.unread_moved.insert(sid.clone());
            }
        }
    }

    /// 一批末了：未读动过的那几个，写好的字变了就给它一帧（[`SessionUnread::counted`] 是唯一的写法）。
    fn settle_unread(&mut self) {
        for sid in std::mem::take(&mut self.unread_moved) {
            let n = self.unseen.get(&sid).copied().unwrap_or(0);
            let u = cmd_wire::frame::SessionUnread::counted(&sid, n);
            if u.said.as_ref() == self.unread_told.get(&sid) {
                continue;
            }
            match &u.said {
                Some(said) => self.unread_told.insert(sid, said.clone()),
                None => self.unread_told.remove(&sid),
            };
            self.push(Frame::SessionUnread(u));
        }
    }

    /// 此刻给过它的那几句未读（重报那一份里再给一遍）。
    fn unread_now(&self) -> Vec<Frame> {
        let mut v: Vec<(&String, &crate::common::cells::Words)> = self.unread_told.iter().collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v.into_iter()
            .map(|(sid, said)| {
                Frame::SessionUnread(cmd_wire::frame::SessionUnread {
                    sid: sid.clone(),
                    said: Some(said.clone()),
                })
            })
            .collect()
    }

    /// 别台那条流上的一帧没投成：欠那台一格（丢了一行 ⇒ `gap`；断了的那一帧 ⇒ `ended`，断了比丢一行大）。
    fn owe_relay(&mut self, r: &Relayed) {
        let ended = matches!(r, Relayed::Ended { .. });
        *self.relays_owed.entry(r.machine().to_string()).or_default() |= ended;
    }

    /// 推一帧；要成品的连接先把它折进自己那一本，改了整条 ⇒ 紧跟一帧 `session_seats`（[`Sub::book`]）。
    fn push(&mut self, frame: Frame) {
        let seats = self.book.as_mut().and_then(|b| b.step(&frame));
        self.put(frame);
        if let Some(s) = seats {
            self.put(Frame::SessionSeats(s));
        }
    }

    /// 把欠着的那份整本补上（[`Sub::seats_owed`]）；补不上 ⇒ 接着欠。回 `false` ＝ 通道关了。
    fn pay_seats(&mut self) -> bool {
        if !self.seats_owed {
            return true;
        }
        let Some(whole) = self.book.as_ref().map(SessionBook::whole) else {
            self.seats_owed = false;
            return true;
        };
        match self.tx.try_send(Frame::SessionSeats(whole)) {
            Ok(()) => self.seats_owed = false,
            Err(mpsc::error::TrySendError::Full(_)) => {}
            Err(mpsc::error::TrySendError::Closed(_)) => return false,
        }
        true
    }

    /// 发一帧；先补欠着的那一帧 `overflow`（客户端最晚在下一帧之前知道丢过）。通道还满 ⇒ 接着欠；关了 ⇒ 不说（连接摘掉）。
    fn put(&mut self, frame: Frame) {
        if self.lines_lost > 0 || self.realign {
            match self
                .tx
                .try_send(Frame::overflow(self.lines_lost, self.realign))
            {
                Ok(()) => {
                    tracing::warn!(
                        "frame channel recovered: {} line(s) lost{}",
                        self.lines_lost,
                        if self.realign {
                            ", reporting again"
                        } else {
                            ""
                        }
                    );
                    self.owes_report |= self.realign;
                    self.lines_lost = 0;
                    self.realign = false;
                }
                Err(mpsc::error::TrySendError::Full(_)) => {}
                Err(mpsc::error::TrySendError::Closed(_)) => return,
            }
        }
        // 别台那条流上欠着的那几格先补；还补不上 ⇒ 那几台的帧接着欠（不许越过欠着的那一格先到）。
        for (machine, ended) in std::mem::take(&mut self.relays_owed) {
            let owed = if ended {
                Relayed::Ended {
                    machine: machine.clone(),
                }
            } else {
                Relayed::Gap {
                    machine: machine.clone(),
                }
            };
            match self.tx.try_send(Frame::Relayed(owed)) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    self.relays_owed.insert(machine, ended);
                    continue;
                }
                Err(mpsc::error::TrySendError::Closed(_)) => return,
            }
            // 丢的可能是那台的一格会话成品：补 `gap` 时紧跟那台此刻的整本（断了的那台不补：下一条连接从 hello 起重给）。
            let whole = (!ended)
                .then(|| RELAYED_WHOLE.get().and_then(|f| f(&machine)))
                .flatten();
            if let Some(seats) = whole {
                match self.tx.try_send(Frame::Relayed(Relayed::Seats {
                    machine: machine.clone(),
                    seats,
                })) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        self.relays_owed.insert(machine, false);
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => return,
                }
            }
        }
        if !self.pay_seats() {
            return;
        }
        if let Frame::Relayed(r) = &frame {
            if self.relays_owed.contains_key(r.machine()) {
                self.owe_relay(r);
                return;
            }
        }
        // 还欠着整本：这一格增量不发（整本里都有）。
        if self.seats_owed && matches!(frame, Frame::SessionSeats(_)) {
            return;
        }
        match self.tx.try_send(frame) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(frame)) => {
                match &frame {
                    Frame::Relayed(r) => self.owe_relay(r),
                    Frame::SessionSeats(_) => self.seats_owed = true,
                    Frame::Changed(c) => {
                        self.changed_lost
                            .insert((c.topic(), c.key().map(str::to_string)));
                        self.realign = true;
                    }
                    Frame::SessionBranch(crate::wire::SessionBranch { path, .. }) => {
                        self.branch_stale.insert(path.clone());
                        self.realign = true;
                    }
                    f if f.loss_is_recoverable() => self.lines_lost += 1,
                    _ => self.realign = true,
                }
                tracing::warn!(
                    "frame channel full (cap {} bytes); dropping a frame \
                     ({} line(s) lost so far, realign {})",
                    CHANNEL_MAX_BYTES.bytes,
                    self.lines_lost,
                    self.realign
                );
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                // Writer gone. The sink drops this connection on its next fan-out.
            }
        }
    }
}

/// `true` for a `sessions/<PID>.json` file. We only ever feed this paths under
/// the sessions dir, so an extension check suffices.
fn is_session_json(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "json")
}

// 判据夹具（不等地取一帧 · 夹具那一份发帧口 · 读者 · 在跑名单的耳朵）：本包的判据与上层判据经 `test-support` 共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/observe/watcher_support.rs"]
#[expect(
    clippy::disallowed_methods,
    reason = "测试档夹具在沙箱目录里写记录与事实文件（同各包测试段放开碰盘）"
)]
pub mod test_support;

#[cfg(test)]
#[path = "../../../tests/backend/observe/watcher_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/observe/watcher_lines_tests.rs"]
mod lines_tests;

#[cfg(test)]
#[path = "../../../tests/backend/observe/branch_runs_tests.rs"]
mod branch_runs_tests;

#[cfg(test)]
#[path = "../../../tests/backend/observe/watcher_watch_tests.rs"]
mod watch_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "../../../tests/backend/observe/watcher_writer_tests.rs"]
mod writer_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "../../../tests/backend/observe/watcher_prime_tests.rs"]
mod prime_tests;
