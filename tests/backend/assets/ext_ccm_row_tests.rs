//! 扩展页上自带的那一套（ccm skill）只占一行 `ccm`：套里各份在这台用户级的那几份折成一条，跟内嵌那一套比；
//! 卸那一行 ＝ 套里每一份照 skill 卸法各卸一次，套外的不动。套里各份用 `control::machines::ccm_skill::test_support` 的台架（判据里没接上时就是它）。
use super::*;
use crate::assets::asset_catalog::Snapshot;
use crate::control::sessions::launch::aliases::test_support::{FilesHere, HomeDoor};
use crate::wire::spec::RESIDENT_SKILL;

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 这台 skills 根底下每个目录一条（同资产目录扫出来的那样）。
/// 这台 skills 根底下认得的那几个目录（套里各份 ＋ 套外的 `other`），在的各一条（同资产目录扫出来的那样）。
fn scan(skills: &Path) -> Vec<Asset> {
    builtin_set()
        .iter()
        .map(|s| s.name)
        .chain(["other"])
        .map(|name| (name, skills.join(name)))
        .filter(|(_, dir)| dir.is_dir())
        .map(|(name, dir)| asset_catalog::skill_asset(None, name, &dir, None))
        .collect()
}

fn one_machine(assets: Vec<Asset>) -> Catalog {
    Catalog {
        self_id: "a".into(),
        machines: BTreeMap::from([(
            "a".to_string(),
            Snapshot {
                label: "a".into(),
                gen: 1,
                seen_at: 0,
                assets,
                project_dirs: Vec::new(),
                notes: BTreeMap::new(),
                shared_mcp: false,
                ccm: None,
            },
        )]),
        known: BTreeMap::new(),
        visits: Default::default(),
    }
}

fn rows(skills: &Path) -> Vec<ExtRow> {
    table(&one_machine(scan(skills)), &[]).rows
}
fn ccm_state(skills: &Path) -> ExtState {
    rows(skills)
        .into_iter()
        .find(|r| r.name == RESIDENT_SKILL)
        .expect("没有 ccm 那一行")
        .cells[0]
        .state
}

fn install(skills: &Path, record: Record) {
    crate::control::machines::ccm_skill::install_at(&FilesHere, &builtin_set(), skills, record)
        .expect("装");
}

/// 进程入口没接上整套 ⇒ 自带那一套零份（不凭空补一份常驻的）；接上 ⇒ 就是接上的那一套。
#[test]
fn an_unhooked_builtin_set_is_empty() {
    assert!(builtin_set_of(None).is_empty());
    let hooked: Vec<&str> = builtin_set_of(Some(
        crate::control::machines::ccm_skill::test_support::fixture,
    ))
    .iter()
    .map(|s| s.name)
    .collect();
    assert_eq!(hooked[0], RESIDENT_SKILL);
}

#[test]
fn the_set_shows_as_one_ccm_row_compared_as_a_whole() {
    let t = Tmp(test_home::scratch("ccm-row"));
    let skills = t.0.join("skills");
    std::fs::create_dir_all(skills.join("other")).unwrap();
    std::fs::write(skills.join("other/SKILL.md"), b"other").unwrap();
    assert_eq!(ccm_state(&skills), ExtState::Missing, "一份都没有");
    install(&skills, &|_| Ok(Default::default()));
    let names: Vec<String> = rows(&skills).into_iter().map(|r| r.name).collect();
    for s in builtin_set().iter().filter(|s| s.name != RESIDENT_SKILL) {
        assert!(
            !names.contains(&s.name.to_string()),
            "{} 还各占一行：{names:?}",
            s.name
        );
    }
    assert!(
        names.contains(&"other".to_string()),
        "套外的那一份不见了：{names:?}"
    );
    assert_eq!(
        names.iter().filter(|n| *n == RESIDENT_SKILL).count(),
        1,
        "{names:?}"
    );
    assert_eq!(ccm_state(&skills), ExtState::Same, "一套都对");
    let member = builtin_set()
        .into_iter()
        .find(|s| s.name != RESIDENT_SKILL)
        .unwrap();
    std::fs::write(skills.join(member.name).join("SKILL.md"), b"changed").unwrap();
    assert_eq!(ccm_state(&skills), ExtState::Differs, "改了一份");
    install(&skills, &|_| Ok(Default::default()));
    assert_eq!(ccm_state(&skills), ExtState::Same);
    std::fs::rename(skills.join(member.name), t.0.join("moved-away")).unwrap();
    assert_eq!(ccm_state(&skills), ExtState::Differs, "缺了一份");
}

#[test]
fn uninstalling_the_ccm_row_takes_every_skill_of_the_set_and_nothing_else() {
    let t = Tmp(test_home::scratch("ccm-row-un"));
    let home = t.0.clone();
    let skills = home.join(".claude/skills");
    std::fs::create_dir_all(skills.join("other")).unwrap();
    std::fs::write(skills.join("other/SKILL.md"), b"other").unwrap();
    let own = crate::platform::fs::Own::issue_at(&home);
    let rec = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own,
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    install(&skills, &rec);
    let env = Env {
        roots: crate::assets::skill_install::Roots {
            registry: crate::agents::REGISTRY,
            user: Some(&skills),
        },
        agent: None,
        ledger: Some(home.join(relay_route_core::SKILL_LEDGER_REL)),
        home: Some(home.clone()),
        run: &|_| {
            Err(crate::platform::child::ChildFail::Io(
                std::io::Error::other("判据里不跑插件命令"),
            ))
        },
    };
    let d = HomeDoor(home.clone());
    let req: ExtUninstallReq = crate::wire::typed::take(
        &json!({ "kind": "skill", "name": RESIDENT_SKILL, "at": { "level": "user" } }),
    )
    .unwrap();
    let card = answer_uninstall_preview(&d, &env, &req).expect("看卡");
    assert!(card.recorded, "{card:?}");
    for s in builtin_set() {
        for (rel, _) in s.files {
            let f = format!("{}/{rel}", s.name);
            assert!(card.files.contains(&f), "卡上少了 {f}：{:?}", card.files);
        }
    }
    let apply: ExtUninstallApplyReq = crate::wire::typed::take(&json!({
        "kind": "skill", "name": RESIDENT_SKILL, "at": { "level": "user" }, "token": "stale-token"
    }))
    .unwrap();
    let e = answer_uninstall_apply(&d, &env, &rec, &apply).expect_err("记号对不上还卸了");
    assert_eq!(e.code.as_deref(), Some("stale"));
    let apply: ExtUninstallApplyReq = crate::wire::typed::take(&json!({
        "kind": "skill", "name": RESIDENT_SKILL, "at": { "level": "user" }, "token": card.token
    }))
    .unwrap();
    let done = answer_uninstall_apply(&d, &env, &rec, &apply).expect("卸");
    for s in builtin_set() {
        for (rel, _) in s.files {
            assert!(
                !skills.join(s.name).join(rel).exists(),
                "{}/{rel} 还在（{done:?}）",
                s.name
            );
        }
    }
    assert_eq!(
        std::fs::read(skills.join("other/SKILL.md")).unwrap(),
        b"other",
        "套外的那一份被动了"
    );
}

/// 扩展页拿内嵌那一套折出来的摘要当「这一版」：每一份装好之后资产目录对那个目录算出来的摘要 == 那一份内嵌的
/// （`ccm_skill::digest_of` 打头那一段与 `ExtKind::Skill` 的线上名同一个）；改一个字节就不同。
#[test]
fn each_embedded_digest_is_what_the_catalog_sees_after_an_install() {
    use crate::control::machines::ccm_skill::digest_of;
    let t = Tmp(test_home::scratch("ccm-digest"));
    let skills = t.0.join("skills");
    install(&skills, &|_| Ok(Default::default()));
    for s in builtin_set() {
        let dir = skills.join(s.name);
        let seen = asset_catalog::skill_asset(None, s.name, &dir, None).digest;
        assert_eq!(seen, digest_of(s), "{}", s.name);
    }
    let dir = skills.join(RESIDENT_SKILL);
    std::fs::write(dir.join("SKILL.md"), b"old").unwrap();
    let seen = asset_catalog::skill_asset(None, RESIDENT_SKILL, &dir, None).digest;
    let resident = builtin_set()
        .into_iter()
        .find(|s| s.name == RESIDENT_SKILL)
        .unwrap();
    assert_ne!(seen, digest_of(resident), "正控：改了一个字节摘要没变");
}

/// 记录里是旧摘要、盘上已经与内嵌那一套全一致 ⇒ 再装一趟之后，卸判定全是「原样」；什么都不写、不备份。
#[test]
fn an_install_over_identical_files_refreshes_a_stale_record() {
    let t = Tmp(test_home::scratch("ccm-stale-record"));
    let skills = t.0.join("skills");
    let ledger = t.0.join(relay_route_core::SKILL_LEDGER_REL);
    let own = crate::platform::fs::Own::issue_at(&t.0);
    let rec = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own,
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    install(&skills, &rec);
    let mut l = crate::control::machines::skill_ledger::load_at(&ledger).unwrap();
    for f in l.installs.values_mut().flat_map(|i| i.files.values_mut()) {
        f.digest = "0000000000000000".into();
    }
    let mut l = serde_json::to_value(&l).unwrap();
    l["version"] = serde_json::json!(3);
    std::fs::write(&ledger, l.to_string()).unwrap();
    let again =
        crate::control::machines::ccm_skill::install_at(&FilesHere, &builtin_set(), &skills, &rec)
            .expect("再装");
    assert!(again.written.is_empty(), "{again:?}");
    for s in builtin_set() {
        let dir = skills.join(s.name).display().to_string();
        let seen = crate::assets::skill_install::answer_uninstall_plan_at(
            &ledger,
            &serde_json::json!({ "dir": dir }),
        )
        .unwrap();
        for r in seen["rows"].as_array().unwrap() {
            assert_eq!(r["state"], "intact", "{} {r}", s.name);
        }
    }
}

/// 一台：用户级扫出来的那几份 ＋ 快照里那台自己的整套（`None` ＝ 旧后端，不带这一格）。
fn machine(assets: Vec<Asset>, ccm: Option<asset_catalog::OwnSet>) -> Snapshot {
    Snapshot {
        label: "m".into(),
        gen: 1,
        seen_at: 0,
        assets,
        project_dirs: Vec::new(),
        notes: BTreeMap::new(),
        shared_mcp: false,
        ccm,
    }
}

/// 本机整套 · B 台关了一个插件（整套少那一份）：各列照那台自己的整套比 —— B 装的是它自己那一套 ⇒ 已是这一版；
/// B 装的是本机那一套 ⇒ 不同；B 的快照没这一格（旧后端）⇒ 照本机那一套比。
#[test]
fn each_column_compares_against_that_machines_own_set() {
    let t = Tmp(test_home::scratch("ccm-row-own"));
    use crate::control::machines::ccm_skill::test_support::{BUS, ROTATION};
    // B 台关了 rotation 那个插件：它的整套少那一份，常驻那一份的地图段也不列它（内容与本机那一份不同）。
    const B_RESIDENT: crate::control::machines::public::Skill =
        crate::control::machines::public::Skill {
            name: RESIDENT_SKILL,
            dir: "fixture/ccm",
            files: &[
                ("SKILL.md", b"---\nname: ccm\n---\nmap without rotation\n"),
                ("alpha.md", b"alpha\n"),
            ],
        };
    let full = builtin_set();
    assert!(full.iter().any(|s| s.name == ROTATION.name));
    let theirs: Vec<&crate::control::machines::public::Skill> = vec![&B_RESIDENT, &BUS];
    assert!(theirs.len() < full.len(), "台架里关一个插件要少一份");
    let here = t.0.join("here");
    let own = t.0.join("own");
    let local = t.0.join("local");
    for (dir, set) in [(&here, &full), (&own, &theirs), (&local, &full)] {
        crate::control::machines::ccm_skill::install_at(&FilesHere, set, dir, &|_| {
            Ok(Default::default())
        })
        .expect("装");
    }
    let state_of_b = |b: Snapshot| {
        let cat = Catalog {
            self_id: "a".into(),
            machines: BTreeMap::from([
                (
                    "a".to_string(),
                    machine(scan(&here), Some(asset_catalog::own_set_of(&full))),
                ),
                ("b".to_string(), b),
            ]),
            known: BTreeMap::new(),
            visits: Default::default(),
        };
        let list = table(&cat, &[("b".to_string(), Some("b".to_string()))]);
        let i = list.machines.iter().position(|m| !m.here).unwrap();
        let row = list
            .rows
            .into_iter()
            .find(|r| r.name == RESIDENT_SKILL)
            .expect("没有 ccm 那一行");
        assert_eq!(row.cells[1 - i].state, ExtState::Same, "本机那一格");
        row.cells[i].state
    };
    let b_own = || Some(asset_catalog::own_set_of(&theirs));
    assert_eq!(
        state_of_b(machine(scan(&own), b_own())),
        ExtState::Same,
        "B 装的是它自己那一套"
    );
    assert_eq!(
        state_of_b(machine(scan(&local), b_own())),
        ExtState::Differs,
        "B 装的是本机那一套"
    );
    assert_eq!(
        state_of_b(machine(scan(&own), None)),
        ExtState::Differs,
        "旧后端：照本机那一套比"
    );
    assert_eq!(
        state_of_b(machine(scan(&local), None)),
        ExtState::Same,
        "旧后端：照本机那一套比"
    );
}
