//! 常驻流 deflate 的读半边：一帧的压缩字节整段到了、之后那台不再来字节 ⇒ 这一帧当场整行读得出，不等下一批。
use super::*;
use comms_inward::line::{read_capped_line, CappedLine};
use std::future::Future;

/// 只给这几段字节、之后永远 `Pending`（不唤醒）的读者：那台静下来时的 socket。
struct ThenSilent {
    chunks: std::collections::VecDeque<Vec<u8>>,
}

impl AsyncRead for ThenSilent {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let Some(c) = self.chunks.front_mut() else {
            return Poll::Pending;
        };
        let n = c.len().min(out.remaining());
        out.put_slice(&c[..n]);
        c.drain(..n);
        if c.is_empty() {
            self.chunks.pop_front();
        }
        Poll::Ready(Ok(()))
    }
}

/// 同那台写半边：raw deflate 级别 6，一帧一次 sync flush。
fn deflate_frames(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut z = flate2::Compress::new(flate2::Compression::new(6), false);
    let mut out = Vec::new();
    for f in frames {
        let mut at = 0;
        loop {
            out.reserve(f.len() + 1024);
            let was = z.total_in();
            z.compress_vec(&f[at..], &mut out, flate2::FlushCompress::Sync)
                .unwrap();
            at += (z.total_in() - was) as usize;
            if at == f.len() && out.capacity() > out.len() {
                break;
            }
        }
    }
    out
}

/// 一行 JSON：字符串里是 `body`，末尾一个 `\n`。
fn frame(body: &[u8]) -> Vec<u8> {
    let mut f = br#"{"kind":"line","text":""#.to_vec();
    f.extend_from_slice(body);
    f.extend_from_slice(b"\"}\n");
    f
}

/// 伪随机的小写字母（不依赖随机库，夹具每次一样）。
fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            b'a' + ((s >> 33) % 26) as u8
        })
        .collect()
}

fn every_frame_comes_out_before_the_silence(frames: Vec<Vec<u8>>, piece: usize) {
    let bytes = deflate_frames(&frames);
    let chunks = bytes.chunks(piece).map(|c| c.to_vec()).collect();
    let r = BufReader::new(ThenSilent { chunks });
    let mut rd = Downstream::new(r, true);
    let mut buf = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        // 字节全在内存里、读者之后永远不唤醒：读这一行必须一次 poll 就完，`Pending` 就是在等那台根本不会再来的字节。
        let polled = {
            let read = std::pin::pin!(read_capped_line(&mut rd, &mut buf, BACKEND_FRAME_LINE_CAP));
            read.poll(&mut Context::from_waker(std::task::Waker::noop()))
        };
        let Poll::Ready(got) = polled else {
            panic!(
                "第 {i} 帧（{} 字节）的压缩字节全到了却没交出来（每段 {piece} 字节）",
                f.len()
            )
        };
        assert!(matches!(got.unwrap(), CappedLine::Line));
        assert_eq!(buf, f[..f.len() - 1], "第 {i} 帧内容");
    }
}

#[test]
fn the_last_frame_comes_out_once_its_bytes_are_in_even_if_the_wire_goes_quiet() {
    // 重复多的一行：几字节的回指拷贝就解出一大段 ⇒ 解压器把输入吃干净、输出还压在手里。
    let repetitive = frame(&b"ab".repeat(100 * 1024));
    // 一段随机、后面整段重复它：长回指跨过外层 8 KB 的读缓冲。
    let mut echo = noise(16 * 1024, 7);
    echo.extend_from_within(..);
    echo.extend_from_within(..);
    let echoed = frame(&echo);
    let random = frame(&noise(200 * 1024, 11));
    for piece in [usize::MAX, 4096, 1] {
        every_frame_comes_out_before_the_silence(vec![repetitive.clone()], piece);
        every_frame_comes_out_before_the_silence(vec![echoed.clone()], piece);
        every_frame_comes_out_before_the_silence(vec![random.clone()], piece);
        every_frame_comes_out_before_the_silence(
            vec![
                frame(b"short"),
                repetitive.clone(),
                echoed.clone(),
                frame(b"tail"),
            ],
            piece,
        );
    }
}

// ── 带体的帧：`<n> <JSON>\n` 后面紧跟 n 字节原样体 ──────────────────────────────

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

/// 一串字节里逐帧读，读到 `Eof` 为止：每帧交 (JSON 那一行, 体) 或超限那一格。
fn read_all(bytes: &[u8]) -> Vec<Result<(Vec<u8>, Option<Vec<u8>>), u64>> {
    rt().block_on(async {
        let mut rd = BufReader::with_capacity(7, bytes);
        let mut buf = Vec::new();
        let mut out = Vec::new();
        loop {
            match read_frame(&mut rd, &mut buf, BACKEND_FRAME_LINE_CAP)
                .await
                .unwrap()
            {
                Framed::Frame { body } => out.push(Ok((buf.clone(), body))),
                Framed::TooLong(n) => out.push(Err(n)),
                Framed::BodyOver(n) => panic!("体超限另判（{n}）"),
                Framed::Eof => return out,
            }
        }
    })
}

#[test]
fn a_frame_with_a_body_comes_back_byte_for_byte() {
    let body: Vec<u8> = (0..=255u8)
        .chain(b"\n\n{\"kind\":\"x\"}\n".iter().copied())
        .collect();
    let mut wire = frame_bytes(r#"{"kind":"reply","id":"a"}"#, Some(&body));
    wire.extend(frame_bytes(r#"{"kind":"reply","id":"b"}"#, Some(&[])));
    wire.extend(frame_bytes(r#"{"kind":"line","id":"c"}"#, None));
    let head = b"271 {\"kind\":\"reply\",\"id\":\"a\"}\n";
    assert_eq!(body.len(), 271);
    assert_eq!(
        &wire[..head.len()],
        head,
        "带体的一行：十进制体长 · 一个空格 · JSON · 换行"
    );
    assert_eq!(&wire[head.len()..head.len() + body.len()], &body[..]);
    assert_eq!(
        read_all(&wire),
        vec![
            Ok((br#"{"kind":"reply","id":"a"}"#.to_vec(), Some(body))),
            Ok((br#"{"kind":"reply","id":"b"}"#.to_vec(), Some(vec![]))),
            Ok((br#"{"kind":"line","id":"c"}"#.to_vec(), None)),
        ]
    );
}

/// 体超限、那一行完好：体读完丢掉，交「体超限」，那一行留在 `buf` 里（应答的 id 在里面，等它的那一问好当场失败）；下一帧照读。
#[test]
fn a_body_over_the_cap_is_read_through_its_line_kept_and_the_next_frame_still_reads() {
    let over = BODY_CAP.bytes + 1;
    let mut wire = format!("{over} {{\"kind\":\"reply\",\"id\":\"a\"}}\n").into_bytes();
    wire.resize(wire.len() + over as usize, b'z');
    wire.extend(frame_bytes(r#"{"kind":"line"}"#, None));
    let (first, line, second, next) = rt().block_on(async {
        let mut rd = BufReader::with_capacity(7, &wire[..]);
        let mut buf = Vec::new();
        let first = read_frame(&mut rd, &mut buf, BACKEND_FRAME_LINE_CAP)
            .await
            .unwrap();
        let line = buf.clone();
        let second = read_frame(&mut rd, &mut buf, BACKEND_FRAME_LINE_CAP)
            .await
            .unwrap();
        (first, line, second, buf)
    });
    assert_eq!(first, Framed::BodyOver(over));
    assert_eq!(line, br#"{"kind":"reply","id":"a"}"#.to_vec());
    assert_eq!(second, Framed::Frame { body: None });
    assert_eq!(next, br#"{"kind":"line"}"#.to_vec());
}

#[test]
fn a_bad_head_is_just_an_unreadable_line() {
    // 数字后面不是空格 · 数字过长：不当带体，整行原样交出去（解 JSON 那一步认不出它）。
    let long = "9".repeat(30);
    let wire = format!("12x{{}}\n{long} {{}}\n");
    assert_eq!(
        read_all(wire.as_bytes()),
        vec![
            Ok((b"12x{}".to_vec(), None)),
            Ok((format!("{long} {{}}").into_bytes(), None)),
        ]
    );
}

#[test]
fn a_body_cut_short_by_the_peer_is_the_end() {
    let mut wire = frame_bytes(r#"{"kind":"reply"}"#, Some(b"0123456789"));
    wire.truncate(wire.len() - 3);
    assert_eq!(read_all(&wire), vec![]);
}

#[test]
fn the_sync_head_reader_splits_length_and_json() {
    assert_eq!(body_head(b"5 {\"a\":1}"), Some((5, 2)));
    assert_eq!(body_head(b"0 {}"), Some((0, 2)));
    assert_eq!(body_head(b"{\"a\":1}"), None);
    assert_eq!(body_head(b"5{}"), None);
    assert_eq!(body_head(b" 5 {}"), None);
}

/// 一行超长、行首带着体长头：那一帧连体一起丢（体不会被当成后面的帧读），下一帧照读。
#[test]
fn an_overlong_line_with_a_body_head_drops_its_body_too() {
    let cap = Cap {
        bytes: 16,
        over: Over::DropAndReport,
    };
    let body = b"{\"kind\":\"line\",\"id\":\"smuggled\"}\n".to_vec();
    let mut wire = frame_bytes(
        &format!("{{\"kind\":\"reply\",\"pad\":\"{}\"}}", "x".repeat(40)),
        Some(&body),
    );
    wire.extend(frame_bytes(r#"{"k":1}"#, None));
    let got = rt().block_on(async {
        let mut rd = BufReader::with_capacity(3, &wire[..]);
        let mut buf = Vec::new();
        let mut out = Vec::new();
        loop {
            match read_frame(&mut rd, &mut buf, cap).await.unwrap() {
                Framed::Frame { body } => out.push(Ok((buf.clone(), body))),
                Framed::TooLong(n) => out.push(Err(n)),
                Framed::BodyOver(n) => panic!("那一行超长，不是体超限（{n}）"),
                Framed::Eof => return out,
            }
        }
    });
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0].is_err(), "{got:?}");
    assert_eq!(got[1], Ok((br#"{"k":1}"#.to_vec(), None)));
}

/// 同步那一形（壳 stdio 载体）同一个结局：读头 · 读行 · 读体，超长那一帧连体丢。
#[test]
fn the_sync_twin_drops_an_overlong_bodied_frame_whole() {
    use std::io::BufRead as _;
    let body = b"\n\n12 {}\n".to_vec();
    let mut wire = frame_bytes(&format!("{{\"pad\":\"{}\"}}", "x".repeat(40)), Some(&body));
    wire.extend(frame_bytes(r#"{"k":1}"#, None));
    let mut rd = std::io::BufReader::with_capacity(3, &wire[..]);
    let (head, stray) = read_head_sync(&mut rd).unwrap();
    assert_eq!((head, stray), (Some(body.len() as u64), vec![]));
    let mut line = Vec::new();
    rd.read_until(b'\n', &mut line).unwrap();
    assert!(
        matches!(read_body_sync(&mut rd, head.unwrap()).unwrap(), BodyRead::Got(b) if b == body)
    );
    let (head, stray) = read_head_sync(&mut rd).unwrap();
    assert_eq!((head, stray), (None, vec![]));
}

/// 协议总述（`src/doc/IPC-PROTOCOL.md` 的「线约束」那一行）写着帧的两形，带体那一形的头与 [`frame_bytes`] 拼出来的同形：
/// 拿它现拼一帧带体的（`<n> <JSON>\n<体>`），把体长 · JSON 换回占位，那一行里要原样写着这一截。
#[test]
fn the_protocol_doc_names_both_frame_forms() {
    let doc =
        std::fs::read_to_string(guard_core::addr::repo_root().join("src/doc/IPC-PROTOCOL.md"))
            .expect("读协议总述");
    let rule = doc
        .lines()
        .find(|l| l.starts_with("**线约束**"))
        .expect("协议总述里有「线约束」那一行");
    let body = b"xy";
    let wire = frame_bytes("{}", Some(body));
    let head = String::from_utf8(wire[..wire.len() - body.len()].to_vec()).unwrap();
    let shape = head
        .replacen(&body.len().to_string(), "<n>", 1)
        .replacen("{}", "<JSON>", 1)
        .replace('\n', "\\n");
    assert_eq!(shape, "<n> <JSON>\\n", "帧语法变了：{head:?}");
    for form in ["`<JSON>\\n`".to_string(), format!("`{shape}`")] {
        guard_core::find_pinned(rule, &form).unwrap_or_else(|e| {
            panic!("「线约束」那一行没写全两形（`<JSON>\\n` · `{shape}` 后面跟 n 字节体），缺 {form}：{e}\n{rule}")
        });
    }
}
