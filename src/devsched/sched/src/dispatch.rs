//! 派活：一圈一圈挑台、拿位、连上、过门槛、交作业、收输出、收尾。
//!
//! 失败三类：本机准备没成（不冷那台，这一趟改只本机）· 远端连接不成（凡经 `remote_fail` 的：连接不成 · 推节点程序 ·
//! 送源码 · 拉回在那台那边没成 · 半路断 · 心跳断 · 节点停了作业 · 协议指纹不同：冷那台 5 分钟、冷却记 `down`、回队里，
//! 预留着它的号换台）·
//! 远端跑红（命令自己的退出码）。节点报的停因：撞停线 · 线程上限 ⇒ 回队里、冷 60 秒；起不了进程 ⇒ 回队里、冷 5 分钟；
//! 临时目录路径超长 ⇒ 这一趟不再派那台、回队里、不冷。
//! 状态目录里该记的（对账结果 · 冷却）记不下 ⇒ 照实说、记一行、这一趟不再派那台（不然每圈都重连它）。

use crate::config::{Config, Host, Way};
use crate::env::carried;
use crate::environ::{self, Decl, TripEnv};
use crate::gate::{gate, local_facts, too_big, Deny, Want};
use crate::plan::{need_name, unmet, wants_cap, Limit, LimitFrom, Plan};
use crate::queue::{EnvCaps, HostView, State, Ticket};
use crate::rewrite::{rel_for_job, Pending, Rewriter};
use devsched_wire::conn::{ChildConn, Conn, Recv};
use devsched_wire::guard::q;
use devsched_wire::{Frame, Hello, Job, StopReason, Stream};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// 调度自己的退出码：本机准备不成。
pub const EXIT_LOCAL_PREP: i32 = 78;
/// 调度自己的退出码：超时（排队过了排队上限，或整趟跑过了整趟时限；两样从哪来见 [`wait_limit_from`] · [`trip_limit_from`]）。
pub const EXIT_TIMEOUT: i32 = 124;
/// 调度自己的退出码：调用方没了（排着的交回号；远端跑着的停了作业）。
pub const EXIT_CALLER_GONE: i32 = 125;
/// 排队最多等多久的默认（秒）：申请 `wait=` ＞ 项目配置 `wait_s` ＞ 这个。
pub const WAIT_DEFAULT: u64 = 3600;
/// 整趟时限的默认（秒）：申请 `timeout=` ＞ 项目配置 `timeout_s` ＞ 主机表那一行 `timeout_s=` ＞ 这个。
pub const TRIP_LIMIT_DEFAULT: u64 = 7200;
/// 每台每项目留几棵远端树的默认（主机表 `trees` 没写时）。
pub const DEFAULT_TREES: i64 = 10;
/// 一趟最多删几棵远端树 · 几项缓存（每删一样等节点回一次心跳，一趟拖不长）。
pub const MAX_CLEAN_PER_TRIP: usize = 4;
/// 每台缓存（`<根>/cache/`）合计上限的默认，G（主机表 `cache` 没写时）。
pub const DEFAULT_CACHE_G: f64 = 50.0;
/// 一棵树的环境记录至少多久重写一遍（记的项没变也写）。
pub const ENV_REFS_EVERY: Duration = Duration::from_secs(24 * 3600);

/// 这一趟最多跑多久。
pub fn trip_limit(h: &Host, plan: &Plan) -> Duration {
    trip_limit_from(h, plan).dur()
}

/// 这一趟在那台最多跑多久、从哪来：申请（`timeout=`，调用方 ＞ 默认表那几行）＞ 项目配置 `timeout_s` ＞ 主机表那一行 `timeout_s=` ＞ [`TRIP_LIMIT_DEFAULT`]。
pub fn trip_limit_from(h: &Host, plan: &Plan) -> Limit {
    plan.timeout
        .unwrap_or_else(|| project_trip_limit(h, plan.project.as_ref()))
}

/// 一个项目的一趟在那台最多跑多久，不看这一趟的申请：判树与缓存「一趟时限之内用过」、补装环境的时限用它（一趟申请写的时限只管它自己那一趟作业）。
pub fn trip_limit_of(h: &Host, project: Option<&crate::config::Project>) -> Duration {
    project_trip_limit(h, project).dur()
}

/// 项目配置 `timeout_s` ＞ 主机表那一行 `timeout_s=` ＞ [`TRIP_LIMIT_DEFAULT`]。
fn project_trip_limit(h: &Host, project: Option<&crate::config::Project>) -> Limit {
    project
        .and_then(|p| p.get("timeout_s").trim().parse::<u64>().ok())
        .map(|s| Limit::new(s, LimitFrom::Project))
        .or_else(|| {
            h.num("timeout_s")
                .map(|n| Limit::new(n.max(0) as u64, LimitFrom::Hosts))
        })
        .unwrap_or(Limit::new(TRIP_LIMIT_DEFAULT, LimitFrom::Default))
}

/// 这一趟最多排多久、从哪来：申请（`wait=`）＞ 项目配置 `wait_s` ＞ [`WAIT_DEFAULT`]。
pub fn wait_limit_from(plan: &Plan) -> Limit {
    plan.wait.unwrap_or_else(|| {
        plan.project
            .as_ref()
            .and_then(|p| p.get("wait_s").trim().parse::<u64>().ok())
            .map(|s| Limit::new(s, LimitFrom::Project))
            .unwrap_or(Limit::new(WAIT_DEFAULT, LimitFrom::Default))
    })
}

/// 这一趟排多少分钟没派出去就落本机：申请写的（`fallback=<分钟>`）＞ 主机表本机那一行的；都没写 ⇒ None（本机就是排在后面的一台）。
fn fallback_min(h: &Host, plan: &Plan) -> Option<i64> {
    plan.fallback.map(i64::from).or_else(|| h.num("fallback"))
}

/// 能出本机的号按排队时长落到本机（远端还接得了、写了 fallback）⇒ 只用本机最后一个位：
/// 同一时刻至多一趟这样落下来，别的位留给只本机的。
fn falls_back_to_last_slot(
    h: &Host,
    plan: &Plan,
    remote_capable: bool,
    remotes_ruled_out: bool,
) -> bool {
    remote_capable && !remotes_ruled_out && fallback_min(h, plan).is_some()
}

/// 等同一棵树的另一段往同一台送树，最多等这么久（送目录那一路的时限）。
pub const SEND_WAIT: Duration = Duration::from_secs(30 * 60);
/// 冷多久（秒）。
pub const COOL_DOWN: u64 = 300;
pub const COOL_BREACH: u64 = 60;
pub const COOL_SPAWN: u64 = 300;
/// 状态目录 `log/` 下远端输出原文（`<号>.<台>.raw`）的总量上限：每趟写完从最旧的删到这以内。
pub const RAW_LOG_CAP: u64 = 50 << 20;
pub const COOL_GATE: u64 = 30;
/// 上回连上时的资源事实多久之内作数：作数的照它判装不装得下（不连那台）；过了就连一回再量。
pub const SEEN_FRESH: Duration = Duration::from_secs(30);
/// 排过这么多分钟还没派出去 ⇒ 预留一台（主机表本机那一行 `reserve=<分钟>` 改）。
pub const RESERVE_AFTER_MIN: i64 = 10;

/// 怎么连上一台。
pub trait Connector {
    fn open(&self, host: &Host) -> io::Result<Box<dyn Conn>>;
    /// 连上了却等不到 hello：下一趟重新推节点程序（这一构建推过的记录作废）。
    fn forget(&self, _host: &Host) {}
    /// hello 之后那台的记录作废了（根换过）：刚连上的这一构建照记推过。
    fn keep_pushed(&self, _host: &Host) {}
}

/// 真的：`ssh <去法> <根>/state/devsched-node-<协议指纹> --root <根>`（`<根>` ＝ 主机表 `base=`）；
/// 本机没记过推过这一版 ⇒ 先把本机的节点程序推过去（`push`）。
pub struct SshConnector<'a> {
    pub state: State,
    pub runner: &'a dyn crate::sync::Runner,
    /// 本机的节点程序（调度程序旁边的 `devsched-node`）
    pub node: std::path::PathBuf,
    /// 上回连那台之前认的构建（`push::ensure` 摘的那一份）：hello 之后作废 · 照记都用它，不另摘（免得中间本机重编过记错）
    pub build: std::sync::Mutex<Option<String>>,
}

/// 连那台、在那边跑那一版节点程序的命令数组：`args` 拿到 `(节点程序, 根)` 两个已加引号的，拼出整条命令
///（`trust=own` 的台，节点程序后面已带上 `--own`）；远端先过 `devsched_wire::guard` 那道查根的检查再 exec 它。
fn ssh_to(host: &Host, args: impl FnOnce(&str, &str) -> String) -> io::Result<Vec<String>> {
    let (mut v, base) = ssh_head(host)?;
    // 先在那台查根（别人抢建的根里的程序不 exec），过了再跑节点程序
    let mut node = q(&crate::push::remote_node(base));
    if host.own() {
        node.push_str(" --own");
    }
    let cmd = args(&node, &q(base));
    v.push(devsched_wire::guard::wrap(false, host.own(), base, &cmd));
    Ok(v)
}

/// ssh 那条命令数组。
pub fn ssh_argv(host: &Host) -> io::Result<Vec<String>> {
    ssh_to(host, |node, base| {
        let mut cmd = format!(
            "{node} --root {base} --on {}",
            q(&life_core::render(&host.on()))
        );
        // 主机表 `wrap=<命令数组，逗号分隔>`：节点当上主节点时把自己起在这个前缀后面
        if let Some(s) = host.opt("wrap").filter(|s| !s.is_empty()) {
            cmd.push_str(&format!(" --wrap {}", q(s)));
        }
        cmd
    })
}

/// `devsched --boot <台>` 的命令数组：主机表那一行 `boot=1` ⇒ `--boot on`，没写或 `boot=0` ⇒ `--boot off`。
pub fn boot_argv(host: &Host) -> io::Result<Vec<String>> {
    let what = if host.opt("boot") == Some("1") {
        "on"
    } else {
        "off"
    };
    ssh_to(host, |node, base| {
        format!("{node} --boot {what} --root {base}")
    })
}

/// 连那台的头一截：`ssh <选项…> <去法>` 与那台的根（主机表 `base=`）；本机那一行 · 没写根 ⇒ 用法错。
fn ssh_head(host: &Host) -> io::Result<(Vec<String>, &str)> {
    let Way::Ssh(dest) = &host.way else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "本机那一行不经 ssh",
        ));
    };
    let base = host
        .base()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut v = vec!["ssh".to_string()];
    v.extend(SSH_OPTS.iter().map(|s| s.to_string()));
    v.push(dest.clone());
    Ok((v, base))
}

/// 查残留在那台跑的那一段：标准输入收下节点程序，放进内存盘上一份只给自己的临时文件（`mktemp`：0600、不跟别人的同名文件），
/// 跑它（参数是 `sh -c` 后面那几个），退出码照它。`/dev/shm` 建不了 ⇒ 放 `/tmp`；放在 `/dev/shm` 却跑不了（126，挂成 noexec）⇒
/// 挪到 `/tmp` 再跑一回（先删 `/dev/shm` 那份，免得审计把它报成残留）。只用这两个有粘滞位的目录，不跟 `$TMPDIR`。
/// 退出 · 被 HUP INT TERM 打断都删掉临时文件；建不成 · 写不进 ⇒ 退 126。
const AUDIT_SH: &str = "u=;trap 'rm -f \"$t\" \"$u\"' EXIT;trap 'exit 129' HUP INT TERM;\
t=$(mktemp /dev/shm/devsched-audit.XXXXXX 2>/dev/null||mktemp /tmp/devsched-audit.XXXXXX)||exit 126;\
cat >\"$t\"&&chmod 700 \"$t\"||exit 126;\"$t\" \"$@\";r=$?;\
if [ $r = 126 ];then u=$(mktemp /tmp/devsched-audit.XXXXXX)&&cp \"$t\" \"$u\"&&rm -f \"$t\"&&chmod 700 \"$u\"||exit 126;\
\"$u\" \"$@\";r=$?;fi;exit $r";

/// `devsched --audit <台>` 的命令数组：本机的节点程序经标准输入送过去（[`AUDIT_SH`]），跑它的 `--audit --root <根>`（只读列残留）。
/// 跑的不是根里的程序：不过查根那道检查、不带 `--own`；审计程序不住在被审的根里，清干净的台退得出 0。
pub fn audit_argv(host: &Host) -> io::Result<Vec<String>> {
    let (mut v, base) = ssh_head(host)?;
    v.push(format!(
        "sh -c {} devsched --audit --root {}",
        q(AUDIT_SH),
        q(base)
    ));
    Ok(v)
}

/// 连编译节点与 rsync 共用的 ssh 选项。
pub const SSH_OPTS: &[&str] = &[
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=10",
    "-o",
    "ServerAliveInterval=15",
    "-o",
    "ServerAliveCountMax=4",
];

impl Connector for SshConnector<'_> {
    fn open(&self, host: &Host) -> io::Result<Box<dyn Conn>> {
        let argv = ssh_argv(host)?;
        if let Ok(base) = host.base() {
            let wipe = life_core::Watch::new(host.on())
                .soonest(life_core::Kind::Idle, life_core::Level::Wipe)
                .map(Duration::from_secs_f64);
            // 根换了 · 闲到点已清：那台的推送 · 环境记录不作数，照常推 · 补装
            let _ = self.state.check_root(&host.name, base, wipe);
        }
        let build =
            crate::push::ensure(host, &self.state, self.runner, &self.node).map_err(push_error)?;
        if let Ok(mut b) = self.build.lock() {
            *b = build;
        }
        Ok(Box::new(ChildConn::spawn(&argv)?))
    }

    fn forget(&self, host: &Host) {
        if let Some(b) = self.build.lock().ok().and_then(|b| b.clone()) {
            self.state.forget_pushed(&host.name, &b);
        }
    }

    fn keep_pushed(&self, host: &Host) {
        if let Some(b) = self.build.lock().ok().and_then(|b| b.clone()) {
            self.state.set_pushed(&host.name, &b);
        }
    }
}

/// 推不过去节点程序折成连接器的错：本机这边的照本机准备没成；那台那边的（ssh 不通 · 超时）报远端连接不成（`HostUnreachable`）。
fn push_error(e: SyncError) -> io::Error {
    match e {
        SyncError::Local(s) => io::Error::other(format!("无法推送节点程序：{s}")),
        SyncError::Remote(s) => io::Error::new(
            io::ErrorKind::HostUnreachable,
            format!("无法推送节点程序：{s}"),
        ),
    }
}

/// 传输源码失败：本机这边 · 远端那边。
#[derive(Debug, Clone, PartialEq)]
pub enum SyncError {
    Local(String),
    Remote(String),
}

pub trait Syncer {
    fn sync(&self, host: &Host, plan: &Plan, rw: &Rewriter) -> Result<(), SyncError>;
    /// 送源码要那台报的一项能力（真的 rsync 那一路要 `rsync`：节点只在版本够时报）。
    fn needs(&self) -> Option<&'static str> {
        None
    }
    /// 那台 `<projects_dir>/` 下每个项目目录里有哪几项（项目 → 名字原样，调度端自己挑哪些算树）；列不了 ⇒ `Err(为什么)`。
    /// 默认列出来是空的（不删）。
    fn trees(
        &self,
        _host: &Host,
        _projects_dir: &str,
    ) -> Result<BTreeMap<String, Vec<String>>, String> {
        Ok(BTreeMap::new())
    }
    /// 项目点名的几处（`pull` · `pulldirs`）从那台的远端树拉进本机暂存 `stage`（同树根的相对布局；那台没有的不拉）。
    fn pull(
        &self,
        _host: &Host,
        _plan: &Plan,
        _rw: &Rewriter,
        _stage: &Path,
    ) -> Result<(), SyncError> {
        Err(SyncError::Local("这条连接无法拉回文件".into()))
    }
}

/// 这一趟排除了的台 → 为什么（号上的「在等什么」照抄）。
type Excluded = BTreeMap<String, String>;

/// 对账没成。
enum Recon {
    /// 连接断了 · 节点没回（算那台的）
    Lost(String),
    /// 另一个作业正在给该机器补装
    Busy,
    /// 补不齐（照实报、这一趟不派那台）
    Short(String),
}

/// 收尾那一行带的实测：` · 核 <平均几核> · 内存 <峰值>G · 线程 <峰值>`（量到哪样写哪样；`status::usual` 照它算同类的）。
fn measured_words(
    cpu_ms: Option<u64>,
    mem_mib: Option<u64>,
    threads: Option<u64>,
    ran_s: u64,
) -> String {
    let mut s = String::new();
    if let Some(ms) = cpu_ms {
        s.push_str(&format!(
            " · 核 {:.1}",
            ms as f64 / 1000.0 / ran_s.max(1) as f64
        ));
    }
    if let Some(m) = mem_mib {
        s.push_str(&format!(" · 内存 {:.1}G", m as f64 / 1024.0));
    }
    if let Some(t) = threads {
        s.push_str(&format!(" · 线程 {t}"));
    }
    s
}

/// 本进程收过的子进程累计用掉的 CPU 毫秒（`getrusage(RUSAGE_CHILDREN)`）：本机那一支跑一趟前后各取一次，差是这一趟的。
fn children_cpu_ms() -> Option<u64> {
    // SAFETY: getrusage 只写我们给的结构
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut r) } != 0 {
        return None;
    }
    let ms = |t: libc::timeval| t.tv_sec as u64 * 1000 + t.tv_usec as u64 / 1000;
    Some(ms(r.ru_utime) + ms(r.ru_stime))
}

/// 那台自己下不成时本机这头：照先后读每份档的字节（`devsched_fetch::source`，只在内存里过一截、不落盘），
/// 一截一帧 feed 交给 `tx`；一份读完补一帧 `end = ""`，读不来 ⇒ 一帧 `end = 为什么`、不再读。收的那头没了就停。
fn feed_bytes(
    id: u64,
    archives: &[environ::Archive],
    tx: &std::sync::mpsc::SyncSender<devsched_wire::Feed>,
) {
    use std::io::Read;
    let frame = |data: &[u8], end: Option<String>| devsched_wire::Feed {
        id,
        data: devsched_wire::b64_encode(data),
        end,
    };
    for a in archives {
        let mut src = match devsched_fetch::source(a) {
            Ok(s) => s,
            Err(why) => {
                let _ = tx.send(frame(&[], Some(why)));
                return;
            }
        };
        let mut buf = vec![0u8; devsched_wire::FEED_CHUNK];
        loop {
            // 攒满一截再发（帧少些）；读到头 ⇒ 带着剩下的那截收这一份
            let mut n = 0;
            let got = loop {
                match src.read(&mut buf[n..]) {
                    Ok(0) => break Ok(true),
                    Ok(k) => {
                        n += k;
                        if n == buf.len() {
                            break Ok(false);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => break Err(format!("本机也无法下载 {}：{e}", a.url)),
                }
            };
            let f = match got {
                Ok(true) => frame(&buf[..n], Some(String::new())),
                Ok(false) => frame(&buf[..n], None),
                Err(why) => frame(&[], Some(why)),
            };
            let stop = f.end.as_deref().is_some_and(|e| !e.is_empty());
            let done = f.end.is_some();
            if tx.send(f).is_err() || stop {
                return;
            }
            if done {
                break;
            }
        }
    }
}

/// 本机探能力整段至多跑这么久（过了当都合不上、整组停掉）。
const LOCAL_PROBE_LIMIT: Duration = Duration::from_secs(30);

/// 本机缺这一趟要的哪几样能力：声明里报它们的那几项的探针在本机（树根、调度进程的环境）跑一回，合不上的就是缺的；
/// 声明里没有哪项报的看不出、不算缺。起不来 · 过了 [`LOCAL_PROBE_LIMIT`] ⇒ 声明了的都当缺。
fn local_lack_of(plan: &Plan, decl: &Decl) -> BTreeSet<String> {
    let names: BTreeSet<&str> = decl
        .items
        .iter()
        .flat_map(|it| it.caps.iter().map(|(c, _)| c.as_str()))
        .collect();
    let declared: BTreeSet<String> = plan
        .needs
        .iter()
        .filter(|w| names.contains(need_name(w)))
        .cloned()
        .collect();
    if declared.is_empty() {
        return declared;
    }
    let seen = run_local_probe(&plan.root, &decl.probe_script(&plan.needs))
        .map(|out| environ::parse_check(&out))
        .unwrap_or_default();
    unmet(&declared, &seen.caps, &seen.vals)
}

/// 在 `dir` 里起 `sh -c script`（自己一个进程组），至多等 [`LOCAL_PROBE_LIMIT`]；返回标准输出，过时 · 起不来 ⇒ None。
fn run_local_probe(dir: &Path, script: &str) -> Option<String> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let mut so = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        let _ = tx.send(s);
    });
    let t0 = Instant::now();
    let pgid = child.id() as i32;
    // SAFETY: 只给自己起的那个进程组发信号
    let kill = || unsafe { libc::kill(-pgid, libc::SIGKILL) };
    loop {
        match child.try_wait() {
            // 退了也等标准输出读完，探针留在后台、攥着输出的照样到点整组停掉
            Ok(Some(_)) => {
                let left = LOCAL_PROBE_LIMIT.saturating_sub(t0.elapsed());
                return match rx.recv_timeout(left.max(Duration::from_millis(100))) {
                    Ok(s) => Some(s),
                    Err(_) => {
                        kill();
                        None
                    }
                };
            }
            Ok(None) if t0.elapsed() < LOCAL_PROBE_LIMIT => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// 从本机送档最慢按每秒这么多字节算时限（慢线路上的大包也送得完）。
const FEED_MIN_RATE: u64 = 64 * 1024;

/// 从本机送档那一段的时限：一趟时限与「这几份档的大小 ÷ [`FEED_MIN_RATE`]」取大（`file://` 读本机文件的大小；
/// `http(s)` 量不到、读不到的文件算 0）。
fn feed_limit(base: Duration, archives: &[environ::Archive]) -> Duration {
    let bytes: u64 = archives
        .iter()
        .filter_map(|a| a.url.strip_prefix("file://"))
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    base.max(Duration::from_secs(bytes / FEED_MIN_RATE))
}

/// 跑 `f` 的整段照发心跳（送大东西超过节点的心跳时限，节点那头先断了）。
fn beating<R>(conn: &mut dyn Conn, beat: Duration, f: impl FnOnce() -> R) -> R {
    let shared = std::sync::Mutex::new(conn);
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut last = Instant::now();
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20).min(beat));
                if last.elapsed() >= beat {
                    let _ = shared.lock().unwrap().send(&Frame::Beat);
                    last = Instant::now();
                }
            }
        });
        // f panic 了也要停掉心跳线程（不然 scope 等它、整个进程挂住）
        struct Done<'d>(&'d std::sync::atomic::AtomicBool);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _done = Done(&done);
        f()
    })
}

/// 作业帧的项目名（认不出项目的趟不出本机，这里只兜底）。
fn project_name(plan: &Plan) -> String {
    plan.project
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "_".into())
}

/// 这一趟这棵树在那台的根（`<根>/projects/<项目>/<树>`，与路径改写的树根同一个）：声明值里的 `{tree}`。
fn tree_root_on(node_root: &str, plan: &Plan) -> String {
    format!(
        "{}/projects/{}/{}",
        node_root.trim_end_matches('/'),
        project_name(plan),
        plan.tree
    )
}

/// 本机那一行这一趟依次试拿哪几个位。写盘超了预算的只拿第 1 个；能出本机的落下来只拿最后一个；
/// 主机表写了 `long=<N>`（0 < N < 位数）：长活（申请词 `long`；`long_unknown=1` 时认不出项目的树也算）只拿第 1～N 个，
/// 别的先拿 N 之后的、再拿前 N 个（短活不跟长活抢）；没写 ⇒ 1～位数依次试。
fn local_slot_order(h: &Host, plan: &Plan, over_budget: bool, fell_back: bool) -> Vec<u32> {
    let order: Vec<u32> = if over_budget {
        vec![1]
    } else {
        let cap = h
            .opt("long")
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|n| *n > 0 && *n < h.slots);
        let long = plan.long
            || (plan.project.is_none() && h.opt("long_unknown").is_some_and(|v| v.trim() == "1"));
        match cap {
            Some(n) if long => (1..=n).collect(),
            Some(n) => (n + 1..=h.slots).chain(1..=n).collect(),
            None => (1..=h.slots).collect(),
        }
    };
    if fell_back {
        order.into_iter().filter(|j| *j == h.slots).collect()
    } else {
        order
    }
}

/// 主机表那一行的 `ramdisk=<目录>:<G>`：(目录, G)；没写 · 写坏（不是绝对路径 · G 不是正数）⇒ None。
pub(crate) fn ramdisk_of(h: &Host) -> Option<(&str, f64)> {
    let (dir, g) = h.opt("ramdisk")?.trim().rsplit_once(':')?;
    let g: f64 = g.parse().ok().filter(|g: &f64| *g > 0.0)?;
    dir.starts_with('/').then_some((dir, g))
}

/// 挑台那一圈的先后：行序，`first` 那一台（同类同树上回落的远端，`status::last_host`）挪到最前；没有它 ⇒ 照行序。
fn prefer_first<'a>(hosts: &'a [Host], first: Option<&str>) -> Vec<&'a Host> {
    let mut v: Vec<&Host> = hosts.iter().collect();
    if let Some(i) = first.and_then(|f| v.iter().position(|h| h.name == f)) {
        let h = v.remove(i);
        v.insert(0, h);
    }
    v
}

/// 主机表那一行 `ramdisk=<目录>:<G>` ⇒ 这一趟的产物目录放内存盘：作业帧带目录 · 上限（MiB）· 产物目录
/// （相对那台 `<根>/projects/<项目>/` 的写法，照路径改写算）。没写 · 写坏 · 这一趟没有产物目录 ⇒ None。
fn ramdisk_for(
    h: &Host,
    plan: &Plan,
    rw: &Rewriter,
    node_root: &str,
) -> Option<devsched_wire::Ramdisk> {
    let (dir, g) = ramdisk_of(h)?;
    let base = format!(
        "{}/projects/{}/",
        node_root.trim_end_matches('/'),
        project_name(plan)
    );
    let builds: Vec<String> = plan
        .targets
        .iter()
        .filter_map(|t| {
            rw.out(&t.to_string_lossy())
                .strip_prefix(&base)
                .map(|r| r.trim_end_matches('/').to_string())
        })
        .filter(|r| devsched_wire::Ramdisk::build_ok(r))
        .collect();
    (!builds.is_empty()).then(|| devsched_wire::Ramdisk {
        dir: dir.trim_end_matches('/').to_string(),
        max: (g * 1024.0) as u64,
        builds,
    })
}

/// 输出末尾几行（报错时带上）。
/// 主机表那一行 `env_skip=<项名>,…`：那台不装的项（用户的策略，调度端只照项名比）。
fn skipped_items(h: &Host) -> BTreeSet<String> {
    h.opt("env_skip")
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// 这台要装的那一份声明：去掉 `env_skip` 写到的项（摘要随之不同）。
fn host_decl(h: &Host, decl: &Decl) -> Decl {
    decl.without(&skipped_items(h))
}

/// 这一趟要的能力里记下的结果没有的，有一样是那一趟用不着、先没装的项（`later`）报的 ⇒ 那台不算缺它，连上去补。
fn later_covers(c: &EnvCaps, decl: &Decl, needs: &BTreeSet<String>) -> bool {
    let lack = unmet(needs, &c.caps, &c.vals);
    !lack.is_empty()
        && decl
            .items
            .iter()
            .filter(|it| c.later.contains(&it.name))
            .any(|it| it.caps.iter().any(|(cap, _)| wants_cap(&lack, cap)))
}

/// 那台对一个没满足的申请词报了什么：报了值 ⇒ 「那台报 <能力> <值>」；报了这项能力、没报值（带比较的比不了）⇒ 「那台报了 <能力>、没报值」。
fn reported(w: &str, c: &EnvCaps) -> Option<String> {
    let n = need_name(w);
    match c.vals.get(n) {
        Some(v) => Some(format!("该机器报 {n} {v}")),
        None if c.caps.contains(n) => Some(format!("该机器报了 {n}，但未报值")),
        None => None,
    }
}

/// 没满足的申请词各说一句：「<申请词>：<那台报了什么>」；探针没合上 ⇒ 「<申请词>：<miss 那一句>」。
fn lack_words(lack: &BTreeSet<String>, c: &EnvCaps) -> Vec<String> {
    lack.iter()
        .filter_map(|w| match (reported(w, c), c.miss.get(need_name(w))) {
            (Some(r), _) => Some(format!("{w}：{r}")),
            (None, Some(m)) => Some(format!("{w}：{m}")),
            _ => None,
        })
        .collect()
}

fn tail(s: &str) -> String {
    let v: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    v[v.len().saturating_sub(5)..].join(" ⏎ ")
}

/// 本机那一支跑完的结果。
#[derive(Debug, Clone, PartialEq)]
pub enum LocalOutcome {
    Exit(i32),
    /// 撞了本机的停线（为什么）
    Breach(String),
    /// 起不来（为什么）
    CannotStart(String),
    /// 跑过了整趟时限（秒），已整组停掉
    Timeout(u64),
}

pub trait LocalRun {
    fn run(&self, host: &Host, plan: &Plan, slot: u32) -> LocalOutcome;
}

/// 各种时限（测试里调小）。
#[derive(Debug, Clone)]
pub struct Timing {
    /// 一圈之后歇多久
    pub poll: Duration,
    /// 心跳间隔
    pub beat: Duration,
    /// 连上之后等 hello 与资源事实多久
    pub hello: Duration,
    /// 排着每过这么久自己说一句在等什么
    pub nag: Duration,
    /// 主机表里按分钟写的数（`fallback`）一分钟算多久（测试里调短）
    pub minute: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            poll: Duration::from_secs(5),
            beat: Duration::from_secs(5),
            hello: Duration::from_secs(30),
            nag: STUCK_AFTER,
            minute: Duration::from_secs(60),
        }
    }
}

/// 排着过了这么久还没派出去 ⇒ 算卡住：自己印一句、`--status` 点名。
pub const STUCK_AFTER: Duration = Duration::from_secs(5 * 60);

enum Trip {
    Finished(i32),
    Requeue,
    LocalPrepFailed(String),
}

/// 这一趟不要了：调用方没了，或等远端作业时调度进程收到信号（信号号）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gone {
    Caller,
    Signal(i32),
}

/// 不要了的说法与退出码：调用方没了 ⇒ 125；收到信号 n ⇒ 128＋n。
fn gone_words(g: Gone) -> (String, i32) {
    match g {
        Gone::Caller => ("调用方已退出".to_string(), EXIT_CALLER_GONE),
        Gone::Signal(n) => (format!("收到信号 {n}"), 128 + n),
    }
}

/// 等远端作业那一截收到的 INT · TERM · HUP（0 ＝ 没收到）。
static CAUGHT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn catch(sig: libc::c_int) {
    CAUGHT.store(sig, std::sync::atomic::Ordering::SeqCst);
}

/// 等远端作业那一截收到过的信号（命令行那一份的 `gone` 照它报 [`Gone::Signal`]）。
pub fn caught() -> Option<i32> {
    match CAUGHT.load(std::sync::atomic::Ordering::SeqCst) {
        0 => None,
        n => Some(n),
    }
}

/// 装着时 INT · TERM · HUP 只记下（[`caught`]）、不当场死（原来忽略的照旧忽略）；放下时照原样装回。
struct CatchSignals([libc::sighandler_t; 3]);

impl CatchSignals {
    fn install() -> CatchSignals {
        CatchSignals(crate::local::hold_signals(
            catch as *const () as libc::sighandler_t,
        ))
    }
}

impl Drop for CatchSignals {
    fn drop(&mut self) {
        crate::local::release_signals(self.0);
    }
}

/// 调度端一趟。
pub struct Sched<'a> {
    pub cfg: Config,
    pub state: State,
    pub connector: &'a dyn Connector,
    pub syncer: &'a dyn Syncer,
    pub local: &'a dyn LocalRun,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    pub timing: Timing,
    /// 这一趟还要不要（命令行那一份：父进程换了 ⇒ 调用方没了；等远端作业时收到 INT · TERM · HUP ⇒ 收到信号）：
    /// 排队的每一圈、远端跑着的每一圈问一次
    pub gone: &'a dyn Fn() -> Option<Gone>,
    /// 本机今天写了多少字节（量不到 ⇒ None）：主机表本机那一行写了 `write_budget` 才问，每圈一次
    pub written_today: &'a dyn Fn() -> Option<u64>,
    /// 本进程收过的子进程累计交给块设备的写（字节；量不到 ⇒ None）：本机那一支跑一趟前后各问一次，差记进 `wbudget.jobs`
    pub child_written: &'a dyn Fn() -> Option<u64>,
}

/// 调度自己收尾的那一行的头（只有收尾才印它）。
pub const TAIL: &str = "[devsched]";
/// 途中的说明的头（跟收尾那一行分开：命令自己没往标准错误写东西时，末行也认不错）。
pub const NOTE: &str = "[devsched 途中]";

impl Sched<'_> {
    /// 调度自己收尾：标准错误末尾一行「[devsched] <类>：…」。
    fn say(&mut self, s: &str) {
        let _ = writeln!(self.err, "{TAIL} {s}");
        let _ = self.err.flush();
    }

    /// 途中说一句。
    fn note(&mut self, s: &str) {
        let _ = writeln!(self.err, "{NOTE} {s}");
        let _ = self.err.flush();
    }

    /// 本机那一行写了 `write_budget`（G/天）、今天写的超过它或量不到 ⇒ 说一句为什么；没写或没过 ⇒ None。
    fn over_write_budget(&self, h: &Host) -> Option<String> {
        let budget = h.opt("write_budget")?.trim().parse::<f64>().ok()?;
        let g = |b: u64| b as f64 / (1u64 << 30) as f64;
        match (self.written_today)() {
            None => Some(format!("今天的写盘量无法测量，按超过预算 {budget}G 处理")),
            Some(b) if g(b) > budget => Some(format!("今天写盘 {:.1}G 超过预算 {budget}G", g(b))),
            Some(_) => None,
        }
    }

    /// 这一趟派得了这台吗（信任 · 能力 · 冷着 · 这一趟排除了），挑台与算 fallback 都用这一份。
    fn remote_candidate(&self, h: &Host, plan: &Plan, decl: &Decl, excluded: &Excluded) -> bool {
        self.remote_why_not(h, plan, decl, excluded).is_none()
    }

    /// 这一趟此刻为什么派不了这台远端（派得了 ⇒ None）。挑台 · 算 fallback · 号上记的「在等什么」都照这一处。
    fn remote_why_not(
        &self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        excluded: &Excluded,
    ) -> Option<String> {
        if h.is_local() || h.slots == 0 {
            return Some("不是远程机器".into());
        }
        if plan.local.is_some() {
            return Some("本次作业只在本机运行".into());
        }
        if !crate::sync::may_send(h, plan) {
            return Some("该项目不调度到该机器".into());
        }
        if self.state.draining(&h.name) {
            return Some("不接新作业（drain）".into());
        }
        if self.state.cooling(&h.name) {
            // 冷着而上回连上时的事实过不了门槛 ⇒ 写门槛那一句（多半就是因为它冷的）
            let gate_why = self.state.seen(&h.name).and_then(|(f, _)| {
                gate(
                    h,
                    &f,
                    self.state.want(plan),
                    self.state.claimed(&h.name, ""),
                )
                .err()
                .map(|d| d.why().to_string())
            });
            return Some(gate_why.unwrap_or_else(|| "冷却中".into()));
        }
        if let Some(why) = excluded.get(&h.name) {
            return Some(format!("本次作业已排除该机器：{why}"));
        }
        if let Some(why) = h.only_for_why_not(&plan.needs, self.state.idle_s(&h.name)) {
            return Some(why);
        }
        let lack = |c: &EnvCaps| -> Option<String> {
            let lack: Vec<String> = unmet(&self.trip_needs(h, plan), &c.caps, &c.vals)
                .into_iter()
                .map(|w| match reported(&w, c) {
                    Some(r) => format!("{w}（{r}）"),
                    None if h.sandbox() == Some(w.as_str())
                        && !crate::plan::wants_cap(&plan.needs, &w) =>
                    {
                        format!("{w}（主机表 sandbox={w}）")
                    }
                    None => w,
                })
                .collect();
            (!lack.is_empty()).then(|| format!("缺少能力 {}", lack.join(",")))
        };
        let caps_why = match self.known_caps(h, plan, decl) {
            Some(c) => lack(&c),
            // 要对账、而另一趟正给那台补装：上回记下的能力够这一趟就照它去，不够就等它装完
            None if self.state.env_busy(&h.name)
                && self
                    .stale_caps_cover(h, plan, &host_decl(h, decl))
                    .is_none() =>
            {
                Some("正在补装环境".into())
            }
            None => None,
        };
        // 照上回连上时还作数的资源事实明摆着装不下 ⇒ 不连它（压力这类机器那一层的照连上那一下再判）
        caps_why.or_else(
            || match self.fit_seen(h, self.state.want(plan), Want::default()) {
                Some(Err(Deny::Fit(w))) => Some(w),
                _ => None,
            },
        )
    }

    /// 照上回连上时、还作数（[`SEEN_FRESH`]）的资源事实判这一趟（另扣 `extra`）装不装得下那台；没有作数的 ⇒ None。
    fn fit_seen(&self, h: &Host, want: Want, extra: Want) -> Option<Result<(), Deny>> {
        let (f, at) = self.state.seen(&h.name)?;
        if at.elapsed().map_or(true, |a| a > SEEN_FRESH) {
            return None;
        }
        Some(gate(
            h,
            &f,
            want.plus(extra),
            self.state.claimed(&h.name, ""),
        ))
    }

    /// 申请超过每一台能接它的台的总量 ⇒ 超了什么；有一台总量还没见过（或没有能接的台）⇒ None，照排。
    fn too_big_everywhere(
        &self,
        hosts: &[Host],
        plan: &Plan,
        decl: &Decl,
        excluded: &Excluded,
    ) -> Option<String> {
        let want = self.state.want(plan);
        let mut why = Vec::new();
        for h in hosts.iter().filter(|h| h.slots > 0) {
            let f = if h.is_local() {
                if plan.local.is_none() && fallback_min(h, plan).is_none() {
                    continue;
                }
                local_facts(&plan.root)
            } else {
                if plan.local.is_some() || self.remote_ruled_out(h, plan, decl, excluded) {
                    continue;
                }
                self.state.seen(&h.name)?.0
            };
            match too_big(h, &f, want)? {
                Ok(()) => return None,
                Err(w) => why.push(w),
            }
        }
        (!why.is_empty()).then(|| why.join(" · "))
    }

    /// 那台对这个项目上回对账记下的结果（过期 · 声明变了也算）照这一台的声明 `decl` 理一遍、够这一趟要的 ⇒ 那份。
    /// 声明变了的：目录不在那时装好的目录里的项（新加的 · 改了正在装的）当装不上，不给作业它们的变量 · PATH 段 · 服务，
    /// 它们声明的能力也不算。
    fn stale_caps_cover(&self, h: &Host, plan: &Plan, decl: &Decl) -> Option<EnvCaps> {
        let project = project_name(plan);
        // 先找这一份声明记下的；没有才照这个项目最近记的那份（别的树的声明）
        let mut c = self
            .state
            .env_caps_any_age(&h.name, &project, &decl.digest)
            .or_else(|| {
                self.state
                    .env_caps_latest(&h.name, &project)
                    .map(|(c, _)| c)
            })?;
        if c.decl != decl.digest {
            for it in decl
                .items
                .iter()
                .filter(|it| !c.dirs.contains(&it.dir_name()))
            {
                c.failed.insert(it.name.clone());
                for (cap, _) in &it.caps {
                    c.caps.remove(cap);
                    c.vals.remove(cap);
                }
            }
        }
        unmet(&self.trip_needs(h, plan), &c.caps, &c.vals)
            .is_empty()
            .then_some(c)
    }

    /// 算 fallback 用：这台远端有望接这一趟吗。比挑台多一道：记下的能力过了 10 分钟虽不作数（挑台照旧连一次重对），
    /// 上回已知缺这一趟要的能力的不算（不然它每 10 分钟就让 fallback 重新计时，本机空着也永远不接）。
    fn remote_hopeful(&self, h: &Host, plan: &Plan, decl: &Decl, excluded: &Excluded) -> bool {
        self.remote_candidate(h, plan, decl, excluded) && !self.known_lacking(h, plan, decl)
    }

    /// 那台上回对账（不管过没过 10 分钟、声明没变）已知缺这一趟要的能力。「已知缺」只在这里算：
    /// 记下的能力不含要的某样，剔掉报它的项已到再试时刻的（[`Sched::retry_due`]）、再剔掉报它的项是那一趟用不着先没装的
    /// （[`later_covers`]），还剩 ⇒ 已知缺。
    fn known_lacking(&self, h: &Host, plan: &Plan, decl: &Decl) -> bool {
        let decl = host_decl(h, decl);
        let needs = self.trip_needs(h, plan);
        self.state
            .env_caps_any_age(&h.name, &project_name(plan), &decl.digest)
            .is_some_and(|c| {
                !unmet(&needs, &c.caps, &c.vals).is_empty()
                    && !self.retry_due(h, &decl, &needs)
                    && !later_covers(&c, &decl, &needs)
            })
    }

    /// 那台记过装不上、已到再试时刻、又报这一趟要的能力的项有没有：有 ⇒ 这一趟连上去对账时会重试它，那台不算「已知缺」。
    fn retry_due(&self, h: &Host, decl: &Decl, needs: &BTreeSet<String>) -> bool {
        decl.items.iter().any(|it| {
            let d = it.dir_name();
            it.caps.iter().any(|(c, _)| wants_cap(needs, c))
                && self.state.env_failed_before(&h.name, &d)
                && self.state.env_fail(&h.name, &d).is_none()
        })
    }

    /// 这台远端这一趟去不了、等也没用：这一趟排除了它 · 项目不派它 · 已知缺要的能力。
    fn remote_ruled_out(&self, h: &Host, plan: &Plan, decl: &Decl, excluded: &Excluded) -> bool {
        excluded.contains_key(&h.name)
            || !crate::sync::may_send(h, plan)
            || (!h.only_for_waits() && h.only_for_why_not(&plan.needs, 0).is_some())
            || self.known_lacking(h, plan, decl)
    }

    /// 那台对这一趟的声明记下的、还作数的对账结果（比的是这台要装的那一份；这一趟要的能力缺在那一趟先没装的项上 ⇒
    /// 不作数，连上去补）。
    fn known_caps(&self, h: &Host, plan: &Plan, decl: &Decl) -> Option<EnvCaps> {
        let decl = host_decl(h, decl);
        self.state
            .env_caps(&h.name, &project_name(plan), &decl.digest)
            .filter(|c| !later_covers(c, &decl, &self.trip_needs(h, plan)))
    }

    /// 这一趟要那台报的能力：号的申请 `need`，加送源码那一路要的（rsync 版本够才报 `rsync`），那台写了 `sandbox=<能力>`
    /// 再加它（那台起沙箱要它）。
    fn trip_needs(&self, h: &Host, plan: &Plan) -> BTreeSet<String> {
        self.needs_on(h, &plan.needs)
    }

    /// 申请 `need` 是 `needs` 的一个号在那台要报的能力（[`Sched::trip_needs`] 那一套，排着的别的号也照它）。
    fn needs_on(&self, h: &Host, needs: &BTreeSet<String>) -> BTreeSet<String> {
        let mut n = needs.clone();
        n.extend(self.syncer.needs().map(String::from));
        n.extend(h.sandbox().map(String::from));
        n
    }

    /// 排着的别的号去不去得了这台远端（它挡不挡本号用这台照它）：照挑台（[`Sched::remote_why_not`]）的那几样原件判 ——
    /// 项目 `hosts` 与信任（`sync::may_send_as`）· `only_for`（`idle` 是那台闲了几秒）· 能力（号上只有项目、没有声明：照这台对
    /// 那个项目最近记的、还作数的那份，比它在这台要报的 [`Sched::needs_on`]；没记过 ⇒ 不要能力的号去得了）。
    /// 冷着 · drain · 这一趟排除这类此刻对谁都一样、或只跟本号那一趟连带的不看。
    fn ticket_goes(&self, h: &Host, t: &crate::queue::TicketInfo, idle: u64) -> bool {
        let project = self.cfg.projects.iter().find(|p| p.name == t.project);
        if t.local
            || !crate::sync::may_send_as(h, project, t.own)
            || h.only_for_why_not(&t.needs, idle).is_some()
        {
            return false;
        }
        let caps = self
            .state
            .env_caps_latest(&h.name, &t.project)
            .filter(|(_, age)| *age <= crate::queue::CAPS_TTL)
            .map(|(c, _)| c);
        crate::queue::caps_cover(t, &self.needs_on(h, &t.needs), caps.as_ref())
    }

    /// 这个项目 · 这棵树 · 这一类（段名 · 命令头）上回跑完落的远端（照日志，`status::last_host`）；读不到 · 没有 ⇒ None。
    fn last_host(&self, plan: &Plan) -> Option<String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let log = crate::status::log_tail_since(
            &self.state.log_dir().join("devsched.log"),
            now.saturating_sub(crate::status::QUEUE_WINDOW_S),
        );
        crate::status::last_host(
            &log,
            &crate::queue::log_project(plan),
            &crate::plan::tree_label(&plan.root, &plan.tree),
            crate::queue::seg_of(plan).as_deref(),
            &crate::plan::cmd_head(&plan.argv),
        )
        .map(String::from)
    }

    fn log(&self, host: &str, plan: &Plan, what: &str) {
        self.state.log(
            host,
            &crate::queue::log_project(plan),
            &crate::plan::tree_label(&plan.root, &plan.tree),
            what,
            crate::queue::seg_of(plan).as_deref(),
            &crate::plan::cmd_head(&plan.argv),
        );
    }

    /// 排队、派、跑完；返回进程退出码。
    pub fn run(&mut self, mut plan: Plan) -> i32 {
        let decl = match plan.project.as_ref().map(|p| environ::load(p, &plan.root)) {
            // 已删的 `port`：不悄悄降成只本机，当场说怎么改（过渡，`environ::PORT_RETIRED_DROP_IN` 那一版删）
            Some(Err(environ::DeclError::PortRetired(why))) => {
                self.say(&format!("配置：{why}"));
                return 2;
            }
            Some(Err(why)) => {
                self.note(&format!("环境声明不可用（{why}）：本次作业只在本机运行"));
                plan.local = Some(format!("环境声明不可用：{why}"));
                Decl::default()
            }
            Some(Ok(d)) => d,
            None => Decl::default(),
        };
        let mut ticket = match self.state.take_ticket(&plan) {
            Ok(t) => t,
            Err(e) => {
                self.say(&format!(
                    "本机准备失败：无法写入队列（{}）：{e}",
                    self.state.dir.display()
                ));
                return EXIT_LOCAL_PREP;
            }
        };
        let t_enter = Instant::now();
        // 同类同树上回跑完落的那台：能派就先派它（那台留着这棵树的产物与编译缓存），派不了照行序，不为它等
        let last = self.last_host(&plan);
        let mut excluded = Excluded::new();
        let wait_lim = wait_limit_from(&plan);
        ticket.set_wait_limit(&format!("排队上限 {wait_lim}"));
        let wait = wait_lim.dur();
        let mut nagged = 0u32;
        // 本机缺这一趟要的哪几样能力（要落本机时才探，一趟只探一回）
        let mut local_lack: Option<BTreeSet<String>> = None;
        loop {
            if let Some(g) = (self.gone)() {
                let (why, code) = gone_words(g);
                match g {
                    Gone::Caller => self.say(&format!(
                        "{why}：排了 {} 秒未调度，已撤回作业",
                        t_enter.elapsed().as_secs()
                    )),
                    Gone::Signal(_) => self.say(&format!("{why}：已撤回作业")),
                }
                return code;
            }
            self.cfg.reload_hosts();
            let hosts = self.cfg.hosts.hosts.clone();
            if plan.local.is_some() && !hosts.iter().any(|h| h.is_local() && h.slots > 0) {
                self.say(&format!(
                    "本机准备失败：本次作业只在本机运行（{}），但主机表里没有槽位数不为 0 的本机那一行",
                    plan.local.as_deref().unwrap_or("")
                ));
                return EXIT_LOCAL_PREP;
            }
            if let Some(why) = self.too_big_everywhere(&hosts, &plan, &decl, &excluded) {
                self.say(&format!(
                    "用法：申请超过每台机器的总量（{why}），未进入队列"
                ));
                return 2;
            }
            // 排过预留时限 ⇒ 预留能接它、总量装得下的头一台（一号只预留一台）
            let reserve_after = hosts
                .iter()
                .find(|h| h.is_local())
                .and_then(|h| h.num("reserve"))
                .unwrap_or(RESERVE_AFTER_MIN)
                .max(0) as u32;
            let due = t_enter.elapsed() >= self.timing.minute * reserve_after;
            self.reserve(&mut ticket, &hosts, &plan, &decl, &excluded, due);
            // fallback：远端有没有一台此刻接得了这趟
            let any_remote = hosts
                .iter()
                .any(|h| self.remote_hopeful(h, &plan, &decl, &excluded));
            // 这一趟排除掉的（根太长）之外再没远端接得了，或每台远端都是这一趟去不了的（不派这个项目 · 上回已知缺要的能力）
            // ⇒ fallback 当场放开，不等那几分钟（冷着 · 不接新活 · 位满是一时的，照等）
            let remotes_ruled_out = !any_remote
                && (!excluded.is_empty()
                    || hosts
                        .iter()
                        .filter(|h| !h.is_local() && h.slots > 0)
                        .all(|h| self.remote_ruled_out(h, &plan, &decl, &excluded)));
            // 这一圈每台为什么没派（写进号里：`--status` 照抄，排久了自己说）
            let mut waits: Vec<String> = Vec::new();
            let order = prefer_first(&hosts, last.as_deref());
            'hosts: for h in order {
                if h.slots == 0 {
                    continue;
                }
                if h.is_local() {
                    // 写盘预算：过了（或量不到）⇒ 能出本机的不在本机跑，只本机的一次一个
                    let over_budget = self.over_write_budget(h);
                    // fallback：能出本机的号从取号起排了这么久还没派出去 ⇒ 本机也接（远端都去不了 ⇒ 当场接）
                    let fallback_left = fallback_min(h, &plan).and_then(|m| {
                        (self.timing.minute * m.max(0) as u32).checked_sub(t_enter.elapsed())
                    });
                    let fallback_open = remotes_ruled_out || fallback_left.is_none();
                    let fell_back =
                        falls_back_to_last_slot(h, &plan, plan.local.is_none(), remotes_ruled_out);
                    if let (None, Some(why)) = (&plan.local, &over_budget) {
                        waits.push(format!("{}：{why}，可在远程运行的作业不在本机运行", h.name));
                        continue;
                    }
                    let fallback_open = fallback_open && over_budget.is_none();
                    let not = if plan.local.is_none() && !fallback_open {
                        let left = fallback_left.unwrap_or_default();
                        Some(format!(
                            "fallback 还差 {} 分钟",
                            left.as_millis()
                                .div_ceil(self.timing.minute.as_millis().max(1))
                        ))
                    } else if self.state.draining(&h.name) {
                        Some("不接新作业（drain）".into())
                    } else if self.state.cooling(&h.name) {
                        Some("冷却中".into())
                    } else {
                        None
                    };
                    if let Some(n) = not {
                        waits.push(format!("{}：{n}", h.name));
                        continue;
                    }
                    // 能出本机的号落本机之前：本机有没有这一趟要的能力（一趟只探一回）
                    if plan.local.is_none() {
                        let lack = local_lack.get_or_insert_with(|| local_lack_of(&plan, &decl));
                        if !lack.is_empty() {
                            let l = lack.iter().cloned().collect::<Vec<_>>().join(",");
                            if remotes_ruled_out {
                                self.say(&format!(
                                    "缺少能力：本次作业要的能力没有一台机器具备（远程机器都不可用；本机缺 {l}），未调度"
                                ));
                                return 2;
                            }
                            waits.push(format!("{}：本机缺少能力 {l}", h.name));
                            continue;
                        }
                    }
                    let lf = local_facts(&plan.root);
                    // 锁外这一份只给「前面的号挡不挡」估；放不放行照拿到收人锁之后重算的那一份
                    let claimed = self.state.claimed(&h.name, &ticket.info.name);
                    let view = HostView {
                        host: h,
                        goes: crate::queue::fixed(None),
                        // 前面能出本机的号（当它远端还接得了）落下来也只用最后一个位：那个位占着或门槛不放行 ⇒ 它们落不下来，
                        // 不挡只本机的。试拿那个位当场放：同一刻别的进程去拿会白失败一圈，接受
                        local_open_to_remote_ok: fallback_open
                            && (!falls_back_to_last_slot(h, &plan, true, false)
                                || (gate(h, &lf, Want::default(), claimed).is_ok()
                                    && matches!(
                                        self.state.try_slot(&h.name, h.slots),
                                        Ok(Some(_))
                                    ))),
                        fits: Box::new(|t: &crate::queue::TicketInfo, extra: Want| {
                            gate(h, &lf, t.want.plus(extra), claimed).is_ok()
                        }),
                        spare_slot: h
                            .slots
                            .saturating_sub(self.state.slots_used(&h.name, h.slots))
                            > 1,
                    };
                    if let Some(why) = self.state.blocked(&ticket.info, &view) {
                        waits.push(format!("{}：{why}", h.name));
                        continue;
                    }
                    drop(view);
                    // 收人锁：算已申请的合计 → 判门槛 → 拿位 · 产物目录锁 → 号记成派出去，拿着它做完，
                    // 同一刻判这台的别的趟一个接一个、后判的算得进先判的申请；交出作业之前放
                    let mut admit = match self.state.try_admit(&h.name) {
                        Ok(Some(l)) => Some(l),
                        Ok(None) => {
                            waits.push(format!("{}：另一个作业正在判断该机器能否接收", h.name));
                            continue;
                        }
                        Err(e) => {
                            waits.push(format!("{}：无法获取接收锁（{e}）", h.name));
                            continue;
                        }
                    };
                    let claimed = self.state.claimed(&h.name, &ticket.info.name);
                    // 门槛照这一刻的本机事实判一次（哪个位都一样扣），那台先扣排在前面、预留着它的号的申请
                    let want = self
                        .state
                        .want(&plan)
                        .plus(self.state.reserved(&h.name, &ticket.info));
                    match gate(h, &lf, want, claimed) {
                        Err(Deny::Machine(why)) => {
                            waits.push(format!("{}：门槛未放行：{why}", h.name));
                            continue;
                        }
                        Err(Deny::Fit(why)) => {
                            waits.push(format!("{}：{why}", h.name));
                            continue;
                        }
                        Ok(()) => {}
                    }
                    let mut slot_why = "槽位已满".to_string();
                    for j in local_slot_order(h, &plan, over_budget.is_some(), fell_back) {
                        let Ok(Some(_slot)) = self.state.try_slot(&h.name, j) else {
                            continue;
                        };
                        let _target = match self.target_lock(&plan, &h.name) {
                            Ok(Ok(l)) => l,
                            Ok(Err(why)) => {
                                slot_why = why;
                                break;
                            }
                            Err(code) => return code,
                        };
                        ticket.dispatched(&h.name);
                        drop(admit.take());
                        let t0 = Instant::now();
                        if fell_back {
                            self.note(&format!(
                                "排队 {} 分钟仍未调度，改在本机运行",
                                t_enter.elapsed().as_secs() / 60
                            ));
                        }
                        let trip_lim = trip_limit_from(h, &plan);
                        ticket.set_trip_limit(&format!("时限 {trip_lim}"));
                        self.note(&format!("→ {}（本机）· 时限 {trip_lim}", h.name));
                        if let Some(why) = &over_budget {
                            self.note(&format!("{why}：只在本机运行的作业一次一个"));
                        }
                        let w0 = (self.child_written)();
                        let c0 = children_cpu_ms();
                        let outcome = self.local.run(h, &plan, j);
                        let cpu = c0.zip(children_cpu_ms()).map(|(a, b)| b.saturating_sub(a));
                        // 跑完了（退 · 撞停线 · 超时）：记下这一趟往本机盘上写了多少（起不来的不记）
                        if !matches!(outcome, LocalOutcome::CannotStart(_)) {
                            if let (Some(a), Some(b)) = (w0, (self.child_written)()) {
                                if let Err(e) = crate::wbudget::record_job(
                                    &self.state.dir,
                                    &project_name(&plan),
                                    b.saturating_sub(a),
                                ) {
                                    self.log(
                                        &h.name,
                                        &plan,
                                        &format!("无法记录本次作业的写盘量（{e}）"),
                                    );
                                }
                            }
                        }
                        match outcome {
                            LocalOutcome::Exit(c) => {
                                self.log(
                                    &h.name,
                                    &plan,
                                    &format!(
                                        "本机 · 退 {c} · 等 {}s · 跑 {}s{}{}",
                                        (t0 - t_enter).as_secs(),
                                        t0.elapsed().as_secs(),
                                        measured_words(cpu, None, None, t0.elapsed().as_secs()),
                                        plan.local
                                            .as_deref()
                                            .map(|w| format!(" · 只本机：{w}"))
                                            .unwrap_or_default()
                                    ),
                                );
                                return c;
                            }
                            LocalOutcome::Breach(why) => {
                                self.log(
                                    &h.name,
                                    &plan,
                                    &format!("本机触发停止阈值 · 重新排队：{why}"),
                                );
                                self.note(&format!(
                                    "本次作业在本机触发停止阈值（{why}）：重新排队，以上输出作废"
                                ));
                                if let Err(e) = self.state.cool(&h.name, COOL_BREACH) {
                                    self.log(&h.name, &plan, &format!("无法记录冷却（{e}）"));
                                    self.note(&format!("{} 无法记录冷却（{e}）", h.name));
                                }
                                let _ = ticket.requeue(&plan);
                                break 'hosts;
                            }
                            LocalOutcome::CannotStart(why) => {
                                self.log(&h.name, &plan, &format!("本机无法启动：{why}"));
                                self.say(&format!("本机准备失败：{why}"));
                                return EXIT_LOCAL_PREP;
                            }
                            LocalOutcome::Timeout(s) => {
                                self.log(&h.name, &plan, &format!("本机 · 超时（作业时限 {s}s）· 已停止作业 · 退 {EXIT_TIMEOUT}"));
                                self.say(&format!(
                                    "超时：本次作业在本机超过了作业时限 {}，作业已整组停止",
                                    Limit::new(s, trip_lim.from)
                                ));
                                return EXIT_TIMEOUT;
                            }
                        }
                    }
                    waits.push(format!("{}：{slot_why}", h.name));
                } else {
                    if let Some(n) = self.remote_why_not(h, &plan, &decl, &excluded) {
                        if plan.local.is_none() {
                            waits.push(format!("{}：{n}", h.name));
                        }
                        continue;
                    }
                    let st = &self.state;
                    let idle = st.idle_s(&h.name);
                    let view = HostView {
                        host: h,
                        goes: Box::new(|t: &crate::queue::TicketInfo| self.ticket_goes(h, t, idle)),
                        local_open_to_remote_ok: false,
                        fits: Box::new(|t: &crate::queue::TicketInfo, extra: Want| {
                            !matches!(self.fit_seen(h, t.want, extra), Some(Err(_)))
                        }),
                        spare_slot: h.slots.saturating_sub(st.slots_used(&h.name, h.slots)) > 1,
                    };
                    let blocked = st.blocked(&ticket.info, &view);
                    drop(view);
                    if let Some(why) = blocked {
                        waits.push(format!("{}：{why}", h.name));
                        continue;
                    }
                    let mut slot_why = "槽位已满".to_string();
                    for j in 1..=h.slots {
                        let Ok(Some(_slot)) = self.state.try_slot(&h.name, j) else {
                            continue;
                        };
                        let _target = match self.target_lock(&plan, &h.name) {
                            Ok(Ok(l)) => l,
                            Ok(Err(why)) => {
                                slot_why = why;
                                break;
                            }
                            Err(code) => return code,
                        };
                        ticket.dispatched(&h.name);
                        ticket.set_trip_limit(&format!("时限 {}", trip_limit_from(h, &plan)));
                        match self.trip(h, &plan, &decl, &ticket, &mut excluded, t_enter) {
                            Trip::Finished(c) => return c,
                            Trip::Requeue => {}
                            Trip::LocalPrepFailed(why) => {
                                self.log(
                                    &h.name,
                                    &plan,
                                    &format!(
                                        "本机侧准备失败（与远程机器无关）· 改在本机运行：{why}"
                                    ),
                                );
                                self.note(&format!("本机侧准备失败（{why}）：改在本机运行"));
                                plan.local = Some("远程准备在本机侧失败".into());
                            }
                        }
                        let _ = ticket.requeue(&plan);
                        break 'hosts;
                    }
                    waits.push(format!("{}：{slot_why}", h.name));
                }
            }
            if ticket.info.host.is_none() && !waits.is_empty() {
                let w = waits.join(" · ");
                ticket.set_wait(&w);
                let k = (t_enter.elapsed().as_secs_f64() / self.timing.nag.as_secs_f64()) as u32;
                if k > nagged {
                    nagged = k;
                    self.note(&format!(
                        "排队 {} 分钟仍未调度（排队上限 {wait_lim}）：{w}",
                        t_enter.elapsed().as_secs() / 60
                    ));
                }
            }
            if t_enter.elapsed() >= wait {
                self.say(&format!(
                    "排队超时：等待 {} 秒仍未调度（排队上限 {wait_lim}）{}",
                    t_enter.elapsed().as_secs(),
                    ticket
                        .info
                        .wait
                        .as_deref()
                        .map(|w| format!("；在等待：{w}"))
                        .unwrap_or_default()
                ));
                return EXIT_TIMEOUT;
            }
            std::thread::sleep(self.timing.poll);
        }
    }

    /// 预留（排过预留时限 `due` 的号）：预留能接它、总量装得下的头一台，一号只预留一台。
    fn reserve(
        &self,
        ticket: &mut Ticket,
        hosts: &[Host],
        plan: &Plan,
        decl: &Decl,
        excluded: &Excluded,
        due: bool,
    ) {
        // 预留作废：那台此刻远端连接不成冷着、不接新活，或（远端）这一趟去不了（排除了 · 项目不派它 · 已知缺要的能力 ·
        // 专用台此刻不接它：only_for 没闲够）⇒ 不挑它、已预留它的撤掉重挑
        let void = |h: &Host| {
            self.state.down(&h.name)
                || self.state.draining(&h.name)
                || (!h.is_local()
                    && (self.remote_ruled_out(h, plan, decl, excluded)
                        || h.only_for_why_not(&plan.needs, self.state.idle_s(&h.name))
                            .is_some()))
        };
        let held = ticket
            .info
            .reserve
            .as_deref()
            .and_then(|r| hosts.iter().find(|h| h.name == r));
        if held.is_some_and(void) {
            ticket.drop_reserve();
        }
        if ticket.info.reserve.is_some() || !due {
            return;
        }
        let want = self.state.want(plan);
        let pick = hosts.iter().filter(|h| h.slots > 0 && !void(h)).find(|h| {
            let facts = if h.is_local() {
                plan.local.is_some().then(|| local_facts(&plan.root))
            } else if plan.local.is_none() {
                self.state.seen(&h.name).map(|(f, _)| f)
            } else {
                None
            };
            facts.is_some_and(|f| matches!(too_big(h, &f, want), Some(Ok(()))))
        });
        if let Some(h) = pick {
            ticket.set_reserve(&h.name);
        }
    }

    /// 产物目录锁：只在真派出去的那一下拿、跑完放（歇着的时候不拿着）。
    /// 锁按台分：各台的树各是各的；一趟几个目录全拿到才算。`Ok(Ok(锁))` 拿到了（没有产物目录 ⇒ 空）·
    /// `Ok(Err(为什么))` 这台上别人在编其中一个目录（或它的上下层），这一圈不派这台 · `Err(码)` 本机准备不成。
    #[allow(clippy::type_complexity)]
    fn target_lock(
        &mut self,
        plan: &Plan,
        host: &str,
    ) -> Result<Result<Vec<crate::queue::Lock>, String>, i32> {
        match self.state.try_targets(&plan.root, &plan.targets, host) {
            Ok(Ok(l)) => Ok(Ok(l)),
            Ok(Err(dir)) => Ok(Err(format!(
                "产物目录锁被其他作业持有：{}",
                dir.strip_prefix(&plan.root)
                    .map(|r| r.display().to_string())
                    .unwrap_or_else(|_| dir.display().to_string())
            ))),
            Err(e) => {
                self.say(&format!("本机准备失败：无法获取产物目录锁：{e}"));
                Err(EXIT_LOCAL_PREP)
            }
        }
    }

    /// 这一趟不再派那台：说一句、记一行、记进排除（号上的「在等什么」照抄 `why`）。
    fn rule_out(&mut self, h: &Host, plan: &Plan, why: String, excluded: &mut Excluded) {
        self.log(&h.name, plan, &format!("{why} · 本次作业不再调度到该机器"));
        self.note(&format!("{} {why}：本次作业不调度到它", h.name));
        excluded.insert(h.name.clone(), why);
    }

    /// 冷那台；冷不下（状态目录写不进去）⇒ 这一趟排除它，不然下一圈又连它。
    fn cool_host(&mut self, h: &Host, plan: &Plan, secs: u64, excluded: &mut Excluded) {
        if let Err(e) = self.state.cool(&h.name, secs) {
            self.rule_out(h, plan, format!("无法记录冷却（{e}）"), excluded);
        }
    }

    fn remote_fail(&mut self, h: &Host, plan: &Plan, excluded: &mut Excluded, why: &str) -> Trip {
        // 记成远端连接不成那一类：预留着它的号见了就换台
        if let Err(e) = self.state.cool_down(&h.name, COOL_DOWN) {
            self.rule_out(h, plan, format!("无法记录冷却（{e}）"), excluded);
        }
        self.log(
            &h.name,
            plan,
            &format!(
                "远程执行失败（{why}）· 重新排队（该机器冷却 {} 分钟）",
                COOL_DOWN / 60
            ),
        );
        self.note(&format!("{} 上本次作业失败（{why}）：重新排队", h.name));
        Trip::Requeue
    }

    fn wait_hello(&mut self, c: &mut dyn Conn) -> Result<(Hello, devsched_wire::Facts), String> {
        let t0 = Instant::now();
        let mut hello = None;
        while t0.elapsed() < self.timing.hello {
            match c.recv_timeout(self.timing.hello.saturating_sub(t0.elapsed())) {
                Recv::Frame(Frame::Hello(h)) => hello = Some(h),
                Recv::Frame(Frame::Facts(f)) => match hello {
                    Some(h) => return Ok((h, *f)),
                    None => return Err("在 hello 之前先收到了资源事实".into()),
                },
                Recv::Frame(Frame::Error(e)) => return Err(format!("节点报错：{}", e.msg)),
                Recv::Frame(_) | Recv::Bad(_) => {}
                Recv::Timeout => break,
                Recv::Closed => return Err("连接建立后立即断开".into()),
            }
        }
        Err(if hello.is_some() {
            "等待资源事实超时".into()
        } else {
            "等待 hello 超时".into()
        })
    }

    /// 远端编译树按棵数删（CONFIG.md 主机表 `trees`），一台统一删、不靠项目来连：一下 ssh 列那台 `<根>/projects/` 下
    /// 每个项目的目录，每个项目各照上限删（这一趟的项目先删，别的照名字排），一趟合计至多 [`MAX_CLEAN_PER_TRIP`] 个。
    /// 只按棵数判（列一下就数得准）；盘只由 `disk` 门槛与停线管。
    fn prune_trees(&mut self, h: &Host, plan: &Plan, rw: &Rewriter, conn: &mut dyn Conn) {
        let Some(this) = plan.project.as_ref() else {
            return;
        };
        let pdir = rw.projects_dir();
        let mut listed = match self.syncer.trees(h, &pdir) {
            Ok(v) => v,
            Err(why) => {
                self.log(
                    &h.name,
                    plan,
                    &format!("无法列出该机器上的远程树：{why} · 本次不删除"),
                );
                return;
            }
        };
        // 这一趟的项目先，别的照名字
        let mut order = vec![(
            this.clone(),
            listed.remove(&this.name).unwrap_or_default(),
            true,
        )];
        for (name, names) in listed {
            // 本机没有它的配置 ⇒ 照默认（没有兄弟仓与附带）认
            let (cfg, known) = match self.cfg.projects.iter().find(|p| p.name == name) {
                Some(p) => (p.clone(), true),
                None => (crate::config::Project::parse(&name, ""), false),
            };
            order.push((cfg, names, known));
        }
        let mut left = MAX_CLEAN_PER_TRIP;
        for (p, names, known) in order {
            let own: &[String] = if p.name == this.name {
                rw.own_names()
            } else {
                &[]
            };
            if self
                .prune_project(h, plan, conn, &p, known, names, own, &mut left)
                .is_none()
            {
                return;
            }
        }
    }

    /// 一个项目的远端树照上限删：树与树外产物目录（`target-*`）一起数；不算的：这一趟自己的（`own`）、
    /// 兄弟仓 · 只读附带（[`crate::rewrite::shared_dirs`]）、`.` 起头的（节点改了名待删的 `.del-*`）、
    /// 那个项目一趟时限之内记过「用过」的（可能正被别的趟送着或跑着）；本机没有它的配置（`known` 假）⇒ 只认记过「用过」的。从最久没用的起一个一个叫节点 `clean`（有作业在跑的节点不删、回错误，跳过），
    /// 至多删 `left` 个（删一个减一）。连接断了 ⇒ None（已记一行）。
    #[allow(clippy::too_many_arguments)]
    fn prune_project(
        &mut self,
        h: &Host,
        plan: &Plan,
        conn: &mut dyn Conn,
        p: &crate::config::Project,
        known: bool,
        listed: Vec<String>,
        own: &[String],
        left: &mut usize,
    ) -> Option<()> {
        let project = p.name.clone();
        let shared: BTreeSet<String> = crate::rewrite::shared_dirs(p)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        // 本机没有它的配置 ⇒ 认不出它的兄弟仓：只认这台调度端记过「用过」的（树与产物目录才记）
        let trees: Vec<String> = listed
            .into_iter()
            .filter(|t| !t.starts_with('.') && !shared.contains(t))
            .filter(|t| known || self.state.used_at(&h.name, &project, t).is_some())
            .collect();
        // 记着是本机哪棵树的、那棵树已不在 ⇒ 当场收（不等过上限、刚用过也收、不算进一趟的封顶；有作业在跑节点照旧不删）
        let gone: Vec<String> = trees
            .iter()
            .filter(|t| !own.contains(t))
            .filter(|t| {
                self.state
                    .used_origin(&h.name, &project, t)
                    .is_some_and(|o| !o.exists())
            })
            .cloned()
            .collect();
        let mut trees = trees;
        for t in gone {
            let what = format!("{project} 的 {t}（本机的树已不存在）");
            let ask = Frame::Clean(devsched_wire::Clean {
                project: project.clone(),
                tree: t.clone(),
            });
            match self.ask_node(h, plan, conn, &ask, &format!("删除远程树 {what}"))? {
                Some(why) => self.log(&h.name, plan, &format!("未删除远程树 {what}：{why}")),
                None => {
                    self.state.forget_used(&h.name, &project, &t);
                    trees.retain(|x| *x != t);
                    self.log(&h.name, plan, &format!("已删除远程树 {what}"));
                }
            }
        }
        let limit = h.num("trees").unwrap_or(DEFAULT_TREES).max(1) as usize;
        let mut count = trees.len() + own.iter().filter(|o| !trees.contains(o)).count();
        // 那个项目一趟时限之内记过用过的不删；记的时刻在将来（本机时钟往回拨过）也算刚用过
        let recent = trip_limit_of(h, Some(p));
        let mut cand: Vec<(Option<std::time::SystemTime>, String)> = trees
            .into_iter()
            .filter(|t| !own.contains(t))
            .map(|t| (self.state.used_at(&h.name, &project, &t), t))
            .filter(|(at, _)| !at.is_some_and(|a| a.elapsed().map_or(true, |e| e < recent)))
            .collect();
        // 没记过的（None）排最前；同样没记过的按名字
        cand.sort();
        // 这一趟的项目照原样说树名，别的项目带上项目名
        let label = |t: &str| {
            if own.is_empty() {
                format!("{project} 的 {t}")
            } else {
                t.to_string()
            }
        };
        if count > limit && cand.is_empty() {
            self.log(
                &h.name,
                plan,
                &format!(
                    "远程树{} 共 {count} 个，超过 {limit}，但都在一个作业时限内用过 · 本次不删除",
                    if own.is_empty() {
                        format!("（{project}）")
                    } else {
                        String::new()
                    }
                ),
            );
        }
        for (_, t) in cand {
            if count <= limit || *left == 0 {
                break;
            }
            let ask = Frame::Clean(devsched_wire::Clean {
                project: project.clone(),
                tree: t.clone(),
            });
            let refused =
                self.ask_node(h, plan, conn, &ask, &format!("删除远程树 {}", label(&t)))?;
            match refused {
                Some(why) => self.log(&h.name, plan, &format!("未删除远程树 {}：{why}", label(&t))),
                None => {
                    count -= 1;
                    *left -= 1;
                    self.log(
                        &h.name,
                        plan,
                        &format!(
                            "已删除远程树 {}（最久未用；超过 {limit}）· 还剩 {count} 个",
                            label(&t)
                        ),
                    );
                }
            }
        }
        Some(())
    }

    /// 叫节点删一样东西（clean · clean_cache）再发一下心跳、等它回：`Some(None)` 删了 · `Some(Some(为什么))` 节点不删 ·
    /// `None` 连接断了或等不到回话（已记一行）。
    fn ask_node(
        &mut self,
        h: &Host,
        plan: &Plan,
        conn: &mut dyn Conn,
        ask: &Frame,
        what: &str,
    ) -> Option<Option<String>> {
        if conn.send(ask).is_err() || conn.send(&Frame::Beat).is_err() {
            self.log(&h.name, plan, &format!("{what} 时连接断开"));
            return None;
        }
        // 帧照先后处理：没删成的错误先到，心跳回的资源事实后到
        let mut refused = None;
        let t0 = Instant::now();
        loop {
            match conn.recv_timeout(self.timing.hello.saturating_sub(t0.elapsed())) {
                Recv::Frame(Frame::Error(e)) => refused = Some(e.msg),
                Recv::Frame(Frame::Facts(_)) => return Some(refused),
                Recv::Frame(_) | Recv::Bad(_) => {}
                Recv::Timeout | Recv::Closed => {
                    self.log(&h.name, plan, &format!("{what} 后未收到节点响应"));
                    return None;
                }
            }
        }
    }

    /// 那台缓存的合计（上回对账量的）过了主机表 `cache` ⇒ 从最久没用的项起叫节点删，删到不超为止；
    /// 这一趟用着的项、一趟时限之内用过的不删，一趟至多 [`MAX_CLEAN_PER_TRIP`] 项。删了的连它的记录一起去掉。
    fn prune_caches(&mut self, h: &Host, plan: &Plan, decl: &Decl, conn: &mut dyn Conn) {
        let limit_g = h
            .opt("cache")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(DEFAULT_CACHE_G);
        let limit = (limit_g * 1024.0 * 1024.0) as u64;
        let sizes = self.state.cache_sizes(&h.name);
        let mut total: u64 = sizes.values().sum();
        if total <= limit {
            return;
        }
        let own: BTreeSet<&str> = decl.items.iter().map(|it| it.name.as_str()).collect();
        let recent = trip_limit_of(h, plan.project.as_ref());
        let mut cand: Vec<(Option<std::time::SystemTime>, &String, u64)> = sizes
            .iter()
            .filter(|(n, _)| !own.contains(n.as_str()))
            .map(|(n, k)| (self.state.cache_used_at(&h.name, n), n, *k))
            .filter(|(at, _, _)| !at.is_some_and(|a| a.elapsed().map_or(true, |e| e < recent)))
            .collect();
        cand.sort();
        let mut cleaned = 0;
        for (_, n, k) in cand {
            if total <= limit || cleaned >= MAX_CLEAN_PER_TRIP {
                break;
            }
            let ask = Frame::CleanCache(devsched_wire::CleanCache { name: n.clone() });
            match self.ask_node(h, plan, conn, &ask, &format!("删除缓存 {n}")) {
                None => return,
                Some(Some(why)) => self.log(&h.name, plan, &format!("未删除缓存 {n}：{why}")),
                Some(None) => {
                    self.state.forget_cache(&h.name, n);
                    total = total.saturating_sub(k);
                    cleaned += 1;
                    self.log(
                        &h.name,
                        plan,
                        &format!(
                            "已删除缓存 {n}（最久未用；合计超过 {limit_g}G）· 还剩 {total} KiB"
                        ),
                    );
                }
            }
        }
        if total > limit {
            self.log(
                &h.name,
                plan,
                &format!("缓存合计 {total} KiB 仍超过 {limit_g}G：剩下的是本次作业或一个作业时限内在用的 · 照常调度"),
            );
        }
    }

    /// `devsched --env [台]`：这棵树的项目能派的远端（或只那一台）逐台对账（缺的补装），列出「声明 · 实际 · 能力」。
    /// 全补齐 ⇒ 0；有一台没连上或补不齐 ⇒ 1。
    pub fn env_report(&mut self, plan: &Plan, only: Option<&str>) -> i32 {
        let decl = match plan.project.as_ref().map(|p| environ::load(p, &plan.root)) {
            Some(Ok(d)) => d,
            Some(Err(why)) => {
                self.say(&format!("配置：{why}"));
                return 2;
            }
            None => {
                self.say("用法：无法识别这里是哪个项目的树（--env 要在树里运行）");
                return 2;
            }
        };
        let hosts: Vec<Host> = self
            .cfg
            .hosts
            .hosts
            .iter()
            .filter(|h| !h.is_local() && h.slots > 0 && crate::sync::may_send(h, plan))
            .filter(|h| only.is_none_or(|o| o == h.name))
            .cloned()
            .collect();
        if hosts.is_empty() {
            self.say("用法：主机表里没有该项目可调度的机器");
            return 2;
        }
        let mut bad = false;
        for h in &hosts {
            let _ = writeln!(self.out, "{}：", h.name);
            let line = match self.env_report_one(h, plan, &decl) {
                Ok((c, all)) => {
                    bad |= !all;
                    let caps: Vec<String> = c
                        .caps
                        .iter()
                        .map(|n| match c.vals.get(n) {
                            Some(v) => format!("{n}={v}"),
                            None => n.clone(),
                        })
                        .collect();
                    format!("  能力：{}", caps.join(" "))
                }
                Err(why) => {
                    bad = true;
                    format!("  对账失败：{why}")
                }
            };
            let _ = writeln!(self.out, "{line}");
        }
        i32::from(bad)
    }

    fn env_report_one(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
    ) -> Result<(EnvCaps, bool), String> {
        let full = decl;
        let skipped = skipped_items(h);
        let decl = &host_decl(h, decl);
        let mut conn = self
            .connector
            .open(h)
            .map_err(|e| format!("无法建立连接：{e}"))?;
        let (hello, facts) = self
            .wait_hello(conn.as_mut())
            .inspect_err(|_| self.connector.forget(h))?;
        self.state.set_seen(&h.name, &facts);
        if self.state.note_root(&h.name, &hello.root, &hello.root_id) {
            self.connector.keep_pushed(h);
        }
        if hello.proto != devsched_wire::proto() {
            return Err(format!("协议指纹不同（该机器 {}）", hello.proto));
        }
        let beat = self
            .timing
            .beat
            .min(Duration::from_secs(hello.heartbeat_timeout_s.max(1)) / 3);
        let te = decl.trip_env(&hello.root, &tree_root_on(&hello.root, plan));
        let r = self.reconcile(h, plan, decl, &te, &hello.root, conn.as_mut(), beat, None);
        conn.close();
        for it in &full.items {
            let d = it.dir_name();
            let what = if skipped.contains(&it.name) {
                "跳过（主机表 env_skip）".to_string()
            } else {
                match &r {
                    Ok(c) if !c.failed.contains(&it.name) => "已安装".into(),
                    Ok(c) if c.off.contains(&it.name) => "跳过（声明 only 不成立）".into(),
                    Ok(_) => format!(
                        "安装失败：{}",
                        self.state.env_fail(&h.name, &d).unwrap_or_default()
                    ),
                    Err(_) => "—".into(),
                }
            };
            let _ = writeln!(self.out, "  {:<12} {d}  {what}", it.name);
        }
        if let Ok(c) = &r {
            for (cap, w) in &c.miss {
                let _ = writeln!(self.out, "  缺少能力 {cap}：{w}");
            }
            if !c.miss.is_empty() {
                let _ = writeln!(self.out, "  该机器：{}", c.sys);
            }
        }
        match r {
            Ok(c) => {
                let all = c.failed.is_subset(&c.off);
                Ok((c, all))
            }
            Err(Recon::Lost(w)) | Err(Recon::Short(w)) => Err(w),
            Err(Recon::Busy) => Err("另一个作业正在给该机器补装".into()),
        }
    }

    /// 一趟环境作业：`tree` 为空 ⇒ 在那台 `<根>/env` 里起，不然在这棵树的树根起；环境是这一趟的声明给的那一份。
    /// 返回（退出码, 两路输出合在一起）；连接断了 · 节点停了它 ⇒ `Err`。
    #[allow(clippy::too_many_arguments)]
    fn aux(
        &mut self,
        h: &Host,
        plan: &Plan,
        te: &TripEnv,
        conn: &mut dyn Conn,
        beat: Duration,
        tree: &str,
        script: String,
    ) -> Result<(i32, String), (String, String)> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(100);
        let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let job = Job {
            job: id,
            project: project_name(plan),
            tree: tree.to_string(),
            rel: String::new(),
            argv: vec!["sh".into(), "-c".into(), script],
            env: te.env.clone(),
            nice: h.num("nice").map(|n| n as i32),
            path: te.path.clone(),
            services: vec![],
            ramdisk: None,
            // 在 `<根>/env` 里起的那几趟（对账 · 补装 · 删）照作业那一套套沙箱：探针照沙箱里看得见的报能力；
            // 节点另给 `<根>/env` · 项目目录可写。预热（在树根起）不套
            sandbox: match h.sandbox_for(&plan.needs) {
                Ok(true) if tree.is_empty() => h.sandbox().map(|prog| devsched_wire::Sandbox {
                    prog: prog.to_string(),
                    rw: vec![],
                }),
                _ => None,
            },
        };
        if conn.send(&Frame::Job(job.into())).is_err() {
            return Err(("中途断开（提交环境作业时）".into(), String::new()));
        }
        let limit = trip_limit_of(h, plan.project.as_ref());
        let t0 = Instant::now();
        let mut out = String::new();
        let mut last_beat = Instant::now();
        let mut last_seen = Instant::now();
        loop {
            if t0.elapsed() >= limit {
                let _ = conn.send(&Frame::Stop(devsched_wire::Stop { job: id }));
            }
            if last_beat.elapsed() >= beat {
                if conn.send(&Frame::Beat).is_err() {
                    return Err(("中途断开（环境作业）".into(), out));
                }
                last_beat = Instant::now();
            }
            if last_seen.elapsed() > beat * 3 + Duration::from_secs(1) {
                return Err(("心跳中断（环境作业）".into(), out));
            }
            match conn.recv_timeout(beat.max(Duration::from_millis(1))) {
                Recv::Frame(f) => {
                    last_seen = Instant::now();
                    match f {
                        Frame::Out(o) if o.job == id => out.push_str(&o.data),
                        Frame::Exit(e) if e.job == id => {
                            return match (e.stop, e.code) {
                                (StopReason::Done, Some(c)) => Ok((c, out)),
                                (stop, _) => Err((format!("环境作业未完成（{stop:?}）"), out)),
                            };
                        }
                        _ => {}
                    }
                }
                Recv::Timeout | Recv::Bad(_) => {}
                Recv::Closed => return Err(("中途断开（环境作业）".into(), out)),
            }
        }
    }

    /// 对账：交一趟环境作业（记下这棵树用着哪几项 · 列装好的 · 探能力），缺的照声明补装（同一台同一时刻只一趟），
    /// 补完再对一遍；结果记进状态目录。返回这台对这一趟的能力。
    /// `needs`：这一趟作业要的能力；记过装不上、到了再试时刻的项只在这一趟要它报的能力时重试（不报能力的项没有趟会「要」它，到了时刻哪趟都试）。
    /// 报能力、而能力一样都不是 `needs` 里的项这一趟先不装（记进 `later`）；补完缺的那样是装好的项探出来没合上的 ⇒ 先没装的也补上再对一遍。
    /// `None`（`--env`）⇒ 到了时刻的全试。
    #[allow(clippy::too_many_arguments)]
    fn reconcile(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        te: &TripEnv,
        root: &str,
        conn: &mut dyn Conn,
        beat: Duration,
        needs: Option<&BTreeSet<String>>,
    ) -> Result<EnvCaps, Recon> {
        let project = project_name(plan);
        let check = decl.check_script(&project, &plan.tree);
        let mut seen = self.env_check(h, plan, te, conn, beat, &check)?;
        // 缺的里头：`only` 在那台不成立的不装；上回装不上、还没到再试时刻的不试；到了时刻的，不要它能力的作业也不为它补装、不等它
        let due = |s: &Self, it: &environ::Item, seen: &environ::Seen| {
            let d = it.dir_name();
            if seen.ok.contains(&d)
                || seen.off.contains(&d)
                || s.state.env_fail(&h.name, &d).is_some()
            {
                return false;
            }
            !s.state.env_failed_before(&h.name, &d)
                || it.caps.is_empty()
                || needs.is_none_or(|n| it.caps.iter().any(|(c, _)| wants_cap(n, c)))
        };
        // 作业那一趟：报能力、而能力一样都不是这一趟要的 ⇒ 这一趟先不装（不报能力的照补，看不出谁要它）
        let not_needed = |it: &environ::Item| {
            needs.is_some_and(|n| {
                !it.caps.is_empty() && !it.caps.iter().any(|(c, _)| wants_cap(n, c))
            })
        };
        let (mut later, missing): (Vec<&environ::Item>, Vec<&environ::Item>) = decl
            .items
            .iter()
            .filter(|it| due(self, it, &seen))
            .partition(|it| not_needed(it));
        if !missing.is_empty() {
            self.install_missing(h, plan, decl, te, root, conn, beat, &missing)?;
            seen = self.env_check(h, plan, te, conn, beat, &check)?;
        }
        // 补完还缺这一趟要的、而有先没装的 ⇒ 那几项也补上再对一遍（一项的探针用得着另一项的程序）
        // 只在缺的那样是装好了的项探出来没合上时（rsync · 没有哪项报的 · 自己没装上的补了也不会有）
        let missed_here = |seen: &environ::Seen| {
            needs.is_some_and(|n| {
                unmet(n, &seen.caps, &seen.vals)
                    .iter()
                    .any(|w| seen.miss.contains_key(need_name(w)))
            })
        };
        if missed_here(&seen) && !later.is_empty() {
            let rest = std::mem::take(&mut later);
            self.install_missing(h, plan, decl, te, root, conn, beat, &rest)?;
            seen = self.env_check(h, plan, te, conn, beat, &check)?;
        }
        if let Err(e) = self.state.set_cache_sizes(&h.name, &seen.cache) {
            self.log(&h.name, plan, &format!("无法记录缓存占用（{e}）"));
        }
        let not_ok = |it: &&environ::Item| !seen.ok.contains(&it.dir_name());
        let c = EnvCaps {
            decl: decl.digest.clone(),
            failed: decl
                .items
                .iter()
                .filter(not_ok)
                .map(|it| it.name.clone())
                .collect(),
            later: later
                .iter()
                .copied()
                .filter(not_ok)
                .map(|it| it.name.clone())
                .collect(),
            off: decl
                .items
                .iter()
                .filter(|it| seen.off.contains(&it.dir_name()))
                .map(|it| it.name.clone())
                .collect(),
            miss: decl.miss_words(&seen),
            sys: seen.sys.clone(),
            caps: seen.caps.clone(),
            vals: seen.vals.clone(),
            dirs: seen.ok.clone(),
        };
        // 记不下 ⇒ 下一圈又当没对过账、又连那台：算没对成
        self.state
            .set_env_caps(&h.name, &project, &c)
            .map_err(|e| Recon::Short(format!("无法记录对账结果（{e}）")))?;
        Ok(c)
    }

    /// 补装这几项（同一台同一时刻只一趟，拿不到锁 ⇒ `Busy`）：一项一项补，补不上只记下这一项（照回数退避再试，
    /// queue::env_retry_after），接着补别的；只有连接断了算整台的。
    #[allow(clippy::too_many_arguments)]
    fn install_missing(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        te: &TripEnv,
        root: &str,
        conn: &mut dyn Conn,
        beat: Duration,
        missing: &[&environ::Item],
    ) -> Result<(), Recon> {
        let _lock = match self.state.try_env(&h.name) {
            Ok(Some(l)) => l,
            Ok(None) => return Err(Recon::Busy),
            Err(e) => return Err(Recon::Short(format!("无法获取该机器的补装锁：{e}"))),
        };
        let names: Vec<&str> = missing.iter().map(|it| it.name.as_str()).collect();
        self.note(&format!(
            "{} 缺少环境声明里的 {}：补装",
            h.name,
            names.join(" · ")
        ));
        for it in missing {
            let d = it.dir_name();
            let why = match self.install_one(h, plan, decl, te, root, conn, beat, it) {
                Ok(()) => String::new(),
                Err(Recon::Short(why)) => why,
                Err(e) => return Err(e),
            };
            if why.is_empty() {
                self.log(&h.name, plan, &format!("已安装环境项 {d}"));
            } else {
                self.log(&h.name, plan, &format!("环境项 {d} 安装失败：{why}"));
                self.note(&format!(
                    "{} 安装 {} 失败（{why}）：该机器不报告它的能力",
                    h.name, it.name
                ));
            }
            self.state.set_env_fail(&h.name, &d, &why);
        }
        Ok(())
    }

    /// 补装一项：有档的先叫那台自己下（下 · 核 · 解 · 换前缀都在那台），下不成 ⇒ 本机边下边经这条连接把字节转给那台的节点
    ///（不落盘），那台照同一条路核 · 解；再在那台跑 setup。补不上 ⇒ `Short(为什么)`；连接断了 ⇒ `Lost`。
    #[allow(clippy::too_many_arguments)]
    fn install_one(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        te: &TripEnv,
        root: &str,
        conn: &mut dyn Conn,
        beat: Duration,
        it: &environ::Item,
    ) -> Result<(), Recon> {
        // 有档的先叫那台自己下（不从开发机送大包）；下不成 ⇒ 本机边下边经这条连接转字节过去，日志带节点回的整句原因
        if !it.fetch.is_empty() {
            match self.ask_fetch(h, plan, conn, beat, it, false) {
                Ok(None) => {}
                Ok(Some(why)) => {
                    let what = format!(
                        "{} 自行下载 {} 失败：{why}，改由本机经连接传输",
                        h.name, it.name
                    );
                    self.log(&h.name, plan, &what);
                    self.note(&what);
                    match self.ask_fetch(h, plan, conn, beat, it, true) {
                        Ok(None) => {}
                        Ok(Some(why)) => {
                            return Err(Recon::Short(format!("从本机经连接传输也失败：{why}")))
                        }
                        Err(why) => return Err(Recon::Lost(why)),
                    }
                }
                Err(why) => return Err(Recon::Lost(why)),
            }
        }
        match self.aux(h, plan, te, conn, beat, "", decl.install_script(root, it)) {
            Ok((0, _)) => Ok(()),
            Ok((c, out)) => Err(Recon::Short(format!("setup 退 {c}：{}", tail(&out)))),
            Err((why, _)) => Err(Recon::Lost(why)),
        }
    }

    /// 叫那台自己把这一项的档（`archives`：声明里的，或调度端送进那台 `env/<目录名>.src/` 的 `file://` 那几份）下进 `<根>/env/<目录名>/`、核好、解好（fetch 帧），照发心跳等它回 fetched。
    /// `Ok(None)` 成了 · `Ok(Some(为什么))` 那台下不成（节点回的整句）· `Err` 连接断了 · 心跳断 · 过了一趟时限。
    fn ask_fetch(
        &mut self,
        h: &Host,
        plan: &Plan,
        conn: &mut dyn Conn,
        beat: Duration,
        it: &environ::Item,
        feed: bool,
    ) -> Result<Option<String>, String> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let ask = Frame::Fetch(devsched_wire::Fetch {
            id,
            dir: it.dir_name(),
            archives: it.fetch.clone(),
            feed,
        });
        if conn.send(&ask).is_err() {
            return Err("中途断开（让该机器下载文件时）".into());
        }
        // feed ⇒ 另起一条线程照先后读本机这头的字节（只在内存里过一截），交给这里转成 feed 帧；
        // 读卡住了这里照旧发心跳。那台先回了 fetched ⇒ 这边一走，通道断了，那条线程跟着停
        let (ftx, frx) = std::sync::mpsc::sync_channel::<devsched_wire::Feed>(4);
        let mut feeding = feed;
        if feed {
            let archives = it.fetch.clone();
            std::thread::spawn(move || feed_bytes(id, &archives, &ftx));
        }
        let limit = if feed {
            feed_limit(trip_limit_of(h, plan.project.as_ref()), &it.fetch)
        } else {
            trip_limit_of(h, plan.project.as_ref())
        };
        let t0 = Instant::now();
        let mut last_beat = Instant::now();
        let mut last_seen = Instant::now();
        loop {
            if t0.elapsed() >= limit {
                return Err(format!("该机器下载 {} 超过了作业时限", it.name));
            }
            if last_beat.elapsed() >= beat {
                if conn.send(&Frame::Beat).is_err() {
                    return Err("中途断开（该机器下载文件时）".into());
                }
                last_beat = Instant::now();
            }
            if last_seen.elapsed() > beat * 3 + Duration::from_secs(1) {
                return Err("心跳中断（该机器下载文件时）".into());
            }
            let wait = if feeding {
                match frx.recv_timeout(Duration::from_millis(50).min(beat)) {
                    Ok(f) => {
                        if conn.send(&Frame::Feed(f)).is_err() {
                            return Err("中途断开（向该机器传输文件时）".into());
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => feeding = false,
                }
                Duration::ZERO
            } else {
                beat.max(Duration::from_millis(1))
            };
            match conn.recv_timeout(wait) {
                Recv::Frame(f) => {
                    last_seen = Instant::now();
                    match f {
                        Frame::Fetched(f) if f.id == id => return Ok(f.error),
                        // 节点不认这一帧（说不上是哪一趟的错）⇒ 当那台下不成，照它说的
                        Frame::Error(e) if e.job.is_none() => return Ok(Some(e.msg)),
                        _ => {}
                    }
                }
                Recv::Timeout | Recv::Bad(_) => {}
                Recv::Closed => return Err("中途断开（该机器下载文件时）".into()),
            }
        }
    }

    fn env_check(
        &mut self,
        h: &Host,
        plan: &Plan,
        te: &TripEnv,
        conn: &mut dyn Conn,
        beat: Duration,
        script: &str,
    ) -> Result<environ::Seen, Recon> {
        match self.aux(h, plan, te, conn, beat, "", script.to_string()) {
            Ok((0, out)) => Ok(environ::parse_check(&out)),
            Ok((c, out)) => Err(Recon::Short(format!("对账作业退 {c}：{}", tail(&out)))),
            Err((why, _)) => Err(Recon::Lost(why)),
        }
    }

    /// 树送到了之后：这棵树记的项变了（或一天没删过）⇒ 删那台没人记着的环境项；触发文件变了的项预热。
    /// 预热没成只说一句、照常派；连接断了 ⇒ `Err`。
    #[allow(clippy::too_many_arguments)]
    fn env_after_sync(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        te: &TripEnv,
        root: &str,
        conn: &mut dyn Conn,
        beat: Duration,
    ) -> Result<(), String> {
        let project = project_name(plan);
        let using = decl.dir_names();
        let refs = using.join("\n");
        let due = match self.state.env_refs(&h.name, &project, &plan.tree) {
            Some((r, at)) => r != refs || at.elapsed().is_ok_and(|e| e >= ENV_REFS_EVERY),
            None => true,
        };
        if due {
            if let Ok(Some(_lock)) = self.state.try_env(&h.name) {
                match self.aux(h, plan, te, conn, beat, "", environ::keep_script(&using)) {
                    Ok((0, out)) => {
                        let gone: Vec<&str> =
                            out.lines().filter(|l| l.starts_with("del")).collect();
                        for n in out.lines().filter_map(|l| l.strip_prefix("delcache ")) {
                            self.state.forget_cache(&h.name, n.trim());
                        }
                        if !gone.is_empty() {
                            self.log(
                                &h.name,
                                plan,
                                &format!("已删除无人引用的环境项：{}", gone.join(" · ")),
                            );
                            self.state.forget_env_caps(&h.name);
                        }
                        self.state
                            .set_env_refs(&h.name, &project, &plan.tree, &refs);
                    }
                    Ok((c, out)) => self.log(
                        &h.name,
                        plan,
                        &format!("删除环境项的作业退出码 {c}：{}", tail(&out)),
                    ),
                    Err((why, _)) => return Err(why),
                }
            }
        }
        for it in decl.items.iter().filter(|it| it.warm.is_some()) {
            let Some(dg) = Decl::warm_digest(it, &plan.root) else {
                continue;
            };
            if self
                .state
                .warmed(&h.name, &project, &plan.tree, &it.name)
                .as_deref()
                == Some(dg.as_str())
            {
                continue;
            }
            self.note(&format!("{} 上预热 {}", h.name, it.name));
            match self.aux(h, plan, te, conn, beat, &plan.tree, decl.warm_cmd(root, it)) {
                Ok((0, _)) => self
                    .state
                    .set_warmed(&h.name, &project, &plan.tree, &it.name, &dg),
                Ok((c, out)) => self.note(&format!(
                    "{} 上预热 {} 退出码 {c}：{}",
                    h.name,
                    it.name,
                    tail(&out)
                )),
                Err((why, _)) => return Err(why),
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn trip(
        &mut self,
        h: &Host,
        plan: &Plan,
        decl: &Decl,
        ticket: &Ticket,
        excluded: &mut Excluded,
        t_enter: Instant,
    ) -> Trip {
        let mut conn = match self.connector.open(h) {
            Ok(c) => c,
            // 推节点程序那一下就连接不成：远端连接不成（冷它、换下一台）
            Err(e) if e.kind() == io::ErrorKind::HostUnreachable => {
                return self.remote_fail(h, plan, excluded, &e.to_string());
            }
            // 本机这边就起不了连接（没写 base= · 起不了 ssh · 本机节点程序不对）：不怪那台；连得上却断的走下面的「连上就断了」
            Err(e) => return Trip::LocalPrepFailed(format!("无法建立到 {} 的连接：{e}", h.name)),
        };
        let (hello, facts) = match self.wait_hello(conn.as_mut()) {
            Ok(x) => x,
            Err(why) => {
                self.connector.forget(h);
                return self.remote_fail(h, plan, excluded, &why);
            }
        };
        self.state.set_seen(&h.name, &facts);
        if self.state.note_root(&h.name, &hello.root, &hello.root_id) {
            self.connector.keep_pushed(h);
            self.note(&format!(
                "{} 的根目录已更换（被清理或重启后丢失）：该机器的记录作废，照常对账补装",
                h.name
            ));
        }
        if hello.proto != devsched_wire::proto() {
            return self.remote_fail(
                h,
                plan,
                excluded,
                &format!(
                    "协议指纹不同（该机器 {}，本机 {}）",
                    hello.proto,
                    devsched_wire::proto()
                ),
            );
        }
        // 心跳间隔：不长于节点时限的三分之一
        let hb = Duration::from_secs(hello.heartbeat_timeout_s.max(1));
        let beat = self.timing.beat.min(hb / 3);
        // 这台要装的那一份：去掉主机表 env_skip 写到的项
        let decl = &host_decl(h, decl);
        let te = decl.trip_env(&hello.root, &tree_root_on(&hello.root, plan));
        // 环境：记下的对账结果还作数就照它；不然交一趟环境作业对账（缺的补装，装不上的项只是不报它的能力）
        let needs = self.trip_needs(h, plan);
        let known = match self.known_caps(h, plan, decl) {
            Some(c) => c,
            None => match self.reconcile(
                h,
                plan,
                decl,
                &te,
                &hello.root,
                conn.as_mut(),
                beat,
                Some(&needs),
            ) {
                Ok(c) => c,
                Err(Recon::Lost(why)) => return self.remote_fail(h, plan, excluded, &why),
                Err(Recon::Busy) => match self.stale_caps_cover(h, plan, decl) {
                    Some(c) => {
                        self.note(&format!(
                            "另一个作业正在给 {} 补装环境：按上次对账的能力调度",
                            h.name
                        ));
                        c
                    }
                    None => {
                        self.log(
                            &h.name,
                            plan,
                            "另一个作业正在给该机器补装环境 · 本次作业要的还未装上 · 重新排队",
                        );
                        conn.close();
                        return Trip::Requeue;
                    }
                },
                Err(Recon::Short(why)) => {
                    self.rule_out(h, plan, format!("环境对账失败：{why}"), excluded);
                    conn.close();
                    return Trip::Requeue;
                }
            },
        };
        // 装不上的项不给作业它的变量 · PATH 段 · 服务，也不预热
        let decl = &decl.without(&known.failed);
        let te = decl.trip_env(&hello.root, &tree_root_on(&hello.root, plan));
        let lack = unmet(&needs, &known.caps, &known.vals);
        if !lack.is_empty() {
            let said = lack_words(&lack, &known);
            let said = if said.is_empty() {
                String::new()
            } else {
                format!("（{}；该机器 {}）", said.join("；"), known.sys)
            };
            self.log(
                &h.name,
                plan,
                &format!(
                    "能力不足（缺 {:?}）{said} · 不调度",
                    lack.iter().collect::<Vec<_>>()
                ),
            );
            conn.close();
            return Trip::Requeue;
        }
        let rw = Rewriter::new(plan, &hello.root);
        // 产物目录放内存盘的那台：输出里内存盘里的真路径回来也改成本机路径
        let rw = match ramdisk_of(h) {
            Some((dir, _)) => rw.with_ramdisk(dir),
            None => rw,
        };
        // 连上就记这棵树（连它的树外产物目录）用过：列树 · 送源码之前，送着的时候别路删树它不是最旧的
        if let Some(p) = &plan.project {
            for n in rw.own_names() {
                self.state.touch_used_from(&h.name, &p.name, n, &plan.root);
            }
        }
        // 这一趟用着的那几项缓存记下用过
        for it in &decl.items {
            self.state.touch_cache_used(&h.name, &it.name);
        }
        // 门槛之前：树过了棵数上限先删最久没用的（盘只由门槛与停线管）；缓存合计过了上限也是
        self.prune_trees(h, plan, &rw, conn.as_mut());
        self.prune_caches(h, plan, decl, conn.as_mut());
        // 那台先扣在跑的号与排在前面、预留着它的号的申请
        let ours = self.state.claimed(&h.name, &ticket.info.name);
        let want = self
            .state
            .want(plan)
            .plus(self.state.reserved(&h.name, &ticket.info));
        match gate(h, &facts, want, ours) {
            Ok(()) => {}
            // 机器那一层没放行 ⇒ 冷那台（免得每圈重连）；这一趟装不下 ⇒ 不冷，别的小号照派它
            Err(Deny::Machine(why)) => {
                self.cool_host(h, plan, COOL_GATE, excluded);
                self.log(&h.name, plan, &format!("门槛未放行：{why}"));
                conn.close();
                return Trip::Requeue;
            }
            Err(Deny::Fit(why)) => {
                self.log(&h.name, plan, &format!("资源不足：{why}"));
                conn.close();
                return Trip::Requeue;
            }
        }
        // 作业的变量：调用方带的 ＜ 环境声明给的 ＜ 项目配置 `set` 写死的 ＜ 调度自己设的
        let mut env = plan
            .project
            .as_ref()
            .map(|p| carried(p, &plan.vars))
            .unwrap_or_default();
        env.extend(te.env.clone());
        if let Some(p) = &plan.project {
            env.extend(crate::env::forced(p));
        }
        env.extend(crate::env::granted(plan).map(|(k, v)| (k.to_string(), v)));
        // 送树锁：同一棵树的另一段正往这台送 ⇒ 等它送完（照发心跳）；调用方没了 · 等过 [`SEND_WAIT`]（那一趟送不完）⇒ 回队里。
        // 拿到了一直拿到交作业之前
        let (state, poll, gone) = (&self.state, self.timing.poll, self.gone);
        let t_send = Instant::now();
        let sending = beating(conn.as_mut(), beat, || loop {
            match state.try_send(plan, &h.name) {
                Ok(Some(l)) => break Ok(l),
                Ok(None) if gone().is_none() && t_send.elapsed() < SEND_WAIT => {
                    std::thread::sleep(poll)
                }
                Ok(None) => break Err(None),
                Err(e) => break Err(Some(format!("无法获取送树锁：{e}"))),
            }
        });
        let sending = match sending {
            Ok(l) => l,
            Err(why) => {
                conn.close();
                // 调用方没了 · 等太久 ⇒ 回队里（调用方没了那一圈照它收尾）
                if why.is_none() && gone().is_none() {
                    self.log(&h.name, plan, "等待其他作业传输同一棵树超过上限 · 重新排队");
                }
                return why.map_or(Trip::Requeue, Trip::LocalPrepFailed);
            }
        };
        let syncer = self.syncer;
        // 送源码那一截单独量（从拿到送树锁到送完；等送树锁那一截不算），记进跑完那一行的「送 Ms」
        let t_sync = Instant::now();
        let synced = beating(conn.as_mut(), beat, || syncer.sync(h, plan, &rw));
        let sent = t_sync.elapsed();
        if let Err(e) = synced {
            conn.close();
            return match e {
                SyncError::Local(why) => Trip::LocalPrepFailed(why),
                SyncError::Remote(why) => {
                    self.remote_fail(h, plan, excluded, &format!("传输源码失败：{why}"))
                }
            };
        }
        // 树送到了：删没人记着的环境项（记的变了当场，没变一天一回）· 触发文件变了的预热
        if let Err(why) = self.env_after_sync(h, plan, decl, &te, &hello.root, conn.as_mut(), beat)
        {
            return self.remote_fail(h, plan, excluded, &why);
        }
        drop(sending);
        let job = Job {
            job: 1,
            project: plan
                .project
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "_".into()),
            tree: plan.tree.clone(),
            rel: rel_for_job(&plan.rel),
            argv: rw.out_argv(&plan.argv),
            env: rw.out_env(&env),
            nice: h.num("nice").map(|n| n as i32),
            path: te.path.clone(),
            services: te.services.clone(),
            ramdisk: ramdisk_for(h, plan, &rw, &hello.root),
            sandbox: match h.sandbox_for(&plan.needs) {
                Ok(true) => h.sandbox().map(|prog| devsched_wire::Sandbox {
                    prog: prog.to_string(),
                    rw: rw.own_names().to_vec(),
                }),
                Ok(false) => None,
                Err(cap) => {
                    self.note(&format!(
                        "{} 写了 sandbox={cap}，本次作业自己要 {cap}（在沙箱里无法启动），不进沙箱",
                        h.name
                    ));
                    None
                }
            },
        };
        let trip_lim = trip_limit_from(h, plan);
        self.note(&format!("→ {} · 时限 {trip_lim}", h.name));
        // 从交作业帧起到这一趟收完：INT · TERM · HUP 只记下（`gone` 照它报收到信号），发 cancel 收尾，不当场死
        let _signals = CatchSignals::install();
        if conn.send(&Frame::Job(job.into())).is_err() {
            return self.remote_fail(h, plan, excluded, "中途断开（提交作业时）");
        }
        let raw_path = self
            .state
            .log_dir()
            .join(format!("{}.{}.raw", ticket.info.name, h.name));
        let _ = std::fs::create_dir_all(self.state.log_dir());
        let mut raw = std::fs::File::create(&raw_path).ok();
        self.state.prune_raw(&raw_path, RAW_LOG_CAP);
        let t0 = Instant::now();
        let mut last_seen = Instant::now();
        let mut last_beat = Instant::now();
        let limit = trip_lim.dur();
        let mut timed_out = false;
        let mut abandoned: Option<Gone> = None;
        // 一条路径可能被拆在两帧之间：两路各攒到换行再改回本机写法。
        let mut pend = [Pending::default(), Pending::default()];
        loop {
            if !timed_out && t0.elapsed() >= limit {
                // 整趟时限到：叫节点照停作业整组收，等它的退出帧
                timed_out = true;
                let _ = conn.send(&Frame::Stop(devsched_wire::Stop { job: 1 }));
            }
            if abandoned.is_none() && !timed_out {
                if let Some(g) = (self.gone)() {
                    // 不要了（调用方没了 · 收到信号）：发 cancel（节点停这条连接上的作业、不算断了），等退出帧收尾
                    abandoned = Some(g);
                    let _ = conn.send(&Frame::Cancel);
                }
            }
            if last_beat.elapsed() >= beat {
                if conn.send(&Frame::Beat).is_err() {
                    if let Some(g) = abandoned {
                        return self.gave_up(h, plan, g);
                    }
                    return self.cut_midway(h, plan, excluded, conn.as_mut(), "中途断开");
                }
                last_beat = Instant::now();
            }
            if last_seen.elapsed() > hb {
                self.flush_pending(&mut pend, &rw);
                if let Some(g) = abandoned {
                    conn.close();
                    return self.gave_up(h, plan, g);
                }
                let t = self.cut_midway(h, plan, excluded, conn.as_mut(), "心跳中断");
                conn.close();
                return t;
            }
            let wait = beat
                .saturating_sub(last_beat.elapsed())
                .max(Duration::from_millis(1));
            match conn.recv_timeout(wait) {
                Recv::Frame(f) => {
                    last_seen = Instant::now();
                    match f {
                        Frame::Out(o) => {
                            if let Some(r) = raw.as_mut() {
                                let _ = r.write_all(o.data.as_bytes());
                            }
                            let (i, w): (usize, &mut dyn Write) = match o.stream {
                                Stream::Stdout => (0, &mut *self.out),
                                Stream::Stderr => (1, &mut *self.err),
                            };
                            let text = pend[i].feed(&rw, &o.data);
                            let _ = w.write_all(text.as_bytes());
                            let _ = w.flush();
                        }
                        Frame::Exit(e) => {
                            self.flush_pending(&mut pend, &rw);
                            conn.close();
                            let ran = t0.elapsed().as_secs();
                            let waited = (t0 - t_enter).as_secs();
                            if timed_out {
                                self.log(
                                    &h.name,
                                    plan,
                                    &format!(
                                        "超时（作业时限 {}s）· 已停止作业 · 退 {EXIT_TIMEOUT} · 不冷却",
                                        limit.as_secs()
                                    ),
                                );
                                self.say(&format!(
                                    "超时：{} 上本次作业超过了作业时限 {trip_lim}，作业已整组停止",
                                    h.name
                                ));
                                return Trip::Finished(EXIT_TIMEOUT);
                            }
                            if let Some(g) = abandoned {
                                return self.gave_up(h, plan, g);
                            }
                            if e.stop == StopReason::Done {
                                if let Err(t) = self.pull_back(h, plan, &rw, ticket, excluded) {
                                    return t;
                                }
                            }
                            // 向上取整秒，不超过等的那一格（`送` 是 `等` 里的一截）
                            let sent = (sent.as_millis().div_ceil(1000) as u64).min(waited);
                            return self.on_exit(h, plan, e, excluded, (waited, sent), ran);
                        }
                        Frame::Error(e) => {
                            self.log(&h.name, plan, &format!("节点报错：{}", e.msg));
                            self.note(&format!("{}：{}", h.name, e.msg));
                        }
                        _ => {}
                    }
                }
                Recv::Bad(_) => {}
                // 一阵没有新输出：留着的半行放出去（提示符这类不带换行的不久等）
                Recv::Timeout => self.flush_pending(&mut pend, &rw),
                Recv::Closed => {
                    self.flush_pending(&mut pend, &rw);
                    if let Some(g) = abandoned {
                        return self.gave_up(h, plan, g);
                    }
                    return self.cut_midway(h, plan, excluded, conn.as_mut(), "中途断开");
                }
            }
        }
    }

    /// 作业跑着时连接断开 · 心跳发不出去（还没发过 `cancel`）：先问一回还要不要，不要了照「不要了」收尾、不冷
    ///（调用方按进程树连 ssh 一起收时，ssh 先死、调度进程只记下信号）；本机这头的连接进程是被信号停掉的 ⇒ 回队里、不冷；
    /// 都不是才算远端半路断。
    fn cut_midway(
        &mut self,
        h: &Host,
        plan: &Plan,
        excluded: &mut Excluded,
        conn: &mut dyn Conn,
        why: &str,
    ) -> Trip {
        if let Some(g) = (self.gone)() {
            conn.close();
            return self.gave_up(h, plan, g);
        }
        if conn.killed_here() {
            conn.close();
            self.log(
                &h.name,
                plan,
                &format!("本机侧的连接被停止（{why}）· 重新排队 · 不冷却"),
            );
            self.note(&format!("{} 本次作业本机侧的连接被停止：重新排队", h.name));
            return Trip::Requeue;
        }
        self.remote_fail(h, plan, excluded, why)
    }

    /// 这一趟不要了（发过 `cancel`）：照停了收尾——退出帧到了 · 节点没回（心跳断 · 连接断）都一样，记一行、说一句、不冷那台。
    fn gave_up(&mut self, h: &Host, plan: &Plan, g: Gone) -> Trip {
        let (why, code) = gone_words(g);
        self.log(
            &h.name,
            plan,
            &format!("{why} · 已停止作业 · 退 {code} · 不冷却"),
        );
        self.say(&format!("{why}：{} 上本次作业已停止", h.name));
        Trip::Finished(code)
    }

    /// 申请 own 的趟在可信那台跑完：点名的几处拉进暂存、照送出清单同一套排除写回树里（`devsched-policy`）。
    /// 不拉的趟什么都不做；拉不成 ⇒ 本机这边的改在本机跑，那台那边的冷那台、回队里。
    fn pull_back(
        &mut self,
        h: &Host,
        plan: &Plan,
        rw: &Rewriter,
        ticket: &Ticket,
        excluded: &mut Excluded,
    ) -> Result<(), Trip> {
        let trust = h.trust();
        let Some(p) = plan
            .project
            .as_ref()
            .filter(|_| devsched_policy::may_pull(trust, plan.own))
        else {
            return Ok(());
        };
        let to_paths = |k: &str| -> Vec<std::path::PathBuf> {
            p.list(k)
                .into_iter()
                .map(std::path::PathBuf::from)
                .collect()
        };
        let stage = self.state.dir.join("pull").join(&ticket.info.name);
        let _ = std::fs::remove_dir_all(&stage);
        let got = std::fs::create_dir_all(&stage)
            .map_err(|e| SyncError::Local(format!("无法创建暂存目录 {}：{e}", stage.display())))
            .and_then(|_| self.syncer.pull(h, plan, rw, &stage))
            .and_then(|_| {
                devsched_policy::apply_pull(
                    &stage,
                    &plan.root,
                    &to_paths("pull"),
                    &to_paths("pulldirs"),
                    &devsched_policy::ExcludeList::parse(p.get("exclude")),
                )
                .map_err(|e| SyncError::Local(format!("无法写回树：{e}")))
            });
        let _ = std::fs::remove_dir_all(&stage);
        match got {
            Ok(done) => {
                let what = format!(
                    "拉回 {}：写入 {} 份 · 删除 {} 份",
                    h.name,
                    done.written.len(),
                    done.removed.len()
                );
                self.log(&h.name, plan, &what);
                self.note(&what);
                Ok(())
            }
            Err(SyncError::Local(why)) => Err(Trip::LocalPrepFailed(format!("拉回失败：{why}"))),
            Err(SyncError::Remote(why)) => {
                Err(self.remote_fail(h, plan, excluded, &format!("拉回失败：{why}")))
            }
        }
    }

    fn flush_pending(&mut self, pend: &mut [Pending; 2], rw: &Rewriter) {
        for (i, p) in pend.iter_mut().enumerate() {
            let text = p.flush(rw);
            if text.is_empty() {
                continue;
            }
            let w: &mut dyn Write = if i == 0 {
                &mut *self.out
            } else {
                &mut *self.err
            };
            let _ = w.write_all(text.as_bytes());
            let _ = w.flush();
        }
    }

    fn on_exit(
        &mut self,
        h: &Host,
        plan: &Plan,
        e: devsched_wire::Exit,
        excluded: &mut Excluded,
        (waited, sent): (u64, u64),
        ran: u64,
    ) -> Trip {
        // 那台刚用过：清根的时长从这一刻起算（远端照收尾那一刻算闲）
        self.state.touch_root(&h.name);
        let why = match e.breach {
            Some(b) => b.name().to_string(),
            None => String::new(),
        };
        match e.stop {
            StopReason::Done => {
                let code = e.code;
                self.log(
                    &h.name,
                    plan,
                    &format!(
                        "退 {} · 等 {waited}s · 送 {sent}s · 跑 {ran}s{}",
                        code.map(|c| c.to_string()).unwrap_or("信号".into()),
                        measured_words(e.cpu_ms, e.mem_mib, e.threads, ran),
                    ),
                );
                match code {
                    Some(c) => Trip::Finished(c),
                    None => {
                        self.say(&format!(
                            "{} 的退出帧未带退出码（帧形规定 done 必带）：按未完成处理",
                            h.name
                        ));
                        Trip::Finished(1)
                    }
                }
            }
            StopReason::Breach | StopReason::Threads => {
                let what = if e.stop == StopReason::Threads {
                    "线程上限".to_string()
                } else {
                    format!("触发停止阈值 {why}")
                };
                self.cool_host(h, plan, COOL_BREACH, excluded);
                self.log(
                    &h.name,
                    plan,
                    &format!("{what} · 重新排队（该机器冷却 {COOL_BREACH} 秒）"),
                );
                self.note(&format!(
                    "{} 上本次作业{what}：重新排队，以上输出作废",
                    h.name
                ));
                Trip::Requeue
            }
            StopReason::Spawn => {
                self.cool_host(h, plan, COOL_SPAWN, excluded);
                self.log(
                    &h.name,
                    plan,
                    &format!(
                        "无法启动进程 · 重新排队（该机器冷却 {} 分钟）",
                        COOL_SPAWN / 60
                    ),
                );
                self.note(&format!("{} 无法启动进程：重新排队", h.name));
                Trip::Requeue
            }
            StopReason::TmpPath => {
                let base = h.opt("base").unwrap_or("?");
                excluded.insert(h.name.clone(), format!("根目录过长（{base}）"));
                self.log(
                    &h.name,
                    plan,
                    &format!("根目录过长（{base}）· 临时目录路径超长 · 本次作业不再调度到该机器 · 重新排队"),
                );
                self.note(&format!(
                    "{} 的根目录过长（{base}：根目录 ＋ /t/xxxx ＋ 80 字节 socket 后缀须 < 108）：本次作业不调度到它",
                    h.name
                ));
                Trip::Requeue
            }
            StopReason::Heartbeat => self.remote_fail(h, plan, excluded, "节点报告心跳中断"),
            StopReason::Stopped => self.remote_fail(h, plan, excluded, "节点停止了作业"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HostTable;
    use crate::testkit::*;
    use devsched_wire::{Kind, StopReason};
    use std::path::{Path, PathBuf};

    fn quick() -> Timing {
        Timing {
            poll: Duration::from_millis(20),
            beat: Duration::from_millis(50),
            hello: Duration::from_secs(5),
            nag: STUCK_AFTER,
            minute: Duration::from_secs(60),
        }
    }

    /// 这一趟最多排 `s` 秒（项目配置 `wait_s`；测试里没写的由 `World::run` 补 5 秒）。
    fn waits(mut p: Plan, s: &str) -> Plan {
        p.project
            .as_mut()
            .expect("测试的计划带项目")
            .keys
            .insert("wait_s".into(), s.into());
        p
    }

    struct World {
        tmp: TempDir,
        conn: FakeConnector,
        sync: FakeSync,
        local: FakeLocal,
        out: Buf,
        err: Buf,
        /// 这一趟还要不要：0 一直要 · 1 调用方一直不在 · 2 交出作业之后调用方不在 · 3 交出作业之后收到 SIGINT ·
        /// 4 连接读到断了的那一下起收到 SIGTERM（调用方按进程树连 ssh 一起收的样子：断在问之前）
        gone: std::sync::atomic::AtomicU8,
        /// 有连接读到过断了
        closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// 连接报本机这头的连接进程是被信号停掉的（`Conn::killed_here`）
        killed: std::sync::atomic::AtomicBool,
        /// 本机今天写了多少（字节）；None ＝ 量不到
        written: std::sync::Mutex<Option<u64>>,
        /// 本机那一支每问一次子进程写盘量就取走一个（空了 ⇒ 0）
        child: std::sync::Mutex<Vec<u64>>,
        /// 这几台远端连接不成（连接器报 `HostUnreachable`：推节点程序那一下 ssh 就不通）
        down: std::sync::Mutex<BTreeSet<String>>,
        /// 置上 ⇒ 交出去的作业（不是环境作业）回的退出帧先压着、放下才交给调度（至多压 10 秒）：
        /// 要看「跑着的号」的判据靠它让那一趟停在跑着，不靠赶上看一眼
        hold_exit: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    /// 假连接器外面再套一层：`down` 里的台远端连接不成，别的照假连接器。
    struct DownOr<'a> {
        inner: &'a FakeConnector,
        down: &'a std::sync::Mutex<BTreeSet<String>>,
        hold: &'a std::sync::Arc<std::sync::atomic::AtomicBool>,
        closed: &'a std::sync::Arc<std::sync::atomic::AtomicBool>,
        killed: &'a std::sync::atomic::AtomicBool,
    }

    /// 套在假连接外面：读到断了记下来；`killed_here` 照世界设的报。
    struct Seen {
        inner: Box<dyn Conn>,
        closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        killed: bool,
        /// 见 `World::hold_exit`
        hold: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// 这条连接上交出去的作业（带树的，不是环境作业）
        jobs: BTreeSet<u64>,
    }

    impl Conn for Seen {
        fn send(&mut self, f: &Frame) -> io::Result<()> {
            if let Frame::Job(j) = f {
                if !j.tree.is_empty() {
                    self.jobs.insert(j.job);
                }
            }
            self.inner.send(f)
        }
        fn recv_timeout(&mut self, d: Duration) -> Recv {
            let r = self.inner.recv_timeout(d);
            if matches!(r, Recv::Closed) {
                self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            if matches!(&r, Recv::Frame(Frame::Exit(e)) if self.jobs.contains(&e.job)) {
                let t0 = Instant::now();
                while self.hold.load(std::sync::atomic::Ordering::SeqCst)
                    && t0.elapsed() < Duration::from_secs(10)
                {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            r
        }
        fn close(&mut self) {
            self.inner.close()
        }
        fn killed_here(&mut self) -> bool {
            self.killed
        }
    }

    impl Connector for DownOr<'_> {
        fn open(&self, host: &Host) -> io::Result<Box<dyn Conn>> {
            if self.down.lock().unwrap().contains(&host.name) {
                self.inner.opened.lock().unwrap().push(host.name.clone());
                return Err(io::Error::new(
                    io::ErrorKind::HostUnreachable,
                    "假的：无法推送节点程序：rsync 退 255",
                ));
            }
            let inner = self.inner.open(host)?;
            Ok(Box::new(Seen {
                inner,
                closed: self.closed.clone(),
                killed: self.killed.load(std::sync::atomic::Ordering::SeqCst),
                hold: self.hold.clone(),
                jobs: BTreeSet::new(),
            }))
        }
    }

    impl World {
        fn new(hosts: &str, nodes: &[(&str, Node)]) -> World {
            let tmp = TempDir::new("dispatch");
            std::fs::create_dir_all(tmp.path().join("cfg/projects")).unwrap();
            std::fs::write(tmp.path().join("cfg/hosts"), hosts).unwrap();
            std::fs::create_dir_all(tmp.path().join("tree")).unwrap();
            World {
                tmp,
                conn: FakeConnector::with(nodes),
                sync: FakeSync::default(),
                local: FakeLocal::default(),
                out: Buf::default(),
                err: Buf::default(),
                gone: Default::default(),
                closed: Default::default(),
                killed: Default::default(),
                written: std::sync::Mutex::new(Some(0)),
                child: Default::default(),
                down: Default::default(),
                hold_exit: Default::default(),
            }
        }
        /// 在一个照这个世界搭的调度上做点什么（直接调它的方法）。
        fn with_sched<R>(&self, f: impl FnOnce(&mut Sched) -> R) -> R {
            let mut out = self.out.clone();
            let mut err = self.err.clone();
            let gone = || None;
            let written = || Some(0);
            let child = || Some(0);
            let conn = DownOr {
                inner: &self.conn,
                down: &self.down,
                hold: &self.hold_exit,
                closed: &self.closed,
                killed: &self.killed,
            };
            let mut s = Sched {
                cfg: Config::load(&self.tmp.path().join("cfg")).unwrap(),
                state: self.state(),
                connector: &conn,
                syncer: &self.sync,
                local: &self.local,
                out: &mut out,
                err: &mut err,
                timing: quick(),
                gone: &gone,
                written_today: &written,
                child_written: &child,
            };
            f(&mut s)
        }
        fn state(&self) -> State {
            State::new(self.tmp.path().join("state"))
        }
        fn root(&self) -> &Path {
            self.tmp.path()
        }
        fn run(&self, mut plan: Plan, timing: Timing) -> i32 {
            if let Some(p) = plan.project.as_mut() {
                p.keys.entry("wait_s".into()).or_insert_with(|| "5".into());
            }
            let mut out = self.out.clone();
            let mut err = self.err.clone();
            let gone = || {
                let ran = !self.conn.job_hosts().is_empty();
                match self.gone.load(std::sync::atomic::Ordering::SeqCst) {
                    1 => Some(Gone::Caller),
                    2 if ran => Some(Gone::Caller),
                    3 if ran => Some(Gone::Signal(libc::SIGINT)),
                    4 if self.closed.load(std::sync::atomic::Ordering::SeqCst) => {
                        Some(Gone::Signal(libc::SIGTERM))
                    }
                    _ => None,
                }
            };
            let written = || *self.written.lock().unwrap();
            let child = || {
                let mut c = self.child.lock().unwrap();
                Some(if c.is_empty() { 0 } else { c.remove(0) })
            };
            let conn = DownOr {
                inner: &self.conn,
                down: &self.down,
                hold: &self.hold_exit,
                closed: &self.closed,
                killed: &self.killed,
            };
            let mut s = Sched {
                cfg: Config::load(&self.tmp.path().join("cfg")).unwrap(),
                state: self.state(),
                connector: &conn,
                syncer: &self.sync,
                local: &self.local,
                out: &mut out,
                err: &mut err,
                timing,
                gone: &gone,
                written_today: &written,
                child_written: &child,
            };
            s.run(plan)
        }
        fn plan(&self, argv: &[&str]) -> Plan {
            plan_in(&self.tmp.path().join("tree"), argv)
        }
        fn log(&self) -> String {
            std::fs::read_to_string(self.state().log_dir().join("devsched.log")).unwrap_or_default()
        }
        /// 删掉日志：下一趟不照同类同树上回落的那台先派（只看行序的判据用）。
        fn forget_last_hosts(&self) {
            let _ = std::fs::remove_file(self.state().log_dir().join("devsched.log"));
        }
        /// 记下那台对这个项目（假树的 alpha）对过账、能力是 `caps`、那时装好的目录是 `dirs`（`<项名>-<摘要>`）。
        fn knows_dirs(&self, host: &str, caps: &[&str], dirs: &[&str]) {
            self.state()
                .set_env_caps(
                    host,
                    "alpha",
                    &EnvCaps {
                        decl: Decl::default_digest(),
                        caps: caps.iter().map(|s| s.to_string()).collect(),
                        dirs: dirs.iter().map(|s| s.to_string()).collect(),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        /// 记下那台对这个项目（假树的 alpha，没写环境声明）对过账、能力是 `caps`。
        fn knows(&self, host: &str, caps: &[&str]) {
            self.state()
                .set_env_caps(
                    host,
                    "alpha",
                    &EnvCaps {
                        decl: Decl::default_digest(),
                        caps: caps.iter().map(|s| s.to_string()).collect(),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        fn known(&self, host: &str) -> Option<BTreeSet<String>> {
            self.state()
                .env_caps_latest(host, "alpha")
                .filter(|(_, age)| *age <= crate::queue::CAPS_TTL)
                .map(|(c, _)| c.caps)
        }
        /// 那台对 alpha 记着的那一份对账结果的文件（测试里只记一份）。
        fn caps_file(&self, host: &str) -> PathBuf {
            std::fs::read_dir(self.state().dir.join("caps").join(host))
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("alpha@")
                })
                .expect("记着 alpha 的对账结果")
        }
        /// 一台假节点，环境作业在 `<临时>/<dir>` 这个沙箱根里真跑。
        fn sh_node(&self, host: &str, dir: &str) -> PathBuf {
            let r = self.root().join(dir);
            std::fs::create_dir_all(&r).unwrap();
            self.conn
                .nodes
                .lock()
                .unwrap()
                .insert(host.into(), vec![Node::new(&[]).in_sh(&r)]);
            r
        }
        /// 项目 alpha 写了环境声明（树里的 `tools`）、要这几样能力的一趟。
        fn decl_plan(&self, decl: &str, needs: &[&str]) -> Plan {
            std::fs::write(self.root().join("tree/tools"), decl).unwrap();
            let mut p = self.plan(&["cargo", "test"]);
            if let Some(pr) = p.project.as_mut() {
                pr.keys.insert("tools".into(), "tools".into());
            }
            p.needs = needs.iter().map(|s| s.to_string()).collect();
            p
        }
        fn env_report(&self, plan: &Plan) -> i32 {
            let mut out = self.out.clone();
            let mut err = self.err.clone();
            let gone = || None;
            let written = || Some(0);
            let child = || Some(0);
            let mut s = Sched {
                cfg: Config::load(&self.tmp.path().join("cfg")).unwrap(),
                state: self.state(),
                connector: &self.conn,
                syncer: &self.sync,
                local: &self.local,
                out: &mut out,
                err: &mut err,
                timing: quick(),
                gone: &gone,
                written_today: &written,
                child_written: &child,
            };
            s.env_report(plan, None)
        }
        /// 交到那台的作业（环境作业不算）带的变量名。
        fn job_vars(&self, i: usize) -> BTreeSet<String> {
            self.conn.jobs.lock().unwrap()[i]
                .1
                .env
                .keys()
                .cloned()
                .collect()
        }
    }

    /// 声明两项：`good` 一定装得上；`bad` 的 setup 记一笔「试过」，那台根下没有 `ok` 就退 3。
    const TWO_ITEMS: &str = "[good]\nprobe = echo good\ncap goodcap = ^good\nenv = GOOD_V={dir}\n\
        [bad]\nsetup = echo tried >> ../../tries; test -f ../../ok || exit 3\nprobe = echo bad\ncap badcap = ^bad\nenv = BAD_V={dir}\n";

    fn tries(root: &Path) -> usize {
        std::fs::read_to_string(root.join("tries"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    #[test]
    fn an_item_that_will_not_install_withholds_only_its_caps() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[]);
        let ra = w.sh_node("a", "ra");
        let rb = w.sh_node("b", "rb");
        std::fs::write(rb.join("ok"), "").unwrap();
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &["goodcap"]), quick()), 0);
        assert_eq!(
            w.conn.job_hosts(),
            ["a"],
            "不要 bad 的能力 ⇒ 照派 a：{}",
            w.err.text()
        );
        let v = w.job_vars(0);
        assert!(
            v.contains("GOOD_V") && !v.contains("BAD_V"),
            "装不上的项不给变量：{v:?}"
        );
        let k = w.known("a").unwrap();
        assert!(k.contains("goodcap") && !k.contains("badcap"), "{k:?}");
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &["badcap"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a", "b"], "要 bad 的能力 ⇒ 不派 a");
        assert_eq!(tries(&ra), 1);
        // a 上 bad 试过、装不上：不要它的趟照派 a，作业里没有它的变量
        w.forget_last_hosts();
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &["goodcap"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a", "b", "a"]);
        let v = w.job_vars(2);
        assert!(v.contains("GOOD_V") && !v.contains("BAD_V"), "{v:?}");
    }

    /// 环境作业跑得比调度端等它的心跳时限（`beat × 3 ＋ 1 秒`）还久：节点照答心跳，调度端等它跑完、照常派那台。
    #[test]
    fn an_env_job_slower_than_the_heartbeat_window_still_counts() {
        let w = World::new("a 1 ssh:a\n", &[]);
        w.sh_node("a", "ra");
        let t = quick();
        let slow = (t.beat * 3 + Duration::from_secs(1) + Duration::from_millis(500)).as_secs_f64();
        let decl = format!("[slow]\nprobe = sleep {slow:.2}; echo slow\ncap slowcap = ^slow\n");
        assert_eq!(
            w.run(waits(w.decl_plan(&decl, &["slowcap"]), "60"), t),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(w.conn.job_hosts(), ["a"], "{}", w.err.text());
    }

    /// 探针从那台根里的 `zqver` 读版本：`zq` 报值、`zq32` 门槛写在正则里。
    const ZQ: &str = "[zq]\nprobe = cat ../zqver\ncap zq = ^zq {v}\ncap zq32 = ^zq 3\\.[2-9]\n";

    /// 申请词带比较的照那台报的值挑台；不带的、门槛写在正则里的照旧。
    #[test]
    fn a_compared_need_picks_hosts_by_the_reported_value() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[]);
        std::fs::write(w.sh_node("a", "ra").join("zqver"), "zq 3.5\n").unwrap();
        std::fs::write(w.sh_node("b", "rb").join("zqver"), "zq 3.7\n").unwrap();
        // a 还没对过账：连上去、对出 3.5、不够 3.6 ⇒ 不派 a，日志照写那台报的值
        assert_eq!(w.run(w.decl_plan(ZQ, &["zq>=3.6"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"], "{}", w.err.text());
        assert!(w.log().contains("zq>=3.6：该机器报 zq 3.5"), "{}", w.log());
        w.forget_last_hosts();
        assert_eq!(w.run(w.decl_plan(ZQ, &["zq>=3.2"]), quick()), 0);
        assert_eq!(w.run(w.decl_plan(ZQ, &["zq"]), quick()), 0);
        assert_eq!(w.run(w.decl_plan(ZQ, &["zq32"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b", "a", "a", "a"]);
        assert_eq!(w.env_report(&w.decl_plan(ZQ, &[])), 0);
        assert!(w.out.text().contains("zq=3.5"), "{}", w.out.text());

        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[]);
        std::fs::write(w.sh_node("a", "ra").join("zqver"), "zq 3.1\n").unwrap();
        std::fs::write(w.sh_node("b", "rb").join("zqver"), "zq 3.5\n").unwrap();
        assert_eq!(w.run(w.decl_plan(ZQ, &["zq32"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"], "门槛写在正则里的照旧拦");
        assert!(w.log().contains("zq32：探针"), "{}", w.log());
        // 报了这项能力、正则里没写 {v}：带比较的比不了，照实说没报值
        let c = EnvCaps {
            caps: ["zq32".to_string()].into(),
            ..Default::default()
        };
        assert_eq!(
            lack_words(&["zq32>=1".to_string()].into(), &c),
            ["zq32>=1：该机器报了 zq32，但未报值"]
        );
    }

    /// 一份 tar 档（`tool-1/bin/hello` 印 hi）写进沙箱，回声明那一项（要能力 hi）。
    fn tool_decl(w: &World) -> String {
        use devsched_fetch::fixtures::{self, Item};
        let body = fixtures::tar_gz(&[Item::File(
            "tool-1/bin/hello",
            0o755,
            b"#!/bin/sh\necho hi\n",
        )]);
        let p = w.root().join("tool.tar.gz");
        std::fs::write(&p, &body).unwrap();
        format!(
            "[tool]\nfetch = file://{} {} strip=1\npath = bin\nprobe = hello\ncap hi = ^hi\n",
            p.display(),
            fixtures::sha256(&body)
        )
    }

    /// 节点能自己下的项先发 fetch：那台下得到 ⇒ 不从本机送（送目录那一路一个都没走：本机暂存目录不在）。
    #[test]
    fn an_archive_is_fetched_by_the_host_itself_first() {
        let w = World::new("a 1 ssh:a\n", &[]);
        w.sh_node("a", "ra");
        let decl = tool_decl(&w);
        assert_eq!(
            w.run(w.decl_plan(&decl, &["hi"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(!w.log().contains("从本机送"), "{}", w.log());
        assert!(
            cleaned_on(&w).iter().any(|c| c.starts_with("fetch:tool-")),
            "发了 fetch：{:?}",
            cleaned_on(&w)
        );
        assert!(!w.state().dir.join("stage/a").exists(), "没在本机暂存");
    }

    /// 那台下不成 ⇒ 日志与途中带的是节点回的那一整句，随后从本机送、装上。
    #[test]
    fn a_failed_fetch_logs_the_nodes_whole_reason_then_sends_from_here() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let r = w.root().join("ra");
        std::fs::create_dir_all(&r).unwrap();
        let why = "下不来 https://example.invalid/tool.tar.gz：网络不通（假节点说的整句）";
        let mut n = Node::new(&[]).in_sh(&r);
        n.fetch_fail = Some(why.into());
        w.conn.nodes.lock().unwrap().insert("a".into(), vec![n]);
        let decl = tool_decl(&w);
        assert_eq!(
            w.run(w.decl_plan(&decl, &["hi"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        let line = format!("a 自行下载 tool 失败：{why}，改由本机经连接传输");
        assert!(w.log().contains(&line), "日志：{}", w.log());
        assert!(w.err.text().contains(&line), "途中：{}", w.err.text());
        // 本机边下边经节点连接把字节转过去：状态目录里没有暂存，那台照自己下的同一条路核 · 解
        assert!(
            !w.state().dir.join("stage").exists(),
            "本机不落盘：状态目录里不该有 stage/"
        );
        assert!(
            cleaned_on(&w).iter().any(|c| c.starts_with("feed:tool-")),
            "第二回 fetch 是经连接送字节的：{:?}",
            cleaned_on(&w)
        );
        let left: Vec<_> = std::fs::read_dir(r.join(devsched_wire::ENV_DIR))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".src"))
            .collect();
        assert!(left.is_empty(), "那台上不再有送档的 .src：{left:?}");
    }

    /// 那台自己下不成、本机也下不成 ⇒ 这一项装不上，原因带本机那一句；本机照样不落盘。
    #[test]
    fn a_feed_that_cannot_download_here_says_why_and_keeps_nothing() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let r = w.root().join("ra");
        std::fs::create_dir_all(&r).unwrap();
        let mut n = Node::new(&[]).in_sh(&r);
        n.fetch_fail = Some("那台网络不通".into());
        w.conn.nodes.lock().unwrap().insert("a".into(), vec![n]);
        let gone = w.root().join("gone.tar.gz");
        let decl = format!(
            "[tool]\nfetch = file://{} {} strip=1\nprobe = hello\ncap hi = ^hi\n",
            gone.display(),
            "0".repeat(64)
        );
        let _ = w.run(w.decl_plan(&decl, &["hi"]), quick());
        assert!(
            w.log().contains("gone.tar.gz"),
            "装不上的原因带本机下不来的那一份：{}",
            w.log()
        );
        assert!(!w.state().dir.join("stage").exists(), "本机不落盘");
    }

    /// 声明还写着已删的 `port`（过渡，`environ::PORT_RETIRED_DROP_IN` 那一版删）⇒ 这一趟退 2、说改成 `sock = …`，不悄悄降成只本机。
    #[test]
    fn a_retired_port_key_stops_the_trip_with_the_fix() {
        let w = World::new("a 1 ssh:a\n", &[]);
        w.sh_node("a", "ra");
        let decl = "[sc]\nserve = sccache\nport = SCCACHE_SERVER_PORT\n";
        assert_eq!(
            w.run(w.decl_plan(decl, &[]), quick()),
            2,
            "{}",
            w.err.text()
        );
        let said = w.err.text();
        assert!(
            said.contains("改成 `sock = ") && said.contains("第 3 行"),
            "{said}"
        );
        assert!(w.local.runs.lock().unwrap().is_empty(), "不在本机跑");
        assert!(w.conn.job_hosts().is_empty(), "也不派出去");
    }

    /// 一项里有 `.conda` ⇒ 照样叫那台自己下，换前缀也在那台做（前缀是那台这一项的目录）。
    #[test]
    fn an_item_with_a_conda_package_is_fetched_and_relocated_by_the_host() {
        use devsched_fetch::fixtures::{self, Item};
        let w = World::new("a 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let ph = format!("/build/_h_env{}", "_placehold".repeat(10));
        let conf = format!("prefix={ph}/lib\n");
        let hp = format!("{ph} text etc/c.conf\n");
        let body = fixtures::conda(
            "c-1",
            &[
                Item::File("bin/hello", 0o755, b"#!/bin/sh\necho hi\n"),
                Item::File("etc/c.conf", 0o644, conf.as_bytes()),
            ],
            &[
                Item::File("info/index.json", 0o644, b"{}"),
                Item::File("info/has_prefix", 0o644, hp.as_bytes()),
            ],
        );
        let p = w.root().join("c-1.conda");
        std::fs::write(&p, &body).unwrap();
        let decl = format!(
            "[c]\nfetch = file://{} {}\npath = bin\nprobe = hello\ncap hi = ^hi\n",
            p.display(),
            fixtures::sha256(&body)
        );
        assert_eq!(
            w.run(w.decl_plan(&decl, &["hi"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(
            cleaned_on(&w).iter().any(|c| c.starts_with("fetch:c-")),
            "叫那台自己下：{:?}",
            cleaned_on(&w)
        );
        let env = ra.join(devsched_wire::ENV_DIR);
        let dir = std::fs::read_dir(&env)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("c-"))
            .expect("那台装上了 c");
        assert_eq!(
            std::fs::read_to_string(dir.join("etc/c.conf")).unwrap(),
            format!("prefix={}/lib\n", dir.display()),
            "占位前缀在那台换成了这一项在那台的目录"
        );
        assert!(!w.state().dir.join("stage").exists(), "本机不落盘");
    }

    /// 不报能力的项没有趟会「要」它：记过装不上、到了再试时刻，哪一趟对账都重试它。
    #[test]
    fn an_item_without_capabilities_is_retried_by_any_trip_when_due() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let decl = "[nocap]\nsetup = echo tried >> ../../tries; exit 3\n";
        assert_eq!(w.run(w.decl_plan(decl, &[]), quick()), 0);
        assert_eq!(tries(&ra), 1);
        for e in std::fs::read_dir(w.state().dir.join("envfail/a"))
            .unwrap()
            .flatten()
        {
            std::fs::File::options()
                .write(true)
                .open(e.path())
                .unwrap()
                .set_modified(std::time::SystemTime::now() - Duration::from_secs(61 * 60))
                .unwrap();
        }
        w.state().forget_env_caps("a");
        assert_eq!(w.run(w.decl_plan(decl, &[]), quick()), 0);
        assert_eq!(tries(&ra), 2, "到了时刻、不报能力 ⇒ 这一趟重试它");
    }

    /// 那台上回记着缺这一趟要的能力：那一项还没到再试时刻 ⇒ 那台算去不了，fallback 当场放开、本机接；
    /// 到了时刻 ⇒ 那台不算「已知缺」，这一趟连上去重试它（装上了就在那台跑）。
    #[test]
    fn a_host_whose_missing_item_is_due_for_retry_is_not_written_off() {
        let w = World::new("l 1 local fallback=15\na 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let st = w.state();
        let age_all = |dir: &Path, mins: u64| {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                std::fs::File::options()
                    .write(true)
                    .open(e.path())
                    .unwrap()
                    .set_modified(std::time::SystemTime::now() - Duration::from_secs(mins * 60))
                    .unwrap();
            }
        };
        // `--env` 整份补：bad 记一回装不上（作业那一趟不要 badcap 的不试它）
        assert_eq!(w.env_report(&w.decl_plan(TWO_ITEMS, &[])), 1);
        assert_eq!(tries(&ra), 1);
        age_all(&st.dir.join("caps/a"), 11);
        age_all(&st.dir.join("envfail/a"), 30);
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &["badcap"]), quick()), 0);
        assert_eq!(
            w.local.runs.lock().unwrap().len(),
            1,
            "还没到再试时刻：a 算去不了，本机当场接"
        );
        assert_eq!(tries(&ra), 1);
        age_all(&st.dir.join("caps/a"), 11);
        age_all(&st.dir.join("envfail/a"), 120);
        std::fs::write(ra.join("ok"), "").unwrap();
        assert_eq!(
            w.run(w.decl_plan(TWO_ITEMS, &["badcap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(tries(&ra), 2, "到了再试时刻：连上 a 重试、装上");
        assert_eq!(w.local.runs.lock().unwrap().len(), 1, "在 a 跑，不落本机");
    }

    /// 装不上的项：记录照回数退避（1 · 2 · 4 … 小时）；到了时刻也只有要它能力的趟与 `--env` 重试，
    /// 不要它的趟照记下的当装不上、不为它补装。
    #[test]
    fn an_item_that_would_not_install_backs_off_and_is_retried_only_for_trips_that_need_it() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let fails = w.state().dir.join("envfail/a");
        let record = || {
            let es: Vec<_> = std::fs::read_dir(&fails)
                .map(|d| d.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            assert!(es.len() <= 1, "只记 bad 那一项：{es:?}");
            es.into_iter().next()
        };
        let age = |mins: u64| {
            let p = record().expect("bad 记着装不上");
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - Duration::from_secs(mins * 60))
                .unwrap();
            w.state().forget_env_caps("a");
        };
        let times = || {
            std::fs::read_to_string(record().unwrap())
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_string()
        };
        assert_eq!(w.env_report(&w.decl_plan(TWO_ITEMS, &[])), 1);
        assert_eq!(tries(&ra), 1);
        assert_eq!(times(), "1");
        age(120);
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &[]), quick()), 0);
        assert_eq!(tries(&ra), 1, "不要 badcap 的趟不为它重试、不等它");
        assert_eq!(w.env_report(&w.decl_plan(TWO_ITEMS, &[])), 1);
        assert_eq!(tries(&ra), 2, "--env 到了时刻就试");
        assert_eq!(times(), "2", "连着第二回装不上");
        age(90);
        assert_eq!(w.env_report(&w.decl_plan(TWO_ITEMS, &[])), 1);
        assert_eq!(tries(&ra), 2, "第二回之后隔两小时，一个半小时不试");
        age(121);
        std::fs::write(ra.join("ok"), "").unwrap();
        assert_eq!(
            w.run(w.decl_plan(TWO_ITEMS, &["badcap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(tries(&ra), 3, "要 badcap 的趟重试、装上了");
        assert_eq!(record(), None, "装上了删记录");
    }

    /// 另一趟拿着那台的补装锁：不要新能力的趟照上回对账的能力派过去跑完；要的回队里、号上写正在补装；那台不冷。
    #[test]
    fn installing_on_a_host_holds_back_only_trips_that_need_what_is_being_installed() {
        if !crate::testkit::alone(
            "dispatch::tests::installing_on_a_host_holds_back_only_trips_that_need_what_is_being_installed",
        ) {
            return;
        }
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let decl = "[good]\nprobe = echo good\ncap goodcap = ^good\nenv = GOOD_V={dir}\n\
                    [oldtool]\nprobe = echo old\ncap old = ^old\n";
        let d = crate::environ::parse(decl).unwrap();
        let (good_dir, old_dir) = (d.items[0].dir_name(), d.items[1].dir_name());
        // 上回对账（另一份声明）记下 a 有 old · goodcap，可那时装好的目录里没有现在这份声明的 good（它的目录名变了、正在装）
        w.knows_dirs("a", &["old", "goodcap"], &[&old_dir]);
        let installing = w.state().try_env("a").unwrap().expect("另一趟在补装");
        assert_eq!(
            w.run(w.decl_plan(decl, &["old"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(!w.state().cooling("a"), "补装着也不冷那台");
        assert!(!w.job_vars(0).contains("GOOD_V"), "没装好的项不给变量");
        assert_eq!(
            w.run(waits(w.decl_plan(decl, &["goodcap"]), "0"), quick()),
            124
        );
        let tail = w.err.text().lines().last().unwrap_or_default().to_string();
        assert!(tail.contains("a：正在补装环境"), "{tail}");
        assert!(!w.state().cooling("a"));
        // 记录里装好的目录有 good 的 ⇒ 要 goodcap 的也照派
        w.knows_dirs("a", &["old", "goodcap"], &[&good_dir, &old_dir]);
        assert_eq!(
            w.run(w.decl_plan(decl, &["goodcap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(w.job_vars(1).contains("GOOD_V"));
        drop(installing);
    }

    #[test]
    fn env_skip_items_are_neither_installed_nor_given() {
        let w = World::new("a 1 ssh:a env_skip=bad\n", &[]);
        let ra = w.sh_node("a", "ra");
        std::fs::write(ra.join("ok"), "").unwrap();
        assert_eq!(w.run(w.decl_plan(TWO_ITEMS, &["goodcap"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a"]);
        let installed: Vec<String> = std::fs::read_dir(ra.join("env"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            installed.iter().all(|d| !d.starts_with("bad-")),
            "{installed:?}"
        );
        assert!(
            installed.iter().any(|d| d.starts_with("good-")),
            "{installed:?}"
        );
        assert_eq!(tries(&ra), 0);
        let v = w.job_vars(0);
        assert!(v.contains("GOOD_V") && !v.contains("BAD_V"), "{v:?}");
        assert!(!w.known("a").unwrap().contains("badcap"));
    }

    #[test]
    fn env_report_lists_failed_and_skipped_items() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b env_skip=bad\n", &[]);
        w.sh_node("a", "ra");
        w.sh_node("b", "rb");
        assert_eq!(
            w.env_report(&w.decl_plan(TWO_ITEMS, &[])),
            1,
            "有装不上的 ⇒ 1"
        );
        let out = w.out.text();
        let a = out.split("b：").next().unwrap();
        assert!(a.contains("安装失败"), "{out}");
        assert!(out.split("b：").nth(1).unwrap().contains("跳过"), "{out}");
    }

    /// 按能力分开排：两趟排队，前一趟只有 A 台接得了、A 满着，后一趟 B 台空着 ⇒ 后一趟当场派 B，不等前一趟。
    #[test]
    fn later_trip_takes_free_b_while_earlier_waits_for_full_a() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[("a", Node::new(&["gui"])), ("b", Node::new(&[]))],
        );
        let st = w.state();
        w.knows("a", &["gui"]);
        w.knows("b", &[]);
        // 前一趟：要 gui（只 A 接得了），排在前面、还活着
        let mut earlier = w.plan(&["cargo", "test"]);
        earlier.needs.insert("gui".into());
        let _earlier_ticket = st.take_ticket(&earlier).unwrap();
        // A 满着
        let _a_full = st.try_slot("a", 1).unwrap().unwrap();
        let code = w.run(w.plan(&["cargo", "check"]), quick());
        assert_eq!(code, 0, "{}", w.err.text());
        assert_eq!(w.conn.job_hosts(), ["b"]);
    }

    #[test]
    fn earlier_trip_any_host_can_take_blocks_later() {
        let w = World::new("b 1 ssh:b\n", &[("b", Node::new(&[]))]);
        let st = w.state();
        let earlier = w.plan(&["cargo", "test"]);
        let _t = st.take_ticket(&earlier).unwrap();
        let code = w.run(waits(w.plan(&["cargo", "check"]), "0"), quick());
        assert_eq!(code, 124);
        assert!(w.conn.job_hosts().is_empty());
    }

    /// 唯一一台远端上回对过账、缺这一趟要的能力（记录过了 10 分钟也一样）⇒ 本机写着 fallback 也当场接，不干等。
    #[test]
    fn remote_known_to_lack_the_caps_does_not_hold_back_local_fallback() {
        let w = World::new(
            "a 1 ssh:a\nl 1 local fallback=15\n",
            &[("a", Node::new(&[]))],
        );
        w.knows("a", &[]);
        let f = std::fs::File::options()
            .write(true)
            .open(w.caps_file("a"))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(11 * 60))
            .unwrap();
        let mut p = w.plan(&["cargo", "test"]);
        p.needs.insert("gui".into());
        // 判的是不等 fallback 那 15 分钟：排队上限只是不挂死的那一道，远小于 15 分钟就行，不判几秒内跑完
        assert_eq!(w.run(waits(p, "60"), quick()), 0, "{}", w.err.text());
        assert_eq!(w.local.runs.lock().unwrap().len(), 1, "在本机跑了");
    }

    /// 不接新活的台不派，派别的；放开之后派得上。号上记着它在等什么。
    #[test]
    fn drained_host_takes_no_new_trips() {
        // 位锁在单跑它的子进程里判（同一进程里别的测试 fork 的子进程会攥着放了的锁，见 queue 的锁那条）
        if !crate::testkit::alone("dispatch::tests::drained_host_takes_no_new_trips") {
            return;
        }
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[("a", Node::new(&[])), ("b", Node::new(&[]))],
        );
        w.state().set_drain("a", true).unwrap();
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"]);
        let _b = w.state().try_slot("b", 1).unwrap().unwrap();
        let st = w.state();
        std::thread::scope(|s| {
            let h = s.spawn(|| w.run(waits(w.plan(&["cargo", "check"]), "2"), quick()));
            let t0 = Instant::now();
            let mut seen = None;
            while t0.elapsed() < Duration::from_secs(2) && seen.is_none() {
                seen = st.tickets().into_iter().find_map(|t| t.wait);
                std::thread::sleep(Duration::from_millis(20));
            }
            let seen = seen.expect("排着的号写了在等什么");
            assert!(seen.contains("a：不接新作业"), "{seen}");
            assert!(seen.contains("b：槽位已满"), "{seen}");
            assert_eq!(h.join().unwrap(), 124);
        });
        st.set_drain("a", false).unwrap();
        assert_eq!(w.run(w.plan(&["cargo", "check"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b", "a"]);
    }

    /// 连上那台收到的资源事实记下来（`--status` 照它报）；派出去的号在 run/ 里带着台。
    #[test]
    fn seen_facts_and_running_ticket_are_recorded() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().seen("a").is_some());
        assert!(w.state().running().is_empty(), "跑完号就删了");
    }

    fn queued(st: &State) -> usize {
        std::fs::read_dir(st.dir.join("q"))
            .map(|d| d.count())
            .unwrap_or(0)
    }

    /// 排队的上限照项目配置 `wait_s`（测试不另给时限）：0 秒 ⇒ 一圈派不出去就退 124，号交回。
    #[test]
    fn queue_wait_is_bounded_by_the_projects_wait_s() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let _full = w.state().try_slot("a", 1).unwrap().unwrap();
        let p = waits(w.plan(&["cargo", "test"]), "0");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                let _ = tx.send(w.run(p, quick()));
            });
            let code = rx.recv_timeout(Duration::from_secs(5));
            // 没按时限退的那一趟靠「调用方没了」收掉，这一条红而不挂住
            w.gone.store(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(code, Ok(124), "wait_s = 0 却一直排着：{}", w.err.text());
        });
        assert_eq!(queued(&w.state()), 0, "号没交回");
        assert!(w.err.text().contains("排队超时"), "{}", w.err.text());
    }

    /// 调用方没了：排着的下一圈就退 125、号交回，不空转。
    #[test]
    fn caller_gone_while_queued_gives_up_the_ticket() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let _full = w.state().try_slot("a", 1).unwrap().unwrap();
        w.gone.store(1, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, EXIT_CALLER_GONE, "{}", w.err.text());
        assert_eq!(queued(&w.state()), 0, "号没交回");
        let last = w.err.text().trim_end().lines().last().unwrap().to_string();
        assert!(last.starts_with("[devsched] 调用方已退出"), "{last}");
    }

    /// 调用方没了：远端跑着的发 `cancel`（节点停作业、不算断了）、等退出帧收尾，退 125。
    #[test]
    fn caller_gone_while_running_stops_the_remote_job() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]).reply(Reply::Silent))]);
        w.knows("a", &[]);
        w.gone.store(2, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, EXIT_CALLER_GONE, "{}", w.err.text());
        assert_eq!(w.conn.cancels.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            w.conn.stops.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "不发停作业"
        );
        let last = w.err.text().trim_end().lines().last().unwrap().to_string();
        assert!(last.starts_with("[devsched] 调用方已退出"), "{last}");
    }

    /// 远端跑着时收到信号（Ctrl-C · `--cancel`）：发 `cancel`、等退出帧收尾，退 128＋信号、说收到信号。
    #[test]
    fn signal_while_running_cancels_the_remote_job() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]).reply(Reply::Silent))]);
        w.knows("a", &[]);
        w.gone.store(3, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, 128 + libc::SIGINT, "{}", w.err.text());
        assert_eq!(w.conn.cancels.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(w.conn.stops.load(std::sync::atomic::Ordering::SeqCst), 0);
        let last = w.err.text().trim_end().lines().last().unwrap().to_string();
        assert!(last.starts_with("[devsched] 收到信号"), "{last}");
    }

    /// 发了 `cancel` 节点一声不回（卡死 · 断了）：照样当收到信号收尾，退 130、不冷那台。
    #[test]
    fn cancel_unanswered_still_finishes_as_cancelled() {
        let mut n = Node::new(&[]).reply(Reply::Deaf);
        n.heartbeat_timeout_s = 1;
        let w = World::new("a 1 ssh:a\n", &[("a", n)]);
        w.knows("a", &[]);
        w.gone.store(3, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, 128 + libc::SIGINT, "{}", w.err.text());
        assert!(!w.state().cooling("a"), "发过 cancel 不算那台出错");
        let last = w.err.text().trim_end().lines().last().unwrap().to_string();
        assert!(last.starts_with("[devsched] 收到信号"), "{last}");
    }

    /// 发了 `cancel` 节点当场断开：同样照收到信号收尾，退 130、不冷那台。
    #[test]
    fn cancel_then_hangup_still_finishes_as_cancelled() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]).reply(Reply::Hangup))]);
        w.knows("a", &[]);
        w.gone.store(3, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, 128 + libc::SIGINT, "{}", w.err.text());
        assert!(!w.state().cooling("a"), "发过 cancel 不算那台出错");
        let last = w.err.text().trim_end().lines().last().unwrap().to_string();
        assert!(last.starts_with("[devsched] 收到信号"), "{last}");
    }

    /// 原来是忽略的信号（`nohup` · 后台起的）装上之后照旧忽略，放下之后也还是忽略。
    /// 在 fork 出的子进程里验（信号处理是整个进程的，不跟别的测试抢）：子进程只调 signal 与 _exit。
    #[test]
    fn ignored_signals_stay_ignored() {
        // SAFETY: 子进程里只调异步信号安全的 signal · _exit
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0, "fork 不成");
        if pid == 0 {
            unsafe {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
                let ok_inside = {
                    let c = CatchSignals::install();
                    let now = libc::signal(libc::SIGHUP, libc::SIG_IGN);
                    libc::signal(libc::SIGHUP, now);
                    let int_now = libc::signal(libc::SIGINT, libc::SIG_DFL);
                    libc::signal(libc::SIGINT, int_now);
                    drop(c);
                    now == libc::SIG_IGN && int_now == catch as *const () as libc::sighandler_t
                };
                let after = libc::signal(libc::SIGHUP, libc::SIG_IGN);
                libc::_exit(if ok_inside && after == libc::SIG_IGN {
                    0
                } else {
                    1
                });
            }
        }
        let mut st = 0;
        unsafe { libc::waitpid(pid, &mut st, 0) };
        assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0, "{st}");
    }

    #[test]
    fn job_frame_carries_rewritten_argv_and_nice() {
        let w = World::new(
            "a 2 ssh:a keep_mem=6 psi=25 nice=19\n",
            &[("a", Node::new(&[]))],
        );
        let mut plan = w.plan(&["cargo", "test", "--manifest-path"]);
        let root = plan.root.to_string_lossy().to_string();
        plan.argv.push(format!("{root}/Cargo.toml"));
        let tree = plan.tree.clone();
        assert_eq!(w.run(plan, quick()), 0);
        let jobs = w.conn.jobs.lock().unwrap();
        let j = &jobs[0].1;
        assert_eq!(
            j.argv[3],
            format!("/srv/ds/projects/alpha/{tree}/Cargo.toml")
        );
        assert_eq!(j.nice, Some(19));
        assert_eq!(
            j.env.keys().collect::<Vec<_>>(),
            ["DEVSCHED_CPUS"],
            "调度只加申请的核数"
        );
        assert_eq!(
            w.sync.sent.lock().unwrap()[0].1,
            format!("/srv/ds/projects/alpha/{tree}")
        );
    }

    #[test]
    fn red_run_returns_command_code_without_cooling() {
        let w = World::new(
            "a 1 ssh:a\n",
            &[(
                "a",
                Node::new(&[]).reply(Reply::Exit {
                    outs: vec![
                        (Stream::Stdout, "out\n".into()),
                        (Stream::Stderr, "/srv/ds/projects/alpha/x err\n".into()),
                    ],
                    code: Some(3),
                    stop: StopReason::Done,
                    breach: None,
                }),
            )],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 3);
        assert_eq!(w.out.text(), "out\n");
        assert!(w.err.text().contains("err"));
        assert!(!w.state().cooling("a"));
    }

    /// 远端跑完那一行说明里有「送 Ms」（送源码那一截，M ≤ 等的 N）；本机那一支的趟没有这一格。
    #[test]
    fn log_line_has_send_seconds_for_remote_trips_only() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        let log = w.log();
        let done = log
            .lines()
            .find(|l| l.contains("\t退 0 · 等 "))
            .unwrap_or_else(|| panic!("{log}"));
        let cell = |name: &str| -> Option<u64> {
            done.split('\t')
                .nth(4)?
                .split(" · ")
                .find_map(|c| c.strip_prefix(name)?.strip_suffix('s')?.parse().ok())
        };
        let (n, m) = (cell("等 "), cell("送 "));
        assert!(m.is_some() && m <= n, "{done}");
        assert!(
            done.contains(" · 送 ") && done.find(" · 送 ") < done.find(" · 跑 "),
            "{done}"
        );
        let w = World::new("l 1 local\n", &[]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        let log = w.log();
        let done = log
            .lines()
            .find(|l| l.contains("本机 · 退 0"))
            .unwrap_or_else(|| panic!("{log}"));
        assert!(!done.contains("送 "), "{done}");
    }

    #[test]
    fn unreachable_host_is_cooled_and_next_one_used() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[("b", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().cooling("a"));
        assert_eq!(w.conn.job_hosts(), ["b"]);
        assert!(w.log().contains("连接建立后立即断开"));
    }

    #[test]
    fn dropped_midway_cools_and_requeues() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                ("a", Node::new(&[]).reply(Reply::Drop)),
                ("b", Node::new(&[])),
            ],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().cooling("a"));
        assert_eq!(w.conn.job_hosts(), ["a", "b"]);
    }

    /// 调用方按进程树连 ssh 一起收：连接先断、调度进程才问到收到了信号 ⇒ 照「不要了」收尾，那台不冷。
    #[test]
    fn cut_with_the_caller_does_not_cool() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                ("a", Node::new(&[]).reply(Reply::Drop)),
                ("b", Node::new(&[])),
            ],
        );
        w.knows("a", &[]);
        w.gone.store(4, std::sync::atomic::Ordering::SeqCst);
        let code = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(code, 128 + libc::SIGTERM, "{}", w.err.text());
        assert!(!w.state().cooling("a"), "这一头自己断的不算那台出错");
        assert_eq!(w.conn.job_hosts(), ["a"], "不要了就不再交");
        assert!(!w.log().contains("远端没成"), "{}", w.log());
    }

    /// 本机这头的连接进程是被信号停掉的（不是那台断的）：回队里、不冷，下一圈照派那台。
    #[test]
    fn cut_here_requeues_without_cooling() {
        let w = World::new(
            "a 1 ssh:a\n",
            &[
                ("a", Node::new(&[]).reply(Reply::Drop)),
                ("a", Node::new(&[])),
            ],
        );
        w.knows("a", &[]);
        w.killed.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            w.run(w.plan(&["cargo", "test"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(!w.state().cooling("a"));
        assert_eq!(w.conn.job_hosts(), ["a", "a"]);
        assert!(w.log().contains("本机侧的连接被停止"), "{}", w.log());
    }

    #[test]
    fn silent_node_is_heartbeat_loss() {
        let mut n = Node::new(&[]).reply(Reply::Silent);
        n.heartbeat_timeout_s = 1;
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[("a", n), ("b", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().cooling("a"));
        assert!(w.log().contains("心跳中断"));
    }

    #[test]
    fn breach_cools_60s_and_retries_elsewhere() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                (
                    "a",
                    Node::new(&[]).reply(Reply::Exit {
                        outs: vec![],
                        code: None,
                        stop: StopReason::Breach,
                        breach: Some(Kind::Mem),
                    }),
                ),
                ("b", Node::new(&[])),
            ],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        let until: u64 = std::fs::read_to_string(w.state().dir.join("cool/a"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(until <= now + COOL_BREACH && until + 5 >= now + COOL_BREACH);
        assert!(w.log().contains("触发停止阈值 mem"));
    }

    #[test]
    fn tmp_path_excludes_host_without_cooling() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                ("a", Node::new(&[]).reply(Reply::stop(StopReason::TmpPath))),
                ("b", Node::new(&[])),
            ],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(!w.state().cooling("a"));
        assert_eq!(w.conn.job_hosts(), ["a", "b"]);
    }

    #[test]
    fn root_too_long_on_the_only_remote_opens_local_fallback_at_once() {
        let w = World::new(
            "a 1 ssh:a\nl 1 local fallback=15\n",
            &[("a", Node::new(&[]).reply(Reply::stop(StopReason::TmpPath)))],
        );
        let rc = w.run(w.plan(&["cargo", "test"]), quick());
        assert_eq!(
            rc,
            0,
            "不等 fallback 的 15 分钟：当场在本机跑；stderr：{}",
            w.err.text()
        );
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
        assert!(
            w.err.text().contains("a 的根目录过长"),
            "当场说清：{}",
            w.err.text()
        );
    }

    #[test]
    fn raw_outputs_are_capped_oldest_first() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let log = w.state().log_dir();
        std::fs::create_dir_all(&log).unwrap();
        let big = vec![b'x'; 30 << 20];
        for (i, name) in ["old1.a.raw", "old2.a.raw"].iter().enumerate() {
            let p = log.join(name);
            std::fs::write(&p, &big).unwrap();
            let t = std::time::SystemTime::now() - Duration::from_secs(3600 - i as u64 * 60);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(!log.join("old1.a.raw").exists(), "最旧的删掉");
        assert!(log.join("old2.a.raw").exists(), "删到上限内就停");
        let total: u64 = std::fs::read_dir(&log)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".raw"))
            .map(|e| e.metadata().unwrap().len())
            .sum();
        assert!(total <= RAW_LOG_CAP, "原文总量在上限内：{total}");
        assert!(
            std::fs::read_dir(&log).unwrap().flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.ends_with(".a.raw") && !n.starts_with("old")
            }),
            "这一趟的在"
        );
    }

    #[test]
    fn spawn_failure_cools_five_minutes() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                ("a", Node::new(&[]).reply(Reply::stop(StopReason::Spawn))),
                ("b", Node::new(&[])),
            ],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().cooling("a"));
        assert!(w.log().contains("无法启动进程"));
    }

    #[test]
    fn local_prep_failure_runs_locally_without_cooling() {
        let w = World::new("a 1 ssh:a\nl 1 local\n", &[("a", Node::new(&[]))]);
        *w.sync.fail.lock().unwrap() = Some(SyncError::Local("写不了清单".into()));
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(!w.state().cooling("a"));
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
        assert!(w.conn.job_hosts().is_empty());
        // 本机也起不来 ⇒ 78
        let w = World::new("a 1 ssh:a\nl 1 local\n", &[("a", Node::new(&[]))]);
        *w.sync.fail.lock().unwrap() = Some(SyncError::Local("写不了清单".into()));
        w.local
            .outcomes
            .lock()
            .unwrap()
            .push(LocalOutcome::CannotStart("没有这个命令".into()));
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), EXIT_LOCAL_PREP);
        assert!(w
            .err
            .text()
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("[devsched] 本机准备失败"));
    }

    /// 本机那一支跑完一趟（撞停线回队的那一趟也算）：前后子进程写盘量之差记进 `wbudget.jobs`、归这个项目；起不来的不记。
    #[test]
    fn local_trips_record_what_they_wrote_under_their_project() {
        let g = 1u64 << 30;
        let wrote = |o: Option<LocalOutcome>, before: u64, after: u64, code: i32| {
            let w = World::new("l 1 local\n", &[]);
            w.local.outcomes.lock().unwrap().extend(o);
            *w.child.lock().unwrap() = vec![before, after];
            assert_eq!(w.run(waits(w.plan(&["cargo", "test"]), "0"), quick()), code);
            crate::wbudget::jobs_today(&w.state().dir)
                .get("alpha")
                .copied()
        };
        assert_eq!(wrote(None, 10 * g, 13 * g, 0), Some(3 * g), "跑完");
        assert_eq!(
            wrote(
                Some(LocalOutcome::Breach("可用内存 1G < 2G".into())),
                10 * g,
                15 * g,
                EXIT_TIMEOUT
            ),
            Some(5 * g),
            "撞停线回队（冷着、时限 0 ⇒ 124）"
        );
        assert_eq!(
            wrote(Some(LocalOutcome::Timeout(5)), 0, 2 * g, EXIT_TIMEOUT),
            Some(2 * g),
            "超时"
        );
        let w = World::new("l 1 local\n", &[]);
        w.local
            .outcomes
            .lock()
            .unwrap()
            .push(LocalOutcome::CannotStart("没有这个命令".into()));
        *w.child.lock().unwrap() = vec![0, 4 * g];
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), EXIT_LOCAL_PREP);
        assert!(crate::wbudget::jobs_today(&w.state().dir).is_empty());
    }

    /// 节点报 io 压力高于放行 ⇒ 不派、号上写磁盘压力；低于 ⇒ 派；主机表不写 iopsi ⇒ 不看。
    #[test]
    fn io_pressure_gate_dispatches_or_says_why() {
        let busy = |io: f64| {
            let mut n = Node::new(&[]);
            n.facts.io = Some(io);
            n
        };
        // 高于放行：一趟都不派，号上写磁盘压力
        let w = World::new("a 1 ssh:a iopsi=15\n", &[("a", busy(54.0))]);
        let says = |s: &[String]| {
            s.iter()
                .any(|x| x.contains("a：磁盘压力 54.0% 未放行（放行线 15%）"))
        };
        let (code, seen) = run_watching_waits(&w, w.plan(&["cargo", "test"]), says);
        assert!(says(&seen), "号上写磁盘压力：{seen:?}");
        assert_eq!(code, EXIT_CALLER_GONE, "{}", w.err.text());
        assert!(w.conn.job_hosts().is_empty());
        // 低于放行：派
        let w = World::new("a 1 ssh:a iopsi=15\n", &[("a", busy(3.0))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a"]);
        // 不写 iopsi：压力再高也派
        let w = World::new("a 1 ssh:a\n", &[("a", busy(99.0))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a"]);
    }

    /// 主机表写了 ramdisk ⇒ 作业帧带内存盘目录 · 上限（MiB）· 产物目录（树里的 `<树>/<相对目录>`，树外的 `target-<摘要>`）；
    /// 不写 · 写坏 ⇒ 不带；环境作业不带。
    #[test]
    fn ramdisk_key_puts_build_dirs_into_the_job_frame() {
        let w = World::new(
            "a 1 ssh:a ramdisk=/dev/shm/ds:64\n",
            &[("a", Node::new(&[]))],
        );
        let mut plan = w.plan(&["cargo", "test"]);
        let tree = plan.tree.clone();
        plan.targets = vec![plan.root.join(".build"), w.root().join("outside-target")];
        assert_eq!(w.run(plan, quick()), 0);
        let jobs = w.conn.jobs.lock().unwrap();
        let rd = jobs.last().unwrap().1.ramdisk.clone().expect("带内存盘");
        assert_eq!((rd.dir.as_str(), rd.max), ("/dev/shm/ds", 64 * 1024));
        assert_eq!(rd.builds.len(), 2);
        assert_eq!(rd.builds[0], format!("{tree}/.build"));
        assert!(rd.builds[1].starts_with("target-"), "{:?}", rd.builds);
        drop(jobs);
        // 产物目录就是树根（整棵树）：不带
        let w = World::new(
            "a 1 ssh:a ramdisk=/dev/shm/ds:64\n",
            &[("a", Node::new(&[]))],
        );
        let mut plan = w.plan(&["cargo", "test"]);
        plan.targets = vec![plan.root.clone()];
        assert_eq!(w.run(plan, quick()), 0);
        assert_eq!(w.conn.jobs.lock().unwrap().last().unwrap().1.ramdisk, None);
        // 树下 `Ramdisk::DEPTH`（3）层的带、更深的不带（节点收拾悬空链接只往下看那么深）
        let w = World::new(
            "a 1 ssh:a ramdisk=/dev/shm/ds:64\n",
            &[("a", Node::new(&[]))],
        );
        let mut plan = w.plan(&["cargo", "test"]);
        let tree = plan.tree.clone();
        plan.targets = vec![plan.root.join("a/b/c"), plan.root.join("x/y/z/deep")];
        assert_eq!(w.run(plan, quick()), 0);
        let rd = w
            .conn
            .jobs
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .ramdisk
            .clone();
        assert_eq!(
            rd.expect("带内存盘").builds,
            [format!("{tree}/a/b/c")],
            "四层深的不放内存盘"
        );
        for line in [
            "a 1 ssh:a\n",
            "a 1 ssh:a ramdisk=shm:64\n",
            "a 1 ssh:a ramdisk=/dev/shm/ds\n",
        ] {
            let w = World::new(line, &[("a", Node::new(&[]))]);
            let mut plan = w.plan(&["cargo", "test"]);
            plan.targets = vec![plan.root.join(".build")];
            assert_eq!(w.run(plan, quick()), 0);
            assert_eq!(
                w.conn.jobs.lock().unwrap().last().unwrap().1.ramdisk,
                None,
                "{line}"
            );
        }
    }

    /// 跑着撞 io 停线 ⇒ 回队里、冷那台、换台跑。
    #[test]
    fn io_breach_requeues_and_cools() {
        let w = World::new(
            "a 1 ssh:a iopsi=15\nb 1 ssh:b\n",
            &[
                (
                    "a",
                    Node::new(&[]).reply(Reply::Exit {
                        outs: vec![],
                        code: None,
                        stop: StopReason::Breach,
                        breach: Some(Kind::Io),
                    }),
                ),
                ("b", Node::new(&[])),
            ],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.state().cooling("a"));
        assert_eq!(w.conn.job_hosts(), ["a", "b"]);
        assert!(w.log().contains("触发停止阈值 io"), "{}", w.log());
    }

    #[test]
    fn gate_closed_host_is_skipped() {
        let mut n = Node::new(&[]);
        n.facts.psi = None;
        let w = World::new(
            "a 1 ssh:a psi=25\nb 1 ssh:b\n",
            &[("a", n), ("b", Node::new(&[]))],
        );
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"], "判不了当不放行");
    }

    #[test]
    fn stale_caps_are_probed_again() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&["gui"]))]);
        // 记下的能力是上回对账的（没有 gui），文件 11 分钟前写的
        w.knows("a", &[]);
        let f = w.caps_file("a");
        let old = std::time::SystemTime::now() - Duration::from_secs(11 * 60);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let mut p = w.plan(&["cargo", "test"]);
        p.needs.insert("gui".into());
        assert_eq!(w.run(p, quick()), 0);
        assert_eq!(
            w.conn.job_hosts(),
            ["a"],
            "过期的记录不挡：照旧连一次、照新 hello 派"
        );
    }

    #[test]
    fn host_lacking_caps_is_learned_and_skipped() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[("a", Node::new(&["tmux"])), ("b", Node::new(&["gui"]))],
        );
        let mut p = w.plan(&["cargo", "test"]);
        p.needs.insert("gui".into());
        assert_eq!(w.run(p, quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"]);
        assert_eq!(
            w.known("a"),
            Some(["tmux".to_string()].into_iter().collect())
        );
        assert!(!w.state().cooling("a"), "能力不够不冷");
    }

    #[test]
    fn host_without_rsync_cap_is_skipped_when_sync_needs_it() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[
                ("a", Node::new(&["cargo"])),
                ("b", Node::new(&["cargo", "rsync"])),
            ],
        );
        *w.sync.needs.lock().unwrap() = Some("rsync");
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(
            w.conn.job_hosts(),
            ["b"],
            "a 没报 rsync（版本不够或没装）⇒ 不派"
        );
        assert!(!w.state().cooling("a"), "能力不够不冷");
    }

    #[test]
    fn proto_mismatch_is_a_remote_failure() {
        let mut n = Node::new(&[]);
        n.proto = "ffffffffffffffff".into();
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\n", &[("a", n), ("b", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(w.log().contains("协议指纹不同"));
    }

    #[test]
    fn local_only_never_connects() {
        let w = World::new("a 1 ssh:a\nl 2 local\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["gradle", "build"]);
        p.local = Some("只本机".into());
        let _held = w.state().try_slot("l", 1).unwrap().unwrap();
        assert_eq!(w.run(p, quick()), 0);
        assert!(w.conn.opened.lock().unwrap().is_empty());
        assert_eq!(
            w.local.runs.lock().unwrap()[0].1,
            2,
            "第 1 个位占着就拿第 2 个"
        );
    }

    /// 本机那一支判门槛到号记成派出去拿着收人锁：别的趟拿着它（正判这台）⇒ 这一趟不交出作业、号上写在等什么；
    /// 锁放了 ⇒ 下一圈交出、跑完。
    /// 不按墙钟窗口判：拿锁的那条线程看到号上写着在等才放锁（且不早于起点后 `hold`），起点两头共用一个；
    /// 机器忙时调度第一圈来得再晚也照样等到它、判的还是那两件事。
    #[test]
    fn local_admission_waits_for_the_host_admit_lock() {
        let w = World::new("l 2 local\n", &[]);
        let mut p = w.plan(&["gradle", "build"]);
        p.local = Some("只本机".into());
        let held = w.state().try_admit("l").unwrap().expect("测试先拿着收人锁");
        let hold = Duration::from_millis(400);
        let st = w.state();
        let t0 = Instant::now();
        let waited = std::thread::spawn(move || {
            // 等不到号上写在等什么的上限只为不挂死：比这一趟的排队上限（`World::run` 补的 5 秒）长，到了就照没写红
            let mut said = None;
            while said.is_none() && t0.elapsed() < Duration::from_secs(10) {
                said = st.tickets().into_iter().find_map(|t| t.wait);
                if said.is_none() {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if let Some(rest) = hold.checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
            drop(held);
            said
        });
        assert_eq!(w.run(p, quick()), 0);
        let took = t0.elapsed();
        let said = waited.join().unwrap();
        assert!(took >= hold, "别的趟拿着收人锁时就交出了作业（{took:?}）");
        assert_eq!(w.local.runs.lock().unwrap().len(), 1, "锁放了交出、跑完");
        assert!(
            said.as_deref()
                .is_some_and(|s| s.contains("另一个作业正在判断该机器能否接收")),
            "号上写在等什么：{said:?}"
        );
    }

    /// 本机位分长短（主机表 `long=<N>`）：长活只拿第 1～N 个位，第 1 个位占着就等，不拿第 2 个；
    /// 短活先拿 N 之后的位；不写 `long` ⇒ 长活照拿第 2 个。
    #[test]
    fn long_jobs_keep_to_their_slots_and_short_ones_take_the_rest_first() {
        let w = World::new("a 1 ssh:a\nl 2 local long=1\n", &[("a", Node::new(&[]))]);
        let mut long = w.plan(&["sh", "snapshot.sh"]);
        long.local = Some("只本机".into());
        long.long = true;
        let held = w.state().try_slot("l", 1).unwrap().unwrap();
        assert_eq!(
            w.run(waits(long.clone(), "0"), quick()),
            124,
            "第 1 个位占着：长活不拿第 2 个"
        );
        drop(held);
        let mut short = w.plan(&["cargo", "fmt"]);
        short.local = Some("--local".into());
        assert_eq!(w.run(short, quick()), 0);
        assert_eq!(
            w.local.runs.lock().unwrap().last().unwrap().1,
            2,
            "短活先拿长活拿不到的那个位"
        );
        let w = World::new("a 1 ssh:a\nl 2 local\n", &[("a", Node::new(&[]))]);
        let _held = w.state().try_slot("l", 1).unwrap().unwrap();
        assert_eq!(w.run(long, quick()), 0, "不写 long：长活照拿第 2 个");
        assert_eq!(w.local.runs.lock().unwrap().last().unwrap().1, 2);
    }

    /// `long_unknown=1`：认不出项目的树当长活（不写 ⇒ 不当）。
    #[test]
    fn unknown_trees_count_as_long_only_when_the_host_says_so() {
        let host = |line: &str| {
            crate::config::HostTable::parse(line)
                .hosts
                .pop()
                .expect("那一行认得出")
        };
        let w = World::new("l 2 local\n", &[]);
        let mut p = w.plan(&["python3", "ana.py"]);
        p.project = None;
        let marked = host("l 2 local long=1 long_unknown=1");
        assert_eq!(local_slot_order(&marked, &p, false, false), [1]);
        let unmarked = host("l 2 local long=1");
        assert_eq!(local_slot_order(&unmarked, &p, false, false), [2, 1]);
        // 写盘超了预算 · 落下来的照旧
        assert_eq!(local_slot_order(&unmarked, &p, true, false), [1]);
        assert_eq!(local_slot_order(&unmarked, &p, false, true), [2]);
    }

    /// 日志里派出去跑完的那一行末尾是命令头（程序名与子命令），带凭据的词不进日志。
    #[test]
    fn the_trip_line_ends_with_the_command_head_and_no_secrets() {
        let w = World::new("l 2 local\n", &[]);
        let mut p = w.plan(&["cargo", "test", "--lib", "--", "--token", "s3cr3t-tok"]);
        p.local = Some("--local".into());
        assert_eq!(w.run(p, quick()), 0);
        let mut p = w.plan(&["GH_TOKEN=abc", "gh", "apikey9", "x"]);
        p.local = Some("--local".into());
        assert_eq!(w.run(p, quick()), 0);
        let log = w.log();
        let trips: Vec<&str> = log.lines().filter(|l| l.contains("本机 · 退 ")).collect();
        assert_eq!(trips.len(), 2, "{log}");
        assert_eq!(trips[0].rsplit('\t').next(), Some("cargo test"), "{log}");
        assert_eq!(trips[1].rsplit('\t').next(), Some("gh"), "{log}");
        for bad in ["s3cr3t", "abc", "apikey9", "GH_TOKEN"] {
            assert!(!log.contains(bad), "凭据进了日志：{bad}\n{log}");
        }
    }

    /// 分段派的一段（带 `DEVSCHED_SEG`）：号上记段名，日志那一趟的行第 6 列是段名，`--status` 末尾那一块按段数到它；
    /// 段名写法不合的不认。
    #[test]
    fn segment_name_goes_on_the_ticket_and_the_log_line() {
        let w = World::new("a 1 ssh:a\nl 2 local\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "test"]);
        p.vars.insert("DEVSCHED_SEG".into(), "backend".into());
        let t = w.state().take_ticket(&p).unwrap();
        assert_eq!(t.info.seg.as_deref(), Some("backend"));
        let again = w.state().tickets();
        assert_eq!(
            again[0].seg.as_deref(),
            Some("backend"),
            "号文件读回来带段名"
        );
        let s = crate::status::collect(&w.state(), &[], std::time::SystemTime::now(), None);
        assert!(crate::status::render(&s).contains(" 段 backend · cargo test"));
        drop(t);
        assert_eq!(w.run(p, quick()), 0);
        let line = w
            .log()
            .lines()
            .find(|l| l.contains("退 0 · 等 "))
            .map(String::from)
            .expect("跑完那一行");
        assert_eq!(line.split('\t').nth(5), Some("backend"), "{line}");
        let s = crate::status::collect(&w.state(), &[], std::time::SystemTime::now(), None);
        assert_eq!(
            s.queue24h
                .by_seg
                .iter()
                .map(|r| r.key.as_str())
                .collect::<Vec<_>>(),
            ["backend"]
        );
        let mut bad = w.plan(&["cargo", "test"]);
        bad.vars.insert("DEVSCHED_SEG".into(), "Bad Name\tx".into());
        assert_eq!(w.state().take_ticket(&bad).unwrap().info.seg, None);
        assert_eq!(w.run(bad, quick()), 0);
        let last = w.log().lines().last().map(String::from).unwrap_or_default();
        assert_eq!(
            last.split('\t').nth(5),
            Some(""),
            "不认的段名不进日志（段名那一列空着）：{last}"
        );
    }

    #[test]
    fn says_which_host_took_the_trip() {
        let w = World::new("a 1 ssh:a\nl 2 local\n", &[("a", Node::new(&[]))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(
            w.err
                .text()
                .contains(&format!("{NOTE} → a · 时限 7200 秒（默认）\n")),
            "{}",
            w.err.text()
        );
        let mut p = w.plan(&["cargo", "build"]);
        p.local = Some("只本机".into());
        assert_eq!(w.run(p, quick()), 0);
        assert!(
            w.err
                .text()
                .contains(&format!("{NOTE} → l（本机）· 时限 7200 秒（默认）\n")),
            "{}",
            w.err.text()
        );
    }

    /// fallback 按排队时长：唯一一台远端位满，能出本机的号从取号起排过 fallback ⇒ 落本机跑完、途中说一句；
    /// 没到之前号上写还差几分钟。
    #[test]
    fn local_fallback_opens_after_the_ticket_waited_that_long() {
        let w = World::new(
            "a 1 ssh:a\nl 2 local fallback=15\n",
            &[("a", Node::new(&[]))],
        );
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        assert_eq!(w.run(waits(w.plan(&["cargo", "test"]), "0"), quick()), 124);
        assert!(w.local.runs.lock().unwrap().is_empty(), "没到不落本机");
        let tail = w.err.text().lines().last().unwrap_or_default().to_string();
        assert!(tail.contains("l：fallback 还差 15 分钟"), "{tail}");
        // 一分钟调成 10 毫秒：排过 15 分钟（150 毫秒）就落本机
        let t = Timing {
            minute: Duration::from_millis(10),
            ..quick()
        };
        assert_eq!(w.run(w.plan(&["cargo", "test"]), t), 0, "{}", w.err.text());
        let runs = w.local.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].1, 2, "落下来的只用本机最后一个位");
        assert!(
            w.err.text().contains("仍未调度，改在本机运行"),
            "{}",
            w.err.text()
        );
    }

    /// 前面排着一个能出本机、已过 fallback 的号，可本机最后一个位占着（它落不下来）⇒ 不挡后面只本机的号拿第 1 个位。
    #[test]
    fn a_fallback_ticket_waiting_for_the_last_slot_does_not_hold_back_local_only_ones() {
        let w = World::new(
            "a 1 ssh:a\nl 2 local fallback=1\n",
            &[("a", Node::new(&[]))],
        );
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        let _last = w.state().try_slot("l", 2).unwrap().unwrap();
        let _ahead = w.state().take_ticket(&w.plan(&["cargo", "test"])).unwrap();
        let t = Timing {
            minute: Duration::ZERO,
            ..quick()
        };
        let mut p = w.plan(&["cargo", "build"]);
        p.local = Some("只本机".into());
        assert_eq!(w.run(p, t), 0, "{}", w.err.text());
        assert_eq!(w.local.runs.lock().unwrap()[0].1, 1);
    }

    /// 落本机的同一时刻至多一趟：本机最后一个位被占着（另一趟落下来的在跑）⇒ 不拿别的位，等着；
    /// 写盘超预算 ⇒ 过了 fallback 也不落本机。
    #[test]
    fn at_most_one_fallback_trip_and_none_over_the_write_budget() {
        let w = World::new(
            "a 1 ssh:a\nl 2 local fallback=1 write_budget=1\n",
            &[("a", Node::new(&[]))],
        );
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        let t = Timing {
            minute: Duration::from_millis(1),
            ..quick()
        };
        let last = w.state().try_slot("l", 2).unwrap().unwrap();
        assert_eq!(
            w.run(waits(w.plan(&["cargo", "test"]), "1"), t.clone()),
            124
        );
        assert!(
            w.local.runs.lock().unwrap().is_empty(),
            "第 1 个位留给只本机的"
        );
        drop(last);
        *w.written.lock().unwrap() = Some(2 * GIB);
        assert_eq!(
            w.run(waits(w.plan(&["cargo", "test"]), "1"), t.clone()),
            124
        );
        assert!(w.local.runs.lock().unwrap().is_empty(), "超预算不落本机");
        *w.written.lock().unwrap() = Some(0);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), t), 0);
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
    }

    #[test]
    fn local_fallback_waits_while_remotes_are_fine() {
        let w = World::new(
            "a 1 ssh:a\nl 1 local fallback=15\n",
            &[("a", Node::new(&[]))],
        );
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        assert_eq!(w.run(waits(w.plan(&["cargo", "test"]), "0"), quick()), 124);
        assert!(
            w.local.runs.lock().unwrap().is_empty(),
            "能出本机的不占本机的位"
        );
        // 没写 fallback ⇒ 本机就是排在后面的一台
        let w = World::new("a 1 ssh:a\nl 1 local\n", &[("a", Node::new(&[]))]);
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
    }

    /// 申请写的 `fallback=<分钟>` 盖过本机那一行的：本机那一行 600 分钟、唯一一台远端位满 ⇒
    /// 写 `fallback=0` 的那一趟排到就落本机，没写的照那一行等、号上写还差几分钟。
    #[test]
    fn a_requested_fallback_overrides_the_local_row() {
        let w = World::new(
            "a 1 ssh:a\nl 2 local fallback=600\n",
            &[("a", Node::new(&[]))],
        );
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        assert_eq!(w.run(waits(w.plan(&["cargo", "test"]), "0"), quick()), 124);
        assert!(w.local.runs.lock().unwrap().is_empty(), "没写的不落");
        let tail = w.err.text().lines().last().unwrap_or_default().to_string();
        assert!(tail.contains("l：fallback 还差 600 分钟"), "{tail}");
        let mut p = w.plan(&["cargo", "test"]);
        p.fallback = Some(0);
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        let runs = w.local.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 1, "写 fallback=0 的排到就落本机");
        assert_eq!(runs[0].1, 2, "落下来的照旧只用本机最后一个位");
        // 本机那一行没写 fallback，申请写了 ⇒ 照申请（没到不落）
        let w = World::new("a 1 ssh:a\nl 1 local\n", &[("a", Node::new(&[]))]);
        let _a = w.state().try_slot("a", 1).unwrap().unwrap();
        let mut p = waits(w.plan(&["cargo", "test"]), "0");
        p.fallback = Some(30);
        assert_eq!(w.run(p, quick()), 124);
        assert!(w.local.runs.lock().unwrap().is_empty());
    }

    #[test]
    fn same_target_dir_one_at_a_time() {
        let w = World::new("a 2 ssh:a\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "test"]);
        p.targets = vec![w.root().join("tgt")];
        let _held = w
            .state()
            .try_target(&w.root().join("tgt"), "a")
            .unwrap()
            .unwrap();
        assert_eq!(w.run(waits(p.clone(), "0"), quick()), 124);
        drop(_held);
        assert_eq!(w.run(p, quick()), 0);
    }

    /// 同一棵树的几段：产物目录锁按台分，这台上有人在编 ⇒ 当场派另一台，不干等（各台的树各是各的）。
    #[test]
    fn same_target_on_another_host_goes_at_once() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[("a", Node::new(&[])), ("b", Node::new(&[]))],
        );
        let mut p = w.plan(&["cargo", "test"]);
        p.targets = vec![w.root().join("tgt")];
        let _on_a = w
            .state()
            .try_target(&w.root().join("tgt"), "a")
            .unwrap()
            .unwrap();
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        assert_eq!(w.conn.job_hosts(), ["b"]);
    }

    /// 一趟几个产物目录：号上几行 target；另一趟在同一台拿着别的目录 ⇒ 照派；拿着同一个、或包含它的、或它包含的 ⇒ 不派，
    /// 号上写在等哪个目录。
    #[test]
    fn several_target_dirs_lock_together_and_nested_ones_collide() {
        // flock 跟着打开的文件走：别的测试 fork 出的子进程在 exec 之前会带着这几把锁的副本，单跑一个进程判
        if !crate::testkit::alone(
            "dispatch::tests::several_target_dirs_lock_together_and_nested_ones_collide",
        ) {
            return;
        }
        let w = World::new("a 2 ssh:a\n", &[("a", Node::new(&[]))]);
        let tree = w.root().join("tree");
        let mut p = w.plan(&["cargo", "test"]);
        p.targets = vec![tree.join(".build/backend"), tree.join(".build/x")];
        let t = w.state().take_ticket(&p).unwrap();
        assert_eq!(t.info.targets.len(), 2, "一把一行：{:?}", t.info.targets);
        drop(t);
        let st = w.state();
        let other = |dirs: &[&str]| {
            let d: Vec<PathBuf> = dirs.iter().map(|x| tree.join(x)).collect();
            st.try_targets(&tree, &d, "a")
                .unwrap()
                .unwrap_or_else(|e| panic!("另一趟拿 {dirs:?} 拿不到：{}", e.display()))
        };
        // 别的目录（同一个父目录底下）：照派
        let shell = other(&[".build/shell"]);
        assert_eq!(w.run(p.clone(), quick()), 0, "{}", w.err.text());
        drop(shell);
        for (held, why) in [
            (".build/x", "同一个"),
            (".build", "包含它的"),
            (".build/backend/deep", "它包含的"),
        ] {
            let lock = other(&[held]);
            assert_eq!(w.run(waits(p.clone(), "0"), quick()), 124, "{why}");
            let tail = w.err.text().lines().last().unwrap_or_default().to_string();
            assert!(tail.contains("产物目录锁被其他作业持有："), "{why}：{tail}");
            drop(lock);
        }
        // 拿不全一把不留：拿着 .build/x 时 .build/backend 那把没被这一趟留着
        let x = other(&[".build/x"]);
        assert_eq!(w.run(waits(p.clone(), "0"), quick()), 124);
        assert!(!other(&[".build/backend"]).is_empty());
        drop(x);
        assert_eq!(w.run(p, quick()), 0, "锁都放了照派");
    }

    /// 送树一次一趟（按台 · 按远端树）：另一趟正送着这棵树 ⇒ 这一趟等它送完再送，送完就放（不拿着跑作业）。
    #[test]
    fn sending_the_tree_waits_for_another_trip_sending_the_same_tree() {
        if !crate::testkit::alone(
            "dispatch::tests::sending_the_tree_waits_for_another_trip_sending_the_same_tree",
        ) {
            return;
        }
        let w = World::new("a 2 ssh:a\n", &[("a", Node::new(&[]))]);
        let p = w.plan(&["cargo", "test"]);
        let st = w.state();
        let sending = st.try_send(&p, "a").unwrap().expect("另一趟在送");
        std::thread::scope(|s| {
            let h = s.spawn(|| w.run(p.clone(), quick()));
            let t = Instant::now();
            while w.conn.opened.lock().unwrap().is_empty()
                && t.elapsed() < devsched_wire::WALL_CEILING
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(200));
            assert!(
                w.sync.sent.lock().unwrap().is_empty(),
                "别的趟送着同一棵树时不送"
            );
            drop(sending);
            assert_eq!(h.join().unwrap(), 0, "{}", w.err.text());
        });
        assert_eq!(w.sync.sent.lock().unwrap().len(), 1);
        assert!(
            st.try_send(&p, "a").unwrap().is_some(),
            "送完就放，跑完也不拿着"
        );
        assert!(st.try_send(&p, "b").unwrap().is_some(), "按台分");
    }

    #[test]
    fn local_breach_requeues() {
        let w = World::new("l 1 local\n", &[]);
        w.local
            .outcomes
            .lock()
            .unwrap()
            .push(LocalOutcome::Breach("可用内存 1G < 2G".into()));
        // 冷 60 秒之后才再派 ⇒ 时限内派不出去
        assert_eq!(w.run(waits(w.plan(&["cargo", "build"]), "0"), quick()), 124);
        assert!(w.err.text().contains("触发停止阈值"));
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
    }

    #[test]
    fn beats_keep_flowing_while_source_is_sent() {
        let mut n = Node::new(&[]);
        n.heartbeat_timeout_s = 1;
        let w = World::new("a 1 ssh:a\n", &[("a", n)]);
        // 送源码一直送到那台收到 3 次心跳才完：送的期间心跳照发，那台（1 秒时限）才不断
        *w.sync.until_beats.lock().unwrap() = Some((w.conn.beats.clone(), 3));
        assert_eq!(
            w.run(waits(w.plan(&["cargo", "test"]), "3"), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(w.conn.job_hosts(), ["a"]);
        assert!(!w.state().cooling("a"));
    }

    #[test]
    fn cannot_open_connection_is_local_prep_not_remote() {
        let w = World::new("a 1 ssh:a\nl 1 local\n", &[("a", Node::new(&[]))]);
        w.conn.refuse.lock().unwrap().insert("a".into());
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert!(!w.state().cooling("a"), "不怪那台");
        assert_eq!(w.local.runs.lock().unwrap().len(), 1, "改在本机跑");
    }

    /// 推节点程序那一下 ssh 不通（远端连接不成）：冷那台、换下一台，不改只本机。
    #[test]
    fn unreachable_host_is_skipped_not_local() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\nl 1 local fallback=0\n",
            &[("a", Node::new(&[])), ("b", Node::new(&[]))],
        );
        w.down.lock().unwrap().insert("a".into());
        assert_eq!(
            w.run(w.plan(&["cargo", "test"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(w.conn.job_hosts(), ["b"], "{}", w.err.text());
        assert!(w.local.runs.lock().unwrap().is_empty(), "不落本机");
        assert!(w.state().cooling("a"), "远端连接不成 ⇒ 冷那台");
        assert!(w.state().down("a"), "冷却记着是远端连接不成");
        assert!(!w.log().contains("改在本机跑"), "{}", w.log());
    }

    /// 无法推送节点程序：那台那边的才报 `HostUnreachable`（派活见了它冷台换台），本机这边的不报。
    #[test]
    fn push_errors_map_to_unreachable_only_on_the_hosts_side() {
        let r = push_error(SyncError::Remote("rsync 退 255".into()));
        assert_eq!(r.kind(), io::ErrorKind::HostUnreachable);
        assert!(r.to_string().contains("rsync 退 255"), "{r}");
        let l = push_error(SyncError::Local("rsync 退 1".into()));
        assert_ne!(l.kind(), io::ErrorKind::HostUnreachable);
    }

    /// 挑预留与撤预留同一个「预留作废」：远端连接不成冷着 · drain ⇒ 撤、重挑；门槛那种冷照旧预留。
    #[test]
    fn reserve_moves_off_an_unreachable_host() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\nl 0 local reserve=0\n", &[]);
        let plan = w.plan(&["cargo", "test"]);
        let st = w.state();
        st.set_seen("a", &Node::new(&[]).facts);
        st.set_seen("b", &Node::new(&[]).facts);
        let reserve_after = |cooled: &dyn Fn(&State)| {
            let st = w.state();
            let mut t = st.take_ticket(&plan).unwrap();
            t.set_reserve("a");
            cooled(&st);
            w.with_sched(|s| {
                let hosts = s.cfg.hosts.hosts.clone();
                s.reserve(
                    &mut t,
                    &hosts,
                    &plan,
                    &Decl::default(),
                    &Excluded::new(),
                    true,
                );
            });
            let r = t.info.reserve.clone();
            let _ = std::fs::remove_dir_all(st.dir.join("cool"));
            let _ = st.set_drain("a", false);
            r
        };
        assert_eq!(
            reserve_after(&|s| s.cool_down("a", 300).unwrap()).as_deref(),
            Some("b"),
            "a 远端连接不成冷着 ⇒ 预留换成 b"
        );
        assert_eq!(
            reserve_after(&|s| s.cool("a", 30).unwrap()).as_deref(),
            Some("a"),
            "门槛那种冷照旧预留 a"
        );
        assert_eq!(
            reserve_after(&|s| s.set_drain("a", true).unwrap()).as_deref(),
            Some("b"),
            "a 不接新活 ⇒ 预留换成 b"
        );
    }

    /// 远端跑完那一行日志带节点量的实测：平均几核（CPU 秒 ÷ 跑的秒）与内存峰值，`--status` 与装箱照它算同类的。
    #[test]
    fn a_finished_trip_logs_what_it_really_used() {
        let mut n = Node::new(&[]);
        n.usage = Some((6_000, 3 * 1024, 40));
        let w = World::new("a 1 ssh:a\n", &[("a", n)]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        let log = w.log();
        let line = log
            .lines()
            .find(|l| l.contains("退 0 · 等"))
            .expect("收尾那一行");
        assert!(
            line.contains(" · 核 ") && line.contains(" · 内存 3.0G") && line.contains(" · 线程 40"),
            "{line}"
        );
    }

    /// 预留只挑这一趟去得了的台：a 上回对账已知缺这一趟要的能力 ⇒ 不挑 a；已预留着 a 的当圈撤掉、换成 b。
    #[test]
    fn reserve_skips_a_host_known_to_lack_the_caps() {
        let w = World::new("a 1 ssh:a\nb 1 ssh:b\nl 0 local reserve=0\n", &[]);
        let mut plan = w.plan(&["cargo", "test"]);
        plan.needs.insert("gui".into());
        let st = w.state();
        st.set_seen("a", &Node::new(&[]).facts);
        st.set_seen("b", &Node::new(&[]).facts);
        w.knows("a", &["tmux"]);
        let reserve = |held: Option<&str>| {
            let mut t = st.take_ticket(&plan).unwrap();
            if let Some(h) = held {
                t.set_reserve(h);
            }
            w.with_sched(|s| {
                let hosts = s.cfg.hosts.hosts.clone();
                s.reserve(
                    &mut t,
                    &hosts,
                    &plan,
                    &environ::parse("").unwrap(),
                    &Excluded::new(),
                    true,
                );
            });
            t.info.reserve.clone()
        };
        assert_eq!(reserve(None).as_deref(), Some("b"), "a 缺 gui ⇒ 不挑 a");
        assert_eq!(
            reserve(Some("a")).as_deref(),
            Some("b"),
            "预留着 a、a 已知缺 gui ⇒ 撤掉、换成 b"
        );
    }

    /// 专用台此刻不接这一号（only_for 没闲够）⇒ 不预留它：排第一的专用台 k 刚用过，不要 kvm 的号预留的是 b；已预留着 k 的撤掉、换成 b。
    #[test]
    fn only_for_host_not_reserved_by_a_ticket_it_would_refuse() {
        let w = World::new(
            "k 1 ssh:k only_for=kvm only_for_idle=30\nb 1 ssh:b\nl 0 local reserve=0\n",
            &[],
        );
        let plan = w.plan(&["cargo", "test"]);
        let st = w.state();
        st.set_seen("k", &Node::new(&[]).facts);
        st.set_seen("b", &Node::new(&[]).facts);
        st.touch_used_from("k", "p", "w", w.root());
        let reserve = |held: Option<&str>| {
            let mut t = st.take_ticket(&plan).unwrap();
            if let Some(h) = held {
                t.set_reserve(h);
            }
            w.with_sched(|s| {
                let hosts = s.cfg.hosts.hosts.clone();
                s.reserve(
                    &mut t,
                    &hosts,
                    &plan,
                    &environ::parse("").unwrap(),
                    &Excluded::new(),
                    true,
                );
            });
            t.info.reserve.clone()
        };
        assert_eq!(reserve(None).as_deref(), Some("b"), "k 此刻不接它 ⇒ 不挑 k");
        assert_eq!(
            reserve(Some("k")).as_deref(),
            Some("b"),
            "预留着 k ⇒ 撤掉、换成 b"
        );
    }

    /// 缺能力那一句：申请自己要 `bwrap>=0.8`、那台 `sandbox=bwrap` ⇒ 缺的不说成主机表那一项；申请不要它 ⇒ 说。
    #[test]
    fn missing_sandbox_cap_says_hosts_table_only_when_the_request_does_not_ask_it() {
        let w = World::new("s 1 ssh:s sandbox=bwrap\nl 0 local\n", &[]);
        let st = w.state();
        st.set_seen("s", &Node::new(&[]).facts);
        w.knows("s", &["tmux"]);
        let why = |needs: &[&str]| {
            let mut plan = w.plan(&["cargo", "test"]);
            plan.needs = needs.iter().map(|s| s.to_string()).collect();
            w.with_sched(|s| {
                let h = s.cfg.hosts.hosts[0].clone();
                s.remote_why_not(&h, &plan, &environ::parse("").unwrap(), &Excluded::new())
            })
            .unwrap_or_default()
        };
        let asked = why(&["bwrap>=0.8"]);
        assert!(!asked.contains("主机表 sandbox="), "{asked}");
        let not = why(&[]);
        assert!(not.contains("（主机表 sandbox=bwrap）"), "{not}");
    }

    #[test]
    fn panicking_sync_does_not_hang() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
            *w.sync.panic.lock().unwrap() = true;
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                w.run(w.plan(&["cargo", "test"]), quick())
            }));
            let _ = tx.send(r.is_err());
        });
        assert_eq!(
            rx.recv_timeout(devsched_wire::WALL_CEILING),
            Ok(true),
            "panic 照抛出来，不挂住"
        );
    }

    #[test]
    fn target_lock_is_not_held_while_waiting() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "test"]);
        let tgt = w.root().join("tgt");
        p.targets = vec![tgt.clone()];
        let held = w.state().try_slot("a", 1).unwrap().unwrap();
        let st = w.state();
        std::thread::scope(|s| {
            let h = s.spawn(|| w.run(waits(p, "1"), quick()));
            // 等它排上（号文件出现）再看：等条件，不睡一会儿
            let t = Instant::now();
            while std::fs::read_dir(st.dir.join("q"))
                .map(|d| d.count())
                .unwrap_or(0)
                == 0
                && t.elapsed() < devsched_wire::WALL_CEILING
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                st.try_target(&tgt, "a").unwrap().is_some(),
                "排着的时候不拿着产物目录锁"
            );
            assert_eq!(h.join().unwrap(), 124);
        });
        drop(held);
    }

    #[test]
    fn local_only_without_local_row_says_78() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "build"]);
        p.local = Some("--local".into());
        assert_eq!(w.run(p, quick()), EXIT_LOCAL_PREP);
        assert!(w
            .err
            .text()
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("[devsched] 本机准备失败"));
    }

    #[test]
    fn notes_on_the_way_do_not_look_like_the_tail() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]).reply(Reply::ok(4)))]);
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 4);
        let e = w.err.text();
        assert!(e.contains("[devsched 途中] → a"), "{e}");
        assert!(
            !e.lines().any(|l| l.starts_with("[devsched] ")),
            "命令自己退的码，末行没有收尾那一行：{e}"
        );
    }

    /// 整趟时限：申请 ＞ 项目配置 `timeout_s` ＞ 主机表那一行 `timeout_s=` ＞ 默认；排队上限：申请 ＞ 项目配置 `wait_s` ＞ 默认。各记从哪来。
    #[test]
    fn limits_follow_the_request_then_project_then_hosts_then_default() {
        let host = |l: &str| HostTable::parse(l).hosts.remove(0);
        let (a, b) = (host("a 1 ssh:a timeout_s=600\n"), host("b 1 ssh:b\n"));
        let mut p = plan_in(Path::new("/x"), &["x"]);
        assert_eq!(
            trip_limit_from(&b, &p),
            Limit::new(TRIP_LIMIT_DEFAULT, LimitFrom::Default)
        );
        assert_eq!(trip_limit_from(&a, &p), Limit::new(600, LimitFrom::Hosts));
        assert_eq!(
            wait_limit_from(&p),
            Limit::new(WAIT_DEFAULT, LimitFrom::Default)
        );
        let keys = &mut p.project.as_mut().unwrap().keys;
        keys.insert("timeout_s".into(), "30".into());
        keys.insert("wait_s".into(), "5".into());
        assert_eq!(trip_limit_from(&a, &p), Limit::new(30, LimitFrom::Project));
        assert_eq!(wait_limit_from(&p), Limit::new(5, LimitFrom::Project));
        p.timeout = Some(Limit::new(2, LimitFrom::Req));
        p.wait = Some(Limit::new(1, LimitFrom::Req));
        assert_eq!(trip_limit_from(&a, &p), Limit::new(2, LimitFrom::Req));
        assert_eq!(trip_limit(&a, &p), Duration::from_secs(2));
        assert_eq!(wait_limit_from(&p), Limit::new(1, LimitFrom::Req));
    }

    /// 途中那一行写出这一趟的整趟时限与从哪来；跑着的号（`--status` 那一行的申请）也写着。
    #[test]
    fn the_route_note_and_the_running_ticket_name_the_trip_limit() {
        let w = World::new(
            "a 1 ssh:a timeout_s=600\n",
            &[("a", Node::new(&[]).reply(Reply::ok(0)))],
        );
        let mut p = w.plan(&["cargo", "test"]);
        p.timeout = Some(Limit::new(30, LimitFrom::Req));
        let st = w.state();
        let seen = std::sync::Mutex::new(Vec::<String>::new());
        let done = std::sync::atomic::AtomicBool::new(false);
        // 那一趟的退出帧压着，看到跑着的号写了时限才放（不靠赶上看一眼）
        w.hold_exit.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::SeqCst) {
                    for t in st.running().into_iter().chain(st.tickets()) {
                        let r = t.req_words();
                        if r.ends_with("· 时限 30 秒（申请）") {
                            w.hold_exit
                                .store(false, std::sync::atomic::Ordering::SeqCst);
                        }
                        seen.lock().unwrap().push(r);
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            });
            assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let e = w.err.text();
        assert!(
            e.contains("[devsched 途中] → a · 时限 30 秒（申请）"),
            "{e}"
        );
        let seen = seen.into_inner().unwrap();
        assert!(
            seen.iter().any(|r| r.ends_with("· 时限 30 秒（申请）")),
            "跑着的号没写时限：{seen:?}"
        );
    }

    /// 排队上限照申请 `wait=`，盖过项目配置的 `wait_s`；末行说上限多少、从哪来。
    #[test]
    fn queue_wait_follows_the_request_over_the_project() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let _full = w.state().try_slot("a", 1).unwrap().unwrap();
        let mut p = waits(w.plan(&["cargo", "test"]), "600");
        p.wait = Some(Limit::new(1, LimitFrom::Req));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                let _ = tx.send(w.run(p, quick()));
            });
            let code = rx.recv_timeout(Duration::from_secs(10));
            w.gone.store(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(code, Ok(124), "申请 wait=1 却照项目排着：{}", w.err.text());
        });
        assert_eq!(queued(&w.state()), 0, "号没交回");
        let e = w.err.text();
        assert!(e.contains("排队上限 1 秒（申请）"), "{e}");
    }

    #[test]
    fn own_output_never_goes_to_untrusted_host() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b trust=own\n",
            &[("a", Node::new(&[])), ("b", Node::new(&[]))],
        );
        let mut p = w.plan(&["cargo", "test", "bless"]);
        p.own = true; // 计划本来会把它定成只本机；这里不定，单看信任这一道
        assert_eq!(w.run(p, quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"]);
    }

    /// 申请 own 的趟 ⇒ 只派可信那台、跑完把 pulldirs 拉回本机树（新出的写回、那台删了的本机也删）。
    fn own_world(hosts: &str) -> (World, Plan) {
        let names: Vec<&str> = hosts
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        let nodes: Vec<(&str, Node)> = names.iter().map(|n| (*n, Node::new(&[]))).collect();
        let w = World::new(hosts, &nodes);
        for n in &names {
            w.knows(n, &[]);
        }
        let root = w.root().join("tree");
        std::fs::create_dir_all(root.join("gen")).unwrap();
        std::fs::write(root.join("gen/old.ts"), "old").unwrap();
        std::fs::write(root.join("gen/.env.x"), "secret").unwrap();
        let remote = w.root().join("far");
        std::fs::create_dir_all(remote.join("gen")).unwrap();
        std::fs::write(remote.join("gen/new.ts"), "new").unwrap();
        *w.sync.remote_tree.lock().unwrap() = Some(remote);
        let mut p = w.plan(&["cargo", "test", "bless"]);
        p.own = true;
        p.project
            .as_mut()
            .unwrap()
            .keys
            .insert("pulldirs".into(), "gen".into());
        (w, p)
    }

    #[test]
    fn own_trip_on_trusted_host_pulls_named_dirs_back() {
        let (w, p) = own_world("u 1 ssh:u\na 1 ssh:a trust=own\n");
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        assert_eq!(w.conn.job_hosts(), ["a"], "不可信的 u 不派");
        assert_eq!(*w.sync.pulled.lock().unwrap(), ["a"]);
        let tree = w.root().join("tree");
        assert_eq!(
            std::fs::read_to_string(tree.join("gen/new.ts")).unwrap(),
            "new"
        );
        assert!(!tree.join("gen/old.ts").exists(), "那台没了的本机也删");
        assert!(tree.join("gen/.env.x").exists(), "排除清单点到的不碰");
        assert!(w.err.text().contains("拉回"), "{}", w.err.text());
        assert!(
            !w.root()
                .join("state/pull")
                .read_dir()
                .is_ok_and(|mut d| d.next().is_some()),
            "暂存跑完就删"
        );
    }

    #[test]
    fn pull_failing_on_the_far_side_cools_and_retries() {
        let (w, p) = own_world("a 1 ssh:a trust=own\nb 1 ssh:b trust=own\n");
        *w.sync.pull_fail.lock().unwrap() = Some(SyncError::Remote("rsync 退 12".into()));
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        assert!(w.state().cooling("a"));
        assert_eq!(*w.sync.pulled.lock().unwrap(), ["a", "b"]);
        assert!(w.root().join("tree/gen/new.ts").exists());
    }

    #[test]
    fn pull_failing_here_reruns_locally() {
        let (w, p) = own_world("a 1 ssh:a trust=own\nl 1 local trust=own\n");
        *w.sync.pull_fail.lock().unwrap() = Some(SyncError::Local("写不了暂存".into()));
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        assert!(!w.state().cooling("a"), "本机这边的错不怪那台");
        assert_eq!(w.local.runs.lock().unwrap().len(), 1, "改在本机跑");
    }

    #[test]
    fn ssh_argv_needs_base_and_is_an_array() {
        let t = HostTable::parse(
            "a 1 ssh:a-host base=/srv/ds/ on=threads>=150:refuse,idle>=0s:clear\nb 1 ssh:b\n",
        );
        // 远端命令都先过查根那道检查
        let g = |cmd: String| devsched_wire::guard::wrap(false, false, "/srv/ds", &cmd);
        let v = ssh_argv(&t.hosts[0]).unwrap();
        assert_eq!(v[0], "ssh");
        assert_eq!(v[v.len() - 2], "a-host");
        assert_eq!(
            v[v.len() - 1],
            g(format!(
                "'/srv/ds/state/devsched-node-{}' --root '/srv/ds' --on '{}'",
                devsched_wire::proto(),
                "procs>=256:refuse,procs>256:shed,mem<1:shed,disk<5:shed,lost>=600s:clear,lost>=43200s:wipe,threads>=150:refuse,idle>=0s:clear"
            )),
            "连的是这一版的节点程序（新旧并存），带合好的收场触发"
        );
        assert!(ssh_argv(&t.hosts[1]).is_err());
        // 开机清理照主机表 boot= 装或卸
        let b = HostTable::parse("a 1 ssh:a-host base=/srv/ds boot=1\nc 1 ssh:c base=/srv/ds\n");
        let tail = |h: &Host| boot_argv(h).unwrap().pop().unwrap();
        let node = format!("'/srv/ds/state/devsched-node-{}'", devsched_wire::proto());
        assert_eq!(
            tail(&b.hosts[0]),
            g(format!("{node} --boot on --root '/srv/ds'"))
        );
        assert_eq!(
            tail(&b.hosts[1]),
            g(format!("{node} --boot off --root '/srv/ds'"))
        );
        let a = audit_argv(&t.hosts[0]).unwrap();
        assert_eq!(
            a[..v.len() - 1],
            v[..v.len() - 1],
            "ssh 选项与去法同连节点那一下"
        );
        assert!(
            a[a.len() - 1].ends_with(" devsched --audit --root '/srv/ds'"),
            "查残留跑送过去的那一份：{}",
            a[a.len() - 1]
        );
    }

    /// 查残留：本机的节点程序经标准输入送到那台的临时文件里跑（不过查根、不带 `--own`），退出码原样，跑完那份临时文件不在
    ///（末段在本机 sh 里跑，标准输入给一份假节点程序）。
    #[test]
    fn audit_runs_the_node_it_sends_and_removes_it() {
        let t = crate::testkit::TempDir::new("audit");
        let fake = t.path().join("fake-node");
        let said = t.path().join("said");
        crate::testkit::write_exe(
            &fake,
            &format!(
                "#!/bin/sh\necho \"$0\" >'{}'\necho \"$*\" >>'{}'\nexit 1\n",
                said.display(),
                said.display()
            ),
        );
        let h = HostTable::parse("a 1 ssh:a-host base=/srv/nothere trust=own\n");
        let a = audit_argv(&h.hosts[0]).unwrap();
        let s = ssh_argv(&h.hosts[0]).unwrap();
        assert_eq!(a[..a.len() - 1], s[..s.len() - 1], "ssh 选项与去法同连节点");
        let code = std::process::Command::new("sh")
            .arg("-c")
            .arg(&a[a.len() - 1])
            .stdin(std::fs::File::open(&fake).unwrap())
            .status()
            .unwrap()
            .code();
        assert_eq!(code, Some(1), "退出码照节点程序");
        let text = std::fs::read_to_string(&said).unwrap();
        let mut lines = text.lines();
        let ran = lines.next().unwrap();
        assert_eq!(
            lines.next(),
            Some("--audit --root /srv/nothere"),
            "不带 --own"
        );
        assert!(!ran.starts_with("/srv/nothere"), "跑的不是根里的：{ran}");
        assert!(!Path::new(ran).exists(), "跑完删掉：{ran}");
        // 内存盘挂成 noexec（放在 /dev/shm 的那份跑不了，退 126）⇒ 挪到 /tmp 再跑一回，两份都删掉
        crate::testkit::write_exe(
            &fake,
            &format!(
                "#!/bin/sh\necho \"$0\" >>'{}'\ncase \"$0\" in /dev/shm/*) exit 126;; esac\nexit 0\n",
                said.display()
            ),
        );
        std::fs::remove_file(&said).unwrap();
        let code = std::process::Command::new("sh")
            .arg("-c")
            .arg(&a[a.len() - 1])
            .stdin(std::fs::File::open(&fake).unwrap())
            .status()
            .unwrap()
            .code();
        assert_eq!(code, Some(0), "挪过去跑成了 ⇒ 照它的码");
        let text = std::fs::read_to_string(&said).unwrap();
        let ran: Vec<&str> = text.lines().collect();
        assert!(ran.last().unwrap().starts_with("/tmp/"), "{ran:?}");
        for p in &ran {
            assert!(!Path::new(p).exists(), "跑完删掉：{p}");
        }
    }

    /// 连那台的那条远端命令先查根：`state/` 是链接指到别处的程序 ⇒ 不跑；自己的根 ⇒ 照跑（在本机 sh 里跑末段）。
    #[test]
    fn remote_command_runs_the_node_only_from_a_root_that_is_ours_alone() {
        use std::os::unix::fs::PermissionsExt;
        let t = crate::testkit::TempDir::new("guardssh");
        let mark = t.path().join("ran");
        let prog = |dir: &std::path::Path| {
            let p = dir.join(format!("devsched-node-{}", devsched_wire::proto()));
            crate::testkit::write_exe(&p, &format!("#!/bin/sh\ntouch '{}'\n", mark.display()));
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        };
        let run = |base: &std::path::Path| {
            let h = HostTable::parse(&format!("a 1 ssh:a base={}\n", base.display()));
            let cmd = ssh_argv(&h.hosts[0]).unwrap().pop().unwrap();
            std::process::Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .status()
                .unwrap()
                .code()
        };
        // 别人抢建的根：state 是链接，指到别处的程序
        let bad = t.path().join("bad");
        let elsewhere = t.path().join("elsewhere");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        prog(&elsewhere);
        std::os::unix::fs::symlink(&elsewhere, bad.join("state")).unwrap();
        assert_ne!(run(&bad), Some(0));
        assert!(!mark.exists(), "根不是自己独占的 ⇒ 不 exec 里面的程序");
        // 自己的根 ⇒ 照跑
        let good = t.path().join("good");
        std::fs::create_dir_all(good.join("state")).unwrap();
        prog(&good.join("state"));
        assert_eq!(run(&good), Some(0));
        assert!(mark.exists(), "自己的根照跑");
    }

    /// `trust=own` 的台：查根带 `o`（上级粘滞位那一条不查）、节点程序带 `--own`；不可信台都不带。
    #[test]
    fn own_host_commands_carry_own_to_guard_and_node() {
        let t = HostTable::parse(
            "a 1 ssh:a-host base=/srv/ds trust=own boot=1\nb 1 ssh:b-host base=/srv/ds boot=1\n",
        );
        let node = format!("'/srv/ds/state/devsched-node-{}'", devsched_wire::proto());
        let g = |own: bool, cmd: String| devsched_wire::guard::wrap(false, own, "/srv/ds", &cmd);
        for (h, own) in [(&t.hosts[0], true), (&t.hosts[1], false)] {
            let n = if own {
                format!("{node} --own")
            } else {
                node.clone()
            };
            assert_eq!(
                ssh_argv(h).unwrap().pop().unwrap(),
                g(
                    own,
                    format!("{n} --root '/srv/ds' --on '{}'", life_core::render(&h.on()))
                )
            );
            assert_eq!(
                boot_argv(h).unwrap().pop().unwrap(),
                g(own, format!("{n} --boot on --root '/srv/ds'"))
            );
            let a = audit_argv(h).unwrap().pop().unwrap();
            assert!(!a.contains("--own"), "查残留不查根、不带 --own：{a}");
        }
    }

    /// 根的上级 0777 无粘滞位（如 `/data`）：可信台的远端命令照跑，不可信台照旧不跑（在本机 sh 里跑末段）。
    #[test]
    fn open_parent_is_fine_only_on_an_own_host() {
        use std::os::unix::fs::PermissionsExt;
        let t = crate::testkit::TempDir::new("guardown");
        let up = t.path().join("data");
        let base = up.join("dsrs");
        std::fs::create_dir_all(base.join("state")).unwrap();
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o777)).unwrap();
        let run = |opts: &str| {
            let h = HostTable::parse(&format!("a 1 ssh:a base={} {opts}\n", base.display()));
            let mut v = ssh_argv(&h.hosts[0]).unwrap();
            // 节点程序换成 true：只看查根过不过
            let node = q(&crate::push::remote_node(&base.display().to_string()));
            let cmd = v.pop().unwrap().replacen(&node, "true", 1);
            std::process::Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .status()
                .unwrap()
                .code()
        };
        assert_eq!(run("trust=own"), Some(0), "可信台：上级 0777 照用");
        assert_eq!(run(""), Some(devsched_wire::guard::EXIT), "不可信台照旧拒");
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn ssh_argv_passes_wrap_to_the_node() {
        let t = HostTable::parse(
            "a 1 ssh:a base=/srv/ds wrap=sudo,-n,/usr/local/sbin/node-slice\nb 1 ssh:b base=/srv/ds\n",
        );
        assert_eq!(
            ssh_argv(&t.hosts[0]).unwrap().last().unwrap(),
            &devsched_wire::guard::wrap(
                false,
                false,
                "/srv/ds",
                &format!(
                    "'/srv/ds/state/devsched-node-{}' --root '/srv/ds' --on '{}' --wrap 'sudo,-n,/usr/local/sbin/node-slice'",
                    devsched_wire::proto(),
                    life_core::render(&t.hosts[0].on())
                )
            )
        );
        assert!(
            !ssh_argv(&t.hosts[1])
                .unwrap()
                .last()
                .unwrap()
                .contains("--wrap"),
            "没写 wrap= ⇒ 不带"
        );
    }

    #[test]
    fn project_set_forces_vars_in_the_job_over_the_callers() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "test"]);
        let keys = &mut p.project.as_mut().unwrap().keys;
        keys.insert("set".into(), "QW_WRAP=".into());
        keys.insert("env".into(), "QW_WRAP".into());
        // 调用方设着也盖掉
        p.vars.insert("QW_WRAP".into(), "w".into());
        assert_eq!(w.run(p, quick()), 0);
        let jobs = w.conn.jobs.lock().unwrap();
        assert_eq!(
            jobs[0].1.env.get("QW_WRAP").map(|s| s.as_str()),
            Some(""),
            "{:?}",
            jobs[0].1.env
        );
    }

    /// 声明值里的 `{tree}` 到了作业帧是这棵树在那台的根（与路径改写的树根同一个），服务的变量里也是。
    #[test]
    fn the_tree_placeholder_reaches_the_job_as_this_trees_root_on_that_host() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let r = w.sh_node("a", "ra");
        let p = w.decl_plan(
            // `only` 在对账作业的环境里跑：那里的 `{tree}` 也要展开成绝对路径，不然这一项当不装、作业里没有 QB
            "[sc]\nenv = QB={tree}:{cache}\nonly = case \"$QB\" in /*) ;; *) exit 1 ;; esac\nserve = sleep 1\nsock = QB_SOCK\n",
            &[],
        );
        let want = format!(
            "{}/projects/{}/{}",
            r.display(),
            p.project.as_ref().unwrap().name,
            p.tree
        );
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        let jobs = w.conn.jobs.lock().unwrap();
        let job = &jobs.last().unwrap().1;
        assert_eq!(
            job.env.get("QB").map(String::as_str),
            Some(format!("{want}:{}/cache/sc", r.display()).as_str()),
            "{:?}",
            job.env
        );
        assert_eq!(
            job.services[0].env.get("QB"),
            job.env.get("QB"),
            "服务拿到的也是这棵树的根"
        );
    }

    /// 调度替作业设的只有申请的核数：作业照它定自己并几路，不拿整台的核数。
    #[test]
    fn the_job_is_told_how_many_cores_it_asked_for() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let mut p = w.plan(&["cargo", "test"]);
        p.cpus = 2;
        // 调用方自己设着也盖掉：数只从申请来
        p.vars.insert("DEVSCHED_CPUS".into(), "64".into());
        p.project
            .as_mut()
            .unwrap()
            .keys
            .insert("env".into(), "DEVSCHED_CPUS".into());
        assert_eq!(w.run(p, quick()), 0, "{}", w.err.text());
        let jobs = w.conn.jobs.lock().unwrap();
        assert_eq!(
            jobs[0].1.env.get("DEVSCHED_CPUS").map(|s| s.as_str()),
            Some("2"),
            "{:?}",
            jobs[0].1.env
        );
    }

    #[test]
    fn project_hosts_key_limits_remote_hosts() {
        let w = World::new(
            "a 1 ssh:a\nb 1 ssh:b\n",
            &[("a", Node::new(&[])), ("b", Node::new(&[]))],
        );
        let mut p = w.plan(&["cargo", "test"]);
        p.project
            .as_mut()
            .unwrap()
            .keys
            .insert("hosts".into(), "b".into());
        assert_eq!(w.run(p, quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["b"]);
        assert!(
            !w.conn.opened.lock().unwrap().iter().any(|h| h == "a"),
            "项目只许 b ⇒ a 一趟都不连"
        );
    }

    /// 记下几棵树「上回用过」的先后：越靠前越旧（修改时刻往回拨）。
    fn used_in_order(st: &State, host: &str, trees: &[&str]) {
        let now = std::time::SystemTime::now();
        for (i, t) in trees.iter().enumerate() {
            st.touch_used(host, "alpha", t);
            let p = st.dir.join("used").join(host).join("alpha").join(t);
            let at = now - Duration::from_secs(86400 * (trees.len() - i) as u64);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
    }

    /// 本机那棵工作树没了 ⇒ 那台对应的远端树（连它的产物）当场收，不等过上限；刚用过的也收；
    /// 本机树还在的 · 没记来处的照旧只按上限删。
    #[test]
    fn a_remote_tree_whose_local_worktree_is_gone_is_cleaned_at_once() {
        let w = World::new("a 1 ssh:a trees=10\n", &[("a", Node::new(&[]))]);
        let plan = w.plan(&["cargo", "test"]);
        let st = w.state();
        let gone = w.root().join("gone-tree");
        let kept = w.root().join("kept-tree");
        std::fs::create_dir_all(&kept).unwrap();
        st.touch_used_from("a", "alpha", "g1", &gone);
        st.touch_used_from("a", "alpha", "k1", &kept);
        st.touch_used("a", "alpha", "u1");
        w.sync.put_trees(
            "a",
            "alpha",
            vec!["g1".into(), "k1".into(), "u1".into(), plan.tree.clone()],
        );
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        let cleaned: Vec<String> = w
            .conn
            .cleaned
            .lock()
            .unwrap()
            .iter()
            .map(|(_, t)| t.clone())
            .collect();
        assert_eq!(cleaned, ["g1"]);
        assert!(st.used_at("a", "alpha", "g1").is_none(), "收了就不再记它");
        assert!(w.log().contains("本机的树已不存在"), "{}", w.log());
    }

    #[test]
    fn over_tree_limit_cleans_oldest_first_skipping_busy_and_keeps_this_one() {
        let mut node = Node::new(&[]);
        node.busy = vec!["t2".into()];
        let w = World::new("a 1 ssh:a trees=3\n", &[("a", node)]);
        let plan = w.plan(&["cargo", "test"]);
        let this = plan.tree.clone();
        let mut on_a: Vec<String> = [".del-t0.123.1", "old1", "t1", "t2", "t3", "t4", "t5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        on_a.push(this.clone());
        w.sync.put_trees("a", "alpha", on_a);
        used_in_order(&w.state(), "a", &["t1", "t2", "t3", "t4", "t5"]);
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        let cleaned: Vec<String> = w
            .conn
            .cleaned
            .lock()
            .unwrap()
            .iter()
            .map(|(_, t)| t.clone())
            .collect();
        // 7 棵树（.del-* 不算）、留 3 棵：没记过的 old1 最先，t2 在跑跳过；剩 t2 · t5 · 这一趟的
        assert_eq!(cleaned, ["old1", "t1", "t3", "t4"]);
        assert_eq!(w.conn.job_hosts(), ["a"], "删完照派");
        assert!(
            w.state().used_at("a", "alpha", &this).is_some(),
            "这一趟的树记下用过"
        );
    }

    /// 主机表一行没写 `trees`（也没写 `disk`）⇒ 照默认 10 删：12 棵删最久没用的两棵。
    #[test]
    fn hosts_without_trees_key_prune_to_the_default() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&[]))]);
        let plan = w.plan(&["cargo", "test"]);
        let names: Vec<String> = (1..=11).map(|i| format!("t{i:02}")).collect();
        let mut on_a = names.clone();
        on_a.push(plan.tree.clone());
        w.sync.put_trees("a", "alpha", on_a);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        used_in_order(&w.state(), "a", &refs);
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        assert_eq!(cleaned_on(&w), ["t01", "t02"]);
    }

    #[test]
    fn low_disk_alone_cleans_nothing_and_the_gate_decides() {
        let mut node = Node::new(&[]);
        node.facts.disk = Some(4 * 1024);
        let w = World::new("a 1 ssh:a keep_disk=10\n", &[("a", node)]);
        let plan = w.plan(&["cargo", "test"]);
        w.sync.put_trees(
            "a",
            "alpha",
            ["t1", "t2", "t3"].iter().map(|s| s.to_string()).collect(),
        );
        used_in_order(&w.state(), "a", &["t1", "t2", "t3"]);
        // 树数没过上限：盘紧也不删（量数在删的当下跟不上），只由门槛不放行
        let code = w.run(waits(plan, "0"), quick());
        assert_eq!(code, EXIT_TIMEOUT);
        assert!(cleaned_on(&w).is_empty(), "{:?}", cleaned_on(&w));
        assert!(w.conn.job_hosts().is_empty());
    }

    fn cleaned_on(w: &World) -> Vec<String> {
        w.conn
            .cleaned
            .lock()
            .unwrap()
            .iter()
            .map(|(_, t)| t.clone())
            .collect()
    }

    #[test]
    fn one_trip_cleans_at_most_four_and_an_old_mirror_is_just_a_never_used_tree() {
        let w = World::new("a 1 ssh:a trees=1\n", &[("a", Node::new(&[]))]);
        let plan = w.plan(&["cargo", "test"]);
        // 以前推镜像留下的 `_mirror.git`：没记过「用过」，当最久没用的树最先删
        let trees: Vec<String> = ["_mirror.git", "t1", "t2", "t3", "t4", "t5", "t6"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        w.sync.put_trees("a", "alpha", trees);
        used_in_order(&w.state(), "a", &["t1", "t2", "t3", "t4", "t5", "t6"]);
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        assert_eq!(
            cleaned_on(&w),
            ["_mirror.git", "t1", "t2", "t3"],
            "一趟至多 4 棵、旧镜像最先"
        );
        assert!(w.log().contains("还剩 4 个"), "{}", w.log());
    }

    #[test]
    fn target_dirs_go_with_their_tree_and_shared_ones_and_recent_ones_stay() {
        let w = World::new("a 1 ssh:a trees=1\n", &[("a", Node::new(&[]))]);
        let mut plan = w.plan(&["cargo", "test"]);
        let sib = w.root().join("sibling-repo");
        plan.project
            .as_mut()
            .unwrap()
            .keys
            .insert("siblings".into(), sib.display().to_string());
        // 这一趟的树外产物目录
        plan.targets = vec![w.root().join("outside-target")];
        let rw = Rewriter::new(&plan, "/srv/ds");
        let sib_name = rw.shared_names()[0].clone();
        let my_target = rw.own_names()[1].clone();
        let mut on_a: Vec<String> = ["t1", "busy-now", "target-0a1b2c3d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        on_a.push(sib_name);
        on_a.push(my_target.clone());
        w.sync.put_trees("a", "alpha", on_a);
        used_in_order(&w.state(), "a", &["t1"]);
        // 别的趟刚连上、正送着
        w.state().touch_used("a", "alpha", "busy-now");
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        // 别人的 target-*（没记过）最先，其次 t1；刚用过的 · 兄弟仓 · 这一趟自己的产物目录不删
        assert_eq!(cleaned_on(&w), ["target-0a1b2c3d", "t1"]);
        assert!(
            w.state().used_at("a", "alpha", &my_target).is_some(),
            "这一趟的产物目录跟着树记下用过"
        );
    }

    #[test]
    fn under_the_limits_nothing_is_cleaned() {
        let w = World::new("a 1 ssh:a trees=3 keep_disk=10\n", &[("a", Node::new(&[]))]);
        let plan = w.plan(&["cargo", "test"]);
        w.sync.put_trees(
            "a",
            "alpha",
            ["t1", "t2"].iter().map(|s| s.to_string()).collect(),
        );
        assert_eq!(w.run(plan, quick()), 0);
        assert!(w.conn.cleaned.lock().unwrap().is_empty());
    }

    /// 记下另一个项目几棵树「上回用过」的先后：越靠前越旧。
    fn used_in_order_of(st: &State, host: &str, project: &str, trees: &[&str]) {
        let now = std::time::SystemTime::now();
        for (i, t) in trees.iter().enumerate() {
            st.touch_used(host, project, t);
            let p = st.dir.join("used").join(host).join(project).join(t);
            let at = now - Duration::from_secs(86400 * (trees.len() - i) as u64);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// 一台统一删，不靠项目来连：alpha 这一趟连上那台，那台上别的项目过了上限的也删；
    /// 别的项目照它本机的配置认兄弟仓，本机没有配置的只认记过「用过」的。
    #[test]
    fn other_projects_on_the_host_are_pruned_by_their_own_config() {
        let w = World::new("a 1 ssh:a trees=2\n", &[("a", Node::new(&[]))]);
        let sib = "/x/beta-sib";
        std::fs::write(
            w.root().join("cfg/projects/beta.conf"),
            format!("marker = m\nsiblings = {sib}\n"),
        )
        .unwrap();
        let sib_name = crate::plan::tree_name(Path::new(sib));
        let plan = w.plan(&["cargo", "test"]);
        w.sync.put_trees("a", "alpha", vec![plan.tree.clone()]);
        let mut beta = names(&["b1", "b2", "b3", "b4"]);
        beta.push(sib_name);
        w.sync.put_trees("a", "beta", beta);
        // gamma 本机没配置：它的兄弟仓 · 旧镜像认不出，只认这台调度端记过「用过」的
        w.sync.put_trees(
            "a",
            "gamma",
            names(&["_mirror.git", "my.git", "gsib", "g1", "g2", "g3"]),
        );
        used_in_order_of(&w.state(), "a", "beta", &["b1", "b2", "b3", "b4"]);
        used_in_order_of(&w.state(), "a", "gamma", &["g1", "g2", "g3"]);
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        // beta 4 棵留 2（兄弟仓不算）；gamma 记过的 3 棵留 2（没记过的不算、不删）
        assert_eq!(cleaned_on(&w), ["beta/b1", "beta/b2", "gamma/g1"]);
    }

    /// 别的项目「一趟时限之内用过的不删」照它自己的时限：alpha 的时限短，beta 正送着的树过了 alpha 的时限也不删。
    #[test]
    fn other_projects_recent_trees_follow_their_own_trip_limit() {
        let w = World::new("a 1 ssh:a trees=1\n", &[("a", Node::new(&[]))]);
        std::fs::write(
            w.root().join("cfg/projects/beta.conf"),
            "marker = m\ntimeout_s = 7200\n",
        )
        .unwrap();
        let mut plan = w.plan(&["cargo", "test"]);
        plan.project
            .as_mut()
            .unwrap()
            .keys
            .insert("timeout_s".into(), "600".into());
        w.sync.put_trees("a", "alpha", vec![plan.tree.clone()]);
        w.sync.put_trees("a", "beta", names(&["b1", "b2", "b3"]));
        let st = w.state();
        let now = std::time::SystemTime::now();
        for (t, ago) in [("b1", 3 * 86400), ("b2", 20 * 60), ("b3", 10 * 60)] {
            st.touch_used("a", "beta", t);
            std::fs::File::options()
                .write(true)
                .open(st.dir.join("used/a/beta").join(t))
                .unwrap()
                .set_modified(now - Duration::from_secs(ago))
                .unwrap();
        }
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        assert_eq!(cleaned_on(&w), ["beta/b1"]);
    }

    /// 几个项目合起来一趟至多 4 个，这一趟的项目先删。
    #[test]
    fn one_trip_cleans_at_most_four_across_projects_this_one_first() {
        let w = World::new("a 1 ssh:a trees=1\n", &[("a", Node::new(&[]))]);
        let plan = w.plan(&["cargo", "test"]);
        let mut alpha = names(&["t1", "t2", "t3"]);
        alpha.push(plan.tree.clone());
        w.sync.put_trees("a", "alpha", alpha);
        w.sync.put_trees("a", "aaa", names(&["x1", "x2", "x3"]));
        used_in_order(&w.state(), "a", &["t1", "t2", "t3"]);
        used_in_order_of(&w.state(), "a", "aaa", &["x1", "x2", "x3"]);
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        assert_eq!(cleaned_on(&w), ["t1", "t2", "t3", "aaa/x1"]);
    }

    /// 那台根下 `cache/<名>` 放一份 `kib` KiB 的文件。
    fn cache_of(root: &Path, name: &str, kib: usize) {
        let d = root.join("cache").join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("blob"), vec![7u8; kib * 1024]).unwrap();
    }

    /// 记下几项缓存「上回用过」的先后：越靠前越旧。
    fn cache_used_in_order(st: &State, host: &str, items: &[&str]) {
        let now = std::time::SystemTime::now();
        for (i, n) in items.iter().enumerate() {
            st.touch_cache_used(host, n);
            let p = st.dir.join("cacheused").join(host).join(n);
            let at = now - Duration::from_secs(86400 * (items.len() - i) as u64);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
    }

    /// 两项声明的环境（mine · u1），那台另有 old（没记过用过）· u2（记过、很久以前）的缓存。
    const CACHE_DECL: &str = "[mine]\nprobe = echo\n[u1]\nprobe = echo\n";

    /// 「一趟时限之内用过的不删」照项目的时限：这一趟申请写的短 `timeout=` 不把别人十分钟前用过的缓存算成旧的。
    #[test]
    fn a_requests_short_timeout_does_not_shrink_the_recently_used_window() {
        let w = World::new("a 1 ssh:a cache=0.002\n", &[]);
        let ra = w.sh_node("a", "ra");
        cache_of(&ra, "mine", 900);
        cache_of(&ra, "u2", 3 * 1024);
        let st = w.state();
        st.touch_cache_used("a", "u2");
        std::fs::File::options()
            .write(true)
            .open(st.dir.join("cacheused/a/u2"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(600))
            .unwrap();
        let mut plan = w.decl_plan(CACHE_DECL, &[]);
        plan.timeout = Some(Limit::new(1, LimitFrom::Req));
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        let dropped: Vec<String> = cleaned_on(&w)
            .into_iter()
            .filter_map(|c| c.strip_prefix("cache:").map(String::from))
            .collect();
        assert!(dropped.is_empty(), "十分钟前用过的照删了：{dropped:?}");
    }

    #[test]
    fn over_cache_limit_drops_least_recently_used_items_not_this_trips() {
        // 上限 0.002 G ≈ 2 MiB：合计 0.9 ＋ 0.9 ＋ 3 ＋ 0.1 MiB 过了；删掉没记过的 old 就不过
        let w = World::new("a 1 ssh:a cache=0.002\n", &[]);
        let ra = w.sh_node("a", "ra");
        cache_of(&ra, "mine", 900);
        cache_of(&ra, "u1", 900);
        cache_of(&ra, "old", 3 * 1024);
        cache_of(&ra, "u2", 100);
        cache_used_in_order(&w.state(), "a", &["u2"]);
        let plan = w.decl_plan(CACHE_DECL, &[]);
        let tree = plan.tree.clone();
        for it in ["old", "mine"] {
            w.state().set_warmed("a", "alpha", &tree, it, "d");
        }
        assert_eq!(w.run(plan, quick()), 0, "{}", w.err.text());
        let dropped: Vec<String> = cleaned_on(&w)
            .into_iter()
            .filter_map(|c| c.strip_prefix("cache:").map(String::from))
            .collect();
        assert_eq!(
            dropped,
            ["old"],
            "没记过的最先、删到不超为止；这一趟用着的不删"
        );
        assert!(
            w.state().warmed("a", "alpha", &tree, "old").is_none(),
            "删了的预热记录跟着没了"
        );
        assert!(w.state().warmed("a", "alpha", &tree, "mine").is_some());
        assert!(!w.state().cache_sizes("a").contains_key("old"));
        assert!(
            w.state().cache_used_at("a", "mine").is_some(),
            "这一趟用着的记下用过"
        );
        assert_eq!(w.conn.job_hosts(), ["a"], "删完照派");
    }

    #[test]
    fn under_cache_limit_drops_nothing_and_one_trip_drops_at_most_four() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        for n in ["c1", "c2", "c3", "c4", "c5", "c6"] {
            cache_of(&ra, n, 1024);
        }
        assert_eq!(w.run(w.decl_plan(CACHE_DECL, &[]), quick()), 0);
        assert!(cleaned_on(&w).is_empty(), "没写 cache ⇒ 默认 50 G，没过");
        let w = World::new("a 1 ssh:a cache=0.001\n", &[]);
        let ra = w.sh_node("a", "ra");
        for n in ["c1", "c2", "c3", "c4", "c5", "c6"] {
            cache_of(&ra, n, 1024);
        }
        assert_eq!(w.run(w.decl_plan(CACHE_DECL, &[]), quick()), 0);
        assert_eq!(
            cleaned_on(&w),
            ["cache:c1", "cache:c2", "cache:c3", "cache:c4"],
            "一趟至多 4 项"
        );
    }

    const GIB: u64 = 1 << 30;

    #[test]
    fn over_write_budget_keeps_remote_capable_trips_off_this_machine() {
        for (written, says) in [(Some(2 * GIB), "超过预算"), (None, "无法测量")] {
            let w = World::new(
                "a 1 ssh:a\nl 2 local write_budget=1\n",
                &[("a", Node::new(&[]))],
            );
            *w.written.lock().unwrap() = written;
            w.state().cool("a", 600).unwrap();
            let said =
                |seen: &[String]| seen.iter().any(|s| s.contains("写盘") && s.contains(says));
            let (code, seen) = run_watching_waits(&w, w.plan(&["cargo", "test"]), said);
            assert!(said(&seen), "{seen:?}");
            assert_eq!(code, EXIT_CALLER_GONE);
            assert!(
                w.local.runs.lock().unwrap().is_empty(),
                "远端全冷着也不在本机跑"
            );
        }
        // 没过预算 ⇒ 照常：远端冷着、本机接
        let w = World::new(
            "a 1 ssh:a\nl 2 local write_budget=1\n",
            &[("a", Node::new(&[]))],
        );
        *w.written.lock().unwrap() = Some(GIB / 2);
        w.state().cool("a", 600).unwrap();
        assert_eq!(w.run(w.plan(&["cargo", "test"]), quick()), 0);
        assert_eq!(w.local.runs.lock().unwrap().len(), 1);
    }

    /// 判「放了位锁、当场再拿得到」：单跑（同一份测试二进制里别的测试 fork 的子进程在 exec 之前也攥着那份锁）。
    #[test]
    fn over_write_budget_runs_local_only_trips_one_at_a_time_and_says_so() {
        if !crate::testkit::alone(
            "dispatch::tests::over_write_budget_runs_local_only_trips_one_at_a_time_and_says_so",
        ) {
            return;
        }
        let w = World::new("l 2 local write_budget=1\n", &[]);
        *w.written.lock().unwrap() = Some(2 * GIB);
        let mut p = w.plan(&["cargo", "build"]);
        p.local = Some("只本机".into());
        let held = w.state().try_slot("l", 1).unwrap().unwrap();
        assert_eq!(
            w.run(waits(p.clone(), "0"), quick()),
            EXIT_TIMEOUT,
            "第 1 个位被占：不拿第 2 个位"
        );
        drop(held);
        assert_eq!(w.run(p.clone(), quick()), 0);
        assert_eq!(w.local.runs.lock().unwrap()[0].1, 1);
        assert!(w.err.text().contains("写盘"), "{}", w.err.text());
        // 没过预算 ⇒ 第 1 个位被占也拿第 2 个
        *w.written.lock().unwrap() = Some(GIB / 2);
        let _held = w.state().try_slot("l", 1).unwrap().unwrap();
        assert_eq!(w.run(p, quick()), 0);
        assert_eq!(w.local.runs.lock().unwrap()[1].1, 2);
    }

    /// 排着跑一趟、一直看号上的「在等什么」，看到 `enough` 认的那一句、再看一会儿（[`LINGER`]，只当下限：
    /// 「这一趟只连那台一次」这类要几圈的判据多看几圈）就当调用方走了（`gone` ⇒ 撤回、退 [`EXIT_CALLER_GONE`]）；
    /// 返回（退出码, 见过的全部 wait）。不靠墙钟上限：排队上限只当防挂死（60 秒），机器忙时调度一圈走得再慢，
    /// 号上那一句一直写着、总看得到。自己到点退的那一圈号上写着的那一句也算（收尾行的「在等待：」照它写）。
    fn run_watching_waits(
        w: &World,
        plan: Plan,
        enough: impl Fn(&[String]) -> bool,
    ) -> (i32, Vec<String>) {
        const LINGER: Duration = Duration::from_millis(200);
        let before = w.err.text().len();
        let mut seen = Vec::new();
        let mut since: Option<Instant> = None;
        let code = std::thread::scope(|s| {
            let h = s.spawn(|| w.run(waits(plan, "60"), quick()));
            while !h.is_finished() {
                for t in w.state().tickets() {
                    if let Some(x) = t.wait {
                        if !seen.contains(&x) {
                            seen.push(x);
                        }
                    }
                }
                if enough(&seen) && since.get_or_insert_with(Instant::now).elapsed() >= LINGER {
                    w.gone.store(1, std::sync::atomic::Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            h.join().unwrap()
        });
        w.gone.store(0, std::sync::atomic::Ordering::SeqCst);
        let said = w.err.text()[before..].to_string();
        for x in said
            .lines()
            .filter_map(|l| l.split_once("；在等待：").map(|(_, x)| x.to_string()))
        {
            if !seen.contains(&x) {
                seen.push(x);
            }
        }
        (code, seen)
    }

    fn opened(w: &World, host: &str) -> usize {
        w.conn
            .opened
            .lock()
            .unwrap()
            .iter()
            .filter(|h| *h == host)
            .count()
    }

    /// 状态目录里记对账结果的那一处写不进去（`caps/<台>` 是一份文件）：照实报、号上写原因，这一趟不再每圈连那台。
    #[test]
    fn unwritable_caps_rule_the_host_out_for_this_trip_and_say_why() {
        let w = World::new("a 1 ssh:a\n", &[("a", Node::new(&["tmux"]))]);
        let st = w.state();
        std::fs::create_dir_all(&st.dir).unwrap();
        std::fs::write(st.dir.join("caps"), "").unwrap();
        let mut p = w.plan(&["cargo", "test"]);
        p.needs.insert("gui".into());
        let says = |s: &[String]| {
            s.iter()
                .any(|x| x.contains("a：本次作业已排除该机器：") && x.contains("无法记录对账结果"))
        };
        let (code, seen) = run_watching_waits(&w, p, says);
        assert!(says(&seen), "号上的「在等什么」写出原因：{seen:?}");
        assert_eq!(code, EXIT_CALLER_GONE, "{}", w.err.text());
        assert_eq!(opened(&w, "a"), 1, "这一趟只连那台一次：{}", w.err.text());
        assert!(
            w.err.text().contains("无法记录对账结果"),
            "途中照实说：{}",
            w.err.text()
        );
        assert!(w.log().contains("无法记录对账结果"), "{}", w.log());
    }

    /// 冷却记不下（`cool` 是一份文件）：连接不成的那台这一趟只连一次，照实说。
    #[test]
    fn unwritable_cool_rules_the_host_out_for_this_trip() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let st = w.state();
        std::fs::create_dir_all(&st.dir).unwrap();
        std::fs::write(st.dir.join("cool"), "").unwrap();
        let says = |s: &[String]| s.iter().any(|x| x.contains("无法记录冷却"));
        let (code, seen) = run_watching_waits(&w, w.plan(&["cargo", "test"]), says);
        assert!(says(&seen), "{seen:?}");
        assert_eq!(code, EXIT_CALLER_GONE, "{}", w.err.text());
        assert_eq!(opened(&w, "a"), 1, "这一趟只连那台一次：{}", w.err.text());
        assert!(w.err.text().contains("无法记录冷却"), "{}", w.err.text());
    }

    /// 同一项目两棵树声明不同、先后在同一台对过账 ⇒ 两份各自的记录都还作数（后对的不盖掉先对的）。
    #[test]
    fn each_declaration_keeps_its_own_caps_record() {
        let w = World::new("a 1 ssh:a\n", &[]);
        w.sh_node("a", "ra");
        let d1 = "[one]\nprobe = echo one\ncap onecap = ^one\n";
        let d2 = "[two]\nprobe = echo two\ncap twocap = ^two\n";
        let p1 = w.decl_plan(d1, &["onecap"]);
        assert_eq!(w.run(p1.clone(), quick()), 0, "{}", w.err.text());
        // 同一项目的另一棵树，声明不同
        let t2 = w.root().join("tree2");
        std::fs::create_dir_all(&t2).unwrap();
        std::fs::write(t2.join("tools"), d2).unwrap();
        let mut p2 = plan_in(&t2, &["cargo", "test"]);
        p2.project
            .as_mut()
            .unwrap()
            .keys
            .insert("tools".into(), "tools".into());
        p2.needs = ["twocap".to_string()].into();
        assert_eq!(w.run(p2.clone(), quick()), 0, "{}", w.err.text());
        let (k1, k2) = w.with_sched(|s| {
            let h = s.cfg.hosts.hosts[0].clone();
            (
                s.known_caps(&h, &p1, &environ::parse(d1).unwrap()),
                s.known_caps(&h, &p2, &environ::parse(d2).unwrap()),
            )
        });
        assert!(
            k1.is_some_and(|c| c.caps.contains("onecap")),
            "先对的那份还作数"
        );
        assert!(k2.is_some_and(|c| c.caps.contains("twocap")));
    }

    /// 作业那一趟只补装报这一趟要的能力的项（与不报能力的项）；要别的能力的下一趟照派那台、把它装上。
    #[test]
    fn a_trip_installs_only_the_items_it_needs() {
        // 本机排在前面、带 fallback：先没装的项报的能力不算「已知缺」，要它的趟不落本机
        let w = World::new("l 1 local fallback=15\na 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let decl = "[jia]\nsetup = echo jia >> ../../tries\nprobe = echo jia\ncap jiacap = ^jia\n\
                    [yi]\nsetup = echo yi >> ../../tries\nprobe = echo yi\ncap yicap = ^yi\n\
                    [bing]\nsetup = echo bing >> ../../tries\n";
        let tried = || std::fs::read_to_string(ra.join("tries")).unwrap_or_default();
        assert_eq!(
            w.run(w.decl_plan(decl, &["jiacap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        let t = tried();
        assert!(t.contains("jia") && t.contains("bing"), "{t}");
        assert!(!t.contains("yi"), "这一趟不要 yicap，不装 yi：{t}");
        assert_eq!(
            w.run(w.decl_plan(decl, &["yicap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(tried().contains("yi"), "{}", tried());
        assert_eq!(w.conn.job_hosts(), ["a", "a"]);
        assert_eq!(w.local.runs.lock().unwrap().len(), 0, "没落本机");
    }

    /// 一项的探针用得着这一趟先没装的另一项：补完还缺这一趟要的 ⇒ 先没装的也补上再对一遍，照派那台。
    #[test]
    fn a_probe_that_needs_a_skipped_item_gets_it_installed() {
        let w = World::new("a 1 ssh:a\n", &[]);
        w.sh_node("a", "ra");
        let decl = "[jia]\nsetup = touch ../../jia-here\nprobe = echo jia\ncap jiacap = ^jia\n\
                    [yi]\nprobe = test -f ../jia-here && echo yi\ncap yicap = ^yi\n";
        assert_eq!(
            w.run(waits(w.decl_plan(decl, &["yicap"]), "2"), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert_eq!(w.conn.job_hosts(), ["a"]);
    }

    /// 声明 `only` 不成立的那台不装那一项、不报它的能力，`--env` 列跳过；成立的照装。
    #[test]
    fn only_keeps_an_item_off_hosts_where_it_does_not_hold() {
        let w = World::new("a 1 ssh:a\n", &[]);
        let ra = w.sh_node("a", "ra");
        let decl = "[no]\nonly = false\nsetup = echo no >> ../../tries\nprobe = echo no\ncap nocap = ^no\n\
                    [yes]\nonly = true\nsetup = echo yes >> ../../tries\nprobe = echo yes\ncap yescap = ^yes\n";
        let tried = || std::fs::read_to_string(ra.join("tries")).unwrap_or_default();
        assert_eq!(
            w.run(w.decl_plan(decl, &["yescap"]), quick()),
            0,
            "{}",
            w.err.text()
        );
        assert!(tried().contains("yes"), "{}", tried());
        assert!(!tried().contains("no"), "only 不成立的不试装：{}", tried());
        assert_eq!(
            w.env_report(&w.decl_plan(decl, &[])),
            0,
            "跳过的不算装不上：{}",
            w.out.text()
        );
        assert!(
            w.out.text().contains("跳过（声明 only 不成立）"),
            "{}",
            w.out.text()
        );
        assert!(!tried().contains("no"), "{}", tried());
        assert_ne!(w.run(waits(w.decl_plan(decl, &["nocap"]), "1"), quick()), 0);
        assert_eq!(w.conn.job_hosts(), ["a"], "要 nocap 的不派那台");
    }

    /// 能出本机的号落本机之前看本机有没有这一趟要的能力：远端已知缺、本机探针合不上 ⇒ 退 2、本机不起；合得上 ⇒ 本机跑。
    #[test]
    fn fallback_skips_local_without_the_needed_caps() {
        for (probe, code, runs) in [("echo nope", 2, 0), ("echo yes", 0, 1)] {
            let w = World::new(
                "a 1 ssh:a\nl 1 local fallback=15\n",
                &[("a", Node::new(&[]))],
            );
            let decl = format!("[x]\nprobe = {probe}\ncap xc = ^yes\n");
            w.state()
                .set_env_caps(
                    "a",
                    "alpha",
                    &EnvCaps {
                        decl: environ::parse(&decl).unwrap().digest,
                        ..Default::default()
                    },
                )
                .unwrap();
            let p = w.decl_plan(&decl, &["xc"]);
            // 判的是不等 fallback 那 15 分钟：排队上限只防挂死，不判几秒内跑完
            assert_eq!(
                w.run(waits(p, "60"), quick()),
                code,
                "{probe}：{}",
                w.err.text()
            );
            assert_eq!(w.local.runs.lock().unwrap().len(), runs, "{probe}");
            if code == 2 {
                assert!(
                    w.err.text().contains("没有一台机器具备"),
                    "{}",
                    w.err.text()
                );
            }
        }
    }

    #[test]
    fn feed_limit_grows_with_the_size() {
        let t = TempDir::new("feed-limit");
        let small = t.path().join("small.tar.gz");
        let big = t.path().join("big.tar.gz");
        std::fs::write(&small, vec![0u8; 1 << 20]).unwrap();
        std::fs::File::create(&big)
            .unwrap()
            .set_len(64 << 20)
            .unwrap();
        let a = |url: String| environ::Archive {
            url,
            sha256: String::new(),
            strip: 0,
        };
        let base = Duration::from_secs(60);
        let f = |u: String| feed_limit(base, &[a(u)]);
        assert_eq!(f(format!("file://{}", small.display())), base);
        assert_eq!(
            f(format!("file://{}", big.display())),
            Duration::from_secs(1024)
        );
        assert_eq!(f("https://x/y.tar.gz".into()), base);
        assert_eq!(
            f(format!("file://{}", t.path().join("nope").display())),
            base
        );
    }
}
