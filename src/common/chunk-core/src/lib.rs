//! **分块传的循环**：桌面文件窗口与手机嵌的 Rust 核心同一份（两端各写一份 ⇒ 块多大 · 摘要怎么算 · 一块失败之后怎样各走各的）。
//!
//! - 上传 [`stage`]：本机那份逐块读满（每块 [`CHUNK`] 字节）→ 按块号 `files-stage-chunk` 进那台的暂存区（同一个键，至多 [`WINDOW`] 块在途）→ 边送边算整份
//!   SHA-256 → 交回 [`Staged`]（块数 · 字节数 · 摘要），提交（`files-commit-upload`，同名照 `on_exists`）由调用方交。
//! - 下载 [`pull`]：`files-read-chunk` 从 0 起逐块读回（按字节寻址，至多 [`WINDOW`] 块在途），按块号依次交调用方的 [`Sink`]，读到头为止；交回总字节。
//! - 在途的那几块按块号收：哪一块没成 ⇒ 按块号最早的那个错交回、在途的丢掉（已落进那台暂存区的块由那台的孤儿扫收）；撤了 ⇒ 不再发、在途的丢掉。
//! - 带上限 [`Capped`]：包住任一 [`Sink`]，攒过调用方给的上限就停，交 [`TooLarge`]（读了多少 · 上限）；拉进内存 [`pull_capped`] 是它包住一份内存走 [`pull`]。
//! - 聊天附件草稿那一圈 [`attach`]：问收不收 → 送块（宿主照 [`stage`] 走）→ 提交，结局表 [`attach::settle`]；两端同一份，问那台的几口由各自的宿主接。
//! - 问那台的那一下是 [`Ask`]（桌面经通道、手机经常驻流）；撤 · 进度 · 本机读不动怎么说都由调用方给，分块那两半不写字（附件那一圈唯一的一句见 [`attach`]）。

use cmd_wire::files::transfer::Staged;
use cmd_wire::files::{to_hex, Carries as _, FilesStageChunkReq, ReadChunkReq, WirePath};
use cmd_wire::Call;
use sha2::Digest as _;
use std::future::Future;

/// 一块多少原始字节（== 后端 `files::READ_CHUNK_MAX_BYTES`；一块是一帧的原样体，远小于行协议的体上限）。
pub const CHUNK: usize = 256 * 1024;

/// 同时至多几块在途（上传 · 下载各自）：一问一答时吞吐受往返时延限住（50 ms ⇒ 约 5 MB/s），几块一起在路上就不等。
/// 4 不是量出来的最优值：在途的字节（4 × [`CHUNK`]）还远小于两端的行缓冲，答当场就到时与一问一答问的次数相同。
pub const WINDOW: usize = 4;

/// 问那台一条文件命令：成了 ⇒ 那条命令的回包；没成 ⇒ 调用方那一形的失败。
pub trait Ask {
    type Err;
    /// 带体的问法：入参那一行后面跟着 `body`（行协议的原样体）；回包那一行后面跟着的体一并交回（没跟 ⇒ `None`）。
    fn ask_body<C: Call + Sync>(
        &self,
        req: &C,
        body: Option<Vec<u8>>,
    ) -> impl Future<Output = Result<(C::Reply, Option<Vec<u8>>), Self::Err>>;
    /// 不带体的问法（回包后面跟着的体不要）。
    fn ask<C: Call + Sync>(&self, req: &C) -> impl Future<Output = Result<C::Reply, Self::Err>> {
        async move { self.ask_body(req, None).await.map(|(r, _)| r) }
    }
    /// `cmd` 的回包读不懂（`why` 是哪里对不上，进复制详情）：调用方那一形的「读不懂那台的回包」。
    fn misread(&self, cmd: &'static str, why: &str) -> Self::Err;
}

/// 读回来的一块交给谁（写本机文件 · 再进本机的暂存区 …）。
pub trait Sink {
    type Err;
    fn put(&mut self, bytes: Vec<u8>) -> impl Future<Output = Result<(), Self::Err>>;
}

/// 撤与进度那两口（每一块之前问一次撤；每送 / 收完一块报一次进度）。
pub trait Watch {
    /// 撤了没有。
    fn stopped(&self) -> bool;
    /// 已经过去的字节 · 总数（不知道 ⇒ `None`）。
    fn moved(&mut self, done: u64, total: Option<u64>);
}

/// 一块一块往那台的暂存区里送（同一个键、块号从 0 连着来），边送边算整份摘要。
pub struct Stager {
    key: String,
    sha: sha2::Sha256,
    chunks: u64,
    bytes: u64,
}

impl Stager {
    pub fn new(key: String) -> Self {
        Stager {
            key,
            sha: sha2::Sha256::new(),
            chunks: 0,
            bytes: 0,
        }
    }

    /// 送一块（空块不送）。
    pub async fn put<A: Ask>(&mut self, ask: &A, bytes: Vec<u8>) -> Result<(), A::Err> {
        if bytes.is_empty() {
            return Ok(());
        }
        let (req, body) = self.next(bytes);
        ask.ask_body(&req, Some(body)).await?;
        Ok(())
    }

    /// 下一块的那一问（块号往下数、字节算进摘要）；送不送、什么时候送由调用方定（[`stage`] 一次让几块在途）。
    fn next(&mut self, bytes: Vec<u8>) -> (FilesStageChunkReq, Vec<u8>) {
        self.sha.update(&bytes);
        let mut req = FilesStageChunkReq {
            key: self.key.clone(),
            seq: self.chunks,
            content: bytes,
        };
        let body = req.take_body();
        self.chunks += 1;
        self.bytes += body.len() as u64;
        (req, body)
    }

    /// 已送的字节。
    pub fn sent(&self) -> u64 {
        self.bytes
    }

    pub fn finish(self) -> Staged {
        Staged {
            key: self.key,
            chunks: self.chunks,
            bytes: self.bytes,
            sha256: to_hex(&self.sha.finalize()),
        }
    }
}

/// 一份暂存件的键（那台只收 32 位小写十六进制）：由调用方现造的 16 个随机字节写成。
pub fn key_of(random: [u8; 16]) -> String {
    to_hex(&random)
}

/// 上传那一半：`src` 逐块读满送进 `key` 那一份暂存件。撤了 ⇒ `stop()`（已送的块交那台的孤儿扫）；本机读不动 ⇒ `local(e)`。
pub async fn stage<A: Ask, R: std::io::Read>(
    ask: &A,
    key: String,
    mut src: R,
    total: Option<u64>,
    watch: &mut impl Watch,
    stop: impl Fn() -> A::Err,
    local: impl Fn(std::io::Error) -> A::Err,
) -> Result<Staged, A::Err> {
    let mut stager = Stager::new(key);
    let send = |req: FilesStageChunkReq, body: Vec<u8>| async move {
        let n = body.len() as u64;
        ask.ask_body(&req, Some(body)).await.map(|_| n)
    };
    let mut flight = Flight::default();
    let mut acked = 0u64;
    let mut more = true;
    // 本机读不动了：先不交，把块号更早、还在途的收完（那台说了错 ⇒ 交那台的，块号更早）。
    let mut broke: Option<std::io::Error> = None;
    watch.moved(0, total);
    loop {
        if watch.stopped() {
            return Err(stop());
        }
        // 已经答回来的按块号收（头一块没回 ⇒ 后面回了的先存着）；哪一块没成 ⇒ 按块号最早的那个错交回，在途的丢掉。
        while let Some(r) = flight.ready().await {
            acked += r?;
            watch.moved(acked, total);
        }
        // 已知有一块答错了（排头还没回）⇒ 这一趟注定交错，不再发新的。
        if more && flight.len() < WINDOW && !flight.doomed() {
            if watch.stopped() {
                return Err(stop());
            }
            match fill(&mut src) {
                Ok(block) => {
                    more = block.len() == CHUNK;
                    if !block.is_empty() {
                        let (req, body) = stager.next(block);
                        flight.push(send(req, body));
                    }
                }
                Err(e) => {
                    more = false;
                    broke = Some(e);
                }
            }
            continue;
        }
        match flight.next().await {
            None => break,
            Some(r) => {
                acked += r?;
                watch.moved(acked, total);
            }
        }
    }
    if let Some(e) = broke {
        return Err(local(e));
    }
    Ok(stager.finish())
}

/// 下载那一半：`path` 从 0 起逐块读回、每块按块号依次交 `sink`，读到头为止；回总字节。撤了 ⇒ `stop()`。
/// 头一问拿到大小之后，后面几块（至多 [`WINDOW`] 块在途）不等前一块答回来就问；某一块答得比一整块短又不是读到头 ⇒
/// 后面在途的丢掉、从实际读到的位置接着问（不留洞）。
pub async fn pull<A: Ask, S: Sink<Err = A::Err>>(
    ask: &A,
    path: WirePath,
    sink: &mut S,
    watch: &mut impl Watch,
    stop: impl Fn() -> A::Err,
) -> Result<u64, A::Err> {
    let read = |offset: u64| {
        let path = path.clone();
        async move {
            ask.ask_body(
                &ReadChunkReq {
                    path,
                    offset,
                    len: CHUNK as u64,
                },
                None,
            )
            .await
        }
    };
    let mut flight = Flight::default();
    // 已交给 `sink` 的字节 · 下一问的偏移 · 那台说的大小（头一问回来之前不知道）。
    let mut off = 0u64;
    let mut next = 0u64;
    let mut size: Option<u64> = None;
    loop {
        if watch.stopped() {
            return Err(stop());
        }
        let got = match flight.ready().await {
            Some(got) => Some(got),
            None if flight.len() < WINDOW
                && !flight.doomed()
                && (flight.len() == 0 || size.is_some_and(|s| next < s)) =>
            {
                flight.push(read(next));
                next += CHUNK as u64;
                continue;
            }
            None => {
                let got = flight.next().await;
                if watch.stopped() {
                    return Err(stop());
                }
                got
            }
        };
        let Some(got) = got else {
            return Ok(off);
        };
        let (d, body) = got?;
        // 块应答没跟着体 ⇒ 两端契约对不上：读不懂，不当读到头。
        let Some(body) = body else {
            return Err(ask.misread(ReadChunkReq::NAME, "files-read-chunk reply carries no body"));
        };
        let n = body.len() as u64;
        off += n;
        if n > 0 {
            sink.put(body).await?;
        }
        watch.moved(off, Some(d.size));
        size = Some(d.size);
        if d.eof || n == 0 {
            return Ok(off);
        }
        if n < CHUNK as u64 {
            // 答短了：后面那几问的偏移是照整块算的，丢掉、从实际读到的位置接着问。
            flight.clear();
            next = off;
        }
    }
}

/// 在途的那几问：按发出的先后排着，一起推；收只从排头收（排头没回，后面回了的先存着）。
/// 不引新依赖：同一个闭包造出来的都是同一种 future，排进一个队列就够。
struct Flight<F: Future> {
    queue: std::collections::VecDeque<Leg<F>>,
}

enum Leg<F: Future> {
    Running(std::pin::Pin<Box<F>>),
    Done(F::Output),
}

impl<F: Future> Default for Flight<F> {
    fn default() -> Self {
        Flight {
            queue: std::collections::VecDeque::new(),
        }
    }
}

impl<F: Future> Flight<F> {
    fn len(&self) -> usize {
        self.queue.len()
    }

    fn push(&mut self, f: F) {
        self.queue.push_back(Leg::Running(Box::pin(f)));
    }

    /// 丢掉在途的全部（那几问的答不要了）。
    fn clear(&mut self) {
        self.queue.clear();
    }

    /// 推一遍在途的每一问；排头已经回了 ⇒ 交它。空 ⇒ `Ready(None)`。
    fn poll_head(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<F::Output>> {
        use std::task::Poll;
        for leg in self.queue.iter_mut() {
            if let Leg::Running(f) = leg {
                if let Poll::Ready(v) = f.as_mut().poll(cx) {
                    *leg = Leg::Done(v);
                }
            }
        }
        match self.queue.front() {
            None => Poll::Ready(None),
            Some(Leg::Done(_)) => match self.queue.pop_front() {
                Some(Leg::Done(v)) => Poll::Ready(Some(v)),
                _ => Poll::Pending,
            },
            Some(Leg::Running(_)) => Poll::Pending,
        }
    }

    /// 排头此刻已经回了 ⇒ 交它；还没回（或空）⇒ `None`，不等。
    async fn ready(&mut self) -> Option<F::Output> {
        std::future::poll_fn(|cx| {
            std::task::Poll::Ready(match self.poll_head(cx) {
                std::task::Poll::Ready(v) => v,
                std::task::Poll::Pending => None,
            })
        })
        .await
    }

    /// 等排头回来（空 ⇒ `None`）。
    async fn next(&mut self) -> Option<F::Output> {
        std::future::poll_fn(|cx| self.poll_head(cx)).await
    }
}

impl<T, E, F: Future<Output = Result<T, E>>> Flight<F> {
    /// 在途的里已经有一问答了错（排头还没回、还没交出来）：这一趟注定交错，不该再发新的。
    fn doomed(&self) -> bool {
        self.queue
            .iter()
            .any(|leg| matches!(leg, Leg::Done(Err(_))))
    }
}

/// 拉进内存攒过了上限：已读回的字节 · 调用方给的上限。码与那一句由它带（[`TooLarge::CODE`] · [`TooLarge::said`]），用它的几处不各写一份。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge {
    pub read: u64,
    pub cap: u64,
}

impl TooLarge {
    /// 失败的码。
    pub const CODE: &'static str = "too_large";

    /// 那一句：读的途中长过了上限，带上限的大小（文案表那一条）。
    pub fn said(&self) -> String {
        copy_core::copy_text(
            "rsFilewinPicture.read.grew",
            &[("limit", &copy_core::size_text(self.cap))],
        )
    }
}

/// 带上限的那一层：包住任一 [`Sink`]，没过 `cap` 的块原样交给它；读到第一块过了 `cap` ⇒ 那一块不交、`over(TooLarge)`，[`pull`] 不读下一块。
pub struct Capped<S, F> {
    /// 包住的那一个（读完之后从这里取回它攒下的）。
    pub inner: S,
    read: u64,
    cap: u64,
    over: F,
}

impl<S, F> Capped<S, F> {
    pub fn new(inner: S, cap: u64, over: F) -> Self {
        Capped {
            inner,
            read: 0,
            cap,
            over,
        }
    }
}

impl<S: Sink, F: Fn(TooLarge) -> S::Err> Sink for Capped<S, F> {
    type Err = S::Err;
    async fn put(&mut self, bytes: Vec<u8>) -> Result<(), S::Err> {
        self.read += bytes.len() as u64;
        if self.read > self.cap {
            return Err((self.over)(TooLarge {
                read: self.read,
                cap: self.cap,
            }));
        }
        self.inner.put(bytes).await
    }
}

/// 读回来的一块攒进内存（上限由包它的 [`Capped`] 管）。
struct ToMemory<E>(Vec<u8>, std::marker::PhantomData<fn() -> E>);

impl<E> Sink for ToMemory<E> {
    type Err = E;
    async fn put(&mut self, bytes: Vec<u8>) -> Result<(), E> {
        self.0.extend_from_slice(&bytes);
        Ok(())
    }
}

/// 拉进内存那一半（读一张图 · 一小份）：同 [`pull`] 逐块读回，整份交回；攒过 `cap` 就停 ⇒ `over(TooLarge)`。撤了 ⇒ `stop()`。
pub async fn pull_capped<A: Ask>(
    ask: &A,
    path: WirePath,
    cap: u64,
    watch: &mut impl Watch,
    stop: impl Fn() -> A::Err,
    over: impl Fn(TooLarge) -> A::Err,
) -> Result<Vec<u8>, A::Err> {
    let mut sink = Capped::new(ToMemory(Vec::new(), std::marker::PhantomData), cap, over);
    pull(ask, path, &mut sink, watch, stop).await?;
    Ok(sink.inner.0)
}

/// 读满一块（或读到头）。
fn fill<R: std::io::Read>(src: &mut R) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; CHUNK];
    let mut n = 0;
    while n < CHUNK {
        match src.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    buf.truncate(n);
    Ok(buf)
}

pub mod attach;

#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

#[cfg(test)]
#[path = "../../../../tests/common/chunk-core/chunk_core_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/common/chunk-core/attach_tests.rs"]
mod attach_tests;
