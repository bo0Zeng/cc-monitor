//! 历史注解（星标 / 改名 / 隐藏）—— **跟着会话住在那台**：每台的常驻后端读写自己这份，只记这台上的会话。注解是后端自有状态（写经 `Own`），不是用户文件；
//! 每台出自己的清单时并上自己这份（`history_list.rs::with_own_annotations`），本机后端代问远端清单时照那台带来的并、不代写别台的。「上次用哪个号起的」不在这里（会话所在那台的 `launch-accounts.json`）。
//!
//! # 文件在哪
//!
//! 住这台的家：`<家>/history-metadata.json`（家 = `platform::paths::data_home`，默认 `~/.cc-monitor`，隔离跑时跟 `CCM_DATA_DIR` 走）。
//! 推不出家 ⇒ 注解不可用：读回「不知道」（三个数不说成 0）、写拒 —— 不猜一个路径去写。
//!
//! # 形状
//!
//! `{"version": 1, "entries": {sid: {"starred", "customTitle", "hide"?, "autoAnswer"?, "resumeWith"?, "groups"?, "pinned"?, "rank"?, "dismissed"?, "updatedAt"}},
//! "groups"?: {组 id: {"name", "named", "nameRev"?, "made", "parent"?, "parented"?, "parentRev"?}}}`；
//! 两个键认蛇形别名（`custom_title` / `updated_at`），缺格取缺省。
//! `hide` 是单个那一格（`on` 隐藏 · `off` 不隐藏 · 缺 ＝ 照规则，判定住 `history/session_hidden.rs`）。
//! 条目上的 `groups`（在哪几组）· `pinned`（固定）是这条会话的组员关系，`rank`（栏上的先后）· `dismissed`（在栏上关掉那一刻）是它在会话栏上的那两格；
//! 顶层 `groups` 那一节是这台那一片：这台有组员的那几组与它们的祖先各一份（名字 · 父组各带时刻与这一片数的改动计数；并几台的那一层住 `history/groups.rs`）。
//! 组那一项后几格是可选键、不升版：旧后端读得懂、写回时认不出的照留。
//!
//! # 版本
//!
//! 照声明（`relay_route_core::HISTORY_ANNOTATIONS_FILE`，第 1 版、不升级）：顶层 `version` 归读写口（缺了当 1）；
//! 比这一版新的读不懂 —— 读回「不知道」、拒写、原文一个字节不动。
//!
//! # 写：一条不丢
//!
//! - 先严格读一遍：读不懂（坏 JSON / 类型不对 / 同一格驼峰与蛇形都在）⇒ 拒写，原文件一个字节不动（「读失败当空、只带这一条写回」会覆盖掉其余注解）。
//! - 再在原文 JSON 上只改那一条：其余条目、条目里认不出的键、顶层认不出的键原样留着；被改那一条按驼峰规范写回
//!   （它身上的蛇形别名摘掉 —— 不摘的话两个名字同时在，下一次严格读就读不懂了）。
//! - 原子写（经读写口 `Doc::write` ⇒ `Own::write`）：`O_EXCL` 建临时文件 → 写满 → `sync` → 原子挪过去；目录不在只建那一层；失败删自己的临时文件。读—改—写在那个目录的跨进程锁里。
//!
//! 买不到：Windows 上「原子挪过去」是覆盖既有文件的那一下改名（`Own::write`），没在真 Windows 上跑过。

use crate::platform::fs::{Own, OwnLock, OwnPath};
use crate::wire::typed::{codes, of_fail, Command};
pub use cmd_wire::sessions::history::listing::{Entry, ResumeWith, Table};
use copy_core::copy_text;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::common::said::IntoNote as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// 注解文件：状态（读不懂 ⇒ 读回「不知道」、拒写；超了读上限同此）。读成原文 JSON 再严格解，写回原文（认不出的键照留）。
const FILE: crate::common::own_state::Doc<Value> =
    crate::common::own_state::Doc::of(&relay_route_core::HISTORY_ANNOTATIONS_FILE);
/// 注解文件在数据目录根上的名字（照声明表那一行取）。
const FILE_NAME: &str = relay_route_core::file_name_of(relay_route_core::HISTORY_ANNOTATIONS_REL);

/// 单个那一格（[`Entry::hide`]；线上形住 `cmd-wire`，隐藏的判定在控制面也读它）。
pub use cmd_wire::sessions::session::Hide;

/// 整份文件（`version` 那一格读写口已摘）。
#[derive(Debug, Default, Deserialize)]
struct Doc {
    #[serde(default)]
    entries: BTreeMap<String, Entry>,
    /// 这台那一片：这台有组员的那几组（组 id ⇒ 那一组）；组员关系不在这里，在各条会话的注解上（[`Entry::groups`]）。
    #[serde(default)]
    groups: Book,
}

/// 这一片里的一组（文件 `groups` 那一节的一项）：名字（带它几时起的 · 改过几次）＋ 几时建的（毫秒）＋ 父组（带它几时改的 · 改过几次）。
/// 后几格可缺（缺 ⇒ 顶层 · 0；只加可选键，不升版：旧后端认不出照留）。认不出的键写回时原样留着。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupRec {
    #[serde(flatten)]
    pub name: Named,
    #[serde(default)]
    pub made: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "zero_ms")]
    pub parented: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub parent_rev: u32,
}

/// 集合的一样属性 ＋ 它几时改的（毫秒）＋ 这一片改过几次：每一片各抄一份，合并先比计数再比时刻（盘上是 `name` · `named` · `nameRev`）。
/// 以后的颜色之类各带各的时刻与计数，同此。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub name: String,
    #[serde(default)]
    pub named: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub name_rev: u32,
}

fn zero(n: &u32) -> bool {
    *n == 0
}

fn zero_ms(n: &i64) -> bool {
    *n == 0
}

/// 没有时刻的名字（盘上缺 `named` 那一格同此：0，任何改过的名字都比它新）。
impl From<&str> for Named {
    fn from(name: &str) -> Named {
        Named {
            name: name.to_string(),
            ..Default::default()
        }
    }
}

/// 组 id ⇒ 那一组（这台有组员的）。
pub type Book = BTreeMap<String, GroupRec>;

/// 读的结局。「推不出家」「文件不在」「读不懂」三件事分开说 —— 后两件对界面的意思完全不同：
/// 文件不在 = 还没有任何注解（真的是 0）；读不懂 = 不知道（不许说成 0）。
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    /// 推不出家（没有家目录 / `CCM_DATA_DIR` 设成了相对路径）—— 注解这一维不可用。
    NoPath,
    /// 读到了（文件不在 = 空表）。
    Read(Table),
    /// 读不懂 / 读不动 —— 带一句为什么。
    Unreadable(String),
}

/// 这条会话「无人答时自动答」那一格（现读这台那一份；读不到 ⇒ 关）。
pub fn auto_answer_of(sid: &str) -> Option<cmd_wire::sessions::asks::needs::AutoAnswer> {
    path().and_then(|p| auto_answer_at(&p, sid))
}

/// [`auto_answer_of`]，文件是参数。
pub(crate) fn auto_answer_at(
    path: &Path,
    sid: &str,
) -> Option<cmd_wire::sessions::asks::needs::AutoAnswer> {
    match load_at(path) {
        Loaded::Read(t) => t.get(sid).and_then(|e| e.auto_answer.clone()),
        _ => None,
    }
}

/// 「无人答时自动答」至多等几分钟（要短于那一家给答题 hook 的期限，到那时 hook 已被杀）。
pub const AUTO_MAX_MIN: u32 = 30;

/// 替人答的那一句至多几个字。
const AUTO_SAY_MAX: usize = 500;

/// 那一格怎么算数（`history-annotate` 写之前过这一道）：`afterMin` 0 ⇒ 关（`None`）· 1..=[`AUTO_MAX_MIN`]；
/// 那一句去掉首尾空白，空 ⇒ 用缺省，过长拒。
pub(crate) fn auto_checked(
    a: cmd_wire::sessions::asks::needs::AutoAnswer,
) -> Result<Option<cmd_wire::sessions::asks::needs::AutoAnswer>, crate::common::said::Said> {
    if a.after_min == 0 {
        return Ok(None);
    }
    if a.after_min > AUTO_MAX_MIN {
        return Err(crate::common::contract::malformed_said(&format!(
            "`autoAnswer.afterMin` must be 0..={AUTO_MAX_MIN}: {}",
            a.after_min
        )));
    }
    let say = a.say.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if say.is_some_and(|s| s.chars().count() > AUTO_SAY_MAX) {
        return Err(crate::common::contract::malformed_said(&format!(
            "`autoAnswer.say` is longer than {AUTO_SAY_MAX} characters"
        )));
    }
    Ok(Some(cmd_wire::sessions::asks::needs::AutoAnswer {
        after_min: a.after_min,
        say: say.map(str::to_string),
    }))
}

/// 这条会话「下次恢复用」那一格（现读这台那一份；读不到 ⇒ 没记）。还算不算数由读的那一方照记录长度判（`session_open_face::kept_for_resume`）。
pub fn resume_with_of(sid: &str) -> Option<ResumeWith> {
    path().and_then(|p| resume_with_at(&p, sid))
}

/// [`resume_with_of`]，文件是参数。
pub fn resume_with_at(path: &Path, sid: &str) -> Option<ResumeWith> {
    match load_at(path) {
        Loaded::Read(t) => t.get(sid).and_then(|e| e.resume_with.clone()),
        _ => None,
    }
}

/// 那份文件的路径：这台的家根上那一份；推不出家 ⇒ `None`。
pub fn path() -> Option<PathBuf> {
    path_from(&|k| std::env::var(k).ok())
}

/// [`path`] 有逻辑的那一半（环境取值器注入，判据不去动进程级环境变量）。
pub(crate) fn path_from(get: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    crate::platform::paths::data_home_from(get).map(|d| d.join(FILE_NAME))
}

/// 读原文 JSON（带上限、照声明核版本）。`Ok(None)` = 文件不在。
fn read_raw(path: &Path) -> Result<Option<Value>, crate::common::said::Said> {
    use crate::common::own_state::Read;
    match FILE.read(path) {
        Read::Absent => Ok(None),
        Read::Present(v) => Ok(Some(v)),
        Read::Unreadable(why) => Err(why),
    }
}

/// 严格读（类型不对 · 同一格驼峰与蛇形都在 ⇒ 读不懂）。
fn parse(raw: &Value, path: &Path) -> Result<Doc, String> {
    Doc::deserialize(raw).map_err(|e| {
        crate::common::said::Said::with_raw(
            copy_text(
                "beHistoryAnnotations.parse.unparsable",
                &[("path", &(path.display()).to_string())],
            ),
            e,
        )
        .into_note()
    })
}

/// 读一份（给 join 那一层）。
pub(crate) fn load_at(path: &Path) -> Loaded {
    match load_all_at(path) {
        Ok((t, _)) => Loaded::Read(t),
        Err(e) => Loaded::Unreadable(e),
    }
}

/// 读一份，注解连同这台那一片组（文件不在 ⇒ 两样都空；读不懂 ⇒ 那一句）。读这份文件只有这一处。
pub(crate) fn load_all_at(path: &Path) -> Result<(Table, Book), String> {
    match read_raw(path) {
        Ok(None) => Ok((Table::new(), Book::new())),
        Ok(Some(v)) => parse(&v, path).map(|d| (d.entries, d.groups)),
        Err(e) => Err(e.into_note()),
    }
}

/// [`load_all_at`]，这台那一份；推不出家 ⇒ `None`。
pub fn load_all() -> Option<Result<(Table, Book), String>> {
    path().map(|p| load_all_at(&p))
}

/// 读这台机器上那一份（生产入口）。
pub fn load() -> Loaded {
    match path() {
        Some(p) => load_at(&p),
        None => Loaded::NoPath,
    }
}

/// 读—改—写的锁：先建那一层目录（数据目录，默认就是 `~/.cc-monitor`，建的那一下只给本人），再拿它的跨进程锁。
fn lock_for_write(own: &Own, dir: &OwnPath) -> Result<OwnLock, crate::common::said::Said> {
    let d = dir.as_path();
    if let Err(e) = own.ensure_dir(dir) {
        return Err(crate::common::said::Said::new(
            "io_failed",
            crate::common::said::Said::with_raw(
                copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &(d.display()).to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            ),
        ));
    }
    own.lock(dir)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))
}

/// 一次改动（线上 `patch`）：缺格 / `null` = 不改；标题给空白串 = 清空。
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Patch {
    /// 星标。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    starred: Option<bool>,
    /// 自定义标题：`null` = 不改；空白串 = 清空（也认蛇形 `custom_title`）。
    #[serde(default, alias = "custom_title")]
    #[cfg_attr(any(test, feature = "ts"), ts(type = "string | null", optional))]
    custom_title: Option<Option<String>>,
    /// 无人答时自动答：`{afterMin, say?}`，`afterMin: 0` 摘掉（关）；没给 `say` ⇒ 留着原来那一句、空白 ⇒ 回到缺省；值怎么算数由 `history_annotations::auto_checked` 判。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    auto_answer: Option<cmd_wire::sessions::asks::needs::AutoAnswer>,
    /// 固定。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pinned: Option<bool>,
}

/// 被改那一条身上要摘掉的蛇形别名（写回时一律驼峰）。
const ALIASES: [&str; 2] = ["custom_title", "updated_at"];

/// 读原文成「严格读过的结构 ＋ 原文 JSON」（`version` 那一格读写口摘了、写时再带上）。文件不在 ⇒ 缺省形状。
fn read_for_write(path: &Path) -> Result<(Doc, Value), crate::common::said::Said> {
    match read_raw(path).map_err(|e| crate::common::said::Said::new("annotations_unreadable", e))? {
        None => Ok((Doc::default(), json!({ "entries": {} }))),
        Some(raw) => {
            let doc = parse(&raw, path)
                .map_err(|e| crate::common::said::Said::new("annotations_unreadable", e))?;
            if !raw.is_object() {
                return Err(crate::common::said::Said::new(
                    "annotations_unreadable",
                    copy_text(
                        "beHistoryAnnotations.readForWrite.notObject",
                        &[("path", &(path.display()).to_string())],
                    ),
                ));
            }
            Ok((doc, raw))
        }
    }
}

/// 在原文 JSON 上把 `sid` 那一条换成 `entry`（驼峰规范；认不出的键留着）；`entry == None` ⇒ 删那一条。
fn put_entry(raw: &mut Value, sid: &str, entry: Option<&Entry>) {
    let root = raw.as_object_mut().expect("read_for_write 已核过是对象");
    let entries = root
        .entry("entries")
        .or_insert_with(|| Value::Object(Map::new()));
    if !entries.is_object() {
        *entries = Value::Object(Map::new());
    }
    let entries = entries.as_object_mut().expect("刚核过");
    match entry {
        None => {
            entries.remove(sid);
        }
        Some(e) => {
            let mut obj = match entries.remove(sid) {
                Some(Value::Object(o)) => o,
                _ => Map::new(),
            };
            for a in ALIASES {
                obj.remove(a);
            }
            // 可缺的那几格摘掉时序列化里没有它 ⇒ 原文里那一格也摘。
            obj.remove("hide");
            obj.remove("autoAnswer");
            obj.remove("resumeWith");
            obj.remove("groups");
            obj.remove("pinned");
            obj.remove("rank");
            obj.remove("dismissed");
            if let Value::Object(norm) = serde_json::to_value(e).expect("Entry 总能序列化") {
                for (k, v) in norm {
                    obj.insert(k, v);
                }
            }
            entries.insert(sid.to_string(), Value::Object(obj));
        }
    }
}

/// 唯一的写者：`dir` 底下那一份整份写（经读写口，顶层带 `version`；目录由 [`lock_for_write`] 建）。
fn write_at(
    own: &Own,
    dir: &OwnPath,
    held: &OwnLock,
    raw: &Value,
) -> Result<(), crate::common::said::Said> {
    FILE.write_named(own, dir, FILE_NAME, held, raw)
}

/// 那份文件所在的目录（数据目录）与它本身。推不出家 ⇒ `no_annotations`。
fn need_path(own: &Own) -> Result<(OwnPath, OwnPath), crate::common::said::Said> {
    let dir = own.root().ok_or_else(|| {
        crate::common::said::Said::new(
            "no_annotations",
            copy_text(
                "beHistoryAnnotations.needPath.unknown",
                &[("env", relay_route_core::DATA_DIR_ENV)],
            ),
        )
    })?;
    let file = dir
        .join(FILE_NAME)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    Ok((dir, file))
}

// ───────────────────────── 帧命令（typed，`wire/typed.rs`）─────────────────────────

codes! {
    /// `history-annotate` 的码；删会话连带删注解（[`forget_at`]）也回这几样，那一侧只记日志、不上线。
    pub enum AnnotationErr {
        /// 这份文件此刻读不懂（坏 JSON · 类型不对 · 同一格驼峰与蛇形都在）⇒ 拒写，原文件一个字节不动。
        Unreadable = "annotations_unreadable",
        /// 写不下去（建目录 · 拿锁 · 原子写）。
        IoFailed = "io_failed",
        /// 推不出家 ⇒ 不知道往哪写。
        NoAnnotations = "no_annotations",
    }
}

/// 下层那一份 [`Said`](crate::common::said::Said) ⇒ 这两条的码（不在表里 ⇒ 落 `io_failed`）。
fn err(f: crate::common::said::Said) -> AnnotationErr {
    of_fail(f, AnnotationErr::IoFailed)
}

/// 会话 id：非空、至多 256 字节、不含控制字符；不像 ⇒ `bad_args`（形状对、值不对，由处理器回）。
pub(crate) fn checked_sid(sid: &str) -> Result<&str, AnnotationErr> {
    if sid.is_empty() || sid.len() > 256 || sid.chars().any(char::is_control) {
        return Err(AnnotationErr::BadArgs(
            crate::common::contract::malformed_said(&format!(
                "`sid` does not look like a session id: {sid:?}"
            )),
        ));
    }
    Ok(sid)
}

/// `history-annotate` 的入参：改哪一条 ＋ 改哪几格。
#[derive(Debug, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct AnnotateReq {
    /// 会话 id。
    pub(crate) sid: String,
    /// 要改的那几格。
    pub(crate) patch: Patch,
}

/// `history-annotate`：改一条历史注解（星标 / 改名 / 隐藏），回改完的那一条。
pub struct HistoryAnnotateCmd;

impl Command for HistoryAnnotateCmd {
    const NAME: &'static str = "history-annotate";
    type Req = AnnotateReq;
    type Reply = Annotated;
    type Err = AnnotationErr;
}

impl crate::wire::typed::Handle for HistoryAnnotateCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: AnnotateReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<Annotated, AnnotationErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let own = &needs;

            annotate_at(own, req, crate::common::time::now_ms() as i64)
        }
    }
}

/// [`HistoryAnnotateCmd`] 的本体：「现在」由调用方给（判据喂临时目录的写句柄与固定时刻）。
pub(crate) fn annotate_at(
    own: &Own,
    req: AnnotateReq,
    now: i64,
) -> Result<Annotated, AnnotationErr> {
    let sid = checked_sid(&req.sid)?;
    let patch = req.patch;
    let (dir, file) = need_path(own).map_err(err)?;
    let held = lock_for_write(own, &dir).map_err(err)?;
    let (doc, mut raw) = read_for_write(file.as_path()).map_err(err)?;
    let mut entry = doc.entries.get(sid).cloned().unwrap_or_default();
    let prev_title = entry.custom_title.clone();
    if let Some(s) = patch.starred {
        entry.starred = s;
    }
    if let Some(t) = patch.custom_title {
        entry.custom_title = t.filter(|s| !s.trim().is_empty());
    }
    let auto_changed = patch.auto_answer.is_some();
    if let Some(mut a) = patch.auto_answer {
        // 没给那一句 ⇒ 留着原来那一句（只换分钟）；给了空白 ⇒ 回到缺省。
        if a.say.is_none() {
            a.say = entry.auto_answer.as_ref().and_then(|p| p.say.clone());
        }
        entry.auto_answer = auto_checked(a).map_err(AnnotationErr::BadArgs)?;
    }
    if let Some(p) = patch.pinned {
        entry.pinned = p;
    }
    entry.updated_at = now;
    put_entry(&mut raw, sid, Some(&entry));
    write_at(own, &dir, &held, &raw)
        .map_err(|e| err(crate::common::said::Said::new("io_failed", e)))?;
    // 会话事实里那一格（`autoAnswer`）跟着变：出口照推帧重读，不自己去问。
    if auto_changed {
        super::needs_changed::moved(sid);
    }
    Ok(Annotated { entry, prev_title })
}

/// 「下次恢复用」那一格的唯一写者（`session-model` · `session-permission` 在终端没了时调）：同一个 `end` 上先后记的并成一份，
/// `end` 变了 ⇒ 整份换掉。别的格不动。
pub(crate) fn keep_resume_at(
    own: &Own,
    sid: &str,
    pick: ResumeWith,
    now: i64,
) -> Result<(), crate::common::said::Said> {
    use crate::wire::typed::Codes as _;
    let sid = checked_sid(sid).map_err(|e| e.into_said())?;
    let (dir, file) = need_path(own)?;
    let held = lock_for_write(own, &dir)?;
    let (doc, mut raw) = read_for_write(file.as_path())?;
    let io = |e| crate::common::said::Said::new("io_failed", e);
    let mut entry = doc.entries.get(sid).cloned().unwrap_or_default();
    entry.resume_with = Some(match entry.resume_with.take() {
        Some(old) if old.end == pick.end => ResumeWith {
            model: pick.model.or(old.model),
            permission_mode: pick.permission_mode.or(old.permission_mode),
            end: pick.end,
        },
        _ => pick,
    });
    entry.updated_at = now;
    put_entry(&mut raw, sid, Some(&entry));
    write_at(own, &dir, &held, &raw).map_err(io)
}

/// 终端没了时换的那一项（注解 `resumeWith`）此刻还算不算数：记录还是记下那一刻那么长 ⇒ 算；长了（恢复过 · 又写过）· 读不到记录 ⇒ 作废。
/// 恢复（`session_open_face::resume_of`）与会话事实读同一份。
pub fn kept_for_resume(kept: Option<ResumeWith>, record: &Path) -> Option<ResumeWith> {
    let len = crate::platform::fs::Ro::metadata(record).ok()?.len();
    kept.filter(|k| k.end == len)
}

/// 终端没了时换模型 / 权限档：把选的那一项记在这条会话上（`end` ＝ 此刻记录多长），下次恢复照它起。
pub fn keep_for_resume(
    own: &Own,
    sid: &str,
    record: &Path,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> Result<(), crate::common::said::Said> {
    let end = crate::platform::fs::Ro::metadata(record)
        .map_err(|e| crate::common::said::Said::new("io_failed", copy_core::io_reason(e.kind())))?
        .len();
    keep_resume_at(
        own,
        sid,
        ResumeWith {
            model: model.map(str::to_string),
            permission_mode: permission_mode.map(str::to_string),
            end,
        },
        crate::common::time::now_ms() as i64,
    )
}

/// 组 id 的形状：非空、至多 64 字节、只有字母数字与 `-` `_`；不像 ⇒ 那一句（`bad_args`）。
pub(crate) fn checked_group_id(id: &str) -> Result<&str, crate::common::said::Said> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(crate::common::contract::malformed_said(&format!(
            "a group id does not look like one: {id:?}"
        )));
    }
    Ok(id)
}

/// 改这台那一片（组员关系与组那一本的唯一写者：`groups-write` · `groups::move_at`）：在那个目录的锁里严格读一遍（读不懂 ⇒ 拒、一个字节不动），
/// 交 `edit` 改注解表与组那一本；`edit` 回 `Err` ⇒ 不写。写回之前收一次组本（[`prune`]：只留被会话指着的组与它们的祖先）。
/// 写回只动变了的那几条（`updatedAt` 记成 `now`）与 `groups` 那一节：留下的组在原文那一项上换认得的那几格（认不出的键留着），删掉的摘掉。
pub(crate) fn edit_slice_at<T>(
    own: &Own,
    now: i64,
    edit: impl FnOnce(&mut Table, &mut Book) -> Result<T, AnnotationErr>,
) -> Result<T, AnnotationErr> {
    let (dir, file) = need_path(own).map_err(err)?;
    let held = lock_for_write(own, &dir).map_err(err)?;
    let (doc, mut raw) = read_for_write(file.as_path()).map_err(err)?;
    let mut table = doc.entries.clone();
    let mut book = doc.groups;
    let out = edit(&mut table, &mut book)?;
    prune(&table, &mut book);
    for (sid, e) in &mut table {
        if doc.entries.get(sid) != Some(e) {
            e.updated_at = now;
            put_entry(&mut raw, sid, Some(e));
        }
    }
    let root = raw.as_object_mut().expect("read_for_write 已核过是对象");
    let mut old = match root.remove("groups") {
        Some(Value::Object(o)) => o,
        _ => Map::new(),
    };
    let mut section = Map::new();
    for (id, g) in &book {
        let mut obj = match old.remove(id) {
            Some(Value::Object(o)) => o,
            _ => Map::new(),
        };
        // 可缺的那几格摘掉时序列化里没有它 ⇒ 原文里那一格也摘。
        for k in ["nameRev", "parent", "parented", "parentRev"] {
            obj.remove(k);
        }
        if let Value::Object(norm) = serde_json::to_value(g).expect("GroupRec 总能序列化") {
            for (k, v) in norm {
                obj.insert(k, v);
            }
        }
        section.insert(id.clone(), Value::Object(obj));
    }
    if !section.is_empty() {
        root.insert("groups".into(), Value::Object(section));
    }
    write_at(own, &dir, &held, &raw)
        .map_err(|e| err(crate::common::said::Said::new("io_failed", e)))?;
    Ok(out)
}

/// 收组本：只留被这一片会话指着的组与它们一路往上的祖先（父指针照这一片记的；成环的走一圈就停）。
fn prune(table: &Table, book: &mut Book) {
    let mut keep = std::collections::BTreeSet::new();
    for g in table.values().flat_map(|e| e.groups.iter()) {
        let mut at = Some(g.clone());
        while let Some(id) = at {
            if !keep.insert(id.clone()) {
                break;
            }
            at = book.get(&id).and_then(|r| r.parent.clone());
        }
    }
    book.retain(|id, _| keep.contains(id));
}

/// `history-annotate` 的回包：改完的那一条 ＋ 改之前改过的名（单条隐藏那一格不经这里写：进出隐藏组走 `sessions-batch move`）。
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct Annotated {
    pub(crate) entry: Entry,
    /// 改之前改过的名（没有 ⇒ `null`）：撤销改名照它交回去（`null` ⇒ 交空串，回到原标题）—— 标签页上只有定好的名，不知道这一格。
    pub(crate) prev_title: Option<String>,
}

/// 删一条历史注解：删会话那一条（`files-delete-session`）删成之后连带调。不在 ⇒ 不写；回真删了一条没有。
pub fn forget_at(own: &Own, sid: &str) -> Result<bool, AnnotationErr> {
    let sid = checked_sid(sid)?;
    let (dir, file) = need_path(own).map_err(err)?;
    let held = lock_for_write(own, &dir).map_err(err)?;
    let (doc, mut raw) = read_for_write(file.as_path()).map_err(err)?;
    if !doc.entries.contains_key(sid) {
        return Ok(false);
    }
    put_entry(&mut raw, sid, None);
    write_at(own, &dir, &held, &raw)
        .map_err(|e| err(crate::common::said::Said::new("io_failed", e)))?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../tests/backend/history/history_annotations_tests.rs"]
mod tests;
