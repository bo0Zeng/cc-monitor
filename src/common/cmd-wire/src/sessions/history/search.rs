//! 全文搜索类命令的线上格式（`history-search` 单台机器的响应 · `history-search-merge` 多台合并后的结果）。
//! 「多台合并」这一步连同结果头的几句说明定义在 `face_core::search::merge`（本机后端与手机内嵌的 Rust 核心调用同一份），
//! 最近优先的排序定义在 `face_core::column::sort_by_recency`；这里只保留类型。

use crate::cells::Words;
use crate::sessions::history::listing::Can;
use crate::Machine;
use serde::{Deserialize, Serialize};

/// 一个命中会话的行（由该机器扫描得出；`history-search` 响应中一行的主体）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionHits {
    /// 该会话的 agent 类型（线上的 kind）：恢复时按它启动。全文搜索只扫描记录树，因此都是记录树对应的 agent 类型。
    pub agent: crate::AgentKind,
    pub session_id: String,
    pub project_path: String,
    pub project_name: String,
    pub jsonl_path: String,
    /// 显示标题（ai-title / 首条 user 摘要 / sid 前 8 位之一）。
    pub title: String,
    /// 记录文件最后修改时间（毫秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub updated_at: i64,
    pub hits: Vec<SearchHit>,
    /// `hits` 之外这个会话还有几处命中。
    pub more_hits: u32,
    /// 本会话有命中因「全局 snippet 预算用完」被截掉。
    pub hits_truncated: bool,
    /// 后台分叉会话。
    pub is_bg: bool,
    /// 由该机器判定：该会话可执行的操作（与历史列表的行使用同一套规则）。
    pub can: Can,
    /// 该机器当前对该会话的说明（同历史列表对应行的 `face`）。
    pub face: crate::frame::SessionFace,
}

/// 一条命中。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchHit {
    /// 消息 uuid：打开查看器后据此滚动定位、高亮。
    pub uuid: String,
    /// 发言方（由该机器写好的词：用户 · agent 名 · 工具 · agent 回报），前端原样显示。
    pub who: String,
    pub before: String,
    pub matched: String,
    pub after: String,
    /// 它所属的工具调用卡片（调用 id，同会话内查找的 `tool`）；缺省时属于它自己的卡片。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub tool: Option<String>,
    /// 该记录行在记录文件中的起始位置（字节；作为 `history-read` 的 `offset` 传入即从这里读起）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub offset: u64,
    /// 该记录的行号（与实时行的 `seq` 同一个空间；打开查看器后据此物化、按 `uuid` 查找卡片）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub line: u64,
}

/// `history-search` 响应中的一行：该机器扫描得出的会话行 ＋ 该机器按请求方时区写好的两个时刻文字字段（均按 `updatedAt`）
/// ＋ 该机器当前对该会话的注解与隐藏状态（同历史列表对应行，界面不再拿列表去比对）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct SearchRow {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub row: SessionHits,
    /// 行尾的字段。
    pub at_text: String,
    /// 内容头部的一段。
    pub span_text: String,
    /// 显示名称：改过的名称优先于该机器扫描出的标题（同历史列表对应行的 `label`）。
    pub label: String,
    /// 星标（该机器的注解）。
    pub starred: bool,
    /// 隐藏字段（由该机器判定，与历史列表对应行使用同一条规则）；不隐藏时为 `null`。
    pub hidden: Option<crate::sessions::session::Hidden>,
    /// 菜单中的归档项（由该机器按该 agent 的归档接口写好，与历史列表对应行的 `archive` 相同）；该 agent 不支持归档时为 `null`（不显示该项）。
    pub archive: Option<crate::sessions::history::listing::RowArchive>,
}

/// `history-search` 的响应（单台机器）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistorySearchReply {
    /// 每命中会话一行，最近优先。
    pub sessions: Vec<SearchRow>,
    /// 本次有几份会话记录无法读取、未被搜索。
    pub unreadable: usize,
    /// 内容搜索不覆盖、且本机上有其会话记录的 agent 类型（面向用户的名称）。
    pub skipped: Vec<String>,
    /// 请求带了 `session_limit` 或 `after` 时，`sessions` 是分页后的一页，该字段说明总行数与如何续读；未带时省略（`sessions` 为全量）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub page: Option<ListPage>,
}

/// 一张分页列表的分页信息（history 的几张列表共用同一格式）：总项数 · 是否精确 · 下一页起点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct ListPage {
    /// 整张列表的项数（不只这一页）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total: u64,
    /// `true` 表示 `total` 是精确值；`false` 表示列表达到了后端保留的上限，更早的可能已丢弃，`total` 是下限。
    pub exact: bool,
    /// 下一页作为 `after` 传回的值（列表中的位置，从 0 起）；没有下一页时为 `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub next: Option<u64>,
}

impl ListPage {
    /// 把 `items` 切成从 `after`（缺省为 0）起至多 `limit` 项（缺省为到末尾）的一页，返回这一页的分页信息；
    /// `exact` 由调用方根据该列表是否达到上限给出，原样带上。
    pub fn window<T>(
        items: &mut Vec<T>,
        after: Option<u64>,
        limit: Option<u64>,
        exact: bool,
    ) -> ListPage {
        let total = items.len();
        let from = usize::try_from(after.unwrap_or(0))
            .unwrap_or(usize::MAX)
            .min(total);
        let take = limit.map_or(usize::MAX, |l| usize::try_from(l).unwrap_or(usize::MAX));
        let end = from.saturating_add(take).min(total);
        items.truncate(end);
        items.drain(..from);
        ListPage {
            total: total as u64,
            exact,
            next: (end < total).then_some(end as u64),
        }
    }
}

/// `history-search-merge` 的响应：多台机器合并后的结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Merged {
    /// 各会话命中数（`hits` 条数 ＋ `moreHits`）之和。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total_hits: u64,
    /// 任一行 `hitsTruncated`（每台机器都已按自己的 `limit` 截断）。
    pub truncated: bool,
    /// 各机器的会话行，按 `updatedAt` 倒序（同一时刻按机器顺序）。
    pub sessions: Vec<MergedRow>,
    /// 结果头下方的几句说明，已写好（两端原样显示）：已响应的机器上无法读取的会话记录份数之和（0 份不写）；
    /// 其后是内容搜索不覆盖、只按标题搜索的各 agent 类型各一句（由各机器给出，去重，按先给出的机器的顺序）。
    pub notes: Vec<String>,
    /// 未响应的机器（其会话未被搜索）：机器 · 说明。
    pub down: Vec<SearchDown>,
    /// 结果头说明（搜索词 · 命中数 · 会话数；截断时附截断说明）：两端原样显示；所有机器都未响应时省略（未查询到不等于没有，两端不显示结果头）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub summary: Option<String>,
    /// 一行都没有时的空状态说明：所有机器都未响应时为无法搜索的说明（未查询到不等于没有）；有响应但无命中时为无匹配的说明；有行时省略。
    /// 两端原样显示，不再按 `sessions` 为空自行选择文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub empty: Option<String>,
}

/// 合并后的一行：该机器响应的行 ＋ 机器。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "camelCase")]
pub struct MergedRow {
    #[serde(flatten)]
    #[cfg_attr(any(test, feature = "ts"), ts(flatten))]
    pub row: SearchRow,
    /// 响应这一行的机器（本机为字面量 `"<local>"`）。
    pub origin: Machine,
    /// 这一行的项目目录能否在请求端打开：合并步骤（`face_core::search::merge`）只填默认值（`false`），本机后端合并完成后按响应机器补齐（`face_core::history_asks::reveal_of`）；
    /// 手机核心合并的结果不读取该字段，不补齐。
    pub reveal: bool,
    /// 删除确认的正文：同上，合并步骤只填默认值（空），本机后端合并完成后补齐（`face_core::history_asks::delete_ask`）。
    pub delete_ask: Words,
    /// 「+N 处」标记的文字（还有未显示的命中时才有，`moreHits` 为 0 时省略）：由合并步骤写好，界面原样显示。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub more_text: Option<String>,
}

/// 未响应的一台机器：机器 · 说明（无法连接 · 该机器后端守护进程未运行 · 该机器响应失败 …）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct SearchDown {
    pub origin: Machine,
    pub said: String,
}

/// `history-search` 的请求参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistorySearchReq {
    /// 搜索词（不分大小写，子串）。
    pub query: String,
    /// 同时搜索工具调用与结果。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub include_tools: Option<bool>,
    /// 只搜索某一类：用户消息 · agent 的回答 · agent 回报；缺省时为全部。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub scope: Option<SearchScope>,
    /// 只要最近几天的（同列表的 `within_days`）：该机器按自己的时钟换算成时刻。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub within_days: Option<u64>,
    /// 全局片段上限（超出的部分照样计入 `moreHits`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub limit: Option<u64>,
    /// 只匹配会话标题与第一句（不搜索内容）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub titles: Option<bool>,
    /// 只要命中会话的前几行（按最近优先排序，从 1 起）；给了它或 `after` 时响应带 `page`。只有单台 `history-search` 接受，多台合并的不接受。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub session_limit: Option<u64>,
    /// 续页：原样传回上一页的 `page.next`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub after: Option<u64>,
}

/// [`HistorySearchReq::scope`] 的三个词。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    User,
    Assistant,
    Report,
}

impl SearchScope {
    /// 范围判定层（后端 `search_query::in_scope`）识别的词。
    pub fn word(self) -> &'static str {
        match self {
            SearchScope::User => "user",
            SearchScope::Assistant => "assistant",
            SearchScope::Report => "report",
        }
    }
}
