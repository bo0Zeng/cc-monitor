//! **在 app 里登录**（官方客户端自己登）：一个号（Claude：`claude auth login`）· 一个号里的一个 MCP 服务器（`claude mcp login <名>`，
//! 要终端 ⇒ 起在伪终端里）。核心在后台起那一家的登录子命令，从它的输出里认出登录链接交给界面；
//! 人在浏览器里登完，把页面上给的码（MCP：浏览器回跳的那一整条地址）粘回来，核心原样写进那个子进程的 stdin。
//! 令牌由那一家自己换、自己写盘，**核心碰不到令牌**。
//!
//! - 作业表：每个目标（帧面给的一个不透明的键）最多一份作业，新开就替掉旧的；放手即杀组（[`Conversation`]）。
//! - 粘进去的东西在它输出里的回显（终端会回显）换成 `…` 才进原话。
//! - 不装定时器：作业只在这几种时刻收 —— 它自己退了（登成 / 登不成）· 取消 · 被替掉 · 发起它的那条连接断了（[`Desk`]）。
//!   等链接 · 等换码结果那两处是**发起方的有界等待**（[`START_WITHIN`] · [`FINISH_WITHIN`]），不是节拍。
//! - 粘回来的东西不进 argv · 日志 · 应答；链接里的 `state` 也不进日志。
//! - 帧那一侧递一个「结束了」回调（推一帧给发起它的那条连接、敲需手动的铃），本模块不认帧。

use crate::agents::{PasteShape, SignInFace};
use crate::common::said::Said;
use crate::platform::child::{Child, Conversation, Deadline, Heard, Until};
use copy_core::{Discard, Why};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

/// 起登录子命令之后等它打印链接，至多这么久（它要先问一次服务端拿登录参数）。
#[expect(
    clippy::disallowed_methods,
    reason = "在 app 里登录一个号：起那一家的登录子命令之后等它打印登录链接的一次有界等待的期限（`START_WITHIN`，交给 `link_rx.recv_timeout(START_WITHIN)`）"
)]
pub(crate) const START_WITHIN: Duration = Duration::from_millis(30_000);
/// 码写进去之后等它换完（成 · 不成 · 说码不对），至多这么久（它要去令牌端点换一次、再拉一次资料）。
#[expect(
    clippy::disallowed_methods,
    reason = "在 app 里登录一个号：码写进登录子命令之后等它换完的一次有界等待的期限（`FINISH_WITHIN`，交给 `rx.recv_timeout(FINISH_WITHIN)`）"
)]
pub(crate) const FINISH_WITHIN: Duration = Duration::from_millis(60_000);
/// 失败时原话里带它最后说的几行。
const TAIL_LINES: usize = 12;
/// 显示码那一形：交链接之前读码时看它说过的最后这么多行。
const SHOWN_LINES: usize = 64;
/// 退出 · 问状态那一条子命令至多跑这么久（它只改 · 读那个号自己的配置目录，至多问一次服务端）。
const ONCE_WITHIN: Deadline = Deadline::secs(30);

/// 读线程交给 `start` 的：登录链接 ＋ 显示码那一形的码。
type Shown = (String, Option<String>);

/// 一份作业怎么收的（交给「结束了」回调；也是 `login-finish` 等到的那一件）。
#[derive(Debug, Clone, PartialEq)]
pub enum SignInEnd {
    /// 登成了（那一家退出码 0）。
    Done,
    /// 登不成：那一句 ＋ 它最后说的几行（原话）。
    Failed(Said),
}

/// 「结束了」回调：作业号 · 怎么收的。只在作业自己退了时调（取消 · 替掉 · 连接断不调）。
pub type OnEnd = Box<dyn Fn(&str, &SignInEnd) + Send>;

/// 起一份作业要的：那一家的登录形 · 目标（帧面给的键：同一个键新开就替掉旧的；`finish` 原样交回）· 号的配置目录（账号 0 ⇒ 无目录）·
/// 子命令最后再接的几个参数（MCP：服务器名）· 发起它的那条连接。
pub struct SignInAsk<'a> {
    pub face: SignInFace,
    pub target: &'a str,
    pub dir: Option<&'a str>,
    pub then: &'a [String],
    pub conn: u64,
    /// 起它时的工作目录（家）。
    pub cwd: Option<std::path::PathBuf>,
    /// 起会话那个 shell 的 `PATH`：判据交一份（假的登录子命令放在临时目录里）；生产 ⇒ `None`（现问，见 `platform::shell::agent_launch`）。
    pub path: Option<String>,
}

/// 起好了：作业号 ＋ 登录链接 ＋ 显示码那一形印的那段码（别的形 ⇒ `None`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub job: String,
    pub url: String,
    pub code: Option<String>,
}

/// `finish` 不成。
#[derive(Debug, Clone, PartialEq)]
pub enum FinishFail {
    /// 没有这份作业（收了 · 被替掉 · 从没有过）。
    NoJob,
    /// 粘的东西格式不对，或那一家说码不对：作业还在，可以再粘。
    BadPaste,
    /// 那一家换码没成（作业收了，要重来）：那一句 ＋ 原话。
    Refused(Said),
    /// 等了 [`FINISH_WITHIN`] 还没答（作业还在）。
    Slow,
}

struct Job {
    conn: u64,
    target: String,
    /// 粘进去过的东西（及其中够长的几段）：它的回显不进原话。
    secrets: Vec<String>,
    conv: Conversation,
    face: SignInFace,
    url: String,
    /// `finish` 正在等结局 ⇒ 读线程把结局交给它。
    waiter: Option<mpsc::Sender<Waited>>,
}

enum Waited {
    SignInEnd(SignInEnd),
    BadPaste,
}

static JOBS: Mutex<BTreeMap<String, Job>> = Mutex::new(BTreeMap::new());

fn jobs() -> std::sync::MutexGuard<'static, BTreeMap<String, Job>> {
    JOBS.lock().unwrap_or_else(|p| p.into_inner())
}

/// 作业号：不可猜（进程内计数 ＋ 系统随机），也不带号名。
fn new_job_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(n);
    let salt = h.finish();
    format!("login-{n}-{salt:016x}")
}

/// 起一份作业：起那一家的登录子命令，等它打印链接（至多 [`START_WITHIN`]）。同一个号已有一份 ⇒ 先替掉（杀它）。
/// 起不来 · 没给出链接就退了 · 等不到链接 ⇒ `Err(那一句 ＋ 原话)`。给了链接 ⇒ 回链接，哪怕它随后（`start` 醒来之前）就退了：结局走「结束了」回调。
pub fn start(a: &SignInAsk, on_end: OnEnd) -> Result<Started, Said> {
    let f = a.face;
    let failed = |why: &str| start_failed(&f, why);
    let child = child_of(
        &f,
        f.args,
        a.then,
        a.dir,
        a.cwd.as_deref(),
        a.path.as_deref(),
    )?;
    let conv = if f.terminal {
        child.converse_in_terminal()
    } else {
        child.converse()
    };
    let mut conv = conv.map_err(|e| e.into_cmd_said("failed", failed).1)?;
    let heard = conv
        .take_heard()
        .ok_or_else(|| Said::from(copy_core::copy_text("beLogin.start.noLink", &[])))?;
    let job = new_job_id();
    let (link_tx, link_rx) = mpsc::channel::<Result<Shown, String>>();
    let fresh = Job {
        conn: a.conn,
        target: a.target.to_string(),
        secrets: Vec::new(),
        conv,
        face: f,
        url: String::new(),
        waiter: None,
    };
    // 发起它的那条连接已经撤了（读循环先读到 EOF、先收了作业）⇒ 不留：这份当场收（杀它），回「本次登录不存在」。
    //   撤与登记在同一把锁里判：留下的作业握着那条连接的应答那一路，流读到 EOF 后等它交应答才收场。
    // 留得下才替掉同一个目标的旧作业（它的读线程看到作业不在了就不出声）：撤了的连接上晚到的这一份不碰别人的。
    //   收掉的（替掉的旧作业 · 晚到的这一份）都在锁外落（落下就杀子进程）。
    let (old, late): (Vec<Job>, Option<Job>) = {
        let mut t = jobs();
        if withdrawn().contains(&a.conn) {
            (Vec::new(), Some(fresh))
        } else {
            let ids: Vec<String> = t
                .iter()
                .filter(|(_, j)| j.target == a.target)
                .map(|(id, _)| id.clone())
                .collect();
            let old = ids.into_iter().filter_map(|id| t.remove(&id)).collect();
            t.insert(job.clone(), fresh);
            (old, None)
        }
    };
    drop(old);
    if late.is_some() {
        drop(late);
        return Err(Said::from(copy_core::copy_text(
            "beLogin.finish.noJob",
            &[],
        )));
    }
    {
        let job = job.clone();
        // 读线程跟发起它的这条线程记到同一处日志（它说的话也守「粘回的东西不进日志」那一条）。
        let log = tracing::dispatcher::get_default(tracing::Dispatch::clone);
        std::thread::spawn(move || {
            tracing::dispatcher::with_default(&log, || {
                listen(&job, f, &heard, link_tx, on_end);
            });
        });
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "`login-start` 等登录子命令打印链接的一次有界等待：它要先问一次服务端拿登录参数，网络卡住时没有它这条命令就一直挂着"
    )]
    let got = match link_rx.recv_timeout(START_WITHIN) {
        Ok(Ok(shown)) => Ok(shown),
        Ok(Err(tail)) => Err(Said::with_raw(
            copy_core::copy_text("beLogin.start.exited", &[]),
            &tail,
        )),
        Err(_) => {
            jobs().remove(&job);
            Err(Said::from(copy_core::copy_text(
                "beLogin.start.noLink",
                &[],
            )))
        }
    };
    // 有没有链接只看它说过的（读线程收到链接时已把它记进作业）：链接给了、它在这条线程醒来之前就退了 ⇒ 照样回链接，
    //   结局由「结束了」回调报，两边说的是同一件事（不看醒来时作业还在不在，不比谁先醒）。
    let (url, code) = got?;
    Ok(Started { job, url, code })
}

/// 「起 {program} 登录失败 · {why}」那一句。
fn start_failed(f: &SignInFace, why: &str) -> String {
    copy_core::copy_text(
        "beLogin.start.failed",
        &[("program", f.program), ("why", why)],
    )
}

/// 那一家的一条登录子命令（登录 · 退出 · 状态都从这里起）：程序照 `path`（`None` ⇒ 起会话那个 shell 的）找，
/// 号的配置目录交 `dir_env`（账号 0 ⇒ 摘掉），摘掉 `env_remove`。
fn child_of(
    f: &SignInFace,
    args: &[&str],
    then: &[String],
    dir: Option<&str>,
    cwd: Option<&std::path::Path>,
    path: Option<&str>,
) -> Result<Child, Said> {
    let at = crate::platform::shell::agent_launch(f.program, path)
        .map_err(|why| Said::from(start_failed(f, &why)))?;
    #[expect(
        clippy::disallowed_methods,
        reason = "在 app 里登录 · 退出 · 问状态：起那一家官方登录子命令（适配层登记的那一形，argv 不过 shell，stdin 只写人粘回来的码）；令牌由官方客户端写进那个号自己的配置目录，后端不写"
    )]
    let mut child = Child::new(at.program).args(at.lead).args(args).args(then);
    child = match dir {
        Some(d) => child.env(f.dir_env, d),
        None => child.env_remove(f.dir_env),
    };
    for k in f.env_remove {
        child = child.env_remove(k);
    }
    if let Some(d) = cwd {
        child = child.current_dir(d);
    }
    Ok(child)
}

/// 一个号要退出 · 问状态时交的：号的配置目录（账号 0 ⇒ `None`）· 工作目录 · `PATH`（判据交；生产 ⇒ `None`）·
/// 发起方的截止时刻（请求信封带的期限；比 [`ONCE_WITHIN`] 近 ⇒ 照它）。
pub struct OnceAsk {
    pub face: SignInFace,
    pub dir: Option<String>,
    pub cwd: Option<std::path::PathBuf>,
    pub path: Option<String>,
    pub until: Option<Until>,
}

/// 退出 · 问状态那一条没给期限时的上限（毫秒）：判据钉它恰是 30 秒（等满它太久，判据不等）。
#[cfg(any(test, feature = "test-support"))]
pub fn once_within_ms() -> u64 {
    ONCE_WITHIN.as_ms()
}

/// 跑一次那一条（[`ONCE_WITHIN`] 与发起方期限取近的为限）⇒ 退出码 ＋ 它说的几行（stdout 在前）。
fn run_once(a: &OnceAsk, args: &[&str]) -> Result<(Option<i32>, Vec<String>), Said> {
    let f = a.face;
    let out = child_of(
        &f,
        args,
        &[],
        a.dir.as_deref(),
        a.cwd.as_deref(),
        a.path.as_deref(),
    )?
    .run(Deadline::within(ONCE_WITHIN, a.until))
    .map_err(|e| e.into_cmd_said("failed", |why| start_failed(&f, why)).1)?;
    let lines = [&out.stdout, &out.stderr]
        .iter()
        .flat_map(|b| {
            String::from_utf8_lossy(b)
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    Ok((out.status.code(), lines))
}

/// 退出一个号的登录：跑那一家声明的那一条（[`SignInFace::sign_out`]），退 0 ⇒ 成。没声明 ⇒ `Ok(false)`（帧面答「不支持」）；
/// 起不来 · 退非 0 ⇒ `Err`（那一句 ＋ 它最后说的几行）。令牌由那一家自己删，核心不碰。
pub fn sign_out(a: &OnceAsk) -> Result<bool, Said> {
    let Some(args) = a.face.sign_out else {
        return Ok(false);
    };
    let (code, lines) = run_once(a, args)?;
    if code == Some(0) {
        return Ok(true);
    }
    Err(Said::with_raw(
        copy_core::copy_text("beLogin.out.failed", &[]),
        &tail_of(&lines),
    ))
}

/// 问一个号登没登：跑那一家声明的那一条（[`SignInFace::status`]），照它的读法读。没声明 ⇒ `Ok(None)`（帧面答「不支持」）；
/// 起不来 · 读不出 ⇒ `Err`（那一句 ＋ 它最后说的几行）。
pub fn status(a: &OnceAsk) -> Result<Option<bool>, Said> {
    let Some(s) = a.face.status else {
        return Ok(None);
    };
    let (code, lines) = run_once(a, s.args)?;
    match (s.read)(code, &lines) {
        Some(b) => Ok(Some(b)),
        None => Err(Said::with_raw(
            copy_core::copy_text("beLogin.status.unreadable", &[]),
            &tail_of(&lines),
        )),
    }
}

/// 原话里带的最后 [`TAIL_LINES`] 行。
fn tail_of(lines: &[String]) -> String {
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

/// 一份作业的读线程：认链接（交给 `start`）· 认「码不对」（交给正在等的 `finish`）· 它退了 ⇒ 收作业、交结局。
fn listen(
    job: &str,
    f: SignInFace,
    heard: &mpsc::Receiver<Heard>,
    link_tx: mpsc::Sender<Result<Shown, String>>,
    on_end: OnEnd,
) {
    let mut tail: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    // 链接（与显示码那一形的码）交给 `start` 了没有。
    let mut linked = false;
    let mut link: Option<String> = None;
    // 显示码那一形：交链接之前它说过的几行（读码用；够不着码的长输出只留最后 [`SHOWN_LINES`] 行）。
    let mut shown: Vec<String> = Vec::new();
    let push = |tail: &mut std::collections::VecDeque<String>, l: &str| {
        if tail.len() == TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(l.to_string());
    };
    let code = loop {
        match heard.recv() {
            Ok(Heard::Out(l) | Heard::Err(l)) => {
                if !linked {
                    let fresh = link.is_none();
                    if fresh {
                        link = (f.link_in)(&l);
                        if let (Some(url), Some(j)) = (&link, jobs().get_mut(job)) {
                            j.url = url.clone();
                        }
                    }
                    let shown_code = match f.paste {
                        PasteShape::ShowCode(read) => {
                            if shown.len() == SHOWN_LINES {
                                shown.remove(0);
                            }
                            shown.push(l.clone());
                            Some(read(&shown))
                        }
                        _ => None,
                    };
                    // 链接有了；显示码那一形还要等到码。
                    let ready = match (&link, &shown_code) {
                        (Some(url), None) => Some((url.clone(), None)),
                        (Some(url), Some(Some(c))) => Some((url.clone(), Some(c.clone()))),
                        _ => None,
                    };
                    if let Some(got) = ready {
                        linked = true;
                        // `login-start` 等链接已过期限放手 ⇒ 这条链接没人收（作业已收）
                        link_tx.send(Ok(got)).discard(Why::PeerGone);
                    }
                    if fresh && link.is_some() {
                        continue;
                    }
                }
                if f.paste.pasted().is_some_and(|p| (p.said_bad)(&l)) {
                    if let Some(w) = jobs().get_mut(job).and_then(|j| j.waiter.take()) {
                        // `login-finish` 等结局已过期限、回了「暂无答复」⇒ 没人收（作业还在，可再粘）
                        w.send(Waited::BadPaste).discard(Why::PeerGone);
                    }
                }
                let l = scrubbed(
                    &l,
                    jobs().get(job).map(|j| j.secrets.as_slice()).unwrap_or(&[]),
                );
                push(&mut tail, &l);
            }
            Ok(Heard::Exited(code)) => break code,
            Err(_) => break None,
        }
    };
    // 只记退出码：作业号（`finish` · `cancel` 凭它）· 链接 · 它说的话都不进日志。
    tracing::info!("登录作业收了：退出码 {code:?}");
    let tail: Vec<String> = tail.into_iter().collect();
    let tail = tail.join("\n");
    let still = jobs().remove(job);
    // 没给出链接就退了 ⇒ 告诉还在等链接的 `start`（它照实回「起不成」）。
    if !linked {
        // `login-start` 等链接已过期限、自己回了「链接没有出现」⇒ 没人收
        link_tx.send(Err(tail)).discard(Why::PeerGone);
        return;
    }
    // 作业已经不在（取消 · 替掉 · 连接断）⇒ 不出声。
    let Some(j) = still else { return };
    let ended = if code == Some(0) {
        SignInEnd::Done
    } else {
        SignInEnd::Failed(Said::with_raw(
            copy_core::copy_text("beLogin.finish.refused", &[]),
            &tail,
        ))
    };
    drop(j.conv);
    // 先报「结束了」，再答还在等的 `finish`：`finish` 一返回，这份作业的结局就已经报出去了（不让两条线程比快慢）。
    on_end(job, &ended);
    if let Some(w) = j.waiter {
        // `login-finish` 等结局已过期限放手；结束回调在它之前已经推给发起它的连接
        w.send(Waited::SignInEnd(ended)).discard(Why::PeerGone);
    }
}

/// 把粘回来的东西交给那份作业，等那一家的结局（至多 [`FINISH_WITHIN`]）。格式对不上这一趟的链接 ⇒ 不写、`BadPaste`。
/// 成 ⇒ 那份作业的目标键（起它时交的那一个）。
#[expect(
    clippy::disallowed_methods,
    reason = "`login-finish` 等那一家换码的一次有界等待：码写进去之后，它去令牌端点换一次、再拉一次资料；卡住时没有它这条命令就一直挂着"
)]
pub fn finish(job: &str, pasted: &str) -> Result<String, FinishFail> {
    let (tx, rx) = mpsc::channel::<Waited>();
    let account = {
        let mut t = jobs();
        let j = t.get_mut(job).ok_or(FinishFail::NoJob)?;
        let pasted = pasted.trim();
        // 不粘回的那两形没有判法（`PasteShape::pasted` 为 `None`）⇒ 不往它 stdin 里写任何东西。
        if !j
            .face
            .paste
            .pasted()
            .is_some_and(|p| (p.fits)(pasted, &j.url))
        {
            return Err(FinishFail::BadPaste);
        }
        j.secrets.extend(secret_pieces(pasted));
        if j.conv.say(pasted).is_err() {
            return Err(FinishFail::NoJob);
        }
        j.waiter = Some(tx);
        j.target.clone()
    };
    match rx.recv_timeout(FINISH_WITHIN) {
        Ok(Waited::SignInEnd(SignInEnd::Done)) => Ok(account),
        Ok(Waited::SignInEnd(SignInEnd::Failed(s))) => Err(FinishFail::Refused(s)),
        Ok(Waited::BadPaste) => Err(FinishFail::BadPaste),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            if let Some(j) = jobs().get_mut(job) {
                j.waiter = None;
            }
            Err(FinishFail::Slow)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(FinishFail::NoJob),
    }
}

/// 粘进去的东西里要打码的几段：整段 ＋ 按 `? & # =` 切开后够长的几段（终端按屏宽折行 · 只回显一截时也认得出）。
fn secret_pieces(pasted: &str) -> Vec<String> {
    const LONG: usize = 8;
    std::iter::once(pasted)
        .chain(pasted.split(['?', '&', '#', '=']))
        .filter(|p| p.len() >= LONG)
        .map(str::to_string)
        .collect()
}

/// 打码那一格（不是文案：只是把一段换成一个省略号）。
const MASK: char = '\u{2026}';

/// 一行里粘进去过的那几段换成 [`MASK`]（长的先换）。
fn scrubbed(line: &str, secrets: &[String]) -> String {
    let mut by_len: Vec<&String> = secrets.iter().collect();
    by_len.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut mask = [0u8; 4];
    let mask: &str = MASK.encode_utf8(&mut mask);
    let mut out = line.to_string();
    for s in by_len {
        out = out.replace(s.as_str(), mask);
    }
    out
}

/// 取消一份作业（杀它）。回：有没有这一份。
pub fn cancel(job: &str) -> bool {
    let j = jobs().remove(job);
    j.is_some()
}

/// 撤过的连接（最近 [`WITHDRAWN_KEEP`] 条）：撤了之后才来登记的作业当场收（[`start`]）。锁的次序：先作业表、后它。
fn withdrawn() -> std::sync::MutexGuard<'static, std::collections::VecDeque<u64>> {
    static WITHDRAWN_CONNS: Mutex<std::collections::VecDeque<u64>> =
        Mutex::new(std::collections::VecDeque::new());
    WITHDRAWN_CONNS.lock().unwrap_or_else(|p| p.into_inner())
}

/// 撤过的连接记几条（再早撤的那条连接上还有作业起来 ⇒ 认不出，照常登记）。
const WITHDRAWN_KEEP: usize = 256;

/// 一条连接发起的全部作业：连接断了就收（[`Desk`] 的 `Drop`）；记下它撤过。
fn withdraw_conn(conn: u64) {
    let gone: Vec<Job> = {
        let mut t = jobs();
        {
            let mut w = withdrawn();
            w.push_back(conn);
            while w.len() > WITHDRAWN_KEEP {
                w.pop_front();
            }
        }
        let ids: Vec<String> = t
            .iter()
            .filter(|(_, j)| j.conn == conn)
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter().filter_map(|id| t.remove(&id)).collect()
    };
    drop(gone);
}

/// 一条连接上的登录作业：随连接的读循环一起死 ⇒ 它发起的作业一律收。
pub struct Desk {
    conn: u64,
}

impl Desk {
    /// `conn` ＝ 这条连接的号（与待答请求同一个号：`control::sessions::asks::Desk::conn`）。
    pub fn of(conn: u64) -> Desk {
        Desk { conn }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        withdraw_conn(self.conn);
    }
}
