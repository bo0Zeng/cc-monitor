//! 后端够用户文件的那一扇门（资产 · 账号库 · 足迹 · 控制面都走它）：这台后端自己的文件管理面。算的与写的是同一台后端 ⇒ 门直接问文件管理那一族的本体，
//! 每一问一个方法、收发那几条 `files-*` 帧命令同一份线上类型（实现住 `stream/inbound/doors.rs::LocalFiles`：
//! 文件管理面的写句柄 `Face` 只有分派那一层造，这扇门就是进程内的那一次分派）。
//! 写的规则（CAS · 相同不写 · 备份 · 暂存旁名换名上位 · 回读比对 · 回滚）只有 `files::write::put_text` 那一份。

use crate::common::said::Said;
use cmd_wire::files as wire;
use cmd_wire::files::batch::{BatchReply, ItemState, OnExists};
use copy_core::copy_text;

/// 一次 `Door::peek` 读回来的。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peeked {
    /// 读的是哪一份（解过链接的那一个，给人看）。
    pub path: String,
    /// `None` = 确定不存在（「读不出来」是 `Err`）。
    pub text: Option<String>,
}

/// 一次 `Door::put` 真写了之后的回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    pub path: String,
    pub changed: bool,
    pub created: bool,
    pub backup: Option<String>,
}

/// 一次写没成：`stale` 与别的分得开（前者该重读重算，后者原话交给用户）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Stale(String),
    Peer(Said),
}

impl Refused {
    pub fn said(self) -> String {
        match self {
            Refused::Stale(s) => s,
            Refused::Peer(f) => f.said,
        }
    }
}

/// 这台后端的文件管理面：每一问一个方法，入参 · 回包是文件管理那一族的线上类型（`cmd_wire::files`，同那几条帧命令）。
/// 生产 = `stream/inbound/doors.rs::LocalFiles`（读的直接问 `files::answer`，写的问 `files::write::answer`，写句柄由分派那一层递）；
/// 判据用临时目录上的同一份。
pub trait Door {
    fn home(&self, req: wire::HomeReq) -> Result<wire::FilesPathReply, Said>;
    fn stat(&self, req: wire::StatReq) -> Result<wire::StatReply, Said>;
    fn ls(&self, req: wire::LsReq) -> Result<wire::LsReply, Said>;
    fn peek(&self, req: wire::FilesPeekReq) -> Result<wire::FilesPeekReply, Said>;
    fn put(&self, req: wire::FilesPutReq) -> Result<wire::FilesPutReply, Said>;
    fn delete(&self, req: wire::FilesDeleteReq) -> Result<BatchReply, Said>;
    fn copy(&self, req: wire::FilesCopyReq) -> Result<BatchReply, Said>;
    fn mkdir(&self, req: wire::FilesMkdirReq) -> Result<wire::FilesPathReply, Said>;
    fn link(&self, req: wire::FilesLinkReq) -> Result<wire::FilesPathReply, Said>;
    fn rename_to(&self, req: wire::FilesRenameReq) -> Result<wire::FilesPathReply, Said>;
    fn chmod(&self, req: wire::FilesChmodReq) -> Result<BatchReply, Said>;
}

/// 门那一侧的失败 → [`Said`]：整份交（那一句 · 原话 · 写好的详情照带）；门这一侧总带码（缺 ⇒ 兜底码）。
pub fn said_of(f: Said) -> Said {
    let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
    f.coded(&code)
}

fn refused(f: Said) -> Refused {
    if f.code.as_deref() == Some("stale") {
        Refused::Stale(f.said)
    } else {
        Refused::Peer(f)
    }
}

/// 回包里的路径 → 给人看的一行（不是 UTF-8 的那几个字节按替换符写）。
pub(crate) fn text_of(p: &wire::WirePath) -> String {
    String::from_utf8_lossy(p.bytes()).into_owned()
}

fn wp(s: &str) -> wire::WirePath {
    wire::WirePath::from(s)
}

/// 这台的家目录，写成字（门这一族的根都收字）。门拒了 ⇒ 门那一侧的那一份整份交回（码 · 原话照带）；说不出 ⇒ 拒；
/// 🔴 家名不是 UTF-8 ⇒ 照实拒（`beAssets.door.homeNotUtf8`），不按替换符拼出一个不存在的家 —— 经门拿家目录的读者都只在这里判这一回。
pub fn home(d: &dyn Door) -> Result<String, Said> {
    let v = d.home(wire::HomeReq {})?;
    if v.path.bytes().is_empty() {
        return Err(Said::from(copy_text("beAssets.door.homeUnknown", &[])));
    }
    String::from_utf8(v.path.0).map_err(|_| Said::from(copy_text("beAssets.door.homeNotUtf8", &[])))
}

/// 读一份（`None` = 确定不存在）。门拒了 ⇒ 门那一侧的那一份整份交回（码 · 原话照带）。
pub fn peek(d: &dyn Door, root: &str, rel: &str) -> Result<Peeked, Said> {
    let v = d.peek(wire::FilesPeekReq {
        root: wp(root),
        rel: wp(rel),
    })?;
    Ok(Peeked {
        path: text_of(&v.path),
        text: v.text,
    })
}

pub fn put(
    d: &dyn Door,
    root: &str,
    rel: &str,
    content: &str,
    expect: Option<&str>,
    backup: bool,
    parents: bool,
) -> Result<Landed, Refused> {
    let v = d
        .put(wire::FilesPutReq {
            root: wp(root),
            rel: wp(rel),
            content: wp(content),
            expect: expect.map(wp),
            backup: Some(backup),
            parents: Some(parents),
        })
        .map_err(refused)?;
    Ok(Landed {
        path: text_of(&v.path),
        changed: v.changed,
        created: v.created,
        backup: v.backup.as_ref().map(text_of),
    })
}

/// 一组只一项：那一项没做成 ⇒ 它的码与那一句（同单条时的失败）。
fn only(r: Result<BatchReply, Said>) -> Result<(), Said> {
    let r = r?;
    match r.outcomes.into_iter().next() {
        Some(o) if o.state == ItemState::Done => Ok(()),
        Some(o) => Err(Said::new(
            o.code.as_deref().unwrap_or("io_failed"),
            o.detail
                .map(|d| d.lines().next().unwrap_or_default().to_string())
                .unwrap_or(r.said),
        )),
        None => Err(Said::new("io_failed", r.said)),
    }
}

fn delete_one(d: &dyn Door, root: &str, item: wire::DeleteItem) -> Result<(), Said> {
    only(d.delete(wire::FilesDeleteReq {
        root: wp(root),
        items: vec![item],
        ticket: None,
    }))
}

/// 删一个文件，带 CAS（`expect` = 读到的那一份）；不等 / 已经不在 ⇒ `Stale`。
pub fn delete(d: &dyn Door, root: &str, rel: &str, expect: &str) -> Result<(), Refused> {
    delete_one(
        d,
        root,
        wire::DeleteItem {
            rel: wp(rel),
            recursive: None,
            expect: Some(wire::DeleteExpect::Bytes(wp(expect))),
        },
    )
    .map_err(refused)
}

/// 只删一个空目录（`expect: {"empty_dir": true}`）；不空 / 已经不在 ⇒ `Stale`。
pub fn delete_empty_dir(d: &dyn Door, root: &str, rel: &str) -> Result<(), Refused> {
    delete_one(
        d,
        root,
        wire::DeleteItem {
            rel: wp(rel),
            recursive: None,
            expect: Some(wire::DeleteExpect::EmptyDir),
        },
    )
    .map_err(refused)
}

/// 删一项（链接删链接本身；`recursive` ⇒ 整棵目录，逐条目过路径解析）。
pub fn remove(d: &dyn Door, root: &str, rel: &str, recursive: bool) -> Result<(), String> {
    delete_one(
        d,
        root,
        wire::DeleteItem {
            rel: wp(rel),
            recursive: Some(recursive),
            expect: None,
        },
    )
    .map_err(|e| refused(e).said())
}

/// 同根内复制一份（`files-copy` 一组一项：目标已在 ⇒ 拒；目录整棵，链接照原样复制成链接；权限位从源抄）。
pub fn copy(d: &dyn Door, root: &str, from: &str, to: &str) -> Result<(), String> {
    only(d.copy(wire::FilesCopyReq {
        root: wp(root),
        items: vec![wire::CopyItem {
            from: wp(from),
            to: wp(to),
        }],
        on_exists: Some(OnExists::Ask),
        decide: None,
        ticket: None,
        single: None,
    }))
    .map_err(|e| refused(e).said())
}

/// 建一层目录（`files-mkdir`，父目录要在）。
pub fn mkdir(d: &dyn Door, root: &str, rel: &str) -> Result<(), String> {
    d.mkdir(wire::FilesMkdirReq {
        root: wp(root),
        rel: wp(rel),
        single: None,
    })
    .map(|_| ())
    .map_err(|e| refused(e).said())
}

/// 建一条链接（`Door::link`：目标文本原样，链接那条路径过根底下的解析；已在 ⇒ 拒）。
pub fn link(d: &dyn Door, root: &str, rel: &str, target: &str) -> Result<(), String> {
    d.link(wire::FilesLinkReq {
        root: wp(root),
        rel: wp(rel),
        target: wp(target),
    })
    .map(|_| ())
    .map_err(|e| refused(e).said())
}

/// 改名（同一个根底下，`files-rename`）。
pub fn rename(d: &dyn Door, root: &str, from: &str, to: &str) -> Result<(), String> {
    d.rename_to(wire::FilesRenameReq {
        root: wp(root),
        from: wp(from),
        to: wp(to),
        single: None,
    })
    .map(|_| ())
    .map_err(|e| refused(e).said())
}

pub fn chmod(d: &dyn Door, root: &str, rel: &str, mode: u32) -> Result<(), String> {
    only(d.chmod(wire::FilesChmodReq {
        root: wp(root),
        items: vec![wire::ChmodItem { rel: wp(rel) }],
        mode: format!("{mode:o}"),
        ticket: None,
    }))
    .map_err(|e| refused(e).said())
}

/// 问一个路径（`files-stat`）：在 ⇒ `Some(那一份)`；答「读不到」⇒ `None`（权限不够也是 `None`，只给「在不在场」那种展示用）。
pub fn stat(d: &dyn Door, path: &str) -> Result<Option<wire::StatReply>, String> {
    match d.stat(wire::StatReq { path: wp(path) }) {
        Ok(v) => Ok(Some(v)),
        Err(f) if f.code.as_deref() == Some("unreadable") => Ok(None),
        Err(e) => Err(refused(e).said()),
    }
}

/// 一个路径在不在：在 ⇒ `Some(kind)`（`dir` · `file` · `symlink` · `other`）；其余同 [`stat`]。
pub fn stat_kind(d: &dyn Door, path: &str) -> Result<Option<String>, String> {
    Ok(stat(d, path)?.map(|v| {
        match v.kind {
            wire::FileKind::Dir => "dir",
            wire::FileKind::File => "file",
            wire::FileKind::Symlink => "symlink",
            wire::FileKind::Other => "other",
        }
        .to_string()
    }))
}

/// 读改写一次最多重来几趟（`stale` 才重来：读与写之间盘上那份被别人改了）。
pub const EDIT_ATTEMPTS: usize = 3;

/// 一次 [`edit`] 的结局。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edited {
    /// 规划说「没事可做」，或算出来与盘上逐字相同 ⇒ 一个字节没写。
    Unchanged,
    Written(Landed),
}

/// 读 → 算 → 交。`plan` 拿到读到的全文（`None` = 不存在），回 `Some(新全文)` 或 `None`（没事可做）；
/// `stale` ⇒ 重读重算，最多 [`EDIT_ATTEMPTS`] 趟。没成 ⇒ 一份 [`Said`]：读那一步 · 写那一下被拒 ⇒ 门那一侧的失败整份交出（码 · 原话照带）；
/// 要补目录的那一种读不成、再问父目录（[`stat_kind`]）也没成 ⇒ 只有那一句；`plan` 拒 ⇒ 只有那一句；试满 ⇒ 那一句只说结局与次数，最后一次被拒那一句进原话。
pub fn edit(
    d: &dyn Door,
    root: &str,
    rel: &str,
    backup: bool,
    parents: bool,
    mut plan: impl FnMut(Option<&str>) -> Result<Option<String>, String>,
) -> Result<Edited, Said> {
    let mut last = String::new();
    for _ in 0..EDIT_ATTEMPTS {
        let got = match peek(d, root, rel) {
            Ok(p) => p,
            // `Door::peek` 先解父目录：父目录还不在时它报错 —— 而那一形就是「这份文件不在」。
            //   要逐级补目录（`parents`）的那一种写，这时按「不存在」算（`$PROFILE` 所在目录常常要装的时候才建）；
            //   父目录在、却读不了 ⇒ 原话交出去。
            Err(_) if parents && parent_absent(d, root, rel)? => Peeked {
                path: join_under(root, rel),
                text: None,
            },
            Err(said) => return Err(said),
        };
        let Some(next) = plan(got.text.as_deref())? else {
            return Ok(Edited::Unchanged);
        };
        if got.text.as_deref() == Some(next.as_str()) {
            return Ok(Edited::Unchanged);
        }
        match put(d, root, rel, &next, got.text.as_deref(), backup, parents) {
            Ok(landed) if landed.changed => return Ok(Edited::Written(landed)),
            Ok(_) => return Ok(Edited::Unchanged),
            Err(Refused::Stale(s)) => last = s,
            Err(Refused::Peer(f)) => return Err(f),
        }
    }
    Err(Said::from(copy_text(
        "beAssets.door.editGaveUp",
        &[("attempts", &EDIT_ATTEMPTS.to_string())],
    ))
    .and_raw(Some(&last)))
}

/// `root/rel` 的父目录是不是确定不在（`files-stat` 答「读不到」）。
fn parent_absent(d: &dyn Door, root: &str, rel: &str) -> Result<bool, String> {
    let rel = rel.replace('\\', "/");
    let parent = match rel.rsplit_once('/') {
        Some((p, _)) => join_under(root, p),
        None => root.to_string(),
    };
    Ok(stat_kind(d, &parent)?.is_none())
}

/// `abs` 在 `home` 底下的那一段（字符串算法，分隔符两种都认）。不在 home 底下 ⇒ 拒。
pub fn rel_under(home: &str, abs: &str) -> Result<String, String> {
    let norm = |s: &str| s.replace('\\', "/");
    let (h, a) = (norm(home), norm(abs));
    let h = h.trim_end_matches('/');
    a.strip_prefix(h)
        .and_then(|r| r.strip_prefix('/'))
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .ok_or_else(|| copy_text("beAssets.door.outsideHome", &[("abs", abs), ("home", home)]))
}

/// [`rel_under`] 的反方向。本体住 `platform::paths`（别名方言列 rc 候选也要它，适配层不往上依赖）。
pub use crate::platform::paths::join_under;
