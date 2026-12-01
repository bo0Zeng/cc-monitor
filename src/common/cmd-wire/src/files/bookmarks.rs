//! 书签两条命令（`bookmarks-read` · `bookmarks-edit`）的线上类型：书签归该机器的后端所有（`~/.cc-monitor/bookmarks.json`，
//! 后端 `control/files/bookmarks.rs` 是唯一的写入者），文件窗口与手机按机器名向它查询，本机与远程机器使用同一类型。
//!
//! 「当前这些目录是否在书签中、各是第几条」由后端回答：两条命令的请求参数都可携带窗口各栏当前的目录（`at`，几栏就几个），
//! 响应的 `here` 按查询的路径逐一给出下标（不在书签中的不列）。
//!
//! 目录如何规范化、按什么比较，只在后端 `control/files/bookmarks.rs` 中判定；窗口与手机按响应渲染。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `bookmarks-read` 的请求参数（缺失 · `null` · `{}` 都接受，多出任何键都拒绝）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BookmarksReadReq {
    /// 各栏当前的目录（该机器上的绝对路径）：响应的 `here` 给出每一个是第几条。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub at: Vec<String>,
}

/// `bookmarks-edit` 的操作类型（内联进请求参数的生成类型，不单独生成）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "camelCase")]
pub enum BookmarkOp {
    /// 对每一条：已存在则删除，不存在则添加到末尾（★）。
    Toggle,
    /// 对每一条：已存在则删除（×）。
    Remove,
    /// 对每一条：不存在则添加到末尾（用于迁移旧书签：重复执行不会来回切换）。
    Add,
}

/// `bookmarks-edit` 的请求参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BookmarksEditReq {
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub op: BookmarkOp,
    /// 要操作的目录（该机器上的绝对路径；按规范化之后的形式比较与存储）。
    pub dirs: Vec<String>,
    /// 各栏当前的目录：响应的 `here` 给出每一个在修改后的列表中是第几条。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub at: Vec<String>,
}

/// 两条命令的响应：该机器当前的书签（保持顺序、不重复、已规范化）。也是磁盘上文件的格式（磁盘上不含 `here`）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Bookmarks {
    pub dirs: Vec<String>,
    /// 请求参数 `at` 中的每个路径（不做修改，直接作为键）⇒ 它规范化之后在 `dirs` 中的下标；不在书签中的不列，未查询 ⇒ 空。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<BTreeMap<String, u32>>")
    )]
    pub here: BTreeMap<String, u32>,
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/files/bookmarks_tests.rs"]
mod tests;
