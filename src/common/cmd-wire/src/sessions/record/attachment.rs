//! 聊天中随消息发送的附件：`session-attachment-check` · `session-attachment-commit` · `session-attachment-drop` 三条命令的请求参数与响应，
//! 以及在记录中识别出的附件项（[`Attachment`]，随 `said` 记录一起输出）。两端共用同一份定义：后端按这里的类型返回，界面使用导出的类型，手机按生成的类解码。
//! 输入框上方附件栏的几种格式也定义在这里：`chunk_core::attach` 根据当前的 [`AttachWant`] 生成，`face_core::attach` 写成 [`AttachFace`]；手机核心与 Kotlin 之间接口的格式定义在 `phone`。
//! 附件在会话所在机器上的存放结构（`.ccm-attach/<编号>/<原名>`）定义在这里的 [`layout`]：写入方（文件管理）与识别方（适配层 · faces）
//! 都引用契约包、彼此零依赖；线上只传编号与该机器写好的路径。按编号到磁盘上找回原名的逻辑在 faces（`faces::sessions::session_send`）。

use serde::{Deserialize, Serialize};

/// 聊天附件在会话所在机器上的存放位置：`<工作目录>/.ccm-attach/<编号>/<原名>`，每份附件一个编号目录（保留原名，两份同名也不冲突）。
/// 编号 `<MMDD-HHMM>-<4 位小写十六进制>`：写入时该机器时钟上的月日时分 ＋ 四位随机后缀。这里只定义命名与解析，不访问磁盘。
pub mod layout {
    /// 附件目录相对工作目录的名字。
    pub const DIR: &str = ".ccm-attach";

    /// 附件目录中自带的忽略规则文件：只有一行 `*`（整个目录不纳入 git，不改动用户自己的 `.gitignore`）。
    pub const GITIGNORE: &str = ".gitignore";
    pub const GITIGNORE_BODY: &str = "*\n";

    /// 编号的长度（`MMDD-HHMM-xxxx`）。
    pub const ID_LEN: usize = 14;

    /// 编号：`month`/`day`/`hour`/`minute` 是该机器时钟上的时刻，`tail` 是后缀。
    pub fn id_of(month: u32, day: u32, hour: u32, minute: u32, tail: u16) -> String {
        format!("{month:02}{day:02}-{hour:02}{minute:02}-{tail:04x}")
    }

    /// 这个名称是否为一个编号（只识别 [`id_of`] 能生成的格式：其他名称一律不处理）。
    pub fn is_id(s: &str) -> bool {
        let b = s.as_bytes();
        b.len() == ID_LEN
            && b.iter().enumerate().all(|(i, c)| match i {
                4 | 9 => *c == b'-',
                0..=8 => c.is_ascii_digit(),
                _ => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
            })
    }

    /// 一份附件相对工作目录的路径。
    pub fn rel_of(id: &str, name: &str) -> String {
        format!("{DIR}/{id}/{name}")
    }

    /// 一段路径 ⇒ 它指向的附件（编号, 原名）：相对工作目录（`.ccm-attach/<编号>/<原名>`）或绝对路径（`…/.ccm-attach/<编号>/<原名>`）都识别；
    /// 编号格式不对、原名不是恰好一段时为 `None`。
    pub fn parse_rel(s: &str) -> Option<(&str, &str)> {
        let lead = format!("{DIR}/");
        let mid = format!("/{DIR}/");
        let rest = match s.strip_prefix(&lead) {
            Some(r) => r,
            None => &s[s.rfind(&mid)? + mid.len()..],
        };
        let (id, name) = rest.split_once('/')?;
        (is_id(id) && !name.is_empty() && !name.contains('/') && name != "." && name != "..")
            .then_some((id, name))
    }
}

use crate::files::{FileClass, Sha256Expect, Sha256Hex};

/// 开始上传前查询一次的一份附件：名称 · 大小 · 是否为目录（本机文件的信息）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachItem {
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub dir: bool,
}

/// `session-attachment-check`：该草稿中的全部附件（已上传完的也列入，按草稿中的顺序），开始上传前查询该机器是否接受。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionAttachmentCheckReq {
    pub sid: crate::Sid,
    pub items: Vec<AttachItem>,
}

/// 一份附件不被接受的原因（闭集）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum AttachRefused {
    /// 是目录（只接受文件）。
    IsDir,
    /// 该文件超过单个文件的大小上限。
    TooBig,
    /// 该消息中排在它前面的附件已达到数量上限。
    TooMany,
    /// 该消息加上它超过单条消息的总量上限。
    TooMuch,
    /// 会话所在机器的附件目录空间不足。
    DirFull,
    /// 会话的工作目录不可写（不回退到其他位置）。
    NotWritable,
    /// 该机器找不到这条会话的工作目录。
    NoSession,
}

/// 单份附件的结果：接受时为 `ok: true`；不接受时为原因 ＋ 该机器写好的说明。无论是否接受都带类别（chip 上的类别文字）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachVerdict {
    pub ok: bool,
    /// 按名称判定的类别（目录为文件夹；后端 `common/file_class.rs` 的 `class_of_name`）。
    pub class: FileClass,
    /// 类别名称（由该机器写好，与文件管理「类型」列的用词相同）：chip 上的类别文字。
    pub class_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub why: Option<AttachRefused>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub said: Option<String>,
}

/// `session-attachment-check` 的响应：逐份给出，与请求参数顺序、数量相同。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionAttachmentCheckReply {
    pub items: Vec<AttachVerdict>,
}

/// `session-attachment-commit`：把暂存区中上传完的文件（`<key>.part`；给了 `chunks` 时先把 `<key>.<seq>.chunk` 拼接起来）写入会话工作目录下的附件目录；带幂等键（`key` 即编号）：同一个键重复提交时原样返回上一次写入的结果，不另建目录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionAttachmentCommitReq {
    pub sid: crate::Sid,
    pub key: String,
    /// 原名（一段，需符合该机器的命名规则）。
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub chunks: Option<u64>,
    pub expect: Sha256Expect,
}

/// 已写入的附件：编号（发送消息时只传它）· 原名 · 在该机器上的绝对路径 · 相对工作目录的路径 · 大小 · 摘要 · 类别。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionAttachmentCommitReply {
    pub id: String,
    pub name: String,
    pub path: String,
    pub rel: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    pub sha256: Sha256Hex,
    pub class: FileClass,
}

/// `session-attachment-drop`：移除一份附件（草稿上点 ✕）：该机器删除对应的附件目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionAttachmentDropReq {
    pub sid: crate::Sid,
    pub id: String,
}

/// `session-attachment-drop` 的响应：已删除时为 `true`；原本就不存在时为 `false`（不是错误）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct SessionAttachmentDropReply {
    pub removed: bool,
}

/// 在记录中识别出的一份附件（随 `said` 记录一起输出；正文中对应的引用行已去掉）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct Attachment {
    pub name: String,
    /// 相对会话工作目录的路径。
    pub rel: String,
    /// 类别（按名称判定，后端 `common/file_class.rs` 的 `class_of_name`）。
    pub class: FileClass,
    /// 类别名称（由该机器写好）：chip 上的类别文字。
    pub class_text: String,
    /// 该文件当前的大小；已不存在时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub bytes: Option<u64>,
    /// 大小的显示文字（由该机器写好）；已不存在时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub size_text: Option<String>,
    /// 该机器已清理（超过七天 · 在草稿上移除过）时为 `true`：显示「已清理」、不可点击。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub gone: bool,
}

// ───── 输入框上方那一排附件：`chunk_core::attach::Tray` 照此刻写成 [`AttachWant`]，`face_core::attach::face` 写成 [`AttachFace`] ─────

/// 提供给渲染方的数据：每张卡片的进度 ＋ 断开时该机器离线的说明 ＋ 手机端的错误。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachWant {
    pub cards: Vec<AttachWantCard>,
    /// 该机器离线的说明：只在有排队项且连接断开时给出。
    pub offline: Option<String>,
    /// 手机端的错误（该条优先显示它）。
    pub local: Option<AttachLocal>,
}

/// 一张卡片：名称 ＋ 进度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachWantCard {
    pub name: String,
    pub phase: AttachCardPhase,
}

/// 一张卡片的进度（传输中不带进度数字：卡片上只显示转圈）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachCardPhase {
    /// 尚未轮到 · 连接断开、等待重新连接。
    Queued,
    Moving,
    Landed,
    /// 开始上传前该机器已拒绝：该机器写好的说明（显示在卡片上）。
    Refused {
        said: String,
    },
    /// 上传 · 写入失败：该机器的说明（显示在卡片下方的提示条中）。
    Failed {
        said: String,
    },
    /// 无法打开本机副本。
    Lost,
}

/// 手机端的错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum AttachLocal {
    /// 无法复制到本机（空间已满 …）。
    NoRoom,
    /// 没有可用于拍照的系统相机。
    NoCamera,
}

/// 写好的附件栏文字：每张卡片（与传入顺序相同）＋ 卡片下方的提示条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachFace {
    pub cards: Vec<AttachFaceCard>,
    pub note: Option<AttachFaceNote>,
}

/// 一张卡片上的文字：第二行（传输中 · 已写入时不显示）＋ ✕ 的读屏名称。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachFaceCard {
    pub line: Option<String>,
    pub remove: String,
}

/// 卡片下方的提示条：说明 ＋ 按钮（没有时为 `None`）＋ 是否为断开状态的样式（虚线）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachFaceNote {
    pub text: String,
    pub act: Option<AttachAct>,
    pub dashed: bool,
}

/// 卡片下方提示条上的按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "snake_case")]
pub enum AttachAct {
    /// 该机器的错误：重新上传失败的文件。
    Retry,
    /// 手机端存储空间不足：重新选择一份。
    Repick,
}

// ───── 桌面那一排：本机后端替界面编排（`backend/control/sessions/record/attach_upload.rs`），界面只交草稿名单、照推来的那一排画 ─────

/// 加入草稿的一份附件：键（由界面编号，同一栏内不重复）· 名称 · 字节数 · 桌面端放入本机暂存区的文件路径 · 是否为目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftCard {
    pub key: String,
    pub name: String,
    /// 桌面端写好的文件（本机暂存区 `~/.cc-monitor/staging/<32 位十六进制>.part`；其他位置则判为「本机副本开不了」）。目录时为空。
    pub path: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub dir: bool,
}

/// `attach-draft-put`：向 `draft` 附件栏添加几份附件（该栏尚不存在时按 `machine` · `sid` 新建）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftPutReq {
    /// 草稿编号（由界面编号，每个窗口每条会话一个）。
    pub draft: String,
    /// 会话所在的机器（本机为 `<local>`）。
    pub machine: crate::Machine,
    pub sid: crate::Sid,
    pub cards: Vec<AttachDraftCard>,
}

/// `attach-draft-drop`：移除一份附件（正在上传时取消本次上传；已写入时由该机器删除该编号）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftDropReq {
    pub draft: String,
    pub key: String,
}

/// `attach-draft-retry`：［重试］—— 失败的 · 本机副本无法打开的重新排队，断开的也再试一次。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftRetryReq {
    pub draft: String,
}

/// `attach-draft-take`：发送消息时获取编号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftTakeReq {
    pub draft: String,
}

/// `attach-draft-take` 的响应：全部写入完成时为编号（按顺序），并清空该附件栏；仍有未写入的时为 `null`（附件栏不变）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachDraftTaken {
    pub ids: Option<Vec<String>>,
}

/// `attach-draft-view`：当前的附件栏（推送的帧丢失 · 帧未带数据体时重新查询）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachDraftViewReq {
    pub draft: String,
}

/// 本机后端写好的附件栏（`changed {attach}` 的数据体 · put / drop / retry / view 的响应）：
/// 与手机核心传给 Kotlin 的附件栏（`phone::AttachShown`）相同，`tray` 换成草稿编号，每张卡片多带类别与类别名称。没有该附件栏时表示没有卡片、`ready`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachDraftShown {
    pub draft: String,
    pub cards: Vec<AttachDraftShownCard>,
    pub note: Option<AttachFaceNote>,
    /// 连接断开、有排队项在等待重新连接。
    pub offline: bool,
    /// 全部写入完成（没有卡片也算）：➤ 才可点击。
    pub ready: bool,
}

/// 一张卡片：键 · 进度 · 已发送字节数 · 写入后的编号 · 写好的文字（第二行 · ✕ 的读屏名称）· 类别与类别名称。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
pub struct AttachDraftShownCard {
    pub key: String,
    pub name: String,
    pub phase: AttachCardPhase,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub done: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    pub id: Option<String>,
    pub line: Option<String>,
    pub remove: String,
    pub class: FileClass,
    pub class_text: String,
}

#[cfg(test)]
#[path = "../../../../../../tests/common/cmd-wire/attachment_layout_tests.rs"]
mod layout_tests;
