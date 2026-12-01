//! 插件清单（`Manifest`）：插件提供的描述数据。独立进程插件在 hello 之后返回它；
//! 进程内插件由注册表中该行的数据部分转换而来，不另行提供。
//! 线上格式：多出的键拒绝、缺少必填字段拒绝，不补默认值；`remote` 可以是 `null`，但键必须存在。
//! 文本字段（名称 · 简介 · 机器种类的 label）属于插件，原样显示，不进入 ccm 的文案表。

use serde::{Deserialize, Serialize};

use crate::machines::features::Tier;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// 插件名（注册名；命令 · 主题 · 视图数据都归属于它）。
    pub name: String,
    /// 简介：适用场景。
    pub summary: String,
    /// 使用的插件接口版本。
    pub interface: u32,
    pub tier: Tier,
    /// 依赖哪些插件的公开接口（插件名）。
    pub needs: Vec<String>,
    pub life: Life,
    pub commands: Vec<CommandDecl>,
    /// 推送的主题（`changed.topic`）。
    pub topics: Vec<String>,
    /// 输出的视图数据种类。
    pub products: Vec<String>,
    /// 注册的机器种类。
    pub machine_kinds: Vec<MachineKind>,
    /// 需要部署到远程机器的程序；没有 ⇒ `null`。
    #[serde(deserialize_with = "Option::deserialize")]
    pub remote: Option<RemoteProgram>,
    /// 需要监视的路径（变化时代为推送 `changed`）。
    pub watch: Vec<String>,
    /// 常驻后端启动时是否向它发送 `start` 帧。
    pub start: bool,
    /// 程序自身的版本。
    pub version: String,
}

/// 插件程序的生命周期：当前版本只支持每次请求启动一次、响应后退出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    OnDemand,
}

/// 插件注册的一条命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDecl {
    pub name: String,
    pub summary: String,
    /// 参数格式（JSON）；`null` ＝ 不接受参数。
    pub input: serde_json::Value,
    /// 是否有写操作。
    pub mutates: bool,
}

/// 插件注册的一种机器（如编译机）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineKind {
    pub kind: String,
    pub label: String,
}

/// 插件需要部署到远程机器的程序。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteProgram {
    /// 本机上的文件（绝对路径）。
    pub file: String,
    /// 标识（标识相同 ⇒ 视为同一文件，不重复部署）。
    pub identity: String,
    /// 目标路径（相对于目标机器用户主目录的路径）。
    pub dest: String,
    /// 「停止」的远程命令行（参数数组）。
    pub stop: Vec<String>,
    /// 「清理」的远程命令行（参数数组）。
    pub wipe: Vec<String>,
    /// 部署完成后调用的命令名。
    pub after_place: String,
    /// 清理完成后调用的命令名。
    pub after_wipe: String,
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/plugin/manifest_tests.rs"]
mod tests;
