//! 系统剪贴板：全产品的复制（复制详情 · 复制命令 · 代码块复制 …）与登录抽屉的［粘贴］只这一个家（界面经 [`clipboard_write`] · [`clipboard_read`]，`src/frontend/ui/clipboard.ts`）。
//!
//! 为什么不让网页自己写（`navigator.clipboard.writeText`）：WebView2 在系统剪贴板被别的程序占着（打开不关）时照样回成功，
//! 界面就说「已复制」而剪贴板里还是旧的（WIN5 · 10-08 虚拟机现打）。这里走系统接口（arboard，各平台的做法在它里面），回的是真成败：
//! - Windows：`OpenClipboard` 被占着 ⇒ 重试几次仍打不开回错（`ClipboardOccupied`）。
//! - Linux：Wayland 合成器支持 data-control 那一档 ⇒ 经它写；不支持 ⇒ 经 X11（含 XWayland）写，X 服务器确认拿到了所有权才算成；
//!   两样都没有 ⇒ 回错（界面走「就地展开全选」）。X11 上内容由持有者那一侧供给，所以那份句柄常驻进程，不随一次写丢掉。

use crate::detail::Shell as _;
use copy_core::copy_text;
use copy_core::said::Said;
use std::sync::Mutex;

/// 常驻的那份句柄（第一次写时建；写失败就丢掉，下一次重建 —— 合成器 / X 服务器换了也接得上）。
static BOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// 把 `text` 写进系统剪贴板。写不进 ⇒ 下层原话。
fn write_text(text: &str) -> Result<(), String> {
    let mut slot = BOARD.lock().unwrap_or_else(|p| p.into_inner());
    let mut board = match slot.take() {
        Some(b) => b,
        None => arboard::Clipboard::new().map_err(|e| e.to_string())?,
    };
    board.set_text(text).map_err(|e| e.to_string())?;
    *slot = Some(board);
    Ok(())
}

/// 系统那一下的结果 ⇒ 回界面的那一形：成 ⇒ 原样；没成 ⇒ `said` 那一句 ＋ 原话；崩了 ⇒ 崩了那一句（命令名由调用的那条命令挂上）。
/// 不碰系统剪贴板（判据直接喂结果）。
fn answered<T>(got: Result<Result<T, String>, Said>, said: String) -> Result<T, Said> {
    got.and_then(|r| r.map_err(|raw| Said::with_raw(said, raw)))
}

/// IPC：把 `text` 写进系统剪贴板；写不进 ⇒「写不进剪贴板」＋ 原话（界面据此走就地展开全选，不说「已复制」）。
#[tauri::command]
pub async fn clipboard_write(text: String) -> Result<(), cmd_wire::failed::Failed> {
    let got = tokio::task::spawn_blocking(move || write_text(&text))
        .await
        .map_err(Said::crashed);
    answered(got, copy_text("rsShellCmd.clipboard.failed", &[]))
        .map_err(|s| s.named("clipboard_write"))
}

/// 读系统剪贴板里的文字。读不出 ⇒ 下层原话。
fn read_text() -> Result<String, String> {
    let mut slot = BOARD.lock().unwrap_or_else(|p| p.into_inner());
    let mut board = match slot.take() {
        Some(b) => b,
        None => arboard::Clipboard::new().map_err(|e| e.to_string())?,
    };
    let got = board.get_text().map_err(|e| e.to_string());
    *slot = Some(board);
    got
}

/// IPC：读系统剪贴板里的文字（登录抽屉［粘贴］：原样填进那一格，不判像不像）；读不出 ⇒「读不出剪贴板」＋ 原话。
#[tauri::command]
pub async fn clipboard_read() -> Result<String, cmd_wire::failed::Failed> {
    let got = tokio::task::spawn_blocking(read_text)
        .await
        .map_err(Said::crashed);
    answered(got, copy_text("rsShellCmd.clipboard.readFailed", &[]))
        .map_err(|s| s.named("clipboard_read"))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/shell/clipboard_tests.rs"]
mod clipboard_tests;
