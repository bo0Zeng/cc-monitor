//! **一台的常驻流**在手机这一侧的宿主：循环本身是 `resident-client` 那一份（[`Feed`]，桌面同一条循环），
//! 这里只接两根线 —— 下面那条 SSH（[`PhoneLink`]：拨号核心在这台手机上开的链路，拨号请求由 Kotlin 交那一份）· 往 Kotlin 交的事（一个回调，走消息）。
//!
//! 往 Kotlin 交的事一律 `(编号, 种类, 一段文本)`：`state`（这台通不通 ＋ 那台的状态成品，JSON：[`Facts`]；SSH 那层跟着它换连接）·
//! `empty`（首屏那一句，跟着 `state` 交：手上每台合的，[`fleet_of`]）· `book`（这台的会话簿整份）· `live`（某会话某运行此刻整份的活卡）—— 两样都照端核心那一份折法折好（[`Folds`]），Kotlin 不折 ·
//! `frame`（流上别的一帧，按类型写一行；`line` 帧里解不开的那条记录换成认不出那一条）·
//! `watch_from`（JSON 数组）· `ssh`（SSH 够没够着那一台：`true` / `false`，与流通不通分开；SSH 那层跟它走）· `reply`（一问一答的结局，JSON，带 `call` 编号）·
//! `moved`（分块传走到哪，`transfer.rs`）。

use crate::record::OrUnread;
use cmd_wire::frame::Frame;
use cmd_wire::phone::{CallEnd, LinkLine};
use cmd_wire::sessions::record::watch::BranchHeld;
use deploy::machine::{fold, product, Entry, Fact};
use face_core::book::SessionBook;
use face_core::live::{Board, LiveCards};
use resident_client::client::CallError;
use resident_client::feed::{
    sink, Boxed, Config, Event, Feed, Problem, Progress, State, Transport,
};
use resident_client::watch::Desk;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncWriteExt, DuplexStream, Join};

/// 交给 Kotlin 的那一个口：`(这台的编号, 种类, 文本)`。
pub type OnEvent = Arc<dyn Fn(i64, &str, String) + Send + Sync>;

/// 握手每一行等多久（冷启要起常驻、读盘，给足）。
const HANDSHAKE: Duration = Duration::from_secs(20);

/// 一次性 exec 收全的上限（`--resident-ensure` 只回一行 JSON；上限只防对端吐无穷字节）。
const CAPTURE_MAX: u64 = 1 << 20;

/// 下面那条 SSH：拨号核心在这台手机上开的链路。`base` 是 Kotlin 那一侧连上时组好的拨号请求（主机 · 钥匙编号 · 跳板 · 记过的钥匙），
/// 每一趟在它上面填用法与命令，复用池里那条连接。
pub struct PhoneLink {
    base: serde_json::Value,
}

impl PhoneLink {
    pub fn new(base: serde_json::Value) -> Self {
        PhoneLink { base }
    }

    /// 在 `base` 上填这一趟的用法与命令，组成拨号请求；拼不成 ⇒ 契约错那一句（两端对不上，不冒充断线）。
    fn request(&self, uses: serde_json::Value) -> Result<ssh_dial::DialRequest, Problem> {
        let mut req = self.base.clone();
        if let (Some(r), Some(u)) = (req.as_object_mut(), uses.as_object()) {
            for (k, v) in u {
                r.insert(k.clone(), v.clone());
            }
            r.insert("stages".into(), false.into());
        }
        serde_json::from_value(req).map_err(|e| {
            let s = ssh_dial::malformed_said(&format!("dial request: {e}"));
            Problem::new(s.said, s.raw.unwrap_or_default())
        })
    }
}

impl Transport for PhoneLink {
    type Stream = Join<DuplexStream, DuplexStream>;

    /// 开一条长流：拨号核心报的进展原样交给 `progress`；开成之后那条通道的字节经一对内存管子对拷（随两头的读写端收工）。
    /// 开的那一段被丢下（循环到拨号期限放弃 · 宿主叫停）⇒ 这一拨随之收掉，不留一拨挂在 SYN 上占这个身份的拨号锁。
    fn stream(
        &self,
        command: String,
        progress: Progress,
    ) -> Boxed<'_, Result<Self::Stream, Problem>> {
        Box::pin(async move {
            let req = self.request(serde_json::json!({ "use": "stream", "command": command }))?;
            let stages = ssh_dial::StageSink::new(false);
            let opened = ssh_dial::uses::open(&req, &stages, |_| progress.step())
                .await
                .map_err(problem_of)?;
            let (up_w, up_r) = tokio::io::duplex(256 * 1024);
            let (mut down_w, down_r) = tokio::io::duplex(256 * 1024);
            tokio::spawn(async move {
                opened
                    .pump(up_r, &mut down_w, ssh_dial::uses::Control::none())
                    .await;
                let _ = down_w.shutdown().await;
            });
            Ok(tokio::io::join(down_r, up_w))
        })
    }

    fn capture(&self, command: String) -> Boxed<'_, Result<ssh_dial::Captured, Problem>> {
        Box::pin(async move {
            let req = self.request(serde_json::json!({
                "use": "capture",
                "command": command,
                "capture": { "max_bytes": CAPTURE_MAX },
            }))?;
            ssh_dial::uses::capture(&req).await.map_err(problem_of)
        })
    }

    /// 照 Kotlin 交的拨号请求问这台手机那个池里那几条连接的读数（`ssh_dial::pool::far_of`，同桌面一处判）；请求读不动 ⇒ 远（宁可压）。
    fn far(&self) -> bool {
        self.request(serde_json::json!({})).map_or(true, |req| {
            ssh_dial::pool::far_of(&ssh_dial::pool::ssh().links(), &req)
        })
    }
}

/// 拨号核心没开成的那一份 ⇒ 那一句（空 ⇒ 链路断了那一句）＋ 复制详情 ＋ 原因码与那台出示的 · 库里记下的指纹。
fn problem_of(f: ssh_dial::DialFail) -> Problem {
    Problem::written(
        if f.said.is_empty() {
            copy_core::copy_text("reason.link.lost", &[])
        } else {
            f.said
        },
        f.detail.unwrap_or_default(),
    )
    .because(f.reason, (f.fingerprint, f.expected_fingerprint))
}

// ═══ 表与口 ═════════════════════════════════════════════════════════════════════

fn feeds() -> &'static Mutex<HashMap<i64, Arc<Feed<PhoneLink>>>> {
    static F: OnceLock<Mutex<HashMap<i64, Arc<Feed<PhoneLink>>>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

/// 每台此刻 SSH 那层的拨号请求（Kotlin 交的那一份；装后端那一趟在同一条池连接上开它自己的几条用法）。
fn bases() -> &'static Mutex<HashMap<i64, serde_json::Value>> {
    static B: OnceLock<Mutex<HashMap<i64, serde_json::Value>>> = OnceLock::new();
    B.get_or_init(Default::default)
}

/// 每台最近一次 hello 说做不到的那几条命令（`hello.unavailable`；读法同通信层那一份 `Offer::facts_of`）。
fn unavailables() -> &'static Mutex<HashMap<i64, Vec<String>>> {
    static U: OnceLock<Mutex<HashMap<i64, Vec<String>>>> = OnceLock::new();
    U.get_or_init(Default::default)
}

/// 接上那一刻交 Kotlin 的 `features`：hello 说的每个插件此刻开没开（`FeatureState` 数组原样）；解不开 ⇒ `[]`（没把握 ⇒ 当都没开）。
pub fn features_of(hello: &str) -> String {
    let features = resident_client::attach::Hello::parse(hello)
        .and_then(|h| h.frame)
        .map(|h| h.features)
        .unwrap_or_default();
    serde_json::to_string(&features).unwrap_or_else(|_| "[]".into())
}

/// 此刻那一台的样子（文件页「能做什么」那一张要它）：断没断着 · 那台说做不到的那几条命令。这台不在 ⇒ 断着。
pub fn here(h: i64) -> pick_core::Here {
    pick_core::Here {
        offline: (!feed(h).is_some_and(|f| matches!(f.state(), State::Up { .. })))
            .then_some(pick_core::Cut::Machine),
        unavailable: unavailables()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&h)
            .cloned()
            .unwrap_or_default(),
    }
}

/// 这台此刻的拨号请求（SSH 那层没通 ⇒ `None`）。
pub(crate) fn base(h: i64) -> Option<serde_json::Value> {
    bases()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&h)
        .cloned()
}

pub(crate) fn feed(h: i64) -> Option<Arc<Feed<PhoneLink>>> {
    feeds()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&h)
        .cloned()
}

/// 帧以外的一件事 ⇒ `(种类, 文本)`（帧经 [`Folds::frame`]；状态那一件经 [`Facts::round`]，要这台手上的事实）。
/// Kotlin 用不着的（接上那一刻的 hello 与客户端：问答经 [`call`] 走 · 超长丢行的缺口）⇒ `None`。
pub fn event_of(e: &Event) -> Option<(&'static str, String)> {
    Some(match e {
        Event::Ssh(reached) => ("ssh", reached.to_string()),
        Event::Frame(_) | Event::State(_) | Event::Attached { .. } | Event::Gap => return None,
    })
}

/// 一台手上的两样整份：会话簿 · 活卡板 —— 折法是共享核心那一份（`face_core::book` · `face_core::live`，桌面壳同一份），
/// Kotlin 只读折好的整份，不折。
#[derive(Default)]
pub struct Folds {
    book: SessionBook,
    board: Board,
    /// 每条会话手上那份主线外清单读到哪儿：流上接得上的帧或冷读交回的（报名单时交回，[`branch_held`]）。
    held: Held,
    /// 折到过接不上的那一帧、还没叫名单台重报（[`Folds::take_torn`]）。
    torn: bool,
}

/// 一台每条会话手上那份主线外清单读到哪儿（会话 id ⇒ 那一格），折帧时写、报名单时读。
type Held = Arc<Mutex<HashMap<String, BranchHeld>>>;

impl Folds {
    /// 记读到哪儿的那一份（同一台的名单台读它）。
    fn held(&self) -> Held {
        Arc::clone(&self.held)
    }

    /// 流上一帧 `session_branch`：接得上（从 0 起 · 同一份记录、起点不越过手上已有的条数）⇒ 那条会话手上那份读到 `at + off` 条，
    /// 摘要是帧里那一格；接不上（中间缺过一截 · 换了一份记录却不从 0 起）⇒ 手上那份作废，记成 `at: 0`（还要清单），
    /// 记下要重报（宿主照 [`Folds::take_torn`] 叫名单台，名单不变时那台才会整份发）。
    fn note_branch(&mut self, b: &cmd_wire::frame::SessionBranch) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        let joins = b.at == 0
            || held
                .get(&b.sid)
                .is_some_and(|h| h.path.as_deref() == Some(b.path.as_str()) && b.at <= h.at);
        if !joins {
            held.insert(
                b.sid.clone(),
                BranchHeld {
                    sid: b.sid.clone(),
                    ..Default::default()
                },
            );
            self.torn = true;
            return;
        }
        held.insert(
            b.sid.clone(),
            BranchHeld {
                sid: b.sid.clone(),
                path: Some(b.path.clone()),
                at: b.at + b.off.len() as u64,
                sum: Some(b.sum.clone()),
            },
        );
    }

    /// 折到过接不上的那一帧、该叫名单台重报了 ⇒ `true`（叫一次就清）。
    fn take_torn(&mut self) -> bool {
        std::mem::take(&mut self.torn)
    }

    /// 流上一帧 ⇒ 交 Kotlin 的那几件：会话帧折进簿、交整份（`book`，[`SessionBook`]）；活卡折进板、交变了的那一处整份
    /// （`live`，[`LiveCards`]；没变 ⇒ 不交。进程内一行、不过 IPC ⇒ 板交尾巴时这里也交整份，Kotlin 不折；
    /// 正文前面没变的块由界面按块作键跳过重画）；别的帧照 [`event_of`] 那样按类型写一行（`frame`）· 解不开 ⇒ `unread`。
    pub fn frame(&mut self, line: &str) -> Vec<(&'static str, String)> {
        self.frame_at(line, wall_ms())
    }

    /// [`Folds::frame`] 的本体，收到那一刻 `now` 由调用方给（判据造钟）：解开就换成本机起点（`Frame::received_at`，同本机后端收别台的那一口），
    /// 折进簿的 · 交 Kotlin 的都是换过的，Kotlin 只算「此刻 − from」。
    fn frame_at(&mut self, line: &str, now: u64) -> Vec<(&'static str, String)> {
        let Ok(f) = cmd_wire::frame::decode::<OrUnread>(line) else {
            return vec![("unread", line.to_string())];
        };
        let f = f.received_at(now);
        if let Frame::SessionBranch(b) = &f {
            self.note_branch(b);
        }
        if let Frame::LiveCard(c) = &f {
            return self
                .board
                .apply(c)
                .map(|ch| {
                    let (sid, run) = ch.at();
                    (
                        "live",
                        live_line(&self.board.cards_of(&sid, run.as_deref())),
                    )
                })
                .into_iter()
                .collect();
        }
        if self.book.fold(&f) {
            return vec![("book", book_line(&self.book))];
        }
        match serde_json::to_string(&f) {
            Ok(typed) => vec![("frame", typed)],
            Err(_) => vec![("unread", line.to_string())],
        }
    }

    /// 那台在这一条流上说过活会话清单报完了（簿里那一格）。
    pub fn listed(&self) -> bool {
        self.book.listed
    }

    /// 换了一条流（正在连）：板随旧连接作废 ⇒ 每一处有卡的交一份空的；簿照桌面那一路落成那台此刻看不见（[`SessionBook::unseen_now`]，
    /// `offline` 是那台的离线那一句），交那一份（新连接那台整份重报、报完摘掉）。
    pub fn reset(&mut self, offline: cmd_wire::cells::Words) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = self
            .board
            .clear()
            .into_iter()
            .map(|(sid, run)| {
                (
                    "live",
                    live_line(&self.board.cards_of(&sid, run.as_deref())),
                )
            })
            .collect();
        self.book.unseen_now(offline);
        out.push(("book", book_line(&self.book)));
        out
    }
}

/// 墙钟此刻（毫秒）：收下那台的东西换成本机起点用它（Kotlin 填字的「此刻」取同一只钟，`System.currentTimeMillis`）。
fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// 簿的整份写成一行（类型住端核心，Kotlin 照生成的类读）。
fn book_line(b: &SessionBook) -> String {
    serde_json::to_string(b).unwrap_or_default()
}

/// 那一处的卡写成一行。
fn live_line(c: &LiveCards) -> String {
    serde_json::to_string(c).unwrap_or_default()
}

/// 一台手上的事实：成品收的那一份（[`Entry`]）＋ 那条流最新那一轮（部署每走一步重交 `state` 那一行时，通没通照它说）。
#[derive(Default)]
pub struct Facts {
    /// 这台的编号（[`open`] 发的那个）：成品里的连接按这台交的拨号请求（[`ssh`]）在本进程池里找。
    id: i64,
    /// 这台叫什么（首屏那一句里点名用，[`fleet_of`]）。
    name: String,
    entry: Entry,
    last: Option<State>,
}

impl Facts {
    /// 叫 `name` 的那台、还什么都没收的一份。
    pub fn named(name: &str) -> Self {
        Facts {
            name: name.to_string(),
            ..Facts::default()
        }
    }

    /// 那台在这一条连接上说活会话清单报完了（又在连 · 断了 ⇒ 由 [`fold`] 作废）。
    pub fn listed(&mut self) {
        fold(&mut self.entry, Fact::Listed);
    }

    /// 那条流交来一轮 ⇒ `state` 那一行。
    pub fn round(&mut self, s: State, machine: &str) -> String {
        self.fold_round(&s);
        self.last = Some(s);
        self.line(machine)
    }

    /// 部署走到一步 ⇒ `state` 那一行（成品照那一步说：正在装 / 更新那一句与进度都在成品里）。
    pub fn step(&mut self, s: deploy::Step, machine: &str) -> String {
        fold(&mut self.entry, Fact::Step(s));
        self.line(machine)
    }

    /// 部署收了（成没成都算）⇒ 成品回到那条流最新那一轮；换了常驻的，接下来那几轮照常交。
    /// `failed` ⇒ 那一趟没做成那一句与复制详情记进成品（同桌面 `Fact::UpdateFailed`：机器条那一句只由成品说）。
    pub fn settle(&mut self, machine: &str, failed: Option<&cmd_wire::failed::Failed>) -> String {
        let last = self.last.clone().unwrap_or(State::Connecting);
        self.fold_round(&last);
        if let Some(f) = failed {
            fold(
                &mut self.entry,
                Fact::UpdateFailed {
                    said: f.said.clone(),
                    detail: f.detail.clone(),
                },
            );
        }
        self.line(machine)
    }

    fn fold_round(&mut self, s: &State) {
        fold(
            &mut self.entry,
            Fact::Round {
                round: s.round(),
                version: None,
            },
        );
    }

    /// `state` 那一行：`state` 通没通（`connecting` · `up` 带第几条流 `epoch` · `down`）＋ `machine` 那台的状态成品
    /// （由 `deploy::machine` 定，同桌面那一份；这一端不自己装后端 ⇒ 没有后端那一轮给［安装］）。
    /// 成品里怎么连过去的与每条连接那一句是这台手机自己那个池此刻到那台的（读数是出这一行那一刻的）。
    fn line(&self, machine: &str) -> String {
        self.line_in(machine, &ssh_dial::pool::ssh().links())
    }

    /// [`Facts::line`] 的本体（池快照由调用方给）：照这台交的拨号请求写（`ssh_dial::pool::way_of`，后端归到机器表那一处同一份）；
    /// 没交过 · 读不动 ⇒ 不带。
    fn line_in(&self, machine: &str, snap: &[(String, Vec<ssh_dial::pool::LinkFacts>)]) -> String {
        let mut machine = product(&self.entry, machine, true, false);
        let base = bases()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&self.id)
            .cloned();
        if let Some(req) = base.and_then(|b| PhoneLink::new(b).request(serde_json::json!({})).ok())
        {
            ssh_dial::pool::way_of(snap, &req).put(&mut machine);
            // 这一条连接用的是不是密码：那一跳的钥匙编号在钥匙表里是密码（判在 `deploy::machine::mark_signed_in`）。
            let password = req.key_path.as_deref().is_some_and(crate::is_password);
            deploy::machine::mark_signed_in(&mut machine, password);
        }
        let line = match &self.last {
            None | Some(State::Connecting) => LinkLine::Connecting { machine },
            Some(State::Up { epoch, .. }) => LinkLine::Up {
                epoch: *epoch,
                machine,
            },
            Some(State::Down { .. }) => LinkLine::Down { machine },
        };
        serde_json::to_string(&line).unwrap_or_default()
    }
}

/// 每台手上的事实（那条流的每一轮 · 部署的每一步都收进同一份）。
fn facts() -> &'static Mutex<HashMap<i64, Arc<Mutex<Facts>>>> {
    static F: OnceLock<Mutex<HashMap<i64, Arc<Mutex<Facts>>>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

/// 在编号 `h` 那台手上的事实里收一件 ⇒ 交 Kotlin 的那两行：`state`（那台的）· `empty`（首屏那一句，[`fleet_line`]）；那台不在 ⇒ 空。
pub(crate) fn note(h: i64, f: impl FnOnce(&mut Facts) -> String) -> Vec<(&'static str, String)> {
    let Some(got) = facts()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&h)
        .cloned()
    else {
        return Vec::new();
    };
    let line = f(&mut got.lock().unwrap_or_else(|e| e.into_inner()));
    vec![("state", line), ("empty", fleet_line())]
}

/// 各台合一次写好的那几句（[`cmd_wire::machine::FleetLines`]；手机只摆首屏那一句）：这台手机看着的每台，照打开的先后，同桌面那一份合（`deploy::machine::fleet`）。
/// 手机不自己装后端、没有停用那一说 ⇒ 每台照「连着这台」读成品。
pub fn fleet_of(all: &[&Facts]) -> cmd_wire::machine::FleetLines {
    let rows: Vec<(cmd_wire::machine::MachineState, bool)> = all
        .iter()
        .map(|f| (product(&f.entry, &f.name, true, false), f.entry.listed()))
        .collect();
    let rows: Vec<(&cmd_wire::machine::MachineState, bool)> =
        rows.iter().map(|(m, l)| (m, *l)).collect();
    deploy::machine::fleet(&rows)
}

/// [`fleet_of`] 照此刻手上的每台写成一行（交 Kotlin 的 `empty`）。
fn fleet_line() -> String {
    let mut all: Vec<(i64, Arc<Mutex<Facts>>)> = facts()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(h, f)| (*h, Arc::clone(f)))
        .collect();
    all.sort_by_key(|(h, _)| *h);
    let held: Vec<std::sync::MutexGuard<'_, Facts>> = all
        .iter()
        .map(|(_, f)| f.lock().unwrap_or_else(|e| e.into_inner()))
        .collect();
    let refs: Vec<&Facts> = held.iter().map(|g| &**g).collect();
    serde_json::to_string(&fleet_of(&refs)).unwrap_or_default()
}

/// 看一台（在当前运行时上起它的循环）。`mine` = 手上这一版的身份（版本门的对照物）；`tz` = 看的这一台（这台手机）的时区名。回编号。
pub fn open(machine: String, mine: Option<String>, tz: String, on_event: OnEvent) -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = machine.clone();
    let cfg = Config {
        machine,
        mine,
        tz,
        handshake: HANDSHAKE,
    };
    // 名单从空开始：一条会话都还没人看 ⇒ 那台一条都不发（屏上开了哪条再经 [`watch`] 报）。
    let rows_to = Arc::clone(&on_event);
    let folds = Folds::default();
    let held = folds.held();
    let held_too = folds.held();
    let desk = Desk::new(
        move |sids| branch_held(&held, sids),
        move |rows| {
            rows_to(
                id,
                "watch_from",
                serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into()),
            );
        },
    );
    let mine = Arc::new(Mutex::new(Facts {
        id,
        ..Facts::named(&name)
    }));
    let folds = Mutex::new(folds);
    let torn_desk = Arc::clone(&desk);
    facts()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, Arc::clone(&mine));
    let feed = Feed::start(
        cfg,
        None,
        Arc::clone(&desk),
        sink(move |e: Event| {
            // 一组的进度按票在核心里接（`batch.rs`），不进 Kotlin 的帧流。
            if matches!(&e, Event::Frame(line) if crate::batch::took(line)) {
                return;
            }
            if let Event::Attached { hello, .. } = &e {
                // 这台说做不到的那几条（hello 按帧类型解，同通信层收 `Offer` 那一处）；解不开 ⇒ 空（没把握）。
                let ops = resident_client::attach::Hello::parse(hello)
                    .and_then(|h| h.frame)
                    .map(|h| comms_inward::chan::wire::Offer::of(&h).unavailable_ops())
                    .unwrap_or_default();
                unavailables()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id, ops);
                on_event(id, "features", features_of(hello));
            }
            let got = match &e {
                Event::State(s) => {
                    let mut out = match s {
                        State::Connecting => folds
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .reset(cmd_wire::cells::Words(copy_core::offline(&name))),
                        _ => Vec::new(),
                    };
                    out.extend(note(id, |f| f.round(s.clone(), &name)));
                    out
                }
                Event::Frame(line) => {
                    let (mut out, listed, torn) = {
                        let mut folds = folds.lock().unwrap_or_else(|e| e.into_inner());
                        (folds.frame(line), folds.listed(), folds.take_torn())
                    };
                    // 主线外清单那一帧接不上手上的 ⇒ 当场重报名单（那一格已记成 0，名单没变那台也照它整份发）。
                    if torn {
                        torn_desk.held_moved();
                    }
                    // 簿里「清单报完了」刚翻真 ⇒ 记进那台的事实，首屏那一句跟着换。
                    if listed
                        && !mine
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .entry
                            .listed()
                    {
                        out.extend(note(id, |f| {
                            f.listed();
                            f.line(&name)
                        }));
                    }
                    out
                }
                _ => event_of(&e).into_iter().collect(),
            };
            for (kind, body) in got {
                on_event(id, kind, body);
            }
        }),
    );
    feeds()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, feed);
    watching()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, (desk, Watched::default(), held_too));
    id
}

/// SSH 那层此刻的连接：交拨号请求（JSON）⇒ 在它上面接；`None` ⇒ 没通。请求读不动 ⇒ `false`。
pub fn ssh(h: i64, base: Option<&str>) -> bool {
    let Some(f) = feed(h) else { return false };
    match base {
        None => {
            bases().lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
            f.set_transport(None);
            true
        }
        Some(b) => match serde_json::from_str::<serde_json::Value>(b) {
            Ok(v) if v.is_object() => {
                bases()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(h, v.clone());
                f.set_transport(Some(Arc::new(PhoneLink::new(v))));
                true
            }
            _ => false,
        },
    }
}

/// 下一个问答编号（一问一答与分块传同一族：结局都经 `reply` 回、Kotlin 按它认）。
pub(crate) fn next_call() -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// 一问一答的入参（JSON）；读不动 ⇒ 交 Kotlin 的那一行（契约错：照读不动交，不发）。
fn args_of(id: i64, cmd: &str, args: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(args).map_err(|e| {
        serde_json::to_string(&CallEnd::Unreadable {
            call: id,
            detail: format!("{cmd} args: {e}"),
        })
        .unwrap_or_default()
    })
}

/// 一问一答：回问答编号；结局经 `reply` 那一种交回（`{call, …}`，同 [`reply_json`] 那一形）。这台不在 ⇒ 0；入参读不动 ⇒ 不发，当场交读不动那一行。
pub fn call(h: i64, cmd: String, args: &str, within_ms: u64, on_event: OnEvent) -> i64 {
    let Some(f) = feed(h) else { return 0 };
    let id = next_call();
    let args = match args_of(id, &cmd, args) {
        Ok(a) => a,
        Err(line) => {
            on_event(h, "reply", line);
            return id;
        }
    };
    tokio::spawn(async move {
        let end = ask_on(&f, id, &cmd, args, Duration::from_millis(within_ms.max(1))).await;
        on_event(h, "reply", serde_json::to_string(&end).unwrap_or_default());
    });
    id
}

/// 在这一条流上问一句（[`call`] · [`ask_one`] 同这一下）：等它接上至多 `within`（等的那一段也算），再问；没接上 ⇒ 断着。
async fn ask_on(
    f: &Feed<PhoneLink>,
    id: i64,
    cmd: &str,
    args: serde_json::Value,
    within: Duration,
) -> CallEnd {
    let deadline = tokio::time::Instant::now() + within;
    let got = match f.client_by(deadline).await {
        Some(c) => c.call_until(cmd, args, deadline).await,
        // 等到期限还没接上：这一问没交出去 ⇒ 断着（不是不知道）。
        None => return CallEnd::Down { call: id },
    };
    end_of(id, f.machine(), cmd, got)
}

// ═══ 逐台问 ＋ 合 ═══════════════════════════════════════════════════════════════

/// 逐台问的一台：哪一条流（[`open`] 回的编号）· 哪台（出口那一侧的机器 id，合好的每一项照它认）· 给人看的称呼（句子里叫出那台）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub handle: i64,
    pub origin: cmd_wire::Machine,
    pub label: String,
}

impl Host {
    /// 称呼照那条流开的时候给的名字（[`open`] 的 `machine`）；不在 ⇒ 机器 id。
    pub fn of(handle: i64, origin: cmd_wire::Machine) -> Self {
        let label = feed(handle).map_or_else(|| origin.to_string(), |f| f.machine().to_string());
        Host {
            handle,
            origin,
            label,
        }
    }
}

/// 问一圈的结局，已逐台判过：各台的称呼 · 答了的那几台（哪台 · 那一份）· 没答上的那几格（句里已叫出那台）。
struct Round<T, D> {
    labels: Vec<(cmd_wire::Machine, String)>,
    answered: Vec<(cmd_wire::Machine, T)>,
    down: Vec<D>,
}

/// **各台同问一句、逐台判**（同时问，台序照给的）：每台那一问的结局原样（[`CallEnd`]，没答上的也在）交 `judge`（`face_core` 那一份），
/// 分成答了的与没答上的。`one` ＝ 问一台那一下（生产上是 [`ask_one`]；判据塞假的）。
async fn ask_round<F, Fut, T, D>(
    hosts: Vec<Host>,
    cmd: &'static str,
    args: serde_json::Value,
    one: F,
    judge: impl Fn(cmd_wire::Machine, &str, CallEnd) -> Result<T, D>,
) -> Round<T, D>
where
    F: Fn(i64, &'static str, serde_json::Value) -> Fut,
    Fut: std::future::Future<Output = CallEnd> + Send + 'static,
{
    let asks: Vec<_> = hosts
        .into_iter()
        .map(|h| {
            let t = tokio::spawn(one(h.handle, cmd, args.clone()));
            (h, t)
        })
        .collect();
    let mut round = Round {
        labels: Vec::with_capacity(asks.len()),
        answered: Vec::new(),
        down: Vec::new(),
    };
    for (h, t) in asks {
        // 那一问的任务自己崩了 ⇒ 当没问到（这一端没拿到那台的话）。
        let end = t.await.unwrap_or(CallEnd::Down { call: 0 });
        round.labels.push((h.origin.clone(), h.label.clone()));
        match judge(h.origin.clone(), &h.label, end) {
            Ok(x) => round.answered.push((h.origin, x)),
            Err(d) => round.down.push(d),
        }
    }
    round
}

/// **问一台一句**（[`ask_round`] 生产上那一下）：这台不在 · 那条流此刻没连上 ⇒ 当场断着、不发问不等（一圈不为它等期限；
/// 接上时出口照「换了一条流」再问一圈）；连着 ⇒ 同 [`call`]，发出去还没回的才等到期限。
pub async fn ask_one(
    h: i64,
    cmd: &'static str,
    args: serde_json::Value,
    within: Duration,
) -> CallEnd {
    match feed(h) {
        Some(f) if matches!(f.state(), State::Up { .. }) => {
            ask_on(&f, next_call(), cmd, args, within).await
        }
        _ => CallEnd::Down { call: 0 },
    }
}

/// **几台的需手动问一圈、合成一份**（`face_core::needs::merge_needs`，本机后端 `sessions-needs-merge` 同一份合法）：
/// 每台 `sessions-needs` 那一问的结局只经 `face_core::needs::needs_reply` 判（答了 · 没答上那一句，照称呼叫出那台），没答上的进 `down`。
/// 问一次就是整圈：什么时候再问 · 退避 · 留上一份归出口（ARCHITECTURE §3.9）。
pub async fn needs_all<F, Fut>(
    hosts: Vec<Host>,
    one: F,
) -> cmd_wire::sessions::asks::needs::NeedsMerged
where
    F: Fn(i64, &'static str, serde_json::Value) -> Fut,
    Fut: std::future::Future<Output = CallEnd> + Send + 'static,
{
    let r = ask_round(
        hosts,
        "sessions-needs",
        serde_json::json!({}),
        one,
        // 那台那一份收下这一刻换成本机起点（`received_needs`）：合好的不带那台的 `sentAt`，Kotlin 只算「此刻 − from」。
        |origin, label, end| {
            face_core::needs::needs_reply(origin, label, end).map(|mut list| {
                cmd_wire::frame::received_needs(&mut list, wall_ms());
                list
            })
        },
    )
    .await;
    // 一圈都问完才合 ⇒ 合的那一刻没有还在读的台。
    face_core::needs::merge_needs(r.answered, r.down, false, |m| label_of(&r.labels, m))
}

/// **几台搜内容问一圈、合成一份**（`face_core::search::merge`，本机后端扇出完调的同一份）：每台的结局只经 `search_reply` 判；
/// 合好的每行删除确认那一句照那台的称呼重写（`face_core::history_asks::delete_ask_named`：手机这一端没有自己的记录，每行都点名）。
pub async fn search_all<F, Fut>(
    q: &str,
    hosts: Vec<Host>,
    one: F,
) -> cmd_wire::sessions::history::search::Merged
where
    F: Fn(i64, &'static str, serde_json::Value) -> Fut,
    Fut: std::future::Future<Output = CallEnd> + Send + 'static,
{
    let r = ask_round(
        hosts,
        "history-search",
        serde_json::json!({ "query": q }),
        one,
        face_core::search::search_reply,
    )
    .await;
    let mut merged = face_core::search::merge(q, r.answered, r.down);
    for row in &mut merged.sessions {
        let named = label_of(&r.labels, &row.origin);
        row.delete_ask =
            face_core::history_asks::delete_ask_named(Some(&named), row.row.row.can.delete);
    }
    merged
}

/// 那台给人看的称呼（交来的 `label`）；没交 ⇒ 机器 id。
fn label_of(labels: &[(cmd_wire::Machine, String)], m: &cmd_wire::Machine) -> String {
    labels
        .iter()
        .find(|(o, _)| o == m)
        .map_or_else(|| m.to_string(), |(_, l)| l.clone())
}

/// 多一处 / 少一处在看这条会话。名单变了 ⇒ 交那台的名单台（整份）。
pub fn watch(h: i64, sid: &str, holding: bool) {
    let mut t = watching().lock().unwrap_or_else(|e| e.into_inner());
    let Some((desk, w, held)) = t.get_mut(&h) else {
        return;
    };
    if look(w, held, sid, holding) {
        desk.set(w.sids(), Default::default());
    }
}

/// 多一处 / 少一处在看（[`Watched`]）；回名单变没变。离开名单（最后一处放手）那一下丢掉它那一格读到哪儿（[`branch_held`] 只记名单里的）：
/// 名单外那台不发它的帧，手上那份可能落下了；再进名单先交 `at: 0`，聊天屏冷读交回（[`branch_read`]）之后交那一份。
fn look(
    w: &mut Watched,
    held: &Mutex<HashMap<String, BranchHeld>>,
    sid: &str,
    holding: bool,
) -> bool {
    if holding {
        return w.hold(sid);
    }
    let left = w.release(sid);
    if left {
        held.lock().unwrap_or_else(|e| e.into_inner()).remove(sid);
    }
    left
}

/// 每台的名单台与「几处在看」的计数（[`open`] 起、[`close`] 摘）。
fn watching() -> &'static Mutex<HashMap<i64, (Arc<Desk>, Watched, Held)>> {
    static W: OnceLock<Mutex<HashMap<i64, (Arc<Desk>, Watched, Held)>>> = OnceLock::new();
    W.get_or_init(Default::default)
}

/// 此刻有人在看的那几条（每条记有几处在看：一处放手不影响别处）。名单 = 计数大于零的那几条。
#[derive(Debug, Default, Clone)]
pub struct Watched {
    held: BTreeMap<String, u32>,
}

impl Watched {
    /// 多一处在看。回名单变没变。
    pub fn hold(&mut self, sid: &str) -> bool {
        let n = self.held.entry(sid.to_string()).or_insert(0);
        *n += 1;
        *n == 1
    }

    /// 少一处在看。回名单变没变（本来就没在看 ⇒ 不变）。
    pub fn release(&mut self, sid: &str) -> bool {
        match self.held.get_mut(sid) {
            Some(n) if *n > 1 => {
                *n -= 1;
                false
            }
            Some(_) => {
                self.held.remove(sid);
                true
            }
            None => false,
        }
    }

    pub fn sids(&self) -> BTreeSet<String> {
        self.held.keys().cloned().collect()
    }
}

/// ［重试］（`retry`：断开这一条、马上整份重来）· 回前台 / 网络变了（断着才马上再接）。
pub fn kick(h: i64, retry: bool) {
    if let Some(f) = feed(h) {
        if retry {
            f.reconnect();
        } else {
            f.wake();
        }
    }
}

pub fn close(h: i64) {
    bases().lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
    facts().lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
    watching()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&h);
    unavailables()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&h);
    if let Some(f) = feeds().lock().unwrap_or_else(|e| e.into_inner()).remove(&h) {
        f.close();
    }
}

/// 一问一答的结局 ⇒ 交 Kotlin 的那一行（[`CallEnd`]）。
/// 成了的回包原样交（Kotlin 由 `cmd-wire` 那一份生成的类解那一次），只有记录那一格先一条一条判认不认得（[`crate::record::mend_records`]）。
/// 事前就拒的那几种（不认 · 形状不同 · 这台做不到 · 在等的太多）经通信层那一份说成一句（`route_call_error`）、码照 `CallError::code`，照失败交。
pub fn reply_json(
    id: i64,
    machine: &str,
    cmd: &str,
    got: Result<Option<serde_json::Value>, CallError>,
) -> String {
    serde_json::to_string(&end_of(id, machine, cmd, got)).unwrap_or_default()
}

/// 一问一答的结局 ⇒ [`CallEnd`]（[`reply_json`] 那一行 · [`call`] 交 Kotlin 的 · [`ask_one`] 交合的那一步，同一份）。
fn end_of(
    id: i64,
    machine: &str,
    cmd: &str,
    got: Result<Option<serde_json::Value>, CallError>,
) -> CallEnd {
    use comms_inward::backend_route::route_call_error;
    let call = id;
    match got {
        Ok(data) => {
            let mut data = data.unwrap_or(serde_json::Value::Null);
            crate::record::mend_records(cmd, &mut data);
            // 那台答出那一刻盖了 `sentAt` 的 `history-turns`：收下这一刻换成本机起点（别的形状原样）。
            cmd_wire::frame::received_turns(&mut data, wall_ms());
            CallEnd::Ok { call, data }
        }
        Err(CallError::Remote(f)) => CallEnd::Failed {
            call,
            code: f.code,
            said: f.said,
            detail: f.detail,
            data: f.data,
        },
        Err(e @ CallError::Timeout { .. }) => {
            let (said, detail) = cut(machine, &e);
            CallEnd::Timeout { call, said, detail }
        }
        Err(e @ CallError::Cancelled) => {
            let (said, detail) = cut(machine, &e);
            CallEnd::Cancelled { call, said, detail }
        }
        // 问的路上断了（写出去之后 · 等回话时）：不知道那台做没做 ⇒ 照通道那一份说「结果未知」。
        Err(e @ CallError::Disconnected) => {
            let (said, detail) = cut(machine, &e);
            CallEnd::Unsure { call, said, detail }
        }
        Err(e) => {
            let said = route_call_error(&e, machine, |_code, said| said.to_string());
            CallEnd::Failed {
                call,
                code: e.code().to_string(),
                said,
                detail: e.to_string(),
                data: None,
            }
        }
    }
}

/// 一问没答成（期限到 · 撤了）的那一句与复制详情：那一句照通道那一份说（`layer_call_error` 分层 ⇒ `chan::said::said`，
/// 桌面那一问没答成也是这一句），详情是 `CallError` 那一句。`machine` 是给人看的那台的称呼。
pub(crate) fn cut(machine: &str, e: &CallError) -> (String, String) {
    let layered = comms_inward::backend_route::layer_call_error(e, 0);
    let said = comms_inward::chan::said::said(
        &layered.error,
        &comms_inward::origin::Origin::named(machine),
    );
    (said, e.to_string())
}

/// 报名单时每条在看的会话手上那份主线外清单读到哪儿：流上收过 `session_branch` 的交最近那一帧读到的、冷读完交回过的交那一份（`path` · 条数 · `sum`），
/// 那台照 `sum` 对上了只发那之后变的；两样都没有的交 `{sid, at: 0}`（手上什么都没有，那台从头整份发；同桌面 `session_book.rs`）。Kotlin 那一侧照帧里的 `at` 接（`BranchList.put`）。
/// 离开名单那一下就丢了那一格（[`look`]），再进名单先交 `at: 0`，冷读交回之后交那一份。
fn branch_held(
    held: &Mutex<HashMap<String, BranchHeld>>,
    sids: &BTreeSet<String>,
) -> Vec<BranchHeld> {
    let held = held.lock().unwrap_or_else(|e| e.into_inner());
    sids.iter()
        .map(|sid| {
            held.get(sid).cloned().unwrap_or_else(|| BranchHeld {
                sid: sid.clone(),
                ..Default::default()
            })
        })
        .collect()
}

/// 冷读完一份主线外清单交回的读到哪儿：照样记下（之后流上接得上的帧从它往后接）。
fn note_read(held: &Mutex<HashMap<String, BranchHeld>>, read: BranchHeld) {
    held.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(read.sid.clone(), read);
}

/// `Core.residentBranchRead`：这台上 [`BranchHeld::sid`] 那条会话冷读完了，读到哪儿记下（[`note_read`]），叫名单台重报一次。
pub fn branch_read(h: i64, read: BranchHeld) {
    let t = watching().lock().unwrap_or_else(|e| e.into_inner());
    let Some((desk, _, held)) = t.get(&h) else {
        return;
    };
    note_read(held, read);
    desk.held_moved();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 第 i 台（编号 i）：称呼照给的、机器 id `phone-<字母>`。
    fn hosts(labels: &[&str]) -> Vec<Host> {
        labels
            .iter()
            .enumerate()
            .map(|(i, l)| Host {
                handle: i as i64,
                origin: cmd_wire::Machine::named(format!("phone-{}", (b'a' + i as u8) as char)),
                label: l.to_string(),
            })
            .collect()
    }

    /// 假的「问一台」：编号 i 那台答 `ends[i]`（照线上那一形写），并记下问了哪台 · 哪条命令 · 什么入参。
    #[allow(clippy::type_complexity)]
    fn fake(
        ends: Vec<serde_json::Value>,
    ) -> (
        impl Fn(i64, &'static str, serde_json::Value) -> std::future::Ready<CallEnd>,
        Arc<Mutex<Vec<(i64, String, serde_json::Value)>>>,
    ) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let one = move |h: i64, cmd: &'static str, args: serde_json::Value| {
            log.lock().unwrap().push((h, cmd.to_string(), args));
            std::future::ready(serde_json::from_value(ends[h as usize].clone()).unwrap())
        };
        (one, asked)
    }

    fn plan(slice: &str, rank: u64) -> serde_json::Value {
        serde_json::json!({"kind": "plan", "rank": rank, "workspace": "/w", "slice": slice})
    }

    /// ★ 两台一答一断 ⇒ `needs_all` 回合好的一份：答了那台的项 · 它收了场的那几条（带上是哪台）；断的那台进 `down`、照称呼叫出、不计；
    /// 每台各问一次 `sessions-needs`。
    #[tokio::test]
    async fn needs_all_merges_the_answer_and_puts_the_dead_one_in_down() {
        use serde_json::json;
        let a = json!({"items": [plan("a1", 5)],
            "ended": [{"sid": "s1", "end": {"id": "ask-1", "said": "已有人答过", "stays": false}}]});
        let (one, asked) = fake(vec![
            json!({"end": "ok", "call": 1, "data": a}),
            json!({"end": "down", "call": 2}),
        ]);
        let got = needs_all(hosts(&["甲", "乙"]), one).await;
        let order: Vec<(String, u64)> = got
            .manual
            .items
            .iter()
            .map(|x| (x.origin.to_string(), face_core::needs::rank_of(&x.item)))
            .collect();
        assert_eq!(order, [("phone-a".to_string(), 5)], "{got:?}");
        assert_eq!(got.manual.total, 1, "断的那台不计");
        assert_eq!(got.down.len(), 1, "{got:?}");
        assert_eq!(got.down[0].origin.to_string(), "phone-b");
        assert_eq!(
            got.down[0].said,
            copy_core::offline("乙"),
            "离线那一句叫出那台"
        );
        assert!(
            !got.asks.sure && !got.manual.sure,
            "有台断着 ⇒ 两列都说不准"
        );
        assert_eq!(got.ended.len(), 1, "{got:?}");
        assert_eq!(
            (got.ended[0].origin.to_string(), got.ended[0].sid.as_str()),
            ("phone-a".to_string(), "s1")
        );
        let asked = asked.lock().unwrap().clone();
        assert_eq!(
            asked,
            [
                (0, "sessions-needs".to_string(), json!({})),
                (1, "sessions-needs".to_string(), json!({}))
            ],
            "每台各问一次"
        );
    }

    /// ★ 一圈里有一台的流此刻没连上（开着、还没接上）⇒ 那台当场进 `down`、不发问不等期限：整圈不等它 15 s。
    #[tokio::test(start_paused = true)]
    async fn a_machine_known_down_does_not_hold_up_the_round() {
        let h = open(
            "断着那台".into(),
            None,
            "Asia/Shanghai".into(),
            Arc::new(|_, _, _| {}),
        );
        assert!(!matches!(feed(h).unwrap().state(), State::Up { .. }));
        let t0 = tokio::time::Instant::now();
        let got = needs_all(
            vec![Host::of(h, cmd_wire::Machine::named("m"))],
            |h, cmd, args| ask_one(h, cmd, args, Duration::from_secs(15)),
        )
        .await;
        let took = t0.elapsed();
        close(h);
        assert_eq!(got.down.len(), 1, "{got:?}");
        assert_eq!(got.down[0].said, copy_core::offline("断着那台"));
        assert!(took < Duration::from_secs(1), "等了 {took:?}");
    }

    /// ★ 问的路上断了（写出去之后 · 等回话时）⇒ 不知道（`Unsure`），那一句是通道那一份「连接断开 · 结果未知」，不说成离线。
    #[test]
    fn a_call_cut_midway_ends_unsure_not_down() {
        let end = end_of(9, "box", "rotation-temp", Err(CallError::Disconnected));
        let CallEnd::Unsure { call, said, detail } = end else {
            panic!("{end:?}");
        };
        assert_eq!(call, 9);
        assert_eq!(
            said,
            copy_core::copy_text("rsChanSaid.hop.dropped", &[("machine", "box")])
        );
        assert_eq!(detail, CallError::Disconnected.to_string());
    }

    /// ★ 生产上问一台那一下：这台的流不在 ⇒ 断着（不等、不冒充答了）。
    #[tokio::test]
    async fn a_machine_whose_feed_is_gone_answers_as_down() {
        let end = ask_one(
            -7,
            "sessions-needs",
            serde_json::json!({}),
            Duration::from_millis(5),
        )
        .await;
        assert!(matches!(end, CallEnd::Down { .. }), "{end:?}");
        assert_eq!(
            Host::of(-7, cmd_wire::Machine::named("m")).label,
            "m",
            "不在 ⇒ 称呼照机器 id"
        );
    }

    /// 需手动问一圈合出的就是 `face_core::needs::merge_needs` 那一份（本机后端 `sessions-needs-merge` 调的同一个）：
    /// 跨台照 `rank` 排、总数是各台加起来；会外读不出那一行照那台的称呼写好。
    #[tokio::test]
    async fn needs_all_is_the_one_shared_merge() {
        use serde_json::json;
        let a = json!({"items": [plan("a1", 5), plan("a2", 9)], "ended": []});
        let b = json!({"items": [plan("b1", 1)], "ended": [], "manualUnreadable": "读不懂"});
        let (one, _) = fake(vec![
            json!({"end": "ok", "call": 1, "data": a}),
            json!({"end": "ok", "call": 2, "data": b}),
        ]);
        let got = serde_json::to_value(needs_all(hosts(&["甲", "乙"]), one).await).unwrap();
        let order: Vec<&str> = got["manual"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["item"]["slice"].as_str().unwrap())
            .collect();
        assert_eq!(order, ["b1", "a1", "a2"], "跨台照 rank：{got}");
        assert_eq!(got["manual"]["total"], 3, "总数是答了的几台加起来");
        assert_eq!(
            got["unreadable"],
            json!([{"origin": "phone-b", "said": "读不懂",
                "line": copy_core::copy_text("needs.panel.unreadable", &[("machine", "乙")])}])
        );
        let want = face_core::needs::merge_needs(
            vec![
                (
                    cmd_wire::Machine::named("phone-a"),
                    serde_json::from_value(a).unwrap(),
                ),
                (
                    cmd_wire::Machine::named("phone-b"),
                    serde_json::from_value(b).unwrap(),
                ),
            ],
            vec![],
            false,
            |m| {
                if m.to_string() == "phone-a" {
                    "甲".into()
                } else {
                    "乙".into()
                }
            },
        );
        assert_eq!(
            got,
            serde_json::to_value(&want).unwrap(),
            "手机核心合出的不是那一份合并"
        );
    }

    /// ★ 各台那一问的结局都进合，没答上那一句只由 `face_core::needs::needs_reply` 写：断着 ⇒ 离线那一句（叫出那台）；
    /// 期限到 ⇒ 连接层那一句原样；那台答了一个错 ⇒「<那台> · <那一句>」，`backend_differs` 这类句里已叫出那台的码 ⇒ 原样；
    /// 回包解不开 ⇒ 读不出那台回复那一句 ＋ 详情带命令与原文。都进 `down`、不计；有哪台没答上 ⇒ 数说不准、头那一句不带数。
    #[tokio::test]
    async fn machines_that_did_not_answer_go_into_the_merge_named() {
        use serde_json::json;
        let ok_a = json!({"end": "ok", "call": 1, "data": {"items": [plan("a1", 5)], "ended": []}});
        let (one, _) = fake(vec![
            ok_a.clone(),
            json!({"end": "ok", "call": 2, "data": {"items": 3}}),
            json!({"end": "down", "call": 3}),
            json!({"end": "failed", "call": 4, "code": "io", "said": "记录读取失败", "detail": "原话", "data": null}),
            json!({"end": "failed", "call": 5, "code": cmd_wire::SHAPE_DIFFERS, "said": "戊 后端版本不同", "detail": "d", "data": null}),
            json!({"end": "timeout", "call": 6, "said": "己 回复超时", "detail": "d"}),
        ]);
        let got = serde_json::to_value(
            needs_all(hosts(&["甲", "丁", "乙", "丙", "戊", "己"]), one).await,
        )
        .unwrap();
        assert_eq!(got["manual"]["total"], 1, "没答上的不计：{got}");
        let down = |m: &str| {
            got["down"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["origin"] == m)
                .cloned()
                .unwrap_or_else(|| panic!("{m} 不在 down：{got}"))
        };
        assert_eq!(down("phone-c")["said"], copy_core::offline("乙"));
        assert_eq!(
            down("phone-e")["said"],
            "戊 后端版本不同",
            "已叫出那台 ⇒ 原样"
        );
        assert_eq!(
            down("phone-d")["said"],
            copy_core::copy_text(
                "kit.text.machineSaid",
                &[("machine", "丙"), ("said", "记录读取失败")]
            ),
            "答了一个错 ⇒ 补上是哪台"
        );
        assert_eq!(down("phone-d")["detail"], "原话");
        assert_eq!(
            down("phone-b")["said"],
            copy_core::copy_text("peerVersion.said.unreadable", &[("machine", "丁")])
        );
        assert!(
            down("phone-b")["detail"]
                .as_str()
                .unwrap()
                .contains("sessions-needs"),
            "{got}"
        );
        assert_eq!(down("phone-f")["said"], "己 回复超时");
        assert_eq!(got["manual"]["sure"], false, "有哪台没答上 ⇒ 数说不准");
        assert_eq!(
            got["manual"]["head"],
            copy_core::copy_text("beSession.needs.unknown", &[])
        );
        let (one, _) = fake(vec![ok_a]);
        let all_ok = needs_all(hosts(&["甲"]), one).await;
        assert!(all_ok.manual.sure, "都答了 ⇒ 说得准：{all_ok:?}");
        assert_eq!(
            all_ok.manual.head.0,
            copy_core::copy_text("beGroups.count.needs", &[("n", "1")])
        );
    }

    /// ★ 搜内容问一圈合出的就是 `face_core::search::merge` 那一份：各台真回包的形（金样那一行的整数格）合完原样是整数；
    /// 解不开 ⇒ 那台进 `down`、别台照合；断着 ⇒ 离线那一句；每行删除确认那一句照那台的称呼点名；每台问的是 `history-search {query}`。
    #[tokio::test]
    async fn search_all_is_the_one_shared_merge() {
        use serde_json::{json, Value};
        let golden: Value = serde_json::from_str(include_str!(
            "../../../../tests/__fixtures__/history-search-row.golden.json"
        ))
        .unwrap();
        let line = |sid: &str, at: i64| {
            let mut r: Value = serde_json::from_str(golden["lines"][0].as_str().unwrap()).unwrap();
            r["sessionId"] = json!(sid);
            r["updatedAt"] = json!(at);
            r["atText"] = json!("09:05");
            r["spanText"] = json!("09:05–09:05");
            r["label"] = json!(sid);
            r["starred"] = json!(true);
            r["hidden"] = json!(null);
            r
        };
        let a = json!({"sessions": [line("a1", 100)], "unreadable": 1, "skipped": ["Codex"]});
        let b =
            json!({"sessions": [line("b1", 1_767_225_600_123)], "unreadable": 0, "skipped": []});
        let ok = |data: &Value| json!({"end": "ok", "call": 1, "data": data});
        let (one, asked) = fake(vec![
            ok(&a),
            ok(&b),
            ok(&json!({"sessions": [{"updatedAt": 1.5}], "unreadable": 0, "skipped": []})),
            json!({"end": "down", "call": 4}),
        ]);
        let got =
            serde_json::to_value(search_all("夹具词", hosts(&["甲", "乙", "丙", "丁"]), one).await)
                .unwrap();
        let mut want = face_core::search::merge(
            "夹具词",
            vec![
                (
                    cmd_wire::Machine::named("phone-a"),
                    serde_json::from_value(a).unwrap(),
                ),
                (
                    cmd_wire::Machine::named("phone-b"),
                    serde_json::from_value(b).unwrap(),
                ),
            ],
            vec![
                cmd_wire::sessions::history::search::SearchDown {
                    origin: cmd_wire::Machine::named("phone-c"),
                    said: copy_core::reply_unreadable("丙"),
                },
                cmd_wire::sessions::history::search::SearchDown {
                    origin: cmd_wire::Machine::named("phone-d"),
                    said: copy_core::offline("丁"),
                },
            ],
        );
        for row in &mut want.sessions {
            let named = if row.origin.to_string() == "phone-a" {
                "甲"
            } else {
                "乙"
            };
            row.delete_ask =
                face_core::history_asks::delete_ask_named(Some(named), row.row.row.can.delete);
        }
        assert!(
            want.sessions.iter().all(|r| !r.delete_ask.0.is_empty()),
            "夹具每行都得有删除确认那一句"
        );
        assert_eq!(
            got,
            serde_json::to_value(&want).unwrap(),
            "手机核心合出的不是那一份合并"
        );
        assert_eq!(got["sessions"][0]["sessionId"], "b1");
        assert!(
            got["sessions"][0]["updatedAt"].is_i64()
                && got["sessions"][0]["face"]["order"].is_u64(),
            "{got}"
        );
        assert!(
            asked
                .lock()
                .unwrap()
                .iter()
                .all(|(_, c, a)| c == "history-search" && *a == json!({"query": "夹具词"})),
            "{asked:?}"
        );
    }

    /// hello 带的 `features` 原样交 Kotlin（两端照它摆插件入口）；那一行解不开 ⇒ `[]`。
    #[test]
    fn hello_features_go_to_kotlin_as_they_are() {
        let hello = r#"{"kind":"hello","build_id":"夹具","host_arch":"x86_64","features":[{"name":"translate","tier":"optional","needs":["sessions"],"state":"on"},{"name":"plan","tier":"optional","needs":[],"state":"off"}]}"#;
        let got: serde_json::Value = serde_json::from_str(&features_of(hello)).unwrap();
        assert_eq!(
            got,
            serde_json::json!([
                {"name": "translate", "tier": "optional", "needs": ["sessions"], "state": "on"},
                {"name": "plan", "tier": "optional", "needs": [], "state": "off"},
            ])
        );
        assert_eq!(features_of(r#"{"kind":"hello","build_id":"夹具"}"#), "[]");
        assert_eq!(features_of("不是一行 JSON"), "[]");
    }

    /// ★ 流上收过一帧 `session_branch` 的会话，报名单交那一帧读到哪儿（`path` · `at + off` 条数 · `sum`，不是 0）；
    /// 没收过也没交过冷读的交 `at: 0`（那台从头整份发，同桌面）；接不上的那一帧 ⇒ 手上那份作废、交 0、要重报；名单外的不交、留着，再进名单照交。
    #[test]
    fn a_watched_session_hands_back_how_far_its_branch_list_was_read() {
        let mut folds = Folds::default();
        let frame = serde_json::json!({"kind": "session_branch", "sid": "s1", "path": "/p/s1.jsonl", "at": 0,
            "off": ["a", "b", "c", "d", "e"], "runs": [], "sum": "abc"});
        let [(k, _)] = &folds.frame(&frame.to_string())[..] else {
            panic!("一帧交一件")
        };
        assert_eq!(*k, "frame", "帧照交 Kotlin");
        let other = serde_json::json!({"kind": "session_branch", "sid": "gone", "path": "/p/g.jsonl", "at": 0,
            "off": ["x"], "runs": [], "sum": "g"});
        folds.frame(&other.to_string());
        let held = folds.held();
        let sids: BTreeSet<String> = ["s1", "s2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            branch_held(&held, &sids),
            vec![
                cmd_wire::sessions::record::watch::BranchHeld {
                    sid: "s1".into(),
                    path: Some("/p/s1.jsonl".into()),
                    at: 5,
                    sum: Some("abc".into()),
                },
                cmd_wire::sessions::record::watch::BranchHeld {
                    sid: "s2".into(),
                    ..Default::default()
                }
            ],
            "s2 两样都没有 ⇒ 交 `at: 0`（手上什么都没有，那台从头整份发；同桌面）"
        );
        // 接着那一截（起点不越过手上的 5 条）⇒ 照新的；中间缺过一截（起在第 9 条）⇒ 手上那份作废、交 0。
        let next = serde_json::json!({"kind": "session_branch", "sid": "s1", "path": "/p/s1.jsonl", "at": 4,
            "off": ["e2", "f"], "runs": [], "sum": "abf"});
        folds.frame(&next.to_string());
        let one: BTreeSet<String> = ["s1"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            (
                branch_held(&held, &one)[0].at,
                branch_held(&held, &one)[0].sum.as_deref()
            ),
            (6, Some("abf"))
        );
        assert!(!folds.take_torn(), "接得上的不叫重报");
        let gap = serde_json::json!({"kind": "session_branch", "sid": "s1", "path": "/p/s1.jsonl", "at": 9,
            "off": ["z"], "runs": [], "sum": "gap"});
        folds.frame(&gap.to_string());
        assert!(
            folds.take_torn(),
            "接不上 ⇒ 要当场重报一次（名单不变时那台不会自己整份发）"
        );
        assert!(!folds.take_torn(), "叫过一次就清");
        assert_eq!(
            branch_held(&held, &one),
            vec![cmd_wire::sessions::record::watch::BranchHeld {
                sid: "s1".into(),
                ..Default::default()
            }],
            "接不上 ⇒ 手上那份作废、交 0（还要清单）"
        );
        let back: BTreeSet<String> = ["gone"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            branch_held(&held, &back),
            vec![cmd_wire::sessions::record::watch::BranchHeld {
                sid: "gone".into(),
                path: Some("/p/g.jsonl".into()),
                at: 1,
                sum: Some("g".into()),
            }],
            "没进过名单的那一格照留（只在离开名单那一下丢）"
        );
    }

    /// ★ 一条会话离开名单（最后一处放手）那一下丢掉它那一格：再进名单交 `at: 0`；还有别处在看的放手一处不丢。
    #[test]
    fn leaving_the_list_drops_how_far_the_branch_list_was_read() {
        let folds = Folds::default();
        let held = folds.held();
        let mut w = Watched::default();
        let one: BTreeSet<String> = ["s1"].iter().map(|s| s.to_string()).collect();
        let read = cmd_wire::sessions::record::watch::BranchHeld {
            sid: "s1".into(),
            path: Some("/p/s1.jsonl".into()),
            at: 4,
            sum: Some("cold".into()),
        };
        assert!(look(&mut w, &held, "s1", true), "头一处在看 ⇒ 名单变了");
        assert!(!look(&mut w, &held, "s1", true), "第二处在看 ⇒ 名单没变");
        note_read(&held, read.clone());
        assert!(!look(&mut w, &held, "s1", false), "还有一处在看");
        assert_eq!(branch_held(&held, &one), vec![read], "还在名单里 ⇒ 照留");
        assert!(look(&mut w, &held, "s1", false), "最后一处放手 ⇒ 名单变了");
        assert!(look(&mut w, &held, "s1", true), "再进名单");
        assert_eq!(
            branch_held(&held, &one),
            vec![cmd_wire::sessions::record::watch::BranchHeld {
                sid: "s1".into(),
                ..Default::default()
            }],
            "离开名单那一下就丢了：再进名单交 `at: 0`"
        );
    }

    /// ★ 冷读完交回的读到哪儿照样记下、报名单交它；之后流上接得上的那一帧照常往后接。
    #[test]
    fn a_cold_read_is_handed_back_as_how_far_the_branch_list_was_read() {
        let mut folds = Folds::default();
        let held = folds.held();
        let read = cmd_wire::sessions::record::watch::BranchHeld {
            sid: "s3".into(),
            path: Some("/p/s3.jsonl".into()),
            at: 4,
            sum: Some("cold".into()),
        };
        note_read(&held, read.clone());
        let one: BTreeSet<String> = ["s3"].iter().map(|s| s.to_string()).collect();
        assert_eq!(branch_held(&held, &one), vec![read]);
        let next = serde_json::json!({"kind": "session_branch", "sid": "s3", "path": "/p/s3.jsonl", "at": 4,
            "off": ["e"], "runs": [], "sum": "warm"});
        folds.frame(&next.to_string());
        assert_eq!(
            (
                branch_held(&held, &one)[0].at,
                branch_held(&held, &one)[0].sum.as_deref()
            ),
            (5, Some("warm")),
            "冷读那一份之后接得上的帧照往后接"
        );
    }

    /// 🔴 两端契约对不上时说契约错：一问一答的入参读不动 ⇒ 读不动那一行（不当 `null` 照发）；拨号请求拼不成 ⇒ 契约错那一句（不说「连接断了」）。
    #[test]
    fn a_contract_break_is_said_as_one_not_as_a_lost_link() {
        let line: serde_json::Value =
            serde_json::from_str(&args_of(5, "history-facts", "{").unwrap_err()).unwrap();
        assert_eq!(
            (line["call"].as_i64(), line["end"].as_str()),
            (Some(5), Some("unreadable"))
        );
        assert_eq!(
            args_of(5, "x", "{\"a\":1}").unwrap(),
            serde_json::json!({"a": 1})
        );
        let p = PhoneLink::new(serde_json::json!({}))
            .request(serde_json::json!({}))
            .unwrap_err();
        assert_ne!(p.said, copy_core::copy_text("reason.link.lost", &[]));
        assert_eq!(
            p.said,
            copy_core::copy_text("beContract.malformed.say", &[])
        );
        assert!(
            p.raw.starts_with("dial request: "),
            "诊断没进原话：{}",
            p.raw
        );
    }

    /// 一问一答的结局逐种落到 Kotlin 认的那一行；事前就拒的那几种照失败交、带码与一句话。
    #[test]
    fn every_outcome_lands_as_the_line_kotlin_reads() {
        let j = |r: Result<Option<serde_json::Value>, CallError>| -> serde_json::Value {
            serde_json::from_str(&reply_json(7, "box", "history-facts", r)).expect("JSON")
        };
        assert_eq!(
            j(Ok(Some(serde_json::json!({"a": 1})))),
            serde_json::json!({"call": 7, "end": "ok", "data": {"a": 1}})
        );
        let failed = j(Err(CallError::Remote(cmd_wire::failed::Failed {
            code: "no_tmux".into(),
            said: "没有 tmux".into(),
            detail: "d".into(),
            data: Some(serde_json::json!({"x": 1})),
        })));
        assert_eq!(failed["end"], "failed");
        assert_eq!(failed["code"], "no_tmux");
        assert_eq!(failed["data"], serde_json::json!({"x": 1}));
        // 问的路上断了：不知道那台做没做（不是断着、没发出）。
        assert_eq!(j(Err(CallError::Disconnected))["end"], "unsure");
        // 期限到 · 撤了：那一句是桌面通道同一份说的（不是手机另取的字），复制详情带上 `CallError` 那一句。
        let timed = j(Err(CallError::Timeout {
            after: Duration::from_secs(15),
            withdraw: comms_inward::chan::wire::Withdraw::Asked,
        }));
        assert_eq!(timed["end"], "timeout");
        assert_eq!(
            timed["said"],
            copy_core::copy_text("rsChanSaid.hop.overrun", &[("machine", "box")])
        );
        assert_ne!(timed["detail"].as_str().unwrap_or_default(), "");
        let cancelled = j(Err(CallError::Cancelled));
        assert_eq!(cancelled["end"], "cancelled");
        assert_eq!(
            cancelled["said"],
            copy_core::copy_text("reason.op.cancelled", &[])
        );
        assert_ne!(cancelled["detail"].as_str().unwrap_or_default(), "");
        let differs = j(Err(CallError::Differs {
            cmd: "history-search".into(),
            said: copy_core::backend_differs("box"),
        }));
        assert_eq!(differs["code"], cmd_wire::SHAPE_DIFFERS);
        assert_eq!(differs["said"], copy_core::backend_differs("box"));
        let old = j(Err(CallError::Unsupported {
            cmd: "x".into(),
            offered: vec![],
        }));
        assert_eq!(old["code"], cmd_wire::UNKNOWN_COMMAND);
        assert_eq!(old["said"], copy_core::backend_old("box"));
    }

    /// 回包原样交 Kotlin（由生成的类解那一次）：多一格未知的照带着、缺一格的也不在这里判；记录那一格好的也原样。
    #[test]
    fn replies_go_to_kotlin_as_they_came() {
        let j = |cmd: &str, data: serde_json::Value| -> serde_json::Value {
            serde_json::from_str(&reply_json(9, "box", cmd, Ok(Some(data)))).expect("JSON")
        };
        let sent = serde_json::json!({"result": "delivered", "later": {"x": 1}});
        assert_eq!(
            j("terminal-input", sent.clone()),
            serde_json::json!({"call": 9, "end": "ok", "data": sent})
        );
        let short = serde_json::json!({"total": 1});
        assert_eq!(j("history-tail", short.clone())["data"], short);
        let good = serde_json::json!({"agent": "claude", "by": "agent", "id": "@1", "t": "title", "text": "Fix", "draw": "none", "human": false, "later": 2});
        let read = serde_json::json!({"rows": [{"end": 10, "hash": 1, "record": good, "cwd": "/w", "later": 3}], "next": 10, "eof": true, "later": 4});
        assert_eq!(j("history-read", read.clone())["data"], read);
        let raw = serde_json::json!({"anything": [1, 2]});
        assert_eq!(j("history-facts", raw.clone())["data"], raw);
    }

    /// 记录一条一条地降级：一页里混一条形状对不上的（见过的类、少了格）与一条没见过的类，
    /// 整页照常交 `ok`，好的那条原样，坏的那两条各成一张「认不出的记录」卡（`unread`，同桌面那几个文案键，带原样的类名与摘录）。
    #[test]
    fn one_unreadable_record_becomes_an_unread_card_and_the_page_stays_readable() {
        use copy_core::copy_text;
        let good = serde_json::json!({"agent": "claude", "by": "agent", "id": "@1", "t": "title", "text": "Fix", "draw": "none", "human": false});
        let short = serde_json::json!({"agent": "claude", "id": "@2", "t": "reply", "model": "m"});
        let novel = serde_json::json!({"agent": "claude", "id": "@3", "t": "brandNew", "x": 1});
        let card = |raw: &serde_json::Value, why: &str, kind: &str, id: &str| {
            let text = if why == "parseFailed" {
                copy_text("record.unread.parseFailed", &[("type", kind)])
            } else {
                copy_text("record.unread.unknownType", &[("type", kind)])
            };
            serde_json::json!({
                "agent": "claude", "id": id, "t": "unread", "why": why, "type": kind,
                "text": text, "tone": "warn",
                "excerpt": raw.to_string(), "count": 1, "draw": "card", "human": false,
            })
        };
        let row = |r: &serde_json::Value| serde_json::json!({"end": 10, "hash": 1, "record": r, "cwd": "/w"});
        let read = serde_json::json!({"rows": [row(&good), row(&short), row(&novel)], "next": 30, "eof": true});
        let got: serde_json::Value =
            serde_json::from_str(&reply_json(4, "box", "history-read", Ok(Some(read))))
                .expect("JSON");
        assert_eq!(got["end"], "ok", "{got}");
        assert_eq!(got["data"]["rows"][0]["record"], good);
        assert_eq!(
            got["data"]["rows"][1]["record"],
            card(&short, "parseFailed", "reply", "@2")
        );
        assert_eq!(
            got["data"]["rows"][2]["record"],
            card(&novel, "unknownType", "brandNew", "@3")
        );
        assert_eq!(got["data"]["rows"][1]["cwd"], "/w");

        let line = |seq: u64, r: &serde_json::Value| serde_json::json!({"session_id": "s", "path": "/p", "seq": seq, "end": (seq + 1) * 10, "cwd": null, "record": r});
        let lines = serde_json::json!({"from": 0, "next": 2, "end": 20, "eof": false, "lines": [line(0, &good), line(1, &short)]});
        let got: serde_json::Value =
            serde_json::from_str(&reply_json(5, "box", "history-lines", Ok(Some(lines))))
                .expect("JSON");
        assert_eq!(got["end"], "ok", "{got}");
        assert_eq!(got["data"]["lines"][0]["record"], good);
        assert_eq!(
            got["data"]["lines"][1]["record"],
            card(&short, "parseFailed", "reply", "@2")
        );

        // 没有类名 · 没有身份的那一团：类名照桌面写「无类型」那一句，身份按原文摘出一个稳定的。
        let bare = serde_json::json!({"agent": 3});
        let read = serde_json::json!({"rows": [row(&bare)], "next": 1, "eof": true});
        let got: serde_json::Value =
            serde_json::from_str(&reply_json(6, "box", "history-read", Ok(Some(read))))
                .expect("JSON");
        let rec = &got["data"]["rows"][0]["record"];
        assert_eq!(rec["t"], "unread");
        assert_eq!(rec["type"], serde_json::Value::Null);
        assert_eq!(
            rec["text"],
            copy_text(
                "record.unread.unknownType",
                &[("type", &copy_text("record.unread.noType", &[]))]
            )
        );
        assert!(!rec["id"].as_str().unwrap().is_empty());

        // 流上的 `line` 帧：同一个解法（那一条成卡、帧照交）。
        let frame = serde_json::json!({"kind": "line", "session_id": "s", "path": "/p", "seq": 7, "byte_offset": 70, "record": short});
        let mut folds = Folds::default();
        let [(k, b)] = &folds.frame(&frame.to_string())[..] else {
            panic!("一帧交一件")
        };
        assert_eq!(*k, "frame");
        let v: serde_json::Value = serde_json::from_str(b).unwrap();
        assert_eq!(v["record"], card(&short, "parseFailed", "reply", "@2"));
        assert_eq!(
            (v["seq"].as_u64(), v["byte_offset"].as_u64()),
            (Some(7), Some(70))
        );
        let fine = serde_json::json!({"kind": "line", "session_id": "s", "path": "/p", "seq": 8, "byte_offset": 80, "record": good});
        let v: serde_json::Value =
            serde_json::from_str(&folds.frame(&fine.to_string())[0].1).unwrap();
        assert_eq!(v, fine);
    }

    /// 别的帧按 `cmd-wire` 那一份类型解过、再按类型写一行交 Kotlin（线上同名的格；类型里没有的格不交）；解不开 ⇒ 照实交认不出的那一行。
    #[test]
    fn frames_are_rewritten_by_type_and_an_unreadable_one_says_so() {
        let mut folds = Folds::default();
        let primed = r#"{"kind":"session_primed","sid":"s","later":1}"#;
        let [(k, b)] = &folds.frame(primed)[..] else {
            panic!("一帧交一件")
        };
        assert_eq!(*k, "frame");
        let v: serde_json::Value = serde_json::from_str(b).unwrap();
        assert_eq!(
            (v["kind"].as_str(), v["sid"].as_str()),
            (Some("session_primed"), Some("s"))
        );
        assert!(v.get("later").is_none(), "类型里没有的格不交：{v}");
        assert_eq!(
            folds.frame("{\"kind\":\"x\"}"),
            vec![("unread", "{\"kind\":\"x\"}".to_string())]
        );
    }

    /// ★ 同一串帧喂桌面与手机，两端拿到的会话簿逐格相同、出自同一个函数：手机这一侧照交 Kotlin 那一路（[`Folds::frame`]）喂夹具那一串，
    /// 最后交出去的 `book` 就是端核心对着的那一份 golden（壳那一侧的判据对着同一份，`session_book_tests`）。
    #[test]
    fn the_shared_frames_fold_into_the_same_book_the_desktop_gets() {
        let mut folds = Folds::default();
        let mut last = None;
        for line in include_str!("../../../../tests/common/face-core/book-frames.jsonl").lines() {
            for (kind, body) in folds.frame(line) {
                assert_eq!(kind, "book", "会话帧只交整份簿：{line}");
                last = Some(body);
            }
        }
        let got: serde_json::Value = serde_json::from_str(&last.expect("交过簿")).unwrap();
        let want: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/common/face-core/book.golden.json"
        ))
        .unwrap();
        assert_eq!(got, want);
    }

    /// 活卡折好交那一处整份（板交尾巴的那一帧也交整份）；换了一条流 ⇒ 有卡的那一处交空的、簿交空的。
    #[test]
    fn live_cards_go_out_whole_and_a_new_link_empties_both() {
        let mut folds = Folds::default();
        let open = r#"{"kind":"live_card","sid":"s1","run":"a1","card":3,"n":0,"op":"open","rid":"m","phase":"streaming","clipped":false,"blocks":[{"kind":"text","md":[{"t":"p","k":["你"]}]}]}"#;
        let text = r#"{"kind":"live_card","sid":"s1","run":"a1","card":3,"n":1,"op":"text","i":0,"keep":1,"tail":[{"t":"rule"}]}"#;
        folds.frame(open);
        let got = folds.frame(text);
        let card = serde_json::json!({"card": 3, "rid": "m", "phase": "streaming", "clipped": false,
            "head": copy_core::copy_text("liveCard.state.streaming", &[]),
            "body": [{"t": "p", "k": ["你"]}, {"t": "rule"}],
            "last": copy_core::copy_text("runs.last.say", &[])});
        let got: Vec<(&str, serde_json::Value)> = got
            .into_iter()
            .map(|(k, b)| (k, serde_json::from_str(&b).expect("交的是 JSON")))
            .collect();
        assert_eq!(
            got,
            vec![(
                "live",
                serde_json::json!({"sid": "s1", "run": "a1", "cards": [card]})
            )]
        );
        let stray = r#"{"kind":"live_card","sid":"s1","card":9,"n":4,"op":"awaiting"}"#;
        assert!(folds.frame(stray).is_empty(), "没开过的卡的增量不交");
        let off = || cmd_wire::cells::Words("m 离线".into());
        let mut unseen = SessionBook::default();
        unseen.unseen_now(off());
        assert_eq!(
            folds.reset(off()),
            vec![
                ("live", r#"{"sid":"s1","run":"a1","cards":[]}"#.to_string()),
                ("book", serde_json::to_string(&unseen).unwrap()),
            ]
        );
    }

    /// ★ 换流那一下簿照桌面那一路落（`face_core::book::unseen_now`）：活的那一条落成看不见那一张、簿上记着它。
    #[test]
    fn a_new_link_folds_the_live_ones_into_the_unseen_face_like_the_desktop() {
        let mut folds = Folds::default();
        for line in include_str!("../../../../tests/common/face-core/book-frames.jsonl").lines() {
            folds.frame(line);
        }
        let out = folds.reset(cmd_wire::cells::Words("m 离线".into()));
        let (_, book) = out.last().expect("交了簿");
        let book: SessionBook = serde_json::from_str(book).unwrap();
        let face = face_core::book::unseen(cmd_wire::cells::Words("m 离线".into()));
        assert_eq!(book.unseen.as_ref(), Some(&face));
        assert!(book.live.is_empty(), "活的都落成说不清");
        assert!(book.left.values().any(|l| l.face == face));
    }

    /// 交 Kotlin 的几种事：状态那一件走 [`Facts::round`]（要这台手上的事实）· 帧原样。
    #[test]
    fn events_are_tagged_and_frames_go_through_untouched() {
        assert_eq!(
            event_of(&Event::State(State::Connecting)),
            None,
            "状态那一件经 Facts::round"
        );
        assert_eq!(event_of(&Event::Gap), None, "缺口 Kotlin 用不着");
        assert_eq!(
            event_of(&Event::Ssh(true)),
            Some(("ssh", "true".to_string()))
        );
    }

    /// 几处在看同一条：计数到零才出名单；两处 hold、放一处 ⇒ 名单不变。
    #[test]
    fn a_session_leaves_the_list_only_when_the_last_holder_lets_go() {
        let mut w = Watched::default();
        assert!(w.sids().is_empty(), "从空开始");
        assert!(w.hold("a"), "第一处在看 ⇒ 名单变了");
        assert!(!w.hold("a"), "第二处在看 ⇒ 名单没变");
        assert!(!w.release("a"));
        assert_eq!(w.sids().len(), 1);
        assert!(w.release("a"), "最后一处放手 ⇒ 名单变了");
        assert!(w.sids().is_empty());
        assert!(!w.release("a"), "本来就没在看 ⇒ 不变");
    }

    /// 部署收了（成没成都算）：成品回到那条流最新那一轮，不停在「正在装」；那条流一轮都没交过 ⇒ 照「正在连」说。
    #[test]
    fn a_finished_deploy_hands_the_product_back_to_the_last_round() {
        let v = |t: String| serde_json::from_str::<serde_json::Value>(&t).unwrap();
        let mut f = Facts::default();
        let before = v(f.round(
            State::Down {
                problem: Problem::new("远端没有后端", "exit: 127"),
                needs_hand: true,
                blocker: Some(cmd_wire::machine::Blocker::NoBackend),
            },
            "box",
        ));
        let busy = v(f.step(deploy::Step::Place { updating: false }, "box"));
        assert_eq!(
            (busy["state"].as_str(), busy["machine"]["state"].as_str()),
            (Some("down"), Some("installing"))
        );
        assert_eq!(v(f.settle("box", None)), before);
        let mut fresh = Facts::default();
        let line = v(fresh.step(deploy::Step::Plan, "box"));
        assert_eq!(line["state"], "connecting");
        assert_eq!(
            v(fresh.settle("box", None))["machine"]["state"],
            "connecting"
        );
    }

    /// 更新那一趟没换上：成品里那一句就是没换上那一句（同桌面 `deploy::machine` 收 `Fact::UpdateFailed`），
    /// 那条流再交一轮「还旧」也不丢；再起一趟部署 ⇒ 摘掉。
    #[test]
    fn a_failed_update_is_said_by_the_product_until_the_next_deploy() {
        let v = |t: String| serde_json::from_str::<serde_json::Value>(&t).unwrap();
        let old = || State::Up {
            epoch: 1,
            relation: cmd_wire::attach::Relation::Older,
            differs: vec![],
        };
        let failed = copy_core::copy_text(
            "machineState.problem.updateFailed",
            &[("machine", "box"), ("why", "上传后校验失败")],
        );
        let mut f = Facts::default();
        f.round(old(), "box");
        f.step(deploy::Step::Place { updating: true }, "box");
        let end = cmd_wire::failed::Failed {
            code: "io_failed".into(),
            said: "上传后校验失败".into(),
            detail: "命令：deploy\n码：io_failed\n原话：sha 不符".into(),
            data: None,
        };
        let settled = v(f.settle("box", Some(&end)));
        assert_eq!(
            (
                settled["machine"]["state"].as_str(),
                settled["machine"]["said"].as_str(),
                settled["machine"]["detail"].as_str()
            ),
            (
                Some("needs_update"),
                Some(failed.as_str()),
                Some(
                    "命令：deploy\n对象：box\n断在：上传后校验失败\n码：io_failed\n原话：sha 不符"
                )
            ),
            "那一句与复制详情都是那一趟的"
        );
        assert_eq!(v(f.round(old(), "box"))["machine"]["said"], failed);
        let again = v(f.step(deploy::Step::Plan, "box"));
        assert_ne!(again["machine"]["said"], failed);
    }

    /// 状态那一行的金样：一串事实由生产函数现产，与 `tests/__fixtures__/mobile-state-line.golden.json` 逐字相等；
    /// 手机那一侧（`ResidentFeedTest`）读同一份逐行解。只有通没通与成品，画法那几格（修法 · 版本那一句）不另带；部署那一趟的几步同在这一份里。
    #[test]
    fn the_state_line_matches_the_cross_language_golden() {
        use cmd_wire::attach::Relation;
        use cmd_wire::machine::{Blocker, Why};
        let up = |epoch, relation| State::Up {
            epoch,
            relation,
            differs: vec![],
        };
        let down = |problem: Problem, blocker: Option<Blocker>| State::Down {
            problem,
            needs_hand: blocker.is_some(),
            blocker,
        };
        let refused = Problem::written("连接失败 · 密钥被拒", "命令：dial\n原话：denied")
            .because(Some(Why::Auth), (None, None));
        let cases: Vec<(&str, State)> = vec![
            ("正在连", State::Connecting),
            ("连着", up(1, Relation::Same)),
            ("那台旧", up(2, Relation::Older)),
            ("那台新", up(3, Relation::Newer)),
            (
                "没有后端",
                down(
                    Problem::new("远端没有后端", "exit: 127"),
                    Some(Blocker::NoBackend),
                ),
            ),
            (
                "后端旧了",
                down(
                    Problem::new("后端要更新", "refused: x"),
                    Some(Blocker::OldBackend),
                ),
            ),
            ("密钥被拒", down(refused, None)),
            ("离线", down(Problem::new("box 离线", ""), None)),
            (
                "不是 Unix",
                down(
                    Problem::new("仅支持 Unix", "setsid"),
                    Some(Blocker::NotUnix),
                ),
            ),
        ];
        let no_backend = || {
            down(
                Problem::new("远端没有后端", "exit: 127"),
                Some(Blocker::NoBackend),
            )
        };
        // 部署那一趟：那条流先交一轮，再走到一步（通没通照那一轮说，成品照那一步说）。
        let deploying: Vec<(&str, State, deploy::Step)> = vec![
            ("部署在问那台", no_backend(), deploy::Step::Plan),
            (
                "正在装",
                no_backend(),
                deploy::Step::Place { updating: false },
            ),
            (
                "正在更新",
                up(2, Relation::Older),
                deploy::Step::Place { updating: true },
            ),
        ];
        let line = |text: String| serde_json::from_str::<serde_json::Value>(&text).unwrap();
        let mut out: Vec<serde_json::Value> = cases
            .into_iter()
            .map(|(name, s)| {
                let line = line(Facts::default().round(s, "box"));
                serde_json::json!({ "name": name, "line": line })
            })
            .collect();
        out.extend(deploying.into_iter().map(|(name, s, step)| {
            let mut f = Facts::default();
            f.round(s, "box");
            let line = line(f.step(step, "box"));
            serde_json::json!({ "name": name, "line": line })
        }));
        let golden = serde_json::json!({
            "说明": [
                "手机核心交 Kotlin 的 `state` 那一行（通没通 ＋ 那台的状态成品）的跨语言金样。",
                "Rust：src/mobile/core-rs/rust/resident.rs 按 name 走生产函数现产，逐字相等。",
                "Kotlin：core-claude 的 ResidentFeedTest 读同一份逐行解成 LinkLine，原样交出。",
                "机器名 · 那一句 · 详情是结构夹具，不取自任何真机。"
            ],
            "cases": out,
        });
        let text = serde_json::to_string_pretty(&golden).unwrap() + "\n";
        let rel = "tests/__fixtures__/mobile-state-line.golden.json";
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let want = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
        let fresh = guard_core::addr::fresh_golden(&root, rel);
        if text != want {
            let _ = std::fs::create_dir_all(fresh.parent().unwrap());
            let _ = std::fs::write(&fresh, &text);
            panic!("{rel} 与现打的不一致：现打的在 .build/golden/{rel}；对过后跑 bash tests/scripts/bless-golden.sh 拷回（手机 ResidentFeedTest 读它）");
        }
        let _ = std::fs::remove_file(&fresh);
    }

    /// 拨号核心没开成的那一份（`DialFail`）原样换成 `Problem`：那一句 · 详情 · 原因码 · 看到的与库里那一把。
    #[test]
    fn a_dial_fail_becomes_the_problem_field_for_field() {
        let p = problem_of(ssh_dial::DialFail {
            said: "指纹变了".into(),
            detail: Some("d".into()),
            fingerprint: Some("SHA256:seen".into()),
            reason: Some(cmd_wire::machine::Why::HostKey),
            key_type: Some("ssh-ed25519".into()),
            expected_fingerprint: Some("SHA256:kept".into()),
            maybe_sent: false,
        });
        assert_eq!((p.said.as_str(), p.detail.as_str()), ("指纹变了", "d"));
        assert_eq!(
            (p.why, p.seen_key.as_deref(), p.expected_key.as_deref()),
            (
                Some(cmd_wire::machine::Why::HostKey),
                Some("SHA256:seen"),
                Some("SHA256:kept")
            )
        );
    }

    /// 手机这一侧经有类型的口拨：拨一个没人听的本机口 ⇒ 一口回没开成（原因码「够不着」），不经 ack 那一行。
    #[test]
    fn a_capture_to_a_closed_port_comes_back_as_an_unreachable_problem() {
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        drop(sock);
        let link =
            PhoneLink::new(serde_json::json!({ "host": "127.0.0.1", "port": port, "user": "u" }));
        let got = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(link.capture("true".into()));
        let p = got.err().expect("没人听的口居然开成了");
        assert_eq!(p.why, Some(cmd_wire::machine::Why::Unreachable), "{p:?}");
        assert!(!p.said.is_empty());
    }

    /// ★ 手机自己那个池：这台交过拨号请求（[`ssh`]）⇒ 成品带上怎么连过去的（`route`：跳板照请求里的跳板链，经代理照池里那几条）
    /// 与每一条连接那一句（复制详情末尾），写法同后端那一份（`ssh_dial::pool::way_of`）；没交过的那台、身份对不上的连接都不带。
    /// 池快照是判据造的（不拨号）。
    #[test]
    fn the_product_carries_how_this_phone_reaches_that_machine() {
        use ssh_dial::pool::{LinkFacts, Wire};
        let wire = |endpoint: &str, via_proxy: bool| Wire {
            endpoint: endpoint.to_string(),
            far: !via_proxy,
            via_proxy,
            bytes_in: 4096,
            bytes_out: 300,
            rate_in: 0,
            rate_out: 0,
        };
        let base = serde_json::json!({
            "host": "box.test", "port": 22, "user": "u",
            "jump": { "host": "edge.test", "port": 22, "user": "u", "label": "edge" },
        });
        let req = PhoneLink::new(base.clone())
            .request(serde_json::json!({}))
            .unwrap_or_else(|p| panic!("组不成请求：{}", p.said));
        let facts = LinkFacts {
            link: wire("box.test:22", false),
            jumps: vec![wire("edge.test:22", true)],
            chans: vec![],
        };
        let snap = vec![
            (ssh_dial::pool::identity(&req), vec![facts]),
            (
                "[\"someone-else\"]".to_string(),
                vec![LinkFacts {
                    link: wire("other.test:22", false),
                    jumps: vec![],
                    chans: vec![],
                }],
            ),
        ];
        // 编号取负数：`open` 发的号从 1 起，撞不上。
        let h = -1_020;
        bases()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(h, base);
        let machine_of = |line: String| match serde_json::from_str::<LinkLine>(&line)
            .expect("那一行读不动")
        {
            LinkLine::Connecting { machine }
            | LinkLine::Up { machine, .. }
            | LinkLine::Down { machine } => machine,
        };
        let mine = Facts {
            id: h,
            ..Facts::default()
        };
        let got = machine_of(mine.line_in("box", &snap));
        let stranger = machine_of(Facts::default().line_in("box", &snap));
        bases().lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
        let way = ssh_dial::pool::way_of(&snap, &req);
        assert_eq!(
            got.route.as_deref(),
            Some(copy_core::copy_text("beLinks.route.jumpProxy", &[("chain", "edge")]).as_str()),
            "经跳板 edge、跳板那条经代理"
        );
        assert_eq!(got.route, way.route, "同后端那一处写的");
        assert_eq!(way.hops.len(), 2, "那台一句、跳板一句");
        let detail = got.detail.clone().unwrap_or_default();
        for said in &way.hops {
            assert!(
                detail.contains(said.as_str()),
                "复制详情里没有「{said}」：{detail}"
            );
        }
        assert_eq!(stranger.route, None, "没交过拨号请求的那台带上了 route");
        assert_eq!(stranger.detail, None, "没交过拨号请求的那台带上了连接");
    }

    /// 这一条连接用的是密码（那一跳的钥匙编号在钥匙表里是密码）、那台连着 ⇒ 成品带［换成密钥］；是钥匙 ⇒ 不带。
    #[test]
    fn a_machine_signed_in_by_password_is_offered_a_key() {
        use cmd_wire::machine::MachineFix;
        let pw = crate::put_key(crate::Key::Password("pw-for-use-key".into()));
        let pem = crate::put_key(crate::Key::Pem("not-read-here".into(), None));
        let fixes_with = |key: &str, h: i64| {
            bases().lock().unwrap_or_else(|e| e.into_inner()).insert(
                h,
                serde_json::json!({ "host": "box.test", "port": 22, "user": "u", "key_path": key }),
            );
            let mut mine = Facts {
                id: h,
                ..Facts::named("box")
            };
            let line = mine.round(
                State::Up {
                    epoch: 1,
                    relation: cmd_wire::attach::Relation::Same,
                    differs: Vec::new(),
                },
                "box",
            );
            bases().lock().unwrap_or_else(|e| e.into_inner()).remove(&h);
            match serde_json::from_str::<LinkLine>(&line).expect("那一行读不动") {
                LinkLine::Up { machine, .. } => {
                    machine.fixes.iter().map(|f| f.fix).collect::<Vec<_>>()
                }
                other => panic!("连着却不是 up：{other:?}"),
            }
        };
        assert_eq!(fixes_with(&pw, -1_030), vec![MachineFix::UseKey]);
        assert_eq!(fixes_with(&pem, -1_031), Vec::<MachineFix>::new());
        crate::hold_key(&pw, false);
        crate::hold_key(&pem, false);
    }

    /// 首屏那一句：手上看着的每台照桌面那一份合（`deploy::machine::fleet`）—— 一台报完、一台还在连 ⇒ 不说「无会话」；
    /// 都报完了才说；报完了的那台又在连 ⇒ 作废。
    #[test]
    fn the_empty_line_says_no_sessions_only_once_every_machine_has_listed() {
        let up = || State::Up {
            epoch: 1,
            relation: cmd_wire::attach::Relation::Same,
            differs: Vec::new(),
        };
        let none = copy_core::copy_text("beEmpty.line.none", &[]);
        let (mut a, mut b) = (Facts::named("a"), Facts::named("b"));
        a.round(up(), "a");
        b.round(State::Connecting, "b");
        a.listed();
        let face = fleet_of(&[&a, &b]);
        assert_ne!(face.line, none, "b 还在连就说了无会话");
        assert!(face.hint.contains('b'), "没说 b 还在连：{}", face.hint);
        b.round(up(), "b");
        assert_ne!(
            fleet_of(&[&a, &b]).line,
            none,
            "b 连上了、还没报完就说了无会话"
        );
        b.listed();
        assert_eq!(fleet_of(&[&a, &b]).line, none);
        a.round(State::Connecting, "a");
        assert_ne!(
            fleet_of(&[&a, &b]).line,
            none,
            "a 又在连，报完的那一次没作废"
        );
    }

    // ═══ 换成本机起点：收下那一刻照 `cmd_wire::frame` 换（同一组样例，`here_samples.json`）═════════════════

    /// 换成本机起点的同一组样例（cmd-wire 的 `frame_tests` 读同一份）：`(名字, sentAt, from, receivedAt, local)`。
    fn here_samples() -> Vec<(String, u64, u64, u64, u64)> {
        let v: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/common/cmd-wire/here_samples.json"
        ))
        .unwrap();
        let n = |c: &serde_json::Value, k: &str| c[k].as_u64().unwrap();
        v["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["name"].as_str().unwrap().to_string(),
                    n(c, "sentAt"),
                    n(c, "from"),
                    n(c, "receivedAt"),
                    n(c, "local"),
                )
            })
            .collect()
    }

    /// 会话流金样里头一行合 `pick` 的帧（一团 JSON）。
    fn golden_frame(pick: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        include_str!("../../../../tests/__fixtures__/session-stream.golden.jsonl")
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .find(|v| pick(v))
            .expect("金样里有这一种")
    }

    /// ★ 流上带 `sentAt` 的会话帧 · 运行表折进簿之前换成本机起点：簿里那张脸的 `clock.from` · `needs.sinceMs`、运行表的起点都 ＝ 样例的本机起点，
    /// 不带 `sentAt`（Kotlin 只算「此刻 − from」）。
    #[test]
    fn a_stream_frame_is_folded_onto_this_clock() {
        let runs_line =
            golden_frame(|v| v["kind"] == "session_runs" && v["runs"][0].get("needs").is_some());
        let needs = runs_line["runs"][0]["needs"].clone();
        for (name, sent, from, got, local) in here_samples() {
            let mut added = golden_frame(|v| v["kind"] == "session_added");
            added["face"]["clock"] = serde_json::json!({"text": "{dur}", "from": from});
            added["face"]["needs"] = needs.clone();
            added["face"]["needs"]["sinceMs"] = from.into();
            added["face"]["sentAt"] = sent.into();
            let sid = added["sid"].as_str().unwrap().to_string();
            let mut runs = runs_line.clone();
            runs["sid"] = sid.clone().into();
            runs["sentAt"] = sent.into();
            runs["runs"][0]["started_ms"] = from.into();
            let mut folds = Folds::default();
            folds.frame_at(&added.to_string(), got);
            folds.frame_at(&runs.to_string(), got);
            let face = folds.book.face(&sid).expect("簿里有它");
            assert_eq!(face.sent_at, None, "{name}");
            assert_eq!(face.clock.as_ref().map(|c| c.from), Some(local), "{name}");
            assert_eq!(
                face.needs.as_ref().and_then(|n| n.since_ms),
                Some(local),
                "{name}"
            );
            let r = &folds.book.runs[&sid];
            assert_eq!(r.sent_at, None, "{name}");
            assert_eq!(r.runs[0].started_ms, Some(local), "{name}");
        }
    }

    /// ★ 一问一答成了的 `history-turns` 回包交 Kotlin 之前换成本机起点：那台的钟快 · 慢一小时，答出时那一截已走 12 s ⇒
    /// 交出去的起点 ＝ 收到那一刻 − 12 s、不带 `sentAt`。
    #[test]
    fn a_turns_reply_is_handed_over_on_this_clock() {
        for skew in [3_600_000_i64, -3_600_000] {
            let before = wall_ms();
            let sent = (before as i64 + skew) as u64;
            let data = serde_json::json!({"turns": [{"at": 0, "folds": [
                {"after": "u", "span": {"text": "{dur}", "from": sent - 12_000, "to": null}}]}], "sentAt": sent});
            let line = reply_json(1, "m", "history-turns", Ok(Some(data)));
            let after = wall_ms();
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(v["data"].get("sentAt"), None, "{v}");
            let from = v["data"]["turns"][0]["folds"][0]["span"]["from"]
                .as_u64()
                .unwrap();
            assert!(
                (before - 12_000..=after - 12_000).contains(&from),
                "{skew}: {from}"
            );
        }
    }

    /// ★ 需手动逐台问回来的那一份合之前换成本机起点：在等的会话那一项不带 `sentAt`、起点 ＝ 收到那一刻 − 12 s。
    #[tokio::test]
    async fn needs_all_merges_on_this_clock() {
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/__fixtures__/wire-replies.golden.json"
        ))
        .unwrap();
        let mut list: serde_json::Value =
            serde_json::from_str(golden["cases"]["sessions-needs"]["rust"].as_str().unwrap())
                .unwrap();
        let before = wall_ms();
        let sent = before + 3_600_000;
        list["sentAt"] = sent.into();
        list["items"][0]["session"]["needs"]["sinceMs"] = (sent - 12_000).into();
        let (one, _) = fake(vec![
            serde_json::json!({"end": "ok", "call": 1, "data": list}),
        ]);
        let got = needs_all(hosts(&["甲"]), one).await;
        let after = wall_ms();
        let item = got
            .asks
            .items
            .iter()
            .chain(&got.manual.items)
            .next()
            .expect("那一项在");
        assert_eq!(item.sent_at, None, "{got:?}");
        let cmd_wire::sessions::asks::needs::NeedsItem::Session { session, .. } = &item.item else {
            panic!("{item:?}")
        };
        let since = session.needs.since_ms.unwrap();
        assert!(
            (before - 12_000..=after - 12_000).contains(&since),
            "{since}"
        );
    }
}
