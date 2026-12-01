//! 资产目录相关命令的入参与响应：
//! - `assets-sync`（由本机常驻后端响应）：桌面壳连接一台机器时据此传入该机器的名字，界面经通道发送同一条命令；
//! - `assets-catalog` · `assets-catalog-merge`：一台机器的完整目录 ＋「本机缺少哪些条目」（判定与磁盘上的存储在后端 `assets/asset_catalog.rs`）。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// `assets-sync` 的入参：缺省 ⇒ 对机器表中本机连接的每台机器各同步一次；给出 `origin` ⇒ 先同步该机器（须在机器表中）。
/// 如何连接该机器只看本机后端的机器表：入参不携带拨号信息（带 `dial` ⇒ `bad_args`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
#[serde(deny_unknown_fields)]
pub struct AssetsSyncReq {
    /// 该机器的名字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub origin: Option<crate::Machine>,
}

/// 对一台机器同步一次的结果（`synced[]` 中的一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct AssetsSyncRow {
    /// 该机器的名字。
    pub origin: crate::Machine,
    /// 该机器目录的 `self`（未拉取成功 ⇒ `null`）。
    pub peer: Option<String>,
    /// 本机目录是否因本次同步而改变。
    pub changed: bool,
    /// 推送了几份机器快照。
    pub pushed: usize,
    /// 本次同步中未完成的部分（`null` ＝ 全部完成）。
    pub error: Option<String>,
    /// 推送写出之后连接断开（无法确定对方是否已合并，`error` 为「结果未知」的说明）；拉取失败 · 合并失败 ⇒ false。
    pub unsure: bool,
}

/// 本机连接的机器中的一行：`machine` = 对方的资产目录 ID，从未拉取过 ⇒ `null`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct ReachRow {
    /// 该机器的名字。
    pub origin: crate::Machine,
    /// 对方的资产目录 ID。
    pub machine: Option<String>,
}

/// `assets-sync` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct AssetsSynced {
    /// 本机目录的 ID（开始时现扫一次得到）—— 界面据此把目录中本机的那一项对应回 `<local>`。
    #[serde(rename = "self")]
    #[cfg_attr(any(test, feature = "ts"), ts(rename = "self"))]
    pub self_id: String,
    pub synced: Vec<AssetsSyncRow>,
    /// 本机连接的各机器 `[{origin, machine}]`：`machine` 是该机器目录的 ID（从未拉取成功 ⇒ `null`）。
    pub reach: Vec<ReachRow>,
}

/// 条目类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
#[serde(rename_all = "lowercase")]
pub enum ExtKind {
    Skill,
    Mcp,
    /// 插件（当前版本只读：安装 · 卸载不经 cc-monitor）。
    Plugin,
}

impl ExtKind {
    /// 线上写法（与 serde 字段同名）：用于条目键 · 备份槽名 · 摘要前缀。
    pub fn as_str(self) -> &'static str {
        match self {
            ExtKind::Skill => "skill",
            ExtKind::Mcp => "mcp",
            ExtKind::Plugin => "plugin",
        }
    }
}

/// 按线上写法排序（目录与表格的行序随之）。
impl Ord for ExtKind {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl PartialOrd for ExtKind {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// 缺省 · `null` ⇒ 空（另一台机器的完整响应：旧版没有该字段）。
fn null_is_empty<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// 目录中的一个条目（磁盘上的存储格式与线上格式相同）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "CatalogAsset",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/")
    )
)]
pub struct Asset {
    /// 所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型（兼容旧版对端的目录）。不同 agent 类型的同名条目各自独立，不冲突。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    pub kind: ExtKind,
    pub name: String,
    /// 该机器上的项目目录（项目级）；`None` = 用户级。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub project: Option<String>,
    /// 条目在该机器上的位置（skill：所在目录；MCP：所在配置文件）。仅用于显示和「在文件窗口中打开」，不参与判定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dir: Option<String>,
    pub digest: String,
    /// 供显示的摘要（skill：description / 文件数 / 字节数；MCP：去掉密钥值后的定义；插件：市场 · 版本 · 说明 · 组成 · 启用状态的来源）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub summary: Value,
    /// 已安装但已禁用（仅插件有此状态；缺省 ＝ 已启用）。
    #[serde(default, skip_serializing_if = "is_false")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub off: bool,
}

/// 一条备注。`rev` 为写入时本机目录中同一条目各机器备注的最大 `rev` ＋ 1（不比较系统时钟）；`text` 为空 = 已清除。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "CatalogNote",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/")
    )
)]
pub struct Note {
    pub text: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub rev: u64,
}

/// 其他机器上的同一条目（[`CatalogRow::from`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct CatalogFrom {
    /// 该机器目录的 ID。
    pub machine: String,
    /// 该机器上的项目目录；用户级 ⇒ `null`。
    pub project: Option<String>,
    pub digest: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub summary: Value,
}

/// 「其他机器有的条目，本机的状态」中的一行：`state` 取值为闭集 `missing` · `differs` · `same`（判定在后端 `asset_catalog::rows`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct CatalogRow {
    /// 所属的 agent 类型（同 [`Asset::agent`]）：一行由（agent 类型, 条目类型, 名字）确定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    pub kind: ExtKind,
    pub name: String,
    pub state: String,
    pub from: Vec<CatalogFrom>,
}

/// 目录线上格式中的一台机器（两条命令共用；`assets-catalog-merge` 接收的 `catalog.machines` 也是此格式）。
/// 接收的是另一台机器后端的响应：多出的键照常接受（对端版本可能更新）；`projectDirs` · `notes` · `sharedMcp` 缺省或为 `null` ⇒ 空。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMachine {
    pub id: String,
    pub label: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub gen: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seen_at: u64,
    pub assets: Vec<Asset>,
    #[serde(default, deserialize_with = "null_is_empty")]
    pub project_dirs: Vec<String>,
    #[serde(default, deserialize_with = "null_is_empty")]
    pub notes: BTreeMap<String, Note>,
    #[serde(default, deserialize_with = "null_is_empty")]
    pub shared_mcp: bool,
    /// 该机器自己的整套 ccm skill（按该机器启用的插件实时生成）：扩展页中 ccm 那一行的该列据此比较。
    /// 旧版后端不携带 ⇒ 缺省（读取方改用本机的那一套比较，该分支在 6.0.0 删除）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ccm: Option<OwnSet>,
}

/// 一台机器自己的整套 ccm skill：各份 skill 的名字（按套内顺序）· 整套的合并摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct OwnSet {
    pub names: Vec<String>,
    pub digest: String,
}

/// `assets-catalog` / `assets-catalog-merge` 的响应：完整目录 ＋「本机缺少哪些条目」。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct CatalogReply {
    /// 本机的 ID。
    #[serde(rename = "self")]
    #[cfg_attr(any(test, feature = "ts"), ts(rename = "self"))]
    pub self_id: String,
    pub machines: Vec<CatalogMachine>,
    pub rows: Vec<CatalogRow>,
    /// 本次扫描中无法读取的文件（每份一句说明）。
    pub problems: Vec<String>,
    /// 本次目录是否改变（改变时才写盘）。
    pub changed: bool,
    /// 目录文件在本机上的路径。
    pub path: Option<String>,
}

/// 另一台机器的完整目录（`assets-catalog-merge` 的 `catalog`）：只读取 `machines`，其他键照常接受。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
pub struct CatalogIn {
    pub machines: Vec<CatalogMachine>,
}

/// `assets-catalog` 的入参：不接受参数（缺省 · `null` · `{}` 均可，多出任何键 ⇒ `bad_args`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
#[serde(deny_unknown_fields)]
pub struct AssetsCatalogReq {}

/// `assets-catalog-merge` 的入参：另一台机器后端的完整目录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/assets/"))
)]
#[serde(deny_unknown_fields)]
pub struct AssetsCatalogMergeReq {
    pub catalog: CatalogIn,
}
