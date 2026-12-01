//! 起子进程原语的行为：期限到点杀整组（孙进程也没了、直接子进程已收尸）· 自有环境无条件摘 · 显式交自有格只有一个口。

use super::*;

/// `/proc/<pid>` 还在且不是僵尸 ⇒ 活着；僵尸单独报（没被收尸）。
#[cfg(target_os = "linux")]
fn proc_state(pid: &str) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(") ")
        .and_then(|(_, rest)| rest.chars().next())
}

/// 有界地等某个 pid 从进程表里消失（被杀之后内核与收尸方要一点时间）。
#[cfg(target_os = "linux")]
fn gone_within(pid: &str, tries: u32) -> Result<(), Option<char>> {
    for _ in 0..tries {
        match proc_state(pid) {
            None => return Ok(()),
            Some(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    Err(proc_state(pid))
}

/// 名单 == 起常驻后端的那一方只交给它自己用的那几格（手写期望，异源：逐个现取各模块的常量）。
#[test]
fn own_envs_are_exactly_what_the_host_hands_the_backend_for_itself() {
    let got: std::collections::BTreeSet<&str> = OWN_ENVS.into_iter().collect();
    let want: std::collections::BTreeSet<&str> = ["CCM_RESIDENT", "CCM_BACKEND_STDERR_LOG"]
        .into_iter()
        .collect();
    assert_eq!(got, want);
    // 起常驻载体交下去的那几格 == 这一份 ＋ 中转口：判据住后端库根（`platform/cross_tests.rs`，要读上层）。
}

/// 超时：用时 < 期限 ＋ 余量；它起的孙进程也没了；直接子进程已被收尸（不留僵尸）。
#[cfg(target_os = "linux")]
#[test]
fn a_child_past_its_deadline_is_killed_with_its_whole_group_and_reaped() {
    let d = test_home::scratch("timeout");
    let script = format!(
        "sleep {s} & echo $! > {g}; echo $$ > {c}; wait",
        s = 2 * guard_core::wall::CEILING_SECS,
        g = d.join("grand").display(),
        c = d.join("child").display()
    );
    let t0 = std::time::Instant::now();
    let r = Child::new("sh")
        .args(["-c", &script])
        .run(Deadline::millis(400));
    let took = t0.elapsed();
    match r {
        Err(ChildFail::TimedOut { after, .. }) => assert_eq!(after, Deadline::millis(400)),
        other => panic!("该超时：{other:?}"),
    }
    assert!(
        took < guard_core::wall::CEILING,
        "超时之后还拖了这么久：{took:?}"
    );
    let grand = std::fs::read_to_string(d.join("grand")).expect("孙进程 pid");
    let child = std::fs::read_to_string(d.join("child")).expect("子进程 pid");
    assert_eq!(
        gone_within(grand.trim(), 100),
        Ok(()),
        "孙进程 {grand} 没跟着组一起没"
    );
    assert_eq!(
        gone_within(child.trim(), 100),
        Ok(()),
        "直接子进程 {child} 没被收尸（'Z' = 僵尸）"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 期限内结束：退出码与两条输出原样；stdin 是空设备（`cat` 立刻读到 EOF）。
#[cfg(unix)]
#[test]
fn a_child_within_its_deadline_hands_back_status_and_both_streams() {
    let out = Child::new("sh")
        .args(["-c", "cat; printf out; printf err >&2; exit 3"])
        .run(Deadline::secs(10))
        .expect("跑完");
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(out.stdout, b"out");
    assert_eq!(out.stderr, b"err");
}

/// 喂标准输入：给定的字节原样进它的 stdin、写完就关（1 MiB 大过管道缓冲：写与读各一条线，不互等）。
#[cfg(unix)]
#[test]
fn fed_bytes_reach_the_childs_stdin_whole_and_then_close() {
    let unit = "ab\n一".as_bytes();
    let big: Vec<u8> = unit.iter().copied().cycle().take(1 << 20).collect();
    let out = Child::new("sh")
        .args(["-c", "cat; printf end >&2"])
        .stdin_bytes(big.clone())
        .run(Deadline::secs(20))
        .expect("跑完");
    assert_eq!(out.status.code(), Some(0));
    assert!(
        out.stdout == big,
        "原样读回（{} 字节，应 {}）",
        out.stdout.len(),
        big.len()
    );
    assert_eq!(out.stderr, b"end", "stdin 写完关了 ⇒ cat 读到头、往下走");
}

/// 输出超了 [`PIPE_CAP`]（stdout · stderr 哪一路都一样）⇒ `run` 回错，不交前一截当整份；错里说的是超了上限、带上限的数。
#[cfg(unix)]
#[test]
fn a_run_whose_output_goes_past_the_cap_fails_saying_so() {
    let over = (PIPE_CAP.bytes + 1).to_string();
    let said = copy_text(
        "beFs.readRegularCapped.tooBig",
        &[("cap", &PIPE_CAP.bytes.to_string())],
    );
    for (which, script) in [
        ("stdout", format!("head -c {over} /dev/zero")),
        ("stderr", format!("head -c {over} /dev/zero >&2")),
    ] {
        let r = Child::new("sh")
            .args(["-c", script.as_str()])
            .run(Deadline::secs(60));
        match r {
            Err(ChildFail::Io(e)) => assert_eq!(e.to_string(), said, "{which}：错里说超了上限"),
            Err(e) => panic!("{which}：超了上限该回那一句，得到 {e:?}"),
            Ok(o) => panic!(
                "{which}：超了上限该回错，却交了 {} · {} 字节",
                o.stdout.len(),
                o.stderr.len()
            ),
        }
    }
}

#[test]
fn a_missing_program_is_not_found() {
    let r = Child::new("/nonexistent/ccm-child-test-prog").run(Deadline::secs(5));
    assert!(matches!(r, Err(ChildFail::NotFound(_))), "{r:?}");
}

/// 环境：自有那几格**无条件**摘（不论继承来的还是清空后白名单里列的）；`pass_own` 显式交的到得了；别的照旧。
#[test]
fn own_envs_never_reach_a_child_except_through_pass_own() {
    let c = Child::new("env")
        .inherit_only(&["PATH", "CCM_RESIDENT"])
        .env("KEEP_ME", "1")
        .pass_own("CCM_BACKEND_STDERR_LOG", "/iso/stderr.log");
    let cmd = c.command();
    let set: std::collections::BTreeMap<String, Option<String>> = cmd
        .get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    for k in OWN_ENVS {
        let want = (k == "CCM_BACKEND_STDERR_LOG").then(|| "/iso/stderr.log".to_string());
        assert_eq!(set.get(k).cloned().flatten(), want, "{k}：{set:?}");
    }
    assert_eq!(set.get("KEEP_ME"), Some(&Some("1".to_string())));
    // 不清空环境的那一形：继承来的自有格逐个显式摘掉。
    let inherit = Child::new("env").command();
    let removed: Vec<String> = inherit
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    for k in OWN_ENVS {
        assert!(removed.iter().any(|r| r == k), "{k} 没被摘：{removed:?}");
    }
}

/// 行为：真起一个 `env`，自有格只剩 `pass_own` 交的那一格。
#[cfg(unix)]
#[test]
fn a_real_child_sees_only_the_own_env_passed_on_purpose() {
    let out = Child::new("env")
        .env("KEEP_ME", "1")
        .pass_own("CCM_RESIDENT", "7")
        .run(Deadline::secs(10))
        .expect("起 env");
    let text = String::from_utf8_lossy(&out.stdout);
    let names: std::collections::BTreeMap<&str, &str> =
        text.lines().filter_map(|l| l.split_once('=')).collect();
    for k in OWN_ENVS {
        if k == "CCM_RESIDENT" {
            assert_eq!(names.get(k), Some(&"7"), "{text}");
        } else {
            assert!(!names.contains_key(k), "子进程拿到了 {k}：{text}");
        }
    }
    assert_eq!(names.get("KEEP_ME"), Some(&"1"), "正控：{text}");
}

/// 脱离起：自成进程组（组号 == 自己的 pid）。
#[cfg(target_os = "linux")]
#[test]
fn a_detached_child_leads_its_own_group() {
    let d = test_home::scratch("detach");
    let f = d.join("pgid");
    let started = Child::new("sh")
        .args([
            "-c",
            &format!("ps -o pgid= -p $$ > {}; echo {READY_LINE}", f.display()),
        ])
        .detach_until_ready(Deadline::secs(20))
        .expect("脱离起");
    let Started::Ready { pid } = started else {
        panic!("没说起好：{started:?}");
    };
    let got = std::fs::read_to_string(&f).unwrap_or_default();
    assert_eq!(got.trim(), pid.to_string());
    let _ = std::fs::remove_dir_all(&d);
}

/// 显式交自有格的口（`pass_own`）生产段**恰好一个调用点**，在起常驻后端那一处；正控：原语里的定义不算调用点。
#[test]
fn pass_own_has_exactly_one_production_caller_and_it_starts_the_resident() {
    let src = guard_core::addr::backend_src_root();
    let mut hits: Vec<(String, usize)> = Vec::new();
    for (p, raw) in guard_core::scan_tree_excluding(&src, &["rs"], &[]) {
        let rel = p
            .strip_prefix(&src)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let n = guard_core::production_code(&raw)
            .matches(".pass_own(")
            .count();
        if n > 0 {
            hits.push((rel, n));
        }
    }
    assert_eq!(
        hits,
        vec![("control/machines/resident.rs".to_string(), 1)],
        "自有环境（监听口 · 钥匙文件 · 诊断文件）只许起常驻后端那一处显式交"
    );
}

/// 总期限：第一发卡住只等到总期限（不是它自己的期限）；剩下的那一发**不起**、直接回超时；话里报的是总期限。
#[cfg(unix)]
#[test]
fn a_command_budget_cuts_the_stuck_child_short_and_spawns_nothing_after_it_is_spent() {
    let d = test_home::scratch("budget");
    let mark = d.join("second-ran");
    let t0 = std::time::Instant::now();
    let _b = Budget::start(Deadline::millis(400));
    // 每一发自己的期限是兜底上限的两倍、睡得更久 ⇒ 总期限不生效就撞下面那道（兜底的数）。
    let own = Deadline::secs(2 * guard_core::wall::CEILING_SECS);
    let first = Child::new("sh")
        .args([
            "-c",
            &format!("sleep {}", 4 * guard_core::wall::CEILING_SECS),
        ])
        .run(own);
    let second = Child::new("sh")
        .args(["-c", &format!("touch {}", mark.display())])
        .run(own);
    let took = t0.elapsed();
    for r in [first, second] {
        match r {
            Err(ChildFail::TimedOut { after, .. }) => assert_eq!(after, Deadline::millis(400)),
            other => panic!("该超时：{other:?}"),
        }
    }
    assert!(took < guard_core::wall::CEILING, "没按总期限回：{took:?}");
    assert!(!mark.exists(), "总期限用完了还起了下一发");
    let _ = std::fs::remove_dir_all(&d);
}

/// 嵌套只收紧、不放宽；里层守卫掉了还原成外层那一个；最外层掉了线程上什么都不剩。
#[test]
fn nested_budgets_only_tighten_and_each_guard_restores_what_was_there() {
    let outer = Budget::start(Deadline::secs(60));
    {
        let _looser = Budget::start(Deadline::secs(600));
        let s = Span::here().expect("装着");
        assert_eq!(s.total, Deadline::secs(60), "更松的那一个把外层放宽了");
        {
            let _tighter = Budget::start(Deadline::millis(300));
            assert_eq!(Span::here().expect("装着").total, Deadline::millis(300));
        }
        assert_eq!(
            Span::here().expect("装着").total,
            Deadline::secs(60),
            "里层掉了没还原"
        );
    }
    drop(outer);
    assert!(Span::here().is_none(), "最外层掉了，线程上还挂着期限");
}

/// 线程池复用同一根线程跑下一条命令：上一条的总期限（正常结束或中途 panic）不残留，下一条照自己的期限跑完。
#[cfg(unix)]
#[test]
fn a_reused_thread_carries_no_budget_into_the_next_command() {
    std::thread::spawn(|| {
        {
            let _b = Budget::start(Deadline::millis(50));
        }
        let _ = std::panic::catch_unwind(|| {
            let _b = Budget::start(Deadline::millis(50));
            panic!("上一条命令中途炸了");
        });
        // 不用先睡过那 50 ms：残留的期限要是还挂着，下面那条要跑 200 ms 的命令自己就会被它掐掉。
        assert!(Span::here().is_none(), "上一条的总期限还挂在线程上");
        let out = Child::new("sh")
            .args(["-c", "sleep 0.2; exit 0"])
            .run(Deadline::secs(5))
            .expect("下一条照自己的期限跑完");
        assert!(out.status.success());
    })
    .join()
    .expect("线程");
}

/// 🔴**摘环境按本平台的大小写规矩比**：Windows 不分大小写（`ccm_backend_bin` · `Claude_Code_Session_Id` 照样摘），
/// Unix 分（小写那一格是另一个变量，不归这层管）。两种规矩都量（不靠跑在哪个平台上），再钉住本平台用的是哪一种。
#[test]
fn internal_names_are_compared_the_way_this_platform_compares_env_names() {
    use crate::platform::child_env::{is_internal_as, NAMES_FOLD_CASE};
    let sid = ["CLAUDE_CODE_SESSION_ID"];
    for name in [
        "ccm_backend_bin",
        "Ccm_Backend_Stderr_Log",
        "Ccm_Resident",
        "ccm_backend_stderr_log",
        "Claude_Code_Session_Id",
    ] {
        assert!(
            is_internal_as(name, &sid, true),
            "不分大小写时 {name} 没被摘"
        );
        assert!(
            !is_internal_as(name, &sid, false),
            "分大小写时 {name} 竟被当成了同一格"
        );
    }
    for name in [
        "ccm_relay_port",
        "Ccm_Data_Dir",
        "claude_config_dir",
        "ccm_backend",
        "ccm_listen_port",
    ] {
        assert!(
            !is_internal_as(name, &sid, true),
            "不分大小写时 {name} 被摘错了（它该往下传）"
        );
    }
    assert!(
        is_internal_as("CCM_BACKEND_BIN", &sid, false),
        "正控：逐字相等那一形没摘"
    );
    assert_eq!(NAMES_FOLD_CASE, cfg!(windows), "本平台的大小写规矩钉错了");
    assert_eq!(
        crate::platform::child_env::is_internal("ccm_backend_bin"),
        cfg!(windows),
        "is_internal 没按本平台的规矩比"
    );
}

/// ★ 内部变量族只剩 `CCM_BACKEND_` 一族：旧常驻回收链读的监听口 · 钥匙文件那一族已经没人读，照普通变量往下传；
/// 生产源码里也不再出现那个前缀（名字由两半拼出来，本文件自己不算一处）。
#[test]
fn only_the_backend_family_is_internal_and_the_retired_listen_family_passes_through() {
    use crate::platform::child_env::{is_internal, INTERNAL_PREFIXES};
    let retired = format!("CCM_{}_", "LISTEN");
    assert_eq!(INTERNAL_PREFIXES[..], ["CCM_BACKEND_"]);
    assert!(
        !is_internal(&format!("{retired}PORT")),
        "退役那一族该往下传"
    );
    assert!(is_internal("CCM_BACKEND_BIN"), "正控：后端那一族照摘");
    let all = guard_core::scan_tree!(&guard_core::addr::backend_src_root(), &["rs"]);
    assert!(all.len() > 100, "人群只有 {} 份，扫空了", all.len());
    let hits: Vec<_> = all
        .iter()
        .filter(|(_, text)| text.contains(&retired))
        .map(|(p, _)| p.display().to_string())
        .collect();
    assert!(hits.is_empty(), "生产源码里还有退役前缀：{hits:?}");
}

/// 长寿子进程：关掉它的 stdin ⇒ 读到头就自己退的程序自己退了（输出读到头、退出码 0，不是被杀的）——拿着它的那一方还没放手。
/// （终端订阅收 tmux 控制模式客户端就走这一条：直接杀会让 tmux 3.6a 的 server 段错误。）
#[cfg(unix)]
#[test]
fn closing_a_streaming_childs_stdin_lets_it_leave_on_its_own() {
    use std::io::Read;
    let mut s = Child::new("sh")
        .args(["-c", "cat; echo bye-zq"])
        .stream()
        .expect("起得来");
    let mut out = s.take_stdout().expect("输出流");
    s.close_stdin();
    let mut got = String::new();
    out.read_to_string(&mut got).expect("读到头");
    assert_eq!(
        got, "bye-zq\n",
        "stdin 关了，cat 读到头之后那一行该印出来、再退"
    );
    let status = s.child.wait().expect("收尸");
    assert!(status.success(), "它是自己退的，不是被杀的：{status:?}");
}

// ── 在伪终端里一问一答（`Child::converse_in_terminal`）──────────────────────────────────────────

/// 收它说的话，直到它退了（有界：判据的墙钟上限）。
#[cfg(unix)]
fn heard_until_exit(rx: &mpsc::Receiver<Heard>) -> (Vec<String>, Option<Option<i32>>) {
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut lines = Vec::new();
    while std::time::Instant::now() < deadline {
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(Heard::Out(l) | Heard::Err(l)) => lines.push(l),
            Ok(Heard::Exited(c)) => return (lines, Some(c)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    (lines, None)
}

/// 起在终端里（stdin · stdout 都是终端）；程序照交给它的 `PATH` 找；显式环境 · 工作目录照交；
/// 输出逐行交、去掉回车与控制序列（OSC 8 超链接只留可见的字）；写进去的一行它读得到；退出码最后一件。
#[cfg(unix)]
#[test]
fn a_terminal_conversation_runs_on_a_tty_and_hands_back_plain_lines() {
    let d = test_home::scratch("pty-talk");
    std::fs::create_dir_all(d.join("bin")).unwrap();
    let prog = d.join("bin").join("talker");
    // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
    test_home::write_exe(
        &prog,
        "#!/bin/sh\n[ -t 0 ] && [ -t 1 ] || { echo notty; exit 3; }\n\
         echo \"env:$KEEP_ME own:${CCM_RESIDENT:-none}\"; pwd\n\
         printf 'Visit:\\n  \\033]8;;https://x.test/a?b=1\\007\\033[94mhttps://x.test/a?b=1\\033[39m\\033]8;;\\007\\n'\n\
         printf 'prompt: '\nread -r l\necho \"got:$l\"\nexit 4\n",
    );
    let mut conv = Child::new("talker")
        .env("PATH", format!("{}:/usr/bin:/bin", d.join("bin").display()))
        .env("KEEP_ME", "1")
        .current_dir(&d)
        .converse_in_terminal()
        .expect("起在终端里");
    let rx = conv.take_heard().expect("说的话");
    // 等它问了再答（提示符没有换行，不单独成一行；等 `Visit` 那两行到了就答）。
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut early = Vec::new();
    while !early.iter().any(|l: &String| l.contains("x.test"))
        && std::time::Instant::now() < deadline
    {
        if let Ok(Heard::Out(l)) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
            early.push(l);
        }
    }
    conv.say("hello").expect("写一行");
    let (rest, code) = heard_until_exit(&rx);
    let all: Vec<String> = early.into_iter().chain(rest).collect();
    assert_eq!(code, Some(Some(4)), "退出码最后一件：{all:?}");
    assert!(
        !all.iter().any(|l| l.contains("notty")),
        "不是终端：{all:?}"
    );
    assert!(
        all.contains(&"env:1 own:none".to_string()),
        "显式环境 · 自有格照摘：{all:?}"
    );
    let real = std::fs::canonicalize(&d).unwrap().display().to_string();
    assert!(
        all.iter()
            .any(|l| *l == real || *l == d.display().to_string()),
        "工作目录：{all:?}"
    );
    assert!(
        all.contains(&"  https://x.test/a?b=1".to_string()),
        "超链接只留可见的字：{all:?}"
    );
    assert!(
        all.iter().any(|l| l.ends_with("got:hello")),
        "写进去的那一行：{all:?}"
    );
    assert!(
        all.iter()
            .all(|l| !l.contains('\u{1b}') && !l.contains('\r') && !l.contains('\u{7}')),
        "控制序列 · 回车没去干净：{all:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 它问光标在哪（`ESC [ 6 n`）⇒ 这一头像终端那样答一句光标位置（`ESC [ 行 ; 列 R`）。
/// Windows 的伪终端（ConPTY）一起来就先这么问，不答就把它的输出整个压住（终端里起的那一个看着像没跑）；这里在 Unix 上照同一个问法钉。
#[cfg(unix)]
#[test]
fn a_terminal_conversation_answers_where_the_cursor_is() {
    let mut conv = Child::new("sh")
        .args([
            "-c",
            "stty -icanon -echo; printf '\\033[6n'; a=$(head -c 6 | tr -d '\\033'); echo \"got:$a\"",
        ])
        .converse_in_terminal()
        .expect("起在终端里");
    let rx = conv.take_heard().expect("说的话");
    let (all, code) = heard_until_exit(&rx);
    assert_eq!(code, Some(Some(0)), "没等到它退（问了没人答）：{all:?}");
    assert!(
        all.iter().any(|l| l.ends_with("got:[1;1R")),
        "答的不是光标位置：{all:?}"
    );
}

/// 放手即收：它与它起的孙进程都没了，直接子进程已收尸。
#[cfg(target_os = "linux")]
#[test]
fn dropping_a_terminal_conversation_kills_its_whole_group() {
    let d = test_home::scratch("pty-drop");
    let script = format!(
        "sleep {s} & echo $! > {g}; echo $$ > {c}; echo ready; wait",
        s = 2 * guard_core::wall::CEILING_SECS,
        g = d.join("grand").display(),
        c = d.join("child").display()
    );
    let mut conv = Child::new("sh")
        .args(["-c", &script])
        .converse_in_terminal()
        .expect("起在终端里");
    let rx = conv.take_heard().expect("说的话");
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    while std::time::Instant::now() < deadline {
        if let Ok(Heard::Out(l)) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
            if l == "ready" {
                break;
            }
        }
    }
    let grand = std::fs::read_to_string(d.join("grand")).expect("孙进程 pid");
    let child = std::fs::read_to_string(d.join("child")).expect("子进程 pid");
    drop(conv);
    assert_eq!(
        gone_within(grand.trim(), 100),
        Ok(()),
        "孙进程 {grand} 没跟着组一起没"
    );
    assert_eq!(
        gone_within(child.trim(), 100),
        Ok(()),
        "直接子进程 {child} 没被收尸"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 终端输出的一行 ⇒ 人看得见的字：CSI（颜色 · 光标）· OSC（含 OSC 8 超链接，BEL 或 ST 收尾）· 两字节转义 · 回车都去掉。
#[test]
fn terminal_text_keeps_only_what_is_visible() {
    assert_eq!(plain_line(b"\x1b[94mhi\x1b[39m\r"), "hi");
    assert_eq!(
        plain_line(b"\x1b]8;;https://a.test/x\x07link\x1b]8;;\x07"),
        "link"
    );
    assert_eq!(plain_line(b"\x1b]0;title\x1b\\a\x1b(Bb"), "ab");
    assert_eq!(plain_line(b"\x1b[2K\x1b[1Gprompt: "), "prompt: ");
    assert_eq!(plain_line("中文\u{1b}[0m".as_bytes()), "中文");
}

/// 一问一答那一种（管道 · 终端两种起法）放手时连整棵一起收 —— **Windows 那一侧**。
/// Windows 那段本机不编 ⇒ 把源码当数据读（同 `tests/common/pidwatch-core/windows_shape_tests.rs` 的处境）；行为判据是下一条，只在 Windows 上跑。
/// 钉：① 不再拿伪终端库给的那一把（它只杀直接子进程，`claude` 起的孙进程会留下）；
/// ② 两种起法都交给 `os::Group` 里「整棵」那一种；③ Windows 的那一种是设了「关句柄即杀」的 Job。
#[test]
fn a_conversation_is_released_with_its_whole_tree_on_windows_too() {
    let src = guard_core::production_code(include_str!("../../../src/backend/platform/child.rs"));
    let between = |from: &str, to: &str| -> String {
        let at = src.find(from).unwrap_or_else(|| {
            panic!("找不到 `{from}` —— child.rs 的形状变了，本条的读法要跟着改")
        });
        let rest = &src[at..];
        let end = rest[from.len()..]
            .find(to)
            .map(|e| e + from.len())
            .unwrap_or_else(|| panic!("`{from}` 之后找不到 `{to}`"));
        rest[..end].to_string()
    };
    assert!(
        !src.contains("clone_killer"),
        "终端那一种放手时还在用伪终端库那一把（只杀直接子进程）"
    );
    let piped = between("pub fn converse(self)", "pub fn converse_in_terminal");
    assert!(
        piped.contains("os::Group::adopt_tree(&child)"),
        "管道那一种没交给整棵那一种 Group"
    );
    let terminal = between("pub fn converse_in_terminal", "fn pty_fail");
    assert!(
        terminal.contains("os::Group::tree_of_handle"),
        "终端那一种在 Windows 上没交给整棵那一种 Group"
    );
    let win = between("#[cfg(windows)]\nmod os {", "\n}\n");
    for must in [
        "fn tree_of_handle(",
        "fn adopt_tree(",
        "SetInformationJobObject(",
        "KILL_ON_JOB_CLOSE",
    ] {
        assert!(win.contains(must), "Windows 的 os 里少了 `{must}`");
    }
}

/// 同上一条的行为：Windows 上终端里起的那一个起了孙进程，放手 ⇒ 孙进程也没了。
#[cfg(windows)]
#[test]
fn dropping_a_terminal_conversation_on_windows_takes_its_grandchild_too() {
    let d = test_home::scratch("pty-drop-win");
    let grand = d.join("grand");
    let script = format!(
        "$p = Start-Process -PassThru -NoNewWindow -FilePath ping.exe -ArgumentList '-n','{n}','127.0.0.1'; \
         Set-Content -Path '{g}' -Value $p.Id; 'ready'; Start-Sleep -Seconds {n}",
        n = 2 * guard_core::wall::CEILING_SECS,
        g = grand.display()
    );
    let mut conv = Child::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .converse_in_terminal()
        .expect("起在终端里");
    let rx = conv.take_heard().expect("说的话");
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    while std::time::Instant::now() < deadline {
        if let Ok(Heard::Out(l)) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
            if l.trim() == "ready" {
                break;
            }
        }
    }
    let pid = std::fs::read_to_string(&grand).expect("孙进程 pid");
    let pid = pid.trim().to_string();
    let alive = |pid: &str| {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .expect("tasklist");
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    };
    assert!(alive(&pid), "放手之前孙进程 {pid} 就不在了（判据没起对）");
    drop(conv);
    let mut gone = false;
    for _ in guard_core::wall::rounds() {
        if !alive(&pid) {
            gone = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(gone, "孙进程 {pid} 没跟着一起收");
    let _ = std::fs::remove_dir_all(&d);
}

/// Windows 上那个进程此刻在不在（`tasklist` 按 pid 筛）。
#[cfg(windows)]
fn win_alive(pid: &str) -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .expect("tasklist");
    String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
}

/// 判据用的一个「关句柄即杀」的 Job（许不许里面的进程脱离由判据定）：落地即关、里面还活着的全收。
/// 结构照 winnt.h（`JOBOBJECT_EXTENDED_LIMIT_INFORMATION`，64 位 144 字节）。
#[cfg(windows)]
struct TestJob(std::os::windows::io::RawHandle);

#[cfg(windows)]
mod test_job_ffi {
    use std::os::windows::io::RawHandle;
    #[repr(C)]
    #[derive(Default)]
    pub(super) struct Basic {
        pub(super) a: i64,
        pub(super) b: i64,
        pub(super) flags: u32,
        pub(super) c: usize,
        pub(super) d: usize,
        pub(super) e: u32,
        pub(super) f: usize,
        pub(super) g: u32,
        pub(super) h: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    pub(super) struct Extended {
        pub(super) basic: Basic,
        pub(super) io: [u64; 6],
        pub(super) m: [usize; 4],
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub(super) fn CreateJobObjectW(
            attrs: *mut core::ffi::c_void,
            name: *const u16,
        ) -> RawHandle;
        pub(super) fn SetInformationJobObject(
            job: RawHandle,
            class: i32,
            info: *const core::ffi::c_void,
            len: u32,
        ) -> i32;
        pub(super) fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        pub(super) fn CloseHandle(h: RawHandle) -> i32;
    }
}

#[cfg(windows)]
impl TestJob {
    fn new(breakaway_ok: bool) -> TestJob {
        use test_job_ffi::*;
        // `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` · `JOB_OBJECT_LIMIT_BREAKAWAY_OK`；信息类 9 ＝ 扩展限制。
        let flags = 0x2000 | if breakaway_ok { 0x0800 } else { 0 };
        let job = unsafe { CreateJobObjectW(core::ptr::null_mut(), core::ptr::null()) };
        assert!(!job.is_null(), "建不出 Job");
        let info = Extended {
            basic: Basic {
                flags,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(std::mem::size_of::<Extended>(), 144);
        let ok = unsafe {
            SetInformationJobObject(
                job,
                9,
                (&info as *const Extended).cast(),
                std::mem::size_of::<Extended>() as u32,
            )
        };
        assert!(ok != 0, "Job 设不上");
        TestJob(job)
    }

    fn assign(&self, child: &std::process::Child) -> bool {
        use std::os::windows::io::AsRawHandle as _;
        unsafe { test_job_ffi::AssignProcessToJobObject(self.0, child.as_raw_handle()) != 0 }
    }
}

#[cfg(windows)]
impl Drop for TestJob {
    fn drop(&mut self) {
        unsafe { test_job_ffi::CloseHandle(self.0) };
    }
}

/// 下面几条判据的帮手（只被它们当子进程叫）：脱离起一个 `ping`，把它的 pid 写进 `CCM_T_DETACH_PIDFILE`。
/// 设了 `CCM_T_DETACH_LINGER` ⇒ 写完不退、一直等着（等起它的那一方到点杀组）。
/// 设了 `CCM_T_DETACH_VIA_RUN` ⇒ 自己不脱离起，当中间那一层：用 [`Child::run`] 叫（摘掉这一格的）自己，等它交回就退。
#[cfg(windows)]
#[test]
#[ignore = "只被几条脱离起（Windows）的判据当子进程叫"]
fn detach_helper_inner() {
    let Some(f) = std::env::var_os("CCM_T_DETACH_PIDFILE") else {
        return;
    };
    if std::env::var_os("CCM_T_DETACH_VIA_RUN").is_some() {
        let r = Child::new(std::env::current_exe().expect("本测试程序"))
            .args([
                "child::tests::detach_helper_inner",
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env_remove("CCM_T_DETACH_VIA_RUN")
            .run(Deadline::secs(20));
        assert!(
            r.as_ref().is_ok_and(|o| o.status.success()),
            "帮手没脱离起来：{r:?}"
        );
        return;
    }
    let n = (4 * guard_core::wall::CEILING_SECS).to_string();
    // 先说起好了（回信管道那一行），再一直 ping 着。
    let started = Child::new("cmd.exe")
        .args([
            "/d",
            "/c",
            &format!("echo {READY_LINE}&ping -n {n} 127.0.0.1 >nul"),
        ])
        .detach_until_ready(Deadline::secs(20))
        .expect("脱离起");
    let Started::Ready { pid } = started else {
        panic!("没说起好：{started:?}");
    };
    let tmp = std::path::PathBuf::from(&f).with_extension("t");
    std::fs::write(&tmp, pid.to_string()).expect("写 pid");
    std::fs::rename(&tmp, &f).expect("改名");
    if std::env::var_os("CCM_T_DETACH_LINGER").is_some() {
        // 不等任何事：一直停在这里，直到起它的那一方到点杀组（`park` 可能空醒 ⇒ 再停）。
        loop {
            std::thread::park();
        }
    }
}

/// 照 pid 收掉一个脱离起的 `ping`（判据收尾）。
#[cfg(windows)]
fn win_kill(pid: &str) {
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", pid, "/F"])
        .output();
}

/// 用 [`Child::run`] 叫帮手（它的输出是 `run` 收的那两根管道）；回 `run` 的结局与脱离起的那个的 pid。
#[cfg(windows)]
fn run_detach_helper(
    tag: &str,
    linger: bool,
    within: Deadline,
) -> (Result<std::process::Output, ChildFail>, Option<String>) {
    let d = test_home::scratch(tag);
    let f = d.join("pid");
    let mut c = Child::new(std::env::current_exe().expect("本测试程序"))
        .args([
            "child::tests::detach_helper_inner",
            "--exact",
            "--ignored",
            "--test-threads=1",
        ])
        .env("CCM_T_DETACH_PIDFILE", &f);
    if linger {
        c = c.env("CCM_T_DETACH_LINGER", "1");
    }
    let r = c.run(within);
    let pid = std::fs::read_to_string(&f)
        .ok()
        .map(|p| p.trim().to_string());
    let _ = std::fs::remove_dir_all(&d);
    (r, pid)
}

/// 脱离起（Windows）只交它自己那三格空设备：起它的那一方的输出是一根管道（`run` 收的那一种）⇒
/// 脱离起的那个不替它攥着这根管道，起它的那一方一退，`run` 就读到头、交回结局（不等脱离起的那个退）。
#[cfg(windows)]
#[test]
fn a_detached_child_on_windows_leaves_its_starters_output_pipe_alone() {
    let (r, pid) = run_detach_helper("detach-win-pipe", false, Deadline::secs(20));
    let alive = pid.as_deref().is_some_and(win_alive);
    if let Some(p) = &pid {
        win_kill(p);
    }
    match r {
        Ok(o) => assert!(o.status.success(), "帮手没脱离起来：{o:?}"),
        Err(e) => panic!("起它的那一方退了，`run` 却没读到头：{e:?}"),
    }
    assert!(alive, "脱离起的 {pid:?} 一起来就没了");
}

/// 脱离起（Windows）也不替**再上一层**攥着管道：桌面 PowerShell `$out = … | & ccm.exe` 那一形 ——
/// 最外层持一根管道收中间那一层的输出，中间那一层用 `run` 起帮手、帮手脱离起一个 `ping` ⇒ 中间那一层一退，最外层就读到头。
/// 中间那一层的标准输出是从最外层继承来的可继承句柄；它起帮手时这一格不许跟着交下去，不然帮手再脱离起的那个就带着它。
#[cfg(windows)]
#[test]
fn a_detached_child_on_windows_leaves_the_pipe_two_levels_up_alone() {
    let d = test_home::scratch("detach-win-two-up");
    let f = d.join("pid");
    let mut mid = std::process::Command::new(std::env::current_exe().expect("本测试程序"))
        .args([
            "child::tests::detach_helper_inner",
            "--exact",
            "--ignored",
            "--test-threads=1",
        ])
        .env("CCM_T_DETACH_PIDFILE", &f)
        .env("CCM_T_DETACH_VIA_RUN", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("起中间那一层");
    let mut out = mid.stdout.take().expect("中间那一层的输出");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = out.read_to_end(&mut all);
        let _ = tx.send(all);
    });
    let status = mid.wait().expect("等中间那一层");
    let mut whole = None;
    for _ in guard_core::wall::rounds().take(400) {
        if let Ok(all) = rx.try_recv() {
            whole = Some(all);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let pid = std::fs::read_to_string(&f)
        .ok()
        .map(|p| p.trim().to_string());
    if let Some(p) = &pid {
        win_kill(p);
    }
    let _ = std::fs::remove_dir_all(&d);
    assert!(status.success(), "中间那一层没走完：{status:?}");
    assert!(pid.is_some(), "帮手没写出脱离起的那个的 pid");
    assert!(
        whole.is_some(),
        "中间那一层退了，最外层却读不到头：脱离起的 {pid:?} 替它攥着那根管道"
    );
}

/// 脱离起（Windows）脱离 `run` 给它那一组建的 Job：起它的那一方过了期限、整组被杀 ⇒ 脱离起的那个还活着。
#[cfg(windows)]
#[test]
fn a_detached_child_on_windows_outlives_the_run_group_that_started_it() {
    let (r, pid) = run_detach_helper("detach-win-run-group", true, Deadline::secs(20));
    assert!(
        matches!(r, Err(ChildFail::TimedOut { .. })),
        "帮手一直等着，该到点：{r:?}"
    );
    let pid = pid.expect("脱离起的那个的 pid（帮手在期限内写好）");
    // 整组已杀：多看几轮，防终止慢一拍时把「还没来得及没」当成活着。
    let mut alive = win_alive(&pid);
    for _ in guard_core::wall::rounds().take(20) {
        alive = win_alive(&pid);
        if !alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if alive {
        win_kill(&pid);
    }
    assert!(alive, "`run` 那一组被杀之后，脱离起的 {pid} 跟着没了");
}

/// 脱离起（Windows）：起它的那一方在一个「关句柄即杀」的 Job 里 ——
/// Job 许脱离 ⇒ 它脱离出去，Job 收掉之后它还活着；Job 不许脱离 ⇒ 照样起得来（退成留在 Job 里），Job 收掉它跟着没（照实）。
#[cfg(windows)]
#[test]
fn a_detached_child_on_windows_outlives_the_job_that_started_it() {
    for (breakaway_ok, survives) in [(true, true), (false, false)] {
        let d = test_home::scratch(&format!("detach-win-{breakaway_ok}"));
        let f = d.join("pid");
        let job = TestJob::new(breakaway_ok);
        let mut inner = std::process::Command::new(std::env::current_exe().expect("本测试程序"))
            .args([
                "child::tests::detach_helper_inner",
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env("CCM_T_DETACH_PIDFILE", &f)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("起帮手");
        assert!(job.assign(&inner), "帮手放不进 Job（判据没起对）");
        let status = inner.wait().expect("等帮手");
        assert!(status.success(), "帮手没脱离起来：{status:?}");
        let pid = std::fs::read_to_string(&f).expect("脱离起的那个的 pid");
        let pid = pid.trim().to_string();
        assert!(win_alive(&pid), "脱离起的 {pid} 一起来就没了");
        // 哨兵：一个老老实实留在 Job 里的进程。它没了 ＝ Job 已经收过了，这时再看脱离起的那个（等的是条件，不是钟）。
        let n = (4 * guard_core::wall::CEILING_SECS).to_string();
        let mut sentinel = std::process::Command::new("ping.exe")
            .args(["-n", &n, "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("起哨兵");
        assert!(job.assign(&sentinel), "哨兵放不进 Job");
        drop(job);
        let _ = sentinel.wait();
        let mut alive = win_alive(&pid);
        if !survives {
            for _ in guard_core::wall::rounds() {
                alive = win_alive(&pid);
                if !alive {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        assert_eq!(
            alive, survives,
            "Job（许脱离 = {breakaway_ok}）收掉之后，脱离起的 {pid} 活着 = {alive}"
        );
        if alive {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid, "/F"])
                .output();
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// 回信管道：没说起好就退了 ⇒ 码与它写过的原话；说了起好 ⇒ 起好（之后它再写什么、退不退都不管）。
#[cfg(unix)]
#[test]
fn a_detached_child_says_whether_it_came_up() {
    let start = |script: &str| {
        Child::new("sh")
            .args(["-c", script])
            .detach_until_ready(Deadline::secs(20))
            .expect("起得来")
    };
    assert_eq!(
        start("echo 名字被占; exit 3"),
        Started::Exited {
            code: Some(3),
            said: "名字被占\n".to_string()
        }
    );
    assert!(matches!(
        start(&format!("echo {READY_LINE}; echo 之后的话; exit 5")),
        Started::Ready { .. }
    ));
}

/// 下一条判据的帮手（只被它当子进程叫）：裸名字起 `ccmdbgfake-launcher`，不显式给 `PATH`；起得来 ⇒ 交它的输出。
#[cfg(unix)]
#[test]
#[ignore = "只被「缺省照起会话那个 shell 的 PATH」那条判据当子进程叫"]
fn default_path_helper_inner() {
    if std::env::var_os("CCM_T_DEFAULT_PATH").is_none() {
        return;
    }
    // 链上再往下一层（常驻后端 → ccm → 托管进程 → 里面那一跳那一种）：再叫一次自己，不显式给 `PATH`。
    if std::env::var_os("CCM_T_NEST").is_some() {
        let r = Child::new(std::env::current_exe().expect("本测试程序"))
            .args([
                "child::tests::default_path_helper_inner",
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env_remove("CCM_T_NEST")
            .run(Deadline::secs(60))
            .expect("下一层跑完");
        assert!(
            r.status.success(),
            "下一层没起来：{}{}",
            String::from_utf8_lossy(&r.stdout),
            String::from_utf8_lossy(&r.stderr)
        );
    }
    let out = Child::new("ccmdbgfake-launcher")
        .run(Deadline::secs(20))
        .expect("裸名字照起会话那个 shell 的 PATH 找得到");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "launched");
}

/// 子进程缺省照**起会话那个 shell** 的 `PATH`：本进程的 `PATH` 上没有启动器所在的目录、登录 shell 的有（经 ssh 非登录 shell
/// 起的常驻后端就是这样）⇒ 裸名字照样起得来。假登录 shell 只认 `-l -i -c`，打出带启动器目录的那一份；帮手进程自己的 `PATH` 不含它。
/// 整条链只问一次：帮手再起一层自己，两层都起子进程，假登录 shell 只被起了一次（问到的那一份随子进程往下交）。
#[cfg(unix)]
#[test]
fn a_child_finds_its_program_on_the_session_shells_path_not_the_backends() {
    let d = test_home::scratch("ccmdbg-default-path");
    let bin = d.join("bin");
    std::fs::create_dir_all(&bin).expect("建目录");
    // 两份都马上被起 ⇒ 经 `write_exe` 写（理由同上面终端里对话那条）。
    let exe = test_home::write_exe;
    exe(
        &bin.join("ccmdbgfake-launcher"),
        "#!/bin/sh\necho launched\n",
    );
    let shell = d.join("login-shell");
    exe(
        &shell,
        &format!(
            "#!/bin/sh\n[ \"$1\" = -l ] || exit 9\necho asked >> '{}'\nprintf '%s%s%s' '{m}' '{}:/usr/bin:/bin' '{m}'\n",
            d.join("asked").display(),
            bin.display(),
            m = crate::platform::shell::SESSION_PATH_MARK
        ),
    );
    let r = Child::new(std::env::current_exe().expect("本测试程序"))
        .args([
            "child::tests::default_path_helper_inner",
            "--exact",
            "--ignored",
            "--test-threads=1",
        ])
        .env("CCM_T_DEFAULT_PATH", "1")
        .env("CCM_T_NEST", "1")
        .env("SHELL", &shell)
        .env("PATH", "/usr/bin:/bin")
        .run(Deadline::secs(60))
        .expect("帮手跑完");
    let asked = std::fs::read_to_string(d.join("asked")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.status.success(),
        "帮手没起来：{}{}",
        String::from_utf8_lossy(&r.stdout),
        String::from_utf8_lossy(&r.stderr)
    );
    assert_eq!(asked.lines().count(), 1, "登录 shell 被问了几次：{asked:?}");
}

/// 沙箱家（`test-home` 起测试进程时那一步）把 `TMUX_TMPDIR` 指进本进程的沙箱根、那个目录先建好：
/// 判据起的孙进程（`sh -c 'tmux …'` 那几条不经 [`Child`]，闸管不到）里的裸 tmux 继承它，连不到 `/tmp/tmux-<uid>/default`。
/// 目录不在的话 tmux 退回 `/tmp`，所以「在」也要判。
#[test]
fn the_sandbox_home_points_bare_tmux_into_the_sandbox_root() {
    let root = test_home::sandbox_root();
    let dir = std::env::var_os("TMUX_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            panic!("测试进程里没有 TMUX_TMPDIR —— 孙进程里的裸 tmux 连的是缺省那台")
        });
    assert!(
        dir.starts_with(&root),
        "TMUX_TMPDIR 是 {}，不在沙箱根 {} 底下",
        dir.display(),
        root.display()
    );
    assert!(
        dir.is_dir(),
        "TMUX_TMPDIR {} 不在 —— tmux 会退回 /tmp",
        dir.display()
    );
}

/// 子进程闸建不出那个 socket 目录 ⇒ 当场停：不在的 `TMUX_TMPDIR` 让 tmux 退回 `/tmp`，落回缺省那台。
#[cfg(unix)]
#[test]
fn the_tmux_fence_stops_when_it_cannot_make_its_socket_dir() {
    let d = test_home::scratch("fence-nodir");
    let file = d.join("plain");
    std::fs::write(&file, b"").expect("铺一份普通文件");
    // 根是一份普通文件 ⇒ 底下建不出目录。闸只看交给它的程序名；命令只配、不起（程序是 `true`）。
    let r = std::panic::catch_unwind(|| {
        let mut c = std::process::Command::new("true");
        tmux_fence::apply_under(&file, OsStr::new("tmux"), &[], &[], &mut c);
        c.get_envs()
            .find(|(k, _)| *k == "TMUX_TMPDIR")
            .and_then(|(_, v)| v.map(|v| v.to_os_string()))
    });
    assert!(
        r.is_err(),
        "闸建不出 socket 目录却照样放行（交下去的 TMUX_TMPDIR = {:?}）",
        r.ok().flatten()
    );
}

/// 闸给这一发配的那一格：`Some(Some(v))` 设了 · `Some(None)` 摘了 · `None` 没碰。
fn fence_env(c: &Command, k: &str) -> Option<Option<OsString>> {
    c.get_envs()
        .find(|(n, _)| *n == k)
        .map(|(_, v)| v.map(OsStr::to_os_string))
}

/// 照这几格参数过一道闸（程序名 `tmux`；socket 目录建在这一份判据自己的临时目录底下；命令只配、不起）。
fn fenced(args: &[&str], envs: &[(OsString, Option<OsString>)]) -> Command {
    let base = test_home::scratch("fence-args");
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut c = Command::new("true");
    tmux_fence::apply_under(&base, OsStr::new("tmux"), &args, envs, &mut c);
    c
}

/// 已用全局选项 `-S` 给了 socket 路径的 tmux 闸不改：不设 `TMUX_TMPDIR`、不摘 `TMUX`。
/// `-L name` 不算：它的 socket 落在 `TMUX_TMPDIR` 底下，照样闸住（落进闸的目录，碰不到用户 `/tmp/tmux-<uid>/` 里同名的那台）。
/// 只认子命令之前的全局选项：`capture-pane -S -100` 的 `-S` 是起始行，`-f -S` · `-L S` 的 `-S` / `S` 是值，这几发照样落进闸。
#[test]
fn the_tmux_fence_leaves_a_tmux_given_its_own_socket_path_alone() {
    for args in [
        &["-S", "/x/own.sock", "ls"][..],
        &["-S/x/own.sock", "ls"],
        &["-2u", "-S", "/x/own.sock", "attach"],
        &["-uS/x/own.sock"],
        &["-f", "/dev/null", "-S", "/x/own.sock", "ls"],
        &["-L", "own", "-S", "/x/own.sock", "ls"],
    ] {
        let c = fenced(args, &[]);
        assert_eq!(
            fence_env(&c, "TMUX_TMPDIR"),
            None,
            "{args:?} 给了自己的 socket 路径，闸却改了 TMUX_TMPDIR"
        );
        assert_eq!(
            fence_env(&c, "TMUX"),
            None,
            "{args:?} 给了自己的 socket 路径，闸却碰了 TMUX"
        );
    }
    for args in [
        &["-L", "own", "ls"][..],
        &["-Lown", "ls"],
        &["-uL", "own"],
        &["-L", "S", "ls"],
        &["-LS", "ls"],
        &["-f", "-S", "ls"],
        &["capture-pane", "-p", "-S", "-100"],
        &["-f", "-L", "ls"],
        &["-f/x/S.conf", "ls"],
        &["-fL", "ls"],
        &["-T", "S", "ls"],
        &["-uc", "-S", "ls"],
        &["ls", "-L", "x"],
        &["--", "-L", "x"],
        &[],
    ] {
        let c = fenced(args, &[]);
        assert!(
            matches!(fence_env(&c, "TMUX_TMPDIR"), Some(Some(_))),
            "{args:?} 是裸 tmux，闸却放了过去"
        );
    }
}

/// `-L name` 被闸改了：交下去的 `TMUX_TMPDIR` 是闸在它的根底下建好的那个目录，`-L` 的 socket 落在那里面。
#[test]
fn a_tmux_named_by_dash_l_lands_in_the_fence_dir() {
    let base = test_home::scratch("fence-dash-l");
    let mut c = Command::new("true");
    tmux_fence::apply_under(
        &base,
        OsStr::new("tmux"),
        &[
            OsString::from("-L"),
            OsString::from("own"),
            OsString::from("ls"),
        ],
        &[],
        &mut c,
    );
    let dir = match fence_env(&c, "TMUX_TMPDIR") {
        Some(Some(v)) => std::path::PathBuf::from(v),
        other => panic!("-L own 没被闸改（TMUX_TMPDIR = {other:?}）"),
    };
    assert!(
        dir.starts_with(&base) && dir.is_dir(),
        "TMUX_TMPDIR {} 不是闸在 {} 底下建好的目录",
        dir.display(),
        base.display()
    );
    assert_eq!(
        fence_env(&c, "TMUX"),
        Some(None),
        "-L own 被改了却没摘 TMUX"
    );
}

/// 调用方自己交了 `TMUX_TMPDIR` ⇒ 闸不改：不另设、不摘 `TMUX`；经 `Child` 配出来的那一发交下去的是调用方那一份。
#[test]
fn the_tmux_fence_leaves_a_caller_given_tmux_tmpdir_alone() {
    let given = [(
        OsString::from("TMUX_TMPDIR"),
        Some(OsString::from("/x/caller")),
    )];
    let c = fenced(&["ls"], &given);
    assert_eq!(
        fence_env(&c, "TMUX_TMPDIR"),
        None,
        "调用方交了 TMUX_TMPDIR，闸却另设了一份"
    );
    assert_eq!(
        fence_env(&c, "TMUX"),
        None,
        "调用方交了 TMUX_TMPDIR，闸却碰了 TMUX"
    );
    let c = Child::new("tmux")
        .env("PATH", "/usr/bin:/bin")
        .env("TMUX_TMPDIR", "/x/caller")
        .arg("ls")
        .command();
    assert_eq!(
        fence_env(&c, "TMUX_TMPDIR"),
        Some(Some(OsString::from("/x/caller"))),
        "经 Child 起的 tmux 交下去的不是调用方那一份 TMUX_TMPDIR"
    );
}

/// 闸改的那一发起之前摘掉 `TMUX` · `TMUX_PANE`（`$TMUX` 压过 `TMUX_TMPDIR`）：真起一个子进程，它的环境里没有这两格、
/// `TMUX_TMPDIR` 是闸建好的那个目录。
#[cfg(unix)]
#[test]
fn a_fenced_tmux_starts_without_tmux_or_tmux_pane() {
    let base = test_home::scratch("fence-strip");
    let mut c = Command::new("env");
    c.env("TMUX", "/x/tmux-0/default,1,0")
        .env("TMUX_PANE", "%1");
    tmux_fence::apply_under(&base, OsStr::new("tmux"), &[], &[], &mut c);
    let out = c.output().expect("起 env");
    let seen = String::from_utf8_lossy(&out.stdout);
    let names: Vec<&str> = seen
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, _)| k))
        .collect();
    assert!(
        !names.contains(&"TMUX"),
        "闸放下去的子进程还看得见 TMUX：{seen}"
    );
    assert!(
        !names.contains(&"TMUX_PANE"),
        "闸放下去的子进程还看得见 TMUX_PANE：{seen}"
    );
    let dir = seen
        .lines()
        .find_map(|l| l.strip_prefix("TMUX_TMPDIR="))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| panic!("闸没交 TMUX_TMPDIR：{seen}"));
    assert!(
        dir.starts_with(&base) && dir.is_dir(),
        "TMUX_TMPDIR {} 不是闸在 {} 底下建好的目录",
        dir.display(),
        base.display()
    );
}

/// `budget_spent()`：没装答否；装了、用完答是；总期限还有剩而一发子进程自己过了它的期限答否（调用方凭它分这两种到点）。
#[cfg(unix)]
#[test]
fn budget_spent_tells_a_spent_command_budget_from_a_child_that_stuck_on_its_own() {
    std::thread::spawn(|| {
        assert!(!budget_spent(), "没装总期限却答用完了");
        {
            let _b = Budget::start(Deadline::millis(0));
            assert!(budget_spent(), "总期限是零却答没用完");
        }
        let _b = Budget::start(Deadline::secs(60));
        let r = Child::new("sh")
            .args(["-c", "sleep 5"])
            .run(Deadline::millis(100));
        assert!(
            matches!(r, Err(ChildFail::TimedOut { .. })),
            "该自己超时：{r:?}"
        );
        assert!(!budget_spent(), "总期限还剩着，一发自己卡住却答用完了");
    })
    .join()
    .expect("线程");
}
