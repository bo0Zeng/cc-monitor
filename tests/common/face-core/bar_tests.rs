//! 会话栏成品（`face_core::bar`）的判据：桌面本机后端与手机核心调同一份 `groups::merge` 出的栏。
//!
//! 1. `between` 铸出的串严格夹在两串之间、任一边缺也成，反复往同一处插也一直成立；`rank_ok` 只认字母表里的、不以 `0` 收尾的、不过长的。
//! 2. 顺序：固定的置顶 → 有 rank 的照 rank → 没有的照起始时刻。
//! 3. 组落在它最前那一条组员的位置、组员挨着；嵌套逐层聚拢。
//! 4. 隐藏组恒在最后、缺省收着；一条在几组只画一处（先序里头一个直属含它的组）。
//! 5. 机器标签只在栏跨了不止一台时出、本机的不带。
//! 6. `plan`：插到某条前后 ⇒ rank 夹在那一层前后两项之间，被拖那条写在它自己那台（跨台）。
//! 7. 前一项没 rank ⇒ 先给它（与排在它前面没 rank 的）补上。
//! 8. 拖进组 · 拖出组 ⇒ 进出那一组、rank 落在那一层。
//! 9. 落在一条上 ⇒ 两条起一个新组：同目录叫目录名，不然「分组 N」（N ＝ 现有默认名的最大号 ＋1）；隐藏组里不起。
//! 10. 整组挪：嵌进目标那一组、组内先后不变；嵌进自己的子树 ⇒ 拒。
//! 11. 拖的不在栏上 · 放到自己身上 ⇒ 拒。
//! 12. 拖到顶层末尾：定界不拿恒排最后的隐藏组。
//! 13. 拖进栏上空着的组：落在最后，不落回中间。
//! 14. 起新组的默认名照组名的规矩截。

use super::*;
use crate::groups::{merge, Half};
use cmd_wire::cells::Words;
use cmd_wire::files::batch::SessionItem;
use cmd_wire::sessions::groups::{GroupsHere, GroupsRead, HereGroup, HereMember, MemberFacts};
use copy_core::copy_text;

fn m(name: &str) -> Machine {
    Machine::named(name)
}

fn local() -> Machine {
    Machine::named(cmd_wire::LOCAL)
}

fn grp(id: &str, made: i64, parent: Option<&str>) -> HereGroup {
    HereGroup {
        id: id.into(),
        name: format!("名-{id}"),
        made,
        named: 1,
        parent: parent.map(str::to_string),
        parent_rev: u32::from(parent.is_some()),
        ..Default::default()
    }
}

fn named(id: &str, name: &str, made: i64) -> HereGroup {
    HereGroup {
        name: name.into(),
        ..grp(id, made, None)
    }
}

/// 一条在栏上的会话。
fn tab(sid: &str, groups: &[&str], rank: Option<&str>) -> HereMember {
    HereMember {
        sid: sid.into(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned: false,
        face: crate::book::unseen(Words(format!("face-{sid}"))),
        facts: MemberFacts {
            title: Words(format!("标题-{sid}")),
            cwd: Some(format!("/w/{sid}")),
            record: None,
            account: None,
            bg: false,
            at: None,
        },
        rank: rank.map(str::to_string),
        started: Some(100),
        bar: true,
    }
}

fn started(mut t: HereMember, at: i64) -> HereMember {
    t.started = Some(at);
    t
}

fn pinned(mut t: HereMember) -> HereMember {
    t.pinned = true;
    t
}

fn in_dir(mut t: HereMember, dir: &str) -> HereMember {
    t.facts.cwd = Some(dir.into());
    t
}

fn read(slices: &[(Machine, GroupsHere)]) -> GroupsRead {
    let halves: Vec<(Machine, Half)> = slices
        .iter()
        .map(|(o, h)| (o.clone(), Half::Now(h.clone())))
        .collect();
    merge(&halves, Vec::new())
}

fn one(groups: Vec<HereGroup>, members: Vec<HereMember>) -> Vec<(Machine, GroupsHere)> {
    vec![(local(), GroupsHere { groups, members })]
}

/// 栏照画的先后：组头 `G:id@缩进`（收着的带 `*`）· 标签 `sid@缩进`（带机器标签的 `sid[台]@缩进`）。
fn rows(r: &GroupsRead) -> Vec<String> {
    r.bar
        .iter()
        .map(|row| match row {
            BarRow::Group { id, indent, folded } => {
                format!("G:{id}{}@{indent}", if *folded { "*" } else { "" })
            }
            BarRow::Tab(t) => match &t.machine {
                Some(mn) => format!("{}[{mn}]@{}", t.sid, t.indent),
                None => format!("{}@{}", t.sid, t.indent),
            },
        })
        .collect()
}

fn item(o: &Machine, sid: &str) -> SessionItem {
    SessionItem {
        machine: o.clone(),
        sid: sid.parse().unwrap(),
    }
}

/// 照计划改各片（rank · 进出组 · 新组记 id `new` · 嵌套），再合一次。
fn applied(mut slices: Vec<(Machine, GroupsHere)>, p: &Plan) -> GroupsRead {
    if let Some((id, into)) = &p.nest {
        for (_, h) in &mut slices {
            for g in h.groups.iter_mut().filter(|g| g.id == *id) {
                g.parent = into.clone();
                g.parent_rev += 1;
            }
        }
    }
    for mv in &p.moves {
        let (_, h) = slices
            .iter_mut()
            .find(|(o, _)| *o == mv.origin)
            .expect("那台在");
        if let Some(Join::Found) = mv.join {
            let f = p.found.as_ref().expect("起新组");
            if !h.groups.iter().any(|g| g.id == "new") {
                h.groups.push(HereGroup {
                    name: f.name.clone(),
                    ..grp("new", 99, f.parent.as_deref())
                });
            }
        }
        let t = h
            .members
            .iter_mut()
            .find(|x| x.sid == mv.sid)
            .expect("那条在");
        if let Some(r) = &mv.rank {
            t.rank = Some(r.clone());
        }
        if let Some(l) = &mv.leave {
            t.groups.retain(|g| g != l);
        }
        match &mv.join {
            Some(Join::Group(g)) => t.groups.push(g.clone()),
            Some(Join::Found) => t.groups.push("new".into()),
            None => {}
        }
    }
    read(&slices)
}

fn ranks_of(p: &Plan) -> Vec<(String, Option<String>)> {
    p.moves
        .iter()
        .map(|x| (x.sid.clone(), x.rank.clone()))
        .collect()
}

#[test]
fn between_mints_strictly_inside_and_rank_ok_knows_the_alphabet() {
    let mid = between(None, None);
    assert!(rank_ok(&mid), "{mid}");
    let r = between(None, Some("1"));
    assert!(rank_ok(&r) && r.as_str() < "1", "{r}");
    let r = between(Some("z"), None);
    assert!(rank_ok(&r) && r.as_str() > "z", "{r}");
    let mut lo = "a".to_string();
    for _ in 0..60 {
        let r = between(Some(&lo), Some("b"));
        assert!(lo < r && r.as_str() < "b" && rank_ok(&r), "{lo} < {r} < b");
        lo = r;
    }
    let mut hi = "b".to_string();
    for _ in 0..60 {
        let r = between(Some("a"), Some(&hi));
        assert!("a" < r.as_str() && r < hi && rank_ok(&r), "a < {r} < {hi}");
        hi = r;
    }
    for bad in ["", "a0", "a-", "中"] {
        assert!(!rank_ok(bad), "{bad:?}");
    }
    assert!(!rank_ok(&"V".repeat(RANK_MAX + 1)));
}

#[test]
fn pinned_lead_then_ranked_then_unranked_by_start() {
    let r = read(&one(
        vec![],
        vec![
            tab("a", &[], Some("m")),
            started(tab("b", &[], None), 5),
            pinned(tab("c", &[], Some("z"))),
            tab("d", &[], Some("c")),
            started(tab("e", &[], None), 1),
        ],
    ));
    assert_eq!(rows(&r), ["c@0", "d@0", "a@0", "e@0", "b@0"]);
}

#[test]
fn a_group_sits_at_its_first_member_and_nests_level_by_level() {
    let r = read(&one(
        vec![grp("g1", 1, None), grp("g2", 2, Some("g1"))],
        vec![
            tab("x", &["g1"], Some("b")),
            tab("y", &["g2"], Some("d")),
            tab("z", &[], Some("a")),
            tab("w", &[], Some("c")),
            tab("v", &["g1"], Some("e")),
        ],
    ));
    assert_eq!(
        rows(&r),
        ["z@0", "G:g1@0", "x@1", "G:g2@1", "y@2", "v@1", "w@0"]
    );
}

#[test]
fn the_hidden_group_is_last_and_folded_and_a_tab_in_two_groups_shows_once() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let r = read(&one(
        vec![
            grp("g1", 1, None),
            grp("g2", 2, None),
            grp(HIDDEN_GROUP, 0, None),
        ],
        vec![
            tab("a", &["g2", "g1"], Some("b")),
            tab("h", &[HIDDEN_GROUP], Some("a")),
        ],
    ));
    assert_eq!(rows(&r), ["G:g1@0", "a@1", "G:hidden*@0", "h@1"]);
}

#[test]
fn a_machine_label_only_when_the_bar_spans_machines() {
    let solo = read(&[(
        m("E"),
        GroupsHere {
            groups: vec![],
            members: vec![tab("e", &[], Some("b"))],
        },
    )]);
    assert_eq!(rows(&solo), ["e@0"], "只一台 ⇒ 不带");
    let two = read(&[
        (
            local(),
            GroupsHere {
                groups: vec![],
                members: vec![tab("a", &[], Some("a"))],
            },
        ),
        (
            m("E"),
            GroupsHere {
                groups: vec![],
                members: vec![tab("e", &[], Some("b"))],
            },
        ),
    ]);
    assert_eq!(
        rows(&two),
        ["a@0", "e[E]@0"],
        "本机的不带、别台的带那台名字"
    );
    let empty_here = read(&[
        (
            local(),
            GroupsHere {
                groups: vec![],
                members: vec![],
            },
        ),
        (
            m("E"),
            GroupsHere {
                groups: vec![],
                members: vec![tab("e", &[], Some("b"))],
            },
        ),
    ]);
    assert_eq!(
        rows(&empty_here),
        ["e@0"],
        "答了的台不止一台、栏上的会话只在一台 ⇒ 不带"
    );
}

#[test]
fn moving_before_a_tab_mints_between_its_neighbours_on_the_tabs_own_machine() {
    let slices = vec![
        (
            local(),
            GroupsHere {
                groups: vec![],
                members: vec![tab("a", &[], Some("b"))],
            },
        ),
        (
            m("E"),
            GroupsHere {
                groups: vec![],
                members: vec![tab("b", &[], Some("d")), tab("c", &[], Some("f"))],
            },
        ),
    ];
    let r = read(&slices);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "a")],
        },
        &BarTo::Before {
            item: item(&m("E"), "c"),
        },
    )
    .unwrap();
    assert_eq!(p.moves.len(), 1);
    let mv = &p.moves[0];
    assert_eq!(
        (mv.origin.clone(), mv.sid.as_str()),
        (local(), "a"),
        "写在被拖那条自己那台"
    );
    let rank = mv.rank.clone().unwrap();
    assert!("d" < rank.as_str() && rank.as_str() < "f", "{rank}");
    assert_eq!(
        rows(&applied(slices.clone(), &p)),
        ["b[E]@0", "a@0", "c[E]@0"]
    );
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&m("E"), "c")],
        },
        &BarTo::Before {
            item: item(&local(), "a"),
        },
    )
    .unwrap();
    assert_eq!(p.moves[0].origin, m("E"));
    assert_eq!(rows(&applied(slices, &p)), ["c[E]@0", "a@0", "b[E]@0"]);
}

#[test]
fn an_unranked_tab_before_the_drop_gets_a_rank_first() {
    let slices = one(
        vec![],
        vec![
            tab("a", &[], Some("b")),
            started(tab("u1", &[], None), 1),
            started(tab("u2", &[], None), 2),
            tab("x", &[], Some("d")),
        ],
    );
    let r = read(&slices);
    assert_eq!(rows(&r), ["a@0", "x@0", "u1@0", "u2@0"]);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "x")],
        },
        &BarTo::After {
            item: item(&local(), "u1"),
        },
    )
    .unwrap();
    let got = ranks_of(&p);
    assert!(
        got.iter().any(|(s, r)| s == "u1" && r.is_some()),
        "u1 先补 rank：{got:?}"
    );
    assert_eq!(rows(&applied(slices, &p)), ["a@0", "u1@0", "x@0", "u2@0"]);
}

#[test]
fn dragging_into_a_group_and_back_out_moves_membership_with_the_rank() {
    let slices = one(
        vec![grp("g1", 1, None)],
        vec![
            tab("x", &["g1"], Some("b")),
            tab("y", &[], Some("a")),
            tab("z", &[], Some("c")),
        ],
    );
    let r = read(&slices);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "y")],
        },
        &BarTo::Into { group: "g1".into() },
    )
    .unwrap();
    assert_eq!(
        (p.moves[0].join.clone(), p.moves[0].leave.clone()),
        (Some(Join::Group("g1".into())), None)
    );
    assert_eq!(
        rows(&applied(slices.clone(), &p)),
        ["G:g1@0", "x@1", "y@1", "z@0"]
    );
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "x")],
        },
        &BarTo::Before {
            item: item(&local(), "z"),
        },
    )
    .unwrap();
    assert_eq!(
        (p.moves[0].join.clone(), p.moves[0].leave.clone()),
        (None, Some("g1".into()))
    );
    assert_eq!(rows(&applied(slices, &p)), ["y@0", "x@0", "z@0"]);
}

#[test]
fn dropping_onto_a_tab_founds_a_group_named_by_the_shared_dir_or_the_next_default() {
    let same = one(
        vec![],
        vec![
            in_dir(tab("a", &[], Some("b")), "/w/proj"),
            in_dir(tab("b", &[], Some("d")), "/w/proj"),
            tab("c", &[], Some("c")),
        ],
    );
    let r = read(&same);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "b")],
        },
        &BarTo::Onto {
            item: item(&local(), "a"),
        },
    )
    .unwrap();
    assert_eq!(
        p.found,
        Some(Found {
            name: "proj".into(),
            parent: None
        })
    );
    assert_eq!(
        rows(&applied(same, &p)),
        ["G:new@0", "a@1", "b@1", "c@0"],
        "新组落在 a 那一格"
    );
    let two = copy_text("tabDrop.group.defaultName", &[("n", "2")]);
    let differ = one(
        vec![named("g1", &two, 1)],
        vec![
            tab("a", &[], Some("b")),
            tab("b", &[], Some("d")),
            tab("k", &["g1"], Some("z")),
        ],
    );
    let p = plan(
        &read(&differ),
        &BarWhat::Tabs {
            items: vec![item(&local(), "b")],
        },
        &BarTo::Onto {
            item: item(&local(), "a"),
        },
    )
    .unwrap();
    assert_eq!(
        p.found.map(|f| f.name),
        Some(copy_text("tabDrop.group.defaultName", &[("n", "3")]))
    );
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let hid = one(
        vec![grp(HIDDEN_GROUP, 0, None)],
        vec![
            tab("h", &[HIDDEN_GROUP], Some("b")),
            tab("b", &[], Some("d")),
        ],
    );
    assert_eq!(
        plan(
            &read(&hid),
            &BarWhat::Tabs {
                items: vec![item(&local(), "b")],
            },
            &BarTo::Onto {
                item: item(&local(), "h"),
            },
        ),
        Err(PlanRefused::Hidden)
    );
}

#[test]
fn moving_a_whole_group_nests_it_and_keeps_its_order() {
    let slices = one(
        vec![grp("g1", 1, None), grp("g2", 2, None)],
        vec![
            tab("x", &["g1"], Some("b")),
            tab("y", &["g1"], Some("c")),
            tab("z", &["g2"], Some("a")),
            tab("w", &[], Some("d")),
        ],
    );
    let r = read(&slices);
    assert_eq!(rows(&r), ["G:g2@0", "z@1", "G:g1@0", "x@1", "y@1", "w@0"]);
    let p = plan(
        &r,
        &BarWhat::Group { id: "g1".into() },
        &BarTo::Into { group: "g2".into() },
    )
    .unwrap();
    assert_eq!(p.nest, Some(("g1".into(), Some("g2".into()))));
    assert_eq!(
        rows(&applied(slices.clone(), &p)),
        ["G:g2@0", "z@1", "G:g1@1", "x@2", "y@2", "w@0"]
    );
    let p = plan(
        &r,
        &BarWhat::Group { id: "g1".into() },
        &BarTo::After {
            item: item(&local(), "w"),
        },
    )
    .unwrap();
    assert_eq!(p.nest, None, "本就在顶层");
    assert_eq!(
        rows(&applied(slices.clone(), &p)),
        ["G:g2@0", "z@1", "w@0", "G:g1@0", "x@1", "y@1"]
    );
    let nested = one(
        vec![grp("g1", 1, None), grp("g2", 2, Some("g1"))],
        vec![tab("x", &["g1"], Some("b")), tab("z", &["g2"], Some("c"))],
    );
    assert_eq!(
        plan(
            &read(&nested),
            &BarWhat::Group { id: "g1".into() },
            &BarTo::Into { group: "g2".into() },
        ),
        Err(PlanRefused::Nest(crate::groups::NestRefused::Cycle))
    );
}

#[test]
fn a_drag_of_something_not_on_the_bar_or_onto_itself_is_refused() {
    let slices = one(vec![], vec![tab("a", &[], Some("b"))]);
    let r = read(&slices);
    assert_eq!(
        plan(
            &r,
            &BarWhat::Tabs {
                items: vec![item(&local(), "nope")],
            },
            &BarTo::Top,
        ),
        Err(PlanRefused::NotOnBar)
    );
    assert_eq!(
        plan(
            &r,
            &BarWhat::Tabs {
                items: vec![item(&local(), "a")],
            },
            &BarTo::Before {
                item: item(&local(), "a"),
            },
        ),
        Err(PlanRefused::Itself)
    );
}

/// 12. 拖到顶层末尾、栏上有隐藏组：定界不拿恒排最后的隐藏组那一项，落在最后一个看得见的项后面。
#[test]
fn dropping_at_the_end_of_the_top_ignores_the_hidden_group_that_always_sits_last() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let slices = one(
        vec![grp(HIDDEN_GROUP, 0, None)],
        vec![
            tab("h", &[HIDDEN_GROUP], Some("1")),
            tab("a", &[], Some("b")),
            tab("x", &[], Some("d")),
        ],
    );
    let r = read(&slices);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "a")],
        },
        &BarTo::Top,
    )
    .unwrap();
    assert_eq!(
        rows(&applied(slices, &p)),
        ["x@0", "a@0", "G:hidden*@0", "h@1"],
        "{p:?}"
    );
}

/// 13. 拖进一个栏上空着的组：落在同一档已有的 rank 后面，不落回栏中间。
#[test]
fn dragging_into_an_empty_group_lands_after_everything_else() {
    let slices = one(
        vec![grp("g1", 1, None)],
        vec![
            tab("a", &[], Some("1")),
            tab("x", &["g1"], Some("2")),
            tab("y", &[], Some("z")),
        ],
    );
    let r = read(&slices);
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "a")],
        },
        &BarTo::Into { group: "g1".into() },
    )
    .unwrap();
    let rank = p.moves[0].rank.clone().unwrap();
    assert!(rank.as_str() > "2", "接在组里那一条后面：{rank}");
    let p = plan(
        &r,
        &BarWhat::Tabs {
            items: vec![item(&local(), "x")],
        },
        &BarTo::Into { group: "g1".into() },
    )
    .unwrap();
    let rank = p.moves[0].rank.clone().unwrap();
    assert!(
        rank.as_str() > "z",
        "被拖的就是那组仅有的一条 ⇒ 落在全栏最后：{rank}"
    );
}

/// 14. 起新组的默认名照组名的规矩：目录名去掉控制字符、截到 `NAME_MAX` 个字。
#[test]
fn a_founded_group_name_from_a_long_dir_is_cut_to_the_name_limit() {
    let long = "长".repeat(crate::groups::NAME_MAX + 20);
    let dir = format!("/w/{long}\u{7}");
    let slices = one(
        vec![],
        vec![
            in_dir(tab("a", &[], Some("b")), &dir),
            in_dir(tab("b", &[], Some("d")), &dir),
        ],
    );
    let p = plan(
        &read(&slices),
        &BarWhat::Tabs {
            items: vec![item(&local(), "b")],
        },
        &BarTo::Onto {
            item: item(&local(), "a"),
        },
    )
    .unwrap();
    let name = p.found.unwrap().name;
    assert_eq!(name.chars().count(), crate::groups::NAME_MAX);
    assert!(!name.chars().any(char::is_control));
}
