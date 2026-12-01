//! 进那台的根之前的那道检查，交给远端 `sh` 跑（调度端连那台 · 推节点程序 · 开机那一行都经它）：
//! 根与 `<根>/state` 是真目录、属主是本账号（是就收成 0700）；根的各层上级在的要是本账号或 root 的
//!（在用户命名空间里，映射不到的属主显示成溢出号，上级照 root 算），组或其他人能写的（本账号自己的也算：认不出组里还有没有别人）得有粘滞位（那台是 `trust=own` ⇒ 这一条不查）；每层本身看、不跟链接；
//! 根本身是链接 ⇒ 照它真正指着的路径（`cd -P`）再查一遍。`<根>/state` 只给本账号，里面的程序就只能是本账号放的。
//! 过了才 `exec` 后面那几个词；不过 ⇒ 退 [`EXIT`]、标准错误说「devsched：…」。根不在 ⇒ 退 127、要 exec 的程序不在 ⇒ exec 照 sh 退 127
//!（同没有这一版节点程序）。节点自己那一份同判法住 `root::own_root`。

/// 检查不过的退出码。
pub const EXIT: i32 = 77;

macro_rules! overflow_sh {
    () => {
        "x=$(grep -qs 4294967295 /proc/self/uid_map;[ $? = 1 ]&&cat /proc/sys/fs/overflowuid);"
    };
}

/// 检查里认溢出号的那一截：`x` 是溢出号，空 ⇒ 不认。
pub const OVERFLOW_SH: &str = overflow_sh!();

/// 溢出号判例表：（`/proc/self/uid_map` 的内容，读不到 ⇒ None；`/proc/sys/fs/overflowuid` 的内容；认作溢出号的）。
/// sh 那一截与节点的 `root::overflow_from` 各跑一遍。
pub const OVERFLOW_CASES: &[(Option<&str>, Option<&str>, Option<u32>)] = &[
    (None, Some("65534\n"), None),
    (
        Some("         0          0 4294967295\n"),
        Some("65534\n"),
        None,
    ),
    (
        Some("         0       1000          1\n"),
        Some("65534\n"),
        Some(65534),
    ),
    (Some("         0       1000          1\n"), None, None),
];

/// 上级组或其他人能写那一截的判例表：（那台是 `trust=own`，上级目录的权限，过不过）。上级都是本账号的（测试造得出的只有这种）：
/// 本账号自己的上级也一样，组可写又没粘滞位就不过（认不出组里还有没有别人）。
/// sh 那一段与节点的 `root::own_root` 各跑一遍。
pub const OPEN_UP_CASES: &[(bool, u32, bool)] = &[
    (false, 0o755, true),
    (false, 0o775, false),
    (false, 0o770, false),
    (false, 0o777, false),
    (false, 0o1775, true),
    (false, 0o1777, true),
    (true, 0o755, true),
    (true, 0o775, true),
    (true, 0o777, true),
    (true, 0o1777, true),
];

/// 检查本身（`sh -c` 的那一段）：参数 `<标> <根> <命令…>`，标见 [`flag`]。
/// 写得紧：开机那一行整行进 crontab（有的 cron 一行只收 1000 字节）；一个 `%` 都不带（各家 cron 对 `%` · `\%` 认法不一，
/// `stat` 的格式串由 printf 的八进制 `\045` 拼出）。`<根>/state` 还不在 ⇒ 不查它（同节点那一边），程序跟着不在、exec 退 127。
pub const SCRIPT: &str = concat!(
    "u=$(id -u);",
    overflow_sh!(),
    "F=$(printf \"\\045u \\045f\");f=$1;r=$2;shift 2;n(){ echo \"devsched：$1 $2\" >&2;exit 77;};",
    "c(){ p=$1;k=$2;while :;do s=$(stat -c \"$F\" \"$p\")||n \"$p\" 无法读取;set -- $s;m=$((0x$2));",
    "if [ $k = 1 ];then [ $1 = $u ]&&[ $((m>>12)) = 4 ]&&chmod 700 \"$p\"||n \"$p\" 非本账号;",
    "elif [ $1 != $u ]&&[ $1 != 0 ]&&[ $1 != \"$x\" ];then n \"$p\" 不可信;",
    // 目录 · 组或其他人能写（本账号自己的也算）· 没粘滞位；`o`（可信台）⇒ 比的是 `1o` · `0o`，都不等于 1，不拒
    "elif [ $((m>>12==4&&m&18&&!(m&512)))${o#-} = 1 ];then n \"$p\" 不可信;fi;",
    "[ \"$p\" = / ]&&return;p=$(dirname \"$p\");k=0;done;};",
    // 标去掉打头的 `m` 剩 `o`（可信台）· `-` · 空；打头有 `m` ⇒ 先建 `<根>/state`
    "o=${f#m};[ $f = m$o ]&&{ umask 077;mkdir -p \"$r/state\"||n \"$r\" 无法创建;};",
    "[ -e \"$r\" ]||exit 127;R=$(cd -P \"$r\"&&pwd)||n \"$r\" 无法进入;[ \"$R\" = \"$r\" ]||c \"$r\" 0;c \"$R\" 1;[ -e \"$R/state\" ]&&c \"$R/state\" 1;exec \"$@\""
);

/// 给 sh 的单引号。
pub fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// 经检查再跑的那条命令：`sh -c '<检查>' devsched <标> '<根>' <then>`（`then` 是已加好引号的命令与参数）。
/// `make` ⇒ 先建 `<根>/state`（推节点程序那一下）。
pub fn wrap(make: bool, own: bool, root: &str, then: &str) -> String {
    format!(
        "sh -c {} devsched {} {} {then}",
        q(SCRIPT),
        flag(make, own),
        q(root)
    )
}

/// 检查的第一个参数：`m` 先建 `<根>/state`，`o` 那台是 `trust=own`（上级粘滞位那一条不查），都没有 ⇒ `-`。
pub fn flag(make: bool, own: bool) -> &'static str {
    match (make, own) {
        (false, false) => "-",
        (true, false) => "m",
        (false, true) => "o",
        (true, true) => "mo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> Tmp {
        // 直接放 `/tmp`：经调度跑时 TMPDIR 是那台根下的 `t/xxxx`，可能组可写，在它底下造的根查根不过
        let p = Path::new("/tmp").join(format!("dsw-guard-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        Tmp(p)
    }
    fn mode(p: &Path, m: u32) {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    }
    /// 一个会留记号的程序：跑了 ⇒ 记号在。
    fn prog(p: &Path, mark: &Path) {
        std::fs::write(p, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        mode(p, 0o700);
    }
    /// 照 `wrap` 在本机 sh 跑，返回退出码。
    fn run(make: bool, root: &Path, then: &str) -> i32 {
        Command::new("sh")
            .arg("-c")
            .arg(wrap(make, false, &root.display().to_string(), then))
            .status()
            .unwrap()
            .code()
            .unwrap_or(-1)
    }
    /// 同上，`own` ⇒ 那台是 `trust=own`。
    fn run_as(own: bool, root: &Path, then: &str) -> i32 {
        Command::new("sh")
            .arg("-c")
            .arg(wrap(false, own, &root.display().to_string(), then))
            .status()
            .unwrap()
            .code()
            .unwrap_or(-1)
    }

    #[test]
    fn own_root_passes_and_is_made_0700() {
        let d = tmp("ok");
        let r = d.0.join("root");
        let mark = d.0.join("ran");
        assert_eq!(run(true, &r, "true"), 0, "m 建好 <根>/state");
        assert!(r.join("state").is_dir());
        mode(&r, 0o755);
        let p = r.join("state/devsched-node-x");
        prog(&p, &mark);
        assert_eq!(run(false, &r, &q(&p.display().to_string())), 0);
        assert!(mark.exists(), "过了就 exec");
        // 本账号自己的上级组可写、没粘滞位 ⇒ 不过（主组可能是共享组）
        mode(&d.0, 0o775);
        assert_eq!(run(false, &r, "true"), EXIT);
        mode(&d.0, 0o700);
        assert_eq!(
            std::fs::metadata(&r).unwrap().permissions().mode() & 0o777,
            0o700,
            "自己的根收成 0700"
        );
        // 程序 · 根不在 ⇒ 127（同没有这一版节点程序）
        let gone = q(&r.join("state/devsched-node-y").display().to_string());
        assert_eq!(run(false, &r, &gone), 127);
        assert_eq!(run(false, &d.0.join("nothere"), "true"), 127);
        // 根本身是自己的链接 ⇒ 照指着的那个查
        let l = d.0.join("link");
        std::os::unix::fs::symlink(&r, &l).unwrap();
        assert_eq!(run(false, &l, "true"), 0);
    }

    #[test]
    fn foreign_or_open_roots_are_refused() {
        let d = tmp("bad");
        let mark = d.0.join("ran");
        // state 是链接，指到别处的程序
        let r = d.0.join("root");
        std::fs::create_dir(&r).unwrap();
        let elsewhere = d.0.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        prog(&elsewhere.join("devsched-node-x"), &mark);
        std::os::unix::fs::symlink(&elsewhere, r.join("state")).unwrap();
        let p = q(&r.join("state/devsched-node-x").display().to_string());
        assert_eq!(run(false, &r, &p), EXIT);
        assert!(!mark.exists(), "state 是链接 ⇒ 不 exec");
        // 上级组或其他人能写、又没有粘滞位
        let open = d.0.join("open");
        std::fs::create_dir_all(open.join("root/state")).unwrap();
        prog(&open.join("root/state/n"), &mark);
        mode(&open, 0o777);
        let p = q(&open.join("root/state/n").display().to_string());
        assert_eq!(run(false, &open.join("root"), &p), EXIT);
        assert!(!mark.exists(), "上级 0777 无粘滞位 ⇒ 不 exec");
        // 根是链接、指着的那个的上级 0777 无粘滞位 ⇒ 照指着的查出来
        let l = d.0.join("viaLink");
        std::os::unix::fs::symlink(open.join("root"), &l).unwrap();
        assert_eq!(run(false, &l, "true"), EXIT);
        mode(&open, 0o1777);
        assert_eq!(run(false, &open.join("root"), &p), 0, "有粘滞位 ⇒ 照用");
        std::fs::remove_file(&mark).unwrap();
        // 根不是本账号的（root 的目录）
        assert_eq!(run(false, Path::new("/usr"), "true"), EXIT);
        // 根在却进不去：不是「根不在」（127），是检查不过（77）
        let shut = d.0.join("shut");
        std::fs::create_dir(&shut).unwrap();
        mode(&shut, 0o000);
        assert_eq!(run(false, &shut, "true"), EXIT);
        mode(&shut, 0o700);
    }

    #[test]
    fn script_stays_short_enough_for_a_crontab_line() {
        assert!(SCRIPT.len() < 800, "{}", SCRIPT.len());
    }

    /// 检查整段不带 `%`：各家 cron 对 `%` · `\%` 认法不一，开机那一行不靠转义。
    #[test]
    fn script_has_no_percent_sign() {
        assert!(!SCRIPT.contains('%'), "{SCRIPT}");
    }

    /// 根在、`state/` 还不在（清根删到一半 · 还没推过）：同节点那一边不查它，要 exec 的程序跟着不在 ⇒ 127，不是 77。
    #[test]
    fn root_without_state_is_not_refused() {
        let d = tmp("nostate");
        let r = d.0.join("root");
        std::fs::create_dir(&r).unwrap();
        let p = q(&r.join("state/devsched-node-x").display().to_string());
        assert_eq!(run(false, &r, &p), 127);
        // state 是指着别处真目录的链接 ⇒ 照查、不过
        let elsewhere = d.0.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, r.join("state")).unwrap();
        assert_eq!(run(false, &r, &p), EXIT);
    }

    /// 上级组或其他人能写那一截：sh 照判例表（节点 `root::own_root` 跑同一张表）。
    #[test]
    fn open_up_cases_hold_for_sh() {
        for (i, (own, up, pass)) in OPEN_UP_CASES.iter().enumerate() {
            let d = tmp(&format!("up{i}"));
            let up_dir = d.0.join("up");
            std::fs::create_dir_all(up_dir.join("root/state")).unwrap();
            mode(&up_dir, *up);
            let want = if *pass { 0 } else { EXIT };
            assert_eq!(
                run_as(*own, &up_dir.join("root"), "true"),
                want,
                "判例 {i}：可信 {own} 上级 {up:o}"
            );
            mode(&up_dir, 0o700);
        }
        // 可信台照查的那几条：`state/` 是链接 · 根是 root 的 ⇒ 照旧 77
        let d = tmp("own-still");
        let r = d.0.join("root");
        std::fs::create_dir(&r).unwrap();
        let elsewhere = d.0.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, r.join("state")).unwrap();
        assert_eq!(run_as(true, &r, "true"), EXIT);
        assert_eq!(run_as(true, Path::new("/usr"), "true"), EXIT);
    }

    /// 溢出号那一截：sh 照判例表给出的跟表上写的一样（Rust 那一边 `root::overflow_from` 跑同一张表）。
    #[test]
    fn overflow_cases_hold_for_sh() {
        assert!(SCRIPT.contains(OVERFLOW_SH));
        let d = tmp("ovf");
        for (i, (map, over, want)) in OVERFLOW_CASES.iter().enumerate() {
            let mp = d.0.join(format!("map{i}"));
            let op = d.0.join(format!("over{i}"));
            if let Some(m) = map {
                std::fs::write(&mp, m).unwrap();
            }
            if let Some(o) = over {
                std::fs::write(&op, o).unwrap();
            }
            let snippet = OVERFLOW_SH
                .replace("/proc/self/uid_map", &mp.display().to_string())
                .replace("/proc/sys/fs/overflowuid", &op.display().to_string());
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("{snippet}echo \"$x\""))
                .output()
                .unwrap();
            let got = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let want = want.map(|n| n.to_string()).unwrap_or_default();
            assert_eq!(got, want, "判例 {i}：{map:?} {over:?}");
        }
    }

    /// 给 sh 的单引号只 `q` 一处：`src/devsched/` 下别处不再自己拼 `'\''`。
    #[test]
    fn single_quote_lives_in_guard_only() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut hits = Vec::new();
        let mut stack = vec![base.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name();
                if p.is_dir() {
                    if name != "target" && !name.to_string_lossy().starts_with('.') {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "rs")
                    && !p.ends_with("wire/src/guard.rs")
                {
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    if text.contains("\\''") {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
        assert!(hits.is_empty(), "别处自己拼单引号转义：{hits:?}");
    }
}
