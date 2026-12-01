//! **历史页那一列**（帧面 `history-browse`）：几台的会话清单在本机后端并成一列，界面只要看得见的那一窗。
//!
//! ```text
//! history-browse {here, remotes, fresh, query?, sort?, within_days?, hidden?, by, groups, forks, range}
//!   每台一份成品（`history_list::answer_from`：并注解 · 筛 · 补父会话 · 排）：这台现扫；远端那台读本进程记着的副本
//!     （`remote_listing.rs`；`fresh` 里的那几台先同步一次 —— 开页 · 刷新 · 勾回那一台；别的不去问，没读过就说没读过）
//!   ⇒ 并成一列：行按 `at` 并（同一刻按 here · remotes 的先后）、组按 `order` 并
//!   ⇒ 摊成一项一项：按时间看 ＝ 顶层的行（挂在父会话下的分叉跟在展开了的父会话后面），段头记在头里（落在第几项之前）；
//!     按项目看 ＝ 组头 ＋ 开着的组里那几行（搜着字时组都开着）
//!   ⇒ 带键集合那一形（`common/views.rs`）答 `range` 那一窗；头 ＝ 各台几行 · 读没读到 ＋ 几个项目 · 组里几个会话 ＋ 段头
//! ```
//!
//! 判定都在这里与 `history_list.rs`：界面不并、不排、不数，只照项画、照头里的段头与各台那一格画列表顶。
//! 一台读不到不挡别的台：读不到的那台在头里说为什么（它的行不出）；同步慢的那一台由界面另发一问带它的 `fresh`，这一问照手上的答。

use std::collections::{BTreeMap, BTreeSet};

use cmd_wire::cells::Words;
use cmd_wire::sessions::history::listing::{
    HistoryGroup, HistoryHead, HistoryMachineRead as Read, HistoryRow,
};
use cmd_wire::sync::{Patch, Range};
use cmd_wire::Machine;
// 几台并一列 · 分叉挂父：手机会话屏同一份（共享核心）。
use face_core::column::{forks_text, merge_by, nest, sections, Nest};
use serde::{Deserialize, Serialize};

use super::history_list::{answer_from, blocking, filters, listing_annotations, Sort};
use super::remote_listing::Kept;
use crate::common::said::Said;
use crate::common::views::{ViewSource, Views};

/// 一窗至多几项（界面只问看得见的那几十项）。
const WINDOW_MAX: u32 = 2000;

/// 每种问法一份备忘（界面不带记号问，备忘只为这一形；几种看法来回切不互相挤）。
static VIEWS: std::sync::LazyLock<Views> = std::sync::LazyLock::new(|| Views::new(4));

// ───────────────────────── 线上形 ─────────────────────────

/// 怎么看：按时间（缺省）· 按项目。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryBy",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum By {
    #[default]
    Time,
    Project,
}

/// 一台上的一组（按项目看时开合那一格认它）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryGroupId",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroupId {
    /// 哪台（这台逐字 `"<local>"`）。
    pub(crate) origin: Machine,
    pub(crate) key: String,
}

/// 一台上的一个会话（展开了分叉的那几行认它）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryRowId",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(deny_unknown_fields)]
pub(crate) struct RowId {
    /// 哪台（这台逐字 `"<local>"`）。
    pub(crate) origin: Machine,
    pub(crate) sid: String,
}

/// 按项目看时哪几组开着：`open` 是全部的样子，`except` 里那几组反过来。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryFold",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fold {
    pub(crate) open: bool,
    pub(crate) except: Vec<GroupId>,
}

/// `history-browse` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistoryBrowseReq {
    /// 带不带这台。
    pub(crate) here: bool,
    /// 远端那几台（并列时同一刻的行照这台 · 再照这里的先后）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Vec<String>"))]
    pub(crate) remotes: Vec<Machine>,
    /// 先同步这几台的副本再答（开页 · 刷新 · 勾回一台；别的时候空）；须在 `remotes` 里。带了要带期限（请求信封 `within_ms`）：等多久归发起方。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Vec<String>"))]
    pub(crate) fresh: Vec<Machine>,
    /// 同 `history-list`。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) query: Option<String>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) sort: Option<Sort>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) within_days: Option<u64>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) hidden: Option<bool>,
    /// 怎么看。
    pub(crate) by: By,
    /// 按项目看时哪几组开着（搜着字时一律开着）。
    pub(crate) groups: Fold,
    /// 展开了分叉的那几行。
    pub(crate) forks: Vec<RowId>,
    /// 要哪一窗（`limit` 1–2000）。总数在回包的头里。
    pub(crate) range: Range,
}

/// 一台那一格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistoryMachine",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub(crate) struct MachineHead {
    /// 哪台（这台逐字 `"<local>"`）。
    pub(crate) origin: Machine,
    /// 那台筛好的几行（算上只为挂住分叉才带上的父会话）。
    pub(crate) total: u32,
    pub(crate) read: Read,
    /// 远端那台：这一问读到的那份副本的代号（每换一次就变大，`remote_listing` 那一格）。几问的回包先后不定，
    /// 界面同一台只认代号不比已画的小的那一包。这台 · 那台从没读过 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub(crate) seen: Option<i64>,
}

/// 按时间看的一个段头：落在第 `at` 项之前（字是那台写好的）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "HistorySection",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub(crate) struct Section {
    pub(crate) at: u32,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub(crate) text: Words,
}

/// 这一列的头。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryBrowseHead {
    /// 问到的每台（先后同入参：这台在前）。
    pub(crate) machines: Vec<MachineHead>,
    /// 组里一共几个会话（几个项目只进列表头那一句 `said`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) grouped: u64,
    /// 按时间看的段头（按项目看 ⇒ 空）。
    pub(crate) sections: Vec<Section>,
    /// 列表头那一句（按时间 ⇒ 几个会话；按项目 ⇒ 几个项目 · 几个会话），界面照抄。
    pub(crate) said: String,
}

/// 这一列的一项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum HistoryLine {
    // 组头与那一行都装箱：两种项一样大小，一列里混排不按大的那一种占位（线上形不变）。
    /// 按项目看的组头。
    Group {
        group: Box<HistoryGroup>,
        open: bool,
    },
    /// 一行会话：`child` ＝ 挂在展开了的父会话下；`forks` ＝ 它下面挂着几个分叉（`forksOpen` 展没展开）；
    /// `orphan` ＝ 它是分叉、父会话不在这一列里。
    Row {
        row: Box<HistoryRow>,
        child: bool,
        forks: u32,
        forks_open: bool,
        orphan: bool,
        /// 「分叉 N」那颗的字（没有分叉 ⇒ 缺），界面照抄。
        forks_text: Option<String>,
    },
}

crate::wire::typed::codes! {
    /// `history-browse` 的码（一台读不到不算失败：在头里那一格说）。
    pub enum HistoryBrowseErr {
        /// 并的那一趟没做完。
        Failed = "failed",
    }
}

/// `history-browse`：历史页那一列。扫这台在阻塞池里、同步远端那几台并着等，并 · 摊是纯计算 ⇒ 异步档。
pub struct HistoryBrowseCmd;

impl crate::wire::typed::Command for HistoryBrowseCmd {
    const NAME: &'static str = "history-browse";
    type Req = HistoryBrowseReq;
    type Reply = Patch<HistoryBrowseHead, HistoryLine>;
    type Err = HistoryBrowseErr;
}

impl crate::wire::typed::Handle for HistoryBrowseCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistoryBrowseReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<Self::Reply, HistoryBrowseErr> {
        answer(req, cx.tz, cx.until)
            .await
            .map_err(crate::wire::typed::of_fail_with(HistoryBrowseErr::Failed))
    }
}

// ───────────────────────── 问各台 ─────────────────────────

fn bad(what: &str) -> Said {
    crate::common::contract::malformed_said(what).coded("bad_args")
}

/// 一台读到的那一份，或读不到 / 没读过。
pub(crate) enum Got {
    Listing(cmd_wire::sessions::history::listing::Listing),
    /// 读不到、照上一次的副本出（副本 · 为什么 · 副本落下那一刻）。
    Stale {
        listing: cmd_wire::sessions::history::listing::Listing,
        why: String,
        at_ms: i64,
    },
    Failed(String),
    Unread,
}

/// 帧面 `history-browse` 的本体（`tz` ＝ 看的那一台的时区；`until` ＝ 发起方给的截止时刻，同步远端那几台时照它等）。
pub(crate) async fn answer(
    req: HistoryBrowseReq,
    tz: crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
) -> Result<Patch<HistoryBrowseHead, HistoryLine>, Said> {
    let ask = filters(req.query.as_deref(), req.sort, req.within_days, req.hidden)?;
    if !(1..=WINDOW_MAX).contains(&req.range.limit) {
        return Err(bad("`range.limit` must be 1..=2000"));
    }
    let mut seen = BTreeSet::new();
    for m in &req.remotes {
        // 这台走 `here`：`remotes` 里只许别台的名字（不然这台会在一列里出两回）。
        if !m.is_remote() || !seen.insert(m) {
            return Err(bad("`remotes` must be distinct names of other machines"));
        }
    }
    if let Some(m) = req.fresh.iter().find(|m| !seen.contains(m)) {
        return Err(bad(&format!(
            "`fresh` names `{m}`, which is not in `remotes`"
        )));
    }
    if !req.fresh.is_empty() && until.is_none() {
        return Err(bad(
            "`within_ms` is required when `fresh` asks another machine: how long to wait belongs to the asker",
        ));
    }
    // 远端那几台并着同步（各自一个任务），这台同时在阻塞池里扫。
    let syncs: Vec<_> = req
        .remotes
        .iter()
        .map(|m| {
            let sync = req.fresh.contains(m);
            let (m, tz) = (m.clone(), tz.clone());
            tokio::spawn(async move {
                let name = m.to_string();
                // 同步那几台先同步（成了换进副本表，没成的那一句副本表记下了）；之后一律照副本表读、连那一份的代号：
                // 成了 ⇒ 新的那份，没成 ⇒ 旧副本标旧 · 或只有那一句。
                if sync {
                    if let Err(e) = super::remote_listing::listing(&name, true, &tz, until).await {
                        tracing::debug!("history-browse: sync of {name} did not land: {}", e.said);
                    }
                }
                let (kept, seen) = super::remote_listing::kept_seen(&name);
                let got = match kept {
                    Kept::Got(l) => Got::Listing(l),
                    Kept::Stale {
                        listing,
                        why,
                        at_ms,
                    } => Got::Stale {
                        listing,
                        why,
                        at_ms,
                    },
                    Kept::Failed(why) => Got::Failed(why),
                    Kept::Unread => Got::Unread,
                };
                (m, got, seen)
            })
        })
        .collect();
    let here = if req.here {
        Some(match blocking(super::history_list::machine_listing).await {
            Ok(l) => Got::Listing(l),
            Err(s) => Got::Failed(s.said),
        })
    } else {
        None
    };
    let mut got: Vec<(Machine, Got)> = here.map(|g| (Machine::local(), g)).into_iter().collect();
    let mut seens: Vec<(Machine, i64)> = Vec::new();
    for s in syncs {
        let (m, g, seen) = s.await.map_err(|e| {
            Said::new(
                "failed",
                crate::common::said::IntoNote::into_note(Said::with_raw(
                    copy_core::copy_text("beHistoryJoin.blocking.unfinished", &[]),
                    e,
                )),
            )
        })?;
        if let Some(n) = seen {
            seens.push((m.clone(), n));
        }
        got.push((m, g));
    }
    let shape = Shape {
        by: req.by,
        all_open: ask.query.is_some(),
        fold: req.groups,
        forks: req.forks.into_iter().map(|r| (r.origin, r.sid)).collect(),
    };
    let range = req.range;
    blocking(move || {
        let now = crate::common::time::now_ms() as i64;
        let (mut machines, answered) = per_machine(got, &ask, now, &tz);
        for h in &mut machines {
            h.seen = seens.iter().find(|(m, _)| *m == h.origin).map(|(_, n)| *n);
        }
        let filters = serde_json::json!([ask.query, ask.by_created, ask.within_ms, ask.hidden]);
        Ok(patch_from(
            &VIEWS,
            &filters.to_string(),
            machines,
            &answered,
            &shape,
            Some(range),
        ))
    })
    .await
}

/// 一台的成品（读到了的那几台）。
pub(crate) struct Answered {
    pub(crate) head: HistoryHead,
    pub(crate) rows: Vec<HistoryRow>,
}

/// 各台读到的 ⇒ 各台那一格 ＋ 读到了的那几台的成品（`history_list::answer_from`，一台一份）。
pub(crate) fn per_machine(
    got: Vec<(Machine, Got)>,
    ask: &super::history_list::Ask,
    now_ms: i64,
    tz: &crate::common::time::Tz,
) -> (Vec<MachineHead>, Vec<Answered>) {
    let mut heads = Vec::new();
    let mut answered = Vec::new();
    for (machine, g) in got {
        match g {
            Got::Listing(l) => {
                let (head, rows) = product(&l, &machine, ask, now_ms, tz);
                heads.push(MachineHead {
                    origin: machine,
                    total: u32::try_from(rows.len()).unwrap_or(u32::MAX),
                    read: Read::Ok {
                        notice: head.notice.clone(),
                    },
                    seen: None,
                });
                answered.push(Answered { head, rows });
            }
            Got::Stale {
                listing,
                why,
                at_ms,
            } => {
                let (head, rows) = product(&listing, &machine, ask, now_ms, tz);
                heads.push(MachineHead {
                    origin: machine,
                    total: u32::try_from(rows.len()).unwrap_or(u32::MAX),
                    read: Read::Stale {
                        why,
                        at: crate::common::time::history_at_text(at_ms, now_ms, tz),
                    },
                    seen: None,
                });
                answered.push(Answered { head, rows });
            }
            Got::Failed(why) => heads.push(MachineHead {
                origin: machine,
                total: 0,
                read: Read::Failed { why },
                seen: None,
            }),
            Got::Unread => heads.push(MachineHead {
                origin: machine,
                total: 0,
                read: Read::Unread,
                seen: None,
            }),
        }
    }
    (heads, answered)
}

/// 一台的清单 ⇒ 它的成品（并它自己带来的注解 · 筛 · 排）。
fn product(
    l: &cmd_wire::sessions::history::listing::Listing,
    origin: &Machine,
    ask: &super::history_list::Ask,
    now_ms: i64,
    tz: &crate::common::time::Tz,
) -> (HistoryHead, Vec<HistoryRow>) {
    let ann = listing_annotations(l);
    answer_from(
        l,
        origin,
        ann.as_ref().map_err(Clone::clone),
        ask,
        now_ms,
        tz,
    )
}

// ───────────────────────── 并成一列 ─────────────────────────

/// 摊成一项一项要的那几格（入参里决定这一列长什么样的，问法键里也是它们）。
pub(crate) struct Shape {
    pub(crate) by: By,
    /// 搜着字 ⇒ 组都开着（命中的就在眼前）。
    pub(crate) all_open: bool,
    pub(crate) fold: Fold,
    pub(crate) forks: BTreeSet<(Machine, String)>,
}

impl Shape {
    fn open(&self, g: &HistoryGroup) -> bool {
        let id = GroupId {
            origin: g.origin.clone(),
            key: g.key.clone(),
        };
        self.all_open || (self.fold.open != self.fold.except.contains(&id))
    }
}

type Id = (Machine, String);

fn id_of(r: &HistoryRow) -> Id {
    (r.origin.clone(), r.session_id.clone())
}

fn parent_of(r: &HistoryRow) -> Option<Id> {
    r.forked_from_session_id
        .as_ref()
        .map(|p| (r.origin.clone(), p.clone()))
}

/// 一项的键（同一个会话在两台上是两项；组头另一种）。
fn key_of(line: &HistoryLine) -> String {
    match line {
        HistoryLine::Group { group, .. } => {
            format!("g\u{1f}{}\u{1f}{}", group.origin, group.key)
        }
        HistoryLine::Row { row, .. } => {
            format!("r\u{1f}{}\u{1f}{}", row.origin, row.session_id)
        }
    }
}

/// 摊好的一列：每一项 · 段头 · 几个项目 · 组里几个会话。
pub(crate) struct Laid {
    pub(crate) lines: Vec<HistoryLine>,
    pub(crate) sections: Vec<Section>,
    pub(crate) projects: u32,
    pub(crate) grouped: u64,
}

/// 读到了的那几台 ⇒ 并成一列、摊成一项一项（[`Shape`]）。
pub(crate) fn lay(answered: &[Answered], shape: &Shape) -> Laid {
    let row_lists: Vec<&[HistoryRow]> = answered.iter().map(|a| a.rows.as_slice()).collect();
    let rows = merge_by(&row_lists, |r| r.at);
    // 分叉挂父（同一台；只认这一列里有的父会话）：挂在父下的跟在展开了的父后面。
    let nested = nest(&rows, id_of, parent_of, &shape.forks);
    let line = |r: &HistoryRow, n: Nest| HistoryLine::Row {
        row: Box::new(r.clone()),
        child: n.child,
        forks: n.forks,
        forks_open: n.forks_open,
        orphan: n.orphan,
        forks_text: forks_text(&n),
    };
    let mut laid = Laid {
        lines: Vec::new(),
        sections: Vec::new(),
        projects: 0,
        grouped: 0,
    };
    match shape.by {
        By::Time => {
            // 分段头是那台写好的字，照 `column::sections` 切（换了字就起新的一段，挂在父下的跟着父）；这一形一行一条，段起在第几行就是第几条。
            laid.sections = sections(&nested, |r| r.section_text.clone())
                .into_iter()
                .map(|(at, text)| Section {
                    at: u32::try_from(at).unwrap_or(u32::MAX),
                    text,
                })
                .collect();
            laid.lines = nested.iter().map(|&(r, n)| line(r, n)).collect();
        }
        By::Project => {
            let group_lists: Vec<&[HistoryGroup]> =
                answered.iter().map(|a| a.head.groups.as_slice()).collect();
            let groups = merge_by(&group_lists, |g| g.order);
            laid.projects = u32::try_from(groups.len()).unwrap_or(u32::MAX);
            laid.grouped = groups.iter().map(|g| g.count).sum();
            // 每组那几行：顶层的行进它自己那一组，挂在父下的跟着父。
            let mut by_group: BTreeMap<(Machine, &str), Vec<(&HistoryRow, Nest)>> = BTreeMap::new();
            let mut at: Option<(Machine, &str)> = None;
            for &(r, n) in &nested {
                if !n.child {
                    at = Some((r.origin.clone(), r.group.as_str()));
                }
                if let Some(k) = &at {
                    by_group.entry(k.clone()).or_default().push((r, n));
                }
            }
            for g in groups {
                let open = shape.open(g);
                laid.lines.push(HistoryLine::Group {
                    group: Box::new(g.clone()),
                    open,
                });
                if !open {
                    continue;
                }
                let gk = (g.origin.clone(), g.key.as_str());
                for &(r, n) in by_group.get(&gk).into_iter().flatten() {
                    laid.lines.push(line(r, n));
                }
            }
        }
    }
    laid
}

/// 一问在数据层眼里的样子：问法的键 ＝ 决定这一列的那几格（不含窗口）；此刻的全部项 ＝ 摊好的那一列。
struct Source {
    key: String,
    head: HistoryBrowseHead,
    lines: Vec<(String, HistoryLine)>,
}

impl ViewSource for Source {
    type Head = HistoryBrowseHead;
    type Item = HistoryLine;
    fn ask_key(&self) -> String {
        self.key.clone()
    }
    fn now(&self) -> (HistoryBrowseHead, Vec<(String, HistoryLine)>) {
        (self.head.clone(), self.lines.clone())
    }
}

/// 各台那一格 ＋ 读到了的成品 ⇒ 经数据层答成 `range` 那一窗（界面不带记号 ⇒ 整份那一窗）。`filters` ＝ 筛排那几格（进问法的键）。
pub(crate) fn patch_from(
    views: &Views,
    filters: &str,
    machines: Vec<MachineHead>,
    answered: &[Answered],
    shape: &Shape,
    range: Option<Range>,
) -> Patch<HistoryBrowseHead, HistoryLine> {
    let laid = lay(answered, shape);
    let key = serde_json::json!([
        machines.iter().map(|m| &m.origin).collect::<Vec<_>>(),
        shape.by,
        shape.all_open,
        shape.fold,
        shape.forks,
        filters,
    ])
    .to_string();
    let src = Source {
        key,
        head: HistoryBrowseHead {
            said: match shape.by {
                By::Time => copy_core::copy_text(
                    "history.group.count",
                    &[(
                        "n",
                        &machines.iter().map(|m| m.total).sum::<u32>().to_string(),
                    )],
                ),
                By::Project => copy_core::copy_text(
                    "history.list.countProjects",
                    &[
                        ("p", &laid.projects.to_string()),
                        ("n", &laid.grouped.to_string()),
                    ],
                ),
            },
            machines,
            grouped: laid.grouped,
            sections: laid.sections,
        },
        lines: laid.lines.into_iter().map(|l| (key_of(&l), l)).collect(),
    };
    views.answer(&src, None, range)
}

#[cfg(test)]
#[path = "../../../tests/backend/history/history_browse_tests.rs"]
mod tests;
