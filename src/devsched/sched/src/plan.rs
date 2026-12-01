//! 树根与这一趟要什么：申请（调用方写的 ＞ 项目默认表里这一类 ＞ `*` 行 ＞ 内置默认），不从命令文字里另猜。

use crate::config::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 调用方此刻的环境。
pub type Vars = BTreeMap<String, String>;

/// 一份申请：申请词解出来的。核 · 内存 · 盘没写 ⇒ None，由下一层补；能力与几个标记只加不减。
/// 写法只这一份（命令行 `--req` · 段清单 · 项目默认表 `req = … -- <命令类>` 共用 [`Req::parse`]）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Req {
    pub cpus: Option<u32>,
    /// G
    pub mem: Option<f64>,
    /// G
    pub disk: Option<f64>,
    pub need: BTreeSet<String>,
    /// 只本机
    pub local: bool,
    /// 产出进仓文件：只派可信机器、跑完拉回
    pub own: bool,
    /// 占位久的长活
    pub long: bool,
    /// 插队
    pub prio: bool,
    /// 排了这么多分钟还没派出去就落本机（盖过主机表本机那一行的 `fallback`）
    pub fallback: Option<u32>,
    /// 这一趟最多跑多少秒（`timeout=`；盖过项目配置 `timeout_s` 与主机表那一行的）
    pub timeout: Option<u64>,
    /// 这一趟最多排多少秒（`wait=`；盖过项目配置 `wait_s`）
    pub wait: Option<u64>,
}

/// 申请词的写法（报错时说）。
pub const REQ_WORDS: &str =
    "cpus=<核> · mem=<G> · disk=<G> · need=<能力>[<运算><版本>],… · fallback=<分钟> · timeout=<时长> · wait=<时长> · local · own · long · prio";

/// 内置默认：1 核 · 1G · 盘 0 · 只本机（默认表里没有这一类、也没有 `*` 行时才只本机）。
pub const BUILTIN_CPUS: u32 = 1;
pub const BUILTIN_MEM: f64 = 1.0;
pub const BUILTIN_DISK: f64 = 0.0;

/// 时长：秒数，或带单位 `s` · `m` · `h`（`90` · `90s` · `30m` · `8h`）；0 · 负 · 不是整数 ⇒ None。
fn secs_of(v: &str) -> Option<u64> {
    let (n, unit) = match v.char_indices().last()? {
        (i, 's') => (&v[..i], 1),
        (i, 'm') => (&v[..i], 60),
        (i, 'h') => (&v[..i], 3600),
        _ => (v, 1),
    };
    n.parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .and_then(|n| n.checked_mul(unit))
}

/// 一个时限从哪来（途中行 · `--status` · 收尾那一行照它说）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitFrom {
    /// 申请词 `timeout=` · `wait=`（调用方写的）
    Req,
    /// 项目配置：默认表这一类或 `*` 行写的申请词，或 `timeout_s` · `wait_s`
    Project,
    /// 主机表那一行的 `timeout_s=`
    Hosts,
    /// 内置默认
    Default,
}

impl LimitFrom {
    pub fn word(self) -> &'static str {
        match self {
            LimitFrom::Req => "申请",
            LimitFrom::Project => "项目配置",
            LimitFrom::Hosts => "主机表",
            LimitFrom::Default => "默认",
        }
    }
}

/// 一个时限：多少秒、从哪来。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub secs: u64,
    pub from: LimitFrom,
}

impl Limit {
    pub fn new(secs: u64, from: LimitFrom) -> Limit {
        Limit { secs, from }
    }
    pub fn dur(self) -> std::time::Duration {
        std::time::Duration::from_secs(self.secs)
    }
}

/// `30 秒（申请）`
impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} 秒（{}）", self.secs, self.from.word())
    }
}

impl Req {
    /// 一串申请词；写错一个 ⇒ `Err(哪个 · 为什么)`。
    pub fn parse<'a>(words: impl IntoIterator<Item = &'a str>) -> Result<Req, String> {
        let mut r = Req::default();
        for w in words {
            let g = |v: &str| -> Result<f64, String> {
                v.parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite() && *x >= 0.0)
                    .ok_or_else(|| format!("申请词「{w}」的数要是不小于 0 的 G 数"))
            };
            match w.split_once('=') {
                None => match w {
                    "local" => r.local = true,
                    "own" => r.own = true,
                    "long" => r.long = true,
                    "prio" => r.prio = true,
                    _ => return Err(format!("无法识别申请词「{w}」（只支持 {REQ_WORDS}）")),
                },
                Some(("cpus", v)) => {
                    r.cpus = Some(
                        v.parse::<u32>()
                            .ok()
                            .filter(|n| *n > 0)
                            .ok_or_else(|| format!("申请词「{w}」的核数要是正整数"))?,
                    )
                }
                Some(("fallback", v)) => {
                    r.fallback = Some(
                        v.parse::<u32>()
                            .map_err(|_| format!("申请词「{w}」的分钟数要是非负整数"))?,
                    )
                }
                Some((k @ ("timeout" | "wait"), v)) => {
                    let s = secs_of(v).ok_or_else(|| {
                        format!("申请词「{w}」的时长要是正整数秒数，或带单位 s · m · h（90s · 30m · 8h）")
                    })?;
                    if k == "timeout" {
                        r.timeout = Some(s);
                    } else {
                        r.wait = Some(s);
                    }
                }
                Some(("mem", v)) => r.mem = Some(g(v)?),
                Some(("disk", v)) => r.disk = Some(g(v)?),
                Some(("need", v)) => {
                    let caps: Vec<&str> = v.split(',').filter(|c| !c.is_empty()).collect();
                    if caps.is_empty() {
                        return Err(format!("申请词「{w}」后面没有能力"));
                    }
                    if let Some(c) = caps.iter().find(|c| split_need(c).is_none()) {
                        return Err(format!(
                            "申请词「{w}」里的「{c}」要写成 <能力> 或 <能力><运算><版本>（运算 >= > = < <=，版本是点分数字）"
                        ));
                    }
                    r.need.extend(caps.into_iter().map(String::from));
                }
                Some(_) => return Err(format!("无法识别申请词「{w}」（只支持 {REQ_WORDS}）")),
            }
        }
        Ok(r)
    }

    /// 可写多次：后写的数盖过先写的，能力与标记合起来。
    pub fn add(&mut self, o: &Req) {
        self.cpus = o.cpus.or(self.cpus);
        self.mem = o.mem.or(self.mem);
        self.disk = o.disk.or(self.disk);
        self.fallback = o.fallback.or(self.fallback);
        self.timeout = o.timeout.or(self.timeout);
        self.wait = o.wait.or(self.wait);
        self.need.extend(o.need.iter().cloned());
        self.local |= o.local;
        self.own |= o.own;
        self.long |= o.long;
        self.prio |= o.prio;
    }
}

/// `need=` 里一项的比较运算。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Ge,
    Gt,
    Eq,
    Le,
    Lt,
}

/// 运算的写法（先认两个字的）。
const OPS: [(&str, Op); 5] = [
    (">=", Op::Ge),
    ("<=", Op::Le),
    (">", Op::Gt),
    ("<", Op::Lt),
    ("=", Op::Eq),
];

/// 点分数字：`3` · `3.2` · `3.12.1`。
fn is_version(v: &str) -> bool {
    !v.is_empty()
        && v.split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}

/// 拆一个能力词：`tmux` ⇒ (`tmux`, 无)；`tmux>=3.2` ⇒ (`tmux`, (>=, `3.2`))。名字空 · 运算后面不是点分数字 ⇒ None。
fn split_need(w: &str) -> Option<(&str, Option<(Op, &str)>)> {
    let Some(i) = w.find(['<', '>', '=']) else {
        return (!w.is_empty()).then_some((w, None));
    };
    let (name, rest) = w.split_at(i);
    let (op, v) = OPS
        .iter()
        .find_map(|(s, op)| rest.strip_prefix(s).map(|v| (*op, v)))?;
    (!name.is_empty() && is_version(v)).then_some((name, Some((op, v))))
}

/// 申请词 `need=` 里一项的能力名（`tmux>=3.2` ⇒ `tmux`）。
pub fn need_name(w: &str) -> &str {
    w.find(['<', '>', '=']).map_or(w, |i| &w[..i])
}

/// 一串申请词里有没有哪一个的能力名是 `cap`（按能力找声明里的项用）。
pub fn wants_cap(needs: &BTreeSet<String>, cap: &str) -> bool {
    needs.iter().any(|w| need_name(w) == cap)
}

/// 两个点分版本逐段比数，段数少的补 0（`3.2` ＝ `3.2.0`，`10.0` ＞ `9.9`）；不是数的段当 0。
pub fn ver_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let seg = |v: &str| -> Vec<u64> { v.split('.').map(|s| s.parse().unwrap_or(0)).collect() };
    let (a, b) = (seg(a), seg(b));
    (0..a.len().max(b.len()))
        .map(|i| {
            a.get(i)
                .copied()
                .unwrap_or(0)
                .cmp(&b.get(i).copied().unwrap_or(0))
        })
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// 一个申请词对一台报的能力（名字）与值满足没有：不带运算的报了这项能力就满足；
/// 带运算的还要报了值、值与版本比得过。
pub fn need_met(w: &str, caps: &BTreeSet<String>, vals: &BTreeMap<String, String>) -> bool {
    use std::cmp::Ordering::*;
    let Some((name, cmp)) = split_need(w) else {
        return false;
    };
    if !caps.contains(name) {
        return false;
    }
    let Some((op, want)) = cmp else { return true };
    let Some(have) = vals.get(name) else {
        return false;
    };
    let o = ver_cmp(have, want);
    match op {
        Op::Ge => o != Less,
        Op::Gt => o == Greater,
        Op::Eq => o == Equal,
        Op::Le => o != Greater,
        Op::Lt => o == Less,
    }
}

/// 一串申请词里那台没满足的那几个（原样）。
pub fn unmet(
    needs: &BTreeSet<String>,
    caps: &BTreeSet<String>,
    vals: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    needs
        .iter()
        .filter(|w| !need_met(w, caps, vals))
        .cloned()
        .collect()
}

/// 项目默认表的一行：`req = <申请词…> -- <命令类>`；命令类 `*` ⇒ `class` 空。
#[derive(Debug, Clone, PartialEq)]
pub struct ReqRow {
    pub req: Req,
    pub class: Vec<String>,
}

impl ReqRow {
    pub fn parse(line: &str) -> Result<ReqRow, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(dash) = words.iter().position(|w| *w == "--") else {
            return Err(format!(
                "「{line}」没有 `--`（写成 req = <申请词…> -- <命令类>）"
            ));
        };
        let req = Req::parse(words[..dash].iter().copied())?;
        let class: Vec<String> = words[dash + 1..].iter().map(|w| base(w)).collect();
        match class.as_slice() {
            [] => Err(format!(
                "「{line}」`--` 后面没有命令类（要匹配所有命令请写 *）"
            )),
            [s] if s == "*" => Ok(ReqRow {
                req,
                class: Vec::new(),
            }),
            c if c.iter().any(|w| w == "*") => Err(format!("「{line}」* 只能单独写")),
            _ => Ok(ReqRow { req, class }),
        }
    }
}

/// 一个词取最后一段（`/` 之后）。
fn base(w: &str) -> String {
    w.rsplit('/').next().unwrap_or("").to_string()
}

/// 打头的 `X=…` 赋值（变量名照 shell 的写法）。
fn is_assignment(w: &str) -> bool {
    w.split_once('=').is_some_and(|(k, _)| {
        k.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// 命令类照的词：去掉打头的 `X=…` 赋值与 `-` · `+` 起头的词，每个词取最后一段。
pub fn class_words(argv: &[String]) -> Vec<String> {
    argv.iter()
        .skip_while(|w| is_assignment(w))
        .filter(|w| !w.starts_with('-') && !w.starts_with('+'))
        .map(|w| base(w))
        .collect()
}

/// 默认表里这条命令那一类：类是命令打头几个词、取最长的那一行（一样长取先写的）；没有 ⇒ None（再看 `*` 行）。
pub fn pick_row<'a>(rows: &'a [ReqRow], argv: &[String]) -> Option<&'a ReqRow> {
    let words = class_words(argv);
    rows.iter()
        .filter(|r| !r.class.is_empty() && words.starts_with(&r.class))
        .fold(None, |best: Option<&ReqRow>, r| match best {
            Some(b) if b.class.len() >= r.class.len() => Some(b),
            _ => Some(r),
        })
}

/// 命令第一个词（去掉打头的 `X=…` 赋值）不带 `/`、本机 PATH（调用方的；没有 ⇒ `/usr/bin:/bin`）里找不到 ⇒ 那个词。
pub fn missing_program(argv: &[String], vars: &Vars) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let prog = argv.iter().find(|w| !is_assignment(w))?;
    if prog.contains('/') {
        return None;
    }
    let path = vars
        .get("PATH")
        .map(String::as_str)
        .unwrap_or("/usr/bin:/bin");
    let found = path.split(':').filter(|d| !d.is_empty()).any(|d| {
        std::fs::metadata(Path::new(d).join(prog))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    });
    (!found).then(|| prog.clone())
}

/// 这一趟的计划。
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// 认出的项目；认不出 ⇒ None（只本机）
    pub project: Option<Project>,
    /// 树根（认不出项目时是当前目录）
    pub root: PathBuf,
    /// 树名：末段 ＋ 路径摘要前 8 位
    pub tree: String,
    /// 起命令的目录
    pub cwd: PathBuf,
    /// 树里的相对目录（空 ＝ 树根，不带头尾的 `/`）
    pub rel: String,
    pub argv: Vec<String>,
    /// 申请的核
    pub cpus: u32,
    /// 申请的内存（G）
    pub mem: f64,
    /// 申请的盘（G）
    pub disk: f64,
    /// 要远端有的能力
    pub needs: BTreeSet<String>,
    /// 会产出进仓文件（申请词 own）
    pub own: bool,
    /// 只本机：为什么
    pub local: Option<String>,
    /// 占位久的长活（申请词 long）：主机表那台写了 `long=<N>` ⇒ 只拿第 1～N 个位
    pub long: bool,
    /// 插队（申请词 prio · DEVSCHED_PRIO）
    pub prio: bool,
    /// 申请写的 fallback 分钟数（没写 ⇒ 照主机表本机那一行）
    pub fallback: Option<u32>,
    /// 申请词定的整趟时限（调用方 ＞ 默认表这一类 ＞ `*` 行）；没定 ⇒ None，派到哪台再照项目配置 · 主机表 · 默认补（`dispatch::trip_limit_from`）
    pub timeout: Option<Limit>,
    /// 申请词定的排队上限（同上）；没定 ⇒ None，照项目配置 · 默认补（`dispatch::wait_limit_from`）
    pub wait: Option<Limit>,
    /// 产物目录（几个；同一台上同一个、或一个包含另一个的，同一时刻只一趟）
    pub targets: Vec<PathBuf>,
    /// 调用方的环境（带去远端的从这里挑）
    pub vars: Vars,
}

/// 摘要前 8 位。
pub fn digest8(s: &str) -> String {
    devsched_wire::digest(s.as_bytes())[..8].to_string()
}

/// 树名：树根路径摘要前 8 位（跨趟不变）。远端树在 `<根>/projects/<项目>/<树名>`，长度不跟本机树根末段走
/// （带末段时远端树比本机长出二十几字节，tmux 套接字一类按路径长度算的在远端先超）。
pub fn tree_name(root: &Path) -> String {
    digest8(&root.to_string_lossy())
}

/// 调度记录里那一列：树根末段 ＋ 树名，人认得出是哪棵。
/// 日志里记的命令头：程序名（去掉路径）与其后不带 `-` 起头的至多两个词；前头的 `X=…` 赋值跳过。
/// 像凭据的词（带 `=` · token · key · secret · password · passwd · credential · `.ssh`，或有字母数字 `._+-` 之外的字）
/// 与其后都不记；程序名本身就像 ⇒ `-`。
pub fn cmd_head(argv: &[String]) -> String {
    fn shady(w: &str) -> bool {
        let l = w.to_lowercase();
        w.contains('=')
            || ["token", "key", "secret", "passw", "credential", ".ssh"]
                .iter()
                .any(|b| l.contains(b))
    }
    fn plain(w: &str) -> bool {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    }
    let mut words = argv
        .iter()
        .skip_while(|w| w.contains('=') && !w.starts_with('-') && !w.contains('/'));
    let Some(prog) = words.next() else {
        return "-".into();
    };
    let base = |w: &str| w.rsplit('/').next().unwrap_or("").to_string();
    if shady(prog) || !plain(&base(prog)) {
        return "-".into();
    }
    let mut head = vec![base(prog)];
    for w in words.take(2) {
        if w.starts_with('-') || shady(w) || !plain(&base(w)) {
            break;
        }
        head.push(base(w));
    }
    head.join(" ")
}

pub fn tree_label(root: &Path, tree: &str) -> String {
    let last = root
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "root".into());
    format!("{last}-{tree}")
}

/// 从 `cwd` 往上，第一个带某个项目 marker 的目录；同一层几个项目都认得 ⇒ 项目文件名排前的那个。
pub fn find_tree<'a>(cwd: &Path, projects: &'a [Project]) -> Option<(&'a Project, PathBuf)> {
    let mut d = Some(cwd);
    while let Some(x) = d {
        for p in projects {
            let m = p.get("marker");
            if !m.is_empty() && x.join(m).exists() {
                return Some((p, x.to_path_buf()));
            }
        }
        d = x.parent();
    }
    None
}

fn flag(vars: &Vars, name: &str) -> bool {
    vars.get(name).is_some_and(|v| v == "1")
}

/// 定这一趟的计划。`caller` ＝ 调用方写的申请（`--req` 几回合起来，`--local` 就是 `local`）。
pub fn make_plan(
    projects: &[Project],
    cwd: &Path,
    argv: &[String],
    vars: &Vars,
    caller: &Req,
) -> (Plan, Vec<String>) {
    let mut notes = Vec::new();
    let found = find_tree(cwd, projects);
    let (project, root) = match found {
        Some((p, r)) => (Some(p.clone()), r),
        None => (None, cwd.to_path_buf()),
    };
    let rel = cwd
        .strip_prefix(&root)
        .map(|r| r.to_string_lossy().to_string())
        .unwrap_or_default();
    let rows = match &project {
        Some(p) => p.reqs().unwrap_or_else(|e| {
            notes.push(format!("项目配置 {} 的 req 写法有误：{e}", p.name));
            Vec::new()
        }),
        None => Vec::new(),
    };
    let class = pick_row(&rows, argv);
    let star = rows.iter().find(|r| r.class.is_empty());
    // 核 · 内存 · 盘：调用方 ＞ 这一类 ＞ `*` 行 ＞ 内置默认，取最前面写了的
    let layers: Vec<&Req> = [Some(caller), class.map(|r| &r.req), star.map(|r| &r.req)]
        .into_iter()
        .flatten()
        .collect();
    let cpus = layers.iter().find_map(|r| r.cpus).unwrap_or(BUILTIN_CPUS);
    let mem = layers.iter().find_map(|r| r.mem).unwrap_or(BUILTIN_MEM);
    let disk = layers.iter().find_map(|r| r.disk).unwrap_or(BUILTIN_DISK);
    let fallback = layers.iter().find_map(|r| r.fallback);
    // 时限：调用方写的记「申请」，表里那几行写的记「项目配置」
    let limit_of = |pick: fn(&Req) -> Option<u64>| {
        pick(caller)
            .map(|s| Limit::new(s, LimitFrom::Req))
            .or_else(|| {
                layers[1..]
                    .iter()
                    .find_map(|r| pick(r))
                    .map(|s| Limit::new(s, LimitFrom::Project))
            })
    };
    let (timeout, wait) = (limit_of(|r| r.timeout), limit_of(|r| r.wait));
    // 能力：调用方的 ＋ 表里那一行（这一类，没有 ⇒ `*` 行）；标记见下
    let row = class.or(star);
    // 调用方写了申请（任何一个申请词）⇒ `*` 行与内置默认的 local · own · long · prio 不并进来、long · prio 只听调用方的；
    //   具体那一类写的 own · local 照并（会改仓文件的、只本机的那一类，不因调用方写了个数就出去）。一个都没写 ⇒ 照表里那一行
    //   只写了时限（timeout · wait）不算：时限不管派到哪
    let placed = Req {
        timeout: None,
        wait: None,
        ..caller.clone()
    };
    let wrote =
        placed != Req::default() || flag(vars, "DEVSCHED_PRIO") || flag(vars, "DEVSCHED_LOCAL");
    let mut req = caller.clone();
    match row {
        Some(r) if wrote => {
            req.need.extend(r.req.need.iter().cloned());
            if !r.class.is_empty() {
                req.own |= r.req.own;
            }
        }
        Some(r) => req.add(&r.req),
        None => {}
    }
    let mut plan = Plan {
        project: project.clone(),
        tree: tree_name(&root),
        root: root.clone(),
        cwd: cwd.to_path_buf(),
        rel,
        argv: argv.to_vec(),
        cpus,
        mem,
        disk,
        fallback,
        timeout,
        wait,
        needs: req.need.clone(),
        own: req.own,
        local: None,
        long: req.long,
        prio: req.prio || flag(vars, "DEVSCHED_PRIO"),
        targets: Vec::new(),
        vars: vars.clone(),
    };
    let Some(p) = project else {
        plan.local = Some("无法识别是哪个项目的树".into());
        return (plan, notes);
    };
    plan.local = if caller.local {
        Some("调用方写了 local".into())
    } else if flag(vars, "DEVSCHED_LOCAL") {
        Some("DEVSCHED_LOCAL=1".into())
    } else if let Some(r) = row.filter(|r| r.req.local && (!wrote || !r.class.is_empty())) {
        Some(if r.class.is_empty() {
            "默认表 * 行写了 local".into()
        } else {
            format!("默认表「{}」那一行写了 local", r.class.join(" "))
        })
    } else if row.is_none() && !wrote {
        Some("默认表里没有这一类，也没有 * 行（内置默认只在本机运行）".into())
    } else if plan.own && p.list("pull").is_empty() && p.list("pulldirs").is_empty() {
        Some("申请了 own，但项目未写 pull 或 pulldirs".into())
    } else {
        None
    };
    // 产物目录：命令里的 CARGO_TARGET_DIR=… ＞ 调用方环境 ＞ 段声明的 DEVSCHED_BUILD（几个，树里相对目录）＞ 项目 build
    let cargo_target = argv
        .iter()
        .filter_map(|a| {
            a.strip_prefix("CARGO_TARGET_DIR=")
                .filter(|v| v.starts_with('/'))
        })
        .next_back()
        .map(PathBuf::from)
        .or_else(|| {
            vars.get("CARGO_TARGET_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        });
    let declared: Vec<PathBuf> = vars
        .get("DEVSCHED_BUILD")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter_map(crate::segs::rel_dir)
                .map(|d| root.join(d))
                .collect()
        })
        .unwrap_or_default();
    plan.targets = match cargo_target {
        Some(t) => vec![t],
        None if !declared.is_empty() => declared,
        None => {
            // 跟段声明的同一种写法（锁的摘要按路径字面算，写法不一就成了两把）
            let b = p.get("build");
            match crate::segs::rel_dir(b) {
                Some(r) => vec![root.join(r)],
                None if b.is_empty() => Vec::new(),
                None => {
                    notes.push(format!(
                        "项目配置 build「{b}」不是树里的相对目录（不允许绝对路径、.. 或树根）：本次作业不锁产物目录"
                    ));
                    Vec::new()
                }
            }
        }
    };
    (plan, notes)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config::{fixtures, Config};
    use crate::testkit::TempDir;

    pub(crate) fn sv(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    fn tree() -> (TempDir, Config) {
        let t = TempDir::new("plan");
        std::fs::create_dir_all(t.path().join("w1/tests/scripts")).unwrap();
        std::fs::write(t.path().join("w1/tests/scripts/quick-check.sh"), "").unwrap();
        std::fs::create_dir_all(t.path().join("w1/src/frontend/shell")).unwrap();
        (t, Config::load(&fixtures()).unwrap())
    }

    fn caps(xs: &[&str]) -> BTreeSet<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    fn req(words: &str) -> Req {
        Req::parse(words.split_whitespace()).unwrap()
    }

    /// 不带申请的命令照默认表里它那一类（打头几个词，取最长；去掉打头的赋值与 - + 起头的词）；表里没有的照 `*` 行。
    #[test]
    fn request_comes_from_the_table_row_of_the_command_class() {
        let (t, c) = tree();
        let cwd = t.path().join("w1/src/frontend/shell");
        let plan = |argv: &[&str], caller: &Req| {
            make_plan(&c.projects, &cwd, &sv(argv), &Vars::new(), caller)
        };
        let (p, notes) = plan(
            &["cargo", "+nightly", "test", "--lib", "x"],
            &Req::default(),
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(p.project.as_ref().unwrap().name, "alpha");
        assert_eq!(p.root, t.path().join("w1"));
        assert_eq!(p.rel, "src/frontend/shell");
        assert_eq!((p.cpus, p.mem), (8, 6.0));
        assert_eq!(p.needs, caps(&["cargo", "tmuxnew"]));
        assert_eq!(p.local, None);
        assert!(!p.own && !p.prio && !p.long);
        assert_eq!(p.targets, [t.path().join("w1/.build")]);
        assert_eq!(p.tree.len(), 8);
        let (q, _) = plan(
            &["TMUX_TMPDIR=/x/tmux", "/usr/bin/cargo", "test"],
            &Req::default(),
        );
        assert_eq!((q.cpus, q.mem, &q.needs), (8, 6.0, &p.needs), "同一类");
        let (q, _) = plan(&["cargo", "test", "bless"], &Req::default());
        assert!(q.own && q.needs.contains("cargo"), "最长的那一类");
        let (q, _) = plan(&["cargo", "clippy", "--all"], &Req::default());
        assert_eq!((q.cpus, q.mem), (4, 2.0));
        let (q, _) = plan(&["npm", "ci"], &Req::default());
        assert_eq!(q.local.as_deref(), Some("默认表 * 行写了 local"));
        assert_eq!((q.cpus, q.mem, q.disk), (1, 1.0, 0.0), "内置默认的数");
    }

    /// 调用方写的数盖过表里的，能力合起来；调用方写了申请 ⇒ 表 `*` 行的标记不并进来（具体那一类的 own · local 照并，见 request.rs）。
    #[test]
    fn callers_request_overrides_numbers_and_adds_flags() {
        let (t, c) = tree();
        let cwd = t.path().join("w1");
        let plan = |argv: &[&str], caller: &Req| {
            make_plan(&c.projects, &cwd, &sv(argv), &Vars::new(), caller).0
        };
        let p = plan(&["cargo", "test"], &req("mem=2 need=gui"));
        assert_eq!((p.cpus, p.mem), (8, 2.0), "核照表");
        assert_eq!(p.needs, caps(&["cargo", "gui", "tmuxnew"]));
        let p = plan(&["cargo", "test"], &req("local prio long own"));
        assert_eq!(p.local.as_deref(), Some("调用方写了 local"));
        assert!(p.prio && p.long && p.own);
        let p = plan(&["npm", "ci"], &req("cpus=2"));
        assert_eq!(p.local, None, "调用方写了申请 ⇒ 表 * 行的 local 不并进来");
        assert_eq!(p.cpus, 2);
    }

    /// 表里没有这一类、也没有 `*` 行 ⇒ 内置默认只本机。
    #[test]
    fn without_a_star_row_unknown_commands_stay_local() {
        let (t, c) = tree();
        let inner = t.path().join("b");
        std::fs::create_dir_all(inner.join("crates/beta-core")).unwrap();
        std::fs::write(inner.join("crates/beta-core/Cargo.toml"), "").unwrap();
        let plan = |argv: &[&str]| {
            make_plan(
                &c.projects,
                &inner,
                &sv(argv),
                &Vars::new(),
                &Req::default(),
            )
            .0
        };
        let p = plan(&["cargo", "build"]);
        assert_eq!(p.project.as_ref().unwrap().name, "beta");
        assert_eq!((p.local.as_deref(), &p.needs), (None, &caps(&["cargo"])));
        assert_eq!(
            plan(&["make"]).local.as_deref(),
            Some("默认表里没有这一类，也没有 * 行（内置默认只在本机运行）")
        );
        assert!(plan(&["pb", "where"]).local.is_some());
    }

    /// 申请词写错一个 ⇒ 说哪个；默认表的行写错 ⇒ 说哪一行。
    #[test]
    fn request_words_and_rows_say_what_is_wrong() {
        for (bad, says) in [
            ("mem=lots", "mem=lots"),
            ("cpus=0", "cpus=0"),
            ("cpus=1.5", "cpus=1.5"),
            ("need=", "need="),
            ("fast", "无法识别申请词「fast」"),
            ("gpu=1", "gpu=1"),
        ] {
            let e = Req::parse([bad]).unwrap_err();
            assert!(e.contains(says), "{bad} ⇒ {e}");
        }
        let r = req("cpus=8 mem=0.5 disk=3 need=a,b need=c local own long prio fallback=0");
        assert_eq!((r.cpus, r.mem, r.disk), (Some(8), Some(0.5), Some(3.0)));
        assert_eq!(r.fallback, Some(0));
        assert!(Req::parse(["fallback=x"])
            .unwrap_err()
            .contains("fallback=x"));
        assert_eq!(r.need, caps(&["a", "b", "c"]));
        assert!(r.local && r.own && r.long && r.prio);
        assert!(ReqRow::parse("local cargo").unwrap_err().contains("--"));
        assert!(ReqRow::parse("local --").is_err());
        assert!(ReqRow::parse("local -- cargo *").is_err());
        assert_eq!(ReqRow::parse("-- *").unwrap().class, Vec::<String>::new());
    }

    /// `need=<能力><运算><版本>`：那台报了这项能力且报了值、按点分段比得过才满足；不带运算的报了就满足。
    #[test]
    fn need_words_compare_reported_versions() {
        let host = |xs: &[(&str, Option<&str>)]| {
            let c: BTreeSet<String> = xs.iter().map(|(n, _)| n.to_string()).collect();
            let v: BTreeMap<String, String> = xs
                .iter()
                .filter_map(|(n, v)| v.map(|v| (n.to_string(), v.to_string())))
                .collect();
            (c, v)
        };
        let met = |w: &str, xs: &[(&str, Option<&str>)]| {
            let (c, v) = host(xs);
            need_met(w, &c, &v)
        };
        assert_eq!(
            req("need=cargo,tmux>=3.2").need,
            caps(&["cargo", "tmux>=3.2"])
        );
        assert!(met("tmux>=3.2", &[("tmux", Some("3.5"))]));
        assert!(!met("tmux>=3.2", &[("tmux", Some("3.1"))]));
        assert!(!met("tmux>=3.2", &[("tmux", None)]), "只报名不报值的不满足");
        assert!(!met("tmux>=3.2", &[("zz", Some("9"))]));
        for (op, ok) in [
            (">=", true),
            ("=", true),
            ("<=", true),
            (">", false),
            ("<", false),
        ] {
            assert_eq!(
                met(&format!("tmux{op}3.2"), &[("tmux", Some("3.2.0"))]),
                ok,
                "{op}"
            );
        }
        assert!(met("tmux<3.2", &[("tmux", Some("3.1.9"))]));
        assert!(met("tmux>9.9", &[("tmux", Some("10.0"))]), "按段比数不比字");
        assert!(met("tmux", &[("tmux", None)]));
        assert!(met("tmux", &[("tmux", Some("1"))]));
        assert_eq!(need_name("tmux>=3.2"), "tmux");
        assert_eq!(need_name("tmux"), "tmux");
        assert_eq!(ver_cmp("3.10", "3.9"), std::cmp::Ordering::Greater);
        for bad in [
            "need=tmux>=",
            "need=tmux>=3.x",
            "need=>=3",
            "need=tmux=>3",
            "need=tmux>=3.",
        ] {
            let e = Req::parse([bad]).unwrap_err();
            assert!(e.contains(bad), "{bad} ⇒ {e}");
        }
        let (c, v) = host(&[("tmux", Some("3.5")), ("cargo", None)]);
        let want = caps(&["cargo", "tmux>=3.2", "tmux<3", "gui", "cargo>=1"]);
        assert_eq!(unmet(&want, &c, &v), caps(&["tmux<3", "gui", "cargo>=1"]));
    }

    /// 命令第一个词（打头的赋值不算）不带 `/`、PATH 里没有 ⇒ 当场说出它；带 `/` 的不查。
    #[test]
    fn a_program_not_on_path_is_named() {
        let t = TempDir::new("path");
        let bin = t.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(bin.join("plain"), "").unwrap();
        let mut v = Vars::new();
        v.insert("PATH".into(), format!("/nonexistent:{}", bin.display()));
        let miss = |a: &[&str]| missing_program(&sv(a), &v);
        assert_eq!(miss(&["status"]).as_deref(), Some("status"));
        assert_eq!(miss(&["X=1", "status", "x"]).as_deref(), Some("status"));
        assert_eq!(miss(&["plain"]).as_deref(), Some("plain"), "不能执行的不算");
        assert_eq!(miss(&["tool", "x"]), None);
        assert_eq!(miss(&["./status"]), None, "带 / 的不查");
        assert_eq!(
            missing_program(&sv(&["sh"]), &Vars::new()),
            None,
            "没有 PATH ⇒ /usr/bin:/bin"
        );
    }

    #[test]
    fn tree_name_length_does_not_follow_the_root_name() {
        // 远端树路径 ＝ <根>/projects/<项目>/<树名>：树名跟着本机树根末段变长，套接字一类按路径长度算的就在远端先超
        let short = tree_name(Path::new("/r/w"));
        let long = tree_name(Path::new(&format!("/r/{}", "x".repeat(40))));
        assert_eq!(short.len(), long.len(), "{short} · {long}");
        assert_ne!(short, long);
    }

    #[test]
    fn env_switches_count_as_a_written_request() {
        let (t, c) = tree();
        let mut v = Vars::new();
        v.insert("DEVSCHED_PRIO".into(), "1".into());
        let (p, _) = make_plan(
            &c.projects,
            &t.path().join("w1"),
            &sv(&["npm", "ci"]),
            &v,
            &Req::default(),
        );
        assert_eq!(
            p.local, None,
            "DEVSCHED_PRIO=1 同 --req prio：表 * 行的 local 不并进来"
        );
        assert!(p.prio);
    }

    #[test]
    fn env_flags_and_target() {
        let (t, c) = tree();
        let cwd = t.path().join("w1");
        let none = Req::default();
        let mut v = Vars::new();
        v.insert("DEVSCHED_PRIO".into(), "1".into());
        v.insert("CARGO_TARGET_DIR".into(), "/elsewhere/t".into());
        let (p, _) = make_plan(&c.projects, &cwd, &sv(&["cargo", "test"]), &v, &none);
        assert!(p.prio);
        assert_eq!(p.targets, [PathBuf::from("/elsewhere/t")]);
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["env", "CARGO_TARGET_DIR=/x/y", "cargo", "check"]),
            &v,
            &req("local"),
        );
        assert_eq!(p.targets, [PathBuf::from("/x/y")]);
        assert_eq!(p.local.as_deref(), Some("调用方写了 local"));
        // 隔着几层脚本加不了参数的：DEVSCHED_LOCAL=1 同 local
        v.insert("DEVSCHED_LOCAL".into(), "1".into());
        let (p, _) = make_plan(&c.projects, &cwd, &sv(&["cargo", "test"]), &v, &none);
        assert_eq!(p.local.as_deref(), Some("DEVSCHED_LOCAL=1"));
    }

    /// 段声明的产物目录（`DEVSCHED_BUILD`，几个、各接在树根下）盖过项目 `build`、被 `CARGO_TARGET_DIR` 盖过；
    /// 不是树里相对路径的那几个不认，一个都不认 ⇒ 照项目 `build`。
    #[test]
    fn segment_build_dirs_sit_between_cargo_target_dir_and_project_build() {
        let (t, c) = tree();
        let cwd = t.path().join("w1");
        let root = t.path().join("w1");
        let mut v = Vars::new();
        v.insert("DEVSCHED_BUILD".into(), ".build/backend, .build/x".into());
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &v,
            &Req::default(),
        );
        assert_eq!(
            p.targets,
            [root.join(".build/backend"), root.join(".build/x")]
        );
        v.insert("DEVSCHED_BUILD".into(), "./.build//backend/".into());
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &v,
            &Req::default(),
        );
        assert_eq!(
            p.targets,
            [root.join(".build/backend")],
            "同一个目录同一个写法"
        );
        v.insert("DEVSCHED_BUILD".into(), "/abs,../up,.,,".into());
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &v,
            &Req::default(),
        );
        assert_eq!(p.targets, [root.join(".build")], "都不认 ⇒ 项目 build");
        v.insert("DEVSCHED_BUILD".into(), ".build/backend".into());
        v.insert("CARGO_TARGET_DIR".into(), "/elsewhere/t".into());
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &v,
            &Req::default(),
        );
        assert_eq!(p.targets, [PathBuf::from("/elsewhere/t")]);
    }

    /// 项目配置 `build` 也照同一种写法规整（跟各段的上层目录锁是同一把）；不是树里相对目录 ⇒ 不锁、说一句。
    #[test]
    fn project_build_is_normalised_like_segment_ones() {
        let (t, mut c) = tree();
        let cwd = t.path().join("w1");
        let set = |c: &mut Config, b: &str| {
            for p in c.projects.iter_mut() {
                p.keys.insert("build".into(), b.into());
            }
        };
        set(&mut c, "./.build/");
        let (p, _) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &Vars::new(),
            &Req::default(),
        );
        assert_eq!(p.targets, [t.path().join("w1/.build")]);
        set(&mut c, ".");
        let (p, notes) = make_plan(
            &c.projects,
            &cwd,
            &sv(&["cargo", "check"]),
            &Vars::new(),
            &Req::default(),
        );
        assert!(p.targets.is_empty());
        assert!(notes.iter().any(|n| n.contains("build")), "{notes:?}");
    }

    /// 命令头：程序名（去掉路径）与其后不带 `-` 起头的至多两个词；像凭据的那个词与其后都不记。
    #[test]
    fn command_head_keeps_program_and_subcommand_and_never_credentials() {
        let h = |a: &[&str]| cmd_head(&sv(a));
        assert_eq!(h(&["cargo", "test", "--lib", "-p", "x"]), "cargo test");
        assert_eq!(
            h(&["/usr/bin/bash", "scripts/snapshot.sh", "base", "more"]),
            "bash snapshot.sh base"
        );
        assert_eq!(h(&["bash", "-c", "echo $TOKEN"]), "bash");
        assert_eq!(
            h(&["X=1", "GH_TOKEN=abc", "gh", "pr", "list"]),
            "gh pr list"
        );
        assert_eq!(h(&["curl", "https://h/x?token=abc"]), "curl");
        assert_eq!(h(&["ssh", "/home/u/.ssh/id_x"]), "ssh");
        assert_eq!(h(&["/home/u/.ssh/run", "x"]), "-");
        assert_eq!(h(&["tool", "my-secret", "after"]), "tool");
        assert_eq!(h(&["tool", "hunter2password"]), "tool");
        assert_eq!(h(&["tool", "Passwd"]), "tool");
        assert_eq!(h(&["cat", "credentials.json"]), "cat");
        assert_eq!(h(&["az", "apikey"]), "az");
        assert_eq!(h(&["az", "Token"]), "az");
        assert_eq!(h(&["echo", "a b"]), "echo");
        assert_eq!(h(&["TOKEN=1"]), "-");
        assert_eq!(h(&[]), "-");
    }

    #[test]
    fn own_goes_out_only_when_the_project_says_what_to_pull_back() {
        let (t, mut c) = tree();
        let cwd = t.path().join("w1");
        let argv = sv(&["cargo", "test", "bless"]);
        let (p, _) = make_plan(&c.projects, &cwd, &argv, &Vars::new(), &Req::default());
        assert!(p.own);
        assert_eq!(
            p.local, None,
            "写了 pulldirs ⇒ 照常挑台（只可信机器由 may_send 管）"
        );
        let alpha = c.projects.iter_mut().find(|p| p.name == "alpha").unwrap();
        alpha.keys.insert("pulldirs".into(), String::new());
        let (p, _) = make_plan(&c.projects, &cwd, &argv, &Vars::new(), &Req::default());
        assert_eq!(
            p.local.as_deref(),
            Some("申请了 own，但项目未写 pull 或 pulldirs")
        );
    }

    #[test]
    fn nearest_marker_wins_across_projects() {
        let (t, c) = tree();
        // w1（alpha）里头嵌一棵 beta 的树
        let inner = t.path().join("w1/vendor/b");
        std::fs::create_dir_all(inner.join("crates/beta-core")).unwrap();
        std::fs::write(inner.join("crates/beta-core/Cargo.toml"), "").unwrap();
        let (p, _) = make_plan(
            &c.projects,
            &inner.join("crates"),
            &sv(&["cargo", "test"]),
            &Vars::new(),
            &Req::default(),
        );
        assert_eq!(p.project.unwrap().name, "beta");
        assert_eq!(p.root, inner);
    }

    #[test]
    fn unknown_tree_is_local_only() {
        let t = TempDir::new("plan-unknown");
        let c = Config::load(&fixtures()).unwrap();
        let (p, _) = make_plan(
            &c.projects,
            t.path(),
            &sv(&["cargo", "test"]),
            &Vars::new(),
            &Req::default(),
        );
        assert!(p.project.is_none());
        assert_eq!(p.local.as_deref(), Some("无法识别是哪个项目的树"));
    }

    /// `timeout=` · `wait=`：秒数，或带单位 s · m · h；0 · 负 · 不是数 · 别的单位 ⇒ 说哪个词。
    #[test]
    fn time_words_take_seconds_or_units_and_refuse_zero() {
        let r = req("timeout=90 wait=30m");
        assert_eq!((r.timeout, r.wait), (Some(90), Some(1800)));
        assert_eq!(req("timeout=90s").timeout, Some(90));
        assert_eq!(req("timeout=8h").timeout, Some(8 * 3600));
        assert_eq!(req("wait=2").wait, Some(2));
        for bad in [
            "timeout=0",
            "timeout=0m",
            "timeout=abc",
            "timeout=-5",
            "timeout=",
            "timeout=3d",
            "timeout=1.5h",
            "wait=0",
            "wait=x",
        ] {
            let e = Req::parse([bad]).unwrap_err();
            assert!(e.contains(bad), "{bad} ⇒ {e}");
        }
    }

    /// 时限：调用方 ＞ 默认表这一类 ＞ `*` 行，各记从哪来；都没写 ⇒ 没定（派活时照项目配置 · 主机表 · 默认补）。
    #[test]
    fn time_limits_come_from_the_caller_then_the_table_rows() {
        let t = TempDir::new("plan-limits");
        std::fs::write(t.path().join("m"), "m").unwrap();
        let projects = vec![Project::parse(
            "p",
            "marker = m\nreq = timeout=8h -- shot\nreq = wait=10m -- *\n",
        )];
        let plan = |argv: &[&str], caller: &str| {
            make_plan(&projects, t.path(), &sv(argv), &Vars::new(), &req(caller)).0
        };
        let p = plan(&["shot"], "");
        assert_eq!(p.timeout, Some(Limit::new(8 * 3600, LimitFrom::Project)));
        assert_eq!(p.wait, Some(Limit::new(600, LimitFrom::Project)));
        let p = plan(&["shot"], "timeout=2 wait=1");
        assert_eq!(p.timeout, Some(Limit::new(2, LimitFrom::Req)));
        assert_eq!(p.wait, Some(Limit::new(1, LimitFrom::Req)));
        let p = plan(&["shot"], "cpus=2");
        assert_eq!(
            p.timeout,
            Some(Limit::new(8 * 3600, LimitFrom::Project)),
            "调用方只写了核：时限照表"
        );
        let bare = vec![Project::parse("p", "marker = m\nreq = -- *\n")];
        let p = make_plan(&bare, t.path(), &sv(&["x"]), &Vars::new(), &Req::default()).0;
        assert_eq!((p.timeout, p.wait), (None, None));
        let star_local = vec![Project::parse("p", "marker = m\nreq = local -- *\n")];
        let p = make_plan(
            &star_local,
            t.path(),
            &sv(&["x"]),
            &Vars::new(),
            &req("timeout=2 wait=5"),
        )
        .0;
        assert!(
            p.local.is_some(),
            "只写了时限不算写了申请：* 行的 local 照并"
        );
    }
}
