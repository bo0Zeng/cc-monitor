//! Codex 的答题口（注册表 `Adapter.asks` 那一格）：起会话时经 `-c` 给这一个会话挂上会话级钩子（连信任哈希一起交），
//! 钩子交来的「提交了一句 · 一轮结束 · 会话起来了」翻成统一事件（[`heard`]：会话在干什么先照它，记录只兜底）。
//!
//! 依据（codex-rs，核到 tag `rust-v0.167.0`；`rust-v0.159.2` 同形）：
//! - 钩子特性 Stable、默认开；事件名与入参形同 Claude Code（四种都带 `session_id` · `hook_event_name`）。
//!   钩子命令经 `sh -lc` / `cmd /C` 跑。
//! - `-c` 进的是会话层，不算托管来源 ⇒ 要信任才跑；信任状态读用户层与会话层的 `hooks.state."<键>".trusted_hash`
//!   ⇒ 同一发里一起交。不用 `--dangerously-bypass-hook-trust`：它连用户自己没信任过的钩子也放行。
//! - 信任键 · 信任哈希 · 版本门是 Codex 内部的规则，住 [`super::hook_trust`]。
//! - `-c` 的键按 `.` 硬切，会话层路径里带 `config.toml` 的点 ⇒ 信任那几格不能写成点路径，
//!   只能和钩子装进同一个 `-c hooks={…}` 内联表。
//!
//! 答题那一种（`PermissionRequest`）：入参读成一条待答的批准（[`read`]）。Codex 先跑钩子、钩子没给决定才弹批准框 ⇒ 每一条都挡着终端：
//! 钩子交给常驻就走、不给决定（答题口的 `decide` 不填），框照常在终端里弹，app 里答经读屏按键（[`SCREEN`]）。
//!
//! 这一家挂钩子的字段名 · 旗标只住这里（信任键里的来源路径住 [`super::hook_trust`]）。

use super::hook_trust::{hook_key, trusted_hash};
use crate::agents::{AgentEvent, AskFace, AskIn};
use serde_json::{json, Map, Value};

/// 注册表 `Adapter.asks` 那一格。
pub(crate) const FACE: AskFace = AskFace {
    launch_args,
    launch_flag: CONFIG_FLAG,
    // `-c` 可重复、各写各的键：用户自己写的那几条不读不并，我们那两个词照垫。
    merge: None,
    gate: Some(super::hook_trust::GATE),
    // 用户自己写 `-c hooks=…` 会整格盖掉我们那张表（[`overridden`]）。
    overridden: Some(overridden),
    read,
    // 不给决定：钩子交来的批准一律挡着终端（[`read`] 记 `blocks_terminal`），记下就放手、答经读屏按键（[`SCREEN`]）。
    decide: None,
    cannot,
    // 停不下：`PermissionRequest` 的回包只认 `behavior` ＋ 可缺的 `message`，带 `interrupt` Codex 当这道钩子失败
    // （codex-rs `rust-v0.167.0` permission-request 输出 schema）⇒ 经钩子答时「拒绝并停下」不出。
    // 挡着终端那一种经读屏答，拒绝那一下本就连这一轮也停（[`SCREEN`] 的 `deny_stops`）。
    stop_on_deny: false,
    heard,
    plugin: None,
    on_screen: Some(SCREEN),
};

/// 挡着终端的批准在终端里的那个框：认法与键位照真 codex 0.169 在私有 tmux 里起的测试会话实测
/// （宽 120 · 60 · 40 列 · 80×14 矮窗 · 多行命令 · 两条排队）。
pub(crate) const SCREEN: crate::agents::OnScreen = crate::agents::OnScreen {
    covers: screen_covers,
    read: box_on_screen,
    // 排着的不画 `k of n`（两条排队时一条一条出）：屏上说不出几条。
    queued: |_| None,
    keys: crate::agents::BoxKeys {
        confirm: crate::agents::Keystroke::Key("enter"),
        cancel: crate::agents::Keystroke::Key("esc"),
        up: crate::agents::Keystroke::Key("up"),
        down: crate::agents::Keystroke::Key("down"),
    },
    // 框里没有「只拒这一条」：末一项 `No, and tell Codex what to do differently (esc)` 连这一轮也停（实测 `Conversation interrupted`）。
    deny_stops: true,
    // 框都经 hook 交来，没有要从记录补的那一种。
    unhooked: None,
};

/// 框里那几行（实测 0.169）：问句 · 命令起头的记号。
const BOX_ASK: &str = "Would you like to run the following command?";
const BOX_CMD: &str = "$ ";

/// 命令下面那几项（认法是核心的 [`crate::agents::OptionList`]，实测 0.169）：光标 `›`，底行以 `Press enter to confirm` 起头；
/// 带编号，头一项以 `Yes, proceed` 起头、末尾画着快捷键 `(y)`，末一项（续行拼起来）以 `No, and tell Codex what to do differently` 起头。
const OPTIONS: crate::agents::OptionList = crate::agents::OptionList {
    cursor: '›',
    foot: "Press enter to confirm",
};
const ALLOW_HEAD: &str = "Yes, proceed";
const ALLOW_KEY: &str = "(y)";
const DENY_HEAD: &str = "No, and tell Codex what to do differently";

/// 只认过命令批准那一形（改文件 · MCP 那几种框没实测）。
fn screen_covers(a: &AskIn) -> bool {
    a.kind == crate::agents::AskKind::Approve && a.tool == "Bash" && command_in(&a.input).is_some()
}

/// 屏上正显示的是这一条的框 ⇒ 它的选项框：找得到框（[`box_of`]），`$ ` 起到选项之前那几行逐行拼回这一条的命令
/// （共用的 [`crate::agents::folds_into`]：按词折 · 硬折都认，别处空白差一个都不认）。
fn box_on_screen(lines: &[String], a: &AskIn) -> Option<crate::agents::ChoiceBox> {
    let cmd = screen_covers(a).then(|| command_in(&a.input)).flatten()?;
    let (pieces, choices) = box_of(lines)?;
    crate::agents::folds_into(&pieces, cmd).then_some(choices)
}

/// 选项那一段 ⇒ 选项框：带编号、头一项以 [`ALLOW_HEAD`] 起头且以快捷键 [`ALLOW_KEY`] 收尾 ⇒ 允许（带快捷键 `y`），
/// 末一项以 [`DENY_HEAD`] 起头 ⇒ 拒绝，别的 ⇒ 别的。
fn choices_of(listed: &crate::agents::Listed) -> Option<crate::agents::ChoiceBox> {
    use crate::agents::{BoxOption, ChoiceBox, Keystroke, Meaning};
    let (Some((_, head)), Some((_, tail))) = (listed.items.first(), listed.items.last()) else {
        return None;
    };
    let fits = listed.items.iter().all(|(n, _)| n.is_some())
        && head.starts_with(ALLOW_HEAD)
        && head.ends_with(ALLOW_KEY)
        && tail.starts_with(DENY_HEAD);
    let last = listed.items.len() - 1;
    fits.then(|| ChoiceBox {
        options: listed
            .items
            .iter()
            .enumerate()
            .map(|(i, (n, _))| BoxOption {
                meaning: match i {
                    0 => Meaning::Allow,
                    _ if i == last => Meaning::Deny,
                    _ => Meaning::Other,
                },
                number: *n,
                shortcut: (i == 0).then_some(Keystroke::Char("y")),
            })
            .collect(),
        cursor: Some(listed.cursor),
    })
}

/// 找屏上那个批准框（自下而上，全部满足才算）：
/// 1. 底行与它上面的选项（[`OPTIONS`] · [`choices_of`]）；
/// 2. 选项上面最近的 `$ ` 起头那一行到选项之前是命令；
/// 3. 再上面最近的问句（窄窗折成几行，拼到空行为止）正是 [`BOX_ASK`]。
///
/// 认出 ⇒（命令那几行（去掉 `$ `、去掉首尾空白）, 选项框）；认不出 ⇒ `None`。
fn box_of(lines: &[String]) -> Option<(Vec<&str>, crate::agents::ChoiceBox)> {
    let listed = OPTIONS.find(lines)?;
    let choices = choices_of(&listed)?;
    let first = listed.first;
    let dollar = lines[..first]
        .iter()
        .rposition(|l| l.trim_start().starts_with(BOX_CMD))?;
    let ask = lines[..dollar]
        .iter()
        .rposition(|l| BOX_ASK.starts_with(l.trim()) && !l.trim().is_empty())?;
    let asked: Vec<&str> = lines[ask..dollar]
        .iter()
        .map(|l| l.trim())
        .take_while(|t| !t.is_empty())
        .collect();
    if copy_core::collapse_ws(&asked.join(" ")) != BOX_ASK {
        return None;
    }
    let mut pieces: Vec<&str> = lines[dollar..first].iter().map(|l| l.trim()).collect();
    pieces[0] = pieces[0].strip_prefix(BOX_CMD.trim_end())?.trim_start();
    Some((pieces, choices))
}

/// 会话级覆盖那个旗标（可重复，每一发各写各的键）。
pub(crate) const CONFIG_FLAG: &str = "-c";
/// 钩子那一张表的键（`-c hooks={…}` 整张交）。
const HOOKS_KEY: &str = "hooks";
/// 信任状态那一格（`hooks.state`）。
const STATE_KEY: &str = "state";

const PROMPT_EVENT: &str = "UserPromptSubmit";
const STOP_EVENT: &str = "Stop";
const START_EVENT: &str = "SessionStart";
/// 答题那一种。
const ASK_EVENT: &str = "PermissionRequest";

/// 挂的那几种：（事件名, 键里那一段, 期限秒）。四种都交了就走（答题那一种挡着终端，不等人答）。
const HOOKS: [(&str, &str, u64); 4] = [
    (PROMPT_EVENT, "user_prompt_submit", EVENT_HOOK_TIMEOUT_SECS),
    (STOP_EVENT, "stop", EVENT_HOOK_TIMEOUT_SECS),
    (ASK_EVENT, "permission_request", HOOK_TIMEOUT_SECS),
    (START_EVENT, "session_start", EVENT_HOOK_TIMEOUT_SECS),
];
/// 一轮的那几种 hook 的期限（秒）：交给常驻就走，常驻卡住也不拖住 Codex。
pub(crate) const EVENT_HOOK_TIMEOUT_SECS: u64 = 10;
/// 答题那一种的期限（秒）：钩子交了就走、碰不到它；只是上限，数进了信任哈希（改它连哈希一起变）。
pub(crate) const HOOK_TIMEOUT_SECS: u64 = 3600;

/// `SessionStart` 里说「会话闲着等第一句」的那几种来源（`compact` 是一轮中途压完上下文，不算）。
const IDLE_STARTS: [&str; 4] = ["startup", "resume", "clear", "fork"];

/// 起会话时垫的那两个词：`-c` ＋ `hooks={…四种…, state={…各自的 trusted_hash…}}`。
pub fn launch_args(entry: &str) -> Vec<String> {
    let command = command_of(entry);
    let mut hooks = Map::new();
    let mut state = Map::new();
    for (event, label, timeout) in HOOKS {
        hooks.insert(
            event.to_string(),
            json!([{ "hooks": [{ "type": "command", "command": command, "timeout": timeout }] }]),
        );
        state.insert(
            hook_key(label),
            json!({ "trusted_hash": trusted_hash(label, &command, timeout) }),
        );
    }
    hooks.insert(STATE_KEY.to_string(), Value::Object(state));
    vec![
        CONFIG_FLAG.to_string(),
        format!("{HOOKS_KEY}={}", inline_toml(&Value::Object(hooks))),
    ]
}

/// 钩子那一行命令（经那一家的 shell 跑）：ccm 入口加引号 ＋ 入口那几个词（`-- --answer-hook codex`）。
pub(crate) fn command_of(entry: &str) -> String {
    let [end, flag] = crate::agents::asks::ANSWER_HOOK_WORDS;
    let quoted = if cfg!(windows) {
        format!("\"{entry}\"")
    } else {
        shell_quote_core::posix_quote(entry)
    };
    format!("{quoted} {end} {flag} {}", super::AGENT_KIND)
}

/// JSON ⇒ TOML 内联写法（`-c` 右边那一段按 TOML 解析）：键一律加引号；串用 JSON 的转义（TOML 基本串认同一套）。
/// 只出现串 · 整数 · 布尔 · 数组 · 表（我们自己造的那一份）。
fn inline_toml(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let parts: Vec<String> = m
                .iter()
                .map(|(k, v)| format!("{}={}", Value::String(k.clone()), inline_toml(v)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(inline_toml).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}

/// hook 的 stdin ⇒（会话 id, 统一事件）（注册表 `AskFace.heard`）。答题那一种 · 中途压缩的那次起来 · 缺会话 id ⇒ `None`。
pub fn heard(v: &Value) -> Option<(String, AgentEvent)> {
    let event = match v.get("hook_event_name").and_then(Value::as_str)? {
        PROMPT_EVENT => AgentEvent::PromptSubmitted,
        STOP_EVENT => AgentEvent::TurnEnded,
        START_EVENT
            if v.get("source")
                .and_then(Value::as_str)
                .is_some_and(|s| IDLE_STARTS.contains(&s)) =>
        {
            AgentEvent::TurnEnded
        }
        _ => return None,
    };
    let sid = v.get("session_id").and_then(Value::as_str)?.trim();
    (!sid.is_empty()).then(|| (sid.to_string(), event))
}

/// `PermissionRequest` 的入参 ⇒ 一条待答的批准（注册表 `AskFace.read`）。别的事件 · 缺会话 id / 工具名 ⇒ `None`。
/// 进这道钩子的全是批准（命令 `Bash` · 改文件 `apply_patch` · 写进跑着的命令 · MCP 工具 · 要权限），一律 `Approve`。
/// Codex 先跑钩子、钩子没给决定才弹批准框 ⇒ 挡着终端；它不给「以后不再问」的建议。
fn read(v: &Value) -> Option<AskIn> {
    if v.get("hook_event_name").and_then(Value::as_str) != Some(ASK_EVENT) {
        return None;
    }
    let sid = nonempty(v.get("session_id"))?;
    let tool = nonempty(v.get("tool_name"))?;
    let input = v.get("tool_input").cloned().unwrap_or(Value::Null);
    Some(AskIn {
        sid,
        kind: crate::agents::AskKind::Approve,
        what: what_of(&tool, &input),
        detail: detail_of(&tool, &input),
        tool,
        suggestions: Vec::new(),
        questions: Vec::new(),
        agent_id: nonempty(v.get("agent_id")),
        agent_type: nonempty(v.get("agent_type")),
        blocks_terminal: true,
        input,
    })
}

fn nonempty(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

/// 命令 · 补丁那一格（两种工具都放在 `command`）。
fn command_in(input: &Value) -> Option<&str> {
    input.get("command").and_then(Value::as_str)
}

/// 补丁里各段的文件头（`*** Add File: ` · `*** Update File: ` · `*** Delete File: `）。
const PATCH_HEADS: [&str; 3] = ["*** Add File: ", "*** Update File: ", "*** Delete File: "];

/// 钉条那一段：命令的头一行 · 补丁里头一个文件；别的说不出 ⇒ `None`。
fn what_of(tool: &str, input: &Value) -> Option<String> {
    let cmd = command_in(input)?;
    let line = match tool {
        "apply_patch" => cmd
            .lines()
            .find_map(|l| PATCH_HEADS.iter().find_map(|h| l.strip_prefix(h)))?,
        "Bash" => cmd.lines().next()?,
        _ => return None,
    };
    Some(line.trim().to_string()).filter(|s| !s.is_empty())
}

/// 要批的东西的全文（不截）：命令 · 补丁原文；别的工具 ⇒ 参数原样排开。
fn detail_of(tool: &str, input: &Value) -> String {
    match (tool, command_in(input)) {
        ("Bash" | "apply_patch", Some(c)) => c.to_string(),
        _ => serde_json::to_string_pretty(input).unwrap_or_default(),
    }
}

/// 用户自己写的 `-c hooks=…` 整格盖掉我们那一张 `-c hooks={…}`（注册表 `AskFace.overridden`）：`-c` 都在会话那一层、后写的胜，
/// 键按 `.` 切 ⇒ 键恰是 `hooks` 的那一条把整张表换掉；`hooks.state.x=…` 这种只动里面一格、不算。
/// 旗标的几种写法照 clap：`-c <值>` · `--config <值>` · `--config=<值>` · `-c<值>` · `-c=<值>`；`--` 之后是第一句，不看。
fn overridden(args: &[String]) -> bool {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = match a.as_str() {
            "--" => return false,
            "-c" | "--config" => it.next().map(String::as_str),
            s => s.strip_prefix("--config=").or_else(|| {
                s.strip_prefix("-c")
                    .map(|r| r.strip_prefix('=').unwrap_or(r))
                    .filter(|r| !r.is_empty())
            }),
        };
        if v.is_some_and(|v| {
            v.trim_start()
                .strip_prefix(HOOKS_KEY)
                .is_some_and(|r| r.trim_start().starts_with('='))
        }) {
            return true;
        }
    }
    false
}

/// 经钩子答不了的那几种（注册表 `AskFace.cannot`）：Codex 只有批准那一种（`PermissionRequest`）有钩子回包能答；
/// 提问 · 批计划（Codex 问用户的那个工具）没有 ⇒ 照常在终端里问、记需手动。
fn cannot(a: &AskIn) -> bool {
    a.kind != crate::agents::AskKind::Approve
}

#[cfg(test)]
#[path = "../../../../tests/backend/agents/codex/asks_tests.rs"]
mod tests;
