//! 「写：一趟，不重算」·「`stale` ⇒ 停、说清停在哪 / 前面写了哪几个，**不重读**」—— skill 装 / 卸的写那一半进了被写那台（MIG-3a）。
use super::*;
use crate::assets::mcp_sync::There;
use crate::control::sessions::launch::aliases::test_support::FilesHere;

/// 判据仍用 JSON 写入参：经 `typed::take` 解成入参类型（同帧面那一跳），回包序列化回 JSON 比。
fn via<R: serde::de::DeserializeOwned, T: serde::Serialize>(
    args: &Value,
    f: impl FnOnce(&R) -> Result<T, crate::common::said::Said>,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take::<R>(args)?;
    f(&req).map(|t| serde_json::to_value(t).unwrap())
}

fn answer_install(
    d: &dyn crate::common::door::Door,
    facts: &dyn crate::assets::mcp_sync::Facts,
    root: Option<&std::path::Path>,
    record: Record,
    args: &Value,
) -> Result<Value, crate::common::said::Said> {
    via(args, |r| {
        super::answer_install(
            d,
            facts,
            crate::assets::skill_install::Roots::here_with(root),
            record,
            r,
        )
    })
}

fn plan_with(
    facts: &dyn crate::assets::mcp_sync::Facts,
    root: Option<&std::path::Path>,
    args: &Value,
) -> Result<Value, crate::common::said::Said> {
    via(args, |r| {
        crate::assets::skill_install::answer_plan_with(
            facts,
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: root,
            },
            r,
        )
    })
}

/// 写句柄：家目录 ＝ 那份装记录上两级（`<家>/.cc-monitor/skill-installs.json`）。
fn own_at(file: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(
        file.parent()
            .and_then(std::path::Path::parent)
            .expect("两级"),
    )
}

struct NoFacts;
impl Facts for NoFacts {
    fn path(&self, _p: &str) -> There {
        There::Absent
    }
    fn command(&self, _name: &str) -> Option<bool> {
        None
    }
}

fn fixture(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mig3a-skill-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("skills")).unwrap();
    d
}

fn golden() -> Value {
    serde_json::from_str(include_str!("../../__fixtures__/skill-flow.golden.json")).unwrap()
}

fn sub(v: &Value, root: &str) -> Value {
    serde_json::from_str(&v.to_string().replace("<ROOT>", root)).unwrap()
}

/// 跨语言金样：装两个（一个新建、一个说了盖）→ 记进装记录 → 卸一个 == 金样。
/// 码集合 == 登记表那一条要命令表，住上层（`tests/backend/assets/on_upper_tests.rs`）。
#[test]
fn the_skill_flow_matches_the_cross_language_golden() {
    let g = golden();
    let base = fixture("golden");
    let root = base.join("skills");
    let ledger = base.join(relay_route_core::SKILL_LEDGER_REL);
    std::fs::create_dir_all(root.join("demo/lib")).unwrap();
    std::fs::write(root.join("demo/lib/a.txt"), "old a\n").unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own_at(&ledger),
            &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
            a,
        )
    };
    let plan = plan_with(
        &NoFacts,
        Some(&root),
        &json!({ "name": "demo", "source": g["source"] }),
    )
    .unwrap();
    let installed = answer_install(
        &FilesHere,
        &NoFacts,
        Some(&root),
        &record,
        &json!({ "name": "demo", "source": g["source"], "target": plan["target"], "take": g["take"], "overwrite": g["overwrite"] }),
    )
    .expect("装不上");
    let r = root.display().to_string();
    assert_eq!(installed, sub(&g["installReply"], &r));
    assert_eq!(
        std::fs::read_to_string(root.join("demo/lib/a.txt")).unwrap(),
        "new a\n"
    );
    let seen = crate::assets::skill_install::answer_uninstall_plan_at(
        &ledger,
        &json!({ "dir": root.join("demo").display().to_string() }),
    )
    .unwrap();
    let removed = answer_uninstall(
        &FilesHere,
        &ledger,
        &record,
        &json!({ "dir": root.join("demo").display().to_string(), "seen": seen["seen"], "take": g["uninstallTake"] }),
    )
    .expect("卸不掉");
    assert_eq!(removed, sub(&g["uninstallReply"], &r));
    assert!(!root.join("demo/SKILL.md").exists() && root.join("demo/lib/a.txt").exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// 装 · 卸的文件都写成了、装记录记不上 ⇒ 不回滚已写的，回包 `recordFailed` 带那一句（照记不上的原因写），界面照抄提醒。
#[test]
fn a_ledger_that_cannot_record_is_said_in_record_failed() {
    let g = golden();
    let base = fixture("record-failed");
    let root = base.join("skills");
    let ledger = base.join(relay_route_core::SKILL_LEDGER_REL);
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own_at(&ledger),
            &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
            a,
        )
    };
    let fail = crate::common::said::Said::from("记不上".to_string());
    let refuse = |_: &crate::control::machines::skill_ledger::RecordReq| Err(fail.clone());
    let install = |rec: Record| {
        let plan = plan_with(
            &NoFacts,
            Some(&root),
            &json!({ "name": "demo", "source": g["source"] }),
        )
        .unwrap();
        answer_install(
            &FilesHere,
            &NoFacts,
            Some(&root),
            rec,
            &json!({ "name": "demo", "source": g["source"], "target": plan["target"], "take": g["take"], "overwrite": g["overwrite"] }),
        )
        .expect("装不上")
    };
    let said = |key: &str| copy_text(key, &[("why", &fail.clone().into_note())]);
    let got = install(&record);
    assert_eq!(got["recordFailed"], Value::Null, "正控：记得上不说");
    let dir = root.join("demo").display().to_string();
    let seen =
        crate::assets::skill_install::answer_uninstall_plan_at(&ledger, &json!({ "dir": dir }))
            .unwrap();
    let removed = answer_uninstall(
        &FilesHere,
        &ledger,
        &refuse,
        &json!({ "dir": dir, "seen": seen["seen"], "take": g["uninstallTake"] }),
    )
    .expect("卸不掉");
    assert_eq!(
        removed["recordFailed"],
        json!(said("beSkillFlow.uninstall.dropFailed"))
    );
    // 从头装一回、记不上：写了的不回滚，那一句照记不上的原因写。
    let _ = std::fs::remove_dir_all(root.join("demo"));
    let got = install(&refuse);
    assert_eq!(
        got["recordFailed"],
        json!(said("beSkillFlow.install.recordFailed"))
    );
    assert!(root.join("demo/SKILL.md").exists(), "记不上把写了的回滚了");
    let _ = std::fs::remove_dir_all(&base);
}

/// 看过之后那一份变了 ⇒ `stale`、停在那一个，说清前面写了哪几个，不重读重算；写了的照记。
#[test]
fn a_file_changed_after_the_preview_stops_the_install_there() {
    let g = golden();
    let base = fixture("stale");
    let root = base.join("skills");
    let ledger = base.join(relay_route_core::SKILL_LEDGER_REL);
    std::fs::create_dir_all(root.join("demo/lib")).unwrap();
    std::fs::write(root.join("demo/lib/a.txt"), "changed since\n").unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own_at(&ledger),
            &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
            a,
        )
    };
    let failed = answer_install(
        &FilesHere,
        &NoFacts,
        Some(&root),
        &record,
        &json!({ "name": "demo", "source": g["source"], "target": [{ "path": "lib/a.txt", "text": "old a\n" }], "take": g["take"], "overwrite": g["overwrite"] }),
    )
    .expect_err("看过之后变了还写了");
    let (code, why) = (failed.code, failed.said);
    assert_eq!(code.as_deref(), Some("stale"));
    assert!(why.contains("SKILL.md"), "没说前面写了哪几个：{why}");
    assert_eq!(
        std::fs::read_to_string(root.join("demo/lib/a.txt")).unwrap(),
        "changed since\n"
    );
    let l = crate::control::machines::skill_ledger::load_at(&ledger).unwrap();
    assert_eq!(
        l.installs.values().next().map(|i| i.files.len()),
        Some(1),
        "写了的那一个没记：{l:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 装完之后那个文件被别处换成了来源这一份（记录里还是旧摘要）⇒ 再装一趟（只写新加的那个）之后，
/// 卸判定说它「原样」：与来源相同的那几个也按来源那一份记，不留旧摘要（A9-2）。
#[test]
fn a_file_already_equal_to_the_source_is_recorded_with_the_source_digest() {
    let base = fixture("same-refresh");
    let root = base.join("skills");
    let ledger = base.join(relay_route_core::SKILL_LEDGER_REL);
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own_at(&ledger),
            &crate::assets::skill_install::Roots::here_with(Some(&root)).finder(),
            a,
        )
    };
    std::fs::create_dir_all(root.join("demo")).unwrap();
    record(
        &crate::wire::typed::take(&json!({ "op": "add", "name": "demo", "files": {
            "SKILL.md": { "digest": crate::common::digest::fnv_digest("v1\n"), "created": true }
        } }))
        .unwrap(),
    )
    .expect("记 v1");
    std::fs::write(root.join("demo/SKILL.md"), "v2\n").unwrap();
    let source = json!([
        { "path": "SKILL.md", "text": "v2\n", "exec": false },
        { "path": "new.md", "text": "n\n", "exec": false },
    ]);
    let plan = plan_with(
        &NoFacts,
        Some(&root),
        &json!({ "name": "demo", "source": source }),
    )
    .unwrap();
    answer_install(
        &FilesHere,
        &NoFacts,
        Some(&root),
        &record,
        &json!({ "name": "demo", "source": source, "target": plan["target"], "take": ["new.md"], "overwrite": [] }),
    )
    .expect("装不上");
    let seen = crate::assets::skill_install::answer_uninstall_plan_at(
        &ledger,
        &json!({ "dir": root.join("demo").display().to_string() }),
    )
    .unwrap();
    let state = |p: &str| {
        seen["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == p)
            .map(|r| r["state"].clone())
    };
    assert_eq!(state("SKILL.md"), Some(json!("intact")), "{seen}");
    assert_eq!(state("new.md"), Some(json!("intact")), "{seen}");
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 装照请求里的家：指名第二家装到一个项目 ⇒ 写进第二家那一份、装记录记下的目录与 plan 答的 `dir` 同一个（第二家的）；
/// 不指名 ⇒ 默认那一家；记录的入参不指名那一形不写 `agent`。
#[test]
fn an_install_naming_the_second_family_lands_and_is_recorded_there() {
    let reg = crate::agents::fake::two_families();
    let roots = crate::assets::skill_install::Roots {
        registry: reg,
        user: None,
    };
    let base = fixture("two-families");
    let proj = base.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let ledger = base.join(relay_route_core::SKILL_LEDGER_REL);
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(&own_at(&ledger), &roots.finder(), a)
    };
    let p = proj.display().to_string();
    let source = json!([{ "path": "SKILL.md", "text": "hi\n" }]);
    let install = |agent: Option<&str>| {
        let mut a = json!({ "name": "demo", "source": source, "project": p });
        if let Some(k) = agent {
            a["agent"] = json!(k);
        }
        let plan = via(&a, |r| {
            crate::assets::skill_install::answer_plan_with(&NoFacts, roots, r)
        })
        .unwrap();
        a["target"] = plan["target"].clone();
        a["take"] = json!(["SKILL.md"]);
        let done = via(&a, |r| {
            super::answer_install(&FilesHere, &NoFacts, roots, &record, r)
        })
        .expect("装不上");
        (plan["dir"].clone(), done)
    };
    let second = crate::agents::fake::second_project_skills_root(&proj).join("demo");
    let first = crate::agents::fake::project_skills_root(&proj).join("demo");
    let (dir, done) = install(Some("fake2"));
    assert_eq!(
        (dir, done["dir"].clone(), done["recordFailed"].clone()),
        (
            json!(second.display().to_string()),
            json!(second.display().to_string()),
            Value::Null
        ),
        "指名第二家没装到第二家那一份"
    );
    assert!(
        second.join("SKILL.md").exists() && !first.exists(),
        "装到了默认那一家"
    );
    let recorded: Vec<String> = crate::control::machines::skill_ledger::load_at(&ledger)
        .unwrap()
        .installs
        .into_keys()
        .collect();
    assert_eq!(
        recorded,
        vec![second.display().to_string()],
        "装记录记下的不是第二家那一份"
    );
    let (dir, _) = install(None);
    assert_eq!(
        dir,
        json!(first.display().to_string()),
        "不指名不是默认那一家"
    );
    assert!(first.join("SKILL.md").exists());
    let plain = crate::control::machines::skill_ledger::RecordReq::Add {
        name: "demo".into(),
        files: Default::default(),
        project: None,
        agent: None,
    };
    assert!(
        serde_json::to_value(&plain).unwrap().get("agent").is_none(),
        "不指名也写出了 agent"
    );
    let _ = std::fs::remove_dir_all(&base);
}
