//! 组的待补（`history/groups_owed.rs`）的判据：没送到的那几台记一条、送到的消掉、照那台那一片判补不补。
//!
//! | # | 判据 |
//! |---|---|
//! | O1 | 改名没送到 E ⇒ E 那一组记一条（带名字与欠下时 E 那一片的 `named`）；再改名又没送到 ⇒ 盖掉已有的那条；送到了 ⇒ 消掉 |
//! | O2 | 解散 ⇒ 那一组欠各台的改名都消掉，没送到的那几台记一条解散 |
//! | O3 | 改名（不比两台的钟）：那台那一片那一组还是欠下时那个 `named` ⇒ 补；变了 ⇒ 丢；欠下时没有记录 · 此刻没有那一组 ⇒ 丢；旧欠账（带这一端那一刻 `named`、没有 `was`）读得进来、那一刻丢掉、判丢 |
//! | O4 | 解散：那台那一片还有那一组（记录或组员指着它）⇒ 补；都没有 ⇒ 丢 |
//! | O5 | 欠的那台已不在机器表 ⇒ 丢；落盘读回来是同一份 |
//! | O6 | 嵌套没送到 ⇒ 那一组记一条（带链与欠下时那一片那一组的父组计数）；还是那个计数 ⇒ 补、变了 · 没记录 ⇒ 丢；送到了 · 解散 ⇒ 消掉 |
//! | O7 | 拖动 · 关掉没送到 ⇒ 一条会话一句；拖动：那条的 rank 还是欠下时那个 ⇒ 补、改过 ⇒ 丢；关掉：那条还在那一片的栏上 ⇒ 补、不在栏上 · 不在那一片 ⇒ 丢；写成了 ⇒ 消掉 |
//! | O8 | ★ 第 1 版的文件照读；常驻起来时写回成第 2 版一次（原文留 `.v1`），已是这一版不再写 |
//! | O9 | 改名不碰同一台欠着的解散；解散 ⇒ 别的欠账里摆放进它的那一句只留 rank、链上有它的嵌套消掉（补发不把它在那台上复活） |

use super::*;
use cmd_wire::sessions::groups::{GroupsHere, HereGroup, HereMember, MemberFacts};
use cmd_wire::Machine;

fn m(name: &str) -> Machine {
    Machine::named(name)
}

fn rename(name: &str) -> Owe {
    Owe::Rename {
        name: name.into(),
        was: None,
    }
}

/// 哪台那一片都没有那一组的记录（`note` 的 `held`）。
fn none(_: &Machine) -> Option<i64> {
    None
}

fn slice(groups: &[(&str, i64)], member_in: &[&str]) -> GroupsHere {
    GroupsHere {
        groups: groups
            .iter()
            .map(|(id, named)| HereGroup {
                id: id.to_string(),
                name: "旧".into(),
                made: 1,
                named: *named,
                ..Default::default()
            })
            .collect(),
        members: vec![HereMember {
            sid: "s".into(),
            groups: member_in.iter().map(|g| g.to_string()).collect(),
            pinned: false,
            face: face_core::book::unseen(cmd_wire::cells::Words("f".into())),
            facts: MemberFacts {
                title: cmd_wire::cells::Words("t".into()),
                cwd: None,
                record: None,
                account: None,
                bg: false,
                at: None,
            },
            rank: None,
            started: None,
            bar: true,
        }],
    }
}

#[test]
fn o1_a_missed_rename_is_noted_overwritten_and_cleared_once_sent() {
    let mut o = Owed::default();
    note(&mut o, "g1", &[], &[m("E")], rename("乙"), none);
    assert_eq!(
        o.owed,
        vec![Debt {
            id: "g1".into(),
            machine: m("E"),
            what: rename("乙"),
        }]
    );
    note(&mut o, "g1", &[], &[m("E")], rename("丙"), none);
    assert_eq!(o.owed.len(), 1, "同一台同一组只留最新那条：{o:?}");
    assert_eq!(o.owed[0].what, rename("丙"));
    note(&mut o, "g1", &[m("E")], &[], rename("丁"), none);
    assert!(o.owed.is_empty(), "送到了 ⇒ 已欠的消掉：{o:?}");
}

#[test]
fn o2_dissolving_clears_every_rename_owed_for_that_group() {
    let mut o = Owed::default();
    note(&mut o, "g1", &[], &[m("E"), m("F")], rename("乙"), none);
    note(&mut o, "g2", &[], &[m("E")], rename("x"), none);
    note(&mut o, "g1", &[m("E")], &[m("G")], Owe::Dissolve, none);
    let left: Vec<(&str, String, &Owe)> = o
        .owed
        .iter()
        .map(|d| (d.id.as_str(), d.machine.to_string(), &d.what))
        .collect();
    assert_eq!(
        left,
        [
            ("g2", "E".to_string(), &rename("x")),
            ("g1", "G".to_string(), &Owe::Dissolve),
        ]
    );
}

/// ★ 补不补只拿那台的数跟那台的数比：`was` 是欠下时那台那一片那一组的 `named`（那台的钟）；这一端的钟一个都不看。
#[test]
fn o3_a_rename_is_due_only_while_that_slice_still_holds_what_it_held_when_owed() {
    let d = |was| Debt {
        id: "g1".into(),
        machine: m("E"),
        what: Owe::Rename {
            name: "乙".into(),
            was,
        },
    };
    assert_eq!(
        due(&d(Some(5)), &slice(&[("g1", 5)], &["g1"])),
        Due::Send,
        "那一片没被写过 ⇒ 补"
    );
    assert_eq!(
        due(&d(Some(5)), &slice(&[("g1", 6)], &["g1"])),
        Due::Drop,
        "那一片欠下之后被写过 ⇒ 丢"
    );
    assert_eq!(
        due(&d(None), &slice(&[("g1", 5)], &["g1"])),
        Due::Drop,
        "欠下时那一片没有记录"
    );
    assert_eq!(due(&d(Some(5)), &slice(&[("g2", 5)], &["g2"])), Due::Drop);
}

/// 记欠照各台填 `was`；没有这一格的旧欠账读得进来、判丢。
#[test]
fn o3b_each_debt_carries_that_slices_named_and_an_old_debt_without_it_is_dropped() {
    let mut o = Owed::default();
    note(&mut o, "g1", &[], &[m("E"), m("F")], rename("乙"), |x| {
        (*x == m("E")).then_some(7)
    });
    let was: Vec<Option<i64>> = o
        .owed
        .iter()
        .map(|d| match d.what {
            Owe::Rename { was, .. } => was,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(was, [Some(7), None]);
    let old: Owed = serde_json::from_value(serde_json::json!({
        "owed": [{"id": "g1", "machine": "E", "what": {"op": "rename", "name": "乙", "named": 10}}]
    }))
    .expect("旧欠账读得进来");
    assert_eq!(old.owed[0].what, rename("乙"));
    assert_eq!(due(&old.owed[0], &slice(&[("g1", 1)], &["g1"])), Due::Drop);
}

#[test]
fn o4_a_dissolve_is_due_while_the_group_is_still_there() {
    let d = Debt {
        id: "g1".into(),
        machine: m("E"),
        what: Owe::Dissolve,
    };
    assert_eq!(due(&d, &slice(&[("g1", 1)], &[])), Due::Send);
    assert_eq!(due(&d, &slice(&[], &["g1"])), Due::Send, "只有组员指着它");
    assert_eq!(due(&d, &slice(&[], &["g2"])), Due::Drop);
}

#[test]
fn o5_debts_for_machines_off_the_table_expire_and_the_file_round_trips() {
    let mut o = Owed::default();
    note(
        &mut o,
        "g1",
        &[],
        &[m("E"), m("gone")],
        rename("乙"),
        |_| Some(4),
    );
    let off = gone(&o, |name| name == "E");
    assert_eq!(off.len(), 1);
    assert_eq!(off[0].machine, m("gone"));
    let d = std::env::temp_dir().join(format!("ccm-owed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let own = crate::platform::fs::Own::issue_at(&d);
    edit_at(&crate::wire::spec::EndOwn::for_tests(own.clone()), |x| {
        *x = o.clone()
    })
    .expect("写得下");
    assert_eq!(load_at(&own), Some(o));
    let _ = std::fs::remove_dir_all(&d);
}

fn with_parent_rev(rev: u32) -> GroupsHere {
    let mut h = slice(&[("g1", 1)], &["g1"]);
    h.groups[0].parent_rev = rev;
    h
}

fn ranked(rank: Option<&str>, bar: bool) -> GroupsHere {
    let mut h = slice(&[], &[]);
    h.members[0].rank = rank.map(str::to_string);
    h.members[0].bar = bar;
    h
}

#[test]
fn o6_a_missed_nest_is_owed_with_the_parent_count_and_sent_only_while_it_is_unchanged() {
    let mut o = Owed::default();
    let chain = vec![HereGroup {
        id: "p".into(),
        name: "父".into(),
        ..Default::default()
    }];
    note_nest(&mut o, "g1", &[], &[m("E")], &chain, |_| Some(3));
    assert_eq!(o.owed.len(), 1);
    let d = &o.owed[0];
    assert!(
        matches!(&d.what, Owe::Nest { was: Some(3), chain: c } if c[0].id == "p"),
        "{d:?}"
    );
    assert_eq!(
        due(d, &with_parent_rev(3)),
        Due::Send,
        "那组的 parentRev 还是 was ⇒ 补"
    );
    assert_eq!(due(d, &with_parent_rev(4)), Due::Drop, "变了 ⇒ 丢");
    assert_eq!(
        due(d, &slice(&[], &["g1"])),
        Due::Drop,
        "那一片没有那一组的记录 ⇒ 丢"
    );
    assert!(
        matches!(resend_req(d), cmd_wire::sessions::groups::GroupsHereWriteReq::Nest { ref id, ref chain } if id == "g1" && chain.len() == 1)
    );
    note_nest(&mut o, "g1", &[m("E")], &[], &chain, |_| None);
    assert!(o.owed.is_empty(), "送到了 ⇒ 消掉");
    note_nest(&mut o, "g1", &[], &[m("E")], &chain, |_| Some(1));
    note(&mut o, "g1", &[], &[m("F")], Owe::Dissolve, none);
    assert!(
        o.owed.iter().all(|d| !matches!(d.what, Owe::Nest { .. })),
        "解散 ⇒ 那一组欠各台的嵌套都消掉：{o:?}"
    );
}

#[test]
fn o7_a_missed_drag_and_close_are_owed_per_session_and_judged_on_that_sessions_slice() {
    use cmd_wire::sessions::groups::{GroupsHereWriteReq, Placed};
    let mut o = Owed::default();
    let place = GroupsHereWriteReq::Place {
        items: vec![Placed {
            sid: "s".into(),
            rank: Some("k".into()),
            join: None,
            leave: None,
        }],
        chain: vec![],
    };
    note_bar(&mut o, &[], &[(m("E"), place)], |_, _| Some("f".into()));
    assert_eq!(o.owed.len(), 1);
    let d = o.owed[0].clone();
    assert_eq!(d.id, "s", "一条会话一句");
    assert_eq!(
        due(&d, &ranked(Some("f"), true)),
        Due::Send,
        "那条的 rank 还是欠下时那个 ⇒ 补"
    );
    assert_eq!(
        due(&d, &ranked(Some("g"), true)),
        Due::Drop,
        "被别处改过 ⇒ 丢"
    );
    note_bar(&mut o, &[(m("E"), vec!["s".into()])], &[], |_, _| None);
    assert!(o.owed.is_empty(), "那一台那一条写成了 ⇒ 消掉");
    note_bar(
        &mut o,
        &[],
        &[(
            m("E"),
            GroupsHereWriteReq::Dismiss {
                sids: vec!["s".into()],
            },
        )],
        |_, _| None,
    );
    let d = o.owed[0].clone();
    assert_eq!(d.what, Owe::Dismiss);
    assert_eq!(
        due(&d, &ranked(None, true)),
        Due::Send,
        "还在那一片的栏上 ⇒ 补"
    );
    assert_eq!(
        due(&d, &ranked(None, false)),
        Due::Drop,
        "在那一片、不在栏上 ⇒ 丢"
    );
    let mut gone_from = slice(&[], &[]);
    gone_from.members.clear();
    assert_eq!(due(&d, &gone_from), Due::Drop, "那一片没有那一条 ⇒ 丢");
}

#[test]
fn o8_a_version_1_file_reads_and_is_written_back_once_on_start() {
    let d = test_home::scratch("owed-v1");
    let own = crate::platform::fs::Own::issue_at(&d);
    let file = own.at_home(DOC.rel).unwrap();
    std::fs::create_dir_all(file.as_path().parent().unwrap()).unwrap();
    std::fs::write(
        file.as_path(),
        r#"{"version":1,"owed":[{"id":"g1","machine":"E","what":{"op":"rename","name":"乙","was":4}}]}"#,
    )
    .unwrap();
    let read = load_at(&own).expect("第 1 版读得懂");
    assert_eq!(read.owed.len(), 1);
    assert!(upgrade_on_start(&own).unwrap(), "旧版 ⇒ 写回一次");
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file.as_path()).unwrap()).unwrap();
    assert_eq!(v["version"], 2, "写回成第 2 版");
    let mut backup = file.as_path().as_os_str().to_owned();
    backup.push(".v1");
    assert!(std::path::Path::new(&backup).exists(), "原文留成 .v1");
    assert!(!upgrade_on_start(&own).unwrap(), "已是这一版 ⇒ 不再写");
    assert_eq!(load_at(&own), Some(read));
}

#[test]
fn o9_a_dissolve_owed_survives_a_later_rename_and_strips_itself_from_other_debts() {
    let mut o = Owed::default();
    note(&mut o, "g1", &[], &[m("M")], Owe::Dissolve, none);
    note(&mut o, "g1", &[], &[m("M")], rename("乙"), none);
    assert!(
        o.owed.iter().any(|d| d.what == Owe::Dissolve),
        "改名不碰欠着的解散：{o:?}"
    );
    let g1 = HereGroup {
        id: "g1".into(),
        name: "甲".into(),
        ..Default::default()
    };
    let mut o = Owed::default();
    o.owed.push(Debt {
        id: "s".into(),
        machine: m("E"),
        what: Owe::Place {
            rank: Some("k".into()),
            join: Some("g1".into()),
            leave: None,
            chain: vec![g1.clone()],
            was: None,
        },
    });
    o.owed.push(Debt {
        id: "g2".into(),
        machine: m("E"),
        what: Owe::Nest {
            chain: vec![g1],
            was: Some(1),
        },
    });
    note(&mut o, "g1", &[], &[m("F")], Owe::Dissolve, none);
    assert!(
        matches!(&o.owed[0].what, Owe::Place { join: None, chain, rank: Some(_), .. } if chain.is_empty()),
        "摆放进它的那一句只留 rank：{o:?}"
    );
    assert!(
        !o.owed.iter().any(|d| d.id == "g2"),
        "链上有它的嵌套消掉（补发会把它抄回去）：{o:?}"
    );
    // 摆放进它的子组：照旧进子组，链上只是不再带它。
    let mut o = Owed::default();
    let rec = |id: &str| HereGroup {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    o.owed.push(Debt {
        id: "s".into(),
        machine: m("E"),
        what: Owe::Place {
            rank: None,
            join: Some("c".into()),
            leave: None,
            chain: vec![rec("c"), rec("g1"), rec("p")],
            was: None,
        },
    });
    note(&mut o, "g1", &[], &[m("F")], Owe::Dissolve, none);
    assert!(
        matches!(&o.owed[0].what, Owe::Place { join: Some(j), chain, .. } if j == "c" && chain.iter().map(|g| g.id.as_str()).collect::<Vec<_>>() == ["c", "p"]),
        "{o:?}"
    );
}
