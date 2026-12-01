//! files 的控制面：书签 · 两台之间复制 · 代窗口跑一组。

// 本机后端代窗口跑一组（`files-batch-run` · `files-batch-answer`）：照 `batch_core::run`，看板在这里，帧带写好的字。
pub mod batch_run;
// 这台的书签（`~/.cc-monitor/bookmarks.json`）：读 · 锁里读—改—写，文件窗口与手机按机器名问
pub mod bookmarks;
// 本机后端代窗口存大文本与拉图（`files-text-part` · `files-text-save` · `files-pull` · `files-pull-part`）：窗口只截段装运，分块那一圈在这里。
pub mod text_relay;
// 两台之间复制一组（`transfer-copy`）的 SFTP 腿：上传进那台暂存区 · 下载落到本机（写经分派交来的写句柄）。
pub(crate) mod transfer;
pub mod transfer_copy; // 两台之间复制一组（经本机中转，目录整棵、逐项结局）
