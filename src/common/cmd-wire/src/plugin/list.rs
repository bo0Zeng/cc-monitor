//! 插件列表：该机器的 ccm 有哪些独立进程插件（每行一个：名称 ＋ 程序的绝对路径），以及修改它的两条命令的请求参数。
//! 列表只记录是否存在，是否启用以 `features.json` 为准。校验（路径是否为绝对路径 · 是否重名）在后端，不在格式定义中。
//! 线上格式：多出的键拒绝、缺少字段拒绝。

use serde::{Deserialize, Serialize};

/// 完整列表；顺序为添加的先后（重名时先添加的优先，依赖此顺序）。`plugins-add` · `plugins-remove` 都返回修改后的列表。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct PluginList {
    pub plugins: Vec<PluginRow>,
}

/// 列表中的一行：名称取自该程序提供的插件清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct PluginRow {
    pub name: String,
    /// 程序的绝对路径。
    pub path: String,
}

/// `plugins-add` 的请求参数：程序的绝对路径（启动它一次以获取插件清单，名称按清单记录）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct PluginsAddReq {
    pub path: String,
}

/// `plugins-remove` 的请求参数：列表中该行的名称。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct PluginsRemoveReq {
    pub name: String,
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/plugin/list_tests.rs"]
mod tests;
