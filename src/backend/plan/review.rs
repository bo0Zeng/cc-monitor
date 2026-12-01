//! 计划「要你看」的认可与「退回」的记录：住 `~/.cc-monitor/plan-review.json`（`relay_route_core::PLAN_REVIEW_REL`），
//! 后端自己的状态，不是用户数据 —— 计划仓（`.planned-build/`）一个字节都不写，认可不回写 pb。
//!
//! - 认可：`工作区 ⇒ 片 ⇒ [键]`。键带条目的版本（[`super::needs`]），版本换了就对不上、那一条再出；
//!   每次写只留那一片此刻还在的键（过了版本的顺手清掉）。
//! - 退回：`工作区 ⇒ 片 ⇒ 格 ⇒ 那一次`（送给谁 · 送没送到 · 当时的子格与正文摘要），同一格后退回的盖掉早的那一次。
//! - 问图用的别名：这台一条（问图框里最近选的那条，下次预选）。
//!
//! 读三态（不在 ＝ 什么都没记 · 读不懂 ＝ 不覆盖、照没记算，写的那一刻回错）；读—改—写在跨进程锁里、原子写。
//! 全仓唯一的写口是本模块的 `answer_*` 三个与 [`ask_at`]：认可两个只从 `faces/plan/plan_review_face.rs` 进，记退回那一个只从 `faces/plan/plan_return_face.rs` 进，
//! 问图用的别名只从 `faces/plan/plan_ask_face.rs` 进。

use super::needs::{self, Returned};
use crate::common::said::Said;
use crate::platform::fs::Own;
use cmd_wire::plan::{PlanRead, PlanReturned};
use copy_core::copy_text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 那一份：状态（读不懂不覆盖；落点 · 版本 · 读上限照表）。
const DOC: crate::common::own_state::Doc<Review> =
    crate::common::own_state::Doc::of(&relay_route_core::PLAN_REVIEW_FILE);

/// 记下的两样。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Review {
    /// 工作区 ⇒ 片 ⇒ 认可过的键。
    #[serde(default)]
    acks: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// 工作区 ⇒ 片 ⇒ 格 ⇒ 最近那一次退回。
    #[serde(default)]
    returns: BTreeMap<String, BTreeMap<String, BTreeMap<String, Returned>>>,
    /// 这台问图用的那条别名（问图框里最近选的那条）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ask: Option<String>,
}

impl Review {
    /// 这台问图用的那条别名（计划页［问这一块…］预选它）。
    pub fn ask(&self) -> Option<&str> {
        self.ask.as_deref()
    }

    /// 这一条认可过没有。
    pub(crate) fn acked(&self, ws: &str, slice: &str, key: &str) -> bool {
        self.acks
            .get(ws)
            .and_then(|s| s.get(slice))
            .is_some_and(|k| k.iter().any(|x| x == key))
    }

    /// 顶块那一条认可时记着的 rev（进程刚起、还不知道顶块哪次进的那一步时先用它）。
    pub fn prior(&self, ws: &str, slice: &str) -> Option<String> {
        self.acks
            .get(ws)?
            .get(slice)?
            .iter()
            .rev()
            .find_map(|k| k.strip_prefix("top:").map(str::to_string))
    }

    /// 这一格最近那一次退回。
    pub(crate) fn returned(&self, ws: &str, slice: &str, cell: &str) -> Option<&Returned> {
        self.returns.get(ws)?.get(slice)?.get(cell)
    }

    /// 给一份成品（[`super::book::Book`] 出的）标上：认可过的那几条摘掉 · 每片与整份的需手动数（`needCount`）·
    /// 退回过的格此刻的状态（`returned`：[`needs::landing`]；没退回过 ⇒ `null`；顶块那一次记在片上）。
    pub fn annotate(&self, doc: &mut PlanRead) {
        let ws = doc.workspace.clone();
        needs::mark_acked(doc, &|slice, key| self.acked(&ws, slice, key));
        let mut total = 0u32;
        for sl in &mut doc.slices {
            let n = needs::count_slice(sl);
            total = total.saturating_add(n);
            sl.need_count = n;
            // 顶块（`project`）退回过 ⇒ 那一片顶上带它此刻落没落地（与格同一判法）。
            sl.returned = match (
                self.returned(&ws, &sl.name, needs::TOP_BLOCK),
                needs::target(sl, needs::TOP_BLOCK),
            ) {
                (Some(r), Some(t)) => Some(needs::landing(r, &t, &sl.cells)),
                _ => None,
            };
            let landed: Vec<Option<PlanReturned>> = sl
                .cells
                .iter()
                .map(|c| {
                    self.returned(&ws, &sl.name, &c.id)
                        .map(|r| needs::landing(r, &needs::Target::of_cell(c), &sl.cells))
                })
                .collect();
            for (c, st) in sl.cells.iter_mut().zip(landed) {
                c.returned = st;
            }
        }
        doc.need_count = total;
    }
}

/// 这台机器上那份文件的路径；家目录解析不出来 ⇒ `None`。
pub fn review_path() -> Option<PathBuf> {
    Some(crate::platform::paths::home_join(
        &crate::platform::paths::home_dir()?,
        relay_route_core::PLAN_REVIEW_REL,
    ))
}

/// 读一次（三态）。
pub(crate) fn read_at(path: &Path) -> crate::common::own_state::Read<Review> {
    DOC.read(path)
}

/// 标成品用：读不懂的那份照什么都没记算（写的那一刻才回错）。
pub fn current(path: Option<&Path>) -> Review {
    match path.map(read_at) {
        Some(crate::common::own_state::Read::Present(r)) => r,
        _ => Review::default(),
    }
}

/// [`current`]，读 `own` 那个家里的那一份：认可写口写哪份，写完答数就读哪份。
pub fn current_at(own: &Own) -> Review {
    current(own.at_home(DOC.rel).ok().as_ref().map(|p| p.as_path()))
}

/// 读—改—写一次（跨进程锁里；读不懂的不覆盖）。
fn edit_at(own: &Own, f: impl FnOnce(&mut Review)) -> Result<(), Said> {
    let no_home =
        |_| crate::common::said::Said::new("io_failed", copy_text("bePlan.review.noHome", &[]));
    let dir = own.home_dir().map_err(no_home)?;
    let file = own.at_home(DOC.rel).map_err(no_home)?;
    own.ensure_dir(&dir).map_err(|e| {
        crate::common::said::Said::new(
            "io_failed",
            crate::common::said::Said::with_raw(
                copy_text(
                    "bePlan.review.mkdirFailed",
                    &[("dir", &dir.as_path().display().to_string())],
                ),
                e,
            ),
        )
    })?;
    let held = own
        .lock(&dir)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    let mut r = match read_at(file.as_path()) {
        crate::common::own_state::Read::Absent => Review::default(),
        crate::common::own_state::Read::Present(r) => r,
        crate::common::own_state::Read::Unreadable(why) => {
            return Err(crate::common::said::Said::new("review_unreadable", why))
        }
    };
    f(&mut r);
    DOC.write(own, &dir, &held, &r)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))
}

/// 认可一条：那一片只留此刻还在的键（`live`）＋ 这一条。
pub(crate) fn ack_at(
    own: &Own,
    ws: &str,
    slice: &str,
    key: &str,
    live: &[String],
) -> Result<(), Said> {
    edit_at(own, |r| {
        let keys = r
            .acks
            .entry(ws.to_string())
            .or_default()
            .entry(slice.to_string())
            .or_default();
        keys.retain(|k| live.contains(k) && k != key);
        keys.push(key.to_string());
    })
}

/// 撤掉一条认可（没有也不算错）。
pub(crate) fn unack_at(own: &Own, ws: &str, slice: &str, key: &str) -> Result<(), Said> {
    edit_at(own, |r| {
        if let Some(s) = r.acks.get_mut(ws) {
            if let Some(k) = s.get_mut(slice) {
                k.retain(|x| x != key);
                if k.is_empty() {
                    s.remove(slice);
                }
            }
            if s.is_empty() {
                r.acks.remove(ws);
            }
        }
    })
}

/// 记一次退回（盖掉那一格上一次）。
pub(crate) fn returned_at(
    own: &Own,
    ws: &str,
    slice: &str,
    cell: &str,
    rec: Returned,
) -> Result<(), Said> {
    edit_at(own, |r| {
        r.returns
            .entry(ws.to_string())
            .or_default()
            .entry(slice.to_string())
            .or_default()
            .insert(cell.to_string(), rec);
    })
}

/// `plan-ack` 的写口（**只从 `faces/plan/plan_review_face.rs` 进**）。
pub fn answer_ack(
    own: &Own,
    ws: &str,
    slice: &str,
    key: &str,
    live: &[String],
) -> Result<(), Said> {
    ack_at(own, ws, slice, key, live)
}

/// `plan-unack` 的写口（同上）。
pub fn answer_unack(own: &Own, ws: &str, slice: &str, key: &str) -> Result<(), Said> {
    unack_at(own, ws, slice, key)
}

/// `plan-return` 送出去之后记那一次的写口（**只从 `faces/plan/plan_return_face.rs` 进**）。
pub fn answer_returned(
    own: &Own,
    ws: &str,
    slice: &str,
    cell: &str,
    rec: Returned,
) -> Result<(), Said> {
    returned_at(own, ws, slice, cell, rec)
}

/// 记这台问图用的那条别名（盖掉上一条；**只从 `faces/plan/plan_ask_face.rs` 进**）。
pub fn ask_at(own: &Own, alias: &str) -> Result<(), Said> {
    edit_at(own, |r| r.ask = Some(alias.to_string()))
}

#[cfg(test)]
#[path = "../../../tests/backend/plan/review_tests.rs"]
mod tests;
