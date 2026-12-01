//! 带键集合的同步格式：客户端带上本地副本的版本标记发起查询，后端响应「未变化 / 只返回变化项 / 全量」。
//! 比较在后端进行（`backend/common/views.rs`）；此处只有线上格式与客户端的机械更新步骤 [`Hand::apply`]（Rust 消费方共用；手机端按同一份金样实现）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 本地副本的版本标记：不透明，客户端只保存并原样传回。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "SyncHeld", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(transparent)]
pub struct Held(pub String);

/// 只请求一个窗口：排序后从第 `from` 项起、至多 `limit` 项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "SyncRange", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub from: u32,
    pub limit: u32,
}

/// 本次查询的「头部」：全量的项数（不限于当前窗口）＋ 业务自定义字段（分组 · 是否截断 · 面包屑 …）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "SyncHead", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Head<H> {
    pub total: u32,
    pub info: H,
}

/// 单次响应：`same` ⇒ 无变化（`order` `head` 为 null、`up` 为空）；`whole` ⇒ 本地副本作废、`up` 即当前窗口的全部；
/// 否则 `up` 是变化或新增的项，`order`（当前窗口的键，按排序）· `head` 只在变化时携带。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "SyncPatch", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Patch<H, T> {
    pub held: Held,
    pub whole: bool,
    pub same: bool,
    pub order: Option<Vec<String>>,
    pub up: BTreeMap<String, T>,
    pub head: Option<Head<H>>,
    /// 该响应在目标机器上的采样时间（时刻 ＋ 已生成的「采样于 …」）：不计入摘要（每次查询都是当前时刻，计入后就永远无法返回 `same`），`same` 响应也携带；
    /// 离线时客户端原样显示。只有填写它的集合携带（目前是 `files-ls`，由文件窗口的断线提示条读取），其他集合省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub seen: Option<crate::cells::SeenAt>,
}

/// 客户端的本地副本：版本标记 ＋ 当前窗口的顺序 ＋ 各项 ＋ 头部。空副本 ＝ 从未查询（不带版本标记查询 ⇒ 全量）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand<H, T> {
    pub held: Option<Held>,
    pub order: Vec<String>,
    pub items: BTreeMap<String, T>,
    pub head: Option<Head<H>>,
}

impl<H, T> Default for Hand<H, T> {
    fn default() -> Self {
        Hand {
            held: None,
            order: Vec::new(),
            items: BTreeMap::new(),
            head: None,
        }
    }
}

impl<H, T> Hand<H, T> {
    /// 按响应更新，不含判断逻辑：`same` ⇒ 只更新版本标记；`whole` ⇒ 先清空；携带 `order` / `head` 则替换；`up` 覆盖写入；只保留键在 `order` 中的项。
    pub fn apply(&mut self, p: Patch<H, T>) {
        self.held = Some(p.held);
        if p.same {
            return;
        }
        if p.whole {
            self.items.clear();
            self.order.clear();
            self.head = None;
        }
        if let Some(order) = p.order {
            self.order = order;
        }
        if let Some(head) = p.head {
            self.head = Some(head);
        }
        self.items.extend(p.up);
        let keep: std::collections::HashSet<&String> = self.order.iter().collect();
        self.items.retain(|k, _| keep.contains(k));
    }

    /// 按顺序展开（键在 `order` 中但 `items` 中不存在的项不输出）。
    pub fn in_order(&self) -> impl Iterator<Item = &T> + '_ {
        self.order.iter().filter_map(|k| self.items.get(k))
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/sync_tests.rs"]
mod tests;
