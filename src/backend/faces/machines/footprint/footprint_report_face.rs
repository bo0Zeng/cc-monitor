//! 「足迹」那两条成品（typed）：`data-report` · `chores-merge`（问到各台的 `data-report`、件数合成一份）。本体在 `footprint/mod.rs`（申报表 · 判定 · 重排都在 `footprint/`），
//! 这里只接上名字 · 入参 · 回包 · 码表与档：都只读 ⇒ 阻塞档；`data-report` 读别名块的候选经文件管理面 ⇒ 带它那一档。
//! 单住这份文件：`data-report`（`chores-merge` 答本机那一台也是它）问这台的 tmux（`host::tmux::tmux_here`），引用图按文件算，与别的放一起会把它们也判成「够得着 tmux」。

use crate::footprint::data::DataReport;
use crate::footprint::FootprintReq;
use crate::wire::typed::{self, codes, Command};

codes! {
    /// `data-report` 的码。
    pub enum FootprintErr {
        /// 这台的家目录解不出来（`~/…` 无从解）。
        Failed = "failed",
        /// 装记录读不懂：「改过的用户文件」说不出，整份照拒（不当「没改过」）。
        LedgerUnreadable = "ledger_unreadable",
    }
}

/// `data-report`：「文件与数据」那一份成品。
pub struct DataReportCmd;

impl Command for DataReportCmd {
    const NAME: &'static str = "data-report";
    type Req = FootprintReq;
    type Reply = DataReport;
    type Err = FootprintErr;
}

impl crate::wire::typed::Handle for DataReportCmd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: FootprintReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<DataReport, FootprintErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let files = needs;

            crate::footprint::data_answer(files, &req)
                .map_err(typed::of_fail_with(FootprintErr::Failed))
        }
    }
}

/// `chores-merge` 的入参：本机那一台带的 monitor 那几条事实（同 `data-report` 的 `client`）；问哪几台照本机后端自己的机器表（`Table::asked`）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub struct ChoresMergeReq {
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub(crate) client: Option<crate::footprint::FootprintClient>,
}

/// `chores-merge` 的回包：各台的件数合成的那一份（设置窗角标 · 「文件与数据」顶上 · 主窗口状态栏读它）· 每台那一份：机器表里每一台必在（问的那几台照问的先后，没问的那几台——不连这台——跟在后面、带离线那一句）。
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct ChoresMerged {
    pub(crate) total: crate::footprint::chores::ChoreCounts,
    pub(crate) machines: Vec<ChoresAt>,
}

/// 一台：读成了 ⇒ 那一份 `data-report`；没问到 ⇒ 那一句（够不着 · 那台常驻不在 · 那台答了失败 …，这台的件数不计）。
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub(crate) struct ChoresAt {
    pub(crate) origin: cmd_wire::Machine,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) report: Option<DataReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) said: Option<String>,
}

codes! {
    /// `chores-merge` 自己没有别的码（哪台没问到只进那一台的 `said`）。
    pub enum ChoresMergeErr {}
}

/// `chores-merge`：本机后端自己问到各台的「文件与数据」（本机同进程答、别的台经 `--resident-call` 问它的常驻 `data-report`），
/// 件数逐格相加（`chores::merge_counts`）再答；每台那一份原样带回（「文件与数据」按台画），界面不再逐台问、不当信差。
pub struct ChoresMergeCmd;

impl Command for ChoresMergeCmd {
    const NAME: &'static str = "chores-merge";
    type Req = ChoresMergeReq;
    type Reply = ChoresMerged;
    type Err = ChoresMergeErr;
}

impl crate::wire::typed::Handle for ChoresMergeCmd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: ChoresMergeReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ChoresMerged, ChoresMergeErr>> + Send + 'static
    {
        let (cx, files) = cx.split();
        async move {
            let here = FootprintReq {
                client: req.client.clone(),
            };
            let local = async move {
                tokio::task::spawn_blocking(move || crate::footprint::data_answer(files, &here))
                    .await
                    .map_err(|e| crate::common::said::Said::from(e.to_string()))
                    .and_then(|r| r)
            };
            chores_merge_with(
                &crate::dial::remote_ask::REACH.asked(),
                local,
                &cx.tz,
                cx.until,
                &crate::dial::remote_ask::REACH,
                &crate::dial::remote_ask::DialRemote,
            )
            .await
        }
    }
}

/// [`ChoresMergeCmd`] 的本体（问哪几台 · 本机那一台怎么答 · 可达表 · 对面由调用方给；生产问的是 `REACH.asked()`）。
pub(crate) async fn chores_merge_with(
    machines: &[cmd_wire::Machine],
    local: impl std::future::Future<Output = Result<DataReport, crate::common::said::Said>> + Send,
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &crate::dial::remote_ask::Table,
    remote: &dyn crate::dial::remote_ask::Remote,
) -> Result<ChoresMerged, ChoresMergeErr> {
    let got = crate::dial::remote_ask::ask_each::<DataReportCmd, _>(
        machines,
        &FootprintReq::default(),
        local,
        tz,
        until,
        table,
        remote,
    )
    .await
    .map_err(ChoresMergeErr::BadArgs)?;
    // 本机那一问拒在入参上（契约错）⇒ 整条拒、整份交上去（原话进复制详情），不压成本机那一格的一句。
    if let Some((_, Err(s))) = got
        .iter()
        .find(|(m, r)| m.is_local() && matches!(r, Err(s) if s.code.as_deref() == Some("bad_args")))
    {
        return Err(ChoresMergeErr::BadArgs(s.clone()));
    }
    let total = crate::footprint::chores::merge_counts(
        got.iter()
            .filter_map(|(_, r)| r.as_ref().ok().map(|d| d.counts))
            .collect(),
    );
    let mut machines: Vec<ChoresAt> = got
        .into_iter()
        .map(|(origin, r)| match r {
            Ok(report) => ChoresAt {
                origin,
                report: Some(report),
                said: None,
            },
            // 这一格只有那一句（没有详情位）：原话记一行日志。
            Err(s) => ChoresAt {
                origin,
                report: None,
                said: Some(crate::common::said::IntoNote::into_note(s)),
            },
        })
        .collect();
    // 机器表里没问的那几台（不连这台）也列上：不去问、带那台离线那一句 —— 界面照回包画，不自己补哪台、不自己写字。
    for h in table.hosts().into_iter().filter(|h| !h.connect) {
        let origin = cmd_wire::Machine::named(h.name());
        if !machines.iter().any(|m| m.origin == origin) {
            machines.push(ChoresAt {
                said: Some(copy_core::offline(h.name())),
                origin,
                report: None,
            });
        }
    }
    Ok(ChoresMerged { total, machines })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/faces/machines/footprint/chores_merge_tests.rs"]
mod chores_merge_tests;

/// 格目录的样本（登记处那一行 `products` 指着它）：照线上形写一份每格都填 · 每个列表不空 · 带数据的每一种变体各一项的 JSON，
/// 经 [`crate::faces::cells_catalog::from_wire`] 解成回包类型再走查（解不成 ⇒ 那一份样本报洞，格目录判据红）。
/// `data-report` 的成品。
pub fn specimens() -> Vec<crate::faces::cells_catalog::Specimen> {
    let at = serde_json::json!({"page": "machine", "tab": "config", "anchor": "a"});
    vec![crate::faces::cells_catalog::from_wire::<
        crate::footprint::data::DataReport,
    >(serde_json::json!({
        "changedFiles": [{"path": "~/.x", "what": "w", "undo": at,
            "acts": [{"does": "revert", "label": "l", "ask": {"title": "t", "action": "a", "body": "b"}}]}],
        "todo": [{"id": "i", "kind": "must", "state": "todo", "name": "n", "loc": "l", "said": "s", "why": "w",
            "steps": ["s"],
            "diff": {"rows": [{"kind": "ctx", "text": "t", "oldNo": 1, "newNo": 1}], "shown": 1, "truncated": false,
                "added": 0, "removed": 0, "stat": "+0", "notice": "n", "showAllText": "s"},
            "copy": "c", "whole": "w", "wholeCovers": ["i"], "file": "/f", "go": at, "howUrl": "https://example.invalid/",
            "action": "copySnippet", "tag": {"text": "t", "kind": "must"}, "tone": "bad", "newlyDone": true}],
        "tmux": true,
        "counts": {"badge": 1, "open": 1, "must": 1, "decide": 0, "install": 0, "optional": 0, "done": 0},
        "rank": 0,
        "own": [{"id": "bin", "what": "w", "path": "~/o/bin", "label": "bin/", "abs": "/h/o/bin",
            "dir": true, "class": "cache", "exists": true, "absent_said": "a", "size_text": "1 KB"}]
    }))]
}
