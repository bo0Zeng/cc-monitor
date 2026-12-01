//! **几台的组合成一份**（[`merge`]）：两侧调同一份 —— 本机后端问完各台 `groups-here`（`history/groups.rs` 的 `groups-read`）·
//! 手机嵌的 Rust 核心逐台直连问完（`mobcore::groups_merge_json`）。线上形住 `cmd_wire::sessions::groups`。
//!
//! 合法只在这里：
//! - 组的两样属性（名字 · 父组）各取最新的那一片：先比这一片数的改动计数，再比改的时刻（那台的钟），同一刻 ⇒ 这一问答了的那片优先，
//!   再照问的先后；`made` 取最早。漏了一次写的那一片计数小、合并时输，跨台的钟只在计数相同的并发写里比。
//! - 树：父组不在 · 指向自己或隐藏组 ⇒ 当没有；成环 ⇒ 环上（父组计数, 时刻, id）最新的那一组的父指针当没有；
//!   深过 [`MAX_DEPTH`] ⇒ 超出那一层的那一组的父指针当没有（上到顶层）。不写盘，同一份输入两端断得一样。
//! - 先序：兄弟照 `made` 再照 id，隐藏组恒在最后；每组带 `parent` · `depth` · `into`（能嵌进去的那几组）· `can`。
//! - 哪一片都没有那一组的记录、只有组员指着它 ⇒ 照出、名字缺；组员照问的台序接；`members` 只列直属组员，组头计数按整棵子树数一次。
//! - 隐藏组（保留 id `HIDDEN_GROUP`，每台那一片都带）各台合成一组、恒排最后、改名 · 解散 · 嵌套都不能（`kind` · `can` 在这里填）。
//!   隐藏优先：一条会话那一片的 `groups` 带隐藏组 ⇒ 只进隐藏组的组员与计数；它注解上的普通组照出（组员可以空），不算它。
//!
//! - 合完交 [`crate::bar::lay`] 出会话栏（`GroupsRead.bar`）。
//!
//! 纯计算：不读盘、不问网、不看钟。

use std::collections::{BTreeMap, BTreeSet};

use cmd_wire::cells::Words;
use cmd_wire::frame::{Allow, SessionDot};
use cmd_wire::sessions::groups::{
    BarTab, GroupCan, GroupCount, GroupKind, GroupKnown, GroupMember, GroupRead, GroupsHere,
    GroupsMachine, GroupsRead, HereGroup, HIDDEN_GROUP,
};
use cmd_wire::Machine;
use copy_core::copy_text;

/// 组名至多几个字（后端写一片时照它核，起新组的默认名照它截）。
pub const NAME_MAX: usize = 80;

/// 嵌套最多几层（顶层是第 1 层）。
pub const MAX_DEPTH: u8 = 3;

/// 一台这一问拿到的那一片：这一问答的 · 上一次答的 · 没有。
pub enum Half {
    Now(GroupsHere),
    /// 上一次答的那一片：`at` ＝ 那一份几时读到的（写好的字）；`offline` ＝ 那台的离线那一句（组员画成看不见那一张时用；连接层写它）。
    Before {
        here: GroupsHere,
        at: Words,
        offline: Words,
    },
    None,
}

/// 一组合好的那份：记录（名字 · 父组各取最新）· 名字从哪来 · 最早的建组时刻。
struct Merged {
    rec: HereGroup,
    known: GroupKnown,
    /// 名字那一笔的（计数, 时刻, 这一问答了的）。
    name_key: (u32, i64, bool),
    /// 父组那一笔的（计数, 时刻, 这一问答了的）。
    parent_key: (u32, i64, bool),
}

/// 各片的记录合成每组一份（照问的先后，同分不换）。
fn collect(halves: &[(Machine, Half)]) -> BTreeMap<String, Merged> {
    let mut out: BTreeMap<String, Merged> = BTreeMap::new();
    for (_, half) in halves {
        let (here, known) = match half {
            Half::Now(h) => (h, GroupKnown::Now),
            Half::Before { here, at, .. } => (here, GroupKnown::Before { at: at.clone() }),
            Half::None => continue,
        };
        let fresh = known == GroupKnown::Now;
        for g in &here.groups {
            let name_key = (g.name_rev, g.named, fresh);
            let parent_key = (g.parent_rev, g.parented, fresh);
            match out.get_mut(&g.id) {
                None => {
                    out.insert(
                        g.id.clone(),
                        Merged {
                            rec: g.clone(),
                            known: known.clone(),
                            name_key,
                            parent_key,
                        },
                    );
                }
                Some(m) => {
                    m.rec.made = m.rec.made.min(g.made);
                    if name_key > m.name_key {
                        m.name_key = name_key;
                        m.known = known.clone();
                        m.rec.name = g.name.clone();
                        m.rec.named = g.named;
                        m.rec.name_rev = g.name_rev;
                    }
                    if parent_key > m.parent_key {
                        m.parent_key = parent_key;
                        m.rec.parent = g.parent.clone();
                        m.rec.parented = g.parented;
                        m.rec.parent_rev = g.parent_rev;
                    }
                }
            }
        }
    }
    out
}

/// 各组合好的那份记录（名字 · 父组各取最新的那一片；父组是各片记着的那一格，没断过环）：发起那台核嵌套 · 取链用。
pub fn records(halves: &[(Machine, Half)]) -> BTreeMap<String, HereGroup> {
    collect(halves)
        .into_iter()
        .map(|(id, m)| (id, m.rec))
        .collect()
}

/// 合好的记录 ⇒ 每组断过环 · 截过深的父组（只认有记录的组；隐藏组恒在顶层）。
fn fixed_parents(recs: &BTreeMap<String, HereGroup>) -> BTreeMap<String, Option<String>> {
    let mut up: BTreeMap<String, Option<String>> = recs
        .iter()
        .map(|(id, g)| {
            let p = g.parent.clone().filter(|p| {
                p != id && p != HIDDEN_GROUP && id != HIDDEN_GROUP && recs.contains_key(p)
            });
            (id.clone(), p)
        })
        .collect();
    // 断环：每回找一个环，断在（父组计数, 时刻, id）最新的那一组；直到没有环。
    loop {
        let mut cut = None;
        for start in up.keys() {
            let mut path: Vec<&String> = vec![start];
            let mut at = start;
            while let Some(Some(p)) = up.get(at) {
                if let Some(i) = path.iter().position(|x| *x == p) {
                    let ring = &path[i..];
                    cut = ring
                        .iter()
                        .max_by_key(|id| {
                            let g = &recs[**id];
                            (g.parent_rev, g.parented, (**id).clone())
                        })
                        .map(|id| (*id).clone());
                    break;
                }
                path.push(p);
                at = p;
            }
            if cut.is_some() {
                break;
            }
        }
        match cut {
            Some(id) => {
                up.insert(id, None);
            }
            None => break,
        }
    }
    // 截深：在第 MAX_DEPTH + 1 层的那几组上到顶层，直到没有超深的。
    loop {
        let depth = depths(&up);
        let over: Vec<String> = depth
            .iter()
            .filter(|(_, d)| **d == MAX_DEPTH + 1)
            .map(|(id, _)| id.clone())
            .collect();
        if over.is_empty() {
            break;
        }
        for id in over {
            up.insert(id, None);
        }
    }
    up
}

/// 没有环的父组表 ⇒ 每组第几层（顶层 1；深得离谱的封在 u8 上限）。
fn depths(up: &BTreeMap<String, Option<String>>) -> BTreeMap<String, u8> {
    fn depth_of(
        id: &str,
        up: &BTreeMap<String, Option<String>>,
        memo: &mut BTreeMap<String, u8>,
    ) -> u8 {
        if let Some(d) = memo.get(id) {
            return *d;
        }
        let d = match up.get(id) {
            Some(Some(p)) => depth_of(p, up, memo).saturating_add(1),
            _ => 1,
        };
        memo.insert(id.to_string(), d);
        d
    }
    let mut memo = BTreeMap::new();
    for id in up.keys() {
        depth_of(id, up, &mut memo);
    }
    memo
}

/// 一组连它整棵子树（照父组表；栏的落点算术也用这一份）。
pub(crate) fn subtree(id: &str, up: &BTreeMap<String, Option<String>>) -> BTreeSet<String> {
    let mut out = BTreeSet::from([id.to_string()]);
    loop {
        let more: Vec<String> = up
            .iter()
            .filter(|(c, p)| !out.contains(*c) && p.as_deref().is_some_and(|p| out.contains(p)))
            .map(|(c, _)| c.clone())
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// 一组占几层（自己 1 ＋ 最深的子组）。
fn height(id: &str, up: &BTreeMap<String, Option<String>>, depth: &BTreeMap<String, u8>) -> u8 {
    let own = depth.get(id).copied().unwrap_or(1);
    subtree(id, up)
        .iter()
        .map(|g| depth.get(g).copied().unwrap_or(1) - own + 1)
        .max()
        .unwrap_or(1)
}

/// 嵌不进去是哪一种。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NestRefused {
    /// 隐藏组不嵌、也不当父组。
    Hidden,
    /// 那一组 · 目标没有记录。
    Unknown,
    /// 目标是它自己或它的子树。
    Cycle,
    /// 嵌进去会深过 [`MAX_DEPTH`]。
    TooDeep,
}

/// 判 `id` 嵌进 `into`（缺 ⇒ 顶层）能不能（照合好的那份，断过环 · 截过深），能 ⇒ 目标与它一路往上的祖先的记录（近的在前；顶层 ⇒ 空）。
pub fn nest_chain(
    records: &BTreeMap<String, HereGroup>,
    id: &str,
    into: Option<&str>,
) -> Result<Vec<HereGroup>, NestRefused> {
    if id == HIDDEN_GROUP || into == Some(HIDDEN_GROUP) {
        return Err(NestRefused::Hidden);
    }
    if !records.contains_key(id) {
        return Err(NestRefused::Unknown);
    }
    let Some(target) = into else {
        return Ok(Vec::new());
    };
    if !records.contains_key(target) {
        return Err(NestRefused::Unknown);
    }
    let up = fixed_parents(records);
    if subtree(id, &up).contains(target) {
        return Err(NestRefused::Cycle);
    }
    let depth = depths(&up);
    let d = depth.get(target).copied().unwrap_or(1);
    if u16::from(d) + u16::from(height(id, &up, &depth)) > u16::from(MAX_DEPTH) {
        return Err(NestRefused::TooDeep);
    }
    let mut chain = Vec::new();
    let mut at = Some(target.to_string());
    while let Some(g) = at {
        at = up.get(&g).cloned().flatten();
        chain.push(records[&g].clone());
    }
    Ok(chain)
}

/// 合：各台那一片（照问的先后）＋ 这一问各台的结局（原样带上）⇒ 并好的一份。
pub fn merge(halves: &[(Machine, Half)], machines: Vec<GroupsMachine>) -> GroupsRead {
    let merged = collect(halves);
    let recs: BTreeMap<String, HereGroup> = merged
        .iter()
        .map(|(id, m)| (id.clone(), m.rec.clone()))
        .collect();
    let mut members: BTreeMap<String, Vec<GroupMember>> = BTreeMap::new();
    let mut pinned = Vec::new();
    // 栏上那几条（带直属的那几组）。
    let mut on_bar: Vec<(BarTab, Vec<String>)> = Vec::new();
    for (origin, half) in halves {
        let (here, offline) = match half {
            Half::Now(h) => (h, None),
            Half::Before { here, offline, .. } => (here, Some(offline)),
            Half::None => continue,
        };
        for m in &here.members {
            // 这一问答了 ⇒ 那台画的样子；上次所知 ⇒ 看不见的那一张（不冒充在跑）。
            let face = match offline {
                None => m.face.clone(),
                Some(line) => crate::book::unseen(line.clone()),
            };
            let row = GroupMember {
                origin: origin.clone(),
                sid: m.sid.clone(),
                pinned: m.pinned,
                face,
                facts: m.facts.clone(),
            };
            if m.pinned {
                pinned.push(row.clone());
            }
            if m.bar {
                on_bar.push((
                    BarTab {
                        origin: origin.clone(),
                        sid: m.sid.clone(),
                        indent: 0,
                        group: None,
                        machine: None,
                        pinned: m.pinned,
                        rank: m.rank.clone(),
                        started: m.started,
                        face: row.face.clone(),
                        facts: m.facts.clone(),
                    },
                    m.groups.clone(),
                ));
            }
            // 隐藏优先：在隐藏组里的会话只进隐藏组；它注解上的普通组照出，不算它。
            let hidden = m.groups.iter().any(|g| g == HIDDEN_GROUP);
            for g in &m.groups {
                let rows = members.entry(g.clone()).or_default();
                if !hidden || g == HIDDEN_GROUP {
                    rows.push(row.clone());
                }
            }
        }
    }
    // 机器标签：栏上的会话跨了不止一台才带，别台的行带那台的名字（只数栏上有会话的台）。
    let spans = on_bar
        .iter()
        .map(|(t, _)| t.origin.clone())
        .collect::<BTreeSet<_>>()
        .len()
        > 1;
    for (t, _) in &mut on_bar {
        t.machine = (spans && t.origin.is_remote()).then(|| t.origin.to_string());
    }
    let mut up = fixed_parents(&recs);
    // 只有组员指着、没有记录的组：在顶层。
    for id in members.keys() {
        up.entry(id.clone()).or_insert(None);
    }
    let depth = depths(&up);
    let made_of = |id: &str| recs.get(id).map(|g| g.made).unwrap_or(i64::MAX);
    let mut kids: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for (id, p) in &up {
        kids.entry(p.clone()).or_default().push(id.clone());
    }
    for list in kids.values_mut() {
        list.sort_by(|a, b| {
            (a == HIDDEN_GROUP, made_of(a), a).cmp(&(b == HIDDEN_GROUP, made_of(b), b))
        });
    }
    let mut order = Vec::new();
    fn walk(
        at: Option<String>,
        kids: &BTreeMap<Option<String>, Vec<String>>,
        out: &mut Vec<String>,
    ) {
        for k in kids.get(&at).into_iter().flatten() {
            out.push(k.clone());
            walk(Some(k.clone()), kids, out);
        }
    }
    walk(None, &kids, &mut order);
    let targets: Vec<&String> = order
        .iter()
        .filter(|id| *id != HIDDEN_GROUP && recs.contains_key(*id))
        .collect();
    let groups: Vec<GroupRead> = order
        .iter()
        .map(|id| {
            let tree = subtree(id, &up);
            let rows = members.get(id).cloned().unwrap_or_default();
            let mut seen = BTreeSet::new();
            let all: Vec<GroupMember> = order
                .iter()
                .filter(|g| tree.contains(*g))
                .flat_map(|g| members.get(g).into_iter().flatten())
                .filter(|r| seen.insert((r.origin.clone(), r.sid.clone())))
                .cloned()
                .collect();
            let counts = counts_of(&all);
            let parent = up.get(id).cloned().flatten();
            let (kind, can) = kind_of(id, parent.is_some());
            let d = depth.get(id).copied().unwrap_or(1);
            let into = if kind == GroupKind::Hidden {
                Vec::new()
            } else {
                let h = height(id, &up, &depth);
                targets
                    .iter()
                    .filter(|t| !tree.contains(**t))
                    .filter(|t| {
                        u16::from(depth.get(**t).copied().unwrap_or(1)) + u16::from(h)
                            <= u16::from(MAX_DEPTH)
                    })
                    .map(|t| (*t).clone())
                    .collect()
            };
            match merged.get(id) {
                Some(m) => GroupRead {
                    id: id.clone(),
                    kind,
                    can,
                    name: Some(m.rec.name.clone()),
                    title: Words(m.rec.name.clone()),
                    made: Some(m.rec.made),
                    named: Some(m.rec.named),
                    known: m.known.clone(),
                    parent,
                    depth: d,
                    into,
                    members: rows,
                    counts,
                },
                None => GroupRead {
                    id: id.clone(),
                    kind,
                    can,
                    name: None,
                    title: Words(copy_text("beGroups.name.unknown", &[])),
                    made: None,
                    named: None,
                    known: GroupKnown::Unknown,
                    parent,
                    depth: d,
                    into,
                    members: rows,
                    counts,
                },
            }
        })
        .collect();
    GroupsRead {
        bar: crate::bar::lay(&groups, on_bar),
        groups,
        pinned,
        machines,
    }
}

/// 一组是哪一种、改名 · 解散 · 嵌套能不能：隐藏组（保留 id）都不能（常驻的组），别的组都能。
/// 移到顶层只给嵌在别的组里的用户组（`nested`），值同嵌套那一格；隐藏组 · 顶层的组没有这一格。
fn kind_of(id: &str, nested: bool) -> (GroupKind, GroupCan) {
    if id == HIDDEN_GROUP {
        let fixed = || Allow::No {
            why: Words(copy_text("beGroups.hidden.fixed", &[])),
        };
        return (
            GroupKind::Hidden,
            GroupCan {
                rename: fixed(),
                dissolve: fixed(),
                nest: fixed(),
                top: None,
            },
        );
    }
    let nest = Allow::Yes;
    (
        GroupKind::User,
        GroupCan {
            rename: Allow::Yes,
            dissolve: Allow::Yes,
            top: nested.then(|| nest.clone()),
            nest,
        },
    )
}

/// 组头那几颗点：待答请求 · 需手动 · 在跑 · 后台各几条，名字照第一条那张脸上的字。
fn counts_of(rows: &[GroupMember]) -> Vec<GroupCount> {
    [
        SessionDot::Asks,
        SessionDot::NeedsYou,
        SessionDot::Running,
        SessionDot::Background,
    ]
    .into_iter()
    .filter_map(|dot| {
        let mut hit = rows.iter().filter(|r| r.face.dot == dot);
        let first = hit.next()?;
        let n = u32::try_from(1 + hit.count()).unwrap_or(u32::MAX);
        let word = first.face.name.clone();
        let n_text = n.to_string();
        let n_text = n_text.as_str();
        let text = match dot {
            SessionDot::Asks => copy_text("beGroups.count.asks", &[("n", n_text)]),
            SessionDot::NeedsYou => copy_text("beGroups.count.needs", &[("n", n_text)]),
            SessionDot::Running => copy_text("beGroups.count.running", &[("n", n_text)]),
            _ => copy_text("beGroups.count.background", &[("n", n_text)]),
        };
        Some(GroupCount {
            dot,
            n,
            word,
            text: Words(text),
        })
    })
    .collect()
}

#[cfg(test)]
#[path = "../../../../tests/common/face-core/groups_tests.rs"]
mod tests;
