//! files 的帧面：连进文件管理的三扇门（读 · 写 · 删会话）与书签。
//! 文件管理是独立的包（`backend-files`），它的 `pub` 项只经这三扇门上线。

// 书签那两条（typed）：bookmarks-read · bookmarks-edit，本体在 control/files/bookmarks.rs
pub mod bookmarks_face;
// 读的那几条（`files-ls` · `-stat` · `-find` …）与浏览名单。
pub mod files_face;
#[expect(
    clippy::disallowed_types,
    reason = "文件管理那扇门（删会话那一份）：处理器要文件管理写句柄"
)]
pub mod files_session_face;
#[expect(
    clippy::disallowed_types,
    reason = "文件管理那扇门（写面 · 上传提交 · 解压那一份）：处理器要文件管理写句柄"
)]
pub mod files_write_face;
pub mod skill; // 单开的那一份 skill（ccm-files）的内嵌表：登记处登它
