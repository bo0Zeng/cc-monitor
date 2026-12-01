//! U6b-1：**流式连接上的入方向**——命令信封的读取、分派与取消。
//!
//! # 这一层归哪
//!
//! §1.1 的第二条线是 `observe/`（读）vs `control/`（做）。入方向有两层，**分开归**：
//!
//! - **传输层**（本目录）：读行、解析信封、长度上限、回显 `id`、管取消登记表。
//!   它跟 `wire.rs` 是同一类东西（协议管道），**不属于读也不属于做**，所以放顶层。
//!   塞进 `control/` 会让「control = 做事」那条线变浑。
//! - **每条命令的处理器**都**不在本目录里**。本目录只持有命令表（`registry/` 按功能各一份）、调过去。
//!   今天它们住两处：会改变世界的那些住 `control/`；
//!   ⚠ `files-read` 那四条住顶层 `files/` ——
//!   它们整族纯读，塞进 `control/`（=「做事」）会把那条线弄浑，
//!   而 `observe/` 又被下面那条硬约束挡着。
//!
//! ⇒ 依赖方向 `inbound → control`，与既有的 `observe → control` 同向，
//! 包与包之间的依赖不需要放宽。本目录**不许出现任何 `observe::`**（读面的事不归它）。
//!
//! # 为什么需要入方向（实证，不是推测）
//!
//! 没有它已经在制造绕路：
//! - **`--tmux-notify` 存在的唯一理由**就是 tmux hook 子进程没法给正在跑的后端发消息，
//!   只能新起一个进程、校验身份、发信号。
//! - **`--resolve` 为一次极小的 RPC 单开一整条 SSH exec。**
//!
//! 载体是现成的：monitor 那头拿的是 `russh::ChannelStream`，**双工**，
//! 而 `stream_source/` 里 `stdin` 零命中 —— 那半条通道从来没人用过。
//!
//! # 信任边界
//!
//! 出方向后端是唯一写者；入方向它变成**读取不可信输入**的一方。三条硬约束：
//! 单行长度上限（不缓冲、不 OOM）· 未见 Hello 之前不许有 stdin（时序，机检钉住）·
//! 坏行只回错误、**绝不结束进程**。

use crate::common::said::Said;
use crate::wire::spec::Settle as _;
use crate::wire::FrameMake as _;
use crate::wire::{Frame, Request};
use copy_core::copy_text;
use copy_core::discard::{Discard, Why};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

mod caps;
mod doors;
mod sniff;
mod typed; // 各功能登记一行 typed 命令经它：测试档在这里给那一行补形状
pub mod views;

// 协议零件住 `wire`（这一层与各功能的登记处、各门照短名用它们；不转出）。
use crate::wire::{drain, spec};

pub(crate) use caps::install as install_total;
pub(crate) use caps::until_of;
// 协议参考逐条写总期限（生成器是判据，只在测试构建里）。
#[cfg(test)]
pub(crate) use caps::{cap_of, MARGIN_MS};
pub(crate) use doors::{AttachHere, BatchHere, LocalFiles, TextHere};
#[cfg(test)]
use drain::{exit_after_drain_within, Drain};
use sniff::sniff_id;
pub use sniff::ID_SNIFF_BYTES;
use spec::{BlockingHandler, CommandSpec, DataHandler, Outcome};

/// 单行上限。超过即整行丢弃 + 回 `line_too_long`。
///
/// 取值与 `wire/cli_args.rs::MAX_CLI_STDIN` 同一量级（1 MiB）——
/// 那条是审计 security-重要② 加的，理由相同：无界读遇超大输入 = 无界堆分配
/// （Pi 级设备 OOM）。一条命令信封远小于它，1 MiB 已是极宽松的上限。
///
/// # ★ 上限必须在**读的时候**生效，不能读完再判
///
/// 第一版用 `BufReader::split(b'\n')`，那是**无界 `read_until`**：它先把整段读进内存，
/// `handle_line` 才看 `raw.len()`。D 审计实测：喂 512 MiB 无换行的流 ⇒
/// **RSS 从 6 MiB 涨到 518 MiB**，而它照样回了一条 `line_too_long`「看起来对」。
///
/// 也就是说：常数抄了先例，**机制没抄** —— 先例（当时那道一次性 stdin 上限，现在是 `wire::cli_args::MAX_CLI_STDIN`）用的是
/// `stdin().take(上限)`，真·先取上限再读。
/// 而功能自述的验收判据里逐字写着「超长单行 ⇒ 进程存活、**内存不涨**」，
/// 那句当时是**没有任何测试的假声明**。
///
/// 现在是 `fill_buf`/`consume` 手搓：超限之后**只找换行、不再往 buf 里塞字节**，
/// 整行的内存占用与行长无关。
pub const MAX_LINE_BYTES: cap_core::Cap = cap_core::Cap {
    // 文件窗口存盘「一行装不装得下」也取这一个数（`cap_core::INBOUND_LINE_BYTES`）。
    bytes: cap_core::INBOUND_LINE_BYTES,
    over: cap_core::Over::Reject,
};

/// 应答通道容量。**刻意与出方向那条（按字节封顶，`CHANNEL_MAX_BYTES`）分开**。
///
/// 出方向丢一条**内容帧**是可恢复的（行还在远端 jsonl 里）；⚠ **这句话此前写成「丢一帧可恢复」，
/// 那是假的** —— `session_added`/`session_left` 是一次差分 / 裁决的结果、
/// 别处不存在（audit-0805 B-3）。那半今天靠 `Overflow.lost` 带身份让客户端重同步；
/// **丢一条应答会让客户端永远等下去**。两者混在同一个通道里，实时行的洪峰会把应答挤掉。
/// 所以给应答一条独立的小通道，writer 两边都收。
pub const REPLY_CHANNEL_CAPACITY: usize = 256;

/// U6b-2：本 backend **接受的命令集**，随 `hello` 上线（`commands` 字段）—— 从 [`live`] 取名、按字母排。
///
/// 能力协商此前只有出方向那一半（`capabilities` 说「我认识哪些流 flag」）。
/// 入方向同样需要：客户端得知道发什么过去才有人接，否则只能试错。
/// 名字与处理器绑在同一个值里（[`CommandSpec`]），这里只是取名 —— 没有第二份手抄的名单。
pub fn command_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = live().map(|s| s.name).collect();
    names.sort_unstable();
    names
}

// ── 第四面：本机到底缺什么（hello 的 `unavailable` 那一格） ───────────
// 它们不是「分派」，是 hello 帧的**内容**，同 `commands` 从 [`live`] 派生；两个码住 `wire`（[`NO_TMUX`] · [`NO_UNIX_MODE`]）。
use crate::wire::{NO_TMUX, NO_UNIX_MODE};

/// unix 权限位那一维：这台（或那个 target）没有 unix 权限位 ⇒ 声明会回 [`NO_UNIX_MODE`] 的命令做不到。
/// 与 tmux 那一维同形：谁声明会回那个码，谁就依赖那个机制，从 [`live`] 的 `codes` 现推。
pub(crate) fn unix_mode_unavailable(unix_mode_bits: bool) -> Vec<crate::wire::Unavailable> {
    if unix_mode_bits {
        return Vec::new();
    }
    live()
        .filter(|s| s.codes.contains(&NO_UNIX_MODE))
        .map(|s| gap_here(s.name, NO_UNIX_MODE))
        .collect()
}

/// 有托管那一臂的命令：声明了 [`NO_TMUX`]（tmux 那一形的终端要它），可目标是托管终端时经托管口做、不起 tmux
/// ⇒ 没有 tmux 的机器上照样做得到（Windows 本机的终端都是托管的），不进 `unavailable`；对 tmux 那一形下手时照回 `no_tmux`。
/// 与「声明了 `no_tmux`、处理器够得着托管口」的命令两向相等，由 `target_parity_guard.rs` 的
/// `the_hosted_arm_list_is_the_no_tmux_commands_that_reach_the_hosted_port` 钉。
pub const HOSTED_ARM: &[&str] = &[
    "terminal-preview",
    "terminal-input",
    "terminal-follow",
    "session-interrupt",
    "session-model",
    "session-permission",
];

/// 本机做不到的一项：置灰那一句按本机的名字写好（别台的由本机后端转它的 hello 时换成那台的名字：`control/feeds.rs`）。
fn gap_here(command: &str, code: &str) -> crate::wire::Unavailable {
    crate::wire::Unavailable {
        command: command.to_string(),
        code: code.to_string(),
        said: copy_core::unavailable(code, &copy_core::local_machine()),
    }
}

/// 这台机器上**做不到**的命令 —— **纯判定那一半**（不碰世界 ⇒ 可拿合成读数驱动）。
///
/// # 这里为什么没有一张手写的「命令 → 它依赖什么」表
///
/// 那件事登记（[`live`]）已经说过了：**谁会回 `no_tmux`，谁就依赖 tmux** —— 再手写一张 = 第二份真相，
/// 而两份真相里迟早有一份是旧的（本工作区最贵的那一类病）。⇒ 直接从 `codes` 派生：以后**新加**一条会回 `no_tmux` 的命令，
/// 它自动进这张表，没有人需要记得来改这里。
/// 减掉的那一份是 [`HOSTED_ARM`]（有托管那一臂、只在对 tmux 那一形下手时要 tmux）：它是名单，
/// 但不是手抄的第二份 —— 与「声明 `no_tmux`、够得着托管口」两向相等由判据从调用图钉着。
///
/// # `tmux` 的三态各自落在哪（🔴 这一格是本函数唯一容易假绿的地方）
///
/// · `Some(false)`（**确证没有**）⇒ 列进表；
/// · `Some(true)` ⇒ 不列；
/// · `None`（**判不出来**）⇒ **不列**。
///
/// 「不知道」有两条压法，两条都坏、但坏得不一样：压成**做不到** ⇒ 客户端灰掉按钮 ⇒
/// **能用的功能从界面上消失，而这种消失没有任何回音**（用户只会以为它不支持）；
/// 压成**做得到** ⇒ 客户端照今天的样子办（照发、点了看 `no_tmux`）⇒
/// **一个字节都没退化**，只是这一格没买到。⇒ 后者是唯一安全的那一侧。
/// 一句话：**这张表只在有把握时才开口，没把握时它退回今天的行为。**
pub(crate) fn unavailable_from(tmux: Option<bool>) -> Vec<crate::wire::Unavailable> {
    let mut out = Vec::new();
    if tmux == Some(false) {
        for spec in live() {
            if spec.codes.contains(&NO_TMUX) && !HOSTED_ARM.contains(&spec.name) {
                out.push(gap_here(spec.name, NO_TMUX));
            }
        }
    }
    out
}

/// 生产入口 —— hello 那一帧填的就是它（真填：`stream/entry.rs::build_hello`）。
/// 两维：tmux（[`unavailable_from`]）· unix 权限位（[`unix_mode_unavailable`]，这份二进制是不是 unix）。
///
/// 🔴 **这一趟探测的结果会被用很久。**
/// `build_hello` 在分档**之前**只调一次，那一帧随后交给两条载体；常驻那条（`listen.rs`）
/// 服务**不限次**的「只读 hello 就走」⇒ **同一帧被这个进程后续的所有连接共用**。
/// ⇒ 探测本身必须**便宜且挂不住**（所以 `tmux_in` 是纯 `stat` 扫 `PATH`，不是真 exec 一次；扫的是起会话用的那一份
/// [`crate::platform::shell::probe_path`]：按进程只问一次登录 shell、有期限），
/// 而消费侧必须把它当**提示**（`wire.rs` 那个字段头注的口径③）。
pub(crate) fn unavailable_here() -> Vec<crate::wire::Unavailable> {
    let path = crate::platform::shell::probe_path();
    let mut out = unavailable_from(crate::platform::tmux::tmux_present(
        crate::platform::tmux::TMUX_PLATFORM,
        path.as_deref().map(std::ffi::OsStr::new),
    ));
    out.extend(unix_mode_unavailable(cfg!(unix)));
    out.extend(hosted_gaps(
        registry::on(),
        path.as_deref().map(std::ffi::OsStr::new),
    ));
    out
}

/// 第三维：各功能托管进程那一形起不起得来（`HostedForm::gap`）。报了码的那一形，它那个功能里声明了这个码的命令一条一行。
pub(crate) fn hosted_gaps(
    features: &[crate::wire::spec::Feature],
    path: Option<&std::ffi::OsStr>,
) -> Vec<crate::wire::Unavailable> {
    features
        .iter()
        .filter_map(|f| {
            let code = f.gap(path)?;
            Some((f, code))
        })
        .flat_map(|(f, code)| {
            f.commands
                .iter()
                .filter(move |s| s.codes.contains(&code))
                .map(move |s| gap_here(s.name, code))
        })
        .collect()
}

/// 这条连接的「在看哪几个会话」那一口（`stream-watch`）：交给这条连接自己那份 watcher（`main` 接线），回刚进名单的那几个从第几行起上流。
/// 只是一个口子，不认 watcher 的类型（本目录不碰 `observe::`）。
#[derive(Clone)]
pub struct WatchDesk(
    Arc<
        dyn Fn(crate::wire::WatchAsk) -> tokio::sync::oneshot::Receiver<Vec<crate::wire::WatchFrom>>
            + Send
            + Sync,
    >,
);

impl WatchDesk {
    /// 接上这条连接的 watcher（入参就是它的 `watch` 口）。
    pub fn new(
        f: impl Fn(crate::wire::WatchAsk) -> tokio::sync::oneshot::Receiver<Vec<crate::wire::WatchFrom>>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        WatchDesk(Arc::new(f))
    }
}

/// 入口递给这条连接的三样：`stream-watch` 那一口 · 写自家状态的句柄（分派只递给要写句柄的那几条：`Needs::give`）·
/// 这条连接是不是经小中继进来的（别台：只收本端的命令一律拒，[`LOCAL_ONLY`]）。
pub(crate) struct Given {
    pub(crate) watch: WatchDesk,
    pub(crate) own: crate::platform::Own,
    pub(crate) via_attach: bool,
}

/// 协议级码：这条命令只收本端（写这一端独有的 ④），这条连接经小中继进来（别台）⇒ 一个字节不动。
pub const LOCAL_ONLY: &str = "local_only";

/// 协议级码：这条命令编进来了，这台把登它的插件关了（插件开关）⇒ 一个字节不动；那一句说出是哪个插件。
pub const FEATURE_OFF: &str = "feature_off";

/// 分派找不到 `name`（这台开着的插件都没登它）时回的那一句：`all`（编进来的全部）里有插件登它 ⇒ [`FEATURE_OFF`]、说出那个插件；
/// 都没登 ⇒ `unknown_command`（说这句的就是那台不认的后端，它不知道 monitor 怎么称呼它 ⇒「该机」）。
pub(crate) fn not_here(name: &str, all: &[spec::Feature]) -> Said {
    match all
        .iter()
        .find(|f| f.commands.iter().any(|c| c.name == name))
    {
        Some(f) => Said::new(
            FEATURE_OFF,
            copy_text("beFeatures.dispatch.off", &[("name", f.name)]),
        ),
        None => Said::new(
            cmd_wire::UNKNOWN_COMMAND,
            copy_core::backend_old(&copy_core::peer_machine()),
        ),
    }
}

/// 在跑的命令登记表：`id` → 取消句柄。
///
/// `id` 是客户端给的**不透明串**——backend 不解析、不校验格式、只当 map 的键和回显值。
/// 谁生成谁负责唯一。backend 自己发号的话重连后号段会撞（同 `INVARIANTS §28`：不许拿会变的东西当持久键）。
type Running = Arc<Mutex<HashMap<String, InFlight>>>;

/// 一条在跑的命令。**`cancellable` 不是装饰** —— 见 [`Disposition::SpawnBlocking`]。
struct InFlight {
    abort: tokio::task::AbortHandle,
    cancellable: bool,
}

/// 起入方向 reader。
///
/// ★ **Hello 必须已经 flush** —— 那不是一条纪律，是一个**参数**：
/// [`crate::wire::HelloFlushed`] 只能由 `wire::write_and_flush_hello` 产出，
/// 拿不到它就调不了本函数。顺序因此**编译期不可表示**。
///
/// U6b-1 曾用一条比较 `main.rs` 里两个字符串字节位置的机检来钉它，
/// D 审计用一次**普通的函数抽取**就绕过了（把调用点包进一个放在文件后段的函数）。
/// 那条机检已随本改动删掉 —— 不可表示之后它是死重量。
pub fn spawn<R>(
    stdin: R,
    replies: mpsc::Sender<Frame>,
    watch: WatchDesk,
    own: crate::platform::Own,
    via_attach: bool,
    _hello_flushed: crate::wire::HelloFlushed,
) -> tokio::task::JoinHandle<()>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let running: Running = Arc::new(Mutex::new(HashMap::new()));
        let given = Given {
            watch,
            own,
            via_attach,
        };
        // 本连接的终端订阅票表：随本读循环一起死 ⇒ monitor 走了，它订的终端画面一律退订
        // （`control::sessions::terminals::terminal_follow::Desk` 的 `Drop`）。
        let follows =
            crate::control::sessions::terminals::terminal_follow::Desk::new(replies.clone());
        // 本连接挂的待答请求：同上，随本读循环一起死 ⇒ hook 那一头走了（终端先答了 · 被打断），它挂的那条一律撤
        // （`control::sessions::asks::Desk` 的 `Drop`）。
        let asks = crate::control::sessions::asks::Desk::new();
        // 本连接发起的登录作业：同上，随本读循环一起死 ⇒ monitor 走了，它开的登录子命令一律杀（`accounts::sign_in::Desk` 的 `Drop`）。
        //   与待答请求同一个连接号。
        let _logins = crate::accounts::sign_in::Desk::of(asks.conn());
        // 本连接交的浏览名单：同上，随本读循环一起死 ⇒ 它在看的目录（别人没在看的）不再盯（`files_face::Browsing` 的 `Drop`）。
        let _browsing = crate::faces::files::files_face::Browsing(asks.conn());
        // 本连接报的各台在看名单：同上，随本读循环一起死 ⇒ 各台的名单台照剩下的那几条流重报（`control::feeds::Watching` 的 `Drop`）。
        let _watching = crate::control::feeds::Watching(asks.conn());
        let mut rd = BufReader::new(stdin);
        let mut buf: Vec<u8> = Vec::new();
        // 本行是否已经超限。超限之后**只丢字节、不再往 buf 里塞**（O(1) 内存）。
        let mut overflowed = false;
        // 超限那一刻从行首抠出来的 `id`（抠不出 ⇒ 空串，见 [`sniff_id`]）。
        let mut overflow_id = String::new();
        // 超限的那一行行首带着体长头（行协议 `resident_client::line`）⇒ 它的体也读完丢掉（不当后面的命令读：体是用户文件的内容）。
        let mut overflow_body: Option<u64> = None;
        loop {
            let chunk = match rd.fill_buf().await {
                Ok([]) => break, // 客户端关了写半边：正常寿终
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("inbound read failed ({e}); stopping reader");
                    break;
                }
            };
            let (take, done) = match chunk.iter().position(|&c| c == b'\n') {
                Some(i) => (i, true),
                None => (chunk.len(), false),
            };
            if !overflowed {
                if buf.len() + take > MAX_LINE_BYTES.as_len() {
                    overflowed = true;
                    // 丢之前先看一眼行首（至多 `ID_SNIFF_BYTES`）：buf 此刻就是这一行的开头；
                    // buf 若还是空的（一块就越线），行首就是这一块本身。
                    let head: &[u8] = if buf.is_empty() { &chunk[..take] } else { &buf };
                    let (body_len, at) = resident_client::line::body_head(head)
                        .map_or((None, 0), |(n, at)| (Some(n), at));
                    overflow_body = body_len;
                    let head = &head[at..];
                    overflow_id =
                        sniff_id(&head[..head.len().min(ID_SNIFF_BYTES)]).unwrap_or_default();
                    buf.clear();
                    buf.shrink_to_fit();
                } else {
                    buf.extend_from_slice(&chunk[..take]);
                }
            }
            let consumed = if done { take + 1 } else { take };
            rd.consume(consumed);
            if !done {
                continue;
            }
            if overflowed {
                if let Some(n) = overflow_body.take() {
                    if matches!(
                        resident_client::line::read_body(&mut rd, n).await,
                        Ok(resident_client::line::BodyRead::Cut) | Err(_)
                    ) {
                        break; // 体没读满对端就走了
                    }
                }
                send(
                    &replies,
                    Frame::err(
                        &overflow_id,
                        crate::common::contract::malformed_said(&format!(
                            "request line over {} bytes, dropped whole",
                            MAX_LINE_BYTES.bytes
                        ))
                        .coded("line_too_long"),
                    ),
                )
                .await;
                overflowed = false;
            } else if let Some((n, at)) = resident_client::line::body_head(&buf) {
                // 带体的一行（行协议 `resident_client::line`）：紧跟着的 n 字节是这条命令的原样体，读完再交。
                use resident_client::line::BodyRead;
                let body = match resident_client::line::read_body(&mut rd, n).await {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!("inbound body read failed ({e}); stopping reader");
                        break;
                    }
                };
                if let BodyRead::Over(_) = body {
                    let id = sniff_id(&buf[at..(at + ID_SNIFF_BYTES).min(buf.len())])
                        .unwrap_or_default();
                    send(
                        &replies,
                        Frame::err(
                            &id,
                            crate::common::contract::malformed_said(&format!(
                                "request body over {} bytes, dropped whole",
                                resident_client::line::BODY_CAP.bytes
                            ))
                            .coded("line_too_long"),
                        ),
                    )
                    .await;
                } else if let BodyRead::Got(body) = body {
                    handle_line(
                        &buf[at..],
                        Some(body),
                        &replies,
                        &running,
                        &follows,
                        &given,
                        asks.conn(),
                    )
                    .await;
                }
            } else {
                handle_line(
                    &buf,
                    None,
                    &replies,
                    &running,
                    &follows,
                    &given,
                    asks.conn(),
                )
                .await;
            }
            buf.clear();
        }
    })
}

/// 处理一行。**任何失败都只回一条错误应答，绝不 panic、绝不结束读循环。**
async fn handle_line(
    raw: &[u8],
    body: Option<Vec<u8>>,
    replies: &mpsc::Sender<Frame>,
    running: &Running,
    follows: &crate::control::sessions::terminals::terminal_follow::Desk,
    given: &Given,
    asks: u64,
) {
    if raw.is_empty() {
        return; // 空行（含 CRLF 的裸 \r 之后）静默跳过
    }
    let mut req: Request = match serde_json::from_slice(raw) {
        Ok(r) => r,
        Err(e) => {
            // 坏 JSON 时 `id` 无从得知 —— 回空 id，客户端按「上一条没应答」超时处理。
            send(
                replies,
                Frame::err(
                    "",
                    crate::common::contract::malformed_said(&format!(
                        "request line is not JSON: {e}"
                    ))
                    .coded("bad_request"),
                ),
            )
            .await;
            return;
        }
    };
    // 发起方期限从收到这一行起算：减余量换成截止时刻，这条命令里装总期限的各处都收紧到它。
    req.until = caps::until_of(req.within_ms);
    req.body = body;
    // 信封带 `machine` ⇒ 这一问是问那台的：经那台的常驻流转过去（`control/feeds.rs::forward`），出口声明原样交那台、由它裁；
    //   本后端不认这条命令也不拦（认不认 · 形状对不对是连那台的客户端判）。撤单照本连接的 `id` 撤这一趟（转过去那一问随之撤；撤不动的照实回 `not_cancellable`，见 [`forward_with`]）。
    //   点名本机（`"<local>"`）⇒ 不经拨号，本后端就地答（同没带）。
    if req.machine.as_deref() == Some(cmd_wire::LOCAL) {
        req.machine = None;
    }
    if let Some(machine) = req.machine.clone() {
        // 那台的在看名单不转过去：交那台的名单台（本后端持有那台的常驻流，名单跟着它走、那台换连接照样带上），各条流的并起来报。
        if req.cmd == resident_client::watch::WATCH_CMD {
            match crate::wire::typed::take::<crate::wire::WatchAsk>(&req.args) {
                Err(f) => send(replies, f.into_reply(req.id, &req.cmd)).await,
                Ok(ask) => {
                    let answer = crate::control::feeds::watch_at(&machine, asks, ask);
                    let run = crate::wire::typed::answer_later::<crate::wire::conn::StreamWatch, _>(
                        async move { Ok(crate::wire::WatchReply { from: answer.await }) },
                    );
                    spawn_handler(
                        req,
                        replies.clone(),
                        running.clone(),
                        run,
                        None,
                        views::Plan::default(),
                    )
                    .await;
                }
            }
            return;
        }
        forward_with(req, replies, running, move |r| {
            crate::control::feeds::forward(machine, r)
        })
        .await;
        return;
    }
    // 出口的声明：开跑之前就解、就拒（认不出的格不静默放过）；成功的应答在回之前照它裁（`views.rs`，帧面与 CLI 面同一处）。
    let plan = match views::plan_of(&req) {
        Ok(p) => p,
        Err(f) => {
            send(replies, f.into_reply(req.id.clone(), &req.cmd)).await;
            return;
        }
    };
    match dispatch(req, replies, running, follows, given, asks) {
        Disposition::Done => {}
        Disposition::Reply(f) => send(replies, f).await,
        Disposition::SpawnData(req, run) => {
            spawn_handler(req, replies.clone(), running.clone(), run, None, plan).await
        }
        // ★ 同步阻塞处理器：进 `spawn_blocking` 的专用线程池，**不占 tokio worker**。
        //   `cancellable: false` —— `spawn_blocking` 起的活 abort 不了，说实话。
        Disposition::SpawnBlocking(req, run) => {
            // 取票在起跑之前：闸关了（进程在收场）⇒ 一个字节不动、回协议级 `shutting_down`。
            let Some(ticket) = drain::DRAIN.enter(format!("{}（id={}）", req.cmd, req.id)) else {
                send(
                    replies,
                    Frame::err(
                        &req.id,
                        Said::new(
                            drain::SHUTTING_DOWN,
                            copy_text("beInbound.drain.shuttingDown", &[]),
                        ),
                    ),
                )
                .await;
                return;
            };
            // 票两份共持（`drain::Ticket` 头注）：一份跟着阻塞闭包走（闭包跑完才放，外层被 abort 也照样数着），
            //   一份交给 `spawn_handler`，应答送进应答通道之后才放。
            let ticket = Arc::new(ticket);
            let held = ticket.clone();
            let fut = move |r: Request| async move {
                match tokio::task::spawn_blocking(move || {
                    let _ticket = held;
                    let _total = caps::install(&r);
                    run(r)
                })
                .await
                {
                    Ok(res) => res,
                    // 线程没回来（panic / 被取消）：句子说「程序出错」，那条 JoinError 进复制详情。
                    Err(e) => Err(crate::common::said::Said::new(
                        "handler_panicked",
                        copy_text("beInbound.handleLine.internal", &[]),
                    )
                    .and_raw(Some(&e.to_string()))),
                }
            };
            spawn_handler(
                req,
                replies.clone(),
                running.clone(),
                fut,
                Some(ticket),
                plan,
            )
            .await
        }
    }
}

/// 点名别台的那一问转过去（`run` 生产 ＝ `control::feeds::forward`）。
async fn forward_with<F, Fut>(
    req: Request,
    replies: &mpsc::Sender<Frame>,
    running: &Running,
    run: F,
) where
    F: FnOnce(Request) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Outcome> + Send,
{
    // 撤不撤得动照两边编进来的同一张表（客户端撤单也读它：`Offer::withdraw`）：撤不动的在本地也撤不动，
    //   `cancel` 回 `not_cancellable`、这一问留着等那台的最终应答，不先回一条 `cancelled`。
    let cancellable = !cmd_wire::shapes::UNCANCELLABLE.contains(&req.cmd.as_str());
    spawn_registered(
        req,
        replies.clone(),
        running.clone(),
        run,
        cancellable,
        None,
        views::Plan::default(),
    )
    .await
}

/// 一条命令**怎么跑**。
///
/// # 为什么是这个形状（U6b-3，据 D 审计重做）
///
/// 上一版 `dispatch` 是 `async fn`，纪律「处理器不许跑在读循环上」靠一条**扫分派臂文本**
/// 的机检钉。D 审计用三种**普通写法**把它绕过去了，全部 211 passed：
/// 尾随注释（`production_code` 只剥整行注释）· 同一条臂里既 `spawn_handler` 又就地 `.await` ·
/// 或模式 `"cancel" | "drain-everything" =>` 把白名单外的命令一起吞进白名单。
/// 而它们真的堵住了读循环 —— 实测「排在后面的 ping 永远收不到应答」。
///
/// 结论是审计给的：**别再往判据上加正则，让违规不可表示。**
/// `dispatch` 现在是**非 async** 的 ⇒ **分派臂里根本没有 `.await` 可写**。
/// 要跑活，只能交出一个 future 让调用方 spawn。
///
/// 三档的分工：
/// - [`Disposition::Done`]：已经在 `dispatch` 里**同步**做完了。非 async 意味着它做不了会阻塞的事。
/// - [`Disposition::Reply`]：立刻回这一帧，**由调用方 await 发送**（保住背压，不像 `try_send` 会丢）。
/// - [`Disposition::SpawnData`]：交给独立 task。绝大多数命令走这里。
#[expect(
    clippy::large_enum_variant,
    reason = "每条请求只造一个、在栈上当场拆开交走，不进集合也不跨 await 存着；装箱只多一次分配"
)]
enum Disposition {
    Done,
    Reply(Frame),
    /// 交给独立 task（`cancel` 能在 await 点打断）。失败可带 `data`。
    SpawnData(Request, DataHandler),
    /// **同步阻塞**的处理器（起进程、扫全库）。走 `tokio::task::spawn_blocking`。
    ///
    /// # 为什么必须与 [`Disposition::SpawnData`] 分开（D 设计审计 · 视角 A · P5）
    ///
    /// `launch` 的处理器是同步的，起 tmux 进程会真的阻塞。放在 `tokio::spawn` 上就是
    /// **占住一个 worker**；`main` 是裸 `#[tokio::main]`（worker 数 = 可用并行度），
    /// 单核机器（Pi 那一档，正是本后端的目标机型）上一条在跑的 `launch` 就会占住
    /// **唯一**的 worker —— 而 `writer_task`（出方向帧的唯一出口）和入方向 reader 都在
    /// 同一个 runtime 上。症状是「远端还活着但一句话不说」，极难归因
    /// （观测 watcher 在 `std::thread` 上，不受影响，所以看起来更像网络问题）。
    ///
    /// 分开还有第二个作用：`spawn_blocking` 起的活**abort 不了**。
    /// 这一档因此同时是「这条命令不可取消」的类型级声明，`cancel` 据此回 `not_cancellable`
    /// 而不是撒一条 `cancelled` 的谎。
    SpawnBlocking(Request, BlockingHandler),
}

/// 分派硬臂那几条的命令名：照各自那条命令的 `NAME`，不另写一份字面量。
mod arm {
    use crate::wire::typed::Command;
    use cmd_wire::Call;

    pub(super) const LOGIN_START: &str =
        <crate::faces::accounts::login_face::LoginStart as Command>::NAME;
    pub(super) const FILES_BROWSE: &str =
        <crate::faces::files::files_face::FilesBrowse as Command>::NAME;
    pub(super) const NEEDS_ASK: &str = <crate::control::sessions::asks::NeedsAsk as Command>::NAME;
    pub(super) const STREAM_WATCH: &str = <crate::wire::conn::StreamWatch as Command>::NAME;
    pub(super) const REMOTE_PROBE: &str = <crate::dial::probe::RemoteProbe as Command>::NAME;
    pub(super) const FILES_COPY: &str = <cmd_wire::files::FilesCopyReq as Call>::NAME;
    pub(super) const FILES_DELETE: &str = <cmd_wire::files::FilesDeleteReq as Call>::NAME;
    pub(super) const FILES_CHMOD: &str = <cmd_wire::files::FilesChmodReq as Call>::NAME;
    pub(super) const FILES_BATCH_RUN: &str =
        <cmd_wire::files::batch::FilesBatchRunReq as Call>::NAME;
    pub(super) const TRANSFER_COPY: &str =
        <cmd_wire::files::transfer::TransferCopyReq as Call>::NAME;
    pub(super) const CANCEL: &str = <crate::wire::conn::Cancel as Command>::NAME;
}

/// 命令表。**非 async —— 见 [`Disposition`]。**
fn dispatch(
    req: Request,
    replies: &mpsc::Sender<Frame>,
    running: &Running,
    follows: &crate::control::sessions::terminals::terminal_follow::Desk,
    given: &Given,
    asks: u64,
) -> Disposition {
    match req.cmd.as_str() {
        // 答题 hook 挂一条待答请求、阻塞等人答：挂的那条要跟着**本连接**走（hook 那一头走了就撤）⇒ 硬臂带上本连接的号；
        //   本体是真异步（等的是一个通道），`cancel` 能在那儿把它打断（打断 ＝ 不给决定，同连接断）。
        // 在 app 里登录一个号：作业跟着**本连接**走（连接断了就杀），作业自己收了推一帧 `changed {login}` 给本连接、敲需手动的铃
        //   （那一帧在 `faces::accounts::login_face::start` 里造：这里只交本连接的号与应答通道）。起子命令 ＋ 等它打印链接（有界）⇒ 阻塞档。
        arm::LOGIN_START => {
            let push = replies.clone();
            Disposition::SpawnBlocking(
                req,
                crate::wire::typed::answer_blocking::<
                    crate::faces::accounts::login_face::LoginStart,
                    _,
                >(move |r, _cx| {
                    crate::faces::accounts::login_face::start(&r, asks, push)
                }),
            )
        }
        // 正在看的目录：名单记在**本连接**名下（连接断了摘掉）⇒ 硬臂带上本连接的号；改 watch 要读盘 ⇒ 阻塞池。
        arm::FILES_BROWSE => Disposition::SpawnBlocking(
            req,
            crate::wire::typed::answer_blocking::<crate::faces::files::files_face::FilesBrowse, _>(
                move |r, _cx| crate::faces::files::files_face::browse(asks, r),
            ),
        ),
        arm::NEEDS_ASK => Disposition::SpawnData(
            req,
            crate::wire::typed::answer_async::<crate::control::sessions::asks::NeedsAsk, _, _>(
                move |r, _cx| async move {
                    Ok(crate::control::sessions::asks::ask(
                        asks,
                        r,
                        crate::history::history_annotations::auto_answer_of,
                    )
                    .await)
                },
            ),
        ),
        // 换名单要在读循环里当场生效（同一条流后面的帧照新名单走）⇒ 入参就地收、就地交给 watcher，只把等它答那一半交出去。
        arm::STREAM_WATCH => match crate::wire::typed::take::<crate::wire::WatchAsk>(&req.args) {
            Err(f) => Disposition::Reply(f.into_reply(req.id, &req.cmd)),
            Ok(ask) => {
                let answer = (given.watch.0)(ask);
                Disposition::SpawnData(
                    req,
                    crate::wire::typed::answer_later::<crate::wire::conn::StreamWatch, _>(
                        async move {
                            // watcher 已停（这条流正在收场）⇒ 没有可答的，回空。
                            Ok(crate::wire::WatchReply {
                                from: answer.await.unwrap_or_default(),
                            })
                        },
                    ),
                )
            }
        },
        // 测试连接：进度格走**本连接的应答通道**（不丢、与应答同序）⇒ 硬臂；
        //   本体照旧是真异步、`cancel` 能在 await 点打断（交给通用的 spawn 那一路登记）。
        arm::REMOTE_PROBE => {
            let tx = replies.clone();
            Disposition::SpawnData(
                req,
                crate::wire::typed::answer_async::<crate::dial::probe::RemoteProbe, _, _>(
                    move |r, cx| async move {
                        crate::dial::probe::answer_probe(&r, cx.until, &tx)
                            .await
                            .map_err(crate::wire::typed::of_fail_with(
                                crate::dial::probe::ProbeErr::Failed,
                            ))
                    },
                ),
            )
        }
        // 终端实时预览三条：要碰**本连接的订阅票表**与应答通道（画面帧走应答通道）⇒ 同一档硬臂。
        //   订上那一下要起几个 tmux（名单 · 版本 · 控制模式客户端）⇒ 异步档里挪进阻塞线程池、带一份票表过去；
        //   回执与退订是就地做完的记账。
        //   订不上 ⇒ 失败应答带 `data: {live}`（实时那一格落在「只能快照」还是「停了」，判在 `terminal_follow::live_after_refusal`）。
        crate::control::sessions::terminals::terminal_follow::FOLLOW => {
            let desk = follows.clone();
            Disposition::SpawnData(
                req,
                crate::wire::typed::answer_async::<
                    crate::control::sessions::terminals::terminal_follow::TerminalFollow,
                    _,
                    _,
                >(move |r, cx| async move {
                    desk.follow_off_worker(r, cx.tz).await.map_err(
                        crate::control::sessions::terminals::terminal_follow::FollowErr::of,
                    )
                }),
            )
        }
        crate::control::sessions::terminals::terminal_follow::FOLLOW_ACK
        | crate::control::sessions::terminals::terminal_follow::UNFOLLOW => {
            Disposition::Reply(follows.answer_wire(&req.cmd, &req.id, &req.args, &req.tz))
        }
        // 同一台上一组一条那三条：带票的那一组的进度走**本连接的应答通道**（`files-batch` 帧）⇒ 先挂上本连接听那张票，
        //   本体照旧是命令表里那一行（文件管理写面那一档，CLI 面同一份；CLI 面没有人听，不发进度）。
        //   本机后端代窗口跑的那一组（`files-batch-run`）同样挂本连接听窗口那张票：帧由 `batch_run` 按那张票记进 `batch_book`。
        arm::FILES_COPY | arm::FILES_DELETE | arm::FILES_CHMOD | arm::FILES_BATCH_RUN => {
            listened(req, replies, |req| by_registry(req, given))
        }
        // 两台之间复制一组：同上一臂挂本连接听票；本体在阻塞线程上（连两台 ＋ 逐个文件搬），写本机暂存经分派这一层造的写句柄。
        arm::TRANSFER_COPY => listened(req, replies, |req| {
            #[expect(
                clippy::disallowed_methods,
                reason = "文件管理写句柄只在分派那一层造：两台之间复制一组写本机暂存，句柄只活这一趟"
            )]
            let face = crate::platform::fs::Face::issue();
            Disposition::SpawnBlocking(
                req,
                crate::wire::typed::answer_blocking::<
                    crate::control::files::transfer_copy::TransferCopy,
                    _,
                >(move |req, cx| {
                    crate::control::files::transfer_copy::run(face, req, cx)
                }),
            )
        }),
        arm::CANCEL => {
            let target = match crate::wire::typed::take::<crate::wire::conn::CancelReq>(&req.args) {
                Ok(c) => c.target,
                Err(f) => return Disposition::Reply(f.into_reply(req.id, &req.cmd)),
            };
            // ★ **不可取消的命令要说实话，不许回一条撒谎的 `cancelled`。**
            //
            // D 设计审计（视角 A · P4）实测出的谎：`launch` 的处理器是**同步阻塞**的，
            // `AbortHandle::abort()` 只在 await 点生效，对 `spawn_blocking` 起的活更是空操作
            // ⇒ 客户端收到 `Cancelled`、`CallError::Cancelled`，而**远端的 tmux 会话照样建出来、
            // 载荷照样键入**。那不是措辞问题，是控制面在骗调用方。
            //
            // 处置：登记表记住每条命令可不可取消；不可取消的**留在表里**（它还在跑），
            // 回一条 `not_cancellable`，让调用方知道「这条停不下来，去查它的最终应答」。
            let handle = {
                let mut g = lock(running);
                match g.get(&target) {
                    Some(f) if !f.cancellable => None,
                    _ => g.remove(&target),
                }
            };
            if handle.is_none() && lock(running).contains_key(&target) {
                replies
                    .try_send(Frame::err(
                        &req.id,
                        Said::new(
                            "not_cancellable",
                            copy_text("beInbound.dispatch.cannotCancel", &[]),
                        ),
                    ))
                    .discard(Why::Backpressure);
                return Disposition::Done;
            }
            if let Some(h) = handle {
                h.abort.abort();
                // ★ `cancel` 的应答一律 `try_send`，**绝不 await**。
                //
                // 它被放进 `MAY_RUN_INLINE` 的理由原本写的是"纯 map 操作，不阻塞"——
                // 那是错的：它要 `send(...).await` 两次。D 审计实测应答通道满时
                // `dispatch` 300ms 都回不来，读循环整个停摆 ⇒ **后面的 cancel 连解析都轮不到**。
                //
                // 那是**控制面被数据面背压堵死**的优先级反转，恰好是"给应答开独立通道"
                // 想解决的那件事。丢一条 cancel 应答，远比堵死读循环便宜。
                replies
                    .try_send(Frame::Cancelled(crate::wire::Cancelled { id: target }))
                    .discard(Why::Backpressure);
            }
            // 取消一个不存在的 id 是幂等的、不是错误。
            replies
                .try_send(Frame::ok(&req.id))
                .discard(Why::Backpressure);
            Disposition::Done
        }
        // U8a-2d：其余命令**一律查注册表**，不再是一串手写臂。
        //
        // 不扫分派臂的**文本**（按缩进切，既对 rustfmt 脆，又只能事后比对）：
        // 名字与处理器绑在**同一个值**里 ⇒ 「声明了却不接」「接了却不声明」
        // 在注册表这一侧不可表示；`hello.commands` 也从注册表派生（[`command_names`]），没有第二份名单。
        _ => by_registry(req, given),
    }
}

/// 其余命令一律查注册表（`dispatch` 的最后一臂；带进度的那三条挂好听的人之后也走这里）。
fn by_registry(req: Request, given: &Given) -> Disposition {
    let other = req.cmd.as_str();
    match lookup(other) {
        // 只收本端的命令（写这一端独有的 ④）在经小中继进来的连接（别台）上：一个字节不动。
        Some(spec) if spec.local_only && given.via_attach => Disposition::Reply(Frame::err(
            &req.id,
            Said::new(LOCAL_ONLY, copy_text("beInbound.dispatch.localOnly", &[])),
        )),
        Some(spec) => match spec::invoke(spec.run, &hands(Some(&given.own))) {
            Some(spec::Prepared::Async(f)) => Disposition::SpawnData(req, f),
            Some(spec::Prepared::Blocking(f)) => Disposition::SpawnBlocking(req, f),
            // `cancel` 在上面那条硬臂里处理完了，走不到这儿。
            None => Disposition::Reply(Frame::err(
                &req.id,
                Said::new(
                    cmd_wire::UNKNOWN_COMMAND,
                    copy_text("beInbound.dispatch.unhandled", &[("other", other)]),
                ),
            )),
        },
        // 编进来却关着 ⇒ `feature_off`；谁都没登 ⇒ `unknown_command`（运行时全集：编进来的 ＋ 绑定进来的）。
        None => Disposition::Reply(Frame::err(&req.id, not_here(other, registry::all()))),
    }
}

/// `files-copy` · `files-delete` · `files-chmod` · `files-batch-run` · `transfer-copy`：入参里带了票 ⇒ 本连接听那张票的进度（按变更合并：堵住时只留最新那一格），
/// 这一问答完就不听了（重连带同一张票再问的那一条连接自己再挂一次）。
fn listened(
    req: Request,
    replies: &mpsc::Sender<Frame>,
    make: impl FnOnce(Request) -> Disposition,
) -> Disposition {
    let ear = req.args.get("ticket").and_then(|t| t.as_str()).map(|t| {
        let (tx, mut rx) = tokio::sync::watch::channel::<Option<Frame>>(None);
        let out = replies.clone();
        tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                let f = rx.borrow_and_update().clone();
                if let Some(f) = f {
                    if out.send(f).await.is_err() {
                        break;
                    }
                }
            }
        });
        crate::common::batch_book::listen(
            t,
            Box::new(move |p| {
                tx.send_replace(Some(Frame::FilesBatch(p.into())));
            }),
        )
    });
    // 听的那一位跟着处理器走、处理器跑完才放：阻塞档进闭包，异步档进返回的 future（两档一样）。
    match make(req) {
        Disposition::SpawnBlocking(req, run) => Disposition::SpawnBlocking(
            req,
            Box::new(move |r: Request| {
                let out = run(r);
                drop(ear);
                out
            }),
        ),
        Disposition::SpawnData(req, run) => Disposition::SpawnData(
            req,
            Box::new(move |r: Request| {
                let fut = run(r);
                Box::pin(async move {
                    let out = fut.await;
                    drop(ear);
                    out
                })
            }),
        ),
        other => other,
    }
}

/// 分派那一层手里的能力（[`spec::Hands`]）：写句柄由调用方递（没有 ⇒ `None`）；文件管理面 · 枢纽问这台自己那一跳是这台的单例，只在这里装。
pub(crate) fn hands(own: Option<&crate::platform::Own>) -> spec::Hands<'_> {
    spec::Hands {
        own,
        files: &LocalFiles,
        hub: doors::hub_here,
    }
}

/// 登记处：一个功能一份（每份一个 `FEATURE`），`registry::FEATURES` 列全；编进来的全部命令 ＝ `registry::commands_in(FEATURES)`。
pub(crate) mod registry;

/// 这台此刻接的命令：开着的插件登的（`dispatch` 从它查，`hello` 的 `commands` / `unavailable` · CLI 面 · `--commands` 从它派生）。
pub(crate) fn live() -> impl Iterator<Item = &'static CommandSpec> {
    registry::commands_in(registry::on())
}

fn lookup(name: &str) -> Option<&'static CommandSpec> {
    live().find(|s| s.name == name)
}

/// 把一条命令交给独立 task 跑，并登记它的取消句柄。
///
/// 登记与摘除都在这里，处理器本身不用管取消 —— 取消靠 `AbortHandle`，
/// 处理器在任何 await 点被打断。
///
/// `ticket`：阻塞那一档（`SpawnBlocking`）的退出票 —— 有它 ⇔ 这条取消不了（`cancel` 回 `not_cancellable`）。
/// 监督 task 握着它，等这条的最终应答（或 panic 那一条）送进应答通道之后才放。
async fn spawn_handler<F, Fut>(
    req: Request,
    replies: mpsc::Sender<Frame>,
    running: Running,
    f: F,
    ticket: Option<Arc<drain::Ticket>>,
    plan: views::Plan,
) where
    F: FnOnce(Request) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Outcome> + Send,
{
    let cancellable = ticket.is_none();
    spawn_registered(req, replies, running, f, cancellable, ticket, plan).await
}

/// [`spawn_handler`] 的本体：`cancellable` 另给（转给别台那一问没有退出票，撤不撤得动照撤不动名单，[`forward_with`]）。
async fn spawn_registered<F, Fut>(
    req: Request,
    replies: mpsc::Sender<Frame>,
    running: Running,
    f: F,
    cancellable: bool,
    ticket: Option<Arc<drain::Ticket>>,
    plan: views::Plan,
) where
    F: FnOnce(Request) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Outcome> + Send,
{
    let id = req.id.clone();
    let cmd = req.cmd.clone();

    // ── ★ 拒重复 `id` ─────────────────────────────────────────────────────
    //
    // 旧版直接 `insert` 覆盖。D 审计实测两个后果，都很难被客户端发现：
    // ① 前一条命令的 `AbortHandle` 丢了 ⇒ **永远取消不掉**，而再发一次 cancel 照样回
    //    `ok:true`（"取消不存在的 id 是幂等的"这条规则把它盖住了）；
    // ② 先跑完的那条在 `remove(&id)` 时**把另一条的句柄摘了**。
    //
    // 文档把唯一性推给客户端（"谁生成谁负责唯一"），但后端侧对违约的反应是
    // **静默产生不可取消的僵尸任务 + 回一条看起来成功的应答** —— 那不是客户端的错能兜住的。
    // 现在明确拒绝。
    // 锁只在这一个语句里活着 —— **绝不跨 await**（那会让整个 future 变成 !Send）。
    // 检查与下面的登记之间没有并发：`dispatch` 只在**单一读循环** task 上跑。
    if lock(&running).contains_key(&id) {
        send(
            &replies,
            Frame::err(
                &id,
                crate::common::contract::malformed_said("a command with this id is still running")
                    .coded("duplicate_id"),
            ),
        )
        .await;
        return;
    }

    // ── ★ 登记闸门：task 起来但**不许开跑**，直到句柄登记完成 ────────────────
    //
    // 旧版先 `spawn` 后 `insert`。生产是 multi_thread runtime，task 可以在 `insert`
    // 之前就跑完它自己的 `remove` ⇒ 那条 `insert` 把一个**已完成任务的空壳句柄**
    // 永久留在表里。D 审计实测：20 000 条命令全部回完应答后，表里还剩 **1964 个句柄**。
    //
    // 后果不止泄漏 —— 空壳让 `cancel` **撒谎**：对一条早就成功回过 `ok` 的命令
    // 发 cancel，会收到一条 `cancelled`，客户端把它记成"被取消了"。
    let (gate_tx, gate_rx) = tokio::sync::oneshot::channel::<()>();
    let id_for_task = id.clone();
    let running_for_task = running.clone();
    let id_sup = id.clone();
    let running_sup = running.clone();
    let replies_sup = replies.clone();
    let task = tokio::spawn(async move {
        gate_rx.await.discard(Why::Signal);
        let frame = match f(req).await {
            Ok(a) => Frame::Reply(crate::wire::Reply {
                id: id_for_task.clone(),
                ok: true,
                code: None,
                said: None,
                detail: None,
                data: plan.apply(a.data),
                body: a.body,
            }),
            Err(f) => f.into_reply(id_for_task.clone(), &cmd),
        };
        // 先摘登记再回应答：反过来的话，客户端收到应答后立刻发 cancel，
        // 可能命中一个已经跑完但还没摘掉的句柄，白 abort 一个空壳。
        lock(&running_for_task).remove(&id_for_task);
        replies.send(frame).await.discard(Why::PeerGone);
    });
    let abort = task.abort_handle();

    // ★ 监督 task：**处理器 panic 不许让客户端永远挂着。**
    //
    // 上面那个 task 里 `remove` 与 `send` 都在 `f(req).await` **之后**，panic 时两句
    // 都不执行 ⇒ 客户端等不到任何应答、登记表泄漏一个句柄。今天只有 `ping` 所以不可达，
    // 但本文件的定位就是「后面每条命令都骑上来的骨架」，U6b-3 接第一条真业务命令就活了。
    // 而模块头注写的是「任何失败都只回一条错误应答」。
    //
    // 用监督而不是 `catch_unwind`：后者要 `futures_util`，不值得为这个加一个依赖。
    // 监督还顺带兜住被 `cancel` abort 时的登记泄漏（`remove` 是幂等的）。
    tokio::spawn(async move {
        let outcome = task.await;
        lock(&running_sup).remove(&id_sup);
        if outcome.as_ref().is_err_and(|e| e.is_panic()) {
            replies_sup
                .send(Frame::err(
                    &id_sup,
                    Said::new("handler_panicked", copy_text("reason.code.bug", &[])),
                ))
                .await
                .discard(Why::PeerGone);
        }
        // 被 abort（= cancel 生效）时什么都不补：`Cancelled` 已经发过了。
        // 最终应答已送进应答通道（上面那个 task 送完才完成，或上一句补的那一条）⇒ 这才放票。
        drop(ticket);
    });

    lock(&running).insert(id, InFlight { abort, cancellable });
    gate_tx.send(()).discard(Why::Signal); // 登记落地之后才放行
}

/// 拿 `running` 的锁。**毒化了也继续用。**
///
/// 三处旧版写的是 `.expect("running 表被毒化")`。D 审计确认今天毒化不了
/// （临界区都是语句级、不跨 await），但一旦哪天有人在里面多写一句会 panic 的东西，
/// **读循环 task 会直接死，而且没有任何协议层信号** —— `main` 只 `abort()` 那个
/// JoinHandle、从不 `await` 它，只有默认 panic hook 往 stderr 打一行。
///
/// 这张表丢一致性无所谓（最坏是某条命令取消不掉），**读循环活着更重要**。
fn lock(
    m: &Mutex<HashMap<String, InFlight>>,
) -> std::sync::MutexGuard<'_, HashMap<String, InFlight>> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 发一帧应答。通道满 ⇒ 记一条 warn 就算了。
///
/// **不用 `try_send` 丢弃**：应答通道是独立的小通道（见 [`REPLY_CHANNEL_CAPACITY`]），
/// 它满意味着客户端连应答都读不过来，这时候阻塞住入方向**正是想要的**——
/// 让背压顶回去，而不是把应答丢掉让客户端空等。
async fn send(replies: &mpsc::Sender<Frame>, frame: Frame) {
    if replies.send(frame).await.is_err() {
        tracing::debug!("reply channel closed; client gone");
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/stream/inbound_tests.rs"]
mod tests;

// 带票的进度跟着处理器活 · 转给别台那一问撤不撤得动。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/inbound_hold_tests.rs"]
mod hold_tests;

#[cfg(test)]
#[path = "../../../../tests/backend/screens/gap_tests.rs"]
mod gap_tests;

// 阻塞档命令的总期限：信封里的发起方期限 · 后端登记的上限。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/caps_tests.rs"]
mod caps_tests;

// 机器 · 链路 · 总线 · 别名那几张表：壳读的回包线上字节 · 入参按类型收。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/machine_family_tests.rs"]
mod machine_family_tests;

// 退出排空的判据（闸本体 · 真子进程 ＋ 真信号 · 接线）。
// 〔p3q 门禁 winchk-backend 红后补〕判据里用了 `std::os::unix` / `libc::kill` / FIFO —— 只在 unix 上编；Windows 那一形的排空没量。
#[cfg(all(test, unix))]
#[path = "../../../../tests/backend/stream/drain_tests.rs"]
mod drain_tests;

// 文件管理那三扇门（住 `faces/files/`）的行为判据里要问编进来的命令 · 主包那几条判据要借的问法：挂在命令那一层。
// 写面与上传提交：问法走命令那一层的解码（`wire::typed::take`）与门、删会话递适配层的窄口。
#[cfg(test)]
#[path = "../../../../tests/backend/files/commit_tests.rs"]
mod commit_tests;
#[cfg(test)]
#[path = "../../../../tests/backend/files/write_tests.rs"]
pub(crate) mod write_tests;
// 读族各条的码表（照登记行）。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/files_codes_tests.rs"]
mod files_codes_tests;

// 功能之间的边登满：要读编进来的 `FEATURES`。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/feature_edges_guard.rs"]
pub(crate) mod feature_edges_guard;
// 常驻 `ccm` 的功能地图照 `FEATURES` 现打 · 各功能登的 skill。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/skill_map_tests.rs"]
mod skill_map_tests;

/// 结构性机检：不测行为，测「代码的形状不许变回去」。
///
/// # 两条约束是**编译期不可表示**的，不靠扫文本
///
/// 扫文本的机检（比较 `main.rs` 里两个字符串的字节位置 · 扫 `dispatch` 的分派臂文本）
/// 会被普通重构击穿（一次函数抽取 · 尾随注释 / 同臂混用 / 或模式）：
/// - Hello 顺序 ⇒ [`crate::wire::HelloFlushed`] 见证（拿不到就调不了 `spawn`）；
/// - 处理器不许跑在读循环上 ⇒ `dispatch` **非 async**，分派臂里没有 `.await` 可写。
///
/// **别往判据上加正则，让违规不可表示。**
#[cfg(test)]
#[path = "../../../../tests/backend/stream/inbound_structure_guards.rs"]
mod structure_guards;

// 关了的插件的命令：分派回 `feature_off` 与那一句。
#[cfg(test)]
#[path = "../../../../tests/backend/stream/feature_off_tests.rs"]
mod feature_off_tests;
