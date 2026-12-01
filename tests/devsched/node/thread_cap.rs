//! 线程上限那一条单独一个测试二进制：它按「此刻账号线程数 ＋ 小余量」定线，
//! 跟别的测试同时跑，别人起停进程会让账号线程数在它跑的中途涨落、判不准；cargo 一个二进制跑完才起下一个。
#![allow(dead_code, unused_imports)]

include!("common.rs");

/// 作业贴着线的那一刻，以账号上限为软限起的进程（用户新开的 shell 就是这样）照样 fork 得出子进程。
#[test]
fn thread_cap_holds_a_forking_job_at_the_line_and_the_user_can_still_fork() {
    assert_line_tests_judgeable();
    let _one_at_a_time = line_test_lock();
    let r = TestRoot::new();
    let now = life_core::probe::account_threads().expect("读得到账号线程数");
    // 上限 ＝ 此刻账号线程数 ＋ 30（节点自己的几条线程也在里面），余量 5 ⇒ 线 ＝ 现数 ＋ 25
    let cap = now + 30;
    let line = cap - 5;
    let mut n = Node::start(
        &r.0,
        &[
            "--nproc-limit",
            &cap.to_string(),
            "--on",
            "threads>=nproc-5:refuse,threads>=nproc-5:shed",
        ],
    );
    n.hello();
    // 先用内建命令印出自己的软限；再在子 shell 里一直起 sleep，直到 fork 被拒（子 shell 跟着退）；
    // 起成了的记在 pids。子 shell 退了，主 shell 只用内建命令：写记号、原地空转攥着线（不再 fork）
    let pids = r.0.join("pids");
    let mark = r.0.join("at-line");
    // 探完测试写它：主 shell 不再攥着、退 2，垫片再试 fork 撞线 ⇒ 节点报线程上限
    let done = r.0.join("probed");
    n.job(
        1,
        &format!(
            r#"while read l; do case $l in "Max processes"*) echo "$l";; esac; done < /proc/$$/limits;
f='{}'; ( i=0; while [ $i -lt 300 ]; do sleep 30 & echo $! >> "$f"; i=$((i+1)); done; wait ); : > '{}'; while [ ! -e '{}' ]; do :; done; exit 2"#,
            pids.display(),
            mark.display(),
            done.display()
        ),
    );
    let t = Instant::now();
    let mut out = String::new();
    let mut probe: Option<(String, usize)> = None;
    let exit = loop {
        if probe.is_none() && mark.exists() {
            probe = Some((user_forks_under(cap), alive_of(&pids)));
            std::fs::write(&done, "").unwrap();
        }
        match n.recv(Duration::from_millis(5)) {
            Some(Frame::Exit(e)) if e.job == 1 => break e,
            Some(Frame::Out(o)) if o.job == 1 => out.push_str(&o.data),
            _ => {}
        }
        assert!(t.elapsed() < WALL_CEILING, "第 1 趟一直没被停");
    };
    let started = std::fs::read_to_string(&pids)
        .unwrap_or_default()
        .lines()
        .count();
    assert_job_hit_the_line(started, 300);
    let Some((said, alive)) = probe else {
        panic!("判不了：作业还没写记号就收了尾（{exit:?}；输出 {out}）");
    };
    assert!(
        alive > 0,
        "判不了：探的那一刻作业起的 sleep 已经没了，探的不是贴线那一刻"
    );
    assert!(
        said.contains("forked"),
        "作业贴着线（线 {line}、上限 {cap}）时，以上限为软限的进程 fork 不出子进程：{said}"
    );
    assert_eq!(exit.stop, StopReason::Threads, "该报线程上限：{exit:?}");
    // 这趟的软限 ＝ 线：内核照它拒这趟的 fork。命令没起来（垫片起它时就撞了线）⇒ 没有这一行
    if let Some(v) = out.lines().find_map(|l| l.strip_prefix("Max processes")) {
        let soft = v
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok());
        assert_eq!(soft, Some(line), "这趟的软限该是线（上限 − 余量）：{out}");
    }
}

/// 账号线程被作业之外的进程压过线（作业自己一条不涨，节点也不靠连接上的谁来叫）⇒ 节点自己把在跑的作业停掉、报线程上限。
#[test]
fn others_filling_the_account_make_the_node_stop_its_jobs_on_its_own() {
    assert_line_tests_judgeable();
    let _one_at_a_time = line_test_lock();
    let r = TestRoot::new();
    let now = life_core::probe::account_threads().expect("读得到账号线程数");
    // 线 ＝ 现数 ＋ 25；作业只占一条，压线的是测试自己在节点外面起的 40 个 sleep
    let cap = now + 30;
    let mut n = Node::start(
        &r.0,
        &[
            "--nproc-limit",
            &cap.to_string(),
            "--on",
            "threads>=nproc-5:refuse,threads>=nproc-5:shed",
        ],
    );
    n.hello();
    let started = r.0.join("started");
    n.job(1, &format!(": > '{}'; exec sleep 300", started.display()));
    // 等作业起来时读帧：定线之后同账号别的进程把线程推过了线，节点照设计当场拒这一趟（回线程上限的 Exit）——
    // 那不是节点错，是这一刻判不了；不读帧就只能空等到兜底再报「没起来」。
    // 作业起来之后、还没等到下面那一段之前就收的那一帧留着，交给下面那一段判。
    let t = Instant::now();
    let mut early = None;
    while !started.exists() {
        if let Some(Frame::Exit(e)) = n.recv(Duration::from_millis(5)) {
            if e.job == 1 {
                if started.exists() {
                    early = Some(e);
                    break;
                }
                assert!(
                    e.stop != StopReason::Threads,
                    "判不了：定线（上限 {cap}）之后账号线程涨过了线，节点起作业前就拒了这一趟：{e:?}"
                );
                panic!("作业没起来就收了尾：{e:?}");
            }
        }
        assert!(t.elapsed() < WALL_CEILING, "作业一直没起来");
    }
    struct Others(Vec<std::process::Child>);
    impl Drop for Others {
        fn drop(&mut self) {
            for c in &mut self.0 {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
    let _others = Others(
        (0..40)
            .map(|_| {
                Command::new("sleep")
                    .arg("300")
                    .spawn()
                    .expect("起得了节点外面的 sleep")
            })
            .collect(),
    );
    let exit = loop {
        if let Some(e) = early.take() {
            break e;
        }
        if let Some(Frame::Exit(e)) = n.recv(Duration::from_millis(100)) {
            if e.job == 1 {
                break e;
            }
        }
        assert!(
            t.elapsed() < WALL_CEILING,
            "账号被别的进程压过线，节点一直没停作业"
        );
    };
    assert_eq!(exit.stop, StopReason::Threads, "该报线程上限：{exit:?}");
}

/// 照用户的样子：以 `cap` 为 RLIMIT_NPROC 软限起一个 sh，让它先 fork 一个 `true` 再印一行；返回两路输出。
fn user_forks_under(cap: u64) -> String {
    use std::os::unix::process::CommandExt;
    let mut c = Command::new("sh");
    c.args(["-c", "/bin/true; echo forked"]);
    unsafe {
        c.pre_exec(move || {
            let mut rl = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            if libc::getrlimit(libc::RLIMIT_NPROC, &mut rl) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            rl.rlim_cur = if rl.rlim_max == libc::RLIM_INFINITY {
                cap
            } else {
                cap.min(rl.rlim_max)
            };
            if libc::setrlimit(libc::RLIMIT_NPROC, &rl) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    match c.output() {
        Ok(o) => format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(e) => format!("起不了探的 sh：{e}"),
    }
}

/// pids 里记的那几个此刻还活着几个。
fn alive_of(pids: &Path) -> usize {
    std::fs::read_to_string(pids)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse::<i32>().ok())
        .filter(|p| !gone(*p))
        .count()
}
