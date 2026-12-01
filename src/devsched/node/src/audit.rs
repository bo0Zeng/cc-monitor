//! `devsched-node --audit --root <根>`：只读列出这台上还留着的我们的东西（根下各项 · 内存盘目录 · 根外临时目录里本账号的 ·
//! 我们的进程 · 本账号在听的端口），有一项就退 1、一项都没有退 0；守着的那一个在不在、下次清是哪一级、开机那一行装没装只是说明，不算一项。
//! 只起 `crontab -l` 这一个只读的子进程、不写、不删、不拿锁：认守着的那一个照进程的命令行，不去碰 `state/watch-<格式>.lock`。
//! 系统日志 · 调度系统记账不归我们，不列。

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use life_core::Sample;

use crate::root::{self, Root};
use crate::{procs, watch};

/// 根外要看的临时目录（第一层里属主是本账号的算残留）。
pub const OUTSIDE: &[&str] = &["/tmp", "/var/tmp", "/dev/shm"];

/// 一个我们的进程：进程号 · 程序 · 命令行。
#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: i32,
    pub exe: String,
    pub cmdline: String,
}

/// 列出来的。
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// 印的各行（残留项 · 说明）
    pub lines: Vec<String>,
    /// 算残留的项数
    pub items: usize,
}

fn gib(b: u64) -> String {
    format!("{:.2}G", b as f64 / (1u64 << 30) as f64)
}

/// 照给的事实列：`outside` 是要看的根外临时目录，`procs` 是我们的进程（[`our_procs`]），`ports` 是本账号在听的端口（[`listening`]）。
pub fn scan(
    root: &Root,
    outside: &[PathBuf],
    uid: u32,
    procs: &[Proc],
    ports: &[u16],
    me: Option<&Path>,
) -> Found {
    let mut f = Found::default();
    let item = |f: &mut Found, s: String| {
        f.lines.push(s);
        f.items += 1;
    };
    // 根下第一层一项不落（`Root::ENTRIES` 之外的也算：清到一半留下的 `.del-*`）；根在而空着 ⇒ 根本身算一项
    if let Ok(rd) = fs::read_dir(root.base()) {
        let mut names: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        names.sort();
        if names.is_empty() {
            item(&mut f, format!("根目录：{}（空）", root.base().display()));
        }
        for p in names {
            item(
                &mut f,
                format!("根目录下：{} {}", p.display(), gib(root::tree_size(&p))),
            );
        }
    }
    let rams = root.ramdisk_dirs();
    for d in &rams {
        if fs::symlink_metadata(d).is_ok() {
            item(
                &mut f,
                format!("内存盘：{} {}", d.display(), gib(root::tree_size(d))),
            );
        }
    }
    // 根与内存盘目录（或它们的上层）不重复算
    let ours = |p: &Path| {
        std::iter::once(root.base())
            .chain(rams.iter().map(PathBuf::as_path))
            .any(|o| o.starts_with(p))
    };
    for dir in outside {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        let mut names: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                fs::symlink_metadata(p).is_ok_and(|m| m.uid() == uid)
                    && !ours(p)
                    && me != Some(p.as_path())
            })
            .collect();
        names.sort();
        for p in names {
            item(&mut f, format!("根目录外：{}", p.display()));
        }
    }
    // 守着的那一个：命令行恰是 `--watch --root <这个根>`（作业里的 `vitest --watch` 这类不算）
    let watch_cmd = format!("--watch --root {}", root.base().display());
    let mut watcher = false;
    for p in procs {
        if p.cmdline.ends_with(&watch_cmd) {
            watcher = true;
        }
        item(&mut f, format!("进程：{} {} {}", p.pid, p.exe, p.cmdline));
    }
    let mut ports = ports.to_vec();
    ports.sort_unstable();
    ports.dedup();
    for port in ports {
        item(&mut f, format!("正在监听：TCP {port}"));
    }
    f.lines.push(format!(
        "看守进程：{}",
        if watcher { "运行中" } else { "未运行" }
    ));
    f.lines.push(format!("下次清理：{}", next_clear(root)));
    f
}

/// 照 `state/on-<格式>` 的 `idle` · `lost` 几条与 `state/used` 算下次清：还没到的里最近的那一条。
fn next_clear(root: &Root) -> String {
    let ts = watch::idle_triggers(&watch::read_on(root));
    if ts.is_empty() {
        return "未设置空闲清理条件".into();
    }
    let idle = fs::metadata(root.used_stamp())
        .and_then(|m| m.modified())
        .ok()
        .and_then(|u| SystemTime::now().duration_since(u).ok())
        .unwrap_or_default();
    let s = Sample {
        idle: Some(idle),
        lost: root.lost_for(),
        ..Default::default()
    };
    match watch::next_due(&ts, &s) {
        Some((t, left)) => format!("{} 还剩 {}s（{t}）", t.level.name(), left as u64),
        None => format!(
            "已空闲 {}s，所有条件均已到期（有作业在用时不清理）",
            idle.as_secs()
        ),
    }
}

/// 开机那一行说一句（不算一项）：`table` 是 `crontab -l` 读到的表（没有 crontab 当空表），读不成 ⇒ `Err(为什么)`。
pub fn boot_note(root: &Root, table: Result<&[u8], &str>) -> String {
    match table {
        Err(e) => format!("开机条目：未检查（{e}）"),
        Ok(t) if !crate::boot::installed(t, root.base()) => "开机条目：未安装".into(),
        Ok(t) => format!(
            "开机条目：已安装（{} --own）",
            if crate::boot::installed_own(t, root.base()) {
                "带"
            } else {
                "不带"
            }
        ),
    }
}

/// `/proc/net/tcp` · `tcp6` 的一段里状态是监听（0A）、uid 是 `uid` 的本地端口。
pub fn listening(text: &str, uid: u32) -> Vec<u16> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let port = c.get(1)?.rsplit_once(':')?.1;
            (c.get(3) == Some(&"0A") && c.get(7)?.parse::<u32>().ok() == Some(uid))
                .then(|| u16::from_str_radix(port, 16).ok())
                .flatten()
        })
        .collect()
}

/// 本账号的进程里我们的：程序在根下，或环境带作业记号（任一趟的）。自己不算。进程号照 [`procs::my_pids`]。
pub fn our_procs(root: &Root) -> Vec<Proc> {
    let me = std::process::id() as i32;
    let mark = procs::tag_entry(std::ffi::OsStr::new(""));
    let mut v: Vec<Proc> = procs::my_pids()
        .into_iter()
        .filter(|&pid| pid != me)
        .filter_map(|pid| {
            let exe = fs::read_link(format!("/proc/{pid}/exe")).unwrap_or_default();
            let env = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
            let marked = env.split(|b| *b == 0).any(|kv| kv.starts_with(&mark));
            let exe_ours = exe.starts_with(root.base());
            let exe = exe.display().to_string();
            (exe_ours || marked).then(|| {
                let cmdline = fs::read(format!("/proc/{pid}/cmdline"))
                    .unwrap_or_default()
                    .split(|b| *b == 0)
                    .map(|a| String::from_utf8_lossy(a).into_owned())
                    .collect::<Vec<_>>()
                    .join(" ");
                Proc {
                    pid,
                    exe,
                    cmdline: cmdline.trim().to_string(),
                }
            })
        })
        .collect();
    v.sort_by_key(|p| p.pid);
    v
}

/// 入口：量真的、印出来；有残留退 1，没有退 0。
pub fn run(base: PathBuf) -> i32 {
    let root = Root::new(base);
    // SAFETY: geteuid 没有前置条件
    let uid = unsafe { libc::geteuid() };
    // 读不了的照实说、算一项（查不全不当干净）
    let mut blind = Vec::new();
    if fs::read_dir("/proc").is_err() {
        blind.push("检查不完整：无法读取 /proc，未检查进程".to_string());
    }
    let mut ports = Vec::new();
    for p in ["/proc/net/tcp", "/proc/net/tcp6"] {
        match fs::read_to_string(p) {
            Ok(t) => ports.extend(listening(&t, uid)),
            Err(e) => blind.push(format!("检查不完整：无法读取 {p}（{e}）")),
        }
    }
    let outside: Vec<PathBuf> = OUTSIDE.iter().map(PathBuf::from).collect();
    let me = std::env::current_exe().ok();
    let mut f = scan(
        &root,
        &outside,
        uid,
        &our_procs(&root),
        &ports,
        me.as_deref(),
    );
    let table = crate::boot::read_table("crontab");
    f.lines
        .push(boot_note(&root, table.as_deref().map_err(String::as_str)));
    f.items += blind.len();
    f.lines.extend(blind);
    for l in &f.lines {
        println!("{l}");
    }
    println!("残留 {} 项", f.items);
    i32::from(f.items > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::testdir::TestDir;

    fn me() -> u32 {
        // SAFETY: geteuid 没有前置条件
        unsafe { libc::geteuid() }
    }

    #[test]
    fn lists_what_is_left_and_says_clean_when_nothing_is() {
        let d = TestDir::new("audit");
        let tmp = d.0.join("tmp");
        fs::create_dir(&tmp).unwrap();
        let r = Root::new(d.0.join("root"));
        // 干净：根不在、假 /tmp 空、没有进程与端口
        let clean = scan(&r, std::slice::from_ref(&tmp), me(), &[], &[], None);
        assert_eq!(clean.items, 0, "{:?}", clean.lines);
        assert!(clean.lines.iter().any(|l| l == "看守进程：未运行"));

        r.ensure().unwrap();
        fs::create_dir_all(r.projects().join("p/t1")).unwrap();
        fs::write(r.projects().join("p/t1/a"), "x").unwrap();
        fs::write(tmp.join("left.sock"), "").unwrap();
        fs::write(r.on_file(), "idle>=1h:clear,idle>=1d:wipe").unwrap();
        r.touch_used();
        let w = Proc {
            pid: 42,
            exe: r.state().join("devsched-node-x").display().to_string(),
            cmdline: format!("/proc/self/exe --watch --root {}", r.base().display()),
        };
        // 作业里的 `vitest --watch` 不是守着的那一个
        let job = Proc {
            pid: 43,
            exe: "/usr/bin/node".into(),
            cmdline: "node vitest --watch".into(),
        };
        let only_job = scan(&r, std::slice::from_ref(&tmp), me(), &[job], &[], None);
        assert!(only_job.lines.iter().any(|l| l == "看守进程：未运行"));
        // tcp 与 tcp6 同一个端口只算一项
        let f = scan(
            &r,
            std::slice::from_ref(&tmp),
            me(),
            &[w],
            &[4321, 4321],
            None,
        );
        let has = |s: &str| f.lines.iter().any(|l| l.contains(s));
        assert!(
            has(&format!("根目录下：{}", r.projects().display())),
            "{:?}",
            f.lines
        );
        assert!(has(&format!(
            "根目录外：{}",
            tmp.join("left.sock").display()
        )));
        assert!(has("进程：42 "));
        assert!(has("TCP 4321"));
        assert!(has("看守进程：运行中"));
        assert!(has("下次清理：clear 还剩"), "{:?}", f.lines);
        // 根下 ENTRIES 几项 ＋ 根外一份 ＋ 进程 ＋ 端口
        assert_eq!(f.items, Root::ENTRIES.len() + 3, "{:?}", f.lines);
        // 清到一半留下的 `.del-*`（不在 ENTRIES 里）也算；根在、里面空了 ⇒ 根本身算一项（根在 /dev/shm 也一样）
        fs::create_dir(r.base().join(".del-projects.1.1")).unwrap();
        let half = scan(&r, std::slice::from_ref(&d.0), me(), &[], &[], None);
        assert!(
            half.lines.iter().any(|l| l.contains(".del-projects.1.1")),
            "{:?}",
            half.lines
        );
        for e in fs::read_dir(r.base()).unwrap().flatten() {
            fs::remove_dir_all(e.path()).unwrap();
        }
        fs::remove_dir_all(&tmp).unwrap();
        let empty = scan(&r, std::slice::from_ref(&d.0), me(), &[], &[], None);
        assert_eq!(empty.items, 1, "空着的根本身也算：{:?}", empty.lines);
        // 别的账号的不算
        let other = scan(&r, &[tmp], me().wrapping_add(1), &[], &[], None);
        assert!(!other.lines.iter().any(|l| l.starts_with("根目录外")));
    }

    /// 开机那一行照表说一句、不算一项；从根外跑审计时自己那份程序不报。
    #[test]
    fn boot_line_is_said_not_counted() {
        let d = TestDir::new("auditb");
        let r = Root::new(d.0.join("root"));
        let line = crate::boot::apply(b"0 3 * * * x\n", r.base(), true, false);
        assert_eq!(boot_note(&r, Ok(&line)), "开机条目：已安装（不带 --own）");
        let own = crate::boot::apply(b"", r.base(), true, true);
        assert_eq!(boot_note(&r, Ok(&own)), "开机条目：已安装（带 --own）");
        let other = crate::boot::apply(b"", Path::new("/srv/other"), true, false);
        assert_eq!(boot_note(&r, Ok(&other)), "开机条目：未安装");
        assert_eq!(
            boot_note(&r, Err("not allowed")),
            "开机条目：未检查（not allowed）"
        );
        // 审计程序放在根外的临时目录里跑：它自己不算残留，同一目录里别的照报
        let tmp = d.0.join("tmp");
        fs::create_dir(&tmp).unwrap();
        let exe = tmp.join("devsched-audit-x");
        fs::write(&exe, "").unwrap();
        fs::write(tmp.join("left"), "").unwrap();
        let f = scan(&r, std::slice::from_ref(&tmp), me(), &[], &[], Some(&exe));
        assert!(
            !f.lines.iter().any(|l| l.contains("devsched-audit-x")),
            "{:?}",
            f.lines
        );
        assert_eq!(f.items, 1, "{:?}", f.lines);
    }

    #[test]
    fn only_listening_rows_of_this_uid_count() {
        let t = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:10E1 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1 1\n\
   1: 0100007F:10E2 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 2 1\n\
   2: 0100007F:10E3 0100007F:9999 01 00000000:00000000 00:00000000 00000000  1000        0 3 1\n";
        assert_eq!(listening(t, 1000), vec![0x10E1]);
    }

    #[test]
    fn a_marked_child_is_one_of_ours() {
        let d = TestDir::new("auditp");
        let r = Root::new(d.0.join("root"));
        let mut c = std::process::Command::new("sleep")
            .arg("30")
            .env(devsched_wire::JOB_VAR, "t/zzzz")
            .spawn()
            .unwrap();
        let found = our_procs(&r);
        let _ = c.kill();
        let _ = c.wait();
        assert!(found.iter().any(|p| p.pid == c.id() as i32), "{found:?}");
    }
}
