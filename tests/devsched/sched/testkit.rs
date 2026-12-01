//! 测试用：私有临时目录 · 收输出的缓冲 · 假节点（照 wire 的帧回话）与假连接器 · 假送源码 · 假本机那一支。

use crate::config::{Host, Project};
use crate::dispatch::{Connector, LocalOutcome, LocalRun, SyncError, Syncer};
use crate::plan::{Plan, Vars};
use crate::rewrite::Rewriter;
use devsched_wire::conn::{Conn, MemConn, Recv};
use devsched_wire::{Exit, Facts, Frame, Hello, Job, Out, StopReason, Stream};
use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// 写可执行夹具（假 ssh）跟节点端到端那几份共用一处
include!("../support.rs");

/// 在测试二进制自己的一个子进程里只跑 `test` 这一条（`--exact`，单线程），成了才返回、没成就 panic 并带上它的输出。
/// 给判 flock「放了再拿当场拿得到」的那几条用：flock 跟着打开的文件走，同一份测试二进制里别的测试此刻 fork 出的
/// 子进程（exec 之前）也攥着一份，放了的锁那一瞬还在别人手里；子进程里只有这一条，不起别的进程，判的就是锁本身。
pub fn run_alone(test: &str) {
    let o = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--test-threads=1", "--quiet"])
        .env(ALONE_ENV, test)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && out.contains("1 passed"),
        "{test} 在单跑它的子进程里没成：{out}{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// 这里就是 [`run_alone`] 起的那个子进程 ⇒ true（接着往下判）；不是 ⇒ 起一个去判、成了返回 false（这一条到此为止）。
pub fn alone(test: &str) -> bool {
    if std::env::var_os(ALONE_ENV).is_some_and(|v| v == test) {
        return true;
    }
    run_alone(test);
    false
}

const ALONE_ENV: &str = "DEVSCHED_TEST_ALONE";

/// 真起本机那一支的测试排着来（信号处理是整个进程一份）。
pub static REAL_LOCAL: Mutex<()> = Mutex::new(());

/// 本进程私有的临时目录，drop 时删掉。
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        // 直接放 `/tmp`（root 的、有粘滞位）：经调度跑时 TMPDIR 是那台根下的 `t/xxxx`，节点按作业的 umask 建，可能组可写，
        // 在它底下造的根查根不过
        let p = std::path::Path::new("/tmp").join(format!(
            "devsched-sched-{}-{}-{tag}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        // 只给自己：查根认不出组里有没有别人，umask 002 建出来的组可写目录底下的根不过
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        TempDir(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 收输出的缓冲。
#[derive(Clone, Default)]
pub struct Buf(pub Arc<Mutex<Vec<u8>>>);

impl Buf {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
    }
}

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// 假节点收到作业之后怎么回。
#[derive(Clone, Debug)]
pub enum Reply {
    /// 先吐这几截输出，再回退出帧
    Exit {
        outs: Vec<(Stream, String)>,
        code: Option<i32>,
        stop: StopReason,
        breach: Option<devsched_wire::Kind>,
    },
    /// 收了作业就断
    Drop,
    /// 收了作业什么都不回（也不回心跳）
    Silent,
    /// 同 Silent，收到 `cancel` 也不回（节点卡死的样子）
    Deaf,
    /// 同 Silent，收到 `cancel` 就断（连接断了的样子）
    Hangup,
}

impl Reply {
    pub fn ok(code: i32) -> Reply {
        Reply::Exit {
            outs: vec![],
            code: Some(code),
            stop: StopReason::Done,
            breach: None,
        }
    }
    pub fn stop(stop: StopReason) -> Reply {
        Reply::Exit {
            outs: vec![],
            code: None,
            stop,
            breach: None,
        }
    }
}

/// 一读就报这一句的错（假节点照真节点的样子：送的那头送不成，读到那一截为止）。
struct Failing(String);
impl std::io::Read for Failing {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other(self.0.clone()))
    }
}

/// 一台假节点的样子。
#[derive(Clone, Debug)]
pub struct Node {
    /// 对账作业（`tree` 为空的那几趟）报的能力：一行一个 `cap <名>`
    pub caps: Vec<String>,
    pub facts: Facts,
    pub proto: String,
    pub root: String,
    pub heartbeat_timeout_s: u64,
    /// hello 报的根的认属主号（换了 ⇒ 调度端作废那台的记录）
    pub root_id: String,
    pub reply: Reply,
    /// 收到 clean · clean_cache 时回「有作业在跑 / 在用」、不删的那几棵树 · 那几项缓存
    pub busy: Vec<String>,
    /// 写了 ⇒ 环境作业照真节点的样子在 `<这个目录>/env` 里用 sh 跑（变量 · PATH 段照作业帧），回真输出与退出码；
    /// hello 报的根也是它。没写 ⇒ 只报 `caps`。
    pub sh_root: Option<std::path::PathBuf>,
    /// 收到 fetch 时回这一句（那台下不成）；没写 ⇒ 有 `sh_root` 的照真节点用同一个库下进 `<根>/env/<dir>`
    pub fetch_fail: Option<String>,
    /// 退出帧带的实测（CPU 毫秒, 常驻内存 MiB）；没写 ⇒ 不带
    pub usage: Option<(u64, u64, u64)>,
}

impl Node {
    pub fn new(caps: &[&str]) -> Node {
        Node {
            caps: caps.iter().map(|s| s.to_string()).collect(),
            facts: Facts {
                mem: Some(64 * 1024),
                psi: Some(0.0),
                disk: Some(1 << 20),
                tmp: Some(1 << 20),
                threads: Some(10),
                nproc: Some(1000),
                ours: Some(0),
                jobs: 0,
                io: Some(0.0),
                ramdisk_used: None,
                cpus: Some(64),
                mem_total: Some(128 * 1024),
                ..Default::default()
            },
            proto: devsched_wire::proto().to_string(),
            root: "/srv/ds".into(),
            heartbeat_timeout_s: 30,
            root_id: "fakeroot".into(),
            reply: Reply::ok(0),
            busy: vec![],
            sh_root: None,
            fetch_fail: None,
            usage: None,
        }
    }
    /// 环境作业在这个沙箱根里真跑（见 `sh_root`）。
    pub fn in_sh(mut self, root: &Path) -> Node {
        self.root = root.display().to_string();
        self.sh_root = Some(root.to_path_buf());
        self
    }
    pub fn reply(mut self, r: Reply) -> Node {
        self.reply = r;
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn serve(
        self,
        mut c: MemConn,
        host: String,
        log: Arc<Mutex<Vec<(String, Job)>>>,
        env_log: Arc<Mutex<Vec<(String, Job)>>>,
        beats: Arc<AtomicUsize>,
        cleaned: Arc<Mutex<Vec<(String, String)>>>,
        stops: Arc<AtomicUsize>,
        cancels: Arc<AtomicUsize>,
    ) {
        let facts = self.facts.clone();
        let hello = Hello {
            proto: self.proto.clone(),
            version: "fake".into(),
            root: self.root.clone(),
            heartbeat_timeout_s: self.heartbeat_timeout_s,
            root_id: self.root_id.clone(),
        };
        if c.send(&Frame::Hello(hello)).is_err()
            || c.send(&Frame::Facts(Box::new(self.facts.clone()))).is_err()
        {
            return;
        }
        let mut silent = false;
        // 不回话的那几趟（`cancel` 时照真节点各回一帧 stopped）
        let mut quiet: Vec<u64> = Vec::new();
        let mut hangup = false;
        // 在收 feed 的那一个 fetch：帧本身 · 各份收到的字节 · 收完了几份 · 送的那头说的送不成
        let mut fed: Option<(devsched_wire::Fetch, Vec<Vec<u8>>, Option<String>)> = None;
        // 环境作业 · 下档跑着时收到的别的帧：跑完了照收到的先后处理
        let mut pending: VecDeque<Recv> = VecDeque::new();
        loop {
            // 跟真节点一样：过了心跳时限收不到东西就断
            let next = match pending.pop_front() {
                Some(r) => r,
                None => c.recv_timeout(Duration::from_secs(self.heartbeat_timeout_s)),
            };
            match next {
                // 环境作业（对账 · 补装 · 删）：照真节点在 `<根>/env` 里跑完的样子回，报这台的能力；不记进交到的作业，另记一份
                Recv::Frame(Frame::Job(j)) if j.tree.is_empty() => {
                    env_log.lock().unwrap().push((host.clone(), (*j).clone()));
                    let (data, code) = match &self.sh_root {
                        Some(root) => {
                            let envd = root.join("env");
                            let _ = std::fs::create_dir_all(&envd);
                            let mut path = j.path.join(":");
                            path.push(':');
                            path.push_str(&std::env::var("PATH").unwrap_or_default());
                            let o = answering_beats(
                                &mut c,
                                &facts,
                                &beats,
                                silent,
                                &mut pending,
                                || {
                                    std::process::Command::new(&j.argv[0])
                                        .args(&j.argv[1..])
                                        .current_dir(&envd)
                                        .envs(&j.env)
                                        .env("PATH", path)
                                        .output()
                                        .unwrap()
                                },
                            );
                            let mut d = String::from_utf8_lossy(&o.stdout).to_string();
                            d.push_str(&String::from_utf8_lossy(&o.stderr));
                            (d, o.status.code())
                        }
                        None => (
                            self.caps.iter().map(|n| format!("cap {n}\n")).collect(),
                            Some(0),
                        ),
                    };
                    let _ = c.send(&Frame::Out(Out {
                        job: j.job,
                        stream: Stream::Stdout,
                        data,
                    }));
                    let _ = c.send(&Frame::Exit(Exit {
                        job: j.job,
                        code,
                        stop: StopReason::Done,
                        breach: None,
                        cpu_ms: None,
                        mem_mib: None,
                        threads: None,
                    }));
                }
                Recv::Frame(Frame::Job(j)) => {
                    let id = j.job;
                    log.lock().unwrap().push((host.clone(), *j));
                    match &self.reply {
                        Reply::Drop => return,
                        Reply::Silent => {
                            silent = true;
                            quiet.push(id);
                        }
                        Reply::Deaf => silent = true,
                        Reply::Hangup => {
                            silent = true;
                            hangup = true;
                        }
                        Reply::Exit {
                            outs,
                            code,
                            stop,
                            breach,
                        } => {
                            for (s, d) in outs {
                                let _ = c.send(&Frame::Out(Out {
                                    job: id,
                                    stream: *s,
                                    data: d.clone(),
                                }));
                            }
                            let _ = c.send(&Frame::Exit(Exit {
                                job: id,
                                code: *code,
                                stop: *stop,
                                breach: *breach,
                                cpu_ms: self.usage.map(|u| u.0),
                                mem_mib: self.usage.map(|u| u.1),
                                threads: self.usage.map(|u| u.2),
                            }));
                        }
                    }
                }
                Recv::Frame(Frame::Beat) if !silent => {
                    beats.fetch_add(1, Ordering::SeqCst);
                    let _ = c.send(&Frame::Facts(Box::new(facts.clone())));
                }
                // 删一项缓存：记成 `cache:<项名>`（跟删树分得开）；busy 里写着那一项 ⇒ 回在用、不删
                Recv::Frame(Frame::CleanCache(k)) => {
                    if self.busy.contains(&k.name) {
                        let _ = c.send(&Frame::Error(devsched_wire::ErrorFrame {
                            job: None,
                            msg: format!("缓存 {} 有作业或服务在用，不删", k.name),
                        }));
                    } else {
                        cleaned
                            .lock()
                            .unwrap()
                            .push((host.clone(), format!("cache:{}", k.name)));
                    }
                }
                Recv::Frame(Frame::Clean(k)) => {
                    if self.busy.contains(&k.tree) {
                        let _ = c.send(&Frame::Error(devsched_wire::ErrorFrame {
                            job: None,
                            msg: format!("{}/{} 有作业正在运行，不删除", k.project, k.tree),
                        }));
                    } else {
                        cleaned
                            .lock()
                            .unwrap()
                            .push((host.clone(), tagged(&k.project, &k.tree)));
                    }
                }
                // 自己下：记成 `fetch:<目录名>`；照真节点用同一个库下进沙箱根，或回设好的那一句。
                // feed：记成 `feed:<目录名>`，字节等 feed 帧送齐了再照同一个库核 · 解（下不成只对自己下的那一路）
                Recv::Frame(Frame::Fetch(f)) => {
                    let tag = if f.feed { "feed" } else { "fetch" };
                    cleaned
                        .lock()
                        .unwrap()
                        .push((host.clone(), format!("{tag}:{}", f.dir)));
                    for a in &f.archives {
                        cleaned
                            .lock()
                            .unwrap()
                            .push((host.clone(), format!("fetchurl:{}", a.url)));
                    }
                    if f.feed {
                        fed = Some((f, vec![Vec::new()], None));
                        continue;
                    }
                    let error = match (&self.fetch_fail, &self.sh_root) {
                        (Some(why), _) => Some(why.clone()),
                        (_, Some(root)) => {
                            answering_beats(&mut c, &facts, &beats, silent, &mut pending, || {
                                devsched_fetch::fetch_into(
                                    &f.archives,
                                    &root.join(devsched_wire::ENV_DIR).join(&f.dir),
                                )
                            })
                            .err()
                        }
                        (_, None) => Some("假节点没有根，下不了".into()),
                    };
                    let _ = c.send(&Frame::Fetched(devsched_wire::Fetched { id: f.id, error }));
                }
                Recv::Frame(Frame::Feed(p)) => {
                    let Some((f, parts, why)) = fed.as_mut().filter(|(f, ..)| f.id == p.id) else {
                        continue;
                    };
                    parts
                        .last_mut()
                        .unwrap()
                        .extend(devsched_wire::b64_decode(&p.data).expect("feed 帧是 base64"));
                    match p.end.as_deref() {
                        None => continue,
                        Some("") => parts.push(Vec::new()),
                        Some(w) => *why = Some(w.to_string()),
                    }
                    if why.is_none() && parts.len() <= f.archives.len() {
                        continue;
                    }
                    let (f, parts, why) = fed.take().unwrap();
                    let mut next = parts.into_iter();
                    let error = match &self.sh_root {
                        Some(root) => {
                            answering_beats(&mut c, &facts, &beats, silent, &mut pending, || {
                                devsched_fetch::fetch_into_with(
                                    &f.archives,
                                    &root.join(devsched_wire::ENV_DIR).join(&f.dir),
                                    |_| {
                                        let b = next.next().unwrap_or_default();
                                        // 送的那头送不成：这一份照真节点读到那一句为止
                                        let tail: Box<dyn std::io::Read> = match &why {
                                            Some(w) => Box::new(Failing(w.clone())),
                                            None => Box::new(std::io::empty()),
                                        };
                                        Ok(Box::new(std::io::Read::chain(
                                            std::io::Cursor::new(b),
                                            tail,
                                        )))
                                    },
                                )
                            })
                            .err()
                        }
                        None => Some("假节点没有根，下不了".into()),
                    };
                    let _ = c.send(&Frame::Fetched(devsched_wire::Fetched { id: f.id, error }));
                }
                // 跟真节点一样：取消 ⇒ 这条连接上没回话的那几趟各回一帧 stopped
                Recv::Frame(Frame::Cancel) => {
                    cancels.fetch_add(1, Ordering::SeqCst);
                    if hangup {
                        return;
                    }
                    for job in quiet.drain(..) {
                        let _ = c.send(&Frame::Exit(Exit {
                            job,
                            code: None,
                            stop: StopReason::Stopped,
                            breach: None,
                            cpu_ms: None,
                            mem_mib: None,
                            threads: None,
                        }));
                    }
                }
                // 跟真节点一样：停作业 ⇒ 回 stopped 的退出帧
                Recv::Frame(Frame::Stop(s)) => {
                    stops.fetch_add(1, Ordering::SeqCst);
                    let _ = c.send(&Frame::Exit(Exit {
                        job: s.job,
                        code: None,
                        stop: StopReason::Stopped,
                        breach: None,
                        cpu_ms: None,
                        mem_mib: None,
                        threads: None,
                    }));
                }
                Recv::Frame(_) | Recv::Bad(_) => {}
                Recv::Timeout | Recv::Closed => return,
            }
        }
    }
}

/// 假节点做一件要些时候的事（环境作业的 `sh` · 下档 · 解包）时照真节点的样子守着连接：真节点那些在别的进程 · 线程里跑，
/// 连接上照常收帧、心跳照答（`serve.rs` 收 `Beat` 回事实帧），调度端等它时按 `beat × 3 ＋ 1 秒` 收不到帧判断了。
/// 这里 `work` 在旁边一条线程上跑，服务线程收到心跳照答（`silent` 的不答，同主循环），别的帧排进 `pending`、做完照先后处理。
fn answering_beats<R: Send>(
    c: &mut MemConn,
    facts: &Facts,
    beats: &AtomicUsize,
    silent: bool,
    pending: &mut VecDeque<Recv>,
    work: impl FnOnce() -> R + Send,
) -> R {
    std::thread::scope(|s| {
        let h = s.spawn(work);
        let mut closed = false;
        while !h.is_finished() {
            if closed {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            match c.recv_timeout(Duration::from_millis(5)) {
                Recv::Frame(Frame::Beat) if !silent => {
                    beats.fetch_add(1, Ordering::SeqCst);
                    let _ = c.send(&Frame::Facts(Box::new(facts.clone())));
                }
                Recv::Frame(Frame::Beat) | Recv::Timeout => {}
                Recv::Closed => {
                    closed = true;
                    pending.push_back(Recv::Closed);
                }
                r => pending.push_back(r),
            }
        }
        h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
    })
}

/// 假连接器：每台一份假节点（一串的话一次连接用掉一个，最后一个一直用）；没写的台连接不成。
#[derive(Default)]
pub struct FakeConnector {
    pub nodes: Mutex<BTreeMap<String, Vec<Node>>>,
    /// 交到各台的作业（台, 作业帧）
    pub jobs: Arc<Mutex<Vec<(String, Job)>>>,
    /// 交到各台的环境作业（对账 · 补装 · 删：树为空的那几趟）
    pub env_jobs: Arc<Mutex<Vec<(String, Job)>>>,
    /// 连过几次（台）
    pub opened: Mutex<Vec<String>>,
    /// 这几台在本机这边就起不了连接（`open` 报错）
    pub refuse: Mutex<std::collections::BTreeSet<String>>,
    /// 各台假节点一共收到几次心跳
    pub beats: Arc<AtomicUsize>,
    /// 各台假节点照 clean 删掉的树（台, 树），按先后
    pub cleaned: Arc<Mutex<Vec<(String, String)>>>,
    /// 各台假节点一共收到几次停作业
    pub stops: Arc<AtomicUsize>,
    /// 各台假节点一共收到几次取消（`cancel`）
    pub cancels: Arc<AtomicUsize>,
}

impl FakeConnector {
    pub fn with(nodes: &[(&str, Node)]) -> FakeConnector {
        let f = FakeConnector::default();
        for (h, n) in nodes {
            f.nodes
                .lock()
                .unwrap()
                .entry(h.to_string())
                .or_default()
                .push(n.clone());
        }
        f
    }
    pub fn job_hosts(&self) -> Vec<String> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .map(|(h, _)| h.clone())
            .collect()
    }
}

impl Connector for FakeConnector {
    fn open(&self, host: &Host) -> io::Result<Box<dyn Conn>> {
        self.opened.lock().unwrap().push(host.name.clone());
        if self.refuse.lock().unwrap().contains(&host.name) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "假的：本机起不了 ssh",
            ));
        }
        let node = {
            let mut m = self.nodes.lock().unwrap();
            let Some(list) = m.get_mut(&host.name) else {
                // 连接不成：跟 ssh 连接不成一样，起得来、一帧不回就断
                let (mine, theirs) = MemConn::pair();
                drop(theirs);
                return Ok(Box::new(mine));
            };
            if list.len() > 1 {
                list.remove(0)
            } else {
                list[0].clone()
            }
        };
        let (mine, theirs) = MemConn::pair();
        let log = self.jobs.clone();
        let env_log = self.env_jobs.clone();
        let name = host.name.clone();
        let beats = self.beats.clone();
        let cleaned = self.cleaned.clone();
        let stops = self.stops.clone();
        let cancels = self.cancels.clone();
        std::thread::spawn(move || {
            node.serve(theirs, name, log, env_log, beats, cleaned, stops, cancels)
        });
        Ok(Box::new(mine))
    }
}

/// 删掉的树：假树的项目（alpha）照原样记，别的项目前面带上项目名，一眼认得出。
fn tagged(project: &str, tree: &str) -> String {
    if project == "alpha" {
        tree.to_string()
    } else {
        format!("{project}/{tree}")
    }
}

/// 假送源码：记下送去哪台，按设定成败。
#[derive(Default)]
pub struct FakeSync {
    pub fail: Mutex<Option<SyncError>>,
    pub sent: Mutex<Vec<(String, String)>>,
    /// 送的时候等这个计数到这个数才算送完（像送得久：让调度端在送的期间照发心跳）
    pub until_beats: Mutex<Option<(Arc<AtomicUsize>, usize)>>,
    /// 送的时候 panic
    pub panic: Mutex<bool>,
    /// 送源码要那台报的能力（真的 rsync 那一路要 `rsync`）
    pub needs: Mutex<Option<&'static str>>,
    /// 各台上各项目底下有哪几项（台 → 项目 → 名字；列树时照它回；没写的台列出来是空的）
    pub trees: Mutex<BTreeMap<String, BTreeMap<String, Vec<String>>>>,
    /// 「那台的远端树」：拉回时从这里照点名拷进暂存（没写 ⇒ 什么都没有）
    pub remote_tree: Mutex<Option<PathBuf>>,
    /// 拉回过的台
    pub pulled: Mutex<Vec<String>>,
    /// 下一回拉回照这个失败（用一次）
    pub pull_fail: Mutex<Option<SyncError>>,
}

impl FakeSync {
    /// 那台 `<根>/projects/<项目>/` 下有这几项。
    pub fn put_trees(&self, host: &str, project: &str, names: Vec<String>) {
        self.trees
            .lock()
            .unwrap()
            .entry(host.to_string())
            .or_default()
            .insert(project.to_string(), names);
    }
}

impl Syncer for FakeSync {
    fn sync(&self, host: &Host, plan: &Plan, rw: &Rewriter) -> Result<(), SyncError> {
        self.sent
            .lock()
            .unwrap()
            .push((host.name.clone(), rw.remote_tree(plan)));
        if let Some((n, want)) = self.until_beats.lock().unwrap().clone() {
            let t = std::time::Instant::now();
            while n.load(Ordering::SeqCst) < want && t.elapsed() < devsched_wire::WALL_CEILING {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if *self.panic.lock().unwrap() {
            panic!("假的：送源码 panic");
        }
        match self.fail.lock().unwrap().take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
    fn needs(&self) -> Option<&'static str> {
        *self.needs.lock().unwrap()
    }
    fn trees(
        &self,
        host: &Host,
        _projects_dir: &str,
    ) -> Result<BTreeMap<String, Vec<String>>, String> {
        Ok(self
            .trees
            .lock()
            .unwrap()
            .get(&host.name)
            .cloned()
            .unwrap_or_default())
    }
    fn pull(
        &self,
        host: &Host,
        plan: &Plan,
        _rw: &Rewriter,
        stage: &Path,
    ) -> Result<(), SyncError> {
        self.pulled.lock().unwrap().push(host.name.clone());
        if let Some(e) = self.pull_fail.lock().unwrap().take() {
            return Err(e);
        }
        let Some(remote) = self.remote_tree.lock().unwrap().clone() else {
            return Ok(());
        };
        let p = plan.project.as_ref().unwrap();
        // 照 rsync -R 的样子：点名的每一项（文件或整个目录）原样落进暂存的同一相对位置；那台没有的不拉
        for item in p.list("pull").into_iter().chain(p.list("pulldirs")) {
            copy_all(&remote.join(&item), &stage.join(&item));
        }
        Ok(())
    }
}

fn copy_all(src: &Path, dst: &Path) {
    if src.is_dir() {
        for p in entries_of(src) {
            copy_all(&p, &dst.join(p.file_name().unwrap()));
        }
    } else if src.is_file() {
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::copy(src, dst).unwrap();
    }
}

/// 假本机那一支：记下起了什么，按设定回。
#[derive(Default)]
pub struct FakeLocal {
    pub outcomes: Mutex<Vec<LocalOutcome>>,
    pub runs: Mutex<Vec<(String, u32, Vec<String>)>>,
}

impl LocalRun for FakeLocal {
    fn run(&self, host: &Host, plan: &Plan, slot: u32) -> LocalOutcome {
        self.runs
            .lock()
            .unwrap()
            .push((host.name.clone(), slot, plan.argv.clone()));
        let mut o = self.outcomes.lock().unwrap();
        if o.is_empty() {
            LocalOutcome::Exit(0)
        } else {
            o.remove(0)
        }
    }
}

/// 树根在 `root`、项目叫 alpha 的一趟（不要能力、能出本机）。
pub fn plan_in(root: &Path, argv: &[&str]) -> Plan {
    Plan {
        project: Some(Project {
            name: "alpha".into(),
            keys: BTreeMap::new(),
        }),
        root: root.to_path_buf(),
        tree: crate::plan::tree_name(root),
        cwd: root.to_path_buf(),
        rel: String::new(),
        argv: argv.iter().map(|s| s.to_string()).collect(),
        needs: Default::default(),
        own: false,
        local: None,
        cpus: 1,
        mem: 1.0,
        disk: 0.0,
        fallback: None,
        timeout: None,
        wait: None,
        long: false,
        prio: false,
        targets: Vec::new(),
        vars: Vars::new(),
    }
}
