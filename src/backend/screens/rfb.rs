//! 后端唯一的 RFB 客户端：连本机一块屏的 `vnc.sock`（vnc-rs），手上留一份整屏的像素（BGRA），看 · 动 · 等都经它。
//! 只说 Raw 与 CopyRect（本机 Unix 套接字，不省带宽）；不认口令（x11vnc 开在家里的套接字上、`-nopw`）。
//! 收光标形（`CursorPseudo`）：x11vnc 把指针另送、不画进画面，手上这一份像素里没有指针（指针挪了不算画面变）。

use copy_core::copy_text;
use copy_core::said::Said;
use std::path::Path;
use vnc::{PixelFormat, VncConnector, VncEncoding, VncEvent, X11Event};

/// 连着的一块屏。
pub struct Rfb {
    client: vnc::VncClient,
    pub width: u16,
    pub height: u16,
    /// 整屏像素，一个像素四字节（B G R A），按行。
    pub pixels: Vec<u8>,
}

fn failed(what: &str, e: impl std::fmt::Display) -> Said {
    Said::with_raw(copy_text("beScreens.rfb.failed", &[("what", what)]), e)
}

/// 连屏 · 收一整屏各自的期限：x11vnc 卡住时看 · 动 · 等都不跟着永远挂着。
const STEP_WITHIN_MS: u64 = 10_000;

/// 一步有期限地跑；到了 ⇒ `timed_out`。
#[expect(
    clippy::disallowed_methods,
    reason = "连屏 · 收一整屏的有界等待（期限到就止，不是节拍）"
)]
async fn step<T>(
    what: &str,
    f: impl std::future::Future<Output = Result<T, Said>>,
) -> Result<T, Said> {
    match tokio::time::timeout(std::time::Duration::from_millis(STEP_WITHIN_MS), f).await {
        Ok(r) => r,
        Err(_) => Err(Said::new(
            "timed_out",
            copy_text("beScreens.rfb.timedOut", &[("what", what)]),
        )),
    }
}

impl Rfb {
    /// 连 `sock`，等到屏的尺寸、收齐建连时那一整屏（有期限）。
    pub async fn connect(sock: &Path) -> Result<Rfb, Said> {
        step("connect", Rfb::connect_now(sock)).await
    }

    async fn connect_now(sock: &Path) -> Result<Rfb, Said> {
        let stream = own_chan::connect(sock)
            .await
            .map_err(|e| failed("connect", e))?;
        let client = VncConnector::new(stream)
            .set_auth_method(async { Ok(String::new()) })
            .add_encoding(VncEncoding::Raw)
            .add_encoding(VncEncoding::CopyRect)
            .add_encoding(VncEncoding::CursorPseudo)
            .allow_shared(true)
            .set_pixel_format(PixelFormat::bgra())
            .build()
            .map_err(|e| failed("handshake", e))?
            .try_start()
            .await
            .map_err(|e| failed("handshake", e))?
            .finish()
            .map_err(|e| failed("handshake", e))?;
        let mut rfb = Rfb {
            client,
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        while rfb.width == 0 {
            let ev = rfb
                .client
                .recv_event()
                .await
                .map_err(|e| failed("handshake", e))?;
            rfb.apply(ev);
        }
        // vnc-rs 建连时自己发过一条整屏请求：先把那一帧收齐，之后的整屏请求才认得出是自己那一次的回帧。
        rfb.collect_full().await?;
        Ok(rfb)
    }

    /// 收一个事件、画进手上那一份；交回这一个事件改了多少像素（不是画面的事件 ⇒ 0）。
    fn apply(&mut self, ev: VncEvent) -> usize {
        match ev {
            VncEvent::SetResolution(s) => {
                self.width = s.width;
                self.height = s.height;
                self.pixels = vec![0; s.width as usize * s.height as usize * 4];
                0
            }
            VncEvent::RawImage(r, data) => {
                let w = self.width as usize;
                let row = r.width as usize * 4;
                for y in 0..r.height as usize {
                    let at = ((r.y as usize + y) * w + r.x as usize) * 4;
                    let from = y * row;
                    if let (Some(dst), Some(src)) = (
                        self.pixels.get_mut(at..at + row),
                        data.get(from..from + row),
                    ) {
                        dst.copy_from_slice(src);
                    }
                }
                r.width as usize * r.height as usize
            }
            VncEvent::Copy(dst, src) => {
                let w = self.width as usize;
                let row = src.width as usize * 4;
                let copy: Vec<Vec<u8>> = (0..src.height as usize)
                    .map(|y| {
                        let at = ((src.y as usize + y) * w + src.x as usize) * 4;
                        self.pixels
                            .get(at..at + row)
                            .map(<[u8]>::to_vec)
                            .unwrap_or_default()
                    })
                    .collect();
                for (y, line) in copy.iter().enumerate() {
                    let at = ((dst.y as usize + y) * w + dst.x as usize) * 4;
                    if let Some(d) = self.pixels.get_mut(at..at + line.len()) {
                        d.copy_from_slice(line);
                    }
                }
                dst.width as usize * dst.height as usize
            }
            _ => 0,
        }
    }

    /// 要一整屏：发整屏请求，收到盖满整屏那么多像素为止。
    /// 同一条连接按先后：这一帧收齐，排在这次请求之前送出的输入都已写到屏上。
    pub async fn full_frame(&mut self) -> Result<(), Said> {
        self.client
            .input(X11Event::FullRefresh)
            .await
            .map_err(|e| failed("refresh", e))?;
        step("frame", self.collect_full()).await
    }

    /// 收画面事件，直到改过的像素盖满整屏那么多。
    async fn collect_full(&mut self) -> Result<(), Said> {
        let all = self.width as usize * self.height as usize;
        let mut got = 0;
        while got < all {
            let ev = self
                .client
                .recv_event()
                .await
                .map_err(|e| failed("frame", e))?;
            got += self.apply(ev);
        }
        Ok(())
    }

    /// 要一次增量更新，交回这一次收到改了多少像素（等到第一个画面事件为止）。
    /// 服务端可能单拿一次更新只送光标形（光标换了形），那一次请求就用掉了：收到光标形 ⇒ 再要一次。
    pub async fn next_change(&mut self) -> Result<usize, Said> {
        self.client
            .input(X11Event::Refresh)
            .await
            .map_err(|e| failed("refresh", e))?;
        loop {
            let ev = self
                .client
                .recv_event()
                .await
                .map_err(|e| failed("frame", e))?;
            let cursor = matches!(ev, VncEvent::SetCursor(..));
            let n = self.apply(ev);
            if n > 0 {
                return Ok(n);
            }
            if cursor {
                self.client
                    .input(X11Event::Refresh)
                    .await
                    .map_err(|e| failed("refresh", e))?;
            }
        }
    }

    /// 送一个输入事件。
    pub async fn send(&self, ev: X11Event) -> Result<(), Said> {
        self.client.input(ev).await.map_err(|e| failed("input", e))
    }

    pub async fn close(self) {
        if let Err(e) = self.client.close().await {
            tracing::debug!("rfb close: {e}");
        }
    }
}
