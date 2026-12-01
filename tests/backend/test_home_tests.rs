//! `src/common/test-home` 自己的行为：换不换家 · 摘哪几样会话变量 · 测试进程看不见外面的会话 · 临时目录跑完照旧。
//! 子进程那几条要一个真测试二进制把自己再拉起来，挂在后端的测试二进制里跑。

use std::path::Path;

/// 换不换家：`HOME` 是真家（或没设）⇒ 换；判据自己给的家照用；查不到真家 ⇒ 一律换。
#[test]
fn only_the_real_home_is_moved() {
    let real = Path::new("/home/someone");
    assert!(test_home::must_move(Some(real), Some(real)));
    assert!(test_home::must_move(None, Some(real)));
    assert!(!test_home::must_move(
        Some(Path::new("/tmp/x/home")),
        Some(real)
    ));
    assert!(test_home::must_move(Some(real), None));
}

/// 真家的另一种写法（指向它的符号链接 · 带 `..` 的那一形）也是真家：照样换家，表里的会话变量一律摘（连落在那个家底下的也摘）。
#[cfg(unix)]
#[test]
fn another_spelling_of_the_real_home_is_still_the_real_home() {
    let d = test_home::scratch("home-spelling");
    let real = d.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let link = d.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::create_dir_all(d.join("x")).unwrap();
    let dotted = d.join("x/../real");
    for home in [&link, &dotted] {
        assert!(
            test_home::must_move(Some(home), Some(&real)),
            "{} 就是真家",
            home.display()
        );
        let inside = home.join(".claude");
        assert!(
            test_home::strays(
                "CLAUDE_CONFIG_DIR",
                inside.as_os_str(),
                Some(home),
                Some(&real)
            ),
            "家是真家 ⇒ 表里的一律摘：{}",
            inside.display()
        );
    }
    let other = d.join("x");
    assert!(
        !test_home::must_move(Some(&other), Some(&real)),
        "别的家照用"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// `list` 回目录里的名字（文件与子目录都算），排好序。
#[test]
fn list_returns_the_sorted_names_in_a_dir() {
    let d = test_home::scratch("list");
    std::fs::write(d.join("b"), b"").unwrap();
    std::fs::write(d.join("a"), b"").unwrap();
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(test_home::list(&d), ["a", "b", "sub"]);
}

/// ★ 判据的临时目录只从 `scratch` 拿：两个线程同一个 tag 拿到两个目录，同一线程再拿一回也是另一个；
/// 都在沙箱根底下、建好且是空的。
#[test]
fn two_threads_asking_for_the_same_tag_get_two_empty_dirs_under_the_sandbox() {
    let root = test_home::sandbox_root();
    let a = test_home::scratch("same-tag");
    std::fs::write(a.join("f"), b"x").unwrap();
    let b = std::thread::spawn(|| test_home::scratch("same-tag"))
        .join()
        .unwrap();
    let c = test_home::scratch("same-tag");
    assert_ne!(a, b, "两个线程同一个 tag 撞进了同一个目录");
    assert_ne!(a, c, "同一线程再拿一回撞进了上一回的目录");
    assert!(a.join("f").exists(), "再拿一回动了上一回的目录");
    for d in [&a, &b, &c] {
        assert!(
            d.starts_with(&root),
            "{} 不在沙箱根 {} 底下",
            d.display(),
            root.display()
        );
        assert!(d.is_dir(), "{} 没建", d.display());
    }
    // `remove_dir` 只删得掉空目录：删得掉 ⇒ 拿到时是空的。
    for d in [&b, &c] {
        assert!(std::fs::remove_dir(d).is_ok(), "{} 不是空的", d.display());
    }
    let _ = std::fs::remove_dir_all(&a);
}

/// 外面那个会话漏进来、子测试进程里要看见「都不在」的那几样（名字 ＝ 值随便；真值是什么不要紧，要紧的是进不来）。
const LEAKS: &[&str] = &[
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_PLUGIN_DIRS",
    "TMUX",
    "TMUX_PANE",
    "CCM_RELAY_PORT",
    "CCM_DATA_DIR",
    "CCM_RESIDENT",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_API_KEY",
    "CLAUDECODE",
    "AI_AGENT",
    "CODEX_HOME",
    "CC_BUS_ID",
    "HTTPS_PROXY",
];
/// 台架 / 人交给判据的输入：照留（反控：清单没把 `CCM_` 一族一刀切）。
const KEPT: &[&str] = &["CCM_E2E_WORK", "CCM_SHOTS_NOW_MS", "CCM_SANDBOX"];
const CHILD: &str = "CCM_E2E_TEST_HOME_CHILD";
/// 子进程那一半的另一形：只看裸 tmux 落在哪（[`bare_tmux_in_a_test_process_lands_in_its_sandbox`] 拉起时带它）。
const TMUX_CHILD: &str = "CCM_E2E_TEST_HOME_TMUX";
/// 子进程那一半的又一形：印一行就 exec 成 `/bin/sh`（进程映像换掉，退出时删沙箱根那一步不跑；
/// [`a_rerun_child_that_execs_away_leaves_no_sandbox_in_tmp`] 拉起时带它）。
#[cfg(unix)]
const EXEC_AWAY: &str = "CCM_E2E_TEST_HOME_EXEC_AWAY";

/// 子进程那一半：只在下面那几条判据把本测试二进制再拉起来时跑。
#[test]
#[ignore = "子进程入口：只在 a_test_process_never_sees_the_outer_session 那几条拉起时跑"]
fn child_sees_no_outer_session() {
    #[cfg(unix)]
    if std::env::var_os(EXEC_AWAY).is_some() {
        use std::os::unix::process::CommandExt as _;
        println!("exec-away {}", std::process::id());
        let e = std::process::Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .exec();
        panic!("exec /bin/sh 没成：{e}");
    }
    if std::env::var_os(TMUX_CHILD).is_some() {
        let tx = test_home::sandbox_root().join("tx");
        assert_eq!(
            std::env::var_os("TMUX_TMPDIR").map(std::path::PathBuf::from),
            Some(tx.clone()),
            "TMUX_TMPDIR 不是本进程沙箱的 tx"
        );
        assert!(tx.is_dir(), "{} 不在 —— tmux 会退回 /tmp", tx.display());
        for k in ["TMUX", "TMUX_PANE"] {
            assert!(
                std::env::var_os(k).is_none(),
                "{k} 留在了测试进程里 —— 裸 tmux 照它连回外面那台"
            );
        }
        return;
    }
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    // 像历史判据那样照环境解出记录树、往里写一条：写到哪儿，父判据在外面看。
    let tree = crate::agents::claudecode::paths::projects_root(
        &crate::agents::claudecode::paths::resolve_home(),
    );
    std::fs::create_dir_all(tree.join("-p")).expect("建记录树");
    std::fs::write(tree.join("-p/s.jsonl"), b"{}\n").expect("写一条记录");
    let left: Vec<&str> = LEAKS
        .iter()
        .copied()
        .filter(|k| std::env::var_os(k).is_some())
        .collect();
    assert!(left.is_empty(), "这几样从外面漏进了测试进程：{left:?}");
    for k in KEPT {
        assert!(std::env::var_os(k).is_some(), "{k} 是判据的输入，不该摘");
    }
}

/// ★ 测试进程里没有外面会话的状态：带着 `CLAUDE_CONFIG_DIR` · `TMUX` · `TMUX_PANE` · `CCM_RELAY_PORT` · `CCM_*` · `ANTHROPIC_*` · 代理 等
/// 把本测试二进制当一次新进程拉起（摘掉换家标记），子进程里一样都看不见；判据的输入照留。`HOME` 两形各起一回：给真家（会话里直接敲
/// `cargo test`）· 给一个别的家（跑的人只换了 `HOME`、没摘会话变量）。`CLAUDE_CONFIG_DIR` 指向本判据在自己临时目录里新建的假账号目录
/// （子进程的沙箱之外，从不指向真账号）；子进程照环境往记录树里写一条，那个假账号目录底下不许冒出记录树。
#[test]
fn a_test_process_never_sees_the_outer_session() {
    let exe = std::env::current_exe().expect("拿不到测试二进制自己的路径");
    let scratch = test_home::scratch("outer-session");
    let account = scratch.join("fake-account");
    let given = scratch.join("given-home");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::create_dir_all(&given).unwrap();
    // 真家查得到 ⇒ 给真家（子进程起来那一刻就换走）；查不到（非 unix）⇒ 不给（没设一样换）。
    for home in [test_home::account_home(), Some(given.clone())] {
        let mut cmd = std::process::Command::new(&exe);
        cmd.args([
            "--exact",
            "test_home_tests::child_sees_no_outer_session",
            "--ignored",
            "--test-threads=1",
        ])
        .env_remove(test_home::SANDBOX_MARK)
        .env(CHILD, "1");
        match &home {
            Some(h) => cmd.env("HOME", h),
            None => cmd.env_remove("HOME"),
        };
        // 外面会话的值都指向判据自建的那个假账号目录（给了别的家时，摘的是指向家以外的路径）。
        for k in LEAKS {
            cmd.env(k, &account);
        }
        for k in KEPT {
            cmd.env(k, "outer-session");
        }
        let out = cmd.output().expect("起子测试进程");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let wrote = account.join("projects").exists();
        let _ = std::fs::remove_dir_all(account.join("projects"));
        assert!(
            !wrote,
            "HOME={home:?}：子测试进程照外面的 CLAUDE_CONFIG_DIR 把记录写进了沙箱外的账号目录\n{text}"
        );
        assert!(
            out.status.success() && text.contains("1 passed"),
            "HOME={home:?}：子测试进程里看见了外面会话的变量：\n{text}"
        );
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// ★ 测试进程里的裸 tmux 落在它自己的沙箱：外面给了 `TMUX_TMPDIR=/tmp`、`TMUX` 指着缺省那台，家是那条路径的前缀（`/` · `/tmp`）
/// 或真家，子测试进程里看到的 `TMUX_TMPDIR` 都是自己沙箱根底下的 `tx`（目录在），`TMUX` / `TMUX_PANE` 都没了。
/// 外面那几个值只是字串：子进程不起 tmux。
#[test]
fn bare_tmux_in_a_test_process_lands_in_its_sandbox() {
    let exe = std::env::current_exe().expect("拿不到测试二进制自己的路径");
    let homes = [
        Some(std::path::PathBuf::from("/")),
        Some(std::path::PathBuf::from("/tmp")),
        test_home::account_home(),
    ];
    for home in homes.into_iter().flatten() {
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                "test_home_tests::child_sees_no_outer_session",
                "--ignored",
                "--test-threads=1",
            ])
            .env_remove(test_home::SANDBOX_MARK)
            .env(TMUX_CHILD, "1")
            .env("HOME", &home)
            .env("TMUX_TMPDIR", "/tmp")
            .env("TMUX", "/tmp/tmux-0/default,1,0")
            .env("TMUX_PANE", "%0")
            .output()
            .expect("起子测试进程");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.contains("1 passed"),
            "HOME={}：子测试进程里的裸 tmux 没落在它自己的沙箱：\n{text}",
            home.display()
        );
    }
}

/// 摘哪一格：真家（或没设家）⇒ 表里的都摘；给了别的家 ⇒ 只摘指向那个家以外的绝对路径，家里的路径与不是路径的值（父判据交给
/// `env_clear()` 子进程的 `CCM_HOST=lne` 之类）照留；表外的一律不碰。路径都是编的，不碰盘。
#[test]
fn a_given_home_keeps_inputs_but_not_paths_outside_it() {
    use std::ffi::OsStr;
    // 绝对路径照这台平台的写法：Windows 上 `/nowhere/…` 没有盘符不算绝对，前面补一个盘符（`C:/…` 在那里是绝对路径）。
    let abs = |p: &str| {
        if cfg!(windows) {
            format!("C:{p}")
        } else {
            p.to_string()
        }
    };
    let real_s = abs("/nowhere/real-home");
    let given_s = abs("/nowhere/sandbox/home");
    let (real, given) = (Path::new(&real_s), Path::new(&given_s));
    let strays = |k: &str, v: &str, home: Option<&Path>| {
        test_home::strays(k, OsStr::new(v), home, Some(real))
    };
    let acct_s = abs("/nowhere/real-home/.cc-monitor/accounts/z");
    let acct = acct_s.as_str();
    for home in [None, Some(real)] {
        assert!(strays("CLAUDE_CONFIG_DIR", acct, home));
        assert!(strays("CCM_HOST", "lne", home));
    }
    assert!(strays("CLAUDE_CONFIG_DIR", acct, Some(given)));
    assert!(strays(
        "CCM_DATA_DIR",
        &abs("/nowhere/elsewhere"),
        Some(given)
    ));
    assert!(strays(
        "TMUX",
        &abs("/tmp/tmux-1000/default,1,0"),
        Some(given)
    ));
    let inside_s = abs("/nowhere/sandbox/home/data");
    let inside = inside_s.as_str();
    assert!(!strays("CCM_DATA_DIR", inside, Some(given)));
    assert!(!strays("CCM_HOST", "lne", Some(given)));
    assert!(!strays("CCM_RELAY_PORT", "4242", Some(given)));
    assert!(!strays("PATH", "/usr/bin", None));
    assert!(!strays("CCM_E2E_WORK", "/nowhere/elsewhere", Some(given)));
}

/// 清单本身：摘的与留的各几样（同一份 `leaked`）。
#[test]
fn the_scrub_list_takes_session_state_and_keeps_test_inputs() {
    for k in LEAKS {
        assert!(test_home::leaked(k), "{k} 该摘");
    }
    for k in KEPT
        .iter()
        .chain(&["CCM_FILEWIN_PROC_CHILD", "HOME", "PATH"])
    {
        assert!(!test_home::leaked(k), "{k} 不该摘");
    }
}

const LITTER: &str = "CCM_E2E_TEST_TMP_CHILD";

/// 子进程那一半：在临时目录里留一棵树（`fail` ⇒ 留完再红）。只在下面那条判据拉起时跑。
#[test]
#[ignore = "子进程入口：只在 a_test_process_leaves_the_temp_dir_as_it_found_it 拉起时跑"]
fn child_litters_the_temp_dir() {
    let Some(mode) = std::env::var_os(LITTER) else {
        return;
    };
    let d = std::env::temp_dir().join(format!("litter-{}", std::process::id()));
    std::fs::create_dir_all(d.join("deep")).unwrap();
    std::fs::write(d.join("deep/f"), b"x").unwrap();
    println!("littered {}", d.display());
    assert!(mode != "fail", "照令红");
}

/// ★ 测试进程跑完（绿或红）临时目录与跑之前一样：给子测试进程一个新建的空临时目录，它在里面留下的东西随它退出删掉。
/// 正控：子进程确实跑了、确实留了（stdout 里那一行）。
#[test]
fn a_test_process_leaves_the_temp_dir_as_it_found_it() {
    let exe = std::env::current_exe().expect("拿不到测试二进制自己的路径");
    for (mode, verdict) in [("pass", "1 passed"), ("fail", "1 failed")] {
        let empty = test_home::scratch(&format!("tmp-before-{mode}"));
        let mut cmd = std::process::Command::new(&exe);
        cmd.args([
            "--exact",
            "test_home_tests::child_litters_the_temp_dir",
            "--ignored",
            "--test-threads=1",
            "--nocapture",
        ])
        .env_remove(test_home::SANDBOX_MARK)
        .env(LITTER, mode);
        for k in ["TMPDIR", "TMP", "TEMP"] {
            cmd.env(k, &empty);
        }
        let out = cmd.output().expect("起子测试进程");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        // 空目录才删得掉（`remove_dir` 不删非空的）。
        let left = std::fs::remove_dir(&empty).err();
        if left.is_some() {
            std::fs::remove_dir_all(&empty).expect("收拾判据自己的目录");
        }
        assert!(
            text.contains("littered ") && text.contains(verdict),
            "子测试进程没照令跑（{mode}）：\n{text}"
        );
        assert!(
            left.is_none(),
            "子测试进程（{mode}）退出后临时目录里留下了东西：{left:?}\n{text}"
        );
    }
}

/// `set_dir_mode` 只收目录：目录照设；文件 · 指向目录的链接一律当场红（给文件设可执行位只经 `write_exe`），文件的权限位一点不动。
#[cfg(unix)]
#[test]
fn set_dir_mode_takes_only_a_directory() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = test_home::scratch("dirmode");
    let mode =
        |p: &std::path::Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
    let sub = d.join("sub");
    std::fs::create_dir(&sub).expect("建目录");
    test_home::set_dir_mode(&sub, 0o555);
    assert_eq!(mode(&sub), 0o555);
    test_home::set_dir_mode(&sub, 0o755);
    assert_eq!(mode(&sub), 0o755);
    let file = d.join("f");
    std::fs::write(&file, "x").expect("写");
    let before = mode(&file);
    let link = d.join("link");
    std::os::unix::fs::symlink(&sub, &link).expect("链接");
    for p in [&file, &link] {
        let got = std::panic::catch_unwind(|| test_home::set_dir_mode(p, 0o755));
        assert!(got.is_err(), "{} 不是目录却设上了", p.display());
    }
    assert_eq!(mode(&file), before, "文件的权限位被改了");
    assert_eq!(mode(&sub), 0o755, "链接那头的目录被改了");
}

/// 旁边不停 fork 时，`write_exe` 写的假程序马上 exec 也起得来：一次 ETXTBSY 都没有（撞上一次当场红、不重试）。
#[cfg(unix)]
#[test]
fn a_fake_program_written_while_others_fork_execs_without_etxtbsy() {
    let d = test_home::scratch("wexe");
    let _f = test_home::forking(4);
    for i in 0..300 {
        let p = d.join(format!("p{i}"));
        test_home::write_exe(&p, "#!/bin/sh\nexit 0\n");
        match std::process::Command::new(&p).status() {
            Ok(st) => assert!(st.success(), "第 {i} 次：假程序退出不是 0：{st}"),
            Err(e) => panic!(
                "第 {i} 次：exec 刚写好的假程序起不来：{e}（{:?}）",
                e.kind()
            ),
        }
    }
}

/// ★ 经 `test_home::rerun` 清环境重起的子测试进程，最后 exec 成别的程序（起会话那几条判据的形状），系统临时目录里也不留它的
/// 沙箱根 `ccm-<pid>`（清了环境的进程，系统临时目录就是 `/tmp`）。正控：子进程那一行印出来了 —— 真跑了、真走到了 exec。
#[cfg(unix)]
#[test]
fn a_rerun_child_that_execs_away_leaves_no_sandbox_in_tmp() {
    let child = test_home::rerun("test_home_tests::child_sees_no_outer_session")
        .env(EXEC_AWAY, "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("起子测试进程");
    let pid = child.id();
    let out = child.wait_with_output().expect("收子测试进程");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let left = Path::new("/tmp").join(format!("ccm-{pid}"));
    let leaked = left.exists();
    if leaked {
        std::fs::remove_dir_all(&left).expect("收拾漏下的沙箱根");
    }
    assert!(
        out.status.success() && text.contains(&format!("exec-away {pid}")),
        "子测试进程没走到 exec：{}\n{text}",
        out.status
    );
    assert!(
        !leaked,
        "{} 留在了系统临时目录 —— rerun 没把沙箱交给子进程，它 exec 走后没人删",
        left.display()
    );
}
