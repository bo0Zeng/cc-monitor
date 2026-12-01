//! ★★ **「tmux 的打印通道必须是 UTF-8」这一个口径的家。**
//!
//! 违反此约束见 `src/doc/INVARIANTS.md` § 49（tmux 打印通道必须是 UTF-8、段数下溢要出声）。
//!
//! # 先答那一问：`-u` 与 `LC_ALL=C.UTF-8` 是**一个口径的两种表示**，不是两个口径
//!
//! 三条实测（容器内 tmux 3.4 + `-S` 私有 socket + `od -c` 读字节）：
//!
//! 1. **它们拨的是同一个开关。** tmux 判「客户端是不是 UTF-8」只有一个内部标志；
//!    `-u` 直接置它，`LC_ALL`/`LC_CTYPE`/`LANG` 取第一个非空值做一次**大小写不敏感的
//!    `UTF-8`/`UTF8` 子串匹配**后置它。两条路的**结果面逐字节相同**（同一台 server、
//!    同一条命令，只换客户端那一侧）。
//! 2. **它们的优先级是有序的，不是并列的。** `LC_ALL=zh_CN.GB18030` **加** `-u` ⇒ 干净；
//!    `env -i`（环境全清）**加** `-u` ⇒ 干净。⇒ `-u` 压在 env 那一路之上，
//!    两者不是两个各管一半的性质，是同一个性质的两个入口。
//! 3. **但它们在调用点上不可互换。** 这才是为什么家里要放**两个**值而不是一个：
//!    - `sh -c '<脚本串>'` 那一形：脚本里可能有多条 `exec … tmux …` 分支，
//!      改 argv 要**逐条改**，而漏掉的那一条只在缺 `timeout` 的机器上跑 ⇒ 漏了也照绿；
//!      挂在 `Command` 上的一行 env **结构性地**盖住同一个脚本里的全部分支。
//!    - **跨 SSH 的命令串**那一形：那边没有本地 `Command` 可挂 env，
//!      走 SSH 的 `request_env` 要赌对端 `AcceptEnv`（不认就**静默拒绝**）
//!      ⇒ 只有 argv 里那个旗是不用赌的。
//!
//! ⇒ **一个口径（「这个 tmux 客户端必须按 UTF-8 打」）· 两种表示 · 一条按调用点形态选表示的规矩。**
//! 表示是两个，家只有一个 —— 这就是本模块。
//!
//! # 怎么选：**看调用点的形态，不看口味**
//!
//! | 调用点形态 | 用哪个表示 | 为什么 |
//! |---|---|---|
//! | `sh -c '<可能有多条分支的脚本>'` | [`UTF8_CLIENT_ENV`] | 一行盖住全部分支，「漏一条」这个动作不存在 |
//! | 本机 argv 直传（一处就是一处） | [`UTF8_CLIENT_FLAG`] | 不依赖任何继承来的 env，而后端的 env 最不受控 |
//! | 跨 SSH 的命令串 | [`UTF8_CLIENT_FLAG`] | 对端不需要装任何 locale、不需要 sshd 配合 |
//!
//! ⚠ [`UTF8_CLIENT_FLAG`] **必须排在子命令之前**。放到后面实测是
//! `rc=1 + unknown flag -u` —— 那本该是响的，可本仓两处调用点都刻意不看退出码，
//! 于是那个响错会被压成「一个会话都没有」/「会话不存在」。
//! ⇒ 位置这一维由调用点各自的判据单独钉（`control/sessions/terminals/gate.rs` 与 monitor 的 `tmux.rs` 各一条）。
//!
//! # 为什么它进 `common/` —— 三条门槛逐条对
//!
//! 门槛逐字在 `common/mod.rs`：① ≥2 个**上层**用 · ② 平台无关 · ③ 无域知识。
//!
//! - ① **只在「一个口径」这个读法下成立，如实说清**：把两个表示当成**两个**口径去数，
//!   旗今天只有 `control/` 一层用、env 今天只有 `observe/` 一层用，**两个都不达标**，
//!   诚实的处置就只能是各自留在原地（= 今天这个「三份靠人对齐」的状态）。
//!   按「一个口径两种表示」去数，本模块被 `control/` 与 `observe/` **两层**同时用 ⇒ 达标。
//!   上面那三条实测就是这个读法的依据，不是措辞选择。
//!   [`tab_underflow`] 单独看也达标（两层各有调用点）。
//! - ② **平台无关**：这里只有两个字面量与一个纯字符串谓词，没有平台 `cfg`、
//!   不认识任何 OS 的文件布局或 ABI。tmux 的这条编码规矩在它跑得起来的每个系统上同形。
//! - ③ **无域知识**：不认识 `WatchEvent` / `ResumeSpec` 这类本 crate 的类型。
//!   ⚠ 它确实认识**一个外部程序的接口**（tmux 怎么打、怎么被要求按 UTF-8 打）——
//!   与 `platform/fs/ro.rs` 认识 `std::fs` 同型：那是**外部接口知识**，不是本 crate 的域模型。
//!   这一条是判断，不是实测，写在这里让下一个人能反对。
//!
//! # 家只有一个
//!
//! 起 tmux 的都在本 crate 里（`control/` · `observe/` · `host/tmux.rs` · `common/session_snapshot.rs` 等）**引用**这里，
//! 编译器兜住，漂不了。monitor 不起 tmux（终端画面经那台后端），没有另一份要对拍。

/// **UTF-8 客户端旗（argv 形）** —— 一个口径两种表示里的那个**旗**。
///
/// 用法与位置纪律见模块头注：**必须排在子命令之前**。
pub const UTF8_CLIENT_FLAG: &str = "-u";

/// **渲给客户端的「接进一个 tmux 会话」—— 全仓唯一一处**：`ccm --attach` · resume 接上在跑的 · 建完容器接进去（`control/sessions/launch/ccm/plan.rs`）调它。
///
/// - 已经在 tmux 里 ⇒ 当前客户端切过去（`attach` 在 tmux 里是拒的）；不在 ⇒ `attach`。在不在 tmux 里不进 `--ccm-print`
///   （`INVARIANTS §33a` 铁律 2）⇒ 值不知道就打印配方，真跑也跑这一行。
/// - 两条都是 UTF-8 客户端（上表「跨 SSH 的命令串」那一行 ⇒ 旗，排在子命令之前）：这一行跑在用户那台终端里，
///   那边常没有 UTF-8 locale（ssh 进来的手机终端），非 UTF-8 客户端把 tab 与中文画成 `_`。
/// - 写成 `case` 不写 `if [ -n "…" ]`：这一行会被交给 Windows 本机终端开 ssh，那条路拒双引号（`dial/terminal.rs`，PowerShell 5.1 传参畸变）；
///   `case` 的那个词不分词、不展开通配，不用引号也对；空的那一支写成 `x${TMUX:-}` 对 `x)`，连空串字面量 `''` 都不用
///   （单引号字面量只许经 `dialect::ps_literal` 进 PowerShell 那一形，`shell_home_guard` 钉着）。
///
/// 渲给客户端的每一条 tmux 子命令都带旗：判据 `every_tmux_subcommand_rendered_for_a_client_is_a_utf8_client`。
pub fn join_session(name: &str) -> String {
    let t = shell_quote_core::posix_quote(&exact_target(name));
    format!(
        "case x${{TMUX:-}} in x) tmux -u attach -t {t};; *) tmux -u switch-client -t {t};; esac"
    )
}

/// **tmux `-t` 的精确目标 `=<名>:` —— 全仓唯一一处拼法**（`INVARIANTS §31a`）。
///
/// 裸 `-t <名>` 按「精确 → 名字开头 → glob」解析：只有 `sib-2` 存在时 `kill-session -t sib` **杀掉 `sib-2` 且 rc=0**。
/// `=` 前缀只在 target-**session** 解析路径上被识别；`send-keys` 收的是 target-**pane**，`=name` 会直接 `can't find pane`。
/// 尾冒号把串强制成 `session:` 形态，`=` 才落对位置。
///
/// 回的是 argv 那一格，**不引号化**（引号化了就成了名字的一部分）；拼进 shell 那一行的调用方自己引。
pub fn exact_target(name: &str) -> String {
    format!("={name}:")
}

/// **UTF-8 客户端 env（env 形）** —— 同一个口径的另一种表示，`(变量名, 值)`。
///
/// 挂在起 `sh` 的那个 `Command` 上，一行覆盖脚本串里的全部 `exec` 分支。
///
/// ⚠ 值里那个 `UTF-8` 是**给 tmux 的子串匹配看的**，不是给 `setlocale` 看的：
/// 实测 `zz_ZZ.UTF-8`（这个 locale 根本不存在）照样干净，而 `C` / `LC_ALL=''` 脏。
/// ⇒ 「`C.UTF-8` 万一没装」不是本条的失效面；「挂成空串」「忘了挂」才是，而那两种都是静默的。
pub const UTF8_CLIENT_ENV: (&str, &str) = ("LC_ALL", "C.UTF-8");

/// tmux 注给窗格里每个进程的两个变量：所在 server（`socket,pid,session`）· 所在窗格（`%N`）。
pub const TMUX_ENV: &str = "TMUX";
/// 见 [`TMUX_ENV`]。
pub const TMUX_PANE_ENV: &str = "TMUX_PANE";
/// 起子进程时不往下传的那两个（里面那一趟不在这个 tmux 窗格里：当成嵌套会被 tmux 拒、或认错窗格）。
pub const TMUX_INHERITED_ENV: [&str; 2] = [TMUX_ENV, TMUX_PANE_ENV];

/// 摘掉 [`TMUX_INHERITED_ENV`] —— 后端起子进程「不当成在 tmux 里」只经这一处。
pub fn unnested(c: crate::platform::child::Child) -> crate::platform::child::Child {
    TMUX_INHERITED_ENV.iter().fold(c, |c, k| c.env_remove(k))
}

/// ★★ **段数下溢 —— 「拆不出段」不许长得像「字段是空的」。**
///
/// > 按 TAB 切 tmux 的打印通道，切出的段数 **< 预期 N** ⇒ 出声 **+ 拒绝把这行当好数据**。
///
/// # 为什么是「下溢」而不是「恰好 N」
///
/// 实测：**合法内容只会把段数推高，永远不会推低** —— 会话名里的真 TAB 被 tmux 转义成
/// 字面 `\t` 两个字符（那行段数不变），而 `pane_current_path` 里的真 TAB 会多切一段。
///
/// # 为什么下溢是**完备**检测器
///
/// 那层改写是**每客户端全有全无**的：同一台 server、同一条命令，只换客户端那一侧，
/// 输出要么整条干净、要么整条被改写 ⇒ 通道一脏，格式串里的 TAB **全部**消失，
/// 段数必然从 N 塌到 **1**。**不存在「内容被改写了但 TAB 还在」的中间态**
/// ⇒ 一条判据同时盖住「分隔符被吞」与「内容被改写」两半，**而且格式串一个字节不用动**。
///
/// # 它装在哪
///
/// 装在**raw 的入口**，不是每个 splitter 上：只取第 1 段的那些消费者永远取得到，
/// 下溢判据装在它们身上恒真，而它们在通道脏时拿到的「会话名」就是整行。
pub fn tab_underflow(line: &str, expected: usize) -> bool {
    line.split('\t').count() < expected
}

#[cfg(test)]
#[path = "../../../tests/backend/common/tmux_utf8_tests.rs"]
mod tests;
