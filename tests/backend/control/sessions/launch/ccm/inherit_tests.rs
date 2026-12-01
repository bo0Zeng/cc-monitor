//! 继承表（[`super::INHERIT`]）与判它的那几个函数两向对拍：表里每一格点名的函数在源码里有、头注带着表的标记；
//! 源码里带那个标记的函数，每一个都在表里。表是「新会话从哪拿了什么」唯一的出处，判还是那几个函数判。

use super::*;

/// 标记：判继承表某一格的函数，头注里带这一句（表只认它，不认名字）。
const MARK: &str = "〔继承表〕";

/// `crate::a::b::c::f` / `crate::a::b::T::f` ⇒ （候选文件，函数名）。模块路径最后一段大写开头的是类型，去掉。
fn locate(judge: &str) -> (Vec<std::path::PathBuf>, String) {
    let parts: Vec<&str> = judge.split("::").collect();
    assert_eq!(
        parts.first(),
        Some(&"crate"),
        "判它的函数要写成 crate:: 开头的全路径：{judge}"
    );
    let name = parts.last().expect("有函数名").to_string();
    let mut module: Vec<&str> = parts[1..parts.len() - 1].to_vec();
    if module
        .last()
        .is_some_and(|m| m.starts_with(|c: char| c.is_ascii_uppercase()))
    {
        module.pop();
    }
    let rel = module.join("/");
    let root = guard_core::addr::backend_src_root();
    (
        vec![
            root.join(format!("{rel}.rs")),
            root.join(&rel).join("mod.rs"),
        ],
        name,
    )
}

/// 一份源文件里头注带 [`MARK`] 的函数名（标记之后、下一个 `fn` 之前只许是头注与属性）。
/// 按词认：头注行的第一个词以 `///` 打头；`fn` 是一个完整的词，函数名是它后面那个词的标识符那一截。
fn marked_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut armed = false;
    for src_line in text.lines() {
        let words: Vec<&str> = src_line.split_whitespace().collect();
        let first = words.first().copied().unwrap_or("");
        if first.get(..3) == Some("///") {
            if guard_core::contains_word(src_line, MARK) {
                armed = true;
            }
            continue;
        }
        if !armed || first.is_empty() || first.get(..2) == Some("#[") {
            continue;
        }
        armed = false;
        let Some(at) = words.iter().position(|w| *w == "fn") else {
            continue;
        };
        let name: String = words
            .get(at + 1)
            .copied()
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out
}

/// 每个生产源文件里带标记的函数：`crate::<模块路径>::<函数名>`（模块路径照文件位置写，不带类型）。
fn marked_everywhere() -> std::collections::BTreeSet<(String, String)> {
    let root = guard_core::addr::backend_src_root();
    let mut out = std::collections::BTreeSet::new();
    for (path, text) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        for name in marked_in(&text) {
            out.insert((rel.clone(), name));
        }
    }
    out
}

#[test]
fn every_inherit_row_names_a_judge_and_every_marked_judge_is_a_row() {
    assert!(!INHERIT.is_empty(), "继承表是空的 —— 下面两向都会空真");
    let mut from_table = std::collections::BTreeSet::new();
    for row in INHERIT {
        let (files, name) = locate(row.judge);
        let hit = files.iter().find(|f| f.is_file()).unwrap_or_else(|| {
            panic!(
                "{:?} 那一格点名的 {} 找不到文件（{:?}）",
                row.item, row.judge, files
            )
        });
        let text = std::fs::read_to_string(hit).expect("读得出");
        assert!(
            marked_in(&text).contains(&name),
            "{:?} 那一格点名的 {} 在 {} 里没有、或它的头注没带「{MARK}」",
            row.item,
            row.judge,
            hit.display()
        );
        let rel = hit
            .strip_prefix(guard_core::addr::backend_src_root())
            .expect("在源码树里")
            .to_string_lossy()
            .replace('\\', "/");
        from_table.insert((rel, name));
    }
    let marked = marked_everywhere();
    assert!(
        marked.len() >= INHERIT.len(),
        "扫描器只认出 {} 个带标记的函数，比表里的 {} 格还少 —— 扫描器坏了",
        marked.len(),
        INHERIT.len()
    );
    let stray: Vec<_> = marked.difference(&from_table).collect();
    assert!(
        stray.is_empty(),
        "这几个函数头注带着「{MARK}」、表里却没有它判的那一格：{stray:?}"
    );
}

#[test]
fn each_item_is_one_row_and_says_both_paths() {
    let mut seen = Vec::new();
    for row in INHERIT {
        assert!(!seen.contains(&row.item), "{:?} 在表里出现了两次", row.item);
        seen.push(row.item);
    }
    // 直路与 tmux 路这一格就是不一样：表里照实写，不假装一样。
    let rest = INHERIT
        .iter()
        .find(|r| r.item == Item::OtherEnv)
        .expect("其余环境变量那一格在");
    assert_eq!((rest.direct, rest.tmux), (Pass::Caller, Pass::Pane));
    // 密钥不靠继承走：我们的中转那一形每一发重新问，tmux 路不搬调用方整份环境。
    let relay = INHERIT
        .iter()
        .find(|r| r.item == Item::Relay)
        .expect("中转地址那一格在");
    assert_eq!(relay.direct, Pass::Fresh);
}

// ── `--ccm-print` 的「来自」一节 ─────────────────────────────────────────────

fn env() -> Env {
    Env {
        home: "/home/pi".into(),
        pwd: "/here".into(),
        accts_manifest: "/nonexistent/accounts.json".into(),
        account_env: "CLAUDE_CONFIG_DIR".into(),
        self_argv: vec!["/usr/local/bin/ccm".into()],
        ..Default::default()
    }
}

/// `layers` 是别名那几层（名字 ＋ ccm 那半的词），`args` 是命令行当场给的（`[交给 agent 的…] -- [ccm 的…]`）。
fn rows_of(layers: &[(&str, &[&str])], args: &[&str], e: &Env) -> Vec<(String, String, Source)> {
    let layers: Vec<crate::ccm_line::argv::Layer> = layers
        .iter()
        .map(|(name, ccm)| crate::ccm_line::argv::Layer {
            name: name.to_string(),
            agent: Vec::new(),
            ccm: ccm.iter().map(|s| s.to_string()).collect(),
        })
        .collect();
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (parsed, origins) = crate::ccm_line::argv::parse_layered(&layers, &a).expect("解析得动");
    let crate::ccm_line::argv::Parsed::Opts(o) = parsed else {
        panic!("该是起会话")
    };
    let t = super::test_support::no_library;
    let plan = build(&o, e, &t, None).expect("算得出计划");
    from_rows(&o, &origins, e, &t, &plan)
        .into_iter()
        .map(|r| (r.label, r.value, r.from))
        .collect()
}

fn row<'a>(rows: &'a [(String, String, Source)], label_key: &str) -> &'a (String, String, Source) {
    let label = copy_core::copy_text(label_key, &[]);
    rows.iter()
        .find(|r| r.0 == label)
        .unwrap_or_else(|| panic!("没有「{label}」那一行：{rows:?}"))
}

#[test]
fn the_from_section_says_flag_alias_inherit_or_default_for_each_item() {
    // 什么都没给：目录是调用方当前目录 ⇒ 继承；启动器 · 在哪起 ⇒ 默认；没有账号库也没继承号 ⇒ 不指定 · 默认。
    let bare = rows_of(&[], &["--"], &env());
    assert_eq!(row(&bare, "newSession.label.cwd").1, "/here");
    assert_eq!(row(&bare, "newSession.label.cwd").2, Source::Inherit);
    assert_eq!(row(&bare, "beProfile.slot.launcher").2, Source::Default);
    assert_eq!(
        row(&bare, "beProfile.slot.tmux").1,
        copy_core::copy_text("beCcm.value.here", &[])
    );
    assert_eq!(row(&bare, "beProfile.slot.tmux").2, Source::Default);
    assert_eq!(
        row(&bare, "beProfile.slot.account").1,
        copy_core::copy_text("beCcm.value.noAccount", &[])
    );
    assert_eq!(row(&bare, "beProfile.slot.account").2, Source::Default);
    // 命令行给的 ⇒ 命令行。
    let flags = rows_of(
        &[],
        &[
            "--",
            "--cwd",
            "/p",
            "--launcher",
            "mycc",
            "--account-dir",
            "/acct/x",
        ],
        &env(),
    );
    assert_eq!(row(&flags, "newSession.label.cwd").2, Source::Flag);
    assert_eq!(row(&flags, "beProfile.slot.launcher").1, "mycc");
    assert_eq!(row(&flags, "beProfile.slot.launcher").2, Source::Flag);
    assert_eq!(row(&flags, "beProfile.slot.account").1, "/acct/x");
    assert_eq!(row(&flags, "beProfile.slot.account").2, Source::Flag);
    // 别名里写的 ⇒ 别名 <那一段>；命令行当场给的盖过它 ⇒ 命令行。
    let alias = rows_of(
        &[("cct", &["--cwd", "/a", "--ccm-tmux=t1"])],
        &["--", "--launcher", "x"],
        &env(),
    );
    assert_eq!(row(&alias, "newSession.label.cwd").1, "/a");
    assert_eq!(
        row(&alias, "newSession.label.cwd").2,
        Source::Alias("cct".into())
    );
    assert_eq!(row(&alias, "beProfile.slot.tmux").1, "t1");
    assert_eq!(
        row(&alias, "beProfile.slot.tmux").2,
        Source::Alias("cct".into())
    );
    let over = rows_of(&[("cct", &["--cwd", "/a"])], &["--", "--cwd", "/b"], &env());
    assert_eq!(
        (
            row(&over, "newSession.label.cwd").1.as_str(),
            &row(&over, "newSession.label.cwd").2
        ),
        ("/b", &Source::Flag)
    );
    // 继承来的号 ⇒ 继承；调用方是某条会话的 shell ⇒ 主会话那一行 · 继承。
    let mut e = env();
    e.inherited_config_dir = Some("/acct/b".into());
    e.inherited_parent = Some(("CLAUDE_CODE_SESSION_ID".into(), "s-parent".into()));
    let kid = rows_of(&[], &["--"], &e);
    assert_eq!(row(&kid, "beProfile.slot.account").1, "/acct/b");
    assert_eq!(row(&kid, "beProfile.slot.account").2, Source::Inherit);
    assert_eq!(row(&kid, "beCcm.item.parent").1, "s-parent");
    assert_eq!(row(&kid, "beCcm.item.parent").2, Source::Inherit);
    assert!(
        bare.iter()
            .all(|r| r.0 != copy_core::copy_text("beCcm.item.parent", &[])),
        "不在任何会话里也写了主会话那一行"
    );
}

#[test]
fn the_from_section_is_comment_lines_only() {
    let a: Vec<String> = ["--", "--cwd", "/p"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (parsed, origins) = crate::ccm_line::argv::parse_layered(&[], &a).expect("解析得动");
    let crate::ccm_line::argv::Parsed::Opts(o) = parsed else {
        panic!("该是起会话")
    };
    let t = super::test_support::no_library;
    let plan = build(&o, &env(), &t, None).expect("算得出计划");
    let text = render_from(&from_rows(&o, &origins, &env(), &t, &plan));
    // 每一行都是注释（混进那条命令交给 shell 就会被当命令跑）：标题一行 ＋ 四项各一行（值 · 从哪来）。
    let c = |k: &str| copy_core::copy_text(k, &[]);
    let row = |item: String, value: &str, from: &str| {
        let r = copy_core::copy_text(
            "beCcm.print.row",
            &[("item", &item), ("value", value), ("from", &c(from))],
        );
        format!("# {r}\n")
    };
    let want = [
        format!("# {}\n", c("beCcm.print.from")),
        row(c("newSession.label.cwd"), "/p", "beCcm.from.flag"),
        row(
            c("beProfile.slot.account"),
            &c("beCcm.value.noAccount"),
            "resumeSelect.option.defaultBare",
        ),
        row(
            c("beProfile.slot.launcher"),
            "claude",
            "resumeSelect.option.defaultBare",
        ),
        row(
            c("beProfile.slot.tmux"),
            &c("beCcm.value.here"),
            "resumeSelect.option.defaultBare",
        ),
    ]
    .concat();
    assert_eq!(text, want, "「来自」那一节");
    // 接回一个会话不起新会话 ⇒ 一行都不写。
    let attach: Vec<String> = ["--", "--attach", "x"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (p, g) = crate::ccm_line::argv::parse_layered(&[], &attach).expect("解析得动");
    let crate::ccm_line::argv::Parsed::Opts(o) = p else {
        panic!()
    };
    let plan = build(&o, &env(), &t, None).expect("算得出计划");
    assert_eq!(render_from(&from_rows(&o, &g, &env(), &t, &plan)), "");
}

/// 额度预热那一句的发法只住后端一处（`accounts::quota::warm`，轮换判完开窗也走它）：脚本只经 `ccm -- --resident-call`
/// 问这台的常驻 `quota-warm`（「15 分钟只发一次」那一本只住常驻），不走一次性的 `--quota-warm`；
/// 自己不拼 claude 的旗标、不设那一发的环境、不点名 ccm 的起号旗标，也不按名字剥环境（那是继承表的第二份判法）。
#[test]
fn quota_warm_sends_through_the_backend_command_only() {
    let path = guard_core::addr::repo_root().join("src/shared/accounts/quota/scripts/quota-warm");
    let text = std::fs::read_to_string(&path).expect("预热脚本在");
    let code: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        guard_core::contains_word(&code, "\"--resident-call\"")
            && guard_core::contains_word(&code, "\"quota-warm\""),
        "预热脚本没经常驻调后端那一条"
    );
    assert!(
        !guard_core::contains_word(&code, "\"--quota-warm\""),
        "预热脚本还走一次性的 `--quota-warm`：那一本不在一次性进程里"
    );
    for own in [
        "\"MAX_THINKING_TOKENS\"",
        "\"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC\"",
        "\"--model\"",
        "\"--system-prompt\"",
        "\"--account\"",
        "\"--no-rotation\"",
        "\"-p\"",
    ] {
        assert!(
            !code.contains(own),
            "预热脚本又自己写了那一发的 {own}：发法只住后端"
        );
    }
    for stripped in [
        "\"CCM_\"",
        "\"ANTHROPIC_\"",
        "\"CLAUDE_CONFIG_DIR\"",
        "\"TMUX\"",
        "\"TMUX_PANE\"",
        "\"CLAUDE_CODE_\"",
    ] {
        assert!(
            !code.contains(stripped),
            "预热脚本又按名字剥了一格 {stripped}：新会话从调用方拿什么只由 ccm 的继承表定"
        );
    }
}

/// 标签页那一格（继承表 `Item::Tab`）：不随调用方 —— 没写 `--tab` ⇒ 这一发不带（照这台偏好，观测侧判）；
/// 命令行写了 ⇒ 便条带它、来自「命令行」；别名写了 ⇒ 带上别名的名字、来自「别名 <名>」；容器路把它（连同别名名）交给窗格那一趟。
#[test]
fn the_tab_slot_goes_with_the_launch_and_names_its_alias() {
    use crate::control::sessions::launch::launch_account::LaunchTab;
    use cmd_wire::sessions::session::Tab;
    let row = INHERIT
        .iter()
        .find(|r| r.item == Item::Tab)
        .expect("标签页那一格在继承表里");
    assert_eq!((row.direct, row.tmux), (Pass::Machine, Pass::Machine));
    let plan_of = |layers: &[(&str, &[&str])], args: &[&str]| {
        let layers: Vec<crate::ccm_line::argv::Layer> = layers
            .iter()
            .map(|(name, ccm)| crate::ccm_line::argv::Layer {
                name: name.to_string(),
                agent: Vec::new(),
                ccm: ccm.iter().map(|s| s.to_string()).collect(),
            })
            .collect();
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (parsed, origins) =
            crate::ccm_line::argv::parse_layered(&layers, &a).expect("解析得动");
        let crate::ccm_line::argv::Parsed::Opts(o) = parsed else {
            panic!("该是起会话")
        };
        let t = super::test_support::no_library;
        let plan = build(&o, &env(), &t, None).expect("算得出计划");
        let rows = from_rows(&o, &origins, &env(), &t, &plan);
        (plan, rows)
    };
    let tab_of = |p: &Plan| match p {
        Plan::Direct(d) => d.tab.clone(),
        _ => panic!("该是直路"),
    };
    let label = copy_core::copy_text("beProfile.slot.tab", &[]);
    // 没写：不带、「来自」也不写这一行（由这台偏好判，不是这一发的事）。
    let (p, rows) = plan_of(&[], &["--"]);
    assert_eq!(tab_of(&p), None);
    assert!(rows.iter().all(|r| r.label != label));
    // 命令行。
    let (p, rows) = plan_of(&[], &["--", "--tab", "hide"]);
    assert_eq!(
        tab_of(&p),
        Some(LaunchTab {
            tab: Tab::Hide,
            alias: None
        })
    );
    let r = rows
        .iter()
        .find(|r| r.label == label)
        .expect("标签页那一行");
    assert_eq!(r.from, Source::Flag);
    // 别名；命令行当场写回 show 盖过它（单值后写的盖前面）。
    let (p, rows) = plan_of(&[("cct", &["--tab", "hide"])], &["--"]);
    assert_eq!(
        tab_of(&p),
        Some(LaunchTab {
            tab: Tab::Hide,
            alias: Some("cct".into())
        })
    );
    assert_eq!(
        rows.iter()
            .find(|r| r.label == label)
            .map(|r| r.from.clone()),
        Some(Source::Alias("cct".into()))
    );
    let (p, _) = plan_of(&[("cct", &["--tab", "hide"])], &["--", "--tab", "show"]);
    assert_eq!(
        tab_of(&p),
        Some(LaunchTab {
            tab: Tab::Show,
            alias: None
        })
    );
    // 容器路：窗格那一趟的命令行里带 `--tab hide --tab-from cct`。
    let (p, _) = plan_of(
        &[("cct", &["--tab", "hide"])],
        &["--", "--ccm-tmux=t", "--detach"],
    );
    let Plan::Container(c) = p else {
        panic!("该是容器路")
    };
    assert!(
        c.payload.contains("'--tab' 'hide' '--tab-from' 'cct'"),
        "{}",
        c.payload
    );
}

/// `--tab` 只认 show · hide；`--tab-from` 要配 `--tab`、值要是能当别名的名字。
#[test]
fn the_tab_flag_takes_only_show_or_hide() {
    let parse = |a: &[&str]| {
        crate::ccm_line::argv::test_support::parse(
            &a.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(parse(&["--", "--tab", "hide"]).is_ok());
    assert!(parse(&["--", "--tab=show"]).is_ok());
    let Err(crate::ccm_line::argv::Die(m)) = parse(&["--", "--tab", "maybe"]) else {
        panic!("认了一个不是 show / hide 的值")
    };
    assert_eq!(
        m,
        copy_core::copy_text("beArgv.validate.badTab", &[("v", "\"maybe\"")])
    );
    assert!(parse(&["--", "--tab-from", "cct"]).is_err());
    assert!(parse(&["--", "--tab", "hide", "--tab-from", "a b"]).is_err());
    assert!(parse(&["--", "--tab", "hide", "--tab-from", "cct"]).is_ok());
}

/// `--no-rotation`：这一发不轮换（同 `session-new` 选了「不轮换」）。先定会话号的那一家（claude）⇒ 计划里带上要先记「不轮换」的那个会话ID，
/// 交给那一家的那一串里带着同一个先定会话ID的旗标：透传里写了 ⇒ 用那个值、不另加；没写 ⇒ 铸一个，插在那一家自己的 `--` 之前
/// （按来处绑号的那一家记在上游描述里，见 `no_rotation_is_planned_by_the_familys_bind`）。
/// 接着的会话（`--resume`）· 接回（`--attach`）⇒ 拒，不静默吃掉。
/// 不带它 ⇒ 计划里没有这一格（照「新会话用」那一份）。tmux 路把它带进窗格里那一条 ccm，记由那一趟做。
#[test]
fn no_rotation_presets_the_session_id_it_hands_the_agent() {
    let plan_of = |args: &[&str]| -> Result<Plan, String> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let o = match crate::ccm_line::argv::test_support::parse(&a).map_err(|e| e.0)? {
            crate::ccm_line::argv::Parsed::Opts(o) => o,
            _ => panic!("该是起会话"),
        };
        build(&o, &env(), &super::test_support::no_library, None).map_err(|e| e.0)
    };
    let direct = |args: &[&str]| match plan_of(args).expect("算得出计划") {
        Plan::Direct(d) => d,
        other => panic!("该是直路：{other:?}"),
    };
    let flag = crate::agents::claudecode::resume::SESSION_ID_FLAG;
    let after = |argv: &[String]| {
        let at = argv
            .iter()
            .position(|a| a == flag)
            .expect("交出去的那一串里没有先定会话ID的旗标");
        argv[at + 1].clone()
    };
    // 没写 ⇒ 铸一个，插在那一家自己的 `--` 之前。
    let d = direct(&["-p", "--", "-x", "--", "--no-rotation"]);
    let Some(NoRotation::Sid { agent, sid }) = d.no_rotation.clone() else {
        panic!(
            "计划里没有按会话ID记「不轮换」的那一格：{:?}",
            d.no_rotation
        )
    };
    assert_eq!(agent, "claude");
    assert!(shell_quote_core::session_id_ok(&sid), "{sid}");
    assert_eq!(after(&d.argv), sid);
    let end = d
        .argv
        .iter()
        .position(|a| a == "--")
        .expect("那一家自己的 --");
    assert!(
        d.argv.iter().position(|a| a == flag) < Some(end),
        "{:?}",
        d.argv
    );
    // 写了 ⇒ 用那个值，不另加。
    let given = "0f0e0d0c-0b0a-4908-8706-050403020100";
    let d = direct(&["-p", flag, given, "--", "--no-rotation"]);
    assert_eq!(
        d.no_rotation,
        Some(NoRotation::Sid {
            agent: "claude".into(),
            sid: given.into()
        })
    );
    assert_eq!(
        d.argv.iter().filter(|a| *a == flag).count(),
        1,
        "{:?}",
        d.argv
    );
    // 不带 ⇒ 没有这一格，交出去的那一串里也没多出旗标。
    let d = direct(&["-p", "--", "--cwd", "/p"]);
    assert_eq!(d.no_rotation, None);
    assert!(!d.argv.iter().any(|a| a == flag), "{:?}", d.argv);
    // tmux 路：带进窗格里那一条 ccm（记由那一趟做）。
    match plan_of(&["-p", "--", "--ccm-tmux=nr", "--detach", "--no-rotation"]).expect("算得出") {
        Plan::Container(c) => assert!(
            c.payload.contains(crate::ccm_line::argv::flag::NO_ROTATION),
            "{}",
            c.payload
        ),
        other => panic!("该是容器路：{other:?}"),
    }
    // 拒的几形。
    for bad in [
        &["--resume", "abc", "--", "--no-rotation"][..],
        &["--", "--attach", "x", "--no-rotation"][..],
    ] {
        assert!(plan_of(bad).is_err(), "{bad:?} 该拒");
    }
}

/// 账号库里一个能起会话的订阅号 `z`（目录 `/h/z`；`default` ⇒ 它是默认号）。
fn library_with_z(default: bool) -> cmd_wire::accounts::AccountsList {
    use cmd_wire::accounts::{AccountRow, Badge, ScannedAccount};
    use cmd_wire::cells::Words;
    let mut l = super::test_support::no_library();
    l.meta.enabled = true;
    l.meta.count = 1;
    l.meta.effective_default = default.then(|| "z".to_string());
    l.accounts = vec![AccountRow {
        scanned: ScannedAccount {
            name: "z".into(),
            label: "z".into(),
            email: "z@example.test".into(),
            config_dir: Some("/h/z".into()),
            is_default: default,
            mode: "isolated".into(),
            exists: true,
            logged_in: true,
            auth_kind: acct_core::AUTH_KIND_SUBSCRIPTION.into(),
            auth_ready: true,
            selectable: true,
            color: Some(0),
            agent: Some(crate::agents::default_kind().into()),
            unknown_agent: None,
        },
        config_dir_shown: Some("/h/z".into()),
        key_masked: None,
        endpoint_host: None,
        auth_style: None,
        models: None,
        model_slots: Vec::new(),
        badge: Badge {
            text: Words::default(),
            warn: false,
        },
        plate: Words("z".into()),
        kind_line: Words::default(),
        slots: Vec::new(),
        quota: Vec::new(),
        unselectable: None,
        mcp_logins: None,
        login: false,
        sign_out: false,
        status: false,
        new_session: true,
        commands: Vec::new(),
        remove_ask: Default::default(),
    }];
    l
}

/// 点了号起新会话（先定会话号那一家）⇒ 计划里带「钉在那个号上」：只有命令行 · 别名里显式给了 `--account` 才带 ——
/// `--no-rotation`（那一形记不轮换）· 接着的会话 · 接回 · 跟随默认号都不带。透传里写了会话ID ⇒ 照用、不多加旗标；
/// 没写 ⇒ 计划里不铸（同一条命令算两次一样），exec 那一下铸一个、插在那一家自己的 `--` 紧前 ——
/// 启动器换成带前导参数的那一形（`powershell -NoProfile -File x.ps1`）之后也一样。
#[test]
fn a_named_account_pins_a_new_session_and_the_minted_id_sits_before_the_agents_own_end() {
    let plan_with = |args: &[&str], default: bool| -> Result<Plan, String> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let o = match crate::ccm_line::argv::test_support::parse(&a).map_err(|e| e.0)? {
            crate::ccm_line::argv::Parsed::Opts(o) => o,
            _ => panic!("该是起会话"),
        };
        let lib = library_with_z(default);
        build(&o, &env(), &move || lib.clone(), None).map_err(|e| e.0)
    };
    let direct = |args: &[&str], default: bool| match plan_with(args, default).expect("算得出计划")
    {
        Plan::Direct(d) => d,
        other => panic!("该是直路：{other:?}"),
    };
    let flag = crate::agents::claudecode::resume::SESSION_ID_FLAG;
    // 显式点了 z、透传里没写会话ID ⇒ 带钉、号是 z；计划里还没铸（两次一样、argv 里没有旗标）。
    let args = ["-p", "--", "-x", "--", "--account", "z"];
    let d = direct(&args, false);
    let pin = d.pin.clone().expect("点了号该钉");
    assert_eq!((pin.agent.as_str(), pin.account.as_str()), ("claude", "z"));
    assert_eq!(d, direct(&args, false), "同一条命令算两次该一样");
    assert!(!d.argv.iter().any(|a| a == flag), "{:?}", d.argv);
    // exec 那一下：铸一个、插在那一家自己的 `--` 紧前。
    let lands = |d: &Direct| {
        let (sid, launched) = d
            .pin
            .as_ref()
            .expect("钉")
            .sid_for_launch(d)
            .expect("先定会话号那一形");
        assert!(shell_quote_core::session_id_ok(&sid), "{sid}");
        let at = launched
            .argv
            .iter()
            .position(|a| a == flag)
            .expect("交出去的那一串里没有先定会话ID的旗标");
        assert_eq!(
            launched.argv[at + 1..at + 3],
            [sid.clone(), "--".to_string()],
            "会话ID 该紧挨那一家自己的 `--` 之前：{:?}",
            launched.argv
        );
        assert_eq!(launched.argv.last().map(String::as_str), Some("-x"));
        assert_eq!(launched.argv.len(), d.argv.len() + 2);
    };
    lands(&d);
    // 启动器换成带前导参数的那一形之后再插：位置不跟着头上多出来的几格挪。
    let mut ps = d.clone();
    super::super::launcher_resolved(&mut ps, &|_| {
        Ok(crate::platform::shell::AgentLaunch {
            program: "powershell.exe".into(),
            lead: vec![
                "-NoProfile".into(),
                "-File".into(),
                "C:/bin/claude.ps1".into(),
            ],
            by: crate::platform::shell::StartBy::PowerShellFile,
        })
    })
    .expect("换得了启动器");
    assert_eq!(ps.argv.len(), d.argv.len() + 3);
    lands(&ps);
    // 透传里写了会话ID ⇒ 照用、不多加旗标。
    let given = "0f0e0d0c-0b0a-4908-8706-050403020100";
    let d = direct(&["-p", flag, given, "--", "--account", "z"], false);
    let (sid, launched) = d
        .pin
        .as_ref()
        .expect("钉")
        .sid_for_launch(&d)
        .expect("先定会话号那一形");
    assert_eq!(sid, given);
    assert_eq!(launched.argv.iter().filter(|a| *a == flag).count(), 1);
    // 不带钉的几形。
    assert_eq!(direct(&["-p", "--"], true).pin, None, "跟随默认号不钉");
    assert_eq!(
        direct(&["-p", "--", "--account", "z", "--no-rotation"], false).pin,
        None,
        "说了不轮换照不轮换记"
    );
    assert_eq!(
        direct(&["--resume", "abc", "--", "--account", "z"], false).pin,
        None,
        "接着的会话这一版不钉"
    );
    if let Ok(Plan::Direct(d)) = plan_with(&["--", "--attach", "x", "--account", "z"], false) {
        assert_eq!(d.pin, None, "接回不钉");
    }
}

/// 容器那一跳（tmux · 托管里再叫一次 ccm）照传「点没点名」：不带号进 tmux（跟随默认号 z）⇒ 内层那一串还是写 `--account z`，
/// 再算一次计划不钉；命令行点了 `--account z` 进 tmux ⇒ 内层再算一次钉 z。内层那一串照自检那一份取（同 pane 里那一趟）。
#[test]
fn the_container_hop_pins_inside_only_when_the_outer_line_named_the_account() {
    let plan_with = |args: &[String], default: bool| -> Plan {
        let o = match crate::ccm_line::argv::test_support::parse(args).expect("解析得动") {
            crate::ccm_line::argv::Parsed::Opts(o) => o,
            _ => panic!("该是起会话"),
        };
        let lib = library_with_z(default);
        build(&o, &env(), &move || lib.clone(), None).expect("算得出计划")
    };
    let inner_pin = |args: &[&str], default: bool| -> Option<String> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let Plan::Container(c) = plan_with(&a, default) else {
            panic!("{args:?} 该是容器路")
        };
        let n = c.self_check_argv.len();
        assert_eq!(
            c.self_check_argv.last().map(String::as_str),
            Some(crate::ccm_line::argv::flag::CCM_PRINT)
        );
        let inner = c.self_check_argv[1..n - 1].to_vec();
        assert!(
            inner.windows(2).any(|w| w[0] == "--account" && w[1] == "z"),
            "{inner:?}"
        );
        match plan_with(&inner, default) {
            Plan::Direct(d) => d.pin.map(|p| p.account),
            other => panic!("内层该是直路：{other:?}"),
        }
    };
    assert_eq!(
        inner_pin(&["--", "--ccm-tmux=t", "--detach"], true),
        None,
        "跟随默认号进 tmux，内层不许钉"
    );
    assert_eq!(
        inner_pin(&["--", "--ccm-tmux=t", "--detach", "--account", "z"], false),
        Some("z".to_string()),
        "点了号进 tmux，内层照钉"
    );
    assert_eq!(
        inner_pin(
            &[
                "--",
                "--ccm-tmux=t",
                "--detach",
                "--account",
                "z",
                "--ccm-no-pin"
            ],
            false
        ),
        None,
        "外层说了不钉，内层照样不钉"
    );
}

/// 按来处绑号的那一家（替身：claude 那一行改成 `Bind::Origin`）点了号起新会话 ⇒ 计划里照样带钉、号是点名的那个；
/// `--no-rotation` · 接着的会话 · 跟随默认号都不带。
#[test]
fn an_origin_bound_family_pins_a_named_new_session_too() {
    let reg = [crate::agents::Adapter {
        upstream: crate::agents::claudecode::ADAPTER.upstream.map(|u| {
            crate::agents::DefaultUpstream {
                bind: crate::agents::Bind::Origin,
                ..u
            }
        }),
        ..crate::agents::claudecode::ADAPTER
    }];
    let pin_of = |args: &[&str], default: bool| {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let crate::ccm_line::argv::Parsed::Opts(o) =
            crate::ccm_line::argv::test_support::parse(&a).expect("解析得动")
        else {
            panic!("该是起会话")
        };
        let lib = library_with_z(default);
        match build_among(&reg, &o, &env(), &move || lib.clone(), None).expect("算得出计划") {
            Plan::Direct(d) => d.pin.map(|p| {
                assert_eq!(
                    p.sid,
                    PinSid::Origin,
                    "按来处绑号那一形 exec 之前不定会话ID"
                );
                p.account
            }),
            other => panic!("该是直路：{other:?}"),
        }
    };
    assert_eq!(
        pin_of(&["-p", "--", "--account", "z"], false),
        Some("z".to_string()),
        "点了号新起该钉"
    );
    assert_eq!(pin_of(&["-p", "--"], true), None, "跟随默认号不钉");
    assert_eq!(
        pin_of(&["-p", "--", "--account", "z", "--ccm-no-pin"], false),
        None,
        "说了这个号不钉"
    );
    assert_eq!(
        pin_of(&["-p", "--", "--account", "z", "--no-rotation"], false),
        None
    );
    assert_eq!(
        pin_of(&["--resume", "abc", "--", "--account", "z"], false),
        None
    );
    // 钉只记得在来处那份描述里：拼不上来处 ⇒ 不注入中转（同 `--no-rotation`），拼得上 ⇒ 照注入。
    fn relay_here(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/t/claude-code/z".into()))
    }
    let relay_of = |origin: Option<&str>| {
        let a: Vec<String> = ["-p", "--", "--account", "z"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let crate::ccm_line::argv::Parsed::Opts(o) =
            crate::ccm_line::argv::test_support::parse(&a).expect("解析得动")
        else {
            panic!("该是起会话")
        };
        let mut e = env();
        e.relay = Some(relay_here);
        e.origin_token = origin.map(str::to_string);
        let lib = library_with_z(false);
        match build_among(&reg, &o, &e, &move || lib.clone(), None).expect("算得出计划") {
            Plan::Direct(d) => d.relay,
            other => panic!("该是直路：{other:?}"),
        }
    };
    assert!(relay_of(None).is_none(), "拼不上来处 ⇒ 不注入");
    assert!(relay_of(Some("0123abcd")).is_some(), "拼得上 ⇒ 注入");
}

/// 额度预热的号单与发那一句只经后端：不给 `--accounts` ⇒ 号单照 `quota-read` 的 `candidates`（出过数的 ＋ 账号库里没出过数的，
/// `_` 不在里面）—— 不自己去扫账号库目录；每个候选按 `(agent, account)` 配它那一条 `warm`，交常驻 `quota-warm` 一段
/// `{agent, account}`（codex 的号交出去的是 codex；两家同名的号各照各的判）。
/// 隔离的家目录里只有一个假 `ccm`（只认 `--resident-call`：答 `quota-read`、把 `quota-warm` 收到的那一行记下来），没有一份登录文件；
/// 脚本跑完家里的 `.cc-monitor` 下不多一份文件（不写日志、锁住 `$XDG_RUNTIME_DIR`）。
#[cfg(unix)]
#[test]
fn quota_warm_takes_its_accounts_from_quota_read_and_names_them_to_ccm() {
    let home = std::env::temp_dir().join(format!("quota-warm-{}", std::process::id()));
    std::fs::remove_dir_all(&home).ok();
    let bin = home.join(".cc-monitor/bin");
    std::fs::create_dir_all(&bin).expect("造 bin");
    let run = home.join("run");
    std::fs::create_dir_all(&run).expect("造 run");
    let sent = home.join("sent.txt");
    let send = serde_json::json!({"act": "send", "text": "w"});
    let wait = serde_json::json!({"act": "wait", "at": 4102444860_u64, "atText": "01-01 08:01", "text": "w"});
    let read = serde_json::json!({
        "accounts": [
            {"agent": "claude", "account": "_", "seenAt": 0, "warm": send},
            {"agent": "codex", "account": "seen1", "seenAt": 0, "warm": wait},
            {"agent": "claude", "account": "seen1", "seenAt": 0, "warm": send},
        ],
        "unseen": [{"agent": "codex", "account": "fresh", "warm": send}],
        "candidates": [
            {"agent": "claude", "account": "seen1", "kind": "sub"},
            {"agent": "codex", "account": "seen1", "kind": "sub"},
            {"agent": "codex", "account": "fresh", "kind": "sub"},
        ],
    });
    std::fs::write(home.join("read.json"), read.to_string()).expect("写回包");
    let ccm = bin.join("ccm");
    // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
    test_home::write_exe(
        &ccm,
        &format!(
            "#!/bin/sh\ncase \" $* \" in *' --resident-call '*) ;; *) exit 9;; esac\n\
             read -r line\n\
             case \"$line\" in *'\"quota-read\"'*) cat '{r}'; exit 0;;\n\
             *'\"quota-warm\"'*) printf '%s\\n' \"$line\" >> '{s}'; echo '{{\"sent\":true,\"at\":1,\"resets_at\":4102444800}}'; exit 0;; esac\n\
             exit 9\n",
            r = home.join("read.json").display(),
            s = sent.display()
        ),
    );
    let script = guard_core::addr::repo_root().join("src/shared/accounts/quota/scripts/quota-warm");
    let out = std::process::Command::new("python3")
        .arg(&script)
        .arg("once")
        .env_clear()
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &run)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("跑得起预热脚本");
    let sent = std::fs::read_to_string(&sent).unwrap_or_default();
    // 日志不另起一份、锁住 `$XDG_RUNTIME_DIR`：家里旧的那两处不在，锁在 run 里。
    let left = (
        home.join(".cc-monitor/logs").exists(),
        home.join(".cc-monitor/quota-warm.lock").exists(),
        run.join("quota-warm.lock").exists(),
    );
    std::fs::remove_dir_all(&home).ok();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got: Vec<serde_json::Value> = sent
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("交的是一行 {cmd, args}"))
        .collect();
    let want: Vec<serde_json::Value> = [("claude", "seen1"), ("codex", "fresh")]
        .iter()
        .map(|(a, n)| serde_json::json!({"cmd": "quota-warm", "args": {"agent": a, "account": n}}))
        .collect();
    assert_eq!(
        got, want,
        "该发的是 claude/seen1 · codex/fresh（codex/seen1 在等），每个号交一段 {{agent, account}}"
    );
    assert_eq!(
        left,
        (false, false, true),
        "(家里有日志目录, 家里有锁, 锁在 $XDG_RUNTIME_DIR)"
    );
}

/// 隔离的家里放一个假 `ccm`（`body` 是它的 sh 正文），起预热脚本 ⇒ (家, 子进程)。
#[cfg(unix)]
fn quota_warm_with_fake_ccm(
    tag: &str,
    body: &str,
    args: &[&str],
) -> (std::path::PathBuf, std::process::Child) {
    let home = std::env::temp_dir().join(format!("quota-warm-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&home).ok();
    let bin = home.join(".cc-monitor/bin");
    std::fs::create_dir_all(&bin).expect("造 bin");
    std::fs::create_dir_all(home.join("run")).expect("造 run");
    let ccm = bin.join("ccm");
    // 马上被起 ⇒ 经 `write_exe` 写（理由同上）。
    test_home::write_exe(&ccm, &format!("#!/bin/sh\n{body}\n"));
    let script = guard_core::addr::repo_root().join("src/shared/accounts/quota/scripts/quota-warm");
    let child = std::process::Command::new("python3")
        .arg(&script)
        .args(args)
        .env_clear()
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", "/usr/bin:/bin")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("跑得起预热脚本");
    (home, child)
}

/// 常驻没在跑（`--resident-call` 回 `resident_absent`）：`status` 照那一句说、退出非零，不吐 Python 的调用栈。
#[cfg(unix)]
#[test]
fn quota_warm_status_says_the_resident_is_absent_in_one_line() {
    let (home, child) = quota_warm_with_fake_ccm(
        "absent",
        "echo '{\"code\":\"resident_absent\",\"said\":\"常驻没在跑\"}' >&2; exit 2",
        &["status"],
    );
    let out = child.wait_with_output().expect("等得到");
    std::fs::remove_dir_all(&home).ok();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(!err.contains("Traceback"), "吐了调用栈：{err}");
    assert!(err.contains("resident_absent"), "没照常驻那一句说：{err}");
}

/// `run --dry-run` 里每个号都该发（只判不发）：照常隔一阵再看，不当成「没有要看的号」退出。
#[cfg(unix)]
#[test]
fn quota_warm_dry_run_keeps_running_when_every_account_should_send() {
    let read = r#"{"accounts":[{"agent":"claude","account":"a","warm":{"act":"send","text":"w"}}],"unseen":[],"candidates":[{"agent":"claude","account":"a","kind":"sub"}]}"#;
    let (home, mut child) = quota_warm_with_fake_ccm(
        "dry",
        &format!("read -r line; echo '{read}'"),
        &["run", "--dry-run"],
    );
    // 跑完一趟、要睡之前印「下次 …」；自己退了 ⇒ 读到头也没有那一行。不按墙钟等。
    use std::io::BufRead;
    let mut seen = Vec::new();
    let mut sleeps = false;
    for line in std::io::BufReader::new(child.stdout.take().expect("接了 stdout")).lines() {
        let line = line.unwrap_or_default();
        sleeps = line.starts_with("下次");
        seen.push(line);
        if sleeps || seen.iter().any(|l| l.contains("退出")) {
            break;
        }
    }
    child.kill().ok();
    child.wait().ok();
    std::fs::remove_dir_all(&home).ok();
    assert!(sleeps, "dry-run 下没接着睡：{seen:?}");
}

/// 经别名起的那一发记下别名名字（合并那一处取最末那一层）：直路便条带它；容器路照 `--ccm-alias` 交给窗格那一趟；
/// 不经别名起的不带。`--ccm-alias` 的值要是能当别名的名字。
#[test]
fn the_alias_name_goes_with_the_launch() {
    let plan_of = |layers: &[(&str, &[&str])], args: &[&str]| {
        let layers: Vec<crate::ccm_line::argv::Layer> = layers
            .iter()
            .map(|(name, ccm)| crate::ccm_line::argv::Layer {
                name: name.to_string(),
                agent: Vec::new(),
                ccm: ccm.iter().map(|s| s.to_string()).collect(),
            })
            .collect();
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (parsed, _) = crate::ccm_line::argv::parse_layered(&layers, &a).expect("解析得动");
        let crate::ccm_line::argv::Parsed::Opts(o) = parsed else {
            panic!("该是起会话")
        };
        build(&o, &env(), &super::test_support::no_library, None).expect("算得出计划")
    };
    let alias_of = |p: &Plan| match p {
        Plan::Direct(d) => d.alias.clone(),
        _ => panic!("该是直路"),
    };
    assert_eq!(alias_of(&plan_of(&[], &["--"])), None);
    assert_eq!(
        alias_of(&plan_of(&[("cc", &[]), ("cct", &[])], &["--"])),
        Some("cct".to_string()),
        "基于链上最末那一层才是这一发叫的名字"
    );
    // 窗格那一趟：命令行里已经没有别名，名字照 `--ccm-alias` 交来。
    assert_eq!(
        alias_of(&plan_of(&[], &["--", "--ccm-alias", "dev"])),
        Some("dev".to_string())
    );
    let Plan::Container(c) = plan_of(&[("dev", &[])], &["--", "--ccm-tmux=t", "--detach"]) else {
        panic!("该是容器路")
    };
    assert!(c.payload.contains("'--ccm-alias' 'dev'"), "{}", c.payload);
    let parse = |a: &[&str]| {
        crate::ccm_line::argv::test_support::parse(
            &a.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(parse(&["--", "--ccm-alias", "a b"]).is_err());
}

/// ★ `--no-rotation` 照那一家的绑号形记：先定会话号 ⇒ 铸一个会话号、插进交给那一家的那一串、计划里按它记（`NoRotation::Sid`）；
/// 按来处绑号 ⇒ 不铸会话号、计划里记成上游描述那一形（`NoRotation::Origin`）；没声明默认上游 ⇒ 什么都不记。不带 ⇒ 都不记。
#[test]
fn no_rotation_is_planned_by_the_familys_bind() {
    let row = |bind: Option<crate::agents::Bind>| crate::agents::Adapter {
        upstream: bind.map(|bind| crate::agents::DefaultUpstream {
            bind,
            ..crate::agents::fake::upstream::UPSTREAM
        }),
        ..crate::agents::fake::family_row("fake", "CCM_FAKE_A", "fakea", true, || None)
    };
    let plan_for = |bind: Option<crate::agents::Bind>, off: bool| {
        let crate::ccm_line::argv::Parsed::Opts(mut o) =
            crate::ccm_line::argv::test_support::parse(&[]).expect("解析得动")
        else {
            panic!()
        };
        o.agent = "fake".into();
        o.no_rotation = off;
        let reg = [row(bind)];
        let Plan::Direct(d) =
            build_among(&reg, &o, &env(), &super::test_support::no_library, None).unwrap()
        else {
            panic!("{bind:?} 该是直路")
        };
        d
    };
    let preset = Some(crate::agents::Bind::Preset { flag: "--sid" });
    let d = plan_for(preset, true);
    let Some(NoRotation::Sid { agent, sid }) = d.no_rotation.clone() else {
        panic!("先定会话号 ⇒ 按会话号记：{:?}", d.no_rotation)
    };
    assert_eq!(agent, "fake");
    let at = d
        .argv
        .iter()
        .position(|a| a == "--sid")
        .expect("会话号交给了那一家");
    assert_eq!(d.argv[at + 1], sid);
    let d = plan_for(Some(crate::agents::Bind::Origin), true);
    assert_eq!(d.no_rotation, Some(NoRotation::Origin));
    assert!(!d.argv.iter().any(|a| a == "--sid"), "按来处绑号不铸会话号");
    assert_eq!(plan_for(None, true).no_rotation, None);
    for bind in [preset, Some(crate::agents::Bind::Origin), None] {
        assert_eq!(plan_for(bind, false).no_rotation, None, "{bind:?}");
    }
}

/// ★ 按来处绑号的那一家要不轮换：拼不上来处（没铸来处那一趟）⇒ 不注入中转（不经中转就不轮换，不让它进池子）；
/// 拼得上 ⇒ 照注入、不轮换记在来处那份描述里。不要不轮换的照旧注入。
#[test]
fn an_origin_pin_without_an_origin_does_not_go_through_the_relay() {
    fn relay_here(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/t/fake/x".into()))
    }
    let reg = [crate::agents::Adapter {
        upstream: Some(crate::agents::DefaultUpstream {
            bind: crate::agents::Bind::Origin,
            ..crate::agents::fake::upstream::UPSTREAM
        }),
        ..crate::agents::fake::family_row("fake", "CCM_FAKE_A", "fakea", true, || None)
    }];
    let relay_of = |off: bool, origin: Option<&str>| {
        let crate::ccm_line::argv::Parsed::Opts(mut o) =
            crate::ccm_line::argv::test_support::parse(&[]).expect("解析得动")
        else {
            panic!()
        };
        o.agent = "fake".into();
        o.no_rotation = off;
        let mut e = env();
        e.relay = Some(relay_here);
        e.origin_token = origin.map(str::to_string);
        let Plan::Direct(d) =
            build_among(&reg, &o, &e, &super::test_support::no_library, None).unwrap()
        else {
            panic!("该是直路")
        };
        d.relay
    };
    assert!(relay_of(false, None).is_some(), "不要不轮换 ⇒ 照旧注入");
    assert!(relay_of(true, None).is_none(), "拼不上来处 ⇒ 不注入");
    assert!(relay_of(true, Some("0123abcd")).is_some(), "拼得上 ⇒ 注入");
}
