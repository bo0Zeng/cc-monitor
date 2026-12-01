//! **读盘那一半**：把账号库此刻的样子读成一份 [`Snapshot`]（只读；不跟链接地看每一项）。
//! 算计划、核对都只吃这份快照，不再碰盘 —— 判据拿临时家目录真建一套、读成快照再喂给它们。

use super::model::Manifest;
use crate::common::said::IntoNote as _;
use crate::platform::acct_view::{self, Item};
use cap_core::{Cap, Over};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// 清单读取上限：只住声明表那一行（`relay_route_core::ACCOUNTS_MANIFEST_FILE`）。
const MAX_MANIFEST_BYTES: Cap = relay_route_core::ACCOUNTS_MANIFEST_FILE.row.cap;
/// 一份撤销清单的读取上限：超了这一份备份不能用来回滚，照实记一行、跳过。
const MAX_UNDO_BYTES: Cap = Cap {
    bytes: 4 * 1024 * 1024,
    over: Over::SkipAndSay,
};

/// 备份目录名的前缀（`<账号库>/.backup-<时间戳>`）。
pub(crate) const BACKUP_PREFIX: &str = ".backup-";
/// 备份目录里记「这一趟改了什么」的那份（每行 `RESTORE\t<路径>` 或 `DELETE\t<路径>`）。
pub(crate) const UNDO_NAME: &str = "undo.tsv";
/// 还原过之后留的标记：同一编号再交时照它判重放、不再动盘。
pub(crate) const ROLLED_BACK_NAME: &str = ".rolled-back";

/// 清单的文件名（账号库目录下；住址只在契约 crate）。
pub(crate) const MANIFEST_FILE: &str = relay_route_core::ACCOUNTS_MANIFEST_NAME;

/// 这台的家目录（经文件管理面问），照这一族的写法交出（`/` 分隔：Windows 上 `C:/Users/…`，[`acct_view::slash_form`]）。
/// 账号库这一族拿家目录只经这里，拼接与比较（[`join`] · [`is_under`]）才只有一种写法。门拒了 ⇒ 门那一侧的那一份整份交回（码 · 那一句 · 原话）。
pub(crate) fn home(d: &dyn crate::common::door::Door) -> Result<String, crate::common::said::Said> {
    crate::common::door::home(d).map(|h| acct_view::slash_form(&h))
}

/// 这台的账号库目录：`<家目录>/.cc-monitor/accounts`。位置只跟着家走（契约 crate 那一段），这一族都经它。
pub(crate) fn accts_root(home: &str) -> String {
    join(home, relay_route_core::ACCOUNTS_DIR_REL)
}

/// 三个根：家目录 · 共享库（各号链回去的那个配置根）· 账号库。都是绝对 POSIX 路径、不带尾部 `/`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Roots {
    pub home: String,
    pub shared: String,
    pub accts: String,
}

impl Roots {
    pub(crate) fn manifest(&self) -> String {
        join(&self.accts, MANIFEST_FILE)
    }

    /// 能不能动它们：三个都要在家目录底下（写经家目录为根的文件管理面）、共享库与账号库互不包含。
    pub(crate) fn check(&self) -> Result<(), String> {
        for p in [&self.shared, &self.accts] {
            if !super::model::config_dir_ok(p) || !is_under(p, &self.home) || p == &self.home {
                return Err(copy_core::copy_text(
                    "beAcctScan.roots.outsideHome",
                    &[("path", p), ("home", &self.home)],
                ));
            }
        }
        if is_under(&self.accts, &self.shared) || is_under(&self.shared, &self.accts) {
            return Err(copy_core::copy_text(
                "beAcctScan.roots.nested",
                &[("shared", &self.shared), ("accts", &self.accts)],
            ));
        }
        Ok(())
    }

    /// 一个号的目录归不归本模块动：在账号库里，或者就是共享库本身（旧的 in-place 号）。
    pub(crate) fn controls(&self, dir: &str) -> bool {
        in_library(dir, &self.accts) || dir == self.shared
    }
}

/// `a/b`（`a` 的尾部 `/` 去掉）。
pub(crate) fn join(a: &str, b: &str) -> String {
    format!("{}/{}", a.trim_end_matches('/'), b)
}

/// `child` 是不是 `parent` 本身或在它里面（按路径段，不按字符前缀）。
pub(crate) fn is_under(child: &str, parent: &str) -> bool {
    let p = parent.trim_end_matches('/');
    child == p || child.starts_with(&format!("{p}/"))
}

/// 号目录 `dir` 在不在账号库 `accts` 里：在它底下、又不是库根本身（尾部 `/` 不论）。cc-monitor 只写库里的号目录，
/// 库外的（用户自己的配置目录）一律不碰；「在不在账号库里」只判这一处。
pub(crate) fn in_library(dir: &str, accts: &str) -> bool {
    let (d, a) = (dir.trim_end_matches('/'), accts.trim_end_matches('/'));
    is_under(d, a) && d != a
}

/// 读写号目录之前那一判：字面上在账号库里（[`in_library`]），落到盘上也还在 —— 号目录（或它上面哪一层）是指到库外的符号链接 ⇒ 算库外。
/// 只在真去读写那个号的配置时问（排计划那一路的目录可能还不在，照字面判）。
pub(crate) fn in_library_on_disk(dir: &str, accts: &str) -> bool {
    in_library(dir, accts) && in_library(&on_disk(dir), &on_disk(accts))
}

/// `p` 落到盘上是哪：最深那一层还在的照它的真路径（符号链接解开），后面还不在的那几段原样接上。
fn on_disk(p: &str) -> String {
    let path = std::path::Path::new(p);
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = crate::platform::fs::Ro::canonicalize(at) {
            let mut out = real;
            out.extend(rest.iter().rev());
            return out.to_string_lossy().into_owned();
        }
        match (at.parent(), at.file_name()) {
            (Some(up), Some(name)) => {
                rest.push(name);
                at = up;
            }
            _ => return p.to_string(),
        }
    }
}

/// 一个目录此刻的样子。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DirState {
    pub me: Option<Item>,
    /// 直接子项（名 → 那一项，不跟链接）。
    pub entries: BTreeMap<String, Item>,
}

impl DirState {
    pub(crate) fn exists(&self) -> bool {
        self.me.as_ref().is_some_and(Item::exists)
    }
    pub(crate) fn is_dir(&self) -> bool {
        matches!(self.me, Some(Item::Dir { .. }))
    }
    pub(crate) fn mode(&self) -> Option<u32> {
        match self.me {
            Some(Item::Dir { mode }) => mode,
            _ => None,
        }
    }
    pub(crate) fn get(&self, name: &str) -> &Item {
        self.entries.get(name).unwrap_or(&Item::Absent)
    }
}

/// 一份备份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Backup {
    /// `.backup-` 之后那一段（回滚时用的名字）。
    pub id: String,
    pub path: String,
    pub undo: Option<String>,
    pub rolled_back: bool,
}

/// 账号库此刻的样子。
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Snapshot {
    pub roots: Option<Roots>,
    /// 清单原文（写回时拿它做「读的时候就是这一份」的比对）；`None` = 不在。
    pub manifest_text: Option<String>,
    /// 读得出来 ⇒ `Some(Ok)`；在却读不动 / 解不开 ⇒ `Some(Err(那句话))`；不在 ⇒ `None`。
    pub manifest: Option<Result<Manifest, String>>,
    pub shared: DirState,
    /// 按需才建的那几个（[`super::layout::shared_on_demand`]）里，共享库里此刻是一个空目录的那几个名字
    /// （修复把它当「共享库还没有」：恰好一个号有实体 ⇒ 摘掉空的、挪那一份过去）。
    pub empty_shared: BTreeSet<String>,
    /// 账号库目录本身在不在。
    pub accts: DirState,
    /// `$HOME` 下那几份原生根是家目录的身份文件。
    pub home_items: BTreeMap<String, Item>,
    /// 每个号的目录（清单里的 ＋ 调用方另点名要看的）。
    pub dirs: BTreeMap<String, DirState>,
    /// 目录 → 那个目录那一家（`AccountsFace::email_in`）读出的登录邮箱（家目录那一格是账号 0 的）。
    pub emails: BTreeMap<String, String>,
    /// 调用方另点名要看的单个路径（导入的凭据文件）。
    pub files: BTreeMap<String, Item>,
    pub backups: Vec<Backup>,
    /// 这台 key 表里有哪几行（门递进来的，账号库不自己读那份文件）；`None` = 这一趟不看它。
    pub keys: Option<KeyRows>,
    /// 此刻有活会话的号的目录（这一族的 `/` 写法）：修复不从这几个号里挪实体。只「修复」那一趟填（`wire::busy_of`）。
    pub busy: BTreeSet<String>,
    /// 有活会话、却认不出是哪个号（环境读不出配置目录、又不是裸起）⇒ 当所有号都忙。
    pub busy_unknown: bool,
}

/// 这台 key 表（上游选择自己的状态）此刻的样子：它在哪 · 里面有哪几个号（账号 id）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct KeyRows {
    pub path: String,
    pub ids: Vec<String>,
}

impl Snapshot {
    pub(crate) fn roots(&self) -> &Roots {
        self.roots.as_ref().expect("快照总带着三个根")
    }
    pub(crate) fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref().and_then(|r| r.as_ref().ok())
    }
    pub(crate) fn dir(&self, p: &str) -> DirState {
        self.dirs.get(p).cloned().unwrap_or_default()
    }
    pub(crate) fn email_of(&self, dir: &str) -> Option<&str> {
        self.emails.get(dir).map(String::as_str)
    }
}

/// 读一遍。`home` 是这台机器的家目录（判据给临时目录）；`extra_dirs` / `extra_files` 是这一趟另要看的。
pub(crate) fn scan(home: &str, extra_dirs: &[String], extra_files: &[String]) -> Snapshot {
    scan_among(crate::agents::REGISTRY, home, extra_dirs, extra_files)
}

pub(crate) fn scan_among(
    registry: &[crate::agents::Adapter],
    home: &str,
    extra_dirs: &[String],
    extra_files: &[String],
) -> Snapshot {
    let home = home.trim_end_matches('/').to_string();
    let accts = accts_root(&home);
    let mpath = join(&accts, MANIFEST_FILE);
    let (manifest_text, manifest) = match read_manifest(Path::new(&mpath)) {
        None => (None, None),
        Some((text, parsed)) => (text, Some(parsed.map_err(Unread::into_said))),
    };
    // 共享库那一侧（缺省共享库 · 按需目录 · 家目录下的身份项）照缺省那一家的账号面，跟号目录的邮箱一样照 `registry` 问。
    let lib = crate::agents::account_kind_among(registry, None)
        .and_then(|k| crate::agents::accounts_face_among(registry, k));
    let default_shared = super::layout::shared_root_of(lib.as_ref(), &home);
    let shared = manifest
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .and_then(|m| m.shared_store.as_deref())
        .map(|s| {
            let t = s.trim_end_matches('/');
            if t.is_empty() {
                "/".to_string()
            } else {
                t.to_string()
            }
        })
        .unwrap_or(default_shared);
    let roots = Roots {
        home: home.clone(),
        shared: shared.clone(),
        accts: accts.clone(),
    };
    let mut snap = Snapshot {
        shared: dir_state(&shared),
        accts: dir_state(&accts),
        manifest_text,
        manifest,
        ..Snapshot::default()
    };
    for n in lib.as_ref().map_or(&[][..], |f| f.shared_on_demand) {
        let at = join(&shared, n);
        if matches!(snap.shared.get(n), Item::Dir { .. })
            && crate::platform::fs::Ro::read_dir(&at).is_ok_and(|mut rd| rd.next().is_none())
        {
            snap.empty_shared.insert((*n).to_string());
        }
    }
    for (name, home_rooted, _) in lib
        .as_ref()
        .map(super::layout::identity_of)
        .unwrap_or_default()
    {
        if home_rooted {
            snap.home_items.insert(
                name.to_string(),
                acct_view::item(Path::new(&join(&home, name))),
            );
        }
    }
    let mut dirs: Vec<String> = snap
        .manifest()
        .map(|m| m.managed().map(|a| a.config_dir.clone()).collect())
        .unwrap_or_default();
    dirs.extend(extra_dirs.iter().cloned());
    for d in dirs {
        let st = dir_state(&d);
        snap.dirs.insert(d, st);
    }
    // 邮箱照那个目录那一家的读法读：号目录照清单里那个号的家，家目录 · 共享库 · 另点名的照缺省那一家。
    let emails: Vec<(String, String)> = std::iter::once(&home)
        .chain(std::iter::once(&shared))
        .chain(snap.dirs.keys())
        .filter_map(|d| {
            let agent = snap
                .manifest()
                .and_then(|m| m.managed().find(|a| a.config_dir == *d))
                .and_then(|a| a.agent.as_deref());
            let face = crate::agents::account_kind_among(registry, agent)
                .and_then(|k| crate::agents::accounts_face_among(registry, k))?;
            Some((d.clone(), (face.email_in)(Path::new(d))?))
        })
        .collect();
    snap.emails.extend(emails);
    for f in extra_files {
        snap.files.insert(f.clone(), acct_view::item(Path::new(f)));
    }
    snap.backups = backups_in(&accts, &snap.accts);
    snap.roots = Some(roots);
    snap
}

/// 账号库清单在、却用不了：`Io` 读不动（不是常规文件 · 太大 · 不是文本）· `Bad` 读不懂（不是 JSON · 不是对象 · 版本不认）。各带一句话（原话在复制详情里）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    Io(crate::common::said::Said),
    Bad(String),
}

impl Unread {
    /// 只成一句话（原话记一行日志）：快照 · 账号清单的 `meta.error` · 起会话那句「读不懂」。
    pub fn into_said(self) -> String {
        match self {
            Unread::Io(s) => s.into_note(),
            Unread::Bad(s) => s,
        }
    }
}

/// [`manifest_at`] 读出来的样子：`Ok(None)` 没有清单 · `Ok(Some)` 读懂了 · `Err` 在却用不了。
pub(crate) type ManifestRead = Result<Option<Manifest>, Unread>;

/// ★ 账号库清单（`accounts.json`）的**唯一读口**：后端读这份文件只经这里（快照 [`scan`] 也是）。不在 ⇒ `Ok(None)`（没建账号库，正常状态）；
/// 在却读不动 / 读不懂 ⇒ `Err`（版本不认的也在这里拒 —— 账号页与起会话同一个判法）。
pub fn manifest_at(p: &Path) -> ManifestRead {
    read_manifest(p).map(|(_, m)| m).transpose()
}

/// 家目录 `home` 下这台的号表（全仓那一张，经 [`manifest_at`]）；没建账号库 / 读不懂 ⇒ `None`。
pub fn book_at(home: &Path) -> Option<acct_core::AccountBook> {
    let p = crate::platform::paths::home_join(home, relay_route_core::ACCOUNTS_DIR_REL)
        .join(MANIFEST_FILE);
    manifest_at(&p).ok().flatten().map(|m| m.book)
}

/// 家目录 `home` 下账号库里每个号的配置目录（[`book_at`] 那一张的具名号；没建账号库 / 读不懂 ⇒ 空）。
pub fn config_dirs(home: &Path) -> Vec<std::path::PathBuf> {
    book_at(home)
        .map(|b| {
            b.named()
                .filter_map(|a| a.config_dir.clone())
                .map(Into::into)
                .collect()
        })
        .unwrap_or_default()
}

/// 清单全文（读得动才有）＋ 读成的模型；不在 ⇒ `None`。
fn read_manifest(p: &Path) -> Option<(Option<String>, Result<Manifest, Unread>)> {
    if matches!(acct_view::item(p), Item::Absent) {
        return None;
    }
    Some(match manifest_text_at(p) {
        Ok(t) => {
            let parsed = Manifest::parse(&t).map_err(Unread::Bad);
            (Some(t), parsed)
        }
        Err(e) => {
            let path = p.display().to_string();
            let said = e.wrap(|why| {
                copy_core::copy_text(
                    "beAccountsQuery.loadManifest.unreadable",
                    &[("path", &path), ("why", why)],
                )
            });
            (None, Err(Unread::Io(said)))
        }
    })
}

/// 清单全文（在却读不动 ⇒ `Err`，调用方把它记进快照、由用的那一步报出来）。
pub(crate) fn manifest_text_at(p: &Path) -> Result<String, crate::common::said::Said> {
    let bytes = crate::platform::fs::Ro::read_capped(p, MAX_MANIFEST_BYTES)?;
    String::from_utf8(bytes).map_err(|e| {
        crate::common::said::Said::with_raw(
            copy_core::copy_text("reason.content.unparsable", &[]),
            e,
        )
    })
}

fn dir_state(p: &str) -> DirState {
    let me = acct_view::item(Path::new(p));
    let entries = match me {
        Item::Dir { .. } => acct_view::names(Path::new(p))
            .unwrap_or_default()
            .into_iter()
            .map(|n| {
                let it = acct_view::item(Path::new(&join(p, &n)));
                (n, it)
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    DirState {
        me: Some(me),
        entries,
    }
}

fn backups_in(accts: &str, st: &DirState) -> Vec<Backup> {
    st.entries
        .iter()
        .filter(|(n, it)| n.starts_with(BACKUP_PREFIX) && matches!(it, Item::Dir { .. }))
        .map(|(n, _)| {
            let path = join(accts, n);
            let undo_path = join(&path, UNDO_NAME);
            let undo =
                match crate::platform::fs::Ro::read_capped(Path::new(&undo_path), MAX_UNDO_BYTES) {
                    Ok(b) => String::from_utf8(b).ok(),
                    Err(e) => {
                        tracing::warn!("备份 {path} 的撤销清单读不了，这一份不能用来回滚：{e}");
                        None
                    }
                };
            Backup {
                id: n[BACKUP_PREFIX.len()..].to_string(),
                rolled_back: acct_view::item(Path::new(&join(&path, ROLLED_BACK_NAME))).exists(),
                path,
                undo,
            }
        })
        .collect()
}

/// 备份里一项此刻是什么（回滚时按它的种类还原）。
pub(crate) fn item_at(p: &str) -> Item {
    acct_view::item(Path::new(p))
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/manage/scan_tests.rs"]
mod tests;
