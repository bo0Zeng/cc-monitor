//! **计量**：一条 SSH 连接的线上字节与它上面每类通道（[`Chan`]）搬的字节，各一格 [`Meter`]（累计 ＋ 最近 [`RATE_SECS`] 整秒的速率）；
//! [`Metered`] 套在一条通道的字节流上，读 · 写各记进那一类那一格。
//!
//! 复用（`pool`：每条连接的 `Heard` 里那几格）· channel 的用法（`uses`）· SFTP（`sftp`）引它；它不引本 crate 别的模块：
//! 那一格放在哪由 [`ChanMeters`] 交（池里一条连接的 `pool::Heard` 实现它）。不起定时器：翻桶在记账那一下，速率在读数那一刻算。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// 本进程单调钟的毫秒数（从第一次读起算，至少是 1 —— 0 留给「还没收到过」）。
/// 只用来比「这条连接多久没收到对端字节了」，不驱动任何等待、不让谁醒来。
pub fn mono_ms() -> u64 {
    static ORIGIN: OnceLock<tokio::time::Instant> = OnceLock::new();
    let now = tokio::time::Instant::now();
    let origin = *ORIGIN.get_or_init(|| now);
    u64::try_from(now.saturating_duration_since(origin).as_millis()).unwrap_or(u64::MAX - 1) + 1
}

/// 速率按最近几整秒算（读数那一刻所在的这一秒没满，不算）。
pub const RATE_SECS: u64 = 3;

/// 秒桶的个数：窗口那几秒 ＋ 正在记的这一秒。
const BUCKETS: usize = RATE_SECS as usize + 1;

/// 一份读数：累计字节 ＋ 最近 [`RATE_SECS`] 整秒里平均每秒的字节。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reading {
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub rate_in: u64,
    pub rate_out: u64,
}

/// 一个秒桶：哪一秒 · 那一秒里的字节。
#[derive(Clone, Copy, Default)]
struct Bucket {
    sec: u64,
    n: u64,
}

/// 一格计量：收 · 发累计字节，外加按秒分的桶（记账那一下顺手翻掉旧的那一秒，不起定时器；速率在读数那一刻算）。
/// 「现在」由调用方交（`*_at`，判据喂假钟）；不带 `_at` 的取 [`mono_ms`]。
#[derive(Default)]
pub struct Meter {
    bytes_in: AtomicU64,
    bytes_out: AtomicU64,
    /// `[收, 发]` 各一圈秒桶（第 `sec % BUCKETS` 格）。
    buckets: Mutex<[[Bucket; BUCKETS]; 2]>,
}

impl Meter {
    /// 收了 `n` 字节。
    pub fn took(&self, n: usize) {
        self.took_at(n, mono_ms());
    }

    /// 发了 `n` 字节。
    pub fn gave(&self, n: usize) {
        self.gave_at(n, mono_ms());
    }

    pub fn took_at(&self, n: usize, now_ms: u64) {
        self.bytes_in.fetch_add(n as u64, Ordering::Relaxed);
        self.bucket(0, n, now_ms);
    }

    pub fn gave_at(&self, n: usize, now_ms: u64) {
        self.bytes_out.fetch_add(n as u64, Ordering::Relaxed);
        self.bucket(1, n, now_ms);
    }

    fn bucket(&self, dir: usize, n: usize, now_ms: u64) {
        if n == 0 {
            return;
        }
        let sec = now_ms / 1000;
        let mut g = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let b = &mut g[dir][(sec % BUCKETS as u64) as usize];
        if b.sec != sec {
            *b = Bucket { sec, n: 0 };
        }
        b.n += n as u64;
    }

    /// 此刻为止的 `(收, 发)` 字节。
    pub fn bytes(&self) -> (u64, u64) {
        (
            self.bytes_in.load(Ordering::Relaxed),
            self.bytes_out.load(Ordering::Relaxed),
        )
    }

    /// 此刻的读数。
    pub fn reading(&self) -> Reading {
        self.reading_at(mono_ms())
    }

    /// `now_ms` 那一刻的读数：速率 ＝ 那一刻之前 [`RATE_SECS`] 个整秒的字节 ÷ [`RATE_SECS`]。
    pub fn reading_at(&self, now_ms: u64) -> Reading {
        let sec = now_ms / 1000;
        let g = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let rate = |dir: usize| {
            g[dir]
                .iter()
                .filter(|b| b.sec < sec && b.sec + RATE_SECS >= sec)
                .map(|b| b.n)
                .sum::<u64>()
                / RATE_SECS
        };
        let (bytes_in, bytes_out) = self.bytes();
        Reading {
            bytes_in,
            bytes_out,
            rate_in: rate(0),
            rate_out: rate(1),
        }
    }
}

/// 通道分哪几类记（同一条连接上同一类的几条记进同一格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chan {
    /// 画面（`Use::Picture`）。
    Picture = 0,
    /// sftp 会话。
    Sftp = 1,
}

impl Chan {
    pub const ALL: [Chan; 2] = [Chan::Picture, Chan::Sftp];

    /// 那一类的名字（文案表）。
    pub(crate) fn name(self) -> String {
        match self {
            Chan::Picture => copy_core::copy_text("beLinks.chan.picture", &[]),
            Chan::Sftp => copy_core::copy_text("beLinks.chan.sftp", &[]),
        }
    }
}

/// 每类通道一格在哪：池里一条连接（`pool::Heard`）交出它那一类那一格。
pub trait ChanMeters: Send + Sync {
    fn chan(&self, c: Chan) -> &Meter;
}

/// 套在一条通道的字节流上，读 · 写各记进 [`ChanMeters::chan`] 那一格的收或发。
pub struct Metered<S> {
    inner: S,
    heard: Arc<dyn ChanMeters>,
    chan: Chan,
    /// 读到的记「收」（通道那一头读进来的）；假 ⇒ 读到的记「发」（往通道里送的那一头读进来的）。
    read_is_in: bool,
}

impl<S> Metered<S> {
    /// 通道本身：读到的是远端来的（收），写出去的往远端（发）。
    pub fn inbound(inner: S, heard: Arc<impl ChanMeters + 'static>, chan: Chan) -> Self {
        Metered {
            inner,
            heard,
            chan,
            read_is_in: true,
        }
    }

    /// 要送进通道的那一头：读到的随即往远端写（发）。
    pub fn outgoing(inner: S, heard: Arc<impl ChanMeters + 'static>, chan: Chan) -> Self {
        Metered {
            inner,
            heard,
            chan,
            read_is_in: false,
        }
    }

    fn count(&self, n: usize, read: bool) {
        let m = self.heard.chan(self.chan);
        if read == self.read_is_in {
            m.took(n);
        } else {
            m.gave(n);
        }
    }
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Metered<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let r = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        let n = buf.filled().len() - before;
        if n > 0 {
            self.count(n, true);
        }
        r
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Metered<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let r = std::pin::Pin::new(&mut self.inner).poll_write(cx, buf);
        if let std::task::Poll::Ready(Ok(n)) = r {
            self.count(n, false);
        }
        r
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
