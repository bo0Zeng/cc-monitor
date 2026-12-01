//! 流程工具住在仓里：门禁入口 `gate-affected.sh`（按改动挑格，`--full` 全量；＋ `gate-affected/plan.py` · `gate-affected/map`）·
//! 重活隔离 `heavy.sh` · 推候选分支 `push-candidate.sh`，连同早先进仓的 `quick-check.sh` · `bump-build-id.sh`。
//!
//! 它们在仓里、有版本、不只认一台机器：门禁入口的 tmux 隔离改坏了、挑格的表与仓里的格对不上，不用等跑起来才知道。
//! 这里钉四件事：
//! - 每一份都在，且不写家目录的绝对路径（锁 · 槽位 · 日志走 `GATE_STATE_DIR`，仓根走 `git rev-parse`）；
//! - 带 `--help` 的几份能跑、退 0、印用法；
//! - 挑格那一半拿仓里这张表对仓里这份 `gate.sh` 出得了计划（表过期它退 2，这条就红）；
//! - `heavy.sh` 在没有 `systemd-run --user` 的机器上（CI · Windows · 没有 user session）退成直接跑，并说一声；起的命令看不见外面会话的变量
//!   （表 `session-vars`；枚举环境的只有 `session-scrub.sh`，e2e 的 `sandbox-env.sh` 照它摘）；
//! - e2e 各套共用的计数 `tests/e2e/assert.sh`：两过一败 ⇒ 收尾那一行照实、退非零，全过退 0；
//! - 「这棵树自己改了哪些」的起点（`base.sh`）先认分支上游；没提交的生成物（`generated-drift.sh`）逐份印出；
//!   金样判据落下的现打那份由 `bless-golden.sh` 逐份拷回原处；
//! - `quick-check.sh` 重的那四段（后端 · 壳 · vitest · 手机）照挑格那张表挑：前三段恒跑，手机那一段改到它读的东西才跑，没改到说一声；
//!   手机读的仓外路径对着 `src/mobile` 里字面写到的核（`plan.py --cover mobile`），漏一处就红；
//!   cargo 那几段的逐条耗时从慢到快存进 `.build/quick-check/cargo-times.tsv`（只跑一段 `--only <段>` 时 `cargo-times-<段>.tsv`：同一棵远端树上几段同时跑不互相盖），收尾印最慢三条；
//!   收尾修剪 `.build`（同组旧出窗口的增量会话与测试二进制删掉）；不认 bash 版编译锁（编译外派只经开发调度）；
//! - 第三方许可生成器 `third-party-notices.py`：四家清单里有许可不在 accepted 名单里的依赖 ⇒ 生成失败。

#[cfg(all(test, unix))]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    /// 流程工具全集（相对仓根）。
    const FLOW_FILES: &[&str] = &[
        "tests/scripts/gate-affected.sh",
        "tests/scripts/gate-affected/plan.py",
        "tests/scripts/gate-affected/map",
        "tests/scripts/heavy.sh",
        "tests/scripts/push-candidate.sh",
        "tests/scripts/quick-check.sh",
        "tests/scripts/bump-build-id.sh",
        "tests/scripts/session-vars",
        "tests/scripts/session-scrub.sh",
        "tests/scripts/base.sh",
        "tests/scripts/generated-drift.sh",
        "tests/scripts/bless-golden.sh",
    ];

    /// 带 `--help` 的入口。
    const HELPFUL: &[&str] = &[
        "tests/scripts/gate-affected.sh",
        "tests/scripts/heavy.sh",
        "tests/scripts/push-candidate.sh",
    ];

    fn root() -> PathBuf {
        guard_core::addr::repo_root()
    }

    fn bash(script: &Path, args: &[&str], dir: &Path) -> Output {
        Command::new("bash")
            .arg(script)
            .args(args)
            .current_dir(dir)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            // 直接敲的那一形：跑判据的这一趟自己可能在调度的作业里，被测脚本不该当自己也在
            .env_remove("DEVSCHED_JOB")
            .output()
            .unwrap()
    }

    #[test]
    fn the_flow_scripts_live_in_the_repo_and_name_no_home_directory() {
        for rel in FLOW_FILES {
            let p = root().join(rel);
            assert!(p.is_file(), "流程工具不在仓里：{rel}");
            let text = std::fs::read_to_string(&p).unwrap();
            for bad in ["/home/", "/Users/", "~/", "C:\\Users", "/root/"] {
                assert!(
                    !text.contains(bad),
                    "{rel} 里写了家目录的绝对路径（`{bad}`）—— 仓根用 git rev-parse，锁与日志用 GATE_STATE_DIR"
                );
            }
        }
    }

    #[test]
    fn each_flow_entry_answers_help() {
        let d = test_home::scratch("help");
        for rel in HELPFUL {
            let out = bash(&root().join(rel), &["--help"], &d);
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && said.contains("用法"),
                "{rel} --help 没印用法或没退 0（{:?}）：{said}{}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 私人扫描只认 PATH 上的 `private-scan.sh`：门禁与推送都在做任何事之前找它，找不到就停（门禁不许落成 OK、推送拒推），
    /// 并说缺的是哪一个。正控：PATH 上有它就过了这一关、停在后面的「不在仓里」。
    #[test]
    fn gate_and_push_stop_without_the_private_scan_on_path() {
        const MISSING: &str = "PATH 上没有 private-scan.sh";
        for (rel, args) in [
            ("tests/scripts/gate-affected.sh", &[][..]),
            ("tests/scripts/push-candidate.sh", &["x"][..]),
        ] {
            for on_path in [false, true] {
                let d = test_home::scratch("pscan");
                let bin = tool_bin(&d, &["bash", "git", "sed", "dirname", "cat", "mkdir"]);
                if on_path {
                    test_home::write_exe(&bin.join("private-scan.sh"), "exit 0\n");
                }
                let out = Command::new(bin.join("bash"))
                    .arg(root().join(rel))
                    .args(args)
                    .current_dir(&d)
                    .env("PATH", &bin)
                    .env("GATE_STATE_DIR", d.join("state"))
                    .env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .output()
                    .unwrap();
                let said = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                assert!(
                    !out.status.success(),
                    "{rel}（PATH 上有扫描：{on_path}）在仓外跑竟退 0：{said}"
                );
                assert_eq!(
                    said.contains(MISSING),
                    !on_path,
                    "{rel}（PATH 上有扫描：{on_path}）：缺扫描时该先停下并说「{MISSING}」，有它时不该这么说：{said}"
                );
                let _ = std::fs::remove_dir_all(&d);
            }
        }
    }

    /// 全量只有一个入口：`gate-affected.sh --full` 不挑格（不找起点、计划就是「全量」），与 `--trust-ci` 二选一。
    #[test]
    fn the_full_gate_is_gate_affected_with_full() {
        let d = test_home::scratch("full");
        git(&d, &["init", "-q", "-b", "lone"]);
        write(&d, "README", "x\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "x"]);
        let script = root().join("tests/scripts/gate-affected.sh");
        let o = bash(&script, &["--full", "--dry-run"], &d);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(
            o.status.success() && said.contains("PLAN-MODE: full"),
            "没有上游 · origin/main · main 的树上 `--full --dry-run` 该照样出全量计划：{said}"
        );
        let o = bash(&script, &["--full", "--trust-ci", "--dry-run"], &d);
        assert_eq!(
            o.status.code(),
            Some(2),
            "--full 与 --trust-ci 同给该退 2：{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 挑格那一半拿仓里的表对仓里的 `gate.sh`：表里每个格名都得是 gate.sh 盘上的格，不然它退 2。
    #[test]
    fn the_plan_reads_this_map_against_this_gate() {
        let plan = |changes: &str, trust: bool| -> (i32, String) {
            let mut c = Command::new("python3");
            c.arg(root().join("tests/scripts/gate-affected/plan.py"))
                .arg(root())
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if trust {
                c.arg("--trust-ci");
            }
            let mut ch = c.spawn().expect("python3 起不来");
            use std::io::Write;
            ch.stdin
                .take()
                .unwrap()
                .write_all(changes.as_bytes())
                .unwrap();
            let out = ch.wait_with_output().unwrap();
            (
                out.status.code().unwrap_or(-1),
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            )
        };
        let line = |said: &str, key: &str| -> String {
            said.lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or_else(|| panic!("计划里没有 `{key}` 那一行：{said}"))
                .trim()
                .to_string()
        };
        // 只动仓根 README ⇒ 只跑恒跑那组（含 tsc），不退全量。
        let (rc, said) = plan("M\tREADME.md\n", true);
        assert_eq!(rc, 0, "挑格那一步停了（表与 gate.sh 对不上？）：{said}");
        assert_eq!(line(&said, "PLAN-MODE:"), "affected", "{said}");
        let cells = line(&said, "PLAN-CELLS:");
        assert!(
            cells.split_whitespace().any(|c| c == "tsc"),
            "恒跑那组没挑上：{said}"
        );
        assert!(
            !cells.split_whitespace().any(|c| c == "mobile"),
            "只动 README 却挑上了手机那格：{said}"
        );
        // 动了门禁自己 ⇒ 全量。
        let (rc, said) = plan("M\ttests/scripts/gate.sh\n", false);
        assert_eq!(rc, 0, "{said}");
        assert_eq!(line(&said, "PLAN-MODE:"), "full", "{said}");
        // 表不认识的路径 ⇒ 全量（宁可多跑）。
        let (rc, said) = plan("A\tnowhere/never.txt\n", false);
        assert_eq!(rc, 0, "{said}");
        assert_eq!(line(&said, "PLAN-MODE:"), "full", "{said}");
    }

    /// 挑格那一半的一趟：(退出码, 输出)。`args` 跟在仓根后面。
    fn plan_py(repo: &Path, args: &[&str], stdin: &str) -> (i32, String) {
        let mut ch = Command::new("python3")
            .arg(root().join("tests/scripts/gate-affected/plan.py"))
            .arg(repo)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_remove("GATE_AFFECTED_MAP")
            .spawn()
            .expect("python3 起不来");
        use std::io::Write;
        ch.stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let out = ch.wait_with_output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    /// `plan.py --cover <格>`：改了不会挑上这一格的那几条。
    fn cover(repo: &Path, cell: &str, paths: &str) -> Vec<String> {
        let (rc, said) = plan_py(repo, &["--cover", cell], paths);
        let miss: Vec<String> = said
            .lines()
            .filter_map(|l| l.strip_prefix("COVER-MISS: "))
            .map(str::to_string)
            .collect();
        assert_eq!(
            rc,
            i32::from(!miss.is_empty()),
            "--cover 的退出码与漏的条数对不上：{said}"
        );
        miss
    }

    /// 重的那几格（后端 · 壳 · vitest · 手机的单测）：前三格恒跑（它们都扫全仓）；手机那一格只在改到手机读的东西时挑上 ——
    /// 手机树本身 · 手机嵌的 Rust 核心顺 path 依赖链到的共享 crate（新加的文件也算）；只动界面不挑；表不认识的 ⇒ 全量。
    #[test]
    fn the_plan_picks_mobile_by_what_it_reads_and_always_runs_the_other_suites() {
        let cells = |changes: &str| -> (String, BTreeSet<String>) {
            let (rc, said) = plan_py(&root(), &[], changes);
            assert_eq!(rc, 0, "{said}");
            let line = |key: &str| {
                said.lines()
                    .find_map(|l| l.strip_prefix(key))
                    .unwrap_or_else(|| panic!("计划里没有 `{key}`：{said}"))
                    .trim()
                    .to_string()
            };
            let picked = line("PLAN-CELLS:")
                .split_whitespace()
                .filter(|c| ["backend", "cargo", "npm", "mobile"].contains(c))
                .map(str::to_string)
                .collect();
            (line("PLAN-MODE:"), picked)
        };
        let set = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let suites = ["backend", "cargo", "npm"];
        let with_mobile = set(&["backend", "cargo", "npm", "mobile"]);
        for change in [
            "M\tsrc/mobile/app/src/main/kotlin/X.kt\n",
            "M\tsrc/common/copy-core/src/lib.rs\n",
            "A\tsrc/common/copy-core/src/new_part.rs\n",
            "M\tsrc/comms/ssh-dial/lib.rs\n",
            "M\tsrc/backend/deploy/lib.rs\n",
        ] {
            assert_eq!(
                cells(change),
                ("affected".into(), with_mobile.clone()),
                "{change}"
            );
        }
        for change in [
            "M\tsrc/frontend/ui/main.ts\n",
            "M\tsrc/common/guard-core/src/lib.rs\n",
        ] {
            assert_eq!(cells(change), ("affected".into(), set(&suites)), "{change}");
        }
        assert_eq!(
            cells("A\tnowhere/never.txt\n"),
            ("full".into(), set(&[])),
            "表不认识"
        );
    }

    /// PATH 里没有 `systemd-run` ⇒ 直接跑，并在 stderr 说一声；命令的退出码照传。
    #[test]
    fn heavy_runs_directly_where_there_is_no_systemd_run() {
        let d = test_home::scratch("heavy");
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        // 只放脚本要的几样，故意不放 systemd-run / systemctl。
        for tool in [
            "bash", "sh", "flock", "seq", "sleep", "mkdir", "echo", "cat", "true", "false",
        ] {
            let found = Command::new("bash")
                .args(["-c", &format!("type -P {tool}")])
                .output()
                .unwrap();
            let at = String::from_utf8_lossy(&found.stdout).trim().to_string();
            if at.starts_with('/') {
                std::os::unix::fs::symlink(&at, bin.join(tool)).unwrap();
            }
        }
        let run = |args: &[&str]| -> Output {
            Command::new(bin.join("bash"))
                .arg(root().join("tests/scripts/heavy.sh"))
                .args(args)
                .current_dir(&d)
                .env("PATH", &bin)
                .env("GATE_STATE_DIR", d.join("state"))
                .env_remove("HEAVY_HELD")
                .env_remove("DEVSCHED_JOB")
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .output()
                .unwrap()
        };
        let out = run(&["echo", "heavy-said-this"]);
        let said = String::from_utf8_lossy(&out.stdout);
        let note = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "没有 systemd-run 时没跑成：{said}{note}"
        );
        assert_eq!(
            said.trim(),
            "heavy-said-this",
            "命令的输出没原样出来：{said}"
        );
        assert!(note.contains("systemd-run"), "退成直接跑却没说一声：{note}");
        assert!(
            d.join("state/heavy-slots").is_dir(),
            "槽位没放进 GATE_STATE_DIR"
        );
        let out = run(&["false"]);
        assert_eq!(out.status.code(), Some(1), "命令的退出码没照传");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 外面会话带进来的变量（值随便）：会话变量表 `tests/scripts/session-vars` 每一条各取一个名字（一族取 `<前缀>PROBE`），
    /// 外加单跑测试只换 HOME 时读到真号 pidfile 的那几样（表被删空也红）；第二项是表里族中照留的判据输入。
    fn outer_session() -> (Vec<String>, Vec<String>) {
        let table = std::fs::read_to_string(root().join("tests/scripts/session-vars")).unwrap();
        let name = |r: &str| match r.strip_suffix('*') {
            Some(p) => format!("{p}PROBE"),
            None => r.to_string(),
        };
        let (mut outer, mut kept): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for r in table
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            match r.strip_prefix('!') {
                Some(k) => kept.push(name(k)),
                None => outer.push(name(r)),
            }
        }
        for k in ["CLAUDE_CONFIG_DIR", "TMUX", "TMUX_PANE", "CCM_DATA_DIR"] {
            if !outer.iter().any(|o| o == k) {
                outer.push(k.to_string());
            }
        }
        (outer, kept)
    }

    /// ★ 开发调度的开关都叫 `DEVSCHED_*`（`DEVSCHED_LOCAL` · `DEVSCHED_PRIO`），摘会话变量不摘它们；
    /// 项目配置不另设开关变量（没有 `local_env` · `prio_env` 这两个键），摘表里不给 `CCM_BUILD_*` 一类留口子。
    #[test]
    fn the_scheduler_switches_survive_the_session_scrub() {
        const SWITCHES: [&str; 2] = ["DEVSCHED_LOCAL", "DEVSCHED_PRIO"];
        let mut c = Command::new("bash");
        c.arg(root().join("tests/scripts/session-scrub.sh"))
            .arg("--list");
        for k in SWITCHES {
            c.env(k, "1");
        }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let gone = String::from_utf8_lossy(&out.stdout).into_owned();
        for k in SWITCHES {
            assert!(
                !gone.lines().any(|l| l.trim() == k),
                "调度的开关 {k} 被摘了：\n{gone}"
            );
        }
        let table = std::fs::read_to_string(root().join("tests/scripts/session-vars")).unwrap();
        for old in ["CCM_BUILD_LOCAL", "CCM_BUILD_PRIO"] {
            assert!(
                !guard_core::contains_word(&table, old),
                "摘表里还给旧的项目开关 {old} 留着口子"
            );
        }
    }

    /// 那个进程此刻开着的描述符指向哪些文件（`ls -l /proc/<pid>/fd` 的原样输出）。
    fn open_files_of(pid: &str) -> String {
        let out = Command::new("ls")
            .args(["-l", &format!("/proc/{pid}/fd")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// 一棵假仓：`tests/scripts/gate.sh` 是假的 —— `--segs` 印两段清单；不带参数 ⇒ 起一个后台长命进程（模拟器那一类）、
    /// 把它的进程号写进 `$GATE_STATE_DIR/long-pid`，自己马上退 0。
    fn fake_gate_repo(tag: &str) -> PathBuf {
        let d = test_home::scratch(tag);
        git(&d, &["init", "-q", "-b", "main"]);
        write(
            &d,
            ".gitignore",
            ".build/\nbin/\nstate/\nhome/\n.ccm-tree/\n",
        );
        write(&d, "package.json", "{\n  \"version\": \"1.2.0\"\n}\n");
        exe(
            &d,
            "tests/scripts/gate.sh",
            "#!/usr/bin/env bash\n\
             if [ \"${1:-}\" = --segs ]; then echo 'far need=cargo -- env GATE_SKIP=x bash tests/scripts/gate.sh'; echo 'near local -- env GATE_ONLY=x bash tests/scripts/gate.sh'; exit 0; fi\n\
             sleep 300 </dev/null >/dev/null 2>&1 &\n\
             echo $! > \"$GATE_STATE_DIR/long-pid\"\n\
             echo 'GATE: OK'\n",
        );
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        d
    }

    /// 在假仓里起真的 `gate-affected.sh --full`：PATH 只有这几样工具 ＋ 假的私人扫描（＋ `extra` 里的假程序）。
    fn run_gate_affected(d: &Path, extra: &[(&str, &str)]) -> (Output, PathBuf) {
        run_gate_affected_in(d, extra, "")
    }

    /// 同上，`job` 当 `DEVSCHED_JOB` 的值（空 ＝ 不在调度的作业里）。
    fn run_gate_affected_in(d: &Path, extra: &[(&str, &str)], job: &str) -> (Output, PathBuf) {
        let bin = tool_bin(
            d,
            &[
                "bash", "sh", "env", "git", "flock", "sed", "head", "wc", "cut", "mkdir", "rm",
                "cat", "echo", "sleep", "seq", "true", "false", "dirname", "grep", "tr", "date",
                "cp", "ls", "mktemp", "mv",
            ],
        );
        exe(d, "bin/private-scan.sh", "#!/bin/sh\nexit 0\n");
        for (name, text) in extra {
            exe(d, &format!("bin/{name}"), text);
        }
        let state = d.join("state");
        let out = Command::new(bin.join("bash"))
            .arg(root().join("tests/scripts/gate-affected.sh"))
            .arg("--full")
            .current_dir(d)
            .env("PATH", &bin)
            .env("HOME", d.join("home"))
            .env("GATE_STATE_DIR", &state)
            .env_remove("HEAVY_HELD")
            .env("DEVSCHED_JOB", job)
            .output()
            .unwrap();
        (out, state)
    }

    /// ★ 门禁格起的长命进程（模拟器 · adb 那一类）不攥门禁锁、也不攥 heavy.sh 的槽位锁：不然它活多久，
    /// 之后的门禁就排多久（11-15 那趟的模拟器与 adb 攥着两把锁，11-17 两趟全量白等两小时余）。走 heavy.sh 那一路（PATH 上没有 devsched）。
    #[test]
    fn long_lived_children_of_the_gate_hold_no_lock() {
        let d = fake_gate_repo("gate-lock-fd");
        let (out, state) = run_gate_affected(&d, &[]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let pid = std::fs::read_to_string(state.join("long-pid"))
            .unwrap_or_else(|_| panic!("假门禁没起来：{said}"));
        let pid = pid.trim().to_owned();
        let files = open_files_of(&pid);
        let _ = Command::new("kill").arg(&pid).status();
        assert!(!files.is_empty(), "判不了：读不到那个进程的描述符");
        for lock in ["gate.lock", "heavy-slots"] {
            assert!(
                !guard_core::contains_word(&files, lock),
                "门禁格起的长命进程攥着 {lock}：\n{files}\n{said}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ PATH 上有 devsched（不在它的作业里）⇒ gate-affected 把门禁交 `devsched --segs <清单>`，清单就是 `gate.sh --segs` 印的那一份
    /// （编译机上跑不了的格只本机，整条门禁不交出去）；门禁锁在本机拿，不写进交出去的命令，也不进 devsched 起的进程。
    #[test]
    fn the_gate_goes_to_devsched_in_segments_with_the_lock_kept_home() {
        let d = fake_gate_repo("gate-segs");
        let state = d.join("state");
        let devsched = format!(
            "#!/bin/sh\necho \"$@\" > '{0}/devsched-args'\n[ \"$1\" = --segs ] && cp \"$2\" '{0}/devsched-list'\n\
             sleep 300 </dev/null >/dev/null 2>&1 &\necho $! > '{0}/long-pid'\nexit 0\n",
            state.display()
        );
        std::fs::create_dir_all(&state).unwrap();
        let (out, _) = run_gate_affected(&d, &[("devsched", &devsched)]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let args = std::fs::read_to_string(state.join("devsched-args")).unwrap_or_default();
        assert_eq!(
            args.split_whitespace().next(),
            Some("--segs"),
            "门禁没分段交给调度（devsched 收到「{args}」）：{said}"
        );
        assert_eq!(
            std::fs::read_to_string(state.join("devsched-list")).unwrap_or_default(),
            "far need=cargo -- env GATE_SKIP=x bash tests/scripts/gate.sh\nnear local -- env GATE_ONLY=x bash tests/scripts/gate.sh\n",
            "交的清单不是 gate.sh --segs 印的那一份：{said}"
        );
        let pid = std::fs::read_to_string(state.join("long-pid")).unwrap_or_default();
        let files = open_files_of(pid.trim());
        let _ = Command::new("kill").arg(pid.trim()).status();
        assert!(
            !guard_core::contains_word(&files, "gate.lock"),
            "门禁锁进了调度起的进程：\n{files}"
        );
        // 套在调度的一趟作业里起门禁 ⇒ 照样交 `--segs`（由调度当场退 2 说别套），不原地整条跑
        let _ = std::fs::remove_file(state.join("devsched-args"));
        let _ = std::fs::remove_dir_all(d.join("bin"));
        tree_facts(&d);
        let (out, _) = run_gate_affected_in(&d, &[("devsched", &devsched)], "local:1");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let args = std::fs::read_to_string(state.join("devsched-args")).unwrap_or_default();
        let pid = std::fs::read_to_string(state.join("long-pid")).unwrap_or_default();
        let _ = Command::new("kill").arg(pid.trim()).status();
        assert_eq!(
            args.split_whitespace().next(),
            Some("--segs"),
            "作业里的门禁没交给调度（devsched 收到「{args}」）：{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 带着外面会话的变量起 `heavy.sh`，命令那一侧一样都看不见，判据输入照到；三个起命令的出口（已在重活里 · 没有 flock · 拿到槽位）各走一遍。
    #[test]
    fn heavy_hides_the_outer_session_from_the_command() {
        let (outer, kept) = outer_session();
        const BASE: &[&str] = &[
            "bash", "sh", "seq", "sleep", "mkdir", "echo", "cat", "true", "false",
        ];
        for (tag, tools, held) in [
            ("held", [BASE, &["flock"]].concat(), Some("1")),
            ("noflock", BASE.to_vec(), None),
            ("slot", [BASE, &["flock"]].concat(), None),
        ] {
            let d = test_home::scratch(&format!("heavy-scrub-{tag}"));
            let bin = tool_bin(&d, &tools);
            let mut c = Command::new(bin.join("bash"));
            c.arg(root().join("tests/scripts/heavy.sh"))
                .args(["bash", "-c", "compgen -e"])
                .current_dir(&d)
                .env("PATH", &bin)
                .env("GATE_STATE_DIR", d.join("state"))
                .env_remove("HEAVY_HELD")
                .env_remove("DEVSCHED_JOB");
            if let Some(h) = held {
                c.env("HEAVY_HELD", h);
            }
            for k in outer.iter().chain(&kept) {
                c.env(k, "outer-session");
            }
            let out = c.output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success(),
                "{tag}：{said}{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let seen: BTreeSet<&str> = said.lines().collect();
            let left: Vec<&String> = outer.iter().filter(|k| seen.contains(k.as_str())).collect();
            assert!(
                left.is_empty(),
                "{tag}：heavy 起的命令看见了外面会话的变量：{left:?}"
            );
            for k in kept
                .iter()
                .map(String::as_str)
                .chain(["PATH", "GATE_STATE_DIR"])
            {
                assert!(seen.contains(k), "{tag}：{k} 不是会话状态，不该摘：{said}");
            }
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★ e2e 各套最前面 source 的 `sandbox-env.sh` 照同一张表摘：带着外面会话的变量 source 它，之后一样都看不见，判据输入照到。
    #[test]
    fn the_e2e_sandbox_env_hides_the_outer_session_by_the_same_table() {
        let (outer, kept) = outer_session();
        let d = test_home::scratch("sandbox-env-scrub");
        let mut c = Command::new("bash");
        c.args(["-c", ". tests/e2e/sandbox-env.sh && compgen -e"])
            .current_dir(root())
            .env("TMPDIR", &d);
        for k in outer.iter().chain(&kept) {
            c.env(k, "outer-session");
        }
        let out = c.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let seen: BTreeSet<&str> = said.lines().collect();
        let left: Vec<&String> = outer.iter().filter(|k| seen.contains(k.as_str())).collect();
        assert!(
            left.is_empty(),
            "sandbox-env.sh 之后还看得见外面会话的变量：{left:?}"
        );
        for k in &kept {
            assert!(
                seen.contains(k.as_str()),
                "{k} 是判据输入，sandbox-env.sh 不该摘：{said}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ e2e 各套共用的 `assert.sh`：计数只有它一份，收尾只印一行 `===== 合计 PASS=n FAIL=m SKIP=k =====`
    /// （`assert-pass-floor.sh` 与门禁 `run_e2e` 抓的就是这一行），有败退非零，全过退 0；`ck` 是「描述 期望 实得」。
    #[test]
    fn the_shared_e2e_assert_counts_once_and_ends_with_one_tally_line() {
        let run = |body: &str| {
            Command::new("bash")
                .args(["-c", &format!(". tests/e2e/assert.sh\n{body}\nfinish")])
                .current_dir(root())
                .output()
                .unwrap()
        };
        let tally = |said: &str| -> Vec<String> {
            said.lines()
                .filter(|l| l.contains("合计"))
                .map(str::to_string)
                .collect()
        };

        let out = run("ok 一\nck 二 x x\nck 三 要的 来的\nskip 四 2");
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            tally(&said),
            ["===== 合计 PASS=2 FAIL=1 SKIP=2 ====="],
            "两过一败两跳过，收尾行不对：\n{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            said.lines().last(),
            Some("===== 合计 PASS=2 FAIL=1 SKIP=2 ====="),
            "收尾行不在最后：\n{said}"
        );
        assert!(!out.status.success(), "有一条败，finish 却退 0：\n{said}");
        assert!(
            said.contains("FAIL 三") && said.contains("期望 [要的] · 实得 [来的]"),
            "ck 败的那条没照「期望 实得」印出两边：\n{said}"
        );

        let out = run("ok 一\nbad 二 细节\nok 三");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            said.contains("FAIL 二") && said.contains("细节"),
            "bad 的细节没印：\n{said}"
        );
        assert!(!out.status.success(), "bad 了一条，finish 却退 0：\n{said}");

        let out = run("ok 一\nck 二 y y");
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            tally(&said),
            ["===== 合计 PASS=2 FAIL=0 SKIP=0 ====="],
            "全过的收尾行不对：\n{said}"
        );
        assert!(out.status.success(), "全过，finish 却退非零：\n{said}");
    }

    /// 枚举环境变量的（`compgen -e` · 读 `env` 的输出）全仓只有 `session-scrub.sh`：别处要摘照它的 `--list`，不另抄一份前缀。
    #[test]
    fn only_session_scrub_enumerates_the_environment() {
        let listed = tracked_listing();
        let enumerates = |text: &str| {
            text.lines().any(|l| {
                let l = l.trim_start();
                !l.starts_with('#')
                    && (l.contains("compgen -e") || l.contains("<(env)") || l.contains("$(env)"))
            })
        };
        let hits: Vec<String> = listed
            .split(|b| *b == 0)
            .filter_map(|p| std::str::from_utf8(p).ok())
            .filter(|p| p.ends_with(".sh") || p.ends_with(".yml") || p.ends_with(".py"))
            .filter(|p| std::fs::read_to_string(root().join(p)).is_ok_and(|t| enumerates(&t)))
            .map(str::to_string)
            .collect();
        assert_eq!(
            hits,
            vec!["tests/scripts/session-scrub.sh".to_string()],
            "这几份自己枚举环境变量（另抄了一份要摘的名单）：改成照 `session-scrub.sh --list` 摘"
        );
        // 正控：每一种写法都认得出。
        for w in ["for k in $(compgen -e); do", "done < <(env)", "x=$(env)"] {
            assert!(enumerates(w), "{w}");
        }
    }

    /// 树况的文件清单（`.ccm-tree/files`）Python 里只 `tests/scripts/tree_facts.py` 一处读：别的 `.py` 照它取，
    ///   不自己拼路径、不各写一句「读不到」。
    #[test]
    fn python_reads_the_tree_file_list_in_one_place() {
        // 照整份认（拼路径可以分两行写）：不算注释，提到 `ccm-tree`、又有一处字面 `files`（"files" · 'files' · /files）
        let reads = |text: &str| {
            let code: Vec<&str> = text
                .lines()
                .map(str::trim_start)
                .filter(|l| !l.starts_with('#'))
                .collect();
            code.iter().any(|l| l.contains("ccm-tree"))
                && code.iter().any(|l| {
                    l.contains("\"files\"") || l.contains("'files'") || l.contains("/files")
                })
        };
        // 正控：三种拼法都认得出
        assert!(reads("facts = ROOT / \".ccm-tree\" / \"files\""));
        assert!(reads("open(os.path.join(root, '.ccm-tree/files'))"));
        assert!(reads(
            "facts = ROOT / \".ccm-tree\"\nlisted = (facts / \"files\").read_bytes()"
        ));
        // 反控：只提到目录名（跳过它）的不算
        assert!(!reads("SKIP = [\"node_modules\", \".ccm-tree\"]"));
        let listed = tracked_listing();
        let hits: Vec<String> = listed
            .split(|b| *b == 0)
            .filter_map(|p| std::str::from_utf8(p).ok())
            .filter(|p| p.ends_with(".py") && *p != "tests/scripts/tree_facts.py")
            .filter(|p| std::fs::read_to_string(root().join(p)).is_ok_and(|t| reads(&t)))
            .map(str::to_string)
            .collect();
        assert!(
            hits.is_empty(),
            "这几份自己读树况的文件清单：改成 `tree_facts.files(<仓根>)`：{hits:?}"
        );
    }

    /// 「生成物有没有落在提交外」全仓只 `generated-drift.sh` 一份：CI 那一步 · `npm run check:types` 都调它，别处不再自己 `git diff` 某个生成目录。
    #[test]
    fn every_generated_drift_check_calls_the_one_script() {
        let own = |p: &str| {
            std::fs::read_to_string(root().join(p))
                .unwrap()
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
        };
        // 两种比法：直接问 git（一行里 git diff / status / -C 连着 generated）；或读树况里 HEAD 的树（`head-tree`）去比 `/generated/`
        let diffs_generated = |text: &str| {
            text.lines().any(|l| {
                (l.contains("git diff") || l.contains("git status") || l.contains("git -C"))
                    && l.contains("generated")
            }) || (guard_core::contains_word(text, "head-tree")
                && guard_core::contains_word(text, "/generated/"))
        };
        // 正控：两种写法都认得出
        assert!(diffs_generated("git status -- ':(glob)**/generated/**'"));
        assert!(diffs_generated(
            "x = open('.ccm-tree/head-tree')\nif '/generated/' in p: pass"
        ));
        let listed = tracked_listing();
        let hits: Vec<String> = listed
            .split(|b| *b == 0)
            .filter_map(|p| std::str::from_utf8(p).ok())
            .filter(|p| {
                [".sh", ".yml", ".json", ".py", ".mjs"]
                    .iter()
                    .any(|e| p.ends_with(e))
            })
            // 照路径段认：有一段恰是 `generated`、或在 `tests/__fixtures__` 底下的不算
            .filter(|p| {
                let at = Path::new(p);
                !at.components().any(|c| c.as_os_str() == "generated")
                    && !at.starts_with("tests/__fixtures__")
            })
            .filter(|p| {
                std::fs::read_to_string(root().join(p)).is_ok_and(|_| diffs_generated(&own(p)))
            })
            .map(str::to_string)
            .collect();
        assert_eq!(
            hits,
            vec!["tests/scripts/generated-drift.sh".to_string()],
            "这几份自己比生成目录：改成调 `tests/scripts/generated-drift.sh`"
        );
        for p in [".github/workflows/ci.yml", "package.json"] {
            assert!(
                own(p).contains("generated-drift.sh"),
                "{p} 没调 generated-drift.sh"
            );
        }
    }

    /// 只放 `tools` 那几样（本机找得到的才放）的一个 PATH 目录。
    fn tool_bin(d: &Path, tools: &[&str]) -> PathBuf {
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for tool in tools {
            let found = Command::new("bash")
                .args(["-c", &format!("type -P {tool}")])
                .output()
                .unwrap();
            let at = String::from_utf8_lossy(&found.stdout).trim().to_string();
            if at.starts_with('/') {
                std::os::unix::fs::symlink(&at, bin.join(tool)).unwrap();
            }
        }
        bin
    }

    fn heavy_with_path(d: &Path, bin: &Path, args: &[&str]) -> Output {
        Command::new(bin.join("bash"))
            .arg(root().join("tests/scripts/heavy.sh"))
            .args(args)
            .current_dir(d)
            .env("PATH", bin)
            .env("GATE_STATE_DIR", d.join("state"))
            .env_remove("HEAVY_HELD")
            .env_remove("DEVSCHED_JOB")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .output()
            .unwrap()
    }

    /// ★ 重活经开发调度：PATH 上有 devsched ⇒ 命令原样交给它（派哪、怎么排由调度定），不排 heavy 的槽位；
    /// 已在调度的一趟作业里（`DEVSCHED_JOB`）⇒ 直接跑、不再交；PATH 上没有 devsched ⇒ 照旧走槽位。
    #[test]
    fn heavy_hands_the_command_to_devsched_when_there_is_one() {
        let d = test_home::scratch("heavy-devsched");
        let bin = tool_bin(
            &d,
            &[
                "bash", "sh", "echo", "cat", "grep", "flock", "mkdir", "seq", "sleep",
            ],
        );
        let fake = |usage: &str| {
            exe(
                &bin,
                "devsched",
                &format!(
                    "#!/bin/sh\n[ $# -eq 0 ] && {{ echo '{usage}' >&2; exit 2; }}\necho \"devsched got: $*\"\n"
                ),
            );
        };
        fake("用法：devsched [--local] [--config <目录>] [--] <命令…> ｜ devsched [--config <目录>] --segs <清单>");
        let out = heavy_with_path(&d, &bin, &["echo", "ran-here"]);
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(said.trim(), "devsched got: echo ran-here", "{said}");
        assert!(
            !d.join("state/heavy-slots").exists(),
            "交给调度了却排了 heavy 的槽位"
        );
        let out = Command::new(bin.join("bash"))
            .arg(root().join("tests/scripts/heavy.sh"))
            .args(["echo", "ran-here"])
            .current_dir(&d)
            .env("PATH", &bin)
            .env("GATE_STATE_DIR", d.join("state"))
            .env_remove("HEAVY_HELD")
            .env("DEVSCHED_JOB", "local:1")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "ran-here",
            "作业里不再交给调度"
        );
        std::fs::remove_file(bin.join("devsched")).unwrap();
        let out = heavy_with_path(&d, &bin, &["echo", "ran-here"]);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "ran-here",
            "没有调度 ⇒ 自己跑"
        );
        assert!(d.join("state/heavy-slots").exists(), "没有调度 ⇒ 排槽位");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 槽位先来先得：三个槽位都占着时先后来了 A、B，放开槽位 ⇒ A 先拿到。
    /// B 那一份认 4 个槽位、第 4 个空着：各自去问槽位的写法 B 一进门就拿走第 4 个、插到 A 前面；
    /// 排队的写法 B 排在 A 后面，A 拿到槽位交了号它才问槽位。
    /// 判的是状态不是时机：B 的命令起来那一刻排队目录里还剩几个号（A 已交号 ⇒ 0；B 插在 A 前面 ⇒ A 的号还在）。
    /// 不比两边写进 order 的先后：A 交号之后才 exec 命令，机器忙时 B 拿到第 4 个、先写进 order 是常事。
    #[test]
    fn heavy_hands_a_freed_slot_to_whoever_waited_first() {
        use std::io::{BufRead, BufReader};
        use std::process::{Child, Stdio};
        let d = test_home::scratch("heavy-fifo");
        let bin = tool_bin(
            &d,
            &[
                "bash", "sh", "flock", "seq", "sleep", "mkdir", "echo", "cat", "true", "rm",
            ],
        );
        let slots = d.join("state/heavy-slots");
        let queue = slots.join("queue");
        std::fs::create_dir_all(&slots).unwrap();
        // 三个槽位各由一个持锁的子进程占着；关掉它的标准输入就放开。
        let mut holders: Vec<Child> = (1..=3)
            .map(|i| {
                let mut h = Command::new("bash")
                    .args(["-c", "exec 9>\"$0\"; flock 9; echo held; read _"])
                    .arg(slots.join(i.to_string()))
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut line = String::new();
                BufReader::new(h.stdout.as_mut().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                assert_eq!(line, "held\n");
                h
            })
            .collect();
        let order = d.join("order");
        // 起一个等的人，等它说出「排队等」才回（它已经问过一圈、没拿到）。
        // 它的命令（跑在 heavy 的 scrub 与 scope 之后、只用 bash 内建）写一行「名字 排队目录里还剩几个号」。
        let probe =
            r#"set -- "$1"/[0-9]*; if [ -e "$1" ]; then n=$#; else n=0; fi; echo "$0 $n" >> order"#;
        // 判据红在半路时等的人不能留下：沙箱随测试进程删掉，留下的那一份找不到槽位目录、也没了 sleep，空转不停。
        struct Reap(Child);
        impl Drop for Reap {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let waiter = |name: &str, slots: &str| -> Reap {
            let mut c = Reap(
                Command::new(bin.join("bash"))
                    .arg(root().join("tests/scripts/heavy.sh"))
                    .args(["bash", "-c", probe, name])
                    .arg(&queue)
                    .current_dir(&d)
                    .env("PATH", &bin)
                    .env("GATE_STATE_DIR", d.join("state"))
                    .env("HEAVY_SLOTS", slots)
                    .env_remove("HEAVY_HELD")
                    .env_remove("DEVSCHED_JOB")
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap(),
            );
            let mut err = BufReader::new(c.0.stderr.take().unwrap());
            let mut line = String::new();
            while line.trim_end() != format!("heavy: {slots} 个槽位都占着，排队等…") {
                line.clear();
                assert!(
                    err.read_line(&mut line).unwrap() > 0,
                    "{name} 没排队就拿到了槽位（插在先来的前面）"
                );
            }
            std::thread::spawn(move || std::io::copy(&mut err, &mut std::io::sink()));
            c
        };
        let mut a = waiter("A", "3");
        let mut b = waiter("B", "4");
        for h in &mut holders {
            drop(h.stdin.take());
            let _ = h.wait();
        }
        assert!(a.0.wait().unwrap().success());
        assert!(b.0.wait().unwrap().success());
        let got = std::fs::read_to_string(&order).unwrap();
        let mut rows: Vec<&str> = got.lines().collect();
        rows.sort_unstable();
        assert_eq!(rows.len(), 2, "A 与 B 各跑一次：{got:?}");
        assert!(rows[0].starts_with("A "), "A 没跑：{got:?}");
        assert_eq!(
            rows[1], "B 0",
            "B 的命令起来时 A 的号还在排队目录里 ⇒ 后来的 B 抢在先来的 A 前面拿到了槽位"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 本进程的 nice 值再降 10（封顶 19）：判据自己可能就跑在一份降过的重活里。
    fn lowered_nice() -> String {
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let after = &stat[stat.rfind(')').unwrap() + 2..];
        let mine: i32 = after.split(' ').nth(16).unwrap().parse().unwrap();
        (mine + 10).min(19).to_string()
    }

    /// 重活让着人（busy1）：命令跑在 `nice 10`、有 `ionice` 时 io 类是 idle；没有 `nice` / `ionice` 照跑、并说一声。
    /// 读的是命令自己那个进程的 nice 值（`/proc/self/stat` 第 19 格）与 `ionice -p` 的回话，不看脚本怎么写的。
    #[cfg(target_os = "linux")]
    #[test]
    fn heavy_runs_the_command_at_low_cpu_and_io_priority() {
        const BASE: &[&str] = &[
            "bash", "sh", "flock", "seq", "sleep", "mkdir", "echo", "cat", "true", "false", "cut",
        ];
        let d = test_home::scratch("heavy-nice");
        let bin = tool_bin(&d, &[BASE, &["nice", "ionice"]].concat());
        assert!(
            bin.join("nice").exists() && bin.join("ionice").exists(),
            "本机没有 nice / ionice：本条测不了它要测的那一形"
        );
        let probe = "cut -d' ' -f19 /proc/self/stat; ionice -p $$";
        let out = heavy_with_path(&d, &bin, &["bash", "-c", probe]);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut lines = said.lines();
        let want = lowered_nice();
        assert_eq!(
            lines.next(),
            Some(want.as_str()),
            "重活的 nice 值没降 10：{said}"
        );
        assert_eq!(lines.next(), Some("idle"), "重活的 io 类不是 idle：{said}");
        let _ = std::fs::remove_dir_all(&d);

        let d = test_home::scratch("heavy-nonice");
        let bin = tool_bin(&d, BASE);
        let out = heavy_with_path(&d, &bin, &["echo", "still-ran"]);
        let note = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "still-ran",
            "{note}"
        );
        for t in ["nice", "ionice"] {
            assert!(note.contains(t), "没有 {t} 却没说一声：{note}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 有 `systemd-run --user` 的那条路：重活进专用切片 `ccheavy.slice`、切片的 CPU 权重压低（权重要设在切片上：
    /// scope 自己的权重只跟同一个父组里的兄弟比；切片名不带「-」，带了会被拆成嵌套切片、权重落在内层又白设）；
    /// 内存封顶照旧；命令照样跑在 nice 10。替身 `systemd-run` / `systemctl` 记下 argv、照跑 `--` 后面那段。
    #[cfg(target_os = "linux")]
    #[test]
    fn heavy_puts_the_scope_into_a_low_weight_slice() {
        let d = test_home::scratch("heavy-slice");
        let bin = tool_bin(
            &d,
            &[
                "bash", "sh", "flock", "seq", "sleep", "mkdir", "echo", "cat", "true", "false",
                "cut", "nice", "ionice",
            ],
        );
        let log = d.join("calls.log");
        let fake = |name: &str, body: &str| {
            test_home::write_exe(
                &bin.join(name),
                &format!(
                    "#!/bin/bash\necho \"{name} $*\" >> '{}'\n{body}\n",
                    log.display()
                ),
            );
        };
        fake("systemctl", "exit 0");
        fake(
            "systemd-run",
            "while [ $# -gt 0 ] && [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\"",
        );
        let out = heavy_with_path(&d, &bin, &["bash", "-c", "cut -d' ' -f19 /proc/self/stat"]);
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        assert!(
            out.status.success(),
            "{calls}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            lowered_nice(),
            "{calls}"
        );
        // 头一次是探「起不起得了 scope」（`-- true`），起重活的是最后那一次。
        let run = calls
            .lines()
            .rfind(|l| l.starts_with("systemd-run "))
            .unwrap_or_else(|| panic!("没经 systemd-run：{calls}"));
        for want in [
            "--user",
            "--scope",
            "--slice=ccheavy.slice",
            "MemoryHigh=",
            "MemoryMax=",
        ] {
            assert!(run.contains(want), "systemd-run 那一发少了 {want}：{run}");
        }
        assert!(
            calls.lines().any(|l| l
                .starts_with("systemctl --user set-property --runtime ccheavy.slice CPUWeight=")),
            "切片的 CPU 权重没设：{calls}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 这个进程在 user 管理器挪不动的 cgroup 里（登录会话的 session scope）：起 scope 当场失败 ⇒ 不进 scope、照跑那条命令、说一声，
    /// 不随 scope 一起无声退出。
    #[test]
    fn heavy_runs_without_a_scope_when_the_user_manager_cannot_start_one() {
        let d = test_home::scratch("heavy-noscope");
        let bin = tool_bin(
            &d,
            &[
                "bash", "sh", "flock", "seq", "sleep", "mkdir", "echo", "cat", "true", "false",
                "nice", "ionice",
            ],
        );
        let fake = |name: &str, body: &str| {
            test_home::write_exe(&bin.join(name), &format!("#!/bin/bash\n{body}\n"));
        };
        fake("systemctl", "exit 0");
        fake(
            "systemd-run",
            "echo 'Job failed. See \"journalctl -xe\" for details.' >&2; exit 1",
        );
        let out = heavy_with_path(&d, &bin, &["echo", "照跑了"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "照跑了",
            "{err}"
        );
        assert!(err.contains("起不了 user scope"), "没说为什么不封顶：{err}");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            ok.status.success(),
            "git {args:?}：{}",
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// quick-check `--only mobile` 那一趟：输出 · 假 gradlew 收到的参数 · 它看到的那几个并行数变量（没被调就是 None）。
    struct QuickMobile {
        plan: String,
        said: String,
        args: Option<String>,
        env: Option<String>,
    }

    /// 一棵假仓：main 上有一份假 gradlew（记下参数 · 它看得见的变量名 · 并行数变量，写一份三条的 test-results），工作分支上只改 `changed` 那一条。
    /// `envs`：跑 quick-check 时另设（`Some`）或清掉（`None`）的变量；`nproc` 另给一个假的、说 24（判据不随跑它的机器变）。
    fn quick_mobile(tag: &str, changed: &str, envs: &[(&str, Option<&str>)]) -> QuickMobile {
        let d = test_home::scratch(tag);
        git(&d, &["init", "-q", "-b", "main"]);
        exe(
            &d,
            "src/mobile/gradlew",
            "#!/bin/sh\necho \"$@\" > ../../gradlew-args\nenv | cut -d= -f1 > ../../gradlew-env\necho \"RUST_TEST_THREADS=$RUST_TEST_THREADS GATE_VITEST_WORKERS=$GATE_VITEST_WORKERS\" > ../../gradlew-share\nmkdir -p ../../.build/mobile/app/test-results/t\necho '<testsuite name=\"x\" tests=\"3\" failures=\"0\">' > ../../.build/mobile/app/test-results/t/TEST-x.xml\n",
        );
        write(
            &d,
            ".gitignore",
            ".build/\ngradlew-args\ngradlew-env\ngradlew-share\nbin/\n",
        );
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, changed, "changed\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "work"]);
        let script = root().join("tests/scripts/quick-check.sh");
        let bin = d.join("bin");
        exe(&d, "bin/nproc", "#!/bin/sh\necho 24\n");
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let (outer, kept) = outer_session();
        let run_args = |args: &[&str]| {
            let mut cmd = Command::new("bash");
            for k in outer.iter().chain(&kept) {
                cmd.env(k, "outer-session");
            }
            cmd.arg(&script).args(args).env("PATH", &path);
            for (k, v) in envs {
                match v {
                    Some(v) => cmd.env(k, v),
                    None => cmd.env_remove(k),
                };
            }
            cmd.current_dir(&d)
                .env("JAVA_HOME", d.join("no-jdk"))
                .env("ANDROID_HOME", d.join("no-sdk"))
                .env("GRADLE_USER_HOME", d.join("no-gradle"))
                .env("GATE_STATE_DIR", d.join("state"))
                .env_remove("HEAVY_HELD")
                .env_remove("TMUX")
                .env_remove("TMUX_PANE");
            if args == ["--plan"] {
                // 交给调度之前本机那一下（作业外）：写树况、挑好段
                cmd.env_remove("DEVSCHED_JOB");
            } else {
                // 当它已在调度的一趟作业里：被测的快检原地跑、不交给这台装着的调度
                cmd.env("DEVSCHED_JOB", "local:1");
            }
            cmd.output().unwrap()
        };
        let plan = String::from_utf8_lossy(&run_args(&["--plan"]).stdout).into_owned();
        let out = run_args(&["--only", "mobile"]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let args = std::fs::read_to_string(d.join("gradlew-args")).ok();
        // 被测那一侧（gradle）看不见外面会话的变量，判据输入照到。
        if let Ok(seen) = std::fs::read_to_string(d.join("gradlew-env")) {
            let seen: BTreeSet<&str> = seen.lines().collect();
            let left: Vec<&String> = outer.iter().filter(|k| seen.contains(k.as_str())).collect();
            assert!(
                left.is_empty(),
                "quick-check 起的 gradle 看见了外面会话的变量：{left:?}"
            );
            let lost: Vec<&String> = kept.iter().filter(|k| !seen.contains(k.as_str())).collect();
            assert!(lost.is_empty(), "判据输入没传到 gradle：{lost:?}");
        }
        let env = std::fs::read_to_string(d.join("gradlew-share")).ok();
        let _ = std::fs::remove_dir_all(&d);
        QuickMobile {
            plan,
            said,
            args,
            env,
        }
    }

    #[test]
    fn quick_check_runs_the_mobile_suite_only_when_mobile_inputs_changed() {
        // 改到手机读的金样 ⇒ 跑：经 gradle、带 --no-daemon，ktlint · detekt · 单测都在，条数读得出来。
        for changed in [
            "tests/__fixtures__/history-list.golden.json",
            "src/mobile/app/src/main/kotlin/X.kt",
        ] {
            let QuickMobile {
                plan, said, args, ..
            } = quick_mobile("mobile-run", changed, &[]);
            assert!(
                plan.contains(&format!("MOBILE: 跑 —— 改到 {changed}")),
                "{plan}"
            );
            let args = args.unwrap_or_else(|| panic!("改到 {changed} 却没调 gradle：{said}"));
            for want in [
                "--no-daemon",
                "ktlintCheck",
                "detektDebug",
                "testDebugUnitTest",
            ] {
                assert!(
                    args.split_whitespace().any(|a| a == want),
                    "gradle 少了 {want}：{args}"
                );
            }
            assert!(said.contains("3 条"), "条数没读出来：{said}");
            assert!(said.trim_end().contains("QUICK: OK"), "{said}");
        }
        // 没改到 ⇒ 跳过，并说一声；gradle 一次都没调。
        let QuickMobile {
            plan, said, args, ..
        } = quick_mobile("mobile-skip", "src/frontend/ui/x.ts", &[]);
        assert!(plan.contains("MOBILE: 不跑"), "{plan}");
        assert!(args.is_none(), "没改到手机读的东西却调了 gradle：{said}");
        assert!(
            said.contains("不跑：相对 main 的改动没有一条落在它读的面上"),
            "跳过了却没说：{said}"
        );
        assert!(said.trim_end().contains("QUICK: OK"), "{said}");
    }

    /// ★ quick-check 的 cargo 逐条耗时：测试程序带 `--report-time` 跑（runner 给它 RUSTC_BOOTSTRAP=1，编译那一步看不见），
    /// 逐条 `test 名 ... ok <秒>` 抽进 `.build/quick-check/cargo-times-<段>.tsv`（只跑一段时带段名）：四列（秒 · 段 · 测试程序 · 名）、从慢到快；
    /// 收尾那一行印最慢三条。假仓 ＋ 假 cargo（照 libtest 的样子印两个测试程序、五条），只跑后端那一段。
    #[test]
    fn quick_check_keeps_cargo_test_times_slowest_first() {
        let d = test_home::scratch("cargo-times");
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, "src/backend/lib.rs", "\n");
        write(
            &d,
            ".gitignore",
            ".build/\nbin/\ncargo-args\ncargo-runner\n",
        );
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, "src/backend/lib.rs", "// changed\n");
        git(&d, &["commit", "-q", "-am", "work"]);
        exe(
            &d,
            "bin/cargo",
            "#!/bin/sh\necho \"$@\" > ../../cargo-args\nenv | grep '^CARGO_TARGET_.*_RUNNER=' > ../../cargo-runner\ncat <<'OUT'\n     Running unittests lib.rs (../../.build/backend/debug/deps/cc_monitor_backend-0123456789abcdef)\n\nrunning 4 tests\ntest a::quick ... ok <0.002s>\ntest a::slow ... ok <3.250s>\ntest b::mid ... ok <0.400s>\ntest b::slower ... ok <12.000s>\n\ntest result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.01s\n\n     Running unittests main.rs (../../.build/backend/debug/deps/ccm-89abcdef01234567)\n\nrunning 1 test\ntest cli::one ... ok <1.500s>\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.50s\nOUT\n",
        );
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        write_tree_facts(&d);
        let out = Command::new("bash")
            .arg(root().join("tests/scripts/quick-check.sh"))
            .args(["--only", "backend"])
            .env("PATH", &path)
            .env("GATE_STATE_DIR", d.join("state"))
            // 当它已在调度的一趟作业里：重活不交给这台装着的调度
            .env("DEVSCHED_JOB", "local:1")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .current_dir(&d)
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let args = std::fs::read_to_string(d.join("cargo-args")).unwrap_or_default();
        let runner = std::fs::read_to_string(d.join("cargo-runner")).unwrap_or_default();
        let times = std::fs::read_to_string(d.join(".build/quick-check/cargo-times-backend.tsv"))
            .unwrap_or_default();
        let _ = std::fs::remove_dir_all(&d);
        assert!(
            guard_core::find_pinned(&args, "-- -Z unstable-options --report-time").is_ok(),
            "测试程序没带 --report-time：{args}\n{said}"
        );
        assert!(
            runner.trim_end().ends_with("_RUNNER=env RUSTC_BOOTSTRAP=1"),
            "runner 没给测试程序 RUSTC_BOOTSTRAP：{runner:?}"
        );
        assert_eq!(
            times,
            "12.000\tbackend\tcc_monitor_backend\tb::slower\n\
             3.250\tbackend\tcc_monitor_backend\ta::slow\n\
             1.500\tbackend\tccm\tcli::one\n\
             0.400\tbackend\tcc_monitor_backend\tb::mid\n\
             0.002\tbackend\tcc_monitor_backend\ta::quick\n",
            "{said}"
        );
        assert!(
            said.contains("最慢：b::slower 12.000s · a::slow 3.250s · cli::one 1.500s"),
            "{said}"
        );
        assert!(said.trim_end().contains("QUICK: OK"), "{said}");
    }

    /// 写一份可执行的替身（缺的上层目录先建）：经 `write_exe` —— 本进程里从没有它的写端，随后被起不撞 ETXTBSY。
    fn exe(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        test_home::write_exe(&p, text);
    }

    /// 一棵假仓：main 之上的工作分支改了后端 · 手机各一份；`bin/cargo`、`node_modules/.bin/{tsc,vitest}`、`src/mobile/gradlew`
    /// 都是假的，每被调一次往 `calls` 记一行「谁 · 首个参数」；假门禁入口 `tests/scripts/gate.sh` 记「gate <点到的格>」。
    /// 另有一份 `tests/devsched/node/thread_cap.rs`（线程线那一段照这组文件挑测试目标）。
    fn fake_quick_repo(tag: &str) -> PathBuf {
        let d = test_home::scratch(tag);
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, "src/backend/lib.rs", "\n");
        // 壳那棵只要目录在（几步先 cd 进去）
        write(&d, "src/frontend/shell/.keep", "");
        // 开发调度那棵同样只要目录在（fmt-devsched · devsched · clippy-devsched 先 cd 进去）
        write(&d, "src/devsched/.keep", "");
        // 线程线那一段照这组文件挑测试目标（一份一条）
        write(
            &d,
            "tests/devsched/node/thread_cap.rs",
            "#[test]\nfn x() {}\n",
        );
        // 门禁入口（假的）：rest 里交给门禁的那几格一并交到这里；记一行「gate <点到的格>」，每格印一条过
        exe(
            &d,
            "tests/scripts/gate.sh",
            &format!(
                "#!/bin/sh\necho \"gate $GATE_ONLY\" >> '{}'\nfor c in $GATE_ONLY; do echo \"$c: 1 passed\"; done\necho 'GATE: PARTIAL'\n",
                d.join("calls").display()
            ),
        );
        write(
            &d,
            ".gitignore",
            ".build/\nbin/\nnode_modules/\ncalls\nhome/\n",
        );
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, "src/backend/lib.rs", "// changed\n");
        write(&d, "src/mobile/app/src/main/kotlin/X.kt", "changed\n");
        // 调度那棵也改到 ⇒ devsched 那几格挑上：devsched-line 那一段与 rest 里调度那三步照挑跑
        write(&d, "src/devsched/.keep", "changed\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "work"]);
        let calls = d.join("calls");
        let rec = |who: &str| format!("echo \"{who} $1\" >> '{}'\n", calls.display());
        exe(
            &d,
            "bin/cargo",
            &format!(
                "#!/bin/sh\n{}[ \"$1\" = test ] && echo 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'\n[ \"$1\" = metadata ] && echo '{{\"packages\":[{{\"name\":\"cc-monitor-backend\"}}]}}'\nexit 0\n",
                rec("cargo")
            ),
        );
        exe(
            &d,
            "node_modules/.bin/tsc",
            &format!("#!/bin/sh\n{}", rec("tsc")),
        );
        // 装过了：npm 装完写的那份在（假仓没有 package-lock.json，不重装）
        write(&d, "node_modules/.package-lock.json", "{}\n");
        // 照 vitest 收尾那一行印条数：快检读得到跑了几条
        exe(
            &d,
            "node_modules/.bin/vitest",
            &format!("#!/bin/sh\n{}echo ' Tests  1 passed (1)'\n", rec("vitest")),
        );
        exe(
            &d,
            "src/mobile/gradlew",
            &format!(
                "#!/bin/sh\n{}mkdir -p ../../.build/mobile/app/test-results/t\necho '<testsuite name=\"x\" tests=\"3\" failures=\"0\">' > ../../.build/mobile/app/test-results/t/TEST-x.xml\n",
                rec("gradle")
            ),
        );
        // 假 rustc：sysroot 指到假仓里一份装了 Windows 目标的（win-check 那一格看它判目标装没装；判据不随跑它的机器变）
        std::fs::create_dir_all(d.join("sysroot/lib/rustlib/x86_64-pc-windows-gnu")).unwrap();
        exe(
            &d,
            "bin/rustc",
            &format!(
                "#!/bin/sh\ncase \"$1\" in --print) echo '{}' ;; -vV) echo 'host: x86_64-unknown-linux-gnu' ;; esac\nexit 0\n",
                d.join("sysroot").display()
            ),
        );
        d
    }

    /// 在假仓里跑一趟 quick-check（`args` 照给）。回整趟输出。
    fn run_fake_quick(d: &Path, args: &[&str]) -> String {
        run_fake_quick_with(d, args, &[])
    }

    /// 同上，另设 `envs` 里那几个变量（外面会话带进来的）。
    fn run_fake_quick_with(d: &Path, args: &[&str], envs: &[(&str, &str)]) -> String {
        // 交给调度之前本机那一下：作业外写好树况（已挪走 .git 的那棵是在编译机上，树况早已写好）
        if d.join(".git").exists() {
            write_tree_facts(d);
        }
        // 这台装着的 devsched 不进 PATH：整趟快检在作业里也交给调度，判据要原地跑就得看不见它（要交的那几条在假仓 bin/ 里放假的）
        let path = std::iter::once(d.join("bin"))
            .chain(
                std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                    .filter(|p| !p.join("devsched").exists()),
            )
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":");
        let mut cmd = Command::new("bash");
        cmd.arg(root().join("tests/scripts/quick-check.sh"))
            .args(args)
            .env("PATH", &path)
            .env("HOME", d.join("home"))
            .env("JAVA_HOME", d.join("no-jdk"))
            .env("ANDROID_HOME", d.join("no-sdk"))
            .env("GRADLE_USER_HOME", d.join("no-gradle"))
            .env("GATE_STATE_DIR", d.join("state"))
            .env_remove("HEAVY_HELD")
            // 当它已在调度的一趟作业里 ⇒ 快检原地整趟跑、heavy 直接跑；判据不随跑它的机器装没装调度变。要交给调度的那条经 `envs` 给空值盖掉
            .env("DEVSCHED_JOB", "local:1")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .envs(envs.iter().copied())
            .current_dir(d);
        let out = cmd.output().unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    }

    /// ★ 直接敲快检（不在作业里）、PATH 上有 devsched ⇒ 照 `--segs` 印的清单交给它：挑上的重段各带 need、rest、static · win-check 各一行（照环境声明的能力挑台）、只本机的 devsched-line 一行；
    /// 快检自己一格都不原地跑，末行照 devsched 的退出码说 `QUICK:`，整趟输出落 `.build/quick-check/`。
    /// 带着 `DEVSCHED_JOB`（整趟被套进了一趟作业里）⇒ 照样交，由调度当场退 2 说别套。
    #[test]
    fn quick_check_hands_its_segments_to_devsched() {
        let d = fake_quick_repo("qc-segs");
        let seen = d.join("segs-seen");
        exe(
            &d,
            "bin/devsched",
            &format!(
                "#!/bin/sh\n[ \"$1\" = --segs ] || exit 2\ncp \"$2\" '{}'\necho '[backend] QUICK: OK'\necho '[devsched] 分段：backend 退 1' >&2\nexit ${{FAKE_RC:-0}}\n",
                seen.display()
            ),
        );
        let calls = || std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        let not_in_job = ("DEVSCHED_JOB", "");
        let printed = run_fake_quick(&d, &["--segs"]);
        let said = run_fake_quick_with(&d, &[], &[not_in_job]);
        let list = std::fs::read_to_string(&seen).unwrap_or_default();
        assert_eq!(list, printed, "交给调度的就是 --segs 印的那一份：{said}");
        for want in [
            // 跑到 gate-affected/plan.py 的两段要 python ≥ 3.11（tomllib）
            "backend cpus=8 mem=6 need=cargo,tmuxnew,python311 build=.build/backend -- bash tests/scripts/quick-check.sh --only backend",
            "vitest cpus=4 mem=4 need=nodejs,tmux,python311,bwrap build=.build/vitest -- bash tests/scripts/quick-check.sh --only vitest",
            "mobile cpus=8 mem=8 need=jdk,android,cargo build=.build/mobile -- env GRADLE_OPTS=-Dorg.gradle.workers.max=8 bash tests/scripts/quick-check.sh --only mobile",
            // rest 里与门禁同名的格交给 gate.sh，它起测试格进无网沙箱 ⇒ 要 bwrap
            "rest cpus=8 mem=6 need=cargo,nodejs,tmuxnew,gui,bwrap build=.build/shell,.build/backend,.build/devsched -- bash tests/scripts/quick-check.sh --only rest",
            // 只读文本的几格与 Windows 目标的编译核对照环境声明在编译机上跑；只有线程线那一段只本机
            "static cpus=2 mem=2 need=shellcheck,python311 build=.build/static -- bash tests/scripts/quick-check.sh --only static",
            "win-check cpus=4 mem=4 need=cargo,wingnu build=.build/backend,.build/shell -- bash tests/scripts/quick-check.sh --only win-check",
            "devsched-line local cpus=4 mem=3 build=.build/devsched -- bash tests/scripts/quick-check.sh --only devsched-line",
        ] {
            assert!(
                list.lines().any(|l| l == want),
                "清单里没有「{want}」：\n{list}"
            );
        }
        // 测试不往仓工作树写（worktree-ro.sh）单起一段：要 bwrap · strace，加上挑上那几段要的（backend 挑上了 ⇒ 带 python311）
        let shell = list.lines().any(|l| {
            l == "shell cpus=8 mem=6 need=cargo,gui,tmuxnew,python311 build=.build/shell -- bash tests/scripts/quick-check.sh --only shell"
        });
        let ro = format!(
            "worktree-ro cpus=8 mem=6 need=bwrap,strace,cargo,tmuxnew,python311,{}nodejs,tmux build=.build/worktree-ro -- bash tests/scripts/quick-check.sh --only worktree-ro",
            if shell { "gui," } else { "" }
        );
        assert!(
            list.lines().any(|l| l == ro),
            "清单里没有「{ro}」：\n{list}"
        );
        assert_eq!(calls(), "", "交给调度了，快检自己却原地跑了：{said}");
        assert!(said.contains("分段交给开发调度"), "{said}");
        assert!(
            said.trim_end().ends_with("QUICK: OK  —— 可以排队跑门禁"),
            "{said}"
        );
        // 整趟输出落在快检说的那一份 log 里
        let log = said
            .split("整趟输出 ")
            .nth(1)
            .and_then(|s| s.lines().next())
            .unwrap_or_else(|| panic!("没说整趟输出落在哪：{said}"));
        assert!(log.starts_with(".build/quick-check/"), "{log}");
        assert!(
            std::fs::read_to_string(d.join(log))
                .unwrap_or_default()
                .contains("[backend] QUICK: OK"),
            "{log}"
        );
        // 调度那边红 ⇒ 末行 QUICK: 红，带上调度收尾那一句
        let said = run_fake_quick_with(&d, &[], &[not_in_job, ("FAKE_RC", "1")]);
        assert!(
            said.trim_end()
                .ends_with("QUICK: 红 —— [devsched] 分段：backend 退 1"),
            "{said}"
        );
        // 整趟套在一趟作业里（`devsched -- bash quick-check.sh`）⇒ 照样交给调度（由它当场退 2 说别套），自己一格都不原地跑
        let _ = std::fs::remove_file(&seen);
        let _ = std::fs::remove_file(d.join("calls"));
        let said = run_fake_quick_with(&d, &[], &[("DEVSCHED_JOB", "local:1")]);
        assert!(seen.exists(), "作业里的整趟快检没交给调度：{said}");
        assert!(!guard_core::contains_word(&calls(), "cargo test"), "{said}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 单段 `--only <段>` 直接敲（不在作业里）、PATH 上有 devsched ⇒ 也交给 `devsched --segs`：清单只有那一段，
    /// 那一行就是 `--segs` 印的那一行（带它的 need）；快检自己不原地跑那一段（不然手机那段在沙箱家里起 heavy.sh → devsched，找不到主机表）。
    /// 带着 `DEVSCHED_JOB` ⇒ 原地跑那一段、不起 devsched。
    #[test]
    fn quick_check_one_segment_outside_a_job_goes_through_devsched() {
        let d = fake_quick_repo("qc-only-segs");
        let seen = d.join("segs-seen");
        let args = d.join("devsched-args");
        exe(
            &d,
            "bin/devsched",
            &format!(
                "#!/bin/sh\necho \"$@\" > '{}'\n[ \"$1\" = --segs ] || exit 2\ncp \"$2\" '{}'\necho '[mobile] QUICK: OK'\nexit 0\n",
                args.display(),
                seen.display()
            ),
        );
        let calls = || std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        let printed = run_fake_quick(&d, &["--segs"]);
        let mobile = printed
            .lines()
            .find(|l| l.starts_with("mobile "))
            .unwrap_or_else(|| panic!("--segs 没印 mobile 那一行：{printed}"))
            .to_owned();
        assert!(
            mobile.contains(" cpus=8 mem=8 need=jdk,android,cargo "),
            "{mobile}"
        );
        let said = run_fake_quick_with(&d, &["--only", "mobile"], &[("DEVSCHED_JOB", "")]);
        let got = std::fs::read_to_string(&args).unwrap_or_default();
        assert_eq!(
            got.split_whitespace().next(),
            Some("--segs"),
            "单段没交给调度（devsched 收到「{got}」）：{said}"
        );
        let list = std::fs::read_to_string(&seen).unwrap_or_default();
        assert_eq!(
            list,
            format!("{mobile}\n"),
            "清单只该有 mobile 那一行：{said}"
        );
        assert_eq!(calls(), "", "交给调度了，快检自己却原地跑了：{said}");
        assert!(
            said.trim_end().ends_with("QUICK: OK  —— 可以排队跑门禁"),
            "{said}"
        );
        // 已在一趟作业里 ⇒ 原地跑那一段，不起 devsched
        let _ = std::fs::remove_file(&args);
        let said = run_fake_quick_with(&d, &["--only", "mobile"], &[("DEVSCHED_JOB", "local:1")]);
        assert!(!args.exists(), "作业里又起了 devsched：{said}");
        assert!(guard_core::contains_word(&calls(), "gradle"), "{said}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 跑 `tests/scripts/test-fails.py`（认测试输出里各条失败的那一份认法），喂 `text`，回它印的各行（排好序）。
    fn test_fails_on(tag: &str, text: &str) -> Vec<String> {
        let d = test_home::scratch(tag);
        let f = d.join("out.txt");
        std::fs::write(&f, text).unwrap();
        let out = Command::new("python3")
            .arg("-I")
            .arg(root().join("tests/scripts/test-fails.py"))
            .arg(&f)
            .output()
            .unwrap();
        let mut got: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_owned)
            .collect();
        got.sort();
        let _ = std::fs::remove_dir_all(&d);
        got
    }

    /// ★ 认失败只一份（test-fails.py）：cargo 与 vitest 的单条失败照认，另认整份文件载不进来（` FAIL <文件>` 没有子项）·
    /// 未处理错误（`Unhandled Rejection` 一类）· 一个包编不过 · 测试程序被信号杀掉；一条一行 `<ro|->\t<名>`，名里带错误头一行。
    #[test]
    fn test_fails_names_file_level_unhandled_and_build_failures() {
        let rule = "⎯".repeat(20);
        let vitest = format!(
            "{rule} Failed Suites 1 {rule}\n\n FAIL  |node| tests/frontend/ui/a.vitest.ts [ tests/frontend/ui/a.vitest.ts ]\n\
             Error: Failed to load url ./nope (resolved id: ./nope). Does the file exist?\n ❯ loadAndTransform x.js:1:1\n\n{rule}[1/1]⎯\n\n\
             {rule} Failed Tests 1 {rule}\n\n FAIL  |node| tests/frontend/ui/c.vitest.ts > 套件 > 一条\nAssertionError: expected 1 to be 2\n{rule}[1/1]⎯\n\n\
             {rule} Unhandled Errors {rule}\n\nVitest caught 1 unhandled error during the test run.\n\n\
             {rule} Unhandled Rejection {rule}\nTypeError: boom is not a function\n ❯ tests/frontend/ui/b.ts:3:9\n\n\
             This error originated in \"tests/frontend/ui/b.vitest.ts\" test file.\n{rule}\n"
        );
        assert_eq!(
            test_fails_on("tf-vitest", &vitest),
            vec![
                "-\ttests/frontend/ui/a.vitest.ts（文件载不进来：Error: Failed to load url ./nope (resolved id: ./nope). Does the file exist?）".to_owned(),
                "-\ttests/frontend/ui/c.vitest.ts > 套件 > 一条".to_owned(),
                "-\t未处理错误：TypeError: boom is not a function（tests/frontend/ui/b.vitest.ts）".to_owned(),
            ],
            "vitest 那几形没认全"
        );
        let cargo = "   Compiling foo v0.1.0\nerror[E0425]: cannot find value `x` in this scope\n --> （位置略）\n\n\
             error: could not compile `foo` (lib test) due to 1 previous error\n\
             ---- a::b stdout ----\n建探针目录: Os { code: 30, kind: ReadOnlyFilesystem }\n\nfailures:\n    a::b\n\n\
             error: test failed, to rerun pass `-p bar --lib`\n\nCaused by:\n  process didn't exit successfully: `/t/debug/deps/bar-0123abcd` (signal: 11, SIGSEGV: invalid memory reference)\n";
        assert_eq!(
            test_fails_on("tf-cargo", cargo),
            vec![
                "-\t测试程序被信号杀了：bar（signal: 11, SIGSEGV: invalid memory reference）"
                    .to_owned(),
                "-\t编不过：foo：error[E0425]: cannot find value `x` in this scope".to_owned(),
                "ro\ta::b".to_owned(),
            ],
            "cargo 那几形没认全"
        );
    }

    /// ★ 快检与 worktree-ro.sh 认失败都走 test-fails.py 那一份，worktree-ro.sh 里不再自带一份认法。
    #[test]
    fn quick_check_and_worktree_ro_share_one_failure_reader() {
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        let wro = std::fs::read_to_string(root().join("tests/scripts/worktree-ro.sh")).unwrap();
        for (who, text) in [("quick-check.sh", &qc), ("worktree-ro.sh", &wro)] {
            assert!(
                guard_core::contains_word(text, "test-fails.py"),
                "{who} 认失败没走 test-fails.py"
            );
        }
        assert!(
            !guard_core::contains_word(&wro, "re.finditer"),
            "worktree-ro.sh 里还自带一份认失败的正则"
        );
    }

    /// ★ worktree-ro.sh 的后端 · 壳两段在只读挂载里经 test-shards.py 起（编一回、照这一段自己那份耗时表分组并起）：
    /// 那一行整行钉住，表在 `.build/worktree-ro/`、不跟快检那两份打架；挂载里不再有直接起 `cargo test` 的行。
    #[test]
    fn worktree_ro_cargo_segments_go_through_test_shards() {
        let wro = std::fs::read_to_string(root().join("tests/scripts/worktree-ro.sh")).unwrap();
        guard_core::pin_line(
            &wro,
            r#"shell | backend) ro "$trace" env CARGO_TARGET_DIR="$out/target-$s" python3 -I "$root/tests/scripts/test-shards.py" cargo "$(tree_of "$s")" "$out/test-shards-$s.tsv" >"$log" 2>&1 ;;"#,
        )
        .unwrap_or_else(|e| panic!("worktree-ro.sh 后端 · 壳两段不是经 test-shards.py 的那一行：{e}"));
        let direct: Vec<&str> = wro
            .lines()
            .filter(|l| l.contains("ro \"$trace\"") && l.contains("cargo test"))
            .collect();
        assert!(
            direct.is_empty(),
            "worktree-ro.sh 里还在只读挂载里直接起 cargo test：{direct:?}"
        );
    }

    /// ★ 分段那一段在编译机上红了，段尾印出的整份记录（夹在两行记号之间）由本机交调度那一处写回 `.build/quick-check/` 下
    /// 那一段说的同一个路径，不进终端与整趟记录；本机已有那一份（本机跑的）⇒ 不动它。
    #[test]
    fn a_red_segments_whole_log_comes_back_beside_the_run_log() {
        let d = fake_quick_repo("qc-seg-pull");
        exe(
            &d,
            "bin/devsched",
            "#!/bin/sh\n\
             echo '[rest] ════ 整份输出起 .build/quick-check/20990101-000000-rest.log'\n\
             echo '[rest] 原文第一行'\necho '[mobile] 别的段照常一行'\necho '[rest] 原文第二行'\n\
             echo '[rest] ════ 整份输出止 .build/quick-check/20990101-000000-rest.log'\n\
             echo '[mobile] ════ 整份输出起 .build/quick-check/20990101-000000-mobile.log'\necho '[mobile] 那台的'\n\
             echo '[mobile] ════ 整份输出止 .build/quick-check/20990101-000000-mobile.log'\n\
             echo '[rest] QUICK: 红 —— devsched'\necho '[devsched] 分段：rest 退 1'\nexit 1\n",
        );
        std::fs::create_dir_all(d.join(".build/quick-check")).unwrap();
        std::fs::write(
            d.join(".build/quick-check/20990101-000000-mobile.log"),
            "本机的\n",
        )
        .unwrap();
        let said = run_fake_quick_with(&d, &[], &[("DEVSCHED_JOB", "")]);
        assert_eq!(
            std::fs::read_to_string(d.join(".build/quick-check/20990101-000000-rest.log"))
                .unwrap_or_default(),
            "原文第一行\n原文第二行\n",
            "那一段的整份记录没写回本机：{said}"
        );
        assert_eq!(
            std::fs::read_to_string(d.join(".build/quick-check/20990101-000000-mobile.log"))
                .unwrap_or_default(),
            "本机的\n",
            "本机已有的那一份被盖了：{said}"
        );
        let log = said
            .split("整趟输出 ")
            .nth(1)
            .and_then(|s| s.lines().next())
            .unwrap_or_else(|| panic!("没说整趟输出落在哪：{said}"));
        let whole = std::fs::read_to_string(d.join(log)).unwrap_or_default();
        for (who, text) in [("快检印出的", &said), ("整趟记录", &whole)] {
            assert!(
                !guard_core::contains_word(text, "原文第一行"),
                "整份记录进了{who}：{text}"
            );
            assert!(
                guard_core::contains_word(text, "别的段照常一行"),
                "别的段的行没进{who}：{text}"
            );
        }
        assert!(
            said.trim_end()
                .ends_with("QUICK: 红 —— [devsched] 分段：rest 退 1"),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 编译机印回来的记号行是那台说了算的：路径不是快检自己起名的那一形（`.build/quick-check/<日期>-<时刻>[-<段>].log`）
    /// ⇒ 不当记号，不写任何文件、不起任何命令，那几行照旧进终端与整趟记录。
    #[test]
    fn a_forged_whole_log_mark_runs_nothing_and_writes_nothing() {
        let d = fake_quick_repo("qc-seg-forged");
        // 命令里不带 `/`（相对快检起它的仓根）：照旧那一形的路径限得住斜杠，限不住这几样
        let boom = d.join("boom");
        let forged = [
            ".build/quick-check/x$(touch boom).log".to_owned(),
            ".build/quick-check/x\";touch boom;\".log".to_owned(),
            ".build/quick-check/x`touch boom`.log".to_owned(),
            ".build/quick-check/..".to_owned(),
            ".build/quick-check/evil.sh".to_owned(),
        ];
        let mut script = String::from("#!/bin/sh\n");
        for (i, p) in forged.iter().enumerate() {
            script += &format!(
                "cat <<'EOF'\n[rest] ════ 整份输出起 {p}\n[rest] 伪造的第 {i} 行\n[rest] ════ 整份输出止 {p}\nEOF\n"
            );
        }
        script += "echo '[devsched] 分段：rest 退 1'\nexit 1\n";
        exe(&d, "bin/devsched", &script);
        let said = run_fake_quick_with(&d, &[], &[("DEVSCHED_JOB", "")]);
        assert!(!boom.exists(), "记号行里的命令被执行了：{said}");
        // `.build/quick-check/` 下只该有这一趟自己的整趟记录（<日期>-<时刻>.log）
        let own = |name: &str| {
            let b = name.as_bytes();
            b.len() == 19
                && name.is_char_boundary(15)
                && name[15..] == *".log"
                && b[8] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| i == 8 || i >= 15 || c.is_ascii_digit())
        };
        let stray: Vec<String> =
            guard_core::scan_tree_excluding(&d.join(".build/quick-check"), &[], &[])
                .into_iter()
                .filter_map(|(p, _)| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .filter(|n| !own(n))
                .collect();
        assert!(stray.is_empty(), "记号行写出了文件：{stray:?}");
        for i in 0..forged.len() {
            let line = format!("[rest] 伪造的第 {i} 行");
            assert!(
                said.lines().any(|l| l == line),
                "伪造记号里的行没照旧进终端：{said}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 认法（test-fails.py）自己挂了，快检照实说一行「test-fails.py 自己出错：<头一行>」再退回挑行，不静默。
    #[test]
    fn a_broken_failure_reader_says_so() {
        let d = fake_quick_repo("qc-reader-broken");
        exe(&d, "bin/cargo", "#!/bin/sh\necho '那一条红了'\nexit 1\n");
        exe(
            &d,
            "bin/python3",
            "#!/bin/sh\necho 'SyntaxError: 认法坏了' >&2\nexit 1\n",
        );
        let said = run_fake_quick(&d, &["--only", "devsched-line"]);
        assert!(
            said.lines()
                .any(|l| l.trim() == "test-fails.py 自己出错：SyntaxError: 认法坏了"),
            "认法挂了却没说：{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 在一趟作业里只跑一段、红了 ⇒ 段尾把这一段的整份记录夹在两行记号之间印出来（记号上是它说的「整趟输出」那个路径）。
    #[test]
    fn a_red_segment_in_a_job_prints_its_whole_log_between_marks() {
        let d = fake_quick_repo("qc-seg-mark");
        exe(
            &d,
            "bin/cargo",
            "#!/bin/sh\necho '编译机上那一条的原文'\nexit 1\n",
        );
        let said =
            run_fake_quick_with(&d, &["--only", "devsched-line"], &[("DEVSCHED_JOB", "n:1")]);
        let log = said
            .split("整趟输出 ")
            .nth(1)
            .and_then(|s| s.lines().next())
            .unwrap_or_else(|| panic!("没说整趟输出落在哪：{said}"))
            .to_owned();
        let open = format!("════ 整份输出起 {log}");
        let close = format!("════ 整份输出止 {log}");
        let lines: Vec<&str> = said.lines().collect();
        let a = lines.iter().position(|l| *l == open);
        let b = lines.iter().position(|l| *l == close);
        let (Some(a), Some(b)) = (a, b) else {
            panic!("红了没把整份记录夹在记号之间印出来：{said}");
        };
        assert!(a < b, "{said}");
        let body = lines[a + 1..b].join("\n") + "\n";
        assert_eq!(
            body,
            std::fs::read_to_string(d.join(&log)).unwrap_or_default(),
            "印出来的不是那一份整份记录"
        );
        assert!(
            lines[a + 1..b].iter().any(|l| *l == "编译机上那一条的原文"),
            "{body}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 段尾跑生成物那一格（generated-drift.sh 导壳的线上类型、要编壳 ⇒ 要 gui）的各段，`--segs` 印的那一行 need 里都有 gui：
    /// 不然派到没 gui 的台，那一格判不了、整段红。
    #[test]
    fn segments_that_check_generated_at_their_tail_declare_gui() {
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        let open = "\n  case \"$only\" in ";
        let at = guard_core::find_pinned(&qc, open)
            .unwrap_or_else(|e| panic!("quick-check.sh 里找不到段尾那一处 case：{e}"));
        let tail = &qc[at + open.len()..];
        let arm = tail.lines().next().unwrap_or_default();
        let (names, run) = arm.split_once(')').expect("case 那一行没有 )");
        assert_eq!(
            run.split_whitespace().next(),
            Some("generated_step"),
            "段尾那一处 case 跑的不是 generated_step：{arm}"
        );
        let names: Vec<&str> = names.split('|').map(str::trim).collect();
        assert!(!names.is_empty(), "段尾一段都不跑生成物：{arm}");
        let d = fake_quick_repo("qc-gen-gui");
        let printed = run_fake_quick(&d, &["--segs"]);
        for name in names {
            let line = printed
                .lines()
                .find(|line| line.split_whitespace().next() == Some(name))
                .unwrap_or_else(|| panic!("--segs 没印 {name} 那一行：{printed}"));
            let need = line
                .split_whitespace()
                .find_map(|w| w.strip_prefix("need="))
                .unwrap_or_default();
            assert!(
                need.split(',').any(|c| c == "gui"),
                "{name} 段段尾跑生成物（要编壳、要 gui），--segs 那一行 need 里没 gui：{line}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 交给调度那一趟中途被 Ctrl-C（整个进程组收到 INT）⇒ 段清单 `.build/quick-check/*.segs` 不留下。
    #[test]
    fn quick_check_interrupted_while_handed_to_devsched_leaves_no_segs_list() {
        use std::os::unix::process::CommandExt;
        let d = fake_quick_repo("qc-segs-int");
        // 假 devsched 记下交给它的段清单路径，再一直等着被打断
        let started = d.join("devsched-started");
        exe(
            &d,
            "bin/devsched",
            &format!(
                "#!/bin/sh\nprintf '%s' \"$2\" > '{0}.tmp' && mv '{0}.tmp' '{0}'\nsleep 30\nexit 0\n",
                started.display()
            ),
        );
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = Command::new("bash")
            .arg(root().join("tests/scripts/quick-check.sh"))
            .env("PATH", &path)
            .env("HOME", d.join("home"))
            .env("DEVSCHED_JOB", "")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .current_dir(&d)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        for _ in guard_core::wall::rounds() {
            if started.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let pgid = format!("-{}", child.id());
        let list = std::fs::read_to_string(&started).ok();
        let _ = Command::new("kill")
            .args([if list.is_some() { "-INT" } else { "-KILL" }, "--", &pgid])
            .status();
        let _ = child.wait();
        let list = list.expect("判不了：快检一直没把段清单交给假 devsched");
        let list = Path::new(&list);
        assert!(
            list.is_absolute() && list.parent() == Some(d.join(".build/quick-check").as_path()),
            "判不了：交出去的段清单不在 .build/quick-check 下：{}",
            list.display()
        );
        assert!(
            !list.exists(),
            "Ctrl-C 之后段清单留下了：{}",
            list.display()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 线程线那几条（快检 devsched-line 段的 `--test` · 门禁 devsched 格的 `--skip`）两份脚本都照同一组文件
    /// `tests/devsched/node/thread_cap*.rs` 现列，哪一份都不手写名单（测试改名 · 新加一条不用跟着改脚本）；
    /// 快检循环这组文件拼 `--test`；门禁 devsched 格的 `--skip` 只从 `gate_devsched_line_tests`（读这组文件）来；
    /// 两份脚本里都不出现这组文件的测试目标名（`--test <名>`）· 测试函数名的字面。
    /// 那组文件至少两份、每份至少一条 `#[test]`（人群塌了 ⇒ 两份脚本照空集跑、跳过落空）。
    #[test]
    fn thread_line_tests_are_listed_from_the_thread_cap_files() {
        const STEM: &str = "thread_cap";
        let line_files = format!("tests/devsched/node/{STEM}*.rs");
        // 那组文件：测试目标名（文件名去 .rs）与各条测试函数名
        let node = root().join("tests/devsched/node");
        let files = guard_core::scan_tree_excluding(&node, &["rs"], &[]);
        let mut targets = Vec::new();
        let mut tests = Vec::new();
        for (p, text) in &files {
            let Some(stem) = p.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            if stem.strip_prefix(STEM).is_none() {
                continue;
            }
            targets.push(stem.to_owned());
            let before = tests.len();
            // 按 `#[test]` 整行切块；头一块是文件开头，往后每块头一个 `fn` 词后面就是那条测试的名字
            for chunk in guard_core::test_attr_chunks(text).iter().skip(1) {
                let mut words = chunk.split_whitespace();
                let name: String = words
                    .by_ref()
                    .find(|w| *w == "fn")
                    .and_then(|_| words.next())
                    .map(|w| {
                        w.chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .collect()
                    })
                    .unwrap_or_default();
                assert!(
                    !name.is_empty(),
                    "{} 里一条 #[test] 底下认不出测试函数名",
                    p.display()
                );
                tests.push(name);
            }
            assert!(
                tests.len() > before,
                "{} 里一条 #[test] 都没有",
                p.display()
            );
        }
        assert!(
            targets.len() >= 2,
            "{line_files} 只找到 {} 份 —— 人群坏了",
            targets.len()
        );
        let code = |rel: &str| -> String {
            std::fs::read_to_string(root().join(rel))
                .unwrap()
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let qc = code("tests/scripts/quick-check.sh");
        let gate = code("tests/scripts/gate.sh");
        // 快检：线程线那一段循环这组文件、文件名去 .rs 当 `--test`
        let qc_loop = format!("for f in {line_files}; do");
        assert!(
            guard_core::find_pinned(&qc, &qc_loop).is_ok(),
            "quick-check.sh 的线程线那一段没照 {line_files} 现列"
        );
        // 门禁：读这组文件的那个变量，devsched 格的 --skip 只从照它现列的函数来
        for line in [
            format!("GATE_DEVSCHED_LINE_FILES='{line_files}'"),
            "for t in $(gate_devsched_line_tests); do skips+=(--skip \"$t\"); done".to_owned(),
        ] {
            assert!(
                guard_core::pin_line(&gate, &line).is_ok(),
                "gate.sh 的线程线跳过名单没照 {line_files} 现列：少了「{line}」"
            );
        }
        // 哪一份都不再手写：目标名不跟在 --test 后面，测试函数名一个都不出现
        let words: Vec<&str> = qc.split_whitespace().collect();
        for t in &targets {
            assert!(
                !words
                    .windows(2)
                    .any(|w| w[0] == "--test" && w[1] == t.as_str()),
                "quick-check.sh 又手写了线程线的测试目标 {t}"
            );
        }
        for name in &tests {
            for (who, text) in [("quick-check.sh", &qc), ("gate.sh", &gate)] {
                assert!(
                    !guard_core::contains_word(text, name),
                    "{who} 又手写了线程线测试 {name}"
                );
            }
        }
    }

    /// ★ 快检后端那棵的 clippy 包表（`clippy_pkgs`，改到哪个包才跑哪个）== 后端 workspace 的成员：
    /// 照 `src/backend/Cargo.toml` 的 `members` 逐份读各成员 `Cargo.toml` 的包名，表里漏一个 ⇒ 那个包改了 clippy 不跑；多一个 ⇒ 表过期。
    #[test]
    fn quick_check_clippy_table_is_the_backend_workspace() {
        let manifest = |dir: &Path| -> toml_edit::DocumentMut {
            std::fs::read_to_string(dir.join("Cargo.toml"))
                .unwrap_or_else(|e| panic!("{} 读不了：{e}", dir.display()))
                .parse()
                .unwrap_or_else(|e| panic!("{} 解析不了：{e}", dir.display()))
        };
        let backend = root().join("src/backend");
        let ws = manifest(&backend);
        let members: BTreeSet<String> = ws["workspace"]["members"]
            .as_array()
            .expect("src/backend/Cargo.toml 没有 workspace.members")
            .iter()
            .map(|m| {
                let dir = backend.join(m.as_str().expect("members 里有一项不是字串"));
                manifest(&dir)["package"]["name"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{} 没有包名", dir.display()))
                    .to_owned()
            })
            .collect();
        assert!(
            members.len() > 5,
            "后端 workspace 只读到 {} 个成员 —— 人群坏了",
            members.len()
        );
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        let open = "\nclippy_pkgs=(";
        let at = guard_core::find_pinned(&qc, open)
            .unwrap_or_else(|e| panic!("quick-check.sh 里找不到 clippy_pkgs：{e}"));
        let tail = &qc[at + open.len()..];
        // 一项一个 "<包名>:<路径…>"（引号里），包名是冒号前那一截；引号外头一个非空字符是 `)` ⇒ 表到头（路径里的 `(exclude)` 在引号里）
        let mut listed = BTreeSet::new();
        let mut closed = false;
        for (i, seg) in tail.split('"').enumerate() {
            if i % 2 == 1 {
                let (name, _) = seg
                    .split_once(':')
                    .unwrap_or_else(|| panic!("clippy_pkgs 里一项不是「包名:路径」：{seg}"));
                listed.insert(name.to_owned());
            } else if i > 0 && seg.trim_start().chars().next() == Some(')') {
                closed = true;
                break;
            }
        }
        assert!(closed, "clippy_pkgs 没有收尾的 )");
        let missing: Vec<_> = members.difference(&listed).collect();
        let extra: Vec<_> = listed.difference(&members).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "quick-check.sh 的 clippy_pkgs 与后端 workspace 成员对不上：表里缺 {missing:?} · 表里多 {extra:?}"
        );
    }

    /// ★ 同一棵远端树上几段同时跑：新树补 `npm ci` 那一步在树里一把 flock 底下（一次一个，后来的等它装完再看要不要装）；
    /// 只跑一段时整趟记录的文件名带段名（同一秒起的两段不写同一份）。
    #[test]
    fn quick_check_segments_sharing_a_tree_do_not_collide() {
        // 补 node_modules 只一份（node-modules-ready.sh），快检与门禁都调它；npm ci 在它里面一把 flock 底下
        let ready =
            std::fs::read_to_string(root().join("tests/scripts/node-modules-ready.sh")).unwrap();
        // 续行（行尾 `\`）接成一条命令再找起 npm ci 的那一条
        let joined = ready.replace("\\\n", " ");
        let npm = joined
            .lines()
            .find(|l| l.contains("npm ci --"))
            .expect("没有起 npm ci 的那一条");
        assert!(
            guard_core::contains_word(npm, "flock"),
            "npm ci 不在 flock 底下：{npm}"
        );
        for who in ["quick-check.sh", "gate.sh"] {
            let text = std::fs::read_to_string(root().join("tests/scripts").join(who)).unwrap();
            assert!(
                guard_core::contains_word(&text, "node-modules-ready.sh"),
                "{who} 补 node_modules 没走 node-modules-ready.sh"
            );
            assert_eq!(
                guard_core::word_count(&text, "npm ci --"),
                0,
                "{who} 里还自己起 npm ci（只许那一份）"
            );
            // 装没装好也只那一份判：调用方不许先看 node_modules 里某个程序在不在就跳过它（lock 改了照样要重装）
            assert!(
                !guard_core::contains_word(&text, "-x node_modules/"),
                "{who} 自己判 node_modules 装没装好（只许 node-modules-ready.sh 判）"
            );
        }
        let d = fake_quick_repo("qc-seg-log");
        let said = run_fake_quick(&d, &["--only", "devsched-line"]);
        // 收尾那一行「整趟输出 <相对路径>」点名的就是这一趟的记录：带段名、盘上真有
        let log = said
            .split("整趟输出 ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .unwrap_or("")
            .to_string();
        let there = !log.is_empty() && d.join(&log).is_file();
        let _ = std::fs::remove_dir_all(&d);
        assert!(
            there && log.ends_with("-devsched-line.log"),
            "只跑一段的整趟记录该带段名：{log:?}\n{said}"
        );
    }

    /// ★ 装没装好只认 npm 装完写的 `node_modules/.package-lock.json` 不比 `package-lock.json` 旧：
    /// lock 加了依赖之后，已有 node_modules（连 tsc）的树也重装；装完再跑不再装；没有 node_modules 的树装。
    #[test]
    fn node_modules_are_reinstalled_when_the_lock_is_newer_than_the_last_install() {
        use std::time::{Duration, UNIX_EPOCH};
        let d = test_home::scratch("nm-ready");
        let calls = d.join("calls");
        // 替身 npm：记一行被调，照 npm ci 那样装出 lock 新加的依赖、最后写 `.package-lock.json`
        exe(
            &d,
            "bin/npm",
            &format!(
                "#!/bin/sh\necho \"npm $1\" >> '{}'\nmkdir -p node_modules/new-dep\n: > node_modules/new-dep/package.json\n: > node_modules/.package-lock.json\n",
                calls.display()
            ),
        );
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = |tree: &Path| {
            let out = Command::new("bash")
                .arg(root().join("tests/scripts/node-modules-ready.sh"))
                .arg(tree)
                .env("PATH", &path)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "{said}");
            let called = std::fs::read_to_string(&calls).unwrap_or_default();
            let _ = std::fs::remove_file(&calls);
            called
        };
        let at = |p: &Path, secs: u64| {
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
                .unwrap();
        };
        // 已装过的树：tsc 在，上回装完写的那份比 lock 旧（lock 后来加了依赖）
        let tree = d.join("tree");
        write(&tree, "package-lock.json", "{}\n");
        exe(&tree, "node_modules/.bin/tsc", "#!/bin/sh\n");
        write(&tree, "node_modules/.package-lock.json", "{}\n");
        at(&tree.join("node_modules/.package-lock.json"), 1_000_000);
        at(&tree.join("package-lock.json"), 2_000_000);
        assert_eq!(run(&tree), "npm ci\n", "lock 比上回装的新 ⇒ 重装");
        assert!(tree.join("node_modules/new-dep/package.json").is_file());
        assert_eq!(run(&tree), "", "装完不比 lock 旧 ⇒ 不再装");
        // 一样新也不装
        at(&tree.join("node_modules/.package-lock.json"), 2_000_000);
        assert_eq!(run(&tree), "", "一样新 ⇒ 不装");
        // 新树：没有 node_modules
        let fresh = d.join("fresh");
        write(&fresh, "package-lock.json", "{}\n");
        assert_eq!(run(&fresh), "npm ci\n", "没有 node_modules ⇒ 装");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 分段派的各段就是 `--only <段>`：手机 · win-check · 线程线测试那几段各只起自己那一样（一条 gradle · 两条 `cargo check` · 一条 `cargo test`）。
    #[test]
    fn quick_check_only_runs_just_that_segment() {
        let d = fake_quick_repo("qc-only");
        let calls = || std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        for (only, want) in [
            ("mobile", vec!["gradle --no-daemon"]),
            ("win-check", vec!["cargo check", "cargo check"]),
            ("devsched-line", vec!["cargo test"]),
        ] {
            let _ = std::fs::remove_file(d.join("calls"));
            let said = run_fake_quick(&d, &["--only", only]);
            assert_eq!(calls().lines().collect::<Vec<_>>(), want, "{said}");
            assert!(said.trim_end().contains("QUICK: OK"), "{said}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ worktree-ro 那一段判不了（这里 bwrap 起不来）⇒ 这一段红、快检不退 OK，脚本那句原话印出来：判不了不当绿。
    #[test]
    fn quick_check_worktree_ro_that_cannot_judge_is_red() {
        let d = fake_quick_repo("qc-ro");
        exe(
            &d,
            "bin/bwrap",
            "#!/bin/sh\necho '假的：不许用户命名空间' >&2\nexit 1\n",
        );
        let said = run_fake_quick(&d, &["--only", "worktree-ro"]);
        assert!(said.contains("判不了："), "脚本原话要印出来：{said}");
        assert!(
            said.trim_end().contains("QUICK: 红") && said.contains("worktree-ro"),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 编译外派只经开发调度：快检里不认 bash 版编译锁那一支（`CCM_BUILD_LOCK` · `CCM_BUILD_REMOTE_OK` 一处都没有）。
    #[test]
    fn quick_check_names_no_bash_build_lock() {
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        let hits: Vec<&str> = qc.lines().filter(|l| l.contains("CCM_BUILD")).collect();
        assert!(hits.is_empty(), "快检还认 bash 版编译锁：{hits:#?}");
    }

    /// ★ win-check（两棵树的库在 Windows 目标上 `cargo check`）：
    /// 工具链没装这个目标 ⇒ 照实报没装、算红，不起 cargo。命令整行钉住：后端只主包的库、壳那棵整棵的库。
    #[test]
    fn quick_check_win_check_reports_a_missing_target_red() {
        let d = fake_quick_repo("qc-win");
        let said = run_fake_quick(&d, &["--only", "win-check"]);
        let calls = std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            vec!["cargo check", "cargo check"],
            "{said}"
        );
        assert!(said.contains("ok   win-check"), "{said}");
        assert!(said.trim_end().contains("QUICK: OK"), "{said}");
        // 目标没装
        std::fs::remove_dir_all(d.join("sysroot/lib/rustlib/x86_64-pc-windows-gnu")).unwrap();
        let _ = std::fs::remove_file(d.join("calls"));
        let said = run_fake_quick(&d, &["--only", "win-check"]);
        let calls = std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&d);
        assert!(
            said.contains("红   win-check") && said.contains("没装 x86_64-pc-windows-gnu"),
            "{said}"
        );
        assert!(said.trim_end().contains("QUICK: 红 —— win-check"), "{said}");
        assert_eq!(calls, "", "目标没装还起了 cargo：{said}");
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        guard_core::pin_line(&qc, "win_target=x86_64-pc-windows-gnu")
            .unwrap_or_else(|e| panic!("win-check 的目标认不出了：{e}"));
        guard_core::pin_line(
            &qc,
            r#"(cd src/backend && cargo check --target "$1" -p cc-monitor-backend --lib) && (cd src/frontend/shell && cargo check --target "$1" --workspace --lib)' _ "$win_target""#,
        )
        .unwrap_or_else(|e| panic!("win-check 不是「后端主包的库 ＋ 壳那棵整棵的库」那一行：{e}"));
    }

    /// ★ 收尾修剪 `.build`：每棵 cargo 树每一档的 `incremental/` 下同一个 crate 的会话目录、`deps/` 下同名的测试二进制
    /// （无扩展名的可执行文件，连同它的 `.d`）按名字成组，比同组最新那一份旧出 6 小时的删掉；最新的与窗口里的留着
    /// （同一个 crate 同时有 lib · lib 测试 · clippy · 各 bin 几种现役变体，同一趟编出来、时刻挨着）。
    /// `.fingerprint`、`build/`、rlib 不碰。收尾印删了几份。
    #[test]
    fn quick_check_prunes_superseded_incremental_sessions_and_test_binaries() {
        let d = fake_quick_repo("qc-prune");
        let mk = |rel: &str, dir: bool, age: &str| {
            let p = d.join(rel);
            if dir {
                std::fs::create_dir_all(p.join("s-1")).unwrap();
            } else if !rel.rsplit('/').next().unwrap().contains('.') {
                // 无扩展名的是测试二进制：可执行
                exe(&d, rel, "x");
            } else {
                write(&d, rel, "x");
            }
            assert!(Command::new("touch")
                .arg("-d")
                .arg(age)
                .arg(&p)
                .status()
                .unwrap()
                .success());
        };
        let inc = ".build/backend/debug/incremental";
        let deps = ".build/backend/debug/deps";
        let gone = [
            format!("{inc}/foo-3old"),
            format!("{deps}/foo-fedcba9876543210"),
            format!("{deps}/foo-fedcba9876543210.d"),
            ".build/shell/debug/incremental/baz-2old".to_string(),
            ".build/shell/x86_64-pc-windows-gnu/debug/incremental/win-2old".to_string(),
        ];
        let kept = [
            format!("{inc}/foo-1new"),
            format!("{inc}/foo-2mid"),
            format!("{inc}/bar-1only"),
            format!("{deps}/foo-0123456789abcdef"),
            format!("{deps}/libfoo-fedcba9876543210.rlib"),
            format!("{deps}/libfoo-0123456789abcdef.rlib"),
            ".build/backend/debug/.fingerprint/foo-fedcba9876543210".to_string(),
            ".build/backend/debug/build/foo-fedcba9876543210".to_string(),
            ".build/shell/debug/incremental/baz-1new".to_string(),
            ".build/shell/x86_64-pc-windows-gnu/debug/incremental/win-1new".to_string(),
        ];
        mk(&format!("{inc}/foo-1new"), true, "now");
        mk(&format!("{inc}/foo-2mid"), true, "5 hours ago");
        mk(&format!("{inc}/foo-3old"), true, "3 days ago");
        mk(&format!("{inc}/bar-1only"), true, "1 day ago");
        mk(&format!("{deps}/foo-0123456789abcdef"), false, "now");
        mk(&format!("{deps}/foo-fedcba9876543210"), false, "3 days ago");
        mk(
            &format!("{deps}/foo-fedcba9876543210.d"),
            false,
            "3 days ago",
        );
        mk(
            &format!("{deps}/libfoo-fedcba9876543210.rlib"),
            false,
            "3 days ago",
        );
        mk(
            &format!("{deps}/libfoo-0123456789abcdef.rlib"),
            false,
            "now",
        );
        mk(
            ".build/backend/debug/.fingerprint/foo-fedcba9876543210",
            true,
            "3 days ago",
        );
        mk(
            ".build/backend/debug/build/foo-fedcba9876543210",
            true,
            "3 days ago",
        );
        mk(
            ".build/shell/debug/incremental/baz-1new",
            true,
            "1 hour ago",
        );
        mk(
            ".build/shell/debug/incremental/baz-2old",
            true,
            "8 hours ago",
        );
        mk(
            ".build/shell/x86_64-pc-windows-gnu/debug/incremental/win-1new",
            true,
            "now",
        );
        mk(
            ".build/shell/x86_64-pc-windows-gnu/debug/incremental/win-2old",
            true,
            "30 hours ago",
        );
        // rest 那一段声明了后端 · 壳 · 开发调度三棵的目录：三棵里同组旧的删
        let said = run_fake_quick(&d, &["--only", "rest"]);
        let left: Vec<&String> = gone.iter().filter(|p| d.join(p).exists()).collect();
        let lost: Vec<&String> = kept.iter().filter(|p| !d.join(p).exists()).collect();
        assert!(left.is_empty(), "该删的还在：{left:?}\n{said}");
        assert!(lost.is_empty(), "不该删的没了：{lost:?}\n{said}");
        assert!(
            said.contains("prune") && said.contains("删了 3 份"),
            "收尾没印修剪了几份：{said}"
        );
        // 只跑一段只修剪它自己声明的目录（shell 那一段只有 .build/shell）：别的段可能正在别的目录上编
        mk(&format!("{inc}/foo-3old"), true, "3 days ago");
        mk(
            ".build/shell/debug/incremental/baz-2old",
            true,
            "8 hours ago",
        );
        let said = run_fake_quick(&d, &["--only", "shell"]);
        let shell_old = d.join(".build/shell/debug/incremental/baz-2old").exists();
        let backend_old = d.join(format!("{inc}/foo-3old")).exists();
        let _ = std::fs::remove_dir_all(&d);
        assert!(!shell_old, "自己声明的目录里旧的该删：{said}");
        assert!(backend_old, "没声明的目录不碰：{said}");
    }

    /// 把一棵已写好树况的假仓变成编译机上那样：`.git` 挪走、往上找 git 仓被封住（`GIT_CEILING_DIRECTORIES`）。
    /// 回 `(变量名, 值)`：之后在这棵树里起的命令都带上它，谁问 git 谁就问不到。
    fn strip_git(d: &Path) -> (&'static str, String) {
        std::fs::rename(d.join(".git"), d.join("git-away")).unwrap();
        (
            "GIT_CEILING_DIRECTORIES",
            d.parent().unwrap().display().to_string(),
        )
    }

    /// 仓里跟踪着的文件（NUL 分隔）：读树况的索引那一份（`tree-facts.sh` 在本机写好；编译机上的树没有 .git，不问 git）。
    fn tracked_listing() -> Vec<u8> {
        let stage = root().join(".ccm-tree/stage");
        let raw = std::fs::read(&stage).unwrap_or_else(|e| {
            panic!(
                "读不到树况 {}（{e}）—— 先在本机跑 tests/scripts/tree-facts.sh",
                stage.display()
            )
        });
        raw.split(|b| *b == 0)
            .filter_map(|r| r.iter().position(|b| *b == b'\t').map(|i| &r[i + 1..]))
            .flat_map(|p| p.iter().copied().chain([0]))
            .collect()
    }

    /// 作业外跑一趟 `tree-facts.sh`：本机写好树况（交给调度之前的那一下）。
    /// 合并分支的名字：只登在 `tree-facts.sh` 的 `merge_branch=` 那一行，判据照它读，不另写一份。
    fn merge_branch() -> String {
        let src = std::fs::read_to_string(root().join("tests/scripts/tree-facts.sh")).unwrap();
        let line = src
            .lines()
            .find_map(|l| l.strip_prefix("merge_branch="))
            .expect("tree-facts.sh 里没有 merge_branch= 那一行");
        assert!(!line.is_empty(), "tree-facts.sh 登的合并分支是空的");
        line.to_string()
    }

    fn tree_facts(d: &Path) {
        let o = bash(&root().join("tests/scripts/tree-facts.sh"), &[], d);
        assert!(
            o.status.success(),
            "作业外写树况没成：{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// ★ 树况里「改到的」那一份接了管道（`git diff` 与 `git ls-files --others` 接 `sed`）：git 那几步任一退非 0 ⇒
    /// 脚本退非 0、`.ccm-tree/` 原样留着跑之前那一份（不写出漏了没跟踪文件的树况，快检照它会少跑）。
    /// 假 `git` 只让点名的那一形退 128，别的转给真 git。正控：不坏的那一趟照常写出、changes 里有那份没跟踪的。
    #[test]
    fn tree_facts_stop_when_a_git_step_fails() {
        let real = String::from_utf8(
            Command::new("sh")
                .args(["-c", "command -v git"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        assert!(!real.is_empty(), "找不到真 git");
        let d = test_home::scratch("tree-facts-git-fails");
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, "a.txt", "1\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, "untracked.txt", "1\n");
        let run = |broken: &str| {
            let bin = d.join(format!("bin-{}", broken.len()));
            exe(
                &d,
                &format!("bin-{}/git", broken.len()),
                &format!(
                    "#!/bin/sh\ncase \"$*\" in *'{broken}'*) [ -n '{broken}' ] && exit 128 ;; esac\nexec '{real}' \"$@\"\n"
                ),
            );
            Command::new("bash")
                .arg(root().join("tests/scripts/tree-facts.sh"))
                .current_dir(&d)
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        bin.display(),
                        std::env::var("PATH").unwrap_or_default()
                    ),
                )
                .env_remove("DEVSCHED_JOB")
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .output()
                .unwrap()
        };
        let o = run("");
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let before = std::fs::read_to_string(d.join(".ccm-tree/changes")).unwrap();
        assert!(
            guard_core::pin_line(&before, "A\tuntracked.txt").is_ok(),
            "正控：没跟踪的那份没进 changes：{before:?}"
        );
        std::fs::write(d.join(".ccm-tree/changes"), "旧的那一份\n").unwrap();
        for broken in [
            "ls-files --others --exclude-standard --",
            "diff --name-status -M",
        ] {
            let o = run(broken);
            assert!(
                !o.status.success(),
                "`git {broken}` 退 128，tree-facts 却退 0（树况里漏了它那一份）"
            );
            assert_eq!(
                std::fs::read_to_string(d.join(".ccm-tree/changes")).unwrap(),
                "旧的那一份\n",
                "`git {broken}` 失败，树况却被换掉了"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 作业外跑一趟 `quick-check.sh --plan`：本机写好树况与挑好的段（交给调度之前的那一下）。
    fn write_tree_facts(d: &Path) -> String {
        let o = bash(&root().join("tests/scripts/quick-check.sh"), &["--plan"], d);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.status.success(), "作业外写树况没成：{said}");
        assert!(d.join(".ccm-tree/quick-plan").is_file(), "{said}");
        said
    }

    /// ★ 编译机上的树没有 `.git`（只送源码）：本机作业外写好树况再派过去，作业里的各段照样挑对、照样判 ——
    /// 手机改到了 ⇒ `--only mobile` 跑 gradle；后端改到了 ⇒ clippy 只跑后端那棵、壳那棵说不跑；
    /// 生成物漂移照 HEAD 的树逐份印出；可执行位照索引判。作业里树况不在 ⇒ 退 2 说判不了。
    #[test]
    fn segments_pick_and_judge_alike_in_a_tree_without_git() {
        let d = fake_quick_repo("qc-nogit");
        write_tree_facts(&d);
        let ceiling = strip_git(&d);
        let calls = || std::fs::read_to_string(d.join("calls")).unwrap_or_default();
        let said = run_fake_quick_with(&d, &["--only", "mobile"], &[(ceiling.0, &ceiling.1)]);
        assert!(
            calls().lines().any(|l| l.starts_with("gradle")),
            "手机改到了，没 .git 的树里 mobile 那一段没跑：{said}"
        );
        assert!(said.trim_end().contains("QUICK: OK"), "{said}");
        let _ = std::fs::remove_file(d.join("calls"));
        let said = run_fake_quick_with(&d, &["--only", "rest"], &[(ceiling.0, &ceiling.1)]);
        assert!(
            calls().lines().any(|l| l == "cargo clippy"),
            "后端改到了，clippy 没跑：{said}"
        );
        assert!(
            said.contains("clippy-shell") && said.contains("不跑：相对 main 没改到壳那棵的包"),
            "壳那棵没改到却没说不跑：{said}"
        );
        // rest 里与门禁同名的格一并交给 gate.sh：开发调度那棵改到了 ⇒ 点到的格里有 devsched
        let handed: Vec<String> = calls()
            .lines()
            .filter_map(|l| l.split_once(' ').filter(|(who, _)| *who == "gate"))
            .map(|(_, cells)| cells.to_owned())
            .collect();
        assert!(
            handed.len() == 1 && guard_core::contains_word(&handed[0], "devsched"),
            "rest 没把与门禁同名的格一并交给 gate.sh：{handed:?}\n{said}"
        );
        assert!(said.trim_end().contains("QUICK: OK"), "{said}");
        // 树况不在：作业里不退回去问 git，说判不了
        std::fs::remove_dir_all(d.join(".ccm-tree")).unwrap();
        let o = Command::new("bash")
            .arg(root().join("tests/scripts/quick-check.sh"))
            .args(["--only", "rest"])
            .current_dir(&d)
            .env("DEVSCHED_JOB", "local:1")
            .env(ceiling.0, &ceiling.1)
            .output()
            .unwrap();
        assert_eq!(
            o.status.code(),
            Some(2),
            "{}",
            String::from_utf8_lossy(&o.stdout)
        );
        assert!(
            String::from_utf8_lossy(&o.stderr).contains("判不了"),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let _ = std::fs::remove_dir_all(&d);

        // 生成物漂移：作业外写树况（HEAD 的树在里面），挪走 .git，作业里改过 · 删掉 · 新添的逐份印出
        let d = test_home::scratch("gen-drift-nogit");
        git(&d, &["init", "-q", "-b", "main"]);
        for dir in crate::ts_export_guard::REGISTERED {
            write(&d, &format!("{dir}/Kept.ts"), "1\n");
            write(&d, &format!("{dir}/Gone.ts"), "1\n");
            write(&d, &format!("{dir}/Same.ts"), "1\n");
        }
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let o = bash(&root().join("tests/scripts/tree-facts.sh"), &[], &d);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let ceiling = strip_git(&d);
        let mut want = BTreeSet::new();
        for dir in crate::ts_export_guard::REGISTERED {
            write(&d, &format!("{dir}/Kept.ts"), "2\n");
            std::fs::remove_file(d.join(format!("{dir}/Gone.ts"))).unwrap();
            write(&d, &format!("{dir}/New.ts"), "1\n");
            want.extend(["Kept.ts", "Gone.ts", "New.ts"].map(|f| format!("{dir}/{f}")));
        }
        let o = Command::new("bash")
            .arg(root().join("tests/scripts/generated-drift.sh"))
            .current_dir(&d)
            .env("DEVSCHED_JOB", "local:1")
            .env(ceiling.0, &ceiling.1)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(
            o.status.code(),
            Some(1),
            "{said}{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let got: BTreeSet<String> = said.lines().map(|l| l[3..].to_string()).collect();
        assert_eq!(got, want, "没 .git 的树里印出来的与改过的生成物对不上");
        let _ = std::fs::remove_dir_all(&d);

        // 可执行位：脚本照它所在的那棵树判（拷进假仓），模式取树况里的索引
        let d = test_home::scratch("exec-bit-nogit");
        git(&d, &["init", "-q", "-b", "main"]);
        for s in [
            "tests/e2e/exec-bit-guard.sh",
            "tests/scripts/tree-facts.sh",
            "tests/scripts/base.sh",
        ] {
            exe(&d, s, &std::fs::read_to_string(root().join(s)).unwrap());
        }
        exe(&d, "src/shared/ok", "#!/bin/sh\n");
        exe(&d, "src/shared/bad", "#!/bin/sh\n");
        exe(&d, "tests/e2e/fake-claude", "#!/bin/sh\n");
        exe(&d, "tests/e2e/backend-wrapper.sh", "#!/bin/sh\n");
        git(&d, &["add", "-A"]);
        git(&d, &["update-index", "--chmod=-x", "src/shared/bad"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let o = bash(&d.join("tests/scripts/tree-facts.sh"), &[], &d);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let ceiling = strip_git(&d);
        let o = Command::new("bash")
            .arg(d.join("tests/e2e/exec-bit-guard.sh"))
            .current_dir(&d)
            .env("DEVSCHED_JOB", "local:1")
            .env(ceiling.0, &ceiling.1)
            .env("HOME", d.join("home"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(1), "{said}");
        assert!(said.contains("FAIL | src/shared/bad"), "{said}");
        assert!(said.contains("PASS | src/shared/ok"), "{said}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ cargo 的并行数只一处算（`cargo-jobs.sh`）：外面设了 `CARGO_BUILD_JOBS` 照它；没设 ⇒ 4 与本进程可用核数取小（认亲和）。
    /// 快检 · 打号 · 门禁入口都调它，自己不写缺省数。
    #[test]
    fn cargo_jobs_is_four_or_the_cores_this_process_may_use() {
        let d = test_home::scratch("cargo-jobs");
        exe(&d, "bin/nproc", "#!/bin/sh\necho 24\n");
        let script = root().join("tests/scripts/cargo-jobs.sh");
        // 收窄到这一趟本来就许用的那几个核里的头一个（编译机上的作业亲和不一定含 0 号核）
        let allowed = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let one = allowed
            .lines()
            .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
            .and_then(|v| v.trim().split([',', '-']).next().map(str::to_string))
            .expect("读不到本进程的亲和");
        let jobs = |pre: &[&str], path: Option<&Path>, set: Option<&str>| {
            let mut c = match pre.split_first() {
                Some((first, rest)) => {
                    let mut c = Command::new(first);
                    c.args(rest).arg("bash");
                    c
                }
                None => Command::new("bash"),
            };
            c.arg(&script);
            if let Some(p) = path {
                c.env(
                    "PATH",
                    format!(
                        "{}:{}",
                        p.display(),
                        std::env::var("PATH").unwrap_or_default()
                    ),
                );
            }
            match set {
                Some(v) => c.env("CARGO_BUILD_JOBS", v),
                None => c.env_remove("CARGO_BUILD_JOBS"),
            };
            let o = c.output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        assert_eq!(
            jobs(&["taskset", "-c", &one], None, None),
            "1",
            "亲和收窄到一核却不是 1"
        );
        assert_eq!(jobs(&[], Some(&d.join("bin")), None), "4", "核够却不是 4");
        assert_eq!(
            jobs(&["taskset", "-c", &one], None, Some("7")),
            "7",
            "外面设了却没照它"
        );
        for s in [
            "tests/scripts/quick-check.sh",
            "tests/scripts/bump-build-id.sh",
            "tests/scripts/gate-affected.sh",
        ] {
            let text = std::fs::read_to_string(root().join(s)).unwrap();
            assert!(
                !guard_core::contains_word(&text, "${CARGO_BUILD_JOBS:-"),
                "{s} 自己写了缺省的 cargo 并行数（照 cargo-jobs.sh 取）"
            );
            assert!(
                guard_core::contains_word(&text, "cargo-jobs.sh"),
                "{s} 没照 cargo-jobs.sh 取并行数"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 每段编之前删产物目录各档 `incremental/` 下两天前的增量副本（就算同组只剩它一份）；两天内的不碰。
    /// 观测点是假 cargo：它被调的那一下记下旧的那份还在不在。
    #[test]
    fn quick_check_drops_two_day_old_incremental_copies_before_it_builds() {
        let d = fake_quick_repo("qc-incr-old");
        let inc = d.join(".build/backend/debug/incremental");
        for (name, age) in [("old-3days", "3 days ago"), ("new-1hour", "1 hour ago")] {
            std::fs::create_dir_all(inc.join(name).join("s-1")).unwrap();
            assert!(Command::new("touch")
                .arg("-d")
                .arg(age)
                .arg(inc.join(name))
                .status()
                .unwrap()
                .success());
        }
        let seen = d.join("old-at-build");
        exe(
            &d,
            "bin/cargo",
            &format!(
                "#!/bin/sh\n[ -e '{}' ] && echo still >> '{}'\necho 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'\nexit 0\n",
                inc.join("old-3days").display(),
                seen.display()
            ),
        );
        let said = run_fake_quick(&d, &["--only", "backend"]);
        assert!(!seen.exists(), "编的时候两天前的增量副本还在：{said}");
        assert!(!inc.join("old-3days").exists(), "{said}");
        assert!(inc.join("new-1hour").exists(), "两天内的被删了：{said}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// quick-check 各段照挑格表：重的前三段恒跑；只动手机 ⇒ 手机那一段跑、只动界面 ⇒ 不跑；win-check · devsched-line 没挑上它们的格就不跑；
    /// rest 挑上它的格（恒跑的排版 · tsc）照跑；static 恒跑；只动调度那棵 ⇒ 不是全量、devsched-line 跑；表不认识的 ⇒ 全跑（说不准的一律跑）。
    #[test]
    fn quick_check_plans_the_heavy_segments_by_the_map() {
        let plan = quick_mobile("plan-mobile", "src/mobile/app/src/main/kotlin/X.kt", &[]).plan;
        let lines = |p: &str| p.lines().map(str::to_string).collect::<Vec<_>>();
        let skip = "不跑 —— 相对 main 的改动没有一条落在它读的面上（gate-affected/map）";
        let run = |why: &str| format!("跑 —— 改到 {why}");
        let always = "跑 —— 恒跑（gate-affected/map 的 @suites）";
        let cheap = "跑 —— 恒跑（gate-affected/map 的 @cheap）";
        let stat = "跑 —— 恒跑（只读文本）";
        let segs = |mobile: String, line: String| {
            vec![
                format!("BACKEND: {always}"),
                format!("SHELL: {always}"),
                format!("VITEST: {always}"),
                format!("MOBILE: {mobile}"),
                format!("WIN-CHECK: {skip}"),
                format!("DEVSCHED-LINE: {line}"),
                format!("REST: {cheap}"),
                format!("STATIC: {stat}"),
            ]
        };
        assert_eq!(
            lines(&plan),
            segs(run("src/mobile/app/src/main/kotlin/X.kt"), skip.into()),
            "{plan}"
        );
        let plan = quick_mobile("plan-ui", "src/frontend/ui/x.ts", &[]).plan;
        assert_eq!(lines(&plan), segs(skip.into(), skip.into()), "{plan}");
        // 只动调度那棵的测试（P329 那一形）⇒ 不是全量：devsched-line 跑、win-check 不跑
        let plan = quick_mobile("plan-devsched", "tests/devsched/e2e/pipe.rs", &[]).plan;
        assert_eq!(
            lines(&plan),
            segs(skip.into(), run("tests/devsched/e2e/pipe.rs")),
            "{plan}"
        );
        let plan = quick_mobile("plan-unknown", "nowhere/never.txt", &[]).plan;
        let all = run("nowhere/never.txt，表说这条要全量");
        let mut want: Vec<String> = [
            "BACKEND",
            "SHELL",
            "VITEST",
            "MOBILE",
            "WIN-CHECK",
            "DEVSCHED-LINE",
            "REST",
        ]
        .map(|s| format!("{s}: {all}"))
        .to_vec();
        want.push(format!("STATIC: {stat}"));
        assert_eq!(lines(&plan), want, "{plan}");
    }

    /// 一棵假仓：main 上只有 `.gitignore`，工作分支上只改 `changed` 那一条；回 (`--segs` 印的段名, 仓)。
    fn segs_for(tag: &str, changed: &str) -> (Vec<String>, PathBuf) {
        let d = test_home::scratch(tag);
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, ".gitignore", ".build/\nbin/\nhome/\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, changed, "changed\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "work"]);
        let printed = run_fake_quick(&d, &["--segs"]);
        let names = printed
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .map(str::to_string)
            .collect();
        (names, d)
    }

    /// ★ 段只在挑上它里面的格时才派：只动手机 ⇒ 不派 devsched-line · win-check；只动调度那棵 ⇒ 派 devsched-line、不派 win-check；
    /// 动后端 ⇒ 派 win-check；static 每趟都派；表不认识的路径 ⇒ 全派。
    #[test]
    fn quick_check_hands_out_only_the_segments_it_picked() {
        let has = |names: &[String], s: &str| names.iter().any(|n| n == s);
        let cases: [(&str, &str, &[&str], &[&str]); 5] = [
            (
                "segs-mobile",
                "src/mobile/app/src/main/kotlin/X.kt",
                &["static", "rest", "mobile"],
                &["devsched-line", "win-check"],
            ),
            (
                "segs-devsched",
                "src/devsched/sched/src/x.rs",
                &["static", "rest", "devsched-line"],
                &["win-check", "mobile"],
            ),
            (
                "segs-devsched-tests",
                "tests/devsched/e2e/pipe.rs",
                &["static", "devsched-line"],
                &["win-check"],
            ),
            (
                "segs-backend",
                "src/backend/x.rs",
                &["static", "win-check"],
                &["devsched-line"],
            ),
            (
                "segs-unknown",
                "nowhere/never.txt",
                &["static", "rest", "win-check", "devsched-line", "mobile"],
                &[],
            ),
        ];
        for (tag, changed, want, not) in cases {
            let (names, d) = segs_for(tag, changed);
            let _ = std::fs::remove_dir_all(&d);
            for s in want {
                assert!(has(&names, s), "改 {changed} 该派 {s}：{names:?}");
            }
            for s in not {
                assert!(!has(&names, s), "改 {changed} 不该派 {s}：{names:?}");
            }
        }
    }

    /// ★ 表认识仓里每一条被跟踪的路径：`plan.py --unknown` 读树况的索引逐条判，不认识的一条一行 `UNKNOWN:`、退 1；
    /// 全认识 ⇒ 退 0。快检 static 段带着这一步：假仓里跟踪着表不认识的路径 ⇒ static 段说 map-known 红、点出那一条。
    #[test]
    fn the_map_knows_every_tracked_path() {
        let d = test_home::scratch("map-known");
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, ".gitignore", ".build/\nbin/\nhome/\n");
        write(&d, "README.md", "x\n");
        write(&d, "nowhere/never.txt", "x\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let facts = |d: &Path| {
            let o = bash(&root().join("tests/scripts/tree-facts.sh"), &[], d);
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        facts(&d);
        let (rc, said) = plan_py(&d, &["--unknown"], "");
        assert_eq!(rc, 1, "{said}");
        let unknown: Vec<&str> = said
            .lines()
            .filter_map(|l| l.strip_prefix("UNKNOWN: "))
            .collect();
        assert_eq!(unknown, ["nowhere/never.txt"], "{said}");
        let said = run_fake_quick(&d, &["--only", "static"]);
        assert!(
            said.lines().any(|l| l.contains("红   map-known"))
                && said.contains("nowhere/never.txt"),
            "static 段没说表不认识那一条：{said}"
        );
        git(&d, &["rm", "-q", "nowhere/never.txt"]);
        git(&d, &["commit", "-q", "-m", "gone"]);
        facts(&d);
        let (rc, said) = plan_py(&d, &["--unknown"], "");
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 0, "{said}");
        assert!(!said.contains("UNKNOWN:"), "{said}");
        assert!(said.contains("map-known: "), "{said}");
    }

    /// 快检每路的测试并行数（10-15）：几路快检同时跑时，每路的测试按默认各起满核数的线程 / worker，互相挤
    ///   （量过：8 个线程比默认省一到三成 CPU、墙钟持平；4 个墙钟变长）。⇒ Rust 测试线程 · vitest worker · gradle worker
    ///   都拿「核数 ÷ heavy 槽位数」那一份（槽位数照 `HEAVY_SLOTS`，默认与 heavy.sh 同一个 3）；外面设了 Rust / vitest 那两个变量就听外面的。
    /// 观测点是假 gradlew：它跑在 `run` 给的环境里（cargo 与 vitest 那几步同一个 `run`），收到的参数与变量就是各步拿到的。
    #[test]
    fn quick_check_gives_each_test_runner_its_share_of_the_cores() {
        let changed = "src/mobile/app/src/main/kotlin/X.kt";
        let clear: [(&str, Option<&str>); 3] = [
            ("RUST_TEST_THREADS", None),
            ("GATE_VITEST_WORKERS", None),
            ("HEAVY_SLOTS", None),
        ];
        let seen = |envs: &[(&str, Option<&str>)]| {
            let q = quick_mobile("mobile-share", changed, envs);
            let args = q.args.unwrap_or_else(|| panic!("没调 gradle：{}", q.said));
            let env = q.env.unwrap_or_default();
            (args, env.trim().to_string())
        };
        // 默认：24 核 ÷ 3 槽 = 8
        let (args, env) = seen(&clear);
        assert!(
            args.split_whitespace().any(|a| a == "--max-workers=8"),
            "gradle 没拿到那一份：{args}"
        );
        assert_eq!(env, "RUST_TEST_THREADS=8 GATE_VITEST_WORKERS=8");
        // 槽位数跟着 HEAVY_SLOTS：24 ÷ 4 = 6
        let (args, env) = seen(&[clear[0], clear[1], ("HEAVY_SLOTS", Some("4"))]);
        assert!(
            args.split_whitespace().any(|a| a == "--max-workers=6"),
            "{args}"
        );
        assert_eq!(env, "RUST_TEST_THREADS=6 GATE_VITEST_WORKERS=6");
        // 外面设了就听外面的
        let (_, env) = seen(&[
            ("RUST_TEST_THREADS", Some("5")),
            ("GATE_VITEST_WORKERS", Some("7")),
            clear[2],
        ]);
        assert_eq!(env, "RUST_TEST_THREADS=5 GATE_VITEST_WORKERS=7");
        // heavy.sh 的槽位默认与这里同一个数（这一份是按槽位分的）：两边那一行整行钉住，上面 24 ÷ 3 = 8 那一趟已证快检真按 3 算
        let heavy = std::fs::read_to_string(root().join("tests/scripts/heavy.sh")).unwrap();
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        guard_core::pin_line(&heavy, "slots=${HEAVY_SLOTS:-3}")
            .unwrap_or_else(|e| panic!("heavy.sh 的槽位默认不是 3 了（快检那一份要跟着改）：{e}"));
        guard_core::pin_line(
            &qc,
            r#"share=$(( $(nproc) / ${HEAVY_SLOTS:-3} )); [ "$share" -ge 1 ] || share=1"#,
        )
        .unwrap_or_else(|e| panic!("快检按的槽位默认认不出了：{e}"));
    }

    /// 门禁后端那一格只跑库 · bin · bench 三样目标：`src/backend` 各包的 doctest 全是 0 条，裸 `--workspace` 会白跑一趟
    /// doctest（约 7 s）。bench 冒烟档靠 `--benches` 跑到；`--workspace` 不能丢（拆出的各包的库测试靠它）。
    #[test]
    fn gate_backend_cell_runs_lib_bin_and_bench_targets_only() {
        let gate = std::fs::read_to_string(root().join("tests/scripts/gate.sh")).unwrap();
        guard_core::pin_line(
            &gate,
            "gate_cargo_test_nonet src/backend --workspace --lib --bins --benches",
        )
        .unwrap_or_else(|e| panic!("门禁后端那一格不是只跑库 · bin · bench 的那一行：{e}"));
    }

    /// 手机读的仓内路径挑格表漏没漏：`src/mobile` 的 Kotlin / Gradle 源里字面写到的仓内（手机树外）路径，改了每一条都得挑上 `mobile`
    /// （`plan.py --cover mobile`；目录或带模板的那几条拿目录下一份新文件当探针）。Gradle 脚本里 `rootProject.file("../X")` 的 X 相对的是 `src/`。
    /// 手机嵌的 Rust 核心用的 NDK 只钉在一处（`src/mobile/gradle.properties` 的 `ccm.ndkVersion`，Gradle 与门禁 `androidbuild` 读它）；
    /// CI 的 `mobile` job 与发版的 `build-mobile` job 装的就是那一版（装错一版 ⇒ Gradle 找不到 NDK、CI 才红）。
    #[test]
    fn ci_and_release_install_the_ndk_the_mobile_build_pins() {
        let props = std::fs::read_to_string(root().join("src/mobile/gradle.properties")).unwrap();
        let pinned = props
            .lines()
            .find_map(|l| l.strip_prefix("ccm.ndkVersion="))
            .map(str::trim)
            .expect("gradle.properties 里没有 ccm.ndkVersion");
        assert!(
            pinned.split('.').count() == 3
                && pinned.chars().all(|c| c.is_ascii_digit() || c == '.'),
            "ccm.ndkVersion 不像一个 NDK 版本号：{pinned}"
        );
        let want = format!("ndk;{pinned}");
        for (file, job) in [
            (".github/workflows/ci.yml", "  mobile:"),
            (".github/workflows/release.yml", "  build-mobile:"),
        ] {
            let text = std::fs::read_to_string(root().join(file)).unwrap();
            // 那个 job 的正文：它那一行之后、到下一个同级键（两格缩进、第三格不是空白）为止。
            let mut lines = text.lines().skip_while(|l| *l != job);
            assert!(lines.next().is_some(), "{file} 里没有 `{job}` 那个 job");
            let body: Vec<&str> = lines
                .take_while(|l| {
                    !(l.starts_with("  ") && l.chars().nth(2).is_some_and(|c| !c.is_whitespace()))
                        && !l.chars().next().is_some_and(|c| !c.is_whitespace())
                })
                .collect();
            assert!(
                body.len() > 10,
                "{file} 的 `{job}` 只抠到 {} 行 —— 切法坏了",
                body.len()
            );
            let ndks: Vec<&str> = body
                .iter()
                .flat_map(|l| l.split_whitespace())
                .filter(|w| w.starts_with("ndk;"))
                .collect();
            assert_eq!(
                ndks,
                vec![want.as_str()],
                "{file} 的 `{}` 装的 NDK 不是 gradle.properties 钉的那一版",
                job.trim()
            );
        }
    }

    #[test]
    fn the_plan_runs_mobile_for_every_repo_path_the_mobile_tree_names() {
        let segs = |p: &str| -> Vec<String> {
            p.split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        };
        let outside: Vec<Vec<String>> = [
            "tests",
            "src/backend",
            "src/shared",
            "src/frontend",
            "src/common",
            "src/comms",
            "src/doc",
            ".github",
        ]
        .iter()
        .map(|o| segs(o))
        .collect();
        let files =
            guard_core::scan_tree_excluding(&root().join("src/mobile"), &["kt", "kts"], &[]);
        assert!(
            files.len() > 50,
            "只扫到 {} 份手机源 —— 人群坏了",
            files.len()
        );
        let mut named = Vec::new();
        for (f, text) in &files {
            let gradle = f.extension().is_some_and(|e| e == "kts");
            for lit in text.split('"').skip(1).step_by(2) {
                if lit.chars().any(char::is_whitespace) {
                    continue;
                }
                let mut path = segs(lit);
                if path.first().map(String::as_str) == Some("..") {
                    // 模块目录相对的 `../` 还在手机树里；只有 Gradle 脚本的 rootProject 相对 src/。
                    if !gradle {
                        continue;
                    }
                    path[0] = "src".to_string();
                }
                // 模板段（`$name`）起往后不算。
                if let Some(cut) = path.iter().position(|s| s.contains('$')) {
                    path.truncate(cut);
                }
                if path.len() >= 2 && outside.iter().any(|o| path.starts_with(o)) {
                    named.push((
                        f.strip_prefix(root()).unwrap_or(f).display().to_string(),
                        path.join("/"),
                    ));
                }
            }
        }
        assert!(
            named
                .iter()
                .any(|(_, p)| segs(p).starts_with(&segs("tests/__fixtures__"))),
            "一条金样路径都没认出来 —— 扫法坏了：{named:?}"
        );
        let probe = |p: &str| {
            if root().join(p).is_file() {
                p.to_string()
            } else {
                format!("{p}/__new__")
            }
        };
        let paths: Vec<String> = named.iter().map(|(_, p)| probe(p)).collect();
        let missed = cover(&root(), "mobile", &paths.join("\n"));
        assert!(
            missed.is_empty(),
            "手机树读了这些仓内路径，挑格表改了它们不挑手机那一格（quick-check 不跑手机那一套）：{missed:?}\n{named:?}"
        );
    }

    /// 恢复套件写的东西都在起手 `mktemp -d` 的私有目录里：两趟同时跑（门禁外手敲一趟）不按对方目录里的 pidfile 收进程。
    /// ⇒ 脚本里出现的 `/tmp/` 只有那一处模板。
    #[test]
    fn the_resume_suite_writes_only_under_its_own_temp_dir() {
        let src = std::fs::read_to_string(root().join("tests/e2e/resume-suite.sh")).unwrap();
        let hits: Vec<&str> = src
            .lines()
            .filter(|l| !l.trim_start().starts_with('#') && l.contains("/tmp/"))
            .collect();
        assert_eq!(
            hits,
            vec![
                r#"BOX="$(mktemp -d /tmp/e2e-resume.XXXXXX)" || { echo "ABORT: 建不出私有临时目录"; exit 2; }"#
            ],
            "resume-suite 里写死了共享的 /tmp 目录（只许起手那一处 mktemp）"
        );
    }

    /// 手机冒烟与真机代测里按不了条件的固定等待只走 `ui.pause`，README 照实登记各几处（不许写成「都按条件等」）。
    #[test]
    fn the_smoke_readme_counts_the_fixed_pauses() {
        let read = |rel: &str| {
            std::fs::read_to_string(root().join(rel))
                .unwrap_or_else(|e| panic!("读不到 {rel}：{e}"))
        };
        let readme = read("tests/mobile-smoke/README.md");
        for file in ["smoke.py", "device.py"] {
            let n = read(&format!("tests/mobile-smoke/{file}"))
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .map(|l| l.matches("pause(").count())
                .sum::<usize>();
            let want = format!("`{file}` {n} 处");
            assert!(
                readme.contains(&want),
                "README 没照实登记 {file} 的固定等待（实有 {n} 处，要写「{want}」）"
            );
        }
    }

    /// 设备测（androidTest）进全量门禁：不在任何一格里的话，`SmokeTest` 红了也没人看见。
    /// 门禁的 `android-device` 那一格经 `tests/mobile-smoke/emu.sh` 起模拟器（它自己一个封了内存的 scope），
    /// 跑设备测唯一的入口 `src/mobile/scripts/android-test.sh`，收场关模拟器。
    #[test]
    fn the_device_tests_run_in_the_full_gate_on_their_own_capped_emulator() {
        let read = |rel: &str| {
            std::fs::read_to_string(root().join(rel))
                .unwrap_or_else(|e| panic!("读不到 {rel}：{e}"))
        };
        let pinned = |hay: &str, needle: &str, what: &str| {
            if let Err(e) = guard_core::find_pinned(hay, needle) {
                panic!("{what}：{e}");
            }
        };
        let gate = read("tests/scripts/gate.sh");
        pinned(
            &gate,
            "\nrun_gate android-device '",
            "gate.sh 里没有 `android-device` 那一格 —— 设备测又不在门禁里了",
        );
        let at = guard_core::find_pinned(&gate, "\ngate_android_device() {")
            .unwrap_or_else(|e| panic!("{e}"));
        let len = gate[at..]
            .find("\n}\n")
            .expect("gate_android_device 的收尾");
        let body = &gate[at..at + len];
        for needle in [
            "emu=\"$PWD/tests/mobile-smoke/emu.sh\"",
            "bash \"$emu\" up",
            "bash \"$emu\" down",
            "bash scripts/android-test.sh",
        ] {
            pinned(body, needle, "`android-device` 那一格的起停与入口");
        }
        let emu = read("tests/mobile-smoke/emu.sh");
        pinned(
            &emu,
            "systemd-run --user --scope --quiet -p MemoryMax=10G --",
            "模拟器不在自己封了内存的 scope 里（只封顶、不设 MemoryHigh：一开机就顶到 6G 那条线，回收节流把线程压在 D 态）",
        );
    }

    /// ktlint 的检查任务（`runKtlintCheckOver*SourceSet`）把每条错的绝对路径写进它的产物，而它照内容进构建缓存
    /// （缓存在 gradle 的家目录下，几棵树共用）：另一棵树检过同样的内容 ⇒ 这一棵取回那份产物，报错就指到那棵树的文件。
    /// ⇒ 手机构建里这类任务不进构建缓存（同一棵树里照样增量）。
    #[test]
    fn ktlint_findings_are_never_restored_from_another_trees_cache() {
        let gradle = std::fs::read_to_string(root().join("src/mobile/build.gradle.kts")).unwrap();
        let code: String = gradle
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let at = guard_core::find_pinned(
            &code,
            "tasks.withType<org.jlleitschuh.gradle.ktlint.tasks.BaseKtLintCheckTask>().configureEach {",
        )
        .unwrap_or_else(|e| panic!("ktlint 检查任务没摘出构建缓存：{e}"));
        let body: String = code[at..].lines().take(2).collect::<Vec<_>>().join("\n");
        if let Err(e) = guard_core::find_pinned(&body, "outputs.cacheIf { false }") {
            panic!("ktlint 检查任务那一段没写 `outputs.cacheIf {{ false }}`：{e}\n{body}");
        }
    }

    /// 模拟器台架不替人挑 adb 端口：没给 `CCM_SMOKE_ADB_PORT` · `CCM_SMOKE_EMU_PORT`（缺哪一个都算）⇒ `up` · `down` · `env` 都拒、退 2，
    /// 那一句点名两个变量，工具链不激活、adb 一下都不碰（落到一个默认口上会撞上别的台架、顺手起一个 adb server）。
    /// 两个都给了 ⇒ `env` 照给的口印。拿假的工具链与 adb 在临时目录里跑那份脚本。
    #[test]
    fn the_emulator_rig_refuses_without_its_ports() {
        let d = test_home::scratch("emu-ports");
        let rig = d.join("tests/mobile-smoke");
        std::fs::create_dir_all(&rig).unwrap();
        std::fs::create_dir_all(d.join("src/mobile/scripts")).unwrap();
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(
            rig.join("emu.sh"),
            std::fs::read(root().join("tests/mobile-smoke/emu.sh")).unwrap(),
        )
        .unwrap();
        let log = d.join("calls");
        std::fs::write(
            d.join("src/mobile/scripts/env.sh"),
            format!(
                "echo \"env.sh\" >> '{}'\nexport ANDROID_HOME='{}'\n",
                log.display(),
                d.join("sdk").display()
            ),
        )
        .unwrap();
        let adb = d.join("bin/adb");
        test_home::write_exe(
            &adb,
            &format!("#!/bin/sh\necho \"adb $*\" >> '{}'\n", log.display()),
        );
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = |mode: &str, ports: &[(&str, &str)]| {
            let _ = std::fs::remove_file(&log);
            let mut c = Command::new("bash");
            c.arg(rig.join("emu.sh"))
                .arg(mode)
                .current_dir(&d)
                .env("PATH", &path)
                .env("CCM_SMOKE_BOX", d.join("box"))
                .env_remove("CCM_SMOKE_ADB_PORT")
                .env_remove("CCM_SMOKE_EMU_PORT");
            for (k, v) in ports {
                c.env(k, v);
            }
            let out = c.output().unwrap();
            let calls = std::fs::read_to_string(&log).unwrap_or_default();
            (out, calls)
        };
        for mode in ["env", "up", "down"] {
            for ports in [
                &[][..],
                &[("CCM_SMOKE_ADB_PORT", "5201")][..],
                &[("CCM_SMOKE_EMU_PORT", "5702")][..],
            ] {
                let (out, calls) = run(mode, ports);
                let err = String::from_utf8_lossy(&out.stderr);
                assert_eq!(
                    out.status.code(),
                    Some(2),
                    "{mode} {ports:?}：没给端口该拒、退 2：{err}"
                );
                assert!(
                    err.contains("CCM_SMOKE_ADB_PORT") && err.contains("CCM_SMOKE_EMU_PORT"),
                    "{mode} {ports:?}：那一句该点名两个变量：{err}"
                );
                assert!(out.stdout.is_empty(), "{mode} {ports:?}：拒了还印了东西");
                assert!(
                    calls.is_empty(),
                    "{mode} {ports:?}：拒了还激活了工具链 / 碰了 adb：{calls}"
                );
            }
        }
        let (out, _) = run(
            "env",
            &[
                ("CCM_SMOKE_ADB_PORT", "5201"),
                ("CCM_SMOKE_EMU_PORT", "5702"),
            ],
        );
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            said.contains("ANDROID_ADB_SERVER_PORT=5201")
                && said.contains("ANDROID_SERIAL=emulator-5702"),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 设备测入口：gradle 每一趟都带 `--no-daemon`；跑之前先装上 app、`pm clear` 清它的数据，
    /// 而且 `pm clear` 真成了（退出码 0 ＋ 回 `Success`）才往下跑 —— 清不掉就红，不带着上一趟的数据跑
    /// （「从没连过服务器 ⇒ 落在服务器列表」那一支才走得到）。拿假的 gradlew / adb 在临时目录里跑那份脚本。
    #[test]
    fn the_device_test_entry_clears_the_app_data_and_stops_when_it_cannot() {
        use guard_core::contains_word;
        let src = root().join("src/mobile/scripts/android-test.sh");
        let run = |clear_says: &str, clear_rc: i32| -> (bool, Vec<String>) {
            let d = test_home::scratch(&format!("android-test-{clear_says}-{clear_rc}"));
            std::fs::create_dir_all(d.join("scripts")).unwrap();
            std::fs::create_dir_all(d.join("bin")).unwrap();
            std::fs::write(
                d.join("scripts/android-test.sh"),
                std::fs::read(&src).unwrap(),
            )
            .unwrap();
            let log = d.join("calls");
            let fake = |name: &str, body: String| test_home::write_exe(&d.join(name), &body);
            fake(
                "gradlew",
                format!("#!/bin/sh\necho \"gradlew $*\" >> '{}'\n", log.display()),
            );
            fake(
                "bin/adb",
                format!(
                    "#!/bin/sh\necho \"adb $*\" >> '{}'\ncase \"$*\" in *\"pm clear\"*) printf '%s\\r\\n' '{clear_says}'; exit {clear_rc};; esac\n",
                    log.display()
                ),
            );
            let path = format!(
                "{}:{}",
                d.join("bin").display(),
                std::env::var("PATH").unwrap_or_default()
            );
            let out = Command::new("bash")
                .arg(d.join("scripts/android-test.sh"))
                .current_dir(&d)
                .env("PATH", path)
                .output()
                .unwrap();
            let calls: Vec<String> = std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect();
            let _ = std::fs::remove_dir_all(&d);
            (out.status.success(), calls)
        };
        let at = |calls: &[String], word: &str| calls.iter().position(|c| contains_word(c, word));
        let (ok, calls) = run("Success", 0);
        assert!(ok, "清得掉时入口该跑完退 0：{calls:#?}");
        let (install, clear, connected) = (
            at(&calls, ":app:installDebug"),
            at(&calls, "clear"),
            at(&calls, "connectedDebugAndroidTest"),
        );
        assert!(
            install.is_some()
                && clear.is_some()
                && connected.is_some()
                && install < clear
                && clear < connected,
            "顺序该是 装 app → pm clear → 设备测：{calls:#?}"
        );
        let gradle: Vec<&String> = calls
            .iter()
            .filter(|c| c.split_whitespace().next() == Some("gradlew"))
            .collect();
        assert_eq!(
            gradle.len(),
            3,
            "gradle 该跑三趟（装 app · 两趟设备测）：{calls:#?}"
        );
        for c in gradle {
            assert!(
                contains_word(c, "--no-daemon"),
                "gradle 没带 --no-daemon（守护进程会留在 scope 里占着槽位）：{c}"
            );
        }
        for (says, rc) in [("Failed", 1), ("Failed", 0), ("Success", 1)] {
            let (ok, calls) = run(says, rc);
            assert!(
                !ok,
                "pm clear 回 `{says}`、退出码 {rc} 时入口该红：{calls:#?}"
            );
            assert_eq!(
                at(&calls, "connectedDebugAndroidTest"),
                None,
                "pm clear 没成（`{says}` / {rc}）还接着跑了设备测：{calls:#?}"
            );
        }
    }

    /// 一棵三层的假仓：main 上一个提交 → 合并用的分支 `merge` 再改一份手机读的文件 → 干活的分支 `work` 从 `merge` 开、只改界面。
    /// 返回 (仓, main 那一个, mg 那一个)。
    fn three_tier_repo(tag: &str) -> (PathBuf, String, String) {
        let d = test_home::scratch(tag);
        let head = |d: &Path| {
            let o = Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(d)
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        git(&d, &["init", "-q", "-b", "main"]);
        write(&d, "README", "base\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let a = head(&d);
        git(&d, &["checkout", "-q", "-b", "merge"]);
        write(&d, "src/mobile/app/X.kt", "other lane\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "other lane"]);
        let b = head(&d);
        git(&d, &["checkout", "-q", "-b", "work"]);
        write(&d, "src/frontend/ui/x.ts", "mine\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "mine"]);
        (d, a, b)
    }

    /// ★ 「这棵树自己改了哪些」的起点（`base.sh`，quick-check 挑段与 gate-affected 挑格都用它）：
    /// 分支设了上游 ⇒ 与上游的 merge-base；没设 ⇒ origin/main；再没有 ⇒ main。上游比 origin/main 先认。
    /// 连着 quick-check 的计划核：别的路在合并分支上改了手机读的文件，这条分支设了上游就不该因此跑手机那一套。
    #[test]
    fn the_base_is_the_branch_upstream_then_origin_main_then_main() {
        let (d, a, b) = three_tier_repo("base");
        let base = |d: &Path| {
            let o = bash(&root().join("tests/scripts/base.sh"), &[], d);
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        let plan = |d: &Path| {
            let o = bash(&root().join("tests/scripts/quick-check.sh"), &["--plan"], d);
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        assert_eq!(base(&d), format!("{a} main"));
        let p = plan(&d);
        guard_core::pin_line(&p, "MOBILE: 跑 —— 改到 src/mobile/app/X.kt")
            .unwrap_or_else(|e| panic!("对着 main 算，别的路那一份也算进来：{e}\n{p}"));
        git(&d, &["update-ref", "refs/remotes/origin/main", &b]);
        assert_eq!(base(&d), format!("{b} origin/main"));
        git(&d, &["update-ref", "refs/remotes/origin/main", &a]);
        git(&d, &["branch", "-q", "--set-upstream-to=merge"]);
        assert_eq!(base(&d), format!("{b} merge"), "设了上游却没先认上游");
        let p = plan(&d);
        guard_core::pin_line(
            &p,
            "MOBILE: 不跑 —— 相对 merge 的改动没有一条落在它读的面上（gate-affected/map）",
        )
        .unwrap_or_else(|e| panic!("别的路改的手机文件算到了这条分支头上：{e}\n{p}"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 生成物落在提交外（`generated-drift.sh`，quick-check 末尾与门禁 `generated` 格调它）：每个登记的生成物目录里
    /// 改过的 · 删掉的 · 没跟踪的逐份印出、退 1；生成物目录外的改动不算；干净 ⇒ 退 0 不出声；不在 git 仓里 ⇒ 退 2。
    #[test]
    fn generated_drift_names_every_uncommitted_file_in_each_generated_dir() {
        let d = test_home::scratch("gen-drift");
        let drift = |d: &Path| bash(&root().join("tests/scripts/generated-drift.sh"), &[], d);
        let o = drift(&d);
        assert_eq!(o.status.code(), Some(2), "不在 git 仓里却没说判不了");
        git(&d, &["init", "-q", "-b", "main"]);
        for dir in crate::ts_export_guard::REGISTERED {
            write(&d, &format!("{dir}/Kept.ts"), "1\n");
            write(&d, &format!("{dir}/Gone.ts"), "1\n");
        }
        write(&d, "src/other/x.ts", "1\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let o = drift(&d);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stdout)
        );
        assert!(o.stdout.is_empty());
        let mut want = BTreeSet::new();
        for dir in crate::ts_export_guard::REGISTERED {
            write(&d, &format!("{dir}/Kept.ts"), "2\n");
            std::fs::remove_file(d.join(format!("{dir}/Gone.ts"))).unwrap();
            write(&d, &format!("{dir}/New.ts"), "1\n");
            want.extend(["Kept.ts", "Gone.ts", "New.ts"].map(|f| format!("{dir}/{f}")));
        }
        write(&d, "src/other/x.ts", "2\n");
        let o = drift(&d);
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(1), "{said}");
        let got: BTreeSet<String> = said.lines().map(|l| l[3..].to_string()).collect();
        assert_eq!(got, want, "印出来的与没提交的生成物对不上");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 重打生成物（`generated-drift.sh --write`）不在作业里、PATH 上有 devsched ⇒ 整趟交给它：申请带 `own`
    /// （只派可信机器、跑完照项目配置 `pulldirs` 拉回生成物目录），命令就是同一条 `--write`；本机一个生成器都不起。
    /// 在作业里（`DEVSCHED_JOB`）⇒ 原地重打、不调 devsched；只比不写的那一路照旧原地跑。
    #[test]
    fn regenerating_hands_itself_to_devsched_as_an_own_trip() {
        let d = test_home::scratch("gen-own");
        // 重打只在合并树（树况登的合并分支）里跑：夹具仓开在那一条上
        git(&d, &["init", "-q", "-b", &merge_branch()]);
        write(&d, "src/frontend/shell/Cargo.toml", "\n");
        let calls = d.join("calls");
        exe(
            &d,
            "bin/devsched",
            &format!(
                "#!/bin/sh\nprintf 'devsched %s\\n' \"$*\" >> '{}'\nexit 0\n",
                calls.display()
            ),
        );
        exe(
            &d,
            "bin/cargo",
            &format!(
                "#!/bin/sh\nprintf 'cargo %s\\n' \"$1\" >> '{}'\nexit 1\n",
                calls.display()
            ),
        );
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = |args: &[&str], job: &str| {
            let _ = std::fs::remove_file(&calls);
            if !job.is_empty() {
                tree_facts(&d);
            }
            let o = Command::new("bash")
                .arg(root().join("tests/scripts/generated-drift.sh"))
                .args(args)
                .current_dir(&d)
                .env("PATH", &path)
                .env("DEVSCHED_JOB", job)
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .output()
                .unwrap();
            (o, std::fs::read_to_string(&calls).unwrap_or_default())
        };
        let (o, said) = run(&["--write"], "");
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stdout)
        );
        // 整份调用记录逐字比：只调一次 devsched（申请带 own 与要的能力、命令是同一条 --write），本机一个生成器都不起
        assert_eq!(
            said,
            "devsched --req own cpus=8 mem=6 need=cargo,nodejs,gui -- bash tests/scripts/generated-drift.sh --write\n"
        );
        // 作业里 · 只比不写：原地重打（假 cargo 第一下就退 1，所以只记那一下），不调 devsched
        let (_, said) = run(&["--write"], "local:1");
        assert_eq!(said, "cargo metadata\n", "作业里原地重打");
        let (_, said) = run(&[], "");
        assert_eq!(said, "cargo metadata\n", "只比不写的那一路原地跑");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 重打只在合并树里：分支不是树况登的合并分支（`merge_branch()` 读出的那一条）⇒ `--write` 退 2、说重打只在合并树里，
    /// 不调 devsched、不起 cargo、生成物与金样一个字节不动；作业里（树况先在那条分支上算好）同样拦。
    /// 同一仓切到那一条 ⇒ 作业外照常交给调度、作业里照常往下起 cargo。
    #[test]
    fn regenerating_only_runs_in_a_merge_tree() {
        let d = test_home::scratch("gen-merge-only");
        git(&d, &["init", "-q", "-b", "dev/p404"]);
        write(&d, "src/frontend/shell/Cargo.toml", "\n");
        let gen = "src/frontend/ui/generated/Kept.ts";
        // 假仓里现造的金样：路径按段拼，源码里不写「夹具目录名/文件名」整串（夹具地址判据认整串，这份不是仓里的夹具）
        let kept = ["tests", "__fixtures__", "a.json"].join("/");
        let golden = format!("{}/{kept}", guard_core::addr::FRESH_GOLDEN_DIR);
        write(&d, gen, "old\n");
        write(&d, &kept, "old\n");
        write(&d, &golden, "fresh\n");
        let calls = d.join("calls");
        for tool in ["devsched", "cargo", "node"] {
            exe(
                &d,
                &format!("bin/{tool}"),
                &format!(
                    "#!/bin/sh\nprintf '{tool} %s\\n' \"$*\" >> '{}'\nexit 0\n",
                    calls.display()
                ),
            );
        }
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        // 作业里（`job` 非空）：编译机上没有 .git，树况是派出去之前在本机那条分支上算好、随源码送去的那一份
        let run_with = |job: &str, refresh: bool| {
            let _ = std::fs::remove_file(&calls);
            if refresh && !job.is_empty() {
                tree_facts(&d);
            }
            let o = Command::new("bash")
                .arg(root().join("tests/scripts/generated-drift.sh"))
                .arg("--write")
                .current_dir(&d)
                .env("PATH", &path)
                .env("DEVSCHED_JOB", job)
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .output()
                .unwrap();
            (
                String::from_utf8_lossy(&o.stdout).to_string(),
                o.status.code(),
                std::fs::read_to_string(&calls).unwrap_or_default(),
            )
        };
        let run = |job: &str| run_with(job, true);
        let merge = merge_branch();
        let near = format!("{merge}2");
        let last = merge.rsplit('/').next().unwrap().to_string();
        assert_ne!(
            last, merge,
            "登的合并分支要带前缀，反例「只取最后一段」才有意思"
        );
        // 不是合并树时脚本说的那一整行（照整行认）
        let refused = |branch: &str| {
            format!("generated-drift: 重打只在合并树里（合并分支登在 tests/scripts/tree-facts.sh）；这里是 {branch} —— 一个字节不写")
        };
        for branch in ["dev/p404", "main", near.as_str(), last.as_str(), "w0/mg1"] {
            git(&d, &["checkout", "-q", "-B", branch]);
            for job in ["", "local:1"] {
                let (out, code, said) = run(job);
                assert_eq!(code, Some(2), "{branch}（作业 {job:?}）：{out}");
                assert!(
                    guard_core::pin_line(&out, &refused(branch)).is_ok(),
                    "{branch}（作业 {job:?}）没说重打只在合并树里：{out}"
                );
                assert_eq!(said, "", "{branch}（作业 {job:?}）上起了别的程序");
                let read = |rel: &str| std::fs::read_to_string(d.join(rel)).unwrap_or_default();
                assert_eq!(read(gen), "old\n", "{branch} 上动了生成物");
                assert_eq!(read(&kept), "old\n", "{branch} 上拷回了金样");
                assert_eq!(read(&golden), "fresh\n", "{branch} 上动了现打的金样");
            }
        }
        // 作业里只照随源码送去的树况认、不问 git：树况在开发分支（循环最后那一条）上算好，切到合并分支不重算 ⇒ 仍拦
        git(&d, &["checkout", "-q", "-B", &merge]);
        let (out, code, said) = run_with("local:1", false);
        assert_eq!(code, Some(2), "作业里问了 git、没照树况认：{out}");
        assert_eq!(said, "", "作业里照旧树况该拦却起了别的程序");
        // 旧树况（还没有 merge-tree 那一份）⇒ 照样拦，说树况是旧的
        std::fs::remove_file(d.join(".ccm-tree/merge-tree")).unwrap();
        let (out, code, said) = run_with("local:1", false);
        assert_eq!(code, Some(2), "{out}");
        assert!(
            guard_core::pin_line(
                &out,
                "generated-drift: 树况是旧的（没有 merge-tree），认不出是不是合并树 —— 一个字节不写；作业外重跑一趟"
            )
            .is_ok(),
            "没说树况是旧的：{out}"
        );
        assert_eq!(said, "");
        let (out, code, said) = run("");
        assert_eq!(code, Some(0), "{out}");
        assert_eq!(
            said,
            "devsched --req own cpus=8 mem=6 need=cargo,nodejs,gui -- bash tests/scripts/generated-drift.sh --write\n",
            "合并树上没照常交给调度"
        );
        // 作业里在合并树上：不拦，往下起 cargo（假 cargo 报不出包 ⇒ 后面判不了，与合并树无关）
        let (out, _, said) = run("local:1");
        // 拦下的那几句（不是合并树 · 树况是旧的）都以「一个字节不写」收尾：一句都没有
        assert!(
            !guard_core::contains_word(&out, "一个字节不写"),
            "合并树上作业里被拦：{out}"
        );
        // 假 cargo 与假 node 在同一条管道里，谁先记下不定：只认 cargo 起过
        assert!(
            said.lines().any(|l| l.starts_with("cargo metadata")),
            "合并树上作业里没往下重打：{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 重打（`--write` 与只比不写的那一路同一段）清掉没人导出的旧 TS：带 ts-rs 头、这一趟没被重写的删掉，手机 Kotlin 照清过的 TS 生成；
    /// 别的生成器写的（不带 ts-rs 头）不碰。只比不写 ⇒ 那份旧 TS 成「删掉」、印出、退 1。
    #[test]
    fn regenerating_sweeps_ts_nobody_exports_before_kotlin() {
        const HEAD: &str = "// This file was generated by [ts-rs](https://github.com/Aleph-Alpha/ts-rs). Do not edit this file manually.\n";
        let d = test_home::scratch("gen-sweep");
        // 重打只在合并树（树况登的合并分支）里跑：夹具仓开在那一条上
        git(&d, &["init", "-q", "-b", &merge_branch()]);
        let gen = "src/frontend/ui/generated";
        let kt =
            "src/mobile/core-wire/src/main/kotlin/com/ccmonitor/mobile/core/wire/gen/Generated.kt";
        // 两棵 workspace 都在：少一棵 ⇒ 认不出谁没人导出、不清
        write(&d, "src/backend/Cargo.toml", "\n");
        write(&d, "src/frontend/shell/Cargo.toml", "\n");
        write(
            &d,
            &format!("{gen}/files/Kept.ts"),
            &format!("{HEAD}export type Kept = 1;\n"),
        );
        write(
            &d,
            &format!("{gen}/files/Gone.ts"),
            &format!("{HEAD}export type Gone = 1;\n"),
        );
        write(
            &d,
            &format!("{gen}/Other.ts"),
            "// This file was generated by some_test. Do not edit this file manually.\n",
        );
        // 假 cargo：metadata 报一个依赖 ts-rs 的包；test 只重写照常导出的那一份
        exe(
            &d,
            "bin/cargo",
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n metadata) echo '{{\"packages\":[{{\"name\":\"p\",\"dependencies\":[{{\"name\":\"ts-rs\"}}]}}]}}' ;;\n test) printf '%s' '{HEAD}export type Kept = 1;\n' > '{}' ;;\nesac\n",
                d.join(gen).join("files/Kept.ts").display()
            ),
        );
        // 假手机生成器：把它看到的 TS 文件名写进 Kotlin
        write(
            &d,
            "tests/scripts/gen-kotlin-wire.mjs",
            &format!(
                "import {{ readdirSync, writeFileSync, mkdirSync }} from \"node:fs\";\n\
                 const seen = readdirSync({:?}, {{ recursive: true }}).filter((f) => f.endsWith(\".ts\")).sort();\n\
                 mkdirSync({:?}, {{ recursive: true }});\n\
                 writeFileSync({:?}, seen.join(\"\\n\") + \"\\n\");\n",
                d.join(gen).display().to_string(),
                d.join(kt).parent().unwrap().display().to_string(),
                d.join(kt).display().to_string()
            ),
        );
        // 假生成器照 JS 的默认排序（码位）写，基线也照它排
        write(&d, kt, "Other.ts\nfiles/Gone.ts\nfiles/Kept.ts\n");
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        // 脚本只清开跑前一秒以前写的（盘只记到秒时不误删这一趟写的）：夹具的 TS 摸成早就写好的
        let age = || {
            for f in ["files/Kept.ts", "files/Gone.ts", "Other.ts"] {
                let p = d.join(gen).join(f);
                if p.exists() {
                    let ok = Command::new("touch")
                        .args(["-d", "@1000000000"])
                        .arg(&p)
                        .status()
                        .unwrap();
                    assert!(ok.success(), "摸不了 {}", p.display());
                }
            }
        };
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = |args: &[&str]| {
            tree_facts(&d);
            Command::new("bash")
                .arg(root().join("tests/scripts/generated-drift.sh"))
                .args(args)
                .current_dir(&d)
                .env("PATH", &path)
                .env("DEVSCHED_JOB", "local:1")
                .output()
                .unwrap()
        };
        // 只比不写：旧 TS 被清成「删掉」，Kotlin 跟着变 ⇒ 两份都印出、退 1
        age();
        let o = run(&[]);
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(1), "{said}");
        let got: BTreeSet<String> = said.lines().map(|l| l[3..].to_string()).collect();
        assert_eq!(
            got,
            BTreeSet::from([format!("{gen}/files/Gone.ts"), kt.to_string()])
        );
        git(&d, &["checkout", "-q", "HEAD", "--", "src"]);
        // 重打：旧 TS 不在、Kotlin 里没有它，照常导出的与别的生成器写的都还在
        age();
        let o = run(&["--write"]);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stdout)
        );
        assert!(
            !d.join(gen).join("files/Gone.ts").exists(),
            "没人导出的旧 TS 还在"
        );
        assert_eq!(
            std::fs::read_to_string(d.join(kt)).unwrap(),
            "Other.ts\nfiles/Kept.ts\n"
        );
        assert!(
            d.join(gen).join("Other.ts").exists(),
            "别的生成器写的被清了"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 重打（`--write`）一趟照依赖先后到位：现算写的那几条判据（脚本 `derived=(…)`）与 `export_bindings` 同一趟跑，
    /// 金样那一形只拷回这一趟落下的，头一趟红了再跑一趟要全绿；手机 Kotlin 照这一趟写好的界面命令表生成。
    /// 第二趟还红 ⇒ 判不了、退 2。
    #[test]
    fn regenerating_lands_the_derived_tables_before_kotlin() {
        let d = test_home::scratch("gen-derived");
        git(&d, &["init", "-q", "-b", &merge_branch()]);
        let cmds = "src/frontend/ui/generated/files/TypedCommands.ts";
        let doc = "src/doc/IPC-COMMANDS.md";
        let kt =
            "src/mobile/core-wire/src/main/kotlin/com/ccmonitor/mobile/core/wire/gen/Generated.kt";
        let fresh = guard_core::addr::FRESH_GOLDEN_DIR;
        let other = format!("{fresh}/src/other.md");
        let other = other.as_str();
        write(&d, "src/backend/Cargo.toml", "\n");
        write(&d, "src/frontend/shell/Cargo.toml", "\n");
        write(&d, cmds, "old\n");
        write(&d, doc, "old\n");
        write(&d, kt, "old\n");
        // 假 cargo：带着界面命令表那条判据跑、盘上那份不是新的 ⇒ 写成新的、红（判据现算写的那一形）；
        //   带着协议参考那条跑、仓里那份不是新的 ⇒ 现打的落 `.build/golden/`、红（金样那一形）
        let fake = |always_red: bool| {
            format!(
                "#!/bin/sh\ncase \"$1\" in\n metadata) echo '{{\"packages\":[{{\"name\":\"p\",\"dependencies\":[{{\"name\":\"ts-rs\"}}]}}]}}' ;;\n test) rc=0\n  case \"$*\" in *the_ui_command_map_is_what_the_types_say*) [ \"$(cat '{c}')\" = new ] || {{ echo new > '{c}'; rc=101; }} ;; esac\n  case \"$*\" in *the_protocol_reference_is_what_the_code_generates*) [ \"$(cat '{o}')\" = new ] || {{ mkdir -p '{g}'; echo new > '{g}/IPC-COMMANDS.md'; rc=101; }} ;; esac\n  {red}exit $rc ;;\nesac\n",
                c = d.join(cmds).display(),
                o = d.join(doc).display(),
                g = d.join(fresh).join("src/doc").display(),
                red = if always_red { "rc=101; " } else { "" },
            )
        };
        exe(&d, "bin/cargo", &fake(false));
        // 假手机生成器：把界面命令表原文写进 Kotlin
        write(
            &d,
            "tests/scripts/gen-kotlin-wire.mjs",
            &format!(
                "import {{ readFileSync, writeFileSync }} from \"node:fs\";\nwriteFileSync({:?}, readFileSync({:?}, \"utf8\"));\n",
                d.join(kt).display().to_string(),
                d.join(cmds).display().to_string()
            ),
        );
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-q", "-m", "base"]);
        // 别的判据早先落下、人还没对过的现打金样：这一趟不碰
        write(&d, other, "not reviewed\n");
        let ok = Command::new("touch")
            .args(["-d", "@1000000000"])
            .arg(d.join(other))
            .status()
            .unwrap();
        assert!(ok.success());
        let path = format!(
            "{}:{}",
            d.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = || {
            tree_facts(&d);
            Command::new("bash")
                .arg(root().join("tests/scripts/generated-drift.sh"))
                .arg("--write")
                .current_dir(&d)
                .env("PATH", &path)
                .env("DEVSCHED_JOB", "local:1")
                .output()
                .unwrap()
        };
        let o = run();
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(0), "{said}");
        let read = |rel: &str| std::fs::read_to_string(d.join(rel)).unwrap_or_default();
        assert_eq!(read(cmds), "new\n", "界面命令表没在重打里写");
        assert_eq!(read(kt), "new\n", "Kotlin 照的是旧的界面命令表");
        assert_eq!(read(doc), "new\n", "协议参考现打的没拷回");
        assert!(
            !d.join(fresh).join("src/doc/IPC-COMMANDS.md").exists(),
            "拷回了却没删现打的那份"
        );
        assert_eq!(read(other), "not reviewed\n", "别的判据落下的金样被拷走了");
        // 第二趟还红（判据自己坏了）⇒ 判不了
        exe(&d, "bin/cargo", &fake(true));
        let o = run();
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(2), "{said}");
        assert!(said.contains("判不了"), "{said}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★ 重打里现算写的那几条判据（`generated-drift.sh` 的 `derived=(…)`）每个名字在 `tests/` 底下恰好是一条测试函数：
    /// 改名漏改脚本 ⇒ cargo 的过滤一条都不选中，重打静静漏掉那几份。
    #[test]
    fn regenerating_names_derived_tables_that_exist() {
        let files = guard_core::scan_tree_excluding(&root().join("tests"), &["rs"], &[]);
        assert!(
            files.len() > 50,
            "tests/ 只扫到 {} 份 —— 人群坏了",
            files.len()
        );
        let s = std::fs::read_to_string(root().join("tests/scripts/generated-drift.sh")).unwrap();
        let open = "\nderived=(";
        let at = guard_core::find_pinned(&s, open)
            .unwrap_or_else(|e| panic!("generated-drift.sh 里找不到 derived=(…)：{e}"));
        let tail = &s[at + open.len()..];
        let names: Vec<&str> = tail[..tail.find(')').expect("名单没有收尾的 )")]
            .split_whitespace()
            .collect();
        assert!(!names.is_empty(), "derived=(…) 是空的");
        for n in names {
            let sig = format!("fn {n}(");
            let hits = files
                .iter()
                .filter(|(_, t)| guard_core::find_pinned(t, &sig).is_ok())
                .count();
            assert_eq!(
                hits, 1,
                "derived=(…) 写了「{n}」，tests/ 里有 {hits} 条同名测试（改名没跟上？）"
            );
        }
    }

    /// ★ 重打金样（`bless-golden.sh`）：金样判据落在 `.build/golden/` 下的现打那份逐份拷回仓里原处、删掉现打的那份、逐份印出；
    /// 一份都没有 ⇒ 退 1。落点取判据那一侧的 [`guard_core::addr::FRESH_GOLDEN_DIR`]：两边对不上这条就红。
    #[test]
    fn bless_golden_copies_each_fresh_golden_back_and_clears_it() {
        let d = test_home::scratch("bless");
        git(&d, &["init", "-q", "-b", "main"]);
        let bless = |d: &Path| bash(&root().join("tests/scripts/bless-golden.sh"), &[], d);
        write(&d, "tests/g/a.json", "old\n");
        let fresh = guard_core::addr::FRESH_GOLDEN_DIR;
        write(&d, &format!("{fresh}/tests/g/a.json"), "new\n");
        write(&d, &format!("{fresh}/src/doc/X.md"), "doc\n");
        let o = bless(&d);
        let said = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(0), "{said}");
        let got: BTreeSet<&str> = said.lines().collect();
        assert_eq!(
            got,
            BTreeSet::from(["重打 src/doc/X.md", "重打 tests/g/a.json"])
        );
        let read = |rel: &str| std::fs::read_to_string(d.join(rel)).unwrap();
        assert_eq!(read("tests/g/a.json"), "new\n");
        assert_eq!(read("src/doc/X.md"), "doc\n");
        assert!(!d.join(fresh).exists(), "拷回之后现打的那份还在");
        let o = bless(&d);
        assert_eq!(o.status.code(), Some(1), "没有现打的金样却没说");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 假 gh：照假远端（`FAKE_ORIGIN`）上分支此刻指哪个提交答 run —— next 指着被问的提交才有 run 1、main 指着才有 run 2
    /// （推之前问就是空的，同 GitHub：push 那一下才起 run）。结论由 `FAKE_NEXT` · `FAKE_MAIN` 给；
    /// `FAKE_NEXT_OLD` 非空 = 推之前 next 已经是这个提交、run 1 是上一趟（结论就是它），`run rerun 1 --failed` 之后 run 1 换成第 2 次尝试、
    /// 结论取 `FAKE_NEXT`（重跑记在 `FAKE_STATE/rerun`）。没想到的调用退 9。
    const FAKE_GH: &str = r#"#!/usr/bin/env bash
a="$*"
at() { git -C "$FAKE_ORIGIN" rev-parse -q --verify "refs/heads/$1" 2>/dev/null; }
sha_of() { local p; for p in "$@"; do [ "$prev" = --commit ] && { echo "$p"; return; }; prev=$p; done; }
case "$a" in
  "auth status") exit 0 ;;
  run\ list*--branch\ next*) [ "$(at next)" = "$(sha_of "$@")" ] && echo 1; exit 0 ;;
  run\ list*--branch\ main*) [ "$(at main)" = "$(sha_of "$@")" ] && echo 2; exit 0 ;;
  "run rerun 1 --failed") : > "$FAKE_STATE/rerun"; exit 0 ;;
  run\ view\ *--log-failed*) echo "fake log" ;;
  run\ view\ *)
    id=$3; c=$FAKE_NEXT; n=1
    [ "$id" = 1 ] && [ -n "$FAKE_NEXT_OLD" ] && { if [ -e "$FAKE_STATE/rerun" ]; then n=2; else c=$FAKE_NEXT_OLD; fi; }
    [ "$id" = 2 ] && c=$FAKE_MAIN
    case "$a" in
      *"--json url"*) echo "https://ci.invalid/$id" ;;
      *"--json attempt"*) echo "$n" ;;
      *"--json status,conclusion,jobs"*) echo "completed $c 1/1" ;;
      *"--json status,conclusion"*) echo "completed $c" ;;
      *"--json jobs"*) printf '%s\tbuild\thttps://ci.invalid/%s/job\n' "$c" "$id" ;;
      *"--json conclusion"*) echo "$c" ;;
      *) echo "fake gh: 没想到的调用 $a" >&2; exit 9 ;;
    esac ;;
  *) echo "fake gh: 没想到的调用 $a" >&2; exit 9 ;;
esac
"#;

    /// 假锁里那一个 registry 包：叫 [`VULN_DEP`] 的那个，假 OSV 给它一条有修复版的公告；别的都没公告。
    const CLEAN_DEP: &str = "demo-dep";
    const VULN_DEP: &str = "demo-vuln";
    const VULN_ID: &str = "RUSTSEC-0000-0001";

    fn fake_cargo_lock(dep: &str) -> String {
        format!("version = 4\n\n[[package]]\nname = \"{dep}\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n")
    }

    /// 只听 127.0.0.1 的假 OSV：`/v1/querybatch` 问几个包就回几条，[`VULN_DEP`] 那条带 [`VULN_ID`]，别的空；
    /// `/v1/vulns/<VULN_ID>` 回那条公告（1.0.1 修了）。返回它的根地址。
    fn fake_osv() -> String {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut conn) = conn else { continue };
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; len];
                let _ = reader.read_exact(&mut body);
                let reply = if first.contains(&format!("/v1/vulns/{VULN_ID}")) {
                    serde_json::json!({
                        "id": VULN_ID,
                        "summary": "fixture",
                        "affected": [{
                            "package": { "name": VULN_DEP, "ecosystem": "crates.io" },
                            "ranges": [{ "type": "SEMVER", "events": [{ "introduced": "0" }, { "fixed": "1.0.1" }] }]
                        }]
                    })
                } else {
                    let queries = serde_json::from_slice::<serde_json::Value>(&body)
                        .ok()
                        .and_then(|v| v["queries"].as_array().cloned())
                        .unwrap_or_default();
                    let results: Vec<_> = queries
                        .iter()
                        .map(|q| {
                            if q["package"]["name"] == VULN_DEP {
                                serde_json::json!({ "vulns": [{ "id": VULN_ID }] })
                            } else {
                                serde_json::json!({})
                            }
                        })
                        .collect();
                    serde_json::json!({ "results": results })
                }
                .to_string();
                let _ = write!(
                    conn,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        format!("http://{addr}")
    }

    /// 在假远端（本地裸仓）上跑一趟 push-candidate：主工作树在 main 上，要推的分支（脚本认的 `w8/<名>`，名取 `x`）比 main 多一个提交；gh 是上面那个假的。
    /// 返回（退出码是否 0 · 输出 · 跑完后 origin 上 main 的提交 · 要推的那个提交）。
    /// 要推的提交上记着 `trust-ci AFFECTED: OK`（本机门禁那一条记录）。
    fn push_on_fake_remote(next: &str, main: &str) -> (bool, String, String, String) {
        push_on_fake_remote_opts(&Push {
            next,
            main,
            ..Push::default()
        })
    }

    /// 同上，要推的提交里那两份 Cargo.lock 各放一个叫 `dep` 的 registry 包。
    fn push_on_fake_remote_with(
        dep: &str,
        next: &str,
        main: &str,
    ) -> (bool, String, String, String) {
        push_on_fake_remote_opts(&Push {
            dep,
            next,
            main,
            ..Push::default()
        })
    }

    /// 一趟假推送的设定。
    struct Push<'a> {
        /// 锁里放的那个 registry 包。
        dep: &'a str,
        /// next 上那一趟（重跑时是重跑那一次）的结论 · main 上那一趟的结论。
        next: &'a str,
        main: &'a str,
        /// 要推的提交上记的本机门禁记录（git notes 的正文）；`None` = 没记。
        note: Option<&'a str>,
        /// 非空 = 推之前 next 已经是这个提交，上一趟 CI 的结论是它。
        next_old: &'a str,
        /// main 上头一个提交打的标签（上一版）；`gap` = 标签之后 main 上再多两个提交才分出要推的那一支。
        tag: Option<&'a str>,
        gap: bool,
        /// `Some(原因)` ⇒ 命令行带 `--rerun <原因>`。
        rerun: Option<&'a str>,
        /// 要推的提交上先已记着的一条重跑记录（上一回 `--rerun` 留下的）。
        prior_rerun: Option<&'a str>,
    }
    impl Default for Push<'_> {
        fn default() -> Self {
            Push {
                dep: CLEAN_DEP,
                next: "success",
                main: "success",
                note: Some("trust-ci AFFECTED: OK"),
                next_old: "",
                tag: None,
                gap: false,
                rerun: None,
                prior_rerun: None,
            }
        }
    }

    fn push_on_fake_remote_opts(o: &Push) -> (bool, String, String, String) {
        let Push {
            dep,
            next,
            main,
            note,
            next_old,
            tag,
            gap,
            rerun,
            prior_rerun,
        } = *o;
        const NAME: &str = "x";
        let br = format!("w8/{NAME}");
        let d = test_home::scratch(&format!(
            "push-{dep}-{next}-{main}-{}-{next_old}",
            note.is_some()
        ));
        let git = |dir: &Path, args: &[&str]| -> String {
            let out = Command::new("git")
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .current_dir(dir)
                .env("HOME", &d)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}：{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&d, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git(&d, &["init", "-q", "-b", "main", "work"]);
        let work = d.join("work");
        git(&work, &["commit", "-q", "--allow-empty", "-m", "a"]);
        if let Some(tag) = tag {
            git(&work, &["tag", tag]);
        }
        if gap {
            for m in ["a2", "a3"] {
                git(&work, &["commit", "-q", "--allow-empty", "-m", m]);
            }
        }
        git(
            &work,
            &[
                "remote",
                "add",
                "origin",
                d.join("origin.git").to_str().unwrap(),
            ],
        );
        git(&work, &["push", "-q", "origin", "main"]);
        git(&work, &["checkout", "-q", "-b", &br]);
        // 推之前要过依赖漏洞判据（`dep-advisories.mjs --rev`）：要推的提交里放三份锁（各一个 registry 包）与空豁免表，
        // OSV 换成本地假的，不出网。
        let cargo_lock = fake_cargo_lock(dep);
        for (rel, body) in [
            ("src/backend/Cargo.lock", cargo_lock.as_str()),
            ("src/frontend/shell/Cargo.lock", cargo_lock.as_str()),
            (
                "package-lock.json",
                r#"{"lockfileVersion":3,"packages":{"":{},"node_modules/demo-dep":{"version":"1.0.0"}}}"#,
            ),
            ("tests/scripts/dep-advisories-waived.txt", ""),
        ] {
            let p = work.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "-q", "-m", "b"]);
        git(&work, &["checkout", "-q", "main"]);
        let sha = git(&work, &["rev-parse", &br]);
        if let Some(note) = note {
            git(&work, &["notes", "--ref=ccm-gate", "add", "-m", note, &sha]);
        }
        if let Some(prior) = prior_rerun {
            git(
                &work,
                &["notes", "--ref=ccm-push-rerun", "add", "-m", prior, &sha],
            );
        }
        if !next_old.is_empty() {
            git(
                &work,
                &["push", "-q", "origin", &format!("{sha}:refs/heads/next")],
            );
        }
        std::fs::create_dir_all(d.join("fake-state")).unwrap();
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (name, body) in [("gh", FAKE_GH), ("private-scan.sh", "exit 0\n")] {
            test_home::write_exe(&bin.join(name), body);
        }
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = Command::new("bash");
        cmd.arg(root().join("tests/scripts/push-candidate.sh"))
            .arg(NAME);
        if let Some(why) = rerun {
            cmd.args(["--rerun", why]);
        }
        let out = cmd
            .current_dir(&work)
            .env("PATH", path)
            .env("HOME", &d)
            // 记重跑那一条 git notes 要署名：用户机器上有，沙箱家里没有。
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t.invalid")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GATE_STATE_DIR", d.join("state"))
            .env("OSV_API", fake_osv())
            .env("FAKE_NEXT", next)
            .env("FAKE_MAIN", main)
            .env("FAKE_NEXT_OLD", next_old)
            .env("FAKE_ORIGIN", d.join("origin.git"))
            .env("FAKE_STATE", d.join("fake-state"))
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let remote_main = git(&d.join("origin.git"), &["rev-parse", "main"]);
        let remote_next = git(&d.join("origin.git"), &["branch", "--list", "next"]);
        let rerun_note = Command::new("git")
            .args(["notes", "--ref=ccm-push-rerun", "show", &sha])
            .current_dir(&work)
            .env("HOME", &d)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let reran = d.join("fake-state/rerun").exists();
        let said = format!(
            "{said}\n〔origin 上的 next：{remote_next:?}〕\n〔重跑过：{reran}〕\n〔重跑记录：{rerun_note:?}〕"
        );
        let _ = std::fs::remove_dir_all(&d);
        (out.status.success(), said, remote_main, sha)
    }

    /// ★ CI 只在 next 上跑：next 那一遍绿了就快进 main、退 0，不等 main 上再跑一遍（假 CI 给 main 那一遍报红也不管）。
    /// 反控：next 那一遍红 ⇒ 退非 0、main 不动。
    #[test]
    fn push_fast_forwards_main_once_next_is_green_without_waiting_for_main() {
        let (ok, said, remote_main, sha) = push_on_fake_remote("success", "failure");
        assert!(
            ok && said.contains("PUSH: OK"),
            "next 绿了却没退 0（不该等 main 上那一遍）：{said}"
        );
        assert_eq!(remote_main, sha, "next 绿了 main 却没快进：{said}");

        let (ok, said, remote_main, sha) = push_on_fake_remote("failure", "success");
        assert!(!ok, "next 上 CI 红了却退 0：{said}");
        assert_ne!(remote_main, sha, "next 红了 main 却动了：{said}");
    }

    /// ★ 推之前先过依赖漏洞判据：要推的提交里的锁带一个有修复版、没登豁免的公告 ⇒ 拒推，next 与 main 都不动。
    /// 正控是上面那条（同一假仓、锁干净 ⇒ 照常推）。
    #[test]
    fn push_refuses_a_commit_whose_lock_has_a_fixable_advisory() {
        let (ok, said, remote_main, sha) = push_on_fake_remote_with(VULN_DEP, "success", "success");
        assert!(!ok, "锁里有可修的公告，push-candidate 却退 0：{said}");
        assert_ne!(remote_main, sha, "判据红了 main 却动了：{said}");
        assert!(
            said.contains(VULN_ID) && said.contains("依赖漏洞判据没过"),
            "没点名那条公告、没说是依赖漏洞判据拦的：{said}"
        );
        assert!(
            said.contains("origin 上的 next：\"\""),
            "判据红了 next 却推出去了：{said}"
        );
    }

    /// ★ 推之前核本机门禁：要推的提交上没有 `gate-affected` 绿过的记录（git notes `ccm-gate`）⇒ 拒推，next 与 main 都不动；
    /// 记录只认 trust-ci · affected · full 三种（`none` 那一趟一格没挑，不算）。正控是上面几条（记着 trust-ci ⇒ 照常推）。
    #[test]
    fn push_refuses_a_commit_without_a_local_gate_record() {
        for note in [None, Some("none AFFECTED: OK")] {
            let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
                note,
                ..Push::default()
            });
            assert!(
                !ok,
                "没有本机门禁记录（{note:?}），push-candidate 却退 0：{said}"
            );
            assert_ne!(remote_main, sha, "没有本机门禁记录 main 却动了：{said}");
            assert!(
                said.contains("本机门禁"),
                "没说拦它的是本机门禁记录：{said}"
            );
            assert!(
                said.contains("origin 上的 next：\"\""),
                "没有本机门禁记录 next 却推出去了：{said}"
            );
        }
        let (ok, said, _, _) = push_on_fake_remote_opts(&Push {
            note: Some("full AFFECTED: OK"),
            ..Push::default()
        });
        assert!(
            ok && said.contains("PUSH: OK"),
            "记着 full 却没推成：{said}"
        );
    }

    /// ★ 补丁档的记录：只记 `patch` ⇒ 要带着跑过的格（`patch-cells <基的标签> …`），基的标签是要推的提交往前最近的那个
    /// （中间隔着几个提交照样认）；没带 · 标签对不上 ⇒ 拒推，next 与 main 都不动。对上 ⇒ 照推，并印出 Win11 真机手测要不要。
    #[test]
    fn push_checks_a_patch_record_against_the_previous_tag() {
        for note in [
            "patch AFFECTED: OK",
            "patch AFFECTED: OK\npatch-cells v0.0.0 cargo\nwin11 不要",
        ] {
            let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
                note: Some(note),
                tag: Some("v0.0.1"),
                gap: true,
                ..Push::default()
            });
            assert!(
                !ok,
                "补丁档记录不对（{note:?}），push-candidate 却退 0：{said}"
            );
            assert_ne!(remote_main, sha, "{said}");
            assert!(
                said.contains("本机门禁"),
                "没说拦它的是本机门禁记录：{said}"
            );
            assert!(
                said.contains("origin 上的 next：\"\""),
                "记录不对 next 却推出去了：{said}"
            );
        }
        let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
            note: Some(
                "patch AFFECTED: OK\npatch-cells v0.0.1 cargo\nwin11 要 src/frontend/shell/src/main.rs",
            ),
            tag: Some("v0.0.1"),
            gap: true,
            ..Push::default()
        });
        assert!(
            ok && said.contains("PUSH: OK"),
            "补丁档记录对得上却没推成：{said}"
        );
        assert_eq!(remote_main, sha, "{said}");
        assert!(
            said.contains("Win11 真机手测：要 src/frontend/shell/src/main.rs"),
            "没印出 Win11 真机手测要不要：{said}"
        );
    }

    /// ★ next 已经是这个提交（上一趟红、想重跑）：推送是空操作、不起新 run ⇒ 认这一提交在 next 上的那一趟。
    /// 红的那一趟不自己重跑（偶发红被重跑抹掉就没人知道）：没带 `--rerun <原因>` ⇒ 印红的 job、退非 0、main 不动；
    /// 原因为空 ⇒ 拒；带了 ⇒ 先在那个提交上记 `ccm-push-rerun`（首趟结论 · 红的 job 名与链接 · 原因），再 `gh run rerun --failed`
    /// 等重跑那一次，不拿上一趟的结论当这一趟的。上一趟已绿 ⇒ 直接认它，不重跑、不记。
    #[test]
    fn push_reruns_the_candidate_ci_when_next_already_has_this_commit() {
        for (rerun, what) in [(None, "没带 --rerun"), (Some(""), "--rerun 的原因是空的")] {
            let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
                next_old: "failure",
                rerun,
                ..Push::default()
            });
            assert!(!ok, "{what}，next 上一趟红却退 0：{said}");
            assert_ne!(remote_main, sha, "{what}，main 却动了：{said}");
            assert!(
                said.contains("〔重跑过：false〕") && said.contains("〔重跑记录：\"\"〕"),
                "{what}，却重跑了或记了重跑：{said}"
            );
            assert!(said.contains("--rerun"), "没说要怎样才重跑：{said}");
        }
        // 同一个提交上一回重跑留下的记录照样留着（新的一条接在后面，不盖掉）。
        let why = "偶发：拉依赖超时";
        let prior = "run 0 首趟 failure 上一回";
        let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
            next_old: "failure",
            rerun: Some(why),
            prior_rerun: Some(prior),
            ..Push::default()
        });
        assert!(
            ok && said.contains("PUSH: OK") && said.contains("〔重跑过：true〕"),
            "带了原因、重跑那一次绿，却没重跑或没推成：{said}"
        );
        assert_eq!(remote_main, sha, "{said}");
        let note = said
            .split("〔重跑记录：")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        for want in [
            prior,
            "run 1 首趟 failure",
            "failure build https://ci.invalid/1/job",
            why,
        ] {
            assert!(note.contains(want), "重跑记录里没有「{want}」：{said}");
        }

        let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
            next_old: "failure",
            next: "failure",
            rerun: Some("再试一次"),
            ..Push::default()
        });
        assert!(!ok, "重跑那一次还是红，push-candidate 却退 0：{said}");
        assert_ne!(remote_main, sha, "重跑红了 main 却动了：{said}");

        let (ok, said, remote_main, sha) = push_on_fake_remote_opts(&Push {
            next_old: "success",
            next: "failure",
            ..Push::default()
        });
        assert!(
            ok && said.contains("PUSH: OK")
                && said.contains("〔重跑过：false〕")
                && said.contains("〔重跑记录：\"\"〕"),
            "next 上这一提交的那一趟已绿，却重跑了、记了重跑或没推成：{said}"
        );
        assert_eq!(remote_main, sha, "{said}");
    }

    /// 喂第三方许可生成器四家各一份清单（Rust 的 cargo-about 结果 · npm 锁与包 · Maven 锁与许可表 · 仓里原样放的文件），
    /// 印每一份是收下（`passed`）还是生成失败（`refused <退出码>`）。
    const NOTICES_DRIVER: &str = r#"
import importlib.util, json, pathlib, sys
gen, tmp, lic = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3]
spec = importlib.util.spec_from_file_location("notices", gen)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
real = m.ROOT
def run(name, f):
    try:
        f()
    except SystemExit as e:
        print(name, "refused", e.code)
        return
    print(name, "passed")
src = "registry+https://github.com/rust-lang/crates.io-index"
dep = {"name": "dep-crate", "version": "1.0.0", "source": src}
doc = {"crates": [{"package": dep, "license": lic}],
       "licenses": [{"id": lic, "name": lic, "text": "text", "used_by": [{"crate": dep}]}]}
run("rust", lambda: m.rust_doc_groups(doc, "x/Cargo.toml", {}))
(tmp / "node_modules/dep-pkg").mkdir(parents=True)
(tmp / "package-lock.json").write_text(json.dumps(
    {"packages": {"": {}, "node_modules/dep-pkg": {"version": "1.0.0", "license": lic}}}))
(tmp / "node_modules/dep-pkg/package.json").write_text(json.dumps({"license": lic}))
(tmp / "node_modules/dep-pkg/LICENSE").write_text("text")
m.ROOT = tmp
run("npm", m.npm_entries)
m.ROOT = real
(tmp / "gradle.lockfile").write_text("com.example:dep-aar:1.0.0=releaseRuntimeClasspath\n")
(tmp / "maven.tsv").write_text("com.example:dep-aar:1.0.0\t%s\thttps://example.invalid/dep-aar.pom\n" % lic)
m.MAVEN_LOCK, m.MAVEN_TABLE = tmp / "gradle.lockfile", tmp / "maven.tsv"
run("maven", m.maven_groups)
m.VENDORED_ROOTS = ["tests/scripts"]
m.VENDORED_FILES = [("dep-file", "1", lic, "tests/scripts/third-party-notices.py",
                     "tests/scripts/third-party-notices.py", "note")]
run("vendored", m.vendored_entries)
"#;

    /// 生成器喂一份许可是 `lic` 的四家清单：(stdout, stderr)。
    fn notices_judge(lic: &str, tag: &str) -> (String, String) {
        let d = test_home::scratch(&format!("notices-{tag}"));
        let o = Command::new("python3")
            .arg("-I")
            .arg("-c")
            .arg(NOTICES_DRIVER)
            .arg(root().join("tests/scripts/third-party-notices.py"))
            .arg(&d)
            .arg(lic)
            .current_dir(root())
            .output()
            .expect("python3 起不来");
        let _ = std::fs::remove_dir_all(&d);
        (
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    }

    /// 第三方许可：四家一样，依赖的许可不在 `third-party-about.toml` 的 accepted 名单里 ⇒ 生成失败、点出是哪一个；
    /// 名单里的（连 SPDX 的 `OR` 里有一个在名单里）照收。
    #[test]
    fn a_dependency_licensed_off_the_accepted_list_fails_generation_for_every_source() {
        let all = |verdict: &str| -> String {
            ["rust", "npm", "maven", "vendored"]
                .iter()
                .map(|s| format!("{s} {verdict}\n"))
                .collect()
        };
        for (lic, tag) in [("GPL-3.0-only", "gpl"), ("MIT AND GPL-3.0-only", "and")] {
            let (out, err) = notices_judge(lic, tag);
            assert_eq!(out, all("refused 2"), "{lic}：四家该都生成失败：{err}");
            for who in ["dep-crate", "dep-pkg", "com.example:dep-aar", "dep-file"] {
                assert!(err.contains(who), "{lic}：失败那一句没点出 {who}：{err}");
            }
        }
        let (out, err) = notices_judge("Apache-2.0", "ok");
        assert_eq!(out, all("passed"), "名单里的许可该照收：{err}");
        // 写成表达式的只有 npm 的 `license` 与手抄那几行（Rust 的由 cargo-about 拆成单个许可，Maven 表一行一个许可）。
        let (out, err) = notices_judge("GPL-3.0-only OR Apache-2.0", "or");
        for s in ["npm passed", "vendored passed"] {
            assert!(
                out.lines().any(|l| l == s),
                "`OR` 里有一个在名单里该照收（{s}）：{out}{err}"
            );
        }
    }

    /// 跑 `tests/scripts/test-shards.py <args>`（切段那一份），在 `cwd`、PATH 前面加 `path_head`；回 (退出码, 标准输出 ＋ 标准错误)。
    fn test_shards(cwd: &Path, path_head: Option<&Path>, args: &[&str]) -> (i32, String) {
        test_shards_with(cwd, path_head, args, &[])
    }

    /// 同上，另设 `envs` 里那几个变量。
    fn test_shards_with(
        cwd: &Path,
        path_head: Option<&Path>,
        args: &[&str],
        envs: &[(&str, &str)],
    ) -> (i32, String) {
        let mut cmd = Command::new("python3");
        cmd.arg("-I")
            .arg(root().join("tests/scripts/test-shards.py"))
            .args(args)
            .current_dir(cwd)
            .env_remove("CARGO")
            .env_remove("RUSTC_BOOTSTRAP");
        for (k, _) in std::env::vars() {
            if k.starts_with("CARGO_TARGET_") && k.ends_with("_RUNNER") {
                cmd.env_remove(k);
            }
        }
        if let Some(head) = path_head {
            cmd.env(
                "PATH",
                format!(
                    "{}:{}",
                    head.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            );
        }
        let out = cmd.envs(envs.iter().copied()).output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    /// ★ 切段（test-shards.py）照耗时表分组：每个程序只进一组；组数 ＝ min(4, ⌈合计 ÷ 最长⌉)；最重的一组不超过
    /// 「最长 · 合计 ÷ 组数」里大的那个的 4/3（照耗时从大到小、每次放进最轻的那组）。表里没有的程序按已知的中位数算、照样分进去。
    /// 没有表 ⇒ 一组列全部。
    #[test]
    fn test_shards_balances_binaries_by_their_history() {
        let d = test_home::scratch("shards-plan");
        let table: &[(&str, f64)] = &[
            ("backend_accounts", 283.0),
            ("backend_faces", 67.0),
            ("backend_history", 52.0),
            ("backend_control", 35.0),
            ("cc_monitor_backend", 33.0),
            ("backend_common", 31.0),
            ("backend_screens", 27.0),
            ("backend_host", 25.0),
            ("backend_plan", 0.6),
        ];
        write(
            &d,
            "times.tsv",
            &table
                .iter()
                .map(|(n, s)| format!("{n}\t{s}\n"))
                .collect::<String>(),
        );
        let mut names: Vec<&str> = table.iter().map(|(n, _)| *n).collect();
        names.push("backend_new");
        let mut args = vec!["plan", "times.tsv"];
        args.extend(&names);
        let (rc, out) = test_shards(&d, None, &args);
        let (_, none) = test_shards(&d, None, &["plan", "no-such.tsv", "a", "b", "c"]);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 0, "{out}");
        let groups: Vec<Vec<&str>> = out
            .lines()
            .map(|l| l.split_whitespace().collect())
            .collect();
        let mut seen: Vec<&str> = groups.iter().flatten().copied().collect();
        seen.sort_unstable();
        let mut want = names.clone();
        want.sort_unstable();
        assert_eq!(seen, want, "每个程序该只进一组：{out}");
        // 表里没有的 backend_new 按已知的中位数（33）算
        let weight = |n: &str| {
            table
                .iter()
                .find(|(t, _)| *t == n)
                .map_or(33.0, |(_, s)| *s)
        };
        let total: f64 = names.iter().map(|n| weight(n)).sum();
        let n = (total / 283.0).ceil().min(4.0) as usize;
        assert_eq!(groups.len(), n, "组数该是 min(4, ⌈合计 ÷ 最长⌉)：{out}");
        let heaviest = groups
            .iter()
            .map(|g| g.iter().map(|x| weight(x)).sum::<f64>())
            .fold(0.0, f64::max);
        let bound = 283.0_f64.max(total / n as f64) * 4.0 / 3.0;
        assert!(
            heaviest <= bound,
            "最重的一组 {heaviest}s 超过 {bound}s：{out}"
        );
        assert_eq!(none.trim_end(), "a b c", "没有表该一组列全部：{none}");
    }

    /// 一棵假的 cargo 树：`bin/cargo` 每被调一次往 `cargo-calls` 记一行参数；`--no-run` 那一回印 `bins` 里各程序的
    /// compiler-artifact（程序在 `target/deps/<名>-0123456789abcdef`，包在 `pkgs/<名>/`），别的那一回印一段 cargo 样子的输出。
    /// 各假程序记下自己的工作目录 · `CARGO_MANIFEST_DIR` · 参数 · 起止时刻到 `ran-<名>`，睡 2 秒；名字是 `red` 的退 1。
    fn fake_cargo_tree(tag: &str, bins: &[&str]) -> PathBuf {
        let d = test_home::scratch(tag);
        let mut artifacts = String::new();
        for b in bins {
            write(&d, &format!("pkgs/{b}/Cargo.toml"), "");
            write(&d, &format!("pkgs/{b}/src/lib.rs"), "");
            let exe_path = d.join(format!("target/deps/{b}-0123456789abcdef"));
            exe(
                &d,
                &format!("target/deps/{b}-0123456789abcdef"),
                &format!(
                    "#!/bin/sh\n{{ echo \"start $(date +%s.%N)\"; echo \"pwd $(pwd)\"; echo \"dir $CARGO_MANIFEST_DIR\"; echo \"args $*\"; echo \"runner ${{FAKE_RUNNER:-}}\"; echo \"threads ${{RUST_TEST_THREADS:-}}\"; }} > '{ran}'\n[ {b} = killed ] && kill -9 $$\nsleep 2\necho \"end $(date +%s.%N)\" >> '{ran}'\necho\necho 'running 1 test'\necho 'test {b}::t ... ok'\necho\necho 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s'\n[ {b} = red ] && exit 1\nexit 0\n",
                    ran = d.join(format!("ran-{b}")).display()
                ),
            );
            artifacts.push_str(&format!(
                "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file://{pkg}#{b}@0.1.0\",\"manifest_path\":\"{pkg}/Cargo.toml\",\"target\":{{\"name\":\"{b}\",\"src_path\":\"{pkg}/src/lib.rs\"}},\"profile\":{{\"test\":true}},\"executable\":\"{exe}\"}}\n",
                pkg = d.join(format!("pkgs/{b}")).display(),
                exe = exe_path.display()
            ));
        }
        write(&d, "artifacts.json", &artifacts);
        exe(
            &d,
            "bin/cargo",
            &format!(
                "#!/bin/sh\necho \"$*\" >> '{calls}'\ncase \" $* \" in *\" --no-run \"*) [ -n \"${{FAKE_CARGO_RC:-}}\" ] && {{ echo 'error: could not compile `alpha`' >&2; exit $FAKE_CARGO_RC; }}; cat '{art}'; exit 0 ;; esac\necho '     Running unittests src/lib.rs (target/deps/solo-0123456789abcdef)'\necho 'test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.25s'\n",
                calls = d.join("cargo-calls").display(),
                art = d.join("artifacts.json").display()
            ),
        );
        d
    }

    /// ★ 量不到（没有耗时表）⇒ 一组：编一回之后照旧 `cargo test --workspace --lib --no-fail-fast -- <参数>`，不直接起程序；
    /// cargo 那一回的输出原样印出，各程序的秒数（`Running … (<程序>)` 之后的 `finished in`）写成耗时表。
    #[test]
    fn test_shards_without_history_runs_one_cargo_test() {
        let d = fake_cargo_tree("shards-plain", &["alpha", "beta"]);
        let (rc, out) = test_shards(
            &d,
            Some(&d.join("bin")),
            &["cargo", ".", "times.tsv", "--", "-Z", "unstable-options"],
        );
        let calls = std::fs::read_to_string(d.join("cargo-calls")).unwrap_or_default();
        let table = std::fs::read_to_string(d.join("times.tsv")).unwrap_or_default();
        let ran = d.join("ran-alpha").exists() || d.join("ran-beta").exists();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 0, "{out}");
        assert_eq!(
            calls,
            "test --workspace --lib --no-fail-fast --no-run --message-format=json-render-diagnostics\n\
             test --workspace --lib --no-fail-fast -- -Z unstable-options\n",
            "{out}"
        );
        assert!(!ran, "没有耗时表却直接起了程序：{out}");
        assert!(
            guard_core::contains_word(&out, "finished in 7.25s"),
            "cargo 的输出没原样印出：{out}"
        );
        assert_eq!(table, "solo\t7.25\n", "{out}");
    }

    /// ★ 耗时表在 ⇒ 编一回、照表分组并起：三个程序一样重 ⇒ 三组同时跑（各自的起止时刻交叠）；每个程序在自己的包目录里起、
    /// 带 `CARGO_MANIFEST_DIR` 与给它的参数，输出照 cargo 的样子 `Running … (<程序>)` 起头；cargo 只被调编的那一回。
    /// 一个红 ⇒ 退 101、说 `-p <包> --lib`；表写回这一回各程序的秒数。
    #[test]
    fn test_shards_runs_groups_side_by_side_and_records_times() {
        let bins = ["alpha", "red", "gamma"];
        let d = fake_cargo_tree("shards-groups", &bins);
        write(&d, "times.tsv", "alpha\t10\nred\t10\ngamma\t10\n");
        // runner 只认本机三元组那一个（同 cargo）：另一个目标的 runner 在旁边也不碍事
        let host =
            String::from_utf8_lossy(&Command::new("rustc").arg("-vV").output().unwrap().stdout)
                .lines()
                .find_map(|l| l.strip_prefix("host: "))
                .unwrap()
                .to_uppercase()
                .replace('-', "_");
        let host_runner = format!("CARGO_TARGET_{host}_RUNNER");
        let (rc, out) = test_shards_with(
            &d,
            Some(&d.join("bin")),
            &["cargo", ".", "times.tsv", "--", "-Z", "unstable-options"],
            &[
                (host_runner.as_str(), "env FAKE_RUNNER=yes"),
                ("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER", "wine"),
                // 三组并起 ⇒ 每个程序的测试线程照组数分：9 ÷ 3
                ("RUST_TEST_THREADS", "9"),
            ],
        );
        let calls = std::fs::read_to_string(d.join("cargo-calls")).unwrap_or_default();
        let table = std::fs::read_to_string(d.join("times.tsv")).unwrap_or_default();
        let ran: Vec<String> = bins
            .iter()
            .map(|b| std::fs::read_to_string(d.join(format!("ran-{b}"))).unwrap_or_default())
            .collect();
        let pkgs = d.join("pkgs");
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(
            calls,
            "test --workspace --lib --no-fail-fast --no-run --message-format=json-render-diagnostics\n",
            "分了组还又调了 cargo test：{out}"
        );
        for (b, r) in bins.iter().zip(&ran) {
            let dir = pkgs.join(b).display().to_string();
            assert!(
                r.lines().any(|l| l == format!("pwd {dir}")),
                "{b} 没在包目录里起：{r}"
            );
            assert!(
                r.lines().any(|l| l == format!("dir {dir}")),
                "{b} 没带 CARGO_MANIFEST_DIR：{r}"
            );
            assert!(
                r.lines().any(|l| l == "args -Z unstable-options"),
                "{b} 的参数不对：{r}"
            );
            assert!(
                r.lines().any(|l| l == "runner yes"),
                "{b} 没带 runner 前缀：{r}"
            );
            assert!(
                r.lines().any(|l| l == "threads 3"),
                "{b} 的测试线程没照组数分：{r}"
            );
            assert!(
                out.lines().any(|l| l.trim_start().starts_with("Running ")
                    && l.ends_with(&format!("(target/deps/{b}-0123456789abcdef)"))),
                "{b} 的输出没有 cargo 样子的 Running 行：{out}"
            );
        }
        let stamp = |r: &str, k: &str| -> f64 {
            r.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} ")))
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| panic!("没记下 {k}：{r}"))
        };
        let last_start = ran.iter().map(|r| stamp(r, "start")).fold(0.0, f64::max);
        let first_end = ran
            .iter()
            .map(|r| stamp(r, "end"))
            .fold(f64::INFINITY, f64::min);
        assert!(last_start < first_end, "三组没有并起：{ran:?}");
        assert_eq!(rc, 101, "一个红该退 101：{out}");
        assert!(guard_core::contains_word(&out, "`-p red --lib`"), "{out}");
        let names: BTreeSet<&str> = table.lines().filter_map(|l| l.split('\t').next()).collect();
        assert_eq!(
            names,
            bins.iter().copied().collect(),
            "表没写回这一回的：{table}"
        );
        assert!(
            table.lines().all(|l| l
                .split('\t')
                .nth(1)
                .and_then(|s| s.parse::<f64>().ok())
                .is_some_and(|s| s >= 1.5)),
            "表里该是这一回量的秒数（各睡了 2 秒）：{table}"
        );
    }

    /// ★ 表里一个程序都对不上（这一回编出来的都是新名字）⇒ 量不到，照旧一回 cargo test，不直接起程序。
    #[test]
    fn test_shards_falls_back_when_nothing_in_the_table_matches() {
        let d = fake_cargo_tree("shards-nomatch", &["alpha", "beta"]);
        write(&d, "times.tsv", "gone_one\t100\ngone_two\t50\n");
        let (rc, out) = test_shards(&d, Some(&d.join("bin")), &["cargo", ".", "times.tsv"]);
        let calls = std::fs::read_to_string(d.join("cargo-calls")).unwrap_or_default();
        let ran = d.join("ran-alpha").exists() || d.join("ran-beta").exists();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 0, "{out}");
        assert_eq!(calls.lines().count(), 2, "该编一回、照旧跑一回：{calls}");
        assert_eq!(
            calls.lines().nth(1),
            Some("test --workspace --lib --no-fail-fast --"),
            "{calls}"
        );
        assert!(!ran, "表里一个都对不上却直接起了程序：{out}");
    }

    /// ★ 并起时没给 `RUST_TEST_THREADS` ⇒ 线程总数照这一进程的 CPU 亲和（调度会把作业收窄到几个核），不照整台的核数：
    /// 亲和只留（至多）2 核、分 2 组 ⇒ 每个程序 1 条线程。整台不到 4 核的机器上照核数分也是 1：那里这条分不出新旧，但不误红。
    #[test]
    fn test_shards_threads_follow_affinity_not_cpu_count() {
        let bins = ["alpha", "beta"];
        let d = fake_cargo_tree("shards-affinity", &bins);
        write(&d, "times.tsv", "alpha\t10\nbeta\t10\n");
        // 先把自己的亲和收到能用的头两个核，再 exec 切段那一份（子进程继承亲和）
        let pin = "import os, sys\nos.sched_setaffinity(0, sorted(os.sched_getaffinity(0))[:2])\nos.execvp(sys.argv[1], sys.argv[1:])\n";
        let out = Command::new("python3")
            .args(["-I", "-c", pin, "python3", "-I"])
            .arg(root().join("tests/scripts/test-shards.py"))
            .args(["cargo", ".", "times.tsv"])
            .current_dir(&d)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    d.join("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env_remove("RUST_TEST_THREADS")
            .env_remove("CARGO")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let ran: Vec<String> = bins
            .iter()
            .map(|b| std::fs::read_to_string(d.join(format!("ran-{b}"))).unwrap_or_default())
            .collect();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(out.status.code(), Some(0), "{said}");
        for (b, r) in bins.iter().zip(&ran) {
            assert!(
                r.lines().any(|l| l == "threads 1"),
                "{b} 的测试线程没照亲和（2 核 ÷ 2 组）分：{r}{said}"
            );
        }
    }

    /// ★ 编那一回退非 0 ⇒ 不再往下（不起程序、不再调 cargo test），退 cargo 的码；cargo 的诊断照样印出。
    #[test]
    fn test_shards_compile_failure_exits_with_cargos_code() {
        let d = fake_cargo_tree("shards-nocompile", &["alpha", "beta"]);
        write(&d, "times.tsv", "alpha\t10\nbeta\t10\n");
        let (rc, out) = test_shards_with(
            &d,
            Some(&d.join("bin")),
            &["cargo", ".", "times.tsv"],
            &[("FAKE_CARGO_RC", "101")],
        );
        let calls = std::fs::read_to_string(d.join("cargo-calls")).unwrap_or_default();
        let ran = d.join("ran-alpha").exists() || d.join("ran-beta").exists();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 101, "{out}");
        assert_eq!(calls.lines().count(), 1, "编不过还往下调了 cargo：{calls}");
        assert!(!ran, "编不过还起了程序：{out}");
        assert!(
            guard_core::contains_word(&out, "error: could not compile `alpha`"),
            "{out}"
        );
    }

    /// ★ 分组并起时一个程序被信号杀了 ⇒ 照 cargo 那一句 `process didn't exit successfully: … (signal: 9, SIGKILL)` 印，
    /// test-fails.py 认得出「测试程序被信号杀了：<程序>」；退 101。
    #[test]
    fn test_shards_reports_a_killed_binary_like_cargo() {
        let d = fake_cargo_tree("shards-killed", &["alpha", "killed"]);
        write(&d, "times.tsv", "alpha\t10\nkilled\t10\n");
        let (rc, out) = test_shards(&d, Some(&d.join("bin")), &["cargo", ".", "times.tsv"]);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 101, "{out}");
        assert!(
            guard_core::contains_word(&out, "(signal: 9, SIGKILL"),
            "被杀的程序没照 cargo 那一句印：{out}"
        );
        let got = test_fails_on("shards-killed-read", &out);
        assert!(
            got.iter()
                .any(|l| l.ends_with("\t测试程序被信号杀了：killed（signal: 9, SIGKILL）")),
            "test-fails.py 没认出被杀的那个：{got:?}\n{out}"
        );
    }

    /// ★ vitest 跨台切几段照本机整趟记录：近 5 份 `<日期>-<时刻>.log` 里 `[vitest(-i)]   墙钟 <秒>s` 各片合计取中位，
    /// N ＝ min(4, ⌈中位 ÷ 300⌉)；只跑一段的记录（`-<段>.log`）与别的段不算；一份都读不到 ⇒ 1。
    #[test]
    fn test_shards_vitest_count_follows_whole_logs() {
        let d = test_home::scratch("shards-segs");
        write(
            &d,
            "q/20261128-100000.log",
            "[vitest-1]   墙钟 350s · 负载 1 · 整趟输出 x\n[vitest-2]   墙钟 350s · 负载 1\n[backend]   墙钟 2000s\n  墙钟 2100s · 整趟输出 y\n",
        );
        write(
            &d,
            "q/20261128-090000.log",
            "[vitest]   墙钟 680s · 负载 1\n",
        );
        write(
            &d,
            "q/20261128-080000.log",
            "[vitest]   墙钟 720s · 负载 1\n",
        );
        write(
            &d,
            "q/20261128-110000-vitest.log",
            "[vitest]   墙钟 9999s\n",
        );
        // 最新一份没有 vitest 段（plan.py 没挑上它）：跳过，不补 0
        write(
            &d,
            "q/20261128-120000.log",
            "[backend]   墙钟 50s · 负载 1\n",
        );
        std::fs::create_dir_all(d.join("empty")).unwrap();
        let (rc, three) = test_shards(&d, None, &["segs", "q", "vitest"]);
        let (_, one) = test_shards(&d, None, &["segs", "empty", "vitest"]);
        let (_, gone) = test_shards(&d, None, &["segs", "no-such", "vitest"]);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(rc, 0, "{three}");
        assert_eq!(three.trim_end(), "3", "中位 700s ⇒ 3 段");
        assert_eq!(one.trim_end(), "1");
        assert_eq!(gone.trim_end(), "1");
    }

    /// ★ 快检 backend · shell 两段跑的是切段那一份（编一回、照上回耗时分组并起）：命令整行钉住；
    /// 只编测试库那一句（`--workspace --lib`，不带 bin · bench）住在 test-shards.py 的 cargo 命令里。
    #[test]
    fn quick_check_cargo_segments_go_through_test_shards() {
        let qc = std::fs::read_to_string(root().join("tests/scripts/quick-check.sh")).unwrap();
        for (step, line) in [
            (
                "backend_step() {",
                r#"out=$(runcargo "${timed[@]}" python3 -I "$HERE/test-shards.py" cargo src/backend .build/quick-check/test-shards-backend.tsv -- -Z unstable-options --report-time 2>&1); rc=$?"#,
            ),
            (
                "shell_step() {",
                r#"step shell runcargo "${timed[@]}" python3 -I "$HERE/test-shards.py" cargo src/frontend/shell .build/quick-check/test-shards-shell.tsv -- -Z unstable-options --report-time"#,
            ),
        ] {
            let body = qc
                .split_once(step)
                .and_then(|(_, rest)| rest.split_once("\n}\n"))
                .map(|(b, _)| b)
                .unwrap_or_else(|| panic!("找不到 {step} —— 本条要跟着改"));
            guard_core::pin_line(body, line)
                .unwrap_or_else(|e| panic!("{step} 不是经 test-shards.py 的那一行：{e}"));
        }
        let shards = std::fs::read_to_string(root().join("tests/scripts/test-shards.py")).unwrap();
        guard_core::pin_line(
            &shards,
            r#"CARGO_TEST = ["cargo", "test", "--workspace", "--lib", "--no-fail-fast"]"#,
        )
        .unwrap_or_else(|e| panic!("test-shards.py 的 cargo 命令不是只编测试库的那一行：{e}"));
    }

    /// ★ vitest 照本机整趟记录切段：近几份里 vitest 合计 700s ⇒ `--segs` 印 `vitest-1..3` 三行（申请词与产物目录同 vitest 那一行，
    /// 命令带 `--only vitest --shard <i>/3`），没有 `vitest ` 那一行；作业里 `--only vitest --shard 2/3` ⇒ vitest 带 `--shard=2/3`、
    /// 整趟记录叫 `<时刻>-vitest-2.log`；`--shard` 跟在别的段后面 ⇒ 退 2。
    #[test]
    fn quick_check_splits_vitest_by_the_whole_logs() {
        let d = fake_quick_repo("qc-vitest-shards");
        let calls = d.join("calls");
        exe(
            &d,
            "node_modules/.bin/vitest",
            &format!(
                "#!/bin/sh\necho \"vitest $*\" >> '{}'\necho ' Tests  1 passed (1)'\n",
                calls.display()
            ),
        );
        let one = run_fake_quick(&d, &["--segs"]);
        write(
            &d,
            ".build/quick-check/20261128-100000.log",
            "[vitest]   墙钟 700s · 负载 1 · 整趟输出 x\n",
        );
        let printed = run_fake_quick(&d, &["--segs"]);
        let said = run_fake_quick(&d, &["--only", "vitest", "--shard", "2/3"]);
        let got = std::fs::read_to_string(&calls).unwrap_or_default();
        let logs: Vec<String> = guard_core::scan_tree!(&d.join(".build/quick-check"), &["log"])
            .into_iter()
            .filter_map(|(p, _)| Some(p.file_name()?.to_string_lossy().into_owned()))
            .collect();
        let bad = run_fake_quick(&d, &["--only", "backend", "--shard", "1/2"]);
        // 作业外直接敲：`--only vitest` 交三段；带 `--shard 2/3` 只交 vitest-2 那一行
        let seen = d.join("segs-seen");
        exe(
            &d,
            "bin/devsched",
            &format!(
                "#!/bin/sh\n[ \"$1\" = --segs ] || exit 2\ncp \"$2\" '{}'\necho '[vitest-2] QUICK: OK'\nexit 0\n",
                seen.display()
            ),
        );
        let outside = ("DEVSCHED_JOB", "");
        run_fake_quick_with(&d, &["--only", "vitest"], &[outside]);
        let all = std::fs::read_to_string(&seen).unwrap_or_default();
        run_fake_quick_with(&d, &["--only", "vitest", "--shard", "2/3"], &[outside]);
        let just = std::fs::read_to_string(&seen).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&d);
        let firsts = |l: &str| -> Vec<String> {
            l.lines()
                .filter_map(|x| x.split_whitespace().next())
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(firsts(&all), ["vitest-1", "vitest-2", "vitest-3"], "{all}");
        assert_eq!(
            firsts(&just),
            ["vitest-2"],
            "带了 --shard 只该交那一段：{just}"
        );
        let base = "cpus=4 mem=4 need=nodejs,tmux,python311,bwrap build=.build/vitest -- bash tests/scripts/quick-check.sh --only vitest";
        assert!(
            one.lines().any(|l| l == format!("vitest {base}")),
            "没有整趟记录该一段 vitest：{one}"
        );
        for i in 1..=3 {
            let want = format!("vitest-{i} {base} --shard {i}/3");
            assert!(
                printed.lines().any(|l| l == want),
                "清单里没有「{want}」：\n{printed}"
            );
        }
        assert!(
            !printed
                .lines()
                .any(|l| l.starts_with("vitest ") || l.starts_with("vitest-4 ")),
            "{printed}"
        );
        assert!(
            got.lines()
                .any(|l| l.starts_with("vitest run ") && l.contains(" --shard=2/3 ")),
            "vitest 没带 --shard=2/3：{got}\n{said}"
        );
        assert!(
            logs.iter()
                .any(|f| f.len() == "20261128-100000-vitest-2.log".len()
                    && f.get(15..) == Some("-vitest-2.log")),
            "那一段的整趟记录名不带段名 vitest-2：{logs:?}"
        );
        assert!(
            printed
                .lines()
                .any(|l| l.starts_with("worktree-ro ") && l.contains(",nodejs,tmux ")),
            "切了段 worktree-ro 那一行该照旧带 vitest 要的能力：{printed}"
        );
        assert!(
            bad.contains("--shard 只跟在 --only vitest 后面"),
            "--shard 跟在 backend 后面没被拒：{bad}"
        );
    }
}
