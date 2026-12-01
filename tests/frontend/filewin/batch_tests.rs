//! `batch.rs` 的判据：窗口这一层只铸票、交 `files-batch-run`（哪台 ＋ 入参）、订 `files-batch/<票>` 照帧摆、答交 `files-batch-answer`、
//! 撤交 `files-batch-stop`、结局照回包摆；全寻址本机后端。一组的全过程（同名问一次 · 断了同票再问 · 写字）在本机后端，
//! 判据住 `tests/backend/control/files/batch_run_tests.rs`。对端是合成的本机后端（`transfer::tests::OneLine`），字全带「合成·」。

use super::*;
use crate::transfer::tests::{
    said_ask, step_of, OneLine, CMD_ANSWER, CMD_RUN, SAID_DONE, SAID_TITLE,
};
use cmd_wire::files::batch::{BatchEnd, BatchOrder, ClashChoice};

fn job() -> BatchJob {
    BatchJob {
        machine: cmd_wire::Machine::named("devbox"),
        order: BatchOrder::FilesCopy(cmd_wire::files::FilesCopyReq {
            root: cmd_wire::files::WirePath::from("/r"),
            items: vec![
                cmd_wire::files::CopyItem {
                    from: "a".into(),
                    to: "b/a".into(),
                },
                cmd_wire::files::CopyItem {
                    from: "c".into(),
                    to: "b/c".into(),
                },
            ],
            on_exists: None,
            decide: None,
            ticket: None,
            single: None,
        }),
    }
}

/// 起一组，挂在合成本机后端上；交回看板与通道记录。
fn started(clash: bool) -> (BatchBoard, crate::transfer::tests::Log) {
    started_held(clash, None)
}

/// 同 [`started`]；给了 `hold` ⇒ 合成本机后端等它放行才答那一组。
fn started_held(
    clash: bool,
    hold: Option<Arc<tokio::sync::Notify>>,
) -> (BatchBoard, crate::transfer::tests::Log) {
    let (be, log) = OneLine::new(hold, clash);
    let line = crate::find::testing::wire(Arc::new(be), 1 << 20);
    let board = BatchBoard::new(job(), Kind::Copy);
    spawn(
        &tokio::runtime::Handle::current(),
        line,
        super::super::source::Origin::named("devbox"),
        board.clone(),
    );
    (board, log)
}

async fn until(f: impl Fn() -> bool) {
    tokio::time::timeout(guard_core::wall::CEILING, async {
        while !f() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("等不到");
}

/// 一组一张窗口铸的票（UUID，一组一张）；交本机后端的那一条带那张票与原样的那一组，订的是那张票的进度。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_group_carries_a_ticket_minted_by_the_window() {
    let (board, log) = started(false);
    let t = board.ticket();
    assert!(uuid::Uuid::parse_str(&t).is_ok(), "票是一张 UUID：{t}");
    assert_ne!(BatchBoard::new(job(), Kind::Copy).ticket(), t, "一组一张");
    let (at, args) = step_of(&log, CMD_RUN).await;
    assert_eq!(at, cmd_wire::LOCAL, "交一组没寻址本机后端");
    assert_eq!(
        args,
        serde_json::json!({ "ticket": t, "job": serde_json::to_value(job()).unwrap() })
    );
    let (sub_at, kind) = step_of(&log, "subscribe").await;
    assert_eq!(sub_at, cmd_wire::LOCAL);
    assert_eq!(
        kind,
        serde_json::json!(format!("{}{t}", filewin_contract::FILES_BATCH_KIND_PREFIX))
    );
}

/// 帧里的字照摆：标题 · 剩多久 · 进度是帧里那几格；回包到了 ⇒ 那一份结局原样落在看板上（标题 · 那一句都是回包的）。
/// 合成后端先扣着回包、等帧摆上了再放（不然机器忙时回包先到、帧还在路上，看板上就没有那一格可比）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_board_shows_the_frame_and_lands_on_the_reply_as_given() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let (board, _log) = started_held(false, Some(gate.clone()));
    until(|| board.left().is_some()).await;
    gate.notify_one();
    until(|| matches!(board.phase(), Phase::Ended(_))).await;
    let Phase::Ended(run) = board.phase() else {
        unreachable!()
    };
    assert_eq!(run.said, SAID_DONE);
    assert_eq!(board.title(), SAID_TITLE, "标题不是回包里那一句");
    assert!(matches!(run.end, BatchEnd::Done { .. }));
    assert_eq!(board.left().as_deref(), Some("合成·约 3 秒"));
    assert_eq!(board.tick().bytes, Some((1024, 4096)));
}

/// 断开那一行照帧：帧带 `cut` ⇒ 看板摆那一句；下一格不带 ⇒ 收起。
#[test]
fn the_cut_line_is_the_frames() {
    let board = BatchBoard::new(job(), Kind::Copy);
    let frame = |cut: Option<&str>| cmd_wire::frame::FilesBatch {
        ticket: board.ticket(),
        done: 1,
        total: 2,
        current: None,
        bytes_done: None,
        bytes_total: None,
        left_text: None,
        dress: Some(BatchDress {
            title: "合成·标题".into(),
            cut: cut.map(str::to_string),
            ask: None,
        }),
    };
    board.frame(frame(Some("合成·那台断了，连回来接着做")));
    assert_eq!(board.cut().as_deref(), Some("合成·那台断了，连回来接着做"));
    assert_eq!(board.title(), "合成·标题");
    board.frame(frame(None));
    assert_eq!(board.cut(), None);
}

/// 同名那一问照帧里那一份摆；整组答 ⇒ 一条寻址本机的 `files-batch-answer`（同一张票 ＋ 那一颗）、那一问当场收起；
/// 逐项答 ⇒ 交的是点过的那几项（没点的本机后端照跳过）；取消 ⇒ 两格都缺。不另交一组。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clash_is_the_frames_ask_and_the_answer_goes_back_with_the_ticket() {
    let (board, log) = started(true);
    until(|| board.is_asking()).await;
    assert_eq!(board.asking(), Some(said_ask()));
    board.each(true);
    board.pick("0", Decide::KeepBoth);
    assert!(board.answer(None, true));
    assert!(!board.is_asking(), "交了答那一问还摆着");
    let (at, answer) = step_of(&log, CMD_ANSWER).await;
    assert_eq!(at, cmd_wire::LOCAL);
    assert_eq!(
        answer,
        serde_json::json!({ "ticket": board.ticket(), "picks": { "0": "keep_both" } })
    );
    until(|| matches!(board.phase(), Phase::Ended(_))).await;
    let runs = log
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, s, _)| s == CMD_RUN)
        .count();
    assert_eq!(runs, 1, "答了却另交了一组");

    let (board, log) = started(true);
    until(|| board.is_asking()).await;
    assert!(board.answer(None, false), "取消那一颗没交");
    let (_, answer) = step_of(&log, CMD_ANSWER).await;
    assert_eq!(answer, serde_json::json!({ "ticket": board.ticket() }));
    until(|| matches!(board.phase(), Phase::Ended(_))).await;
    assert!(matches!(
        board.phase(),
        Phase::Ended(BatchRun {
            end: BatchEnd::Dropped,
            ..
        })
    ));
}

/// 撤：一条寻址本机的 `files-batch-stop`，带窗口那张票；只发一次，落了地不再发。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopping_sends_the_ticket_to_the_local_backend_once() {
    let (be, log) = OneLine::new(Some(Default::default()), false);
    let line = crate::find::testing::wire(Arc::new(be), 1 << 20);
    let board = BatchBoard::new(job(), Kind::Delete);
    spawn(
        &tokio::runtime::Handle::current(),
        line,
        super::super::source::Origin::named("devbox"),
        board.clone(),
    );
    let _ = step_of(&log, CMD_RUN).await;
    assert!(board.stop());
    assert!(!board.stop(), "撤了两回");
    let (at, args) = step_of(&log, "files-batch-stop").await;
    assert_eq!(at, cmd_wire::LOCAL);
    assert_eq!(args, serde_json::json!({ "ticket": board.ticket() }));
}

/// 冲突框只画帧里那一问：整组那几颗的字是那一问的，标题与清单那一行也是。
#[test]
fn the_ask_box_draws_only_the_frames_words() {
    let board = BatchBoard::new(job(), Kind::Copy);
    let mut ask = said_ask();
    ask.whole = vec![ClashChoice {
        decide: Decide::Skip,
        label: "合成·整组跳过".into(),
        pick: "合成·选跳过".into(),
    }];
    board.frame(cmd_wire::frame::FilesBatch {
        ticket: board.ticket(),
        done: 0,
        total: 1,
        current: None,
        bytes_done: None,
        bytes_total: None,
        left_text: None,
        dress: Some(BatchDress {
            title: "合成·标题".into(),
            cut: None,
            ask: Some(ask),
        }),
    });
    let ctx = egui::Context::default();
    let mut text = Vec::new();
    for _ in 0..2 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| ask_ui(ui, &board));
        text = crate::copy::testing::text_in_frame(&out);
        out.drop_without_applying_deltas();
    }
    let all: String = text
        .iter()
        .map(|(t, _)| t.clone())
        .collect::<Vec<_>>()
        .join("|");
    for want in [
        SAID_ASK_TITLE,
        "合成·同名 1 项",
        "a.bin",
        "合成·这边新那边旧",
        "合成·整组跳过",
    ] {
        assert!(all.contains(want), "冲突框上没有「{want}」：{all}");
    }
}

const SAID_ASK_TITLE: &str = crate::transfer::tests::SAID_ASK;

/// 🔴 交的答本机后端没收下（`taken: false`）⇒ 那一问摆回去（交出之后没来过新帧）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_not_taken_puts_the_ask_back() {
    let (mut be, log) = OneLine::new(None, true);
    be.untaken = true;
    let line = crate::find::testing::wire(Arc::new(be), 1 << 20);
    let board = BatchBoard::new(job(), Kind::Copy);
    spawn(
        &tokio::runtime::Handle::current(),
        line,
        super::super::source::Origin::named("devbox"),
        board.clone(),
    );
    until(|| board.is_asking()).await;
    assert!(board.answer(Some(Decide::Skip), false));
    let _ = step_of(&log, CMD_ANSWER).await;
    until(|| board.is_asking()).await;
    assert_eq!(board.asking(), Some(said_ask()), "摆回去的不是那一问");
}

fn landed() -> BatchRun {
    BatchRun {
        end: BatchEnd::Dropped,
        title: "合成·标题".into(),
        said: String::new(),
        lines: Vec::new(),
        copy: None,
        retry: None,
        undo: Vec::new(),
    }
}

fn cut_rebuff() -> super::super::source::Rebuff {
    super::super::source::Rebuff {
        failed: "合成·断了".into(),
        cut: true,
        overrun: false,
    }
}

fn overrun_rebuff() -> super::super::source::Rebuff {
    super::super::source::Rebuff {
        failed: "合成·到点了".into(),
        cut: true,
        overrun: true,
    }
}

/// 照排好的几样答一问一问（排完了 ⇒ 落地）；记问了几回 · 等了几回连回。
async fn settle_on(
    script: Vec<Result<BatchRun, super::super::source::Rebuff>>,
) -> (Phase, usize, usize) {
    let script = Arc::new(Mutex::new(std::collections::VecDeque::from(script)));
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let ups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (a, u) = (asks.clone(), ups.clone());
    let end = settle(
        move || {
            a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let next = script.lock().unwrap().pop_front().unwrap_or(Ok(landed()));
            async move { next }
        },
        move || {
            u.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async {}
        },
    )
    .await;
    (
        end,
        asks.load(std::sync::atomic::Ordering::SeqCst),
        ups.load(std::sync::atomic::Ordering::SeqCst),
    )
}

/// 断了一回 ⇒ 先等连回、再问（同一份入参，就是同一张票）、落地。
#[tokio::test]
async fn a_cut_waits_for_the_link_then_asks_again() {
    let (end, asks, ups) = settle_on(vec![Err(cut_rebuff()), Ok(landed())]).await;
    assert_eq!(end, Phase::Ended(landed()));
    assert_eq!((asks, ups), (2, 1));
}

/// 连着断过 `CUTS_MAX` 回 ⇒ 落那一份失败，不再问。
#[tokio::test]
async fn more_cuts_than_the_cap_end_in_the_failure() {
    let (end, asks, ups) = settle_on(vec![Err(cut_rebuff()); CUTS_MAX + 1]).await;
    assert_eq!(end, Phase::Refused(cut_rebuff().failed));
    assert_eq!((asks, ups), (CUTS_MAX + 1, CUTS_MAX));
}

/// 🔴 到点不算断：本机后端那一组还在跑 ⇒ 不等连回、同票再问、不计数；到点比 `CUTS_MAX` 多两回照样等到结局。
#[tokio::test]
async fn an_overrun_asks_again_without_counting() {
    let mut script = vec![Err(overrun_rebuff()); CUTS_MAX + 2];
    script.push(Ok(landed()));
    let (end, asks, ups) = settle_on(script).await;
    assert_eq!(end, Phase::Ended(landed()));
    assert_eq!((asks, ups), (CUTS_MAX + 3, 0));
}

/// 逐项选展开着点了几颗、再点取消 ⇒ 交出去的答两格都缺（不交逐项）。
#[test]
fn cancelling_with_picks_open_sends_no_picks() {
    let board = BatchBoard::new(job(), Kind::Copy);
    crate::transfer::tests::rig_frame(&board, Some(said_ask()), None, (0, 2));
    let sent = Arc::new(Mutex::new(Vec::new()));
    let s = sent.clone();
    board.set_answerer(Arc::new(move |(req, _)| s.lock().unwrap().push(req)));
    board.each(true);
    board.pick("0", Decide::KeepBoth);
    assert!(board.answer(None, false));
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].picks, None, "取消却交了逐项");
    assert_eq!(sent[0].answer, None);
}

/// 🔴 晚回来的上一回答（没送到）不把这一回交出去的那一问摆回来：只认最近交的那一回。
#[test]
fn a_late_failure_of_an_older_answer_does_not_put_back_the_newer_ask() {
    let board = BatchBoard::new(job(), Kind::Copy);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let s = sent.clone();
    board.set_answerer(Arc::new(move |(_, nth)| s.lock().unwrap().push(nth)));
    crate::transfer::tests::rig_frame(&board, Some(said_ask()), None, (0, 2));
    assert!(board.answer(Some(Decide::Skip), false));
    crate::transfer::tests::rig_frame(&board, Some(said_ask()), None, (1, 2));
    assert!(board.answer(Some(Decide::Skip), false));
    let first = sent.lock().unwrap()[0];
    board.unsent(first, Some("合成·没送到".into()));
    assert!(
        !board.is_asking(),
        "上一回的没送到把这一回交出去的那一问摆回来了"
    );
}

/// 🔴 点了停之后回 `taken: false`（停把那一问当取消收走了）⇒ 不摆回去。
#[test]
fn an_answer_not_taken_after_stop_does_not_put_the_ask_back() {
    let board = BatchBoard::new(job(), Kind::Copy);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let s = sent.clone();
    board.set_answerer(Arc::new(move |(_, nth)| s.lock().unwrap().push(nth)));
    board.set_stopper(Arc::new(|()| {}));
    crate::transfer::tests::rig_frame(&board, Some(said_ask()), None, (0, 2));
    assert!(board.answer(Some(Decide::Skip), false));
    assert!(board.stop());
    let nth = sent.lock().unwrap()[0];
    board.unsent(nth, None);
    assert!(!board.is_asking(), "停了还把那一问摆回来");
}
