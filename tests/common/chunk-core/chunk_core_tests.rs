//! 分块传那两半：上传逐块进暂存区（块号连着、整份摘要对、本机读不动 / 撤了各照调用方那一形）；下载逐块读回、读到头为止。
//! 替身那台在内存里（不碰盘、不起后端）。

use super::*;
use cmd_wire::files::{FilesStageChunkReply, ReadChunkReply};
use std::cell::RefCell;

/// 替身答的都是当场就有的结果 ⇒ 不要运行时，空唤醒器推一下就完。
fn run<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match f.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("替身不该挂起"),
    }
}

/// 那台：收下送来的块（块号 · 字节）；读回时从 `file` 里切。`fail_at` ⇒ 第几问回失败。
#[derive(Default)]
struct Box {
    staged: RefCell<Vec<(u64, Vec<u8>)>>,
    file: Vec<u8>,
    asks: RefCell<usize>,
    fail_at: Option<usize>,
    /// 读回的块应答不跟体（两端契约对不上的那一台）。
    bodiless: bool,
}

impl Ask for Box {
    type Err = String;
    fn misread(&self, cmd: &'static str, why: &str) -> String {
        format!("读不懂 {cmd}：{why}")
    }
    async fn ask_body<C: Call + Sync>(
        &self,
        req: &C,
        body: Option<Vec<u8>>,
    ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
        let n = {
            let mut a = self.asks.borrow_mut();
            *a += 1;
            *a
        };
        if self.fail_at == Some(n) {
            return Err(format!("第 {n} 问那台拒了"));
        }
        // 过线那一形：入参写成 JSON、体另走；JSON 里没有内容那一格。
        let v = serde_json::to_value(req).unwrap();
        assert!(v.get("content").is_none(), "内容不进 JSON：{v}");
        let (reply, back) = match C::NAME {
            "files-stage-chunk" => {
                let r: FilesStageChunkReq = serde_json::from_value(v).unwrap();
                let block = body.expect("送块那一问带体");
                let n = block.len() as u64;
                self.staged.borrow_mut().push((r.seq, block));
                (
                    serde_json::to_value(FilesStageChunkReply { bytes: n }).unwrap(),
                    None,
                )
            }
            "files-read-chunk" => {
                assert!(body.is_none(), "读块那一问不带体");
                let r: ReadChunkReq = serde_json::from_value(v).unwrap();
                let a = (r.offset as usize).min(self.file.len());
                let b = (a + r.len as usize).min(self.file.len());
                let reply = serde_json::to_value(ReadChunkReply {
                    path: r.path,
                    offset: r.offset,
                    size: self.file.len() as u64,
                    eof: b == self.file.len(),
                    content: Vec::new(),
                })
                .unwrap();
                assert!(reply.get("content").is_none(), "内容不进 JSON：{reply}");
                let back = (!self.bodiless).then(|| self.file[a..b].to_vec());
                (reply, back)
            }
            other => panic!("替身不认 {other}"),
        };
        Ok((serde_json::from_value(reply).unwrap(), back))
    }
}

#[derive(Default)]
struct Seen {
    moved: Vec<(u64, Option<u64>)>,
    stop_after: Option<usize>,
}

impl Watch for Seen {
    fn stopped(&self) -> bool {
        self.stop_after.is_some_and(|n| self.moved.len() > n)
    }
    fn moved(&mut self, done: u64, total: Option<u64>) {
        self.moved.push((done, total));
    }
}

fn body(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

fn sha(b: &[u8]) -> String {
    to_hex(&sha2::Sha256::digest(b))
}

#[test]
fn an_upload_goes_block_by_block_with_consecutive_numbers_and_the_whole_digest() {
    let data = body(CHUNK * 2 + 123);
    let b = Box::default();
    let mut w = Seen::default();
    let got = run(stage(
        &b,
        "k".repeat(32),
        &data[..],
        Some(data.len() as u64),
        &mut w,
        || "撤了".to_string(),
        |e| e.to_string(),
    ))
    .unwrap();
    let staged = b.staged.borrow();
    assert_eq!(staged.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(
        staged.iter().map(|s| s.1.len()).collect::<Vec<_>>(),
        [CHUNK, CHUNK, 123]
    );
    assert_eq!(
        staged.iter().flat_map(|s| s.1.clone()).collect::<Vec<_>>(),
        data
    );
    assert_eq!(
        got,
        Staged {
            key: "k".repeat(32),
            chunks: 3,
            bytes: data.len() as u64,
            sha256: sha(&data)
        }
    );
    assert_eq!(
        w.moved.last(),
        Some(&(data.len() as u64, Some(data.len() as u64)))
    );
    // 正好整块：不多送一块空的。
    let even = body(CHUNK);
    let b2 = Box::default();
    let got = run(stage(
        &b2,
        "e".repeat(32),
        &even[..],
        None,
        &mut Seen::default(),
        String::new,
        |e| e.to_string(),
    ))
    .unwrap();
    assert_eq!((got.chunks, b2.staged.borrow().len()), (1, 1));
}

#[test]
fn a_failed_block_a_stop_and_a_local_read_error_each_end_it_their_own_way() {
    let data = body(CHUNK * 3);
    let refused = Box {
        fail_at: Some(2),
        ..Default::default()
    };
    let e = run(stage(
        &refused,
        "k".repeat(32),
        &data[..],
        None,
        &mut Seen::default(),
        String::new,
        |e| e.to_string(),
    ))
    .unwrap_err();
    assert_eq!(e, "第 2 问那台拒了");
    assert_eq!(refused.staged.borrow().len(), 1, "那一块没成之后不再送");
    let b = Box::default();
    let mut w = Seen {
        stop_after: Some(1),
        ..Default::default()
    };
    let e = run(stage(
        &b,
        "k".repeat(32),
        &data[..],
        None,
        &mut w,
        || "撤了".to_string(),
        |e| e.to_string(),
    ))
    .unwrap_err();
    assert_eq!((e.as_str(), b.staged.borrow().len()), ("撤了", 1));
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("盘坏了"))
        }
    }
    let e = run(stage(
        &Box::default(),
        "k".repeat(32),
        Broken,
        None,
        &mut Seen::default(),
        String::new,
        |e| format!("本机：{e}"),
    ))
    .unwrap_err();
    assert_eq!(e, "本机：盘坏了");
}

#[test]
fn a_download_reads_block_by_block_until_the_end_and_hands_each_block_over() {
    struct Keep(Vec<u8>);
    impl Sink for Keep {
        type Err = String;
        async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
            self.0.extend(bytes);
            Ok(())
        }
    }
    let data = body(CHUNK + 9);
    let b = Box {
        file: data.clone(),
        ..Default::default()
    };
    let mut keep = Keep(Vec::new());
    let mut w = Seen::default();
    let n = run(pull(
        &b,
        WirePath::from("/f"),
        &mut keep,
        &mut w,
        String::new,
    ))
    .unwrap();
    assert_eq!((n, keep.0), (data.len() as u64, data.clone()));
    assert_eq!(*b.asks.borrow(), 2, "读到 eof 就停");
    assert_eq!(
        w.moved.last(),
        Some(&(data.len() as u64, Some(data.len() as u64)))
    );
    let empty = Box::default();
    let mut keep = Keep(Vec::new());
    assert_eq!(
        run(pull(
            &empty,
            WirePath::from("/f"),
            &mut keep,
            &mut Seen::default(),
            String::new
        ))
        .unwrap(),
        0
    );
}

#[test]
fn a_read_into_memory_stops_at_the_block_that_goes_past_the_cap() {
    let data = body(CHUNK * 3);
    let b = Box {
        file: data.clone(),
        ..Default::default()
    };
    let cap = CHUNK as u64 + 1;
    let e = run(pull_capped(
        &b,
        WirePath::from("/f"),
        cap,
        &mut Seen::default(),
        String::new,
        |t| format!("{} > {}", t.read, t.cap),
    ))
    .unwrap_err();
    assert_eq!(e, format!("{} > {cap}", CHUNK * 2));
    assert_eq!(*b.asks.borrow(), 2, "第二块读回过了上限就停，不读第三块");
    let got = run(pull_capped(
        &b,
        WirePath::from("/f"),
        data.len() as u64,
        &mut Seen::default(),
        String::new,
        |t| format!("{} > {}", t.read, t.cap),
    ))
    .unwrap();
    assert_eq!(got, data, "上限恰好等于整份 ⇒ 整份交回");
}

/// 带上限的那一层包住任一 Sink：过上限的那一块不交给它、交 `TooLarge`、不读下一块；读进内存与包住别的 Sink 结局相同。
#[test]
fn a_capped_sink_stops_at_the_block_past_the_cap_the_same_way_for_any_sink() {
    struct Keep(Vec<u8>);
    impl Sink for Keep {
        type Err = String;
        async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
            self.0.extend(bytes);
            Ok(())
        }
    }
    let data = body(CHUNK * 3);
    let over = |t: TooLarge| format!("{} > {}", t.read, t.cap);
    let cap = CHUNK as u64 + 1;
    let b = Box {
        file: data.clone(),
        ..Default::default()
    };
    let mut sink = Capped::new(Keep(Vec::new()), cap, over);
    let e = run(pull(
        &b,
        WirePath::from("/f"),
        &mut sink,
        &mut Seen::default(),
        String::new,
    ))
    .unwrap_err();
    assert_eq!(e, format!("{} > {cap}", CHUNK * 2));
    assert_eq!(*b.asks.borrow(), 2, "第二块过了上限就停，不读第三块");
    assert_eq!(
        sink.inner.0,
        data[..CHUNK],
        "过上限的那一块不交给包住的 Sink"
    );
    let mem = Box {
        file: data.clone(),
        ..Default::default()
    };
    let e2 = run(pull_capped(
        &mem,
        WirePath::from("/f"),
        cap,
        &mut Seen::default(),
        String::new,
        over,
    ))
    .unwrap_err();
    assert_eq!(e2, e, "读进内存与包住别的 Sink 同一个结局");
    let whole = Box {
        file: data.clone(),
        ..Default::default()
    };
    let mut sink = Capped::new(Keep(Vec::new()), data.len() as u64, over);
    run(pull(
        &whole,
        WirePath::from("/f"),
        &mut sink,
        &mut Seen::default(),
        String::new,
    ))
    .unwrap();
    // 上限恰好等于整份字节：最后一块读完正好碰到上限，照常放行（`>` 写成 `>=` 这里就红）。
    assert_eq!(
        sink.inner.0, data,
        "恰好读到上限 ⇒ 整份交下去，不交 TooLarge"
    );
}

#[test]
fn hex_is_lowercase_and_byte_exact() {
    let b: Vec<u8> = (0u8..=255).collect();
    let want: String = b.iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(to_hex(&b), want);
    assert_eq!(
        key_of([0xab; 16]).len(),
        32,
        "暂存件的键是 32 位小写十六进制"
    );
}

#[test]
fn a_block_reply_without_its_body_is_unreadable_not_the_end() {
    struct Keep(Vec<u8>);
    impl Sink for Keep {
        type Err = String;
        async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
            self.0.extend(bytes);
            Ok(())
        }
    }
    let b = Box {
        file: body(10),
        bodiless: true,
        ..Default::default()
    };
    let mut keep = Keep(Vec::new());
    let got = run(pull(
        &b,
        WirePath::from("/f"),
        &mut keep,
        &mut Seen::default(),
        String::new,
    ));
    assert_eq!(
        got,
        Err("读不懂 files-read-chunk：files-read-chunk reply carries no body".to_string())
    );
    assert!(keep.0.is_empty(), "一个字节都不交");
}

/// 攒过上限那一句由 `TooLarge` 带：码是 `too_large`，那一句是文案表那一条、上限照 `size_text` 写（本机后端代窗口拉图与手机核心拉进内存同一句）。
#[test]
fn too_large_carries_its_code_and_says_the_cap() {
    let t = TooLarge { read: 9, cap: 2048 };
    assert_eq!(TooLarge::CODE, "too_large");
    assert_eq!(
        t.said(),
        copy_core::copy_text(
            "rsFilewinPicture.read.grew",
            &[("limit", &copy_core::size_text(2048))]
        )
    );
}

// ═══ 窗口：同时至多 `WINDOW` 块在途，按块号依次收 ═══════════════════════════════════════

/// 那台：每一问都挂着，等判据放它（`free` 里有它的号：送块 ＝ 块号，读块 ＝ 偏移）才答；记下同时在途最多几个。
/// `fail` 里的号答失败；`short` 那个偏移上的读块只答半块（不是读到头）。
#[derive(Default)]
struct Gate {
    file: Vec<u8>,
    free: RefCell<std::collections::BTreeSet<u64>>,
    fail: std::collections::BTreeSet<u64>,
    short: Option<u64>,
    live: RefCell<usize>,
    most: RefCell<usize>,
    asked: RefCell<Vec<u64>>,
    staged: RefCell<Vec<(u64, Vec<u8>)>>,
}

impl Gate {
    /// 问过、还没放的那几个号里最大的一个（乱序放：后发的先答）。
    fn last_held(&self) -> Option<u64> {
        let free = self.free.borrow();
        self.asked
            .borrow()
            .iter()
            .copied()
            .filter(|n| !free.contains(n))
            .max()
    }
}

impl Ask for Gate {
    type Err = String;
    fn misread(&self, cmd: &'static str, why: &str) -> String {
        format!("读不懂 {cmd}：{why}")
    }
    async fn ask_body<C: Call + Sync>(
        &self,
        req: &C,
        body: Option<Vec<u8>>,
    ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
        let v = serde_json::to_value(req).unwrap();
        let id = v["seq"].as_u64().or(v["offset"].as_u64()).unwrap();
        self.asked.borrow_mut().push(id);
        *self.live.borrow_mut() += 1;
        let live = *self.live.borrow();
        let most = (*self.most.borrow()).max(live);
        *self.most.borrow_mut() = most;
        std::future::poll_fn(|_| {
            if self.free.borrow().contains(&id) {
                std::task::Poll::Ready(())
            } else {
                std::task::Poll::Pending
            }
        })
        .await;
        *self.live.borrow_mut() -= 1;
        if self.fail.contains(&id) {
            return Err(format!("{id} 拒了"));
        }
        let (reply, back) = match C::NAME {
            "files-stage-chunk" => {
                let block = body.expect("送块那一问带体");
                let n = block.len() as u64;
                self.staged.borrow_mut().push((id, block));
                (
                    serde_json::to_value(FilesStageChunkReply { bytes: n }).unwrap(),
                    None,
                )
            }
            _ => {
                let r: ReadChunkReq = serde_json::from_value(v).unwrap();
                let a = (r.offset as usize).min(self.file.len());
                let mut b = (a + r.len as usize).min(self.file.len());
                if self.short == Some(r.offset) {
                    b = a + (b - a) / 2;
                }
                let reply = serde_json::to_value(ReadChunkReply {
                    path: r.path,
                    offset: r.offset,
                    size: self.file.len() as u64,
                    eof: b == self.file.len(),
                    content: Vec::new(),
                })
                .unwrap();
                (reply, Some(self.file[a..b].to_vec()))
            }
        };
        Ok((serde_json::from_value(reply).unwrap(), back))
    }
}

/// 推着 `f` 走：挂起了 ⇒ 照 `next` 放一问（`next` 回 `false` ⇒ 不放了，当场交「还挂着」）。
fn drive<F: Future>(f: F, mut next: impl FnMut() -> bool) -> Option<F::Output> {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return Some(v);
        }
        if !next() {
            return None;
        }
    }
}

/// 每回放在途里号最大的那一个（后发的先答）。
fn backwards(g: &Gate) -> impl FnMut() -> bool + '_ {
    move || match g.last_held() {
        Some(n) => g.free.borrow_mut().insert(n),
        None => false,
    }
}

struct Keep(Vec<u8>);
impl Sink for Keep {
    type Err = String;
    async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.0.extend(bytes);
        Ok(())
    }
}

/// 撤的旗由判据举（举起之前一路不撤）。
struct Flag<'a>(&'a std::cell::Cell<bool>);
impl Watch for Flag<'_> {
    fn stopped(&self) -> bool {
        self.0.get()
    }
    fn moved(&mut self, _: u64, _: Option<u64>) {}
}

#[test]
fn an_upload_keeps_a_window_of_blocks_in_flight_and_the_digest_is_of_the_whole() {
    let data = body(CHUNK * 9 + 77);
    let g = Gate::default();
    let got = drive(
        stage(
            &g,
            "k".repeat(32),
            &data[..],
            None,
            &mut Seen::default(),
            String::new,
            |e| e.to_string(),
        ),
        backwards(&g),
    )
    .expect("放完了还挂着")
    .unwrap();
    assert_eq!(*g.most.borrow(), WINDOW, "在途的该升到 WINDOW 个、不多于它");
    let mut staged = g.staged.borrow().clone();
    staged.sort_by_key(|s| s.0);
    assert_eq!(
        staged.iter().map(|s| s.0).collect::<Vec<_>>(),
        (0..10).collect::<Vec<_>>()
    );
    assert_eq!(
        staged.into_iter().flat_map(|s| s.1).collect::<Vec<_>>(),
        data
    );
    assert_eq!((got.chunks, got.sha256), (10, sha(&data)));
}

#[test]
fn a_download_keeps_a_window_and_hands_blocks_over_in_order() {
    let data = body(CHUNK * 9 + 5);
    let g = Gate {
        file: data.clone(),
        ..Default::default()
    };
    let mut keep = Keep(Vec::new());
    let n = drive(
        pull(
            &g,
            WirePath::from("/f"),
            &mut keep,
            &mut Seen::default(),
            String::new,
        ),
        backwards(&g),
    )
    .expect("放完了还挂着")
    .unwrap();
    assert_eq!(*g.most.borrow(), WINDOW, "在途的该升到 WINDOW 个、不多于它");
    assert_eq!((n, keep.0), (data.len() as u64, data));
}

#[test]
fn a_short_block_reply_reads_on_from_where_it_really_ended() {
    let data = body(CHUNK * 6);
    let g = Gate {
        file: data.clone(),
        short: Some(CHUNK as u64),
        ..Default::default()
    };
    let mut keep = Keep(Vec::new());
    let n = drive(
        pull(
            &g,
            WirePath::from("/f"),
            &mut keep,
            &mut Seen::default(),
            String::new,
        ),
        backwards(&g),
    )
    .expect("放完了还挂着")
    .unwrap();
    assert_eq!((n, keep.0), (data.len() as u64, data), "答短那一块之后有洞");
}

#[test]
fn of_two_failed_blocks_the_earlier_one_is_handed_back_even_if_the_later_answered_first() {
    let data = body(CHUNK * 8);
    let g = Gate {
        fail: [1, 2].into(),
        ..Default::default()
    };
    let e = drive(
        stage(
            &g,
            "k".repeat(32),
            &data[..],
            None,
            &mut Seen::default(),
            String::new,
            |e| e.to_string(),
        ),
        backwards(&g),
    )
    .expect("放完了还挂着")
    .unwrap_err();
    assert_eq!(e, "1 拒了");
    assert_eq!(*g.asked.borrow(), [0, 1, 2, 3], "出错之后不再发新的");
}

/// 已知有一块答错了（排头还没回）⇒ 窗口空出来也不再发新的。
#[test]
fn a_known_failure_behind_the_head_sends_nothing_new() {
    let data = body(CHUNK * 8);
    let g = Gate {
        fail: [2].into(),
        ..Default::default()
    };
    let mut order = vec![3u64, 2, 0, 1].into_iter();
    let e = drive(
        stage(
            &g,
            "k".repeat(32),
            &data[..],
            None,
            &mut Seen::default(),
            String::new,
            |e| e.to_string(),
        ),
        || match order.next() {
            Some(n) => g.free.borrow_mut().insert(n),
            None => false,
        },
    )
    .expect("放完了还挂着")
    .unwrap_err();
    assert_eq!(e, "2 拒了");
    assert_eq!(*g.asked.borrow(), [0, 1, 2, 3], "已知要失败了还发新的");
}

/// 本机读不动时前面还有块在途：按块号先收在途的，那台说了错就交那台的错（块号更早），在途的都成了才交本机的错。
#[test]
fn a_local_read_error_waits_for_earlier_blocks_in_flight() {
    struct Breaks(usize);
    impl std::io::Read for Breaks {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(std::io::Error::other("盘坏了"));
            }
            let n = buf.len().min(self.0);
            buf[..n].fill(7);
            self.0 -= n;
            Ok(n)
        }
    }
    for (fail, want) in [(vec![0u64], "0 拒了"), (vec![], "本机：盘坏了")] {
        let g = Gate {
            fail: fail.into_iter().collect(),
            ..Default::default()
        };
        let e = drive(
            stage(
                &g,
                "k".repeat(32),
                Breaks(CHUNK * 2),
                None,
                &mut Seen::default(),
                String::new,
                |e| format!("本机：{e}"),
            ),
            backwards(&g),
        )
        .expect("放完了还挂着")
        .unwrap_err();
        assert_eq!(e, want);
        assert_eq!(*g.asked.borrow(), [0, 1], "本机读不动之后还发了");
    }
}

/// 上传撤了 ⇒ 不再发新的（在途的丢掉）。
#[test]
fn a_stopped_upload_sends_nothing_new() {
    let data = body(CHUNK * 8);
    let g = Gate::default();
    let stop = std::cell::Cell::new(false);
    let e = drive(
        stage(
            &g,
            "k".repeat(32),
            &data[..],
            None,
            &mut Flag(&stop),
            || "撤了".to_string(),
            |e| e.to_string(),
        ),
        || {
            if stop.get() {
                return false;
            }
            stop.set(true);
            g.free.borrow_mut().insert(0);
            true
        },
    )
    .expect("撤了还挂着");
    assert_eq!(e.unwrap_err(), "撤了");
    assert_eq!(g.asked.borrow().len(), WINDOW, "撤了之后又发了新的");
}

#[test]
fn a_stop_sends_nothing_new_and_hands_no_in_flight_answer_over() {
    let data = body(CHUNK * 8);
    let g = Gate {
        file: data.clone(),
        ..Default::default()
    };
    let stop = std::cell::Cell::new(false);
    let mut keep = Keep(Vec::new());
    let mut first = true;
    let got = drive(
        pull(
            &g,
            WirePath::from("/f"),
            &mut keep,
            &mut Flag(&stop),
            || "撤了".to_string(),
        ),
        || {
            if first {
                // 头一问放了，后面那几块就都发出去挂着。
                first = false;
                g.free.borrow_mut().insert(0);
                return true;
            }
            if !stop.get() {
                stop.set(true);
                // 撤了之后在途的都答回来。
                let all: Vec<u64> = g.asked.borrow().clone();
                g.free.borrow_mut().extend(all);
                return true;
            }
            false
        },
    )
    .expect("撤了还挂着");
    assert_eq!(got.unwrap_err(), "撤了");
    assert_eq!(keep.0, data[..CHUNK], "撤了之后在途的答交给了 Sink");
    assert_eq!(g.asked.borrow().len(), 1 + WINDOW, "撤了之后又发了新的问");
}
