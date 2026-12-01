//! 组（`history/groups.rs`）的判据。组跟着组员走：每台只存自己有组员的那一片，名字带「几时起的」抄进每一片。
//!
//! | # | 判据 |
//! |---|---|
//! | G1 | ★ B 建 g1 收 C 上的 c 与 E 上的 e；只连 C · D 的 A 读 ⇒ 有 g1、名字是 B 起的、组员只有 c（D 读不到，不冒充看全） |
//! | G2 | 几片的名字不同 ⇒ 取 `named` 最新的那份；建组时刻取最早的；回包里没有哪一台是「家」 |
//! | G3 | 某台这一问没答、之前答过 ⇒ 那一片照旧用、标「上次所知」，那台的组员画成看不见（不冒充在跑），固定的跟着出 |
//! | G4 | 哪一片都没有那一组的记录、只有组员指着它 ⇒ 组照出、名字不知道（叫它的那一句照实说）；谁都没有的组 ⇒ 不出 |
//! | G5 | 问到别的台却没带期限 ⇒ `bad_args`（读 · 发给各片都是） |
//! | G6 | 这台那一片：这一片的组（带 `named`）＋ 带组或固定的会话（各带此刻活不活） |
//! | G7 | `make` 只起 id、不写盘；进组（`move_at`）把记录抄进这一片、这一片已有 ⇒ 名字照 `named` 新的；最后一位出组 ⇒ 这一片的记录删；名字 · id 不对 · 进出同一组 ⇒ 拒、文件不动 |
//! | G8 | 组那一节认不出的键原样留着；读不懂的文件拒写、一个字节不动 |
//! | G9 | 组员 · 固定那一行带着复活要的几格，照那台给的原样过 `groups-read` |
//! | G10 | 这台给的那几格照清单那一行出：改过的标题优先、记录路径 · 号 · 目录照行；清单里没有的照活会话表画样子、标题照注解 |
//! | G11 | 改名 · 解散先问各台 `groups-here`，只发给有这组（记录或有会话指着）的那几片：本机那一片当场写，转给别的台的那一问是 `groups-here-write`、只写那台自己；没答的那台上次所知有这组 ⇒ 列进 `missed`，从没答过 ⇒ 不列；没有那一组的片不动 |
//! | G12 | 解散在那一片摘掉每条会话身上的那一组、记录删掉，会话别的格不动；回包 `undo` 用原记录进回去、项换成那台的机器名，照它做回到同一个 id |
//! | G21 | ★ 只剩隐藏组员的那台（合好的普通组里没有它）改名 · 解散照样写到；解散之后合出来不再有这组、撤销连隐藏的那条一起放回 |
//! | G22 | 上次所知跨重启：本进程里没有那一台、盘上的上次值里有这组、这一问没答 ⇒ 列进 `missed` |
//! | G23 | 扇出那一问 `groups-here-write` 在那台只写那一片（不问别的台 · 不记欠）；`groups-write` 的入参只有 make · rename · dissolve，多一格（旧的 `relayed`）解不开 |
//! | G24 | 只有组员指着、没记录的那一片：撤销用别的片里 `named` 最新的那份记录进回去，不拿占位的那份 |
//! | G25 | 记欠别台的话不记本机 |
//! | G26 | 解散一组组员过一问的上限（`MAX_BATCH`）⇒ 撤销照上限切成几问，每问不过上限、合起来恰好那几条 |
//! | G13 | ★ B 改名时 E 没连上 ⇒ `missed` 有 E、记下待补；E 再答 `groups-here` ⇒ 给 E 补发（只写 E 自己）、E 那一片合出来是新名字、那一条消掉 |
//! | G14 | 补发没送成 ⇒ 那一条留着、合的照那台原样；到期的（那台那一片已没有那一组）不补发也消掉 |
//! | G16 | ★ 每一片都带隐藏组（注解空着也带、不住盘）；组员是这台活着、判为隐藏的那几条，线上那一行 `groups` 带 `hidden`、注解里没有 |
//! | G17 | 隐藏组员只取活会话里判为隐藏的：已结束的 · 不隐藏的不在 |
//! | G18 | 记号随这台活着的隐藏组员变 |
//! | G19 | 隐藏组常驻：改名 · 解散 ⇒ `bad_args`；`groups-write` 不再认 `move` |
//! | G20 | ★ 进出隐藏组只写最少的那一格（2×2）、进隐藏取消固定；四种起点「进 → 撤销」「出 → 撤销」都回原样 |
//! | G27 | ★ 扇出写那一跳写出去之后断 ⇒ `missed` 里那台 `unsure`、照样记欠；常驻不在的那台 `unsure` 为假 |
//! | G30 | ★ 嵌套：问各片、照合好的那份核过，发给有这组的那几片；那一片父指针 · 计数照写、链抄进来；回包带嵌回原父组那一问 |
//! | G31 | 嵌进自己的子树 · 超深 · 隐藏组 ⇒ `bad_args`，一片都不写 |
//! | G32 | ★ 解散有子组的组 ⇒ 子组上移到它的父组（计数 ＋1），会话摘掉那一组 |
//! | G33 | 在不在栏上：活着 ⇒ 在；关掉之后没动过 ⇒ 不在、又动过 ⇒ 在；固定 · 在组里 · 排过位 · 最近结束 ⇒ 在；久远的 ⇒ 不在 |
//! | G34 | 关掉 ⇒ 记这台此刻、取消固定、摘 rank；摆放的 rank 不合串规则 ⇒ `bad_args`、文件不动 |
//! | G35 | ★ 栏上跨台拖动：拖到别台两条之间 ⇒ rank 写在被拖那条自己那台、夹在两条之间；被拖那台没送到 ⇒ `missed`、记欠（带欠下时那条的 rank） |
//! | G36 | ★ 拖动欠着 E：E 再答、那条的 rank 还是欠下时那个 ⇒ 补发一次、合出来照补好的样子、消掉；被别处改过 ⇒ 不补发、消掉 |
//! | G37 | 补发那台照实拒了（`bad_args`）⇒ 那条消掉、不再每一问重发；拖进一个哪片都没记录的组 ⇒ `bad_args`、一片都不写 |
//! | G38 | ★ `make_for {items}`（不给名字的建组）⇒ 问各台、合好，照核心那一处起名：一条 ⇒ 它的目录名；几条不同目录 ⇒「分组 N」接着合好那几组里最大的号；照旧只铸 id、不写盘 |
//! | G15 | ★ 上次所知跨重启：B 答过一次（记进这台的上次值）⇒ 进程新起、B 不答 ⇒ B 那片照盘上出、标上次所知、B 上固定的那条照出；盘上那一份不是这一版的形状 ⇒ 照没记过 |

use super::*;
use crate::dial::remote_ask::test_peers::{until, Peers};
use crate::wire::WireLife;
use cmd_wire::sessions::groups::{GroupKnown, GroupsHereWriteReq, GroupsHereWritten};
use cmd_wire::Machine;
use serde_json::Value;
use std::path::Path;

fn m(name: &str) -> Machine {
    Machine::named(name)
}

fn face(life: WireLife) -> cmd_wire::frame::SessionFace {
    use crate::wire::SessionFaceExt as _;
    cmd_wire::frame::SessionFace::listed(&life, None)
}

/// 复活那几格（占位的值，照真东西的形状）。
fn facts(sid: &str) -> MemberFacts {
    MemberFacts {
        title: format!("标题-{sid}").into(),
        cwd: Some(format!("/w/{sid}")),
        record: Some(format!("/r/{sid}.jsonl")),
        account: Some("work".into()),
        bg: false,
        at: Some(42),
    }
}

fn member(sid: &str, groups: &[&str], pinned: bool, life: WireLife) -> HereMember {
    HereMember {
        sid: sid.into(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned,
        face: face(life),
        facts: facts(sid),
        rank: None,
        started: None,
        bar: false,
    }
}

fn running() -> WireLife {
    WireLife::Live {
        activity: Some(crate::agents::SessionActivity::Working),
    }
}

fn rec(id: &str, name: &str, made: i64, named: i64) -> HereGroup {
    HereGroup {
        id: id.into(),
        name: name.into(),
        made,
        named,
        ..Default::default()
    }
}

/// 一片：这几组 ＋ 这几条组员。
fn slice(groups: Vec<HereGroup>, members: Vec<HereMember>) -> GroupsHere {
    GroupsHere { groups, members }
}

fn wire(h: &GroupsHere) -> String {
    serde_json::to_string(h).unwrap()
}

/// 本机那一片是 `local`，别的台照 `peers` 答；问 `machines`（机器表里有 `table` 那几台）。
async fn read_at(
    machines: &[&str],
    local: GroupsHere,
    table: &[&str],
    peers: &Peers,
    kept: &Kept,
    now_ms: i64,
) -> GroupsRead {
    let ms: Vec<Machine> = machines.iter().map(|x| m(x)).collect();
    read_with(
        &ms,
        std::future::ready(Ok(local)),
        &Default::default(),
        until(9_000),
        &Peers::table(table),
        peers,
        kept,
        None,
        now_ms,
        &[],
    )
    .await
    .expect("合得出")
    .0
}

fn machine<'a>(r: &'a GroupsRead, name: &str) -> &'a Read {
    &r.machines
        .iter()
        .find(|x| x.origin.to_string() == name)
        .unwrap_or_else(|| panic!("{name} 那一格"))
        .read
}

/// B 建的 g1「甲」：C 那一片收着 c，E 那一片收着 e（B 自己没有组员 ⇒ 不存）。
fn on_c() -> GroupsHere {
    slice(
        vec![rec("g1", "甲", 5, 5)],
        vec![member("c", &["g1"], false, running())],
    )
}

fn on_e() -> GroupsHere {
    slice(
        vec![rec("g1", "甲", 5, 5)],
        vec![member("e", &["g1"], false, WireLife::Ended { by: None })],
    )
}

#[tokio::test]
async fn g1_a_sees_the_group_through_the_one_slice_it_can_reach() {
    let peers = Peers::new(&[("C", wire(&on_c())), ("E", wire(&on_e()))]);
    let got = read_at(
        &[cmd_wire::LOCAL, "C", "D"],
        GroupsHere::default(),
        &["C", "D"],
        &peers,
        &Kept::default(),
        1_000,
    )
    .await;
    assert_eq!(got.groups.len(), 1, "{got:?}");
    let g = &got.groups[0];
    assert_eq!(g.id, "g1");
    assert_eq!(
        g.name.as_deref(),
        Some("甲"),
        "名字是 B 起的那个（C 那一片抄着）"
    );
    assert_eq!(g.known, GroupKnown::Now);
    let sids: Vec<&str> = g.members.iter().map(|x| x.sid.as_str()).collect();
    assert_eq!(sids, ["c"], "E 不在 A 的表里 ⇒ e 不出，也不经别台转问");
    assert_eq!(g.members[0].origin.to_string(), "C");
    assert_eq!(g.counts.len(), 1, "只数有的那一样");
    assert_eq!(g.counts[0].dot, cmd_wire::frame::SessionDot::Running);
    assert_eq!(
        g.counts[0].text.0,
        copy_core::copy_text("beGroups.count.running", &[("n", "1")]),
        "组头那一句写好了（出口照摆）"
    );
    assert!(matches!(machine(&got, "D"), Read::Failed { .. }));
    let asked: Vec<String> = peers.asked().into_iter().map(|(c, _)| c).collect();
    assert_eq!(asked.len(), 2, "只问 C · D 各一问：{asked:?}");
}

#[tokio::test]
async fn g2_the_newest_name_across_slices_wins_and_nobody_is_home() {
    let c = slice(
        vec![rec("g1", "旧名", 3, 10)],
        vec![member("c", &["g1"], false, WireLife::Ended { by: None })],
    );
    let local = slice(
        vec![rec("g1", "新名", 5, 20)],
        vec![member("a", &["g1"], false, WireLife::Ended { by: None })],
    );
    let got = read_at(
        &["C", cmd_wire::LOCAL],
        local,
        &["C"],
        &Peers::new(&[("C", wire(&c))]),
        &Kept::default(),
        1_000,
    )
    .await;
    let g = &got.groups[0];
    assert_eq!(
        g.name.as_deref(),
        Some("新名"),
        "named 新的那份，不照问的先后"
    );
    assert_eq!(g.named, Some(20));
    assert_eq!(g.made, Some(3), "建组时刻取最早的");
    assert_eq!(g.members.len(), 2);
    let v = serde_json::to_value(g).unwrap();
    assert!(v.get("home").is_none(), "没有哪一台是家：{v}");
}

#[tokio::test]
async fn g3_a_slice_that_answered_before_is_shown_as_last_known() {
    let kept = Kept::default();
    let b = slice(
        vec![rec("g1", "开发", 7, 7)],
        vec![member("s-b", &["g1"], true, running())],
    );
    let _ = read_at(
        &[cmd_wire::LOCAL, "devbox"],
        GroupsHere::default(),
        &["devbox"],
        &Peers::new(&[("devbox", wire(&b))]),
        &kept,
        1_000,
    )
    .await;
    let got = read_at(
        &[cmd_wire::LOCAL, "devbox"],
        GroupsHere::default(),
        &["devbox"],
        &Peers::new(&[]),
        &kept,
        61_000,
    )
    .await;
    let g = &got.groups[0];
    assert_eq!(g.name.as_deref(), Some("开发"), "上次所知的名字");
    assert!(
        matches!(g.known, GroupKnown::Before { .. }),
        "标上次所知：{:?}",
        g.known
    );
    assert!(matches!(machine(&got, "devbox"), Read::Stale { .. }));
    let sb = g
        .members
        .iter()
        .find(|x| x.sid == "s-b")
        .expect("那台的组员不漏");
    assert_eq!(sb.face.dot, cmd_wire::frame::SessionDot::Unknown);
    assert!(g.counts.is_empty(), "看不见的不数");
    assert!(got.pinned.iter().any(|x| x.sid == "s-b"), "固定的跟着出");
}

#[tokio::test]
async fn g4_a_group_only_members_point_at_is_listed_nameless_and_a_group_nobody_holds_is_gone() {
    let local = slice(vec![], vec![member("s-a", &["g1"], false, running())]);
    let empty = wire(&GroupsHere::default());
    let got = read_at(
        &[cmd_wire::LOCAL, "devbox"],
        local,
        &["devbox"],
        &Peers::new(&[("devbox", empty.clone())]),
        &Kept::default(),
        1_000,
    )
    .await;
    let g = &got.groups[0];
    assert_eq!(g.id, "g1");
    assert_eq!(g.name, None);
    assert_eq!(g.named, None);
    assert_eq!(
        g.title.0,
        copy_core::copy_text("beGroups.name.unknown", &[]),
        "名字不知道 ⇒ 照实说不知道，不出空串"
    );
    assert_eq!(g.known, GroupKnown::Unknown);
    assert_eq!(g.members[0].sid, "s-a");
    let none = read_at(
        &[cmd_wire::LOCAL, "devbox"],
        GroupsHere::default(),
        &["devbox"],
        &Peers::new(&[("devbox", empty)]),
        &Kept::default(),
        1_000,
    )
    .await;
    assert!(none.groups.is_empty(), "{none:?}");
}

#[tokio::test]
async fn g5_asking_another_machine_without_a_deadline_is_bad_args() {
    let got = read_with(
        &[m(cmd_wire::LOCAL), m("devbox")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        None,
        &Peers::table(&["devbox"]),
        &Peers::new(&[]),
        &Kept::default(),
        None,
        0,
        &[],
    )
    .await;
    assert!(matches!(got, Err(GroupsReadErr::BadArgs(_))));
    let sent = send_with(
        dissolve("g1"),
        &[m(cmd_wire::LOCAL), m("devbox")],
        |_| panic!("没带期限就不该写"),
        &Default::default(),
        None,
        &Peers::table(&["devbox"]),
        &Peers::new(&[]),
        &Kept::default(),
        None,
    )
    .await;
    assert!(matches!(sent, Err(GroupsWriteErr::BadArgs(_))), "{sent:?}");
}

#[test]
fn g6_this_machines_slice_is_its_groups_and_its_grouped_or_pinned_sessions() {
    let mut t = crate::history::history_annotations::Table::new();
    t.insert(
        "s1".into(),
        cmd_wire::sessions::history::listing::Entry {
            groups: vec!["g1".into()],
            ..Default::default()
        },
    );
    t.insert(
        "s2".into(),
        cmd_wire::sessions::history::listing::Entry {
            pinned: true,
            ..Default::default()
        },
    );
    t.insert(
        "s3".into(),
        cmd_wire::sessions::history::listing::Entry {
            starred: true,
            ..Default::default()
        },
    );
    let mut book = Book::new();
    book.insert(
        "g1".into(),
        GroupRec {
            name: crate::history::history_annotations::Named {
                name: "开发".into(),
                named: 4,
                ..Default::default()
            },
            made: 3,
            ..Default::default()
        },
    );
    let got = here_of(&t, &book, &Default::default(), |sid| {
        let life = if sid == "s1" {
            running()
        } else {
            WireLife::Ended { by: None }
        };
        (face(life), facts(sid))
    });
    assert_eq!(got.groups, vec![rec("g1", "开发", 3, 4), hidden_rec()]);
    let sids: Vec<&str> = got.members.iter().map(|x| x.sid.as_str()).collect();
    assert_eq!(sids, ["s1", "s2"], "只带有组或固定的");
    assert_eq!(got.members[0].face, face(running()), "样子是这台算的");
    assert_eq!(got.members[1].facts, facts("s2"), "复活那几格跟着走");
}

fn own_at(d: &Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_data_at(d)
}

fn write(
    own: &crate::platform::fs::Own,
    op: GroupsWriteReq,
    now: i64,
) -> Result<GroupsWritten, GroupsWriteErr> {
    write_at(own, op, now)
}

/// 改名那一问（发给各片的那一形；界面交的 `groups-write` 同这两格）。
fn rename(id: &str, name: &str) -> GroupsHereWriteReq {
    GroupsHereWriteReq::Rename {
        id: id.into(),
        name: name.into(),
    }
}

fn dissolve(id: &str) -> GroupsHereWriteReq {
    GroupsHereWriteReq::Dissolve { id: id.into() }
}

/// 只写这一片（`groups-here-write` 的本体）。
fn write_here(
    own: &crate::platform::fs::Own,
    op: GroupsHereWriteReq,
    now: i64,
) -> Result<GroupsHereWritten, GroupsWriteErr> {
    here_write_at(own, op, now)
}

/// 一个目录底下（连子目录）每份文件的名字：经 `guard_core::scan_tree!` 那一口，不另写遍历。
fn walkdir_names(d: &Path) -> Vec<std::ffi::OsString> {
    guard_core::scan_tree!(d, &[])
        .into_iter()
        .filter_map(|(p, _)| p.file_name().map(|n| n.to_os_string()))
        .collect()
}

/// 那几台的常驻，各台一份：`groups-here` 答那一片、`groups-write` 答那一份回包（缺 ⇒ 那一问常驻不在）；记下每一问（哪台 · 那一行）。
struct Hosts {
    each: Vec<(String, Option<GroupsHere>, Option<GroupsHereWritten>)>,
    asked: std::sync::Mutex<Vec<(String, Value)>>,
}

impl Hosts {
    fn new(each: Vec<(&str, Option<GroupsHere>, Option<GroupsHereWritten>)>) -> Hosts {
        Hosts {
            each: each
                .into_iter()
                .map(|(h, here, w)| (h.to_string(), here, w))
                .collect(),
            asked: Default::default(),
        }
    }

    /// 发到哪几台的 `groups-write`（哪台 · 那一行）。
    fn writes(&self) -> Vec<(String, Value)> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, l)| l["cmd"] == "groups-here-write")
            .cloned()
            .collect()
    }
}

impl Remote for Hosts {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>>
    {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        _command: String,
        stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, Said>> + Send + 'a>>
    {
        Box::pin(async move {
            let line: Value = serde_json::from_str(stdin.as_deref().unwrap_or("")).unwrap();
            let host = dial["host"].as_str().unwrap_or_default().to_string();
            let write = line["cmd"] == "groups-here-write";
            self.asked.lock().unwrap().push((host.clone(), line));
            let absent = || Said::new(crate::wire::listen::CALL_ABSENT, "absent".to_string());
            let Some((_, here, w)) = self.each.iter().find(|(h, _, _)| *h == host) else {
                return Err(absent());
            };
            if write {
                w.as_ref()
                    .map(|w| serde_json::to_string(w).unwrap())
                    .ok_or_else(absent)
            } else {
                here.as_ref().map(wire).ok_or_else(absent)
            }
        })
    }
}

/// 别的台那一片收下了（`groups-here-write` 的回包）：撤销那几问照给的（`_id` 只为读着知道是哪一组）。
fn took(_id: &str, undo: Vec<cmd_wire::files::batch::SessionsBatchReq>) -> GroupsHereWritten {
    GroupsHereWritten {
        undo,
        ..Default::default()
    }
}

/// 本机那一片照 `own` 写，机器表是 `table`，各台照 `hosts` 答：发一次。
async fn send_on(
    req: GroupsHereWriteReq,
    own: &crate::platform::fs::Own,
    table: &[&str],
    hosts: &Hosts,
    kept: &Kept,
    disk: Option<&crate::platform::fs::Own>,
) -> (GroupsWritten, Fanned) {
    let machines: Vec<Machine> = std::iter::once(m(cmd_wire::LOCAL))
        .chain(table.iter().map(|x| m(x)))
        .collect();
    send_with(
        req,
        &machines,
        |r| here_write_at(own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(table),
        hosts,
        kept,
        disk,
    )
    .await
    .expect("发得出")
}

fn missed_of(w: &GroupsWritten) -> Vec<String> {
    match w {
        GroupsWritten::Sent { missed, .. } => missed.iter().map(|x| x.origin.to_string()).collect(),
        other => panic!("{other:?}"),
    }
}

/// 这台那一片（照盘上的注解与组本；`hidden` ＝ 这台此刻活着的隐藏组员）。
fn here_on(d: &Path, hidden: &[&str]) -> GroupsHere {
    let (t, book) = load(d);
    here_of(&t, &book, &set(hidden), |_| {
        unlisted(None, WireLife::Ended { by: None }, None)
    })
}

fn load(d: &Path) -> (crate::history::history_annotations::Table, Book) {
    crate::history::history_annotations::load_all_at(&d.join("history-metadata.json"))
        .expect("读得动")
}

/// 这一片里一条会话进出组（`sessions-batch move` 每台调的那一份；规则判不隐藏）。
fn go(
    own: &crate::platform::fs::Own,
    sid: &str,
    join: Option<HereGroup>,
    leave: Option<&str>,
    now: i64,
) -> Result<Moved, GroupsWriteErr> {
    move_at(own, sid, join, leave.map(str::to_string), false, now)
}

#[test]
fn g7_make_only_mints_and_move_keeps_the_slice_to_the_groups_with_members_here() {
    let d = test_home::scratch("move");
    let own = own_at(&d);
    let made = match write(
        &own,
        GroupsWriteReq::Make {
            name: "  开发 ".into(),
        },
        5,
    )
    .unwrap()
    {
        GroupsWritten::Made(g) => g,
        other => panic!("{other:?}"),
    };
    assert_eq!(made.name, "开发", "名字去掉首尾空白");
    assert_eq!((made.made, made.named), (5, 5));
    assert!(
        !d.join("history-metadata.json").exists(),
        "一个组员都没有的组不住任何一台"
    );
    go(&own, "s1", Some(made.clone()), None, 6).unwrap();
    go(&own, "s2", Some(made.clone()), None, 6).unwrap();
    let (t, book) = load(&d);
    assert_eq!(book[&made.id].name.name, "开发", "进组把记录抄进这一片");
    assert_eq!(t["s1"].groups, vec![made.id.clone()]);
    assert_eq!(t["s1"].updated_at, 6);
    // 别处改过名的那份更新 ⇒ 这一片照它；更旧的不盖。
    let newer = HereGroup {
        name: "改过".into(),
        named: 9,
        ..made.clone()
    };
    go(&own, "s3", Some(newer), None, 7).unwrap();
    assert_eq!(load(&d).1[&made.id].name.name, "改过");
    go(&own, "s4", Some(made.clone()), None, 8).unwrap();
    assert_eq!(load(&d).1[&made.id].name.name, "改过", "更旧的名字不盖新的");
    for sid in ["s1", "s2", "s3"] {
        go(&own, sid, None, Some(&made.id), 9).unwrap();
        assert!(load(&d).1.contains_key(&made.id), "还有人在 ⇒ 记录留着");
    }
    let out = go(&own, "s4", None, Some(&made.id), 10).unwrap();
    assert_eq!(
        (out.left.map(|g| g.id), out.joined),
        (Some(made.id.clone()), None),
        "撤销照它：出了哪一组（带记录）· 没进哪一组"
    );
    let (t, book) = load(&d);
    assert!(book.is_empty(), "最后一位出组 ⇒ 这一片删掉：{book:?}");
    assert!(t["s4"].groups.is_empty());
    let before = std::fs::read(d.join("history-metadata.json")).unwrap();
    for op in [
        GroupsWriteReq::Make { name: "   ".into() },
        GroupsWriteReq::Make {
            name: "长".repeat(NAME_MAX + 1),
        },
    ] {
        assert!(
            matches!(write(&own, op, 11), Err(GroupsWriteErr::BadArgs(_))),
            "名字不对 ⇒ 拒"
        );
    }
    for (join, leave) in [
        (Some(rec("g 1", "x", 1, 1)), None),
        (Some(rec("g1", " ", 1, 1)), None),
        (None, Some("g/1")),
        (Some(rec("g1", "甲", 1, 1)), Some("g1")),
    ] {
        assert!(
            matches!(
                go(&own, "s1", join, leave, 11),
                Err(GroupsWriteErr::BadArgs(_))
            ),
            "名字 · id 不对 · 进出同一组 ⇒ 拒"
        );
    }
    assert_eq!(
        std::fs::read(d.join("history-metadata.json")).unwrap(),
        before,
        "拒了就不动"
    );
}

#[test]
fn g8_unknown_keys_in_the_groups_section_survive_and_an_unreadable_file_is_never_written() {
    let d = test_home::scratch("keys");
    let p = d.join("history-metadata.json");
    std::fs::write(
        &p,
        r#"{"version":1,"entries":{"s":{"starred":true,"customTitle":null,"groups":["g1"],"updatedAt":1,"x":1}},"groups":{"g1":{"name":"甲","made":1,"named":1,"color":"red"}},"top":2}"#,
    )
    .unwrap();
    let own = own_at(&d);
    write_here(&own, rename("g1", "乙"), 30).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(v["groups"]["g1"]["name"], "乙");
    assert_eq!(v["groups"]["g1"]["named"], 30, "名字记下几时起的");
    assert_eq!(v["groups"]["g1"]["color"], "red", "组里认不出的键留着");
    assert_eq!(v["top"], 2);
    assert_eq!(v["entries"]["s"]["x"], 1, "注解原样");
    assert_eq!(v["entries"]["s"]["updatedAt"], 1, "没变的那条不碰");

    std::fs::write(&p, b"{not json").unwrap();
    let before = std::fs::read(&p).unwrap();
    assert!(go(&own, "s", Some(rec("g2", "丙", 1, 1)), None, 31).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), before);
}

#[tokio::test]
async fn g9_member_rows_carry_what_resurrecting_a_tab_needs() {
    let b = slice(
        vec![rec("g1", "开发", 7, 7)],
        vec![member("s-b", &["g1"], true, WireLife::Ended { by: None })],
    );
    let got = read_at(
        &[cmd_wire::LOCAL, "devbox"],
        GroupsHere::default(),
        &["devbox"],
        &Peers::new(&[("devbox", wire(&b))]),
        &Kept::default(),
        1_000,
    )
    .await;
    let g = &got.groups[0];
    let sb = g.members.iter().find(|x| x.sid == "s-b").expect("组员");
    assert_eq!(sb.facts, facts("s-b"), "照那台给的原样");
    let pin = got
        .pinned
        .iter()
        .find(|x| x.sid == "s-b")
        .expect("固定那一行");
    assert_eq!(pin.facts, facts("s-b"));
    assert_eq!(pin.origin.to_string(), "devbox");
}

fn raw_row(sid: &str, life: Option<WireLife>) -> cmd_wire::sessions::history::listing::RawRow {
    let mut v = serde_json::json!({
        "agent": "claude",
        "sessionId": sid,
        "projectPath": "/w/app",
        "projectName": "app",
        "aiTitle": "修登录",
        "firstUserExcerpt": "第一句",
        "title": "修登录",
        "startedAt": 1,
        "updatedAt": 99,
        "jsonlPath": format!("/r/{sid}.jsonl"),
        "life": null,
        "messageCountApprox": 3,
        "isBg": true,
        "starred": false,
        "customTitle": null,
        "projectDir": "-w-app",
        "group": "claude:/w/app",
        "lastAccount": "work",
    });
    v["life"] = serde_json::to_value(life).unwrap();
    serde_json::from_value(v).expect("清单行的形状")
}

#[test]
fn g10_this_machines_facts_come_from_its_listing_row() {
    let mut t = crate::history::history_annotations::Table::new();
    t.insert(
        "s1".into(),
        cmd_wire::sessions::history::listing::Entry {
            custom_title: Some("改过的".into()),
            groups: vec!["g1".into()],
            ..Default::default()
        },
    );
    let seen = seen_from(
        vec![raw_row("s1", Some(running()))],
        &t,
        &Default::default(),
        &Default::default(),
    );
    let (f, x) = seen.get("s1").expect("清单里那一条");
    assert_eq!(f.dot, cmd_wire::frame::SessionDot::Running);
    assert_eq!(x.title.0, "改过的", "改过的标题优先");
    assert_eq!(x.cwd.as_deref(), Some("/w/app"));
    assert_eq!(x.record.as_deref(), Some("/r/s1.jsonl"));
    assert_eq!(x.account.as_deref(), Some("work"));
    assert!(x.bg);
    assert_eq!(x.at, Some(99));
    let (f, x) = unlisted(t.get("s1"), running(), None);
    assert_eq!(f.dot, cmd_wire::frame::SessionDot::Running, "照活会话表");
    assert_eq!(x.record, None);
    assert_eq!(x.title.0, "改过的", "改过的标题照注解");
    let (_, x) = unlisted(None, WireLife::Ended { by: None }, None);
    assert_eq!(
        x.title.0,
        copy_core::copy_text("history.row.untitled", &[]),
        "没名字照清单那一句"
    );
}

#[tokio::test]
async fn g11_rename_goes_to_the_slices_holding_the_group_and_says_which_were_missed() {
    let d = test_home::scratch("send");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let with_g1 = || {
        slice(
            vec![rec("g1", "甲", 1, 1)],
            vec![member("x", &["g1"], false, running())],
        )
    };
    // devbox 有这组 · nas 没有 · laptop 没答、上次所知有 · far 没答、从没答过。
    let hosts = Hosts::new(vec![
        ("devbox", Some(with_g1()), Some(took("g1", vec![]))),
        ("nas", Some(GroupsHere::default()), Some(took("g1", vec![]))),
    ]);
    let kept = Kept::default();
    kept.lock().insert(m("laptop"), (with_g1(), 1));
    let (got, sent) = send_on(
        rename("g1", " 乙 "),
        &own,
        &["devbox", "nas", "laptop", "far"],
        &hosts,
        &kept,
        None,
    )
    .await;
    assert_eq!(
        missed_of(&got),
        ["laptop"],
        "没答 · 上次所知有 ⇒ 列出；从没答过的不列：{got:?}"
    );
    let GroupsWritten::Sent { missed, .. } = &got else {
        unreachable!()
    };
    assert!(!missed[0].why.is_empty(), "带为什么");
    assert_eq!(sent.sent, [m("devbox")], "发到了的那几台（别的台）");
    assert_eq!(
        sent.held,
        BTreeMap::from([(m("devbox"), 1), (m("laptop"), 1)]),
        "那两片那一组的 named：答了的照答的、没答的照上次所知；没有记录的 nas 不在"
    );
    let g1 = &load(&d).1["g1"];
    assert_eq!(
        (g1.name.name.as_str(), g1.name.named),
        ("乙", 50),
        "本机那一片当场写"
    );
    let writes = hosts.writes();
    assert_eq!(
        writes.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>(),
        ["devbox"],
        "只发给有这组的那一片：{writes:?}"
    );
    let s = writes[0].1.to_string();
    assert!(s.contains("\"rename\"") && s.contains("乙"), "{s}");
    assert_eq!(
        writes[0].1["cmd"], "groups-here-write",
        "转过去的那一问只写那台自己：{s}"
    );
    assert!(!s.contains("relayed"), "不带旧的那一格：{s}");
    assert!(!s.contains("machines"), "不带台表：{s}");
    // 没有那一组的片：不动。
    write_here(&own, rename("g-other", "丙"), 51).unwrap();
    assert_eq!(
        load(&d).1.keys().collect::<Vec<_>>(),
        ["g1"],
        "没有那一组 ⇒ 不凭空建"
    );
}

#[tokio::test]
async fn g12_dissolve_takes_the_group_off_every_session_and_hands_back_the_undo() {
    use cmd_wire::files::batch::{SessionItem, SessionsBatchReq, SessionsOp};
    let d = test_home::scratch("dissolve");
    let own = own_at(&d);
    let g = rec("g1", "甲", 1, 1);
    go(&own, "s1", Some(g.clone()), None, 2).unwrap();
    go(&own, "s2", Some(g.clone()), None, 2).unwrap();
    go(&own, "s2", Some(rec("g2", "乙", 1, 1)), None, 2).unwrap();
    let back = |items: Vec<SessionItem>| SessionsBatchReq {
        op: SessionsOp::Move {
            join: Some(g.clone()),
            leave: None,
        },
        items,
        client: None,
    };
    let item = |machine: &str, sid: &str| SessionItem {
        machine: m(machine),
        sid: sid.parse().unwrap(),
    };
    // devbox 那一片答它自己摘掉了 d1（项是它的本机）。
    let hosts = Hosts::new(vec![(
        "devbox",
        Some(slice(
            vec![g.clone()],
            vec![member("d1", &["g1"], false, running())],
        )),
        Some(took("g1", vec![back(vec![item(cmd_wire::LOCAL, "d1")])])),
    )]);
    let (got, _) = send_on(
        dissolve("g1"),
        &own,
        &["devbox"],
        &hosts,
        &Kept::default(),
        None,
    )
    .await;
    let GroupsWritten::Sent { missed, undo, .. } = &got else {
        panic!("{got:?}")
    };
    assert!(missed.is_empty(), "{got:?}");
    assert_eq!(
        undo,
        &vec![back(vec![
            item(cmd_wire::LOCAL, "s1"),
            item(cmd_wire::LOCAL, "s2"),
            item("devbox", "d1"),
        ])],
        "撤销那几问：用原记录进回去，各片的项换成那台的机器名、并成一问"
    );
    let (t, book) = load(&d);
    assert_eq!(book.keys().collect::<Vec<_>>(), ["g2"]);
    assert!(t["s1"].groups.is_empty());
    assert_eq!(t["s2"].groups, vec!["g2".to_string()], "别的组不动");
    // 撤销：本机那几项照回包那一问进回去 ⇒ 同一个 id、记录照原样。
    for it in &undo[0].items {
        if it.machine.is_local() {
            go(&own, &it.sid, Some(g.clone()), None, 60).unwrap();
        }
    }
    let (t, book) = load(&d);
    assert_eq!(t["s1"].groups, vec!["g1".to_string()]);
    assert_eq!(t["s2"].groups, vec!["g2".to_string(), "g1".to_string()]);
    let r = &book["g1"];
    assert_eq!(
        (r.name.name.as_str(), r.name.named, r.made),
        ("甲", 1, 1),
        "记录照原样"
    );
}

/// G26 组员比一问的上限多：撤销照上限切开，交回 `sessions-batch` 每一问都收得下。
#[tokio::test]
async fn g26_dissolving_a_group_bigger_than_one_ask_splits_the_undo_at_the_cap() {
    use cmd_wire::files::batch::MAX_BATCH;
    let d = test_home::scratch("dissolve-big");
    let own = own_at(&d);
    let g = rec("g1", "甲", 1, 1);
    let n = MAX_BATCH + 6;
    let sids: Vec<String> = (0..n).map(|i| format!("s{i}")).collect();
    for sid in &sids {
        go(&own, sid, Some(g.clone()), None, 2).unwrap();
    }
    let (got, _) = send_on(
        dissolve("g1"),
        &own,
        &[],
        &Hosts::new(vec![]),
        &Kept::default(),
        None,
    )
    .await;
    let GroupsWritten::Sent { undo, .. } = &got else {
        panic!("{got:?}")
    };
    let sizes: Vec<usize> = undo.iter().map(|q| q.items.len()).collect();
    assert_eq!(sizes, vec![MAX_BATCH, 6], "照上限切成两问");
    let mut back: Vec<String> = undo
        .iter()
        .flat_map(|q| q.items.iter().map(|i| i.sid.to_string()))
        .collect();
    back.sort();
    let mut want = sids.clone();
    want.sort();
    assert_eq!(back, want, "合起来恰好那几条");
}

/// G21 ★ 只剩隐藏组员的那台：合好的普通组里没有它的组员（隐藏优先），解散 · 改名照样发到它那一片；解散之后合出来不再有这组。
#[tokio::test]
async fn g21_a_slice_whose_only_member_is_hidden_still_gets_the_dissolve_and_the_group_stays_gone()
{
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let d = test_home::scratch("hidden-only");
    let own = own_at(&d);
    go(&own, "h", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let before = here_on(&d, &["h"]);
    let merged = merge(&[(m(cmd_wire::LOCAL), Half::Now(before.clone()))], vec![]);
    let g1 = merged
        .groups
        .iter()
        .find(|g| g.id == "g1")
        .expect("g1 照出");
    assert!(
        g1.members.is_empty(),
        "合好的普通组里没有它（隐藏优先）：{g1:?}"
    );
    // 改名照样写到这一片。
    let hosts = Hosts::new(vec![]);
    send_on(
        rename("g1", "乙"),
        &own,
        &[],
        &hosts,
        &Kept::default(),
        None,
    )
    .await;
    assert_eq!(load(&d).1["g1"].name.name, "乙", "改名照样写到");
    let (got, _) = send_on(dissolve("g1"), &own, &[], &hosts, &Kept::default(), None).await;
    let GroupsWritten::Sent { undo, .. } = &got else {
        panic!("{got:?}")
    };
    assert_eq!(
        undo[0].items[0].sid, "h",
        "撤销连此刻在隐藏组的那条一起放回"
    );
    let after = merge(
        &[(m(cmd_wire::LOCAL), Half::Now(here_on(&d, &["h"])))],
        vec![],
    );
    let ids: Vec<&str> = after.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, [HIDDEN_GROUP], "解散之后组不再冒回来：{after:?}");
}

/// G22 上次所知跨重启：本进程里没有那一台、盘上那份上次值里它那一片有这组、这一问它没答 ⇒ 列进 `missed`。
#[tokio::test]
async fn g22_a_machine_known_only_from_the_disk_that_does_not_answer_is_missed() {
    let d = test_home::scratch("send-disk");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let home = test_home::scratch("send-disk-home");
    let disk = crate::platform::fs::Own::issue_at(&home);
    let b = slice(
        vec![rec("g1", "甲", 1, 1)],
        vec![member("x", &["g1"], false, running())],
    );
    let _ = read_on(
        &disk,
        &Kept::default(),
        &Peers::new(&[("devbox", wire(&b))]),
        1_000,
    )
    .await;
    let (got, sent) = send_on(
        dissolve("g1"),
        &own,
        &["devbox"],
        &Hosts::new(vec![]),
        &Kept::default(),
        Some(&disk),
    )
    .await;
    assert_eq!(missed_of(&got), ["devbox"], "{got:?}");
    assert!(sent.sent.is_empty());
}

/// G23 扇出那一问 `groups-here-write` 在这台只写这一片：解散摘掉、交回撤销那一问，不碰组的待补（`groups-owed.json` 不出现）；
/// `groups-write` 的入参只有 make · rename · dissolve，带旧的 `relayed` 那一格解不开。
#[test]
fn g23_the_fan_out_write_touches_only_this_slice_and_groups_write_has_no_relayed() {
    assert_eq!(GroupsHereWriteCmd::NAME, "groups-here-write");
    let d = test_home::scratch("here-write");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let got = write_here(&own, dissolve("g1"), 50).expect("只写这一片");
    assert_eq!(got.undo.len(), 1, "摘掉的那一条带撤销：{got:?}");
    assert!(load(&d).1.is_empty(), "这一片摘掉了");
    let owed_name = std::path::Path::new(relay_route_core::GROUPS_OWED_REL)
        .file_name()
        .expect("有文件名");
    let found: Vec<_> = walkdir_names(&d);
    assert!(
        !found.iter().any(|n| n.as_os_str() == owed_name),
        "不记欠：{found:?}"
    );
    for old in [
        serde_json::json!({"op": "dissolve", "id": "g1", "relayed": true}),
        serde_json::json!({"op": "rename", "id": "g1", "name": "乙", "relayed": false}),
    ] {
        assert!(
            serde_json::from_value::<GroupsWriteReq>(old.clone()).is_err(),
            "多一格解不开：{old}"
        );
    }
}

/// G24只有组员指着、没有记录的那一片：撤销那一问照别的片里 `named` 最新的那份记录进回去（同一个 id），不拿占位的那份写进组本。
#[tokio::test]
async fn g24_a_slice_without_the_record_is_undone_with_the_newest_record_elsewhere() {
    use cmd_wire::files::batch::{SessionItem, SessionsBatchReq, SessionsOp};
    let d = test_home::scratch("undo-pointer");
    let own = own_at(&d);
    let g = rec("g1", "甲", 3, 7);
    go(&own, "s1", Some(g.clone()), None, 2).unwrap();
    let placeholder = rec("g1", "?", 0, 0);
    let back = |join: HereGroup, machine: &str, sid: &str| SessionsBatchReq {
        op: SessionsOp::Move {
            join: Some(join),
            leave: None,
        },
        items: vec![SessionItem {
            machine: m(machine),
            sid: sid.parse().unwrap(),
        }],
        client: None,
    };
    let hosts = Hosts::new(vec![(
        "devbox",
        Some(slice(vec![], vec![member("d1", &["g1"], false, running())])),
        Some(took("g1", vec![back(placeholder, cmd_wire::LOCAL, "d1")])),
    )]);
    let (got, _) = send_on(
        dissolve("g1"),
        &own,
        &["devbox"],
        &hosts,
        &Kept::default(),
        None,
    )
    .await;
    let GroupsWritten::Sent { undo, .. } = &got else {
        panic!("{got:?}")
    };
    assert_eq!(undo.len(), 1, "同一份记录并成一问：{undo:?}");
    assert_eq!(
        undo[0].op,
        SessionsOp::Move {
            join: Some(g),
            leave: None
        },
        "用别的片的那份记录"
    );
    let who: Vec<String> = undo[0]
        .items
        .iter()
        .map(|i| format!("{}/{}", i.machine, i.sid))
        .collect();
    assert_eq!(
        who,
        [format!("{}/s1", cmd_wire::LOCAL), "devbox/d1".to_string()]
    );
}

/// G25 记欠别台的话不记本机（本机那一片当场写，没写成照实回给界面）。
#[test]
fn g25_this_machine_is_never_owed() {
    let mut owed = crate::history::groups_owed::Owed::default();
    let missed = vec![
        GroupMissed {
            origin: m(cmd_wire::LOCAL),
            unsure: false,
            why: "w".into(),
        },
        GroupMissed {
            origin: m("E"),
            unsure: false,
            why: "w".into(),
        },
    ];
    owe(&mut owed, &dissolve("g1"), &Fanned::default(), &missed);
    let who: Vec<String> = owed.owed.iter().map(|d| d.machine.to_string()).collect();
    assert_eq!(who, ["E"]);
}

/// 那几台的常驻：`groups-here` 答 `here`，`groups-write` 答 `write`（缺 ⇒ 那一问常驻不在）；记下每一问。
struct ByCommand {
    here: String,
    write: Option<String>,
    asked: std::sync::Mutex<Vec<(String, Value)>>,
}

impl ByCommand {
    fn writes(&self) -> Vec<Value> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, l)| l["cmd"] == "groups-here-write")
            .map(|(_, l)| l.clone())
            .collect()
    }
}

impl Remote for ByCommand {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>>
    {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, Said>> + Send + 'a>>
    {
        Box::pin(async move {
            let line: Value = serde_json::from_str(stdin.as_deref().unwrap_or("")).unwrap();
            let write = line["cmd"] == "groups-here-write";
            self.asked.lock().unwrap().push((command, line));
            if write {
                self.write.clone().ok_or_else(|| {
                    Said::new(crate::wire::listen::CALL_ABSENT, "absent".to_string())
                })
            } else {
                Ok(self.here.clone())
            }
        })
    }
}

/// B 那一台：改名 g1 → 乙，E 上次答过（有这组）、这一问常驻不在 ⇒ 没送到的那几台记进欠别台的话。
async fn rename_missing_e(own: &crate::platform::fs::Own) -> crate::history::groups_owed::Owed {
    go(own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let req = rename("g1", "乙");
    let kept = Kept::default();
    kept.lock()
        .insert(m("E"), (slice(vec![rec("g1", "甲", 1, 1)], vec![]), 1));
    let (got, sent) = send_on(req.clone(), own, &["E"], &Hosts::new(vec![]), &kept, None).await;
    let GroupsWritten::Sent { missed, .. } = &got else {
        panic!("{got:?}")
    };
    let who: Vec<String> = missed.iter().map(|x| x.origin.to_string()).collect();
    assert_eq!(who, ["E"]);
    let mut owed = crate::history::groups_owed::Owed::default();
    owe(&mut owed, &req, &sent, missed);
    owed
}

/// E 那一片：g1 还叫「甲」（named 1），组员 e。
fn e_slice() -> String {
    wire(&slice(
        vec![rec("g1", "甲", 1, 1)],
        vec![member("e", &["g1"], false, WireLife::Ended { by: None })],
    ))
}

#[tokio::test]
async fn g13_a_rename_that_missed_e_is_owed_and_sent_once_e_answers_again() {
    let d = test_home::scratch("owed");
    let own = own_at(&d);
    let owed = rename_missing_e(&own).await;
    assert_eq!(owed.owed.len(), 1, "E 那一组记一条：{owed:?}");
    let sent = serde_json::to_string(&took("g1", vec![])).unwrap();
    let e = ByCommand {
        here: e_slice(),
        write: Some(sent),
        asked: Default::default(),
    };
    let (got, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &Kept::default(),
        None,
        1_000,
        &owed.owed,
    )
    .await
    .unwrap();
    let writes = e.writes();
    assert_eq!(writes.len(), 1, "给 E 补发一次：{writes:?}");
    let s = writes[0].to_string();
    assert!(s.contains("\"rename\"") && s.contains("乙"), "{s}");
    assert_eq!(
        writes[0]["cmd"], "groups-here-write",
        "补发的那一问只写 E 自己：{s}"
    );
    assert_eq!(
        got.groups[0].name.as_deref(),
        Some("乙"),
        "E 那一片合出来是新名字"
    );
    assert_eq!(settled, owed.owed, "补成了 ⇒ 那一条消掉");
}

#[tokio::test]
async fn g14_a_failed_resend_stays_owed_and_a_stale_debt_is_dropped_unsent() {
    let d = test_home::scratch("owed-miss");
    let own = own_at(&d);
    let owed = rename_missing_e(&own).await;
    let e = ByCommand {
        here: e_slice(),
        write: None,
        asked: Default::default(),
    };
    let (got, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &Kept::default(),
        None,
        1_000,
        &owed.owed,
    )
    .await
    .unwrap();
    assert_eq!(e.writes().len(), 1);
    assert!(settled.is_empty(), "没送成 ⇒ 留着：{settled:?}");
    assert_eq!(got.groups[0].name.as_deref(), Some("甲"), "合的照那台原样");
    let gone = ByCommand {
        here: wire(&GroupsHere::default()),
        write: None,
        asked: Default::default(),
    };
    let (_, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &gone,
        &Kept::default(),
        None,
        1_000,
        &owed.owed,
    )
    .await
    .unwrap();
    assert!(gone.writes().is_empty(), "那台那一片已没有那一组 ⇒ 不补发");
    assert_eq!(settled, owed.owed, "到期 ⇒ 消掉");
}

/// ★ 补不补不比两台的钟：B 欠 E 一句改名（B 的钟快：欠下那一刻 50），E 那一片后来经别的端又改成「丙」（E 自己的钟只走到 2）。
/// E 再答 ⇒ 不补发（那一片在欠下之后被写过）、那一条消掉；这一问里只有 E 那一片有这一组（本机那一片答空），合出来是「丙」。
#[tokio::test]
async fn g28_a_rename_written_there_after_the_debt_is_not_overwritten_whatever_the_clocks() {
    let d = test_home::scratch("owed-later");
    let own = own_at(&d);
    let owed = rename_missing_e(&own).await;
    let later = wire(&slice(
        vec![rec("g1", "丙", 1, 2)],
        vec![member("e", &["g1"], false, WireLife::Ended { by: None })],
    ));
    let e = ByCommand {
        here: later,
        write: Some(serde_json::to_string(&took("g1", vec![])).unwrap()),
        asked: Default::default(),
    };
    let (got, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &Kept::default(),
        None,
        1_000,
        &owed.owed,
    )
    .await
    .unwrap();
    assert!(
        e.writes().is_empty(),
        "E 那一片在欠下之后被写过 ⇒ 不补发：{:?}",
        e.writes()
    );
    assert_eq!(settled, owed.owed, "那一条消掉");
    assert_eq!(got.groups[0].name.as_deref(), Some("丙"));
}

/// ★ 写成了的那台报写后那一刻、记进上次所知：改名「乙」送到 E（E 报写后 named 7），E 随后掉线、再改名「丙」没送到 ⇒
/// 欠 E 的那一条照 7 判；E 回来答「乙 · 7」（之后没被别的端写过）⇒ 补发「丙」，补成了 ⇒ 合出来是「丙」、写后那一刻照 E 报的。
#[tokio::test]
async fn g29_a_rename_that_landed_keeps_what_that_machine_reported_so_the_next_debt_is_sent() {
    let d = test_home::scratch("owed-landed");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let kept = Kept::default();
    kept.lock()
        .insert(m("E"), (slice(vec![rec("g1", "甲", 1, 1)], vec![]), 1));
    let landed = Hosts::new(vec![(
        "E",
        Some(slice(vec![rec("g1", "甲", 1, 1)], vec![])),
        Some(GroupsHereWritten {
            named: Some(7),
            ..Default::default()
        }),
    )]);
    let (got, fanned) = send_on(rename("g1", "乙"), &own, &["E"], &landed, &kept, None).await;
    assert!(missed_of(&got).is_empty(), "{got:?}");
    assert_eq!(fanned.sent, [m("E")]);
    let req = rename("g1", "丙");
    let (got, fanned) = send_on(req.clone(), &own, &["E"], &Hosts::new(vec![]), &kept, None).await;
    let GroupsWritten::Sent { missed, .. } = &got else {
        panic!("{got:?}")
    };
    assert_eq!(
        fanned.held,
        BTreeMap::from([(m("E"), 7)]),
        "照 E 报的写后那一刻"
    );
    let mut owed = crate::history::groups_owed::Owed::default();
    owe(&mut owed, &req, &fanned, missed);
    assert_eq!(owed.owed.len(), 1, "{owed:?}");
    let e = ByCommand {
        here: wire(&slice(vec![rec("g1", "乙", 1, 7)], vec![])),
        write: Some(
            serde_json::to_string(&GroupsHereWritten {
                named: Some(9),
                ..Default::default()
            })
            .unwrap(),
        ),
        asked: Default::default(),
    };
    let k2 = Kept::default();
    let (got, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &k2,
        None,
        1_000,
        &owed.owed,
    )
    .await
    .unwrap();
    assert_eq!(e.writes().len(), 1, "E 那一片没被别的端写过 ⇒ 补发");
    assert_eq!(settled, owed.owed);
    assert_eq!(got.groups[0].name.as_deref(), Some("丙"));
    let named = k2.lock()[&m("E")].0.groups[0].named;
    assert_eq!(named, 9, "上次所知照 E 报的写后那一刻，不混这一端的钟");
}

/// 同 [`read_at`]，带这台的上次值那一份（`disk`）：问本机与 devbox。
async fn read_on(
    own: &crate::platform::fs::Own,
    kept: &Kept,
    peers: &Peers,
    now_ms: i64,
) -> GroupsRead {
    read_with(
        &[m(cmd_wire::LOCAL), m("devbox")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["devbox"]),
        peers,
        kept,
        Some(own),
        now_ms,
        &[],
    )
    .await
    .expect("合得出")
    .0
}

#[tokio::test]
async fn g15_last_known_survives_a_restart_and_the_pinned_one_still_shows() {
    let d = test_home::scratch("kept-disk");
    let own = crate::platform::fs::Own::issue_at(&d);
    // 上次值经写回器落盘（常驻进程那一形）：头一回记当场落。
    own.arm_write_back();
    let file = d.join(".cc-monitor").join("cache").join("last-seen.json");
    let b = slice(
        vec![rec("g1", "开发", 7, 7)],
        vec![member("s-b", &["g1"], true, running())],
    );
    let _ = read_on(
        &own,
        &Kept::default(),
        &Peers::new(&[("devbox", wire(&b))]),
        1_000,
    )
    .await;
    // 进程新起：内存里那一份没了（上次值那一份照盘上读），devbox 这一问不答。
    crate::common::last_seen_store::forget_in_memory(&file);
    let got = read_on(&own, &Kept::default(), &Peers::new(&[]), 61_000).await;
    assert!(
        matches!(machine(&got, "devbox"), Read::Stale { .. }),
        "照盘上那一份、标上次所知：{:?}",
        machine(&got, "devbox")
    );
    assert!(
        got.pinned.iter().any(|x| x.sid == "s-b"),
        "B 上固定的那条照出：{got:?}"
    );
    assert_eq!(got.groups[0].name.as_deref(), Some("开发"));

    // 盘上那一份不是这一版的形状 ⇒ 照没记过（读不到），不冒充。
    let mut v: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("记下了")).unwrap();
    v["origins"]["devbox"]["groups"]["shape"] = Value::from("00000000");
    std::fs::write(&file, v.to_string()).unwrap();
    crate::common::last_seen_store::forget_in_memory(&file);
    let old = read_on(&own, &Kept::default(), &Peers::new(&[]), 62_000).await;
    assert!(
        matches!(machine(&old, "devbox"), Read::Failed { .. }),
        "{:?}",
        machine(&old, "devbox")
    );
    assert!(old.pinned.is_empty(), "{old:?}");
}

/// 清单那条路一路到脸：这台名单里挂着它（托管终端 `h1`）⇒ 清单行带上这一格 ⇒ 这一行的脸「看它的终端」接的就是那个终端；
/// 一份清单至多列一次名单，一条活的都没有就不列；不是活着的不带。
#[test]
fn a_listed_row_carries_where_it_lives_into_its_face() {
    let managed_row = |sid: &str| crate::host::TermRow {
        host: crate::wire::TerminalHost::Managed,
        id: "h1".into(),
        pane: None,
        shared: false,
        name: "n".into(),
        windows: 1,
        activity: 0,
        sid: sid.into(),
        agent: "claude".into(),
        client: String::new(),
        program: "claude".into(),
        cwd: "/".into(),
        title: String::new(),
        input: crate::host::Input::Held(None),
    };
    let calls = std::cell::Cell::new(0u32);
    let list = || {
        calls.set(calls.get() + 1);
        vec![managed_row("s1"), managed_row("s2")]
    };
    let listing = |rows| cmd_wire::sessions::history::listing::Listing {
        rows,
        failed: vec![],
        annotations: None,
        annotations_notice: None,
        rules: Default::default(),
    };

    let mut quiet = listing(vec![raw_row("s2", Some(WireLife::Ended { by: None }))]);
    crate::history::history_list::with_own_housing(&mut quiet, &crate::host::Housing::with(&list));
    assert_eq!(calls.get(), 0, "一条活的都没有 ⇒ 不列名单");
    assert_eq!(quiet.rows[0].housed, None, "不是活着的不带");

    let mut l = listing(vec![
        raw_row("s1", Some(running())),
        raw_row("s3", Some(running())),
        raw_row("s2", Some(WireLife::Ended { by: None })),
    ]);
    crate::history::history_list::with_own_housing(&mut l, &crate::host::Housing::with(&list));
    assert_eq!(calls.get(), 1, "一份清单只列一次名单");
    assert_eq!(l.rows[1].housed, None, "名单里不挂它 ⇒ 不知道");
    let mut rows = l.rows.into_iter();
    let mut view = || {
        let (face, _) = crate::history::history_list::member_facts(rows.next().unwrap(), None);
        serde_json::to_value(&face.can.view).unwrap()
    };
    assert_eq!(
        view()["open"],
        serde_json::json!({"kind": "attach", "terminal": "h1"}),
        "清单行带着的宿主进了这一行的脸"
    );
    assert_eq!(
        view(),
        serde_json::json!({"can": "no", "why": copy_core::copy_text("beTerminal.why.unclear", &[])}),
        "不知道 ⇒ 看不了，照实说说不清"
    );
}

/// 隐藏组那一条记录（每台那一片都带的那一份）。
fn hidden_rec() -> HereGroup {
    rec(
        cmd_wire::sessions::groups::HIDDEN_GROUP,
        &copy_core::copy_text("beGroups.hidden.name", &[]),
        0,
        0,
    )
}

fn set(sids: &[&str]) -> std::collections::BTreeSet<String> {
    sids.iter().map(|s| s.to_string()).collect()
}

/// G16 ★ 注解空着，这一片也带隐藏组（不住盘）；组员是交进来的那几条（这台活着、判为隐藏的），
/// 线上那一行的 `groups` 里带 `hidden`，同时在别的组里的那条只出一行、两组都带。
#[test]
fn g16_every_slice_carries_the_hidden_group_with_this_machines_live_hidden_sessions() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let empty = here_of(
        &Default::default(),
        &Book::new(),
        &Default::default(),
        |sid| (face(running()), facts(sid)),
    );
    assert_eq!(empty.groups, vec![hidden_rec()], "注解空着也带隐藏组");
    assert!(empty.members.is_empty());
    let mut t = crate::history::history_annotations::Table::new();
    t.insert(
        "both".into(),
        cmd_wire::sessions::history::listing::Entry {
            groups: vec!["g1".into()],
            ..Default::default()
        },
    );
    let got = here_of(&t, &Book::new(), &set(&["both", "p1"]), |sid| {
        (face(running()), facts(sid))
    });
    let rows: Vec<(&str, Vec<String>)> = got
        .members
        .iter()
        .map(|m| (m.sid.as_str(), m.groups.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("both", vec!["g1".to_string(), HIDDEN_GROUP.to_string()]),
            ("p1", vec![HIDDEN_GROUP.to_string()]),
        ]
    );
    assert!(
        t["both"].groups.iter().all(|g| g != HIDDEN_GROUP),
        "注解里不出现它"
    );
}

/// G17 隐藏组员只 watcher 算（它宣告过、判为隐藏的那几条，`watcher_tests` 钉）：groups-here 读的是它交出来的那一份，
/// 按它盯的那一串家认 —— 别的家问 ⇒ 没有组员（watcher 没盯那几家，这件事在那里不发生）；再交一份就换成新的。
#[test]
fn g17_hidden_members_are_what_the_watcher_published_for_these_homes() {
    let homes = |tag: &str| {
        vec![crate::agents::AgentHome {
            kind: crate::agents::claudecode::AGENT_KIND,
            home: std::env::temp_dir().join(format!("g17-{tag}-{}", std::process::id())),
        }]
    };
    let (mine, other) = (homes("mine"), homes("other"));
    publish_hidden(&mine, set(&["own", "p-live"]));
    assert_eq!(hidden_members(&mine), set(&["own", "p-live"]));
    assert_eq!(hidden_members(&other), set(&[]));
    publish_hidden(&mine, set(&["own"]));
    assert_eq!(hidden_members(&mine), set(&["own"]));
}

/// G18 记号随这台活着的隐藏组员变：同一份注解，隐藏组员集合不同 ⇒ 记号不同（watcher 照它推 `changed {groups}`）。
#[test]
fn g18_the_mark_moves_with_the_live_hidden_members() {
    let t = crate::history::history_annotations::Table::new();
    let b = Book::new();
    assert_eq!(mark(&t, &b, &set(&[])), mark(&t, &b, &set(&[])));
    assert_ne!(mark(&t, &b, &set(&[])), mark(&t, &b, &set(&["p1"])));
}

/// G19 隐藏组常驻：改名 · 解散拿到它 ⇒ `bad_args`、文件不动；`groups-write` 不再认 `move`（进出组只走 `sessions-batch move`）。
#[test]
fn g19_the_hidden_group_cannot_be_renamed_or_dissolved_and_groups_write_has_no_move() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let d = test_home::scratch("fixed");
    let own = own_at(&d);
    for op in [rename(HIDDEN_GROUP, "x"), dissolve(HIDDEN_GROUP)] {
        assert!(
            matches!(write_here(&own, op, 1), Err(GroupsWriteErr::BadArgs(_))),
            "常驻的组"
        );
    }
    assert!(!d.join("history-metadata.json").exists(), "拒了就不动");
    assert!(
        serde_json::from_value::<GroupsWriteReq>(serde_json::json!({"op": "move", "sid": "s"}))
            .is_err(),
        "groups-write move 不认了"
    );
}

/// G20 进出隐藏组只写最少的那一格（看「除了单条那一格、规则怎么判」），进隐藏顺手取消固定；
/// 四种起点做「进 → 撤销」「出 → 撤销」，注解都回到原样。
#[test]
fn g20_joining_or_leaving_hidden_writes_the_least_and_undoes_back_to_where_it_was() {
    use crate::history::history_annotations::Hide;
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let d = test_home::scratch("hide");
    let own = own_at(&d);
    let hide_of = |sid: &str| load(&d).0.get(sid).and_then(|e| e.hide);
    // 2×2：进 / 出 × 规则判隐藏 / 不隐藏，起点是「照规则」（没有单条那一格）。
    let cell = |sid: &str, join: bool, ruled: bool| {
        let (j, l) = if join {
            (Some(hidden_rec()), None)
        } else {
            (None, Some(HIDDEN_GROUP.to_string()))
        };
        move_at(&own, sid, j, l, ruled, 1).unwrap();
        hide_of(sid)
    };
    assert_eq!(
        cell("a", true, false),
        Some(Hide::On),
        "进 · 规则不隐藏 ⇒ 写 on"
    );
    assert_eq!(
        cell("b", false, true),
        Some(Hide::Off),
        "出 · 规则隐藏 ⇒ 写 off"
    );
    // 起点已有单条那一格：进 · 规则隐藏 ⇒ 摘掉（照规则就进了）；出 · 规则不隐藏 ⇒ 摘掉。
    move_at(&own, "c", None, Some(HIDDEN_GROUP.into()), true, 1).unwrap();
    assert_eq!(cell("c", true, true), None, "进 · 规则隐藏 ⇒ 摘掉");
    move_at(&own, "e", Some(hidden_rec()), None, false, 1).unwrap();
    assert_eq!(cell("e", false, false), None, "出 · 规则不隐藏 ⇒ 摘掉");

    // 四种起点（缺 · on · off；规则判隐藏 · 不隐藏）各做一次进 → 撤销、出 → 撤销。
    let starts: [Option<Hide>; 3] = [None, Some(Hide::On), Some(Hide::Off)];
    for (i, start) in starts.into_iter().enumerate() {
        for ruled in [false, true] {
            for join in [true, false] {
                let sid = format!("u{i}{ruled}{join}");
                let p = d.join("history-metadata.json");
                // 起点：那一格照 start 写好（直接改注解，单独一份文件）。
                let mut t = crate::history::history_annotations::Table::new();
                t.insert(
                    sid.clone(),
                    cmd_wire::sessions::history::listing::Entry {
                        hide: start,
                        pinned: true,
                        ..Default::default()
                    },
                );
                let _ = std::fs::remove_file(&p);
                crate::history::history_annotations::edit_slice_at(&own, 1, |tb, _| {
                    *tb = t.clone();
                    Ok(())
                })
                .unwrap();
                let before = load(&d).0[&sid].clone();
                let (j, l) = if join {
                    (Some(hidden_rec()), None)
                } else {
                    (None, Some(HIDDEN_GROUP.to_string()))
                };
                let out = move_at(&own, &sid, j, l, ruled, 2).unwrap();
                // 撤销：反向那一次（只撤真动了的那一半）＋ 取消过固定 ⇒ 固定回来。
                move_at(&own, &sid, out.left.clone(), out.joined.clone(), ruled, 3).unwrap();
                // 撤销那几问里的「固定回来」（同 sessions-batch 那一层：取消过固定 · 出了隐藏组且还固定着）。
                let left_hidden = out.left.as_ref().is_some_and(|g| g.id == HIDDEN_GROUP);
                if out.unpinned || (left_hidden && out.pinned) {
                    crate::history::history_annotations::edit_slice_at(&own, 3, |tb, _| {
                        tb.get_mut(&sid).unwrap().pinned = true;
                        Ok(())
                    })
                    .unwrap();
                }
                let after = load(&d).0[&sid].clone();
                let in_hidden = |h: Option<Hide>| match h {
                    Some(Hide::On) => true,
                    Some(Hide::Off) => false,
                    None => ruled,
                };
                // 回到原样 ＝ 在不在隐藏组 · 固定都回去；单条那一格本来就跟规则说的一样（规则隐藏还写着 on · 规则不隐藏还写着 off）的那两种起点，
                // 撤销后那一格是最少的那一下（摘掉），组员关系一样。
                assert_eq!(
                    (in_hidden(after.hide), after.pinned),
                    (in_hidden(before.hide), before.pinned),
                    "起点 {start:?} · 规则隐藏 {ruled} · 进 {join}"
                );
                let redundant = matches!(
                    (start, ruled),
                    (Some(Hide::On), true) | (Some(Hide::Off), false)
                );
                if !redundant {
                    assert_eq!(
                        after.hide, before.hide,
                        "起点 {start:?} · 规则隐藏 {ruled} · 进 {join}：那一格原样"
                    );
                }
                let was_in = in_hidden(start);
                assert_eq!(out.unpinned, join && !was_in, "只有真进了隐藏才取消固定");
            }
        }
    }
}

/// devbox 那一片有这组、写那一问写出去之后链路中途断（码 `unsure`）；laptop 有这组、写那一问常驻不在。
struct CutOnWrite {
    here: String,
}

impl Remote for CutOnWrite {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>>
    {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        _command: String,
        stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, Said>> + Send + 'a>>
    {
        Box::pin(async move {
            let line: Value = serde_json::from_str(stdin.as_deref().unwrap_or("")).unwrap();
            if line["cmd"] != "groups-here-write" {
                return Ok(self.here.clone());
            }
            match dial["host"].as_str() {
                // 生产那一个对面收全那一趟见链路中途断（`CaptureEnd::Dropped`）交回的就是这个码。
                Some("devbox") => Err(Said::new(
                    crate::dial::remote_ask::UNSURE,
                    "half".to_string(),
                )),
                _ => Err(Said::new(
                    crate::wire::listen::CALL_ABSENT,
                    "absent".to_string(),
                )),
            }
        })
    }
}

/// G27 ★ 扇出写那一跳写出去之后断 ⇒ `missed` 里那台 `unsure`（那台做没做说不清，不说没送到）、照样记欠；常驻不在的那台 `unsure` 为假。
#[tokio::test]
async fn g27_a_fan_out_write_cut_after_it_went_out_is_unsure_and_still_owed() {
    let d = test_home::scratch("cut");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("g1", "甲", 1, 1)), None, 2).unwrap();
    let remote = CutOnWrite {
        here: wire(&slice(vec![rec("g1", "甲", 1, 1)], vec![])),
    };
    let machines = vec![m(cmd_wire::LOCAL), m("devbox"), m("laptop")];
    let (got, sent) = send_with(
        rename("g1", "乙"),
        &machines,
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&["devbox", "laptop"]),
        &remote,
        &Kept::default(),
        None,
    )
    .await
    .expect("发得出");
    let GroupsWritten::Sent { missed, .. } = &got else {
        panic!("{got:?}")
    };
    let seen: Vec<(String, bool)> = missed
        .iter()
        .map(|x| (x.origin.to_string(), x.unsure))
        .collect();
    assert_eq!(
        seen,
        [("devbox".to_string(), true), ("laptop".to_string(), false)],
        "{got:?}"
    );
    assert_eq!(
        missed[0].why,
        copy_core::copy_text("beRemoteAsk.run.linkCut", &[("machine", "devbox")]),
        "那一句是那台的「结果未知」"
    );
    let mut owed = crate::history::groups_owed::Owed::default();
    owe(&mut owed, &rename("g1", "乙"), &sent, missed);
    let who: Vec<String> = owed.owed.iter().map(|d| d.machine.to_string()).collect();
    assert_eq!(who, ["devbox", "laptop"], "说不清的那台照样记欠");
}

/// 这台那一片，栏上是 `on_bar` 那几条（起始时刻 1）。
fn bar_here(d: &Path, on_bar: &[&str]) -> GroupsHere {
    let (t, book) = load(d);
    let bar: BTreeMap<String, Option<i64>> =
        on_bar.iter().map(|s| (s.to_string(), Some(1))).collect();
    here_on_bar(&t, &book, &set(&[]), &bar, |_| {
        unlisted(None, WireLife::Ended { by: None }, None)
    })
}

fn under(id: &str, parent: &str) -> HereGroup {
    HereGroup {
        parent: Some(parent.into()),
        parent_rev: 1,
        parented: 1,
        ..rec(id, &format!("名-{id}"), 1, 1)
    }
}

fn machines_of(table: &[&str]) -> Vec<Machine> {
    std::iter::once(m(cmd_wire::LOCAL))
        .chain(table.iter().map(|x| m(x)))
        .collect()
}

#[tokio::test]
async fn g30_nest_fans_out_to_the_slices_holding_the_group_and_copies_the_chain() {
    let d = test_home::scratch("nest");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("a", "甲", 1, 1)), None, 2).unwrap();
    go(&own, "s2", Some(rec("b", "乙", 2, 1)), None, 2).unwrap();
    let e_slice = slice(
        vec![rec("b", "乙", 2, 1)],
        vec![member("e1", &["b"], false, running())],
    );
    let hosts = Hosts::new(vec![
        (
            "E",
            Some(e_slice),
            Some(GroupsHereWritten {
                parent_rev: Some(1),
                ..Default::default()
            }),
        ),
        ("F", Some(GroupsHere::default()), Some(took("b", vec![]))),
    ]);
    let kept = Kept::default();
    let (got, fanned) = nest_with(
        "b".into(),
        Some("a".into()),
        &machines_of(&["E", "F"]),
        || Ok(here_on(&d, &[])),
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E", "F"]),
        &hosts,
        &kept,
        None,
    )
    .await
    .expect("嵌得进");
    let GroupsWritten::Sent {
        missed, regroup, ..
    } = &got
    else {
        panic!("{got:?}")
    };
    assert!(missed.is_empty(), "{got:?}");
    assert_eq!(
        regroup,
        &vec![GroupsWriteReq::Nest {
            id: "b".into(),
            into: None
        }],
        "撤销 ⇒ 嵌回原来的父组（顶层）"
    );
    let writes = hosts.writes();
    assert_eq!(
        writes.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>(),
        ["E"],
        "只发给有这组的那一片"
    );
    let s = writes[0].1.to_string();
    assert!(
        s.contains("\"nest\"") && s.contains("\"甲\""),
        "带链（a 的记录）：{s}"
    );
    let book = load(&d).1;
    assert_eq!(
        (book["b"].parent.as_deref(), book["b"].parent_rev),
        (Some("a"), 1),
        "本机那一片：父指针照写、计数 ＋1"
    );
    assert_eq!(fanned.sent, [m("E")]);
    assert_eq!(
        fanned
            .chain
            .iter()
            .map(|g| g.id.as_str())
            .collect::<Vec<_>>(),
        ["a"]
    );
}

#[tokio::test]
async fn g31_nesting_into_its_own_subtree_too_deep_or_hidden_is_refused_and_nothing_is_written() {
    let d = test_home::scratch("nest-no");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("a", "甲", 1, 1)), None, 2).unwrap();
    go(&own, "s2", Some(under("b", "a")), None, 2).unwrap();
    go(&own, "s3", Some(under("c", "b")), None, 2).unwrap();
    go(&own, "s4", Some(rec("d", "丁", 4, 1)), None, 2).unwrap();
    let before = std::fs::read(d.join("history-metadata.json")).unwrap();
    let hosts = Hosts::new(vec![]);
    for (id, into) in [
        ("a", Some("c")),
        ("d", Some("c")),
        (cmd_wire::sessions::groups::HIDDEN_GROUP, Some("a")),
        ("d", Some(cmd_wire::sessions::groups::HIDDEN_GROUP)),
    ] {
        let got = nest_with(
            id.into(),
            into.map(str::to_string),
            &machines_of(&[]),
            || Ok(here_on(&d, &[])),
            |r| here_write_at(&own, r, 50),
            &Default::default(),
            until(9_000),
            &Peers::table(&[]),
            &hosts,
            &Kept::default(),
            None,
        )
        .await;
        assert!(
            matches!(got, Err(GroupsWriteErr::BadArgs(_))),
            "{id} 嵌进 {into:?} ⇒ 拒：{got:?}"
        );
    }
    assert_eq!(
        std::fs::read(d.join("history-metadata.json")).unwrap(),
        before,
        "拒了一片都不写"
    );
}

#[test]
fn g32_dissolving_a_parent_lifts_its_subgroups_one_level() {
    let d = test_home::scratch("lift");
    let own = own_at(&d);
    go(&own, "s1", Some(rec("a", "甲", 1, 1)), None, 2).unwrap();
    go(&own, "s2", Some(under("b", "a")), None, 2).unwrap();
    go(&own, "s3", Some(under("c", "b")), None, 2).unwrap();
    write_here(&own, dissolve("b"), 30).unwrap();
    let (t, book) = load(&d);
    assert!(!book.contains_key("b"), "那一组没了");
    assert_eq!(
        (
            book["c"].parent.as_deref(),
            book["c"].parent_rev,
            book["c"].parented
        ),
        (Some("a"), 2, 30),
        "子组上移到被解散那组的父组、计数 ＋1"
    );
    assert!(t["s2"].groups.is_empty(), "会话摘掉那一组");
}

#[test]
fn g33_whether_a_session_is_on_the_bar() {
    use cmd_wire::sessions::history::listing::Entry;
    let now = 10 * RECENT_ENDED_MS;
    let e = |f: fn(&mut Entry)| {
        let mut x = Entry::default();
        f(&mut x);
        x
    };
    // 排过位的那条关掉了：不看关掉那一格就会因为排过位留在栏上。
    let closed = e(|x| {
        x.dismissed = Some(100);
        x.rank = Some("V".into());
    });
    assert!(in_bar(true, Some(&closed), Some(50), now), "活着 ⇒ 在");
    assert!(
        !in_bar(false, Some(&closed), Some(50), now),
        "关掉之后没动过 ⇒ 不在"
    );
    assert!(
        !in_bar(false, Some(&closed), None, now),
        "不知道几时动的 ⇒ 当没动过"
    );
    assert!(
        in_bar(false, Some(&closed), Some(now - 1), now),
        "关掉之后又动过（最近）⇒ 在"
    );
    assert!(
        in_bar(false, Some(&e(|x| x.pinned = true)), Some(1), now),
        "固定"
    );
    assert!(
        in_bar(false, Some(&e(|x| x.groups = vec!["g".into()])), None, now),
        "在组里"
    );
    assert!(
        in_bar(false, Some(&e(|x| x.rank = Some("V".into()))), Some(1), now),
        "排过位"
    );
    assert!(
        in_bar(false, None, Some(now - RECENT_ENDED_MS), now),
        "最近结束"
    );
    assert!(
        !in_bar(false, None, Some(now - RECENT_ENDED_MS - 1), now),
        "久远的 ⇒ 不在"
    );
}

#[test]
fn g34_dismiss_records_this_machines_now_and_a_bad_rank_is_refused() {
    use cmd_wire::sessions::groups::Placed;
    let d = test_home::scratch("dismiss");
    let own = own_at(&d);
    crate::history::history_annotations::edit_slice_at(&own, 1, |t, _| {
        let e = t.entry("s".into()).or_default();
        e.pinned = true;
        e.rank = Some("V".into());
        Ok(())
    })
    .unwrap();
    write_here(
        &own,
        GroupsHereWriteReq::Dismiss {
            sids: vec!["s".into()],
        },
        77,
    )
    .unwrap();
    let (t, _) = load(&d);
    assert_eq!(
        (t["s"].dismissed, t["s"].pinned, t["s"].rank.clone()),
        (Some(77), false, None),
        "记这台此刻 · 取消固定 · 摘 rank"
    );
    let before = std::fs::read(d.join("history-metadata.json")).unwrap();
    for bad in ["a0", "a-b", ""] {
        let got = write_here(
            &own,
            GroupsHereWriteReq::Place {
                items: vec![Placed {
                    sid: "s".into(),
                    rank: Some(bad.into()),
                    join: None,
                    leave: None,
                }],
                chain: vec![],
            },
            78,
        );
        assert!(matches!(got, Err(GroupsWriteErr::BadArgs(_))), "{bad:?}");
    }
    assert_eq!(
        std::fs::read(d.join("history-metadata.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn g35_a_drag_across_machines_writes_the_rank_on_the_tabs_own_machine_and_owes_an_offline_one(
) {
    use cmd_wire::files::batch::SessionItem;
    use cmd_wire::sessions::groups::{BarTo, BarWhat};
    let d = test_home::scratch("barmove");
    let own = own_at(&d);
    crate::history::history_annotations::edit_slice_at(&own, 1, |t, _| {
        t.entry("a".into()).or_default().rank = Some("b".into());
        Ok(())
    })
    .unwrap();
    let ranked = |sid: &str, r: &str| HereMember {
        rank: Some(r.into()),
        started: Some(1),
        bar: true,
        ..member(sid, &[], false, running())
    };
    let e_slice = slice(vec![], vec![ranked("b", "d"), ranked("c", "f")]);
    let item = |o: &str, sid: &str| SessionItem {
        machine: m(o),
        sid: sid.parse().unwrap(),
    };
    // E 答 groups-here、写那一问常驻不在（没送到）。
    let hosts = Hosts::new(vec![("E", Some(e_slice), None)]);
    let (got, sp, _) = bar_move_with(
        BarWhat::Tabs {
            items: vec![item(cmd_wire::LOCAL, "a")],
        },
        BarTo::Before {
            item: item("E", "c"),
        },
        &machines_of(&["E"]),
        || Ok(bar_here(&d, &["a"])),
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &hosts,
        &Kept::default(),
        None,
        60,
    )
    .await
    .expect("拖得成");
    assert!(
        matches!(&got, GroupsWritten::Placed { missed, made: None } if missed.is_empty()),
        "{got:?}"
    );
    assert!(hosts.writes().is_empty(), "被拖那条在本机 ⇒ 只写本机");
    let r = load(&d).0["a"].rank.clone().unwrap();
    assert!(
        "d" < r.as_str() && r.as_str() < "f",
        "夹在 E 那两条之间：{r}"
    );
    assert!(sp.owed.is_empty());

    let (got, sp, _) = bar_move_with(
        BarWhat::Tabs {
            items: vec![item("E", "c")],
        },
        BarTo::Before {
            item: item(cmd_wire::LOCAL, "a"),
        },
        &machines_of(&["E"]),
        || Ok(bar_here(&d, &["a"])),
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &hosts,
        &Kept::default(),
        None,
        61,
    )
    .await
    .expect("拖得成");
    let writes = hosts.writes();
    assert_eq!(writes.len(), 1, "写在被拖那条自己那台 E");
    assert!(writes[0].1.to_string().contains("\"place\""), "{writes:?}");
    let GroupsWritten::Placed { missed, .. } = &got else {
        panic!("{got:?}")
    };
    assert_eq!(
        missed
            .iter()
            .map(|x| x.origin.to_string())
            .collect::<Vec<_>>(),
        ["E"]
    );
    let mut owed = crate::history::groups_owed::Owed::default();
    owe_spread(&mut owed, &sp);
    assert_eq!(owed.owed.len(), 1, "{owed:?}");
    // E 这一问连 groups-here 都没答（照上次所知画着）：不发、照样列进 missed 并记欠。
    let kept = Kept::default();
    kept.lock().insert(
        m("E"),
        (slice(vec![], vec![ranked("b", "d"), ranked("c", "f")]), 1),
    );
    let (got, sp2, _) = bar_move_with(
        BarWhat::Tabs {
            items: vec![item("E", "c")],
        },
        BarTo::Before {
            item: item(cmd_wire::LOCAL, "a"),
        },
        &machines_of(&["E"]),
        || Ok(bar_here(&d, &["a"])),
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &Hosts::new(vec![]),
        &kept,
        None,
        62,
    )
    .await
    .expect("照上次所知拖得成");
    assert!(
        matches!(&got, GroupsWritten::Placed { missed, .. } if missed.len() == 1),
        "{got:?}"
    );
    assert_eq!(sp2.owed.len(), 1, "没答的那台记欠：{sp2:?}");
    let debt = &owed.owed[0];
    assert_eq!((debt.id.as_str(), debt.machine.clone()), ("c", m("E")));
    assert!(
        matches!(&debt.what, crate::history::groups_owed::Owe::Place { was: Some(w), rank: Some(r), .. } if w == "f" && "d" < r.as_str()),
        "带欠下时那条的 rank（条件补发照它）：{debt:?}"
    );
}

#[tokio::test]
async fn g36_a_drag_owed_to_e_is_sent_once_e_answers_with_the_rank_unchanged() {
    use crate::history::groups_owed::{Debt, Owe};
    let debt = Debt {
        id: "c".into(),
        machine: m("E"),
        what: Owe::Place {
            rank: Some("k".into()),
            join: None,
            leave: None,
            chain: vec![],
            was: Some("f".into()),
        },
    };
    let on_e = |r: &str| {
        wire(&slice(
            vec![],
            vec![HereMember {
                rank: Some(r.into()),
                started: Some(1),
                bar: true,
                ..member("c", &[], false, running())
            }],
        ))
    };
    let e = ByCommand {
        here: on_e("f"),
        write: Some(serde_json::to_string(&GroupsHereWritten::default()).unwrap()),
        asked: Default::default(),
    };
    let (got, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &Kept::default(),
        None,
        1_000,
        std::slice::from_ref(&debt),
    )
    .await
    .unwrap();
    let writes = e.writes();
    assert_eq!(writes.len(), 1, "接上 ⇒ 补发一次：{writes:?}");
    assert!(writes[0].to_string().contains("\"place\""), "{writes:?}");
    assert_eq!(settled, [debt.clone()], "补成了 ⇒ 消掉");
    let rank = got.bar.iter().find_map(|r| match r {
        cmd_wire::sessions::groups::BarRow::Tab(t) if t.sid == "c" => t.rank.clone(),
        _ => None,
    });
    assert_eq!(rank.as_deref(), Some("k"), "合出来照补好的样子");

    let moved = ByCommand {
        here: on_e("g"),
        write: Some(serde_json::to_string(&GroupsHereWritten::default()).unwrap()),
        asked: Default::default(),
    };
    let (_, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &moved,
        &Kept::default(),
        None,
        1_000,
        std::slice::from_ref(&debt),
    )
    .await
    .unwrap();
    assert!(moved.writes().is_empty(), "那条的 rank 被别处改过 ⇒ 不补发");
    assert_eq!(settled, [debt], "到期 ⇒ 消掉");
}

/// 那台：答 `groups-here` 照给的那一片，写那一问一律照实拒（`bad_args`）。
struct Refuses {
    here: String,
    asked: std::sync::Mutex<Vec<Value>>,
}

impl Remote for Refuses {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>>
    {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        stdin: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, Said>> + Send + 'a>>
    {
        Box::pin(async move {
            let line: Value = serde_json::from_str(stdin.as_deref().unwrap_or("")).unwrap();
            let write = line["cmd"] == "groups-here-write";
            self.asked.lock().unwrap().push(line);
            if write {
                Err(Said::new("bad_args", "refused".to_string()))
            } else {
                Ok(self.here.clone())
            }
        })
    }
}

#[tokio::test]
async fn g37_a_debt_the_machine_refuses_outright_is_dropped_and_a_drag_into_a_recordless_group_is_refused(
) {
    use crate::history::groups_owed::{Debt, Owe};
    use cmd_wire::files::batch::SessionItem;
    use cmd_wire::sessions::groups::{BarTo, BarWhat};
    let debt = Debt {
        id: "c".into(),
        machine: m("E"),
        what: Owe::Place {
            rank: Some("k".into()),
            join: None,
            leave: None,
            chain: vec![],
            was: Some("f".into()),
        },
    };
    let e = Refuses {
        here: wire(&slice(
            vec![],
            vec![HereMember {
                rank: Some("f".into()),
                bar: true,
                ..member("c", &[], false, running())
            }],
        )),
        asked: Default::default(),
    };
    let (_, settled) = read_with(
        &[m("E")],
        std::future::ready(Ok(GroupsHere::default())),
        &Default::default(),
        until(9_000),
        &Peers::table(&["E"]),
        &e,
        &Kept::default(),
        None,
        1_000,
        std::slice::from_ref(&debt),
    )
    .await
    .unwrap();
    assert_eq!(settled, [debt], "那台照实拒了 ⇒ 消掉，不每一问重发一遍");

    let d = test_home::scratch("ghost");
    let own = own_at(&d);
    crate::history::history_annotations::edit_slice_at(&own, 1, |t, _| {
        t.entry("a".into()).or_default().groups = vec!["ghost".into()];
        t.entry("b".into()).or_default().rank = Some("V".into());
        Ok(())
    })
    .unwrap();
    let before = std::fs::read(d.join("history-metadata.json")).unwrap();
    let item = |sid: &str| SessionItem {
        machine: m(cmd_wire::LOCAL),
        sid: sid.parse().unwrap(),
    };
    let got = bar_move_with(
        BarWhat::Tabs {
            items: vec![item("b")],
        },
        BarTo::Into {
            group: "ghost".into(),
        },
        &machines_of(&[]),
        || Ok(bar_here(&d, &["a", "b"])),
        |r| here_write_at(&own, r, 50),
        &Default::default(),
        until(9_000),
        &Peers::table(&[]),
        &Hosts::new(vec![]),
        &Kept::default(),
        None,
        60,
    )
    .await;
    assert!(
        matches!(got, Err(GroupsWriteErr::BadArgs(_))),
        "进一个哪片都没记录的组 ⇒ 拒：{got:?}"
    );
    assert_eq!(
        std::fs::read(d.join("history-metadata.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn g38_make_without_a_name_is_named_by_the_core_from_the_tabs_it_is_for() {
    use cmd_wire::files::batch::SessionItem;
    let d = test_home::scratch("make-named");
    crate::history::history_annotations::edit_slice_at(&own_at(&d), 1, |t, _| {
        t.entry("a".into()).or_default().rank = Some("b".into());
        Ok(())
    })
    .unwrap();
    let on_bar = |sid: &str, groups: &[&str]| HereMember {
        started: Some(1),
        bar: true,
        ..member(sid, groups, false, running())
    };
    // E 上有一组叫「分组 2」（核心照文案表那一条认出号来）。
    let e_slice = slice(
        vec![rec(
            "g2",
            &copy_core::copy_text("tabDrop.group.defaultName", &[("n", "2")]),
            1,
            1,
        )],
        vec![on_bar("b", &["g2"])],
    );
    let item = |o: &str, sid: &str| SessionItem {
        machine: m(o),
        sid: sid.parse().unwrap(),
    };
    let named = |items: Vec<SessionItem>| {
        let e = e_slice.clone();
        let d = d.clone();
        async move {
            let hosts = Hosts::new(vec![("E", Some(e), None)]);
            match make_with(
                None,
                items,
                &machines_of(&["E"]),
                || Ok(bar_here(&d, &["a"])),
                &Default::default(),
                until(9_000),
                &Peers::table(&["E"]),
                &hosts,
                &Kept::default(),
                None,
                70,
            )
            .await
            .expect("起得成")
            {
                GroupsWritten::Made(g) => (g.name, g.made),
                other => panic!("{other:?}"),
            }
        }
    };
    assert_eq!(
        named(vec![item("E", "b")]).await,
        ("b".to_string(), 70),
        "一条 ⇒ 它那个目录的名字"
    );
    assert_eq!(
        named(vec![item(cmd_wire::LOCAL, "a"), item("E", "b")])
            .await
            .0,
        copy_core::copy_text("tabDrop.group.defaultName", &[("n", "3")]),
        "几条不同目录 ⇒「分组 N」，N 接着各台合好的那几组里最大的号"
    );
    assert!(
        !d.join("history-metadata.json").exists() || load(&d).1.is_empty(),
        "起组只铸 id、不写盘"
    );
}
