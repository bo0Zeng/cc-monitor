//! 帧面 `md-doc`：一段 Markdown 原文 ⇒ 块树（[`md_core`] 解析，两端只照树排版）。
//! 给界面手上本来就有原文、点开才要排的那几处：思考展开 · 工具结果切到 Markdown · 计划页里选中那一格的正文。纯函数，不碰盘。

use crate::wire::typed::{codes, Command, Cx, Handle};
use cmd_wire::sessions::record::md::Doc;

/// 这段原文按哪一种读。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "snake_case")]
pub(crate) enum MdAs {
    /// 照原文解析（思考）。
    Prose,
    /// 工具结果：Read / Grep 那种行号前缀先剥掉再解析（[`md_core::tool_result`]）。
    ToolResult,
}

/// `md-doc` 的入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct MdDocReq {
    pub(crate) text: String,
    #[serde(rename = "as")]
    pub(crate) of: MdAs,
    /// 原文里提到的格（pb 给的 UTF-16 起止，计划格的正文带着）：那几段解成引用节点，标题留空、由界面照编号写。只认 `prose`。
    pub(crate) refs: Vec<cmd_wire::plan::PlanRef>,
}

/// 本体：按 `of` 选解析法。
pub(crate) fn doc_of(req: &MdDocReq) -> Doc {
    match req.of {
        MdAs::Prose => {
            let at: Vec<md_core::RefAt> = req
                .refs
                .iter()
                .map(|r| md_core::RefAt {
                    start: r.start as usize,
                    end: r.end as usize,
                    ids: r.ids.clone(),
                    label: String::new(),
                })
                .collect();
            md_core::parse_marked(&req.text, &at)
        }
        MdAs::ToolResult => md_core::tool_result(&req.text),
    }
}

codes! {
    /// `md-doc` 自己的码（只有入参不对那一种）。
    pub enum MdDocErr {}
}

/// `md-doc`：一段原文解析成块树。
pub struct MdDocCmd;

impl Command for MdDocCmd {
    const NAME: &'static str = "md-doc";
    type Req = MdDocReq;
    type Reply = Doc;
    type Err = MdDocErr;
}

impl Handle for MdDocCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(req: MdDocReq, _cx: Cx<Self::Needs>) -> Result<Doc, MdDocErr> {
        Ok(doc_of(&req))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/record/md_doc_face_tests.rs"]
mod tests;
