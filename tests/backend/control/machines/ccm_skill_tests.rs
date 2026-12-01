//! 装整套 ccm skill 到这台的判据（常驻那一份 ＋ 各功能单开的那几份）。
//! 写经这台文件管理的本体（[`crate::control::sessions::launch::aliases::test_support::FilesHere`]，根由调用方给 ⇒ 临时目录）；装记录的写口换成替身（记下交了什么）。
//! 整套用台架（[`super::test_support`]，控制面够不着登记处）。装完资产目录看到的摘要与卸判定那两条在资产包（`tests/backend/assets/ext_ccm_row_tests.rs`）。
//! 真登的那几份与源目录两向相等、常驻那一份的清单、cc-bus 那一份的清单，由 `tests/backend/stream/skill_map_tests.rs` 钉。
use super::test_support::{fixture, ROTATION};
use super::*;
use crate::control::sessions::launch::aliases::test_support::FilesHere;
use serde_json::{json, Value};

/// 整套：接上的那一手交的。
fn full() -> Vec<&'static Skill> {
    set_of(Some(fixture)).unwrap()
}

/// 整套 ＝ 接上的那一手交的那几份，原样、同先后（常驻那一份也由它交，本包不另插一份）。
#[test]
fn the_set_is_exactly_what_was_hooked() {
    let names: Vec<&str> = full().iter().map(|s| s.name).collect();
    assert_eq!(names, [RESIDENT_SKILL, "ccm-rotation", "cc-bus"]);
}

/// 回包按 JSON 比（同帧面那一跳）。
fn state_at(skills: &Path) -> Value {
    serde_json::to_value(super::state_at(&full(), skills)).unwrap()
}

fn install_at(
    d: &dyn Door,
    skills: &Path,
    record: Record,
) -> Result<Value, crate::common::said::Said> {
    super::install_at(d, &full(), skills, record).map(|t| serde_json::to_value(t).unwrap())
}

struct TmpDir(PathBuf);
impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn tmpdir(tag: &str) -> TmpDir {
    TmpDir(test_home::scratch(tag))
}
/// 装到 `<p>/skills/`（装记录的写口是个不记事的替身）。
fn install(p: &Path) -> Result<Value, crate::common::said::Said> {
    install_at(&FilesHere, &p.join("skills"), &|_| Ok(Default::default()))
}

/// 整套每一份的每一个文件（`<名>/<相对路径>`），照套里的先后。
fn all_files() -> Vec<String> {
    full()
        .iter()
        .flat_map(|s| s.files.iter().map(move |(r, _)| format!("{}/{r}", s.name)))
        .collect()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}
fn writes(skills: &Path) -> Vec<String> {
    strings(&state_at(skills)["writes"])
}

/// 进程入口没接上各功能那几份 ⇒ 拒，不装半套。
#[test]
fn an_unhooked_set_is_refused() {
    let e = set_of(None).expect_err("没接上还给了一套");
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert!(
        copy_core::copy_matches("beCcmSkill.set.unhooked", &e.said),
        "{}",
        e.said
    );
}

/// ★ 装卸账**复用 skill 装记录那一份**：一份一条 `{op:"add", name, files:{路径:{digest, created}}}`，摘要就是那份原文的摘要；
/// 一致那一趟（什么都没写）照样交，记录没变就不写盘。
#[test]
fn an_install_is_recorded_once_per_skill() {
    let t = tmpdir("ledger");
    let seen = std::sync::Mutex::new(Vec::<Value>::new());
    let rec = |v: &super::RecordReq| {
        seen.lock().unwrap().push(serde_json::to_value(v).unwrap());
        Ok(Default::default())
    };
    install_at(&FilesHere, &t.0.join("skills"), &rec).expect("装");
    let got = seen.lock().unwrap().clone();
    let names: Vec<&str> = got.iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert_eq!(names, full().iter().map(|s| s.name).collect::<Vec<_>>());
    for (v, s) in got.iter().zip(full()) {
        assert_eq!(v["op"], "add");
        let files = v["files"].as_object().unwrap();
        assert_eq!(files.len(), s.files.len(), "{}", s.name);
        let skill = s.files.iter().find(|(r, _)| *r == "SKILL.md").unwrap();
        assert_eq!(
            files["SKILL.md"]["digest"],
            json!(crate::common::digest::fnv_digest(
                std::str::from_utf8(skill.1).unwrap()
            ))
        );
        assert_eq!(files["SKILL.md"]["created"], true);
    }
    install_at(&FilesHere, &t.0.join("skills"), &rec).expect("再装");
    let again = seen.lock().unwrap().clone();
    assert_eq!(again.len(), 2 * full().len(), "一致那一趟也交给记录");
}

#[test]
fn the_state_names_exactly_the_files_that_would_change() {
    let t = tmpdir("state");
    let skills = t.0.join("skills");
    assert_eq!(writes(&skills), all_files());
    assert_eq!(state_at(&skills)["existing"], json!([]));
    assert_eq!(
        state_at(&skills)["dest"],
        json!(skills.display().to_string())
    );
    install(&t.0).expect("部署");
    assert_eq!(writes(&skills), Vec::<String>::new());
    assert_eq!(state_at(&skills)["existing"], json!([]), "一致 ⇒ 不备份");
    let dest = skills.join("cc-bus");
    std::fs::write(dest.join("SKILL.md"), b"old").unwrap();
    std::fs::remove_file(dest.join("scripts/cc-bus-send.sh")).unwrap();
    assert_eq!(
        writes(&skills),
        vec!["cc-bus/SKILL.md", "cc-bus/scripts/cc-bus-send.sh"]
    );
    assert_eq!(state_at(&skills)["existing"], json!(["cc-bus"]));
}

/// 一份的目录在、但一个内嵌文件都没有 ⇒ 那一份全部要写，且要先改名留作备份。
#[test]
fn an_empty_dir_needs_every_file_of_that_skill() {
    let t = tmpdir("empty");
    std::fs::create_dir_all(t.0.join("skills/ccm-rotation")).unwrap();
    assert_eq!(writes(&t.0.join("skills")), all_files());
    assert_eq!(
        state_at(&t.0.join("skills"))["existing"],
        json!(["ccm-rotation"])
    );
}

/// 折法：一套各份都对上 ⇔ 折出来相等；缺一份 · 改一份都不等。
#[test]
fn the_fold_is_equal_only_when_every_skill_matches() {
    let set = full();
    let d: Vec<String> = set.iter().map(|s| digest_of(s)).collect();
    let all = || set.iter().zip(&d).map(|(s, d)| (s.name, Some(d.as_str())));
    assert_eq!(fold(all()), embedded_digest(&set));
    let missing = set
        .iter()
        .zip(&d)
        .map(|(s, d)| (s.name, (s.name != "ccm-rotation").then_some(d.as_str())));
    assert_ne!(fold(missing), embedded_digest(&set), "缺一份");
    let changed = set.iter().zip(&d).map(|(s, d)| {
        (
            s.name,
            Some(if s.name == "cc-bus" { "x" } else { d.as_str() }),
        )
    });
    assert_ne!(fold(changed), embedded_digest(&set), "改一份");
}

/// ★ 幂等：装两次，第二次**一个字节都不写**、也不留备份。
#[test]
fn deploying_twice_writes_nothing_the_second_time() {
    let t = tmpdir("idem");
    let first = install(&t.0).expect("首次部署");
    assert_eq!(first["written"], json!(all_files()));
    assert_eq!(first["backups"], json!([]), "之前没装过，不该有备份");
    let second = install(&t.0).expect("再次部署");
    assert_eq!(second["written"], json!([]), "幂等：内容一致就不该再写");
    assert_eq!(
        second["backups"],
        json!([]),
        "一致时**不许**备份 —— 每点一次多一份垃圾备份"
    );
}

/// ★ 可撤销：一份内容变了 ⇒ 只那一份整个改名留着、整份重写；别的几份不动。
#[test]
fn an_overwrite_backs_up_only_the_changed_skill() {
    let t = tmpdir("bak");
    install(&t.0).expect("首次");
    let dest = t.0.join("skills/ccm-rotation");
    std::fs::write(dest.join("SKILL.md"), b"old version").unwrap();
    let r = install(&t.0).expect("覆盖");
    let want: Vec<String> = ROTATION
        .files
        .iter()
        .map(|(rel, _)| format!("ccm-rotation/{rel}"))
        .collect();
    assert_eq!(r["written"], json!(want), "只重写改过的那一份");
    let baks = strings(&r["backups"]);
    assert_eq!(baks.len(), 1, "{baks:?}");
    let bak = Path::new(&baks[0]);
    assert!(bak.is_dir(), "备份目录不在：{}", bak.display());
    assert_eq!(
        std::fs::read(bak.join("SKILL.md")).unwrap(),
        b"old version",
        "备份里必须是**被覆盖前**那份"
    );
}

/// 手拷的旧名（`rotation` · `quota-warm`）还在 ⇒ 看一眼与装完都列出来；装完它们原样在（不替删）。
#[test]
fn retired_copies_are_reported_and_left_alone() {
    let t = tmpdir("retired");
    let skills = t.0.join("skills");
    assert_eq!(state_at(&skills)["retired"], json!([]));
    for old in RETIRED {
        std::fs::create_dir_all(skills.join(old)).unwrap();
        std::fs::write(skills.join(old).join("SKILL.md"), b"hand copied").unwrap();
    }
    let want: Vec<String> = RETIRED
        .iter()
        .map(|n| skills.join(n).display().to_string())
        .collect();
    assert_eq!(state_at(&skills)["retired"], json!(want));
    let r = install(&t.0).expect("装");
    assert_eq!(r["retired"], json!(want));
    for old in RETIRED {
        assert_eq!(
            std::fs::read(skills.join(old).join("SKILL.md")).unwrap(),
            b"hand copied",
            "旧名 {old} 被动了"
        );
    }
}

/// ★ 围栏：`skills` 是个指向别处的软链 ⇒ **拒收**，围栏外一个字节不写。
#[cfg(unix)]
#[test]
fn a_symlinked_skills_dir_is_refused() {
    let t = tmpdir("fence");
    let outside = tmpdir("outside");
    std::os::unix::fs::symlink(&outside.0, t.0.join("skills")).unwrap();
    let err = install(&t.0).expect_err("软链出去必须拒收").said;
    assert!(
        copy_core::copy_matches("beCcmSkill.fence.escapes", &err),
        "{err}"
    );
    for s in full() {
        assert!(!outside.0.join(s.name).exists(), "往围栏外写了 {}", s.name);
    }
}

/// ★ 要写的那几个要精确，且「清单外的文件」**故意不算**（我们自己的备份就是清单外的）。
#[test]
fn the_writes_are_precise_and_ignore_extra_files() {
    let d = tmpdir("counts");
    let skills = d.0.join("skills");
    install(&d.0).unwrap();
    let dest = skills.join("cc-bus");
    std::fs::write(dest.join("SKILL.md"), b"tampered").unwrap();
    std::fs::write(dest.join("scripts/cc-bus-peek.sh"), b"tampered").unwrap();
    assert_eq!(
        writes(&skills),
        vec!["cc-bus/SKILL.md", "cc-bus/scripts/cc-bus-peek.sh"]
    );
    install(&d.0).unwrap();
    std::fs::write(dest.join("scripts/cc-legacy-thing"), b"old script").unwrap();
    assert_eq!(writes(&skills), Vec::<String>::new(), "清单外的文件不算");
    std::fs::remove_file(dest.join("scripts/cc-bus")).unwrap();
    assert_eq!(writes(&skills), vec!["cc-bus/scripts/cc-bus"]);
}

/// ★ 一份的落点被一个**普通文件**占着 ⇒ 那一份全部要写，装时先把那个文件改名留作备份（不可逆动作的底线）。
#[test]
fn a_regular_file_at_a_destination_is_backed_up() {
    let d = tmpdir("file-at-dest");
    std::fs::create_dir_all(d.0.join("skills")).unwrap();
    std::fs::write(d.0.join("skills/ccm"), b"i am a file, not a dir").unwrap();
    assert_eq!(writes(&d.0.join("skills")), all_files());
    assert_eq!(state_at(&d.0.join("skills"))["existing"], json!(["ccm"]));
    let r = install(&d.0).expect("装");
    assert_eq!(r["written"], json!(all_files()));
    let baks = strings(&r["backups"]);
    assert_eq!(baks.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&baks[0]).expect("备份读得回来"),
        "i am a file, not a dir"
    );
}

/// ★ `skills/` **不可写** ⇒ 必须是 `Err`（不许返回「写了 0 个」的 Ok），原因留在话里。
/// ⚠ 靠 `PermissionsExt` 造只读目录 ⇒ 只在 unix 上跑。
#[cfg(unix)]
#[test]
fn an_unwritable_skills_dir_fails_loudly() {
    let d = tmpdir("ro-skills");
    let skills = d.0.join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    test_home::set_dir_mode(&skills, 0o555);
    let r = install(&d.0);
    test_home::set_dir_mode(&skills, 0o755);
    let e = r
        .expect_err("`skills/` 不可写时必须报错，不许返回「写了 0 个」的 Ok")
        .said;
    assert!(
        e.contains("Permission denied")
            || e.contains("失败")
            || e.contains("拒绝")
            || e.contains("denied"),
        "错误里要留下**原因**。实得：{e}"
    );
}

/// ★ 装完就能跑：`scripts/` 下的必须可执行；不带 shebang 的说明书**不许**被标成可执行。
/// 装完钩子诊断找的那个入口（`<skills 根>/<PROGRAM>/scripts/<PROGRAM>`）就是装出去的那一份。
#[cfg(unix)]
#[test]
fn deployed_scripts_are_executable() {
    use std::os::unix::fs::PermissionsExt;
    let t = tmpdir("exec");
    install(&t.0).expect("部署");
    let skills = t.0.join("skills");
    for p in [
        skills.join("cc-bus/scripts/cc-bus"),
        skills.join("cc-bus/scripts/cc-bus-send.sh"),
    ] {
        let mode = std::fs::metadata(&p).unwrap().permissions().mode();
        assert!(
            mode & 0o111 != 0,
            "{} 装完不可执行（mode={mode:o}）",
            p.display()
        );
    }
    let program = super::test_support::BUS.name;
    assert!(skills.join(program).join("scripts").join(program).is_file());
    for doc in ["ccm/SKILL.md", "cc-bus/SKILL.md"] {
        let mode = std::fs::metadata(skills.join(doc))
            .unwrap()
            .permissions()
            .mode();
        assert!(mode & 0o111 == 0, "{doc} 不是脚本，却被标成了可执行");
    }
}

/// ★ 装之前先读装记录：读不懂（比格式下限老的第 1 · 2 版 · 更新的格式 · 坏了）⇒ 装（`ccm-skill-install` 那一路）·
/// 换进落点时一并装都整趟不装：skills 根一个文件没写、装记录原文逐字节不动，回装记录读不懂那一句（比下限老的说格式太老）。
#[test]
fn an_unreadable_ledger_stops_the_whole_install_before_any_write() {
    let t = tmpdir("ledger-first");
    let ledger = t.0.join(relay_route_core::SKILL_LEDGER_REL);
    std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
    let skills = t.0.join("skills");
    let own = crate::platform::fs::Own::issue_at(&t.0);
    for (what, raw, older) in [
        ("第 1 版", br#"{"v":1,"installs":{}}"#.to_vec(), true),
        ("第 2 版", br#"{"version":2,"installs":{}}"#.to_vec(), true),
        (
            "更新的格式",
            br#"{"version":99,"installs":{}}"#.to_vec(),
            false,
        ),
        ("坏了", b"not json".to_vec(), false),
    ] {
        std::fs::write(&ledger, &raw).unwrap();
        let e = install_recorded(&FilesHere, &own, &full(), &skills)
            .expect_err(&format!("{what}：装记录读不懂还装了"));
        let want = super::super::skill_ledger::load_at(&ledger)
            .expect_err("装记录读不懂")
            .said;
        assert_eq!(e.said, want, "{what}：回的不是装记录那一句");
        if older {
            assert!(
                copy_core::copy_matches("beSkillLedger.read.older", &e.said),
                "{what}：{}",
                e.said
            );
        }
        let placed = after_place_at(&FilesHere, &own, Ok(full()), Ok(skills.clone()));
        assert_eq!(
            placed,
            deploy_contract::SkillsPlaced::Failed { why: want.clone() },
            "{what}"
        );
        assert!(!skills.exists(), "{what}：skills 根被写了");
        assert_eq!(
            std::fs::read(&ledger).unwrap(),
            raw,
            "{what}：装记录原文被动了"
        );
    }
}

/// 家目录说不出 ⇒ 装之前读装记录那一下与装记录写口回同一句（路径只在装记录那一处取），skills 根一个文件没写。
#[test]
fn no_home_says_the_ledger_sentence_on_both_read_and_write() {
    let t = tmpdir("ledger-no-home");
    let skills = t.0.join("skills");
    let own = crate::platform::fs::Own::issue_with(&|_| None);
    let read = install_recorded(&FilesHere, &own, &full(), &skills).expect_err("没有家目录还装了");
    let root_of = |_: Option<&str>, _: Option<&str>| Ok(Some(skills.clone()));
    let req: super::super::skill_ledger::RecordReq = crate::wire::typed::take(&serde_json::json!({
        "op": "add", "name": "x",
        "files": {"SKILL.md": {"digest": "0000000000000001", "created": true}}
    }))
    .unwrap();
    let write =
        super::super::skill_ledger::record_at(&own, &root_of, &req).expect_err("没有家目录还记了");
    assert_eq!(read.said, write.said, "读口与写口说的不是同一句");
    assert!(
        copy_core::copy_matches("beSkillLedger.path.noHome", &read.said),
        "{}",
        read.said
    );
    assert!(!skills.exists(), "skills 根被写了");
}

/// 部署那一趟装上了、却没记进装记录（装记录读不懂）⇒ 那一格说没装成（没记的以后卸不掉），不说「装上了」。
#[test]
fn a_place_trip_that_cannot_record_says_it_did_not_install() {
    let t = tmpdir("place-unrecorded");
    let ledger = t.0.join(relay_route_core::SKILL_LEDGER_REL);
    std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
    std::fs::write(&ledger, b"not json").unwrap();
    let own = crate::platform::fs::Own::issue_at(&t.0);
    let got = after_place_at(&FilesHere, &own, Ok(full()), Ok(t.0.join("skills")));
    assert!(
        matches!(got, deploy_contract::SkillsPlaced::Failed { .. }),
        "{got:?}"
    );
}

/// 写到 cc-bus 那一份就写不成的门（别的照真盘写）。
use crate::common::said::Said;

struct FailsAtBus;
impl Door for FailsAtBus {
    fn home(&self, r: cmd_wire::files::HomeReq) -> Result<cmd_wire::files::FilesPathReply, Said> {
        FilesHere.home(r)
    }
    fn stat(&self, r: cmd_wire::files::StatReq) -> Result<cmd_wire::files::StatReply, Said> {
        FilesHere.stat(r)
    }
    fn ls(&self, r: cmd_wire::files::LsReq) -> Result<cmd_wire::files::LsReply, Said> {
        FilesHere.ls(r)
    }
    fn peek(
        &self,
        r: cmd_wire::files::FilesPeekReq,
    ) -> Result<cmd_wire::files::FilesPeekReply, Said> {
        FilesHere.peek(r)
    }
    fn put(&self, r: cmd_wire::files::FilesPutReq) -> Result<cmd_wire::files::FilesPutReply, Said> {
        if serde_json::to_string(&r).unwrap().contains("cc-bus") {
            return Err(Said::new("io_failed", "写不进"));
        }
        FilesHere.put(r)
    }
    fn delete(
        &self,
        r: cmd_wire::files::FilesDeleteReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        FilesHere.delete(r)
    }
    fn copy(
        &self,
        r: cmd_wire::files::FilesCopyReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        FilesHere.copy(r)
    }
    fn mkdir(
        &self,
        r: cmd_wire::files::FilesMkdirReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        FilesHere.mkdir(r)
    }
    fn link(
        &self,
        r: cmd_wire::files::FilesLinkReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        FilesHere.link(r)
    }
    fn rename_to(
        &self,
        r: cmd_wire::files::FilesRenameReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        FilesHere.rename_to(r)
    }
    fn chmod(
        &self,
        r: cmd_wire::files::FilesChmodReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        FilesHere.chmod(r)
    }
}

/// ★ 装到一半写不成（第三份 cc-bus）⇒ 回的那一句列出这一趟已写下的那几份（前两份的文件）。
#[test]
fn a_half_done_install_lists_what_it_already_wrote() {
    let t = tmpdir("ccm-half");
    let e = install_at(
        &FailsAtBus,
        &t.0.join("skills"),
        &|_| Ok(Default::default()),
    )
    .expect_err("cc-bus 那一份写不进");
    let written: Vec<String> = all_files()
        .into_iter()
        .filter(|f| !f.starts_with("cc-bus/"))
        .collect();
    assert!(!written.is_empty());
    for f in &written {
        assert!(e.said.contains(f.as_str()), "{f} 没列出来：{}", e.said);
    }
}
