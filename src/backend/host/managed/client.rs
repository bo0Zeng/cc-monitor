//! 后端这一端对托管口的同步小客户端：连上 · 说 `hello{want: view, who: backend}` · 说要说的 · 等回音 · 说再见。
//! 读写都有期限（托管进程不答 ⇒ 照实报，不挂住调用方的线程）。持有输入那一条长连接在 [`super::hold`]。

use super::wire::{self, ClientRow, Ctl, Frame, Size, Want, Who, WhoKind, PROTO};
use std::io::{Read, Write};
use std::path::Path;

/// 一次读 · 一次写最多等几秒（不是定时器：有字节就返回）。
const WITHIN_SECS: u64 = 5;

fn bad(why: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_string())
}

/// 连上、设好期限、说 `hello`（只看：后端从不改尺寸；`front` ＝ 替哪个前端问）。
pub fn open(sock: &Path, front: Option<&str>) -> std::io::Result<own_chan::BlockingStream> {
    let s = own_chan::connect_blocking(sock)?;
    #[expect(
        clippy::disallowed_methods,
        reason = "后端经托管口问一下的读写期限：有字节就返回，不驱动循环"
    )]
    let within = std::time::Duration::from_secs(WITHIN_SECS);
    s.set_read_timeout(Some(within))?;
    s.set_write_timeout(Some(within))?;
    let hello = Ctl::Hello {
        proto: PROTO,
        build: crate::common::id::BUILD_ID.to_string(),
        want: Want::View,
        size: None,
        who: Who {
            kind: WhoKind::Backend,
            client: front.map(str::to_string),
        },
    };
    send(&s, &Frame::Ctl(hello))?;
    Ok(s)
}

/// 写一帧。
pub(crate) fn send(s: &own_chan::BlockingStream, f: &Frame) -> std::io::Result<()> {
    (&*s).write_all(&wire::encode(f))
}

/// 从这条连接上读一帧（`buf` 存着上一回剩下的半帧）。断了 ⇒ `UnexpectedEof`。
pub fn next_frame(s: &own_chan::BlockingStream, buf: &mut Vec<u8>) -> std::io::Result<Frame> {
    frame_from(&mut &*s, buf)
}

/// [`next_frame`] 读的那一圈（判据拿别的读端喂它）。
pub(crate) fn frame_from<R: Read>(r: &mut R, buf: &mut Vec<u8>) -> std::io::Result<Frame> {
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if let Some((f, used)) = wire::decode(buf).map_err(|e| bad(&e.to_string()))? {
            buf.drain(..used);
            return Ok(f);
        }
        // 带读期限的读被信号打断回 `EINTR`（不管 `SA_RESTART`）：接着读，不当连接断了。
        let n = match r.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

/// 说再见是礼貌：写不出去也不影响已经问到的。
pub fn bye(s: &own_chan::BlockingStream) {
    if let Err(e) = send(s, &Frame::Ctl(Ctl::Bye)) {
        tracing::debug!("托管口：说再见没说成：{e}");
    }
}

fn ended() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::NotConnected, "hosted terminal ended")
}

/// 说完 `ctls`，读到 `pick` 认的那一帧为止（终端结束了 ⇒ `NotConnected`），说再见。
fn ask<T>(sock: &Path, ctls: Vec<Ctl>, pick: impl Fn(Ctl) -> Option<T>) -> std::io::Result<T> {
    let s = open(sock, None)?;
    for c in ctls {
        send(&s, &Frame::Ctl(c))?;
    }
    let t = upto(&s, &mut Vec::new(), pick)?;
    bye(&s);
    Ok(t)
}

/// 读到 `pick` 认的那一控制帧为止（终端结束了 ⇒ `NotConnected`）。
fn upto<T>(
    s: &own_chan::BlockingStream,
    buf: &mut Vec<u8>,
    pick: impl Fn(Ctl) -> Option<T>,
) -> std::io::Result<T> {
    loop {
        match next_frame(s, buf)? {
            Frame::Ctl(Ctl::Ended { .. }) => return Err(ended()),
            Frame::Ctl(c) => {
                if let Some(t) = pick(c) {
                    return Ok(t);
                }
            }
            _ => {}
        }
    }
}

/// 写 sid 进那个托管终端的事实，等托管进程写完才回：同一条连接上 `tag` 之后紧跟一个 `clients`，
/// 托管进程按收到的先后逐帧做完（写事实在处理 `tag` 那一下当场做）⇒ `clients` 有了回音，事实已在盘上。
pub fn tag(sock: &Path, sid: &str) -> std::io::Result<()> {
    let tag = Ctl::Tag {
        sid: sid.to_string(),
        agent: String::new(),
    };
    ask(sock, vec![tag, Ctl::Clients], |c| {
        matches!(c, Ctl::ClientsAre { .. }).then_some(())
    })
}

/// 里面那个 ccm（自己的 pid `by`）起好 agent 那一跳时交它的 pid 与包没包一层（[`Ctl::Hop`]）：**只发不等回话**（起 agent 不多等）。
/// `Ok` ＝ `hello` · `hop` · `bye` 写出去了，不是「写成了」：写没写成只看事实里有没有那一跳（托管进程随后写；
/// 后端的观测侧见事实一改就重对一次打标）。旧托管进程不认 `hop` ⇒ 它不理，事实里一直没有那一跳，打标那一判照实落说不清。
/// 连接失败 · `hop` 写不出去 ⇒ `Err`（没交上）；之后的再见写不出去不算（同 [`bye`]）。
pub fn hop_started(sock: &Path, by: u32, pid: u32, wrapped: bool) -> std::io::Result<()> {
    let s = open(sock, None)?;
    send(&s, &Frame::Ctl(Ctl::Hop { by, pid, wrapped }))?;
    bye(&s);
    Ok(())
}

/// 连着的各端（问的这一条自己不算：去掉 `mine` 那一行）。
pub fn clients(sock: &Path) -> std::io::Result<Vec<ClientRow>> {
    ask(sock, vec![Ctl::Clients], |c| match c {
        Ctl::ClientsAre { clients } => Some(clients.into_iter().filter(|r| !r.mine).collect()),
        _ => None,
    })
}

/// 往会话说一句（会话输入队投递那一下）：不持有输入，托管进程照写、不换持有者，写进去了回 `said`。
/// 先读 `welcome`：托管进程是不认 `say` 的旧版本（proto 低于 [`wire::SAY_SINCE`]）⇒ 不说、报 `Unsupported`（那个托管终端要重开）。
pub fn say(sock: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| bad("say: not utf-8"))?;
    let s = open(sock, None)?;
    let mut buf = Vec::new();
    speaks(&s, &mut buf, wire::SAY_SINCE, "say")?;
    send(&s, &Frame::Ctl(Ctl::Say { text }))?;
    upto(&s, &mut buf, |c| match c {
        Ctl::Said => Some(()),
        _ => None,
    })?;
    bye(&s);
    Ok(())
}

/// 读 `welcome`：托管进程的 proto 不到 `since`（认 `verb` 之前的旧版）⇒ 说再见、报 `Unsupported`（结束后恢复即进新版）。
fn speaks(
    s: &own_chan::BlockingStream,
    buf: &mut Vec<u8>,
    since: u32,
    verb: &str,
) -> std::io::Result<()> {
    let proto = upto(s, buf, |c| match c {
        Ctl::Welcome { proto, .. } => Some(proto),
        _ => None,
    })?;
    if proto < since {
        bye(s);
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!("hosted terminal speaks proto {proto}, {verb} needs {since}"),
        ));
    }
    Ok(())
}

/// 中断这一轮（会话 ■，A3-3-32-10）：托管进程往伪终端写一个 ESC，不看持有者、不看半句；等它回 `interrupted` 才回。
/// 旧托管进程（proto 低于 [`wire::INTERRUPT_SINCE`]）⇒ 不说、报 `Unsupported`。
pub fn interrupt(sock: &Path) -> std::io::Result<()> {
    let s = open(sock, None)?;
    let mut buf = Vec::new();
    speaks(&s, &mut buf, wire::INTERRUPT_SINCE, "interrupt")?;
    send(&s, &Frame::Ctl(Ctl::Interrupt))?;
    upto(&s, &mut buf, |c| {
        matches!(c, Ctl::Interrupted).then_some(())
    })?;
    bye(&s);
    Ok(())
}

/// 抓回来的一屏：回滚里最近 `back` 行 ＋ 当屏（`color` ⇒ 行里带 SGR）、尺寸、光标（行 · 列）。
pub struct Captured {
    pub lines: Vec<String>,
    pub size: Size,
    pub cursor: [u16; 2],
}

pub fn capture(sock: &Path, back: usize, color: bool) -> std::io::Result<Captured> {
    ask(sock, vec![Ctl::Capture { back, color }], |c| match c {
        Ctl::Captured {
            lines,
            size,
            cursor,
            ..
        } => Some(Captured {
            lines,
            size,
            cursor,
        }),
        _ => None,
    })
}

/// 结束这个终端（子进程组挂断）：等到 `ended`（或托管进程收尾断开）才回。
pub fn end(sock: &Path) -> std::io::Result<()> {
    let s = open(sock, None)?;
    send(&s, &Frame::Ctl(Ctl::End))?;
    let mut buf = Vec::new();
    loop {
        match next_frame(&s, &mut buf) {
            Ok(Frame::Ctl(Ctl::Ended { .. })) => return Ok(()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        }
    }
}
