//! 资产目录：每台后端把它看到的 skill 与 MCP（用户级 ＋ 这台上开过会话的项目里的）记成一份目录，目录在后端之间自动对上；
//! 装要用户点，装时内容原样拷 ＋ 标可疑项，不替用户改写。
//!
//! - 是后端自有状态（写经 `Own`）：`~/.cc-monitor/assets-catalog.json`，全仓只有本模块写它，写口（`answer_*` 三条）
//!   只从 `stream/inbound/` 那一扇门进来。不是用户文件 —— 用户的 skill / `.mcp.json` 本模块一个字节都不写。
//! - 只记「有哪些、定义是什么」：同步那条路上不往任何机器装东西。
//! - 目录里不带 MCP 的 `env` / `headers` 的值（只带键名），`digest` 按整条原文算：目录是在用户没点任何东西时自动抄到每台机器的，
//!   API key 不跟着走；「原样拷」发生在用户点「装」那一下、从来源那台现读。
//!
//! # 一台一快照 · 合并只有一句
//!
//! `machines[id]` 是那台机器自己扫出来的一整份（[`Snapshot`]），`gen` 是那台自己的代数（它自己那份变了才 +1）。
//! 同一台取 `gen` 大的那一份整份；自己那一格只认自己扫的（[`merge`]）。不比墙钟、删除随整份替换传播、幂等可交换 ⇒ 反复同步收敛。
//! 「这台缺什么」的判定（[`rows`]）也住这里。
//!
//! # 摘要
//!
//! FNV-1a 64（[`crate::common::digest::Fnv`]）—— 稳定、零新依赖。只答「相同 / 不同」，不防篡改。

use crate::common::digest::canonical;
use crate::common::said::IntoNote as _;
use crate::common::time::now_secs;
use crate::platform::fs::{Own, OwnLock, OwnPath};
use copy_core::copy_text;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// 目录的线上形（条目 · 备注 · 行 · 一台 · 整份回包 · 两条的入参）住 cmd-wire：两端照同一份写、照同一份解。
pub use cmd_wire::assets::{
    Asset, AssetsCatalogMergeReq, AssetsCatalogReq, CatalogFrom, CatalogIn, CatalogMachine,
    CatalogReply, CatalogRow, ExtKind, Note, OwnSet,
};

/// 「这台对那一条」的三态闭集（线上 `rows[].state`）。
#[cfg(test)]
pub const HERE_STATES: &[&str] = &[HERE_MISSING, HERE_DIFFERS, HERE_SAME];
/// 这台一条同名的都没有。
pub(crate) const HERE_MISSING: &str = "missing";
/// 这台有同名的，但没有一条与别处的摘要相同。
pub(crate) const HERE_DIFFERS: &str = "differs";
/// 这台有一条同名且摘要相同的。
pub(crate) const HERE_SAME: &str = "same";

// 一个 skill 最多走这么多个文件（超了 `summary.truncated`，摘要按已走到的算）：与装记录一趟收的上限同一个数（住装记录）。
use crate::control::machines::public::SKILL_MAX_FILES;
/// 一个文件最多读这么多字节进摘要（超了只记长度 ＋ `truncated`；装的那一侧那一个 `text = null` ＋ `why`）。
pub(crate) const SKILL_FILE_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 4 * 1024 * 1024,
    over: cap_core::Over::DegradeAndSay,
};

/// 资产目录：状态（读不出来不覆盖；版本照声明表、在顶层 `version`，更新的格式整份不认 —— 读写口管）。
/// 旧文件里的 `"v":1` 读的时候不认、写的时候不再写。
const DOC: crate::common::own_state::Doc<Catalog> =
    crate::common::own_state::Doc::of(&relay_route_core::ASSET_CATALOG_FILE);
/// 机器 id 的长度上限（入参校验用；本模块生成的是 16 个十六进制字符）。
const MAX_ID_BYTES: usize = 64;

/// MCP 定义里**原样**进目录的字段。其余字段只记键名（未知字段可能装着密钥）。
pub(crate) const MCP_VERBATIM_FIELDS: &[&str] = &["args", "command", "cwd", "type", "url"];
/// MCP 定义里**只记键名**的对象字段（值是密钥的常见住处）。
pub(crate) const MCP_KEYS_ONLY_FIELDS: &[&str] = &["env", "headers"];

/// 一台机器自己扫出来的一整份。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// 那台自报的称呼（`user@host`，尽力而为；只给人看）。
    pub label: String,
    /// 那台自己的代数：它自己那份变了才 +1。合并只比它。
    pub gen: u64,
    /// 那一代出生的时刻（那台自己的钟，unix 秒；只给人看，**不参与合并**）。
    pub seen_at: u64,
    pub assets: Vec<Asset>,
    /// 那台上开过会话的项目目录（装到项目时给人选；随整份一起换）。
    #[serde(default)]
    pub project_dirs: Vec<String>,
    /// 用户在这台上写下的备注（[`entry_key`] → 那一条）。随整份一起同步；生效的是各台里 `rev` 最大的那一条（[`note_of`]）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, Note>,
    /// 这台的用户级 MCP 是各账号共用的那一份（这台有账号库）⇒ 全局那一级能装、能卸；否则只读。随整份同步。
    #[serde(default, skip_serializing_if = "is_false")]
    pub shared_mcp: bool,
    /// 那台自己的整套 ccm skill（名单 · 摘要；那台扫目录时自己记，[`refresh_self`]）。随整份同步；旧后端的快照没有这一格。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ccm: Option<OwnSet>,
}

/// 一套 ccm skill 的名单与摘要（摘要照 `embedded_digest`，扩展页 ccm 那一行就拿它比那台用户级那几份折出来的）。
pub(crate) fn own_set_of(set: &[&crate::control::machines::public::Skill]) -> OwnSet {
    OwnSet {
        names: set.iter().map(|s| s.name.to_string()).collect(),
        digest: crate::control::machines::public::embedded_digest(set),
    }
}

/// 这台自己的整套（进程入口接上的那一手；没接上 ⇒ 缺）。
fn own_set_here() -> Option<OwnSet> {
    crate::control::machines::public::set()
        .ok()
        .map(|set| own_set_of(&set))
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// 「上次来看扩展页」那两格（本机那一份自己记，不随同步走）：`prev` 之后第一次见到的条目算「新见到」。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visits {
    pub prev: u64,
    pub last: u64,
}

/// 目录文件的全部内容。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    /// 这台机器的 id（第一次记目录时生成，之后不变）。
    #[serde(rename = "self")]
    pub self_id: String,
    pub machines: BTreeMap<String, Snapshot>,
    /// 每个条目（[`entry_key`]）在这台目录里第一次出现的时刻（这台的钟，unix 秒）。只这台自己用，不随同步走。
    #[serde(default)]
    pub known: BTreeMap<String, u64>,
    #[serde(default)]
    pub visits: Visits,
}

/// 一台这一趟扫出来的全部：条目 · 开过会话的项目 · 读不出来的那几份。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Scanned {
    pub assets: Vec<Asset>,
    pub projects: Vec<String>,
    pub problems: Vec<String>,
    /// 这台有账号库（用户级 MCP 是各账号共用的那一份）。
    pub shared_mcp: bool,
}

/// 一个条目的键（家 ＋ 种类 ＋ 名字 ＋ 来源键）：「新见到」· 备注按它记，与扩展页一行一一对上。
/// 缺省那一家（`agent` = `None`）⇒ `种类/名字`（同只有一家时那一形）；别的家 ⇒ `家/种类/名字`，同名不相撞；
/// 有来源键（同名插件几个来源各一行，[`super::ext::source_key`]）⇒ 后面接 `|来源键`（那一家的写法里常带 `@`，分隔不用它）。
pub(crate) fn entry_key(
    agent: Option<&str>,
    kind: ExtKind,
    name: &str,
    source: Option<&str>,
) -> String {
    let base = match agent {
        None => format!("{}/{name}", kind.as_str()),
        Some(a) => format!("{a}/{}/{name}", kind.as_str()),
    };
    match source {
        None => base,
        Some(s) => format!("{base}|{s}"),
    }
}

/// 一条条目的键（[`entry_key`]，来源键照 [`super::ext::source_key`]）。
pub(crate) fn asset_key(a: &Asset) -> String {
    entry_key(
        a.agent.as_deref(),
        a.kind,
        &a.name,
        super::ext::source_key(a).as_deref(),
    )
}

/// 一家的条目带上家（线上那一格经 [`crate::agents::family_tag`]：缺省那一家不写、别的家写上它，判在 [`crate::agents::unless_default`]）。
/// 这里只记那一格（`Option<AgentKind>`）；对人的叫法不在这里拼，只经 [`crate::agents::family_said_among`]。
pub(crate) fn tag_family(kind: &str, default: Option<&str>, assets: &mut [Asset]) {
    let agent = crate::agents::family_tag(kind, default);
    for a in assets {
        a.agent = agent.clone();
    }
}

/// 各家扫出来的（[`crate::agents::asset_sightings`]，照 `registry` 那几家）⇒ 一份带家、排好序的条目（家 · 种类 · 名字 · 项目）＋ 读不出来的那几句。
pub(crate) fn assets_of_families(
    registry: &[crate::agents::Adapter],
    sightings: &[(&'static str, crate::agents::Sightings)],
) -> (Vec<Asset>, Vec<String>) {
    let default = crate::agents::asset_default_among(registry);
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for (kind, s) in sightings {
        let (mut assets, p) = assets_from(std::slice::from_ref(s));
        tag_family(kind, default, &mut assets);
        out.extend(assets);
        problems.extend(p);
    }
    out.sort_by(|a, b| {
        (&a.agent, &a.kind, &a.name, &a.project).cmp(&(&b.agent, &b.kind, &b.name, &b.project))
    });
    (out, problems)
}

// ───────────────────────── 摘要（纯） ─────────────────────────

/// 一条 MCP 定义 → 目录条目。`digest` 按**整条原文**（含密钥值）的规范写法算；`summary` 去掉密钥值。
pub(crate) fn mcp_asset(
    project: Option<&str>,
    name: &str,
    def: &Value,
    file: Option<&Path>,
) -> Asset {
    let mut f = crate::common::digest::Fnv::default();
    f.part(ExtKind::Mcp.as_str().as_bytes())
        .part(canonical(def).as_bytes());
    Asset {
        agent: None,
        kind: ExtKind::Mcp,
        name: name.to_string(),
        project: project.map(str::to_string),
        dir: file.map(|p| p.display().to_string()),
        digest: f.hex(),
        summary: mcp_summary(def),
        off: false,
    }
}

/// 去掉密钥值的那一份：[`MCP_VERBATIM_FIELDS`] 原样；[`MCP_KEYS_ONLY_FIELDS`] 只留键名（排序）；
/// 其余字段只留键名（`otherKeys`）。定义本身不是对象 ⇒ `{"shape":"not-an-object"}`（原样值不进目录）。
pub(crate) fn mcp_summary(def: &Value) -> Value {
    let Some(obj) = def.as_object() else {
        return json!({ "shape": "not-an-object" });
    };
    let mut out = Map::new();
    let mut other: Vec<String> = Vec::new();
    for (k, v) in obj {
        if MCP_VERBATIM_FIELDS.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
        } else if MCP_KEYS_ONLY_FIELDS.contains(&k.as_str()) {
            let mut keys: Vec<String> = v
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            keys.sort();
            out.insert(format!("{k}Keys"), json!(keys));
        } else {
            other.push(k.clone());
        }
    }
    if !other.is_empty() {
        other.sort();
        out.insert("otherKeys".into(), json!(other));
    }
    Value::Object(out)
}

/// 一个 skill 目录 → 目录条目。按（相对路径, 内容）逐个进摘要；文件链接按它指向的内容算（目录链接不下去）。
/// 可执行位不进摘要：读执行位是平台原语（只许住 `platform/`）⇒ 只差 `chmod +x` 的两份判成「相同」。
pub(crate) fn skill_asset(
    project: Option<&str>,
    name: &str,
    dir: &Path,
    description: Option<&str>,
) -> Asset {
    let mut f = crate::common::digest::Fnv::default();
    f.part(ExtKind::Skill.as_str().as_bytes());
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut binary = false;
    // 摘要没能按全部内容算的那几处（降级要说清是哪一个，不是只给一个布尔）。
    let mut notice: Vec<String> = Vec::new();
    let walk = crate::platform::fs::walk(dir)
        .follow_links(false)
        .min_depth(1)
        .sort_by_file_name();
    for ent in walk {
        let ent = match ent {
            Ok(e) => e,
            Err(e) => {
                let kind = e
                    .io_error()
                    .map_or(std::io::ErrorKind::Other, std::io::Error::kind);
                notice.push(
                    crate::common::said::Said::with_raw(
                        copy_text(
                            "beAssetCatalog.digest.walkFailed",
                            &[("why", &copy_core::io_reason(kind))],
                        ),
                        &e,
                    )
                    .into_note(),
                );
                continue;
            }
        };
        if ent.file_type().is_dir() {
            continue;
        }
        if files >= SKILL_MAX_FILES {
            notice.push(copy_text(
                "beAssetCatalog.digest.tooMany",
                &[("max", &SKILL_MAX_FILES.to_string())],
            ));
            break;
        }
        files += 1;
        let rel = ent
            .path()
            .strip_prefix(dir)
            .unwrap_or(ent.path())
            .to_string_lossy()
            .replace('\\', "/");
        f.part(rel.as_bytes());
        // 链接：跟到底看它是什么（装到别处时拷过去的是内容，不是链接）；指向目录的不下去。
        let len = match crate::platform::fs::Ro::metadata(ent.path()) {
            Ok(m) if m.is_file() => m.len(),
            _ => {
                notice.push(copy_text(
                    "beAssetCatalog.digest.notRegular",
                    &[("rel", &rel.to_string())],
                ));
                f.part(b"not-a-file");
                continue;
            }
        };
        bytes += len;
        match crate::platform::fs::Ro::read_capped(ent.path(), SKILL_FILE_CAP) {
            Ok(body) => {
                if body.contains(&0) || std::str::from_utf8(&body).is_err() {
                    binary = true;
                }
                f.part(&body);
            }
            Err(error) => {
                // 那一句只带原因词；系统原话进日志（摘要提示那一格没有详情位）。
                notice.push(
                    error
                        .wrap(|why| {
                            copy_text(
                                "beAssetCatalog.digest.lenOnly",
                                &[("rel", &rel), ("why", why)],
                            )
                        })
                        .into_note(),
                );
                f.part(b"len").part(&len.to_le_bytes());
            }
        }
    }
    Asset {
        agent: None,
        kind: ExtKind::Skill,
        name: name.to_string(),
        project: project.map(str::to_string),
        dir: Some(dir.display().to_string()),
        digest: f.hex(),
        summary: json!({
            "description": description,
            "files": files,
            "bytes": bytes,
            "binary": binary,
            "truncated": !notice.is_empty(),
            "notice": notice,
        }),
        off: false,
    }
}

/// 插件开关出处的线上写法（目录 `summary.from`；字由扩展页那一层写）。
pub(crate) fn plugin_from_code(from: crate::agents::PluginFrom) -> &'static str {
    use crate::agents::PluginFrom as F;
    match from {
        F::Managed => "managed",
        F::Local => "local",
        F::Project => "project",
        F::User => "user",
        F::Manifest => "manifest",
    }
}

/// 一个插件 → 目录条目。`digest` 按市场 · 版本 · 组成算（同一版各台相同）；开不开不进摘要，记在 `off`。
/// 那一家的写法原样记进 `summary.key`（[`plugin_exec::KEY`](super::plugin_exec::KEY)：装 · 删交它、列出来照它比）。
pub(crate) fn plugin_asset(p: &crate::agents::PluginSeen) -> Asset {
    let parts = json!({
        "skills": p.parts.skills,
        "commands": p.parts.commands,
        "agents": p.parts.agents,
        "hooks": p.parts.hooks,
        "mcp": p.parts.mcp,
    });
    let mut f = crate::common::digest::Fnv::default();
    f.part(ExtKind::Plugin.as_str().as_bytes())
        .part(p.market.as_bytes())
        .part(p.version.as_deref().unwrap_or("").as_bytes())
        .part(canonical(&parts).as_bytes());
    Asset {
        agent: None,
        kind: ExtKind::Plugin,
        name: p.name.clone(),
        project: p.project.clone(),
        dir: Some(p.root.display().to_string()),
        digest: f.hex(),
        summary: json!({
            (super::plugin_exec::KEY): p.key,
            "market": p.market,
            "version": p.version,
            "description": p.description,
            "parts": parts,
            "from": plugin_from_code(p.from),
        }),
        off: !p.on,
    }
}

/// 适配层的原始事实 → 排好序的条目（skill 在前，同种按名字、MCP 再按项目）。
pub(crate) fn assets_from(sightings: &[crate::agents::Sightings]) -> (Vec<Asset>, Vec<String>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for s in sightings {
        for k in &s.skills {
            out.push(skill_asset(
                k.project.as_deref(),
                &k.name,
                &k.dir,
                k.description.as_deref(),
            ));
        }
        for m in &s.mcp {
            out.push(mcp_asset(
                m.project.as_deref(),
                &m.name,
                &m.def,
                Some(&m.file),
            ));
        }
        out.extend(s.plugins.iter().map(plugin_asset));
        problems.extend(s.problems.iter().cloned());
    }
    out.sort_by(|a, b| (&a.kind, &a.name, &a.project).cmp(&(&b.kind, &b.name, &b.project)));
    (out, problems)
}

/// 这台上开过会话的项目目录：取历史清单那一份（项目清单每一行的 `projectPath`），不另起一份扫描。
/// 列不出来 ⇒ 空 ＋ 一句话（「这台没有项目」与「这台的项目列不出来」不许合成一句）。
pub(crate) fn session_projects() -> (Vec<String>, Option<String>) {
    session_projects_at(&crate::agents::local_homes())
}

/// [`session_projects`] 的本体：agent 的家由调用方给（判据拿临时家目录喂）。
pub(crate) fn session_projects_at(
    agent_home: impl crate::agents::IntoHomes,
) -> (Vec<String>, Option<String>) {
    let agent_home = crate::agents::IntoHomes::into_homes(agent_home);
    let projects = match crate::history::listing::list_projects(&agent_home) {
        Ok(p) => p.unwrap_or_default(),
        Err(e) => return (Vec::new(), Some(e)),
    };
    let mut dirs: Vec<String> = projects
        .into_iter()
        .map(|p| p.project_path)
        .filter(|p| Path::new(p).is_absolute())
        .collect();
    dirs.sort();
    dirs.dedup();
    (dirs, None)
}

/// 这台现扫一次：先取项目清单，再交适配层扫用户级 ＋ 那几个项目；扫出的插件再照各家自己的列表标经不经插件命令管。
pub(crate) fn scan_here() -> Scanned {
    let (projects, why) = session_projects();
    let (mut assets, mut problems) = assets_of_families(
        crate::agents::REGISTRY,
        &crate::agents::asset_sightings(&projects, &|kind| {
            crate::accounts::manage::mcp_share_exec::user_mcp_file(kind)
        }),
    );
    problems.extend(super::plugin_exec::mark_by_command(
        crate::agents::REGISTRY,
        &mut assets,
        &super::plugin_exec::run_listing,
    ));
    problems.extend(why);
    Scanned {
        assets,
        projects,
        problems,
        shared_mcp: shared_mcp_at(crate::platform::paths::home_dir().as_deref()),
    }
}

/// 家目录 `home` 底下有没有账号库（用户级 MCP 是各账号共用的那一份）：照家原样拼，家名不是 UTF-8 也照实带。家说不出 ⇒ 没有。
pub(crate) fn shared_mcp_at(home: Option<&Path>) -> bool {
    home.and_then(crate::accounts::manage::mcp_share_exec::store_path_in)
        .is_some()
}

// ───────────────────────── 合并与判定（纯） ─────────────────────────

/// 一份新目录（这台第一次记）。
pub(crate) fn fresh(self_id: String) -> Catalog {
    Catalog {
        self_id,
        machines: BTreeMap::new(),
        known: BTreeMap::new(),
        visits: Visits::default(),
    }
}

/// 把这台刚扫出来的那一份（连这台自己的整套 ccm skill）放进自己那一格。**真变了**（条目 · 项目清单 · 称呼 · 整套有一样不同）
/// 才 `gen + 1`、记时刻，回 `true`。
pub(crate) fn refresh_self(
    cat: &mut Catalog,
    assets: Vec<Asset>,
    projects: Vec<String>,
    label: &str,
    ccm: Option<OwnSet>,
    now: u64,
) -> bool {
    let id = cat.self_id.clone();
    if let Some(cur) = cat.machines.get(&id) {
        if cur.assets == assets
            && cur.project_dirs == projects
            && cur.label == label
            && cur.ccm == ccm
        {
            return false;
        }
    }
    let gen = cat.machines.get(&id).map_or(0, |s| s.gen) + 1;
    let (notes, shared_mcp) = cat
        .machines
        .get(&id)
        .map(|s| (s.notes.clone(), s.shared_mcp))
        .unwrap_or_default();
    cat.machines.insert(
        id,
        Snapshot {
            label: label.to_string(),
            gen,
            seen_at: now,
            assets,
            project_dirs: projects,
            notes,
            shared_mcp,
            ccm,
        },
    );
    true
}

/// 这台有没有账号库记进自己那一格：变了才 `gen + 1`，回「变了没有」。自己那一格还没有 ⇒ 不记。
pub(crate) fn mark_shared_mcp(cat: &mut Catalog, shared: bool, now: u64) -> bool {
    let id = cat.self_id.clone();
    match cat.machines.get_mut(&id) {
        Some(me) if me.shared_mcp != shared => {
            me.shared_mcp = shared;
            me.gen += 1;
            me.seen_at = now;
            true
        }
        _ => false,
    }
}

/// 一个条目现在生效的备注：各台里 `rev` 最大的那一条（打平按机器 id）；没有 / 清掉了 ⇒ `None`。
pub(crate) fn note_of(cat: &Catalog, key: &str) -> Option<String> {
    cat.machines
        .iter()
        .filter_map(|(id, s)| s.notes.get(key).map(|n| (n.rev, id, n)))
        .max_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)))
        .map(|(_, _, n)| n.text.clone())
        .filter(|t| !t.is_empty())
}

/// 用户写 / 改 / 清（空串）一条备注：记进**这台自己那一格**（真变了才 `gen + 1`），随目录推到别的后端。回「变了没有」。
/// 自己那一格还没有 ⇒ 不记（调用方先现扫一次）。
pub(crate) fn set_note(cat: &mut Catalog, key: &str, text: &str, now: u64) -> bool {
    let text = text.trim();
    if note_of(cat, key).as_deref().unwrap_or("") == text {
        return false;
    }
    let rev = cat
        .machines
        .values()
        .filter_map(|s| s.notes.get(key).map(|n| n.rev))
        .max()
        .unwrap_or(0)
        + 1;
    let id = cat.self_id.clone();
    let Some(me) = cat.machines.get_mut(&id) else {
        return false;
    };
    me.notes.insert(
        key.to_string(),
        Note {
            text: text.to_string(),
            rev,
        },
    );
    me.gen += 1;
    me.seen_at = now;
    true
}

/// 目录里任何一台有、`known` 里还没有的条目记下第一次见到的时刻。回「记了没有」（只影响要不要落盘，不算目录变了）。
pub(crate) fn note_known(cat: &mut Catalog, now: u64) -> bool {
    let keys: Vec<String> = cat
        .machines
        .values()
        .flat_map(|s| s.assets.iter().map(asset_key))
        .collect();
    let mut noted = false;
    for k in keys {
        if let std::collections::btree_map::Entry::Vacant(e) = cat.known.entry(k) {
            e.insert(now);
            noted = true;
        }
    }
    noted
}

/// 把别处传来的各台快照并进来：**同一台取 `gen` 大的整份**；这台自己那一格一律不收。回「真变了没有」。
pub(crate) fn merge(cat: &mut Catalog, incoming: BTreeMap<String, Snapshot>) -> bool {
    let mut changed = false;
    for (id, snap) in incoming {
        if id == cat.self_id {
            continue;
        }
        let newer = cat.machines.get(&id).is_none_or(|old| snap.gen > old.gen);
        if newer {
            cat.machines.insert(id, snap);
            changed = true;
        }
    }
    changed
}

/// 「别的机器有的，这台怎样」—— 每个（家, 种类, 名字）一行（两家同名各一行），只列别处有的。判定只在这里。
pub(crate) fn rows(cat: &Catalog) -> Vec<CatalogRow> {
    let mine: Vec<&Asset> = cat
        .machines
        .get(&cat.self_id)
        .map(|s| s.assets.iter().collect())
        .unwrap_or_default();
    let mut by_key: BTreeMap<(Option<cmd_wire::AgentKind>, ExtKind, String), Vec<CatalogFrom>> =
        BTreeMap::new();
    for (id, snap) in &cat.machines {
        if *id == cat.self_id {
            continue;
        }
        for a in &snap.assets {
            by_key
                .entry((a.agent.clone(), a.kind, a.name.clone()))
                .or_default()
                .push(CatalogFrom {
                    machine: id.clone(),
                    project: a.project.clone(),
                    digest: a.digest.clone(),
                    summary: a.summary.clone(),
                });
        }
    }
    by_key
        .into_iter()
        .map(|((agent, kind, name), from)| {
            let here: Vec<&&Asset> = mine
                .iter()
                .filter(|a| a.agent == agent && a.kind == kind && a.name == name)
                .collect();
            let state = if here.is_empty() {
                HERE_MISSING
            } else if here
                .iter()
                .any(|a| from.iter().any(|f| f.digest == a.digest))
            {
                HERE_SAME
            } else {
                HERE_DIFFERS
            };
            CatalogRow {
                agent,
                kind,
                name,
                state: state.to_string(),
                from,
            }
        })
        .collect()
}

/// 一份目录的线上形状（两条命令共用）。
pub(crate) fn wire(
    cat: &Catalog,
    problems: &[String],
    changed: bool,
    path: Option<&Path>,
) -> CatalogReply {
    let machines = cat
        .machines
        .iter()
        .map(|(id, s)| CatalogMachine {
            id: id.clone(),
            label: s.label.clone(),
            gen: s.gen,
            seen_at: s.seen_at,
            assets: s.assets.clone(),
            project_dirs: s.project_dirs.clone(),
            notes: s.notes.clone(),
            shared_mcp: s.shared_mcp,
            ccm: s.ccm.clone(),
        })
        .collect();
    CatalogReply {
        self_id: cat.self_id.clone(),
        machines,
        rows: rows(cat),
        problems: problems.to_vec(),
        changed,
        path: path.map(|p| p.display().to_string()),
    }
}

/// 收进来的各台 ⇒ 快照（解码器管形状；种类不在闭集也是解码器拒；这里只判解码器判不了的：id 空 / 太长 ⇒ `bad_args`，不猜）。
pub(crate) fn machines_of(
    incoming: Vec<CatalogMachine>,
) -> Result<BTreeMap<String, Snapshot>, crate::common::said::Said> {
    let mut out = BTreeMap::new();
    for m in incoming {
        if m.id.is_empty() || m.id.len() > MAX_ID_BYTES {
            return Err(crate::common::contract::malformed_said(
                "a machine `id` is missing, empty or too long",
            )
            .coded("bad_args"));
        }
        out.insert(
            m.id,
            Snapshot {
                label: m.label,
                gen: m.gen,
                seen_at: m.seen_at,
                assets: m.assets,
                project_dirs: m.project_dirs,
                notes: m.notes,
                shared_mcp: m.shared_mcp,
                ccm: m.ccm,
            },
        );
    }
    Ok(out)
}

// ───────────────────────── 这台机器的事实 ─────────────────────────

fn home() -> Option<PathBuf> {
    crate::platform::paths::home_dir()
}

/// 生成这台的 id：（家目录, 称呼, 纳秒, pid）的摘要。只在目录文件不存在时调一次。
fn new_machine_id() -> String {
    let nanos = crate::common::time::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    machine_id_of(
        home().as_deref(),
        &crate::common::id::machine_label(),
        nanos,
        std::process::id(),
    )
}

/// [`new_machine_id`] 的摘要本体（判据直接喂）：家目录照字节进摘要，不先转成字。
fn machine_id_of(home: Option<&Path>, label: &str, nanos: u128, pid: u32) -> String {
    let mut f = crate::common::digest::Fnv::default();
    f.part(home.map_or(&[][..], |h| h.as_os_str().as_encoded_bytes()))
        .part(label.as_bytes())
        .part(&nanos.to_le_bytes())
        .part(&pid.to_le_bytes());
    f.hex()
}

/// 读一次目录文件。三态：没有（第一次）/ 读得懂 / 读不出来（**不覆盖**）。更新的格式整份不认。
pub(crate) type Read = crate::common::own_state::Read<Catalog>;

pub(crate) fn read_at(path: &Path) -> Read {
    DOC.read(path)
}

/// **全仓唯一的写者**（经读写口整份原子写、带版本）。`dir` 是目录文件那一层（[`update_at`] 在拿锁之前建）。
fn write_at(
    own: &Own,
    dir: &OwnPath,
    held: &OwnLock,
    cat: &Catalog,
) -> Result<(), crate::common::said::Said> {
    DOC.write(own, dir, held, cat)
}

//
// 读—改—写整段在那个目录的跨进程锁里（`platform/lock.rs`，[`update_at`] 开头拿）：首建时第二个进程读到第一个写下的 `self`、
// 不再生出第二个 id；同一台两个进程各自 +1 代数变成串行。

/// 这台机器现扫一次、并进 `incoming`（若有）、真变了才落盘。**可喂夹具**：路径与扫描结果由调用方给。
pub(crate) fn update_at(
    own: &Own,
    scanned: Scanned,
    label: &str,
    incoming: Option<BTreeMap<String, Snapshot>>,
) -> Result<CatalogReply, crate::common::said::Said> {
    let (cat, problems, changed) = update_with(own, scanned, label, incoming, false, now_secs())?;
    let path = own.at_home(DOC.rel).ok();
    Ok(wire(
        &cat,
        &problems,
        changed,
        path.as_ref().map(OwnPath::as_path),
    ))
}

/// [`update_at`] 的本体：交回并好的整份（扩展页的表从它算）。`visit` ⇒ 这一趟算「来看了一次」（挪 [`Visits`]）。
/// 回 `(目录, 读不出来的那几份, 目录真变了没有)`；「新见到」的记账与来看那两格变了也落盘，但不算目录变了（不触发扇出）。
pub(crate) fn update_with(
    own: &Own,
    scanned: Scanned,
    label: &str,
    incoming: Option<BTreeMap<String, Snapshot>>,
    visit: bool,
    now: u64,
) -> Result<(Catalog, Vec<String>, bool), crate::common::said::Said> {
    update_core(own, Some(scanned), label, incoming, visit, None, now)
}

/// 这台自己那一格在不在目录里（读一次文件；读不出来 ⇒ 当不在，交给要现扫的那一路去判读不出来）。
fn self_slot_present(own: &Own) -> bool {
    let Ok(file) = own.at_home(DOC.rel) else {
        return false;
    };
    matches!(read_at(file.as_path()), Read::Present(c) if c.machines.contains_key(&c.self_id))
}

/// 要不要现扫这台：只在刷新自己那一格时 —— 调用方要刷新（`refresh`），或者自己那一格还没有。
fn scan_if(own: &Own, refresh: bool, scan: &dyn Fn() -> Scanned) -> Option<Scanned> {
    (refresh || !self_slot_present(own)).then(scan)
}

/// 并别处的整份（`assets-catalog-merge` 的本体，现扫那一手可喂）：并的是空的一份 ＝ 只刷新自己那一格（现扫一次）；
/// 非空的只改元数据，自己那一格还没有才先现扫一次。
pub(crate) fn merge_with(
    req: AssetsCatalogMergeReq,
    own: &Own,
    label: &str,
    scan: &dyn Fn() -> Scanned,
    now: u64,
) -> Result<CatalogReply, crate::common::said::Said> {
    let incoming = machines_of(req.catalog.machines)?;
    let scanned = scan_if(own, incoming.is_empty(), scan);
    let (cat, problems, changed) =
        update_core(own, scanned, label, Some(incoming), false, None, now)?;
    let path = own.at_home(DOC.rel).ok();
    Ok(wire(
        &cat,
        &problems,
        changed,
        path.as_ref().map(OwnPath::as_path),
    ))
}

/// 记一笔备注（`(条目键, 正文)`，见 [`set_note`]）进这台自己那一格、落盘（现扫那一手可喂）：只改元数据，
/// 自己那一格还没有才先现扫一次。回（整份, 目录真变了没有）。
pub(crate) fn note_with(
    key: &str,
    text: &str,
    own: &Own,
    label: &str,
    scan: &dyn Fn() -> Scanned,
    now: u64,
) -> Result<(Catalog, bool), crate::common::said::Said> {
    let scanned = scan_if(own, false, scan);
    update_core(own, scanned, label, None, false, Some((key, text)), now).map(|(c, _, ch)| (c, ch))
}

/// 读—改—写一趟。`scanned` 是这台刚现扫的那一份：有 ⇒ 刷新自己那一格；没有 ⇒ 自己那一格原样留（纯元数据写）。
fn update_core(
    own: &Own,
    scanned: Option<Scanned>,
    label: &str,
    incoming: Option<BTreeMap<String, Snapshot>>,
    visit: bool,
    note: Option<(&str, &str)>,
    now: u64,
) -> Result<(Catalog, Vec<String>, bool), crate::common::said::Said> {
    let no_home = |_| {
        crate::common::said::Said::new("io_failed", copy_text("beAssetCatalog.write.noHome", &[]))
    };
    let dir = own.home_dir().map_err(no_home)?;
    let file = own.at_home(DOC.rel).map_err(no_home)?;
    let path = file.as_path();
    own.ensure_dir(&dir).map_err(|e| {
        crate::common::said::Said::new(
            "io_failed",
            crate::common::said::Said::with_raw(
                copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &dir.as_path().display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            ),
        )
    })?;
    let held = own
        .lock(&dir)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    let mut cat = match read_at(path) {
        Read::Present(c) => c,
        Read::Absent => fresh(new_machine_id()),
        Read::Unreadable(why) => {
            return Err(crate::common::said::Said::new("catalog_unreadable", why))
        }
    };
    let mut changed = false;
    let mut problems = Vec::new();
    if let Some(Scanned {
        assets,
        projects,
        problems: seen,
        shared_mcp,
    }) = scanned
    {
        changed |= refresh_self(&mut cat, assets, projects, label, own_set_here(), now);
        changed |= mark_shared_mcp(&mut cat, shared_mcp, now);
        problems = seen;
    }
    if let Some(inc) = incoming {
        changed |= merge(&mut cat, inc);
    }
    if let Some((key, text)) = note {
        changed |= set_note(&mut cat, key, text, now);
    }
    let mut dirty = changed | note_known(&mut cat, now);
    if visit {
        cat.visits = Visits {
            prev: cat.visits.last,
            last: now,
        };
        dirty = true;
    }
    if dirty || !path.exists() {
        write_at(own, &dir, &held, &cat)
            .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    }
    Ok((cat, problems, changed))
}

/// 扩展页那一问（**写口**，只从 `stream/inbound/` 递出去）：这台现扫一次、记下，交回并好的整份（`visit` 见 [`update_with`]）。
pub fn answer_current(
    visit: bool,
    own: &Own,
) -> Result<(Catalog, Vec<String>), crate::common::said::Said> {
    let (cat, problems, _) = update_with(
        own,
        scan_here(),
        &crate::common::id::machine_label(),
        None,
        visit,
        now_secs(),
    )?;
    Ok((cat, problems))
}

/// 扩展页写备注那一问（**写口**，只从 `stream/inbound/` 递出去）：把备注记进自己那一格（只改元数据，见 [`note_with`]），交回整份。
pub fn answer_note(key: &str, text: &str, own: &Own) -> Result<Catalog, crate::common::said::Said> {
    note_with(
        key,
        text,
        own,
        &crate::common::id::machine_label(),
        &scan_here,
        now_secs(),
    )
    .map(|(c, _)| c)
}

/// `assets-catalog`：这台现扫一次、记下（变了才写），回整份目录 ＋「这台缺什么」。
pub fn answer_catalog(own: &Own) -> Result<CatalogReply, crate::common::said::Said> {
    update_at(own, scan_here(), &crate::common::id::machine_label(), None)
}

/// `assets-catalog-merge`：把 `catalog`（别的后端的整份）并进来，回整份目录 ＋「这台缺什么」。
/// 空的一份 ＝ 只刷新这台自己那一格（现扫一次）；非空的只改元数据（见 [`merge_with`]）。
pub fn answer_merge(
    req: AssetsCatalogMergeReq,
    own: &Own,
) -> Result<CatalogReply, crate::common::said::Said> {
    merge_with(
        req,
        own,
        &crate::common::id::machine_label(),
        &scan_here,
        now_secs(),
    )
}

#[cfg(test)]
#[path = "../../../tests/backend/assets/asset_catalog_tests.rs"]
mod tests;
