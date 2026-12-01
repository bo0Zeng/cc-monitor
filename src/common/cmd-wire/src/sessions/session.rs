//! 会话类帧命令的**响应**线上格式（`terminal-input` · `session-open` · `session-open-facts` · `session-model` ·
//! `session-permission` · `session-commands` · `terminals-list` · `terminal-preview` · `kill` · `history-tail`）—— 两端共用同一份定义：后端按这里的类型返回，
//! 手机按这里生成的 Kotlin 类解码（`gen-kotlin-wire.mjs`），界面使用从这里导出的类型（`src/frontend/ui/generated/`）。
//! 请求参数：`session-model` · `session-permission` · `session-commands` · `history-tail` 的定义在这里，启动会话的两条在 [`crate::open`]，
//! 终端相关的几条在 [`crate::sessions::terminals::terminal`]（命令名与响应类型挂在 [`crate::Call`] 上）；错误码定义在后端。

use serde::{Deserialize, Serialize};

// 生成物目录按本包根的绝对路径写（`concat!(env!("CARGO_MANIFEST_DIR"), …)`）：后端那一侧的生成类型嵌着这里的几样
// （`Forked` 嵌 `ForkLaunch` · `ModeSwitched` 嵌 `ModeSwitchResult` …），导出时两个包算的落点与 import 路径要是同一处；
// 写成相对路径的话是相对各自那一包的导出根，深度不同就落到仓外去。

/// 无法发送 / 无法结束的原因（`terminal-input` 被拒时的 `why` · 列表 `can.*` 中 `{no, said}` 的 `no`）。
/// 线上采用错误码格式（小写下划线，与同类命令级错误码写法相同；手机端也解析这两个字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Refused {
    /// 由其他前端发起的会话。
    NotYours,
    /// 不由本产品管理（不是本产品启动的）。
    NotManaged,
    /// 该 tmux 会话中还有其他窗口（结束会一并关闭）。
    OtherWindows,
    /// 列表中当前没有该终端。
    NotKnown,
    /// 有多个终端挂着这个 sid。
    Ambiguous,
    /// 发送时它已不存在。
    Ended,
    /// 画面已变化（带新指纹）。
    ScreenChanged,
    /// 该机器报告这条会话正在等待用户处理（批准 · 回答）：此时切换模型 · 权限模式会落进那个对话框（`session-model` · `session-permission` 被拒）；
    /// 或托管终端中持有输入的一端输入了半句、尚未回车（输入队列不投递这一句，以免与半句混在一起）。
    Waiting,
    /// 托管终端的输入此刻由另一端持有（画面绘制之后才被抢走）：未发送。
    HeldElsewhere,
    /// 托管终端运行的是不支持「发送一句」「中断」的旧版托管进程（输入队列投递 · 切换模型 · 权限模式 · 中断都经它发送）：未发送，会话结束后恢复即进入新版。
    HostOutdated,
}

/// `terminal-input` 的响应：已送达 · 不确定是否送达（不要重发）· 被拒（原因码 ＋ 原因说明；画面变化时带新指纹）；结果说明（`note`）由后端写好。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Sent {
    /// 结果。
    pub result: SentResult,
    /// `refused` 的原因。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<Refused>,
    /// `refused` 的原因说明（由后端写好；其他地方可直接引用它作为原因）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
    /// 结果的完整说明（已送达 · 被拒 · 送达未知；由后端写好，前端原样显示、不拼接）。
    pub note: String,
    /// `screen_changed` 时带的新指纹。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub screen: Option<String>,
    /// 该结果之后前端可执行的下一步（后端根据结果与原因判定，前端原样显示、不按 `why` 自行选择）；没有时不带该字段。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<SentAct>>"))]
    pub acts: Vec<SentAct>,
}

/// 发送之后的下一步（闭集）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum SentAct {
    /// 重发有意义（拒绝原因可以消除）：显示［再发一次］，保留已输入的文字。
    Retry,
    /// 画面可能已变化：重新抓取一屏再查看。
    Recapture,
    /// 终端可能已更换或不存在：刷新终端列表。
    Relist,
}

/// 发送文字 / 按键的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum SentResult {
    /// 已送达。
    Delivered,
    /// 不确定是否送达（不要重发）。
    Unsure,
    /// 未发送（`why` 说明原因）。
    Refused,
}

/// `terminals-list` 的响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TerminalsList {
    /// 终端列表（每行一个终端）。
    pub terminals: Vec<TerminalItem>,
    /// `false` 表示列表中有无法解析的行（显示为「部分」）。
    pub complete: bool,
}

/// 列表中的一个终端。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TerminalItem {
    /// 该行的不透明句柄（前端不拼接、不解析；发送文字 / 抓屏时原样传回）。
    pub terminal: String,
    /// 终端宿主。
    pub host: crate::frame::TerminalHost,
    /// 显示名（tmux：会话名；托管：`ccm --attach <名>` 识别的名称）。
    pub name: String,
    /// 其中运行着会话且前台是 agent 时为窗格标题；否则为前台程序名。
    pub title: String,
    /// 前台程序名。
    pub program: String,
    /// 当前目录。
    pub cwd: String,
    /// 其中运行着会话（`@ccm_sid`）时才有。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub session: Option<TermSession>,
    /// 由谁启动。
    pub started_by: StartedBy,
    /// 当前连接到它的终端客户端；为空表示在后台。
    pub clients: Vec<Attached>,
    /// 输入方式：`shared`（tmux：各端都可输入）· `held`（托管：只接受持有者的输入）。
    pub input: TermInput,
    /// 当前状态。
    pub state: TermState,
    /// 该调用方可执行的操作（抓屏不经身份校验、始终可用，不在此列）。
    pub can: TerminalCan,
}

/// 列表中一行的输入方式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TermInput {
    /// tmux：所有已连接的客户端都可输入。
    Shared,
    /// 托管：只接受持有者的输入。
    Held { holder: InputHolder },
}

/// 托管终端此刻的输入持有者。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct InputHolder {
    /// 是不是这次请求自报的那个前端。
    pub mine: bool,
    /// 显示文字（「输入在此处」·「输入在手机」…，由后端写好，前端原样显示）。
    pub said: String,
}

/// `terminal-take-input` · `terminal-release-input` 的响应：该行当前的输入持有者字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct InputNow {
    pub input: TermInput,
}

/// `terminal-end` 的响应：已结束的终端（列表中的句柄）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TerminalEnded {
    pub terminal: String,
}

/// 列表一行中运行的会话。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TermSession {
    /// 会话 id。
    pub sid: String,
    /// agent 类型（未标注时省略）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub agent: Option<crate::AgentKind>,
}

/// 该终端由谁启动。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct StartedBy {
    /// 会话上的 `@ccm_client`（未声明时为 `null`）。
    pub client: Option<String>,
    /// 该调用方是否通过身份校验（与 `can.input` 是否为 `true` 是同一个判定；结束还要看 `can.end`）。
    pub mine: bool,
}

/// 连接到终端的一个客户端。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Attached {
    /// 客户端种类（`terminal-window`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "\"terminal-window\""))]
    pub kind: String,
    /// 连接时刻（秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub since: u64,
}

/// 列表一行的当前状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum TermState {
    /// 有会话，agent 仍在前台。
    Running,
    /// 该窗格没有会话。
    Idle,
    /// 有会话，agent 已不在前台（程序已退出）。
    ProgramExited,
}

/// 该调用方能对这一行执行的操作。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TerminalCan {
    /// 能否发送文字 / 按键。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(type = "true | { no: \"not_yours\" | \"not_managed\", said: string }")
    )]
    pub input: Ability,
    /// 能否结束。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(
            type = "true | { no: \"not_yours\" | \"not_managed\" | \"other_windows\", said: string }"
        )
    )]
    pub end: Ability,
}

/// 能 ⇒ 线上为 `true`；不能 ⇒ `{no: 原因码, said: 显示说明}`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ability {
    Yes,
    No { no: Refused, said: String },
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum AbilityWire {
    Yes(bool),
    No { no: Refused, said: String },
}

impl Serialize for Ability {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Ability::Yes => AbilityWire::Yes(true),
            Ability::No { no, said } => AbilityWire::No {
                no: *no,
                said: said.clone(),
            },
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Ability {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match AbilityWire::deserialize(d)? {
            AbilityWire::Yes(true) => Ok(Ability::Yes),
            AbilityWire::Yes(false) => Err(serde::de::Error::custom(
                "an ability is `true` or `{no, said}`, never `false`",
            )),
            AbilityWire::No { no, said } => Ok(Ability::No { no, said }),
        }
    }
}
/// `terminal-preview` 的响应（终端实时预览的每一帧也使用它）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Preview {
    /// 该屏的指纹（16 位十六进制）：内容一变就变，发送文字时带回。
    pub screen: String,
    /// 列数。
    pub cols: u32,
    /// 行数。
    pub rows: u32,
    /// 光标。
    pub cursor: Cursor,
    /// 自上而下的行（回溯的历史行在最前）。
    pub lines: Vec<ScreenLine>,
    /// 实际回溯返回的行数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub scrollback_lines: usize,
    /// 请求的行数超过上限，已截断到上限。
    pub capped: bool,
    /// 抓屏时刻，按查看端时区（请求的 `tz`）写成 `HH:MM:SS`（界面原样显示、不换算）。
    pub captured_at_text: String,
}

/// 光标。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Cursor {
    /// 列。
    pub x: u32,
    /// 行。
    pub y: u32,
    /// 可见。
    pub visible: bool,
}

/// 一屏里的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ScreenLine {
    /// 该行文字。
    pub text: String,
    /// 着色段（默认样式不输出段）；`color: false` 时不返回。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub spans: Option<Vec<Span>>,
}

/// 一段着色：按字符列计（含 `from`、不含 `to`）；属性只在开启时输出。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Span {
    /// 起始列（含）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: usize,
    /// 结束列（不含）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub to: usize,
    /// 前景：16 色名（`red` · `bright-red` …）或 `#rrggbb`。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub fg: Option<String>,
    /// 背景：同 `fg`。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub bg: Option<String>,
    /// 粗体。
    #[serde(default, skip_serializing_if = "is_off")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub bold: bool,
    /// 暗淡。
    #[serde(default, skip_serializing_if = "is_off")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub dim: bool,
    /// 斜体。
    #[serde(default, skip_serializing_if = "is_off")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub italic: bool,
    /// 下划线。
    #[serde(default, skip_serializing_if = "is_off")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub underline: bool,
    /// 反色显示。
    #[serde(default, skip_serializing_if = "is_off")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "true"))]
    pub inverse: bool,
}

fn is_off(b: &bool) -> bool {
    !*b
}

/// 本次实际使用的账号（响应中的 `account`；账号 0 / 未指定时为 `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct LaunchedAccount {
    pub name: String,
    pub config_dir: String,
    /// 该机器模型偏好表中这个账号对应的条目（没有时为 `null`）。
    pub model: Option<String>,
}

/// 新会话是否进入标签页：`ccm --tab` · 别名中的 `tab` · 该机器偏好 `childTab` / `bgTab` 都取这两个值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub enum Tab {
    Show,
    Hide,
}

/// 恢复会话且未指定运行位置时，该机器采用的位置（该机器偏好 `resumeWhere`）：托管 · tmux · 沿用该会话启动时的方式（无记录时为托管）。默认值只定义在后端偏好中。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub enum ResumeWhere {
    Managed,
    Tmux,
    AsStarted,
}

/// 单个会话的设置（历史注解 `hide`）：`on` 隐藏 · `off` 不隐藏（缺省时按规则）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub enum Hide {
    On,
    Off,
}

/// 该机器偏好中的两个字段（`prefs.json` 的 `childTab` · `bgTab`）：子会话 · 分叉会话是否进入标签页。默认值只定义在这里（[`Rules::default`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Rules {
    pub child_tab: Tab,
    pub bg_tab: Tab,
}

impl Default for Rules {
    /// 默认：子会话隐藏 · 分叉会话显示。
    fn default() -> Self {
        Rules {
            child_tab: Tab::Hide,
            bg_tab: Tab::Show,
        }
    }
}

/// 启动会话时的 `--tab` 字段：取值 ＋ 设置它的别名（命令行直接给出时没有）。后端的启动记录按它记录，隐藏判定读取它；
/// 该机器的列表（`history-list` 的 `raw`）每行都带它。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct LaunchTab {
    pub tab: Tab,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub alias: Option<String>,
}

/// 一条会话不占标签页、不进入历史默认列表的原因（判定只在后端 `history/session_hidden.rs`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub enum HiddenBy {
    /// 单独设为「隐藏」（注解 `hide: on`）。
    #[serde(rename = "self")]
    Own,
    /// 启动它的别名写了 `tab = "hide"`。
    Alias,
    /// 启动它的命令行直接给了 `--tab hide`（未经别名）。
    Launch,
    /// 一次性会话（处理完一次提问即退出，`claude -p` 一类）。
    Once,
    /// 它由其他会话启动，且该机器偏好「子会话」为隐藏。
    Child,
    /// 分叉会话，且该机器偏好「分叉会话」为隐藏。
    Bg,
}

/// 该字段：`session_added` · `history-list` 每一行 · `sessions-needs` 每一行 · 主题 `session_hidden` 的 `body` 都使用它。
/// 不隐藏时为 `null`（列表 · 需手动 · 会话事实中该字段始终存在；`session_added` 帧中不出现）。主题 `body` 为 `{hidden}`。`said` 是悬停提示中的说明（由后端拼好）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Hidden {
    pub by: HiddenBy,
    pub said: String,
}

/// `session-open` 的结果去向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Landed {
    /// 新建了一个 tmux 会话并在其中启动完成（后台）。
    Started,
    /// 在挂着它的空 tmux 会话中原地启动。
    InPlace,
    /// 已在运行，未另行启动。
    Running,
    /// 该 tmux 会话中只剩空 shell（附加 · 打开 shell 这两种方式）。
    Idle,
    /// 未启动：打开终端运行 `line`（启动会话的命令行 · 进入目录的命令行）。
    Window,
}

/// `session-open` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Opened {
    /// 结果去向：`started` · `in_place` · `running` · `idle` · `window`。
    pub landed: Landed,
    /// 所在的终端（tmux 会话名 · 托管终端的句柄；`window` 时为 `null`）。
    pub session: Option<String>,
    /// 附加到的终端（由该机器按宿主写好：「tmux 会话「名」」·「托管终端「名」」）；不在终端中时省略。前端原样显示、不按宿主选择文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<crate::cells::Words>,
    /// 要在终端中运行的命令行（由该机器渲染好）：`window` 时为启动会话的命令行（不运行就不会启动）或进入目录的命令行；其余情况为附加到该 tmux 会话的命令行。
    pub line: Option<String>,
    /// 恢复 / 附加时为该会话；新建时为预先确定的 sid（该 agent 类型不支持预先指定时为 `null`）。
    pub sid: Option<String>,
    /// 启动的 agent 类型（附加时不启动 agent，为 `null`）。
    pub agent: Option<crate::AgentKind>,
    /// 启动目录（`~` 已按该机器的家目录展开；打开窗口时的起始目录、识别报到都使用它；附加到已有 shell 时为 `null`）。
    pub cwd: Option<String>,
    /// 实际使用的账号（账号 0 / 未指定 / 未另行启动时为 `null`）。
    pub account: Option<LaunchedAccount>,
    /// 该机器附带的说明（例如匹配到多个运行中的会话、附加了第一个）；没有时为 `null`。
    pub note: Option<String>,
    /// 第一句消息的发送结果（同 `terminal-input` 的响应）；未提供第一句时为 `null`。第一句作为启动参数传给 agent 时，启动成功即视为已送达（启动失败则整条命令失败，不会到这里）。
    pub prompt: Option<Sent>,
    /// 启动了 agent（或打开窗口运行命令行即启动）时为等待其报到的请求（`session-arrive` 的请求参数，原样传回）；未启动时为 `null`。
    pub arrival: Option<ArriveAsk>,
}

/// `session-arrive` 的请求参数（`session-open` 响应中的该字段，原样传回）：等待刚启动的会话在该机器上报到。
/// 等待时长 ＝ 请求信封的期限（减去余量）；期限内未报到时为 `missed`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct ArriveAsk {
    /// 用于识别它的字段。
    pub by: ArriveBy,
    /// 启动前该机器的报到序号：只识别此后的报到。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub since: u64,
    /// 启动所在的终端（tmux 会话名 · 托管终端的句柄；未报到时抓取该屏作为原始输出）；打开窗口启动的为 `null`。
    pub session: Option<String>,
    /// `session` 终端所在的宿主类型（启动会话时确定）；打开窗口启动的为 `null`。
    pub host: Option<crate::frame::TerminalHost>,
}

/// 识别报到：按 sid（恢复 · 预先确定 sid 的新建）· 按目录（此后第一个在该目录中报到的）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArriveBy {
    Sid { sid: crate::Sid },
    Cwd { cwd: String },
}

/// `session-arrive` 的响应：已报到（该 sid）· 期限内未见报到（标题 · 说明 · 画面末几行 ＋ 启动所在的终端仍在时附带其句柄）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArriveEnd {
    Arrived {
        sid: String,
    },
    Missed {
        /// 标题（一行）。
        title: String,
        /// 等待时长 · 终端状态（一行）。
        said: String,
        /// 该终端画面的末几行（原样，多行）；画面为空 · 终端不在 · 无法读取 · 打开窗口启动的为 `null`。
        words: Option<String>,
        /// 启动所在的终端当前仍在时为它在终端列表中的句柄；不在 · 无法读取 · 打开窗口启动的为 `null`。
        terminal: Option<String>,
        /// 可执行的操作（占位页据此显示［接上终端］，不自行判定）。
        can: ArriveCan,
        /// 机器标识（同会话视图 `SessionFace.machine` 字段、同一值域）：响应的机器不填写；本机后端转发其他机器的响应时填入该机器的名字。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        machine: Option<String>,
    },
}

/// 未报到时可执行的操作：`attach` ＝ 另开一个终端窗口附加到启动所在的终端（同会话视图 `can.attach`）——该终端仍在时可用；
/// 不在 · 无法读取 · 打开窗口启动的不可用，`why` 即该 `said` 说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct ArriveCan {
    pub attach: crate::frame::Allow,
}

/// 运行位置：cc-monitor 托管的终端（关闭终端不中断、可预览、可接管输入）· 该机器的 tmux（关闭终端不中断）· 直接运行（打开一个终端直接运行，关闭即停止）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "lowercase")]
pub enum Launch {
    Managed,
    Tmux,
    Direct,
}

/// `session-open-facts` 的响应。
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct OpenFacts {
    /// 该机器最近使用过的工作目录（取自各 agent 的记录，新的在前、同一目录只出现一次、最多 8 个）。
    pub recent: Vec<RecentDir>,
    /// 该机器支持的运行位置（`run` 字段的可选值，按 `Launch` 的顺序；只有 `direct` 时只能打开终端窗口）。
    pub hosts: Vec<Launch>,
    /// 新建对话框默认的「运行于」：同 `session-open {what: new}` 未给 `run` 时采用的方式（能托管就托管；分叉的源会话在 tmux 中时用 tmux）。
    pub run: Launch,
    /// 该机器可启动的 agent 类型（注册表中由本产品启动、默认启动器在该机器 `PATH` 中可找到的；按注册表顺序），各带名称与可选的模型 · 权限模式。
    pub agents: Vec<AgentFacts>,
    /// 未给 `forkOf` 时为 `null`。
    pub fork: Option<ForkFacts>,
}

/// 最近用过的一个工作目录。
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct RecentDir {
    /// 工作目录。
    pub cwd: String,
    /// 该机器按自己的家目录写好的显示格式（`~/…`），两端原样显示。
    pub shown: String,
    /// 同一时刻按请求的 `tz` 写成的显示文字（当天 `HH:MM` · 当年 `MM-DD HH:MM` · 其他年份带年份）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub last_text: String,
}

/// 该机器可启动的一种 agent。
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct AgentFacts {
    /// 线上的 kind（传回 `session-open {what: new}` 的 `agent` 字段）。
    pub kind: String,
    /// 该 agent 的显示名称。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: String,
    /// 启动会话可选的模型（不选则使用该 agent 自己的默认值）；该 agent 未声明时为空。
    pub models: Vec<AgentPick>,
    /// 切换模型抽屉的第一项「默认」：会话打开时向 `session-model` 传这个值，即恢复该 agent 自己的默认模型（启动会话时不传它，不选即默认）；
    /// 该 agent 未声明时为 `null`。
    pub model_default: Option<AgentPick>,
    /// 抽屉底部的一行：切换模型的副作用（该 agent 自身的行为，例如同时修改该账号之后新会话的默认值）；没有时为 `null`。
    pub model_note: Option<String>,
    /// 启动会话可选的权限模式（不提供跳过批准的模式）；该 agent 没有时为空。
    pub permission_modes: Vec<AgentPick>,
}

/// 一个可选值：传回的原值 ＋ 显示文字。
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct AgentPick {
    /// 原值（`session-open` 的 `model` / `permissionMode` 接受的就是它）。
    pub value: String,
    /// 显示文字。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: String,
    /// 该模型可选的推理强度：原值（`session-model` 的 `effort` 接受其中之一）＋ 后端写好的文字，按该 agent 给出的顺序；
    /// 缺省 · 为空时该模型不提供推理强度选择（非模型的几项也不带）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<AgentPick>>"))]
    pub efforts: Vec<AgentPick>,
    /// 不选推理强度时该 agent 使用的强度（`efforts` 中一项的原值）；该 agent 未说明时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub default_effort: Option<String>,
}

/// 分叉源会话的几个字段。
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct ForkFacts {
    /// 源会话的 agent 类型（无法确定时为空串）。
    pub agent: crate::AgentKind,
    /// 启动分叉会话所需的三个字段（同 `session-fork` 的 `launch`）。
    pub launch: ForkLaunch,
    /// `at` 那条消息所在的轮次（未给 / 无法确定时为 `null`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub turn: Option<u64>,
    /// 该轮那句消息按查看端时区（请求的 `tz`）写成的 `HH:MM`（无法确定时为 `null`）。
    pub start_text: Option<String>,
    /// 对话框顶部的说明：「分叉自「{源会话的标题}」 · 轮次 n · 钟面」；无法确定轮次时只显示「分叉自「{标题}」」。标题按该机器的规则取（改过的名称优先于记录中的标题），前端原样显示。
    pub from_text: String,
}

/// 「已知」字段的来源：会话记录 · 源会话的进程 · 终端列表。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ForkWhence", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum ForkWhence {
    Record,
    Process,
    TerminalList,
}

/// 「未知」字段的原因：源会话已退出 · 记录中没有工作目录 · 进程存活但无法确定账号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ForkWhy", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum ForkWhy {
    Exited,
    NoCwd,
    LiveNoAccount,
}

/// 一个字段：已知（值 ＋ 来源）或未知（原因）。线上为 `{kind:"known", value, from}` · `{kind:"unknown", why}`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ForkSlot", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ForkSlot<T> {
    Known { value: T, from: ForkWhence },
    Unknown { why: ForkWhy },
}

/// 源会话所在的终端：某个终端（句柄）· 不在任何终端中。线上同会话容器的该字段：`{host:"tmux", terminal}` · `{host:"none"}`
/// （两个 `host` 取值与 `wire::TerminalHost::as_wire` · `HOST_NONE` 相同，由判据固定）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ForkTerminal", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "host", rename_all = "lowercase")]
pub enum ForkTerminal {
    Tmux { terminal: String },
    None,
}

/// 三个字段的推断结果（线上 `session-fork` 响应的 `launch`，`session-open-facts` 的 `fork.launch` 格式相同）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ForkLaunch", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ForkLaunch {
    pub cwd: ForkSlot<String>,
    /// 值 `null` ＝ 账号 0，字符串 ＝ 账号名。
    pub account: ForkSlot<Option<String>>,
    pub terminal: ForkSlot<ForkTerminal>,
}

/// 切换模式的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "ModeSwitchResult", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum SwitchResult {
    /// 读回的就是目标模式。
    Done,
    /// 不确定是否切换成功（无法识别 · 不在循环中 · 按键后无变化 · 按键结果未知）。
    Unsure,
    /// 未按键（`why` 说明原因）。
    Refused,
    /// 该句已送达，但该 agent 切换后不写回读结果（只有切换模型这一种）：如实说明已发出，不说结果未知（`said` 是后端写好的说明）。
    Sent,
}

/// `session-model` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionModelReq {
    /// 会话 id。
    pub sid: crate::Sid,
    /// 目标模型（原值；必须是 `session-open-facts` 中该 agent `models` 里的一项）。
    pub model: String,
    /// 自报的前端（用于「哪个前端的会话」这一维判定，同 `terminal-input`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
    /// 推理强度（必须是该模型 `efforts` 中的一项）；不给时该 agent 使用自己的默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub effort: Option<String>,
}

/// `session-permission` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionPermissionReq {
    /// 会话 id。
    pub sid: crate::Sid,
    /// 目标权限模式（原值；必须是 `session-open-facts` 中该 agent `permissionModes` 里的一项）。
    pub mode: String,
    /// 自报的前端（用于「哪个前端的会话」这一维判定，同 `terminal-input`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}

/// `session-commands` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionCommandsReq {
    /// 会话 id。
    pub sid: crate::Sid,
}

/// `session-model` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ModelSwitched {
    /// 结果（与切换权限模式共用同一组取值）。
    pub result: SwitchResult,
    /// 读回的显示名（该 agent 写的原文，例如 `Opus 5.5 (1M context)`）；未读到时为 `null`。
    pub model: Option<String>,
    /// `refused` 的原因（同 `terminal-input`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<Refused>,
    /// 显示说明（已切换 · 未变化 · 结果未知 · 被拒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
}

/// `session-permission` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct ModeSwitched {
    /// 结果。
    pub result: SwitchResult,
    /// 最后读到的权限模式（原值）；未读取 · 无法识别时为 `null`。
    pub mode: Option<String>,
    /// 同一模式的显示文字（同会话事实 `permissionModeText`：`PermissionFace::text_of`）；未读到 · 该模式没有文字时为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub mode_text: Option<String>,
    /// `refused` 的原因（同 `terminal-input`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<Refused>,
    /// `unsure` · `refused` 时的显示说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
}

/// `session-commands` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct SessionCommands {
    /// 内置命令在前，其后是本项目级、用户级（各按名称排序）。
    pub commands: Vec<SessionCommand>,
    /// 本项目级在前，其后是用户级。
    pub skills: Vec<SessionSkill>,
    /// 该 agent 的 Skill 可在输入框中输入 `/名字` 调用（由该 agent 的适配层声明）时，补全列表中排在命令之后；不能时补全中不列出。
    pub skills_slash: bool,
    /// 无法读取的文件（每个文件一句说明；不使整条命令失败）。
    pub problems: Vec<String>,
    /// ［+］面板分隔线下的「压缩上下文」：发送到会话的那句消息（经 `session-queue-put` 投递到队列）；该 agent 没有时为 `null`（不显示该行）。
    pub compact: Option<SessionAct>,
    /// 同上，「清空会话」。
    pub clear: Option<SessionAct>,
    /// 该 agent 的 shell 前缀（agent 输入框为空时，以它开头的输入作为 shell 命令运行）；没有时不带该字段。
    /// 读取方是对端后端（`compose-hint` 据此判断 shell 模式）；界面与手机都不读取。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub shell_prefix: Option<String>,
}

/// `compose-hint` 的请求参数：输入框当前的文字与光标（查询本机后端；该会话的命令表由本机后端按（机器, 会话）缓存，`fresh` 时才重新拉取）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComposeHintReq {
    /// 会话所在的机器（本机为 `<local>`）。
    pub machine: crate::Machine,
    pub sid: crate::Sid,
    /// 输入框中当前的文字。
    pub text: String,
    /// 光标位于第几个字符（UTF-16 单元，同输入框的 `selectionStart`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub cursor: u32,
    /// 列表刚打开：重新拉取一次该机器的 `session-commands`（此后每输入一个字符只用缓存）。
    #[serde(default)]
    pub fresh: bool,
}

/// `compose-hint` 的响应：输入框上方补全列表的当前内容。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ComposeHint {
    /// 文字处于补全形态（第一个字符是 `/`、光标仍在第一个词中）时显示列表；否则收起。
    pub open: bool,
    /// 排好序的各行（名称以输入文字开头的在前，名称或简介中包含它的在后，各自保持该机器原有的顺序）。
    pub rows: Vec<ComposeRow>,
    /// 列表为空时的说明（没有匹配的命令 · 该机器读不出命令表时由该机器给出的说明）；有行时为 `null`。
    pub said: Option<String>,
    /// 文字以该会话 agent 的 shell 前缀开头时为 shell 模式（列表收起）；否则不带该字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub shell: Option<ShellMode>,
}

/// 输入框的 shell 模式：该 agent 的前缀 · 输入框左侧标记的文字 · 输入框占位文字（带会话所在机器的名称）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ShellMode {
    /// 该 agent 的前缀（输入框中去掉它、提交时补回）。
    pub prefix: String,
    /// 输入框左侧标记的文字。
    pub mark: String,
    /// 输入框的占位文字。
    pub hint: String,
}

/// 补全列表的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ComposeRow {
    /// 命令名（不带 `/`）。
    pub name: String,
    /// 简介；未填写时为 `null`。
    pub text: Option<String>,
    /// 行尾的几个标签（「带参数」「先确认」，同 `session-commands` 中对应字段的文字）。
    pub marks: Vec<String>,
    /// 名称中匹配到的那一段 `[起, 止)`（UTF-16 单元）；只在简介中匹配到时为 `null`。
    pub hit: Option<[u32; 2]>,
    /// 选中这一行时填入输入框的文字（`/name `）。
    pub fill: String,
    /// 在这一行上按 Enter 时的操作。
    pub enter: ComposeEnter,
}

/// 在补全列表的一行上按 Enter：只填入（需要跟参数）· 填入后直接发送 · 先确认再发送。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum ComposeEnter {
    Fill,
    Send,
    Confirm,
}

/// ［+］面板分隔线下的一个一次性操作。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionAct {
    /// 经 `session-queue-put` 投递到会话的那句消息（由该 agent 声明）。
    pub say: String,
    /// 发送前先确认（清空会话为是；压缩为否）。
    pub confirm: bool,
}

/// 一条斜杠命令。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct SessionCommand {
    /// 命令名（不带 `/`；界面填入输入框的是 `/name `）。
    pub name: String,
    /// 简介；文件中未填写时为 `null`。
    pub text: Option<String>,
    /// 定义位置。
    pub scope: CommandScope,
    /// 同一字段的显示文字。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub scope_text: String,
    /// 发送前先确认。
    pub confirm: bool,
    /// 需要跟参数（填入后停住等待补全）时该字段的文字（「带参数」）；不需要时为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub needs_args_text: Option<String>,
    /// `confirm` 为真时该字段的文字（「先确认」）；为假时为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null"))]
    pub confirm_text: Option<String>,
}

/// 命令的定义位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum CommandScope {
    /// agent 内置。
    Builtin,
    /// 本项目（`<项目>/.claude/commands`）。
    Project,
    /// 这条会话所用账号的配置目录中。
    User,
}

/// 一个 Skill。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionSkill {
    /// 名称。
    pub name: String,
    /// 简介；未填写时为 `null`。
    pub text: Option<String>,
    /// 点击时发送到会话的消息（由后端写好，经 `session-queue-put` 投递到队列）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub say: String,
}

/// 尾段扫描的结果：可计行总数 · 尾段起始行号 · 两段的字节边界。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct TailPlan {
    /// 可计行总数（`line_counts` 口径）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total: u64,
    /// 尾段第一行的行号。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub tail_from: u64,
    /// 尾段第一行的字节起点（＝ 头段的字节终点）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub split_at: u64,
    /// 最后一个完整行（以 `\n` 结尾）之后的字节位置；torn 残尾不属于任何一段。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub end: u64,
}

/// 客户端本地的读取进度：上一次 `history-tail` 返回的 `held`，此后实时行连续接上时推进 `next` · `next_byte`；下一次原样传回。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct Held {
    /// 该记录的路径（路径变化时无法续读）。
    pub path: String,
    /// 客户端缺少的第一行的行号。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub next: u64,
    /// 第 `next` 行的起始字节。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub next_byte: u64,
    /// 后端自用的校验标记（当时文件最后一行的位置与摘要）：客户端只存储、原样传回，不解析。空串 ＝ 当时文件中一行都没有。
    pub mark: String,
}

/// 本次的衔接方式（`history-tail.how`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum TailHow {
    /// 未提供 `held` · 路径已变化：正文是尾段（从第 `tail_from` 行起）。
    Tail,
    /// 可以续读：正文从传入的 `held.next` 那一行起。
    Resume,
    /// 可以续读，但缺少的行比请求的尾段（`n`）还多：这一段不读取，正文为空；客户端从 `total` 起继续，缺少的部分按需自行获取。
    Handoff,
    /// 文件比传入的 `held` 短：本地副本作废，正文是尾段。
    Truncated,
    /// 传入标记对应的那一行已不是原来那一行（文件被改写 · 被替换）：本地副本作废，正文是尾段。
    Rewritten,
}

/// `history-tail` 的请求参数：要最新几行 ＋ 本地副本（上一次返回的 `held`，此后经实时行推进）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct HistoryTailReq {
    /// jsonl 路径（围栏同 `history-read`）。
    pub path: String,
    /// 要最新几行（也是「缺少的行比这更多就不读取那一段」的阈值）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub n: u64,
    /// 上一次返回的 `held`（缺省表示本地没有任何记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub held: Option<Held>,
}

/// `history-tail` 的响应：尾段结构 ＋ 本次的衔接方式 ＋ 该段（`[起点, end)`）的第一页正文 ＋ 读完之后要保存的 `held`。
/// 一页放不下的部分从 `next` 起继续用 `history-read` 分页读取。
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, concrete(R = crate::sessions::record::Record), bound = "", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryTail<R = serde_json::Value> {
    /// 尾段结构。
    #[serde(flatten)]
    pub plan: TailPlan,
    /// 衔接方式。
    pub how: TailHow,
    /// 本地副本作废的两种情况（变短 · 被改写）的说明（界面原样显示）；其他衔接方式省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub said: Option<crate::cells::Words>,
    /// `rows` 第一行的行号（续读时为传入的 `held.next`；`handoff` 时为 `total`；其余为 `tail_from`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    /// 第一页中每个可计行一项（同 `history-read.rows[]`）。
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(as = "Vec<crate::sessions::record::ReadRow<crate::sessions::record::Record>>")
    )]
    pub rows: Vec<crate::sessions::record::ReadRow<R>>,
    /// 下一页的起点（同 `history-read.next`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub next: u64,
    /// 该段已读完。
    pub eof: bool,
    /// 读到 `end` 之后要保存的 `held`（下一次原样传回）。
    pub held: Held,
}

/// `session-window` 的请求参数：这条会话在本机的哪个窗口中（点击 ↗ 时桌面端向本机后端查询一次）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionWindowReq {
    /// 会话所在的机器（本机为 `<local>`）。
    pub machine: crate::Machine,
    /// 会话 id。
    pub sid: crate::Sid,
}

/// 进程链的一级（自下而上：持有该连接 / 显示该会话的进程在前）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct ChainLink {
    /// 进程号。
    pub pid: u32,
    /// 进程名。
    pub name: String,
    /// 启动时刻（系统原始值；无法获取时为 0）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub start: u64,
}

/// `session-window` 的响应：显示它的终端所带的窗口标签 · 向上的进程链，或渲染好的说明（为什么没有进程链）；
/// 另附桌面端窗口定位失败时每种结果码对应的说明（`missed`），桌面端按自己的结果码选取一条、不自行写文字。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionWindow {
    /// 显示它的终端所带的窗口标签（`<shell 进程号>-<起始时刻>`），最近活动的在前；没有时为空。
    pub labels: Vec<String>,
    /// 本机上显示它的终端进程向上的进程链（自下而上）；为空当且仅当有 `face`。
    pub chain: Vec<ChainLink>,
    /// 进程链为空的原因：渲染好的说明（桌面端按标签也找不到窗口时显示它）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub face: Option<crate::front::FrontFace>,
    /// 桌面端窗口定位失败的每种结果码对应的说明（每个错误码恰好一条）。
    pub missed: Vec<crate::front::MissedFace>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 能力字段：`true` 表示可以；`{no, said}` 表示不可以；`false` 不是合法取值。
    #[test]
    fn ability_is_true_or_a_reason() {
        let yes: Ability = serde_json::from_value(serde_json::json!(true)).unwrap();
        assert_eq!(yes, Ability::Yes);
        let no: Ability =
            serde_json::from_value(serde_json::json!({"no": "not_managed", "said": "x"})).unwrap();
        assert_eq!(
            serde_json::to_value(&no).unwrap(),
            serde_json::json!({"no": "not_managed", "said": "x"})
        );
        assert!(serde_json::from_value::<Ability>(serde_json::json!(false)).is_err());
    }
}
