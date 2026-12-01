//! 帧里的小成品现算（`changed.body`）：现算的那几个主题列在 [`COMPUTED`] 一张表里，一行 ＝ 主题 · 重问那条命令的名 · 跑它自己的那个处理器
//! （与客户端重问拿到的是同一份，实现只一处）；主题表的 `reask` 与这张表逐行相等由判据钉住（`wire/topic_tests.rs`）。
//!
//! 只由 `main` 装进 [`crate::wire::topic_hook`]（发端经那一层调）：这一份够得着每一条命令的处理器，
//! 发端（watcher · tap）被几乎整棵树引用，直接引它会让「这条命令够不够得着 X」那几张按文件引用图算的判据把每条命令都连上。

use crate::wire::topic::Topic;
use crate::wire::typed::{Command, Cx, Handle as _};
use crate::wire::Changed;

/// 跑一个现算主题那条命令的处理器、包成带体的那一臂：`key` ＝ 帧里那一格（要 `key` 却没给 ⇒ `None`）。
pub type Run = fn(Option<&str>, Cx) -> Option<Changed>;

/// 现算小成品的那几个主题：（主题 · 重问那条命令的名 ＝ 主题表那一行的 `reask` · 跑它的处理器）。
/// 那条命令答不成 ⇒ 那一臂不带体（客户端重问；上限在 [`crate::wire::Frame::changed`] 判）。
pub const COMPUTED: &[(Topic, &str, Run)] = &[
    (
        Topic::Quota,
        crate::faces::accounts::rotation::rotation_face::QuotaReadCmd::NAME,
        |_, cx| {
            Some(Changed::Quota {
                body: crate::wire::spec::finish(
                    crate::faces::accounts::rotation::rotation_face::QuotaReadCmd::run(
                        cmd_wire::accounts::quota::QuotaReadReq {},
                        cx,
                    ),
                )
                .ok(),
            })
        },
    ),
    (
        Topic::RotationStrategies,
        crate::faces::accounts::rotation::rotation_view_face::RotationStrategies::NAME,
        |_, cx| {
            Some(Changed::RotationStrategies {
                body: crate::wire::spec::finish(
                    crate::faces::accounts::rotation::rotation_view_face::RotationStrategies::run(
                        Default::default(),
                        cx,
                    ),
                )
                .ok(),
            })
        },
    ),
    (
        Topic::Tasks,
        crate::faces::feature_face::TasksListCmd::NAME,
        |key, cx| {
            let sid = key?.to_string();
            Some(Changed::Tasks {
                body: crate::wire::spec::finish(crate::faces::feature_face::TasksListCmd::run(
                    crate::faces::feature_face::TasksListReq { sid: sid.clone() },
                    cx,
                ))
                .ok(),
                key: sid,
            })
        },
    ),
];

/// 现算一个主题带体的那一臂：体就是重问那条命令的回包（类型照那一臂），照 [`COMPUTED`] 分派。
/// 不现算的主题 · 要 `key` 却没给 ⇒ `None`（发端自己造那一臂）。
/// 同步跑（读那台自己的盘，毫秒级）：抄送那一路一阵轮换节点只调一次、各条连接共用（`stream/tap.rs` 的 `NodeBodies`）；watcher 那一路一件调一次。
/// `tz` ＝ 这条连接看的那一台的时区（attach 带来的）：成品里的时刻字按它写，与客户端带同一个 `tz` 重问拿到的是同一份。
pub fn body_now(topic: Topic, key: Option<&str>, tz: &crate::common::time::Tz) -> Option<Changed> {
    let (_, _, run) = COMPUTED.iter().find(|(t, ..)| *t == topic)?;
    run(
        key,
        Cx {
            tz: tz.clone(),
            ..Default::default()
        },
    )
}
