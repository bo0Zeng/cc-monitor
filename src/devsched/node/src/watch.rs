//! 守着的那一个：节点没连接就退，闲着时那台只留它（同一个节点程序的 `--watch --root <根>`，一条线程、大部分时间在睡）。
//! 照 `<根>/state/on-<格式>` 里 `idle` · `lost` 那几条，闲到点在那台清：`clear` 清产物、接着守；`wipe` 清根（连内存盘目录）、自己退；`exit` 自己退。
//!
//! 只一个：`state/watch-<格式>.lock` 的独占锁（各格式各一个，旧版那一个读不懂新写法就自己退）。有人在用：拿不到根目录本身的独占锁（经 ssh 起的节点进程都拿着它的共享锁），
//! 或任一份节点程序的主节点锁（`state/node-*.lock`，更早的版本不拿根目录锁）有人拿着；清的时候拿着独占锁只做改名（挪开），放锁之后再删。
//! 起法：经 ssh 起的节点进程起来时（换身之前）起它：fork 两回、中间那一个 `setsid` 后当场退并被等掉，
//! 守着的那个脱离会话、标准输入输出接 `/dev/null`、工作目录 `/`，父进程是 init；它自己不起任何进程。

use std::ffi::OsString;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use life_core::{single, wipe, Kind, Level, Sample, Trigger, Why};

use crate::root::{self, Root};

/// 守着的那一个至多睡这么久就醒来再看（主机表改了照新的 · 根没了就退）。
pub const MAX_NAP: Duration = Duration::from_secs(60);
/// 清根有删不掉的：每 [`MAX_NAP`] 再删一回，至多这么多回（一天）。
const RETRY_WIPE: u32 = 24 * 60;
/// 有人在用时隔多久再看。
const BUSY_NAP: Duration = Duration::from_secs(1);

/// `state/on-<格式>` 那份写法解出来的触发（写坏 ⇒ None）：主节点看门换判法 · 守着的那一个都照这一处解。
pub fn parse_on(text: &str) -> Option<Vec<Trigger>> {
    life_core::parse(text.trim())
        .ok()
        .map(|items| life_core::merge(&[], &items))
}

/// 读 `state/on-<格式>`（读不到 · 写坏 ⇒ 空）。
pub fn read_on(root: &Root) -> Vec<Trigger> {
    fs::read_to_string(root.on_file())
        .ok()
        .and_then(|s| parse_on(&s))
        .unwrap_or_default()
}

/// 到点要做的那几条（`idle` · `lost` 且级至少是 `exit`）。
pub(crate) fn idle_triggers(ts: &[Trigger]) -> Vec<Trigger> {
    ts.iter()
        .copied()
        .filter(|t| t.kind.is_span() && t.level >= Level::Exit)
        .collect()
}

/// 有 `idle` 那几条、此刻没有守着的 ⇒ 起一个。起不成只记在返回的那一句里，不挡节点。
pub fn ensure_running(root: &Root, ts: &[Trigger]) -> Option<String> {
    if idle_triggers(ts).is_empty() {
        return None;
    }
    match single::exclusive(&root.watch_lock()) {
        Ok(Some(held)) => drop(held),
        Ok(None) => return None,
        Err(e) => return Some(format!("无法打开看守进程的锁：{e}")),
    }
    let mut c = Command::new("/proc/self/exe");
    // `--own` 打头：命令行仍以 `--watch --root <根>` 收尾（查残留照它认守着的那一个）
    if root.own() {
        c.arg("--own");
    }
    c.arg("--watch")
        .arg("--root")
        .arg(root.base())
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: fork 之后 exec 之前只调 setsid · fork · _exit，都是异步信号安全的
    unsafe {
        c.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            match libc::fork() {
                -1 => Err(std::io::Error::last_os_error()),
                0 => Ok(()),
                _ => libc::_exit(0),
            }
        });
    }
    match c.spawn() {
        // 中间那一个当场退：等掉，不留僵尸
        Ok(mut mid) => {
            let _ = mid.wait();
            None
        }
        Err(e) => Some(format!("启动看守进程失败：{e}")),
    }
}

/// 清到这一级要挪开的（拿着根的独占锁时做：只改名，很快）：`clear` ⇒ 产物（各项目下的各项 · `t/` ·
/// 各内存盘目录里的各份）；`wipe` ⇒ 各内存盘目录整个（连标记）· 根下我们的那几项。只动标记是本根的内存盘目录；不跟链接。
/// 上回挪开了却没删掉的（这几处目录里已有的 `.del-*`）原名一起进待删，不再改名。
/// 返回放锁之后要删的（目录, 名字）与记日志的几行。
pub fn set_aside(root: &Root, level: Level) -> (Vec<(PathBuf, Vec<OsString>)>, Vec<String>) {
    let mut pending = Vec::new();
    let mut said = Vec::new();
    let mut aside = |dir: &Path, names: Vec<OsString>| {
        let mut left = entries(dir, |n| n.starts_with(wipe::ASIDE));
        match wipe::set_aside(dir, &names) {
            Ok(a) => {
                said.extend(
                    a.failed
                        .into_iter()
                        .map(|(n, e)| format!("{} 中的 {n} 无法移走：{e}", dir.display())),
                );
                left.extend(a.moved);
            }
            Err(e) => said.push(format!("{} 未清理：{e}", dir.display())),
        }
        pending.push((dir.to_path_buf(), left));
    };
    for d in root.marked_ramdisk_dirs() {
        let names = entries(&d, |n| {
            !n.starts_with(wipe::ASIDE) && (level == Level::Wipe || n != root::RAMDISK_MARK)
        });
        aside(&d, names);
    }
    if level == Level::Wipe {
        aside(
            root.base(),
            Root::ENTRIES.iter().map(OsString::from).collect(),
        );
        return (pending, said);
    }
    // 只认真目录：`projects/<项目>` 是指到根外的链接也不顺着进去（链接本身是人放的，也不删）
    for p in entries(&root.projects(), |_| true) {
        let dir = root.projects().join(&p);
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let names = entries(&dir, |n| !n.starts_with(wipe::ASIDE));
        aside(&dir, names);
    }
    aside(root.base(), vec![OsString::from("t")]);
    (pending, said)
}

/// 放锁之后删挪开的那几份（根 · 内存盘目录空了连它删）；返回记日志的几行。
pub fn remove_aside(pending: Vec<(PathBuf, Vec<OsString>)>) -> Vec<String> {
    remove_aside_left(pending).0
}

/// 同 [`remove_aside`]，另交回还删不掉的那几份（守着的那一个隔一段再删）。
pub fn remove_aside_left(
    pending: Vec<(PathBuf, Vec<OsString>)>,
) -> (Vec<String>, Vec<(PathBuf, Vec<OsString>)>) {
    let mut said = Vec::new();
    let mut left = Vec::new();
    for (dir, names) in pending {
        match wipe::remove_entries(&dir, &names) {
            Ok(r) => {
                let failed: Vec<OsString> = names
                    .iter()
                    .filter(|n| r.failed.iter().any(|(f, _)| *f == n.to_string_lossy()))
                    .cloned()
                    .collect();
                said.extend(
                    r.failed
                        .into_iter()
                        .map(|(n, e)| format!("{} 中的 {n} 无法删除：{e}", dir.display())),
                );
                if !failed.is_empty() {
                    left.push((dir, failed));
                }
            }
            Err(e) => {
                said.push(format!("{} 未清理：{e}", dir.display()));
                left.push((dir, names));
            }
        }
    }
    (said, left)
}

/// 主节点上回没收尾就没了：这一构建的 `state/jobs-<构建>/` 里还有作业 · 服务的记录（套接字文件不算）。只在没有节点在用时问。
/// 只看这一构建：别的构建的记录要等那一份节点起来才清，看它们会让每回断开都重新记一笔断了。
fn jobs_left_behind(root: &Root) -> bool {
    fs::read_dir(root.jobs_dir())
        .into_iter()
        .flat_map(|d| d.flatten())
        .any(|e| !e.file_name().to_string_lossy().ends_with(".sock"))
}

/// 有没有节点在用这个根：拿不到根目录的独占锁（新版节点进程都拿着它的共享锁），或任一版本的主节点锁（`state/node-*.lock`）有人拿着。
/// 拿得到 ⇒ 返回根的独占锁（清的时候拿着）。
pub fn hold_if_unused(root: &Root) -> Option<single::Held> {
    let held = single::exclusive(root.base()).ok()??;
    let old_busy = fs::read_dir(root.state())
        .into_iter()
        .flat_map(|d| d.flatten())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("node-") && n.ends_with(".lock")
        })
        .any(|e| matches!(single::exclusive(&e.path()), Ok(None)));
    (!old_busy).then_some(held)
}

/// 目录第一层的名字（照 `keep` 挑；不是 UTF-8 的名字照原样留着、照替换字符判）。
fn entries(d: &Path, keep: impl Fn(&str) -> bool) -> Vec<OsString> {
    fs::read_dir(d)
        .into_iter()
        .flat_map(|rd| rd.flatten())
        .map(|e| e.file_name())
        .filter(|n| keep(&n.to_string_lossy()))
        .collect()
}

fn mtime(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// `devsched-node [--own] --watch --root <根>`：守到 `wipe` 或 `exit` 到点、根没了、没有 `idle` 那几条为止。退出码 0。
/// `own` ⇒ 那台是 `trust=own`，查根照可信台。
pub fn run(base: PathBuf, own: bool) -> i32 {
    let root = Root::new(base).with_own(own);
    let Ok(Some(me)) = single::exclusive(&root.watch_lock()) else {
        return 0; // 已有一个
    };
    // 守的是起来时那个根：号变了（清过以后又建了一个新根，那边自有新的守着的）· 根没了（手删 · 重启丢了内存盘）⇒ 退
    let Some(mine) = root.root_id() else {
        return 0;
    };
    // 根只认本账号独占的：不是就不清、自己退
    if root::own_root(root.base(), false, root.own()).is_err() {
        return 0;
    }
    let mut last_busy: Option<SystemTime> = None;
    // 清过产物的那一回「上回用过」· 「断了那一刻」：同一段只清一回，两种各记各的
    let mut cleared_idle: Option<SystemTime> = None;
    let mut cleared_lost: Option<SystemTime> = None;
    loop {
        if root.root_id().as_deref() != Some(mine.as_str()) {
            return 0;
        }
        let ts = idle_triggers(&read_on(&root));
        if ts.is_empty() {
            return 0;
        }
        // 主节点上回没收尾就没了（kill -9 · OOM · 整机重启）：作业记录还在、又没有节点在用 ⇒ 当断了
        if mtime(&root.lost_stamp()).is_none() && jobs_left_behind(&root) {
            if let Some(lock) = hold_if_unused(&root) {
                root.mark_lost();
                drop(lock);
            }
        }
        let used = mtime(&root.used_stamp());
        let last = used.max(last_busy).unwrap_or_else(SystemTime::now);
        let idle = SystemTime::now().duration_since(last).unwrap_or_default();
        let lost_at = mtime(&root.lost_stamp());
        let s = Sample {
            idle: Some(idle),
            lost: root.lost_for(),
            ..Default::default()
        };
        let done = Cleared {
            idle: cleared_idle == Some(last),
            lost: lost_at.is_some() && cleared_lost == lost_at,
        };
        let Some(fired) = due(&ts, &s, done) else {
            let left = next_due(&ts, &s)
                .map_or(MAX_NAP.as_secs_f64(), |(_, d)| d.min(MAX_NAP.as_secs_f64()))
                .max(0.05);
            std::thread::sleep(Duration::from_secs_f64(left));
            continue;
        };
        let level = fired.level;
        let Some(lock) = hold_if_unused(&root) else {
            last_busy = Some(SystemTime::now());
            std::thread::sleep(BUSY_NAP);
            continue;
        };
        if mtime(&root.used_stamp()) != used {
            continue; // 拿锁之前刚有人用过：重算
        }
        let lost = fired.kind == Kind::Lost;
        let mut hands = Hands {
            root: &root,
            done: false,
            pending: Vec::new(),
        };
        let why = Why {
            level,
            kind: Some(fired.kind),
            text: if lost {
                format!("已断开 {}s", s.lost.unwrap_or_default().as_secs())
            } else {
                format!("已空闲 {}s", idle.as_secs())
            },
        };
        life_core::wind_down(&why, &mut hands);
        // 挪开之后就放锁，再慢慢删：新来的节点不等删大目录
        drop(lock);
        let (_, mut left) = remove_aside_left(std::mem::take(&mut hands.pending));
        if hands.done {
            // 清根有删不掉的：不退，隔一段再删（`clear` 那一支留在原处，下回到点原名照删）。
            // 先放掉自己那把锁：它已随 `state/` 挪进待删的那一份，开着不放在 NFS 上那一份就删不掉
            drop(me);
            for _ in 0..RETRY_WIPE {
                if left.is_empty() {
                    break;
                }
                std::thread::sleep(MAX_NAP);
                left = remove_aside_left(left).1;
            }
            return 0;
        }
        if lost {
            cleared_lost = lost_at;
        } else {
            cleared_idle = Some(last);
        }
    }
}

/// 这一段里哪几种的 `clear` 已经清过（`idle` 照「上回用过」那一刻、`lost` 照「断了那一刻」分开记：闲着清过不挡断了的清）。
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Cleared {
    pub idle: bool,
    pub lost: bool,
}

/// 此刻到点的那一条：成立的里最重的一级（同级 `lost` 在前）；这一段已清过的那一种的 `clear` 不再算。
pub(crate) fn due(ts: &[Trigger], s: &Sample, done: Cleared) -> Option<Trigger> {
    ts.iter()
        .filter(|t| t.holds(s))
        .filter(|t| {
            t.level != Level::Clear
                || !(match t.kind {
                    Kind::Lost => done.lost,
                    _ => done.idle,
                })
        })
        .max_by_key(|t| (t.level, t.kind == Kind::Lost))
        .copied()
}

/// 还没到的里最近的那一条与还差几秒（量不到的那一种不算）：守着的那一个睡多久 · `--audit` 说下次清都照它。
pub(crate) fn next_due(ts: &[Trigger], s: &Sample) -> Option<(Trigger, f64)> {
    ts.iter()
        .filter_map(|t| s.get(t.kind).map(|v| (*t, t.threshold(s) - v)))
        .filter(|(_, d)| *d > 0.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// 守着的那一个的手：`exit` 以上它自己退（`clear` 清完接着守）；`clear` · `wipe` 照 [`set_aside`] 挪开，放锁之后删。
struct Hands<'a> {
    root: &'a Root,
    done: bool,
    pending: Vec<(PathBuf, Vec<OsString>)>,
}

impl life_core::Hands for Hands<'_> {
    fn shed(&mut self, _why: &Why) {}
    fn exit(&mut self, why: &Why) {
        // 节点没连着（拿得到根的独占锁）：没有作业可停；清产物之后接着守，别的级就退
        self.done = why.level != Level::Clear;
    }
    fn clear(&mut self, _why: &Why) {
        self.pending = set_aside(self.root, Level::Clear).0;
    }
    fn wipe(&mut self, _why: &Why) {
        self.pending = set_aside(self.root, Level::Wipe).0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::testdir::TestDir;

    /// 没断过 ⇒ lost 那几条不成立；闲着清过一回不挡断了的那一回清；断了清过就不再清。
    #[test]
    fn idle_and_lost_clear_each_once() {
        let ts = idle_triggers(&parse_on("idle>=0s:clear,lost>=10m:clear,lost>=12h:wipe").unwrap());
        let at = |lost: Option<u64>| Sample {
            idle: Some(Duration::from_secs(700)),
            lost: lost.map(Duration::from_secs),
            ..Default::default()
        };
        let kind = |s: &Sample, d: Cleared| due(&ts, s, d).map(|t| (t.kind, t.level));
        assert_eq!(
            kind(&at(None), Cleared::default()),
            Some((Kind::Idle, Level::Clear))
        );
        let idle_done = Cleared {
            idle: true,
            lost: false,
        };
        assert_eq!(kind(&at(None), idle_done), None, "没断过：lost 不成立");
        assert_eq!(kind(&at(Some(5)), idle_done), None, "断了还不够 10 分钟");
        assert_eq!(
            kind(&at(Some(601)), idle_done),
            Some((Kind::Lost, Level::Clear)),
            "闲着清过一回不挡断了的清"
        );
        let both = Cleared {
            idle: true,
            lost: true,
        };
        assert_eq!(kind(&at(Some(601)), both), None);
        assert_eq!(
            kind(&at(Some(43201)), both),
            Some((Kind::Lost, Level::Wipe))
        );
        // 下次：没断过就只看 idle 那几条
        assert!(next_due(&ts, &at(None)).is_none());
        assert_eq!(
            next_due(&ts, &at(Some(5))).map(|(t, _)| t.level),
            Some(Level::Clear)
        );
    }

    /// 内存盘目录已从记录里去掉（树清空了 · 主机表换了路径）、标记还在：在根的上一级里认出来，
    /// `clear` 清里面的、留标记，`wipe` 连目录删；别的根的不动。
    #[test]
    fn wipe_takes_marked_ramdisk_dirs_the_record_forgot() {
        let d = TestDir::new("wram");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let mine = d.0.join("rd-old");
        fs::create_dir_all(mine.join("p/t1")).unwrap();
        fs::write(
            mine.join(root::RAMDISK_MARK),
            r.base().display().to_string(),
        )
        .unwrap();
        let theirs = d.0.join("rd-other");
        fs::create_dir_all(theirs.join("p/t1")).unwrap();
        fs::write(theirs.join(root::RAMDISK_MARK), "/elsewhere/root").unwrap();
        assert!(r.ramdisk_dirs().is_empty(), "记录里没有它");
        let (pending, _) = set_aside(&r, Level::Clear);
        remove_aside(pending);
        assert!(!mine.join("p").exists(), "clear 清了里面的");
        assert!(mine.join(root::RAMDISK_MARK).exists(), "clear 留标记");
        fs::create_dir_all(mine.join("p/t2")).unwrap();
        let (pending, _) = set_aside(&r, Level::Wipe);
        remove_aside(pending);
        assert!(!mine.exists(), "wipe 连目录删");
        assert!(theirs.join("p/t1").exists(), "别的根的不动");
    }

    /// 清产物不另留哪一种：项目目录里的树与裸 git 仓一起清。
    #[test]
    fn clear_takes_bare_repos_too() {
        let d = TestDir::new("wclear");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let p = r.projects().join("p");
        fs::create_dir_all(p.join("t1/src")).unwrap();
        fs::create_dir_all(p.join("_m.git/objects")).unwrap();
        fs::write(p.join("_m.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let (pending, _) = set_aside(&r, Level::Clear);
        remove_aside(pending);
        assert!(!p.join("t1").exists(), "树清了");
        assert!(!p.join("_m.git").exists(), "裸仓也清");
        // 断了的计时起守着的那一个，跟 idle 一样
        assert_eq!(
            idle_triggers(&parse_on("lost>=10m:clear,mem<1:shed").unwrap()).len(),
            1
        );
    }

    /// `projects/<项目>` 是指到根外目录的链接：clear 不顺着它进去，根外的东西 · 链接本身都还在；真目录里的照清。
    #[test]
    fn clear_does_not_follow_a_project_link_out_of_the_root() {
        let d = TestDir::new("wlink");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let outside = d.0.join("big/p");
        fs::create_dir_all(outside.join("t1")).unwrap();
        fs::write(outside.join("t1/keep"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, r.projects().join("p")).unwrap();
        fs::create_dir_all(r.projects().join("q/t2")).unwrap();
        let (pending, _) = set_aside(&r, Level::Clear);
        remove_aside(pending);
        assert!(outside.join("t1/keep").exists(), "根外的那份还在");
        assert!(
            fs::symlink_metadata(r.projects().join("p")).is_ok_and(|m| m.file_type().is_symlink()),
            "链接本身还在"
        );
        assert!(!r.projects().join("q/t2").exists(), "真目录里的照清");
    }

    /// 删不掉的那几份交回给守着的；下回 `clear` · `wipe` 把项目目录与根下已有的 `.del-*` 原名列进待删。
    #[test]
    fn leftovers_are_handed_back_and_picked_up_next_time() {
        use std::ffi::OsStr;
        use std::os::unix::fs::PermissionsExt;
        let d = TestDir::new("wleft");
        let r = Root::new(d.0.join("root"));
        r.ensure().unwrap();
        let p = r.projects().join("p");
        fs::create_dir_all(p.join("t1/src")).unwrap();
        fs::create_dir_all(r.tmp().join("x")).unwrap();
        let (pending, _) = set_aside(&r, Level::Clear);
        // 项目目录只读：挪开的那一份删不掉
        fs::set_permissions(&p, fs::Permissions::from_mode(0o555)).unwrap();
        let (said, left) = remove_aside_left(pending);
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!said.is_empty(), "删不掉的说一句");
        let aside: Vec<OsString> = left
            .iter()
            .filter(|(dir, _)| *dir == p)
            .flat_map(|(_, n)| n.clone())
            .collect();
        assert_eq!(aside.len(), 1, "交回删不掉的那一份：{left:?}");
        assert!(p.join(&aside[0]).exists());
        // 根下也留一份上回 clear 没删掉的 `t`
        fs::create_dir_all(r.base().join(".del-t.1.0/y")).unwrap();
        let (pending, _) = set_aside(&r, Level::Clear);
        let listed = |pending: &[(PathBuf, Vec<OsString>)], dir: &Path, n: &OsStr| {
            pending
                .iter()
                .any(|(d, ns)| d == dir && ns.iter().any(|x| x == n))
        };
        assert!(
            listed(&pending, &p, &aside[0]),
            "clear 原名列进待删：{pending:?}"
        );
        assert!(
            listed(&pending, r.base(), OsStr::new(".del-t.1.0")),
            "{pending:?}"
        );
        remove_aside(pending);
        assert!(!p.join(&aside[0]).exists() && !r.base().join(".del-t.1.0").exists());
        // wipe：根下已有的 `.del-*` 也进待删，根删得空
        fs::create_dir_all(r.base().join(".del-t.2.0")).unwrap();
        let (pending, _) = set_aside(&r, Level::Wipe);
        assert!(
            listed(&pending, r.base(), OsStr::new(".del-t.2.0")),
            "{pending:?}"
        );
        remove_aside(pending);
        assert!(!r.base().exists(), "根删空了连根删");
    }
}
