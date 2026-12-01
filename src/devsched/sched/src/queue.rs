//! 队与锁：各次 `devsched` 调用靠状态目录里的文件互相看见。
//!
//! ```text
//! <状态目录>/q/<纳秒时刻>.<pid>   排着的号；一行一项：prio · local · project <项目> · target <摘要> · tree <末段-树名> · cmd <命令> · wait <在等什么> · wait_limit <排队上限与从哪来> · needs <能力…>
//! <状态目录>/run/<号>             派出去的号：从 q/ 改名过来、多一行 host <台>、一行 trip_limit <整趟时限与从哪来>（修改时刻 ＝ 交出作业那一刻）
//! <状态目录>/drain/<台>           在 ⇒ 那台不接新活，在跑的跑完
//! <状态目录>/seen/<台>            上回连上那台时收到的资源事实（JSON；修改时刻 ＝ 那一刻）
//! <状态目录>/slots/<台>.<序号>    位锁（flock）
//! <状态目录>/target/<摘要>        产物目录锁（flock）
//! <状态目录>/admit/<台>          收人锁：本机那一支判门槛到号记成派出去这一截拿着（flock）
//! <状态目录>/cool/<台>            冷到何时（unix 秒）；远端连接不成那一类后面多一个词 `down`
//! <状态目录>/caps/<台>/<项目>@<台声明摘要前 16 位>  那台对这个项目这一份声明对过账的样子：decl <摘要> · fail <没装上的项> · later · off · cap <能力>（一行一项）
//! <状态目录>/envfail/<台>/<目录名> 那一项在那台连着装不上几回（头一行）、为什么（往下）；照回数退避再试
//! <状态目录>/envlock/<台>         同一台同一时刻只一趟在补装 · 删环境项（flock）
//! <状态目录>/envrefs/<台>/<项目>/<树> 上回在那台记下的这棵树用着的项（变了就当场删没人记着的；修改时刻 ＝ 上回删的时刻）
//! <状态目录>/warm/<台>/<项目>/<树>/<项> 上回在那台预热时触发文件的摘要
//! <状态目录>/pushed/<台>/<构建> 推过这一份节点程序（构建 ＝ <协议指纹>-<程序摘要>；hello 不到就删，下一趟重推）
//! <状态目录>/root/<台>           上回连上那台时它的根：`<base>\t<root_id>`（修改时刻 ＝ 那一刻）；根换了 ⇒ 那台名下的记录一起作废
//! <状态目录>/used/<台>/<项目>/<树> 那棵远端树上回经本机用过的时刻（修改时刻）
//! <状态目录>/cachesize/<台>       那台各项缓存上回量到的占用：一行 `<项名> <KiB>`
//! <状态目录>/cacheused/<台>/<项名> 那台那一项缓存上回经本机用过的时刻（修改时刻）
//! <状态目录>/log/                 devsched.log 一趟一行；<号>.<台>.raw 远端输出原文
//! ```

use crate::config::Host;
use crate::gate::Want;
use crate::plan::{Plan, Vars};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 记下的能力多久作废（`State::env_caps`）。
pub const CAPS_TTL: Duration = Duration::from_secs(10 * 60);

/// 那台对一个项目的一份环境声明对过账的样子（`caps/<台>/<项目>@<台声明摘要>`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnvCaps {
    /// 对的是哪一份声明（`environ::Decl::digest`）
    pub decl: String,
    /// 没装上的项（项名；装不上的 · `later` · `off` 都在里面）：那台不报它们的能力，作业也不给它们的变量 · PATH 段 · 服务
    pub failed: BTreeSet<String>,
    pub caps: BTreeSet<String>,
    /// 报了值的能力：能力 → 值（申请词带比较的照它判，`plan::need_met`）
    pub vals: BTreeMap<String, String>,
    /// 那时装好的项的目录（`<项名>-<摘要>`）：声明变了以后照这份旧记录派，只给目录在这里面的项
    pub dirs: BTreeSet<String>,
    /// 没装的项里，那一趟用不着、先没装的（项名，也在 `failed` 里）：它们报的能力不算「已知缺」
    pub later: BTreeSet<String>,
    /// 没装的项里，声明 `only` 在那台不成立的（项名，也在 `failed` 里）
    pub off: BTreeSet<String>,
    /// 探出来没合上的能力：能力 → 「探针 `<命令>` 退 <码>：<输出>」（照实陈述）
    pub miss: BTreeMap<String, String>,
    /// 那台的系统与 glibc（一行原样）
    pub sys: String,
}

/// 记下的「某一项在某台装不上」第一回之后多久之内不重试（`State::env_fail`）；之后每连着多装不上一回翻一倍。
pub const ENV_RETRY: Duration = Duration::from_secs(60 * 60);
/// 退避的顶：再怎么连着装不上，隔这么久也再试一回。
pub const ENV_RETRY_MAX: Duration = Duration::from_secs(24 * 60 * 60);

/// 连着装不上 `times` 回之后隔多久再试：1 · 2 · 4 … 小时，顶 [`ENV_RETRY_MAX`]。
pub fn env_retry_after(times: u32) -> Duration {
    ENV_RETRY
        .saturating_mul(1u32 << times.saturating_sub(1).min(16))
        .min(ENV_RETRY_MAX)
}

/// `cool/<台>` 里冷到何时之后的那个词：这一回冷是因为远端连接不成（失败三类的第二类）。
const DOWN: &str = "down";

/// 状态目录：`DEVSCHED_STATE` ＞ `~/.local/state/devsched/`。
pub fn state_dir(vars: &Vars) -> Option<PathBuf> {
    if let Some(p) = vars.get("DEVSCHED_STATE").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    vars.get("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| Path::new(h).join(".local/state/devsched"))
}

/// 一个号写的那几项。
#[derive(Debug, Clone, PartialEq)]
pub struct TicketInfo {
    /// 文件名（`<纳秒时刻>.<pid>`，等宽 ⇒ 按名排就是按先后）
    pub name: String,
    pub pid: u32,
    pub prio: bool,
    pub local: bool,
    /// 申请带 own（只派可信机器）：别的号判它去不去得了一台时照它（号文件一行 `own`）
    pub own: bool,
    /// 哪个项目的（能力照项目记：各项目的环境声明不同）；认不出项目 ⇒ 空
    pub project: String,
    pub needs: BTreeSet<String>,
    /// 这一趟申请的核 · 内存 · 盘（`req cpus=… mem=… disk=…`）
    pub want: Want,
    /// 排过预留时限：预留的那一台（`reserve <台>`）；派出去或退了就没
    pub reserve: Option<String>,
    /// 这一趟的产物目录锁（`target/<摘要>` 的摘要，一把一个）；有一把被别人拿着时这个号派不出去，不挡别人
    pub targets: Vec<String>,
    /// 那几个产物目录在树里的上层目录的锁（`under <摘要>`）：别人独占着其中一个，这个号也派不出去
    pub under: Vec<String>,
    /// 哪棵树（`<末段>-<树名>`，给人看）
    pub tree: String,
    /// 分段派的哪一段（调用方的 `DEVSCHED_SEG`，写法照段名核；不是分段派的 ⇒ None）
    pub seg: Option<String>,
    /// 命令（参数以空格连成一行，给人看）
    pub cmd: String,
    /// 派出去了：在哪台跑（号在 `run/`）
    pub host: Option<String>,
    /// 排着：调度上一圈说的在等什么
    pub wait: Option<String>,
    /// 同类跑的时长 P90（秒，取号时照日志记下：`status::usual` 的 `run_s`；量不到 ⇒ None）
    pub p90: Option<u64>,
    /// 这一趟的排队上限与从哪来（`排队上限 3600 秒（默认）`，号里一行 `wait_limit …`）；调度取号后写
    pub wait_limit: Option<String>,
    /// 派出去了：这一趟的整趟时限与从哪来（`时限 30 秒（申请）`，号里一行 `trip_limit …`）
    pub trip_limit: Option<String>,
}

/// 日志那一列的项目名（认不出项目的写 `?`）：写日志与照日志算同类实测（`State::want`）用这同一个。
pub fn log_project(plan: &Plan) -> String {
    plan.project
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "?".into())
}

/// 这一趟是分段派的哪一段：调用方的 `DEVSCHED_SEG`，写法不合段名的不认。
pub fn seg_of(plan: &Plan) -> Option<String> {
    plan.vars
        .get("DEVSCHED_SEG")
        .filter(|s| crate::segs::name_ok(s))
        .cloned()
}

/// 产物目录锁的文件名（`target/<摘要>`）。
pub fn target_key(target: &Path) -> String {
    devsched_wire::digest(target.to_string_lossy().as_bytes())
}

/// 一趟自己拿独占锁的那几个产物目录：去掉重的、去掉被自己另一个包含的（同一个进程对同一把再拿就撞自己）。
pub fn own_targets(targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for t in targets {
        if targets.iter().any(|o| o != t && t.starts_with(o)) || v.contains(t) {
            continue;
        }
        v.push(t.clone());
    }
    v
}

/// `target` 在树根 `root` 底下 ⇒ 树根与它之间的那几层目录（不含两头）；不在 ⇒ 空。
/// 拿一个产物目录的独占锁之前先拿这几层的共享锁：别人独占它的上层（`.build`）⇒ 拿不到；
/// 自己独占着它、别人要它的下层（`.build/backend`）⇒ 别人的共享锁拿不到。互相包含的就当同一把。
fn ancestors_within(root: &Path, target: &Path) -> Vec<PathBuf> {
    let Ok(rel) = target.strip_prefix(root) else {
        return Vec::new();
    };
    let mut v = Vec::new();
    let mut cur = root.to_path_buf();
    let comps: Vec<_> = rel.components().collect();
    for c in comps.iter().take(comps.len().saturating_sub(1)) {
        cur.push(c);
        v.push(cur.clone());
    }
    v
}

impl TicketInfo {
    pub fn for_plan(name: String, pid: u32, plan: &Plan) -> TicketInfo {
        TicketInfo {
            name,
            pid,
            prio: plan.prio,
            local: plan.local.is_some(),
            own: plan.own,
            project: plan
                .project
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            needs: plan.needs.clone(),
            want: Want::of(plan),
            reserve: None,
            targets: own_targets(&plan.targets)
                .iter()
                .map(|t| target_key(t))
                .collect(),
            under: own_targets(&plan.targets)
                .iter()
                .flat_map(|t| ancestors_within(&plan.root, t))
                .map(|a| target_key(&a))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            tree: crate::plan::tree_label(&plan.root, &plan.tree),
            seg: seg_of(plan),
            cmd: one_line(&plan.argv.join(" ")),
            host: None,
            wait: None,
            p90: None,
            wait_limit: None,
            trip_limit: None,
        }
    }

    /// 排进来的时刻（号名前半的纳秒）。
    pub fn since(&self) -> SystemTime {
        let ns: u128 = self
            .name
            .split_once('.')
            .and_then(|(t, _)| t.parse().ok())
            .unwrap_or(0);
        UNIX_EPOCH + Duration::from_nanos(ns.min(u64::MAX as u128) as u64)
    }

    fn render(&self) -> String {
        let mut s = String::new();
        if self.prio {
            s.push_str("prio\n");
        }
        if self.local {
            s.push_str("local\n");
        }
        if self.own {
            s.push_str("own\n");
        }
        if !self.project.is_empty() {
            s.push_str(&format!("project {}\n", self.project));
        }
        for t in &self.targets {
            s.push_str(&format!("target {t}\n"));
        }
        for u in &self.under {
            s.push_str(&format!("under {u}\n"));
        }
        s.push_str(&format!(
            "tree {}\ncmd {}\nreq {}\n",
            self.tree,
            self.cmd,
            self.want_words()
        ));
        if let Some(l) = &self.wait_limit {
            s.push_str(&format!("wait_limit {l}\n"));
        }
        if let Some(l) = &self.trip_limit {
            s.push_str(&format!("trip_limit {l}\n"));
        }
        if self.want.threads > 0 {
            s.push_str(&format!("threads {}\n", self.want.threads));
        }
        if let Some(r) = &self.reserve {
            s.push_str(&format!("reserve {r}\n"));
        }
        if let Some(g) = &self.seg {
            s.push_str(&format!("seg {g}\n"));
        }
        if let Some(h) = &self.host {
            s.push_str(&format!("host {h}\n"));
        }
        if let Some(w) = &self.wait {
            s.push_str(&format!("wait {w}\n"));
        }
        if let Some(p) = self.p90 {
            s.push_str(&format!("p90 {p}\n"));
        }
        s.push_str("needs");
        for n in &self.needs {
            s.push(' ');
            s.push_str(n);
        }
        s.push('\n');
        s
    }

    fn parse(name: &str, text: &str) -> Option<TicketInfo> {
        let pid = name.rsplit_once('.')?.1.parse().ok()?;
        let mut t = TicketInfo {
            name: name.to_string(),
            pid,
            prio: false,
            local: false,
            own: false,
            project: String::new(),
            needs: BTreeSet::new(),
            want: Want::default(),
            reserve: None,
            targets: Vec::new(),
            under: Vec::new(),
            tree: String::new(),
            seg: None,
            cmd: String::new(),
            host: None,
            wait: None,
            p90: None,
            wait_limit: None,
            trip_limit: None,
        };
        for l in text.lines() {
            if let Some((k, v)) = l.split_once(' ') {
                match k {
                    "tree" => t.tree = v.into(),
                    "seg" => t.seg = Some(v.into()),
                    "cmd" => t.cmd = v.into(),
                    "host" => t.host = Some(v.into()),
                    "wait" => t.wait = Some(v.into()),
                    "wait_limit" => t.wait_limit = Some(v.into()),
                    "trip_limit" => t.trip_limit = Some(v.into()),
                    "reserve" => t.reserve = Some(v.trim().into()),
                    "threads" => t.want.threads = v.trim().parse().unwrap_or(0),
                    "p90" => t.p90 = v.trim().parse().ok(),
                    "req" => {
                        if let Ok(r) = crate::plan::Req::parse(v.split_whitespace()) {
                            t.want = Want {
                                cpus: r.cpus.unwrap_or(0),
                                mem: r.mem.unwrap_or(0.0),
                                disk: r.disk.unwrap_or(0.0),
                                threads: t.want.threads,
                            };
                        }
                    }
                    _ => {}
                }
            }
            match l.trim() {
                "prio" => t.prio = true,
                "local" => t.local = true,
                "own" => t.own = true,
                x if x.starts_with("target ") => t.targets.push(x["target ".len()..].trim().into()),
                x if x.starts_with("under ") => t.under.push(x["under ".len()..].trim().into()),
                x if x.starts_with("project ") => t.project = x["project ".len()..].trim().into(),
                x if x.starts_with("needs") => {
                    t.needs
                        .extend(x["needs".len()..].split_whitespace().map(|s| s.to_string()));
                }
                _ => {}
            }
        }
        Some(t)
    }

    /// 核 · 内存 · 盘写成申请词（号里一行 `req …`）。
    fn want_words(&self) -> String {
        format!(
            "cpus={} mem={} disk={}",
            self.want.cpus,
            crate::gate::g(self.want.mem),
            crate::gate::g(self.want.disk)
        )
    }

    /// `--status` 列的申请：核 · 内存 · 盘，再跟着眼下管着它的时限（排着 ⇒ 排队上限；派出去了 ⇒ 整趟时限），都带从哪来。
    pub fn req_words(&self) -> String {
        let limit = if self.host.is_some() {
            self.trip_limit.as_ref()
        } else {
            self.wait_limit.as_ref()
        };
        match limit {
            Some(l) => format!("{} · {l}", self.want_words()),
            None => self.want_words(),
        }
    }

    /// `self` 排在 `other` 前面，各项目在跑数都当 0：预留着的 ＞ 插队的 ＞ 别的，同一档照取号先后。
    pub fn ahead_of(&self, other: &TicketInfo) -> bool {
        self.ahead_given(other, &BTreeMap::new())
    }

    /// `self` 排在 `other` 前面：预留着的 ＞ 插队的 ＞ 别的；前两档同档照取号先后；普通档先比号的项目此刻在跑的号数
    ///（`busy`，照 [`State::busy`]；没有的当 0），少的在前，相同再照取号先后 —— 几个项目同档交号就轮着派。
    pub fn ahead_given(&self, other: &TicketInfo, busy: &BTreeMap<String, usize>) -> bool {
        let rank = |t: &TicketInfo| (t.reserve.is_some(), t.prio);
        let (a, b) = (rank(self), rank(other));
        if a != b {
            return a > b;
        }
        if a == (false, false) {
            let n = |t: &TicketInfo| busy.get(&t.project).copied().unwrap_or(0);
            if n(self) != n(other) {
                return n(self) < n(other);
            }
        }
        self.name < other.name
    }

    /// 号名的短写（时刻末 6 位 · pid），给「留给号 …」那一句。
    pub fn short(&self) -> String {
        match self.name.split_once('.') {
            Some((t, pid)) => format!("{}.{pid}", &t[t.len().saturating_sub(6)..]),
            None => self.name.clone(),
        }
    }
}

/// 一台此刻的样子：挑台与挡不挡都按它判。
pub struct HostView<'a> {
    pub host: &'a Host,
    /// 远端：那个号去不去得了这台（照挑台那一处的原件拼：项目 `hosts` 与信任 · `only_for` · 能力，`Sched::ticket_goes`）
    pub goes: GoesOf<'a>,
    /// 本机那一行：能出本机的趟此刻许不许用本机的位（fallback 没到时不许）
    pub local_open_to_remote_ok: bool,
    /// 这个号此刻装不装得下这台（照那台的资源事实与我们已申请的合计，另扣 `extra`；判不了 ⇒ 装不下）
    pub fits: FitOf<'a>,
    /// 这台此刻空着的位多于一个（预留着它的号要另留一个位）
    pub spare_slot: bool,
}

/// 照号判这台此刻装不装得下它（另扣一份申请）。
pub type FitOf<'a> = Box<dyn Fn(&TicketInfo, Want) -> bool + 'a>;

/// 照号判它去不去得了这台。
pub type GoesOf<'a> = Box<dyn Fn(&TicketInfo) -> bool + 'a>;

/// 能力这一样够不够：这台记下的能力 `caps` 比这个号在这台要报的 `need`；没记过 ⇒ 号的申请不要能力才算够
///（要能力的号当去不了，不挡别人）。挡不挡（`Sched::ticket_goes`）与测试里的 [`fixed`] 都照它。
pub fn caps_cover(t: &TicketInfo, need: &BTreeSet<String>, caps: Option<&EnvCaps>) -> bool {
    match caps {
        Some(c) => crate::plan::unmet(need, &c.caps, &c.vals).is_empty(),
        None => t.needs.is_empty(),
    }
}

/// 不分号、这台一律这几项能力（不带值），别的都去得了（测试与本机那一行用）。
pub fn fixed<'a>(c: Option<BTreeSet<String>>) -> GoesOf<'a> {
    let c = c.map(|caps| EnvCaps {
        caps,
        ..EnvCaps::default()
    });
    Box::new(move |t| caps_cover(t, &t.needs, c.as_ref()))
}

impl HostView<'_> {
    /// 这台接得了这个号吗：本机照只本机与 fallback；远端照它去不去得了（[`HostView::goes`]）。
    pub fn accepts(&self, t: &TicketInfo) -> bool {
        if self.host.is_local() {
            return t.local || self.local_open_to_remote_ok;
        }
        !t.local && (self.goes)(t)
    }
}

/// 拿着的一把 flock 锁；放下 ＝ drop。
#[derive(Debug)]
pub struct Lock {
    _f: File,
    pub path: PathBuf,
}

/// 放下时先显式解锁再关：flock 跟着打开的文件描述走，本进程这一刻 fork 出、还没 exec 的子进程也攥着同一个描述，
/// 光关自己这一份，锁要等那个子进程 exec 才放；解锁对整个描述生效，放下就是放了。
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: flock 只读写这个 fd 上的锁
        unsafe { libc::flock(self._f.as_raw_fd(), libc::LOCK_UN) };
    }
}

fn try_flock(path: &Path) -> io::Result<Option<Lock>> {
    try_flock_as(path, libc::LOCK_EX)
}

fn try_flock_as(path: &Path, how: libc::c_int) -> io::Result<Option<Lock>> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    // SAFETY: flock 只读写这个 fd 上的锁
    let r = unsafe { libc::flock(f.as_raw_fd(), how | libc::LOCK_NB) };
    if r == 0 {
        Ok(Some(Lock {
            _f: f,
            path: path.to_path_buf(),
        }))
    } else {
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Ok(None)
        } else {
            Err(e)
        }
    }
}

/// 这把 flock 锁此刻有人拿着吗（试拿共享锁、当场放；文件不在 ⇒ 没人）。
fn held(path: &Path) -> bool {
    let Ok(f) = OpenOptions::new().read(true).open(path) else {
        return false;
    };
    // SAFETY: flock 只读写这个 fd 上的锁；拿到了当场显式放（理由同 `Lock` 的 drop）
    unsafe {
        if libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) != 0 {
            return true;
        }
        libc::flock(f.as_raw_fd(), libc::LOCK_UN);
    }
    false
}

pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    // SAFETY: 信号 0 只查在不在
    let r = unsafe { libc::kill(pid as i32, 0) };
    r == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 状态目录。
#[derive(Debug, Clone)]
pub struct State {
    pub dir: PathBuf,
}

/// 一行给人看的字：换行折成空格。
fn one_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}

/// 先写临时文件再改名：别的调用同时读到的不会是半份。
/// 错里带上是哪一份（给人看：`<路径>：<错>`）。
fn at(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}：{e}", path.display()))
}

fn write_whole(path: &Path, body: &str) -> io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, body)?;
    fs::rename(&tmp, path)
}

/// 一趟的号：排着在 `q/<号>`；派出去改名进 `run/<号>`（带台，不再挡别人）；回队里照原名回 `q/`（先后不丢）；收尾两处都删。
#[derive(Debug)]
pub struct Ticket {
    pub info: TicketInfo,
    dir: PathBuf,
}

impl Ticket {
    fn queued(&self) -> PathBuf {
        self.dir.join("q").join(&self.info.name)
    }

    fn running(&self) -> PathBuf {
        self.dir.join("run").join(&self.info.name)
    }

    /// 排着时在等什么（调度每圈说一句）；变了才写。
    pub fn set_wait(&mut self, why: &str) {
        let why = one_line(why);
        if self.info.host.is_some() || self.info.wait.as_deref() == Some(why.as_str()) {
            return;
        }
        self.info.wait = Some(why);
        let _ = write_whole(&self.queued(), &self.info.render());
    }

    /// 这一趟的排队上限（`排队上限 … 秒（…）`）：取号后写一次。
    pub fn set_wait_limit(&mut self, text: &str) {
        self.info.wait_limit = Some(one_line(text));
        let _ = write_whole(&self.queued(), &self.info.render());
    }

    /// 派出去了：这一趟的整趟时限（`时限 … 秒（…）`），写进 `run/` 里的号。
    pub fn set_trip_limit(&mut self, text: &str) {
        if self.info.host.is_none() {
            return;
        }
        self.info.trip_limit = Some(one_line(text));
        let _ = write_whole(&self.running(), &self.info.render());
    }

    /// 预留的那台去不成了（远端连接不成 · drain）：撤掉预留，好重挑。
    pub fn drop_reserve(&mut self) {
        if self.info.host.is_some() || self.info.reserve.take().is_none() {
            return;
        }
        let _ = write_whole(&self.queued(), &self.info.render());
    }

    /// 排过预留时限：预留这一台（一号只预留一台）。
    pub fn set_reserve(&mut self, host: &str) {
        if self.info.host.is_some() || self.info.reserve.is_some() {
            return;
        }
        self.info.reserve = Some(host.to_string());
        let _ = write_whole(&self.queued(), &self.info.render());
    }

    /// 派出去的号离开 `run/`（收尾 · 回队里）：摸一下 `idle/<台>`，那台闲了多久从这一刻算（[`State::idle_s`]）。
    fn left_host(&self) {
        if let Some(h) = self.info.host.as_deref() {
            let d = self.dir.join("idle");
            let _ = fs::create_dir_all(&d);
            let _ = fs::write(d.join(h), b"");
        }
    }

    /// 派到这台了：号挪进 `run/`（不再挡别人；`--status` 看得见它在哪台跑）。
    pub fn dispatched(&mut self, host: &str) {
        self.info.host = Some(host.to_string());
        self.info.wait = None;
        let _ = write_whole(&self.running(), &self.info.render());
        let _ = fs::remove_file(self.queued());
    }

    /// 回队里：照原名再写进 `q/`（计划可能变了，例如改成只本机）。
    pub fn requeue(&mut self, plan: &Plan) -> io::Result<()> {
        self.left_host();
        let (reserve, want, p90) = (self.info.reserve.take(), self.info.want, self.info.p90);
        let wait_limit = self.info.wait_limit.take();
        self.info = TicketInfo::for_plan(self.info.name.clone(), self.info.pid, plan);
        self.info.reserve = reserve;
        self.info.p90 = p90;
        self.info.wait_limit = wait_limit;
        // 装箱照的那一份（申请照实测压过的，`State::want`）跟着号走；申请仍是上限
        self.info.want.cpus = self.info.want.cpus.min(want.cpus);
        self.info.want.mem = self.info.want.mem.min(want.mem);
        self.info.want.threads = want.threads;
        write_whole(&self.queued(), &self.info.render())?;
        let _ = fs::remove_file(self.running());
        Ok(())
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.left_host();
        let _ = fs::remove_file(self.queued());
        let _ = fs::remove_file(self.running());
    }
}

impl State {
    pub fn new(dir: PathBuf) -> State {
        State { dir }
    }

    fn q(&self) -> PathBuf {
        self.dir.join("q")
    }

    /// 装箱照的这一趟要多少：申请是上限，同类（项目 · 段名 · 命令头）近 24 小时实测够数的照实测
    ///（核取 P90 向上取整、至少 1，内存取最大，见 `status::usual`）。日志一个进程只读一回。
    pub fn want(&self, plan: &Plan) -> Want {
        let u = self.usual(plan);
        let mut w = Want::of(plan);
        if let Some(c) = u.cpus {
            w.cpus = w.cpus.min((c.ceil() as u32).max(1));
        }
        if let Some(m) = u.mem {
            w.mem = w.mem.min(m);
        }
        w.threads = u.threads.map_or(0, |t| t.min(u64::from(u32::MAX)) as u32);
        w
    }

    /// 同类（项目 · 段名 · 命令头）近 24 小时的实测（`status::usual`）。日志一个进程只读一回。
    fn usual(&self, plan: &Plan) -> crate::status::Usual {
        type Key = (PathBuf, String, Option<String>, String);
        static SEEN: std::sync::Mutex<Option<(Key, crate::status::Usual)>> =
            std::sync::Mutex::new(None);
        let project = log_project(plan);
        let key: Key = (
            self.dir.clone(),
            project.clone(),
            seg_of(plan),
            crate::plan::cmd_head(&plan.argv),
        );
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        match seen.as_ref().filter(|(k, _)| *k == key) {
            Some((_, u)) => *u,
            None => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let log = crate::status::log_tail_since(
                    &self.log_dir().join("devsched.log"),
                    now.saturating_sub(crate::status::QUEUE_WINDOW_S),
                );
                let u = crate::status::usual(&log, now, &project, key.2.as_deref(), &key.3);
                *seen = Some((key, u));
                u
            }
        }
    }

    /// 取一个号。
    pub fn take_ticket(&self, plan: &Plan) -> io::Result<Ticket> {
        fs::create_dir_all(self.q())?;
        let pid = std::process::id();
        loop {
            let ns = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let name = format!("{ns:020}.{pid}");
            let path = self.q().join(&name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let mut info = TicketInfo::for_plan(name, pid, plan);
                    info.want = self.want(plan);
                    info.p90 = self.usual(plan).run_s;
                    f.write_all(info.render().as_bytes())?;
                    return Ok(Ticket {
                        info,
                        dir: self.dir.clone(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    /// 队里排着的号（死 pid 的当场清掉）。
    pub fn tickets(&self) -> Vec<TicketInfo> {
        Self::read_tickets(&self.q())
    }

    /// 派出去在跑的号（`run/`；死 pid 的当场清掉）。
    pub fn running(&self) -> Vec<TicketInfo> {
        Self::read_tickets(&self.dir.join("run"))
    }

    fn read_tickets(dir: &Path) -> Vec<TicketInfo> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(dir) else {
            return out;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.contains(".tmp") {
                continue;
            }
            let Ok(text) = fs::read_to_string(e.path()) else {
                continue;
            };
            let Some(t) = TicketInfo::parse(&name, &text) else {
                continue;
            };
            if !pid_alive(t.pid) {
                let _ = fs::remove_file(e.path());
                continue;
            }
            out.push(t);
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// 排在 `me` 前面、还活着、也接得了这台、这一圈派得出去的号有没有。
    /// 产物目录锁此刻被别人拿着的号这一圈派不出去，不挡别人（不然一棵树等自己的锁，全队跟着干等）。
    /// 前面有号挡着本号用这台 ⇒ 为什么。两种都要它在这台的产物目录锁没被别人拿着：它在这台预留着（这台先扣它的申请连一个位，
    /// 本号装在剩下的里、且还剩一个空位才派）；或它此刻装得下这台、接得了。装不下的 · 在等锁的（预留着的也算）不挡（回填）。
    /// 预留着这台的号只在本号会推迟它时才挡（[`State::backfills`]）；普通档的先后照各项目在跑数（[`TicketInfo::ahead_given`]）。
    pub fn blocked(&self, me: &TicketInfo, view: &HostView) -> Option<String> {
        let busy = self.busy();
        let backfills = self.backfills(me, &view.host.name);
        self.tickets().iter().find_map(|t| {
            if t.name == me.name
                || !t.ahead_given(me, &busy)
                || self.waits_for_lock(t, &view.host.name)
            {
                return None;
            }
            if t.reserve.as_deref() == Some(view.host.name.as_str()) {
                // 预留它的号此刻去不了这台（only_for 没闲够之类）：留着它的位等也是白等，不挡
                if backfills || (!view.host.is_local() && !(view.goes)(t)) {
                    return None;
                }
                return (!(view.fits)(me, t.want) || !view.spare_slot)
                    .then(|| format!("留给作业 {}（它预留了该机器）", t.short()));
            }
            (view.accepts(t) && (view.fits)(t, Want::default()))
                .then(|| format!("作业 {} 排在前面，且此刻资源足够", t.short()))
        })
    }

    /// 这个号在这台的产物目录锁此刻被别人拿着（它自己的独占锁，或它上层目录上别人在编）：它这一圈在这台派不出去。
    /// 挡不挡别人 · 它的预留作不作数都只照这一处判。
    fn waits_for_lock(&self, t: &TicketInfo, host: &str) -> bool {
        t.targets.iter().any(|k| self.target_held(k, host))
            || t.under.iter().any(|k| held(&self.target_path(k, host)))
    }

    /// 排在 `me` 前面、预留着那台、预留此刻作数（产物目录锁没被别人拿着）的号申请的合计（那台先扣它们的申请）。
    /// 本号不会推迟它们（[`State::backfills`]）⇒ 不扣。
    pub fn reserved(&self, host: &str, me: &TicketInfo) -> Want {
        if self.backfills(me, host) {
            return Want::default();
        }
        let busy = self.busy();
        self.tickets()
            .iter()
            .filter(|t| {
                t.reserve.as_deref() == Some(host)
                    && t.name != me.name
                    && t.ahead_given(me, &busy)
                    && !self.waits_for_lock(t, host)
            })
            .fold(Want::default(), |a, t| a.plus(t.want))
    }

    /// 那台上派出去在跑的号申请的合计（不算 `except` 那一号）。
    pub fn claimed(&self, host: &str, except: &str) -> Want {
        self.running()
            .iter()
            .filter(|t| t.host.as_deref() == Some(host) && t.name != except)
            .fold(Want::default(), |a, t| a.plus(t.want))
    }

    /// 各项目此刻派出去在跑的号数（`run/` 里活着的号；认不出项目的合成一个，键是空串）：普通档的先后照它（[`TicketInfo::ahead_given`]）。
    pub fn busy(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for t in self.running() {
            *m.entry(t.project).or_insert(0) += 1;
        }
        m
    }

    /// 预留着 `host` 的号挡不挡 `me`、扣不扣它的申请，只在 `me` 估计会推迟它时才算：`me` 的 P90 × 1.5 仍早于那台最早腾出
    ///（那台上我们在跑的各趟 max(0, P90 − 已跑) 的最小，已跑从 `run/<号>` 写下那一刻起算）⇒ 不推迟、照派（true）。
    /// `me` 量不到时长 · 那台在跑的有一趟量不到 · 那台没有我们在跑的 ⇒ false（照预留挡、扣）。
    pub fn backfills(&self, me: &TicketInfo, host: &str) -> bool {
        let Some(mine) = me.p90 else {
            return false;
        };
        let now = SystemTime::now();
        let mut free: Option<u64> = None;
        for t in self.running() {
            if t.host.as_deref() != Some(host) || t.name == me.name {
                continue;
            }
            let Some(p) = t.p90 else {
                return false;
            };
            let ran = fs::metadata(self.dir.join("run").join(&t.name))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|at| now.duration_since(at).ok())
                .map_or(0, |d| d.as_secs());
            let left = p.saturating_sub(ran);
            free = Some(free.map_or(left, |f| f.min(left)));
        }
        free.is_some_and(|f| (mine as f64) * 1.5 < f as f64)
    }

    /// 一趟的几个产物目录在这台一起拿：每个先拿它在树里那几层上层的共享锁、再拿它自己的独占锁；
    /// 全拿到 ⇒ `Ok(Ok(锁))`，有一把拿不到 ⇒ 已拿的全放、`Ok(Err(那个目录))`。
    pub fn try_targets(
        &self,
        root: &Path,
        targets: &[PathBuf],
        host: &str,
    ) -> io::Result<Result<Vec<Lock>, PathBuf>> {
        let mut locks = Vec::new();
        for t in own_targets(targets) {
            for a in ancestors_within(root, &t) {
                match try_flock_as(&self.target_path(&target_key(&a), host), libc::LOCK_SH)? {
                    Some(l) => locks.push(l),
                    None => return Ok(Err(a)),
                }
            }
            match try_flock(&self.target_path(&target_key(&t), host))? {
                Some(l) => locks.push(l),
                None => return Ok(Err(t)),
            }
        }
        Ok(Ok(locks))
    }

    /// 产物目录锁的位置：按台分（`target/<摘要>.<台>`）——各台的树各是各的，同一台上同一个产物目录同一时刻只一趟。
    fn target_path(&self, key: &str, host: &str) -> PathBuf {
        self.dir.join("target").join(format!("{key}.{host}"))
    }

    /// 这台上这把产物目录锁此刻有人拿着吗：别人独占着它，或别人在它底下的目录上编（拿着它的共享锁）。
    /// 试拿独占锁、当场放。
    fn target_held(&self, key: &str, host: &str) -> bool {
        let p = self.target_path(key, host);
        p.exists() && !matches!(try_flock(&p), Ok(Some(_)))
    }

    fn slot_path(&self, host: &str, n: u32) -> PathBuf {
        self.dir.join("slots").join(format!("{host}.{n}"))
    }

    pub fn try_slot(&self, host: &str, n: u32) -> io::Result<Option<Lock>> {
        try_flock(&self.slot_path(host, n))
    }

    /// 这台 `slots` 个位里此刻有几个被拿着（试拿共享锁、当场放）。
    pub fn slots_used(&self, host: &str, slots: u32) -> u32 {
        (1..=slots)
            .filter(|&n| held(&self.slot_path(host, n)))
            .count() as u32
    }

    /// 那台不接新活（`drain/<台>` 在）。
    pub fn draining(&self, host: &str) -> bool {
        self.dir.join("drain").join(host).exists()
    }

    pub fn set_drain(&self, host: &str, on: bool) -> io::Result<()> {
        let p = self.dir.join("drain").join(host);
        if on {
            fs::create_dir_all(self.dir.join("drain"))?;
            fs::write(p, b"")
        } else {
            match fs::remove_file(p) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }

    /// 上回连上那台时 hello 之后收到的资源事实与那一刻。
    pub fn seen(&self, host: &str) -> Option<(devsched_wire::Facts, SystemTime)> {
        let p = self.dir.join("seen").join(host);
        let at = fs::metadata(&p).and_then(|m| m.modified()).ok()?;
        let f = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
        Some((f, at))
    }

    /// 上回连上那台的时刻（`seen/<台>` 在就有，读不读得出资源事实都算）。
    pub fn seen_at(&self, host: &str) -> Option<SystemTime> {
        fs::metadata(self.dir.join("seen").join(host))
            .and_then(|m| m.modified())
            .ok()
    }

    pub fn set_seen(&self, host: &str, f: &devsched_wire::Facts) {
        if let Ok(body) = serde_json::to_string(f) {
            let _ = write_whole(&self.dir.join("seen").join(host), &body);
        }
    }

    /// 收人锁（`admit/<台>`）：算已申请的合计 → 判门槛 → 拿位 · 产物目录锁 → 号记成派出去，这一截拿着它做完，
    /// 同一刻判同一台的几趟一个接一个，后判的算得进先判的申请。
    pub fn try_admit(&self, host: &str) -> io::Result<Option<Lock>> {
        try_flock(&self.dir.join("admit").join(host))
    }

    /// 同一台同一时刻只一趟在补装 · 删环境项（`envlock/<台>`）。
    pub fn try_env(&self, host: &str) -> io::Result<Option<Lock>> {
        try_flock(&self.dir.join("envlock").join(host))
    }

    /// 此刻有一趟在给那台补装 · 删环境项吗（试拿共享锁、当场放：几个试探之间不互相挡；
    /// 同一刻真去拿补装锁的那一趟会白失败一圈，接受）。
    pub fn env_busy(&self, host: &str) -> bool {
        held(&self.dir.join("envlock").join(host))
    }

    /// 送树锁（`send/<项目>-<树名>.<台>`）：同一台上同一棵远端树，送源码 · 环境记录 · 预热一次一趟，送完就放。
    pub fn try_send(&self, plan: &Plan, host: &str) -> io::Result<Option<Lock>> {
        let project = plan
            .project
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("_");
        try_flock(
            &self
                .dir
                .join("send")
                .join(format!("{project}-{}.{host}", plan.tree)),
        )
    }

    /// 只拿一个产物目录自己那把（测试里当「别的趟拿着它」用；调度一律经 [`State::try_targets`]）。
    #[cfg(test)]
    pub fn try_target(&self, target: &Path, host: &str) -> io::Result<Option<Lock>> {
        try_flock(&self.target_path(&target_key(target), host))
    }

    pub fn cooling(&self, host: &str) -> bool {
        self.cool_record(host).is_some()
    }

    /// 那台此刻冷着的那一份（冷到何时之后的词）；没冷着 ⇒ None。
    fn cool_record(&self, host: &str) -> Option<String> {
        let s = fs::read_to_string(self.dir.join("cool").join(host)).ok()?;
        let mut w = s.split_whitespace();
        let until = w.next()?.parse::<u64>().ok()?;
        (until > now_secs()).then(|| w.collect::<Vec<_>>().join(" "))
    }

    /// 那台此刻因远端连接不成冷着（[`State::cool_down`] 记的）。
    pub fn down(&self, host: &str) -> bool {
        self.cool_record(host).as_deref() == Some(DOWN)
    }

    /// 记下那台冷到何时（`cool/<台>`）。写不进去 ⇒ 错里带上路径。
    pub fn cool(&self, host: &str, secs: u64) -> io::Result<()> {
        self.cool_as(host, secs, "")
    }

    /// 远端连接不成：冷那台，记着是这一类（`cool/<台>` 里冷到何时之后一个词 `down`）。
    pub fn cool_down(&self, host: &str, secs: u64) -> io::Result<()> {
        self.cool_as(host, secs, DOWN)
    }

    fn cool_as(&self, host: &str, secs: u64, why: &str) -> io::Result<()> {
        let p = self.dir.join("cool").join(host);
        let body = format!("{} {why}", now_secs() + secs);
        write_whole(&p, &format!("{}\n", body.trim_end())).map_err(|e| at(&p, e))
    }

    /// 那台对这个项目、这一份台声明摘要上回对账的样子；过了 [`CAPS_TTL`] 作废（返回 None ⇒ 照旧连一次重新对）：
    /// 那台补装了 · 系统里多了什么，不能因为一份旧记录永远不连。
    pub fn env_caps(&self, host: &str, project: &str, decl: &str) -> Option<EnvCaps> {
        self.env_caps_aged(host, project, decl)
            .filter(|(_, age)| *age <= CAPS_TTL)
            .map(|(c, _)| c)
    }

    /// 同上，不管过没过 10 分钟：上回知道那台缺什么（「远端有没有一台接得了」那一问），
    /// 与另一趟正在补装时照旧记录派（调度端 `stale_caps_cover`，只给目录在记录里的项）。
    pub fn env_caps_any_age(&self, host: &str, project: &str, decl: &str) -> Option<EnvCaps> {
        self.env_caps_aged(host, project, decl).map(|(c, _)| c)
    }

    /// 一份对账结果住哪：`caps/<台>/<项目>@<台声明摘要前 16 位>`（同一项目几棵树声明不同，各记各的）。
    fn caps_path(&self, host: &str, project: &str, decl: &str) -> PathBuf {
        let d: String = decl.chars().take(CAPS_DIGEST).collect();
        self.dir
            .join("caps")
            .join(host)
            .join(format!("{project}@{d}"))
    }

    /// 那台这个项目记着的各份对账结果的文件（`<项目>@<十六进制>`；写到一半的临时文件不算）。
    fn caps_files(&self, host: &str, project: &str) -> Vec<PathBuf> {
        let Ok(rd) = fs::read_dir(self.dir.join("caps").join(host)) else {
            return Vec::new();
        };
        rd.flatten()
            .filter(|e| {
                caps_file_project(&e.file_name().to_string_lossy()).is_some_and(|p| p == project)
            })
            .map(|e| e.path())
            .collect()
    }

    /// 那台记过对账结果的项目（`--status` 列）。
    pub fn env_caps_projects(&self, host: &str) -> BTreeSet<String> {
        let Ok(rd) = fs::read_dir(self.dir.join("caps").join(host)) else {
            return BTreeSet::new();
        };
        rd.flatten()
            .filter_map(|e| caps_file_project(&e.file_name().to_string_lossy()).map(String::from))
            .collect()
    }

    /// 这个项目最近记的那一份对账结果（不管是哪一份声明的）与它多久以前记的：号的「前面挡不挡」· `--status` ·
    /// 补装锁被拿着、这一份声明没记过时照它派。
    pub fn env_caps_latest(&self, host: &str, project: &str) -> Option<(EnvCaps, Duration)> {
        self.caps_files(host, project)
            .iter()
            .filter_map(|p| read_caps(p))
            .min_by_key(|(_, age)| *age)
    }

    /// 记下的对账结果与它多久以前记的。
    pub fn env_caps_aged(
        &self,
        host: &str,
        project: &str,
        decl: &str,
    ) -> Option<(EnvCaps, Duration)> {
        read_caps(&self.caps_path(host, project, decl))
    }

    /// 记下对账结果（`caps/<台>/<项目>@<台声明摘要>`），顺手删掉这个项目一天没更新过的别的那几份。写不进去 ⇒ 错里带上路径。
    pub fn set_env_caps(&self, host: &str, project: &str, c: &EnvCaps) -> io::Result<()> {
        let p = self.caps_path(host, project, &c.decl);
        let mut body = format!("decl {}\n", c.decl);
        for n in &c.failed {
            body.push_str(&format!("fail {n}\n"));
        }
        for n in &c.later {
            body.push_str(&format!("later {n}\n"));
        }
        for n in &c.off {
            body.push_str(&format!("off {n}\n"));
        }
        for n in &c.caps {
            match c.vals.get(n) {
                Some(v) => body.push_str(&format!("cap {n} {v}\n")),
                None => body.push_str(&format!("cap {n}\n")),
            }
        }
        for d in &c.dirs {
            body.push_str(&format!("dir {d}\n"));
        }
        for (k, v) in &c.miss {
            body.push_str(&format!("miss {k}\t{}\n", v.replace('\n', " ")));
        }
        if !c.sys.is_empty() {
            body.push_str(&format!("sys {}\n", c.sys.replace('\n', " ")));
        }
        write_whole(&p, &body).map_err(|e| at(&p, e))?;
        // 旧写法（不带摘要）的那一份不再读，顺手删
        let _ = fs::remove_file(self.dir.join("caps").join(host).join(project));
        for old in self
            .caps_files(host, project)
            .into_iter()
            .filter(|o| *o != p)
        {
            let stale = fs::metadata(&old)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|a| a > CAPS_KEEP);
            if stale {
                let _ = fs::remove_file(&old);
            }
        }
        Ok(())
    }
}

/// 记对账结果的文件名里台声明摘要取前几位。
const CAPS_DIGEST: usize = 16;
/// 别的声明的对账结果一天没更新过就删（那几棵树多半不用了；再用到照常重对一回）。
const CAPS_KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// `<项目>@<十六进制>` ⇒ 项目；别的（旧写法 · 写到一半的临时文件）⇒ None。
fn caps_file_project(name: &str) -> Option<&str> {
    let (p, d) = name.rsplit_once('@')?;
    (!p.is_empty() && !d.is_empty() && d.chars().all(|c| c.is_ascii_hexdigit())).then_some(p)
}

/// 读一份对账结果与它多久以前记的。
fn read_caps(p: &Path) -> Option<(EnvCaps, Duration)> {
    let age = fs::metadata(p)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .unwrap_or_default();
    let mut c = EnvCaps::default();
    for l in fs::read_to_string(p).ok()?.lines() {
        match l.trim().split_once(' ') {
            Some(("decl", d)) => c.decl = d.to_string(),
            Some(("cap", n)) => {
                crate::environ::add_cap(&mut c.caps, &mut c.vals, n);
            }
            Some(("fail", n)) => {
                c.failed.insert(n.to_string());
            }
            Some(("dir", d)) => {
                c.dirs.insert(d.to_string());
            }
            Some(("miss", m)) => {
                if let Some((k, v)) = m.split_once('\t') {
                    c.miss.insert(k.to_string(), v.to_string());
                }
            }
            Some(("later", n)) => {
                c.later.insert(n.to_string());
            }
            Some(("off", n)) => {
                c.off.insert(n.to_string());
            }
            Some(("sys", s)) => c.sys = s.to_string(),
            _ => {}
        }
    }
    Some((c, age))
}

impl State {
    /// 那一项（装进那台的目录名）在那台的装不上记录：（连着几回, 为什么, 记了多久）。头一行不是数的当一回。
    fn env_fail_record(&self, host: &str, dir: &str) -> Option<(u32, String, Duration)> {
        let p = self.dir.join("envfail").join(host).join(dir);
        let age = fs::metadata(&p)
            .ok()?
            .modified()
            .ok()?
            .elapsed()
            .unwrap_or_default();
        let text = fs::read_to_string(&p).ok()?;
        let (times, why) = match text.split_once('\n') {
            Some((n, why)) => match n.parse::<u32>() {
                Ok(n) => (n.max(1), why.to_string()),
                Err(_) => (1, text),
            },
            None => (1, text),
        };
        Some((times, why, age))
    }

    /// 那一项上回在那台装不上、还没到再试的时刻（[`env_retry_after`]）⇒ 为什么；不然 None（该再试，或从没记过）。
    pub fn env_fail(&self, host: &str, dir: &str) -> Option<String> {
        let (times, why, age) = self.env_fail_record(host, dir)?;
        (age <= env_retry_after(times)).then_some(why)
    }

    /// 那一项在那台记过装不上（不管到没到再试的时刻）。
    pub fn env_failed_before(&self, host: &str, dir: &str) -> bool {
        self.env_fail_record(host, dir).is_some()
    }

    /// 记下那一项在那台又装不上一回（回数接着记录里的数）；`why` 为空 ⇒ 装上了，删掉记录。
    pub fn set_env_fail(&self, host: &str, dir: &str, why: &str) {
        let d = self.dir.join("envfail").join(host);
        if why.is_empty() {
            let _ = fs::remove_file(d.join(dir));
            return;
        }
        let times = self.env_fail_record(host, dir).map_or(0, |r| r.0) + 1;
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(dir), format!("{times}\n{why}"));
    }

    /// 那台名下记着的远端事实：根一换（清过 · 换了 `base` · 重启丢了）就都不作数。
    const HOST_RECORDS: &'static [&'static str] = &[
        "pushed",
        "caps",
        "envfail",
        "envrefs",
        "warm",
        "used",
        "cachesize",
        "cacheused",
        "root",
    ];

    /// 作废那台名下的远端记录（[`Self::HOST_RECORDS`]）：下一趟照常推节点 · 对账补装。只这一处。
    pub fn forget_host(&self, host: &str) {
        for d in Self::HOST_RECORDS {
            let p = self.dir.join(d).join(host);
            let _ = fs::remove_dir_all(&p);
            let _ = fs::remove_file(&p);
        }
    }

    /// 上回连上那台时它的根：`root/<台>` 一行 `<base>\t<root_id>`，修改时刻 ＝ 那一刻。
    pub fn root_record(&self, host: &str) -> Option<(String, String, SystemTime)> {
        let p = self.dir.join("root").join(host);
        let s = fs::read_to_string(&p).ok()?;
        let (base, id) = s.trim_end().split_once('\t')?;
        let t = fs::metadata(&p).and_then(|m| m.modified()).ok()?;
        Some((base.to_string(), id.to_string(), t))
    }

    /// 连那台之前：记着的根换了（`base` 跟主机表不一样），或上回连上 ＋ `wipe_after` ≤ 此刻（那台闲到点已清根）⇒ 作废那台的记录。
    /// 返回作废了没有（与为什么）。
    pub fn check_root(
        &self,
        host: &str,
        base: &str,
        wipe_after: Option<Duration>,
    ) -> Option<String> {
        let (was, _, at) = self.root_record(host)?;
        let why = if was != base {
            format!("根目录从 {was} 换成了 {base}")
        } else if wipe_after.is_some_and(|d| at + d <= SystemTime::now()) {
            "上次连接后空闲时间已超过清理根目录的时长".to_string()
        } else {
            return None;
        };
        self.forget_host(host);
        Some(why)
    }

    /// hello 之后：记下那台此刻的根；跟记着的号不一样（清过 · 重启丢了）⇒ 先作废那台的记录（刚连上的这一构建由连接器照记，`Connector::keep_pushed`）。返回作废了没有。
    pub fn note_root(&self, host: &str, base: &str, id: &str) -> bool {
        let changed = self
            .root_record(host)
            .is_some_and(|(b, was, _)| b != base || was != id);
        if changed {
            self.forget_host(host);
        }
        let d = self.dir.join("root");
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(host), format!("{base}\t{id}\n"));
        changed
    }

    /// 一趟在那台收尾：把 `root/<台>` 的修改时刻摸成此刻（清根的时长从最后用过算，同远端）。
    pub fn touch_root(&self, host: &str) {
        if let Some((base, id, _)) = self.root_record(host) {
            let _ = fs::write(self.dir.join("root").join(host), format!("{base}\t{id}\n"));
        }
    }

    /// 叫那台下一趟重新对账（补装 · 删了之后）。
    pub fn forget_env_caps(&self, host: &str) {
        let _ = fs::remove_dir_all(self.dir.join("caps").join(host));
    }

    /// 上回在那台记下的这棵树用着的项（内容, 记的时刻）。
    pub fn env_refs(&self, host: &str, project: &str, tree: &str) -> Option<(String, SystemTime)> {
        let p = self.dir.join("envrefs").join(host).join(project).join(tree);
        let m = fs::metadata(&p).and_then(|m| m.modified()).ok()?;
        Some((fs::read_to_string(&p).ok()?, m))
    }

    pub fn set_env_refs(&self, host: &str, project: &str, tree: &str, refs: &str) {
        let d = self.dir.join("envrefs").join(host).join(project);
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(tree), refs);
    }

    /// 上回在那台预热这一项时触发文件的摘要。
    pub fn warmed(&self, host: &str, project: &str, tree: &str, item: &str) -> Option<String> {
        fs::read_to_string(self.warm_path(host, project, tree, item)).ok()
    }

    pub fn set_warmed(&self, host: &str, project: &str, tree: &str, item: &str, digest: &str) {
        let p = self.warm_path(host, project, tree, item);
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = fs::write(p, digest);
    }

    fn warm_path(&self, host: &str, project: &str, tree: &str, item: &str) -> PathBuf {
        self.dir
            .join("warm")
            .join(host)
            .join(project)
            .join(tree)
            .join(item)
    }

    /// 推过这一版节点程序到那台没有。
    pub fn pushed(&self, host: &str, proto: &str) -> bool {
        self.dir.join("pushed").join(host).join(proto).exists()
    }

    pub fn set_pushed(&self, host: &str, proto: &str) {
        let d = self.dir.join("pushed").join(host);
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(proto), b"");
    }

    pub fn forget_pushed(&self, host: &str, proto: &str) {
        let _ = fs::remove_file(self.dir.join("pushed").join(host).join(proto));
    }

    /// 记下这台上这个项目的这棵远端树刚用过（`used/<台>/<项目>/<树>` 的修改时刻）。
    pub fn touch_used(&self, host: &str, project: &str, tree: &str) {
        let d = self.dir.join("used").join(host).join(project);
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(tree), b"");
    }

    /// 同 [`Self::touch_used`]，另记下它是本机哪棵树的（那棵树没了 ⇒ 那台这一份当场收）。
    pub fn touch_used_from(&self, host: &str, project: &str, tree: &str, root: &Path) {
        use std::os::unix::ffi::OsStrExt;
        let d = self.dir.join("used").join(host).join(project);
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(tree), root.as_os_str().as_bytes());
    }

    /// 记下的这一份是本机哪棵树的（没记 · 记的是空的 ⇒ None）。
    pub fn used_origin(&self, host: &str, project: &str, tree: &str) -> Option<PathBuf> {
        use std::os::unix::ffi::OsStrExt;
        let b = fs::read(self.dir.join("used").join(host).join(project).join(tree)).ok()?;
        (!b.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&b)))
    }

    /// 不再记这一份（那台已经收了）。
    pub fn forget_used(&self, host: &str, project: &str, tree: &str) {
        let _ = fs::remove_file(self.dir.join("used").join(host).join(project).join(tree));
    }

    /// 那台闲了几秒：此刻有派到它、在跑的号 ⇒ 0；不然照最后用过的那一刻离此刻多久 —— `used/<台>/` 底下最新的修改时刻
    ///（连上）与 `idle/<台>`（派到它的号上回离开 `run/`）取较新的；都没记过 ⇒ 当闲了很久。
    pub fn idle_s(&self, host: &str) -> u64 {
        if self
            .running()
            .iter()
            .any(|t| t.host.as_deref() == Some(host))
        {
            return 0;
        }
        let left = fs::metadata(self.dir.join("idle").join(host))
            .and_then(|m| m.modified())
            .ok();
        let newest = fs::read_dir(self.dir.join("used").join(host))
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|p| fs::read_dir(p.path()).into_iter().flatten().flatten())
            .filter_map(|e| e.metadata().and_then(|m| m.modified()).ok())
            .chain(left)
            .max();
        match newest {
            None => u64::MAX,
            Some(at) => SystemTime::now()
                .duration_since(at)
                .map_or(0, |d| d.as_secs()),
        }
    }

    /// 这棵远端树上回经本机用过是什么时候；没记过 ⇒ `None`（按最久没用算）。
    pub fn used_at(&self, host: &str, project: &str, tree: &str) -> Option<SystemTime> {
        fs::metadata(self.dir.join("used").join(host).join(project).join(tree))
            .and_then(|m| m.modified())
            .ok()
    }

    /// 那台各项缓存上回量到的占用（项名 → KiB）；没量过 ⇒ 空。
    pub fn cache_sizes(&self, host: &str) -> BTreeMap<String, u64> {
        fs::read_to_string(self.dir.join("cachesize").join(host))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (n, k) = l.split_once(' ')?;
                Some((n.to_string(), k.trim().parse().ok()?))
            })
            .collect()
    }

    /// 记下那台各项缓存的占用（整份换）。
    pub fn set_cache_sizes(&self, host: &str, sizes: &BTreeMap<String, u64>) -> io::Result<()> {
        let p = self.dir.join("cachesize").join(host);
        let body: String = sizes.iter().map(|(n, k)| format!("{n} {k}\n")).collect();
        write_whole(&p, &body).map_err(|e| at(&p, e))
    }

    /// 记下那台这一项缓存刚用过（`cacheused/<台>/<项名>` 的修改时刻）。
    pub fn touch_cache_used(&self, host: &str, item: &str) {
        let d = self.dir.join("cacheused").join(host);
        let _ = fs::create_dir_all(&d);
        let _ = fs::write(d.join(item), b"");
    }

    /// 那台这一项缓存上回用过是什么时候；没记过 ⇒ `None`（按最久没用算）。
    pub fn cache_used_at(&self, host: &str, item: &str) -> Option<SystemTime> {
        fs::metadata(self.dir.join("cacheused").join(host).join(item))
            .and_then(|m| m.modified())
            .ok()
    }

    /// 那台这一项缓存删了：去掉它的占用一行、用过的记录与各树对它的预热记录（下一趟照声明重新预热）。
    pub fn forget_cache(&self, host: &str, item: &str) {
        let mut sizes = self.cache_sizes(host);
        if sizes.remove(item).is_some() {
            let _ = self.set_cache_sizes(host, &sizes);
        }
        let _ = fs::remove_file(self.dir.join("cacheused").join(host).join(item));
        let warm = self.dir.join("warm").join(host);
        for p in fs::read_dir(&warm).into_iter().flatten().flatten() {
            for t in fs::read_dir(p.path()).into_iter().flatten().flatten() {
                let _ = fs::remove_file(t.path().join(item));
            }
        }
    }

    pub fn log_dir(&self) -> PathBuf {
        self.dir.join("log")
    }

    /// `log/` 下远端输出原文（`*.raw`）总量过了 `cap` ⇒ 从最旧的删到不超；`keep`（这一趟正写的）不删。
    pub fn prune_raw(&self, keep: &Path, cap: u64) {
        let Ok(rd) = fs::read_dir(self.log_dir()) else {
            return;
        };
        let mut v: Vec<(SystemTime, u64, PathBuf)> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".raw") && e.path() != keep)
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((m.modified().unwrap_or(UNIX_EPOCH), m.len(), e.path()))
            })
            .collect();
        let mut total: u64 =
            v.iter().map(|x| x.1).sum::<u64>() + fs::metadata(keep).map(|m| m.len()).unwrap_or(0);
        v.sort();
        for (_, len, p) in v {
            if total <= cap {
                break;
            }
            if fs::remove_file(&p).is_ok() {
                total -= len;
            }
        }
    }

    /// 日志一行：`时刻 台 项目 树 说明 段名 命令头`（tab 分隔；段名只有分段派的那几趟有、别的空着；
    /// 命令头照 `plan::cmd_head`，凭据一个字不记）。
    pub fn log(
        &self,
        host: &str,
        project: &str,
        tree: &str,
        what: &str,
        seg: Option<&str>,
        cmd: &str,
    ) {
        let d = self.log_dir();
        let _ = fs::create_dir_all(&d);
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(d.join("devsched.log"))
        {
            let seg = seg.unwrap_or_default();
            let _ = writeln!(
                f,
                "{}\t{host}\t{project}\t{tree}\t{what}\t{seg}\t{cmd}",
                now_secs()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Host, Way};
    use crate::testkit::TempDir;

    fn host(name: &str, local: bool) -> Host {
        Host {
            name: name.into(),
            slots: 1,
            way: if local {
                Way::Local
            } else {
                Way::Ssh(name.into())
            },
            opts: vec![],
        }
    }

    fn write_ticket(st: &State, name: &str, body: &str) {
        fs::create_dir_all(st.dir.join("q")).unwrap();
        fs::write(st.dir.join("q").join(name), body).unwrap();
    }

    fn me() -> TicketInfo {
        // 比手写的号都晚
        TicketInfo {
            name: format!("99999999999999999999.{}", std::process::id()),
            pid: std::process::id(),
            prio: false,
            local: false,
            own: false,
            project: String::new(),
            needs: BTreeSet::new(),
            want: Want::default(),
            reserve: None,
            targets: Vec::new(),
            under: Vec::new(),
            tree: String::new(),
            seg: None,
            cmd: String::new(),
            host: None,
            wait: None,
            p90: None,
            wait_limit: None,
            trip_limit: None,
        }
    }

    fn caps(xs: &[&str]) -> Option<BTreeSet<String>> {
        Some(xs.iter().map(|s| s.to_string()).collect())
    }

    /// 放下就是放了：同一个打开的描述别处还有一份（本进程这一刻 fork 出、还没 exec 的子进程攥着的那一份，这里用 dup 代替）
    /// 也不再攥着锁。
    #[test]
    fn a_dropped_lock_is_free_even_while_its_description_is_shared() {
        let t = TempDir::new("lock-shared-desc");
        let p = t.path().join("l");
        let l = try_flock(&p).unwrap().expect("拿得到");
        // SAFETY: dup 同一描述的一份 fd，判完关掉
        let other = unsafe { libc::dup(l._f.as_raw_fd()) };
        assert!(other >= 0);
        drop(l);
        let again = try_flock(&p).unwrap();
        assert!(again.is_some(), "放下了，同一描述别处还开着也不再攥着锁");
        drop(again);
        // SAFETY: 关掉上面 dup 的那一份
        unsafe { libc::close(other) };
    }

    /// 两棵树：前面那棵的号带着产物目录、那把锁被别人拿着（它这一圈派不出去）⇒ 不挡后面另一棵的本机号；锁放了 ⇒ 挡。
    #[test]
    fn ahead_ticket_waiting_for_its_target_lock_does_not_block_others() {
        if !crate::testkit::alone(
            "queue::tests::ahead_ticket_waiting_for_its_target_lock_does_not_block_others",
        ) {
            return;
        }
        let t = TempDir::new("queue-target");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        let tree_a = t.path().join("a/.build");
        write_ticket(
            &st,
            &format!("00000000000000000001.{pid}"),
            &format!("local\ntarget {}\nneeds\n", target_key(&tree_a)),
        );
        let l = host("l", true);
        let mut me = me();
        me.local = true;
        let view = || HostView {
            host: &l,
            goes: fixed(None),
            local_open_to_remote_ok: false,
            fits: Box::new(|_, _| true),
            spare_slot: true,
        };
        let elsewhere = st.try_target(&tree_a, "a").unwrap().unwrap();
        assert!(
            st.blocked(&me, &view()).is_some(),
            "别的台上拿着的锁不算这台的"
        );
        drop(elsewhere);
        let held = st.try_target(&tree_a, "l").unwrap().unwrap();
        assert!(
            !st.blocked(&me, &view()).is_some(),
            "前面那个号在等它的产物目录锁，不该挡另一棵树"
        );
        drop(held);
        assert!(
            st.blocked(&me, &view()).is_some(),
            "锁放了，它派得出去，照先后挡"
        );
        // 前面那个号要的是 .build/backend，别人独占着它的上层 .build ⇒ 它也派不出去、不挡
        let root = t.path().join("b");
        let mut ahead = me.clone();
        ahead.name = format!("00000000000000000002.{pid}");
        ahead.targets = vec![target_key(&root.join(".build/backend"))];
        ahead.under = vec![target_key(&root.join(".build"))];
        std::fs::remove_file(st.dir.join("q").join(format!("00000000000000000001.{pid}"))).unwrap();
        write_ticket(&st, &ahead.name, &ahead.render());
        assert!(st.blocked(&me, &view()).is_some(), "没人拿着，照先后挡");
        let whole = st
            .try_targets(&root, &[root.join(".build")], "l")
            .unwrap()
            .unwrap();
        assert!(
            !st.blocked(&me, &view()).is_some(),
            "它的上层被别人独占着，派不出去，不该挡"
        );
        drop(whole);
    }

    /// 装箱照实测：同类近 24 小时满 5 趟 ⇒ 号里记的核是 P90 向上取整、内存是最大；申请是上限（实测比申请大照申请）；
    /// 回队里照旧是这一份。
    #[test]
    fn the_ticket_wants_what_the_class_really_used() {
        let t = TempDir::new("queue-usual");
        let st = State::new(t.path().to_path_buf());
        let mut plan = crate::testkit::plan_in(t.path(), &["cargo", "test", "--lib"]);
        plan.cpus = 8;
        plan.mem = 12.0;
        assert_eq!(
            st.take_ticket(&plan).unwrap().info.want.cpus,
            8,
            "没有实测照申请"
        );
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let log: Vec<String> = [1.2, 1.5, 1.8, 2.1, 0.9]
            .iter()
            .map(|c| format!("{now}\tfarbox\talpha\tt\t退 0 · 等 1s · 跑 60s · 核 {c} · 内存 3.5G · 线程 {}\t\tcargo test", (c * 10.0) as u32))
            .collect();
        std::fs::create_dir_all(st.log_dir()).unwrap();
        std::fs::write(st.log_dir().join("devsched.log"), log.join("\n") + "\n").unwrap();
        // 换一个状态目录键（同一进程只读一回日志）：另起一份 State 指同一目录的别名
        let alias = t.path().join("alias");
        std::os::unix::fs::symlink(t.path(), &alias).unwrap();
        let st = State::new(alias);
        let mut tk = st.take_ticket(&plan).unwrap();
        assert_eq!((tk.info.want.cpus, tk.info.want.mem), (3, 3.5));
        assert_eq!(tk.info.want.threads, 21, "线程取实测峰值最大");
        tk.dispatched("a");
        tk.requeue(&plan).unwrap();
        assert_eq!(st.tickets()[0].want.cpus, 3, "回队里照旧照实测");
        assert_eq!(st.tickets()[0].want.threads, 21, "号里记着线程");
        plan.cpus = 2;
        plan.mem = 1.0;
        assert_eq!(
            (st.want(&plan).cpus, st.want(&plan).mem),
            (2, 1.0),
            "申请比实测小 ⇒ 照申请"
        );
    }

    /// 前面一号要 24G、那台只装得下 8G ⇒ 不挡本号要 1G（回填）；它预留着那台 ⇒ 本号要 1G 也等（剩下的装不下）；
    /// 前面一号装得下 ⇒ 挡。号里记着申请与预留。
    #[test]
    fn a_reservation_survives_a_trip_that_came_back() {
        let t = TempDir::new("queue-reserve-back");
        let st = State::new(t.path().to_path_buf());
        let plan = crate::testkit::plan_in(t.path(), &["big"]);
        let mut tk = st.take_ticket(&plan).unwrap();
        tk.set_reserve("a");
        tk.dispatched("a");
        tk.requeue(&plan).unwrap();
        let back = st.tickets().into_iter().next().unwrap();
        assert_eq!(
            back.reserve.as_deref(),
            Some("a"),
            "去那台被门槛退回来，预留还在"
        );
        assert_eq!(st.reserved("a", &back).mem, 0.0, "不算自己");
        let later = st.take_ticket(&plan).unwrap();
        assert_eq!(
            st.reserved("a", &later.info).mem,
            1.0,
            "排在后面的号要先扣它的"
        );
    }

    /// 前面一号预留着 l，可它的产物目录锁在 l 被别的趟拿着（它这一圈派不出去）⇒ 它的预留这一刻不作数：
    /// 不挡本号、`reserved` 不扣它；锁放了 ⇒ 照旧挡、照旧扣。别的台上拿着的锁不算 l 的。
    #[test]
    fn a_reservation_waiting_for_its_target_lock_neither_blocks_nor_deducts() {
        if !crate::testkit::alone(
            "queue::tests::a_reservation_waiting_for_its_target_lock_neither_blocks_nor_deducts",
        ) {
            return;
        }
        let t = TempDir::new("queue-reserve-lock");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        let tree = t.path().join("a/.build");
        write_ticket(
            &st,
            &format!("00000000000000000001.{pid}"),
            &format!(
                "req cpus=1 mem=4 disk=0\nreserve l\ntarget {}\nneeds\n",
                target_key(&tree)
            ),
        );
        let l = host("l", true);
        let mut me = me();
        me.want = Want {
            cpus: 1,
            mem: 1.0,
            disk: 0.0,
            threads: 0,
        };
        // 只剩一个空位：预留作数 ⇒ 留给它
        let view = || HostView {
            host: &l,
            goes: fixed(None),
            local_open_to_remote_ok: true,
            fits: Box::new(|_, _| true),
            spare_slot: false,
        };
        assert!(
            st.blocked(&me, &view()).is_some(),
            "没人拿着它的锁，预留作数"
        );
        assert_eq!(st.reserved("l", &me).mem, 4.0);
        let elsewhere = st.try_target(&tree, "a").unwrap().unwrap();
        assert!(
            st.blocked(&me, &view()).is_some(),
            "别的台上拿着的锁不算 l 的"
        );
        drop(elsewhere);
        let held = st.try_target(&tree, "l").unwrap().unwrap();
        assert_eq!(
            st.blocked(&me, &view()),
            None,
            "它在等自己的产物目录锁，预留不该挡全队"
        );
        assert_eq!(st.reserved("l", &me).mem, 0.0, "等锁的预留不扣");
        drop(held);
        assert!(st.blocked(&me, &view()).is_some(), "锁放了，预留照旧作数");
        assert_eq!(st.reserved("l", &me).mem, 4.0);
    }

    #[test]
    fn a_head_that_does_not_fit_only_blocks_where_it_reserved() {
        let t = TempDir::new("queue-fit");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        let head = format!("00000000000000000001.{pid}");
        write_ticket(&st, &head, "req cpus=1 mem=24 disk=0\nneeds\n");
        let a = host("a", false);
        let mut me = me();
        me.want = Want {
            cpus: 1,
            mem: 1.0,
            disk: 0.0,
            threads: 0,
        };
        // 那台此刻能给 8G（剩 10G、留 2G）
        let view = || HostView {
            host: &a,
            goes: fixed(None),
            local_open_to_remote_ok: false,
            fits: Box::new(|t: &TicketInfo, extra: Want| t.want.mem + extra.mem <= 8.0),
            spare_slot: true,
        };
        assert_eq!(st.blocked(&me, &view()), None, "装不下的不挡");
        let info = st.tickets().into_iter().next().unwrap();
        assert_eq!(info.want.mem, 24.0);
        write_ticket(&st, &head, "req cpus=1 mem=24 disk=0\nreserve a\nneeds\n");
        let why = st.blocked(&me, &view()).expect("预留着的挡");
        assert!(
            why.starts_with("留给作业 ") && why.ends_with("（它预留了该机器）"),
            "{why}"
        );
        assert_eq!(
            st.blocked(
                &me,
                &HostView {
                    host: &host("b", false),
                    ..view()
                }
            ),
            None,
            "预留的是 a，不挡 b"
        );
        // 扣掉它的申请本号装得下（预留的那一号只要 4G）：还剩不止一个空位 ⇒ 不挡；只剩一个 ⇒ 留给它
        write_ticket(&st, &head, "req cpus=1 mem=4 disk=0\nreserve a\nneeds\n");
        assert_eq!(st.blocked(&me, &view()), None);
        assert!(st
            .blocked(
                &me,
                &HostView {
                    spare_slot: false,
                    ..view()
                }
            )
            .is_some_and(|w| w.starts_with("留给作业 ")));
        write_ticket(&st, &head, "req cpus=1 mem=4 disk=0\nneeds\n");
        let why = st.blocked(&me, &view()).expect("装得下的挡");
        assert!(why.contains("排在前面，且此刻资源足够"), "{why}");
    }

    #[test]
    fn ahead_ticket_only_a_can_take_does_not_block_b() {
        let t = TempDir::new("queue");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        write_ticket(&st, &format!("00000000000000000001.{pid}"), "needs gui\n");
        let a = host("a", false);
        let b = host("b", false);
        let me = me();
        assert!(st
            .blocked(
                &me,
                &HostView {
                    host: &a,
                    goes: fixed(caps(&["gui"])),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
        assert!(!st
            .blocked(
                &me,
                &HostView {
                    host: &b,
                    goes: fixed(caps(&["tmux"])),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
        // 没见过能力的台：要能力的号不挡
        assert!(!st
            .blocked(
                &me,
                &HostView {
                    host: &b,
                    goes: fixed(None),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
    }

    #[test]
    fn ahead_ticket_both_can_take_blocks() {
        let t = TempDir::new("queue2");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        write_ticket(&st, &format!("00000000000000000001.{pid}"), "needs\n");
        let b = host("b", false);
        let me = me();
        assert!(st
            .blocked(
                &me,
                &HostView {
                    host: &b,
                    goes: fixed(None),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
        // 只本机的号不挡远端，挡本机
        fs::write(
            st.dir.join("q").join(format!("00000000000000000001.{pid}")),
            "local\nneeds\n",
        )
        .unwrap();
        assert!(!st
            .blocked(
                &me,
                &HostView {
                    host: &b,
                    goes: fixed(None),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
        let l = host("l", true);
        assert!(st
            .blocked(
                &me,
                &HostView {
                    host: &l,
                    goes: fixed(None),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
    }

    #[test]
    fn prio_goes_first_and_dead_pids_are_cleared() {
        let t = TempDir::new("queue3");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        // 晚来的插队号挡早来的普通号
        write_ticket(&st, &format!("99999999999999999999.{pid}"), "prio\nneeds\n");
        let mut early = me();
        early.name = format!("00000000000000000005.{pid}");
        let b = host("b", false);
        assert!(st
            .blocked(
                &early,
                &HostView {
                    host: &b,
                    goes: fixed(None),
                    local_open_to_remote_ok: false,
                    fits: Box::new(|_, _| true),
                    spare_slot: true,
                }
            )
            .is_some());
        // 死 pid 的号被清掉
        let dead = 0x7fff_fff0u32;
        write_ticket(&st, &format!("00000000000000000001.{dead}"), "needs\n");
        let names: Vec<String> = st.tickets().into_iter().map(|t| t.name).collect();
        assert_eq!(names, [format!("99999999999999999999.{pid}")]);
        assert!(!st
            .dir
            .join("q")
            .join(format!("00000000000000000001.{dead}"))
            .exists());
    }

    /// 派出去在跑的号（`run/<名>`，本进程的 pid ⇒ 活着）。
    fn write_running(st: &State, name: &str, body: &str) {
        fs::create_dir_all(st.dir.join("run")).unwrap();
        fs::write(st.dir.join("run").join(name), body).unwrap();
    }

    /// 普通档几个项目轮着派：a 项目在跑 1 个，a 先取的号与 b 后取的号同档排着 ⇒ b 的挡 a 的、a 的不挡 b 的；
    /// a 在跑数为 0 ⇒ 照取号先后；同项目两号照取号先后；插队档不比在跑数。
    #[test]
    fn plain_tickets_take_turns_by_project() {
        let t = TempDir::new("queue-turns");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        let b_host = host("b", false);
        let view = || HostView {
            host: &b_host,
            goes: fixed(None),
            local_open_to_remote_ok: false,
            fits: Box::new(|_, _| true),
            spare_slot: true,
        };
        let mut a = me();
        a.name = format!("00000000000000000001.{pid}");
        a.project = "a".into();
        let mut b = me();
        b.name = format!("00000000000000000002.{pid}");
        b.project = "b".into();
        write_ticket(&st, &a.name, &a.render());
        write_ticket(&st, &b.name, &b.render());
        assert!(
            st.blocked(&b, &view()).is_some(),
            "a 没在跑：照取号先后，a 挡 b"
        );
        assert_eq!(st.blocked(&a, &view()), None);
        write_running(
            &st,
            &format!("00000000000000000000.{pid}"),
            "project a\nhost b\nneeds\n",
        );
        assert_eq!(st.busy().get("a"), Some(&1));
        assert!(
            st.blocked(&a, &view()).is_some(),
            "a 在跑 1 个：b 的挡 a 的"
        );
        assert_eq!(st.blocked(&b, &view()), None, "a 的不挡 b 的");
        let busy = st.busy();
        let mut a2 = a.clone();
        a2.name = format!("00000000000000000003.{pid}");
        assert!(
            a.ahead_given(&a2, &busy) && !a2.ahead_given(&a, &busy),
            "同项目照取号先后"
        );
        let (mut pa, mut pb) = (a.clone(), b.clone());
        pa.prio = true;
        pb.prio = true;
        assert!(pa.ahead_given(&pb, &busy), "插队档不比在跑数");
        // 认不出项目的合成一个项目（键是空串）
        write_running(
            &st,
            &format!("00000000000000000009.{pid}"),
            "host b\nneeds\n",
        );
        write_running(
            &st,
            &format!("00000000000000000008.{pid}"),
            "host c\nneeds\n",
        );
        assert_eq!(st.busy().get(""), Some(&2));
    }

    /// 预留着 a 的号只在本号估计会推迟它时才挡 · 扣：a 上在跑一趟 P90 600s ⇒ P90 60s 的号不挡、`reserved` 为 0；
    /// P90 500s ⇒ 挡、扣；本号没 P90 ⇒ 挡；在跑那趟没 P90 ⇒ 挡；a 上没在跑的 ⇒ 挡。号文件 `p90` 一行写下读回、回队带着。
    #[test]
    fn a_short_ticket_goes_ahead_of_a_reservation_only_when_it_cannot_delay_it() {
        let t = TempDir::new("queue-backfill");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        let a_host = host("a", false);
        let view = || HostView {
            host: &a_host,
            goes: fixed(None),
            local_open_to_remote_ok: false,
            fits: Box::new(|_, _| true),
            spare_slot: false,
        };
        write_ticket(
            &st,
            &format!("00000000000000000001.{pid}"),
            "reserve a\nreq cpus=1 mem=4 disk=0\nneeds\n",
        );
        let mut me = me();
        me.p90 = Some(60);
        assert!(st.blocked(&me, &view()).is_some(), "a 上没在跑的 ⇒ 挡");
        assert_eq!(st.reserved("a", &me).mem, 4.0);
        let run = format!("00000000000000000000.{pid}");
        write_running(&st, &run, "host a\np90 600\nneeds\n");
        assert_eq!(st.blocked(&me, &view()), None, "60×1.5 早于 600 腾出：不挡");
        assert_eq!(st.reserved("a", &me).mem, 0.0, "也不扣");
        me.p90 = Some(500);
        assert!(st.blocked(&me, &view()).is_some(), "500×1.5 晚于腾出：挡");
        assert_eq!(st.reserved("a", &me).mem, 4.0);
        me.p90 = None;
        assert!(st.blocked(&me, &view()).is_some(), "本号没 P90 ⇒ 挡");
        me.p90 = Some(60);
        write_running(&st, &run, "host a\nneeds\n");
        assert!(st.blocked(&me, &view()).is_some(), "在跑那趟没 P90 ⇒ 挡");
        // 号文件 p90 一行写下读回、回队照带着
        let plan = crate::testkit::plan_in(t.path(), &["x"]);
        let mut tk = st.take_ticket(&plan).unwrap();
        tk.info.p90 = Some(42);
        tk.dispatched("a");
        assert_eq!(
            st.running()
                .iter()
                .find(|x| x.name == tk.info.name)
                .unwrap()
                .p90,
            Some(42)
        );
        tk.requeue(&plan).unwrap();
        assert_eq!(
            st.tickets()
                .iter()
                .find(|x| x.name == tk.info.name)
                .unwrap()
                .p90,
            Some(42),
            "回队带着"
        );
    }

    /// 位锁 · 产物目录锁：拿到的再拿拿不到、别的号拿得到、放了再拿拿得到。
    /// 在单跑它的子进程里判（[`crate::testkit::alone`]：同一进程里别的测试 fork 的子进程会攥着放了的锁）。
    #[test]
    fn slot_and_target_locks_exclude_each_other() {
        if !crate::testkit::alone("queue::tests::slot_and_target_locks_exclude_each_other") {
            return;
        }
        let t = TempDir::new("queue4");
        let st = State::new(t.path().to_path_buf());
        let l1 = st.try_slot("a", 1).unwrap();
        assert!(l1.is_some());
        assert!(st.try_slot("a", 1).unwrap().is_none());
        assert!(st.try_slot("a", 2).unwrap().is_some());
        drop(l1);
        assert!(st.try_slot("a", 1).unwrap().is_some(), "放了的位再拿拿得到");
        let tl = st.try_target(Path::new("/x/target"), "a").unwrap();
        assert!(tl.is_some());
        assert!(st
            .try_target(Path::new("/x/target"), "a")
            .unwrap()
            .is_none());
        assert!(st
            .try_target(Path::new("/y/target"), "a")
            .unwrap()
            .is_some());
        assert!(
            st.try_target(Path::new("/x/target"), "b")
                .unwrap()
                .is_some(),
            "另一台上的同一个产物目录各是各的"
        );
    }

    /// 复现：同一进程里别的线程不停起子进程（像同一份测试二进制里并行的 git · ssh 测试）时，锁那一条照样成立。
    /// （那一条要是在这个进程里直接判，这里必红：放了的位被 fork 出的子进程攥着。）
    #[test]
    fn lock_sequence_holds_while_the_process_keeps_forking() {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let forkers: Vec<_> = (0..8)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                })
            })
            .collect();
        let r = std::panic::catch_unwind(|| {
            for _ in 0..20 {
                crate::testkit::run_alone("queue::tests::slot_and_target_locks_exclude_each_other");
            }
        });
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for f in forkers {
            let _ = f.join();
        }
        assert!(r.is_ok());
    }

    /// 那台闲了多久从派到它的号离开 run/（收尾 · 回队里）那一刻算，不从上一趟连上（`used/`）算。
    #[test]
    fn idle_counts_from_the_last_trip_leaving_the_host() {
        let t = TempDir::new("queue-idle");
        let st = State::new(t.path().to_path_buf());
        st.touch_used_from("k", "p", "w", t.path());
        let used = st.dir.join("used/k/p/w");
        let two_hours_ago = SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
        let backdate = || {
            fs::File::options()
                .write(true)
                .open(&used)
                .unwrap()
                .set_modified(two_hours_ago)
                .unwrap()
        };
        backdate();
        assert!(st.idle_s("k") >= 2 * 3600 - 60, "只连过、没人跑完");
        let argv = ["true".to_string()];
        let (plan, _) =
            crate::plan::make_plan(&[], t.path(), &argv, &Vars::new(), &Default::default());
        let mut tk = st.take_ticket(&plan).unwrap();
        tk.dispatched("k");
        assert_eq!(st.idle_s("k"), 0, "在跑");
        drop(tk);
        assert!(st.idle_s("k") < 60, "刚收尾：{}", st.idle_s("k"));
        assert!(st.idle_s("other") == u64::MAX, "别的台不跟着");
        // 回队里同样算刚离开
        let t2 = TempDir::new("queue-idle2");
        let st2 = State::new(t2.path().to_path_buf());
        let mut tk = st2.take_ticket(&plan).unwrap();
        tk.dispatched("k");
        tk.requeue(&plan).unwrap();
        assert!(st2.idle_s("k") < 60, "回队里：{}", st2.idle_s("k"));
    }

    /// 一位的远端台：前面的号预留着它、此刻去不了它（`goes` 判否）⇒ 不挡本号；去得了 ⇒ 照旧挡。
    #[test]
    fn reserving_ticket_that_cannot_go_there_does_not_block() {
        if !crate::testkit::alone(
            "queue::tests::reserving_ticket_that_cannot_go_there_does_not_block",
        ) {
            return;
        }
        let t = TempDir::new("queue-reserve-goes");
        let st = State::new(t.path().to_path_buf());
        let pid = std::process::id();
        write_ticket(
            &st,
            &format!("00000000000000000001.{pid}"),
            "req cpus=1 mem=1 disk=0\nreserve k\nneeds\n",
        );
        let k = host("k", false);
        let me = me();
        let view = |goes: bool| HostView {
            host: &k,
            goes: Box::new(move |_| goes),
            local_open_to_remote_ok: false,
            fits: Box::new(|_, _| true),
            spare_slot: false,
        };
        assert_eq!(
            st.blocked(&me, &view(false)),
            None,
            "它去不了这台，预留不挡"
        );
        assert!(
            st.blocked(&me, &view(true)).is_some(),
            "去得了 ⇒ 照旧留给它"
        );
    }

    /// `--status` 列的申请跟着眼下管着它的时限：排着 ⇒ 排队上限；派出去 ⇒ 整趟时限；回队里 ⇒ 又是排队上限。都经号文件读回来。
    #[test]
    fn the_listed_request_carries_the_limit_in_force() {
        let t = TempDir::new("queue-limit");
        let st = State::new(t.path().to_path_buf());
        let argv = ["true".to_string()];
        let (plan, _) =
            crate::plan::make_plan(&[], t.path(), &argv, &Vars::new(), &Default::default());
        let mut tk = st.take_ticket(&plan).unwrap();
        let name = tk.info.name.clone();
        let mine = |v: Vec<TicketInfo>| v.into_iter().find(|x| x.name == name).unwrap();
        assert_eq!(mine(st.tickets()).req_words(), "cpus=1 mem=1 disk=0");
        tk.set_wait_limit("排队上限 60 秒（申请）");
        assert_eq!(
            mine(st.tickets()).req_words(),
            "cpus=1 mem=1 disk=0 · 排队上限 60 秒（申请）"
        );
        tk.dispatched("a");
        tk.set_trip_limit("时限 7200 秒（默认）");
        assert_eq!(
            mine(st.running()).req_words(),
            "cpus=1 mem=1 disk=0 · 时限 7200 秒（默认）"
        );
        tk.requeue(&plan).unwrap();
        assert_eq!(
            mine(st.tickets()).req_words(),
            "cpus=1 mem=1 disk=0 · 排队上限 60 秒（申请）"
        );
    }

    /// 号的一生：排着在 q/（带树 · 命令 · 在等什么）；派出去改名进 run/、带台；回队里回 q/；收尾两处都没了。
    #[test]
    fn dispatched_ticket_moves_to_run_and_back() {
        let t = TempDir::new("queue-run");
        let st = State::new(t.path().to_path_buf());
        let argv = ["sh".to_string(), "-c".into(), "echo\na".into()];
        let (plan, _) =
            crate::plan::make_plan(&[], t.path(), &argv, &Vars::new(), &Default::default());
        let mut tk = st.take_ticket(&plan).unwrap();
        let name = tk.info.name.clone();
        let q = st.dir.join("q").join(&name);
        let run = st.dir.join("run").join(&name);
        let mine = |v: Vec<TicketInfo>| v.into_iter().find(|x| x.name == name);
        tk.set_wait("a：冷着");
        let w = mine(st.tickets()).expect("排着的在 q/");
        assert_eq!(w.cmd, "sh -c echo a", "命令一行，换行折成空格");
        assert_eq!(w.tree, crate::plan::tree_label(&plan.root, &plan.tree));
        assert_eq!(w.wait.as_deref(), Some("a：冷着"));
        assert_eq!(w.host, None);
        tk.dispatched("a");
        assert!(!q.exists() && run.exists());
        assert!(mine(st.tickets()).is_none(), "派出去的不在队里、不挡别人");
        let r = mine(st.running()).expect("派出去的在 run/");
        assert_eq!(r.host.as_deref(), Some("a"));
        assert_eq!(r.cmd, "sh -c echo a");
        tk.requeue(&plan).unwrap();
        assert!(q.exists() && !run.exists());
        assert_eq!(mine(st.tickets()).unwrap().host, None);
        tk.dispatched("b");
        drop(tk);
        assert!(!q.exists() && !run.exists(), "收尾两处都删");
        let dead = 0x7fff_fff0u32;
        write_ticket(&st, "00000000000000000002.1", "needs\n");
        fs::rename(
            st.dir.join("q/00000000000000000002.1"),
            st.dir.join(format!("q/00000000000000000002.{dead}")),
        )
        .unwrap();
        fs::create_dir_all(st.dir.join("run")).unwrap();
        fs::write(
            st.dir
                .join("run")
                .join(format!("00000000000000000001.{dead}")),
            "host a\nneeds\n",
        )
        .unwrap();
        assert!(st.running().is_empty(), "死 pid 的派出去的号清掉");
        assert!(!st
            .dir
            .join("run")
            .join(format!("00000000000000000001.{dead}"))
            .exists());
    }

    #[test]
    fn drain_marks_and_unmarks_a_host() {
        let t = TempDir::new("queue-drain");
        let st = State::new(t.path().to_path_buf());
        assert!(!st.draining("a"));
        st.set_drain("a", true).unwrap();
        assert!(st.draining("a"));
        assert!(!st.draining("b"));
        st.set_drain("a", false).unwrap();
        assert!(!st.draining("a"));
        st.set_drain("a", false).unwrap();
    }

    /// 位用了几个：试拿锁拿不到的个数；数过之后照样拿得到。
    #[test]
    fn slots_in_use_are_counted_without_taking_them() {
        if !crate::testkit::alone("queue::tests::slots_in_use_are_counted_without_taking_them") {
            return;
        }
        let t = TempDir::new("queue-used");
        let st = State::new(t.path().to_path_buf());
        assert_eq!(st.slots_used("a", 3), 0);
        let l2 = st.try_slot("a", 2).unwrap().unwrap();
        assert_eq!(st.slots_used("a", 3), 1);
        assert_eq!(st.slots_used("b", 3), 0);
        drop(l2);
        assert_eq!(st.slots_used("a", 3), 0);
        assert!(st.try_slot("a", 2).unwrap().is_some(), "数的那一下不留锁");
    }

    #[test]
    fn seen_facts_round_trip() {
        let t = TempDir::new("queue-seen");
        let st = State::new(t.path().to_path_buf());
        assert!(st.seen("a").is_none());
        let f = devsched_wire::Facts {
            mem: Some(1024),
            disk: Some(5000),
            jobs: 2,
            ..Default::default()
        };
        st.set_seen("a", &f);
        let (g, at) = st.seen("a").unwrap();
        assert_eq!(g, f);
        assert!(at.elapsed().unwrap_or_default() < Duration::from_secs(60));
    }

    /// 记下的能力过了 10 分钟不作数（挑台照旧连一次重对），但「上回知道它缺什么」照样读得到（fallback 照它算）。
    #[test]
    fn stale_caps_are_still_known_for_what_they_lack() {
        let t = TempDir::new("queue-stale");
        let st = State::new(t.path().to_path_buf());
        st.set_env_caps(
            "a",
            "p",
            &EnvCaps {
                decl: "d".into(),
                caps: caps(&["x"]).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        let f = fs::File::options()
            .write(true)
            .open(st.dir.join("caps/a/p@d"))
            .unwrap();
        f.set_modified(SystemTime::now() - CAPS_TTL - Duration::from_secs(5))
            .unwrap();
        assert_eq!(st.env_caps("a", "p", "d"), None);
        assert_eq!(
            st.env_caps_any_age("a", "p", "d").unwrap().caps,
            caps(&["x"]).unwrap()
        );
    }

    /// 一个项目几份声明各记各的；最近记的那份照时刻挑；别的声明一天没更新过的，记新的一份时删掉。
    #[test]
    fn caps_records_are_kept_per_declaration() {
        let t = TempDir::new("queue-caps-decl");
        let st = State::new(t.path().to_path_buf());
        let rec = |d: &str, c: &str| EnvCaps {
            decl: d.into(),
            caps: caps(&[c]).unwrap(),
            ..Default::default()
        };
        fs::create_dir_all(st.dir.join("caps/a")).unwrap();
        fs::write(st.dir.join("caps/a/p"), "decl aa\n").unwrap();
        st.set_env_caps("a", "p", &rec("aa", "x")).unwrap();
        assert!(!st.dir.join("caps/a/p").exists(), "旧写法那一份删了");
        let age = |d: &str, s: u64| {
            fs::File::options()
                .write(true)
                .open(st.dir.join(format!("caps/a/p@{d}")))
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(s))
                .unwrap()
        };
        age("aa", 60);
        st.set_env_caps("a", "p", &rec("bb", "y")).unwrap();
        assert_eq!(st.env_caps("a", "p", "aa"), Some(rec("aa", "x")));
        assert_eq!(st.env_caps("a", "p", "bb"), Some(rec("bb", "y")));
        assert_eq!(st.env_caps_latest("a", "p").unwrap().0, rec("bb", "y"));
        assert_eq!(st.env_caps_projects("a"), ["p".to_string()].into());
        age("aa", 2 * 24 * 3600);
        st.set_env_caps("a", "p", &rec("bb", "z")).unwrap();
        assert_eq!(
            st.env_caps_any_age("a", "p", "aa"),
            None,
            "一天没更新的别的那份删了"
        );
    }

    /// 能力记录里报了值的能力写成 `cap <能力> <值>`，读回来值还在；只有名字的旧行读出来有能力、没有值。
    #[test]
    fn caps_records_keep_reported_values() {
        let t = TempDir::new("queue-caps-vals");
        let st = State::new(t.path().to_path_buf());
        let c = EnvCaps {
            decl: "dd".into(),
            caps: caps(&["tv", "plain"]).unwrap(),
            vals: [("tv".to_string(), "3.6".to_string())].into(),
            ..Default::default()
        };
        st.set_env_caps("a", "p", &c).unwrap();
        assert_eq!(st.env_caps("a", "p", "dd"), Some(c));
        let f = st.dir.join("caps/a/p@ee");
        fs::write(&f, "decl ee\ncap tv\n").unwrap();
        let old = st.env_caps("a", "p", "ee").unwrap();
        assert!(old.caps.contains("tv") && old.vals.is_empty(), "{old:?}");
    }

    #[test]
    fn ticket_file_life() {
        let t = TempDir::new("queue5");
        let st = State::new(t.path().to_path_buf());
        let (plan, _) = crate::plan::make_plan(
            &[],
            t.path(),
            &["true".to_string()],
            &Vars::new(),
            &Default::default(),
        );
        let tk = st.take_ticket(&plan).unwrap();
        let p = st.dir.join("q").join(&tk.info.name);
        assert!(fs::read_to_string(&p).unwrap().contains("local"));
        drop(tk);
        assert!(!p.exists());
        st.cool("a", 60).unwrap();
        assert!(st.cooling("a"));
        assert!(!st.cooling("b"));
        let c = EnvCaps {
            decl: "d1".into(),
            failed: Default::default(),
            caps: caps(&["gui"]).unwrap(),
            vals: Default::default(),
            dirs: ["gui-0123456789ab".to_string()].into_iter().collect(),
            miss: [(
                "tmuxnew".to_string(),
                "探针 `tmux -V` 退 127：sh: tmux: not found".to_string(),
            )]
            .into_iter()
            .collect(),
            sys: "Rocky Linux 8.10 · glibc 2.28".into(),
            later: ["later1".to_string()].into_iter().collect(),
            off: ["off1".to_string()].into_iter().collect(),
        };
        st.set_env_caps("a", "p", &c).unwrap();
        assert_eq!(st.env_caps("a", "p", "d1"), Some(c.clone()));
        assert_eq!(st.env_caps("a", "q", "d1"), None, "照项目各记各的");
        let f = EnvCaps {
            failed: ["x".to_string()].into_iter().collect(),
            ..c
        };
        st.set_env_caps("a", "p", &f).unwrap();
        assert_eq!(st.env_caps("a", "p", "d1"), Some(f));
        st.set_env_fail("a", "x-1", "退 3");
        assert_eq!(st.env_fail("a", "x-1").as_deref(), Some("退 3"));
        st.set_env_fail("a", "x-1", "");
        assert_eq!(st.env_fail("a", "x-1"), None);
        assert!(!st.env_failed_before("a", "x-1"));
        // 头一行不是回数的（只写着为什么）当连着一回
        fs::create_dir_all(st.dir.join("envfail/a")).unwrap();
        fs::write(st.dir.join("envfail/a/x-2"), "退 3").unwrap();
        assert_eq!(st.env_fail("a", "x-2").as_deref(), Some("退 3"));
        st.set_env_fail("a", "x-2", "退 4");
        assert_eq!(
            fs::read_to_string(st.dir.join("envfail/a/x-2")).unwrap(),
            "2\n退 4"
        );
        let h = Duration::from_secs(3600);
        assert_eq!(
            [1, 2, 3, 5, 6, 40].map(env_retry_after),
            [h, h * 2, h * 4, h * 16, h * 24, h * 24],
            "1 · 2 · 4 … 小时，顶 24 小时"
        );
        st.forget_env_caps("a");
        assert_eq!(st.env_caps("a", "p", "d1"), None);
    }

    /// 那台的根换了（换了 base · 到点清过 · 号对不上）⇒ 那台名下的远端记录一起作废，别的台的不动；刚推的这一版照记。
    #[test]
    fn host_records_follow_the_root() {
        let t = TempDir::new("queue-root");
        let st = State::new(t.path().to_path_buf());
        let seed = |h: &str| {
            st.set_pushed(h, "old");
            st.touch_used(h, "p", "w");
            st.set_env_caps(
                h,
                "p",
                &EnvCaps {
                    decl: "d".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        };
        seed("a");
        seed("b");
        assert!(!st.note_root("a", "/r", "id1"), "头一回只记下");
        assert_eq!(st.check_root("a", "/r", None), None);
        assert!(st.pushed("a", "old"));
        // 换了 base
        assert!(st.check_root("a", "/r2", None).unwrap().contains("/r2"));
        assert!(!st.pushed("a", "old") && st.used_at("a", "p", "w").is_none());
        assert_eq!(st.env_caps("a", "p", "d"), None);
        assert!(st.root_record("a").is_none());
        assert!(
            st.pushed("b", "old") && st.env_caps("b", "p", "d").is_some(),
            "别的台不动"
        );
        // 闲过清根的时长
        seed("a");
        st.note_root("a", "/r", "id1");
        assert_eq!(
            st.check_root("a", "/r", Some(Duration::from_secs(3600))),
            None
        );
        assert!(st.check_root("a", "/r", Some(Duration::ZERO)).is_some());
        assert!(!st.pushed("a", "old"));
        // hello 报的号变了
        seed("a");
        st.note_root("a", "/r", "id1");
        assert!(st.note_root("a", "/r", "id2"));
        assert!(!st.pushed("a", "old") && st.env_caps("a", "p", "d").is_none());
        assert_eq!(st.root_record("a").unwrap().1, "id2");
    }
}
