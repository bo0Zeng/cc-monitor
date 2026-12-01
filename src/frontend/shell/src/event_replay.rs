//! 事件持久化重播：解决前端 F5 刷新后状态丢失的问题。也是会话内容流的「句柄」那一侧：
//! 主界面经通道 `subscribe` 订的那条流，由本文件按 credit 交格（见下「订阅」）。
//!
//! ## 顺序保证（P5.4 B 重构后）
//!
//! **前端 RecordTimeline 按 seq 自动排序**——后端 emit 顺序不再影响视觉。
//! 之前为了"顺序保证"需要的 `replaying` flag + catch-up tail + 持锁 emit
//! 全部删除。分块补读期间新到的行照常进会话流（`session-lines`），
//! 前端 timeline.insert 按 seq 自动放到正确位置（INVARIANT § 9 不再需要后端
//! 单独维护，由 seq 单调性保证）。
//!
//! 历史背景：v2.3.0 引入 chunked emit 后曾出现"replay 期间用户敲键 → 新行被
//! 吞到 F5 才出现"，靠加 replaying flag + catch-up 兜（P0.1 修），但代价是
//! 状态机更复杂。B 重构后 seq 一举消除这层。
//!
//! ## 容量
//!
//! **一档**：每个会话只留 seq 最高的 [`REPLAY_TAIL_KEEP`] 条（修剪有 [`TRIM_SLACK`] 的
//! 摊还余量 ⇒ 单会话上界 `KEEP + SLACK`）。丢掉的正文前端要得回来，两条路：
//!
//! | tab | 丢掉的正文从哪回来 |
//! |---|---|
//! | 接上了骨架 | 骨架滚到那里时按**字节**取（`read_session_range`，边界取自索引） |
//! | 没接骨架（后台 tab · 老后端 · seq 对不上的） | 往上翻过了账本最老那一条时按**行号**取（`read_session_lines`，后端 `history-lines`） |
//!
//! 修剪不分档：按行号取得回，「无处可回」不存在。
//!
//! ⚠ **仍然没有上界的那一维是会话数**：单会话 ≤ `KEEP + SLACK` 条，缓冲里有几个会话
//! 由「宣告过多少个 × 前端关没关（[`EventReplay::forget`]）× monitor 重启」决定。
//! 读数（长度 / 会话数 / 修剪次数）见 [`EventReplay::stats`] 与每次修剪的 `[replay]` 日志行。
//!
//! ## 订阅（「流那半收口成 `subscribe`」）
//!
//! 会话内容到前端走通道：前端说
//! `chan.subscribe(origin, kind, from, want)`（`src/comms/inward/chan.ts` → `chan/webview.rs::chan_subscribe`），
//! 本文件是那条流的**句柄**那一侧 —— 它认识会话，通道那两半不认识。
//!
//! 一格 = 一行（[`crate::ui_contract::SessionStreamFrame`]：`{"line": …}` 或成批那一段的边界 `{"batch": …}`）；
//! `Item::Frame.seq` 是这条订阅里的**位置**（0, 1, 2 …，连续），不是行号。
//!
//! 🔴 **credit 与「不许晚到」**：
//! - **实时那一份**（[`EventReplay::on_line_batch_awaited`]）：有 credit **当场**交（与原来同一个时刻 emit ⇒
//!   与其后的 `ended` 格 等起停事件的先后不变，issue #20）；没 credit 就**丢**、位置照占，
//!   下一次交出去之前原位先给 `Item::Gap`（级 2）。**绝不攒着等 credit** —— 攒着的行会晚于
//!   其间发出的 `ended` 格（僵尸 tab）；也**绝不让管线等** —— 一个不给 credit 的窗口会卡住那台机器的整条流。
//! - **重放那一份**（就绪点 / 独立窗口开窗）按 credit **等**：它不在起停事件的顺序里（对账由同一个任务在它交完之后发）。
//! - `Gap` / `Unseen` / `Seen` 不占 credit；`Frame`（含两种边界）每格占一个。起停那几格没 credit 也照交、照扣
//!   （credit 可欠，[`SessionStreamFrame::never_dropped`]）：欠着的时候行照丢，还清了才再交。
//!
//! 丢了什么由前端自己补（「判可恢复归上层」）：它收到 `Gap` 就把那台机器上各 tab 的账本当成不可信、
//! 按行号往回取（`history-lines`）。

use crate::chan::wire::{Body, By, Cursor, HopFault, HopId, Item};
use crate::ui_contract::{BatchEdge, JsonlLinePayload, SessionStreamFrame};
use parking_lot::Mutex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// 订阅流的出口：把一串格交给某个 webview 上的某条订阅。
///
/// 生产那一份是 `chan/webview.rs::WebviewSink`（`emit_to` 那个 webview 的 Tauri 事件 —— 与起停事件同一条
/// 投递队列，先后不乱）；判据用一个记录器替它。**调用时本文件不持锁。**
pub trait ItemSink: Send + Sync {
    fn deliver(&self, label: &str, sub: u64, items: Vec<Item>);
}

/// 本文件认的流标签：一台机器的全部会话 / （带 `/<sid>`）只一个会话。
pub const SESSION_LINES_KIND: &str = "session-lines";

/// 本文件认的第二种流：一台机器上的活卡（体是 [`crate::ui_contract::SessionLiveCardsPayload`]：某会话某运行此刻整份的卡，
/// 或某张卡只换了尾巴；每台的都由本机后端折好交来，壳不折）。
///
/// 与 `session-lines` 同一张订阅表、同一套 credit 与 `Gap`（一条帧路 ＋ `subscribe`），差别只有三处：
/// ① **没有留存**：活卡不进留存，订阅当场就是实时的（没有就绪点、没有重放）；
/// ② 只有整台机器那一形（帧体带 `sid`，前端按它对 tab）；
/// ③ 实时那一份照「有 credit 当场交、没 credit 丢、位置照占、原位 `Gap`」（级 2）—— 活卡本来就可丢（SSE 只保快）。
pub const SESSION_LIVE_CARD_KIND: &str = "session-live-card";

/// 又一种流：那台机器上「某样东西变了」（`changed/<主题>`，格体是后端 `changed` 帧去掉 `kind` / `topic` 的那一份 `{key?, rev?, body?}`，没有留存）。
/// 主题不在这里认：后端主题表（`wire/topic.rs`）是唯一一处，这里原样按主题扇出。界面读生成物 `generated/shell-names.ts` 里同名那一格。
pub const CHANGED_KIND: &str = "changed";

/// 〔「测试连接的进度不许倒退」〕又一种流：本机后端里那一趟测试连接的进度（`probe-progress/<票>`，
/// 格体是后端原样那一格 `{stage}` / `{reached}` / `{end}`，没有留存；只在 `<local>` 上有）。
/// 界面读生成物 `generated/shell-names.ts` 里同名那一格。
/// 流名刻意不叫命令名（命令是那台后端的 `remote-probe`，monitor 生产段不许有它的字面量 —— 发送点只在界面）。
pub const PROBE_PROGRESS_KIND: &str = "probe-progress";

/// 又一种流：那台机器上一条终端订阅的画面（`terminal-screen/<票>`，格体是 `{"seq", "view"}` 或 `{"end"}`，没有留存）。
/// 本机远端都有（订了哪台就是哪台推）。界面读生成物 `generated/shell-names.ts` 里同名那一格。
/// 流名不叫命令名（命令是那台后端的 `terminal-follow`，monitor 生产段不许有它的字面量 —— 发送点只在界面）。
pub const TERMINAL_SCREEN_KIND: &str = "terminal-screen";

/// 流那一路（[`EventReplay::subscribe_stream`]）的订阅在订阅表里用的标签：不是任何一个 webview 的标签（那些不带 NUL）。
const STREAM_LABEL: &str = "\0stream";

/// 流那一路一开始给多少格 credit；流每交出一格 `Frame` 还一格（跟不上 ⇒ 照核心那一套丢、原位 `Gap`）。
const STREAM_WINDOW: u32 = 64;

/// 进程里那一份（[`install`] 装；文件窗口那一侧的流经 [`host`] 拿）。
static HOST: std::sync::OnceLock<Arc<EventReplay>> = std::sync::OnceLock::new();

/// 装进程里那一份（先装的那一份算数），交回算数的那一份。
pub fn install(replay: Arc<EventReplay>) -> Arc<EventReplay> {
    Arc::clone(HOST.get_or_init(|| replay))
}

/// 进程里那一份；还没装 ⇒ `None`。
pub fn host() -> Option<Arc<EventReplay>> {
    HOST.get().cloned()
}

/// 订阅表的出口：webview 那一个（[`EventReplay::attach_sink`] 装）＋ 流那一路每条一个通道（[`EventReplay::subscribe_stream`]），按标签分。
/// 核心只认这一个出口，不分是哪一路。
#[derive(Default)]
struct Outlet {
    webview: Mutex<Option<Arc<dyn ItemSink>>>,
    streams: Mutex<HashMap<u64, tokio::sync::mpsc::UnboundedSender<Item>>>,
}

impl Outlet {
    fn has_webview(&self) -> bool {
        self.webview.lock().is_some()
    }
}

impl ItemSink for Outlet {
    fn deliver(&self, label: &str, sub: u64, items: Vec<Item>) {
        if label == STREAM_LABEL {
            let tx = self.streams.lock().get(&sub).cloned();
            if let Some(tx) = tx {
                for item in items {
                    // 收的那一头没了 ⇒ 那条流已经被丢掉、订阅随之摘掉（[`StreamHeld`]），余下的不用再送。
                    if tx.send(item).is_err() {
                        break;
                    }
                }
            }
            return;
        }
        let webview = self.webview.lock().clone();
        if let Some(w) = webview {
            w.deliver(label, sub, items);
        }
    }
}

/// 一条流那一路的订阅还在：丢掉它 ⇒ 摘掉订阅表里那一条与它的通道。
struct StreamHeld {
    replay: Arc<EventReplay>,
    id: u64,
}

impl Drop for StreamHeld {
    fn drop(&mut self) {
        self.replay.stop(STREAM_LABEL, self.id);
        let outlet = Arc::clone(&self.replay.inner.lock().sink);
        outlet.streams.lock().remove(&self.id);
    }
}

pub struct EventReplay {
    inner: Mutex<Inner>,
    /// 会话成品缓存（生产 = 进程里那一本 `session_book::book()`；判据各给一本自己的，不与并行的判据串味）。
    book: &'static parking_lot::RwLock<crate::session_book::Book>,
    /// 有订阅拿到了 credit（或被撤了）—— 等 credit 的重放在这上面醒。
    credit_changed: tokio::sync::Notify,
    /// 「在看哪几个会话」可能变了（主窗口报了一份 · 会话订阅来了 / 走了）：每变一次 +1，
    /// `stream_watch` 据它醒、重算每台的名单（[`EventReplay::watched`]）。
    watch_tick: tokio::sync::watch::Sender<u64>,
    /// 流那一路的订阅编号（自增；与 webview 的编号不在一个标签下，撞不了）。
    stream_ids: std::sync::atomic::AtomicU64,
}

struct Inner {
    /// 重放留存：每台每个会话一条（键 `(origin 线上串, sid)`），按 seq 修剪到尾巴（[`push_and_trim`]）。
    /// 有序表：重放时按键序交，两次 F5 交出去的次序相同。
    tails: BTreeMap<TailKey, Tail>,
    /// 全部留存的正文字节（各条 [`Tail::bytes`] 之和）。
    held_bytes: usize,
    /// 总留存的上限（字节；生产 ＝ [`HELD_BYTES_CAP`]）。超了整条丢最久没进过行的会话，先丢不活的（[`evict_over_cap`]）。
    held_cap: usize,
    /// 进账节拍（每进一批 +1）：哪条最久没进过行。
    tick: u64,
    /// Batch8-F26：frontend-ready 携带的"用户上次所在 tab"（F19 语义）。存下来
    /// 供远端快照拉取排队（当前 tab 的会话先拉）；None = 无记忆/未就绪。
    priority_sid: Option<String>,
    /// 累计修剪掉的条数（读数口，[`EventReplay::stats`]）。
    trimmed_total: u64,
    /// 订阅（按 `(webview, 编号)` 认）。
    subs: Vec<Sub>,
    /// 订阅的代号：同一个 `(webview, 编号)` 被重订（页面重载）时新旧两份分得开。
    generation: u64,
    /// 哪些 webview 已经过了就绪点（之后它再订整台机器，当场交留存）。
    ready_labels: HashSet<String>,
    /// 每台机器的内容流此刻接没接着（`Unseen` / `Seen` 的来源）。没有的 = 没接着。
    seen: HashMap<String, bool>,
    /// 出口：webview 那一个（`lib.rs` 起步时装；没装之前界面那一路不登记）＋ 流那一路的通道（[`Outlet`]）。
    sink: Arc<Outlet>,
    /// 主窗口报的「此刻在看的会话」（`(origin 线上串, sid)`，整份换）。从起来就在、初值是空的（还没报过 ＝ 一个都不看）。
    main_watch: BTreeSet<TailKey>,
    /// 主窗口报的「手上的 tab」（`(origin 线上串, sid)`，整份换）：随名单报给那台，那台不在说的它答已结束。
    main_kept: BTreeSet<TailKey>,
    /// 旁路快照在途的电平：最近一次交出去的那个数（[`EventReplay::on_snapshot_inflight`] 在本锁里记）。
    /// 重放补电平读它、不回头读 `stream_source` 那把计数锁 —— 交电平的那一边是「持计数锁 → 要本锁」，
    /// 这边再「持本锁 → 要计数锁」就是两条线程互等（截图台架偶发整条流停住，抓栈就是这一对）。
    snapshot_level: u32,
    /// 留存里「哪几条有行」变了（多了 · 少了一条）还没告诉名单那一侧（[`EventReplay::kept`]）。
    kept_moved: bool,
}

/// 退订那一问的期限（就地做完的记账；远端多一趟往返）。
const UNFOLLOW_BUDGET: std::time::Duration = std::time::Duration::from_secs(15);

/// 向那台退订那张票（`terminal-unfollow`，后端 `control/sessions/terminals/terminal_follow.rs`），不等结局：那台没连着 ⇒ 连接走时后端整张票表本来就收了；
/// 那张票早已停了 / 退订先于订阅到了 ⇒ 后端都回 `ok`（退订先到的那张票，之后的订阅那一问不起）。
fn unfollow(origin: &crate::origin::Origin, ticket: String) {
    use cmd_wire::{sessions::terminals::terminal::UnfollowReq, Call};
    // 那台认不认这一条看它此刻那条连接的能力事实（本机 · 本机后端转来的那台 hello 同一问）。
    if !crate::inbound_client::offer_of(origin).is_some_and(|o| o.admits(UnfollowReq::NAME)) {
        return;
    }
    let Some(client) = crate::inbound_client::local_client() else {
        return;
    };
    let at = (!origin.is_local()).then(|| origin.to_string());
    let origin = origin.to_string();
    tauri::async_runtime::spawn(async move {
        let req = UnfollowReq {
            ticket: ticket.clone(),
        };
        let deadline = tokio::time::Instant::now() + UNFOLLOW_BUDGET;
        let got = client.ask(at.as_deref(), &req, None, deadline).await;
        if let Err(e) = got {
            tracing::debug!("替界面退订 [{origin}] 的终端画面票 {ticket} 没成（{e}）—— 连接走时那台整张票表会收");
        }
    });
}

/// 一条订阅。
struct Sub {
    label: String,
    id: u64,
    generation: u64,
    /// 订的是哪台机器（线上串：本机 `<local>`）。
    origin: String,
    /// 订的是哪一种流（与各加了一种；只有 `Lines` 收会话行、有留存）。
    kind: SubKind,
    /// `session-lines/<sid>` 那一形：只要这一个会话。
    only: Option<String>,
    /// 还能交几格 `Frame`（`want` 累加）；起停那几格照扣，可欠成负数。
    credit: i64,
    /// 下一格的位置。
    next: u64,
    /// 丢了还没说的那一段从哪个位置起（下一次交出去之前原位给 `Gap`）。
    gap_from: Option<u64>,
    /// 过了就绪点（实时的行交给它）。
    live: bool,
    /// 最后一次告诉它的「那台看不看得见」。
    told_seen: bool,
    /// `session-live-card` 那一形：丢过格（没 credit）、还没再交过整份的那几处（会话 · 运行）—— 那一处下一格交整份，不交尾巴。
    live_stale: HashSet<cmd_wire::live::Where>,
    /// `session-live-card` 那一形：那台流上丢过一格、说不准是哪一处（[`EventReplay::live_gap`]）⇒ 每一处下一格交整份；
    /// 那之后已经交过的那几处记在 `live_fresh`（照旧交尾巴）。
    live_blind: bool,
    live_fresh: HashSet<cmd_wire::live::Where>,
}

/// 一条订阅订的是哪一种流 —— 两路各加了一个布尔（活卡 / `lines`），合并时收成这一个枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubKind {
    /// `session-lines` 一族：收会话行、有留存（就绪点重放）。
    Lines,
    /// `session-live-card`：活卡，没有留存。
    LiveCard,
    /// `changed/<主题>`（`only` = 那个主题）：只收看得见 / 看不见与「那台这一样东西变了」那几格，没有留存。
    Changed,
    /// `probe-progress/<票>`：一趟测试连接的进度格（`only` = 那张票），没有留存。
    Probe,
    /// `terminal-screen/<票>`：一条终端订阅的画面与收尾（`only` = 那张票），没有留存。
    Screen,
}

impl Sub {
    fn wants(&self, p: &JsonlLinePayload) -> bool {
        self.kind == SubKind::Lines
            && p.origin.to_string() == self.origin
            && self.only.as_deref().is_none_or(|s| s == p.session_id)
    }
}

/// 留存的键：`(origin 线上串, sid)` —— 两台上同一个 sid 是两条留存。
type TailKey = (String, String);

/// 一条会话的留存：那几行（到达序）· 修剪过的话最低留存的 seq（之后到达、seq 低于它的行不进 —— 见 [`push_and_trim`]）·
/// 正文字节 · 最后一次进行的节拍。
#[derive(Default)]
struct Tail {
    lines: VecDeque<JsonlLinePayload>,
    floor: Option<u64>,
    bytes: usize,
    touched: u64,
}

/// 一行在留存里算多少字节：成品原文 ＋ 两格路径（结构体本身的开销不算，量纲见 [`HELD_BYTES_CAP`]）。
fn held_size(p: &JsonlLinePayload) -> usize {
    p.record.0.get().len() + p.path.len() + p.cwd.as_ref().map_or(0, String::len)
}

/// 一行记在哪条留存下。
fn tail_key(p: &JsonlLinePayload) -> TailKey {
    (p.origin.to_string(), p.session_id.clone())
}

/// →**总留存的上限：64 MiB 正文。**
///
/// 依据：2026-09-24 那次量的 39 份会话、每份留尾巴 [`REPLAY_TAIL_KEEP`] 条，可显示记录合计 26.3 MB（读数见那一格的头注）；
/// 64 MiB 是它的两倍半，开着几十个会话照样整份留得下，F5 那一屏不用去取。再多的会话（每份最多 750 条 × 几 KB）
/// 不再按会话数线性涨：超了先丢已经不活的会话的整条留存，再丢最久没进过行的 —— 丢掉的正文界面按行号取回（头注）。
/// 量的是正文字节（[`held_size`]），不是堆上真大小（解析后的结构体另有开销，没量）。
pub const HELD_BYTES_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024 * 1024,
    over: cap_core::Over::TruncateAndSay,
};

/// →**每个会话在留存里只留尾巴这么多条可显示记录。**
///
/// # 依据（量出来的，不是拍的）
///
/// ① **前端冷开一个 tab 只建视口那一截**（`tab-stream-view.ts::materializeUntilFilled`，一截 20 条、建到够着视口下沿），
///    更早的接上骨架之后按视口取；尾巴要够的是「首屏 ＋ 头几次上翻不用等按偏移取正文」（多一次 IPC ＋ 一次后端进程），见 ②。
///    前端缺得多时整份重来只取上流点之下那一截（`tab-stream-view.ts::WATCH_REFILL_MAX`），与这里同值。
/// ② **它够不够一屏**（2026-09-24，laptop 本机 39 份会话，按骨架第一级粗估、1080 px 视口）：
///    被截的 7 份里，尾巴 600 条覆盖 **11.8–75.3 屏**（p50 28.6）⇒ 首屏 ＋ 头几次上翻都不用去取。
///    对照：150 条最坏只有 1.6 屏（离「一屏」只差一点），300 条最坏 6.6 屏。
/// ③ **它省多少**：39 份会话可显示记录的字节 188.8 MB → 26.3 MB（13.9%）；
///    单会话留下的字节 p50 1.50 MB、最大 2.45 MB（全留时最大的那份 95 MB）。
///
/// ⚠ 这些数是**记录行的字节**，不是 `JsonlLinePayload` 在堆上的真大小（解析后的结构体
///    另有开销，未量）；量具与读数在。
pub const REPLAY_TAIL_KEEP: usize = 600;

/// 修剪的摊还余量：一个会话超过 `KEEP + SLACK` 才修剪回 `KEEP`。
/// 修剪一次是 O(那条会话的留存)（按 seq 找第 KEEP 大、再 retain）；攒 `KEEP/4` 条修一次，摊到每行是常数。
/// **代价**：单会话上界是 750 条不是 600。
pub const TRIM_SLACK: usize = REPLAY_TAIL_KEEP / 4;

/// 读数：留存总条数 · 留存里的会话数 · 累计修剪条数 · 留存正文字节（只给判据）。
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayStats {
    pub history_len: usize,
    pub sessions: usize,
    pub trimmed_total: u64,
    /// 留存正文字节（上限 [`HELD_BYTES_CAP`]）。
    pub held_bytes: usize,
}

/// 切块（v2.3.1 issue #1 启动加速 + P5.4 B 重构简化）：成批的那一段按 CHUNK_SIZE 行一块交，**末块先发**
/// （最新一段）；块与块之间停 CHUNK_PAUSE_MS。一块 = 一次投递（一个 Tauri 事件里一串格）。
///
/// P5.4：不再区分 head / mid —— 前端 RecordTimeline 按 seq 自动排到正确位置，
/// 块内顺序对 DOM 无影响。chunks[0] = 最新一段，chunks[N-1] = 最老一段。
const CHUNK_SIZE: usize = 600;
/// chunk 之间停顿，让 IPC 派发线程喘息 + 实时的新行在缝隙间交出去。
const CHUNK_PAUSE_MS: u64 = 10;

/// v2.4.2 issue #2: 一次攒出来的批 >= 此值时（典型场景：用户 `claude --resume <sid>` 灌历史），
/// 这批按「成批」交（带 `batch` 边界、切块）；否则（用户日常敲键 1-N 行）逐行交保持 live 语义。
///
/// 经验值 50：日常增量绝对低于这个数（claude 流式回复一行一条 jsonl 也只有
/// 几条到十几条）；/resume 历史灌入轻松几百几千行。50 是清晰的分水岭。
const INCREMENTAL_BATCH_THRESHOLD: usize = 50;

/// 一格的体（序列化失败 ⇒ 空体：两端契约的另一侧会按「解不出」处置，不猜）。
fn body_of(f: &SessionStreamFrame) -> Body {
    Body(serde_json::to_vec(f).unwrap_or_default())
}

/// 成批那一段的若干块（末块先发），每块首尾加边界：第一块以 `start` 开头，每块以 `end` 收尾
/// （与原来「第 0 块触发进批、每块末尾排一次出批」同一个节奏）。
fn batch_chunks(chunks: Vec<Vec<JsonlLinePayload>>) -> Vec<Vec<Body>> {
    let start = body_of(&SessionStreamFrame::Batch(BatchEdge::Start));
    let end = body_of(&SessionStreamFrame::Batch(BatchEdge::End));
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut v = Vec::with_capacity(c.len() + 2);
            if i == 0 {
                v.push(start.clone());
            }
            v.extend(c.into_iter().map(|p| body_of(&SessionStreamFrame::Line(p))));
            v.push(end.clone());
            v
        })
        .collect()
}

/// **实时那一份**交给一条订阅的计划（纯函数）：有多少 credit 交多少，其余丢掉、位置照占；
/// 这一次交出去的第一格之前，若有没说的丢失 ⇒ 原位先给 `Gap`。返回要交的格（可能为空）。
fn plan_live(sub: &mut Sub, frames: Vec<Body>) -> Vec<Item> {
    let n = frames.len() as u64;
    let can = sub.credit.clamp(0, n as i64) as u64;
    let mut out = Vec::new();
    if can > 0 {
        if let Some(from_seq) = sub.gap_from.take() {
            out.push(Item::Gap {
                from_seq,
                to_seq: Some(sub.next),
            });
        }
    }
    for body in frames.into_iter().take(can as usize) {
        out.push(Item::Frame {
            seq: sub.next,
            body,
        });
        sub.next += 1;
    }
    sub.credit -= can as i64;
    if can < n {
        sub.gap_from.get_or_insert(sub.next);
        sub.next += n - can;
    }
    out
}

/// **重放那一份**的一步（纯函数）：只交手里 credit 够的那几格、**不丢**；返回 `(要交的格, 用掉了几格)`。
/// credit 为零 ⇒ `(空, 0)`，调用方去等。
fn plan_replay(sub: &mut Sub, rest: &[Body]) -> (Vec<Item>, usize) {
    let take = sub.credit.clamp(0, rest.len() as i64) as usize;
    if take == 0 {
        return (Vec::new(), 0);
    }
    let mut out = Vec::with_capacity(take + 1);
    if let Some(from_seq) = sub.gap_from.take() {
        out.push(Item::Gap {
            from_seq,
            to_seq: Some(sub.next),
        });
    }
    for body in &rest[..take] {
        out.push(Item::Frame {
            seq: sub.next,
            body: body.clone(),
        });
        sub.next += 1;
    }
    sub.credit -= take as i64;
    (out, take)
}

/// **起停那几格**交给一条订阅的计划（纯函数）：没 credit 也照交、**不丢**、照扣（可欠）、照占位置；
/// 手里有没说的丢失 ⇒ 原位先给 `Gap`（位置号照样连得上）。只许交 [`SessionStreamFrame::never_dropped`] 那几种。
fn plan_lifecycle(sub: &mut Sub, frames: &[Body]) -> Vec<Item> {
    let mut out = Vec::with_capacity(frames.len() + 1);
    if frames.is_empty() {
        return out;
    }
    if let Some(from_seq) = sub.gap_from.take() {
        out.push(Item::Gap {
            from_seq,
            to_seq: Some(sub.next),
        });
    }
    for body in frames {
        out.push(Item::Frame {
            seq: sub.next,
            body: body.clone(),
        });
        sub.next += 1;
    }
    sub.credit -= frames.len() as i64;
    out
}

/// 一条订阅（整台 / 一个会话）的起停重放：骨架在行前（`before`）、终局在行后（`after`）—— 计划住 `session_book::Book::replay`，
/// 这里只按订阅的那台 / 那一个会话挑、换成格。`history` = 留存里这条订阅要的那些行（[`held_for`]）；
/// `main_kept` = 主窗口手上的 tab（没行的那几条也要它的终局）。
fn lifecycle_replay(
    book: &parking_lot::RwLock<crate::session_book::Book>,
    level: u32,
    origin: &str,
    only: Option<&str>,
    history: &[JsonlLinePayload],
    main_kept: &BTreeSet<TailKey>,
) -> (Vec<Body>, Vec<Body>) {
    let mut kept: Vec<(String, String)> = Vec::new();
    let tabs = main_kept
        .iter()
        .filter(|k| k.0 == origin)
        .map(|k| k.1.clone());
    for sid in history.iter().map(|p| p.session_id.clone()).chain(tabs) {
        let pair = (sid, origin.to_string());
        if !kept.contains(&pair) {
            kept.push(pair);
        }
    }
    let plan = book.read().replay(&kept);
    let pick = |outs: Vec<crate::session_book::Out>| -> Vec<Body> {
        outs.into_iter()
            .filter(|o| o.origin() == origin)
            .map(|o| o.frame())
            .filter(|f| f.reaches(only))
            .map(|f| body_of(&f))
            .collect()
    };
    // 旁路快照在途的电平：只在有在途时补一格（前端初值就是 0）。
    let mut before = Vec::new();
    if level > 0 && only.is_none() {
        before.push(body_of(&SessionStreamFrame::SnapshotInflight(
            crate::ui_contract::SnapshotInflightPayload { count: level },
        )));
    }
    before.extend(pick(plan.before));
    (before, pick(plan.after))
}

/// 「那台机器看得见 / 看不见」换成流里的一格（不占 credit）。
fn seen_item(seen: bool, opening: bool) -> Item {
    if seen {
        Item::Seen { from: None }
    } else {
        Item::Unseen {
            at: HopId {
                idx: 1,
                tag: if opening { "open" } else { "read" },
            },
            why: if opening {
                HopFault::Unreachable
            } else {
                HopFault::Dropped
            },
        }
    }
}

/// 对端（本文件这个句柄）原位说「不行」：`Closed{Peer(失败)}` —— 与后端命令的拒绝同一个信封（`cmd_wire::failed::Failed`）。
/// 这里拒的都是我们自己的代码请求格式不对（流名认不出 · 给了续点）：那一句是契约错那一句，英文诊断进复制详情。
fn refused(code: &str, diagnosis: &str) -> Item {
    use crate::detail::Shell as _;
    let failed = copy_core::said::malformed_said(diagnosis)
        .coded(code)
        .named("subscribe");
    let body = serde_json::to_vec(&failed).unwrap_or_default();
    Item::Closed {
        by: By::Peer(Body(body)),
    }
}

/// 一个流标签说的是哪一种流。
#[derive(Debug, PartialEq, Eq)]
enum Stream {
    /// `session-lines`：`None` = 整台机器 / `Some(sid)` = 一个会话。
    Lines(Option<String>),
    /// `session-live-card`。
    LiveCard,
    /// `changed/<主题>`。
    Changed(String),
    /// `probe-progress/<票>`。
    Probe(String),
    /// `terminal-screen/<票>`。
    Screen(String),
}

/// `kind` ⇒ 哪一种流（`session-live-card` ⇒ [`Stream::Live`]；`changed/quota` ⇒ [`Stream::Changed`]）。认不出 ⇒ `Err`。
fn parse_kind(kind: &str) -> Result<Stream, ()> {
    if kind == SESSION_LINES_KIND {
        return Ok(Stream::Lines(None));
    }
    if kind == SESSION_LIVE_CARD_KIND {
        return Ok(Stream::LiveCard);
    }
    if let Some(topic) = kind
        .strip_prefix(CHANGED_KIND)
        .and_then(|r| r.strip_prefix('/'))
        .filter(|t| !t.is_empty() && !t.contains('/'))
    {
        return Ok(Stream::Changed(topic.to_string()));
    }
    if let Some(ticket) = kind
        .strip_prefix(PROBE_PROGRESS_KIND)
        .and_then(|r| r.strip_prefix('/'))
        .filter(|t| !t.is_empty())
    {
        return Ok(Stream::Probe(ticket.to_string()));
    }
    if let Some(ticket) = kind
        .strip_prefix(TERMINAL_SCREEN_KIND)
        .and_then(|r| r.strip_prefix('/'))
        .filter(|t| !t.is_empty())
    {
        return Ok(Stream::Screen(ticket.to_string()));
    }
    match kind
        .strip_prefix(SESSION_LINES_KIND)
        .and_then(|r| r.strip_prefix('/'))
    {
        Some(sid) if !sid.is_empty() => Ok(Stream::Lines(Some(sid.to_string()))),
        _ => Err(()),
    }
}

impl EventReplay {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                tails: BTreeMap::new(),
                held_bytes: 0,
                held_cap: HELD_BYTES_CAP.as_len(),
                tick: 0,
                priority_sid: None,
                trimmed_total: 0,
                subs: Vec::new(),
                generation: 0,
                ready_labels: HashSet::new(),
                seen: HashMap::new(),
                sink: Arc::default(),
                main_watch: BTreeSet::new(),
                main_kept: BTreeSet::new(),
                snapshot_level: 0,
                kept_moved: false,
            }),
            credit_changed: tokio::sync::Notify::new(),
            watch_tick: tokio::sync::watch::channel(0).0,
            stream_ids: std::sync::atomic::AtomicU64::new(0),
            book: crate::session_book::book(),
        }
    }

    /// 装出口（`lib.rs` 起步时一次）。
    pub fn attach_sink(&self, sink: Arc<dyn ItemSink>) {
        *self.inner.lock().sink.webview.lock() = Some(sink);
    }

    /// 撤下来的那几条订阅里的终端画面流 ⇒ 替界面向那台退订（锁外调）。〔「退订挂在订阅上」〕后端那张票的寿命跟着这条流走：
    /// 界面撤单 · 同一编号被重订 · 页面重载 / 窗口没了（[`EventReplay::drop_webview`]）都替界面退订一次 ——
    /// 界面那一侧不发退订，重载时也没人能发。
    fn unfollow_dropped(&self, gone: Vec<Sub>) {
        if gone.iter().any(|s| s.kind == SubKind::Lines) {
            self.watch_moved();
        }
        for s in gone.into_iter().filter(|s| s.kind == SubKind::Screen) {
            if let Some(ticket) = s.only {
                unfollow(&crate::origin::Origin::named(s.origin), ticket);
            }
        }
    }

    /// 从订阅表里摘掉满足 `hit` 的那几条，交回摘下来的。
    fn take_subs(inner: &mut Inner, hit: impl Fn(&Sub) -> bool) -> Vec<Sub> {
        let (gone, keep): (Vec<Sub>, Vec<Sub>) = std::mem::take(&mut inner.subs)
            .into_iter()
            .partition(|s| hit(s));
        inner.subs = keep;
        gone
    }

    /// 一个 webview 的页面重载了 / 窗口没了（`lib.rs` 的页面载入与窗口销毁钩子调）：它的订阅整份作废
    /// （重载后编号从头来，没被重订到的旧订阅不留成孤儿）。
    pub fn drop_webview(&self, label: &str) {
        let gone = Self::take_subs(&mut self.inner.lock(), |s| s.label == label);
        self.credit_changed.notify_waiters();
        self.unfollow_dropped(gone);
    }

    /// 行进重放缓冲的**唯一**入口：先进留存（[`hold`]），再**当场**交给每一条已过就绪点、订了它的订阅 ——
    /// 小批（< [`INCREMENTAL_BATCH_THRESHOLD`]）逐行交，大批切块、带 `batch` 边界。
    /// 大 batch 的块序列**在调用方任务内交完才返回**（Batch5-F17 审计 R1）——`stream_source` 的攒批 flush
    /// 用它，保证行先于随后的离开那一帧（SessionLeft）/断连归档交出去（issue #20 / FIX 2 的顺序契约），
    /// 同时对后端帧流形成天然背压（交的期间不再收帧）。
    ///
    /// 没 credit 的订阅：丢、位置照占、下一次交之前原位给 `Gap`（头注「订阅」）。**不等 credit。**
    ///
    /// 原来还有一份不 await、把块序列 spawn 出去的孪生（只供本机 watcher 那条
    /// std 线程用，「五段逻辑字面重复」）。本机内容改走后端的帧之后它零调用方，删了；
    /// 名字里的 `_awaited` 留着是为了不在十几路同时改的时候改一个到处被点名的符号。
    /// 一个会话的记录文件不见了 / 被改过已从头重读：交给订了那台（或那一个会话）的实时订阅一格。
    ///
    /// 与行同一套记账（占 credit、占位置、没 credit 就原位记 `Gap`）；**不进留存**（不重放这句话，已知缺口）。
    ///
    /// 「已从头重读」（截短 / 改写）⇒ 后端的行号从 0 重数：留存里这个会话旧的一代同一拍丢
    /// （F5 之后只重放新的一代，与前端收到这一格时整份重来对得上）。
    pub async fn on_session_notice(&self, notice: crate::ui_contract::SessionFileNoticePayload) {
        let body = body_of(&SessionStreamFrame::FileNotice(notice.clone()));
        let origin = notice.origin.to_string();
        let (sink, plans) = {
            let mut inner = self.inner.lock();
            if notice.change != crate::stream_source::FileChange::Gone {
                drop_tail(&mut inner, &(origin.clone(), notice.session_id.clone()));
                self.tell_kept(&mut inner);
            }
            let sink = Arc::clone(&inner.sink);
            let mut plans: Vec<(String, u64, Vec<Item>)> = Vec::new();
            for sub in inner.subs.iter_mut().filter(|s| s.live) {
                if sub.origin != origin
                    || sub.only.as_deref().is_some_and(|s| s != notice.session_id)
                {
                    continue;
                }
                let items = plan_live(sub, vec![body.clone()]);
                if !items.is_empty() {
                    plans.push((sub.label.clone(), sub.id, items));
                }
            }
            (sink, plans)
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    /// 这台机器的内容流上丢了一行、说不出丢在哪个会话（超长整行丢弃）：
    /// 订了这台 `session-lines` 的每条实时订阅原位收一格 `Gap { to_seq: None }`（不占位置、不占 credit）。
    pub fn on_lost_somewhere(&self, origin: &str) {
        let (sink, plans) = {
            let inner = self.inner.lock();
            let sink = Arc::clone(&inner.sink);
            let plans: Vec<(String, u64, Vec<Item>)> = inner
                .subs
                .iter()
                .filter(|s| s.live && s.kind == SubKind::Lines && s.origin == origin)
                .map(|s| {
                    let gap = Item::Gap {
                        from_seq: s.next,
                        to_seq: None,
                    };
                    (s.label.clone(), s.id, vec![gap])
                })
                .collect();
            (sink, plans)
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    pub async fn on_line_batch_awaited(&self, payloads: Vec<JsonlLinePayload>) {
        if payloads.is_empty() {
            return;
        }
        let bulk = payloads.len() >= INCREMENTAL_BATCH_THRESHOLD;
        let (sink, plans) = {
            let mut inner = self.inner.lock();
            hold(&mut inner, self.book, &payloads);
            self.tell_kept(&mut inner);
            let sink = Arc::clone(&inner.sink);
            let mut plans: Vec<(String, u64, Vec<Vec<Item>>)> = Vec::new();
            for sub in inner.subs.iter_mut().filter(|s| s.live) {
                let mine: Vec<JsonlLinePayload> =
                    payloads.iter().filter(|p| sub.wants(p)).cloned().collect();
                if mine.is_empty() {
                    continue;
                }
                let frames: Vec<Vec<Body>> = if bulk {
                    batch_chunks(build_chunks(&mine))
                } else {
                    vec![mine
                        .into_iter()
                        .map(|p| body_of(&SessionStreamFrame::Line(p)))
                        .collect()]
                };
                let chunks: Vec<Vec<Item>> = frames
                    .into_iter()
                    .map(|c| plan_live(sub, c))
                    .filter(|c| !c.is_empty())
                    .collect();
                if !chunks.is_empty() {
                    plans.push((sub.label.clone(), sub.id, chunks));
                }
            }
            (sink, plans)
        };
        let total: usize = plans.iter().map(|(_, _, c)| c.len()).sum();
        let mut sent = 0usize;
        for (label, id, chunks) in plans {
            for items in chunks {
                sink.deliver(&label, id, items);
                sent += 1;
                if sent < total {
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "分块交回放之间让界面喘一口：每块之间停 `CHUNK_PAUSE_MS`，至多块数减一次、最后一块不停。界面那一侧能回「这一块画完了」就改成等它、去掉这一停"
                    )]
                    tokio::time::sleep(std::time::Duration::from_millis(CHUNK_PAUSE_MS)).await;
                }
            }
        }
    }

    /// 把登记了、还没过就绪点的订阅逐条按 credit 交它那台机器的留存，交完才返回。
    ///
    /// **顺序**：主界面发 `frontend-ready` 之前已订好各台的会话流，本函数按 credit 交完留存；起停的成品（骨架在行前、终局在行后，
    /// `session_book::Book::replay`）在同一条流里原位交，不另补发 `session-ended`。优先会话（上次所在 tab）的块在前（Batch5-F19）。
    ///
    /// 过就绪点的那一刻（拿快照的同一把锁里）订阅就收实时的行 —— 重放期间来的新行照样当场交，
    /// 前端按 seq 落位（P5.4：不需要 catch-up）。
    pub async fn ready_point(&self, priority_sid: Option<&str>) {
        let started = std::time::Instant::now();
        let (sink, jobs) = {
            let mut inner = self.inner.lock();
            inner.priority_sid = priority_sid.map(str::to_string);
            let sink = Arc::clone(&inner.sink);
            let Inner {
                tails,
                subs,
                ready_labels,
                snapshot_level,
                main_kept,
                ..
            } = &mut *inner;
            let mut jobs: Vec<ReplayJob> = Vec::new();
            for sub in subs.iter_mut().filter(|s| !s.live) {
                sub.live = true;
                ready_labels.insert(sub.label.clone());
                let mine = held_for(tails, sub);
                // 会话行那一族才有起停（活卡 / 账号那两种没有）。
                let (before, after) = if sub.kind == SubKind::Lines {
                    lifecycle_replay(
                        self.book,
                        *snapshot_level,
                        &sub.origin,
                        sub.only.as_deref(),
                        &mine,
                        main_kept,
                    )
                } else {
                    (Vec::new(), Vec::new())
                };
                jobs.push(ReplayJob {
                    label: sub.label.clone(),
                    id: sub.id,
                    generation: sub.generation,
                    lines: mine,
                    before,
                    after,
                });
            }
            (sink, jobs)
        };
        let n: usize = jobs.iter().map(|j| j.lines.len()).sum();
        for job in jobs {
            self.replay_into(&*sink, job, priority_sid).await;
        }
        tracing::info!(
            "[perf] ready point: replayed {n} lines in {}ms",
            started.elapsed().as_millis()
        );
    }

    /// 把一份留存按 credit 交给一条订阅（不丢；credit 用完就等 `want`；订阅被撤 / 被重订就停）。
    async fn replay_into(&self, sink: &dyn ItemSink, job: ReplayJob, priority_sid: Option<&str>) {
        let ReplayJob {
            label,
            id,
            generation,
            lines: payloads,
            before,
            after,
        } = job;
        let label = label.as_str();
        // 骨架（活会话 ＋ 灯 ＋ 容器）先于行，没 credit 也照交。
        if !self.deliver_lifecycle(sink, label, id, generation, &before) {
            return;
        }
        if !payloads.is_empty() {
            self.replay_lines(sink, label, id, generation, payloads, priority_sid)
                .await;
        }
        // 终局（可重连 · 已结束 · 说不清 · 清单报完了）晚于行 —— 否则远端行把刚落定的 tab 翻活（issue #19 / #20）。
        self.deliver_lifecycle(sink, label, id, generation, &after);
    }

    /// 按计划交一串起停格给一条订阅（没 credit 也照交、不丢）；订阅没了 ⇒ `false`。
    fn deliver_lifecycle(
        &self,
        sink: &dyn ItemSink,
        label: &str,
        id: u64,
        generation: u64,
        frames: &[Body],
    ) -> bool {
        let items = {
            let mut inner = self.inner.lock();
            let Some(sub) = inner
                .subs
                .iter_mut()
                .find(|s| s.label == label && s.id == id && s.generation == generation)
            else {
                return false;
            };
            plan_lifecycle(sub, frames)
        };
        if !items.is_empty() {
            sink.deliver(label, id, items);
        }
        true
    }

    async fn replay_lines(
        &self,
        sink: &dyn ItemSink,
        label: &str,
        id: u64,
        generation: u64,
        payloads: Vec<JsonlLinePayload>,
        priority_sid: Option<&str>,
    ) {
        let chunks = batch_chunks(build_priority_chunks(payloads, priority_sid));
        let total = chunks.len();
        for (ci, chunk) in chunks.into_iter().enumerate() {
            let mut rest: &[Body] = &chunk;
            while !rest.is_empty() {
                let notified = self.credit_changed.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                let (items, took) = {
                    let mut inner = self.inner.lock();
                    let Some(sub) = inner
                        .subs
                        .iter_mut()
                        .find(|s| s.label == label && s.id == id && s.generation == generation)
                    else {
                        return; // 撤了 / 页面重载后被重订
                    };
                    plan_replay(sub, rest)
                };
                if took == 0 {
                    notified.await;
                    continue;
                }
                sink.deliver(label, id, items);
                rest = &rest[took..];
            }
            if ci + 1 < total {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "分块交回放之间让界面喘一口：每块之间停 `CHUNK_PAUSE_MS`，至多块数减一次、最后一块不停。界面那一侧能回「这一块画完了」就改成等它、去掉这一停"
                )]
                tokio::time::sleep(std::time::Duration::from_millis(CHUNK_PAUSE_MS)).await;
            }
        }
    }

    /// 登记一条订阅（`chan/webview.rs::chan_subscribe` 调）。**不返回 `Result`**：
    /// 说不了的在流里原位说（`Closed{Peer}`）；那台机器此刻看不见 ⇒ 第一格 `Unseen`，订阅照样成立。
    ///
    /// - 同一个 `(webview, 编号)` 再订一次 ⇒ 旧的那条作废（页面重载后编号从头来；旧页面的订阅不留成孤儿）。
    /// - `from` 给了 ⇒ `Closed{Peer(bad_args)}`：webview 这一跳没有续传，不装作续上了。
    /// - 整台机器那一形：这个 webview 还没过就绪点 ⇒ 等就绪点；过了 ⇒ 当场交留存。一个会话那一形：当场交。
    pub fn subscribe(
        self: &Arc<Self>,
        label: &str,
        id: u64,
        origin: &crate::origin::Origin,
        kind: &str,
        from: Option<Cursor>,
        want: u32,
    ) {
        if !self.inner.lock().sink.has_webview() {
            return;
        }
        self.open(label, id, origin, kind, from, want);
    }

    /// 订一条流、交出一条 [`BoxStream`]（文件窗口那一侧经 `chan/host.rs` 用）：与 [`Self::subscribe`] 同一份 `parse_kind`、
    /// 同一张订阅表、同一套 credit / `Gap` / 看得见与否，只是格进这条流自己的通道。起始窗口 [`STREAM_WINDOW`] 格，流每交出一格 `Frame` 还一格；
    /// 不等就绪点（没有 webview 要等）。丢掉这条流 ⇒ 订阅随之摘掉。认不出的流名 ⇒ 原位 `Closed{Peer(no_such_stream)}`；`from` 给了 ⇒ `Closed{Peer(bad_args)}`（同界面那一路）。
    pub fn subscribe_stream(
        self: &Arc<Self>,
        origin: &crate::origin::Origin,
        kind: &str,
        from: Option<Cursor>,
    ) -> futures::stream::BoxStream<'static, Item> {
        use futures::StreamExt as _;
        let id = 1 + self
            .stream_ids
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let outlet = Arc::clone(&self.inner.lock().sink);
        outlet.streams.lock().insert(id, tx);
        let held = StreamHeld {
            replay: Arc::clone(self),
            id,
        };
        self.open(STREAM_LABEL, id, origin, kind, from, STREAM_WINDOW);
        futures::stream::unfold((rx, held, false), |(mut rx, held, ended)| async move {
            if ended {
                return None;
            }
            let item = rx.recv().await?;
            if matches!(item, Item::Frame { .. }) {
                held.replay.want(STREAM_LABEL, held.id, 1);
            }
            let ended = matches!(item, Item::Closed { .. });
            Some((item, (rx, held, ended)))
        })
        .boxed()
    }

    /// 两路共用的那一份：认流名、登记进订阅表、交第一格（看不见 ⇒ `Unseen`）与要重放的留存。
    fn open(
        self: &Arc<Self>,
        label: &str,
        id: u64,
        origin: &crate::origin::Origin,
        kind: &str,
        from: Option<Cursor>,
        want: u32,
    ) {
        let sink = Arc::clone(&self.inner.lock().sink);
        let origin_s = origin.to_string();
        let origin = origin_s.as_str();
        if origin.trim().is_empty() {
            // 空白名：调用方没说哪台（同 `chan_call` 那道闸）⇒ 用法错，不当成「一台永远看不见的机器」。
            let item = Item::Closed {
                by: By::Ours(crate::chan::wire::OursFault::Misuse),
            };
            sink.deliver(label, id, vec![item]);
            return;
        }
        let (only, kind) = match parse_kind(kind) {
            Ok(Stream::Lines(o)) => (o, SubKind::Lines),
            Ok(Stream::LiveCard) => (None, SubKind::LiveCard),
            Ok(Stream::Changed(topic)) => (Some(topic), SubKind::Changed),
            Ok(Stream::Probe(ticket)) => (Some(ticket), SubKind::Probe),
            Ok(Stream::Screen(ticket)) => (Some(ticket), SubKind::Screen),
            Err(()) => {
                let item = refused("no_such_stream", &format!("no stream named `{kind}`"));
                sink.deliver(label, id, vec![item]);
                return;
            }
        };
        if from.is_some() {
            let item = refused(
                "bad_args",
                "session streams cannot resume from a cursor (a page reload is a new subscription)",
            );
            sink.deliver(label, id, vec![item]);
            return;
        }
        let (first, job, replaced) = {
            let mut inner = self.inner.lock();
            let replaced = Self::take_subs(&mut inner, |s| s.label == label && s.id == id);
            inner.generation += 1;
            let generation = inner.generation;
            let seen = inner.seen.get(origin).copied().unwrap_or(false);
            // tap 没有留存 ⇒ 订阅当场就是实时的（没有就绪点要等）；`changed/<主题>` 同理；流那一路没有 webview 要等。
            let immediate = kind != SubKind::Lines
                || only.is_some()
                || label == STREAM_LABEL
                || inner.ready_labels.contains(label);
            let sub = Sub {
                label: label.to_string(),
                id,
                generation,
                origin: origin.to_string(),
                kind,
                only,
                credit: i64::from(want),
                next: 0,
                gap_from: None,
                live: immediate,
                told_seen: seen,
                live_stale: HashSet::new(),
                live_blind: false,
                live_fresh: HashSet::new(),
            };
            let job = (immediate && kind == SubKind::Lines).then(|| {
                let mine = held_for(&inner.tails, &sub);
                let (before, after) = lifecycle_replay(
                    self.book,
                    inner.snapshot_level,
                    origin,
                    sub.only.as_deref(),
                    &mine,
                    &inner.main_kept,
                );
                ReplayJob {
                    label: label.to_string(),
                    id,
                    generation,
                    lines: mine,
                    before,
                    after,
                }
            });
            inner.subs.push(sub);
            (
                if seen {
                    None
                } else {
                    Some(seen_item(false, true))
                },
                job,
                replaced,
            )
        };
        self.unfollow_dropped(replaced);
        if kind == SubKind::Lines {
            self.watch_moved();
        }
        if let Some(item) = first {
            sink.deliver(label, id, vec![item]);
        }
        if let Some(job) = job {
            let this = Arc::clone(self);
            tauri::async_runtime::spawn(async move {
                this.replay_into(&*sink, job, None).await;
            });
        }
    }

    /// 那台机器的会话起停成品（`session_book` 的出口线程调）：交给订了那台 `session-lines` 的每条实时订阅
    /// （`session-lines/<sid>` 那一形只交它那一个会话的）—— 没 credit 也照交、**不丢**、照占位置（[`plan_lifecycle`]）。
    /// 不进留存：F5 / 开窗的重放从成品缓存重算（[`lifecycle_replay`]）。
    pub fn on_lifecycle(&self, origin: &str, frames: Vec<SessionStreamFrame>) {
        debug_assert!(frames.iter().all(|f| f.never_dropped()), "只许交起停那几格");
        if frames.is_empty() {
            return;
        }
        let bodies: Vec<(SessionStreamFrame, Body)> = frames
            .into_iter()
            .map(|f| {
                let b = body_of(&f);
                (f, b)
            })
            .collect();
        let (sink, plans) = {
            let mut inner = self.inner.lock();
            let sink = Arc::clone(&inner.sink);
            let mut plans: Vec<(String, u64, Vec<Item>)> = Vec::new();
            for sub in inner
                .subs
                .iter_mut()
                .filter(|s| s.kind == SubKind::Lines && s.live && s.origin == origin)
            {
                let mine: Vec<Body> = bodies
                    .iter()
                    .filter(|(f, _)| f.reaches(sub.only.as_deref()))
                    .map(|(_, b)| b.clone())
                    .collect();
                let items = plan_lifecycle(sub, &mine);
                if !items.is_empty() {
                    plans.push((sub.label.clone(), sub.id, items));
                }
            }
            (sink, plans)
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    /// 旁路快照在途份数变了（全局电平）：交给每条实时的整台会话流订阅（没 credit 也照交、不丢），并记下这个数（重放补电平读它）。
    pub fn on_snapshot_inflight(&self, count: u32) {
        let body = body_of(&SessionStreamFrame::SnapshotInflight(
            crate::ui_contract::SnapshotInflightPayload { count },
        ));
        let (sink, plans) = {
            let mut inner = self.inner.lock();
            inner.snapshot_level = count;
            let sink = Arc::clone(&inner.sink);
            let plans: Vec<(String, u64, Vec<Item>)> = inner
                .subs
                .iter_mut()
                .filter(|s| s.kind == SubKind::Lines && s.live && s.only.is_none())
                .map(|s| {
                    (
                        s.label.clone(),
                        s.id,
                        plan_lifecycle(s, std::slice::from_ref(&body)),
                    )
                })
                .collect();
            (sink, plans)
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    /// 本机后端折好的一处活卡（变了的那一处 ＋ 那一处整份：本机那一台 `live_now`，分派第一层 `stream_source::route` 直接交；别台 `relayed` 的 `live`，
    /// 收的那一头交）：**不折、不进留存**，原样交订了那台机器 `session-live-card` 的每一条订阅（[`plan_live_cards`]）。
    pub fn on_live_now(&self, origin: &crate::origin::Origin, live: cmd_wire::frame::LiveNow) {
        let (sink, plans) = {
            let mut guard = self.inner.lock();
            let inner = &mut *guard;
            let sink = Arc::clone(&inner.sink);
            let whole = live.whole;
            (
                sink,
                plan_live_cards(&mut inner.subs, origin, live.change, || whole),
            )
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    /// 那台那条流上丢过一格（别台 `relayed` 的 `gap` · 本机那条流整行丢了）：丢的可能是一格活卡成品、说不准是哪一处 ⇒ 订了那台活卡的每一条订阅，
    /// 每一处下一格先交整份（[`plan_live_cards`]），之后照旧交尾巴。
    pub fn live_gap(&self, origin: &crate::origin::Origin) {
        let origin_s = origin.to_string();
        for sub in self
            .inner
            .lock()
            .subs
            .iter_mut()
            .filter(|s| s.kind == SubKind::LiveCard && s.origin == origin_s)
        {
            sub.live_blind = true;
            sub.live_fresh.clear();
        }
    }

    /// 订阅方报「我还能吃多少」（累加）。手里有没说的丢失、而此刻有 credit 了 ⇒ 当场原位给 `Gap`。
    pub fn want(&self, label: &str, id: u64, more: u32) {
        let (sink, gap) = {
            let mut inner = self.inner.lock();
            let sink = Arc::clone(&inner.sink);
            let gap = inner
                .subs
                .iter_mut()
                .find(|s| s.label == label && s.id == id)
                .and_then(|sub| {
                    sub.credit += i64::from(more);
                    if sub.credit > 0 {
                        sub.gap_from.take().map(|from_seq| Item::Gap {
                            from_seq,
                            to_seq: Some(sub.next),
                        })
                    } else {
                        None
                    }
                });
            (sink, gap)
        };
        self.credit_changed.notify_waiters();
        if let Some(gap) = gap {
            sink.deliver(label, id, vec![gap]);
        }
    }

    /// 撤订阅（本地撤单）：之后一格都不再交；在等 credit 的重放随之停。
    pub fn stop(&self, label: &str, id: u64) {
        let gone = Self::take_subs(&mut self.inner.lock(), |s| s.label == label && s.id == id);
        self.credit_changed.notify_waiters();
        self.unfollow_dropped(gone);
    }

    /// 那台机器的内容流接上了 / 断了（`stream_source` 的连接与本机那条流的起落调它）⇒ 订了它的每条订阅
    /// 原位收一格 `Seen` / `Unseen`（状态没变就不重复说）。
    pub fn origin_seen(&self, origin: &crate::origin::Origin, seen: bool) {
        let origin_s = origin.to_string();
        let origin = origin_s.as_str();
        let (sink, told) = {
            let mut inner = self.inner.lock();
            inner.seen.insert(origin.to_string(), seen);
            let sink = Arc::clone(&inner.sink);
            let told: Vec<(String, u64)> = inner
                .subs
                .iter_mut()
                .filter(|s| s.origin == origin && s.told_seen != seen)
                .map(|s| {
                    s.told_seen = seen;
                    (s.label.clone(), s.id)
                })
                .collect();
            (sink, told)
        };
        for (label, id) in told {
            sink.deliver(&label, id, vec![seen_item(seen, false)]);
        }
    }

    /// 那台机器的后端说「某样东西变了」（`changed` 帧；本机远端两条流同一个口）⇒ 订了那台 `changed/<topic>` 的每条订阅收一格 `cell`
    /// （`{key?, rev?, body?}` 的文本，原样不解释；有 credit 当场交；没有 ⇒ 丢、位置照占、下一次交之前原位 `Gap` —— 与实时行同一套）。
    /// 界面那一路与文件窗口那一路（[`Self::subscribe_stream`]）在同一张订阅表里，一次扇出。
    pub fn changed(&self, origin: &crate::origin::Origin, topic: &str, cell: String) {
        self.fan_out(
            SubKind::Changed,
            origin,
            Some(topic),
            Body(cell.into_bytes()),
        );
    }

    /// 本机后端里那一趟测试连接推来一格（分派第一层 `stream_source::route` 直接交来）：**不进留存**，
    /// 交给订了 `<local>` 上 `probe-progress/<那张票>` 的订阅（credit 与 `Gap` 与 `changed/<主题>` 同一套；界面给的窗口远大于一趟的格数）。
    pub fn on_probe(&self, ticket: &str, cell: String) {
        self.fan_out(
            SubKind::Probe,
            &crate::origin::Origin::local(),
            Some(ticket),
            Body(cell.into_bytes()),
        );
    }

    /// 那台后端推来终端订阅的一格（分派第一层 `stream_source::route` 直接交来，本机远端同一处）：**不进留存**，
    /// 交给订了那台 `terminal-screen/<那张票>` 的订阅（credit 与 `Gap` 与 `probe-progress` 同一套；后端一帧在途等回执，格数本来就少）。
    pub fn on_terminal_screen(&self, origin: &crate::origin::Origin, ticket: &str, cell: String) {
        self.fan_out(
            SubKind::Screen,
            origin,
            Some(ticket),
            Body(cell.into_bytes()),
        );
    }

    /// 没有留存的那几种流的扇出：订了 `origin` 上 `kind`（给了 `only` 就只要那一个）的每条订阅收一格 `body`
    /// （有 credit 当场交；没有 ⇒ 丢、位置照占、下一次交之前原位 `Gap`）。锁里只排计划，交在锁外。
    fn fan_out(
        &self,
        kind: SubKind,
        origin: &crate::origin::Origin,
        only: Option<&str>,
        body: Body,
    ) {
        let origin_s = origin.to_string();
        let origin = origin_s.as_str();
        let (sink, plans) = {
            let mut inner = self.inner.lock();
            let sink = Arc::clone(&inner.sink);
            let plans: Vec<(String, u64, Vec<Item>)> = inner
                .subs
                .iter_mut()
                .filter(|s| {
                    s.kind == kind
                        && s.origin == origin
                        && only.is_none_or(|t| s.only.as_deref() == Some(t))
                })
                .map(|s| {
                    let items = plan_live(s, vec![body.clone()]);
                    (s.label.clone(), s.id, items)
                })
                .filter(|(_, _, items)| !items.is_empty())
                .collect();
            (sink, plans)
        };
        for (label, id, items) in plans {
            sink.deliver(&label, id, items);
        }
    }

    /// 主窗口报「此刻在看这几个会话」（整份换；`(origin 线上串, sid)`）。没变就不惊动谁。
    pub fn set_main_watch(&self, sessions: impl IntoIterator<Item = (String, String)>) {
        let next: BTreeSet<TailKey> = sessions.into_iter().collect();
        let moved = {
            let mut inner = self.inner.lock();
            let moved = inner.main_watch != next;
            inner.main_watch = next;
            moved
        };
        if moved {
            self.watch_moved();
        }
    }

    /// 主窗口报「手上有这几个 tab」（整份换；`(origin 线上串, sid)`）。没变就不惊动谁。
    pub fn set_main_kept(&self, sessions: impl IntoIterator<Item = (String, String)>) {
        let next: BTreeSet<TailKey> = sessions.into_iter().collect();
        let moved = {
            let mut inner = self.inner.lock();
            let moved = inner.main_kept != next;
            inner.main_kept = next;
            moved
        };
        if moved {
            self.watch_moved();
        }
    }

    /// 那台那条流该报的「在看」名单：主窗口在看的那台上的会话 ∪ 那台上有 `session-lines/<sid>` 订阅的会话。
    /// 主窗口还没报过 ⇒ 只有查看窗那几条（冷起不全发全拉：界面第一次报的那个 tab 照「刚进名单」补）。
    pub fn watched(&self, origin: &crate::origin::Origin) -> BTreeSet<String> {
        let origin_s = origin.to_string();
        let origin = origin_s.as_str();
        let inner = self.inner.lock();
        let mut out: BTreeSet<String> = inner
            .main_watch
            .iter()
            .filter(|(o, _)| o == origin)
            .map(|(_, sid)| sid.clone())
            .collect();
        out.extend(
            inner
                .subs
                .iter()
                .filter(|s| s.kind == SubKind::Lines && s.origin == origin)
                .filter_map(|s| s.only.clone()),
        );
        out
    }

    /// 那台手上留着的会话：留存里那台有行的那几条 ∪ 主窗口那台上的 tab（随名单报给那台，那台不在说的它答已结束）。
    pub fn kept(&self, origin: &crate::origin::Origin) -> BTreeSet<String> {
        let inner = self.inner.lock();
        kept_of(&inner.tails, &inner.main_kept, &origin.to_string())
    }

    /// 留存里有行的那几条变了 ⇒ 名单那一侧重报（与「在看」同一个收端）。
    fn tell_kept(&self, inner: &mut Inner) {
        if std::mem::take(&mut inner.kept_moved) {
            self.watch_moved();
        }
    }

    /// 「在看」或手上留着的可能变了就醒的那个收端（`stream_watch` 拿它等）。
    pub fn watch_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.watch_tick.subscribe()
    }

    fn watch_moved(&self) {
        self.watch_tick.send_modify(|t| *t += 1);
    }

    /// 那台那条流回了「刚进名单的会话从第几行起上流」（`stream-watch` 应答的 `from[]`）：
    ///
    /// ① 留存修成**连着的**：这个会话留存里 `seq` 之下那段要是与 `seq` 之间有缺口（没在看的那段没上流），整段丢、
    ///   底线抬到 `seq`（之后到的更低的行不进）⇒ F5 / 开窗重放出来的永远是连着的一段，往下的由界面按行号 / 按骨架取回；
    /// ② 交那台的会话流一格 `watch`（没 credit 也照交、不丢）：主窗口的 tab 与那个会话的查看窗据它补上 `[已有, seq)`。
    pub fn on_watch_from(
        &self,
        origin: &crate::origin::Origin,
        from: Vec<cmd_wire::sessions::record::watch::WatchFrom>,
    ) {
        let origin_s = origin.to_string();
        let origin = origin_s.as_str();
        {
            let mut inner = self.inner.lock();
            for w in &from {
                cut_to_contiguous(&mut inner, &(origin.to_string(), w.sid.clone()), w.seq);
            }
            self.tell_kept(&mut inner);
        }
        let frames: Vec<SessionStreamFrame> =
            from.into_iter().map(SessionStreamFrame::Watch).collect();
        self.on_lifecycle(origin, frames);
    }

    /// 把那个 sid 的留存整条丢（各台上同名的都丢：界面关 tab 只说 sid）。
    /// 用户主动关闭 archived Tab 时调用 —— 否则 F5 刷新会重放出来"复活" Tab。
    pub fn forget(&self, session_id: &str) {
        let mut inner = self.inner.lock();
        let keys: Vec<TailKey> = inner
            .tails
            .keys()
            .filter(|k| k.1 == session_id)
            .cloned()
            .collect();
        for k in keys {
            drop_tail(&mut inner, &k);
        }
        self.tell_kept(&mut inner);
    }

    /// 读数口（只给判据）。
    #[cfg(test)]
    pub fn stats(&self) -> ReplayStats {
        let inner = self.inner.lock();
        ReplayStats {
            history_len: inner.tails.values().map(|t| t.lines.len()).sum(),
            sessions: inner.tails.len(),
            trimmed_total: inner.trimmed_total,
            held_bytes: inner.held_bytes,
        }
    }

    /// Batch8-F26：远端快照排队的优先 sid（F19"上次所在 tab"）。
    pub fn priority_sid(&self) -> Option<String> {
        self.inner.lock().priority_sid.clone()
    }
}

/// 一条订阅的重放：起停骨架（行前）· 留存行（按 credit）· 起停终局（行后）。
struct ReplayJob {
    label: String,
    id: u64,
    generation: u64,
    lines: Vec<JsonlLinePayload>,
    before: Vec<Body>,
    after: Vec<Body>,
}

impl Default for EventReplay {
    fn default() -> Self {
        Self::new()
    }
}

/// 一处活卡变了（`change`；那一处此刻整份由 `whole` 现取，只在要交整份时取）⇒ 交给订了那台机器 `session-live-card` 的每一条订阅的那几格：
/// 一段字只换了一张卡的尾巴 ⇒ 交尾巴（前几块不变 ＋ 新的一两块），别的交那一处整份。有 credit 当场交；没有 ⇒ 丢、位置照占、
/// 下一次交之前原位 `Gap`（与会话行实时那一份同一个 [`plan_live`]）。**不等 credit、不攒**：一条订阅丢过某一处的格 ⇒ 那一处下一格交整份；
/// 那台流上丢过一格（[`EventReplay::live_gap`]，说不准丢的是哪一处）⇒ 每一处下一格都先交整份 —— 界面从不在缺了一格的底子上接尾巴。
/// 对账 · 缺口 · 覆盖都在后端（`observe/live.rs`），界面只照画。
fn plan_live_cards(
    subs: &mut [Sub],
    origin: &crate::origin::Origin,
    change: cmd_wire::live::LiveChange,
    whole: impl FnOnce() -> cmd_wire::live::LiveCards,
) -> Vec<(String, u64, Vec<Item>)> {
    use cmd_wire::live::LiveChange;
    let origin_s = origin.to_string();
    let at = change.at();
    let body_of = |live: LiveChange| {
        let payload = crate::ui_contract::SessionLiveCardsPayload {
            origin: origin.clone(),
            live,
        };
        Body(serde_json::to_vec(&payload).unwrap_or_default())
    };
    let is_tail = matches!(change, LiveChange::Tail { .. });
    let mine = |s: &Sub| s.kind == SubKind::LiveCard && s.live && s.origin == origin_s;
    let owes_whole =
        |s: &Sub| s.live_stale.contains(&at) || (s.live_blind && !s.live_fresh.contains(&at));
    let whole_body = (is_tail && subs.iter().any(|s| mine(s) && owes_whole(s)))
        .then(|| body_of(LiveChange::Whole { whole: whole() }));
    let body = body_of(change);
    let mut plans: Vec<(String, u64, Vec<Item>)> = Vec::new();
    for sub in subs.iter_mut().filter(|s| mine(s)) {
        let b = match &whole_body {
            Some(w) if owes_whole(sub) => w.clone(),
            _ => body.clone(),
        };
        let items = plan_live(sub, vec![b]);
        if items.iter().any(|i| matches!(i, Item::Frame { .. })) {
            sub.live_stale.remove(&at);
            if sub.live_blind {
                sub.live_fresh.insert(at.clone());
            }
        } else {
            sub.live_stale.insert(at.clone());
        }
        if !items.is_empty() {
            plans.push((sub.label.clone(), sub.id, items));
        }
    }
    plans
}

/// 那台手上留着的（[`EventReplay::kept`]）：留存里那台有行的 ∪ 主窗口那台上的 tab。
fn kept_of(
    tails: &BTreeMap<TailKey, Tail>,
    main_kept: &BTreeSet<TailKey>,
    origin: &str,
) -> BTreeSet<String> {
    tails
        .iter()
        .filter(|(k, t)| k.0 == origin && !t.lines.is_empty())
        .map(|(k, _)| k)
        .chain(main_kept.iter().filter(|k| k.0 == origin))
        .map(|k| k.1.clone())
        .collect()
}

/// 留存里这条订阅要的那些行：订的那台上的各条（只要一个会话的只取那一条），按键序、每条内到达序。
fn held_for(tails: &BTreeMap<TailKey, Tail>, sub: &Sub) -> Vec<JsonlLinePayload> {
    if sub.kind != SubKind::Lines {
        return Vec::new();
    }
    tails
        .iter()
        .filter(|(k, _)| k.0 == sub.origin && sub.only.as_deref().is_none_or(|s| s == k.1))
        .flat_map(|(_, t)| t.lines.iter().cloned())
        .collect()
}

/// 一条会话的留存整条丢（关掉已结束的 tab · 记录文件从头重读、旧的一代作废 · 总量超了）。返回丢掉的行数。
fn drop_tail(inner: &mut Inner, key: &TailKey) -> usize {
    let Some(t) = inner.tails.remove(key) else {
        return 0;
    };
    inner.held_bytes -= t.bytes;
    inner.kept_moved |= !t.lines.is_empty();
    if !t.lines.is_empty() {
        tracing::info!(
            "event_replay drop [{}] {}: {} entries / {} bytes",
            key.0,
            key.1,
            t.lines.len(),
            t.bytes
        );
    }
    t.lines.len()
}

/// 「从 `seq` 起上流」那一刻修留存（[`EventReplay::on_watch_from`] ①）：`seq` 之下那段与 `seq` 之间有缺口 ⇒ 整段丢、底线抬到 `seq`。
/// 连着的（最高那条就是 `seq − 1`）不动。没留存的也立底线（之后到的更低的行与 `seq` 之间照样可能隔着没上流的那段）。
fn cut_to_contiguous(inner: &mut Inner, key: &TailKey, seq: u64) {
    let t = inner.tails.entry(key.clone()).or_default();
    let below = t.lines.iter().map(|p| p.seq).filter(|&s| s < seq).max();
    if below.is_some_and(|b| b + 1 >= seq) {
        return;
    }
    let had = !t.lines.is_empty();
    let mut freed = 0;
    t.lines.retain(|p| {
        let keep = p.seq >= seq;
        if !keep {
            freed += held_size(p);
        }
        keep
    });
    t.bytes -= freed;
    t.floor = Some(t.floor.map_or(seq, |f| f.max(seq)));
    let emptied = had && t.lines.is_empty();
    inner.held_bytes -= freed;
    inner.kept_moved |= emptied;
}

/// 进留存的唯一入口：修尾巴（[`push_and_trim`]）＋ 总量超了就丢（[`evict_over_cap`]）。
fn hold(
    inner: &mut Inner,
    book: &parking_lot::RwLock<crate::session_book::Book>,
    payloads: &[JsonlLinePayload],
) {
    push_and_trim(inner, payloads);
    evict_over_cap(inner, book);
}

/// →进账：每行进它那条留存，一条超过 `KEEP + SLACK` 就修回 `KEEP`（只动那一条）。
///
/// 修剪过的会话，之后到达、seq **低于**它最低留存那一条的行（尾部优先快照的头段回填）⇒ **不进留存**：
/// 它们进来也会在下一次修剪时被第一批丢掉。这些行照样实时发给已就绪的前端（本函数只管留存）；F5 之后前端要，按行号取回。
fn push_and_trim(inner: &mut Inner, payloads: &[JsonlLinePayload]) {
    inner.tick += 1;
    let tick = inner.tick;
    let mut over: Vec<TailKey> = Vec::new();
    let mut fresh = false;
    for p in payloads {
        let key = tail_key(p);
        let t = inner.tails.entry(key.clone()).or_default();
        if t.floor.is_some_and(|f| p.seq < f) {
            continue;
        }
        fresh |= t.lines.is_empty();
        let size = held_size(p);
        t.lines.push_back(p.clone());
        t.bytes += size;
        t.touched = tick;
        if t.lines.len() > REPLAY_TAIL_KEEP + TRIM_SLACK && !over.contains(&key) {
            over.push(key);
        }
        inner.held_bytes += size;
    }
    inner.kept_moved |= fresh;
    for key in over {
        trim_to_tail(inner, &key);
    }
}

/// 把一条会话修回尾巴 `KEEP` 条 —— **按 seq 取最大的那些，不按到达序**：
/// 远端快照走 `--read-session-tail`（尾部优先），到达序是「尾块在前、头块在后」，按到达序丢会把尾巴丢掉。
/// 只过那一条（O(那个会话的留存)）。返回丢掉的条数。
fn trim_to_tail(inner: &mut Inner, key: &TailKey) -> usize {
    let Some(t) = inner.tails.get_mut(key) else {
        return 0;
    };
    if t.lines.len() <= REPLAY_TAIL_KEEP {
        return 0;
    }
    let mut seqs: Vec<u64> = t.lines.iter().map(|p| p.seq).collect();
    seqs.sort_unstable_by(|a, b| b.cmp(a));
    let floor = seqs[REPLAY_TAIL_KEEP - 1];
    let before = t.lines.len();
    let mut freed = 0;
    t.lines.retain(|p| {
        let keep = p.seq >= floor;
        if !keep {
            freed += held_size(p);
        }
        keep
    });
    t.bytes -= freed;
    t.floor = Some(floor);
    let dropped = before - t.lines.len();
    let kept = t.lines.len();
    inner.held_bytes -= freed;
    inner.trimmed_total += dropped as u64;
    tracing::info!(
        "[replay] [{}] {} 修剪到尾巴 {kept} 条（丢 {dropped}，seq < {floor}）；留存 {} 字节",
        key.0,
        key.1,
        inner.held_bytes
    );
    dropped
}

/// 总留存超了上限 ⇒ 整条丢，直到回到上限之内：先丢成品缓存里已经不活的会话，再丢活的；同一档里先丢最久没进过行的。
/// 刚进过行的那几条（这一批的）留到最后，只剩它们时停（一拍之内最多越过上限这一批的量）。
fn evict_over_cap(inner: &mut Inner, book: &parking_lot::RwLock<crate::session_book::Book>) {
    if inner.held_bytes <= inner.held_cap {
        return;
    }
    let book = book.read();
    let mut order: Vec<(bool, u64, TailKey)> = inner
        .tails
        .iter()
        .filter(|(_, t)| t.touched != inner.tick)
        .map(|(k, t)| {
            let live = book.is_live(&crate::origin::Origin::named(k.0.clone()), &k.1);
            (live, t.touched, k.clone())
        })
        .collect();
    drop(book);
    order.sort();
    for (_, _, key) in order {
        if inner.held_bytes <= inner.held_cap {
            break;
        }
        drop_tail(inner, &key);
    }
}

/// Batch5-F19：分组切块——priority session（用户上次所在 tab）的块在前，其余
/// payload 保原序成组随后；两组内部均沿 [`build_chunks`] 的末块先发。所有
/// payload 不丢不重；`priority_sid` 为 None 或不命中任何 payload 时**逐字节
/// 等价** `build_chunks(snapshot)`（rest 即全量）。
fn build_priority_chunks(
    snapshot: Vec<JsonlLinePayload>,
    priority_sid: Option<&str>,
) -> Vec<Vec<JsonlLinePayload>> {
    let Some(sid) = priority_sid else {
        return build_chunks(&snapshot);
    };
    // 按值 partition：调用方本就拥有 snapshot，白拿这份拷贝（审计 S2）。
    let (pri, rest): (Vec<JsonlLinePayload>, Vec<JsonlLinePayload>) =
        snapshot.into_iter().partition(|p| p.session_id == sid);
    if pri.is_empty() {
        return build_chunks(&rest);
    }
    let mut chunks = build_chunks(&pri);
    chunks.extend(build_chunks(&rest));
    chunks
}

/// 切块策略（P5.4 B 重构简化）：按 CHUNK_SIZE 切块，**末块先发**——最新一段
/// 先到达前端 → DOM stickToBottom 让用户立刻看到最新内容。后续块（更老内容）
/// 前端按 seq 自动排到正确位置。
///
/// **不再区分 head / older / per_session** —— 前端 RecordTimeline 按 seq 排序，
/// 块内顺序对 DOM 无影响（只影响"用户多快看到这一段"）。chunks[0] = 最新一段，
/// chunks[N-1] = 最老一段，跟 v2.3 head-first 视觉效果一致但代码大幅简化。
fn build_chunks(snapshot: &[JsonlLinePayload]) -> Vec<Vec<JsonlLinePayload>> {
    let mut chunks: Vec<Vec<JsonlLinePayload>> = Vec::new();
    let total = snapshot.len();
    let mut end = total;
    while end > 0 {
        let start = end.saturating_sub(CHUNK_SIZE);
        chunks.push(snapshot[start..end].to_vec());
        end = start;
    }
    chunks
}

#[cfg(test)]
#[path = "../../../../tests/frontend/shell/event_replay_tests.rs"]
mod tests;

// 本文件那几个流名，连同 `ui_contract::events` 的事件名，生成进 `src/frontend/ui/generated/shell-names.ts`（界面读那一份）。
#[cfg(test)]
#[path = "../../../../tests/frontend/shell/shell_names_export.rs"]
mod shell_names_export;
