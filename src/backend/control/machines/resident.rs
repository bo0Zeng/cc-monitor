//! 常驻后端的起 · 找 · 接 · 停（本机远端同形）。
//!
//! 三条一次性子命令，由 monitor 经本机常驻后端的链路在远端跑（本机那一份由宿主 `local_backend_host` 起 / 停，停也经 `--resident-stop`）：
//! - `--resident-ensure [--replace]`：这台家里那个套接字（`relay_route_core::listen_socket_for`）上已有人在听 ⇒ 不再起；
//!   没人 ⇒ 起一个脱离的自己（常驻载体，只交 `CCM_RESIDENT=1`）。回一行 `{"pid":n|null}`。本进程不等任何东西（零定时器）。
//!   「已有人在听」只认内核报的对端 pid，不读 hello。
//!   `--replace`：问在听的那一位它是哪一版（hello，限时）——不比自己旧 ⇒ 不动它；比自己旧 · 说不出（到点没写 hello）⇒ 按下面那个停法停掉、再起。
//!   回 `{"pid":n|null,"replaced":bool}`。停与起之间攥着 `<家>/run/swap/` 那把锁（两端同时换一台时不交错）。
//! - `--resident-attach`：**小中继**（机器那一功能的托管进程那一形，单线程运行时：[`attach_hosted`]）。连这台的套接字，stdin → 套接字、套接字 → stdout 原样对拷，任一边断就退。
//!   monitor 经 ssh exec 跑它（ssh 证明了本人，它在那台以本人身份连本人通道）；断开 ⇒ stdout 回一行
//!   `{"attach":"refused","reason":"absent"|"unreachable"}` 再退（monitor 读第一行就分得出）。
//! - `--resident-call --stdin-line --within-ms <毫秒> [--tz <IANA 名>]`：**问这台的常驻一条帧命令**（stdin 一行 `{cmd, args}`）。
//!   连套接字 → 读 hello → 交 attach 行（在看名单交空的：只问不看）→ 发请求 → 等那一条应答（别的帧略过）→ stdout 一行回包、退出 0；
//!   失败 ⇒ stderr 一行失败信封（常驻答的码原样）、退出 2。没人在听 ⇒ `resident_absent`（不起一个冷的顶上：后端是给定的）。
//!   等多久只归发起方（`--within-ms` 必给，缺 ⇒ `bad_args`），经期限原语 `platform::child::bounded` 那一处有界等待；
//!   发起方先走了（ssh 断开：stdout 的读端没人了，`stdout_gone`）⇒ 不等到期限、什么都不写、退出 2。
//!   后端问后端的那一跳（`dial/remote_ask.rs::ask_resident`）经 ssh exec 跑它。
//! - `--resident-stop [--grace <秒>]`：**同机监督者**那一形（k8s `terminationGracePeriodSeconds` · systemd `TimeoutStopSec`）：
//!   连这台的套接字问在听的是谁（对端 pid 由内核报，不靠盘上的记录，不读 hello：卡住不写 hello 的照样停得掉）→ SIGTERM（它排空后自己退）→ 在宽限期内等内核通知 →
//!   到点 SIGKILL → 回 `{"stopped":"graceful"|"killed"|"not_running","pid":n|null,"said":"…"}`（said 是写好的那一句，壳与界面照抄）。
//!   等待住这个一次性进程里，常驻后端的事件循环不加定时器（`clippy.toml` 的 `disallowed-methods`，调用处就地放行）。
//!
//! 门牌按这台的家算（`~/.cc-monitor`，隔离跑时 `CCM_DATA_DIR`）⇒ 一台机器一个家一个常驻后端，与 Claude 目录、与哪一家 agent 都无关。
//! 套接字 · 目录独占锁都住 `<家>/run/`，由常驻后端自己写（本机远端一个写者）；没有钥匙（门由内核给：目录 `0700` ＋ 对端 uid，`own-chan`）。

use crate::platform::child::{Child, ChildFail, Deadline};
use crate::platform::child_env::OWN_ENVS;
use crate::platform::fs::{Own, OwnLock, OwnPath};
use cap_core::{Cap, Over};
use std::path::{Path, PathBuf};

use copy_core::copy_text;
use copy_core::said::Said;
use copy_core::{Discard, Why};

/// `--resident-ensure` 起子进程时的流模式起参（每条连接要什么按它自己那一行 attach 定）。与本机宿主 `LOCAL_STREAM_ARGS` 同一组。
/// 打头的 `--`：后面是后端的词（本二进制就叫 `ccm`，没有它整行交给 claude）；流模式显式词（零参数是起会话）。
pub(crate) const DEFAULT_STREAM_ARGS: &[&str] =
    &["--", crate::wire::cli_words::STREAM_FLAG_EXPLICIT];

/// 宽限期默认值（毫秒）。**必须大于**常驻后端自己的退出排空上限（`wire::drain::DRAIN_DEADLINE`）：
/// 后端先把「哪几条没做完」说出来、自己退；强杀只兜它连那一步都走不到的情形。关系由 `resident_tests` 钉住。
pub(crate) const STOP_GRACE_MS: u32 = 35_000;
/// 强杀之后再等它没了的上限（毫秒）：SIGKILL 是立刻的，还在 ⇒ 卡在内核里（D 态），如实报「没停掉」。
pub(crate) const KILL_WAIT_MS: u32 = 5_000;
/// `--grace` 的上限（秒）：再大就没有意义（monitor 那头一次性那一趟的期限先到）。
const GRACE_MAX_SECS: u32 = 3_600;

// 远端常驻后端自己的 stderr 诊断文件（家目录相对）：常量住布局表。
use relay_route_core::BACKEND_STDERR_LOG_REL;

fn home() -> Option<PathBuf> {
    crate::platform::paths::home_dir()
}

/// 本账号在账号数据库里的家目录（不看 `$HOME`；沙箱那一判的对照物）。
pub fn account_home() -> Option<PathBuf> {
    crate::platform::paths::account_home()
}

/// 一次性子命令的错误出口：stderr 一行失败信封（`{code, said, detail, data?}`）、退出 2（协议 v1 §3）—— 与 CLI 控制面同一份信封。
/// 两条子命令在复制详情「命令」那一项里的名字。
const ENSURE: &str = "resident-ensure";
const STOP: &str = "resident-stop";
const ATTACH: &str = "resident-attach";
const CALL: &str = "resident-call";

fn fail(cmd: &str, code: &str, said: impl Into<copy_core::said::Said>) -> i32 {
    crate::wire::detail::emit_err(cmd, code, said)
}

/// `--resident-ensure [--replace]`。`hosted`：[`ensure`] 备好的额外环境 —— 中转口 · 诊断文件那两格
/// （控制面不引中转宿主那一包）。
pub(crate) fn run_ensure(args: &[String], hosted: &[(&str, String)], own: &Own) -> i32 {
    let (Some(home), Some(dh)) = (home(), crate::platform::paths::data_home()) else {
        return fail(ENSURE, "no_home", copy_text("beResident.home.missing", &[]));
    };
    let replace = args.iter().any(|a| a == "--replace");
    // 换装锁：从「问在听的是谁」到起新的那一下都攥着（两端同时换一台 ⇒ 后到的看见的是先到的刚起的那一位）。
    let _swap = match replace.then(|| swap_lock(own)).transpose() {
        Ok(l) => l,
        Err(e) => return fail(ENSURE, "replace_failed", e),
    };
    if replace {
        // 旧的不先让出锁，新的必然起不来 ⇒ 与「停」同一个停法（等它真退了再起）。
        match swap_out(own, crate::common::id::BUILD_ID, STOP_GRACE_MS) {
            Ok(Swap::Kept(pid)) => {
                println!("{}", serde_json::json!({ "pid": pid, "replaced": false }));
                return 0;
            }
            Ok(Swap::Cleared(_)) => {}
            Err(e) => return fail(ENSURE, "replace_failed", e),
        }
    } else {
        match listening_pid(&dh) {
            // 已有人在听 ⇒ 不再起（起了也拿不到锁）。
            Ok(Some(pid)) => {
                println!("{}", serde_json::json!({ "pid": pid, "replaced": false }));
                return 0;
            }
            Ok(None) => {}
            Err(e) => return fail(ENSURE, "spawn_failed", e),
        }
    }
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            return fail(
                ENSURE,
                "spawn_failed",
                copy_core::said::Said::with_raw(copy_text("beResident.spawn.noSelf", &[]), &e),
            )
        }
    };
    use crate::platform::child::Started;
    let not_up = |s: &Started| {
        fail(
            ENSURE,
            "spawn_failed",
            copy_text(
                "beResident.spawn.failed",
                &[
                    ("exe", &exe.display().to_string()),
                    ("why", &s.not_up(RESIDENT_UP_WITHIN).unwrap_or_default()),
                ],
            ),
        )
    };
    let env = match child_env(&home, hosted) {
        Ok(env) => env,
        Err(why) => return fail(ENSURE, "no_home", why),
    };
    match spawn_detached(&exe, &env) {
        Ok(Started::Ready { pid }) => {
            println!("{}", serde_json::json!({ "pid": pid, "replaced": replace }));
            0
        }
        // 抢口抢输了：这一刻有别的一位起来在听了 ⇒ 报在听的那一位（同「已有人在听」）。
        Ok(
            lost @ Started::Exited {
                code: Some(crate::wire::listen::EXIT_ADDR_IN_USE),
                ..
            },
        ) => match listening_pid(&dh) {
            Ok(Some(pid)) => {
                println!("{}", serde_json::json!({ "pid": pid, "replaced": false }));
                0
            }
            _ => not_up(&lost),
        },
        Ok(other) => not_up(&other),
        Err((code, e)) => fail(ENSURE, code, e),
    }
}

/// `--resident-attach`：小中继。连这台的套接字，两向原样对拷，任一边断就退（退出码 0）；
/// 断开 ⇒ stdout 一行拒绝（理由闭集，`listen::refusal_line`）、退出 2。本体在 [`relay`]。
pub async fn attach() -> i32 {
    let Some(dh) = crate::platform::paths::data_home() else {
        return fail(ATTACH, "no_home", copy_text("beResident.home.missing", &[]));
    };
    relay(&dh, tokio::io::stdin(), tokio::io::stdout()).await
}

/// 小中继本体（进程交 stdin · stdout，判据交管道）：先把那台的 hello 交下去，再读客户端的第一行、置上「经小中继」再交
/// （[`mark_via_attach`]）。置了记号的那一行被那台拒成认不得（`REFUSE_MALFORMED`）⇒ 那台早于这一格、本来就不分本端别台：
/// 重连一次、交客户端原样那一行（再拒就照实交下去，客户端当旧）；之后两向原样对拷。
pub(crate) async fn relay<I, O>(dh: &Path, stdin: I, mut stdout: O) -> i32
where
    I: tokio::io::AsyncRead + Unpin,
    O: tokio::io::AsyncWrite + Unpin,
{
    use comms_inward::line::{read_capped_line, CappedLine};
    use tokio::io::AsyncWriteExt as _;
    let (mut down, mut up) = match relay_open(dh).await {
        Ok(x) => x,
        Err(e) => {
            let reason = relay_refusal(e.kind());
            eprintln!("resident-attach: {e}");
            stdout
                .write_all(crate::wire::listen::refusal_line(reason).as_bytes())
                .await
                .discard(Why::DeadLink);
            stdout.flush().await.discard(Why::DeadLink);
            return 2;
        }
    };
    let mut stdin = tokio::io::BufReader::new(stdin);
    // 常驻接下连接就写 hello：先交下去（客户端不等它就写 attach 行，那一行在 stdin 里等着）。
    let mut hello = Vec::new();
    if !matches!(
        read_capped_line(&mut down, &mut hello, HELLO_CAP).await,
        Ok(CappedLine::Line)
    ) {
        return 0;
    }
    hello.push(b'\n');
    if stdout.write_all(&hello).await.is_err() || stdout.flush().await.is_err() {
        return 0;
    }
    // 第一行超了上限 ⇒ 这一趟结束（常驻照样会拒）。
    let mut first = Vec::new();
    if !matches!(
        read_capped_line(&mut stdin, &mut first, crate::wire::listen::ATTACH_LINE).await,
        Ok(CappedLine::Line)
    ) {
        return 0;
    }
    let marked = mark_via_attach(&first);
    if relay_send(&mut up, &marked).await.is_err() {
        return 0;
    }
    if marked != first {
        let mut reply = Vec::new();
        if !matches!(
            read_capped_line(&mut down, &mut reply, ATTACH_REPLY_CAP).await,
            Ok(CappedLine::Line)
        ) {
            return 0;
        }
        if refused_as_malformed(&reply) {
            if let Some((d, u, r)) = relay_unmarked(dh, &first).await {
                (down, up, reply) = (d, u, r);
            }
        }
        reply.push(b'\n');
        if stdout.write_all(&reply).await.is_err() || stdout.flush().await.is_err() {
            return 0;
        }
    }
    tokio::select! {
        _ = async {
            tokio::io::copy(&mut stdin, &mut up).await.discard(Why::DeadLink);
        } => {}
        _ = async {
            // 套接字那头走了 / stdout 写不出去（ssh 通道关了），两种都是这一趟结束，退出就是交代
            tokio::io::copy(&mut down, &mut stdout)
                .await
                .discard(Why::DeadLink);
            stdout.flush().await.discard(Why::DeadLink);
        } => {}
    }
    0
}

type RelayDown = tokio::io::BufReader<tokio::io::ReadHalf<own_chan::Stream>>;
type RelayUp = tokio::io::WriteHalf<own_chan::Stream>;

async fn relay_open(dh: &Path) -> std::io::Result<(RelayDown, RelayUp)> {
    let sock = own_chan::connect(&relay_route_core::listen_socket_for(dh)).await?;
    let (down, up) = tokio::io::split(sock);
    Ok((tokio::io::BufReader::new(down), up))
}

/// 那一行是「认不得这一形 attach 行」那一句拒绝。
fn refused_as_malformed(line: &[u8]) -> bool {
    matches!(
        cmd_wire::attach::AttachReply::of(&String::from_utf8_lossy(line)),
        Some(cmd_wire::attach::AttachReply::Refused { reason })
            if reason == cmd_wire::attach::REFUSE_MALFORMED
    )
}

/// 早于「经小中继」那一格的常驻：重连、读掉它的 hello（客户端已收过一份）、交原样那一行、读回话。
/// 哪一步不成 ⇒ `None`（照第一回的拒绝交下去）。
async fn relay_unmarked(dh: &Path, first: &[u8]) -> Option<(RelayDown, RelayUp, Vec<u8>)> {
    use comms_inward::line::{read_capped_line, CappedLine};
    let (mut down, mut up) = relay_open(dh).await.ok()?;
    let mut hello = Vec::new();
    if !matches!(
        read_capped_line(&mut down, &mut hello, HELLO_CAP).await,
        Ok(CappedLine::Line)
    ) {
        return None;
    }
    relay_send(&mut up, first).await.ok()?;
    let mut reply = Vec::new();
    if !matches!(
        read_capped_line(&mut down, &mut reply, ATTACH_REPLY_CAP).await,
        Ok(CappedLine::Line)
    ) {
        return None;
    }
    Some((down, up, reply))
}

async fn relay_send(up: &mut RelayUp, line: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt as _;
    up.write_all(line).await?;
    up.write_all(b"\n").await?;
    up.flush().await
}

/// 小中继交套接字的第一行（不带换行）：是 JSON 对象且带 `attach` 键（attach 行）⇒ 置上 `via_attach: true`（这条连接经小中继、是别台；
/// 客户端自己写没写、写的什么都一样），别的格原样；别的行（流那一行 · 不是 JSON）原样。
pub(crate) fn mark_via_attach(line: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<serde_json::Value>(line) {
        Ok(serde_json::Value::Object(mut m)) if m.contains_key("attach") => {
            m.insert("via_attach".into(), serde_json::Value::Bool(true));
            serde_json::to_vec(&m).unwrap_or_else(|_| line.to_vec())
        }
        _ => line.to_vec(),
    }
}

/// 登记处那一格「认参数」（机器那一功能的托管进程那一形）：正好两个词 `-- --resident-attach` ⇒ 交回从那个词起的那一串；多跟的不认。
pub fn attach_args(args: &[String]) -> Option<&[String]> {
    match args {
        [end, word] if end == "--" && word == relay_route_core::RESIDENT_ATTACH => Some(&args[1..]),
        _ => None,
    }
}

/// 登记处那一格「跑它」：小中继在自己那一个单线程运行时上跑（只搬字节，不起后端那个按核数开工作线程的运行时）。
pub fn attach_hosted(_args: &[String], _own: &Own) -> i32 {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => {
            let code = rt.block_on(attach());
            // 两向对拷那一下读 stdin 的阻塞线回不来也不等：码已定，进程这就退。
            rt.shutdown_background();
            code
        }
        Err(e) => {
            eprintln!("resident-attach: {e}");
            2
        }
    }
}

/// `--resident-call` 那一条请求的 id（一条连接只问这一次）。
const CALL_ID: &str = "resident-call";

/// 常驻那条连接上一行帧的上限（应答里一整份清单也在这之内；同问远端那一跳收 stdout 的上限）。超了：拒收＋回错（这一问读成断开）。
const FRAME_LINE_CAP: Cap = Cap {
    bytes: 16 * 1024 * 1024,
    over: Over::Reject,
};

/// attach 回话那一行的上限：回话只有 `attach` · `relation` · `deflate` 三格，几十字节；超了 ⇒ 不是回话，读成断开。
const ATTACH_REPLY_CAP: Cap = Cap {
    bytes: 4 * 1024,
    over: Over::Reject,
};

/// `--resident-call`：问这台的常驻一条帧命令（头注）。
pub async fn call(args: &[String], tz: &crate::common::time::Tz) -> i32 {
    let refuse = |code: &str, s: crate::common::said::Said| {
        crate::wire::detail::emit_to(
            &crate::wire::detail::failed_said(Some(CALL), code, s),
            &mut std::io::stderr(),
            false,
            tz,
        )
    };
    let (within_ms, total) = match deadline_of(args) {
        Ok(x) => x,
        Err(s) => {
            let code = cmd_wire::failed::Failed::code_or_fallback(s.code.clone());
            return refuse(&code, s);
        }
    };
    let line = match crate::wire::cli_args::read_args(
        args,
        std::io::stdin(),
        crate::wire::cli_args::STDIN_QUIET,
    ) {
        Ok(l) => l,
        Err(s) => {
            let code = cmd_wire::failed::Failed::code_or_fallback(s.code.clone());
            return refuse(&code, s);
        }
    };
    let asked: crate::wire::listen::ResidentCall = match serde_json::from_str(line.trim()) {
        Ok(a) => a,
        Err(e) => {
            return refuse(
                "bad_args",
                crate::common::contract::malformed_said(&format!(
                    "stdin is not {{cmd, args}}: {e}"
                )),
            )
        }
    };
    let Some(dh) = crate::platform::paths::data_home() else {
        return refuse("no_home", copy_text("beResident.home.missing", &[]).into());
    };
    match call_while(&dh, &asked, Some(within_ms), tz, total, asker_gone()).await {
        Some(Ok(data)) => {
            println!("{data}");
            0
        }
        Some(Err(f)) => crate::wire::detail::emit_to(&f, &mut std::io::stderr(), false, tz),
        None => ASKER_GONE_EXIT,
    }
}

/// [`call_at`]，同时看发起方还在不在：`gone` 先交回（发起方走了：ssh 断开）⇒ 不再等那台常驻、交回 `None`
/// （答了也没人收；不攥着一条常驻连接空等到期限）。只有 `--resident-call` 走它：调用方是别的后端经 ssh 跑的 ⇒ 连接置 `via_attach`（别台）。
pub async fn call_while(
    data_home: &Path,
    asked: &crate::wire::listen::ResidentCall,
    within_ms: Option<u64>,
    tz: &crate::common::time::Tz,
    total: Deadline,
    gone: impl std::future::Future<Output = ()>,
) -> Option<Result<serde_json::Value, crate::wire::detail::Failed>> {
    tokio::select! {
        got = call_at(data_home, asked, within_ms, tz, total, true) => Some(got),
        () = gone => None,
    }
}

/// 发起方走了：`out`（本进程 stdout 的一份）那根管子 · 套接字的读端没人了 —— ssh 断开后 sshd 关掉的就是它。
/// 只看内核报的错误态（`EPOLLERR`），不写、不轮询、零定时器。注册不进（终端以外的普通文件 · 不是 unix）⇒ 永不交回，只剩期限那一处收场。
#[cfg(unix)]
pub async fn stdout_gone(out: std::os::fd::OwnedFd) {
    use tokio::io::{unix::AsyncFd, Interest};
    // SAFETY：`out` 是本函数独占的那一份 `OwnedFd`，交给 `AsyncFd` 之后由它持有到注销；`as_raw_fd` 回的就是它自己那个描述符。
    match unsafe { AsyncFd::register_with_interest(out, Interest::ERROR) } {
        Ok(fd) => {
            if fd.ready(Interest::ERROR).await.is_ok() {
                return;
            }
            // 等不成（运行时在收场）：说不出发起方走没走 ⇒ 不当成走了。
            std::future::pending::<()>().await
        }
        Err(_) => std::future::pending::<()>().await,
    }
}

/// 本进程的 stdout 那根管子：发起方走了才交回（[`stdout_gone`]）；取不到一份（不是 unix · dup 不成）⇒ 永不交回。
async fn asker_gone() {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        if let Ok(out) = std::io::stdout().as_fd().try_clone_to_owned() {
            return stdout_gone(out).await;
        }
    }
    std::future::pending::<()>().await
}

/// 发起方走了时的退出码：没人收，什么都不写（同失败那一形的码）。
const ASKER_GONE_EXIT: i32 = 2;

/// 期限口（`--within-ms`）⇒ 原样往常驻那一跳带的毫秒数 ＋ 本进程等多久（就是那么久）。等多久只归发起方：
/// 不给 · 给的不是正整数 ⇒ `bad_args`，这里不自己定一个。
pub(crate) fn deadline_of(args: &[String]) -> Result<(u64, Deadline), crate::common::said::Said> {
    let flag = crate::wire::cli_words::WITHIN_MS_FLAG;
    let ms = crate::wire::cli_args::within_of(args)?.ok_or_else(|| {
        crate::wire::cli_args::bad_args(&format!(
            "{flag} <ms> is required: how long to wait belongs to the asker"
        ))
    })?;
    Ok((ms, Deadline::millis(ms)))
}

/// [`call`] 的本体（这台的家 · 期限由调用方给）：常驻答成 ⇒ 回包；答了失败 ⇒ 它那一份失败原样（码 · 那一句 · 复制详情）；
/// 没人在听 ⇒ `resident_absent`；断了 · 到点 ⇒ 各自那一句。`via_attach` ＝ 这一问是别台来的（`--resident-call`），由调用方给。
pub(crate) async fn call_at(
    data_home: &Path,
    asked: &crate::wire::listen::ResidentCall,
    within_ms: Option<u64>,
    tz: &crate::common::time::Tz,
    total: Deadline,
    via_attach: bool,
) -> Result<serde_json::Value, crate::wire::detail::Failed> {
    let peer = copy_core::peer_machine();
    let fail =
        |code: &str, said: String| crate::wire::detail::failed(Some(CALL), code, said, None, None);
    let req = serde_json::json!({
        "id": CALL_ID,
        "cmd": asked.cmd,
        "args": asked.args,
        "within_ms": within_ms,
        "tz": tz.iana_name(),
    });
    let reply = crate::platform::child::bounded(total, async {
        let mut here = Here::open_as(data_home, via_attach).await?;
        here.send(&req).await?;
        here.reply(CALL_ID).await
    })
    .await;
    let reply = match reply {
        Ok(Ok(r)) => r,
        Ok(Err(Unreached::Absent)) => {
            return Err(fail(
                crate::wire::listen::CALL_ABSENT,
                crate::wire::listen::call_absent(&peer),
            ))
        }
        Ok(Err(Unreached::Broken)) => {
            return Err(fail(
                "failed",
                copy_text("beResident.call.dropped", &[("machine", &peer)]),
            ))
        }
        Err(after) => {
            return Err(fail(
                crate::wire::listen::CALL_TIMED_OUT,
                crate::wire::listen::call_timed_out(&peer, after),
            ))
        }
    };
    let reply: cmd_wire::frame::Reply = serde_json::from_value(reply).map_err(|e| {
        fail(
            "failed",
            crate::common::said::IntoNote::into_note(crate::common::said::Said::with_raw(
                copy_text("beResident.call.dropped", &[("machine", &peer)]),
                e,
            )),
        )
    })?;
    // 常驻答的那一份失败原样交回（码 · 那一句 · 复制详情 · 按码定形的 `data`），不压成一个码。
    match reply.failed() {
        Some(f) => Err(f),
        None => Ok(reply.data.unwrap_or_else(|| serde_json::json!({}))),
    }
}

/// 转给这台的常驻：`groups-read {}`（它照自己的机器表问到各台；等 20 秒：它问到各台 ＋ 回程）。
/// `session-self` 那一问与 cc-bus 的范围判定（`control/bus/scope.rs`）同调这一处。
pub async fn groups_via_resident(
    tz: &crate::common::time::Tz,
) -> Result<cmd_wire::sessions::groups::GroupsRead, String> {
    let home = crate::platform::paths::data_home().ok_or_else(|| "no data home".to_string())?;
    let asked = crate::wire::listen::ResidentCall {
        cmd: <crate::history::groups::GroupsReadCmd as crate::wire::typed::Command>::NAME
            .to_string(),
        args: serde_json::json!({}),
    };
    let ms = 20_000;
    let v = call_at(
        &home,
        &asked,
        Some(ms),
        tz,
        crate::platform::child::Deadline::millis(ms),
        // 这台家里的进程（会话自问 · cc-bus 判范围）问自己的常驻：本端。
        false,
    )
    .await
    .map_err(|f| f.said)?;
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// 这台常驻的一条只问不看的连接：hello 之后交 attach 行（在看名单交空的），回话「接上了」才算接上。
/// `--resident-call` 与会话级答题 hook（`control/sessions/asks/hook.rs`）同用这一处。
pub(crate) struct Here {
    rd: tokio::io::BufReader<tokio::io::ReadHalf<own_chan::Stream>>,
    wr: tokio::io::WriteHalf<own_chan::Stream>,
}

/// 接不上 · 问不成的两种。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreached {
    /// 没人在听（套接字不在 / 拒连）。
    Absent,
    /// 连上了，但握手不对 · 断了 · 一行超长 · 这台家里那一问（[`Here::open`]）没在 `OPEN_WITHIN` 里握完手。
    Broken,
}

/// 这台家里的进程（答题钩子）连自己的常驻并握完手最多等几秒：常驻连得上却不写 hello · 不回 attach 回话，钩子不陪它挂着。
const OPEN_WITHIN_SECS: u64 = 5;
const OPEN_WITHIN: Deadline = Deadline::secs(OPEN_WITHIN_SECS);

impl Here {
    /// 连这台家里的套接字、握手（这台家里的进程那一形：本端，不置 `via_attach`）。
    /// 连 ＋ 握手限时 `OPEN_WITHIN`：到点没握完 ⇒ `Broken`（调用方当常驻不在）。握完之后等应答不设期限（那一段等的是人）。
    pub async fn open(data_home: &Path) -> Result<Here, Unreached> {
        crate::platform::child::bounded(OPEN_WITHIN, Self::open_as(data_home, false))
            .await
            .unwrap_or(Err(Unreached::Broken))
    }

    /// 连这台家里的套接字、握手；`via_attach` ＝ 这条连接替别台问（`--resident-call`），由调用方给、不自己猜。
    /// 不自己设期限：`--resident-call` 的期限归发起方（[`call_at`] 的总期限）。
    pub async fn open_as(data_home: &Path, via_attach: bool) -> Result<Here, Unreached> {
        use cmd_wire::attach::{AttachLine, AttachReply};
        let sock = own_chan::connect(&relay_route_core::listen_socket_for(data_home))
            .await
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
                    Unreached::Absent
                }
                _ => Unreached::Broken,
            })?;
        let (rd, wr) = tokio::io::split(sock);
        let mut here = Here {
            rd: tokio::io::BufReader::new(rd),
            wr,
        };
        let hello = here.line(HELLO_CAP).await?;
        if hello.get("kind").and_then(serde_json::Value::as_str) != Some("hello") {
            return Err(Unreached::Broken);
        }
        let attach = AttachLine {
            watch: Some(Vec::new()),
            via_attach,
            ..AttachLine::default()
        };
        here.write(&attach.line()).await?;
        let ack = here.line(ATTACH_REPLY_CAP).await?;
        match AttachReply::of(&ack.to_string()) {
            Some(AttachReply::Ok { .. }) => Ok(here),
            _ => Err(Unreached::Broken),
        }
    }

    /// 发一条请求（一行 JSON）。
    pub(crate) async fn send(&mut self, req: &serde_json::Value) -> Result<(), Unreached> {
        self.write(&format!("{req}\n")).await
    }

    /// 等 `id` 那一条应答（别的帧略过）：交回那一帧整份。
    pub(crate) async fn reply(&mut self, id: &str) -> Result<serde_json::Value, Unreached> {
        loop {
            let v = self.line(FRAME_LINE_CAP).await?;
            if v.get("kind").and_then(serde_json::Value::as_str) == Some("reply")
                && v.get("id").and_then(serde_json::Value::as_str) == Some(id)
            {
                return Ok(v);
            }
        }
    }

    /// 读一行 JSON（有上限；不是 JSON 的那一行当没看见、读下一行）。断了 · 超长 ⇒ `Broken`。
    async fn line(&mut self, cap: Cap) -> Result<serde_json::Value, Unreached> {
        use comms_inward::line::{read_capped_line, CappedLine};
        let mut buf = Vec::new();
        loop {
            match read_capped_line(&mut self.rd, &mut buf, cap).await {
                Ok(CappedLine::Line) => {
                    if let Ok(v) = serde_json::from_str(String::from_utf8_lossy(&buf).trim()) {
                        return Ok(v);
                    }
                }
                Ok(CappedLine::Eof | CappedLine::TooLong(_)) | Err(_) => {
                    return Err(Unreached::Broken)
                }
            }
        }
    }

    async fn write(&mut self, line: &str) -> Result<(), Unreached> {
        crate::wire::listen::write_line(&mut self.wr, line)
            .await
            .map_err(|_| Unreached::Broken)
    }
}

/// 中继断开的那一格（纯函数）：没人在听（文件不在 / 拒连）⇒ `absent`（此刻没有常驻在听：客户端去 `--resident-ensure`，ensure 之后还是它就照退避再来）；
/// 别的（不归本人 · 路径坏了）⇒ `unreachable`（再接也一样）。
pub(crate) fn relay_refusal(kind: std::io::ErrorKind) -> &'static str {
    match kind {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
            cmd_wire::attach::REFUSE_ABSENT
        }
        _ => cmd_wire::attach::REFUSE_UNREACHABLE,
    }
}

/// `--resident-ensure` 的入口：宿主层环境 = 中转口 · stderr 诊断文件（凭据与历史注解住家里，那台后端按家自己推）。
pub fn ensure(args: &[String], own: &Own) -> i32 {
    let hosted = vec![
        // 中转口与这台 `ccm` 起会话时找的是同一个口（同一个函数：这台环境里交了就用交的，否则默认口）。
        (
            crate::platform::child_env::RELAY_PORT,
            crate::accounts::relay::endpoint::relay_port(&|k| std::env::var(k).ok()).to_string(),
        ),
        (
            crate::platform::child_env::STDERR_LOG,
            format!("~/{BACKEND_STDERR_LOG_REL}"),
        ),
    ];
    // 诊断文件那层目录先建好（`stderr_log` 只 `O_EXCL` 建文件、不建目录）；建不了 ⇒ 子进程装不上、stderr 照旧 null，不拖垮起。
    // 一次性子命令，stderr 只许一行 JSON 信封，没有第二个地方可说
    log_dir_chain(own).discard(Why::Diag);
    run_ensure(args, &hosted, own)
}

/// `--resident-stop [--grace <秒>]`。
pub fn run_stop(args: &[String], own: &Own) -> i32 {
    if own.root().is_none() {
        return fail(STOP, "no_home", copy_text("beResident.home.missing", &[]));
    }
    let grace_ms = match parse_grace(args) {
        Ok(g) => g,
        Err(e) => return fail(STOP, "bad_args", e),
    };
    let _swap = match swap_lock(own) {
        Ok(l) => l,
        Err(e) => return fail(STOP, "stop_failed", e),
    };
    match stop_owner(own, grace_ms) {
        Ok(end) => {
            println!("{}", stop_line(end));
            0
        }
        Err(e) => fail(STOP, "stop_failed", e),
    }
}

/// `--resident-stop` 成了那一行：`{stopped, pid, said}`（壳照它读，`said` 原样照抄）。
pub(crate) fn stop_line(end: Stopped) -> String {
    serde_json::json!({ "stopped": end.word(), "pid": end.pid(), "said": end.said() }).to_string()
}

/// `--grace <秒>` ⇒ 毫秒；不给 ⇒ [`STOP_GRACE_MS`]。不大于排空上限的拒：那样后端还没说完就被强杀（纯函数）。
pub(crate) fn parse_grace(args: &[String]) -> Result<u32, String> {
    let Some(i) = args.iter().position(|a| a == "--grace") else {
        return Ok(STOP_GRACE_MS);
    };
    let drain_secs =
        u32::try_from(crate::wire::drain::DRAIN_DEADLINE.as_secs()).unwrap_or(u32::MAX);
    let bad = || {
        copy_text(
            "beResident.stop.badGrace",
            &[
                ("min", &(drain_secs + 1).to_string()),
                ("max", &GRACE_MAX_SECS.to_string()),
            ],
        )
    };
    let secs: u32 = args
        .get(i + 1)
        .and_then(|v| v.parse().ok())
        .ok_or_else(bad)?;
    if secs <= drain_secs || secs > GRACE_MAX_SECS {
        return Err(bad());
    }
    Ok(secs * 1000)
}

/// 「停」的结局（线上三个词）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// 收到 SIGTERM 之后在宽限期内自己退了。
    Graceful(u32),
    /// 宽限期满还在 ⇒ 强杀了，而且它确实没了。
    Killed(u32),
    /// 没人在听。
    NotRunning,
}

impl Stopped {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Graceful(_) => "graceful",
            Self::Killed(_) => "killed",
            Self::NotRunning => "not_running",
        }
    }
    pub(crate) fn pid(self) -> Option<u32> {
        match self {
            Self::Graceful(p) | Self::Killed(p) => Some(p),
            Self::NotRunning => None,
        }
    }
    /// 「停」的结局那一句（唯一一处；壳与机器页照抄）：三个词各一句，pid 照填（没在跑 ⇒ 不带 pid 那一句）。
    pub(crate) fn said(self) -> String {
        match self {
            Self::Graceful(p) => copy_text("backend.stopSaid.graceful", &[("pid", &p.to_string())]),
            Self::Killed(p) => copy_text("backend.stopSaid.killed", &[("pid", &p.to_string())]),
            Self::NotRunning => copy_text("backend.stopSaid.notRunning", &[]),
        }
    }
}

/// `~/.cc-monitor` → `logs` → `backend` 逐层建（每层 0700，已在的不动；经写句柄的家目录那一根）。
fn log_dir_chain(own: &Own) -> Result<(), crate::common::said::Said> {
    let Some(dir) = Path::new(BACKEND_STDERR_LOG_REL).parent() else {
        return Ok(());
    };
    let mut chain: Vec<&Path> = dir
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty())
        .collect();
    chain.reverse();
    chain.into_iter().try_for_each(|rel| {
        let rel = rel.to_string_lossy();
        ensure_dir(own, &own.at_home(&rel)?)
    })
}

fn ensure_dir(own: &Own, dir: &OwnPath) -> Result<(), crate::common::said::Said> {
    own.ensure_dir(dir).map_err(|e| {
        crate::common::said::Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })
}

/// 门牌那一层（数据目录底下的 `run`，同 `relay_route_core::listen_dir_for`）与它本身所在的数据目录。
fn run_dir(own: &Own) -> Result<(OwnPath, OwnPath), crate::common::said::Said> {
    let root = own.root().ok_or_else(|| {
        crate::common::said::Said::from(copy_text("beResident.home.missing", &[]))
    })?;
    let name = Path::new(relay_route_core::LISTEN_DIR_REL)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let run = root.join(&name)?;
    Ok((root, run))
}

/// 子进程的环境：常驻开关 · 宿主层交的那几格（中转口 · stderr 诊断文件，值里的 `~` 换成家目录）。纯函数，判据钉它。
/// 值要写成字：家名不是 UTF-8 ⇒ 照实拒（那一句只在 `platform::paths::expand_tilde_text` 说），不有损拼。
pub fn child_env(home: &Path, hosted: &[(&str, String)]) -> Result<Vec<(String, String)>, String> {
    let mut env = vec![(crate::platform::child_env::RESIDENT.into(), "1".into())];
    for (k, v) in hosted {
        let v = crate::platform::paths::expand_tilde_text(v, Some(home))?;
        env.push((k.to_string(), v));
    }
    Ok(env)
}

/// 等新起的常驻载体说「起好了」的期限（口绑好、锁抢到它就说）。
const RESIDENT_UP_WITHIN: Deadline = Deadline::secs(10);

/// 起一个脱离的自己（常驻载体）：stdin · stderr 空（SSH 断了它不跟着收 SIGPIPE）、自成进程组、不继承 `TMUX`；
/// 读它的回信管道等它说起好了（[`Child::detach_until_ready`]：口绑好、锁抢到它才说），起不来就照它的码与原话报。
/// 自有那几格（常驻开关 · 诊断文件）是**交给它自己用的**，经 `pass_own` 交；别的经 `env`。
fn spawn_detached(
    exe: &Path,
    env: &[(String, String)],
) -> Result<crate::platform::child::Started, (&'static str, copy_core::said::Said)> {
    #[expect(
        clippy::disallowed_methods,
        reason = "`--resident-ensure` 起本二进制自己当远端那台的常驻载体（只留一根回信管道、自成进程组）：被起的流模式那一臂照样归本仓的守法管；不许加第二种用途"
    )]
    let mut cmd = crate::common::tmux_utf8::unnested(Child::new(exe).args(DEFAULT_STREAM_ARGS));
    for (k, v) in env {
        cmd = if OWN_ENVS.contains(&k.as_str()) {
            cmd.pass_own(k, v)
        } else {
            cmd.env(k, v)
        };
    }
    cmd.detach_until_ready(RESIDENT_UP_WITHIN)
        .map_err(|e| match e {
            // 不支持：那一句由读的那一方说（「远端只支持 Unix」），`said` 这一格交的就是原话（读的那一方放进复制详情）。
            ChildFail::Io(io) if io.kind() == std::io::ErrorKind::Unsupported => {
                ("unsupported", io.to_string().into())
            }
            e => e.into_cmd_said("spawn_failed", |why| {
                copy_text(
                    "beResident.spawn.failed",
                    &[("exe", &exe.display().to_string()), ("why", why)],
                )
            }),
        })
}

/// 在听的那一位：`pid` 是内核报的对端（不靠盘上的记录、不靠路径相等）；`build` 是它 hello 报的（读不出 ⇒ `None`）。
pub(crate) struct Listener {
    pub(crate) pid: u32,
    pub(crate) build: Option<String>,
}

/// hello 那一行的字节上限：一行 hello 几 KiB，再长就不是它。超了：问常驻的连接拒收＋回错；比新旧那一问当它说不出是哪一版。
const HELLO_CAP: Cap = Cap {
    bytes: 256 * 1024,
    over: Over::Reject,
};

/// 连这台的套接字问在听的是谁：只认内核报的对端 pid，不读 hello（卡住不写 hello 的那一位照样认得出）。
/// 没人在听（不在 / 拒连）⇒ `None`。停 · 起之前「已有人在听」都只问这一处。
fn listening(data_home: &Path) -> Result<Option<(own_chan::BlockingStream, u32)>, Said> {
    let sock = relay_route_core::listen_socket_for(data_home);
    let cannot = |e: &std::io::Error| {
        Said::with_raw(
            copy_text(
                "beResident.stop.cannotAsk",
                &[
                    ("path", &sock.display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            e,
        )
    };
    let s = match own_chan::connect_blocking(&sock) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None)
        }
        Err(e) => return Err(cannot(&e)),
    };
    // 套接字住只给本人的目录里，连得上的就是本人那一位（常驻那一侧收连接时另核对端 uid）。
    let pid = s.peer_pid().map_err(|e| cannot(&e))?;
    Ok(Some((s, pid)))
}

/// 在听的那一位的 pid（[`listening`]，不读 hello）。
fn listening_pid(data_home: &Path) -> Result<Option<u32>, Said> {
    Ok(listening(data_home)?.map(|(_, pid)| pid))
}

/// 在听的是谁、它 hello 报的是哪一版（`--replace` 比新旧用）：hello 最多等 `hello_secs` 秒；
/// 到点 · 读不出 · 超长 · 不是 JSON ⇒ `build` 为 `None`（说不出自己是哪一版），pid 照报。
fn who_listens(data_home: &Path, hello_secs: u64) -> Result<Option<Listener>, Said> {
    use std::io::BufRead as _;
    use std::io::Read as _;
    let Some((s, pid)) = listening(data_home)? else {
        return Ok(None);
    };
    // 在听的那一位连上就先写 hello；卡住不写也不把这一次性进程挂死。
    #[expect(
        clippy::disallowed_methods,
        reason = "一次性进程读一行 hello 的期限：有字节就返回，不驱动循环；常驻后端的事件循环不经这里"
    )]
    let wait = std::time::Duration::from_secs(hello_secs);
    let mut line = String::new();
    let read = s
        .set_read_timeout(Some(wait))
        .and_then(|()| std::io::BufReader::new((&s).take(HELLO_CAP.bytes)).read_line(&mut line));
    // 超长的那一行截在上限处，解不成 JSON，同「读不出」。
    let build = read
        .ok()
        .and_then(|_| serde_json::from_str::<serde_json::Value>(&line).ok())
        .and_then(|v| v.get("build_id")?.as_str().map(str::to_string));
    Ok(Some(Listener { pid, build }))
}

/// 读 hello 那一行最多等多久（秒）。
const HELLO_READ_SECS: u64 = 10;

/// 停在听的那一位。没人在听 ⇒ `NotRunning`。
fn stop_owner(own: &Own, grace_ms: u32) -> Result<Stopped, Said> {
    let (root, _) = run_dir(own)?;
    match listening_pid(root.as_path())? {
        Some(pid) => stop_listener(root.as_path(), pid, grace_ms),
        None => Ok(Stopped::NotRunning),
    }
}

/// 先拿把手、再问一次套接字：还是 `pid` 在听 ⇒ 把手指的就是它（两问之间它退了、pid 被复用的那一形，信号打不到别人）。
fn stop_listener(data_home: &Path, pid: u32, grace_ms: u32) -> Result<Stopped, Said> {
    let Some(target) = crate::platform::signal::stoppable(pid)? else {
        return Ok(Stopped::NotRunning);
    };
    if listening_pid(data_home)? != Some(pid) {
        return Ok(Stopped::NotRunning);
    }
    finish(&target, pid, grace_ms, KILL_WAIT_MS)
}

/// `--replace` 那一问的结局。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Swap {
    /// 在听的那一位不比 `mine` 旧（同版 · 更新）⇒ 没动它。
    Kept(u32),
    /// 那一位停了（或本来就没人在听）⇒ 起新的。
    Cleared(Stopped),
}

/// 「只升不降」在执行换的这一处判：在听的那一位 hello 报的比 `mine` 旧（或说不出自己是哪一版）才停它。
pub(crate) fn swap_out(own: &Own, mine: &str, grace_ms: u32) -> Result<Swap, Said> {
    swap_out_waiting(own, mine, grace_ms, HELLO_READ_SECS)
}

/// [`swap_out`] 的本体：读 hello 最多等 `hello_secs` 秒（判据注入短的）。
pub(crate) fn swap_out_waiting(
    own: &Own,
    mine: &str,
    grace_ms: u32,
    hello_secs: u64,
) -> Result<Swap, Said> {
    let (root, _) = run_dir(own)?;
    let Some(l) = who_listens(root.as_path(), hello_secs)? else {
        return Ok(Swap::Cleared(Stopped::NotRunning));
    };
    let older = l.build.as_deref().is_none_or(|theirs| {
        deploy_contract::build_relation(theirs, mine) == deploy_contract::Relation::Older
    });
    if !older {
        return Ok(Swap::Kept(l.pid));
    }
    stop_listener(root.as_path(), l.pid, grace_ms).map(Swap::Cleared)
}

/// 换装锁（`<家>/run/swap/`，只给换装与停用；不是门牌那把）：停与起之间攥着，落地即放。
fn swap_lock(own: &Own) -> Result<OwnLock, Said> {
    let (root, run) = run_dir(own)?;
    let swap = run.join("swap")?;
    ensure_dir(own, &root)?;
    own.own_dir(&run)?;
    own.own_dir(&swap)?;
    own.lock(&swap)
}

/// 请它收尾 → 至多等 `grace_ms` → 还在 ⇒ 强杀 → 至多再等 `kill_wait_ms`；还在 ⇒ `Err`（不说「停了」）。
fn finish(
    target: &crate::platform::signal::Stoppable,
    pid: u32,
    grace_ms: u32,
    kill_wait_ms: u32,
) -> Result<Stopped, Said> {
    match target.ask_to_finish() {
        Ok(()) => {
            if target.exited_within(grace_ms)? {
                return Ok(Stopped::Graceful(pid));
            }
        }
        // 发不出「请你收尾」（Windows 没有这一格）⇒ 等也等不来它自己退，直接强杀、如实报「强杀」。
        Err(e) => tracing::warn!("{}", e.logged()),
    }
    target.kill()?;
    if target.exited_within(kill_wait_ms)? {
        Ok(Stopped::Killed(pid))
    } else {
        Err(copy_text("beResident.stop.stuck", &[("pid", &pid.to_string())]).into())
    }
}

/// 常驻后端抢门牌的结局。
pub enum Claim {
    /// 抢到了：在听的套接字 ＋ 攥着的目录锁（随进程活着）。
    Listening(own_chan::Listener, OwnLock),
    /// 别人攥着锁（已有一个常驻后端在听）。
    Held,
    /// 起不来（那一句，已带路径与原因）。
    Failed(String),
}

/// 套接字路径的字节上限（`sockaddr_un.sun_path` 108 字节含结尾的 0；留几格余量）。超了就不绑：内核会截断或拒，截断了就是另一个路径。
pub(crate) const SOCKET_PATH_MAX: usize = 100;

/// 常驻后端抢门牌：建 `<家>/run/`（只给本人）→ 抢它的独占锁 → 删陈旧的套接字文件 → 绑。没有钥匙。
/// 要在 tokio 运行时里调（绑的是异步套接字）。
pub fn claim(own: &Own) -> Claim {
    let (root, run, sock) = match run_dir(own).and_then(|(root, run)| {
        let sock = run.join(relay_route_core::LISTEN_SOCKET_NAME)?;
        Ok((root, run, sock))
    }) {
        Ok(x) => x,
        Err(e) => return Claim::Failed(e.logged()),
    };
    let dir = run.as_path();
    // 门牌那一层是后端自家目录（本人的、只给本人的真目录；不合 ⇒ 拒、出声，不在别人能进的目录里开门）。
    if let Err(e) = ensure_dir(own, &root).and_then(|()| own.own_dir(&run)) {
        return Claim::Failed(e.logged());
    }
    let held = match own.try_lock(&run) {
        Ok(Some(h)) => h,
        Ok(None) => return Claim::Held,
        Err(e) => return Claim::Failed(bind_failed(dir, &e)),
    };
    let len = sock.as_path().as_os_str().len();
    if own_chan::BOUND_AS_FILE && len > SOCKET_PATH_MAX {
        return Claim::Failed(copy_text(
            "beResident.claim.pathTooLong",
            &[
                ("path", &sock.as_path().display().to_string()),
                ("len", &len.to_string()),
                ("max", &SOCKET_PATH_MAX.to_string()),
            ],
        ));
    }
    // 攥着锁 ⇒ 没有别人在听：留下的那个文件是上一个被强杀的常驻后端的。
    match own.delete_file(&sock) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Claim::Failed(bind_failed(sock.as_path(), &e)),
    }
    match own_chan::bind(sock.as_path()) {
        Ok(l) => Claim::Listening(l, held),
        Err(e) => Claim::Failed(bind_failed(sock.as_path(), &e)),
    }
}

fn bind_failed(path: &Path, e: &std::io::Error) -> String {
    copy_text(
        "beResident.claim.bindFailed",
        &[
            ("path", &path.display().to_string()),
            ("why", &copy_core::io_reason(e.kind())),
        ],
    )
}

/// 〔台架防真家〕这一趟是不是沙箱跑、而要占的门牌落在本账号**真家目录**的 `.cc-monitor` 下（纯函数，判据钉它）。
///
/// - 沙箱跑 ＝ 带了 `CCM_SANDBOX=1`，或 `$HOME` 与账号数据库里的家目录不一样（测试与台架改 `$HOME`）。
/// - 门牌 ＝ 这台的家（套接字 · 锁 · 进程记录都在 `<家>/run/`）＋ 交来的诊断文件路径。
///
/// 是 ⇒ 回那一句（拒绝起）。`account_home` 查不到 ⇒ 不判（`None`）：没有对照物，判了也只是拿一个不存在的值去拒人。
pub fn sandbox_refusal(
    get: &dyn Fn(&str) -> Option<String>,
    data_home: &Path,
    account_home: Option<&Path>,
) -> Option<String> {
    let account_home = account_home?;
    let real = crate::platform::paths::data_home_in(account_home.to_path_buf())?;
    let marked = get(relay_route_core::SANDBOX_ENV).is_some_and(|v| v.trim() == "1");
    let home_moved = crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into))
        .is_some_and(|h| h != account_home);
    if !(marked || home_moved) {
        return None;
    }
    let log = get(crate::platform::child_env::STDERR_LOG).map(PathBuf::from);
    let hit = std::iter::once(data_home.to_path_buf())
        .chain(log)
        .find(|p| p.starts_with(&real))?;
    Some(copy_text(
        "beResident.sandbox.realHome",
        &[("path", &hit.display().to_string())],
    ))
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/resident_tests.rs"]
mod tests;
