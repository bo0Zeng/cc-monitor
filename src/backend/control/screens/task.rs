//! 屏的操作者与派活的本体：起 · 收操作者会话（会话本身经调用方交进来的 `start` · `stop` 起停）、
//! `screen-task` 把目标投给操作者、`screen-task-done` 把结论落进 `tasks/<号>/` 再投回发起的会话（投句经 `put`）。
//! 账都在屏的家里：操作者的工作目录、记操作者是哪一条会话的那一份、一件一个目录（[`backend_screens::home`] 的 `operator_dir` · `tasks_dir`）。

use backend_screens as screens;
use cmd_wire::screens::{
    ScreenTaskDone, ScreenTaskDoneReq, ScreenTaskReq, ScreenTasked, ScreenVerdict,
};
use copy_core::copy_text;
use copy_core::said::Said;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::common::own_state::{Doc, Read};
use crate::platform::fs::{Own, OwnPath};

/// 屏没起操作者。
pub const NO_OPERATOR: &str = "no_operator";
/// 起操作者会话没成（屏已收掉）。
pub const OPERATOR_FAILED: &str = "operator_failed";
/// 没有这一号。
pub const NO_TASK: &str = "no_task";
/// 这一件已报过。
pub const TASK_CLOSED: &str = "task_closed";
/// 没给起法别名时操作者用的模型。
pub const OPERATOR_MODEL: &str = "sonnet";

/// `tasks/operator.json` 的声明（读上限 · 版本照表）。
const OPERATOR_DOC: Doc<Operator> = Doc::of(&relay_route_core::SCREEN_OPERATOR_FILE);
/// `tasks/<号>/task.json` 的声明（同上）。
const TASK_DOC: Doc<Task> = Doc::of(&relay_route_core::SCREEN_TASK_FILE);
/// `tasks/<号>/report.md` 的名字（声明表那一行；后端只写不读）。
const REPORT_FILE: &str =
    relay_route_core::file_name_of(relay_route_core::SCREEN_TASK_REPORT_FILE.row.rel);
const SHOTS: &str = "shots";
const STEPS_FILE: &str = "steps.json";
const SOP_FILE: &str = "sop.md";

/// 一件至多交几张截图。
const SHOTS_MAX: usize = 20;

/// 照声明读一份账：不在 ⇒ `None`；读不出来（比声明新 · 超上限 · 读不懂）⇒ 那一句，调用方不覆盖。
fn read_doc<T: serde::de::DeserializeOwned>(
    doc: &Doc<T>,
    path: &std::path::Path,
) -> Result<Option<T>, Said> {
    match doc.read(path) {
        Read::Absent => Ok(None),
        Read::Present(v) => Ok(Some(v)),
        Read::Unreadable(e) => Err(e),
    }
}
/// 操作者交来的证据（截图 · steps.json · sop.md）读的上限。
const EVIDENCE_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 << 20,
    over: cap_core::Over::Reject,
};

/// `tasks/operator.json`：这块屏的操作者会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Operator {
    pub sid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub started_ms: i64,
}

/// `tasks/<号>/task.json`：派的那一件，报了再多 `done` 一节。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub n: u32,
    pub goal: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within_min: Option<u32>,
    /// 发起的会话（空 ＝ 没有）。
    #[serde(default)]
    pub from: String,
    pub asked_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<Done>,
}

/// 操作者报回来的那一节。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub verdict: ScreenVerdict,
    pub summary: String,
    pub steps: Vec<String>,
    /// 拷进 `shots/` 之后的路径。
    pub shots: Vec<String>,
    pub at_ms: i64,
}

/// 起操作者会话那一下要的：工作目录 · 起法别名 · 模型（给了别名 ⇒ 缺，模型由别名定）· 起的时候交的第一句（简报，带 skill 的路径）。
/// 起哪一家由起会话那一侧定（默认的那一家），这里不认家。
pub struct Start<'a> {
    pub cwd: &'a std::path::Path,
    pub alias: Option<&'a str>,
    pub model: Option<&'a str>,
    pub prompt: String,
}

fn no_screen(id: &str) -> Said {
    Said::new(
        super::NO_SCREEN,
        copy_text("beScreens.screen.none", &[("id", id)]),
    )
}

fn failed(said: Said) -> Said {
    let mut s = said;
    if s.code.is_none() {
        s.code = Some("failed".to_string());
    }
    s
}

/// 一层目录：建好（0700）、攥它的锁。
fn locked(own: &Own, dir: &OwnPath) -> Result<crate::platform::fs::OwnLock, Said> {
    own.own_dir(dir)?;
    own.lock(dir)
}

/// 起操作者：写简报与 skill，经 `start` 起会话，记下它的 sid。起不成 ⇒ `close(id)` 收掉这块屏，回 `operator_failed`。
pub fn start_operator(
    own: &Own,
    id: &str,
    alias: Option<&str>,
    now_ms: i64,
    skill: (&str, &[(&str, &[u8])]),
    start: impl FnOnce(Start<'_>) -> Result<String, Said>,
    stop: impl FnOnce(&str) -> Result<(), Said>,
    close: impl FnOnce(&str) -> Result<(), Said>,
) -> Result<String, Said> {
    let got = lay_out(own, id, skill).and_then(|(dir, skill_dir)| {
        let model = alias.is_none().then_some(OPERATOR_MODEL);
        let prompt = copy_text(
            "beScreens.operator.brief",
            &[
                ("screen", id),
                ("skill", &skill_dir.as_path().display().to_string()),
            ],
        );
        start(Start {
            cwd: dir.as_path(),
            alias,
            model,
            prompt,
        })
    });
    // 会话起了、记它没成 ⇒ 先停它，不留没人管的操作者。
    let recorded = got.and_then(|sid| match record(own, id, &sid, alias, now_ms) {
        Ok(()) => Ok(sid),
        Err(e) => {
            if let Err(s) = stop(&sid) {
                tracing::warn!("屏 {id} 的操作者 {sid} 记不下、也没停成：{}", s.logged());
            }
            Err(e)
        }
    });
    let sid = match recorded {
        Ok(sid) => sid,
        Err(e) => {
            if let Err(c) = close(id) {
                tracing::warn!("屏 {id} 起操作者没成，收屏也没成：{}", c.logged());
            }
            let raw = format!(
                "{}: {}{}",
                e.code.as_deref().unwrap_or("failed"),
                e.said,
                e.raw
                    .as_deref()
                    .map(|r| format!("\n{r}"))
                    .unwrap_or_default()
            );
            return Err(Said::new(
                OPERATOR_FAILED,
                copy_text("beScreens.operator.failed", &[("id", id)]),
            )
            .and_raw(Some(&raw)));
        }
    };
    Ok(sid)
}

/// `operator/` 里摆好简报与 skill，交回这个目录。
/// `operator/<skill 名>/` 里摆好 skill 那几份，交回 `(operator/, skill 那个目录)`。
fn lay_out(
    own: &Own,
    id: &str,
    skill: (&str, &[(&str, &[u8])]),
) -> Result<(OwnPath, OwnPath), Said> {
    let dir = screens::home::operator_dir(own, id)?;
    let at = dir.join(skill.0)?;
    let held = locked(own, &at)?;
    for (name, bytes) in skill.1 {
        own.write(&at.join(name)?, &held, bytes)?;
    }
    Ok((dir, at))
}

fn record(own: &Own, id: &str, sid: &str, alias: Option<&str>, now_ms: i64) -> Result<(), Said> {
    let layer = screens::home::tasks_dir(own, id)?;
    let held = locked(own, &layer)?;
    OPERATOR_DOC.write(
        own,
        &layer,
        &held,
        &Operator {
            sid: sid.to_string(),
            alias: alias.map(str::to_string),
            started_ms: now_ms,
        },
    )
}

fn operator_path(own: &Own, id: &str) -> Result<std::path::PathBuf, Said> {
    let layer = screens::home::tasks_dir(own, id)?;
    Ok(layer
        .as_path()
        .join(relay_route_core::file_name_of(OPERATOR_DOC.rel)))
}

/// 这块屏的操作者：没起 ⇒ `None`；`operator.json` 读不出来 ⇒ 那一句（派活照实回、不当没起）。
fn operator_read(own: &Own, id: &str) -> Result<Option<Operator>, Said> {
    read_doc(&OPERATOR_DOC, &operator_path(own, id)?)
}

/// 这块屏的操作者（没起 ⇒ `None`；读不出来也 ⇒ `None`、同一块屏只记一行：列屏 · 盯屏 · 录制投给谁 · 收操作者照没有走，那一份不动）。
pub fn operator_of(own: &Own, id: &str) -> Option<Operator> {
    operator_read(own, id).unwrap_or_else(|e| {
        static SAID: std::sync::Mutex<std::collections::BTreeSet<String>> =
            std::sync::Mutex::new(std::collections::BTreeSet::new());
        let first = SAID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_string());
        if first {
            tracing::warn!("屏 {id} 的操作者那一份读不出来：{}", e.logged());
        }
        None
    })
}

/// 常驻缓存：屏的家目录 → 那一份操作者（上次所知；事实只住 `operator.json`）。常驻盯屏（[`super::watch`]）记，
/// 屏没了那一下靠它知道停谁（屏自己收场会先删 `tasks/`）；screen-close 摘掉它，屏没了那一下就不再停第二次。
static CACHE: std::sync::Mutex<BTreeMap<std::path::PathBuf, Operator>> =
    std::sync::Mutex::new(BTreeMap::new());

fn cache() -> std::sync::MutexGuard<'static, BTreeMap<std::path::PathBuf, Operator>> {
    CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 记进常驻缓存（已有这块屏那一条 ⇒ 不动，回 `false`）。
pub(super) fn remember(own: &Own, id: &str, op: Operator) -> bool {
    let Ok(home) = screens::home::dir_of(own, id) else {
        return false;
    };
    let mut c = cache();
    if c.contains_key(home.as_path()) {
        return false;
    }
    c.insert(home.as_path().to_path_buf(), op);
    true
}

/// 摘掉常驻缓存里这块屏那一条，交回它。
pub(super) fn forget(own: &Own, id: &str) -> Option<Operator> {
    let home = screens::home::dir_of(own, id).ok()?;
    cache().remove(home.as_path())
}

/// 收操作者这一轮：screen-close · 常驻扫一遍 · 屏没了那一下在本进程里一个一个来（不然一边摘了缓存、另一边又记回去，会停第二次）。
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 轮到这一下（见 [`TURN`]）。持着它只调 [`forget`] · [`remember`] · [`reap`] · [`reap_gone`]，别再调 [`stop_operator`]。
pub(super) fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 收操作者（screen-close）：摘掉常驻缓存那一条，照 `operator.json` 交 [`reap`]；没有 ⇒ 一下都不叫。
pub fn stop_operator(own: &Own, id: &str, stop: impl FnOnce(&str) -> Result<(), Said>) {
    let _turn = turn();
    forget(own, id);
    if let Some(o) = operator_of(own, id) {
        reap(own, id, &o, stop);
    }
}

/// 屏收场时收操作者的那一处（屏还在、正要收）：`stop(sid)`；停成了删掉 `operator.json`（之后派活 · 录制不再投给它）；
/// 停不成只记一行，`operator.json` 留着。
pub(super) fn reap(own: &Own, id: &str, o: &Operator, stop: impl FnOnce(&str) -> Result<(), Said>) {
    if let Err(e) = stop(&o.sid) {
        tracing::warn!("屏 {id} 的操作者 {} 没停成：{}", o.sid, e.logged());
        return;
    }
    drop_record(own, id, o);
}

/// 同 [`reap`]，屏已经没了：停不成也只记一行，`operator.json` 照样删（屏不在了，留着只会每扫一遍再停一次）。
pub(super) fn reap_gone(
    own: &Own,
    id: &str,
    o: &Operator,
    stop: impl FnOnce(&str) -> Result<(), Said>,
) {
    if let Err(e) = stop(&o.sid) {
        tracing::warn!(
            "屏 {id} 已没了，它的操作者 {} 没停成（不再试）：{}",
            o.sid,
            e.logged()
        );
    }
    drop_record(own, id, o);
}

/// 删 `operator.json`：只在它记的仍是 `o` 的 sid 时（同名的下一块屏记下的不动）；`tasks/` 已不在 ⇒ 没有要删的。
fn drop_record(own: &Own, id: &str, o: &Operator) {
    let gone = screens::home::tasks_dir(own, id).and_then(|layer| {
        if crate::platform::fs::Ro::symlink_metadata(layer.as_path()).is_err() {
            return Ok(());
        }
        let _held = own.lock(&layer)?;
        let name = relay_route_core::file_name_of(OPERATOR_DOC.rel);
        let now = read_doc(&OPERATOR_DOC, &layer.as_path().join(name))?;
        if now.is_none_or(|now| now.sid != o.sid) {
            return Ok(());
        }
        own.delete_file(&layer.join(name)?)
            .map_err(|e| Said::with_raw(copy_text("beScreens.task.writeFailed", &[]), e))
    });
    if let Err(e) = gone {
        tracing::warn!("屏 {id} 的操作者那一份没删成：{}", e.logged());
    }
}

/// 人录下的那一份投给谁：操作者 ＞ 主人 ＞ 没有。
pub fn deliver_to(own: &Own, id: &str) -> Option<String> {
    operator_of(own, id).map(|o| o.sid).or_else(|| {
        screens::home::find(own, id)
            .map(|f| f.owner)
            .filter(|o| !o.is_empty())
    })
}

fn task_dir(own: &Own, id: &str, n: u32) -> Result<OwnPath, Said> {
    screens::home::tasks_dir(own, id)?.join(&n.to_string())
}

/// 那一件：没有这一号 ⇒ `None`；`task.json` 读不出来 ⇒ 那一句（不当没有、不覆盖）。
fn read_task(own: &Own, id: &str, n: u32) -> Result<Option<Task>, Said> {
    let dir = task_dir(own, id, n)?;
    read_doc(
        &TASK_DOC,
        &dir.as_path()
            .join(relay_route_core::file_name_of(TASK_DOC.rel)),
    )
}

/// `tasks/` 里最大的号（没有 ⇒ 0）。
fn last_n(own: &Own, id: &str) -> u32 {
    let Ok(layer) = screens::home::tasks_dir(own, id) else {
        return 0;
    };
    crate::platform::fs::Ro::read_dir(layer.as_path())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

/// `screen-task`：记一件、投给操作者。`put(sid, 编号, 那一句)`。
pub fn task(
    own: &Own,
    req: &ScreenTaskReq,
    now_ms: i64,
    put: impl Fn(&str, &str, &str) -> Result<(), Said>,
) -> Result<ScreenTasked, Said> {
    let id = req.screen.as_str();
    let facts = screens::home::find(own, id).ok_or_else(|| no_screen(id))?;
    let goal = req.goal.trim();
    if goal.is_empty() {
        return Err(Said::new(
            "bad_args",
            copy_text("beScreens.task.noGoal", &[]),
        ));
    }
    let op = operator_read(own, id).map_err(failed)?.ok_or_else(|| {
        Said::new(
            NO_OPERATOR,
            copy_text("beScreens.task.noOperator", &[("id", id)]),
        )
    })?;
    let layer = screens::home::tasks_dir(own, id)?;
    let held_layer = locked(own, &layer)?;
    let n = last_n(own, id) + 1;
    let dir = layer.join(&n.to_string())?;
    let held = locked(own, &dir)?;
    drop(held_layer);
    let t = Task {
        n,
        goal: goal.to_string(),
        params: req.params.clone(),
        within_min: req.within_min,
        from: req.from.clone().unwrap_or_else(|| facts.owner.clone()),
        asked_ms: now_ms,
        done: None,
    };
    TASK_DOC.write(own, &dir, &held, &t).map_err(failed)?;
    let params = t
        .params
        .iter()
        .map(|(k, v)| copy_text("beScreens.task.param", &[("name", k), ("value", v)]))
        .collect::<Vec<_>>()
        .join("\n");
    let within = t.within_min.map_or_else(
        || copy_text("beScreens.task.noWithin", &[]),
        |m| {
            copy_text(
                "beScreens.task.within",
                &[("dur", &copy_core::format_duration(u64::from(m) * 60_000))],
            )
        },
    );
    let line = copy_text(
        "beScreens.task.ask",
        &[
            ("screen", id),
            ("task", &n.to_string()),
            ("goal", &t.goal),
            ("params", &params),
            ("within", &within),
            ("dir", &dir.as_path().display().to_string()),
        ],
    );
    put(
        &op.sid,
        &format!("screens-task-{id}-{}-{n}", facts.opened_ms),
        &line,
    )
    .map_err(failed)?;
    Ok(ScreenTasked {
        task: n,
        operator: op.sid,
    })
}

/// 交来的那几份（先全读进来）。
struct Evidence {
    shots: Vec<(String, Vec<u8>)>,
    steps: Option<Vec<u8>>,
    sop: Option<Vec<u8>>,
}

fn read_evidence(req: &ScreenTaskDoneReq) -> Result<Evidence, Said> {
    if req.shots.len() > SHOTS_MAX {
        return Err(Said::new(
            "bad_args",
            copy_text(
                "beScreens.task.tooManyShots",
                &[("max", &SHOTS_MAX.to_string())],
            ),
        ));
    }
    let read = |p: &str| {
        // 只收绝对路径：相对路径照谁的工作目录解都会错（后端不在操作者的目录里）。
        if !std::path::Path::new(p).is_absolute() {
            return Err(Said::new(
                "bad_args",
                copy_text("beScreens.task.notAbsolute", &[("path", p)]),
            ));
        }
        crate::platform::fs::Ro::read_capped(p, EVIDENCE_CAP).map_err(|e| {
            Said::new(
                "bad_args",
                copy_text("beScreens.task.unreadable", &[("path", p)]),
            )
            .and_raw(Some(&e.said))
        })
    };
    let mut shots: Vec<(String, Vec<u8>)> = Vec::new();
    for p in &req.shots {
        let bytes = read(p)?;
        let base = std::path::Path::new(p)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("shot")
            .to_string();
        let mut name = base.clone();
        let mut k = 1;
        while shots.iter().any(|(n, _)| *n == name) {
            k += 1;
            name = format!("{k}-{base}");
        }
        shots.push((name, bytes));
    }
    Ok(Evidence {
        shots,
        steps: req.steps_json.as_deref().map(read).transpose()?,
        sop: req.sop.as_deref().map(read).transpose()?,
    })
}

fn verdict_word(v: ScreenVerdict) -> String {
    match v {
        ScreenVerdict::Done => copy_text("beScreens.verdict.done", &[]),
        ScreenVerdict::Failed => copy_text("beScreens.verdict.failed", &[]),
        ScreenVerdict::Unsure => copy_text("beScreens.verdict.unsure", &[]),
    }
}

/// `screen-task-done`：结论落进 `tasks/<号>/`，再投回发起的会话。`put(sid, 编号, 那一句)`。
pub fn task_done(
    own: &Own,
    req: &ScreenTaskDoneReq,
    now_ms: i64,
    put: impl Fn(&str, &str, &str) -> Result<(), Said>,
) -> Result<ScreenTaskDone, Said> {
    let id = req.screen.as_str();
    let facts = screens::home::find(own, id).ok_or_else(|| no_screen(id))?;
    let n = req.task;
    let mut t = read_task(own, id, n).map_err(failed)?.ok_or_else(|| {
        Said::new(
            NO_TASK,
            copy_text(
                "beScreens.task.none",
                &[("id", id), ("task", &n.to_string())],
            ),
        )
    })?;
    if t.done.is_some() {
        return Err(Said::new(
            TASK_CLOSED,
            copy_text("beScreens.task.closed", &[("task", &n.to_string())]),
        ));
    }
    let ev = read_evidence(req)?;
    let dir = task_dir(own, id, n)?;
    let held = own.lock(&dir)?;
    // 攥着锁再看一眼：两次报回同时到，只有先拿到锁的那一次写。
    if read_task(own, id, n)
        .map_err(failed)?
        .is_some_and(|now| now.done.is_some())
    {
        return Err(Said::new(
            TASK_CLOSED,
            copy_text("beScreens.task.closed", &[("task", &n.to_string())]),
        ));
    }
    let mut shot_paths = Vec::new();
    if !ev.shots.is_empty() {
        let sd = dir.join(SHOTS)?;
        let held_shots = locked(own, &sd)?;
        for (name, bytes) in &ev.shots {
            let at = sd.join(name)?;
            own.write(&at, &held_shots, bytes).map_err(failed)?;
            shot_paths.push(at.as_path().display().to_string());
        }
    }
    if let Some(b) = &ev.steps {
        own.write(&dir.join(STEPS_FILE)?, &held, b)
            .map_err(failed)?;
    }
    if let Some(b) = &ev.sop {
        own.write(&dir.join(SOP_FILE)?, &held, b).map_err(failed)?;
    }
    let verdict = verdict_word(req.verdict);
    let steps = req
        .steps
        .iter()
        .enumerate()
        .map(|(k, s)| {
            copy_text(
                "beScreens.task.reportStep",
                &[("n", &(k + 1).to_string()), ("step", s)],
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let shots_text = shot_paths
        .iter()
        .map(|p| copy_text("beScreens.task.reportShot", &[("path", p)]))
        .collect::<Vec<_>>()
        .join("\n");
    let report = copy_text(
        "beScreens.task.report",
        &[
            ("screen", id),
            ("task", &n.to_string()),
            ("goal", &t.goal),
            ("verdict", &verdict),
            ("summary", &req.summary),
            ("steps", &steps),
            ("shots", &shots_text),
        ],
    );
    let report_at = dir.join(REPORT_FILE)?;
    own.write(&report_at, &held, report.as_bytes())
        .map_err(failed)?;
    t.done = Some(Done {
        verdict: req.verdict,
        summary: req.summary.clone(),
        steps: req.steps.clone(),
        shots: shot_paths,
        at_ms: now_ms,
    });
    TASK_DOC.write(own, &dir, &held, &t).map_err(failed)?;
    let dir_text = dir.as_path().display().to_string();
    let report_text = report_at.as_path().display().to_string();
    let told = if t.from.is_empty() {
        None
    } else {
        let line = copy_text(
            "beScreens.task.done",
            &[
                ("screen", id),
                ("task", &n.to_string()),
                ("verdict", &verdict),
                ("summary", &req.summary),
                ("report", &report_text),
                ("dir", &dir_text),
            ],
        );
        match put(
            &t.from,
            &format!("screens-done-{id}-{}-{n}", facts.opened_ms),
            &line,
        ) {
            Ok(()) => Some(t.from.clone()),
            Err(e) => {
                tracing::warn!("屏 {id} 第 {n} 件的结论没投回 {}：{}", t.from, e.logged());
                None
            }
        }
    };
    Ok(ScreenTaskDone {
        dir: dir_text,
        report: report_text,
        told,
    })
}

#[cfg(test)]
#[path = "../../../../tests/backend/screens/task_tests.rs"]
mod tests;
