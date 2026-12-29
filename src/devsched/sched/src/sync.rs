//! 送源码：照 `devsched-policy` 的送出清单，rsync `--files-from` 送到那台的 `<根>/projects/<项目>/<树名>`。
//! 按内容比、不带 mtime（`-lpD -c`）；不另给 rsync 排除参数。
//! 删远端多出来的：上一趟送过、这一趟清单里没有的（本机删了的），一并写进清单、`--delete-missing-args` 让对面删；
//! 远端自己生成的（产物目录这类，本来就不在清单里）不碰。
//! 增量送（项目配置 `incremental = <N>`）：本机记每份送过时的样子（`sent/<摘要>.inc`），只把变了的放进清单；
//! 每 N 趟 · 每天 · 那台的根换过照全量，远端树没了当场改送全量。

use crate::config::{Host, Way};
use crate::dispatch::{SyncError, Syncer};
use crate::plan::Plan;
use crate::queue::State;
use crate::rewrite::Rewriter;
use devsched_policy::{send_list, ExcludeList};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 这一趟派不派得了这台（申请 `own` 的只派可信机器；项目没写 `pull` · `pulldirs` 的 own 由计划定成只本机）。
pub fn may_send(host: &Host, plan: &Plan) -> bool {
    may_send_as(host, plan.project.as_ref(), plan.own)
}

/// 一个号（只知它的项目与申请带不带 `own`）派不派得了这台：挑台照它（[`may_send`]），排着的别的号挡不挡这台也照它。
pub fn may_send_as(host: &Host, project: Option<&crate::config::Project>, own: bool) -> bool {
    // 项目配置 `hosts`：写了 ⇒ 只派这几台远端
    let listed = project.map(|p| p.list("hosts")).unwrap_or_default();
    (listed.is_empty() || listed.contains(&host.name))
        && devsched_policy::may_dispatch(host.trust(), own)
}

/// rsync 经的那条 ssh（`-e` 的值，rsync 自己按空白拆）。
pub fn rsync_ssh() -> String {
    format!("ssh {}", crate::dispatch::SSH_OPTS.join(" "))
}

/// 一份要送的目录。
#[derive(Debug, Clone, PartialEq)]
pub struct Send {
    pub src: PathBuf,
    /// 那台上的目录
    pub dest: String,
    /// 只读附带（data）
    pub read_only: bool,
}

/// 送过的清单 · 增量记录（`sent/<键>` · `sent/<键>.inc`）的键：台 · 本机目录 · 那台的目的目录的摘要
///（同一份本机目录送去两处——Y 的树 · X 的兄弟仓——各记各的）。
fn sent_key(host: &str, s: &Send) -> String {
    devsched_wire::digest(format!("{host}\0{}\0{}", s.src.display(), s.dest).as_bytes())
}

/// 这一趟要送哪几份：树根 ＋ `siblings` ＋ `data`。
pub fn sends(plan: &Plan, rw: &Rewriter) -> Vec<Send> {
    let mut v = vec![Send {
        src: plan.root.clone(),
        dest: rw.remote_tree(plan),
        read_only: false,
    }];
    if let Some(p) = &plan.project {
        for d in p.list("siblings") {
            v.push(Send {
                dest: rw.out(&d),
                src: PathBuf::from(d),
                read_only: false,
            });
        }
        for d in p.list("data") {
            v.push(Send {
                dest: rw.out(&d),
                src: PathBuf::from(d),
                read_only: true,
            });
        }
    }
    v
}

/// 送源码那两条 `--rsync-path` 末了 exec 远端 rsync 的那一截：那台的 rsync 认 `--insecure-links` 就带上，不认照旧。
/// rsync 3.5 起接收端不带它就不跟指到目的目录外的目录链接（`--keep-dirlinks` 也不跟），产物目录放内存盘的那台
///（节点建的链接指到树外）送进产物目录的那几份就不成；它只认接收端自己命令行上的，客户端带了不传过去。
/// 放开这一条不放进外人：根已过查根那道检查（只本账号 · root 的、0700）。
const EXEC_RSYNC: &str =
    "L=;rsync --help 2>/dev/null|grep -q -e --insecure-links&&L=--insecure-links;exec rsync $L \"$@\"";

/// `--rsync-path` 那一项：先在那台过查根那道检查（`devsched_wire::guard`，根 `base`），过了由远端 shell 建目的目录
/// （远端 rsync 3.1 没有 --mkpath）再 exec rsync（[`EXEC_RSYNC`]）。送源码与送工具共用。
pub fn rsync_path_mkdir(base: &str, own: bool, dest: &str) -> String {
    use devsched_wire::guard::{q, wrap};
    format!(
        "--rsync-path={}",
        wrap(
            true,
            own,
            base,
            &format!(
                "sh -c {} {}",
                q(&format!("mkdir -p \"$0\"||exit;{EXEC_RSYNC}")),
                q(dest)
            )
        )
    )
}

/// rsync 的命令数组（`base` 是那台的根，`own` 那台是 `trust=own`；`list` 是清单文件：NUL 分隔的相对路径；`ssh` 是 `-e` 的值）。
pub fn rsync_argv(
    dest_host: &str,
    base: &str,
    own: bool,
    s: &Send,
    list: &Path,
    ssh: &str,
) -> Vec<String> {
    // --keep-dirlinks：那台树里指向目录的链接（产物目录放内存盘的那种）照旧当目录往里写，不换成真目录
    let mut v: Vec<String> = [
        "rsync",
        "-lpD",
        "-c",
        "--keep-dirlinks",
        "--delete-missing-args",
        "--from0",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let dest = s.dest.trim_end_matches('/');
    v.push(rsync_path_mkdir(base, own, dest));
    v.push(format!("--timeout={RSYNC_IO_TIMEOUT}"));
    if s.read_only {
        v.push("--chmod=Fa-w".into());
    }
    v.push(format!("--files-from={}", list.display()));
    v.push("-e".into());
    v.push(ssh.to_string());
    v.push(format!("{}/", s.src.display()));
    v.push(format!("{dest_host}:{dest}/"));
    v
}

/// 增量送那一条：参数照 [`rsync_argv`]，只把 `--rsync-path` 换成先看 `probe`（相对 `s.dest`、记着送过的一份）还在不在，
/// 不在 ⇒ 不起远端 rsync 就退（远端树被收了），本机那条 rsync 照那台那边的码退。
#[allow(clippy::too_many_arguments)]
pub fn rsync_argv_probe(
    dest_host: &str,
    base: &str,
    own: bool,
    s: &Send,
    list: &Path,
    ssh: &str,
    probe: &str,
) -> Vec<String> {
    let mut v = rsync_argv(dest_host, base, own, s, list, ssh);
    let path = rsync_path_probe(base, own, s.dest.trim_end_matches('/'), probe);
    for a in v.iter_mut() {
        if a.starts_with("--rsync-path=") {
            *a = path.clone();
        }
    }
    v
}

/// 增量那一条的 `--rsync-path`：过查根那道检查，再看 `<目的目录>/<probe>` 在不在，在才 exec rsync（[`EXEC_RSYNC`]）。
pub fn rsync_path_probe(base: &str, own: bool, dest: &str, probe: &str) -> String {
    use devsched_wire::guard::{q, wrap};
    format!(
        "--rsync-path={}",
        wrap(
            true,
            own,
            base,
            &format!(
                "sh -c {} {} {}",
                q(&format!("[ -e \"$0/$1\" ]||exit 97;shift;{EXEC_RSYNC}")),
                q(dest),
                q(probe)
            )
        )
    )
}

/// 增量送的开关（项目配置 `incremental = <N>`）：N ≥ 2 ⇒ 增量，每 N 趟至少一趟全量；不写 · 0 · 1 · 写错 ⇒ 关（每趟全量）。
pub fn incremental_every(plan: &Plan) -> Option<u32> {
    plan.project
        .as_ref()?
        .get("incremental")
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n >= 2)
}

/// 离上回全量多久之内还许增量。
pub const FULL_AT_LEAST: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// 一份文件送之前量的样子：四项都一样 ⇒ 当没改过。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    mtime: i128,
    ctime: i128,
    ino: u64,
}

fn stamp_of(p: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(p).ok()?;
    let ns = |s: i64, n: i64| s as i128 * 1_000_000_000 + n as i128;
    Some(Stamp {
        size: m.size(),
        mtime: ns(m.mtime(), m.mtime_nsec()),
        ctime: ns(m.ctime(), m.ctime_nsec()),
        ino: m.ino(),
    })
}

/// 增量送的记录（`sent/<摘要>.inc`）：那台的根 · 上回全量之后增量了几趟 · 上回全量的 unix 秒 · 每份送过的样子。
#[derive(Debug, Clone, Default, PartialEq)]
struct Inc {
    base: String,
    root_id: String,
    since_full: u32,
    full_at: u64,
    files: BTreeMap<PathBuf, Stamp>,
}

const INC_V: &[u8] = b"v1";

fn read_inc(p: &Path) -> Option<Inc> {
    fn num<T: std::str::FromStr>(x: Option<&[u8]>) -> Option<T> {
        std::str::from_utf8(x?).ok()?.parse().ok()
    }
    let b = std::fs::read(p).ok()?;
    let mut it = b.split(|c| *c == 0);
    if it.next()? != INC_V {
        return None;
    }
    let text = |x: &[u8]| std::str::from_utf8(x).ok().map(String::from);
    let mut inc = Inc {
        base: text(it.next()?)?,
        root_id: text(it.next()?)?,
        since_full: num(it.next())?,
        full_at: num(it.next())?,
        files: BTreeMap::new(),
    };
    while let Some(path) = it.next() {
        if path.is_empty() {
            break;
        }
        let st = Stamp {
            size: num(it.next())?,
            mtime: num(it.next())?,
            ctime: num(it.next())?,
            ino: num(it.next())?,
        };
        inc.files
            .insert(PathBuf::from(std::ffi::OsStr::from_bytes(path)), st);
    }
    Some(inc)
}

fn write_inc(p: &Path, inc: &Inc) -> io::Result<()> {
    let mut b = Vec::new();
    let mut put = |x: &[u8]| {
        b.extend_from_slice(x);
        b.push(0);
    };
    put(INC_V);
    put(inc.base.as_bytes());
    put(inc.root_id.as_bytes());
    put(inc.since_full.to_string().as_bytes());
    put(inc.full_at.to_string().as_bytes());
    for (f, s) in &inc.files {
        put(f.as_os_str().as_bytes());
        for n in [
            s.size.to_string(),
            s.mtime.to_string(),
            s.ctime.to_string(),
            s.ino.to_string(),
        ] {
            put(n.as_bytes());
        }
    }
    let tmp = p.with_extension(format!("inc.{}", std::process::id()));
    std::fs::write(&tmp, b)?;
    std::fs::rename(&tmp, p)
}

/// 拿来看远端树还在不在的那一份：名字只含字母数字与 `._-/`，不以 `-` 起头。
fn probe_name_ok(p: &Path) -> bool {
    let s = p.as_os_str().as_bytes();
    !s.is_empty()
        && s[0] != b'-'
        && s.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"._-/".contains(c))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 拉回一项的 rsync：`<台>:<远端树>/./<项>` ⇒ `<暂存>/<项>`（`-R` 只保留 `/./` 之后那一截）。
/// 按内容比、不带 mtime；那台没有那一项 ⇒ 不拉、不算错。
pub fn pull_argv(dest: &str, tree: &str, item: &str, stage: &Path, ssh: &str) -> Vec<String> {
    vec![
        "rsync".into(),
        "-rlpD".into(),
        "-c".into(),
        "-R".into(),
        "--ignore-missing-args".into(),
        format!("--timeout={RSYNC_IO_TIMEOUT}"),
        "-e".into(),
        ssh.to_string(),
        format!("{dest}:{}/./{item}", tree.trim_end_matches('/')),
        format!("{}/", stage.display()),
    ]
}

/// 起一条命令数组（不经 shell）：返回退出码。测试里换成记下命令的假的。
pub trait Runner {
    fn run(&self, argv: &[String]) -> io::Result<i32>;
    /// 同 `run`，整趟时限换成 `wall`。
    fn run_within(&self, argv: &[String], _wall: std::time::Duration) -> io::Result<i32> {
        self.run(argv)
    }
    /// 起一条命令、收它的标准输出（列远端树用）：返回（退出码, 标准输出）。默认起不了。
    fn output(&self, _argv: &[String]) -> io::Result<(i32, Vec<u8>)> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "这种启动方式不收集输出",
        ))
    }
    /// 去那台的 ssh（一串词：rsync `-e` 原样用，起那一下 ssh 按空白拆）。
    /// 测试里换成在本机起对面那条命令的。
    fn ssh(&self) -> String {
        rsync_ssh()
    }
}

/// rsync 多久没收发一个字节就自己退（`--timeout`，秒）。
pub const RSYNC_IO_TIMEOUT: u32 = 60;
/// 送一份目录整趟最多多久：超了停掉、算那台的（冷那台）。
pub const RSYNC_WALL: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// 列一回远端树最多多久。
pub const LIST_WALL: std::time::Duration = std::time::Duration::from_secs(60);

/// 真起：超过 `wall` 还没退 ⇒ 杀掉、收掉，报 `TimedOut`。
pub struct RealRunner {
    pub wall: std::time::Duration,
}

impl Default for RealRunner {
    fn default() -> Self {
        RealRunner { wall: RSYNC_WALL }
    }
}

impl Runner for RealRunner {
    fn run(&self, argv: &[String]) -> io::Result<i32> {
        self.run_within(argv, self.wall)
    }

    fn output(&self, argv: &[String]) -> io::Result<(i32, Vec<u8>)> {
        use std::io::Read;
        let (p, a) = argv
            .split_first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "空命令"))?;
        let mut child = Command::new(p)
            .args(a)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let mut out = child.stdout.take().expect("piped");
        let reader = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = out.read_to_end(&mut b);
            b
        });
        let code = self.wait_within(&mut child, p, LIST_WALL)?;
        Ok((code, reader.join().unwrap_or_default()))
    }

    fn run_within(&self, argv: &[String], wall: std::time::Duration) -> io::Result<i32> {
        let (p, a) = argv
            .split_first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "空命令"))?;
        let mut child = Command::new(p).args(a).spawn()?;
        self.wait_within(&mut child, p, wall)
    }
}

impl RealRunner {
    /// 等它退；超过 `wall` 杀掉、收掉，报 `TimedOut`。
    fn wait_within(
        &self,
        child: &mut std::process::Child,
        p: &str,
        wall: std::time::Duration,
    ) -> io::Result<i32> {
        let t0 = std::time::Instant::now();
        loop {
            if let Some(s) = child.try_wait()? {
                return Ok(s.code().unwrap_or(128));
            }
            if t0.elapsed() >= wall {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("{} 超过 {} 秒未运行完", p, wall.as_secs()),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

/// 照清单送。
pub struct RsyncSync<'a> {
    pub state: State,
    pub runner: &'a dyn Runner,
}

fn read_list(p: &Path) -> BTreeSet<PathBuf> {
    match std::fs::read(p) {
        Ok(b) => b
            .split(|c| *c == 0)
            .filter(|x| !x.is_empty())
            .map(|x| PathBuf::from(std::ffi::OsStr::from_bytes(x)))
            .collect(),
        Err(_) => BTreeSet::new(),
    }
}

fn write_list(p: &Path, items: &[PathBuf]) -> io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut b = Vec::new();
    for i in items {
        b.extend_from_slice(i.as_os_str().as_bytes());
        b.push(0);
    }
    std::fs::write(p, b)
}

impl RsyncSync<'_> {
    /// 照 `items` 起一条（`probe` 有 ⇒ 增量那一条，先看远端树还在不在），回 rsync 的原样结果（清单写不了 ⇒ 本机这边）。
    #[allow(clippy::too_many_arguments)]
    fn send_items(
        &self,
        dest_host: &str,
        base: &str,
        own: bool,
        s: &Send,
        key: &str,
        items: &[PathBuf],
        probe: Option<&str>,
    ) -> Result<io::Result<i32>, SyncError> {
        let list = self
            .state
            .dir
            .join("sent")
            .join(format!("{key}.{}.list", std::process::id()));
        write_list(&list, items).map_err(|e| SyncError::Local(format!("无法写入清单：{e}")))?;
        let ssh = self.runner.ssh();
        let argv = match probe {
            Some(p) => rsync_argv_probe(dest_host, base, own, s, &list, &ssh, p),
            None => rsync_argv(dest_host, base, own, s, &list, &ssh),
        };
        let r = self.runner.run(&argv);
        let _ = std::fs::remove_file(&list);
        Ok(r)
    }

    /// 在那台删掉 `items`（相对 `s.dest`）：源换成一个空目录、清单列它们，参数照送源码那一条（带 `--delete-missing-args`）。
    fn delete_there(
        &self,
        dest_host: &str,
        base: &str,
        own: bool,
        s: &Send,
        key: &str,
        items: &[PathBuf],
    ) -> Result<(), SyncError> {
        let empty = self
            .state
            .dir
            .join("sent")
            .join(format!("{key}.{}.del.empty", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty)
            .map_err(|e| SyncError::Local(format!("无法创建删除用的空目录：{e}")))?;
        let none = Send {
            src: empty.clone(),
            dest: s.dest.clone(),
            read_only: s.read_only,
        };
        let r = self.send_items(dest_host, base, own, &none, key, items, None);
        let _ = std::fs::remove_dir(&empty);
        rsync_outcome(r?)
    }
}

impl Syncer for RsyncSync<'_> {
    fn needs(&self) -> Option<&'static str> {
        Some(crate::environ::RSYNC_CAP)
    }

    /// 点名的几处一项一条 rsync 拉进暂存（`-R` 照树根的相对布局落；那台没有的那一项不拉、不算错）。
    fn pull(&self, host: &Host, plan: &Plan, rw: &Rewriter, stage: &Path) -> Result<(), SyncError> {
        let Way::Ssh(dest) = &host.way else {
            return Err(SyncError::Local("本机那一行不拉回".into()));
        };
        let Some(p) = &plan.project else {
            return Ok(());
        };
        let tree = rw.remote_tree(plan);
        for item in p
            .list("pull")
            .into_iter()
            .chain(p.list("pulldirs"))
            .filter(|i| devsched_policy::pull_item_ok(Path::new(i)))
        {
            let argv = pull_argv(dest, &tree, &item, stage, &self.runner.ssh());
            rsync_outcome(self.runner.run(&argv))?;
        }
        Ok(())
    }

    /// 一下 ssh 列 `<根>/projects/<项目>/<名>` 这两层的目录（零散文件不算；目录不在 ⇒ 空），按项目分；
    /// 读不了的一个项目目录跳过（find 的错误不看），不挡整台的删树。
    fn trees(
        &self,
        host: &Host,
        projects_dir: &str,
    ) -> Result<BTreeMap<String, Vec<String>>, String> {
        let Way::Ssh(dest) = &host.way else {
            return Err("本机那一行不列".into());
        };
        let mut v: Vec<String> = self
            .runner
            .ssh()
            .split_whitespace()
            .map(String::from)
            .collect();
        v.push(dest.clone());
        v.push(format!(
            "if cd {} 2>/dev/null; then find . -mindepth 2 -maxdepth 2 -type d 2>/dev/null; fi; true",
            devsched_wire::guard::q(projects_dir)
        ));
        match self.runner.output(&v) {
            Ok((0, out)) => {
                let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
                for l in String::from_utf8_lossy(&out).lines() {
                    if let Some((p, n)) = l.strip_prefix("./").and_then(|l| l.split_once('/')) {
                        if !p.is_empty() && !n.is_empty() && !n.contains('/') {
                            by.entry(p.to_string()).or_default().push(n.to_string());
                        }
                    }
                }
                Ok(by)
            }
            Ok((c, _)) => Err(format!("ssh 退 {c}")),
            Err(e) => Err(e.to_string()),
        }
    }

    fn sync(&self, host: &Host, plan: &Plan, rw: &Rewriter) -> Result<(), SyncError> {
        let Way::Ssh(dest_host) = &host.way else {
            return Err(SyncError::Local("本机那一行不传输源码".into()));
        };
        let base = host.base().map_err(SyncError::Local)?;
        let ex = ExcludeList::parse(
            plan.project
                .as_ref()
                .map(|p| p.get("exclude"))
                .unwrap_or(""),
        );
        for s in sends(plan, rw) {
            let now = send_list(&s.src, &ex)
                .map_err(|e| SyncError::Local(format!("无法遍历 {}：{e}", s.src.display())))?;
            let key = sent_key(&host.name, &s);
            let sent = self.state.dir.join("sent").join(&key);
            // 旧键（台 ＋ 源目录）：新键的送过的清单还没有 ⇒ 照它读一回，送成了删掉；旧键的 `.inc` 不读、删掉。下一版（5.3.0）删这一路
            let old_key =
                devsched_wire::digest(format!("{}\0{}", host.name, s.src.display()).as_bytes());
            let old_sent = self.state.dir.join("sent").join(&old_key);
            let _ =
                std::fs::remove_file(self.state.dir.join("sent").join(format!("{old_key}.inc")));
            let migrating = !sent.exists() && old_sent.exists();
            let prev = read_list(if migrating { &old_sent } else { &sent });
            let cur: BTreeSet<PathBuf> = now.iter().cloned().collect();
            // 上一趟送过、这一趟不在清单里的分两样：本机已经没了的列进这一条（rsync 照 --delete-missing-args 在那边删掉）；
            // 本机还在、只是这一趟排除了的（事后补进排除的凭据）不列（列了就会照样送过去），送完另起一条从空目录删
            let (gone, hidden): (Vec<PathBuf>, Vec<PathBuf>) = prev
                .difference(&cur)
                .cloned()
                .partition(|p| std::fs::symlink_metadata(s.src.join(p)).is_err());
            // 增量送：送之前量每份的样子；记录对得上（开着 · 根没换 · 没到全量那一趟）⇒ 只送变了的
            let incp = self.state.dir.join("sent").join(format!("{key}.inc"));
            let every = incremental_every(plan);
            let root = self.state.root_record(&host.name);
            let stamps: BTreeMap<PathBuf, Stamp> = match (every, &root) {
                (Some(_), Some(_)) => now
                    .iter()
                    .filter_map(|p| Some((p.clone(), stamp_of(&s.src.join(p))?)))
                    .collect(),
                _ => BTreeMap::new(),
            };
            let at = unix_now();
            let old = match (every, &root) {
                (Some(n), Some((b, id, _))) => read_inc(&incp).filter(|o| {
                    o.base == *b
                        && o.root_id == *id
                        && o.since_full + 1 < n
                        && at >= o.full_at
                        && at - o.full_at < FULL_AT_LEAST.as_secs()
                }),
                _ => None,
            };
            let inc = old.as_ref().and_then(|o| {
                let same = |p: &PathBuf| o.files.get(p).is_some_and(|w| Some(w) == stamps.get(p));
                let probe = now
                    .iter()
                    .find(|p| {
                        same(p)
                            && probe_name_ok(p)
                            && std::fs::symlink_metadata(s.src.join(p)).is_ok_and(|m| m.is_file())
                    })?
                    .to_string_lossy()
                    .into_owned();
                let changed: Vec<PathBuf> = now.iter().filter(|p| !same(p)).cloned().collect();
                Some((changed, probe))
            });
            // 记录先作废、全部送成了才写新的：半路没成（连改送的全量也没成）⇒ 下一趟照全量，不在半截树上增量送
            let _ = std::fs::remove_file(&incp);
            let mut full = true;
            if let Some((mut items, probe)) = inc {
                items.extend(gone.iter().cloned());
                let r =
                    self.send_items(dest_host, base, host.own(), &s, &key, &items, Some(&probe))?;
                // 撞满整趟时限（那台慢）照那台那边报，不再耗一条全量
                let slow = matches!(&r, Err(e) if e.kind() == io::ErrorKind::TimedOut);
                match rsync_outcome(r) {
                    Ok(()) => full = false,
                    // 那台那边（远端树没了 · 连接断开）⇒ 这一趟当场照全量再送一回
                    Err(SyncError::Remote(_)) if !slow => {}
                    Err(e) => return Err(e),
                }
            }
            if full {
                let mut items = now.clone();
                items.extend(gone);
                rsync_outcome(self.send_items(
                    dest_host,
                    base,
                    host.own(),
                    &s,
                    &key,
                    &items,
                    None,
                )?)?;
            }
            if let (Some(_), Some((b, id, _))) = (every, &root) {
                let rec = Inc {
                    base: b.clone(),
                    root_id: id.clone(),
                    since_full: match (&old, full) {
                        (Some(o), false) => o.since_full + 1,
                        _ => 0,
                    },
                    full_at: match (&old, full) {
                        (Some(o), false) => o.full_at,
                        _ => at,
                    },
                    files: stamps,
                };
                write_inc(&incp, &rec)
                    .map_err(|e| SyncError::Local(format!("无法写入增量记录：{e}")))?;
            }
            // 排除了的那几份删成了才出送过的清单，没成留在清单里、下一趟再删
            let got = if hidden.is_empty() {
                Ok(())
            } else {
                self.delete_there(dest_host, base, host.own(), &s, &key, &hidden)
            };
            let mut record = now;
            if got.is_err() {
                record.extend(hidden);
            }
            write_list(&sent, &record)
                .map_err(|e| SyncError::Local(format!("无法写入已传输清单：{e}")))?;
            if migrating {
                let _ = std::fs::remove_file(&old_sent);
            }
            got?;
        }
        Ok(())
    }
}

/// 一条 rsync 的结果归哪边（送与拉同一份）：0 · 24（有文件半路没了）算成；1 · 4 是本机这边的参数、起不来也算本机；
/// 超时与别的码算那台的。
pub(crate) fn rsync_outcome(r: io::Result<i32>) -> Result<(), SyncError> {
    match r {
        Ok(0) | Ok(24) => Ok(()),
        Ok(c @ (1 | 4)) => Err(SyncError::Local(format!("rsync 退 {c}（本机侧的参数）"))),
        Ok(c) => Err(SyncError::Remote(format!("rsync 退 {c}"))),
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            Err(SyncError::Remote(format!("rsync {e}")))
        }
        Err(e) => Err(SyncError::Local(format!("无法启动 rsync：{e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{HostTable, Project};
    use crate::testkit::{plan_in, TempDir};
    use std::sync::Mutex;

    /// 记下命令数组与当时清单文件的内容。
    #[derive(Default)]
    struct Rec {
        calls: Mutex<Vec<(Vec<String>, Vec<PathBuf>)>>,
        code: i32,
    }

    impl Runner for Rec {
        fn run(&self, argv: &[String]) -> io::Result<i32> {
            let list = argv
                .iter()
                .find_map(|a| a.strip_prefix("--files-from="))
                .unwrap();
            let items: Vec<PathBuf> = read_list(Path::new(list)).into_iter().collect();
            self.calls.lock().unwrap().push((argv.to_vec(), items));
            Ok(self.code)
        }
    }

    fn setup(t: &TempDir) -> (Plan, crate::config::Host) {
        let root = t.path().join("w1");
        for f in [
            "src/a.rs",
            ".env",
            "api/.env",
            ".planned-build/x",
            "target/o",
            "api/target/p",
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let mut plan = plan_in(&root, &["cargo", "test"]);
        let mut keys = std::collections::BTreeMap::new();
        keys.insert("exclude".to_string(), ".env* target".to_string());
        plan.project = Some(Project {
            name: "alpha".into(),
            keys,
        });
        (
            plan,
            HostTable::parse("a 1 ssh:a-dest base=/srv/ds\n")
                .hosts
                .remove(0),
        )
    }

    /// 只记命令数组、按设定退。
    struct Calls(Mutex<Vec<Vec<String>>>, i32);
    impl Runner for Calls {
        fn run(&self, argv: &[String]) -> io::Result<i32> {
            self.0.lock().unwrap().push(argv.to_vec());
            Ok(self.1)
        }
    }

    #[test]
    fn pull_takes_each_named_item_relative_and_skips_paths_out_of_the_tree() {
        let t = TempDir::new("pull");
        let (mut plan, host) = setup(&t);
        let p = plan.project.as_mut().unwrap();
        p.keys.insert("pull".into(), "golden.txt ../up /abs".into());
        p.keys.insert("pulldirs".into(), "gen".into());
        let rw = Rewriter::new(&plan, "/srv/ds");
        let stage = t.path().join("stage");
        let st = State::new(t.path().join("state"));
        let r = Calls(Mutex::new(Vec::new()), 0);
        let s = RsyncSync {
            state: st.clone(),
            runner: &r,
        };
        s.pull(&host, &plan, &rw, &stage).unwrap();
        let calls = r.0.lock().unwrap().clone();
        let tree = rw.remote_tree(&plan);
        let srcs: Vec<&str> = calls.iter().map(|a| a[a.len() - 2].as_str()).collect();
        assert_eq!(
            srcs,
            [
                format!("a-dest:{tree}/./golden.txt"),
                format!("a-dest:{tree}/./gen")
            ]
        );
        assert!(calls.iter().all(|a| a.contains(&"-R".to_string())
            && a.contains(&"--ignore-missing-args".to_string())
            && a.last() == Some(&format!("{}/", stage.display()))));
        let far = Calls(Mutex::new(Vec::new()), 12);
        let s = RsyncSync {
            state: st,
            runner: &far,
        };
        assert!(matches!(
            s.pull(&host, &plan, &rw, &stage),
            Err(SyncError::Remote(_))
        ));
    }

    #[test]
    fn list_has_no_secrets_and_argv_has_no_exclude() {
        let t = TempDir::new("sync");
        let (plan, host) = setup(&t);
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        let calls = rec.calls.lock().unwrap();
        let (argv, items) = &calls[0];
        assert_eq!(items, &[PathBuf::from("src/a.rs")]);
        assert!(!argv.iter().any(|a| a.contains("exclude")), "{argv:?}");
        assert_eq!(argv[0], "rsync");
        assert!(argv.contains(&"-c".to_string()) && !argv.iter().any(|a| a == "-a" || a == "-t"));
        assert_eq!(
            argv.last().unwrap(),
            &format!("a-dest:/srv/ds/projects/alpha/{}/", plan.tree)
        );
        assert_eq!(argv[argv.len() - 2], format!("{}/", plan.root.display()));
        assert!(
            !argv.iter().any(|a| a == "--mkpath"),
            "远端 rsync 3.1 没有 --mkpath"
        );
        assert!(
            argv.contains(&rsync_path_mkdir(
                "/srv/ds",
                false,
                &format!("/srv/ds/projects/alpha/{}", plan.tree)
            )),
            "目的目录由远端 shell 先建：{argv:?}"
        );
    }

    #[test]
    fn files_gone_locally_are_listed_for_remote_delete() {
        let t = TempDir::new("sync2");
        let (plan, host) = setup(&t);
        std::fs::write(plan.root.join("src/b.rs"), "y").unwrap();
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        std::fs::remove_file(plan.root.join("src/b.rs")).unwrap();
        s.sync(&host, &plan, &rw).unwrap();
        let calls = rec.calls.lock().unwrap();
        assert_eq!(
            calls[1].1,
            [PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")]
        );
        assert!(calls[1].0.contains(&"--delete-missing-args".to_string()));
        drop(calls);
        // 第三趟：已经删过了，不再列
        s.sync(&host, &plan, &rw).unwrap();
        assert_eq!(rec.calls.lock().unwrap()[2].1, [PathBuf::from("src/a.rs")]);
    }

    #[test]
    fn newly_excluded_file_still_here_is_not_sent_again() {
        let t = TempDir::new("sync5");
        let (mut plan, host) = setup(&t);
        std::fs::write(plan.root.join("src/secret.txt"), "s").unwrap();
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        assert!(rec.calls.lock().unwrap()[0]
            .1
            .contains(&PathBuf::from("src/secret.txt")));
        // 项目配置后加一项排除：本机还在的那份不能因为「上一趟送过」又进清单
        if let Some(p) = plan.project.as_mut() {
            p.keys
                .insert("exclude".into(), ".env* target secret.txt".into());
        }
        s.sync(&host, &plan, &rw).unwrap();
        assert_eq!(rec.calls.lock().unwrap()[1].1, [PathBuf::from("src/a.rs")]);
    }

    /// 上一趟送过、后来补进排除的：另起一条 rsync 从空目录列它、带 `--delete-missing-args` 在那台删掉；
    /// 删成了才从送过的清单里去掉，没成这一趟报那台那边没成、清单里留着它。
    #[test]
    fn excluded_later_is_deleted_there() {
        struct Codes(Mutex<Vec<(Vec<String>, Vec<PathBuf>)>>, i32);
        impl Runner for Codes {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                let list = argv
                    .iter()
                    .find_map(|a| a.strip_prefix("--files-from="))
                    .unwrap();
                let items: Vec<PathBuf> = read_list(Path::new(list)).into_iter().collect();
                let deleting = items.contains(&PathBuf::from("api/token.txt"))
                    && !items.contains(&PathBuf::from("src/a.rs"));
                self.0.lock().unwrap().push((argv.to_vec(), items));
                Ok(if deleting { self.1 } else { 0 })
            }
        }
        for code in [0, 23] {
            let t = TempDir::new("sync6");
            let (mut plan, host) = setup(&t);
            std::fs::write(plan.root.join("api/token.txt"), "s").unwrap();
            let rw = Rewriter::new(&plan, "/srv/ds");
            let rec = Codes(Mutex::new(vec![]), code);
            let s = RsyncSync {
                state: State::new(t.path().join("state")),
                runner: &rec,
            };
            s.sync(&host, &plan, &rw).unwrap();
            if let Some(p) = plan.project.as_mut() {
                p.keys
                    .insert("exclude".into(), ".env* target api/token.txt".into());
            }
            let r = s.sync(&host, &plan, &rw);
            let calls = rec.0.lock().unwrap();
            assert_eq!(calls.len(), 3, "第二趟另起一条删的：{calls:?}");
            let (argv, items) = &calls[2];
            assert_eq!(items, &[PathBuf::from("api/token.txt")]);
            assert!(argv.contains(&"--delete-missing-args".to_string()));
            assert_ne!(
                argv[argv.len() - 2],
                format!("{}/", plan.root.display()),
                "源是空目录，不是树"
            );
            let src = Path::new(argv[argv.len() - 2].trim_end_matches('/'));
            assert!(std::fs::read_dir(src).map_or(true, |mut d| d.next().is_none()));
            let key = sent_key(&host.name, &sends(&plan, &rw)[0]);
            let sent = read_list(&t.path().join("state/sent").join(key));
            if code == 0 {
                assert!(r.is_ok());
                assert!(!sent.contains(Path::new("api/token.txt")), "删成了就出清单");
            } else {
                assert!(matches!(r, Err(SyncError::Remote(_))), "{r:?}");
                assert!(
                    sent.contains(Path::new("api/token.txt")),
                    "没删成留着下一趟再删"
                );
            }
        }
    }

    /// 这一条带不带看远端树的检查（增量那一条才带）。
    fn probing(argv: &[String]) -> bool {
        argv.iter()
            .any(|a| a.starts_with("--rsync-path=") && a.contains("exit 97"))
    }

    /// `setup` 那棵树再加几份、开增量、记下那台的根。
    fn inc_setup(t: &TempDir, every: &str) -> (Plan, crate::config::Host, State) {
        let (mut plan, host) = setup(t);
        for f in ["src/b.rs", "src/c.rs"] {
            std::fs::write(plan.root.join(f), "x").unwrap();
        }
        plan.project
            .as_mut()
            .unwrap()
            .keys
            .insert("incremental".into(), every.into());
        let st = State::new(t.path().join("state"));
        st.note_root("a", "/srv/ds", "r1");
        (plan, host, st)
    }

    #[test]
    fn incremental_sends_only_what_changed() {
        let t = TempDir::new("inc1");
        let (plan, host, st) = inc_setup(&t, "10");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: st,
            runner: &rec,
        };
        let all = vec![
            PathBuf::from("src/a.rs"),
            PathBuf::from("src/b.rs"),
            PathBuf::from("src/c.rs"),
        ];
        s.sync(&host, &plan, &rw).unwrap();
        std::fs::write(plan.root.join("src/b.rs"), "改过了").unwrap();
        s.sync(&host, &plan, &rw).unwrap();
        s.sync(&host, &plan, &rw).unwrap();
        std::fs::remove_file(plan.root.join("src/c.rs")).unwrap();
        s.sync(&host, &plan, &rw).unwrap();
        let calls = rec.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 4, "{calls:?}");
        assert_eq!(calls[0].1, all, "头一趟整份");
        assert!(!probing(&calls[0].0));
        assert_eq!(calls[1].1, [PathBuf::from("src/b.rs")], "改一份只送那一份");
        let dest = format!("/srv/ds/projects/alpha/{}", plan.tree);
        assert!(
            calls[1]
                .0
                .contains(&rsync_path_probe("/srv/ds", false, &dest, "src/a.rs")),
            "带看一份没变的文件的检查：{:?}",
            calls[1].0
        );
        assert!(calls[1].0.contains(&"-c".to_string()));
        assert!(calls[2].1.is_empty(), "什么都没改 ⇒ 清单是空的");
        assert!(probing(&calls[2].0));
        assert_eq!(calls[3].1, [PathBuf::from("src/c.rs")], "本机删的列进去");

        // 不写开关 ⇒ 每趟整份
        let t = TempDir::new("inc1-off");
        let (mut plan, host, st) = inc_setup(&t, "10");
        plan.project.as_mut().unwrap().keys.remove("incremental");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: st,
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        std::fs::write(plan.root.join("src/b.rs"), "改过了").unwrap();
        s.sync(&host, &plan, &rw).unwrap();
        let calls = rec.calls.lock().unwrap();
        assert!(calls.iter().all(|c| c.1 == all && !probing(&c.0)));
    }

    #[test]
    fn incremental_goes_full_every_n_trips_daily_and_on_new_root() {
        let t = TempDir::new("inc2");
        let (plan, host, st) = inc_setup(&t, "3");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: st.clone(),
            runner: &rec,
        };
        let kinds = |n: usize| -> Vec<bool> {
            for _ in 0..n {
                s.sync(&host, &plan, &rw).unwrap();
            }
            let c = rec.calls.lock().unwrap();
            c[c.len() - n..].iter().map(|c| probing(&c.0)).collect()
        };
        assert_eq!(
            kinds(5),
            [false, true, true, false, true],
            "全 · 增 · 增 · 全 · 增"
        );
        // 上回全量在两天前 ⇒ 全
        let key = sent_key(&host.name, &sends(&plan, &rw)[0]);
        let p = t.path().join("state/sent").join(format!("{key}.inc"));
        let mut inc = read_inc(&p).expect("有记录");
        inc.full_at -= 2 * 24 * 3600;
        write_inc(&p, &inc).unwrap();
        assert_eq!(kinds(2), [false, true], "过了一天 ⇒ 全");
        // 那台的根换了号 ⇒ 全
        st.note_root("a", "/srv/ds", "r2");
        assert_eq!(kinds(2), [false, true], "根换过 ⇒ 全");
        // 写错 · 1 ⇒ 关
        for bad in ["1", "0", "x", ""] {
            let mut p2 = plan.clone();
            p2.project
                .as_mut()
                .unwrap()
                .keys
                .insert("incremental".into(), bad.into());
            assert_eq!(incremental_every(&p2), None, "{bad:?}");
        }
    }

    #[test]
    fn incremental_failing_there_falls_back_to_full() {
        struct Fail(Mutex<Vec<(Vec<String>, Vec<PathBuf>)>>, i32);
        impl Runner for Fail {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                let list = argv
                    .iter()
                    .find_map(|a| a.strip_prefix("--files-from="))
                    .unwrap();
                let items: Vec<PathBuf> = read_list(Path::new(list)).into_iter().collect();
                self.0.lock().unwrap().push((argv.to_vec(), items));
                Ok(if probing(argv) { self.1 } else { 0 })
            }
        }
        for code in [12, 1] {
            let t = TempDir::new("inc3");
            let (plan, host, st) = inc_setup(&t, "10");
            let rw = Rewriter::new(&plan, "/srv/ds");
            let f = Fail(Mutex::new(vec![]), code);
            let s = RsyncSync {
                state: st,
                runner: &f,
            };
            s.sync(&host, &plan, &rw).unwrap();
            std::fs::write(plan.root.join("src/b.rs"), "改过了").unwrap();
            let r = s.sync(&host, &plan, &rw);
            let calls = f.0.lock().unwrap().clone();
            if code == 12 {
                assert!(r.is_ok(), "{r:?}");
                assert_eq!(calls.len(), 3, "{calls:?}");
                assert!(probing(&calls[1].0));
                assert!(!probing(&calls[2].0), "第二条不带检查");
                assert_eq!(calls[2].1.len(), 3, "第二条整份");
                // 改送全量成了 ⇒ 下一趟增量（趟数归 0）
                drop(calls);
                s.sync(&host, &plan, &rw).unwrap();
                assert!(probing(&f.0.lock().unwrap()[3].0));
            } else {
                assert!(matches!(r, Err(SyncError::Local(_))), "{r:?}");
                assert_eq!(calls.len(), 2, "本机这边的不再送：{calls:?}");
                // 没成：记录已作废，下一趟照全量（那一份照样在清单里）
                drop(calls);
                let _ = s.sync(&host, &plan, &rw);
                let next = &f.0.lock().unwrap()[2];
                assert!(!probing(&next.0));
                assert!(next.1.contains(&PathBuf::from("src/b.rs")) && next.1.len() == 3);
            }
        }
        // 增量那一条撞满整趟时限（那台慢）⇒ 照那台那边报，不再起一条全量
        struct Slow(Mutex<Vec<bool>>);
        impl Runner for Slow {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                self.0.lock().unwrap().push(probing(argv));
                if probing(argv) {
                    Err(io::Error::new(io::ErrorKind::TimedOut, "超时"))
                } else {
                    Ok(0)
                }
            }
        }
        let t = TempDir::new("inc3-slow");
        let (plan, host, st) = inc_setup(&t, "10");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let slow = Slow(Mutex::new(vec![]));
        let s = RsyncSync {
            state: st,
            runner: &slow,
        };
        s.sync(&host, &plan, &rw).unwrap();
        let r = s.sync(&host, &plan, &rw);
        assert!(matches!(r, Err(SyncError::Remote(_))), "{r:?}");
        assert_eq!(slow.0.lock().unwrap().clone(), [false, true]);
        // 全量那一条没成 ⇒ 不写记录，下一趟仍是全量
        let t = TempDir::new("inc3-full");
        let (plan, host, st) = inc_setup(&t, "10");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let bad = Rec {
            code: 12,
            ..Default::default()
        };
        let s = RsyncSync {
            state: st.clone(),
            runner: &bad,
        };
        assert!(s.sync(&host, &plan, &rw).is_err());
        let rec = Rec::default();
        let s = RsyncSync {
            state: st,
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        assert!(
            !probing(&rec.calls.lock().unwrap()[0].0),
            "上一趟全量没成 ⇒ 这一趟还是全量"
        );
        // 增量那一条没过（退 12）⇒ 改送全量，全量那一条也没成 ⇒ 下一趟整份、不带检查（远端可能是半截树）
        struct Both(Mutex<Vec<(Vec<String>, Vec<PathBuf>)>>, Mutex<bool>);
        impl Runner for Both {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                let list = argv
                    .iter()
                    .find_map(|a| a.strip_prefix("--files-from="))
                    .unwrap();
                let items: Vec<PathBuf> = read_list(Path::new(list)).into_iter().collect();
                self.0.lock().unwrap().push((argv.to_vec(), items));
                Ok(if *self.1.lock().unwrap() { 12 } else { 0 })
            }
        }
        let t = TempDir::new("inc3-both");
        let (plan, host, st) = inc_setup(&t, "10");
        let rw = Rewriter::new(&plan, "/srv/ds");
        let b = Both(Mutex::new(vec![]), Mutex::new(false));
        let s = RsyncSync {
            state: st,
            runner: &b,
        };
        s.sync(&host, &plan, &rw).unwrap();
        *b.1.lock().unwrap() = true;
        assert!(matches!(
            s.sync(&host, &plan, &rw),
            Err(SyncError::Remote(_))
        ));
        {
            let calls = b.0.lock().unwrap();
            assert_eq!(calls.len(), 3, "增量 ＋ 改送的全量：{calls:?}");
            assert!(probing(&calls[1].0) && !probing(&calls[2].0));
        }
        *b.1.lock().unwrap() = false;
        s.sync(&host, &plan, &rw).unwrap();
        let calls = b.0.lock().unwrap();
        assert!(!probing(&calls[3].0), "改送的全量没成 ⇒ 下一趟仍照全量");
        assert_eq!(calls[3].1.len(), 3, "整份");
    }

    /// 真 rsync ＋ 在本机起对面的假 ssh：远端一份被作业改过，增量趟不动它、全量趟改回；
    /// 远端树整棵没了 ⇒ 检查没过、同一趟改送整份，树送全。
    #[test]
    fn real_rsync_incremental_full_trip_fixes_drift_and_missing_tree() {
        if Command::new("rsync").arg("--version").output().is_err() {
            return; // 这台没有 rsync：判不了
        }
        struct LocalSsh {
            real: RealRunner,
            ssh: String,
            seen: Mutex<Vec<bool>>,
        }
        impl Runner for LocalSsh {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                self.seen.lock().unwrap().push(probing(argv));
                self.real.run(argv)
            }
            fn ssh(&self) -> String {
                self.ssh.clone()
            }
        }
        let t = TempDir::new("inc-real");
        let root = t.path().join("w1");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "a1\n").unwrap();
        std::fs::write(root.join("src/b.rs"), "b1\n").unwrap();
        let ssh = t.path().join("bin/ssh");
        std::fs::create_dir_all(ssh.parent().unwrap()).unwrap();
        crate::testkit::write_exe(
            &ssh,
            "#!/bin/sh\n\
             while [ $# -gt 0 ]; do case \"$1\" in -o|-p|-l|-i|-F) shift 2 ;; --) shift; break ;; -*) shift ;; *) break ;; esac; done\n\
             shift\nexec sh -c \"$*\"\n",
        );
        let mut plan = plan_in(&root, &["true"]);
        plan.project
            .as_mut()
            .unwrap()
            .keys
            .insert("incremental".into(), "3".into());
        let node = t.path().join("n").display().to_string();
        let host = HostTable::parse(&format!("a 1 ssh:a-dest base={node} trust=own\n"))
            .hosts
            .remove(0);
        let st = State::new(t.path().join("state"));
        st.note_root("a", &node, "r1");
        let rw = Rewriter::new(&plan, &node);
        let runner = LocalSsh {
            real: RealRunner::default(),
            ssh: ssh.display().to_string(),
            seen: Default::default(),
        };
        let s = RsyncSync {
            state: st,
            runner: &runner,
        };
        let tree = PathBuf::from(rw.remote_tree(&plan));
        let read = |f: &str| std::fs::read_to_string(tree.join(f)).unwrap_or_default();
        s.sync(&host, &plan, &rw).unwrap(); // 全
        assert_eq!(read("src/a.rs"), "a1\n");
        std::fs::write(tree.join("src/a.rs"), "作业改的\n").unwrap();
        std::fs::write(root.join("src/b.rs"), "b2\n").unwrap();
        s.sync(&host, &plan, &rw).unwrap(); // 增
        assert_eq!(read("src/b.rs"), "b2\n");
        assert_eq!(read("src/a.rs"), "作业改的\n", "增量趟不动没改的那份");
        s.sync(&host, &plan, &rw).unwrap(); // 增
        s.sync(&host, &plan, &rw).unwrap(); // 全
        assert_eq!(read("src/a.rs"), "a1\n", "全量趟改回");
        std::fs::remove_dir_all(&tree).unwrap();
        std::fs::write(root.join("src/b.rs"), "b3\n").unwrap();
        s.sync(&host, &plan, &rw).unwrap(); // 增 ⇒ 检查没过 ⇒ 改送全量
        assert_eq!(
            (read("src/a.rs"), read("src/b.rs")),
            ("a1\n".into(), "b3\n".into())
        );
        assert_eq!(
            runner.seen.into_inner().unwrap(),
            [false, true, true, false, true, false],
            "全 · 增 · 增 · 全 · 增（没过）→ 全"
        );
    }

    #[test]
    fn rsync_failures_are_classified() {
        let t = TempDir::new("sync3");
        let (plan, host) = setup(&t);
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec {
            code: 255,
            ..Default::default()
        };
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        assert!(matches!(
            s.sync(&host, &plan, &rw),
            Err(SyncError::Remote(_))
        ));
        let rec = Rec {
            code: 1,
            ..Default::default()
        };
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        assert!(matches!(
            s.sync(&host, &plan, &rw),
            Err(SyncError::Local(_))
        ));
        // 树根读不了 ⇒ 本机这边
        let mut bad = plan.clone();
        bad.root = t.path().join("nope");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        assert!(matches!(
            s.sync(&host, &bad, &Rewriter::new(&bad, "/srv/ds")),
            Err(SyncError::Local(_))
        ));
    }

    #[test]
    fn rsync_has_io_timeout_and_wall_timeout_is_remote() {
        let t = TempDir::new("sync5");
        let (plan, host) = setup(&t);
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        assert!(rec.calls.lock().unwrap()[0]
            .0
            .contains(&format!("--timeout={RSYNC_IO_TIMEOUT}")));
        // 整趟超过时限（跑的那一个报 TimedOut）⇒ 算那台的（冷那台），不算本机准备没成
        struct Slow;
        impl Runner for Slow {
            fn run(&self, _: &[String]) -> io::Result<i32> {
                Err(io::Error::new(io::ErrorKind::TimedOut, "超时"))
            }
        }
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &Slow,
        };
        assert!(matches!(
            s.sync(&host, &plan, &rw),
            Err(SyncError::Remote(_))
        ));
    }

    #[test]
    fn trees_lists_every_project_dir_on_that_host_in_one_ssh() {
        let t = TempDir::new("sync-trees");
        let (plan, host) = setup(&t);
        struct Ls(Mutex<Vec<String>>);
        impl Runner for Ls {
            fn run(&self, _: &[String]) -> io::Result<i32> {
                Ok(0)
            }
            fn output(&self, argv: &[String]) -> io::Result<(i32, Vec<u8>)> {
                *self.0.lock().unwrap() = argv.to_vec();
                // find 只印目录：两层 `./<项目>/<名>`
                Ok((
                    0,
                    b"./alpha/_mirror.git\n./alpha/ab12cd34\n\n./beta/ef56ab78\n./alpha/.del-x.1.2\n"
                        .to_vec(),
                ))
            }
        }
        let ls = Ls(Mutex::new(vec![]));
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &ls,
        };
        let _ = plan;
        let got = s.trees(&host, "/srv/ds/projects").unwrap();
        let want: std::collections::BTreeMap<String, Vec<String>> = [
            (
                "alpha".to_string(),
                vec![
                    "_mirror.git".to_string(),
                    "ab12cd34".into(),
                    ".del-x.1.2".into(),
                ],
            ),
            ("beta".to_string(), vec!["ef56ab78".to_string()]),
        ]
        .into_iter()
        .collect();
        assert_eq!(got, want, "那台每个项目的目录都列出来");
        let argv = ls.0.lock().unwrap().clone();
        assert_eq!(argv[0], "ssh");
        assert_eq!(
            argv.last().unwrap(),
            "if cd '/srv/ds/projects' 2>/dev/null; then find . -mindepth 2 -maxdepth 2 -type d 2>/dev/null; fi; true"
        );
    }

    #[test]
    fn real_runner_output_collects_stdout() {
        let r = RealRunner::default();
        let (c, out) = r
            .output(&["sh".into(), "-c".into(), "echo a; echo b; exit 3".into()])
            .unwrap();
        assert_eq!((c, out.as_slice()), (3, b"a\nb\n".as_slice()));
    }

    #[test]
    fn real_runner_kills_and_reaps_past_wall_limit() {
        let r = RealRunner {
            wall: std::time::Duration::from_millis(300),
        };
        let e = r.run(&["sleep".into(), "30".into()]).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            RealRunner {
                wall: std::time::Duration::from_secs(5)
            }
            .run(&["true".into()])
            .unwrap(),
            0
        );
    }

    /// X 项目把 `sib` 当兄弟仓送，Y 项目把它当自己的树送：两处各一份记录。
    fn two_destinations(
        t: &TempDir,
        every: Option<&str>,
    ) -> (Plan, Plan, crate::config::Host, PathBuf) {
        let (mut x, host) = setup(t);
        let sib = t.path().join("sib");
        std::fs::create_dir_all(&sib).unwrap();
        for f in ["s.rs", "s2.rs"] {
            std::fs::write(sib.join(f), "s").unwrap();
        }
        let p = x.project.as_mut().unwrap();
        p.keys.insert("siblings".into(), sib.display().to_string());
        let mut y = plan_in(&sib, &["cargo", "test"]);
        y.project = Some(Project {
            name: "beta".into(),
            keys: Default::default(),
        });
        if let Some(n) = every {
            for pl in [&mut x, &mut y] {
                pl.project
                    .as_mut()
                    .unwrap()
                    .keys
                    .insert("incremental".into(), n.into());
            }
        }
        (x, y, host, sib)
    }

    /// 同一份源目录先当 X 的兄弟仓送、再当 Y 的树送 ⇒ Y 那一趟是整份（X 写下的记录不作数）；改一份再送 X ⇒ X 那一趟只那一份。
    #[test]
    fn incremental_record_is_per_destination() {
        let t = TempDir::new("inc-dest");
        let (x, y, host, sib) = two_destinations(&t, Some("10"));
        let st = State::new(t.path().join("state"));
        st.note_root("a", "/srv/ds", "r1");
        let (rx, ry) = (Rewriter::new(&x, "/srv/ds"), Rewriter::new(&y, "/srv/ds"));
        let rec = Rec::default();
        let s = RsyncSync {
            state: st,
            runner: &rec,
        };
        s.sync(&host, &x, &rx).unwrap();
        s.sync(&host, &y, &ry).unwrap();
        {
            let calls = rec.calls.lock().unwrap();
            let last = calls.last().unwrap();
            assert!(!probing(&last.0), "Y 头一回送这一份：全量");
            assert_eq!(last.1.len(), 2, "整份：{:?}", last.1);
        }
        std::fs::write(sib.join("s.rs"), "改过了").unwrap();
        s.sync(&host, &x, &rx).unwrap();
        let calls = rec.calls.lock().unwrap();
        let last = calls.last().unwrap();
        assert!(probing(&last.0));
        assert_eq!(last.1, [PathBuf::from("s.rs")]);
    }

    /// 不开增量：本机删了 `sib` 里一份，送 Y 列进删的清单；X 那一处的送过的清单照旧记着它，送 X 也列进去。
    #[test]
    fn sent_list_is_per_destination() {
        let t = TempDir::new("sent-dest");
        let (x, y, host, sib) = two_destinations(&t, None);
        let (rx, ry) = (Rewriter::new(&x, "/srv/ds"), Rewriter::new(&y, "/srv/ds"));
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &x, &rx).unwrap();
        s.sync(&host, &y, &ry).unwrap();
        std::fs::remove_file(sib.join("s2.rs")).unwrap();
        s.sync(&host, &y, &ry).unwrap();
        assert!(rec
            .calls
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .contains(&PathBuf::from("s2.rs")));
        s.sync(&host, &x, &rx).unwrap();
        let calls = rec.calls.lock().unwrap();
        let sib_call = calls.last().unwrap();
        assert!(
            sib_call.1.contains(&PathBuf::from("s2.rs")),
            "X 那一处还没删过它：{:?}",
            sib_call.1
        );
    }

    /// 只有旧键（台 ＋ 源目录）的送过的清单记着一份本机已删的 ⇒ 这一趟照它列进删的清单；送成后旧键那一份没了、新键那一份在。
    #[test]
    fn old_key_sent_list_is_read_once_and_removed() {
        let t = TempDir::new("sent-oldkey");
        let (plan, host) = setup(&t);
        let st = State::new(t.path().join("state"));
        let old = devsched_wire::digest(format!("a\0{}", plan.root.display()).as_bytes());
        let oldp = st.dir.join("sent").join(&old);
        write_list(
            &oldp,
            &[PathBuf::from("src/a.rs"), PathBuf::from("src/gone.rs")],
        )
        .unwrap();
        std::fs::write(st.dir.join("sent").join(format!("{old}.inc")), "v1").unwrap();
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: st.clone(),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        assert!(rec.calls.lock().unwrap()[0]
            .1
            .contains(&PathBuf::from("src/gone.rs")));
        assert!(!oldp.exists(), "旧键那一份收掉");
        assert!(!st.dir.join("sent").join(format!("{old}.inc")).exists());
        let left: Vec<_> = std::fs::read_dir(st.dir.join("sent"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1, "只剩新键那一份：{left:?}");
    }

    #[test]
    fn siblings_and_data_go_like_the_tree() {
        let t = TempDir::new("sync4");
        let (mut plan, host) = setup(&t);
        let sib = t.path().join("sib");
        let data = t.path().join("corpus");
        std::fs::create_dir_all(&sib).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(sib.join("s.rs"), "s").unwrap();
        std::fs::write(data.join("d.txt"), "d").unwrap();
        let p = plan.project.as_mut().unwrap();
        p.keys.insert("siblings".into(), sib.display().to_string());
        p.keys.insert("data".into(), data.display().to_string());
        let rw = Rewriter::new(&plan, "/srv/ds");
        let rec = Rec::default();
        let s = RsyncSync {
            state: State::new(t.path().join("state")),
            runner: &rec,
        };
        s.sync(&host, &plan, &rw).unwrap();
        let calls = rec.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(
            calls[1].0.last().unwrap(),
            &format!(
                "a-dest:/srv/ds/projects/alpha/{}/",
                crate::plan::tree_name(&sib)
            )
        );
        assert!(calls[2].0.contains(&"--chmod=Fa-w".to_string()));
        assert!(!calls[1].0.contains(&"--chmod=Fa-w".to_string()));
        // 命令里提到兄弟仓的路径照样改写
        assert_eq!(
            rw.out(&format!("{}/s.rs", sib.display())),
            format!(
                "/srv/ds/projects/alpha/{}/s.rs",
                crate::plan::tree_name(&sib)
            )
        );
    }

    /// 那台树里的产物目录是指向内存盘的链接，项目又没把它排除掉：真 rsync 送过去照旧经链接写进内存盘，链接不被换成真目录。
    /// 「ssh」换成就地跑远端那半条命令的小脚本。
    #[test]
    fn real_rsync_keeps_the_ramdisk_link_in_the_remote_tree() {
        use std::os::unix::fs::PermissionsExt;
        if Command::new("rsync").arg("--version").output().is_err() {
            return; // 这台没有 rsync：判不了
        }
        let t = TempDir::new("sync-dirlink");
        let src = t.path().join("src");
        std::fs::create_dir_all(src.join(".build")).unwrap();
        std::fs::write(src.join(".build/f"), "新的").unwrap();
        let dest = t.path().join("dest");
        let ram = t.path().join("ram");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::create_dir_all(&ram).unwrap();
        std::os::unix::fs::symlink(&ram, dest.join(".build")).unwrap();
        let ssh = t.path().join("fake-ssh");
        std::fs::write(&ssh, "#!/bin/sh\nshift\nexec sh -c \"$*\"\n").unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let list = t.path().join("list");
        std::fs::write(&list, ".build\0.build/f\0").unwrap();
        let s = Send {
            src: src.clone(),
            dest: dest.to_string_lossy().into_owned(),
            read_only: false,
        };
        let base = t.path().to_string_lossy().into_owned();
        let argv = rsync_argv("x", &base, false, &s, &list, &ssh.to_string_lossy());
        let st = Command::new(&argv[0]).args(&argv[1..]).status().unwrap();
        assert!(st.success(), "{argv:?}");
        assert!(
            std::fs::symlink_metadata(dest.join(".build"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "链接还在"
        );
        assert_eq!(std::fs::read_to_string(ram.join("f")).unwrap(), "新的");

        // 根不是自己独占的（别人抢建的根：state/ 是链接）⇒ 送源码那一条也不送
        let bad = t.path().join("bad");
        std::fs::create_dir_all(t.path().join("elsewhere")).unwrap();
        std::fs::create_dir_all(&bad).unwrap();
        std::os::unix::fs::symlink(t.path().join("elsewhere"), bad.join("state")).unwrap();
        let s2 = Send {
            src: src.clone(),
            dest: bad.join("projects/p/w").to_string_lossy().into_owned(),
            read_only: false,
        };
        let argv = rsync_argv(
            "x",
            &bad.to_string_lossy(),
            true,
            &s2,
            &list,
            &ssh.to_string_lossy(),
        );
        let st = Command::new(&argv[0]).args(&argv[1..]).status().unwrap();
        assert!(!st.success(), "别人的根不送");
        assert!(!bad.join("projects").exists(), "目的目录都没建");

        // 根的上级 0777 无粘滞位（如 `/data`）：可信台照送，不可信台不送
        let up = t.path().join("data");
        let root = up.join("dsrs");
        std::fs::create_dir_all(root.join("state")).unwrap();
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o777)).unwrap();
        let s3 = Send {
            src: src.clone(),
            dest: root.join("projects/p/w").to_string_lossy().into_owned(),
            read_only: false,
        };
        let send = |own: bool| {
            let argv = rsync_argv(
                "x",
                &root.to_string_lossy(),
                own,
                &s3,
                &list,
                &ssh.to_string_lossy(),
            );
            Command::new(&argv[0]).args(&argv[1..]).status().unwrap()
        };
        assert!(
            !send(false).success(),
            "不可信台：上级 0777 无粘滞位 ⇒ 不送"
        );
        assert!(!root.join("projects").exists());
        assert!(send(true).success(), "可信台照送");
        assert!(root.join("projects/p/w").is_dir());
        std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// 送源码那两条 `--rsync-path` 在本机 sh 里跑（`rsync` 换成记参数的假程序）：那台的 rsync 认 `--insecure-links`
    ///（3.5 起接收端不带它就不跟指到树外的产物目录链接）⇒ exec 时带上；不认 ⇒ 参数原样。
    #[test]
    fn remote_rsync_gets_insecure_links_only_when_it_knows_it() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("insecure-links");
        let base = t.path().join("root");
        std::fs::create_dir_all(base.join("state")).unwrap();
        let dest = base.join("projects/p/w");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("seen"), "").unwrap();
        let b = base.to_string_lossy().into_owned();
        let d = dest.to_string_lossy().into_owned();
        for (help, want) in [
            (
                "  --keep-dirlinks, -K  treat symlinked dir on receiver as dir\n  --insecure-links  follow attacker-owned symlinks in operator paths\n",
                "--insecure-links --server -logDtpre.iLsfxC . x/",
            ),
            (
                "  --keep-dirlinks, -K  treat symlinked dir on receiver as dir\n",
                "--server -logDtpre.iLsfxC . x/",
            ),
        ] {
            let bin = t.path().join("bin");
            let _ = std::fs::remove_dir_all(&bin);
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("help"), help).unwrap();
            let out = t.path().join("argv");
            let _ = std::fs::remove_file(&out);
            std::fs::write(
                bin.join("rsync"),
                format!(
                    "#!/bin/sh\n[ \"$1\" = --help ]&&exec cat '{}'\necho \"$*\" > '{}'\n",
                    bin.join("help").display(),
                    out.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(bin.join("rsync"), std::fs::Permissions::from_mode(0o755))
                .unwrap();
            let path = format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            );
            for arg in [
                rsync_path_mkdir(&b, false, &d),
                rsync_path_probe(&b, false, &d, "seen"),
            ] {
                let cmd = arg.strip_prefix("--rsync-path=").unwrap();
                let st = Command::new("sh")
                    .arg("-c")
                    .arg(format!("{cmd} --server -logDtpre.iLsfxC . x/"))
                    .env("PATH", &path)
                    .status()
                    .unwrap();
                assert!(st.success(), "{cmd}");
                assert_eq!(
                    std::fs::read_to_string(&out).unwrap().trim_end(),
                    want,
                    "{cmd}"
                );
                std::fs::remove_file(&out).unwrap();
            }
        }
    }

    /// 项目配置写着 `git = 1` · `mirror`、`exclude` 不写 `.git`、树根是 git 仓：可信台 · 不可信台各送一趟（真 rsync ＋ 在本机起对面的假 ssh），
    /// 远端树里没有 `.git`、那台没有镜像，起过的只有 rsync，本机状态目录里没有 git 的临时索引。
    #[test]
    fn git_key_sends_no_git() {
        struct LocalSsh {
            real: RealRunner,
            ssh: String,
            seen: Mutex<Vec<String>>,
        }
        impl Runner for LocalSsh {
            fn run(&self, argv: &[String]) -> io::Result<i32> {
                self.seen.lock().unwrap().push(argv[0].clone());
                self.real.run(argv)
            }
            fn run_within(&self, argv: &[String], _wall: std::time::Duration) -> io::Result<i32> {
                self.run(argv)
            }
            fn ssh(&self) -> String {
                self.ssh.clone()
            }
        }
        let t = TempDir::new("nogit");
        let root = t.path().join("w1");
        std::fs::create_dir_all(&root).unwrap();
        let g = |args: &[&str]| {
            let o = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}：{}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        g(&["init", "-q"]);
        g(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        std::fs::write(root.join("a.rs"), "a1\n").unwrap();
        g(&["add", "a.rs"]);
        g(&["commit", "-q", "-m", "c1"]);
        g(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        std::fs::write(root.join("b.rs"), "b1\n").unwrap();
        g(&["add", "b.rs"]);
        let ssh = t.path().join("bin/ssh");
        std::fs::create_dir_all(ssh.parent().unwrap()).unwrap();
        crate::testkit::write_exe(
            &ssh,
            "#!/bin/sh\nunset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE\n\
             while [ $# -gt 0 ]; do case \"$1\" in -o|-p|-l|-i|-F) shift 2 ;; --) shift; break ;; -*) shift ;; *) break ;; esac; done\n\
             shift\nexec sh -c \"$*\"\n",
        );
        let mut plan = plan_in(&root, &["true"]);
        let p = plan.project.as_mut().unwrap();
        p.keys.insert("git".into(), "1".into());
        p.keys.insert("mirror".into(), "_m.git".into());
        // 项目配置的 exclude 不写 `.git`：内置排除清单里就有它
        p.keys.remove("exclude");
        for (i, opts) in ["trust=own", ""].iter().enumerate() {
            let node = t.path().join(format!("n{i}")).display().to_string();
            let host = HostTable::parse(&format!("a 1 ssh:a-dest base={node} {opts}\n"))
                .hosts
                .remove(0);
            let rw = Rewriter::new(&plan, &node);
            let runner = LocalSsh {
                real: RealRunner::default(),
                ssh: ssh.display().to_string(),
                seen: Default::default(),
            };
            let state = t.path().join(format!("state{i}"));
            RsyncSync {
                state: State::new(state.clone()),
                runner: &runner,
            }
            .sync(&host, &plan, &rw)
            .unwrap();
            let tree = PathBuf::from(rw.remote_tree(&plan));
            assert!(tree.join("b.rs").is_file(), "{opts}：源码照送");
            assert!(!tree.join(".git").exists(), "{opts}：远端树里不该有 .git");
            let pdir = Path::new(&node).join("projects/alpha");
            let names: Vec<String> = std::fs::read_dir(&pdir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                names.len(),
                1,
                "{opts}：项目目录里只有这棵树、没有镜像：{names:?}"
            );
            assert!(
                runner
                    .seen
                    .into_inner()
                    .unwrap()
                    .iter()
                    .all(|a| a == "rsync"),
                "{opts}：只起 rsync"
            );
            assert!(
                !state.join("git").exists(),
                "{opts}：本机不起 git、不留临时索引"
            );
        }
    }
}
