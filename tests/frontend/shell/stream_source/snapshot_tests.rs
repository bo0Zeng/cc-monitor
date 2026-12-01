use super::*;

// 「快照那一行计不计号」那一条随函数删了：后端只交可计行，口径只住后端 `observe::lines::counts`。

/// 队列语义：sid 幂等、priority 优先出队、撤销作废在途那一趟、close 后排队项作废、pop 回 None。
#[tokio::test]
async fn snapshot_queue_priority_idempotent_and_close() {
    fn item(sid: &str, path: &str) -> SnapshotItem {
        SnapshotItem {
            sid: sid.into(),
            path: path.into(),
            expected_lines: None,
        }
    }
    let q = SnapshotQueue::new();
    q.push(item("s1", "/p1"));
    q.push(item("s2", "/p2"));
    q.push(item("s3", "/p3"));
    q.push(item("s2", "/p2-dup")); // 幂等：不重拉
                                   // priority=s2 → 先出 s2
    let got = q.pop(Some("s2".into())).await.unwrap();
    assert_eq!((got.sid.as_str(), got.path.as_str()), ("s2", "/p2"));
    // priority 不在队 → FIFO
    let got = q.pop(Some("nope".into())).await.unwrap();
    assert_eq!(got.sid, "s1");
    // Batch8 审计 D-B1：cancel 摘排队项、作废在途那一趟的代号；可重入队
    let s3 = q.pop(None).await.unwrap();
    assert!(!q.is_cancelled(&s3), "没撤销的在途那一趟不算作废");
    q.cancel("s3");
    assert!(q.is_cancelled(&s3), "cancel 后 inflight 检查命中");
    q.push(item("s3", "/p3-again")); // removed→re-added：发新代号、重新入队
    assert!(q.is_cancelled(&s3), "重新宣告之后旧那一趟仍作废");
    let again = q.pop(None).await.unwrap();
    assert_eq!(again.path, "/p3-again");
    assert!(!q.is_cancelled(&again), "重新宣告的那一趟不作废");
    // Batch8 审计 D-B1：close 立即作废排队项（不清账）
    q.push(item("s4", "/p4"));
    q.close();
    assert!(q.pop(None).await.is_none(), "close 后排队项作废");
    assert!(
        q.is_cancelled(&again),
        "close 后 inflight 检查也命中（作废）"
    );
}

/// 经队列排上一趟（发代号）再出队：在途那一趟只从这里来。
async fn trip_of(q: &SnapshotQueue, item: SnapshotItem) -> SnapshotTrip {
    q.push(item);
    q.pop(None).await.expect("刚排上的那一趟")
}

/// close 唤醒等待中的 pop（分发器不悬挂）。
#[tokio::test]
async fn snapshot_queue_close_wakes_waiting_pop() {
    let q = SnapshotQueue::new();
    let q2 = q.clone();
    let waiter = tokio::spawn(async move { q2.pop(None).await });
    // 单线程运行时：让一拍 ⇒ 它跑到 `pop` 里停住（没东西可取）；没停住就不是在测「唤醒」。
    tokio::task::yield_now().await;
    assert!(!waiter.is_finished(), "空队列上的 pop 没停住");
    q.close();
    assert!(tokio::time::timeout(guard_core::wall::CEILING, waiter)
        .await
        .expect("pop 必须被 close 唤醒")
        .unwrap()
        .is_none());
}

/// 两处接线：分发器出队后只拉在看的（名单从 `EventReplay::watched` 来，与 `stream_watch` 交给名单台的同一份；名单从空开始 ⇒ 冷起一份不拉）；
/// 总循环拿到那台的名单就作废名单外的续点（`snapshot_resume::keep_only`）。哪一句被删，这一条红。
#[test]
fn the_dispatcher_and_the_watch_loop_use_the_watched_list() {
    let snapshot = guard_core::production_code(include_str!(
        "../../../../src/frontend/shell/src/stream_source/snapshot.rs"
    ));
    guard_core::find_pinned(
        &snapshot,
        "if !replay.watched(&origin).contains(&item.sid) {",
    )
    .unwrap_or_else(|e| panic!("分发器没按名单拉：{e}"));
    let watch = guard_core::production_code(include_str!(
        "../../../../src/frontend/shell/src/stream_watch.rs"
    ));
    guard_core::find_pinned(&watch, "crate::snapshot_resume::keep_only(&origin, &want);")
        .unwrap_or_else(|e| panic!("名单外的续点没作废：{e}"));
}

/// ★ 每个会话的补历史边界：宣告时那台说的行数 L（`session_added.lines`）以前的是补历史；快照读到 L 以后的
/// 是宣告之后才写进来的（实时那条流也会交它，谁先到算谁），不是补历史。L 不知道 ⇒ 快照里的都算补历史（宁可不跟）。
#[test]
fn snapshot_lines_before_the_announced_count_are_catch_up_and_later_ones_are_live() {
    assert!(catch_up_at(Some(10), 0));
    assert!(catch_up_at(Some(10), 9));
    assert!(!catch_up_at(Some(10), 10));
    assert!(!catch_up_at(Some(10), 11));
    assert!(catch_up_at(None, 12345));
}

/// **快照在途电平那把锁与会话流的锁只许一个先后**：电平变的那一刻持着 [`SNAPSHOT_INFLIGHT`] 交给会话流（要 replay 的锁，
/// [`snapshot_inflight_change`]）⇒ 反过来那一向不许有 —— 持着 replay 的锁的那几条路（登记一条只跟一个会话的订阅 · 就绪点）不许再要电平锁。
/// 起因：截图台架偶发「一个 tab 都不来 / 少一个 / 收场等到上限」，抓栈是这一对互等（主线程在 `subscribe` 里持 replay 的锁等电平锁，
/// 交电平的那条线程持电平锁等 replay 的锁），之后整条会话流与帧命令一起停住；产品里是独立窗口开窗 / F5 撞上一份旁路快照开始或收尾，整个窗口永远不再动。
/// 判法：本线程持着电平锁（同交电平那一刻），另一条线程登记 ＋ 过就绪点，必须不等这把锁就做完。
#[test]
fn subscribing_and_the_ready_point_never_wait_for_the_inflight_level_lock() {
    struct Quiet;
    impl crate::event_replay::ItemSink for Quiet {
        fn deliver(&self, _: &str, _: u64, _: Vec<crate::chan::wire::Item>) {}
    }
    let replay = Arc::new(EventReplay::new());
    replay.attach_sink(Arc::new(Quiet));
    let held = SNAPSHOT_INFLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    let (tx, rx) = std::sync::mpsc::channel();
    let r = replay.clone();
    let worker = std::thread::spawn(move || {
        let local = crate::origin::Origin::local();
        r.subscribe("viewer", 1, &local, "session-lines/s1", None, 8);
        tx.send("登记一条只跟一个会话的订阅").ok();
        r.subscribe("main", 2, &local, "session-lines", None, 8);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("起一个单线程运行时")
            .block_on(r.ready_point(None));
        tx.send("过就绪点").ok();
    });
    let mut done = Vec::new();
    while done.len() < 2 {
        match rx.recv_timeout(guard_core::wall::CEILING) {
            Ok(step) => done.push(step),
            Err(_) => break,
        }
    }
    drop(held);
    worker.join().expect("登记 / 就绪点那条线程没崩");
    assert_eq!(
        done,
        vec!["登记一条只跟一个会话的订阅", "过就绪点"],
        "持着快照在途电平锁的时候，登记 / 就绪点卡住了（要的是 replay 锁 → 电平锁，与交电平那一向相反：两条线程会互等卡死）"
    );
}

/// 一个真 `InboundClient` 接一根内存双工管子、登记在 `<local>` 名下（本机后端那条通道；调用方先拿 `local_origin_test_lock`）；
/// 对端（本机后端）由用例扮演。问别的台也是这一条：信封带那台的名字。
fn local_peer() -> (
    Arc<crate::inbound_client::InboundClient>,
    tokio::io::BufReader<tokio::io::DuplexStream>,
) {
    let (mine, theirs) = tokio::io::duplex(64 * 1024);
    let hello = crate::inbound_client::witness_of(&crate::frame_fixtures::our_hello(&[
        "history-tail",
        "history-read",
    ]))
    .expect("是 Hello 帧");
    let client = crate::inbound_client::park(mine).into_client(hello);
    crate::inbound_client::register(client.clone());
    (client, tokio::io::BufReader::new(theirs))
}

/// 对端收到的下一行请求；`within` 内没有 ⇒ `None`。
async fn next_ask(
    peer: &mut tokio::io::BufReader<tokio::io::DuplexStream>,
    within: std::time::Duration,
) -> Option<serde_json::Value> {
    use tokio::io::AsyncBufReadExt;
    let mut line = String::new();
    match tokio::time::timeout(within, peer.read_line(&mut line)).await {
        Ok(Ok(n)) if n > 0 => Some(serde_json::from_str(line.trim_end()).expect("请求行是 JSON")),
        _ => None,
    }
}

/// 后端回的那一份 `history-tail`：尾段两行、一页读完。
fn tail_reply(how: &str, from: u64) -> serde_json::Value {
    serde_json::json!({
        "total": from + 2, "tail_from": from, "split_at": 100, "end": 120,
        "how": how, "from": from,
        "rows": [{"end": 110, "hash": 1}, {"end": 120, "hash": 2}],
        "next": 120, "eof": true,
        "held": {"path": "/p/s.jsonl", "next": from + 2, "next_byte": 120, "mark": "100-120-0"},
    })
}

/// 跑一次快照、扮演后端：第一问照 `reply` 答、之后再有一问就记下来（不答）。回（第一问、多出来的那一问、结果）。
async fn one_snapshot(
    origin: &str,
    sid: &str,
    reply: serde_json::Value,
) -> (
    serde_json::Value,
    Option<serde_json::Value>,
    Result<u64, String>,
) {
    let _g = crate::inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_peer();
    let q = SnapshotQueue::new();
    let replay = Arc::new(EventReplay::new());
    let trip = trip_of(
        &q,
        SnapshotItem {
            sid: sid.to_string(),
            path: "/p/s.jsonl".to_string(),
            expected_lines: None,
        },
    )
    .await;
    let host = origin.to_string();
    let run = tokio::spawn(async move {
        fetch_snapshot(&q, &trip, &host, &replay)
            .await
            .map(|o| match o {
                FetchOutcome::Done(n) => n,
                FetchOutcome::Cancelled => u64::MAX,
            })
    });
    let first = next_ask(&mut peer, guard_core::wall::CEILING)
        .await
        .expect("一问都没发");
    assert_eq!(
        first["machine"], origin,
        "快照问那台没经本机后端转（信封里没带那台的名字）：{first}"
    );
    client.route_reply(
        first["id"].as_str().expect("id"),
        true,
        None,
        None,
        None,
        Some(reply),
    );
    let extra = next_ask(&mut peer, std::time::Duration::from_millis(300)).await;
    if extra.is_some() {
        run.abort();
        crate::inbound_client::unregister(&client);
        return (first, extra, Err("多问了一趟".into()));
    }
    let out = run.await.expect("快照那一趟崩了");
    crate::inbound_client::unregister(&client);
    (first, extra, out)
}

/// ★ 冷连上（手上没有续点）一个会话只发 **1** 条命令：`history-tail` 连第一页正文一起回。
#[tokio::test]
async fn a_cold_snapshot_asks_once() {
    let (first, extra, out) = one_snapshot("frame3-cold", "s-cold", tail_reply("tail", 7)).await;
    assert_eq!(first["cmd"], "history-tail");
    assert_eq!(extra.map(|e| e["cmd"].clone()), None, "冷连上多问了一趟");
    assert_eq!(out, Ok(2));
}

/// ★ 断线重连、手上有那台上一次给的那一份 ⇒ 原样交回去，一个会话只发 **1** 条命令（不另问图、不另读一行核对）；
/// 做完存后端新给的那一份。
#[tokio::test]
async fn a_resumed_snapshot_hands_back_what_it_holds_and_asks_once() {
    let origin = crate::origin::Origin::named("frame3-resume");
    let held = cmd_wire::sessions::session::Held {
        path: "/p/s.jsonl".into(),
        next: 7,
        next_byte: 100,
        mark: "40-100-0".into(),
    };
    crate::snapshot_resume::note_done(&origin, "s-resume", held.clone());
    let (first, extra, out) =
        one_snapshot(&origin.to_string(), "s-resume", tail_reply("resume", 7)).await;
    assert_eq!(first["cmd"], "history-tail");
    assert_eq!(
        first["args"]["held"],
        serde_json::to_value(&held).unwrap(),
        "手上那一份没原样交回"
    );
    assert_eq!(extra.map(|e| e["cmd"].clone()), None, "续传多问了一趟");
    assert_eq!(out, Ok(2));
    assert_eq!(
        crate::snapshot_resume::cursor_of(&origin, "s-resume").map(|h| (h.next, h.next_byte)),
        Some((9, 120))
    );
    crate::snapshot_resume::forget(&origin, "s-resume");
}

/// 一个在看的会话的快照排队项。
fn watched_item(sid: &str, expected_lines: Option<u64>) -> SnapshotItem {
    SnapshotItem {
        sid: sid.to_string(),
        path: format!("/p/{sid}.jsonl"),
        expected_lines,
    }
}

/// 照 `reply` 答对端收到的那一问。
fn answer(
    client: &crate::inbound_client::InboundClient,
    ask: &serde_json::Value,
    reply: serde_json::Value,
) {
    client.route_reply(
        ask["id"].as_str().expect("id"),
        true,
        None,
        None,
        None,
        Some(reply),
    );
}

/// ★ 同时在途的快照恰为 2：宣告五个在看的会话，后端一个都不答 ⇒ 只到两问、第三问不来；之后每答掉一趟补上一趟，任何时刻都不过 2。
#[tokio::test]
async fn at_most_two_snapshots_are_in_flight_and_two_do_run_together() {
    let _g = crate::inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_peer();
    let host = "snap-peak";
    let q = SnapshotQueue::new();
    let replay = Arc::new(EventReplay::new());
    let sids = ["k1", "k2", "k3", "k4", "k5"];
    replay.set_main_watch(sids.iter().map(|s| (host.to_string(), s.to_string())));
    for s in sids {
        q.push(watched_item(s, None));
    }
    let dispatcher = tokio::spawn(snapshot_dispatcher(
        q.clone(),
        replay.clone(),
        host.to_string(),
    ));
    let mut open = Vec::new();
    for _ in 0..2 {
        open.push(
            next_ask(&mut peer, guard_core::wall::CEILING)
                .await
                .expect("两个会话都排着，却不到两趟同时在途"),
        );
    }
    assert!(
        next_ask(&mut peer, std::time::Duration::from_millis(300))
            .await
            .is_none(),
        "两趟在途、一个都没答，又起了第三趟"
    );
    let mut done = 0;
    while let Some(a) = (!open.is_empty()).then(|| open.remove(0)) {
        answer(&client, &a, tail_reply("tail", 0));
        done += 1;
        while let Some(n) = next_ask(&mut peer, std::time::Duration::from_millis(300)).await {
            open.push(n);
            assert!(open.len() <= 2, "同时在途过了 2：{}", open.len());
        }
    }
    assert_eq!(done, sids.len(), "排着的会话没都拉到");
    q.close();
    dispatcher.await.expect("分发器崩了");
    crate::inbound_client::unregister(&client);
    let origin = crate::origin::Origin::named(host);
    for s in sids {
        crate::snapshot_resume::forget(&origin, s);
    }
}

/// ★ 后端那一份比预读完成那一帧说的行数（`session_primed.lines`）少 ⇒ 隔一下恰好重拉一次；再不上才告诉界面那一句（`HistoryUnfetched`），且只说一次。
#[tokio::test]
async fn a_short_snapshot_is_refetched_exactly_once_then_told() {
    let _g = crate::inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_peer();
    let host = "snap-short";
    let q = SnapshotQueue::new();
    let replay = Arc::new(EventReplay::new());
    // 预读那一帧说 10 行，后端两次都只给到 2 行。
    let trip = trip_of(&q, watched_item("short-1", Some(10))).await;
    let mut asks = 0;
    let told = crate::ui_error::tests::during_async(async {
        let run = snapshot_one(&q, &trip, host, &replay);
        tokio::pin!(run);
        loop {
            tokio::select! {
                () = &mut run => break,
                ask = next_ask(&mut peer, guard_core::wall::CEILING) => {
                    let ask = ask.expect("快照那一趟停住了：既没再问、也没收尾");
                    assert_eq!(ask["cmd"], "history-tail");
                    asks += 1;
                    answer(&client, &ask, tail_reply("tail", 0));
                }
            }
        }
    })
    .await;
    crate::inbound_client::unregister(&client);
    assert_eq!(asks, 2, "行数核不上：应恰好重拉一次（一共两问）");
    let said: Vec<&str> = told.iter().filter_map(|e| e["said"].as_str()).collect();
    assert_eq!(
        said,
        vec![copy_core::copy_text("rsSshSource.snapshot.failed", &[("sid", "short-1")]).as_str()],
        "两次都核不上：应告诉界面那一句、只一次"
    );
    assert_eq!(
        crate::snapshot_resume::cursor_of(&crate::origin::Origin::named(host), "short-1"),
        None,
        "核不上的那一份不许立续点"
    );
}

/// ★ 撤销之后在途那一趟回来的结果不交管线：那一问问出去之后会话离开（`cancel`）或连接断了（`close`），回话到了也算取消，
/// 行不进留存、不立续点；会话离开之后同一会话又被宣告（新的一趟排上了），旧那一趟回来的照样作废。
/// 正控：不撤销的同一趟，行进了留存、续点立了（量得到才说明前几样不是空判）。
#[tokio::test]
async fn a_cancelled_snapshot_hands_nothing_to_the_pipeline() {
    for (trigger, sid) in [
        ("不撤销", "kept-0"),
        ("会话离开", "gone-1"),
        ("连接断了", "gone-2"),
        ("离开后又宣告", "back-3"),
    ] {
        let _g = crate::inbound_client::local_origin_test_lock();
        let (client, mut peer) = local_peer();
        let host = "snap-cancel";
        let origin = crate::origin::Origin::named(host);
        let q = SnapshotQueue::new();
        let replay = Arc::new(EventReplay::new());
        let trip = trip_of(&q, watched_item(sid, None)).await;
        let run = {
            let (q, replay) = (q.clone(), replay.clone());
            tokio::spawn(async move {
                match fetch_snapshot(&q, &trip, host, &replay).await {
                    Ok(FetchOutcome::Done(n)) => Ok(Some(n)),
                    Ok(FetchOutcome::Cancelled) => Ok(None),
                    Err(e) => Err(e),
                }
            })
        };
        let ask = next_ask(&mut peer, guard_core::wall::CEILING)
            .await
            .expect("一问都没发");
        match trigger {
            "会话离开" => q.cancel(sid),
            "连接断了" => q.close(),
            "离开后又宣告" => {
                q.cancel(sid);
                q.push(watched_item(sid, None));
            }
            _ => {}
        }
        // 两行都进界面（带成品）：交了管线就进留存。
        let mut reply = tail_reply("tail", 0);
        for row in reply["rows"].as_array_mut().expect("rows") {
            row["record"] = serde_json::json!({"t": "r"});
            row["cwd"] = serde_json::json!("/w");
        }
        answer(&client, &ask, reply);
        let out = run.await.expect("快照那一趟崩了");
        crate::inbound_client::unregister(&client);
        let landed = (
            out,
            replay.kept(&origin).contains(sid),
            crate::snapshot_resume::cursor_of(&origin, sid).is_some(),
        );
        crate::snapshot_resume::forget(&origin, sid);
        if trigger == "不撤销" {
            assert_eq!(
                landed,
                (Ok(Some(2)), true, true),
                "正控：不撤销的那一趟没落进留存 / 没立续点"
            );
        } else {
            assert_eq!(
                landed,
                (Ok(None), false, false),
                "{trigger}之后那一趟（结果 · 进了留存 · 立了续点）"
            );
        }
    }
}

/// ★ 作废了的那一趟连「文件变了」那一格也不交：会话先落过一趟快照（留存里有它），再排一趟、问出去之后会话离开、又被宣告，
/// 旧那一趟的回话说「被改写了」（`rewritten`）⇒ 不交那一格（交了界面就丢掉这个会话的留存、整份重来）、行不交、续点不立。
#[tokio::test]
async fn a_cancelled_snapshot_tells_no_file_change() {
    let _g = crate::inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_peer();
    let host = "snap-cancel-notice";
    let sid = "notice-1";
    let origin = crate::origin::Origin::named(host);
    let q = SnapshotQueue::new();
    let replay = Arc::new(EventReplay::new());
    // 带成品的两行：交了管线就进留存。
    let landing = |how: &str| {
        let mut reply = tail_reply(how, 0);
        for row in reply["rows"].as_array_mut().expect("rows") {
            row["record"] = serde_json::json!({"t": "r"});
            row["cwd"] = serde_json::json!("/w");
        }
        reply
    };
    let fetch = |trip: SnapshotTrip| {
        let (q, replay) = (q.clone(), replay.clone());
        tokio::spawn(async move {
            match fetch_snapshot(&q, &trip, host, &replay).await {
                Ok(FetchOutcome::Done(n)) => Ok(Some(n)),
                Ok(FetchOutcome::Cancelled) => Ok(None),
                Err(e) => Err(e),
            }
        })
    };
    let first = fetch(trip_of(&q, watched_item(sid, None)).await);
    let ask = next_ask(&mut peer, guard_core::wall::CEILING)
        .await
        .expect("头一趟一问都没发");
    answer(&client, &ask, landing("tail"));
    assert_eq!(first.await.expect("头一趟崩了"), Ok(Some(2)));
    assert!(replay.kept(&origin).contains(sid), "量具：头一趟该落进留存");
    crate::snapshot_resume::forget(&origin, sid);
    q.cancel(sid);
    let old = fetch(trip_of(&q, watched_item(sid, None)).await);
    let ask = next_ask(&mut peer, guard_core::wall::CEILING)
        .await
        .expect("第二趟一问都没发");
    q.cancel(sid);
    q.push(watched_item(sid, None));
    answer(&client, &ask, landing("rewritten"));
    let out = old.await.expect("旧那一趟崩了");
    crate::inbound_client::unregister(&client);
    let landed = (
        out,
        replay.kept(&origin).contains(sid),
        crate::snapshot_resume::cursor_of(&origin, sid).is_some(),
    );
    crate::snapshot_resume::forget(&origin, sid);
    assert_eq!(
        landed,
        (Ok(None), true, false),
        "作废了的那一趟（结果 · 留存还在 · 立了续点）：交了「被改写了」那一格，留存就被丢了"
    );
}
