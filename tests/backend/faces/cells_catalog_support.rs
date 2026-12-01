//! 格目录的测试档那一半：整份目录（[`catalog`]）· 冻结格（[`FROZEN`]）。
//! 判据（`cells_catalog_tests`）· 金样 `cells-catalog.golden.json` · 主 crate `build_id_guard` 的冻结格指纹读它（经 `test-support`）；
//! 生产里只有 `view` 投影读成品名与路径（登记处各功能的 `products`）。

use super::*;

/// 一件成品哪几格冻结。
pub enum Frozen {
    /// 没有前端照它逐格读到「缺一格就坏」的地步。
    No,
    /// 整件：每一格都冻结（今天的、以后加的）。
    All,
    /// 只这几格（目录里的路径写法）：第二个前端读的那一截；其余的格照常可改。
    Cells(&'static [&'static str]),
}

impl Frozen {
    /// 这一格冻结不冻结。
    pub fn holds(&self, path: &str) -> bool {
        match self {
            Frozen::No => false,
            Frozen::All => true,
            Frozen::Cells(c) => c.contains(&path),
        }
    }
}

/// 整份目录（纯计算，不读盘）：`{products: [{name, cells: [{path, kind, type, frozen}]}]}`。
/// 成品由调用方交（全集在登记处 `FEATURES`，本包够不着），次序就是目录的次序。
pub fn catalog<'a>(products: impl IntoIterator<Item = &'a Product>) -> serde_json::Value {
    let products: Vec<serde_json::Value> = products
        .into_iter()
        .map(|p| {
            let cells: Vec<serde_json::Value> = cells_of(p)
                .0
                .into_iter()
                .map(|c| {
                    serde_json::json!({"path": c.path, "kind": c.kind, "type": c.ty, "frozen": frozen_of(p.name).holds(&c.path)})
                })
                .collect();
            serde_json::json!({"name": p.name, "cells": cells})
        })
        .collect();
    serde_json::json!({"products": products})
}

/// 每件成品哪几格冻结（登记处的成品每件恰好一行，判据钉）：两个前端（桌面界面 · 手机）都照它读的那几格 —— 删 / 改名 / 换类型 ⇒ 判据红
/// （对的是落盘的格目录金样：金样里标了冻结的格、目录里没了或换了样，重写金样也不放行）。
pub const FROZEN: &[(&str, Frozen)] = &[
    ("record", Frozen::All),
    ("facts", Frozen::No),
    ("needs_row", Frozen::No),
    ("index_row", Frozen::No),
    ("read_row", Frozen::All),
    (
        "session_added",
        Frozen::Cells(&[
            "sid",
            "path",
            "cwd",
            "name",
            "agent_kind",
            "face.dot",
            "face.life.activity",
            "face.can.stop.can",
            "face.settled",
            "face.name",
            "face.tone",
            "face.can.model.can",
            "face.can.model.why",
            "face.can.permission.can",
            "face.can.permission.why",
            "background",
        ]),
    ),
    (
        "session_status",
        Frozen::Cells(&[
            "sid",
            "face.dot",
            "face.life.activity",
            "face.can.stop.can",
            "face.settled",
            "face.name",
            "face.tone",
            "face.can.model.can",
            "face.can.model.why",
            "face.can.permission.can",
            "face.can.permission.why",
        ]),
    ),
    (
        "session_left",
        Frozen::Cells(&[
            "sid",
            "face.dot",
            "face.life.by",
            "face.settled",
            "face.name",
            "face.tone",
            "face.can.model.can",
            "face.can.model.why",
            "face.can.permission.can",
            "face.can.permission.why",
        ]),
    ),
    (
        "quota_read",
        Frozen::Cells(&[
            "state",
            "text",
            "detail",
            "names.slots.*",
            "accounts[].account",
            "accounts[].rows[][].text",
            "accounts[].rows[][].tone",
            "accounts[].warm.act",
            "accounts[].warm.at",
            "accounts[].warm.text",
            "unseen[].account",
            "unseen[].rows[][].text",
            "unseen[].rows[][].tone",
            "unseen[].warm.act",
            "unseen[].warm.at",
            "unseen[].warm.text",
        ]),
    ),
    (
        "history_list",
        Frozen::Cells(&[
            "up.*.sessionId",
            "up.*.label",
            "up.*.atText",
            "up.*.sectionText",
            "up.*.projectPath",
            "up.*.jsonlPath",
            "up.*.agent",
            "up.*.agentTag",
            "up.*.face.dot",
            "up.*.face.life.activity",
            "up.*.face.settled",
            "up.*.face.name",
            "up.*.face.tone",
            "up.*.face.can.model.can",
            "up.*.face.can.model.why",
            "up.*.face.can.permission.can",
            "up.*.face.can.permission.why",
            "up.*.starred",
            "up.*.customTitle",
            "up.*.hidden.by",
            "up.*.hidden.said",
            "held",
            "whole",
            "same",
            "order[]",
            "head.total",
            "head.info.notice",
        ]),
    ),
    // 组（`groups-read`）：手机会话列表按组分段照这几格摆（段头 · 组员 · 固定 · 那台没读全那一句）。
    (
        "groups_read",
        Frozen::Cells(&[
            "groups[].id",
            "groups[].title",
            "groups[].counts[].text",
            "groups[].members[].sid",
            "groups[].members[].facts.title",
            "groups[].members[].facts.cwd",
            "groups[].members[].face.dot",
            "groups[].members[].face.name",
            "groups[].members[].face.tone",
            "pinned[].sid",
            "pinned[].facts.title",
            "pinned[].face.dot",
            "machines[].read.is",
            "machines[].read.why",
        ]),
    ),
    // 这五件手机或界面解的回包形状由线上回包金样（`wire-replies.golden.json`，Rust 写 · Kotlin 解了写回逐字节同）与各自的跨语言金样钉，
    // 不经格目录冻结（形状已由这些金样钉住，`data_report` 那一件是足迹钉样 `footprint-wire.pin.txt`）。
    ("rotation_view", Frozen::No),
    ("files_ls", Frozen::No),
    ("ext_list", Frozen::No),
    ("terminals_list", Frozen::No),
    ("data_report", Frozen::No),
];

/// 那件成品的冻结格（[`FROZEN`] 里没登 ⇒ 不冻结；登没登全由判据管）。
pub fn frozen_of(name: &str) -> &'static Frozen {
    FROZEN
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(&Frozen::No, |(_, f)| f)
}

/// 会话事实里血缘那两格的真判定（`history_face::kin_of`，本包私有）：格目录判据挂在主 crate，补金样没有的那两格经这里取。
pub fn kin_of(
    home: impl crate::agents::IntoHomes,
    sid: &str,
    here: &crate::history::session_hidden::Here,
) -> (
    Option<crate::observe::recognize::facts::Kin>,
    Vec<crate::observe::recognize::facts::Kin>,
) {
    crate::faces::sessions::history::history_face::kin_of(home, sid, here)
}
