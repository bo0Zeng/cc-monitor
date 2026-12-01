//! `devsched --status [--json]`：只读状态目录与主机表，说队里每个号在干什么、每台怎么样、卡没卡住。
//! 不连远端、不重算挑台：号在等什么照调度那一圈写进号里的抄（`queue`），台的资源事实照上回连上时记下的报。
//! 文字给人看，JSON 给以后的界面读（调度逻辑不搬过去）。

use crate::config::Host;
use crate::dispatch::STUCK_AFTER;
use crate::queue::{State, TicketInfo};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime};

/// 队里一个号。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TicketRow {
    pub id: String,
    pub pid: u32,
    pub project: String,
    pub tree: String,
    /// 分段派的哪一段
    pub seg: Option<String>,
    pub cmd: String,
    /// 跑在哪台；排着 ⇒ None
    pub host: Option<String>,
    /// 排着：调度上一圈说的在等什么
    pub wait: Option<String>,
    /// 从取号起过了多少秒
    pub age_s: u64,
    /// 跑着：交出作业起过了多少秒
    pub run_s: Option<u64>,
    pub prio: bool,
    pub local: bool,
    pub needs: BTreeSet<String>,
    /// 申请（申请词：核 · 内存 · 盘）
    pub req: String,
    /// 预留着的那一台
    pub reserve: Option<String>,
}

/// 那台对一个项目上回对账的样子。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EnvRow {
    pub project: String,
    pub caps: BTreeSet<String>,
    /// 装不上的项（目录名）
    pub failed: BTreeSet<String>,
    pub age_s: u64,
    /// 过了 10 分钟：下一趟连上会重对
    pub stale: bool,
}

/// 本机今天写盘（字节）：写了多少 · 预算 · 各项目（照每趟本机作业记下的，从大到小）· 调度外（今天写的 − 各项目合计）。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WritesToday {
    /// 量不到 ⇒ None
    pub written: Option<u64>,
    /// G/天
    pub budget_g: f64,
    pub by_project: Vec<(String, u64)>,
    pub outside: Option<u64>,
}

impl WritesToday {
    fn of(state: &State, budget_g: f64, written: Option<u64>) -> WritesToday {
        let mut by_project: Vec<(String, u64)> =
            crate::wbudget::jobs_today(&state.dir).into_iter().collect();
        by_project.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let ours: u64 = by_project.iter().map(|(_, b)| b).sum();
        WritesToday {
            written,
            budget_g,
            outside: written.map(|w| w.saturating_sub(ours)),
            by_project,
        }
    }

    /// 写得最多的那一份（项目或调度外）。
    fn top(&self) -> Option<(String, u64)> {
        self.by_project
            .iter()
            .cloned()
            .chain(self.outside.map(|o| ("调度外".to_string(), o)))
            .max_by_key(|(_, b)| *b)
    }
}

/// 一台。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HostRow {
    pub name: String,
    pub local: bool,
    pub slots: u32,
    pub used: u32,
    pub draining: bool,
    pub cooling: bool,
    /// 资源事实是多少秒以前的（本机当场量 ⇒ 0；远端从没连上过 ⇒ None）
    pub seen_s: Option<u64>,
    /// 连上过、记下的资源事实却读不出（节点换过版本，帧形变了）
    pub facts_unreadable: bool,
    pub mem_mib: Option<u64>,
    pub psi: Option<f64>,
    pub disk_mib: Option<u64>,
    /// io 压力（百分数）
    pub io: Option<f64>,
    /// 内存盘里我们占了多少（MiB；节点没报 ⇒ None）
    pub ramdisk_used: Option<u64>,
    /// 内存盘上限（MiB）：节点报的生效上限，没报 ⇒ 主机表 `ramdisk` 的
    pub ramdisk_max: Option<u64>,
    /// 根所在文件系统上配额剩多少（MiB；没配额 · 读不到 ⇒ None）
    pub disk_quota: Option<u64>,
    /// 根目录合计占用（MiB）
    pub root_used: Option<u64>,
    /// 各项目占用（MiB）
    pub projects: Vec<devsched_wire::ProjectUse>,
    /// 占用是多少秒以前量的
    pub usage_s: Option<u64>,
    /// 本机今天写盘（本机那一行写了 `write_budget` 才有）
    pub writes: Option<WritesToday>,
    /// 超线的那几句
    pub over: Vec<String>,
    /// 合好的收场触发（主机表 `on=` 盖过缺省）
    pub on: String,
    pub jobs: Option<u64>,
    /// 我们在那台已申请的核 · 内存（G）合计（派出去在跑的号）
    pub claimed_cpus: u32,
    pub claimed_mem: f64,
    pub env: Vec<EnvRow>,
    /// 核从哪来（远端，节点报的）：量到的 · 主机表 `max_cpus` · 整台在线 · 亲和集合 · 节点所在的 cgroup 与各级限额
    pub cores: Option<CoreOrigin>,
}

/// 那台的核数从哪来：各样照节点报的原样，不下结论。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CoreOrigin {
    pub measured: Option<u64>,
    pub table: Option<i64>,
    pub online: Option<u64>,
    pub affinity: Option<String>,
    pub cgroup: Option<String>,
    pub levels: Vec<devsched_wire::CgLevel>,
}

/// 卡住：有空位而队头排了超过 [`STUCK_AFTER`] 还没派出去。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Stuck {
    pub id: String,
    pub age_s: u64,
    pub wait: Option<String>,
    /// 此刻有空位的台
    pub free: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    pub tickets: Vec<TicketRow>,
    pub hosts: Vec<HostRow>,
    pub stuck: Option<Stuck>,
    pub queue24h: Queue24h,
}

/// 「近 24 小时排队」看多久以前的。
pub const QUEUE_WINDOW_S: u64 = 24 * 3600;
/// 排过这么久的另数一列。
pub const LONG_WAIT_S: u64 = 15 * 60;
/// 没段名的那几趟归这一行。
pub const NO_SEG: &str = "非分段";

/// 一组派出去跑完的趟：趟数 · 排队中位 · 最长 · 排过 [`LONG_WAIT_S`] 的趟数（秒）。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WaitRow {
    pub key: String,
    pub trips: u64,
    pub median_s: u64,
    pub max_s: u64,
    pub over_long: u64,
    /// 说明里带「送 Ms」的那几趟的送源码中位（秒）；没有这样的趟 ⇒ None。
    pub send_median_s: Option<u64>,
    /// 那几趟的送源码中位 ÷（它们的排队中位 ＋ 跑的中位），百分数取整；没有 ⇒ None。
    pub send_share_pct: Option<u64>,
}

/// 一趟派出去跑完的：排了几秒 · 送源码几秒（说明里有才有）· 跑了几秒（读不出 ⇒ 0）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TripTimes {
    waited: u64,
    sent: Option<u64>,
    ran: u64,
}

/// 近 24 小时排队：按段、按台。
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Queue24h {
    pub by_seg: Vec<WaitRow>,
    pub by_host: Vec<WaitRow>,
}

/// 日志一行（`时刻 台 项目 树 说明[ 段名]`）若是派出去跑完的一趟（说明 `[本机 · ]退 <码> · 等 <N>s …`）
/// ⇒ (时刻, 台, 段名, 几段时长)。说明里 `等` 之后的几格（`送 Ms` 可有可无 · `跑 Ks`）照格名认，不照位置。
fn trip_of(line: &str) -> Option<(u64, &str, Option<&str>, TripTimes)> {
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() < 5 {
        return None;
    }
    let at: u64 = f[0].parse().ok()?;
    let what = f[4].strip_prefix("本机 · ").unwrap_or(f[4]);
    let (_, after) = what.strip_prefix("退 ")?.split_once(" · 等 ")?;
    let waited: u64 = after.split_once('s')?.0.parse().ok()?;
    let cell = |name: &str| -> Option<u64> {
        after
            .split(" · ")
            .find_map(|c| c.strip_prefix(name)?.strip_suffix('s')?.parse().ok())
    };
    let seg = f.get(5).map(|s| s.trim()).filter(|s| !s.is_empty());
    Some((
        at,
        f[1],
        seg,
        TripTimes {
            waited,
            sent: cell("送 "),
            ran: cell("跑 ").unwrap_or(0),
        },
    ))
}

/// 排好序取中位（偶数个取靠前那个）。
fn median(v: &mut [u64]) -> u64 {
    v.sort_unstable();
    v[(v.len() - 1) / 2]
}

fn wait_rows(m: BTreeMap<String, Vec<TripTimes>>) -> Vec<WaitRow> {
    m.into_iter()
        .map(|(key, trips)| {
            let mut v: Vec<u64> = trips.iter().map(|t| t.waited).collect();
            let median_s = median(&mut v);
            // 送源码只数带「送」的那几趟，占比也照那几趟的排队 · 跑算
            let sent: Vec<&TripTimes> = trips.iter().filter(|t| t.sent.is_some()).collect();
            let (send_median_s, send_share_pct) = if sent.is_empty() {
                (None, None)
            } else {
                let s = median(&mut sent.iter().filter_map(|t| t.sent).collect::<Vec<_>>());
                let w = median(&mut sent.iter().map(|t| t.waited).collect::<Vec<_>>());
                let r = median(&mut sent.iter().map(|t| t.ran).collect::<Vec<_>>());
                (Some(s), (w + r > 0).then(|| s * 100 / (w + r)))
            };
            WaitRow {
                key,
                trips: v.len() as u64,
                median_s,
                max_s: v[v.len() - 1],
                over_long: v.iter().filter(|w| **w > LONG_WAIT_S).count() as u64,
                send_median_s,
                send_share_pct,
            }
        })
        .collect()
}

/// 同类的趟满这么多才照实测装箱，不够照申请。
pub const USUAL_MIN: usize = 5;

/// 同类（段名 ＋ 命令头）近 [`QUEUE_WINDOW_S`] 派出去跑完的趟的实测：核取 P90，内存（G）与线程取最大；
/// 带了那一样的趟满 [`USUAL_MIN`] 才有那一样。实测写在收尾那一行说明里（` · 核 <x> · 内存 <y>G`）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Usual {
    pub cpus: Option<f64>,
    pub mem: Option<f64>,
    /// 线程峰值（取最大）
    pub threads: Option<u64>,
    /// 跑的时长 P90（秒，收尾行的「跑 Ns」）
    pub run_s: Option<u64>,
}

/// 收尾那一行说明里带的实测：(核, 内存 G, 线程)。
fn measured(what: &str) -> (Option<f64>, Option<f64>, Option<u64>) {
    let num = |key: &str, unit: &str| {
        what.split(" · ")
            .find_map(|p| p.strip_prefix(key)?.strip_suffix(unit)?.parse::<f64>().ok())
    };
    (
        num("核 ", ""),
        num("内存 ", "G"),
        num("线程 ", "").map(|t| t as u64),
    )
}

/// 照日志算同类（同一个项目、段名、命令头）的实测（见 [`Usual`]）。`seg` 空 ⇒ 不是分段派的那一类；`head` 是日志里的命令头。
pub fn usual(log: &str, now_s: u64, project: &str, seg: Option<&str>, head: &str) -> Usual {
    let since = now_s.saturating_sub(QUEUE_WINDOW_S);
    let (mut cpus, mut mems, mut threads, mut runs) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::<u64>::new());
    for line in log.lines() {
        let Some((at, _, s, times)) = trip_of(line) else {
            continue;
        };
        let f: Vec<&str> = line.split('\t').collect();
        if at < since || at > now_s || !same_class(&f, s, project, seg, head) {
            continue;
        }
        let (c, m, t) = measured(f[4]);
        cpus.extend(c);
        mems.extend(m);
        threads.extend(t);
        runs.push(times.ran);
    }
    cpus.sort_by(f64::total_cmp);
    runs.sort_unstable();
    Usual {
        cpus: (cpus.len() >= USUAL_MIN).then(|| cpus[(cpus.len() * 9).div_ceil(10) - 1]),
        mem: (mems.len() >= USUAL_MIN).then(|| mems.iter().copied().fold(0.0, f64::max)),
        threads: (threads.len() >= USUAL_MIN).then(|| threads.iter().copied().max().unwrap_or(0)),
        run_s: (runs.len() >= USUAL_MIN).then(|| runs[(runs.len() * 9).div_ceil(10) - 1]),
    }
}

/// 日志一行（`f` 是按 tab 切开的几列，`s` 是它的段名）跟这一类是不是同类：同项目 · 同段名 · 同命令头。
/// 装箱照实测（[`usual`]）与派回上回那台（[`last_host`]）都照这一处认。
fn same_class(f: &[&str], s: Option<&str>, project: &str, seg: Option<&str>, head: &str) -> bool {
    s == seg && f[2] == project && f.get(6).map(|h| h.trim()) == Some(head)
}

/// 同类（[`same_class`]）· 同树上回派出去跑完的远端（说明 `退 <码> · 等 …`；本机那一支以「本机 · 」起头，不算）：
/// 日志里最近的一行的台；没有 ⇒ None。
pub fn last_host<'a>(
    log: &'a str,
    project: &str,
    tree: &str,
    seg: Option<&str>,
    head: &str,
) -> Option<&'a str> {
    log.lines().rev().find_map(|line| {
        let (_, host, s, _) = trip_of(line)?;
        let f: Vec<&str> = line.split('\t').collect();
        (f[4].starts_with("退 ") && f[3] == tree && same_class(&f, s, project, seg, head))
            .then_some(host)
    })
}

/// 照日志算 `now_s` 往前 [`QUEUE_WINDOW_S`] 之内派出去跑完的趟的排队。
pub fn queue_stats(log: &str, now_s: u64) -> Queue24h {
    let since = now_s.saturating_sub(QUEUE_WINDOW_S);
    let (mut seg, mut host) = (BTreeMap::new(), BTreeMap::new());
    for (at, h, s, w) in log.lines().filter_map(trip_of) {
        if at < since || at > now_s {
            continue;
        }
        seg.entry(s.unwrap_or(NO_SEG).to_string())
            .or_insert_with(Vec::new)
            .push(w);
        host.entry(h.to_string()).or_insert_with(Vec::new).push(w);
    }
    Queue24h {
        by_seg: wait_rows(seg),
        by_host: wait_rows(host),
    }
}

/// 日志的尾部：从文件末往前一块一块读，读到一块的头一整行已在 `since` 以前为止（日志按时刻追加）。
pub(crate) fn log_tail_since(path: &std::path::Path, since: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    const BLOCK: u64 = 256 * 1024;
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut start = len;
    let mut buf: Vec<u8> = Vec::new();
    while start > 0 {
        let from = start.saturating_sub(BLOCK);
        let mut chunk = vec![0u8; (start - from) as usize];
        if f.seek(SeekFrom::Start(from)).is_err() || f.read_exact(&mut chunk).is_err() {
            break;
        }
        chunk.extend_from_slice(&buf);
        buf = chunk;
        start = from;
        // 这一块里头一个完整行（文件头起的那一行本来就完整）
        let first = if start == 0 {
            Some(&buf[..])
        } else {
            buf.iter().position(|b| *b == b'\n').map(|i| &buf[i + 1..])
        };
        let first_at = first
            .and_then(|r| r.split(|b| *b == b'\t').next())
            .and_then(|t| std::str::from_utf8(t).ok()?.parse::<u64>().ok());
        if first_at.is_some_and(|t| t < since) {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn secs_since(t: SystemTime, now: SystemTime) -> u64 {
    now.duration_since(t).unwrap_or(Duration::ZERO).as_secs()
}

fn row(t: TicketInfo, run_since: Option<SystemTime>, now: SystemTime) -> TicketRow {
    let req = t.req_words();
    TicketRow {
        age_s: secs_since(t.since(), now),
        run_s: run_since.map(|s| secs_since(s, now)),
        id: t.name,
        pid: t.pid,
        project: t.project,
        tree: t.tree,
        seg: t.seg,
        cmd: t.cmd,
        host: t.host,
        wait: t.wait,
        prio: t.prio,
        local: t.local,
        req,
        reserve: t.reserve.clone(),
        needs: t.needs,
    }
}

/// `--mine` · `--project <名>`：只列哪几个号（文本与 JSON 照同一份筛；台 · 卡住 · 近 24 小时照旧全印）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    /// `--mine`：交号的树（号上的 `tree`，`plan::tree_label` 那一种写法）
    pub tree: Option<String>,
    /// `--project <名>`
    pub project: Option<String>,
}

impl Filter {
    /// 这一号列不列：写了的几样都合上才列。
    pub fn keeps(&self, project: &str, tree: &str) -> bool {
        self.tree.as_deref().is_none_or(|t| t == tree)
            && self.project.as_deref().is_none_or(|p| p == project)
    }
}

/// 照状态目录与主机表收一份。
/// `written`：本机今天写了多少字节（量不到 ⇒ None；本机那一行写了 `write_budget` 才印）。
pub fn collect(state: &State, hosts: &[Host], now: SystemTime, written: Option<u64>) -> Status {
    collect_for(state, hosts, now, written, &Filter::default())
}

/// 同 [`collect`]，号只列 `filter` 留下的（卡住照整个队判）。
pub fn collect_for(
    state: &State,
    hosts: &[Host],
    now: SystemTime,
    written: Option<u64>,
    filter: &Filter,
) -> Status {
    let mut queued = state.tickets();
    let busy = state.busy();
    queued.sort_by(|a, b| {
        if a.ahead_given(b, &busy) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    });
    let mut tickets: Vec<TicketRow> = state
        .running()
        .into_iter()
        .map(|t| {
            let at = std::fs::metadata(state.dir.join("run").join(&t.name))
                .and_then(|m| m.modified())
                .ok();
            row(t, at, now)
        })
        .collect();
    tickets.extend(queued.into_iter().map(|t| row(t, None, now)));
    let hosts: Vec<HostRow> = hosts
        .iter()
        .map(|h| host_row(state, h, now, written))
        .collect();
    let free: Vec<String> = hosts
        .iter()
        .filter(|h| h.slots > h.used && !h.draining && !h.cooling)
        .map(|h| h.name.clone())
        .collect();
    let stuck = tickets
        .iter()
        .find(|t| t.host.is_none())
        .filter(|t| t.age_s >= STUCK_AFTER.as_secs() && !free.is_empty())
        .map(|t| Stuck {
            id: t.id.clone(),
            age_s: t.age_s,
            wait: t.wait.clone(),
            free: free.clone(),
        });
    tickets.retain(|t| filter.keeps(&t.project, &t.tree));
    let now_s = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let log = log_tail_since(
        &state.log_dir().join("devsched.log"),
        now_s.saturating_sub(QUEUE_WINDOW_S),
    );
    Status {
        tickets,
        hosts,
        stuck,
        queue24h: queue_stats(&log, now_s),
    }
}

fn host_row(state: &State, h: &Host, now: SystemTime, written: Option<u64>) -> HostRow {
    let (facts, seen_s) = if h.is_local() {
        (Some(crate::gate::local_facts(&state.dir)), Some(0))
    } else {
        match state.seen(&h.name) {
            Some((f, at)) => (Some(f), Some(secs_since(at, now))),
            None => (None, state.seen_at(&h.name).map(|at| secs_since(at, now))),
        }
    };
    let mut env = Vec::new();
    // 一个项目几份声明各有一份记录：列最近记的那份
    for project in state.env_caps_projects(&h.name) {
        if let Some((c, age)) = state.env_caps_latest(&h.name, &project) {
            env.push(EnvRow {
                project,
                caps: c.caps,
                // 先没装的 · only 不成立的不算装不上
                failed: c
                    .failed
                    .difference(&c.later.union(&c.off).cloned().collect())
                    .cloned()
                    .collect(),
                age_s: age.as_secs(),
                stale: age > crate::queue::CAPS_TTL,
            });
        }
    }
    env.sort_by(|a, b| a.project.cmp(&b.project));
    let claimed = state.claimed(&h.name, "");
    let f = facts.as_ref();
    let ramdisk_used = f.and_then(|f| f.ramdisk_used);
    let ramdisk_max = f
        .and_then(|f| f.ramdisk_max)
        .or_else(|| crate::dispatch::ramdisk_of(h).map(|(_, g)| (g * 1024.0) as u64));
    let writes = h
        .is_local()
        .then(|| h.opt("write_budget")?.trim().parse::<f64>().ok())
        .flatten()
        .map(|b| WritesToday::of(state, b, written));
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    let mut over = Vec::new();
    if let (Some(u), Some(m)) = (ramdisk_used, ramdisk_max) {
        if u > m {
            over.push(format!("内存盘 {} 超上限 {}", gib(Some(u)), gib(Some(m))));
        }
    }
    let keep_disk = crate::gate::keep(h, "keep_disk");
    if let Some(d) = f.and_then(|f| f.disk) {
        if (d as f64) < keep_disk * 1024.0 {
            over.push(format!(
                "盘剩 {} 低于留给用户的 {}G",
                gib(Some(d)),
                crate::gate::g(keep_disk)
            ));
        }
    }
    if let Some(w) = &writes {
        match w.written {
            Some(b) if gb(b) > w.budget_g => {
                let top = w
                    .top()
                    .map(|(n, b)| format!("，最多的是{n} {:.1}G", gb(b)))
                    .unwrap_or_default();
                over.push(format!(
                    "今天写盘 {:.1}G 超过预算 {}G{top}",
                    gb(b),
                    crate::gate::g(w.budget_g)
                ));
            }
            None => over.push(format!(
                "今天的写盘量无法测量，按超过预算 {}G 处理",
                crate::gate::g(w.budget_g)
            )),
            Some(_) => {}
        }
    }
    HostRow {
        name: h.name.clone(),
        local: h.is_local(),
        slots: h.slots,
        used: state.slots_used(&h.name, h.slots),
        draining: state.draining(&h.name),
        cooling: state.cooling(&h.name),
        facts_unreadable: seen_s.is_some() && facts.is_none(),
        seen_s,
        mem_mib: facts.as_ref().and_then(|f| f.mem),
        psi: facts.as_ref().and_then(|f| f.psi),
        disk_mib: facts.as_ref().and_then(|f| f.disk),
        io: facts.as_ref().and_then(|f| f.io),
        ramdisk_used,
        ramdisk_max,
        disk_quota: f.and_then(|f| f.disk_quota),
        root_used: f.and_then(|f| f.root_used),
        projects: f.map(|f| f.projects.clone()).unwrap_or_default(),
        usage_s: f.and_then(|f| f.usage_s),
        writes,
        over,
        on: life_core::render(&h.on()),
        jobs: facts.as_ref().filter(|_| !h.is_local()).map(|f| f.jobs),
        claimed_cpus: claimed.cpus,
        claimed_mem: claimed.mem,
        env,
        cores: f.filter(|_| !h.is_local()).map(|f| CoreOrigin {
            measured: f.cpus,
            table: h.num("max_cpus"),
            online: f.cpus_online,
            affinity: f.affinity.clone(),
            cgroup: f.cgroup.clone(),
            levels: f.cgroups.clone(),
        }),
    }
}

fn ago(s: u64) -> String {
    match s {
        0..=59 => format!("{s} 秒"),
        60..=3599 => format!("{} 分钟", s / 60),
        _ => format!("{} 小时 {} 分钟", s / 3600, s % 3600 / 60),
    }
}

fn gib(mib: Option<u64>) -> String {
    mib.map(|m| format!("{:.1}G", m as f64 / 1024.0))
        .unwrap_or_else(|| "?".into())
}

/// 给人看的那一份。
pub fn render(s: &Status) -> String {
    let mut o = String::new();
    o.push_str(&format!("队列（{} 个作业）：\n", s.tickets.len()));
    if s.tickets.is_empty() {
        o.push_str("  （空）\n");
    }
    for t in &s.tickets {
        let what = match (&t.host, t.run_s) {
            (Some(h), Some(r)) => format!("在 {h} 已运行 {}", ago(r)),
            (Some(h), None) => format!("在 {h} 运行"),
            _ => format!("已排队 {}", ago(t.age_s)),
        };
        o.push_str(&format!(
            "  {}  {what} · {} {}{} · {} · 申请 {}{}\n",
            t.id,
            if t.project.is_empty() {
                "?"
            } else {
                &t.project
            },
            t.tree,
            t.seg
                .as_deref()
                .map(|g| format!(" 段 {g}"))
                .unwrap_or_default(),
            t.cmd,
            t.req,
            t.reserve
                .as_deref()
                .map(|r| format!(" · 预留 {r}"))
                .unwrap_or_default()
        ));
        if t.host.is_none() {
            if let Some(w) = &t.wait {
                o.push_str(&format!("      在等待：{w}\n"));
            }
        }
    }
    o.push_str("机器：\n");
    for h in &s.hosts {
        let mut line = format!(
            "  {}  槽位 {}/{} · 已申请 {} 核 {}G",
            h.name,
            h.used,
            h.slots,
            h.claimed_cpus,
            crate::gate::g(h.claimed_mem)
        );
        if h.draining {
            line.push_str(" · 不接新作业");
        }
        if h.cooling {
            line.push_str(" · 冷却中");
        }
        match h.seen_s {
            Some(0) if h.local => {}
            Some(a) => line.push_str(&format!(" · 上次连接于 {} 前", ago(a))),
            None => line.push_str(" · 从未连接"),
        }
        if h.facts_unreadable {
            line.push_str(" · 记录的资源事实无法读取（节点已换版本，下次连接时重新记录）");
        } else if h.seen_s.is_some() {
            let pct = |v: Option<f64>| v.map(|p| format!("{p:.1}%")).unwrap_or_else(|| "?".into());
            line.push_str(&format!(
                " · 可用内存 {} · 内存压力 {} · 盘剩 {} · 磁盘压力 {}",
                gib(h.mem_mib),
                pct(h.psi),
                gib(h.disk_mib),
                pct(h.io)
            ));
            match (h.ramdisk_used, h.ramdisk_max) {
                (Some(_), Some(m)) => line.push_str(&format!(
                    " · 内存盘 {} / {}",
                    gib(h.ramdisk_used),
                    gib(Some(m))
                )),
                (Some(_), None) => line.push_str(&format!(" · 内存盘 {}", gib(h.ramdisk_used))),
                _ => {}
            }
            if h.disk_quota.is_some() {
                line.push_str(&format!(" · 配额剩 {}", gib(h.disk_quota)));
            }
            if let Some(j) = h.jobs {
                line.push_str(&format!(" · 节点上作业 {j}"));
            }
        }
        o.push_str(&line);
        o.push('\n');
        if h.root_used.is_some() || !h.projects.is_empty() {
            let mut parts: Vec<String> = h
                .root_used
                .map(|r| format!("根 {}", gib(Some(r))))
                .into_iter()
                .collect();
            for p in &h.projects {
                let mut s = format!("{} 盘 {}", p.name, gib(p.disk_used));
                if p.ramdisk_used.is_some() {
                    s.push_str(&format!(" · 内存盘 {}", gib(p.ramdisk_used)));
                }
                parts.push(s);
            }
            let when = h
                .usage_s
                .map(|s| format!("（{} 前量的）", ago(s)))
                .unwrap_or_default();
            o.push_str(&format!("      占用：{}{when}\n", parts.join("；")));
        }
        if let Some(c) = &h.cores {
            let n = |v: Option<String>| v.unwrap_or_else(|| "未报告".into());
            o.push_str(&format!(
                "      核：实测 {} · 主机表 {} · 整机 {} · 亲和 {} · cgroup {}\n",
                n(c.measured.map(|x| x.to_string())),
                c.table.map_or_else(|| "未写".into(), |x| x.to_string()),
                n(c.online.map(|x| x.to_string())),
                n(c.affinity.clone()),
                n(c.cgroup.clone()),
            ));
            for l in &c.levels {
                o.push_str(&format!(
                    "        {} cpu.max {} · memory.high {} · memory.max {} · memory.current {}\n",
                    l.path,
                    n(l.cpu_max.clone()),
                    n(l.memory_high.clone()),
                    n(l.memory_max.clone()),
                    n(l.memory_current.map(|x| x.to_string())),
                ));
            }
        }
        if let Some(w) = &h.writes {
            let g1 = |b: u64| format!("{:.1}G", b as f64 / (1u64 << 30) as f64);
            let mut parts: Vec<String> = w
                .by_project
                .iter()
                .map(|(n, b)| format!("{n} {}", g1(*b)))
                .collect();
            if let Some(x) = w.outside {
                parts.push(format!("调度外 {}", g1(x)));
            }
            let total = w.written.map(g1).unwrap_or_else(|| "无法测量".into());
            o.push_str(&format!(
                "      今天写盘 {total} / 预算 {}G{}\n",
                crate::gate::g(w.budget_g),
                if parts.is_empty() {
                    String::new()
                } else {
                    format!("：{}", parts.join(" · "))
                }
            ));
        }
        for x in &h.over {
            o.push_str(&format!("      超出阈值：{x}\n"));
        }
        o.push_str(&format!("      终止条件：{}\n", h.on));
        for e in &h.env {
            let mut l = format!(
                "      环境 {}：能力 {}",
                e.project,
                if e.caps.is_empty() {
                    "（无）".to_string()
                } else {
                    e.caps.iter().cloned().collect::<Vec<_>>().join(",")
                }
            );
            if !e.failed.is_empty() {
                l.push_str(&format!(
                    " · 安装失败 {}",
                    e.failed.iter().cloned().collect::<Vec<_>>().join(",")
                ));
            }
            l.push_str(&format!(
                " · {} 前对账{}",
                ago(e.age_s),
                if e.stale {
                    "（已过期，下次作业时重新对账）"
                } else {
                    ""
                }
            ));
            o.push_str(&l);
            o.push('\n');
        }
    }
    o.push_str(&format!(
        "近 24 小时排队（已调度的作业数 · 排队中位 · 最长 · 排队超过 {} 分钟的）：\n",
        LONG_WAIT_S / 60
    ));
    if s.queue24h.by_seg.is_empty() {
        o.push_str("  （无）\n");
    }
    for (what, rows) in [
        ("按段", &s.queue24h.by_seg),
        ("按机器", &s.queue24h.by_host),
    ] {
        for r in rows {
            o.push_str(&format!(
                "  {what} {}  {} 个作业 · 中位 {} · 最长 {} · 排队超过 {} 分钟的 {}\n",
                r.key,
                r.trips,
                ago(r.median_s),
                ago(r.max_s),
                LONG_WAIT_S / 60,
                r.over_long
            ));
            if let Some(m) = r.send_median_s {
                // 接在这一行行尾：去掉换行再接
                o.pop();
                o.push_str(&format!(" · 送源码中位 {}", ago(m)));
                if let Some(p) = r.send_share_pct {
                    o.push_str(&format!(" · 占 {p}%"));
                }
                o.push('\n');
            }
        }
    }
    if let Some(k) = &s.stuck {
        o.push_str(&format!(
            "阻塞：{} 已排队 {}，{} 有空闲槽位；它在等待：{}\n",
            k.id,
            ago(k.age_s),
            k.free.join(" · "),
            k.wait.as_deref().unwrap_or("（尚未记录）")
        ));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Host, Way};
    use crate::plan::{make_plan, Vars};
    use crate::testkit::TempDir;

    fn host(name: &str, slots: u32, local: bool) -> Host {
        Host {
            name: name.into(),
            slots,
            way: if local {
                Way::Local
            } else {
                Way::Ssh(name.into())
            },
            opts: vec![],
        }
    }

    /// 每台印上回连上时的 io 压力（界面文字「磁盘压力」），JSON 多 `io`。
    #[test]
    fn host_row_shows_io_pressure() {
        let t = TempDir::new("status-io");
        let st = State::new(t.path().join("st"));
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                mem: Some(2048),
                io: Some(54.0),
                ..Default::default()
            },
        );
        let s = collect(&st, &[host("a", 1, false)], SystemTime::now(), None);
        assert_eq!(s.hosts[0].io, Some(54.0));
        assert_eq!(serde_json::to_value(&s).unwrap()["hosts"][0]["io"], 54.0);
        let text = render(&s);
        assert!(text.contains("磁盘压力 54.0%"), "{text}");
        assert!(!text.contains("内存盘"), "节点没报内存盘占用就不印：{text}");
    }

    /// 节点报了内存盘占用 ⇒ 每台多一格「内存盘 X G」，JSON 多 `ramdisk_used`。
    #[test]
    fn host_row_shows_ramdisk_use() {
        let t = TempDir::new("status-rd");
        let st = State::new(t.path().join("st"));
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                ramdisk_used: Some(3 * 1024),
                ..Default::default()
            },
        );
        let s = collect(&st, &[host("a", 1, false)], SystemTime::now(), None);
        assert_eq!(
            serde_json::to_value(&s).unwrap()["hosts"][0]["ramdisk_used"],
            3 * 1024
        );
        let text = render(&s);
        assert!(text.contains("内存盘 3.0G"), "{text}");
    }

    /// 核从哪来照实印：量到的 · 主机表写的 · 整台 · 亲和 · cgroup，各级限额一级一行；不下结论。
    #[test]
    fn host_row_says_where_the_cores_come_from() {
        let t = TempDir::new("status-cores");
        let st = State::new(t.path().join("st"));
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                cpus: Some(32),
                cpus_online: Some(144),
                affinity: Some("0-143".into()),
                cgroup: Some("/user.slice/user-1000.slice/session-1.scope".into()),
                cgroups: vec![devsched_wire::CgLevel {
                    path: "/user.slice".into(),
                    cpu_max: Some("3200000 100000".into()),
                    memory_high: Some("107374182400".into()),
                    memory_max: Some("137438953472".into()),
                    memory_current: Some(1 << 30),
                }],
                ..Default::default()
            },
        );
        let mut h = host("a", 1, false);
        h.opts = vec![("max_cpus".into(), "128".into())];
        let text = render(&collect(&st, &[h], SystemTime::now(), None));
        for want in [
            "核：实测 32 · 主机表 128 · 整机 144 · 亲和 0-143 · cgroup /user.slice/user-1000.slice/session-1.scope",
            "/user.slice cpu.max 3200000 100000 · memory.high 107374182400 · memory.max 137438953472 · memory.current 1073741824",
        ] {
            assert!(text.contains(want), "缺「{want}」：\n{text}");
        }
    }

    /// 节点报了根 · 各项目 · 内存盘 · 配额 ⇒ 台那一行印出各格；内存盘超上限 · 盘剩低于留的 ⇒ 各另起一行「超线：」。
    #[test]
    fn host_row_shows_usage_and_marks_what_is_over_the_line() {
        let t = TempDir::new("status-use");
        let st = State::new(t.path().join("st"));
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                disk: Some(5 * 1024),
                disk_quota: Some(5 * 1024),
                ramdisk_used: Some(150 * 1024),
                ramdisk_max: Some(64 * 1024),
                root_used: Some(455 * 1024),
                usage_s: Some(120),
                projects: vec![devsched_wire::ProjectUse {
                    name: "cc-monitor".into(),
                    disk_used: Some(300 * 1024),
                    ramdisk_used: Some(150 * 1024),
                }],
                ..Default::default()
            },
        );
        let mut h = host("a", 1, false);
        h.opts = vec![("keep_disk".into(), "100".into())];
        let s = collect(&st, &[h], SystemTime::now(), None);
        let text = render(&s);
        for want in [
            "根 455.0G",
            "内存盘 150.0G / 64.0G",
            "配额剩 5.0G",
            "cc-monitor 盘 300.0G · 内存盘 150.0G",
            "2 分钟 前量的",
            "超出阈值：内存盘 150.0G 超上限 64.0G",
            "超出阈值：盘剩 5.0G 低于留给用户的 100G",
        ] {
            assert!(text.contains(want), "缺「{want}」：\n{text}");
        }
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["hosts"][0]["root_used"], 455 * 1024);
        assert_eq!(json["hosts"][0]["over"].as_array().unwrap().len(), 2);
    }

    /// 连上过、记下的资源事实是旧版节点的形状读不出 ⇒ 照实说读不出，不说「没连上过」。
    #[test]
    fn host_row_with_unreadable_facts_says_so() {
        let t = TempDir::new("status-old");
        let st = State::new(t.path().join("st"));
        std::fs::create_dir_all(st.dir.join("seen")).unwrap();
        std::fs::write(st.dir.join("seen/a"), r#"{"mem":1024}"#).unwrap();
        let text = render(&collect(
            &st,
            &[host("a", 1, false)],
            SystemTime::now(),
            None,
        ));
        assert!(
            text.contains("上次连接") && text.contains("资源事实无法读取"),
            "{text}"
        );
        assert!(!text.contains("从未连接"), "{text}");
    }

    /// 没超线 ⇒ 不印「超线」；主机表写了 ramdisk、节点还没报上限 ⇒ 上限照主机表。
    #[test]
    fn host_row_under_the_lines_says_nothing_extra() {
        let t = TempDir::new("status-ok");
        let st = State::new(t.path().join("st"));
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                disk: Some(500 * 1024),
                ramdisk_used: Some(10 * 1024),
                ..Default::default()
            },
        );
        let mut h = host("a", 1, false);
        h.opts = vec![("ramdisk".into(), "/dev/shm/x:64".into())];
        let text = render(&collect(&st, &[h], SystemTime::now(), None));
        assert!(text.contains("内存盘 10.0G / 64.0G"), "{text}");
        assert!(!text.contains("超出阈值"), "{text}");
    }

    /// 本机写了 `write_budget`：今天写了多少 / 预算、各项目（照 `wbudget.jobs`）与调度外；超了另起一行说是谁。
    #[test]
    fn local_row_shows_writes_today_by_project_and_outside() {
        let t = TempDir::new("status-wb");
        let st = State::new(t.path().join("st"));
        let g = 1u64 << 30;
        std::fs::create_dir_all(&st.dir).unwrap();
        crate::wbudget::record_job(&st.dir, "cc-monitor", 30 * g).unwrap();
        crate::wbudget::record_job(&st.dir, "code-picture", 2 * g).unwrap();
        let mut h = host("l", 2, true);
        h.opts = vec![("write_budget".into(), "400".into())];
        let s = collect(&st, &[h], SystemTime::now(), Some(745 * g));
        let text = render(&s);
        for want in [
            "今天写盘 745.0G / 预算 400G",
            "cc-monitor 30.0G",
            "code-picture 2.0G",
            "调度外 713.0G",
            "超出阈值：今天写盘 745.0G 超过预算 400G，最多的是调度外 713.0G",
        ] {
            assert!(text.contains(want), "缺「{want}」：\n{text}");
        }
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["hosts"][0]["writes"]["outside"], 713 * g);
    }

    /// 一个号在排（带在等什么）、一个在 a 跑；死 pid 的不出现；台的位数 · 不接新活 · 上回连上的事实照状态目录报。
    #[test]
    fn tickets_carry_their_request_and_hosts_what_we_claimed() {
        let t = TempDir::new("status-req");
        let st = State::new(t.path().join("st"));
        let req = |w: &str| crate::plan::Req::parse(w.split_whitespace()).unwrap();
        let argv = ["cargo".to_string(), "test".into()];
        let (p1, _) = make_plan(&[], t.path(), &argv, &Vars::new(), &req("cpus=8 mem=6"));
        let (p2, _) = make_plan(&[], t.path(), &argv, &Vars::new(), &req("mem=24"));
        let mut running = st.take_ticket(&p1).unwrap();
        running.dispatched("a");
        let mut waiting = st.take_ticket(&p2).unwrap();
        waiting.set_reserve("a");
        waiting.set_wait("a：要 24G，剩 10G（给用户留 2G）");
        let hosts = crate::config::HostTable::parse("a 2 ssh:a\n").hosts;
        let s = collect(&st, &hosts, SystemTime::now(), None);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["tickets"][0]["req"], "cpus=8 mem=6 disk=0");
        assert_eq!(json["tickets"][1]["req"], "cpus=1 mem=24 disk=0");
        assert_eq!(json["tickets"][1]["reserve"], "a");
        assert_eq!(
            json["tickets"][1]["wait"],
            "a：要 24G，剩 10G（给用户留 2G）"
        );
        assert_eq!(json["hosts"][0]["claimed_cpus"], 8);
        assert_eq!(json["hosts"][0]["claimed_mem"], 6.0);
        let text = render(&s);
        assert!(
            text.contains("申请 cpus=1 mem=24 disk=0 · 预留 a"),
            "{text}"
        );
        assert!(text.contains("a  槽位 0/2 · 已申请 8 核 6G"), "{text}");
    }

    #[test]
    fn status_lists_waiting_and_running_tickets_and_hosts() {
        let t = TempDir::new("status");
        let st = State::new(t.path().join("st"));
        let (p1, _) = make_plan(
            &[],
            t.path(),
            &["cargo".into(), "test".into()],
            &Vars::new(),
            &Default::default(),
        );
        let (p2, _) = make_plan(
            &[],
            t.path(),
            &["cargo".into(), "check".into()],
            &Vars::new(),
            &Default::default(),
        );
        let mut running = st.take_ticket(&p1).unwrap();
        running.dispatched("a");
        let mut waiting = st.take_ticket(&p2).unwrap();
        waiting.set_wait("a：槽位已满");
        std::fs::write(
            st.dir
                .join("q")
                .join(format!("00000000000000000001.{}", 0x7fff_fff0u32)),
            "needs\n",
        )
        .unwrap();
        let _slot = st.try_slot("a", 1).unwrap().unwrap();
        st.set_drain("b", true).unwrap();
        st.set_seen(
            "a",
            &devsched_wire::Facts {
                mem: Some(2048),
                jobs: 1,
                ..Default::default()
            },
        );
        let hosts = [host("a", 1, false), host("b", 2, false), host("l", 1, true)];
        let s = collect(&st, &hosts, SystemTime::now(), None);
        assert_eq!(s.tickets.len(), 2, "死 pid 的不出现：{:?}", s.tickets);
        let r = &s.tickets[0];
        assert_eq!(
            (r.host.as_deref(), r.cmd.as_str()),
            (Some("a"), "cargo test")
        );
        assert!(r.run_s.is_some());
        let w = &s.tickets[1];
        assert_eq!(w.host, None);
        assert_eq!(w.wait.as_deref(), Some("a：槽位已满"));
        assert_eq!(w.cmd, "cargo check");
        assert_eq!(w.tree, running.info.tree);
        let a = &s.hosts[0];
        assert_eq!(
            (a.used, a.slots, a.mem_mib, a.jobs),
            (1, 1, Some(2048), Some(1))
        );
        assert!(a.seen_s.is_some());
        assert!(s.hosts[1].draining);
        assert_eq!(s.hosts[1].seen_s, None);
        assert!(s.stuck.is_none(), "刚排进来不算卡住");
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["tickets"][1]["wait"], "a：槽位已满");
        assert_eq!(json["hosts"][0]["used"], 1);
        let text = render(&s);
        assert!(text.contains("在 a 已运行"), "{text}");
        assert!(text.contains("在等待：a：槽位已满"), "{text}");
        assert!(
            text.contains("b  槽位 0/2 · 已申请 0 核 0G · 不接新作业"),
            "{text}"
        );
    }

    /// 同类实测：同项目 · 同段名 · 同命令头、24 小时之内、带了实测的趟满 5 才有；核取 P90、内存取最大；
    /// 别的项目 · 别的段 · 别的命令 · 过了 24 小时的不算；只带核的本机趟只进核那一样。
    #[test]
    fn usual_takes_p90_cpus_and_max_mem_once_there_are_five() {
        let now = 1_800_000_000u64;
        let old = now - QUEUE_WINDOW_S - 1;
        let line = |at: u64, proj: &str, what: &str, seg: &str, head: &str| {
            format!("{at}\tfarbox\t{proj}\tt\t{what}\t{seg}\t{head}")
        };
        let mut v: Vec<String> = [1.0, 2.0, 3.0, 4.0]
            .iter()
            .map(|c| {
                line(
                    now,
                    "p",
                    &format!("退 0 · 等 1s · 跑 9s · 核 {c} · 内存 {c}G"),
                    "backend",
                    "cargo test",
                )
            })
            .collect();
        v.push(line(
            now,
            "q",
            "退 0 · 等 1s · 跑 9s · 核 50 · 内存 50G",
            "backend",
            "cargo test",
        ));
        v.push(line(
            now,
            "p",
            "退 0 · 等 1s · 跑 9s · 核 50 · 内存 50G",
            "shell",
            "cargo test",
        ));
        v.push(line(
            now,
            "p",
            "退 0 · 等 1s · 跑 9s · 核 50 · 内存 50G",
            "backend",
            "cargo clippy",
        ));
        v.push(line(
            old,
            "p",
            "退 0 · 等 1s · 跑 9s · 核 50 · 内存 50G",
            "backend",
            "cargo test",
        ));
        let four = v.join("\n");
        assert_eq!(
            usual(&four, now, "p", Some("backend"), "cargo test"),
            Usual::default(),
            "不满 5 趟照申请"
        );
        v.push(line(
            now,
            "p",
            "本机 · 退 0 · 等 1s · 跑 9s · 核 8.5 · 只本机：x · y",
            "backend",
            "cargo test",
        ));
        let u = usual(&v.join("\n"), now, "p", Some("backend"), "cargo test");
        assert_eq!(u.cpus, Some(8.5), "1 2 3 4 8.5 的 P90");
        assert_eq!(u.mem, None, "带内存的只 4 趟");
        v.push(line(
            now,
            "p",
            "退 0 · 等 1s · 跑 9s · 核 1 · 内存 6G",
            "backend",
            "cargo test",
        ));
        let u = usual(&v.join("\n"), now, "p", Some("backend"), "cargo test");
        assert_eq!(
            (u.cpus, u.mem),
            (Some(8.5), Some(6.0)),
            "最近秩 P90：6 趟取第 6 个；{u:?}"
        );
    }

    /// 同类跑的时长：收尾行「跑 Ns」满 5 趟才有，取 P90（排好取第 ⌈0.9n⌉ 个）；别的项目 · 别的命令头的不算。
    #[test]
    fn usual_takes_p90_run_time_once_there_are_five() {
        let now = 1_800_000_000u64;
        let line = |proj: &str, head: &str, ran: u64| {
            format!("{now}\tfarbox\t{proj}\tt\t退 0 · 等 1s · 送 1s · 跑 {ran}s\t\t{head}")
        };
        let four: Vec<String> = (1..=4).map(|r| line("p", "cargo test", r)).collect();
        assert_eq!(
            usual(&four.join("\n"), now, "p", None, "cargo test").run_s,
            None,
            "4 趟不够"
        );
        let mut ten: Vec<String> = (1..=10).rev().map(|r| line("p", "cargo test", r)).collect();
        ten.push(line("q", "cargo test", 500));
        ten.push(line("p", "cargo clippy", 500));
        assert_eq!(
            usual(&ten.join("\n"), now, "p", None, "cargo test").run_s,
            Some(9),
            "1…10s 的 P90"
        );
    }

    /// 同类线程峰值：带了「线程 N」的趟满 5 才有，取最大。
    #[test]
    fn usual_takes_max_threads_once_there_are_five() {
        let now = 1_800_000_000u64;
        let line = |t: u32| {
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 1s · 跑 9s · 核 1 · 内存 1G · 线程 {t}\t\tcargo test")
        };
        let four: Vec<String> = [10, 40, 20, 30].iter().map(|t| line(*t)).collect();
        assert_eq!(
            usual(&four.join("\n"), now, "p", None, "cargo test").threads,
            None
        );
        let mut five = four.clone();
        five.push(line(25));
        assert_eq!(
            usual(&five.join("\n"), now, "p", None, "cargo test").threads,
            Some(40)
        );
    }

    /// 近 24 小时排队：只数派出去跑完的那几趟（远端 · 本机两种写法），按段（没段名的归「单趟」）与按台各算四个数；
    /// 超过 24 小时的、不是一趟的行不算。
    #[test]
    fn queue_block_counts_dispatched_trips_by_segment_and_host() {
        let now = 1_800_000_000u64;
        let old = now - QUEUE_WINDOW_S - 1;
        let log = [
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 10s · 跑 5s\tbackend"),
            format!("{now}\tfarbox\tp\tt\t退 1 · 等 1000s · 跑 5s\tbackend"),
            format!("{now}\tsg\tp\tt\t退 0 · 等 30s · 跑 5s\tbackend"),
            format!("{now}\tlocalbox\tp\tt\t本机 · 退 0 · 等 2s · 跑 1s · 只本机：--local"),
            format!("{now}\tfarbox\tp\tt\t能力不够（缺 [\"x\"]）· 不派\tvitest"),
            format!("{now}\tfarbox\tp\tt\t远端没成（心跳断）· 回队里"),
            format!("{old}\tfarbox\tp\tt\t退 0 · 等 9999s · 跑 5s\tbackend"),
            "坏行".to_string(),
        ]
        .join("\n");
        let q = queue_stats(&log, now);
        let row = |v: &[WaitRow], k: &str| v.iter().find(|r| r.key == k).cloned();
        let b = row(&q.by_seg, "backend").expect("backend 那一行");
        assert_eq!(
            (b.trips, b.median_s, b.max_s, b.over_long),
            (3, 30, 1000, 1)
        );
        let one = row(&q.by_seg, NO_SEG).expect("单趟那一行");
        assert_eq!(
            (one.trips, one.median_s, one.max_s, one.over_long),
            (1, 2, 2, 0)
        );
        assert!(row(&q.by_seg, "vitest").is_none(), "没派出去的不算：{q:?}");
        let farbox = row(&q.by_host, "farbox").expect("farbox 那一行");
        assert_eq!(
            (
                farbox.trips,
                farbox.median_s,
                farbox.max_s,
                farbox.over_long
            ),
            (2, 10, 1000, 1)
        );
        assert_eq!(row(&q.by_host, "localbox").map(|r| r.trips), Some(1));
        assert_eq!(q.by_host.len(), 3);

        // collect 照状态目录里的日志算，render 印出那一块，JSON 带 queue24h
        let t = TempDir::new("status-q24");
        let st = State::new(t.path().join("st"));
        st.log(
            "farbox",
            "p",
            "t",
            "退 0 · 等 10s · 跑 5s",
            None,
            "cargo test",
        );
        let s = collect(&st, &[host("farbox", 1, false)], SystemTime::now(), None);
        assert_eq!(s.queue24h.by_host.first().map(|r| r.trips), Some(1));
        let text = render(&s);
        assert!(text.contains("近 24 小时排队"), "{text}");
        assert!(text.contains(NO_SEG) && text.contains("farbox"), "{text}");
        assert_eq!(
            serde_json::to_value(&s).unwrap()["queue24h"]["by_host"][0]["key"],
            "farbox"
        );
    }

    /// 送源码那一格（`送 Ms`）：只数带它的趟；排队中位照旧数全部；旧行没有这一格照读。
    #[test]
    fn queue24h_send_median_counts_only_lines_with_send() {
        let now = 1_800_000_000u64;
        let log = [
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 10s · 送 2s · 跑 10s\tbackend"),
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 20s · 送 6s · 跑 20s · 核 1\tbackend"),
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 30s · 送 9s · 跑 50s\tbackend"),
            format!("{now}\tfarbox\tp\tt\t退 0 · 等 40s · 跑 5s\tbackend"),
            format!("{now}\tlocalbox\tp\tt\t本机 · 退 0 · 等 2s · 跑 1s · 只本机：--local"),
        ]
        .join("\n");
        let q = queue_stats(&log, now);
        let b = q.by_seg.iter().find(|r| r.key == "backend").unwrap();
        assert_eq!((b.trips, b.median_s), (4, 20), "排队照旧数全部");
        // 带送的三趟：送中位 6，等中位 20，跑中位 20 ⇒ 占比 6/(20+20) = 15%
        assert_eq!((b.send_median_s, b.send_share_pct), (Some(6), Some(15)));
        let l = q.by_host.iter().find(|r| r.key == "localbox").unwrap();
        assert_eq!((l.send_median_s, l.send_share_pct), (None, None));
        let s = Status {
            tickets: vec![],
            hosts: vec![],
            stuck: None,
            queue24h: q,
        };
        let text = render(&s);
        assert!(text.contains(" · 送源码中位 6 秒 · 占 15%"), "{text}");
        assert!(
            !text
                .lines()
                .any(|l| l.contains("localbox") && l.contains("送源码")),
            "没有带送的趟不印这一格：{text}"
        );
        let j = serde_json::to_value(&s).unwrap();
        let farbox = j["queue24h"]["by_host"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == "farbox")
            .unwrap()
            .clone();
        assert_eq!(farbox["send_median_s"], 6);
        assert_eq!(farbox["send_share_pct"], 15);
        let local = j["queue24h"]["by_host"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == "localbox")
            .unwrap()
            .clone();
        assert!(local["send_median_s"].is_null() && local["send_share_pct"].is_null());
        // 偶数个取靠前那个
        let two = [
            format!("{now}\th\tp\tt\t退 0 · 等 10s · 送 2s · 跑 10s"),
            format!("{now}\th\tp\tt\t退 0 · 等 10s · 送 8s · 跑 10s"),
        ]
        .join("\n");
        assert_eq!(queue_stats(&two, now).by_host[0].send_median_s, Some(2));
    }

    /// 日志尾部往前读过几块：读到 24 小时以前就停，窗口里的一行不少。
    #[test]
    fn log_tail_reads_back_across_blocks_until_the_window_starts() {
        let t = TempDir::new("status-tail");
        let p = t.path().join("devsched.log");
        let now = 1_800_000_000u64;
        let old_line = format!(
            "{}\tfarbox\tp\tt\t退 0 · 等 1s · 跑 1s\n",
            now - QUEUE_WINDOW_S - 5
        );
        let new_line = format!("{}\tfarbox\tp\tt\t退 0 · 等 7s · 跑 1s\n", now - 10);
        let mut text = old_line.repeat(20_000);
        text.push_str(&new_line.repeat(9_000));
        std::fs::write(&p, &text).unwrap();
        let tail = log_tail_since(&p, now - QUEUE_WINDOW_S);
        assert!(tail.len() < text.len(), "读到窗口以前就停");
        let q = queue_stats(&tail, now);
        assert_eq!(q.by_host[0].trips, 9_000);
        assert_eq!(q.by_host[0].max_s, 7);
        assert_eq!(log_tail_since(&t.path().join("没有"), 0), "");
    }

    /// 队头排了超过 5 分钟、而有一台有空位 ⇒ 点名它与它在等什么；没有空位不算卡住。
    #[test]
    fn head_waiting_past_five_minutes_with_a_free_slot_is_named() {
        let t = TempDir::new("status-stuck");
        let st = State::new(t.path().join("st"));
        let (p, _) = make_plan(
            &[],
            t.path(),
            &["true".into()],
            &Vars::new(),
            &Default::default(),
        );
        let mut tk = st.take_ticket(&p).unwrap();
        tk.set_wait("l：前面有号");
        let later = SystemTime::now() + STUCK_AFTER + Duration::from_secs(5);
        let hosts = [host("l", 1, true)];
        let s = collect(&st, &hosts, later, None);
        let k = s.stuck.clone().expect("该点名");
        assert_eq!(k.id, tk.info.name);
        assert_eq!(k.wait.as_deref(), Some("l：前面有号"));
        assert_eq!(k.free, ["l"]);
        assert!(render(&s).contains("阻塞："));
        st.set_drain("l", true).unwrap();
        assert!(
            collect(&st, &hosts, later, None).stuck.is_none(),
            "没有空位不算卡住"
        );
    }
}
