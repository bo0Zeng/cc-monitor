//! 列全部命令与用途的那个口：`ccm -- --commands`。
//!
//! 料全是现成的、一处不另抄：帧命令 ⇒ 这台开着的插件登的那几条（[`crate::stream::inbound::registry::on`]：功能名 · 名字 · 一句话 · 收不收参数 · 写法）；
//! 上不上 CLI 面 ⇒ [`crate::stream::cli::cli_exposed`]；CLI 独有的那几条 ⇒ [`crate::stream::oneshot::ONESHOTS`] 接上各插件登的（同 [`crate::stream::oneshot::all`] 的先后）。
//! 读它的：这个子命令本身（随二进制走，装了 ccm 的机器上都问得到）· 协议参考 `IPC-COMMANDS.md` 的 CLI 那一节 ·
//! skill 说明书里的命令段（两份都是测试里照 [`catalog`] 现打的生成物）。
//! 口列的命令集 ＝ 分派表（帧面 `inbound::live` · CLI 面 `stream::cli::is_subcommand`）两向相等，判据住测试那一侧。
//!
//! 筛选（跟在 `--commands` 后面、可叠，全是「且」）：[`FEATURE_FLAG`] `<功能>` · [`READS_FLAG`] · [`AGENT_FLAG`]。不带 ⇒ 全部，行与先后照旧。

use crate::common::said::Said;
use crate::wire::spec::{CommandSpec, Write as Tier};
use serde::Serialize;
use std::io::Write;

/// 只列这个功能的（帧命令 · 它登的 CLI 独有那几条）。
pub(crate) const FEATURE_FLAG: &str = "--feature";
/// 只列写法是只读的帧命令（CLI 独有那几条登记行上没有写法，不算只读）。
pub(crate) const READS_FLAG: &str = "--reads";
/// 只列 agent 用得上的（判法只在 [`agent_usable`] 一处）。
pub(crate) const AGENT_FLAG: &str = "--agent";

/// 一条命令：帧命令 `cmd` 与子命令 `cli` 至少有一样（只在流上的没有 `cli`，CLI 独有的没有 `cmd`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Entry {
    /// 帧命令名（流上 `{cmd}` 的那个）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cmd: Option<&'static str>,
    /// 一次性子命令（`ccm -- <cli>`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cli: Option<String>,
    /// CLI 独有那几条在子命令后面跟的词。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) usage: Option<&'static str>,
    /// 一句话：这条命令做什么。
    pub(crate) what: &'static str,
    /// 收不收参数（一段 JSON，CLI 面从 stdin 读）；CLI 独有那几条照 `usage`，不带这一格。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) args: Option<bool>,
    /// 写入语义（[`tier_word`]）：帧命令取自登记行；一次性子命令的登记行没有写入语义，不带该字段。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tier: Option<&'static str>,
    /// 帧命令归哪个功能（登记处那一份的名字）；一次性子命令那几行线上只有 `cli` · `usage` · `what`，不带这一格。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) feature: Option<&'static str>,
    /// 这一行归哪个功能（帧命令同 `feature`；一次性子命令照登它的那个功能，不归功能的缺）：`--feature` 筛选用，不上线。
    #[serde(skip)]
    pub(crate) home: Option<&'static str>,
    /// agent 用不用得上（[`agent_usable`]）：筛选用，不上线。
    #[serde(skip)]
    pub(crate) agent: bool,
}

/// 写入语义的线上词：`read` 只读 · `target` 幂等（重复执行结果相同）· `cas` 条件写入（带版本号）· `keyed` 带幂等键（同一编号返回首次的结果）· `action` 动作（不自动重试）。
pub(crate) fn tier_word(w: Tier) -> &'static str {
    match w {
        Tier::Read => "read",
        Tier::Target => "target",
        Tier::Cas(_) => "cas",
        Tier::Keyed(_) => "keyed",
        Tier::Action => "action",
    }
}

/// agent 用不用得上一条帧命令：**判法只住这一处**（`--agent` 筛选与别处都只问它）。
/// 登记处去处表里有的 ⇒ 归某份 agent skill 才算（[`crate::stream::inbound::registry::for_agent`]）；
/// 插件绑进来的不在表里 ⇒ 登记行不是 `.ui_only` 就算。
pub(crate) fn agent_usable(spec: &CommandSpec) -> bool {
    use crate::stream::inbound::registry::{audience_of, for_agent};
    match audience_of(spec.name) {
        Some(_) => for_agent(spec.name),
        None => !matches!(spec.cli, crate::wire::spec::Cli::UiOnly(_)),
    }
}

/// 全部命令：帧命令照开着的插件的先后，接着 CLI 独有的照 `oneshot::all()` 的先后（不归功能的在前，开着的插件的照 `FEATURES`）。
pub(crate) fn catalog() -> Vec<Entry> {
    let on = crate::stream::inbound::registry::on();
    let frame = on.iter().flat_map(|f| {
        f.commands.iter().map(move |s| Entry {
            cmd: Some(s.name),
            cli: crate::stream::cli::cli_exposed(s).then(|| crate::stream::cli::flag_of(s.name)),
            usage: None,
            what: s.summary.trim_end_matches('。'),
            args: Some(s.takes_input),
            tier: s.write.map(tier_word),
            feature: Some(f.name),
            home: Some(f.name),
            agent: agent_usable(s),
        })
    });
    let oneshots = crate::stream::oneshot::ONESHOTS
        .iter()
        .map(|row| (None, row))
        .chain(
            on.iter()
                .flat_map(|f| f.oneshots.iter().map(move |row| (Some(f.name), row))),
        );
    let cli_only = oneshots.map(|(home, (f, usage, what, _))| Entry {
        cmd: None,
        cli: Some(f.to_string()),
        usage: (!usage.is_empty()).then_some(*usage),
        what,
        args: None,
        tier: None,
        feature: None,
        home,
        agent: true,
    });
    frame.chain(cli_only).collect()
}

/// 跟在 `--commands` 后面的筛选。
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Filter {
    feature: Option<String>,
    reads: bool,
    agent: bool,
}

impl Filter {
    fn keeps(&self, e: &Entry) -> bool {
        self.feature.as_deref().is_none_or(|f| e.home == Some(f))
            && (!self.reads || e.tier == Some(tier_word(Tier::Read)))
            && (!self.agent || e.agent)
    }
}

fn bad_args(why: &str) -> Said {
    crate::wire::cli_args::bad_args(why)
}

/// 读 `--commands` 后面那几个词（`opts` 不含 `--commands` 本身）。用法错 ⇒ `bad_args`（原话说认得哪几个）。
pub(crate) fn filter_of(opts: &[String]) -> Result<Filter, Said> {
    let mut got = Filter::default();
    let mut i = 0;
    while i < opts.len() {
        match opts[i].as_str() {
            FEATURE_FLAG => {
                let Some(v) = opts.get(i + 1).filter(|v| !v.starts_with("--")) else {
                    return Err(bad_args(&format!("{FEATURE_FLAG} needs a feature name")));
                };
                let known: Vec<&str> = crate::stream::inbound::registry::on()
                    .iter()
                    .map(|f| f.name)
                    .collect();
                if !known.contains(&v.as_str()) {
                    return Err(bad_args(&format!(
                        "{FEATURE_FLAG}: no feature `{v}` here; known: {}",
                        known.join(", ")
                    )));
                }
                if got.feature.replace(v.clone()).is_some() {
                    return Err(bad_args(&format!("{FEATURE_FLAG} given twice")));
                }
                i += 2;
            }
            READS_FLAG => {
                got.reads = true;
                i += 1;
            }
            AGENT_FLAG => {
                got.agent = true;
                i += 1;
            }
            other => {
                return Err(bad_args(&format!(
                    "--commands does not take {other}; it takes {FEATURE_FLAG} <feature> · {READS_FLAG} · {AGENT_FLAG}"
                )))
            }
        }
    }
    Ok(got)
}

/// `--commands`：stdout 一行 `{commands: [...]}`、退出 0；筛选写错 ⇒ stderr 一行失败信封、退出 2。
pub fn run(args: &[String], tz: &crate::common::time::Tz) -> i32 {
    run_with(args, &mut std::io::stdout(), &mut std::io::stderr(), tz)
}

/// [`run`] 的本体：`args` 从子命令那一词起（`--commands …`），stdout / stderr 是入参（测试喂替身）。
pub(crate) fn run_with(
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    tz: &crate::common::time::Tz,
) -> i32 {
    let filter = match filter_of(args.get(1..).unwrap_or(&[])) {
        Ok(f) => f,
        Err(s) => {
            let f = crate::wire::detail::failed_of("commands", "bad_args", s);
            return crate::wire::detail::emit_to(&f, err, false, tz);
        }
    };
    let rows: Vec<Entry> = catalog().into_iter().filter(|e| filter.keeps(e)).collect();
    let line = serde_json::json!({ "commands": rows });
    match writeln!(out, "{line}") {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/stream/catalog_tests.rs"]
mod tests;
