//! 占用查询中 monitor 提供的、仅其所在机器才有的事实：桌面端的 `footprint_client_facts` 按此类型提供，界面不做修改地放入
//! `data-report` · `chores-merge` 的 `client` 字段，本机后端按同一类型接收（多出字段 ⇒ `bad_args`）。判定与 stat 都在后端完成。

use serde::{Deserialize, Serialize};

/// monitor 提供的、仅其所在机器才有的事实：用户主目录（绝对路径）· `PATH`（无法获取 ⇒ `null`）· 网页引擎的数据目录（monitor 按其运行时推断，无法推断 ⇒ `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct FootprintClient {
    pub home: String,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub path: Option<String>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub webview: Option<String>,
}
