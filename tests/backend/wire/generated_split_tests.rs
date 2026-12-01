//! 生成物按功能分份：命令参考 `src/shared/ccm/<功能>.md` · 形状表 `cmd-wire/src/shapes/<功能>.rs` ·
//! 界面命令表 `src/frontend/ui/generated/<功能>/TypedCommands.ts`，每份只含它那个功能登的命令，各份两两不交、拼起来 == `commands_in(FEATURES)`。
//! 读盘上那几份（不是现算）：生成器分错了份、或有人在别的功能那份里手加一条，这里红。

use crate::stream::inbound::registry::FEATURES;
use std::collections::{BTreeMap, BTreeSet};

type Parts = BTreeMap<String, BTreeSet<String>>;

/// 一种分份：功能名 ⇒ 那一份的仓根相对路径。
struct Kind {
    what: &'static str,
    path: fn(&str) -> String,
    names: fn(&str) -> BTreeSet<String>,
}

/// 命令参考那一份里「## 命令」那一节的命令小节（`#### \`名\``；别的节里同样写法的是类型）。
fn doc_names(text: &str) -> BTreeSet<String> {
    let Some(at) = text.find("\n## 命令\n") else {
        return BTreeSet::new();
    };
    let rest = &text[at + 1..];
    let section = &rest[..rest[3..].find("\n## ").map_or(rest.len(), |e| e + 3)];
    headings(section)
}

/// 一段里全部 `#### \`名\`` 小节的名字。
fn headings(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("#### `"))
        .filter_map(|r| r.split('`').next())
        .map(str::to_string)
        .collect()
}

/// 形状表那一份里 `SHAPES` 的行（`    ("名", "指纹"),`）。
fn shape_names(text: &str) -> BTreeSet<String> {
    let Some(at) = text.find("pub const SHAPES") else {
        return BTreeSet::new();
    };
    let body = &text[at..text[at..].find("];").map_or(text.len(), |e| at + e)];
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("(\""))
        .filter_map(|r| r.split('"').next())
        .map(str::to_string)
        .collect()
}

/// 界面命令表那一份里 `TypedCommands` 的行（`  "名": { req: …`）。
fn ts_names(text: &str) -> BTreeSet<String> {
    let Some(at) = text.find("export interface TypedCommands") else {
        return BTreeSet::new();
    };
    let body = &text[at..text[at..].find("\n}").map_or(text.len(), |e| at + e)];
    body.lines()
        .filter_map(|l| l.strip_prefix("  \""))
        .filter(|l| l.contains("\": { req:"))
        .filter_map(|r| r.split('"').next())
        .map(str::to_string)
        .collect()
}

const KINDS: &[Kind] = &[
    Kind {
        what: "命令参考",
        path: |f| format!("src/shared/ccm/{f}.md"),
        names: doc_names,
    },
    Kind {
        what: "形状表",
        path: |f| format!("src/common/cmd-wire/src/shapes/{f}.rs"),
        names: shape_names,
    },
    Kind {
        what: "界面命令表",
        path: |f| format!("src/frontend/ui/generated/{f}/TypedCommands.ts"),
        names: ts_names,
    },
];

/// 各功能登的命令：功能名 ⇒ 命令名集合。
fn registered() -> Parts {
    FEATURES
        .iter()
        .map(|f| {
            (
                f.name.to_string(),
                f.commands.iter().map(|s| s.name.to_string()).collect(),
            )
        })
        .collect()
}

/// 一种分份照盘上读到的各份对登记的：不对的每一处一句。
fn verdict(what: &str, want: &Parts, got: &Parts) -> Vec<String> {
    let mut bad = Vec::new();
    for (f, w) in want {
        let g = got.get(f).cloned().unwrap_or_default();
        let extra: Vec<&String> = g.difference(w).collect();
        let lack: Vec<&String> = w.difference(&g).collect();
        if !extra.is_empty() {
            bad.push(format!(
                "{what} {f} 那份多了别的功能的（或没登的）命令：{extra:?}"
            ));
        }
        if !lack.is_empty() {
            bad.push(format!("{what} {f} 那份缺了它登的命令：{lack:?}"));
        }
    }
    for f in got.keys().filter(|f| !want.contains_key(*f)) {
        bad.push(format!("{what} 多了一份 {f}：不是登记处里的功能"));
    }
    let all: Vec<&String> = got.values().flatten().collect();
    let union: BTreeSet<&String> = all.iter().copied().collect();
    if union.len() != all.len() {
        bad.push(format!("{what} 有命令落在不止一份里"));
    }
    let registry: BTreeSet<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name.to_string())
            .collect();
    if union.into_iter().cloned().collect::<BTreeSet<String>>() != registry {
        bad.push(format!("{what} 各份的并 != commands_in(FEATURES)"));
    }
    bad
}

#[test]
fn every_generated_part_holds_its_own_features_commands_and_together_the_registry() {
    let root = guard_core::addr::repo_root();
    let want = registered();
    // 对照：登记处盘上每功能一份的 `registry/<f>.rs`（只拼的 `mod.rs` 不算；插件绑定在 `mod.rs` 里是私有的 `mod X;`，
    // 功能文件是 `pub(super) mod X;`，只数后一种），不写死个数。
    let mod_rs = guard_core::production_code(
        &std::fs::read_to_string(root.join("src/backend/stream/inbound/registry/mod.rs"))
            .expect("读 registry/mod.rs"),
    );
    let on_disk =
        guard_core::scan_tree!(&root.join("src/backend/stream/inbound/registry"), &["rs"])
            .into_iter()
            .filter_map(|(p, _)| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .filter(|f| {
                mod_rs
                    .lines()
                    .any(|l| l.trim() == format!("pub(super) mod {f};"))
            })
            .count();
    assert_eq!(want.len(), on_disk, "登记处的功能名没读全 —— 本条在空转");
    let mut bad = Vec::new();
    for k in KINDS {
        let got: Parts = want
            .keys()
            .filter_map(|f| {
                let p = (k.path)(f);
                std::fs::read_to_string(root.join(&p))
                    .ok()
                    .map(|t| (f.clone(), (k.names)(&t)))
            })
            .collect();
        bad.extend(verdict(k.what, &want, &got));
    }
    let top = std::fs::read_to_string(root.join("src/doc/IPC-COMMANDS.md")).unwrap_or_default();
    // 那一份的 `#### \`名\`` 也用来列帧里的类型：只看是不是命令名。
    let commands: BTreeSet<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name.to_string())
            .collect();
    let left: Vec<String> = headings(&top).intersection(&commands).cloned().collect();
    if !left.is_empty() {
        bad.push(format!(
            "IPC-COMMANDS.md 里还有 {} 个命令小节：命令只住功能那一份",
            left.len()
        ));
    }
    assert!(bad.is_empty(), "生成物分份不对：\n{}", bad.join("\n"));
}

/// 量具自检：少一份 · 多一份 · 一条放错份 · 一条两份都有，各红。
#[test]
fn the_split_verdict_catches_a_missing_extra_or_misplaced_part() {
    let want = registered();
    assert!(verdict("x", &want, &want).is_empty(), "照登记的就该过");
    let mut missing = want.clone();
    missing.remove("bus");
    assert!(!verdict("x", &want, &missing).is_empty(), "少一份");
    let mut extra = want.clone();
    extra.insert("nope".into(), BTreeSet::new());
    assert!(!verdict("x", &want, &extra).is_empty(), "多一份");
    let mut moved = want.clone();
    let one = moved["bus"].iter().next().unwrap().clone();
    moved.get_mut("bus").unwrap().remove(&one);
    moved.get_mut("plan").unwrap().insert(one.clone());
    assert!(!verdict("x", &want, &moved).is_empty(), "放错份");
    let mut twice = want.clone();
    twice.get_mut("plan").unwrap().insert(one);
    assert!(!verdict("x", &want, &twice).is_empty(), "两份都有");
}

/// 三种读法在样本上读得出命令名。
#[test]
fn the_three_readers_see_command_names() {
    assert_eq!(
        doc_names(
            "# x\n#### `t`\n## 命令\n\n#### `a-b`\n\n### `frame`\n#### `c`\n## 几条\n#### `T`\n"
        ),
        BTreeSet::from(["a-b".to_string(), "c".to_string()])
    );
    assert_eq!(
        shape_names("pub const SHAPES: &[(&str, &str)] = &[\n    (\"a\", \"1\"),\n];\npub const UNCANCELLABLE: &[&str] = &[\n    \"z\",\n];\n"),
        BTreeSet::from(["a".to_string()])
    );
    assert_eq!(
        ts_names("export interface TypedCommands {\n  \"a\": { req: X; reply: Y; code: \"bad_args\" };\n}\n\nexport interface RefusalData {\n  \"b\": { \"c\": D };\n}\n"),
        BTreeSet::from(["a".to_string()])
    );
}
