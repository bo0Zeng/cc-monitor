//! 轮换相关命令（`rotation-*`）的响应与失败时携带的 `data` 的线上格式 —— 两侧共用同一份：后端按这里的类型响应（判定 · 推演 · 拼接文字都在后端），
//! 手机按这里生成的 Kotlin 类解析，界面使用从这里导出的类型（`src/frontend/ui/generated/`）。
//! 策略文件头中的设置声明（`FormCell` 等）与账号切换记录（`RotLog`）也由后端用于读写磁盘上的对应文件，格式相同。

use crate::accounts::quota::{Kind, LoginState};
use crate::cells::{Tone, Words};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 一个窗口的事实：窗口键（同额度行中的窗口键：`5h` · `7d` · `30d` …）· 窗口长度（秒）· 是否在计时 · 已用量（0–100）· 重置时间 ·
/// 用量速率（%/分钟，无依据 ⇒ 缺省）。分档的 7 天额度（`7d:<档>`）合并为一项 `7d`，取用量最高的一档。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct WinFact {
    pub key: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub span: u64,
    pub open: bool,
    pub used: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub resets: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rate: Option<f64>,
    /// 该窗口「1% ≈ 多少用量」（折合输入 token；同额度账中的对应字段）：无法测算 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub tokens_per_pct: Option<u64>,
}

/// 实际不可用的原因（与设置无关的几种）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum FactWhy {
    /// 被拒（429 等），到 `until` 恢复。
    Refused,
    /// 订阅账号额度已满，正在使用付费超额兜底。
    Overage,
    /// 某个窗口用量达到 100%。
    Used,
    /// 订阅账号需要重新登录。
    Login,
    /// 按量计费账号在本机没有 key。
    Key,
    /// 不由本方续期的该 agent 类型账号 0，令牌即将过期 / 已过期（不需要重新登录，等待该 agent 类型自行续期）。
    BaseUntouched,
    /// 按量计费账号：上游上次报告余额用尽（需充值；用户手动指定时仍可发送）。
    Billing,
    /// 按量计费账号：上游上次报告 key 无效（已失效 · 已吊销；用户手动指定时仍可发送）。
    KeyRejected,
    /// 按量计费账号：本地账号（key 表中该行指向第三方端点且带模型名映射）——自动选择账号时不选用，用户手动指定（启动会话 · 立即使用 · 固定账号）时照常使用。
    Local,
}

/// 不可用：原因 · 恢复时间（无法确定 ⇒ 缺省）· 写好的说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct FactBlocked {
    pub why: FactWhy,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub until: Option<u64>,
    pub text: String,
}

/// 一个账号当前的事实。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct Fact {
    /// 路由的第 2 段。
    pub account: String,
    pub kind: Kind,
    /// 该账号拥有的每个窗口（只依据它自己回看期内的读数，不依据 agent 类型的声明、不补项；回看期内出现过、当前读数中未在计时的窗口记为未开启），按窗口长度从短到长；回看期内没有任何读数（无法确定）⇒ 空。
    pub windows: Vec<WinFact>,
    pub login: LoginState,
    /// 实际不可用 ⇒ 有值；可用 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub blocked: Option<FactBlocked>,
}

/// 字段类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub enum RotFormKind {
    /// 0–100 的数值。
    Percent,
    /// 分钟数（整数）。
    Minutes,
    /// 开 / 关。
    Toggle,
    /// 多选一。
    Choice,
    /// 24 小时条上的分段：每个窗口一组 `[{from, to, v}]`（一天中的分钟）。
    DaySegments,
}

/// 作用范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FormScope {
    /// 在总体设置区块中显示一份（值在 `settings[key]`）。
    All,
    /// 每个账号展开后各显示一份（值在 `settings.accounts[i][key]`）。
    Each,
}

/// `choice` 的一个选项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormChoice {
    pub v: String,
    pub label: StrategyText,
    /// 账号取此选项时账号名旁的标记。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<FormMark>,
}

/// 账号名旁的标记：一个字形，或在账号标识外绘制虚线框。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormMark {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dashed: bool,
}

/// 一个字段只在另一个字段取某个值时显示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormShowIf {
    pub key: String,
    pub v: Value,
}

/// 一个字段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormCell {
    pub key: String,
    pub kind: RotFormKind,
    pub scope: FormScope,
    /// 仅用于 `scope: each`：账号未单独设置时沿用总体设置（总体值在 `settings[key]`）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inherit: bool,
    pub label: StrategyText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<StrategyText>,
    /// 仅用于 `daySegments`：适用的窗口（`5h` · `7d`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default)]
    pub default: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<FormChoice>,
    /// 可为空（`null`）：空选项的显示名（例如「不回切」）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nullable: Option<StrategyText>,
    /// 数值字段前面的半句说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<StrategyText>,
    /// 仅在另一个字段取某个值时显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_if: Option<FormShowIf>,
    /// 仅用于 `daySegments`：排在后面的窗口未单独设置 ⇒ 与第一个窗口相同。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
}

/// 文件头中可写成单句、也可分语言写的文字。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StrategyText {
    One(String),
    Langs {
        zh: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        en: Option<String>,
    },
}

/// 一条账号切换记录：只记录后端可观察到的事实；策略给出的 `why` 一并保存一份（仅用于显示，后端不解析）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct RotLog {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    pub from: String,
    pub to: String,
    pub cause: RotLogCause,
    /// 原因：分配账号的积木给出的原因码 ＋ 原始数值（一行 JSON，读取时由帧面按文案表写成一句）；暂停发送的说明是写好的文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
    /// 本次判定所依据的事实摘要（事后核查每次切换的原因）；未记录 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub saw: Option<RotSaw>,
}

/// 一次判定所依据的事实摘要：各账号的每个窗口 ＋ 本会话的测算值；无法测算的字段缺省。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct RotSaw {
    pub accounts: Vec<RotSawAcct>,
    /// 本会话用量速率：折合输入 token / 分钟。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub pace: Option<f64>,
    /// 本会话用量速率的波动（σ/μ）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub spread: Option<f64>,
    /// 本会话上下文（token）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub context: Option<u64>,
}

/// 摘要中的一个账号：它在证据中拥有的每个窗口，按窗口长度从短到长（无法确定的账号不列出任何窗口）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct RotSawAcct {
    pub id: String,
    pub windows: Vec<RotSawWin>,
}

/// 摘要中的一个窗口：当时的窗口事实（[`WinFact`]：用量已重置的记为 0、已过重置时间的不给出）＋ 池外叠加在它上面的用量速率（百分点 / 分钟，无法测算 ⇒ 缺省）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/"))
)]
pub struct RotSawWin {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub win: WinFact,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub away: Option<f64>,
}

/// 后端可观察到的账号切换原因。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"),
    ts(
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub enum RotLogCause {
    /// 策略给出的顺序中第一个账号变了。
    Order,
    /// 当前使用的账号实际已无法发送。
    Unusable,
    /// 按用户拖动排出的顺序。
    Temp,
    /// 用户点击了「现在用」。
    UseNow,
    /// 暂停发送（`from == to`），到 `until` 为止。
    Hold {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
        until: Option<u64>,
    },
    /// 策略出错，已走兜底路径。
    Error,
}

/// 策略对一个账号的说明：一句原因。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryRow {
    pub account: String,
    pub why: String,
}

/// 本次判定。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryDecision {
    /// 使用哪个账号（暂停发送 ⇒ 缺省）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub pick: Option<String>,
    /// 暂停发送的截止时间（仅暂停发送时有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub hold_until: Option<u64>,
    /// 策略给出的顺序（当前愿意使用的账号）。
    pub order: Vec<String>,
    /// 每个账号一句说明（由策略写）。
    pub why: Vec<RotTryRow>,
    /// 该账号来自用户拖动排出的顺序。
    pub from_temp: bool,
    pub skipped: Vec<String>,
    pub temp: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub next_node: Option<u64>,
    /// 策略本次判定出错（已走兜底路径）：原始信息。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub strategy_error: Option<String>,
}

/// 「使用哪个账号」那一条中的一段。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryUse {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub to: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub account: Option<String>,
    pub from_temp: bool,
    pub skipped: Vec<String>,
    /// 该段的文字：账号名 · 暂停发送的说明。
    pub text: String,
}

/// 一个账号的一行。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryLane {
    pub account: String,
    pub segs: Vec<RotTrySeg>,
}

/// 推演中每个账号一行里的一段：实际能否发送（被拒 · 登录 · key · 超额 · 用量达到 100 都算无法发送）·
/// 段首是否刚开启新窗口 · 显示的文字（无法发送 ⇒ 空；重置段 `↻HH:MM`；当前段 `剩 40%`；该会话暂不使用 ⇒ 「不用」）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTrySeg {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub to: u64,
    pub sendable: bool,
    pub reset: bool,
    pub text: String,
}

/// 一次账号切换。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTrySwitch {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    /// `at` 的时钟时间（`HH:MM`）。
    pub at_text: String,
    pub account: String,
}

/// 时间轴上的一个刻度：整点 · 时钟时间。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryTick {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    pub text: String,
}

/// 推演。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotTryTimeline {
    /// 之后每次切换到其他账号（时间轴上方的「16:07 work」等）。
    pub switches: Vec<RotTrySwitch>,
    pub uses: Vec<RotTryUse>,
    pub lanes: Vec<RotTryLane>,
    pub truncated: bool,
    /// 当前时刻之后的整点刻度（推演 12 小时以内每 2 小时一个，更长时每 4 小时一个，按查看方机器的时钟）。
    pub ticks: Vec<RotTryTick>,
}

/// `rotation-try` 的响应。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationTryReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub now: u64,
    /// 该策略的说明（原文开头的 `//` 注释，各行以 `\n` 连接、空行分段）。
    pub description: String,
    /// 给出 `settings` ⇒ 换上这份设置后的完整原文（文件头重写、代码不变），即存成文件的内容；未给出 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub source: Option<String>,
    /// 试运行「现在用」遇到不可用：恢复时间（无法确定 ⇒ `null`）；此时 `decision` 是不切换的判定。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub use_now_refused: Option<Option<u64>>,
    pub decision: RotTryDecision,
    pub timeline: RotTryTimeline,
    /// 带了 `pool` ⇒ 整个池判定结果中每个账号一行（同 `rotation-view {pool}` 的形态）；未带 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<RotPoolRow>>")
    )]
    pub pool: Vec<RotPoolRow>,
}

/// 无法解析的原因：行号（能确定时才有）· 原始信息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotStrategyError {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub line: Option<usize>,
    pub msg: String,
}

/// 策略目录中的一份策略。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotStrategyItem {
    pub id: String,
    /// 说明（文件开头的 `//` 注释，各行以 `\n` 连接、空行分段；无法解析 ⇒ 空）。标题即 `id`（文件名，§2.1）。
    pub description: String,
    /// 说明的第一行（下拉框中的灰色文字；没有 ⇒ 空）。
    pub summary: String,
    pub rev: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub error: Option<RotStrategyError>,
    /// 能否删除（与 `rotation-strategy-delete` 拒绝时的判定相同）。
    pub remove: RotRemove,
    /// 本机当前加载的就是这一份（「本机用」）。
    pub plan: bool,
    /// 文件头中未写时区（分时段按 UTC 计算）。
    pub tz_unknown: bool,
    /// 不是按编辑器当前版本保存的（代码或声明与编辑器当前版本不同）。
    pub hand: bool,
}

/// 一份策略能否删除：不能 ⇒ 原因（同删除命令拒绝时的说明）· 仍在使用它的活动会话名（一行，没有 ⇒ 缺省）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotRemove {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub who: Option<String>,
}

/// `rotation-strategies` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategiesReply {
    /// 按 id 排序。
    pub strategies: Vec<RotStrategyItem>,
    /// 本机当前加载的策略（「本机用」；空 ⇒ 本机不轮换）。
    pub plan: String,
    /// `strategies/v3/` 中未加载的第三版脚本份数。
    pub old_scripts: usize,
}

/// 提示（第一行下方的各条）：暂停发送 · 策略出错 · 时区不明 · 旧格式未加载 · 说明写法不合规 · 策略已修改。文字取自文案表。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotHint {
    /// 暂停发送：到期恢复的账号（截止时间 · 剩余时长都写在提示中）。
    Hold {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        account: Option<String>,
    },
    /// 策略出错（本次判定走了兜底路径：当前账号能发送就继续使用，否则按账号列表的顺序）。该条的按钮（查看代码 · 照编辑器重写）在 [`RotNote::acts`]。
    StrategyError { error: RotStrategyError },
    /// 文件头中未写时区：分时段按 UTC 计算。`zone` ＝「设时区」将设成的时区：查看方机器的时区名（请求信封中的 `tz`；
    /// `local` ⇒ 本机系统的时区名）；查看方无法给出 ⇒ `UTC`（当前即按它计算）。
    TzUnknown { zone: String },
    /// `strategies/v3/` 中有未加载的第三版脚本：份数 · 文件列表（「查看是哪几份」列出它们）。
    OldScripts { n: usize, files: Vec<RotOldFile> },
    /// 会话形态：策略文件在该会话加载后已修改，会话仍在使用加载时的版本（「载入新版」）。
    Newer,
    /// 设置页形态：仍在使用该旧版的活动会话数（「全部载入新版」）。
    Older { n: usize },
    /// 该策略的设置说明写法不符合文案规范。
    WordsBad,
    /// `rotation.json` 无法解析（沿用上一份成功解析的内容，不改动磁盘上的文件）：说明。
    BookUnreadable { text: String },
}

/// `strategies/v3/` 中未加载的一份：文件名 · 在该机器上的路径。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotOldFile {
    pub name: String,
    pub path: String,
}

/// 会话顺序中一行所属的分组：使用中（第一项）· 接下来可用（可移动）· 当前不可用 · 该会话暂不使用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotGroup {
    Use,
    Next,
    Out,
    Off,
}

/// 会话顺序中的一行：账号 · 分组 · 右侧文字（该账号在顺序中的当前状态；「下一个」附带的时间由同一份推演得出，推算不准则不写）·
/// 策略给出的原因（名字下方的灰色文字；未写 ⇒ 缺省）· 能否拖动 · 不能拖动时的原因（悬停提示 · 读屏朗读）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotLine {
    pub account: String,
    pub group: RotGroup,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
    pub movable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub stay: Option<String>,
}

/// 一条提示：类型（按钮据此挂载）· 语气（`need` ＝ 需手动处理）· 写好的说明（暂停发送说明中的 `{dur}` 是剩余时长，界面在绘制时按 `now` · `until` 填入）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotNote {
    pub hint: RotHint,
    pub tone: Tone,
    pub text: String,
    /// 复制用的详情（出错的那条带原始信息；其他没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub detail: Option<String>,
    /// 该条的按钮，由后端一次给全（文字 · 悬停提示都已写好，界面原样显示、按 `does` 接线）：出错的那条 ⇒ 文件在策略目录中时有［查看代码］，
    /// 使用旧版 ctx 写法时另有［照编辑器重写］。没有 ⇒ 线上不出现该字段。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<RotHintAct>>")
    )]
    pub acts: Vec<RotHintAct>,
}

/// 提示中的一个按钮。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotHintAct {
    pub does: RotHintDo,
    /// 按钮上的文字。
    pub label: String,
    /// 悬停提示；没有 ⇒ 缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub tip: Option<String>,
}

/// 提示中按钮的动作：打开该文件（所在机器上的路径）· 按编辑器重写该策略（`rotation-strategy-rewrite`，带当前版本）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotHintDo {
    Code { path: String },
    Rewrite,
}

/// 一条账号切换记录 ＋ 原因说明（由策略写；未写 ⇒ 后端可观察到的原因）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotLogRow {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub log: RotLog,
    pub because: String,
    /// 「从哪个账号 → 到哪个账号」部分（按账号名写好，界面原样显示）。
    #[serde(default)]
    pub moved: String,
}

/// `rotation-view` 的响应。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationViewReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub now: u64,
    /// `now` 的时钟时间（`HH:MM`，按查看方机器的时区）。
    pub now_text: String,
    /// 会话形态：该会话的名称（同历史清单中的对应字段：重命名 ＞ 标题 ＞ 第一句；本机记录树中找不到 ⇒ 会话 ID 前 8 位）；
    /// 池形态：「{家} · N 条会话」；设置页查看一份策略 ⇒ `null`。
    pub title: Option<String>,
    /// 所用的策略；会话不轮换（未选策略）⇒ `null`，此时 `decision` 也为 `null`、只使用启动会话的账号。
    pub strategy: Option<RotStrategyItem>,
    /// 各设置字段按声明解析好（当前值 · 来源 · 文字）：会话 ⇒ 取自它的副本；设置页 ⇒ 取自文件当前内容。
    pub board: RotBoard,
    /// 启动会话所用的账号 · 当前使用的账号。
    pub start: String,
    pub current: String,
    /// 会话形态的顺序（设置页 ⇒ 空）：第一项 ＝ 使用中的账号，往下是接下来的使用顺序（拖动排出的 · 策略给出的），当前不可用的与暂不使用的排在最后。
    pub lineup: Vec<RotLine>,
    /// 会话形态：该会话有拖动排出的顺序（「照策略排」会清除它）。
    pub manual: bool,
    /// 该会话暂不使用的账号。
    pub off: Vec<String>,
    /// 每个账号的事实 ＋ 账号标识，按账号列表的顺序（列表中没有的接在后面）。
    pub accounts: Vec<RotAccount>,
    /// 账号列表中有几个账号（`accounts` 的前这么多项来自列表）。
    pub listed: usize,
    pub decision: Option<RotTryDecision>,
    /// 推演（只有设置页形态才有：修改一个字段即可看到之后如何切换；会话形态 · 不轮换 ⇒ 缺省）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub timeline: Option<RotTryTimeline>,
    /// 账号切换记录（只有会话才有）。
    pub log: Vec<RotLogRow>,
    /// 请求带了 `limit` ⇒ `log` 是最近的几条，该字段给出总条数及如何继续加载更早的记录；未带 ⇒ 缺省（`log` 为完整记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub log_page: Option<RotLogPage>,
    pub hints: Vec<RotNote>,
    /// 会话形态当前可执行的操作（设置页 ⇒ 缺省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub can: Option<RotCan>,
    /// 编辑小窗底行的完整说明：所编辑的策略 ＋（有会话仍在使用旧版 ⇒ 对应提示的说明；没有会话在使用 ⇒ 说明没有）。不轮换 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub foot: Option<String>,
    /// 会话形态：分配到的账号 · 原因 · 同池各会话所在账号（不轮换 · 不在池中 ⇒ 缺省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub seat: Option<RotSeat>,
    /// 会话形态：「轮换」字段（不轮换 · 本机池 · 独立一份）；其他形态 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub join: Option<RotJoinRow>,
    /// 池形态：每个账号一行（其他形态 ⇒ 缺省）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<RotPoolRow>>")
    )]
    pub pool: Vec<RotPoolRow>,
}

/// 截断后的账号切换记录分页信息：总条数 · 是否准确 · 继续加载更早记录时传入的 `limit`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(deny_unknown_fields)]
pub struct RotLogPage {
    /// 记录总条数（不止本页）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total: u64,
    /// `true` ⇒ `total` 是准确值；`false` ⇒ 记录已达到保留上限，更早的可能已丢弃，`total` 是下界。
    pub exact: bool,
    /// 请求更早一页时传入的 `limit`；已到最早一条 ⇒ `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub next: Option<u64>,
}

/// 一个会话在顺序区块中可执行的操作：拖动调整顺序（「拖动排序」说明随之显示）· 将一个账号勾选为「先不用」（策略只在设置页修改）。
/// 后端按该会话是否轮换判定一次（`rotation_view_face`）；界面只据此显示，不看 `strategy` 是否为空。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(deny_unknown_fields)]
pub struct RotCan {
    pub reorder: bool,
    pub off: bool,
}

/// 无法接受的字段（`rotation-settings`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotRefused {
    pub cells: Vec<RotBadCell>,
}

/// 一个字段无法接受：哪个字段 · 短码（`type` · `range` · `of` · `unknown` · `dup` · `account` · `overlap` · `order`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotBadCell {
    pub cell: String,
    pub code: String,
}

/// 已被其他地方修改：当前版本。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotStale {
    pub rev: String,
}

/// 不返回任何内容的响应。
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotDone {}

/// `rotation-temp` 的响应：修改后的顺序。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationTempReply {
    pub temp: Vec<String>,
    pub off: Vec<String>,
}

/// 写入的那一份。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotStrategyId {
    pub id: String,
}

/// 无法解析：行号（能确定时才有）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotBadStrategy {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub line: Option<usize>,
}

/// `rotation-settings` · `rotation-strategy-tz` · `rotation-strategy-rewrite` 的响应：写入后的版本。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotStrategyRev {
    pub rev: String,
}

/// 无法删除：正在使用它的活动会话（空 ⇒ 它是本机使用的策略）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotInUse {
    pub sids: Vec<String>,
}

/// `rotation-facts` 的响应。
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationFactsReply {
    /// 本机当前时间（Unix 时间戳，秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub now: u64,
    /// 按账号库的顺序。
    pub accounts: Vec<Fact>,
}

/// `rotation-view` 中的一个账号：事实 ＋ 账号标识 ＋ 账号标识上的小计量条（该账号有几个窗口就画几条，按窗口长度从短到长）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotAccount {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub fact: Fact,
    pub plate: RotPlate,
    pub meters: Vec<RotMeter>,
}

/// 账号标识上的一条小计量条：窗口键 · 显示用的窗口名（同额度行中的对应文字）· 已用量（0–100）· 是否用满（画满）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotMeter {
    pub key: String,
    pub label: Words,
    pub used: f64,
    pub full: bool,
}

/// 一个账号的账号标识：账号颜色（`--acct-c0..c7` 中的第几个，同 `accounts-list` 的对应字段）· 账号显示名（同额度相关各处）· 账号标识文字（同 `accounts-list` 的对应字段）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotPlate {
    /// 账号库中没有该账号 ⇒ 缺省（三端绘制为中性色，不按名字补一个看似真实的颜色）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub color: Option<u8>,
    pub label: Words,
    pub text: Words,
}

/// 一个字段当前值的来源：自行设置 · 沿用总体（账号行未设置、声明指定沿用总体）· 声明中的默认值 · 与第一个窗口相同（分段中后面的窗口未单独设置）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotFrom {
    Own,
    All,
    Default,
    Same,
}

/// 24 小时条上的一段：一天中的分钟 `[from, to)` · 两个端点的时钟写法（分段逐行显示时的两项文字，`24:00` 表示一整天的结束）·
/// 值 · 段上的文字 · 悬停提示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotDaySeg {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub to: u64,
    pub from_text: Words,
    pub to_text: Words,
    pub v: f64,
    pub text: Words,
    pub tip: Words,
}

/// `choice` 的一个选项（文字已选好）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotChoice {
    pub v: String,
    pub label: String,
}

/// 一个设置字段（24 小时条每个窗口一个字段），按声明解析好：当前值 · 来源 · 文字。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotCell {
    pub key: String,
    pub kind: RotFormKind,
    /// 该 24 小时条字段对应的窗口（`5h` · `7d`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub window: Option<String>,
    /// 标签（24 小时条字段带窗口名）。
    pub label: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub help: Option<String>,
    /// 当前生效的值（`null` ＝ 可空字段选了空选项；24 小时条 ⇒ `null`，分段在 `segs` 中）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub v: Value,
    /// 数值输入框中显示的数（值为空选项时 ⇒ 声明默认值 · 下限 · 0 中第一个为数值的）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub num: Option<f64>,
    pub from: RotFrom,
    /// 可为空（`null`）：空选项的显示名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub nullable: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<RotChoice>>"))]
    pub choices: Vec<RotChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<RotDaySeg>>"))]
    pub segs: Vec<RotDaySeg>,
    /// 数值字段前面的半句说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub lead: Option<String>,
    /// 该字段仅在另一个字段取某值时显示：挂在那个字段下面（那个字段的 `key`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub under: Option<String>,
    /// 分段中后面的窗口：可设为「与第一个窗口相同」，该按钮的文字（「同 5h」）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub same: Option<String>,
    /// 该字段可［恢复默认］（自行设置的；分段中后面窗口单独设置的不算，它们通过［同第一窗］恢复）：两端据此显示该按钮。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub reset: bool,
}

/// 账号名旁的一个标记（按声明中的对应选项）：字形或虚线框 · 悬停提示（「切入 · 强制切入」）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotMark {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub glyph: Option<String>,
    pub dashed: bool,
    pub tip: String,
}

/// 账号列表中的一行：账号 · 它在设置的账号列表中的行号 · 展开后的首行（两个窗口的用量 · 重置时间；本机账号库中没有该账号 ⇒ 如实说明）· 账号标识的悬停提示 · `scope: each` 的各字段（只返回当前应显示的）· 各字段写成的句子（会话中只读的规则摘要，每个字段一句）· 账号名旁的标记。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotRow {
    pub account: String,
    /// 该行在 `settings.accounts` 中的下标：修改设置 · 移出 · 拖动一律传入它（不以显示顺序作行号）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub row: usize,
    pub line: String,
    pub hover: String,
    pub cells: Vec<RotCell>,
    pub rules: Vec<String>,
    pub marks: Vec<RotMark>,
    /// 本机账号库中没有该账号（仍保留在账号列表中）：账号列表区块据此显示「清除库中没有的账号」。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub missing: bool,
}

/// 设置的各区块：总体设置（`scope: all`）· 账号列表的每一行（按 `settings.accounts` 的顺序，每个账号一行、各带行号；与 `accounts` 的前 `listed` 项一一对应）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotBoard {
    pub all: Vec<RotCell>,
    pub rows: Vec<RotRow>,
}

// ── 入参（手机 · 界面按这些写入，后端按这些接收：`deny_unknown_fields`，可缺省的字段不写出）────────────────────

/// `rotation-facts` 的入参。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(deny_unknown_fields)]
pub struct RotationFactsReq {
    /// agent 类型（线上的 kind）；缺省 ⇒ 有账号库的 agent 类型。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
}

/// `rotation-strategies` 的入参。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategiesReq {}

/// 查看对象：一个会话（会话面板，按它加载的副本）· 一份策略（设置页，按文件当前内容）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotTarget {
    Session {
        sid: String,
    },
    Strategy {
        strategy: String,
    },
    /// 本机某个 agent 类型的池全貌（设置页中的卡片）；`null` ⇒ 本机默认 agent 类型（界面不显示 agent 类型名）。
    Pool {
        pool: Option<crate::AgentKind>,
    },
}

/// 池中的一条会话：ID · 名称（同会话形态的 `title`）· 分配到的账号（暂停发送 ⇒ 缺省）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotMate {
    pub sid: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub account: Option<String>,
}

/// 会话形态：该会话分配到的账号（暂停发送 ⇒ 缺省，恢复时间见 `hold`）· 原因说明（策略未给出 ⇒ 缺省）· 同池其他会话各自所在的账号。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotSeat {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
    pub mates: Vec<RotMate>,
    /// 暂停发送（池中每个账号都无法发送）⇒ 「停到 14:05」的说明（由后端写；无法确定时间 ⇒ 缺省）；已分配到账号 ⇒ 缺省。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hold: Option<String>,
}

/// 池形态的一行（一个账号）：账号标识 · 其上有哪些会话 · 按本次判定持续使用时的用满时间 · 重置时间。两项都是后端写好的文字
/// （「17:40 满」「此刻满」「推演内不满」；时钟时间或「说不清」），界面只显示、不判断缺省。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotPoolRow {
    pub account: String,
    pub plate: RotPlate,
    pub sessions: Vec<RotMate>,
    pub full_at: String,
    pub resets_at: String,
}

/// `rotation-plan` 的入参：本机使用哪一份策略（`null` ⇒ 不轮换）；再次设置同一份 ＝ 加载它的当前版本。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationPlanReq {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub strategy: Option<String>,
}

/// 一条会话加入哪个池：本机池（本机加载的策略）· 独立一份（只有它一个成员的池，按该策略加载时的版本）。不轮换 ⇒ 外层字段为 `null`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotJoin {
    Machine,
    Own(String),
}

/// `rotation-join` 的入参：该会话加入哪个池（`null` ⇒ 不轮换；独立一份时再次提交同一份 ＝ 加载新版）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationJoinReq {
    pub sid: String,
    pub pool: Option<RotJoin>,
}

/// 会话形态的「轮换」字段：当前选择 · 各选项（不轮换 · 本机池 · 目录中每份策略的独立一份，按此顺序）。文字均由后端写，界面只显示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotJoinRow {
    pub value: Option<RotJoin>,
    pub choices: Vec<RotJoinChoice>,
}

/// 「轮换」字段的一个选项：提交的值（同 `rotation-join` 的 `pool`）· 面板中该行的文字 · 选中后框中显示的说明 · 能否选择（不能 ⇒ 原因）·
/// 该选项前显示的分组名（只有「独立一份」分组的第一项带；界面原样显示，不自行推断分组起点）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotJoinChoice {
    pub value: Option<RotJoin>,
    pub label: String,
    pub shown: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub head: Option<String>,
}

/// `rotation-view` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationViewReq {
    pub target: RotTarget,
    /// 设置页形态向后推演的小时数（1–48，缺省 ⇒ 12）；会话形态不绘制推演，忽略此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hours: Option<u8>,
    /// 账号切换记录只取最近几条（缺省 ⇒ 全部）；给出 ⇒ 响应带 `logPage`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub limit: Option<u64>,
    /// `true` ⇒ 账号切换记录的 `saw` 只给出与前一条相比有变化的账号（按 `book::log_tail`）；缺省 · `false` ⇒ 全部。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub saw_changed: Option<bool>,
}

/// 分段中的一段（[`RotEdit::Seg`]）：`[from, to)` 是逐行分段中输入的时钟文字原样（后端按 `day_minute` 解析）· 上限。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotSeg {
    pub from: String,
    pub to: String,
    pub v: f64,
}

/// 修改设置的一个意图（`rotation-settings` 的 `edit`）：设置一个字段 · 恢复默认 · 修改 / 添加 / 删除分段中的一段 · 是否与第一个窗口相同 · 拖动账号标识 · 添加账号 · 移出 · 清除账号库中没有的账号。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotEdit {
    /// 设置一个字段（`row` 缺省 ⇒ 总体设置中的字段）。
    Set {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        row: Option<usize>,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        v: Value,
    },
    /// 恢复默认：从该行删除该字段的键（`row` 缺省 ⇒ 从总体设置删除；分段字段的各窗口一并删除），回到沿用总体或声明中的默认值。
    /// 不借用 `set` 的 `v: null`：对可空字段，`null` 表示「设为空选项」。
    Reset {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        row: Option<usize>,
    },
    /// 在分段窗口当前生效的分段中：`at` ＋ `seg` ⇒ 把第 `at` 段替换为 `seg`；只有 `at` ⇒ 删除第 `at` 段；只有 `seg` ⇒ 添加一段（覆盖它所遮住的部分）。结果写入该行自己的设置。
    Seg {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        row: Option<usize>,
        window: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        at: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        seg: Option<RotSeg>,
    },
    /// 分段中后面的窗口：`same` ⇒ 删除自己的设置、与第一个窗口相同；否则把当前生效的分段写为自己的设置（「另设」）。
    Same {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        row: Option<usize>,
        window: String,
        same: bool,
    },
    /// 拖动账号标识：第 `from` 行放到第 `to` 行上 ⇒ 排到它前面。
    Move { from: usize, to: usize },
    /// 添加一个账号（排在最后）。
    Add { account: String },
    /// 移出一行。
    Remove { row: usize },
    /// 将账号列表中本机账号库没有的账号全部移出（启动会话的账号所在行与库中有的账号保留，顺序不变）。
    Prune {},
}

/// `rotation-settings` 的入参：哪一份策略 · 修改内容 · 修改前读到的版本（不一致 ⇒ `stale`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationSettingsReq {
    pub strategy: String,
    pub edit: RotEdit,
    pub if_rev: String,
}

/// `rotation-strategy-add` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyAddReq {
    /// 一份策略文件的原文（说明 ＋ 文件头 ＋ 代码）：从文件添加；缺省 ⇒ 新建（按编辑器当前版本，账号列表 ＝ 账号库的全部账号，时区 ＝ 本机时区）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub source: Option<String>,
    /// 保存的文件名（＝ 标题）。
    pub name: String,
}

/// `rotation-strategy-copy` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyCopyReq {
    pub id: String,
    pub name: String,
}

/// `rotation-strategy-rename` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyRenameReq {
    pub id: String,
    pub name: String,
    pub if_rev: String,
}

/// `rotation-strategy-tz` 的入参：哪一份策略 · 设成哪个时区（IANA 名）· 修改前读到的版本。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyTzReq {
    pub id: String,
    pub tz: String,
    pub if_rev: String,
}

/// `rotation-strategy-rewrite` 的入参：哪一份策略 · 修改前读到的版本。按编辑器当前版本替换说明与代码，文件头中的设置值 · 时区保持不变。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyRewriteReq {
    pub id: String,
    pub if_rev: String,
}

/// `rotation-strategy-delete` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationStrategyDeleteReq {
    pub id: String,
}

/// 会话侧的临时操作：把顺序中的一行拖到第 `to` 项（从 0 开始，第 0 项是使用中的账号）· 清除 · 该会话暂不使用 / 恢复使用一个账号。
/// 第几项由后端按该会话当前的顺序确定（界面只传松手时的位置）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub enum RotTempOp {
    Move { account: String, to: usize },
    Clear,
    Off { account: String, off: bool },
}

/// `rotation-temp` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationTempReq {
    pub sid: String,
    pub op: RotTempOp,
}

/// `rotation-use-now` 的入参。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationUseNowReq {
    pub sid: String,
    pub account: String,
}

/// `rotation-try` 的入参。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
pub struct RotationTryReq {
    /// 一份策略文件的原文（文件头 ＋ 代码）。
    pub source: String,
    /// 替换文件头中的设置（结构由该策略自己定义；缺省 ⇒ 使用文件头中的）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub settings: Option<Value>,
    /// 启动会话所用的账号（缺省 ⇒ 事实中的第一个账号）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub start: Option<String>,
    /// 当前使用的账号（缺省 ⇒ 启动会话所用的账号）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub current: Option<String>,
    /// 临时条目。
    #[serde(default)]
    pub temp: Vec<String>,
    /// 向后推演的小时数（1–48，缺省 ⇒ 12）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hours: Option<u8>,
    /// 试运行「现在用这个账号」：可以发送（只有用满 · 需登录这类情况才阻止，本地记录的被拒不阻止）⇒ 判定的是切换过去、放到拖动顺序最前之后的结果；不可用 ⇒ `useNowRefused` 带上恢复时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub use_now: Option<String>,
    /// agent 类型（缺省 ⇒ 有账号库的 agent 类型）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
    /// 用本机该 agent 类型当前的池（账本中活动的、已加入池的会话）判定一次、对整个池推演；池中没有任何会话 ⇒ 按本请求描述的那条试运行会话。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub pool: Option<crate::AgentKind>,
}
