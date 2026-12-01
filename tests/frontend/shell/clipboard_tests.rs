//! 剪贴板两条命令回界面的那一形（`answered`）：成 ⇒ 原样；没成 ⇒ 那一句 ＋ 原话；崩了也回没成。
//! 不碰系统剪贴板：直接喂系统那一下的结果。失败时复制详情带命令名，由 `detail_tests` 对每条壳命令统一判。

use super::*;

/// 没成那一份：（那一句, 原话）。
fn said_of<T: std::fmt::Debug>(r: Result<T, Said>) -> (String, Option<String>) {
    let s = r.expect_err("没成却回了成");
    (s.said, s.raw)
}

/// ★ 写：成 ⇒ `Ok`；写不进 ⇒ 那一句是交进来的「写不进剪贴板」、原话照留（界面据此不说「已复制」）。
#[test]
fn a_write_that_did_not_land_comes_back_failed_with_its_raw_words() {
    let failed = || copy_text("rsShellCmd.clipboard.failed", &[]);
    assert_eq!(answered(Ok(Ok(())), failed()), Ok(()));
    assert_eq!(
        said_of(answered::<()>(
            Ok(Err("OpenClipboard 被占着".to_string())),
            failed()
        )),
        (failed(), Some("OpenClipboard 被占着".to_string()))
    );
}

/// ★ 读：读成 ⇒ 原样回文字（不修剪）；读不出 ⇒ 那一句是交进来的「读不出剪贴板」、原话照留。
#[test]
fn a_read_returns_the_text_as_is_or_failed_with_its_raw_words() {
    let failed = || copy_text("rsShellCmd.clipboard.readFailed", &[]);
    assert_eq!(
        answered(Ok(Ok("  sk-占位 \n".to_string())), failed()),
        Ok("  sk-占位 \n".to_string())
    );
    assert_eq!(
        said_of(answered::<String>(
            Ok(Err("没有 data-control 也没有 X11".to_string())),
            failed()
        )),
        (failed(), Some("没有 data-control 也没有 X11".to_string()))
    );
}

/// ★ 系统那一下崩了（阻塞线程没回来，命令里换成 `Said::crashed`）⇒ `answered` 原样透传那一份，不换成「写不进」那一句。
#[test]
fn a_crashed_system_call_comes_back_failed() {
    assert_eq!(
        said_of(answered::<()>(
            Err(Said::crashed("线程 panic")),
            copy_text("rsShellCmd.clipboard.failed", &[])
        )),
        (
            copy_text("rsShellCmd.self.crashed", &[]),
            Some("线程 panic".to_string())
        )
    );
}
