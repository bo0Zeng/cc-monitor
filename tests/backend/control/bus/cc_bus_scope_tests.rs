//! cc-bus 组范围（`control/bus/scope.rs`）的判据。
//!
//! | # | 判据 |
//! |---|---|
//! | G1 | ★ a、b 同组，c 不在 ⇒ a→c `not_same_group`、a→b 过 |
//! | G2 | a 在两组 ⇒ 两组的组员都过（几组取并集） |
//! | G3 | a 不在任何组 ⇒ 发给谁都过（照今天） |
//! | G4 | ★ 名单没读成 ⇒ `no_roster`，不退回成全放行 |
//! | G5 | 这台那一片没读成（别的台读到了也不算）⇒ 名单算没读成 |
//! | G6 | 隐藏组不算范围：只在隐藏组里 ⇒ 当不在任何组；隐藏组里同组不算同组 |
//! | G7 | 隐藏优先跟着核心合并走：此刻在隐藏组的会话不算它注解上那个普通组的组员（发信 · 收信两头） |

use super::*;
use cmd_wire::sessions::groups::{
    GroupKnown, GroupMember, GroupRead, GroupsMachine, GroupsRead, MemberFacts,
};
use cmd_wire::sessions::history::listing::HistoryMachineRead as Read;
use cmd_wire::Machine;

fn member(origin: &str, sid: &str) -> GroupMember {
    GroupMember {
        origin: Machine::named(origin),
        sid: sid.into(),
        pinned: false,
        face: <crate::wire::SessionFace as crate::wire::SessionFaceExt>::of(
            crate::wire::Life::Unclear,
        ),
        facts: MemberFacts {
            title: "t".into(),
            cwd: None,
            record: None,
            account: None,
            bg: false,
            at: None,
        },
    }
}

fn group(id: &str, name: &str, sids: &[&str]) -> GroupRead {
    GroupRead {
        id: id.into(),
        kind: cmd_wire::sessions::groups::GroupKind::User,
        can: cmd_wire::sessions::groups::GroupCan {
            rename: cmd_wire::frame::Allow::Yes,
            dissolve: cmd_wire::frame::Allow::Yes,
            nest: cmd_wire::frame::Allow::Yes,
            top: None,
        },
        name: Some(name.into()),
        title: name.into(),
        made: None,
        named: None,
        known: GroupKnown::Now,
        parent: None,
        depth: 1,
        into: vec![],
        members: sids.iter().map(|s| member(cmd_wire::LOCAL, s)).collect(),
        counts: vec![],
    }
}

fn read(groups: Vec<GroupRead>, local: Read) -> GroupsRead {
    GroupsRead {
        groups,
        pinned: vec![],
        machines: vec![GroupsMachine {
            origin: Machine::named(cmd_wire::LOCAL),
            read: local,
        }],
        bar: vec![],
    }
}

fn ok() -> Read {
    Read::Ok { notice: None }
}

#[test]
fn g1_same_group_passes_and_outside_the_group_is_refused() {
    let r = read(vec![group("g1", "开发", &["a", "b"])], ok());
    assert_eq!(scope("a", "b", Ok(&r)), Ok(()));
    let e = scope("a", "c", Ok(&r)).unwrap_err();
    let (code, raw) = (e.code.as_deref(), e.said.as_str());
    assert_eq!(code, Some("not_same_group"));
    assert!(raw.contains("开发"), "原话说发件人在哪几组：{raw}");
}

#[test]
fn g2_several_groups_are_a_union() {
    let r = read(
        vec![
            group("g1", "甲", &["a", "b"]),
            group("g2", "乙", &["a", "d"]),
            group("g3", "丙", &["c"]),
        ],
        ok(),
    );
    assert_eq!(scope("a", "b", Ok(&r)), Ok(()));
    assert_eq!(scope("a", "d", Ok(&r)), Ok(()));
    assert_eq!(
        scope("a", "c", Ok(&r)).unwrap_err().code.as_deref(),
        Some("not_same_group")
    );
}

#[test]
fn g3_a_sender_in_no_group_reaches_anyone() {
    let r = read(vec![group("g1", "开发", &["b", "c"])], ok());
    assert_eq!(scope("a", "b", Ok(&r)), Ok(()));
    assert_eq!(scope("a", "z", Ok(&r)), Ok(()));
}

#[test]
fn g4_no_roster_is_refused_not_waved_through() {
    let e = scope("a", "b", Err("常驻没答 · 这台也没读成")).unwrap_err();
    let (code, raw) = (e.code.as_deref(), e.said.as_str());
    assert_eq!(code, Some("no_roster"));
    assert!(raw.contains("这台也没读成"));
}

#[test]
fn g5_this_machines_slice_unread_means_no_roster() {
    let r = read(
        vec![],
        Read::Failed {
            why: "注解文件读不懂".into(),
        },
    );
    assert_eq!(
        scope("a", "b", Ok(&r)).unwrap_err().code.as_deref(),
        Some("no_roster")
    );
    let r = read(vec![], Read::Unread);
    assert_eq!(
        scope("a", "b", Ok(&r)).unwrap_err().code.as_deref(),
        Some("no_roster")
    );
    let r = read(
        vec![],
        Read::Stale {
            why: "x".into(),
            at: "t".into(),
        },
    );
    assert_eq!(scope("a", "b", Ok(&r)), Ok(()), "上次所知也是一份名单");
}

/// G6 隐藏组不算范围：组员是规则判出来的，不是一伙 —— 只在隐藏组里的 a 照「不在任何组」发给谁都过；
/// 在隐藏组里同组的 a、b 不因此算同组（a 另在一个人起的组里时，发给只在隐藏组里的 b 照拒）。
#[test]
fn g6_the_hidden_group_is_not_a_scope() {
    let hidden = |sids: &[&str]| GroupRead {
        kind: cmd_wire::sessions::groups::GroupKind::Hidden,
        ..group(cmd_wire::sessions::groups::HIDDEN_GROUP, "h", sids)
    };
    let r = read(vec![hidden(&["a", "b"])], ok());
    assert_eq!(
        scope("a", "c", Ok(&r)),
        Ok(()),
        "只在隐藏组里 ⇒ 当不在任何组"
    );
    let r = read(vec![group("g1", "开发", &["a"]), hidden(&["a", "b"])], ok());
    assert_eq!(
        scope("a", "b", Ok(&r)).unwrap_err().code.as_deref(),
        Some("not_same_group"),
        "隐藏组里同组不算"
    );
}

/// G7 隐藏优先跟着走（名单是核心合好的那一份，`face_core::groups::merge`）：此刻在隐藏组的会话不算它注解上那个普通组的组员 ——
/// 发信方 h 在隐藏组 ⇒ 当不在任何组、发给谁都过；收信方 h 在隐藏组 ⇒ 普通组里的 a 发给它照拒。
#[test]
fn g7_a_session_in_the_hidden_group_is_not_in_its_user_groups() {
    use cmd_wire::sessions::groups::{GroupsHere, HereGroup, HereMember, HIDDEN_GROUP};
    use face_core::groups::{merge, Half};
    let row = |sid: &str, groups: &[&str]| HereMember {
        sid: sid.into(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned: false,
        face: member(cmd_wire::LOCAL, sid).face,
        facts: member(cmd_wire::LOCAL, sid).facts,
        rank: None,
        started: None,
        bar: true,
    };
    let rec = |id: &str| HereGroup {
        id: id.into(),
        name: id.into(),
        made: 1,
        named: 1,
        ..Default::default()
    };
    let here = GroupsHere {
        groups: vec![rec("g1"), rec(HIDDEN_GROUP)],
        members: vec![row("a", &["g1"]), row("h", &["g1", HIDDEN_GROUP])],
    };
    let r = merge(
        &[(Machine::named(cmd_wire::LOCAL), Half::Now(here))],
        vec![GroupsMachine {
            origin: Machine::named(cmd_wire::LOCAL),
            read: ok(),
        }],
    );
    assert_eq!(scope("h", "c", Ok(&r)), Ok(()), "在隐藏组 ⇒ 当不在任何组");
    assert_eq!(
        scope("a", "h", Ok(&r)).unwrap_err().code.as_deref(),
        Some("not_same_group"),
        "收信方在隐藏组 ⇒ 不算同组"
    );
}
