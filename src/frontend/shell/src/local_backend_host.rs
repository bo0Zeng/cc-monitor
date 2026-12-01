//! P2s（定框 `C8`）：**本机后端的生命周期** —— 起 / 停 / 状态。
//!
//! 违反此约束见 `src/doc/INVARIANTS.md` § 48（本机常驻后端的宿主三条：门由内核给 · 不留僵尸 · 测试隔离用户 tmux；照「修改本文档」第 2 条补的反指）。
//!
//! # 为什么它不住 `lib.rs`
//!
//! ⚠ **本段刻意不把那个宏的名字连着 `!` 写全** —— `parity_ledger` 的命令清单解析器取的是
//! `lib.rs` 里**第一处**那个字面量，散文里写全会被它当成清单去解析（实测：只解析出 1 条命令）。
//! 这已经是第二次被自己的散文绊到（另一次是位置比较判据扫 `rfind` 带括号那个）。
//!
//! `backend_status` 是 `#[tauri::command]`，而 tauri 的 IPC 命令清单宏会把命令的辅助宏
//! **`use` 回它所在的那个模块** ⇒ 命令与 `generate_handler!` 同住一个模块必然重名冲突
//! （实测 `E0255: __cmd__backend_status is defined multiple times / reimported here`）。
//! 仓里每条命令都写成 `模块::名字`，正是这个缘故。**这是结构性理由，不是嫌 `lib.rs` 长。**
//!
//! # 它与 `local_backend.rs` 的分工
//!
//! 那边是**平台无关的监护机制**（起、看住、判死、重起）。这边是**宿主知识**：
//! 落点目录在哪、当前 arch 是什么、平台怎么置可执行位、句柄存哪。
//! **`backend-split` 的 C10**〔用 08-01〕要求前者不认识后者，所以两边不能合并。
//!
//! ⚠ **编号在跨工作区之间会撞**：`control-parity` 也有一条 C10，讲的是**单 exe 内嵌自释放**
//! （完全不同的事）。一次补审就是因为只读了后者的定框，把这里的引用判成了「引错 charter」。
//! ⇒ 代码里引 charter **一律带工作区名**，裸编号在几个月后没人分得清指哪一条。

use crate::detail::Shell as _;
use crate::local_backend::{self, Resolved, SuperviseHandle};
use copy_core::copy_text;
use copy_core::said::Said;
use copy_core::{Discard, Why};

/// F05a：本机后端监护句柄。存起来是为了退出前按策略 `stop()`（`C8`）。
///
/// ⚠ **P2s 把它从 `OnceLock` 换成了 `Mutex<Option<_>>`，理由是结构性的**：
/// `SuperviseHandle::stop()` 把 `stopping` 永久置位、并杀掉当前子进程 ⇒ **那个句柄之后就是死的**，
/// 再起必须换一个新的。`OnceLock` 写一次就锁死 ⇒ 有「停」就不可能有「再起」，
/// 而 `C8`② 要的正是「起 / 停 / 状态」三件。
pub static LOCAL_BACKEND: std::sync::Mutex<Option<SuperviseHandle>> = std::sync::Mutex::new(None);

/// 起 / 停本机后端**串行**的那一把锁：一趟起或停从头到尾攥着它（「查有没有 → 起 → 存句柄」之间不许开窗口，
/// 理由见 [`start_local_backend`] 头注）。句柄表（[`LOCAL_BACKEND`] · [`DETACHED`]）只在读写那一下拿 ⇒
/// 查状态（`backend_status`）与退出那一臂不会被一趟几十秒的起 / 停挡住。锁序：本锁 → `LOCAL_BACKEND` → `DETACHED`。
static LIFECYCLE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 起本机后端的结局 —— **三态，不是两态**〔D 阶段补审 08-11 新增，A6〕。
///
/// 原来三种结局全塞在 `Resolved` 里：`Found` 与两种 `Missing`（「已经在跑」与「起不来」）。
/// 而 `backend_control::backend_start` 把 `Missing{reason}` 当 `Ok(reason)` 返回
/// ⇒ 「没内嵌后端」「释放失败」「已经在跑」三种完全不同的结局在前端**都走 `console.info`**，
/// **一个 toast 都不弹**（补审 A6）。
///
/// 要分开就得在类型上分开 —— 靠 `reason` 字符串去猜是哪一种，是下一个人一定会写错的东西。
pub enum StartOutcome {
    /// 起来了。
    Started(std::path::PathBuf),
    /// 已经在跑（`C8`①）—— **不是失败**。
    AlreadyRunning,
    /// 起不来：没内嵌 / 释放失败。
    /// `reason` 是给人看的那一句 ＋ 复制详情（下层原话在详情里，不在句子里）。
    Failed {
        reason: Said,
        looked_at: Vec<std::path::PathBuf>,
    },
}

impl StartOutcome {
    /// 起不来那一支的两个字段。`None` = 这一次不是「从来没起来」。
    ///
    /// # ⚠ 这里为什么写 `Self::` 而不是把类型名写全（别改回去）
    ///
    /// 同文件那条 [`tests::the_user_actionable_start_failures_all_reach_the_user`] 的第 ① 格
    /// 数的是**字面** `StartOutcome::Failed {`，它的分母自称是「**失败的构造点**」——
    /// 而**解构与构造在 Rust 里长得一模一样**。
    /// 照那个写法写这一处，那把尺子会多数出一处**不需要分档的东西**，
    /// 而它红出来的诊断（「新增一处失败就要给它分档」）**是假的**
    /// —— 本文件逐字记过：「假诊断比不红更贵：它把人引到错的地方」。
    /// ⇒ 这一处写 `Self::`：同一件事，而那把尺子的分母仍然只装构造点。
    fn failure(&self) -> Option<(&str, &[std::path::PathBuf])> {
        match self {
            Self::Failed { reason, looked_at } => {
                Some((reason.said.as_str(), looked_at.as_slice()))
            }
            Self::Started(_) | Self::AlreadyRunning => None,
        }
    }
}

// ══════════════════════════════════════════════════════════════════════════
// 常驻那条路 —— **真脱离 · 一个监听口 · 起时认得出已有实例**
//
// 这一段全部住在**宿主知识层**，理由是硬的（现打）：
// `process_group(0)` 来自 `std::os::unix::process::CommandExt`，而 `std::os::unix`
// 在 `platform_home_guard.rs::platform_forms_live_only_at_home` 的禁针里
// ⇒ **写进 `backend/` 当场红**（壳里平台形态只许住 `platform/`，没有例外表）。
// ⇒ 落点只能是这里，形状照 `platform::fs::make_executable` 那个**注入**先例。
// ══════════════════════════════════════════════════════════════════════════

//
// 那是止血，它自己的头注逐字写着终局：
// 「正确形状是 `spawn_managed(bin, args, ConsolePolicy, Lifetime, StderrSink)` ……
//   本函数是那个枚举的 `Hidden` 分支**提前落一处**，代价写明：`backend/` 这一侧因此
//   多了一条 `crate::local_backend_host::` 的反向边（A3 落地时它会被换成注入参数，
//   和 `make_executable` 一样）。」
//
// ⇒ 今天就是那一天：`ConsolePolicy::Hidden` 住 `spawn_managed.rs`，
// 那条反向边换成了 `local_backend::supervise_with_stdio` 的 `spawn` 注入参数。
// ⚠ 那条止血头注里的另一句也一起搬过去了，一个字没丢：
// **别把 `Hidden` 铺到 `platform/terminal.rs::launch_powershell_window` 头上** —— 它是 `NewVisible`。
// ═══════════════════════════════════════════════════════════════════════════

/// 握手那一行（hello / attach 应答）的字节上限：与连远端常驻后端那一侧是同两行，同一个 `Cap`（`resident_client::attach`，
/// 拒收＋回错：不静默截断成一行「看起来对」的 JSON）。这条连接的对端是**同机任何进程**，不是我们自己的子进程，不能假设它讲道理。
use resident_client::attach::HANDSHAKE_LINE_CAP;

/// backend 那侧收「你是常驻的那一个」的 env 名（值 `1`）。听哪个套接字不交：按家算（`relay_route_core::listen_socket_for`），
/// 两边同一个函数。
///
/// ⚠ **跨 crate 字面量**：backend 那边是 `src/backend/platform/child_env.rs::RESIDENT`。
/// 两边漂了**不会报错** —— 起出来的后端会当成「没设」而走 stdio 那条路，
/// 于是宿主等在一个永远不会有人绑的套接字上，日志里只有一句「断开」。
/// 由 `the_listen_env_names_are_the_same_string_on_both_sides` 逐字对拍。
pub(crate) const RESIDENT_ENV: &str = "CCM_RESIDENT";

/// 关掉「脱离」的逃生口。**存在的理由不是好心，是判据**：
/// 要有一格「起的时候**没走**脱离那条路 ⇒ `detached` 必须为假」的**负例**，
/// 而没有这个开关，那一支在 Linux 上永远走不到 —— 那正是「只有正例的测试永远绿」那一形。
pub const NO_DETACH_ENV: &str = "CCM_NO_DETACH";

/// 在听的那一位的 pid：连它的套接字、内核报的对端（不靠盘上的记录）。问不到 ⇒ 0（不知道）。
fn listener_pid(sock: &std::path::Path) -> u32 {
    own_chan::connect_blocking(sock)
        .and_then(|s| s.peer_pid())
        .unwrap_or(0)
}

/// 一条 hello 行的裁决。**纯函数**，所以三张脸都测得到。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HelloVerdict {
    /// 是我们的后端：build_id 与宿主交给它的那几格（中转口 · 家）都对得上。
    Ours,
    /// 有人在听，但**不是**我们要找的那个（另一份构建 · 另一个家）。带上说得清的理由。
    Stranger(String),
}

/// 判那一行 hello。
///
/// ⚠ **连得上只说明「有一个后端在听」，不说明它是我们要的那一版、住我们这个家。**
/// ⇒ 连上去**先读 hello 比对**，对不上就出声并拒绝，**不许静默复用**
/// （`P2t §1` 第 3 问「陈旧端点怎么识别」问的正是这一格）。
///
/// 第三项：`want_env` = 这一趟要交给后端的那份环境；其中名在 [`HANDED_ENVS`] 的那几格必须与 hello 的
/// `host_env`（后端原样回显它被交的那几格）**两向相等** —— 其中 `CCM_DATA_DIR` 那一格就是「它住哪个家」：
/// 套接字虽按家算，接上另一个家的后端就会把凭据与历史注解写进那个家（两向比是兜底）。
///
/// 第二项：`want_build` = 「我这一版」（`byte_table::my_backend_id`）。`None`（手上没带后端字节）⇒ 不比 build、
/// 照那台报的接（没有对照物，比了也只是拿一个不存在的值去拒人）；家与中转口那几格照比。
pub(crate) fn hello_verdict(
    line: &str,
    want_build: Option<&str>,
    want_env: &[(String, String)],
) -> HelloVerdict {
    if cmd_wire::frame::kind_of(line).is_err() {
        return HelloVerdict::Stranger(copy_text(
            "rsLocalBackendHost.hello.notBackendLine",
            &[("bytes", &(line.len()).to_string())],
        ));
    }
    let Some(cmd_wire::frame::HelloHead { build_id, .. }) = cmd_wire::frame::HelloHead::of(line)
    else {
        return HelloVerdict::Stranger(
            copy_text("rsLocalBackendHost.hello.notBackend", &[]).into(),
        );
    };
    if let Some(ours) = want_build.filter(|w| build_id != *w) {
        return HelloVerdict::Stranger(copy_text(
            "rsLocalBackendHost.hello.buildMismatch",
            &[
                ("theirs", &build_id.to_string()),
                ("ours", &ours.to_string()),
            ],
        ));
    }
    // 它看哪个 Claude 目录不比：那是那台后端自己解析的（门牌按家算，与 Claude 目录无关）。
    if let Some(why) = host_env_mismatch(line, want_env) {
        return HelloVerdict::Stranger(why);
    }
    HelloVerdict::Ours
}

/// 起本机后端时交给它、且它会在 hello 里原样回显的那几格环境的**名字**（后端那一侧 `wire::HOST_ECHO_ENVS`，
/// 两向对拍）：中转端口 · 家（只在隔离跑、设了 `CCM_DATA_DIR` 时才有这一格）。
/// 凭据与历史注解的位置不交：那台后端按家自己推（位置只跟着家走）。
pub(crate) const HANDED_ENVS: [&str; 2] = ["CCM_RELAY_PORT", crate::config::DATA_DIR_ENV];

/// hello 的 `host_env` 与这一趟要交的那几格（名在 [`HANDED_ENVS`] 的）两向比；不等 ⇒ 一句点名哪一格、两边各是什么的话。
/// hello 里没有 `host_env`（旧后端 / 一格都没被交）⇒ 当空表比。**纯函数**。
fn host_env_mismatch(line: &str, want_env: &[(String, String)]) -> Option<String> {
    let theirs: std::collections::BTreeMap<String, String> =
        serde_json::from_str::<serde_json::Value>(line.trim())
            .ok()
            .and_then(|v| v.get("host_env").and_then(|h| h.as_object()).cloned())
            .map(|m| {
                m.into_iter()
                    .filter_map(|(k, v)| Some((k, v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
    let ours: std::collections::BTreeMap<String, String> = want_env
        .iter()
        .filter(|(k, _)| HANDED_ENVS.contains(&k.as_str()))
        .cloned()
        .collect();
    if theirs == ours {
        return None;
    }
    let say = |m: &std::collections::BTreeMap<String, String>, k: &str| {
        m.get(k)
            .cloned()
            .unwrap_or_else(|| copy_text("hostKey.compare.none", &[]))
    };
    let diffs: Vec<String> = HANDED_ENVS
        .iter()
        .filter(|k| theirs.get(**k) != ours.get(**k))
        .map(|k| {
            copy_text(
                "rsLocalBackendHost.dataDir.slot",
                &[
                    ("name", &k.to_string()),
                    ("theirs", &say(&theirs, k)),
                    ("ours", &say(&ours, k)),
                ],
            )
        })
        .collect();
    Some(copy_text(
        "rsLocalBackendHost.dataDir.otherDataDir",
        &[("diffs", &diffs.join(&copy_text("kit.text.sep", &[])))],
    ))
}

/// 探那个套接字上有没有一个**我们的** backend。
pub(crate) enum Probe {
    /// 没人在听。
    Nobody,
    /// 是我们的那个。把连接与它的 hello 行原样交出来（**别再连第二次** ——
    /// 第二次连的可能已经是另一个进程了）。
    Ours(own_chan::BlockingStream, String),
    /// 有人占着，但不是我们的。**出声**。
    Stranger(Said),
}

/// 一次握手的读写期限。
///
/// 它**不是定时器**：`SO_RCVTIMEO`/`SO_SNDTIMEO` 说的是「**这一次**阻塞的读写最多等多久」，
/// 有字节就立刻返回、没字节就报错返回，不让任何线程自己醒来、不驱动任何循环。
/// 值给 3 秒：对端**就在本机**，一行 ~1 KB 的 hello 是微秒级的事；
/// 3 秒比它高五六个量级，而它同时保证「起 monitor 时不会被一个哑的后端卡住」。
const HANDSHAKE_DEADLINE: std::time::Duration = std::time::Duration::from_millis(3_000);

fn probe_listen_socket(sock_path: &std::path::Path, want_env: &[(String, String)]) -> Probe {
    let sock = match own_chan::connect_blocking(sock_path) {
        Ok(s) => s,
        // 文件不在 / 拒连 = 没人在听。这是**最常见**的那一格（第一次起 monitor）。
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Probe::Nobody
        }
        // 别的（不归本人 · 路径坏了）：不是「没人」—— 起一个也抢不到那个家，出声。
        Err(e) => {
            return Probe::Stranger(Said::with_raw(
                copy_text(
                    "rsLocalBackendHost.probe.cannotConnect",
                    &[
                        ("path", &sock_path.display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            ))
        }
    };
    if let Err(e) = sock
        .set_read_timeout(Some(HANDSHAKE_DEADLINE))
        .and_then(|()| sock.set_write_timeout(Some(HANDSHAKE_DEADLINE)))
    {
        return Probe::Stranger(Said::with_raw(
            copy_text(
                "rsLocalBackendHost.probe.noDeadline",
                &[("why", &copy_core::io_reason(e.kind()))],
            ),
            &e,
        ));
    }
    let line = match read_handshake_line(&sock) {
        Ok(l) => l,
        Err(e) => {
            return Probe::Stranger(Said::restate(
                copy_text(
                    "rsLocalBackendHost.probe.noAnswer",
                    &[("path", &sock_path.display().to_string()), ("why", &e.said)],
                ),
                e,
            ))
        }
    };
    let mine = crate::byte_table::my_backend_id();
    match hello_verdict(&line, mine, want_env) {
        HelloVerdict::Ours => {
            note_local_foreign(None);
            Probe::Ours(sock, line)
        }
        HelloVerdict::Stranger(why) => {
            // 在听的是另一份构建（多半是上一版 app 脱离起、退出没停的那一份）⇒ 在这条连接上问它相对这一版的新旧（[`ask_relation`]），
            // 本机后端那一格照它说（[`local_backend`]）。同一版、只是家不同 ⇒ 不是别的构建，清掉。
            note_local_foreign(foreign_of(&line, mine, want_env, |m| {
                ask_relation(&sock, m)
            }));
            Probe::Stranger(Said::from(why))
        }
    }
}

/// 口上那一份别的构建：它相对手上这一版的新旧（那台判的，[`ask_relation`]），和它是不是住我们这个家（家与中转口那几格对得上 ⇒ 是这个 app 的上一版，换得）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Foreign {
    pub(crate) relation: cmd_wire::attach::Relation,
    pub(crate) same_home: bool,
}

/// 一行 hello ⇒ 口上那一份别的构建；是我们这一版 · 不是后端那一行 · 手上没带这一版（没有对照物）⇒ `None`，`ask` 不调。
/// `ask` 是问那台新旧的那一下（[`ask_relation`]），认出是别的构建才调、只调一次。
fn foreign_of(
    line: &str,
    mine: Option<&str>,
    want_env: &[(String, String)],
    ask: impl FnOnce(&str) -> cmd_wire::attach::Relation,
) -> Option<Foreign> {
    let cmd_wire::frame::HelloHead { build_id, .. } = cmd_wire::frame::HelloHead::of(line)?;
    let mine = mine.filter(|m| *m != build_id)?;
    Some(Foreign {
        relation: ask(mine),
        same_home: host_env_mismatch(line, want_env).is_none(),
    })
}

/// 在探口那条连接上问口上那一份别的构建：递只问新旧那一行（带手上这一版，`resident_client::attach::probe_line`），读一行回话（`probe_relation`：认不得这一形的那台拒成 malformed ⇒ 旧）。
/// 写不进 · 读不出 ⇒ 不可比。那台回完就关，不当流客户（不进它的客户数、不推它闲多久退的计时）。
fn ask_relation(sock: &own_chan::BlockingStream, mine: &str) -> cmd_wire::attach::Relation {
    use std::io::Write;
    let mut w = sock;
    let sent = w
        .write_all(resident_client::attach::probe_line(mine).as_bytes())
        .and_then(|()| w.flush());
    match sent {
        Ok(()) => read_handshake_line(sock).map_or(cmd_wire::attach::Relation::Incomparable, |l| {
            resident_client::attach::probe_relation(&l)
        }),
        Err(_) => cmd_wire::attach::Relation::Incomparable,
    }
}

/// 从一条 socket 上读**一行**，字节数有上限。
///
/// 逐字节读：这条握手只有一两行、每行 ~1 KB，而**带缓冲的读会读过头** ——
/// 读过头的那些字节留在 `BufReader` 里，而这条 socket 之后要原样交给流那一档，
/// 那几个字节就凭空丢了（第一版就是这么写的）。
/// 形状抄 `relay/http1::read_head` 的 `r.read(&mut one)?`。
fn read_handshake_line(mut sock: &own_chan::BlockingStream) -> Result<String, Said> {
    use std::io::Read;
    let mut out: Vec<u8> = Vec::new();
    let mut one = [0u8; 1];
    loop {
        match sock.read(&mut one) {
            Ok(0) => return Err(Said::of("rsLocalBackendHost.handshake.closed", &[])),
            Ok(_) => {
                if one[0] == b'\n' {
                    return String::from_utf8(out).map_err(|e| {
                        Said::with_raw(copy_text("rsLocalBackendHost.handshake.notUtf8", &[]), &e)
                    });
                }
                out.push(one[0]);
                if out.len() as u64 > HANDSHAKE_LINE_CAP.bytes {
                    // **拒收 + 出声**，不静默截断成一行「看起来对」的 JSON。
                    return Err(Said::of(
                        "rsLocalBackendHost.handshake.tooLong",
                        &[("cap", &HANDSHAKE_LINE_CAP.bytes.to_string())],
                    )
                    .into());
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(Said::with_raw(
                    copy_text(
                        "rsLocalBackendHost.handshake.readFailed",
                        &[("why", &copy_core::io_reason(e.kind()))],
                    ),
                    &e,
                ))
            }
        }
    }
}

// attach 行（「我要流」＋ 时区 ＋ 手上这一版 ＋ 在看名单 ＋ 要不要成品）住 `resident-client`（本机 · 远端 · 手机同一处拼）；本机不带这一版（换装只认同一版，`hello_verdict`），
// 要本机后端折好的成品（会话整条 · 活卡那一处：壳不折）。
/// 不要折好成品的那一形（远端各台的常驻流用它）：壳的生产段只用折好的那一形，判据照这条住址比对。
#[cfg(test)]
pub(crate) use resident_client::attach::attach_line;
pub(crate) use resident_client::attach::folded_attach_line;

/// 交 attach 行（带在看名单），换一句「可以」。门在连上那一刻（套接字只给本人 ＋ 对端 uid），这一行只是「我要流」。
fn send_attach(
    sock: &own_chan::BlockingStream,
    watch: &cmd_wire::sessions::record::watch::WatchAsk,
) -> Result<(), Said> {
    use std::io::Write;
    let mut w = sock;
    let tz = crate::inbound_client::viewer_tz();
    w.write_all(folded_attach_line(tz.as_deref(), watch.clone()).as_bytes())
        .and_then(|()| w.flush())
        .map_err(|e| {
            Said::with_raw(
                copy_text(
                    "rsLocalBackendHost.attach.sendFailed",
                    &[("why", &copy_core::io_reason(e.kind()))],
                ),
                &e,
            )
        })?;
    let line = read_handshake_line(sock)?;
    match cmd_wire::attach::AttachReply::of(&line) {
        Some(cmd_wire::attach::AttachReply::Ok { .. }) => Ok(()),
        // 对面**出声地**拒了 —— 把它的理由原样带上来，别翻译成一句更含糊的话。
        Some(cmd_wire::attach::AttachReply::Refused { reason }) => {
            Err(Said::of("rsLocalBackendHost.attach.refused", &[("reason", &reason)]).into())
        }
        None => Err(Said::of(
            "rsLocalBackendHost.attach.unreadable",
            &[("line", &line.to_string())],
        )
        .into()),
    }
}

/// 起一个**真脱离**的后端。
///
/// 三样一起才叫脱离，缺一样都不算：
/// - **`process_group(0)`** —— 否则终端里 Ctrl-C 的 SIGINT 会打到整个前台进程组，
///   monitor 和它一起走。
/// - **stdio 全 null** —— 今天它死掉的**真正原因**就在这儿：`Stdio::piped()` 之后
///   宿主一退读端就断，它在 **153 毫秒**内 broken-pipe 退出（`backend_policy.rs` 头注实测）。
/// - **协议改走这台家里的套接字** —— 管子没了就得有别的说话方式，那正是 `child_env::RESIDENT`。
///
/// ⚠ **`process_group` 不改变父子关系** ⇒ **不 `wait` 就留僵尸**
/// （`spawn_managed.rs::Lifetime` 的 `Detached` 那一格逐字）。收尸走 [`reap_detached`]，由「流断了」这个**事件**触发，
/// 不是轮询。monitor 自己退出之后那个进程被 init 接管，由 init 收 —— 那一格不归我们。
///
/// 哪些平台能脱离由 `platform::proc::CAN_DETACH` 答（原先是这里两份 `cfg` 分身）；不能 ⇒ 那句「不支持」照旧。
fn spawn_detached(
    bin: &std::path::Path,
    extra_env: &[(String, String)],
) -> Result<crate::spawn_managed::ManagedChild, Said> {
    use crate::spawn_managed::{managed_spawner, ConsolePolicy, Lifetime, StderrSink};
    if !crate::platform::proc::CAN_DETACH {
        return Err(Said::of(
            "rsLocalBackendHost.spawn.unsupported",
            &[("bin", &(bin.display()).to_string())],
        )
        .into());
    }
    let mut cmd = crate::spawn_managed::command(bin);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    // 流模式起参与 stdio 那条载体共用一份（`local_backend::LOCAL_STREAM_ARGS`：只有 `--stream`）。
    cmd.args(local_backend::LOCAL_STREAM_ARGS)
        // ★★ **`TMUX` 一律不继承**〔08-11 事故订正，与 `supervise_with_stdio` 同一条〕：
        //   tmux 客户端在 `TMUX` 有值时按它给的 socket 走，`TMUX_TMPDIR` 完全不起作用。
        //   漏这一条，被起的后端会去改「monitor 恰好从哪个 tmux 里被启动」的那个 server。
        .env_remove("TMUX")
        .env(RESIDENT_ENV, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    // stderr 仍是 null（理由见下），但交它一份自己的诊断文件路径 ⇒ 它把 fd 2
    //   接进一份有上限、滚动的文件（后端 `stderr_log/`），设置「日志」里看得到。**只这条载体交**：被监护那条的
    //   stderr 已经进本进程的滚动日志（`StderrSink::ToLog`），交了反而分成两处。目录由这里建好（后端只新建文件、不建目录）；
    //   拿不到数据目录 / 建不了目录 ⇒ 不交，后端照旧不落盘（不猜路径）。
    if let Some(p) = crate::config::resolve_monitor_data_dir()
        .map(|d| crate::logging::backend_stderr_log_path(&d))
        .filter(|p| {
            p.parent()
                .is_some_and(|d| crate::platform::own_fs::log_dir(d).is_ok())
        })
    {
        cmd.env(crate::logging::BACKEND_STDERR_LOG_ENV, p);
    }
    // ★★ 三条策略—— 「三样一起才叫脱离」里的两样现在写在这儿：
    // · `Hidden` —— 脱离起来的后端**绝不该**在用户桌面上留一个黑框（那个框可关，
    //   一关就是 `CTRL_CLOSE_EVENT` ⇒ 常驻当场没了，而它的全部意义就是「常驻」）。
    //   🔴 这条路上没有别的 creation flag，这一格只由这条策略答。
    // · `Detached` —— 即 `process_group(0)`：否则终端里 Ctrl-C 的 SIGINT
    //   会打到整个前台进程组，monitor 和这个常驻实例一起走。
    //   ⚠ 它**不改变父子关系** ⇒ 不 `wait` 就留僵尸，收尸仍走 `reap_detached`。
    // · `Null` —— stdio 全 null 是**刻意**的：`Stdio::piped()` 之后宿主一退读端就断，
    //   它在 **153 毫秒**内 broken-pipe 退出（`backend_policy.rs` 头注实测）。
    //   stdin/stdout 那两根在上面一行，stderr 这一根由策略说了算。
    let spawn = managed_spawner(ConsolePolicy::Hidden, Lifetime::Detached, StderrSink::Null);
    // 起一次：这条路起的可能是 `extract_embedded_to` 刚放下来的那一份，它由 `own_fs::OwnBin::stage` 经子进程写，
    // 本进程从没有它的写端 ⇒ 起它不撞 ETXTBSY。
    spawn(&mut cmd).map_err(|e| {
        Said::with_raw(
            copy_text(
                "rsLocalBackendHost.spawn.failed",
                &[("bin", &(bin.display()).to_string())],
            ),
            &e,
        )
    })
}

/// 脱离之后手里剩下的东西。
pub struct DetachedHandle {
    /// 那个后端的 pid。**0 表示不知道**（接管来的、而那一下问不到套接字的对端）。
    pid: u32,
    /// **我们起的**那个 `Child`；接管别人起的那个时是 `None`。
    ///
    /// 它同时是收尸的凭据 —— `process_group` 不改父子关系，不 `wait` 就留僵尸。
    /// ⚠ **「是不是我们起的」不另存一个 `bool`**：那样同一个事实就有了两份表示，
    /// 而两份表示会漂（本区最贵的那一族：「一个值装了两件事」的近亲）。
    /// 要问这句话就问 `child.is_some()`。
    child: Option<crate::spawn_managed::ManagedChild>,
    /// 那个二进制的路径（停它时跑它的 `--resident-stop`；停哪一位由那一跳问套接字）。接管来的就是落点那一份。
    bin: std::path::PathBuf,
}

/// **常驻那条路的句柄**。
///
/// ⚠ **锁序**：要同时拿 [`LOCAL_BACKEND`] 时先拿它、再拿本表；两表都只在读写那一下拿。
/// 「查」与「存」之间那个窗口（`start_local_backend` 头注花了一整段治的双起）由 [`LIFECYCLE`] 关：
/// 起 / 停都从头到尾攥着它，本表的写者只在它里面。
pub static DETACHED: std::sync::Mutex<Option<DetachedHandle>> = std::sync::Mutex::new(None);

/// 被监护那条路（非常驻：Windows / `CCM_NO_DETACH`）起来的那一份二进制。
/// 常驻那条的记在 [`DETACHED`] 里（`bin`）；这一格只为被监护那条补上同一个事实。
/// **锁序同 `DETACHED`**（排在 `LOCAL_BACKEND` 之后）；写它的两处都在 [`LIFECYCLE`] 里。
static SUPERVISED_BIN: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// **正在跑的那份**本机常驻后端的二进制 —— 给终端窗口导 `CCM_BACKEND_BIN`（`D11`）。
///
/// 常驻那条（起的 / 接管的）⇒ `DETACHED.bin`（接管来的是落点那一份）；
/// 被监护那条 ⇒ 起它时解析出的那一份。都不在 ⇒ `None`（窗口里不设，同「本机后端不在」）。
/// 此前窗口那一格自己去找 exe 旁边那份文件，不认自释放之后正在跑的那一份（RT1 F2 / WIN1 报备）。
pub(crate) fn running_backend_bin() -> Option<std::path::PathBuf> {
    let g = LOCAL_BACKEND.lock().unwrap_or_else(|e| e.into_inner());
    {
        let d = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = d.as_ref() {
            return (!h.bin.as_os_str().is_empty()).then(|| h.bin.clone());
        }
    }
    if g.is_none() {
        return None;
    }
    SUPERVISED_BIN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// `detached` 的源头：**起它的时候走没走脱离那条路**。
///
/// ⚠ **不许拿 `channel` 或 `pid` 反推** —— 那正是 `P2d §0a` 翻掉的 `SSH_CONNECTION` 那一形
/// （假信号不会报错，它只是**一直说是**，而在只有正例的测试里永远绿）。
/// 这里读的是一条**只在真的走过那条路时才会被写下**的记录。
pub fn is_detached() -> bool {
    DETACHED.lock().map(|g| g.is_some()).unwrap_or(false)
}

/// 这台机今天走不走脱离那条路。**纯函数**，两个入参都是外面喂进来的 ——
/// 否则「关掉了」那一支在 Linux 上永远走不到（那条负例就没了）。
pub(crate) fn detach_wanted(can_detach: bool, no_detach_env: Option<&str>) -> bool {
    // 空串按「没设」算：shell 里 `export CCM_NO_DETACH=` 是常态。
    can_detach && !no_detach_env.is_some_and(|v| !v.trim().is_empty())
}

/// 收尸。**由「流断了」这个事件触发，不是轮询。**
///
/// `process_group` 不改变父子关系 ⇒ 我们起的那个进程死掉之后会变成 `Z`，
/// 直到有人 `wait` 它。断言必须落在**进程表**上而不是落在我们自己的事件上
/// —— 判据钉的就是这一格。
/// ⚠⚠ **先把 `Child` 从锁里 `take()` 出来，再在锁外等** —— 这不是讲究，是一次实测死锁。
///
/// 持着 `DETACHED` 的锁调 `c.wait()` 会死锁：「流断了」**不等于**「那个进程死了」
/// （backend 也会在**它自己**读到 EOF 时主动收掉这一条流），`wait()` 会等一个**还活着**的进程、
/// **一直持着那把锁** ⇒ 下一次 `backend_status` / `backend_start` / `backend_stop` 全部卡死
/// （e2e 实测：测试线程停在内核的 futex 等待、一个 tokio worker 停在 `do_wait`，200 秒不动）。
/// ⇒ 与 `supervise_with_stdio` 头注记的是**同一条**（「guard 活在闭包里
/// ⇒ `wait()` 整段都持着锁，而 `stop()` 第一件事就是取那把锁」）。
///
/// 收尸落在一条**专用线程**上（形状抄 `platform/terminal.rs::launch_local_posix_via` 里那条），
/// 它随子进程结束而结束；`Child` 被取走之后句柄里只剩 pid + 二进制路径，
/// 「停」那一步照样有凭据（一次性 `--resident-stop` 用这个二进制、按它自己记的 pid 核身份）。
fn reap_detached(
    handshake: crate::backend_policy::Handshake,
    reader: crate::backend_policy::ReaderEnd,
) {
    let taken = {
        let mut g = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
        g.as_mut().and_then(|h| h.child.take())
    };
    let Some(mut c) = taken else { return };
    std::thread::Builder::new()
        .name("ccm-detached-reaper".into())
        .spawn(move || {
            // `process_group` 不改变父子关系 ⇒ 不 `wait` 就留僵尸（`spawn_managed.rs::Lifetime` 逐字）。
            // ★ **`wait()` 回来那一刻就是这条路上唯一拿得到退出状态的时刻** ——
            //   在这里记账，不在别处猜。
            match c.wait() {
                Ok(status) => note_detached_death(status, handshake, reader),
                Err(e) => tracing::warn!(
                    "收不了脱离那个后端的尸（{e}）⇒ 这一次死亡的退出状态拿不到，账上不记 —— \
                     ⚠ 如实降级：编一个退出状态比不记更坏"
                ),
            }
        })
        .map(|_| ())
        .unwrap_or_else(|e| tracing::warn!("起不来收尸线程（{e}）⇒ 那个 pid 会留成僵尸"));
}

/// 把一次 `wait()` 的结果翻成 [`crate::backend_policy::Outcome`]。
///
/// ★ **信号号只有这一层取得到**：它要 `std::os::unix::process::ExitStatusExt`，
/// 而 `std::os::unix` 在 `platform_home_guard.rs::platform_forms_live_only_at_home`
/// 的禁针里 ⇒ `backend/` 那半只能把 `ExitStatus` **原样**交上来
/// （`SuperviseEvent::Exited.status`），翻译落在这里。
///
/// `None` = 既没有退出码也没有信号号。那一格**没有事实可说** ⇒ 调用方出声、不上账；
/// 编一个 `Exited(0)` 顶上去正是 `platform/fallback_guard.rs` 治的那一族。
fn outcome_of_status(status: std::process::ExitStatus) -> Option<crate::backend_policy::Outcome> {
    if let Some(sig) = crate::platform::proc::exit_signal(&status) {
        return Some(crate::backend_policy::Outcome::Signalled(sig));
    }
    status.code().map(crate::backend_policy::Outcome::Exited)
}

/// 脱离那条路上「它跟我们说过话没有」这一维。
///
/// ★ **它是从一个事实推出来的，不是一个孤零零的字面量**：入参就是那道门的产物。
/// [`attach_stream`] 开头两行是 `stream_source::decode` + `local_backend::local_witness`，
/// 任一给不出东西就 `Err` 返回、**根本进不到流循环**，也就没有人调得到 [`reap_detached`]。
/// ⇒ **拿得出一份 [`crate::inbound_client::BackendHello`] = 一帧合法 hello 已经到手**，
/// 而那正是「它说过话」的定义。要这个参数是为了让这条推理**在类型上**成立：
/// 没有见证就调不出这个函数（见证的构造入口只有 `BackendHello::of` 一个，
/// 由 `inbound_client` 那条「见证不许凭空造」的判据钉着）。
///
/// ⚠ 前提哪天变了（有人让 `attach_stream` 不带 hello 也能进流循环），
/// 这一句就成了假的 —— 由 [`tests::the_detached_handshake_is_derived_from_the_hello_gate`]
/// 钉住那道门还在。
fn handshake_from_hello(
    _witness: &crate::inbound_client::BackendHello,
) -> crate::backend_policy::Handshake {
    crate::backend_policy::Handshake::Spoke
}

/// 脱离那条路的死亡账。**三维各自的来历逐条写在这儿，一个都不是默认值。**
fn note_detached_death(
    status: std::process::ExitStatus,
    handshake: crate::backend_policy::Handshake,
    reader: crate::backend_policy::ReaderEnd,
) {
    let Some(outcome) = outcome_of_status(status) else {
        tracing::warn!(
            "脱离的后端退出状态里既没有退出码也没有信号号（{status:?}）—— \
             这一格没有事实可说，账上不记"
        );
        return;
    };
    let ev = crate::backend_policy::DeathEvidence {
        // ① `Outcome`：`wait()` 的 `ExitStatus`，信号号在这一层取（见 `outcome_of_status`）。
        outcome,
        // ② `Handshake`：由 `attach_stream` 那道 hello 门推出来（见 `handshake_from_hello`）。
        handshake,
        // ③ `ReaderEnd`：流循环两个出口各自带上来的（EOF / 那句读错误原样）。
        reader,
        // 这条路上进程真的起来过 ⇒ 没有「起不来」那一支的两个字段。
        start_failure: None,
    };
    // 脱离那条路没有监护：它走了就没人再起它 ⇒ 本机断开，等用户点［重新连接］。
    after_death(
        crate::backend_policy::record_death(
            crate::backend_policy::local_ledger(),
            &ev,
            &mut crate::backend_policy::MonitorLog,
        ),
        crate::ui_error::Then::Down,
    );
}

/// 记完一笔之后：落点拒收就再喊一声（[`shout_if_the_ledger_refused`]），再告诉用户（[`crate::ui_error::tell`]，
/// 只记日志的那几格它自己不推）。
fn after_death(rec: Option<crate::backend_policy::Recorded>, then: crate::ui_error::Then) {
    let Some(r) = rec else { return };
    let tell = crate::ui_error::UiError::LocalBackendDied {
        death: r.death.clone(),
        then,
        ledger_line: r.line.clone(),
    };
    shout_if_the_ledger_refused(Some(r));
    crate::ui_error::tell(tell);
}

/// 记完一笔之后**不许把 [`crate::backend_policy::Recorded`] 丢掉**。
///
/// `#[must_use]` 拦得住 `let _ =` 之外的忘记，拦不住「写了 `let _ =`」。
/// ⇒ 三处接线一律把它交到这里：落点拒收时**再喊一声**。
/// `record_death` 自己已经 `error!` 过一次 —— 这一声证的是**调用方没把它吞了**
/// （`KP3A` 死值验那一刀分开的正是「没写」与「写了但吞了错」）。
fn shout_if_the_ledger_refused(rec: Option<crate::backend_policy::Recorded>) {
    let Some(r) = rec else { return };
    if let Some(why) = &r.sink_error {
        tracing::error!(
            "死亡账写不进去（{why}）—— 调用方这一侧也喊一声，别让它只死在落点里：{}",
            r.line
        );
    }
}

/// 把一条已经认证过的连接接成入方向通道。
///
/// # 它与 `local_backend::local_stdio_consumer` 是同一件事的两种载体
///
/// 那一份吃 `ChildStdin`/`ChildStdout`，这一份吃一条套接字的两半。
/// **复用的是纯零件**（`stream_source::decode` · `local_backend::local_witness` ·
/// `park_owned_writer` · `read_capped_line`），没有把一个绑传输的循环硬掰成泛型 ——
/// 那是 `local_stdio_consumer` 头注自己给的分寸。
/// `carried` ＝ attach 行带过的那份名单（接上之后交本机名单台：握手中变了 ⇒ 它当场补报）。
fn attach_stream(
    sock: own_chan::BlockingStream,
    hello_line: &str,
    carried: &cmd_wire::sessions::record::watch::WatchAsk,
) -> Result<(), Said> {
    let frame = crate::stream_source::decode(hello_line)
        .map_err(|_| Said::of("rsLocalBackendHost.stream.badFirstLine", &[]))?;
    let witness = crate::local_backend::local_witness(&frame)
        .ok_or_else(|| Said::of("rsLocalBackendHost.stream.notHello", &[]))?;
    // ★ **「它说过话没有」这一维就在这一行变真的** —— 上面那道门给出见证的那一刻。
    //   下面把它一路带到收尸那一刻，而不是在那边写一个 `Handshake::Spoke` 字面量。
    let handshake = handshake_from_hello(&witness);
    // 期限只属于**握手**那一段；进了流之后这条连接是长连接，装着期限反而会把它掐断（`into_async` 摘掉）。
    let (rd, wr) =
        tauri::async_runtime::block_on(async move { sock.into_async().map(tokio::io::split) })
            .map_err(|e| {
                Said::with_raw(copy_text("rsLocalBackendHost.stream.asyncFailed", &[]), &e)
            })?;
    let client = crate::inbound_client::park_owned_writer(wr).into_client(witness);
    crate::inbound_client::register(client.clone());
    crate::stream_watch::desk(&crate::origin::Origin::local()).up(&client, Some(carried));
    tracing::info!(
        "本机入方向通道已登记（常驻载体）：origin={}",
        cmd_wire::LOCAL
    );
    tauri::async_runtime::spawn(async move {
        use crate::stream_source::BACKEND_FRAME_LINE_CAP;
        use resident_client::line::Framed;
        let mut reader = tokio::io::BufReader::new(rd);
        let mut buf: Vec<u8> = Vec::new();
        // ★ **我们这一侧的读端怎么结束的**。初值只在真读到 EOF 时才成立 ——
        //   下面那条 `Err` 支会把它换掉，两个出口各写各的。
        let mut reader_end = crate::backend_policy::ReaderEnd::CleanEof;
        // 这条载体上丢了几行 / 几帧 —— 原先两处裸 `continue` 一声不吭；记账，流结束出总账。
        let mut tally = crate::frame_tally::FrameTally::new("本机常驻后端（脱离载体）");
        // 解不出来的帧每种说一次（日志 ＋ 告诉用户）。
        let mut unread =
            crate::stream_source::UnreadNotes::new(cmd_wire::LOCAL, copy_core::local_machine());
        loop {
            // 一帧连它的体一起读（行协议 `resident_client::line`）：带体的应答体装进应答帧再交分派。
            let body = match resident_client::line::read_frame(
                &mut reader,
                &mut buf,
                BACKEND_FRAME_LINE_CAP,
            )
            .await
            {
                Ok(Framed::Eof) => break,
                Ok(Framed::TooLong(bytes)) => {
                    // 丢弃 + 原位说出来，绝不静默（定框 E4；与远端同形：订阅收一格 `Gap`）。
                    tracing::warn!("本机常驻后端发来一帧 {bytes} 字节，超过上限；整帧丢弃");
                    crate::local_lines::line_lost().await;
                    continue;
                }
                Ok(Framed::BodyOver(bytes)) => {
                    tracing::warn!("本机常驻后端发来一份体 {bytes} 字节，超过上限；丢了这一份体");
                    // 是应答、有人在等 ⇒ 那一问当场失败；归不到谁 ⇒ 同超长那一帧，记一格丢失。
                    if !client.body_over(&String::from_utf8_lossy(&buf), bytes) {
                        crate::local_lines::line_lost().await;
                    }
                    continue;
                }
                Ok(Framed::Frame { body }) => body,
                Err(e) => {
                    tracing::warn!("本机常驻后端读错误（{e}）；按流结束处理");
                    // ★ 那句错**原样**带到账上 —— 「读坏了」说的是我们这一侧，
                    //   而它**不算它崩了一次**（`B1` 那条错误诊断的全部内容）。
                    reader_end = crate::backend_policy::ReaderEnd::Broken(e.to_string());
                    break;
                }
            };
            let Ok(line) = std::str::from_utf8(&buf) else {
                if let Some(n) = tally.note_bad_utf8(&buf) {
                    tracing::warn!("{n}");
                }
                continue;
            };
            let Some(f) = unread.take(line, Some(&client), &mut tally) else {
                continue;
            };
            let f = f.with_body(body);
            // 与 stdio 那条载体同一处分派；有序的那几种送进本机内容通道 —— 这是 tokio 任务 ⇒ `.await` 那一形（满了就停读：级 1 回推）。
            if let Some(f) =
                crate::stream_source::route(&crate::origin::Origin::local(), Some(&client), f)
            {
                crate::local_lines::deliver(f).await;
            }
        }
        client.note_read_end();
        // 告诉本机内容消费者这条流结束了。
        crate::local_lines::stream_ended().await;
        // 流结束 ⇒ 摘掉登记，别在表里留一个写不进去的 client。monitor 不再存 tmux 原文（没有要清的陈旧证据了）。
        crate::inbound_client::unregister(&client);
        // 收尸：`process_group` 不改父子关系，不 `wait` 就留 `Z`。**事件驱动，不是轮询。**
        // ★ 两维证据一起交下去 —— 收尸那一刻才拿得到第三维（退出状态）。
        reap_detached(handshake, reader_end);
        tracing::info!("本机常驻后端的流结束（EOF）");
    });
    Ok(())
}

/// 走常驻那条路的结局。
enum DetachOutcome {
    /// 这条路今天不走（平台不支持 / 被 `CCM_NO_DETACH` 关掉）⇒ 回落今天那条。
    NotTaken,
    /// 走了，结局在里面（含失败 —— 失败也不回落，见下）。
    Done(StartOutcome),
}

/// 常驻那条路的正题：**认得出已有实例 ⇒ 接上它；没有 ⇒ 起一个脱离的。**
///
/// 两个入参都是**注入**，理由各不相同：
/// - `resolve_bin`：生产路径喂 [`resolve_backend_bin`]（内嵌那份释放到本机）；
///   而判据喂一个现成的二进制 —— 否则那条真进程判据只能去动用户真实的 `~/.cc-monitor`。
/// - `extra_env`：生产路径喂**空表**；e2e 用它塞一条**前面挂着 shim 的 PATH**。
///   ⚠ 这一条不是方便，是 `C7i` 红线：被起的后端一上来就往它连得到的 tmux server
///   装三条全局 hook、固定槽位 `[50]`、**没有关掉它的开关**。不隔离就是去改用户真实
///   tmux server 的状态（08-11 那次事故打没了用户 9 个真实会话）。
fn start_detached(
    resolve_bin: &dyn Fn() -> Result<std::path::PathBuf, (Said, Vec<std::path::PathBuf>)>,
    landing: &std::path::Path,
    extra_env: &[(String, String)],
) -> DetachOutcome {
    if !detach_wanted(
        crate::platform::proc::CAN_DETACH,
        std::env::var(NO_DETACH_ENV).ok().as_deref(),
    ) {
        return DetachOutcome::NotTaken;
    }
    // 门牌只跟着家走（`~/.cc-monitor`，隔离跑时 `CCM_DATA_DIR`）：与 Claude 目录、与哪一家 agent 都无关。
    let Some(home) = crate::config::resolve_monitor_data_dir() else {
        return DetachOutcome::NotTaken;
    };
    // 套接字住这个家（后端 `--resident-stop` 在同一个家里问同一个）。
    let dir = home;
    let sock = relay_route_core::listen_socket_for(&dir);

    // ── ① 起时先认已有实例 ────────────────────────────────────────────
    //
    // ★★ 这一条是硬的：backend 一起来就**无条件**往它连得到的 tmux server 装三条全局 hook、
    //    **固定槽位 `[50]`**、**没有关掉它的开关**，载荷里烤着那一个后端的 pid+starttime。
    //    ⇒ **脱离而不认已有实例 = 每台机 N 个后端互相盖槽位，比今天更糟。**
    match adopt_existing(&sock, extra_env) {
        Adopt::Attached => {
            let pid = listener_pid(&sock);
            let mut g = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(DetachedHandle {
                pid,
                child: None,
                bin: landing.to_path_buf(),
            });
            return DetachOutcome::Done(StartOutcome::AlreadyRunning);
        }
        // ⚠ **不静默复用，也不静默再起一个** —— 两条都会让状态更糟。
        Adopt::Refused(why) => {
            // 被拒是动得了手的那一档（结束占着口的那个进程）：下一步交给本机后端那一格（[`local_backend`]），设置窗照画。
            // 只在这一臂写，不从 `reason` 串里认字；诚实降级那几档（没带后端 · 释放失败）只进日志。
            note_local_refused(Some(&copy_text(
                "rsLocalBackendHost.start.refusedNext",
                &[
                    ("why", &why.said),
                    ("pid", &listener_pid(&sock).to_string()),
                    ("sock", &sock.display().to_string()),
                ],
            )));
            return DetachOutcome::Done(StartOutcome::Failed {
                reason: Said::restate(
                    copy_text(
                        "rsLocalBackendHost.start.refused",
                        &[("path", &sock.display().to_string()), ("why", &why.said)],
                    ),
                    why,
                ),
                looked_at: vec![sock.clone()],
            });
        }
        // 〔HOST 余项〕常驻后端多客户之后不再有「被另一个 monitor 占着」那一臂（连同两句话删了）。
        Adopt::None => {}
    }

    // ── ② 没人在听 ⇒ 起一个脱离的 ─────────────────────────────────────
    let bin = match resolve_bin() {
        Ok(b) => b,
        Err((reason, looked_at)) => {
            return DetachOutcome::Done(StartOutcome::Failed { reason, looked_at })
        }
    };
    let child = match spawn_detached(&bin, extra_env) {
        Ok(c) => c,
        Err(e) => {
            return DetachOutcome::Done(StartOutcome::Failed {
                reason: e,
                looked_at: vec![bin],
            })
        }
    };
    let pid = child.id();
    {
        let mut g = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(DetachedHandle {
            pid,
            child: Some(child),
            bin: bin.clone(),
        });
    }
    // 起来了之后自己连上去 —— **走与「接管」完全同一条路**，不另写一份。
    match probe_and_attach_after_spawn(&sock, extra_env, AFTER_SPAWN_LISTEN_WITHIN) {
        Ok(()) => DetachOutcome::Done(StartOutcome::Started(bin)),
        Err(e) => {
            // 起来了但断开 ⇒ 这不是「起了」。把它收掉，别留一个谁都够不着的进程。
            stop_detached();
            DetachOutcome::Done(StartOutcome::Failed {
                reason: Said::restate(
                    copy_text(
                        "rsLocalBackendHost.start.unreachableKilled",
                        &[("why", &e.said)],
                    ),
                    e,
                ),
                looked_at: vec![bin],
            })
        }
    }
}

/// 等刚起的那个后端听上口：等的是**那件事本身**（套接字上连得上、握得上手），每隔 [`LISTEN_WAIT_INTERVAL_MS`] 问一次。
/// 三个出口：听上了 ⇒ 接上；那个进程先退了 ⇒ 当场照实报它怎么退的（不等满期限）；到发起方给的期限还没人 ⇒ 报等了多久、等的是哪个口。
/// 这一停归 `src/frontend/clippy.toml` 的定时器那一组管：等什么、上限多少写在 [`listen_pause`] 那一处的放行理由里。
const LISTEN_WAIT_INTERVAL_MS: u64 = 20;

/// 刚起完之后等它听上的期限（发起方 [`start_detached`] 交给 [`probe_and_attach_after_spawn`]）。
/// 本机冷启动（大二进制头一回从盘上读进来、机器正忙）能到几秒；进程退了当场就报，宽一点不拖慢「起来就崩」那一格。
const AFTER_SPAWN_LISTEN_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// 接管已有实例的结果。
enum Adopt {
    /// 没人在听 —— 该起一个了。
    None,
    /// 接上了。
    Attached,
    /// 有人在听，但接不上。**出声**，绝不静默复用、也绝不换个地方再起一个。
    Refused(Said),
}

/// 认已有实例并接上它：只问一次，没人在听就是真没人（等的那一支只在刚亲手起完之后，[`probe_and_attach_after_spawn`]）。
/// 接管路上遇到它就是「真没人」，立刻回 [`Adopt::None`]。别的一律不重试 —— 对不上、接不上，重试只是把一个确定的坏消息拖晚。
fn adopt_existing(sock: &std::path::Path, env: &[(String, String)]) -> Adopt {
    adopt_with(sock, env, None)
}

/// 刚起完之后连上去。**与接管走同一条路**，差别只有一句：
/// 这一次「没人在听」是**还没绑完**（我们刚亲手起了一个），要等。
fn probe_and_attach_after_spawn(
    sock: &std::path::Path,
    env: &[(String, String)],
    within: std::time::Duration,
) -> Result<(), Said> {
    match adopt_with(sock, env, Some(within)) {
        Adopt::Attached => Ok(()),
        Adopt::Refused(why) => Err(why),
        Adopt::None => Err(Said::of(
            "rsLocalBackendHost.afterSpawn.neverListened",
            &[("path", &sock.display().to_string())],
        )
        .into()),
    }
}

/// `env` = 这一趟交给（或会交给）后端的那份环境 —— 身份比对的第三项（[`hello_verdict`]）。
/// `wait` = None ⇒ 接管路上问一次（没人就是真没人）；Some(期限) ⇒ 刚亲手起了一个，等它听上（[`wait_listening`]）。
fn adopt_with(
    sock: &std::path::Path,
    env: &[(String, String)],
    wait: Option<std::time::Duration>,
) -> Adopt {
    let got = wait_listening(
        sock,
        || match probe_listen_socket(sock, env) {
            Probe::Nobody => Ok(None),
            Probe::Ours(conn, hello) => Ok(Some((conn, hello))),
            Probe::Stranger(why) => Err(why),
        },
        detached_exit,
        wait,
        std::time::Instant::now,
        listen_pause,
    );
    match got {
        Ok(None) => Adopt::None,
        Ok(Some((conn, hello))) => {
            // attach 行带本机名单台此刻那份：后端从第一帧起照它发；接上之后把这条连接交给名单台。
            let carried =
                crate::stream_watch::desk(&crate::origin::Origin::local()).ask_for_attach();
            match send_attach(&conn, &carried).and_then(|()| attach_stream(conn, &hello, &carried))
            {
                Ok(()) => Adopt::Attached,
                Err(e) => Adopt::Refused(e),
            }
        }
        Err(why) => Adopt::Refused(why),
    }
}

/// [`wait_listening`] 两次探问之间停的那一下（常驻那条等它听上口 · 被监护那条等它说上话，停法同一个）。
#[expect(
    clippy::disallowed_methods,
    reason = "等刚起的那个后端听上口（`adopt_with` 接管刚起的那一个 · `start_supervised` 监护刚起的那一个说上话）：20ms 一步，期限 `AFTER_SPAWN_LISTEN_WITHIN`（60s），那一命先退了当场停、听上了就走。没人在听的口 `connect` 当场回拒、不替我们等，登记上那一刻也没有可等的事件；有了就去掉"
)]
fn listen_pause() {
    std::thread::sleep(std::time::Duration::from_millis(LISTEN_WAIT_INTERVAL_MS));
}

/// 问 `sock` 上有没有我们的后端在听（`probe`：`Ok(None)` 没人 · `Ok(Some)` 是我们的 · `Err` 有人占着但不是）。
/// `wait` = None ⇒ 只问一次。Some(期限) ⇒ 没人就隔一拍（`pause`）再问：先退了（`exited` 交出它怎么退的）⇒ 当场报；
/// 到期限（按 `now` 量）还没人 ⇒ 报等了多久、等的是哪个口。钟与停顿由调用方交（判据里换成假的）。
pub(crate) fn wait_listening<T>(
    sock: &std::path::Path,
    mut probe: impl FnMut() -> Result<Option<T>, Said>,
    mut exited: impl FnMut() -> Option<String>,
    wait: Option<std::time::Duration>,
    now: impl Fn() -> std::time::Instant,
    mut pause: impl FnMut(),
) -> Result<Option<T>, Said> {
    let Some(within) = wait else {
        return probe();
    };
    let path = sock.display().to_string();
    let deadline = now() + within;
    loop {
        if let Some(t) = probe()? {
            return Ok(Some(t));
        }
        if let Some(how) = exited() {
            return Err(Said::of(
                "rsLocalBackendHost.afterSpawn.exited",
                &[("path", &path), ("how", &how)],
            )
            .into());
        }
        if now() >= deadline {
            let last: Said = Said::of("rsLocalBackendHost.adopt.notYet", &[("path", &path)]);
            return Err(Said::restate(
                copy_text(
                    "rsLocalBackendHost.adopt.waited",
                    &[
                        ("last", &last.said),
                        ("dur", &copy_core::format_elapsed(within)),
                    ],
                ),
                last,
            ));
        }
        pause();
    }
}

/// 刚亲手起的那个后端退了没有：退了 ⇒ 它怎么退的（退出码 / 信号，原样）；还在 · 不是我们起的 ⇒ None。
fn detached_exit() -> Option<String> {
    let mut g = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
    let c = g.as_mut()?.child.as_mut()?;
    match c.try_wait() {
        Ok(Some(status)) => Some(status.to_string()),
        Ok(None) => None,
        Err(e) => Some(e.to_string()),
    }
}

/// 找那个二进制 —— **这一层只做适配，答案取自那一份共用的解析**
/// （`local_backend::resolve_or_extract`：用这一份产物内嵌的那份、放到落点）。
///
/// # 🔴 本函数**不是第二份手写实现**，是适配器
///
/// 「找旁边 → 释放内嵌」只有 `local_backend::resolve_or_extract` 一份：两份并列时，只对拍顺序的判据拦不住
/// 「一份改了失败说法、另一份没改」⇒ 同一台机上两条路对同一个失败给出两句性质不同的话。
/// ⇒ **只留一份**，本函数只做适配：把 `Resolved` 换成这条路要的 `Result`，
/// 并补上**宿主知识**（`make_executable` · 建目录 · 问放不放）。
///
/// ⚠ **本层不许再自己拼失败串** —— 拼了就是第二份说法。由
/// `the_two_resolution_paths_still_agree_on_the_order` 钉着（它今天钉的是「两条路都走那一份」）。
fn resolve_backend_bin(
    bin: &crate::platform::own_fs::OwnBin,
    embedded: Result<(&str, &[u8]), String>,
) -> Result<std::path::PathBuf, (Said, Vec<std::path::PathBuf>)> {
    match local_backend::resolve_or_extract(
        bin,
        embedded,
        // 放不放问手上那份字节自己（起进程的三条策略由宿主给）。
        &crate::backend_once::ask_place_verdict,
    ) {
        Resolved::Found(p) => Ok(p),
        Resolved::Missing { reason, looked_at } => Err((reason, looked_at)),
    }
}

/// 停掉常驻那个。**调用方攥着 [`LIFECYCLE`]**（起停串行）。
/// `None` = 没有常驻那个；`Some(Ok)` = 结局（`graceful` / `killed` / `not_running`）；`Some(Err)` = 没停掉（句柄放回去，它还算在跑）。
///
/// **本机远端同一条**：在这台机器上起一次 `<后端> --resident-stop`（同机监督者：请它收尾 → 宽限期内等 → 到点强杀，
/// 住后端 `control/machines/resident.rs::stop_listener`），这里只拿回结局。monitor 这一侧不再自己发信号、自己等、自己强杀（HX1 那套 `stop_grace` 删了）。
/// 句柄**先取出来、出锁再等**：那一趟可能几十秒，句柄表的锁不跨这段等（查状态不被挡住）；停不掉再放回去。
/// 自己起的那个随后在这里 `wait` 收尸（`process_group` 不改父子关系，`INVARIANTS §48.2`）。
fn stop_detached() -> Option<Result<crate::remote_resident::StopAnswer, Said>> {
    let mut h = DETACHED.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let answer = run_resident_stop(&h.bin);
    let put_back = |h: DetachedHandle| {
        *DETACHED.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    };
    if answer.is_err() {
        put_back(h);
        return Some(answer);
    }
    if let Some(mut c) = h.child.take() {
        match c.try_wait() {
            // 退了（结局是 graceful / killed）⇒ 收尸，不留 `Z`。
            Ok(Some(_)) => {}
            Ok(None) if answer.as_ref().is_ok_and(|a| a.pid.is_some()) => {
                // 结局说它退了，而内核还没把退出交到我们这个父进程 —— 一瞬间的事：阻塞收尸（它已经不跑任何东西了）。
                if let Err(e) = c.wait() {
                    tracing::warn!(
                        "收不了自己起的那个后端的尸（{e}）⇒ 它会留成僵尸，直到 monitor 退出"
                    );
                }
            }
            // 结局说「没在跑」、我们起的那个却还活着（pid 记录丢了 / 对不上）⇒ 不是「停了」：句柄放回去，出声。
            Ok(None) => {
                h.child = Some(c);
                let pid = h.pid;
                put_back(h);
                return Some(Err(Said::of(
                    "rsLocalBackendHost.stop.noRecord",
                    &[("pid", &pid.to_string())],
                )
                .into()));
            }
            Err(e) => tracing::warn!("收不了自己起的那个后端的尸（{e}）"),
        }
    }
    Some(answer)
}

/// 停那一趟等多久：比后端那一趟自己的上限（宽限 35 秒 ＋ 强杀之后再等 5 秒，`control/machines/resident.rs`）长出起进程的余量。
/// 到点 ⇒ 结束那一趟、如实说没答完（后端可能还在），不无限等。
pub(crate) const RESIDENT_STOP_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// 起一次 `<后端> --resident-stop`（不经 shell）、读它那一行结局（与远端同一个读法 `remote_resident::read_stop`）。
/// 交的环境与起它时同一份（[`backend_env`]）⇒ 它在同一个家里按同一个函数算出同一个口、找到同一份 `listen-<口>.pid`。
fn run_resident_stop(bin: &std::path::Path) -> Result<crate::remote_resident::StopAnswer, Said> {
    run_resident_stop_within(bin, RESIDENT_STOP_DEADLINE)
}

/// [`run_resident_stop`] 的本体（期限是入参：判据拿一个不答话的替身与一个短期限量「到点就回来」）。
fn run_resident_stop_within(
    bin: &std::path::Path,
    deadline: std::time::Duration,
) -> Result<crate::remote_resident::StopAnswer, Said> {
    use crate::spawn_managed::{spawn_managed_with, ConsolePolicy, Lifetime, StderrSink};
    if bin.as_os_str().is_empty() {
        return Err(Said::of("rsLocalBackendHost.stop.noBin", &[]));
    }
    let handed = backend_env();
    // 三条策略：`Hidden`（一次性子命令不该闪窗）· `JobKillOnClose`（就地等它退，别留后代）·
    // `Captured`（失败那一句 `{code,message}` 在 stderr 上，要读回来说给人听）。
    // 等法与问后端一次同一段（`backend_once::capture_full`：读线程 ＋ 带上限地等，到点杀掉收尸）。
    let got = crate::backend_once::capture_full(
        deadline,
        &|| {
            spawn_managed_with(
                bin,
                ConsolePolicy::Hidden,
                Lifetime::JobKillOnClose,
                StderrSink::Captured,
                |cmd| {
                    // 本机落点就是 `ccm`：打头的 `--` 让它当后端用（没有它整行交给 claude）。
                    cmd.args([local_backend::BACKEND_SEP, relay_route_core::RESIDENT_STOP])
                        .env_remove("TMUX")
                        .envs(handed.iter().cloned())
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::piped());
                },
            )
        },
        None,
    );
    let out = match got {
        Ok(c) => c,
        Err(crate::backend_once::CaptureFail::Spawn(e)) => {
            return Err(Said::with_raw(
                copy_text(
                    "rsLocalBackendHost.stop.spawnFailed",
                    &[("bin", &bin.display().to_string())],
                ),
                &e,
            ))
        }
        Err(crate::backend_once::CaptureFail::TimedOut) => {
            return Err(Said::of(
                "rsLocalBackendHost.stop.timedOut",
                &[("dur", &copy_core::format_elapsed(deadline))],
            )
            .into())
        }
        Err(crate::backend_once::CaptureFail::Read(e)) => {
            return Err(Said::with_raw(
                copy_text("rsLocalBackendHost.stop.readFailed", &[]),
                &e,
            ))
        }
    };
    crate::remote_resident::read_stop(
        &local_captured(out.code, &out.stdout, &out.stderr),
        &copy_core::local_machine(),
    )
    .map_err(Said::from)
}

/// 本机跑完的一趟 ⇒ 与远端 exec 同一形：有码 ⇒ 正常退出；没码 ⇒ 没给码的收尾（本机进程，不是链路断）。
pub(crate) fn local_captured(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> cmd_wire::machines::dial::Captured {
    cmd_wire::machines::dial::Captured {
        stdout: String::from_utf8_lossy(stdout).into_owned(),
        stderr: String::from_utf8_lossy(stderr).into_owned(),
        ended: code
            .and_then(|c| u32::try_from(c).ok())
            .map_or(cmd_wire::machines::dial::CaptureEnd::ClosedBare, |code| {
                cmd_wire::machines::dial::CaptureEnd::Exited { code }
            }),
    }
}

/// backend 那条监护路的 `on_event` —— ★ **判与记都在这个闭包里**。
///
/// # 为什么不落进 `supervise_with_stdio` 体内
///
/// 死亡账是「**这台机的 backend**」的账，监护器本身是通用的（收 `bin` / `args` / `envs`）⇒ 落进监护器体内，
/// 它就得多一个「你在监护谁」的概念。⇒ 接线落在**客户这一侧**。
/// 生产上的客户只有这一条（中转在常驻后端里）；理由是监护器不认识客户。
/// 由 `backend_policy::tests::the_supervisor_itself_never_records_a_death` 钉着。
///
/// # 为什么是一个**返回闭包的函数**，而不是内联在下面那个调用里
///
/// 内联的闭包测试够不着 ⇒ `KP3W3` 那条「三只假后端各判成哪一格」就只能读源码。
/// 抽出来之后，判据可以拿**同一个闭包**跑一遍真进程
/// （[`tests::three_fake_backends_land_in_three_different_cells`]）。
fn backend_supervise_events() -> std::sync::Arc<dyn Fn(local_backend::SuperviseEvent) + Send + Sync>
{
    std::sync::Arc::new(|e| {
        let (code, attempt, status, witness, next) = match e {
            local_backend::SuperviseEvent::Exited {
                code,
                attempt,
                status,
                witness,
                next,
            } => (code, attempt, status, witness, next),
            other => {
                tracing::info!("本机后端: {other:?}");
                return;
            }
        };
        tracing::info!("本机后端: 第 {attempt} 次那一命结束（code={code:?}，之后 {next:?}）");
        // 叫停的（停 / 重启 / 更新本机那一下）：不是死亡，不上账、不告诉用户。
        let then = match next {
            local_backend::AfterExit::Stopped => return,
            local_backend::AfterExit::Restart => crate::ui_error::Then::Restarted,
            local_backend::AfterExit::GiveUp => crate::ui_error::Then::Down,
        };
        // ① 两维证据：只认**观测到的**那一档。
        let (handshake, reader) = match witness {
            local_backend::StreamWitness::Observed { handshake, reader } => (handshake, reader),
            unwitnessed => {
                // 到这里说明这一命没有消费者、或者消费者自己 panic 了 ——
                // 两种情况下「它说过话没有」都**没有被观测过**，而那正是 2026-07-09
                // 判别式的第二个条件。⇒ **出声，不上账**：编一个 handshake 顶上去，
                // 判出来的「被拒了 / 崩了」是假的。
                //
                // ⚠ 如实登记的降级：这一命的死亡**不会出现在账上**。
                // backend 这条路今天恒有消费者（`start_or_extract` 无条件传
                // `Some(Arc::new(local_stdio_consumer_guarded))`，那条线由
                // `the_production_entry_hands_the_stdio_consumer_down` 钉着）
                // ⇒ 生产上只有「消费者 panic」那一形到得了这里，而那一形兜底外壳已经
                // LOUD 记过一条。真常来 ⇒ 回来重判，别在这里补一个默认值。
                tracing::error!(
                    "本机后端这一命结束了，而那两维证据没有观测者（{unwitnessed:?}）—— \
                     死亡账这一笔不记：拿一个没人观测过的「说过话没有」去判，\
                     判出来的是编的（2026-07-09 那次死循环的判别式就是它）"
                );
                return;
            }
        };
        // ② 退出状态：`code` 在被信号打死时是 `None`，信号号在 `status` 里，
        //    而翻译它要 `ExitStatusExt`（宿主层的事，见 `outcome_of_status`）。
        let Some(status) = status else {
            tracing::error!("本机后端这一命结束了，而收尸没拿到退出状态 —— 账上不记");
            return;
        };
        let Some(outcome) = outcome_of_status(status) else {
            tracing::error!(
                "本机后端的退出状态里既没有退出码也没有信号号（{status:?}）—— 账上不记"
            );
            return;
        };
        let ev = crate::backend_policy::DeathEvidence {
            outcome,
            handshake,
            reader,
            // 这条路上进程真的起来过 ⇒ 没有「起不来」那一支的两个字段。
            start_failure: None,
        };
        after_death(
            crate::backend_policy::record_death(
                crate::backend_policy::local_ledger(),
                &ev,
                &mut crate::backend_policy::MonitorLog,
            ),
            then,
        );
    })
}

/// 「从来没起来」那条臂的**唯一生产喂点**：[`start_local_backend`] 的两个出口都从这里过。
///
/// ⚠ `reason` / `looked_at` **原样转**，不另写一份 —— 本文件那一族逐字的纪律：
/// 「两份措辞迟早对不上」。账上那一行里的原因与 `StartOutcome::Failed` 手上的那一句
/// **逐字相同**，由 `the_never_started_reason_is_the_same_string_the_caller_gets` 钉着。
fn note_never_started(out: StartOutcome) -> StartOutcome {
    // 起不来那一句同时是本机那一行要说的（[`local_backend`] 的 `Down`）；起成了 ⇒ 清掉。
    note_local_failed(out.failure().map(|(reason, _)| reason));
    if let Some((reason, looked_at)) = out.failure() {
        let ev = crate::backend_policy::DeathEvidence {
            outcome: crate::backend_policy::Outcome::NeverSpawned,
            // 进程一次都没存在过 ⇒ 它当然一个字节都没说过。这不是猜，是那条路的定义。
            handshake: crate::backend_policy::Handshake::NeverSpoke,
            // ★ **这条路上根本没有读端** ⇒ 明写「没观测到」，不冒充一次干净 EOF。
            reader: crate::backend_policy::ReaderEnd::NotObserved,
            start_failure: Some((reason.to_string(), looked_at.to_vec())),
        };
        shout_if_the_ledger_refused(crate::backend_policy::record_death(
            crate::backend_policy::local_ledger(),
            &ev,
            &mut crate::backend_policy::MonitorLog,
        ));
    }
    out
}

/// 「本机后端那一趟起着」：造出来时记上，丢掉时收掉（哪个出口都收）。
struct Starting;

impl Starting {
    fn on() -> Self {
        note_local_starting(true);
        Starting
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        note_local_starting(false);
    }
}

/// 从那一张表里挑出的这一格 ⇒ 手上这一版的后端字节；取不到 ⇒ 那句拒绝的话。起与停（[`this_version_bin`]）同一处读。
fn this_version_bytes(
    picked: Result<crate::byte_table::Picked, crate::byte_table::Refusal>,
) -> Result<(&'static str, &'static [u8]), String> {
    picked
        .map_err(|r| r.say(&copy_core::local_machine()))
        .and_then(|p| {
            p.build_id
                .map(|id| (id, p.bytes))
                .ok_or_else(|| copy_text("rsLocalBackendHost.local.noStamp", &[]))
        })
}

/// 这一版的落点（`~/.cc-monitor/bin` 里带构建标识的那一份，没放过就当场放）：停口上那一份别的构建时拿它跑 `--resident-stop`。
fn this_version_bin() -> Result<std::path::PathBuf, Said> {
    // 落点与起的那一趟同一个出处（`OwnBin::issue`）；家目录问不到 ⇒ 与起的那一趟同一句。
    let bin = crate::platform::own_fs::OwnBin::issue()
        .ok_or_else(|| Said::of("rsFilewinProc.bin.noHome", &[]))?;
    let this_machine = crate::byte_table::Key::this_machine();
    let embedded = this_version_bytes(crate::byte_table::choose(this_machine));
    resolve_backend_bin(&bin, embedded).map_err(|(said, _)| said)
}

/// P2s（`C8`②）：**起本机后端并把句柄存进 `LOCAL_BACKEND`**。
///
/// 从 `run()` 里抽出来，因为「再起」要走同一条路 —— 抽出来之前，
/// 那段宿主知识（落点目录 / 当前 arch / 平台注入）只在 `run()` 的一个块里存在，
/// 「停了还能起回来」就无从谈起。
///
/// **已经在跑就不重复起**：`C8`① 是「每台机各一个」。
///
/// # ⚠ 诚实边界 11b：这里的「一个」只到「**一个 monitor 进程内一份**」
///
/// 判据是 `LOCAL_BACKEND`（进程内的 `Mutex<Option<_>>`）⇒ 同机**两个 monitor 进程**
/// 仍然是两个后端，而且互相认不到。
///
/// 单实例插件各平台都注册（`lib.rs` 那处），但 Linux 上它靠会话总线：没有会话总线（或两个登录会话）时
/// 两个 monitor 仍能并存，会撞同一个 `~/.cc-monitor/bin/.<name>.partial`（临时名带进程 id 治的就是这个）。
pub fn start_local_backend() -> StartOutcome {
    // ★★ **锁全程持有**〔D 阶段补审 08-11 修，原版是阻塞级缺陷〕。
    //
    // # 原来错在哪
    //
    // 原判据是 `h.current_pid().is_some()`，而 `pid` 由 **supervise 线程**在 `cmd.spawn()`
    // 成功之后才 `store` —— 本函数返回时那个线程往往还没跑到那一行，`pid` 仍是 0。
    // ⇒ **串行点两下「起」就够**：第二次进来 `current_pid()` 是 `None`，门放行，
    // 起出 h2 并**覆盖** h1。h1 的句柄被 drop，但 `stopping`/`child` 都是 `Arc`
    // ⇒ 它的 supervise 线程照常活、子进程照常跑、崩了照常重起，**再没有任何代码能 `stop()` 它**。
    // 之后按「停」只 take 到 h2 ⇒ `backend_status` 回 `channel: true` / `pid: null`，
    // **「状态说停了」与「进程真没了」当场分叉** —— 正是 `P2s-Y2` 自陈要守的那件事，
    // 而 Y2 的实测走的是被绕开的另一条路径（它自己 spawn，不经本函数）。
    //
    // # 现在的不变量
    //
    // **句柄在表里 = 在跑**（`stop_local_backend` 会把它 `take` 走）⇒ 判据不再问 pid。
    // 并且**起停串行锁（[`LIFECYCLE`]）横跨整个起的过程**，把「检查」与「存句柄」之间那个窗口关掉；
    // 句柄表本身只在读写那一下拿 ⇒ 这一趟里释放 ~10MB、等绑口、握手的那几秒，查状态与退出那一臂不被挡住
    // （锁句柄表的话，`backend_status` 就得跟着等）。
    let _life = LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
    // 上一次被拒的那句下一步作废：这一趟被拒会重新写下。
    note_local_refused(None);
    // 这一趟起着 ⇒ 本机那台说「连接中」，起完（不论结局）收掉。
    let _starting = Starting::on();
    let g = LOCAL_BACKEND.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some() {
        return StartOutcome::AlreadyRunning;
    }
    // 句柄表只拿这一下：起的那几秒里不攥着它（查状态与退出那一臂要读它）；「查」与「存」之间由上面那把串行锁关窗。
    drop(g);
    // ★ 常驻那条路也算「在跑」。
    //
    // ⚠ 写 `DETACHED` 的只有起 / 停，都在 [`LIFECYCLE`] 里 ⇒ 这里**没有**第二个窗口。
    // 上面那一段头注花了一整段讲的就是「检查」与「存句柄」之间那个窗口，
    // 常驻这条路不许把它重新开出来。
    if is_detached() {
        return StartOutcome::AlreadyRunning;
    }
    // 两样宿主知识在这里给（backend 层不认识它们）：
    //   · 落点 `~/.cc-monitor/bin`：与远端自部署同一个目录，但**文件名带 build_id**
    //     ⇒ 与远端那份结构上不可能撞（理由见 `extract_embedded_to` 头注的 D1 段）。
    //   · 这台机器的 (OS, arch)：`byte_table::choose` 按它挑内嵌字节（下面那一段）；取不到时交进去的是那句拒绝的话，原样交出、不伪造理由。
    //     家目录问不到 ⇒ 没有落点可放，照「无主目录」说（不发明一个目录）。
    let Some(bin) = crate::platform::own_fs::OwnBin::issue() else {
        return note_never_started(StartOutcome::Failed {
            reason: Said::of("rsFilewinProc.bin.noHome", &[]),
            looked_at: Vec::new(),
        });
    };
    let extract_dir = bin.dir().to_path_buf();
    // 〔RK1 小尾巴〕本机上第一个建 `~/.cc-monitor` 的就是这里（释放后端二进制之前）⇒ 先把这一层按「只给本人」建好；
    //   `bin/` 那一层由释放那一步照旧建。建不了不挡起后端（释放那一步会出声说它自己的失败）。
    if let Some(home_dir) = extract_dir.parent() {
        if let Err(e) = crate::platform::fs::ensure_private_dir(home_dir) {
            tracing::warn!("{}（{}）", e.said, e.raw());
        }
    }
    // **本机的字节也按 (OS, arch) 从那一张表里取**（规矩 4：本机只是「目标机器恰好是自己」）。
    //
    //  今天 `byte_table::choose` 按这台机器的键查表：Windows 那一格就是这一份产物
    //  按 `TARGET` 内嵌的那份，Linux 那一格是 musl（开发树只有原生那份时给原生那份），不承诺 / 没带 ⇒ 那句拒绝的话。
    let this_machine = crate::byte_table::Key::this_machine();
    let embedded = this_version_bytes(crate::byte_table::choose(this_machine));
    // ★★ **先走常驻那条路** —— 认得出已有实例就接上它，没有就起一个脱离的。
    //
    // 这就是「怎么起」那个注入点：`start_detached` 是**这一层**（宿主知识层）的东西，
    // 它认识 `process_group(0)` / `/proc` / `~/.cc-monitor`，而 `backend/` 那半一样都不许认识
    // （`platform_home_guard::platform_forms_live_only_at_home` 的禁针含 `std::os::unix`）。
    // 走不了（平台不支持 / `CCM_NO_DETACH` 关掉了）才回落到下面那条今天的路。
    // **中转不再是 monitor 另起的第三个进程**：它住本机常驻后端进程里，
    //   由后端自己 `bind`（`relay::listen::host`）。monitor 这一侧只剩一件事 —— 起后端时把
    //   那份环境交给它（[`backend_env`]），**两条载体同一份**（常驻 / 被监护的 stdio）。
    let handed = backend_env();
    // `embedded` 里可能是那句拒绝的话（`String`），不再是 `Copy` ⇒ 常驻那条拿一份拷贝。
    let resolve = || resolve_backend_bin(&bin, embedded.clone());
    let landing = extract_dir.join(local_backend::local_ccm_entry_name());
    match start_detached(&resolve, &landing, &handed) {
        // ★ 这是本函数**两个**返回 `Failed` 的出口之一 —— 都从 `note_never_started` 过。
        DetachOutcome::Done(out) => return note_never_started(out),
        DetachOutcome::NotTaken => {}
    }
    // 不脱离的那一支：监护着起，存好句柄再等它说上话（[`start_supervised`]）。
    let resolved = start_supervised(backend_supervise_events(), |events| {
        let (resolved, sup) = local_backend::start_or_extract(
            &bin,
            embedded,
            // ★ backend 这条监护路的死亡账**就记在这个闭包里**（`backend_supervise_events` 的头注）。
            events,
            // ★：起进程那一下的三条答案由**宿主**给（backend 那半不认识平台）。
            crate::spawn_managed::local_backend_supervised(),
            // 与常驻那条路交的是**同一份**（上面那个 `handed`）。
            handed,
            // 同上：放不放问手上那份字节自己。
            &crate::backend_once::ask_place_verdict,
        );
        if let Some(h) = sup {
            let mut g = LOCAL_BACKEND.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(h);
            // 记下被监护那一份的二进制（给窗口导 `CCM_BACKEND_BIN`，见 [`running_backend_bin`]）。
            if let Resolved::Found(p) = &resolved {
                *SUPERVISED_BIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
            }
        }
        resolved
    });
    // ★ 另一个返回 `Failed` 的出口，同样从 `note_never_started` 过。
    note_never_started(match resolved {
        Resolved::Found(p) => StartOutcome::Started(p),
        Resolved::Missing { reason, looked_at } => StartOutcome::Failed { reason, looked_at },
    })
}

/// 被监护那一支（不脱离的平台 · 关掉脱离时）：`start` 拿着包了一层的 `events` 去起，起出监护 ⇒ 等这一命说上话（本机通道登记上）
/// 或先结束再回 —— 与常驻那条起完等它听上同一个等法（[`wait_listening`] · [`AFTER_SPAWN_LISTEN_WITHIN`]），起完到握手之间本机那一行是「连接中」。
/// 没起出监护 ⇒ 那一层随 `start` 丢掉，当场回。
fn start_supervised<R>(
    events: std::sync::Arc<dyn Fn(local_backend::SuperviseEvent) + Send + Sync>,
    start: impl FnOnce(std::sync::Arc<dyn Fn(local_backend::SuperviseEvent) + Send + Sync>) -> R,
) -> R {
    let (ended_tx, ended) = std::sync::mpsc::channel::<String>();
    let ended_tx = std::sync::Mutex::new(ended_tx);
    let out = start(std::sync::Arc::new(move |e| {
        let how = match &e {
            local_backend::SuperviseEvent::Exited { code, .. } => Some(format!("code={code:?}")),
            local_backend::SuperviseEvent::GaveUp { reason, .. } => Some(reason.clone()),
            local_backend::SuperviseEvent::Started { .. } => None,
        };
        events(e);
        if let Some(how) = how {
            // 告诉起它的那一趟别再等：那一趟已经等到握手回去了，就没人要这一声。
            ended_tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send(how)
                .discard(Why::PeerGone);
        }
    }));
    let spoke = wait_listening(
        std::path::Path::new(cmd_wire::LOCAL),
        || Ok(crate::inbound_client::local_client().map(|_| ())),
        || match ended.try_recv() {
            Ok(how) => Some(how),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(String::new()),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        },
        Some(AFTER_SPAWN_LISTEN_WITHIN),
        std::time::Instant::now,
        listen_pause,
    );
    if let Err(e) = spoke {
        tracing::info!("被监护的本机后端起完没等到握手：{}", e.said);
    }
    out
}

/// 起来时起本机后端：结局交给 `then`。
pub fn start_at_launch(then: impl FnOnce(StartOutcome) + Send + 'static) {
    start_off_thread(start_local_backend, then)
}

/// 起来时那一趟起本机后端：在自己的线程上起（窗口第一屏不等它听口、握手），调用方当场返回。
fn start_off_thread(
    start: impl FnOnce() -> StartOutcome + Send + 'static,
    then: impl FnOnce(StartOutcome) + Send + 'static,
) {
    if let Err(e) = std::thread::Builder::new()
        .name("local-backend-start".into())
        .spawn(move || then(start()))
    {
        tracing::error!("起本机后端那条线程起不来：{e}");
    }
}

/// 本机独有的两个读数（远端没有对应物：那个进程在别人机器上）。
pub fn local_pid_and_attempts() -> Result<(Option<u32>, Option<u32>), Said> {
    let g = LOCAL_BACKEND
        .lock()
        .map_err(|e| Said::with_raw(copy_text("reason.code.bug", &[]), &e))?;
    if let Some(h) = g.as_ref() {
        return Ok((h.current_pid(), Some(h.attempts())));
    }
    // ★ 常驻那条路。`attempts` 这里**恒 `None`** 而不是 0 ——
    // 那一格的含义是「监护器起过它几次」，而常驻这条路**没有监护器**（`K14` 裁的第一档）。
    // 报 0 会让 UI 显示一个看起来正常的数，而它背后没有任何东西在数。**空值 ≠ 0。**
    let d = DETACHED
        .lock()
        .map_err(|e| Said::with_raw(copy_text("reason.code.bug", &[]), &e))?;
    Ok(match d.as_ref() {
        Some(h) if h.pid != 0 => (Some(h.pid), None),
        Some(_) => (None, None),
        None => (None, None),
    })
}

// ════════════════════════════════════════════════════════════════════════════
// **本机中转住本机常驻后端进程里** —— monitor 只交端口与凭据路径
// ════════════════════════════════════════════════════════════════════════════
//
// 中转 ＋ 上游选择住本机常驻后端进程，对外端口由它绑；monitor 不单独起 / 收中转（本机固定两个进程）。
// monitor 若另监护一个中转子进程，跨 monitor 重启就认不出上一次那一个 ⇒ 孤儿必然。
// - 起：后端流模式进程被交了端口就在本进程里起（`src/backend/relay/listen.rs::host`）；
// - 收：随常驻后端按「退出行为」留或退，monitor 一行都不管；
// - 在不在：起会话那一发由那台的 `ccm` 在最终 exec 那一处判；界面上那几格由本机常驻后端自己答（`accounts-list` 每号的徽章）；

/// 起本机后端时交给它的那份**环境**。起它的两条载体（常驻那条 `start_detached` 的 `extra_env` ·
/// 被监护那条 `local_backend::start_or_extract` 的 `envs`）与停它的那一趟（[`run_resident_stop`]）交的是**同一份**。
///
/// - 中转端口**显式交**：注入侧（`payload::RELAY_PORT`）与后端里 bind 的是同一个值；后端那一侧没有缺省值。
/// - 家：只在本进程设了 `CCM_DATA_DIR`（隔离跑）时交那一格，原值；没设 ⇒ 缺席，两侧都按家目录推 `~/.cc-monitor`。
///   凭据文件 · 历史注解都住家里，由那台后端按家自己推，这里不交任何「另指位置」的路径。
/// - 数据目录：不交。设置里那一格住本机后端的 `prefs.json`（`agentHomes`），后端起来时自己读、自己交成那一家的环境变量。
pub(crate) fn backend_env() -> Vec<(String, String)> {
    backend_env_from(&|k| std::env::var(k).ok())
}

/// [`backend_env`] 的本体（环境取值器注入，判据不改进程环境）。
pub(crate) fn backend_env_from(get: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let [port_env, home_env] = HANDED_ENVS;
    let mut envs = vec![(port_env.into(), relay_route_core::PORT.to_string())];
    if let Some(v) = get(home_env).filter(|v| !v.trim().is_empty()) {
        envs.push((home_env.into(), v));
    }
    envs
}

/// P2s（`C8`②）：停本机后端。**句柄取走**（`take`）而不是留着 ——
/// `stop()` 之后那个句柄就是死的（`stopping` 永久置位），留着只会让下一次「起」
/// 误以为还在跑。
pub fn stop_local_backend() -> Result<crate::remote_resident::StopAnswer, Said> {
    use crate::remote_resident::StopAnswer;
    // 起停串行：一趟停从头到尾攥着它（句柄表只在读写那一下拿）。
    let _life = LIFECYCLE
        .lock()
        .map_err(|e| Said::with_raw(copy_text("reason.code.bug", &[]), &e))?;
    // 中转住本机后端进程里 ⇒ 停后端就是停中转，这里不再另收一个。
    // ★ 常驻那条路的「停」。
    if let Some(r) = stop_detached() {
        return r;
    }
    let taken = LOCAL_BACKEND
        .lock()
        .map_err(|e| Said::with_raw(copy_text("reason.code.bug", &[]), &e))?
        .take();
    match taken {
        // 被监护那条（Windows / `CCM_NO_DETACH`）：`SuperviseHandle::stop()` 直接杀子进程 —— 如实报「强杀」。
        Some(h) => {
            let pid = h.current_pid();
            h.stop();
            *SUPERVISED_BIN.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Ok(StopAnswer::killed_here(pid))
        }
        // 两样句柄都没有：口上仍可能有人在听（上一版 app 留下的、起的时候被拒没接上的那一份）⇒ 照样停它，不谎报「没在跑」。
        None => match crate::config::resolve_monitor_data_dir() {
            Some(home) => stop_listener_on(
                &relay_route_core::listen_socket_for(&home),
                &this_version_bin,
                RESIDENT_STOP_DEADLINE,
            ),
            None => Ok(StopAnswer::not_running_here()),
        },
    }
}

/// 停这个家的口上那一位（我们手上没有它的句柄）：没人在听 ⇒ 没在跑（落点都不要）；有 ⇒ 拿这一版的落点跑一次 `--resident-stop`
/// （它在同一个家里按套接字的对端认人，跟口上那一份是哪一版无关），照它的结局说。停成了 ⇒ 口上那一份别的构建与被拒那一句一起清掉。
/// [`stop_local_backend`] 的「停」「重启」与本机［更新］都走这一段。**调用方攥着 [`LIFECYCLE`]**。
fn stop_listener_on(
    sock: &std::path::Path,
    bin: &dyn Fn() -> Result<std::path::PathBuf, Said>,
    deadline: std::time::Duration,
) -> Result<crate::remote_resident::StopAnswer, Said> {
    use crate::remote_resident::StopAnswer;
    if own_chan::connect_blocking(sock).is_err() {
        return Ok(StopAnswer::not_running_here());
    }
    let answer = run_resident_stop_within(&bin()?, deadline)?;
    note_local_foreign(None);
    note_local_refused(None);
    Ok(answer)
}

// ══ 取 shim 那个唯一入口的**跨文件出口** ════
//
// `local_backend.rs` 的三个落点也要走这个口 ⇒ 这个测试模块必须 `pub(crate)`，
// 它们按 `crate::local_backend_host::tests::demand_tmux_shim(..)` 取。
// `guard_core::test_module_ranges` 按**形状**剥可见性修饰（`guard_core::strip_visibility`），
// `pub(crate) mod tests {` 照样认成测试段，不用私有模块 ＋ 重导出绕一道。
// ─── 本机后端起没起来 ───────────────────────────────────────────────────────────
// 各台（含本机）的状态成品由本机后端定（`deploy::machine`）；本机后端没起来时没人能替它说话，
// 起没起 · 口上占着谁 · 起的时候被拒是这台电脑上的进程的事实，由这里说（[`LocalBackend`]）。

use crate::ui_contract::LocalBackend;

/// 本机那个口上占着的、构建与这一版不同的后端（多半是上一版 app 脱离起、退出没停的那一份；也可能是终端里先敲 `ccm` 起的）：
/// 它相对这一版的新旧（那台答的）与住不住我们这个家。起本机后端那一趟探口时记（[`probe_listen_socket`]）；是我们这一版 / 没人 / 停掉了 ⇒ 清掉。
static LOCAL_FOREIGN: std::sync::Mutex<Option<Foreign>> = std::sync::Mutex::new(None);

/// 本机后端起没起来变了之后往外推一帧的出口（壳起来时装上：发 `local-backend` 事件）。没装 ⇒ 不推。
type LocalOut = Box<dyn Fn(LocalBackend) + Send + Sync>;
static LOCAL_OUT: std::sync::OnceLock<LocalOut> = std::sync::OnceLock::new();

/// 装推送出口（只装一次）。
pub(crate) fn install_local_backend_out(out: impl Fn(LocalBackend) + Send + Sync + 'static) {
    if LOCAL_OUT.set(Box::new(out)).is_err() {
        tracing::warn!("[local-backend] 推送出口装了第二次，沿用第一次那个");
    }
}

/// 本机后端起没起来可能变了（通道接上 / 断了 · 口上换了人 · 正在起 · 被拒）⇒ 推一帧。
pub(crate) fn local_backend_changed() {
    if let Some(out) = LOCAL_OUT.get() {
        out(local_backend_now());
    }
}

/// 记下（或清掉）本机口上那一份别的构建。
fn note_local_foreign(foreign: Option<Foreign>) {
    *LOCAL_FOREIGN.lock().unwrap_or_else(|e| e.into_inner()) = foreign;
    local_backend_changed();
}

/// 起本机后端被拒（口上有东西、接不上）时那一句下一步；每次起之前清掉（[`start_local_backend`]）。
static LOCAL_REFUSED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// 记下（或清掉）起本机后端被拒的那一句下一步。
pub(crate) fn note_local_refused(next: Option<&str>) {
    *LOCAL_REFUSED.lock().unwrap_or_else(|e| e.into_inner()) = next.map(str::to_string);
    local_backend_changed();
}

/// 上一趟起本机后端起不来的那一句（`StartOutcome::Failed.reason`，原样）：本机那一行没起来时说它；
/// 只在「从来没起来」那个喂点写（[`note_never_started`]），起成了清掉。
static LOCAL_FAILED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// 记下（或清掉）起不来的那一句。
pub(crate) fn note_local_failed(said: Option<&str>) {
    *LOCAL_FAILED.lock().unwrap_or_else(|e| e.into_inner()) = said.map(str::to_string);
    local_backend_changed();
}

/// 本机后端那一趟起着没有（[`start_local_backend`] 起止各记一次）。
static LOCAL_STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 记下本机后端起着 / 起完了。
pub(crate) fn note_local_starting(on: bool) {
    LOCAL_STARTING.store(on, std::sync::atomic::Ordering::SeqCst);
    local_backend_changed();
}

/// 本机后端此刻起没起来（通道在不在现看）。
pub(crate) fn local_backend_now() -> LocalBackend {
    let channel = crate::inbound_client::local_client().is_some();
    local_backend(channel)
}

/// 本机后端起没起来：通道在 ⇒ 连着；正在起 ⇒ 正在起（到「启动 cc-monitor」那一步）；
/// 不在而口上占着别的构建 ⇒ 照探口时那台答的新旧说旧 / 新（不可比 ⇒ 照没起来说）；别的 ⇒ 没起来。
/// 被拒那一句下一步只在没连着时带。
/// 这里只交关系与原因：点 · 语气 · 词 · 句 · 按钮字照同一张字表（[`copy_core::machine`]），壳不自己挑。
pub(crate) fn local_backend(channel: bool) -> LocalBackend {
    use cmd_wire::attach::Relation;
    use cmd_wire::machine::{FixButton, MachineFix};
    use copy_core::machine::{label, local, Local};
    if channel {
        return LocalBackend::Up;
    }
    let lock = |m: &'static std::sync::Mutex<Option<String>>| {
        m.lock().unwrap_or_else(|e| e.into_inner()).clone()
    };
    let machine = copy_core::local_machine();
    if LOCAL_STARTING.load(std::sync::atomic::Ordering::SeqCst) {
        let l = local(Local::Starting, &machine);
        return LocalBackend::Starting {
            dot: l.dot,
            tone: l.tone,
            word: l.word,
            said: l.said,
        };
    }
    let next = lock(&LOCAL_REFUSED);
    let foreign = LOCAL_FOREIGN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let relation = foreign
        .as_ref()
        .map_or(Relation::Incomparable, |f| f.relation);
    // 住我们这个家的上一版 ⇒ 只有［更新］＝ 用这一版的落点停掉它（[`stop_local_backend`]）再起这一版，不叫人去结束进程；
    // 别的起不来那几样只有一颗：［重试］＝ 再起一次本机后端（带被拒那一句下一步）。
    let ours_older = matches!(relation, Relation::Older) && foreign.is_some_and(|f| f.same_home);
    let (fix, next) = if ours_older {
        (MachineFix::Update, None)
    } else {
        (MachineFix::Retry, next)
    };
    let fixes = vec![FixButton {
        fix,
        label: label(fix),
    }];
    let failed = lock(&LOCAL_FAILED);
    let case = match relation {
        Relation::Older => Local::Older,
        Relation::Newer => Local::Newer,
        // 起不来过 ⇒ 说起不来的那一句（没带后端 · 释放失败 · 起了接不上 · 被拒）；没有 ⇒ 只说没在跑。
        Relation::Same | Relation::Incomparable => Local::Down {
            failed: failed.as_deref(),
        },
    };
    let l = local(case, &machine);
    let (dot, tone, word, said) = (l.dot, l.tone, l.word, l.said);
    match relation {
        Relation::Older => LocalBackend::Older {
            dot,
            tone,
            word,
            said,
            fixes,
            next,
        },
        Relation::Newer => LocalBackend::Newer {
            dot,
            tone,
            word,
            said,
            fixes,
            next,
        },
        Relation::Same | Relation::Incomparable => LocalBackend::Down {
            dot,
            tone,
            word,
            said,
            fixes,
            next,
        },
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/shell/local_backend_host_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../../../../tests/frontend/shell/own_chan_any_os_tests.rs"]
mod own_chan_any_os_tests;
