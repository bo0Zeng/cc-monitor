//! 资产目录那一族（`assets-catalog` · `assets-catalog-merge` · `ext-note-set`）的回包是线上形：
//! 前两条壳读、`ext-note-set` 界面读。换形之前用旧代码跑出字节、钉成字面量；换形之后逐字节比
//! （经 `serde_json::Value` 那一跳，同帧面：键按字典序）。临时目录换成 `<D>`。没有重写开关：对不上就是线上形变了。

use serde_json::{json, Value};

/// 入参仍用 JSON 写：经 `typed::take` 解成入参类型（同帧面那一跳）。
fn take<R: serde::de::DeserializeOwned>(a: Value) -> R {
    crate::wire::typed::take(&a).unwrap()
}

/// 帧面那一跳的写法（键按字典序）。
fn wire(v: &impl serde::Serialize) -> String {
    serde_json::to_string(&serde_json::to_value(v).unwrap()).unwrap()
}

use super::asset_catalog::{Asset, Catalog, ExtKind, Note, Snapshot};

/// 线上 `catalog`（JSON）→ 各台快照：同 `assets-catalog-merge` 那一跳（解码器管形状，`machines_of` 判 id 与种类）。
fn machines_from_wire(
    v: &serde_json::Value,
) -> Result<
    std::collections::BTreeMap<String, crate::assets::asset_catalog::Snapshot>,
    crate::common::said::Said,
> {
    let cat: crate::assets::asset_catalog::CatalogIn = serde_json::from_value(v.clone())
        .map_err(|e| crate::common::said::Said::from(e.to_string()))?;
    crate::assets::asset_catalog::machines_of(cat.machines)
}

fn sample() -> Catalog {
    let mut me = Snapshot {
        label: "me@box".into(),
        gen: 2,
        seen_at: 1002,
        assets: vec![Asset {
            agent: None,
            kind: ExtKind::Skill,
            name: "a".into(),
            project: None,
            dir: Some("/s/a".into()),
            digest: "d-a".into(),
            summary: json!({"files": 1}),
            off: false,
        }],
        project_dirs: vec!["/p".into()],
        notes: Default::default(),
        shared_mcp: true,
        ccm: None,
    };
    me.notes.insert(
        "skill:a".into(),
        Note {
            text: "hi".into(),
            rev: 1,
        },
    );
    let r = Snapshot {
        label: "r@far".into(),
        gen: 5,
        seen_at: 1005,
        assets: vec![
            Asset {
                agent: None,
                kind: ExtKind::Skill,
                name: "a".into(),
                project: None,
                dir: None,
                digest: "d-a2".into(),
                summary: json!({}),
                off: false,
            },
            Asset {
                agent: None,
                kind: ExtKind::Mcp,
                name: "m".into(),
                project: Some("/p".into()),
                dir: Some("/p/.mcp.json".into()),
                digest: "d-m".into(),
                summary: json!({"command": "x"}),
                off: false,
            },
        ],
        project_dirs: vec![],
        notes: Default::default(),
        shared_mcp: false,
        ccm: None,
    };
    let mut c = super::asset_catalog::fresh("me".into());
    c.machines.insert("me".into(), me);
    c.machines.insert("r".into(), r);
    c
}

const CATALOG_WIRE: &str = r#"{"changed":true,"machines":[{"assets":[{"digest":"d-a","dir":"/s/a","kind":"skill","name":"a","summary":{"files":1}}],"gen":2,"id":"me","label":"me@box","notes":{"skill:a":{"rev":1,"text":"hi"}},"projectDirs":["/p"],"seenAt":1002,"sharedMcp":true},{"assets":[{"digest":"d-a2","kind":"skill","name":"a","summary":{}},{"digest":"d-m","dir":"/p/.mcp.json","kind":"mcp","name":"m","project":"/p","summary":{"command":"x"}}],"gen":5,"id":"r","label":"r@far","notes":{},"projectDirs":[],"seenAt":1005,"sharedMcp":false}],"path":"/x/assets-catalog.json","problems":["p1"],"rows":[{"from":[{"digest":"d-m","machine":"r","project":"/p","summary":{"command":"x"}}],"kind":"mcp","name":"m","state":"missing"},{"from":[{"digest":"d-a2","machine":"r","project":null,"summary":{}}],"kind":"skill","name":"a","state":"differs"}],"self":"me"}"#;

#[test]
fn the_catalog_reply_keeps_its_wire_bytes() {
    let got = super::asset_catalog::wire(
        &sample(),
        &["p1".to_string()],
        true,
        Some(std::path::Path::new("/x/assets-catalog.json")),
    );
    assert_eq!(wire(&got), CATALOG_WIRE);
}

/// `assets-catalog-merge` 收的 `catalog` 是另一台的整份应答：只读它的 `machines`，别的键（`rows` · `problems` …）照收；
/// `projectDirs` / `notes` / `sharedMcp` 缺或 `null` ⇒ 空。
#[test]
fn the_merge_reads_only_the_machines_of_another_reply() {
    let mut incoming: Value = serde_json::from_str(CATALOG_WIRE).unwrap();
    incoming["machines"][1]["projectDirs"] = Value::Null;
    incoming["machines"][1]["notes"] = Value::Null;
    incoming["machines"][1]
        .as_object_mut()
        .unwrap()
        .remove("sharedMcp");
    let got = machines_from_wire(&incoming).unwrap();
    assert_eq!(got, sample().machines);
}

/// 一台自己的整套（`ccm`）随目录线上来回不丢、线上叫 `ccm`；旧后端的快照不带这一格 ⇒ 线上不出、读回是空。
#[test]
fn a_machines_own_ccm_set_travels_with_the_catalog() {
    let own = super::asset_catalog::OwnSet {
        names: vec!["ccm".into(), "cc-bus".into()],
        digest: "d-set".into(),
    };
    let mut c = sample();
    c.machines.get_mut("r").unwrap().ccm = Some(own.clone());
    let w = serde_json::to_value(super::asset_catalog::wire(&c, &[], false, None)).unwrap();
    assert_eq!(
        w["machines"][1]["ccm"],
        json!({"names": ["ccm", "cc-bus"], "digest": "d-set"})
    );
    assert!(w["machines"][0].get("ccm").is_none(), "没有这一格就不出");
    let back = machines_from_wire(&w).unwrap();
    assert_eq!(back["r"].ccm, Some(own));
    assert_eq!(back["me"].ccm, None);
}

#[test]
fn ext_note_set_keeps_its_wire_bytes() {
    let write = |key: &str, text: &str| {
        let mut c = sample();
        super::asset_catalog::set_note(&mut c, key, text, 7);
        Ok(c)
    };
    let note = |a: Value| wire(&super::ext::answer_note(&take(a), &write).unwrap());
    assert_eq!(
        note(json!({"kind": "skill", "name": "a", "text": "  new  "})),
        r#"{"note":"new"}"#
    );
    assert_eq!(
        note(json!({"kind": "mcp", "name": "zz", "text": ""})),
        r#"{"note":null}"#
    );
}
