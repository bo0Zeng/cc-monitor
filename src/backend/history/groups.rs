//! **组**：一群会话 ＋ 一个名字。桌面标签页 · 手机分组 · cc-bus 范围 · agent 自问读的都是这一份。
//!
//! 组是跨机器的集合（ARCHITECTURE「存储层」③）：没有哪一台是它的主人，跟着组员走，每台只存自己有组员的那一片。
//!
//! ```text
//! 组那一片 {id, name, made, named}  住每一台有组员的那台：注解文件 `history-metadata.json` 的 `groups` 那一节（history_annotations::GroupRec），
//!                                   名字带「几时起的」（named）抄进每一片
//! 组员关系 · 固定                   住会话那一台：那条会话注解上的 `groups` · `pinned` 两格（一条会话可在几组）
//!
//! 隐藏组（`HIDDEN_GROUP`）  不住盘：每台那一片都带它，组员是这台此刻活着、`session_hidden` 判为隐藏的交互会话；
//!                                   单条那一格仍是注解的 `hide`
//!
//! groups-here（每台）   ⇒ 这台那一片（连隐藏组）＋ 这台带组 · 固定 · 在隐藏组里的会话（各带此刻活不活，问 live_table）
//! groups-read {}（发问那台，照它自己的机器表 `Table::asked`）⇒ remote_ask::ask_each 问各台 groups-here、在这里合一次（`face_core::groups::merge`，手机核心调同一份）：
//!     名字取 named 最新的那一片 · 组员照各台 · 组头计数与字在这里数一次；某台没答 ⇒ 照它上一次答的那份、标上次所知（那台的组员画成看不见）；
//!     从没答过 ⇒ 那台读不到；哪一片都没有那一组的记录、只有组员指着它 ⇒ 名字不知道（组照出、组员不漏）；隐藏组排最后、改名解散都不能
//! 进出组只经 sessions-batch move ⇒ 每台调 move_at，只写组员那一台（进组抄记录 · 最后一位出组删记录；隐藏组只写单条那一格里最少的那一下）
//! groups-write ⇒ make 只起 id；rename · dissolve 只带组 id：收到的那台先问各台 groups-here，发给有这组（记录或有会话指着）的那几片
//!     （转出去的那一问是 groups-here-write、只写那台自己那一片）；没答的那台上次所知有这组 ⇒ 列进回包的 missed、记进这一端欠别台的话（`groups_owed.rs`）；
//!     那台下一次答这一端的 groups-here ⇒ 照它那一片判一次，该补的补发（groups-here-write），补成了 · 到期了消掉；
//!     解散回包带撤销那几问（用各片原来的记录进回去，同一个 id；交回本机 sessions-batch）；隐藏组 ⇒ bad_args
//! ```
//!
//! - 组 id 全局不重（起它的那一台随机起），所以注解上只记 id，不记别的台（机器名是相对问的那一端的，记了也对不上）。
//! - 上次所知那一份按机器名记：本进程内存里一份，别的台答的那几份也记进这台的上次值（`common/last_seen_store.rs`，一样 `groups`），
//!   本机后端新起、那台没答 ⇒ 照盘上那一份出（离线那台上固定的会话开机照样出）；删机器时那台的一起清。
//! - 等多久只归发起方（请求信封 `within_ms`）；问到别的台而它缺 ⇒ `bad_args`。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use crate::wire::WireLife;
use cmd_wire::cells::Words;
use cmd_wire::files::batch::{SessionItem, SessionsBatchReq, SessionsOp, MAX_BATCH};
use cmd_wire::frame::SessionFace;
use cmd_wire::sessions::groups::{
    BarTo, BarWhat, GroupsHere, GroupsHereWriteReq, GroupsHereWritten, GroupsMachine, GroupsRead,
    HereGroup, HereMember, MemberFacts, Placed, HIDDEN_GROUP,
};
use cmd_wire::sessions::history::listing::HistoryMachineRead as Read;
use cmd_wire::Machine;
use face_core::groups::{merge, Half};
use serde::{Deserialize, Serialize};

use super::groups_owed as owed;
use super::history_annotations::{self as notes, AnnotationErr, Book, GroupRec, Named, Table};
use crate::common::said::Said;
use crate::dial::remote_ask::Remote;
use crate::platform::fs::Own;
use crate::wire::typed::{codes, Command};
use crate::wire::SessionFaceExt as _;

// ───────────────────────── 这台那一半：groups-here ─────────────────────────

/// 一条组员此刻的样子 ＋ 复活那几格（这台判的）。
pub type Seen = (SessionFace, MemberFacts);

/// 隐藏组那一条记录：每台那一片都带（不住盘），名字照文案表。
pub fn hidden_rec() -> HereGroup {
    HereGroup {
        id: HIDDEN_GROUP.to_string(),
        name: copy_core::copy_text("beGroups.hidden.name", &[]),
        ..Default::default()
    }
}

/// 这一片那一项 ⇒ 线上那一形（进组 · 撤销 · 链都照它抄）。
pub fn here_group(id: &str, g: &GroupRec) -> HereGroup {
    HereGroup {
        id: id.to_string(),
        name: g.name.name.clone(),
        made: g.made,
        named: g.name.named,
        name_rev: g.name.name_rev,
        parent: g.parent.clone(),
        parented: g.parented,
        parent_rev: g.parent_rev,
    }
}

/// 一份记录抄进这一片：没有 ⇒ 整份；有 ⇒ 名字 · 父组各照（计数, 时刻）取新的那份，建组时刻取早的。
fn absorb(book: &mut Book, g: &HereGroup) {
    let rec = book.entry(g.id.clone()).or_insert_with(|| GroupRec {
        made: g.made,
        ..Default::default()
    });
    rec.made = rec.made.min(g.made);
    if (g.name_rev, g.named) > (rec.name.name_rev, rec.name.named) || rec.name.name.is_empty() {
        rec.name = Named {
            name: g.name.clone(),
            named: g.named,
            name_rev: g.name_rev,
        };
    }
    if (g.parent_rev, g.parented) > (rec.parent_rev, rec.parented) {
        rec.parent = g.parent.clone();
        rec.parented = g.parented;
        rec.parent_rev = g.parent_rev;
    }
}

/// 一条没活着的会话多久之内动过还留在栏上（这台的钟）。
pub const RECENT_ENDED_MS: i64 = 24 * 60 * 60 * 1000;

/// 一条会话此刻在不在栏上（只这一处判，这台的钟）：活着 ⇒ 在；不然关掉之后没再动过 ⇒ 不在；
/// 不然固定 · 在组里 · 排过位 · [`RECENT_ENDED_MS`] 内动过 ⇒ 在。`at` ＝ 最后动的那一刻（清单那一行；不知道 ⇒ 缺）。
pub fn in_bar(
    live: bool,
    entry: Option<&cmd_wire::sessions::history::listing::Entry>,
    at: Option<i64>,
    now: i64,
) -> bool {
    if live {
        return true;
    }
    let closed = entry
        .and_then(|e| e.dismissed)
        .is_some_and(|d| at.is_none_or(|a| a <= d));
    if closed {
        return false;
    }
    entry.is_some_and(|e| e.pinned || !e.groups.is_empty() || e.rank.is_some())
        || at.is_some_and(|a| a >= now - RECENT_ENDED_MS)
}

/// 这台那一半（注解 · 组本 · 这台此刻活着、判为隐藏的那几条 · 每条的样子与那几格由调用方给）：组照 id 排、隐藏组接在最后；
/// 会话带有组 · 固定 · 排过位 · 关掉过 · 在隐藏组里的，照 sid 排（在隐藏组里的那一行 `groups` 末尾带 `hidden`）；不带栏上那几条（见 [`here_on_bar`]）。
pub fn here_of(
    table: &Table,
    book: &Book,
    hidden: &BTreeSet<String>,
    seen: impl Fn(&str) -> Seen,
) -> GroupsHere {
    here_on_bar(table, book, hidden, &BTreeMap::new(), seen)
}

/// [`here_of`] ＋ 栏上那几条（`bar`：这台判在栏上的 sid ⇒ 起始时刻，[`in_bar`]）：组员再带排过位 · 关掉过的与栏上的，各标在不在栏上。
pub fn here_on_bar(
    table: &Table,
    book: &Book,
    hidden: &BTreeSet<String>,
    bar: &BTreeMap<String, Option<i64>>,
    seen: impl Fn(&str) -> Seen,
) -> GroupsHere {
    let mut groups: Vec<HereGroup> = book.iter().map(|(id, g)| here_group(id, g)).collect();
    groups.push(hidden_rec());
    let sids: BTreeSet<&str> = table
        .iter()
        .filter(|(_, e)| {
            !e.groups.is_empty() || e.pinned || e.rank.is_some() || e.dismissed.is_some()
        })
        .map(|(sid, _)| sid.as_str())
        .chain(hidden.iter().map(String::as_str))
        .chain(bar.keys().map(String::as_str))
        .collect();
    GroupsHere {
        groups,
        members: sids
            .into_iter()
            .map(|sid| {
                let e = table.get(sid);
                let mut in_groups = e.map(|e| e.groups.clone()).unwrap_or_default();
                if hidden.contains(sid) {
                    in_groups.push(HIDDEN_GROUP.to_string());
                }
                let (face, facts) = seen(sid);
                HereMember {
                    sid: sid.to_string(),
                    groups: in_groups,
                    pinned: e.is_some_and(|e| e.pinned),
                    face,
                    facts,
                    rank: e.and_then(|e| e.rank.clone()),
                    started: bar.get(sid).copied().flatten(),
                    bar: bar.contains_key(sid) || hidden.contains(sid),
                }
            })
            .collect(),
    }
}

/// watcher 交来的隐藏组员，一串家一格（键 ＝ 它盯的那一串家；生产只有这台那一格，判据各用各的临时家、互不覆盖）：
/// 只 watcher 写（[`publish_hidden`]），groups-here 读（[`hidden_members`]）。
static HIDDEN: Mutex<BTreeMap<std::path::PathBuf, BTreeSet<String>>> = Mutex::new(BTreeMap::new());

/// **隐藏组员只算这一处**：watcher 照它宣告过、判为隐藏的交互会话算好交来（推 `changed {groups}` 之前），按它盯的那一串家记。
pub fn publish_hidden(homes: &[crate::agents::AgentHome], members: BTreeSet<String>) {
    let key = super::live_table::homes_key(homes);
    HIDDEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, members);
}

/// 这台此刻活着的隐藏组员（隐藏组的组员）：watcher 盯着这一串家时交来的那一份；没交过 · 盯的不是这几家 ⇒ 没有。
pub fn hidden_members(homes: &[crate::agents::AgentHome]) -> BTreeSet<String> {
    let key = super::live_table::homes_key(homes);
    HIDDEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
        .cloned()
        .unwrap_or_default()
}

/// 这台清单的行 ⇒ 组员那几条（连栏上的，`bar`）的样子与那几格（照清单那一行同一处判：[`super::history_list::member_facts`]）。
pub(crate) fn seen_from(
    rows: Vec<cmd_wire::sessions::history::listing::RawRow>,
    table: &Table,
    hidden: &BTreeSet<String>,
    bar: &BTreeMap<String, Option<i64>>,
) -> BTreeMap<String, Seen> {
    rows.into_iter()
        .filter(|r| {
            hidden.contains(&r.session_id)
                || bar.contains_key(&r.session_id)
                || table.get(&r.session_id).is_some_and(|e| {
                    !e.groups.is_empty() || e.pinned || e.rank.is_some() || e.dismissed.is_some()
                })
        })
        .map(|r| {
            (
                r.session_id.clone(),
                super::history_list::member_facts(r, Some(table)),
            )
        })
        .collect()
}

/// 清单里没有的那一条（记录已不在 · 还没落盘）：样子照活会话表 ＋ 它住在哪（`housed`，判不出 ⇒ 缺），标题照注解（没有 ⇒ 清单那一句「没名字」）。
pub fn unlisted(
    entry: Option<&cmd_wire::sessions::history::listing::Entry>,
    life: WireLife,
    housed: Option<&crate::wire::SessionContainer>,
) -> Seen {
    let label = super::search_rules::session_label(&super::search_rules::LabelFacts {
        custom: entry.and_then(|e| e.custom_title.clone()),
        ..Default::default()
    })
    .0;
    (
        SessionFace::listed(&life, housed),
        MemberFacts {
            title: Words(label),
            cwd: None,
            record: None,
            account: None,
            bg: false,
            at: None,
        },
    )
}

/// 这台的组那一半此刻的记号（不看样子与那几格；`hidden` ＝ 这台此刻活着的隐藏组员）：watcher 重读注解文件 · 会话起落 · 重判隐藏时
/// 照它判「组那一半变了没有」、变了才推 `changed {groups}`。
pub fn mark(table: &Table, book: &Book, hidden: &BTreeSet<String>) -> u64 {
    let half = here_of(table, book, hidden, |_| {
        unlisted(None, WireLife::Ended { by: None }, None)
    });
    let bytes = serde_json::to_vec(&half).unwrap_or_default();
    crate::common::digest::Fnv::default().part(&bytes).value()
}

/// 这台那一半（生产：这台那份注解文件 ＋ 这台的清单 ＋ 活会话表；隐藏组员照 watcher 交来的那一份，[`hidden_members`]）。推不出家 · 读不懂 ⇒ 那一句。
fn here_now() -> Result<GroupsHere, String> {
    let (table, book) = notes::load_all().unwrap_or_else(|| {
        Err(copy_core::copy_text(
            "beHistoryAnnotations.needPath.unknown",
            &[("env", relay_route_core::DATA_DIR_ENV)],
        ))
    })?;
    // 清单读不了 ⇒ 每条照活会话表画、那几格缺（组照出，组员不漏）。活会话住哪清单与清单外那几条共用一份（名单只列一次）。
    let housing = crate::host::Housing::here();
    let rows = super::history_list::machine_listing_in(&housing)
        .map(|l| l.rows)
        .unwrap_or_default();
    let homes = crate::agents::local_homes();
    let live = super::live_table::now(&homes);
    let hidden = hidden_members(&homes);
    let bar = bar_now(
        &rows,
        &table,
        live.rows().iter().filter_map(|r| r.sid()),
        crate::common::time::now_ms() as i64,
    );
    let seen = seen_from(rows, &table, &hidden, &bar);
    Ok(here_on_bar(&table, &book, &hidden, &bar, |sid| {
        seen.get(sid).cloned().unwrap_or_else(|| {
            let life = live.life_of(sid);
            let housed = housing.live(sid, &life);
            unlisted(table.get(sid), life, housed.as_ref())
        })
    }))
}

/// 这台栏上的那几条（照 [`in_bar`] 判）⇒ 起始时刻：清单那几行 ＋ 清单外活着的 ＋ 注解里有的。
pub(crate) fn bar_now<'a>(
    rows: &[cmd_wire::sessions::history::listing::RawRow],
    table: &Table,
    live: impl Iterator<Item = &'a str>,
    now: i64,
) -> BTreeMap<String, Option<i64>> {
    use cmd_wire::frame::Life;
    let mut out = BTreeMap::new();
    for r in rows {
        let alive = matches!(r.life, Life::Live { .. } | Life::Reconnectable);
        if in_bar(alive, table.get(&r.session_id), Some(r.updated_at), now) {
            out.insert(r.session_id.clone(), Some(r.started_at));
        }
    }
    for sid in live {
        out.entry(sid.to_string()).or_insert(None);
    }
    for (sid, e) in table {
        if !out.contains_key(sid) && in_bar(false, Some(e), None, now) {
            out.insert(sid.clone(), None);
        }
    }
    out
}

codes! {
    /// `groups-here` 的码。
    pub enum GroupsHereErr {
        /// 推不出家 · 注解文件读不懂。
        Failed = "failed",
    }
}

/// `groups-here`：这台那一半（别的后端经 `--resident-call` 问它，本机后端的 `groups-read` 同进程问它）。
pub struct GroupsHereCmd;

impl Command for GroupsHereCmd {
    const NAME: &'static str = "groups-here";
    type Req = crate::wire::typed::NoArgs;
    type Reply = GroupsHere;
    type Err = GroupsHereErr;
}

impl crate::wire::typed::Handle for GroupsHereCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<GroupsHere, GroupsHereErr> {
        here_now().map_err(|e| GroupsHereErr::Failed(e.into()))
    }
}

// ───────────────────────── 几台并成一份：groups-read ─────────────────────────

/// `groups-read` 的入参：空的（问哪几台照本机后端自己的机器表，`Table::asked`）。
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct GroupsReadReq {}

codes! {
    /// `groups-read` 自己没有别的码（哪台没问到只进回包的 `machines`）。
    pub enum GroupsReadErr {}
}

/// 各台上一次答的那一半 ＋ 那一刻（毫秒）：本进程里这一份，盘上那一份（这台的上次值，`common/last_seen_store.rs`）在头一回有台没答时读进来一次。
#[derive(Default)]
pub(crate) struct Kept {
    mem: Mutex<BTreeMap<Machine, (GroupsHere, i64)>>,
    /// 盘上那一份读进来过没有（本进程只读一次；读进来的不盖这一进程里已有的）。
    from_disk: std::sync::atomic::AtomicBool,
}

impl Kept {
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<Machine, (GroupsHere, i64)>> {
        self.mem.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 有台这一问没答、本进程里又没有它 ⇒ 把盘上那一份读进来（只一次）。
    async fn fill_from(&self, disk: &Own, missing: bool) {
        use std::sync::atomic::Ordering;
        if !missing || self.from_disk.swap(true, Ordering::AcqRel) {
            return;
        }
        let own = disk.clone();
        let Ok(rows) = tokio::task::spawn_blocking(move || kept_on_disk(&own)).await else {
            return;
        };
        let mut k = self.lock();
        for (origin, here, at_ms) in rows {
            k.entry(origin).or_insert((here, at_ms as i64));
        }
    }
}

/// 组的上次所知在上次值那一份里那一样的键（`groups-here` 的应答；界面那条 `last-seen-write` 的种类里没有它）。
const KEPT_KIND: &str = "groups";
/// 上次值那一份里机器名最长多少字节（同 `footprint/last_seen.rs` 收的）。
const KEPT_ORIGIN_MAX: usize = 256;

/// 这一问答了的那几台（只记远端：本机每一问都答）记进盘上那一份；记不成只留一行日志（它只是缓存）。
async fn keep_on(disk: &Own, answered: Vec<(Machine, GroupsHere)>, now_ms: i64) {
    if answered.is_empty() {
        return;
    }
    let own = disk.clone();
    let done =
        tokio::task::spawn_blocking(move || keep_on_disk(&own, &answered, now_ms.max(0) as u64))
            .await;
    if let Ok(Err(e)) = done {
        tracing::warn!(target: "groups", reason = %e.said, "last-known groups not kept");
    }
}

/// 一次锁里记完各台那一样；序列化后超过一样的封顶的那台不记。
fn keep_on_disk(own: &Own, answered: &[(Machine, GroupsHere)], now_ms: u64) -> Result<(), Said> {
    use crate::common::last_seen_store as store;
    let shape = cmd_wire::shapes::shape_of(GroupsHereCmd::NAME);
    let rows: Vec<(String, serde_json::Value)> = answered
        .iter()
        .filter(|(m, _)| m.is_remote() && m.to_string().len() <= KEPT_ORIGIN_MAX)
        .filter_map(|(m, h)| Some((m.to_string(), serde_json::to_value(h).ok()?)))
        .filter(|(_, v)| v.to_string().len() <= store::MAX_VALUE_BYTES.as_len())
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    let (dir, file) = store::made_place(own)?;
    store::edit(own, &dir, &file, |all| {
        for (origin, value) in rows {
            store::record(all, origin, KEPT_KIND, &value, shape, now_ms);
        }
        true
    })
}

/// 盘上记着的各台那一样 ＋ 记下的时刻（毫秒）：只收这一版的形状、解得回 `GroupsHere` 的，别的照没记过。
fn kept_on_disk(own: &Own) -> Vec<(Machine, GroupsHere, u64)> {
    use crate::common::last_seen_store as store;
    let Ok((_, file)) = store::place(own) else {
        return Vec::new();
    };
    let shape = cmd_wire::shapes::shape_of(GroupsHereCmd::NAME);
    store::load(file.as_path())
        .iter()
        .filter_map(|(origin, mine)| {
            let e = store::entry(Some(mine), KEPT_KIND)?;
            let here = store::this_version::<GroupsHere>(&e, shape)?;
            Some((Machine::named(origin.clone()), here, e.at_ms))
        })
        .collect()
}

static KEPT: std::sync::LazyLock<Kept> = std::sync::LazyLock::new(Kept::default);

/// `groups-read`：本机后端问到各台的那一半（本机同进程、别的台经 `--resident-call` 问它的常驻 `groups-here`），并成一份再答。
pub struct GroupsReadCmd;

impl Command for GroupsReadCmd {
    const NAME: &'static str = "groups-read";
    type Req = GroupsReadReq;
    type Reply = GroupsRead;
    type Err = GroupsReadErr;
}

impl crate::wire::typed::Handle for GroupsReadCmd {
    // 补成了的从待补里消掉（这一端独有的 ④）⇒ 本端写句柄。
    type Needs = crate::wire::typed::needs::End;
    fn run(
        _req: GroupsReadReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<GroupsRead, GroupsReadErr>> + Send + 'static {
        let (cx, end) = cx.split();
        let own = end.own().clone();
        async move {
            let local = async {
                tokio::task::spawn_blocking(here_now)
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                    .map_err(Said::from)
            };
            // 待补读不懂 ⇒ 这一问不补（不覆盖那一份），照常合。
            let owed = owed::load_at(&own).unwrap_or_default();
            let (read, settled) = read_with(
                &crate::dial::remote_ask::REACH.asked(),
                local,
                &cx.tz,
                cx.until,
                &crate::dial::remote_ask::REACH,
                &crate::dial::remote_ask::DialRemote,
                &KEPT,
                Some(&own),
                crate::common::time::now_ms() as i64,
                &owed.owed,
            )
            .await?;
            if !settled.is_empty() {
                if let Err(e) = owed::edit_at(&end, |o| o.owed.retain(|d| !settled.contains(d))) {
                    tracing::warn!(target: "groups", reason = %e.said, "groups-owed not updated");
                }
            }
            Ok(read)
        }
    }
}

/// 只问这台的 `groups-read`（一次性进程里问不到别的台时用：agent 自问那一条的退路）。
pub async fn read_here(tz: crate::common::time::Tz) -> Result<GroupsRead, String> {
    let local = async {
        tokio::task::spawn_blocking(here_now)
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r)
            .map_err(Said::from)
    };
    read_with(
        &[Machine::named(cmd_wire::LOCAL)],
        local,
        &tz,
        None,
        &crate::dial::remote_ask::REACH,
        &crate::dial::remote_ask::DialRemote,
        &KEPT,
        None,
        crate::common::time::now_ms() as i64,
        &[],
    )
    .await
    .map(|(read, _)| read)
    .map_err(|e| format!("{e:?}"))
}

/// [`GroupsReadCmd`] 的本体（本机那一台怎么答 · 可达表 · 对面 · 缓存 · 盘上的上次所知 · 此刻 · 这一端欠各台的那几句由调用方给）。
/// `disk` 是 `None` ⇒ 上次所知只看本进程那一份（不读不写盘）。
/// 回并好的一份 ＋ 这一问了结了的那几条待补（补成了 · 到期了；调用方从盘上那一份里消掉）。
#[expect(
    clippy::too_many_arguments,
    reason = "本机那一台怎么答 · 可达表 · 对面 · 缓存 · 盘 · 期限 · 此刻 · 待补都由调用方注入（判据换替身），并成一个结构只是换个地方摆"
)]
pub(crate) async fn read_with(
    machines: &[Machine],
    local: impl std::future::Future<Output = Result<GroupsHere, Said>> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
    now_ms: i64,
    owed: &[owed::Debt],
) -> Result<(GroupsRead, Vec<owed::Debt>), GroupsReadErr> {
    let mut got = crate::dial::remote_ask::ask_each::<GroupsHereCmd, _>(
        machines,
        &crate::wire::typed::NoArgs::default(),
        local,
        tz,
        until,
        table,
        remote,
    )
    .await
    .map_err(GroupsReadErr::BadArgs)?;
    // 欠的那台已不在机器表 ⇒ 到期；答了的那几台照它那一片补 · 丢。
    let mut settled: Vec<owed::Debt> = owed
        .iter()
        .filter(|d| !table.has(&d.machine.to_string()))
        .cloned()
        .collect();
    for (origin, r) in &mut got {
        let Ok(here) = r else { continue };
        for debt in owed.iter().filter(|d| d.machine == *origin) {
            if settled.contains(debt) {
                continue;
            }
            if owed::due(debt, here) == owed::Due::Drop {
                settled.push(debt.clone());
            } else {
                match resend(debt, tz, until, table, remote).await {
                    Resent::Done(written) => {
                        owed::apply(debt, here, &written);
                        settled.push(debt.clone());
                    }
                    // 那台照实拒了（`bad_args`：入参它不认）⇒ 再发也是拒，消掉，不每一问重发一遍。
                    Resent::Refused => settled.push(debt.clone()),
                    Resent::Failed => {}
                }
            }
        }
    }
    let mut halves: Vec<(Machine, Half)> = Vec::new();
    let mut heads = Vec::new();
    if let Some(disk) = disk {
        let missing = {
            let k = kept.lock();
            got.iter().any(|(o, r)| r.is_err() && !k.contains_key(o))
        };
        kept.fill_from(disk, missing).await;
        let answered = got
            .iter()
            .filter_map(|(o, r)| Some((o.clone(), r.as_ref().ok()?.clone())))
            .collect();
        keep_on(disk, answered, now_ms).await;
    }
    {
        let mut k = kept.lock();
        for (origin, r) in got {
            let key = origin.clone();
            let (half, read) = match r {
                Ok(h) => {
                    k.insert(key, (h.clone(), now_ms));
                    (Half::Now(h), Read::Ok { notice: None })
                }
                Err(s) => match k.get(&key) {
                    Some((h, at_ms)) => {
                        let at = crate::common::time::history_at_text(*at_ms, now_ms, tz);
                        let offline = Words(copy_core::offline(&origin.to_string()));
                        (
                            Half::Before {
                                here: h.clone(),
                                at: at.clone(),
                                offline,
                            },
                            Read::Stale { why: s.said, at },
                        )
                    }
                    None => (Half::None, Read::Failed { why: s.said }),
                },
            };
            heads.push(GroupsMachine {
                origin: origin.clone(),
                read,
            });
            halves.push((origin, half));
        }
    }
    Ok((merge(&halves, heads), settled))
}

/// 补发欠那台的一句（`groups-here-write`，只写那台自己那一片）：那台答了、它那一片写成了 ⇒ 那台的回包（写后 `named` · 父组计数，
/// 旧版后端不报 ⇒ 缺）；那台照实拒了 · 没成，见 [`Resent`]。
async fn resend(
    debt: &owed::Debt,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
) -> Resent {
    let req = owed::resend_req(debt);
    // 欠的总是别的台：本机那一片当场就写了，不会欠。
    let local = std::future::ready(Err(Said::from("groups-owed: never owed to this machine")));
    let got = crate::dial::remote_ask::ask_each::<GroupsHereWriteCmd, _>(
        std::slice::from_ref(&debt.machine),
        &req,
        local,
        tz,
        until,
        table,
        remote,
    )
    .await;
    match got {
        Ok(mut v) if v.len() == 1 => match v.pop().map(|(_, r)| r) {
            Some(Ok(w)) => Resent::Done(w),
            Some(Err(s)) if s.code.as_deref() == Some("bad_args") => Resent::Refused,
            _ => Resent::Failed,
        },
        _ => Resent::Failed,
    }
}

/// 补发一句的结局：写成了（带那台的回包）· 那台照实拒了（`bad_args`）· 没成（断着 · 说不清，下次再补）。
enum Resent {
    Done(GroupsHereWritten),
    Refused,
    Failed,
}

/// 扇出那一趟（[`send_with`]）交给记欠的那几样。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Fanned {
    /// 发到了的那几台（别的台）。
    pub sent: Vec<Machine>,
    /// 别的台那一片那一组记录的 `named`（那台自己的钟：这一问答了的照答的，没答的照上次所知）；那一片没有那一组的记录 ⇒ 不在里面。
    /// 改名没送到的那台照它记 `was`（[`owed::Owe::Rename`]）。
    pub held: BTreeMap<Machine, i64>,
    /// 同上，那一组记录的父组计数（嵌套没送到的那台照它记 `was`）。
    pub held_rev: BTreeMap<Machine, u32>,
    /// 嵌套那一问的链（补发照它；别的写法 ⇒ 空）。
    pub chain: Vec<HereGroup>,
}

/// `rename` · `dissolve` 发完（`fanned` · `missed` 没送到的那几台，[`send_with`] 交出的）⇒ 记进这一端欠别台的话（[`owed::note`]）；
/// （建组不发给各片，不欠。）
pub(crate) fn owe(
    owed: &mut owed::Owed,
    req: &GroupsHereWriteReq,
    fanned: &Fanned,
    missed: &[GroupMissed],
) {
    let (id, what) = match req {
        GroupsHereWriteReq::Rename { id, name } => (
            id,
            owed::Owe::Rename {
                name: name.trim().to_string(),
                was: None,
            },
        ),
        GroupsHereWriteReq::Dissolve { id } => (id, owed::Owe::Dissolve),
        GroupsHereWriteReq::Nest { .. }
        | GroupsHereWriteReq::Place { .. }
        | GroupsHereWriteReq::Dismiss { .. } => return,
    };
    // 本机那一片当场写：没写成照实回给界面，不记欠（欠的总是别的台）。
    let missed: Vec<Machine> = missed
        .iter()
        .map(|m| m.origin.clone())
        .filter(|m| !m.is_local())
        .collect();
    owed::note(owed, id, &fanned.sent, &missed, what, |m| {
        fanned.held.get(m).copied()
    });
}

/// `nest` 发完 ⇒ 没送到的别的台各欠一句（`was` ＝ 那一片那一组的父组计数）；发到了的那几台同一组先欠的消掉。
pub(crate) fn owe_nest(owed: &mut owed::Owed, id: &str, fanned: &Fanned, missed: &[GroupMissed]) {
    let missed: Vec<Machine> = missed
        .iter()
        .map(|m| m.origin.clone())
        .filter(|m| !m.is_local())
        .collect();
    owed::note_nest(owed, id, &fanned.sent, &missed, &fanned.chain, |m| {
        fanned.held_rev.get(m).copied()
    });
}

/// `bar_move` · `dismiss` 按台发完 ⇒ 没送到的那几台各条各欠一句（摆放照欠下时那一片那一条的 rank 判）。
pub(crate) fn owe_spread(owed: &mut owed::Owed, sp: &Spread) {
    owed::note_bar(owed, &sp.landed, &sp.owed, |m, sid| {
        sp.ranks
            .get(&(m.clone(), sid.to_string()))
            .cloned()
            .flatten()
    });
}

/// 格目录的样本（`faces/cells_catalog.rs`）：真合（[`merge`]）出来的一份 —— 名字取自这一问答的那片 · 上次那片各一组，
/// 各组组头都有计数、一组套在另一组底下；那台这一问的结局四种各一台。可缺的格都填上、列表都不空；
/// 组员 · 固定 · 栏上那一张脸是冷读来的、不带号（同真合的来路），照实留空。
pub fn specimen() -> GroupsRead {
    let w = |v: &str| Words(v.to_string());
    let rec = |id: &str| HereGroup {
        id: id.to_string(),
        name: format!("n-{id}"),
        made: 1,
        named: 2,
        name_rev: 1,
        ..Default::default()
    };
    let member = |sid: &str, groups: &[&str], activity| HereMember {
        sid: sid.to_string(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned: true,
        face: <SessionFace as crate::wire::SessionFaceExt>::of(crate::wire::Life::Live {
            activity: Some(activity),
            host: None,
        }),
        facts: MemberFacts {
            title: w("t"),
            cwd: Some("/w".to_string()),
            record: Some("/w/s".to_string()),
            account: Some("a".to_string()),
            bg: false,
            at: Some(1),
        },
        rank: Some("V".to_string()),
        started: Some(1),
        bar: true,
    };
    let now = GroupsHere {
        // g3 套在 g1 底下（`parent` · 别的组的 `into` 才有值）。
        groups: vec![
            rec("g1"),
            HereGroup {
                parent: Some("g1".to_string()),
                parented: 2,
                parent_rev: 1,
                ..rec("g3")
            },
            hidden_rec(),
        ],
        members: vec![
            member("s1", &["g1"], crate::agents::SessionActivity::NeedsYou),
            member("s5", &["g3"], crate::agents::SessionActivity::Working),
            // 同在 g2 与隐藏组 ⇒ 只算在隐藏组（隐藏优先）；g2 的组头计数靠 s4。
            member(
                "s2",
                &["g2", HIDDEN_GROUP],
                crate::agents::SessionActivity::Working,
            ),
            member("s4", &["g2"], crate::agents::SessionActivity::Working),
        ],
    };
    // 上次所知那片的组员画成看不见那一张（灰的那几格 `can.*.why` 才露得出来）。
    let before = GroupsHere {
        groups: vec![rec("g2")],
        members: vec![member(
            "s3",
            &["g2"],
            crate::agents::SessionActivity::Working,
        )],
    };
    let at = |m: &str| GroupsMachine {
        origin: Machine::named(m),
        read: Read::Unread,
    };
    merge(
        &[
            (Machine::named("a"), Half::Now(now)),
            (
                Machine::named("b"),
                Half::Before {
                    here: before,
                    at: w("t"),
                    offline: w("o"),
                },
            ),
        ],
        vec![
            GroupsMachine {
                read: Read::Ok {
                    notice: Some("n".to_string()),
                },
                ..at("a")
            },
            GroupsMachine {
                read: Read::Stale {
                    why: "w".to_string(),
                    at: w("t"),
                },
                ..at("b")
            },
            GroupsMachine {
                read: Read::Failed {
                    why: "w".to_string(),
                },
                ..at("c")
            },
            at("d"),
        ],
    )
}

// ───────────────────────── 写：groups-write ─────────────────────────

/// 组名至多几个字（同 `face_core` 起默认名时截的那个数）。
pub(crate) use face_core::groups::NAME_MAX;

/// `groups-write` 的入参（进出组不在这里：成员只经 `sessions-batch move` 写，每台调 [`move_at`]）。
/// - `make`：起一个新组的 id 与时刻，不写盘（一个组员都没有的组不住任何一台）；回的那一份随第一位组员进组抄进它那一台。`make_for {items}` 同它，名字由后端照那几条起。
/// - `rename` · `dissolve`：只带组 id。收到的那台先问各台 `groups-here`，发给有这组（记录或有会话指着）的那几片（[`send_with`]）；
///   解散在那一片摘掉每条会话身上的那一组。隐藏组（[`HIDDEN_GROUP`]）常驻 ⇒ `bad_args`。
///   发给各片的那一问是另一条命令 `groups-here-write`（[`GroupsHereWriteCmd`]：只写那一片、不记欠）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroupsWriteReq {
    Make {
        name: String,
    },
    /// 给这几条起一个新组、名字由后端起：本机问各台、合好，照 `face_core::bar::name_for` 起名（[`make_with`]）；同 `make` 只铸、不写盘。
    MakeFor {
        items: Vec<SessionItem>,
    },
    Rename {
        id: String,
        name: String,
    },
    Dissolve {
        id: String,
    },
    /// 把那一组（连子组）嵌进 `into`（缺 ⇒ 移到顶层）。
    Nest {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        into: Option<String>,
    },
    /// 会话栏上的一次拖动（意图：拖什么 · 放到哪；落点算术在 `face_core::bar::plan`）。
    BarMove {
        what: BarWhat,
        to: BarTo,
    },
    /// 在栏上关掉那几条。
    Dismiss {
        items: Vec<SessionItem>,
    },
}

/// 一台没写成或说不清：哪台 · 说不清没有 · 为什么（那台这一问说的那一句）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct GroupMissed {
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub(crate) origin: Machine,
    /// 写那一问写出去之后断（码 `unsure`）⇒ 真：那台做没做说不清，不说成没送到；两样都照样记欠（改名 · 解散再发无害）。
    pub(crate) unsure: bool,
    pub(crate) why: String,
}

/// `groups-write` 的回包：起好的那一组 · 发给各片的结局（没送到的那几台，照问的先后）＋ 撤销那几问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum GroupsWritten {
    Made(HereGroup),
    Sent {
        id: String,
        missed: Vec<GroupMissed>,
        /// 撤销交的那几问（解散：各片摘掉的那几条用那一片原来的记录进回去，同一个 id；原样交回本机 `sessions-batch`）；改名 ⇒ 空。
        undo: Vec<SessionsBatchReq>,
        /// 撤销要再交回本机 `groups-write` 的那几问（嵌套：嵌回原来的父组）；别的 ⇒ 空。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<Vec<GroupsWriteReq>>")
        )]
        regroup: Vec<GroupsWriteReq>,
    },
    /// 栏上拖动 · 关掉：没送到的那几台 ＋ 这一趟起的新组（落在一条上起组 ⇒ 有，界面照它开名字框）。
    Placed {
        missed: Vec<GroupMissed>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        made: Option<HereGroup>,
    },
}

codes! {
    /// `groups-write` 的码（同注解那几条：读不懂拒写 · 写不下去 · 推不出家）。
    pub enum GroupsWriteErr {
        Unreadable = "annotations_unreadable",
        IoFailed = "io_failed",
        NoAnnotations = "no_annotations",
    }
}

fn write_err(e: AnnotationErr) -> GroupsWriteErr {
    match e {
        AnnotationErr::BadArgs(s) => GroupsWriteErr::BadArgs(s),
        AnnotationErr::Unreadable(s) => GroupsWriteErr::Unreadable(s),
        AnnotationErr::IoFailed(s) => GroupsWriteErr::IoFailed(s),
        AnnotationErr::NoAnnotations(s) => GroupsWriteErr::NoAnnotations(s),
    }
}

/// 名字：去掉首尾空白，空 · 超过 [`NAME_MAX`] 个字 · 带控制字符 ⇒ `bad_args`。
fn checked_name(name: &str) -> Result<String, AnnotationErr> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > NAME_MAX || n.chars().any(char::is_control) {
        return Err(AnnotationErr::BadArgs(
            crate::common::contract::malformed_said(&format!(
                "a group name must be 1..={NAME_MAX} characters on one line"
            )),
        ));
    }
    Ok(n.to_string())
}

/// 新组的 id：进程随机种子 ＋ 进程内计数 ＋ 此刻，不可猜、不重。
fn new_id(now: i64) -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(SEQ.fetch_add(1, Ordering::Relaxed));
    h.write_i64(now);
    h.write_u32(std::process::id());
    format!("g{:016x}", h.finish())
}

fn group_id(id: &str) -> Result<String, AnnotationErr> {
    notes::checked_group_id(id)
        .map(str::to_string)
        .map_err(AnnotationErr::BadArgs)
}

/// 改名 · 解散的那一组：隐藏组常驻 ⇒ `bad_args`。
fn user_group_id(id: &str) -> Result<String, AnnotationErr> {
    let id = group_id(id)?;
    if id == HIDDEN_GROUP {
        return Err(AnnotationErr::BadArgs(
            crate::common::contract::malformed_said(
                "the hidden group is always there: it cannot be renamed or dissolved",
            ),
        ));
    }
    Ok(id)
}

/// 这一片里一条会话进出组真动了什么（撤销就是反过来的那一次 [`move_at`]，只撤真动了的那一半）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Moved {
    /// 真进了的那一组（原本不在）。
    pub joined: Option<String>,
    /// 真出了的那一组（原本在；带记录，撤销时照它抄回去）。
    pub left: Option<HereGroup>,
    /// 进隐藏组时顺手取消了固定（撤销时固定回来）。
    pub unpinned: bool,
    /// 动完之后还固定着（出隐藏组的撤销是再进隐藏组、会取消固定 ⇒ 撤销那几问里要带回固定）。
    pub pinned: bool,
}

impl Moved {
    /// 什么都没动。
    pub fn nothing(&self) -> bool {
        self.joined.is_none() && self.left.is_none()
    }
}

/// 只写这一台：一条会话出 `leave`、进 `join`（`sessions-batch move` 每台调它；「现在」由调用方给）。
/// `ruled` ＝ 除了单条那一格、规则判它隐不隐藏（进出隐藏组只写最少的那一格要它）。
pub fn move_at(
    own: &crate::platform::fs::Own,
    sid: &str,
    join: Option<HereGroup>,
    leave: Option<String>,
    ruled: bool,
    now: i64,
) -> Result<Moved, GroupsWriteErr> {
    notes::edit_slice_at(own, now, |table, book| {
        move_here(table, book, sid, join, leave, ruled)
    })
    .map_err(write_err)
}

/// 这一片里一条会话出 `leave`、进 `join`（见 [`move_at`]）。
/// - 普通组：进组带整份记录抄进这一片（这一片已有 ⇒ 名字 · 父组各照（计数, 时刻）取新的那份）；出组后这一片没人指着的那一组
///   （连不再是谁祖先的）由写回前那一次收组本摘掉。
/// - 隐藏组：组员是判出来的，只写单条那一格、写最少的：进 ⇒ 规则判隐藏摘掉、不然写 `on`；出 ⇒ 规则判隐藏写 `off`、不然摘掉。
///   进隐藏时同一次写里取消固定。
fn move_here(
    table: &mut Table,
    book: &mut Book,
    sid: &str,
    join: Option<HereGroup>,
    leave: Option<String>,
    ruled: bool,
) -> Result<Moved, AnnotationErr> {
    use cmd_wire::sessions::session::Hide;
    let sid = notes::checked_sid(sid)?.to_string();
    let join = join
        .map(|g| {
            let id = group_id(&g.id)?;
            if id == HIDDEN_GROUP {
                return Ok::<_, AnnotationErr>(hidden_rec());
            }
            Ok(HereGroup {
                id,
                name: checked_name(&g.name)?,
                ..g
            })
        })
        .transpose()?;
    let leave = leave.as_deref().map(group_id).transpose()?;
    if let (Some(j), Some(l)) = (&join, &leave) {
        if j.id == *l {
            return Err(AnnotationErr::BadArgs(
                crate::common::contract::malformed_said("`join` and `leave` name the same group"),
            ));
        }
    }
    let mut moved = Moved::default();
    let had = table.contains_key(&sid);
    let entry = table.entry(sid.clone()).or_default();
    let hidden_now = super::session_hidden::with_own(entry.hide, ruled);
    if let Some(id) = &leave {
        if id == HIDDEN_GROUP {
            if hidden_now {
                entry.hide = ruled.then_some(Hide::Off);
                moved.left = Some(hidden_rec());
            }
        } else if entry.groups.contains(id) {
            entry.groups.retain(|g| g != id);
            moved.left = Some(match book.get(id) {
                Some(r) => here_group(id, r),
                // 这一片没有那一组的记录（只有组员指着它）：撤销照 id 进回去，名字照不知道那一句。
                None => HereGroup {
                    id: id.clone(),
                    name: copy_core::copy_text("beGroups.name.unknown", &[]),
                    ..Default::default()
                },
            });
        }
    }
    if let Some(g) = &join {
        if g.id == HIDDEN_GROUP {
            if !hidden_now {
                entry.hide = (!ruled).then_some(Hide::On);
                moved.joined = Some(g.id.clone());
                moved.unpinned = std::mem::take(&mut entry.pinned);
            }
        } else if !entry.groups.contains(&g.id) {
            entry.groups.push(g.id.clone());
            moved.joined = Some(g.id.clone());
        }
    }
    moved.pinned = entry.pinned;
    if !had && *entry == cmd_wire::sessions::history::listing::Entry::default() {
        table.remove(&sid);
    }
    if let Some(g) = join.filter(|g| g.id != HIDDEN_GROUP) {
        absorb(book, &g);
    }
    // 出组后这一片没人指着的那一组（连不再是谁祖先的）由写回前那一次收组本摘掉（`history_annotations::edit_slice_at`）。
    Ok(moved)
}

/// 这一片改名：有那一组 ⇒ 换名字、`named` 记成此刻（不早于这一片原来那份，这一片里新改的总算最新）；没有 ⇒ 不动。
fn rename_here(book: &mut Book, id: &str, name: &str, now: i64) {
    if let Some(r) = book.get_mut(id) {
        r.name = Named {
            name: name.to_string(),
            named: now.max(r.name.named + 1),
            name_rev: r.name.name_rev + 1,
        };
    }
}

/// 一组的父组设成 `parent`（这一片有它的记录才动）：计数 ＋1，时刻记此刻（不早于原来的 ＋1）。
fn reparent(book: &mut Book, id: &str, parent: Option<String>, now: i64) {
    if let Some(r) = book.get_mut(id) {
        r.parent = parent;
        r.parent_rev += 1;
        r.parented = now.max(r.parented + 1);
    }
}

/// 这一片解散：那一组的记录删掉、每条会话身上的那一组摘掉（会话一条不动）、子组上移到它的父组。
/// 回那一片原来的记录（没记录、只有组员指着 ⇒ 名字照不知道那一句、时刻 0，同 [`move_here`] 出组那一支）与摘掉的那几条（照 sid 排）。
fn dissolve_here(
    table: &mut Table,
    book: &mut Book,
    id: &str,
    now: i64,
) -> (HereGroup, Vec<String>) {
    let rec = match book.remove(id) {
        Some(r) => here_group(id, &r),
        None => HereGroup {
            id: id.to_string(),
            name: copy_core::copy_text("beGroups.name.unknown", &[]),
            ..Default::default()
        },
    };
    // 子组上移一层：父指针指着它的改指它的父组。
    let kids: Vec<String> = book
        .iter()
        .filter(|(_, g)| g.parent.as_deref() == Some(id))
        .map(|(k, _)| k.clone())
        .collect();
    for k in kids {
        reparent(book, &k, rec.parent.clone(), now);
    }
    let mut off = Vec::new();
    for (sid, e) in table.iter_mut() {
        if e.groups.iter().any(|g| g == id) {
            e.groups.retain(|g| g != id);
            off.push(sid.clone());
        }
    }
    (rec, off)
}

/// 撤销那几问里添一项：同一问（同一份记录进回去）的并进去，照第一次出现的先后；一问满了 [`MAX_BATCH`] 个另起一问
/// （撤销原样交回 `sessions-batch`，一问超上限就被拒）。解散 · `sessions-batch` 攒撤销都经这一处。
pub fn undo_push(undo: &mut Vec<SessionsBatchReq>, op: SessionsOp, it: SessionItem) {
    match undo
        .iter_mut()
        .find(|q| q.op == op && q.items.len() < MAX_BATCH)
    {
        Some(q) => q.items.push(it),
        None => undo.push(SessionsBatchReq {
            op,
            items: vec![it],
            client: None,
        }),
    }
}

/// 只写这一台的那几样（`make` · 这一片的 `rename` · `dissolve`）：「现在」由调用方给。
pub fn write_at(
    own: &crate::platform::fs::Own,
    req: GroupsWriteReq,
    now: i64,
) -> Result<GroupsWritten, GroupsWriteErr> {
    let (id, here) =
        match req {
            GroupsWriteReq::Make { name } => {
                let name = checked_name(&name).map_err(write_err)?;
                return Ok(minted(name, now));
            }
            GroupsWriteReq::Rename { id, name } => {
                (id.clone(), GroupsHereWriteReq::Rename { id, name })
            }
            GroupsWriteReq::Dissolve { id } => (id.clone(), GroupsHereWriteReq::Dissolve { id }),
            // 嵌套 · 拖动 · 关掉 · 由后端起名的建组要先看各片合好的那一份 ⇒ 只走扇出那一路（`groups-write`）。
            GroupsWriteReq::Nest { .. }
            | GroupsWriteReq::BarMove { .. }
            | GroupsWriteReq::Dismiss { .. }
            | GroupsWriteReq::MakeFor { .. } => return Err(GroupsWriteErr::BadArgs(
                crate::common::contract::malformed_said(
                    "nest · bar_move · dismiss · make_for go through the fan-out of `groups-write`",
                ),
            )),
        };
    let GroupsHereWritten { undo, .. } = here_write_at(own, here, now)?;
    Ok(GroupsWritten::Sent {
        id,
        missed: vec![],
        undo,
        regroup: vec![],
    })
}

/// 只写这一片（`groups-here-write` 的本体）：规则判隐不隐藏的那一格都当否（判据 · 不碰隐藏组的调用方）。见 [`here_write_with`]。
pub fn here_write_at(
    own: &crate::platform::fs::Own,
    req: GroupsHereWriteReq,
    now: i64,
) -> Result<GroupsHereWritten, GroupsWriteErr> {
    here_write_with(own, req, now, &|_| false)
}

/// 链上的记录（目标 · 一路往上的祖先）：id 像 · 不是隐藏组 · 名字像，不像 ⇒ `bad_args`。
fn checked_chain(chain: Vec<HereGroup>) -> Result<Vec<HereGroup>, AnnotationErr> {
    chain
        .into_iter()
        .map(|g| {
            let id = user_group_id(&g.id)?;
            Ok(HereGroup {
                id,
                name: checked_name(&g.name)?,
                ..g
            })
        })
        .collect()
}

/// 只写这一片（`groups-here-write` 的本体，目标态：做两遍 ＝ 做一遍）。「现在」由调用方给；`ruled` ＝ 除了单条那一格、规则判这条隐不隐藏（进出隐藏组要它）。
/// - 改名：名字 · 计数 ＋1 · 时刻；交回写后的 `named`（这一片没有那一组的记录 ⇒ 没有）。
/// - 解散：摘掉每条会话身上的那一组、子组上移；交回摘掉的那几条的撤销那几问（这台的会话）。
/// - 嵌套：这一片有那一组的记录 ⇒ 父组设成 `chain[0]`（空 ⇒ 顶层）、计数 ＋1，链上的记录抄进来；交回写后的父组计数。链里有它自己 ⇒ `bad_args`。
/// - 摆放：逐条进出组（同 `sessions-batch move` 那一支）、设 rank（不合 `face_core` 的串规则 ⇒ `bad_args`），链抄进来；进的那一组（隐藏组以外）是 `chain[0]`。
/// - 关掉：记关掉那一刻、取消固定、摘 rank。
pub fn here_write_with(
    own: &crate::platform::fs::Own,
    req: GroupsHereWriteReq,
    now: i64,
    ruled: &dyn Fn(&str) -> bool,
) -> Result<GroupsHereWritten, GroupsWriteErr> {
    let bad = |why: String| GroupsWriteErr::BadArgs(crate::common::contract::malformed_said(&why));
    match req {
        GroupsHereWriteReq::Rename { id, name } => {
            let id = user_group_id(&id).map_err(write_err)?;
            let name = checked_name(&name).map_err(write_err)?;
            notes::edit_slice_at(own, now, |_, book| {
                rename_here(book, &id, &name, now);
                Ok(GroupsHereWritten {
                    named: book.get(&id).map(|r| r.name.named),
                    ..Default::default()
                })
            })
            .map_err(write_err)
        }
        GroupsHereWriteReq::Nest { id, chain } => {
            let id = user_group_id(&id).map_err(write_err)?;
            let chain = checked_chain(chain).map_err(write_err)?;
            if chain.iter().any(|g| g.id == id) {
                return Err(bad(format!("group {id:?} cannot nest inside itself")));
            }
            notes::edit_slice_at(own, now, |_, book| {
                if book.contains_key(&id) {
                    for g in &chain {
                        absorb(book, g);
                    }
                    reparent(book, &id, chain.first().map(|g| g.id.clone()), now);
                }
                Ok(GroupsHereWritten {
                    parent_rev: book.get(&id).map(|r| r.parent_rev),
                    ..Default::default()
                })
            })
            .map_err(write_err)
        }
        GroupsHereWriteReq::Place { items, chain } => {
            let chain = checked_chain(chain).map_err(write_err)?;
            for it in &items {
                notes::checked_sid(&it.sid).map_err(write_err)?;
                if let Some(r) = &it.rank {
                    if !face_core::bar::rank_ok(r) {
                        return Err(bad(format!("not a bar rank: {r:?}")));
                    }
                }
                if let Some(j) = &it.join {
                    if j != HIDDEN_GROUP && chain.first().map(|g| &g.id) != Some(j) {
                        return Err(bad(format!(
                            "joining {j:?} needs its record first in `chain`"
                        )));
                    }
                }
            }
            notes::edit_slice_at(own, now, |table, book| {
                for g in chain.iter().skip(1) {
                    absorb(book, g);
                }
                for it in &items {
                    let join = it.join.as_ref().map(|j| {
                        if j == HIDDEN_GROUP {
                            hidden_rec()
                        } else {
                            chain[0].clone()
                        }
                    });
                    if join.is_some() || it.leave.is_some() {
                        // 规则那一格只有进出隐藏组用得上（现判要扫活会话表）。
                        let hid = [&it.join, &it.leave]
                            .iter()
                            .any(|g| g.as_deref() == Some(HIDDEN_GROUP));
                        let ruled = hid && ruled(&it.sid);
                        move_here(table, book, &it.sid, join, it.leave.clone(), ruled)?;
                    }
                    if let Some(r) = &it.rank {
                        table.entry(it.sid.clone()).or_default().rank = Some(r.clone());
                    }
                }
                Ok(GroupsHereWritten::default())
            })
            .map_err(write_err)
        }
        GroupsHereWriteReq::Dismiss { sids } => {
            for sid in &sids {
                notes::checked_sid(sid).map_err(write_err)?;
            }
            notes::edit_slice_at(own, now, |table, _| {
                for sid in &sids {
                    let e = table.entry(sid.clone()).or_default();
                    e.dismissed = Some(now);
                    e.pinned = false;
                    e.rank = None;
                }
                Ok(GroupsHereWritten::default())
            })
            .map_err(write_err)
        }
        GroupsHereWriteReq::Dissolve { id } => {
            let id = user_group_id(&id).map_err(write_err)?;
            notes::edit_slice_at(own, now, |table, book| {
                let (rec, off) = dissolve_here(table, book, &id, now);
                let mut undo = Vec::new();
                for sid in off {
                    let Ok(sid) = sid.parse() else { continue };
                    let op = SessionsOp::Move {
                        join: Some(rec.clone()),
                        leave: None,
                    };
                    undo_push(
                        &mut undo,
                        op,
                        SessionItem {
                            machine: Machine::local(),
                            sid,
                        },
                    );
                }
                Ok(GroupsHereWritten {
                    undo,
                    ..Default::default()
                })
            })
            .map_err(write_err)
        }
    }
}

/// 一片里有没有这一组：有它的记录，或有子组 · 会话指着它（解散要摘 · 上移、改名 · 嵌套要改的那几片）。
fn holds(here: &GroupsHere, id: &str) -> bool {
    here.groups
        .iter()
        .any(|g| g.id == id || g.parent.as_deref() == Some(id))
        || here
            .members
            .iter()
            .any(|m| m.groups.iter().any(|g| g == id))
}

/// 别的台那一片这一问答了的 · 没答的（带那一句与上次所知那一片）。
pub(crate) type Heard = Vec<(Machine, Result<GroupsHere, (Said, Option<GroupsHere>)>)>;

/// 先问别的台 `groups-here`（只用期限的一半，写那一轮留着另一半）；没答的那台带上它的上次所知（`kept`，缺了从 `disk` 读进来一次）。
async fn probe_others(
    machines: &[Machine],
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
) -> Result<Heard, GroupsWriteErr> {
    let others: Vec<Machine> = machines.iter().filter(|m| !m.is_local()).cloned().collect();
    // 问的那一轮只用期限的一半：哪台卡着也给写那一轮留下另一半。
    let probe_until = until.and_then(|u| {
        crate::platform::child::Until::after(crate::platform::child::Deadline::millis(
            u.left_ms() / 2,
        ))
    });
    let unasked = std::future::ready(Err(Said::from(
        "groups-write: this machine is written, not asked",
    )));
    let heard = crate::dial::remote_ask::ask_each::<GroupsHereCmd, _>(
        &others,
        &crate::wire::typed::NoArgs::default(),
        unasked,
        tz,
        if others.is_empty() {
            until
        } else {
            probe_until
        },
        table,
        remote,
    )
    .await
    .map_err(GroupsWriteErr::BadArgs)?;
    if let Some(disk) = disk {
        let missing = {
            let k = kept.lock();
            heard.iter().any(|(o, r)| r.is_err() && !k.contains_key(o))
        };
        kept.fill_from(disk, missing).await;
    }
    let k = kept.lock();
    Ok(heard
        .into_iter()
        .map(|(o, r)| {
            let r = r.map_err(|s| (s, k.get(&o).map(|(h, _)| h.clone())));
            (o, r)
        })
        .collect())
}

/// 写那一问失败 ⇒ 没送到那一格（写出去之后断 ⇒ 说不清）。
fn missed_of(origin: Machine, s: Said) -> GroupMissed {
    GroupMissed {
        origin,
        unsure: s.code.as_deref() == Some(crate::dial::remote_ask::UNSURE),
        why: s.said,
    }
}

/// `rename` · `dissolve` · `nest` 发给各片（问哪几台 · 本机那一片怎么写 · 可达表 · 对面 · 上次所知由调用方给）：
/// 先核 id 与名字。本机那一片恒写（没有这一组就什么都不动）；别的台先问 `groups-here`（[`probe_others`]），
/// 有这组（[`holds`]）的那几片发 `groups-here-write`（只写那台自己那一片）；没答的那台照上次所知有这组 ⇒ 列进 `missed`，没有 · 从没答过 ⇒ 不发不列。
/// 回回包（没送到的照问的先后；撤销那几问见 [`undo_of`]）＋ 交给记欠的那几样（[`Fanned`]）。
#[expect(
    clippy::too_many_arguments,
    reason = "问哪几台 · 本机那一片怎么写 · 可达表 · 对面 · 期限 · 上次所知 · 盘都由调用方注入（判据换替身），同 read_with"
)]
pub(crate) async fn send_with(
    req: GroupsHereWriteReq,
    machines: &[Machine],
    local: impl FnOnce(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
) -> Result<(GroupsWritten, Fanned), GroupsWriteErr> {
    let fwd = match req {
        GroupsHereWriteReq::Rename { id, name } => {
            let id = user_group_id(&id).map_err(write_err)?;
            let name = checked_name(&name).map_err(write_err)?;
            GroupsHereWriteReq::Rename { id, name }
        }
        GroupsHereWriteReq::Dissolve { id } => {
            let id = user_group_id(&id).map_err(write_err)?;
            GroupsHereWriteReq::Dissolve { id }
        }
        GroupsHereWriteReq::Nest { id, chain } => GroupsHereWriteReq::Nest {
            id: user_group_id(&id).map_err(write_err)?,
            chain: checked_chain(chain).map_err(write_err)?,
        },
        GroupsHereWriteReq::Place { .. } | GroupsHereWriteReq::Dismiss { .. } => {
            return Err(GroupsWriteErr::BadArgs(
                crate::common::contract::malformed_said(
                    "place · dismiss go to each machine apiece",
                ),
            ))
        }
    };
    let heard = probe_others(machines, tz, until, table, remote, kept, disk).await?;
    fan_heard(fwd, heard, machines, local, tz, until, table, remote, kept).await
}

/// [`send_with`] 问过各片之后那一半：照各片（`heard`）定发给谁、发、收结局。
#[expect(
    clippy::too_many_arguments,
    reason = "同 send_with：问过的各片 · 本机那一片怎么写 · 可达表 · 对面 · 期限 · 上次所知都由调用方注入"
)]
async fn fan_heard(
    fwd: GroupsHereWriteReq,
    heard: Heard,
    machines: &[Machine],
    local: impl FnOnce(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
) -> Result<(GroupsWritten, Fanned), GroupsWriteErr> {
    let id = match &fwd {
        GroupsHereWriteReq::Rename { id, .. }
        | GroupsHereWriteReq::Dissolve { id }
        | GroupsHereWriteReq::Nest { id, .. } => id.clone(),
        GroupsHereWriteReq::Place { .. } | GroupsHereWriteReq::Dismiss { .. } => String::new(),
    };
    let mut targets = vec![Machine::local()];
    let mut missed = Vec::new();
    let mut held = BTreeMap::new();
    let mut held_rev = BTreeMap::new();
    let rec_in = |here: &GroupsHere| here.groups.iter().find(|g| g.id == id).cloned();
    for (origin, r) in heard {
        let (here, why) = match r {
            Ok(here) => (Some(here), None),
            Err((s, last)) => (last, Some(s)),
        };
        if let Some(g) = here.as_ref().and_then(rec_in) {
            held.insert(origin.clone(), g.named);
            held_rev.insert(origin.clone(), g.parent_rev);
        }
        let has = here.as_ref().is_some_and(|h| holds(h, &id));
        match why {
            None if has => targets.push(origin),
            None => {}
            Some(s) if has => missed.push(GroupMissed {
                origin,
                unsure: false,
                why: s.said,
            }),
            Some(_) => {}
        }
    }
    let mine = fwd.clone();
    let local = async move {
        local(mine).map_err(|e| {
            use crate::wire::typed::Codes as _;
            e.into_said()
        })
    };
    let got = crate::dial::remote_ask::ask_each::<GroupsHereWriteCmd, _>(
        &targets, &fwd, local, tz, until, table, remote,
    )
    .await
    .map_err(GroupsWriteErr::BadArgs)?;
    let mut sent = Vec::new();
    let mut backs: Vec<(Machine, Vec<SessionsBatchReq>)> = Vec::new();
    for (origin, r) in got {
        match r {
            Err(s) => missed.push(missed_of(origin, s)),
            Ok(w) => {
                backs.push((origin.clone(), w.undo));
                if !origin.is_local() {
                    // 那台写后那一组的 `named` · 父组计数记进上次所知：之后欠它的改名 · 嵌套照它判（不留写之前的那一刻）。
                    if let (GroupsHereWriteReq::Rename { name, .. }, Some(n)) = (&fwd, w.named) {
                        renamed_in(kept, &origin, &id, name, n);
                    }
                    if let (GroupsHereWriteReq::Nest { chain, .. }, Some(n)) = (&fwd, w.parent_rev)
                    {
                        nested_in(kept, &origin, &id, chain.first().map(|g| g.id.clone()), n);
                    }
                    sent.push(origin);
                }
            }
        }
    }
    let order = |m: &Machine| machines.iter().position(|x| x == m);
    missed.sort_by_key(|x| order(&x.origin));
    let undo = undo_of(backs);
    Ok((
        GroupsWritten::Sent {
            id,
            missed,
            undo,
            regroup: Vec::new(),
        },
        Fanned {
            sent,
            held,
            held_rev,
            chain: match &fwd {
                GroupsHereWriteReq::Nest { chain, .. } => chain.clone(),
                _ => Vec::new(),
            },
        },
    ))
}

/// 那台那一片嵌套写成了 ⇒ 上次所知里那台那一组照它改（没记过那台 · 没那一组 ⇒ 不动）。
fn nested_in(kept: &Kept, origin: &Machine, id: &str, parent: Option<String>, rev: u32) {
    if let Some((here, _)) = kept.lock().get_mut(origin) {
        for g in here.groups.iter_mut().filter(|g| g.id == id) {
            g.parent = parent.clone();
            g.parent_rev = rev;
        }
    }
}

/// 本机那一片（现读）＋ 别的台问过的各片 ⇒ 合并要的那几片（没答的照上次所知、标看不见；从没答过 ⇒ 没有）。
fn halves_of(local: GroupsHere, heard: &Heard) -> Vec<(Machine, Half)> {
    let mut out = vec![(Machine::local(), Half::Now(local))];
    for (o, r) in heard {
        let half = match r {
            Ok(h) => Half::Now(h.clone()),
            Err((_, Some(h))) => Half::Before {
                here: h.clone(),
                at: Words(String::new()),
                offline: Words(copy_core::offline(&o.to_string())),
            },
            Err((_, None)) => Half::None,
        };
        out.push((o.clone(), half));
    }
    out
}

/// 嵌套没成那一句（发起那台照合好的那份核的）。
fn nest_refused(r: face_core::groups::NestRefused) -> GroupsWriteErr {
    use face_core::groups::NestRefused as R;
    let why = match r {
        R::Hidden => "the hidden group neither nests nor holds groups",
        R::Unknown => "no slice holds a record of that group",
        R::Cycle => "a group cannot nest inside itself or its own subgroups",
        R::TooDeep => "nesting there would go deeper than the depth limit",
    };
    GroupsWriteErr::BadArgs(crate::common::contract::malformed_said(why))
}

/// 一组（缺 ⇒ 顶层）与它一路往上的祖先的记录，近的在前（照合好的那份；隐藏组 · 没记录的 ⇒ 空）。
fn chain_of(
    records: &BTreeMap<String, HereGroup>,
    groups: &[cmd_wire::sessions::groups::GroupRead],
    start: Option<&str>,
) -> Vec<HereGroup> {
    let mut out = Vec::new();
    let mut at = start.map(str::to_string);
    while let Some(g) = at {
        let Some(rec) = records.get(&g) else { break };
        out.push(rec.clone());
        at = groups
            .iter()
            .find(|x| x.id == g)
            .and_then(|x| x.parent.clone());
    }
    out
}

/// `nest`：问各片、照合好的那份核（`face_core::groups::nest_chain`：环 · 超深 · 隐藏 · 没记录 ⇒ `bad_args`、一片都不写），
/// 再发给有这组的那几片（[`fan_heard`]）。回包带嵌回原父组那一问（`regroup`）。
#[expect(
    clippy::too_many_arguments,
    reason = "同 send_with：本机那一片怎么读 · 怎么写 · 可达表 · 对面 · 期限 · 上次所知 · 盘都由调用方注入"
)]
pub(crate) async fn nest_with(
    id: String,
    into: Option<String>,
    machines: &[Machine],
    local_here: impl FnOnce() -> Result<GroupsHere, Said>,
    local: impl FnOnce(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
) -> Result<(GroupsWritten, Fanned), GroupsWriteErr> {
    let id = group_id(&id).map_err(write_err)?;
    let into = into
        .as_deref()
        .map(group_id)
        .transpose()
        .map_err(write_err)?;
    let heard = probe_others(machines, tz, until, table, remote, kept, disk).await?;
    let mine = local_here().map_err(GroupsWriteErr::IoFailed)?;
    let records = face_core::groups::records(&halves_of(mine, &heard));
    let chain =
        face_core::groups::nest_chain(&records, &id, into.as_deref()).map_err(nest_refused)?;
    let was = records.get(&id).and_then(|g| g.parent.clone());
    let (got, fanned) = fan_heard(
        GroupsHereWriteReq::Nest {
            id: id.clone(),
            chain,
        },
        heard,
        machines,
        local,
        tz,
        until,
        table,
        remote,
        kept,
    )
    .await?;
    let got = match got {
        GroupsWritten::Sent {
            id, missed, undo, ..
        } => GroupsWritten::Sent {
            regroup: vec![GroupsWriteReq::Nest {
                id: id.clone(),
                into: was,
            }],
            id,
            missed,
            undo,
        },
        other => other,
    };
    Ok((got, fanned))
}

/// 整组挪先嵌的那一趟：哪一组 · 发到了 · 没送到的（记欠照 `nest`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Nested {
    pub id: String,
    pub fanned: Fanned,
    pub missed: Vec<GroupMissed>,
}

/// 栏上那一趟按台发完：每台发了哪一问（记欠照它）· 没送到的那几台 · 那几台欠下时那一片里各条的 rank。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Spread {
    pub missed: Vec<GroupMissed>,
    /// 没送到的那几台各欠哪一问（别的台）。
    pub owed: Vec<(Machine, GroupsHereWriteReq)>,
    /// 那几台那一片里各条此刻 · 上次所知的 rank（条件补发照它；那一片没有那一条 ⇒ 不在）。
    pub ranks: BTreeMap<(Machine, String), Option<String>>,
    /// 写成了的那几台（别的台）各写了哪几条：同一台同一条先欠的消掉。
    pub landed: Vec<(Machine, Vec<String>)>,
}

/// 按台各发一问（`groups-here-write`，目标态）：本机那一问同进程写；没答 `groups-here` 的那台不发、列进 `missed`。
#[expect(
    clippy::too_many_arguments,
    reason = "同 send_with：本机那一片怎么写 · 可达表 · 对面 · 期限 · 问过的各片都由调用方注入"
)]
async fn spread(
    asks: Vec<(Machine, GroupsHereWriteReq)>,
    heard: &Heard,
    machines: &[Machine],
    local: impl FnOnce(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
) -> Result<Spread, GroupsWriteErr> {
    let mut out = Spread::default();
    let mut go = Vec::new();
    for (m, q) in asks {
        let answer = heard.iter().find(|(o, _)| *o == m).map(|(_, r)| r);
        let slice = match answer {
            Some(Ok(h)) => Some(h),
            Some(Err((_, last))) => last.as_ref(),
            None => None,
        };
        if let (Some(h), GroupsHereWriteReq::Place { items, .. }) = (slice, &q) {
            for it in items {
                if let Some(mm) = h.members.iter().find(|x| x.sid == it.sid) {
                    out.ranks
                        .insert((m.clone(), it.sid.clone()), mm.rank.clone());
                }
            }
        }
        match answer {
            Some(Err((s, _))) => {
                out.missed.push(GroupMissed {
                    origin: m.clone(),
                    unsure: false,
                    why: s.said.clone(),
                });
                out.owed.push((m, q));
            }
            _ => go.push((m, q)),
        }
    }
    let local_q = go
        .iter()
        .find(|(m, _)| m.is_local())
        .map(|(_, q)| q.clone());
    let mine = async move {
        match local_q {
            Some(q) => local(q).map_err(|e| {
                use crate::wire::typed::Codes as _;
                e.into_said()
            }),
            None => Err(Said::from("groups-write: nothing for this machine")),
        }
    };
    let asked: Vec<(Machine, &GroupsHereWriteReq)> =
        go.iter().map(|(m, q)| (m.clone(), q)).collect();
    let got = crate::dial::remote_ask::ask_apiece::<GroupsHereWriteCmd, _, _, _>(
        asked,
        |_| mine,
        tz,
        until,
        table,
        remote,
    )
    .await
    .map_err(GroupsWriteErr::BadArgs)?;
    for (origin, r) in got {
        let q = go.iter().find(|(m, _)| *m == origin).map(|(_, q)| q);
        match r {
            Err(s) => {
                if let (false, Some(q)) = (origin.is_local(), q) {
                    out.owed.push((origin.clone(), q.clone()));
                }
                out.missed.push(missed_of(origin, s));
            }
            Ok(_) if !origin.is_local() => {
                let sids = match q {
                    Some(GroupsHereWriteReq::Place { items, .. }) => {
                        items.iter().map(|p| p.sid.clone()).collect()
                    }
                    Some(GroupsHereWriteReq::Dismiss { sids }) => sids.clone(),
                    _ => Vec::new(),
                };
                out.landed.push((origin, sids));
            }
            Ok(_) => {}
        }
    }
    let order = |m: &Machine| machines.iter().position(|x| x == m);
    out.missed.sort_by_key(|x| order(&x.origin));
    Ok(out)
}

/// `bar_move`：问各片、合成栏、交 `face_core::bar::plan` 算各条要写的那一笔；起新组 ⇒ 在这里铸 id；整组挪 ⇒ 先嵌（[`fan_heard`]）；
/// 再按台下 `groups-here-write place`（[`spread`]）。拖不成 ⇒ `bad_args`、一片都不写。
#[expect(
    clippy::too_many_arguments,
    reason = "同 send_with：意图 · 问哪几台 · 本机那一片怎么读 · 怎么写 · 可达表 · 对面 · 期限 · 上次所知 · 盘 · 此刻都由调用方注入"
)]
pub(crate) async fn bar_move_with(
    what: BarWhat,
    to: BarTo,
    machines: &[Machine],
    local_here: impl FnOnce() -> Result<GroupsHere, Said>,
    local: impl Fn(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send + Sync,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
    now: i64,
) -> Result<(GroupsWritten, Spread, Option<Nested>), GroupsWriteErr> {
    use face_core::bar::{self, Join, PlanRefused};
    let heard = probe_others(machines, tz, until, table, remote, kept, disk).await?;
    let mine = local_here().map_err(GroupsWriteErr::IoFailed)?;
    let halves = halves_of(mine, &heard);
    let read = merge(&halves, Vec::new());
    let records = face_core::groups::records(&halves);
    let plan = bar::plan(&read, &what, &to).map_err(|r| match r {
        PlanRefused::Nest(n) => nest_refused(n),
        PlanRefused::Hidden => nest_refused(face_core::groups::NestRefused::Hidden),
        PlanRefused::NotOnBar => GroupsWriteErr::BadArgs(crate::common::contract::malformed_said(
            "that is not on the bar",
        )),
        PlanRefused::Itself => GroupsWriteErr::BadArgs(crate::common::contract::malformed_said(
            "a drop onto what is being dragged",
        )),
    })?;
    // 进的那一组哪片都没有记录（只有组员指着）⇒ 抄不出链，各台写那一问必定被拒：这里就拒，一片都不写。
    let unknown = plan.moves.iter().any(|m| {
        matches!(&m.join, Some(Join::Group(g)) if g != HIDDEN_GROUP && !records.contains_key(g))
    });
    if unknown {
        return Err(nest_refused(face_core::groups::NestRefused::Unknown));
    }
    let mut missed = Vec::new();
    let mut nested = None;
    if let Some((gid, into)) = &plan.nest {
        let chain =
            face_core::groups::nest_chain(&records, gid, into.as_deref()).map_err(nest_refused)?;
        let (got, fanned) = fan_heard(
            GroupsHereWriteReq::Nest {
                id: gid.clone(),
                chain,
            },
            heard.clone(),
            machines,
            &local,
            tz,
            until,
            table,
            remote,
            kept,
        )
        .await?;
        if let GroupsWritten::Sent { missed: m, .. } = got {
            missed.extend(m.iter().cloned());
            nested = Some(Nested {
                id: gid.clone(),
                fanned,
                missed: m,
            });
        }
    }
    let made = plan.found.as_ref().map(|f| {
        let parented = if f.parent.is_some() { now } else { 0 };
        HereGroup {
            id: new_id(now),
            name: f.name.clone(),
            made: now,
            named: now,
            parent: f.parent.clone(),
            parented,
            parent_rev: u32::from(f.parent.is_some()),
            ..Default::default()
        }
    });
    // 进的那一组的链（同一趟拖进的都是同一组）。
    let target = plan.moves.iter().find_map(|m| m.join.clone());
    let chain = match (&target, &made) {
        (Some(Join::Found), Some(g)) => {
            let mut c = vec![g.clone()];
            c.extend(chain_of(&records, &read.groups, g.parent.as_deref()));
            c
        }
        (Some(Join::Group(g)), _) => chain_of(&records, &read.groups, Some(g)),
        _ => Vec::new(),
    };
    let mut by: BTreeMap<Machine, Vec<Placed>> = BTreeMap::new();
    for m in &plan.moves {
        by.entry(m.origin.clone()).or_default().push(Placed {
            sid: m.sid.clone(),
            rank: m.rank.clone(),
            join: m.join.as_ref().map(|j| match (j, &made) {
                (Join::Group(g), _) => g.clone(),
                (Join::Found, Some(g)) => g.id.clone(),
                (Join::Found, None) => String::new(),
            }),
            leave: m.leave.clone(),
        });
    }
    let asks: Vec<(Machine, GroupsHereWriteReq)> = by
        .into_iter()
        .map(|(m, items)| {
            let needs = items
                .iter()
                .any(|p| p.join.as_deref().is_some_and(|j| j != HIDDEN_GROUP));
            let chain = if needs { chain.clone() } else { Vec::new() };
            (m, GroupsHereWriteReq::Place { items, chain })
        })
        .collect();
    let mut sp = spread(asks, &heard, machines, &local, tz, until, table, remote).await?;
    missed.append(&mut sp.missed);
    let order = |m: &Machine| machines.iter().position(|x| x == m);
    missed.sort_by_key(|x| order(&x.origin));
    sp.missed = missed.clone();
    Ok((GroupsWritten::Placed { missed, made }, sp, nested))
}

/// 铸一个新组：id 与时刻（不写盘：一个组员都没有的组不住任何一台）。
fn minted(name: String, now: i64) -> GroupsWritten {
    GroupsWritten::Made(HereGroup {
        id: new_id(now),
        name,
        made: now,
        named: now,
        ..Default::default()
    })
}

/// `make`：给了名字 ⇒ 照它铸；没给 ⇒ 问各片、合成栏，照 `face_core::bar::name_for` 给 `items` 那几条起名再铸（只铸、不写盘）。
#[expect(
    clippy::too_many_arguments,
    reason = "同 bar_move_with：名字 · 给哪几条 · 问哪几台 · 本机那一片怎么读 · 可达表 · 对面 · 期限 · 上次所知 · 盘 · 此刻都由调用方注入"
)]
pub(crate) async fn make_with(
    name: Option<String>,
    items: Vec<SessionItem>,
    machines: &[Machine],
    local_here: impl FnOnce() -> Result<GroupsHere, Said>,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
    kept: &Kept,
    disk: Option<&Own>,
    now: i64,
) -> Result<GroupsWritten, GroupsWriteErr> {
    let name = match name {
        Some(n) => n,
        None => {
            let heard = probe_others(machines, tz, until, table, remote, kept, disk).await?;
            let mine = local_here().map_err(GroupsWriteErr::IoFailed)?;
            let read = merge(&halves_of(mine, &heard), Vec::new());
            face_core::bar::name_for(&read, &items)
        }
    };
    let name = checked_name(&name).map_err(write_err)?;
    Ok(minted(name, now))
}

/// `dismiss`：按台下 `groups-here-write dismiss`（不用先问各片）。
pub(crate) async fn dismiss_with(
    items: Vec<SessionItem>,
    machines: &[Machine],
    local: impl Fn(GroupsHereWriteReq) -> Result<GroupsHereWritten, GroupsWriteErr> + Send + Sync,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn Remote,
) -> Result<(GroupsWritten, Spread), GroupsWriteErr> {
    let mut by: BTreeMap<Machine, Vec<String>> = BTreeMap::new();
    for it in items {
        by.entry(it.machine).or_default().push(it.sid.to_string());
    }
    let asks = by
        .into_iter()
        .map(|(m, sids)| (m, GroupsHereWriteReq::Dismiss { sids }))
        .collect();
    let sp = spread(
        asks,
        &Vec::new(),
        machines,
        &local,
        tz,
        until,
        table,
        remote,
    )
    .await?;
    Ok((
        GroupsWritten::Placed {
            missed: sp.missed.clone(),
            made: None,
        },
        sp,
    ))
}

/// 那台那一片改名写成了（写后那一组的 `named` 是那台报的）⇒ 上次所知里那台那一组照它改（没记过那台 · 没那一组 ⇒ 不动）。
fn renamed_in(kept: &Kept, origin: &Machine, id: &str, name: &str, named: i64) {
    if let Some((here, _)) = kept.lock().get_mut(origin) {
        for g in here.groups.iter_mut().filter(|g| g.id == id) {
            g.name = name.to_string();
            g.named = named;
        }
    }
}

/// 各片答回来的撤销那几问 ⇒ 交回界面的那几问：项换成那台的机器名；只有组员指着、没有记录的那一片（`made` · `named` 都是 0 的那份占位）
/// 换成别的片里 `named` 最新的那份记录（组 id 全局不重，同一组）；同一份记录的并成一问。
fn undo_of(backs: Vec<(Machine, Vec<SessionsBatchReq>)>) -> Vec<SessionsBatchReq> {
    let rec_of = |q: &SessionsBatchReq| match &q.op {
        SessionsOp::Move { join: Some(g), .. } => Some(g.clone()),
        _ => None,
    };
    let placeholder = |g: &HereGroup| g.made == 0 && g.named == 0;
    let best = backs
        .iter()
        .flat_map(|(_, qs)| qs.iter().filter_map(rec_of))
        .filter(|g| !placeholder(g))
        .max_by_key(|g| g.named);
    let mut undo: Vec<SessionsBatchReq> = Vec::new();
    for (origin, qs) in backs {
        for q in qs {
            let op = match (&q.op, &best) {
                (
                    SessionsOp::Move {
                        join: Some(g),
                        leave,
                    },
                    Some(b),
                ) if placeholder(g) => SessionsOp::Move {
                    join: Some(b.clone()),
                    leave: leave.clone(),
                },
                _ => q.op.clone(),
            };
            for it in q.items {
                let item = SessionItem {
                    machine: origin.clone(),
                    sid: it.sid,
                };
                undo_push(&mut undo, op.clone(), item);
            }
        }
    }
    undo
}

/// `groups-write`：起组（只铸 id）· 改名 · 解散 · 嵌套（发给各片）· 栏上拖动 · 关掉（按台发）。
pub struct GroupsWriteCmd;

impl Command for GroupsWriteCmd {
    const NAME: &'static str = "groups-write";
    type Req = GroupsWriteReq;
    type Reply = GroupsWritten;
    type Err = GroupsWriteErr;
}

impl crate::wire::typed::Handle for GroupsWriteCmd {
    // 没送到的记进待补（这一端独有的 ④）⇒ 本端写句柄。
    type Needs = crate::wire::typed::needs::End;
    fn run(
        req: GroupsWriteReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<GroupsWritten, GroupsWriteErr>> + Send + 'static
    {
        let (cx, end) = cx.split();
        let own = end.own().clone();
        async move {
            let now = crate::common::time::now_ms() as i64;
            let machines = crate::dial::remote_ask::REACH.asked();
            let reach = &crate::dial::remote_ask::REACH;
            let dial = &crate::dial::remote_ask::DialRemote;
            let write = |r: GroupsHereWriteReq| here_write_with(&own, r, now, &ruled_here);
            let fan = match req {
                GroupsWriteReq::MakeFor { items } => {
                    return make_with(
                        None,
                        items,
                        &machines,
                        here_now_said,
                        &cx.tz,
                        cx.until,
                        reach,
                        dial,
                        &KEPT,
                        Some(&own),
                        now,
                    )
                    .await
                }
                GroupsWriteReq::Make { .. } => return write_at(&own, req, now),
                GroupsWriteReq::Rename { id, name } => GroupsHereWriteReq::Rename { id, name },
                GroupsWriteReq::Dissolve { id } => GroupsHereWriteReq::Dissolve { id },
                GroupsWriteReq::Nest { id, into } => {
                    let (got, fanned) = nest_with(
                        id,
                        into,
                        &machines,
                        here_now_said,
                        write,
                        &cx.tz,
                        cx.until,
                        reach,
                        dial,
                        &KEPT,
                        Some(&own),
                    )
                    .await?;
                    if let GroupsWritten::Sent { id, missed, .. } = &got {
                        note_owed(&end, |o| owe_nest(o, id, &fanned, missed));
                    }
                    return Ok(got);
                }
                GroupsWriteReq::BarMove { what, to } => {
                    let (got, sp, nested) = bar_move_with(
                        what,
                        to,
                        &machines,
                        here_now_said,
                        write,
                        &cx.tz,
                        cx.until,
                        reach,
                        dial,
                        &KEPT,
                        Some(&own),
                        now,
                    )
                    .await?;
                    note_owed(&end, |o| {
                        owe_spread(o, &sp);
                        if let Some(n) = &nested {
                            owe_nest(o, &n.id, &n.fanned, &n.missed);
                        }
                    });
                    return Ok(got);
                }
                GroupsWriteReq::Dismiss { items } => {
                    let (got, sp) =
                        dismiss_with(items, &machines, write, &cx.tz, cx.until, reach, dial)
                            .await?;
                    note_owed(&end, |o| owe_spread(o, &sp));
                    return Ok(got);
                }
            };
            let (got, fanned) = send_with(
                fan.clone(),
                &crate::dial::remote_ask::REACH.asked(),
                |r| here_write_at(&own, r, now),
                &cx.tz,
                cx.until,
                &crate::dial::remote_ask::REACH,
                &crate::dial::remote_ask::DialRemote,
                &KEPT,
                Some(&own),
            )
            .await?;
            // 发到了的 · 没送到的别的台记进欠别台的话（那台再答 `groups-here` 时补发）；解散恒记（消掉那一组欠各台的改名）。
            // 记不下照实留一行日志，这一问照答。
            let dissolve = matches!(fan, GroupsHereWriteReq::Dissolve { .. });
            if let GroupsWritten::Sent { missed, .. } = &got {
                if dissolve || !fanned.sent.is_empty() || !missed.is_empty() {
                    if let Err(e) = owed::edit_at(&end, |o| owe(o, &fan, &fanned, missed)) {
                        tracing::warn!(target: "groups", reason = %e.said, "groups-owed not noted");
                    }
                }
            }
            Ok(got)
        }
    }
}

/// `groups-here-write`：改名 · 解散 · 嵌套 · 摆放 · 关掉只写这台那一片（本机后端扇出给各片 · 补发欠那台的都发它）。不记欠、不碰这一端独有的 ④
/// ⇒ 只要写自家状态的句柄，不标只收本端（别台经小中继 · `--resident-call` 转来的照收）。
pub struct GroupsHereWriteCmd;

impl Command for GroupsHereWriteCmd {
    const NAME: &'static str = "groups-here-write";
    type Req = GroupsHereWriteReq;
    type Reply = GroupsHereWritten;
    type Err = GroupsWriteErr;
}

impl crate::wire::typed::Handle for GroupsHereWriteCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: GroupsHereWriteReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<GroupsHereWritten, GroupsWriteErr>> + Send + 'static
    {
        let (_cx, own) = cx.split();
        async move { here_write_with(&own, req, crate::common::time::now_ms() as i64, &ruled_here) }
    }
}

/// 除了单条那一格、规则判这台这条会话隐不隐藏（进出隐藏组只写最少的那一格要它；同 `sessions-batch move` 那一支现判）。
fn ruled_here(sid: &str) -> bool {
    let home = crate::agents::local_homes();
    let table = notes::load_all()
        .and_then(Result::ok)
        .map(|(t, _)| t)
        .unwrap_or_default();
    let live = super::live_table::now(&home);
    let here = super::session_hidden::Here::read_with(&live);
    super::session_hidden::ruled_now(&here, &live.background(), &home, &table, sid)
}

/// 这台那一片（发起那台合栏 · 核嵌套用）：读不成那一句。
fn here_now_said() -> Result<GroupsHere, Said> {
    here_now().map_err(Said::from)
}

/// 记欠别台的话（这一端独有的 ④）：记不下照实留一行日志，这一问照答。
fn note_owed(end: &crate::wire::spec::EndOwn, f: impl FnOnce(&mut owed::Owed)) {
    if let Err(e) = owed::edit_at(end, f) {
        tracing::warn!(target: "groups", reason = %e.said, "groups-owed not noted");
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/history/groups_tests.rs"]
mod tests;
