//! `asset_catalog.rs` 的判据。
//!
//! 守的要求：「本机后端在本机看见一个skill并记录下来, 就会和远端后端同步」
//! ＋「目录自动同步，装要你点」· 没有主机器 · 后端自有状态住 `~/.cc-monitor/`、只有后端写。
//!
//! # 买到的
//!
//! - 合并规则逐格相等：同一台取 `gen` 大的整份 · 自己那一格不收 · 幂等 · 与到达顺序无关。
//! - 「这台缺什么」三态逐行相等（`missing` / `differs` / `same`，按种类 ＋ 名字）。
//! - MCP 的密钥值**零命中**于目录（正控：同一串在原文的规范写法里数得出 1），而摘要看得见它（只差密钥值 ⇒ 摘要不同）。
//! - 真变了才 `gen + 1`、才落盘；id 生一次就不变；读不懂 / 更新的格式 ⇒ 不覆盖（逐字节比对）。
//! - 目录文件名在 `src/` 全部生产代码里恰好一个家（两向相等 ＋ 正控）。
//!
//! # 买不到的
//!
//! - 两个后端**进程**同时写：读—改—写整段在目录的跨进程锁里（`platform/lock.rs`）⇒ 不再「后写的整份盖掉先写的」。
//!   本族的锁判据是两个线程各开一次描述（`flock` 锁在打开文件描述上，与两个进程同一种互斥），没有真起第二个进程。
//! - 🔴 真 Windows：`USERPROFILE` 与 `COMPUTERNAME` 那一支没在 Windows 上跑过。

use super::*;

/// 目录文件名：字面量只住契约 crate，这里照它现算。
const FILE_NAME: &str = relay_route_core::file_name_of(relay_route_core::ASSET_CATALOG_REL);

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

/// 写句柄：家目录 ＝ 那份目录文件上两级（`<家>/.cc-monitor/assets-catalog.json`）。
fn own_at(file: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(
        file.parent()
            .and_then(std::path::Path::parent)
            .expect("两级"),
    )
}

fn snap(gen: u64, names: &[&str]) -> Snapshot {
    Snapshot {
        label: format!("m@{gen}"),
        gen,
        seen_at: 1000 + gen,
        assets: names
            .iter()
            .map(|n| Asset {
                agent: None,
                kind: ExtKind::Skill,
                name: (*n).into(),
                project: None,
                dir: None,
                digest: format!("d-{n}"),
                summary: json!({}),
                off: false,
            })
            .collect(),
        project_dirs: vec![],
        notes: Default::default(),
        shared_mcp: false,
        ccm: None,
    }
}

fn cat_with(self_id: &str, machines: &[(&str, Snapshot)]) -> Catalog {
    let mut c = fresh(self_id.into());
    for (id, s) in machines {
        c.machines.insert((*id).into(), s.clone());
    }
    c
}

#[test]
fn merge_takes_the_higher_generation_whole_and_never_the_self_slot() {
    let mut mine = cat_with(
        "me",
        &[
            ("me", snap(3, &["a"])),
            ("r1", snap(2, &["x", "y"])),
            ("r2", snap(5, &["z"])),
        ],
    );
    let incoming: BTreeMap<String, Snapshot> = [
        ("me".to_string(), snap(99, &["forged"])), // 别人传来的「我」：不收
        ("r1".to_string(), snap(3, &["x"])),       // 更新：整份替换（y 随之消失）
        ("r2".to_string(), snap(4, &["old"])),     // 更旧：不收
        ("r3".to_string(), snap(1, &["new"])),     // 没见过：收
    ]
    .into();
    assert!(merge(&mut mine, incoming), "有新东西并进来，应回 changed");
    let got: BTreeMap<String, (u64, Vec<String>)> = mine
        .machines
        .iter()
        .map(|(k, s)| {
            (
                k.clone(),
                (s.gen, s.assets.iter().map(|a| a.name.clone()).collect()),
            )
        })
        .collect();
    let want: BTreeMap<String, (u64, Vec<String>)> = [
        ("me".to_string(), (3, vec!["a".to_string()])),
        ("r1".to_string(), (3, vec!["x".to_string()])),
        ("r2".to_string(), (5, vec!["z".to_string()])),
        ("r3".to_string(), (1, vec!["new".to_string()])),
    ]
    .into();
    assert_eq!(got, want);
}

#[test]
fn merge_is_idempotent_and_does_not_depend_on_arrival_order() {
    let a: BTreeMap<String, Snapshot> = [
        ("r1".to_string(), snap(2, &["p"])),
        ("r2".to_string(), snap(1, &["q"])),
    ]
    .into();
    let b: BTreeMap<String, Snapshot> = [
        ("r1".to_string(), snap(4, &["p2"])),
        ("r3".to_string(), snap(7, &["s"])),
    ]
    .into();
    let mut x = fresh("me".into());
    merge(&mut x, a.clone());
    merge(&mut x, b.clone());
    let mut y = fresh("me".into());
    merge(&mut y, b.clone());
    merge(&mut y, a.clone());
    assert_eq!(x, y, "先 a 后 b 与先 b 后 a 必须并出同一份");
    assert!(!merge(&mut x, a), "同一份再并一次不许回 changed");
    assert!(!merge(&mut x, b));
}

#[test]
fn refresh_bumps_the_generation_only_when_the_scan_really_changed() {
    let mut c = fresh("me".into());
    let one = snap(0, &["a"]).assets;
    assert!(refresh_self(&mut c, one.clone(), vec![], "u@h", None, 10));
    assert_eq!((c.machines["me"].gen, c.machines["me"].seen_at), (1, 10));
    assert!(
        !refresh_self(&mut c, one.clone(), vec![], "u@h", None, 20),
        "没变不许升代"
    );
    assert_eq!((c.machines["me"].gen, c.machines["me"].seen_at), (1, 10));
    assert!(refresh_self(
        &mut c,
        snap(0, &["a", "b"]).assets,
        vec![],
        "u@h",
        None,
        30
    ));
    assert_eq!(c.machines["me"].gen, 2);
    assert!(
        refresh_self(
            &mut c,
            snap(0, &["a", "b"]).assets,
            vec![],
            "u@other",
            None,
            40
        ),
        "称呼变了也算变了"
    );
    assert_eq!(c.machines["me"].gen, 3);
}

/// 种类只有一个值域：键 · 备份槽用的写法就是线上那一格（serde），排序也照它。
#[test]
fn a_kind_is_spelled_and_ordered_as_on_the_wire() {
    let all = [ExtKind::Skill, ExtKind::Mcp];
    for k in all {
        assert_eq!(serde_json::to_value(k).unwrap(), json!(k.as_str()));
        let back: ExtKind = serde_json::from_value(json!(k.as_str())).unwrap();
        assert_eq!(back, k);
    }
    let mut sorted = all.to_vec();
    sorted.sort();
    let spelled: Vec<&str> = sorted.iter().map(|k| k.as_str()).collect();
    let mut by_wire = spelled.clone();
    by_wire.sort_unstable();
    assert_eq!(spelled, by_wire);
    assert_eq!(entry_key(None, ExtKind::Mcp, "fs", None), "mcp/fs");
}

#[test]
fn rows_judge_missing_differs_same_per_kind_and_name() {
    let asset = |kind: ExtKind, name: &str, d: &str, project: Option<&str>| Asset {
        agent: None,
        kind,
        name: name.into(),
        project: project.map(str::to_string),
        dir: None,
        digest: d.into(),
        summary: json!({}),
        off: false,
    };
    let me = Snapshot {
        label: "me".into(),
        gen: 1,
        seen_at: 0,
        assets: vec![
            asset(ExtKind::Skill, "same-skill", "d1", None),
            asset(ExtKind::Skill, "diff-skill", "d2", None),
            asset(ExtKind::Mcp, "fs", "m-other", Some("/p/a")),
            asset(ExtKind::Mcp, "fs", "m1", Some("/p/b")), // 两个项目里有同名的，一个相同 ⇒ same
            asset(ExtKind::Mcp, "only-here", "m9", Some("/p/a")),
        ],
        project_dirs: vec![],
        notes: Default::default(),
        shared_mcp: false,
        ccm: None,
    };
    let there = Snapshot {
        label: "r".into(),
        gen: 1,
        seen_at: 0,
        assets: vec![
            asset(ExtKind::Skill, "same-skill", "d1", None),
            asset(ExtKind::Skill, "diff-skill", "dX", None),
            asset(ExtKind::Skill, "new-skill", "d3", None),
            asset(ExtKind::Mcp, "fs", "m1", Some("/home/r/x")),
            asset(ExtKind::Mcp, "gh", "m2", Some("/home/r/x")),
            // 同名不同种：不许跟 skill 那一行混
            asset(ExtKind::Mcp, "same-skill", "zz", Some("/home/r/x")),
        ],
        project_dirs: vec![],
        notes: Default::default(),
        shared_mcp: false,
        ccm: None,
    };
    let c = cat_with("me", &[("me", me), ("r", there)]);
    let got: Vec<(ExtKind, String, String)> = rows(&c)
        .iter()
        .map(|r| (r.kind, r.name.clone(), r.state.to_string()))
        .collect();
    let want: Vec<(ExtKind, String, String)> = [
        (ExtKind::Mcp, "fs", HERE_SAME),
        (ExtKind::Mcp, "gh", HERE_MISSING),
        (ExtKind::Mcp, "same-skill", HERE_MISSING),
        (ExtKind::Skill, "diff-skill", HERE_DIFFERS),
        (ExtKind::Skill, "new-skill", HERE_MISSING),
        (ExtKind::Skill, "same-skill", HERE_SAME),
    ]
    .iter()
    .map(|(k, n, s)| (*k, n.to_string(), s.to_string()))
    .collect();
    assert_eq!(
        got, want,
        "只在这台有的（only-here）不出行；同名不同种各算各的"
    );
    // 线上态闭集 == 本模块发的那几个（两向）
    let emitted: std::collections::BTreeSet<&str> =
        want.iter().map(|(_, _, s)| s.as_str()).collect();
    let closed: std::collections::BTreeSet<&str> = HERE_STATES.iter().copied().collect();
    assert_eq!(
        emitted, closed,
        "三态闭集里有一态这组夹具没打到 —— 夹具该补"
    );
}

#[test]
fn mcp_secrets_never_enter_the_catalog_but_the_digest_sees_them() {
    let secret = "FIXTURE-SECRET-VALUE-ONE";
    let def = json!({
        "command": "npx",
        "args": ["-y", "@x/server"],
        "env": { "API_KEY": secret, "MODE": "prod" },
        "headers": { "Authorization": format!("Bearer {secret}") },
        "weird": { "token": secret },
    });
    // 正控：原文的规范写法里真有它
    assert_eq!(canonical(&def).matches(secret).count(), 3);
    let a = mcp_asset(Some("/p"), "x", &def, None);
    let on_wire = serde_json::to_string(&a).unwrap();
    assert_eq!(
        on_wire.matches(secret).count(),
        0,
        "密钥值进了目录：{on_wire}"
    );
    assert_eq!(
        a.summary,
        json!({
            "command": "npx",
            "args": ["-y", "@x/server"],
            "envKeys": ["API_KEY", "MODE"],
            "headersKeys": ["Authorization"],
            "otherKeys": ["weird"],
        })
    );
    let mut def2 = def.clone();
    def2["env"]["API_KEY"] = json!("FIXTURE-SECRET-VALUE-TWO");
    assert_ne!(
        mcp_asset(Some("/p"), "x", &def2, None).digest,
        a.digest,
        "只差密钥值也必须判得出「不同」"
    );
    // 键序无关
    let reordered: Value = serde_json::from_str(
        r#"{"weird":{"token":"FIXTURE-SECRET-VALUE-ONE"},"headers":{"Authorization":"Bearer FIXTURE-SECRET-VALUE-ONE"},"env":{"MODE":"prod","API_KEY":"FIXTURE-SECRET-VALUE-ONE"},"args":["-y","@x/server"],"command":"npx"}"#,
    )
    .unwrap();
    assert_eq!(
        mcp_asset(Some("/p"), "x", &reordered, None).digest,
        a.digest
    );
}

#[test]
fn skill_digest_sees_paths_and_content_and_the_summary_carries_no_content() {
    let d = test_home::scratch("skill");
    let s = d.join("demo");
    std::fs::create_dir_all(s.join("scripts")).unwrap();
    std::fs::write(
        s.join("SKILL.md"),
        "---\ndescription: x\n---\nBODY-MARKER\n",
    )
    .unwrap();
    std::fs::write(s.join("scripts/run.sh"), "echo hi\n").unwrap();
    let a = skill_asset(None, "demo", &s, Some("x"));
    assert_eq!(a.summary["files"], json!(2));
    assert_eq!(a.summary["binary"], json!(false));
    assert_eq!(
        serde_json::to_string(&a)
            .unwrap()
            .matches("BODY-MARKER")
            .count(),
        0
    );
    std::fs::write(s.join("scripts/run.sh"), "echo ho\n").unwrap();
    let b = skill_asset(None, "demo", &s, Some("x"));
    assert_ne!(a.digest, b.digest, "改一个字节，摘要必须变");
    std::fs::rename(s.join("scripts/run.sh"), s.join("scripts/go.sh")).unwrap();
    let c = skill_asset(None, "demo", &s, Some("x"));
    assert_ne!(b.digest, c.digest, "换个名字，摘要必须变");
    std::fs::write(s.join("blob.bin"), [0u8, 159, 146, 150]).unwrap();
    let with_blob = skill_asset(None, "demo", &s, None);
    assert_eq!(with_blob.summary["binary"], json!(true));
    assert_eq!(with_blob.summary["truncated"], json!(false));
    // 超上限的那一个：只按长度算，并且**说出是哪一个**（降级要说清）
    std::fs::write(
        s.join("huge.dat"),
        vec![b'x'; SKILL_FILE_CAP.bytes as usize + 1],
    )
    .unwrap();
    let huge = skill_asset(None, "demo", &s, None);
    assert_eq!(huge.summary["truncated"], json!(true));
    let notice = huge.summary["notice"].as_array().unwrap();
    assert_eq!(notice.len(), 1, "{notice:?}");
    assert!(
        notice[0].as_str().unwrap().contains("huge.dat"),
        "{notice:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

fn scan_of(names: &[&str]) -> Scanned {
    Scanned {
        assets: snap(0, names).assets,
        ..Scanned::default()
    }
}

#[test]
fn update_writes_only_when_changed_and_keeps_its_id() {
    let d = test_home::scratch("update");
    let f = d.join(".cc-monitor").join(FILE_NAME);
    let first =
        serde_json::to_value(update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).expect("第一次"))
            .unwrap();
    assert_eq!(first["changed"], json!(true));
    let id = first["self"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 16);
    let bytes1 = std::fs::read(&f).unwrap();
    #[cfg(unix)]
    let ino1 = {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::metadata(&f).unwrap().ino()
    };
    let again = serde_json::to_value(update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).unwrap())
        .unwrap();
    assert_eq!(again["changed"], json!(false));
    assert_eq!(again["self"], json!(id), "id 生一次就不变");
    assert_eq!(std::fs::read(&f).unwrap(), bytes1, "没变不许写");
    // 字节相同也可能是「又整份写了一遍」：写口是换名上位，写过就换了 inode（逐字节比看不出来这一形）
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        assert_eq!(
            std::fs::metadata(&f).unwrap().ino(),
            ino1,
            "没变不许写（inode 换了 = 又写了一遍）"
        );
    }
    let inc: BTreeMap<String, Snapshot> = [("r".to_string(), snap(1, &["z"]))].into();
    let merged =
        serde_json::to_value(update_at(&own_at(&f), scan_of(&["a"]), "u@h", Some(inc)).unwrap())
            .unwrap();
    assert_eq!(merged["changed"], json!(true));
    assert_eq!(merged["rows"][0]["name"], json!("z"));
    assert_eq!(merged["rows"][0]["state"], json!(HERE_MISSING));
    // 临时文件没留下（按它的名字问一次，不遍历目录）
    let tmp = f
        .parent()
        .unwrap()
        .join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
    assert!(!tmp.exists(), "临时文件留下了：{}", tmp.display());
    let _ = std::fs::remove_dir_all(&d);
}

/// 扫本机时自己那一格记上这台的整套（名单 · 摘要，判据里是台架整套）；同一套再扫一趟不算变；
/// 整套变了（台架那一手换成少一份的）才 `gen + 1`。
#[test]
fn the_self_slot_records_this_machines_own_ccm_set() {
    let fixture = crate::control::machines::ccm_skill::test_support::fixture();
    let want = own_set_of(&fixture);
    assert_eq!(
        want.names[0],
        crate::control::machines::public::RESIDENT_SKILL
    );
    let d = test_home::scratch("own-ccm");
    let f = d.join(".cc-monitor").join(FILE_NAME);
    let first = update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).expect("第一次");
    let me = first
        .machines
        .iter()
        .find(|m| m.id == first.self_id)
        .expect("自己那一格");
    assert_eq!(me.ccm.as_ref(), Some(&want), "自己那一格没记上这台的整套");
    let again = update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).unwrap();
    assert!(!again.changed, "同一套再扫一趟不算变");
    let _ = std::fs::remove_dir_all(&d);

    let mut c = fresh("me".into());
    let one = snap(0, &["a"]).assets;
    assert!(refresh_self(
        &mut c,
        one.clone(),
        vec![],
        "u@h",
        Some(want.clone()),
        9
    ));
    assert_eq!(c.machines["me"].gen, 1, "头一趟连整套一起记，只升一代");
    assert!(
        !refresh_self(&mut c, one.clone(), vec![], "u@h", Some(want.clone()), 10),
        "没变不许升代"
    );
    let fewer = own_set_of(&fixture[..2]);
    assert_ne!(fewer.digest, want.digest);
    assert!(
        refresh_self(&mut c, one, vec![], "u@h", Some(fewer.clone()), 11),
        "整套变了也算变了"
    );
    assert_eq!(c.machines["me"].ccm, Some(fewer));
    assert_eq!(c.machines["me"].gen, 2);
}

#[test]
fn an_unreadable_or_newer_catalog_is_never_overwritten() {
    let d = test_home::scratch("unreadable");
    let f = d.join(".cc-monitor").join(FILE_NAME);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    for body in [
        "{not json".to_string(),
        serde_json::to_string(&json!({"version": 2, "self": "x", "machines": {}})).unwrap(),
    ] {
        std::fs::write(&f, &body).unwrap();
        let e = update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).expect_err("读不懂也写了");
        assert_eq!(e.code.as_deref(), Some("catalog_unreadable"));
        assert_eq!(
            std::fs::read_to_string(&f).unwrap(),
            body,
            "读不懂的那份被改了"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// 版本照声明表写在顶层 `version`：旧文件里的 `"v":1` 读得懂、id 照旧；落盘之后是 `version: 1`、没有 `"v"`。
#[test]
fn the_catalog_carries_the_declared_version_and_drops_the_old_v() {
    let d = test_home::scratch("version");
    let f = d.join(".cc-monitor").join(FILE_NAME);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(
        &f,
        serde_json::to_string(&json!({"v": 1, "self": "0123456789abcdef", "machines": {}}))
            .unwrap(),
    )
    .unwrap();
    let r = serde_json::to_value(update_at(&own_at(&f), scan_of(&["a"]), "u@h", None).expect("记"))
        .unwrap();
    assert_eq!(r["self"], json!("0123456789abcdef"), "旧文件的 id 丢了");
    let on_disk: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(on_disk["version"], json!(1), "没带声明的版本：{on_disk}");
    assert!(on_disk.get("v").is_none(), "还写着旧的 `v`：{on_disk}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_wire_shape_feeds_straight_back_into_merge() {
    let c = cat_with(
        "me",
        &[("me", snap(2, &["a"])), ("r", snap(5, &["b", "c"]))],
    );
    let w = serde_json::to_value(wire(&c, &[], false, None)).unwrap();
    assert_eq!(machines_from_wire(&w).expect("线上形状读回"), c.machines);
}

#[test]
fn a_malformed_incoming_catalog_is_refused_not_guessed() {
    let good = serde_json::to_value(wire(
        &cat_with("me", &[("r", snap(1, &["a"]))]),
        &[],
        false,
        None,
    ))
    .unwrap();
    assert!(machines_from_wire(&good).is_ok());
    for (path, bad) in [
        ("machines", json!("nope")),
        ("gen", json!(-1)),
        ("seenAt", Value::Null),
        ("id", json!("")),
        ("label", json!(3)),
        ("kind", json!("bogus")),
    ] {
        let mut w = good.clone();
        match path {
            "machines" => w["machines"] = bad,
            "kind" => w["machines"][0]["assets"][0]["kind"] = bad,
            k => w["machines"][0][k] = bad,
        }
        assert!(machines_from_wire(&w).is_err(), "坏了 `{path}` 仍被收下");
    }
}

/// 目录文件名在 `src/` 全部生产代码里**谁叫得出它**（字面量 · 契约里的相对路径 · 契约里那份文件的声明）—— 两向相等 ＋ 本模块自己必须命中 = 正控。
/// 字面量住契约 crate（`relay_route_core::ASSET_CATALOG_REL` · `ASSET_CATALOG_FILE`）：定义那一处 · 写者（本模块，经 `ASSET_CATALOG_FILE`）两个家
/// （数据页那一行由后端照契约那张表 `OWN_HOME_ENTRIES` 列，同一个家）；第三个 ⇒ 红（第二个写者冒出来了）。
#[test]
fn the_file_name_has_exactly_one_home_in_all_production_code() {
    let src = guard_core::addr::repo_root().join("src");
    let needle = format!("{}-{}.json", "assets", "catalog");
    let via_rel = format!("{}_{}_REL", "ASSET", "CATALOG");
    let via_decl = format!("{}_{}_FILE", "ASSET", "CATALOG");
    let mut scanned = 0usize;
    let mut homes: std::collections::BTreeSet<String> = Default::default();
    for (path, body) in guard_core::scan_tree_excluding(&src, &["rs", "ts", "sh"], &[]) {
        scanned += 1;
        let code = match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => guard_core::production_code(&body),
            Some("ts") => guard_core::strip_comment_lines(&body),
            _ => guard_core::strip_hash_comment_lines(&body),
        };
        if [&needle, &via_rel, &via_decl]
            .iter()
            .any(|n| code.contains(n.as_str()))
        {
            homes.insert(
                path.strip_prefix(&src)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    assert!(scanned > 500, "只扫到 {scanned} 份源码 —— 遍历坏了");
    let want: std::collections::BTreeSet<String> = [
        "common/relay-route-core/src/lib.rs".to_string(),
        "backend/assets/asset_catalog.rs".to_string(),
    ]
    .into();
    assert_eq!(
        homes, want,
        "`{needle}` 在生产代码里的家对不上（多 = 第二个写者；少 = 空转）"
    );
}

/// 🔴 L3：**资产目录首建时，第二个写者读到第一个写下的那份、不再生第二个 `self` id**（审计 E14a 幽灵机器）。
///
/// 要求：「后端自有状态文件跨进程锁（`flock` 一类，Windows 对应）」；「机器身份：每台后端第一次记目录时
/// 生成一个 id … 之后不变」。
/// 做法：本线程拿住那个目录的锁（`platform/lock.rs`，与 `update_at` 拿的是同一把），另一线程对一份还不存在的目录文件跑 `update_at`
/// ⇒ 限期内它不许落盘；本线程在锁里写下一份 `self = "first"` 的目录再放锁 ⇒ 它读到的是那一份，回的 `self` == `"first"`。
/// （刀：`update_at` 不拿锁 ⇒ 它先读到「没有」、生一个新 id 回来。）
#[test]
fn hx2_the_first_catalog_is_born_once_even_when_two_writers_race() {
    let dir = test_home::scratch("hx2-race").join(".cc-monitor");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(FILE_NAME);
    let held = crate::platform::lock::hold(&dir).expect("拿不到锁");
    let (tx, rx) = std::sync::mpsc::channel();
    let p2 = path.clone();
    let racer = std::thread::spawn(move || {
        let v =
            update_at(&own_at(&p2), Scanned::default(), "racer@x", None).expect("另一个写者失败");
        tx.send(v).unwrap();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(400))
            .is_err(),
        "锁还在别人手里，另一个写者就读完写完了"
    );
    assert!(!path.exists(), "锁还在别人手里，目录文件就被写出来了");
    let first = fresh("first".into());
    std::fs::write(&path, serde_json::to_string(&first).unwrap()).unwrap();
    drop(held);
    let v = rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("放了锁，另一个写者还是没做完");
    racer.join().unwrap();
    assert_eq!(
        v.self_id, "first",
        "第二个写者生了自己的 id —— 幽灵机器那一形"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 两个替身家（同一种假 agent、换了家名）都声明资产面，同一个项目里同名的一个 skill ⇒ 目录里两条、各标各的家、键不相撞；
/// 缺省那一家那一条不写家（同只有一家时那一形）；只一家声明 ⇒ 与今天逐条相等。
#[test]
fn each_family_with_an_asset_face_is_scanned_on_its_own_and_tagged() {
    let proj = test_home::scratch("catalog-two-families");
    std::fs::create_dir_all(crate::agents::fake::project_skills_root(&proj).join("demo")).unwrap();
    let projects = vec![proj.display().to_string()];
    let fam = |kind, env, wrapper, default| {
        crate::agents::fake::family_row(kind, env, wrapper, default, || None)
    };
    let reg = [
        fam("fake", "CCM_FAKE_A", "fakea", true),
        fam("fake2", "CCM_FAKE_B", "fakeb", false),
    ];
    let seen = crate::agents::asset_sightings_among(&reg, &projects, &|_| None);
    assert_eq!(
        seen.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        vec!["fake", "fake2"],
        "每一家各扫一份、注册序"
    );
    let (assets, problems) = assets_of_families(&reg, &seen);
    assert!(problems.is_empty(), "{problems:?}");
    let tags: Vec<(Option<&str>, &str)> = assets
        .iter()
        .map(|a| (a.agent.as_deref(), a.name.as_str()))
        .collect();
    assert_eq!(tags, vec![(None, "demo"), (Some("fake2"), "demo")]);
    let keys: Vec<String> = assets.iter().map(asset_key).collect();
    assert_eq!(
        keys,
        vec!["skill/demo".to_string(), "fake2/skill/demo".to_string()]
    );

    // 别的机器两家都有，这台只有缺省那一家的 ⇒ 两行：缺省那一家 same，另一家 missing（同名不相撞）。
    let mut cat = fresh("me".into());
    let at = |assets: Vec<Asset>| Snapshot {
        label: "x".into(),
        gen: 1,
        seen_at: 0,
        assets,
        project_dirs: vec![],
        notes: Default::default(),
        shared_mcp: false,
        ccm: None,
    };
    cat.machines
        .insert("me".into(), at(vec![assets[0].clone()]));
    cat.machines.insert("other".into(), at(assets.clone()));
    let got: Vec<(Option<String>, String, String)> = rows(&cat)
        .into_iter()
        .map(|r| (r.agent.map(|a| a.to_string()), r.name, r.state))
        .collect();
    assert_eq!(
        got,
        vec![
            (None, "demo".to_string(), HERE_SAME.to_string()),
            (
                Some("fake2".to_string()),
                "demo".to_string(),
                HERE_MISSING.to_string()
            ),
        ]
    );

    // 只一家声明 ⇒ 跟今天一样：不写家，与单家那一份逐条相等。
    let one = &reg[..1];
    let seen = crate::agents::asset_sightings_among(one, &projects, &|_| None);
    let (alone, _) = assets_of_families(one, &seen);
    assert_eq!(alone, assets_from(&[seen[0].1.clone()]).0);
    assert!(alone.iter().all(|a| a.agent.is_none()));
    let _ = std::fs::remove_dir_all(&proj);
}

/// 🔴 两个家只差非 UTF-8 的那几个字节 ⇒ 机器 id 不同（家照字节进摘要；转成字会把两个都写成 U+FFFD、撞成一个）。
#[cfg(unix)]
#[test]
fn two_homes_that_differ_only_in_non_utf8_bytes_get_different_machine_ids() {
    use std::os::unix::ffi::OsStrExt as _;
    let a = Path::new(std::ffi::OsStr::from_bytes(b"/home/u\xff"));
    let b = Path::new(std::ffi::OsStr::from_bytes(b"/home/u\xfe"));
    // 正控：转成字时两个一模一样。
    assert_eq!(a.to_string_lossy(), b.to_string_lossy());
    let id = |h: &Path| machine_id_of(Some(h), "u@h", 7, 1);
    assert_eq!(id(a), id(a), "同一份输入同一个 id");
    assert_ne!(id(a), id(b), "家的字节不同 ⇒ id 不同");
}

/// 现扫那一手的替身：每叫一次记一笔，交回同一份扫描结果。
fn counted<'a>(
    n: &'a std::cell::Cell<usize>,
    names: &'static [&'static str],
) -> impl Fn() -> Scanned + 'a {
    move || {
        n.set(n.get() + 1);
        scan_of(names)
    }
}

/// 别处推来的一份（线上那一形）：一台 `r`，带一个条目。
fn incoming_one(gen: u64) -> AssetsCatalogMergeReq {
    serde_json::from_value(json!({ "catalog": { "machines": [{
        "id": "00000000000000aa", "label": "r@x", "gen": gen, "seenAt": 1,
        "assets": serde_json::to_value(&snap(gen, &["z"]).assets).unwrap(),
    }]}}))
    .expect("入参形状")
}

fn empty_incoming() -> AssetsCatalogMergeReq {
    serde_json::from_value(json!({ "catalog": { "machines": [] } })).expect("入参形状")
}

/// 自己那一格（JSON）：比「逐字不变」用。
fn self_slot(own: &crate::platform::fs::Own) -> Value {
    let Read::Present(c) = read_at(own.at_home(DOC.rel).unwrap().as_path()) else {
        panic!("目录读不出来")
    };
    serde_json::to_value(&c.machines[&c.self_id]).unwrap()
}

/// ★ 写备注、并别处来的非空整份只改元数据：自己那一格已在 ⇒ 现扫那一手一次都不叫，自己那一格逐字不变；
/// 并空的一份（同步一趟开头那一下）⇒ 现扫一次。
#[test]
fn notes_and_foreign_merges_do_not_rescan_once_the_self_slot_exists() {
    let d = test_home::scratch("noscan");
    let f = d.join(".cc-monitor").join(FILE_NAME);
    let own = own_at(&f);
    update_at(&own, scan_of(&["a"]), "u@h", None).expect("先有自己那一格");
    let before = self_slot(&own);
    let n = std::cell::Cell::new(0);
    let scan = counted(&n, &["a", "b"]);

    let (cat, changed) = note_with("skill/a", "备注", &own, "u@h", &scan, 50).expect("记备注");
    assert!(changed);
    assert_eq!(note_of(&cat, "skill/a").as_deref(), Some("备注"));
    assert_eq!(n.get(), 0, "写备注现扫了");
    let after_note = self_slot(&own);
    assert_eq!(
        after_note["assets"], before["assets"],
        "写备注动了自己那一格的条目"
    );

    let r = merge_with(incoming_one(3), &own, "u@h", &scan, 60).expect("并");
    assert!(r.changed);
    assert_eq!(n.get(), 0, "并别处来的非空整份现扫了");
    assert_eq!(self_slot(&own), after_note, "并别处来的整份动了自己那一格");

    merge_with(empty_incoming(), &own, "u@h", &scan, 70).expect("并空的");
    assert_eq!(n.get(), 1, "并空的一份要现扫一次（刷新自己那一格）");
    assert_eq!(
        self_slot(&own)["assets"].as_array().map(Vec::len),
        Some(2),
        "现扫的结果没记进自己那一格"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 自己那一格还没有 ⇒ 写备注、并别处来的非空整份各先现扫一次，自己那一格随之有了。
#[test]
fn without_a_self_slot_a_note_or_a_merge_scans_once_first() {
    for which in ["note", "merge"] {
        let d = test_home::scratch(&format!("firstscan-{which}"));
        let f = d.join(".cc-monitor").join(FILE_NAME);
        let own = own_at(&f);
        let n = std::cell::Cell::new(0);
        let scan = counted(&n, &["a"]);
        if which == "note" {
            let (cat, _) = note_with("skill/a", "备注", &own, "u@h", &scan, 50).expect("记备注");
            assert_eq!(note_of(&cat, "skill/a").as_deref(), Some("备注"), "{which}");
        } else {
            merge_with(incoming_one(1), &own, "u@h", &scan, 50).expect("并");
        }
        assert_eq!(n.get(), 1, "{which}：自己那一格还没有却没先现扫");
        assert_eq!(self_slot(&own)["assets"][0]["name"], json!("a"), "{which}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
