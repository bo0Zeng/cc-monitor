//! **通用记录**的线上格式（`history-read` · `history-lines` 的响应以及记录本身）：两端共用同一份定义 —— 后端各 agent 的适配层把一行转换成这里的
//! [`Record`]（判定与文字生成在后端 `agents/`），手机内嵌的 Rust 核心按这里的类型解码。
//!
//! 四个公共字段 ＋ 时刻文字：`agent`（agent 类型）· `id`（会话内非空、唯一）· `at`（记录时刻）· `timeText`（按查看端时钟写成的 `HH:MM`，在输出时写入，界面原样显示）· `t`（类别）。
//! `t` 的闭集：`said` · `reply` · `retry` · `title` · `unread`；内容块 [`Block`] 是两种 agent 共用的词汇。
//!
//! 响应中的记录由后端按原样的 JSON 值写出（输出端的声明可能裁剪过字段），因此 [`ReadRow`] · [`RecordLine`] 及其响应在记录字段上是泛型：
//! 后端写 `Value`（默认），手机按完整记录 [`Record`] 逐条解码（手机核心 `record::OrUnread`：解不开的那一条变成无法识别的记录，整体不失败；传给 Kotlin 之前按同一判定修正该字段，`record::mend_records`）；TS 一侧按 `Record` 输出（`ts(concrete)`）。
//! 无法识别记录的说明文字定义在 `face_core::record`，客户端的判定在手机核心 `record`；这里只有它的结构（[`Body::Unread`] · [`UnreadWhy`] · `t` 的闭集 [`BODY_TAGS`] · 摘录的截断方法 [`excerpt_of`]）。

pub mod attachment;
pub mod cells;
pub mod md;
pub mod queue;
pub mod tasks;
pub mod watch;

use crate::cells::{Tone, Words};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// 一条通用记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "LineRecord",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct Record {
    /// agent 类型（注册表中该 agent 的 `kind`）。
    pub agent: crate::AgentKind,
    /// 这条记录在本会话中的标识：非空、会话内唯一（主线外列表、分叉、跳转都按它识别）。
    pub id: String,
    /// 记录时刻（ISO-8601 原样）；记录中没有时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<String>,
    /// `at` 按查看端时钟写成的 `HH:MM`（输出时按请求 / 流带来的时区写入，后端 `wire::stamp::RecordExt::stamp`；界面原样显示、不换算）；没有时刻 / 无法解析时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub time_text: Option<Words>,
    /// `at` 的毫秒值（自 1970 起；输出时与钟面时间一起写入）：界面计算「两条记录之间的间隔」只用这个字段（统一的读取接口），不自行解析 `at`；无法解析时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub at_ms: Option<i64>,
    /// 这条记录在消息流中的渲染形式（后端根据这条通用记录计算一次；界面据此显示，不再判断是否渲染）。
    pub draw: Draw,
    /// 用户在这条记录中输入了内容（用户输入的文字 · 斜杠命令 · `!` 命令）：切换标签页的逻辑据此识别。
    pub human: bool,
    /// 类别及其专属字段。
    #[serde(flatten)]
    pub body: Body,
}

/// 一条记录在消息流中的渲染形式（[`Record::draw`]）。
/// 缺省 ＝ 不渲染（骨架中没有记录的那几行）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum Draw {
    /// 一张卡片（用户消息 · 回复 · 斜杠命令 · 来信条 · 报错 · 重试 · 无法识别 …；卡片种类由排版组件按类别与来源选择）。
    Card,
    /// 过程中的若干步骤（只含思考 · 工具调用 · 工具结果的记录，每块一行）。
    Steps,
    /// 系统注入的旁注细条（开启「显示系统注入」时才显示）。
    Strip,
    /// 不渲染（标题 · 自动应答 · 本地命令回显 · 空记录）。
    #[default]
    None,
}

/// [`Record`] 的类别（`t`）及各自的字段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "LineRecordBody",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub enum Body {
    /// 用户一侧的一条记录（用户输入的文字 · 斜杠命令 · 工具结果 · 系统注入 …，来源由 `who` 说明）。
    #[serde(rename_all = "camelCase")]
    Said {
        /// 来源与要显示的正文（判定只在适配层）。
        who: UserText,
        blocks: Vec<Block>,
        /// 这条记录中每个工具结果的一句摘要（工具调用 id ⇒ [`StepResult`]）。没有时省略。
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<BTreeMap<String, StepResult>>")
        )]
        results: BTreeMap<String, StepResult>,
        /// 这条记录自己的工作目录。
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        cwd: Option<String>,
        /// 随这条消息发送的附件（由适配层从正文中识别，正文中对应的引用行已去掉；图片附件仍是 `blocks` 中的图片块）。没有时省略。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<Vec<attachment::Attachment>>")
        )]
        attachments: Vec<attachment::Attachment>,
    },
    /// agent 的回复。
    #[serde(rename_all = "camelCase")]
    Reply {
        blocks: Vec<Block>,
        /// agent 一侧自动写入的应答（不是模型生成的，不建卡片）。
        auto_reply: bool,
        /// 工具调用 id ⇒ 卡片类型（普通工具卡片不列出）。
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<BTreeMap<String, ToolCard>>")
        )]
        cards: BTreeMap<String, ToolCard>,
        /// 工具调用 id ⇒ 一行可读说明。
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<BTreeMap<String, ToolStep>>")
        )]
        steps: BTreeMap<String, ToolStep>,
        /// 启动子运行的工具调用 ⇒ 标签与类别。
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[cfg_attr(
            any(test, feature = "ts"),
            ts(optional, as = "Option<BTreeMap<String, ChildRunTag>>")
        )]
        runs: BTreeMap<String, ChildRunTag>,
        /// 这条记录是上游最终失败时写入的报错（报错正文在 `blocks` 的正文中）。不是时省略。
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        error: Option<ReplyError>,
    },
    /// 一次上游失败、即将重试（「重试中 N/M」细条）。
    Retry {
        /// 写好的一行（「{原因} · 重试 a/b · {钟面} 起」）：输出时按查看端的时区写入，界面原样显示。尚未输出时省略。
        /// 整个重试序列的结果与完整说明另见会话事实 `retries[]`。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
        text: Option<Words>,
    },
    /// 会话标题（agent 生成的 · 用户修改的）。
    Title { text: String, by: TitleBy },
    /// 该 agent 的这一行适配层无法识别（未见过的类型 · 已知类型但结构有变）。前端按 `text` 渲染一行，不按 `type` 分支。
    /// 相邻的同类记录由生成记录页的那一遍合并成一条（`face_core::record::unread_text` 重写 `text`、`count` 记录条数）。
    Unread {
        why: UnreadWhy,
        /// 该行自身声明的类型原文（标签，前端不得据此选取文字）；没有时为 `null`。
        #[serde(rename = "type")]
        kind: Option<String>,
        /// 写好的说明（`face_core::record::unread_text`）。
        #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
        text: Words,
        /// 始终为 `warn`。
        #[cfg_attr(any(test, feature = "ts"), ts(type = "\"warn\""))]
        tone: Tone,
        /// 原文截断到 [`EXCERPT_BYTES`]（按字符截断，不截半个字符）：供［复制详情］使用，前端原样显示、不解析。
        #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
        excerpt: Words,
        /// 合并的条数（适配层每行给 1）。
        count: u32,
    },
}

/// 无法识别该行的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum UnreadWhy {
    /// 该 agent 未见过的类型。
    UnknownType,
    /// 已知类型但结构有变（更值得警惕）。
    ParseFailed,
}

/// 报错回复的原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct ReplyError {
    /// HTTP 状态码（只有 HTTP 类错误才有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub status: Option<u32>,
    /// 报错卡片标题行的说明（「本轮中断 · {原因}」，在生成记录时写入；界面原样显示）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub title: Words,
}

/// 标题的设定者。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum TitleBy {
    Agent,
    User,
}

/// 内容块（两种 agent 共用的词汇）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum Block {
    /// 助手的一段正文，已解析的块树（后端 `md_core::parse` 解析一次，两端只按树排版；原文不经线上传输）。只能经 [`Block::prose`] 构造。
    /// 排在第一个变体：响应金样的结构夹具取第一个变体，跨语言对拍就按树解码。
    Prose {
        doc: crate::sessions::record::md::Doc,
        /// 树分段时下方的「展开 {大小}」按钮：后端按原文字节数写好该字段，两端原样放入按钮、不做插值。
        more: crate::cells::Words,
    },
    /// 一段正文（用户消息 · 工具结果，按纯文本渲染）。只能经 [`Block::text`] 构造（`bytes` 随正文计算）。
    Text {
        text: String,
        /// 正文的字节数（UTF-8）：界面显示「展开 3.0 KB」时据此，不自行计算。
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        bytes: u64,
    },
    /// 一段思考。空串 ＝ 未写入记录。后端构造它时一并写好 `preview`（只在适配层 `agents::beat::thinking` 一处构造）。
    Thinking {
        text: String,
        /// 折叠时显示的一行：正文第一个非空行，截断到一行可读文字的长度（截断时加「…」）；正文为空时为空串。两端原样显示，不自行截断。
        preview: String,
    },
    ToolUse {
        id: String,
        name: String,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        input: serde_json::Value,
    },
    /// 一次工具调用的结果。只能经 [`Block::tool_result`] 构造（`bytes` 随内容计算）。
    #[serde(rename_all = "camelCase")]
    ToolResult {
        /// 对应的工具调用。
        #[serde(rename = "for")]
        of: String,
        /// 结果内容（正文 / 图片块；原文是一个字符串时已归为一个正文块）。
        content: Vec<Block>,
        is_error: bool,
        /// 内容的字节数（各正文块的 UTF-8 字节 ＋ 各图片的原图字节）：输出端省略内容后仍保留。
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        bytes: u64,
        /// `bytes` 的显示文字（`3.0 KB`）：后端按字节数写好，两端原样显示、不自行换算。
        size_text: crate::cells::Words,
    },
    /// 一张内联图片（只有来源可识别的格式才有这一块）：线上只传引用，图片字节按 `at` · `n` 另行获取（`history-image`）。
    #[serde(rename_all = "camelCase")]
    Image {
        /// 图片类型（`image/png` …）。
        media_type: String,
        /// 原图的字节数（base64 解码之后）。
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        bytes: u64,
        /// 图片所在的行：该行在记录中的起始字节偏移（转换时写入）。
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        at: u64,
        /// 该行中的第几张（从 0 起，按块的顺序深度优先，工具结果中的也计入）。
        n: u32,
    },
}

impl Block {
    /// 一个正文块（字节数在这里计算，其他地方不另行计算）。
    pub fn text(text: String) -> Block {
        let bytes = text.len() as u64;
        Block::Text { text, bytes }
    }

    /// 一个助手正文块：`doc` 是原文解析成的树，`more` 是后端按原文字节数写好的「展开 {大小}」（cmd-wire 不读取文案，由调用方传入）。
    pub fn prose(doc: crate::sessions::record::md::Doc, more: crate::cells::Words) -> Block {
        Block::Prose { doc, more }
    }

    /// 一个工具结果块（字节数在这里计算：正文块与图片块的字节之和）。大小字段由 `size` 按字节数写好（cmd-wire 不读取文案，
    /// 由调用方传入 `copy_core::size_text`）。
    pub fn tool_result(
        of: String,
        content: Vec<Block>,
        is_error: bool,
        size: impl FnOnce(u64) -> String,
    ) -> Block {
        let bytes = content.iter().map(Block::bytes).sum();
        Block::ToolResult {
            of,
            content,
            is_error,
            bytes,
            size_text: crate::cells::Words(size(bytes)),
        }
    }

    /// 这一块的字节数（纯文本正文 · 工具结果 · 图片有；其他为 0）。
    fn bytes(&self) -> u64 {
        match self {
            Block::Text { bytes, .. }
            | Block::ToolResult { bytes, .. }
            | Block::Image { bytes, .. } => *bytes,
            Block::Prose { .. } | Block::Thinking { .. } | Block::ToolUse { .. } => 0,
        }
    }
}

/// `history-image` 的响应：一张图片。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryImage {
    /// 图片类型（`image/png` …）。
    pub media_type: String,
    /// 图片字节，base64 编码（与记录中的该块相同）。
    pub data: String,
}

/// 一个 `tool_use` 在界面上渲染成哪一种卡片 —— **通用的值域**；哪个工具名对应哪一种属于各 agent 的格式知识（`agents/<名>/`，
/// 注册表 [`RecordFace::tool_card`]）。没有该字段 ＝ 普通工具卡片。随记录结果一起输出（`JsonlRecord::Assistant` 的 `toolCards`），
/// 界面只据此渲染、不识别工具名（判定只在后端 · `§2.1` 新增一个 agent 只改 `agents/`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum ToolCard {
    /// 展开后为子会话（折叠卡片中嵌入渲染子 agent 的记录）。
    Agent,
    /// agent 正在等待用户决定（默认展开，不折叠为过程中的一步）。
    Interactive,
    /// 写入类工具：展开后按行级 diff 渲染（[`StepBody::Changes`]）。
    Diff,
    /// 结果默认按 Markdown 渲染。
    Md,
    /// 运行一行命令的工具：展开后渲染命令本身（[`StepBody::Command`]，说明在 [`ToolStep::note`]），不渲染参数 JSON。
    Command,
}

/// 记录结果中「这次工具调用启动了一个子运行」的字段（父侧工具调用 id ⇒ 它）：界面据此为该工具卡片命名，不识别工具名与参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct ChildRunTag {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub kind: Option<String>,
}

/// 过程中一步的可读说明与展开内容：assistant 记录结果的 `toolSteps`（`tool_use.id` ⇒ 它）。
/// 如何从参数中读出这些字段属于各 agent 的格式知识（`agents/<名>/steps.rs`）；界面只按这些字段渲染，参数只作为原文整体显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct ToolStep {
    /// 工具名（原样）。
    pub tool: String,
    /// 主参数（命令 · 路径 · 搜索词 · 网址 · 任务说明）：一行（换行替换为空格），最多 200 个字符，截断时以「…」结尾；界面不再截断。无法识别主参数时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub arg: Option<String>,
    /// 主参数是否为路径（界面的「中间省略」与「打开文件」据此判断）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub path: bool,
    /// 说明（例如命令的注释）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub note: Option<String>,
    /// 这一步涉及的文件：原样的绝对路径（界面的「在文件窗口中定位」据此）；不是路径 · 相对路径时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub file: Option<String>,
    /// 展开时渲染的内容（改动 · 命令）；没有时界面按原文渲染参数。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub body: Option<StepBody>,
    /// 该 agent 是否识别这个工具（`false` 时界面显示问号并给出原文）。
    pub known: bool,
    /// 无法识别的工具：结果到达后右侧的说明（「未识别结果」）；可识别时省略（使用结果的说明）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub text: Option<Words>,
    /// 提问 / 计划卡片的渲染内容（从参数中读出，属于各 agent 的格式知识）：界面只按该字段构建卡片，不识别参数结构。
    /// 不是这两类、或参数结构不对时省略（界面渲染普通工具卡片）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ask: Option<StepAsk>,
}

/// 一步展开后的渲染内容（[`ToolStep::body`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StepBody {
    /// 对一个文件的哪些位置做了修改，按参数中的修改前后计算出的行差（新写整个文件时全部为新增；不知道在文件第几行时省略行号）。
    /// 结果中带有 [`StepResult::patch`] 时两端改为渲染那一份。
    Changes { diff: LineDiff },
    /// 运行的命令行原文（多行、不截断）。
    Command { line: String },
}

/// 一次改动渲染成的行差：行、行号、整体的增删数与「+N −M」说明都由后端计算并写好，两端原样渲染，不判断行、不计数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct LineDiff {
    pub rows: Vec<LineDiffRow>,
    /// 折叠时先显示的行数；`rows` 多于它时其余在展开后显示。
    pub shown: u32,
    /// 行未给全（超过字数上限，在段边界处停止）；`added` / `removed` 仍是整体的数量。
    pub truncated: bool,
    /// 整体新增几行 · 删除几行。
    pub added: u32,
    pub removed: u32,
    /// 「+N −M」说明（与过程行右侧的说明在同一处写入）；没有增删时为空串。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub stat: Words,
    /// 降级说明：修改前后行数太多、未逐行比较，只显示整体删除 ＋ 整体新增（两端原样显示）；已逐行比较时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub notice: Option<Words>,
    /// 折叠时的「显示全部改动 +N −M」按钮：`rows` 多于 `shown` 时为写好的说明；全部能显示时省略（前端不显示该按钮）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub show_all_text: Option<Words>,
}

/// 行差里的一行（[`LineDiff::rows`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct LineDiffRow {
    pub kind: LineDiffKind,
    /// 行正文（不带行首标记；过长的行截断并以「…」结尾）。段头时为写好的文字。
    pub text: String,
    /// 修改前 · 修改后的行号（从 1 起）：新增行没有修改前行号，删除行没有修改后行号；段头 · 根据参数计算的那一份（不知道在文件第几行）时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub old_no: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub new_no: Option<u32>,
}

/// 行的类型（[`LineDiffRow::kind`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum LineDiffKind {
    Add,
    Del,
    Ctx,
    /// 一段的开头（多段时才有）。
    Head,
}

/// 提问 / 计划卡的内容（[`ToolStep::ask`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StepAsk {
    /// 向用户提问：一道或几道题，每道题若干选项。
    Questions { questions: Vec<AskQuestion> },
    /// 提交一份计划等待批准：正文已解析的块树（后端 `md_core::parse` 解析一次，两端按树排版；原文不经线上传输）＋ 卡片标题三种状态的文字。
    Plan {
        doc: crate::sessions::record::md::Doc,
        title: PlanTitle,
    },
}

/// 计划卡片的标题（[`StepAsk::Plan`]）：三种状态都由核心写好、以状态字段开头（同固定条第一行「等批准 · 计划」）；
/// 界面按这一步的结果选取一句原样显示（尚无结果时为 `waiting`；已批准为 `approved`；未批准为 `kept`），不另写文字。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct PlanTitle {
    /// 等待批准。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub waiting: Words,
    /// 已批准。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub approved: Words,
    /// 未批准（继续规划）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub kept: Words,
}

/// 一道题（[`StepAsk::Questions`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AskQuestion {
    /// 题目前的小标签（原文）。没有时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub header: Option<String>,
    /// 题目（原文）。
    pub question: String,
    /// 可选几项（`true` ＝ 多选）。
    pub multi: bool,
    pub options: Vec<AskOption>,
}

/// 一个选项（原文）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct AskOption {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub description: Option<String>,
}

/// 过程中一步的结果摘要（B5 后半部分 ＋ B7）：user 记录结果的 `toolResults`（`tool_result.tool_use_id` ⇒ 它）。
/// 数值从结果中读取（属于各 agent 的格式知识），界面只按这些字段拼接文字；读不出的字段省略。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct StepResult {
    /// 成功（`false` ＝ 失败或被拒）。
    pub ok: bool,
    /// 用户未批准这一步（在批准框中选了「否」/ 计划未批准）。只在 `ok == false` 时可能为真。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub rejected: bool,
    /// 读取的行数（读文件）/ 输出的行数（命令）/ 命中的行数（搜索）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub lines: Option<u32>,
    /// 改动：新增几行 · 删除几行。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub added: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub removed: Option<u32>,
    /// 命中的文件数（搜索 / 列出文件）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub files: Option<u32>,
    /// 提问 / 计划的结果（B7）：已批准 · 选了哪几项。未批准时为 `rejected`。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub answer: Option<Answer>,
    /// 命令失败时的退出码（结果中写明才有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub exit_code: Option<i32>,
    /// 失败步骤的结尾说明（「退出码 N」/「出错」，由后端 `step_clock::said` 写入）：结果块标题原样显示；未失败时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub error: Option<Words>,
    /// 这次改动涉及的文件（结果中写明的路径，原样）。只有修改文件类的结果才有。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub file: Option<String>,
    /// 这次改动计算出的行差（按结果中的逐段改动，带真实行号；[`LineDiff`]）。新建整个文件 · 没有改动 · 一段也放不下时省略，
    /// 两端渲染调用参数中的那一份（[`StepBody::Changes`]）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub patch: Option<LineDiff>,
    /// 过程行右侧的说明（只在后端 `step_clock::said` 一处写入；适配层传入时为空）：改动 `+38 −6` · 读取了几行（只限读文件类）· 几个文件 ·
    /// 失败 · 未批准 · 提问 / 计划的回答（已选「…」· 已批准）；都不适用时为空串。匹配到调用时刻时，失败 · 都不适用的步骤
    /// 附带该步用时；匹配不到时使用不带用时的格式。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string"))]
    pub text: Words,
    /// 结果的首行预览：第一条非空行、去掉两端空白、最多 60 个字符，截断时以「…」结尾；界面不再截断。结果为空时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub preview: Option<String>,
    /// 结果正文的字符数（按字符计，与预览使用同一份正文）：启动子运行的卡片显示「返回结果 · N 字」时读取它（输出端省略正文后仍保留）。结果为空时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub chars: Option<u32>,
    /// 启动子运行的调用所得结果的类型（[`ResultKind`]）：启动卡片据此渲染（回执不显示「返回结果」）。不是启动子运行的结果时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub kind: Option<ResultKind>,
    /// 启动卡片折叠时的「返回结果 · N 字」说明（由后端 `step_clock::said` 写入）：只有返回结果那一种（`kind` 为 `handback`）才有，其他时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub result_text: Option<Words>,
}

/// 启动子运行的调用所得结果的类型（属于各 agent 的格式知识，由适配层判定；界面只据此渲染）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub enum ResultKind {
    /// 后台启动时立即返回的「已启动」回执：子运行仍在运行，这不是它返回的结果；结束状态看运行表。
    Launched,
    /// 子运行返回的结果（前台启动的调用所得结果）。
    Handback,
}

/// 一个后台任务（子 agent / 后台命令）如何结束：结束通知中的该字段（[`Speaker::TaskNotification`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub enum TaskEnd {
    Done,
    Failed,
    /// 被中止（由用户 / 启动它的一方要求停止）。
    Stopped,
}

/// 提问 / 计划的回答（B7）。界面显示「已批准」/「已选「{option}」」，不显示 Claude Code 的英文原句。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Answer {
    /// 计划已批准。
    Approved,
    /// 提问选择的几项（选项原文，按问题顺序；多选题的各项都列出）。
    Picked { options: Vec<String> },
}

/// 报错 / 重试的原因类别：后端据此输出一个词（服务器过载 · 额度用尽 · 余额不足 · 网络中断 · 需登录 · 上下文超长 · 原因不明）写入卡片标题与重试行，不经线上传输。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApiReason {
    Overloaded,
    Quota,
    /// 按量计费账号余额用完（402 · `billing_error` · credit balance）。
    Billing,
    Network,
    Auth,
    Context,
    #[default]
    Unknown,
}

/// 一条用户角色的记录（或一条排队消息）的**来源** —— 通用的值域；如何识别属于各 agent 的格式知识（`agents/<名>/`，
/// 注册表 [`TextFace::user`]）。随记录结果一起输出（`userText.speaker`），界面据此决定是否渲染、渲染成哪种，不识别正文中的标记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Speaker {
    /// 用户输入的文字（包括粘贴、采纳的建议、忙碌时排队输入的）。
    Human,
    /// 用户输入的斜杠命令。
    SlashCommand { name: String, args: String },
    /// 用户输入的 `!` 命令。
    BashInput { command: String },
    /// `!` 命令的输出回显。
    #[serde(rename_all = "camelCase")]
    BashOutput {
        stdout: String,
        stderr: String,
        /// 两份输出各自是否折叠（[`TextFold`]，按去掉两端空白后的行数）；不折叠时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        stdout_fold: Option<TextFold>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        stderr_fold: Option<TextFold>,
    },
    /// 本地命令（斜杠命令）的输出回显。
    CommandOutput,
    /// 后台任务（子 agent / 后台命令）的结束通知。
    #[serde(rename_all = "camelCase")]
    TaskNotification {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        task_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        status: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        summary: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        tool_use_id: Option<String>,
        /// 结束方式（各 agent 的状态词由适配层转换，只在一处转换）；状态词无法识别 · 未写明时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        end: Option<TaskEnd>,
        /// 写好的一行（「后台任务 {做的事} {结束方式} · {钟面}」）：输出时按查看端的时区写入，界面原样显示。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
        row: Option<Words>,
    },
    /// 同一会话中的子 agent 发来的消息；`handback` ＝ 它返回的报告。`from` 是子 agent 的 id。
    AgentMessage {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        name: Option<String>,
        handback: bool,
        /// 正文已解析的块树；两端按树排版。没有正文时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        doc: Option<crate::sessions::record::md::Doc>,
    },
    /// 另一个会话（另一个实例）发来的消息。
    PeerSession {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        from: Option<String>,
        /// 正文已解析的块树；两端按树排版。没有正文时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        doc: Option<crate::sessions::record::md::Doc>,
        /// 来信条标题行的说明（「会话「{from}」」，在生成记录时写入；界面原样显示）。尚未生成记录时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
        title: Option<Words>,
    },
    /// （子 agent 一侧）主会话后来发给它的消息。
    Coordinator {
        /// 正文已解析的块树；两端按树排版。没有正文时省略。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        doc: Option<crate::sessions::record::md::Doc>,
    },
    /// （子 agent 一侧）主会话分派给它的任务。
    AgentTask,
    /// 系统注入：提醒、skill 展开、续跑模板、定时触发、额度恢复后的续跑等。
    /// 默认不显示；在会话头部「⋯」中开启「显示系统注入」后才渲染（每条一行、折叠）。
    System {
        /// 注入的原文（已去掉两端空白）；该 agent 无法提供时省略。只随记录结果传给界面，不写入日志。
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<String>,
    },
    /// 上下文压缩后用于续接的摘要（正文在 [`UserText::text`]）。
    #[serde(rename_all = "camelCase")]
    CompactSummary {
        /// 该卡片折叠时的标题（「上下文已压缩 · 摘要 n 字 · 钟面」）：输出时按查看端的时区写入（`wire::stamp`），解析层不写入时省略。界面原样显示。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
        title_text: Option<Words>,
    },
    /// 中断标记（用户按了 Esc）。
    Interrupt,
    /// 工具结果回传。
    ToolResult,
}

/// 一条用户角色记录判定「来源」后的结果（user 记录与排队消息的 `userText`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct UserText {
    pub speaker: Speaker,
    /// 要显示的正文（已去掉注入、已 trim）：用户消息 · 压缩摘要 · 分派给子 agent 的任务；其他来源为空串。
    /// 粘贴块的标记原样保留（编辑这条消息时据此还原）；显示时按 `parts`。
    pub text: String,
    /// `text` 切分好的段（由 `face_core::record` 切分）：有时两端逐段排版、不再看 `text`；省略时 `text` 整段排版、不折叠。
    /// 用户粘贴的块单独成段（标记与两端的换行已去掉）；分派任务的段落过长时附带折叠方式。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<SaidPart>>"))]
    pub parts: Vec<SaidPart>,
}

/// 正文切分后的一段（[`UserText::parts`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct SaidPart {
    pub text: String,
    /// 这一段折叠显示（[`TextFold`]）；正常排版时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub fold: Option<TextFold>,
}

/// 一段文字的折叠方式（阈值与说明只定义在 `face_core::record`；两端据此显示、不自行计算行数）：
/// 先显示 `shown` 行（为 0 时整段折叠为 `more` 一行，点击后原地展开），共 `total` 行，展开按钮显示 `more`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct TextFold {
    pub shown: u32,
    pub total: u32,
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub more: Words,
}

/// 行摘要的一条（`history-read.rows[]`；结果 `read_row`，已登记在字段目录中、已冻结）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, concrete(R = Record), bound = "", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct ReadRow<R = Value> {
    /// 这一行（含 `\n`）之后那个字节的偏移；不以 `\n` 结尾的残尾为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub end: Option<u64>,
    /// 这一行正文的摘要（[`line_hash`]；64 位，经 JSON 数字传输会损失精度，只用于比较是否相等）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub hash: u64,
    /// 通用记录（缺省 ＝ 不进入界面，但仍占用行号）。输出端的声明可能裁剪过字段（`faces/project.rs`），因此是原样的 JSON 值。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Record>"))]
    pub record: Option<R>,
    /// 该行记录的工作目录（只在有记录时带上）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cwd: Option<String>,
    /// 已启用的插件读取记录时为这一行附加的字段（[`cells::RecordCell`]；没有时不出现）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<cells::RecordCell>>")
    )]
    pub cells: Vec<cells::RecordCell>,
}

/// 记录行的一条（`history-page.lines[]` · `history-lines.lines[]`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, concrete(R = Record), bound = "", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct RecordLine<R = Value> {
    /// 这份记录所属的会话（由该 agent 按路径识别）。
    pub session_id: String,
    /// 该记录的路径。
    pub path: String,
    /// 行号（可计行，从 0 起）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    /// 这一行（含 `\n`）之后那个字节；相邻的无法识别行合并为这一条时 ＝ 最后一行之后。不以 `\n` 结尾的残尾为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub end: Option<u64>,
    /// 该行记录的工作目录；没有时为 `null`。
    pub cwd: Option<String>,
    /// 通用记录。输出端的声明可能裁剪过字段（`faces/project.rs`），因此是原样的 JSON 值。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Record"))]
    pub record: R,
    /// 已启用的插件读取记录时为这一行附加的字段（同 [`ReadRow::cells`]）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<cells::RecordCell>>")
    )]
    pub cells: Vec<cells::RecordCell>,
}

/// `history-read` 的请求参数：读取 `[offset, until)` 这一页（在行尾切分）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct HistoryReadReq {
    /// jsonl 路径（限定范围：记录树内）。
    pub path: String,
    /// 起始字节（缺省为 0）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub offset: Option<u64>,
    /// 可选的右端（半开区间）；缺省时读到文件末尾。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub until: Option<u64>,
}

/// `history-read` 的响应（带 `view` 时 `rows[]` 的几个字段可缺省）。
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, concrete(R = Record), bound = "", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryRead<R = Value> {
    /// 该页中每个可计行一条（空白 / 纯 BOM 行不计入）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Vec<ReadRow<Record>>"))]
    pub rows: Vec<ReadRow<R>>,
    /// 下一页的起点（＝ `offset` ＋ 该页的原始字节数）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub next: u64,
    /// 已到区间末尾（`until` 或读取时的文件长度）。
    pub eof: bool,
}

/// `history-lines` 的请求参数：按行号读取 `[from, until)`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct HistoryLinesReq {
    /// jsonl 路径（限定范围同 `history-read`）。
    pub path: String,
    /// 第一行的行号（缺省为 0）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub from: Option<u64>,
    /// 可选的右端（半开区间）；缺省时到最后一个完整行为止。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number | null"))]
    pub until: Option<u64>,
}

/// `history-lines` 的响应。
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, concrete(R = Record), bound = "", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct HistoryLines<R = Value> {
    /// 第一行的行号。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
    /// 下一段的起始行（始终 ＝ `from` ＋ 该段的可计行数）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub next: u64,
    /// 已读到最后一个完整行之后。
    pub eof: bool,
    /// `[from, next)` 中最后一个可计行之后那个字节（一行都未返回时为 `from` 之前最后一个可计行之后）：续读点 ＝（路径 · 它 · `next`）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub end: u64,
    /// `[from, next)` 中进入界面的行（不进入界面的仍占行号、不出现）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Vec<RecordLine<Record>>"))]
    pub lines: Vec<RecordLine<R>>,
}

impl Speaker {
    /// 线上的 `kind` 字段（骨架索引的 `sp` 也使用它）。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::SlashCommand { .. } => "slashCommand",
            Self::BashInput { .. } => "bashInput",
            Self::BashOutput { .. } => "bashOutput",
            Self::CommandOutput => "commandOutput",
            Self::TaskNotification { .. } => "taskNotification",
            Self::AgentMessage { .. } => "agentMessage",
            Self::PeerSession { .. } => "peerSession",
            Self::Coordinator { .. } => "coordinator",
            Self::AgentTask => "agentTask",
            Self::System { .. } => "system",
            Self::CompactSummary { .. } => "compactSummary",
            Self::Interrupt => "interrupt",
            Self::ToolResult => "toolResult",
        }
    }
}

impl UserText {
    /// 没有正文需要显示的几种来源。
    pub fn of(speaker: Speaker) -> Self {
        Self {
            speaker,
            text: String::new(),
            parts: Vec::new(),
        }
    }
}

impl Default for UserText {
    fn default() -> Self {
        Self::of(Speaker::System { body: None })
    }
}

/// 原文摘录的上限（字节）：与偏差记录的样例使用同一个上限、同一种截断方式（[`excerpt_of`]）。
pub const EXCERPT_BYTES: usize = 400;

/// 按字符边界把原文截断到 [`EXCERPT_BYTES`] 以内（偏差记录的样例也使用它）。
pub fn excerpt_of(raw: &str) -> String {
    if raw.len() <= EXCERPT_BYTES {
        return raw.to_string();
    }
    let mut end = EXCERPT_BYTES;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    raw[..end].to_string()
}

/// `t` 的闭集（[`Body`] 各变体的标签；判据逐个核对过）：解不开的记录据此区分「未见过的类别」与「结构有变」。
pub const BODY_TAGS: &[&str] = &["said", "reply", "retry", "title", "unread"];

/// 响应中带记录的几条命令，各自哪一列的行带 `record` 字段（`history-read` · `history-tail` 的 `rows`，`history-lines` 的 `lines`）；
/// 其他命令时省略。
pub fn records_cell(cmd: &str) -> Option<&'static str> {
    match cmd {
        "history-read" | "history-tail" => Some("rows"),
        "history-lines" => Some("lines"),
        _ => None,
    }
}

#[cfg(test)]
mod lenient_tests {
    use super::*;

    /// [`BODY_TAGS`] 与 [`Body`] 各变体的标签逐一对应（多一个变体、改一个名称都会失败）。
    #[test]
    fn the_tag_list_is_every_body_tag() {
        let u = UserText::default();
        let each = [
            Body::Said {
                who: u,
                blocks: vec![],
                results: BTreeMap::new(),
                cwd: None,
                attachments: Vec::new(),
            },
            Body::Reply {
                blocks: vec![],
                auto_reply: false,
                cards: BTreeMap::new(),
                steps: BTreeMap::new(),
                runs: BTreeMap::new(),
                error: None,
            },
            Body::Retry { text: None },
            Body::Title {
                text: String::new(),
                by: TitleBy::Agent,
            },
            Body::Unread {
                why: UnreadWhy::UnknownType,
                kind: None,
                text: Words::default(),
                tone: Tone::Warn,
                excerpt: Words::default(),
                count: 1,
            },
        ];
        let tags: Vec<String> = each
            .iter()
            .map(|b| {
                // 穷举：新添一支这里编不过。
                match b {
                    Body::Said { .. }
                    | Body::Reply { .. }
                    | Body::Retry { .. }
                    | Body::Title { .. }
                    | Body::Unread { .. } => {}
                }
                serde_json::to_value(b).unwrap()["t"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(tags, BODY_TAGS);
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    /// 图片块在线上只传引用（类型 · 字节数 · 所在行 · 第几张），图片字节留在后端（只在取图命令中传输）。
    #[test]
    fn an_image_goes_on_the_wire_as_a_reference_without_its_bytes() {
        let b = Block::Image {
            media_type: "image/png".to_string(),
            bytes: 460_800,
            at: 1234,
            n: 2,
        };
        let s = serde_json::to_string(&b).unwrap();
        assert!(s.len() <= 200, "一块图上线 {} 字节", s.len());
        assert_eq!(
            serde_json::from_str::<Value>(&s).unwrap(),
            serde_json::json!({"type": "image", "mediaType": "image/png", "bytes": 460800, "at": 1234, "n": 2})
        );
        // 手机按同一份解回同一块。
        let back: Block = serde_json::from_str(&s).unwrap();
        assert_eq!(back, b);
    }

    /// 取图命令的响应：类型 ＋ base64。
    #[test]
    fn the_image_reply_is_media_type_and_base64() {
        let r = HistoryImage {
            media_type: "image/png".to_string(),
            data: "AAAA".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            serde_json::json!({"mediaType": "image/png", "data": "AAAA"})
        );
    }
}
