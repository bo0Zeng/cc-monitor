//! 只在根下清：只删根下第一层、名字在名单里的那几项，不跟链接（链接只删链接本身），根外的一概不碰；
//! 认属主：根要带我们的标记才算是我们的，免得把配错的目录（如整个家目录）当根清掉。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path};

/// 先挪开、再删的那一份的名字前缀（同一层目录里 `.del-<名>.<进程号>.<序号>`）：认属主时算我们的。
pub const ASIDE: &str = ".del-";

/// 这个根能不能清：绝对路径 · 不是 `/` · 不带 `..`。根本身可以是链接（配的就是它）：清的是它指着的那个目录里名单上的几项，链接本身留着。
fn check_root(root: &Path) -> io::Result<()> {
    // 诊断用的英文：给人看的句子由用的一方照 `io::ErrorKind` 造
    let bad = |why: &str| {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{}: {why}, refusing to clean", root.display()),
        ))
    };
    if !root.is_absolute() {
        return bad("not an absolute path");
    }
    if root.parent().is_none() {
        return bad("is the filesystem root");
    }
    if root.components().any(|c| matches!(c, Component::ParentDir)) {
        return bad("contains ..");
    }
    Ok(())
}

/// 名字只许一段：拆成路径只有一段普通名（不空、不带分隔符、不是 `.` `..`）。
fn one_segment(name: &OsStr) -> bool {
    let mut c = Path::new(name).components();
    matches!((c.next(), c.next()), (Some(Component::Normal(n)), None) if n == name)
}

/// 删一项：链接 · 文件只删它自己；目录整棵删（`remove_dir_all` 不跟链接）。不在 ⇒ 当删了。
fn remove_one(p: &Path) -> io::Result<()> {
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !m.is_dir() {
        return fs::remove_file(p);
    }
    match fs::remove_dir_all(p) {
        Ok(()) => Ok(()),
        // 别人（节点起来清 `.del-*` 的那一下）先一步删完了：当删了
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        // 里面有没有写权限的目录（0555 的模块缓存 · chmod -R a-w 过的夹具）：各目录补上 u+w 再删一回
        Err(first) => {
            if !writable_dirs(p) {
                return Err(first);
            }
            match fs::remove_dir_all(p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        }
    }
}

/// 给 `p` 与它底下各目录补上本账号的写与进入权限（不跟链接，链接指着的不碰）；补过任何一个 ⇒ true。
#[cfg(unix)]
fn writable_dirs(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(m) = fs::symlink_metadata(p) else {
        return false;
    };
    if !m.is_dir() {
        return false;
    }
    let mode = m.permissions().mode();
    let mut changed = false;
    if mode & 0o700 != 0o700 {
        changed = fs::set_permissions(p, fs::Permissions::from_mode(mode | 0o700)).is_ok();
    }
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            changed |= writable_dirs(&e.path());
        }
    }
    changed
}

#[cfg(not(unix))]
fn writable_dirs(_: &Path) -> bool {
    false
}

/// 清了什么。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// 删掉的那几项（名字；不是 UTF-8 的照替换字符写）
    pub removed: Vec<String>,
    /// 删不掉的（名字 · 为什么）
    pub failed: Vec<(String, String)>,
    /// 根空了，连根删了
    pub root_gone: bool,
}

/// 根下第一层名字在 `names` 里的那几项先挪开（同一层改名成 `.del-<名>.<进程号>.<序号>`，序号避开已有的，只改名、很快）：拿着锁时做这一下，
/// 放锁之后再 [`remove_entries`] 删返回的那几个名字（大目录删得慢，不让新来的等它）。根不合 · 名字不是一段 ⇒ 一个都不挪、报错。
/// 改名改到一半出错：已经挪开的照样交回，出错的那几项记进 `failed`（不丢前面挪开的）。
pub fn set_aside<S: AsRef<OsStr>>(root: &Path, names: &[S]) -> io::Result<Aside> {
    check(root, names)?;
    let mut out = Aside::default();
    for (i, n) in names.iter().enumerate() {
        let n = n.as_ref();
        if fs::symlink_metadata(root.join(n)).is_err() {
            continue;
        }
        // 挪去的名字被上回没删掉的那一份占着（同一进程再清一回）⇒ 序号往上找一个空着的
        let mut k = i;
        let to = loop {
            let mut to = OsString::from(ASIDE);
            to.push(n);
            to.push(format!(".{}.{k}", std::process::id()));
            if fs::symlink_metadata(root.join(&to)).is_err() {
                break to;
            }
            k += 1;
        };
        match fs::rename(root.join(n), root.join(&to)) {
            Ok(()) => out.moved.push(to),
            Err(e) => out
                .failed
                .push((n.to_string_lossy().into_owned(), e.to_string())),
        }
    }
    Ok(out)
}

/// 挪开的结果：挪开了的（新名字）· 挪不开的（名字 · 为什么）。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Aside {
    pub moved: Vec<OsString>,
    pub failed: Vec<(String, String)>,
}

fn check<S: AsRef<OsStr>>(root: &Path, names: &[S]) -> io::Result<()> {
    check_root(root)?;
    if let Some(n) = names.iter().find(|n| !one_segment(n.as_ref())) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{:?} is not a single path segment, refusing to clean",
                n.as_ref()
            ),
        ));
    }
    Ok(())
}

/// 删根下第一层、名字在 `names` 里的那几项；删完根空了再删根本身。根不合（见 `check_root`）或名单里有不是一段的名字 ⇒ 一个都不删、报错。
pub fn remove_entries<S: AsRef<OsStr>>(root: &Path, names: &[S]) -> io::Result<Report> {
    check(root, names)?;
    let mut r = Report::default();
    if !root.exists() {
        r.root_gone = true;
        return Ok(r);
    }
    for n in names {
        let p = root.join(n.as_ref());
        if fs::symlink_metadata(&p).is_err() {
            continue;
        }
        let name = n.as_ref().to_string_lossy().into_owned();
        match remove_one(&p) {
            Ok(()) => r.removed.push(name),
            Err(e) => r.failed.push((name, e.to_string())),
        }
    }
    let is_link = fs::symlink_metadata(root).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link && fs::read_dir(root).is_ok_and(|mut d| d.next().is_none()) {
        r.root_gone = fs::remove_dir(root).is_ok();
    }
    Ok(r)
}

/// 认属主的结果。
#[derive(Debug, PartialEq, Eq)]
pub enum Owner {
    /// 是我们的；带标记里的号
    Ours(String),
    /// 不是：第一层有这几样不是我们的（至多 5 个，排好序）
    NotOurs(Vec<String>),
}

/// 这个根是不是我们的：不在或空 ⇒ 建好、写上标记（随机号）算是；有标记算是；没标记而第一层只有 `known` 里的名字与挪开待删的 `.del-*`
/// （升级前的旧根 · 清到一半）⇒ 补上标记算是；别的 ⇒ 不是。`mark` 是标记文件相对根的路径（可在子目录里，子目录会建）。
/// 几个进程同时认一个新根：标记经硬链接原子地放上去，放不上就用先放上的那一个号（谁读到的都是同一个号）。
pub fn adopt(root: &Path, mark: &str, known: &[&str]) -> io::Result<Owner> {
    check_root(root)?;
    let mp = root.join(mark);
    if let Some(id) = read_mark(&mp) {
        return Ok(Owner::Ours(id));
    }
    let first = mark.split('/').next().unwrap_or(mark);
    let strangers: Vec<String> = match fs::read_dir(root) {
        Ok(d) => d
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != first && !known.contains(&n.as_str()) && !n.starts_with(ASIDE))
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if !strangers.is_empty() {
        let mut s = strangers;
        s.sort();
        s.truncate(5);
        return Ok(Owner::NotOurs(s));
    }
    if let Some(d) = mp.parent() {
        fs::create_dir_all(d)?;
    }
    let id = fresh_id();
    let mut tmp = mp.clone().into_os_string();
    tmp.push(format!(".{}.{id}", std::process::id()));
    fs::write(&tmp, &id)?;
    let placed = fs::hard_link(&tmp, &mp);
    let _ = fs::remove_file(&tmp);
    match placed {
        Ok(()) => Ok(Owner::Ours(id)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => read_mark(&mp)
            .map(Owner::Ours)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData)),
        Err(e) => Err(e),
    }
}

/// 标记里的号（读不到 · 空的 ⇒ None）。标记只经硬链接整份放上去，读到的不会是写了一半的。
fn read_mark(p: &Path) -> Option<String> {
    let id = fs::read_to_string(p).ok()?.trim().to_string();
    (!id.is_empty()).then_some(id)
}

/// 16 位十六进制的随机号（时刻 · 进程号 · 栈地址混一下；只用来认「还是不是同一个根」）。
pub fn fresh_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("life-core-w-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// 没有写权限的目录（Go 模块缓存的 0555 那种）补上 `u+w` 照样删得掉；指出去的链接不跟着改权限。
    #[cfg(unix)]
    #[test]
    fn read_only_dirs_are_removed_too() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("ro");
        let root = d.join("root");
        let outside = d.join("outside");
        fs::create_dir_all(root.join("a/ro/deeper")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(root.join("a/ro/deeper/f"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("a/ro/out")).unwrap();
        for p in ["a/ro/deeper", "a/ro"] {
            fs::set_permissions(root.join(p), fs::Permissions::from_mode(0o555)).unwrap();
        }
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o555)).unwrap();
        let r = remove_entries(&root, &["a"]).unwrap();
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(r.root_gone && !root.exists());
        let m = fs::metadata(&outside).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o555, "链接指着的根外目录权限不动");
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn removes_listed_entries_only_never_through_links() {
        let d = dir("rm");
        let root = d.join("root");
        let outside = d.join("outside");
        fs::create_dir_all(root.join("a/deep")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep"), "x").unwrap();
        fs::write(root.join("a/deep/f"), "x").unwrap();
        // 根里指出去的链接：目录链接 · 文件链接
        std::os::unix::fs::symlink(&outside, root.join("a/out")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("b")).unwrap();
        fs::write(root.join("other"), "x").unwrap();
        let r = remove_entries(&root, &["a", "b", "nothere"]).unwrap();
        assert_eq!(r.removed, vec!["a", "b"]);
        assert!(outside.join("keep").exists(), "链接指着的根外东西原样在");
        assert!(root.join("other").exists(), "名单外的不碰");
        assert!(!r.root_gone);
        let r = remove_entries(&root, &["other"]).unwrap();
        assert!(r.root_gone && !root.exists(), "根空了连根删");
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_bad_roots_and_names_and_keeps_a_linked_root() {
        let d = dir("bad");
        let real = d.join("real");
        fs::create_dir_all(real.join("x")).unwrap();
        std::fs::create_dir_all(real.join("y")).unwrap();
        std::os::unix::fs::symlink(&real, d.join("link")).unwrap();
        let r = remove_entries(&d.join("link"), &["y"]).unwrap();
        assert_eq!(
            r.removed,
            vec!["y"],
            "根是配成链接的：清它指着的目录里名单上的"
        );
        assert!(
            d.join("link").exists() && real.join("x").exists(),
            "链接与名单外的留着"
        );
        assert!(remove_entries(Path::new("/"), &["x"]).is_err());
        assert!(remove_entries(Path::new("rel"), &["x"]).is_err());
        assert!(remove_entries(&real, &["../x"]).is_err());
        assert!(remove_entries(&real, &["a/b"]).is_err());
        assert!(remove_entries(&real, &[".."]).is_err());
        assert!(real.join("x").exists(), "拒了就一个都没删");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn set_aside_then_remove_keeps_the_root_adoptable() {
        let d = dir("aside");
        let root = d.join("root");
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("env/x")).unwrap();
        let Owner::Ours(_) = adopt(&root, "state/root-id", &["env", "state"]).unwrap() else {
            panic!()
        };
        let moved = set_aside(&root, &["env", "state", "absent"]).unwrap().moved;
        assert_eq!(moved.len(), 2);
        assert!(!root.join("env").exists() && !root.join("state").exists());
        // 挪开、还没删完：新来的认得出是我们的（另起一个号）
        assert!(matches!(
            adopt(&root, "state/root-id", &["env", "state"]).unwrap(),
            Owner::Ours(_)
        ));
        let r = remove_entries(&root, &moved).unwrap();
        assert_eq!(r.removed.len(), 2);
        assert!(root.join("state/root-id").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// 三项里中间那一项改名不成（名字长到加上 `.del-` 前后缀就过了一段名字的上限）⇒ 前后两项照样挪开交回，那一项进 `failed`。
    #[test]
    fn set_aside_keeps_what_it_moved_when_one_fails() {
        let d = dir("asidefail");
        let root = d.join("root");
        let long = "b".repeat(250);
        for n in ["a", long.as_str(), "c"] {
            fs::create_dir_all(root.join(n).join("x")).unwrap();
        }
        let a = set_aside(&root, &["a", long.as_str(), "c"]).unwrap();
        assert_eq!(a.moved.len(), 2, "{a:?}");
        assert_eq!(a.failed.len(), 1, "{a:?}");
        assert_eq!(a.failed[0].0, long);
        assert!(!root.join("a").exists() && !root.join("c").exists() && root.join(&long).exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// 上回同一进程挪开、没删掉的那一份还占着挪去的名字 ⇒ 这回换一个名字照样挪开，不撞。
    #[test]
    fn set_aside_does_not_trip_over_its_own_leftovers() {
        let d = dir("asidetaken");
        let root = d.join("root");
        fs::create_dir_all(root.join("t/x")).unwrap();
        let first = set_aside(&root, &["t"]).unwrap().moved;
        fs::create_dir_all(root.join("t/y")).unwrap();
        let again = set_aside(&root, &["t"]).unwrap();
        assert!(again.failed.is_empty(), "{again:?}");
        assert_eq!(again.moved.len(), 1);
        assert_ne!(again.moved, first);
        assert!(!root.join("t").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn concurrent_adopts_agree_on_one_id() {
        let d = dir("race");
        let root = d.join("root");
        let ids: Vec<String> = (0..8)
            .map(|_| {
                let root = root.clone();
                std::thread::spawn(move || {
                    match adopt(&root, "state/root-id", &["state"]).unwrap() {
                        Owner::Ours(id) => id,
                        Owner::NotOurs(w) => panic!("{w:?}"),
                    }
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert!(ids.iter().all(|i| *i == ids[0]), "{ids:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn adopt_fresh_old_and_foreign_roots() {
        let d = dir("adopt");
        let fresh = d.join("fresh");
        let Owner::Ours(id) = adopt(&fresh, "state/root-id", &["state"]).unwrap() else {
            panic!("不在的根当场认下");
        };
        assert_eq!(id.len(), 16);
        assert_eq!(
            adopt(&fresh, "state/root-id", &["state"]).unwrap(),
            Owner::Ours(id.clone()),
            "再认还是同一个号"
        );
        let old = d.join("old");
        fs::create_dir_all(old.join("env")).unwrap();
        assert!(matches!(
            adopt(&old, "state/root-id", &["env", "state"]).unwrap(),
            Owner::Ours(_)
        ));
        let home = d.join("home");
        fs::create_dir_all(home.join("Documents")).unwrap();
        let o = adopt(&home, "state/root-id", &["env", "state"]).unwrap();
        assert!(o == Owner::NotOurs(vec!["Documents".into()]), "{o:?}");
        assert!(!home.join("state").exists(), "不是我们的就不写标记");
        let _ = fs::remove_dir_all(&d);
    }
}
