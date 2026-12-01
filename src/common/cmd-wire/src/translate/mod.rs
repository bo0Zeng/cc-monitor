//! 翻译插件命令（`translate-*`）的请求参数与响应，以及记录上的译文字段（[`TranslateCell`]）。
//! 目标机器由请求信封的 `machine` 决定（不是本机 ⇒ 由分派处转发给该机器的后端响应，译文存储在会话所在的机器上）；请求参数中不另行携带。

use crate::failed::Failed;
use crate::sessions::record::md::MdBlock;
use serde::{Deserialize, Serialize};

/// 目标语言（闭集）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    /// 全部取值（`translate-lang-read` 的 `choices` 以它为准）。
    pub const ALL: [Lang; 2] = [Lang::Zh, Lang::En];
}

/// 段落在记录中的位置。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum TranslateAt {
    /// 第 `b` 个正文块的第 `s` 段（段落边界取自 `Doc.segs`）。
    Prose { b: u32, s: u32 },
}

/// 段落的标识：记录 id ＋ 位置。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(deny_unknown_fields)]
pub struct TranslateUnit {
    pub id: String,
    pub at: TranslateAt,
}

/// 回填完成的视图数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Alt {
    /// 该段正文回填后的顶层块（代码块与原文逐字节相同）。
    Prose { blocks: Vec<MdBlock> },
}

/// 段落的当前状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum CellState {
    Ready {
        alt: Alt,
    },
    /// 翻译中：`note` 是段尾的状态文本（后端按文案表生成，界面原样显示）。
    Pending {
        note: String,
    },
    /// 翻译失败：`said` 是原因的视图数据，`note` 是段尾文本（「翻译失败 · 原因」，由后端生成）。
    Failed {
        said: Failed,
        note: String,
    },
    /// 原文已是目标语言（或没有可翻译的文本）：按原文显示，不带按钮。
    Same,
}

/// 记录上的译文字段（每段一个）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
pub struct TranslateCell {
    pub id: String,
    pub at: TranslateAt,
    pub state: CellState,
}

/// 单个会话的当前状态：是否开启翻译 · 目标语言 · 各段的译文字段。也是 `changed {translate}` 的消息体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
pub struct TranslateNow {
    pub on: bool,
    pub lang: Lang,
    pub cells: Vec<TranslateCell>,
}

/// `translate-want` 的请求参数：屏幕上正在显示的段落。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(deny_unknown_fields)]
pub struct TranslateWant {
    pub sid: String,
    pub units: Vec<TranslateUnit>,
}

/// `translate-set` 的请求参数：开启 · 关闭该会话的翻译。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(deny_unknown_fields)]
pub struct TranslateSet {
    pub sid: String,
    pub on: bool,
}

/// `translate-lang-read` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(deny_unknown_fields)]
pub struct TranslateLangRead {}

/// `translate-lang-set` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
#[serde(deny_unknown_fields)]
pub struct TranslateLangSet {
    pub lang: Lang,
}

/// 一个可选的目标语言：语言码 ＋ 后端生成的标签（两端原样显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
pub struct LangChoice {
    pub lang: Lang,
    pub label: String,
}

/// `translate-lang-read` · `translate-lang-set` 的响应：当前的目标语言 · 全部可选语言（各带后端生成的标签）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/translate/")))]
pub struct TranslateLangs {
    pub lang: Lang,
    pub choices: Vec<LangChoice>,
}
