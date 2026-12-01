//! 输入框打 `/` 那张补全列表（`compose-hint`）：什么样的字出列表 · 哪几条什么顺序 · 填什么 · Enter 做什么 · 命令表按台 · 会话缓存。
//! 命令表照 `session-commands` 回包的形状手写（内置 → 本项目 → 用户级），期望手写。

use super::*;
use cmd_wire::sessions::session::CommandScope;
use std::sync::atomic::{AtomicUsize, Ordering};

fn cmd(
    name: &str,
    text: Option<&str>,
    scope: CommandScope,
    args: bool,
    confirm: bool,
) -> SessionCommand {
    SessionCommand {
        name: name.to_string(),
        text: text.map(str::to_string),
        scope,
        scope_text: format!("范围·{name}"),
        confirm,
        needs_args_text: args.then(|| "带参数·夹具".to_string()),
        confirm_text: confirm.then(|| "先确认·夹具".to_string()),
    }
}

fn table() -> Vec<SessionCommand> {
    vec![
        cmd(
            "clear",
            Some("简介·clear"),
            CommandScope::Builtin,
            false,
            true,
        ),
        cmd(
            "compact",
            Some("简介·compact"),
            CommandScope::Builtin,
            false,
            false,
        ),
        cmd(
            "init",
            Some("简介·init"),
            CommandScope::Builtin,
            false,
            false,
        ),
        cmd(
            "model",
            Some("简介·model"),
            CommandScope::Builtin,
            true,
            false,
        ),
        cmd(
            "ship",
            Some("简介·ship 含 init"),
            CommandScope::Project,
            false,
            false,
        ),
        cmd("Deploy-Init", None, CommandScope::User, true, false),
    ]
}

fn commands() -> SessionCommands {
    SessionCommands {
        commands: table(),
        skills: Vec::new(),
        skills_slash: false,
        problems: Vec::new(),
        compact: None,
        clear: None,
        shell_prefix: None,
    }
}

fn skill(name: &str, text: Option<&str>) -> SessionSkill {
    SessionSkill {
        name: name.to_string(),
        text: text.map(str::to_string),
        say: format!("说·{name}"),
    }
}

/// 同一份命令表带三个 Skill；`slash` ＝ 那一家声明能不能用 `/名字` 叫。
fn with_skills(slash: bool) -> SessionCommands {
    SessionCommands {
        skills: vec![
            skill("review-init", Some("简介·review")),
            skill("ship-it", Some("简介·含 init")),
            skill("initial", None),
        ],
        skills_slash: slash,
        ..commands()
    }
}

/// ★ 那一家能用 `/名字` 叫 Skill ⇒ Skill 排在命令后面，排序同命令（开头的在前、含的照原序）；填 `/name `、Enter 填了就发、行尾标 Skill。
#[test]
fn skills_follow_commands_when_the_agent_calls_them_by_slash() {
    let hint = hint_of(Ok(Arc::new(with_skills(true))), "init");
    let names: Vec<&str> = hint.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "init",
            "ship",
            "Deploy-Init",
            "initial",
            "review-init",
            "ship-it"
        ],
        "命令在前；Skill 里开头的在前、含的照原序"
    );
    let initial = &hint.rows[3];
    assert_eq!(initial.fill, "/initial ");
    assert_eq!(initial.enter, ComposeEnter::Send);
    assert_eq!(initial.hit, Some([0, 4]));
    assert_eq!(
        initial.marks,
        vec![copy_core::copy_text("mobPlus.row.skills", &[])]
    );
    assert_eq!(hint.rows[4].hit, Some([7, 11]));
    assert_eq!(hint.rows[5].hit, None, "只在简介里含 ⇒ 不标名字");
    assert_eq!(hint.rows[5].text.as_deref(), Some("简介·含 init"));
}

/// ★ 那一家不能用 `/名字` 叫 ⇒ 同一份表里的 Skill 不进列表。
#[test]
fn skills_stay_out_when_the_agent_cannot_call_them_by_slash() {
    let hint = hint_of(Ok(Arc::new(with_skills(false))), "init");
    assert_eq!(
        hint.rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["init", "ship", "Deploy-Init"]
    );
}

/// ★ 只有 Skill 打中 ⇒ 列表有行，不写「无匹配」。
#[test]
fn a_skill_alone_is_a_match() {
    let hint = hint_of(Ok(Arc::new(with_skills(true))), "review");
    assert_eq!(
        hint.rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["review-init"]
    );
    assert_eq!(hint.said, None);
}

/// ★ 第一个字是 `/`、光标落在第一个词里 ⇒ 那个词；打了空格之后 · 不以 `/` 开头 · 光标在 `/` 前 ⇒ 不出。
#[test]
fn only_a_leading_slash_word_under_the_cursor_opens_the_list() {
    assert_eq!(word_of("/", 1).as_deref(), Some(""));
    assert_eq!(word_of("/cl", 3).as_deref(), Some("cl"));
    assert_eq!(word_of("/cl", 2).as_deref(), Some("cl"), "光标在词中间也算");
    assert_eq!(word_of("/model opus", 11), None, "打过空格、光标在参数里");
    assert_eq!(
        word_of("/model opus", 6).as_deref(),
        Some("model"),
        "光标回到第一个词末尾"
    );
    assert_eq!(word_of("说 /cl", 5), None);
    assert_eq!(word_of("/cl", 0), None, "光标在 `/` 前");
    assert_eq!(
        word_of("/夹具词", 4).as_deref(),
        Some("夹具词"),
        "按 UTF-16 数光标"
    );
    assert_eq!(word_of("", 0), None);
}

/// ★ 排序：名字以它开头的在前，名字或简介里含它的在后，各自照原来的顺序；不分大小写；打中的那一段标在名字上。
#[test]
fn starts_come_first_then_contains_each_in_source_order() {
    let t = table();
    let names = |w: &str| -> Vec<(String, Option<[u32; 2]>)> {
        complete(&t, |c| (c.name.clone(), c.text.clone()), w)
            .into_iter()
            .map(|(i, hit)| (t[i].name.clone(), hit))
            .collect()
    };
    assert_eq!(
        names("in"),
        vec![
            ("init".to_string(), Some([0, 2])),
            ("ship".to_string(), None),
            ("Deploy-Init".to_string(), Some([7, 9])),
        ],
        "开头的在前；含的照原序（ship 只在简介里含 ⇒ 不标名字）"
    );
    assert_eq!(
        names("C").into_iter().map(|(n, _)| n).collect::<Vec<_>>(),
        vec!["clear", "compact"],
        "不分大小写，只有开头的"
    );
    assert_eq!(names("").len(), t.len(), "只打了 `/` ⇒ 整份照原序");
    assert!(names("zz").is_empty());
}

/// ★ 每一行：填 `/name `；先确认的 ⇒ Enter 先确认；要参数的 ⇒ Enter 只填；别的 ⇒ Enter 填了就发；行尾那几格照原样带。
#[test]
fn each_row_says_what_enter_does() {
    let t = table();
    let clear = row_of(&t[0], Some([0, 1]));
    assert_eq!(clear.fill, "/clear ");
    assert_eq!(clear.enter, ComposeEnter::Confirm);
    assert_eq!(clear.marks, vec!["先确认·夹具".to_string()]);
    assert_eq!(clear.hit, Some([0, 1]));
    let model = row_of(&t[3], None);
    assert_eq!(model.enter, ComposeEnter::Fill);
    assert_eq!(model.marks, vec!["带参数·夹具".to_string()]);
    let init = row_of(&t[2], None);
    assert_eq!(init.enter, ComposeEnter::Send);
    assert!(init.marks.is_empty());
    assert_eq!(init.text.as_deref(), Some("简介·init"));
}

/// ★ 成品：有行 ⇒ 没有那一句；没有匹配 ⇒「没有匹配的命令」；命令表拉不成 ⇒ 那台那一句。三种都开着列表。
#[test]
fn the_reply_says_why_the_list_is_empty() {
    let ok = hint_of(Ok(Arc::new(commands())), "mo");
    assert!(ok.open);
    assert_eq!(
        ok.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        vec!["model"]
    );
    assert_eq!(ok.said, None);
    let none = hint_of(Ok(Arc::new(commands())), "zz");
    assert!(none.open && none.rows.is_empty());
    assert_eq!(
        none.said,
        Some(copy_core::copy_text("beCompose.complete.empty", &[]))
    );
    let down = hint_of(Err("那台·夹具·读不到".to_string()), "c");
    assert!(down.open && down.rows.is_empty());
    assert_eq!(down.said.as_deref(), Some("那台·夹具·读不到"));
}

/// ★ 命令表按（台, 会话）只拉一次：同一会话再问不拉；`fresh` ⇒ 重拉；拉不成不记、下回照拉；别的会话各拉各的。
#[tokio::test]
async fn the_table_is_fetched_once_per_session_until_fresh() {
    let pulls = AtomicUsize::new(0);
    let fetch = || async {
        pulls.fetch_add(1, Ordering::SeqCst);
        Ok(commands())
    };
    let sid = |s: &str| -> cmd_wire::Sid { s.parse().expect("夹具 sid") };
    let a: Key = (
        cmd_wire::Machine::named("夹具台"),
        sid("11111111-1111-4111-8111-111111111111"),
    );
    let b: Key = (
        cmd_wire::Machine::local(),
        sid("11111111-1111-4111-8111-111111111111"),
    );
    assert!(commands_for(a.clone(), false, fetch).await.is_ok());
    assert!(commands_for(a.clone(), false, fetch).await.is_ok());
    assert_eq!(pulls.load(Ordering::SeqCst), 1, "第二问用手上那一份");
    commands_for(a.clone(), true, fetch).await.unwrap();
    assert_eq!(pulls.load(Ordering::SeqCst), 2, "列表刚打开 ⇒ 重拉");
    commands_for(b.clone(), false, fetch).await.unwrap();
    assert_eq!(pulls.load(Ordering::SeqCst), 3, "别台同一个 sid 各拉各的");

    let c: Key = (
        cmd_wire::Machine::named("夹具台"),
        sid("22222222-2222-4222-8222-222222222222"),
    );
    let failed = || async { Err::<SessionCommands, _>("读不到·夹具".to_string()) };
    assert_eq!(
        commands_for(c.clone(), false, failed).await.unwrap_err(),
        "读不到·夹具"
    );
    commands_for(c, false, fetch).await.unwrap();
    assert_eq!(pulls.load(Ordering::SeqCst), 4, "拉不成的不记，下回照拉");
}

/// 命令表带那一家的 shell 前缀（`prefix` ＝ `None` ⇒ 那一家没有）。
fn with_shell(prefix: Option<&str>) -> Fetched {
    Ok(Arc::new(SessionCommands {
        shell_prefix: prefix.map(str::to_string),
        ..commands()
    }))
}

/// 夹具台（不是本机）：占位里是它的叫法。
fn far() -> cmd_wire::Machine {
    cmd_wire::Machine::named("夹具台")
}

/// ★ 字以那一家的前缀开头 ⇒ shell 模式：列表收（没有行、没有那一句），带前缀 · 标的字 · 占位（会话那台的叫法）；
/// `!/usr/bin/x` 同样是 shell、不当补全；`/in` 不在 shell 模式、列表开；那一家没有前缀 ⇒ `!ls` 是普通字。
#[test]
fn a_leading_prefix_is_shell_mode_and_the_list_stays_shut() {
    let ls = answer_of(
        with_shell(Some("!")),
        "!ls",
        word_of("!ls", 3).as_deref(),
        &far(),
    );
    assert!(!ls.open && ls.rows.is_empty() && ls.said.is_none());
    let shell = ls.shell.expect("以 `!` 开头 ⇒ shell 模式");
    assert_eq!(shell.prefix, "!");
    assert_eq!(
        shell.mark,
        copy_core::copy_text("beCompose.shell.mark", &[])
    );
    assert_eq!(
        shell.hint,
        copy_core::copy_text("beCompose.shell.hint", &[("machine", "夹具台")])
    );
    let usr = answer_of(with_shell(Some("!")), "!/usr/bin/x", None, &far());
    assert!(
        usr.shell.is_some() && !usr.open,
        "`!/usr/...` 是 shell、列表收"
    );
    let slash = answer_of(
        with_shell(Some("!")),
        "/in",
        word_of("/in", 3).as_deref(),
        &far(),
    );
    assert!(slash.shell.is_none() && slash.open, "`/in` 走补全");
    assert_eq!(
        slash
            .rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["init", "ship", "Deploy-Init"]
    );
    let none = answer_of(with_shell(None), "!ls", None, &far());
    assert!(
        none.shell.is_none() && !none.open,
        "那一家没有前缀 ⇒ 普通字"
    );
    assert_eq!(
        mode_of(&with_shell(Some("!")).unwrap(), "ls !x"),
        None,
        "前缀在中间不算"
    );
}

/// ★ 不在 shell 模式的回包里没有 `shell` 这一格；在的 ⇒ `shell` 排在末尾。
#[test]
fn the_shell_field_is_left_out_unless_in_shell_mode_and_comes_last() {
    let plain = serde_json::to_string(&closed()).unwrap();
    assert_eq!(plain, r#"{"open":false,"rows":[],"said":null}"#);
    let ls = answer_of(with_shell(Some("!")), "!ls", None, &far());
    let bytes = serde_json::to_string(&ls).unwrap();
    let want = format!(
        r#"{{"open":false,"rows":[],"said":null,"shell":{{"prefix":"!","mark":"{mark}","hint":"{hint}"}}}}"#,
        mark = copy_core::copy_text("beCompose.shell.mark", &[]),
        hint = copy_core::copy_text("beCompose.shell.hint", &[("machine", "夹具台")]),
    );
    assert_eq!(bytes, want);
}

/// ★ 要不要拉命令表：在补全的样子里 · 以这台认得的某个前缀开头 ⇒ 拉；`hello` 这样的普通字 ⇒ 当场收、不拉。
#[test]
fn only_slash_words_and_known_prefixes_pull_the_table() {
    let known = ["!"];
    assert!(!wants_table("hello", false, &known), "普通字不拉");
    assert!(wants_table("!x", false, &known), "以前缀开头 ⇒ 拉了再判");
    assert!(wants_table("/c", true, &known), "补全的样子 ⇒ 拉");
    assert!(!wants_table("!x", false, &[]), "这台没有一家有前缀 ⇒ 不拉");
}

/// ★ 那一家不能用 `/名字` 叫、又只有 Skill 打中 ⇒ 一行都没有，照「没有匹配」写那一句。
#[test]
fn a_skill_alone_is_no_match_when_the_agent_cannot_call_it_by_slash() {
    let hint = hint_of(Ok(Arc::new(with_skills(false))), "review");
    assert!(hint.open && hint.rows.is_empty());
    assert_eq!(
        hint.said,
        Some(copy_core::copy_text("beCompose.complete.empty", &[]))
    );
}

/// ★ 问那台的命令表断在半路（码 `unsure`）：只读那一问没读回来就是没够着 ⇒ 说「链路中途中断」那一句，不说结果未知；
/// 别的码照那台那一句。
#[test]
fn a_read_cut_midway_says_unreached_not_unsure() {
    use crate::common::said::Said;
    assert_eq!(
        fetch_said(Said::new(
            crate::dial::remote_ask::UNSURE,
            "与 m 的链路中途中断 · 结果未知"
        )),
        copy_text("beRemoteAsk.run.hopDropped", &[])
    );
    assert_eq!(
        fetch_said(Said::new("no_session", "那台那一句")),
        "那台那一句"
    );
}
