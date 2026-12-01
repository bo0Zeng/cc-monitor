//! 远端那一头：`ccm -- --screen-attach <id> [--hold]`。连家里的 `vnc.sock`，标准输入输出与它两头对拷：服务端到客户端原样过；
//! 客户端到服务端按 RFB 消息切开（[`Cutter`]），每条过接手门（[`crate::hold::Gate`]）。切不开 ⇒ 断开并说一句为什么。断了不续传。
//! 本机直连那一条（帧面 `stream_face`）用同一个切法与门。

use crate::hold::Gate;
use crate::platform::fs::Own;
use copy_core::copy_text;
use copy_core::said::Said;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// 一次最多搬这么多字节（满了让上游等）。
pub const CHUNK: usize = 64 * 1024;

/// 切出来的一段：握手那几段（不过门）或一条消息（带类型号，过门）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Handshake(Vec<u8>),
    Message(u8, Vec<u8>),
}

/// 切不开：表外的消息类型 · 握手里选了不认的安全类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uncut {
    UnknownType(u8),
    Security(u8),
    /// 剪贴板一条超过上限（字节数）。
    TooLong(usize),
}

/// 客户端到服务端那一向的切法：喂字节进去，切得出几段交几段，剩下的留着等下一口。
#[derive(Debug, Default)]
pub struct Cutter {
    buf: Vec<u8>,
    /// 握手走到第几段：0 版本 · 1 安全类型 · 2 ClientInit · 3 之后都是消息。
    stage: u8,
}

/// RFB 3.8 的版本行长度。
const VERSION_LEN: usize = 12;

impl Cutter {
    pub fn new() -> Cutter {
        Cutter::default()
    }

    /// 喂一口，交回这一口切得出的那几段。切的时候只挪游标，切完一口才把切走的那一截一次挪掉。
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<Piece>, Uncut> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0;
        let got = self.cut(&mut at, &mut out);
        self.buf.drain(..at);
        got.map(|()| out)
    }

    fn cut(&mut self, at: &mut usize, out: &mut Vec<Piece>) -> Result<(), Uncut> {
        loop {
            let rest = &self.buf[*at..];
            let need = match self.stage {
                0 => Some(VERSION_LEN),
                1 | 2 => Some(1),
                _ => match rest.first() {
                    None => None,
                    Some(&t) => message_len(t, rest)?,
                },
            };
            let Some(n) = need else { break };
            if rest.len() < n {
                break;
            }
            let piece: Vec<u8> = rest[..n].to_vec();
            *at += n;
            match self.stage {
                0 => {
                    self.stage = 1;
                    out.push(Piece::Handshake(piece));
                }
                1 => {
                    // 只认 None（1）：x11vnc 开在家里的 Unix 套接字上、不设口令。
                    if piece[0] != 1 {
                        return Err(Uncut::Security(piece[0]));
                    }
                    self.stage = 2;
                    out.push(Piece::Handshake(piece));
                }
                2 => {
                    self.stage = 3;
                    out.push(Piece::Handshake(piece));
                }
                _ => out.push(Piece::Message(piece[0], piece)),
            }
        }
        Ok(())
    }
}

/// 剪贴板一条的上限：超了当切不开（不在内存里攒）。
const CUT_TEXT_MAX: usize = 1 << 20;

/// 一条客户端消息的总长（类型号在 `b[0]`）：还看不出（长度那几格没到）⇒ `Ok(None)`；表外的类型 ⇒ 切不开。
fn message_len(t: u8, b: &[u8]) -> Result<Option<usize>, Uncut> {
    let u16_at =
        |i: usize| (b.len() >= i + 2).then(|| u16::from_be_bytes([b[i], b[i + 1]]) as usize);
    // 剪贴板的长度是有符号的：负数是扩展剪贴板那一形，绝对值才是长度。
    let i32_abs_at = |i: usize| {
        (b.len() >= i + 4).then(|| {
            i32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]).unsigned_abs() as usize
        })
    };
    Ok(match t {
        0 => Some(20),
        2 => u16_at(2).map(|n| 4 + 4 * n),
        3 => Some(10),
        4 => Some(8),
        5 => Some(6),
        6 => match i32_abs_at(4) {
            Some(n) if n > CUT_TEXT_MAX => return Err(Uncut::TooLong(n)),
            n => n.map(|n| 8 + n),
        },
        150 => Some(10),
        250 => Some(4),
        248 => (b.len() >= 9).then(|| 9 + b[8] as usize),
        251 => (b.len() >= 7).then(|| 8 + 16 * b[6] as usize),
        255 => match b.get(1) {
            None => None,
            Some(0) => Some(12),
            Some(_) => return Err(Uncut::UnknownType(t)),
        },
        _ => return Err(Uncut::UnknownType(t)),
    })
}

/// 切不开那一句。
pub fn uncut_said(u: &Uncut) -> String {
    match u {
        Uncut::UnknownType(t) => {
            copy_text("beScreens.attach.unknownType", &[("type", &t.to_string())])
        }
        Uncut::Security(t) => copy_text("beScreens.attach.security", &[("type", &t.to_string())]),
        Uncut::TooLong(n) => copy_text("beScreens.attach.tooLong", &[("n", &n.to_string())]),
    }
}

/// 两头对拷：`client`（读客户端发来的 · 写回给客户端）⇄ `server`（屏的 `vnc.sock`）。客户端那一向切开过门。
/// 任何一头断了 ⇒ 收；切不开 ⇒ 交回那一句。门可以借（`&Gate`）也可以交（`Gate`：搬的那一趟要在别的任务上跑时，门随它走）。
pub async fn pump<CR, CW, S, G>(
    from_client: CR,
    to_client: CW,
    server: S,
    gate: G,
) -> Result<(), String>
where
    G: std::borrow::Borrow<Gate>,
    CR: AsyncRead + Unpin,
    CW: AsyncWrite + Unpin,
    S: AsyncRead + AsyncWrite + Unpin,
{
    pump_recorded(from_client, to_client, server, gate, None).await
}

/// 录哪一块屏（持有者那一条的输入交 [`crate::hands::feed`]，收了交 [`crate::hands::end`]）。
#[derive(Clone, Copy)]
pub struct Record<'a> {
    pub own: &'a Own,
    pub id: &'a str,
}

/// 同 [`pump`]；给了 `record` 且这一条是持有者 ⇒ 过了门的指针 · 按键 · 扩展键逐条交录制（先交、再放行），收了交回收录制。
pub async fn pump_recorded<CR, CW, S, G>(
    from_client: CR,
    mut to_client: CW,
    server: S,
    gate: G,
    record: Option<Record<'_>>,
) -> Result<(), String>
where
    G: std::borrow::Borrow<Gate>,
    CR: AsyncRead + Unpin,
    CW: AsyncWrite + Unpin,
    S: AsyncRead + AsyncWrite + Unpin,
{
    let record = record.filter(|_| gate.borrow().is_holder());
    // 这一条被丢掉（流被撤 · 进程被杀前的收尾）也要收录制：落地时还没收 ⇒ 另起一趟收。
    let mut guard = record.map(|r| crate::hands::EndOnDrop::new(r.own, r.id));
    let (mut from_server, mut to_server) = tokio::io::split(server);
    let down = async {
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = from_server
                .read(&mut buf)
                .await
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok::<(), String>(());
            }
            // 写不到查看器 ＝ 查看器那头断了：这一条照常收，不算出错。
            if to_client.write_all(&buf[..n]).await.is_err() || to_client.flush().await.is_err() {
                return Ok(());
            }
        }
    };
    // 上行那一半把门与读查看器的那一头搬进去（不借着跨等待：门不必能跨线程共享）。
    let up = async move {
        let mut from_client = from_client;
        let mut cutter = Cutter::new();
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = from_client
                .read(&mut buf)
                .await
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok::<(), String>(());
            }
            for piece in cutter.feed(&buf[..n]).map_err(|u| uncut_said(&u))? {
                let bytes = match piece {
                    Piece::Handshake(b) => b,
                    Piece::Message(_, b) if gate.borrow().pass(&b) => b,
                    Piece::Message(..) => continue,
                };
                if let (Some(r), Some(4 | 5 | 255)) = (record, bytes.first()) {
                    crate::hands::feed(r.own, r.id, &bytes).await;
                }
                to_server
                    .write_all(&bytes)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
    };
    let ended = tokio::select! {
        r = down => r,
        r = up => r,
    };
    if let Some(g) = guard.as_mut() {
        g.end().await;
    }
    ended
}

/// 开一条连屏的路（本机直连与 `--screen-attach` 同用这一个）：屏不在 ⇒ `no_screen`；要持有却有人攥着 ⇒ `held_elsewhere`；
/// 连屏的 `vnc.sock`。交回这一条的门与连上的那一头，之后交 [`pump`] 对拷。
pub async fn open(own: &Own, id: &str, hold: bool) -> Result<(Gate, own_chan::Stream), Said> {
    if crate::home::find(own, id).is_none() {
        return Err(Said::new(
            "no_screen",
            copy_text("beScreens.screen.none", &[("id", id)]),
        ));
    }
    let gate = if hold {
        Gate::holder(own, id)?.ok_or_else(|| {
            Said::new(
                "held_elsewhere",
                copy_text("beScreens.hold.elsewhere", &[("id", id)]),
            )
        })?
    } else {
        Gate::viewer(own, id)
    };
    let sock = crate::home::sock_of(own, id)?;
    let server = own_chan::connect(&sock)
        .await
        .map_err(|e| Said::with_raw(copy_text("beScreens.attach.connect", &[("id", id)]), &e))?;
    Ok((gate, server))
}

/// 没开成 · 断了的那一行（stderr 末行）：`ccm: <码>\t<那一句>\t<原话>`（原话里的换行压成空格；码缺 ⇒ 空）。远端那一头的本机后端读它说那台为什么没接上
/// （`faces/screens/stream_face.rs` 照这一形拆；拆不开的照原话说）。
pub fn failed_line(s: &Said) -> String {
    let flat = |t: &str| t.replace(['\n', '\r', '\t'], " ");
    format!(
        "{FAILED_PREFIX}{}\t{}\t{}",
        s.code.as_deref().unwrap_or_default(),
        flat(&s.said),
        flat(s.raw.as_deref().unwrap_or_default())
    )
}

/// [`failed_line`] 打头那一截。
pub const FAILED_PREFIX: &str = "ccm: ";

/// `--screen-attach` 那一跳的整个身子：解参数 · 连屏 · 对拷，交回退出码。没开成 · 断了的原因写到 stderr 一行（[`failed_line`]）。
pub fn process(args: &[String], own: &Own) -> i32 {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("ccm: {e}");
            return 2;
        }
    };
    let code = rt.block_on(async {
        match run(args, own).await {
            Ok(()) => 0,
            Err(s) => {
                eprintln!("{}", failed_line(&s));
                1
            }
        }
    });
    rt.shutdown_background();
    code
}

async fn run(args: &[String], own: &Own) -> Result<(), Said> {
    let (id, hold) = match args {
        [id] => (id, false),
        [id, h] if h == crate::flag::HOLD => (id, true),
        _ => {
            return Err(Said::new(
                "bad_args",
                copy_text("beScreens.attach.badArgs", &[]),
            ))
        }
    };
    let (gate, server) = open(own, id, hold).await?;
    let record = Record { own, id };
    pump_recorded(
        tokio::io::stdin(),
        tokio::io::stdout(),
        server,
        &gate,
        Some(record),
    )
    .await
    .map_err(|why| Said::with_raw(copy_text("beScreens.attach.ended", &[("id", id)]), why))
}
