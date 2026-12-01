//! `quota-read` 响应的线上格式（本机的额度账：每个账号的显示状态 · 写好的各行 · 开窗判定 · 位名表）—— 两侧共用同一份：
//! 后端按这里的类型响应（判定 · 拼接文字 · 按时钟写时间文字都在后端），手机按这里生成的 Kotlin 类解析，
//! 界面使用从这里导出的类型（`src/frontend/ui/generated/`）。

use crate::cells::{Tone, Words};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 语义位「5 小时」（显示状态的 `slot` · 窗口键 · 策略设置与唤醒中的 `w` 都以此为准）。
pub const SLOT_5H: &str = "5h";
/// 语义位「7 天」（分档的窗口键是 `7d:<档>`）。
pub const SLOT_7D: &str = "7d";

/// 限流器对一次请求的判定（各 agent 类型的取值都映射到这三档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "lowercase")]
pub enum QuotaStatus {
    Allowed,
    /// 仍可使用，但已越过某条预警线。
    Warning,
    Rejected,
}

/// 账号类型：线上取值 `sub` · `api`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaKind",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub enum Kind {
    Sub,
    Api,
}

/// 一个窗口的数据来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaSource",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub enum Source {
    /// 中继转发的响应头。
    Headers,
    /// 官方客户端上报的用量（`quota-probe`）。
    Usage,
}

/// 读取额度账文件的三种结果（`quota-read` 的 `state`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaReadState",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "lowercase")]
pub enum ReadState {
    /// 可解析。
    Present,
    /// 尚未收到任何响应。
    Absent,
    /// 文件无法读取 / 无法推断数据目录。
    Unreadable,
}

/// 显示状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum QuotaState {
    Ok,
    Near,
    Refused,
    OverageInUse,
    Unseen,
    ResetSinceSeen,
}

/// 该账号当前能否获得可用的登录：订阅账号看凭据文件 ＋ 账号身份（`ok` / `needsLogin` / `baseUntouched`）；按量计费账号看本机 key 表中是否有它（`ok` / `needsKey`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum LoginState {
    Ok,
    /// 订阅账号：需要重新登录。
    NeedsLogin,
    /// 按量计费账号：本机 key 表中没有它的 key（只对按量计费账号出现）。
    NeedsKey,
    /// 订阅账号：该 agent 类型声明账号 0 不由 cc-monitor 续期，而该账号 0 的令牌即将过期 / 已过期（不需要重新登录，等待该 agent 类型自行续期）。
    BaseUntouched,
}

/// 一个语义位（`5h` / `7d`）的显示项：取整的百分比 · 重置时间（无法确定 ⇒ 缺省）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct SlotShow {
    pub slot: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub pct: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub resets_at: Option<u64>,
    /// 用满：该窗口用量达到 100% 且尚未重置（显示 `✕`；被拒但未用满显示「{pct}% · 被拒」）。未用满 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub full: bool,
    /// 该项的文字（唯一写法 `slot_words`：超额兜底中 `超额` · 该窗口已过重置时间 `读取中` / `未读到` · 无数据 `—` · 用满 `✕` · 被拒未用满 `58% · 被拒` · 否则 `58%`）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: Words,
    /// 该项的语气：用满 · 被拒 ⇒ `fail`；超额兜底中 · 起限制作用的窗口即将用满 ⇒ `warn`；否则 `plain`。
    #[serde(default = "plain")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"plain\" | \"fail\" | \"warn\"")
    )]
    pub tone: Tone,
    /// 该项对应窗口「1% ≈ 多少用量」的文字（`1% ≈ 2.1M`，同 [`WindowShow::per_pct_text`]）；无法测算 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub per_pct_text: Option<Words>,
}

fn plain() -> Tone {
    Tone::Plain
}

/// 一个账号的显示状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct QuotaShow {
    pub kind: Kind,
    pub state: QuotaState,
    /// 有窗口的数据过旧：该窗口最后一次读数距今超过其窗口长度的十分之一（只在后端 `facts::stale_after` 判定；与 `state` 叠加显示）。
    pub stale: bool,
    /// `5h` · `7d` 各一项（有数据才出现）。
    pub slots: Vec<SlotShow>,
    pub login: LoginState,
    /// 每个窗口按原名一项（`slots` 的两项保持不变：同一语义位的多个窗口合并为一项；这里每个窗口一项）；没有 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<WindowShow>>")
    )]
    pub windows: Vec<WindowShow>,
    /// 该账号的用量项（状态栏按钮 · 切换账号下拉框 · 「下一个」项共用同一份）：由 `usage_of` 写入。
    pub usage: Usage,
}

/// ★ 一个账号的用量项：窗口 · 值 · 重置时间 · 拼成的一句 · 语气（唯一来源；出口原样显示，不按显示状态选择颜色）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct Usage {
    /// 显示的是哪个语义位（起限制作用的那个；响应未指明 ⇒ `5h`）；按量计费账号 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub slot: Option<String>,
    /// 该语义位的文字（`5h`）；按量计费账号 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub window: Option<Words>,
    /// 用量项（`63%` · `✕` · `超额` · `—` · `被拒` · `按量`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub value: Words,
    /// 被拒时的重置时间（`↻19:00`，后端生成显示状态时按时钟写入）；没有 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub reset: Option<Words>,
    /// 拼成的一句（`5h 63%` · `5h ✕ ↻19:00` · `按量`）：用于下拉项右侧 · 切换按钮。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: Words,
    /// 语气：用满 · 被拒 ⇒ `fail`；超额兜底中 · 即将用满 ⇒ `warn`；否则 `plain`。
    #[serde(default = "plain")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"plain\" | \"fail\" | \"warn\"")
    )]
    pub tone: Tone,
}

impl Default for Usage {
    fn default() -> Self {
        Usage {
            slot: None,
            window: None,
            value: Words::default(),
            reset: None,
            text: Words::default(),
            tone: Tone::Plain,
        }
    }
}

/// 一个窗口（按原名）：窗口键 · 取整的百分比 · 重置时间 · 读数的时间与来源 · 1% ≈ 多少用量 · 已重置未计时。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct WindowShow {
    /// 该 agent 类型的窗口名（`five_hour` · `seven_day` · `seven_day_<模型>` · …）。
    pub name: String,
    /// 窗口键（`5h` · `7d` · `7d:<模型>`；轮换的上限 · 单段预算按它配置）；不算用量窗口的（超额）⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub key: Option<String>,
    /// 取整的百分比（已重置未计时 ⇒ 0）。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub pct: Option<u32>,
    /// 重置时间；有值 ＝ 该窗口正在计时。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub resets_at: Option<u64>,
    pub from: Source,
    /// 该账号该窗口「1% ≈ 多少用量」（折合输入 token：各类 token 按该 agent 类型的价格比折算）：中继统计到的每次请求用量 ÷ 读数上涨的百分点数；
    /// 无法测算（读数未变 · 样本太少 · 只有一次读数 · 测算跨度超过 7 天）⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub tokens_per_pct: Option<u64>,
    /// `tokens_per_pct` 格式化后的文字（`1% ≈ 2.1M`）；无法测算 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub per_pct_text: Option<Words>,
    /// 该窗口的语气（`rows` 中更细窗口所在行的值按它着色）：用满 ⇒ `fail`；即将用满 ⇒ `warn`；否则 `plain`。
    #[serde(default = "plain")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"plain\" | \"fail\" | \"warn\"")
    )]
    pub tone: Tone,
    /// 该窗口在该账号 `rows` 中的行号（手机计量条按该行绘制）；未成行（没有窗口键 · 没有数据）⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub row: Option<u32>,
}

/// 结果中的 `names` 字段：每个语义位的名字（账号名在每个账号行的 `label` 中）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaNames",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub struct Names {
    pub slots: BTreeMap<String, Words>,
}

/// 行中的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaCell",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub struct Cell {
    pub text: Words,
    pub tone: Tone,
}

pub type Rows = Vec<Vec<Cell>>;

/// 开窗判定中的一个账号：`send`（发送一句让 5h 窗口开始计时）· `wait`（休眠到 `at`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaWarmAct",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub enum WarmAct {
    Send,
    Wait,
}

/// `warm`：quota-warm 据此执行（只执行、不判定）。`at` 只在 `wait` 时出现（同级的 `atText` 由出口写好）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaWarm",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct Warm {
    pub act: WarmAct,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub at: Option<i64>,
    /// `at` 的显示形式（`Warm::stamp`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at_text: Option<Words>,
    /// 这样处理的原因（「5h 83% ↻14:20」「被拒（7d）↻10-12 09:00」「无采样 · 发一句才知道」…）。
    pub text: Words,
}

/// `quota-read` 的响应：本机的额度账。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct QuotaRead {
    /// 读取该文件的三种结果。
    pub state: ReadState,
    /// 仅在 `unreadable` 时出现：无法读取的原因（不含原始错误信息）。
    pub reason: Option<String>,
    /// 仅在 `unreadable` 时出现：复制用的详情（时刻 · 机器 · 命令 · 错误码 · 原始信息；格式同失败响应）。
    pub detail: Option<String>,
    /// 该文件的绝对路径（无法推断数据目录时为 `null`）。
    pub path: Option<String>,
    /// 本机当前的 Unix 时间戳（秒）（界面计算「几分钟前读取」「距重置还有多久」均以本机时钟为准）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub now: u64,
    /// 每个出过数据的账号一条，按 `(agent, account)` 排序（不按能否发送重排：额度一变就会重新读取，按状态排序会让卡片跳位）。
    pub accounts: Vec<QuotaAccount>,
    /// 账号库中有、但额度账中从未出过数据的账号。
    pub unseen: Vec<QuotaUnseen>,
    /// 切换账号 · 添加账号处的候选：出过数据的在前、未出过的在后，不含 `_`（`is_candidate`）。界面只按它显示，不另行拼接或过滤。
    pub candidates: Vec<Candidate>,
    /// 无法读取 / 没有任何账号 ⇒ 给出说明（`--text` 拼接文字时放在最前）；否则 `null`（`quota_rows::head_text`）。
    pub text: Option<Words>,
    /// 位名表（出口显示位名只以此为准）。
    pub names: Names,
    /// 「当前能否发送」两行的文字（用量页的结论 · 全部用满时的说明）；无法读取 / 没有任何账号 ⇒ `null`（此时看 `text`）。
    pub verdict: Option<Verdict>,
}

/// 「当前能否发送」：大字一句 · 小字一句（哪些账号可以发送 · 最早何时恢复；无法确定 ⇒ 缺省）· 语气（可发送 `plain`、都不能发送 `fail`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaVerdict",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub struct Verdict {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: Words,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub sub: Option<Words>,
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"plain\" | \"fail\" | \"warn\"")
    )]
    pub tone: Tone,
}

/// 出过数据的一个账号：额度账中该条的原始数据 ＋ 显示状态（`AccountHead`）＋ 据此写好的各项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct QuotaAccount {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub head: AccountHead,
    pub rows: Rows,
    /// 采样时间的说明（「采样于 12:03」）：不单独成行，出口放进该账号的悬停提示。
    pub sampled: Words,
    pub warm: Warm,
}

/// 出过数据的一个账号除已写好的各行之外的部分（行与开窗判定按它的线上格式计算）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaAccountHead",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct AccountHead {
    pub agent: crate::AgentKind,
    pub account: String,
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub show: QuotaShow,
}

/// 从未出过数据的一个账号。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub struct QuotaUnseen {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub head: UnseenHead,
    pub rows: Rows,
    pub warm: Warm,
}

/// 从未出过数据的一个账号除已写好的各行之外的部分。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaUnseenHead",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct UnseenHead {
    pub agent: crate::AgentKind,
    pub account: String,
    pub kind: Kind,
    pub login: LoginState,
    /// 用量项（未出过数据 ⇒ `5h —` / `按量`；写法与出过数据的账号相同，只是没有重置时间）。
    pub usage: UnseenUsage,
}

/// 未出过数据的账号的用量项：`Usage` 去掉重置时间（未出过数据就无法确定重置时间）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaUnseenUsage",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct UnseenUsage {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub slot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub window: Option<Words>,
    pub value: Words,
    pub text: Words,
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "\"plain\" | \"fail\" | \"warn\"")
    )]
    pub tone: Tone,
}

impl From<Usage> for UnseenUsage {
    fn from(u: Usage) -> Self {
        UnseenUsage {
            slot: u.slot,
            window: u.window,
            value: u.value,
            text: u.text,
            tone: u.tone,
        }
    }
}

/// 一个候选账号：agent 类型 · 账号 · 类型（添加账号处需要区分按量计费账号）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        rename = "QuotaCandidate",
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub agent: crate::AgentKind,
    pub account: String,
    pub kind: Kind,
}

/// 登录失败后的后续选项（`login-start` · `login-finish` 失败时的 `data.again`）：由后端按错误码决定，界面据此显示，不按错误码推断。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(rename_all = "camelCase")]
pub enum LoginAgainHow {
    /// 作业仍在，继续粘贴（粘贴框保留）。
    Paste,
    /// 作业已结束，重新开始（`login-start`）。
    Restart,
    /// 无路可走：重试结果也一样（没有该账号 · 该 agent 类型不支持在 app 内登录 …）。
    None,
}

/// 推送给发起该作业的那条连接的帧中的小结果（`changed {login, key: 作业 ID, body}`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(tag = "state", rename_all = "camelCase", deny_unknown_fields)]
pub enum SignInState {
    /// 登录成功。
    Done,
    /// 登录失败：说明（原始信息放入 `detail`）· 后续选项（作业已自行结束 ⇒ 恒为 `restart`）。
    Failed {
        said: String,
        detail: Option<String>,
        again: LoginAgainHow,
    },
}

/// `quota-read` 的入参（无字段）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct QuotaReadReq {}
