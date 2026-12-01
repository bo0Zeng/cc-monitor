//! 一条会话能用的命令与 Skill：内置（适配层声明）在前，本项目 · 号的配置目录在后；每格的字由后端写好。

use super::*;

fn put(root: &std::path::Path, rel: &str, body: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

/// ★ 内置那几条在前（`/clear` 先确认、`/model` 要参数），再本项目、用户级；范围写好字；Skill 带后端写好的那一句。
#[test]
fn the_list_puts_builtins_first_and_writes_every_word() {
    let d = std::env::temp_dir().join(format!("ccm-session-cmds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (proj, cfg) = (d.join("proj"), d.join("acct"));
    put(
        &proj,
        ".claude/commands/ship.md",
        "---\ndescription: 发版前核一遍\n---\n",
    );
    put(&cfg, "commands/ask.md", "回答：$ARGUMENTS\n");
    put(
        &cfg,
        "skills/plot/SKILL.md",
        "---\ndescription: 画图\n---\n",
    );
    let face = crate::agents::asset_face("claude").expect("Claude 的资产面");
    let got = commands_of("claude", &face, Some(&proj), &cfg);
    let t = |k: &str| copy_core::copy_text(k, &[]);
    let rows: Vec<(&str, CommandScope, &str, bool, bool)> = got
        .commands
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                c.scope,
                c.scope_text.as_str(),
                c.needs_args_text.is_some(),
                c.confirm,
            )
        })
        .collect();
    let (b, p, u) = (
        t("beSessionCommands.scope.builtin"),
        t("beSessionCommands.scope.project"),
        t("beSessionCommands.scope.user"),
    );
    assert_eq!(
        rows,
        vec![
            ("clear", CommandScope::Builtin, b.as_str(), false, true),
            ("compact", CommandScope::Builtin, b.as_str(), false, false),
            ("init", CommandScope::Builtin, b.as_str(), false, false),
            ("model", CommandScope::Builtin, b.as_str(), true, false),
            ("ship", CommandScope::Project, p.as_str(), false, false),
            ("ask", CommandScope::User, u.as_str(), true, false),
        ]
    );
    assert_eq!(
        got.commands[0].text.as_deref(),
        Some(t("beSessionCommands.builtin.clear").as_str())
    );
    assert_eq!(got.commands[4].text.as_deref(), Some("发版前核一遍"));
    assert_eq!(got.skills.len(), 1);
    assert_eq!(got.skills[0].name, "plot");
    assert_eq!(
        got.skills[0].say,
        copy_core::copy_text("beSessionCommands.skill.say", &[("name", "plot")])
    );
    // 线上那一形。
    let v = serde_json::to_value(&got.commands[0]).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec![
            "confirm",
            "confirmText",
            "name",
            "needsArgsText",
            "scope",
            "scopeText",
            "text"
        ]
    );
    assert_eq!(v["scope"], "builtin");
    let _ = std::fs::remove_dir_all(&d);
}

/// 这条会话那一家（替身）与另一家替身：号各带各的家（成品那一格 `scanned.agent`）。
const HOME: &str = "alpha";
const OTHER: &str = "beta";

/// 一份号表：`work`（这一家，有目录）· `lab`（这一家，没有目录）· `theirs`（另一家，有目录）；默认号照 `default`。
fn family_lib(default: Option<&str>) -> cmd_wire::accounts::AccountsList {
    use backend_accounts::manage::library::test_support::{list, row_with};
    let of = |k: &str| Some(cmd_wire::AgentKind::new(k));
    let mut l = list(vec![
        row_with("work", |a| {
            a.agent = of(HOME);
            a.config_dir = Some("/h/work".into());
        }),
        row_with("lab", |a| {
            a.agent = of(HOME);
            a.config_dir = None;
        }),
        row_with("theirs", |a| {
            a.agent = of(OTHER);
            a.config_dir = Some("/h/theirs".into());
        }),
    ]);
    l.meta.effective_default = default.map(str::to_string);
    l
}

/// ★ 号照起会话「跟随」那一判（`launch_account::pick`）：上次用的号 → 这台默认号 → 账号 0（那一家自己的家）；
/// 上次的号选不了 ⇒ 照没有上次的号再判一次（只为扫哪份配置，不是起会话）。
#[test]
fn the_account_follows_last_then_default_then_account_zero() {
    let zero = std::path::Path::new("/h/zero");
    let here = cmd_wire::AgentKind::new(HOME);
    let pick =
        |last: Option<&str>, default| config_root_of(last, &family_lib(default), Some(zero), &here);
    assert_eq!(pick(Some("work"), None), Some("/h/work".into()));
    assert_eq!(pick(Some("gone"), Some("work")), Some("/h/work".into()));
    assert_eq!(pick(Some("lab"), None), Some(zero.to_path_buf()));
    assert_eq!(pick(None, None), Some(zero.to_path_buf()));
    assert_eq!(pick(None, Some("work")), Some("/h/work".into()));
    assert_eq!(config_root_of(None, &family_lib(None), None, &here), None);
}

/// ★ 看家：默认号 · 上次的号是另一家的 ⇒ 不扫那个号的目录，落回这一家自己的账号 0。
#[test]
fn another_agents_account_is_never_the_one_scanned() {
    let zero = std::path::Path::new("/h/zero");
    let here = cmd_wire::AgentKind::new(HOME);
    let lib = family_lib(Some("theirs"));
    assert_eq!(
        config_root_of(None, &lib, Some(zero), &here),
        Some(zero.to_path_buf())
    );
    assert_eq!(
        config_root_of(Some("theirs"), &lib, Some(zero), &here),
        Some(zero.to_path_buf())
    );
    // 另一家自己看，照旧是它的号。
    assert_eq!(
        config_root_of(None, &lib, Some(zero), &cmd_wire::AgentKind::new(OTHER)),
        Some("/h/theirs".into())
    );
}

/// ★ 每条命令「带参数 · 先确认」的字由后端写：为真才有那一句，为假 ⇒ `null`（界面照抄，不按真假自己写字）。
#[test]
fn each_command_carries_the_words_for_its_marks() {
    let face = crate::agents::asset_face("claude").expect("Claude 的资产面");
    let got = commands_of("claude", &face, None, std::path::Path::new(""));
    let t = |k: &str| copy_core::copy_text(k, &[]);
    for c in &got.commands {
        if let Some(text) = &c.needs_args_text {
            assert_eq!(*text, t("beSessionCommands.mark.needsArgs"), "{}", c.name);
        }
        assert_eq!(
            c.confirm_text.clone(),
            c.confirm.then(|| t("beSessionCommands.mark.confirm")),
            "{}",
            c.name
        );
    }
    assert!(
        got.commands.iter().any(|c| c.needs_args_text.is_some())
            && got.commands.iter().any(|c| c.confirm)
    );
}

/// ★ ［+］面板分隔线下那两个一次性动作：送进会话的那一句与先不先确认由后端给（压缩不确认 · 清空先确认）；
/// 那一句取注册表那一家声明的（压缩 ＝ `compact_request`），界面不按命令名认。这一家没有 ⇒ `null`（那一行不画）。
#[test]
fn compact_and_clear_come_with_the_line_to_say() {
    let (compact, clear) = one_shots("claude");
    let compact = compact.expect("Claude 能压缩");
    assert_eq!(
        Some(compact.say.as_str()),
        crate::agents::compact_request_of("claude")
    );
    assert!(!compact.confirm);
    let clear = clear.expect("Claude 能清空");
    assert_eq!(
        Some(clear.say.as_str()),
        crate::agents::clear_request_of("claude")
    );
    assert!(clear.confirm);
    assert!(compact.say != clear.say);
    let (c, k) = one_shots("codex");
    assert_eq!(c.map(|c| c.say).as_deref(), Some("/compact"));
    assert_eq!(k.map(|k| k.say).as_deref(), Some("/clear"));
    let v = serde_json::to_value(&clear).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["confirm", "say"]);
}

/// ★ Codex 的内置那几条（照 Codex 自己 `/` 列表里有的、送字进去就能用的那几条）：`/clear` 先确认、`/model` 要参数，字照文案表。
#[test]
fn codex_lists_its_own_builtins() {
    let face = crate::agents::asset_face("codex").expect("Codex 的资产面");
    let d = std::env::temp_dir().join(format!("ccm-session-cmds-codex-{}", std::process::id()));
    let got = commands_of("codex", &face, None, &d);
    let t = |k: &str| copy_core::copy_text(k, &[]);
    let rows: Vec<(&str, Option<String>, bool, bool)> = got
        .commands
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                c.text.clone(),
                c.needs_args_text.is_some(),
                c.confirm,
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "clear",
                Some(t("beSessionCommands.builtin.clear")),
                false,
                true
            ),
            ("compact", Some(t("mobPlus.row.compact")), false, false),
            (
                "init",
                Some(t("beSessionCommands.builtin.init")),
                false,
                false
            ),
            (
                "model",
                Some(t("beSessionCommands.builtin.model")),
                true,
                false
            ),
        ]
    );
    assert!(got
        .commands
        .iter()
        .all(|c| c.scope == CommandScope::Builtin));
}

/// ★ 清空 · 压缩那两行只照注册表那一格派生（`one_shots`）：名字是那一句去掉 `/`、先不先确认就是那一格的；
/// 注册表里没有的家 ⇒ 内置里没有这两行，只剩那一家申报的那几条。
#[test]
fn clear_and_compact_rows_come_from_the_registry_cells() {
    let d = std::env::temp_dir().join(format!("ccm-session-cmds-derive-{}", std::process::id()));
    for kind in ["claude", "codex"] {
        let face = crate::agents::asset_face(kind).expect("那一家的资产面");
        let got = commands_of(kind, &face, None, &d);
        let (compact, clear) = one_shots(kind);
        for act in [clear, compact].into_iter().flatten() {
            let name = act.say.strip_prefix('/').expect("斜杠形");
            let row = got
                .commands
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("{kind} 少了 {name}"));
            assert_eq!(row.confirm, act.confirm, "{kind} {name}");
            assert_eq!(row.scope, CommandScope::Builtin);
        }
    }
    let face = crate::agents::asset_face("codex").expect("Codex 的资产面");
    let got = commands_of("夹具·认不出", &face, None, &d);
    let names: Vec<&str> = got.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["init", "model"], "注册表里没有的家不出清空 · 压缩");
}

/// ★ 回包的 `skillsSlash` 照那一家的资产面填：Claude 的 Skill 打 `/名字` 叫得到 ⇒ 真；Codex 用 `$名字` 叫 ⇒ 假。
#[test]
fn skills_slash_follows_the_family() {
    let d = std::env::temp_dir().join(format!("ccm-session-cmds-slash-{}", std::process::id()));
    let of = |kind: &str| {
        let face = crate::agents::asset_face(kind).expect("那一家的资产面");
        commands_of(kind, &face, None, &d).skills_slash
    };
    assert!(of("claude"), "Claude 的 Skill 能用 /名字 叫");
    assert!(!of("codex"), "Codex 的 Skill 用 $名字 叫");
}

/// ★ 回包的 `shellPrefix` 照会话那一家填（注册表那一格）；认不出的家没有前缀 ⇒ 回包里没有这一格。
#[test]
fn the_shell_prefix_follows_the_family() {
    assert_eq!(shell_prefix("claude").as_deref(), Some("!"));
    assert_eq!(shell_prefix("codex").as_deref(), Some("!"));
    assert_eq!(shell_prefix("夹具·认不出"), None);
    let d = std::env::temp_dir().join(format!("ccm-session-cmds-shell-{}", std::process::id()));
    let face = crate::agents::asset_face("codex").expect("Codex 的资产面");
    let mut got = commands_of("codex", &face, None, &d);
    got.shell_prefix = None;
    let bytes = serde_json::to_string(&got).unwrap();
    assert!(!bytes.contains("shellPrefix"), "没有前缀 ⇒ 不出这一格");
}

/// ★ 回包逐字节（线上形挪进 `cmd-wire` 前后同一份字节）：顶层键序 · 每条命令的键序 · 为假的标字照出 `null`；
/// 照 `cmd-wire` 那一份类型解得开、按类型写回逐字节同（手机生成的类照同一份类型）。
#[test]
fn the_reply_bytes_are_pinned_and_the_phone_reads_them_back() {
    let face = crate::agents::asset_face("claude").expect("Claude 的资产面");
    let mut got = commands_of("claude", &face, None, std::path::Path::new(""));
    got.commands.truncate(1);
    (got.compact, got.clear) = one_shots("claude");
    got.shell_prefix = shell_prefix("claude");
    let t = |k: &str| copy_core::copy_text(k, &[]);
    let want = format!(
        r#"{{"commands":[{{"name":"clear","text":"{text}","scope":"builtin","scopeText":"{scope}","confirm":true,"needsArgsText":null,"confirmText":"{confirm}"}}],"skills":[],"skillsSlash":true,"problems":[],"compact":{{"say":"/compact","confirm":false}},"clear":{{"say":"/clear","confirm":true}},"shellPrefix":"!"}}"#,
        text = t("beSessionCommands.builtin.clear"),
        scope = t("beSessionCommands.scope.builtin"),
        confirm = t("beSessionCommands.mark.confirm"),
    );
    let bytes = serde_json::to_string(&got).unwrap();
    assert_eq!(bytes, want);
    let back =
        cmd_wire::call::typed_text("session-commands", serde_json::from_str(&bytes).unwrap())
            .expect("表里有 session-commands")
            .expect("解得开");
    assert_eq!(back, want);
}

/// ★ 扫哪一家的命令照按 sid 找到它的那一家认：会话落在 `other` 的记录根下、照路径认不出 ⇒ 仍是 `other` 那一家与它的资产面，
/// 不退到空串（空串 ⇒ 没有资产面，内置 · 项目 · 号的命令一条都不列）。
#[test]
fn the_commands_follow_the_family_the_session_was_found_in() {
    let (reg, at) = crate::agents::fake::found_in_the_other("commands", |f| f);
    let (kind, face) = asset_face_of(&reg, &at);
    assert_eq!(kind, "other", "照找到它的那一家认");
    assert!(face.is_some(), "那一家的资产面");
}
