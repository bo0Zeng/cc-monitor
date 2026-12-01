//! **视图字段的两种标记类型**：已生成的文本（[`Words`]）与语气（[`Tone`]）—— 两端共用同一份（后端写入、手机内嵌的 Rust 核心按它解码）；
//! 另有上次采样字段（[`SeenAt`]：时刻 ＋ 已生成的文本）。
//!
//! 核心输出的每份视图数据由「值」与「已生成的文本」组成。哪个字段是文本、哪个字段是语气，不靠字段名推断，由该字段的 Rust 类型决定：
//! 后端的字段目录（`faces/cells_catalog.rs`）识别的是这两个类型名（序列化时传给序列化器的名字），所以它们定义在这里、不替换为 `String`。
//! 线上格式不受影响：[`Words`] 在线上是一个字符串，[`Tone`] 在线上是一个小写单词。

use serde::{Deserialize, Serialize};

/// 核心生成的一句或一段显示文本（取自文案表，按该机器的语言与本地时钟）。出口原样显示，不拼接、不修改。
///
/// 是一个**非透明**的单字段元组结构：serde 序列化时经由 `serialize_newtype_struct("Words", …)`，
/// 字段目录的遍历器识别该名字；`serde_json` 仍然只输出其中的字符串。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"), type = "string")
)]
pub struct Words(pub String);

impl From<&str> for Words {
    fn from(s: &str) -> Self {
        Words(s.to_string())
    }
}

impl From<String> for Words {
    fn from(s: String) -> Self {
        Words(s)
    }
}

/// 文本字段的语气（闭集）：常规 · 失败 · 当前正在执行的步骤 · 需手动处理 · 需要注意（尚未出错，如上下文即将用满）·
/// 后台有任务运行中（无需用户处理，也不是当前步骤）· 未连接（该端当前不可达：显示为离线灰色，与常规颜色不同，也不算出错）。
/// 出口按它选择颜色，不按业务码自行判断。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Plain,
    Fail,
    Now,
    Need,
    Warn,
    Busy,
    Offline,
}

/// 上次采样字段：记录的时刻 ＋ 后端按查看端时区生成的文本（「采样于 12:03」）。
/// 离线时显示上次采样值的位置（账号页 · 「文件与数据」页 · 计划条）原样显示，不自行计算时长、不自行格式化时刻。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub struct SeenAt {
    /// 记录的时刻（毫秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub at_ms: u64,
    /// 「采样于 12:03」（后端按文案表与该机器的时钟生成）。
    pub said: Words,
}
