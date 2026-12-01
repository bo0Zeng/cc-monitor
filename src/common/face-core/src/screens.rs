//! 远端屏的那一跳（`ccm -- --screen-attach <屏> [--hold]`）两头共认的几样：命令词 · 没开成时往 stderr 写的那一行 ·
//! 读它说那台为什么没接上（本机后端问远端那一跳 · 手机核心同一份读法）。

use copy_core::copy_text;
use copy_core::said::Said;

/// 那一跳认的命令词。
pub const ATTACH: &str = "--screen-attach";
/// `--screen-attach` 之后：这一条就是持有者。
pub const HOLD: &str = "--hold";
/// [`failed_line`] 打头那一截。
pub const FAILED_PREFIX: &str = "ccm: ";

/// 看 `screen` 那块屏那一跳的词（`hold` ⇒ 这一条持有输入）。
pub fn attach_argv(screen: &str, hold: bool) -> Vec<&str> {
    let mut argv = vec![ATTACH, screen];
    if hold {
        argv.push(HOLD);
    }
    argv
}

/// 没开成 · 断了的那一行（stderr 末行）：`ccm: <码>\t<那一句>\t<原话>`（几格里的换行 · 制表压成空格；码缺 ⇒ 空）。
pub fn failed_line(s: &Said) -> String {
    let flat = |t: &str| t.replace(['\n', '\r', '\t'], " ");
    format!(
        "{FAILED_PREFIX}{}\t{}\t{}",
        flat(s.code.as_deref().unwrap_or_default()),
        flat(&s.said),
        flat(s.raw.as_deref().unwrap_or_default())
    )
}

/// 那台没接上为什么：`stderr` 是那一跳 stderr 的末尾。末行是 [`failed_line`] 那一形 ⇒ 原码原句、原话进详情；
/// 别的（读不出 · 空）⇒「屏 <屏> 的连接已结束」，`machine` 那台的原话进复制详情。
pub fn refusal(machine: &str, screen: &str, stderr: &[u8]) -> Said {
    let text = String::from_utf8_lossy(stderr);
    let last = text.trim_end().rsplit('\n').next().unwrap_or_default();
    let parts = last
        .strip_prefix(FAILED_PREFIX)
        .map(|l| l.splitn(3, '\t').collect::<Vec<_>>());
    // 原话空着时那一行以制表结尾，末尾的空白被剥掉 ⇒ 只剩两格，原话就是空的。
    match parts.as_deref() {
        Some([code, said, raw @ ..]) if !said.is_empty() => {
            let s = Said::from(said.to_string()).and_raw(raw.first().copied());
            if code.is_empty() {
                s
            } else {
                s.coded(code)
            }
        }
        _ => Said::with_raw(
            copy_text("beScreens.attach.ended", &[("id", screen)]),
            format!("{machine}: {}", text.trim()),
        ),
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/face-core/screens_tests.rs"]
mod tests;
