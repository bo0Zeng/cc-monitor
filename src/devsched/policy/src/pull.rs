//! 拉回：申请带 `own` 的趟在可信机器上跑完，项目点名的几处（文件 · 目录）拉进本机暂存，再照送出清单同一套排除写回树里。
//! 点名之外、被排掉的，一份不写。

use std::io;
use std::path::{Component, Path, PathBuf};

use crate::{send_list, ExcludeList, Trust};

/// 这一趟拉不拉：申请带 `own` 的趟、且那台 `trust=own`。
pub fn may_pull(trust: Trust, own: bool) -> bool {
    own && trust == Trust::Own
}

/// 拉回写了什么（相对树根，排好序）。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Pulled {
    pub written: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
}

/// 点名的一项是不是树里的相对路径（不许绝对 · `..` · 空）；不是的整项不认（拉的那一下也不拉）。
pub fn plain(p: &Path) -> bool {
    !p.as_os_str().is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// 照暂存 `stage`（那台跑完、点名的几处原样拉进来的，同树根的相对布局）改 `root`：
/// - 暂存里有、落在点名的几处底下、没被排掉的 ⇒ 写进树里（内容不同才写）；
/// - 树里点名的文件 · 点名目录底下没被排掉的，暂存里没有 ⇒ 删掉（那台跑完已经没了）。
///
/// 别的一份不碰；点名里不是树里相对路径的那几项整项不认。
pub fn apply_pull(
    stage: &Path,
    root: &Path,
    files: &[PathBuf],
    dirs: &[PathBuf],
    ex: &ExcludeList,
) -> io::Result<Pulled> {
    let files: Vec<PathBuf> = files.iter().filter(|p| plain(p)).cloned().collect();
    let dirs: Vec<PathBuf> = dirs.iter().filter(|p| plain(p)).cloned().collect();
    let named = |rel: &PathBuf| files.contains(rel) || dirs.iter().any(|d| rel.starts_with(d));
    let got: Vec<PathBuf> = if stage.is_dir() {
        send_list(stage, ex)?.into_iter().filter(named).collect()
    } else {
        Vec::new()
    };
    // 树里此刻点名的那几处（同一套排除）
    let mut have: Vec<PathBuf> = files
        .iter()
        .filter(|f| !ex.is_excluded(f, false) && std::fs::symlink_metadata(root.join(f)).is_ok())
        .cloned()
        .collect();
    for d in &dirs {
        if !root.join(d).is_dir() || ex.is_excluded(d, true) {
            continue;
        }
        // 只走这一处；排不排照树根算（自己与各层上级）
        for r in send_list(&root.join(d), &ExcludeList::parse(""))? {
            let rel = d.join(r);
            if !ex.is_excluded(&rel, false) {
                have.push(rel);
            }
        }
    }
    let mut done = Pulled::default();
    for rel in &got {
        let (src, dst) = (stage.join(rel), root.join(rel));
        // 符号链接照链接写回（送出清单只放得进指向暂存里、没被排掉的那种）；别的照内容写
        let link = std::fs::symlink_metadata(&src)?
            .file_type()
            .is_symlink()
            .then(|| std::fs::read_link(&src))
            .transpose()?;
        let same = match &link {
            Some(t) => std::fs::read_link(&dst).ok().as_ref() == Some(t),
            None => {
                std::fs::symlink_metadata(&dst).is_ok_and(|m| m.is_file())
                    && std::fs::read(&dst)? == std::fs::read(&src)?
            }
        };
        if same {
            continue;
        }
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        let _ = std::fs::remove_file(&dst);
        match link {
            Some(t) => std::os::unix::fs::symlink(t, &dst)?,
            None => {
                std::fs::write(&dst, std::fs::read(&src)?)?;
                std::fs::set_permissions(&dst, std::fs::metadata(&src)?.permissions())?;
            }
        }
        done.written.push(rel.clone());
    }
    have.sort();
    have.dedup();
    for rel in have {
        if !got.contains(&rel) {
            std::fs::remove_file(root.join(&rel))?;
            done.removed.push(rel);
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "devsched-pull-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn put(base: &Path, rel: &str, body: &str) {
        let p = base.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }

    fn pb(xs: &[&str]) -> Vec<PathBuf> {
        xs.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn only_named_unexcluded_paths_come_back_and_gone_ones_go() {
        let t = Tmp::new();
        let (stage, root) = (t.0.join("stage"), t.0.join("root"));
        // 树里：点名目录里一份会被改、一份那台删了、一份被排掉的；点名的文件一份那台删了；点名之外一份
        put(&root, "gen/a.ts", "old");
        put(&root, "gen/gone.ts", "x");
        put(&root, "gen/.env.local", "secret-here");
        put(&root, "golden.txt", "g");
        put(&root, "src/keep.rs", "keep");
        // 那台跑完：a 改了、多出 sub/b、gone 没了；暂存里还混进点名之外的与被排掉的
        put(&stage, "gen/a.ts", "new");
        put(&stage, "gen/sub/b.ts", "b");
        put(&stage, "gen/.env.local", "from-remote");
        put(&stage, "src/keep.rs", "evil");
        put(&stage, "other.txt", "evil");
        let ex = ExcludeList::parse("");
        let got = apply_pull(
            &stage,
            &root,
            &pb(&["golden.txt", "/abs", "../up"]),
            &pb(&["gen"]),
            &ex,
        )
        .unwrap();
        assert_eq!(got.written, pb(&["gen/a.ts", "gen/sub/b.ts"]));
        assert_eq!(got.removed, pb(&["gen/gone.ts", "golden.txt"]));
        let read = |r: &str| fs::read_to_string(root.join(r)).ok();
        assert_eq!(read("gen/a.ts").as_deref(), Some("new"));
        assert_eq!(read("gen/sub/b.ts").as_deref(), Some("b"));
        assert_eq!(
            read("gen/.env.local").as_deref(),
            Some("secret-here"),
            "被排掉的不碰"
        );
        assert_eq!(
            read("src/keep.rs").as_deref(),
            Some("keep"),
            "点名之外的不写"
        );
        assert_eq!(read("other.txt"), None);
        assert_eq!(read("gen/gone.ts"), None);
        // 再来一遍：内容一样的不再写
        let again = apply_pull(&stage, &root, &[], &pb(&["gen"]), &ex).unwrap();
        assert!(
            again.written.is_empty() && again.removed.is_empty(),
            "{again:?}"
        );
    }

    /// 暂存里的符号链接：指向暂存里一份的照链接写回；指向暂存外的（绝对路径）不写，本机那份文件的内容不会被当成拉回来的。
    #[test]
    fn links_come_back_as_links_and_outside_ones_not_at_all() {
        let t = Tmp::new();
        let (stage, root) = (t.0.join("stage"), t.0.join("root"));
        fs::create_dir_all(root.join("gen")).unwrap();
        put(&stage, "gen/a.ts", "a");
        std::os::unix::fs::symlink("a.ts", stage.join("gen/in.ts")).unwrap();
        let outside = t.0.join("host-secret");
        fs::write(&outside, "secret").unwrap();
        std::os::unix::fs::symlink(&outside, stage.join("gen/out.ts")).unwrap();
        let got = apply_pull(&stage, &root, &[], &pb(&["gen"]), &ExcludeList::parse("")).unwrap();
        assert_eq!(got.written, pb(&["gen/a.ts", "gen/in.ts"]));
        assert_eq!(
            fs::read_link(root.join("gen/in.ts")).unwrap(),
            PathBuf::from("a.ts")
        );
        assert!(fs::symlink_metadata(root.join("gen/out.ts")).is_err());
        let again = apply_pull(&stage, &root, &[], &pb(&["gen"]), &ExcludeList::parse("")).unwrap();
        assert!(again.written.is_empty(), "{again:?}");
    }

    #[test]
    fn pull_only_for_own_requests_on_own_hosts() {
        assert!(may_pull(Trust::Own, true));
        assert!(!may_pull(Trust::Untrusted, true));
        assert!(!may_pull(Trust::Own, false));
        assert!(!may_pull(Trust::Untrusted, false));
    }
}
