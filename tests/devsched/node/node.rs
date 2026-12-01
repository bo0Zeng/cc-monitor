//! 编译节点端到端：在私有临时目录（`/tmp/dn<4 位>`）当根起节点二进制，经标准输入 / 输出收发帧。
//! 作业都是 `sh -c 'sleep …'` 这类小东西；测完按 PID 收干净（节点 · 作业印出来的进程号）。

include!("common.rs");
#[test]
fn job_finds_programs_on_the_path_the_frame_puts_in_front() {
    let r = TestRoot::new();
    let bin = r.0.join("env/x-0/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let tool = bin.join("dsn-fake-tool");
    write_exe(&tool, "#!/bin/sh\necho fake-tool-ran\n");
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = job_frame(1, "dsn-fake-tool; echo \"$PATH\"");
    j.path = vec![bin.to_string_lossy().into_owned()];
    j.env.insert("PATH".into(), "/usr/bin:/bin".into());
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!(
        (e.stop, e.code),
        (StopReason::Done, Some(0)),
        "帧给的 PATH 段里的程序按名字找得到：{out}"
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        ["fake-tool-ran", &format!("{}:/usr/bin:/bin", bin.display())]
    );
}

#[test]
fn tree_less_job_runs_in_the_env_dir() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = job_frame(1, "pwd");
    j.tree = String::new();
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)), "{out}");
    assert_eq!(Path::new(out.trim()), r.0.join("env"));
}

#[test]
fn job_env_is_frame_env_plus_node_vars_only() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = job_frame(1, "echo ${DSN_NODE_ONLY-unset} ${FROM_FRAME-unset}");
    j.env.insert("FROM_FRAME".into(), "frame".into());
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Done);
    assert_eq!(out.trim(), "unset frame", "节点自己的环境不带给作业");
}

#[test]
fn job_output_exit_code_and_job_mark() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    let h = n.hello();
    assert_eq!(h.proto, devsched_wire::proto());
    assert_eq!(Path::new(&h.root), r.0.as_path());
    n.job(
        1,
        "echo hi; echo oops >&2; echo \"$TMPDIR\"; echo \"$DEVSCHED_JOB\"; exit 3",
    );
    let (out, e) = n.collect(1, WALL_CEILING);
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("hi"));
    let tmp = lines.next().unwrap();
    assert!(
        Path::new(tmp).starts_with(r.0.join("t")),
        "TMPDIR 在 <根>/t 下：{tmp}"
    );
    assert!(!Path::new(tmp).exists(), "收尾删掉这趟的临时目录");
    assert_eq!(
        lines.next().map(Path::new),
        Some(Path::new(tmp).join("job").as_path()),
        "作业的环境里有 DEVSCHED_JOB（这趟的记号）"
    );
    assert_eq!((e.code, e.stop), (Some(3), StopReason::Done));
    assert!(zombies_of(n.pid()).is_empty(), "节点名下不留僵尸");
}

#[test]
fn stop_frame_stops_whole_group() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(5, "sleep 300 & echo $!; sleep 300 & echo $!; wait");
    let kids = n.read_pids(5, 2);
    n.conn
        .send(&Frame::Stop(devsched_wire::Stop { job: 5 }))
        .unwrap();
    let (_, e) = n.collect(5, WALL_CEILING);
    assert_eq!((e.stop, e.code), (StopReason::Stopped, None));
    assert!(wait_gone(&kids, WALL_CEILING), "整组停掉");
    assert!(zombies_of(n.pid()).is_empty());
}

/// io 触发：节点报 io 压力、照 `--on io>=0:shed` 停（阈值 0 ⇒ 必撞）；资源事实里报 io。
#[test]
fn io_stop_line_breaches_and_facts_carry_io() {
    if std::fs::read_to_string("/proc/pressure/io").is_err() {
        return; // 这台内核没开 PSI：判不了
    }
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &["--on", "io>=0:shed"]);
    n.hello();
    match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => assert!(f.io.is_some(), "资源事实报 io 压力：{f:?}"),
        _ => unreachable!(),
    }
    n.job(2, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(2, 1);
    let (_, e) = n.collect(2, WALL_CEILING);
    assert_eq!(
        (e.stop, e.breach),
        (StopReason::Breach, Some(devsched_wire::Kind::Io))
    );
    assert!(wait_gone(&kids, WALL_CEILING));
}

#[test]
fn killing_the_node_takes_the_job_group_with_it() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; sleep 300 & echo $!; wait");
    let kids = n.read_pids(1, 2);
    unsafe { libc::kill(n.pid(), libc::SIGKILL) };
    assert!(n.wait_exit(WALL_CEILING).is_some());
    assert!(wait_gone(&kids, WALL_CEILING), "节点被杀，作业组跟着没");
}

#[test]
fn startup_clears_last_residue() {
    let r = TestRoot::new();
    // 上次留下的：一组还活着的进程（记录在这一版的 state/jobs-<构建>/）与 t/ 下的临时目录
    let jobs = r.0.join(format!("state/jobs-{}", build_of(Path::new(BIN))));
    std::fs::create_dir_all(&jobs).unwrap();
    std::fs::create_dir_all(r.0.join("t/zz99/deep")).unwrap();
    // 不是我们记着的（共用这个根的别的东西正在用）：不许删
    std::fs::create_dir_all(r.0.join("t/othr/in-use")).unwrap();
    let tag = r.0.join("t/zz99/job");
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg("sleep 300 & echo $!; wait")
        .env(devsched_wire::JOB_VAR, &tag)
        .stdout(Stdio::piped())
        .stdin(Stdio::null());
    unsafe {
        use std::os::unix::process::CommandExt;
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut leader = c.spawn().unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(leader.stdout.take().unwrap()),
        &mut line,
    )
    .unwrap();
    let sleeper: i32 = line.trim().parse().unwrap();
    let lp = leader.id() as i32;
    procs::write_record(&jobs, "zz99", lp, tag.as_os_str()).unwrap();

    let mut n = Node::start(&r.0, &[]);
    n.pids.extend([lp, sleeper]);
    n.hello();
    let cleared = wait_gone(&[lp, sleeper], WALL_CEILING);
    let _ = leader.kill();
    let _ = leader.wait();
    assert!(cleared, "上次的组该停掉");
    assert!(!r.0.join("t/zz99").exists(), "t/ 下上次的临时目录该删掉");
    assert!(
        r.0.join("t/othr/in-use").is_dir(),
        "没记录的不是我们的，不删"
    );
    assert_eq!(entries_of(&jobs).len(), 0);
}

#[test]
fn second_node_does_not_run_alongside_but_forwards() {
    let r = TestRoot::new();
    let mut a = Node::start(&r.0, &[]);
    a.hello();
    let mut b = Node::start(&r.0, &[]);
    let hb = b.hello();
    assert_eq!(Path::new(&hb.root), r.0.as_path());
    // 经 b 交的作业由 a 起：垫片（组长）的父进程是 a
    b.job(1, "echo $PPID; sleep 300 & echo $!; wait");
    let v = b.read_pids(1, 2);
    let shim = v[0];
    assert_eq!(
        procs::stat(shim).map(|s| s.ppid),
        Some(a.pid()),
        "作业该由主节点起"
    );
    // b 读到结尾 ⇒ 主节点停掉 b 那条连接上的作业，b 自己退出；a 照常
    drop(b.child.stdin.take());
    b.conn.close();
    assert!(b.wait_exit(WALL_CEILING).is_some(), "转发的那一个该退出");
    assert!(wait_gone(&v, WALL_CEILING));
    assert!(a.child.try_wait().unwrap().is_none(), "主节点照常活着");
}

#[test]
fn heartbeat_loss_stops_jobs_and_node_exits() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &["--heartbeat-timeout", "2"]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(1, 1);
    // 不发心跳
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Heartbeat);
    assert!(wait_gone(&kids, WALL_CEILING));
    assert!(n.wait_exit(WALL_CEILING).is_some(), "心跳断了节点自己退出");
    assert!(
        r.0.join("state/lost").exists(),
        "心跳断了 ⇒ 记下断了的那一刻"
    );
    // 又连上 ⇒ 断了的计时作废；没有作业时正常关的不记
    let mut again = Node::start(&r.0, &["--heartbeat-timeout", "100000"]);
    again.hello();
    assert!(!r.0.join("state/lost").exists(), "又连上了 ⇒ 删掉");
    again.conn.close();
    assert!(again.wait_exit(WALL_CEILING).is_some());
    assert!(!r.0.join("state/lost").exists(), "没有作业时正常关的不记");
}

#[test]
fn stdin_eof_stops_jobs_and_node_exits() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &["--heartbeat-timeout", "2"]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(1, 1);
    n.conn.close();
    assert!(wait_gone(&kids, WALL_CEILING), "标准输入到结尾 ⇒ 停作业");
    let st = n.wait_exit(WALL_CEILING);
    assert!(st.is_some(), "标准输入到结尾 ⇒ 节点退出");
}

#[test]
fn beat_is_answered_with_facts() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    n.conn.send(&Frame::Beat).unwrap();
    match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => {
            assert!(f.threads.is_some() && f.mem.is_some() && f.ours.is_some_and(|o| o >= 1));
        }
        _ => unreachable!(),
    }
}

/// 一份假服务：`<根>/env/s-0/bin/qsvc`（`body` 是它的 sh 正文），服务帧给它的 PATH 段 · `QSVC_DIR` · 套接字变量 `QSVC_SOCK`。
/// 名字都是这里现编的：节点不认它是什么。
fn fake_service(r: &Path, body: &str) -> (devsched_wire::Service, PathBuf) {
    let bin = r.join("env/s-0/bin");
    std::fs::create_dir_all(&bin).unwrap();
    write_exe(
        &bin.join("qsvc"),
        &format!("#!/bin/sh\nmkdir -p \"$QSVC_DIR\"\n{body}"),
    );
    let dir = r.join("cache/qsvc");
    (
        devsched_wire::Service {
            key: "q0".into(),
            cmd: "qsvc".into(),
            env: [("QSVC_DIR".to_string(), dir.to_string_lossy().into_owned())]
                .into_iter()
                .collect(),
            path: vec![bin.to_string_lossy().into_owned()],
            sock: Some("QSVC_SOCK".into()),
        },
        dir.join("fake"),
    )
}

fn job_with_service(id: u64, script: &str, s: &devsched_wire::Service) -> devsched_wire::Job {
    let mut j = job_frame(id, script);
    j.services = vec![s.clone()];
    j
}

#[test]
fn service_outlives_jobs_and_goes_with_the_node() {
    let r = TestRoot::new();
    // 假服务：记下自己的进程号与收到的套接字路径，一直睡
    let (svc, f) = fake_service(
        &r.0,
        "echo \"$$ $QSVC_SOCK\" > \"$QSVC_DIR/fake.tmp\"\nmv \"$QSVC_DIR/fake.tmp\" \"$QSVC_DIR/fake\"\nexec sleep 300\n",
    );
    let mut n = Node::start(&r.0, &["--heartbeat-timeout", "3"]);
    n.hello();
    let script = format!("f='{}'; i=0; while [ ! -s \"$f\" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; echo \"${{QSVC_SOCK-unset}} $(cat \"$f\" 2>/dev/null)\"", f.display());
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(1, &script, &svc))))
        .unwrap();
    let (out1, e1) = n.collect(1, WALL_CEILING);
    assert_eq!(e1.stop, StopReason::Done, "{out1}");
    let f1: Vec<&str> = out1.split_whitespace().collect();
    assert_eq!(f1.len(), 3, "作业看得到套接字路径、服务起过：{out1}");
    let server: i32 = f1[1].parse().unwrap();
    n.pids.push(server);
    assert_eq!(f1[0], f1[2], "作业拿到的套接字就是服务的：{out1}");
    // 不开 TCP 端口：是根的 state/jobs-<构建>/ 下的一条路径（根与 state/ 只给自己；新旧两份程序各一份）
    assert_eq!(
        Path::new(f1[0]).parent(),
        Some(
            r.0.join("state")
                .join(format!("jobs-{}", build_of(Path::new(BIN))))
                .as_path()
        ),
        "{out1}"
    );
    assert!(!gone(server), "第一趟收尾没把服务扫掉");
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(2, &script, &svc))))
        .unwrap();
    let (out2, e2) = n.collect(2, WALL_CEILING);
    assert_eq!(e2.stop, StopReason::Done, "{out2}");
    assert_eq!(out1, out2, "第二趟连的是同一个服务");
    // 不带服务的一趟：不设它的套接字变量
    n.job(3, "echo ${QSVC_SOCK-unset}");
    let (out3, _) = n.collect(3, WALL_CEILING);
    assert_eq!(out3.trim(), "unset");
    n.conn.close();
    assert!(
        n.wait_exit(WALL_CEILING).is_some(),
        "标准输入到结尾 ⇒ 节点退出"
    );
    assert!(wait_gone(&[server], WALL_CEILING), "节点退出 ⇒ 服务停掉");
}

/// 服务起不来（那条套接字路径上是个删不掉的非空目录）⇒ 带它的作业照跑，套接字变量照样设成那条只给自己的路径（不退回 TCP）。
#[test]
fn a_service_that_cannot_start_still_gets_its_socket_path() {
    let r = TestRoot::new();
    let (svc, _) = fake_service(&r.0, "exec sleep 300\n");
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let sock =
        r.0.join("state")
            .join(format!("jobs-{}", build_of(Path::new(BIN))))
            .join("svc-q0.sock");
    std::fs::create_dir_all(sock.join("x")).unwrap();
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(
            1,
            "echo ${QSVC_SOCK-unset}",
            &svc,
        ))))
        .unwrap();
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Done, "{out}");
    assert_eq!(Path::new(out.trim()), sock.as_path(), "{out}");
    // 服务确实没起来：没有它的记录（起成了才记）
    assert!(
        !sock.with_file_name("svc-q0").exists(),
        "服务该起不来，这一条才测得到起不来那一支"
    );
}

#[test]
fn command_killed_by_signal_exits_128_plus_signal() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "kill -SEGV $$");
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(
        (e.stop, e.code),
        (StopReason::Done, Some(139)),
        "跟本机一样折成 128 ＋ 信号"
    );
}

#[test]
fn service_is_under_the_thread_line_and_counted_as_ours() {
    let r = TestRoot::new();
    // 假服务：自己再起两个（像服务起的子进程），记下进程号
    let (svc, f) = fake_service(
        &r.0,
        "sleep 300 & a=$!\nsleep 300 & b=$!\necho \"$$ $a $b\" > \"$QSVC_DIR/fake.tmp\"\nmv \"$QSVC_DIR/fake.tmp\" \"$QSVC_DIR/fake\"\nwait\n",
    );
    let mut n = Node::start(
        &r.0,
        &[
            "--nproc-limit",
            "100000",
            "--on",
            "threads>=nproc-80:refuse",
        ],
    );
    n.hello();
    // hello 之后那一份 facts 收掉，下面等的才是 beat 的回话
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(1, "true", &svc))))
        .unwrap();
    let _ = n.collect(1, WALL_CEILING);
    let t = Instant::now();
    while !f.exists() && t.elapsed() < WALL_CEILING {
        std::thread::sleep(Duration::from_millis(50));
    }
    let pids: Vec<i32> = std::fs::read_to_string(&f)
        .unwrap_or_else(|e| {
            panic!(
                "节点没起假服务（{e}）；节点日志：\n{}",
                std::fs::read_to_string(r.0.join("log/node.log")).unwrap_or_default()
            )
        })
        .split_whitespace()
        .map(|x| x.parse().unwrap())
        .collect();
    n.pids.extend(&pids);
    let limits = std::fs::read_to_string(format!("/proc/{}/limits", pids[0])).unwrap();
    let soft: Option<u64> = limits
        .lines()
        .find(|l| l.starts_with("Max processes"))
        .and_then(|l| l.split_whitespace().nth(2))
        .and_then(|x| x.parse().ok());
    let line = life_core::probe::rlimit_nproc().unwrap().min(100000) - 80;
    assert_eq!(soft, Some(line), "服务的线程软限压在线上：{limits}");
    n.conn.send(&Frame::Beat).unwrap();
    let ours = match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => f.ours.unwrap_or(0),
        _ => unreachable!(),
    };
    let me = procs::stat(n.pid()).map(|s| s.threads).unwrap_or(1);
    assert!(
        ours >= me + 3,
        "服务那一组（它自己 ＋ 两个）算进我们的：ours = {ours}，节点自己 {me}"
    );
}

#[test]
fn node_exits_right_after_stdin_closes_when_idle() {
    let r = TestRoot::new();
    // 心跳时限给得比兜底期限还长：节点要是等心跳时限才退，就过了兜底期限、判红
    let mut n = Node::start(&r.0, &["--heartbeat-timeout", "100000"]);
    n.hello();
    n.job(1, "true");
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Done);
    n.conn.close();
    // 没连接没作业就当场退，ssh 跟着收，不用调度端去杀
    assert!(
        n.wait_exit(WALL_CEILING).is_some(),
        "关了输入没当场退（在等心跳时限）"
    );
}

#[test]
fn mem_breach_takes_the_service_down_and_next_job_gets_a_new_one() {
    let r = TestRoot::new();
    let (svc, f) = fake_service(
        &r.0,
        "echo \"$$\" > \"$QSVC_DIR/fake.tmp\"\nmv \"$QSVC_DIR/fake.tmp\" \"$QSVC_DIR/fake\"\nexec sleep 300\n",
    );
    let mut n = Node::start(&r.0, &["--on", "mem<99999999:shed"]);
    n.hello();
    let read_pid = |f: &Path| -> i32 {
        let t = Instant::now();
        while t.elapsed() < WALL_CEILING {
            if let Ok(s) = std::fs::read_to_string(f) {
                if let Ok(p) = s.trim().parse() {
                    return p;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("假服务没起来");
    };
    // 一趟带服务；节点带必撞的内存触发
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(1, "sleep 30", &svc))))
        .unwrap();
    let first = read_pid(&f);
    n.pids.push(first);
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Breach, "{e:?}");
    assert!(
        wait_gone(&[first], WALL_CEILING),
        "撞内存停线 ⇒ 服务那一组一起停"
    );
    let _ = std::fs::remove_file(&f);
    // 去掉内存触发（后来的连接带了新的主机表就是这样）：等节点读到再交下一趟
    std::fs::write(
        r.0.join(format!("state/on-{}", devsched_node::root::ON_FORMAT)),
        "",
    )
    .unwrap();
    let t = Instant::now();
    while !std::fs::read_to_string(r.0.join("log/node.log"))
        .unwrap_or_default()
        .contains("终止条件已更新为")
    {
        assert!(t.elapsed() < WALL_CEILING, "节点没读到新的触发");
        std::thread::sleep(Duration::from_millis(50));
    }
    n.conn
        .send(&Frame::Job(Box::new(job_with_service(
            2,
            "echo ${QSVC_SOCK-unset}",
            &svc,
        ))))
        .unwrap();
    let (out, e2) = n.collect(2, WALL_CEILING);
    assert_eq!(e2.stop, StopReason::Done);
    assert_ne!(out.trim(), "unset", "下一趟又有服务可连");
    let second = read_pid(&f);
    n.pids.push(second);
    assert_ne!(first, second, "是新起的一份");
}

#[test]
fn second_node_started_as_first_is_leaving_still_gets_served() {
    let r = TestRoot::new();
    for i in 0..10 {
        let mut a = Node::start(&r.0, &[]);
        a.hello();
        // 主节点关了输入、正要退的同时，第二趟的节点起来
        a.conn.close();
        let mut b = Node::start(&r.0, &[]);
        b.hello();
        b.job(1, "echo hi");
        let (out, e) = b.collect(1, WALL_CEILING);
        assert_eq!((e.stop, out.trim()), (StopReason::Done, "hi"), "第 {i} 次");
        b.conn.close();
        assert!(a.wait_exit(WALL_CEILING).is_some());
        assert!(b.wait_exit(WALL_CEILING).is_some());
    }
}

#[test]
fn two_protocol_versions_do_not_share_a_lock_or_socket() {
    let r = TestRoot::new();
    // 另一版节点在同一个根上攥着它自己的锁与套接字：这一版照样当主节点
    std::fs::create_dir_all(r.0.join("state")).unwrap();
    let other = std::fs::File::create(r.0.join("state/node-0000000000000000.lock")).unwrap();
    assert_eq!(
        unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&other), libc::LOCK_EX) },
        0
    );
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "echo hi");
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!((e.stop, out.trim()), (StopReason::Done, "hi"));
    // 套接字 · 作业记录带构建（`<协议指纹>-<程序摘要>`）
    let b = build_of(Path::new(BIN));
    assert!(
        r.0.join(format!("state/n-{b}.sock")).exists(),
        "套接字带构建"
    );
    assert!(
        r.0.join(format!("state/jobs-{b}")).is_dir(),
        "作业记录带构建"
    );
}

/// 一份节点程序的构建：`<协议指纹>-<程序文件整份摘要前 8 位>`（判据在这里另算一遍）。
fn build_of(exe: &Path) -> String {
    let d = devsched_wire::digest(&std::fs::read(exe).unwrap());
    format!("{}-{}", devsched_wire::proto(), &d[..8])
}

/// 同协议指纹、程序不一样（尾巴多一个字节）的两份：各当各的主节点，作业各由各的起。
#[test]
fn two_builds_of_one_protocol_do_not_share_a_main() {
    let r = TestRoot::new();
    let other = r.aside().join("devsched-node-other");
    let mut bytes = std::fs::read(BIN).unwrap();
    bytes.push(0);
    std::fs::write(&other, bytes).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_ne!(build_of(Path::new(BIN)), build_of(&other));
    let mut a = Node::start(&r.0, &[]);
    a.hello();
    a.job(1, "echo $PPID; sleep 300 & echo $!; wait");
    let va = a.read_pids(1, 2);
    let mut child = Command::new(&other)
        .arg("--root")
        .arg(&r.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let w = child.stdin.take().unwrap();
    let rd = child.stdout.take().unwrap();
    let mut b = Node {
        child,
        conn: StreamConn::new(rd, w),
        pids: Vec::new(),
    };
    b.hello();
    b.job(1, "echo $PPID; sleep 300 & echo $!; wait");
    let vb = b.read_pids(1, 2);
    assert_eq!(procs::stat(va[0]).map(|s| s.ppid), Some(a.pid()));
    assert_eq!(
        procs::stat(vb[0]).map(|s| s.ppid),
        Some(b.pid()),
        "另一构建自己当主节点，不转发给前一份"
    );
}

/// 一条连接的对端不读（转发进程的标准输出没人读）：只断那一条；主节点照常给别的连接回心跳，过了心跳时限停那一条上的作业。
#[test]
fn a_connection_that_does_not_read_stalls_only_itself() {
    let r = TestRoot::new();
    let mut a = Node::start(&r.0, &["--heartbeat-timeout", "8"]);
    a.hello();
    a.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    let mut b = Command::new(BIN)
        .arg("--root")
        .arg(&r.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut to_b = b.stdin.take().unwrap();
    let _not_read = b.stdout.take().unwrap();
    let pidfile = r.aside().join("pid");
    let script = format!(
        "echo $$ > {}; exec yes 0123456789abcdefghijklmnopqrstuvwxyz",
        pidfile.display()
    );
    devsched_wire::write_frame(&mut to_b, &Frame::Job(Box::new(job_frame(1, &script)))).unwrap();
    // 等的时候 a 照发心跳（机器忙时也不让 a 自己超时）
    let conn = &mut a.conn;
    assert!(wait_until(|| {
        let _ = conn.send(&Frame::Beat);
        std::fs::read_to_string(&pidfile).is_ok_and(|s| s.ends_with('\n'))
    }));
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    a.pids.push(pid);
    // 输出把转发那一头堵满，再叫主节点往那条连接回一帧
    for _ in 0..3 {
        a.conn.send(&Frame::Beat).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    devsched_wire::write_frame(&mut to_b, &Frame::Beat).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    // 先收掉 a 上此前的回话，再发这一回：回得来 ⇒ 主节点没被 b 那条卡住
    while a.recv(Duration::from_millis(200)).is_some() {}
    a.conn.send(&Frame::Beat).unwrap();
    a.until(Duration::from_secs(10), |f| matches!(f, Frame::Facts(_)));
    // 写不动过了心跳时限 ⇒ 那一条上的作业停掉；a 这条照常
    let mut stopped = false;
    for _ in 0..40 {
        a.conn.send(&Frame::Beat).unwrap();
        if wait_gone(&[pid], Duration::from_secs(1)) {
            stopped = true;
            break;
        }
    }
    assert!(stopped, "写不动的那条连接上的作业该停");
    assert!(a.child.try_wait().unwrap().is_none(), "主节点照常活着");
    a.until(Duration::from_secs(3), |f| matches!(f, Frame::Facts(_)));
    let _ = b.kill();
    let _ = b.wait();
}

/// 假换身前缀：记下自己拿到的参数（一趟一行），跳过自己的参数、清空环境再 exec 后面那条命令（头一个绝对路径起；
/// 同 sudo 那样进来时环境被重置）。`fail` ⇒ 说一句、退 1，不起后面那条。
fn fake_wrap(dir: &Path, fail: bool) -> (PathBuf, PathBuf) {
    std::fs::create_dir_all(dir).unwrap();
    let log = dir.join("wrap.log");
    let s = dir.join("wrapper");
    let body = if fail {
        "echo 'wrapper: a password is required' >&2\nexit 1\n".to_string()
    } else {
        "while [ $# -gt 0 ] && [ \"${1#/}\" = \"$1\" ]; do shift; done\nexec env -i HOME=/nonexistent \"$@\"\n"
            .to_string()
    };
    write_exe(
        &s,
        &format!("#!/bin/sh\necho \"$*\" >> '{}'\n{body}", log.display()),
    );
    (log, s)
}

#[test]
fn wrap_main_node_starts_itself_behind_the_prefix_and_forwarders_do_not() {
    let r = TestRoot::new();
    let side = TestRoot::new();
    let (log, wrapper) = fake_wrap(&side.0, false);
    let marker = side.0.join("only-on-ssh-path");
    std::fs::create_dir_all(&marker).unwrap();
    let path = format!(
        "{}:{}",
        marker.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let env = [("PATH", path.clone())];
    let w = format!("{},-n", wrapper.display());
    let mut a = Node::start_env(&r.0, &["--wrap", &w], &env);
    a.hello();
    a.job(1, "echo \"$PATH\"");
    let (out, e) = a.collect(1, WALL_CEILING);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)));
    assert!(
        out.trim().ends_with(&path),
        "前缀清了环境，换身后那一份照 ssh 那一头的环境给作业 PATH：{out}"
    );
    let exe = std::fs::canonicalize(BIN).unwrap();
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("-n {} --root {} --in-wrap\n", exe.display(), r.0.display()),
        "前缀后面是去掉 --wrap 的原参数，再加 --in-wrap（换身之后不再起守着的）"
    );
    // 主节点还在 ⇒ 第二个只当转发，不再起前缀
    let mut b = Node::start_env(&r.0, &["--wrap", &w], &env);
    b.hello();
    b.job(2, "echo ran-b");
    let (out, e) = b.collect(2, WALL_CEILING);
    assert_eq!(
        (e.stop, e.code, out.trim()),
        (StopReason::Done, Some(0), "ran-b")
    );
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().lines().count(),
        1,
        "转发不另起前缀"
    );
}

/// 前缀起不来（退 1、说一句）⇒ 节点替它发一帧 error：哪一步 · 退几 · 那一句；不退回到前缀外面跑。
#[test]
fn a_wrap_that_cannot_start_says_step_code_and_words() {
    let r = TestRoot::new();
    let side = TestRoot::new();
    let (_, wrapper) = fake_wrap(&side.0, true);
    let w = wrapper.display().to_string();
    let mut a = Node::start(&r.0, &["--wrap", &w]);
    let f = a.until(WALL_CEILING, |f| {
        matches!(f, Frame::Error(_) | Frame::Hello(_))
    });
    let Frame::Error(e) = f else {
        panic!("前缀起不来却来了 hello：{f:?}");
    };
    assert!(
        e.msg.contains("切换运行身份失败")
            && e.msg.contains(&w)
            && e.msg.contains("退出码 1")
            && e.msg.contains("a password is required"),
        "{}",
        e.msg
    );
    assert_eq!(a.child.wait().unwrap().code(), Some(2));
}

/// 收尾帧带实测的整组线程峰值（看门 2 秒一回量）：作业起 4 个 sleep 挂过两回看门 ⇒ 峰值至少 5（shell ＋ 4 个）。
#[test]
fn the_exit_frame_carries_the_peak_threads_of_the_job() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "for i in 1 2 3 4; do sleep 5 & done; wait");
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)));
    assert!(e.threads.is_some_and(|t| t >= 5), "{:?}", e.threads);
}

#[test]
fn clean_removes_the_tree_but_not_while_a_job_runs_in_it() {
    let r = TestRoot::new();
    let tree = r.0.join("projects/p/w");
    std::fs::write(tree.join("a.rs"), "x").unwrap();
    std::fs::create_dir_all(tree.join(".build/debug")).unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    n.read_pids(1, 1);
    let clean = Frame::Clean(devsched_wire::Clean {
        project: "p".into(),
        tree: "w".into(),
    });
    n.conn.send(&clean).unwrap();
    match n.until(WALL_CEILING, |f| matches!(f, Frame::Error(_))) {
        Frame::Error(e) => assert!(e.msg.contains("有作业正在运行"), "{}", e.msg),
        _ => unreachable!(),
    }
    assert!(tree.join("a.rs").exists(), "有作业在那棵树里跑 ⇒ 不删");
    n.conn
        .send(&Frame::Stop(devsched_wire::Stop { job: 1 }))
        .unwrap();
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Stopped);
    n.conn.send(&clean).unwrap();
    // 帧照收到的先后处理：清理之后那一下心跳回了 facts ⇒ 清理已经做完
    n.conn.send(&Frame::Beat).unwrap();
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    assert!(!tree.exists(), "工作树连树里的产物目录一起删掉");
}

/// clean 当场只改名（另起线程删；删得慢不慢这里判不出）：回心跳那一下树已经不在原处，改了名的那份随后删光；
/// 上回没删完留下的 `.del-*`，节点起来就删。
#[test]
fn clean_moves_the_tree_aside_at_once_and_leaves_no_trash() {
    let r = TestRoot::new();
    let proj = r.0.join("projects/p");
    std::fs::create_dir_all(proj.join(".del-x.1/deep")).unwrap();
    for i in 0..200 {
        std::fs::write(proj.join(format!("w/f{i}")), "x").unwrap();
    }
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    // hello 之后节点先发一次 facts：收掉它，下面等到的 facts 才是 beat 的回话（帧照先后处理，那时 clean 已做完）
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    n.conn
        .send(&Frame::Clean(devsched_wire::Clean {
            project: "p".into(),
            tree: "w".into(),
        }))
        .unwrap();
    n.conn.send(&Frame::Beat).unwrap();
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    assert!(!proj.join("w").exists(), "回心跳时树已不在原处");
    let t = Instant::now();
    let trash = || {
        entries_of(&proj)
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".del-")
            })
            .count()
    };
    while trash() > 0 && t.elapsed() < WALL_CEILING {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(trash(), 0, "改了名的与上回留下的 .del-* 都删光");
}

#[test]
fn clean_sees_a_running_job_when_the_root_is_given_through_a_link() {
    let r = TestRoot::new();
    let real = r.aside().join("real");
    std::fs::create_dir_all(real.join("projects/p/w")).unwrap();
    std::fs::write(real.join("projects/p/w/a.rs"), "x").unwrap();
    let link = r.aside().join("ln");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let mut n = Node::start(&link, &[]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    n.read_pids(1, 1);
    n.conn
        .send(&Frame::Clean(devsched_wire::Clean {
            project: "p".into(),
            tree: "w".into(),
        }))
        .unwrap();
    n.conn.send(&Frame::Beat).unwrap();
    let mut refused = false;
    // 帧照收到的先后处理：清理的错误（有的话）先到，心跳回的 facts 后到
    while let Frame::Error(e) = n.until(WALL_CEILING, |f| {
        matches!(f, Frame::Error(_) | Frame::Facts(_))
    }) {
        refused |= e.msg.contains("有作业正在运行");
    }
    assert!(
        refused && real.join("projects/p/w/a.rs").exists(),
        "根经链接给：作业在树里跑着 ⇒ clean 回错误、不删"
    );
}

/// 作业帧的 nice：这个账号调得了就照帧设，调不了（往高优先级调要提权）作业照常跑、照原样。
/// 「照帧设」那一半要往下还有余地：本进程已在 19（编译机上的作业都是 nice 19）时只判得了「调不了照常跑」那一半。
#[test]
fn job_frame_nice_is_set_where_the_account_may_and_a_refused_one_still_runs() {
    // SAFETY：只读本进程的优先级。
    let cur = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    // 往高调（cur − 1）这个账号调不调得了：照 coreutils `nice -n -1` 自己试出来的为准（调不了它照原样跑、印原值）
    let o = Command::new("nice")
        .args(["-n", "-1", "nice"])
        .stderr(Stdio::null())
        .output()
        .unwrap();
    let higher: i32 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap();
    let mut cases = vec![(cur - 1, higher)];
    if cur < 19 {
        cases.push((cur + 1, cur + 1));
    }
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    for (i, (want, got)) in cases.into_iter().enumerate() {
        let id = i as u64 + 1;
        let mut j = job_frame(id, "nice");
        j.nice = Some(want);
        n.conn.send(&Frame::Job(j.into())).unwrap();
        let (out, e) = n.collect(id, WALL_CEILING);
        assert_eq!(
            (e.stop, e.code, out.trim()),
            (StopReason::Done, Some(0), got.to_string().as_str()),
            "此刻 nice {cur}、帧里要 {want}"
        );
    }
    n.job(9, "nice");
    let (out, _) = n.collect(9, WALL_CEILING);
    assert_eq!(out.trim(), cur.to_string(), "帧里没带 nice ⇒ 照节点自己的");
}

#[test]
fn forwarder_exits_when_the_main_node_goes() {
    // 心跳时限拉到测不着：b 退出只能是因为主节点没了，不是自己当了主节点、等心跳超时退的
    let hb = ["--heartbeat-timeout", "100000"];
    let r = TestRoot::new();
    let mut a = Node::start(&r.0, &hb);
    a.hello();
    let mut b = Node::start(&r.0, &hb);
    b.hello();
    b.job(1, "echo $PPID; sleep 300 & echo $!; wait");
    let v = b.read_pids(1, 2);
    assert_eq!(
        procs::stat(v[0]).map(|s| s.ppid),
        Some(a.pid()),
        "b 是转发：作业由 a 起"
    );
    unsafe { libc::kill(a.pid(), libc::SIGKILL) };
    assert!(a.wait_exit(WALL_CEILING).is_some());
    assert!(
        b.wait_exit(WALL_CEILING).is_some(),
        "主节点没了 ⇒ 转发的那一个也退出，不挂着"
    );
    assert!(
        wait_gone(&v, WALL_CEILING),
        "主节点没了 ⇒ 它起的作业组跟着没"
    );
}

#[test]
fn tmp_path_too_long_refuses_the_job_with_its_stop() {
    let r = TestRoot::new();
    // 根 ≥ 21 字节 ⇒ `<根>/t/xxxx` 再接 80 字节到 108；套接字 `<根>/state/n.sock` 仍在 108 以内
    let root = r.0.join("a".repeat(24));
    std::fs::create_dir_all(root.join("projects/p/w")).unwrap();
    let mut n = Node::start(&root, &[]);
    n.hello();
    n.job(1, "echo should-not-run");
    let (out, e) = n.collect(1, WALL_CEILING);
    assert_eq!(
        (e.stop, e.code, out.as_str()),
        (StopReason::TmpPath, None, ""),
        "临时目录路径超长 ⇒ 不起、停因照实"
    );
}

#[test]
fn two_jobs_on_one_connection_run_at_the_same_time() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    // 各自留一个记号、等对面的记号：一趟跑完另一趟才起 ⇒ 等不到、退 1
    let d = r.0.join("meet");
    std::fs::create_dir_all(&d).unwrap();
    let meet = |me: &str, other: &str| {
        format!(
            "touch '{d}/{me}'; i=0; while [ ! -e '{d}/{other}' ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done; [ -e '{d}/{other}' ]",
            d = d.display()
        )
    };
    n.job(1, &meet("a", "b"));
    n.job(2, &meet("b", "a"));
    let mut codes = BTreeMap::new();
    let t = Instant::now();
    while codes.len() < 2 && t.elapsed() < WALL_CEILING {
        if let Some(Frame::Exit(e)) = n.recv(Duration::from_millis(200)) {
            codes.insert(e.job, (e.stop, e.code));
        }
    }
    let done = (StopReason::Done, Some(0));
    assert_eq!(
        codes,
        BTreeMap::from([(1, done), (2, done)]),
        "同一条连接上两趟同时跑"
    );
}

fn clean_cache(n: &mut Node, name: &str) {
    n.conn
        .send(&Frame::CleanCache(devsched_wire::CleanCache {
            name: name.into(),
        }))
        .unwrap();
}

/// 发 clean_cache 再发心跳：帧照先后处理，回心跳的 facts 之前到的错误帧就是 clean_cache 的回话。
fn clean_cache_answer(n: &mut Node, name: &str) -> Option<String> {
    clean_cache(n, name);
    n.conn.send(&Frame::Beat).unwrap();
    let mut err = None;
    let t = Instant::now();
    while t.elapsed() < WALL_CEILING {
        match n.recv(Duration::from_millis(200)) {
            Some(Frame::Error(e)) => err = Some(e.msg),
            Some(Frame::Facts(_)) => return err,
            _ => {}
        }
    }
    panic!("等不到心跳的回话");
}

/// 一项缓存有作业或服务的变量指着（连指着它底下的）⇒ 不删、回错误；名字不是一段目录名 ⇒ 回错误、什么都不动；
/// 没人用 ⇒ 当场改名移开、随后删光；上回留下的 `cache/.del-*` 节点起来就删。
#[test]
fn clean_cache_spares_what_a_job_or_service_uses_and_drops_the_rest() {
    let r = TestRoot::new();
    let cache = r.0.join("cache");
    std::fs::create_dir_all(cache.join(".del-old.1.1/deep")).unwrap();
    for d in ["x", "x/sub", "y", "z"] {
        std::fs::create_dir_all(cache.join(d)).unwrap();
        std::fs::write(cache.join(d).join("f"), "x").unwrap();
    }
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    // hello 之后节点先发一次 facts：收掉它，下面等到的 facts 才是心跳的回话
    n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_)));
    for bad in ["a/b", "..", ".", ""] {
        assert!(
            clean_cache_answer(&mut n, bad).is_some(),
            "名字「{bad}」该拒"
        );
    }
    // 作业的变量指着 x 底下；服务的变量指着 y
    let mut j = job_frame(1, "sleep 300 & echo $!; wait");
    j.env.insert(
        "X_HOME".into(),
        cache.join("x/sub").to_string_lossy().into_owned(),
    );
    let svc = devsched_wire::Service {
        key: "y0".into(),
        cmd: "exec sleep 300".into(),
        env: [(
            "Y_DIR".to_string(),
            cache.join("y").to_string_lossy().into_owned(),
        )]
        .into_iter()
        .collect(),
        path: vec![],
        sock: None,
    };
    j.services = vec![svc];
    n.conn.send(&Frame::Job(j.into())).unwrap();
    n.read_pids(1, 1);
    for busy in ["x", "y"] {
        let e = clean_cache_answer(&mut n, busy);
        assert!(
            e.as_deref().is_some_and(|m| m.contains("在用")),
            "{busy}：{e:?}"
        );
        assert!(cache.join(busy).join("f").exists(), "{busy} 在用 ⇒ 不删");
    }
    assert_eq!(clean_cache_answer(&mut n, "z"), None);
    assert!(!cache.join("z").exists(), "回心跳时 z 已不在原处");
    n.conn
        .send(&Frame::Stop(devsched_wire::Stop { job: 1 }))
        .unwrap();
    n.collect(1, WALL_CEILING);
    assert_eq!(clean_cache_answer(&mut n, "x"), None, "作业停了 ⇒ x 能删");
    assert!(!cache.join("x").exists());
    let t = Instant::now();
    let trash = || {
        entries_of(&cache)
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".del-")
            })
            .count()
    };
    while trash() > 0 && t.elapsed() < WALL_CEILING {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(trash(), 0, "改了名的与上回留下的 .del-* 都删光");
}

fn fetched(n: &mut Node, id: u64) -> Option<String> {
    match n.until(
        WALL_CEILING,
        |f| matches!(f, Frame::Fetched(x) if x.id == id),
    ) {
        Frame::Fetched(f) => f.error,
        _ => unreachable!(),
    }
}

/// fetch：节点自己下 · 核 · 解，不起外部程序（PATH 只指一个空目录：没有 curl · tar · unzip）；下不成回整句原因。
#[test]
fn fetch_downloads_and_unpacks_with_no_programs_on_the_path() {
    use devsched_fetch::fixtures::{self, Item, Server};
    use std::os::unix::fs::PermissionsExt;
    let r = TestRoot::new();
    let empty = r.aside().join("emptybin");
    std::fs::create_dir_all(&empty).unwrap();
    let zip = fixtures::zip(&[Item::File("top/bin/z", 0o755, b"#!/bin/sh\necho z\n")]);
    let tgz = fixtures::tar_gz(&[Item::File("t-1/lib/t", 0o644, b"t\n")]);
    let srv = Server::start(&[("z.zip", zip.clone()), ("t.tar.gz", tgz.clone())]);
    let mut n = Node::start_env(&r.0, &[], &[("PATH", empty.display().to_string())]);
    n.hello();
    let a = |p: &str, body: &[u8]| devsched_wire::Archive {
        url: srv.url(p),
        sha256: fixtures::sha256(body),
        strip: 1,
    };
    n.conn
        .send(&Frame::Fetch(devsched_wire::Fetch {
            id: 3,
            dir: "zt-0123456789ab".into(),
            archives: vec![a("z.zip", &zip), a("t.tar.gz", &tgz)],
            feed: false,
        }))
        .unwrap();
    assert_eq!(fetched(&mut n, 3), None);
    let d = r.0.join("env/zt-0123456789ab");
    let z = d.join("bin/z");
    assert_eq!(std::fs::read(&z).unwrap(), b"#!/bin/sh\necho z\n");
    assert_eq!(
        std::fs::metadata(&z).unwrap().permissions().mode() & 0o777,
        0o755,
        "可执行位在"
    );
    assert_eq!(std::fs::read(d.join("lib/t")).unwrap(), b"t\n");
    // 下不成：错误是带 url 与原因的整句，目录不留
    let gone = srv.url("nope.tar.gz");
    n.conn
        .send(&Frame::Fetch(devsched_wire::Fetch {
            id: 4,
            dir: "gone-0123456789ab".into(),
            archives: vec![devsched_wire::Archive {
                url: gone.clone(),
                sha256: "0".repeat(64),
                strip: 0,
            }],
            feed: false,
        }))
        .unwrap();
    let e = fetched(&mut n, 4).expect("下不成要回原因");
    assert!(e.contains(&gone) && e.contains("404"), "{e}");
    assert!(!r.0.join("env/gone-0123456789ab").exists());
}

/// fetch 带 feed：字节由调度端经这条连接一截一截送来，节点照自己下的同一条路核 · 解 · `.conda` 换前缀
///（前缀是这一项在那台的目录）；送的那头说送不成 ⇒ 回带那一句的原因，目录不留。
#[test]
fn fed_bytes_are_verified_unpacked_and_relocated_on_the_node() {
    use devsched_fetch::fixtures::{self, Item};
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let tgz = fixtures::tar_gz(&[Item::File("t-1/bin/t", 0o755, b"#!/bin/sh\necho t\n")]);
    let ph = format!("/build/_h_env{}", "_placehold".repeat(10));
    let conf = format!("prefix={ph}/lib\n");
    let hp = format!("{ph} text etc/c.conf\n");
    let conda = fixtures::conda(
        "c-1",
        &[Item::File("etc/c.conf", 0o644, conf.as_bytes())],
        &[Item::File("info/has_prefix", 0o644, hp.as_bytes())],
    );
    let arch = |url: &str, body: &[u8], strip: u32| devsched_wire::Archive {
        url: url.into(),
        sha256: fixtures::sha256(body),
        strip,
    };
    n.conn
        .send(&Frame::Fetch(devsched_wire::Fetch {
            id: 7,
            dir: "fed-0123456789ab".into(),
            archives: vec![
                arch("https://unreachable.invalid/t.tar.gz", &tgz, 1),
                arch("https://unreachable.invalid/c-1.conda", &conda, 0),
            ],
            feed: true,
        }))
        .unwrap();
    for body in [&tgz, &conda] {
        let chunks: Vec<&[u8]> = body.chunks(100).collect();
        for (i, c) in chunks.iter().enumerate() {
            n.conn
                .send(&Frame::Feed(devsched_wire::Feed {
                    id: 7,
                    data: devsched_wire::b64_encode(c),
                    end: (i + 1 == chunks.len()).then(String::new),
                }))
                .unwrap();
        }
    }
    assert_eq!(fetched(&mut n, 7), None);
    let d = r.0.join("env/fed-0123456789ab");
    assert_eq!(
        std::fs::read(d.join("bin/t")).unwrap(),
        b"#!/bin/sh\necho t\n"
    );
    assert_eq!(
        std::fs::read_to_string(d.join("etc/c.conf")).unwrap(),
        format!("prefix={}/lib\n", d.display()),
        "换前缀在节点上做，换成这一项的目录"
    );
    // 送的那头送不成：回带那一句的原因，目录不留
    n.conn
        .send(&Frame::Fetch(devsched_wire::Fetch {
            id: 8,
            dir: "bad-0123456789ab".into(),
            archives: vec![arch("https://unreachable.invalid/t.tar.gz", &tgz, 1)],
            feed: true,
        }))
        .unwrap();
    n.conn
        .send(&Frame::Feed(devsched_wire::Feed {
            id: 8,
            data: devsched_wire::b64_encode(&tgz[..10]),
            end: Some("本机也下不来（假的）".into()),
        }))
        .unwrap();
    let e = fetched(&mut n, 8).expect("要回原因");
    assert!(e.contains("本机也下不来（假的）"), "{e}");
    assert!(!r.0.join("env/bad-0123456789ab").exists());
}

#[test]
fn fetch_refuses_a_dir_that_is_not_one_segment() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    for (id, dir) in [(1u64, "../x"), (2, ".."), (3, "a/b"), (4, "")] {
        n.conn
            .send(&Frame::Fetch(devsched_wire::Fetch {
                id,
                dir: dir.into(),
                archives: vec![devsched_wire::Archive {
                    url: "file:///nonexistent.tar.gz".into(),
                    sha256: "0".repeat(64),
                    strip: 0,
                }],
                feed: false,
            }))
            .unwrap();
        let e = fetched(&mut n, id).expect("要回原因");
        assert!(e.contains("目录名"), "{dir}：{e}");
    }
    assert!(!r.0.join("x").exists());
}

/// 一趟带内存盘的作业（树 `w` 里的 `.build`）。
fn ramdisk_job(id: u64, rd: &Path, max_mib: u64, script: &str) -> devsched_wire::Job {
    let mut j = job_frame(id, script);
    j.ramdisk = Some(devsched_wire::Ramdisk {
        dir: rd.to_string_lossy().into_owned(),
        max: max_mib,
        builds: vec!["w/.build".into()],
    });
    j
}

/// 收这一趟的两路输出直到退出帧：(标准输出, 标准错误, 退出帧)。
fn collect_both(n: &mut Node, id: u64) -> (String, String, devsched_wire::Exit) {
    let (mut out, mut err) = (String::new(), String::new());
    let t = Instant::now();
    while t.elapsed() < WALL_CEILING {
        match n.recv(Duration::from_millis(200)) {
            Some(Frame::Out(o)) if o.job == id => match o.stream {
                devsched_wire::Stream::Stdout => out.push_str(&o.data),
                devsched_wire::Stream::Stderr => err.push_str(&o.data),
            },
            Some(Frame::Exit(e)) if e.job == id => return (out, err, e),
            _ => {}
        }
    }
    panic!("第 {id} 趟没收尾：{out}{err}");
}

fn wait_until(mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < WALL_CEILING {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// 主机表写了 ramdisk：产物落在内存盘目录下，树里的产物目录是指过去的链接，盘上原来的那份删掉；
/// 资源事实报内存盘里我们占了多少；删树连内存盘那份一起删。
#[test]
fn build_dir_goes_to_the_ramdisk_and_leaves_with_the_tree() {
    let r = TestRoot::new();
    let rd = r.rd();
    let tree = r.0.join("projects/p/w");
    std::fs::create_dir_all(tree.join(".build/old")).unwrap();
    std::fs::write(tree.join(".build/old/f"), "盘上旧的").unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            1,
            &rd,
            1024,
            "mkdir -p .build/x && echo hi > .build/x/f && test -L .build && echo LINK",
        ))))
        .unwrap();
    let (out, err, e) = collect_both(&mut n, 1);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)), "{out}{err}");
    assert_eq!(out.trim(), "LINK", "树里的产物目录是链接：{err}");
    assert_eq!(
        std::fs::read_to_string(rd.join("p/w/.build/x/f")).unwrap(),
        "hi\n",
        "产物落在内存盘里"
    );
    assert!(!rd.join("p/w/.build/old").exists(), "盘上旧的不搬进内存盘");
    assert!(err.is_empty(), "放得下不说话：{err}");
    // 资源事实报占用（量在另一条线程上，量完就有）
    assert!(
        wait_until(|| ramdisk_used(&mut n).is_some()),
        "资源事实没报内存盘占用"
    );
    // 第二趟：链接在、内存盘那份在 ⇒ 照用
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            2,
            &rd,
            1024,
            "cat .build/x/f",
        ))))
        .unwrap();
    let (out, _, _) = collect_both(&mut n, 2);
    assert_eq!(out, "hi\n");
    // 删树 ⇒ 内存盘那份也没了
    n.conn
        .send(&Frame::Clean(devsched_wire::Clean {
            project: "p".into(),
            tree: "w".into(),
        }))
        .unwrap();
    assert!(
        wait_until(|| !rd.join("p/w").exists()),
        "删树连内存盘那份一起删"
    );
    assert!(wait_until(|| !tree.exists()));
}

/// 内存盘里我们的东西合计已到上限 ⇒ 这一趟落盘（悬空的链接换回真目录）、标准错误先说一句；不报错。
#[test]
fn full_ramdisk_falls_back_to_disk_and_says_so() {
    let r = TestRoot::new();
    let rd = r.rd();
    std::fs::create_dir_all(rd.join("p/other")).unwrap();
    mark_ours(&rd, &r.0);
    std::fs::write(rd.join("p/other/big"), vec![1u8; 2 << 20]).unwrap();
    // 那份是一棵还在的树的（起来时不当没人记着的清掉），目录记在用过的里（起来就量）
    std::fs::create_dir_all(r.0.join("projects/p/other")).unwrap();
    std::fs::create_dir_all(r.0.join("state")).unwrap();
    std::fs::write(r.0.join("state/ramdisk"), format!("{}\n", rd.display())).unwrap();
    let tree = r.0.join("projects/p/w");
    // 上回的链接还在、内存盘那份没了（重启过）
    std::os::unix::fs::symlink(rd.join("p/w/.build"), tree.join(".build")).unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    // 量在另一条线程上：等资源事实报出量完的数再起作业
    assert!(
        wait_until(|| ramdisk_used(&mut n).is_some_and(|m| m >= 2)),
        "起来以后没量出内存盘占用"
    );
    // 占着内存盘的那份有作业在用（收不掉），合计仍到上限
    let mut busy = ramdisk_job(9, &rd, 1, "echo up; sleep 30");
    busy.tree = "other".into();
    busy.ramdisk.as_mut().unwrap().builds = vec!["other/.build".into()];
    n.conn.send(&Frame::Job(Box::new(busy))).unwrap();
    n.until(
        WALL_CEILING,
        |f| matches!(f, Frame::Out(o) if o.data.contains("up")),
    );
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            1,
            &rd,
            1,
            "mkdir -p .build && echo hi > .build/f && test ! -L .build && echo DISK",
        ))))
        .unwrap();
    let (out, err, e) = collect_both(&mut n, 1);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)), "{out}{err}");
    assert_eq!(out.trim(), "DISK");
    assert!(
        err.starts_with("[devsched 途中] 内存盘") && err.contains("本次作业改用磁盘"),
        "{err}"
    );
    assert!(tree.join(".build/f").is_file());
    assert!(!rd.join("p/w").exists());
    assert!(rd.join("p/other/big").exists(), "在用的那份不删");
    n.conn
        .send(&Frame::Stop(devsched_wire::Stop { job: 9 }))
        .unwrap();
}

/// 节点起来时清掉内存盘里没有树记着的（树已不在的），树还在的留着。
#[test]
fn node_start_clears_ramdisk_copies_whose_tree_is_gone() {
    let r = TestRoot::new();
    let rd = r.rd();
    for d in ["p/gone/.build", "p/w/.build"] {
        std::fs::create_dir_all(rd.join(d)).unwrap();
        std::fs::write(rd.join(d).join("f"), "x").unwrap();
    }
    mark_ours(&rd, &r.0);
    // 一个没有我们标记的目录（主机表误写成共用目录的样子）：一份都不动
    let shared = r.aside().join("shared");
    std::fs::create_dir_all(shared.join("someone/else")).unwrap();
    std::fs::create_dir_all(r.0.join("state")).unwrap();
    std::fs::write(
        r.0.join("state/ramdisk"),
        format!("{}\n{}\n", rd.display(), shared.display()),
    )
    .unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    assert!(wait_until(|| !rd.join("p/gone").exists()), "没人记着的清掉");
    assert!(rd.join("p/w/.build/f").exists(), "树还在的留着");
    assert!(shared.join("someone/else").exists(), "没有标记的目录不清");
}

/// `state/ramdisk` 不只增：起来清过以后，一份树都不剩的目录（主机表换了 · 去掉了那台的 ramdisk）与不再是我们的目录
/// （标记没了 · 别人的）从记录里去掉；还有树的留着。
#[test]
fn ramdisk_record_forgets_dirs_left_with_no_tree() {
    let r = TestRoot::new();
    let old = r.aside().join("old");
    std::fs::create_dir_all(old.join("p/gone/.build")).unwrap();
    std::fs::write(old.join("p/gone/.build/f"), "x").unwrap();
    mark_ours(&old, &r.0);
    let live = r.aside().join("live");
    std::fs::create_dir_all(live.join("p/w/.build")).unwrap();
    mark_ours(&live, &r.0);
    let shared = r.aside().join("shared");
    std::fs::create_dir_all(shared.join("someone/else")).unwrap();
    std::fs::create_dir_all(r.0.join("state")).unwrap();
    let record = r.0.join("state/ramdisk");
    std::fs::write(
        &record,
        format!(
            "{}\n{}\n{}\n",
            old.display(),
            live.display(),
            shared.display()
        ),
    )
    .unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let want = format!("{}\n", live.display());
    assert!(
        wait_until(|| std::fs::read_to_string(&record).unwrap_or_default() == want),
        "记录该只剩还有树的那个：{:?}",
        std::fs::read_to_string(&record)
    );
    assert!(shared.join("someone/else").exists(), "别人的目录不动");
}

/// 敲一次心跳，回的资源事实里报的内存盘占用（MiB）。
fn ramdisk_used(n: &mut Node) -> Option<u64> {
    n.conn.send(&Frame::Beat).unwrap();
    match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => f.ramdisk_used,
        _ => unreachable!(),
    }
}

/// 内存盘目录认作我们的：里面 `.devsched-root` 写着这个根。
fn mark_ours(rd: &Path, root: &Path) {
    std::fs::create_dir_all(rd).unwrap();
    std::fs::write(rd.join(".devsched-root"), root.display().to_string()).unwrap();
}

/// 主机表的目录不是空的、又没有我们的标记（如 `/dev/shm`）：不放内存盘、照旧落盘，别人的东西不动。
#[test]
fn unmarked_shared_dir_is_not_used() {
    let r = TestRoot::new();
    let shared = r.aside().join("shared");
    std::fs::create_dir_all(shared.join("someone")).unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            1,
            &shared,
            1024,
            "mkdir -p .build && test ! -L .build && echo DISK",
        ))))
        .unwrap();
    let (out, err, _) = collect_both(&mut n, 1);
    assert_eq!(out.trim(), "DISK", "{err}");
    assert!(!shared.join(".devsched-root").exists());
    assert!(!shared.join("p").exists());
}

/// 树里那个路径是别人的链接（不指向我们的内存盘目录）：不动它。
#[test]
fn foreign_link_is_left_alone() {
    let r = TestRoot::new();
    let rd = r.rd();
    let elsewhere = r.aside().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let tree = r.0.join("projects/p/w");
    std::os::unix::fs::symlink(&elsewhere, tree.join(".build")).unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(1, &rd, 1024, "true"))))
        .unwrap();
    let _ = collect_both(&mut n, 1);
    assert_eq!(std::fs::read_link(tree.join(".build")).unwrap(), elsewhere);
}

/// 产物目录的上层是别人的链接（指到别处）：顺着它下去的东西一样不动。
#[test]
fn foreign_link_above_the_build_dir_is_left_alone() {
    let r = TestRoot::new();
    let rd = r.rd();
    let elsewhere = r.aside().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join(".build")).unwrap();
    std::fs::write(elsewhere.join(".build/keep"), "别人的").unwrap();
    let tree = r.0.join("projects/p/w");
    std::os::unix::fs::symlink(&elsewhere, tree.join("sub")).unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = ramdisk_job(1, &rd, 1024, "true");
    j.ramdisk.as_mut().unwrap().builds = vec!["w/sub/.build".into()];
    n.conn.send(&Frame::Job(Box::new(j))).unwrap();
    let _ = collect_both(&mut n, 1);
    assert_eq!(
        std::fs::read_to_string(elsewhere.join(".build/keep")).unwrap(),
        "别人的"
    );
    assert!(!std::fs::symlink_metadata(elsewhere.join(".build"))
        .unwrap()
        .file_type()
        .is_symlink());
}

/// 按上限收掉的那份在树里留下悬空链接：下一趟只点名别的产物目录，没点名的那个工具照常建得出。
#[test]
fn a_trimmed_copy_leaves_no_dangling_link_for_the_next_job() {
    let r = TestRoot::new();
    let rd = r.rd();
    std::fs::create_dir_all(r.0.join("projects/p/w")).unwrap();
    let job = |id: u64, build: &str, script: &str| {
        let mut j = job_frame(id, script);
        j.ramdisk = Some(devsched_wire::Ramdisk {
            dir: rd.to_string_lossy().into_owned(),
            max: 1,
            builds: vec![format!("w/{build}")],
        });
        j
    };
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.conn
        .send(&Frame::Job(Box::new(job(
            1,
            ".build/shell",
            "head -c 2097152 /dev/zero > .build/shell/f && test -L .build/shell && echo LINK",
        ))))
        .unwrap();
    let (out, err, _) = collect_both(&mut n, 1);
    assert_eq!(out.trim(), "LINK", "头一趟放上内存盘：{err}");
    assert!(
        wait_until(|| !rd.join("p/w").exists()),
        "超了上限，收尾量完该收掉这一份"
    );
    // 目标还在的我们的链接不动
    std::fs::create_dir_all(rd.join("p/keep")).unwrap();
    std::os::unix::fs::symlink(rd.join("p/keep"), r.0.join("projects/p/w/.build/keep")).unwrap();
    // 下一趟只点名别的产物目录
    n.conn
        .send(&Frame::Job(Box::new(job(
            2,
            ".build/other",
            "mkdir -p .build/shell/x && test -L .build/keep && echo OK",
        ))))
        .unwrap();
    let (out, err, _) = collect_both(&mut n, 2);
    assert_eq!(out.trim(), "OK", "没点名的产物目录照常建得出：{err}");
    // 再造一个悬空的（指向内存盘里没有的一份），下一趟帧里不带内存盘
    std::os::unix::fs::symlink(rd.join("p/w/.build/x"), r.0.join("projects/p/w/.build/x")).unwrap();
    n.conn
        .send(&Frame::Job(Box::new(job_frame(
            3,
            "mkdir -p .build/x/y && echo OK",
        ))))
        .unwrap();
    let (out, err, _) = collect_both(&mut n, 3);
    assert_eq!(out.trim(), "OK", "不带内存盘的一趟也不撞悬空链接：{err}");
}

/// 工具把产物目录 clean 掉了（链接没了）：下一趟又链回内存盘，不从此落盘。
#[test]
fn cleaned_away_link_is_relinked() {
    let r = TestRoot::new();
    let rd = r.rd();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    for (id, script) in [
        (
            1,
            "mkdir -p .build && echo a > .build/f && rm -rf .build && echo gone",
        ),
        (2, "test -L .build && echo LINK"),
    ] {
        n.conn
            .send(&Frame::Job(Box::new(ramdisk_job(id, &rd, 1024, script))))
            .unwrap();
        let (out, err, _) = collect_both(&mut n, id);
        if id == 2 {
            assert_eq!(out.trim(), "LINK", "{err}");
        }
    }
    // 链接被删、工具又建了真目录：内存盘那份当丢了，下一趟照样链上
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            3,
            &rd,
            1024,
            "rm .build && mkdir .build && echo real > .build/f",
        ))))
        .unwrap();
    let _ = collect_both(&mut n, 3);
    n.conn
        .send(&Frame::Job(Box::new(ramdisk_job(
            4,
            &rd,
            1024,
            "test -L .build && echo LINK",
        ))))
        .unwrap();
    let (out, err, _) = collect_both(&mut n, 4);
    assert_eq!(out.trim(), "LINK", "{err}");
}

/// 产物目录只一段、又不是 `target-*`（整棵树）：拒，树不动。
#[test]
fn whole_tree_as_build_dir_is_refused() {
    let r = TestRoot::new();
    let rd = r.rd();
    let tree = r.0.join("projects/p/w");
    std::fs::write(tree.join("src.txt"), "源码").unwrap();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = ramdisk_job(1, &rd, 1024, "cat src.txt");
    j.ramdisk.as_mut().unwrap().builds = vec!["w".into()];
    n.conn.send(&Frame::Job(Box::new(j))).unwrap();
    let (out, _, _) = collect_both(&mut n, 1);
    assert_eq!(out, "源码");
    assert!(!std::fs::symlink_metadata(&tree)
        .unwrap()
        .file_type()
        .is_symlink());
}

/// 没写 ramdisk ⇒ 跟现在一样：产物在树里的真目录。
#[test]
fn no_ramdisk_keeps_build_dir_in_the_tree() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    n.job(1, "mkdir -p .build && test ! -L .build && echo REAL");
    let (out, _) = n.collect(1, WALL_CEILING);
    assert_eq!(out.trim(), "REAL");
}

/// 内存盘里放三份（`p/a` 最旧 · `p/b` · `p/c` 最新，各约 0.94M），三棵树都在盘上（起来不当没人记着的清）。
/// `state/ramdisk` 记着这个目录与它的上限（MiB；None ⇒ 上限未知，只写目录）。
fn three_copies(r: &TestRoot, max_mib: Option<u64>) -> PathBuf {
    let rd = r.rd();
    mark_ours(&rd, &r.0);
    let now = std::time::SystemTime::now();
    for (i, t) in ["a", "b", "c"].iter().enumerate() {
        let copy = rd.join("p").join(t);
        std::fs::create_dir_all(copy.join(".build")).unwrap();
        std::fs::write(copy.join(".build/f"), vec![1u8; 960 << 10]).unwrap();
        std::fs::create_dir_all(r.0.join("projects/p").join(t)).unwrap();
        let at = now - Duration::from_secs(3600 * (3 - i as u64));
        std::fs::File::open(&copy)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
    std::fs::create_dir_all(r.0.join("state")).unwrap();
    let line = match max_mib {
        Some(m) => format!("{}\t{m}\n", rd.display()),
        None => format!("{}\n", rd.display()),
    };
    std::fs::write(r.0.join("state/ramdisk"), line).unwrap();
    rd
}

/// 上限说到做到：节点起来量完，合计超了记着的上限 ⇒ 从最久没用的那份删起、删到线下，新的留着。
#[test]
fn ramdisk_over_its_limit_drops_the_least_recently_used_copy_on_start() {
    let r = TestRoot::new();
    let rd = three_copies(&r, Some(2));
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    assert!(
        wait_until(|| !rd.join("p/a").exists()),
        "最久没用的那份该删掉"
    );
    assert!(
        rd.join("p/b/.build/f").exists() && rd.join("p/c/.build/f").exists(),
        "删到线下就停"
    );
    assert!(
        wait_until(|| ramdisk_used(&mut n).is_some_and(|m| m <= 2)),
        "资源事实报的合计在线下"
    );
    let f = beat_facts(&mut n);
    assert_eq!(f.ramdisk_max, Some(2), "报记着的上限");
    let p = f.projects.iter().find(|u| u.name == "p").expect("项目 p");
    assert!(p.ramdisk_used.is_some_and(|m| m <= 2), "{f:?}");
}

/// 每趟放上去之前也收：最久没用的那份有作业在用 ⇒ 跳过它、删下一份。
#[test]
fn ramdisk_trim_before_placing_skips_copies_in_use() {
    let r = TestRoot::new();
    let rd = three_copies(&r, None);
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    assert!(
        wait_until(|| ramdisk_used(&mut n).is_some_and(|m| m >= 2)),
        "起来没量"
    );
    // 上限未知 ⇒ 起来不收
    assert!(rd.join("p/a").exists());
    let mut j = ramdisk_job(1, &rd, 2, "echo up; sleep 30");
    j.tree = "a".into();
    j.ramdisk.as_mut().unwrap().builds = vec!["a/.build".into()];
    n.conn.send(&Frame::Job(Box::new(j))).unwrap();
    n.until(
        WALL_CEILING,
        |f| matches!(f, Frame::Out(o) if o.data.contains("up")),
    );
    assert!(rd.join("p/a/.build/f").exists(), "在用的那份不删");
    assert!(!rd.join("p/b").exists(), "跳过在用的，删下一份最久没用的");
    assert!(rd.join("p/c/.build/f").exists());
    n.conn
        .send(&Frame::Stop(devsched_wire::Stop { job: 1 }))
        .unwrap();
}

/// 敲一次心跳，回的资源事实。
fn beat_facts(n: &mut Node) -> devsched_wire::Facts {
    n.conn.send(&Frame::Beat).unwrap();
    match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => *f,
        _ => unreachable!(),
    }
}

/// 资源事实报根与各项目的占用（量在另一条线程上，量完就有）；量的记进 `state/usage`，节点重起后头一帧就报它。
#[test]
fn facts_report_root_and_project_usage_and_keep_it_across_restarts() {
    let r = TestRoot::new();
    for (p, mib) in [("p/w", 1usize), ("q/t", 2)] {
        let d = r.0.join("projects").join(p);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("big"), vec![1u8; mib << 20]).unwrap();
    }
    let used = |f: &devsched_wire::Facts, name: &str| {
        f.projects
            .iter()
            .find(|u| u.name == name)
            .and_then(|u| u.disk_used)
    };
    {
        let mut n = Node::start(&r.0, &[]);
        n.hello();
        assert!(
            wait_until(|| {
                let f = beat_facts(&mut n);
                used(&f, "p").is_some() && used(&f, "q").is_some()
            }),
            "资源事实没报各项目占用"
        );
        let f = beat_facts(&mut n);
        assert!((1..=2).contains(&used(&f, "p").unwrap()), "{f:?}");
        assert!((2..=3).contains(&used(&f, "q").unwrap()), "{f:?}");
        assert!(f.root_used.is_some_and(|u| u >= 3), "{f:?}");
        assert!(f.usage_s.is_some());
    }
    assert!(r.0.join("state/usage").is_file(), "量的记进 state/usage");
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let f = match n.until(WALL_CEILING, |f| matches!(f, Frame::Facts(_))) {
        Frame::Facts(f) => *f,
        _ => unreachable!(),
    };
    assert!(used(&f, "q").is_some(), "重起后头一帧就报上回量的：{f:?}");
}

const PAR_PROBE: &str = "echo ${DEVSCHED_CPUS-unset} $(nproc)";

#[test]
fn thread_room_caps_parallelism() {
    let cores = std::thread::available_parallelism().unwrap().get();
    assert!(cores > 1, "判不了：这台只有一个核，压不压 nproc 都是 1");
    let r = TestRoot::new();
    // 不写线程触发 ⇒ 线就是账号上限；压到 1 ⇒ 额度 0
    let mut n = Node::start(&r.0, &["--nproc-limit", "1"]);
    n.hello();
    let mut j = job_frame(1, PAR_PROBE);
    j.env.insert("DEVSCHED_CPUS".into(), "6".into());
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, err, e) = collect_both(&mut n, 1);
    assert_eq!(
        (e.stop, e.code),
        (StopReason::Done, Some(0)),
        "额度只够一路也照跑：{out}{err}"
    );
    assert_eq!(
        out.trim(),
        "1 1",
        "并行数照额度压到一路（DEVSCHED_CPUS · CPU 亲和）"
    );
    assert!(
        err.contains("[devsched 途中] 线程余量 0：本次作业并行数降为 1"),
        "标准错误说一声：{err}"
    );
}

#[test]
fn roomy_account_leaves_the_job_alone() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &[]);
    n.hello();
    let mut j = job_frame(1, PAR_PROBE);
    j.env.insert("DEVSCHED_CPUS".into(), "6".into());
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, err, e) = collect_both(&mut n, 1);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)), "{out}{err}");
    let mine = std::process::Command::new("nproc").output().unwrap();
    let mine = String::from_utf8_lossy(&mine.stdout).trim().to_string();
    let limit = life_core::probe::rlimit_nproc().unwrap_or(u64::MAX);
    let cores = std::thread::available_parallelism().unwrap().get() as u64;
    let now = life_core::probe::account_threads();
    assert!(
        limit == u64::MAX
            || now.is_some_and(|t| limit.saturating_sub(t) >= 2 * cores * (cores + 8)),
        "判不了：账号线程上限 {limit}、此刻 {now:?}，撑不满可用核数 {cores}"
    );
    assert_eq!(
        out.trim(),
        format!("6 {mine}"),
        "额度够 ⇒ DEVSCHED_CPUS 与亲和原样"
    );
    assert!(!err.contains("线程额度"), "{err}");
}

#[test]
fn a_thread_line_above_the_account_limit_does_not_lift_the_cap() {
    let cores = std::thread::available_parallelism().unwrap().get();
    assert!(cores > 1, "判不了：这台只有一个核，压不压 nproc 都是 1");
    let r = TestRoot::new();
    // 线程触发写成比账号上限（压到 1）高得多的绝对数：额度照低的那条算，仍是 0
    let mut n = Node::start(
        &r.0,
        &["--nproc-limit", "1", "--on", "threads>=1000000:refuse"],
    );
    n.hello();
    let mut j = job_frame(1, PAR_PROBE);
    j.env.insert("DEVSCHED_CPUS".into(), "6".into());
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (out, err, e) = collect_both(&mut n, 1);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)), "{out}{err}");
    assert_eq!(out.trim(), "1 1", "线与账号上限取小：{err}");
}
