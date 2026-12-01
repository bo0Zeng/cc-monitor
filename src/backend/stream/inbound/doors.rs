//! 本进程里几条帧命令对后端其余部分开的门：资产域够用户文件那一扇（`stream/entry.rs` 起的那几样后台事也递它）· 两台之间枢纽问这台自己那一跳。

use super::spec::{invoke, CommandSpec, Prepared};
use crate::common::door::Door;
use crate::common::said::Said;
use crate::wire::typed::Command;
use crate::wire::Request;
use cmd_wire::files as wire;
use cmd_wire::Call;

/// 资产域（`assets/`）够用户文件的那一扇门：这台文件管理那一族的本体，每一问按入参类型直接问它那一条
/// （读的经 `files_face::in_process`，写的经 `files_write_face::in_process`：同那几条帧命令的本体、同一份线上类型）。
/// 住入方向是因为文件管理面的写句柄（`Face`）只有分派这一层造：写的那几问经 `spec::with_face` 领一份、只活这一问；
/// 资产模块只拿这个门，拿不到句柄，也不直呼 `files::write`。
#[derive(Clone, Copy)]
pub(crate) struct LocalFiles;

impl Door for LocalFiles {
    fn home(&self, req: wire::HomeReq) -> Result<wire::FilesPathReply, Said> {
        crate::faces::files::files_face::in_process(req)
    }
    fn stat(&self, req: wire::StatReq) -> Result<wire::StatReply, Said> {
        crate::faces::files::files_face::in_process(req)
    }
    fn ls(&self, req: wire::LsReq) -> Result<wire::LsReply, Said> {
        crate::faces::files::files_face::in_process(req)
    }
    fn peek(&self, req: wire::FilesPeekReq) -> Result<wire::FilesPeekReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn put(&self, req: wire::FilesPutReq) -> Result<wire::FilesPutReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn delete(
        &self,
        req: wire::FilesDeleteReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn copy(&self, req: wire::FilesCopyReq) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn mkdir(&self, req: wire::FilesMkdirReq) -> Result<wire::FilesPathReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn link(&self, req: wire::FilesLinkReq) -> Result<wire::FilesPathReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn rename_to(&self, req: wire::FilesRenameReq) -> Result<wire::FilesPathReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
    fn chmod(&self, req: wire::FilesChmodReq) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        crate::faces::files::files_write_face::in_process(req)
    }
}

/// 门找命令：分派那一个 `lookup`（这台开着的插件登的），名字还得在这扇门放行的那几条里；不然 ⇒ `unknown_command`。
fn allowed(cmd: &str, allow: &[&str]) -> Result<&'static CommandSpec, Said> {
    super::lookup(cmd)
        .filter(|s| allow.contains(&s.name))
        .ok_or_else(|| Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()))
}

/// 两台之间那几件的枢纽问**这台自己**的那一跳：本进程那几条内层命令本身（阻塞档，原样调它们的 `run`）。
/// 限 `assets::hub_inner::NAMES` 那几条 —— 枢纽不是一扇通到任意命令的门。
pub(crate) struct LocalFrames {
    /// 引起这一趟的请求信封里的时区（内层命令照它写「几点」，问别台时转过去）。
    tz: crate::common::time::Tz,
    /// 写自家状态的句柄：内层那几条里写装记录的（`BlockingOwn`）要它。由引起这一趟的那条命令（它自己就是 `AsyncOwning`）递进来。
    own: crate::platform::Own,
}

impl crate::wire::typed::Here for LocalFrames {
    fn ask(&self, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value, Said> {
        let spec = allowed(cmd, crate::assets::hub_inner::NAMES)?;
        let req = Request {
            id: "in-process".to_string(),
            cmd: cmd.to_string(),
            args,
            tz: self.tz.clone(),
            ..Default::default()
        };
        // 内层那几条都在阻塞档（读 · 带码的读 · 写装记录）；枢纽在阻塞线程上问，异步档不问。
        let Some(Prepared::Blocking(run)) = invoke(spec.run, &super::hands(Some(&self.own))) else {
            return Err(Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()));
        };
        run(req).map(|a| a.data.unwrap_or(serde_json::Value::Null))
    }

    fn viewer_tz(&self) -> crate::common::time::Tz {
        self.tz.clone()
    }
}

/// `tz` ＝ 引起这一趟的那条请求的信封 `tz`；`own` ＝ 分派递给那条命令的写句柄。
pub(super) fn hub_here(
    tz: &crate::common::time::Tz,
    own: &crate::platform::Own,
) -> std::sync::Arc<dyn crate::wire::typed::Here> {
    std::sync::Arc::new(LocalFrames {
        tz: tz.clone(),
        own: own.clone(),
    })
}

/// 桌面附件草稿那一圈问**这台自己**的那一跳（会话就在本机：`control/sessions/record/attach_upload.rs`）：本进程那几条命令本身（阻塞档，原样调它们的 `run`）。
/// 限 [`ATTACH_HERE`] 那几条 —— 不是一扇通到任意命令的门。进程起来时装给那一圈（`stream/entry.rs`）。
pub(crate) struct AttachHere;

/// 附件那一圈问这台自己放行的那几条（都在阻塞档）。
const ATTACH_HERE: &[&str] = &[
    <crate::faces::files::files_write_face::SessionAttachmentCheck as Command>::NAME,
    <crate::faces::files::files_write_face::SessionAttachmentCommit as Command>::NAME,
    <crate::faces::files::files_write_face::SessionAttachmentDrop as Command>::NAME,
    <wire::FilesStageChunkReq as Call>::NAME,
];

impl crate::control::sessions::record::attach_upload::Here for AttachHere {
    fn ask(
        &self,
        cmd: &str,
        args: serde_json::Value,
        body: Option<Vec<u8>>,
    ) -> Result<serde_json::Value, Said> {
        let spec = allowed(cmd, ATTACH_HERE)?;
        let req = Request {
            id: "in-process".to_string(),
            cmd: cmd.to_string(),
            args,
            body,
            ..Default::default()
        };
        let Some(Prepared::Blocking(run)) = invoke(spec.run, &super::hands(None)) else {
            return Err(Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()));
        };
        run(req).map(|a| a.data.unwrap_or(serde_json::Value::Null))
    }
}

/// 本机后端代窗口跑一组（`control/files/batch_run.rs`）在**这台自己**做的那一跳：同一台上那三条照命令表那一行（阻塞档，原样调它们的 `run`，
/// `exists` 带同名清单），两台之间搬照 `transfer_copy::run_with`（写本机暂存的句柄在这里领、只活这一趟）。
/// 限 [`BATCH_HERE`] 与 `transfer-copy` —— 不是一扇通到任意命令的门。进程起来时装给那一圈（`stream/entry.rs`）。
pub(crate) struct BatchHere;

/// 一组问这台自己放行的那几条（都在阻塞档）。
const BATCH_HERE: &[&str] = &[
    <wire::FilesCopyReq as Call>::NAME,
    <wire::FilesDeleteReq as Call>::NAME,
    <wire::FilesChmodReq as Call>::NAME,
];

impl crate::control::files::batch_run::Here for BatchHere {
    fn ask(
        &self,
        cmd: &str,
        args: serde_json::Value,
        tz: &crate::common::time::Tz,
    ) -> Result<serde_json::Value, Said> {
        if cmd == <cmd_wire::files::transfer::TransferCopyReq as Call>::NAME {
            let req = serde_json::from_value(args).map_err(|e| {
                crate::common::contract::malformed_said(&e.to_string()).coded("bad_args")
            })?;
            #[expect(
                clippy::disallowed_methods,
                reason = "文件管理写句柄只在分派那一层造：本机后端代跑的两台之间搬写本机暂存，句柄只活这一趟"
            )]
            let face = crate::platform::fs::Face::issue();
            return crate::control::files::transfer_copy::run_with(face, req)
                .map(|r| serde_json::to_value(r).unwrap_or(serde_json::Value::Null))
                .map_err(crate::wire::typed::Codes::into_said);
        }
        let spec = allowed(cmd, BATCH_HERE)?;
        let req = Request {
            id: "in-process".to_string(),
            cmd: cmd.to_string(),
            args,
            tz: tz.clone(),
            ..Default::default()
        };
        let Some(Prepared::Blocking(run)) = invoke(spec.run, &super::hands(None)) else {
            return Err(Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()));
        };
        run(req).map(|a| a.data.unwrap_or(serde_json::Value::Null))
    }
}

/// 本机后端代窗口存大文本与拉图（`control/files/text_relay.rs`）在**这台自己**做的那一跳：分块进暂存区 · 提交 · 逐块读（阻塞档，带体进、带体出）。
/// 限 [`TEXT_HERE`] 那几条。进程起来时装给那一圈（`stream/entry.rs`）。
pub(crate) struct TextHere;

const TEXT_HERE: &[&str] = &[
    <wire::FilesStageChunkReq as Call>::NAME,
    <wire::FilesCommitTextReq as Call>::NAME,
    <wire::ReadChunkReq as Call>::NAME,
];

impl crate::control::files::text_relay::Here for TextHere {
    fn ask(
        &self,
        cmd: &str,
        args: serde_json::Value,
        body: Option<Vec<u8>>,
    ) -> Result<cmd_wire::frame::Answer, Said> {
        let spec = allowed(cmd, TEXT_HERE)?;
        let req = Request {
            id: "in-process".to_string(),
            cmd: cmd.to_string(),
            args,
            body,
            ..Default::default()
        };
        let Some(Prepared::Blocking(run)) = invoke(spec.run, &super::hands(None)) else {
            return Err(Said::new(cmd_wire::UNKNOWN_COMMAND, cmd.to_string()));
        };
        run(req)
    }
}
