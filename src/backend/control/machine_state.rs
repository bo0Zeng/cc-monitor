//! 每台机器的状态（桌面这一端）：按名字一张表。写点四处都是本机后端自己的：部署每一步 · 部署收了 · 机器表改了 ·
//! 那台的常驻流这一轮怎么了（`control/feeds.rs`，循环交的那一态原样）。判定在 `deploy::machine`；每变一次推 `changed {machine, key: 名字, body: 成品}`。
//! 本机（键 `<local>`）也是其中一台：这个后端在答就是连着、与手上同一份字节，那一行由这里出（[`local_row`]）。
//! 后端重启表就空：各台的常驻流随后端一起重起，各自重报。
//!
//! 成品里到那台怎么连过去的（`route`）与每条 SSH 连接那一句（复制详情末尾）不是这一轮的事实，出成品时照机器表与本进程的连接池现填
//! （[`crate::dial::links`]；本进程起的中转去上游那一跳归本机那一行）；池里成员动了（放进一条 · 断了 · 没人用了）⇒ 每台重算一份、
//! 跟上次推出去的不一样才推（[`follow_pool`] · [`moved_since`]，零定时器）。

use crate::dial::links::Links;
use cmd_wire::machine::{FleetLines, MachineRead, MachineReadReq, MachineState, Round};
use copy_core::{Discard, Why};
use deploy::machine::{fold, product, Entry, Fact};
use std::collections::BTreeMap;
use std::sync::Mutex;

static TABLE: Mutex<BTreeMap<String, Entry>> = Mutex::new(BTreeMap::new());

/// 那张表。
fn table() -> std::sync::MutexGuard<'static, BTreeMap<String, Entry>> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner())
}

/// 上一次推出去的各台那几句（[`fleet`]）：变没变只在推的这一侧照它判一次，流连接不各算各的。
static FLEET_WAS: Mutex<Option<FleetLines>> = Mutex::new(None);

/// 上一次推出去的每台成品：重推那一下（[`table_moved`]）只推跟它不一样的那几台（[`moved_since`]）；收一件事实那一推也记进来。
static PUSHED: Mutex<BTreeMap<String, MachineState>> = Mutex::new(BTreeMap::new());

/// 记下推出去的那一份。
fn remember(was: &Mutex<BTreeMap<String, MachineState>>, machine: &str, state: &MachineState) {
    was.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(machine.to_string(), state.clone());
}

/// 某台的成品变了（流连接推 `changed {machine}`）。`fleet`：各台合一次写好的那几句随这一下变了 ⇒ 新的那几句
/// （流连接再推一帧 `changed {empty}`）；没变 ⇒ `None`。
#[derive(Debug, Clone)]
pub struct Moved {
    pub machine: String,
    pub state: MachineState,
    pub fleet: Option<FleetLines>,
}

/// 进程里那条「某台的成品变了」的通道（流连接订它）。
pub fn changes() -> &'static tokio::sync::broadcast::Sender<Moved> {
    static TX: std::sync::OnceLock<tokio::sync::broadcast::Sender<Moved>> =
        std::sync::OnceLock::new();
    follow_pool();
    TX.get_or_init(|| tokio::sync::broadcast::channel::<Moved>(64).0)
}

/// 照此刻那张表算一次各台那几句，与上一次推出去的（`was`，生产是 [`FLEET_WAS`]）比：变了 ⇒ 记下、交出来带进这一推；没变 ⇒ `None`。
/// 在表的锁里调（同一刻只有一处在推，先后不乱）。
fn fleet_moved(
    was: &Mutex<Option<FleetLines>>,
    t: &BTreeMap<String, Entry>,
    hosts: &[(String, bool)],
    links: &Links,
) -> Option<FleetLines> {
    let now = fleet_over(t, hosts, links);
    let mut was = was.lock().unwrap_or_else(|e| e.into_inner());
    (was.as_ref() != Some(&now)).then(|| {
        *was = Some(now.clone());
        now
    })
}

/// 池里成员动了 ⇒ 每台照此刻的连接重推一份。一个进程起一次：头一回在异步运行时里要这条通道的那一下起
/// （流连接订它、各台的常驻流推它，都在运行时里）；不在运行时里 ⇒ 这一下不起，下一回再看。
fn follow_pool() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    rt.spawn(follow(crate::dial::links::moved(), table_moved));
}

/// 每记一笔「成员动了」就推一遍（`push`）；池没了（发端收了）⇒ 收工。
async fn follow(mut moved: tokio::sync::watch::Receiver<u64>, push: fn()) {
    while moved.changed().await.is_ok() {
        push();
    }
}

/// 机器表此刻那一张：名字 → 连不连；连同到每台的连接（照同一张表归）。
fn hosts() -> (Vec<(String, bool)>, Links) {
    let rows =
        crate::control::machines::answer_read_in(crate::platform::paths::home_dir().as_deref())
            .hosts;
    let table: Vec<crate::dial::Host> = rows.iter().map(|r| (**r).clone()).collect();
    let names = table
        .iter()
        .map(|h| (h.name().to_string(), h.connect))
        .collect();
    (names, crate::dial::links::now(&table))
}

fn enabled_in(hosts: &[(String, bool)], machine: &str) -> bool {
    hosts
        .iter()
        .find(|(n, _)| n == machine)
        .is_none_or(|(_, c)| *c)
}

/// 一台的成品：判定那一份 ＋ 此刻到它的连接。
fn product_in(e: &Entry, machine: &str, enabled: bool, links: &Links) -> MachineState {
    let mut p = product(e, machine, enabled, true);
    if let Some(way) = links.get(machine) {
        way.put(&mut p);
    }
    p
}

/// 收一件事实、推一帧。
pub(crate) fn note(machine: &str, fact: Fact) -> MachineState {
    let (hosts, links) = hosts();
    note_in(&hosts, &links, machine, fact)
}

/// [`note`] 的本体（机器表与连接由调用方给）。
pub(crate) fn note_in(
    hosts: &[(String, bool)],
    links: &Links,
    machine: &str,
    fact: Fact,
) -> MachineState {
    let enabled = enabled_in(hosts, machine);
    let mut t = table();
    let e = t.entry(machine.to_string()).or_default();
    fold(e, fact);
    let p = product_in(e, machine, enabled, links);
    let fleet = fleet_moved(&FLEET_WAS, &t, hosts, links);
    remember(&PUSHED, machine, &p);
    // 此刻没有流连接订它 ⇒ 发不出是正常的：表在进程里，客户端重问 `machine-read` 就有
    changes()
        .send(Moved {
            machine: machine.to_string(),
            state: p.clone(),
            fleet,
        })
        .discard(Why::NotAnError);
    p
}

/// 机器表改了（`machines::ring`）· 池里的连接动了（[`follow_pool`]）：表里没了的那几台作废；
/// 每台照「连接这台」与此刻的连接现算一份，跟上次推出去的不一样才推（[`moved_since`]）。
pub(crate) fn table_moved() {
    let (hosts, links) = hosts();
    table_moved_in(&hosts, &links);
}

/// [`table_moved`] 的本体（机器表与连接由调用方给）。
pub(crate) fn table_moved_in(hosts: &[(String, bool)], links: &Links) {
    let mut t = table();
    t.retain(|m, _| hosts.iter().any(|(n, _)| n == m));
    for m in moved_since(&PUSHED, &FLEET_WAS, &t, hosts, links) {
        changes().send(m).discard(Why::NotAnError); // 没人订就发不出，同上
    }
}

/// 重推那一下要推的那几帧（在表的锁里调）：机器表里每台照那张表与此刻的连接算成品，跟上次推出去的（`was`）不一样的才交出来、记下；
/// 表外的那几台的上次那份忘掉（再加回来当新的推）。各台那几句（[`fleet_moved`]）判一次，变了 ⇒ 带在最后一推上；
/// 没有一台变了、句子却变了 ⇒ 照推表里最后一台那一份带上它。表里一台都没有 ⇒ 不判（没有能带它的那一推，判了就记成推过了）。
fn moved_since(
    was: &Mutex<BTreeMap<String, MachineState>>,
    fleet_was: &Mutex<Option<FleetLines>>,
    t: &BTreeMap<String, Entry>,
    hosts: &[(String, bool)],
    links: &Links,
) -> Vec<Moved> {
    let mut out = Vec::new();
    let mut last = None;
    {
        let mut was = was.lock().unwrap_or_else(|e| e.into_inner());
        was.retain(|m, _| hosts.iter().any(|(n, _)| n == m));
        for (n, c) in hosts {
            let state = product_in(t.get(n).unwrap_or(&Entry::default()), n, *c, links);
            last = Some((n.clone(), state.clone()));
            if was.get(n) == Some(&state) {
                continue;
            }
            was.insert(n.clone(), state.clone());
            out.push(Moved {
                machine: n.clone(),
                state,
                fleet: None,
            });
        }
    }
    let Some((machine, state)) = last else {
        return out;
    };
    if let Some(fleet) = fleet_moved(fleet_was, t, hosts, links) {
        match out.last_mut() {
            Some(m) => m.fleet = Some(fleet),
            None => out.push(Moved {
                machine,
                state,
                fleet: Some(fleet),
            }),
        }
    }
    out
}

/// 机器表里每台此刻的成品（`machine-read`）。
pub fn read() -> BTreeMap<String, MachineState> {
    let (hosts, links) = hosts();
    read_in(&hosts, &links)
}

/// [`read`] 的本体（机器表与连接由调用方给）：表里每台，外加本机那一行。
pub(crate) fn read_in(hosts: &[(String, bool)], links: &Links) -> BTreeMap<String, MachineState> {
    let t = table();
    let mut out: BTreeMap<String, MachineState> = hosts
        .iter()
        .map(|(n, c)| {
            (
                n.clone(),
                product_in(t.get(n).unwrap_or(&Entry::default()), n, *c, links),
            )
        })
        .collect();
    out.insert(cmd_wire::machine::LOCAL.to_string(), local_row(links));
    out
}

/// 此刻各台合一次写好的那几句（[`deploy::machine::fleet`]）：本机那一行（这个后端在答 ⇒ 报完了）＋ 机器表里每台（停用的也在）
/// 与它这一条连接上报完了没有。
pub fn fleet() -> FleetLines {
    let (hosts, links) = hosts();
    let t = table().clone();
    fleet_over(&t, &hosts, &links)
}

/// [`fleet`] 照给的那一张表算（不碰进程里那一张）。
fn fleet_over(t: &BTreeMap<String, Entry>, hosts: &[(String, bool)], links: &Links) -> FleetLines {
    let local = local_row(links);
    let rows: Vec<(MachineState, bool)> = hosts
        .iter()
        .map(|(n, c)| {
            let e = t.get(n).cloned().unwrap_or_default();
            (product_in(&e, n, *c, links), e.listed())
        })
        .collect();
    let mut all: Vec<(&MachineState, bool)> = vec![(&local, true)];
    all.extend(rows.iter().map(|(m, l)| (m, *l)));
    deploy::machine::fleet(&all)
}

/// 本机那一行：问得到这个后端 ⇒ 连着、与手上同一份字节；版本号是这份二进制出自的那一版（`common::id::version()`，叶子没交 ⇒ 不写），系统名是这份二进制所在那台的。
/// 不经 SSH ⇒ 没有「怎么连过去的」；本进程起的中转去上游那一跳（连接表里本机那一项）进复制详情末尾那一段。
fn local_row(links: &Links) -> MachineState {
    let mut e = Entry::default();
    fold(
        &mut e,
        Fact::Round {
            round: Round::Up {
                relation: cmd_wire::attach::Relation::Same,
                differs: Vec::new(),
            },
            version: crate::common::id::version().map(str::to_string),
        },
    );
    // 系统名与远端部署收了记的同一个词（`Os::label`）：界面机器页只照成品的 `os` 写。
    fold(
        &mut e,
        Fact::Deployed {
            os: deploy_contract::Key::this_machine()
                .ok()
                .map(|k| k.os.label().to_string()),
        },
    );
    let mut p = product(&e, &copy_core::local_machine(), true, true);
    if let Some(way) = links.get(cmd_wire::machine::LOCAL) {
        way.put(&mut p);
    }
    p
}

crate::wire::typed::codes! {
    /// `machine-read` 没有别的码。
    pub enum MachineReadErr {}
}

/// `machine-read`：机器表里每台此刻的成品（主题 `machine` 的重问）。
pub struct MachineReadCmd;

impl crate::wire::typed::Command for MachineReadCmd {
    crate::wire::typed::by_call!(MachineReadReq);
    const TAKES_INPUT: bool = false;
    type Err = MachineReadErr;
}

impl crate::wire::typed::Handle for MachineReadCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: MachineReadReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<MachineRead, MachineReadErr> {
        Ok(MachineRead {
            machines: read(),
            empty: fleet(),
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/control/machine_state_tests.rs"]
mod tests;
