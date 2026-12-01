//! 设置「扩展」页那几条（typed）：`ext-list`（那张表；读可达表认出每台的名字 ⇒ 只在流面上）· `ext-uninstall-preview` / `-apply`
//! （从这台卸一个扩展：判与写都在这台，写经命令表递进来的文件管理面，装记录的写口从这里递进去）。本体在 `assets/ext.rs`。

use crate::faces::assets::catalog_face::CatalogErr;
use crate::wire::typed::{self, codes, Command};
use backend_assets::asset_catalog;
use backend_assets::ext;

/// `ext-list`：这台现扫一次、记下（资产目录的写口从这里递进去），各台目录合成「条目 × 机器」；表里有 MCP 行 ⇒
/// 各台那一格 `mcp` 由这台问到再交（[`with_mcp`]：本机就地读，别的台经常驻流问 `mcp-read`），界面只问这一条。
/// 那一格是逐家合成的一份（每条带家，默认那一家不写），界面照名字与行上的家（`ExtRow.agent`）一起挑同一家那一条；表里不止一家时每行另带那一家的叫法（`ExtRow.agentSaid`）。
/// 异步档：扫目录与本机那一份 `mcp-read` 进阻塞池，问各台在异步那一侧等。
pub struct ExtListCmd;

impl Command for ExtListCmd {
    const NAME: &'static str = "ext-list";
    type Req = ext::ExtListReq;
    type Reply = ext::ExtList;
    type Err = CatalogErr;
}

impl crate::wire::typed::Handle for ExtListCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: ext::ExtListReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ext::ExtList, CatalogErr>> + Send + 'static {
        let (cx, needs) = cx.split();
        let (until, tz) = (cx.until, cx.tz);
        let clock = crate::common::time::TextClock::new(crate::common::time::now_secs(), &tz);
        async move {
            let list = tokio::task::spawn_blocking(move || {
                let own = &needs;
                ext::answer_list(
                    &req,
                    &|visit| asset_catalog::answer_current(visit, own),
                    &ext::reach_of(&crate::dial::remote_ask::REACH),
                )
                .map(|mut list| {
                    ext::say_offline(&mut list, &clock);
                    list
                })
            })
            .await
            .map_err(|_| CatalogErr::IoFailed(String::new().into()))?
            .map_err(|f| typed::of_fail(f, CatalogErr::IoFailed))?;
            let here = move || async move {
                let read = tokio::task::spawn_blocking(move || {
                    crate::faces::assets::mcp_read_face::mcp_read_here(&Default::default(), &tz)
                })
                .await
                .ok()?
                .map_err(|e| tracing::warn!("ext-list: local mcp-read failed: {e:?}"))
                .ok()?;
                serde_json::to_value(read).ok()
            };
            let there = move |m: String| async move {
                crate::control::feeds::call_passing::<
                        crate::faces::assets::mcp_read_face::McpReadCmd,
                    >(&m, &Default::default(), until)
                    .await
                    .map_err(|f| tracing::warn!("ext-list: mcp-read [{m}]: {}", f.said))
                    .ok()
            };
            Ok(with_mcp(list, here, there).await)
        }
    }
}

/// [`ExtListCmd`] 填各台那一格 `mcp` 的那一层（这台怎么读 · 怎么问到那台由调用方给，判据喂假的）：
/// 表里没有 MCP 行 ⇒ 谁都不问；有 ⇒ 这台（`here`）就地读，别的够得着的台（有键）同时问，问不到的那一格留空。
pub(crate) async fn with_mcp<H, HF, T, TF>(
    mut list: ext::ExtList,
    here: H,
    there: T,
) -> ext::ExtList
where
    H: FnOnce() -> HF,
    HF: std::future::Future<Output = Option<serde_json::Value>>,
    T: Fn(String) -> TF,
    TF: std::future::Future<Output = Option<serde_json::Value>> + Send + 'static,
{
    if !list
        .rows
        .iter()
        .any(|r| r.kind == asset_catalog::ExtKind::Mcp)
    {
        return list;
    }
    let mut asks = tokio::task::JoinSet::new();
    for (i, m) in list.machines.iter().enumerate() {
        if let (false, true, Some(key)) = (m.here, m.reachable, m.key.clone()) {
            let ask = there(key);
            asks.spawn(async move { (i, ask.await) });
        }
    }
    let mine = if list.machines.iter().any(|m| m.here) {
        here().await
    } else {
        None
    };
    for m in list.machines.iter_mut().filter(|m| m.here) {
        m.mcp = mine.clone();
    }
    while let Some(got) = asks.join_next().await {
        if let Ok((i, Some(v))) = got {
            list.machines[i].mcp = Some(v);
        }
    }
    // 同名各号配置不一致 ⇒ 照份数拆成几行（判在各台的 `mcp-read`，这里只照它拆）。
    ext::split_mismatch(&mut list);
    list
}

codes! {
    /// `ext-uninstall-preview` 的码。
    pub enum UninstallPreviewErr {
        /// 那份配置文件读不懂。
        BadFile = "bad_file",
        /// 项目目录不是这台上的绝对路径 · 名字带分隔符。
        BadPath = "bad_path",
        /// 家目录 · 读盘没成。
        IoFailed = "io_failed",
        /// 装记录读不懂（不覆盖）。
        LedgerUnreadable = "ledger_unreadable",
        /// 这台那一级没有它。
        NotFound = "not_found",
        /// 这一级在这台只读（用户级 MCP 而这台没有账号库）。
        Refused = "refused",
    }
}

/// `ext-uninstall-preview`：从这台卸一个扩展之前那张卡。
pub struct ExtUninstallPreviewCmd;

impl Command for ExtUninstallPreviewCmd {
    const NAME: &'static str = "ext-uninstall-preview";
    type Req = ext::ExtUninstallReq;
    type Reply = ext::ExtUninstallCard;
    type Err = UninstallPreviewErr;
}

impl crate::wire::typed::Handle for ExtUninstallPreviewCmd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: ext::ExtUninstallReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ext::ExtUninstallCard, UninstallPreviewErr>>
           + Send
           + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let files = needs;

            ext::Env::here(req.agent.as_ref())
                .and_then(|env| ext::answer_uninstall_preview(files, &env, &req))
                .map_err(|f| typed::of_fail(f, UninstallPreviewErr::IoFailed))
        }
    }
}

codes! {
    /// `ext-uninstall-apply` 的码。
    pub enum UninstallApplyErr {
        /// 那份配置文件读不懂。
        BadFile = "bad_file",
        /// 项目目录不是这台上的绝对路径 · 名字带分隔符。
        BadPath = "bad_path",
        /// 家目录 · 挪 · 删没成。
        IoFailed = "io_failed",
        /// 装记录读不懂（不覆盖）。
        LedgerUnreadable = "ledger_unreadable",
        /// 要用户点头的那几个没勾。
        NeedsConsent = "needs_consent",
        /// 这台那一级没有它。
        NotFound = "not_found",
        /// 这一级在这台只读 · 写口拒了。
        Refused = "refused",
        /// 卡上那一份记号现在对不上（看过之后又变了）：一个字节不动。
        Stale = "stale",
    }
}

/// `ext-uninstall-apply`：从这台卸一个扩展。
pub struct ExtUninstallApplyCmd;

impl Command for ExtUninstallApplyCmd {
    const NAME: &'static str = "ext-uninstall-apply";
    type Req = ext::ExtUninstallApplyReq;
    type Reply = ext::ExtDone;
    type Err = UninstallApplyErr;
}

impl crate::wire::typed::Handle for ExtUninstallApplyCmd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        req: ext::ExtUninstallApplyReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ext::ExtDone, UninstallApplyErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);

            ext::Env::here(req.agent.as_ref())
                .and_then(|env| {
                    ext::answer_uninstall_apply(
                        files,
                        &env,
                        &|a| backend_assets::hub_inner::record_here(a, own),
                        &req,
                    )
                })
                .map_err(|f| typed::of_fail(f, UninstallApplyErr::IoFailed))
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/assets/ext_mcp_tests.rs"]
mod ext_mcp_tests;

/// 格目录的样本（登记处那一行 `products` 指着它）：照线上形写一份每格都填 · 每个列表不空 · 带数据的每一种变体各一项的 JSON，
/// 经 [`crate::faces::cells_catalog::from_wire`] 解成回包类型再走查（解不成 ⇒ 那一份样本报洞，格目录判据红）。
/// `ext-list` · `ext-list-here` 的成品：每种位置（全局 · 项目）在每一处各一次。
pub fn specimens() -> Vec<crate::faces::cells_catalog::Specimen> {
    let user = serde_json::json!({"level": "user"});
    let proj = serde_json::json!({"level": "project", "dir": "/p"});
    let place = |at: &serde_json::Value| serde_json::json!({"at": at, "state": "same", "said": "s", "dir": "/d", "uninstall": true, "note": "n", "line": "l"});
    let cell = |from: &serde_json::Value, to: &serde_json::Value| {
        serde_json::json!({"state": "same", "said": "s", "places": [place(&user), place(&proj)],
               "bring": {"from": "m", "scope": {"from": from, "to": to},
                         "targets": [{"at": user, "ok": true, "note": "n"}, {"at": proj, "ok": false, "note": "n"}]},
               "note": "n"})
    };
    vec![crate::faces::cells_catalog::from_wire::<
        backend_assets::ext::ExtList,
    >(serde_json::json!({
        "machines": [{"key": "m", "here": true, "reachable": true, "name": "n", "mcp": {}, "offlineSaid": "o"}],
        "rows": [{"agent": "a", "agentSaid": "a", "kind": "skill", "kindSaid": "k", "name": "n",
            "about": "a", "detail": [{"label": "l", "value": "v"}], "new": true,
            "known": {"from": "f", "note": "n", "hooks": true}, "note": "n",
            "cells": [cell(&user, &proj), cell(&proj, &user)],
            "variant": 1, "picks": [1], "heldSaid": "h", "source": {"key": "m", "said": "s"}}],
        "problems": ["p"],
        "legend": [{"state": "same", "said": "s"}],
        "knownTitle": "k"
    }))]
}
