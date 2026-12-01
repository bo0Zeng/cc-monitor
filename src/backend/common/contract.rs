//! 契约错的那一句话：调用方是我们自己的代码（monitor / 前端 / 另一台后端）发来的请求格式不对 —— 缺字段、类型不对、越界、链路 id 重复 ……
//! 用户手上没有东西造得出它们，只有版本错位或我们的 bug 才会出现（线上 `code`：`bad_args` / `bad_request`）。
//!
//! 进文案表的只有一句（`beContract.malformed.say`「请求格式不对」）；`detail` 是给报 bug 的人看的诊断，写英文、不进表、不上句子，
//! 进原话（复制详情的「原话」那一行：看的人知道缺的是哪一格、要什么形状，不必去翻那台的日志），另记一行 warn 日志（这台后端的日志）。
//! 调用处写 `contract::malformed_said("missing `to`")`，一眼认得出「这是契约错，不是对用户说的话」。
//! 判哪句算契约错：值能不能来自用户手敲。会话名、目录、`--ccm-tmux=<名>` 这种用户打得出来的，不归这里，各自进表说人话；判不准的也不归这里。
//! `detail` 里出现汉字 ⇒ 普查会把那个字面量数成对外文案 ⇒ `copy-ledgers.vitest.ts` 的 CP2（全仓对外字面量零条）红。

/// 契约错交整份 `Said`（`detail`：英文诊断）：记一行 warn 日志（这台后端的日志），拼那一份只经 `copy_core::said::malformed_said`；
/// 码由调用处定（`Said::new(码, ..)` · `.coded(码)` · typed 枚举那一支）。
pub fn malformed_said(detail: &str) -> crate::said::Said {
    tracing::warn!("contract: malformed request: {detail}");
    copy_core::said::malformed_said(detail)
}

// 判据读「契约错记进日志的那条诊断」的 `tests::diag`：本包与上层各族的测试档共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/common/contract_support.rs"]
pub mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/common/contract_tests.rs"]
mod judges;
