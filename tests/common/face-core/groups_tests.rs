//! 几台的组合成一份（`face_core::groups::merge`）的判据：本机后端 `groups-read` 与手机核心调的是这一份。
//!
//! 1. 同一组在两片里 ⇒ 并成一组：名字取 `named` 新的那片（不照问的先后），`made` 取最早，组员照问的台序接。
//! 2. 同一刻起的名字 ⇒ 这一问答了的那片优先于上次所知那片。
//! 3. 上次所知那片的组员画成看不见那一张（那一句是调用方交的离线那一句），不冒充在跑；固定的另出一列。
//! 4. 哪一片都没有记录、只有组员指着的组 ⇒ 照出、名字缺；组照建的先后排、没记录的排最后。
//! 7. 组里套组：先序 · `parent` · `depth`；两端各嵌对方成环 ⇒ 父组计数（再时刻 · id）最新的那一组上到顶层；并发超深 ⇒ 超出那层上到顶层。
//! 8. 改动计数赢过时刻：漏了一次写的那一片计数小，钟快也输。
//! 9. `into` 不含自己与子树、不含嵌进去会超深的、不含隐藏组；隐藏组 `can.nest` 不能；`can.top` 只嵌着的用户组有、值同 `can.nest`。
//! 10. 组头计数按整棵子树（同一条只数一次）；`members` 只列直属组员。
//! 11. `nest_chain`：拒环 · 拒超深 · 拒隐藏 · 拒没记录的目标；交近的在前的链。
//! 12. 旧后端那一片少了新格 ⇒ 读成顶层 · 计数 0 · 在栏上。

use super::*;
use cmd_wire::cells::Words;
use cmd_wire::sessions::groups::{GroupKnown, GroupsHere, HereGroup, HereMember, MemberFacts};
use cmd_wire::Machine;

fn rec(id: &str, name: &str, made: i64, named: i64) -> HereGroup {
    HereGroup {
        id: id.into(),
        name: name.into(),
        made,
        named,
        ..Default::default()
    }
}

/// 嵌在 `parent` 底下的一组（父组改过 `rev` 次、最后一次在 `at`）。
fn under(id: &str, made: i64, parent: &str, rev: u32, at: i64) -> HereGroup {
    HereGroup {
        parent: Some(parent.into()),
        parent_rev: rev,
        parented: at,
        ..rec(id, &format!("名-{id}"), made, 1)
    }
}

fn member(sid: &str, groups: &[&str], pinned: bool) -> HereMember {
    HereMember {
        sid: sid.into(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        pinned,
        face: crate::book::unseen(Words(format!("face-{sid}"))),
        facts: MemberFacts {
            title: Words(format!("标题-{sid}")),
            cwd: None,
            record: None,
            account: None,
            bg: false,
            at: None,
        },
        rank: None,
        started: None,
        bar: true,
    }
}

fn slice(groups: Vec<HereGroup>, members: Vec<HereMember>) -> GroupsHere {
    GroupsHere { groups, members }
}

fn m(name: &str) -> Machine {
    Machine::named(name)
}

#[test]
fn one_group_across_two_slices_is_one_group_named_by_the_newest_slice() {
    let c = slice(
        vec![rec("g1", "甲", 5, 5)],
        vec![member("c", &["g1"], false)],
    );
    let e = slice(
        vec![rec("g1", "乙", 7, 9)],
        vec![member("e", &["g1"], false)],
    );
    let got = merge(
        &[(m("C"), Half::Now(c)), (m("E"), Half::Now(e))],
        Vec::new(),
    );
    assert_eq!(got.groups.len(), 1, "同一个组 id 并成一组：{got:?}");
    let g = &got.groups[0];
    assert_eq!(g.id, "g1");
    assert_eq!(g.name.as_deref(), Some("乙"), "名字取 named 新的那片");
    assert_eq!(g.title.0, "乙");
    assert_eq!(g.named, Some(9));
    assert_eq!(g.made, Some(5), "建组时刻取最早的");
    assert_eq!(g.known, GroupKnown::Now);
    let who: Vec<(String, &str)> = g
        .members
        .iter()
        .map(|x| (x.origin.to_string(), x.sid.as_str()))
        .collect();
    assert_eq!(
        who,
        [("C".to_string(), "c"), ("E".to_string(), "e")],
        "组员照问的台序"
    );
}

#[test]
fn at_the_same_instant_the_slice_that_answered_now_wins() {
    let before = slice(vec![rec("g1", "旧片", 1, 4)], vec![]);
    let now = slice(vec![rec("g1", "这一问", 1, 4)], vec![]);
    let got = merge(
        &[
            (
                m("B"),
                Half::Before {
                    here: before,
                    at: Words("刚才".into()),
                    offline: Words("B 离线".into()),
                },
            ),
            (m("C"), Half::Now(now)),
        ],
        Vec::new(),
    );
    assert_eq!(got.groups[0].name.as_deref(), Some("这一问"));
    assert_eq!(got.groups[0].known, GroupKnown::Now);
}

#[test]
fn last_known_members_wear_the_unseen_face_with_the_given_line_and_pins_list_apart() {
    let before = slice(
        vec![rec("g1", "甲", 1, 1)],
        vec![member("b", &["g1"], true)],
    );
    let got = merge(
        &[(
            m("B"),
            Half::Before {
                here: before,
                at: Words("刚才".into()),
                offline: Words("B 离线".into()),
            },
        )],
        Vec::new(),
    );
    let g = &got.groups[0];
    assert_eq!(
        g.known,
        GroupKnown::Before {
            at: Words("刚才".into())
        }
    );
    assert_eq!(
        g.members[0].face,
        crate::book::unseen(Words("B 离线".into()))
    );
    assert_eq!(got.pinned.len(), 1, "固定的另出一列");
    assert_eq!(got.pinned[0].sid, "b");
}

#[test]
fn a_group_only_members_point_at_is_listed_nameless_and_last() {
    let c = slice(
        vec![rec("g2", "乙", 3, 3)],
        vec![member("c", &["g9"], false), member("d", &["g2"], false)],
    );
    let got = merge(&[(m("C"), Half::Now(c)), (m("D"), Half::None)], Vec::new());
    let ids: Vec<&str> = got.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["g2", "g9"]);
    let g9 = &got.groups[1];
    assert_eq!(g9.name, None);
    assert_eq!(g9.known, GroupKnown::Unknown);
    assert_eq!(
        g9.title.0,
        copy_core::copy_text("beGroups.name.unknown", &[])
    );
    assert_eq!(g9.members.len(), 1, "组员不漏");
}

/// 5. 组头在等人的分两颗：待答请求那几条 ⇒「待答请求 n」（点 `asks`），答不了的 ⇒「需手动 n」（点 `needs-you`），各数各的；
///    先后：待答请求 · 需手动 · 在跑 · 后台。只有一种 ⇒ 只出那一颗，不拿另一种冒充。
#[test]
fn the_waiting_chips_are_two_asks_before_needs() {
    let waiting = |sid: &str, dot: SessionDot, name: String| {
        let mut x = member(sid, &["g1"], false);
        x.face.dot = dot;
        x.face.name = Words(name);
        x
    };
    let asks = || copy_text("needs.asks.title", &[]);
    let manual = || copy_text("beSession.needs.unknown", &[]);
    let chip = |members: Vec<HereMember>| {
        let got = merge(
            &[(
                m("C"),
                Half::Now(slice(vec![rec("g1", "甲", 1, 1)], members)),
            )],
            Vec::new(),
        );
        got.groups[0]
            .counts
            .iter()
            .map(|c| (c.dot, c.n, c.word.0.clone(), c.text.0.clone()))
            .collect::<Vec<_>>()
    };
    let asks_n = |n: &str| copy_text("beGroups.count.asks", &[("n", n)]);
    let needs_n = |n: &str| copy_text("beGroups.count.needs", &[("n", n)]);
    let mut running = member("r", &["g1"], false);
    running.face.dot = SessionDot::Running;
    running.face.name = Words("核心·在跑".into());
    assert_eq!(
        chip(vec![
            running.clone(),
            waiting("b", SessionDot::NeedsYou, manual()),
            waiting("a", SessionDot::Asks, asks()),
            waiting("c", SessionDot::Asks, asks()),
        ]),
        vec![
            (SessionDot::Asks, 2, asks(), asks_n("2")),
            (SessionDot::NeedsYou, 1, manual(), needs_n("1")),
            (
                SessionDot::Running,
                1,
                "核心·在跑".to_string(),
                copy_text("beGroups.count.running", &[("n", "1")])
            ),
        ],
        "两条答得了 · 一条答不了 · 一条在跑 ⇒ 待答请求 2 · 需手动 1 · 在跑 1"
    );
    assert_eq!(
        chip(vec![waiting("a", SessionDot::Asks, asks())]),
        vec![(SessionDot::Asks, 1, asks(), asks_n("1"))],
        "只有答得了的那一条 ⇒ 只出待答请求那一颗"
    );
    assert_eq!(
        chip(vec![waiting("b", SessionDot::NeedsYou, manual())]),
        vec![(SessionDot::NeedsYou, 1, manual(), needs_n("1"))],
        "只有答不了的那一条 ⇒ 只出需手动那一颗"
    );
}

/// 5. 隐藏组（保留 id `hidden`）：各台那一片里的合成一组、排在最后（哪怕它建得最早）、`kind = hidden`、
/// 改名 · 解散两格都是「不能」且带那一句；组头计数照常数。别的组 `kind = user`、两格都能。
#[test]
fn the_hidden_group_merges_into_one_last_and_cannot_be_renamed_or_dissolved() {
    use cmd_wire::frame::Allow;
    use cmd_wire::sessions::groups::{GroupKind, HIDDEN_GROUP};
    let hidden = |name: &str| rec(HIDDEN_GROUP, name, 0, 0);
    let c = slice(
        vec![hidden("h"), rec("g1", "甲", 5, 5)],
        vec![
            member("c", &[HIDDEN_GROUP], false),
            member("c2", &["g1"], false),
        ],
    );
    let e = slice(vec![hidden("h")], vec![member("e", &[HIDDEN_GROUP], false)]);
    let got = merge(
        &[(m("C"), Half::Now(c)), (m("E"), Half::Now(e))],
        Vec::new(),
    );
    let ids: Vec<&str> = got.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, vec!["g1", HIDDEN_GROUP], "隐藏组排最后、只一组");
    let h = got.groups.last().unwrap();
    assert_eq!(h.kind, GroupKind::Hidden);
    let fixed = Allow::No {
        why: Words(copy_text("beGroups.hidden.fixed", &[])),
    };
    assert_eq!((&h.can.rename, &h.can.dissolve), (&fixed, &fixed));
    let sids: Vec<&str> = h.members.iter().map(|r| r.sid.as_str()).collect();
    assert_eq!(sids, vec!["c", "e"], "组员照问的台序接");
    let g1 = &got.groups[0];
    assert_eq!(g1.kind, GroupKind::User);
    assert_eq!(
        (&g1.can.rename, &g1.can.dissolve),
        (&Allow::Yes, &Allow::Yes)
    );
}

/// 6. 隐藏优先：一条会话那一片的 `groups` 带 `hidden` ⇒ 只进隐藏组的组员与计数；它注解上的普通组照出（`members` 可以空），不算它。
///    只有隐藏组员指着、哪片都没记录的普通组也照出。
#[test]
fn a_session_in_the_hidden_group_counts_only_there() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let mut both = member("h", &["g1", "g9", HIDDEN_GROUP], false);
    both.face.dot = SessionDot::Running;
    let mut plain = member("p", &["g2"], false);
    plain.face.dot = SessionDot::Running;
    let c = slice(
        vec![
            rec("g1", "甲", 1, 1),
            rec("g2", "乙", 2, 2),
            rec(HIDDEN_GROUP, "h", 0, 0),
        ],
        vec![both, plain],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    let by = |id: &str| {
        got.groups
            .iter()
            .find(|g| g.id == id)
            .unwrap_or_else(|| panic!("{id} 照出：{got:?}"))
    };
    let sids = |id: &str| {
        by(id)
            .members
            .iter()
            .map(|r| r.sid.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(sids(HIDDEN_GROUP), ["h"], "只进隐藏组");
    assert!(sids("g1").is_empty(), "普通组照出、不列它：{:?}", by("g1"));
    assert!(
        by("g1").counts.is_empty(),
        "普通组不数它：{:?}",
        by("g1").counts
    );
    assert!(sids("g9").is_empty(), "只有它指着、没记录的普通组也照出");
    assert_eq!(by("g9").name, None);
    assert_eq!(by(HIDDEN_GROUP).counts.len(), 1, "隐藏组数它");
    assert_eq!(sids("g2"), ["p"], "不在隐藏组的照常");
}

fn tree(got: &cmd_wire::sessions::groups::GroupsRead) -> Vec<(String, Option<String>, u8)> {
    got.groups
        .iter()
        .map(|g| (g.id.clone(), g.parent.clone(), g.depth))
        .collect()
}

fn t(id: &str, parent: Option<&str>, depth: u8) -> (String, Option<String>, u8) {
    (id.to_string(), parent.map(str::to_string), depth)
}

/// 7. 子组带 `parent` · `depth`，照先序紧跟父组（兄弟照建的先后）。
#[test]
fn nested_groups_come_in_preorder_with_parent_and_depth() {
    let c = slice(
        vec![
            rec("g1", "甲", 1, 1),
            under("g2", 2, "g1", 1, 5),
            rec("g3", "丙", 3, 1),
            under("g4", 4, "g2", 1, 5),
        ],
        vec![
            member("a", &["g1"], false),
            member("b", &["g2"], false),
            member("c", &["g3"], false),
            member("d", &["g4"], false),
        ],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    assert_eq!(
        tree(&got),
        [
            t("g1", None, 1),
            t("g2", Some("g1"), 2),
            t("g4", Some("g2"), 3),
            t("g3", None, 1)
        ],
        "先序 · 父组 · 第几层"
    );
}

/// 7. 两端同时把 a 嵌进 b、把 b 嵌进 a ⇒ 落盘成环；合并断在父组计数（同则时刻、再 id）最新的那一组，问的先后不改结果。
#[test]
fn a_cycle_from_two_ends_is_broken_at_the_newest_nesting_whatever_the_order() {
    let c = slice(
        vec![under("a", 1, "b", 1, 10), rec("b", "乙", 2, 1)],
        vec![member("x", &["a"], false)],
    );
    let e = slice(
        vec![rec("a", "甲", 1, 1), under("b", 2, "a", 1, 20)],
        vec![member("y", &["b"], false)],
    );
    let one = merge(
        &[
            (m("C"), Half::Now(c.clone())),
            (m("E"), Half::Now(e.clone())),
        ],
        Vec::new(),
    );
    assert_eq!(
        tree(&one),
        [t("b", None, 1), t("a", Some("b"), 2)],
        "b 的父组那一笔更新 ⇒ b 上到顶层、a 留在 b 里"
    );
    let two = merge(
        &[(m("E"), Half::Now(e)), (m("C"), Half::Now(c))],
        Vec::new(),
    );
    assert_eq!(tree(&two), tree(&one), "桌面 · 手机问的先后不同也断得一样");
}

/// 7. 各端各嵌一层、合起来成了第 4 层 ⇒ 超出那一层的那一组上到顶层。
#[test]
fn a_fourth_level_made_concurrently_comes_back_to_the_top() {
    let c = slice(
        vec![
            rec("g1", "甲", 1, 1),
            under("g2", 2, "g1", 1, 5),
            under("g3", 3, "g2", 1, 5),
            under("g4", 4, "g3", 1, 5),
        ],
        vec![member("d", &["g4"], false)],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    assert_eq!(
        tree(&got),
        [
            t("g1", None, 1),
            t("g2", Some("g1"), 2),
            t("g3", Some("g2"), 3),
            t("g4", None, 1)
        ]
    );
    assert_eq!(MAX_DEPTH, 3);
}

/// 8. 名字 · 父组都先比计数：E 的钟快、可它漏了 C 那一次写（计数小）⇒ 取 C 的。
#[test]
fn the_revision_count_beats_a_faster_clock() {
    let c = slice(
        vec![
            HereGroup {
                name_rev: 2,
                ..rec("g1", "新名", 1, 5)
            },
            under("g2", 2, "g1", 2, 5),
        ],
        vec![member("x", &["g2"], false)],
    );
    let e = slice(
        vec![
            HereGroup {
                name_rev: 1,
                ..rec("g1", "旧名", 1, 900)
            },
            HereGroup {
                parent_rev: 1,
                parented: 900,
                ..rec("g2", "名-g2", 2, 1)
            },
        ],
        vec![member("y", &["g2"], false)],
    );
    let got = merge(
        &[(m("C"), Half::Now(c)), (m("E"), Half::Now(e))],
        Vec::new(),
    );
    let g1 = got.groups.iter().find(|g| g.id == "g1").unwrap();
    assert_eq!(g1.name.as_deref(), Some("新名"), "名字计数大的赢");
    assert_eq!(
        tree(&got),
        [t("g1", None, 1), t("g2", Some("g1"), 2)],
        "父组计数大的赢"
    );
}

fn into_of<'a>(got: &'a cmd_wire::sessions::groups::GroupsRead, id: &str) -> Vec<&'a str> {
    got.groups
        .iter()
        .find(|g| g.id == id)
        .unwrap_or_else(|| panic!("{id}"))
        .into
        .iter()
        .map(String::as_str)
        .collect()
}

/// 9. 能嵌进去的那几组：不含自己与子树、不含嵌进去会超深的、不含隐藏组；隐藏组自己不能嵌。
#[test]
fn into_leaves_out_its_own_subtree_too_deep_targets_and_the_hidden_group() {
    use cmd_wire::frame::Allow;
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let c = slice(
        vec![
            rec("a", "甲", 1, 1),
            under("b", 2, "a", 1, 5),
            under("c", 3, "b", 1, 5),
            rec("d", "丁", 4, 1),
            rec(HIDDEN_GROUP, "h", 0, 0),
        ],
        vec![
            member("x", &["c"], false),
            member("y", &["d"], false),
            member("h", &[HIDDEN_GROUP], false),
        ],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    assert!(into_of(&got, "a").is_empty(), "a 三层高：嵌进谁都超深");
    assert_eq!(into_of(&got, "d"), ["a", "b"], "c 在第 3 层，再往下超深");
    assert_eq!(into_of(&got, "c"), ["a", "b", "d"]);
    assert_eq!(
        into_of(&got, "b"),
        ["a", "d"],
        "不含自己与子树（c）；b 两层高，嵌进第 1 层的组刚好不超"
    );
    assert!(into_of(&got, HIDDEN_GROUP).is_empty());
    let hidden = got.groups.iter().find(|g| g.id == HIDDEN_GROUP).unwrap();
    assert!(matches!(hidden.can.nest, Allow::No { .. }), "隐藏组不嵌");
    let d = got.groups.iter().find(|g| g.id == "d").unwrap();
    assert_eq!(d.can.nest, Allow::Yes);
}

/// 9. 移到顶层那一格：嵌在别的组里的用户组才有、值同 `can.nest`；顶层组 · 隐藏组没有。
#[test]
fn only_a_nested_user_group_can_move_to_the_top() {
    use cmd_wire::frame::Allow;
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let c = slice(
        vec![
            rec("a", "甲", 1, 1),
            under("b", 2, "a", 1, 5),
            rec(HIDDEN_GROUP, "h", 0, 0),
        ],
        vec![
            member("x", &["b"], false),
            member("h", &[HIDDEN_GROUP], false),
        ],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    let can = |id: &str| got.groups.iter().find(|g| g.id == id).unwrap().can.clone();
    assert_eq!(can("b").top, Some(Allow::Yes), "嵌在甲底下 ⇒ 能移到顶层");
    assert_eq!(can("b").top.as_ref(), Some(&can("b").nest), "值同 can.nest");
    assert_eq!(can("a").top, None, "已在顶层 ⇒ 没有这一格");
    assert_eq!(can(HIDDEN_GROUP).top, None, "隐藏组没有这一格");
}

/// 10. 组头计数按整棵子树、同一条只数一次；`members` 只列直属。
#[test]
fn counts_cover_the_subtree_once_and_members_are_direct_only() {
    let run = |sid: &str, groups: &[&str]| {
        let mut x = member(sid, groups, false);
        x.face.dot = SessionDot::Running;
        x
    };
    let c = slice(
        vec![rec("a", "甲", 1, 1), under("b", 2, "a", 1, 5)],
        vec![run("x", &["a", "b"]), run("y", &["b"])],
    );
    let got = merge(&[(m("C"), Half::Now(c))], Vec::new());
    let a = got.groups.iter().find(|g| g.id == "a").unwrap();
    let direct: Vec<&str> = a.members.iter().map(|r| r.sid.as_str()).collect();
    assert_eq!(
        direct,
        ["x"],
        "子组的组员不进父组的 members（cc-bus · 计划页只认直属）"
    );
    let n: Vec<(SessionDot, u32)> = a.counts.iter().map(|c| (c.dot, c.n)).collect();
    assert_eq!(
        n,
        [(SessionDot::Running, 2)],
        "x 在两层里只数一次，y 从子组数上来"
    );
}

/// 11. `nest_chain` 照合好的那份判、交目标一路往上的记录（近的在前）。
#[test]
fn nest_chain_refuses_cycles_depth_hidden_and_unknown_and_hands_the_chain_nearest_first() {
    use cmd_wire::sessions::groups::HIDDEN_GROUP;
    let c = slice(
        vec![
            rec("a", "甲", 1, 1),
            under("b", 2, "a", 1, 5),
            under("c", 3, "b", 1, 5),
            rec("d", "丁", 4, 1),
            rec(HIDDEN_GROUP, "h", 0, 0),
        ],
        vec![member("x", &["c"], false), member("y", &["d"], false)],
    );
    let halves = [(m("C"), Half::Now(c))];
    let recs = records(&halves);
    assert_eq!(recs["b"].parent.as_deref(), Some("a"), "合好的记录带父组");
    assert_eq!(nest_chain(&recs, "a", Some("c")), Err(NestRefused::Cycle));
    assert_eq!(nest_chain(&recs, "a", Some("a")), Err(NestRefused::Cycle));
    assert_eq!(nest_chain(&recs, "d", Some("c")), Err(NestRefused::TooDeep));
    assert_eq!(
        nest_chain(&recs, HIDDEN_GROUP, Some("a")),
        Err(NestRefused::Hidden)
    );
    assert_eq!(
        nest_chain(&recs, "d", Some(HIDDEN_GROUP)),
        Err(NestRefused::Hidden)
    );
    assert_eq!(
        nest_chain(&recs, "d", Some("zz")),
        Err(NestRefused::Unknown)
    );
    let chain: Vec<String> = nest_chain(&recs, "d", Some("b"))
        .unwrap()
        .into_iter()
        .map(|g| g.id)
        .collect();
    assert_eq!(chain, ["b", "a"]);
    assert_eq!(nest_chain(&recs, "c", None), Ok(vec![]), "到顶层 ⇒ 空链");
}

/// 12. 旧后端答的那一片没有新格 ⇒ 顶层 · 计数 0 · 在栏上。
#[test]
fn an_old_slice_without_the_new_fields_reads_as_top_level_on_the_bar() {
    let v = serde_json::json!({
        "groups": [{"id": "g1", "name": "甲", "made": 1, "named": 2}],
        "members": [{
            "sid": "s",
            "groups": ["g1"],
            "pinned": false,
            "face": serde_json::to_value(crate::book::unseen(Words("x".into()))).unwrap(),
            "facts": {"title": "t", "cwd": null, "record": null, "account": null, "bg": false, "at": null}
        }]
    });
    let here: GroupsHere = serde_json::from_value(v).unwrap();
    assert_eq!(
        (
            here.groups[0].parent.clone(),
            here.groups[0].name_rev,
            here.groups[0].parent_rev,
            here.groups[0].parented
        ),
        (None, 0, 0, 0)
    );
    assert!(here.members[0].bar, "缺 ⇒ 在栏上");
    assert_eq!(here.members[0].rank, None);
    let got = merge(&[(m("C"), Half::Now(here))], Vec::new());
    assert_eq!(tree(&got), [t("g1", None, 1)]);
}
