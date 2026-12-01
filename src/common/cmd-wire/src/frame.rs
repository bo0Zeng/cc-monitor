//! **后端发给客户端的帧**的线上格式 —— 两端共用同一份：后端按这里的类型发送（判定与文案生成在后端 `wire` 的扩展 trait 中），客户端按这里的类型解码（[`decode`]）。
//!
//! 每帧一行 JSON，`kind` 是标签、写在最前，其余字段平铺；每种帧一个具名结构（变体名即 `kind` 的驼峰写法）。
//! 记录字段（`line.record`）是类型参数 `R`：后端用 [`Record`]；原样转发的一端用 `Box<RawValue>`（不构建树）；
//! 手机核心用 `record::OrUnread`（无法解码的记录变为无法识别的记录，整帧不失败）。
//! TS 名带 `Wire` 前缀的类型（只计入形状指纹，不导出）：界面另有桌面端提供的同名类型。
//! 消息体字段 `Probe.cell` · `Reply.data` · `Changed.body` 仍是 JSON 值（各自的格式在对应命令 / 字段的生成类型中）。

use crate::cells::{Tone, Words};
use crate::files::WirePath;
use crate::live::LiveCard;
use crate::sessions::record::cells::RecordCell;
use crate::sessions::record::Record;
use crate::sessions::session::Hidden;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// 后端发给客户端的帧；`kind` 是标签，例如 `{"kind":"hello","build_id":…,...}`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Frame<R = Record> {
    Hello(Hello),
    Line(Line<R>),
    SessionAdded(SessionAdded),
    SessionPrimed(SessionPrimed),
    SessionStatus(SessionStatus),
    SessionLeft(SessionLeft),
    Overflow(Overflow),
    Reply(Reply),
    Cancelled(Cancelled),
    Changed(Changed),
    SessionsReplayed(SessionsReplayed),
    SessionFileGone(SessionFileGone),
    SessionFileReread(SessionFileReread),
    FilesBatch(FilesBatch),
    Probe(Probe),
    LiveCard(LiveCard),
    SessionRuns(SessionRuns),
    SessionBranch(SessionBranch),
    TerminalScreen(TerminalScreen),
    TerminalFollowEnd(TerminalFollowEnd),
    Relayed(Relayed),
    /// 本机会话列表中发生变化的条目（只发给在 attach 行中请求了视图数据的连接，紧跟在被归并的那一帧之后；其他机器的经 [`Relayed::Seats`]）。
    SessionSeats(SessionSeats),
    /// 本机实时卡片面板中发生变化的位置（只发给请求了视图数据的连接，取代 `live_card`；其他机器的经 [`Relayed::Live`]）。
    LiveNow(LiveNow),
    /// 本连接上某个会话的未读数发生变化（只发给该连接；每条连接各自计数）。
    SessionUnread(SessionUnread),
}

impl<R> Frame<R> {
    /// 读取方读完该行及其后附带的原始消息体（行协议 `resident_client::line`）：消息体放入响应帧（[`Reply::body`]）；
    /// 其他帧不带消息体（即使后面跟着数据也不属于它，丢弃）。
    pub fn with_body(mut self, body: Option<Vec<u8>>) -> Self {
        if let Frame::Reply(r) = &mut self {
            r.body = body;
        }
        self
    }
}

/// `line` 帧的 `kind`（[`decode`] 据此走直接解码分支）。
const LINE: &str = "line";

/// 一行 ⇒ 一帧。`line` 直接解码为其自身结构（记录字段可能是无法放入内部标签枚举的 `RawValue`），其他帧经枚举解码。
/// 标签通常在行首（`{"kind":"…"`），不在行首时扫描整行查找。
pub fn decode<'a, R: Deserialize<'a>>(line: &'a str) -> serde_json::Result<Frame<R>> {
    let kind = kind_of(line)?;
    if kind == LINE {
        serde_json::from_str::<Line<R>>(line).map(Frame::Line)
    } else {
        serde_json::from_str(line)
    }
}

/// 帧表中 `line` 一行按它计算：记录字段不计入帧的指纹（记录能否识别逐条判断：手机核心的 `record::OrUnread` · 界面的无法识别卡片）。
#[cfg(any(test, feature = "ts"))]
#[derive(ts_rs::TS)]
#[ts(type = "unknown", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))]
pub struct OpaqueRecord;

/// 计入帧表的每种帧（`hello` 除外：版本检查依赖它）及其 TS 类型。新增变体时此处编译失败（`all` 中的 `match` 是穷尽的）。
#[cfg(any(test, feature = "ts"))]
pub fn gated_tys() -> Vec<(&'static str, crate::fingerprint::Ty)> {
    use crate::fingerprint::ty_of;
    macro_rules! table {
        ($($v:ident => $k:literal),* $(,)?) => {{
            #[allow(dead_code)]
            fn all(f: &Frame<OpaqueRecord>) {
                match f {
                    Frame::Hello(_) => {}
                    $(Frame::$v(_) => {})*
                }
            }
            vec![$(($k, ty_of::<table!(@ty $v)>())),*]
        }};
        (@ty Line) => { Line<OpaqueRecord> };
        (@ty $v:ident) => { $v };
    }
    table! {
        Line => "line",
        SessionAdded => "session_added",
        SessionPrimed => "session_primed",
        SessionStatus => "session_status",
        SessionLeft => "session_left",
        Overflow => "overflow",
        Reply => "reply",
        Cancelled => "cancelled",
        Changed => "changed",
        SessionsReplayed => "sessions_replayed",
        SessionFileGone => "session_file_gone",
        SessionFileReread => "session_file_reread",
        FilesBatch => "files_batch",
        Probe => "probe",
        LiveCard => "live_card",
        SessionRuns => "session_runs",
        SessionBranch => "session_branch",
        TerminalScreen => "terminal_screen",
        TerminalFollowEnd => "terminal_follow_end",
        Relayed => "relayed",
        SessionSeats => "session_seats",
        LiveNow => "live_now",
        SessionUnread => "session_unread",
    }
}

/// 一行的 `kind`（不解码其他字段）：在行首时直接截取，否则扫描整行。
pub fn kind_of(line: &str) -> serde_json::Result<String> {
    match line
        .strip_prefix(r#"{"kind":""#)
        .and_then(|r| r.split_once('"'))
    {
        Some((k, _)) => Ok(k.to_string()),
        None => Ok(serde_json::from_str::<KindOnly>(line)?.kind),
    }
}

#[derive(Deserialize)]
struct KindOnly {
    kind: String,
}

/// hello 的头部：版本检查第一步只解码它（完整格式无法解码时，也能识别是否为 cc-monitor 后端及其版本）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HelloHead {
    /// 该后端二进制的标识（`BUILD_ID`）。
    pub build_id: String,
}

impl HelloHead {
    /// 该行是 hello 且头部字段可解码 ⇒ `Some`；否则 ⇒ `None`（对端不是 cc-monitor 后端）。
    pub fn of(line: &str) -> Option<HelloHead> {
        if kind_of(line).ok()? != "hello" {
            return None;
        }
        serde_json::from_str(line).ok()
    }
}

/// 握手：连接建立后目标机器发送的第一帧。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Hello {
    /// 该后端二进制的标识（`BUILD_ID`）；是否替换后端据此判断。
    pub build_id: String,
    /// 该机器的架构（`x86_64` / `aarch64` …）。
    pub host_arch: String,
    /// 该后端所属的版本（仓库根目录 `package.json` 的 `version`）；机器页显示的版本号即为它。缺失 ⇒ 版本未知。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub version: Option<String>,
    /// 该后端接受的入方向命令；空 ⇒ 不读取命令。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub commands: Vec<String>,
    /// 可接收但该机器无法执行的命令及原因（见 [`Unavailable`]）；空 ＝ 没有确定无法执行的命令。仅作提示，不作强制限制。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<Unavailable>>")
    )]
    pub unavailable: Vec<Unavailable>,
    /// 启动它的宿主进程传入的环境变量，原样回显（`{名: 值}`，变量列表在后端 `wire::HOST_ECHO_ENVS`）。没有传入任何一项 ⇒ 省略。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<BTreeMap<String, String>>")
    )]
    pub host_env: BTreeMap<String, String>,
    /// typed 命令的形状指纹 `{命令: 8 位十六进制}`（[`crate::shapes::SHAPES`]）。客户端与自己编译进来的那张表比较：
    /// 一致则直接按类型使用，不一致则提示「该机器的后端版本不同」、不发送任何字节。没有 typed 命令 ⇒ 省略。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<BTreeMap<String, String>>")
    )]
    pub shapes: BTreeMap<String, String>,
    /// 每种帧（`hello` 除外）的形状指纹 `{kind: 8 位十六进制}`（[`crate::frame_shapes::FRAMES`]）。客户端与自己编译进来的那张表比较：
    /// 不一致的帧种类不解码、提示一次「该机器的后端版本不同」，其他照常处理。空 ⇒ 省略（即没有任何一种一致）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<BTreeMap<String, String>>")
    )]
    pub frames: BTreeMap<String, String>,
    /// 该机器编译进来的每个插件当前是否启用（[`crate::machines::features::FeatureState`]）：两端据此显示入口。空 ⇒ 省略（旧后端没有该字段）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<crate::machines::features::FeatureState>>")
    )]
    pub features: Vec<crate::machines::features::FeatureState>,
}

/// 会话记录中的一行 —— 携带的是**视图数据**：该行在界面中的表示（`record`，缺失 ＝ 不进入界面、仍占用序号）与其自身的 `cwd`。
///
/// **两个前端共同的契约字段**：`session_id` · `path` · `seq` · `byte_offset` 四个字段在冻结表中（`wire_tests::the_shapes_the_second_frontend_reads_stay_put`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Line<R = Record> {
    /// 会话 id。
    pub session_id: String,
    /// 该会话记录在目标机器上的绝对路径。
    pub path: String,
    /// 该行在本条流中的序号（按文件单调递增）；不是续传键，续传用 `byte_offset`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    /// 该行的通用记录；缺失 ＝ 不进入界面、仍占用序号。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub record: Option<R>,
    /// 该记录自身的工作目录。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cwd: Option<String>,
    /// 本行末尾（含 `\n`）在文件中的**累计原始字节 offset** ＝ 下一行的起点，两端据此续读：
    /// 计 CRLF 的 `\r`、含 `\n`、残行不计；从 N 续读 ⇒ `tail -c +(N+1)`。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub byte_offset: u64,
    /// 该行的核对键（由适配层提供；流的「开始」带同一个值）。没有 ⇒ 不上线。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub rid: Option<String>,
    /// 已启用的插件为该行附加的字段（[`RecordCell`]，同读取记录命令中各行的 `cells`）；没有 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<Vec<RecordCell>>")
    )]
    pub cells: Vec<RecordCell>,
}

/// A new session file appeared.
///
/// 附带 pidfile 元信息（`cwd` · `name` …）；缺失的字段不上线。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionAdded {
    /// 会话 id。
    pub sid: String,
    /// 会话所属的 agent 类型（注册表中该类型的 kind：`"claude"` · `"codex"` …）。每条都携带。
    pub agent_kind: String,
    /// 是否为后台会话（不是用户在终端中交互的会话）。由适配层判断，客户端只读取该字段；只在 `true` 时上线。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub background: bool,
    /// pidfile 记录的 `cwd`：进程的启动目录（客户端用于确认「刚启动的会话已就绪」）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cwd: Option<String>,
    /// 会话的项目目录：会话的启动目录（标签页标题 · 打开工作目录 · 分组都使用它）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub project_dir: Option<String>,
    /// pidfile 里的会话名。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub name: Option<String>,
    /// 可选字段（additive）：该会话 jsonl 在远程机器上的绝对路径（同一 sid 有多个文件时取 mtime 最新者）；发送 `session_added` 时尚未写入首行 ⇒ 缺失。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub path: Option<String>,
    /// 发送 `session_added` 时该会话的完整视图数据。
    pub face: SessionFace,
    /// 该会话的名称（[`NameFace`]，平铺在帧上）。
    #[serde(flatten)]
    pub name_face: NameFace,
    /// 隐藏字段（不占用标签页）；不隐藏 ⇒ 不上线。之后的变化经主题 `session_hidden` 推送。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub hidden: Option<Hidden>,
    /// 〔additive〕该会话所在的容器（见 [`SessionContainer`]）。**无法判断 ⇒ 不上线**（缺失表示「未知」，不是 `none`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub container: Option<SessionContainer>,
    /// 该 claude 进程的 **pid**（始终存在）。不需要它的出口在声明中去掉（`omit: {session_added: ["pid"]}`）。
    pub pid: u32,
}

/// 该会话的记录已读取完成（`session_added` 之后的后台预读已完成）：从该帧起，其 `line` 帧从第 `lines` 行开始连续到达。
///
/// 会话没有记录（刚启动、尚未写入首行）⇒ 两个字段都缺失：之后的行自然从 0 开始全量到达。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionPrimed {
    /// 会话 id。
    pub sid: String,
    /// 已读取完成的记录文件（修改时间最新的那份）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub path: Option<String>,
    /// 该记录当前的完整行数 L（之后第一帧 `line` 的 `seq` 即为它）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub lines: Option<u64>,
}

/// 会话 status 变化（pidfile modify diff；CC 仅状态转换时重写，天然稀疏）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionStatus {
    /// 会话 id。
    pub sid: String,
    /// 该会话当前的完整视图数据。
    pub face: SessionFace,
    /// 该会话的名称（同 `session_added` 中的两个字段；重命名、获得标题 / 第一条消息时也发送该帧）。
    #[serde(flatten)]
    pub name_face: NameFace,
    /// 该会话的记录路径（同 `session_added` 中的对应字段）：在 `session_added` 之后才确定 · 换成了另一个文件 ⇒ 携带最新路径；未变化 ⇒ 不上线。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub path: Option<String>,
}

/// **会话离开「运行中」状态时发送的帧**（仅此一帧）：去向即 `face.life`（可重连 · 已结束〔被取代时带新 sid〕· 记录已不存在）。
/// 目标机器的会话记录更新完成后才发送：在 tmux 中的会话等待移除后的 tmux 观测结果返回，不在 tmux 中的立即发送。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionLeft {
    /// 会话 id。
    pub sid: String,
    /// 离开「运行中」状态后该会话的完整视图数据（生命周期状态在 `face.life`）。
    pub face: SessionFace,
}

/// 该连接因拥塞丢弃过帧：目标机器生成的说明文本（只丢弃了行 · 会话状态已重新同步 · 两者都有）。
/// 丢弃了会话状态类帧时，目标机器紧接着在同一连接上重新全量上报一次当前状态，客户端无需判断、无需重新连接。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Overflow {
    /// 说明文本。
    pub said: Words,
}

/// **入方向命令的响应**。`id` 是客户端提供的不透明字符串，后端**原样回显、不解析**。
///
/// 失败时 `code` · `said` · `detail` · `data` 四个字段即 [`crate::failed::Failed`] 的格式（[`Reply::refused`] 写入 · [`Reply::failed`] 读取），不另定义第二种错误 JSON。成功时前三个字段都省略。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Reply {
    /// 回显请求的 `id`。
    pub id: String,
    /// 成功与否。
    pub ok: bool,
    /// 失败时的错误码（协议级或命令级）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub code: Option<String>,
    /// 失败时的显示文案（不含下层原始错误信息与错误码：它们写入 `detail`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
    /// 失败时「复制详情」的文本行（时刻 · 机器 · 命令 · 错误码 · 原始错误信息），由后端生成、界面原样复制。成功时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub detail: Option<String>,
    /// 命令的返回值（如 `resolve` 的 CommandPlan）。无返回值的命令省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "unknown"))]
    pub data: Option<Value>,
    /// 跟在响应行之后的原始消息体（`files-read-chunk` 读取的数据块）：不进入 JSON、不计入形状指纹，行协议据此写成带消息体的一行
    /// （`resident_client::line`）；读取方读完该行后连同消息体一起放入。不带消息体 ⇒ `None`。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub body: Option<Vec<u8>>,
}

/// 请求成功时返回的结果：响应数据（[`Reply::data`]）＋ 跟在响应行之后的原始消息体（[`Reply::body`]）。
/// 后端分派层的结果与常驻客户端返回给请求方的结果都使用它。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    pub data: Option<Value>,
    pub body: Option<Vec<u8>>,
}

impl From<Option<Value>> for Answer {
    fn from(data: Option<Value>) -> Self {
        Answer { data, body: None }
    }
}

impl Reply {
    /// 失败响应：将失败信息的四个字段原样写入。
    pub fn refused(id: String, f: crate::failed::Failed) -> Reply {
        Reply {
            id,
            ok: false,
            code: Some(f.code),
            said: Some(f.said),
            detail: Some(f.detail),
            data: f.data,
            body: None,
        }
    }

    /// 失败响应中的失败信息（成功 ⇒ `None`）；缺少错误码 ⇒ 兜底码，说明文本 · 详情缺失 ⇒ 空串。
    pub fn failed(&self) -> Option<crate::failed::Failed> {
        (!self.ok).then(|| crate::failed::Failed {
            code: crate::failed::Failed::code_or_fallback(self.code.clone()),
            said: self.said.clone().unwrap_or_default(),
            detail: self.detail.clone().unwrap_or_default(),
            data: self.data.clone(),
        })
    }
}

/// 某个运行中的命令**已被取消**。取消是一条普通命令（`cmd:"cancel"`），不是带外信号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Cancelled {
    /// 被取消命令的 `id`。
    pub id: String,
}

/// **该机器上的某项数据已变化，客户端重新读取**：按主题（[`Topic`]，线上 `topic`）分变体，每个变体只包含该主题携带的字段。
///
/// `key` 指明对象（会话 · 工作区 · 作业 · 机器 · 目录）；`rev` 指明新版本；`body` 是该对象的精简视图数据，类型由该变体定义
/// （超过上限 · 断线后补发 ⇒ 不携带，客户端重新查询）。消息体格式变化 ⇒ 整帧解码失败（两端契约不一致），不交给读取方推断。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "topic", rename_all = "snake_case", deny_unknown_fields)]
pub enum Changed {
    /// 账号清单。
    Accounts {},
    /// 配置文件。
    Profiles {},
    /// 额度记录（消息体 ＝ `quota-read` 的响应）。
    Quota {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::accounts::quota::QuotaRead>,
    },
    /// 某个会话的轮换（`key` ＝ sid）。
    Rotation { key: String },
    /// 策略目录（消息体 ＝ `rotation-strategies` 的响应）。
    RotationStrategies {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::accounts::rotation::RotationStrategiesReply>,
    },
    /// 某个 pb 工作区的计划（`key` ＝ 工作区根目录；`rev` ＝ 新的输出摘要，断线补发时不携带）。
    Plan {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        rev: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<PlanNeeds>,
    },
    /// 某个会话的任务列表（`key` ＝ sid；消息体 ＝ `tasks-list` 的响应）。
    Tasks {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::sessions::record::tasks::TasksList>,
    },
    /// 需手动处理事项可能已变化（`key` ＝ 该会话的 sid；不携带 ＝ 涉及多个会话 / 会话以外的事项，全量重新查询）。
    Needs {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        key: Option<String>,
    },
    /// 一个登录作业已自行结束（`key` ＝ 作业编号）。
    Login {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::accounts::quota::SignInState>,
    },
    /// 本端的机器表。
    Machines {},
    /// 本端连接的某台远程机器的当前状态（`key` ＝ 该机器的名称）。
    Machine {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::machine::MachineState>,
    },
    /// 本端汇总所有机器后生成的文案：首屏文案 ＋ 机器列表计数文案（消息体 ＝ `machine-read` 响应的 `empty`）。
    Empty {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::machine::FleetLines>,
    },
    /// 某个运行中会话的隐藏状态已变化（`key` ＝ sid）。
    SessionHidden {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<HiddenNow>,
    },
    /// 某个正在浏览的目录中有变化（`key` ＝ 该目录的 `WirePath::key`）。
    FilesDir { key: String },
    /// 会话列表可能已变化。
    HistoryList {},
    /// 该机器上的分组数据已变化。
    Groups {},
    /// 某个会话的输入队列（`key` ＝ sid；消息体 ＝ `session-queue-read` 的响应：完整列表）。
    SessionQueue {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::sessions::record::queue::QueueList>,
    },
    /// 桌面端某个草稿的附件栏（`key` ＝ 草稿编号；消息体 ＝ 本机后端生成的附件栏，同 `attach-draft-view` 的响应）。
    Attach {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::sessions::record::attachment::AttachDraftShown>,
    },
    /// 桌面端某个会话的待发送队列（`key` ＝ sid；消息体 ＝ 本机后端生成的数据，同 `outbox-view` 的响应，目标机器在消息体中）。
    Outbox {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::sessions::record::queue::OutboxShown>,
    },
    /// 该机器的屏幕列表可能已变化（不带消息体：客户端重新查询 `screen-list`）。
    Screens {},
    /// 某个会话的译文（`key` ＝ sid；消息体 ＝ `TranslateNow`，`cells` 只包含本次变化的字段）。
    Translate {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        body: Option<crate::translate::TranslateNow>,
    },
}

/// `changed {plan}` 的消息体：该工作区当前的待审阅数（未确认的、不含 agent 向用户提问的事项，同 `plan-read` 的 `needCount`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct PlanNeeds {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub needs: u64,
}

/// `changed {session_hidden}` 的消息体：该会话隐藏字段的当前值（不隐藏 ⇒ `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct HiddenNow {
    pub hidden: Option<Hidden>,
}

impl Changed {
    /// 发生变化的主题。
    pub fn topic(&self) -> Topic {
        match self {
            Changed::Accounts {} => Topic::Accounts,
            Changed::Profiles {} => Topic::Profiles,
            Changed::Quota { .. } => Topic::Quota,
            Changed::Rotation { .. } => Topic::Rotation,
            Changed::RotationStrategies { .. } => Topic::RotationStrategies,
            Changed::Plan { .. } => Topic::Plan,
            Changed::Tasks { .. } => Topic::Tasks,
            Changed::Needs { .. } => Topic::Needs,
            Changed::Login { .. } => Topic::Login,
            Changed::Machines {} => Topic::Machines,
            Changed::Machine { .. } => Topic::Machine,
            Changed::Empty { .. } => Topic::Empty,
            Changed::SessionHidden { .. } => Topic::SessionHidden,
            Changed::FilesDir { .. } => Topic::FilesDir,
            Changed::HistoryList {} => Topic::HistoryList,
            Changed::Groups {} => Topic::Groups,
            Changed::SessionQueue { .. } => Topic::SessionQueue,
            Changed::Attach { .. } => Topic::Attach,
            Changed::Outbox { .. } => Topic::Outbox,
            Changed::Screens {} => Topic::Screens,
            Changed::Translate { .. } => Topic::Translate,
        }
    }

    /// 发生变化的对象；主题不携带 `key` ⇒ `None`。
    pub fn key(&self) -> Option<&str> {
        match self {
            Changed::Needs { key } => key.as_deref(),
            Changed::Rotation { key }
            | Changed::FilesDir { key }
            | Changed::Plan { key, .. }
            | Changed::Tasks { key, .. }
            | Changed::Login { key, .. }
            | Changed::Machine { key, .. }
            | Changed::SessionHidden { key, .. }
            | Changed::SessionQueue { key, .. }
            | Changed::Attach { key, .. }
            | Changed::Outbox { key, .. }
            | Changed::Translate { key, .. } => Some(key),
            _ => None,
        }
    }
}

/// **该机器的运行中会话列表已上报完成**：观测端首次扫描完成、对每个运行中会话发送 `session_added` 之后发送**一次**。
///
/// 无载荷：列表本身即为它之前的各条 `session_added`（同一条有序的流）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionsReplayed {}

/// **运行中会话的记录文件已消失**（被删除 / 被重命名）。每次「存在 → 不存在」只发送一帧。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionFileGone {
    /// 会话 id。
    pub session_id: String,
    /// 消失的记录文件。
    pub path: String,
    /// 显示文案（由后端生成，两端原样显示）。
    pub said: Words,
}

/// **运行中会话的记录文件已被修改，已从头重新读取**（被截短 · 或游标之前的内容被原地改写）。
///
/// 重新读取时照常读取与计数，但不逐行上报；行号从 0 重新计数 ⇒ 下游据该帧将该会话的旧数据全部作废，按 `session_added` 时的方式从尾部读取到第 `lines` 行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionFileReread {
    /// 会话 id。
    pub session_id: String,
    /// 被修改、已从头重新读取的记录文件。
    pub path: String,
    /// 从头重新读取的原因。
    pub why: RereadWhy,
    /// 重新读取后该记录的完整行数 L（之后第一帧 `line` 的 `seq` 即为它）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub lines: u64,
    /// 显示文案（按 `why` 生成，两端原样显示）。
    pub said: Words,
}

/// **批量操作（同一台机器上的复制 · 删除 · 修改权限，两台机器之间的复制）的当前进度**。每一帧都是完整快照；最终结果在该请求的响应中。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct FilesBatch {
    /// 该批量操作的幂等键（发起时传入，后端只作为不透明字符串回填）。
    pub ticket: String,
    /// 已完成的项数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub done: u64,
    /// 总项数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total: u64,
    /// 当前处理的项（相对于根目录的路径）；全部完成后缺失。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub current: Option<WirePath>,
    /// 整组已传输的字节数（只有传输字节的操作上报：两台机器之间的复制）；不上报 ⇒ 缺失。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub bytes_done: Option<u64>,
    /// 整组的总字节数（同 `bytes_done`，两个字段同时存在或同时缺失）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub bytes_total: Option<u64>,
    /// 剩余时间的显示文本（本机后端按该组的平均速度生成，`common::batch_book::left_text`）；无法估计 ⇒ 缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub left_text: Option<String>,
    /// 本机后端代窗口执行的批量操作（`files-batch-run`）额外的字段：标题 · 断开说明行 · 同名冲突询问；其他缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dress: Option<crate::files::batch::BatchDress>,
}

/// 〔「测试连接的进度不许倒退」〕**测试连接的一次进度更新**（仅在 `remote-probe` 运行时出现）。
///
/// `cell` 是后端 `dial::probe::ProbeCell`：已生成的文本 · 语气 · 四个阶段；最后一次更新携带结果（`end`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct Probe {
    /// 本次测试连接的关联标识（由 `remote-probe` 传入，进度帧原样回填，用于对应到订阅）。
    pub ticket: String,
    /// 一次进度：`said` · `tone` · `segs` · `end`（仅最后一次有）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
    pub cell: Value,
}

/// 会话的运行表（主运行之外的子 agent 运行）。表变化时全量发送一次；`ended`：被移出运行表的已结束子 agent 运行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "camelCase")]
pub struct SessionRuns {
    /// 会话 id。
    pub sid: String,
    /// 表中的子 agent 运行（全量）。
    pub runs: Vec<RunInfo>,
    /// 被移出表的已结束子 agent 运行。
    pub ended: Vec<RunEnded>,
    /// 列表的三组（各为 `runs` 中的运行 id，最近有活动的在前）：出口按这三组排列，不按 `state` 分组。
    #[serde(default)]
    pub groups: RunGroups,
    /// 该会话 agent 标签的已生成文本（「agent n · m 在跑」·「agent n」）；表为空 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub summary: Option<Words>,
    /// 目标机器写出该帧的时刻（目标机器时钟，毫秒），同会话视图数据的 `sentAt`：写出时标记（后端 `wire::FrameExit::stamp_at`）；
    /// 接收端换算为本机时间基准后去掉它（[`Frame::received_at`]）。后端内部传递时 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub sent_at: Option<u64>,
}

/// 运行表分成的三组（[`SessionRuns::groups`]）：运行中的全部列出 · 最近结束的至多若干个 · 其余（含状态未知的）。
/// 三组只列出第一层（由主运行启动的，或启动它的运行已不在表中的）；更深层的挂在上一层的 [`RunInfo::kids`] 下。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunGroups {
    pub running: Vec<String>,
    pub recent: Vec<String>,
    pub older: Vec<String>,
    /// 「更早」组的组标题文本（「更早 ×n」），两端原样显示；该组为空 ⇒ 不上线。展开 / 折叠由界面处理。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub older_text: Option<Words>,
    /// 监控面板格子上的 agent 标签（「在跑 · agent n」，n 为运行中组的数量），两端原样显示；没有运行中的 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub running_text: Option<Words>,
    /// 监控面板 peek 列显示的运行（按三组顺序：运行中 ++ 最近 ++ 更早，取前若干个，数量由后端决定）；表为空 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub peek: Option<Vec<String>>,
    /// peek 未列出的剩余数量文本（「+n」）；全部已列出 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub peek_more_text: Option<Words>,
}

/// 一段已生成的文本。随时间变化的部分是动态计时：`text` 中的 `{dur}` 是占位符，出口按（当前时刻 − `from`）用共享的时长格式填入；
/// 没有 `from` ⇒ 整句已生成，原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunLine {
    pub text: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub from: Option<u64>,
}

/// 说明区块（[`RunInfo::explain`]）：解释当前状态的原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunExplain {
    /// 开头字段（状态未知时单独写出状态文本）；其他 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub lead: Option<Words>,
    pub line: RunLine,
    /// 字号较小的补充说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub note: Option<Words>,
    /// 显示［刷新］按钮（状态未知时）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub refresh: bool,
}

/// 末尾的结束行（[`RunInfo::end`]）：状态文本（图标由出口按 `state` 绘制）＋ 一句说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunEndLine {
    pub head: Words,
    pub sub: RunLine,
}

/// 会话记录的**主线外列表**（用户回退重发后留在文件中的旧分支）：这些记录的 `id`。
///
/// **「前 `at` 条不变，其后替换为 `off`」**：变化时才发送，只发送变化的部分；全量时从 `at = 0` 开始、分页切成多帧连续发送。
/// `at` 始终位于段首：起点在第 `at` 条之前的段不变，其后的段替换为 `runs`（客户端不合并段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionBranch {
    /// 会话 id。
    pub sid: String,
    /// 该会话记录在目标机器上的绝对路径。
    pub path: String,
    /// 前若干条不变。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    /// 从第 `at` 条起的记录 `id`（之后没有更多：列表到此结束）。
    pub off: Vec<String>,
    /// 段首位于本帧记录中的段（[`BranchRun`]，`at` 是在完整列表中的下标；`n` 是整段长度，可超出本帧末尾）。
    pub runs: Vec<BranchRun>,
    /// 列表前 `at + off.len()` 条的摘要：客户端在 `stream-watch` 的 `branch` 中原样传回，后端据此判断客户端持有的前缀是否仍然有效。
    pub sum: String,
}

/// 主线外列表中的**一段**（一次 Esc 回退掉的、文件中连续的若干条）：段内记录 ＝ 列表 `off[at..at + n]`，框标题按 `said` 显示。
/// 分段与计数只在后端进行（链索引一处）；`history-branch` 的响应与 `session_branch` 帧格式相同。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BranchRun {
    /// 段首在完整列表中的位置（从 0 开始）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at: u64,
    /// 段内记录数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub n: u64,
    /// 框标题文本（已生成）。
    pub said: Words,
}

/// **一个终端的当前整屏内容**（终端实时预览；在 `terminal-follow` 之后才出现）。
///
/// `view` 与 `terminal-preview` 的响应是同一种视图数据；每帧为整屏而非增量；同时只有一帧在途（客户端确认后才推送下一帧）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct TerminalScreen {
    /// 订阅标识（`terminal-follow` 时由客户端提供，后端只作为不透明字符串回填）。
    pub ticket: String,
    /// 本订阅中的帧序号（从 1 开始连续）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    /// 屏幕内容（同 `terminal-preview` 的响应）。
    pub view: crate::sessions::session::Preview,
    /// 输入方式（同终端列表中的对应字段）：托管终端写当前持有者，持有者变化时即使画面未变也推送一帧；tmux 终端恒为 `shared`。
    pub input: crate::sessions::session::TermInput,
}

/// **终端订阅已停止**（不会再有画面）；后端已丢弃该订阅标识。客户端主动退订时不发送该帧。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct TerminalFollowEnd {
    /// 订阅标识。
    pub ticket: String,
    /// 停止原因（供程序识别）。
    pub why: FollowEnd,
    /// 显示文案（由后端生成，界面原样显示）。
    pub said: String,
}

/// **本机后端转发的其他机器常驻流上的事件**（各机器的常驻流由本机后端管理，`control/feeds.rs`；桌面端只读取本机这一条）。
/// 每条连接先发送其 hello（一行 `line`），然后是该机器流上的帧（`reply` · `cancelled` 以外的，每行一帧），断开时发送一帧 `ended`。
/// 不允许静默丢失：因拥塞丢弃一行 ⇒ 该连接在下一帧之前先收到该机器的一个 `gap`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "what", rename_all = "snake_case", deny_unknown_fields)]
pub enum Relayed {
    /// 该机器流上的一行，原样转发（不构建树、不修改任何字节）。
    Line { machine: String, line: String },
    /// 该机器流上有一行超长、整行被丢弃（或本端转发时因拥塞丢弃了一行）。
    Gap { machine: String },
    /// 该机器的这条连接已断开（下一条连接从其 hello 开始）。
    Ended { machine: String },
    /// 本机后端按该机器的会话列表归并的结果（`control/feeds.rs`）：紧跟在被归并的那一行之后；新连接的流在该机器的 hello 之后收到一份全量。
    Seats {
        machine: String,
        seats: SessionSeats,
    },
    /// 本机后端按该机器的实时卡片面板归并的一处变化（取代该机器流上原始的 `live_card` 行）。
    Live { machine: String, live: LiveNow },
}

impl Relayed {
    /// 所指的机器。
    pub fn machine(&self) -> &str {
        match self {
            Relayed::Line { machine, .. }
            | Relayed::Gap { machine }
            | Relayed::Ended { machine }
            | Relayed::Seats { machine, .. }
            | Relayed::Live { machine, .. } => machine,
        }
    }
}

/// **本连接上某个会话的未读数**：本连接未订阅该会话期间，目标机器推送的需建卡片的行数，以及已生成的文本（只经 [`SessionUnread::counted`] 生成）。
/// 目标机器后端按连接计数（加入订阅列表时清零、移出时从 0 开始计数）；只发给该连接，因拥塞丢失时按「需要重新同步」处理，重新上报的数据中包含当前值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct SessionUnread {
    pub sid: String,
    /// 已生成的文本（超过 99 写「99+」）；缺失 ⇒ 没有未读（不显示）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub said: Option<Words>,
}

impl SessionUnread {
    /// **未读数 ⇒ 显示文本**（全仓库唯一实现）：0 ⇒ 不提供；超过 99 ⇒「99+」。
    pub fn counted(sid: &str, n: u64) -> SessionUnread {
        /// 显示为数字的上限：超过时写「{上限}+」。
        const UNREAD_CAP: u64 = 99;
        let said = match n {
            0 => None,
            n if n > UNREAD_CAP => Some(Words(format!("{UNREAD_CAP}+"))),
            n => Some(Words(n.to_string())),
        };
        SessionUnread {
            sid: sid.to_string(),
            said,
        }
    }
}

/// **某台机器会话列表中变化条目的当前完整数据**（[`Relayed::Seats`] · 本机 [`Frame::SessionSeats`] 的消息体）：桌面端只按它更新本地副本、按它重放，不自行归并。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct SessionSeats {
    /// 变化的条目（`whole` ⇒ 该列表中的全部条目）。
    pub seats: Vec<SessionSeat>,
    /// 该机器已在本连接上报告运行中会话列表上报完成。
    pub listed: bool,
    /// 全量：按它替换本地副本中该机器的全部数据（不在其中的即已不存在）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub whole: bool,
}

/// 某个会话在该列表中的当前完整数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct SessionSeat {
    pub sid: String,
    /// 缺失 ⇒ 该列表中已不再包含它。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub seat: Option<Seat>,
    /// 本连接上它的未读数（同 [`SessionUnread::said`]）；缺失 ⇒ 没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<String>"))]
    pub unread: Option<Words>,
}

/// 运行中（`session_added` 帧，之后的状态更新视图数据 · 标题 · 路径；连同最新的运行表）或已离开（目标机器返回的去向）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "at", rename_all = "snake_case", deny_unknown_fields)]
pub enum Seat {
    Live {
        meta: SessionAdded,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        runs: Option<SessionRuns>,
    },
    Left {
        left: SessionLeft,
    },
}

impl SessionSeat {
    /// 按会话列表中的字段拼成一条（全仓库只经此处）：运行中的在前；都没有 ⇒ 已不存在（未读数照常携带）。
    pub fn of(
        sid: &str,
        live: Option<&SessionAdded>,
        left: Option<&SessionLeft>,
        runs: Option<&SessionRuns>,
        unread: Option<&Words>,
    ) -> SessionSeat {
        let seat = match (live, left) {
            (Some(meta), _) => Some(Seat::Live {
                meta: meta.clone(),
                runs: runs.cloned(),
            }),
            (None, Some(left)) => Some(Seat::Left { left: left.clone() }),
            (None, None) => None,
        };
        SessionSeat {
            sid: sid.to_string(),
            seat,
            unread: unread.cloned(),
        }
    }
}

/// **某台机器实时卡片面板上的一处变化**（[`Relayed::Live`] · 本机 [`Frame::LiveNow`] 的消息体）：变化方式 ＋ 该位置的当前全量数据（订阅丢失过更新时发送全量，桌面端不自行归并）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(deny_unknown_fields)]
pub struct LiveNow {
    pub change: crate::live::LiveChange,
    pub whole: crate::live::LiveCards,
}

// ───────────────────────────── 帧里的零件 ─────────────────────────────

/// 运行中会话当前的活动（与 agent 类型无关的几种状态；由适配层从该 agent 的进程状态转换而来，无法转换 ⇒ 不提供）。
/// 线上通过完整视图数据的 `face.live.activity` 传输。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "snake_case")]
pub enum SessionActivity {
    /// 一轮正在运行。
    Working,
    /// 等待用户处理（批准 · 回答 · 弹窗）。
    NeedsYou,
    /// 空闲，等待下一条输入。
    Idle,
    /// 当前轮次已停止，但其在后台启动的命令仍在运行（运行结束后通常会继续工作）。
    BackgroundWork,
}

/// **会话当前的完整视图数据**（会话三种帧 · 列表行 · 需手动处理行 · 计划 · 会话关系都携带它，嵌入 `face` 字段）：状态点 · 短名称 · 悬停文本 · 状态文本 · 排序 · 可执行的操作。
/// 只由后端一处构造（`SessionFace::of`，由测试 `the_written_faces_are_built_in_one_place_only` 保证）；两端只取同一 sid 的最新一份显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionFace {
    pub dot: SessionDot,
    /// 该会话的生命周期状态（当前活动只存在于「运行中」分支）。
    pub life: Life,
    /// 目标机器不可见时仍然有效（已结束 · 记录已不存在）。
    pub settled: bool,
    /// 短名称（运行中 · 需手动 · 已结束 …）。
    pub name: Words,
    /// 悬停文本。
    pub tip: Words,
    /// 状态文本（静态文本，不含时长）：运行中且记录可读 ⇒ 目标机器按记录生成（正在执行的步骤 · 等待的类型 · 后台状态说明 …）；否则为该状态的固定文本。
    pub line: Words,
    /// 动态计时部分（同一句文本，时长部分保留 `{dur}` ＋ 起点，由出口按当前时刻填入）；没有 ⇒ 不上线，使用 `line`。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub clock: Option<Clock>,
    /// 悬停卡片文本（等待中 ⇒ 等待的步骤 · 运行中 ⇒ 当前步骤 · 空闲 / 后台 ⇒ 最后一条消息）；没有 ⇒ 不上线。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub peek: Option<Words>,
    pub tone: Tone,
    /// 监控面板 · 组内的排序（小的在前）：等待用户 0 · 工作中 1 · 后台 2 · 空闲 / 未知 3 · Claude 已退出 4 · 已结束 / 记录已不存在 5。
    pub order: u8,
    pub can: SessionCan,
    /// 运行时使用账号库中的哪个账号：目标机器后端在发送 `session_added` 时读取会话进程环境判断一次，该会话之后的视图数据（含离开「运行中」后的）都携带它。
    /// 该 agent 类型没有账号库 · 无法判断 · 非实时读取的视图数据（列表行 · 需手动处理行 · 会话关系）⇒ 不上线。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub account: Option<String>,
    /// 等待中的请求（格式同会话信息的 `needs`）：只经状态文本的生成入口（后端 `saying`）填写，界面据此显示回答区块；
    /// 携带它 ⇒ 状态点为等待用户（待处理请求 · 需手动处理）。其他状态 · 不经状态文本生成的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub needs: Option<crate::sessions::asks::needs::Needs>,
    /// 上一条请求的结束方式（格式同会话信息的 `askEnd`，`id` 指明是哪一条）：只经后端 `ended` 入口填写（运行中会话的视图数据，与 `needs` 同时到达），
    /// 界面据此显示回答区块的结束行。该会话尚无已结束的请求 · 又有新的挂起请求 · 不经运行中会话构造的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ask_end: Option<crate::sessions::asks::needs::AskEnd>,
    /// 目标机器写出携带该视图数据的帧的时刻（目标机器时钟，毫秒）：只在写出会话三种帧时标记（后端 `wire::FrameExit::stamp_at`）；
    /// 接收端（本机后端接收其他机器的 · 手机核心）据此将视图数据中目标机器的时刻换算为本机时间基准并去掉它（[`Frame::received_at`]），出口不读取它。后端内部传递的 · 响应中的视图数据 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub sent_at: Option<u64>,
    /// 机器标签：其他机器的会话 ⇒ 该机器的名称（机器表中的键）；本机后端自己构造的视图数据 ⇒ 不上线。只经后端 `wire::stamp::Received::from_machine`
    /// 标记：本机后端接收其他机器的会话三种帧时 · 该机器断开后转为未知状态的视图数据转发之前（`control::feeds`）。出口据此显示机器标签，不按来源区分本机与远程；
    /// 尚未收到视图数据的标签页不显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub machine: Option<String>,
}

/// 动态计时文本：其中的 `{dur}` 填入 当前时刻 − `from`（epoch ms），由出口的统一读取入口填写。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "FactsClock",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")
    )
)]
pub struct Clock {
    pub text: Words,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub from: u64,
}

/// **会话的生命周期状态**（线上只在此处表示是否运行中）：`{is: "live", activity?}`（能判断当前活动时才携带）·
/// `{is: "reconnectable"}` 程序已退出、tmux 会话仍在 · `{is: "ended", by?}` 进程已不存在（被取代 ⇒ `by` 为取代它的会话）·
/// `{is: "gone"}` 已结束、记录也已不存在 · `{is: "unclear"}` 未知（无法判断 · 目标机器不可见）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Life {
    Live {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        activity: Option<SessionActivity>,
    },
    Reconnectable,
    Ended {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        by: Option<String>,
    },
    Gone,
    Unclear,
}

/// 会话状态点（线上名称与界面状态点使用同一套）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "kebab-case")]
pub enum SessionDot {
    Running,
    /// 待处理请求：等待用户处理、挂起的请求可在界面中回答（会话信息 `needs.ask` 存在）。与 `needs-you` 同为等待用户，区别是可在此处回答。
    Asks,
    /// 需手动处理：等待用户处理、界面无法回答（`needs.ask` 为空，说明在 `manualText`）；状态文本尚未计算出时也使用它。
    NeedsYou,
    Background,
    Idle,
    Exited,
    Ended,
    Gone,
    Unknown,
}

impl SessionDot {
    /// 表示等待用户的状态点：待处理请求（界面可回答）与需手动处理（界面无法回答）。界面按由它生成的 `WAITING_DOTS`（`generated/judgment-rules.ts`）查询，不另写一份。
    pub const WAITING: [SessionDot; 2] = [SessionDot::Asks, SessionDot::NeedsYou];

    /// 该状态点表示等待用户（在 [`Self::WAITING`] 中）。Rust 端据此判断。
    pub fn waits_for_human(self) -> bool {
        Self::WAITING.contains(&self)
    }
}

/// 该会话当前可执行的操作（界面按 `can` 决定是否禁用、按 `why` 显示原因，不自行判断）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct SessionCan {
    /// 关闭其标签页。
    pub close: CanClose,
    /// 恢复（启动一个新进程继续该记录）。
    pub resume: Allow,
    /// 前置：将其所在的外部终端窗口切换到前台（标签页行末 ↗ · 右键菜单 · 会话头部 · 快捷键）。运行中 · 正在读取记录 · 程序已退出但 tmux 会话仍在 ⇒ 可以，
    /// 与宿主类型无关（本机会话与远程会话相同：远程会话的窗口是查看端上运行 ssh 的终端）；查看端的桌面端能否前置窗口由其自行判断，不在此处表达。
    pub front: Allow,
    /// 在终端里打开：另开一个终端窗口附加到其所在的终端（tmux 会话 · 托管终端）。不在宿主中 · 所在位置未知（终端列表中没有运行它的行）·
    /// 已结束 · pidfile 表明无法附加 ⇒ 不可以。
    pub attach: Allow,
    /// 查看其终端：在查看端打开其终端页（桌面底部抽屉 · 手机终端屏幕），见 [`CanView`]。
    pub view: CanView,
    /// 程序已退出、tmux 会话仍在 ⇒ 附加到会话。
    pub reattach: Allow,
    /// 换模型（`session-model`）。
    pub model: Allow,
    /// 切换权限模式（`session-permission`）。
    pub permission: Allow,
    /// 停止当前轮次（向该会话发送 Esc）：只在一轮正在运行时可用。
    pub stop: Allow,
    /// 发送消息（消息流下方的输入框，`session-queue-put`）：在终端宿主中运行 · 目标机器不可见（进入待发送队列）· 已结束但可恢复（先恢复再发送）⇒ 可以，
    /// `hint` 为输入框的占位文本；不在任何宿主中（非 cc-monitor 启动的）· 程序已退出 · 记录已不存在 · 未知 ⇒ 不可以，`why` 已生成。界面原样显示，不另行判断。
    pub say: CanSay,
    /// 结束会话（右键菜单 · 多选 · 终端列表 · 占位页使用同一个确认对话框，提交 `sessions-stop`）：运行中且在终端宿主中（无法判断所在位置 ⇒ 提交后由目标机器确认）·
    /// 程序已退出但 tmux 会话仍在 ⇒ 可以；不在任何宿主中 · 已结束 · 记录已不存在 · 未知 · 不可见 ⇒ 不可以，`why` 已生成。
    pub end: Allow,
}

/// 某项操作当前是否可执行：`{can: "yes"}` · `{can: "no", why: 已生成的原因文本}`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "can", rename_all = "snake_case")]
pub enum Allow {
    Yes,
    No { why: Words },
}

/// 能否发送消息：`{can: "yes", hint: 输入框的占位文本}` · `{can: "no", why: 已生成的原因文本}`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "can", rename_all = "snake_case")]
pub enum CanSay {
    Yes { hint: Words },
    No { why: Words },
}

/// 能否关闭：`quiet` × · 中键 · W · 批量操作都可关闭 · `menu` 只能在右键菜单中关闭（目标机器不可见时界面自行使用的取值）· `no`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "can", rename_all = "snake_case")]
pub enum CanClose {
    Quiet,
    Menu,
    No { why: Words },
}

/// 能否查看其终端：`{can: "yes", said: 悬停文本, open: 打开的目标}` · `{can: "no", why: 已生成的原因文本}`（禁用状态，悬停 / 长按时显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "can", rename_all = "snake_case")]
pub enum CanView {
    Yes { said: Words, open: TermOpen },
    No { why: Words },
}

/// 在本端打开哪个终端：`attach` 附加到其所在的终端（`terminal` ＝ `terminals-list` 中对应行的句柄；容器不带句柄 ⇒ 缺失）·
/// `resume` 其终端已不存在：先恢复再打开。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TermOpen {
    Attach {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        terminal: Option<String>,
    },
    Resume,
}

/// **会话名称的两个字段**（`session_added` · `session_status` 都携带它，平铺在帧上；一轮结束时的通知标题也读取它）：
/// `label` ＝ 名称（与历史列表 · 全文搜索使用同一函数计算）；`title` ＝ 已生成的整行标题（项目 · 分叉 · 后台等标记 · 名称），界面原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
pub struct NameFace {
    pub label: Words,
    pub title: Words,
}

/// 终端所在的宿主类型（线上 `host`）。容器字段（[`SessionContainer`]）与 `terminals-list` 每一行的 `host` 使用同一套取值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "snake_case")]
pub enum TerminalHost {
    Tmux,
    /// 由 cc-monitor 自己持有伪终端的终端（后端 `host/managed.rs` 上报的行）。
    Managed,
}

impl TerminalHost {
    /// 线上取值（`terminals-list` 的 `host` 字段是字符串，从这里取）。
    pub const fn as_wire(self) -> &'static str {
        match self {
            TerminalHost::Tmux => "tmux",
            TerminalHost::Managed => "managed",
        }
    }
}

/// `session_added` 的 `container`：**该运行中会话所在的容器**，取值与 `terminals-list` 相同。
///
/// 线上是对象：`{"host":"tmux","terminal":"tmux-3-7"}` · `{"host":"managed","terminal":"<id>"}` · `{"host":"none"}`。
/// 在 tmux 中的会话，claude 退出后终端仍在（「可重连」）；托管终端中的与不在宿主中的，只能 resume。`terminal` 是 `terminals-list` 中对应行的句柄；标记时无法计算 ⇒ 不写该字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(tag = "host", rename_all = "snake_case")]
pub enum SessionContainer {
    /// 在 tmux 终端中（`TMUX_PANE` 格式已校验、tmux 能识别该 pane）。
    Tmux {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        terminal: Option<String>,
    },
    /// 在托管终端中（进程环境中的 `CCM_HOST` 能识别该托管终端，`terminal` 是其句柄）。claude 退出后终端随之关闭 ⇒ 没有「可重连」状态。
    Managed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        terminal: Option<String>,
    },
    /// 环境可读取、不在任何宿主中。
    None,
}

/// `hello.unavailable` 的一项 —— **该命令可以接收，但在该机器上无法执行，以及原因**
///（用户的决定：无法执行的操作事先协商）。
///
/// # 为什么是一张**负向**表（这是本结构最关键的设计决定，不是风格偏好）
///
/// 已有的两个字段（`emits` · `commands`）都是**正向**列表。正向列表在这里**结构上无法表达「什么都无法执行」**：
/// additive 要求空表省略（`skip_serializing_if`），而「省略」必须等同于**旧后端的语义**。
/// 于是正向表的空集只有两种解读，两种都有问题：
/// ① 空=「全部无法执行」⇒ 每台旧后端都变成「什么都不能执行」，功能全部消失；
/// ② 空=「全部可以执行」⇒ 一台**确实什么都无法执行**的机器无法表达这一点。
/// 负向表没有这个两难：**空 = 没有确定无法执行的命令** ——
/// 这**正是现有的语义**（客户端照常发送、执行时由命令级 code 兜底），旧后端自然符合。
///
/// # 为什么 `code` 与**调用时**的错误码使用同一取值空间
///
/// 「无法执行」**已经**有表达方式，只是发生在调用之后：`kill`/`launch` 返回 `no_tmux`
/// （`control/sessions/terminals/kill.rs` · `control/sessions/terminals/gate.rs` · `control/sessions/launch/mod.rs`），`bus-*` 返回 `not_installed`。
/// 若事前提示另定义一套取值，客户端就要维护**两张**「错误码到显示文案」的映射表 ——
/// 而 monitor 侧的映射表已经存在（`backend/control/backend_launch.rs` 等三处「远端未安装 tmux」）。
/// ⇒ 复用同一套 code，**事前与事后提示相同，只是更早出现**。
/// 这一点由测试 `main_fourth_face_tests.rs::the_declared_code_is_one_the_registry_already_declares` 保证：
/// 本表只允许使用 `commands_in(FEATURES)` 中该命令**自己注册过**的 code。
///
/// # 禁用说明（`said`）由谁生成
///
/// 由本机后端生成：发送本机 hello · `resync` 响应时填本机名称，转发其他机器的 hello · `resync` 响应时替换为该机器的名称（都经 `copy_core::unavailable`）；
/// 桌面端与界面原样显示，不按错误码取文案。**需要诊断细节时执行实际调用**，其 `said` 更详细。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Unavailable {
    /// 命令名 —— 取值空间与 `Hello.commands` **相同**（`inbound::command_names`）。
    /// ⚠ 它**必须**同时出现在 `commands` 中：本表表达的是「可接收但无法执行」，
    /// 「完全不接收」由不在 `commands` 中表达（客户端 `accepts()` 不发送任何字节）。
    pub command: String,
    /// 无法执行的原因 —— **即实际调用时会返回的命令级 code**（如 `no_tmux`）。
    pub code: String,
    /// 禁用时的说明文本（包含机器名、不显示错误码），由本机后端生成（见上「禁用说明由谁生成」）。
    pub said: String,
}

/// 推送主题（线上 `changed.topic`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// 该机器的账号列表（账号 manifest 被改写）。列表中每个账号的「5h」字段随额度变化：该字段变化时推送的是 [`Topic::Quota`]。
    Accounts,
    /// 该机器的配置文件（`~/.cc-monitor/profiles.toml`）。
    Profiles,
    /// 该机器额度记录中可显示的字段。
    Quota,
    /// 该机器上某个会话的轮换（`key` ＝ sid）：会话本身 · 其使用的策略 · 相关信息发生变化。
    Rotation,
    /// 该机器的策略目录 · 本机使用的策略 · 哪些会话在账号池中。
    RotationStrategies,
    /// 该机器上某个 pb 工作区的计划（`key` ＝ 工作区根目录，`rev` ＝ 新的输出摘要，与本地副本相同 ⇒ 无需查询；
    /// `body` ＝ `{needs}`：该工作区当前的待审阅数，未确认的、不含 agent 向用户提问的事项，同 `plan-read` 的 `needCount`）。
    Plan,
    /// 该机器上某个会话的任务列表（`key` ＝ sid）。
    Tasks,
    /// 该机器的需手动处理事项可能已变化（`key` ＝ sid：该会话的请求被挂起 · 撤回 · 回答 · 「无人回答时自动回答」设置变化 · 进入或离开等待状态 · 离开「运行中」，
    /// 重新查询 `sessions-needs` 与该会话的 `history-facts`；不带 `key` ＝ 会话以外的事项（账号需要登录 · MCP 需要登录 · 登录作业已结束）或计划的待审阅数变化，重新查询 `sessions-needs`）。
    Needs,
    /// 一个登录作业已自行结束（`key` ＝ 作业编号；`body` ＝ `{state: done | failed, said?, detail?}`）。只推送给发起它的连接。
    Login,
    /// 本端的机器表（`machines.json` 被改写；重新查询 `machines-read`）。
    Machines,
    /// 本端连接的某台远程机器的当前状态（`key` ＝ 该机器的名称；`body` ＝ 该机器的视图数据 `MachineState`；丢失时重新查询 `machine-read`）。
    Machine,
    /// 本端汇总所有机器后生成的文案（首屏文案 ＋ 机器列表计数文案；`body` ＝ `FleetLines`，由各机器的视图数据与上报完成状态汇总生成；丢失时重新查询 `machine-read`）。
    Empty,
    /// 该机器上某个运行中会话的隐藏状态已变化（`key` ＝ sid；`body` ＝ `{hidden}`：隐藏字段，不隐藏 ⇒ `null`）：
    /// 由注解 · 该机器偏好 · 会话关系变化后判定。不重新读取整个列表，收到即替换（丢失时重新查询 `history-list {sid}` 的对应行）。
    SessionHidden,
    /// 该机器上某个正在浏览的目录中有变化（`key` ＝ 该目录的 `WirePath::key`；目录列表由 `files-browse` 提交）：
    /// 正在显示该目录的页面带着本地版本标记重新查询 `files-ls`，只获取变化的行。
    FilesDir,
    /// 该机器的会话列表可能已变化（会话增减 · 名称 / 状态变化 · 记录增长 · 注解 · 隐藏规则；同一会话在该机器返回下一份列表之前只通知一次）：
    /// 正在显示列表的页面带着本地版本标记重新查询 `history-list`（远程机器由本机后端带 `fresh` 同步），只获取变化的行。
    HistoryList,
    /// 该机器上的分组数据已变化（含该机器会话的分组被重命名 · 解散，或该机器会话加入 / 离开分组 · 固定状态变化）：正在显示分组的页面重新查询本机后端 `groups-read`。
    Groups,
    /// 该机器上某个会话的输入队列已变化（`key` ＝ sid；`body` ＝ 完整列表，同 `session-queue-read` 的响应）：加入 · 撤回 · 发送 · 标记未送达，
    /// 由任一端加入的都计入。各端只按这一份显示队列，不各自记录；超过上限不带消息体 ⇒ 重新查询 `session-queue-read`。
    SessionQueue,
    /// 桌面端某个草稿的附件栏已变化（`key` ＝ 草稿编号；`body` ＝ 本机后端生成的附件栏，同 `attach-draft-view` 的响应）：
    /// 界面只按这一份显示 chip；超过上限不带消息体 ⇒ 重新查询 `attach-draft-view`。
    Attach,
    /// 桌面端某个会话的待发送队列已变化（`key` ＝ sid；`body` ＝ 本机后端生成的数据，同 `outbox-view` 的响应，目标机器在消息体中）：
    /// 加入 · 移除 · 开始发送 · 送达 · 撤回 · 目标机器断开或连接；界面只按这一份显示待发送队列；超过上限不带消息体 ⇒ 重新查询 `outbox-view`。
    Outbox,
    /// 该机器的屏幕列表可能已变化（屏幕数据目录增减 · 元数据写入 · 输入控制获取或释放；watcher 监视数据目录的 `screens/`，一批变化合并为一帧）：
    /// 不带消息体，正在显示屏幕的页面重新查询 `screen-list`。
    Screens,
    /// 该机器上某个会话的译文已变化（`key` ＝ sid；`body` ＝ `TranslateNow`：是否开启翻译 · 目标语言 · 本次变化的字段）：
    /// 一次翻译返回（成功或失败）· `translate-set` · 切换目标语言时各推送一帧；可以丢失，丢失 · 超过上限不带消息体 ⇒ 带上当前显示的段落重新查询 `translate-want`。
    Translate,
}

/// [`Frame::SessionFileReread`] 的「从头重新读取的原因」。线上为两个字面量。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "snake_case")]
pub enum RereadWhy {
    /// 文件变短（比读取过的最大长度还短）。
    Truncated,
    /// 未变短，但游标之前的内容被原地改写（末尾指纹不一致）。
    Rewritten,
}

/// 终端订阅停止的原因（[`Frame::TerminalFollowEnd`] 的 `why`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "snake_case")]
pub enum FollowEnd {
    /// 该终端已不存在（窗格 / tmux 会话已关闭）。
    Gone,
    /// 监视它的通道已断开（tmux 控制模式客户端已退出、截屏失败），终端可能仍存在。
    Lost,
    /// 屏幕内容超过单帧上限。
    TooBig,
}

/// 被移出运行表的一个已结束子 agent 运行（[`Frame::SessionRuns`] 的 `ended` 一项）：标识 · 启动它的工具调用 · 最终状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunEnded {
    pub run: String,
    pub tool: String,
    pub state: RunState,
    /// 最终状态的已生成文本（同 [`RunInfo::status_text`]）。
    #[serde(default)]
    pub status_text: Words,
}

/// 子 agent 运行的当前状态（[`Frame::SessionRuns`] 的一项）。三个时刻是自 1970 年起的毫秒数（记录中写明的时刻；记录中没有 ⇒ 读取到它的时刻）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct RunInfo {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub kind: Option<String>,
    /// 启动它的工具调用（父侧 id）；尚未关联 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub tool: Option<String>,
    /// 启动它的子 agent 运行；由主运行启动（或尚未关联到启动它的调用）⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub parent: Option<String>,
    pub state: RunState,
    /// 状态的已生成文本（运行中 · 完成 · 失败 · 已中止 · 状态未知）：出口原样显示，不按 `state` 选择文案。在输出帧时生成（`observe::runs`）。
    #[serde(default)]
    pub status_text: Words,
    /// 结束后的耗时文本（「用时 6m」：`ended_ms` − `started_ms`，两端时刻都已确定）；运行中 · 状态未知 · 缺少任一端 ⇒ 不上线。在输出帧时生成，出口原样显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub took_text: Option<Words>,
    /// 名称的已生成文本：`label`，没有 ⇒ 通用名称（「agent」）。
    #[serde(default)]
    pub label_text: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last: Option<RunDid>,
    /// `last` 的已生成文本（写回复中 · 思考中 · 调用 X）；没有 `last` ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub last_text: Option<Words>,
    /// 正在等待结果的工具（其最近一条记录是尚未获得结果的工具调用，且仍在运行）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub waiting: Option<String>,
    /// 开始：启动它的那条记录（未找到 ⇒ 其自身最早的一条）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub started_ms: Option<u64>,
    /// 「开始时间」文本（`started_ms` 按查看端时区显示的时刻，推送时按该流的时区生成，[`Frame::stamp`]；界面原样显示、不换算）：信息行的第一部分。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub started_text: Option<String>,
    /// 最近活动：其自身最近一条记录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub active_ms: Option<u64>,
    /// 产生该结果的原因（运行中 ⇒ 不上线）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<RunWhy>,
    /// 以失败结束时的原始错误信息（可获取时才有；至多 `observe::runs::ERROR_CHARS` 个字符）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub error: Option<String>,
    /// 启动方未等待它、继续执行自己的任务（后台启动；否则不上线）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub background: bool,
    /// 信息行的各部分（已运行 · 用时 · 最近 · 工具 ×n · agent ×n · 后台启动；「开始时间」在 `started_text`）；一部分都没有 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<RunLine>>"))]
    pub facts: Vec<RunLine>,
    /// 说明（运行中且未在等待 ⇒ 不上线）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub explain: Option<RunExplain>,
    /// 结束行（运行中 ⇒ 不上线）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub end: Option<RunEndLine>,
    /// 其挂起的待处理请求（格式同会话信息的 `needs`，取最早挂起的一条）；没有 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub needs: Option<crate::sessions::asks::needs::Needs>,
    /// 由它直接启动、仍在表中的子 agent 运行（按开始顺序）：agent 页据此将它们挂在其下；没有启动过 ⇒ 不上线。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub kids: Vec<String>,
    /// 折叠时显示的文本（「下面 n 个 · m 个在跑」，统计其下整棵子树）；没有启动过 ⇒ 不上线。在输出帧时生成，出口原样显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub kids_text: Option<Words>,
    /// 页面打开时其子项是否展开：第一层展开，第二层起折叠；下层有活动也不改变。之后的展开 / 折叠由界面处理、不保存（页面关闭后重新打开时恢复为该值）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub kids_open: bool,
}

/// 子 agent 运行的五种状态。三种结束状态以启动方的报告为准（子记录自己写出最终结果也算，以先到者为准）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    #[default]
    Running,
    Done,
    Failed,
    /// 被中止。
    Stopped,
    /// 没有任何结束信号、子记录长时间未更新（`observe::runs::STALE_AFTER`）：不视为运行中。
    Unknown,
}

/// 子 agent 运行产生该结果的原因（[`RunInfo::why`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "lowercase")]
pub enum RunWhy {
    /// 由启动方报告（已获得结果 / 已收到结束通知）。
    Reported,
    /// 其自身的记录写出了最终结果。
    Own,
    /// 没有结束信号、其记录长时间未更新（状态未知）。
    Quiet,
    /// 启动它的会话已退出，无法再收到结束信号（状态未知）。
    Orphaned,
}

/// 运行最近的活动（通用取值；某种 agent 的哪类记录对应哪种活动由该 agent 的适配层判断）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum RunDid {
    /// 正在写回复。
    Say,
    /// 正在思考。
    Think,
    /// 调用了一个工具。
    Tool { name: String },
}

// ═══ 收下那一侧：那台的时刻换成本机起点（只这一份）════════════════════════════════════════════════════
// 那台写出带时刻的东西那一下盖 `sentAt`（那台的钟）；收下的那一端（本机后端收别台的 · 手机核心收它直连的那台）收下那一刻照
// [`here_of`] 把那台的时刻换成本机的、去掉 `sentAt`，之后交出去的都是本机的时刻：界面只算「此刻 − from」，不另写换算式。

/// 将目标机器的时刻 `t` 换算为本机时刻：本机接收时刻 `now` −（目标机器发送时刻 `sent` − `t`）。相减的两个时刻都在目标机器时钟上，不用本机时钟减目标机器的时刻。
/// 时刻换算只经此处（后端 `wire::stamp` · 手机核心 `resident` 都使用它）。
pub fn here_of(t: u64, sent: u64, now: u64) -> u64 {
    now.saturating_sub(sent.saturating_sub(t))
}

impl<R> Frame<R> {
    /// 将接收到的帧换算为本机时间基准（`now` ＝ 接收时刻）：会话三种帧（`session_added` · `session_status` · `session_left`）视图数据中的
    /// `clock.from` · `needs.sinceMs`；运行表（`session_runs`）每个运行的 `started_ms` · `active_ms` · 信息行各部分 · 说明 · 结束行的 `from` ·
    /// 待处理请求的 `sinceMs`（`started_text` 是目标机器生成的时刻文本，不修改）。换算后去掉 `sentAt`；不带 `sentAt` 的 · 其他帧保持原样。
    pub fn received_at(mut self, now: u64) -> Self {
        match &mut self {
            Frame::SessionAdded(x) => rebase_face(&mut x.face, now),
            Frame::SessionStatus(x) => rebase_face(&mut x.face, now),
            Frame::SessionLeft(x) => rebase_face(&mut x.face, now),
            Frame::SessionRuns(x) => rebase_runs(x, now),
            _ => {}
        }
        self
    }
}

/// 将视图数据中目标机器的时刻换算为本机时间基准（[`Frame::received_at`] 的实现）：不带 `sentAt` ⇒ 保持原样。
fn rebase_face(face: &mut SessionFace, now: u64) {
    let Some(sent) = face.sent_at.take() else {
        return;
    };
    let here = |t: u64| here_of(t, sent, now);
    if let Some(c) = &mut face.clock {
        c.from = here(c.from);
    }
    if let Some(n) = &mut face.needs {
        n.since_ms = n.since_ms.map(here);
    }
}

/// 将运行表中目标机器的时刻换算为本机时间基准（[`Frame::received_at`] 的实现）：不带 `sentAt` ⇒ 保持原样。
fn rebase_runs(runs: &mut SessionRuns, now: u64) {
    let Some(sent) = runs.sent_at.take() else {
        return;
    };
    let here = |t: u64| here_of(t, sent, now);
    for r in &mut runs.runs {
        r.started_ms = r.started_ms.map(here);
        r.active_ms = r.active_ms.map(here);
        let lines = r
            .facts
            .iter_mut()
            .chain(r.explain.as_mut().map(|e| &mut e.line))
            .chain(r.end.as_mut().map(|e| &mut e.sub));
        for l in lines {
            l.from = l.from.map(here);
        }
        if let Some(n) = &mut r.needs {
            n.since_ms = n.since_ms.map(here);
        }
    }
}

/// 接收到的 `history-turns` 响应（带 `turns`、`sentAt` 为数值，即目标机器响应的时刻）⇒ 过程行右端部分（`turns[].folds[].span`）的 `from` · `to`
/// 分别换算为本机时间基准，并去掉 `sentAt`。没有起点的部分 · 不带 `sentAt` 的 · `sentAt` 不是数值的 · 格式不符的响应保持原样。
/// 接收端只转发、不解码为类型（目标机器的格式原样传递），此函数只修改这几个字段。
pub fn received_turns(reply: &mut Value, now: u64) {
    let Some(obj) = reply.as_object_mut() else {
        return;
    };
    let Some(sent) = obj.get("sentAt").and_then(Value::as_u64) else {
        return;
    };
    if !obj.get("turns").is_some_and(Value::is_array) {
        return;
    }
    obj.remove("sentAt");
    let here = |t: u64| here_of(t, sent, now);
    let Some(turns) = reply.get_mut("turns").and_then(|t| t.as_array_mut()) else {
        return;
    };
    let folds = turns
        .iter_mut()
        .filter_map(|t| t.get_mut("folds").and_then(|f| f.as_array_mut()))
        .flatten();
    for span in folds.filter_map(|f| f.get_mut("span")) {
        for k in ["from", "to"] {
            if let Some(slot) = span.get_mut(k) {
                if let Some(t) = slot.as_u64() {
                    *slot = here(t).into();
                }
            }
        }
    }
}

/// 接收到的 `sessions-needs` 响应：将等待中会话各项的 `needs.sinceMs` 换算为本机时间基准，并去掉 `sentAt`；不带 `sentAt` 的保持原样。
pub fn received_needs(list: &mut crate::sessions::asks::needs::NeedsList, now: u64) {
    use crate::sessions::asks::needs::NeedsItem;
    let Some(sent) = list.sent_at.take() else {
        return;
    };
    for item in &mut list.items {
        if let NeedsItem::Session { session, .. } = item {
            session.needs.since_ms = session.needs.since_ms.map(|t| here_of(t, sent, now));
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/frame_tests.rs"]
mod tests;
