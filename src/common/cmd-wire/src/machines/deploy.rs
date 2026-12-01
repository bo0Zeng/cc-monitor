//! 安装与卸载远程后端的两条命令（`deploy-install` · `deploy-uninstall`，由本机后端守护进程响应）的请求参数与响应。
//! 请求参数只有目标机器名：携带哪些槽由本机后端自行决定（安装位置旁的槽目录），整个过程都在后端完成；命令名与响应类型挂在请求参数类型上（见 [`crate::call`] 的登记表）。

use serde::{Deserialize, Serialize};

/// `deploy-install` 的请求参数：目标机器名（如何连接由本机后端按机器表决定；携带哪些槽按本机后端的槽目录决定）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct DeployInstallReq {
    /// 目标机器名（非空；用于查询机器表，状态视图数据也按它记录）。
    pub machine: String,
}

/// `deploy-uninstall` 的请求参数：同 [`DeployInstallReq`]（卸载时同样上传一份暂存程序，由它删除已安装的程序）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct DeployUninstallReq {
    pub machine: String,
}

/// `deploy-install` 的响应：描述本次操作结果的一句话（由后端写完整：已是当前版本 · 安装了哪个版本 · 目标机器上的版本不低于当前版本 ⇒ 附带处理办法），前端直接显示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub said: String,
}

/// `deploy-uninstall` 的响应：描述结果的一句话（由 `deploy` crate 生成：已删除 · 原本就不存在）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct Uninstalled {
    pub said: String,
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/machines/deploy_tests.rs"]
mod tests;
