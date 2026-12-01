//! 入方向替一条命令握着的两样：带票那几条听进度的那一位（跟着处理器活到它答完）· 转给别台那一问撤不撤得动（照两边同一张表）。

use super::*;
use serde_json::json;
use std::time::Duration;

/// 等一帧的看门狗：只挡「永远等不到」，不判快慢 —— 全仓兜底的那一个数。
const HANG: Duration = guard_core::wall::CEILING;

fn asked(id: &str, cmd: &str, args: serde_json::Value) -> Request {
    Request {
        id: id.to_string(),
        cmd: cmd.to_string(),
        args,
        ..Default::default()
    }
}

/// 一个等放行才答的处理器（异步档）。
fn held_async(go: tokio::sync::oneshot::Receiver<()>) -> crate::wire::spec::DataHandler {
    Box::new(move |_r| {
        Box::pin(async move {
            go.await.ok();
            Ok(cmd_wire::frame::Answer::default())
        })
    })
}

/// 02-B1：`files-batch-run` 登记在异步档。带票来问 ⇒ 跑着的时候那张票的进度推得到本连接；答完就不再听。
#[tokio::test]
async fn a_ticketed_async_command_hears_its_progress_until_it_answers() {
    let ticket = "p391-hold-async";
    let (tx, mut rx) = mpsc::channel::<Frame>(16);
    let (go_tx, go_rx) = tokio::sync::oneshot::channel::<()>();
    let d = listened(
        asked("b1", "files-batch-run", json!({ "ticket": ticket })),
        &tx,
        move |req| Disposition::SpawnData(req, held_async(go_rx)),
    );
    let Disposition::SpawnData(req, run) = d else {
        panic!("异步档该原样交回异步档");
    };
    let task = tokio::spawn(run(req));
    // 那一组在处理器里才记上（同生产：本机后端代跑那一组在处理器里 `enroll`）。
    let job = crate::common::batch_book::enroll(ticket, 3).expect("记上这一组");
    job.step(1, None);
    match tokio::time::timeout(HANG, rx.recv()).await {
        Ok(Some(Frame::FilesBatch(p))) => assert_eq!(p.done, 1, "{p:?}"),
        other => panic!("跑着的时候那张票的进度没推到本连接：{other:?}"),
    }
    go_tx.send(()).ok();
    task.await.expect("处理器跑完").expect("处理器答成");
    // 答完了：再报进度，本连接收不到；听的那一位放了 ⇒ 转发那一头也收场，通道随之关上。
    job.step(2, None);
    drop(tx);
    match tokio::time::timeout(HANG, rx.recv()).await {
        Ok(None) => {}
        other => panic!("答完之后还在听那张票：{other:?}"),
    }
}

/// 02-I6：点名别台的那一问，撤不动的（两边编进来的同一张 `UNCANCELLABLE`）被撤 ⇒ 回 `not_cancellable`、不在本地先回 `cancelled`，
/// 之后照样收到那一问的最终应答；撤得动的照旧回 `cancelled`。
#[tokio::test]
async fn a_forwarded_uncancellable_call_says_not_cancellable_and_still_answers() {
    let stuck = cmd_wire::shapes::UNCANCELLABLE
        .first()
        .copied()
        .expect("撤不动名单非空（空表本条空转）");
    let free = "ping";
    assert!(!cmd_wire::shapes::UNCANCELLABLE.contains(&free));

    let (tx, mut rx) = mpsc::channel::<Frame>(16);
    let running: Running = Arc::new(Mutex::new(HashMap::new()));
    let follows = crate::control::sessions::terminals::terminal_follow::Desk::new(tx.clone());
    let given = Given {
        watch: crate::stream::inbound::WatchDesk::new(|_| {
            tokio::sync::oneshot::channel::<Vec<crate::wire::WatchFrom>>().1
        }),
        own: crate::platform::fs::Own::for_tests(),
        via_attach: false,
    };
    let cancel = |target: &str| {
        format!(r#"{{"id":"c-{target}","cmd":"cancel","args":{{"target":"{target}"}}}}"#)
    };

    // 撤不动的那一问。
    let (go_tx, go_rx) = tokio::sync::oneshot::channel::<()>();
    forward_with(
        asked("far-stuck", stuck, json!({})),
        &tx,
        &running,
        move |_r| async move {
            go_rx.await.ok();
            Ok(cmd_wire::frame::Answer::default())
        },
    )
    .await;
    handle_line(
        cancel("far-stuck").as_bytes(),
        None,
        &tx,
        &running,
        &follows,
        &given,
        0,
    )
    .await;
    match rx.recv().await.expect("撤单有应答") {
        Frame::Reply(r) => {
            assert_eq!(r.id, "c-far-stuck");
            assert_eq!(r.code.as_deref(), Some("not_cancellable"), "{r:?}");
        }
        other => panic!("撤不动的那一问被本地撤了：{other:?}"),
    }
    assert!(
        lock(&running).contains_key("far-stuck"),
        "撤不动的那一问被摘了"
    );
    go_tx.send(()).ok();
    match tokio::time::timeout(HANG, rx.recv()).await {
        Ok(Some(Frame::Reply(r))) => assert!(r.id == "far-stuck" && r.ok, "{r:?}"),
        other => panic!("撤不动的那一问收不到最终应答：{other:?}"),
    }

    // 撤得动的那一问。
    forward_with(asked("far-free", free, json!({})), &tx, &running, |_r| {
        std::future::pending::<crate::wire::spec::Outcome>()
    })
    .await;
    handle_line(
        cancel("far-free").as_bytes(),
        None,
        &tx,
        &running,
        &follows,
        &given,
        0,
    )
    .await;
    match rx.recv().await.expect("撤单有帧") {
        Frame::Cancelled(c) => assert_eq!(c.id, "far-free"),
        other => panic!("撤得动的那一问没撤：{other:?}"),
    }
}
