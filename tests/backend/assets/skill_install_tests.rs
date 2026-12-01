//! `skill_install.rs` 的判据：读得全、判得对、闸没被绕开、可疑项按写下的规则标。
//!
//! 守的要求：「目录自动同步，装要你点」「远端后端也能在远端装skill」「内容，原样拷过去并标出可疑项」；
//! 可疑项覆盖可执行文件 / 绝对路径 / 对面未必有的命令；差异四态，不同的要显式说盖。
//!
//! 买到：临时目录上真读真判 —— 四态逐行相等（原样走 AS1 的 `diff`）· 「不同没说盖 ⇒ 整趟拒」（原样走 AS1 的 `plan`）·
//! 装不过去的（来源读不出原文 / 这台那一份盖不了）勾了就拒 · 可疑项四种逐条相等、闭集两向相等 · 回传的 CAS 期望只含这一趟拷的路径。
//! 买不到：🔴 真 Windows（执行位借 `platform::fs::is_executable`，非 unix 恒 false）· 真远端（两台都是本机临时目录）。

use super::*;
use crate::assets::mcp_sync::There;

impl<'a> Roots<'a> {
    /// 判据用：生产那张注册表 ＋ 用户级根换成给定的那一个（临时目录）。各家资产的判据都从这里起。
    pub(crate) fn here_with(user: Option<&'a Path>) -> Roots<'a> {
        Roots {
            registry: crate::agents::REGISTRY,
            user,
        }
    }
}

/// 判据仍用 JSON 写入参：经 `typed::take` 解成入参类型（同帧面那一跳），回包序列化回 JSON 比。
fn via<R: serde::de::DeserializeOwned, T: serde::Serialize>(
    args: &Value,
    f: impl FnOnce(&R) -> Result<T, crate::common::said::Said>,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take::<R>(args)?;
    f(&req).map(|t| serde_json::to_value(t).unwrap())
}

fn answer_read_at(root: Option<&Path>, args: &Value) -> Result<Value, crate::common::said::Said> {
    via(args, |r| {
        super::answer_read_at(
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: root,
            },
            r,
        )
    })
}

fn answer_plan_with(
    facts: &dyn Facts,
    root: Option<&Path>,
    args: &Value,
) -> Result<Value, crate::common::said::Said> {
    via(args, |r| {
        super::answer_plan_with(
            facts,
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: root,
            },
            r,
        )
    })
}

fn suspects_of(text: Option<&str>, exec: bool, facts: &dyn Facts) -> Vec<Value> {
    super::suspects_of(text, exec, facts)
        .into_iter()
        .map(|s| serde_json::to_value(s).unwrap())
        .collect()
}

/// 写句柄：家目录 ＝ 那份装记录上两级（`<家>/.cc-monitor/skill-installs.json`）。
fn own_at(file: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(
        file.parent()
            .and_then(std::path::Path::parent)
            .expect("两级"),
    )
}

/// 替身事实：路径 → 事实，名字 → 找不找得到。
struct FakeFacts {
    paths: BTreeMap<String, There>,
    cmds: BTreeMap<String, Option<bool>>,
}

impl Facts for FakeFacts {
    fn path(&self, p: &str) -> There {
        *self.paths.get(p).unwrap_or(&There::Absent)
    }
    fn command(&self, name: &str) -> Option<bool> {
        *self.cmds.get(name).unwrap_or(&Some(true))
    }
}

fn no_facts() -> FakeFacts {
    FakeFacts {
        paths: BTreeMap::new(),
        cmds: BTreeMap::new(),
    }
}

fn write(root: &Path, rel: &str, body: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

#[test]
fn read_hands_over_every_file_with_its_text_or_a_reason() {
    let d = test_home::scratch("read");
    write(&d, "demo/SKILL.md", b"---\ndescription: x\n---\n");
    write(&d, "demo/scripts/run.sh", b"#!/bin/sh\necho hi\n");
    write(&d, "demo/bin/blob", &[0u8, 1, 2]);
    let v = answer_read_at(Some(&d), &json!({"name": "demo"})).expect("读");
    let got: Vec<(String, bool, Option<String>)> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap().to_string(),
                f["text"].is_string(),
                f["why"].as_str().map(str::to_string),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("SKILL.md".into(), true, None),
            (
                "bin/blob".into(),
                false,
                Some(copy_core::copy_static!("beSkillInstall.text.binary").into())
            ),
            ("scripts/run.sh".into(), true, None),
        ]
    );
    assert_eq!(v["dir"], json!(d.join("demo").display().to_string()));
    let e = answer_read_at(Some(&d), &json!({"name": "nope"})).expect_err("不存在的 skill");
    assert_eq!(e.code.as_deref(), Some("not_found"));
    for bad in ["", "../x", ".hidden", "a/b", "c:\\x"] {
        let e = answer_read_at(Some(&d), &json!({ "name": bad })).expect_err("坏名字被收下");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

fn src(files: &[(&str, Option<&str>, bool)]) -> Value {
    json!(files
        .iter()
        .map(|(p, t, x)| json!({"path": p, "text": t, "exec": x}))
        .collect::<Vec<_>>())
}

#[test]
fn the_four_states_and_the_consent_gate_are_as1s_own() {
    let d = test_home::scratch("plan");
    write(&d, "demo/same.md", b"same\n");
    write(&d, "demo/diff.md", b"theirs\n");
    write(&d, "demo/only-here.md", b"keep\n");
    let source = src(&[
        ("same.md", Some("same\n"), false),
        ("diff.md", Some("mine\n"), false),
        ("new.md", Some("new\n"), false),
    ]);
    let v = answer_plan_with(
        &no_facts(),
        Some(&d),
        &json!({"name": "demo", "source": source}),
    )
    .expect("看差异");
    let states: Vec<(String, String)> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["path"].as_str().unwrap().into(),
                r["state"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        states,
        vec![
            ("diff.md".to_string(), "differs".to_string()),
            ("new.md".into(), "new".into()),
            ("only-here.md".into(), "only-there".into()),
            ("same.md".into(), "same".into()),
        ]
    );
    assert_eq!(v["write"], Value::Null, "没给 take 不答写哪几个");
    assert_eq!(
        (v["base"].clone(), v["prefix"].clone()),
        (json!(d.display().to_string()), json!("demo")),
        "skill 根在 ⇒ 写落点就是它，前缀是名字"
    );
    // skill 根不在 ⇒ 落点退到上一层（配置根），前缀带上 skills 那一段
    let fresh = d.join("no-skills-yet");
    let w = answer_plan_with(
        &no_facts(),
        Some(&fresh),
        &json!({"name": "demo", "source": src(&[("a.md", Some("a"), false)])}),
    )
    .unwrap();
    assert_eq!(
        (w["base"].clone(), w["prefix"].clone()),
        (json!(d.display().to_string()), json!("no-skills-yet/demo"))
    );
    // CAS 期望：只回这一趟拷的那几个路径在这台上的原文
    assert_eq!(
        v["target"],
        json!([{"path": "diff.md", "text": "theirs\n"}, {"path": "same.md", "text": "same\n"}])
    );
    let ask = |take: Value, overwrite: Value| {
        answer_plan_with(
            &no_facts(),
            Some(&d),
            &json!({"name": "demo", "source": source, "take": take, "overwrite": overwrite}),
        )
    };
    let e = ask(json!(["diff.md", "new.md"]), Value::Null).expect_err("不同的没说盖");
    assert_eq!(e.code.as_deref(), Some("needs_consent"));
    let ok = ask(json!(["diff.md", "new.md", "same.md"]), json!(["diff.md"])).unwrap();
    assert_eq!(
        ok["write"],
        json!(["diff.md", "new.md"]),
        "same 不写、new 写、说了盖的 differs 写"
    );
    let e = ask(json!(["only-here.md"]), Value::Null).expect_err("只在这台的不是这一趟拷的");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let e = ask(json!(["new.md"]), json!(["diff.md"])).expect_err("说了盖却没勾");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn what_cannot_travel_as_text_cannot_be_taken() {
    let d = test_home::scratch("blocked");
    write(&d, "demo/blob", &[0u8, 9]);
    let source = src(&[("blob", Some("text now\n"), false), ("bin", None, false)]);
    let base = json!({"name": "demo", "source": source});
    let v = answer_plan_with(&no_facts(), Some(&d), &base).unwrap();
    let row = |p: &str| {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == p)
            .unwrap()
            .clone()
    };
    assert_eq!(
        row("blob")["blocked"],
        json!(copy_core::copy_static!("beSkillInstall.text.binary"))
    );
    assert_eq!(
        row("bin")["suspects"],
        json!([{"kind": "binary", "value": "", "there": null}])
    );
    let mut take_bin = base.clone();
    take_bin["take"] = json!(["bin"]);
    assert_eq!(
        answer_plan_with(&no_facts(), Some(&d), &take_bin)
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
    let mut take_blob = base.clone();
    take_blob["take"] = json!(["blob"]);
    take_blob["overwrite"] = json!(["blob"]);
    assert_eq!(
        answer_plan_with(&no_facts(), Some(&d), &take_blob)
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_file")
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// skill 可疑项的种类（线上名）：界面文案表按它逐键给字。
const SUSPECT_KINDS: &[&str] = &["abs-path", "binary", "command-missing", "executable"];

#[test]
fn suspects_follow_the_written_rules_and_the_closed_set_both_ways() {
    let facts = FakeFacts {
        paths: [
            ("/opt/tool".to_string(), There::Present),
            ("/home/me/data".to_string(), There::Absent),
            ("C:\\Tools\\x.exe".to_string(), There::Foreign),
        ]
        .into(),
        cmds: [
            ("python3".to_string(), Some(false)),
            ("node".to_string(), Some(true)),
        ]
        .into(),
    };
    let text = "#!/usr/bin/env python3\nrun('/opt/tool', \"/home/me/data\") # C:\\Tools\\x.exe.\n/opt/tool again\n";
    let got = suspects_of(Some(text), false, &facts);
    assert_eq!(
        got,
        vec![
            json!({"kind": "executable", "value": "", "there": null}),
            json!({"kind": "abs-path", "value": "/opt/tool", "there": "present"}),
            json!({"kind": "abs-path", "value": "/home/me/data", "there": "absent"}),
            json!({"kind": "abs-path", "value": "C:\\Tools\\x.exe", "there": "foreign"}),
            json!({"kind": "command-missing", "value": "python3", "there": "absent"}),
        ]
    );
    // 找得到的命令不标；`env` 启动器自己不标；`~/…` 不是绝对路径；解释器是绝对路径的那一形归 abs-path
    assert_eq!(
        suspects_of(Some("#!/usr/bin/env node\ncat ~/x\n"), false, &facts),
        vec![json!({"kind": "executable", "value": "", "there": null})]
    );
    assert_eq!(
        suspects_of(Some("#!/bin/bash\necho\n"), false, &facts),
        vec![
            json!({"kind": "executable", "value": "", "there": null}),
            json!({"kind": "abs-path", "value": "/bin/bash", "there": "absent"}),
        ]
    );
    assert_eq!(
        suspects_of(Some("plain\n"), true, &facts),
        vec![json!({"kind": "executable", "value": "", "there": null})]
    );
    assert_eq!(
        suspects_of(Some("plain\n"), false, &facts),
        Vec::<Value>::new()
    );
    // 闭集两向相等：上面几组夹具打出来的种类 == SUSPECT_KINDS
    let mut kinds: BTreeSet<String> = got
        .iter()
        .map(|s| s["kind"].as_str().unwrap().into())
        .collect();
    kinds.extend(
        suspects_of(None, false, &facts)
            .iter()
            .map(|s| s["kind"].as_str().unwrap().to_string()),
    );
    let closed: BTreeSet<String> = SUSPECT_KINDS.iter().map(|s| s.to_string()).collect();
    assert_eq!(kinds, closed);
    assert_eq!(
        shebang_command("#!/usr/bin/env -S deno run\n"),
        Some("deno".into())
    );
    assert_eq!(
        shebang_command("#!/bin/bash\n"),
        None,
        "解释器是绝对路径的那一形归 abs-path"
    );
}

#[test]
fn paths_in_the_source_are_fenced() {
    let d = test_home::scratch("fence");
    for bad in ["/etc/passwd", "../up", "a/../b", "a//b", "a\\b", "C:x", ""] {
        let e = answer_plan_with(
            &no_facts(),
            Some(&d),
            &json!({"name": "demo", "source": [{"path": bad, "text": "x", "exec": false}]}),
        )
        .expect_err("坏路径被收下");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad:?}");
    }
    assert!(valid_rel("scripts/run.sh") && valid_rel("SKILL.md"));
    let _ = std::fs::remove_dir_all(&d);
}

// ═══════════════════════ 记与卸 ═══════════════════════
//
// 守的要求：「装的时候记下写了哪些文件，卸只删这些（装完用户自己改过的先问）」；
// 记的是这台判过的那一份的摘要 ＋ 新旧；卸：逐文件四态 · 要问的两种 · 闸整趟拒。
// 买到：临时目录上真判 —— 装判定答的 `ledger` 恰是 `write` ∪ `same` 那几个（两向）、摘要 == 来源原文的、`created` == 四态里的 `new` ·
// 卸的四态逐行相等、闭集两向、`seen` 恰是能删的那几份的现有原文 · 闸（没点名 / 删不了 / 不在记录里 / 两张单子对不上）整趟拒 ·
// 装判定 → 记 → 卸判定一趟串起来（跨模块：装时算的摘要卸时认得）。
// 买不到：真 Windows（`symlink_metadata` / 链接那一形）· 真远端。

fn ledger_with(d: &Path, name: &str, files: Value) -> (PathBuf, String) {
    let file = d.join(relay_route_core::SKILL_LEDGER_REL);
    let root = d.join("skills");
    crate::control::machines::skill_ledger::record_at(
        &own_at(&file),
        &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
        &crate::wire::typed::take(&json!({"op": "add", "name": name, "files": files})).unwrap(),
    )
    .expect("记");
    (file, root.join(name).display().to_string())
}

fn dg(t: &str) -> String {
    crate::common::digest::fnv_digest(t)
}

#[test]
fn the_install_plan_hands_back_what_to_record_for_every_file_that_ends_up_as_the_source() {
    let d = test_home::scratch("ledger-plan");
    write(&d, "demo/diff.md", b"theirs\n");
    write(&d, "demo/same.md", b"same\n");
    let source = src(&[
        ("diff.md", Some("mine\n"), false),
        ("new.md", Some("new\n"), false),
        ("same.md", Some("same\n"), false),
    ]);
    let look = answer_plan_with(
        &no_facts(),
        Some(&d),
        &json!({"name": "demo", "source": source}),
    )
    .unwrap();
    assert_eq!(look["ledger"], Value::Null, "没给 take 不答要记什么");
    let v = answer_plan_with(
        &no_facts(),
        Some(&d),
        &json!({"name": "demo", "source": source, "take": ["diff.md", "new.md", "same.md"], "overwrite": ["diff.md"]}),
    )
    .unwrap();
    let keys: BTreeSet<String> = v["ledger"].as_object().unwrap().keys().cloned().collect();
    let write: BTreeSet<String> = v["write"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_string())
        .collect();
    let same: BTreeSet<String> = ["same.md".to_string()].into();
    assert_eq!(
        keys,
        write.union(&same).cloned().collect::<BTreeSet<String>>(),
        "要记的恰是真要写的那几个 ＋ 与来源相同的那几个（装完它们都是来源那一份）"
    );
    assert_eq!(
        v["ledger"],
        json!({
            "diff.md": {"digest": dg("mine\n"), "created": false},
            "new.md": {"digest": dg("new\n"), "created": true},
            "same.md": {"digest": dg("same\n"), "created": false},
        }),
        "摘要是来源那一份原文的；装之前就在的（盖掉的 · 相同的）⇒ created=false，新建的 ⇒ true"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 盘上摆出四态各一（外加「装之前就在」与「装完用户自己加的」各一），逐行相等。
fn uninstall_fixture(tag: &str) -> (PathBuf, PathBuf, String) {
    let d = test_home::scratch(tag);
    let (ledger, dir) = ledger_with(
        &d,
        "demo",
        json!({
            "intact.md": {"digest": dg("ours\n"), "created": true},
            "overwrote.md": {"digest": dg("ours too\n"), "created": false},
            "edited.md": {"digest": dg("ours\n"), "created": true},
            "gone.md": {"digest": dg("x"), "created": true},
            "blob": {"digest": dg("x"), "created": true},
            "sub/linked.md": {"digest": dg("ours\n"), "created": true},
        }),
    );
    write(&d, "skills/demo/intact.md", b"ours\n");
    write(&d, "skills/demo/overwrote.md", b"ours too\n");
    write(
        &d,
        "skills/demo/edited.md",
        b"ours, then the user typed here\n",
    );
    write(&d, "skills/demo/blob", &[0u8, 1, 2]);
    write(&d, "skills/demo/users-own.md", b"not from any install\n");
    // 装写进去的是一份文件，装完那个路径被换成了一个目录 ⇒ 不按原文删它。
    std::fs::create_dir_all(d.join("skills/demo/sub/linked.md")).unwrap();
    (d, ledger, dir)
}

#[test]
fn uninstall_judges_every_recorded_file_as_it_is_on_disk_now() {
    let (d, ledger, dir) = uninstall_fixture("uninst-judge");
    let v = answer_uninstall_plan_at(&ledger, &json!({"dir": dir})).expect("看");
    let rows: Vec<(String, String, bool, bool, bool)> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["path"].as_str().unwrap().into(),
                r["state"].as_str().unwrap().into(),
                r["created"].as_bool().unwrap(),
                r["deletable"].as_bool().unwrap(),
                r["ask"].as_bool().unwrap(),
            )
        })
        .collect();
    let row = |p: &str, s: &str, c: bool, del: bool, ask: bool| {
        (p.to_string(), s.to_string(), c, del, ask)
    };
    assert_eq!(
        rows,
        vec![
            row("blob", "unreadable", true, false, false),
            row("edited.md", "modified", true, true, true),
            row("gone.md", "gone", true, false, false),
            row("intact.md", "intact", true, true, false),
            row("overwrote.md", "intact", false, true, true),
            row("sub/linked.md", "unreadable", true, false, false),
        ],
        "只列记着的（用户自己加的 users-own.md 不在）；换了种类 / 非文本的不按原文删；改过的与装前就在的要问"
    );
    assert_eq!(
        v["seen"],
        json!([
            {"path": "edited.md", "text": "ours, then the user typed here\n"},
            {"path": "intact.md", "text": "ours\n"},
            {"path": "overwrote.md", "text": "ours too\n"},
        ]),
        "CAS 期望恰是能删的那几份的现有原文"
    );
    assert_eq!(
        (v["delete"].clone(), v["forget"].clone()),
        (Value::Null, Value::Null)
    );
    assert_eq!(v["name"], json!("demo"));
    // 闭集两向：夹具打出来的态 == UNINSTALL_STATES
    let got: BTreeSet<String> = rows.iter().map(|r| r.1.clone()).collect();
    let closed: BTreeSet<String> = UNINSTALL_STATES.iter().map(|s| s.to_string()).collect();
    assert_eq!(got, closed);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_uninstall_gate_refuses_the_whole_trip() {
    let (d, ledger, dir) = uninstall_fixture("uninst-gate");
    let ask = |take: Value, confirm: Value| {
        answer_uninstall_plan_at(
            &ledger,
            &json!({"dir": dir, "take": take, "confirm": confirm}),
        )
    };
    let code = |r: Answer| {
        cmd_wire::failed::Failed::code_or_fallback(r.expect_err("该拒的被放行").code.clone())
    };
    assert_eq!(
        code(ask(json!(["intact.md", "edited.md"]), Value::Null)),
        "needs_consent",
        "改过的没点名"
    );
    assert_eq!(
        code(ask(json!(["overwrote.md"]), Value::Null)),
        "needs_consent",
        "装之前就在的没点名"
    );
    assert_eq!(
        code(ask(json!(["gone.md"]), Value::Null)),
        "bad_args",
        "已经不在的删不了"
    );
    assert_eq!(
        code(ask(json!(["blob"]), Value::Null)),
        "bad_args",
        "读不出原文的删不了"
    );
    assert_eq!(
        code(ask(json!(["users-own.md"]), Value::Null)),
        "bad_args",
        "不在记录里的不是装写进去的"
    );
    assert_eq!(
        code(ask(json!(["intact.md"]), json!(["edited.md"]))),
        "bad_args",
        "点名了却没勾"
    );
    assert_eq!(
        code(answer_uninstall_plan_at(
            &ledger,
            &json!({"dir": dir, "confirm": ["edited.md"]})
        )),
        "bad_args",
        "给了 confirm 没给 take"
    );
    assert_eq!(
        code(answer_uninstall_plan_at(
            &ledger,
            &json!({"dir": "/nowhere"})
        )),
        "not_found"
    );
    let ok = ask(
        json!(["intact.md", "edited.md", "overwrote.md"]),
        json!(["edited.md", "overwrote.md"]),
    )
    .expect("点名了就放行");
    assert_eq!(
        ok["delete"],
        json!(["edited.md", "intact.md", "overwrote.md"])
    );
    assert_eq!(ok["forget"], json!(["gone.md"]), "已经不在的交回去摘掉");
    let ok = ask(json!([]), Value::Null).expect("什么都不删也是一趟");
    assert_eq!(
        (ok["delete"].clone(), ok["forget"].clone()),
        (json!([]), json!(["gone.md"]))
    );
    // 记录读不懂 ⇒ 说读不懂，不说「没装过」
    std::fs::write(&ledger, b"{broken").unwrap();
    assert_eq!(
        code(answer_uninstall_plan_at(&ledger, &json!({"dir": dir}))),
        "ledger_unreadable"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 一趟串起来：装判定答的 `ledger` 原样记下 → 盘上就是装写进去的那一份 → 卸判定说「原样」、`created` 与四态一致。
#[test]
fn what_the_install_plan_says_to_record_is_what_the_uninstall_plan_recognizes() {
    let d = test_home::scratch("roundtrip");
    let root = d.join("skills");
    write(&d, "skills/demo/old.md", b"before the install\n");
    let source = src(&[
        ("old.md", Some("from the source\n"), false),
        ("new.md", Some("brand new\n"), false),
    ]);
    let plan = answer_plan_with(
        &no_facts(),
        Some(&root),
        &json!({"name": "demo", "source": source, "take": ["old.md", "new.md"], "overwrite": ["old.md"]}),
    )
    .unwrap();
    // 替身「写」：照 write 把来源原文落盘（monitor 那一侧经 Door::put 做的事）
    write(&d, "skills/demo/old.md", b"from the source\n");
    write(&d, "skills/demo/new.md", b"brand new\n");
    let file = d.join(relay_route_core::SKILL_LEDGER_REL);
    crate::control::machines::skill_ledger::record_at(
        &own_at(&file),
        &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
        &crate::wire::typed::take(&json!({"op": "add", "name": "demo", "files": plan["ledger"]}))
            .unwrap(),
    )
    .unwrap();
    let v = answer_uninstall_plan_at(&file, &json!({"dir": plan["dir"]})).unwrap();
    assert_eq!(
        v["rows"],
        json!([
            {"path": "new.md", "state": "intact", "created": true, "deletable": true, "ask": false},
            {"path": "old.md", "state": "intact", "created": false, "deletable": true, "ask": true},
        ])
    );
    let _ = std::fs::remove_dir_all(&d);
}

// ───────────────────────── 照请求里的家取根（两个替身家） ─────────────────────────

// 两个替身家（`fake` · `fake2`，各有各的资产面）由替身那边给。
use crate::agents::fake::{second_project_skills_root as second_family_root, two_families};

/// ★ 第二家替身的资产面是它自己的：项目级 skill 根与默认那一家、与注册表里任何一家都不同名；用户级根说不出（不读真环境）。
/// 借了别家的布局 ⇒ 判据量的其实是那一家；用户级根照真环境现解 ⇒ 判据跟着跑它的那台机器变。
#[test]
fn the_second_family_has_its_own_asset_face() {
    let reg = two_families();
    let proj = Path::new("/p/demo");
    let second = skill_root_among(reg, Some("fake2"), Some(proj))
        .unwrap()
        .expect("第二家说不出项目级根");
    assert_ne!(second, crate::agents::fake::project_skills_root(proj));
    for a in crate::agents::REGISTRY {
        assert_ne!(
            crate::agents::skill_root_among(crate::agents::REGISTRY, a.kind, Some(proj)),
            Some(second.clone()),
            "第二家借了 {} 的项目级根",
            a.kind
        );
    }
    assert_eq!(
        skill_root_among(reg, Some("fake2"), None).unwrap(),
        None,
        "第二家的用户级根读了真环境"
    );
}

/// ★ 取 skill 根只此一处：请求指名第二家 ⇒ 第二家那一份；不指名 ⇒ 默认那一家；认不出的家 ⇒ `bad_args`（不退回默认那一家）；
/// 只一家声明资产面 ⇒ 不指名就是它。
#[test]
fn the_skill_root_is_the_requested_familys() {
    let reg = two_families();
    let proj = Path::new("/p/demo");
    assert_eq!(
        skill_root_among(reg, Some("fake2"), Some(proj)).unwrap(),
        Some(second_family_root(proj)),
        "指名第二家却落到了别处"
    );
    assert_eq!(
        skill_root_among(reg, None, Some(proj)).unwrap(),
        Some(crate::agents::fake::project_skills_root(proj)),
        "不指名不是默认那一家"
    );
    assert_eq!(
        skill_root_among(reg, Some("fake"), Some(proj)).unwrap(),
        skill_root_among(reg, None, Some(proj)).unwrap(),
        "指名默认那一家与不指名不同"
    );
    let e =
        skill_root_among(reg, Some("nope"), Some(proj)).expect_err("认不出的家退回了默认那一家");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    // 没有默认起的那一家 ⇒ 不指名说不出（不另找「恰一家」）；指名照旧是它。
    assert_eq!(
        skill_root_among(&reg[1..], None, Some(proj)).unwrap(),
        None,
        "没有默认那一家时不指名却落到了某一家"
    );
    assert_eq!(
        skill_root_among(&reg[1..], Some("fake2"), Some(proj)).unwrap(),
        Some(second_family_root(proj)),
        "只剩一家时指名它却不是它"
    );
    // 用户级：假 agent 没有用户级 skill 根 ⇒ 说不出（不猜）。
    assert_eq!(skill_root_among(reg, Some("fake"), None).unwrap(), None);
}

/// ★ 读 · 判照请求里的家：同一个项目里两家各有一份同名 skill，指名第二家 ⇒ 读到 · 判的是第二家那一份；不指名 ⇒ 默认那一家
/// （旧对端不带 `agent` 的帧照收）；不指名那一形发出去不多出 `agent`（对面拒多出来的键）。
#[test]
fn read_and_plan_follow_the_requested_family() {
    let reg = two_families();
    let proj = std::env::temp_dir().join(format!("skill-two-families-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&proj);
    let first = crate::agents::fake::project_skills_root(&proj).join("demo");
    let second = second_family_root(&proj).join("demo");
    for (d, t) in [(&first, "first\n"), (&second, "second\n")] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("SKILL.md"), t).unwrap();
    }
    let p = proj.display().to_string();
    let read = |args: Value| {
        via(&args, |r| {
            super::answer_read_at(
                Roots {
                    registry: reg,
                    user: None,
                },
                r,
            )
        })
        .unwrap()
    };
    let got = read(json!({ "name": "demo", "project": p, "agent": "fake2" }));
    assert_eq!(
        (got["dir"].clone(), got["files"][0]["text"].clone()),
        (json!(second.display().to_string()), json!("second\n")),
        "指名第二家读到的不是第二家那一份"
    );
    let got = read(json!({ "name": "demo", "project": p }));
    assert_eq!(
        (got["dir"].clone(), got["files"][0]["text"].clone()),
        (json!(first.display().to_string()), json!("first\n")),
        "不带 agent 读到的不是默认那一家"
    );
    let plan = |agent: Option<&str>| {
        let mut a = json!({ "name": "demo", "project": p, "source": [{ "path": "SKILL.md", "text": "second\n" }] });
        if let Some(k) = agent {
            a["agent"] = json!(k);
        }
        via(&a, |r| {
            super::answer_plan_with(
                &no_facts(),
                Roots {
                    registry: reg,
                    user: None,
                },
                r,
            )
        })
        .unwrap()
    };
    let v = plan(Some("fake2"));
    assert_eq!(
        (v["dir"].clone(), v["rows"][0]["state"].clone()),
        (json!(second.display().to_string()), json!("same")),
        "指名第二家判的不是第二家那一份"
    );
    let v = plan(None);
    assert_eq!(
        (v["dir"].clone(), v["rows"][0]["state"].clone()),
        (json!(first.display().to_string()), json!("differs"))
    );
    // 线上形：不指名 ⇒ 不写 `agent`。
    let read_req = SkillReadReq {
        name: "demo".into(),
        project: None,
        agent: None,
    };
    let plan_req = SkillPlanReq {
        name: "demo".into(),
        source: Vec::new(),
        project: None,
        take: None,
        overwrite: None,
        agent: None,
    };
    for v in [
        serde_json::to_value(&read_req).unwrap(),
        serde_json::to_value(&plan_req).unwrap(),
    ] {
        assert!(v.get("agent").is_none(), "不指名也写出了 agent：{v}");
    }
    let _ = std::fs::remove_dir_all(&proj);
}
