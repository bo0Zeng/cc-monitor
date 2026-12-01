//! 插件按机器开关的线上类型：hello 的 `features` 字段（[`FeatureState`]）· `features-set` 的请求参数与响应 · `features-matrix` 的视图数据。
//! 判定（能否关闭 · 被谁依赖）位于后端 `wire::spec`；这里只定义两端共用的类型。

use serde::{Deserialize, Serialize};

/// 插件是内核（始终启用）还是可选（按机器开关）。清单（后端 `Feature.tier`）与线上使用同一个类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Core,
    Optional,
}

/// 一个插件在该机器上的当前状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FeatureOn {
    /// 已启用。
    On,
    /// 该机器已关闭此插件。
    Off,
    /// 已启用，但托管模式在该机器上无法启动（代码与 `hello.unavailable` 同一套）。
    Gap { code: String },
}

/// hello 的 `features` 字段：上报的机器按自身编译进来的清单填写。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct FeatureState {
    /// 插件名（登记名）。
    pub name: String,
    pub tier: Tier,
    /// 它依赖哪些插件的公开接口。
    pub needs: Vec<String>,
    #[serde(flatten)]
    pub state: FeatureOn,
    /// `features.json` 中是否启用（修改后尚未重启时与 `state` 不同）；该文件无法解析 · 后端早于 5.3 ⇒ 不带此字段（该分支在 6.0 删除）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub next: Option<bool>,
    /// 插件页上显示的名字（该机器登记行上的、文案表中的名词）；登记行中没有 · 该机器不上报此字段 ⇒ 不带。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub title: Option<String>,
}

/// `features-set` 的请求参数：该机器要关闭哪些插件（全量替换，只记录已关闭的）。目标机器由请求信封的 `machine` 决定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct FeaturesSet {
    pub off: Vec<String>,
}

/// `features-set` 写入成功：描述结果的一句话（重启后生效）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct FeaturesSetReply {
    pub said: String,
}

/// 矩阵的一个单元格：一台机器上的一个插件，附带生成好的说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct FeatureCell {
    pub name: String,
    pub tier: Tier,
    #[serde(flatten)]
    pub state: FeatureOn,
    /// `features.json` 中是否启用（由该机器上报；未上报 ⇒ 与运行中的状态一致：不是 `off` 即视为启用）。
    pub next: bool,
    pub said: String,
    /// 显示名：该机器上报的 `title`，未上报 ⇒ 登记名。两端直接显示，不按名字查表。
    pub title: String,
}

/// 矩阵的一列：一台机器自己上报的各单元格；状态无法确定的机器附带说明、不含单元格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct FeatureColumn {
    /// 机器名（本机为「本机」一词）。
    pub machine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
    pub cells: Vec<FeatureCell>,
}

/// `features-matrix` 的响应：本机在前，其他机器按名字排序。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct FeaturesMatrixReply {
    pub columns: Vec<FeatureColumn>,
}
