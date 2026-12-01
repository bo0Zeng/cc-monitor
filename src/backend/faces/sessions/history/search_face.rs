//! 全文搜索那两条帧命令（typed，`wire/typed.rs`）：`history-search`（这台搜一遍）· `history-search-merge`（各台的会话行合一份）。
//! 本体（索引 · 口径）在 `observe/search_query.rs`，线上形与几台合一份那一步在 `cmd_wire::sessions::history::search`（手机核心调同一份）；
//! 这里只有入参 · 码 · 接线：`history-search-merge` 由本机后端自己扇出（本机同进程答、别的台经 `--resident-call` 问它的常驻），并好再答。

use crate::observe::search_query::{self, SearchOpts};
use crate::wire::typed::{codes, Command};
use cmd_wire::sessions::history::search::{HistorySearchReply, Merged, SearchRow};
/// `history-search` 的入参住 `cmd-wire::search`（名字与回包挂在 `cmd_wire::Call` 上）。
pub(crate) use cmd_wire::sessions::history::search::{HistorySearchReq, SearchScope};

codes! {
    /// `history-search` 自己的码。
    pub enum HistorySearchErr {
        /// 扫的那一趟失败（围栏 · 读目录）。
        Failed = "failed",
        /// 整份回包过了上限（不截断：截断的清单会被当成完整的用）。
        TooLarge = "too_large",
    }
}

/// `history-search`：在这台的记录树里全文搜索。
pub struct HistorySearch;

impl Command for HistorySearch {
    crate::wire::typed::by_call!(HistorySearchReq);
    type Err = HistorySearchErr;
}

impl crate::wire::typed::Handle for HistorySearch {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistorySearchReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<HistorySearchReply, HistorySearchErr> {
        search_here(req, cx.tz).await
    }
}

/// 这台搜一遍（生产那一份：这台的家 · 生产上限 · 此刻的钟）；扫盘挪到阻塞线程池。
async fn search_here(
    req: HistorySearchReq,
    tz: crate::common::time::Tz,
) -> Result<HistorySearchReply, HistorySearchErr> {
    tokio::task::spawn_blocking(move || {
        let annotations = match crate::history::history_annotations::load() {
            crate::history::history_annotations::Loaded::Read(t) => t,
            _ => Default::default(),
        };
        let here = crate::history::session_hidden::Here::read_now();
        let mark = |row: &cmd_wire::sessions::history::search::SessionHits,
                    own: crate::history::session_hidden::Own| {
            marks_among(crate::agents::REGISTRY, &here, &annotations, row, own)
        };
        search_at(
            &crate::agents::local_homes(),
            req,
            crate::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
            crate::common::time::now_ms() as i64,
            &tz,
            &mark,
        )
    })
    .await
    .unwrap_or_else(|e| Err(HistorySearchErr::Failed(e.to_string().into())))
}

/// 这台对一行的说法（生产 `registry` ＝ `agents::REGISTRY`）：`here` ＝ 这台判隐藏那几样，`annotations` ＝ 这台的注解，
/// `own` ＝ 扫描器随行交来的、那份记录说这条会话的那两样；归档那一格照那份记录归的那一家的归档面（同历史清单那一行）。
pub(crate) fn marks_among(
    registry: &[crate::agents::Adapter],
    here: &crate::history::session_hidden::Here,
    annotations: &crate::history::history_annotations::Table,
    row: &cmd_wire::sessions::history::search::SessionHits,
    own: crate::history::session_hidden::Own,
) -> Marks {
    // 搜索那一侧出的 `title` 已是记录里那几档（[`search_rules::session_label`] 不带注解）；这里只盖上改过的名，同一条规则。
    let label =
        crate::history::search_rules::session_label(&crate::history::search_rules::LabelFacts {
            custom: annotations
                .get(&row.session_id)
                .and_then(|e| e.custom_title.clone()),
            title: Some(row.title.clone()),
            ..Default::default()
        })
        .0;
    Marks {
        archive: crate::history::listing::archive_item_among(
            registry,
            std::path::Path::new(&row.jsonl_path),
            &label,
        ),
        label,
        starred: annotations.get(&row.session_id).is_some_and(|e| e.starred),
        hidden: crate::history::session_hidden::hidden_here(
            here,
            annotations,
            &row.session_id,
            own,
            &|p| crate::history::session_hidden::title_here(p, annotations),
        ),
    }
}

/// 一行添上的那台的说法：显示的名字 · 星标 · 隐藏那一格 · 归档那一格（生产 ＝ 这台的注解 ＋ 隐藏规则 ＋ 归档面，同历史清单那一行）。
pub(crate) struct Marks {
    pub(crate) archive: Option<cmd_wire::sessions::history::listing::RowArchive>,
    pub(crate) label: String,
    pub(crate) starred: bool,
    pub(crate) hidden: Option<cmd_wire::sessions::session::Hidden>,
}

/// [`HistorySearch`] 的本体，家目录 · 回包上限 · 此刻 · 看的那一台的时区 · 每行那台的说法是参数（判据拿夹具喂它、拿小上限验「超了就拒、不截断」）。
/// 生产只有一个上限：`read_face::LINES_CAP_BYTES`。每行添上行尾 `atText` 与内容头 `spanText`（都按 `updatedAt`，按 `tz` 写）与 [`Marks`]。
pub(crate) fn search_at(
    home: impl crate::agents::IntoHomes,
    req: HistorySearchReq,
    cap: usize,
    now_ms: i64,
    tz: &crate::common::time::Tz,
    mark: &dyn Fn(
        &cmd_wire::sessions::history::search::SessionHits,
        crate::history::session_hidden::Own,
    ) -> Marks,
) -> Result<HistorySearchReply, HistorySearchErr> {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    if req.session_limit == Some(0) {
        return Err(HistorySearchErr::BadArgs(
            "`session_limit` must be at least 1".to_string().into(),
        ));
    }
    let paged = req.session_limit.is_some() || req.after.is_some();
    let opts = SearchOpts {
        include_tools: req.include_tools == Some(true),
        scope: req.scope.map(SearchScope::word),
        // 最近几天 ⇒ 照这台的钟换成起点（不交 · 0 ⇒ 不限）。
        after_ms: req.within_days.filter(|d| *d > 0).map_or(0, |d| {
            now_ms.saturating_sub(
                i64::try_from(d)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(86_400_000),
            )
        }),
        limit: SearchOpts::limit_of(req.limit),
        titles: req.titles == Some(true),
    };
    let mut sessions = Vec::new();
    let unreadable = search_query::search_into(home, &req.query, &opts, &mut |row, own| {
        let at = row.updated_at;
        let (at_text, _, span_text) = crate::common::time::history_times(at, at, at, now_ms, tz);
        let m = mark(&row, own);
        let row = SearchRow {
            row,
            at_text: at_text.0,
            span_text: span_text.0,
            label: m.label,
            starred: m.starred,
            hidden: m.hidden,
            archive: m.archive,
        };
        sessions.push(row);
        Ok(())
    })
    .map_err(|e| HistorySearchErr::Failed(e.into()))?;
    // 分页 ⇒ 先切（扫的那一趟是全量的，总数是准数），回包上限照切过的那几行量。
    let page = paged.then(|| {
        cmd_wire::sessions::history::search::ListPage::window(
            &mut sessions,
            req.after,
            req.session_limit,
            true,
        )
    });
    // 上限照逐行那一形算（每行一份 JSON ＋ 换行）。
    let size: usize = sessions
        .iter()
        .map(|row| serde_json::to_vec(row).map_or(0, |b| b.len()) + 1)
        .sum();
    if size > cap {
        return Err(HistorySearchErr::TooLarge(
            crate::sessions::record::read_face::too_large_at(size, cap),
        ));
    }
    Ok(HistorySearchReply {
        sessions,
        unreadable,
        skipped: crate::agents::content_search_skips(),
        page,
    })
}

/// `history-search-merge` 的入参：每台怎么搜（同 `history-search`）；问哪几台照本机后端自己的机器表（`Table::asked`）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HistorySearchMergeReq {
    pub(crate) search: HistorySearchReq,
}

codes! {
    /// `history-search-merge` 的码：本机那一台是必答的那一台，它没答上 ⇒ 整次照它的码失败；别的台没答上只进 `down`。
    pub enum HistorySearchMergeErr {
        /// 本机扫的那一趟失败（围栏 · 读目录）。
        Failed = "failed",
        /// 本机那一份回包过了上限。
        TooLarge = "too_large",
    }
}

/// `history-search-merge`：本机后端自己问到各台（本机同进程搜、别的台经 `--resident-call` 问它的常驻 `history-search`），
/// 几台的结果合成一份再答（`face_core::search::merge`）。没答上的那几台照实进 `down`，别台照常。
pub struct HistorySearchMerge;

impl Command for HistorySearchMerge {
    const NAME: &'static str = "history-search-merge";
    type Req = HistorySearchMergeReq;
    type Reply = Merged;
    type Err = HistorySearchMergeErr;
}

impl crate::wire::typed::Handle for HistorySearchMerge {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: HistorySearchMergeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<Merged, HistorySearchMergeErr> {
        let local = search_here(req.search.clone(), cx.tz.clone());
        merge_with(
            &crate::dial::remote_ask::REACH.asked(),
            req,
            local,
            &cx.tz,
            cx.until,
            &crate::dial::remote_ask::REACH,
            &crate::dial::remote_ask::DialRemote,
        )
        .await
    }
}

/// [`HistorySearchMerge`] 的本体（问哪几台 · 本机那一台怎么答 · 可达表 · 对面由调用方给；生产问的是 `REACH.asked()`）。
pub(crate) async fn merge_with(
    machines: &[cmd_wire::Machine],
    req: HistorySearchMergeReq,
    local: impl std::future::Future<Output = Result<HistorySearchReply, HistorySearchErr>> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn crate::dial::remote_ask::Remote,
) -> Result<Merged, HistorySearchMergeErr> {
    // 几台各切一窗再合，合出来的不是任何一页：分页只在一台的 `history-search` 上。
    if req.search.session_limit.is_some() || req.search.after.is_some() {
        return Err(HistorySearchMergeErr::BadArgs(
            "`session_limit` and `after` page one machine's `history-search`; the merge takes neither"
                .to_string()
                .into(),
        ));
    }
    let local_err = std::sync::Mutex::new(None);
    let local = async {
        // 本机没答上 ⇒ 整次照它的码失败（下面取出来）：这一格只占位。
        local.await.map_err(|e| {
            *local_err.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
            crate::common::said::Said::from(String::new())
        })
    };
    let got = crate::dial::remote_ask::ask_each::<HistorySearch, _>(
        machines,
        &req.search,
        local,
        tz,
        until,
        table,
        remote,
    )
    .await
    .map_err(HistorySearchMergeErr::BadArgs)?;
    if let Some(e) = local_err.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(match e {
            HistorySearchErr::Failed(m) => HistorySearchMergeErr::Failed(m),
            HistorySearchErr::TooLarge(m) => HistorySearchMergeErr::TooLarge(m),
            HistorySearchErr::BadArgs(m) => HistorySearchMergeErr::BadArgs(m),
        });
    }
    let mut answered = Vec::new();
    let mut down = Vec::new();
    for (origin, r) in got {
        match r {
            Ok(reply) => answered.push((origin, reply)),
            Err(s) => {
                use crate::faces::sessions::history::history_face::said_end;
                let name = copy_core::machine_word(&origin);
                down.extend(face_core::search::search_reply(origin, &name, said_end(s)).err());
            }
        }
    }
    let mut merged = face_core::search::merge(&req.search.query, answered, down);
    // 合只放缺省：「打开目录」出不出 · 删除确认的正文照哪台答的在这里逐行补（与历史清单的行同一对函数）。
    for s in &mut merged.sessions {
        s.reveal = face_core::history_asks::reveal_of(&s.origin, &s.row.row.project_path);
        s.delete_ask = face_core::history_asks::delete_ask(&s.origin, s.row.row.can.delete);
    }
    Ok(merged)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/sessions/history/search_face_tests.rs"]
mod tests;
