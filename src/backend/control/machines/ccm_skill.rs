//! 装整套 ccm skill 到这台的 `<skills 根>/`：常驻那一份（名字 [`RESIDENT_SKILL`]）＋ 各功能单开的那几份（`Feature.skills`）。
//! 整套连清单都由登记处一侧交，进程入口经 [`on_skills`] 接上（控制面不引登记处，不写任何功能的文件名）。
//! 判 · 写 · 记都在那台后端，写经它自己的文件管理面（[`crate::common::door`]），装卸账记进 machines 的装记录
//! （[`super::skill_ledger`]，一份一条，`name` = 那一份的 `Skill.name`）。skill 根照默认那一家的用户级根，直接问 `agents`。
//!
//! # `INVARIANTS` 第 7 条例外的四个配套要求
//!
//! - 触发点只两处：部署那一趟新的一份后端在那台换进落点（`--place-self`）成功的那一下（[`after_place_at`]，装不成不挡换进落点）·
//!   扩展页 ccm 那一行的确认卡经枢纽说 `ccm-skill-install`（`assets/hub.rs`）；启动 / 后台路径一处都不调。
//! - 独立 realpath 白名单：[`fenced_root`] —— `<skills 根>` 若已在，解到底必须仍在它的上一层（claude 目录）底下。
//! - 幂等：逐份逐文件比内容，全一致就一个字节不写、不备份。
//! - 可撤销：一份要写，覆盖前把那一份的目录整个改名成 `<名>.bak-<秒>`（`files-rename`，原子、不留半份）；别的几份不动。
//!
//! 手拷的旧名（[`RETIRED`]）不是 cc-monitor 放的：看见了只照实列出来、说需手动删，不替删（用户的文件用户自己改）。

use crate::platform::fs::Ro;
use copy_core::copy_text;
use std::path::{Path, PathBuf};

use crate::common::door::{self, Door};
use crate::common::said::IntoNote as _;
pub use crate::wire::spec::{Skill, RESIDENT_SKILL};
use serde::{Deserialize, Serialize};

pub use super::skill_ledger::Record;
use super::skill_ledger::{RecordReq, Recorded};
use crate::platform::fs::Own;
use crate::wire::typed::{codes, Command};

/// 手拷时代的旧名：这一版起它们装成 `ccm-rotation` · `ccm-quota`。哪天各台都换过来了就删这一张。
pub const RETIRED: &[&str] = &["rotation", "quota-warm"];

/// 整套由进程入口接上（控制面不引登记处）：常驻那一份在前，接着各功能单开的。
static SKILLS: std::sync::OnceLock<fn() -> Vec<&'static Skill>> = std::sync::OnceLock::new();

/// 进程入口接上「整套」那一手；接过一次 ⇒ `Err`（第一次那一手留着）。
pub fn on_skills(f: fn() -> Vec<&'static Skill>) -> Result<(), fn() -> Vec<&'static Skill>> {
    SKILLS.set(f)
}

/// 整套：接上的那一手交的。没接上 ⇒ 拒（不装半套）。
pub fn set() -> Result<Vec<&'static Skill>, crate::common::said::Said> {
    set_of(hooked())
}

/// 此刻接上的那一手。
pub fn hooked() -> Option<fn() -> Vec<&'static Skill>> {
    SKILLS.get().copied().or(UNHOOKED)
}

/// 没接上时用哪一手：生产 ⇒ 没有（拒）；判据（本包与开了 `test-support` 的上层）⇒ 台架整套（各条不必各自去接，先后不影响结果）。
#[cfg(not(any(test, feature = "test-support")))]
const UNHOOKED: Option<fn() -> Vec<&'static Skill>> = None;
#[cfg(any(test, feature = "test-support"))]
const UNHOOKED: Option<fn() -> Vec<&'static Skill>> = Some(test_support::fixture);

/// [`set`] 的接没接上由调用方交（判据交 `None`）。
pub fn set_of(
    more: Option<fn() -> Vec<&'static Skill>>,
) -> Result<Vec<&'static Skill>, crate::common::said::Said> {
    let more = more.ok_or_else(|| {
        crate::common::said::Said::new("refused", copy_text("beCcmSkill.set.unhooked", &[]))
    })?;
    Ok(more())
}

/// 装之前看一眼时读落点上那一份的上限：内嵌的每一份都比它小 ⇒ 超了的那一份必定不一样，跳过不读、照「要写」算。
const INSTALLED_FILE_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 1024 * 1024,
    over: cap_core::Over::SkipAndSay,
};

/// ★ **白名单（独立 realpath 围栏）**：`<skills 根>` 若已在，解到底必须仍在它的上一层底下（挡「skills 是个指向别处的软链」）。
/// 还不在 ⇒ 写的时候逐级建（`Door::put` 的 `parents`，每一级各过写口那道围栏）。回写的根 = skills 根的上一层。
fn fenced_root(skills: &Path) -> Result<PathBuf, crate::common::said::Said> {
    let top = skills
        .parent()
        .ok_or_else(|| {
            copy_text(
                "beCcmSkill.fence.noParent",
                &[("skills", &skills.display().to_string())],
            )
        })?
        .to_path_buf();
    if skills.exists() {
        // 解不到底：那一句只带路径与原因词，系统原话进复制详情。
        let unresolved = |at: &Path, e: std::io::Error| {
            crate::common::said::Said::with_raw(
                copy_text(
                    "reason.fs.readFailed",
                    &[
                        ("path", &at.display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            )
        };
        let real = skills.canonicalize().map_err(|e| unresolved(skills, e))?;
        let top_real = top.canonicalize().map_err(|e| unresolved(&top, e))?;
        if !real.starts_with(&top_real) {
            return Err(copy_text(
                "beCcmSkill.fence.escapes",
                &[
                    ("real", &real.display().to_string()),
                    ("top", &top_real.display().to_string()),
                ],
            )
            .into());
        }
    }
    Ok(top)
}

/// skills 根自己在写的根底下叫什么（写的根 = 它的上一层）。
fn skills_name(skills: &Path) -> String {
    skills
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 一份里一个文件相对写的根的那一段。
fn rel_of(skills: &Path, s: &Skill, rel: &str) -> String {
    format!("{}/{}/{rel}", skills_name(skills), s.name)
}

/// 一份内嵌的摘要：与 `asset_catalog::skill_asset` 对一个装好的目录算出来的相同
/// （按目录走的顺序 —— 逐级按名字排 —— 逐个喂（相对路径, 内容））。
pub fn digest_of(s: &Skill) -> String {
    let mut files: Vec<&(&str, &[u8])> = s.files.iter().collect();
    files.sort_by(|a, b| a.0.split('/').cmp(b.0.split('/')));
    let mut f = crate::common::digest::Fnv::default();
    // 资产目录给 skill 算摘要时打头那一段（`asset_catalog::ExtKind::Skill` 的线上名；两边相等由资产包 `ext_ccm_row_tests` 那一条钉）。
    f.part(b"skill");
    for (rel, bytes) in files {
        f.part(rel.as_bytes()).part(bytes);
    }
    f.hex()
}

/// 一套折成一个摘要：照套里的先后逐份喂（名字, 那一份的摘要；没有 ⇒ 空）。扩展页拿内嵌那一套折出来的当「这一版」，
/// 各台用户级那几份照同一个折法折，相等 ⇔ 每一份都一样。
pub fn fold<'a>(parts: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> String {
    let mut f = crate::common::digest::Fnv::default();
    f.part(b"ccm-skill");
    for (name, digest) in parts {
        f.part(name.as_bytes())
            .part(digest.unwrap_or("").as_bytes());
    }
    f.hex()
}

/// 内嵌那一套折出来的摘要。
pub fn embedded_digest(set: &[&Skill]) -> String {
    let digests: Vec<String> = set.iter().map(|s| digest_of(s)).collect();
    fold(
        set.iter()
            .zip(&digests)
            .map(|(s, d)| (s.name, Some(d.as_str()))),
    )
}

/// 一份里内容会变的那几个（缺的 ＋ 不一样的），按内嵌清单的顺序。
fn writes_of(skills: &Path, s: &Skill) -> Vec<&'static str> {
    let dest = skills.join(s.name);
    s.files
        .iter()
        .filter(|(rel, bytes)| {
            Ro::read_capped(dest.join(rel), INSTALLED_FILE_CAP)
                .map(|got| got != *bytes)
                .unwrap_or(true)
        })
        .map(|(rel, _)| *rel)
        .collect()
}

/// 根底下还在的旧名（绝对路径）。
fn retired_at(skills: &Path) -> Vec<String> {
    RETIRED
        .iter()
        .map(|n| skills.join(n))
        .filter(|p| p.exists())
        .map(|p| p.display().to_string())
        .collect()
}

/// 装之前看一眼（**只读**）：要写的（`<名>/<相对路径>`）· 要先改名留备份的那几份 · 内嵌那一套的摘要 · 还在的旧名。确认卡由枢纽拿它拼。
pub fn state_at(set: &[&Skill], skills: &Path) -> CcmSkillState {
    let mut writes = Vec::new();
    let mut existing = Vec::new();
    for s in set {
        let w = writes_of(skills, s);
        if !w.is_empty() && skills.join(s.name).symlink_metadata().is_ok() {
            existing.push(s.name.to_string());
        }
        writes.extend(w.into_iter().map(|r| format!("{}/{r}", s.name)));
    }
    CcmSkillState {
        dest: skills.display().to_string(),
        writes,
        existing,
        version: embedded_digest(set),
        retired: retired_at(skills),
    }
}

/// 默认那一家的用户级 skill 根（直接问 `agents`）。
pub(crate) fn skills_root() -> Result<PathBuf, crate::common::said::Said> {
    let registry = crate::agents::REGISTRY;
    crate::agents::asset_default_among(registry)
        .and_then(|kind| crate::agents::skill_root_among(registry, kind, None))
        .ok_or_else(|| {
            crate::common::said::Said::new("refused", copy_text("beCcmSkill.root.unknown", &[]))
        })
}

/// `ccm-skill-state {}` → [`state_at`]。
fn answer_state() -> Result<CcmSkillState, crate::common::said::Said> {
    Ok(state_at(&set()?, &skills_root()?))
}

/// 装进 `skills` 再记进装记录（写句柄 `own`；`add` 的目录照 `skills` 算：整套就装在它底下）。
/// 先读装记录：读不懂（比格式下限老 · 更新的格式 · 坏了）⇒ 整趟不装、一个字节不写，回装记录那一句
/// （先写后记的话，记不上的那几份进不了账、以后卸不掉）。
fn install_recorded(
    d: &dyn Door,
    own: &Own,
    set: &[&Skill],
    skills: &Path,
) -> Result<CcmSkillInstalled, crate::common::said::Said> {
    super::skill_ledger::load_in(own)?;
    let root_of = |_: Option<&str>, _: Option<&str>| Ok(Some(skills.to_path_buf()));
    install_at(d, set, skills, &|a| {
        super::skill_ledger::record_at(own, &root_of, a)
    })
}

/// `ccm-skill-install {}` → [`install_at`]：装进默认那一家的用户级根。
fn answer_install(d: &dyn Door, own: &Own) -> Result<CcmSkillInstalled, crate::common::said::Said> {
    install_recorded(d, own, &set()?, &skills_root()?)
}

/// 部署那一趟新的一份后端在那台换进落点之后，接着把它自己带着的整套装进 skills 根（`place_self::place_line` 调；
/// 生产 = 进程入口接上的那一套 · 默认那一家的用户级根，判据拿台架整套与临时目录喂）：回那一行 `skills` 那一格
/// （装上了 · 已是这一版 · 没装成与原因；装上了却没记进装记录也算没装成：没记的以后卸不掉）。装不成不挡换进落点。
pub(crate) fn after_place_at(
    d: &dyn Door,
    own: &Own,
    set: Result<Vec<&'static Skill>, crate::common::said::Said>,
    skills: Result<PathBuf, crate::common::said::Said>,
) -> deploy_contract::SkillsPlaced {
    use deploy_contract::SkillsPlaced;
    let installed = set.and_then(|set| skills.and_then(|at| install_recorded(d, own, &set, &at)));
    match installed {
        Ok(CcmSkillInstalled {
            record_failed: Some(why),
            ..
        }) => SkillsPlaced::Failed { why },
        Ok(got) if got.written.is_empty() => SkillsPlaced::Current,
        Ok(got) => SkillsPlaced::Installed {
            written: got.written,
        },
        Err(why) => SkillsPlaced::Failed { why: why.said },
    }
}

// ───────────────────────── 两条命令（扩展页 ccm 那一行经枢纽问被写那台） ─────────────────────────

/// `ccm-skill-state` 的回包。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct CcmSkillState {
    /// 落点（`<skills 根>`，每份装成它底下以那一份名字为名的目录）。
    pub dest: String,
    /// 内容会变的那几个（`<名>/<相对路径>`，缺的 ＋ 不一样的）；空 ⇒ 已是这一版。
    pub writes: Vec<String>,
    /// 要写、落点上已经有东西的那几份（装时先整个改名留作备份）。
    pub existing: Vec<String>,
    /// 内嵌那一套折出来的摘要。
    pub version: String,
    /// 根底下还在的手拷旧名（绝对路径）：不是 cc-monitor 放的，需手动删。
    pub retired: Vec<String>,
}

/// `ccm-skill-install` 的回包。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub struct CcmSkillInstalled {
    pub dest: String,
    /// 写了的那几个（`<名>/<相对路径>`；全一致 ⇒ 空）。
    pub written: Vec<String>,
    /// 覆盖前整个改名成的那几份目录（之前没装过 · 一致 ⇒ 空）。
    pub backups: Vec<String>,
    /// 装完根底下还在的手拷旧名（原样没动）。
    pub retired: Vec<String>,
    pub record_failed: Option<String>,
}

/// 装整套 ccm skill 之前看一眼（`ccm-skill-state`）。
pub struct CcmSkillStateCmd;
/// 把这台二进制带着的整套 ccm skill 装到这台（`ccm-skill-install`）。
pub struct CcmSkillInstallCmd;

codes! {
    /// `ccm-skill-state` 的码。
    pub enum CcmSkillStateErr {
        /// 这台找不到 skill 的根 · 各功能那几份没接上。
        Refused = "refused",
    }
}

impl Command for CcmSkillStateCmd {
    const NAME: &'static str = "ccm-skill-state";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = CcmSkillState;
    type Err = CcmSkillStateErr;
}

impl crate::wire::typed::Handle for CcmSkillStateCmd {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<CcmSkillState, CcmSkillStateErr> {
        answer_state().map_err(|f| crate::wire::typed::of_fail(f, CcmSkillStateErr::Refused))
    }
}

codes! {
    /// `ccm-skill-install` 的码。
    pub enum CcmSkillInstallErr {
        /// 内嵌那一份不是 UTF-8。
        BadFile = "bad_file",
        /// 找不到根 · 各功能那几份没接上 · 围栏不过 · 写没成。
        Refused = "refused",
    }
}

impl Command for CcmSkillInstallCmd {
    const NAME: &'static str = "ccm-skill-install";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = CcmSkillInstalled;
    type Err = CcmSkillInstallErr;
}

impl crate::wire::typed::Handle for CcmSkillInstallCmd {
    type Needs = crate::wire::typed::needs::FilesOwn;
    fn run(
        _req: crate::wire::typed::NoArgs,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<CcmSkillInstalled, CcmSkillInstallErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move {
            let (files, own) = (needs.0, &needs.1);
            answer_install(files, own)
                .map_err(|f| crate::wire::typed::of_fail(f, CcmSkillInstallErr::Refused))
        }
    }
}

/// 内嵌那一份的原文（只能装文本文件）。
fn text_of(rel: &str, bytes: &'static [u8]) -> Result<&'static str, crate::common::said::Said> {
    std::str::from_utf8(bytes).map_err(|_| {
        crate::common::said::Said::new(
            "bad_file",
            copy_text("beCcmSkill.embed.notUtf8", &[("rel", rel)]),
        )
    })
}

/// 记一份：每个内嵌文件一行、摘要是内嵌那一份的；`created` = 这一趟是不是新建的。
/// 全都一致那一形也记（盘上被别处换成了这一版之后，记录里不能还留着旧摘要）；记录没变写口不写盘。
fn record_one(
    s: &Skill,
    created: bool,
    record: Record,
) -> Result<Option<String>, crate::common::said::Said> {
    let mut files = std::collections::BTreeMap::new();
    for (rel, bytes) in s.files {
        let text = text_of(rel, bytes)?;
        files.insert(
            (*rel).to_string(),
            Recorded {
                digest: crate::common::digest::fnv_digest(text),
                created,
            },
        );
    }
    Ok(record(&RecordReq::Add {
        name: s.name.to_string(),
        files,
        project: None,
        // 只装默认那一家。
        agent: None,
    })
    .err()
    .map(|f| {
        copy_text(
            "beCcmSkill.record.failed",
            &[("name", s.name), ("why", &f.into_note())],
        )
    }))
}

/// 装一份：回（写了的 `<名>/<相对路径>`，备份落在哪）。全一致 ⇒ 一个字节不写、不备份。
fn install_one(
    d: &dyn Door,
    s: &Skill,
    skills: &Path,
    root: &str,
) -> Result<(Vec<String>, Option<String>), crate::common::said::Said> {
    let dest = skills.join(s.name);
    let dest_s = dest.display().to_string();
    let refused = |e: String| crate::common::said::Said::new("refused", e);
    // 逐文件比照「看一眼」那一份读（[`writes_of`]，读口上限比内嵌的每一份都大）：命令参考那几份比文件窗口看一眼的上限大。
    let all_same = door::stat_kind(d, &dest_s).map_err(refused)? == Some("dir".into())
        && writes_of(skills, s).is_empty();
    if all_same {
        return Ok((Vec::new(), None));
    }
    // ★ 可撤销：那一份的目录整个改名（原子）。已经一致时走不到这里 ⇒ 不攒垃圾备份。
    let backup = if door::stat_kind(d, &dest_s).map_err(refused)?.is_some() {
        let ts = crate::common::time::now_secs();
        let bak = format!("{}.bak-{ts}", s.name);
        let top_name = skills_name(skills);
        let (from, to) = (
            format!("{top_name}/{}", s.name),
            format!("{top_name}/{bak}"),
        );
        door::rename(d, root, &from, &to).map_err(|e| {
            refused(copy_text(
                "beCcmSkill.backup.failed",
                &[("dest", &dest_s), ("bak", &bak), ("why", &e)],
            ))
        })?;
        Some(dest.with_file_name(bak).display().to_string())
    } else {
        None
    };
    for (rel, bytes) in s.files {
        let text = text_of(rel, bytes)?;
        let at = rel_of(skills, s, rel);
        door::put(d, root, &at, text, None, false, true)
            .map_err(|e| crate::common::said::Said::new("refused", e.said()))?;
        // `scripts/` 下的与带 shebang 的都要可执行（装完不能跑等于没装）。Windows 上没有可执行位 ⇒ 只在说 POSIX 的那台上发。
        if crate::platform::paths::has_exec_bits()
            && (rel.starts_with("scripts/") || bytes.starts_with(b"#!"))
        {
            door::chmod(d, root, &at, 0o755).map_err(refused)?;
        }
    }
    Ok((
        s.files
            .iter()
            .map(|(rel, _)| format!("{}/{rel}", s.name))
            .collect(),
        backup,
    ))
}

/// 装到给定的 skills 根（可注入，判据拿临时目录跑）：逐份装、逐份记。
pub fn install_at(
    d: &dyn Door,
    set: &[&Skill],
    skills: &Path,
    record: Record,
) -> Result<CcmSkillInstalled, crate::common::said::Said> {
    let top = fenced_root(skills).map_err(|e| crate::common::said::Said::new("refused", e))?;
    let root = top.display().to_string();
    let (mut written, mut backups, mut failed): (Vec<String>, Vec<_>, Vec<_>) =
        (Vec::new(), Vec::new(), Vec::new());
    for s in set {
        // 半路写不成 ⇒ 那一句后面列出这一趟已写下的那几份（写过的用户文件要列得出）。
        let (w, bak) = install_one(d, s, skills, &root).map_err(|mut e| {
            if !written.is_empty() {
                e.said = copy_text(
                    "beCcmSkill.install.partial",
                    &[
                        ("why", e.said.as_str()),
                        ("files", &written.join(&copy_text("kit.text.sep", &[]))),
                    ],
                );
            }
            e
        })?;
        // 原有那一份已整个改名走 ⇒ 这一趟每个都是新建的；一致的那一份照取第一次的（写口管）。
        let created = !w.is_empty();
        written.extend(w);
        backups.extend(bak);
        failed.extend(record_one(s, created, record)?);
    }
    Ok(CcmSkillInstalled {
        dest: skills.display().to_string(),
        written,
        backups,
        retired: retired_at(skills),
        record_failed: (!failed.is_empty()).then(|| failed.join(" ")),
    })
}

/// 判据的台架整套（本包的判据与开了 `test-support` 的上层同用；控制面够不着登记处）：形状同真的 —— 常驻一份叫 [`RESIDENT_SKILL`]；
/// 一份带脚本、名字是 cc-bus 的入口名；一份只有文本。
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use super::{Skill, RESIDENT_SKILL};

    pub const RESIDENT: Skill = Skill {
        name: RESIDENT_SKILL,
        dir: "fixture/ccm",
        files: &[
            ("SKILL.md", b"---\nname: ccm\n---\nmap\n"),
            ("alpha.md", b"alpha\n"),
        ],
    };
    pub const ROTATION: Skill = Skill {
        name: "ccm-rotation",
        dir: "fixture/accounts/rotation",
        files: &[
            ("SKILL.md", b"---\nname: ccm-rotation\n---\nrotation\n"),
            ("lib.rhai", b"fn pick() { 1 }\n"),
        ],
    };
    pub const BUS: Skill = Skill {
        name: "cc-bus",
        dir: "fixture/bus",
        files: &[
            ("SKILL.md", b"---\nname: cc-bus\n---\nbus\n"),
            ("scripts/cc-bus", b"#!/bin/sh\nexec true\n"),
            ("scripts/cc-bus-peek.sh", b"peek\n"),
            ("scripts/cc-bus-send.sh", b"send\n"),
        ],
    };
    /// 台架整套（进程入口接上的那一手）：常驻那一份在前。
    pub fn fixture() -> Vec<&'static Skill> {
        vec![&RESIDENT, &ROTATION, &BUS]
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/ccm_skill_tests.rs"]
mod tests;
