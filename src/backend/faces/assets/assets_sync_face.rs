//! 帧面 `assets-sync`（typed）：本机常驻后端沿池里那条 SSH 同步资产目录，本体在 `assets/asset_sync.rs`。
//! 真异步（拨号 / 等远端）、要写自家状态（资产目录的写口 `answer_merge` 由这里递进去，`asset_sync.rs` 自己不直呼它）⇒ 异步 ＋ 写句柄那一档。

use crate::wire::typed::{self, codes, Command};
use backend_assets::asset_catalog;
use backend_assets::asset_sync::{self, AssetsSyncReq, AssetsSynced, Fold};

codes! {
    /// `assets-sync` 的码。
    pub enum AssetsSyncErr {
        /// 开头那一次本机现扫 · 并没成。
        IoFailed = "io_failed",
        /// 只给 `origin`（界面直问）而那一台够不到（`"<local>"`：本机不同步自己）。
        Unreachable = "unreachable",
        /// 只给 `origin` 而那个名字认不得（不是 `"<local>"`、机器表里也没有）。
        UnknownMachine = "unknown_machine",
    }
}

/// `assets-sync`：拉远端的目录、并进本机、把远端缺的推过去。
pub struct AssetsSyncCmd;

impl Command for AssetsSyncCmd {
    typed::by_call!(AssetsSyncReq);
    type Err = AssetsSyncErr;
}

impl crate::wire::typed::Handle for AssetsSyncCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: AssetsSyncReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<AssetsSynced, AssetsSyncErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        let own = needs;

        async move {
            let fold: Fold = std::sync::Arc::new(move |m| asset_catalog::answer_merge(m, &own));
            asset_sync::answer(&req, fold, &crate::dial::remote_ask::DialRemote)
                .await
                .map_err(typed::of_fail_with(AssetsSyncErr::IoFailed))
        }
    }
}
