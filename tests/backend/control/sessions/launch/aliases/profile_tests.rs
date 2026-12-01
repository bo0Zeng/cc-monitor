//! 配置文件（`profiles.toml`）：每一段是一组 ccm 选项、可写「基于」另一段；继承链父 → 子合并，命令行当场给的最后盖。
//! 词与命令行同一张表、同一个解析器（`ccm_line/argv.rs`）。

use super::*;
use crate::ccm_line::argv::{flag, Parsed};

const BOOK: &str = r#"# 我的 ccm 配置（手写的注释要留住）
[cc]
cwd-if = [["~", "~/projects/notes"]]

[cct]
from = "cc"   # 在 cc 上加 tmux
ccm-tmux = true

[teamcct]
from = "cct"
account = "team"
"#;

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn resolved(book: &str, name: &str, args: &[&str]) -> Resolved {
    let b = parse_book(book);
    match resolve(&b, name, &v(args)) {
        Ok(r) => r,
        Err(e) => panic!("{name} 应当能用，却报：{e}"),
    }
}

fn opts_of(r: &Resolved) -> &crate::ccm_line::argv::Opts {
    match &r.parsed {
        Parsed::Opts(o) => o,
        Parsed::Early(e) => panic!("不该是立即结束的那一形：{e:?}"),
    }
}

fn refused(book: &str, name: &str) -> String {
    match resolve(&parse_book(book), name, &[]) {
        Ok(_) => panic!("{name} 应当被拒"),
        Err(e) => e,
    }
}

fn origin_of<'a>(r: &'a Resolved, f: &str) -> &'a str {
    r.origins
        .iter()
        .find(|o| o.flag == f)
        .map(|o| o.layer.as_str())
        .unwrap_or_else(|| panic!("合并结果里没有 {f}"))
}

#[test]
fn teamcct_is_the_dir_rule_of_cc_plus_the_tmux_of_cct_plus_its_own_account() {
    let r = resolved(BOOK, "teamcct", &[]);
    let o = opts_of(&r);
    assert_eq!(
        o.cwd_if,
        vec![("~".to_string(), "~/projects/notes".to_string())]
    );
    assert!(o.use_tmux, "cct 的 tmux 要传下来");
    assert_eq!(o.account, "team");
    assert!(o.passthru.is_empty());
    assert_eq!(origin_of(&r, flag::CWD_IF), "cc");
    assert_eq!(origin_of(&r, flag::TMUX), "cct");
    assert_eq!(origin_of(&r, flag::ACCOUNT), "teamcct");
}

#[test]
fn words_after_the_name_reach_claude_untouched_and_options_after_dashdash_win() {
    let r = resolved(
        BOOK,
        "teamcct",
        &["你好", "--model", "opus", "--", "--account", "x"],
    );
    let o = opts_of(&r);
    assert_eq!(o.passthru, v(&["你好", "--model", "opus"]));
    assert_eq!(o.account, "x", "命令行当场给的盖住配置");
    assert_eq!(origin_of(&r, flag::ACCOUNT), "", "空名 ＝ 命令行那一层");
    assert!(o.use_tmux);
}

#[test]
fn agent_words_in_the_file_go_first_parent_before_child_then_the_command_line() {
    let book = "[a]\nargs = [\"--model\", \"opus\"]\n[b]\nfrom = \"a\"\nargs = [\"--verbose\"]\n";
    let r = resolved(book, "b", &["hi"]);
    assert_eq!(
        opts_of(&r).passthru,
        v(&["--model", "opus", "--verbose", "hi"])
    );
}

#[test]
fn the_childs_dir_rules_are_tried_before_the_parents() {
    let book = "[a]\ncwd-if = [\"~\", \"/a\"]\n[b]\nfrom = \"a\"\ncwd-if = [[\"~\", \"/b\"], [\"/x\", \"/y\"]]\n";
    let r = resolved(book, "b", &[]);
    assert_eq!(
        opts_of(&r).cwd_if,
        vec![
            ("~".to_string(), "/b".to_string()),
            ("/x".to_string(), "/y".to_string()),
            ("~".to_string(), "/a".to_string()),
        ]
    );
}

#[test]
fn account_and_base_are_one_slot_so_the_child_replaces_the_parent() {
    let book = "[a]\nbase = true\n[b]\nfrom = \"a\"\naccount = \"z\"\n";
    let o = resolved(book, "b", &[]);
    let o = opts_of(&o);
    assert_eq!(o.account, "z");
    assert!(!o.use_base);
}

#[test]
fn a_cycle_is_refused_and_names_the_loop() {
    let e = refused("[a]\nfrom = \"b\"\n[b]\nfrom = \"a\"\n", "a");
    assert!(e.contains("a") && e.contains("b"), "{e}");
    assert_eq!(e, refused("[a]\nfrom = \"b\"\n[b]\nfrom = \"a\"\n", "a"));
    let me = refused("[a]\nfrom = \"a\"\n", "a");
    assert!(me.contains('a'), "{me}");
}

#[test]
fn a_missing_base_is_refused_at_its_line() {
    let b = parse_book("# x\n[x]\nfrom = \"nope\"\n");
    let e = resolve(&b, "x", &[]).unwrap_err();
    assert!(e.contains("nope"), "{e}");
    assert!(e.contains('3'), "要报到第 3 行：{e}");
}

#[test]
fn an_unknown_name_is_refused() {
    let e = refused(BOOK, "zzz");
    assert!(e.contains("zzz"), "{e}");
}

#[test]
fn a_word_ccm_does_not_know_is_reported_at_its_line() {
    let b = parse_book("[x]\naccount = \"b\"\nbogus = true\n");
    let p = b
        .problems
        .iter()
        .find(|p| p.message.contains("bogus"))
        .expect("bogus 要报出来");
    assert_eq!(p.line, Some(3));
    assert_eq!(p.profile.as_deref(), Some("x"));
    assert!(resolve(&b, "x", &[]).is_err(), "写错的那一段此刻不能用");
}

#[test]
fn a_switch_written_false_is_refused_not_silently_ignored() {
    let b = parse_book("[x]\nccm-tmux = false\n");
    assert_eq!(b.problems.len(), 1, "{:?}", b.problems);
    assert_eq!(b.problems[0].line, Some(2));
}

#[test]
fn a_value_the_parser_refuses_is_reported_at_its_line() {
    // `--tmux-size` 只认 `<宽>x<高>`：同一个解析器拒、报到那一行。
    let b = parse_book("[x]\nccm-tmux = true\n\ntmux-size = \"big\"\n");
    let e = resolve(&b, "x", &[]).unwrap_err();
    assert!(e.contains('4'), "{e}");
    let rel = parse_book("[x]\ncwd = \"rel/dir\"\n");
    assert_eq!(rel.problems.len(), 1, "目录要钉住：{:?}", rel.problems);
}

#[test]
fn a_toml_syntax_error_is_reported_at_its_line_and_blocks_every_profile() {
    let b = parse_book("[cc]\naccount = \"b\"\n[cct\n");
    assert!(b.profiles.is_empty());
    assert_eq!(b.problems.len(), 1);
    assert_eq!(b.problems[0].line, Some(3));
}

/// 写错的那一句只说「格式错误」；TOML 解析器的原话不上句子，另带（进复制详情）。
#[test]
fn a_toml_syntax_error_keeps_the_parser_words_out_of_the_sentence() {
    let b = parse_book("[cc]\naccount = \"b\"\n[cct\n");
    let p = &b.problems[0];
    assert_eq!(p.message, copy_text("beProfile.file.syntax", &[]));
    let raw = p.raw.as_deref().expect("解析器原话另带");
    assert!(
        !raw.trim().is_empty() && !p.message.contains(raw.trim()),
        "{p:?}"
    );
}

#[test]
fn a_broken_profile_does_not_block_an_unrelated_one() {
    let b = parse_book("[ok]\naccount = \"b\"\n[bad]\nbogus = 1\n[child]\nfrom = \"bad\"\n");
    assert!(resolve(&b, "ok", &[]).is_ok());
    assert!(resolve(&b, "bad", &[]).is_err());
    assert!(
        resolve(&b, "child", &[]).is_err(),
        "基于写错的那一段 ⇒ 也不能用"
    );
}

#[test]
fn profile_names_must_be_command_names_and_not_the_backend_itself() {
    for bad in ["[\"a b\"]\n", "[ccm]\n", "[cc-monitor-backend]\n"] {
        let b = parse_book(bad);
        assert_eq!(b.problems.len(), 1, "{bad:?} ⇒ {:?}", b.problems);
    }
}

/// 配置里的每一项就是一个 ccm 选项：键 ＝ `--` 后面那个词；除了「基于」（命令行上的 `@名`）与「交给 agent 的词」
/// （命令行上 `--` 左边那串），没有只在配置里有的项；ccm 能放在 `--` 右边的词，除了每次取值都不同的那几个，都能写进配置。
#[test]
fn the_file_speaks_exactly_the_command_lines_words() {
    use crate::ccm_line::argv::is_ccm_word;
    let per_call = [
        flag::NEW,
        flag::ATTACH,
        flag::CCM_PRINT,
        flag::CCM_HELP,
        flag::CCM_VERSION,
        flag::CCM_PROBE,
        flag::ACCOUNT_DIR,
        // 往 tmux 里那一趟交下去的（别名在那一趟的命令行里已经没有了）：写进配置没意义。
        flag::TAB_FROM,
        flag::CCM_ALIAS,
        flag::NO_ROTATION,
        // 后端渲的那一行 · 容器那一跳里说「这个号不钉」：写进配置就把别名点名的号也变成不钉了。
        flag::NO_PIN,
        // 列这台的托管终端：一次性的动作，不起会话。
        flag::HOSTS,
    ];
    let keys: Vec<&str> = PROFILE_FLAGS.iter().map(|f| key_of(f)).collect();
    for k in &keys {
        assert!(is_ccm_word(&format!("--{k}")), "配置里的 {k} 不是 ccm 的词");
    }
    let all = crate::ccm_line::argv::RIGHT_WORDS;
    let want: Vec<String> = all
        .iter()
        .filter(|w| !per_call.contains(*w))
        .map(|w| w.trim_start_matches("--").to_string())
        .collect();
    let mut have: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
    let mut want = want;
    have.sort();
    want.sort();
    assert_eq!(have, want, "两边词表要相等");
    assert!(!have.contains(&FROM_KEY.to_string()) && !have.contains(&ARGS_KEY.to_string()));
}

#[test]
fn the_command_line_form_and_the_file_form_say_the_same_thing() {
    let by_file = resolved(BOOK, "teamcct", &["你好"]);
    let by_cli = crate::ccm_line::argv::test_support::parse(&v(&[
        "你好",
        "--",
        "--cwd-if",
        "~",
        "~/projects/notes",
        "--ccm-tmux",
        "--account",
        "team",
        // 经别名起的那一发记着别名名字（命令行那一形照 `--ccm-alias` 说同一件事）。
        "--ccm-alias",
        "teamcct",
    ]))
    .unwrap();
    let (Parsed::Opts(a), Parsed::Opts(b)) = (&by_file.parsed, &by_cli) else {
        panic!()
    };
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

#[test]
fn editing_one_profile_keeps_the_hand_written_comments_and_the_other_profiles_bytes() {
    let mut f = edit_start(BOOK).unwrap();
    set_profile(
        &mut f,
        &ProfileEdit {
            name: "cct".into(),
            from: Some("cc".into()),
            agent: Vec::new(),
            ccm: v(&["--ccm-tmux", "--account", "z"]),
        },
    )
    .unwrap();
    let out = f.to_string();
    assert!(
        out.starts_with(
            "# 我的 ccm 配置（手写的注释要留住）\n[cc]\ncwd-if = [[\"~\", \"~/projects/notes\"]]\n"
        ),
        "{out}"
    );
    assert!(
        out.contains("from = \"cc\"   # 在 cc 上加 tmux"),
        "没动的那一项连同行尾注释原样：{out}"
    );
    assert!(out.contains("account = \"z\""), "{out}");
    assert!(
        out.contains("[teamcct]\nfrom = \"cct\"\naccount = \"team\"\n"),
        "{out}"
    );
    let back = parse_book(&out);
    assert!(back.problems.is_empty(), "{:?}", back.problems);
    assert_eq!(opts_of(&resolved(&out, "teamcct", &[])).account, "team");
}

#[test]
fn a_new_profile_is_appended_and_a_removed_one_is_gone() {
    let mut f = edit_start(BOOK).unwrap();
    set_profile(
        &mut f,
        &ProfileEdit {
            name: "workcc".into(),
            from: Some("cc".into()),
            agent: Vec::new(),
            ccm: v(&["--account", "work", "--cwd-if", "/a", "/b"]),
        },
    )
    .unwrap();
    remove_profile(&mut f, "teamcct");
    let out = f.to_string();
    let b = parse_book(&out);
    assert!(b.problems.is_empty(), "{:?}\n{out}", b.problems);
    assert!(b.find("teamcct").is_none());
    let r = resolved(&out, "workcc", &[]);
    let o = opts_of(&r);
    assert_eq!(o.account, "work");
    assert_eq!(
        o.cwd_if,
        vec![
            ("/a".to_string(), "/b".to_string()),
            ("~".to_string(), "~/projects/notes".to_string())
        ]
    );
}

#[test]
fn a_profile_reads_back_as_its_own_layer_in_command_line_words() {
    let b = parse_book(BOOK);
    let p = b.find("teamcct").unwrap();
    assert_eq!(p.from.as_deref(), Some("cct"));
    assert_eq!(p.ccm_words(), v(&["--account", "team"]));
    let cc = b.find("cc").unwrap();
    assert_eq!(cc.ccm_words(), v(&["--cwd-if", "~", "~/projects/notes"]));
}

// ═══════════════════════════════════════════════════════════════════════════
// 一组会话：`[set."名"]`（A3-2-1）
// ═══════════════════════════════════════════════════════════════════════════

const SETS: &str = r#"# 手写的注释
[dev]
ccm-tmux = true

[look]
account = "b"

[set."工具链开发"]
row = [
  { cwd = "~/work/cc-monitor", alias = "dev", n = 2 },
  { cwd = "~/work/pb", alias = "dev", n = 1, tab-group = "pb" },
  { cwd = "~/work/cc-bus", alias = "look", n = 1 },
]

[set."周报"]
row = [{ cwd = "/srv/notes", alias = "dev", n = 1 }]
"#;

fn set_problems(text: &str, name: &str) -> Vec<String> {
    let b = parse_book(text);
    let s = b
        .find_set(name)
        .unwrap_or_else(|| panic!("组「{name}」应当读得出来"));
    s.problems.iter().map(|p| p.message.clone()).collect()
}

#[test]
fn sets_read_back_with_their_rows_and_lines_and_are_not_profiles() {
    let b = parse_book(SETS);
    assert!(b.problems.is_empty(), "{:?}", b.problems);
    assert!(b.find("set").is_none(), "set 那一节不是一段别名");
    assert_eq!(
        b.profiles
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["dev", "look"]
    );
    assert_eq!(
        b.sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["工具链开发", "周报"]
    );
    let s = b.find_set("工具链开发").unwrap();
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(s.line, 8);
    let rows: Vec<(&str, &str, u8, Option<&str>, usize)> = s
        .rows
        .iter()
        .map(|r| {
            (
                r.cwd.as_str(),
                r.alias.as_str(),
                r.n,
                r.tab_group.as_deref(),
                r.line,
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("~/work/cc-monitor", "dev", 2, None, 10),
            ("~/work/pb", "dev", 1, Some("pb"), 11),
            ("~/work/cc-bus", "look", 1, None, 12),
        ]
    );
}

#[test]
fn set_is_reserved_and_cannot_name_an_alias() {
    assert!(name_ok("set").is_err());
    let e = apply_changes(
        Some(""),
        &[Change::Set(ProfileEdit {
            name: "set".into(),
            from: None,
            agent: Vec::new(),
            ccm: Vec::new(),
        })],
    );
    assert!(e.is_err(), "set 不能写成一段别名");
}

#[test]
fn a_broken_set_reports_its_line_and_blocks_neither_other_sets_nor_aliases() {
    let text = SETS.replace(
        r#"{ cwd = "~/work/pb", alias = "dev", n = 1, tab-group = "pb" }"#,
        r#"{ cwd = "~/work/pb", alias = "dev", n = 0 }"#,
    );
    let b = parse_book(&text);
    assert!(
        b.problems.is_empty(),
        "组写错不算别名写错：{:?}",
        b.problems
    );
    assert!(resolve(&b, "dev", &[]).is_ok());
    let s = b.find_set("工具链开发").unwrap();
    assert_eq!(s.problems.len(), 1, "{:?}", s.problems);
    assert_eq!(s.problems[0].line, Some(11));
    assert!(b.find_set("周报").unwrap().problems.is_empty());
}

#[test]
fn each_row_rule_is_checked() {
    let one = |row: &str| {
        let t = format!("[set.\"g\"]\nrow = [{row}]\n");
        set_problems(&t, "g")
    };
    let ok = r#"{ cwd = "~/a", alias = "dev", n = 1 }"#;
    assert!(one(ok).is_empty(), "{:?}", one(ok));
    // 个数 1–9。
    assert_eq!(one(r#"{ cwd = "~/a", alias = "dev", n = 10 }"#).len(), 1);
    // 目录要钉住。
    assert_eq!(one(r#"{ cwd = "work/a", alias = "dev", n = 1 }"#).len(), 1);
    // 别名要是能当命令名的名字。
    assert_eq!(one(r#"{ cwd = "~/a", alias = "a b", n = 1 }"#).len(), 1);
    // 不认的键。
    assert_eq!(
        one(r#"{ cwd = "~/a", alias = "dev", n = 1, size = 3 }"#).len(),
        1
    );
    // 缺一格。
    assert_eq!(one(r#"{ cwd = "~/a", n = 1 }"#).len(), 1);
    // 组名不能是空的。
    assert_eq!(
        one(r#"{ cwd = "~/a", alias = "dev", n = 1, tab-group = " " }"#).len(),
        1
    );
    // 同一目录 ＋ 同一别名只许一行。
    assert_eq!(
        one(r#"{ cwd = "~/a", alias = "dev", n = 1 }, { cwd = "~/a", alias = "dev", n = 2 }"#)
            .len(),
        1
    );
    // 同一别名不同目录可以。
    assert!(
        one(r#"{ cwd = "~/a", alias = "dev", n = 1 }, { cwd = "~/b", alias = "dev", n = 2 }"#)
            .is_empty()
    );
    // 每组合计 ≤ 12。
    assert_eq!(
        one(r#"{ cwd = "~/a", alias = "dev", n = 9 }, { cwd = "~/b", alias = "dev", n = 4 }"#)
            .len(),
        1
    );
    // 一行都没有。
    assert_eq!(one("").len(), 1);
}

#[test]
fn writing_a_set_keeps_the_other_bytes_and_reads_back_the_same() {
    let edit = SetEdit {
        name: "新组".into(),
        rows: vec![
            RowEdit {
                cwd: "~/work/ledger".into(),
                alias: "dev".into(),
                n: 3,
                tab_group: None,
            },
            RowEdit {
                cwd: "~/work/ledger".into(),
                alias: "look".into(),
                n: 1,
                tab_group: Some("看图".into()),
            },
        ],
    };
    let out = apply_changes(Some(SETS), &[Change::SetSet(edit.clone())]).unwrap();
    assert!(out.starts_with(SETS), "原有的一个字节不动：\n{out}");
    assert!(
        problems_after(&out).is_empty(),
        "{:?}",
        problems_after(&out)
    );
    let b = parse_book(&out);
    let s = b.find_set("新组").unwrap();
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(edit_of_set(s), edit);
    assert!(
        !out.contains("[set]"),
        "set 那一节不另起一个空段头：\n{out}"
    );
}

#[test]
fn rewriting_and_removing_a_set_touches_only_that_set() {
    let b = parse_book(SETS);
    let mut e = edit_of_set(b.find_set("工具链开发").unwrap());
    e.rows[0].n = 3;
    let out = apply_changes(Some(SETS), &[Change::SetSet(e)]).unwrap();
    let b2 = parse_book(&out);
    assert_eq!(b2.find_set("工具链开发").unwrap().rows[0].n, 3);
    assert!(out.starts_with("# 手写的注释\n[dev]"), "{out}");
    assert!(
        out.contains("[set.\"周报\"]\nrow = [{ cwd = \"/srv/notes\", alias = \"dev\", n = 1 }]"),
        "别的组一个字节不动：\n{out}"
    );

    let gone = apply_changes(Some(SETS), &[Change::RemoveSet("工具链开发".into())]).unwrap();
    let b3 = parse_book(&gone);
    assert!(b3.find_set("工具链开发").is_none());
    assert!(b3.find_set("周报").is_some());
    assert_eq!(b3.profiles.len(), 2);
}

#[test]
fn a_broken_set_is_refused_on_write() {
    let e = SetEdit {
        name: "g".into(),
        rows: vec![RowEdit {
            cwd: "~/a".into(),
            alias: "dev".into(),
            n: 0,
            tab_group: None,
        }],
    };
    let out = apply_changes(Some(SETS), &[Change::SetSet(e)]).unwrap();
    assert_eq!(problems_after(&out).len(), 1, "{:?}", problems_after(&out));
}

/// 托管入口那一段写 `hosted = true`；`labcch` 基于它只写号 ⇒ 托管 ＋ 那个号。
#[test]
fn a_hosted_profile_and_its_account_child_resolve_hosted() {
    let book = "[cch]\nhosted = true\n\n[labcch]\nfrom = \"cch\"\naccount = \"lab\"\n";
    assert!(opts_of(&resolved(book, "cch", &[])).hosted);
    let r = resolved(book, "labcch", &[]);
    let o = opts_of(&r);
    assert!(o.hosted, "cch 的托管要传下来");
    assert_eq!(o.account, "lab");
    assert_eq!(origin_of(&r, flag::HOSTED), "cch");
}

/// ccm 那一趟读配置文件：家说不出（空家）⇒ 照实拒（判只在 `platform::paths::under_home`），不拿根目录兜底去读
/// `/.cc-monitor/profiles.toml`；家名里有非 UTF-8 的字节（替身家）⇒ 照那个家原样读，不经字符串转一道读成另一个目录。
#[test]
fn reading_the_book_refuses_an_empty_home_and_reads_an_odd_home_as_it_is() {
    let said = read_at(std::path::Path::new("")).expect_err("空家拿根目录兜底去读了");
    assert_eq!(
        said,
        crate::platform::paths::under_home(None, relay_route_core::PROFILES_REL).unwrap_err()
    );
    assert_eq!(path_in(""), Err(said), "两处拒的不是同一句");
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let home = test_home::scratch("profbytes").join(std::ffi::OsStr::from_bytes(b"h\xffome"));
        let file = path_in(&home).unwrap();
        assert!(file.starts_with(&home), "非 UTF-8 的家拼偏了：{file:?}");
        std::fs::create_dir_all(file.parent().unwrap()).expect("建目录");
        std::fs::write(&file, BOOK).expect("写配置");
        let book = read_at(&home).expect("读得出");
        assert!(book.find("teamcct").is_some(), "非 UTF-8 的家读偏了");
    }
}
