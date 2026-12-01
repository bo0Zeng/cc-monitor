//! **手写的一次性子命令**：`(子命令, 用法, 一句话, 实现)`。不归哪个功能的住这里（[`ONESHOTS`]），归功能的登在那个功能的
//! `Feature.oneshots`（`stream/inbound/registry/<功能>.rs`）。全集 ＝ [`all`]：`main` 查它分派，闸门 `stream::cli::is_subcommand`
//! 与列全部命令的口（`stream::catalog`，行序就是 [`all`] 的先后）照它认（文档料，不是对外文案）。
//!
//! 别的子命令都从这台开着的命令 `inbound::live` 派生（`stream::cli::handles`）。表里一行没有实现编不过。

// 一次性子命令的形状住登记形状那一份（各功能的 `Feature.oneshots` 也用它）。
pub use crate::wire::spec::{Call, Oneshot, OneshotRow};

/// 不归哪个功能的那几条。
pub const ONESHOTS: &[OneshotRow] = &[(
    "--commands",
    "[--feature <功能>] [--reads] [--agent]",
    "列出全部命令及其用途：向 stdout 输出一行 `{commands: [{cmd?, cli?, usage?, what, args?, tier?, feature?}]}`（`cmd` 帧命令名 · `cli` 子命令 · `what` 一句话说明 · `args` 是否接受参数 · `tier` 写入语义：`read` 只读 · `target` 幂等 · `cas` 条件写入 · `keyed` 带幂等键 · `action` 动作 · `feature` 所属功能；仅在流上可用的命令没有 `cli`，CLI 独有的命令没有 `cmd` 与 `tier`）；筛选条件可叠加：`--feature` 只列出该功能的命令 · `--reads` 只列出 `tier` 为 `read` 的命令 · `--agent` 只列出 agent 可用的命令",
    |c| Box::pin(async move { crate::stream::catalog::run(c.args, c.tz) }),
)];

/// 全部一次性子命令：不归功能的那几条，接着这台开着的插件登的（照 `FEATURES` 的先后）。
pub fn all() -> impl Iterator<Item = &'static OneshotRow> {
    use crate::stream::inbound::registry;
    ONESHOTS.iter().chain(registry::oneshots_in(registry::on()))
}

/// 全集里这一条子命令的实现。
pub fn oneshot(flag: &str) -> Option<Oneshot> {
    all().find(|(t, ..)| *t == flag).map(|(.., f)| *f)
}
