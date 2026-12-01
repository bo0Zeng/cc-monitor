//! 一组搬到另一台（上传 · 下载 · 复制到另一台）在窗口这一侧的判据：通道上恰好一条寻址本机的 `files-batch-run`（入参是一条
//! `transfer-copy`：两头 · 搬哪几项 · 落到哪；带窗口铸的票）＋ 一条 `files-batch/<那张票>` 订阅；「进度」那一行的标题 · 剩多久照帧，
//! 结局照回包 `BatchRun`。
//!
//! 对端是合成的本机后端（[`OneLine`]，挂在真回环通道口上），记下每一步寻址的那台 · 那一步 · 载荷；它写的字全带「合成·」，
//! 判据认得出窗口摆的是它给的、不是自己拼的。

use cmd_wire::files::batch::{
    AskRow, BatchAsk, BatchDress, BatchEnd, BatchJob, BatchOutcome, BatchReply, BatchRun,
    ClashChoice, Decide, ItemState,
};

/// 交一组那一条。
pub(crate) const CMD_RUN: &str = <cmd_wire::files::batch::FilesBatchRunReq as cmd_wire::Call>::NAME;
/// 同名的答那一条。
pub(crate) const CMD_ANSWER: &str =
    <cmd_wire::files::batch::FilesBatchAnswerReq as cmd_wire::Call>::NAME;

/// 合成本机后端那一组的标题（帧里 `dress.title`）。
pub(crate) const SAID_TITLE: &str = "合成·一组的标题";
/// 合成本机后端那一组结局那一句。
pub(crate) const SAID_DONE: &str = "合成·搬完了";
/// 合成本机后端那一问的标题。
pub(crate) const SAID_ASK: &str = "合成·有同名";

/// 合成本机后端那一问（一项 `a.bin`：覆盖 · 跳过 · 都留）。
pub(crate) fn said_ask() -> BatchAsk {
    let choice = |decide, label: &str| ClashChoice {
        decide,
        label: format!("合成·{label}"),
        pick: format!("合成·选{label}"),
    };
    let choices = vec![
        choice(Decide::Overwrite, "盖过去"),
        choice(Decide::Skip, "略过"),
        choice(Decide::KeepBoth, "两边都要"),
    ];
    BatchAsk {
        title: SAID_ASK.into(),
        count: "合成·同名 1 项".into(),
        rows: vec![AskRow {
            key: "0".into(),
            name: "a.bin".into(),
            dir: false,
            meta: "合成·这边新那边旧".into(),
            choices: choices.clone(),
        }],
        whole: choices,
        act: "合成·照选的做".into(),
    }
}

/// 合成本机后端：记下每一步寻址的那台 · 那一步（`call` 的名字 / `subscribe`）· 载荷。
/// `files-batch-run` 等进度订上了才答（`clash` ⇒ 先推一格带同名那一问的帧、等 `files-batch-answer` 来了再答），
/// 回一份结局（每一项都成；答的是取消 ⇒ `dropped`）；订阅先推一格带剩多久与标题的快照，之后照推来的推。
pub(crate) struct OneLine {
    pub(crate) log: Log,
    /// 给了 ⇒ `files-batch-run` 等它放行再回（看「在跑」那一格用；一直不放 ⇒ 一直在跑）。
    pub(crate) hold: Option<std::sync::Arc<tokio::sync::Notify>>,
    /// 先问同名（[`said_ask`]）。
    pub(crate) clash: bool,
    /// 通道上订上了 `files-batch/<票>` 没有：`files-batch-run` 等它订上了才答 —— 窗口那一组一答完就撤订进度的任务，
    /// 当场答的话机器忙时订阅还没到这里那一组就答完了，判据就等一条永远不来的 `subscribe`。
    pub(crate) watched: tokio::sync::watch::Sender<bool>,
    /// 推给订阅那一侧的帧（最近那一格）。
    pub(crate) frames: tokio::sync::watch::Sender<Option<serde_json::Value>>,
    /// 交来的答（`files-batch-answer` 的入参）。
    pub(crate) answered: tokio::sync::watch::Sender<Option<serde_json::Value>>,
    /// 交来的答一律不收下（回 `taken: false`、不往下走）。
    pub(crate) untaken: bool,
}

impl OneLine {
    pub(crate) fn new(
        hold: Option<std::sync::Arc<tokio::sync::Notify>>,
        clash: bool,
    ) -> (Self, Log) {
        let log = Log::default();
        (
            OneLine {
                log: log.clone(),
                hold,
                clash,
                watched: tokio::sync::watch::channel(false).0,
                frames: tokio::sync::watch::channel(None).0,
                answered: tokio::sync::watch::channel(None).0,
                untaken: false,
            },
            log,
        )
    }
}

/// 一格帧（合成本机后端写的字）。
fn frame_of(ticket: &str, ask: Option<BatchAsk>) -> serde_json::Value {
    serde_json::to_value(cmd_wire::frame::FilesBatch {
        ticket: ticket.into(),
        done: 0,
        total: 2,
        current: None,
        bytes_done: Some(1024),
        bytes_total: Some(4096),
        left_text: Some("合成·约 3 秒".into()),
        dress: Some(BatchDress {
            title: SAID_TITLE.into(),
            cut: None,
            ask,
        }),
    })
    .unwrap_or_default()
}

/// 那一组的结局（合成本机后端写的字）：`n` 项都成；答的是取消 ⇒ `dropped`。
fn run_of(n: usize, answer: Option<&serde_json::Value>) -> BatchRun {
    let dropped = answer.is_some_and(|a| a.get("answer").is_none() && a.get("picks").is_none());
    BatchRun {
        end: if dropped {
            BatchEnd::Dropped
        } else {
            BatchEnd::Done {
                reply: BatchReply {
                    outcomes: (0..n)
                        .map(|k| BatchOutcome::bare(k.to_string(), ItemState::Done))
                        .collect(),
                    said: "那台的原话".into(),
                },
            }
        },
        title: SAID_TITLE.into(),
        said: if dropped {
            String::new()
        } else {
            SAID_DONE.into()
        },
        lines: Vec::new(),
        copy: None,
        retry: None,
        undo: Vec::new(),
    }
}

impl comms_inward::chan::router::Backends for OneLine {
    fn call(
        &self,
        origin: comms_inward::chan::wire::Origin,
        op: comms_inward::chan::wire::Op,
        payload: comms_inward::chan::wire::Body,
        _view: Option<serde_json::Value>,
        _left: std::time::Duration,
        _cancel: comms_inward::chan::wire::CancelToken,
    ) -> futures::future::BoxFuture<
        'static,
        Result<comms_inward::chan::wire::Body, comms_inward::chan::wire::CallError>,
    > {
        let args: serde_json::Value = serde_json::from_slice(&payload.0).unwrap_or_default();
        self.log
            .lock()
            .unwrap()
            .push((origin.to_string(), op.0.clone(), args.clone()));
        let ok = |v: serde_json::Value| {
            Ok(comms_inward::chan::wire::Body(
                serde_json::to_vec(&v).unwrap_or_default(),
            ))
        };
        match op.0.as_str() {
            CMD_RUN => {
                let ticket = args["ticket"].as_str().unwrap_or_default().to_string();
                let n = args["job"]["order"]["args"]["items"]
                    .as_array()
                    .map_or(0, Vec::len);
                let mut seen = self.watched.subscribe();
                let (clash, frames, hold) = (self.clash, self.frames.clone(), self.hold.clone());
                let mut answered = self.answered.subscribe();
                Box::pin(async move {
                    // 发的那一方没了（判据收场）才会报错：那时答不答都一样。
                    let _ = seen.wait_for(|on| *on).await;
                    let mut answer = None;
                    if clash {
                        frames.send_replace(Some(frame_of(&ticket, Some(said_ask()))));
                        answer = answered
                            .wait_for(|a| a.is_some())
                            .await
                            .ok()
                            .and_then(|a| a.clone());
                        frames.send_replace(Some(frame_of(&ticket, None)));
                    }
                    if let Some(gate) = hold {
                        gate.notified().await;
                    }
                    ok(serde_json::to_value(run_of(n, answer.as_ref())).unwrap_or_default())
                })
            }
            CMD_ANSWER if self.untaken => {
                Box::pin(async move { ok(serde_json::json!({ "taken": false })) })
            }
            CMD_ANSWER => {
                self.answered.send_replace(Some(args));
                Box::pin(async move { ok(serde_json::json!({ "taken": true })) })
            }
            "files-home" => Box::pin(async move { ok(serde_json::json!({ "path": "/srv" })) }),
            _ => Box::pin(async move { ok(serde_json::json!({})) }),
        }
    }

    fn subscribe(
        &self,
        origin: comms_inward::chan::wire::Origin,
        kind: comms_inward::chan::wire::Kind,
        _from: Option<comms_inward::chan::wire::Cursor>,
    ) -> futures::stream::BoxStream<'static, comms_inward::chan::wire::Item> {
        use futures::StreamExt as _;
        self.log.lock().unwrap().push((
            origin.to_string(),
            "subscribe".into(),
            serde_json::json!(kind.0),
        ));
        let Some(ticket) = kind
            .0
            .strip_prefix(filewin_contract::FILES_BATCH_KIND_PREFIX)
            .map(str::to_string)
        else {
            return futures::stream::pending().boxed();
        };
        let cell = |seq: u64, v: &serde_json::Value| comms_inward::chan::wire::Item::Frame {
            seq,
            body: comms_inward::chan::wire::Body(serde_json::to_vec(v).unwrap_or_default()),
        };
        let first = cell(1, &frame_of(&ticket, None));
        let rx = self.frames.subscribe();
        self.watched.send_replace(true);
        let later = futures::stream::unfold((rx, 1u64), move |(mut rx, seq)| async move {
            rx.changed().await.ok()?;
            let v = rx.borrow_and_update().clone().unwrap_or_default();
            Some((cell(seq + 1, &v), (rx, seq + 1)))
        });
        futures::stream::iter([first])
            .chain(later)
            .chain(futures::stream::pending())
            .boxed()
    }
}

pub(crate) type Log = std::sync::Arc<std::sync::Mutex<Vec<(String, String, serde_json::Value)>>>;

/// 一扇看着 `判据机器·一条` 那台 `/srv` 的窗口，接在 [`OneLine`] 上。
pub(crate) fn one_line_window(
    hold: Option<std::sync::Arc<tokio::sync::Notify>>,
) -> (crate::shell::FileWindow, Log) {
    one_line_window_with(hold, false)
}

/// 同 [`one_line_window`]，`clash` ＝ 合成本机后端先问同名（[`OneLine::clash`]）。
pub(crate) fn one_line_window_with(
    hold: Option<std::sync::Arc<tokio::sync::Notify>>,
    clash: bool,
) -> (crate::shell::FileWindow, Log) {
    let (be, log) = OneLine::new(hold, clash);
    let line = crate::find::testing::wire(std::sync::Arc::new(be), 1 << 20);
    let mut w = crate::shell::FileWindow::seeded(
        crate::source::Source::remote(MACHINE.to_string()),
        "/srv".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        Vec::<crate::source::Row>::new(),
    );
    w.attach_line(line);
    (w, log)
}

const MACHINE: &str = "判据机器·一条";

/// 等到通道上出现 `step` 那一步（寻址的那台 · 载荷）。
pub(crate) async fn step_of(
    log: &std::sync::Mutex<Vec<(String, String, serde_json::Value)>>,
    step: &str,
) -> (String, serde_json::Value) {
    tokio::time::timeout(guard_core::wall::CEILING, async {
        loop {
            if let Some((o, _, v)) = log.lock().unwrap().iter().find(|(_, s, _)| s == step) {
                return (o.clone(), v.clone());
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("通道上没出现 {step}：{:?}", log.lock().unwrap()))
}

/// 交本机后端的那一组：寻址本机、带票、订的正是那张票；交回那一组（哪台 ＋ 入参）。
pub(crate) async fn the_job(
    log: &std::sync::Mutex<Vec<(String, String, serde_json::Value)>>,
) -> serde_json::Value {
    let (at, args) = step_of(log, CMD_RUN).await;
    assert_eq!(at, cmd_wire::LOCAL, "files-batch-run 没寻址本机");
    let ticket = args["ticket"].as_str().expect("没带票").to_string();
    assert!(
        uuid::Uuid::parse_str(&ticket).is_ok(),
        "票是一张 UUID：{ticket}"
    );
    let (watched_at, kind) = step_of(log, "subscribe").await;
    assert_eq!(watched_at, cmd_wire::LOCAL, "进度没订在本机上");
    assert_eq!(
        kind,
        serde_json::json!(format!(
            "{}{ticket}",
            filewin_contract::FILES_BATCH_KIND_PREFIX
        )),
        "订的不是那张票"
    );
    args["job"].clone()
}

/// 那一组是一条 `transfer-copy`（`machine` ＝ 远的那一台），交回它的入参。
async fn the_group(
    log: &std::sync::Mutex<Vec<(String, String, serde_json::Value)>>,
    machine: &str,
) -> serde_json::Value {
    let job = the_job(log).await;
    assert_eq!(
        job["machine"],
        serde_json::json!(machine),
        "那一组记的不是远的那一台"
    );
    assert_eq!(job["order"]["cmd"], "transfer-copy");
    job["order"]["args"].clone()
}

/// 通道上搬字节那几步（交一组 · 传输 · 提交 · 订阅）恰好是一条 `files-batch-run` ＋ 一条订阅。
fn only_one_group(log: &std::sync::Mutex<Vec<(String, String, serde_json::Value)>>) {
    let mut moving: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .map(|(_, s, _)| s.clone())
        .filter(|s| {
            s.starts_with("transfer")
                || s.starts_with("files-batch")
                || s.starts_with("files-commit")
                || s.starts_with("files-stage")
                || s == "subscribe"
        })
        .collect();
    moving.sort();
    assert_eq!(
        moving,
        [CMD_RUN, "subscribe"],
        "通道上传输那几步不是恰好这两条"
    );
}

/// 拖进两份本机文件 ⇒ 通道上只有一条寻址本机的 `files-batch-run`（一条 `transfer-copy`：from ＝ 本机 · to ＝ 这一台 ·
/// 落点 ＝ 当前目录）和一条 `files-batch/<那张票>` 订阅；不开单、不逐件订、不提交。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_two_files_sends_one_local_transfer_copy_and_watches_its_ticket() {
    let (mut w, log) = one_line_window(Default::default());
    assert!(
        w.start_drop(
            &["/tmp/up/a.bin".to_string(), "/tmp/up/b.bin".to_string()],
            None
        ),
        "拖入没起来"
    );
    assert_eq!(
        the_group(&log, MACHINE).await,
        serde_json::json!({
            "from": cmd_wire::LOCAL,
            "to": MACHINE,
            "items": [{ "path": "/tmp/up/a.bin" }, { "path": "/tmp/up/b.bin" }],
            "to_dir": "/srv",
        })
    );

    only_one_group(&log);
}

/// 有损目录里上传：落点按目录的原始字节；拿不到末段名的那一份（`/`）不进这一组，一份都没有 ⇒ 不起。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upload_into_a_lossy_directory_lands_by_its_bytes_and_skips_nameless_paths() {
    let (mut w, log) = one_line_window(Default::default());
    w.cwd_raw = Some(b"/srv/d\xff".to_vec());
    assert!(
        !w.start_drop(&["/".to_string()], None),
        "一份能放的都没有却起了"
    );
    assert!(w.start_drop(&["/".to_string(), "/tmp/up.txt".to_string()], None));
    let args = the_group(&log, MACHINE).await;
    assert_eq!(args["to_dir"], crate::source::wire_bytes(b"/srv/d\xff"));
    assert_eq!(
        args["items"],
        serde_json::json!([{ "path": "/tmp/up.txt" }])
    );
}

/// 下载一项：这一台 → 本机，落点是存盘框给的那一条（拆成目录 ＋ 名字）、同名照盖；名字没改 ⇒ 不交名字（本机后端照源那一段落、
/// 改成这台认的合法名），改了 ⇒ 交他敲的。源路径照原始字节（有损名也是）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn downloading_one_item_is_one_group_from_this_machine_to_the_local_one() {
    let (mut w, log) = one_line_window(Default::default());
    assert!(w.start_pull(
        b"/srv/a\xffb".to_vec(),
        "a\u{fffd}b",
        "/tmp/dl/a\u{fffd}b",
        None
    ));
    assert_eq!(
        the_group(&log, MACHINE).await,
        serde_json::json!({
            "from": MACHINE,
            "to": cmd_wire::LOCAL,
            "items": [{ "path": crate::source::wire_bytes(b"/srv/a\xffb") }],
            "to_dir": "/tmp/dl",
            "on_exists": "overwrite",
        })
    );
    only_one_group(&log);
    let (mut w, log) = one_line_window(Default::default());
    assert!(w.start_pull(b"/srv/a.bin".to_vec(), "a.bin", "/tmp/dl/b.bin", None));
    assert_eq!(
        the_group(&log, MACHINE).await["items"],
        serde_json::json!([{ "path": "/srv/a.bin", "name": "b.bin" }])
    );
    let (mut w, _log) = one_line_window(Default::default());
    assert!(
        !w.start_pull(b"/srv/a.bin".to_vec(), "a.bin", "nodir", None),
        "落点拆不出目录却起了"
    );
}

/// 一组在跑：「进度」那一行的名字是本机后端写的标题、右格是字节数 ＋ 本机后端写好的剩多久；
/// 回包是一组的结局 ⇒ 那一行照它落成「成了」、回执是回包里那一句（不是那台的原话，也不是窗口拼的）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_group_row_shows_the_backends_left_text_and_lands_on_the_group_outcome() {
    let gate = std::sync::Arc::new(tokio::sync::Notify::new());
    let (mut w, log) = one_line_window(Some(gate.clone()));
    assert!(w.start_drop(&["/tmp/up/a.bin".to_string()], None));
    let _ = the_job(&log).await;
    let row = || {
        w.my_trips()
            .into_iter()
            .next()
            .expect("「进度」里没有那一行")
    };
    let running = tokio::time::timeout(guard_core::wall::CEILING, async {
        loop {
            let v = row().view();
            if v.nums.contains("合成·约 3 秒") {
                return v;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("剩多久那一句没画出来");
    assert_eq!(running.state, crate::progress::State::Running);
    assert_eq!(
        running.title, SAID_TITLE,
        "那一行的名字不是本机后端写的标题"
    );
    gate.notify_one();
    tokio::time::timeout(guard_core::wall::CEILING, async {
        while row().state() == crate::progress::State::Running {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("一组的结局没落到那一行上");
    let done = row();
    assert_eq!(done.state(), crate::progress::State::Done);
    assert_eq!(
        done.landing().and_then(|l| l.receipt).as_deref(),
        Some(SAID_DONE)
    );
    assert!(!done.dropped(), "结局落了却当成没开过");
}

/// 别的判据摆「进度」表用：一组上传（`names` 那几份放进 `devbox` 的 `dir`）那一行与它的看板，标题是本机后端写好的
/// 「上传 n 项到 dir」那一形（判据自己写，窗口照摆）。
pub(crate) fn upload_trip(
    names: &[&str],
    dir: &str,
) -> (crate::progress::Trip, crate::batch::BatchBoard) {
    let paths: Vec<String> = names.iter().map(|n| format!("/tmp/{n}")).collect();
    let job =
        crate::transfer::upload_job(&crate::source::Origin::named("devbox"), &paths, dir, None)
            .expect("夹具给了没名字的路径");
    let board = crate::batch::BatchBoard::new(job, crate::batch::Kind::Upload);
    board.set_at(crate::source::Origin::named("devbox"));
    dressed(&board, &format!("上传 {} 项到 {dir}", names.len()));
    (
        crate::progress::Trip::Batch {
            board: board.clone(),
            icon: egui_phosphor::regular::UPLOAD_SIMPLE,
        },
        board,
    )
}

/// 给那一组摆上本机后端写好的标题（一格帧，没走动）。
pub(crate) fn dressed(board: &crate::batch::BatchBoard, title: &str) {
    board.frame(cmd_wire::frame::FilesBatch {
        ticket: board.ticket(),
        done: 0,
        total: 0,
        current: None,
        bytes_done: None,
        bytes_total: None,
        left_text: None,
        dress: Some(BatchDress {
            title: title.into(),
            cut: None,
            ask: None,
        }),
    });
}

/// 那一组落成 `states`（逐项）· 回包那一句 `said`（没成的那几项另起一组重试）。
pub(crate) fn land(board: &crate::batch::BatchBoard, states: &[ItemState], said: &str) {
    let failed = states
        .iter()
        .any(|s| matches!(s, ItemState::Failed | ItemState::Exists));
    board.set(crate::batch::Phase::Ended(BatchRun {
        end: BatchEnd::Done {
            reply: BatchReply {
                outcomes: states
                    .iter()
                    .enumerate()
                    .map(|(i, s)| BatchOutcome::bare(i.to_string(), *s))
                    .collect(),
                said: said.into(),
            },
        },
        title: board.title(),
        said: said.into(),
        lines: Vec::new(),
        copy: None,
        retry: failed.then(|| board.job()),
        undo: Vec::new(),
    }));
}

/// 别的判据摆「进度」表用：一组下载（`devbox` 那台的 `/srv/<name>` 落到本机 `~/下载/<name>`）那一行与它的看板。
pub(crate) fn download_trip(name: &str) -> (crate::progress::Trip, crate::batch::BatchBoard) {
    let job = crate::download::one_job(
        &crate::source::Origin::named("devbox"),
        cmd_wire::files::WirePath::from(format!("/srv/{name}").as_str()),
        name,
        &format!("~/下载/{name}"),
    )
    .expect("夹具的落点拆不开");
    let board = crate::batch::BatchBoard::new(job, crate::batch::Kind::Download);
    board.set_at(crate::source::Origin::named("devbox"));
    dressed(&board, &format!("下载 {name} 到 ~/下载"));
    (
        crate::progress::Trip::Batch {
            board: board.clone(),
            icon: egui_phosphor::regular::DOWNLOAD_SIMPLE,
        },
        board,
    )
}

/// 一组走到 `(已到, 共)` 字节、第 `done` 项（共 `total` 项），带本机后端写好的剩多久 `left`（标题照旧）。
pub(crate) fn moved(
    board: &crate::batch::BatchBoard,
    (done, total): (u64, u64),
    bytes: (u64, u64),
    left: Option<&str>,
) {
    board.frame(cmd_wire::frame::FilesBatch {
        ticket: board.ticket(),
        done,
        total,
        current: None,
        bytes_done: Some(bytes.0),
        bytes_total: Some(bytes.1),
        left_text: left.map(str::to_string),
        dress: None,
    });
}

/// 截图台架 · 判据摆表用：一块看板（`kind` 那一样，`devbox` 那台上一组删除当入参 —— 画的那几样只看帧与回包），
/// 标题 `title` 是判据替本机后端写的。
pub(crate) fn rig(kind: crate::batch::Kind, title: &str) -> crate::batch::BatchBoard {
    let b = crate::batch::BatchBoard::new(
        BatchJob {
            machine: cmd_wire::Machine::named("devbox"),
            order: cmd_wire::files::batch::BatchOrder::FilesDelete(
                cmd_wire::files::FilesDeleteReq {
                    root: cmd_wire::files::WirePath::from("/srv"),
                    items: Vec::new(),
                    ticket: None,
                },
            ),
        },
        kind,
    );
    b.set_at(crate::source::Origin::named("devbox"));
    dressed(&b, title);
    b
}

/// 那一组落成判据替本机后端写好的结局：逐项 `outcomes` · 那一句 `said` · 没成的那几行 `lines` · 复制详情 `copy`；
/// `retry` ⇒ 回包带「重试失败的」那一组。
pub(crate) fn rig_end(
    b: &crate::batch::BatchBoard,
    outcomes: Vec<BatchOutcome>,
    said: &str,
    lines: &[&str],
    copy: Option<&str>,
    retry: bool,
) {
    b.set(crate::batch::Phase::Ended(BatchRun {
        end: BatchEnd::Done {
            reply: BatchReply {
                outcomes,
                said: "那台的原话".into(),
            },
        },
        title: b.title(),
        said: said.into(),
        lines: lines.iter().map(|l| l.to_string()).collect(),
        copy: copy.map(str::to_string),
        retry: retry.then(|| b.job()),
        undo: Vec::new(),
    }));
}

/// 帧里带上本机后端写好的同名那一问 `ask`（与断开那一行 `cut`）。
pub(crate) fn rig_frame(
    b: &crate::batch::BatchBoard,
    ask: Option<BatchAsk>,
    cut: Option<&str>,
    done: (u64, u64),
) {
    b.frame(cmd_wire::frame::FilesBatch {
        ticket: b.ticket(),
        done: done.0,
        total: done.1,
        current: None,
        bytes_done: None,
        bytes_total: None,
        left_text: None,
        dress: Some(BatchDress {
            title: b.title(),
            cut: cut.map(str::to_string),
            ask,
        }),
    });
}
