//! **分块传**在手机这一侧的宿主：循环是 `chunk_core` 那一份（桌面文件窗口同一份），这里只接三根线 ——
//! 问那台（常驻流那一条，每块一个期限）· 本机那一份（Kotlin 交来的文件描述符，这里用完就关）·
//! 往 Kotlin 交的事：进度 `moved {call, done, total}`，结局走一问一答那一种 `reply`（同 [`resident::reply_json`] 那一行，编号同一族）。
//!
//! 上传那一半（[`stage_with`]）只把块送进那台的暂存区、交回 `{key, chunks, bytes, sha256}`：文件屏的上传那一组（`batch.rs`）
//! 照它送、再自己提交（聊天附件那一排送块直接走 `chunk_core::stage`，见 `attach.rs`）。
//! 下载那一半（[`pull_with`]）只由下到本机那一组调（`batch.rs`：本机那一份由它向 Kotlin 要）；
//! 拉进内存那一形（[`read_with`]，文件屏预览一张图）同一个循环，按门给的上限停。

use crate::resident::{self, OnEvent};
use chunk_core::{Ask, Sink, Watch};
use cmd_wire::files::transfer::{Pulled, Staged};
use cmd_wire::files::WirePath;
use cmd_wire::phone::{CallEnd, Moved};
use cmd_wire::Call;
use comms_inward::chan::wire::{pair, Body, OursFault, StreamTx};
use comms_inward::origin::Origin;
use resident_client::client::CallError;
use std::collections::HashMap;
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::Notify;

/// 经这台的常驻流问那台：每一问一个期限；没成 ⇒ 交 Kotlin 的那一行（同一问一答的结局）。
pub struct Over {
    h: i64,
    id: i64,
    within: Duration,
}

/// 经第 `h` 台的常驻流逐块问那台（下到本机那一组也走它）：没成那一行的编号是 `id`。
pub fn over(h: i64, id: i64, within: Duration) -> Over {
    Over { h, id, within }
}

impl Ask for Over {
    type Err = String;
    async fn ask_body<C: Call + Sync>(
        &self,
        req: &C,
        body: Option<Vec<u8>>,
    ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
        let Some(f) = resident::feed(self.h) else {
            return Err(cancelled(self.id));
        };
        let deadline = tokio::time::Instant::now() + self.within;
        let got = match f.client_by(deadline).await {
            Some(c) => c.ask_body(None, req, body, None, deadline).await,
            None => Err(CallError::Disconnected),
        };
        typed::<C>(self.id, f.machine(), got)
    }
    fn misread(&self, cmd: &'static str, why: &str) -> String {
        unreadable(self.id, cmd, why)
    }
}

/// `cmd` 那一问的回包读不懂（`why` 进详情）：交 Kotlin 的那一行。
fn unreadable(id: i64, cmd: &str, why: &str) -> String {
    line(&CallEnd::Unreadable {
        call: id,
        detail: format!("{cmd}: {why}"),
    })
}

/// 照类型问的结局（`InboundClient::ask_body`）⇒ 那条命令的回包（连应答后面跟着的体）；没成 · 形状对不上 ⇒ 交 Kotlin 的那一行。
pub fn typed<C: Call>(
    id: i64,
    machine: &str,
    got: Result<Result<(C::Reply, Option<Vec<u8>>), serde_json::Error>, CallError>,
) -> Result<(C::Reply, Option<Vec<u8>>), String> {
    match got {
        Ok(r) => r.map_err(|e| unreadable(id, C::NAME, &e.to_string())),
        Err(e) => Err(resident::reply_json(id, machine, C::NAME, Err(e))),
    }
}

/// 撤一趟（［停］：Kotlin 那一侧不等了）：在问的那一块当场丢下，之后本机那一份一个字节都不再写。
#[derive(Default)]
pub struct Halt {
    hit: AtomicBool,
    now: Notify,
}

impl Halt {
    pub fn set(&self) {
        self.hit.store(true, Ordering::SeqCst);
        self.now.notify_waiters();
    }

    pub fn is(&self) -> bool {
        self.hit.load(Ordering::SeqCst)
    }

    /// 等到撤了那一下（已经撤了 ⇒ 当场回）。
    pub async fn hit(&self) {
        loop {
            let now = self.now.notified();
            tokio::pin!(now);
            now.as_mut().enable();
            if self.is() {
                return;
            }
            now.await;
        }
    }
}

/// 照撤的一问：撤了 ⇒ 不问、在问的不等、回话到了也不交（那一块不写）。
pub struct Halting<A> {
    pub ask: A,
    pub halt: Arc<Halt>,
    pub id: i64,
}

impl<A: Ask<Err = String>> Ask for Halting<A> {
    type Err = String;
    fn misread(&self, cmd: &'static str, why: &str) -> String {
        self.ask.misread(cmd, why)
    }
    async fn ask_body<C: Call + Sync>(
        &self,
        req: &C,
        body: Option<Vec<u8>>,
    ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
        let now = self.halt.now.notified();
        tokio::pin!(now);
        now.as_mut().enable();
        if self.halt.is() {
            return Err(cancelled(self.id));
        }
        let got = tokio::select! {
            biased;
            got = self.ask.ask_body(req, body) => got,
            () = now => return Err(cancelled(self.id)),
        };
        if self.halt.is() {
            return Err(cancelled(self.id));
        }
        got
    }
}

/// 在走的那几趟，按问答编号（［停］照它撤）。
fn halts() -> &'static Mutex<HashMap<i64, Arc<Halt>>> {
    static H: OnceLock<Mutex<HashMap<i64, Arc<Halt>>>> = OnceLock::new();
    H.get_or_init(Default::default)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 交 Kotlin 的那一行（[`CallEnd`]）。
fn line(v: &CallEnd) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// 撤问答编号 `id` 那一趟；不在走 ⇒ `false`。
pub fn halt(id: i64) -> bool {
    lock(halts()).get(&id).map(|h| h.set()).is_some()
}

/// 不看这台了（流收了）⇒ 下一块不送。那一句照一问一答撤了那一句（[`resident::cut`]；撤了那一句不带那台的名字）。
fn cancelled(id: i64) -> String {
    let (said, detail) = resident::cut(&copy_core::peer_machine(), &CallError::Cancelled);
    line(&CallEnd::Cancelled {
        call: id,
        said,
        detail,
    })
}

/// 本机那一份读 / 写不动：那一句 ＋ 系统原话进详情。
fn local(id: i64, said: String, e: &std::io::Error) -> String {
    line(&CallEnd::Failed {
        call: id,
        code: "io_failed".into(),
        said,
        detail: e.to_string(),
        data: None,
    })
}

/// 撤与进度：流收了 ⇒ 撤；每一块报一次 `moved`。
pub struct Moves {
    pub h: i64,
    pub id: i64,
    pub on_event: OnEvent,
}

impl Watch for Moves {
    fn stopped(&self) -> bool {
        resident::feed(self.h).is_none()
    }
    fn moved(&mut self, done: u64, total: Option<u64>) {
        (self.on_event)(
            self.h,
            "moved",
            serde_json::to_string(&Moved {
                call: self.id,
                done,
                total,
            })
            .unwrap_or_default(),
        );
    }
}

/// 普通文件 ⇒ 多大；管道之类 ⇒ 不知道。
pub(crate) fn size_of(file: &File) -> Option<u64> {
    file.metadata()
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len())
}

/// 上传那一半：`src`（总数不知道 ⇒ `None`）逐块送进那台的暂存区（新键）⇒ `{call, ok, data: {key, chunks, bytes, sha256}}` 或没成那一行。
pub async fn stage_with<A: Ask<Err = String>>(
    ask: &A,
    id: i64,
    key: String,
    (src, total): (impl std::io::Read, Option<u64>),
    name: &str,
    watch: &mut impl Watch,
) -> String {
    let said = || copy_core::copy_text("mobFiles.local.readFailed", &[("name", name)]);
    match chunk_core::stage(
        ask,
        key,
        src,
        total,
        watch,
        || cancelled(id),
        |e| local(id, said(), &e),
    )
    .await
    {
        Ok(s) => line(&CallEnd::Ok {
            call: id,
            data: serde_json::to_value(Staged {
                key: s.key,
                chunks: s.chunks,
                bytes: s.bytes,
                sha256: s.sha256,
            })
            .unwrap_or_default(),
        }),
        Err(line) => line,
    }
}

/// 读回来的一块写进本机那一份。
struct ToFile<'a, W> {
    file: W,
    id: i64,
    shown: &'a str,
}

impl<W: std::io::Write> Sink for ToFile<'_, W> {
    type Err = String;
    async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.file.write_all(&bytes).map_err(|e| {
            local(
                self.id,
                copy_core::copy_text("mobFiles.local.writeFailed", &[("path", self.shown)]),
                &e,
            )
        })
    }
}

/// 下载那一半：`path` 逐块读回写进 `file` ⇒ `{call, ok, data: {bytes}}` 或没成那一行（`shown` 是本机落点，句子里用）。
pub async fn pull_with<A: Ask<Err = String>>(
    ask: &A,
    id: i64,
    path: WirePath,
    file: impl std::io::Write,
    shown: &str,
    watch: &mut impl Watch,
) -> String {
    let mut sink = ToFile { file, id, shown };
    match chunk_core::pull(ask, path, &mut sink, watch, || cancelled(id)).await {
        Ok(n) => line(&CallEnd::Ok {
            call: id,
            data: serde_json::to_value(Pulled { bytes: n }).unwrap_or_default(),
        }),
        Err(line) => line,
    }
}

/// 攒过了门给的上限那一行：码与那一句是 `TooLarge` 带的（本机后端代窗口拉图同一份）。
fn too_large(id: i64, t: chunk_core::TooLarge) -> String {
    line(&CallEnd::Failed {
        call: id,
        code: chunk_core::TooLarge::CODE.into(),
        said: t.said(),
        detail: format!("read {} > cap {}", t.read, t.cap),
        data: None,
    })
}

/// 读回来的一块写进那一条原样字节流（按 Kotlin 给的额度等）；上限由包它的 `chunk_core::Capped` 管。
struct ToStream<'a> {
    tx: &'a StreamTx,
    id: i64,
}

impl Sink for ToStream<'_> {
    type Err = String;
    async fn put(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        // Kotlin 那头不收了 ⇒ 当撤了。
        self.tx
            .send(Body(bytes))
            .await
            .map_err(|_| cancelled(self.id))
    }
}

/// 拉进内存那一半（文件屏预览一张图）：`path` 逐块读回、原样写进 `into`（交给 Kotlin 的那一条流，`stream.rs`），过 `cap` 就停 ⇒
/// 读完那一条流好好关、结局 `{call, ok, data: {bytes, undecodable}}`（`undecodable` 是本机解不开时屏上那一句，同桌面读图那一句）；
/// 没成 ⇒ 那一条流带撤了关、结局是没成那一行。字节只走流，不进结局。
pub async fn read_with<A: Ask<Err = String>>(
    ask: &A,
    id: i64,
    path: WirePath,
    cap: u64,
    watch: &mut impl Watch,
    into: &StreamTx,
) -> String {
    let mut sink = chunk_core::Capped::new(ToStream { tx: into, id }, cap, |t| too_large(id, t));
    match chunk_core::pull(ask, path, &mut sink, watch, || cancelled(id)).await {
        Ok(n) => {
            into.shut(Ok(()));
            line(&CallEnd::Ok {
                call: id,
                data: serde_json::json!({
                    "bytes": n,
                    "undecodable": copy_core::copy_text("rsFilewinPicture.decode.undecodable", &[]),
                }),
            })
        }
        Err(line) => {
            into.shut(Err(OursFault::Cancelled.into()));
            line
        }
    }
}

/// 起一趟拉进内存：读回的字节经编号 `stream` 那一条流交 Kotlin（Kotlin 先占好、登记好那个号；头一回额度是核心这一侧的一段 `stream::ROOM`）；
/// 回问答编号，进度与结局经 `on_event` 交；这台不在 ⇒ 0（那一条流 Kotlin 自己关）。
pub fn read(
    h: i64,
    path: WirePath,
    cap: u64,
    within_ms: u64,
    stream: i64,
    on_event: OnEvent,
) -> i64 {
    if resident::feed(h).is_none() {
        return 0;
    }
    let (mine, theirs) = pair(crate::stream::ROOM);
    crate::stream::attach(
        stream,
        theirs,
        Origin::named(""),
        crate::stream::ROOM as u64,
        crate::stream::to_kotlin(),
    );
    launch(h, within_ms, on_event, move |ask, mut moves| async move {
        read_with(&ask, ask.id, path, cap, &mut moves, &mine.tx).await
    })
}

/// 起一趟：编号与撤的那一口登记上，`run` 在后台跑；跑完 ⇒ 摘掉，结局那一行没撤才交（撤了 Kotlin 那一侧不在等）。
fn launch<F: std::future::Future<Output = String> + Send + 'static>(
    h: i64,
    within_ms: u64,
    on_event: OnEvent,
    run: impl FnOnce(Halting<Over>, Moves) -> F,
) -> i64 {
    let id = resident::next_call();
    let halt = Arc::new(Halt::default());
    lock(halts()).insert(id, halt.clone());
    let within = Duration::from_millis(within_ms.max(1));
    let ask = Halting {
        ask: Over { h, id, within },
        halt: halt.clone(),
        id,
    };
    let job = run(
        ask,
        Moves {
            h,
            id,
            on_event: on_event.clone(),
        },
    );
    let busy = crate::busy::Busy::hold(h, on_event.clone());
    tokio::spawn(async move {
        let line = job.await;
        drop(busy);
        lock(halts()).remove(&id);
        if !halt.is() {
            on_event(h, "reply", line);
        }
    });
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use cmd_wire::files::{FilesStageChunkReply, FilesStageChunkReq, ReadChunkReply, ReadChunkReq};
    use std::sync::Mutex;

    /// 替身那台：收下送来的块；读回从 `file` 里切；`refuse` ⇒ 每一问都回那一句失败（码 `refused`）。
    #[derive(Default)]
    struct Box {
        staged: Mutex<Vec<(u64, Vec<u8>)>>,
        file: Vec<u8>,
        refuse: bool,
    }

    impl Ask for Box {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            unreadable(7, cmd, why)
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            if self.refuse {
                return typed::<C>(
                    7,
                    "box",
                    Err(CallError::Remote(cmd_wire::failed::Failed {
                        code: "refused".into(),
                        said: "那台拒了".into(),
                        detail: "d".into(),
                        data: None,
                    })),
                );
            }
            let v = serde_json::to_value(req).unwrap();
            let (reply, back) = if C::NAME == "files-stage-chunk" {
                let r: FilesStageChunkReq = serde_json::from_value(v).unwrap();
                let block = body.expect("送块那一问带体");
                let n = block.len() as u64;
                self.staged.lock().unwrap().push((r.seq, block));
                (
                    serde_json::to_value(FilesStageChunkReply { bytes: n }).unwrap(),
                    None,
                )
            } else {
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
                (reply, Some(self.file[a..b].to_vec()))
            };
            typed::<C>(
                7,
                "box",
                Ok(serde_json::from_value(reply).map(|r| (r, back))),
            )
        }
    }

    #[derive(Default)]
    struct Seen(Vec<(u64, Option<u64>)>);

    impl Watch for Seen {
        fn stopped(&self) -> bool {
            false
        }
        fn moved(&mut self, done: u64, total: Option<u64>) {
            self.0.push((done, total));
        }
    }

    /// 读到一半就坏的本机那一份。
    struct Broken;

    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        }
    }

    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn run<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn json(line: &str) -> serde_json::Value {
        serde_json::from_str(line).expect("JSON")
    }

    /// 上传那一半：块号连着进同一个键、每块报一次走到哪，结局是 Kotlin 提交要交的那四样（摘要同 chunk-core 那一份算法）。
    #[test]
    fn a_staged_upload_reports_every_chunk_and_hands_back_what_the_commit_needs() {
        let body: Vec<u8> = (0..chunk_core::CHUNK * 2 + 5)
            .map(|i| (i % 251) as u8)
            .collect();
        let there = Box::default();
        let mut seen = Seen::default();
        let key = "a".repeat(32);
        let total = Some(body.len() as u64);
        let line = run(stage_with(
            &there,
            3,
            key.clone(),
            (&body[..], total),
            "up.bin",
            &mut seen,
        ));
        let v = json(&line);
        assert_eq!(
            (v["call"].as_i64(), v["end"].as_str()),
            (Some(3), Some("ok")),
            "{v}"
        );
        assert_eq!(v["data"]["key"], key.as_str());
        assert_eq!(v["data"]["chunks"], 3);
        assert_eq!(v["data"]["bytes"], body.len());
        let mut sha = chunk_core::Stager::new(String::new());
        assert_eq!(v["data"]["sha256"], {
            run(sha.put(&Box::default(), body.clone())).unwrap();
            sha.finish().sha256
        });
        let staged = there.staged.lock().unwrap();
        assert_eq!(
            staged.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert_eq!(
            staged
                .iter()
                .flat_map(|(_, b)| b.clone())
                .collect::<Vec<_>>(),
            body
        );
        assert_eq!(seen.0.last(), Some(&(body.len() as u64, total)));
        assert_eq!(seen.0.len(), 4, "起点一次 ＋ 每块一次");
    }

    /// 没成的三种：那台拒了 ⇒ 与一问一答同一行（码 · 那台那一句）；本机读 / 写不动 ⇒ 手机那一句、系统原话进详情。
    #[test]
    fn failures_land_as_the_reply_line_kotlin_already_reads() {
        let no = Box {
            refuse: true,
            ..Box::default()
        };
        let v = json(&run(stage_with(
            &no,
            4,
            "k".into(),
            (&[1u8][..], Some(1)),
            "up.bin",
            &mut Seen::default(),
        )));
        assert_eq!(
            (v["end"].as_str(), v["code"].as_str(), v["said"].as_str()),
            (Some("failed"), Some("refused"), Some("那台拒了"))
        );

        let v = json(&run(stage_with(
            &Box::default(),
            5,
            "k".into(),
            (Broken, None),
            "up.bin",
            &mut Seen::default(),
        )));
        assert_eq!(v["call"], 5);
        assert_eq!(
            v["said"],
            copy_core::copy_text("mobFiles.local.readFailed", &[("name", "up.bin")])
        );
        assert!(!v["detail"].as_str().unwrap().is_empty());

        let there = Box {
            file: vec![1, 2, 3],
            ..Box::default()
        };
        let v = json(&run(pull_with(
            &there,
            6,
            WirePath(b"/w/f".to_vec()),
            Broken,
            "/sdcard/f",
            &mut Seen::default(),
        )));
        assert_eq!(
            v["said"],
            copy_core::copy_text("mobFiles.local.writeFailed", &[("path", "/sdcard/f")])
        );
    }

    /// 下载那一半：逐块读回写进本机那一份，结局带总字节；走到哪按那台给的总数报。
    #[test]
    fn a_pull_writes_every_chunk_and_says_how_many_bytes() {
        let file: Vec<u8> = (0..chunk_core::CHUNK + 9).map(|i| (i % 13) as u8).collect();
        let there = Box {
            file: file.clone(),
            ..Box::default()
        };
        let mut out = Vec::new();
        let mut seen = Seen::default();
        let v = json(&run(pull_with(
            &there,
            8,
            WirePath(b"/w/f".to_vec()),
            &mut out,
            "/sdcard/f",
            &mut seen,
        )));
        assert_eq!(
            (
                v["call"].as_i64(),
                v["end"].as_str(),
                v["data"]["bytes"].as_u64()
            ),
            (Some(8), Some("ok"), Some(file.len() as u64))
        );
        assert_eq!(out, file);
        assert_eq!(
            seen.0.last(),
            Some(&(file.len() as u64, Some(file.len() as u64)))
        );
    }

    /// 读进来的那一条流里此刻有的：原样字节拼起来 ＋ 结束（没结束 ⇒ `None`）。
    fn drained(
        rx: &mut comms_inward::chan::wire::StreamRx,
    ) -> (
        Vec<u8>,
        Option<Result<(), comms_inward::chan::wire::CallError>>,
    ) {
        use comms_inward::chan::wire::Piece;
        let mut got = Vec::new();
        loop {
            // 只拿此刻已经在管里的：没有 ⇒ 当没结束（不等）。
            let now = run(async {
                tokio::select! {
                    biased;
                    p = rx.recv() => p,
                    () = std::future::ready(()) => None,
                }
            });
            match now {
                Some(Piece::Bytes(b)) => got.extend(b.0),
                Some(Piece::End(r)) => return (got, Some(r)),
                None => return (got, None),
            }
        }
    }

    /// 拉进内存：三块读回原样写进那一条流、读完好好关；结局只带总字节与解不开那一句，不带字节本身；走到哪照报。
    #[test]
    fn a_read_into_memory_hands_back_the_bytes_as_they_are() {
        let file: Vec<u8> = (0..chunk_core::CHUNK * 2 + 17)
            .map(|i| (i % 241) as u8)
            .collect();
        let there = Box {
            file: file.clone(),
            ..Box::default()
        };
        let mut seen = Seen::default();
        let (mine, mut far) = comms_inward::chan::wire::pair(file.len() + 1);
        let v = json(&run(read_with(
            &there,
            9,
            WirePath(b"/w/p.png".to_vec()),
            file.len() as u64,
            &mut seen,
            &mine.tx,
        )));
        assert_eq!(
            (v["call"].as_i64(), v["end"].as_str()),
            (Some(9), Some("ok")),
            "{v}"
        );
        assert_eq!(v["data"]["bytes"].as_u64(), Some(file.len() as u64));
        assert!(v["data"].get("content").is_none(), "字节不进结局：{v}");
        let (back, end) = drained(&mut far.rx);
        assert_eq!(back, file);
        assert_eq!(end, Some(Ok(())), "读完要好好关那一条流");
        assert_eq!(
            v["data"]["undecodable"],
            copy_core::copy_text("rsFilewinPicture.decode.undecodable", &[])
        );
        assert_eq!(seen.0.len(), 3, "每块一次");
    }

    /// 读着读着过了门的上限 ⇒ 不再读下一块，交「过上限」那一句（同桌面文件窗口读图那一句）。
    #[test]
    fn a_read_past_the_cap_stops_and_says_so() {
        let file = vec![7u8; chunk_core::CHUNK * 3];
        let there = Box {
            file,
            ..Box::default()
        };
        let cap = chunk_core::CHUNK as u64 + 1;
        let mut seen = Seen::default();
        let (mine, mut far) = comms_inward::chan::wire::pair(chunk_core::CHUNK * 3);
        let v = json(&run(read_with(
            &there,
            10,
            WirePath(b"/w/big.png".to_vec()),
            cap,
            &mut seen,
            &mine.tx,
        )));
        let (_, end) = drained(&mut far.rx);
        assert!(
            matches!(end, Some(Err(_))),
            "没读成，那一条流不能当好好关了：{end:?}"
        );
        assert_eq!(
            (v["call"].as_i64(), v["end"].as_str()),
            (Some(10), Some("failed"))
        );
        assert_eq!(
            v["said"],
            copy_core::copy_text(
                "rsFilewinPicture.read.grew",
                &[("limit", &copy_core::size_text(cap))]
            )
        );
        assert_eq!(seen.0.len(), 1, "第二块读回就停，不读第三块");
    }

    /// 那台读回第二块时：`Hang` ⇒ 一直不回 · `Late` ⇒ 回话前一刻撤了（撤在回话路上）。
    enum Second {
        Hang,
        Late,
    }

    struct Slow {
        there: Box,
        second: Second,
        halt: Arc<Halt>,
    }

    impl Ask for Slow {
        type Err = String;
        fn misread(&self, cmd: &'static str, why: &str) -> String {
            self.there.misread(cmd, why)
        }
        async fn ask_body<C: Call + Sync>(
            &self,
            req: &C,
            body: Option<Vec<u8>>,
        ) -> Result<(C::Reply, Option<Vec<u8>>), String> {
            let off = serde_json::to_value(req).unwrap()["offset"]
                .as_u64()
                .unwrap();
            if off > 0 {
                match self.second {
                    Second::Hang => std::future::pending::<()>().await,
                    Second::Late => self.halt.set(),
                }
            }
            self.there.ask_body(req, body).await
        }
    }

    /// 🔴 ［停］之后本机那一份一个字节都不再写：在问的那一块当场丢下（那台不回也不等）· 回话撤在路上那一块也不写；结局是撤了那一行。
    #[test]
    fn after_a_stop_no_byte_lands_in_the_local_file() {
        for second in [Second::Hang, Second::Late] {
            let file: Vec<u8> = (0..chunk_core::CHUNK * 3).map(|i| (i % 7) as u8).collect();
            let halt = Arc::new(Halt::default());
            let slow = Slow {
                there: Box {
                    file: file.clone(),
                    ..Box::default()
                },
                second,
                halt: halt.clone(),
            };
            let ask = Halting {
                ask: slow,
                halt: halt.clone(),
                id: 11,
            };
            let mut out = Vec::new();
            let line = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap()
                .block_on(async {
                    let mut seen = Seen::default();
                    let pull = pull_with(
                        &ask,
                        11,
                        WirePath(b"/w/f".to_vec()),
                        &mut out,
                        "/sdcard/f",
                        &mut seen,
                    );
                    // 撤了之后再让几圈：拉的那一趟该在这几圈里收手（计圈数，不按墙钟）。
                    let stop = async {
                        tokio::task::yield_now().await;
                        halt.set();
                        for _ in 0..64 {
                            tokio::task::yield_now().await;
                        }
                    };
                    tokio::select! {
                        biased;
                        line = pull => line,
                        () = stop => panic!("撤了还在等那台"),
                    }
                });
            let line = json(&line);
            assert_eq!(
                (&line["call"], &line["end"]),
                (&serde_json::json!(11), &serde_json::json!("cancelled"))
            );
            assert_eq!(
                line["said"],
                copy_core::copy_text("reason.op.cancelled", &[])
            );
            assert_eq!(out.len(), chunk_core::CHUNK, "撤之前写下的只有第一块");
        }
    }

    /// 🔴 撤一趟按问答编号认：在走的那一趟 ⇒ 撤了；不认得的编号 ⇒ `false`。
    #[test]
    fn a_stop_finds_its_transfer_by_call_id() {
        let h = Arc::new(Halt::default());
        lock(halts()).insert(4242, h.clone());
        assert!(halt(4242));
        assert!(h.is());
        lock(halts()).remove(&4242);
        assert!(!halt(4243));
    }

    /// 形状对不上的回包 ⇒ `unreadable`（不当成功用），详情点名那条命令。
    #[test]
    fn a_reply_of_the_wrong_shape_is_unreadable_not_ok() {
        let e = typed::<FilesStageChunkReq>(
            9,
            "box",
            Ok(serde_json::from_value(serde_json::json!({"nope": 1}))),
        )
        .unwrap_err();
        let v = json(&e);
        assert_eq!(
            (v["call"].as_i64(), v["end"].as_str()),
            (Some(9), Some("unreadable"))
        );
        assert!(v["detail"]
            .as_str()
            .unwrap()
            .starts_with("files-stage-chunk: "));
    }
}
