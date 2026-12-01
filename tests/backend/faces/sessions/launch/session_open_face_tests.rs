//! 起新会话框要的这台事实（最近用过的目录怎么排 · 这台能起哪几家）· 恢复读记录那一处（终端没了时换的模型 / 权限档在记录没长时盖过记录里的）。

use super::*;
use crate::history::history_annotations::kept_for_resume;

/// ★ 分叉框顶那一句整句在这里写（出口照抄）：说得出第几轮 ⇒ 带轮次与钟面；说不出 ⇒ 只点名源会话。
#[test]
fn the_fork_line_is_one_sentence_with_the_turn_only_when_known() {
    assert_eq!(
        fork_from_text("修登录", Some(3), Some("09:41")),
        copy_core::copy_text(
            "newSession.fork.from",
            &[("title", "修登录"), ("n", "3"), ("time", "09:41")]
        )
    );
    assert_eq!(
        fork_from_text("修登录", None, None),
        copy_core::copy_text("newSession.fork.fromBare", &[("title", "修登录")])
    );
}

/// 按 sid 找到的那一份（判据里手拼：家 · 根不参与取标题）。
fn found_at(kind: &'static str, file: &std::path::Path) -> crate::agents::SessionAt {
    let dir = file.parent().unwrap().to_path_buf();
    crate::agents::SessionAt {
        kind,
        home: dir.clone(),
        root: dir,
        file: file.to_path_buf(),
    }
}

/// 一句人说的话（住记录树那一家的记录形）。
const SAID: &str = r#"{"type":"user","uuid":"u1","timestamp":"2026-10-09T01:02:00.000Z","message":{"role":"user","content":"整理订单服务"}}
"#;

/// ★ 分叉那一句的接线：标题照这台的规则取（改过的名 ＞ 记录里的），轮次与那一轮的钟面（按看的那一台的时区）都交进那一句。
#[test]
fn the_fork_line_takes_the_title_here_and_the_turn() {
    let dir = test_home::scratch("fork-line");
    let src = dir.join("s.jsonl");
    std::fs::write(&src, SAID).unwrap();
    let tz = crate::common::time::Tz::default();
    let turn = Some((3, "2026-10-09T01:02:00.000Z".to_string()));
    let at = found_at(crate::agents::claudecode::AGENT_KIND, &src);
    let reg = crate::agents::REGISTRY;
    assert_eq!(
        fork_line_for(reg, &at, None, turn.clone(), &tz),
        fork_from_text("整理订单服务", Some(3), Some("01:02")),
        "没改过名 ⇒ 记录里的标题；轮次 · 钟面交进去"
    );
    assert_eq!(
        fork_line_for(reg, &at, Some("改过的名".into()), turn, &tz),
        fork_from_text("改过的名", Some(3), Some("01:02")),
        "改过的名优先"
    );
    assert_eq!(
        fork_line_for(reg, &at, Some("改过的名".into()), None, &tz),
        fork_from_text("改过的名", None, None),
        "说不出第几轮 ⇒ 只点名"
    );
}

/// ★ 标题照按 sid 找到的那一家取、不照路径另认：路径认不出时，住记录树的那一家照它的读法扫出第一句。
#[test]
fn the_fork_title_reads_the_found_family_when_the_path_is_unrecognized() {
    let dir = test_home::scratch("fork-line-tree-unrecognized");
    // 哪一家都不认这个文件名、也不在哪一根下 ⇒ 照路径认不出。
    let src = dir.join("s.record");
    std::fs::write(&src, SAID).unwrap();
    assert_eq!(crate::agents::record_kind_of(&src), None);
    let tz = crate::common::time::Tz::default();
    let at = found_at(crate::agents::claudecode::AGENT_KIND, &src);
    assert_eq!(
        fork_line_for(crate::agents::REGISTRY, &at, None, None, &tz),
        fork_from_text("整理订单服务", None, None)
    );
}

/// ★ 记录那一家有合成历史面、路径认不出：第一句照那一家的摘录法取（不照路径另认、不落成「未命名」）。
#[test]
fn the_fork_title_reads_the_found_synth_family_when_the_path_is_unrecognized() {
    use crate::agents::fake::runs::history;
    let dir = test_home::scratch("fork-line-synth-unrecognized");
    // 那一家的根在别处（`<家>/chats` · `<家>/shelf`），这一份不在它底下。
    let src = dir.join(history::file_name("s1"));
    std::fs::write(
        &src,
        "{\"chat\":\"s1\",\"dir\":\"/w/proj\",\"said\":\"修一下夹具里的那条测试\"}\n",
    )
    .unwrap();
    fn elsewhere() -> Option<std::path::PathBuf> {
        Some(std::path::PathBuf::from("/nonexistent/fake-chats-home"))
    }
    let reg = [history::row(elsewhere)];
    assert_eq!(crate::agents::record_kind_among(&reg, &src), None);
    let tz = crate::common::time::Tz::default();
    let at = found_at(history::KIND, &src);
    assert_eq!(
        fork_line_for(&reg, &at, None, None, &tz),
        fork_from_text("修一下夹具里的那条测试", None, None)
    );
}

/// ★ 认不出那一家（注册表里没有）⇒ 标题照「说不清」落，不退到注册序头一家去读（这一份照路径认得出也不读）。
#[test]
fn an_unknown_family_gives_the_untitled_line_not_the_first_registered_reading() {
    let dir = test_home::scratch("fork-line-unknown-family");
    let src = dir.join("s.jsonl");
    std::fs::write(&src, SAID).unwrap();
    let tz = crate::common::time::Tz::default();
    let at = found_at("no-such-family", &src);
    assert_eq!(
        fork_line_for(crate::agents::REGISTRY, &at, None, None, &tz),
        fork_from_text(
            &copy_core::copy_text("history.row.untitled", &[]),
            None,
            None
        )
    );
    assert_eq!(
        fork_line_for(
            crate::agents::REGISTRY,
            &at,
            Some("改过的名".into()),
            None,
            &tz
        ),
        fork_from_text("改过的名", None, None),
        "改过的名照样优先"
    );
}

#[test]
fn recent_dirs_are_newest_first_once_each_and_skip_the_hidden_one() {
    let items: Vec<(String, i64)> = vec![
        ("/home/x/a".into(), 10),
        ("/b".into(), 30),
        ("/home/x/a".into(), 40),
        ("".into(), 99),
        ("/hidden".into(), 100),
    ];
    // 此刻 ＝ 1970-01-01 00:01（UTC）：40 ms、30 ms 都在当天 ⇒ 时刻字只写 `HH:MM`。
    let clock = crate::common::time::TextClock::new(60, &crate::common::time::Tz::default());
    // 那台家目录 `/home/x` ⇒ 显示形由这里写好（`~/a`），两端照抄。
    let home = Some(std::path::Path::new("/home/x"));
    let got = recent_dirs(&items, &|c| c == "/hidden", &clock, home);
    assert_eq!(
        got,
        vec![
            RecentDir {
                cwd: "/home/x/a".into(),
                shown: "~/a".into(),
                last_text: "00:00".into(),
            },
            RecentDir {
                cwd: "/b".into(),
                shown: "/b".into(),
                last_text: "00:00".into(),
            }
        ]
    );
    let many: Vec<(String, i64)> = (0..20).map(|i| (format!("/d{i}"), i)).collect();
    let got = recent_dirs(&many, &|_| false, &clock, home);
    assert_eq!(got.len(), RECENT_MAX);
    assert_eq!(got[0].cwd, "/d19");
}

#[test]
fn only_the_families_whose_launcher_this_machine_finds_are_offered() {
    let all = crate::agents::launchable_kinds();
    assert!(all.len() > 1, "注册表里由我们起的不止一家");
    assert_eq!(launchable_here(&|_| true), all);
    assert!(launchable_here(&|_| false).is_empty());
    let first = all[0];
    let launcher = crate::agents::pick_kind(Some(first))
        .unwrap()
        .1
        .default_launcher;
    assert_eq!(launchable_here(&|l| l == launcher), vec![first]);
}

/// ★ 「这台能起」按起会话那个 shell 的 `PATH` 判（与足迹里「装没装」同一个查法）：
/// 那里找得到 ⇒ 能起；那里也没有 ⇒ 不能起；问不出那个 shell 的 `PATH` ⇒ 不藏（判不了不当成没装）。
#[test]
fn a_launcher_is_found_in_the_session_shell_path() {
    let d = std::env::temp_dir().join(format!("ccm-launcher-found-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let user_bin = d.join("user-bin");
    let sys_bin = d.join("sys-bin");
    std::fs::create_dir_all(&user_bin).unwrap();
    std::fs::create_dir_all(&sys_bin).unwrap();
    let exe = user_bin.join(if cfg!(windows) {
        "tool-x.exe"
    } else {
        "tool-x"
    });
    // 可执行的文件只经 `write_exe` 写（不 exec 它也一样：设可执行位只此一处）。
    #[cfg(unix)]
    test_home::write_exe(&exe, "x");
    #[cfg(not(unix))]
    std::fs::write(&exe, "x").unwrap();
    let joined = std::env::join_paths([&sys_bin, &user_bin]).unwrap();
    let login = joined.to_string_lossy().into_owned();
    let bare = sys_bin.display().to_string();
    let here = cfg!(windows);
    assert!(launcher_found_in("tool-x", Some(&login), here));
    assert!(!launcher_found_in("tool-x", Some(&bare), here));
    assert!(
        launcher_found_in("tool-x", None, here),
        "判不了被当成了没装"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 缺陷（10-10）：起新会话框在 Windows 上只认 `.exe`（npm 全局的 `.cmd` / `.ps1` 认不出）。
/// 它与足迹「装没装」问同一个函数（`platform::shell::find_session_command`）⇒ Windows 那一形下 `.ps1` 也算能起，unix 那一形不算。
#[test]
fn a_windows_launcher_counts_the_powershell_forms() {
    let d = std::env::temp_dir().join(format!("ccm-launcher-win-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("tool-z.ps1"), "x").unwrap();
    let path = d.display().to_string();
    assert!(
        launcher_found_in("tool-z", Some(&path), true),
        "Windows 那一形下 .ps1 没认出来"
    );
    assert!(
        !launcher_found_in("tool-z", Some(&path), false),
        "unix 那一形下认了带后缀的"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 起会话框里每一家带写好的名字，和那一家可选的模型 · 权限档（值 ＋ 写好的字）：值就是交回 `session-new` 的那一格，
/// 字由后端写（界面零拼）；没声明的那一家 ⇒ 两张表都空（不是 `null`：界面照空表不画那颗 chip）。
#[test]
fn each_agent_comes_with_its_name_and_its_models_and_modes_in_words() {
    let claude = agent_facts("claude", &|_| None);
    assert_eq!(claude.kind, "claude");
    assert_eq!(claude.text, "Claude Code");
    let t = |k: &str| copy_core::copy_text(k, &[]);
    let models: Vec<(&str, String)> = claude
        .models
        .iter()
        .map(|c| (c.value.as_str(), c.text.clone()))
        .collect();
    assert_eq!(
        models,
        vec![
            ("sonnet", t("beSessionNew.model.sonnet")),
            ("opus", t("beSessionNew.model.opus")),
            ("haiku", t("beSessionNew.model.haiku")),
            ("sonnet[1m]", t("beSessionNew.model.sonnetLong")),
            ("opusplan", t("beSessionNew.model.opusPlan")),
        ]
    );
    // 权限档的字与答批计划那一组同字（同一件事一个说法），「规划模式」是新字。
    let modes: Vec<(&str, String)> = claude
        .permission_modes
        .iter()
        .map(|c| (c.value.as_str(), c.text.clone()))
        .collect();
    assert_eq!(
        modes,
        vec![
            ("default", t("beAsk.choice.planManual")),
            ("acceptEdits", t("beAsk.choice.planEdits")),
            ("plan", t("beSessionNew.mode.plan")),
            ("auto", t("beAsk.choice.planAuto")),
        ]
    );
    // 每一个值都是 `session-new` 收的那一格：模型过全仓模型名判，权限档是那一家起会话认的档。
    for c in &claude.models {
        assert!(shell_quote_core::model_name_ok(&c.value), "{}", c.value);
    }
    let codex = agent_facts("codex", &|_| None);
    assert_eq!(codex.text, "Codex");
    // 没有静态模型表、清单也没读到（`listed` 答 `None`）⇒ 模型为空；权限档是它那两档可选的。
    assert!(codex.models.is_empty());
    let codex_modes: Vec<(&str, String)> = codex
        .permission_modes
        .iter()
        .map(|c| (c.value.as_str(), c.text.clone()))
        .collect();
    assert_eq!(
        codex_modes,
        vec![
            (":read-only", t("beSessionNew.mode.readOnly")),
            (":workspace", t("beSessionNew.mode.workspace")),
        ]
    );
}

/// ★ 换模型抽屉的第一项「默认」：回到那一家缺省模型的那个值 ＋ 写好的字；抽屉底那一句（换模型的副作用，那一家自己的行为）也由后端写。
/// 没声明的那一家 ⇒ 两格都 `null`（界面不画那一项、那一行）。
#[test]
fn each_agent_says_how_to_go_back_to_its_default_model_and_what_a_switch_also_changes() {
    let t = |k: &str| copy_core::copy_text(k, &[]);
    let claude = agent_facts("claude", &|_| None);
    let d = claude.model_default.expect("Claude 有「默认」那一项");
    assert_eq!(
        (d.value.as_str(), d.text),
        ("default", t("resumeSelect.option.defaultBare"))
    );
    assert!(
        claude.models.iter().all(|c| c.value != "default"),
        "「默认」不混进可选的模型里（起会话不选 ＝ 默认，不交这个值）"
    );
    assert_eq!(
        claude.model_note,
        Some(t("beSessionModel.note.savesDefault"))
    );
    let codex = agent_facts("codex", &|_| None);
    assert!(codex.model_default.is_none() && codex.model_note.is_none());
}

/// ★ 线上那一形：`agents` 每项 `{kind, text, models, modelDefault, modelNote, permissionModes}`（这台偏好里设的默认档起会话时后端自己套，不上线），`recent` 每项 `{cwd, shown, lastMs, lastText}`。
#[test]
fn the_new_session_facts_wire_names_its_cells() {
    let v = serde_json::to_value(agent_facts("claude", &|_| None)).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec![
            "kind",
            "modelDefault",
            "modelNote",
            "models",
            "permissionModes",
            "text"
        ]
    );
    assert_eq!(
        v["models"][0],
        serde_json::json!({"value": "sonnet", "text": copy_core::copy_text("beSessionNew.model.sonnet", &[])})
    );
    let clock = crate::common::time::TextClock::new(60, &crate::common::time::Tz::default());
    let home = Some(std::path::Path::new("/home/x"));
    let r =
        serde_json::to_value(&recent_dirs(&[("/home/x/a".into(), 1)], &|_| false, &clock, home)[0])
            .unwrap();
    assert_eq!(
        r,
        serde_json::json!({"cwd": "/home/x/a", "shown": "~/a", "lastText": "00:00"})
    );
}

fn of_record() -> ResumeOf {
    ResumeOf {
        agent: "claude".into(),
        cwd: "/w".into(),
        model: Some("claude-opus-4-5-20251101".into()),
        permission_mode: Some("acceptEdits".into()),
    }
}

fn pick(model: Option<&str>, mode: Option<&str>, end: u64) -> ResumeWith {
    ResumeWith {
        model: model.map(str::to_string),
        permission_mode: mode.map(str::to_string),
        end,
    }
}

/// ★ 记下 `opus` 且记录没长 ⇒ 恢复带 `opus`；记录追加一行 ⇒ 那一份作废、照记录；记下「默认」⇒ 不带模型；
/// 只记了权限档 ⇒ 模型照记录。
#[test]
fn a_kept_pick_wins_until_the_record_grows() {
    let d = std::env::temp_dir().join(format!("ccm-open-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let rec = d.join("s.jsonl");
    std::fs::write(&rec, "{\"i\":0}\n").unwrap();
    let len = std::fs::metadata(&rec).unwrap().len();

    let kept = kept_for_resume(Some(pick(Some("opus"), Some("plan"), len)), &rec);
    let r = with_kept(of_record(), kept);
    assert_eq!(r.model.as_deref(), Some("opus"));
    assert_eq!(r.permission_mode.as_deref(), Some("plan"));

    let r = with_kept(
        of_record(),
        kept_for_resume(Some(pick(Some("default"), None, len)), &rec),
    );
    assert_eq!(r.model, None, "默认那一项不带模型");
    assert_eq!(r.permission_mode.as_deref(), Some("acceptEdits"));

    let r = with_kept(
        of_record(),
        kept_for_resume(Some(pick(None, Some("plan"), len)), &rec),
    );
    assert_eq!(r.model.as_deref(), Some("claude-opus-4-5-20251101"));

    std::fs::write(&rec, "{\"i\":0}\n{\"i\":1}\n").unwrap();
    let grown = kept_for_resume(Some(pick(Some("opus"), Some("plan"), len)), &rec);
    assert_eq!(grown, None);
    let r = with_kept(of_record(), grown);
    assert_eq!(r.model.as_deref(), Some("claude-opus-4-5-20251101"));
    assert_eq!(r.permission_mode.as_deref(), Some("acceptEdits"));
    let _ = std::fs::remove_dir_all(&d);
}

/// 起会话框「放在哪」那几张：能托管 ⇒ 托管在前；有 tmux ⇒ tmux；终端窗口恒在（照 `Launch` 的序）。缺省勾哪一张同 `session-open` 不给 `run` 时落的那一形。
#[test]
fn the_places_a_new_session_can_go_list_managed_first_where_this_machine_hosts() {
    use open::Launch::*;
    assert_eq!(facts_hosts(true, true), vec![Managed, Tmux, Direct]);
    assert_eq!(facts_hosts(false, true), vec![Managed, Direct]);
    assert_eq!(facts_hosts(true, false), vec![Tmux, Direct]);
    assert_eq!(facts_hosts(false, false), vec![Direct]);
    assert_eq!(facts_run(None, true, true), Managed);
    assert_eq!(facts_run(Some(true), true, true), Tmux);
    assert_eq!(facts_run(None, true, false), Tmux);
}

/// ★ 入参组合不对的两种在本体里就交成这一条的码（`BadArgs`），不在 `run` 里照字面码再翻一道：
/// `forkOf` 不是 sid ⇒ `bad_args`；`at` 不随 `forkOf` 给 ⇒ `bad_args`。
#[test]
fn bad_facts_args_come_out_as_this_commands_code() {
    let tz = crate::common::time::Tz::default();
    let not_sid = OpenFactsReq {
        fork_of: Some("not a sid".into()),
        at: None,
    };
    assert!(matches!(
        facts(&not_sid, &tz),
        Err(OpenFactsErr::BadArgs(_))
    ));
    let lone_at = OpenFactsReq {
        fork_of: None,
        at: Some("11111111-1111-4111-8111-111111111111".into()),
    };
    match facts(&lone_at, &tz) {
        Err(e @ OpenFactsErr::BadArgs(_)) => {
            let s = crate::wire::typed::Codes::into_said(e);
            assert_eq!(s.code.as_deref(), Some("bad_args"));
        }
        other => panic!("该是 bad_args：{:?}", other.map(|_| ())),
    }
}
