//! 命令的身份：由请求参数类型确定命令，命令名与响应类型都挂在该类型上（[`Call`]）。
//! 下面的 `calls!` 表是命令身份的唯一声明：后端注册表按它取命令名与响应类型，
//! 有 Rust 客户端的各端（桌面端 · 文件窗口 · 手机核心）按它发送与解码。

use crate::accounts::quota::{QuotaRead, QuotaReadReq};
use crate::accounts::rotation::*;
use crate::accounts::{AccountsList, AccountsListReq};
use crate::assets::{
    AssetsCatalogMergeReq, AssetsCatalogReq, AssetsSyncReq, AssetsSynced, CatalogReply,
};
use crate::diagnostics::{DiagnosticsReport, DiagnosticsReportReq};
use crate::files::batch::{
    BatchReply, BatchRun, FilesBatchAnswerReply, FilesBatchAnswerReq, FilesBatchRunReq,
    FilesBatchStopReply, FilesBatchStopReq,
};
use crate::files::bookmarks::{Bookmarks, BookmarksEditReq, BookmarksReadReq};
use crate::files::transfer::TransferCopyReq;
use crate::files::*;
use crate::machine::{
    MachineInterruptsReply, MachineInterruptsReq, MachineRead, MachineReadReq, MachineState,
    MachineStopReq, MachineStopped, MachineWakeReq,
};
use crate::machines::deploy::{DeployInstallReq, DeployUninstallReq, Installed, Uninstalled};
use crate::open::{OpenFactsReq, SessionOpenReq};
use crate::plan::{PlanFiles, PlanFilesReq};
use crate::plugin::list::{PluginList, PluginsAddReq, PluginsRemoveReq};
use crate::resync::{ResyncReq, Resynced};
use crate::sessions::asks::needs::{AnswerReq, Answered, NeedsList, SessionsNeedsReq};
use crate::sessions::history::listing::{HistoryHead, HistoryListReq, HistoryRow};
use crate::sessions::history::search::{HistorySearchReply, HistorySearchReq};
use crate::sessions::launch::exit_policy::{ExitPolicy, ExitPolicyReadReq, ExitPolicySetReq};
use crate::sessions::launch::rewind::{RewindOptions, SessionRewindOptionsReq};
use crate::sessions::record::attachment::{
    SessionAttachmentCheckReply, SessionAttachmentCheckReq, SessionAttachmentCommitReply,
    SessionAttachmentCommitReq, SessionAttachmentDropReply, SessionAttachmentDropReq,
};
use crate::sessions::record::queue::{
    QueueCancelled, QueueList, QueuePut, SessionQueueCancelReq, SessionQueuePutReq,
    SessionQueueReadReq,
};
use crate::sessions::record::{HistoryLines, HistoryLinesReq, HistoryRead, HistoryReadReq};
use crate::sessions::session::{
    ArriveAsk, ArriveEnd, ComposeHint, ComposeHintReq, ModeSwitched, ModelSwitched, OpenFacts,
    Opened, Preview, Sent, SessionCommands, SessionCommandsReq, SessionModelReq,
    SessionPermissionReq, SessionWindow, SessionWindowReq, TerminalsList,
};
use crate::sessions::session::{HistoryTail, HistoryTailReq};
use crate::sessions::terminals::terminal::{
    SshCommand, TerminalInputReq, TerminalPreviewReq, TerminalSshReq, TerminalsListReq, UnfollowReq,
};
use crate::sync::Patch;
use serde::Serialize;

/// 命令的请求参数类型确定该命令：命令名与响应类型都挂在它上面。
pub trait Call: Serialize {
    /// 线上命令名。
    const NAME: &'static str;
    type Reply: Serialize + serde::de::DeserializeOwned;
}

/// 每行：`请求参数 => 命令名, 响应;`。
/// 该表还生成两项（供测试与 TS 导出构建使用）：表中每条命令的名字 `COMMANDS` · 按类型解码再编码的 `typed_text`（手机端生成的 Kotlin 类编码结果须与它逐字节相同）。
/// 响应中记录字段为原始 JSON 值（`Value`）的命令（[`crate::sessions::record::records_cell`]）：客户端按完整记录解码的类型不在本 crate，
/// 按该类型解码再编码的一致性测试在手机核心 `record` 的测试中。
macro_rules! calls {
    ($($req:ty => $name:literal, $reply:ty;)*) => {
        $(impl Call for $req {
            const NAME: &'static str = $name;
            type Reply = $reply;
        })*

        /// 表中每条命令的名字（按表中顺序；有两层请求参数的命令出现两次）。
        #[cfg(any(test, feature = "ts"))]
        pub const COMMANDS: &[&str] = &[$($name),*];

        /// 将 `cmd` 的响应按表中的类型解码，再按类型编码为一行（字段按类型中的顺序）。
        /// 解码成功 ⇒ `Some(Ok(编码后的行))`；格式不符 ⇒ `Some(Err(serde 错误信息))`；表中无此命令 ⇒ `None`。
        #[cfg(any(test, feature = "ts"))]
        pub fn typed_text(cmd: &str, data: serde_json::Value) -> Option<Result<String, String>> {
            fn text<T: Serialize + serde::de::DeserializeOwned>(data: serde_json::Value) -> Result<String, String> {
                let typed: T = serde_json::from_value(data).map_err(|e| e.to_string())?;
                serde_json::to_string(&typed).map_err(|e| e.to_string())
            }
            $(if cmd == $name {
                return Some(text::<$reply>(data));
            })*
            None
        }
    };
}

calls! {
    LsReq => "files-ls", LsReply;
    StatReq => "files-stat", StatReply;
    HomeReq => "files-home", FilesPathReply;
    SizeReq => "files-size", SizeReply;
    // 两台之间搬（本机后端 `transfer_copy`）查同名前问落点那台一次。
    CaseReq => "files-case", CaseReply;
    // 寻址本机：本机后端照桌面那张表答（[`DeskMenu`]）。
    FilesMenuReq => "files-menu", DeskMenu;
    ReadTextReq => "files-read-text", ReadTextReply;
    ReadChunkReq => "files-read-chunk", ReadChunkReply;
    GrepReq => "files-grep", GrepReply;
    FindReq => "files-find", FindReply;
    IndexStatusReq => "files-index-status", IndexStatusReply;
    RebuildReq => "files-index-rebuild", RebuildReply;
    BrowseReq => "files-browse", BrowseReply;
    FilesCreateReq => "files-create", FilesPathBytesReply;
    FilesMkdirReq => "files-mkdir", FilesPathReply;
    FilesRenameReq => "files-rename", FilesPathReply;
    FilesDeleteReq => "files-delete", BatchReply;
    FilesChmodReq => "files-chmod", BatchReply;
    FilesCopyReq => "files-copy", BatchReply;
    FilesExtractReq => "files-extract", FilesTreeReply;
    FilesWriteTextReq => "files-write-text", FilesWrittenReply;
    FilesDeleteSessionReq => "files-delete-session", FilesPathReply;
    FilesArchiveSessionReq => "files-archive-session", ();
    FilesUnarchiveSessionReq => "files-unarchive-session", ();
    FilesStageChunkReq => "files-stage-chunk", FilesStageChunkReply;
    FilesCommitTextReq => "files-commit-text", FilesWrittenReply;
    FilesCommitUploadReq => "files-commit-upload", FilesPathBytesReply;
    FilesBatchStopReq => "files-batch-stop", FilesBatchStopReply;
    FilesBatchRunReq => "files-batch-run", BatchRun;
    FilesBatchAnswerReq => "files-batch-answer", FilesBatchAnswerReply;
    FilesTextPartReq => "files-text-part", FilesTextPartReply;
    FilesTextSaveReq => "files-text-save", FilesWrittenReply;
    FilesPullReq => "files-pull", FilesPullReply;
    FilesPullPartReq => "files-pull-part", FilesPullPartReply;
    BookmarksReadReq => "bookmarks-read", Bookmarks;
    BookmarksEditReq => "bookmarks-edit", Bookmarks;
    DeployInstallReq => "deploy-install", Installed;
    DeployUninstallReq => "deploy-uninstall", Uninstalled;
    PlanFilesReq => "plan-files", PlanFiles;
    PluginsAddReq => "plugins-add", PluginList;
    PluginsRemoveReq => "plugins-remove", PluginList;
    TerminalSshReq => "terminal-ssh", SshCommand;
    UnfollowReq => "terminal-unfollow", ();
    ExitPolicyReadReq => "exit-policy-read", ExitPolicy;
    ExitPolicySetReq => "exit-policy-set", ExitPolicy;
    AssetsSyncReq => "assets-sync", AssetsSynced;
    AssetsCatalogReq => "assets-catalog", CatalogReply;
    AssetsCatalogMergeReq => "assets-catalog-merge", CatalogReply;
    MachineReadReq => "machine-read", MachineRead;
    MachineWakeReq => "machine-wake", MachineState;
    MachineStopReq => "machine-stop", MachineStopped;
    MachineInterruptsReq => "machine-interrupts", MachineInterruptsReply;
    DiagnosticsReportReq => "diagnostics-report", DiagnosticsReport;
    // 记录那一格是原样的一团（`Value`）：各端照自己的读法再判（手机核心 `record::mend_records` · 壳搬成品）。
    HistoryReadReq => "history-read", HistoryRead;
    HistoryTailReq => "history-tail", HistoryTail;
    HistoryLinesReq => "history-lines", HistoryLines;
    TransferCopyReq => "transfer-copy", BatchReply;
    QuotaReadReq => "quota-read", QuotaRead;
    RotationFactsReq => "rotation-facts", RotationFactsReply;
    RotationStrategiesReq => "rotation-strategies", RotationStrategiesReply;
    RotationViewReq => "rotation-view", RotationViewReply;
    RotationSettingsReq => "rotation-settings", RotStrategyRev;
    RotationPlanReq => "rotation-plan", RotDone;
    RotationJoinReq => "rotation-join", RotDone;
    RotationStrategyAddReq => "rotation-strategy-add", RotStrategyId;
    RotationStrategyCopyReq => "rotation-strategy-copy", RotStrategyId;
    RotationStrategyRenameReq => "rotation-strategy-rename", RotStrategyId;
    RotationStrategyTzReq => "rotation-strategy-tz", RotStrategyRev;
    RotationStrategyRewriteReq => "rotation-strategy-rewrite", RotStrategyRev;
    RotationStrategyDeleteReq => "rotation-strategy-delete", RotDone;
    RotationTempReq => "rotation-temp", RotationTempReply;
    RotationUseNowReq => "rotation-use-now", RotDone;
    RotationTryReq => "rotation-try", RotationTryReply;
    TerminalsListReq => "terminals-list", TerminalsList;
    TerminalPreviewReq => "terminal-preview", Preview;
    TerminalInputReq => "terminal-input", Sent;
    HistorySearchReq => "history-search", HistorySearchReply;
    HistoryListReq => "history-list", Patch<HistoryHead, HistoryRow>;
    AccountsListReq => "accounts-list", AccountsList;
    AnswerReq => "needs-answer", Answered;
    ResyncReq => "resync", Resynced;
    SessionsNeedsReq => "sessions-needs", NeedsList;
    SessionCommandsReq => "session-commands", SessionCommands;
    ComposeHintReq => "compose-hint", ComposeHint;
    SessionWindowReq => "session-window", SessionWindow;
    SessionModelReq => "session-model", ModelSwitched;
    SessionPermissionReq => "session-permission", ModeSwitched;
    SessionOpenReq => "session-open", Opened;
    OpenFactsReq => "session-open-facts", OpenFacts;
    ArriveAsk => "session-arrive", ArriveEnd;
    SessionQueuePutReq => "session-queue-put", QueuePut;
    SessionQueueCancelReq => "session-queue-cancel", QueueCancelled;
    SessionQueueReadReq => "session-queue-read", QueueList;
    SessionRewindOptionsReq => "session-rewind-options", RewindOptions;
    SessionAttachmentCheckReq => "session-attachment-check", SessionAttachmentCheckReply;
    SessionAttachmentCommitReq => "session-attachment-commit", SessionAttachmentCommitReply;
    SessionAttachmentDropReq => "session-attachment-drop", SessionAttachmentDropReply;
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/call_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/reply_goldens_tests.rs"]
mod reply_goldens_tests;
