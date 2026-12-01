//! **这台的偏好**的值域（[`check`]）、整份写（[`write`]）、带值域的读（[`read_at`] · [`read_now`]），帧面那两条命令（`prefs-read` · `prefs-set`）与起会话要的那几样。
//! 那份文件的形状、形状上的界与共用读住 `common/machine_prefs.rs`。
//!
//! - 谁决定写：只有本模块的 [`answer_set`]（帧面 `prefs-set` ＋ 派生的 CLI 面）；前端从不碰这个文件。
//! - 读不懂：不写回，`prefs-set` 也拒（不拿空的盖掉原文）。
//! - 要启动命令 · 模型 · 权限档 · 目录那几格的一律经这里的读：过不了值域 ⇒ 读不懂、照缺省用。

use crate::common::machine_prefs::{self as shape, path_in, Loaded, Prefs};
use crate::common::said::Said;
use crate::platform::Own;
use copy_core::copy_text;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 值域：先过形状上的界（[`shape::bounds`]），再判启动命令过全仓那一张命令片段白名单 · 模型名过 `model_name_ok` ·
/// 数据目录 · pb 目录 · 计划目录是绝对路径。读的时候判（[`read_at`]）、写之前也判（`prefs-set`）。
/// 几格同时不对时报头一个：形状上的界那几格排在值域前面。
pub fn check(p: &Prefs) -> Result<(), String> {
    shape::bounds(p)?;
    for (kind, l) in &p.launchers {
        // 偏好存在这一台、只在这一台起会话时用 ⇒ 照这一台的平台认。
        if let Some(c) = shell_quote_core::launcher_refused_char(
            l,
            crate::platform::shell::LOCAL_TERMINAL_IS_POWERSHELL,
        ) {
            return Err(format!("`launchers.{kind}` has {c:?}"));
        }
    }
    for (acct, m) in &p.models {
        if acct.is_empty() || !shell_quote_core::model_name_ok(m) {
            return Err(format!("`models.{acct}` is not a model name: {m:?}"));
        }
    }
    for (kind, d) in &p.agent_homes {
        if !agent_home_ok(d) {
            return Err(format!(
                "`agentHomes.{kind}` is not an absolute path: {d:?}"
            ));
        }
    }
    if let Some(d) = p.pb_dir.as_deref().filter(|d| !agent_home_ok(d)) {
        return Err(format!("`pbDir` is not an absolute path: {d:?}"));
    }
    if let Some(d) = p.plan_dirs.iter().find(|d| !agent_home_ok(d)) {
        return Err(format!(
            "`planDirs` holds a path that is not absolute: {d:?}"
        ));
    }
    Ok(())
}

/// 数据目录 · pb 路径 · 计划目录那几格的值域：非空、绝对路径。
fn agent_home_ok(d: &str) -> bool {
    !d.trim().is_empty() && Path::new(d.trim()).is_absolute()
}

/// 读一次 `path`（共用读 ＋ 值域）：共用读读得懂、过不了值域 ⇒ 读不懂（那一句同共用读读不懂的那一句，原话是哪一格不对）。
pub fn read_at(path: &Path) -> Loaded {
    match shape::read_at(path) {
        Loaded::Present(p) => match check(&p) {
            Ok(()) => Loaded::Present(p),
            Err(why) => Loaded::Unreadable(Said::with_raw(
                copy_text(
                    "beOwnState.read.notJson",
                    &[("path", &path.display().to_string())],
                ),
                why,
            )),
        },
        other => other,
    }
}

/// 要用的那一刻调它：现解路径、现读盘（共用读 ＋ 值域）。家目录说不出 ⇒ 当没有。
pub fn read_now() -> Loaded {
    shape::path_now().map_or(Loaded::Absent, |p| read_at(&p))
}

/// 整份写（经 `Own` 原子写、拿 `~/.cc-monitor` 那把目录锁）。只有 `prefs-set` 写。
pub fn write(own: &Own, p: &Prefs) -> Result<(), Said> {
    let dir = own.home_dir()?;
    own.ensure_dir(&dir).map_err(|e| {
        Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    let held = own.lock(&dir)?;
    shape::DOC.write(own, &dir, &held, p)
}

/// 这台设了的各家数据目录（读不懂 / 没设 ⇒ 空）。
pub(crate) fn agent_homes_in(l: &Loaded) -> BTreeMap<String, PathBuf> {
    match l {
        Loaded::Present(p) => p
            .agent_homes
            .iter()
            .map(|(k, d)| (k.clone(), PathBuf::from(d.trim())))
            .collect(),
        Loaded::Absent | Loaded::Unreadable(_) | Loaded::Older(_) => BTreeMap::new(),
    }
}

/// 流模式起来时调一次（`stream/entry.rs`，在解析 agent 家目录、起任何线程之前）：这台给某一家设了数据目录 ⇒ 交成本进程里
/// 那一家的目录环境变量（变量名问注册表那一格 `account_env_of`；解析只在那一家的 `LocalFace::home_at`（经 `agents::home_of(kind, …)`）一处，起的会话照旧继承）；
/// 没设 / 那一家没有这个变量 ⇒ 不动。改了要重启后端才生效。
pub fn apply_agent_homes() {
    for (env, d) in agent_home_envs(agent_homes_in(&read_now())) {
        tracing::info!("这台设了数据目录：{env}={}", d.display());
        std::env::set_var(env, d);
    }
}

/// 各家的数据目录 ⇒ `(那一家的目录环境变量, 路径)`（变量名问注册表 `account_env_of`）；认不出 / 没有那个变量的那一家不交、说一句。
pub(crate) fn agent_home_envs(homes: BTreeMap<String, PathBuf>) -> Vec<(&'static str, PathBuf)> {
    homes
        .into_iter()
        .filter_map(|(kind, d)| {
            let env = crate::agents::account_env_of(&kind).filter(|e| !e.is_empty());
            if env.is_none() {
                tracing::warn!("这台给 {kind} 设了数据目录，那一家没有目录环境变量，不用");
            }
            Some((env?, d))
        })
        .collect()
}

/// 那份文件的状态：没设过 · 读得懂 · 读不懂（两端同一个名，住契约）。
pub(crate) use cmd_wire::FileState;

/// `prefs-read` / `prefs-set` 的回包：状态 ＋ 照用的那一份（读不懂 ⇒ 缺省那一份）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "camelCase")]
pub struct PrefsReply {
    /// `absent`（没设过 · 格式比下限老当没有，后者带 `reason`）· `ok` · `unreadable`（读不懂：也照答，不是失败）。
    pub(crate) state: FileState,
    /// `unreadable` 时的原因（那一句不带原话）；`absent` 而盘上那份格式比下限老（当没有）⇒ 也带那一句。
    pub(crate) reason: Option<String>,
    /// 带原因时的复制详情。
    pub(crate) detail: Option<String>,
    /// 那份文件的路径（家目录说不出 ⇒ `null`）。
    pub(crate) path: Option<String>,
    /// 照用的那一份。
    pub(crate) prefs: Prefs,
    /// 上下文上限那一段标题右侧「已改 N」（覆盖几条；一条都没有 ⇒ `null`），界面照抄。
    pub(crate) context_limits_text: Option<String>,
}

fn reply(l: &Loaded, path: Option<&Path>) -> PrefsReply {
    let (reason, detail) = match l {
        // 详情的码照回包那一格（当没有 ⇒ absent），不写成读不懂。
        Loaded::Older(w) => (
            Some(w.said.clone()),
            Some(crate::wire::detail::of(
                Some("prefs-read"),
                "absent",
                w.raw.as_deref(),
            )),
        ),
        Loaded::Unreadable(w) => crate::wire::detail::unreadable("prefs-read", Some(w)),
        Loaded::Absent | Loaded::Present(_) => (None, None),
    };
    let prefs = l.prefs();
    let n = prefs.context_limits.len();
    PrefsReply {
        state: l.state(),
        reason,
        detail,
        path: path.map(|p| p.display().to_string()),
        context_limits_text: (n > 0)
            .then(|| copy_core::copy_text("contextLimits.editor.count", &[("n", &n.to_string())])),
        prefs,
    }
}

/// 这一趟要写的权限档都在那一家的清单里（读的时候不核：适配层改过清单的那一档起会话时当没设，[`permission_mode_for`]）。
fn offered_modes(req: &PrefsSet) -> Result<(), String> {
    for (kind, m) in req.permission_modes.iter().flatten() {
        if let Some(m) = m.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            if offered(kind, m).is_none() {
                return Err(format!(
                    "`permissionModes.{kind}` is not a mode that agent offers: {m:?}"
                ));
            }
        }
    }
    Ok(())
}

/// `kind` 那一家的清单里那一档（不在 / 那一家没有权限档 ⇒ `None`）。
pub fn offered(kind: &str, mode: &str) -> Option<crate::agents::Choice> {
    crate::agents::launch_face_among(crate::agents::REGISTRY, kind)?
        .permission?
        .offered(mode)
        .map(crate::agents::PermissionMode::choice)
}

/// 从这台起 `kind` 那一家的新会话默认的权限档：设了且还在那一家清单里 ⇒ 那一档；清单里没了 ⇒ 不带、记一行。
pub(crate) fn permission_mode_for(p: &Prefs, kind: &str) -> Option<String> {
    let m = p.permission_modes.get(kind)?;
    if offered(kind, m).is_none() {
        tracing::warn!("这台偏好里 {kind} 的新会话权限档 {m:?} 那一家已不认 ⇒ 不带");
        return None;
    }
    Some(m.clone())
}

/// `prefs-read` 的本体（家目录是参数）。
pub(crate) fn answer_read_in(home: Option<&Path>) -> PrefsReply {
    let path = home.map(path_in);
    let l = path.as_deref().map_or(Loaded::Absent, read_at);
    reply(&l, path.as_deref())
}

/// `prefs-set` 的入参：给了的那一节整节换掉，没给的不动。`models` 里值为 `null` 的那一条删掉、别的号不动。
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrefsSet {
    /// 某一家的启动命令：`{kind: 命令}`，空串 ⇒ 删掉那一家（回到它的默认）。只动点到的那几家。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) launchers: Option<BTreeMap<String, String>>,
    /// 恢复时放在哪（三选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) resume_where: Option<cmd_wire::sessions::session::ResumeWhere>,
    /// 某几个号的模型：`{号: 模型 | null}`，`null` ⇒ 删掉那一条。只动点到的那几个号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) models: Option<BTreeMap<String, Option<String>>>,
    /// 某几家新会话的权限档：`{kind: 档 | null}`，`null` ⇒ 删掉那一条。写的时候核在那一家的清单里。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) permission_modes: Option<BTreeMap<String, Option<String>>>,
    /// 整张上限表（整张换掉）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<BTreeMap<String, u32>>")
    )]
    pub(crate) context_limits: Option<BTreeMap<String, u64>>,
    /// 某一家的数据目录：`{kind: 路径}`，空串 ⇒ 删掉那一家（回到它自己的解析）。只动点到的那几家；改了要重启后端才生效。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) agent_homes: Option<BTreeMap<String, String>>,
    /// 子会话进不进标签页。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) child_tab: Option<cmd_wire::sessions::session::Tab>,
    /// 分身会话进不进标签页。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) bg_tab: Option<cmd_wire::sessions::session::Tab>,
    /// pb 的插件根目录：空串 ⇒ 删掉（回到认装着的插件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) pb_dir: Option<String>,
    /// 计划页手加的目录（整节换掉；空表 ⇒ 一个都不加）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub(crate) plan_dirs: Option<Vec<String>>,
    /// 状态行模板：`null` ⇒ 回到随包的缺省；字串 ⇒ 照存（空串 ⇒ 不留那一行；认不出的键照存）。没给 ⇒ 不动。
    #[serde(
        default,
        deserialize_with = "given",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string | null"))]
    pub(crate) status_line: Option<Option<String>>,
}

/// 给了那一格（连 `null`）⇒ `Some`；没给 ⇒ `#[serde(default)]` 的 `None`。
fn given<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// 整份当补丁（交给一台还没设过的：每一节都给）。
impl From<&Prefs> for PrefsSet {
    fn from(p: &Prefs) -> Self {
        PrefsSet {
            launchers: Some(p.launchers.clone()),
            resume_where: Some(p.resume_where),
            models: Some(
                p.models
                    .iter()
                    .map(|(k, v)| (k.clone(), Some(v.clone())))
                    .collect(),
            ),
            permission_modes: Some(
                p.permission_modes
                    .iter()
                    .map(|(k, v)| (k.clone(), Some(v.clone())))
                    .collect(),
            ),
            context_limits: Some(p.context_limits.clone()),
            agent_homes: Some(p.agent_homes.clone()),
            child_tab: Some(p.child_tab),
            bg_tab: Some(p.bg_tab),
            pb_dir: p.pb_dir.clone(),
            plan_dirs: Some(p.plan_dirs.clone()),
            status_line: Some(p.status_line.clone()),
        }
    }
}

/// 补丁打到 `p` 上（纯）。
pub fn patched(mut p: Prefs, s: &PrefsSet) -> Prefs {
    for (k, v) in s.launchers.iter().flatten() {
        match v.trim() {
            "" => p.launchers.remove(k),
            t => p.launchers.insert(k.clone(), t.to_string()),
        };
    }
    if let Some(w) = s.resume_where {
        p.resume_where = w;
    }
    for (k, v) in s.models.iter().flatten() {
        match v.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            None => p.models.remove(k),
            Some(m) => p.models.insert(k.clone(), m.to_string()),
        };
    }
    for (k, v) in s.permission_modes.iter().flatten() {
        match v.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            None => p.permission_modes.remove(k),
            Some(m) => p.permission_modes.insert(k.clone(), m.to_string()),
        };
    }
    if let Some(l) = &s.context_limits {
        p.context_limits = l.clone();
    }
    for (k, v) in s.agent_homes.iter().flatten() {
        match v.trim() {
            "" => p.agent_homes.remove(k),
            t => p.agent_homes.insert(k.clone(), t.to_string()),
        };
    }
    if let Some(t) = s.child_tab {
        p.child_tab = t;
    }
    if let Some(t) = s.bg_tab {
        p.bg_tab = t;
    }
    if let Some(d) = &s.pb_dir {
        p.pb_dir = Some(d.trim().to_string()).filter(|d| !d.is_empty());
    }
    if let Some(d) = &s.plan_dirs {
        p.plan_dirs = d.clone();
    }
    if let Some(t) = &s.status_line {
        p.status_line = t.clone();
    }
    p
}

/// 这台设了的 pb 路径（读不懂 / 没设 ⇒ `None`）。
pub fn pb_dir_now() -> Option<PathBuf> {
    match read_now() {
        Loaded::Present(p) => p.pb_dir.map(PathBuf::from),
        Loaded::Absent | Loaded::Unreadable(_) | Loaded::Older(_) => None,
    }
}

crate::wire::typed::codes! {
    /// `prefs-set` 的码：值不对 · 盘上那份读不懂（不拿空的盖掉它）· 写没成。
    pub enum PrefsSetErr {
        Unreadable = "unreadable",
        IoFailed = "io_failed",
    }
}

/// `prefs-set` 的本体（家目录是参数）：读 → 打补丁 → 校验 → 整份写 → 读回。
pub fn answer_set_in(
    home: Option<&Path>,
    own: &Own,
    req: &PrefsSet,
) -> Result<PrefsReply, PrefsSetErr> {
    let path = home.map(path_in).ok_or_else(|| {
        PrefsSetErr::IoFailed(copy_text("beExitPolicy.answerSet.noHome", &[]).into())
    })?;
    let base = match read_at(&path) {
        Loaded::Unreadable(why) => return Err(PrefsSetErr::Unreadable(why)),
        l => l.prefs(),
    };
    let next = patched(base, req);
    check(&next)
        .and_then(|()| offered_modes(req))
        .map_err(|e| PrefsSetErr::BadArgs(crate::common::contract::malformed_said(&e)))?;
    write(own, &next).map_err(|e| PrefsSetErr::IoFailed(e))?;
    Ok(reply(&read_at(&path), Some(&path)))
}

crate::wire::typed::codes! {
    /// `prefs-read` 没有别的码：读不懂是一个状态（`state: "unreadable"`），不是一次失败。
    pub enum PrefsReadErr {}
}

/// `prefs-read`：这台的偏好（同步文件 I/O ⇒ 阻塞档）。
pub struct PrefsRead;

impl crate::wire::typed::Command for PrefsRead {
    const NAME: &'static str = "prefs-read";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = PrefsReply;
    type Err = PrefsReadErr;
}

impl crate::wire::typed::Handle for PrefsRead {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<PrefsReply, PrefsReadErr> {
        Ok(answer_read_in(
            crate::platform::paths::home_dir().as_deref(),
        ))
    }
}

/// `prefs-set`：改这台的偏好，写完读回（写自家状态 ⇒ 只递写句柄）。
pub struct PrefsSetCmd;

impl crate::wire::typed::Command for PrefsSetCmd {
    const NAME: &'static str = "prefs-set";
    type Req = PrefsSet;
    type Reply = PrefsReply;
    type Err = PrefsSetErr;
}

impl crate::wire::typed::Handle for PrefsSetCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: PrefsSet,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<PrefsReply, PrefsSetErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let own = &needs;

            answer_set_in(crate::platform::paths::home_dir().as_deref(), own, &req)
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/control/machine_prefs_tests.rs"]
mod tests;
