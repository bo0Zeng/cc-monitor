//! 量具：**一台合成后端** ＋ **它那台机器的盘**（[`synth_fs`]：进程里一份、内存里的一棵树）＋ **一棵合成的目录树**。
//!
//! # 🔴 一、它为什么必须存在（而不是「起一个真后端」）
//!
//! `src/backend` **不是 `monitor` 的依赖**，也不是同一个 workspace 的成员
//! （它自己那份 `Cargo.toml` 的头注逐字：「Standalone crate, intentionally NOT part
//! of a workspace」）⇒ `cargo test -p monitor --lib` 这一趟里，**后端那份代码
//! 既没被链进来、也没有一个保证存在的二进制**。
//!
//! 真后端那条路存在，但它住 `tests/e2e/`（脚本 ＋ 真 exec），而那些判据**不在
//! `--lib` 那一格的执行链上**（门禁 `cargo` 那一格跑的就是 `--lib`）。
//! ⇒ 要一条**能红的、进得了门禁的**端到端判据，只有这一条路：
//! 在进程里立一台按**冻结契约**答话的后端。
//!
//! # 🔴 二、它答话的依据是那份**冻结的线上契约**，不是我随手编的形状
//!
//! 每一条应答的字段名与语义逐条对着 `src/doc/IPC-PROTOCOL.md §10` 写
//! （那份文档的读者在仓外）。而「我照它写了」这件事**不靠自律**：
//! [`super::tests::the_reply_shapes_match_the_frozen_wire_contract`] 现读那份文档、
//! 把它那几张表里的字段名抠出来，与 `find.rs` 声明的 [`crate::find::FIND_FIELDS`]
//! ／ [`crate::find::STATUS_FIELDS`] 对拍成**集合相等**。
//!
//! # ⚠ 三、它**买不到**什么（这是本摞最要紧的一条边界）
//!
//! - **它不是后端。** 它的索引是「把那棵树 `read_dir` 走一遍、存一摞字节」，
//!   与 `src/backend/files/index.rs` 那份（连续 blob ＋ u32 界桩 ＋ overlay）**不是同一份实现**。
//!   ⇒ 本摞判据买到的是**客户端侧那条链**（发命令 · 解析回参 · 画到帧上）真的通，
//!   **不是**后端那份真索引的正确性 —— 后者的判据住 `tests/backend/files/`。
//! - **它挂在通道宿主的 `Backends` 那一格上**（[`wire_up`]：真回环口、
//!   真路由器，窗口手里拿的就是生产那个 `chan::client::Client`）。
//!   ⇒ 「窗口 → 通道 → 路由器」在射程里；**宿主往 `inbound_client` 转交那一跳不在**
//!   （这台合成后端就坐在那一跳的位置上）。那一跳的能力协商（后端没声明的命令一个字节都不发）
//!   由本台后端**照样演**：没在 [`FakeBackend::offered`] 里的命令答 `Peer{Unsupported}`，
//!   而且**不进线上记录**（没发出去）。
//! - **时延买不到。** 这台后端在同一个进程里、走回环。
//!
//! # 四、那棵树：**采结构不采内容**
//!
//! 路径由 [`super::super::corpus::synth_paths`]（生产件，`24e` 就在的那一份）生成，
//! **一个真路径都没有** —— 真路径带个人信息，而判据要的是结构。
//!
//! ⚠ **段长与深度被夹紧了**（[`SEG_CAP`] / [`DEPTH_CAP`]）：
//! `corpus` 那份采样会产出单段上千字符、深度几十级的路径，而
//! Linux 的单段上限是 255 字节、Windows 的整条路径上限是 260 字符。
//! 这棵树今天住在内存里（[`synth_fs`]，不落盘），夹紧照留：窗口画的就是这些路径，
//! 它们得是一台真机器上建得出来的样子。
//! ⇒ **这棵树刻意不与那张分布表对拍** —— 那一条是
//! `corpus_tests` 的活，本模块要的只是「一棵形状不平凡、内容全合成的真树」。
//! 夹紧这件事有判据看着：[`super::tests::the_synthetic_tree_is_not_a_trivial_shape`]。

/// 单段最多这么多字符。Linux 的 `NAME_MAX` 是 255；留大半余量，
/// 顺带让整条路径在 Windows 的 260 上限里也放得下。
///
/// 🔴 **它是真承重的**（第二轮死值验的刀 20 逼出来的 —— 逐条见
/// [`clamped_relatives`] 的头注）：`corpus` 那条长文件名动辄上百字符，
/// 而本常量与 [`DEPTH_CAP`] 一起把「相对那一段的长度」钉在
/// `the_synthetic_tree_is_not_a_trivial_shape` 判的那个预算里。
pub const SEG_CAP: usize = 24;

/// 最多这么多级。`corpus` 的深度中位是 10、p90 是 13，夹到 6 是为了
/// 「`临时目录前缀 + 6×24` 仍然远小于 260」。
pub const DEPTH_CAP: usize = 6;

/// 合成后端那台机器的**盘**：进程里一份、内存里的一棵树（路径 → 那一条）。
///
/// # 为什么是内存里的一棵树，而不是临时目录
///
/// 合成后端要答「列一个目录」「走一棵树」。落在真盘上就得在测试里遍历目录，
/// 而 `scanning_guard_registry` 对测试段裸遍历零容忍；
/// 生产里也没有一条列本机目录的路可借（窗口只列远端，经后端 `files-ls`）。
/// ⇒ 那台机器的盘本来就是合成的，就让它整个住在内存里：造树 · 列目录 · 走树 · 读字节都在这一份上。
///
/// # 形状
///
/// - 键是**远端那一形**（[`remote_form`]：分隔符一律 `/`，末尾不带 `/`）；入参收 `&Path` 也收 `&str`，进来先换形。
/// - 进程里一份，同一台真机器的盘一样是全局的：并行的用例各用各的根（[`plant`] 的根带 tag · pid · 种子），
///   收尾删自己那一棵（[`synth_fs::remove_all`]）。
/// - 写一条会把上面每一级补成目录（同 `create_dir_all`）；空目录照样在（[`synth_fs::mkdir_all`]）。
/// - 每一条带一个修改时间（缺省定值 [`synth_fs::FAKE_MTIME_SECS`]；截图场景用 [`synth_fs::set_mtime`] 钉成场景里那几个）。
/// - 键是 `String` ⇒ 名字只有 UTF-8 那一形；非 UTF-8 那一形由
///   `super::tests::a_non_utf8_hit_keeps_its_bytes_and_says_it_is_lossy` 单独喂一份十六进制夹具去判。
pub mod synth_fs {
    use std::collections::BTreeMap;
    use std::sync::{LazyLock, Mutex};

    /// 盘上的一条。
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Node {
        pub is_dir: bool,
        /// 文件的字节（目录恒空）。
        pub bytes: Vec<u8>,
        /// 权限的低 12 位（文件缺省 `0o644`、目录 `0o755`）。
        pub mode: u32,
        /// 修改时间（epoch 秒；缺省 [`FAKE_MTIME_SECS`]，截图场景按场景钉死的那几个改它）。
        pub mtime: u64,
    }

    /// 缺省的修改时间（定值：判据要的是「窗口照抄后端送的那一格」，不是真时间）。
    pub const FAKE_MTIME_SECS: u64 = 1_759_363_200;

    static DISK: LazyLock<Mutex<BTreeMap<String, Node>>> = LazyLock::new(Default::default);

    fn key(p: impl AsRef<std::path::Path>) -> String {
        let s = super::remote_form(&p.as_ref().to_string_lossy());
        match s.trim_end_matches('/') {
            "" => "/".to_string(),
            t => t.to_string(),
        }
    }

    fn parents_of(k: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = k;
        while let Some(i) = at.rfind('/') {
            at = &at[..i];
            if at.is_empty() || at.ends_with(':') {
                break;
            }
            out.push(at.to_string());
        }
        out
    }

    fn dir_node() -> Node {
        Node {
            is_dir: true,
            bytes: Vec::new(),
            mode: 0o755,
            mtime: FAKE_MTIME_SECS,
        }
    }

    /// 建一个目录（连同上面每一级）。
    pub fn mkdir_all(p: impl AsRef<std::path::Path>) {
        let k = key(p);
        let mut d = DISK.lock().unwrap();
        for at in parents_of(&k).into_iter().chain([k]) {
            d.entry(at).or_insert_with(dir_node);
        }
    }

    /// 写一份文件（上面每一级补成目录；已有 ⇒ 换掉内容）。
    pub fn write(p: impl AsRef<std::path::Path>, bytes: impl AsRef<[u8]>) {
        let k = key(p);
        let mut d = DISK.lock().unwrap();
        for at in parents_of(&k) {
            d.entry(at).or_insert_with(dir_node);
        }
        d.insert(
            k,
            Node {
                is_dir: false,
                bytes: bytes.as_ref().to_vec(),
                mode: 0o644,
                mtime: FAKE_MTIME_SECS,
            },
        );
    }

    /// 改一条的权限位（不在 ⇒ 什么都不做）。
    pub fn set_mode(p: impl AsRef<std::path::Path>, mode: u32) {
        if let Some(n) = DISK.lock().unwrap().get_mut(&key(p)) {
            n.mode = mode;
        }
    }

    /// 改一条的修改时间（不在 ⇒ 什么都不做）。
    pub fn set_mtime(p: impl AsRef<std::path::Path>, secs: u64) {
        if let Some(n) = DISK.lock().unwrap().get_mut(&key(p)) {
            n.mtime = secs;
        }
    }

    /// 删掉这一条与它下面的整棵（同 `remove_dir_all`；不在 ⇒ 什么都不做）。
    pub fn remove_all(p: impl AsRef<std::path::Path>) {
        let k = key(p);
        let under = format!("{k}/");
        DISK.lock()
            .unwrap()
            .retain(|at, _| at != &k && !at.starts_with(&under));
    }

    /// 那一条（不在 ⇒ `None`）。
    pub fn node(p: impl AsRef<std::path::Path>) -> Option<Node> {
        DISK.lock().unwrap().get(&key(p)).cloned()
    }

    pub fn exists(p: impl AsRef<std::path::Path>) -> bool {
        node(p).is_some()
    }

    pub fn is_dir(p: impl AsRef<std::path::Path>) -> bool {
        node(p).is_some_and(|n| n.is_dir)
    }

    /// 一个目录的直接子项（完整路径, 那一条），按路径排；不是目录 ⇒ `None`。
    pub fn children(dir: impl AsRef<std::path::Path>) -> Option<Vec<(String, Node)>> {
        let k = key(dir);
        let d = DISK.lock().unwrap();
        if k != "/" && !d.get(&k).is_some_and(|n| n.is_dir) {
            return None;
        }
        let under = if k == "/" { k.clone() } else { format!("{k}/") };
        Some(
            d.range(under.clone()..)
                .take_while(|(at, _)| at.starts_with(&under))
                .filter(|(at, _)| !at[under.len()..].contains('/'))
                .map(|(at, n)| (at.clone(), n.clone()))
                .collect(),
        )
    }

    /// 这个根下面的每一条（不含根自己）：（路径字节, 是不是目录），按路径排。
    pub fn walk(root: impl AsRef<std::path::Path>) -> Vec<(Vec<u8>, bool)> {
        let k = key(root);
        let under = if k == "/" { k } else { format!("{k}/") };
        DISK.lock()
            .unwrap()
            .range(under.clone()..)
            .take_while(|(at, _)| at.starts_with(&under))
            .map(|(at, n)| (at.clone().into_bytes(), n.is_dir))
            .collect()
    }
}

/// 一棵合成树的**全部条目**（绝对路径），以及它在 [`synth_fs`] 上的根。
pub struct SynthTree {
    /// 根：借本机临时目录那一形当名字（**不落盘**），平台分隔符照本机。
    pub root: std::path::PathBuf,
    /// 🔴 **这棵树该有的每一条**（目录 ＋ 文件，根自己不算）。
    ///
    /// 它由**路径算术**算出来（[`closure_of`]），**不是**走一趟盘数出来的
    /// —— 那样两侧就同源了，而这一摞的相等断言正是拿它当另一侧。
    pub entries: std::collections::BTreeSet<String>,
}

impl Drop for SynthTree {
    fn drop(&mut self) {
        // 收尾放 `Drop` 里 —— **panic 时它照样跑**，写在用例末尾的不会。
        synth_fs::remove_all(&self.root);
    }
}

impl SynthTree {
    /// 这棵树里路径含 `needle` 的那些条目 —— **预期集**（[`remote_form`] 那一形：窗口看见的就是它）。
    ///
    /// 纯路径过滤，不碰磁盘、不碰那台合成后端。
    ///
    /// 🔴 只比**根以下那一段**：根借的是本机临时目录的名字，它碰巧含 `needle` 时
    /// 拿整条比就是全集都中（如临时目录 `qc.M5Kg7q` 含 `7q`）—— 同一份代码看临时目录名红绿。
    /// 搜的本来就只是这棵树里的名字。
    pub fn expected(&self, needle: &str) -> std::collections::BTreeSet<String> {
        let root = self.root.to_string_lossy();
        self.entries
            .iter()
            .filter(|p| {
                p.strip_prefix(root.as_ref())
                    .and_then(|r| r.strip_prefix(std::path::MAIN_SEPARATOR))
                    .is_some_and(|r| r.contains(needle))
            })
            .map(|p| remote_form(p))
            .collect()
    }

    /// 根交给窗口的那一形（窗口的 `cwd`）。
    pub fn remote_root(&self) -> String {
        remote_form(&self.root.to_string_lossy())
    }
}

/// 本机夹具路径 → 当「远端」交给窗口的那一形：分隔符一律 `/`。
///
/// 要求：「只有远端，没有本机」：远端路径恒用 `/`，窗口切路径只认 `/`（`source::parent_dir` 头注）。
/// 本摞拿本机临时目录演那台远端 —— Linux 上恒等；Windows 上 `C:\…\x` 换成 `C:/…/x`（Windows 的文件 API 两种都认，
/// 合成后端拿它回盘上照样打得开）。不换 ⇒ 窗口把整条 `C:\…\x` 当成一个名字（Windows runner 上那几条红）。
pub fn remote_form(local: &str) -> String {
    remote_form_with(local, std::path::MAIN_SEPARATOR)
}

/// 同 [`remote_form`]，本机分隔符由调用方交 —— 判据在 Linux 上注入 `\` 演 Windows 那一形。
pub fn remote_form_with(local: &str, sep: char) -> String {
    local.replace(sep, "/")
}

/// 把 `corpus` 那几条路径夹紧成「落得到盘上」的相对路径。
///
/// # 🔴 **取的是「最后 `DEPTH_CAP` 段」，不是「前 `DEPTH_CAP` 段」—— 这一条是死值验逼出来的**
///
/// 〔2026-09-21，`24f` 第四刀第二轮死值验的**刀 20**〕上一版取的是**前** `DEPTH_CAP` 段，
/// 而那一刀（把 [`SEG_CAP`] 从 24 放宽到 **200**）**没有红**。逮到的是真东西：
///
/// `corpus::synth_paths` 刻意把长度余量堆到**1～2 段**上，而**头一段必定是最末那一段**
/// （它自己的注释逐字：「最后一段（文件名）优先」）—— 也就是说那条又长又真实的
/// 「长文件名」**长在路径末尾**。取前 6 段就把它**整段丢掉**了
/// ⇒ 留下的全是 2～9 字符的短段 ⇒ **`SEG_CAP` 事实上从不生效**，
/// 而它的头注却写着「它挡住了上千字符的单段」。那句话是假的，
/// 而且假在「一条看起来是门的东西其实是装饰」这个方向上（本仓最贵那族病的形状）。
///
/// ⇒ 改成取**最后** `DEPTH_CAP` 段：那个长文件名留下来了，
/// [`SEG_CAP`] 从此**真的**在夹它，而刀 20 会红。
/// ⚠ 顺带一个好处：这棵树的形状从此更像真数据
/// （「深路径段短，末尾常有一个长文件名」）。
fn clamped_relatives(n: usize, seed: u64) -> std::collections::BTreeSet<Vec<String>> {
    let mut out = std::collections::BTreeSet::new();
    for p in crate::corpus::synth_paths(n, seed) {
        let all: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        let from = all.len().saturating_sub(DEPTH_CAP);
        let segs: Vec<String> = all[from..]
            .iter()
            .map(|s| s.chars().take(SEG_CAP).collect::<String>())
            .filter(|s| !s.is_empty())
            .collect();
        if !segs.is_empty() {
            out.insert(segs);
        }
    }
    out
}

/// 一摞相对路径 → **它们的前缀闭包**（每一级目录都算一条条目）。
///
/// 回的是 `(相对段列表, 是不是目录)`：某一条是另一条的**真前缀** ⇒ 它必须是目录。
fn closure_of(
    rels: &std::collections::BTreeSet<Vec<String>>,
) -> std::collections::BTreeMap<Vec<String>, bool> {
    let mut all: std::collections::BTreeMap<Vec<String>, bool> = std::collections::BTreeMap::new();
    for segs in rels {
        for k in 1..=segs.len() {
            let prefix = segs[..k].to_vec();
            let is_dir = k < segs.len();
            let e = all.entry(prefix).or_insert(is_dir);
            // 只要有**任何一条**路径把它当中间目录，它就是目录。
            *e = *e || is_dir;
        }
    }
    all
}

/// 在 [`synth_fs`] 上造出一棵合成树。
///
/// `tag` 只用来让并行跑的用例各有自己的根（本仓 `cargo test` 默认并行）。
pub fn plant(tag: &str, n: usize, seed: u64) -> SynthTree {
    let root = std::env::temp_dir().join(format!(
        "ccm-filewin-find-{tag}-{}-{}",
        std::process::id(),
        seed
    ));
    synth_fs::remove_all(&root);
    synth_fs::mkdir_all(&root);
    let rels = clamped_relatives(n, seed);
    let closure = closure_of(&rels);
    let mut entries = std::collections::BTreeSet::new();
    for (segs, is_dir) in &closure {
        let mut p = root.clone();
        for s in segs {
            p.push(s);
        }
        if *is_dir {
            synth_fs::mkdir_all(&p);
        } else {
            synth_fs::write(&p, b"");
        }
        entries.insert(p.to_string_lossy().to_string());
    }
    SynthTree { root, entries }
}

// ═══════════════════════════════════════════════════════════════════
// 那台合成后端
// ═══════════════════════════════════════════════════════════════════

/// 一趟 `files-index-status` 该报什么 —— **这几个数由用例给**，
/// 因为「界面显示的是后端报的那个数」这件事只有喂两组不同的数才判得出来。
#[derive(Clone, Debug)]
pub struct Declared {
    pub rewalk_interval_secs: u64,
    pub age_secs: u64,
    /// `None` = 按 `age_secs > rewalk_interval_secs` 自己算（同后端 `index::is_stale`）；
    /// `Some(b)` = 用例钉死（判据要单独喂 `stale` 那一侧）。
    pub stale: Option<bool>,
    pub unreadable_dirs: u64,
    /// 读不进去的那几个目录（后端交前 20 个的线上形；夹具直接给）。
    pub unreadable_paths: Vec<String>,
    pub truncated: bool,
    pub browse_watches: u64,
    pub browse_watch_cap: u64,
    /// 后端声明的冷启动首建估计。
    pub cold_first_build_secs: u64,
    /// 没走进去的挂载点个数。
    pub skipped_mounts: u64,
}

impl Default for Declared {
    fn default() -> Self {
        Self {
            // 🔴 **刻意不是 300。** 后端今天声明的是 300，而这一摞要证明界面画的是
            //    「后端报的那个数」—— 用 300 当夹具就分不出「显示了」与「写死了」。
            rewalk_interval_secs: 4242,
            age_secs: 7,
            stale: None,
            unreadable_dirs: 0,
            unreadable_paths: Vec::new(),
            truncated: false,
            browse_watches: 0,
            browse_watch_cap: 64,
            // 🔴 同上：**刻意不是 10**（后端今天声明的那个数）。
            cold_first_build_secs: 4747,
            skipped_mounts: 0,
        }
    }
}

/// 这台合成后端收到过的每一行请求（按顺序）。
pub type WireLog = std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>;

/// 一台按 `src/doc/IPC-PROTOCOL.md §10` 答话的合成后端。
pub struct FakeBackend {
    /// 它手上那份索引：根 ＋ 每条（路径, 是不是目录）（`None` = **还没建过** ⇒ `index_missing: true`）。
    index: Option<(String, Vec<(Vec<u8>, bool)>)>,
    /// 它当自己家目录的那一处（`files-find` 不给 `under` 时的范围、`files-index-rebuild` 不给 `path` 时的根）。
    home: Option<String>,
    /// 给了 ⇒ 一屏最多回这么多条（不管窗口要多少）—— 判据要一屏小到最后一行露在帧上。
    page_cap: Option<usize>,
    /// 给了 ⇒ 范围不在索引里时 `cover_root` 回这一处（没给 ⇒ 回搜的范围本身）—— 判据要它与当前目录不同，
    /// 才认得出窗口重走的是后端给的根、不是自己手上的目录。
    cover_at: Option<String>,
    declared: Declared,
    /// 它声明自己认得哪几条命令（`hello.commands`）。
    pub offered: Vec<String>,
    pub log: WireLog,
    /// 本机后端代存的那几段（票 → 交齐的段），`files-text-save` 照段数 · 字节数对上才存。
    parts: std::collections::BTreeMap<String, Vec<Vec<u8>>>,
    /// 本机后端代拉的那几份（票 → 整份字节），`files-pull-part` 逐段交，最后一段交出去就忘。
    pulled: std::collections::BTreeMap<String, Vec<u8>>,
    /// 最近一次存成拼出来的那一份（`(root/rel, 全文)`）—— 判据拿它与原文比。
    pub committed: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>>,
    /// 第几段（段号）起按「盘满」那一档拒（演「交到一半断了」）。
    pub refuse_part_at: Option<u64>,
    /// 合成后端的「盘」：完整路径 → 此刻那份文本（没登记的路径 = `text of <path>`）。
    /// 读交出这一份的摘要，存盘（`files-write-text` / `files-commit-text`）按 CAS 比它 —— 判据改它就是「别人在这期间写了」。
    pub disk: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    /// 给了 ⇒ `files-index-rebuild` 的**应答扣住**，等用例放行才回。
    /// 索引照常当场建好（与后端「走完才回」的时序不同，但窗口只看应答什么时候到）——
    /// 判据要在「重走还在飞」那一刻跑一帧，看首建那一行在不在。
    hold_rebuild: Option<std::sync::Arc<tokio::sync::Notify>>,
    /// `files-grep` 回的那一份成品（`None` ⇒ 按「这台后端拒」那一档：`unreadable`）。
    pub grep_reply: Option<serde_json::Value>,
    /// 给了 ⇒ `files-menu` 照这一句拒（演「本机后端没答成」）。
    pub menu_refused: Option<String>,
    /// 给了 ⇒ 答 `files-menu` 之前先改一改那一份成品（演「后端说这一件灰着、为什么是 X」）。
    pub menu_tweak: Option<fn(&mut cmd_wire::files::DeskMenu)>,
    /// 给了 ⇒ `files-menu` 的应答扣住，等用例放行（每放一次走一条）。
    pub menu_hold: Option<std::sync::Arc<tokio::sync::Semaphore>>,
    /// 给了 ⇒ `files-grep` 的应答扣住，等用例放行才回（「停」那条判据要在它还在飞那一刻撤）。
    hold_grep: Option<std::sync::Arc<tokio::sync::Notify>>,
    /// 给了 ⇒ 读这一个路径的 `files-read-text` 应答扣住，等用例放行才回（「它还在飞时连挪几下」要它真的还在飞）。
    hold_read_text: Option<(String, std::sync::Arc<tokio::sync::Notify>)>,
    /// 路径换名（截图那几张）：`(窗口看到的前缀, 盘上真的前缀)` —— 进来的参数把前者换成后者再答，答出去的再换回来，
    /// 窗口里的面包屑就是一台真机器那样的 `/home/user/…`，看不到沙箱路径。
    pub alias: Option<(String, String)>,
    /// `plan-files` 回的那一份（`None` ⇒ 不在任何一片里：`slice: null`）；用例改它 ＝ 计划变了。
    pub plan_reply: std::sync::Arc<std::sync::Mutex<Option<serde_json::Value>>>,
    /// 给了 ⇒ 往订了 `changed/plan` 的那几条流推一格（格体原样），订上了几条记在 `plan_subs`；
    /// 没给 ⇒ 那条流同别的流一样当场关（开着的流是窗口里一趟常驻的活，等「一趟都不在路上」的判据会等不完）。
    pub plan_push: Option<tokio::sync::broadcast::Sender<String>>,
    pub plan_subs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 同 `plan_push`，那条流是 `changed/files_dir`（格体 `{key}`）。
    pub dir_push: Option<tokio::sync::broadcast::Sender<String>>,
    pub dir_subs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 这一问跟在 JSON 后面的原样体（通道那一跳的拼拆，`filewin_contract::split_body`）：进来时是送块那一块，答完是读回的那一块。
    wire_body: Option<Vec<u8>>,
}

impl FakeBackend {
    pub fn new(offered: &[&str], declared: Declared) -> Self {
        Self {
            wire_body: None,
            index: None,
            home: None,
            page_cap: None,
            cover_at: None,
            declared,
            offered: offered.iter().map(|s| s.to_string()).collect(),
            log: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            parts: Default::default(),
            pulled: Default::default(),
            committed: Default::default(),
            refuse_part_at: None,
            disk: Default::default(),
            hold_rebuild: None,
            grep_reply: None,
            menu_refused: None,
            menu_tweak: None,
            menu_hold: None,
            hold_grep: None,
            hold_read_text: None,
            alias: None,
            plan_reply: Default::default(),
            plan_push: None,
            plan_subs: Default::default(),
            dir_push: None,
            dir_subs: Default::default(),
        }
    }

    /// 把 `files-grep` 的应答扣到 `gate` 被 `notify_one` 为止。
    pub fn holding_grep(mut self, gate: std::sync::Arc<tokio::sync::Notify>) -> Self {
        self.hold_grep = Some(gate);
        self
    }

    /// 合成盘上此刻那一份。
    fn on_disk(&self, path: &str) -> String {
        self.disk
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or_else(|| format!("text of {path}"))
    }

    /// CAS 那一关（同后端 `overwrite_text_expecting` 的形状）：`expect.sha256` 必须等于盘上那份的摘要。
    fn cas(
        &self,
        path: &str,
        args: &serde_json::Value,
    ) -> Result<
        (),
        (
            bool,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
        ),
    > {
        let want = args["expect"]["sha256"].as_str();
        match want {
            None => Err((
                false,
                Some("bad_args".into()),
                Some("少了 `expect`".into()),
                None,
            )),
            Some(w) if w != fake_sha256(&self.on_disk(path)) => Err((
                false,
                Some("stale".into()),
                Some(format!("refuse write: {path} 在你打开之后被改过了")),
                None,
            )),
            Some(_) => Ok(()),
        }
    }

    /// 把读 `path` 的那一趟 `files-read-text` 的应答扣到 `gate` 被 `notify_one` 为止（别的路径照回）。
    pub fn holding_read_text(
        mut self,
        path: &str,
        gate: std::sync::Arc<tokio::sync::Notify>,
    ) -> Self {
        self.hold_read_text = Some((path.to_string(), gate));
        self
    }

    /// 把 `files-index-rebuild` 的应答扣到 `gate` 被 `notify_one` 为止（见 [`FakeBackend::hold_rebuild`]）。
    pub fn holding_rebuild(mut self, gate: std::sync::Arc<tokio::sync::Notify>) -> Self {
        self.hold_rebuild = Some(gate);
        self
    }

    /// 让它开局就**已经**有一份索引（`files-index-rebuild` 那条阴性对照要它）。
    pub fn preindexed(mut self, root: &std::path::Path) -> Self {
        self.index = Some((remote_form(&root.to_string_lossy()), synth_fs::walk(root)));
        self
    }

    /// 一屏最多回 `n` 条。
    pub fn paging_by(mut self, n: usize) -> Self {
        self.page_cap = Some(n);
        self
    }

    /// 给它一个家目录（窗口不开「只搜当前目录」时，搜的与重走的都是这一处）。
    /// 见 [`Self::alias`]。
    pub fn aliased(mut self, shown: &str, real: &std::path::Path) -> Self {
        self.alias = Some((shown.to_string(), real.to_string_lossy().to_string()));
        self
    }

    /// 范围不在索引里时让它回这一处当 `cover_root`（见 [`Self::cover_at`]）。
    pub fn covering_at(mut self, root: &std::path::Path) -> Self {
        self.cover_at = Some(remote_form(&root.to_string_lossy()));
        self
    }

    pub fn homed(mut self, home: &std::path::Path) -> Self {
        self.home = Some(remote_form(&home.to_string_lossy()));
        self
    }

    /// 答一条请求。回的是 `(ok, code, message, data)` —— 与
    /// `InboundClient::route_reply` 的入参同形。
    fn answer(
        &mut self,
        cmd: &str,
        args: &serde_json::Value,
    ) -> (
        bool,
        Option<String>,
        Option<String>,
        Option<serde_json::Value>,
    ) {
        match cmd {
            // 计划反查：回用例给的那一份（判定在后端 `plan/owners.rs`，这里只供窗口排版）。
            "plan-files" => (
                true,
                None,
                None,
                Some(
                    self.plan_reply
                        .lock()
                        .unwrap()
                        .clone()
                        .unwrap_or_else(|| serde_json::json!({ "slice": null, "entries": [] })),
                ),
            ),
            // 按内容搜：回用例给的那一份成品（窗口侧只判收、画、跳；走树的正确性判在 `tests/backend/files/grep_tests.rs`）。
            "files-grep" => match &self.grep_reply {
                Some(v) => (true, None, None, Some(v.clone())),
                None => (
                    false,
                    Some("unreadable".into()),
                    Some("要搜的这个目录读不到".into()),
                    None,
                ),
            },
            "files-index-status" => (true, None, None, Some(self.status_json())),
            // 主目录：`homed` 给过 ⇒ 答它（「复制到另一台」那一块选择器缺省停在那台的主目录）；没给 ⇒ 读不到。
            "files-home" => match &self.home {
                Some(h) => (true, None, None, Some(serde_json::json!({ "path": h }))),
                None => (
                    false,
                    Some("unreadable".into()),
                    Some("主目录读不到".into()),
                    None,
                ),
            },
            "files-index-rebuild" => {
                // 不给 `path` ⇒ 家目录（同后端）。
                let root = match args.get("path") {
                    None => self.home.clone(),
                    Some(v) => v.as_str().map(str::to_string),
                };
                let Some(root) = root else {
                    return (
                        false,
                        Some("bad_path".into()),
                        Some("这个根不认".into()),
                        None,
                    );
                };
                let root = root.as_str();
                // 🔴 照后端那一层的语义：**根读不进去是「拒」，不是走出一棵空树**
                //    （`src/doc/IPC-PROTOCOL.md §10` 逐字，常驻那一份一个字节不动）。
                if !synth_fs::is_dir(root) {
                    return (
                        false,
                        Some("unreadable".into()),
                        Some("这个根打不开".into()),
                        None,
                    );
                }
                let paths = synth_fs::walk(root);
                let resident: usize =
                    paths.iter().map(|(p, _)| p.len()).sum::<usize>() + 5 * paths.len();
                let entries = paths.len();
                self.index = Some((root.to_string(), paths));
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({
                        "path": root,
                        "entries": entries,
                        "resident_bytes": resident,
                        "unreadable_dirs": self.declared.unreadable_dirs,
                        "unreadable_paths": self.declared.unreadable_paths,
                        "truncated": self.declared.truncated,
                        "skipped_mounts": 0,
                    })),
                )
            }
            "files-browse" => {
                let n = args
                    .get("dirs")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                self.declared.browse_watches = n as u64;
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({
                        "added": n,
                        "removed": 0,
                        "rejected": 0,
                        "browse_watch_cap": self.declared.browse_watch_cap,
                        "watching": n,
                        "watch_failed": 0,
                        "watch_error": null,
                    })),
                )
            }
            // 文件名搜索：**这台合成后端只认字面子串**（对全路径），语法不在它这里 ——
            //   窗口侧只判「发原样的词与号 · 画 · 翻页 · 照后端说的重走」，语法的正确性判在后端那棵树。
            "files-find" => {
                let Some(q) = args.get("query").and_then(|v| v.as_str()) else {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("少了 `query`".into()),
                        None,
                    );
                };
                // 「整台机器」⇒ 范围是这台合成机器的根：它的家（合成树）；没给家才是 `/`。
                //   🔴 不拿真盘上的 `/` 当范围：那样范围不在索引里 ⇒ 窗口照后端语义发一趟重走、合成后端就去走整台真机器，
                //   机器一忙要走好几分钟（判据撞兜底上限、看着像按墙钟判的慢），还读了沙箱外的整棵盘。
                let machine = args.get("scope").and_then(|v| v.as_str()) == Some("machine");
                let under = if machine {
                    Some(serde_json::Value::String(
                        self.home.clone().unwrap_or_else(|| "/".into()),
                    ))
                } else {
                    args.get("under").cloned().filter(|v| !v.is_null())
                };
                let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .filter(|n| *n > 0)
                    .unwrap_or(1000) as usize;
                let limit = self.page_cap.map_or(limit, |c| c.min(limit));
                let seq = args.get("seq").cloned().unwrap_or(serde_json::Value::Null);
                let home = self.home.clone().map(serde_json::Value::String);
                let fresh_root = under.clone().or(home).unwrap_or(serde_json::Value::Null);
                let Some((root, idx)) = self.index.as_ref() else {
                    // **索引还没建过** —— 几个数全 0，而那不是「没搜到」。
                    return (
                        true,
                        None,
                        None,
                        Some(serde_json::json!({
                            "hits": Vec::<String>::new(),
                            "total_hits": 0,
                            "truncated": false,
                            "scanned": 0,
                            "index_missing": true,
                            "stale": false,
                            "index_root": null,
                            "out_of_index": false,
                            "cover_root": fresh_root,
                            "seq": seq,
                            "offset": offset,
                            "start": fresh_root,
                            "sort": args.get("sort").cloned().unwrap_or("relevance".into()),
                            "desc": args.get("desc").cloned().unwrap_or(false.into()),
                            "scope_text": said_scope(fresh_root.as_str(), 0),
                            "fresh_text": said_fresh(true, 0),
                        })),
                    );
                };
                // 范围只认字符串形（字节形一律当「不在索引里」）。
                let scope = under.as_ref().map(|v| v.as_str().map(str::to_string));
                let covered = match &scope {
                    None => true,
                    Some(Some(u)) => u == root || u.starts_with(&format!("{root}/")),
                    Some(None) => false,
                };
                let inside = |p: &[u8]| match &scope {
                    Some(Some(u)) => p.starts_with(format!("{u}/").as_bytes()),
                    Some(None) => false,
                    None => true,
                };
                // 起点：`under` 或家目录；位置 ＝ 父目录相对它那一段。
                let start: Option<String> = under
                    .as_ref()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .or_else(|| self.home.clone());
                let location = |p: &[u8]| -> Vec<u8> {
                    let parent = &p[..p.iter().rposition(|&b| b == b'/').unwrap_or(0)];
                    match &start {
                        Some(st) => {
                            let st = st.trim_end_matches('/').as_bytes();
                            if parent == st {
                                Vec::new()
                            } else if parent.starts_with(st) && parent.get(st.len()) == Some(&b'/')
                            {
                                parent[st.len() + 1..].to_vec()
                            } else {
                                parent.to_vec()
                            }
                        }
                        None => parent.to_vec(),
                    }
                };
                let name = |p: &[u8]| {
                    p[p.iter().rposition(|&b| b == b'/').map_or(0, |i| i + 1)..].to_vec()
                };
                // 只比索引根以下那一段（同 [`SynthTree::expected`]）：根住临时目录，它的名字碰巧含搜索词
                //   ⇒ 拿整条比就成了全集都中（如临时目录 `qc.M5Kg7q` 含 `7q`）。
                let below_root = |p: &'_ [u8]| -> Vec<u8> {
                    let r = root.trim_end_matches('/').as_bytes();
                    match p.strip_prefix(r) {
                        Some(rest) if rest.first() == Some(&b'/') => rest[1..].to_vec(),
                        _ => p.to_vec(),
                    }
                };
                let mut all: Vec<&(Vec<u8>, bool)> = idx
                    .iter()
                    .filter(|(p, _)| inside(p) && contains(&below_root(p), q.as_bytes()))
                    .collect();
                // 排序：合成后端只认「名称」「位置」两列（其余照索引序），倒序就倒过来。
                match args.get("sort").and_then(|v| v.as_str()) {
                    Some("name") => {
                        all.sort_by(|a, b| name(&a.0).cmp(&name(&b.0)).then(a.0.cmp(&b.0)))
                    }
                    Some("location") => all.sort_by(|a, b| {
                        (location(&a.0), name(&a.0))
                            .cmp(&(location(&b.0), name(&b.0)))
                            .then(a.0.cmp(&b.0))
                    }),
                    _ => {}
                }
                if args.get("desc").and_then(|v| v.as_bool()) == Some(true) {
                    all.reverse();
                }
                let page: Vec<serde_json::Value> = all
                    .iter()
                    .skip(offset)
                    .take(limit)
                    .map(|(p, d)| {
                        // 盘上那两格照合成盘读（大小；时间是定值）；名字里对上搜索词的那几段。
                        let md = synth_fs::node(String::from_utf8_lossy(p).as_ref());
                        let n = name(p);
                        let marks: Vec<[usize; 2]> = (!q.is_empty())
                            .then(|| {
                                n.windows(q.len())
                                    .enumerate()
                                    .filter(|(_, w)| w.eq_ignore_ascii_case(q.as_bytes()))
                                    .map(|(i, _)| [i, i + q.len()])
                                    .take(1)
                                    .collect()
                            })
                            .unwrap_or_default();
                        serde_json::json!({
                            "path": to_json(p),
                            "kind": if *d { "dir" } else { "file" },
                            "class": if *d { "folder" } else { "other" },
                            "location": to_json(&location(p)),
                            "size": md.as_ref().filter(|m| !m.is_dir).map(|m| m.bytes.len() as u64),
                            "mtime_secs": md.as_ref().map(|m| m.mtime),
                            // 真后端按那台本地钟写好的短写法（合成后端写一个固定的字，窗口只照抄）。
                            "mtime_text": md.as_ref().map(|_| "10-02"),
                            "marks": marks,
                        })
                    })
                    .collect();
                let d = &self.declared;
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({
                        "truncated": all.len() > offset + page.len(),
                        "hits": page,
                        "total_hits": all.len(),
                        "scanned": idx.len(),
                        "index_missing": false,
                        "stale": d.stale.unwrap_or(d.age_secs > d.rewalk_interval_secs),
                        "index_root": root,
                        "out_of_index": !covered,
                        "cover_root": if covered {
                            serde_json::Value::String(root.clone())
                        } else {
                            self.cover_at.clone().map_or(fresh_root, serde_json::Value::String)
                        },
                        "seq": seq,
                        "offset": offset,
                        "scope_text": said_scope(start.as_deref(), all.len()),
                        "fresh_text": said_fresh(false, d.age_secs),
                        "start": start,
                        "sort": args.get("sort").cloned().unwrap_or("relevance".into()),
                        "desc": args.get("desc").cloned().unwrap_or(false.into()),
                    })),
                )
            }
            // 列目录：列合成盘（[`synth_fs`]）上那一层，按线上契约把每一条摊成 `{path, kind, size}`。
            "files-ls" => {
                let Some(dir) = args.get("path").and_then(|v| v.as_str()) else {
                    return (
                        false,
                        Some("bad_path".into()),
                        Some("少了 `path`".into()),
                        None,
                    );
                };
                let rows = synth_fs::children(dir).map(|kids| {
                    kids.into_iter()
                        .map(|(path, n)| crate::source::Row {
                            name: crate::source::remote_basename(&path).to_string(),
                            path,
                            is_dir: n.is_dir,
                            size: n.bytes.len() as u64,
                            lossy_name: false,
                        })
                        .collect::<Vec<_>>()
                });
                match rows {
                    Some(mut rows) => {
                        // 合成后端也排：目录在前，按名称（小写）· 大小（大的在前）· 类型；`reverse` 只反那一列。
                        let sort: cmd_wire::files::LsSort = args
                            .get("sort")
                            .and_then(|v| serde_json::from_value(v.clone()).ok())
                            .unwrap_or_default();
                        rows.sort_by(|a, b| {
                            use cmd_wire::files::LsSortBy as B;
                            let col = match sort.by {
                                B::Size => b.size.cmp(&a.size),
                                B::Type => fake_gates(&a.name, a.is_dir, 0)
                                    .0
                                    .cmp(&fake_gates(&b.name, b.is_dir, 0).0),
                                B::Name | B::Mtime => std::cmp::Ordering::Equal,
                            };
                            let col = if sort.reverse { col.reverse() } else { col };
                            let name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
                            let name = if sort.reverse && sort.by == B::Name {
                                name.reverse()
                            } else {
                                name
                            };
                            b.is_dir.cmp(&a.is_dir).then(col).then(name)
                        });
                        // 照线上类型拼（两端共用的那一份）：形状由类型定，不手写。
                        let entries: Vec<cmd_wire::files::LsEntry> = rows
                            .iter()
                            .map(|r| cmd_wire::files::LsEntry {
                                path: cmd_wire::files::WirePath::from(
                                    remote_form(&r.path).as_str(),
                                ),
                                shown: cmd_wire::files::WirePath::from(
                                    remote_form(&r.path).as_str(),
                                ),
                                name: cmd_wire::files::WirePath::from(r.name.as_str()),
                                kind: if r.is_dir {
                                    cmd_wire::files::FileKind::Dir
                                } else {
                                    cmd_wire::files::FileKind::File
                                },
                                size: Some(r.size),
                                size_text: Some(copy_core::size_text(r.size)),
                                mtime_secs: None,
                                mtime_text: None,
                                mtime_full: None,
                                link_dir: None,
                                link_to: None,
                                class: fake_gates(&r.name, r.is_dir, r.size).0,
                                type_text: fake_gates(&r.name, r.is_dir, r.size).1,
                                gates: fake_gates(&r.name, r.is_dir, r.size).2,
                                // 合成后端照真后端那一法判隐藏（名字点开头）。
                                hidden: r.name.starts_with('.'),
                            })
                            .collect();
                        let total = entries.len() as u64;
                        // 只要一窗（`range`）⇒ 只交排好的那一窗，两个总数照整份（同真后端 `common::views`）。
                        let range: Option<cmd_wire::sync::Range> = args
                            .get("range")
                            .and_then(|v| serde_json::from_value(v.clone()).ok());
                        let entries: Vec<_> = match range {
                            Some(r) => entries
                                .into_iter()
                                .skip(r.from as usize)
                                .take(r.limit as usize)
                                .collect(),
                            None => entries,
                        };
                        (
                            true,
                            None,
                            None,
                            Some(
                                serde_json::to_value(ls_window(
                                    total as u32,
                                    entries,
                                    cmd_wire::files::LsHead {
                                        shown: cmd_wire::files::WirePath::default(),
                                        up: None,
                                        crumbs: Vec::new(),
                                        truncated: false,
                                        total,
                                        unreadable: 0,
                                        at_home: false,
                                        // 合成后端照真后端那一法答箭头那一列（请求的那一列）与朝向（时间 · 大小第一下从大到小，`reverse` 反过来）。
                                        by: sort.by,
                                        descending: matches!(
                                            sort.by,
                                            cmd_wire::files::LsSortBy::Size
                                                | cmd_wire::files::LsSortBy::Mtime
                                        ) != sort.reverse,
                                        next: None,
                                        exact: None,
                                    },
                                ))
                                .unwrap(),
                            ),
                        )
                    }
                    // 不在了 ⇒ `not_found`；在、但不是目录 ⇒ `not_dir`。码与那句话同真后端
                    //   （`src/backend/files/mod.rs` 的 `ls_now`：按 `io::ErrorKind` 分码，话是 `beFilesRead.ls.unreadable`）。
                    None => {
                        let (code, kind) = if synth_fs::exists(dir) {
                            ("not_dir", std::io::ErrorKind::NotADirectory)
                        } else {
                            ("not_found", std::io::ErrorKind::NotFound)
                        };
                        let said = copy_core::copy_text(
                            "beFilesRead.ls.unreadable",
                            &[
                                ("name", crate::source::remote_basename(dir)),
                                ("kind", &copy_core::io_reason(kind)),
                            ],
                        );
                        (false, Some(code.into()), Some(said), None)
                    }
                }
            }
            // 那条路径上有没有东西：问合成盘。
            "files-stat" => {
                let Some(p) = args.get("path").and_then(|v| v.as_str()) else {
                    return (
                        false,
                        Some("bad_path".into()),
                        Some("少了 `path`".into()),
                        None,
                    );
                };
                if let Some(node) = synth_fs::node(p) {
                    // 照后端那一格（unix 上那台）：送 `mode`（合成盘上那一条的低 12 位）。
                    let mode = Some(node.mode & 0o7777);
                    let v = serde_json::to_value(cmd_wire::files::StatReply {
                        path: cmd_wire::files::WirePath::from(p),
                        up: None,
                        kind: cmd_wire::files::FileKind::File,
                        size: 0,
                        size_text: copy_core::size_text(0),
                        readonly: false,
                        mode,
                        mtime_secs: None,
                        mtime_text: None,
                        mtime_full: None,
                        owner: None,
                        link_target: None,
                    })
                    .unwrap();
                    (true, None, None, Some(v))
                } else {
                    (
                        false,
                        Some("unreadable".into()),
                        Some("这个路径读不到".into()),
                        None,
                    )
                }
            }
            // 读一份文本：按路径里的字眼演后端那几形
            //   （`binary` ⇒ `not_text` · `huge` ⇒ `too_large` · `gone` ⇒ `unreadable`），其余交回
            //   `text of <path>` —— 判据要的是「窗口发了什么、怎么落那几形」，不是真读盘。
            "files-read-text" => {
                let Some(p) = args.get("path").and_then(|v| v.as_str()) else {
                    return (
                        false,
                        Some("bad_path".into()),
                        Some("少了 `path`".into()),
                        None,
                    );
                };
                for (word, code) in [
                    ("binary", "not_text"),
                    ("huge", "too_large"),
                    ("gone", "unreadable"),
                ] {
                    if p.contains(word) {
                        return (false, Some(code.into()), Some(format!("{code}：{p}")), None);
                    }
                }
                let text = self.on_disk(p);
                let n = text.len();
                (
                    true,
                    None,
                    None,
                    Some(
                        serde_json::json!({ "path": p, "text": text, "bytes": n, "sha256": fake_sha256(&text) }),
                    ),
                )
            }
            // 拉一份交本机后端（按后端 `control/files/text_relay.rs` 的契约演）：读合成盘上那份的字节（图片判据要真字节去解码），
            //   过 `cap` ⇒ `too_large`、那一句带上限（同后端那一句）；回 `{bytes, parts}`，段经 `files-pull-part` 逐段交。
            "files-pull" => {
                let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let cap = args.get("cap").and_then(|v| v.as_u64()).unwrap_or(0);
                let ticket = args["ticket"].as_str().unwrap_or("").to_string();
                match synth_fs::node(p).filter(|n| !n.is_dir).ok_or("not a file") {
                    Ok(node) if node.bytes.len() as u64 > cap => (
                        false,
                        Some("too_large".into()),
                        Some(copy_core::copy_text(
                            "rsFilewinPicture.read.grew",
                            &[("limit", &copy_core::size_text(cap))],
                        )),
                        None,
                    ),
                    Ok(node) => {
                        let n = node.bytes.len();
                        let parts = n.div_ceil(cmd_wire::files::RELAY_PART);
                        self.pulled.insert(ticket, node.bytes);
                        (
                            true,
                            None,
                            None,
                            Some(serde_json::json!({ "bytes": n, "parts": parts })),
                        )
                    }
                    Err(e) => (
                        false,
                        Some("unreadable".into()),
                        Some(format!("unreadable：{e}")),
                        None,
                    ),
                }
            }
            "files-pull-part" => {
                let ticket = args["ticket"].as_str().unwrap_or("").to_string();
                let seq = args["seq"].as_u64().unwrap_or(u64::MAX) as usize;
                let Some(all) = self.pulled.get(&ticket) else {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("没这张票".into()),
                        None,
                    );
                };
                let parts = all.len().div_ceil(cmd_wire::files::RELAY_PART);
                let a = seq.saturating_mul(cmd_wire::files::RELAY_PART);
                if seq >= parts {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("段号过了".into()),
                        None,
                    );
                }
                let b = (a + cmd_wire::files::RELAY_PART).min(all.len());
                self.wire_body = Some(all[a..b].to_vec());
                if seq + 1 == parts {
                    self.pulled.remove(&ticket);
                }
                (true, None, None, Some(serde_json::json!({ "seq": seq })))
            }
            // 解压：只记下来、不落盘；`rel` 里带 `taken` 且没带 `fresh` ⇒ 按「落点已在」答 `exists`；
            //   带 `bad` ⇒ 按「不认这种包」拒；否则回一组定值（落点带不带 ` (2)` 看 `fresh`）。
            "files-extract" => {
                let rel = args.get("rel").and_then(|v| v.as_str()).unwrap_or("");
                let fresh = args.get("fresh").and_then(|v| v.as_bool()).unwrap_or(false);
                if rel.contains("bad") {
                    return (
                        false,
                        Some("unsupported".into()),
                        Some("不认这种包".into()),
                        None,
                    );
                }
                if rel.contains("taken") && !fresh {
                    return (
                        false,
                        Some("exists".into()),
                        Some("/srv/taken 已经在了".into()),
                        None,
                    );
                }
                let path = if fresh { "/srv/taken (2)" } else { "/srv/pkg" };
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({
                        "path": path, "files": 4, "dirs": 2, "links": 1, "bytes": 3072, "size_text": copy_core::size_text(3072),
                    })),
                )
            }
            // 算大小：只记下来、回一组定值；`path` 里带 `refuse` ⇒ 按「读不到」拒。
            "files-size" => {
                let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                if path.contains("refuse") {
                    return (
                        false,
                        Some("unreadable".into()),
                        Some("这个路径读不到：PermissionDenied".into()),
                        None,
                    );
                }
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({
                        "path": path, "bytes": 2048, "size_text": copy_core::size_text(2048), "files": 3, "dirs": 2, "links": 1,
                        "other": 0, "skipped_mounts": 0, "unreadable_dirs": 0, "said": format!("量过 {path}"),
                    })),
                )
            }
            // 复制：只记下来、不落盘；`root` 里带 `refuse` ⇒ 按围栏那一档拒，
            //   否则回一个定值字节数（判据要的是「那个数原样带回来」）。
            "files-copy" => {
                let root = args.get("root").and_then(|v| v.as_str()).unwrap_or("");
                if root.contains("refuse") {
                    return (
                        false,
                        Some("refused".into()),
                        Some("refuse write: 围栏".into()),
                        None,
                    );
                }
                // 应答照后端：逐项，每一项带 `files` / `dirs`；源名没有扩展名（合成目录 `a/d`）⇒ 按「一棵」回一组定值。
                let items = args["items"].as_array().cloned().unwrap_or_default();
                let outcomes: Vec<serde_json::Value> = items
                    .iter()
                    .enumerate()
                    .map(|(k, it)| {
                        let from = it["from"].as_str().unwrap_or("");
                        let tree = !crate::source::remote_basename(from).contains('.');
                        let (files, dirs) = if tree { (3, 2) } else { (1, 0) };
                        serde_json::json!({ "key": k.to_string(), "state": "done", "path": root, "bytes": 42, "files": files, "dirs": dirs })
                    })
                    .collect();
                let n = outcomes.len();
                (
                    true,
                    None,
                    None,
                    Some(
                        serde_json::json!({ "outcomes": outcomes, "said": said_done("render.codeBlock.copy", n) }),
                    ),
                )
            }
            // 写面五条：**只记下来、不落盘**（判据要的是「窗口发了哪一条、参数长什么样」），
            //   `root` 里带 `refuse` 的一律按后端围栏那一档拒（`refused`）。
            // 存盘那一条：先过 CAS（盘上那份 == 打开时那份），过了才记进合成盘、交新摘要。
            "files-write-text" => {
                let root = args.get("root").and_then(|v| v.as_str()).unwrap_or("");
                let rel = args.get("rel").and_then(|v| v.as_str()).unwrap_or("");
                if root.contains("refuse") {
                    return (
                        false,
                        Some("refused".into()),
                        Some("refuse write: 围栏".into()),
                        None,
                    );
                }
                let at = format!("{root}/{rel}");
                if let Err(e) = self.cas(&at, args) {
                    return e;
                }
                let content = args["content"].as_str().unwrap_or("").to_string();
                let sha = fake_sha256(&content);
                let n = content.len();
                self.disk.lock().unwrap().insert(at.clone(), content);
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({ "path": at, "bytes": n, "sha256": sha })),
                )
            }
            "files-mkdir" | "files-delete" | "files-rename" | "files-chmod" => {
                let root = args.get("root").and_then(|v| v.as_str()).unwrap_or("");
                if root.contains("refuse") {
                    return (
                        false,
                        Some("refused".into()),
                        Some("refuse write: 围栏".into()),
                        None,
                    );
                }
                // 新名字带 `exists` ⇒ 「落点名被占了」那一档（后端 `exists`，就地改名 / 新建据它说「x 已存在」）。
                let to = args
                    .get(if cmd == "files-rename" { "to" } else { "rel" })
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                // 盘上真有那一项（截图那几张的合成目录）也算被占了。
                let taken = !to.is_empty() && synth_fs::exists(format!("{root}/{to}"));
                if (cmd == "files-rename" || cmd == "files-mkdir")
                    && (to.contains("exists") || taken)
                {
                    return (
                        false,
                        Some("exists".into()),
                        Some("目标已经在了（不覆盖）".into()),
                        None,
                    );
                }
                let n = args["items"].as_array().map_or(0, Vec::len);
                let reply = match cmd {
                    // 改权限：逐项，回改之前的位（撤销据它；合成值恒 0o644）。
                    "files-chmod" => serde_json::json!({
                        "outcomes": (0..n).map(|k| serde_json::json!({ "key": k.to_string(), "state": "done", "path": root, "before": 0o644 })).collect::<Vec<_>>(),
                        "said": said_done("beFiles.batch.verbChmod", n),
                    }),
                    "files-delete" => serde_json::json!({
                        "outcomes": (0..n).map(|k| serde_json::json!({ "key": k.to_string(), "state": "done", "path": root, "removed": 1 })).collect::<Vec<_>>(),
                        "said": said_done("rsFilewinWriteops.label.delete", n),
                    }),
                    _ => serde_json::json!({ "path": root }),
                };
                (true, None, None, Some(reply))
            }
            // 新建空文件：同写面五条「只记下来、不落盘」；`root` 带 `refuse` ⇒ 围栏那一档，
            //   `rel` 带 `exists` ⇒ 「目标已经在了」那一档（后端 `O_EXCL` 失败走的是 `exists`）。
            "files-create" => {
                let root = args.get("root").and_then(|v| v.as_str()).unwrap_or("");
                let rel = args.get("rel").and_then(|v| v.as_str()).unwrap_or("");
                if root.contains("refuse") {
                    return (
                        false,
                        Some("refused".into()),
                        Some("refuse write: 围栏".into()),
                        None,
                    );
                }
                if rel.contains("exists") {
                    return (
                        false,
                        Some("exists".into()),
                        Some("目标已经在了（不覆盖）".into()),
                        None,
                    );
                }
                // 带 `single` 而 `rel` 不是一段名字 ⇒ 后端 `bad_name` 那一档（这里只摆那一形的应答，规则住后端）。
                let single = args.get("single").and_then(|v| v.as_bool()) == Some(true);
                if single && (rel.is_empty() || rel.contains('/') || rel == "." || rel == "..") {
                    return (
                        false,
                        Some("bad_name".into()),
                        Some(format!("名称不能是路径：{rel}")),
                        None,
                    );
                }
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({ "path": format!("{root}/{rel}"), "bytes": 0 })),
                )
            }
            // 存大文本交本机后端：按后端 `control/files/text_relay.rs` 的契约演 —— 段号从 0 连着来（第 0 段重起一份，
            //   接不上 ⇒ `bad_args`、已攒的不动）；存那一条照段数 · 字节数对上才存。往那台分块是本机后端里的事，不在这里演。
            "files-text-part" => {
                let ticket = args["ticket"].as_str().unwrap_or("").to_string();
                let Some(seq) = args["seq"].as_u64() else {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("少了 `seq`".into()),
                        None,
                    );
                };
                // 这一段是命令后面跟着的原样体（同后端：不进 JSON）。
                let content = self.wire_body.take().unwrap_or_default();
                if self.refuse_part_at.is_some_and(|at| seq >= at) {
                    return (false, Some("io_failed".into()), Some("盘满了".into()), None);
                }
                if seq == 0 {
                    self.parts.insert(ticket.clone(), Vec::new());
                }
                let got = self.parts.get(&ticket).map_or(0, Vec::len) as u64;
                if seq != got || !self.parts.contains_key(&ticket) {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("段号接不上".into()),
                        None,
                    );
                }
                let n = content.len();
                if let Some(v) = self.parts.get_mut(&ticket) {
                    v.push(content);
                }
                (true, None, None, Some(serde_json::json!({ "bytes": n })))
            }
            "files-text-save" => {
                let ticket = args["ticket"].as_str().unwrap_or("").to_string();
                let (Some(parts), Some(bytes)) = (args["parts"].as_u64(), args["bytes"].as_u64())
                else {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("少了段数或字节数".into()),
                        None,
                    );
                };
                let got = self.parts.remove(&ticket).unwrap_or_default();
                let joined: Vec<u8> = got.concat();
                let n = joined.len() as u64;
                let whole = String::from_utf8(joined).unwrap_or_default();
                if got.len() as u64 != parts || n != bytes || whole.len() as u64 != bytes {
                    return (
                        false,
                        Some("bad_args".into()),
                        Some("段对不上".into()),
                        None,
                    );
                }
                let root = args["root"].as_str().unwrap_or("");
                let rel = args["rel"].as_str().unwrap_or("");
                if root.contains("refuse") {
                    return (
                        false,
                        Some("refused".into()),
                        Some("refuse write: 围栏".into()),
                        None,
                    );
                }
                let at = format!("{root}/{rel}");
                if let Err(e) = self.cas(&at, args) {
                    return e;
                }
                let sha = fake_sha256(&whole);
                self.disk.lock().unwrap().insert(at.clone(), whole.clone());
                *self.committed.lock().unwrap() = Some((at.clone(), whole));
                (
                    true,
                    None,
                    None,
                    Some(serde_json::json!({ "path": at, "bytes": bytes, "sha256": sha })),
                )
            }
            other => (
                false,
                Some("unknown_command".into()),
                Some(format!("`{other}` 不认")),
                None,
            ),
        }
    }

    fn status_json(&self) -> serde_json::Value {
        let d = &self.declared;
        let (missing, entries, resident) = match self.index.as_ref() {
            None => (true, 0usize, 0usize),
            Some((_, idx)) => (
                false,
                idx.len(),
                idx.iter().map(|(p, _)| p.len()).sum::<usize>() + 5 * idx.len(),
            ),
        };
        let stale = d
            .stale
            .unwrap_or(!missing && d.age_secs > d.rewalk_interval_secs);
        serde_json::json!({
            "index_missing": missing,
            "entries": entries,
            "resident_bytes": resident,
            "unreadable_dirs": if missing { 0 } else { d.unreadable_dirs },
            "unreadable_paths": if missing { Vec::new() } else { d.unreadable_paths.clone() },
            "truncated": if missing { false } else { d.truncated },
            "age_secs": if missing { 0 } else { d.age_secs },
            "rewalk_interval_secs": d.rewalk_interval_secs,
            "stale": stale,
            "browse_watches": d.browse_watches,
            "browse_watch_cap": d.browse_watch_cap,
            "cold_first_build_secs": d.cold_first_build_secs,
            "skipped_mounts": if missing { 0 } else { d.skipped_mounts },
            "hole_texts": if missing { Vec::new() } else { said_holes(d.truncated, entries, d.skipped_mounts) },
            "unreadable_text": if missing { None } else { said_unreadable(d.unreadable_dirs) },
        })
    }
}

// 状态行那几句：真后端照文案表写（`backend/files/index.rs` 钉它的样子）；合成后端编一套自己的字，
// 窗口画出来的恰是这几句 ⇒ 窗口没自己拼。

/// 合成后端写的「起点以下 · 几个」。
pub fn said_scope(start: Option<&str>, n: usize) -> String {
    format!("合成·{}以下·{n}个", start.unwrap_or("?"))
}

/// 合成后端写的「清单多久前」；没建过 ⇒ 没建那一句。
pub fn said_fresh(missing: bool, age_secs: u64) -> String {
    if missing {
        "合成·清单没建".into()
    } else {
        format!("合成·清单{age_secs}秒前")
    }
}

/// 合成后端写的清单不全那几句。
pub fn said_holes(truncated: bool, entries: usize, mounts: u64) -> Vec<String> {
    let mut v = Vec::new();
    if truncated {
        v.push(format!("合成·截在{entries}条"));
    }
    if mounts > 0 {
        v.push(format!("合成·{mounts}个盘没走"));
    }
    v
}

/// 合成后端写的「n 个目录无权限」。
pub fn said_unreadable(n: u64) -> Option<String> {
    (n > 0).then(|| format!("合成·{n}个目录无权限"))
}

/// 字节级子串（后端那一侧逐字是「匹配是字节级的，不做归一化」）。
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

/// 路径字节 → 线上那两种形（`cmd_wire::files::WirePath`，后端回送用的同一份）。
fn to_json(bytes: &[u8]) -> serde_json::Value {
    serde_json::json!(cmd_wire::files::WirePath::from(bytes))
}

/// 一台**挂在通道宿主上**的合成后端。
///
/// 回的那个 `WireLog` 是**它收到过的每一行请求**（按顺序）——
/// `§3.5.2a` 那条判据数的就是它里面的 `files-index-rebuild`。
pub struct Wired {
    pub origin: String,
    pub log: WireLog,
    /// 问菜单成品（`files-menu`，寻址本机）的那几条入参，按顺序；不进 [`Self::log`]（那一摞判的是对那台说了什么）。
    pub menus: WireLog,
    /// 窗口手里那条线 —— 生产那个 `chan::client::Client`，拨的是真回环口。
    pub line: crate::source::Line,
    /// 每一问到合成后端时还剩的期限（命令名 · 剩多少），按顺序。
    pub lefts: Lefts,
}

/// 每一问到时还剩的期限（命令名 · 剩多少）。
pub type Lefts = std::sync::Arc<std::sync::Mutex<Vec<(String, std::time::Duration)>>>;

/// 把 [`FakeBackend`] 挂成通道宿主的 `Backends`。
struct Hosted {
    be: std::sync::Mutex<FakeBackend>,
    log: WireLog,
    menus: WireLog,
    lefts: Lefts,
}

impl comms_inward::chan::router::Backends for Hosted {
    fn call(
        &self,
        origin: comms_inward::chan::wire::Origin,
        op: comms_inward::chan::wire::Op,
        payload: comms_inward::chan::wire::Body,
        _view: Option<serde_json::Value>,
        left: std::time::Duration,
        _cancel: comms_inward::chan::wire::CancelToken,
    ) -> futures::future::BoxFuture<
        'static,
        Result<comms_inward::chan::wire::Body, comms_inward::chan::wire::CallError>,
    > {
        self.lefts.lock().unwrap().push((op.0.clone(), left));
        use comms_inward::chan::wire::{Body, CallError, PeerFault};
        let (json, body) = filewin_contract::split_body(&payload.0);
        let args: serde_json::Value =
            serde_json::from_slice(json).unwrap_or(serde_json::Value::Null);
        let mut be = self.be.lock().unwrap();
        be.wire_body = body.map(<[u8]>::to_vec);
        // 路径换名：参数里窗口那一形 → 盘上那一形（答出去的在下面换回来）。
        let swap = |v: &serde_json::Value, from: &str, to: &str| -> serde_json::Value {
            serde_json::from_str(
                &serde_json::to_string(v)
                    .unwrap_or_default()
                    .replace(from, to),
            )
            .unwrap_or(serde_json::Value::Null)
        };
        // 菜单成品：本机后端那一份（照桌面那张表的真函数答，表只住后端一处），每台都认；记进自己那一摞。
        if op.0 == <cmd_wire::files::FilesMenuReq as cmd_wire::Call>::NAME {
            self.menus.lock().unwrap().push(args.clone());
            let reply = match &be.menu_refused {
                Some(why) => Err(why.clone()),
                None => serde_json::from_value::<cmd_wire::files::FilesMenuReq>(args)
                    .map(|req| backend_files::menu::desk_menu(&req))
                    .map(|mut m| {
                        if let Some(t) = be.menu_tweak {
                            t(&mut m);
                        }
                        m
                    })
                    .map_err(|e| e.to_string()),
            };
            let hold = be.menu_hold.clone();
            return Box::pin(async move {
                if let Some(h) = hold {
                    if let Ok(p) = h.acquire().await {
                        p.forget();
                    }
                }
                match reply {
                    Ok(m) => Ok(Body(serde_json::to_vec(&m).unwrap_or_default())),
                    Err(e) => Err(CallError::Peer {
                        why: PeerFault::Refused {
                            body: Body(
                                serde_json::to_vec(
                                    &serde_json::json!({ "code": "bad_args", "said": e }),
                                )
                                .unwrap_or_default(),
                            ),
                        },
                    }),
                }
            });
        }
        let alias = be.alias.clone();
        let args = match &alias {
            Some((shown, real)) => swap(&args, shown, real),
            None => args,
        };
        // 一组（`files-batch-run`，寻址本机后端）：合成后端学本机后端代跑 —— 那条命令照记、照答（记的那一格 `at` 是那一组的台），
        //   结局包成 `BatchRun`：标题是合成的「合成·<命令>」、那一句是那条命令回的 `said`、有没成的 ⇒ 重试原样那一组、
        //   改权限回了 `before` ⇒ 撤销一组改回去。没声明那条命令 ⇒ 同下面「一个字节都不发」。
        if op.0 == <cmd_wire::files::batch::FilesBatchRunReq as cmd_wire::Call>::NAME {
            use cmd_wire::files::batch::{BatchEnd, BatchReply, BatchRun, ItemState};
            let Ok(run) =
                serde_json::from_value::<cmd_wire::files::batch::FilesBatchRunReq>(args.clone())
            else {
                return Box::pin(async {
                    Err(CallError::Peer {
                        why: PeerFault::Unsupported,
                    })
                });
            };
            let order = serde_json::to_value(&run.job.order).unwrap_or_default();
            let cmd = order["cmd"].as_str().unwrap_or_default().to_string();
            // 本机后端往那台发的那一条带票（同一组一张；判据只认「带着」，值不比）。
            let mut inner = order["args"].clone();
            if let Some(o) = inner.as_object_mut() {
                o.insert("ticket".into(), serde_json::json!(run.ticket));
            }
            if !be.offered.iter().any(|c| c == &cmd) {
                return Box::pin(async {
                    Err(CallError::Peer {
                        why: PeerFault::Unsupported,
                    })
                });
            }
            self.log.lock().unwrap().push(serde_json::json!({
                "cmd": cmd, "args": inner, "at": run.job.machine.to_string(),
            }));
            let (ok, code, message, data) = be.answer(&cmd, &inner);
            let data = match &alias {
                Some((shown, real)) => data.map(|d| swap(&d, real, shown)),
                None => data,
            };
            let reply = data.and_then(|d| serde_json::from_value::<BatchReply>(d).ok());
            let end = match (ok, reply) {
                (true, Some(reply)) => BatchEnd::Done { reply },
                (true, None) => BatchEnd::Done {
                    reply: BatchReply {
                        outcomes: Vec::new(),
                        said: String::new(),
                    },
                },
                (false, _) => BatchEnd::Failed {
                    failed: cmd_wire::failed::Failed {
                        code: code.unwrap_or_default(),
                        said: message.unwrap_or_default(),
                        ..Default::default()
                    },
                },
            };
            let said = match &end {
                BatchEnd::Done { reply } => reply.said.clone(),
                BatchEnd::Failed { failed } => failed.said.clone(),
                BatchEnd::Dropped => String::new(),
            };
            let failed_any = matches!(&end, BatchEnd::Done { reply }
                if reply.outcomes.iter().any(|o| matches!(o.state, ItemState::Failed | ItemState::Exists)));
            let undo = match (&run.job.order, &end) {
                (cmd_wire::files::batch::BatchOrder::FilesChmod(req), BatchEnd::Done { reply })
                    if !reply.outcomes.is_empty()
                        && reply.outcomes.iter().all(|o| o.before.is_some()) =>
                {
                    let mut back = req.clone();
                    back.mode = format!("{:o}", reply.outcomes[0].before.unwrap_or_default());
                    vec![cmd_wire::files::batch::BatchJob {
                        machine: run.job.machine.clone(),
                        order: cmd_wire::files::batch::BatchOrder::FilesChmod(back),
                    }]
                }
                _ => Vec::new(),
            };
            let out = BatchRun {
                end,
                title: format!("合成·{cmd}"),
                said,
                lines: Vec::new(),
                copy: None,
                retry: failed_any.then(|| run.job.clone()),
                undo,
            };
            return Box::pin(async move { Ok(Body(serde_json::to_vec(&out).unwrap_or_default())) });
        }
        // 能力协商（同 `InboundClient::call` 第一行）：没声明的命令**一个字节都不发** ⇒ 不进记录。
        if !be.offered.iter().any(|c| c == &op.0) {
            return Box::pin(async {
                Err(CallError::Peer {
                    why: PeerFault::Unsupported,
                })
            });
        }
        self.log
            .lock()
            .unwrap()
            .push(serde_json::json!({ "cmd": op.0, "args": args, "at": origin.to_string() }));
        let (ok, code, message, data) = be.answer(&op.0, &args);
        let back = be.wire_body.take();
        let (message, data) = match &alias {
            Some((shown, real)) => (
                message.map(|m| m.replace(real.as_str(), shown)),
                data.map(|d| swap(&d, real, shown)),
            ),
            None => (message, data),
        };
        let hold = if op.0 == "files-index-rebuild" {
            be.hold_rebuild.clone()
        } else if op.0 == "files-grep" {
            be.hold_grep.clone()
        } else if op.0 == "files-read-text" {
            be.hold_read_text
                .as_ref()
                .filter(|(p, _)| args["path"].as_str() == Some(p.as_str()))
                .map(|(_, g)| g.clone())
        } else {
            None
        };
        drop(be);
        let r = if ok {
            Ok(Body(filewin_contract::join_body(
                &serde_json::to_vec(&data.unwrap_or(serde_json::Value::Null)).unwrap_or_default(),
                back.as_deref(),
            )))
        } else {
            // 与宿主那一侧 `backend_route::layer_call_error` 拼的 body 同形。
            Err(CallError::Peer {
                why: PeerFault::Refused {
                    body: Body(
                        serde_json::to_vec(&serde_json::json!({ "code": code, "said": message }))
                            .unwrap_or_default(),
                    ),
                },
            })
        };
        Box::pin(async move {
            if let Some(g) = hold {
                g.notified().await;
            }
            r
        })
    }

    fn subscribe(
        &self,
        _origin: comms_inward::chan::wire::Origin,
        kind: comms_inward::chan::wire::Kind,
        _from: Option<comms_inward::chan::wire::Cursor>,
    ) -> futures::stream::BoxStream<'static, comms_inward::chan::wire::Item> {
        // `changed/plan` · `changed/files_dir`：用例经 `plan_push` / `dir_push` 推的每一格原样交出去（同 monitor 那一侧的扇出）。
        let (push, subs) = {
            let be = self.be.lock().unwrap();
            match kind.0.as_str() {
                crate::plan::PLAN_CHANGED_KIND => (be.plan_push.clone(), be.plan_subs.clone()),
                crate::source::DIR_CHANGED_KIND => (be.dir_push.clone(), be.dir_subs.clone()),
                _ => (None, be.plan_subs.clone()),
            }
        };
        if let Some(push) = push {
            let rx = push.subscribe();
            subs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return Box::pin(futures::stream::unfold(
                (rx, 0u64),
                |(mut rx, seq)| async move {
                    let cell = rx.recv().await.ok()?;
                    let item = comms_inward::chan::wire::Item::Frame {
                        seq: seq + 1,
                        body: comms_inward::chan::wire::Body(cell.into_bytes()),
                    };
                    Some((item, (rx, seq + 1)))
                },
            ));
        }
        Box::pin(futures::stream::iter([
            comms_inward::chan::wire::Item::Closed {
                by: comms_inward::chan::wire::By::Ours(comms_inward::chan::wire::OursFault::Misuse),
            },
        ]))
    }
}

/// 把一台合成后端挂到一个真通道口上，拨通，交回窗口要的那条线。**要在 tokio 运行时里调。**
pub async fn wire_up(origin: &str, be: FakeBackend) -> Wired {
    let log = be.log.clone();
    let menus: WireLog = Default::default();
    let lefts: Lefts = Default::default();
    let hosted = std::sync::Arc::new(Hosted {
        be: std::sync::Mutex::new(be),
        log: log.clone(),
        menus: menus.clone(),
        lefts: lefts.clone(),
    });
    let line = crate::find::testing::wire(hosted, 1 << 22);
    Wired {
        origin: origin.to_string(),
        log,
        menus,
        line,
        lefts,
    }
}

impl Wired {
    /// 线上出现过几条 `cmd == name` 的请求。
    pub fn count(&self, name: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["cmd"].as_str() == Some(name))
            .count()
    }

    /// 线上出现过的命令名，按顺序。
    pub fn cmds(&self) -> Vec<String> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter_map(|r| r["cmd"].as_str().map(|s| s.to_string()))
            .collect()
    }
}

// ═══════════════════════════════════════════════════════════════════
// 驱动窗口：打字 → 等答案 → 跑一帧 → 把文字读回来
// ═══════════════════════════════════════════════════════════════════

/// 此刻这份选中的那一份成品落定了没有（回来了 · 没问成 · 断开都算）。
fn product_settled(w: &mut crate::shell::FileWindow) -> bool {
    w.ask_menu(None);
    w.act_why(crate::select::Action::Open).is_ok()
}

/// 等此刻这份选中的菜单成品落定（键盘 · 菜单 · 命令栏照它判）。**同步用例里调**。
pub fn await_product(w: &mut crate::shell::FileWindow) {
    for _ in guard_core::wall::rounds() {
        if product_settled(w) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// 同 [`await_product`]，运行时里的用例调。
pub async fn await_product_async(w: &mut crate::shell::FileWindow) {
    for _ in guard_core::wall::rounds() {
        if product_settled(w) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
}

/// 这几行（窗口交出去的原行，[`crate::source::Listed::ls_row`]）连着、能做 ⇒ 本机后端那一份真函数答的菜单成品；`plan` ＝ 归的那一格的标题。
pub fn menu_for(
    picked: &[&crate::source::Listed],
    plan: Option<&str>,
) -> cmd_wire::files::DeskMenu {
    backend_files::menu::desk_menu(&cmd_wire::files::FilesMenuReq {
        picked: picked.iter().map(|r| r.ls_row()).collect(),
        here: Default::default(),
        plan: plan.map(str::to_string),
        modes: None,
    })
}

/// 右键菜单那几组里的项（只看是哪一项）。
pub fn menu_items(m: &cmd_wire::files::DeskMenu) -> Vec<Vec<crate::select::Item>> {
    m.groups
        .iter()
        .map(|g| g.iter().map(|e| e.item).collect())
        .collect()
}

/// 右键菜单上不灰的那几件，照菜单上的先后（对这几行能做什么）。
pub fn can_do(picked: &[&crate::source::Listed]) -> Vec<crate::select::Action> {
    menu_for(picked, None)
        .groups
        .into_iter()
        .flatten()
        .filter_map(|e| match e.item {
            crate::select::Item::Act(a) if e.why.is_none() => Some(a),
            _ => None,
        })
        .collect()
}

/// 没接通道的窗口（判据里直接建的那几百扇）照此刻的选中当场拿一份成品：本机后端那一份真函数答。
pub fn seed_menu(w: &mut crate::shell::FileWindow) {
    w.seed_menu(backend_files::menu::desk_menu);
}

/// 等成品落定再对选中那几项做那一件（判据要 `perform` 当场的回值）；没接通道 ⇒ 当场拿一份（[`seed_menu`]）。同步用例里调。
pub fn perform_now(w: &mut crate::shell::FileWindow, a: crate::select::Action) -> bool {
    if w.line.is_none() {
        seed_menu(w);
    } else {
        await_product(w);
    }
    w.perform(a, None)
}

/// 同 [`perform_now`]，运行时里的用例调。
pub async fn perform_now_async(w: &mut crate::shell::FileWindow, a: crate::select::Action) -> bool {
    if w.line.is_none() {
        seed_menu(w);
    } else {
        await_product_async(w).await;
    }
    w.perform(a, None)
}

/// 同步用例里一扇窗一个运行时（用例本身不进运行时）：窗口问本机后端要菜单成品、读写那几趟跑在它上面。
/// 一扇一个、不共用：别的用例那扇窗起的活（扣着不放的那几趟）占不到这一扇的线程。跟进程一起走（判据进程跑完就散）。
pub fn menu_rt() -> &'static tokio::runtime::Runtime {
    Box::leak(Box::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("判据的运行时"),
    ))
}

/// 给一扇没接通道的窗口接上一台只答本机后端那一问（菜单成品，照桌面那张表的真函数）的合成后端。**同步用例里调**
/// （运行时里调会在 `block_on` 上卡死）；没运行时的窗口借 [`menu_rt`] 新起的那一个。`label` 每条用例各一个。
pub fn wire_menu(w: &mut crate::shell::FileWindow, label: &str) -> Wired {
    wire_menu_with(w, label, FakeBackend::new(&[], Declared::default()))
}

/// 同 [`wire_menu`]，合成后端由用例给（拒菜单 · 改成品 · 扣住应答那几格）。
pub fn wire_menu_with(w: &mut crate::shell::FileWindow, label: &str, be: FakeBackend) -> Wired {
    let rt = menu_rt();
    let wired = rt.block_on(wire_up(label, be));
    // 合成后端不交能力事实（它答 `None`）⇒ 接线那一下不问（没运行时时接上 ⇒ 不起那一趟）：
    // 用例随后自己写那一格时，没有一份晚到的空答会把它盖掉。
    let rt = w.rt.take().unwrap_or_else(|| rt.handle().clone());
    w.attach_line(wired.line.clone());
    w.rt = Some(rt);
    wired
}

/// 一台不联网的窗口（远端那一侧，但**永不 `reload`**）。
///
/// 🔴 **每条用例一个自己的 label** —— 不是洁癖：入方向通道登记表是一张
/// **进程内全局**表（`local_origin_test_lock` 的头注逐字讲过两条用例互相
/// 看见对方通道那一形）⇒ 各用各的键就不用抢那把锁。
///
/// ⚠ 用 [`crate::shell::FileWindow::seeded`] 而不是 `new`：后者会
/// `reload()`，而远端那一支会去拨真 SFTP —— 本仓红线不许起真连接。
pub fn window_on(wired: &Wired, cwd: &str) -> crate::shell::FileWindow {
    let origin = wired.origin.as_str();
    let cfg = String::from(origin);
    let mut w = crate::shell::FileWindow::seeded(
        crate::source::Source::remote(cfg),
        cwd.to_string(),
        tokio::runtime::Handle::try_current().ok(),
        Vec::<crate::source::Row>::new(),
    );
    w.attach_line(wired.line.clone());
    w
}

/// 跑一帧**生产那个** [`crate::shell::FileWindow::frame_body`]，
/// 把这一帧真的交给文字排版的每一段文字读回来。
///
/// 量具本体（从 `FullOutput::shapes` 里抠 galley）复用
/// [`crate::copy::testing::text_in_frame`] —— 不抄第二份。
pub fn frame_text(
    ctx: &egui::Context,
    w: &mut crate::shell::FileWindow,
    events: Vec<egui::Event>,
) -> Vec<String> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(input, |ui| w.frame_body(ui));
    let painted = crate::copy::testing::text_in_frame(&out);
    out.drop_without_applying_deltas();
    painted.into_iter().map(|(t, _)| t).collect()
}

/// 在搜索框里打一段字（合成事件：先把焦点交给它，再送文字）。
///
/// ⚠ egui 的 `Event::Text` 只送给有焦点的控件 ⇒ 先给焦点（与 Ctrl+F 同一个口），下一帧才送字。
pub fn type_into_search(ctx: &egui::Context, w: &mut crate::shell::FileWindow, text: &str) {
    // 搜索框住工具条上那一格（`toolbar_ui`）：画一帧带框的，把焦点交给它（同 Ctrl+F 那一下），再送字。
    let _ = crate::chrome::testing::frame(ctx, w, Vec::new());
    ctx.memory_mut(|m| m.request_focus(egui::Id::new(crate::shell::SEARCH_BOX_ID)));
    let _ = crate::chrome::testing::frame(ctx, w, Vec::new());
    let _ = crate::chrome::testing::frame(ctx, w, vec![egui::Event::Text(text.to_string())]);
    // 🔴 **量具自检**：字真的落进那个框了吗。
    //    没落进去（框没拿到焦点 / 那一行被谁摘了）时，后面每一条断言都会以
    //    「搜出来是空的」的形式红 —— 而那与「搜索坏了」在输出上一模一样。
    //    ⇒ 在这里先分开。
    assert!(
        w.query().contains(text),
        "合成事件没落进搜索框（框里现在是 {:?}，该含 {text:?}）——\n\
         那一帧上这个框没拿到焦点，**下面每一条读数都不许用**。",
        w.query()
    );
}

/// 等那块板子落下**至少**一份新答案。**带上限，绝不挂死。**
///
/// 照 `inbound_client_tests::next_line` 那条纪律办：一条判据该干净地红，
/// 不该让 `cargo test` 悬在那儿（那在 CI 上表现为 job 超时，不是失败列表）。
pub async fn settle(board: &crate::find::SearchBoard, before: u64, who: &str) {
    for _ in guard_core::wall::rounds() {
        if board.rounds() > before {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("{who}：到兜底上限那块板子还是没有新答案（rounds 仍是 {before}）");
}

/// 合成后端的「摘要」：64 位小写十六进制、内容不同就不同（判据只要这两条；窗口把它当不透明令牌）。
/// 不是 SHA-256 —— 窗口从不自己算，算法对不对由后端那一侧的判据对拍 `sha2`。
pub fn fake_sha256(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    (0..4u8)
        .map(|salt| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (salt, text).hash(&mut h);
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// 窗口自己的那一台运行时（判据把窗口的 `rt` 换成它）。
///
/// 窗口往线上发东西只有一条路：`rt.spawn` 一个往返。挪到单独这一台上，它的活任务数就是
/// 「窗口此刻有几趟在路上」，闲下来恰好是 0（通道两头的任务都在判据自己那一台上，不算进来）。
///
/// 「这一下什么都没发」由此不靠歇：被测的那一下（`begin_edit` · `copy_to_other` · 松手那一帧 · `follow`）是同步的，
/// 它返回就是做完了。它要是起了一趟往返，那个任务此刻要么还活着（[`SideRt::in_flight`] 不是 0），
/// 要么已经走完（线上记录里有它）—— 两样都看。量之前先 [`SideRt::idle`]：之前起的往返（挂线时那一问、换目录那一趟）走完。
pub struct SideRt(Option<tokio::runtime::Runtime>);

impl SideRt {
    pub fn new() -> SideRt {
        SideRt(Some(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .expect("起不来窗口那一台运行时"),
        ))
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.0.as_ref().expect("还在").handle().clone()
    }

    /// 窗口此刻有几趟在路上。
    pub fn in_flight(&self) -> usize {
        self.0.as_ref().expect("还在").metrics().num_alive_tasks()
    }

    /// 等到窗口一趟都不在路上。按条件等，上限只防挂死。
    pub async fn idle(&self) {
        for _ in guard_core::wall::rounds() {
            if self.in_flight() == 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("到兜底上限，窗口还有 {} 趟在路上", self.in_flight());
    }
}

impl Drop for SideRt {
    fn drop(&mut self) {
        // 判据多半在异步段里收尾：那里不许阻塞着关一台运行时。
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

/// 收下每一问、一句都不答的那台（「回包未到」那一刻：请求在路上、窗口等着）。
struct Silent;

impl comms_inward::chan::router::Backends for Silent {
    fn call(
        &self,
        _origin: comms_inward::chan::wire::Origin,
        _op: comms_inward::chan::wire::Op,
        _payload: comms_inward::chan::wire::Body,
        _view: Option<serde_json::Value>,
        _left: std::time::Duration,
        _cancel: comms_inward::chan::wire::CancelToken,
    ) -> futures::future::BoxFuture<
        'static,
        Result<comms_inward::chan::wire::Body, comms_inward::chan::wire::CallError>,
    > {
        Box::pin(futures::future::pending())
    }

    fn subscribe(
        &self,
        _origin: comms_inward::chan::wire::Origin,
        _kind: comms_inward::chan::wire::Kind,
        _from: Option<comms_inward::chan::wire::Cursor>,
    ) -> futures::stream::BoxStream<'static, comms_inward::chan::wire::Item> {
        Box::pin(futures::stream::pending())
    }
}

/// 给窗口接上一条通着、但那台一问都不答的线（窗口跑在 `side` 那台运行时上）：点了表头 · 重问都停在「回包未到」。
pub fn hold_silent(w: &mut crate::shell::FileWindow, side: &SideRt) {
    let _in = side.handle().enter();
    w.rt = Some(side.handle());
    w.attach_line(wire(std::sync::Arc::new(Silent), 1 << 22));
}

/// 判据用的一条通道：一对内存管子，一头交给路由器（挂合成句柄），另一头起窗口手里那个客户端。
/// 生产里那一对管子是窗口进程自己的 stdin / stdout（monitor 在另一头，壳里 `chan/host.rs::serve_window`）；路由器与客户端只认读写半边。
pub fn wire(
    backends: std::sync::Arc<dyn comms_inward::chan::router::Backends>,
    frame: usize,
) -> comms_inward::chan::client::Client {
    use comms_inward::chan::router;
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    let (rd, wr) = tokio::io::split(theirs);
    tokio::spawn(async move {
        let _ = router::serve(rd, wr, router::Terms { frame }, backends).await;
    });
    let (rd, wr) = tokio::io::split(ours);
    comms_inward::chan::client::Client::over(rd, wr, frame)
}

/// 合成后端那一行（照后端：全成 ⇒ `beFiles.batch.done`）。
fn said_done(verb: &str, n: usize) -> String {
    let v = copy_core::copy_text(verb, &[]);
    copy_core::copy_text(
        "beFiles.batch.done",
        &[("action", &v), ("n", &n.to_string())],
    )
}

/// 合成后端给一行的种类 · 「类型」那一列 · 三道门：一张手写的小表 ＋ 后端那几个上限的值（窗口不认这几个数，
/// 合成后端替真后端答；真后端怎么判由后端自己的判据钉）。
pub fn fake_gates(
    name: &str,
    is_dir: bool,
    size: u64,
) -> (
    cmd_wire::files::FileClass,
    String,
    Option<cmd_wire::files::Gates>,
) {
    use cmd_wire::files::{FileClass as C, Gate, Gates, PreviewGate, TextPreview};
    use copy_core::{copy_text, size_text};
    const PREVIEW: u64 = 64 * 1024;
    const IMAGE: u64 = 4 * 1024 * 1024;
    const VIEW: u64 = 32 * 1024 * 1024;
    const EDIT: u64 = 8 * 1024 * 1024;
    if is_dir {
        return (C::Folder, copy_text("gridMonitor.fact.dir", &[]), None);
    }
    let ext = name
        .rsplit_once('.')
        .filter(|(a, _)| !a.is_empty())
        .map(|(_, e)| e.to_ascii_lowercase());
    let e = ext.as_deref().unwrap_or("");
    let class = match e {
        "txt" | "md" | "log" | "conf" | "csv" => C::Text,
        "rs" | "ts" | "js" | "py" | "json" | "toml" | "yaml" | "sh" | "html" => C::Code,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "heic" | "tiff" => C::Image,
        "zip" | "tar" | "gz" | "tgz" | "xz" | "rar" => C::Archive,
        "pdf" => C::Pdf,
        _ => C::Other,
    };
    let decodable = matches!(e, "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp");
    let preview = if decodable && size > VIEW {
        PreviewGate::No(copy_text(
            "beFilesOpen.view.tooBig",
            &[("size", &size_text(size)), ("limit", &size_text(VIEW))],
        ))
    } else if decodable && size > IMAGE {
        PreviewGate::No(copy_text(
            "beFilesOpen.preview.imageTooBig",
            &[("size", &size_text(size)), ("limit", &size_text(IMAGE))],
        ))
    } else if decodable {
        PreviewGate::Image(IMAGE)
    } else if class == C::Image && e != "svg" {
        PreviewGate::No(copy_text("beFilesOpen.preview.imageKind", &[]))
    } else if matches!(class, C::Archive | C::Pdf) {
        PreviewGate::No(copy_text("beFilesOpen.preview.binaryKind", &[]))
    } else if size > PREVIEW {
        PreviewGate::No(copy_text(
            "beFilesOpen.preview.tooBig",
            &[("size", &size_text(size)), ("limit", &size_text(PREVIEW))],
        ))
    } else {
        PreviewGate::Text(TextPreview {
            cap: PREVIEW,
            lang: (class == C::Code || e == "md" || e == "svg").then(|| e.to_string()),
        })
    };
    let view = decodable.then(|| {
        if size > VIEW {
            Gate::No(copy_text(
                "beFilesOpen.view.tooBig",
                &[("size", &size_text(size)), ("limit", &size_text(VIEW))],
            ))
        } else {
            Gate::Cap(VIEW)
        }
    });
    let edit = if size > EDIT {
        Gate::No(copy_text(
            "beFilesOpen.edit.tooBig",
            &[
                ("size", &size_text(size)),
                ("bytes", &size.to_string()),
                ("limit", &size_text(EDIT)),
                ("over", &(size - EDIT).to_string()),
            ],
        ))
    } else {
        Gate::Cap(EDIT)
    };
    let label = |c: C| match c {
        C::Folder => copy_text("gridMonitor.fact.dir", &[]),
        C::Text => copy_text("beFilesKind.label.text", &[]),
        C::Code => copy_text("beFilesKind.label.code", &[]),
        C::Image => copy_text("beFilesKind.label.image", &[]),
        C::Archive => copy_text("beFilesKind.label.archive", &[]),
        C::Pdf => copy_text("beFilesKind.label.pdf", &[]),
        C::Link => copy_text("beFilesKind.label.link", &[]),
        C::Other => copy_text("mobDrawer.item.files", &[]),
    };
    let type_text = match (class, ext.as_deref()) {
        (C::Pdf, _) | (_, None) => label(class),
        (_, Some(x)) => copy_text(
            "beFilesKind.type.withExt",
            &[("kind", &label(class)), ("ext", &x.to_uppercase())],
        ),
    };
    (
        class,
        type_text,
        Some(Gates {
            preview,
            view,
            edit,
        }),
    )
}

/// 一行补上合成后端给的种类 · 那一列的字 · 门（夹具那几行照真列表那样带着它们）。
pub fn gated(mut l: crate::source::Listed) -> crate::source::Listed {
    let (class, type_text, gates) = fake_gates(&l.row.name, l.opens_as_dir(), l.row.size);
    l.class = class;
    l.type_text = type_text;
    l.gates = gates;
    l.size_text = Some(copy_core::size_text(l.row.size));
    l
}

/// 同 [`gated`]，有损名的行再照真行那样带着名字的原始字节（`files-ls` 回包里的行恒带；显示串里每个 U+FFFD 原是一个 0xFF）。
pub fn gated_raw(l: crate::source::Listed) -> crate::source::Listed {
    let mut l = gated(l);
    if l.row.lossy_name && l.raw_name.is_none() {
        l.raw_name = Some(lossy_bytes(&l.row.name));
    }
    l
}

/// 有损显示串 → 一份会显示成它的原始字节（每个 U+FFFD 换成一个 0xFF，别的字照 UTF-8）。
pub fn lossy_bytes(shown: &str) -> Vec<u8> {
    let mut b = Vec::with_capacity(shown.len());
    for c in shown.chars() {
        if c == '\u{FFFD}' {
            b.push(0xFF);
        } else {
            let mut buf = [0u8; 4];
            b.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    b
}

/// 不带记号那一问的回包（整份）：键 ＝ 末段名的 [`cmd_wire::files::WirePath::key`]，先后照给的（合成后端不记备忘：恒答整份）。
/// 同 [`ls_whole`]，只是交的是整份里的一窗：头上的总数照整份（`total`）。
pub fn ls_window(
    total: u32,
    entries: Vec<cmd_wire::files::LsEntry>,
    info: cmd_wire::files::LsHead,
) -> cmd_wire::files::LsReply {
    let mut p = ls_whole(entries, info);
    if let Some(h) = p.head.as_mut() {
        h.total = total;
    }
    p
}

pub fn ls_whole(
    entries: Vec<cmd_wire::files::LsEntry>,
    info: cmd_wire::files::LsHead,
) -> cmd_wire::files::LsReply {
    let order: Vec<String> = entries.iter().map(|e| e.name.key()).collect();
    cmd_wire::sync::Patch {
        held: cmd_wire::sync::Held("h1".to_string()),
        whole: true,
        same: false,
        head: Some(cmd_wire::sync::Head {
            total: order.len() as u32,
            info,
        }),
        up: order.iter().cloned().zip(entries).collect(),
        order: Some(order),
        seen: None,
    }
}

/// 合成的几行 ⇒ 一份整份的回包（头由调用方给：截断 · 一共几项 · 读不出几项）。
pub fn reply_of_rows(
    rows: &[crate::source::Row],
    info: cmd_wire::files::LsHead,
) -> cmd_wire::files::LsReply {
    let entries = rows
        .iter()
        .map(|r| cmd_wire::files::LsEntry {
            path: cmd_wire::files::WirePath::from(r.path.as_str()),
            shown: cmd_wire::files::WirePath::from(r.path.as_str()),
            name: cmd_wire::files::WirePath::from(r.name.as_str()),
            kind: if r.is_dir {
                cmd_wire::files::FileKind::Dir
            } else {
                cmd_wire::files::FileKind::File
            },
            size: Some(r.size),
            size_text: None,
            mtime_secs: None,
            mtime_text: None,
            mtime_full: None,
            link_dir: None,
            link_to: None,
            class: fake_gates(&r.name, r.is_dir, r.size).0,
            type_text: fake_gates(&r.name, r.is_dir, r.size).1,
            gates: fake_gates(&r.name, r.is_dir, r.size).2,
            hidden: r.name.starts_with('.'),
        })
        .collect();
    ls_whole(entries, info)
}

/// 什么都没截、都读得出的那一个头（`total` ＝ 几行）。
pub fn plain_head(n: usize) -> cmd_wire::files::LsHead {
    cmd_wire::files::LsHead {
        shown: cmd_wire::files::WirePath::default(),
        up: None,
        crumbs: Vec::new(),
        truncated: false,
        total: n as u64,
        unreadable: 0,
        at_home: false,
        by: cmd_wire::files::LsSortBy::Name,
        descending: false,
        next: None,
        exact: None,
    }
}

/// 合成的几行 ⇒ 手上那一份（整份、没有真的记号）：开窗种子那几条判据用。
pub fn shown_of(rows: &[crate::source::Row]) -> crate::source::Shown {
    let mut h = crate::source::Shown::default();
    h.apply(reply_of_rows(rows, plain_head(rows.len())));
    h
}
