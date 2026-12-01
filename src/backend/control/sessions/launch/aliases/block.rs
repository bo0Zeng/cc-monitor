//! PowerShell profile 路径解析 + 块插入/卸载 + 命令名冲突检测。
//!
//! 从 monitor `profile_installer.rs` 搬来**别名块那一半**：规划 · 围栏 · 装 / 卸
//! 今天在那台机器的后端里算、经它自己的文件管理面写（[`super`]）。用户级 PATH 那一格是另一条命令（`control/sessions/launch/ccm/user_path.rs`）。
//!
//! ## 块标记
//!
//! cc-monitor 写入 profile 用明显的块边界，可被工具识别、原子替换、整块卸载：
//!
//! ```text
//! # === cc-monitor BEGIN v1 ===
//! ... cc function 内容 ...
//! # === cc-monitor END ===
//! ```
//!
//! 重装时找到 BEGIN/END 范围整块替换；卸载时整块删除。用户在块外的任何内容不动。
//!
//! ## 两种方言，一份实现
//!
//! 装进 POSIX rc 与 PowerShell `$PROFILE` 的内容各来自一份模板（`ccm-aliases.sh` · `cc.ps1.tpl`）：模板只写形状，
//! 家里的路径 · 握手目录 · 起始时刻那一句 · 围栏由这里从唯一的那一处填（[`CCM_WRAPPER_SNIPPET`] · [`render_cc_code`]）。
//! 合块与剥块走同一份实现（[`merge_profile_block`] / [`strip_profile_block`]），围栏各一对标记。
//! 块外的内容一个字节都不动：围栏之外的行边界只有用户知道。
//!
//! 方言不是「猜路径」：路径由界面上的人选；`dialect.rs::Shell::of_target` 答的是选定之后往里写哪种语言。

use copy_core::copy_text;
use serde::Serialize;
use std::path::Path;

use crate::common::door::{self, Door};
use crate::common::said::Said;
use crate::platform::shell::dialect::{self, Shell};

/// ⚠ 是 `pub(crate)`：`fenced_block::FENCE_SHAPES` 那张账要**指**这一对，
/// 而不是抄一份字面量过去（抄一份就是第二个住址）。
pub(crate) const BEGIN_MARKER: &str = "# === cc-monitor BEGIN";
pub(crate) const END_MARKER: &str = "# === cc-monitor END";

/// PowerShell 别名块的模板源码（`__ccm_bind` · 窗口标签 ＋ `ssh` · 接上别名文件那一行）；围栏不在里面（[`render_cc_code`] 包）。
const CC_TEMPLATE: &str = include_str!("../../../../../shared/cc.ps1.tpl");

/// PowerShell 别名块的版本串（写进块头那一行，唯一住址；同 [`POSIX_BLOCK_VERSION`]）。
pub(crate) const PS_BLOCK_VERSION: &str = "v9";

/// 启动文件里、我们的围栏之外，自己定义了一个与清单里某条同名的函数（会和那条别名打架：后定义的赢）。
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "AliasNameClash",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameClash {
    pub name: String,
    /// 1 起的行号。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub line: usize,
    /// 新开的终端里敲这个名字，起的是哪一个（[`Wins`]）。
    pub wins: Wins,
}

/// 同名的两条里谁生效：后定义的算数。
///
/// 只在同一份文件里比：别名块（它接上别名文件）与你那一行都在这份里 ⇒ 比行号；
/// 这份里没有别名块、哪一份候选里也没有 ⇒ 别名清单根本没接上，生效的是你写的；
/// 别名块在另一份文件里 ⇒ 两份谁先读说不清（[`Wins::Unclear`]）。
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "AliasWins",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wins {
    /// 你写的那一条。
    Yours,
    /// 清单里那一条。
    List,
    /// 说不清。
    Unclear,
}

/// 一份启动文件（rc / `$PROFILE`）里**别名块**的现状。
///
/// 别名块与别名文件那一行 source 装进的是**同一批**启动文件 ⇒ 候选只有一份来历：
/// `account_aliases::StartupFile` 每份候选都带着这一格，
/// 由 [`block_state`] 在读回口那一次扫描里一起算出来。
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "AliasBlockState",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockState {
    /// 这份文件里有没有 cc-monitor 的别名块（**悬空的 BEGIN 也算在**，见 `block_presence`）。
    pub present: bool,
    /// 块外自己定义的、与清单里某条同名的函数（只提醒，不替人改）。
    pub conflicting_functions: Vec<NameClash>,
}

/// **只读、纯函数**：一份启动文件的正文（盘上原样，BOM 在这里剥）→ 别名块的现状。
/// 方言按**这份文件自己**的扩展名定（`Shell::of_target`），不按调用方在问哪种 shell。`names` 是清单里那几条的名字。
pub(crate) fn block_state(path: &Path, raw: &str, names: &[String]) -> BlockState {
    let flavor = Shell::of_target(path);
    let content = strip_bom(raw);
    BlockState {
        present: block_presence(flavor, content),
        conflicting_functions: find_conflicting_functions(flavor, content, names)
            .into_iter()
            .map(|mut c| {
                c.wins = wins_in_file(flavor, content, c.line);
                c
            })
            .collect(),
    }
}

/// **纯**：别名块渲染成代码 —— 「往一份空文件里装一次，那份文件会变成什么」（BOM 那一层除外）。
///
/// 两种方言都答，而且答的是**装那一跳调的同一个** [`plan_install`] —— 「预览的就是写的那一份」
/// 由同一个函数保证，不是两份拼法对拍。
pub fn render_block(shell: Shell, home: &str) -> Result<String, String> {
    let what = copy_text("rsFilewinWorkspace.label.preview", &[]);
    plan_install(shell, "", &what, home)
}

// 一份启动文件的扫描结果是 `account_aliases::StartupFile` ＋ 上面的 [`BlockState`]；候选只有一份来历
// （`shell_dialect::ShellDialect::startup_files`），不给候选贴「哪一份是 PS 5.1 的」这类标签（没有消费者）。

// ═══════════════════════════════════════════════════════════════════════════
// 本机 POSIX 那一半 —— **装**（借远端那一份）与**查**（够得着裸行）
// ═══════════════════════════════════════════════════════════════════════════

// 一份 profile 的**方言**：这份文件里该放哪种语言的内容、认哪一对围栏。
//
// 它就是 `shell_dialect::Shell` —— 别名文件、别名块、source 那一行问的是**同一个问题**，
// 不许有两个枚举各答一半。`Shell::of_target` 按**文件扩展名**判，不按 `cfg!(windows)`。
//
// 🔴 **它不猜路径。** 路径始终由界面上的人选（`account_aliases` 的 `§0e` 那条理由
// 原样适用：`.bashrc` / `.zshrc` / fish 的 `config.fish` 写法不同，替人选一份是最坏的
// 那条路）。它回答的是**人选定之后**的那个问题：往这份文件里写哪种语言。

/// 纯函数：**装**完之后这份文件该长什么样。落盘那一跳在 [`install_to_profile`]。
///
/// 🔴 **`Posix` 那一臂是正题**：它一个字节的 snippet 都不生成、
/// 也没有第二套 merge —— 内容是 [`CCM_WRAPPER_SNIPPET`]（模板 `src/shared/ccm-aliases.sh`
/// 编译期填好的那一份），合块是 [`merge_profile_block`]，围栏是 [`CCM_PROFILE_BEGIN`] / `_END`。
/// ⇒ 本机与远端装进 rc 的**是同一份东西**，而不是同一件事的又一个形状。
///
/// 两种方言的块都只管接入：POSIX 让 `ccm` 进 PATH ＋ 接上别名文件；PowerShell 是 `__ccm_bind` ＋ 窗口标签 ＋ 接上别名文件
/// （`cc` / `cct` / `cca` 都在清单里，块里不再带别名函数）。
pub(crate) fn plan_install(
    flavor: Shell,
    existing: &str,
    what: &str,
    home: &str,
) -> Result<String, String> {
    match flavor {
        Shell::PowerShell => {
            // 数据目录解不出（`CCM_DATA_DIR` 给了但不是绝对路径 / 找不到家目录）⇒ 拒，不往 `$PROFILE` 里写一个猜的路径。
            // 这台后端按同一份规则推（`platform::paths::data_home_from`，常驻后端 hello 回显的那一对也是它推的）：
            //   `$PROFILE` 在这台上，`__ccm_bind` 找的也是这台上 monitor 的那个目录。
            let dir = monitor_data_dir(home)
                .ok_or_else(|| copy_text("rsProfileInstaller.ps.noDataDir", &[]))?;
            let code = render_cc_code(&dir);
            replace_or_append_block(existing, &code, what)
        }
        Shell::Posix => merge_profile_block(existing, CCM_WRAPPER_SNIPPET, what),
    }
}

/// 这台机器上 monitor 的数据目录（`CCM_DATA_DIR` 优先，其次按交进来的 `home` 推；推法只在 `platform::paths::data_home_from`）。
fn monitor_data_dir(home: &str) -> Option<std::path::PathBuf> {
    crate::platform::paths::data_home_from(&|k| match k {
        relay_route_core::DATA_DIR_ENV => std::env::var(k).ok(),
        _ => Some(home.to_string()),
    })
}

/// 纯函数：**卸**完之后这份文件该长什么样。同 [`plan_install`]，POSIX 那一臂借远端那一份。
pub(crate) fn plan_uninstall(flavor: Shell, existing: &str, what: &str) -> Result<String, String> {
    match flavor {
        Shell::PowerShell => strip_block(existing, what),
        Shell::Posix => strip_profile_block(existing, what),
    }
}

/// 这份文件里**有没有** cc-monitor 的块。
///
/// 两种方言认的是**两对不同的围栏**，一对都不许混：混了就是「装一个把另一个整块替换掉」
/// （`account_aliases` 那对刻意不同前缀，理由同源）。
/// 两种方言同一口径：只看有没有一行以 BEGIN 打头（**悬空的 BEGIN 也算在**——否则界面会说「未安装」
/// 且藏起卸载按钮，而点安装却报行号，那正是 T04 审计③ 治过的那一形）。
fn block_presence(flavor: Shell, content: &str) -> bool {
    match flavor {
        Shell::PowerShell => has_block(content, BEGIN_MARKER),
        Shell::Posix => has_block(content, CCM_PROFILE_BEGIN),
    }
}

/// 这一行是不是 cc-monitor 自己的围栏标记（每一对都认）。
///
/// 认的是共同前缀 `# === cc-monitor`（[`BEGIN_MARKER`] 与 `CCM_PROFILE_BEGIN` 两对都是它）：
/// 这一格问的是「这一行是不是我们的边界」，那个答案对每一对是同一个。
fn fence_marker(line: &str) -> Option<bool> {
    let l = line.trim_start();
    if !l.starts_with("# === cc-monitor") {
        return None;
    }
    if l.contains("BEGIN") {
        Some(true)
    } else if l.contains("END") {
        Some(false)
    } else {
        None
    }
}

/// **路径围栏：profile 只能落在用户 home 之内**〔audit-0805 08-08，Phase G 第 86 件〕。
///
/// # 为什么需要它
///
/// 那三条命令（`aliases_block_install` / `aliases_block_remove` ＋ `aliases_read` 的「其它文件」）收的是
/// **webview 给的字符串**（前端那一格是用户可输入的文本框）。不过围栏就**原样** `PathBuf::from` 交给安装器的话：装往那里写、
/// 文件不存在还会创建；卸会重写它；扫是任意路径的存在性探针。
/// 本机远端同一道围栏。
///
/// # 为什么是「home 之内」而不是「home 下的裸文件名」
///
/// `$PROFILE` 的候选（`shell_dialect.rs` 的 PowerShell 那一臂）本来就是 `~/Documents/WindowsPowerShell/…ps1` 这种**子目录**里的路径，
/// 而「其它文件」是产品特性（用户可以指 `~/.config/fish/config.fish`）。
/// ⇒ 围栏只挡「跑出 home」这一类，**不缩小功能**。
///
/// # 拆成两层：**词法**（本函数，两侧都过）＋ **符号链接**（[`fence_on`]，只对本机）
///
/// 词法四条：① `~` / `~/x` 先展开（用户会手打这种）；② 必须是绝对路径；
/// ③ 不许含 `..`（不做「消解后再看」——直接拒绝更简单也更难绕）；④ 前缀必须是 home。
/// 全是**字符串**上的判断（与 `user_files::rel_under` 同一种算法）：`home` 是**那台机器**的后端答的
/// （`files-home`），而那台可能不是 monitor 这台 —— `std::path::Path::is_absolute` 在 Windows 上把 `/home/user/.bashrc`
/// 判成相对（没有盘符），`Path::join` 又用本机分隔符。
pub(crate) fn fence_lexical(home: &str, raw: &str) -> Result<String, String> {
    let expanded =
        crate::platform::paths::expand_tilde_text(raw, Some(std::path::Path::new(home)))?;
    let b = expanded.as_bytes();
    let absolute = expanded.starts_with('/')
        || expanded.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'));
    if !absolute {
        return Err(copy_text(
            "rsProfileInstaller.fence.notAbsolute",
            &[("path", &format!("{:?}", raw))],
        ));
    }
    if expanded.split(['/', '\\']).any(|seg| seg == "..") {
        return Err(copy_text(
            "rsProfileInstaller.fence.dotdot",
            &[("path", &format!("{:?}", raw))],
        ));
    }
    let norm = |s: &str| s.replace('\\', "/");
    let h = norm(home);
    let h = h.trim_end_matches('/');
    let a = norm(&expanded);
    let inside = !h.is_empty() && (a == h || a.starts_with(&format!("{h}/")));
    if !inside {
        return Err(copy_text(
            "rsProfileInstaller.fence.outsideHome",
            &[
                ("path", &format!("{:?}", raw)),
                ("home", &format!("{:?}", home)),
            ],
        ));
    }
    Ok(expanded)
}

/// 同一道围栏：词法（[`fence_lexical`]）＋ **符号链接逃逸**那一步。
///
/// 符号链接那一步：父目录已存在时用它的真身再查一次前缀 —— 挡掉 `~/link -> /etc` 这种逃逸（`install` 会跟着链接写过去）。
/// 围栏住那台机器的后端 ⇒ `canonicalize` 量的就是**那台自己的盘**，本机远端同一道。
/// 写口 `files::write::walk_in_root` 那一道另外也在。
pub(crate) fn fence(home: &str, raw: &str) -> Result<String, String> {
    let expanded = fence_lexical(home, raw)?;
    let (at, home_p) = (Path::new(&expanded), Path::new(home));
    if let Some(parent) = at.parent() {
        if let (Ok(real_parent), Ok(real_home)) = (parent.canonicalize(), home_p.canonicalize()) {
            if !real_parent.starts_with(&real_home) {
                return Err(copy_text(
                    "rsProfileInstaller.fence.symlinkEscape",
                    &[
                        ("path", &format!("{:?}", raw)),
                        ("realParent", &format!("{:?}", real_parent)),
                    ],
                ));
            }
        }
    }
    Ok(expanded)
}

// ═══════════════════════════════════════════════════════════════════════════
// 🔴 真机现打逮到的**第二条缺陷**：BOM-less UTF-8 ＋ PS 5.1 ＝ 吞掉一行
// ═══════════════════════════════════════════════════════════════════════════
//
// ## 它是怎么被逮到的（不是推理出来的，是先修不动才回头查的）
//
// 先把 PATH 那一段加进块里，在 win11 真机上装好、开一个新 PowerShell ——
// **`ccm` 照旧找不到**。回头查：`$ccmBinDir` 是空的，而 `$env:PATH` 前面多了一个 `;`
// ⇒ 赋值那一行**根本没执行**，而 `if` 那一行执行了。
//
// 用 PowerShell 自己的 `Get-Content` 读回来（win11 真机逐字）：
//
// ```text
// line 88 : # cc-monitor锛氳 `ccm` 鍦ㄨ繖涓?PowerShell …銆擪-R132銆曘€?$ccmBinDir = Join-Path …
// ```
//
// **注释行与它下面那一行被并成了一行** ⇒ 赋值落进了注释里。
//
// ## 机制
//
// 落盘在后端 `Door::put`：原样写字节、不加 BOM，写出来的是**不带 BOM 的 UTF-8**。
// 而 **Windows PowerShell 5.1 把不带 BOM 的 `.ps1` 按系统 ANSI 代码页解**
// （这台机器上是 GBK）。一个 UTF-8 的 CJK 字符被当成 GBK 解，末尾会剩下一个
// **落单的前导字节**，它把紧随其后的换行吃掉 ⇒ 下一行被并进注释。
//
// ## 🔴 它**不是这段代码引入的** —— 发出去的 `v3.8.0` 上就有，而且更重
//
// 同一趟真机现打模板本身（`src/shared/cc.ps1.tpl`，逐字读数同住那份 evidence）：
// PowerShell 的分析器在 `__ccm_bind` 里看到的 `$ccmDir` / `$deadline` / `$oldTitle`
// **各少一处赋值** —— 它们的赋值行都紧跟在一行 CJK 注释后面，全被吞了。
// ⇒ 在 CJK 代码页的 Windows 上，**「终端集成」那套窗口绑定一直是坏的**，
// 而它坏得很安静（`parse-errors=0`，没有任何报错）。
//
// ⚠ **分母**：我量的是**一台**机器（win11 VM，系统代码页 GBK）。
// 「所有 CJK locale 都这样」我没量，别那么写；英文 locale（代码页 1252）上
// 这条机制不成立 —— 那也正是它一直没被发现的原因。
//
// ## 修法：**只给 PowerShell 那一支加 BOM**
//
// BOM 是 Microsoft 自己对 PS 5.1 脚本的建议编码，PS 5.1 / PS 7 / Notepad / VSCode
// 都认。⚠ **不能加在落盘那一层** —— 那一层还有别的用户（项目 `.mcp.json`、别名那份 shell 脚本；
// 今天那一层是后端的 `Door::put`，照样是这几家共用），给 JSON 和 `.sh` 加 BOM 是往别人身上引入同族的病。
// ⇒ 分岔点放在**方言**这一层（[`encode_for_disk`] / [`strip_bom`]），与
// 「写什么」那一处分岔（[`plan_install`]）同一条线。

/// 读进来的那一份：把 BOM 剥掉再交给任何**判内容**的东西。
///
/// 🔴 不剥会坏两件事：① `has_block` 按 `starts_with(BEGIN_MARKER)` 认围栏，
/// 而 `\u{feff}# === cc-monitor BEGIN` 前缀对不上 ⇒ 界面说「未安装」、藏起卸载按钮，
/// 点安装却报行号（那正是 T04 审计③ 治过的那一形）；② BOM 会被当成用户内容
/// 原样写回文件中间。（这里**两种方言都剥**：它是「读」这一侧，宽进。）
fn strip_bom(s: &str) -> &str {
    dialect::strip_bom(s)
}

/// 落盘的那一份：PowerShell 方言加 BOM，POSIX rc **一个字节都不加**（实现住方言那一格）。
fn encode_for_disk(flavor: Shell, content: &str) -> String {
    flavor.dialect().encode_for_disk(content)
}

/// PowerShell 别名块的代码：`__ccm_bind`（勾了自动打开就先把 cc-monitor 开起来）· 窗口标签 ＋ 带标签的那层 `ssh` ·
/// 接上别名文件那一行（`src/shared/cc.ps1.tpl`）。
///
/// 切到终端不靠这一块：cc-monitor 点 ↗ 那一刻按终端的控制台认窗口（v9 起块里没有握手、没有后台）。`cc` 进了清单（清单渲染出来的
/// PowerShell 别名带一行有守卫的 `__ccm_bind` 调用）；没有 tmux 的目标没有 `cct` / `cca`。
/// 用户级 PATH 那件事是另一格（用户点一下，`ccm-user-path`）。
///
/// `monitor_data_dir` 填进模板那一格 `{{MONITOR_DATA_DIR}}`（`__ccm_bind` 找 `auto-launch.json` 的那个目录），按 PowerShell
/// 单引号字面量写。它只有一个出口 —— `paths::resolve_monitor_data_dir`（跟 `CCM_DATA_DIR`），由 [`plan_install`] 取了交进来。
/// 另两格：别名文件（`relay_route_core::PS_ALIASES_REL`，换成反斜杠）· 起始时刻那一句（`powershell::SELF_START`）。
/// 填好再包一对围栏（[`BEGIN_MARKER`] ＋ [`PS_BLOCK_VERSION`] · [`END_MARKER`]），与 POSIX 那一块同一形。
pub(crate) fn render_cc_code(monitor_data_dir: &Path) -> String {
    let code = CC_TEMPLATE
        .replace(
            "{{MONITOR_DATA_DIR}}",
            &dialect::ps_literal(&monitor_data_dir.to_string_lossy()),
        )
        .replace(
            "{{ALIASES}}",
            &relay_route_core::PS_ALIASES_REL.replace('/', "\\"),
        )
        .replace(
            "{{SELF_START}}",
            crate::platform::shell::powershell::SELF_START,
        );
    format!("{BEGIN_MARKER} {PS_BLOCK_VERSION} ===\n{code}{END_MARKER} ===\n")
}

/// idempotent 安装：把别名块写到 profile / rc，已有块则原地替换。用户在 BEGIN/END 块外的内容完全不动。
///
/// v1.7.10 那四道安全加固（先备份 · 真原子替换 · 写后回读 · 盘上有字节却读到空就中止）
/// **住后端**（`Door::put` ／ `Door::peek`，本机与远端同一份规则）——
/// 本进程不再落盘。本函数只答方言那一半：[`plan_install`] ＋ [`encode_for_disk`]，读写经 `door`。
/// ⚠ 内容与盘上逐字相同时**一个字节都不写**。
pub(crate) fn install_to_profile(d: &dyn Door, path: &Path) -> Result<(), Said> {
    let flavor = Shell::of_target(path);
    let what = path.display().to_string();
    let home = door::home(d)?;
    let rel = door::rel_under(&home, &what)?;
    door::edit(d, &home, &rel, true, true, |raw| {
        // BOM 剥在**最靠近读的那一跳**；落盘那一份按方言再编码回去 ——
        // 读回比对比的是落盘那一份（比计划出来的那一份会恒差三个字节，当场回滚）。
        let existing = strip_bom(raw.unwrap_or(""));
        let updated = plan_install(flavor, existing, &what, &home)?;
        Ok(Some(encode_for_disk(flavor, &updated)))
    })
    .map(|_| ())
}

/// 卸载：整块删除 BEGIN/END 之间的内容（含 marker 行）。块外内容不动。
/// 文件不存在 ⇒ 什么都不做。读写经 `door`，规则同 [`install_to_profile`]（住后端）。
pub(crate) fn uninstall_from_profile(d: &dyn Door, path: &Path) -> Result<(), Said> {
    let flavor = Shell::of_target(path);
    let what = path.display().to_string();
    let home = door::home(d)?;
    let rel = door::rel_under(&home, &what)?;
    door::edit(d, &home, &rel, true, false, |raw| {
        let Some(raw) = raw else { return Ok(None) };
        let stripped = plan_uninstall(flavor, strip_bom(raw), &what)?;
        Ok(Some(encode_for_disk(flavor, &stripped)))
    })
    .map(|_| ())
}

// === 内部 helpers ===

/// 有没有一行以 `marker` 打头（cc-monitor 块的 BEGIN 那一行）。
fn has_block(content: &str, marker: &str) -> bool {
    // T04 审计③：与 `find_pair` 同口径（`trim_start`）。不加的话缩进的悬空 BEGIN 会让
    // `has_ccm_block=false` → UI 说"未安装"**且隐藏卸载按钮**，而点安装却 Err 报行号。
    content
        .lines()
        .any(|line| line.trim_start().starts_with(marker))
}

/// 同一份文件里谁生效：这份里有别名块 ⇒ 你那一行在块后面就是你写的、在前面就是清单；没有别名块 ⇒ 先记「说不清」，
/// 读回口看完全部候选再定（[`settle_wins`]）。
fn wins_in_file(flavor: Shell, content: &str, line: usize) -> Wins {
    let marker = match flavor {
        Shell::PowerShell => BEGIN_MARKER,
        Shell::Posix => CCM_PROFILE_BEGIN,
    };
    match content
        .lines()
        .position(|l| l.trim_start().starts_with(marker))
    {
        Some(begin) if line > begin + 1 => Wins::Yours,
        Some(_) => Wins::List,
        None => Wins::Unclear,
    }
}

/// 全部候选看完之后定那几条「说不清」：哪一份里都没有别名块、也没有一份接上别名文件 ⇒ 清单没接上，生效的是你写的；
/// 别名块在另一份里 ⇒ 仍是说不清（两份谁先读，这里不猜）。
pub(crate) fn settle_wins<'a>(
    blocks: impl Iterator<Item = &'a mut BlockState>,
    list_loaded_somewhere: bool,
) {
    if list_loaded_somewhere {
        return;
    }
    for b in blocks {
        for c in b.conflicting_functions.iter_mut() {
            if c.wins == Wins::Unclear {
                c.wins = Wins::Yours;
            }
        }
    }
}

/// 扫描 profile：我们的围栏之外、自己定义了与 `names`（清单里那几条）同名的函数 ⇒ 名字 ＋ 行号（同名按方言认，PowerShell 不分大小写）。
/// 谁生效（`wins`）由调用方按块的位置补（这里先记「说不清」）。
fn find_conflicting_functions(flavor: Shell, content: &str, names: &[String]) -> Vec<NameClash> {
    let dia = flavor.dialect();
    let mut inside_ccm_block = false;
    let mut hits = Vec::new();
    for (i, line) in content.lines().enumerate() {
        // 每一对围栏都认（`fence_marker` 的共同前缀）：块里的不算用户自己的。
        if let Some(open) = fence_marker(line) {
            inside_ccm_block = open;
            continue;
        }
        if inside_ccm_block {
            continue;
        }
        // 两种方言的函数写法不同（PowerShell `function cc {` · POSIX `cc() {`），认法住方言。
        if let Some(name) = dia.declared_function(line.trim_start()) {
            if let Some(n) = names.iter().find(|n| dia.same_name(n, &name)) {
                hits.push(NameClash {
                    name: n.clone(),
                    line: i + 1,
                    wins: Wins::Unclear,
                });
            }
        }
    }
    hits
}

/// 找已有 cc-monitor 块的范围（line index, inclusive）。
///
/// 在 existing 中替换 ccm 块；若不存在则追加。
///
/// 配对之后怎么拼**只剩一份**：`fenced_block::splice_in`，
/// PowerShell 那几处排版（保住原文件的 CRLF · 追加前空一行）是它的 `Layout::PowerShell` 那一臂。
/// 那条「必须保留原文件的 EOL 风格」的来历（早期 `lines().join("\n")` 静默把 CRLF 换成 LF，
/// 长度校验检不出、notepad 报行尾不一致）跟着搬过去了，判据仍是本文件的 CRLF 那几条。
fn replace_or_append_block(existing: &str, new_block: &str, what: &str) -> Result<String, String> {
    super::fence::splice_in(
        existing,
        BEGIN_MARKER,
        END_MARKER,
        new_block,
        what,
        super::fence::Layout::PowerShell,
    )
}

/// 删除 ccm 块（如果有）。围栏损坏时 `Err` 中止而不是「当作没有块、原样返回」——
/// 后者让用户以为卸载干净了，而那个悬空的 BEGIN 下次安装就会吃掉它下面的内容。
/// 拼接同上走 `fenced_block::splice_out`。
fn strip_block(existing: &str, what: &str) -> Result<String, String> {
    super::fence::splice_out(
        existing,
        BEGIN_MARKER,
        END_MARKER,
        what,
        super::fence::Layout::PowerShell,
    )
}

// ═══════════════════════════════════════════════════════════════════════════
// **别名块的真相**
// ═══════════════════════════════════════════════════════════════════════════
//
// 这一段是：POSIX rc 里那一对围栏 · 块的内容（`src/shared/ccm-aliases.sh`）· 自带的名字 · 合 / 剥 ·
// 远端装 / 卸那两条命令。它们与本模块的「别名块」那一族
// （[`plan_install`] / [`block_state`] / [`render_block`] / [`install_to_profile`]）同住一处。

// F10：远端 cc/bash 集成——一键把 ccm wrapper 装进远端 ~/.bashrc（SS-H）。
// 写 ~/.bashrc 不是 Claude 数据（不触 INVARIANT §1），与本地 PowerShell profile 安装同性质。

/// 远端 ccm 块的 BEGIN/END 标记（镜像本地 profile_installer 的 `# === cc-monitor BEGIN/END`）。
/// 重装时整块替换、卸载时整块删；用户在块外的内容绝不动。
///
/// ⚠ 是 `pub(crate)`：**本机 POSIX 那条路装的是同一个块**
/// （`profile_installer::plan_install` 的 `PosixRc` 臂走 [`merge_profile_block`]）。
/// 在那边抄一对同样的字符串就是第二个住址。字串里的 `remote` 只是写进盘上的那个记号，
/// 它的意思是「**POSIX rc 里那一对围栏**」，本机远端共用。
/// 它是**前缀**（认块用 `starts_with`）：写下去的那一行是 `{BEGIN} {版本} ===`（与 PowerShell 那一对同一形）。
pub(crate) const CCM_PROFILE_BEGIN: &str = "# === cc-monitor remote ccm BEGIN";
/// POSIX 别名块的版本串（写进块头那一行，唯一住址）：块让 `ccm` 进 PATH ＋ 接上别名文件；本机桌面上开的 shell 多留一份终端记录
/// （`ps-await/<进程号>.tty`）＋ 设 `LC_CCM_WINDOW`，cc-monitor 据它认终端窗口（↗）。
pub(crate) const POSIX_BLOCK_VERSION: &str = "v3";
pub(crate) const CCM_PROFILE_END: &str = "# === cc-monitor remote ccm END ===";

/// 远端 ↗ 拉前用的 `ccm` wrapper（**后端拥有**，install 写它而非前端传入——见审计 S-1：
/// 写进 ~/.bashrc 的是被 shell **执行**的代码，绝不能让前端注入任意 bash）。
///
/// 模板 `src/shared/ccm-aliases.sh` 在 Rust 侧只住这里；界面要看就问后端（预览 `render_block`）。
///
/// **本块只有「别名层」**；它指向的那个 `ccm` 是 `local_backend::ccm_entry_shim`
/// （三行入口，转给后端本体），不是一份 bash 实现。
/// 理由：shell 函数**优先于 PATH**，装成函数则与用户已有同名函数硬冲突且必然被遮蔽（实测）；
/// 且远端是 zsh/fish 时 `.bashrc` 根本不被 source，函数形态拿不到（审计 D2）。
/// ⚠ 它是 `pub(crate)`：`account_aliases::collision_note` 要问
/// 「`cc` / `cct` 这几个名字是不是已经被自带的别名块占了」，
/// 而那个答案**只有这份文件说了算** —— 在那边抄一份名字清单就是第二个住址。
/// 这份文件里没有 `cch` ⇒ 它**不**被当作「已被占用」，用户可以自己定义一个 `cch`。
///
/// 模板只写形状：`bin` 目录 · 别名文件 · 数据目录变量与默认目录 · 握手目录（都住 `relay_route_core`）· 起始时刻那一句
/// （`posix::SELF_START`）是占位，这里**编译期**填好 ⇒ 它仍是一个 `&str` 常量。
pub(crate) const CCM_WRAPPER_SNIPPET: &str = {
    const TEMPLATE: &str = include_str!("../../../../../shared/ccm-aliases.sh");
    const FILL: &[(&str, &str)] = &[
        (
            "{{BIN_DIR}}",
            parent_of(relay_route_core::BACKEND_LANDING_REL),
        ),
        ("{{ALIASES}}", relay_route_core::POSIX_ALIASES_REL),
        ("{{DATA_DIR_ENV}}", relay_route_core::DATA_DIR_ENV),
        (
            "{{DATA_HOME}}",
            parent_of(relay_route_core::POSIX_ALIASES_REL),
        ),
        ("{{AWAIT_SUBDIR}}", relay_route_core::AWAIT_SUBDIR),
        ("{{SELF_START}}", crate::platform::shell::posix::SELF_START),
    ];
    const FILLED: &[u8; filled_len(TEMPLATE, FILL)] = &fill(TEMPLATE, FILL);
    match core::str::from_utf8(FILLED) {
        Ok(s) => s,
        Err(_) => panic!("POSIX 接入块填出来不是 UTF-8"),
    }
};

/// 相对家目录的一段去掉最后一截（`a/b/c` ⇒ `a/b`）；没有 `/` ⇒ 原样。
const fn parent_of(rel: &'static str) -> &'static str {
    let b = rel.as_bytes();
    let mut i = b.len();
    while i > 0 && b[i - 1] != b'/' {
        i -= 1;
    }
    if i == 0 {
        return rel;
    }
    let (head, _) = b.split_at(i - 1);
    match core::str::from_utf8(head) {
        Ok(s) => s,
        Err(_) => rel,
    }
}

/// `t` 的第 `i` 个字节起是不是 `cells` 里哪一格的占位（编译期用）。
const fn placeholder_at(t: &[u8], i: usize, cells: &[(&str, &str)]) -> Option<usize> {
    let mut k = 0;
    while k < cells.len() {
        let p = cells[k].0.as_bytes();
        if i + p.len() <= t.len() {
            let mut j = 0;
            while j < p.len() && t[i + j] == p[j] {
                j += 1;
            }
            if j == p.len() {
                return Some(k);
            }
        }
        k += 1;
    }
    None
}

/// 模板按 `cells` 填好之后有几个字节（编译期定 [`fill`] 那个数组的长度）。
const fn filled_len(tpl: &str, cells: &[(&str, &str)]) -> usize {
    let t = tpl.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < t.len() {
        match placeholder_at(t, i, cells) {
            Some(k) => {
                n += cells[k].1.len();
                i += cells[k].0.len();
            }
            None => {
                n += 1;
                i += 1;
            }
        }
    }
    n
}

/// 模板里的每个占位换成它那一格的值（编译期）；`N` 由 [`filled_len`] 给。
const fn fill<const N: usize>(tpl: &str, cells: &[(&str, &str)]) -> [u8; N] {
    let t = tpl.as_bytes();
    let mut out = [0u8; N];
    let (mut i, mut o) = (0, 0);
    while i < t.len() {
        match placeholder_at(t, i, cells) {
            Some(k) => {
                let v = cells[k].1.as_bytes();
                let mut j = 0;
                while j < v.len() {
                    out[o] = v[j];
                    o += 1;
                    j += 1;
                }
                i += cells[k].0.len();
            }
            None => {
                out[o] = t[i];
                o += 1;
                i += 1;
            }
        }
    }
    out
}

/// 我们自己那块别名块的正文 —— 撞名那一问交给方言认函数用（`ShellDialect::name_taken`）：
/// POSIX 是 [`CCM_WRAPPER_SNIPPET`] 本身；PowerShell 是模板渲染出来的那一份（与数据目录无关 —— 喂一个占位目录）。
pub(crate) fn own_block(shell: Shell) -> String {
    match shell {
        Shell::Posix => CCM_WRAPPER_SNIPPET.to_string(),
        Shell::PowerShell => render_cc_code(Path::new("/_")),
    }
}

/// 纯函数：把 `snippet` 合进 profile 内容的 BEGIN/END 块（可单测）。
/// - 已有**配对**块（BEGIN 后能找到 END）→ **整块替换**（幂等：`merge(merge(x))==merge(x)`）。
/// - 无 BEGIN → **追加**（块外内容原样保留）。
/// - **有 BEGIN 但其后无 END（损坏/截断/上次安装中断）→ `Err` 中止**（审计 B1：绝不用独立
///   `find` 误配前面的 END 而吞掉用户内容；宁可报错让用户手修，也不破坏文件）。
pub(crate) fn merge_profile_block(
    existing: &str,
    snippet: &str,
    what: &str,
) -> Result<String, String> {
    // **T04 第二步：配对判定改走 `fenced_block::find_pair`，与本机 profile 共用同一条规则。**
    //
    // **更正我原话「判定本身是对的…判定没变」——被实测证伪，9 个边界里 3 个变了**
    // （T04 审计②，它把旧 byte-find 实现逐字复制成 `old_merge` 并列对拍）：
    //   1. **行内 marker**（用户 profile 里有 `echo "…BEGIN…"` / `echo "…END…"`）：
    //      旧实现会**切断那个 echo 行、并把第二个 echo 行整行吃掉** —— 远端侧一个
    //      **我未申报就修掉了的数据丢失**。新实现按行 `trim_start().starts_with` 判，改成追加。
    //   2. **BEGIN 与 END 同一行**：旧能正确替换该行 → 新直接 Err（`find_pair` 认到 BEGIN
    //      就 `continue`，同行的 END 被跳过）。**这是退化**，虽符合"宁可报错"但当时未文档化未测试。
    //   3. **缩进 marker**：旧"保留 BEGIN 行缩进、丢 END 缩进"（不自洽）→ 新统一归一到列 0。
    // 三条现在都有测试锁死（见 `remote_merge_boundary_semantics_after_migration`）。
    //
    // 原实现是自己 `find(BEGIN)` 再在其后 `find(END)`——
    // 但本机侧漏了同一道保护，于是两侧对"围栏损坏"处置不一致、本机那边会**吃掉用户内容**。
    // 现在两侧同一个函数，判定不可能再漂移。
    // 配对之后怎么拼，**也只剩一份**：`fenced_block::splice_in`。
    //   本函数只答「POSIX rc 里这一块长什么样」（方言的内容与围栏），不再自己切行拼接。
    let block = format!(
        "{CCM_PROFILE_BEGIN} {POSIX_BLOCK_VERSION} ===\n{}\n{CCM_PROFILE_END}\n",
        snippet.trim()
    );
    super::fence::splice_in(
        existing,
        CCM_PROFILE_BEGIN,
        CCM_PROFILE_END,
        &block,
        what,
        super::fence::Layout::Posix,
    )
}

/// 纯函数：从 profile 内容删掉 cc-monitor 的 BEGIN/END 块（可单测）。
/// - 有**配对**块（BEGIN 后找得到 END）→ 整块删，块前后用户内容原样保留。
/// - 无 BEGIN，或 BEGIN 后无 END（损坏）→ **原样返回**（宁可不删也不破坏文件）。
pub(crate) fn strip_profile_block(existing: &str, what: &str) -> Result<String, String> {
    // **T04 审计阻塞：这里原先没迁移，于是「卸」那半边被我从"两侧一致"改成了"两侧不一致"。**
    // 原实现在悬空 BEGIN 时 `return existing.to_string()` → 调用方判 `stripped == existing`
    // → 打印「远端 {profile} 里没有 ccm 块，无需卸载」。**那正是我在同一个 commit 里
    // 定义为 bug 的形态**，而且比本机那边更糟：它主动告诉用户"没问题"。
    //
    // 更要紧的是这是我**新造的漂移**：`af21ffb~1` 时两侧卸载都"原样返回"（一致），
    // `af21ffb` 之后本机 Err、远端静默 no-op（不一致）。我 commit 里那句
    // 「两侧不可能再漂移」**只对 install 半边成立，对 uninstall 半边方向相反**。
    // 现在两侧的装与卸四条路全走 `find_pair`。
    // 拼接走 `fenced_block::splice_out`（与装那一半同一份）。
    super::fence::splice_out(
        existing,
        CCM_PROFILE_BEGIN,
        CCM_PROFILE_END,
        what,
        super::fence::Layout::Posix,
    )
}

// 远端装 / 卸别名块那两条 Tauri 命令（连同只收 home 下裸文件名的那道小围栏）删了：
//   并进 `lib.rs` 的 `aliases_block_install` / `_remove`（带 `origin`，本机远端同一条）。

#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/launch/aliases/block_tests.rs"]
mod tests;
