//! 判据共用的假 RFB 服务：听一个 Unix 套接字，握手照 3.8（安全类型只给 None）、ServerInit 给一块 4×4 的屏，
//! 之后把收到的客户端字节全记下；收到画面请求（3）就回一帧 4×4 的 Raw。不要真 X，哪台都跑。
//! 记下的是客户端在握手（版本 12 · 安全类型 1 · ClientInit 1）之后发来的那一段。

use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// 屏的边长（像素）。
pub const SIDE: u16 = 4;

/// 一个跑着的假服务：收到的握手之后的客户端字节（所有连接并在一起）；每收一口敲一下 `more`。
#[derive(Clone, Default)]
pub struct Heard(pub Arc<Mutex<Vec<u8>>>, pub Arc<tokio::sync::Notify>);

impl Heard {
    pub fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }

    /// 等到收到的消息够 `n` 条（每收一口醒一次，不按墙钟；卡住由判据跑者的兜底上限收），交回此刻的类型号。
    pub async fn wait_types(&self, n: usize) -> Vec<u8> {
        loop {
            let more = self.1.notified();
            let t = self.types();
            if t.len() >= n {
                return t;
            }
            more.await;
        }
    }

    /// 收到的那几条消息的类型号（照切法切开）。
    pub fn types(&self) -> Vec<u8> {
        let mut c = crate::attach::Cutter::new();
        // 记下的是握手之后的那一段：先喂一段假握手把切法推到消息那一步。
        let mut hs = b"RFB 003.008\n".to_vec();
        hs.extend_from_slice(&[1, 1]);
        c.feed(&hs).unwrap();
        c.feed(&self.bytes())
            .unwrap()
            .into_iter()
            .filter_map(|p| match p {
                crate::attach::Piece::Message(t, _) => Some(t),
                crate::attach::Piece::Handshake(_) => None,
            })
            .collect()
    }
}

/// 起在 `sock` 上，一直收连接（每条连接一个任务），交回记账的那一份。
pub async fn serve(sock: &Path) -> Heard {
    let heard = Heard::default();
    let listener = own_chan::bind(sock).unwrap();
    let h = heard.clone();
    tokio::spawn(async move {
        loop {
            let Ok(own_chan::Accepted::Ours(stream)) = listener.accept().await else {
                return;
            };
            let h = h.clone();
            tokio::spawn(async move {
                // 对端断了就收（判据只看记下的字节）。
                if let Err(e) = one(stream, h).await {
                    drop(e);
                }
            });
        }
    });
    heard
}

/// 一条连接：握手 · 记账 · 有画面请求就回一帧。
async fn one(mut s: own_chan::Stream, heard: Heard) -> std::io::Result<()> {
    s.write_all(b"RFB 003.008\n").await?;
    let mut v = [0u8; 12];
    s.read_exact(&mut v).await?;
    s.write_all(&[1, 1]).await?; // 一种安全类型：None
    let mut pick = [0u8; 1];
    s.read_exact(&mut pick).await?;
    s.write_all(&0u32.to_be_bytes()).await?; // SecurityResult：成了
    let mut shared = [0u8; 1];
    s.read_exact(&mut shared).await?;
    // ServerInit：宽 · 高 · 像素格式（32 位 BGRA 小端）· 名字
    let mut init = Vec::new();
    init.extend_from_slice(&SIDE.to_be_bytes());
    init.extend_from_slice(&SIDE.to_be_bytes());
    init.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
    init.extend_from_slice(&4u32.to_be_bytes());
    init.extend_from_slice(b"fake");
    s.write_all(&init).await?;
    let mut cutter = crate::attach::Cutter::new();
    let mut hs = b"RFB 003.008\n".to_vec();
    hs.extend_from_slice(&[1, 1]);
    cutter.feed(&hs).unwrap();
    let mut buf = vec![0u8; 4096];
    loop {
        let n = s.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        heard.0.lock().unwrap().extend_from_slice(&buf[..n]);
        heard.1.notify_one();
        let Ok(pieces) = cutter.feed(&buf[..n]) else {
            return Ok(());
        };
        for p in pieces {
            if let crate::attach::Piece::Message(3, _) = p {
                s.write_all(&frame()).await?;
            }
        }
    }
}

/// 一帧整屏的 Raw 更新（4×4，像素全是 0x40）。
pub fn frame() -> Vec<u8> {
    let mut f = vec![0u8, 0];
    f.extend_from_slice(&1u16.to_be_bytes()); // 一块
    f.extend_from_slice(&0u16.to_be_bytes());
    f.extend_from_slice(&0u16.to_be_bytes());
    f.extend_from_slice(&SIDE.to_be_bytes());
    f.extend_from_slice(&SIDE.to_be_bytes());
    f.extend_from_slice(&0i32.to_be_bytes()); // Raw
    f.extend(std::iter::repeat_n(
        0x40u8,
        SIDE as usize * SIDE as usize * 4,
    ));
    f
}
