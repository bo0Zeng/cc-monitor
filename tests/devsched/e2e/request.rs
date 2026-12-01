//! 端到端：作业带申请，调度按申请装箱派。
//!
//! 假节点用调度端单测那一份 testkit（报设好的资源事实）；真节点是本包的 `devsched-node-e2e`，根在私有临时目录里。
//! 状态目录 · 主机表 · 项目配置都是夹具；不连真机器、不碰真家目录。

#![allow(dead_code)]

// testkit 写的是调度端 crate 里的路径（`crate::config` …）：这里照名字接到调度端的库上
mod config {
    pub use devsched_sched::config::*;
}
mod dispatch {
    pub use devsched_sched::dispatch::*;
}
mod plan {
    pub use devsched_sched::plan::*;
}
mod rewrite {
    pub use devsched_sched::rewrite::*;
}
#[path = "../sched/testkit.rs"]
mod testkit;

use devsched_sched::config::{Config, Host};
use devsched_sched::dispatch::{Connector, Sched, SyncError, Syncer, Timing, STUCK_AFTER};
use devsched_sched::plan::{make_plan, Plan, Req, Vars};
use devsched_sched::queue::State;
use devsched_sched::rewrite::Rewriter;
use devsched_wire::conn::{ChildConn, Conn};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use testkit::{Buf, FakeConnector, FakeLocal, FakeSync, Node, TempDir};

const NODE: &str = env!("CARGO_BIN_EXE_devsched-node-e2e");

fn quick() -> Timing {
    Timing {
        poll: Duration::from_millis(20),
        beat: Duration::from_millis(50),
        hello: Duration::from_secs(5),
        nag: STUCK_AFTER,
        minute: Duration::from_secs(60),
    }
}

/// 一个沙箱：配置目录 · 一棵树（marker `m`）· 状态目录。
struct World {
    t: TempDir,
}

impl World {
    fn new(tag: &str, hosts: &str, conf: &str) -> World {
        let t = TempDir::new(tag);
        std::fs::create_dir_all(t.path().join("cfg/projects")).unwrap();
        std::fs::create_dir_all(t.path().join("tree")).unwrap();
        std::fs::write(t.path().join("tree/m"), "m").unwrap();
        std::fs::write(t.path().join("cfg/hosts"), hosts).unwrap();
        std::fs::write(t.path().join("cfg/projects/p.conf"), conf).unwrap();
        World { t }
    }
    fn cfg(&self) -> Config {
        Config::load(&self.t.path().join("cfg")).unwrap()
    }
    fn tree(&self) -> PathBuf {
        self.t.path().join("tree")
    }
    fn state(&self) -> State {
        State::new(self.t.path().join("st"))
    }
    fn plan(&self, argv: &[&str], req: &str) -> Plan {
        self.plan_in(&self.tree(), argv, req)
    }
    fn plan_in(&self, tree: &std::path::Path, argv: &[&str], req: &str) -> Plan {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        let caller = Req::parse(req.split_whitespace()).unwrap();
        make_plan(&self.cfg().projects, tree, &argv, &Vars::new(), &caller).0
    }
    /// 再一个项目 `q`（树 `tree2`，marker `n`）：配置写 `conf`（marker 那一行自动加）。
    fn set_q(&self, conf: &str) {
        std::fs::create_dir_all(self.t.path().join("tree2")).unwrap();
        std::fs::write(self.t.path().join("tree2/n"), "n").unwrap();
        std::fs::write(
            self.t.path().join("cfg/projects/q.conf"),
            format!("marker = n\n{conf}"),
        )
        .unwrap();
    }
    fn plan_q(&self, argv: &[&str], req: &str) -> Plan {
        self.plan_in(&self.t.path().join("tree2"), argv, req)
    }
    /// 派一趟：退出码与标准错误。
    fn run(&self, conn: &dyn Connector, sync: &dyn Syncer, plan: Plan) -> (i32, String) {
        let local = FakeLocal::default();
        let (mut out, err) = (Buf::default(), Buf::default());
        let mut e = err.clone();
        let mut s = Sched {
            cfg: self.cfg(),
            state: self.state(),
            connector: conn,
            syncer: sync,
            local: &local,
            out: &mut out,
            err: &mut e,
            timing: quick(),
            gone: &|| None,
            written_today: &|| None,
            child_written: &|| None,
        };
        let c = s.run(plan);
        (c, err.text())
    }
}

/// 一台假节点：可用内存 `free` G、内存总量 `total` G、64 核。
fn node(free: u64, total: u64, caps: &[&str]) -> Node {
    let mut n = Node::new(caps);
    n.facts.mem = Some(free * 1024);
    n.facts.mem_total = Some(total * 1024);
    n
}

/// 等到 `ok` 成立（照事件等，期限只是兜底）。
fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let t = Instant::now();
    while !ok() {
        assert!(t.elapsed() < devsched_wire::WALL_CEILING, "等不到：{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 队头要 24G、那台剩 10G ⇒ 后一号要 1G 当场派出（回填）；队头号的 wait 写到数。
#[test]
fn a_head_that_does_not_fit_does_not_hold_back_a_small_one() {
    let w = World::new(
        "req-backfill",
        "a 2 ssh:a base=/srv/ds keep_mem=2\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 5\n",
    );
    let conn = FakeConnector::with(&[("a", node(10, 64, &[]))]);
    let sync = FakeSync::default();
    std::thread::scope(|s| {
        let head = s.spawn(|| w.run(&conn, &sync, w.plan(&["big"], "mem=24")));
        let st = w.state();
        let want = "a：要 24G，剩 10G（给用户留 2G）";
        until("队头号写上在等什么", || {
            st.tickets().iter().any(|t| t.wait.as_deref() == Some(want))
        });
        let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=1"));
        assert_eq!(code, 0, "{err}");
        assert!(
            conn.jobs
                .lock()
                .unwrap()
                .iter()
                .any(|(h, j)| h == "a" && j.argv == ["small"]),
            "小号没派到 a"
        );
        let (code, err) = head.join().unwrap();
        assert_eq!(code, 124, "队头一直装不下，排到时限：{err}");
    });
}

/// 申请超过每一台的总量 ⇒ 当场退 2、末行说超了哪样；有一台总量还没见过 ⇒ 照排。
#[test]
fn a_request_bigger_than_every_host_is_refused() {
    let w = World::new(
        "req-toobig",
        "a 1 ssh:a base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 1\n",
    );
    let conn = FakeConnector::with(&[("a", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    assert_eq!(
        w.run(&conn, &sync, w.plan(&["true"], "")).0,
        0,
        "先连一回，记下总量"
    );
    let (code, err) = w.run(&conn, &sync, w.plan(&["huge"], "mem=100"));
    assert_eq!(code, 2, "{err}");
    let last = err
        .trim_end()
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    assert!(
        last.starts_with("[devsched]") && last.contains("内存"),
        "{err}"
    );
    let (code, err) = w.run(&conn, &sync, w.plan(&["many"], "cpus=65"));
    assert_eq!(code, 2, "{err}");
    assert!(
        err.trim_end().lines().last().unwrap().contains("核"),
        "{err}"
    );
    assert!(w.state().tickets().is_empty(), "号不留在队里");
    // 另有一台总量还没见过 ⇒ 不退 2，照排（排到时限）
    let w2 = World::new(
        "req-toobig2",
        "a 1 ssh:a base=/srv/ds\nb 1 ssh:b base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 0\n",
    );
    std::fs::create_dir_all(w2.t.path().join("st/seen")).unwrap();
    std::fs::copy(w.t.path().join("st/seen/a"), w2.t.path().join("st/seen/a")).unwrap();
    let conn2 = FakeConnector::default();
    let (code, err) = w2.run(&conn2, &sync, w2.plan(&["huge"], "mem=100"));
    assert_ne!(code, 2, "b 的总量没见过就不该退 2：{err}");
}

/// 不带申请的照默认表那一类；表里没有的照 `*` 行；不写 `*` ⇒ 只本机；调用方写的数盖过表里的，调用方写的 `local` 照只本机。
#[test]
fn the_project_table_fills_what_the_caller_did_not_write() {
    let w = World::new(
        "req-table",
        "a 1 ssh:a base=/srv/ds\nl 1 local\n",
        "marker = m\nreq = cpus=8 mem=6 need=cargo,tmuxnew -- cargo test\nreq = cpus=2 -- *\n",
    );
    let p = w.plan(&["cargo", "test", "--lib"], "");
    assert_eq!((p.cpus, p.mem, p.local.is_none()), (8, 6.0, true));
    assert_eq!(p.needs.iter().collect::<Vec<_>>(), ["cargo", "tmuxnew"]);
    let p = w.plan(&["echo", "x"], "");
    assert_eq!((p.cpus, p.mem, p.local.is_none()), (2, 1.0, true));
    let p = w.plan(&["cargo", "test"], "mem=2 local");
    assert_eq!((p.cpus, p.mem), (8, 2.0));
    assert!(p.local.is_some());
    let conn = FakeConnector::with(&[("a", node(40, 64, &["cargo", "tmuxnew"]))]);
    let (code, err) = w.run(&conn, &FakeSync::default(), w.plan(&["cargo", "test"], ""));
    assert_eq!(code, 0, "{err}");
    assert_eq!(conn.job_hosts(), ["a"], "照表要的能力那台报得出，派出去");
    let bare = World::new(
        "req-table2",
        "a 1 ssh:a base=/srv/ds\nl 1 local\n",
        "marker = m\nreq = need=cargo -- cargo\n",
    );
    assert!(bare.plan(&["echo"], "").local.is_some(), "不写 * ⇒ 只本机");
    assert!(bare.plan(&["cargo", "x"], "").local.is_none());
}

/// 一号排过预留时限（本机那一行 `reserve=0`）⇒ 预留它总量装得下的头一台：小号不再派那台、去别的台；
/// 那台腾够了派它。
#[test]
fn a_long_waiting_ticket_reserves_a_host() {
    let w = World::new(
        "req-reserve",
        "a 2 ssh:a base=/srv/ds\nb 2 ssh:b base=/srv/ds\nl 0 local reserve=0\n",
        "marker = m\nreq = -- *\nwait_s = 10\n",
    );
    // a：剩 10G、总量 64G；b：总量只有 8G（装不下 24G）
    let conn = FakeConnector::with(&[("a", node(10, 64, &[])), ("b", node(8, 8, &[]))]);
    let sync = FakeSync::default();
    // 两台先连一回、记下资源事实
    assert_eq!(w.run(&conn, &sync, w.plan(&["warm"], "")).0, 0);
    std::fs::write(
        w.t.path().join("cfg/hosts"),
        "b 2 ssh:b base=/srv/ds\na 2 ssh:a base=/srv/ds\nl 0 local reserve=0\n",
    )
    .unwrap();
    assert_eq!(w.run(&conn, &sync, w.plan(&["warm"], "")).0, 0);
    std::fs::write(
        w.t.path().join("cfg/hosts"),
        "a 2 ssh:a base=/srv/ds\nb 2 ssh:b base=/srv/ds\nl 0 local reserve=0\n",
    )
    .unwrap();
    std::thread::scope(|s| {
        let head = s.spawn(|| w.run(&conn, &sync, w.plan(&["big"], "mem=24")));
        let st = w.state();
        until("队头号预留了 a", || {
            st.tickets()
                .iter()
                .any(|t| t.reserve.as_deref() == Some("a"))
        });
        let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=1"));
        assert_eq!(code, 0, "{err}");
        let jobs = conn.jobs.lock().unwrap().clone();
        let small: Vec<&str> = jobs
            .iter()
            .filter(|(_, j)| j.argv == ["small"])
            .map(|(h, _)| h.as_str())
            .collect();
        assert_eq!(small, ["b"], "a 留给预留它的号，小号去 b");
        // a 腾够了 ⇒ 派队头（上回记下的资源事实放旧：过了作数的时限就再连一回量）
        conn.nodes
            .lock()
            .unwrap()
            .insert("a".into(), vec![node(40, 64, &[])]);
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(w.t.path().join("st/seen/a"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let (code, err) = head.join().unwrap();
        assert_eq!(code, 0, "{err}");
        assert!(conn
            .jobs
            .lock()
            .unwrap()
            .iter()
            .any(|(h, j)| h == "a" && j.argv == ["big"]));
    });
}

/// 表 `req = local -- *`，调用方（段清单的一段）写了申请 `need=cargo`、没写 local ⇒ 表里的 local 不并进来，派到报 cargo 的远端；
/// 调用方一个申请词都没写 ⇒ 照 `*` 行只本机。
#[test]
fn a_callers_request_is_not_made_local_by_the_star_row() {
    let w = World::new(
        "req-star-local",
        "a 1 ssh:a base=/srv/ds\nl 1 local\n",
        "marker = m\nreq = local -- *\nwait_s = 5\n",
    );
    let p = w.plan(
        &["bash", "tests/scripts/quick-check.sh", "--only", "backend"],
        "need=cargo cpus=8 mem=6",
    );
    assert_eq!(p.local, None, "段自带的申请被表 * 行的 local 并成了只本机");
    assert_eq!((p.cpus, p.mem), (8, 6.0));
    let conn = FakeConnector::with(&[("a", node(40, 64, &["cargo"]))]);
    let (code, err) = w.run(&conn, &FakeSync::default(), p);
    assert_eq!(code, 0, "{err}");
    assert_eq!(conn.job_hosts(), ["a"]);
    assert!(
        w.plan(&["bash", "x.sh"], "").local.is_some(),
        "没写申请 ⇒ 照 * 行"
    );
}

/// 默认表具体那一类写的 `own` · `local` 照并：调用方只写了 `mem=4`，会改仓文件的那一类照样只派可信机器，只本机的那一类照样只本机。
#[test]
fn a_callers_numbers_do_not_drop_the_class_rows_own_or_local() {
    let w = World::new(
        "req-class-own",
        "u 1 ssh:u base=/srv/ds\nt 1 ssh:t base=/srv/ds trust=own\nl 1 local\n",
        "marker = m\npull = out\nreq = own -- gen\nreq = local -- gr\nreq = local -- *\nwait_s = 5\n",
    );
    let p = w.plan(&["gen"], "mem=4");
    assert!(p.own, "调用方写了 mem=4，表里 gen 那一类的 own 丢了");
    assert_eq!(p.mem, 4.0);
    let conn = FakeConnector::with(&[("u", node(40, 64, &[])), ("t", node(40, 64, &[]))]);
    let (code, err) = w.run(&conn, &FakeSync::default(), p);
    assert_eq!(code, 0, "{err}");
    assert_eq!(conn.job_hosts(), ["t"], "会改仓文件的作业派去了不可信机器");
    assert!(
        w.plan(&["gr"], "mem=4").local.is_some(),
        "调用方写了 mem=4，表里 gr 那一类的 local 丢了"
    );
    assert_eq!(
        w.plan(&["other"], "mem=4").local,
        None,
        "* 行的 local 照旧不并进写了申请的"
    );
}

/// 一号预留着一台 ⇒ 那台另留一个位给它：只剩一个空位时，装得下的小号也不派它。
#[test]
fn a_reserved_host_keeps_a_slot_for_the_reserving_ticket() {
    let w = World::new(
        "req-reserve-slot",
        "a 2 ssh:a base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 0\n",
    );
    let conn = FakeConnector::with(&[("a", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    assert_eq!(
        w.run(&conn, &sync, w.plan(&["warm"], "")).0,
        0,
        "先连一回，记下资源事实"
    );
    let st = w.state();
    let mut head = st.take_ticket(&w.plan(&["big"], "mem=24")).unwrap();
    head.set_reserve("a");
    let held = st.try_slot("a", 1).unwrap().unwrap();
    let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=1"));
    assert_eq!(
        code, 124,
        "内存装得下，但 a 只剩的那个位留给预留它的号：{err}"
    );
    assert!(err.contains("留给作业"), "{err}");
    drop(held);
    let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=1"));
    assert_eq!(code, 0, "两个空位：扣掉留给它的一个还有一个：{err}");
}

/// 预留号的申请在连上之后的门槛里也扣：那台的资源事实旧了（挡不挡那一下判不了）也一样。
/// a 剩 10G、留 2G，预留号要 4G ⇒ 小号要 5G 不派 a（8 − 4 < 5）；要 4G 派得出去。
#[test]
fn a_reservation_is_counted_at_the_gate_even_with_stale_facts() {
    let w = World::new(
        "req-reserve-gate",
        "a 3 ssh:a base=/srv/ds keep_mem=2\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 0\n",
    );
    let conn = FakeConnector::with(&[("a", node(10, 64, &[]))]);
    let sync = FakeSync::default();
    let st = w.state();
    let mut head = st.take_ticket(&w.plan(&["big"], "mem=4")).unwrap();
    head.set_reserve("a");
    let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=5"));
    assert_eq!(code, 124, "小号吃掉了预留号要的内存：{err}");
    assert!(conn.jobs.lock().unwrap().is_empty(), "{err}");
    let (code, err) = w.run(&conn, &sync, w.plan(&["small"], "mem=4"));
    assert_eq!(code, 0, "{err}");
}

/// 先后：预留着的 ＞ 插队的 ＞ 别的。
#[test]
fn reserved_before_prio_before_plain() {
    let w = World::new(
        "req-order",
        "a 1 ssh:a base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\n",
    );
    let st = w.state();
    let plain = st.take_ticket(&w.plan(&["plain"], "")).unwrap();
    let prio = st.take_ticket(&w.plan(&["urgent"], "prio")).unwrap();
    let mut old = st.take_ticket(&w.plan(&["old"], "")).unwrap();
    assert!(prio.info.ahead_of(&plain.info), "插队的在普通号前");
    old.set_reserve("a");
    assert!(old.info.ahead_of(&prio.info), "预留的在插队的前");
    assert!(!plain.info.ahead_of(&prio.info));
}

/// 项目配置还写着 `local_if` ⇒ 退 2，说删了、改写成 `req = local -- <命令类>`。
#[test]
fn a_removed_guess_key_is_refused_with_the_rewrite() {
    let w = World::new(
        "req-removed",
        "l 1 local\n",
        "marker = m\nlocal_if = gradle\n",
    );
    let mut v = Vars::new();
    v.insert(
        "DEVSCHED_STATE".into(),
        w.t.path().join("st").display().to_string(),
    );
    v.insert("PATH".into(), std::env::var("PATH").unwrap_or_default());
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let cfg = format!("--config={}", w.t.path().join("cfg").display());
    let code = devsched_sched::run_cli(&[cfg, "true".into()], &v, &w.tree(), &mut o, &mut e);
    let e = String::from_utf8_lossy(&e);
    assert_eq!(code, 2, "{e}");
    assert!(
        e.contains("local_if") && e.contains("req = local -- <命令类>"),
        "{e}"
    );
}

/// 「那台」是真节点二进制、根在沙箱里：照送出清单本地拷过去。
struct SpawnNode;

impl Connector for SpawnNode {
    fn open(&self, host: &Host) -> std::io::Result<Box<dyn Conn>> {
        let argv = vec![
            NODE.to_string(),
            "--root".into(),
            host.opt("base").unwrap().to_string(),
            "--heartbeat-timeout".into(),
            "5".into(),
        ];
        Ok(Box::new(ChildConn::spawn(&argv)?))
    }
}

struct CopySync;

impl Syncer for CopySync {
    fn sync(&self, _host: &Host, plan: &Plan, rw: &Rewriter) -> Result<(), SyncError> {
        let dest = PathBuf::from(rw.remote_tree(plan));
        std::fs::create_dir_all(&dest).map_err(|e| SyncError::Remote(e.to_string()))?;
        std::fs::copy(plan.root.join("m"), dest.join("m"))
            .map_err(|e| SyncError::Remote(e.to_string()))?;
        Ok(())
    }
}

/// 真节点报真的总量：照表派得出去；申请大过它的总量（连过一回之后）⇒ 退 2。
#[test]
fn with_the_real_node_the_table_routes_and_a_huge_request_is_refused() {
    let w = World::new(
        "req-real",
        "",
        "marker = m\nreq = cpus=1 mem=0 -- sh\nreq = local -- *\nwait_s = 20\n",
    );
    // 根要短：节点核「临时目录 ＋ socket 后缀 < 108 字节」
    let root = PathBuf::from(format!("/tmp/dsq{:x}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    struct Gone(PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _gone = Gone(root.clone());
    std::fs::write(
        w.t.path().join("cfg/hosts"),
        format!(
            "fake 1 ssh:fake base={} keep_mem=0 keep_disk=0\nl 0 local\n",
            root.display()
        ),
    )
    .unwrap();
    let (code, err) = w.run(&SpawnNode, &CopySync, w.plan(&["sh", "-c", "exit 3"], ""));
    assert_eq!(code, 3, "照表派到真节点、退它自己的码：{err}");
    let (code, err) = w.run(
        &SpawnNode,
        &CopySync,
        w.plan(&["sh", "-c", "true"], "mem=100000000"),
    );
    assert_eq!(code, 2, "{err}");
    assert!(
        err.trim_end().lines().last().unwrap().contains("内存"),
        "{err}"
    );
}

/// 两台 a `only_for=kvm` · b：要 kvm 的一趟落 a，不要的落 b（b 位满时号上 a 那一截写只接要 kvm 的）；
/// a 写 `only_for_idle=0`、没在跑的 ⇒ 不要 kvm 的也落 a。
#[test]
fn only_for_host_takes_only_trips_that_need_it() {
    let w = World::new(
        "req-onlyfor",
        "a 1 ssh:a base=/srv/ds only_for=kvm\nb 1 ssh:b base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 20\n",
    );
    let conn = FakeConnector::with(&[("a", node(40, 64, &["kvm"])), ("b", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    let (code, err) = w.run(&conn, &sync, w.plan(&["vm"], "need=kvm"));
    assert_eq!(
        (code, conn.job_hosts()),
        (0, vec!["a".to_string()]),
        "{err}"
    );
    let st = w.state();
    let held = st.try_slot("b", 1).unwrap().expect("占住 b 的位");
    std::thread::scope(|s| {
        let plain = s.spawn(|| w.run(&conn, &sync, w.plan(&["plain"], "")));
        until("号上写 a 只接要 kvm 的", || {
            st.tickets().iter().any(|t| {
                t.wait
                    .as_deref()
                    .is_some_and(|x| x.contains("a：只接要 kvm 的作业"))
            })
        });
        drop(held);
        let (code, err) = plain.join().unwrap();
        assert_eq!(code, 0, "{err}");
    });
    assert_eq!(conn.job_hosts(), ["a", "b"], "不要 kvm 的落 b");
    std::fs::write(
        w.t.path().join("cfg/hosts"),
        "a 1 ssh:a base=/srv/ds only_for=kvm only_for_idle=0\nb 1 ssh:b base=/srv/ds\nl 0 local\n",
    )
    .unwrap();
    // 换一类命令：上一趟 plain 落 b，同类同树会先派回 b
    let (code, err) = w.run(&conn, &sync, w.plan(&["other"], ""));
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        conn.job_hosts().last().map(String::as_str),
        Some("a"),
        "闲着的 a 也接别的"
    );
}

/// 日志里这一棵树 · 这一类上回跑完落 b ⇒ 两台都空也先派 b（行序 a 在前）。
#[test]
fn same_tree_goes_back_to_the_host_it_ran_on() {
    let w = World::new(
        "req-sametree",
        "a 1 ssh:a base=/srv/ds\nb 1 ssh:b base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 20\n",
    );
    let plan = w.plan(&["cargo", "test"], "");
    let tree = devsched_sched::plan::tree_label(&plan.root, &plan.tree);
    w.state()
        .log("b", "p", &tree, "退 0 · 等 1s · 跑 9s", None, "cargo test");
    w.state()
        .log("a", "p", &tree, "退 0 · 等 1s · 跑 9s", None, "cargo build");
    let conn = FakeConnector::with(&[("a", node(40, 64, &[])), ("b", node(40, 64, &[]))]);
    let (code, err) = w.run(&conn, &FakeSync::default(), plan);
    assert_eq!(code, 0, "{err}");
    assert_eq!(conn.job_hosts(), ["b"]);
}

/// 上回落 b、b 位满 ⇒ 照行序落 a，不为 b 等。
#[test]
fn busy_last_host_does_not_hold_the_trip() {
    let w = World::new(
        "req-sametree-busy",
        "a 1 ssh:a base=/srv/ds\nb 1 ssh:b base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 20\n",
    );
    let plan = w.plan(&["cargo", "test"], "");
    let tree = devsched_sched::plan::tree_label(&plan.root, &plan.tree);
    w.state()
        .log("b", "p", &tree, "退 0 · 等 1s · 跑 9s", None, "cargo test");
    let _held = w.state().try_slot("b", 1).unwrap().expect("占住 b 的位");
    let conn = FakeConnector::with(&[("a", node(40, 64, &[])), ("b", node(40, 64, &[]))]);
    let (code, err) = w.run(&conn, &FakeSync::default(), plan);
    assert_eq!(code, 0, "{err}");
    assert_eq!(conn.job_hosts(), ["a"]);
}

/// 主机表 a 写了 `sandbox=sbx`：a 报不出 sbx ⇒ 不派、号上写「缺能力 sbx（主机表 sandbox=sbx）」；报得出 ⇒ 作业帧带
/// `sandbox`（prog 是那个能力名、rw 是这一趟的树与树外产物目录）；`need` 里就有 sbx 的一趟 ⇒ 不带、途中说不进沙箱。
/// 环境作业（对账）帧照同一套带 `sandbox`、`rw` 空（节点照作业的挂法套着跑，探针照沙箱里看得见的报能力）；没写 `sandbox=`
/// 的台 · `need` 里就有 sbx 的一趟不带。
#[test]
fn sandbox_host_needs_its_cap_and_sends_rw() {
    let hosts = "a 1 ssh:a base=/srv/ds sandbox=sbx\nb 1 ssh:b base=/srv/ds\nl 0 local\n";
    let conf = "marker = m\nreq = -- *\nwait_s = 20\n";
    // a 报不出 sbx：b 占着时号上写缺它；b 放了落 b，作业帧没有 sandbox
    let w = World::new("req-sbx-lack", hosts, conf);
    let conn = FakeConnector::with(&[("a", node(40, 64, &[])), ("b", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    let st = w.state();
    let held = st.try_slot("b", 1).unwrap().expect("占住 b 的位");
    std::thread::scope(|s| {
        let trip = s.spawn(|| w.run(&conn, &sync, w.plan(&["x"], "")));
        until("号上写 a 缺 sbx", || {
            st.tickets().iter().any(|t| {
                t.wait
                    .as_deref()
                    .is_some_and(|x| x.contains("a：缺少能力 sbx（主机表 sandbox=sbx）"))
            })
        });
        drop(held);
        let (code, err) = trip.join().unwrap();
        assert_eq!(code, 0, "{err}");
    });
    let jobs = conn.jobs.lock().unwrap().clone();
    assert_eq!(jobs.len(), 1);
    assert_eq!((jobs[0].0.as_str(), &jobs[0].1.sandbox), ("b", &None));
    let env = conn.env_jobs.lock().unwrap().clone();
    assert!(env.iter().any(|(h, _)| h == "b"), "b 对过账：{env:?}");
    for (h, j) in &env {
        let want = (h == "a").then(|| devsched_wire::Sandbox {
            prog: "sbx".into(),
            rw: vec![],
        });
        assert_eq!(j.sandbox, want, "{h} 的环境作业");
    }
    // a 报得出：作业帧带 sandbox，rw 是这一趟的树
    let w = World::new("req-sbx-ok", hosts, conf);
    let conn = FakeConnector::with(&[("a", node(40, 64, &["sbx"])), ("b", node(40, 64, &[]))]);
    let plan = w.plan(&["x"], "");
    let tree = plan.tree.clone();
    let (code, err) = w.run(&conn, &sync, plan);
    assert_eq!(code, 0, "{err}");
    let jobs = conn.jobs.lock().unwrap().clone();
    assert_eq!(jobs[0].0, "a");
    assert_eq!(
        jobs[0].1.sandbox,
        Some(devsched_wire::Sandbox {
            prog: "sbx".into(),
            rw: vec![tree],
        })
    );
    // need 里就有 sbx：作业帧不带，途中说不进沙箱
    let (code, err) = w.run(&conn, &sync, w.plan(&["y"], "need=sbx"));
    assert_eq!(code, 0, "{err}");
    let jobs = conn.jobs.lock().unwrap().clone();
    assert_eq!((jobs[1].0.as_str(), &jobs[1].1.sandbox), ("a", &None));
    let env = conn.env_jobs.lock().unwrap().clone();
    assert!(
        env.iter().any(|(h, j)| h == "a"
            && j.sandbox
                == Some(devsched_wire::Sandbox {
                    prog: "sbx".into(),
                    rw: vec![],
                })),
        "对账帧带 sandbox、rw 空：{env:?}"
    );
    // need 里就有 sbx 的一趟（新状态目录，照样先对账）：对账帧也不带
    let w = World::new("req-sbx-own", hosts, conf);
    let conn = FakeConnector::with(&[("a", node(40, 64, &["sbx"])), ("b", node(40, 64, &[]))]);
    let (code, err) = w.run(&conn, &sync, w.plan(&["y"], "need=sbx"));
    assert_eq!(code, 0, "{err}");
    let env = conn.env_jobs.lock().unwrap().clone();
    assert!(env.iter().any(|(h, _)| h == "a"), "{env:?}");
    assert!(env.iter().all(|(_, j)| j.sandbox.is_none()), "{env:?}");
    assert!(
        err.contains("a 写了 sandbox=sbx，本次作业自己要 sbx（在沙箱里无法启动），不进沙箱"),
        "{err}"
    );
}

/// 照现场的形状：队首是 q 项目的号，q 的 `hosts` 只许 y、y 位满；后面 p 项目的号在 x 上照派，不因为「号 … 在前、此刻装得下」
/// 干等（那个号根本去不了 x）。
#[test]
fn a_head_ticket_that_cannot_go_here_does_not_hold_this_host() {
    let w = World::new(
        "req-barred-head",
        "x 1 ssh:x base=/srv/ds\ny 1 ssh:y base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 3\n",
    );
    w.set_q("hosts = y\nreq = -- *\nwait_s = 20\n");
    let conn = FakeConnector::with(&[("x", node(40, 64, &[])), ("y", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    let st = w.state();
    let held = st.try_slot("y", 1).unwrap().expect("占住 y 的位");
    std::thread::scope(|s| {
        let head = s.spawn(|| w.run(&conn, &sync, w.plan_q(&["golden"], "")));
        until("队首号写上 x 不派它 · y 位满", || {
            st.tickets().iter().any(|t| {
                t.wait.as_deref().is_some_and(|x| {
                    x.contains("x：该项目不调度到该机器") && x.contains("y：槽位已满")
                })
            })
        });
        let (code, err) = w.run(&conn, &sync, w.plan(&["build"], ""));
        assert_eq!(code, 0, "去不了 x 的队首号不该挡 x：{err}");
        assert_eq!(conn.job_hosts(), ["x"]);
        drop(held);
        let (code, err) = head.join().unwrap();
        assert_eq!(code, 0, "{err}");
    });
    assert_eq!(conn.job_hosts(), ["x", "y"], "队首号只去 y");
}

/// 队首号带 own（只派可信台）、可信的 x 位满：不可信的 y 照派后面别的项目的号。
#[test]
fn an_own_head_ticket_does_not_hold_an_untrusted_host() {
    let w = World::new(
        "req-own-head",
        "x 1 ssh:x base=/srv/ds trust=own\ny 1 ssh:y base=/srv/ds\nl 0 local\n",
        "marker = m\nreq = -- *\nwait_s = 3\n",
    );
    w.set_q("pull = out\nreq = -- *\nwait_s = 20\n");
    let conn = FakeConnector::with(&[("x", node(40, 64, &[])), ("y", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    let st = w.state();
    let held = st.try_slot("x", 1).unwrap().expect("占住 x 的位");
    std::thread::scope(|s| {
        let head = s.spawn(|| w.run(&conn, &sync, w.plan_q(&["gen"], "own")));
        until("队首号写上 y 不派它 · x 位满", || {
            st.tickets().iter().any(|t| {
                t.wait.as_deref().is_some_and(|x| {
                    x.contains("y：该项目不调度到该机器") && x.contains("x：槽位已满")
                })
            })
        });
        let (code, err) = w.run(&conn, &sync, w.plan(&["build"], ""));
        assert_eq!(code, 0, "带 own 的队首号去不了不可信的 y，不该挡它：{err}");
        assert_eq!(conn.job_hosts(), ["y"]);
        drop(held);
        let (code, err) = head.join().unwrap();
        assert_eq!(code, 0, "{err}");
    });
    assert_eq!(conn.job_hosts(), ["y", "x"], "带 own 的只去可信的 x");
}

/// 预留只挑这号去得了的台：项目 `hosts` 只许 y ⇒ 排过时限预留 y、不预留行序在前的 x；带 own、x 不可信 ⇒ 预留可信的 y。
#[test]
fn a_head_ticket_reserves_only_a_host_it_can_go_to() {
    let hosts = |y_opts: &str| {
        format!("x 1 ssh:x base=/srv/ds\ny 1 ssh:y base=/srv/ds{y_opts}\nl 0 local reserve=0\n")
    };
    let w = World::new(
        "req-reserve-barred",
        &hosts(""),
        "marker = m\nreq = -- *\nwait_s = 20\n",
    );
    let conn = FakeConnector::with(&[("x", node(40, 64, &[])), ("y", node(40, 64, &[]))]);
    let sync = FakeSync::default();
    let st = w.state();
    // 两台先各连一回、记下资源事实（预留只挑总量见过、装得下的台）
    assert_eq!(w.run(&conn, &sync, w.plan(&["warm"], "")).0, 0);
    let held = st.try_slot("x", 1).unwrap().expect("占住 x 的位");
    assert_eq!(w.run(&conn, &sync, w.plan(&["warm2"], "")).0, 0);
    drop(held);
    assert_eq!(conn.job_hosts(), ["x", "y"]);
    let reserves = |conf: &str, req: &str| {
        w.set_q(conf);
        let held = st.try_slot("y", 1).unwrap().expect("占住 y 的位");
        std::thread::scope(|s| {
            let head = s.spawn(|| w.run(&conn, &sync, w.plan_q(&["gen"], req)));
            until("队首号预留了一台", || {
                st.tickets().iter().any(|t| t.reserve.is_some())
            });
            let r = st.tickets().iter().find_map(|t| t.reserve.clone());
            drop(held);
            let (code, err) = head.join().unwrap();
            assert_eq!(code, 0, "{err}");
            r
        })
    };
    assert_eq!(
        reserves("hosts = y\nreq = -- *\nwait_s = 20\n", "").as_deref(),
        Some("y"),
        "项目不派 x ⇒ 不预留 x"
    );
    std::fs::write(w.t.path().join("cfg/hosts"), hosts(" trust=own")).unwrap();
    assert_eq!(
        reserves("pull = out\nreq = -- *\nwait_s = 20\n", "own").as_deref(),
        Some("y"),
        "带 own、x 不可信 ⇒ 不预留 x"
    );
}

/// 申请 `timeout=2`、项目配置 `timeout_s = 600`、主机表 `timeout_s=600` ⇒ 经真节点 2 秒就照超时停、退 124，末行说时限从申请来。
#[test]
fn a_requests_timeout_beats_the_projects_timeout_s() {
    let w = World::new(
        "req-timeout",
        "",
        "marker = m\nreq = cpus=1 mem=0 -- *\nwait_s = 20\ntimeout_s = 600\n",
    );
    // 根要短：节点核「临时目录 ＋ socket 后缀 < 108 字节」
    let root = PathBuf::from(format!("/tmp/dst{:x}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    struct Gone(PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _gone = Gone(root.clone());
    std::fs::write(
        w.t.path().join("cfg/hosts"),
        format!(
            "fake 1 ssh:fake base={} keep_mem=0 keep_disk=0 timeout_s=600\nl 0 local\n",
            root.display()
        ),
    )
    .unwrap();
    let t0 = Instant::now();
    let (code, err) = w.run(
        &SpawnNode,
        &CopySync,
        w.plan(&["sh", "-c", "sleep 300"], "timeout=2"),
    );
    assert_eq!(code, 124, "{err}");
    let last = err
        .trim_end()
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    assert!(
        last.contains("超时") && last.contains("2 秒（申请）"),
        "{err}"
    );
    assert!(t0.elapsed() >= Duration::from_secs(2), "不到 2 秒就停了");
}

/// `timeout=` · `wait=` 写错（0 · 不是数）⇒ 跟别的申请词写错走同一条路：命令行当场拒、说哪个词。
#[test]
fn a_bad_time_word_is_refused_like_any_bad_request_word() {
    let args = |w: &str| -> Vec<String> { ["--req", w, "--", "true"].map(String::from).to_vec() };
    let like = devsched_sched::parse_args(&args("cpus=0")).unwrap_err();
    assert!(like.starts_with("--req："), "{like}");
    for bad in ["timeout=0", "timeout=abc", "wait=0", "wait=-1"] {
        let e = devsched_sched::parse_args(&args(bad)).unwrap_err();
        assert!(e.starts_with("--req：") && e.contains(bad), "{bad} ⇒ {e}");
    }
}
