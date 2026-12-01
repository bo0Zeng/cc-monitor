//! 端到端：那台闲到点被「守着的那一个」清了根，下一趟调度照常送树 · 跑成；调度端记着的那台的根换了号。
//!
//! 「那台」是本机一个沙箱根目录：连接器直接起节点二进制，带主机表合好的 `--on`（同真的 ssh 那一条），送源码照送出清单本地拷。

use devsched_sched::config::{Config, Host};
use devsched_sched::dispatch::{Connector, Sched, SyncError, Syncer, Timing, STUCK_AFTER};
use devsched_sched::plan::{make_plan, Plan, Vars};
use devsched_sched::queue::State;
use devsched_sched::rewrite::Rewriter;
use devsched_wire::conn::{ChildConn, Conn};
use devsched_wire::WALL_CEILING;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NODE: &str = env!("CARGO_BIN_EXE_devsched-node-e2e");

/// 沙箱目录（`/tmp` 下、路径短：节点核临时目录 ＋ socket 后缀 < 108 字节）。
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        let p = PathBuf::from(format!("/tmp/dsi{:x}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        // 只给自己：节点根在它底下，组可写的上级查根不过（umask 002）
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        for p in watchers(&self.0.join("r")) {
            unsafe { libc::kill(p, libc::SIGKILL) };
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 这个根的守着的那几个（`--watch --root <根>`）。
fn watchers(root: &Path) -> Vec<i32> {
    let want = root.as_os_str().as_encoded_bytes().to_vec();
    devsched_node::procs::pids()
        .into_iter()
        .filter(|p| {
            std::fs::read(format!("/proc/{p}/cmdline")).is_ok_and(|c| {
                let args: Vec<&[u8]> = c.split(|b| *b == 0).collect();
                args.contains(&&b"--watch"[..]) && args.contains(&want.as_slice())
            })
        })
        .collect()
}

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Buf {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
    }
}

/// 起节点二进制，带主机表合好的收场触发。
struct OnNode;

impl Connector for OnNode {
    fn open(&self, host: &Host) -> io::Result<Box<dyn Conn>> {
        let argv = vec![
            NODE.to_string(),
            "--root".into(),
            host.base().unwrap().to_string(),
            "--on".into(),
            life_core::render(&host.on()),
            "--heartbeat-timeout".into(),
            "5".into(),
        ];
        Ok(Box::new(ChildConn::spawn(&argv)?))
    }
}

/// 照送出清单本地拷到那台的树目录（那台的树没了就整棵重送）。
struct CopySync;

impl Syncer for CopySync {
    fn sync(&self, _host: &Host, plan: &Plan, rw: &Rewriter) -> Result<(), SyncError> {
        let ex = devsched_policy::ExcludeList::parse("");
        let list = devsched_policy::send_list(&plan.root, &ex)
            .map_err(|e| SyncError::Local(e.to_string()))?;
        let dest = PathBuf::from(rw.remote_tree(plan));
        for rel in list {
            let to = dest.join(&rel);
            std::fs::create_dir_all(to.parent().unwrap())
                .map_err(|e| SyncError::Remote(e.to_string()))?;
            std::fs::copy(plan.root.join(&rel), &to)
                .map_err(|e| SyncError::Remote(e.to_string()))?;
        }
        Ok(())
    }
}

struct NoLocal;

impl devsched_sched::dispatch::LocalRun for NoLocal {
    fn run(&self, _: &Host, _: &Plan, _: u32) -> devsched_sched::dispatch::LocalOutcome {
        panic!("这一趟不该在本机跑");
    }
}

fn run_once(t: &TempDir, tree: &Path) -> (i32, String, String) {
    let cfg = Config::load(&t.0.join("cfg")).unwrap();
    let argv: Vec<String> = ["sh", "-c", "cat src/a.rs"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (plan, _) = make_plan(
        &cfg.projects,
        tree,
        &argv,
        &Vars::new(),
        &Default::default(),
    );
    let (out, err) = (Buf::default(), Buf::default());
    let (mut o, mut e) = (out.clone(), err.clone());
    let mut s = Sched {
        cfg,
        state: State::new(t.0.join("state")),
        connector: &OnNode,
        syncer: &CopySync,
        local: &NoLocal,
        out: &mut o,
        err: &mut e,
        timing: Timing {
            poll: Duration::from_millis(50),
            beat: Duration::from_secs(1),
            hello: Duration::from_secs(10),
            nag: STUCK_AFTER,
            minute: Duration::from_secs(60),
        },
        gone: &|| None,
        written_today: &|| Some(0),
        child_written: &|| Some(0),
    };
    let rc = s.run(plan);
    (rc, out.text(), err.text())
}

#[test]
fn wiped_host_is_set_up_again_on_the_next_trip() {
    let t = TempDir::new();
    let (root, tree, cfg) = (t.0.join("r"), t.0.join("tree"), t.0.join("cfg"));
    std::fs::create_dir_all(tree.join("src")).unwrap();
    std::fs::create_dir_all(cfg.join("projects")).unwrap();
    std::fs::write(tree.join("marker.txt"), "m").unwrap();
    std::fs::write(tree.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        cfg.join("hosts"),
        format!(
            "fake 1 ssh:fake base={} trust=own on=idle>=1s:wipe\nlocal 0 local\n",
            root.display()
        ),
    )
    .unwrap();
    std::fs::write(
        cfg.join("projects/demo.conf"),
        format!(
            "marker = marker.txt\nreq = -- *\nwait_s = {}\n",
            WALL_CEILING.as_secs()
        ),
    )
    .unwrap();
    let record = || std::fs::read_to_string(t.0.join("state/root/fake")).unwrap_or_default();

    let (rc, out, err) = run_once(&t, &tree);
    assert_eq!((rc, out.as_str()), (0, "fn a() {}\n"), "{err}");
    let first = record();
    assert!(
        first.starts_with(&format!("{}\t", root.display())),
        "记下那台的根：{first:?}"
    );

    let t0 = Instant::now();
    while root.exists() {
        assert!(t0.elapsed() < WALL_CEILING, "闲到点那台的根没清");
        std::thread::sleep(Duration::from_millis(50));
    }

    let (rc, out, err) = run_once(&t, &tree);
    assert_eq!(
        (rc, out.as_str()),
        (0, "fn a() {}\n"),
        "清过以后照常送树 · 跑成：{err}"
    );
    let second = record();
    assert_ne!(first, second, "那台的根换了号，调度端记的跟着换");
}
