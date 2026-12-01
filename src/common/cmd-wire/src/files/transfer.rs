//! 传输的线上类型：`transfer-copy` 命令（把一组路径从一台机器复制到另一台；两端都可以是本机，编排都在本机后端完成）与手机内嵌核心分块传输的两种返回值。

use serde::{Deserialize, Serialize};

use crate::files::WirePath;

/// `transfer-copy`：把一组路径从一台机器复制到另一台机器的某个目录；两端都可以是本机（上传 · 下载 · 机器之间复制都用这一条命令，编排都在本机后端完成）。
/// 目录整棵复制：创建目录、逐个传输文件，逐项如实返回结果（目录中文件的键为 `序号/相对路径`）。同名时按 `on_exists` 处理（目录同名只允许跳过或保留两份）。
/// 带票据 ⇒ 进度经由 `files_batch` 帧推送，用 `files-batch-stop` 取消；断开连接后照常执行完毕，用同一张票据再次查询可得到同一份结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct TransferCopyReq {
    /// 源机器名。
    pub from: crate::Machine,
    /// 目标机器名。
    pub to: crate::Machine,
    pub items: Vec<CopyFrom>,
    /// 目标机器上的目录（绝对路径；原始字节）。
    pub to_dir: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub on_exists: Option<crate::files::batch::OnExists>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub decide: Option<std::collections::BTreeMap<String, crate::files::batch::Decide>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ticket: Option<String>,
}

/// 跨机器复制的一项：源机器上的路径（原始字节）＋ 在目标端的名字（另存为；缺失 ⇒ 源路径的最后一段名字）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct CopyFrom {
    pub path: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub name: Option<WirePath>,
}

/// 手机内嵌核心分块上传完成后的结果（`reply` 成功时的 `data`）：提交时原样传入（`chunks` · `bytes` · `expect.sha256`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Staged {
    /// 暂存区中该文件的键。
    pub key: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub chunks: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    /// 完整文件的 SHA-256，小写十六进制。
    pub sha256: String,
}

/// 手机内嵌核心分块下载读回的结果（`reply` 成功时的 `data`）：写入本机的字节数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Pulled {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
}
