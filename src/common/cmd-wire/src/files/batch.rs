//! 批量命令（复制 · 删除 · 修改权限 · 下载 · 上传 · 跨机器复制）共用的线上类型：同名处理方式 · 逐项结果 · 同名清单 · 进度 · 取消。
//!
//! 单个操作就是只含一项的批量操作：没有单项专用的格式。判定逻辑只在后端一处（同一机器上的三条在 `files/batch.rs`，传输类命令在 `control/files/transfer.rs`）。

use serde::{Deserialize, Serialize};

use crate::files::WirePath;

/// 目标位置已有同名项时的处理方式（缺失 ⇒ `ask`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum OnExists {
    /// 先检查整组：存在同名项 ⇒ 一项都不执行，返回代码 `exists`，`data` 为同名清单（[`Conflicts`]）。
    #[default]
    Ask,
    /// 覆盖（只对文件；目录不合并 ⇒ 跳过该项）。
    Overwrite,
    /// 跳过同名的各项。
    Skip,
    /// 保留两份：新的一份另取一个名字（`名 (2).ext`，冲突时依次往后尝试）。
    KeepBoth,
}

/// 冲突对话框中逐项给出的选择（`decide` 的值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Decide {
    Overwrite,
    Skip,
    KeepBoth,
}

/// 同名询问的一个选项：处理方式 · 整组按钮的文字（`跳过同名`）· 逐项单元格的文字（`跳过`）。文字由核心生成（`batch_core::choices`），手机抽屉与文件窗口冲突对话框直接显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
pub struct ClashChoice {
    pub decide: Decide,
    pub label: String,
    pub pick: String,
}

/// 一项的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    /// 已完成。
    Done,
    /// 同名，按所选处理方式跳过。
    Skipped,
    /// 检查之后才出现的同名项：未覆盖，该项未执行。
    Exists,
    /// 执行失败（`reason` 是原因词，原始错误信息放在 `detail`）。
    Failed,
    /// 已取消：尚未轮到该项。
    Cancelled,
}

/// 一项的结果（`key` ＝ 该项在 `items` 中的序号，十进制字符串）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchOutcome {
    pub key: String,
    pub state: ItemState,
    /// 写入位置（已完成的项；保留两份时为新取的名字）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub path: Option<WirePath>,
    /// 保留两份时新取的名字（只有一段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub new_name: Option<WirePath>,
    /// 该项写入了多少字节（复制 · 传输）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub bytes: Option<u64>,
    /// 该项复制了多少个文件 · 多少个目录（复制：目录项为整棵树的数量）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub files: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub dirs: Option<u64>,
    /// 该项删除了多少条（删除：整棵树按条数计；中途取消时为已删除的条数）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub removed: Option<u64>,
    /// 修改权限之前的低 12 位（撤销 ＝ 用它再修改一次；无法读取则缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub before: Option<u32>,
    /// 失败项的代码（与单条命令的代码表相同：`refused` · `io_failed` · `stale` · `no_unix_mode` · `exists` …）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub code: Option<String>,
    /// 原因词（闭集，与界面「失败 · X」单元格相同）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub reason: Option<String>,
    /// 可复制的详情（底层说明 ＋ 原始错误信息），不显示在界面的结果行中。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub detail: Option<String>,
}

impl BatchOutcome {
    /// 只含键与结果的结构（其他字段缺失）。
    pub fn bare(key: impl Into<String>, state: ItemState) -> BatchOutcome {
        BatchOutcome {
            key: key.into(),
            state,
            path: None,
            new_name: None,
            bytes: None,
            files: None,
            dirs: None,
            removed: None,
            before: None,
            code: None,
            reason: None,
            detail: None,
        }
    }
}

/// 批量操作的响应：逐项结果 ＋ 后端拼好的一行文字（界面直接显示）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchReply {
    pub outcomes: Vec<BatchOutcome>,
    pub said: String,
}

/// 同名项（代码 `exists` 的 `data`：`{conflicts: [..]}`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Conflict {
    /// 同 [`BatchOutcome::key`]。
    pub key: String,
    /// 目标位置的名字（一段）。
    pub name: WirePath,
    /// 要放入的项的类型。
    pub kind: crate::files::FileKind,
    /// 要放入的项的大小（文件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub size: Option<u64>,
    /// `size` 格式化后的文字（`2.1 MB`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub size_text: Option<String>,
    /// 要放入的项的修改时间，由后端按查看方机器的时钟格式化（当天 `14:02` · 当年 `10-12 14:02` · 其他年份带年份）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mtime_text: Option<String>,
    /// 已存在的项的类型。
    pub there: crate::files::FileKind,
    /// 已存在的项的大小（文件）格式化后的文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub there_size_text: Option<String>,
    /// 已存在的项的修改时间（格式同 [`Conflict::mtime_text`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub there_mtime_text: Option<String>,
    /// 该项可选的处理方式（由后端决定，界面直接显示、不另行判断）：任一端为目录 ⇒ 不提供覆盖（目录不合并）。
    pub answers: Vec<Decide>,
}

/// 代码 `exists` 的 `data`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Conflicts {
    pub conflicts: Vec<Conflict>,
}

/// `files-batch-stop`：取消一组（当前正在处理的一项完成后停止，其余项返回 `cancelled`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesBatchStopReq {
    pub ticket: String,
}

/// `files-batch-stop` 的响应：`stopping` ＝ 该组当前仍在执行、取消标志已设置（`false` ＝ 未在执行：已完成或未见过该票据）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesBatchStopReply {
    pub stopping: bool,
}

/// 本机后端代替窗口执行的批量操作中的那条命令（按该命令的请求类型构造的请求参数，不含票据与 `decide`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(tag = "cmd", content = "args", rename_all = "kebab-case")]
pub enum BatchOrder {
    FilesCopy(crate::files::FilesCopyReq),
    FilesDelete(crate::files::FilesDeleteReq),
    FilesChmod(crate::files::FilesChmodReq),
    /// 两台机器之间传输（上传 · 下载 · 复制到另一台机器）：由本机后端执行（`machine` 写远程机器：断开提示显示它，并等待它重新连接）。
    TransferCopy(crate::files::transfer::TransferCopyReq),
}

/// 批量操作：目标机器 ＋ 要执行的命令。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchJob {
    pub machine: crate::Machine,
    pub order: BatchOrder,
}

/// `files-batch-run`（发往本机后端）：本机后端代替窗口执行一组操作（`batch_core::run` 全过程在本机后端），票据由窗口生成。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesBatchRunReq {
    pub ticket: String,
    pub job: BatchJob,
}

/// 批量操作的结束方式。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum BatchEnd {
    /// 目标机器返回了逐项结果。
    Done { reply: BatchReply },
    /// 一项都未执行成功（目标机器拒绝 · 断开次数过多）。
    Failed { failed: crate::failed::Failed },
    /// 同名询问被取消：一项都未执行。
    Dropped,
}

/// `files-batch-run` 的响应：结果 ＋ 格式化好的文字 ＋ 可直接使用的下一组（窗口换新票据后再提交）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchRun {
    pub end: BatchEnd,
    /// 该组的标题（`复制 5 项到 /proj/b`）。
    pub title: String,
    /// 结果说明（失败 ⇒ 失败说明；取消 ⇒ 空串）。
    pub said: String,
    /// 失败的各项，每项一行。
    pub lines: Vec<String>,
    /// 可复制的详情（没有 ⇒ 不显示按钮）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub copy: Option<String>,
    /// 「重试失败的」对应的一组（没有失败项 ⇒ 缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub retry: Option<BatchJob>,
    /// 修改权限的撤销操作组（无法完全撤销 · 不是修改权限 ⇒ 空）。
    pub undo: Vec<BatchJob>,
}

/// 同名询问中的一项（文字由本机后端生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct AskRow {
    /// 同 [`BatchOutcome::key`]。
    pub key: String,
    pub name: String,
    pub dir: bool,
    /// 说明行（`2.1 MB · 10-12 14:02 → 已有 …` · 目录不合并的说明）。
    pub meta: String,
    /// 该项可选的按钮（逐项选择时）。
    pub choices: Vec<ClashChoice>,
}

/// 同名询问（本机后端代为执行的批量操作，放在帧里，经 `files-batch-answer` 回答）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchAsk {
    pub title: String,
    /// `同名 3 项`。
    pub count: String,
    pub rows: Vec<AskRow>,
    /// 整组的按钮。
    pub whole: Vec<ClashChoice>,
    /// 逐项选择时动作按钮的文字（复制 · 删除 …）。
    pub act: String,
}

/// 本机后端代为执行的批量操作在帧中额外携带的字段：标题 · 断开提示 · 同名询问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BatchDress {
    pub title: String,
    /// 断开提示（重新连接后缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cut: Option<String>,
    /// 同名询问（回答后缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ask: Option<BatchAsk>,
}

/// `files-batch-answer`（发往本机后端）：同名询问的回答。存在 `picks` ⇒ 按逐项选择处理（未选的跳过）；不存在 ⇒ `answer` 是整组的选择，缺失 ＝ 取消。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesBatchAnswerReq {
    pub ticket: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub answer: Option<Decide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub picks: Option<std::collections::BTreeMap<String, Decide>>,
}

/// `files-batch-answer` 的响应：`taken` ＝ 该组当前正显示同名询问、回答已被接受。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesBatchAnswerReply {
    pub taken: bool,
}

/// 一批会话要执行的操作（`stop`；`start` 带目标宿主；固定与取消固定 · 加入与退出分组写入会话所属机器的注解）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum SessionsOp {
    /// 停止：关闭承载它的终端。
    Stop,
    /// 启动：恢复到 `run` 指定类型的宿主中。
    Start {
        run: crate::sessions::session::Launch,
        /// 由其他机器转发来的这一组（本机汇总时为转发出去的请求填写，界面不填）：打开窗口的机器不是该机器。缺失 ⇒ `false`（由该机器打开窗口）。
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(skip))]
        relayed: bool,
    },
    /// 加入与退出分组：退出 `leave` 分组、加入 `join` 分组（加入时带该分组的完整记录，复制到成员所在机器）。隐藏分组（`hidden`）也经由这里：
    /// 该机器只写入单条记录中必要的最少字段，加入隐藏分组时同时取消固定。已在目标分组中 ⇒ 该机器判定为跳过。
    Move {
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
        join: Option<crate::sessions::groups::HereGroup>,
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
        leave: Option<String>,
    },
    /// 固定（会话所属机器上的注解；已固定的由该机器判定为跳过）。
    Pin,
    /// 取消固定（未固定的由该机器判定为跳过）。
    Unpin,
}

/// 批量操作中的一项：哪台机器上的哪个会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionItem {
    pub machine: crate::Machine,
    pub sid: crate::Sid,
}

/// 一次批量会话请求最多包含的会话数（`sessions-batch` · `session-batch` · `terminals-end` 使用同一上限；汇总撤销请求时也按它切分）。
/// 用于防御异常输入（一屏标签栏放不下这么多），不是格式限制。
pub const MAX_BATCH: usize = 64;

/// 一次批量会话请求：只含 id 与所选操作（是否跳过由各机器按会话视图判定）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionsBatchReq {
    pub op: SessionsOp,
    /// 各项（1–64 个，按选中顺序）。
    pub items: Vec<SessionItem>,
    /// 前端自报身份（「哪个前端的会话」这一维度，同 `terminal-end`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}

/// 单个会话的结果：成功 · 无需执行 / 无法执行 · 执行失败 · 未知（向目标机器发出请求后连接断开，无法确定是否已执行；不报告成功或失败）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Done,
    Skipped,
    Failed,
    Unsure,
}

/// 单个会话结果的线上格式：每台机器单跳的响应与本机汇总后的响应格式相同。可缺的字段一律输出 `null`，不省略键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionOutcome {
    /// 哪台机器（单跳响应中为它自己 ⇒ 本机；本机汇总时替换为该项所属的机器）。
    pub machine: crate::Machine,
    pub sid: crate::Sid,
    pub outcome: SessionState,
    /// 跳过 / 失败的原因码（用于选择按钮）；成功 ⇒ `null`。
    pub why: Option<String>,
    /// 该机器生成的说明；成功 ⇒ `null`。
    pub said: Option<String>,
    /// 失败项的可复制详情（代码 ＋ 原始错误信息；其他情况 ⇒ 空串）。
    pub copy_detail: String,
    /// 该机器生成的显示名（项目 ＋ 名字）。
    pub title: String,
    /// 所在的终端会话。
    pub session: Option<String>,
}

/// 批量会话汇总后的响应：逐条结果与请求参数顺序一致，汇总句 · 逐条说明 · 可复制详情都已生成（界面只负责显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionsBatchReply {
    pub results: Vec<SessionOutcome>,
    /// 一句汇总（与文件批量操作的汇总句相同）。
    pub said: String,
    /// 有失败项 ⇒ 以错误样式显示。
    pub failed: bool,
    /// 失败 · 跳过的逐条说明（已格式化的文字）。
    pub lines: Vec<String>,
    /// 失败各项的详情段落（全部成功 ⇒ 空串）。
    pub copy_detail: String,
    /// 启动批量操作中需要在窗口中打开的各项（保持原顺序；其他批量操作 ⇒ 空）：打开窗口发生在本机，界面按这些行打开。
    pub windows: Vec<OpenWindow>,
    /// 撤销要提交的请求（可撤销操作中已成功的各项，后端已按各自修改前的字段值分组；原样提交给本机）；无法撤销 ⇒ 空。
    pub undo: Vec<SessionsBatchReq>,
}

/// 启动批量操作中需要在窗口中打开的一项：哪台机器上的哪个会话 ＋ 该机器生成的命令行与起始目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenWindow {
    pub machine: crate::Machine,
    pub sid: crate::Sid,
    /// 打开终端时运行的命令行。
    pub line: String,
    /// 启动目录（由该机器展开；没有 ⇒ `null`）。
    pub cwd: Option<String>,
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/files/batch_tests.rs"]
mod tests;
