//! 派活与收活（不要真 X、不起真会话）：起 · 停会话、关屏、投句都换成记账的替身；家由夹具占着。

use super::*;
use backend_screens::home::{Facts, Home};
use cmd_wire::screens::{ScreenTaskDoneReq, ScreenTaskReq, ScreenVerdict};
use std::sync::Mutex;

const OPENED: i64 = 1_700_000_000_000;

fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::scratch(&format!("t{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let d = data.to_string_lossy().into_owned();
    let own = Own::issue_with(&move |k| (k == "CCM_DATA_DIR").then(|| d.clone()));
    (own, data)
}

/// 占一块屏的家、写好事实（主人 `owner`，空 ＝ 没有）。
fn screen(own: &Own, id: &str, owner: &str) -> Home {
    let home = Home::claim(own, id).unwrap();
    home.write_facts(&Facts {
        id: id.into(),
        display: 996,
        width: 100,
        height: 100,
        owner: owner.into(),
        pid: std::process::id(),
        opened_ms: OPENED,
        ..Facts::default()
    })
    .unwrap();
    home
}

const SKILL: &[(&str, &[u8])] = &[("SKILL.md", b"---\nname: ccm-screens\n---\nbody\n")];
const SID: &str = "11111111-2222-3333-4444-555555555555";
const ME: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

/// 起会话那一下的替身：记下收到的，回 `SID`（`fail` ⇒ 回失败）。
#[derive(Default)]
struct Starts(
    Mutex<Vec<(std::path::PathBuf, Option<String>, Option<String>)>>,
    /// 交过去的第一句（简报）。
    Mutex<Vec<String>>,
);

impl Starts {
    fn start(&self, fail: bool) -> impl FnOnce(Start<'_>) -> Result<String, Said> + '_ {
        move |s| {
            self.0.lock().unwrap().push((
                s.cwd.to_path_buf(),
                s.alias.map(str::to_string),
                s.model.map(str::to_string),
            ));
            self.1.lock().unwrap().push(s.prompt);
            if fail {
                Err(Said::new("start_failed", "nope".to_string()))
            } else {
                Ok(SID.to_string())
            }
        }
    }
}

/// 投句的替身：记下投给谁 · 编号 · 那一句（`fail` ⇒ 回失败）。
#[derive(Default)]
struct Puts(Mutex<Vec<(String, String, String)>>);

impl Puts {
    fn put(&self, fail: bool) -> impl Fn(&str, &str, &str) -> Result<(), Said> + '_ {
        move |sid, id, line| {
            self.0
                .lock()
                .unwrap()
                .push((sid.to_string(), id.to_string(), line.to_string()));
            if fail {
                Err(Said::new("failed", "nope".to_string()))
            } else {
                Ok(())
            }
        }
    }
    fn all(&self) -> Vec<(String, String, String)> {
        self.0.lock().unwrap().clone()
    }
}

fn no_close(_: &str) -> Result<(), Said> {
    panic!("起成了不收屏")
}

fn no_stop(_: &str) -> Result<(), Said> {
    panic!("起成了 · 没起来都不停会话")
}

fn with_operator(own: &Own, id: &str) {
    let starts = Starts::default();
    start_operator(
        own,
        id,
        None,
        5,
        ("ccm-screens", SKILL),
        starts.start(false),
        no_stop,
        no_close,
    )
    .unwrap();
}

fn ask(id: &str, goal: &str, from: Option<&str>) -> ScreenTaskReq {
    ScreenTaskReq {
        machine: cmd_wire::Machine::local(),
        screen: id.into(),
        goal: goal.into(),
        params: [("who".to_string(), "Bob".to_string())]
            .into_iter()
            .collect(),
        within_min: Some(7),
        from: from.map(str::to_string),
    }
}

fn op_dir(data: &std::path::Path, id: &str) -> std::path::PathBuf {
    data.join("screens").join(id).join("operator")
}

fn task_dir(data: &std::path::Path, id: &str, n: u32) -> std::path::PathBuf {
    data.join("screens")
        .join(id)
        .join("tasks")
        .join(n.to_string())
}

#[test]
fn starting_the_operator_lays_out_its_dir_and_records_its_sid() {
    let (own, data) = sandbox("start");
    let _home = screen(&own, "s1", "");
    let starts = Starts::default();
    let sid = start_operator(
        &own,
        "s1",
        None,
        5,
        ("ccm-screens", SKILL),
        starts.start(false),
        no_stop,
        no_close,
    )
    .unwrap();
    assert_eq!(sid, SID);
    let dir = op_dir(&data, "s1");
    let skill_dir = dir.join("ccm-screens");
    assert_eq!(
        *starts.1.lock().unwrap(),
        vec![copy_text(
            "beScreens.operator.brief",
            &[
                ("screen", "s1"),
                ("skill", &skill_dir.display().to_string())
            ],
        )],
        "第一句是简报：带屏名与 skill 的路径"
    );
    assert_eq!(
        std::fs::read(skill_dir.join("SKILL.md")).unwrap(),
        SKILL[0].1
    );
    let got = starts.0.lock().unwrap().clone();
    assert_eq!(got, vec![(dir.clone(), None, Some("sonnet".to_string()))]);
    assert_eq!(
        operator_of(&own, "s1").map(|o| o.sid),
        Some(SID.to_string())
    );
    assert_eq!(super::super::list(&own)[0].operator.as_deref(), Some(SID));
}

#[test]
fn an_alias_picks_the_model_so_none_is_passed() {
    let (own, data) = sandbox("alias");
    let _home = screen(&own, "s2", "");
    let starts = Starts::default();
    start_operator(
        &own,
        "s2",
        Some("cch"),
        5,
        ("ccm-screens", SKILL),
        starts.start(false),
        no_stop,
        no_close,
    )
    .unwrap();
    let got = starts.0.lock().unwrap().clone();
    assert_eq!(
        got,
        vec![(op_dir(&data, "s2"), Some("cch".to_string()), None)]
    );
}

#[test]
fn a_screen_without_an_operator_lists_none() {
    let (own, _) = sandbox("none");
    let _home = screen(&own, "s3", "");
    assert_eq!(super::super::list(&own)[0].operator, None);
    assert_eq!(operator_of(&own, "s3"), None);
}

#[test]
fn an_operator_that_does_not_start_closes_the_screen_and_says_why() {
    let (own, data) = sandbox("fail");
    let _home = screen(&own, "s4", "");
    let starts = Starts::default();
    let closed = Mutex::new(Vec::<String>::new());
    let e = start_operator(
        &own,
        "s4",
        None,
        5,
        ("ccm-screens", SKILL),
        starts.start(true),
        no_stop,
        |id| {
            closed.lock().unwrap().push(id.to_string());
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some(OPERATOR_FAILED));
    assert_eq!(
        e.raw.as_deref(),
        Some("start_failed: nope"),
        "原话照带：{e:?}"
    );
    assert_eq!(closed.into_inner().unwrap(), vec!["s4".to_string()]);
    assert!(!data.join("screens/s4/tasks/operator.json").exists());
}

#[test]
fn stopping_stops_the_recorded_sid_or_nothing() {
    let (own, _) = sandbox("stop");
    let _home = screen(&own, "s5", "");
    let stopped = Mutex::new(Vec::<String>::new());
    stop_operator(&own, "s5", |sid| {
        stopped.lock().unwrap().push(sid.to_string());
        Ok(())
    });
    assert!(
        stopped.lock().unwrap().is_empty(),
        "没有操作者 ⇒ 一下都不叫"
    );
    with_operator(&own, "s5");
    stop_operator(&own, "s5", |sid| {
        stopped.lock().unwrap().push(sid.to_string());
        Err(Said::new("failed", "gone".to_string()))
    });
    assert_eq!(stopped.into_inner().unwrap(), vec![SID.to_string()]);
}

#[test]
fn a_task_goes_to_the_operator_with_a_receipt() {
    let (own, data) = sandbox("task");
    let _home = screen(&own, "s6", ME);
    with_operator(&own, "s6");
    let puts = Puts::default();
    let t = task(
        &own,
        &ask("s6", "type hi into Note", None),
        9,
        puts.put(false),
    )
    .unwrap();
    assert_eq!((t.task, t.operator.as_str()), (1, SID));
    let got = puts.all();
    assert_eq!(got.len(), 1);
    let (to, id, line) = &got[0];
    assert_eq!(to, SID);
    assert_eq!(id, &format!("screens-task-s6-{OPENED}-1"));
    let within = copy_text(
        "beScreens.task.within",
        &[("dur", &copy_core::format_duration(7 * 60_000))],
    );
    let param = copy_text("beScreens.task.param", &[("name", "who"), ("value", "Bob")]);
    let want = copy_text(
        "beScreens.task.ask",
        &[
            ("screen", "s6"),
            ("task", "1"),
            ("goal", "type hi into Note"),
            ("params", &param),
            ("within", &within),
            ("dir", &task_dir(&data, "s6", 1).display().to_string()),
        ],
    );
    assert_eq!(
        line, &want,
        "投给操作者的那一句：目标 · 参数 · 期限 · 回执号 · 目录"
    );
    let rec: serde_json::Value =
        serde_json::from_slice(&std::fs::read(task_dir(&data, "s6", 1).join("task.json")).unwrap())
            .unwrap();
    assert_eq!(rec["from"], ME, "没给 from ⇒ 屏的主人");
    let t2 = task(&own, &ask("s6", "again", Some(SID)), 10, puts.put(false)).unwrap();
    assert_eq!(t2.task, 2);
    let rec2: serde_json::Value =
        serde_json::from_slice(&std::fs::read(task_dir(&data, "s6", 2).join("task.json")).unwrap())
            .unwrap();
    assert_eq!(rec2["from"], SID);
}

#[test]
fn a_task_is_refused_without_an_operator_a_goal_or_a_screen() {
    let (own, data) = sandbox("refuse");
    let _home = screen(&own, "s7", ME);
    let puts = Puts::default();
    let e = task(&own, &ask("s7", "x", None), 9, puts.put(false)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some(NO_OPERATOR));
    assert!(puts.all().is_empty());
    assert!(!task_dir(&data, "s7", 1).exists());
    with_operator(&own, "s7");
    let e = task(&own, &ask("s7", "  ", None), 9, puts.put(false)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let e = task(&own, &ask("nope", "x", None), 9, puts.put(false)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("no_screen"));
    assert!(puts.all().is_empty());
}

#[test]
fn a_task_that_cannot_be_put_fails_and_keeps_its_number() {
    let (own, data) = sandbox("putfail");
    let _home = screen(&own, "s8", ME);
    with_operator(&own, "s8");
    let puts = Puts::default();
    let e = task(&own, &ask("s8", "x", None), 9, puts.put(true)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("failed"));
    assert!(task_dir(&data, "s8", 1).join("task.json").exists());
    let t = task(&own, &ask("s8", "y", None), 9, puts.put(false)).unwrap();
    assert_eq!(t.task, 2, "号不复用");
}

/// 摆两张截图 · 一份 steps.json · 一份 sop.md，交回它们的路径。
fn evidence(tag: &str) -> (Vec<String>, String, String) {
    let dir = test_home::scratch(&format!("e{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("b")).unwrap();
    let a = dir.join("shot.png");
    let b = dir.join("b").join("shot.png");
    std::fs::write(&a, b"PNG-A").unwrap();
    std::fs::write(&b, b"PNG-B").unwrap();
    let steps = dir.join("steps.json");
    std::fs::write(&steps, b"{\"steps\":[]}").unwrap();
    let sop = dir.join("sop.md");
    std::fs::write(&sop, b"# sop\n").unwrap();
    (
        vec![a.display().to_string(), b.display().to_string()],
        steps.display().to_string(),
        sop.display().to_string(),
    )
}

fn done(id: &str, n: u32, shots: Vec<String>, steps: &str, sop: &str) -> ScreenTaskDoneReq {
    ScreenTaskDoneReq {
        machine: cmd_wire::Machine::local(),
        screen: id.into(),
        task: n,
        verdict: ScreenVerdict::Done,
        summary: "Note says hi".into(),
        steps: vec!["clicked Note".into(), "typed hi".into()],
        shots,
        steps_json: Some(steps.into()),
        sop: Some(sop.into()),
    }
}

fn five(data: &std::path::Path, id: &str, n: u32) -> Vec<(String, Vec<u8>)> {
    let d = task_dir(data, id, n);
    let mut v = Vec::new();
    for name in ["task.json", "report.md", "steps.json", "sop.md"] {
        v.push((
            name.to_string(),
            std::fs::read(d.join(name)).unwrap_or_default(),
        ));
    }
    // 证据里两张同名截图：头一张照原名，第二张前面加序号（不列目录：只读这两个名字）。
    for s in ["shot.png", "2-shot.png"] {
        if let Ok(b) = std::fs::read(d.join("shots").join(s)) {
            v.push((format!("shots/{s}"), b));
        }
    }
    v
}

#[test]
fn reporting_back_writes_five_things_and_tells_who_asked() {
    let (own, data) = sandbox("done");
    let _home = screen(&own, "s9", ME);
    with_operator(&own, "s9");
    let puts = Puts::default();
    task(&own, &ask("s9", "x", None), 9, puts.put(false)).unwrap();
    let (shots, steps, sop) = evidence("done");
    let r = task_done(
        &own,
        &done("s9", 1, shots, &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap();
    let dir = task_dir(&data, "s9", 1);
    assert_eq!(r.dir, dir.display().to_string());
    assert_eq!(r.report, dir.join("report.md").display().to_string());
    assert_eq!(r.told.as_deref(), Some(ME));
    let got = five(&data, "s9", 1);
    let names: Vec<_> = got.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.len(), 6, "{names:?}");
    let byte = |n: &str| {
        got.iter()
            .find(|(k, _)| k == n)
            .map(|(_, b)| b.clone())
            .unwrap()
    };
    let shot_bytes: Vec<Vec<u8>> = got
        .iter()
        .filter(|(n, _)| n.starts_with("shots/"))
        .map(|(_, b)| b.clone())
        .collect();
    assert_eq!(shot_bytes.len(), 2, "重名的两张都在：{names:?}");
    assert!(shot_bytes.contains(&b"PNG-A".to_vec()) && shot_bytes.contains(&b"PNG-B".to_vec()));
    assert_eq!(byte("steps.json"), b"{\"steps\":[]}");
    assert_eq!(byte("sop.md"), b"# sop\n");
    let report = String::from_utf8(byte("report.md")).unwrap();
    let step = |n: &str, t: &str| copy_text("beScreens.task.reportStep", &[("n", n), ("step", t)]);
    let shot = |n: &str| {
        copy_text(
            "beScreens.task.reportShot",
            &[("path", &dir.join("shots").join(n).display().to_string())],
        )
    };
    let want = copy_text(
        "beScreens.task.report",
        &[
            ("screen", "s9"),
            ("task", "1"),
            ("goal", "x"),
            ("verdict", &copy_text("beScreens.verdict.done", &[])),
            ("summary", "Note says hi"),
            (
                "steps",
                &[step("1", "clicked Note"), step("2", "typed hi")].join("\n"),
            ),
            ("shots", &[shot("shot.png"), shot("2-shot.png")].join("\n")),
        ],
    );
    assert_eq!(report, want, "report.md：结论 · 一句 · 步骤 · 截图路径");
    let rec: serde_json::Value = serde_json::from_slice(&byte("task.json")).unwrap();
    assert_eq!(rec["done"]["summary"], "Note says hi");
    let told = puts.all().last().cloned().unwrap();
    assert_eq!(told.0, ME);
    assert_eq!(told.1, format!("screens-done-s9-{OPENED}-1"));
    let want = copy_text(
        "beScreens.task.done",
        &[
            ("screen", "s9"),
            ("task", "1"),
            ("verdict", &copy_text("beScreens.verdict.done", &[])),
            ("summary", "Note says hi"),
            ("report", &r.report),
            ("dir", &r.dir),
        ],
    );
    assert_eq!(told.2, want, "投回发起会话的那一句带 report.md 与目录");
}

#[test]
fn reporting_twice_or_an_unknown_task_is_refused_and_touches_nothing() {
    let (own, data) = sandbox("twice");
    let _home = screen(&own, "s10", ME);
    with_operator(&own, "s10");
    let puts = Puts::default();
    task(&own, &ask("s10", "x", None), 9, puts.put(false)).unwrap();
    let (shots, steps, sop) = evidence("twice");
    task_done(
        &own,
        &done("s10", 1, shots.clone(), &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap();
    let before = five(&data, "s10", 1);
    let e = task_done(
        &own,
        &done("s10", 1, shots.clone(), &steps, &sop),
        21,
        puts.put(false),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some(TASK_CLOSED));
    assert_eq!(five(&data, "s10", 1), before);
    let e = task_done(
        &own,
        &done("s10", 9, shots, &steps, &sop),
        21,
        puts.put(false),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some(NO_TASK));
}

#[test]
fn an_unreadable_shot_writes_nothing() {
    let (own, data) = sandbox("bad");
    let _home = screen(&own, "s11", ME);
    with_operator(&own, "s11");
    let puts = Puts::default();
    task(&own, &ask("s11", "x", None), 9, puts.put(false)).unwrap();
    let dir = task_dir(&data, "s11", 1);
    let rec = std::fs::read(dir.join("task.json")).unwrap();
    let (mut shots, steps, sop) = evidence("bad");
    shots.push("/nonexistent/ccm-screens-no-such.png".into());
    let e = task_done(
        &own,
        &done("s11", 1, shots, &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    for gone in ["shots", "steps.json", "sop.md", "report.md"] {
        assert!(!dir.join(gone).exists(), "{gone} 不该在");
    }
    assert_eq!(std::fs::read(dir.join("task.json")).unwrap(), rec);
}

#[test]
fn nobody_to_tell_or_a_failed_put_still_keeps_the_report() {
    let (own, data) = sandbox("quiet");
    let _home = screen(&own, "s12", "");
    with_operator(&own, "s12");
    let puts = Puts::default();
    task(&own, &ask("s12", "x", None), 9, puts.put(false)).unwrap();
    let n_before = puts.all().len();
    let (shots, steps, sop) = evidence("quiet");
    let r = task_done(
        &own,
        &done("s12", 1, shots.clone(), &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap();
    assert_eq!(r.told, None);
    assert_eq!(puts.all().len(), n_before, "没有发起会话 ⇒ 不投");
    assert!(task_dir(&data, "s12", 1).join("report.md").exists());

    task(&own, &ask("s12", "y", Some(ME)), 9, puts.put(false)).unwrap();
    let r = task_done(
        &own,
        &done("s12", 2, shots, &steps, &sop),
        20,
        puts.put(true),
    )
    .unwrap();
    assert_eq!(r.told, None);
    assert!(task_dir(&data, "s12", 2).join("report.md").exists());
}

#[test]
fn recordings_go_to_the_operator_then_the_owner() {
    let (own, _) = sandbox("deliver");
    let _a = screen(&own, "s13", ME);
    let _b = screen(&own, "s14", "");
    assert_eq!(deliver_to(&own, "s13").as_deref(), Some(ME));
    assert_eq!(deliver_to(&own, "s14"), None);
    with_operator(&own, "s13");
    assert_eq!(deliver_to(&own, "s13").as_deref(), Some(SID));
}

#[test]
fn closing_the_home_clears_the_operator_and_tasks_layers() {
    let (own, data) = sandbox("clear");
    let home = screen(&own, "s15", ME);
    with_operator(&own, "s15");
    let puts = Puts::default();
    task(&own, &ask("s15", "x", None), 9, puts.put(false)).unwrap();
    let (shots, steps, sop) = evidence("clear");
    task_done(
        &own,
        &done("s15", 1, shots, &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap();
    let at = data.join("screens").join("s15");
    assert!(at.join("tasks/1/shots").is_dir() && at.join("operator/ccm-screens").is_dir());
    home.clear();
    assert!(!at.exists(), "家整个不在");
}

#[test]
fn an_operator_that_starts_but_cannot_be_recorded_is_stopped() {
    let (own, data) = sandbox("record");
    let _home = screen(&own, "s16", "");
    // `tasks/` 换成一份文件：记 `operator.json` 那一下必然不成。
    let tasks = data.join("screens/s16/tasks");
    std::fs::remove_dir(&tasks).unwrap();
    std::fs::write(&tasks, b"x").unwrap();
    let starts = Starts::default();
    let stopped = Mutex::new(Vec::<String>::new());
    let e = start_operator(
        &own,
        "s16",
        None,
        5,
        ("ccm-screens", SKILL),
        starts.start(false),
        |sid| {
            stopped.lock().unwrap().push(sid.to_string());
            Ok(())
        },
        |_| Ok(()),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some(OPERATOR_FAILED));
    assert_eq!(stopped.into_inner().unwrap(), vec![SID.to_string()]);
}

#[test]
fn a_stopped_operator_is_no_longer_the_operator() {
    let (own, _) = sandbox("stopped");
    let _home = screen(&own, "s17", ME);
    with_operator(&own, "s17");
    stop_operator(&own, "s17", |_| Ok(()));
    assert_eq!(operator_of(&own, "s17"), None);
    assert_eq!(
        deliver_to(&own, "s17").as_deref(),
        Some(ME),
        "停了 ⇒ 录制退回投主人"
    );
}

#[test]
fn a_relative_evidence_path_is_refused() {
    let (own, data) = sandbox("rel");
    let _home = screen(&own, "s18", ME);
    with_operator(&own, "s18");
    let puts = Puts::default();
    task(&own, &ask("s18", "x", None), 9, puts.put(false)).unwrap();
    let (_, steps, sop) = evidence("rel");
    let e = task_done(
        &own,
        &done("s18", 1, vec!["shots/a.png".into()], &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    assert!(!task_dir(&data, "s18", 1).join("report.md").exists());
}

/// 造链接用的是 unix 那一口 ⇒ 只在 unix 上编（Windows 交叉编译 winchk-backend 不收它）。
#[cfg(unix)]
#[test]
fn clearing_does_not_follow_a_linked_operator_dir() {
    let (own, data) = sandbox("link");
    let home = screen(&own, "s19", "");
    let outside = test_home::scratch("tlink-outside");
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
    let op = data.join("screens/s19/operator");
    std::fs::remove_dir(&op).unwrap();
    std::os::unix::fs::symlink(&outside, &op).unwrap();
    home.clear();
    assert!(outside.join("keep.txt").exists(), "链接指着的那份不动");
    assert!(!data.join("screens/s19").exists());
}

/// 声明表那一行此刻写的版本。
fn declared_version(d: &relay_route_core::Decl<relay_route_core::State>) -> u64 {
    match d.row.format {
        relay_route_core::Format::Json { version, .. } => u64::from(version),
        relay_route_core::Format::Foreign => panic!("{} 不是带版本的 JSON", d.row.rel),
    }
}

/// 把盘上那一份的 `version` 改成比声明新一版。
fn bump(path: &std::path::Path, version: u64) {
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    v["version"] = serde_json::json!(version + 1);
    std::fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
}

#[test]
fn both_ledgers_carry_the_declared_version() {
    let (own, data) = sandbox("ver");
    let _home = screen(&own, "s20", ME);
    with_operator(&own, "s20");
    let puts = Puts::default();
    task(&own, &ask("s20", "x", None), 9, puts.put(false)).unwrap();
    let read = |p: std::path::PathBuf| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    };
    let op = read(data.join("screens/s20/tasks/operator.json"));
    assert_eq!(
        op["version"].as_u64(),
        Some(declared_version(&relay_route_core::SCREEN_OPERATOR_FILE))
    );
    let t = read(task_dir(&data, "s20", 1).join("task.json"));
    assert_eq!(
        t["version"].as_u64(),
        Some(declared_version(&relay_route_core::SCREEN_TASK_FILE))
    );
    assert_eq!(
        relay_route_core::file_name_of(relay_route_core::SCREEN_TASK_REPORT_FILE.row.rel),
        "report.md"
    );
}

#[test]
fn a_newer_task_is_not_taken_for_a_missing_one_and_stays_untouched() {
    let (own, data) = sandbox("newtask");
    let _home = screen(&own, "s21", ME);
    with_operator(&own, "s21");
    let puts = Puts::default();
    task(&own, &ask("s21", "x", None), 9, puts.put(false)).unwrap();
    let at = task_dir(&data, "s21", 1).join("task.json");
    bump(&at, declared_version(&relay_route_core::SCREEN_TASK_FILE));
    let before = std::fs::read(&at).unwrap();
    let (shots, steps, sop) = evidence("newtask");
    let e = task_done(
        &own,
        &done("s21", 1, shots, &steps, &sop),
        20,
        puts.put(false),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("failed"), "{e:?}");
    assert_eq!(std::fs::read(&at).unwrap(), before);
    assert!(!task_dir(&data, "s21", 1).join("report.md").exists());
}

#[test]
fn a_newer_operator_record_is_not_taken_for_none_and_stays_untouched() {
    let (own, data) = sandbox("newop");
    let _home = screen(&own, "s22", ME);
    with_operator(&own, "s22");
    let at = data.join("screens/s22/tasks/operator.json");
    bump(
        &at,
        declared_version(&relay_route_core::SCREEN_OPERATOR_FILE),
    );
    let before = std::fs::read(&at).unwrap();
    let puts = Puts::default();
    let e = task(&own, &ask("s22", "x", None), 9, puts.put(false)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("failed"), "{e:?}");
    assert!(puts.all().is_empty(), "读不出操作者 ⇒ 一句都不投");
    assert!(!task_dir(&data, "s22", 1).exists());
    let stopped = Mutex::new(Vec::<String>::new());
    stop_operator(&own, "s22", |sid| {
        stopped.lock().unwrap().push(sid.to_string());
        Ok(())
    });
    assert!(stopped.into_inner().unwrap().is_empty());
    assert_eq!(std::fs::read(&at).unwrap(), before);
}

#[test]
fn a_garbled_operator_record_fails_the_task_and_lists_as_none() {
    let (own, data) = sandbox("garbled");
    let _home = screen(&own, "s23", ME);
    with_operator(&own, "s23");
    let at = data.join("screens/s23/tasks/operator.json");
    std::fs::write(&at, b"not json").unwrap();
    let puts = Puts::default();
    let e = task(&own, &ask("s23", "x", None), 9, puts.put(false)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("failed"), "{e:?}");
    assert!(puts.all().is_empty());
    assert_eq!(operator_of(&own, "s23"), None);
    assert_eq!(deliver_to(&own, "s23").as_deref(), Some(ME));
    assert_eq!(std::fs::read(&at).unwrap(), b"not json");
}
