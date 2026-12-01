//! 帧面 `compose-hint`（typed）：输入框打 `/` 那张补全列表此刻什么样、在不在 shell 模式里。判法只住这里（这段字是不是在补全的样子里 · 哪几条 · 什么顺序 ·
//! 选中填什么 · Enter 做什么 · 以那一家的 shell 前缀开头没有），电脑端每打一个字问本机后端，手机同问这一条，两端只画、只转发按键。
//! 那条会话的命令表（`session-commands`，会话所在那台写好的条目与字）按（台, 会话）缓存在本机后端：`fresh`（列表刚打开）才重拉，
//! 本机就地答、别台经常驻流问那一台。

use crate::faces::sessions::session_commands_face::{SessionCommandsErr, SessionCommandsReq};
use crate::wire::typed::{self, Command};
use copy_core::copy_text;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// `compose-hint` 的入参与回包：线上形住 `cmd-wire::session`。
pub use cmd_wire::sessions::session::{ComposeEnter, ComposeHint, ComposeHintReq, ComposeRow};
use cmd_wire::sessions::session::{SessionCommand, SessionCommands, SessionSkill, ShellMode};

/// 拉那条会话的命令表：成了 ⇒ 那一份；没成 ⇒ 那台写好的那一句。
pub(crate) type Fetched = Result<Arc<SessionCommands>, String>;

/// 哪台的哪条会话。
pub(crate) type Key = (cmd_wire::Machine, cmd_wire::Sid);

/// 各（台, 会话）手上那一份命令表（拉不成的不记，下回再拉）。
static BOOK: Mutex<Option<HashMap<Key, Arc<SessionCommands>>>> = Mutex::new(None);

/// `compose-hint`：异步档（本机那一份进阻塞池现扫，别台在异步那一侧等）。
pub struct ComposeHintCmd;

impl Command for ComposeHintCmd {
    typed::by_call!(ComposeHintReq);
    // 拉不成也答（列表里写那一句），码表借 `session-commands` 那一张。
    type Err = SessionCommandsErr;
}

impl crate::wire::typed::Handle for ComposeHintCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    fn run(
        req: ComposeHintReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ComposeHint, SessionCommandsErr>> + Send + 'static
    {
        let until = cx.until;
        async move {
            let word = word_of(&req.text, req.cursor);
            if !wants_table(&req.text, word.is_some(), &crate::agents::shell_prefixes()) {
                return Ok(closed());
            }
            let key = (req.machine.clone(), req.sid.clone());
            let machine = req.machine.clone();
            let ask = SessionCommandsReq {
                sid: req.sid.clone(),
            };
            let got = commands_for(key, req.fresh, || async move {
                match machine.host_name() {
                    None => tokio::task::spawn_blocking(move || {
                        crate::faces::sessions::session_commands_face::answer(&ask)
                    })
                    .await
                    .map_err(|_| copy_text("reason.code.bug", &[]))
                    .and_then(|r| r.map_err(|f| f.said)),
                    Some(host) => crate::control::feeds::call::<
                        crate::faces::sessions::session_commands_face::SessionCommandsCmd,
                    >(host, &ask, until)
                    .await
                    .map_err(fetch_said),
                }
            })
            .await;
            Ok(answer_of(got, &req.text, word.as_deref(), &req.machine))
        }
    }
}

/// 问那台的命令表没问成 ⇒ 列表里那一句：读不写，断在半路（码 `unsure`）就是没够着 ⇒ 「链路中途中断」（同 hub 读那台），不说结果未知；
/// 别的码照那台那一句。
pub(crate) fn fetch_said(s: crate::common::said::Said) -> String {
    match s.code.as_deref() {
        Some(crate::dial::remote_ask::UNSURE) => copy_text("beRemoteAsk.run.hopDropped", &[]),
        _ => s.said,
    }
}

/// 要不要拉那条会话的命令表：在补全的样子里（`slash`），或字以这台认得的某一家 shell 前缀开头（[`crate::agents::shell_prefixes`]）；
/// 别的当场答收起、不拉。
pub(crate) fn wants_table(text: &str, slash: bool, prefixes: &[&str]) -> bool {
    slash
        || prefixes
            .iter()
            .any(|p| !p.is_empty() && text.starts_with(p))
}

/// 这段字在不在 shell 模式里：以那条会话那一家的前缀开头 ⇒ 那个前缀；那一家没有前缀 · 不以它开头 ⇒ `None`。
pub(crate) fn mode_of<'a>(cmds: &'a SessionCommands, text: &str) -> Option<&'a str> {
    cmds.shell_prefix
        .as_deref()
        .filter(|p| !p.is_empty() && text.starts_with(p))
}

/// 这一问的成品：shell 模式 ⇒ 列表收、带 `shell`（前缀 · 标 · 占位，占位里是会话所在那台的叫法）；
/// 否则在补全的样子里（`word`）⇒ 补全那一份（[`hint_of`]）；都不是 ⇒ 收起。
pub(crate) fn answer_of(
    got: Fetched,
    text: &str,
    word: Option<&str>,
    machine: &cmd_wire::Machine,
) -> ComposeHint {
    if let Some(prefix) = got.as_ref().ok().and_then(|c| mode_of(c, text)) {
        return ComposeHint {
            shell: Some(ShellMode {
                prefix: prefix.to_string(),
                mark: copy_text("beCompose.shell.mark", &[]),
                hint: copy_text(
                    "beCompose.shell.hint",
                    &[("machine", &copy_core::machine_word(machine))],
                ),
            }),
            ..closed()
        };
    }
    match word {
        Some(w) => hint_of(got, w),
        None => closed(),
    }
}

/// 那条会话的命令表：手上有、又不是 `fresh` ⇒ 用手上那一份；否则 `fetch` 拉一次（成了记下，拉不成不记）。
pub(crate) async fn commands_for<F, Fut>(key: Key, fresh: bool, fetch: F) -> Fetched
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<SessionCommands, String>>,
{
    if !fresh {
        if let Some(c) = kept(&key) {
            return Ok(c);
        }
    }
    let c = Arc::new(fetch().await?);
    keep(key, c.clone());
    Ok(c)
}

fn kept(key: &Key) -> Option<Arc<SessionCommands>> {
    BOOK.lock().ok()?.as_ref().and_then(|m| m.get(key).cloned())
}

fn keep(key: Key, c: Arc<SessionCommands>) {
    if let Ok(mut b) = BOOK.lock() {
        b.get_or_insert_with(HashMap::new).insert(key, c);
    }
}

/// 不在补全的样子里：列表收起。
fn closed() -> ComposeHint {
    ComposeHint {
        open: false,
        rows: Vec::new(),
        said: None,
        shell: None,
    }
}

/// 一段字此刻在不在补全的样子里：第一个字是 `/`、光标（UTF-16 单元）落在第一个词里（还没打空格）⇒ 那个词（`/` 之后、空白之前）；否则 `None`。
pub(crate) fn word_of(text: &str, cursor: u32) -> Option<String> {
    let rest = text.strip_prefix('/')?;
    let word: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    let end = 1 + word.encode_utf16().count();
    let cursor = cursor as usize;
    (cursor >= 1 && cursor <= end).then_some(word)
}

/// 照那一份命令表与打的词出这一次的成品；表拉不成 ⇒ 列表里只写那一句。
pub(crate) fn hint_of(got: Fetched, word: &str) -> ComposeHint {
    let cmds = match got {
        Ok(c) => c,
        Err(said) => {
            return ComposeHint {
                open: true,
                rows: Vec::new(),
                said: Some(said),
                shell: None,
            }
        }
    };
    let names = |c: &SessionCommand| (c.name.clone(), c.text.clone());
    let mut rows: Vec<ComposeRow> = complete(&cmds.commands, names, word)
        .into_iter()
        .map(|(i, hit)| row_of(&cmds.commands[i], hit))
        .collect();
    // Skill 排在命令后面：那一家能用 `/名字` 叫才列（会话所在那台照那一家的适配层写 `skills_slash`）。
    if cmds.skills_slash {
        let skills = |s: &SessionSkill| (s.name.clone(), s.text.clone());
        rows.extend(
            complete(&cmds.skills, skills, word)
                .into_iter()
                .map(|(i, hit)| skill_row(&cmds.skills[i], hit)),
        );
    }
    let said = rows
        .is_empty()
        .then(|| copy_text("beCompose.complete.empty", &[]));
    ComposeHint {
        open: true,
        rows,
        said,
        shell: None,
    }
}

/// 哪几条、什么顺序：名字以那个词开头的在前，名字或简介里含它的在后，各自保持那台原来的顺序（内置 → 本项目 → 用户级）；不分大小写。
/// 每条带名字里打中的那一段（UTF-16 单元 `[起, 止)`；只在简介里打中 ⇒ `None`）。
/// 命令与 Skill 各排各的、同一条规则（`of` 取那一条的名字与简介）。
pub(crate) fn complete<T>(
    items: &[T],
    of: impl Fn(&T) -> (String, Option<String>),
    word: &str,
) -> Vec<(usize, Option<[u32; 2]>)> {
    let w = word.to_lowercase();
    let wide = w.encode_utf16().count() as u32;
    let mut head = Vec::new();
    let mut tail = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (name, text) = of(item);
        let name = name.to_lowercase();
        if name.starts_with(&w) {
            head.push((i, Some([0, wide])));
        } else if let Some(at) = name.find(&w) {
            let from = name[..at].encode_utf16().count() as u32;
            tail.push((i, Some([from, from + wide])));
        } else if text.is_some_and(|t| t.to_lowercase().contains(&w)) {
            tail.push((i, None));
        }
    }
    head.extend(tail);
    head
}

/// 一条命令 ⇒ 列表那一行：填 `/name `；Enter 先确认的先确认 · 要跟参数的只填 · 别的填了就发。
pub(crate) fn row_of(c: &SessionCommand, hit: Option<[u32; 2]>) -> ComposeRow {
    let enter = if c.confirm {
        ComposeEnter::Confirm
    } else if c.needs_args_text.is_some() {
        ComposeEnter::Fill
    } else {
        ComposeEnter::Send
    };
    ComposeRow {
        name: c.name.clone(),
        text: c.text.clone(),
        marks: [&c.needs_args_text, &c.confirm_text]
            .into_iter()
            .flatten()
            .cloned()
            .collect(),
        hit,
        fill: format!("/{} ", c.name),
        enter,
    }
}

/// 一个 Skill ⇒ 列表那一行：填 `/name `、Enter 填了就发、行尾标 Skill。
pub(crate) fn skill_row(s: &SessionSkill, hit: Option<[u32; 2]>) -> ComposeRow {
    ComposeRow {
        name: s.name.clone(),
        text: s.text.clone(),
        marks: vec![copy_text("mobPlus.row.skills", &[])],
        hit,
        fill: format!("/{} ", s.name),
        enter: ComposeEnter::Send,
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/sessions/compose_hint_face_tests.rs"]
mod tests;
