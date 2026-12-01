//! **tee 的消费侧（后端这一半）**：常驻后端进程内那一份中转抄出来的 SSE 事件交给整台一份的活卡（[`crate::observe::live`]），
//! 活卡按每条流连接的名单把 `live` 帧排进它的发件箱；这条连接的写者最低优先取。
//!
//! ```text
//! 中转转发线程 ── TeeSink(tap 口) ── TapHub::offer ──▶ Live（锁里折、记账、分发件箱）──Notify──▶ TapRx ──▶ stream/writer.rs::writer_task（出方向 ＞ 应答 ＞ 这一路）──▶ wire
//! ```
//!
//! - **一个进程一个 hub**（[`hub`]）。没人连着时照收：卡照样长，后来接上的连接先拿到每张卡的整张。
//! - **不许阻塞转发**：`offer` 只在锁里做内存里的折与记账，不等 IO、不等任何连接。
//! - **不许挤掉内容帧**：这一路不进出方向那条大通道；`writer_task` 只在出方向与应答都空时才取它。
//! - 上界：每条连接的发件箱 ≤ `live::LIVE_OUTBOX_CAP` 件，满了合成整卡（见 `observe/live.rs` 头注）。

use crate::observe::live::Live;
use crate::relay::{TapEvent, TapPort};
use crate::wire::FrameMake as _;
#[cfg(test)]
use crate::wire::Topic;
use crate::wire::{Changed, Frame};
use std::sync::{Arc, Mutex};

/// 进程级 hub：整台一份的活卡。
pub(crate) struct TapHub {
    live: Mutex<Live>,
}

impl Default for TapHub {
    fn default() -> Self {
        Self::new(crate::agents::stream_families())
    }
}

impl TapHub {
    /// 一份 hub：流按这几家的协议面折（生产 ＝ 注册表里的各家；判据给假适配层那一形）。运行簿先是空的一本，起 watcher 时 [`adopt`]。
    pub(crate) fn new(families: Vec<crate::agents::StreamFamily>) -> Self {
        Self {
            live: Mutex::new(Live::new(
                Arc::new(crate::observe::runs::RunBook::default()),
                families,
            )),
        }
    }

    pub(crate) fn live(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl TapPort for TapHub {
    /// 0 号那一件带来的请求头先记进会话的请求标记（会话事实定上下文上限时读）；
    /// 整件交给每发用量那一本（[`crate::accounts::quota::spend::Spend::tap`]）；再交给活卡（锁里只做内存里的事）。
    /// 恒收：号已由 tee 占掉，卡上的缺口由活卡判。
    fn offer(&self, ev: TapEvent) -> bool {
        if ev.n == 0 {
            crate::observe::relay_marks::note(&ev.stream, &ev.heads);
        }
        crate::accounts::quota::spend::book().tap(&ev, crate::common::time::now_secs());
        self.live().tap(ev);
        true
    }
}

impl crate::observe::runs::BookWatch for TapHub {
    fn rid(&self, sid: &str, rid: &str, owner: Option<Option<String>>) {
        self.live().record(sid, rid, owner);
    }
    fn gone(&self, sid: &str) {
        self.live().gone(sid);
    }
}

/// 进程级那一个 hub。中转（`relay::host`）拿它当 tap 口，两条载体的写者从它接。
pub(crate) fn hub() -> Arc<TapHub> {
    static HUB: std::sync::OnceLock<Arc<TapHub>> = std::sync::OnceLock::new();
    Arc::clone(HUB.get_or_init(Default::default))
}

/// 中转（`relay::host`）要的那个 tap 口：就是进程级那一个 hub。
pub fn port() -> Arc<dyn TapPort> {
    hub()
}

/// 起这台 watcher 之后一次：活卡改用它写的那一本运行簿（流归位按它定归哪个运行），运行簿记录到了 / 会话走了告诉活卡。
pub fn adopt(book: &Arc<crate::observe::runs::RunBook>) {
    let h = hub();
    h.live()
        .adopt(book.clone(), crate::agents::stream_families());
    book.watch_with(h);
}

/// 写者那一侧要的东西：「最低优先那一路的下一帧」。写者（`stream/writer.rs::writer_task`）只认这个口，不认帧从哪来 ——
/// 生产里是 [`TapRx`]（活卡的发件箱）；判据拿一条手喂的帧通道当它，量「这一路灌满时内容帧一条不少」。
pub trait TapSource {
    /// 下一帧；`None` = 这条来源不会再有东西了（发送端已被换掉）。
    fn next(&mut self) -> impl std::future::Future<Output = Option<Frame>> + Send;
}

/// 一条流连接订的东西，只列在这一处：活卡那个 hub ＋ 几条进程级通道 ＋ 小成品怎么现算。
/// 生产 ＝ [`Sources::process`]（进程级那一份）；判据从 [`Sources::bare`] 起、只填要测的那几格，其余一律不订。
pub(crate) struct Sources {
    /// 活卡（生产 ＝ [`hub`]）。
    pub(crate) hub: Arc<TapHub>,
    /// 轮换的节点通道（[`crate::accounts::rotation::nodes`]）：事实变了推 `changed {quota}`；某个会话那一条变了推
    /// `changed {rotation, key: sid}`；策略目录 · 本机用哪份变了推 `changed {rotation_strategies}`。`None` ＝ 不订。
    pub(crate) nodes:
        Option<tokio::sync::broadcast::Receiver<crate::accounts::rotation::nodes::Node>>,
    /// 这一端的机器表变了的铃（推一帧 `changed {machines}`）；`None` ＝ 不订。
    pub(crate) machines: Option<tokio::sync::broadcast::Receiver<()>>,
    /// 这一端连的某台远端的状态成品变了的通道（推一帧 `changed {machine, key: 那台, body: 成品}`；
    /// 带着变了的各台那几句 ⇒ 再推一帧 `changed {empty}`）；`None` ＝ 不订。
    pub(crate) machine:
        Option<tokio::sync::broadcast::Receiver<crate::control::machine_state::Moved>>,
    /// 正被浏览的某个目录有了动静的通道（推一帧 `changed {files_dir, key: 那个目录}`）；`None` ＝ 不订。
    pub(crate) dirs: Option<tokio::sync::broadcast::Receiver<String>>,
    /// 这台会话清单的节点（[`crate::history::list_node`]，只留最新）：响了推一帧 `changed {history_list}`；`None` ＝ 不订。
    pub(crate) list: Option<tokio::sync::watch::Receiver<u64>>,
    /// 桌面附件草稿那一排变了的通道（[`crate::control::sessions::record::attach_upload::changes`]：推一帧 `changed {attach, key: 草稿号, body: 那一排}`）；`None` ＝ 不订。
    pub(crate) attach: Option<
        tokio::sync::broadcast::Receiver<cmd_wire::sessions::record::attachment::AttachDraftShown>,
    >,
    /// 各功能自己造好那一臂推的 `changed`（[`crate::wire::pushed::changes`]：插件推的 · 计划变了那一帧；原样推出去，不认是谁推的）；`None` ＝ 不订。
    pub(crate) pushed: Option<tokio::sync::broadcast::Receiver<Changed>>,
    /// 一阵轮换节点现算出的小成品，与别的连接共用的那一份（生产 ＝ [`node_bodies`]）；`None` ＝ 不共用，这条连接自己算。
    pub(crate) shared: Option<Arc<NodeBodies>>,
    /// 帧里的小成品怎么现算（生产 ＝ [`crate::wire::topic_hook::body`]；判据那一形不现算）。
    pub(crate) bodies: crate::wire::topic_hook::Bodies,
}

/// 共用的那一份小成品放多久：一阵轮换节点里各条连接几毫秒内各取一回；写者落后很久才取的那条连接重算，不拿陈旧的时刻字。
#[expect(
    clippy::disallowed_methods,
    reason = "不是醒来做事的定时器：只在取共用那一份时比一下放了多久，过了就重算；没人等它到点"
)]
pub(crate) const BODY_SHARED_FOR: std::time::Duration = std::time::Duration::from_secs(2);

/// 一阵轮换节点现算出的小成品，各条流连接共用一份：键是（主题 · key · 时区）。
/// 它自己也订着轮换节点通道：通道上又来了一件（或落后丢了几件）⇒ 那一份作废；放了超过 [`BODY_SHARED_FOR`] ⇒ 也作废。
/// 现算在锁里做（同步，读这台自己的盘，毫秒级）：同一阵里后来的连接等前一条算完、拿同一份，不各算一遍。
pub(crate) struct NodeBodies {
    memo: Mutex<Memo>,
}

struct Memo {
    /// 订着同一条轮换节点通道：上次算过之后又来了几件，靠它知道。
    heard: tokio::sync::broadcast::Receiver<crate::accounts::rotation::nodes::Node>,
    /// 这一份从什么时候起算的（`None` ＝ 还没算过）。
    since: Option<tokio::time::Instant>,
    /// （主题 · key · 时区）⇒ 现算出的那一臂。
    got: Vec<((crate::wire::Topic, Option<String>, String), Changed)>,
}

impl NodeBodies {
    /// 一份：`heard` ＝ 订着连接们订的那条轮换节点通道（生产 ＝ [`crate::accounts::rotation::nodes::bus`]；判据各用自己那条）。
    pub(crate) fn new(
        heard: tokio::sync::broadcast::Receiver<crate::accounts::rotation::nodes::Node>,
    ) -> Self {
        Self {
            memo: Mutex::new(Memo {
                heard,
                since: None,
                got: Vec::new(),
            }),
        }
    }

    /// 那一臂带上小成品：这一阵已有人算过同一（主题 · key · 时区）⇒ 交那一份；不然照 `bodies` 现算、放进来；现算不出 ⇒ 原样。
    fn body(
        &self,
        bodies: crate::wire::topic_hook::Bodies,
        bare: Changed,
        tz: &crate::common::time::Tz,
    ) -> Changed {
        use tokio::sync::broadcast::error::TryRecvError;
        let mut m = self.memo.lock().unwrap_or_else(|e| e.into_inner());
        let mut moved = false;
        loop {
            match m.heard.try_recv() {
                Ok(_) | Err(TryRecvError::Lagged(_)) => moved = true,
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "不是醒来做事的定时器：取共用那一份时读一次钟，比它放了多久（用 tokio 的钟，判据能停表快进）"
        )]
        let now = tokio::time::Instant::now();
        if moved
            || m.since
                .is_none_or(|at| now.duration_since(at) >= BODY_SHARED_FOR)
        {
            m.got.clear();
            m.since = Some(now);
        }
        // 时区没有相等可比：按它的调试形认（同一个时区同一形）。
        let key = (
            bare.topic(),
            bare.key().map(str::to_string),
            format!("{tz:?}"),
        );
        if let Some((_, c)) = m.got.iter().find(|(k, _)| *k == key) {
            return c.clone();
        }
        match bodies(key.0, key.1.as_deref(), tz) {
            Some(c) => {
                m.got.push((key, c.clone()));
                c
            }
            None => bare,
        }
    }
}

/// 进程级那一份共用的小成品（订进程里那条轮换节点通道）。
pub(crate) fn node_bodies() -> Arc<NodeBodies> {
    static SHARED: std::sync::OnceLock<Arc<NodeBodies>> = std::sync::OnceLock::new();
    Arc::clone(SHARED.get_or_init(|| {
        Arc::new(NodeBodies::new(
            crate::accounts::rotation::nodes::bus().subscribe(),
        ))
    }))
}

impl Sources {
    /// 进程级那一份：一条连接接上时订一次。
    pub(crate) fn process() -> Self {
        Self {
            hub: hub(),
            nodes: Some(crate::accounts::rotation::nodes::bus().subscribe()),
            machines: Some(crate::control::machines::changes().subscribe()),
            machine: Some(crate::control::machine_state::changes().subscribe()),
            dirs: Some(crate::faces::files::files_face::dir_changes()),
            list: Some(crate::history::list_node::node().subscribe()),
            attach: Some(crate::control::sessions::record::attach_upload::changes().subscribe()),
            pushed: Some(crate::wire::pushed::changes().subscribe()),
            shared: Some(node_bodies()),
            bodies: crate::wire::topic_hook::body,
        }
    }
}

/// 一条流连接最低优先的那一路（写者那一侧拿它）：活卡的发件箱 ＋ 几种 `changed` 推送。只交出**帧**。
pub struct TapRx {
    /// 这条连接订的那几样（整份；通道没了的那一格当场摘成 `None`）。
    src: Sources,
    /// 这条连接在活卡上的号 · 叫醒口。
    id: u64,
    wake: Arc<tokio::sync::Notify>,
    /// 这条连接看的那一台的时区（attach 带来的）：小成品里的时刻字按它写。
    tz: crate::common::time::Tz,
    out: std::collections::VecDeque<Frame>,
    /// 这条连接要折好的成品（attach 行 `folded`，桌面壳）⇒ 它发件箱之后那一块活卡板：取到的 `live_card` 折进板、交的是 `live_now`
    /// （变了的那一处 ＋ 那一处整份）。发件箱满 ⇒ 活卡合成整卡 ⇒ 板交整份，原有那条保证照用。不要 ⇒ `None`，照原样交 `live_card`。
    board: Option<face_core::live::Board>,
}

impl TapRx {
    /// 这条连接此刻在看哪几个会话（整份换；与 watcher 那份名单同拍交）。
    pub fn watch_handle(&self) -> LiveWatch {
        LiveWatch {
            hub: self.src.hub.clone(),
            id: self.id,
        }
    }
}

/// 一条连接把名单交给活卡的口（可以有好几份）。
#[derive(Clone)]
pub struct LiveWatch {
    hub: Arc<TapHub>,
    id: u64,
}

impl LiveWatch {
    pub fn watch(&self, sids: &[String]) {
        self.hub.live().watch(self.id, sids);
    }
}

impl Drop for TapRx {
    fn drop(&mut self) {
        self.src.hub.live().leave(self.id);
    }
}

impl TapRx {
    /// 发件箱里取到的一帧 ⇒ 交出去的那一帧：要成品的连接把 `live_card` 折进板，交 `live_now`（板上没变 ⇒ `None`，不交）；别的原样。
    fn fold(&mut self, f: Frame) -> Option<Frame> {
        let (Some(board), Frame::LiveCard(card)) = (self.board.as_mut(), &f) else {
            return Some(f);
        };
        board.step(card).map(Frame::LiveNow)
    }

    /// 一帧 `changed`：现算得出小成品的主题换成带体的那一臂（同步：读这台自己的盘，毫秒级；算完才进 `out`，被别的分支抢先也不丢）。
    /// 共用一份的连接先看这一阵别的连接算过没有（[`NodeBodies`]）。
    fn changed(&self, bare: Changed) -> Frame {
        let c = match &self.src.shared {
            Some(shared) => shared.body(self.src.bodies, bare, &self.tz),
            None => (self.src.bodies)(bare.topic(), bare.key(), &self.tz).unwrap_or(bare),
        };
        Frame::changed(c)
    }
}

impl TapSource for TapRx {
    /// 取消安全：收到的那一件在同一次 poll 里折完、进 `out`，被别的分支抢先时什么都不丢。
    async fn next(&mut self) -> Option<Frame> {
        loop {
            if let Some(f) = self.out.pop_front() {
                return Some(f);
            }
            let pulled = self.src.hub.live().pull(self.id);
            if let Some(f) = pulled {
                match self.fold(f) {
                    Some(f) => return Some(f),
                    None => continue,
                }
            }
            tokio::select! {
                () = self.wake.notified() => {}
                moved = node_moved(&mut self.src.nodes) => match moved {
                    Some(fs) => {
                        for c in fs {
                            let f = self.changed(c);
                            self.out.push_back(f);
                        }
                    }
                    None => self.src.nodes = None,
                },
                moved = bell_moved(&mut self.src.machines) => match moved {
                    // 落后丢了几件也照推一帧（客户端反正整份重问）。
                    Some(()) => self.out.push_back(Frame::changed(Changed::Machines {})),
                    None => self.src.machines = None,
                },
                moved = item_moved(&mut self.src.machine) => match moved {
                    Some(Some(m)) => {
                        self.out.push_back(Frame::changed(Changed::Machine {
                            key: m.machine,
                            body: Some(m.state),
                        }));
                        // 各台合一次写好的那几句随这一下变了（机器状态那一侧判过一次）⇒ 跟着推。
                        if let Some(fleet) = m.fleet {
                            self.out.push_back(Frame::changed(Changed::Empty { body: Some(fleet) }));
                        }
                    }
                    // 落后丢了几件：那台的成品下一次变化或重问就补上；各台那几句只在变的那一推里带，丢了就等不到下一次 ⇒ 照此刻的补一帧。
                    Some(None) => self.out.push_back(Frame::changed(Changed::Empty {
                        body: Some(crate::control::machine_state::fleet()),
                    })),
                    None => self.src.machine = None,
                },
                moved = item_moved(&mut self.src.dirs) => match moved {
                    Some(Some(dir)) => self.out.push_back(Frame::changed(Changed::FilesDir { key: dir })),
                    // 落后丢了几件：可丢的通道，下一次动静或重问就补上。
                    Some(None) => {}
                    None => self.src.dirs = None,
                },
                moved = latest_moved(&mut self.src.list) => if moved {
                    self.out.push_back(Frame::changed(Changed::HistoryList {}));
                } else {
                    self.src.list = None;
                },
                moved = item_moved(&mut self.src.attach) => match moved {
                    Some(Some(shown)) => self.out.push_back(Frame::changed(Changed::Attach {
                        key: shown.draft.clone(),
                        body: Some(shown),
                    })),
                    // 落后丢了几件：可丢的通道，下一次变化或界面重问 `attach-draft-view` 就补上。
                    Some(None) => {}
                    None => self.src.attach = None,
                },
                moved = item_moved(&mut self.src.pushed) => match moved {
                    Some(Some(c)) => self.out.push_back(Frame::changed(c)),
                    // 落后丢了几件：可丢的通道，下一次变化或界面重问就补上。
                    Some(None) => {}
                    None => self.src.pushed = None,
                }
            }
        }
    }
}

/// 一条流连接接上了 ⇒ 在进程级 hub 的活卡上登记一条连接（两条载体各在「流开始」那一处调一次）。
/// `tz` ＝ 这条连接看的那一台的时区（帧里小成品的时刻字按它写）；`watch` ＝ attach 行带的名单（没带 ⇒ 全看，等 `stream-watch`）。
pub fn attach(tz: crate::common::time::Tz, watch: Option<&[String]>, folded: bool) -> TapRx {
    attach_with(Sources::process(), tz, watch, folded)
}

/// [`attach`] 的可喂那一半：订什么由调用方整份给（生产 ＝ [`Sources::process`]；判据各造一份）。
pub(crate) fn attach_with(
    src: Sources,
    tz: crate::common::time::Tz,
    watch: Option<&[String]>,
    folded: bool,
) -> TapRx {
    let (id, wake) = src.hub.live().join();
    let rx = TapRx {
        src,
        id,
        wake,
        tz,
        out: std::collections::VecDeque::new(),
        board: folded.then(face_core::live::Board::default),
    };
    if let Some(sids) = watch {
        // 写者还没开始取：名单外的卡还没欠下的那几张当场撤掉，一张都不发。
        rx.watch_handle().watch(sids);
    }
    rx
}

/// 带东西的那几条（机器状态 · 目录动静 · 附件草稿 · 插件推的）来了一件 ⇒ `Some(Some(那一件))`；落后丢了几件 ⇒ `Some(None)`；通道没了 ⇒ `None`；没订 ⇒ 永远不醒。
async fn item_moved<T: Clone>(
    r: &mut Option<tokio::sync::broadcast::Receiver<T>>,
) -> Option<Option<T>> {
    use tokio::sync::broadcast::error::RecvError;
    match r {
        Some(r) => match r.recv().await {
            Ok(x) => Some(Some(x)),
            Err(RecvError::Lagged(_)) => Some(None),
            Err(RecvError::Closed) => None,
        },
        None => std::future::pending().await,
    }
}

/// 只留最新的那几条（会话清单的节点）响了 ⇒ `true`（连着响几下只醒一次）；通道没了 ⇒ `false`；没订 ⇒ 永远不醒。
async fn latest_moved(r: &mut Option<tokio::sync::watch::Receiver<u64>>) -> bool {
    match r {
        Some(r) => r.changed().await.is_ok(),
        None => std::future::pending().await,
    }
}

/// 只打铃不带东西的那几条（这一端的机器表）变了 ⇒ `Some(())`（落后丢了几件也算变了）；通道没了 ⇒ `None`；没订 ⇒ 永远不醒。
async fn bell_moved(r: &mut Option<tokio::sync::broadcast::Receiver<()>>) -> Option<()> {
    use tokio::sync::broadcast::error::RecvError;
    match r {
        Some(r) => match r.recv().await {
            Ok(()) | Err(RecvError::Lagged(_)) => Some(()),
            Err(RecvError::Closed) => None,
        },
        None => std::future::pending().await,
    }
}

/// 一阵轮换节点 ⇒ 它们该推的那几帧，去重（[`crate::accounts::rotation::nodes::Node::changed`]；现算得出体的由 [`TapRx::changed`] 换上）：
/// 取到一件就把通道里此刻已到的几件一并取完，同一（主题 · key）只留头一帧；落后丢了几件 ⇒ 并进 `Node::lagged`；
/// 通道没了 ⇒ `None`（调用方把它摘掉；这一阵已取到的先交）；没订 ⇒ 永远不醒。
async fn node_moved(
    r: &mut Option<tokio::sync::broadcast::Receiver<crate::accounts::rotation::nodes::Node>>,
) -> Option<Vec<Changed>> {
    use crate::accounts::rotation::nodes::Node;
    use tokio::sync::broadcast::error::{RecvError, TryRecvError};
    let Some(r) = r else {
        return std::future::pending().await;
    };
    let mut out: Vec<Changed> = match r.recv().await {
        Ok(n) => n.changed(),
        Err(RecvError::Lagged(_)) => Node::lagged(),
        Err(RecvError::Closed) => return None,
    };
    loop {
        let more = match r.try_recv() {
            Ok(n) => n.changed(),
            Err(TryRecvError::Lagged(_)) => Node::lagged(),
            Err(TryRecvError::Empty | TryRecvError::Closed) => break,
        };
        for c in more {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "../../../tests/backend/stream/tap_tests.rs"]
mod tests;
