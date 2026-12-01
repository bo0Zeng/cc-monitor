//! **会话栏**：两端照画的同一份（桌面 tab 栏 · 手机「会话」屏）。`groups::merge` 合完调 [`lay`]（本机后端出 `groups-read` · 手机核心调同一份），
//! 拖动的落点算术只在 [`plan`]。纯计算：不读盘、不问网、不看钟。
//!
//! - 集合：各台那一片里标了 `bar` 的组员（在不在栏上由那台判）。
//! - 顺序：会话注解上一格 `rank`（分数索引串：字母表 [`DIGITS`]、不以 `0` 收尾，住会话那一台）。比较只在 [`order`]：
//!   固定的置顶 → 有 rank 的照 rank → 没有的照那台的起始时刻 → (台, sid)。[`between`] 在两串之间铸一串。
//! - 一条在几组：隐藏的只进隐藏组；不然进合好的先序里头一个直属含它的组（只画一处）。
//! - 摆：每一层的项（直属标签 · 子组）照「子树里最前那一条」排，组头紧贴在它那一项前面、组员恒挨着；隐藏组恒在最后、缺省收着。
//! - 机器标签：栏跨了不止一台 ⇒ 别台的行带那台的名字，本机的不带（标在 `groups::merge` 交进来的标签上）。

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use cmd_wire::files::batch::SessionItem;
use cmd_wire::sessions::groups::{
    BarRow, BarTab, BarTo, BarWhat, GroupRead, GroupsRead, HIDDEN_GROUP,
};
use cmd_wire::Machine;
use copy_core::copy_text;

use crate::groups::{subtree, NestRefused, MAX_DEPTH, NAME_MAX};

/// rank 串的字母表（照字节序就是先后）。
pub const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// rank 串最长几个字符（兜坏输入；正常拖动长不到）。
pub const RANK_MAX: usize = 64;

/// 一串 rank 像不像：非空 · 不过 [`RANK_MAX`] · 全在字母表里 · 不以 `0` 收尾（以 `0` 收尾的串与去掉它的那串之间插不进东西）。
pub fn rank_ok(r: &str) -> bool {
    !r.is_empty()
        && r.len() <= RANK_MAX
        && r.bytes().all(|b| DIGITS.contains(&b))
        && !r.ends_with('0')
}

fn digit(b: u8) -> usize {
    DIGITS.iter().position(|d| *d == b).unwrap_or(0)
}

/// `a` 与 `b`（缺 ⇒ 无穷大）之间的一串；`a < b`、都不以 `0` 收尾。
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    let b = b.filter(|b| !b.is_empty());
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(DIGITS[0]) == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            out.extend(midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..])));
            return out;
        }
    }
    let da = a.first().map(|x| digit(*x)).unwrap_or(0);
    let db = b.map(|b| digit(b[0])).unwrap_or(DIGITS.len());
    if db > da + 1 {
        vec![DIGITS[(da + db).div_ceil(2)]]
    } else if let Some(b) = b.filter(|b| b.len() > 1) {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[da]];
        out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
        out
    }
}

/// 在 `lo` 与 `hi` 之间铸一串（任一边缺 ⇒ 那一边不设界）。两边给反了（不该有）⇒ 只照 `lo`。
pub fn between(lo: Option<&str>, hi: Option<&str>) -> String {
    let hi = hi.filter(|h| lo.is_none_or(|l| l < *h));
    let got = midpoint(lo.unwrap_or("").as_bytes(), hi.map(str::as_bytes));
    String::from_utf8(got).unwrap_or_default()
}

/// 栏上两条的先后（只此一处）：固定的置顶 → 有 rank 的照 rank → 没有的照起始时刻 → (台, sid)。
pub fn order(a: &BarTab, b: &BarTab) -> Ordering {
    let key = |t: &BarTab| {
        (
            !t.pinned,
            t.rank.is_none(),
            t.rank.clone(),
            t.started.unwrap_or(i64::MAX),
            t.origin.clone(),
            t.sid.clone(),
        )
    };
    key(a).cmp(&key(b))
}

/// 父组表（照合好的 `groups`，已断过环 · 截过深）。
fn parents(groups: &[GroupRead]) -> BTreeMap<String, Option<String>> {
    groups
        .iter()
        .map(|g| (g.id.clone(), g.parent.clone()))
        .collect()
}

/// 一层里的一项：直属标签 · 子组（带它子树里最前那一条）。
#[derive(Clone)]
enum Item<'a> {
    Tab(&'a BarTab),
    Group(String, &'a BarTab),
}

impl<'a> Item<'a> {
    fn first(&self) -> &'a BarTab {
        match self {
            Item::Tab(t) => t,
            Item::Group(_, t) => t,
        }
    }
}

/// `container` 那一层的项，照先后（`tabs` 已照 [`order`] 排好；隐藏组恒在最后）。
fn items<'a>(
    container: Option<&str>,
    tabs: &[&'a BarTab],
    up: &BTreeMap<String, Option<String>>,
) -> Vec<Item<'a>> {
    let mut out: Vec<(bool, usize, Item<'a>)> = Vec::new();
    for (i, t) in tabs.iter().enumerate() {
        if t.group.as_deref() == container {
            out.push((false, i, Item::Tab(t)));
        }
    }
    for (g, p) in up {
        if p.as_deref() != container {
            continue;
        }
        let tree = subtree(g, up);
        let first = tabs
            .iter()
            .enumerate()
            .find(|(_, t)| t.group.as_ref().is_some_and(|x| tree.contains(x)));
        if let Some((i, t)) = first {
            out.push((g == HIDDEN_GROUP, i, Item::Group(g.clone(), t)));
        }
    }
    out.sort_by_key(|(hidden, i, _)| (*hidden, *i));
    out.into_iter().map(|(_, _, it)| it).collect()
}

/// 一层的项去掉隐藏组那一项（它恒排在最后、不照先后：落点定界不拿它）。
fn shown(level: Vec<Item<'_>>) -> Vec<Item<'_>> {
    level
        .into_iter()
        .filter(|it| !matches!(it, Item::Group(g, _) if g == HIDDEN_GROUP))
        .collect()
}

/// 摆栏：每条会话（带它直属的那几组）⇒ 照画的先后平铺的行。`groups` 是合好的那一份（先序）。
pub fn lay(groups: &[GroupRead], tabs: Vec<(BarTab, Vec<String>)>) -> Vec<BarRow> {
    let up = parents(groups);
    let mut placed: Vec<BarTab> = tabs
        .into_iter()
        .map(|(mut t, direct)| {
            t.group = if direct.iter().any(|g| g == HIDDEN_GROUP) {
                Some(HIDDEN_GROUP.to_string())
            } else {
                groups
                    .iter()
                    .find(|g| direct.contains(&g.id))
                    .map(|g| g.id.clone())
            };
            t
        })
        .collect();
    placed.sort_by(order);
    let refs: Vec<&BarTab> = placed.iter().collect();
    let mut rows = Vec::new();
    fn emit(
        container: Option<&str>,
        depth: u8,
        refs: &[&BarTab],
        up: &BTreeMap<String, Option<String>>,
        rows: &mut Vec<BarRow>,
    ) {
        for it in items(container, refs, up) {
            match it {
                Item::Tab(t) => {
                    let mut t = (*t).clone();
                    t.indent = depth;
                    rows.push(BarRow::Tab(Box::new(t)));
                }
                Item::Group(g, _) => {
                    rows.push(BarRow::Group {
                        id: g.clone(),
                        indent: depth,
                        folded: g == HIDDEN_GROUP,
                    });
                    emit(Some(&g), depth.saturating_add(1), refs, up, rows);
                }
            }
        }
    }
    emit(None, 0, &refs, &up, &mut rows);
    rows
}

/// 进哪一组：现成的 · 这一趟起的新组。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Join {
    Group(String),
    Found,
}

/// 一条会话要写的那一笔（写在它自己那台）：新 rank（缺 ⇒ 不动）· 进哪一组 · 出哪一组。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub origin: Machine,
    pub sid: String,
    pub rank: Option<String>,
    pub join: Option<Join>,
    pub leave: Option<String>,
}

/// 这一趟起的新组：名字（这里起的默认名）· 父组。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub parent: Option<String>,
}

/// 一次拖动要写的：各条那一笔 · 起不起新组 · 整组挪要嵌进哪一组（`(那一组, 目标；缺 ⇒ 顶层)`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub moves: Vec<Move>,
    pub found: Option<Found>,
    pub nest: Option<(String, Option<String>)>,
}

/// 拖不成是哪一种。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanRefused {
    /// 拖的 · 放到的那一条 · 那一组不在栏上。
    NotOnBar,
    /// 放到被拖的那一条自己身上。
    Itself,
    /// 隐藏组里不起新组、整组不进隐藏组。
    Hidden,
    /// 整组挪嵌不进去（环 · 超深）。
    Nest(NestRefused),
}

fn same(t: &BarTab, it: &SessionItem) -> bool {
    t.origin == it.machine && t.sid == it.sid.as_str()
}

/// 那个目录的最后一段（项目名）。
fn last_segment(path: &str) -> Option<&str> {
    path.split(['/', '\\']).rfind(|s| !s.is_empty())
}

/// 给这几条起一个新组的名字（`groups-write make` 不带名字时，本机后端照合好的那一份调它；拖动起新组走 [`plan`] 里同一处）：
/// 栏上找得到的那几条照 [`default_name`]；一条都找不到 ⇒「分组 N」。
pub fn name_for(read: &GroupsRead, items: &[SessionItem]) -> String {
    let tabs: Vec<&BarTab> = read
        .bar
        .iter()
        .filter_map(|r| match r {
            BarRow::Tab(t) if items.iter().any(|it| same(t, it)) => Some(t.as_ref()),
            _ => None,
        })
        .collect();
    default_name(&tabs, &read.groups)
}

/// 新组的默认名：几条同一个目录 ⇒ 目录名；不然「分组 N」（N ＝ 现有默认名里最大的号 ＋1，照文案表那一条现取模板认）。
fn default_name(tabs: &[&BarTab], groups: &[GroupRead]) -> String {
    let dirs: BTreeSet<Option<&str>> = tabs.iter().map(|t| t.facts.cwd.as_deref()).collect();
    if let [Some(dir)] = dirs.into_iter().collect::<Vec<_>>()[..] {
        // 组名的规矩（一行 · 至多 `NAME_MAX` 个字）在这里就守住：目录名太长截断，截完是空的退回「分组 N」。
        let name: String = last_segment(dir)
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_MAX)
            .collect();
        if !name.trim().is_empty() {
            return name.trim().to_string();
        }
    }
    let mark = "\u{0}";
    let tpl = copy_text("tabDrop.group.defaultName", &[("n", mark)]);
    let (pre, post) = tpl.split_once(mark).unwrap_or((tpl.as_str(), ""));
    let (pre, post) = (pre.trim(), post.trim());
    let max = groups
        .iter()
        .filter_map(|g| g.name.as_deref())
        .filter_map(|n| {
            let mid = n.trim().strip_prefix(pre)?.strip_suffix(post)?.trim();
            mid.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    let n = (max + 1).to_string();
    copy_text("tabDrop.group.defaultName", &[("n", n.as_str())])
}

/// 落点算术：照合好的那一份栏，把意图（拖什么 · 放到哪）算成各条要写的那一笔。
pub fn plan(read: &GroupsRead, what: &BarWhat, to: &BarTo) -> Result<Plan, PlanRefused> {
    let up = parents(&read.groups);
    let depth_of = |g: Option<&str>| -> u8 {
        g.and_then(|g| read.groups.iter().find(|x| x.id == g))
            .map(|x| x.depth)
            .unwrap_or(0)
    };
    let mut tabs: Vec<&BarTab> = read
        .bar
        .iter()
        .filter_map(|r| match r {
            BarRow::Tab(t) => Some(t.as_ref()),
            BarRow::Group { .. } => None,
        })
        .collect();
    tabs.sort_by(|a, b| order(a, b));
    let find = |it: &SessionItem| tabs.iter().copied().find(|t| same(t, it));
    // 拖的那几条（照先后）。
    let (moving, group): (Vec<&BarTab>, Option<&str>) = match what {
        BarWhat::Tabs { items } => {
            let mut out = Vec::new();
            for it in items {
                let t = find(it).ok_or(PlanRefused::NotOnBar)?;
                if !out.iter().any(|x: &&BarTab| std::ptr::eq(*x, t)) {
                    out.push(t);
                }
            }
            out.sort_by(|a, b| order(a, b));
            (out, None)
        }
        BarWhat::Group { id } => {
            if id == HIDDEN_GROUP {
                return Err(PlanRefused::Hidden);
            }
            if !up.contains_key(id) {
                return Err(PlanRefused::NotOnBar);
            }
            let tree = subtree(id, &up);
            let out = tabs
                .iter()
                .copied()
                .filter(|t| t.group.as_ref().is_some_and(|g| tree.contains(g)))
                .collect();
            (out, Some(id.as_str()))
        }
    };
    let is_moving = |t: &BarTab| moving.iter().any(|x| std::ptr::eq(*x, t));
    // 放到哪一层 · 那一层里的哪一处。
    enum At<'a> {
        Before(&'a BarTab),
        After(&'a BarTab),
        End,
    }
    let mut onto = None;
    let (container, at): (Option<String>, At) = match to {
        BarTo::Before { item } | BarTo::After { item } | BarTo::Onto { item } => {
            let x = find(item).ok_or(PlanRefused::NotOnBar)?;
            if is_moving(x) {
                return Err(PlanRefused::Itself);
            }
            let at = match to {
                BarTo::Before { .. } => At::Before(x),
                BarTo::Onto { .. } if group.is_none() => {
                    onto = Some(x);
                    At::After(x)
                }
                _ => At::After(x),
            };
            (x.group.clone(), at)
        }
        BarTo::Into { group } => {
            if !up.contains_key(group) {
                return Err(PlanRefused::NotOnBar);
            }
            (Some(group.clone()), At::End)
        }
        BarTo::Top => (None, At::End),
    };
    if let Some(id) = group {
        if container.as_deref() == Some(HIDDEN_GROUP) {
            return Err(PlanRefused::Hidden);
        }
        let tree = subtree(id, &up);
        if container.as_ref().is_some_and(|c| tree.contains(c)) {
            return Err(PlanRefused::Nest(NestRefused::Cycle));
        }
        let own = depth_of(Some(id));
        let height = tree
            .iter()
            .map(|g| depth_of(Some(g)).saturating_sub(own) + 1)
            .max()
            .unwrap_or(1);
        if u16::from(depth_of(container.as_deref())) + u16::from(height) > u16::from(MAX_DEPTH) {
            return Err(PlanRefused::Nest(NestRefused::TooDeep));
        }
    }
    if onto.is_some() {
        if container.as_deref() == Some(HIDDEN_GROUP) {
            return Err(PlanRefused::Hidden);
        }
        if depth_of(container.as_deref()) + 1 > MAX_DEPTH {
            return Err(PlanRefused::Nest(NestRefused::TooDeep));
        }
    }
    let rest: Vec<&BarTab> = tabs.iter().copied().filter(|t| !is_moving(t)).collect();
    let class = moving
        .first()
        .map(|t| t.pinned)
        .or(onto.map(|x| x.pinned))
        .unwrap_or(false);
    let level = items(container.as_deref(), &rest, &up);
    let level = if container.as_deref() == Some(HIDDEN_GROUP) {
        level
    } else {
        shown(level)
    };
    let idx = match at {
        At::Before(x) => level
            .iter()
            .position(|it| matches!(it, Item::Tab(t) if std::ptr::eq(*t, x)))
            .unwrap_or(0),
        At::After(x) => level
            .iter()
            .position(|it| matches!(it, Item::Tab(t) if std::ptr::eq(*t, x)))
            .map(|i| i + 1)
            .unwrap_or(level.len()),
        At::End => level.len(),
    };
    let mut lo = level[..idx]
        .iter()
        .rev()
        .find(|it| it.first().pinned == class)
        .map(Item::first);
    let hi = level[idx..]
        .iter()
        .find(|it| it.first().pinned == class)
        .map(Item::first);
    // 落在这一层最前 ⇒ 这一层（那一组）的位置跟着变：不能越过它前面那一项（一层层往上找）。
    if lo.is_none() {
        let mut cur = container.clone();
        while let Some(g) = cur {
            let p = up.get(&g).cloned().flatten();
            let sibs = shown(items(p.as_deref(), &rest, &up));
            let Some(pos) = sibs
                .iter()
                .position(|it| matches!(it, Item::Group(id, _) if *id == g))
            else {
                break;
            };
            lo = sibs[..pos]
                .iter()
                .rev()
                .find(|it| it.first().pinned == class)
                .map(Item::first);
            if lo.is_some() {
                break;
            }
            cur = p;
        }
    }
    let mut moves: Vec<Move> = Vec::new();
    let put = |moves: &mut Vec<Move>, t: &BarTab, f: &dyn Fn(&mut Move)| {
        let i = match moves
            .iter()
            .position(|m| m.origin == t.origin && m.sid == t.sid)
        {
            Some(i) => i,
            None => {
                moves.push(Move {
                    origin: t.origin.clone(),
                    sid: t.sid.clone(),
                    rank: None,
                    join: None,
                    leave: None,
                });
                moves.len() - 1
            }
        };
        f(&mut moves[i]);
    };
    // 下界那一条没 rank ⇒ 给它与排在它前面、同一档里没 rank 的补上（接在已有的 rank 后面，先后不变）。
    let lo_rank = match lo {
        Some(l) if l.rank.is_none() => {
            let mut last = rest
                .iter()
                .filter(|t| t.pinned == class)
                .filter_map(|t| t.rank.clone())
                .max();
            let mut got = None;
            for t in rest
                .iter()
                .filter(|t| t.pinned == class && t.rank.is_none())
                .filter(|t| order(t, l) != Ordering::Greater)
            {
                let r = between(last.as_deref(), None);
                put(&mut moves, t, &|m| m.rank = Some(r.clone()));
                last = Some(r.clone());
                got = Some(r);
            }
            got
        }
        Some(l) => l.rank.clone(),
        // 这一层（连往上几层）都空着、后面也没有 ⇒ 落在同一档已有的 rank 后面（不落回栏中间）。
        None if hi.is_none() => rest
            .iter()
            .filter(|t| t.pinned == class)
            .filter_map(|t| t.rank.clone())
            .max(),
        None => None,
    };
    let hi_rank = hi.and_then(|h| h.rank.clone());
    let mut prev = lo_rank;
    for t in &moving {
        let r = between(prev.as_deref(), hi_rank.as_deref());
        put(&mut moves, t, &|m| m.rank = Some(r.clone()));
        prev = Some(r);
    }
    let mut found = None;
    let mut nest = None;
    if let Some(x) = onto {
        let mut members = vec![x];
        members.extend(moving.iter().copied());
        found = Some(Found {
            name: default_name(&members, &read.groups),
            parent: container.clone(),
        });
        for t in members {
            let leave = t.group.clone();
            put(&mut moves, t, &|m| {
                m.join = Some(Join::Found);
                m.leave = leave.clone();
            });
        }
    } else if let Some(id) = group {
        if up.get(id).cloned().flatten() != container {
            nest = Some((id.to_string(), container.clone()));
        }
    } else {
        for t in &moving {
            if t.group != container {
                let leave = t.group.clone();
                let join = container.clone().map(Join::Group);
                put(&mut moves, t, &|m| {
                    m.leave = leave.clone();
                    m.join = join.clone();
                });
            }
        }
    }
    Ok(Plan { moves, found, nest })
}

#[cfg(test)]
#[path = "../../../../tests/common/face-core/bar_tests.rs"]
mod tests;
