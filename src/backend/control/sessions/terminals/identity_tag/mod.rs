//! 会话身份打标（`@ccm_sid`）：后端看到 pidfile 时把 sid 写到那个 claude 所在的 tmux 窗格上。不轮询。
//!
//! 后端本来就 inotify `<claude_dir>/sessions/`（`observe/watcher.rs`）：看到 `<PID>.json` 那一刻 pid 与 sid 同时在手。
//! `/clear`、`/branch` 原地重写同一个 pidfile，inotify 的 modify 照样送到 ⇒ sid 变了跟着重打。
//!
//! # (pid, sid) → 打到哪个窗格
//!
//! `@ccm_sid` 是窗格级 option（一个会话里可以跑几个 claude），所以先找那个 claude 住在哪个窗格：
//! 读它 `/proc/<pid>/environ` 里的 `TMUX_PANE`（`host::tmux::seat::pane_of`）。那个值属于进程自己（tmux 起 pane 时注进、`exec` 原样继承），没有陈旧的可能；
//! 孙子进程（pane 里的 shell fork 出 ccm 再 exec）也带着它 ⇒ 不能改用 `#{pane_pid}` 去 join。
//! 不让 ccm 自己写 `@ccm_pid` 当 join 键：ccm 退出后那个值留在会话里，PID 复用时会把新 sid 打到旧会话上 ——
//! 而 `@ccm_sid` 是 kill 唯一认的事实，打错 = 杀错。只在 Linux 上跑（唯一调用点的上游 `pid_alive` 只在 Linux 上有）。
//!
//! # 只有一个写者
//!
//! `@ccm_sid` 只由本模块写；建会话的那一方（ccm · [`crate::sessions::launch`]）一个身份标都不写。破坏性动作只认它。本模块在 `process_session_added`
//! 走完 `pid_alive` + procStart 冒名检查之后才被调用，所以打标前已证过「这个 pid 真的是写那份 pidfile 的那个 claude」。
//!
//! # 起进程
//!
//! 探测复用 [`crate::sessions::terminals::gate::probe_with`]，只有真要写时才多起一个 `tmux set-option`（在调用点放行后端 clippy 起进程那一组）。
//! 改的是 tmux server 的运行期状态，不是用户既有数据（同 `tmux_hook`）。

/// 一次打标的结局。**返回而不是吞掉** —— 唯一调用点（`observe/watcher.rs::process_session_added`）
/// 先经 [`Outcome::failure_note`] 把打不上的那两形说出来，再取 [`Outcome::container`]。
///
/// `#[must_use]`：`@ccm_sid` 是破坏性动作**唯一认的事实**（打错 ＝ 杀错），
/// 标没写上 ⇒ Gate 2 不过 ⇒ kill / 送键回 `wrong_owner`，而「为什么进不去」整条链零线索 ——
/// 这个结局被整个丢掉时编译器要说话。
#[must_use = "打标的结局要经 `failure_note` 说出来（打不上 ⇒ 之后 kill / 送键被身份门拒）"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// 打上了（或从「没有」变成了新值）。带上那个窗格的终端句柄（同 `terminals-list`）。
    Tagged(String),
    /// 已经是这个值了 —— **不重复写**。启动重扫时每个会话都会走一遍这里，
    /// 免掉「已经对了还再起一次 `tmux`」。同样带终端句柄。
    AlreadyCurrent(String),
    /// 这个进程不在 tmux 里：环境**读得到**，`TMUX_PANE` 没设（或是空串）⇒ 没有会话可打。
    ///
    /// 这一格从此**只**说这一件事 —— 它是 `session_added.container = "none"`
    /// 的唯一来源（`observe::watcher::container_of`）。环境读不到 / pane id 形状不对的那两支
    /// 挪进 [`Outcome::PaneUnknown`]：它们说的是「不知道」，不是「不在」。
    NotInTmux,
    /// 这个进程没有控制终端（主会话 Bash 里起的 `claude -p` 那一形：环境里的 `TMUX_PANE` 是继承来的，它不是谁的终端会话）⇒ 不打标。
    /// 不是失败、不说；容器不知道；tmux 里外一样（`host::tmux::seat::seat_of`）。
    Detached,
    /// 有控制终端，却不是 `TMUX_PANE` 那个窗格前台的那一个（别的终端上 · 那个窗格的后台进程组）⇒ 不打标，免得把窗格上
    /// 主会话的标顶掉（投递认不到窗格、结束会话的门认错）。不是失败、不说；容器不知道。
    NotOnPane,
    /// 不知道它在不在 tmux 里：环境这一刻读不到（`EnvRead::Unreadable`：exec 窗口、僵尸、非 Linux），
    /// 或者 `TMUX_PANE` 有值但形状过不了 `host::tmux::pane_id_ok`。
    ///
    /// 打标上与 `NotInTmux` 一样（都不打）；分开只为了容器那一格不把「不知道」报成「不在」。
    PaneUnknown,
    /// pane 还在环境里，但 tmux 说它不存在（会话已关 / server 换了）。
    NoSuchPane,
    /// sid 形状不对 —— **fail closed**，不往 tmux 里塞一个没核过的字符串。
    RejectedSid,
    /// 起不来 tmux / tmux 报错。
    Failed(String),
}

impl Outcome {
    /// **打不上的那两形说出来**：一句给日志的话；其余七形回 `None`。
    ///
    /// | 结局 | 说不说 | 为什么 |
    /// |---|---|---|
    /// | `Failed(原因)` | 说，带原因 | tmux 起不来 / 报错 ⇒ 标没写上 |
    /// | `RejectedSid` | 说 | sid 形状不对、fail closed ⇒ 标没写上 |
    /// | `Tagged` / `AlreadyCurrent` | 不说 | 打上了 |
    /// | `NotInTmux` / `PaneUnknown` / `NoSuchPane` | 不说 | 没有可打的会话（不在 tmux 里 / 不知道 / 默认 socket 不认），不是「打标失败」 |
    /// | `Detached` / `NotOnPane` | 不说 | 不是那个窗格前台的进程（没控制终端 / 别处的、后台的），本就不该打 |
    ///
    /// 后果那半句写死在这里：标没写上的会话，之后经后端的 kill 与送键过不了身份门（`wrong_owner`）。
    pub(crate) fn failure_note(&self, pid: u32, sid: &str) -> Option<String> {
        let why = match self {
            Outcome::Failed(why) => why.clone(),
            Outcome::RejectedSid => {
                "sid 的形状不对（不是会话 id：字母或数字开头，只含字母、数字、`-`，长度 1–64），不往 tmux 里写".to_string()
            }
            Outcome::Tagged(_)
            | Outcome::AlreadyCurrent(_)
            | Outcome::NotInTmux
            | Outcome::Detached
            | Outcome::NotOnPane
            | Outcome::PaneUnknown
            | Outcome::NoSuchPane => return None,
        };
        Some(format!(
            "会话身份标没打上（pid {pid} · sid {sid}）：{why} —— 之后对这个会话的 kill / 送键会被身份门拒（wrong_owner）"
        ))
    }

    /// 这一次真往 tmux 里写了（对账据此决定要不要再探一次快照）。
    pub(crate) fn wrote(&self) -> bool {
        matches!(self, Outcome::Tagged(_))
    }

    /// **打标那一次探测的结局 → 这条会话的容器**（`session_added.container`）。
    ///
    /// | 结局 | 容器 | 为什么 |
    /// |---|---|---|
    /// | `Tagged` / `AlreadyCurrent` | `{host: tmux, terminal: 句柄}` | tmux 认得这个进程所在的 pane |
    /// | `NotInTmux` | `{host: none}` | 环境读得到，`TMUX_PANE` 没设 |
    /// | `PaneUnknown` | 不知道 | 环境读不到 / pane id 形状不对 |
    /// | `NoSuchPane` | 不知道 | 环境说在某个 pane 里，默认 socket 上的 tmux 不认（私有 `-S` socket 之类）|
    /// | `RejectedSid` | 不知道 | sid 形状不对，压根没探 |
    /// | `Detached` / `NotOnPane` | 不知道 | 不是那个窗格前台的进程，不报那个窗格 |
    /// | `Failed` | 不知道 | 起不来 tmux / tmux 报错 |
    ///
    /// **不知道就不报**（`None`）：「不在 tmux 里」是一句会改变界面措辞的话，没有正面证据不许说。
    ///
    /// 为什么是 `Outcome` 的方法、而不是观测侧的一个自由函数：判定要逐个认这个类型的变体，
    /// 放在观测侧就得让 `observe → control` 多一条跨层边（两个包互不依赖，那条边编不过）；
    /// 调用方（`observe/watcher.rs::process_session_added`）今天只经 `tag(..)` 的返回值用它。
    pub(crate) fn container(&self) -> Option<crate::wire::SessionContainer> {
        use crate::wire::SessionContainer;
        match self {
            Outcome::Tagged(t) | Outcome::AlreadyCurrent(t) => Some(SessionContainer::Tmux {
                terminal: Some(t.clone()),
            }),
            Outcome::NotInTmux => Some(SessionContainer::None),
            Outcome::Detached
            | Outcome::NotOnPane
            | Outcome::PaneUnknown
            | Outcome::NoSuchPane
            | Outcome::RejectedSid
            | Outcome::Failed(_) => None,
        }
    }
}

// 窗格那一格（`TMUX_PANE`，核过形状）与「是不是那个窗格前台的那一个」都问宿主口：判法只此一处，本文件一处环境都不读。
use crate::host::tmux::seat::{own_pane, PaneRead, Seat};

/// 打一次标、把打不上的那两形说出来。**[`tag`] 在生产里的唯一调用点**（[`tag_seen`] 与补打 [`retag_pending`] 都经它）。
fn tag_said(pid: u32, sid: &str) -> Outcome {
    let outcome = tag(pid, sid);
    if let Some(note) = outcome.failure_note(pid, sid) {
        tracing::warn!("{note}");
    }
    outcome
}

/// watcher 打标那一手（`observe::watcher::Reactions::tag`，由 `stream/entry.rs` 接上）：观测侧在「这个 pid 确实是写那份 pidfile 的那个 claude」
/// 被证过之后调它。回（容器 · 这次真写了没有 · 没控制终端）；没打上的记下、之后补打。
pub fn tag_seen(pid: u32, sid: &str) -> crate::host::managed::Tagged {
    let _one_at_a_time = tagging();
    // 先补打上一回没打上的那几条（watcher 的下一个事件就是「后续周期」；不起定时器）。
    retag_held();
    let outcome = tag_said(pid, sid);
    remember(pid, sid, &outcome);
    crate::host::managed::Tagged {
        wrote: outcome.wrote(),
        detached: outcome == Outcome::Detached,
        container: outcome.container(),
    }
}

/// 打标一次只一趟（watcher 的打标 · 门那一下的补打）：两趟交错时，补打手里那条旧 sid 会盖掉刚打上的新 sid，
/// 门也会在别人补打到一半时拿到空的待补那一份、照旧说「不是我们的」。拿着它的那一趟最多等几发 tmux 的期限。
fn tagging() -> std::sync::MutexGuard<'static, ()> {
    static TAGGING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TAGGING.lock().unwrap_or_else(|p| p.into_inner())
}

/// 打标没打上（`Outcome::Failed`：tmux 超时 · 报错）的那一条：`(pid, sid, 打标那一刻的 procStart)`。
/// 记下来是为了补打：标没写上 ⇒ 身份门对那个会话一直说「不是我们的」，结束 · 送键永远被拒。
type Pending = (u32, String, u64);

/// 记着待补打的那几条。生产是进程内一份；测试构建按线程各一份（同 [`door`]：补打会经本线程注入的假 tmux 起，
/// 别的测试线程碰不到这一份，也不会替它去起没注入的 tmux）。
#[cfg(not(any(test, feature = "test-support")))]
fn with_pending<R>(f: impl FnOnce(&mut Vec<Pending>) -> R) -> R {
    static PENDING: std::sync::Mutex<Vec<Pending>> = std::sync::Mutex::new(Vec::new());
    f(&mut PENDING.lock().unwrap_or_else(|p| p.into_inner()))
}

#[cfg(any(test, feature = "test-support"))]
fn with_pending<R>(f: impl FnOnce(&mut Vec<Pending>) -> R) -> R {
    thread_local! {
        static PENDING: std::cell::RefCell<Vec<Pending>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    PENDING.with(|p| f(&mut p.borrow_mut()))
}

/// 这一回的结局落进待补打那一份：没打上（`Failed`）⇒ 记下（同一个 pid 只留最新那条）；别的结局 ⇒ 划掉这个 pid。
fn remember(pid: u32, sid: &str, outcome: &Outcome) {
    let start = crate::platform::proc::proc_starttime(pid);
    with_pending(|p| {
        p.retain(|(q, _, _)| *q != pid);
        if let (Outcome::Failed(_), Some(start)) = (outcome, start) {
            p.push((pid, sid.to_string(), start));
        }
    });
}

/// **补打**上一回没打上的那几条（门说「不是我们的」之前调）：等正在打标的那一趟打完，再逐条补。没有待补的 ⇒ 一发 tmux 都不起。
pub(crate) fn retag_pending() {
    let _one_at_a_time = tagging();
    retag_held();
}

/// [`retag_pending`] 的本体（调用方拿着 [`tagging`]）：pid 还是打标那一刻那个进程（procStart 没变）才打；
/// 打上了 · 进程没了 ⇒ 划掉，又没打上 ⇒ 留着。
fn retag_held() {
    for (pid, sid, start) in with_pending(|p| p.clone()) {
        let alive = crate::platform::proc::proc_starttime(pid) == Some(start);
        let keep = alive && matches!(tag_said(pid, &sid), Outcome::Failed(_));
        if !keep {
            with_pending(|p| p.retain(|e| *e != (pid, sid.clone(), start)));
        }
    }
}

/// **把 `sid` 打到 `pid` 所在的那个 tmux 会话上。** 生产只经 [`tag_seen`]。
pub(crate) fn tag(pid: u32, sid: &str) -> Outcome {
    // 先取口再做别的：测试构建里没注入假 tmux 就在这里炸，与走不走得到 tmux 无关（人群按「调了 tag」算）。
    let probe_cmd = door::tmux();
    // 它会被写进 tmux 窗格 option：只收会话 id（`cmd_wire::Sid`，全仓一个值域）。这里的 sid 来自 pidfile（claude 自己写的），
    // 不是用户输入 —— 但「来源可信」不是放行的理由：本仓栽过的那些坑里，最贵的一类就是「这个值不可能有问题」。
    if sid.parse::<cmd_wire::Sid>().is_err() {
        return Outcome::RejectedSid;
    }
    let pane = match own_pane(pid) {
        (PaneRead::Pane(p), Seat::OnPane) => p,
        (PaneRead::Pane(_), Seat::Unknown) => return Outcome::PaneUnknown,
        (PaneRead::Pane(_), Seat::Detached) | (PaneRead::NotSet, Seat::Detached) => {
            return Outcome::Detached
        }
        (PaneRead::Pane(_), Seat::Elsewhere) => return Outcome::NotOnPane,
        (PaneRead::NotSet, _) => return Outcome::NotInTmux,
        (PaneRead::Unknown, _) => return Outcome::PaneUnknown,
    };
    // 探测复用 gate 那一处（**零新增起进程点**）。它顺带把当前 `@ccm_sid` 取回来 ⇒
    // 值没变就一次 `set-option` 都不用起。
    let probed = match crate::sessions::terminals::gate::probe_with(probe_cmd, &pane) {
        Ok(Some(p)) => p,
        Ok(None) => return Outcome::NoSuchPane,
        Err(s) => {
            return Outcome::Failed(format!(
                "{}: {}",
                cmd_wire::failed::Failed::code_or_fallback(s.code.clone()),
                s.said
            ))
        }
    };
    // 容器那一格报的句柄：与 `terminals-list` 同一个函数、同一个窗格。
    let terminal = crate::host::tmux::handle_of(probed.session_id(), Some(&pane));
    if probed.ccm_sid() == sid {
        return Outcome::AlreadyCurrent(terminal);
    }
    // 对窗格句柄（`%N`，server 生命周期内唯一、不复用）下手，不对名字 —— 与 `gate` / `kill` 同一条纪律。
    // 打在窗格上：同一个会话里的几个 claude 各挂各的，不互相覆盖。
    set_sid(door::tmux(), pane, sid, terminal)
}

/// 打标路上起 tmux 的唯一口（探测与写都经 `door::tmux`）。
///
/// 测试构建（本包的测试档，或上层测试开的 `test-support`）里整个口换成 `tests/` 那一份：只交本线程注入的假 tmux，
/// 没注入就炸（`INVARIANTS §48.3`）—— 进程内测试用自己的 pid 造 pidfile 时，`TMUX_PANE` 是跑测试那个终端的，
/// 不隔离就会往用户真 tmux 上打标。观测面 watcher 的判据经 `test-support` 拿到的也是这一份。
#[cfg_attr(
    any(test, feature = "test-support"),
    path = "../../../../../../tests/backend/control/sessions/terminals/identity_tag_door.rs"
)]
#[cfg_attr(
    any(test, feature = "test-support"),
    expect(
        clippy::disallowed_methods,
        reason = "测试档那一份把打标记进沙箱文件（同各包测试段放开碰盘）"
    )
)]
pub mod door;

/// 真写那一下：`set-option -p -t <窗格句柄> <事实键> <sid>`。
///
/// tmux 的 stderr 收下来进原因（不然失败只剩一个退出码）。`cmd` 由调用方造（生产 = `host::tmux::child(None)`，经 `door`），
/// 判据换一个假 tmux 的绝对路径进来，不碰进程级 `PATH`。
fn set_sid(
    cmd: crate::platform::child::Child,
    target: String,
    sid: &str,
    terminal: String,
) -> Outcome {
    match cmd
        .args(["set-option", "-p", "-t", &target, "@ccm_sid", sid])
        .run(crate::host::tmux::TMUX_WITHIN)
    {
        Ok(out) if out.status.success() => Outcome::Tagged(terminal),
        Ok(out) => Outcome::Failed(format!(
            "tmux set-option 退出码 {}：{}",
            out.status,
            crate::sessions::launch::said_of(&out.stderr)
        )),
        Err(e) if e.is_timed_out() => Outcome::Failed(e.to_string()),
        Err(e) => Outcome::Failed(format!("起不来 tmux：{e}")),
    }
}

// 判据里的窗格进程起在私有 tmux server 上（`tmux_sandbox`），没控制终端的那一形用 `setsid`。
#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/terminals/identity_tag_tests.rs"]
mod tests;
