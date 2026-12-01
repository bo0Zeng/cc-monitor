//! `devsched-node --boot on|off|status --root <根>`：开机清理的装卸。只动本账号 crontab 里末尾记号是
//! `# devsched-boot <根>` 的那一行：`on` 装一行 `@reboot`（根下 `state/` 里每一份节点程序各经查根那道 sh 检查
//!（`devsched_wire::guard`）起一个 `--watch --root <根>`，各版守着的照自己那份触发判、没有到点要清的就自己退），
//! `off` 卸掉它，别的行一字不动；清根不卸它（根没了它什么都不跑）。每个经 ssh 起的节点进程起来时照此刻的 `--own` 对一回（[`resync`]）。
//! 这台不让用 crontab ⇒ 照实说、退 3。装不装由调度端照主机表 `boot=` 定，人敲 `devsched --boot <台>` 才来这里。

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use devsched_wire::guard::{self, q};

/// 有的 cron 一行只收这么多字节（多了截断，那一行就跑不成）：开机那一行到了这个长就不装。
pub const CRON_LINE_MAX: usize = 1000;

/// 这台不让用 crontab（或读写不成）的退出码。
pub const EXIT_UNSUPPORTED: i32 = 3;

fn mark(root: &Path) -> String {
    format!("# devsched-boot {}", root.display())
}

/// 装的那一行：每一份节点程序过了查根的检查才 exec（别人抢建的同名根里的程序不跑）。
/// `own` ⇒ 那台是 `trust=own`：检查带 `o`、守着的带 `--own`。
pub fn boot_line(root: &Path, own: bool) -> String {
    let r = q(&root.display().to_string());
    // 跟 `guard::wrap` 同一条（根路径只写一回、经变量引，整行要收得进 cron 一行）
    let cmd = format!(
        "@reboot r={r};for n in \"$r\"/state/devsched-node-*;do sh -c {} _ {} \"$r\" \"$n\"{} --watch --root \"$r\"& done",
        q(guard::SCRIPT),
        guard::flag(false, own),
        if own { " --own" } else { "" }
    );
    format!("{cmd} {}", mark(root))
}

/// 每个经 ssh 起的节点进程起来时：本根那一行装着、而没有一行逐字是此刻该装的那一行（台的 trust 改了 · 旧写法）⇒
/// 照此刻的改写（经 `crontab` 这个程序）；没装 · 一致 ⇒ 不写。读不成（没有 crontab 程序 · 不让用）⇒ 不说：那样也装不上那一行。
/// 写不回 ⇒ 返回记日志的一句。
pub fn resync(crontab: &str, root: &Path, own: bool) -> Option<String> {
    if !root_fits_a_cron_line(root) {
        return None; // 装不上的根不会有那一行
    }
    let Ok(table) = read_table(crontab) else {
        return None;
    };
    let want = boot_line(root, own);
    if !installed(&table, root) || line_is(&table, &want) {
        return None;
    }
    write_table(crontab, &apply(&table, root, true, own))
        .err()
        .map(|e| format!("开机条目与 trust 不一致，写回失败：{e}"))
}

/// 照 `crontab` 这个程序按字节读表（别的行一个字节都不改）：还没有 crontab ⇒ 空表；不让用 · 起不了 ⇒ `Err(那一句)`。
pub fn read_table(crontab: &str) -> Result<Vec<u8>, String> {
    match Command::new(crontab)
        .arg("-l")
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) if o.status.success() => Ok(o.stdout),
        Ok(o) if String::from_utf8_lossy(&o.stderr).contains("no crontab") => Ok(Vec::new()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(format!("无法启动 {crontab}：{e}")),
    }
}

/// 经 `crontab -` 整表写回。
fn write_table(crontab: &str, table: &[u8]) -> Result<(), String> {
    let wrote = Command::new(crontab)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            if let Some(mut i) = c.stdin.take() {
                i.write_all(table)?;
            }
            c.wait_with_output()
        });
    match wrote {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// 表里有没有一行（不计换行与 CRLF 的 `\r`）逐字就是 `line`。
fn line_is(table: &[u8], line: &str) -> bool {
    table.split_inclusive(|b| *b == b'\n').any(|l| {
        let body = l.strip_suffix(b"\n").unwrap_or(l);
        body.strip_suffix(b"\r").unwrap_or(body) == line.as_bytes()
    })
}

/// 装着的本根那一行带不带 `--own`（不论哪一版写法）。
pub fn installed_own(table: &[u8], root: &Path) -> bool {
    let m = mark(root);
    table
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| ours(l, m.as_bytes()))
        .any(|l| l.windows(14).any(|w| w == b" --own --watch"))
}

/// 表里一行（不带换行与 CRLF 的 `\r`）是不是本根那一行。
fn ours(line: &[u8], m: &[u8]) -> bool {
    let body = line.strip_suffix(b"\n").unwrap_or(line);
    body.strip_suffix(b"\r").unwrap_or(body).ends_with(m)
}

/// 这份表里装着本根那一行吗。
pub fn installed(table: &[u8], root: &Path) -> bool {
    let m = mark(root);
    table
        .split_inclusive(|b| *b == b'\n')
        .any(|l| ours(l, m.as_bytes()))
}

/// 改好的表：去掉本根那一行，别的行按字节原样（不是 UTF-8 的 · CRLF 的都不动），`on` 再接上一行。
pub fn apply(table: &[u8], root: &Path, on: bool, own: bool) -> Vec<u8> {
    let m = mark(root);
    let mut out: Vec<u8> = table
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| !ours(l, m.as_bytes()))
        .flatten()
        .copied()
        .collect();
    if on {
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend_from_slice(boot_line(root, own).as_bytes());
        out.push(b'\n');
    }
    out
}

/// 根路径能不能拼进 crontab 那一行：带控制字符（换行会断成两条 cron 项）· `\` · `%`（各家 cron 对 `%` · `\%` 认法不一，那一行整行不带 `%`）⇒ 不能。
fn root_fits_a_cron_line(root: &Path) -> bool {
    let s = root.as_os_str().as_encoded_bytes();
    !s.iter()
        .any(|b| b.is_ascii_control() || *b == b'\\' || *b == b'%')
}

/// 照 `crontab` 这个程序读 · 改 · 写；`want` 为 None ⇒ 只看。返回退出码，说的那一句写进 `out`。
pub fn run_with(
    crontab: &str,
    root: &Path,
    want: Option<bool>,
    own: bool,
    out: &mut dyn Write,
) -> i32 {
    if !root_fits_a_cron_line(root) {
        let _ = writeln!(
            out,
            "根路径 {:?} 含控制字符、反斜杠或 `%`，无法写入 crontab 条目：不安装",
            root
        );
        return 2;
    }
    let n = boot_line(root, own).len();
    if want == Some(true) && n >= CRON_LINE_MAX {
        let _ = writeln!(
            out,
            "根路径 {root:?} 过长：开机条目共 {n} 字节，部分 cron 单行上限为 {CRON_LINE_MAX} 字节：不安装"
        );
        return 2;
    }
    let table = match read_table(crontab) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(out, "该主机不允许使用 crontab：{e}");
            return EXIT_UNSUPPORTED;
        }
    };
    let now = match want {
        Some(on) => {
            let new = apply(&table, root, on, own);
            if new != table {
                if let Err(e) = write_table(crontab, &new) {
                    let _ = writeln!(out, "该主机不允许使用 crontab，写回失败：{e}");
                    return EXIT_UNSUPPORTED;
                }
            }
            on
        }
        None => installed(&table, root),
    };
    let _ = writeln!(out, "开机清理：{}", if now { "已安装" } else { "未安装" });
    0
}

/// 入口：`on` · `off` · `status`；`own` ⇒ 那台是 `trust=own`（`--own`）。
pub fn run(root: &Path, what: &str, own: bool) -> i32 {
    let want = match what {
        "on" => Some(true),
        "off" => Some(false),
        "status" => None,
        _ => {
            eprintln!("用法：devsched-node [--own] --boot on|off|status --root <根目录>");
            return 2;
        }
    };
    run_with("crontab", root, want, own, &mut std::io::stdout())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::testdir::TestDir;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_our_line_comes_and_goes() {
        let r = Path::new("/srv/ds");
        let other: &[u8] = b"0 3 * * * backup.sh\n@reboot x # devsched-boot /srv/other\n";
        let on = apply(other, r, true, false);
        assert!(installed(&on, r));
        assert!(on.starts_with(other), "别的行原样：{on:?}");
        assert_eq!(apply(&on, r, true, false), on, "再装还是一行");
        assert_eq!(apply(&on, r, false, false), other, "卸掉只去那一行");
        assert!(
            boot_line(r, false).contains("r='/srv/ds';")
                && boot_line(r, false).contains("--watch --root \"$r\"")
        );
        // 有的 cron 一行只收 1000 字节：根路径 40 来字时整行收得下
        let long = boot_line(
            Path::new("/dev/shm/devsched-a-rather-long-account-root"),
            false,
        );
        assert!(long.len() < CRON_LINE_MAX, "{}", long.len());
        let own = boot_line(
            Path::new("/dev/shm/devsched-a-rather-long-account-root"),
            true,
        );
        assert!(own.len() < CRON_LINE_MAX, "可信台那一行：{}", own.len());
        assert!(!own.contains('%'), "{own}");
        assert!(!installed(other, r), "别的根的记号不算");
        // 各家 cron 对 `%` · `\%` 认法不一：整行一个 `%` 都不带，不靠转义（根路径带 `%` 的在 `run_with` 就拒了）
        assert!(!long.contains('%'), "{long}");
    }

    /// 照 cron 的样子跑那一行（去掉 `@reboot`，整行原样交给 sh）：别人抢建的根（`state/` 是链接指到别处的程序）⇒ 不跑；
    /// 自己的根 ⇒ 跑。
    #[test]
    fn the_boot_line_runs_programs_only_from_a_root_that_is_ours_alone() {
        let d = TestDir::new("bootguard");
        let mark = d.0.join("ran");
        let prog = |dir: &Path| {
            let p = dir.join("devsched-node-x");
            std::fs::write(&p, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        };
        let run = |root: &Path| {
            let line = boot_line(root, false);
            let cmd = line.strip_prefix("@reboot ").unwrap().to_string();
            Command::new("sh").arg("-c").arg(cmd).status().unwrap();
        };
        let bad = d.0.join("bad");
        let elsewhere = d.0.join("elsewhere");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        prog(&elsewhere);
        std::os::unix::fs::symlink(&elsewhere, bad.join("state")).unwrap();
        run(&bad);
        assert!(!mark.exists(), "别人的根里的程序不跑");
        let good = d.0.join("good");
        std::fs::create_dir_all(good.join("state")).unwrap();
        prog(&good.join("state"));
        run(&good);
        let t = std::time::Instant::now();
        while !mark.exists() && t.elapsed() < devsched_wire::WALL_CEILING {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(mark.exists(), "自己的根照跑");
    }

    /// 可信台（`--own`）装的那一行：检查带 `o`、守着的带 `--own`；根的上级 0777 无粘滞位照跑，不带的那一行不跑。
    #[test]
    fn own_boot_line_carries_own_and_passes_an_open_parent() {
        let r = Path::new("/srv/ds");
        assert!(boot_line(r, true).contains(" _ o \"$r\" \"$n\" --own --watch --root \"$r\""));
        assert!(boot_line(r, false).contains(" _ - \"$r\" \"$n\" --watch --root \"$r\""));
        assert!(!boot_line(r, false).contains("--own"));
        let d = TestDir::new("bootown");
        let up = d.0.join("data");
        let root = up.join("dsrs");
        std::fs::create_dir_all(root.join("state")).unwrap();
        let mark = d.0.join("ran");
        let p = root.join("state/devsched-node-x");
        std::fs::write(&p, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o777)).unwrap();
        let run = |own: bool| {
            let line = boot_line(&root, own);
            let cmd = line.strip_prefix("@reboot ").unwrap().to_string();
            Command::new("sh").arg("-c").arg(cmd).status().unwrap();
            let t = std::time::Instant::now();
            while !mark.exists() && t.elapsed() < std::time::Duration::from_secs(2) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        run(false);
        assert!(!mark.exists(), "不可信台：上级 0777 无粘滞位 ⇒ 不跑");
        run(true);
        assert!(mark.exists(), "可信台照跑");
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn fake_crontab(d: &Path, body: &str) -> String {
        // 每份一个新名字；先写旁边一份、由子进程 `cp` 过去：本进程开过写端的文件，别的测试正 fork 的子进程攥着它，紧接着 exec ⇒ ETXTBSY
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = d.join(format!("crontab{n}"));
        let side = d.join(format!("crontab{n}.src"));
        std::fs::write(
            &side,
            format!("#!/bin/sh\nT='{}'\n{body}", d.join("table").display()),
        )
        .unwrap();
        assert!(Command::new("cp")
            .arg(&side)
            .arg(&p)
            .status()
            .unwrap()
            .success());
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.display().to_string()
    }

    /// 装的是 `--own` 那一行、此刻不带 ⇒ 改成不带的那一行，别的行原样；一致 ⇒ 不写；没装 ⇒ 不装。
    #[test]
    fn resync_follows_own() {
        let d = TestDir::new("bootsync");
        let r = d.0.join("root");
        // 写一回就记一笔，看得出写没写
        let ct = fake_crontab(
            &d.0,
            "if [ \"$1\" = -l ]; then [ -f \"$T\" ] || { echo 'no crontab for u' >&2; exit 1; }; cat \"$T\"; else cat > \"$T\"; echo w >> \"$T.writes\"; fi\n",
        );
        let writes = || std::fs::read(d.0.join("table.writes")).map_or(0, |b| b.len() / 2);
        let other: &[u8] = b"# \xc4\xe3 gbk\n0 4 * * * dos.sh\r\n";
        std::fs::write(d.0.join("table"), apply(other, &r, true, true)).unwrap();
        assert_eq!(resync(&ct, &r, true), None);
        assert_eq!(writes(), 0, "一致 ⇒ 不写");
        assert_eq!(resync(&ct, &r, false), None);
        assert_eq!(writes(), 1);
        assert_eq!(
            std::fs::read(d.0.join("table")).unwrap(),
            apply(other, &r, true, false),
            "改成不带 --own 的那一行，别的行原样"
        );
        std::fs::write(d.0.join("table"), other).unwrap();
        assert_eq!(resync(&ct, &r, true), None);
        assert_eq!(
            std::fs::read(d.0.join("table")).unwrap(),
            other,
            "没装 ⇒ 不装"
        );
        let no = fake_crontab(&d.0, "echo 'not allowed' >&2; exit 1\n");
        assert_eq!(
            resync(&no, &r, true),
            None,
            "不让用 crontab ⇒ 不说（也装不上）"
        );
        assert_eq!(
            resync("/nonexistent/crontab", &r, true),
            None,
            "没有 crontab 程序 ⇒ 不说"
        );
        // 旧写法的 --own 行：此刻不带 ⇒ 改写；带 ⇒ 也照此刻的写法改写
        let old = format!("@reboot old --own --watch {}\n", mark(&r));
        std::fs::write(d.0.join("table"), &old).unwrap();
        assert_eq!(resync(&ct, &r, false), None);
        assert_eq!(
            std::fs::read(d.0.join("table")).unwrap(),
            apply(b"", &r, true, false)
        );
        assert!(!installed_own(
            &std::fs::read(d.0.join("table")).unwrap(),
            &r
        ));
        std::fs::write(d.0.join("table"), &old).unwrap();
        assert!(installed_own(old.as_bytes(), &r), "旧写法也认得出带 --own");
    }

    #[test]
    fn installs_removes_and_says_when_crontab_is_not_allowed() {
        let d = TestDir::new("boot");
        let r = d.0.join("root");
        let ct = fake_crontab(
            &d.0,
            "if [ \"$1\" = -l ]; then [ -f \"$T\" ] || { echo 'no crontab for u' >&2; exit 1; }; cat \"$T\"; else cat > \"$T\"; fi\n",
        );
        let mut out = Vec::new();
        assert_eq!(run_with(&ct, &r, None, false, &mut out), 0);
        assert_eq!(run_with(&ct, &r, Some(true), false, &mut out), 0);
        assert!(installed(&std::fs::read(d.0.join("table")).unwrap(), &r));
        assert_eq!(run_with(&ct, &r, Some(false), false, &mut out), 0);
        assert!(!installed(&std::fs::read(d.0.join("table")).unwrap(), &r));
        let said = String::from_utf8(out).unwrap();
        assert_eq!(
            said,
            "开机清理：未安装\n开机清理：已安装\n开机清理：未安装\n"
        );

        // 别的行按字节原样：GBK 字节的注释 · CRLF 的一行，装上再卸掉逐字节还原
        let odd: &[u8] = b"# \xc4\xe3\xba\xc3 gbk\n0 4 * * * dos.sh\r\n";
        std::fs::write(d.0.join("table"), odd).unwrap();
        let mut out = Vec::new();
        assert_eq!(run_with(&ct, &r, Some(true), false, &mut out), 0);
        let on = std::fs::read(d.0.join("table")).unwrap();
        assert!(on.starts_with(odd), "{on:?}");
        assert_eq!(run_with(&ct, &r, Some(false), false, &mut out), 0);
        assert_eq!(std::fs::read(d.0.join("table")).unwrap(), odd);
        // 根路径带换行 · 反斜杠 · `%` ⇒ 退 2、表不动
        for bad in ["/srv/a\nb", "/srv/a\\b", "/srv/a%b"] {
            let mut out = Vec::new();
            assert_eq!(
                run_with(&ct, Path::new(bad), Some(true), false, &mut out),
                2,
                "{bad:?}"
            );
            assert_eq!(std::fs::read(d.0.join("table")).unwrap(), odd);
        }
        // 根路径长到整行过 1000 字节（有的 cron 截断）⇒ 装不了，退 2、表不动
        let long = format!("/srv/{}", "r".repeat(120));
        let mut out = Vec::new();
        assert_eq!(
            run_with(&ct, Path::new(&long), Some(true), false, &mut out),
            2,
            "{}",
            String::from_utf8_lossy(&out)
        );
        assert_eq!(std::fs::read(d.0.join("table")).unwrap(), odd);

        let no = fake_crontab(
            &d.0,
            "echo 'You (u) are not allowed to use this program (crontab)' >&2; exit 1\n",
        );
        let mut out = Vec::new();
        assert_eq!(
            run_with(&no, &r, Some(true), false, &mut out),
            EXIT_UNSUPPORTED
        );
        assert!(String::from_utf8(out).unwrap().contains("not allowed"));
    }
}
