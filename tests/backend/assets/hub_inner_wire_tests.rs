//! 枢纽问的那 9 条内层命令（`HUB_INNER`）是两台后端之间的线上形：远端那台可能是更旧或更新的版本，回包字节换形前后不许变。
//!
//! 换形之前用旧代码跑出来，钉成字面量；换形之后逐字节比（经 `serde_json::Value` 那一跳，同帧面）。临时目录换成 `<D>`。
//! 换形之后入参照旧用 JSON 写、经 `typed::take` 解成入参类型（同帧面那一跳）。

use crate::assets::mcp_sync::{Facts, There};
use crate::control::sessions::launch::aliases::test_support::FilesHere;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 判据仍用 JSON 写入参：经 `typed::take` 解成入参类型（同帧面那一跳），回包序列化回 JSON 比。
fn via<R: serde::de::DeserializeOwned, T: serde::Serialize>(
    args: &Value,
    f: impl FnOnce(&R) -> Result<T, crate::common::said::Said>,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take::<R>(args)?;
    f(&req).map(|t| serde_json::to_value(t).unwrap())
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

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hub-inner-wire-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

/// 帧面那一跳的写法（键按字典序），临时目录换成 `<D>`。
fn wire(v: &impl serde::Serialize, d: &Path) -> String {
    serde_json::to_string(&serde_json::to_value(v).unwrap())
        .unwrap()
        .replace(&d.display().to_string(), "<D>")
}

/// 钉住的那一份（没有重写开关：换形之后对不上就是线上形变了）。
fn pin(name: &str, got: String, want: &str) {
    assert_eq!(got, want, "{name}");
}

fn put(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn ok_record(
    _: &crate::control::machines::skill_ledger::RecordReq,
) -> Result<crate::control::machines::skill_ledger::RecordReply, crate::common::said::Said> {
    Ok(crate::control::machines::skill_ledger::RecordReply {
        changed: true,
        remaining: 1,
        ..Default::default()
    })
}

/// skill 三条：来源读 · 被写那台判 · 写。
#[test]
fn the_skill_trio_keeps_its_wire_bytes() {
    let d = dir("skill");
    let src = d.join("src");
    let dst = d.join("dst");
    put(
        &src,
        "demo/SKILL.md",
        "---\nname: demo\n---\nrun /opt/tool\n",
    );
    put(&src, "demo/bin/x.sh", "#!/usr/bin/env zz-missing\n");
    put(&dst, "demo/SKILL.md", "old\n");
    let read = via(&json!({ "name": "demo" }), |r| {
        crate::assets::skill_install::answer_read_at(
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: Some(&src),
            },
            r,
        )
    })
    .unwrap();
    pin("READ", wire(&read, &d), READ);
    let source: Vec<Value> = read["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| json!({ "path": f["path"], "text": f["text"], "exec": f["exec"] }))
        .collect();
    let look = json!({ "name": "demo", "source": source, "project": null });
    let plan = via(&look, |r| {
        crate::assets::skill_install::answer_plan_with(
            &NoFacts,
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: Some(&dst),
            },
            r,
        )
    })
    .unwrap();
    pin("PLAN", wire(&plan, &d), PLAN);
    let mut take = look.clone();
    take["take"] = json!(["SKILL.md", "bin/x.sh"]);
    take["overwrite"] = json!(["SKILL.md"]);
    let taken = via(&take, |r| {
        crate::assets::skill_install::answer_plan_with(
            &NoFacts,
            crate::assets::skill_install::Roots {
                registry: crate::agents::REGISTRY,
                user: Some(&dst),
            },
            r,
        )
    })
    .unwrap();
    pin("PLAN_TAKEN", wire(&taken, &d), PLAN_TAKEN);
    let mut apply = take.clone();
    apply["target"] = plan["target"].clone();
    let done = via(&apply, |r| {
        crate::assets::skill_flow::answer_install(
            &FilesHere,
            &NoFacts,
            crate::assets::skill_install::Roots::here_with(Some(&dst)),
            &ok_record,
            r,
        )
    })
    .unwrap();
    pin("APPLY", wire(&done, &d), APPLY);
    let again = via(&apply, |r| {
        crate::assets::skill_flow::answer_install(
            &FilesHere,
            &NoFacts,
            crate::assets::skill_install::Roots::here_with(Some(&dst)),
            &ok_record,
            r,
        )
    });
    pin(
        "APPLY_AGAIN",
        wire(&again.map_err(|f| f.code), &d),
        APPLY_AGAIN,
    );
}

/// MCP 三条：来源交空位 · 被写那台看 · 写。
#[test]
fn the_mcp_trio_keeps_its_wire_bytes() {
    let d = dir("mcp");
    let (src, dst) = (d.join("src"), d.join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(
        src.join(".mcp.json"),
        json!({ "mcpServers": { "s": { "command": "/opt/srv", "env": { "K": "secret" } } } })
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        dst.join(".mcp.json"),
        json!({ "mcpServers": { "s": { "command": "old", "env": { "K": "kept" } } } }).to_string(),
    )
    .unwrap();
    let at = |p: &Path| json!({ "level": "project", "dir": p.display().to_string() });
    let source = via(&json!({ "name": "s", "at": at(&src) }), |r| {
        crate::assets::mcp_sync_flow::answer_source(&FilesHere, None, r)
    })
    .unwrap();
    pin("SOURCE", wire(&source, &d), SOURCE);
    let pre = via(
        &json!({ "name": "s", "at": at(&dst), "def": source["def"] }),
        |r| crate::assets::mcp_sync_flow::answer_preview(&FilesHere, &NoFacts, r),
    )
    .unwrap();
    pin("PREVIEW", wire(&pre, &d), PREVIEW);
    let apply = json!({ "name": "s", "at": at(&dst), "def": source["def"], "fill": null, "target": pre["target"] });
    let done = via(&apply, |r| {
        crate::assets::mcp_sync_flow::answer_apply(&FilesHere, &ok_record, r)
    })
    .unwrap();
    pin("MCP_APPLY", wire(&done, &d), MCP_APPLY);
    let none = via(
        &json!({ "name": "s", "at": at(&d.join("none")), "def": source["def"] }),
        |r| crate::assets::mcp_sync_flow::answer_preview(&FilesHere, &NoFacts, r),
    );
    pin(
        "PREVIEW_ABSENT",
        wire(&none.map_err(|f| f.code), &d),
        PREVIEW_ABSENT,
    );
}

/// 装整套 ccm skill 那两条：看一眼 · 装（空目录 ⇒ 全写；再装一次 ⇒ 一个字节不写）。
#[test]
fn the_ccm_skill_pair_keeps_its_wire_bytes() {
    let d = dir("ccm-skill");
    let skills = d.join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    let set = crate::control::machines::ccm_skill::set().unwrap();
    let digest = crate::control::machines::ccm_skill::embedded_digest(&set);
    let st =
        serde_json::to_value(crate::control::machines::ccm_skill::state_at(&set, &skills)).unwrap();
    let files = serde_json::to_string(&st["writes"]).unwrap();
    assert!(st["writes"].as_array().unwrap().len() > 3, "空目录该全写");
    assert_eq!(
        wire(&st, &d).replace(&digest, "<V>"),
        format!(
            r#"{{"dest":"<D>/skills","existing":[],"retired":[],"version":"<V>","writes":{files}}}"#
        )
    );
    let first =
        crate::control::machines::ccm_skill::install_at(&FilesHere, &set, &skills, &ok_record)
            .unwrap();
    assert_eq!(
        wire(&first, &d),
        format!(
            r#"{{"backups":[],"dest":"<D>/skills","recordFailed":null,"retired":[],"written":{files}}}"#
        )
    );
    let again =
        crate::control::machines::ccm_skill::install_at(&FilesHere, &set, &skills, &ok_record)
            .unwrap();
    assert_eq!(
        wire(&again, &d),
        r#"{"backups":[],"dest":"<D>/skills","recordFailed":null,"retired":[],"written":[]}"#
    );
    let st2 = crate::control::machines::ccm_skill::state_at(&set, &skills);
    assert_eq!(
        wire(&st2, &d).replace(&digest, "<V>"),
        r#"{"dest":"<D>/skills","existing":[],"retired":[],"version":"<V>","writes":[]}"#
    );
}

/// 装插件那一条：入参只收 `name`（＋可缺的 `agent`），多一格 ⇒ 拒；回包是装完那一份（照替身家那一行跑、替身跑法）。
#[test]
fn the_plugin_install_keeps_its_wire_bytes() {
    let req: crate::assets::hub_wire::PluginInstallReq =
        crate::wire::typed::take(&json!({ "name": "shelf/widget" })).unwrap();
    assert_eq!(
        serde_json::to_string(&req).unwrap(),
        r#"{"name":"shelf/widget"}"#
    );
    assert!(
        crate::wire::typed::take::<crate::assets::hub_wire::PluginInstallReq>(
            &json!({ "name": "widget", "extra": 1 })
        )
        .is_err()
    );
    let run =
        |argv: &[String]| -> Result<crate::assets::plugin_exec::Ran, crate::platform::child::ChildFail> {
            Ok(crate::assets::plugin_exec::Ran {
                code: Some(0),
                stdout: if argv.last().map(String::as_str) == Some("roster") {
                    "shelf/widget 1 on\n".into()
                } else {
                    String::new()
                },
                stderr: String::new(),
            })
        };
    let done = crate::assets::plugin_exec::install(
        crate::agents::fake::two_families(),
        req.agent.as_ref(),
        &req.name,
        &run,
    )
    .unwrap();
    pin(
        "plugin-install",
        serde_json::to_string(&serde_json::to_value(done).unwrap()).unwrap(),
        r#"{"changed":["shelf/widget"],"note":null,"path":"fakeagent gadget fit shelf/widget"}"#,
    );
}

const READ: &str = r##"{"dir":"<D>/src/demo","files":[{"bytes":33,"exec":false,"path":"SKILL.md","text":"---\nname: demo\n---\nrun /opt/tool\n","why":null},{"bytes":26,"exec":false,"path":"bin/x.sh","text":"#!/usr/bin/env zz-missing\n","why":null}],"root":"<D>/src","skipped":[]}"##;
const PLAN: &str = r##"{"base":"<D>/dst","dir":"<D>/dst/demo","ledger":null,"prefix":"demo","root":"<D>/dst","rows":[{"blocked":null,"path":"SKILL.md","state":"differs","suspects":[{"kind":"abs-path","there":"absent","value":"/opt/tool"}]},{"blocked":null,"path":"bin/x.sh","state":"new","suspects":[{"kind":"executable","there":null,"value":""},{"kind":"command-missing","there":"unknown","value":"zz-missing"}]}],"target":[{"path":"SKILL.md","text":"old\n"}],"write":null}"##;
const PLAN_TAKEN: &str = r##"{"base":"<D>/dst","dir":"<D>/dst/demo","ledger":{"SKILL.md":{"created":false,"digest":"dbc4aebaf709b4f8"},"bin/x.sh":{"created":true,"digest":"6243239a06fb14f1"}},"prefix":"demo","root":"<D>/dst","rows":[{"blocked":null,"path":"SKILL.md","state":"differs","suspects":[{"kind":"abs-path","there":"absent","value":"/opt/tool"}]},{"blocked":null,"path":"bin/x.sh","state":"new","suspects":[{"kind":"executable","there":null,"value":""},{"kind":"command-missing","there":"unknown","value":"zz-missing"}]}],"target":[{"path":"SKILL.md","text":"old\n"}],"write":["SKILL.md","bin/x.sh"]}"##;
const APPLY: &str = r##"{"chmodFailed":[],"dir":"<D>/dst/demo","recordFailed":null,"written":["SKILL.md","bin/x.sh"]}"##;
const SOURCE: &str = r##"{"def":{"command":"/opt/srv","env":{"K":null}},"path":"<D>/src/.mcp.json","slots":[{"field":"env","key":"K"}],"token":"ebd76e0d40fd9fff"}"##;
const PREVIEW: &str = r##"{"def":{"command":"/opt/srv","env":{"K":null}},"path":"<D>/dst/.mcp.json","slots":[{"field":"env","kept":true,"key":"K"}],"state":"differs","suspects":[{"field":"command","kind":"abs-path","there":"absent","value":"/opt/srv"}],"target":"747331d9f357d2f9"}"##;
const MCP_APPLY: &str = r##"{"path":"<D>/dst/.mcp.json","recordFailed":null,"written":true}"##;
const PREVIEW_ABSENT: &str = r##"{"Err":"refused"}"##;
const APPLY_AGAIN: &str =
    r##"{"Ok":{"chmodFailed":[],"dir":"<D>/dst/demo","recordFailed":null,"written":[]}}"##;
