//! 读取记录时插件为一行附加的字段（扩展点 `record_cells` 的线上格式）：闭集，每个插件一个变体，做法同 `Topic`。
//! 内核只按字段搬运，不解析字段内容；两端按变体交给已注册的插件渲染。

use serde::{Deserialize, Serialize};

/// 插件在一行上附加的一个字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(tag = "plugin", content = "cells", rename_all = "camelCase")]
pub enum RecordCell {
    /// 翻译：这一行中各段已存储的译文（只有 ready · same 两种状态）。
    Translate(Vec<crate::translate::TranslateCell>),
}
