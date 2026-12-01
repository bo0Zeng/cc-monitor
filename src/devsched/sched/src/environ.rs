//! 环境管理：项目的环境声明（项目配置 `tools = <树里的相对路径>`）说编译机上该有什么，这里照它对账。
//! 调度端不认任何具体工具：装什么、给作业什么变量与 PATH 段、探出哪些能力、预热什么、常驻什么服务，全写在声明里。
//!
//! 声明一项一块：`[名]` 起头，下面 `键 = 值`（`#` 起头是注释）：
//! `fetch = <url> <sha256> [strip=N]`（可多行）· `setup = <sh>` · `path = <项目录里的相对目录>`（可多行）·
//! `env = 键=值`（可多行）· `probe = <sh>` · `cap <能力> = <grep -E 的正则>` · `warm = <sh>` · `when = <树里的相对路径…>` ·
//! `serve = <sh>` · `sock = <变量名>`（节点给服务与作业的 Unix 套接字路径，不开 TCP 端口）·
//! `only = <sh>`（只在这句退 0 的台上装：对账作业先在那台跑它）。值里 `{dir}` ＝ 这一项在那台的目录，`{cache}` ＝ `<根>/cache/<名>`；
//! `env` · `serve` 里另有 `{tree}` ＝ 这一趟这棵树在那台的根（`<根>/projects/<项目>/<树>`）。
//!
//! 那台：一项装进 `<根>/env/<名>-<摘要 12 位>/`（摘要只算名字 · fetch · setup：改了就是另一个目录，新旧并存），装完最后写
//! `.devsched-ok`；`<根>/projects/<项目>/.env-<树>` 记这棵树用着哪几项，一项没有任何还在的树记着（记了不到一天的也算）就删。
//! 有档的项叫那台的节点下 · 核 · 解 · 换前缀（fetch 帧，`devsched-fetch`，不起外部程序）；那台自己下不成 ⇒ 调度端边下边经节点连接
//! 把字节转过去（feed 帧，本机不落盘，见 `dispatch`）。之后在那台跑 `setup`。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use devsched_wire::guard::q;
use devsched_wire::Service;

/// 装好的一项目录里最后写的那一份：没有它的当没装。
pub const OK_MARK: &str = ".devsched-ok";
/// 树记着的项那份文件的名字头（`<根>/projects/<项目>/.env-<树>`）。
pub const REFS_PREFIX: &str = ".env-";
/// 记了不到这么久的树，树目录还没建好（送源码在对账之后）也算还在。
pub const REFS_GRACE_MIN: u32 = 24 * 60;

pub use devsched_wire::Archive;

/// 声明里的一项。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub name: String,
    pub fetch: Vec<Archive>,
    pub setup: Option<String>,
    pub path: Vec<String>,
    pub env: Vec<(String, String)>,
    pub probe: Option<String>,
    /// （能力名, grep -E 的正则）
    pub caps: Vec<(String, String)>,
    pub warm: Option<String>,
    pub when: Vec<String>,
    pub serve: Option<String>,
    pub sock: Option<String>,
    /// 只在这句 sh 退 0 的台上装（对账作业在那台先跑它）
    pub only: Option<String>,
}

impl Item {
    /// 装进那台的目录名：`<名>-<安装摘要前 12 位>`（只算名字 · fetch · setup：这几样定了装出来是什么）。
    pub fn dir_name(&self) -> String {
        let mut s = format!("{}\n", self.name);
        for a in &self.fetch {
            s.push_str(&format!("{} {} {}\n", a.url, a.sha256, a.strip));
        }
        s.push_str(self.setup.as_deref().unwrap_or(""));
        format!(
            "{}-{}",
            self.name,
            &devsched_wire::digest(s.as_bytes())[..12]
        )
    }
}

/// 一份声明。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Decl {
    pub items: Vec<Item>,
    /// 整份的摘要：记下的能力只对这一份声明作数
    pub digest: String,
}

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && !n.starts_with('.')
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn var_ok(v: &str) -> bool {
    let mut c = v.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// 树里或项目录里的相对路径：不许绝对、不许 `..`。
fn rel_ok(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.split('/').any(|s| s == "..")
}

fn parse_fetch(v: &str) -> Result<Archive, String> {
    let w: Vec<&str> = v.split_whitespace().collect();
    let [url, sha, rest @ ..] = w.as_slice() else {
        return Err("fetch 要「url sha256 [strip=N]」".into());
    };
    if sha.len() != 64
        || !sha
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err("sha256 要 64 位小写十六进制".into());
    }
    if devsched_fetch::kind(url).is_none() {
        return Err(format!(
            "不支持的文件类型 {url}（{}）",
            devsched_fetch::SUFFIXES
        ));
    }
    let mut strip = 0;
    for r in rest {
        match r.strip_prefix("strip=").map(str::parse::<u32>) {
            Some(Ok(s)) => strip = s,
            _ => return Err(format!("无法识别 {r}（只支持 strip=N）")),
        }
    }
    Ok(Archive {
        url: url.to_string(),
        sha256: sha.to_string(),
        strip,
    })
}

/// 读一份声明。
pub fn parse(text: &str) -> Result<Decl, String> {
    let mut items: Vec<Item> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let at = |why: &str| format!("声明第 {} 行：{why}", n + 1);
        if let Some(h) = l.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            let h = h.trim();
            if !name_ok(h) {
                return Err(at(&format!("项名 {h} 只许小写字母 · 数字 · . _ -")));
            }
            if items.iter().any(|i| i.name == h) {
                return Err(at(&format!("项 {h} 写了两回")));
            }
            items.push(Item {
                name: h.to_string(),
                ..Item::default()
            });
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            return Err(at("要「键 = 值」或「[项名]」"));
        };
        let (k, v) = (k.trim(), v.trim().to_string());
        let Some(it) = items.last_mut() else {
            return Err(at("「键 = 值」要写在某一项（[项名]）底下"));
        };
        let one = |slot: &mut Option<String>, v: String| {
            if slot.is_some() {
                return Err(at(&format!("{k} 一项只写一回")));
            }
            *slot = Some(v);
            Ok(())
        };
        match k {
            "fetch" => it.fetch.push(parse_fetch(&v).map_err(|e| at(&e))?),
            "setup" => one(&mut it.setup, v)?,
            "probe" => one(&mut it.probe, v)?,
            "warm" => one(&mut it.warm, v)?,
            "serve" => one(&mut it.serve, v)?,
            "only" => one(&mut it.only, v)?,
            "path" => {
                if !rel_ok(&v) {
                    return Err(at(&format!("path {v} 要项目录里的相对目录")));
                }
                it.path.push(v);
            }
            "env" => {
                let Some((ek, ev)) = v.split_once('=') else {
                    return Err(at("env 要「变量=值」"));
                };
                if !var_ok(ek) {
                    return Err(at(&format!("变量名 {ek} 不合规矩")));
                }
                it.env.push((ek.to_string(), ev.to_string()));
            }
            "when" => {
                for p in v.split_whitespace() {
                    if !rel_ok(p) {
                        return Err(at(&format!("when {p} 要树里的相对路径")));
                    }
                    it.when.push(p.to_string());
                }
            }
            "sock" => {
                if !var_ok(&v) {
                    return Err(at(&format!("sock 要一个变量名，{v} 不是")));
                }
                one(&mut it.sock, v)?;
            }
            _ => match k.strip_prefix("cap ").map(str::trim) {
                Some(c) if name_ok(c) && !v.is_empty() => {
                    if let Err(why) = slot_ok(&v) {
                        return Err(at(&format!("项 {} 的 cap {c} = {v}：{why}", it.name)));
                    }
                    it.caps.push((c.to_string(), v))
                }
                Some(_) => return Err(at("cap 要「cap <能力名> = <正则>」")),
                None => return Err(at(&format!("无法识别的键 {k}"))),
            },
        }
    }
    for it in &items {
        let bad = |why: &str| Err(format!("项 {}：{why}", it.name));
        if !it.caps.is_empty() && it.probe.is_none() {
            return bad("写了 cap 没写 probe");
        }
        if it.warm.is_some() != !it.when.is_empty() {
            return bad("warm 与 when 要一起写");
        }
        if it.sock.is_some() && it.serve.is_none() {
            return bad("写了 sock 没写 serve");
        }
    }
    let digest = devsched_wire::digest(format!("{items:?}").as_bytes());
    Ok(Decl { items, digest })
}

/// 声明用不了的两种：还写着已删的 `port`（这一趟退 2、说怎么改）· 别的（读不了 · 写错了，这一趟只本机）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclError {
    PortRetired(String),
    Bad(String),
}

impl std::fmt::Display for DeclError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeclError::PortRetired(s) | DeclError::Bad(s) => f.write_str(s),
        }
    }
}

/// `port` 换成 `sock` 的过渡（[`retired_port_line`] · [`DeclError::PortRetired`] · dispatch 那一支）在哪一版删（`X.Y.Z`，
/// 照仓根 `package.json` 的 version）：到了那一版判据红，红了的那一路删过渡与它的判据。
pub const PORT_RETIRED_DROP_IN: &str = "5.3.0";

/// 声明里还写着 `port` 的那一行（行号从 1 起）。过渡用：[`PORT_RETIRED_DROP_IN`] 那一版删。
fn retired_port_line(text: &str) -> Option<usize> {
    text.lines().enumerate().find_map(|(n, l)| {
        let l = l.trim();
        (!l.starts_with('#') && l.split_once('=').is_some_and(|(k, _)| k.trim() == "port"))
            .then_some(n + 1)
    })
}

/// 这棵树的项目声明：项目配置没写 `tools` ⇒ 空的；还写着 `port` ⇒ `PortRetired`；读不了 · 写错了 ⇒ `Bad`。
pub fn load(project: &crate::config::Project, tree_root: &Path) -> Result<Decl, DeclError> {
    let rel = project.get("tools");
    if rel.is_empty() {
        return parse("").map_err(DeclError::Bad);
    }
    let text = std::fs::read_to_string(tree_root.join(rel))
        .map_err(|e| DeclError::Bad(format!("无法读取环境声明 {rel}：{e}")))?;
    if let Some(n) = retired_port_line(&text) {
        return Err(DeclError::PortRetired(format!(
            "{rel} 声明第 {n} 行：port 已换成 sock（只给本账号的 Unix 套接字；回环 TCP 端口同一机器上的其他账号也能连接）：\
             把 `port = <变量>` 改成 `sock = <服务认的套接字变量>`（服务在这个只属于本账号的套接字上监听）"
        )));
    }
    parse(&text).map_err(|e| DeclError::Bad(format!("{rel} {e}")))
}

/// 照那台的根展开：给作业的变量 · PATH 段 · 服务。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TripEnv {
    pub env: BTreeMap<String, String>,
    pub path: Vec<String>,
    pub services: Vec<Service>,
}

impl Decl {
    /// 空声明（项目配置没写 `tools`）的摘要。
    pub fn default_digest() -> String {
        devsched_wire::digest(format!("{:?}", Vec::<Item>::new()).as_bytes())
    }

    /// 去掉这几项（按项名）的那一份：摘要照剩下的重算。
    pub fn without(&self, names: &BTreeSet<String>) -> Decl {
        if names.is_empty() {
            return self.clone();
        }
        let items: Vec<Item> = self
            .items
            .iter()
            .filter(|it| !names.contains(&it.name))
            .cloned()
            .collect();
        let digest = devsched_wire::digest(format!("{items:?}").as_bytes());
        Decl { items, digest }
    }

    fn item_dir(&self, root: &str, it: &Item) -> String {
        format!("{root}/{}/{}", devsched_wire::ENV_DIR, it.dir_name())
    }

    /// `{dir}` · `{cache}` 照那台的根展开（`setup` 只展开这两样：装好的一项各树共用，不随树变；`warm` 在树根跑，用不着树根，同样只展开这两样）。
    fn expand_item(&self, root: &str, it: &Item, s: &str) -> String {
        s.replace("{dir}", &self.item_dir(root, it))
            .replace("{cache}", &format!("{root}/cache/{}", it.name))
    }

    /// 给作业与服务的值：再加 `{tree}` ＝ 这一趟这棵树在那台的根。
    fn expand(&self, root: &str, tree: &str, it: &Item, s: &str) -> String {
        self.expand_item(root, it, s).replace("{tree}", tree)
    }

    /// 各项装进那台的目录名（照声明的先后）。
    pub fn dir_names(&self) -> Vec<String> {
        self.items.iter().map(Item::dir_name).collect()
    }

    /// 那台根是 `root`、这一趟这棵树在那台的根是 `tree` 时给作业的：各项的变量（后写的盖前写的）· PATH 段（照声明的先后）· 服务。
    /// 服务的去重键算进展开后的变量：变量里带了 `{tree}` 的服务一棵树一份。
    pub fn trip_env(&self, root: &str, tree: &str) -> TripEnv {
        let mut t = TripEnv::default();
        for it in &self.items {
            for (k, v) in &it.env {
                t.env.insert(k.clone(), self.expand(root, tree, it, v));
            }
            for p in &it.path {
                t.path.push(format!("{}/{p}", self.item_dir(root, it)));
            }
        }
        for it in &self.items {
            let Some(cmd) = &it.serve else { continue };
            let cmd = self.expand(root, tree, it, cmd);
            let key = devsched_wire::digest(
                format!("{cmd}\n{:?}\n{:?}\n{:?}", t.env, t.path, it.sock).as_bytes(),
            );
            t.services.push(Service {
                key,
                cmd,
                env: t.env.clone(),
                path: t.path.clone(),
                sock: it.sock.clone(),
            });
        }
        t
    }

    /// 探出来没合上的能力各说一句：能力 → 「探针 `<命令>` 退 <码>：<原样输出的末尾>」（只陈述，不归因、不给装法）。
    pub fn miss_words(&self, seen: &Seen) -> std::collections::BTreeMap<String, String> {
        let mut m = std::collections::BTreeMap::new();
        for it in &self.items {
            let Some(p) = &it.probe else { continue };
            for (c, _) in &it.caps {
                if let Some((rc, out)) = seen.miss.get(c) {
                    m.insert(c.clone(), format!("探针 `{p}` 退 {rc}：{out}"));
                }
            }
        }
        m
    }

    /// 对账作业（在那台 `<根>/env` 里起，环境是 [`Decl::trip_env`] 那一份）：先记下这棵树用着哪几项，
    /// 再一行一样报出来——`off <目录>` `only` 在那台不成立的（这棵树记的项不含它、不探它）· `ok <目录>` 装好了的 · `cap <能力> [<值>]` 装好了的那几项照探测报的（正则里有 `{v}` 的带值） · `rsync <版本行>`（送源码那一路要的）。
    pub fn check_script(&self, project: &str, tree: &str) -> String {
        let mut s = String::new();
        // `only` 不成立的项：报 `off <目录>`，这棵树记的项不含它、不探它（`o<i>=1`）
        s.push_str("r=''\n");
        for (i, it) in self.items.iter().enumerate() {
            let d = q(&it.dir_name());
            match &it.only {
                Some(only) => s.push_str(&format!(
                    "if ( {only} ) </dev/null >/dev/null 2>&1; then o{i}=0; r=\"$r \"{d}; else o{i}=1; echo off {d}; fi\n"
                )),
                None => s.push_str(&format!("o{i}=0; r=\"$r \"{d}\n")),
            }
        }
        s.push_str(&format!(
            "p=../projects/{}; mkdir -p \"$p\" && if [ -n \"$r\" ]; then printf '%s\\n' $r; else echo; fi > \"$p\"/{REFS_PREFIX}{}\n",
            q(project),
            q(tree)
        ));
        for (i, it) in self.items.iter().enumerate() {
            let d = q(&it.dir_name());
            s.push_str(&format!(
                "if [ $o{i} = 0 ] && [ -f {d}/{OK_MARK} ]; then echo ok {d}\n"
            ));
            if let Some(p) = &it.probe {
                s.push_str(&probe_lines(p, &it.caps));
            }
            s.push_str("fi\n");
        }
        s.push_str("echo \"rsync $(rsync --version 2>/dev/null | head -n 1)\"\n");
        // 那台的系统与 glibc（缺能力时照实一起说）
        s.push_str("echo \"sys $( ( . /etc/os-release 2>/dev/null && printf '%s' \"$PRETTY_NAME\" ) || uname -sr) · $(getconf GNU_LIBC_VERSION 2>/dev/null || echo glibc 无法读取)\"\n");
        // 各项缓存的占用（`.` 起头的待删那几份不算）
        s.push_str(
            "for c in ../cache/*/; do [ -d \"$c\" ] || continue; n=${c%/}; set -- $(du -sk \"$c\" 2>/dev/null); [ -n \"$1\" ] && echo \"cache $1 ${n##*/}\"; done\n",
        );
        s
    }

    /// 本机探能力那一段（调度端在树根起，环境是调度进程的）：报 `needs` 里某样能力的项照探针各报 `cap <能力> [<值>]`
    /// （同对账作业那一截，不看装没装：本机不经声明装）。
    pub fn probe_script(&self, needs: &BTreeSet<String>) -> String {
        let mut s = String::new();
        for it in &self.items {
            let Some(p) = &it.probe else { continue };
            if it
                .caps
                .iter()
                .any(|(c, _)| crate::plan::wants_cap(needs, c))
            {
                s.push_str(&probe_lines(p, &it.caps));
            }
        }
        s
    }

    /// 在那台装一项（在 `<根>/env` 里起；有 fetch 的，文件已经下好或送进那个目录）：跑 `setup`，成了最后写记号。
    pub fn install_script(&self, root: &str, it: &Item) -> String {
        let d = q(&it.dir_name());
        let setup = it
            .setup
            .as_deref()
            .map(|s| self.expand_item(root, it, s))
            .unwrap_or_else(|| ":".into());
        format!("rm -f {d}/{OK_MARK}; mkdir -p {d} && cd {d} || exit 1\n( {setup} ) || exit $?\n: > {OK_MARK}\n")
    }

    /// 预热的命令（照那台的根展开）。
    pub fn warm_cmd(&self, root: &str, it: &Item) -> String {
        self.expand_item(root, it, it.warm.as_deref().unwrap_or(":"))
    }

    /// 预热：`when` 那几份（本机树里）的内容摘要；一份都读不到 ⇒ None（不预热）。
    pub fn warm_digest(it: &Item, tree_root: &Path) -> Option<String> {
        let mut all = Vec::new();
        let mut any = false;
        for w in &it.when {
            if let Ok(b) = std::fs::read(tree_root.join(w)) {
                any = true;
                all.extend_from_slice(w.as_bytes());
                all.push(0);
                all.extend_from_slice(&b);
            }
        }
        any.then(|| devsched_wire::digest(&all))
    }
}

/// `cap` 正则里的值位：合点分数字，合到的那一串就是这项能力报的值。
const VER_SLOT: &str = "{v}";
/// 值位换成的正则。
const VER_RE: &str = "[0-9]+(\\.[0-9]+)*";

/// 值位最多一回，前面紧挨着的不是数字或点（不然取不准值）；不在括号里、不跟 `|` 拆开
/// （取值时拿值位后面那一段单独当正则用，它要自成一段）。
fn slot_ok(re: &str) -> Result<(), String> {
    match re.match_indices(VER_SLOT).count() {
        0 => Ok(()),
        1 => {
            let i = re.find(VER_SLOT).unwrap_or(0);
            if re[..i]
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit() || c == '.')
            {
                return Err(format!("{VER_SLOT} 前面紧挨着的不许是数字或点"));
            }
            // 去掉转义的字符再数：后面那一段括号要配平、不带 `|`
            let mut depth = 0i32;
            let mut chars = re[i + VER_SLOT.len()..].chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                    }
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    '|' => depth = i32::MIN,
                    _ => {}
                }
                if depth < 0 {
                    break;
                }
            }
            if depth != 0 {
                return Err(format!(
                    "{VER_SLOT} 不许写在括号里或跟 | 并列（它后面那一段要自成一段正则）"
                ));
            }
            Ok(())
        }
        _ => Err(format!("{VER_SLOT} 只许写一回")),
    }
}

/// 跑一项的探针、照各能力的正则报 `cap <能力>`（正则里有值位的报 `cap <能力> <值>`）
/// 或 `miss <能力> <退出码> <输出末尾>`（对账作业与本机探能力共用）。
fn probe_lines(probe: &str, caps: &[(String, String)]) -> String {
    let mut s = format!("  out=$( ( {probe} ) 2>&1 ); rc=$?\n");
    for (c, re) in caps {
        let miss = format!(
            "printf 'miss %s %s %s\\n' {} \"$rc\" \"$(printf '%s' \"$out\" | tail -c {MISS_TAIL} | tr '\\n\\t' '  ')\"",
            q(c)
        );
        match re.split_once(VER_SLOT) {
            None => s.push_str(&format!(
                "  if printf '%s\\n' \"$out\" | grep -Eq -e {}; then echo cap {}; else {miss}; fi\n",
                q(re),
                q(c)
            )),
            Some((_, after)) => {
                // 先取合上的那一截，再从那一截里取值位 ＋ 它后面那一段 ＋ 行尾，头上那串数就是值
                let tail = if after.ends_with('$') && !after.ends_with("\\$") {
                    format!("{VER_RE}{after}")
                } else {
                    format!("{VER_RE}{after}$")
                };
                s.push_str(&format!(
                    "  m=$(printf '%s\\n' \"$out\" | grep -Eo -e {} | head -n 1); v=$(printf '%s\\n' \"$m\" | grep -Eo -e {} | grep -Eo -e {} | head -n 1)\n  if [ -n \"$v\" ]; then echo cap {} \"$v\"; else {miss}; fi\n",
                    q(&re.replace(VER_SLOT, VER_RE)),
                    q(&tail),
                    q(&format!("^{VER_RE}")),
                    q(c)
                ));
            }
        }
    }
    s
}

/// 删不再有树记着的项（在那台 `<根>/env` 里起）：一份 `.env-<树>` 的树目录还在、或记了不到一天的，它点到的留着；
/// 别的 `.env-*` 删掉；`env/` 下不在留着那一串里的目录改名删掉，各印一行 `del <目录>`；某个名字的项一个都不剩了，
/// 它的 `<根>/cache/<名>` 也删，印 `delcache <名>`。`using` 是这一趟要用的那几项的目录名：不管有没有记录一律留着
/// （那台闲到点清过、`.env-*` 没了，这一趟照上回对账的能力派时，不删它马上要用的）。
/// 目录名只来自解析过的声明（项名的字符由 `name_ok` 管），直接拼进去。
/// 过期的 `.env-*` 删不掉的照留、不出声：套着沙箱时只有本项目的 `<根>/projects/<项目>` 可写，别的项目那几份留到它们自己那一趟再删；
/// 过期的不算进留着的那一串，删不删得掉不改删哪几项。
pub fn keep_script(using: &[String]) -> String {
    format!(
        "keep=' {} '\n\
         for f in ../projects/*/{REFS_PREFIX}*; do\n\
         \x20 [ -f \"$f\" ] || continue\n\
         \x20 t=\"${{f##*/{REFS_PREFIX}}}\"; pd=\"${{f%/{REFS_PREFIX}*}}\"\n\
         \x20 if [ -d \"$pd/$t\" ] || [ -n \"$(find \"$f\" -mmin -{REFS_GRACE_MIN})\" ]; then keep=\"$keep$(tr '\\n' ' ' < \"$f\")\"; else rm -f \"$f\" 2>/dev/null; fi\n\
         done\n\
         for d in *; do\n\
         \x20 [ -d \"$d\" ] || continue\n\
         \x20 case \"$keep\" in *\" $d \"*) ;; *) echo \"del $d\"; mv \"$d\" \".del-$d.$$\" && rm -rf \".del-$d.$$\" ;; esac\n\
         done\n\
         for c in ../cache/*; do\n\
         \x20 [ -d \"$c\" ] || continue\n\
         \x20 n=\"${{c##*/}}\"; left=0\n\
         \x20 for d in *; do case \"$d\" in \"$n\"-????????????) left=1 ;; esac; done\n\
         \x20 [ $left = 1 ] || {{ echo \"delcache $n\"; rm -rf \"$c\"; }}\n\
         done\n",
        using.join(" ")
    )
}

/// 对账作业报出来的。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seen {
    pub ok: BTreeSet<String>,
    /// 声明 `only` 在那台不成立的项（目录名）
    pub off: BTreeSet<String>,
    pub caps: BTreeSet<String>,
    /// 报了值的能力（`cap` 正则里写了 `{v}`）：能力 → 值
    pub vals: BTreeMap<String, String>,
    /// 装好了的项探出来没合上的能力：能力 → (探针退出码, 原样输出的末尾)
    pub miss: std::collections::BTreeMap<String, (i32, String)>,
    /// 那台的系统与 glibc（一行原样）
    pub sys: String,
    /// 那台 `<根>/cache/` 下各项的占用（项名 → KiB）
    pub cache: std::collections::BTreeMap<String, u64>,
}

/// 缺能力时带回的探针输出至多这么多字节（末尾那一截）。
const MISS_TAIL: usize = 300;

/// 送源码要的最低 rsync 版本（`--delete-missing-args` 从 3.1.0 起有；目的目录由远端 shell 先建，不用 `--mkpath`）。
pub const RSYNC_MIN: (u32, u32, u32) = (3, 1, 0);
/// 送源码那一路要那台报的一项（调度端自己的，不是声明里的）。
pub const RSYNC_CAP: &str = "rsync";

/// `rsync  version 3.4.1  protocol version 32` ⇒ (3, 4, 1)。
pub fn parse_rsync_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.split_whitespace();
    it.find(|w| *w == "version")?;
    let v = it.next()?;
    let mut p = v.split('.').map(|x| {
        x.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
    });
    let major = p.next()?.ok()?;
    let minor = p.next().and_then(|x| x.ok()).unwrap_or(0);
    let patch = p.next().and_then(|x| x.ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// `cap` 一行去掉打头那个词之后的 `<能力> [<值>]`（对账作业报的与能力记录里记的同一个样子）：能力进 `caps`，有值的进 `vals`。
pub fn add_cap(caps: &mut BTreeSet<String>, vals: &mut BTreeMap<String, String>, rest: &str) {
    let mut w = rest.split_whitespace();
    if let Some(n) = w.next() {
        caps.insert(n.to_string());
        if let Some(v) = w.next() {
            vals.insert(n.to_string(), v.to_string());
        }
    }
}

pub fn parse_check(out: &str) -> Seen {
    let mut s = Seen::default();
    for l in out.lines() {
        if let Some(d) = l.strip_prefix("ok ") {
            s.ok.insert(d.trim().to_string());
        } else if let Some(d) = l.strip_prefix("off ") {
            s.off.insert(d.trim().to_string());
        } else if let Some(c) = l.strip_prefix("cap ") {
            add_cap(&mut s.caps, &mut s.vals, c);
        } else if let Some(c) = l.strip_prefix("cache ") {
            if let Some((k, n)) = c.trim().split_once(' ') {
                if let Ok(k) = k.parse() {
                    s.cache.insert(n.to_string(), k);
                }
            }
        } else if let Some(m) = l.strip_prefix("miss ") {
            let mut it = m.splitn(3, ' ');
            if let (Some(c), Some(rc)) = (it.next(), it.next().and_then(|r| r.parse().ok())) {
                s.miss.insert(
                    c.to_string(),
                    (rc, it.next().unwrap_or("").trim().to_string()),
                );
            }
        } else if let Some(v) = l.strip_prefix("sys ") {
            s.sys = v.trim().to_string();
        } else if let Some(r) = l.strip_prefix("rsync ") {
            if parse_rsync_version(r).is_some_and(|v| v >= RSYNC_MIN) {
                s.caps.insert(RSYNC_CAP.to_string());
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const SHA: &str = "da53da9cb71866b8ff4a5ba6f062f2ef9f6b5a8c5dcc8ae6acb634d54c4d61d7";

    /// `X.Y.Z` ⇒ 三个数；不是这个样子 ⇒ None。
    fn release_of(s: &str) -> Option<(u32, u32, u32)> {
        let mut it = s.split('.').map(|x| x.parse::<u32>().ok());
        let v = (it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(v)
    }

    /// `port` 过渡到期就红：仓根 `package.json` 的 version 到了 [`PORT_RETIRED_DROP_IN`] ⇒ 删过渡（R7）。
    #[test]
    fn port_transition_is_dropped_by_its_release() {
        let pkg = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../package.json");
        let text = std::fs::read_to_string(&pkg).expect("package.json 读不动");
        let v = text
            .lines()
            .find_map(|l| l.strip_prefix("  \"version\":")) // 顶层那一行（两格缩进），不认依赖里的
            .expect("package.json 里没有 version");
        let now = release_of(
            v.trim()
                .trim_end_matches(',')
                .trim_matches('"')
                .split('-')
                .next()
                .unwrap_or_default(),
        )
        .expect("version 不是 X.Y.Z");
        let due = release_of(PORT_RETIRED_DROP_IN).expect("PORT_RETIRED_DROP_IN 不是 X.Y.Z");
        assert!(
            now < due,
            "版本已到 {}.{}.{}，`port` 过渡 {PORT_RETIRED_DROP_IN} 到期：删 retired_port_line · DeclError::PortRetired · dispatch 那一支与它们的判据",
            now.0,
            now.1,
            now.2
        );
    }

    #[test]
    fn only_twice_in_one_item_is_rejected() {
        let d = parse("[a]\nonly = true\nprobe = echo a\n").unwrap();
        assert_eq!(d.items[0].only.as_deref(), Some("true"));
        let e = parse("[a]\nonly = true\nonly = false\n").unwrap_err();
        assert!(e.contains("第 3 行") && e.contains("only"), "{e}");
    }

    fn decl(extra: &str) -> Decl {
        parse(&format!(
            "# 注释\n[qz]\nfetch = https://x/qz-1.tar.gz {SHA} strip=1\nfetch = https://x/lib.conda {SHA}\n\
             setup = ./install --to {{dir}}\npath = bin\nenv = QZ_HOME={{dir}}\nenv = QZ_CACHE={{cache}}/c\n\
             probe = qz --version\ncap qzcap = ^qz 1\\.\ncap qzany = .\nwarm = qz fetch\nwhen = qz.lock sub/qz.lock\n\
             serve = qz serve\nsock = QZ_SOCK\n{extra}"
        ))
        .unwrap()
    }

    #[test]
    fn declaration_parses_into_items_and_rejects_bad_lines() {
        let d = decl("[bare]\nprobe = true\ncap b = .\n");
        assert_eq!(d.items.len(), 2);
        let q = &d.items[0];
        assert_eq!(q.fetch.len(), 2);
        assert_eq!(q.fetch[0].strip, 1);
        assert_eq!(q.env[0], ("QZ_HOME".into(), "{dir}".into()));
        assert_eq!(
            q.caps,
            [
                ("qzcap".into(), "^qz 1\\.".into()),
                ("qzany".into(), ".".into())
            ]
        );
        assert_eq!(q.when, ["qz.lock", "sub/qz.lock"]);
        assert!(d.items[1].fetch.is_empty());
        for bad in [
            "fetch = https://x/a.tar.gz 00\n",
            "[a]\nfetch = https://x/a.rar {SHA}\n",
            "[a]\npath = /abs\n",
            "[a]\nwhen = ../up\nwarm = x\n",
            "[a]\nenv = 1BAD=x\n",
            "[a]\ncap c = .\n",
            "[a]\nwarm = x\n",
            "[a]\nsock = P\n",
            // 回环 TCP 端口那一键已删：同机别的账号连得上
            "[a]\nserve = x\nport = P\n",
            "[a]\nbogus = 1\n",
            "[A]\n",
            "[a]\n[a]\n",
            "[a]\nsetup = x\nsetup = y\n",
        ] {
            assert!(parse(&bad.replace("{SHA}", SHA)).is_err(), "该拒：{bad}");
        }
        assert_eq!(parse("").unwrap().items.len(), 0);
    }

    /// 认的后缀只看下档的库：`.tar.bz2` 不认，报错带那份 url 与认得的那几种。
    #[test]
    fn an_archive_suffix_the_fetch_library_does_not_know_is_refused() {
        let e = parse(&format!("[a]\nfetch = https://x/a-1.tar.bz2 {SHA}\n")).unwrap_err();
        assert!(
            e.contains("https://x/a-1.tar.bz2") && e.contains(devsched_fetch::SUFFIXES),
            "{e}"
        );
    }

    #[test]
    fn dir_name_follows_what_is_installed_only() {
        let a = decl("");
        let b = parse(&format!("[qz]\nfetch = https://x/qz-1.tar.gz {SHA} strip=1\nfetch = https://x/lib.conda {SHA}\nsetup = ./install --to {{dir}}\n")).unwrap();
        assert_eq!(
            a.items[0].dir_name(),
            b.items[0].dir_name(),
            "探测 · 变量变了不重装"
        );
        let c = parse(&format!("[qz]\nfetch = https://x/qz-2.tar.gz {SHA}\n")).unwrap();
        assert_ne!(a.items[0].dir_name(), c.items[0].dir_name());
        assert!(a.items[0].dir_name().starts_with("qz-"));
        assert_eq!(a.items[0].dir_name().len(), "qz-".len() + 12);
        assert_ne!(a.digest, b.digest, "整份的摘要随哪一格变");
    }

    /// `{tree}` ＝ 这一趟这棵树在那台的根；进了变量 ⇒ 服务的去重键随树变（basedirs 这类服务起来时才读的设置，一棵树一份服务）。
    #[test]
    fn trip_env_expands_the_tree_root_and_each_tree_gets_its_own_service() {
        let d = decl("env = QZ_BASE={tree}:{cache}\n");
        let a = d.trip_env("/r", "/r/projects/p/t1");
        let b = d.trip_env("/r", "/r/projects/p/t2");
        assert_eq!(a.env["QZ_BASE"], "/r/projects/p/t1:/r/cache/qz");
        assert_eq!(
            a.services[0].env["QZ_BASE"], "/r/projects/p/t1:/r/cache/qz",
            "服务也拿到这棵树的根"
        );
        assert_ne!(a.services[0].key, b.services[0].key, "两棵树两份服务");
        let plain = decl("");
        assert_eq!(
            plain.trip_env("/r", "/r/projects/p/t1").services[0].key,
            plain.trip_env("/r", "/r/projects/p/t2").services[0].key,
            "变量里没有树根的照旧一台一份"
        );
    }

    /// 本仓的 sccache：同一台各树共用缓存（basedirs 剥树根），但编进 `CARGO_MANIFEST_DIR` 的照原样进键，跨树不中、不写坏别的树。
    /// 设了 `SCCACHE_BASEDIRS` 的项都要把 `CARGO_MANIFEST_DIR` 列进 `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS`；
    /// 版本 ≥ 0.20（Rust 认 basedirs 与这个变量的头一版）；basedirs 是服务起来时读的 ⇒ 服务的变量里就要是这棵树的根。
    #[test]
    fn this_repo_sccache_shares_across_trees_but_keys_the_manifest_dir_verbatim() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.devsched/tools");
        let d = parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let sc = d
            .items
            .iter()
            .find(|it| it.name == "sccache")
            .expect("声明里有 sccache");
        let env: BTreeMap<&str, &str> = sc
            .env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(env.get("RUSTC_WRAPPER"), Some(&"sccache"));
        assert!(
            env.get("SCCACHE_BASEDIRS")
                .is_some_and(|v| v.split(':').any(|b| b == "{tree}")),
            "basedirs 带树根：{env:?}"
        );
        for it in &d.items {
            if it.env.iter().any(|(k, _)| k == "SCCACHE_BASEDIRS") {
                let verbatim = it
                    .env
                    .iter()
                    .find(|(k, _)| k == "SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS")
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                assert!(
                    verbatim.split(',').any(|v| v.trim() == "CARGO_MANIFEST_DIR"),
                    "项 {} 开了 basedirs 却没把 CARGO_MANIFEST_DIR 列成照原样进键：编进它的产物会跨树命中、写坏别的树",
                    it.name
                );
            }
        }
        let ver = sc
            .fetch
            .iter()
            .find_map(|a| a.url.split("/download/v").nth(1)?.split('/').next())
            .and_then(release_of)
            .expect("sccache 的 fetch 地址里有 /download/vX.Y.Z/");
        assert!(
            ver >= (0, 20, 0),
            "sccache {ver:?} 早于 0.20：Rust 不认 basedirs"
        );
        let t = d.trip_env("/r", "/r/projects/cc-monitor/t1");
        let svc = t
            .services
            .iter()
            .find(|s| s.sock.as_deref() == Some("SCCACHE_SERVER_UDS"))
            .expect("sccache 服务");
        assert_eq!(
            svc.env.get("SCCACHE_BASEDIRS").map(String::as_str),
            Some("/r/projects/cc-monitor/t1"),
            "basedirs 是服务起来时读的：服务的环境里就要是这棵树的根"
        );
    }

    #[test]
    fn trip_env_expands_dir_and_cache_and_names_the_service() {
        let d = decl("");
        let t = d.trip_env("/r", "/r/projects/p/t");
        let dir = format!("/r/env/{}", d.items[0].dir_name());
        assert_eq!(t.env["QZ_HOME"], dir);
        assert_eq!(t.env["QZ_CACHE"], "/r/cache/qz/c");
        assert_eq!(t.path, [format!("{dir}/bin")]);
        assert_eq!(t.services.len(), 1);
        let s = &t.services[0];
        assert_eq!(
            (s.cmd.as_str(), s.sock.as_deref()),
            ("qz serve", Some("QZ_SOCK"))
        );
        assert_eq!(s.env, t.env);
        assert!(s.key.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(
            d.trip_env("/r", "/r/projects/p/t").services[0].key,
            s.key,
            "同一份声明同一个键"
        );
        assert_ne!(d.trip_env("/q", "/q/projects/p/t").services[0].key, s.key);
    }

    #[test]
    fn check_output_parses_ok_caps_and_rsync() {
        let s = parse_check(
            "ok qz-0123456789ab\ncap qzcap\nnoise\nrsync rsync  version 3.1.3  protocol version 31\n",
        );
        assert_eq!(s.ok, ["qz-0123456789ab".to_string()].into_iter().collect());
        assert_eq!(
            s.caps,
            ["qzcap".to_string(), RSYNC_CAP.to_string()]
                .into_iter()
                .collect()
        );
        assert!(
            !parse_check("rsync rsync  version 3.0.9  protocol version 30\n")
                .caps
                .contains(RSYNC_CAP)
        );
        assert!(!parse_check("rsync \n").caps.contains(RSYNC_CAP));
    }

    /// `cap` 的正则里写一回 `{v}` ⇒ 探针那一截在真 sh 里报 `cap <能力> <值>`，合不上报 `miss`；写错的解析就拒。
    #[test]
    fn a_cap_with_a_version_slot_reports_the_value() {
        let run = |cap: &str, out: &str| {
            let d = parse(&format!(
                "[a]\nprobe = printf '%s\\n' {}\ncap {cap}\n",
                q(out)
            ))
            .unwrap();
            let o = Command::new("sh")
                .arg("-c")
                .arg(d.probe_script(&d.items[0].caps.iter().map(|(c, _)| c.clone()).collect()))
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        assert_eq!(
            run("tmux = ^tmux (next-)?{v}", "tmux next-3.6"),
            "cap tmux 3.6\n"
        );
        assert_eq!(
            run("tmux = ^tmux (next-)?{v}", "tmux 3.5a"),
            "cap tmux 3.5\n"
        );
        assert_eq!(
            run("python = ^Python {v}", "Python 3.12.16"),
            "cap python 3.12.16\n"
        );
        assert_eq!(
            run(
                "java = version \"{v}",
                "openjdk version \"21.0.13\" 2025-10-21"
            ),
            "cap java 21.0.13\n"
        );
        assert_eq!(run("bash = ^bash {v}$", "bash 5"), "cap bash 5\n");
        assert!(run("tmux = ^tmux {v}", "tmux master").starts_with("miss tmux 0 "));
        assert_eq!(run("b = .", "x"), "cap b\n");
        assert_eq!(
            run("p = ^(py|px) {v}", "px 2.1"),
            "cap p 2.1\n",
            "括号在 {{v}} 前面照取"
        );
        // 真 sh 报的两行交给 parse_check：带值的进 vals，只报名的不进
        let s =
            parse_check(&(run("tmux = ^tmux (next-)?{v}", "tmux next-3.6") + &run("b = .", "x")));
        assert_eq!(
            s.caps,
            ["b".to_string(), "tmux".to_string()].into_iter().collect()
        );
        assert_eq!(s.vals.get("tmux").map(String::as_str), Some("3.6"));
        assert!(!s.vals.contains_key("b"));
        let e = parse("[twov]\nprobe = x\ncap t = ^{v} {v}\n").unwrap_err();
        assert!(e.contains("twov") && e.contains("{v}"), "{e}");
        let e = parse("[pyx]\nprobe = x\ncap p = ^python3{v}\n").unwrap_err();
        assert!(e.contains("pyx") && e.contains("^python3{v}"), "{e}");
        for bad in ["^x.{v}", "^tmux (v{v})", "^a {v}|b", "^a {v})"] {
            let e = parse(&format!("[ib]\nprobe = x\ncap p = {bad}\n")).unwrap_err();
            assert!(e.contains("ib") && e.contains(bad), "{bad} ⇒ {e}");
        }
        assert!(parse("[ok]\nprobe = x\ncap p = ^a {v}( b)?$\n").is_ok());
    }

    /// 本仓的声明解析得过；报值的 `-ver` 能力各带一回 `{v}`，门槛写在正则里的那几项还在（旧版 devsched 照报它们）。
    #[test]
    fn this_repo_declaration_parses() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.devsched/tools");
        let d = parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let caps: BTreeMap<&str, &str> = d
            .items
            .iter()
            .flat_map(|it| it.caps.iter().map(|(c, re)| (c.as_str(), re.as_str())))
            .collect();
        for c in [
            "tmux-ver",
            "node-ver",
            "java-ver",
            "python-ver",
            "bash-ver",
            "gui-ver",
        ] {
            assert_eq!(
                caps.get(c).map(|re| re.matches("{v}").count()),
                Some(1),
                "{c}"
            );
        }
        for c in [
            "tmux",
            "tmuxnew",
            "nodejs",
            "python311",
            "bash5",
            "jdk",
            "gui",
            "cargo",
        ] {
            assert!(caps.get(c).is_some_and(|re| !re.contains("{v}")), "{c}");
        }
    }

    /// 对账 · 装 · 删三份脚本在本机一个假根里照真的跑：装好的报 ok 与能力，没装的不报；删只删没人记着的。
    #[test]
    fn scripts_run_against_a_root_record_refs_report_and_drop_only_what_no_tree_keeps() {
        let t = crate::testkit::TempDir::new("environ-sh");
        let root = t.path();
        let env = root.join("env");
        std::fs::create_dir_all(&env).unwrap();
        let d = parse("[zq]\nprobe = echo zq 7\ncap zq7 = ^zq 7$\ncap zq8 = ^zq 8$\n[yy]\nsetup = echo made > f\n").unwrap();
        let run = |script: &str| {
            let o = Command::new("sh")
                .arg("-c")
                .arg(script)
                .current_dir(&env)
                .output()
                .unwrap();
            assert!(o.status.success(), "{script}\n{o:?}");
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        let seen = parse_check(&run(&d.check_script("p", "t1")));
        assert!(seen.ok.is_empty(), "还没装：{seen:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("projects/p/.env-t1")).unwrap(),
            d.dir_names().join("\n") + "\n"
        );
        for it in &d.items {
            run(&d.install_script(root.to_str().unwrap(), it));
        }
        assert_eq!(
            std::fs::read_to_string(env.join(d.items[1].dir_name()).join("f")).unwrap(),
            "made\n"
        );
        let seen = parse_check(&run(&d.check_script("p", "t1")));
        assert_eq!(seen.ok.len(), 2);
        assert!(
            seen.caps.contains("zq7") && !seen.caps.contains("zq8"),
            "{seen:?}"
        );
        // 缺的那一项照实报：探针退几 · 原样输出；那台的系统与 glibc 一行（只陈述，不归因）
        assert_eq!(
            seen.miss.get("zq8"),
            Some(&(0, "zq 7".to_string())),
            "{seen:?}"
        );
        assert!(!seen.miss.contains_key("zq7"));
        assert!(!seen.sys.is_empty(), "{seen:?}");
        assert_eq!(
            d.miss_words(&seen),
            [("zq8".to_string(), "探针 `echo zq 7` 退 0：zq 7".to_string())]
                .into_iter()
                .collect()
        );
        // 另一棵树（目录在）只用 zq；t1 的树目录在、改成只用 yy
        std::fs::create_dir_all(root.join("projects/p/t1")).unwrap();
        std::fs::create_dir_all(root.join("projects/p/t2")).unwrap();
        std::fs::write(
            root.join("projects/p/.env-t2"),
            format!("{}\n", d.items[0].dir_name()),
        )
        .unwrap();
        std::fs::create_dir_all(root.join("cache/zq")).unwrap();
        std::fs::create_dir_all(root.join("cache/gone")).unwrap();
        std::fs::create_dir_all(env.join("gone-0123456789ab")).unwrap();
        let out = run(&keep_script(&[]));
        assert!(
            out.contains("del gone-0123456789ab") && out.contains("delcache gone"),
            "{out}"
        );
        assert!(
            env.join(d.items[0].dir_name()).is_dir() && env.join(d.items[1].dir_name()).is_dir()
        );
        assert!(root.join("cache/zq").is_dir());
        // t2 的树没了、记得也早（拨到两天前）⇒ 它的记录与只有它记着的 zq 一起删
        std::fs::remove_dir_all(root.join("projects/p/t2")).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86400);
        std::fs::File::options()
            .write(true)
            .open(root.join("projects/p/.env-t2"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let only_yy = parse("[yy]\nsetup = echo made > f\n").unwrap();
        run(&only_yy.check_script("p", "t1"));
        let out = run(&keep_script(&[]));
        assert!(
            out.contains(&format!("del {}", d.items[0].dir_name())),
            "{out}"
        );
        assert!(out.contains("delcache zq"), "{out}");
        assert!(!root.join("projects/p/.env-t2").exists());
        assert!(env.join(only_yy.items[0].dir_name()).is_dir());
        assert!(!env
            .read_dir()
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".del-")));
    }

    /// 那台闲到点清过、`.env-*` 一份都没了，这一趟照上回对账的能力派：删项那一趟不删这一趟要用的项，只删没人用的。
    #[test]
    fn keep_script_never_drops_what_this_trip_uses() {
        let t = crate::testkit::TempDir::new("environ-keep");
        let env = t.path().join("env");
        std::fs::create_dir_all(env.join("use-0123456789ab")).unwrap();
        std::fs::create_dir_all(env.join("gone-0123456789ab")).unwrap();
        std::fs::create_dir_all(t.path().join("projects/p")).unwrap();
        let o = Command::new("sh")
            .arg("-c")
            .arg(keep_script(&["use-0123456789ab".to_string()]))
            .current_dir(&env)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success(), "{o:?}");
        assert!(
            env.join("use-0123456789ab").is_dir(),
            "这一趟要用的删了：{out}"
        );
        assert!(out.contains("del gone-0123456789ab"), "{out}");
        assert!(!out.contains("del use-"), "{out}");
    }
}
