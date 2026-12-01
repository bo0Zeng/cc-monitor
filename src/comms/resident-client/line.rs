//! 按行读帧：出方向单行的上限 · 握完手的读半边（原样 / 那台认了 deflate 就边读边解）。桌面 monitor 与手机核心同一份。
//! 带上限读一行本身住 `comms_inward::line`。

use cap_core::{Cap, Over};
use std::pin::Pin;
use std::task::{ready, Context, Poll};
use tokio::io::{AsyncBufRead, AsyncRead, AsyncReadExt as _, BufReader, ReadBuf};

/// 握完手的读半边：原样，或那台在 attach 回话里认了 deflate ⇒ 回话那一行之后的字节整条是一个 raw deflate 流，边读边解。
/// 对外都是 `AsyncBufRead`：读行（`comms_inward::line::read_capped_line`）· 心跳数字节那几层不分两种。
pub enum Downstream<R> {
    Plain(BufReader<R>),
    Deflate(BufReader<Inflate<BufReader<R>>>),
}

impl<R: AsyncRead + Unpin> Downstream<R> {
    /// `r` 里已经读进来、还没交出去的字节（紧跟回话那一行的）照样算进流里。
    pub fn new(r: BufReader<R>, deflate: bool) -> Self {
        if deflate {
            Downstream::Deflate(BufReader::new(Inflate::new(r)))
        } else {
            Downstream::Plain(r)
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for Downstream<R> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Downstream::Plain(r) => Pin::new(r).poll_read(cx, out),
            Downstream::Deflate(r) => Pin::new(r).poll_read(cx, out),
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncBufRead for Downstream<R> {
    fn poll_fill_buf(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<&[u8]>> {
        match self.get_mut() {
            Downstream::Plain(r) => Pin::new(r).poll_fill_buf(cx),
            Downstream::Deflate(r) => Pin::new(r).poll_fill_buf(cx),
        }
    }

    fn consume(self: Pin<&mut Self>, amt: usize) {
        match self.get_mut() {
            Downstream::Plain(r) => Pin::new(r).consume(amt),
            Downstream::Deflate(r) => Pin::new(r).consume(amt),
        }
    }
}

/// 解一个 raw deflate 流（那台每帧 full flush ⇒ 每帧一到就解得出来，帧之间不回指）。对端关了 ⇒ 到头（流本来就不收尾）；解不开 ⇒ `InvalidData`。
pub struct Inflate<R> {
    inner: R,
    z: flate2::Decompress,
    /// 上一次是把 `out` 填满才停的 ⇒ 解压器手里可能还压着已经吃进去的输入解出的字节（停在一段回指拷贝的半中间）。
    /// 这时先不等网络、空输入再解一次把它们吐出来：一帧的压缩字节已经全到、那台随后静下来时，这一帧当场整行交出。
    backlog: bool,
}

impl<R> Inflate<R> {
    pub fn new(inner: R) -> Self {
        Inflate {
            inner,
            z: flate2::Decompress::new(false),
            backlog: false,
        }
    }
}

impl<R: AsyncBufRead + Unpin> AsyncRead for Inflate<R> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        if out.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        if this.backlog {
            let was_out = this.z.total_out();
            let space = out.remaining();
            // 空输入：只吐压着的。没吐出来（含解不开）⇒ 落到下面照常读网络，解不开的错由那一批真输入报。
            let spat = this
                .z
                .decompress(
                    &[],
                    out.initialize_unfilled(),
                    flate2::FlushDecompress::None,
                )
                .is_ok();
            let made = (this.z.total_out() - was_out) as usize;
            out.advance(made);
            this.backlog = spat && made == space;
            if made > 0 {
                return Poll::Ready(Ok(()));
            }
        }
        loop {
            let input = ready!(Pin::new(&mut this.inner).poll_fill_buf(cx))?;
            let eof = input.is_empty();
            let (was_in, was_out) = (this.z.total_in(), this.z.total_out());
            let space = out.remaining();
            let status = this.z.decompress(
                input,
                out.initialize_unfilled(),
                flate2::FlushDecompress::None,
            );
            let used = (this.z.total_in() - was_in) as usize;
            let made = (this.z.total_out() - was_out) as usize;
            Pin::new(&mut this.inner).consume(used);
            out.advance(made);
            this.backlog = made == space;
            match status {
                Err(e) if !eof => {
                    return Poll::Ready(Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        e,
                    )))
                }
                _ if made > 0 || eof => return Poll::Ready(Ok(())),
                Ok(flate2::Status::StreamEnd) => return Poll::Ready(Ok(())),
                _ if used == 0 => {
                    return Poll::Ready(Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "deflate stream made no progress",
                    )))
                }
                // 吃进去了、还没解出字节（一段 full flush 的空块）⇒ 接着读。
                _ => {}
            }
        }
    }
}

/// backend 出方向单行的字节上限：一帧 = 一条 Claude jsonl 行。不等于 backend 入方向命令信封的 `inbound::MAX_LINE_BYTES`（1 MiB）—— 两者不是同一个量。
/// 真实的 jsonl 里最长一行接近 3 MiB、上百行超过 1 MiB；抄 1 MiB 会丢真实的行，用户还会看到一条「丢了帧」的健康提示。
/// 64 MiB 留足余量：帧内换行被后端转义成 `\n` 两字符（最坏接近翻倍），工具输出体量只会变大。
/// 超限语义：丢弃 + 带身份报告（`REMOTE_HEALTH` + `kind: "line_too_long"`，与拥塞那一句同一个出口），不许静默。
pub const BACKEND_FRAME_LINE_CAP: Cap = Cap {
    bytes: 64 * 1024 * 1024,
    over: Over::DropAndReport,
};

// ── 带体的帧 ─────────────────────────────────────────────────────────────────
//
// 一帧两形：`<JSON>\n`，或 `<n> <JSON>\n` 后面紧跟 n 字节原样体（n 十进制、后面一个空格）。帧的 JSON 恒以 `{` 起，两形不撞。
// 文件内容（`files-read-chunk` 的回包 · `files-stage-chunk` 的入参）就这样过线，不进 JSON。
// 两头（后端写者 · 入方向读循环 · CLI 面 · 常驻客户端 · 壳本机两条载体）都经这一份拼与读。

/// 一帧的原样体至多多大（文件块 256 KiB，留余量）。超了 ⇒ 读完丢掉、交「体超限」（[`Framed::BodyOver`]，那一行留着）。
pub const BODY_CAP: Cap = Cap {
    bytes: 4 * 1024 * 1024,
    over: Over::DropAndReport,
};

/// 体长那一段最多几位数字（`u64` 的十进制位数）：再长就不是头。
const HEAD_DIGITS: usize = 20;

/// 拼一帧：不带体 ⇒ `<json>\n`；带体 ⇒ `<n> <json>\n<体>`（体长 0 也照写：带体、体长 0）。`json` 里不许有裸换行（serde_json 写的不会有）。
pub fn frame_bytes(json: &str, body: Option<&[u8]>) -> Vec<u8> {
    match body {
        None => {
            let mut out = Vec::with_capacity(json.len() + 1);
            out.extend_from_slice(json.as_bytes());
            out.push(b'\n');
            out
        }
        Some(b) => {
            let head = format!("{} ", b.len());
            let mut out = Vec::with_capacity(head.len() + json.len() + 1 + b.len());
            out.extend_from_slice(head.as_bytes());
            out.extend_from_slice(json.as_bytes());
            out.push(b'\n');
            out.extend_from_slice(b);
            out
        }
    }
}

/// 一行（不含 `\n`）的头：带体 ⇒ `Some((体长, JSON 起在第几个字节))`；不带体 · 头写坏（数字后面不是空格 · 数字过长）⇒ `None`
/// （整行原样当 JSON 解，坏头在解 JSON 那一步认不出）。同步读的一头（壳 stdio 载体）拿它解头、自己 `read_exact` 体。
pub fn body_head(line: &[u8]) -> Option<(u64, usize)> {
    let digits = line.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > HEAD_DIGITS || line.get(digits) != Some(&b' ') {
        return None;
    }
    let n = std::str::from_utf8(&line[..digits]).ok()?.parse().ok()?;
    Some((n, digits + 1))
}

/// 读一帧的结局。
#[derive(Debug, PartialEq, Eq)]
pub enum Framed {
    /// 一帧：JSON 那一行在 `buf` 里（不含头、不含 `\n`），体另交（不带体 ⇒ `None`）。
    Frame { body: Option<Vec<u8>> },
    /// 这一行超过上限，整帧（连它的体）读完丢了；带上那一行读到的字节数。
    TooLong(u64),
    /// 那一行完好、它的体超过 [`BODY_CAP`]：体读完丢了，那一行在 `buf` 里（不含头、不含 `\n`）；带上体长。
    /// 读的一侧拿那一行找等它的那一问，当场交失败（`InboundClient::body_over`）。
    BodyOver(u64),
    /// 对端关了，没有残帧（体没读满就关了也算到头：半帧不交）。
    Eof,
}

/// 头之后那 n 字节体的结局（异步 · 同步两形同一个）。
#[derive(Debug, PartialEq, Eq)]
pub enum BodyRead {
    Got(Vec<u8>),
    /// 体长过 [`BODY_CAP`]：读完丢了（带体长）。
    Over(u64),
    /// 体没读满对端就关了：到头，半帧不交。
    Cut,
}

/// 头那一段一位一位地看（在读行之前，所以那一行超长被整行丢掉时也知道它后面跟着体、照样跳过体）：
/// `<数字…> ` ⇒ `(Some(体长), [])`；打头的几位数字后面不是空格（或位数过长）⇒ `(None, 吃进来的那几位)`，调用方把它们还给那一行。
fn head_step(c: Option<u8>, digits: &mut Vec<u8>) -> Option<Option<u64>> {
    match c {
        Some(d) if d.is_ascii_digit() && digits.len() < HEAD_DIGITS => {
            digits.push(d);
            None
        }
        Some(b' ') if !digits.is_empty() => Some(
            std::str::from_utf8(digits)
                .ok()
                .and_then(|s| s.parse().ok()),
        ),
        _ => Some(None),
    }
}

/// 读头（异步那一形）：`(体长, 不是头时吃进来的那几位数字)`。
pub async fn read_head<R: AsyncBufRead + Unpin>(
    rd: &mut R,
) -> std::io::Result<(Option<u64>, Vec<u8>)> {
    use tokio::io::AsyncBufReadExt as _;
    let mut digits = Vec::new();
    loop {
        let c = rd.fill_buf().await?.first().copied();
        match head_step(c, &mut digits) {
            None => rd.consume(1),
            Some(Some(n)) => {
                rd.consume(1);
                return Ok((Some(n), Vec::new()));
            }
            Some(None) => return Ok((None, digits)),
        }
    }
}

/// 读头（同步那一形，壳 stdio 载体）：同 [`read_head`]。
pub fn read_head_sync<R: std::io::BufRead>(rd: &mut R) -> std::io::Result<(Option<u64>, Vec<u8>)> {
    let mut digits = Vec::new();
    loop {
        let c = rd.fill_buf()?.first().copied();
        match head_step(c, &mut digits) {
            None => rd.consume(1),
            Some(Some(n)) => {
                rd.consume(1);
                return Ok((Some(n), Vec::new()));
            }
            Some(None) => return Ok((None, digits)),
        }
    }
}

/// 读头之后那 n 字节体（异步那一形）。
pub async fn read_body<R: AsyncRead + Unpin>(rd: &mut R, n: u64) -> std::io::Result<BodyRead> {
    if n > BODY_CAP.bytes {
        let skipped = tokio::io::copy(&mut (&mut *rd).take(n), &mut tokio::io::sink()).await?;
        return Ok(if skipped < n {
            BodyRead::Cut
        } else {
            BodyRead::Over(n)
        });
    }
    let mut body = vec![0u8; n as usize];
    match rd.read_exact(&mut body).await {
        Ok(_) => Ok(BodyRead::Got(body)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(BodyRead::Cut),
        Err(e) => Err(e),
    }
}

/// 读头之后那 n 字节体（同步那一形）：同 [`read_body`]。
pub fn read_body_sync<R: std::io::Read>(rd: &mut R, n: u64) -> std::io::Result<BodyRead> {
    use std::io::Read as _;
    if n > BODY_CAP.bytes {
        let skipped = std::io::copy(&mut (&mut *rd).take(n), &mut std::io::sink())?;
        return Ok(if skipped < n {
            BodyRead::Cut
        } else {
            BodyRead::Over(n)
        });
    }
    let mut body = vec![0u8; n as usize];
    match rd.read_exact(&mut body) {
        Ok(()) => Ok(BodyRead::Got(body)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(BodyRead::Cut),
        Err(e) => Err(e),
    }
}

/// 读一帧：头 · 一行（至多 `cap`）· 它的体（至多 [`BODY_CAP`]）一次读完；那一行超长 ⇒ 它的体也读完丢掉（不当后面的帧读）。
/// 不是 cancellation-safe（同 `read_capped_line`）。
pub async fn read_frame<R>(rd: &mut R, buf: &mut Vec<u8>, cap: Cap) -> std::io::Result<Framed>
where
    R: AsyncBufRead + Unpin,
{
    use comms_inward::line::{read_capped_line, CappedLine};
    let (head, stray) = read_head(rd).await?;
    let read = read_capped_line(rd, buf, cap).await?;
    // 超限原样交上去：丢了之后说出来的是调用方那一臂（`Framed::TooLong`），这里不是处置那一处。
    if let CappedLine::TooLong(over) = read {
        if let Some(n) = head {
            if read_body(rd, n).await? == BodyRead::Cut {
                return Ok(Framed::Eof);
            }
        }
        return Ok(Framed::TooLong(over));
    }
    if matches!(read, CappedLine::Eof) && head.is_some() {
        return Ok(Framed::Eof);
    }
    if matches!(read, CappedLine::Eof) && stray.is_empty() {
        return Ok(Framed::Eof);
    }
    let Some(n) = head else {
        // 不是头：打头那几位数字还给那一行。
        buf.splice(..0, stray);
        return Ok(Framed::Frame { body: None });
    };
    // 体超限原样交上去，那一行留在 `buf`（说出来、找等它的那一问的是调用方那一臂）。
    let body = read_body(rd, n).await?;
    if let BodyRead::Over(over) = body {
        return Ok(Framed::BodyOver(over));
    }
    Ok(match body {
        BodyRead::Got(b) => Framed::Frame { body: Some(b) },
        _ => Framed::Eof,
    })
}

#[cfg(test)]
#[path = "../../../tests/comms/resident-client/line_tests.rs"]
mod tests;
