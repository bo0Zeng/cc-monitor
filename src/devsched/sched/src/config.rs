//! 主机表与项目配置（各键见 CONFIG.md）。认不得的键照留、不报错。

use crate::plan::ReqRow;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

/// 去法。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Local,
    /// `ssh:<ssh 名>`
    Ssh(String),
}

/// 远端那几行的收场触发缺省：线程留 80 条给用户（到线拒新、贴线连着两回停最新的）· 名下进程至多 256 ·
/// 可用内存低于 1G · 盘剩低于 5G 停最新的 · 闲 3 天清根。
pub const REMOTE_ON: &str = "threads>=nproc-80:refuse,threads>=nproc-80:shed,procs>=256:refuse,procs>256:shed,mem<1:shed,disk<5:shed,idle>=3d:wipe";
/// 不可信台（不是 `trust=own`）另加的缺省：断了 10 分钟清树与产物，断了 12 小时清根。
pub const UNTRUSTED_ON: &str = "lost>=10m:clear,lost>=12h:wipe";
/// 本机那一行的缺省：只停作业，不退、不清。
pub const LOCAL_ON: &str = "mem<1:shed,disk<5:shed";
/// 改了名的主机表键：（旧名, 新名）。主机表的这三个跟申请词 `mem` · `disk` · `cpus` 同名、意思不同（留给用户的 · 那台给我们的上限）。
const RENAMED_KEYS: [(&str, &str); 3] = [
    ("mem", "keep_mem"),
    ("disk", "keep_disk"),
    ("cpus", "max_cpus"),
];
/// 门槛键（只认一个数）与它在 `on=` 里对应的种类（`tmp` 从来没有停线：没有对应的）。
const GATE_KEYS: &[(&str, Option<&str>)] = &[
    ("keep_mem", Some("mem")),
    ("keep_disk", Some("disk")),
    ("psi", Some("psi")),
    ("iopsi", Some("io")),
    ("threads", Some("threads")),
    ("tmp", None),
];

/// 一个能力名的写法：非空，只有字母 · 数字 · `_` · `-`（`sandbox=` 的值照它认）。
fn one_word(v: &str) -> bool {
    !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// 主机表的一行。
#[derive(Debug, Clone, PartialEq)]
pub struct Host {
    pub name: String,
    pub slots: u32,
    pub way: Way,
    /// 选项照写的先后；没有 `=` 的一项值为空
    pub opts: Vec<(String, String)>,
}

impl Host {
    pub fn is_local(&self) -> bool {
        self.way == Way::Local
    }

    /// 远端那台的登记根（`base=`，绝对路径，去掉末尾的 `/`）；没写或不是绝对路径 ⇒ 说一句为什么。
    pub fn base(&self) -> Result<&str, String> {
        self.opt("base")
            .filter(|b| b.starts_with('/'))
            .map(|b| b.trim_end_matches('/'))
            .ok_or_else(|| format!("{} 没写 base=（绝对路径）", self.name))
    }

    /// 那台的信任级别（照选项串，`Trust::from_host_opts`）。
    pub fn trust(&self) -> devsched_policy::Trust {
        devsched_policy::Trust::from_host_opts(&self.opts_string())
    }

    /// 那台是 `trust=own` 的自家机器吗。
    pub fn own(&self) -> bool {
        self.trust() == devsched_policy::Trust::Own
    }

    pub fn opt(&self, k: &str) -> Option<&str> {
        self.opts
            .iter()
            .find(|(x, _)| x == k)
            .map(|(_, v)| v.as_str())
    }

    /// 门槛键的那一个数（放行线 · 给用户留的）；没写或不是数 ⇒ None。
    pub fn gate_num(&self, k: &str) -> Option<f64> {
        self.opt(k)?.trim().parse().ok()
    }

    /// 这台合好的收场触发：缺省（远端 [`REMOTE_ON`] · 本机 [`LOCAL_ON`]）照 `on=` 写的按种类盖过。`on=` 写坏的由 [`HostTable::check`] 先拦下，
    /// 这里读到写坏的就照缺省。
    pub fn on(&self) -> Vec<life_core::Trigger> {
        let defaults = if self.is_local() {
            LOCAL_ON.to_string()
        } else if self.own() {
            REMOTE_ON.to_string()
        } else {
            format!("{REMOTE_ON},{UNTRUSTED_ON}")
        };
        let d = life_core::merge(&[], &life_core::parse(&defaults).unwrap_or_default());
        let written = self
            .opt("on")
            .and_then(|v| life_core::parse(v).ok())
            .unwrap_or_default();
        life_core::merge(&d, &written)
    }

    /// 这一行写得对不对：门槛键只许一个数（停的那一半改写进 `on=`）；`on=` 照收场核心的写法；本机那一行的 `on=` 只许 `mem` `psi` `disk` `io` 配 `shed`。
    pub fn check(&self) -> Result<(), String> {
        // 跟申请词同名两义的三个键改了名（迁法见 CONFIG.md 主机表「删掉的键」；cc-monitor 5.4.0 删这几条拒法）
        for (old, new) in RENAMED_KEYS {
            if let Some(v) = self.opt(old) {
                return Err(format!(
                    "{}：{old}={v} 已改名（申请词也叫 {old}，含义不同）：请改写成 {new}={v}",
                    self.name
                ));
            }
        }
        for (k, kind) in GATE_KEYS {
            if let Some(v) = self.opt(k).filter(|v| v.contains('/')) {
                let (pass, stop) = v
                    .split_once('/')
                    .map_or((v, ""), |(a, b)| (a.trim(), b.trim()));
                let what = if matches!(*k, "keep_mem" | "keep_disk") {
                    "给用户留的"
                } else {
                    "放行线"
                };
                return Err(match kind {
                    Some(kind) => {
                        let cmp = if matches!(*kind, "mem" | "disk") {
                            "<"
                        } else {
                            ">="
                        };
                        format!(
                            "{}：{k}={v} 只接受一个数（{what}）；请改写成 {k}={pass}，停的那一半写进 on=，如 on={kind}{cmp}{stop}:shed",
                            self.name
                        )
                    }
                    None => format!(
                        "{}：{k}={v} 只接受一个数（{what}）；请改写成 {k}={pass}",
                        self.name
                    ),
                });
            }
        }
        // 删掉的键（迁法见 CONFIG.md 主机表「删掉的键」；cc-monitor 5.4.0 删这两条拒法）
        if self.opt("slurm").is_some() {
            return Err(format!(
                "{}：slurm= 已删除；节点要在别的资源里启动，请改写成 wrap=<命令数组，逗号分隔>（节点成为主节点时把自己启动在这个前缀之后）",
                self.name
            ));
        }
        if self.opt("peak").is_some() {
            return Err(format!(
                "{}：peak= 已删除，请删掉这一项（threads 门槛按同类作业实测的峰值线程计算）",
                self.name
            ));
        }
        if let Some(b) = self.opt("boot").filter(|b| !matches!(*b, "0" | "1")) {
            return Err(format!(
                "{}：boot={b} 只接受 1（要开机清理）或 0（不要）",
                self.name
            ));
        }
        self.check_dedicated()?;
        let Some(v) = self.opt("on") else {
            return Ok(());
        };
        let items = life_core::parse(v)
            .map_err(|e| format!("{}：on= {}", self.name, devsched_wire::on_error_words(&e)))?;
        if self.is_local() {
            use life_core::{Item, Kind, Level};
            for i in &items {
                if let Item::On(t) = i {
                    let ok = matches!(t.kind, Kind::Mem | Kind::Psi | Kind::Disk | Kind::Io)
                        && t.level == Level::Shed;
                    if !ok {
                        return Err(format!(
                            "{}：本机那一行的 on= 只允许 mem psi disk io 配 shed（本机的树是用户的工作树：不退出、不清理；拒绝新作业由门槛负责）：{t}",
                            self.name
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// `only_for=` 写的那几样能力（没写 ⇒ 空）。
    pub fn only_for(&self) -> Vec<&str> {
        self.opt("only_for")
            .map(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 专用能力的台接不接这一号（照号的申请 `need`，`idle_s` ＝ 那台闲了几秒）：接 ⇒ None；不接 ⇒ 号上「在等什么」那一句。
    pub fn only_for_why_not(&self, need: &BTreeSet<String>, idle_s: u64) -> Option<String> {
        let caps = self.only_for();
        if caps.is_empty() || caps.iter().any(|c| crate::plan::wants_cap(need, c)) {
            return None;
        }
        let what = format!("只接要 {} 的作业", caps.join(","));
        match self.only_for_idle() {
            None => Some(what),
            Some(m) if idle_s >= m.saturating_mul(60) => None,
            Some(m) => Some(format!(
                "{what}（空闲 {m} 分钟后也接其他作业，目前已空闲 {} 分钟）",
                idle_s / 60
            )),
        }
    }

    /// `only_for_idle=<分钟>` 的那个数（三处都照它读）；没写或不是非负整数 ⇒ None（写坏的由 [`Host::check`] 先拦下）。
    fn only_for_idle(&self) -> Option<u64> {
        self.opt("only_for_idle")?.trim().parse().ok()
    }

    /// 写了 `only_for_idle`：别的号等得到那台（闲到点就接），不算「去不了、等也没用」。
    pub fn only_for_waits(&self) -> bool {
        self.only_for_idle().is_some()
    }

    /// 那台的 `sandbox=<能力>`：那台要报的能力，也是节点起沙箱的程序名（照作业的 PATH 找）；没写或不是一个词 ⇒ None。
    /// 调度与节点不认具体是哪个程序：名字只住在主机表与项目的环境声明里。
    pub fn sandbox(&self) -> Option<&str> {
        self.opt("sandbox").filter(|v| one_word(v))
    }

    /// 这一号在那台进不进沙箱：`Ok(true)` 进 · `Ok(false)` 那台没写 `sandbox` · `Err(能力)` 写了而号的申请 `need`
    /// 里就有起沙箱的那样能力（作业自己要起它：套在沙箱里再起要再开用户命名空间，起不来）。
    pub fn sandbox_for(&self, need: &BTreeSet<String>) -> Result<bool, String> {
        match self.sandbox() {
            None => Ok(false),
            Some(c) if crate::plan::wants_cap(need, c) => Err(c.to_string()),
            Some(_) => Ok(true),
        }
    }

    /// `only_for` · `only_for_idle` · `sandbox` 写得对不对。
    fn check_dedicated(&self) -> Result<(), String> {
        let n = &self.name;
        if self.is_local() {
            for k in ["only_for", "only_for_idle", "sandbox"] {
                if self.opt(k).is_some() {
                    return Err(format!(
                        "{n}：本机那一行不支持 {k}=（本机的作业不经节点、不选择机器）：请删掉这一项"
                    ));
                }
            }
            return Ok(());
        }
        if self.opt("only_for").is_some() && self.only_for().is_empty() {
            return Err(format!(
                "{n}：only_for= 为空：请写该机器专门接收的能力（逗号分隔，如 only_for=<能力>,<能力>），或删掉这一项"
            ));
        }
        if let Some(v) = self.opt("only_for_idle") {
            if self.only_for_idle().is_none() {
                return Err(format!("{n}：only_for_idle={v} 只接受非负整数（分钟）"));
            }
            if self.opt("only_for").is_none() {
                return Err(format!(
                    "{n}：only_for_idle= 要与 only_for=<能力> 一起写（没有 only_for 就接收所有作业）"
                ));
            }
        }
        if let Some(v) = self.opt("sandbox").filter(|v| !one_word(v)) {
            return Err(format!(
                "{n}：sandbox={v} 只接受一个能力名（该机器要报告它，节点按作业的 PATH 查找同名程序启动沙箱）"
            ));
        }
        Ok(())
    }

    pub fn num(&self, k: &str) -> Option<i64> {
        self.opt(k)?.trim().parse().ok()
    }

    /// 选项原样拼回一串（给 `Trust::from_host_opts`）。
    pub fn opts_string(&self) -> String {
        self.opts
            .iter()
            .map(|(k, v)| {
                if v.is_empty() && !k.contains('=') {
                    k.clone()
                } else {
                    format!("{k}={v}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// 主机表；行序 ＝ 挑的先后。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostTable {
    pub hosts: Vec<Host>,
    /// 认不出的行（位数不是数、去法不认得），照实记下
    pub skipped: Vec<String>,
}

impl HostTable {
    pub fn parse(text: &str) -> HostTable {
        let mut t = HostTable::default();
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let mut it = l.split_whitespace();
            let (Some(name), Some(slots), Some(way)) = (it.next(), it.next(), it.next()) else {
                t.skipped.push(line.to_string());
                continue;
            };
            let Ok(slots) = slots.parse::<u32>() else {
                t.skipped.push(line.to_string());
                continue;
            };
            let way = if way == "local" {
                Way::Local
            } else if let Some(d) = way.strip_prefix("ssh:").filter(|d| !d.is_empty()) {
                Way::Ssh(d.to_string())
            } else {
                t.skipped.push(line.to_string());
                continue;
            };
            let opts = it
                .map(|o| match o.split_once('=') {
                    Some((k, v)) => (k.to_string(), v.to_string()),
                    None => (o.to_string(), String::new()),
                })
                .collect();
            t.hosts.push(Host {
                name: name.to_string(),
                slots,
                way,
                opts,
            });
        }
        t
    }

    pub fn get(&self, name: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.name == name)
    }

    pub fn local(&self) -> Option<&Host> {
        self.hosts.iter().find(|h| h.is_local())
    }

    /// 各行写得对不对（[`Host::check`]）：头一处写错的那一句。
    pub fn check(&self) -> Result<(), String> {
        self.hosts.iter().try_for_each(Host::check)
    }
}

/// 一份项目配置。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    /// 文件名去掉 `.conf`
    pub name: String,
    pub keys: BTreeMap<String, String>,
}

impl Project {
    pub fn parse(name: &str, text: &str) -> Project {
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        for line in text.lines() {
            let l = line.trim_start();
            let Some((k, rest)) = l.split_once('=') else {
                continue;
            };
            let k = k.trim_end();
            let ok = k
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
                && k.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !ok {
                continue;
            }
            // 等号后面至多吃一个空白（见 CONFIG.md 项目配置），末尾空白去掉
            let v = rest.strip_prefix([' ', '\t']).unwrap_or(rest).trim_end();
            match keys.get_mut(k) {
                // 默认申请表可写多行：照写的先后一行一项
                Some(prev) if k == "req" => {
                    prev.push('\n');
                    prev.push_str(v);
                }
                _ => {
                    keys.insert(k.to_string(), v.to_string());
                }
            }
        }
        Project {
            name: name.to_string(),
            keys,
        }
    }

    /// 没写或空 ⇒ ""。
    pub fn get(&self, k: &str) -> &str {
        self.keys.get(k).map(|s| s.as_str()).unwrap_or("")
    }

    /// 一串词按空白拆（原样，不做路径展开）。
    pub fn list(&self, k: &str) -> Vec<String> {
        self.get(k)
            .split_whitespace()
            .map(|s| s.to_string())
            .collect()
    }

    /// 默认申请表（`req = <申请词…> -- <命令类>` 几行，照写的先后）；写坏一行 ⇒ 说哪一行为什么。
    pub fn reqs(&self) -> Result<Vec<ReqRow>, String> {
        self.get("req")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(ReqRow::parse)
            .collect()
    }

    /// 读进来之后核一遍：删掉的猜命令的键在 ⇒ 说改写成什么；默认申请表写坏 ⇒ 说哪一行。
    pub fn check(&self) -> Result<(), String> {
        let removed: Vec<String> = self
            .keys
            .keys()
            .filter_map(|k| {
                let (_, to) = REMOVED_KEYS
                    .iter()
                    .find(|(r, _)| k == r || (r.ends_with('_') && k.starts_with(r)))?;
                Some(format!("{k} 已删除，请改写成 {to}"))
            })
            .collect();
        if !removed.is_empty() {
            return Err(format!(
                "{}（见 CONFIG.md「从猜命令改成申请」）",
                removed.join("；")
            ));
        }
        self.reqs().map(|_| ())
    }
}

/// 删掉的猜命令的键 ⇒ 改写成什么（迁法见 CONFIG.md「从猜命令改成申请」）。`need_<能力>` 按前缀认。
pub const REMOVED_KEYS: &[(&str, &str)] = &[
    (
        "remote_if",
        "`req = local -- *`，能出本机的那几类各写一行 `req = <申请词…> -- <命令类>`",
    ),
    ("local_if", "`req = local -- <命令类>`"),
    ("need_own", "`req = own -- <命令类>`"),
    ("need_", "`req = need=<能力> -- <命令类>`"),
    (
        "heavy_if",
        "`req = local cpus=<核> mem=<G> -- <命令类>`（按申请装箱，不再只占第 1 个槽位）",
    ),
    (
        "heavy_prefix",
        "删掉；要的前缀写进调用方的命令里（如 `env GRADLE_OPTS=…`）",
    ),
    ("long_if", "`req = long -- <命令类>`"),
];

/// 一个配置目录：`hosts` ＋ `projects/*.conf`。
#[derive(Debug, Clone)]
pub struct Config {
    pub dir: PathBuf,
    pub hosts: HostTable,
    /// 按文件名排
    pub projects: Vec<Project>,
}

impl Config {
    pub fn load(dir: &Path) -> io::Result<Config> {
        let hosts = HostTable::parse(&std::fs::read_to_string(dir.join("hosts")).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("无法读取主机表 {}：{e}", dir.join("hosts").display()),
            )
        })?);
        hosts.check().map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("主机表 {}：{e}", dir.join("hosts").display()),
            )
        })?;
        let mut projects = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir.join("projects")) {
            let mut files: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "conf"))
                .collect();
            files.sort();
            for f in files {
                let name = f
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                if let Ok(text) = std::fs::read_to_string(&f) {
                    let p = Project::parse(&name, &text);
                    p.check().map_err(|e| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("项目配置 {}：{e}", f.display()),
                        )
                    })?;
                    projects.push(p);
                }
            }
        }
        Ok(Config {
            dir: dir.to_path_buf(),
            hosts,
            projects,
        })
    }

    /// 重读主机表（每一圈）；读不了 · 写错了就留着上一份。
    pub fn reload_hosts(&mut self) {
        if let Ok(text) = std::fs::read_to_string(self.dir.join("hosts")) {
            let t = HostTable::parse(&text);
            if t.check().is_ok() {
                self.hosts = t;
            }
        }
    }
}

/// 配置目录：`--config` ＞ `DEVSCHED_CONFIG` ＞ `~/.config/devsched/`。
pub fn config_dir(flag: Option<&Path>, vars: &BTreeMap<String, String>) -> Option<PathBuf> {
    if let Some(p) = flag {
        return Some(p.to_path_buf());
    }
    if let Some(p) = vars.get("DEVSCHED_CONFIG").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    vars.get("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| Path::new(h).join(".config/devsched"))
}

#[cfg(test)]
pub(crate) fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_hosts_parse_like_the_bash_table() {
        let c = Config::load(&fixtures()).unwrap();
        let names: Vec<&str> = c.hosts.hosts.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta", "gamma", "delta", "local"]);
        assert_eq!(c.hosts.skipped.len(), 1, "位数不是数的那一行认不出");
        let delta = c.hosts.get("delta").unwrap();
        assert_eq!(delta.slots, 3);
        assert_eq!(delta.way, Way::Ssh("delta".into()));
        assert_eq!(delta.gate_num("keep_mem"), Some(6.0), "留 6");
        assert_eq!(delta.num("max_cpus"), Some(8));
        assert_eq!(delta.opt("futurekey"), Some("xyz"), "认不得的键照留");
        assert_eq!(delta.opt("caps"), Some("gui,node,tmux,tmuxnew"));
        assert!(delta.opts_string().contains("trust=own"));
        let alpha = c.hosts.get("alpha").unwrap();
        assert_eq!(
            alpha.opt("wrap"),
            Some("sudo,-n,/usr/local/sbin/node-slice")
        );
        assert_eq!(alpha.gate_num("psi"), Some(25.0));
        assert_eq!(
            life_core::render(&alpha.on()),
            "threads>=nproc-80:refuse,threads>=nproc-80:shed,procs>=256:refuse,procs>256:shed,mem<1:shed,disk<5:shed,idle>=259200s:wipe,lost>=600s:clear,lost>=43200s:wipe,psi>=60:shed"
        );
        assert!(c.hosts.local().unwrap().is_local());
        assert_eq!(c.hosts.local().unwrap().num("fallback"), Some(15));
    }

    /// 删掉的主机表键：`slurm=` · `peak=` 读到 ⇒ 那一行不过检查（整份退 2），那一句点名它与改法。
    #[test]
    fn retired_host_keys_refuse_the_table_and_say_the_rewrite() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let e = one("a 1 ssh:a slurm=-p,cpu").check().unwrap_err();
        assert!(e.contains("slurm=") && e.contains("wrap="), "{e}");
        let e = one("a 1 ssh:a threads=150 peak=80").check().unwrap_err();
        assert!(e.contains("peak=") && e.contains("删掉"), "{e}");
        assert!(one("a 1 ssh:a wrap=sudo,-n,/x").check().is_ok());
        // 主机表的 mem · disk · cpus 跟申请词同名两义：改名 keep_mem · keep_disk · max_cpus，旧名退 2、说改成什么
        for (old, new) in [
            ("mem=6", "keep_mem=6"),
            ("disk=10", "keep_disk=10"),
            ("cpus=8", "max_cpus=8"),
        ] {
            let e = one(&format!("a 1 ssh:a {old}")).check().unwrap_err();
            assert!(e.contains(old) && e.contains(new), "{e}");
            assert!(one(&format!("a 1 ssh:a {new}")).check().is_ok());
        }
    }

    #[test]
    fn two_number_gate_keys_and_bad_on_are_refused() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let e = one("a 1 ssh:a boot=yes").check().unwrap_err();
        assert!(e.contains("boot="), "{e}");
        assert!(one("a 1 ssh:a boot=1").check().is_ok());
        let e = one("a 1 ssh:a keep_mem=6/2").check().unwrap_err();
        assert!(e.contains("on=mem<2:shed"), "{e}");
        let e = one("a 1 ssh:a iopsi=15/50").check().unwrap_err();
        assert!(e.contains("on=io>=50:shed"), "{e}");
        let e = one("a 1 ssh:a tmp=2/1").check().unwrap_err();
        assert!(e.contains("改写成 tmp=2") && !e.contains("on="), "{e}");
        assert!(one("a 1 ssh:a on=cpu>1:exit")
            .check()
            .unwrap_err()
            .contains("第 1 条"));
        let e = one("l 1 local on=idle>=1h:wipe").check().unwrap_err();
        assert!(e.contains("本机那一行"), "{e}");
        assert!(one("l 1 local on=mem<2:shed,io>=60:shed").check().is_ok());
        assert!(
            one("a 1 ssh:a keep_mem=6 on=threads>=150:refuse,idle>=0s:clear")
                .check()
                .is_ok()
        );
    }

    #[test]
    fn on_merges_by_kind_over_the_defaults() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let k =
            one("k 1 ssh:k on=threads>=150:refuse,threads>=170:shed,idle>=0s:clear,idle>=1d:wipe");
        assert_eq!(
            life_core::render(&k.on()),
            "procs>=256:refuse,procs>256:shed,mem<1:shed,disk<5:shed,lost>=600s:clear,lost>=43200s:wipe,threads>=150:refuse,threads>=170:shed,idle>=0s:clear,idle>=86400s:wipe"
        );
        // 断了计时只给不可信台缺省；可信台不带，主机表写了照种类盖过
        let own = life_core::render(&one("o 1 ssh:o trust=own").on());
        assert!(!own.contains("lost"), "{own}");
        let quick = life_core::render(&one("q 1 ssh:q on=lost>=0s:wipe").on());
        assert!(
            quick.contains("lost>=0s:wipe") && !quick.contains("lost>=600s"),
            "{quick}"
        );
        assert_eq!(
            life_core::render(&one("l 1 local").on()),
            "mem<1:shed,disk<5:shed"
        );
        assert!(one("a 1 ssh:a on=idle:off")
            .on()
            .iter()
            .all(|t| t.kind != life_core::Kind::Idle));
    }

    #[test]
    fn fixture_projects_keep_values_verbatim() {
        let c = Config::load(&fixtures()).unwrap();
        let names: Vec<&str> = c.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"]);
        let a = &c.projects[0];
        assert!(
            a.list("exclude").contains(&".env*".to_string()),
            "`.env*` 原样，不展开"
        );
        assert_eq!(a.get("seed"), "");
        assert_eq!(a.get("marker"), "tests/scripts/quick-check.sh");
        let b = &c.projects[1];
        assert_eq!(b.get("trailing"), "  spaced value");
        assert_eq!(b.list("siblings"), ["/srv/beta-sib"]);
    }

    /// 默认申请表几行照写的先后读进来，每行解成申请词与命令类（`*` ⇒ 类空）。
    #[test]
    fn request_table_rows_are_read_in_order() {
        let c = Config::load(&fixtures()).unwrap();
        let rows = c.projects[0].reqs().unwrap();
        let classes: Vec<String> = rows.iter().map(|r| r.class.join(" ")).collect();
        assert_eq!(
            classes,
            ["cargo test", "cargo clippy", "cargo test bless", ""]
        );
        assert_eq!(rows[0].req.cpus, Some(8));
        assert_eq!(rows[0].req.mem, Some(6.0));
        assert_eq!(
            rows[0].req.need.iter().collect::<Vec<_>>(),
            ["cargo", "tmuxnew"]
        );
        assert!(rows[2].req.own && rows[3].req.local);
    }

    fn load_with(conf: &str) -> io::Result<Config> {
        let t = crate::testkit::TempDir::new("cfg-removed");
        std::fs::create_dir_all(t.path().join("projects")).unwrap();
        std::fs::write(t.path().join("hosts"), "l 1 local\n").unwrap();
        std::fs::write(t.path().join("projects/p.conf"), conf).unwrap();
        Config::load(t.path())
    }

    /// 删掉的猜命令的键（连空值）读到就不读这份配置：那一句点名它、说改写成什么。
    #[test]
    fn removed_guess_keys_refuse_the_config_and_say_the_rewrite() {
        for (key, says) in [
            ("local_if", "req = local -- <命令类>"),
            ("remote_if", "req = local -- *"),
            ("need_cargo", "req = need=<能力> -- <命令类>"),
            ("need_own", "req = own -- <命令类>"),
            ("heavy_if", "req = local cpus=<核> mem=<G>"),
            ("heavy_prefix", "env GRADLE_OPTS"),
            ("long_if", "req = long -- <命令类>"),
        ] {
            let e = load_with(&format!("marker = m\n{key} =\n"))
                .expect_err(key)
                .to_string();
            assert!(e.contains(key) && e.contains(says), "{key} ⇒ {e}");
        }
        let e = load_with("marker = m\nreq = mem=lots -- cargo\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("mem=lots"), "{e}");
        assert!(load_with("marker = m\nreq = local -- *\nfuture = 1\n").is_ok());
    }

    fn caps(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// `only_for=kvm,android`：要其中一样的接、别的不接并说只接要它们的；写了 `only_for_idle` ⇒ 闲到点也接别的，没到说此刻闲了几分钟。
    #[test]
    fn only_for_takes_only_trips_that_need_it() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let k = one("k 2 ssh:k only_for=kvm,android");
        let why = k.only_for_why_not(&caps(&["cargo"]), 10 * 86400).unwrap();
        assert!(
            why.contains("只接要 kvm,android 的作业") && !why.contains("闲"),
            "{why}"
        );
        assert_eq!(k.only_for_why_not(&caps(&["cargo", "kvm"]), 0), None);
        assert_eq!(k.only_for_why_not(&caps(&["android"]), 0), None);
        assert!(!k.only_for_waits(), "没写 only_for_idle：等也没用");
        let i = one("k 2 ssh:k only_for=kvm only_for_idle=30");
        let why = i.only_for_why_not(&caps(&["cargo"]), 29 * 60 + 59).unwrap();
        assert!(
            why.contains("空闲 30 分钟后也接其他作业") && why.contains("目前已空闲 29 分钟"),
            "{why}"
        );
        assert_eq!(i.only_for_why_not(&caps(&["cargo"]), 30 * 60), None);
        assert!(i.only_for_waits());
        // 没写 only_for 的台谁都接
        assert_eq!(
            one("a 1 ssh:a").only_for_why_not(&caps(&["cargo"]), 0),
            None
        );
    }

    /// 申请词带比较的（`android>=36`）照能力名比：only_for 接它、sandbox 认它是作业自己要起的；名字只是前缀的不算。
    #[test]
    fn dedicated_keys_compare_the_capability_name_of_each_request_word() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let k = one("k 1 ssh:k only_for=android");
        assert_eq!(k.only_for_why_not(&caps(&["android>=36"]), 0), None);
        assert!(k.only_for_why_not(&caps(&["androidx"]), 0).is_some());
        let s = one("s 1 ssh:s sandbox=bwrap");
        assert_eq!(
            s.sandbox_for(&caps(&["bwrap>=0.8"])),
            Err("bwrap".to_string())
        );
        assert_eq!(s.sandbox_for(&caps(&["bwrapx"])), Ok(true));
    }

    /// 写错的四种各退 2、点名那个键：`only_for` 空 · `only_for_idle` 不是非负整数 · 只写 `only_for_idle` · 本机那一行写了。
    #[test]
    fn only_for_keys_are_checked() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        for (line, key) in [
            ("k 1 ssh:k only_for=", "only_for="),
            (
                "k 1 ssh:k only_for=kvm only_for_idle=soon",
                "only_for_idle=soon",
            ),
            (
                "k 1 ssh:k only_for=kvm only_for_idle=-1",
                "only_for_idle=-1",
            ),
            ("k 1 ssh:k only_for_idle=30", "only_for_idle="),
            ("l 1 local only_for=kvm", "only_for"),
            ("l 1 local only_for_idle=3", "only_for_idle"),
        ] {
            let e = one(line).check().expect_err(line);
            assert!(e.contains(key), "{line} ⇒ {e}");
        }
        assert!(one("k 1 ssh:k only_for=kvm only_for_idle=0")
            .check()
            .is_ok());
        // 过得了检查的值三处读法一样：u64 那么大的照样认，乘成秒不溢出
        let big = one("k 1 ssh:k only_for=kvm only_for_idle=18446744073709551615");
        assert!(big.check().is_ok() && big.only_for_waits());
        let why = big.only_for_why_not(&caps(&["cargo"]), 0).unwrap();
        assert!(why.contains("闲 18446744073709551615 分钟后"), "{why}");
        assert_eq!(big.only_for_why_not(&caps(&["cargo"]), u64::MAX), None);
    }

    /// `sandbox=<能力>` 只认一个能力名（同时是那台起沙箱的程序名）；空 · 带逗号 · 斜杠的退 2；本机那一行写了退 2。
    #[test]
    fn sandbox_key_is_checked() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        for bad in ["sandbox=", "sandbox=a,b", "sandbox=/usr/bin/bwrap"] {
            let e = one(&format!("s 1 ssh:s {bad}")).check().expect_err(bad);
            assert!(e.contains(bad), "{bad} ⇒ {e}");
        }
        assert_eq!(
            one("s 1 ssh:s sandbox=a,b").sandbox(),
            None,
            "写坏的不当名字用"
        );
        let e = one("l 1 local sandbox=bwrap").check().unwrap_err();
        assert!(e.contains("本机那一行") && e.contains("sandbox"), "{e}");
        assert!(one("s 1 ssh:s sandbox=bwrap").check().is_ok());
    }

    /// 写了 sandbox 的台：号的 `need` 里就有那台起沙箱的那样能力（作业自己要起它，套在沙箱里起不来）⇒ 说是哪一样，
    /// 别的进；没写的台都不进。
    #[test]
    fn sandbox_skips_caps_it_cannot_carry() {
        let one = |l: &str| HostTable::parse(l).hosts.remove(0);
        let s = one("s 1 ssh:s sandbox=bwrap");
        assert_eq!(s.sandbox(), Some("bwrap"));
        assert_eq!(s.sandbox_for(&caps(&["cargo"])), Ok(true));
        assert_eq!(
            s.sandbox_for(&caps(&["cargo", "bwrap"])),
            Err("bwrap".to_string())
        );
        let p = one("p 1 ssh:p");
        assert_eq!(p.sandbox(), None);
        assert_eq!(p.sandbox_for(&caps(&["bwrap"])), Ok(false));
    }

    #[test]
    fn config_dir_precedence() {
        let mut v = BTreeMap::new();
        v.insert("HOME".to_string(), "/h".to_string());
        assert_eq!(
            config_dir(None, &v),
            Some(PathBuf::from("/h/.config/devsched"))
        );
        v.insert("DEVSCHED_CONFIG".to_string(), "/c".to_string());
        assert_eq!(config_dir(None, &v), Some(PathBuf::from("/c")));
        assert_eq!(
            config_dir(Some(Path::new("/f")), &v),
            Some(PathBuf::from("/f"))
        );
    }
}
