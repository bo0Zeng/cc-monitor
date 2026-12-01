//! 账号库相关帧命令（`accounts-init` · `accounts-add` · `accounts-remove` · `accounts-set-default` · `accounts-repair` ·
//! `accounts-rollback` · `accounts-verify` · `accounts-login-cmd` · `accounts-mcp-*` · `accounts-list`）的**线上格式** —— 两侧共用同一份：
//! 后端按这里的入参严格校验（多出任何键 ⇒ 拒绝）、按这里的结果响应；界面使用从这里导出的类型（`src/frontend/ui/generated/`）。

pub mod quota;
pub mod rotation;

use serde::{Deserialize, Serialize};

/// 账号的鉴权方式。字面量与清单中 `authKind` 字段同一套（`acct_core::AUTH_KIND_SUBSCRIPTION` · `acct_core::AUTH_KIND_API_KEY`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
#[serde(rename_all = "kebab-case")]
pub enum AccountKind {
    Subscription,
    ApiKey,
}

/// `accounts-init`：创建账号库，把本机当前登录的身份收录为名为 `name` 的默认账号。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountInitArgs {
    pub name: String,
    /// true ⇒ 只预演不执行（返回将要执行的各步骤）。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
}

/// `accounts-add`：新建一个账号。订阅账号可以从已有的凭据文件导入；API 账号带端点与 key（key 只写入该机器的 apikey 表，不回显）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountAddArgs {
    pub name: String,
    pub kind: AccountKind,
    /// 订阅账号：导入哪一份凭据文件（位于家目录下；也接受 `~/` 开头）。缺省 ⇒ 创建后另行登录（`login-start`）。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cred_file: Option<String>,
    /// API 账号：上游地址（缺省 / 空 = 该 agent 的默认上游）。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub base_url: Option<String>,
    /// API 账号：key 明文。只在请求方向出现一次。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub key: Option<String>,
    /// true ⇒ 创建后设为默认账号（`ccm` 不带 `--account` 时使用）。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub is_default: Option<bool>,
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
    /// 该账号所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型，注册表中没有 ⇒ `refused`。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    /// API 账号：鉴权方式（[`AuthStyle`]）。缺省 ⇒ 不写该字段（`bearer`）；`none` ⇒ 不接受 key，不发送任何鉴权头。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub auth_style: Option<AuthStyle>,
    /// API 账号：模型名映射（按该 agent 类型支持的档位，`modelSlots`）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub models: Option<KeyModels>,
}

/// key 表账号的鉴权方式（闭集；线上取值同 key 表的 `auth_style` 字段）：`Authorization: Bearer` · `x-api-key` 头 · 不发送任何鉴权头。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub enum AuthStyle {
    Bearer,
    XApiKey,
    None,
}

/// key 表账号的模型名映射：主模型 · 小快模型 · 子 agent 模型（各自可缺省；写入时空串 ＝ 移除该档）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct KeyModels {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub main: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub small: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub subagent: Option<String>,
}

/// `accounts-remove`：删除一个账号（只删除它自己的目录，不动共享库；修改前先备份）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountRemoveArgs {
    pub name: String,
    /// 删除默认账号时必须为 true。
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub force: Option<bool>,
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
}

/// `accounts-set-default` · `accounts-login-cmd`：只带一个账号名。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountNameArgs {
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
}

/// `accounts-repair`：补齐共享链接 · 修复权限 · 刷新邮箱 · 补齐账号别名（幂等）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountRepairArgs {
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
}

/// `accounts-rollback`：按一份备份还原修改（条件写入）。`backup` 必填：本机在修改操作的响应中给出的备份名；
/// 该备份已还原过 ⇒ 不再修改，原样返回其步骤，并在 `notes` 中标明本次是重放。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountRollbackArgs {
    pub backup: String,
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dry_run: Option<bool>,
}

/// 刚创建的账号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountRef {
    pub name: String,
    pub config_dir: String,
}

/// 创建 / 删除账号时别名一侧的变化：不动用户的配置文件；账号的三条别名是内置的、按账号表实时计算，此时只重新生成别名文件与链接。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AliasChange {
    /// 用户的配置文件（`~/.cc-monitor/profiles.toml`，本次不写入）。
    pub path: String,
    /// 本次是否改动了别名文件或链接（内容未变 ⇒ 不写入任何字节）。
    pub changed: bool,
    /// 创建账号：新增的内置别名（如 `workcc` `workcct` `workcch`）。
    pub added: Vec<String>,
    /// 删除账号：随账号一并移除的内置别名。
    pub removed: Vec<String>,
    /// 创建账号：用户文件中已有同名配置段、覆盖了内置别名的那几个（以用户配置为准）。
    pub skipped: Vec<String>,
    /// 未能重新生成时的说明（例如配置文件整份损坏）；`None` = 一切正常。
    pub note: Option<String>,
}

/// 修改账号库的各条命令的结果（`dryRun` 为 true 时 `applied` 恒为 false，`steps` 是将要执行的步骤）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountChange {
    pub applied: bool,
    /// 已执行（或将要执行）的每一步，每步一行。
    pub steps: Vec<String>,
    /// 提示（不阻止本次操作）。
    pub notes: Vec<String>,
    /// 本次留下的备份（回滚时使用的名字）；无修改 ⇒ `None`。
    pub backup: Option<String>,
    /// `accounts-add`：新建的账号。
    pub account: Option<AccountRef>,
    /// `accounts-init` / `accounts-add`：该账号会自动获得的别名（预演时也给出）。
    pub alias_names: Vec<String>,
    /// `accounts-add` 的 API 账号：key 写入 apikey 表后的掩码。
    pub key_masked: Option<String>,
    /// 账号已创建、key 却未写入时的说明（界面据此让用户在该行重新填写）。
    pub key_problem: Option<String>,
    /// 创建 / 删除账号时改动的别名文件，每份一条；其他命令 ⇒ 空。
    pub aliases: Vec<AliasChange>,
}

/// 检查项的级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub enum CheckLevel {
    Ok,
    Warn,
    Fail,
    Skip,
}

/// 一条检查项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct VerifyCheck {
    pub level: CheckLevel,
    /// 所涉及的账号；全局检查项 ⇒ `None`。
    pub account: Option<String>,
    pub text: String,
}

/// `accounts-verify` 的结果（只读，不改磁盘）：逐项检查链接 · 权限 · 邮箱，只列出未通过的检查项（`warn` · `fail` · `skip`），`ok` 的只计入 `total`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct VerifyReport {
    /// 没有任何 `fail`。
    pub pass: bool,
    pub fails: u32,
    /// 未通过的检查项（不含 `ok`）。
    pub checks: Vec<VerifyCheck>,
    /// 本次共检查了几项（含 `ok`）。
    pub total: u32,
    /// 有不一致 ⇒ 后端写好的说明（第一条不一致的说明，再接「另 ×N」）：账号页的检查栏原样显示，不计数、不筛选、不拼接。全部一致 ⇒ 不出现在线上。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub headline: Option<String>,
}

/// `accounts-login-cmd` 的结果：在终端中启动 claude 登录该账号的命令行（已转义）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountLoginCmd {
    pub cmd: String,
}

/// `accounts-mcp-remove`：从本机各账号共用的用户级 MCP 中删除 `agent` 类型的一条（该 agent 类型的所有账号一并移除）。
/// `agent` 缺省 ⇒ 默认 agent 类型（同 `mcp-read`）；不属于同步 MCP 的 agent 类型 ⇒ `bad_args`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpNameArgs {
    pub name: String,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
}

/// `accounts-mcp-pick`：`agent` 类型下两边都修改过的一条，选用哪个版本。`from` = 某个账号中的版本；缺省 / `null` = 共享的版本。
/// `agent` 同 [`AccountMcpNameArgs::agent`]。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpPickArgs {
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub from: Option<String>,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
}

/// `accounts-mcp-sync`：停止 / 启用各账号之间的用户级 MCP 同步（停止后不删除已同步的条目）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpSyncArgs {
    pub on: bool,
}

/// 冲突中的一个版本（只带账号名，不带定义 —— 定义中可能含密钥）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpChoice {
    /// 选择此版本时传回的 `from`（`None` = 共享的版本）。
    pub from: Option<String>,
    /// 当前持有此版本的账号。
    pub holders: Vec<String>,
    /// 此版本表示「没有这一条」（已在 cc-monitor 中删除）。
    pub gone: bool,
}

/// 两边都修改过、等待用户选择的一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpConflict {
    pub name: String,
    /// 所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型（同 `mcp-read`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    /// 该栏包含多种 agent 类型时，该 agent 类型的显示名（后端按注册表给出；只有一种 ⇒ 缺省，界面不显示 agent 类型）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent_said: Option<String>,
    pub choices: Vec<AccountMcpChoice>,
}

/// 共享集合中的一个服务器：名字 ＋ 所属 agent 类型（缺省 ⇒ 默认 agent 类型，同 `mcp-read`；不同 agent 类型的同名服务器各自独立，不冲突）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpServer {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    /// 该栏包含多种 agent 类型时，该 agent 类型的显示名（后端按注册表给出；只有一种 ⇒ 缺省，界面不显示 agent 类型）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent_said: Option<String>,
}

/// `accounts-mcp-read` · `accounts-mcp-remove` · `accounts-mcp-pick` · `accounts-mcp-sync` 的结果：本机各账号共用的用户级 MCP 的当前状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct AccountMcpView {
    /// 本机是否有账号库（没有 ⇒ 不同步，以下字段均为空）。
    pub enabled: bool,
    /// 各账号之间是否在同步（用户已停止 ⇒ `false`：各账号各自管理，`conflicts` 恒为空）。
    pub sync: bool,
    /// 共享集合中的服务器：按 agent 类型顺序，同一 agent 类型内按名字排序。
    pub servers: Vec<AccountMcpServer>,
    pub conflicts: Vec<AccountMcpConflict>,
    /// 本次改写了哪些账号（只读命令恒为空）。
    pub changed: Vec<String>,
    /// 提示（某个账号无法读取 · 本次未写入）。
    pub notes: Vec<String>,
}

// ── accounts-list 的响应──────────────────────────────────────────────────────────────────

/// `accounts-list` 的响应：清单 ＋ 合并进来的本机 apikey 表字段。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct AccountsList {
    pub meta: ListMeta,
    /// 每个账号一行，按清单顺序。
    pub accounts: Vec<AccountRow>,
    /// 「可用但有缺失」的说明（多项同时存在 ⇒ 连成一句）：已启用却没有账号 0（写清单的一方版本过旧，不支持账号 0）·
    /// 本机的 API key 凭据文件权限不是仅本人可读（哪里过宽 ＋ 如何修复；无法检查 ⇒ 原因）；都没有 ⇒ `null`。
    pub notice: Option<String>,
}

/// `AccountsList::meta`。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct ListMeta {
    /// 本机已创建账号库（清单可读取）。
    pub enabled: bool,
    pub manifest_path: String,
    pub updated_at: Option<String>,
    /// 清单中能识别的账号数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub count: usize,
    /// 本机账号库状态不明时的说明：清单存在却无法读取 · 不是 JSON · 版本不支持 · 无法确定家目录，各有一句；
    /// 没有清单（未启用多账号，属正常状态）⇒ `null`。两端有就原样显示，需手动处理的清单也按它说明。
    pub error: Option<String>,
    /// 本机不支持多账号的原因（支持 ⇒ `null`）。
    pub unsupported: Option<String>,
    /// 删除默认账号之后新会话的默认账号（与删除账号命令给出的结果相同）。
    pub next_default: Option<String>,
    /// 本机的默认账号（第一个被标记的账号，没有标记 ⇒ 第一个账号；`acct_core::effective_default`）。
    pub effective_default: Option<String>,
    /// 新账号支持哪几档模型名映射（创建时未指定 agent 类型 ⇒ 默认 agent 类型，档位同 [`AccountRow`] 的 `modelSlots`）：创建账号表单据此绘制；没有 ⇒ 空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub new_slots: Vec<String>,
    /// 账号区块的形态：已创建账号库且至少有一个账号 ⇒ `ready`；其他情况（未创建 · 没有账号 · 本机不支持多账号）⇒ `notEnabled`。
    /// 两端据此显示账号区块（需更新 · 未查询到这两种是本次查询未成功，不在该字段中）。
    pub face: AccountsFace,
    /// 是否启用账号颜色：可选账号（`selectable`）至少两个 ⇒ true（只有一个账号时颜色起不到区分作用）。两端据此显示，不自行计数。
    pub colors_active: bool,
    /// 机器列表中该行右侧的说明（不支持多账号 · 未启用 · `账号 N · 默认 X`），由后端写好，两端原样显示。
    pub summary: String,
}

/// `ListMeta::face`：账号区块的形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum AccountsFace {
    Ready,
    NotEnabled,
}

/// 扫描清单得到的一个账号（`AccountRow` 中除合并表字段以外的部分）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct ScannedAccount {
    pub name: String,
    /// 账号的显示名（账号 0 ⇒ 「~/.claude」，其余为原名）。
    pub label: String,
    pub email: String,
    /// `null` ＝ 账号 0（下游据此不注入配置目录字段）。
    pub config_dir: Option<String>,
    pub is_default: bool,
    /// `isolated` · `in-place`。
    pub mode: String,
    pub exists: bool,
    /// 凭据文件是否存在（不代表凭据有效；可用性看 `authReady`）。
    pub logged_in: bool,
    /// `subscription` · `api-key`。
    pub auth_kind: String,
    pub auth_ready: bool,
    /// 可用于启动会话 / 设为默认（`acct_core::account_selectable`）。
    pub selectable: bool,
    /// 账号颜色（`--acct-c0..c7` 中的第几个，属于账号库中的事实），界面只负责绘制；库中未给出 ⇒ 缺省（绘制为中性色）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub color: Option<u8>,
    /// 该账号所属的 agent 类型（线上的 kind；清单中未写的按默认 agent 类型给出）；无法识别 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    /// 账号表中写了、注册表中无法识别的 agent 类型（原样）：此时 `agent` 缺省。能识别 · 未写 ⇒ 缺省（未写的按默认 agent 类型填入 `agent`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub unknown_agent: Option<String>,
}

/// `accounts-list` 中每个账号一行。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub scanned: ScannedAccount,
    /// `configDir` 的显示形式（本机按自己的家目录写好的 `~/…`，界面原样显示）；账号 0 ⇒ `null`。
    pub config_dir_shown: Option<String>,
    /// API 账号在本机 apikey 表中对应行的掩码（只保留末四位）；订阅账号 / 表中没有 / 未配置 key ⇒ `null`。key 本身从不离开后端。
    pub key_masked: Option<String>,
    /// 同上，该行端点的主机（含端口），由后端写好、只此一处（账号行第二行中的主机也取自这里）；未配置端点 ⇒ `null`。
    pub endpoint_host: Option<crate::cells::Words>,
    /// key 表中该行的鉴权方式（[`AuthStyle`]，同 `accounts-add` 的对应字段）；表中没有该账号的行 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub auth_style: Option<AuthStyle>,
    /// key 表中该行的模型名映射；没有该行 · 一档都没写 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub models: Option<KeyModels>,
    /// 该账号的 agent 类型支持哪几档模型名映射（`main` · `small` · `subagent` 的子集，取自适配层的对应字段）：创建 · 编辑账号的对应字段据此绘制；没有 ⇒ 空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub model_slots: Vec<String>,
    /// 账号菜单中每一项右侧的徽章。
    pub badge: Badge,
    /// 账号标识上的一两个字（绘制在账号颜色块中，唯一写法在后端）。
    pub plate: crate::cells::Words,
    /// 账号行第二行的说明：类型字（同额度卡首行的对应项）· 该账号的信息项（邮箱 · 需登录 · 端点的主机），由后端写好，两端原样显示。
    pub kind_line: crate::cells::Words,
    /// 该账号的紧凑额度项（恢复菜单 · 新会话对话框 · 手机机器页中每个账号后面的一项；取自同一份 `quota-read` 结果，由后端 `with_quota` 写入，两端原样显示）：
    /// 订阅账号 ⇒ 第一个语义位对应的项，`text` 是该项的全部文字（位名 · 值 · 重置时间），`tone` 是该项的语气（数据过旧也显示为 warn）；
    /// 按量计费账号 ⇒ 一项（`按量` · 被拒说明，`slot` 为空串）；额度账无法读取 ⇒ 一项 `5h 读不到`；从未出过数据的订阅账号 · 额度账中没有 ⇒ 空。最多一项。
    pub slots: Vec<crate::accounts::quota::SlotShow>,
    /// 该账号在额度账中的各行（设置页原样显示：收到几个窗口就列几行）：同一份 `quota-read` 结果中该账号的 `rows`，由后端 `with_quota` 原样复制，
    /// 只去掉标题中账号行已有的几项（名字 · 类型 · 登录状态），保留被拒截止时间 · 无采样（没有则不成行）；
    /// 额度账无法读取 ⇒ 一行 `5h 读不到`；额度账中没有该账号 ⇒ 空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<crate::accounts::quota::Rows>")
    )]
    pub quota: crate::accounts::quota::Rows,
    /// 不可选（`selectable: false`）的原因：需登录 · 未配置 key · 未隔离 · 账号目录不存在；可选 ⇒ `null`。
    /// 账号 0 不经过账号选择（启动它走「不指定账号」的路径）⇒ 恒为 `null`。
    pub unselectable: Option<crate::cells::Words>,
    /// 该账号所属 agent 类型的 MCP 登录不在账号之间同步（`mcp_logins_exec::logins_shared` 判定为 `None`）⇒ 给出说明，两端在第一行原样显示；同步 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mcp_logins: Option<crate::cells::Words>,
    /// 是否提供［登录…］：需登录、且该 agent 类型支持在 app 内登录 ⇒ `true`（需登录却无法登录的，原因见 `unselectable`）。
    pub login: bool,
    /// 是否提供［退出登录］：该 agent 类型声明了退出登录命令、且该账号是已登录的订阅账号 ⇒ `true`（`login-out`）；缺省 ＝ 不提供。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub sign_out: bool,
    /// 是否提供［登录状态］：该 agent 类型声明了登录状态命令、且该账号是订阅账号 ⇒ `true`（`login-status`）；缺省 ＝ 不提供。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub status: bool,
    /// 是否列入新建会话的账号选择列表：已隔离且有配置目录 ⇒ `true`（需登录的照样列出、显示为灰色，能否选择看 `selectable`）；
    /// 账号 0（不经过账号选择）· 原地模式 ⇒ `false`。两个出口据此列出，不自行判定。
    pub new_session: bool,
    /// 本机配置文件中映射到该账号的命令名（按配置文件中的顺序；由帧面宿主读取配置文件填入，账号库不读取配置文件）；没有 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub commands: Vec<String>,
    /// 删除该账号的确认对话框中的正文与「删除 · 保留」两行（由 `library::remove_ask` 写好，两端原样显示）；旧版后端 ⇒ 缺省。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<RemoveAsk>"))]
    pub remove_ask: RemoveAsk,
}

/// 删除账号确认对话框的内容（[`AccountRow::remove_ask`]）：标题与按钮名带机器名，由出口负责；这里是该机器写好的正文与两行。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RemoveAsk {
    /// 删除的是默认账号且有接替者 ⇒ 「之后新会话默认 X」；其他情况 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub body: Option<String>,
    /// 「删除」行 · 「保留」行。
    pub rows: Vec<crate::machine::InterruptRow>,
}

/// 一个账号的徽章（账号菜单中每一项右侧）：写好的文字 · 是否标记警示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct Badge {
    pub text: crate::cells::Words,
    pub warn: bool,
}

// ── session-account 的响应────────────────────────────────────────────────────────────────

/// 该账号是当前运行中的 · 上次使用的 · 未知。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum SessionAccountWhen {
    Now,
    Last,
    Unknown,
}

/// 标签页上的账号徽章（仅当该会话的账号与所在机器的默认账号不同、且所在机器的账号可查询时显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct SessionAccountBadge {
    /// 显示为「上次的」（幽灵头像）：不是当前运行中的账号。
    pub ghost: bool,
    /// 悬停提示。
    pub title: String,
}

/// 一条会话的账号信息（`session-account` 响应中每条会话一份）：由会话所在机器判定并写好（后端 `faces/accounts/session_account_face.rs` 拼装）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct SessionAccountReply {
    /// 账号名（头像据此取色；`_` ＝ 未指定账号）；未知 ⇒ `null`。
    pub account: Option<String>,
    /// 按钮上的名字（账号名表中的叫法；未知 ⇒ 「未实时显示」）。
    pub name: String,
    /// 在生成的类型中内联展开（不单独生成文件）。
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub when: SessionAccountWhen,
    /// 轮换切换过账号 ⇒ 启动该会话时的账号（按钮前的 ⇄ · 悬停卡最后一行）；未切换过 ⇒ `null`。
    pub from: Option<String>,
    /// 标签页悬停卡中的「账号 X」一行；账号未知 ⇒ `null`。
    pub account_line: Option<String>,
    /// 标签页悬停卡中的「从 X 切换过来」一行；未切换过 ⇒ `null`。
    pub from_line: Option<String>,
    /// 用量各项（额度账中当前使用账号的那一条）；未经中继 · 额度账中没有 ⇒ `null`（只显示名字）。
    pub usage: Option<crate::accounts::quota::Usage>,
    /// 该条目最后一次读到距今超过 30 分钟。
    pub stale: bool,
    /// 悬停卡的行：每项一段文字与语气（额度账部分按它写好的项显示，出口按语气着色）。
    pub hover: crate::accounts::quota::Rows,
    /// 采样时间的说明（「采样于 12:03」，账号名的悬停提示，不单独成行）：出口在后面接上查询的是哪台机器（机器的显示名由出口负责）；没有 ⇒ `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub sampled: Option<String>,
    /// 该账号与所在机器的默认账号都已确定，且两者不同。
    pub differs: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(inline))]
    pub badge: Option<SessionAccountBadge>,
    /// 上游是自定义的（用户自己的网关）⇒ 写好的说明（额度不可见 · 不适用账号切换）：此时不显示用量、不显示徽章，面板据此显示一条提示。不是 ⇒ 不出现在线上。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub own_upstream: Option<String>,
}

/// `session-account` 响应中的一份：哪条会话 ＋ 该会话的账号信息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct SessionAccountOf {
    pub sid: String,
    pub product: SessionAccountReply,
}

/// `session-account` 的响应：每次查询一台机器，查询了几条会话就返回几份，按查询顺序（该机器只扫描一遍活动会话表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct SessionAccounts {
    pub accounts: Vec<SessionAccountOf>,
}

/// `accounts-list` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
#[serde(deny_unknown_fields)]
pub struct AccountsListReq {
    /// 本次启动会话的 agent 类型（线上的 kind，同 `session-open-facts` 给出的对应字段；空串 ⇒ 默认 agent 类型，注册表中没有 ⇒ `bad_args`）。
    pub agent: crate::AgentKind,
}
