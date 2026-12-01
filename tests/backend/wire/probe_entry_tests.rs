//! 只问新旧那一档在入口那一层（`handshake_one`）：壳探本机口那样递一行带 `probe` 的 attach 行 ⇒ 回一行回话（带新旧、不压）就关，
//! 不交给接流那一路。客户数（「最后一个客户走了就退」）与闲多久退的计时只在接流那一路（`attached` 那一头）上动 ⇒
//! 这一问之后两样都没动：常驻不因它退，闲计时不被往后推。收场触发成立（拒新流）时也照答。

// 一对真套接字（`own_chan::Stream::pair` 只在 unix 上有）：Windows 上整份不编。
#![cfg(unix)]

use super::*;
use cmd_wire::attach::{AttachLine, AttachReply};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// 对端那一形（另一版的构建身份）。
const MINE: &str = "p00a-probe";

type Rd = BufReader<tokio::io::ReadHalf<own_chan::Stream>>;

/// 起一趟握手、递一行；回 `(读半边, 握手那一下, 接流那一路的收端, 写半边)`（写半边留着：不让对端先关）。
async fn start(
    line: &str,
    refuse: Option<String>,
) -> (
    Rd,
    tokio::task::JoinHandle<()>,
    tokio::sync::mpsc::Receiver<Attached>,
    tokio::io::WriteHalf<own_chan::Stream>,
) {
    let (ours, theirs) = own_chan::Stream::pair().expect("开一对套接字");
    let (tx, rx) = tokio::sync::mpsc::channel::<Attached>(1);
    let hello = Frame::Hello(wire::Hello {
        build_id: BUILD_ID.to_string(),
        ..Default::default()
    });
    let task = tokio::spawn(handshake_one(
        ours,
        hello,
        tx,
        crate::platform::fs::Own::for_tests(),
        refuse,
    ));
    let (r, mut w) = tokio::io::split(theirs);
    w.write_all(line.as_bytes()).await.unwrap();
    (BufReader::new(r), task, rx, w)
}

/// 读一行（期限内）；读到头 ⇒ 空串。
async fn next_line(r: &mut Rd) -> String {
    let mut l = String::new();
    tokio::time::timeout(guard_core::wall::CEILING, r.read_line(&mut l))
        .await
        .expect("等一行超时")
        .expect("读一行");
    l
}

/// 递一行带 `probe` 的，读 hello 与回话；回 `(回话那一行, 之后读到头没有, 接流那一路收到了没有)`。
async fn probe(deflate: bool, refuse: Option<String>) -> (String, bool, bool) {
    let line = AttachLine {
        mine: Some(MINE.to_string()),
        probe: true,
        deflate,
        ..Default::default()
    }
    .line();
    let (mut r, task, mut rx, _w) = start(&line, refuse).await;
    let hello = next_line(&mut r).await;
    assert!(hello.contains("\"hello\""), "第一行是 hello：{hello:?}");
    let reply = next_line(&mut r).await;
    let closed = next_line(&mut r).await.is_empty();
    tokio::time::timeout(guard_core::wall::CEILING, task)
        .await
        .expect("握手那一下收了")
        .unwrap();
    (reply.trim_end().to_string(), closed, rx.try_recv().is_ok())
}

/// ★ 只问新旧：回话带这一版相对 `mine` 的新旧（要了 deflate 也不认），之后就关；接流那一路一条都没收到。
#[tokio::test]
async fn a_probe_is_answered_and_closed_without_becoming_a_stream_client() {
    for deflate in [false, true] {
        let (reply, closed, streamed) = probe(deflate, None).await;
        assert_eq!(
            AttachReply::of(&reply),
            Some(AttachReply::Ok {
                relation: Some(deploy_contract::build_relation(BUILD_ID, MINE)),
                deflate: false,
            }),
            "回话：{reply:?}"
        );
        assert!(closed, "回完就关");
        assert!(!streamed, "只问新旧的那一条不进客户数、不推闲计时");
    }
}

/// ★ 收场触发成立（拒新流）时只问新旧照答：它不是一条流。
#[tokio::test]
async fn a_probe_is_answered_even_while_new_streams_are_refused() {
    let (reply, closed, streamed) = probe(false, Some("winding-down".to_string())).await;
    assert!(
        matches!(
            AttachReply::of(&reply),
            Some(AttachReply::Ok {
                relation: Some(_),
                ..
            })
        ),
        "回话：{reply:?}"
    );
    assert!(closed, "回完就关");
    assert!(!streamed, "不进接流那一路");
}

/// 正控：不带 `probe` 的同一行照旧交给接流那一路。
#[tokio::test]
async fn the_same_line_without_probe_still_becomes_a_stream() {
    let line = AttachLine {
        mine: Some(MINE.to_string()),
        ..Default::default()
    }
    .line();
    let (mut r, task, mut rx, _w) = start(&line, None).await;
    next_line(&mut r).await;
    next_line(&mut r).await;
    tokio::time::timeout(guard_core::wall::CEILING, task)
        .await
        .expect("握手那一下收了")
        .unwrap();
    assert!(rx.try_recv().is_ok(), "不带 probe 的照旧接成流");
}
