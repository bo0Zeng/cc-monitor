//! 本机后端代窗口跑一组：帧里写好的字 · 回包的几行与 `batch_core` 对同一份计划写出的逐字相等；同名那一问经 `files-batch-answer` 答；
//! 断了等连回同票再问；同一张票再问不重做；撤窗口那张票转给那台的派生票。替身那台在内存里，每一问照排好的答。

use super::*;
use cmd_wire::files::batch::{BatchOutcome, BatchReply, Conflicts, ItemState};
use cmd_wire::files::{ChmodItem, CopyItem, DeleteItem};
use std::collections::VecDeque;
use std::sync::Mutex as StdMutex;

/// 替身那台的一问怎么答。
enum Ans {
    Now(Result<serde_json::Value, Rebuff>),
    /// 挂着，等撤那一手。
    Hold,
}

/// 替身那台：每一问照排好的答；记下问了什么 · 撤了哪张票 · 等了几回连回来。
#[derive(Default)]
struct Far {
    answers: StdMutex<VecDeque<Ans>>,
    asked: StdMutex<Vec<(String, serde_json::Value)>>,
    stops: StdMutex<Vec<String>>,
    ups: StdMutex<usize>,
    hold: tokio::sync::Notify,
    /// 那台一直连不回来。
    never_up: bool,
}

struct Stand(Arc<Far>);

impl There for Stand {
    fn ask(
        &self,
        _machine: &Machine,
        cmd: &'static str,
        args: serde_json::Value,
        _tz: &Tz,
    ) -> Fut<Result<serde_json::Value, Rebuff>> {
        let far = self.0.clone();
        far.asked.lock().unwrap().push((cmd.to_string(), args));
        let next = far.answers.lock().unwrap().pop_front();
        Box::pin(async move {
            match next {
                Some(Ans::Now(a)) => a,
                Some(Ans::Hold) => {
                    far.hold.notified().await;
                    Ok(serde_json::to_value(reply(vec![BatchOutcome::bare(
                        "0",
                        ItemState::Cancelled,
                    )]))
                    .unwrap())
                }
                None => panic!("替身那台没排这一问的答"),
            }
        })
    }

    fn up(&self, _machine: &Machine) -> Fut<()> {
        *self.0.ups.lock().unwrap() += 1;
        if self.0.never_up {
            return Box::pin(std::future::pending());
        }
        Box::pin(async {})
    }

    fn stop(&self, _machine: &Machine, ticket: String) -> Fut<()> {
        self.0.stops.lock().unwrap().push(ticket);
        let far = self.0.clone();
        Box::pin(async move { far.hold.notify_one() })
    }

    fn listen(&self, _machine: &Machine, _ticket: &str, _tell: Tell) -> Box<dyn Send> {
        Box::new(())
    }
}

fn far(answers: Vec<Ans>) -> Arc<Far> {
    let f = Far::default();
    *f.answers.lock().unwrap() = answers.into();
    Arc::new(f)
}

fn ok(r: BatchReply) -> Ans {
    Ans::Now(Ok(serde_json::to_value(r).unwrap()))
}

fn reply(outcomes: Vec<BatchOutcome>) -> BatchReply {
    let said = batch_core::said_of(&Verb::Delete.text(), &outcomes, None);
    BatchReply { outcomes, said }
}

fn done(i: usize) -> BatchOutcome {
    BatchOutcome::bare(i.to_string(), ItemState::Done)
}

fn failed(i: usize) -> BatchOutcome {
    BatchOutcome {
        code: Some("io_failed".into()),
        reason: Some("reason-from-there".into()),
        detail: Some("EACCES".into()),
        ..BatchOutcome::bare(i.to_string(), ItemState::Failed)
    }
}

fn wp(s: &str) -> WirePath {
    WirePath(s.as_bytes().to_vec())
}

fn delete_job(machine: Machine, names: &[&str]) -> BatchJob {
    BatchJob {
        machine,
        order: BatchOrder::FilesDelete(FilesDeleteReq {
            root: wp("/home/u/proj"),
            items: names
                .iter()
                .map(|n| DeleteItem {
                    rel: wp(n),
                    recursive: None,
                    expect: None,
                })
                .collect(),
            ticket: Some("t-window-sent-this".into()),
        }),
    }
}

fn copy_job(names: &[&str]) -> BatchJob {
    BatchJob {
        machine: Machine::named("devbox"),
        order: BatchOrder::FilesCopy(FilesCopyReq {
            root: wp("/home/u"),
            items: names
                .iter()
                .map(|n| CopyItem {
                    from: wp(&format!("a/{n}")),
                    to: wp(&format!("b/{n}")),
                })
                .collect(),
            on_exists: None,
            decide: None,
            ticket: None,
            single: None,
        }),
    }
}

fn req(ticket: &str, job: BatchJob) -> FilesBatchRunReq {
    FilesBatchRunReq {
        ticket: ticket.into(),
        job,
    }
}

/// 听窗口那张票推出去的每一格。
fn frames(
    ticket: &str,
) -> (
    tokio::sync::mpsc::UnboundedReceiver<FilesBatch>,
    batch_book::Listening,
) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let ear = batch_book::listen(
        ticket,
        Box::new(move |p| {
            let _ = tx.send(FilesBatch::from(p));
        }),
    );
    (rx, ear)
}

/// 等到一格满足 `want` 的帧。
async fn until(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<FilesBatch>,
    want: impl Fn(&FilesBatch) -> bool,
) -> FilesBatch {
    loop {
        let f = rx.recv().await.expect("帧流断了");
        if want(&f) {
            return f;
        }
    }
}

fn asking(f: &FilesBatch) -> bool {
    f.dress.as_ref().is_some_and(|d| d.ask.is_some())
}

fn exists(conflicts: Vec<Conflict>) -> Ans {
    Ans::Now(Err(Rebuff {
        failed: Failed {
            code: batch_core::EXISTS.into(),
            said: "有同名".into(),
            detail: String::new(),
            data: Some(serde_json::to_value(Conflicts { conflicts }).unwrap()),
        },
        cut: false,
    }))
}

#[tokio::test]
async fn delete_reply_lines_and_retry_equal_batch_core_on_the_same_plan() {
    let t = "t-del-1";
    let job = delete_job(Machine::named("devbox"), &["a.txt", "b.txt", "c.txt"]);
    let plan = plan_of(&job).unwrap();
    let r = reply(vec![done(0), failed(1), done(2)]);
    let far = far(vec![ok(r.clone())]);
    let (mut rx, _ear) = frames(t);
    let out = run(req(t, job), Arc::new(Stand(far.clone())), Tz::default())
        .await
        .unwrap();
    // 帧里先有标题。
    let first = until(&mut rx, |f| f.dress.is_some()).await;
    assert_eq!(first.dress.unwrap().title, batch_core::title_of(&plan));
    assert_eq!(out.title, batch_core::title_of(&plan));
    assert_eq!(out.said, r.said);
    assert_eq!(out.lines, batch_core::failed_lines(&plan, &r));
    assert_eq!(out.copy, batch_core::copy_details(&plan, &r));
    let retry = batch_core::retry_plan(&plan, &r).unwrap();
    assert_eq!(
        out.retry,
        Some(BatchJob {
            machine: Machine::named("devbox"),
            order: BatchOrder::FilesDelete(serde_json::from_value(retry.args).unwrap()),
        })
    );
    assert!(out.undo.is_empty());
    assert_eq!(out.end, BatchEnd::Done { reply: r });
    // 问那台的是派生票（窗口夹带的票摘掉了），名字照路径末段。
    let asked = far.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "files-delete");
    assert_eq!(asked[0].1["ticket"], inner_ticket(t));
    assert_eq!(plan.names, ["a.txt", "b.txt", "c.txt"]);
}

#[tokio::test]
async fn chmod_undo_jobs_equal_batch_core_undo_plan() {
    let t = "t-chmod-1";
    let job = BatchJob {
        machine: Machine::local(),
        order: BatchOrder::FilesChmod(FilesChmodReq {
            root: wp("/srv"),
            items: vec![ChmodItem { rel: wp("x") }, ChmodItem { rel: wp("y") }],
            mode: "600".into(),
            ticket: None,
        }),
    };
    let plan = plan_of(&job).unwrap();
    let r = BatchReply {
        outcomes: vec![
            BatchOutcome {
                before: Some(0o644),
                ..done(0)
            },
            BatchOutcome {
                before: Some(0o755),
                ..done(1)
            },
        ],
        said: "已改权限 2 项".into(),
    };
    let far = far(vec![ok(r.clone())]);
    let out = run(req(t, job), Arc::new(Stand(far)), Tz::default())
        .await
        .unwrap();
    let want: Vec<BatchJob> = batch_core::undo_plan(&plan, &r)
        .unwrap()
        .into_iter()
        .map(|p| BatchJob {
            machine: Machine::local(),
            order: BatchOrder::FilesChmod(serde_json::from_value(p.args).unwrap()),
        })
        .collect();
    assert_eq!(want.len(), 2);
    assert_eq!(out.undo, want);
    assert_eq!(out.retry, None);
    assert_eq!(out.title, batch_core::title_of(&plan));
    assert_eq!(out.said, r.said);
    assert_eq!(out.lines, batch_core::failed_lines(&plan, &r));
    assert_eq!(out.copy, batch_core::copy_details(&plan, &r));
}

#[tokio::test]
async fn a_clash_is_asked_in_the_frame_and_the_whole_answer_goes_back_with_the_same_ticket() {
    let t = "t-copy-1";
    let job = copy_job(&["n.md", "m.md"]);
    let plan = plan_of(&job).unwrap();
    assert_eq!(plan.into.as_deref(), Some("/home/u/b"));
    let conflicts = batch_core::local_clashes(&plan.names, &plan.names, false);
    let r = reply(vec![done(0), failed(1)]);
    let far = far(vec![exists(conflicts.clone()), ok(r.clone())]);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job.clone()),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    let ask = until(&mut rx, asking).await.dress.unwrap().ask.unwrap();
    assert_eq!(ask.count, copy_text("beFiles.batch.clash", &[("n", "2")]));
    assert_eq!(ask.title, batch_core::title_of(&plan));
    assert_eq!(ask.whole, batch_core::whole(&conflicts));
    assert_eq!(ask.act, plan.verb.text());
    assert_eq!(ask.rows.len(), 2);
    for (row, c) in ask.rows.iter().zip(&conflicts) {
        assert_eq!(row.key, c.key);
        assert_eq!(row.meta, batch_core::conflict_meta(c));
        assert_eq!(row.choices, batch_core::choices(&c.answers));
        assert_eq!(row.name.as_bytes(), c.name.bytes());
        assert!(!row.dir);
    }
    let a = FilesBatchAnswerReq {
        ticket: t.into(),
        answer: Some(Decide::Overwrite),
        picks: None,
    };
    assert!(answer(&a).taken);
    let out = go.await.unwrap().unwrap();
    assert_eq!(out.end, BatchEnd::Done { reply: r.clone() });
    assert_eq!(out.title, batch_core::title_of(&plan));
    assert_eq!(out.said, r.said);
    assert_eq!(out.lines, batch_core::failed_lines(&plan, &r));
    assert_eq!(out.copy, batch_core::copy_details(&plan, &r));
    let retry = batch_core::retry_plan(&plan, &r).unwrap();
    assert_eq!(
        out.retry,
        Some(BatchJob {
            machine: job.machine.clone(),
            order: BatchOrder::FilesCopy(serde_json::from_value(retry.args).unwrap()),
        })
    );
    // 答过之后不在问了。
    assert!(!answer(&a).taken);
    let asked = far.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].1["ticket"], inner_ticket(t));
    assert_eq!(
        asked[1].1["decide"],
        serde_json::json!({"0": "overwrite", "1": "overwrite"})
    );
}

#[tokio::test]
async fn picks_skip_the_rows_not_picked() {
    let t = "t-copy-2";
    let job = copy_job(&["n.md", "m.md"]);
    let plan = plan_of(&job).unwrap();
    let conflicts = batch_core::local_clashes(&plan.names, &plan.names, false);
    let far = far(vec![exists(conflicts), ok(reply(vec![done(0), done(1)]))]);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    until(&mut rx, asking).await;
    assert!(
        answer(&FilesBatchAnswerReq {
            ticket: t.into(),
            answer: None,
            picks: Some([("0".to_string(), Decide::KeepBoth)].into()),
        })
        .taken
    );
    go.await.unwrap().unwrap();
    let asked = far.asked.lock().unwrap().clone();
    assert_eq!(
        asked[1].1["decide"],
        serde_json::json!({"0": "keep_both", "1": "skip"})
    );
}

#[tokio::test]
async fn cancelling_the_clash_drops_the_whole_batch() {
    let t = "t-copy-3";
    let job = copy_job(&["n.md"]);
    let plan = plan_of(&job).unwrap();
    let conflicts = batch_core::local_clashes(&plan.names, &plan.names, false);
    let far = far(vec![exists(conflicts)]);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    until(&mut rx, asking).await;
    assert!(
        answer(&FilesBatchAnswerReq {
            ticket: t.into(),
            answer: None,
            picks: None,
        })
        .taken
    );
    let out = go.await.unwrap().unwrap();
    assert_eq!(out.end, BatchEnd::Dropped);
    assert_eq!(far.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_cut_shows_the_cut_line_then_asks_again_with_the_same_ticket() {
    let t = "t-cut-1";
    let job = delete_job(Machine::named("devbox"), &["a.txt"]);
    let plan = plan_of(&job).unwrap();
    let r = reply(vec![done(0)]);
    let far = far(vec![
        Ans::Now(Err(Rebuff {
            failed: Failed::local("断了".into()),
            cut: true,
        })),
        ok(r.clone()),
    ]);
    let (mut rx, _ear) = frames(t);
    let out = run(req(t, job), Arc::new(Stand(far.clone())), Tz::default())
        .await
        .unwrap();
    let cut = until(&mut rx, |f| {
        f.dress.as_ref().is_some_and(|d| d.cut.is_some())
    })
    .await;
    assert_eq!(
        cut.dress.unwrap().cut.unwrap(),
        batch_core::cut_line(&plan, &Tick::default())
    );
    // 连回来那一格不再带断开那一行。
    let back = until(&mut rx, |f| f.dress.is_some()).await;
    assert_eq!(back.dress.unwrap().cut, None);
    assert_eq!(*far.ups.lock().unwrap(), 1);
    let asked = far.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].1["ticket"], asked[1].1["ticket"]);
    assert_eq!(out.end, BatchEnd::Done { reply: r });
}

#[tokio::test]
async fn the_same_ticket_again_returns_the_same_end_without_asking_twice() {
    let t = "t-again-1";
    let job = delete_job(Machine::local(), &["a.txt"]);
    let far = far(vec![ok(reply(vec![done(0)]))]);
    let stand: Arc<dyn There> = Arc::new(Stand(far.clone()));
    let one = run(req(t, job.clone()), stand.clone(), Tz::default())
        .await
        .unwrap();
    let two = run(req(t, job), stand, Tz::default()).await.unwrap();
    assert_eq!(one, two);
    assert_eq!(far.asked.lock().unwrap().len(), 1);
}

/// 问的那一头被撤（窗口到点放弃、壳补发 `cancel` ⇒ 处理器的 future 被丢）⇒ 那一组照跑；同票再问等到它的结局，那台只被问一次。
/// 虚拟钟：手上的活都停了钟才往前拨，等不到结局 ⇒ 上限当场到、红得快。
#[tokio::test(start_paused = true)]
async fn an_abandoned_ask_leaves_the_batch_running_and_the_same_ticket_gets_its_end() {
    let t = "t-abandon-1";
    let job = delete_job(Machine::named("devbox"), &["a.txt"]);
    let far = far(vec![Ans::Hold]);
    let stand: Arc<dyn There> = Arc::new(Stand(far.clone()));
    let first = tokio::spawn(run(req(t, job.clone()), stand.clone(), Tz::default()));
    tokio::time::timeout(guard_core::wall::CEILING, async {
        while far.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("那台没被问到");
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    let again = tokio::spawn(run(req(t, job), stand, Tz::default()));
    far.hold.notify_one();
    let out = tokio::time::timeout(guard_core::wall::CEILING, again)
        .await
        .expect("同票再问等不到那一组的结局")
        .unwrap()
        .unwrap();
    assert!(matches!(out.end, BatchEnd::Done { .. }), "{:?}", out.end);
    assert_eq!(far.asked.lock().unwrap().len(), 1, "同票再问不重做");
}

#[tokio::test]
async fn stopping_the_window_ticket_stops_the_inner_ticket_there() {
    let t = "t-stop-1";
    let job = delete_job(Machine::named("devbox"), &["a.txt"]);
    let far = far(vec![Ans::Hold]);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    until(&mut rx, |f| f.dress.is_some()).await;
    assert!(batch_book::stop(t));
    go.await.unwrap().unwrap();
    assert_eq!(*far.stops.lock().unwrap(), vec![inner_ticket(t)]);
    // 收了场就撤不动了。
    assert!(!batch_book::stop(t));
}

#[tokio::test]
async fn a_bad_ticket_or_no_items_is_bad_args() {
    let stand: Arc<dyn There> = Arc::new(Stand(far(vec![])));
    let e = run(
        req("has space", delete_job(Machine::local(), &["a"])),
        stand.clone(),
        Tz::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let e = run(
        req("t-empty-1", delete_job(Machine::local(), &[])),
        stand,
        Tz::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
}

#[test]
fn an_answer_to_an_unknown_ticket_is_not_taken() {
    assert!(
        !answer(&FilesBatchAnswerReq {
            ticket: "t-nobody".into(),
            answer: Some(Decide::Skip),
            picks: None,
        })
        .taken
    );
}

#[test]
fn unreachable_disconnected_and_timeout_are_cuts_others_are_not() {
    for code in [
        crate::dial::remote_ask::UNREACHABLE,
        cmd_wire::DISCONNECTED,
        cmd_wire::TIMEOUT,
    ] {
        assert!(rebuff_of(Said::new(code, "x".to_string())).cut, "{code}");
    }
    let r = rebuff_of(Said::new("refused", "不许".to_string()));
    assert!(!r.cut);
    assert_eq!(r.failed.code, "refused");
    assert_eq!(r.failed.said, "不许");
}

#[test]
fn a_far_files_batch_line_reaches_only_the_ear_of_its_machine_and_ticket() {
    use cmd_wire::frame::{Frame, Relayed};
    let got = Arc::new(StdMutex::new(Vec::<u64>::new()));
    let g = got.clone();
    let _ear = Live.listen(
        &Machine::named("box9"),
        "t-far-1-r",
        Arc::new(move |f: &FilesBatch| g.lock().unwrap().push(f.done)),
    );
    let line = |ticket: &str, done: u64| {
        let f: Frame = Frame::FilesBatch(FilesBatch {
            ticket: ticket.into(),
            done,
            total: 4,
            current: None,
            bytes_done: None,
            bytes_total: None,
            left_text: None,
            dress: None,
        });
        serde_json::to_string(&f).unwrap()
    };
    far_ears::seen(&Relayed::Line {
        machine: "box9".into(),
        line: line("t-far-1-r", 2),
    });
    far_ears::seen(&Relayed::Line {
        machine: "other".into(),
        line: line("t-far-1-r", 3),
    });
    far_ears::seen(&Relayed::Line {
        machine: "box9".into(),
        line: line("t-far-2-r", 4),
    });
    assert_eq!(*got.lock().unwrap(), vec![2]);
}

/// 正摆着同名那一问时撤 ⇒ 当取消答，一项都没做、不再问那台。
#[tokio::test]
async fn stopping_while_asking_drops_the_batch() {
    let t = "t-stop-ask-1";
    let job = copy_job(&["n.md"]);
    let plan = plan_of(&job).unwrap();
    let conflicts = batch_core::local_clashes(&plan.names, &plan.names, false);
    let far = far(vec![exists(conflicts)]);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    until(&mut rx, asking).await;
    assert!(batch_book::stop(t));
    let out = go.await.unwrap().unwrap();
    assert_eq!(out.end, BatchEnd::Dropped);
    assert_eq!(far.asked.lock().unwrap().len(), 1);
}

/// 断着、等那台连回来时撤 ⇒ 不再等、不再同票问那台，照撤了收场。
#[tokio::test]
async fn stopping_while_cut_ends_without_asking_again() {
    let t = "t-stop-cut-1";
    let job = delete_job(Machine::named("devbox"), &["a.txt"]);
    let f = Far {
        never_up: true,
        ..Far::default()
    };
    *f.answers.lock().unwrap() = vec![Ans::Now(Err(Rebuff {
        failed: Failed::local("cut".into()),
        cut: true,
    }))]
    .into();
    let far = Arc::new(f);
    let (mut rx, _ear) = frames(t);
    let go = tokio::spawn(run(
        req(t, job),
        Arc::new(Stand(far.clone())),
        Tz::default(),
    ));
    until(&mut rx, |f| {
        f.dress.as_ref().is_some_and(|d| d.cut.is_some())
    })
    .await;
    assert!(batch_book::stop(t));
    let out = go.await.unwrap().unwrap();
    match out.end {
        BatchEnd::Failed { failed } => assert_eq!(failed.code, cmd_wire::CANCELLED),
        other => panic!("该是撤了收场：{other:?}"),
    }
    assert_eq!(far.asked.lock().unwrap().len(), 1);
    assert_eq!(*far.stops.lock().unwrap(), vec![inner_ticket(t)]);
}

/// 两台之间搬那一组：在本机问（本机后端自己做）、等连回来照远的那一台；下载 · 上传 · 复制到另一台各一种动词，标题里「到哪」照落点。
#[test]
fn a_transfer_is_asked_here_and_titled_by_its_direction() {
    use cmd_wire::files::transfer::{CopyFrom, TransferCopyReq};
    let far = Machine::named("box");
    let req = |from: Machine, to: Machine, name: Option<&str>| TransferCopyReq {
        from,
        to,
        items: vec![CopyFrom {
            path: WirePath::from("/src/a.txt"),
            name: name.map(WirePath::from),
        }],
        to_dir: WirePath::from("/dst"),
        on_exists: None,
        decide: None,
        ticket: Some("must-be-dropped".into()),
    };
    let job = |r: TransferCopyReq| BatchJob {
        machine: far.clone(),
        order: BatchOrder::TransferCopy(r),
    };

    let down = job(req(far.clone(), Machine::local(), Some("b.txt")));
    assert_eq!(ask_at(&down), Machine::local());
    let p = plan_of(&down).unwrap();
    assert_eq!(p.verb, Verb::Download);
    assert_eq!(p.cmd, "transfer-copy");
    assert_eq!(p.names, vec!["b.txt".to_string()]);
    assert_eq!(p.into.as_deref(), Some("/dst/b.txt"));
    assert_eq!(p.machine, far.to_string());
    assert!(p.args.get("ticket").is_none(), "票由这里换成派生票");

    let up = plan_of(&job(req(Machine::local(), far.clone(), None))).unwrap();
    assert_eq!((up.verb, up.into.as_deref()), (Verb::Upload, Some("/dst")));
    assert_eq!(up.names, vec!["a.txt".to_string()]);

    let other = Machine::named("other");
    let across = plan_of(&job(req(far.clone(), other.clone(), None))).unwrap();
    assert_eq!(across.verb, Verb::Copy);
    assert_eq!(
        across.into,
        Some(format!("{}:/dst", copy_core::machine_word(&other)))
    );

    // 重试那一组拼得回同一种入参。
    assert_eq!(
        job_of(&far, &across),
        Some(job(TransferCopyReq {
            ticket: None,
            ..req(far.clone(), other, None)
        }))
    );
    // 同一台上那三条照旧在 `machine` 那台问。
    let del = BatchJob {
        machine: far.clone(),
        order: BatchOrder::FilesDelete(cmd_wire::files::FilesDeleteReq {
            root: WirePath::from("/r"),
            items: vec![],
            ticket: None,
        }),
    };
    assert_eq!(ask_at(&del), far);
}
