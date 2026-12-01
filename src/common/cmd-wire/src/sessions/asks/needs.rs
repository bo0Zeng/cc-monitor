//! 「需手动」类命令的线上格式（`sessions-needs` 的响应 · 会话外的项与它的处理入口 `login-start` 请求参数 · 会话视图 `needs` 的结果 · 挂起的待处理请求 `needs.ask`）——
//! 两端共用同一份定义：后端按这里的类型写入（判定与文字生成在后端 `observe::recognize::facts` · `agents::asks`），手机内嵌的 Rust 核心按这里的类型解码。

use crate::cells::{Tone, Words};
use serde::{Deserialize, Serialize};

/// `sessions-needs` 的响应：该机器上每一项需手动处理的事（等待中的会话 · 计划中需查看的节点 · 会话外的项），由该机器排好序（`rank` 小的在前）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsList {
    /// 依次为：当前存活、该机器报告正在等待用户的会话 · 计划中需要用户查看的节点 · 会话外的项（需登录的账号 · MCP · 权限过宽的本产品密钥文件）；一项都没有时为空。
    pub items: Vec<NeedsItem>,
    /// 上一条请求已结束的会话（每个会话只保留最近一次，该会话再挂上一条请求时即清除），按会话 id 排序。
    pub ended: Vec<AskEndRow>,
    /// 会话外的部分无法读取（账号库列表存在但无法解析）时为说明；此时不列出该部分（空列表看起来像「没有事项」）。可以读取时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub manual_unreadable: Option<Words>,
    /// 该机器生成这份响应的时刻（该机器的时钟，毫秒）：会话项的已等待时长据此与 `needs.sinceMs` 计算。无法确定时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub sent_at: Option<u64>,
}

/// 需手动处理的一项（`sessions-needs` 中的一项）。`rank` 是处理顺序（小的先处理，合并多台机器时也只按它排序）：会话按 `needs.rank`，计划节点 · 会话外项各占会话之后的一个级别。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum NeedsItem {
    /// 一条等待用户的会话。
    Session {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        rank: u64,
        /// 该行实时走动的说明（[`NeedsClock`]）；不知道从何时开始等待（`needs.sinceMs` 为 `null`）时省略，前端原样显示 `needs.text`。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        clock: Option<NeedsClock>,
        session: NeedsRow,
    },
    /// 计划中需要用户查看的一项：哪个工作区 · 哪个分片 · 对应哪个节点（没有可对应的节点：顶层块没有根节点 · 未通过的项不属于任何权力范围时省略，进入该分片的大纲）。
    Plan {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        rank: u64,
        workspace: String,
        slice: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        cell: Option<NeedsCell>,
    },
    /// 会话外的一项（需登录的账号 · MCP · 权限过宽的本产品密钥文件）。
    Manual {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        rank: u64,
        manual: ManualItem,
    },
}

/// 等待中会话那一行**实时走动的说明**（已写好的文字，`{dur}` 是已等待时长的占位符）：已等待时长只有一种算法 ——（该机器生成响应的时刻 `sentAt` − `needs.sinceMs`）
/// ＋ 本机收到这份响应后经过的时间（相减的两个时刻都在该机器的时钟上）；前端把它当作起点为「收到时刻 −（`sentAt` − `sinceMs`）」的走动时钟，交给各自填时钟的读取接口。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsClock {
    /// 状态说明（「等批准 · {dur}」，种类字段是 `needs.text`）：桌面需手动浮层 · 手机需手动屏的那一行。
    pub text: Words,
    /// 固定条第一行（「等批准 · Bash · {dur}」，种类字段是 `needs.head`）。
    pub head: Words,
}

/// 计划项对应的节点：编号（计划页据此选中）· 后端写好的「编号 标题」（行上原样显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsCell {
    pub id: String,
    pub label: String,
}

/// 一项需手动的处理方式：调用哪条命令、传什么请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct ManualFix {
    pub command: String,
    pub args: LoginStartReq,
}

/// 会话外的一项需手动处理的事（每一项带写好的说明）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum ManualItem {
    /// 一个订阅账号尚未登录（`fix` ＝ 在 app 中登录：`login-start`）。
    AccountLogin {
        agent: crate::AgentKind,
        account: String,
        said: String,
        fix: ManualFix,
    },
    /// 一个 MCP 服务器需要登录（该 agent 最近一次连接它时记录的、仍在有效期内）。`fix` ＝ 在 app 中登录：`login-start {kind: mcp}`；
    /// 该 agent 不支持在 app 中登录 MCP 时为 `null`（只能在会话中登录），此时 `why` 说明为什么没有处理入口。
    McpLogin {
        /// 所属账号；未设置账号的那一份为 `null`。
        account: Option<String>,
        server: String,
        scope: String,
        said: String,
        fix: Option<ManualFix>,
        /// `fix` 为 `null` 时必有：为什么没有处理入口（写好的说明）；有 `fix` 时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        why: Option<String>,
    },
    /// 账号表中一个账号写了注册表中不存在的 agent 类型（`agent` ＝ 账号表原样）：无法识别该账号属于哪种 agent，无法启动、也无法登录。
    /// 没有后端命令可以修复（`fix` 始终为 `null`）：界面点击后跳到设置中该账号（锚点按 `agent` ＋ `account`），修改账号表中该字段或删除账号；
    /// 按钮上的文字（`go`）由后端写好。
    AccountNoAgent {
        agent: String,
        account: String,
        said: String,
        go: String,
        fix: Option<ManualFix>,
    },
    /// 一份本产品的密钥文件（API key 凭据文件 · 中继密钥文件）权限过宽 / 无法检查：`said` ＝ 哪份 ＋ 路径 ＋ 过宽之处；
    /// app 中没有处理入口（`fix` 始终为 `null`），`why` ＝ 如何手动修复（无法检查那一种的 `said` 中已说明需手动确认时省略）。权限改好后，下次查询就不再列出。
    SecretFile {
        said: String,
        fix: Option<ManualFix>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        why: Option<String>,
    },
    /// 一份本产品的状态文件（本机偏好）格式比当前后端支持的还旧：读取接口视为不存在、使用默认值。`said` ＝ 哪份 ＋ 磁盘上的版本 ＋ 当前后端支持的版本；
    /// app 中没有处理入口（`fix` 始终为 `null`），`why` ＝ 处理方法与下次写入时原文的保留位置。重写为当前版本（修改一次设置）或删除后，下次查询就不再列出。
    OwnFile {
        said: String,
        fix: Option<ManualFix>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        why: Option<String>,
    },
}

/// `login-start` 的请求参数：登录目标（同一目标新建一份即替换旧的；`login-finish` 成功时原样传回）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum LoginStartReq {
    /// 一个账号：账号库中的哪个账号（账号 0 是 `0`）。agent 类型由后端按账号表中该账号的对应字段识别，界面不传；
    /// 传了 agent 类型（`agent`）但与账号表不符时返回 `bad_args`，不据此启动登录。
    Account {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        agent: Option<crate::AgentKind>,
        account: String,
    },
    /// 一个账号中的一个 MCP 服务器：agent 类型 · 账号（未设置账号时为 `null`：该 agent 的默认配置目录）· 服务器名（`mcp-read` 中的条目）·
    /// 该配置所属的项目目录（项目级 · 本地级需要；用户级为 `null`）。
    Mcp {
        agent: crate::AgentKind,
        account: Option<String>,
        server: String,
        project_dir: Option<String>,
    },
}

/// `sessions-needs-merge` 的响应（多台合并与分列只在 `face_core::needs::merge_needs`，本机后端与手机核心共用同一份）：各机器上等待用户的每一项分为两列——
/// 待处理请求（界面可处理的会话）· 需手动（界面无法处理的会话 · 计划中需查看的节点 · 会话外的项），各自先处理的在前、各带数量 · 标题说明 · 数量是否精确；
/// 会话外部分无法读取的机器（各带说明，这些机器的会话外项此时不在需手动列中）；未查询到的机器（不计入，各带说明）。
/// 标题说明 · 窗口标题 · 数量是否精确都在合并时写好，前端原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsMerged {
    /// 待处理请求：挂起、当前可以在界面中处理的会话（有 `needs.ask`）。标题说明：精确时为「待处理请求 n」，不精确时为「待处理请求」。
    pub asks: NeedsColumn,
    /// 需手动：界面无法处理的会话 · 计划中需查看的节点 · 会话外的项。标题说明：精确时为「需手动 n」，不精确时为「需手动」。
    pub manual: NeedsColumn,
    pub unreadable: Vec<NeedsUnreadable>,
    pub down: Vec<NeedsDown>,
    /// 已响应的各机器的 `ended` 条目（上一条请求如何结束），附带机器：聊天屏的该区块按本机对应条目显示。
    pub ended: Vec<NeedsEnded>,
    /// 窗口标题：非零的列为「cc-monitor · 待处理请求 n · 需手动 m」（待处理请求在前，为零的列不显示）；都为 0 时为「cc-monitor」。
    pub window_title: Words,
}

/// 合并后的一列：各项（先处理的在前）· 数量（各机器合计）· 标题说明 · 数量是否精确
/// （待处理请求：没有机器仍在读取或未查询到；需手动：另外要求没有机器的会话外部分无法读取）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsColumn {
    pub items: Vec<NeedsAt>,
    pub total: u32,
    pub head: Words,
    pub sure: bool,
}

/// 合并后的一条已结束请求：机器 · 原样条目（`sessions-needs.ended` 的一项）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsEnded {
    pub origin: crate::Machine,
    pub sid: String,
    pub end: AskEnd,
}

/// 未查询到的一台机器：机器 · 说明（无法连接 · 该机器后端守护进程未运行 · 该机器响应失败 …；说明中写出了机器名）· 可复制详情（没有时为空）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsDown {
    pub origin: crate::Machine,
    pub said: String,
    pub detail: String,
}

/// 合并后的一项：机器 · 原样条目 · 该机器生成它的时刻。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsAt {
    pub origin: crate::Machine,
    pub item: NeedsItem,
    /// 该机器生成这份响应的时刻（该机器的 `sessions-needs.sentAt`）；无法确定时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub sent_at: Option<u64>,
}

/// 会话外部分无法读取的一台机器：机器 · 该机器写的说明（长按 · 悬停查看）· 显示行（「<机器> · 需手动清单无法读取」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsUnreadable {
    pub origin: crate::Machine,
    pub said: Words,
    pub line: Words,
}

/// 一条会话上一条请求如何结束（由后端 `control::sessions::asks` 的记录写入，会话事实 `askEnd` 与 `sessions-needs.ended` 是同一份）：
/// `said` 是写好的说明（自动代答时为「{dur}无人答 · 已自动答：…」· 其他前端已处理时为「已有人答过」· 在终端处理或已关闭时为「已在终端答过或已关闭」）；
/// `stays` 表示请求消失后该行一直保留（切走再回来也在），只有自动代答那一种；其他情况只在正在显示的请求消失、且不是本端处理掉的那一刻显示。
/// 该会话下一次挂上请求时即被替换。`id` 是已结束的请求（同 `needs.ask.id`）：两端据此判断是否为正在显示的那一条，不比较说明文字。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AskEnd {
    pub id: String,
    pub said: Words,
    pub stays: bool,
}

/// 已结束的一条：会话 id ＋ 该字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AskEndRow {
    pub sid: String,
    pub end: AskEnd,
}

/// 一条会话的「无人回答时自动回答」字段（注解条目中的那一份，也是 `history-annotate` 的 `patch.autoAnswer`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AutoAnswer {
    /// 挂起的提问等待满几分钟仍无人回答时自动代答；补丁中给 0 ＝ 关闭（移除该字段）。
    pub after_min: u32,
    /// 自动代答的内容；缺省时使用后端的默认内容。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub say: Option<String>,
}

/// 「无人回答时自动回答」的一个可选档位（会话事实 `autoAnswerChoices` 的一项）：分钟数 ＋ 写好的文字（`0` 时为「关」）。
/// 档位与文字只在后端 `control::sessions::asks::auto_choices` 一处写入；会话事实层只负责装入。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AutoChoice {
    pub min: u32,
    pub text: Words,
}

/// 一条等待用户的会话（`sessions-needs` 的会话项）：会话 id ＋ 它在等待什么（同会话视图 `needs` 的结果）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NeedsRow {
    pub sid: String,
    /// 会话的显示名称（同列表对应行的标题）。
    pub label: crate::cells::Words,
    pub needs: Needs,
    /// 隐藏字段（照常列在这里：隐藏不影响需手动）；不隐藏时为 `null`（该字段始终存在）。
    pub hidden: Option<crate::sessions::session::Hidden>,
}

/// 「需手动」的种类（需要用户做哪类事）。无法判定时为 `Unknown`（只说明在等待用户，不猜测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum NeedsKind {
    /// 批准一个工具调用（或别的批准框）。
    Approve,
    /// 回答一个问题 / 填写对方需要的输入。
    Answer,
    /// 批准计划。
    Plan,
    /// 允许沙箱中的命令联网。
    Network,
    /// 批准协作的另一个运行实例发来的请求。
    Worker,
    /// 确认它提出的会话目标。
    Goal,
    /// 在打开的对话框中选择一项。
    Choose,
    Unknown,
}

/// **需手动**的结果：种类 · 等待说明 · 开始等待的时刻。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "NeedsWire", into = "NeedsWire")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, as = "NeedsWire", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct Needs {
    pub kind: NeedsKind,
    pub tool: Option<String>,
    pub call: Option<String>,
    pub what: Option<String>,
    pub text: Words,
    pub head: Words,
    pub head_code: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub rank: u64,
    /// 到生成这份结果时已等待的时长（毫秒，在该机器的时钟上相减）：只用于处理顺序（`rank`），不经线上传输（读回的值为 `None`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub waited_ms: Option<u64>,
    /// 本次开始等待的时刻（该机器的时钟）：状态说明的走动起点 · 过程当前轮次的起点都读取它；线上字段为 `sinceMs`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub since_ms: Option<u64>,
    /// 处理方式：界面可处理 · 界面无法处理二选一（[`NeedsReply`]），无法构造出两个字段不一致的状态。
    pub reply: NeedsReply,
}

/// 一项需手动的处理方式（唯一判定在后端 `agents::asks::Asked::manual`）。线上展开为 `ask` · `askHead` · `askPage` · `manualText` 四个字段（[`NeedsWire`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeedsReply {
    /// 界面可处理：挂起的请求（选项非空）· 审批区块标题 · 逐题显示端的标题（只有提问那一种有）。
    Ask {
        ask: Ask,
        head: Words,
        page: Option<Words>,
    },
    /// 界面无法处理：写好的说明。
    Manual(Words),
}

/// 线上的 `needs`（字段与 [`Needs`] 一一对应，处理方式字段展开为四个）：只在写出 · 读回时使用，读回时经 [`Needs::try_from`] 检查四个字段是否一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
struct NeedsWire {
    pub kind: NeedsKind,
    /// 所等待的工具调用（工具名原样）；无法判定时为 `null`。
    pub tool: Option<String>,
    /// 该调用的 id（记录中 `tool_use` 的 `id`）：界面据此把过程中的那一步显示为等待批准（文案表 `rsTurns.proc.awaitApprove` 条目）；无法判定时为 `null`。
    pub call: Option<String>,
    /// 批准：该步的主参数（命令取能说明用意的那一段）；回答：问题原文第一行；计划 / 无法判定时为 `null`。
    pub what: Option<String>,
    /// 写好的文字（等批准 · 等回答 · 需手动），前端原样显示。
    pub text: Words,
    /// 固定条第一行（种类 ＋ 工具名：「等批准 · Bash」· 等批准 · 计划 · 等放行 · 联网 …，[`needs_head`]），前端原样显示；短格式字段是 `text`。
    pub head: Words,
    /// 固定条中的等宽部分（批准 · 回答 · 放行带该步的主参数 / 问题；其他种类不带）时为 `null`。
    pub head_code: Option<String>,
    /// 语气（始终为 `need`）。
    pub tone: Tone,
    /// 处理顺序（小的先处理，前端只按它排序）：危险等级在高位（最上层的对话框先处理，再按危险等级），同一等级中等待越久值越小，
    /// 不知道等待时长的排在该等级最后。计入的是生成这份结果时已等待的时长（在该机器的时钟上相减）；会话视图中的那一份按「不知道等待时长」的级别（视图固定不变）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub rank: u64,
    /// 本次开始等待的时刻（毫秒，**该机器的时钟**）：pidfile 报告在等待时为它的 `statusUpdatedAt`；只根据挂起的待处理请求补出时为挂上的时刻。没有起点时为 `null`。
    /// 固定值（视图与记录中是同一份，时钟走动不变）。前端的「已等待时长」＝（携带它的那份数据的 `sentAt` − 它）＋ 本机收到后经过的时间，不用本机时钟减它。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub since_ms: Option<u64>,
    /// 该请求的处理方式（挂起的待处理请求，`control::sessions::asks`）：选项文字 · 样式 · 分段 · 是否需附言都已写好；没有挂起的请求 · 挂起的请求界面无法处理（只在后端 `agents::asks::Asked::manual` 一处判定，阻塞终端的那一种）时为 `null`，说明在 `manualText`。
    pub ask: Option<Ask>,
    /// `ask` 为 `null` 时写好的说明（界面无法处理：「只能在终端里答」· 挂起的请求需在终端中处理时为「在终端中处理。」· 界面审批通道未接通的原因）；有 `ask` 时为 `null`。
    /// **不变式**：`ask` 为 `null` ⇔ 该字段有文字；有 `ask` 时它的选项非空。两个字段只经 [`Needs::answer_with`] · [`Needs::manual`] 一起修改。
    pub manual_text: Option<Words>,
    /// 审批区块的标题：有 `ask` 时为 `head`，提问那一种再带题数（「{head} · n 题」）；没有 `ask` 时省略。前端原样显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ask_head: Option<Words>,
    /// 逐题显示端（手机抽屉）的标题：提问那一种为「{head} · {i}/n」，总题数已写好，题号留 `{i}` 占位符由前端填入（从 1 起）
    /// （当前翻到哪一页是前端自己的状态）；其他种类 · 没有 `ask` 时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ask_page: Option<Words>,
}

/// 构造一份 [`Needs`] 需要传入的字段：处理方式的四个字段（`ask` · `manualText` · 两个标题）不在这里，由 [`Needs::new`] 与两个写入接口管理；语气始终为 `need`，也不传入。不经线上传输。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsBase {
    pub kind: NeedsKind,
    pub tool: Option<String>,
    pub call: Option<String>,
    pub what: Option<String>,
    pub text: Words,
    pub head: Words,
    pub head_code: Option<String>,
    pub rank: u64,
    pub waited_ms: Option<u64>,
    pub since_ms: Option<u64>,
}

/// 处理内容与无法处理的说明是同一判定的两面（只在后端 `agents::asks::Asked::manual` 一处判定）：类型上二选一（[`NeedsReply`]），只经两个写入接口切换。
impl Needs {
    /// 构造一份：初始为界面无法处理的状态（`manual` 说明放在处理方式的位置上）；可以处理时再经 [`Needs::answer_with`] 设置。
    pub fn new(base: NeedsBase, manual: Words) -> Self {
        let NeedsBase {
            kind,
            tool,
            call,
            what,
            text,
            head,
            head_code,
            rank,
            waited_ms,
            since_ms,
        } = base;
        Self {
            kind,
            tool,
            call,
            what,
            text,
            head,
            head_code,
            rank,
            waited_ms,
            since_ms,
            reply: NeedsReply::Manual(manual),
        }
    }

    /// 界面可处理：设置请求结果与两个标题。
    pub fn answer_with(&mut self, ask: Ask, head: Words, page: Option<Words>) {
        self.reply = NeedsReply::Ask { ask, head, page };
    }

    /// 界面无法处理：把说明放在处理方式的位置上。
    pub fn manual(&mut self, text: Words) {
        self.reply = NeedsReply::Manual(text);
    }

    /// 界面可处理时为挂起的请求；无法处理时为 `None`。
    pub fn ask(&self) -> Option<&Ask> {
        match &self.reply {
            NeedsReply::Ask { ask, .. } => Some(ask),
            NeedsReply::Manual(_) => None,
        }
    }
}

impl From<Needs> for NeedsWire {
    fn from(n: Needs) -> Self {
        let (ask, ask_head, ask_page, manual_text) = match n.reply {
            NeedsReply::Ask { ask, head, page } => (Some(ask), Some(head), page, None),
            NeedsReply::Manual(text) => (None, None, None, Some(text)),
        };
        Self {
            kind: n.kind,
            tool: n.tool,
            call: n.call,
            what: n.what,
            text: n.text,
            head: n.head,
            head_code: n.head_code,
            tone: Tone::Need,
            rank: n.rank,
            since_ms: n.since_ms,
            ask,
            manual_text,
            ask_head,
            ask_page,
        }
    }
}

/// 从线上读回的数据经同一个构造接口：处理方式的四个字段只能是 [`NeedsReply`] 两种之一（有 `ask` 时选项非空 · 带标题 · 不带 `manualText`；
/// 没有 `ask` 时只带 `manualText`），不一致时拒绝（这份数据不可能由任何后端写出）。
impl TryFrom<NeedsWire> for Needs {
    type Error = &'static str;

    fn try_from(w: NeedsWire) -> Result<Self, Self::Error> {
        let reply = match (w.ask, w.ask_head, w.ask_page, w.manual_text) {
            (Some(ask), Some(head), page, None) if !ask.choices.is_empty() => {
                NeedsReply::Ask { ask, head, page }
            }
            (None, None, None, Some(text)) => NeedsReply::Manual(text),
            _ => {
                return Err(
                    "needs: ask/askHead/askPage/manualText disagree (answerable = ask with choices + askHead, no manualText; otherwise manualText only)",
                )
            }
        };
        let mut n = Needs::new(
            NeedsBase {
                kind: w.kind,
                tool: w.tool,
                call: w.call,
                what: w.what,
                text: w.text,
                head: w.head,
                head_code: w.head_code,
                rank: w.rank,
                waited_ms: None,
                since_ms: w.since_ms,
            },
            Words(String::new()),
        );
        n.reply = reply;
        Ok(n)
    }
}

/// 一条待处理请求的结果（`needs.ask`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsAsk",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct Ask {
    /// 本次请求的 id（由后端分配，不是 agent 自己的）：回答时原样传回。
    pub id: String,
    /// 种类（同 `needs.kind` 中的三种：approve · answer · plan）。
    pub kind: AskKind,
    /// 工具名原样。
    pub tool: String,
    /// 由子运行（agent）发出时为该运行 ＋ 写好的说明；主会话为 `null`。
    pub run: Option<AskRun>,
    /// 一行摘要（命令中能说明用意的那一段 · 路径 · 第一道题）；无法确定时为 `null`。
    pub what: Option<String>,
    /// 待批准内容的全文（命令全文 · 写入哪个文件及写入内容 · 计划原文），不截断。
    pub detail: String,
    /// 可选的几项，已排序（「以后不再问」类选项不放在第一位）。
    pub choices: Vec<Choice>,
    /// 提问那一种的题目；其他种类为空。
    pub questions: Vec<Question>,
}

/// 发出请求的子运行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsAskRun",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct AskRun {
    /// 该运行的 id（agent 给出的原样值）。
    pub id: String,
    /// 请求方的说明（已写好）：名称（启动时的标签）· 类别（agent 给出的原样值，如 `general-purpose`），缺哪项就省略哪项；前端原样显示。
    pub text: Words,
}

/// 一个选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsChoice",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct Choice {
    /// 回答时传回的词（闭集见 `control::sessions::asks::verdict_of`）。
    pub id: String,
    pub text: Words,
    /// 显示样式（前端据此渲染，不按 id · 顺序 · 分段自行选择）。
    pub look: ChoiceLook,
    /// 是否需要附言：none · optional · required。
    pub note: NoteNeed,
    /// 所在分段（前端据此分段，不按 id 识别；每段一行 / 一组）。
    pub row: ChoiceRow,
    /// 回答时是否带上各题的答案（`AnswerReq.picks`）：只有提交答案的按钮才带。
    pub picks: bool,
}

/// 选项按钮的样式：主按钮（main 段第一个，只有这一个）· 危险（停止整轮）· 普通 · 弱化（有题目时的不回答）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsChoiceLook",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub enum ChoiceLook {
    Main,
    Danger,
    Plain,
    Ghost,
}

/// 选项所在的分段：批准分两段（执行 · 拒绝类）；批准计划 · 有题目的提问全部在 main 一段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsChoiceRow",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub enum ChoiceRow {
    Main,
    Hold,
}

/// 选项是否需要附言。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsNote",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub enum NoteNeed {
    None,
    Optional,
    Required,
}

/// 一道题（提问类）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsQuestion",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct Question {
    /// `q0` · `q1` …（回答时 `picks` 以它为键）。
    pub id: String,
    pub text: String,
    /// 题目标题，已写好（多选题带「多选」说明）；没有时为 `null`。
    pub head: Option<String>,
    pub multi: bool,
    pub options: Vec<QuestionOption>,
    /// 始终为 `true`：每道题都允许填写自由文本（agent 对话框中的「Type something」）。
    pub other: bool,
}

/// 一道题的一个选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "NeedsQuestionOption",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct QuestionOption {
    /// `q0o0` …
    pub id: String,
    pub text: String,
    pub detail: Option<String>,
}

/// 待处理请求的种类（线上取值同 `needs.kind` 中的三个词）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum AskKind {
    Approve,
    Answer,
    Plan,
}

/// `needs-answer` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AnswerReq {
    /// 会话 id。
    pub sid: String,
    /// `needs.ask.id`。
    pub ask: String,
    /// `needs.ask.choices[].id`。
    pub choice: String,
    /// 可缺省：附言（选项 `note` 为 required 时必须提供）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub note: Option<String>,
    /// 提问那一种选择 `answer` 时必须提供：题目 id ⇒ 该题的答案，每题都要回答、单选题至多一项。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub picks: Option<std::collections::BTreeMap<String, AnswerPick>>,
}

/// `sessions-needs` 的请求参数（没有字段）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct SessionsNeedsReq {}

/// 提问中一道题的答案：选中的几项 ＋ 自由文本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
// 线上不叫 `Pick`：TS 里那是内建的工具类型。
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "AskPick",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct AnswerPick {
    /// 选项 id（`needs.ask.questions[].options[].id`）；缺省表示未选。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Option<Vec<String>>", optional))]
    pub options: Vec<String>,
    /// 自由文本；缺省 / 空白表示未填写。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub text: Option<String>,
}

/// `needs-answer` 的响应：已回答 · 已在别处回答（说明已写好，前端原样显示、收起区块）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct Answered {
    pub result: AnswerResult,
    /// `gone` 时写好的说明（已有人答过 · 已在终端答过或已关闭 · 自动代答的说明）；`answered` 时不经线上传输。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<Words>,
}

/// `needs-answer` 的结果：已回答 · 已在别处回答（其他前端先回答、或在终端中回答或撤回：本次未写入，也无需再回答）。
/// 其他失败情况各自返回对应的错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum AnswerResult {
    Answered,
    Gone,
}

#[cfg(test)]
#[path = "../../../../../../tests/common/cmd-wire/sessions/asks/needs_tests.rs"]
mod tests;
