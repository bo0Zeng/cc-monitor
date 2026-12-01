//! 收场：节点照 `--on` 的触发收场；闲到点由「守着的那一个」在那台清（产物 · 整个根连内存盘目录），
//! 同根只一个守着的、有节点连着不清、不跟链接走出根。都在私有临时目录当根起节点二进制。

#![allow(dead_code)]

include!("common.rs");

/// 这个根的守着的那几个（`--watch --root <根>` 的进程号）。
fn watchers(root: &Path) -> Vec<i32> {
    let want = root.as_os_str().as_encoded_bytes().to_vec();
    procs::pids()
        .into_iter()
        .filter(|p| {
            let Ok(c) = std::fs::read(format!("/proc/{p}/cmdline")) else {
                return false;
            };
            let args: Vec<&[u8]> = c.split(|b| *b == 0).collect();
            args.contains(&&b"--watch"[..]) && args.contains(&want.as_slice())
        })
        .filter(|p| !gone(*p))
        .collect()
}

/// 等守着的那一个起来（经 ssh 起的进程一起来就起它）。
fn wait_watcher(root: &Path) -> i32 {
    let t = Instant::now();
    while t.elapsed() < WALL_CEILING {
        if let [p] = watchers(root).as_slice() {
            return *p;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("没等到守着的那一个：{:?}", watchers(root));
}

fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while t.elapsed() < WALL_CEILING {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("没等到：{what}");
}

/// 测完把守着的收掉（到点前就结束的那几条）。
struct KillWatchers(PathBuf);
impl Drop for KillWatchers {
    fn drop(&mut self) {
        for p in watchers(&self.0) {
            unsafe { libc::kill(p, libc::SIGKILL) };
        }
    }
}

/// 跑一趟带内存盘的作业、关连接、等节点退。
fn one_run(r: &TestRoot, on: &str) {
    let mut n = Node::start(&r.0, &["--on", on]);
    n.hello();
    let mut j = job_frame(1, "mkdir -p .build && echo x > .build/o");
    j.ramdisk = Some(devsched_wire::Ramdisk {
        dir: r.rd().to_string_lossy().into_owned(),
        max: 1024,
        builds: vec!["w/.build".into()],
    });
    n.conn.send(&Frame::Job(j.into())).unwrap();
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!((e.stop, e.code), (StopReason::Done, Some(0)));
    // 换掉连接 ⇒ 节点的标准输入关了
    n.conn = StreamConn::new(std::io::empty(), std::io::sink());
    assert!(n.wait_exit(WALL_CEILING).is_some(), "关了连接节点自己退");
}

#[test]
fn idle_wipe_clears_root_and_ramdisk_but_nothing_outside() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let outside = PathBuf::from(format!("{}-outside", r.0.display()));
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep"), "x").unwrap();
    std::os::unix::fs::symlink(&outside, r.0.join("projects/p/w/out")).unwrap();
    // 根外指进来的链接：清了根，链接本身（在根外）原样留着
    std::os::unix::fs::symlink(r.0.join("projects"), outside.join("in")).unwrap();
    one_run(&r, "idle>=1s:wipe");
    assert!(r.rd().join("p/w").exists(), "内存盘里放了那一份");
    let w = wait_watcher(&r.0);
    wait_until("根清空", || !r.0.exists());
    wait_until("内存盘目录清空", || !r.rd().exists());
    assert!(outside.join("keep").exists(), "根里指出去的链接不跟着删");
    assert!(
        std::fs::symlink_metadata(outside.join("in")).is_ok_and(|m| m.file_type().is_symlink()),
        "根外指进来的链接不动"
    );
    assert!(wait_gone(&[w], WALL_CEILING), "清完守着的自己退");
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn only_one_watcher_per_root() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    for _ in 0..3 {
        one_run(&r, "idle>=1h:wipe");
    }
    wait_watcher(&r.0);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(watchers(&r.0).len(), 1, "同一个根只一个守着的");
}

#[test]
fn connected_node_is_never_wiped_under() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    one_run(&r, "idle>=1s:wipe");
    let mut n = Node::start(&r.0, &["--on", "idle>=1s:wipe"]);
    n.hello();
    wait_watcher(&r.0);
    std::thread::sleep(Duration::from_secs(3));
    assert!(r.0.join("state").exists(), "有节点连着，到点也不清");
    n.job(2, "echo still-here");
    let (out, e) = n.collect(2, WALL_CEILING);
    assert_eq!((e.stop, out.trim()), (StopReason::Done, "still-here"));
    drop(n);
    wait_until("断了以后清空", || !r.0.exists());
}

#[test]
fn idle_clear_drops_builds_keeps_env_and_cache() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    std::fs::create_dir_all(r.0.join("env/x-0")).unwrap();
    std::fs::create_dir_all(r.0.join("cache/x")).unwrap();
    // 裸 git 仓的样子（顶层有 HEAD 与 objects/）：也是产物，一样清
    std::fs::create_dir_all(r.0.join("projects/p/_mirror.git/objects")).unwrap();
    std::fs::write(
        r.0.join("projects/p/_mirror.git/HEAD"),
        "ref: refs/heads/main\n",
    )
    .unwrap();
    one_run(&r, "idle>=0s:clear,idle>=1h:wipe");
    wait_until("树与内存盘那一份清掉", || {
        !r.0.join("projects/p/w").exists() && !r.rd().join("p/w").exists()
    });
    assert!(r.0.join("env/x-0").exists(), "环境留着");
    assert!(r.0.join("cache/x").exists(), "缓存留着");
    wait_until("裸仓也清", || {
        !r.0.join("projects/p/_mirror.git").exists()
    });
    assert!(r.0.join("state").exists(), "根留着");
    assert_eq!(watchers(&r.0).len(), 1, "清过产物接着守（等 wipe）");
}

#[test]
fn thread_trigger_at_exit_level_stops_jobs_and_exits() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &["--on", "threads>=1:exit,idle:off"]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(1, 1);
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(
        (e.stop, e.breach),
        (StopReason::Threads, Some(devsched_wire::Kind::Threads))
    );
    assert!(wait_gone(&kids, WALL_CEILING));
    assert!(
        n.wait_exit(WALL_CEILING).is_some(),
        "exit 那一级：节点自己退"
    );
    assert!(watchers(&r.0).is_empty(), "没写 idle ⇒ 不起守着的");
}

#[test]
fn mem_trigger_at_shed_level_stops_the_job() {
    let r = TestRoot::new();
    let mut n = Node::start(&r.0, &["--on", "mem<99999999:shed"]);
    n.hello();
    n.job(2, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(2, 1);
    let t = Instant::now();
    let (_, e) = n.collect(2, WALL_CEILING);
    assert!(t.elapsed() >= Duration::from_secs(1), "一次撞线不该就停");
    assert_eq!(
        (e.stop, e.breach),
        (StopReason::Breach, Some(devsched_wire::Kind::Mem))
    );
    assert!(wait_gone(&kids, WALL_CEILING));
}

#[test]
fn foreign_root_is_refused() {
    let r = TestRoot::new();
    std::fs::create_dir_all(r.0.join("Documents")).unwrap();
    let out = Command::new(BIN)
        .arg("--root")
        .arg(&r.0)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Documents"), "{err}");
    assert!(!r.0.join("state").exists(), "不是我们的根就一份都不写");
}

#[test]
fn bad_on_spec_is_refused_with_the_item() {
    let r = TestRoot::new();
    let out = Command::new(BIN)
        .args(["--root"])
        .arg(&r.0)
        .args(["--on", "mem<1:shed,cpu>2:exit"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("第 2 条"));
}

/// 拿着旧版守着的那一把锁（`state/watch.lock`，不带格式号）的文件：拿着它就当旁边有一个旧版守着的。
fn hold_old_watch_lock(r: &TestRoot) -> std::fs::File {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::PermissionsExt;
    let st = r.0.join("state");
    std::fs::create_dir_all(&st).unwrap();
    std::fs::set_permissions(&st, std::fs::Permissions::from_mode(0o700)).unwrap();
    let f = std::fs::File::create(st.join("watch.lock")).unwrap();
    assert_eq!(
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    f
}

/// 新旧混跑：旧版守着的拿着它那把锁（读不懂新的触发就会自己退），新版节点连一趟就关 ⇒ 新版守着的照样起来、到点清根。
#[test]
fn an_old_watcher_does_not_keep_ours_from_starting() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let _old = hold_old_watch_lock(&r);
    one_run(&r, "idle>=1s:wipe");
    wait_until("根清空", || !r.0.exists());
}

/// 清根不卸开机那一行：PATH 里放假 crontab（读写测试自己的一份表），装上之后闲到点 wipe ⇒ 根没了、表里那一行还在。
#[test]
fn wipe_keeps_the_boot_line() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let bin = r.aside();
    let table = bin.join("table");
    write_exe(
        &bin.join("crontab"),
        &format!(
            "#!/bin/sh\nT='{}'\nif [ \"$1\" = -l ]; then [ -f \"$T\" ] || {{ echo 'no crontab for u' >&2; exit 1; }}; cat \"$T\"; else cat > \"$T\"; fi\n",
            table.display()
        ),
    );
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // 先起一趟（建好根），闲到点之前装上开机那一行
    let mut n = Node::start_env(&r.0, &["--on", "idle>=3s:wipe"], &[("PATH", path.clone())]);
    n.hello();
    let out = Command::new(BIN)
        .args(["--boot", "on", "--root"])
        .arg(&r.0)
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(std::fs::read_to_string(&table)
        .unwrap()
        .contains("# devsched-boot"));
    n.conn = StreamConn::new(std::io::empty(), std::io::sink());
    assert!(n.wait_exit(WALL_CEILING).is_some());
    wait_until("根清空", || !r.0.exists());
    // 守着的那一个清完就退：等它退了再看表（确认它没去动那一行）
    wait_until("守着的退了", || watchers(&r.0).is_empty());
    assert!(
        std::fs::read_to_string(&table)
            .unwrap_or_default()
            .contains("# devsched-boot"),
        "开机那一行还在"
    );
}

/// 起一个带 `--on` 的节点、交一趟睡着的作业，返回节点与作业的进程号。
fn node_with_a_sleeping_job(r: &TestRoot, on: &str) -> (Node, Vec<i32>) {
    let mut n = Node::start(&r.0, &["--on", on]);
    n.hello();
    n.job(1, "sleep 300 & echo $!; wait");
    let kids = n.read_pids(1, 1);
    (n, kids)
}

/// 作业在跑时关连接 ⇒ 记断了（`state/lost`）。
#[test]
fn closing_with_jobs_running_counts_as_lost() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let (mut n, kids) = node_with_a_sleeping_job(&r, "lost>=1h:clear");
    n.conn = StreamConn::new(std::io::empty(), std::io::sink());
    assert!(n.wait_exit(WALL_CEILING).is_some());
    assert!(wait_gone(&kids, WALL_CEILING));
    assert!(r.0.join("state/lost").exists(), "断的时候上面还有作业");
}

/// 作业在跑时调度端先发 `cancel` 再关连接（Ctrl-C · `--cancel` · 调用方没了）⇒ 作业停了、不记断了。
#[test]
fn cancel_before_closing_is_not_lost() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let (mut n, kids) = node_with_a_sleeping_job(&r, "lost>=1h:clear");
    // 发完 cancel 紧接着关：节点读到结尾时作业还没收完（正是 Ctrl-C 之后调度进程退出的样子）
    n.conn.send(&Frame::Cancel).unwrap();
    n.conn = StreamConn::new(std::io::empty(), std::io::sink());
    assert!(n.wait_exit(WALL_CEILING).is_some());
    assert!(wait_gone(&kids, WALL_CEILING));
    assert!(!r.0.join("state/lost").exists(), "取消不是断了");
}

/// `cancel` ⇒ 这条连接上的作业照停作业停掉，退出帧是 stopped。
#[test]
fn cancel_stops_the_connections_jobs() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let (mut n, kids) = node_with_a_sleeping_job(&r, "lost>=1h:clear");
    n.conn.send(&Frame::Cancel).unwrap();
    let (_, e) = n.collect(1, WALL_CEILING);
    assert_eq!(e.stop, StopReason::Stopped);
    assert!(wait_gone(&kids, WALL_CEILING));
}

/// 作业在跑时节点收到 SIGTERM（logind 收会话 · pkill）⇒ 记断了。
#[test]
fn a_signal_with_jobs_running_counts_as_lost() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let (mut n, kids) = node_with_a_sleeping_job(&r, "lost>=1h:clear");
    unsafe { libc::kill(n.child.id() as i32, libc::SIGTERM) };
    assert!(n.wait_exit(WALL_CEILING).is_some());
    assert!(wait_gone(&kids, WALL_CEILING));
    assert!(r.0.join("state/lost").exists(), "收到信号时还有作业");
}

/// `kill -9` 节点（作业在跑）⇒ 作业组跟着节点没了（起法的父进程死亡信号）；守着的那一个见作业记录还在、又没有节点 ⇒ 记断了，`lost>=1s:clear` 到点清树。
/// 测试不替它杀作业。
#[test]
fn a_killed_node_counts_as_lost_for_the_watcher() {
    let r = TestRoot::new();
    let _k = KillWatchers(r.0.clone());
    let (mut n, kids) = node_with_a_sleeping_job(&r, "lost>=1s:clear");
    wait_watcher(&r.0);
    unsafe { libc::kill(n.child.id() as i32, libc::SIGKILL) };
    let _ = n.wait_exit(WALL_CEILING);
    wait_until("记断了", || r.0.join("state/lost").exists());
    let orphans_gone = wait_gone(&kids, WALL_CEILING);
    for p in &kids {
        unsafe { libc::kill(*p, libc::SIGKILL) };
    }
    assert!(orphans_gone, "不留孤儿作业");
    wait_until("断了到点清树", || !r.0.join("projects/p/w").exists());
}
