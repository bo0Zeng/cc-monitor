//! **聊天附件那一份的字节，壳只放进本机暂存区**：webview 只给 `File`（没有本机路径）⇒ 主界面交原样字节，壳写成
//! `~/.cc-monitor/staging/<随机 32 位十六进制>.part`（只给本人），回那条路径。问收不收 · 逐块送 · 提交 · 断了重排都是本机后端的事
//! （`attach-draft-put` 交它这条路径，`backend/control/sessions/record/attach_upload.rs`），壳不分块、不问那台。
//!
//! ```text
//! 界面 attach-draft.ts ──attach_stage（原样字节）──▶ 本文件 ──写进本机暂存区──▶ 回路径 ──▶ 界面交 attach-draft-put
//! ```
//!
//! 原样字节只在 Tauri 自带的 IPC 协议上是请求体本身（壳的 CSP 放行它，`tauri.conf.json`）；那条协议被拦、退到 postMessage 时
//! 字节被写成 JSON 数组 ⇒ 这里只收原样字节一形，别的形照实说。
//! 没成回壳命令那一形（`cmd_wire::failed::Failed`，[`crate::detail::Shell::named`]）：那一句说哪一步、为什么，系统原话进复制详情。

// 收 `Request<'_>`（引用）的异步命令：tauri 的命令宏在它旁边生成一道「必须回 `Result`」的编译期检查（`let _: &dyn …`），
// 那一句落在本模块里、不在任何函数里 ⇒ 放行只能写在模块这一层；本文件自己的代码不写 `let _`。
#![expect(
    clippy::let_underscore_must_use,
    reason = "tauri 命令宏给收引用的异步命令生成的「必须回 Result」检查"
)]

use crate::detail::Shell as _;
use cmd_wire::failed::Failed;
use copy_core::said::Said;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use tauri::ipc::InvokeBody;

/// 写一份进 `staging` 那个目录（不在就建、只给本人）：名字是 `stem`（32 位十六进制）＋ `.part`；回那份的路径。已在 ⇒ 拒。
/// 没成 ⇒「写入失败 · <路径> · <原因>」，系统原话进详情。
pub(crate) fn put_into(staging: &Path, stem: &str, bytes: &[u8]) -> Result<PathBuf, Said> {
    crate::platform::fs::ensure_private_dir(staging)?;
    let at = staging.join(format!("{stem}.part"));
    let wrote = |e: std::io::Error| Said {
        raw: Some(e.to_string()),
        ..Said::of(
            "reason.fs.writeFailed",
            &[
                ("path", &at.display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        )
    };
    let mut f = platform_core::atomic::create_new_private(&at).map_err(&wrote)?;
    f.write_all(bytes).map_err(&wrote)?;
    f.sync_all().map_err(&wrote)?;
    Ok(at)
}

/// 一问的请求体放进暂存区（`staging` ＝ 家目录底下那个暂存区；找不到家 ⇒ `None`）。请求体只收原样字节一形。
pub(crate) fn stage(
    body: &InvokeBody,
    staging: Option<PathBuf>,
    stem: &str,
) -> Result<PathBuf, Said> {
    let InvokeBody::Raw(bytes) = body else {
        return Err(Said::of("rsAttachStage.stage.notBytes", &[]));
    };
    let staging = staging.ok_or_else(|| Said::of("rsConfig.write.noHome", &[]))?;
    put_into(&staging, stem, bytes)
}

/// 主界面交一份附件的原样字节：写进本机暂存区，回那条路径（交 `attach-draft-put`）。
#[tauri::command]
pub async fn attach_stage(request: tauri::ipc::Request<'_>) -> Result<String, Failed> {
    let body = request.body().clone();
    let staging = crate::data_paths::home().map(|h| h.join(relay_route_core::STAGING_DIR_REL));
    let stem = uuid::Uuid::new_v4().simple().to_string();
    let at = tauri::async_runtime::spawn_blocking(move || stage(&body, staging, &stem))
        .await
        .map_err(Said::crashed)
        .and_then(|r| r)
        .map_err(|s| {
            tracing::warn!("attach_stage: {}", s.logged());
            s.named("attach_stage")
        })?;
    Ok(at.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "../../../../tests/frontend/shell/attach_stage_tests.rs"]
mod tests;
