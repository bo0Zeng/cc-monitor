/// ★ **事件分派不许有兜底臂**。
///
/// # 它钉的是一个「没人盯的前提」，不是一个缺陷
///
/// 本文件 87 条判据里，七个 `WatchEvent` 变体**每一个都被构造过** ——
/// 抽样时逐个数过（`Notify` 3 · `TmuxServerGone` 4 · `PidDied` 6 ·
/// `TmuxObserved` 4 · `TmuxProbeDue` 5 · `Poke` 5 · `Shutdown` 4）。
/// 而「加第八个变体时会不会被漏掉」靠的**不是**这些判据，
/// 是**编译器**：顶层分派是一条没有兜底臂的 `match`，少一个变体就编不过。
///
/// ⚠ 那是一个**前提**，而且今天没人盯着它：谁在那条 `match` 上加一条兜底臂，
/// 穷尽性当场消失，新变体从此被静默吞掉 —— 而**所有既有判据仍然全绿**
///（它们各测各的变体，没有一条会因为「多了一个没人处理的变体」而红）。
/// 本会话反复量到的正是这个形状：**一条纪律的成立依赖另一条，而那条依赖没人盯。**
///
/// ⇒ 本条只做一件事：钉住那条 `match` 里**没有兜底臂**。
#[test]
fn the_event_dispatch_has_no_catch_all_arm() {
    let prod = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    let anchor = "WatchEvent::Notify =>";
    let at = prod
        .find(anchor)
        .expect("找不到事件分派的锚点臂 —— 分派改形了，本条要跟着改");
    // 从锚点臂往后取到分派块结束：按缩进找同级臂，遇到缩进更浅的行即出块。
    let indent = prod[..at].rfind('\n').map_or(0, |k| at - k - 1);
    let mut arms: Vec<String> = Vec::new();
    for line in prod[at - indent..].lines() {
        let cur = line.len() - line.trim_start().len();
        if line.trim().is_empty() {
            continue;
        }
        if cur < indent {
            break;
        }
        if cur == indent {
            let head: String = line.trim_start().chars().take(24).collect();
            if head.starts_with("WatchEvent::") || head.starts_with('_') {
                arms.push(head);
            }
        }
    }
    // 抽取器自检：抠不到臂 ⇒ 下面那条会零命中地绿。
    assert!(
        arms.len() >= 6,
        "只抠到 {} 条分派臂（08-06 实测 7）—— 抽取坏了，本条此刻是空转的：{arms:?}",
        arms.len()
    );
    assert!(
        !arms.iter().any(|a| a.starts_with('_')),
        "事件分派里出现了兜底臂：{arms:?}\n\
             ⚠ 它一加上，`match` 的穷尽性就没了 —— 新增的 `WatchEvent` 变体会被**静默吞掉**，\n\
             而本文件既有的判据**不会有一条因此变红**（它们各测各的变体）。\n\
             backend 的判活全靠这七路信号；被吞掉的那一路不会报错，只会「什么都不发生」。\n\
             ⇒ 要新增变体就在这里显式处理它；确实无事可做也请写成具名臂加一句注释。"
    );
}
use super::test_support::{kind_of, pane_env_sleep_with_pidfile, pidfile_of};
use super::*;
use crate::wire::SessionFaceExt as _;
use std::time::Duration;

/// 等文件耳朵叫醒一次（[`fs_ears`]），回那一批路径；`wait` 里没叫醒 ⇒ `None`。
fn woke(
    erx: &std::sync::mpsc::Receiver<WatchEvent>,
    pending: &FsPending,
    wait: Duration,
) -> Option<Vec<PathBuf>> {
    match erx.recv_timeout(wait) {
        Ok(WatchEvent::Notify) => Some(pending.take()),
        _ => None,
    }
}

/// 文件事件不经计时器合并：名单从空变非空那一下叫醒一次；reader 取走之前再来的（同一条或别的）只并进名单、不另叫醒；
/// 取走之后再来的另叫醒。名单照到达先后、同一条只记一次。
#[test]
fn file_events_wake_the_reader_once_until_it_takes_the_pending_paths() {
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    let pending = std::sync::Arc::new(FsPending::default());
    let mut sink = FsSink {
        pending: pending.clone(),
        tx,
    };
    let ev = |p: &str| {
        Ok(
            notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                .add_path(PathBuf::from(p)),
        )
    };
    use notify::EventHandler as _;
    sink.handle_event(ev("/r/a.jsonl"));
    sink.handle_event(ev("/r/b.jsonl"));
    sink.handle_event(ev("/r/a.jsonl"));
    let wakes = |rx: &std::sync::mpsc::Receiver<WatchEvent>| {
        rx.try_iter()
            .filter(|e| matches!(e, WatchEvent::Notify))
            .count()
    };
    assert_eq!(wakes(&rx), 1, "名单没取走之前只该叫醒一次");
    assert_eq!(
        pending.take(),
        vec![PathBuf::from("/r/a.jsonl"), PathBuf::from("/r/b.jsonl")]
    );
    sink.handle_event(ev("/r/a.jsonl"));
    assert_eq!(wakes(&rx), 1, "取走之后再来的该另叫醒");
    assert_eq!(pending.take(), vec![PathBuf::from("/r/a.jsonl")]);
}

/// 耳朵溢出（notify 交一条带 Rescan 标、paths 为空的事件）或 notify 报错：这一阵漏了哪些说不清 ⇒ 各投一份整机的 `Resync`
/// （走「重新对齐」那一臂：耳朵重挂 · 对表 · 补读），不靠人去点。
#[test]
fn an_overflowed_or_failed_ear_asks_for_a_whole_resync() {
    use notify::EventHandler as _;
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    let pending = std::sync::Arc::new(FsPending::default());
    let mut sink = FsSink {
        pending: pending.clone(),
        tx,
    };
    let resyncs = |rx: &std::sync::mpsc::Receiver<WatchEvent>| {
        rx.try_iter()
            .filter(|e| matches!(e, WatchEvent::Resync { only: None, .. }))
            .count()
    };
    sink.handle_event(Ok(
        notify::Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan)
    ));
    assert_eq!(resyncs(&rx), 1, "溢出那一下没投整机对齐");
    pending.realign_begun();
    sink.handle_event(Err(notify::Error::generic("队列读坏了")));
    assert_eq!(resyncs(&rx), 1, "notify 报错没投整机对齐");
}

/// 一份整机对齐还没被 reader 接手之前再溢出 · 再报错不另投（对齐本身读盘引来的事件可能再溢出，不排成一串）；接手之后再来的另投一份。
#[test]
fn overflows_before_the_reader_takes_the_resync_ask_only_once() {
    use notify::EventHandler as _;
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    let pending = std::sync::Arc::new(FsPending::default());
    let mut sink = FsSink {
        pending: pending.clone(),
        tx,
    };
    let rescan =
        || Ok(notify::Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan));
    let resyncs = |rx: &std::sync::mpsc::Receiver<WatchEvent>| {
        rx.try_iter()
            .filter(|e| matches!(e, WatchEvent::Resync { only: None, .. }))
            .count()
    };
    sink.handle_event(rescan());
    sink.handle_event(rescan());
    sink.handle_event(Err(notify::Error::generic("队列读坏了")));
    assert_eq!(resyncs(&rx), 1, "reader 接手之前又投了整机对齐");
    pending.realign_begun();
    sink.handle_event(rescan());
    assert_eq!(resyncs(&rx), 1, "reader 接手之后再溢出，没另投");
}

impl FrameSink {
    /// 同夹具那一份发帧口（`FrameSink::new`），那条连接还要了这几个会话的主线外清单（`stream-watch.branch`）。
    pub(in crate::observe::watcher) fn wanting_branches(tx: FrameTx, sids: &[&str]) -> Self {
        let mut s = Self::new(tx);
        s.subs[0]
            .branching
            .extend(sids.iter().map(|x| x.to_string()));
        s
    }
}

/// 夹具那一份清单节点自上一次看过之后响没响（看过就算取走）。
fn list_rang(rx: &mut tokio::sync::watch::Receiver<u64>) -> bool {
    let r = rx.has_changed().expect("节点还在");
    rx.borrow_and_update();
    r
}

/// ★ 扇出去的帧说的事让清单里那一行变了 ⇒ 响清单的节点：记录长了（一行一行来，同一个会话只响一下）· 别的会话结束 ·
/// 记录被改写从头重读；与清单无关的帧（运行表）不响。
#[test]
fn frames_that_move_a_row_ring_the_list_node_once_per_session() {
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut list = sink.list.subscribe();
    let line = |seq: u64| {
        Frame::Line(crate::wire::Line {
            session_id: "a".into(),
            path: "/w/a.jsonl".into(),
            seq,
            record: None,
            cwd: None,
            byte_offset: 0,
            rid: None,
            cells: Vec::new(),
        })
    };
    sink.send(line(1));
    assert!(list_rang(&mut list), "记录长了一行 ⇒ 响");
    sink.send(line(2));
    sink.send(line(3));
    assert!(!list_rang(&mut list), "同一个会话还没答过清单 ⇒ 不再响");
    sink.send(Frame::session_left(
        "b".into(),
        crate::wire::Life::Ended,
        None,
        None,
    ));
    assert!(list_rang(&mut list), "别的会话结束了 ⇒ 响");
    sink.list.asked();
    sink.send(Frame::SessionFileReread(crate::wire::SessionFileReread {
        session_id: "a".into(),
        path: "/w/a.jsonl".into(),
        why: crate::wire::RereadWhy::Rewritten,
        lines: 0,
        said: Default::default(),
    }));
    assert!(list_rang(&mut list), "答过清单之后同一个会话再变 ⇒ 再响");
    sink.send(Frame::SessionRuns(crate::wire::SessionRuns {
        sid: "c".into(),
        ..Default::default()
    }));
    assert!(!list_rang(&mut list), "运行表与清单无关");
}

/// ★ 这台发出去的会话帧折进这台那一本（[`faces_here`]）：宣告之后的状态帧换上脸，`order` 是脸上那一格。
#[test]
fn frames_fanned_out_fold_into_the_book_read_by_faces_here() {
    const SID: &str = "faces-here-fold";
    let face = |activity| {
        crate::wire::SessionFace::of(crate::wire::Life::Live {
            activity,
            host: None,
        })
    };
    let idle = face(None);
    let needs = face(Some(crate::agents::SessionActivity::NeedsYou));
    assert_ne!(idle.order, needs.order, "两张脸的序要不同才看得出换没换");
    let mut sink = FrameSink::hub();
    let frame = |v: serde_json::Value| cmd_wire::frame::decode(&v.to_string()).expect("一帧");
    sink.send(frame(serde_json::json!({
        "kind": "session_added", "sid": SID, "agent_kind": "claude",
        "face": idle, "label": SID, "title": SID, "pid": 1,
    })));
    sink.send(frame(serde_json::json!({
        "kind": "session_status", "sid": SID, "face": needs, "label": SID, "title": SID,
    })));
    let book = faces_here().expect("起过发帧口 ⇒ 有那一本");
    let order = book
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .book()
        .face(SID)
        .map(|f| f.order);
    assert_eq!(order, Some(needs.order));
}

fn added_frame(sid: &str) -> Frame {
    let face = crate::wire::SessionFace::of(crate::wire::Life::Live {
        activity: None,
        host: None,
    });
    cmd_wire::frame::decode(
        &serde_json::json!({
            "kind": "session_added", "sid": sid, "agent_kind": "claude",
            "face": face, "label": sid, "title": sid, "pid": 1,
        })
        .to_string(),
    )
    .expect("一帧")
}

/// ★ 一条会话收场（发出 `session_left` 那一帧）⇒ 这台那一本里不再有它（同运行簿收场那一下摘）。
/// 用夹具那一份发帧口：生产那一份的会话账本会压住离开那一帧、等 tmux 观测裁过才放出来，放出来走的是同一个出口。
#[test]
fn a_session_that_left_is_gone_from_faces_here() {
    const SID: &str = "faces-here-left";
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    sink.send(added_frame(SID));
    assert!(
        sink.faces.lock().unwrap().book().face(SID).is_some(),
        "宣告了 ⇒ 在那一本里"
    );
    sink.send(Frame::session_left(
        SID.into(),
        crate::wire::Life::Ended,
        None,
        None,
    ));
    let b = sink.faces.lock().unwrap_or_else(|e| e.into_inner());
    assert!(b.book().face(SID).is_none(), "收场了还在那一本里");
    assert!(b.book().left.is_empty() && b.book().successors.is_empty());
}

/// ★ 漏摘的兜底：那一本超了上限 ⇒ 先挤最久没动静的那几条（收场的在前），不长过上限。
#[test]
fn the_faces_book_never_grows_past_its_cap_and_evicts_the_stalest_first() {
    let mut f = Faces::default();
    let sid = |i: usize| format!("a{i}");
    let count = |f: &Faces| f.book().live.len() + f.book().left.len();
    for i in 1..=FACES_MAX {
        f.take(&added_frame(&sid(i)));
    }
    assert_eq!(count(&f), FACES_MAX, "上限以内一条都不挤");
    // a1 又有了动静 ⇒ 最久没动静的是 a2。
    f.take(&added_frame(&sid(1)));
    f.take(&added_frame(&sid(FACES_MAX + 1)));
    assert_eq!(count(&f), FACES_MAX, "长过了上限");
    assert!(
        f.book().face(&sid(2)).is_none(),
        "挤掉的不是最久没动静的 a2"
    );
    assert!(f.book().face(&sid(1)).is_some() && f.book().face(&sid(FACES_MAX + 1)).is_some());
}

/// ★ 注解动了（改名 · 星标 · 隐藏 · 别的进程写的也算）⇒ 重判隐藏那一处响清单的节点（不分会话：不在跟的那几行也可能变）。
#[test]
fn annotations_moving_ring_the_list_node() {
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut list = sink.list.subscribe();
    let mut state = ReaderState::new(std::path::PathBuf::from("/nonexistent-projects"));
    state.reload_annotations(Default::default(), &mut sink);
    assert!(list_rang(&mut list), "注解动了 ⇒ 响");
    state.rejudge_hidden(&mut sink);
    assert!(list_rang(&mut list), "隐藏规则动了 ⇒ 响");
}

/// ★ 注解文件重读时这台的组那一半变了（会话进出组 · 固定 · 这台那几片的组建 · 改名 · 解散）⇒ 推一帧 `changed {groups}`；
/// 头一次只记下；只改了名 · 星标（组那一半没变）⇒ 不推。
#[test]
fn the_groups_half_moving_pushes_changed_groups_once() {
    use crate::history::history_annotations::{Book, Entry, GroupRec, Table};
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(std::path::PathBuf::from("/nonexistent-projects"));
    let one = |groups: &[&str], starred: bool| {
        let mut t = Table::new();
        t.insert(
            "s".into(),
            Entry {
                groups: groups.iter().map(|g| g.to_string()).collect(),
                starred,
                ..Default::default()
            },
        );
        t
    };
    let groups_pushed = |rx: &mut FrameRx| {
        let mut n = 0;
        while let Ok(f) = rx.try_recv() {
            if matches!(f, Frame::Changed(crate::wire::Changed::Groups {})) {
                n += 1;
            }
        }
        n
    };
    state.reload_annotations((one(&[], false), Book::new()), &mut sink);
    assert_eq!(groups_pushed(&mut rx), 0, "头一次只记下");
    state.reload_annotations((one(&[], true), Book::new()), &mut sink);
    assert_eq!(groups_pushed(&mut rx), 0, "只动了星标");
    state.reload_annotations((one(&["g1"], true), Book::new()), &mut sink);
    assert_eq!(groups_pushed(&mut rx), 1, "进了一组");
    let mut book = Book::new();
    book.insert(
        "g1".into(),
        GroupRec {
            name: "开发".into(),
            made: 1,
            ..Default::default()
        },
    );
    state.reload_annotations((one(&["g1"], true), book.clone()), &mut sink);
    assert_eq!(groups_pushed(&mut rx), 1, "这台那一片的组建了");
    state.reload_annotations((one(&["g1"], true), book), &mut sink);
    assert_eq!(groups_pushed(&mut rx), 0, "没变不推");
}

/// ★ 队动了推的那一帧带整份名单（同 `session-queue-read`）：一端撤掉第 1 条 ⇒ 推出去的名单少一条、原第 2 条排第 1。
/// 家目录是临时目录（`Own::issue_at`），真 `~/.cc-monitor/` 一个字节都不碰。
#[test]
fn cancelling_the_first_pushes_a_list_one_shorter_with_the_second_now_first() {
    use crate::history::session_queue as q;
    let home = std::env::temp_dir().join(format!("ccm-watch-queue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let own = crate::platform::fs::Own::issue_at(&home);
    let put = |id: &str| {
        let req = cmd_wire::sessions::record::queue::SessionQueuePutReq {
            machine: cmd_wire::Machine::local(),
            sid: "s1".parse().unwrap(),
            id: id.to_string(),
            end: "monitor".to_string(),
            text: format!("text of {id}"),
            attachments: Vec::new(),
            rewind: None,
        };
        q::put(&own, &req, 1).unwrap();
    };
    put("a");
    put("b");
    let ids = |c: crate::wire::Changed| match c {
        crate::wire::Changed::SessionQueue { key, body } => {
            assert_eq!(key, "s1");
            body.expect("带整份名单")
                .items
                .into_iter()
                .map(|i| i.id)
                .collect::<Vec<_>>()
        }
        other => panic!("不是 session_queue 那一臂：{other:?}"),
    };
    assert_eq!(ids(queue_changed(&own, "s1", 2)), ["a", "b"]);
    q::cancel(&own, "s1", "a", 3).unwrap();
    assert_eq!(
        ids(queue_changed(&own, "s1", 4)),
        ["b"],
        "撤掉第 1 条 ⇒ 少一条、原第 2 条排第 1"
    );
    let _ = std::fs::remove_dir_all(&home);
}

// ---------- P2（zero-poll-liveness）：pidfd 判活 ----------

/// 起一个**假**进程当靶子。**绝不起真实已认证的 claude/codex**——这里只要一个
/// 「活着、能被杀、pid 可拿」的进程，`sleep` 足够。
fn spawn_target() -> std::process::Child {
    std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn sleep")
}

/// `pidfd_open` 的基本性质：自己开得开；不存在的 pid 开不开。
///
/// 不存在的 pid 取一个刚退出并已回收的子进程 pid——比硬编码一个大数可靠
/// （大数也可能恰好被占）。
// U4a：本测试直接调 `pidfd_open`，那是 Linux-only 原语。
#[cfg(target_os = "linux")]
#[test]
fn pidfd_open_works_for_self_and_fails_for_dead_pid() {
    assert!(
        pidfd_open(std::process::id()).is_ok(),
        "自己的 pid 必须开得开"
    );

    let mut child = spawn_target();
    let dead_pid = child.id();
    child.kill().expect("kill");
    child.wait().expect("reap"); // 回收，pid 彻底消失
    let err = pidfd_open(dead_pid).expect_err("已回收的 pid 不该开得开");
    assert_eq!(
        err.raw_os_error(),
        Some(libc::ESRCH),
        "应是 ESRCH，实得 {err:?}"
    );
}

/// ★ **双向验收（本功能 DoD 的硬项）**：杀 → 事件真的到；不杀 → 事件不到。
///
/// 只测"杀了会到"是不够的——一个恒发 `PidDied` 的实现也能让那半边绿。
/// 反方向那半边才是钉住"事件由**目标进程退出**驱动"的那条。
///
/// 测试里用 `recv_timeout` 是可以的：**要求零定时器的是生产循环**，不是测试。
#[test]
fn pidfd_watcher_fires_on_death_and_stays_silent_while_alive() {
    let key = PathBuf::from("/tmp/ccm-p2-fixture/1234.json");
    let mut child = spawn_target();
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    // expected_start=None ⇒ 判据 2 退化成存在性（`is_same_live_process` 的 `_ => true` 臂）。
    spawn_pid_watcher(PidWatchTarget::Session { key: key.clone() }, pid, None, tx);

    // —— 反方向：目标还活着 ⇒ 不该有任何事件 ——
    match rx.recv_timeout(Duration::from_millis(400)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        other => panic!("目标活着时不该有事件，实得 {:?}", other.is_ok()),
    }

    // —— 正方向：杀掉 ⇒ 内核唤醒 poll ⇒ 事件到 ——
    child.kill().expect("kill");
    let got = rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("杀掉后必须收到 PidDied（超时 = pidfd 没被内核唤醒）");
    match got {
        WatchEvent::PidDied { key: k, pid: p } => {
            assert_eq!(k, key, "带回的 key 必须是挂看守时那个");
            assert_eq!(
                p, pid,
                "带回的 pid 必须是挂看守时那个（消费侧靠它挡陈旧唤醒）"
            );
        }
        _ => panic!("期望 PidDied"),
    }
    child.wait().expect("reap");
}

/// 判据 1：`pidfd_open` 失败（目标已不在）⇒ **立刻**发 `PidDied`，不静默丢。
#[test]
fn pidfd_watcher_reports_dead_when_open_fails() {
    let mut child = spawn_target();
    let pid = child.id();
    child.kill().expect("kill");
    child.wait().expect("reap");

    let key = PathBuf::from("/tmp/ccm-p2-fixture/dead.json");
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    spawn_pid_watcher(PidWatchTarget::Session { key: key.clone() }, pid, None, tx);
    match rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("open 失败必须立刻报死")
    {
        WatchEvent::PidDied { key: k, pid: p } => {
            assert_eq!((k, p), (key, pid));
        }
        _ => panic!("期望 PidDied"),
    }
}

/// ★ 判据 2：**PID 复用**（open 之后身份复核不符）⇒ 当死。
///
/// 造法：给一个**活着**的进程配一个**对不上**的 procStart 基线。真实场景里这等价于
/// 「读 pidfile 拿到 (pid, start) → 那个进程死了 → 别人占了同一个 pid → 我们开到了冒名者」。
/// 这一格是原先那套 procStart 启发式的全部去处：从"每 2s 复查"降成"挂看守时校验一次"。
#[test]
fn pidfd_watcher_rejects_reused_pid_via_start_mismatch() {
    let mut child = spawn_target();
    let pid = child.id();
    let real = proc_starttime(pid);
    assert!(real.is_some(), "本机应能读到 /proc/<pid>/stat 的 starttime");
    // 刻意错开：真值 + 1 ⇒ `is_same_live_process(true, Some(a), Some(b))` 的 a != b 臂。
    let bogus = real.map(|t| t + 1);

    let key = PathBuf::from("/tmp/ccm-p2-fixture/reused.json");
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    spawn_pid_watcher(PidWatchTarget::Session { key: key.clone() }, pid, bogus, tx);
    match rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("基线不符必须立刻报死（否则会把冒名者当成原会话一直判活）")
    {
        WatchEvent::PidDied { key: k, pid: p } => {
            assert_eq!((k, p), (key, pid));
        }
        _ => panic!("期望 PidDied"),
    }
    child.kill().expect("kill");
    child.wait().expect("reap");
}

/// `arm_pid_watcher` 幂等：同一 `(pidfile, pid)` 挂两次只起一条看守。
/// 按**对**而不是按路径存，所以同路径换了 pid 要能重新挂——两条都测。
#[test]
fn arm_pid_watcher_is_idempotent_per_pidfile_and_pid() {
    let mut st = ReaderState::new(PathBuf::from("/tmp/ccm-p2-proj"));
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    st.events_tx = Some(tx);
    let key = PathBuf::from("/tmp/ccm-p2-fixture/idem.json");

    // 用一个已死的 pid：每次成功挂载都会立刻投一条 PidDied ⇒ 收到几条 = 挂了几次。
    let mut child = spawn_target();
    let dead = child.id();
    child.kill().expect("kill");
    child.wait().expect("reap");

    arm_pid_watcher(&key, dead, None, &mut st);
    arm_pid_watcher(&key, dead, None, &mut st); // 同对 ⇒ 应被跳过
    assert!(
        rx.recv_timeout(guard_core::wall::CEILING).is_ok(),
        "第一次必须挂上"
    );
    match rx.recv_timeout(Duration::from_millis(400)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        _ => panic!("同一 (pidfile, pid) 不该挂第二条看守"),
    }

    // 同路径换 pid ⇒ 必须重新挂（/clear 原地换 sid、PID 复用写同路径）
    let mut child2 = spawn_target();
    let dead2 = child2.id();
    child2.kill().expect("kill");
    child2.wait().expect("reap");
    arm_pid_watcher(&key, dead2, None, &mut st);
    assert!(
        rx.recv_timeout(guard_core::wall::CEILING).is_ok(),
        "同路径换 pid 必须重新挂看守"
    );
}

/// ★★ **PID 复用：同路径、同 pid、不同进程实例，必须重新挂**〔audit-0805 F11 / 报告 I-7〕。
///
/// # 上面那条测的是「换 pid」，而这一格是「**没换 pid**」
///
/// `spawn_pid_watcher` 的头注声称要处理「PID 复用写同路径」，而去重键此前是
/// `(路径, pid)` 两元 —— PID 被复用时**这两元都没变**，于是落进去重、**不再挂看守**。
/// **头注声称能处理的那格，恰是它处理不了的那格。**
///
/// 区分进程实例的东西（`starttime`）本来就在参数里，只是没进键。F11 把它加进去了。
#[test]
fn a_recycled_pid_at_the_same_path_gets_a_fresh_watcher() {
    let mut st = ReaderState::new(PathBuf::from("/tmp/ccm-f11-proj"));
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    st.events_tx = Some(tx);
    let key = PathBuf::from("/tmp/ccm-f11-fixture/reuse.json");

    let mut child = spawn_target();
    let dead = child.id();
    child.kill().expect("kill");
    child.wait().expect("reap");

    // 同一个 pid、同一个路径，但**两个不同的 starttime** = PID 被复用了。
    arm_pid_watcher(&key, dead, Some(1_000), &mut st);
    assert!(
        rx.recv_timeout(guard_core::wall::CEILING).is_ok(),
        "抽取器自检：第一次都没挂上，本条后面的判定无意义"
    );
    arm_pid_watcher(&key, dead, Some(2_000), &mut st);
    assert!(
        rx.recv_timeout(guard_core::wall::CEILING).is_ok(),
        "★ 同路径 + 同 pid + **不同 starttime** 没有重新挂看守。\n\
             那正是 PID 复用：pid 数字被回收给了另一个进程，而 (路径, pid) 两元键看不出区别\n\
             ⇒ 新进程死了没人报，会话永远停在「活着」。\n\
             `spawn_pid_watcher` 的头注声称处理这一格 —— 别让它继续说假话。"
    );

    // 反向：**同 starttime** 仍然要去重（防把上面写成「每次都挂」）。
    arm_pid_watcher(&key, dead, Some(2_000), &mut st);
    match rx.recv_timeout(Duration::from_millis(400)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        _ => panic!("同 (路径, pid, starttime) 三元不该挂第二条看守 —— 去重被写坏了"),
    }
}

/// `events_tx` 为 `None`（单元测试默认）时 `arm_pid_watcher` 什么都不做——
/// 11 处 `ReaderState::new` 因此不必改签名。
#[test]
fn arm_pid_watcher_is_a_noop_without_sender() {
    let mut st = ReaderState::new(PathBuf::from("/tmp/ccm-p2-proj"));
    arm_pid_watcher(&PathBuf::from("/x/1.json"), 1, None, &mut st);
    assert!(
        st.pid_watched.is_empty(),
        "没有发送端时不该登记，也不该起线程"
    );
}

/// ★ 守卫：**事件 channel 必须建在 Phase 1 初始扫描之前**。
///
/// 为什么需要一条扫源码的守卫而不是一条行为测试：`watch_loop` 要真文件系统 + notify +
/// 多线程，单测碰不到；而这个顺序错了的后果**极其安静**——`process_session_added` 在
/// Phase 1 里被调用时 `events_tx` 还是 `None` ⇒ `arm_pid_watcher` 直接 return ⇒
/// **backend 启动时就活着的会话一个 pidfd 看守都没有**，永远判不出死。而 P2 之前那条
/// 2s 判活轮询是覆盖它们的 ⇒ 是回归。
///
/// **P2 初版真犯了这个错**（channel 建在 "Phase 2: live watch" 处），是被 clippy 的
/// 「field `start` is never read」间接暴露出来的——不是被任何测试抓到的。所以补这条。
/// ⚠⚠ **08-08 订正：这条原来比的是一行注释的位置。**
///
/// 原实现拿 `// --- Phase 1: synchronous initial scan. ---` 当「初始扫描」的锚点。
/// 实测：把**真扫描那一块**（`if sessions.is_dir()` 那段）搬到 `events_tx` 注入之前、
/// **注释原地不动**，本条照样绿 —— 而那正是它自陈要挡的那个静默回归。
/// ⇒ 「文本顺序 ≠ 执行顺序」这一族里还有更基础的一层：**判据得先比对代码，
/// 而不是比对描述代码的那句话**（本会话第四次撞上同一形状）。
///
/// 另一半也一起修：注释若被重排/改写，原实现会红在一个**与语义无关**的位置上
/// （把注入挪到注释之后、真扫描之前，语义完全正确却会红）。
/// 那时锚在 `WalkDir::new(&sessions)`（今天是 `fs::walk(sessions)`，生产段唯一一处，扫描真正开始的地方）。
/// 扫描抽成 `initial_session_scan` 之后，锚点换成 `watch_loop` 里它的调用点；10-07 起再经 `arm_then_scan`（见函数体）。
#[test]
fn events_channel_is_created_before_the_initial_scan() {
    let src = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    let tx_at = src
        .find("state.events_tx = Some(events_tx.clone());")
        .expect("找不到 events_tx 注入点——守卫锚点漂了，先修锚点别改断言");
    // 扫描那一块抽成了 `initial_session_scan`（为了「清单报完了」那一帧的位置可验），
    //   它的**定义**住在文件后段 ⇒ 锚点从扫描本体（`WalkDir::new(&sessions)`）换到 `watch_loop` 里的**调用点**
    //   —— 那才是执行顺序上「扫描真正开始」的地方。
    // 10-07 起初扫经 `arm_then_scan`（先挂耳朵、再扫）⇒ `watch_loop` 里的调用点换成它。
    let scan_at = src.find("arm_then_scan(&sessions").expect(
        "找不到初始扫描的锚点（`arm_then_scan(&sessions` 调用点）——扫描改写了就把本条一起改",
    );
    // 锚点唯一性：两个都必须**恰好一处**，否则「谁在前」比的可能是别处那一份。
    assert_eq!(
        src.matches("arm_then_scan(&sessions").count(),
        1,
        "初始扫描的锚点在生产段里不止一处 —— 本条会比到别的那一份上去"
    );
    assert!(
        tx_at < scan_at,
        "events_tx 必须在 Phase 1 初始扫描**之前**注入，否则启动时已在跑的会话拿不到 \
             pidfd 看守（静默回归：那些会话永远判不出死）。实测 tx@{tx_at} scan@{scan_at}"
    );
    // 反向自检：断言的是"两个锚点都找到了 + 源码真读进来了"，
    // 不是"命中数 < N"——阈值不能挂在被检查的量上。
    assert!(
        src.len() > 1000,
        "include_str! 没读到源码，上面的断言是空转"
    );
}

/// **P5：ticker 已删，但「首轮立即发一拍」这条行为必须留着** ——
/// 这正是删 ticker 时差点顺手删掉的东西：monitor 一连上就该拿到 tmux 状态，
/// 否则空闲机器上要等到第一个 hook 触发才探（可能是**永远**）。
/// 本测试从「ticker 首拍」改判为「一次性初探真的发了一拍」，**性质没放松**。
#[test]
fn initial_probe_fires_once() {
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    initial_tmux_probe(&tx);
    match rx.try_recv().expect("初探必须立刻发一拍") {
        WatchEvent::TmuxProbeDue => {}
        _ => panic!("期望 TmuxProbeDue"),
    }
    // 且**只发一拍** —— 它不是节拍器。
    assert!(
        rx.try_recv().is_err(),
        "初探不该发第二拍（那就又成定时器了）"
    );
}

/// P5：`WatcherPoke::shutdown()` 发的是 `Shutdown` 而不是别的。
/// 这条漏了不会红任何别的测试（进程退出时 reader 线程随之消亡），所以单独钉。
#[test]
fn poke_shutdown_sends_shutdown_variant() {
    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    WatcherPoke(tx).shutdown();
    assert!(matches!(rx.try_recv(), Ok(WatchEvent::Shutdown)));
}

// ---------- P4（zero-poll-liveness）：外部 poke ⇒ 立刻重探 ----------

/// P4：`Poke` 与 `TmuxProbeDue` 必须走**同一条**处理路径 —— 事件驱动的那一下和
/// 定时器那一下，除了来源不同，后续行为应当逐字相同。
///
/// 这条扫源码而不是跑循环：`watch_loop` 要真 spawn 线程 + 真跑 `tmux ls`，
/// 在单测里不可控。**范围窄于性质，如实记**：它钉的是「两个变体在同一个 match 臂上」，
/// 钉不住「那个臂里的代码是对的」——后者由 P4 的真机验收（hook 装上之后）覆盖。
#[test]
fn poke_shares_the_probe_arm_with_the_ticker() {
    // ★★ 判据**运行时拼**且**只扫生产段** —— 初版两样都没做，于是变异验收时
    // 「把 Poke 拆成独立臂」**没有变红**：断言那串字面量就在本测试自己的源码里，
    // `contains` 恒真 ⇒ 这条守卫是**安慰剂**。是变异（而不是审读）把它揪出来的。
    let me = include_str!("../../../src/backend/observe/watcher.rs");
    // 🔴 **手写的那条切法删了，改走唯一住址 `production_code`。**
    //    原来是 `me.find("\n#[cfg(test)]\nmod tests")` 手工截断 —— 那是剥法的**第二份**，
    //    而剖分之后 `watcher.rs` 里那三行桩中间多了一行 `#[path = "…"]`
    //    ⇒ 那根针**恒不命中** ⇒ `prod` 退化成全文，下面数的就是全文。
    //    它自己的反空真（`prod.len() < me.len()`）当场红 —— 红得对。
    let prod = guard_core::production_code(me);
    let prod = prod.as_str();
    let arm = format!("WatchEvent::TmuxProbeDue {} WatchEvent::Poke =>", "|");
    assert!(
        prod.contains(&arm),
        "P4：Poke 必须与 TmuxProbeDue 共用同一个 match 臂（否则两条路会各自漂）"
    );
    // 反空真（换了说法）：原来断的是「剥掉了东西」（`prod.len() < me.len()`），
    // 而剖分之后那份生产文件里**本来就没有测试段可剥** ⇒ 那句话恒假。
    // 换成两句今天成立、而且仍然会红的：① 语料没塌；② 生产段里一点测试代码都没有
    // （后者比原来那句强：原来只要求「剥掉了一些」，剥漏了一半照样过）。
    assert!(
        prod.len() > 1000,
        "只读到 {} 字节生产段 —— 语料塌了，这条断言在空转",
        prod.len()
    );
    guard_core::assert_no_test_code("observe/watcher.rs", prod);
}

/// ★ S0：pidfile **绑的 sid 变了**才重探 tmux —— 不是「有 .json 事件就探」。
///
/// 为什么这条区分是必须的：CC 在**每次状态转换**时都会重写 `sessions/<PID>.json`
/// （远端红绿灯就靠它，见 `process_session_added` 里 status 透传那段）。拿「有事件」当触发器，
/// 等于让 tmux 探测跟着对话节奏跑 —— 那是**变相轮询**，把不该有的定时器
/// 用另一种形式装回来。
///
/// 同 `poke_shares_the_probe_arm_with_the_ticker`：扫**生产段**源码（`watch_loop` 要真
/// spawn 线程 + 真跑 `tmux ls`，单测里跑不动）。**范围窄于性质，如实记**：它钉的是
/// 「触发条件写的是 sid 前后比对」，钉不住「比对结果被正确用了」。
#[test]
fn tmux_reprobe_triggers_on_sid_drift_not_on_every_json_event() {
    let me = include_str!("../../../src/backend/observe/watcher.rs");
    // 🔴 **手写的那条切法删了，改走唯一住址 `production_code`。**
    //    原来是 `me.find("\n#[cfg(test)]\nmod tests")` 手工截断 —— 那是剥法的**第二份**，
    //    而剖分之后 `watcher.rs` 里那三行桩中间多了一行 `#[path = "…"]`
    //    ⇒ 那根针**恒不命中** ⇒ `prod` 退化成全文，下面数的就是全文。
    //    它自己的反空真（`prod.len() < me.len()`）当场红 —— 红得对。
    let prod = guard_core::production_code(me);
    let prod = prod.as_str();
    // 反空真（换了说法）：原来断的是「剥掉了东西」（`prod.len() < me.len()`），
    // 而剖分之后那份生产文件里**本来就没有测试段可剥** ⇒ 那句话恒假。
    // 换成两句今天成立、而且仍然会红的：① 语料没塌；② 生产段里一点测试代码都没有
    // （后者比原来那句强：原来只要求「剥掉了一些」，剥漏了一半照样过）。
    assert!(
        prod.len() > 1000,
        "只读到 {} 字节生产段 —— 语料塌了，这条断言在空转",
        prod.len()
    );
    guard_core::assert_no_test_code("observe/watcher.rs", prod);
    // 触发器 = 处理前后拿同一个 key 的 sid 比一次。判据运行时拼，避免本测试自己的
    // 源码把 `contains` 喂成恒真（那正是 P4 那条守卫初版栽的跟头）。
    let before = format!(
        "let sid_before = state.sessions.get(&key){}",
        ".map(|e| e.sid.clone());"
    );
    assert!(
        prod.contains(&before),
        "S0：处理 session json 之前必须先记下该 key 当前绑的 sid"
    );
    let cmp = format!(
        "if state.sessions.get(&key).map(|e| e.sid.clone()) {} sid_before {{",
        "!="
    );
    assert!(
        prod.contains(&cmp),
        "S0：触发条件必须是「sid 前后不同」，不是「收到了 .json 事件」"
    );
}

/// ★ P4：`WatcherPoke` 是**窄**句柄 —— 外部拿不到 sender，不能伪造带载荷的内部事件。
///
/// 为什么要钉：`main` 拿到的若是 `Sender<WatchEvent>` 本身，它就能发
/// `PidDied{key,pid}` / `TmuxObserved(..)` —— 那等于把「谁能宣布一个会话死了」这件事
/// 从 watcher 内部漏到了进程边界上（signal 处理器是最不该有这个权力的地方）。
#[test]
fn watcher_poke_is_a_narrow_handle() {
    let me = include_str!("../../../src/backend/observe/watcher.rs");
    // 句柄字段不许是 pub（否则外部直接拿 sender，窄类型就白设了）。
    //
    // ★ 判据**在运行时拼出来**，绝不把它当字面量写进源码 —— 否则这条 `!contains`
    // 会被**本测试自己的那行字面量**命中而恒红（初版就是这么栽的：源码里字段并不是
    // pub，测试却红了，因为 `me` 里找到了断言自己那串）。
    let forbidden = format!("pub struct WatcherPoke({} ", "pub");
    assert!(
        !me.contains(&forbidden),
        "WatcherPoke 的字段不许 pub —— 那就绕开了窄接口"
    );
    assert!(me.len() > 1000, "include_str! 没读到源码，上面的断言是空转");
}

/// P4：**channel 仍然只有一条**（账本第 1 行：不许再开第二条）。
/// `spawn` 把 channel 上提到自己这里造，是为了能在线程起来前交出 poke 句柄；
/// 上提**不等于**新增 —— `watch_loop` 收的是同一条的 receiver。
#[test]
fn still_exactly_one_event_channel() {
    // ★ 只数**生产代码**：测试自己造了 6 条同型 channel（各自的夹具），把它们算进来
    // 这条断言就恒红（初版实测 7 处）。做法与 `guard_core::production_source`
    // 同源，这里用够用的简化版：本文件只有**一个**测试模块，且在文件末尾。
    //
    // ★★ **锚点必须避开自指**，这个坑本功能连踩三次：
    //   ① 用 `rfind("#[cfg(test)]")` —— 找到的是**本测试源码里那行字面量**（在模块标记
    //      之后）⇒ 几乎什么都没剥掉，实测仍数出 6。
    //   ② 下面那条「字段不许 pub」的 `!contains` 判据写成字面量 —— 被自己命中而恒红。
    //      （连**解释这个坑的注释**逐字引用那串时也会再次触发，实测第四次才收干净。）
    // 现在锚 `\n#[cfg(test)]\nmod tests`：源码里这串是**转义写法**（反斜杠 + n 两个字符），
    // 与真正的换行不相等 ⇒ 不会匹配到本行自己。
    let me = include_str!("../../../src/backend/observe/watcher.rs");
    // 🔴 **手写的那条切法删了，改走唯一住址 `production_code`。**
    //    原来是 `me.find("\n#[cfg(test)]\nmod tests")` 手工截断 —— 那是剥法的**第二份**，
    //    而剖分之后 `watcher.rs` 里那三行桩中间多了一行 `#[path = "…"]`
    //    ⇒ 那根针**恒不命中** ⇒ `prod` 退化成全文，下面数的就是全文。
    //    它自己的反空真（`prod.len() < me.len()`）当场红 —— 红得对。
    let prod = guard_core::production_code(me);
    let prod = prod.as_str();
    let n = prod
        .matches("std::sync::mpsc::channel::<WatchEvent>()")
        .count();
    assert_eq!(
        n, 1,
        "生产代码里事件 channel 的创建点应当恰好 1 处（实得 {n}）——账本第 1 行不许开第二条"
    );
    // 反向自检：真剥掉了测试段（否则上面数的是全文）。
    // 反空真（换了说法）：原来断的是「剥掉了东西」（`prod.len() < me.len()`），
    // 而剖分之后那份生产文件里**本来就没有测试段可剥** ⇒ 那句话恒假。
    // 换成两句今天成立、而且仍然会红的：① 语料没塌；② 生产段里一点测试代码都没有
    // （后者比原来那句强：原来只要求「剥掉了一些」，剥漏了一半照样过）。
    assert!(
        prod.len() > 1000,
        "只读到 {} 字节生产段 —— 语料塌了，这条断言在空转",
        prod.len()
    );
    guard_core::assert_no_test_code("observe/watcher.rs", prod);
}

// ---------- P3（zero-poll-liveness）：tmux server 生 / 死 / 复活 ----------

/// pidfd 看守的**目标**决定醒了发哪个事件——一份实现服务两种目标
/// （全 crate 只有一处 pidfd 的 unsafe）。
#[test]
fn pid_watch_target_maps_to_the_right_death_event() {
    let key = PathBuf::from("/x/7.json");
    match (PidWatchTarget::Session { key: key.clone() }).death_event(7) {
        WatchEvent::PidDied { key: k, pid } => assert_eq!((k, pid), (key, 7)),
        _ => panic!("Session 目标必须发 PidDied"),
    }
    match PidWatchTarget::TmuxServer.death_event(9) {
        WatchEvent::TmuxServerGone { pid } => assert_eq!(pid, 9),
        _ => panic!("TmuxServer 目标必须发 TmuxServerGone"),
    }
}

/// ★ pidfd 用在**真 tmux server 进程**上（不只是 `sleep`）：双向验收。
///
/// 隔离 socket（无 `-L` 一律不跑——本测试自己带 `-L`）。这一格 P2 没覆盖：
/// P2 只测了会话进程，P0-③ 只测了 cgroup 拓扑。
///
/// **无 tmux 就硬失败而不是静默跳过**——静默 SKIP 是 gate-integrity 在治的那个病。
/// 本 crate 的 CI job 跑在 ubuntu-latest，tmux 是标配；真缺了应当看见红。
// U4a：本测试清理 Linux 的 `/tmp/tmux-<uid>/` socket 目录（`libc::getuid`），
// 是 Linux-only 的夹具 —— 少这个门会让跨 target check 红。
#[cfg(target_os = "linux")]
#[test]
fn pidfd_watches_a_real_tmux_server_and_stays_silent_while_it_lives() {
    let sock = format!("ccmP3-{}", std::process::id());
    let tmux = |args: &[&str]| -> std::process::Output {
        std::process::Command::new("tmux")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .args(["-L", &sock])
            .args(args)
            .output()
            .expect("tmux 不可执行——本测试要求环境有 tmux（刻意不静默跳过）")
    };
    // -f /dev/null：不读用户的 ~/.tmux.conf（隔离）
    let out = std::process::Command::new("tmux")
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .args([
            "-f",
            "/dev/null",
            "-L",
            &sock,
            "new-session",
            "-d",
            "-s",
            "p3",
            "sh",
        ])
        .output()
        .expect("tmux 不可执行——本测试要求环境有 tmux");
    assert!(
        out.status.success(),
        "隔离 socket 上建会话失败: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let pid_out = tmux(&["display-message", "-p", "#{pid}"]);
    let pid: u32 = String::from_utf8_lossy(&pid_out.stdout)
        .trim()
        .parse()
        .expect("拿 server pid");

    let (tx, rx) = std::sync::mpsc::channel::<WatchEvent>();
    spawn_pid_watcher(PidWatchTarget::TmuxServer, pid, None, tx);

    // 反方向：server 还活着 ⇒ 不该有事件
    match rx.recv_timeout(Duration::from_millis(400)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        other => panic!("server 活着时不该有事件（ok={}）", other.is_ok()),
    }

    // 正方向：杀掉**这个隔离 socket 上的** server ⇒ pidfd 醒
    let _ = tmux(&["kill-server"]);
    match rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("server 退出后必须收到 TmuxServerGone")
    {
        WatchEvent::TmuxServerGone { pid: p } => assert_eq!(p, pid),
        _ => panic!("期望 TmuxServerGone"),
    }
    let _ = std::fs::remove_file(format!("/tmp/tmux-{}/{sock}", unsafe { libc::getuid() }));
}

/// Build a byte buffer from JSONL lines joined with `\n` and a trailing one.
fn jsonl(lines: &[&str]) -> Vec<u8> {
    let mut s = String::new();
    for l in lines {
        s.push_str(l);
        s.push('\n');
    }
    s.into_bytes()
}

const KEY: &str = "/some/session.jsonl";

#[test]
fn appending_lines_advances_offset_and_seq_monotonically() {
    let mut seqs = SeqCounter::new();

    let first = jsonl(&[r#"{"a":1}"#, r#"{"a":2}"#]);
    let (out, cur) = read_new_lines(&first, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].seq, 0);
    assert_eq!(out[1].seq, 1);
    assert_eq!(cur.consumed, first.len() as u64);
    assert_eq!(cur.seen_len, first.len() as u64);

    // Append two more lines (same prefix bytes, longer file).
    let mut second = first.clone();
    second.extend_from_slice(jsonl(&[r#"{"a":3}"#, r#"{"a":4}"#]).as_slice());
    let (out2, cur2) = read_new_lines(&second, cur, KEY, &mut seqs);
    assert_eq!(out2.len(), 2, "only the newly-appended lines come back");
    assert_eq!(out2[0].seq, 2);
    assert_eq!(out2[1].seq, 3);
    assert_eq!(cur2.consumed, second.len() as u64);
    assert_eq!(out2[0].raw, r#"{"a":3}"#);
}

#[test]
fn byte_offset_matches_mobile_lineframer() {
    // Line.byte_offset 是本行末尾（含 `\n`）的累计**原始字节**偏移 ＝ 下一行的起点（两端拿它续读）——计 CRLF 的 `\r`、
    // 含 `\n`、残行不计、在原始字节上算（非解码后串）。下面的语料逐条钉这几样。
    let mut seqs = SeqCounter::new();
    // "你\r\nx\n" → byte_offset [5,7]
    // 你=3B + \r + \n = 5；x + \n = 2 → 累计 7。raw 剥 \r/\n。
    let (out, cur) = read_new_lines(
        "你\r\nx\n".as_bytes(),
        ReadCursor::default(),
        KEY,
        &mut seqs,
    );
    assert_eq!(out.len(), 2);
    assert_eq!((out[0].raw.as_str(), out[0].byte_offset), ("你", 5));
    assert_eq!((out[1].raw.as_str(), out[1].byte_offset), ("x", 7));
    assert_eq!(cur.consumed, 7);

    // 无 CRLF 累计：jsonl(["ab","cde"]) = "ab\ncde\n" → [3, 7]。
    let mut s2 = SeqCounter::new();
    let (o2, _) = read_new_lines(&jsonl(&["ab", "cde"]), ReadCursor::default(), KEY, &mut s2);
    assert_eq!((o2[0].byte_offset, o2[1].byte_offset), (3, 7));

    // 增量续读用**绝对**文件 offset（start + line_end），非本次 slice 相对：
    let mut s3 = SeqCounter::new();
    let first = jsonl(&["x"]); // "x\n" = 2B
    let (_, cur3) = read_new_lines(&first, ReadCursor::default(), KEY, &mut s3);
    let mut second = first.clone();
    second.extend_from_slice(&jsonl(&["yy"])); // + "yy\n"
    let (o3, _) = read_new_lines(&second, cur3, KEY, &mut s3);
    assert_eq!(o3.len(), 1);
    assert_eq!(o3[0].byte_offset, 5, "绝对 offset = 2(x\\n) + 3(yy\\n)");

    // 残行（torn tail）不计入 byte_offset：
    let mut s4 = SeqCounter::new();
    let (o4, cur4) = read_new_lines(
        b"done\nhalf-no-newline",
        ReadCursor::default(),
        KEY,
        &mut s4,
    );
    assert_eq!(o4.len(), 1);
    assert_eq!((o4[0].byte_offset, cur4.consumed), (5, 5)); // done\n=5；残行不计

    // 空行跳过、不占 byte_offset 连续性（offset 仍按原始字节累计）：
    let mut s5 = SeqCounter::new();
    let (o5, _) = read_new_lines(b"a\n\nb\n", ReadCursor::default(), KEY, &mut s5);
    assert_eq!(o5.len(), 2); // 空行跳过
    assert_eq!((o5[0].byte_offset, o5[1].byte_offset), (2, 5)); // a\n=2；空\n 占 1B（→3，跳过）；b\n 到 5
}

#[test]
fn no_new_bytes_yields_nothing_and_does_not_bump_seq() {
    let mut seqs = SeqCounter::new();
    let buf = jsonl(&[r#"{"x":1}"#]);
    let (_, cur) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    // Re-process identical bytes: consumed == len, start >= len, nothing new.
    let (again, cur2) = read_new_lines(&buf, cur, KEY, &mut seqs);
    assert!(again.is_empty());
    // A fresh read of the same key still hands out seq 1 only if a line was
    // produced; here nothing new, so the next live line would be seq 1.
    assert_eq!(seqs.next(KEY), 1, "seq must not have advanced past 1");
    assert_eq!(cur2.consumed, buf.len() as u64);
}

#[test]
fn truncation_resets_offset_but_seq_keeps_climbing() {
    let mut seqs = SeqCounter::new();

    let big = jsonl(&[r#"{"n":1}"#, r#"{"n":2}"#, r#"{"n":3}"#]);
    let (out, big_cur) = read_new_lines(&big, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![0, 1, 2]);

    // Simulated truncation: file is now SHORTER than the recorded cursor.
    let small = jsonl(&[r#"{"n":99}"#]);
    assert!((small.len() as u64) < big_cur.seen_len, "test precondition");
    let (out2, small_cur) = read_new_lines(&small, big_cur, KEY, &mut seqs);

    // Cursor reset to 0 then re-advanced to the new (smaller) length.
    assert_eq!(small_cur.consumed, small.len() as u64);
    // The whole truncated file is re-read from byte 0 ...
    assert_eq!(out2.len(), 1);
    // ... but seq KEEPS CLIMBING (3, not back to 0): the climbing invariant.
    assert_eq!(out2[0].seq, 3, "seq must never reset on truncation");
}

/// A rewrite whose new length lands inside the pending
/// torn-tail window [consumed, seen_len) must still be detected as
/// truncation — no garbage line from a stale offset.
#[test]
fn rewrite_within_torn_window_detected_as_truncation() {
    let mut seqs = SeqCounter::new();
    // 19 bytes: complete line (8) + torn tail (11). consumed=8, seen_len=19.
    let torn = b"{\"a\":1}\n{\"a\":2,\"tor".to_vec();
    let (out, cur) = read_new_lines(&torn, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 1);
    assert_eq!(
        cur,
        ReadCursor {
            consumed: 8,
            seen_len: 19
        }
    );

    // Whole-file rewrite to 18 bytes: len >= consumed(8) but < seen_len(19).
    let rewritten = b"{\"b\":111}\n{\"b\":2}\n".to_vec();
    let (out2, cur2) = read_new_lines(&rewritten, cur, KEY, &mut seqs);
    assert_eq!(out2.len(), 2, "rewrite must be detected and re-read fully");
    assert_eq!(
        out2[0].raw, r#"{"b":111}"#,
        "no garbage from a stale offset"
    );
    assert_eq!(out2[0].seq, 1, "seq keeps climbing across truncation");
    assert_eq!(cur2.consumed, rewritten.len() as u64);
}

/// Truncate-to-empty must reset the cursor so a regrown file (even one
/// longer than the old consumed offset) is read from byte 0.
#[test]
fn truncate_to_empty_then_regrow_reads_from_zero() {
    let mut seqs = SeqCounter::new();
    let old = jsonl(&[r#"{"n":1}"#, r#"{"n":2}"#]); // 16 bytes
    let (_, cur) = read_new_lines(&old, ReadCursor::default(), KEY, &mut seqs);

    let (empty_out, cur2) = read_new_lines(&[], cur, KEY, &mut seqs);
    assert!(empty_out.is_empty());
    assert_eq!(
        cur2,
        ReadCursor {
            consumed: 0,
            seen_len: 0
        }
    );

    let regrown = jsonl(&[r#"{"m":1}"#, r#"{"m":2}"#, r#"{"m":3}"#]); // 24 > 16
    let (out, cur3) = read_new_lines(&regrown, cur2, KEY, &mut seqs);
    assert_eq!(out.len(), 3, "must re-read from byte 0, no lost prefix");
    assert_eq!(out[0].raw, r#"{"m":1}"#);
    assert_eq!(out[0].seq, 2, "seq never resets");
    assert_eq!(cur3.consumed, regrown.len() as u64);
}

/// \r\n endings: raw must match str::lines() semantics (strip \n plus one
/// adjacent \r); consumed advances by the byte count including \r\n.
#[test]
fn crlf_line_endings_are_stripped_like_lines() {
    let mut seqs = SeqCounter::new();
    let buf = b"{\"a\":1}\r\n{\"a\":2}\n".to_vec();
    let (out, cur) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].raw, r#"{"a":1}"#, "\\r must be stripped");
    assert_eq!(out[1].raw, r#"{"a":2}"#);
    assert_eq!(cur.consumed, 17);
}

/// Old-bug regression: invalid UTF-8 inside a COMPLETE line is lossy-decoded
/// for that line only — it must not abort the rest of the batch.
#[test]
fn invalid_utf8_in_complete_line_does_not_abort_batch() {
    let mut seqs = SeqCounter::new();
    let mut buf = b"{\"a\":1}\n".to_vec();
    buf.extend_from_slice(b"\xFF\xFEgarbage\n");
    buf.extend_from_slice(b"{\"a\":3}\n");
    let (out, _) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 3, "batch must not be silently aborted");
    assert_eq!(out[2].raw, r#"{"a":3}"#, "lines after the bad one survive");
    assert!(out[1].raw.contains('\u{FFFD}'), "bad line delivered lossy");
}

#[test]
fn leading_bom_is_stripped_for_the_empty_check_and_line_is_kept() {
    let mut seqs = SeqCounter::new();
    // A line that is ONLY a BOM + whitespace must be treated as empty.
    let only_bom = "\u{feff}   \n".as_bytes().to_vec();
    let (out, _) = read_new_lines(&only_bom, ReadCursor::default(), KEY, &mut seqs);
    assert!(out.is_empty(), "BOM-only/blank line is skipped");
    assert_eq!(seqs.next(KEY), 0, "skipped line must not consume a seq");

    // A BOM-prefixed real line is kept (and not double counted).
    let mut seqs2 = SeqCounter::new();
    let bom_line = "\u{feff}{\"k\":1}\n".as_bytes().to_vec();
    let (out2, _) = read_new_lines(&bom_line, ReadCursor::default(), KEY, &mut seqs2);
    assert_eq!(out2.len(), 1);
    assert_eq!(out2[0].seq, 0);
}

#[test]
fn empty_lines_are_skipped_and_do_not_consume_seq() {
    let mut seqs = SeqCounter::new();
    let buf = jsonl(&[r#"{"a":1}"#, "", "   ", r#"{"a":2}"#, ""]);
    let (out, _) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 2, "two blank/whitespace lines dropped");
    assert_eq!(out[0].seq, 0);
    assert_eq!(out[1].seq, 1);
    // Only two seqs were consumed; the next one is 2.
    assert_eq!(seqs.next(KEY), 2);
}

#[test]
fn is_jsonl_and_is_session_json_classify_correctly() {
    let st = ReaderState::new(PathBuf::from("/x"));
    assert!(st.root_of(Path::new("/x/abc.jsonl")).is_some());
    assert!(st.root_of(Path::new("/x/abc.json")).is_none());
    assert!(
        st.root_of(Path::new("/y/abc.jsonl")).is_none(),
        "不在哪一家的根下 ⇒ 不是会话记录"
    );
    assert!(is_session_json(Path::new("/x/1234.json")));
    assert!(!is_session_json(Path::new("/x/1234.jsonl")));
}

/// pidfile 的字节只经适配层翻成一行（`agents::proc_fact`）：会话 id 那一格。
#[test]
fn parse_session_id_extracts_the_field() {
    let sid = |b: &[u8]| {
        crate::agents::local_homes()[0]
            .proc_fact(b)
            .and_then(|f| f.sid)
    };
    let blob = br#"{"sessionId":"abc-123","pid":4242}"#;
    assert_eq!(sid(blob), Some("abc-123".to_string()));
    // Missing field / wrong type / garbage → None.
    assert_eq!(sid(br#"{"pid":1}"#), None);
    assert_eq!(sid(br#"{"sessionId":5}"#), None);
    assert_eq!(sid(b"not json"), None);
}

#[test]
fn torn_line_without_trailing_newline_is_deferred() {
    let mut seqs = SeqCounter::new();
    // Complete line + torn tail (no trailing \n).
    let buf = b"{\"a\":1}\n{\"a\":2,\"tex".to_vec();
    let (out, cur) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    assert_eq!(out.len(), 1, "torn tail must not be emitted");
    assert_eq!(out[0].raw, r#"{"a":1}"#);
    assert_eq!(
        cur.consumed, 8,
        "consumed stops after the complete line, not at EOF"
    );
    assert_eq!(cur.seen_len, buf.len() as u64, "seen_len covers the tail");

    // The tail completes (plus one more full line) — emitted exactly once,
    // seq continuous across the deferral.
    let mut healed = buf.clone();
    healed.extend_from_slice(b"t\":\"x\"}\n{\"a\":3}\n");
    let (out2, cur2) = read_new_lines(&healed, cur, KEY, &mut seqs);
    assert_eq!(out2.len(), 2);
    assert_eq!(out2[0].raw, r#"{"a":2,"text":"x"}"#);
    assert_eq!(out2[0].seq, 1);
    assert_eq!(out2[1].seq, 2);
    assert_eq!(cur2.consumed, healed.len() as u64);
}

#[test]
fn torn_multibyte_tail_does_not_decay_into_replacement_char() {
    let mut seqs = SeqCounter::new();
    let full = "{\"t\":\"文\"}\n".as_bytes(); // 文 = E6 96 87
    let torn = &full[..7]; // cut inside the multibyte sequence
    let (out, cur) = read_new_lines(torn, ReadCursor::default(), KEY, &mut seqs);
    assert!(out.is_empty(), "mid-multibyte torn tail must be deferred");
    assert_eq!(cur.consumed, 0);

    let (out2, cur2) = read_new_lines(full, cur, KEY, &mut seqs);
    assert_eq!(out2.len(), 1);
    assert_eq!(out2[0].raw, "{\"t\":\"文\"}", "no U+FFFD after healing");
    assert_eq!(cur2.consumed, full.len() as u64);
}

#[test]
fn fully_unterminated_single_line_is_deferred() {
    // A file whose only content is a line still being written: nothing is
    // complete yet, so nothing is emitted and the cursor stays put.
    let mut seqs = SeqCounter::new();
    let buf = br#"{"only":1}"#.to_vec();
    let (out, cur) = read_new_lines(&buf, ReadCursor::default(), KEY, &mut seqs);
    assert!(out.is_empty(), "unterminated line is deferred, not emitted");
    assert_eq!(cur.consumed, 0, "consumed must not advance past the tail");
    assert_eq!(cur.seen_len, buf.len() as u64);
    assert_eq!(seqs.next(KEY), 0, "deferral must not consume a seq");
}

// === 远端会话生命周期 ===

/// ★★ **「盯着的目录被换掉」这条路必须有人重挂 + 重扫。**
///
/// # 这条判据够得到什么、够不到什么（先说清）
///
/// 够不到：**它真的听得见新 inode 吗** —— 那是 inotify 的运行期事实，
/// 只有真起后端、真删目录才验得出来（`tests/e2e/backend-sessions-rewatch.sh` 四组对照）。
/// 够得到：**那两件事还在不在代码里**。删掉任一件，e2e 会红 —— 但 e2e 不在 `cargo test` 里，
/// 有人只跑单测就会以为没事。⇒ 这条是给「改到这附近的人」的第一道提醒。
///
/// ⚠ 判据自己的失效方式：钉字符串会被注释喂绿 ⇒ 剥掉注释再钉（本仓第 N 次防它）。
#[test]
fn the_rewatch_path_still_exists_with_its_rescan() {
    let src = include_str!("../../../src/backend/observe/watcher.rs");
    let prod: String = src
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && !t.starts_with("///")
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        prod.contains("fn rewatch_sessions("),
        "`rewatch_sessions` 没了 —— `sessions/` 被 rm+mkdir 之后后端会**活着、不吭声**\n             \
             （inotify 的 watch 绑在 inode 上）。那正是 `#60` 全链台架九拍拿不到读数的原因。"
    );
    // 调用点在（只有函数、没人调 = 死代码，e2e 会红但单测看不见）。
    assert!(
        prod.matches("rewatch_sessions(").count() >= 2,
        "`rewatch_sessions` 只有定义、没有调用点。"
    );
    // 重扫在：只重挂不重扫的话，「重建 → 挂上」之间写进去的文件永远捞不回来
    //（D 阶段变异 M23：只删这一步，前三组 e2e **全绿**，是第四组逼出来的）。
    let body_start = prod.find("fn rewatch_sessions(").expect("上面已确认存在");
    let body = &prod[body_start..(body_start + 2000).min(prod.len())];
    assert!(
        body.contains("fs::walk(sessions)"),
        "重挂之后没有重扫 —— 「重建 → 挂上」之间那段窗口期里写进去的 pidfile 会永远丢。"
    );
    // 父目录的耳朵在（听不见子目录出现/消失，重挂就永远不会被触发）。
    // 挂法从 `watch_loop` 里的一行搬进可重入的 `rewatch_agent_home`（针随之换）。
    assert!(
        prod.contains("watch(agent_home, RecursiveMode::NonRecursive)"),
        "没有监视 `agent_home` 本身 —— 那 `sessions/` 出现或被换掉时没有任何事件会来。"
    );
}

/// ★★★ **每一处 `.watch(` 都要回答「目录被换 inode 了怎么办」** —— 登记表。
///
/// # 为什么立这张表
///
/// 08-13 一天之内**同一个形状踩了三次**：`sessions/`（第十拍）· tmux socket 目录
///（第二十二拍）· `projects/`（第二十三拍）。前两次是**撞出来的**，第三次是
/// 「把挂点全列一遍、逐个对照有没有重挂路径」**查出来的**。
///
/// ⇒ 与其等第四次，不如把那次清点**固化**：本表锁住生产段 `.watch(` 的**处数与归属**。
/// 加一处就会红 —— 红了不是坏事，是让加的人**先回答那个问题**再往下写。
///
/// ⚠ 症状为什么值得这么防：inotify 的 watch 绑在 **inode** 上，目录被删掉重建之后
/// 那一路的事件**永远不来，且没有任何错误**。三次的表现分别是「永不宣告会话」
///「看不见新 tmux server」「会话还在但内容不动了」——**每一个都不报错**。
///
/// # 今天的 8 处（7 → 8：账号 manifest 所在目录；8 → 9：`agent_home` 那一处挪进可重入挂法、多一道它的上一层；
/// 9 → 8：账号目录那一处删了，改走 `rewatch_agent_home`（`AccountsEar`）—— 少的就是它；
/// 8 → 9：`SubdirsEar::arm_subs` 挂各号目录（盯凭据文件）；托管终端那一层 `hosts/` 也走 `SubdirsEar`，处数不变）
///
/// | 处 | 归属 | 换 inode 怎么办 |
/// |---|---|---|
/// | `rewatch_dir` | **可重入挂法本体** | 就是它负责 |
/// | `watch_sock_dir_if_present` | socket 目录专用（多一条「目录没了翻记账」） | 同上 |
/// | `rewatch_sessions` | `sessions/` 专用（多一件事：挂上顺带重扫 pidfile） | 同上 |
/// | `rewatch_agent_home` 挂它本身那一道 | **父目录的耳朵**（`sessions/` · `projects/` 出现/消失的唯一信号源）；账号目录也走它；可重入 | 就是它负责（它自己后建 / 被换 ⇒ 由下一行那道上一层耳朵送事件来） |
/// | `rewatch_agent_home` 挂它上一层那一道 | `agent_home` 起来时不在 ⇒ 等它出现（与 socket 目录的父同形；挂上不摘） | 上一层被换掉 = 家目录那一级没了，**不在这一族** |
/// | `arm_ears` 里 socket 目录的**父**（从 `watch_loop` 挪进去，起步与「重新对齐」共用） | 等 socket 目录出现 | 同上 |
/// | `HomeEars::arm` 里 `sessions` 起步那次 | 起步挂一次，之后归 `rewatch_sessions` | 已有 |
/// | `watch_loop` 里 tmux socket **所在目录**（P3 复活探测） | 一次性触发器，socket 换 inode 由上面那条目录耳朵覆盖 | 已有 |
/// | `SubdirsEar::arm_subs` 里各子目录 | 账号目录（`AccountsEar`）下各号目录：盯凭据文件（登录完成那一刻推一帧）；托管终端那一层（`HostsEar`）下各托管终端的家：盯 `facts.json`（事实一改重对打标） | 子目录被删重建 ⇒ 上一层里那一格事件到 `on_path` ⇒ `arm_subs` 按盘上此刻重挂（不在了的先摘） |
#[test]
fn every_watch_site_answers_the_inode_swap_question() {
    let src = include_str!("../../../src/backend/observe/watcher.rs");
    // 生产段 = 测试模块之前（`guard_core::production_code` 在这里不能用：本条就住在测试模块里）。
    let cut = src
        .find("\n#[cfg(test)]")
        .map(|i| src[i..].find("\nmod ").map(|j| i + j).unwrap_or(i));
    let prod = match cut {
        Some(i) => &src[..i],
        None => src,
    };
    let sites = prod.matches(".watch(").count();
    assert_eq!(
        sites, 9,
        "生产段 `.watch(` 有 {sites} 处（登记表记着 9 处）。\n             \
             ⇒ **加了一处就来回答这个问题**：那个目录被删掉重建（换 inode）之后，\n             \
             它还收得到事件吗？收不到就走 `rewatch_dir`；确实不需要就把理由写进本条头注的表里。\n             \
             ⚠ 08-13 同一个形状踩了三次，三次的症状都是**不报任何错**：\n             \
             「永不宣告会话」「看不见新 tmux server」「会话还在但内容不动了」。"
    );
    // 三个可重入挂法必须都在（删掉任一个，上面的计数会跟着变，但报错要说得准）。
    for f in [
        "fn rewatch_dir(",
        "fn rewatch_sessions(",
        "fn watch_sock_dir_if_present(",
        "fn rewatch_agent_home(",
    ] {
        assert!(
            prod.contains(f),
            "可重入挂法 {f} 不见了 —— 那一路的重挂就没人做了"
        );
    }
}

/// ★★ socket 目录**被删掉再重建**时，watch 必须跟着换到新 inode。
///
/// # 为什么这条是结构判据而不是 e2e
///
/// 要真跑它得有一个**私有 socket 目录**（不然就得删用户真实的 `/tmp/tmux-<uid>`），
/// 而私有 socket 目录只能靠 `TMUX_TMPDIR` —— 那正是 `C7i` **零例外**禁止的东西
/// （`e2e_gate_registry::no_e2e_suite_isolates_with_tmux_tmpdir` 拦下了 e2e 那一版）。
/// ⇒ 红线与覆盖面冲突时本仓选红线，**换判据落在哪一层**。
///
/// ⚠ **如实记损失**：运行期行为 08-13 手工验过一次（删目录 → 起新 server ⇒
/// 修前新 server 一帧收不到、修后收得到），**没有进 CI**。这里钉的是那两处形状。
///
/// # 钉哪两处
///
/// ① 事件条件里**不许**再有 `&& !sock_dir_watched` —— 目录被换掉时那个标志仍是 true，
///    加上它等于把重挂整个短路（这正是首版的 bug）；
/// ② `watch_sock_dir_if_present` 必须**先 `unwatch` 再 `watch`** ——
///    分辨不出「同 inode 的普通事件」与「换了 inode」，重挂同一个无害、漏挂新的致命。
#[test]
fn the_socket_dir_watch_survives_an_inode_swap() {
    let src = include_str!("../../../src/backend/observe/watcher.rs");
    let prod: String = src
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && !t.starts_with("///")
        })
        .collect::<Vec<_>>()
        .join("\n");
    // ⚠⚠ 针**运行时拼**：写成字面量的话，**本条自己的诊断文案**里那个串也会进语料
    //   ⇒ 判据恒红（08-13 实测栽了一次）。隔壁 `wire.rs` 的同族判据逐字记着这条：
    //   「判据扫自己所在的文件时，它写下的每一个例子都会变成语料」。
    //   ⚠ 而 `guard_core::production_code` 在这里**救不了**：它剥的是 `#[cfg(test)] mod`，
    //   而本条**就住在那个 mod 里** —— 剥完连要找的生产代码一起没了（首版又栽在这）。
    let short_circuit = format!("p == sock_dir.as_path() {} !sock_dir_watched", "&&");
    assert!(
        !prod.contains(short_circuit.as_str()),
        "事件条件里又出现了 `&& !sock_dir_watched` —— 目录被删掉再重建时那个标志仍是 true，\n             \
             这会把重挂整个短路，于是**新起的 tmux server 一帧都收不到**（08-13 实测过）。"
    );
    let at = prod
        .find("fn watch_sock_dir_if_present(")
        .expect("`watch_sock_dir_if_present` 不在了 —— 那是 socket 目录耳朵的唯一挂点");
    let body = &prod[at..(at + 1200).min(prod.len())];
    // ⚠ **数两处、不找第一处**：函数里有**两个** `unwatch(sock_dir)` ——
    //   一个在「目录没了」那支（翻记账），一个在重挂之前。首版用 `find` 取第一处，
    //   于是删掉重挂那处、变异**照样绿**（第一处顶了包）。这是本会话反复撞的
    //   「针在窗口内不唯一」那一族。
    let n_unwatch = body.matches("unwatch(sock_dir)").count();
    assert_eq!(
        n_unwatch, 2,
        "`watch_sock_dir_if_present` 里 `unwatch(sock_dir)` 应恰好 2 处\n             \
             （① 目录没了 ⇒ 翻记账；② 重挂之前 ⇒ 换 inode 时挂得上新的），实得 {n_unwatch}"
    );
    let watch_at = body
        .find("watch(sock_dir,")
        .expect("没有 `watch` —— 那它什么都没挂");
    let last_unwatch = body.rfind("unwatch(sock_dir)").expect("上面已确认有两处");
    assert!(
        last_unwatch < watch_at,
        "重挂前那次 `unwatch` 必须排在 `watch` **之前** —— 反了等于先挂再解，白挂一次"
    );
}

/// 同 pidfile 原地换 sid（/clear）：旧 sid 立即 Removed、新 sid Added，
/// active_sids 恰含新 sid（跨机审计实锤的假 live 泄漏回归测试）。
#[cfg(target_os = "linux")]
#[test]
fn sid_change_in_place_retires_old_sid() {
    let dir = std::env::temp_dir().join(format!("ccm-sidchange-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let path = dir.join(format!("{pid}.json"));

    let write = |sid: &str| {
        std::fs::write(
            &path,
            format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#),
        )
        .unwrap();
    };
    write("sid-1");
    process_session_added(&path, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })) if sid == "sid-1")
    );
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionPrimed(_))),
        "读完那一帧紧跟着宣告（夹具没有池：就地读完）"
    );

    write("sid-2"); // /clear：同文件重写 sessionId
    process_session_added(&path, &mut state, &mut sink);
    assert!(
        // ★ S0：原地换 sid 的 removed 必须带 `Superseded`——monitor 靠它区分
        // 「死了（tmux 还在 ⇒ 灰点）」和「被顶替了（⇒ 直接归档）」。
        // 顶替它的是谁也说（`by`）：同一个进程、同一个终端里新起的那份记录，客户端照它跟过去，不自己拿 pid 对。
        matches!(rx.try_recv(), Ok(Frame::SessionLeft(crate::wire::SessionLeft { sid, face }))
            if sid == "sid-1" && face.life == crate::wire::WireLife::Ended { by: Some("sid-2".into()) }),
        "old sid must be retired BEFORE the new announcement, naming the one that replaced it"
    );
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })) if sid == "sid-2")
    );
    assert!(!state.active_sids.contains("sid-1"));
    assert!(state.active_sids.contains("sid-2"));
    assert_eq!(state.sessions.len(), 1);

    std::fs::remove_dir_all(&dir).ok();
}

/// pidfile 的工作目录是这台家里的 `autostart/` ⇒ 不宣告成会话（与历史页同一条判据）；同一个活进程换个目录就照常宣告。
/// 只把那个目录的字符串写进临时目录里的 pidfile，不碰那个目录本身。
#[cfg(target_os = "linux")]
#[test]
fn a_pidfile_in_the_hidden_dir_is_not_announced() {
    let hidden = crate::platform::paths::data_home()
        .expect("测试环境有家目录")
        .join("autostart");
    let dir = std::env::temp_dir().join(format!("ccm-hiddencwd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let path = dir.join(format!("{pid}.json"));
    let write = |sid: &str, cwd: &str| {
        let body = serde_json::json!({
            "pid": pid, "sessionId": sid, "cwd": cwd, "kind": "interactive", "procStart": ticks.to_string(),
        });
        std::fs::write(&path, body.to_string()).unwrap();
    };

    write("sid-hidden", &hidden.to_string_lossy());
    assert!(!process_session_added(&path, &mut state, &mut sink));
    assert!(rx.try_recv().is_err(), "藏起来的那一趟不许出帧");
    assert!(state.active_sids.is_empty());

    write("sid-shown", "/x");
    process_session_added(&path, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })) if sid == "sid-shown")
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 叫这条会话什么跟着读到的记录走（没在看的会话行不上流，照读、照记）：人说的第一句 ⇒ 名字变成它（一帧 `session_status`）；
/// 来了标题记录 ⇒ 换成标题。项目那一格一直带着。
#[test]
fn the_session_name_follows_the_records_even_when_nobody_watches() {
    let dir = std::env::temp_dir().join(format!("ccm-name-follows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.clone());
    let path = dir.join("sess-1.jsonl");
    state.active_sids.insert("sess-1".to_string());
    state.sessions.insert(
        dir.join("1.json"),
        SessionEntry {
            pid: 1,
            sid: "sess-1".into(),
            status: None,
            activity: None,
            since: None,
            facts: crate::history::search_rules::LabelFacts {
                project_dir: Some("/w/proj".into()),
                ..Default::default()
            },
            path: Some(path.to_string_lossy().into_owned()),
            beat: std::time::SystemTime::now(),
            frozen: false,
            attachable: None,
            held: Held::Writer,
        },
    );
    watch_sessions(
        0,
        crate::wire::WatchAsk {
            sids: vec!["other".into()],
            ..Default::default()
        },
        &mut state,
        &mut sink,
    );
    let names = |rx: &mut FrameRx| {
        let mut got = Vec::new();
        while let Ok(f) = rx.try_recv() {
            match f {
                Frame::SessionStatus(crate::wire::SessionStatus { name_face, .. }) => {
                    got.push(serde_json::to_value(&name_face).unwrap())
                }
                Frame::Line(_) => panic!("没在看的会话行上了流"),
                _ => {}
            }
        }
        got
    };
    names(&mut rx);
    assert_eq!(
        state.name_face("sess-1").label.0,
        copy_core::copy_text("history.row.untitled", &[]),
        "没起名、没说过话 ⇒ 文案表那一句"
    );
    let lines = [
        r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-09T01:30:01.000Z","message":{"role":"user","content":"修一下登录"}}"#,
        r#"{"type":"user","uuid":"u-2","timestamp":"2026-10-09T01:30:02.000Z","message":{"role":"user","content":"第二句不算"}}"#,
        r#"{"type":"ai-title","aiTitle":"登录修复","sessionId":"sess-1"}"#,
        // 人在 Claude 里 `/rename` 写的那一条不改名：改名只认 monitor 那一格。
        r#"{"type":"custom-title","customTitle":"Claude 里改的","sessionId":"sess-1"}"#,
    ];
    std::fs::write(&path, lines.map(|l| format!("{l}\n")).concat()).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(
        names(&mut rx),
        vec![
            serde_json::json!({"label": "修一下登录", "title": "proj 修一下登录"}),
            serde_json::json!({"label": "登录修复", "title": "proj 登录修复"}),
        ]
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 同 sid 多 pidfile（resume 原进程未死）：删一个不发 Removed（引用计数），
/// 删第二个才 Removed 恰一次。
#[cfg(target_os = "linux")]
#[test]
fn same_sid_two_pidfiles_refcount() {
    let dir = std::env::temp_dir().join(format!("ccm-refcount-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));

    // 两个 pidfile 同 sid（借同一真实存活 pid；path key 不同即两个 entry）
    let p1 = dir.join(format!("{pid}.json"));
    // 第二个 pidfile 放子目录（path key 不同、file_stem 仍是 pid 数字）
    let sub = dir.join("dup");
    std::fs::create_dir_all(&sub).unwrap();
    let p2 = sub.join(format!("{pid}.json"));
    let body = format!(
        r#"{{"pid":{pid},"sessionId":"shared-sid","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#
    );
    std::fs::write(&p1, &body).unwrap();
    std::fs::write(&p2, &body).unwrap();
    process_session_added(&p1, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })) if sid == "shared-sid")
    );
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionPrimed(_))),
        "读完那一帧紧跟着宣告（夹具没有池：就地读完）"
    );
    process_session_added(&p2, &mut state, &mut sink);
    // 第二个 pidfile：同一个会话已经宣告过 ⇒ 只记账，一帧都不发（也没有误发的 Removed）。
    assert!(
        rx.try_recv().is_err(),
        "second pidfile announces nothing (no second Added, no spurious Removed)"
    );
    assert_eq!(state.sessions.len(), 2);

    // 删第一个 → 仍被 p2 引用 → 不发 Removed
    process_session_removed(&p1, &mut state, &mut sink);
    assert!(
        rx.try_recv().is_err(),
        "no Removed while another pidfile holds the sid"
    );
    assert!(state.active_sids.contains("shared-sid"));

    // 删第二个 → 归零 → Removed 恰一次
    process_session_removed(&p2, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionLeft(crate::wire::SessionLeft { sid, face }))
        if sid == "shared-sid" && face.life == crate::wire::WireLife::Ended { by: None })
    );
    assert!(!state.active_sids.contains("shared-sid"));
    assert!(rx.try_recv().is_err());

    std::fs::remove_dir_all(&dir).ok();
}

/// 常规 added/removed 回归：单 pidfile 的生命周期。
#[cfg(target_os = "linux")]
#[test]
fn plain_lifecycle_regression() {
    let dir = std::env::temp_dir().join(format!("ccm-plainlife-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let path = dir.join(format!("{pid}.json"));
    std::fs::write(
        &path,
        format!(r#"{{"pid":{pid},"sessionId":"solo","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&path, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, .. })) if sid == "solo")
    );
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionPrimed(_))),
        "读完那一帧紧跟着宣告（夹具没有池：就地读完）"
    );
    process_session_removed(&path, &mut state, &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionLeft(crate::wire::SessionLeft { sid, face }))
        if sid == "solo" && face.life == crate::wire::WireLife::Ended { by: None })
    );
    assert!(state.sessions.is_empty() && state.active_sids.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// 「只算活着的」只有一个判活口（`history::live_table::author_check`）：账上那一份活不活与活会话表那一行同一判。
/// 造法：宣告过的 pidfile 改记一个对不上的 `procStart`（进程还在、可不是写它的那一条）⇒ 表判它不活；
/// watcher 对账（`reconcile_sessions`）照同一判摘下它、交出去的那一态也不再说它活着。
#[cfg(target_os = "linux")]
#[test]
fn the_ledger_judges_alive_the_way_the_live_table_does() {
    let dir = std::env::temp_dir().join(format!("ccm-alive1-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("projects")).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let path = dir.join(format!("{pid}.json"));
    let write = |start: u64| {
        std::fs::write(
            &path,
            format!(r#"{{"pid":{pid},"sessionId":"al-sid","cwd":"/x","kind":"interactive","procStart":"{start}","status":"busy"}}"#),
        )
        .unwrap();
    };
    write(ticks);
    process_session_added(&path, &mut state, &mut sink);
    assert!(state.heard("al-sid").is_some(), "核上了 ⇒ 活着");
    while rx.try_recv().is_ok() {}
    write(ticks + 1);
    let kind = crate::agents::claudecode::AGENT_KIND;
    assert!(
        crate::history::live_table::author_check(kind, pid, Some(ticks + 1), &path).is_err(),
        "表那一判：不是写它的那一条"
    );
    // 账上那一份记的也是这个对不上的启动时刻（PID 复用那一形：进程在，可不是它）⇒ 交出去的那一态不算它。
    for e in state.sessions.values_mut() {
        e.held = Held::Pidfile {
            kind,
            recorded: Some(ticks + 1),
        };
    }
    assert_eq!(state.heard("al-sid"), None, "账上那一份同一判：不活");
    reconcile_sessions(&dir, &mut state, &mut sink, None);
    assert_eq!(state.heard("al-sid"), None, "watcher 同一判：不活");
    assert!(
        std::iter::from_fn(|| rx.try_recv().ok())
            .any(|f| matches!(f, Frame::SessionLeft(crate::wire::SessionLeft { ref sid, .. }) if sid == "al-sid")),
        "摘下"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 宣告那张脸带上这条会话跑在哪个号下（宣告那一刻问 [`Reactions::account_of`] 一声）：界面徽章只读这一格，起停不再回头问。
/// 判不出号（没接上判号那一手 / 它说不知道）⇒ 那一格不上线。真判号（进程环境对账号库）的判据住账号库那一侧
/// （`library_tests::an_announced_process_is_attributed_to_the_account_whose_dir_it_runs_under`）。
#[cfg(target_os = "linux")]
#[test]
fn the_announcement_says_which_account_the_session_runs_under() {
    let dir = std::env::temp_dir().join(format!("ccm-acctannounce-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let announce = |account_of: Option<AccountOf>, sid: &str| {
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(dir.join("projects"));
        if let Some(f) = account_of {
            state.account_of = f;
        }
        let path = dir.join(format!("{pid}.json"));
        std::fs::write(
            &path,
            format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/x","procStart":"{ticks}"}}"#),
        )
        .unwrap();
        process_session_added(&path, &mut state, &mut sink);
        let got = match rx.try_recv() {
            Ok(Frame::SessionAdded(a)) => a.face.account,
            other => panic!("expected SessionAdded, got {other:?}"),
        };
        // 之后那几张活的脸（在干什么变了）照旧带宣告时判的号。
        let later = state.live_face(sid).account;
        (got, later)
    };
    let b = Some("b".to_string());
    assert_eq!(
        announce(Some(|_, _| Some("b".to_string())), "acct-b"),
        (b.clone(), b)
    );
    assert_eq!(
        announce(Some(|_, _| None), "acct-unknown"),
        (None, None),
        "判号那一手说不知道 ⇒ 不说"
    );
    assert_eq!(
        announce(None, "acct-unjudged"),
        (None, None),
        "没接上判号那一手（夹具缺省）⇒ 不说"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// === status 透传 ===

/// 宣告帧带初始 status；同 pidfile modify：status 变 → session_status 帧、
/// 不变 → 静默（幂等早退保留）。
#[cfg(target_os = "linux")]
#[test]
fn status_diff_emits_session_status_frame() {
    use crate::agents::SessionActivity;
    let dir = std::env::temp_dir().join(format!("ccm-status-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("projects")).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join(format!("{pid}.json"));
    let write = |status: &str, waiting: Option<&str>| {
        let w = waiting
            .map(|x| format!(r#","waitingFor":"{x}""#))
            .unwrap_or_default();
        std::fs::write(
            &pidfile,
            format!(
                r#"{{"pid":{pid},"sessionId":"st-sid","cwd":"/p","procStart":"{ticks}","status":"{status}"{w}}}"#
            ),
        )
        .unwrap();
    };
    write("busy", None);
    process_session_added(&pidfile, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionAdded(crate::wire::SessionAdded {
            sid,
            face,
            background,
            ..
        })) => {
            assert_eq!(sid, "st-sid");
            assert_eq!(
                face.life,
                crate::wire::WireLife::Live {
                    activity: Some(SessionActivity::Working)
                },
                "适配层翻好的活动态"
            );
            assert!(!background, "不写 kind ⇒ 交互");
        }
        other => panic!("expected SessionAdded, got {other:?}"),
    }
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionPrimed(_))),
        "读完那一帧紧跟着宣告（夹具没有池：就地读完）"
    );
    // 同内容 modify → 静默
    process_session_added(&pidfile, &mut state, &mut sink);
    assert!(rx.try_recv().is_err(), "status 未变不发帧");
    // status 变 → session_status 帧
    write("waiting", Some("permission prompt"));
    process_session_added(&pidfile, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionStatus(s)) => {
            assert_eq!(s.sid, "st-sid");
            assert_eq!(
                s.face.life,
                crate::wire::WireLife::Live {
                    activity: Some(SessionActivity::NeedsYou)
                }
            );
        }
        other => panic!("expected SessionStatus, got {other:?}"),
    }
    // 再变回 → 再发
    write("idle", None);
    process_session_added(&pidfile, &mut state, &mut sink);
    assert!(matches!(
        rx.try_recv(),
        Ok(Frame::SessionStatus(crate::wire::SessionStatus {
            face,
            ..
        })) if face.life == crate::wire::WireLife::Live { activity: Some(SessionActivity::Idle) }
    ));
    std::fs::remove_dir_all(&dir).ok();
}

/// ★ 在等什么那一格（`session_status.waiting_for` 与专为它照抄的 pidfile 原词）删干净：手写源码里一处不剩。
/// 正控：同一趟扫描认得出 pidfile 那个词还在适配层里读（翻成等的是什么框）。
#[test]
fn the_waiting_for_cell_is_gone_from_the_hand_written_sources() {
    // 手写的 Rust 源码整棵（src/：后端 · 共用契约 · 壳）。
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files: Vec<(std::path::PathBuf, String)> = guard_core::scan_tree!(&src, &["rs"]);
    let hits = |needle: &str| -> Vec<String> {
        files
            .iter()
            .filter(|(_, s)| s.contains(needle))
            .map(|(p, _)| p.display().to_string())
            .collect()
    };
    assert!(
        hits("\"waitingFor\"")
            .iter()
            .any(|p| p.ends_with("claudecode/pidfile.rs")),
        "正控：适配层读 pidfile 那个词的那一处该扫得到"
    );
    // 线上那一格 · watcher 账上照抄的那一格与挑它的那一判 · 照抄 pidfile 原词那一格 · 壳日志那一项。
    for needle in [
        "waiting_for: Option<String>",
        "fn waiting_for(",
        "waiting_word",
        "waiting_for={",
    ] {
        assert_eq!(hits(needle), Vec::<String>::new(), "「{needle}」还在");
    }
}

/// 在 monitor 里改的名（这台的注解）是第一档：注解那份文件动了重读 ⇒ 改了名的活会话一帧 `session_status`；没变的不发。
/// 宣告时也并上注解（记录里的标题 · 第一句走清单缓存，与历史清单同一份扫描）。
#[cfg(target_os = "linux")]
#[test]
fn a_custom_title_in_the_annotations_renames_a_live_session() {
    let dir = std::env::temp_dir().join(format!("ccm-rename-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("projects")).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let note = |t: Option<&str>| {
        let mut table = crate::history::history_annotations::Table::new();
        table.insert(
            "rn-sid".into(),
            crate::history::history_annotations::Entry {
                custom_title: t.map(str::to_string),
                ..Default::default()
            },
        );
        table
    };
    state.annotations = note(Some("甲"));
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"rn-sid","cwd":"/w/proj","procStart":"{ticks}","status":"busy"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionAdded(crate::wire::SessionAdded { name_face, .. })) => assert_eq!(
            serde_json::to_value(&name_face).unwrap(),
            serde_json::json!({"label": "甲", "title": "proj 甲"})
        ),
        other => panic!("expected SessionAdded, got {other:?}"),
    }
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionPrimed(_))),
        "读完那一帧紧跟着宣告（夹具没有池：就地读完）"
    );
    state.reload_annotations((note(Some("甲")), Default::default()), &mut sink);
    assert!(rx.try_recv().is_err(), "名字没变不发帧");
    state.reload_annotations((note(Some("乙")), Default::default()), &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionStatus(crate::wire::SessionStatus {
            name_face, face, ..
        })) => {
            assert_eq!(name_face.label.0, "乙");
            assert_eq!(
                face.life,
                crate::wire::WireLife::Live {
                    activity: Some(crate::agents::SessionActivity::Working)
                },
                "整份脸照记着的那一态带全"
            );
        }
        other => panic!("expected SessionStatus, got {other:?}"),
    }
    state.reload_annotations((note(None), Default::default()), &mut sink);
    assert!(
        matches!(rx.try_recv(), Ok(Frame::SessionStatus(crate::wire::SessionStatus { name_face, .. })) if name_face.label.0 == copy_core::copy_text("history.row.untitled", &[])),
        "改的名删了 ⇒ 落回下一档（记录里什么都没有 ⇒ 文案表那一句）"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// === tail-only 模式 ===

/// tail-only 初扫：宣告帧带 path、零行帧；随后追加的新行 seq == 初扫时完整
/// 行数 L（行号语义）；末尾残行不计数（torn-line 语义）。
#[cfg(target_os = "linux")]
#[test]
fn tail_only_primes_cursor_and_new_line_seq_is_line_number() {
    let dir = std::env::temp_dir().join(format!("ccm-tailonly-{}", std::process::id()));
    let proj = dir.join("projects").join("proj-x");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    // 既有历史：3 个完整行 + 1 个残行（残行不计数 → L=3）
    let jsonl = proj.join("tail-sid.jsonl");
    std::fs::write(&jsonl, b"{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n{\"torn").unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects")); // --tail-only
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"tail-sid","cwd":"/p","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    // ① 宣告帧带 path（不等预读）
    match rx.try_recv() {
        Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, path, .. })) => {
            assert_eq!(sid, "tail-sid");
            assert_eq!(path.as_deref(), Some(jsonl.to_string_lossy().as_ref()));
        }
        other => panic!("expected SessionAdded, got {other:?}"),
    }
    // ①' 预读读完那一帧带完整行数 L（快照完整性校验用）
    match rx.try_recv() {
        Ok(Frame::SessionPrimed(crate::wire::SessionPrimed { sid, path, lines })) => {
            assert_eq!(sid, "tail-sid");
            assert_eq!(path.as_deref(), Some(jsonl.to_string_lossy().as_ref()));
            assert_eq!(lines, Some(3), "读完那一帧带预读时的完整行数 L");
        }
        other => panic!("expected SessionPrimed, got {other:?}"),
    }
    // ② 零行帧（历史被 prime 吸收）
    assert!(rx.try_recv().is_err(), "tail-only 初扫不得发行帧");
    // ③ 补全残行 + 追加新行 → 唯一行帧 seq==3（残行补全后成为第 3 行，0-based）
    std::fs::write(
        &jsonl,
        b"{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n{\"torn\":true}\n{\"new\":1}\n",
    )
    .unwrap();
    process_jsonl(&jsonl, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::Line(crate::wire::Line {
            seq, byte_offset, ..
        })) => {
            assert_eq!(seq, 3, "残行补全行的 seq 应为初扫完整行数 L=3");
            // 帧上不再带原文 ⇒ 由末端字节认出它就是补全的那一行（`{"torn":true}\n` 收尾处）。
            assert_eq!(byte_offset, 38);
        }
        other => panic!("expected Line, got {other:?}"),
    }
    match rx.try_recv() {
        Ok(Frame::Line(crate::wire::Line { seq, .. })) => assert_eq!(seq, 4),
        other => panic!("expected Line, got {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// bg 会话照宣告、历史照样不重放（宣告带元信息+path+lines，历史零行帧）。
#[cfg(target_os = "linux")]
#[test]
fn with_bg_and_tail_only_combined() {
    let dir = std::env::temp_dir().join(format!("ccm-combo-{}", std::process::id()));
    let proj = dir.join("projects").join("proj-c");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    std::fs::write(proj.join("combo-sid.jsonl"), b"{\"h\":1}\n{\"h\":2}\n").unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects")); // 双开
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"combo-sid","cwd":"/p","kind":"bg","name":"任务","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, path, .. })) => {
            assert_eq!(sid, "combo-sid");
            assert!(path.is_some());
        }
        other => panic!("expected SessionAdded, got {other:?}"),
    }
    assert!(
        matches!(
            rx.try_recv(),
            Ok(Frame::SessionPrimed(crate::wire::SessionPrimed {
                lines: Some(2),
                ..
            }))
        ),
        "读完那一帧带 L"
    );
    assert!(rx.try_recv().is_err(), "tail-only：历史零行帧");
    std::fs::remove_dir_all(&dir).ok();
}

// === --with-bg 放行 + 帧元信息 ===

#[cfg(target_os = "linux")]
#[test]
fn with_bg_announces_bg_with_metadata() {
    let dir = std::env::temp_dir().join(format!("ccm-withbg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects")); // --with-bg
    let path = dir.join(format!("{pid}.json"));
    std::fs::write(
        &path,
        format!(r#"{{"pid":{pid},"sessionId":"bg-sid","cwd":"/proj/x","kind":"bg","jobId":"j","name":"评估任务","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&path, &mut state, &mut sink);
    match rx.try_recv() {
        Ok(Frame::SessionAdded(crate::wire::SessionAdded {
            sid,
            background,
            cwd,
            name,
            name_face,
            ..
        })) => {
            assert_eq!(sid, "bg-sid");
            assert!(background, "后台会话那一格由适配层判好");
            assert_eq!(cwd.as_deref(), Some("/proj/x"));
            assert_eq!(name.as_deref(), Some("评估任务"));
            assert_eq!(
                name_face.label.0, "评估任务",
                "后台会话叫 pidfile 名：后端定、帧上交出"
            );
        }
        other => panic!("expected SessionAdded with metadata, got {other:?}"),
    }
    assert!(state.active_sids.contains("bg-sid"), "bg 行要能流出");
    // 同一 sid 来了人坐着的那一份 ⇒ 不再是后台，pidfile 名跟着去掉，推一帧新名字。
    while rx.try_recv().is_ok() {}
    // 另一份进程状态文件（文件名就是 pid，放另一个目录）。
    std::fs::create_dir_all(dir.join("again")).unwrap();
    let again = dir.join("again").join(format!("{pid}.json"));
    std::fs::write(
        &again,
        format!(r#"{{"pid":{pid},"sessionId":"bg-sid","cwd":"/proj/x","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&again, &mut state, &mut sink);
    let mut renamed = None;
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionStatus(st) = f {
            renamed = Some(st.name_face.label.0);
        }
    }
    let renamed = renamed.expect("交互那一份来了 ⇒ 推一帧新名字");
    assert_ne!(renamed, "评估任务");
    assert_eq!(state.name_face("bg-sid").label.0, renamed);
    std::fs::remove_dir_all(&dir).ok();
}

/// 宣告帧的项目目录读记录开头那一条（后面进了子目录也不漂，也不是 pidfile 那一格）；记录还没写出来 ⇒ pidfile 记的起会话目录。
#[cfg(target_os = "linux")]
#[test]
fn session_added_carries_the_project_dir_from_the_record_head() {
    let dir = std::env::temp_dir().join(format!("ccm-projdir-added-{}", std::process::id()));
    let proj = dir.join("projects").join("-a-proj");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let pidfile = dir.join(format!("{pid}.json"));
    let announce = |sid: &str| {
        std::fs::write(
            &pidfile,
            format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/launched/here","procStart":"{ticks}"}}"#),
        )
        .unwrap();
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(dir.join("projects"));
        process_session_added(&pidfile, &mut state, &mut sink);
        match rx.try_recv() {
            Ok(Frame::SessionAdded(crate::wire::SessionAdded {
                cwd, project_dir, ..
            })) => (cwd, project_dir),
            other => panic!("expected SessionAdded, got {other:?}"),
        }
    };
    let rec = |cwd: &str| format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\"}}\n");
    std::fs::write(
        proj.join("pd-sid.jsonl"),
        rec("/a/proj") + rec("/a/proj/sub").as_str() + rec("/a/proj/sub").as_str(),
    )
    .unwrap();
    let (cwd, project_dir) = announce("pd-sid");
    assert_eq!(project_dir.as_deref(), Some("/a/proj"));
    assert_eq!(cwd.as_deref(), Some("/launched/here"), "pidfile 那一格原样");
    let (_, fresh) = announce("pd-fresh");
    assert_eq!(
        fresh.as_deref(),
        Some("/launched/here"),
        "还没有记录 ⇒ pidfile 记的起会话目录"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 先宣告、后建记录：宣告时还没有记录（`path` 缺），记录一出现核心就推一帧 `session_status` 带上这条会话的记录路径 ——
/// 客户端不读 `line` 帧也拿得到（`line` 帧只发给在看的；`session_status` 人人都收）。路径没变就不再带。
#[cfg(target_os = "linux")]
#[test]
fn the_record_path_reaches_the_client_once_the_record_appears_after_the_announcement() {
    let dir = std::env::temp_dir().join(format!("ccm-path-later-{}", std::process::id()));
    let proj = dir.join("projects").join("-a-proj");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"late-sid","cwd":"/a/proj","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    process_session_added(&pidfile, &mut state, &mut sink);
    let mut announced_path = Some(String::from("?"));
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(crate::wire::SessionAdded { path, .. }) = f {
            announced_path = path;
        }
    }
    assert_eq!(announced_path, None, "宣告时还没有记录");
    let rec = proj.join("late-sid.jsonl");
    std::fs::write(&rec, "{\"type\":\"user\",\"cwd\":\"/a/proj\"}\n").unwrap();
    process_jsonl(&rec, &mut state, &mut sink);
    let want = rec.to_string_lossy().into_owned();
    let mut paths = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionStatus(crate::wire::SessionStatus { sid, path, .. }) = f {
            assert_eq!(sid, "late-sid");
            paths.push(path);
        }
    }
    assert_eq!(
        paths,
        vec![Some(want.clone())],
        "记录出现 ⇒ 一帧 session_status 带路径"
    );
    std::fs::write(
        &rec,
        "{\"type\":\"user\",\"cwd\":\"/a/proj\"}\n{\"type\":\"user\",\"cwd\":\"/a/proj\"}\n",
    )
    .unwrap();
    process_jsonl(&rec, &mut state, &mut sink);
    while let Ok(f) = rx.try_recv() {
        assert!(
            !matches!(
                f,
                Frame::SessionStatus(crate::wire::SessionStatus { path: Some(_), .. })
            ),
            "路径没变就不再带：{f:?}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

// === kind 交互性门 ===

#[test]
fn background_reads_through_the_adapter() {
    let is_background = |b: &[u8]| {
        crate::agents::local_homes()[0]
            .proc_fact(b)
            .is_some_and(|f| f.background)
    };
    assert!(
        is_background(br#"{"sessionId":"s","kind":"bg","jobId":"j"}"#),
        "真实 bg 样本形态"
    );
    assert!(!is_background(br#"{"sessionId":"s","kind":"interactive"}"#));
    assert!(!is_background(br#"{"sessionId":"s"}"#), "不写 kind ⇒ 交互");
    assert!(!is_background(b"not json"));
}

#[test]
fn parse_procstart_ticks_variants() {
    let parse_procstart_ticks = |b: &[u8]| {
        crate::agents::local_homes()[0]
            .proc_fact(b)
            .and_then(|f| f.proc_start)
    };
    assert_eq!(
        parse_procstart_ticks(br#"{"sessionId":"abc","procStart":"12285972"}"#),
        Some(12285972),
        "CC's real format: decimal string"
    );
    assert_eq!(
        parse_procstart_ticks(br#"{"procStart":12285972}"#),
        Some(12285972),
        "bare number tolerated"
    );
    assert_eq!(parse_procstart_ticks(br#"{"sessionId":"abc"}"#), None);
    assert_eq!(
        parse_procstart_ticks(br#"{"procStart":"133849906480000000"}"#),
        Some(133_849_906_480_000_000),
        "Windows FILETIME magnitude still parses (mismatch then falls to heuristics)"
    );
    assert_eq!(parse_procstart_ticks(b"not json"), None);
}

/// Integration sanity on the real /proc (Linux only): our own process's
/// start epoch must be between boot and now — catches a broken btime +
/// ticks/USER_HZ composition that pure-function tests cannot see.
#[cfg(target_os = "linux")]
#[test]
fn own_process_start_epoch_is_sane() {
    let ticks = proc_starttime(std::process::id());
    assert!(ticks.is_some(), "own starttime must be readable");
    let epoch = start_epoch_from_ticks(ticks).expect("own start epoch");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        epoch <= now + 2,
        "start {epoch} must not be in the future (now {now})"
    );
    assert!(
        now - epoch < 24 * 3600,
        "test process started within a day (got {})",
        now - epoch
    );
}

#[test]
fn parse_btime_from_realistic_proc_stat() {
    let stat = "cpu  123 0 456 789 0 0 0 0 0 0\n\
                    cpu0 61 0 228 394 0 0 0 0 0 0\n\
                    intr 12345 0 0\n\
                    ctxt 987654\n\
                    btime 1719900000\n\
                    processes 4321\n\
                    procs_running 2\n";
    assert_eq!(parse_btime(stat), Some(1_719_900_000));
    assert_eq!(parse_btime("cpu 1 2 3\n"), None, "no btime line");
    assert_eq!(parse_btime("btime notanumber\n"), None);
}

// === procStart double-check ===
// `/proc/<pid>/stat` 一行怎么切（起始时刻第 22 栏、名字里的空格与括号）的判据住 `tests/common/platform-core/lib_tests.rs`。

/// `session_alive` truth table around the captured procStart.
///
/// The existence-dependent assertions only hold on Linux. The
/// reuse-detection logic — the whole point of #34 — is Linux-only, matching
/// the `/proc` runtime target.
///
/// ⚠ **U4a 起这段的前提变了，本测试因此在 Windows 上会 panic。** 原文写的是
/// 「on non-Linux `pid_alive` is a hardcoded `true` smoke stub」，并据此**刻意不加 cfg 门**
/// —— 而 U4a 把那个恒真 stub 换成了 `unimplemented!()`。今天在 Windows 上
/// `session_alive` → `pid_alive` 会直接 panic。
///
/// **不加门**：`cargo check` 只编不跑，DoD ① 不受影响；而 U4b 一旦在真机上跑
/// `cargo test`，这会是第一个红 —— 那正是应该有人看一眼的时刻，加门会把它藏起来。
/// Phase D 审计的问题 9-3 已把它写进 U4b 的清单。
///
/// `pid_alive` 有了 Windows 臂（`platform/win_proc.rs`）⇒ 上面那句「在 Windows 上会 panic」
/// 不再成立；本条在真 Windows 上 `cargo test` 会走 `OpenProcess` 自己那个 pid。那一趟没人跑过（没有真机读数）。
#[test]
fn session_alive_self_is_alive_in_existence_only_mode() {
    // Cross-platform: the current process is alive, and with no captured
    // baseline (`None`) liveness degrades to existence — must read alive.
    let me = std::process::id();
    assert!(
        session_alive(me, None),
        "self is alive in existence-only mode"
    );
}

/// Full, portable truth table for the pure liveness decision — including the
/// transient-read-failure arm (`exists=true, expected=Some, current=None`)
/// that must NOT archive a still-existing PID (the regression #34 audit
/// flagged). No real `/proc` needed.
#[test]
fn is_same_live_process_truth_table() {
    // Process gone → dead regardless of start info.
    assert!(!is_same_live_process(false, Some(5), Some(5)));
    assert!(!is_same_live_process(false, None, None));

    // Exists + baseline + current readable: alive iff equal (reuse = differ).
    assert!(
        is_same_live_process(true, Some(5), Some(5)),
        "same start = alive"
    );
    assert!(
        !is_same_live_process(true, Some(5), Some(6)),
        "different read start = reused PID = dead"
    );

    // Exists but current start unreadable right now → DO NOT false-archive.
    assert!(
        is_same_live_process(true, Some(5), None),
        "transient /proc read failure on a live PID must stay alive"
    );

    // Exists, no baseline captured → existence-only degrade = alive.
    assert!(is_same_live_process(true, None, Some(9)));
    assert!(is_same_live_process(true, None, None));
}

/// ★★ **「只数不建」必须与「建了再数」得出同一个数、同一个游标、同一批 seq**。
///
/// 最容易错的是 **seq**：不收集时很容易顺手把 `seqs.next(key)` 一起省掉，
/// 而它是 per-path 单调且**永不重置**的 —— 少推一次，后续所有行的 seq 就与整读那条路
/// **错开一位**，而**结果仍然像一份合理的输出**（行数对、内容对，只有编号悄悄偏了）。
#[test]
fn counting_only_agrees_with_collecting_on_count_cursor_and_seq() {
    let data = b"{\"a\":1}\n{\"b\":2}\r\n\n{\"c\":3}\n{\"torn\":";
    let mut s_collect = SeqCounter::default();
    let (lines, cur_collect) = read_new_lines_at(
        data,
        0,
        data.len() as u64,
        ReadCursor::default(),
        "k",
        &mut s_collect,
    );
    let mut s_count = SeqCounter::default();
    let (n, cur_count) = count_new_lines_at(
        data,
        0,
        data.len() as u64,
        ReadCursor::default(),
        "k",
        &mut s_count,
    );

    assert!(!lines.is_empty(), "夹具没产出行 —— 本条会零命中地绿");
    assert_eq!(
        n,
        lines.len(),
        "行数不一致：只数 {n} vs 建了再数 {}",
        lines.len()
    );
    assert_eq!(cur_collect, cur_count, "游标不一致");

    // ★ seq 推进必须一样。⚠ **必须用同一个 key** —— `SeqCounter` 是 per-path 的，
    //   用两个不同的 key 去比等于两边都从 0 开始，这条判据就恒真了。
    //   （第一版就是这么写错的：变异「不收集时省掉 seqs.next」照样绿。）
    let more = b"{\"d\":4}\n";
    let (l_after_collect, _) = read_new_lines_at(
        more,
        0,
        more.len() as u64,
        ReadCursor::default(),
        "k",
        &mut s_collect,
    );
    let (l_after_count, _) = read_new_lines_at(
        more,
        0,
        more.len() as u64,
        ReadCursor::default(),
        "k",
        &mut s_count,
    );
    assert_eq!(
        l_after_collect[0].seq, l_after_count[0].seq,
        "同一个 key 上两条路推进的 seq 不同步 —— 只数不建时把 `seqs.next` 省掉了。\n\
             它是 per-path 单调且永不重置的：少推一次，后续所有行的编号就与整读那条路错开一位，\n\
             而**结果仍然像一份合理的输出**（行数对、内容对，只有编号悄悄偏了）。"
    );
}

/// prime 那条路**不许再走收集入口**〔源码形态钉，防回退〕。
#[test]
fn prime_does_not_build_the_line_vector() {
    let src = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    let begin = src
        .find("fn prime_file_cursor(")
        .expect("找不到 prime_file_cursor —— 抽取器坏了，本条会零命中地绿");
    let end = src[begin..]
        .find("\n}\n")
        .expect("找不到结尾 —— 抽取器坏了");
    let body = &src[begin..begin + end];
    assert!(
        body.contains("count_new_lines_at"),
        "prime_file_cursor 没走「只数不建」那条入口 —— 要么切错范围，要么改回去了"
    );
    assert!(
        !body.contains("read_new_lines_at"),
        "prime_file_cursor 又在走收集入口了。它只要行数（一条 debug 日志），\n\
             而首次 prime 时「新增那一段」就是整份文件 —— 257 MB 会被物化成另一份 String 堆用完即扔。"
    );
}

/// 冷接宣告（只读尾巴）时主记录不整份进内存：按块读，数行 / 推游标与整读同一个结果，峰值只到一块的量级。
/// 量具是本线程的分配高水位（同步 `#[test]`，被测代码与断言同线程）。
#[test]
fn priming_a_big_record_reads_it_in_blocks() {
    let dir = std::env::temp_dir().join(format!("ccm-w5-prime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let proj = dir.join("projects").join("-p");
    std::fs::create_dir_all(&proj).unwrap();
    let sid = "prime-big";
    let path = proj.join(format!("{sid}.jsonl"));
    let line = format!("{{\"type\":\"user\",\"pad\":\"{}\"}}\n", "x".repeat(200));
    let n = 100_000usize; // ≈ 21 MiB
    let mut body = line.repeat(n).into_bytes();
    body.extend_from_slice(b"\n{\"type\":\"user\",\"torn\":");
    std::fs::write(&path, &body).unwrap();
    let complete = (body.len() - b"{\"type\":\"user\",\"torn\":".len()) as u64;

    let mut state = ReaderState::new(dir.join("projects"));
    state.active_sids.insert(sid.to_string());
    let (tx, _rx) = frame_channel(1 << 16);
    let mut sink = FrameSink::new(tx);
    let base = crate::alloc_probe::reset_peak();
    // 夹具没有线程池 ⇒ 同一趟预读就地跑、就地装回（与池子里跑的是同一个函数）。
    start_prime(
        sid,
        std::slice::from_ref(&path),
        false,
        &mut state,
        &mut sink,
    );
    let grew = crate::alloc_probe::peak_since(base);
    let lines = state.seqs.peek(&path_key(&path).to_string_lossy());
    let cursor = state.offsets.get(&path_key(&path)).copied();
    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(lines, n as u64, "行数（空行不算、残行不算）");
    assert_eq!(
        cursor.map(|c| (c.consumed, c.seen_len)),
        Some((complete, body.len() as u64)),
        "游标停在最后一个整行之后，看到的长度是整份"
    );
    assert!(
        grew < 8 * 1024 * 1024,
        "冷接一份 {} 字节的主记录，本线程峰值涨了 {grew} 字节 —— 整份读进内存了",
        body.len()
    );
}

/// ★★ **两条 tail 读路不许整读会话 jsonl**。
///
/// # 为什么不能笼统禁 `fs::read`
///
/// 同一个文件里 `process_session_added` **正当地**整读 pidfile
/// （`sessions/<PID>.json`，几百字节）。一条「本文件不许出现 `fs::read`」的守卫
/// 会把它一起禁掉，于是下一个人要么绕过守卫、要么把它加进豁免名单 ——
/// **两条路都会让这条判据失去意义**。⇒ 精确钉**那两个函数的函数体**。
///
/// # 它防的是什么
///
/// 「改回整读」是最容易发生的回退：整读的代码更短、也照样能跑（只是 257 MB 会话的
/// 每一次文件事件都要把整份读进内存）。**慢不会让任何测试变红** —— 所以只能靠源码形态钉。
#[test]
fn the_two_tail_readers_do_not_slurp_the_whole_session_file() {
    let src = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    for (name, sig, reader) in [
        ("process_jsonl", "fn process_jsonl(", "read_tail_from"),
        ("prime_file_cursor", "fn prime_file_cursor(", "PrimeReader"),
    ] {
        let begin = src
            .find(sig)
            .unwrap_or_else(|| panic!("找不到 {name} —— 抽取器坏了，本条会零命中地绿"));
        let end = src[begin..]
            .find("\n}\n")
            .unwrap_or_else(|| panic!("找不到 {name} 的结尾 —— 抽取器坏了"));
        let body = &src[begin..begin + end];
        assert!(
            body.contains(reader),
            "{name} 里没有调 `{reader}` —— 要么切错范围（本条会零命中地绿），\n\
                 要么它被改回整读了。"
        );
        for slurp in ["fs::read(", "read_to_string("] {
            assert!(
                !body.contains(slurp),
                "{name} 里出现了 `{slurp}` —— 会话 jsonl 又被整读了。\n\
                     257 MB 的活跃会话每来一行就要整份读进内存，而**慢不会让任何测试变红**，\n\
                     所以这条只能靠源码形态钉。要读整份得说明白为什么（pidfile 那种小文件除外，\n\
                     它在 `process_session_added` 里、不在本条管辖内）。"
            );
        }
    }
}

/// ★★ **分块入口与整读入口必须逐字节同解**。
///
/// 这条判据存在的全部理由：`read_new_lines` 把 `bytes.len()` 当文件长度用，
/// 而「改成 seek 只读新字节」的**第一步**就是把长度摘出来。摘的过程里最容易错的
/// 是那个相对索引（`start - chunk_start`），而错了之后**结果仍然像一份合理的输出** ——
/// 行还在、seq 还在涨，只是内容错位。⇒ 用同一份数据两条路对拍，逐字段比。
#[test]
fn the_chunked_entry_agrees_with_the_whole_file_entry_byte_for_byte() {
    let data = b"{\"a\":1}\n{\"b\":2}\r\n\n{\"c\":3}\n{\"torn\":";
    // 先各自消费前一段，制造一个非零的 consumed。
    let mut seqs_a = SeqCounter::default();
    let (_, cur_a) = read_new_lines(&data[..8], ReadCursor::default(), "k", &mut seqs_a);
    let mut seqs_b = SeqCounter::default();
    let (_, cur_b) = read_new_lines(&data[..8], ReadCursor::default(), "k", &mut seqs_b);
    assert_eq!(cur_a, cur_b, "前置状态本身要一致");

    // 整读入口：喂全文件。
    let (lines_whole, cur_whole) = read_new_lines(data, cur_a, "k", &mut seqs_a);
    // 分块入口：只喂 [consumed, EOF) 那一段。
    let start = cur_b.consumed;
    let (lines_chunk, cur_chunk) = read_new_lines_at(
        &data[start as usize..],
        start,
        data.len() as u64,
        cur_b,
        "k",
        &mut seqs_b,
    );

    assert_eq!(cur_whole, cur_chunk, "游标必须一致（consumed / seen_len）");
    assert_eq!(
        lines_whole.len(),
        lines_chunk.len(),
        "行数必须一致：整读 {lines_whole:?} vs 分块 {lines_chunk:?}"
    );
    for (w, c) in lines_whole.iter().zip(lines_chunk.iter()) {
        assert_eq!(w.raw, c.raw, "内容错位了");
        assert_eq!(
            w.byte_offset, c.byte_offset,
            "byte_offset 错位了（这是相对索引算错时最典型的表现）：{w:?} vs {c:?}"
        );
        assert_eq!(w.seq, c.seq, "seq 不一致");
    }
    assert!(!lines_whole.is_empty(), "夹具没产出行 —— 本条会零命中地绿");
}

/// 分块没读到 EOF 时**必须炸**，不许静默〔定框 E4〕。
///
/// 少一截会让 torn-tail 判定把「还没读到的字节」误当成「写了一半」，
/// 游标停在半路且再也不前进 —— 这类错**无声且自洽**，所以是 `assert!` 不是 `debug_assert!`。
#[test]
#[should_panic(expected = "chunk 必须覆盖到 EOF")]
fn a_chunk_that_stops_short_of_eof_panics_instead_of_silently_wedging() {
    let data = b"{\"a\":1}\n{\"b\":2}\n";
    let mut seqs = SeqCounter::default();
    // 谎报 file_len：说文件更长，但只给了前半段。
    read_new_lines_at(
        &data[..8],
        0,
        data.len() as u64,
        ReadCursor::default(),
        "k",
        &mut seqs,
    );
}

/// 分类表**不许用 `_ =>` 兜底**〔LEDGER S1 的钉法〕。
///
/// 穷尽 `match` 的全部价值就在于**新增帧种时编译期躲不掉**。
/// 有人图省事加一条 `_ => true`，编译照过、而新帧种就此默认「丢了没关系」——
/// 那正是 B-3 的原样复发。⇒ 用零命中守卫钉住源码形态。
#[test]
fn the_recoverability_table_has_no_catch_all_arm() {
    let src = guard_core::production_code(include_str!("../../../src/backend/wire/mod.rs"));
    let begin = src
        .find("    fn loss_is_recoverable(&self) -> bool {")
        .expect("找不到 loss_is_recoverable —— 抽取器坏了，本条会零命中地绿");
    let end = src[begin..]
        .find("\n    }\n")
        .expect("找不到函数结尾 —— 抽取器坏了");
    let body = &src[begin..begin + end];
    assert!(
        body.contains("Frame::Line"),
        "抽到的函数体里连 `Frame::Line` 都没有 —— 切错范围了，本条会零命中地绿"
    );
    assert!(
        !body.contains("_ =>"),
        "`loss_is_recoverable` 里出现了 `_ =>` 兜底臂。\n\
             穷尽 match 的全部价值就是**新增帧种时编译期躲不掉**；加了兜底 = 新帧种默认\n\
             「丢了没关系」，而那正是 audit-0805 B-3 的原样复发。逐个列出来，别偷懒。"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn session_alive_decision_table_linux() {
    // A PID that cannot be alive on any sane host → dead regardless of start.
    let dead_pid = u32::MAX;
    assert!(
        !session_alive(dead_pid, Some(123)),
        "absent PID is dead even with an expected start"
    );
    assert!(
        !session_alive(dead_pid, None),
        "absent PID is dead in existence-only mode too"
    );

    // The current process IS alive. Baseline == its real start → alive;
    // a wrong baseline → dead (the PID-reuse signal).
    let me = std::process::id();
    let real = proc_starttime(me).expect("self has a /proc starttime");
    assert!(
        session_alive(me, Some(real)),
        "self is alive when start matches"
    );
    assert!(
        !session_alive(me, Some(real.wrapping_add(1))),
        "a mismatched start means the PID was reused → dead"
    );
}

/// 真 inotify 那两条的夹具：起一个摘掉 tmux 环境的 `sleep`，等它的环境读得到（宣告那一步认号要读）。
#[cfg(target_os = "linux")]
fn vis2_sleeper() -> std::process::Child {
    crate::platform::proc::test_support::spawn_settled_sleep(|c| {
        c.env_remove("TMUX_PANE").env_remove("TMUX");
    })
}

/// ★★ 〔「判据换成真 inotify 行为（先无后建 ⇒ 补发 `session_added`）」〕真 notify 耳朵 ＋ `HomeEars`：
/// `agent_home` 不在 ⇒ 挂上一层；一口气建出来并立刻写 pidfile ⇒ 恰好一帧 `session_added`（sid 手写）；再写一份 ⇒ 事件来得了。
#[cfg(target_os = "linux")]
#[test]
fn vis2_s3_an_agent_home_created_after_start_still_announces_its_session() {
    let root = std::env::temp_dir().join(format!("ccm-vis2-s3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let home = root.join("claude-home");
    let projects = crate::agents::claudecode::paths::projects_root(&home);
    let sessions = crate::agents::claudecode::paths::sessions_root(&home);
    assert!(!home.exists(), "夹具坏了：agent_home 一开始就在");

    let (etx, erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ears = HomeEars::new(
        &crate::agents::IntoHomes::into_homes(&home)[0],
        &projects,
        &sessions,
    );
    ears.arm(&mut fs_watch);
    // ①
    assert_eq!(
        (ears.home_watched, ears.parent_watched),
        (false, true),
        "`agent_home` 不在时挂的应当是它的上一层（且不是它本身）"
    );

    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(projects.clone());

    // ② 先无后建，建完立刻写 pidfile。
    let mut kids = [vis2_sleeper(), vis2_sleeper()];
    std::fs::create_dir_all(&sessions).unwrap();
    pidfile_of(&sessions, kids[0].id(), "vis2-s3-first");
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut added: Vec<String> = Vec::new();
    while added.is_empty() && std::time::Instant::now() < deadline {
        if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
            for ev in evs {
                ears.on_path(&mut fs_watch, &ev, &mut state, &mut sink);
            }
        }
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(crate::wire::SessionAdded { sid, .. }) = f {
                added.push(sid);
            }
        }
    }
    let upgraded = (ears.home_watched, ears.sessions_watched);

    // ③ 第二份 pidfile 的事件真的来（`sessions/` 那道 watch 挂在新目录上）。
    let second = pidfile_of(&sessions, kids[1].id(), "vis2-s3-second");
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut heard_second = false;
    while !heard_second && std::time::Instant::now() < deadline {
        if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
            heard_second = evs.contains(&second);
        }
    }

    for k in kids.iter_mut() {
        let _ = k.kill();
        let _ = k.wait();
    }
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(
        added,
        vec!["vis2-s3-first".to_string()],
        "`agent_home` 后建出来之后没有（恰好一次）宣告写在里面的会话 —— 上一层那道耳朵或「刚出现就挂下面两个 ＋ 重扫」断了"
    );
    assert_eq!(
        upgraded,
        (true, true),
        "`agent_home` 出现之后应当已挂上它本身与 `sessions/`"
    );
    assert!(
        heard_second,
        "挂上之后再写的 pidfile 没有事件 —— `sessions/` 那道 watch 不在新目录上"
    );
}

/// 接线：`watch_loop` 经 `HomeEars` 恰好 `arm` 一处、`on_path` 一处（上一条才在执行链上）；旧那句话零命中。带正控。
#[test]
fn vis2_s3_the_watch_loop_goes_through_the_home_ears_exactly_once() {
    let prod = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    let at = prod.find("fn watch_loop(").expect("`watch_loop` 不在了");
    let end = prod[at..]
        .find("\nstruct ReaderState")
        .map(|i| at + i)
        .expect("`watch_loop` 之后的 `ReaderState` 不在了 —— 切函数体的锚断了");
    let body = &prod[at..end];
    let count = |text: &str, needle: &str| text.matches(needle).count();
    // 挂法收进 `arm_ears`：起步一处 ＋ 「重新对齐」那一臂一处；`arm_ears` 里 `HomeEars::arm` 恰好一处。
    assert_eq!(
        count(body, "arm_ears("),
        2,
        "挂法不是「起步 ＋ 重新对齐」恰好两处"
    );
    let resync_arm = body
        .find("WatchEvent::Resync { only, done } =>")
        .expect("`Resync` 那一臂不在了");
    assert!(
        body[resync_arm..].contains("arm_ears("),
        "「重新对齐」那一臂没有重挂耳朵"
    );
    assert!(
        body[resync_arm..].contains("resync_sessions("),
        "「重新对齐」那一臂没走 `resync_sessions`（对表 ＋ 补读）"
    );
    let arm_fn = prod.find("fn arm_ears(").expect("`arm_ears` 不在了");
    assert_eq!(
        count(&prod[arm_fn..arm_fn + 400], "ears.arm(fs_watch)"),
        1,
        "`arm_ears` 没经 `HomeEars::arm`"
    );
    assert_eq!(
        count(body, "ears.on_path("),
        1,
        "事件路径不是恰好一处交给 `HomeEars`"
    );
    let old = "本进程不会再重试挂它";
    assert_eq!(count(&prod, old), 0, "那句旧话又回到生产段了");
    // 正控：量具认得出。
    assert_eq!(
        count(&format!("{body}\nears.on_path(x)"), "ears.on_path("),
        2
    );
    assert_eq!(count(&format!("{prod}\n\"{old}\""), old), 1);
}

/// ★ A1 的判定那一半：一批文件事件里**有** manifest ⇒ 真；只有无关文件（同目录里的别的文件、
/// 写 manifest 时的临时文件）⇒ 假。事件循环里每批只调一次它、真就发**恰好一帧**（结构判据见下一条）。
#[test]
fn a_batch_counts_as_an_accounts_change_only_when_the_manifest_is_in_it() {
    let m = PathBuf::from("/h/.claude-alt/accounts.json");
    let other = PathBuf::from("/h/.claude-alt/accounts.json.tmp");
    let far = PathBuf::from("/h/.claude/projects/p/s.jsonl");
    assert!(manifest_touched(
        [other.as_path(), m.as_path()].into_iter(),
        Some(&m)
    ));
    assert!(manifest_touched(
        [m.as_path(), m.as_path()].into_iter(),
        Some(&m)
    ));
    assert!(!manifest_touched(
        [other.as_path(), far.as_path()].into_iter(),
        Some(&m)
    ));
    assert!(!manifest_touched(std::iter::empty(), Some(&m)));
    assert!(
        !manifest_touched([m.as_path()].into_iter(), None),
        "家说不出（没有 manifest）⇒ 不算"
    );
}

/// 接线：`Notify` 那一臂里**恰好一处**问 `manifest_touched`、真了发 `changed {accounts}`，
/// 而且它排在逐条处理事件的 `for` **之前**（逐条那一段里有 `continue`，放进去会被跳过）。
#[test]
fn the_notify_arm_asks_once_per_batch_before_the_per_event_loop() {
    let src = include_str!("../../../src/backend/observe/watcher.rs");
    let prod = guard_core::production_code(src);
    let ask = guard_core::find_pinned(&prod, "if manifest_touched(")
        .expect("Notify 那一臂里不是恰好一处问 manifest_touched");
    // 「重新对齐」那一臂也发一帧（整机时）⇒ 全文两处；这里只认 Notify 那一臂里、问完之后的那一处。
    let emit = prod[ask..]
        .find("sink.send(Frame::changed(Changed::Accounts {}));")
        .map(|k| ask + k)
        .expect("问完之后没有发 changed {accounts}");
    let per_event = prod[ask..]
        .find("for ev in events {")
        .map(|k| ask + k)
        .expect("问完之后没有逐条处理事件的 for —— 结构变了");
    assert!(ask < emit && emit < per_event, "问与发要排在逐条处理之前");
}

/// 各号记「MCP 要登录」的那份文件（那一家的家目录 · 账号库里各号的目录，直接子项）出现 · 变了 · 删了 ⇒ 认；
/// 别的文件 · 更深一层 · 账号库外面同名的 ⇒ 不认。
#[test]
fn a_needs_login_cache_in_an_account_dir_or_the_agent_home_is_recognised() {
    let accts = Path::new("/h/.cc-monitor/accounts");
    let home = Path::new("/h/.claude");
    let files = ["mcp-needs-auth-cache.json"];
    let hit = |p: &str| {
        needs_login_touched(
            [Path::new(p)].into_iter(),
            Some(accts),
            &crate::agents::IntoHomes::into_homes(home),
            &files,
        )
    };
    assert!(hit(
        "/h/.cc-monitor/accounts/work/mcp-needs-auth-cache.json"
    ));
    assert!(hit("/h/.claude/mcp-needs-auth-cache.json"));
    assert!(!hit("/h/.cc-monitor/accounts/work/.credentials.json"));
    assert!(!hit(
        "/h/.cc-monitor/accounts/work/deep/mcp-needs-auth-cache.json"
    ));
    assert!(!hit("/h/elsewhere/mcp-needs-auth-cache.json"));
    assert!(!hit("/h/.cc-monitor/accounts/mcp-needs-auth-cache.json"));
    assert!(!needs_login_touched(
        [Path::new("/h/.claude/mcp-needs-auth-cache.json")].into_iter(),
        Some(accts),
        &crate::agents::IntoHomes::into_homes(home),
        &[]
    ));
}

/// 接线：`Notify` 那一臂里**恰好一处**问 `needs_login_touched`、真了敲需手动的铃（推 `changed {needs}`），
/// 排在逐条处理事件的 `for` 之前（同 `manifest_touched` 那一条的理由）。
#[test]
fn the_notify_arm_rings_the_manual_bell_when_a_needs_login_cache_turns() {
    let src = include_str!("../../../src/backend/observe/watcher.rs");
    let prod = guard_core::production_code(src);
    let ask = guard_core::find_pinned(&prod, "if needs_login_touched(")
        .expect("Notify 那一臂里不是恰好一处问 needs_login_touched");
    let ring = prod[ask..]
        .find("crate::history::needs_changed::ring();")
        .map(|k| ask + k)
        .expect("问完之后没有敲需手动的铃");
    let next_if = prod[ask + 3..]
        .find("\n                if ")
        .map(|k| ask + 3 + k)
        .unwrap_or(usize::MAX);
    let per_event = prod[ask..]
        .find("for ev in events {")
        .map(|k| ask + k)
        .expect("问完之后没有逐条处理事件的 for —— 结构变了");
    assert!(
        ring < next_if && ring < per_event,
        "敲铃要紧跟着问、排在逐条处理之前"
    );
}

/// 同一个 sid 两份 pidfile（resume 时原进程还活着）：「会话出现」只报一次；先退的那一份不摘这个会话。
#[cfg(target_os = "linux")]
#[test]
fn one_sid_in_two_pidfiles_is_announced_once() {
    let dir = std::env::temp_dir().join(format!("ccm-w5-dup-sid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut kids = [vis2_sleeper(), vis2_sleeper()];
    let files: Vec<PathBuf> = kids
        .iter()
        .map(|k| pidfile_of(&sessions, k.id(), "dup-sid"))
        .collect();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    initial_session_scan(&sessions, &mut state, &mut sink);
    std::fs::remove_file(&files[0]).unwrap();
    process_session_removed(&files[0], &mut state, &mut sink);
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        got.push(kind_of(&f));
    }
    for k in kids.iter_mut() {
        let _ = k.kill();
        let _ = k.wait();
    }
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        got,
        vec!["session_added", "session_primed", "sessions_replayed"],
        "同一个会话宣告了两次，或先退的那份 pidfile 把还活着的会话摘了"
    );
}

/// 换号重启那一形：同一个 sid 由一个新进程报出、旧进程还没走（那一帧 `session_added` 不重发）也算报到；
/// 旧进程那一次 · 同一个进程的第二份 pidfile 不算。
#[cfg(target_os = "linux")]
#[test]
fn a_new_process_taking_a_live_sid_counts_as_its_arrival() {
    let dir = std::env::temp_dir().join(format!("ccm-arrive-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(sessions.join("dup")).unwrap();
    let mut kids = [vis2_sleeper(), vis2_sleeper()];
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let old = pidfile_of(&sessions, kids[0].id(), "again-sid");
    process_session_added(&old, &mut state, &mut sink);
    let since = crate::observe::arrivals::mark();
    let (tell, mut heard) = tokio::sync::oneshot::channel::<String>();
    sink.arrivals.expect(
        cmd_wire::sessions::session::ArriveBy::Sid {
            sid: "again-sid".parse().unwrap(),
        },
        since,
        std::sync::Arc::new(std::sync::Mutex::new(Some(tell))),
    );
    let stale = heard.try_recv().is_err();
    // 同一个旧进程的第二份 pidfile：不是新进程。
    let twin = pidfile_of(&sessions.join("dup"), kids[0].id(), "again-sid");
    process_session_added(&twin, &mut state, &mut sink);
    let twin_quiet = heard.try_recv().is_err();
    let new = pidfile_of(&sessions, kids[1].id(), "again-sid");
    process_session_added(&new, &mut state, &mut sink);
    let got = heard.try_recv().ok();
    while rx.try_recv().is_ok() {}
    for k in kids.iter_mut() {
        let _ = k.kill();
        let _ = k.wait();
    }
    std::fs::remove_dir_all(&dir).ok();
    assert!(stale, "旧进程那一次报到被当成了新的");
    assert!(twin_quiet, "同一个进程的第二份 pidfile 被当成了新进程");
    assert_eq!(
        got.as_deref(),
        Some("again-sid"),
        "新进程接上了这个 sid 却没认出报到"
    );
}

/// 打标那一手的替身：照控制面在「环境读得到、`TMUX_PANE` 没设」时的结局答（容器 `{host: none}`，没写）。
/// 真打标住控制面（本包够不到），接真打标的那几条挂主 crate（`watcher_on_upper_tests.rs`）。
pub(super) fn no_terminal_host(_: u32, _: &str) -> crate::host::managed::Tagged {
    crate::host::managed::Tagged::seated(Some(crate::wire::SessionContainer::None), false)
}

/// **「清单报完了」那一帧的位置**：Phase 1 的每一帧 `session_added` 之后、恰好一帧。
///
/// 两趟：
/// - 有两个活 pidfile（真起两个 `sleep`，合成 pidfile 带真 procStart —— 与令牌那条判据同一个夹具形）
///   ⇒ 帧 kind 序列 == `[session_added, session_added, sessions_replayed]`；
/// - `sessions/` 压根不在 ⇒ 序列 == `[sessions_replayed]`（空清单也是说完了）。
///
/// 期望是手写的序列（不从实现生成）。打标那一手是 [`no_terminal_host`]（真打标在控制面，本包够不到）。
#[test]
fn sessions_replayed_follows_every_initial_session_added_exactly_once() {
    fn sleeper() -> std::process::Child {
        crate::platform::proc::test_support::spawn_settled_sleep(|c| {
            c.env_remove("TMUX_PANE").env_remove("TMUX");
        })
    }
    fn kinds(rx: &mut FrameRx) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(f) = rx.try_recv() {
            out.push(kind_of(&f));
        }
        out
    }

    // ① 两个活会话。
    let dir = std::env::temp_dir().join(format!("ccm-u4b-replayed-{}", std::process::id()));
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut kids = [sleeper(), sleeper()];
    for (i, kid) in kids.iter().enumerate() {
        let pid = kid.id();
        let ticks = proc_starttime(pid).expect("子进程的 starttime 读不到 —— 夹具坏了");
        std::fs::write(
            sessions.join(format!("{pid}.json")),
            format!(
                r#"{{"pid":{pid},"sessionId":"u4b-{i}","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#
            ),
        )
        .unwrap();
    }
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    state.tag = no_terminal_host;
    initial_session_scan(&sessions, &mut state, &mut sink);
    let mut frames = Vec::new();
    while let Ok(f) = rx.try_recv() {
        frames.push(f);
    }
    // 顺带钉容器那一格的**生产接线**：打标那一手答「不在 tmux 里」
    //   ⇒ 帧上 `container` == `none`（不是缺席）。结局 → 容器那张表在控制面另有一条逐格判；这一格判的是
    //   `process_session_added` 真把打标的结局接到了帧上。
    let containers: Vec<Option<crate::wire::SessionContainer>> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionAdded(crate::wire::SessionAdded { container, .. }) => {
                Some(container.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        containers,
        vec![Some(crate::wire::SessionContainer::None); 2],
        "打标那一手说不在 tmux 里的会话，帧上要说 `none`"
    );
    let got: Vec<String> = frames.iter().map(kind_of).collect();
    for k in kids.iter_mut() {
        let _ = k.kill();
        let _ = k.wait();
    }
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        got,
        vec![
            "session_added",
            "session_primed",
            "session_added",
            "session_primed",
            "sessions_replayed"
        ],
        "「清单报完了」要恰好一帧、排在 Phase 1 每一帧 `session_added` 之后"
    );

    // ② `sessions/` 不在：空清单也要说完。
    let empty = std::env::temp_dir().join(format!("ccm-u4b-replayed-empty-{}", std::process::id()));
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(empty.join("projects"));
    initial_session_scan(&empty.join("sessions"), &mut state, &mut sink);
    assert_eq!(kinds(&mut rx), vec!["sessions_replayed"]);
}

/// ★ 打标那一手说这个进程没控制终端（主会话里起的 `claude -p` 那一形，判法在控制面）⇒ 当后台宣告：
/// 帧上 `background: true`（不成 tab），pidfile 自己说的是交互也一样；有控制终端的照 pidfile 说的。
#[test]
fn a_session_without_a_controlling_terminal_is_announced_as_background() {
    fn detached(_: u32, _: &str) -> crate::host::managed::Tagged {
        crate::host::managed::Tagged {
            detached: true,
            ..Default::default()
        }
    }
    let mut kid = crate::platform::proc::test_support::spawn_settled_sleep(|c| {
        c.env_remove("TMUX_PANE").env_remove("TMUX");
    });
    let backgrounds = [detached as Tag, no_terminal_host as Tag].map(|tag| {
        let dir = std::env::temp_dir().join(format!(
            "ccm-detached-bg-{}-{}",
            std::process::id(),
            tag as usize
        ));
        let sessions = dir.join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        super::test_support::pidfile_of(&sessions, kid.id(), "detached-1");
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(dir.join("projects"));
        state.tag = tag;
        initial_session_scan(&sessions, &mut state, &mut sink);
        let mut got = Vec::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(a) = f {
                got.push(a.background);
            }
        }
        std::fs::remove_dir_all(&dir).ok();
        got
    });
    let _ = kid.kill();
    let _ = kid.wait();
    assert_eq!(
        backgrounds,
        [vec![true], vec![false]],
        "没控制终端的进程没当后台宣告（或有控制终端的被当成了后台）"
    );
}

/// 起步那一下「先挂耳朵、再初扫」（[`arm_then_scan`]）：挂耳朵那一刻之后、初扫之前落下的 pidfile 由初扫报出
/// （原先先扫后挂，这一形两头都看不见 —— e2e `resume-frames` 间歇红的根因）。
/// 扫的过程中排队的事件交给主循环时都不再出帧：已报过的再来一次「有动静」不重报；初扫之前就没了的那份，
/// 它的「删掉了」不冒出一条从没 added 过的 离开那一帧（`session_left`）。
#[test]
fn a_pidfile_landing_once_the_ears_are_up_is_announced_by_the_initial_scan() {
    let dir = std::env::temp_dir().join(format!("ccm-arm-then-scan-{}", std::process::id()));
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut kid = crate::platform::proc::test_support::spawn_settled_sleep(|c| {
        c.env_remove("TMUX_PANE").env_remove("TMUX");
    });
    let pid = kid.id();
    let ticks = proc_starttime(pid).expect("子进程的 starttime 读不到 —— 夹具坏了");
    let live = sessions.join(format!("{pid}.json"));
    let gone = sessions.join("1.json");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    // 「挂耳朵」那一步里：一份活会话的 pidfile 落下；另一份落下又被删掉（初扫之前就没了，事件照样排着队）。
    arm_then_scan(
        std::slice::from_ref(&sessions),
        &mut state,
        &mut sink,
        || {
            std::fs::write(
            &live,
            format!(
                r#"{{"pid":{pid},"sessionId":"arm-live","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#
            ),
        )
        .unwrap();
            std::fs::write(
                &gone,
                r#"{"pid":1,"sessionId":"arm-gone","cwd":"/x","kind":"interactive"}"#,
            )
            .unwrap();
            std::fs::remove_file(&gone).unwrap();
        },
    );
    let mut frames = Vec::new();
    while let Ok(f) = rx.try_recv() {
        frames.push(f);
    }
    let added: Vec<String> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionAdded(crate::wire::SessionAdded { sid, .. }) => Some(sid.clone()),
            _ => None,
        })
        .collect();
    let kinds: Vec<String> = frames.iter().map(kind_of).collect();
    // 排队的那两件事件交给主循环（同 `watch_loop` 里 `is_session_json` 那一支：在 ⇒ 加，不在 ⇒ 删）。
    let mut later = Vec::new();
    for p in [&live, &gone] {
        if p.exists() {
            process_session_added(p, &mut state, &mut sink);
        } else {
            process_session_removed(p, &mut state, &mut sink);
        }
    }
    while let Ok(f) = rx.try_recv() {
        later.push(kind_of(&f));
    }
    let _ = kid.kill();
    let _ = kid.wait();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(added, vec!["arm-live"], "挂耳朵之后落下的那份没被初扫报出");
    assert_eq!(
        kinds,
        vec!["session_added", "session_primed", "sessions_replayed"]
    );
    assert!(
        later.is_empty(),
        "排队的事件又出了帧（重报 / 冒出从没 added 过的 removed）：{later:?}"
    );
}

/// `session_added.pid` 恒在，而且是那个进程的 pid（不是别的数）。不要它的出口在声明里去掉（`omit: {session_added: ["pid"]}`）。
///
/// 要求住址：`INVARIANTS §40` 逐字「我的目的就是把本地当成不走 ssh 的远端」—— 本机判活改由本机后端的帧来之后，
/// 本机 ↗ 按 pid 绑窗口只能从这一格拿 pid（monitor 不再自己读 pidfile）。
#[cfg(target_os = "linux")]
#[test]
fn loc1b_the_pid_rides_the_session_added_frame() {
    fn probe(label: &str) -> (u32, u32) {
        let dir =
            std::env::temp_dir().join(format!("ccm-loc1b-pid-{}-{label}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut kid = std::process::Command::new("sleep")
            .arg("60")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("起不来 `sleep` —— 夹具坏了");
        let pid = kid.id();
        let ticks = proc_starttime(pid).expect("子进程的 starttime 读不到 —— 夹具坏了");
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(dir.join("projects"));
        let path = dir.join(format!("{pid}.json"));
        std::fs::write(
            &path,
            format!(
                r#"{{"pid":{pid},"sessionId":"pid-{label}","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#
            ),
        )
        .unwrap();
        process_session_added(&path, &mut state, &mut sink);
        let got = match rx.try_recv() {
            Ok(Frame::SessionAdded(crate::wire::SessionAdded { sid, pid, .. })) => {
                assert_eq!(sid, format!("pid-{label}"));
                pid
            }
            other => panic!("[{label}] 没收到 `session_added`（实得 {other:?}）"),
        };
        let _ = kid.kill();
        let _ = kid.wait();
        std::fs::remove_dir_all(&dir).ok();
        (pid, got)
    }
    let (pid, got) = probe("one");
    assert_eq!(got, pid, "帧上不是那个进程的 pid");
}

// ═══════════════════════════════════════════════════════════════════════════════════════
// 活会话的 jsonl 被删 / 改名 / 截短 / 原地改写
// ═══════════════════════════════════════════════════════════════════════════════════════
//
// 要求：「活会话的 jsonl 被改 / 删 / 改名：观察侧当它是
// 『看的、不是管的』—— 删了 / 改名 ⇒ 出声（该 tab 说一句『记录文件不见了』），不崩、不误判结束；被截短 ⇒ 按截断重读」；
// 「原地整份改写且变长要堵：游标旁记末尾若干字节，每次续读前核，对不上 ⇒ 当被改写：从 0 重读并出声」。
// 语料是结构性的假行（`{"n":…}`），不含任何真会话正文。

/// 把这一趟收到的帧摊平成 `(kind, 细节)`：行帧给 `line:<行号>`（帧上不再带原文），出声帧给它的 kind（重读带 why）。
/// 出声那两帧带的那一句当场核：就是文案表里那一句（不见了 · 改短 · 改过各一句），两端照摆。
fn fw1_drain(rx: &mut FrameRx) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(f) = rx.try_recv() {
        out.push(match f {
            Frame::Line(crate::wire::Line { seq, .. }) => format!("line:{seq}"),
            Frame::SessionFileGone(crate::wire::SessionFileGone {
                session_id, said, ..
            }) => {
                assert_eq!(
                    said.0,
                    copy_core::copy_text("sessionState.recordFile.gone", &[]),
                    "「不见了」那一帧没带写好的那一句"
                );
                format!("gone:{session_id}")
            }
            Frame::SessionFileReread(crate::wire::SessionFileReread {
                session_id,
                why,
                lines,
                said,
                ..
            }) => {
                let key = match why {
                    crate::wire::RereadWhy::Truncated => "sessionState.recordFile.truncated",
                    crate::wire::RereadWhy::Rewritten => "sessionState.recordFile.rewritten",
                };
                assert_eq!(
                    said.0,
                    copy_core::copy_text(key, &[]),
                    "「已从头重读」那一帧没带写好的那一句（{why:?}）"
                );
                format!("reread:{session_id}:{why:?}:{lines}")
            }
            other => format!("other:{}", kind_of(&other)),
        });
    }
    out
}

fn fw1_rig(
    tag: &str,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    ReaderState,
    FrameSink,
    FrameRx,
) {
    let dir = std::env::temp_dir().join(format!("ccm-fw1-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.clone());
    state.active_sids.insert("s-fw1".to_string());
    let path = dir.join("s-fw1.jsonl");
    (dir, path, state, sink, rx)
}

/// ★ **删了 ⇒ 出声一次、不崩、不误判结束；同名再出现从 0 读；再不见再说一次**。改名走了 ＝ 旧路径不见了，同一形。
#[test]
fn a_vanished_session_file_is_said_once_and_a_recreated_one_is_read_from_zero() {
    let (dir, path, mut state, mut sink, mut rx) = fw1_rig("gone");
    std::fs::write(&path, "{\"n\":1}\n{\"n\":2}\n").unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(fw1_drain(&mut rx), vec!["line:0", "line:1"]);

    std::fs::remove_file(&path).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    process_jsonl(&path, &mut state, &mut sink); // 同一个「不在」再来一个事件 ⇒ 不重复说
    assert_eq!(
        fw1_drain(&mut rx),
        vec!["gone:s-fw1"],
        "删了之后不是恰好说一次"
    );
    assert!(
        state.active_sids.contains("s-fw1"),
        "记录文件没了就把会话当成结束了"
    );

    // agent 按路径追加 ⇒ 同名文件重新长出来，只有新行（比读到过的短也好、长也好，都从 0 读）。
    // 长回来的是另一份文件 ⇒ 说「已从头重读」带行数（行号从 0 重数，下游据它作废旧号、从尾段重取），重读的行不逐行出。
    std::fs::write(&path, "{\"n\":3}\n").unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(
        fw1_drain(&mut rx),
        vec!["reread:s-fw1:Rewritten:1"],
        "重建之后不是「出声带行数、不逐行出」"
    );
    std::fs::write(&path, "{\"n\":3}\n{\"n\":4-a-longer-line-than-before}\n").unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(fw1_drain(&mut rx), vec!["line:1"]);

    // 改名走了 ⇒ 旧路径不见了 ⇒ 再说一次（上一次「不在」已经被「又在了」清掉）。
    std::fs::rename(&path, dir.join("elsewhere.jsonl")).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(fw1_drain(&mut rx), vec!["gone:s-fw1"]);
    std::fs::remove_dir_all(&dir).ok();
}

/// ★ **截短 ⇒ 从头重读、出声（why = 截短，带行数）**；行号从 0 重数（`watcher_lines_tests` 钉号）。
#[test]
fn a_truncated_session_file_is_said_and_reread_from_zero() {
    let (dir, path, mut state, mut sink, mut rx) = fw1_rig("trunc");
    std::fs::write(&path, "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n").unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    let _ = fw1_drain(&mut rx);
    std::fs::write(&path, "{\"n\":9}\n").unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(fw1_drain(&mut rx), vec!["reread:s-fw1:Truncated:1"]);
    std::fs::remove_dir_all(&dir).ok();
}

/// ★★ **原地整份改写且变长**（编辑器整份覆盖多了几个字）：长度没变短，截断判不出 ——
/// 末尾指纹对不上 ⇒ 从头重读、出声（why = 改写，带新文件的行数）；不从旧偏移读出半行来。
/// 阴性对照：纯追加 ⇒ 不出声、只来新的那一行。
#[test]
fn an_in_place_rewrite_that_grew_is_caught_by_the_tail_fingerprint() {
    let (dir, path, mut state, mut sink, mut rx) = fw1_rig("rewrite");
    let before = "{\"n\":1,\"uuid\":\"aaaaaaaa-0001\"}\n{\"n\":2,\"uuid\":\"aaaaaaaa-0002\"}\n";
    std::fs::write(&path, before).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    let _ = fw1_drain(&mut rx);

    // 阴性：纯追加。
    let appended = format!("{before}{{\"n\":3,\"uuid\":\"aaaaaaaa-0003\"}}\n");
    std::fs::write(&path, &appended).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(fw1_drain(&mut rx), vec!["line:2"], "纯追加却被当成改写了");

    // 改写：第一行多了几个字（整份平移），总长 ≥ 读到过的最长。
    let rewritten = appended.replacen("\"n\":1,", "\"n\":1,\"edited\":true,", 1);
    assert!(rewritten.len() >= appended.len());
    std::fs::write(&path, &rewritten).unwrap();
    process_jsonl(&path, &mut state, &mut sink);
    assert_eq!(
        fw1_drain(&mut rx),
        vec![format!(
            "reread:s-fw1:Rewritten:{}",
            rewritten.lines().count()
        )],
        "改写之后不是「出声带行数、不逐行出」"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 两个新帧的线上形状（逐字节；异源 = 手写期望）＋ 丢了不可恢复（按身份报）。
#[test]
fn the_two_session_file_frames_have_exactly_these_bytes() {
    use crate::wire::{to_line, RereadWhy};
    let gone = crate::wire::WireFrame::SessionFileGone(crate::wire::SessionFileGone {
        session_id: "s".into(),
        path: "/p/s.jsonl".into(),
        said: crate::common::cells::Words("那一句".into()),
    });
    assert_eq!(
        to_line(&gone).unwrap(),
        "{\"kind\":\"session_file_gone\",\"session_id\":\"s\",\"path\":\"/p/s.jsonl\",\"said\":\"那一句\"}\n"
    );
    for (why, lit) in [
        (RereadWhy::Truncated, "truncated"),
        (RereadWhy::Rewritten, "rewritten"),
    ] {
        let f = crate::wire::WireFrame::SessionFileReread(crate::wire::SessionFileReread {
            session_id: "s".into(),
            path: "/p/s.jsonl".into(),
            why,
            lines: 7,
            said: crate::common::cells::Words("那一句".into()),
        });
        assert_eq!(
            to_line(&f).unwrap(),
            format!("{{\"kind\":\"session_file_reread\",\"session_id\":\"s\",\"path\":\"/p/s.jsonl\",\"why\":\"{lit}\",\"lines\":7,\"said\":\"那一句\"}}\n")
        );
        assert!(!f.loss_is_recoverable());
    }
    assert!(!gone.loss_is_recoverable());
}

/// ★★ 〔「账号目录起步不在或被删掉重建 ⇒ 这一路失聪」〕真 notify 耳朵 ＋ `AccountsEar`：
/// 起步不在 ⇒ 挂上一层；建出来 ⇒ 它自己那一格事件（`on_path` 回 true）且之后写 manifest 听得见；删掉重建 ⇒ 仍听得见。
#[cfg(target_os = "linux")]
#[test]
fn gap1_an_accounts_dir_created_or_rebuilt_after_start_is_still_heard() {
    let root = std::env::temp_dir().join(format!("ccm-gap1-accts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join("accts");
    let manifest = dir.join("accounts.json");
    let (etx, erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ear = AccountsEar::new(&dir);
    ear.arm(&mut fs_watch);
    let armed = (ear.0.watched, ear.0.parent_watched);
    // 建目录 ⇒ 等到它自己那一格事件；再写 manifest ⇒ 等到 manifest 那一格。回 (目录事件到没到, manifest 事件到没到)。
    let round = |ear: &mut AccountsEar, fs_watch: &mut _| {
        std::fs::create_dir_all(&dir).unwrap();
        let (mut dir_seen, mut manifest_seen) = (false, false);
        let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
        while !manifest_seen && std::time::Instant::now() < deadline {
            if dir_seen {
                std::fs::write(&manifest, b"{}").unwrap();
            }
            if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
                for ev in &evs {
                    dir_seen |= ear.on_path(fs_watch, ev);
                }
                manifest_seen |=
                    dir_seen && manifest_touched(evs.iter().map(PathBuf::as_path), Some(&manifest));
            }
        }
        (dir_seen, manifest_seen)
    };
    let first = round(&mut ear, &mut fs_watch);
    std::fs::remove_dir_all(&dir).unwrap();
    let second = round(&mut ear, &mut fs_watch);
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();
    assert_eq!(
        armed,
        (false, true),
        "账号目录不在时挂的应当是它的上一层（且不是它本身）"
    );
    assert_eq!(
        first,
        (true, true),
        "账号目录后建出来之后听不见（目录那一格 / manifest 那一格）"
    );
    assert_eq!(
        second,
        (true, true),
        "账号目录删掉重建之后失聪（目录那一格 / manifest 那一格）"
    );
}

/// ★★ 〔登录完成那一刻界面自己变「已登录」〕真 notify 耳朵 ＋ `AccountsEar`：起步就有的号目录 · 起步之后才建的号目录，
/// 各自写进凭据文件 ⇒ `on_path` 回 true；号目录里别的文件 ⇒ 不回 true。
#[cfg(target_os = "linux")]
#[test]
fn a_credentials_file_appearing_in_an_account_dir_is_heard() {
    let root = std::env::temp_dir().join(format!("ccm-cred-ear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("accts");
    let old = dir.join("acct-a");
    std::fs::create_dir_all(&old).unwrap();
    let (etx, erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ear = AccountsEar::new(&dir);
    ear.arm(&mut fs_watch);
    // 写一份文件，等到一批事件里 `on_path` 回过 true（或期限到）。回到没到。
    // 「不该听见」那一格是个没发生：紧跟着再写一份收尾记号，等记号那条事件到了就停（排在它前面的都过完了），
    //   不拿「等满期限还没听见」当答案（那样绿的时候每次都要等满兜底的那个数）。
    let heard =
        |ear: &mut AccountsEar, fs_watch: &mut _, path: &Path, settle: Option<&Path>| -> bool {
            std::fs::write(path, b"{}").unwrap();
            if let Some(s) = settle {
                std::fs::write(s, b"").unwrap();
            }
            let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
            let mut got = false;
            let mut settled = false;
            while !(if settle.is_some() { settled } else { got })
                && std::time::Instant::now() < deadline
            {
                if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
                    for ev in &evs {
                        got |= ear.on_path(fs_watch, ev);
                        settled |= settle.is_some_and(|s| ev.file_name() == s.file_name());
                    }
                }
            }
            got
        };
    let other = heard(
        &mut ear,
        &mut fs_watch,
        &old.join("settings.json"),
        Some(&old.join("zz-settle")),
    );
    let at_start = heard(
        &mut ear,
        &mut fs_watch,
        &old.join(".credentials.json"),
        None,
    );
    let fresh = dir.join("acct-b");
    std::fs::create_dir_all(&fresh).unwrap();
    // 号目录出现那一格先到（重挂各号目录），之后那份凭据才听得见。
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    while !ear.0.subs.contains(&fresh) && std::time::Instant::now() < deadline {
        if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
            for ev in &evs {
                ear.on_path(&mut fs_watch, ev);
            }
        }
    }
    let later = heard(
        &mut ear,
        &mut fs_watch,
        &fresh.join(".credentials.json"),
        None,
    );
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();
    assert!(!other, "号目录里别的文件不该当成「清单可能变了」");
    assert!(at_start, "起步就有的号目录里出现凭据文件，没听见");
    assert!(later, "起步之后才建的号目录里出现凭据文件，没听见");
}

// 身份标签对账（真打标那一手在控制面）那几条挂主 crate：`watcher_on_upper_tests.rs`。

/// `resync` 等**每一份**在跑的 watcher 做完；中途退掉的那份（丢了应答端）不会把它挂住。
#[test]
fn resync_waits_for_every_live_watcher_and_never_hangs_on_a_gone_one() {
    let (tx1, rx1) = std::sync::mpsc::channel::<WatchEvent>();
    let (tx2, rx2) = std::sync::mpsc::channel::<WatchEvent>();
    let answers = std::thread::spawn(move || {
        for ev in rx1 {
            if let WatchEvent::Resync { only, done } = ev {
                let n = usize::from(only.as_deref() == Some("s1"));
                let _ = done.send(Reconciled {
                    added: 1,
                    removed: n,
                    retagged: 2,
                    caught_up: 3,
                });
            }
        }
    });
    // 第二份收到就丢（等价于它正在退出）。
    let drops = std::thread::spawn(move || for _ev in rx2 {});
    let w1 = live_enter(tx1);
    let w2 = live_enter(tx2);
    let got = resync(Some("s1"));
    live_leave(w1);
    live_leave(w2);
    answers.join().unwrap();
    drops.join().unwrap();
    assert_eq!(
        got,
        (
            Reconciled {
                added: 1,
                removed: 1,
                retagged: 2,
                caught_up: 3
            },
            1
        )
    );
}

/// 〔「每个 tab『重新读取』（从游标补读 jsonl）」〕文件事件丢了一拍（这里干脆不发）：
/// `resync{sid}` 那一趟从游标把漏的那一行补出来，别的会话不碰。
/// 应答的 `caught_up` == 这一趟补读出的行数：单 sid 那趟 1；随后整机那趟 a 又漏 1 行、b 漏 2 行 ⇒ 3（各会话相加）。
#[test]
fn resync_for_one_sid_catches_up_its_jsonl_from_the_cursor() {
    let dir = std::env::temp_dir().join(format!("ccm-resync-catchup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sessions = dir.join("sessions");
    let proj = dir.join("projects").join("p");
    std::fs::create_dir_all(&proj).unwrap();
    let mut a = pane_env_sleep_with_pidfile(&sessions, "%1", "sid-a", "idle");
    let mut b = pane_env_sleep_with_pidfile(&sessions, "%2", "sid-b", "idle");
    for sid in ["sid-a", "sid-b"] {
        std::fs::write(proj.join(format!("{sid}.jsonl")), "{\"n\":0}\n").unwrap();
    }
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    for k in [&a, &b] {
        process_session_added(
            &sessions.join(format!("{}.json", k.id())),
            &mut state,
            &mut sink,
        );
    }
    while rx.try_recv().is_ok() {}
    for sid in ["sid-a", "sid-b"] {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(proj.join(format!("{sid}.jsonl")))
            .unwrap();
        writeln!(f, "{{\"n\":1}}").unwrap();
    }
    let one = resync_sessions(
        std::slice::from_ref(&sessions),
        &mut state,
        &mut sink,
        Some("sid-a"),
    )
    .caught_up;
    let mut lines: Vec<String> = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::Line(crate::wire::Line { session_id, .. }) = f {
            lines.push(session_id);
        }
    }
    for (sid, n) in [("sid-a", 2), ("sid-b", 2)] {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(proj.join(format!("{sid}.jsonl")))
            .unwrap();
        writeln!(f, "{{\"n\":{n}}}").unwrap();
    }
    let all =
        resync_sessions(std::slice::from_ref(&sessions), &mut state, &mut sink, None).caught_up;
    for k in [&mut a, &mut b] {
        let _ = k.kill();
        let _ = k.wait();
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lines, vec!["sid-a".to_string()]);
    assert_eq!((one, all), (1, 3), "补读行数（单 sid · 整机）不对");
}

/// 〔要求住址 「`session.tasks` 推送改 `chan.subscribe(origin, …)`，监视进后端，monitor 那份 notify 删」〕
/// 任务目录里的动静 ⇒ 按会话 sid 去重（第一段）；根目录自己 · 别处的路径不算。
#[test]
fn tasks_touched_names_each_session_once_per_batch() {
    let t = std::path::Path::new("/h/.claude/tasks");
    let paths = [
        t.join("s1").join("1.json"),
        t.join("s1").join(".lock"),
        t.join("s2"),
        t.to_path_buf(),
        std::path::PathBuf::from("/h/.claude/projects/p/s3.jsonl"),
    ];
    assert_eq!(
        tasks_touched(paths.iter().map(|p| p.as_path()), t),
        vec!["s1".to_string(), "s2".to_string()]
    );
    assert!(tasks_touched(std::iter::empty(), t).is_empty());
}

/// 真 inotify：`tasks/` 起步不在、后来才建 ⇒ `agent_home` 那道耳朵把它挂上；之后往某会话目录写一份任务 ⇒
/// 那一批里认得出那个 sid（`tasks_touched` 与 `watch_loop` 同一个函数）。
#[cfg(target_os = "linux")]
#[test]
fn a_task_written_after_start_is_heard_for_its_session() {
    let root = std::env::temp_dir().join(format!("ccm-mig3b-tasks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("claude-home");
    std::fs::create_dir_all(&home).unwrap();
    let projects = crate::agents::claudecode::paths::projects_root(&home);
    let sessions = crate::agents::claudecode::paths::sessions_root(&home);
    let tasks =
        crate::observe::tasks_query::tasks_root(&crate::agents::IntoHomes::into_homes(&home)[0]);
    let (etx, erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ears = HomeEars::new(
        &crate::agents::IntoHomes::into_homes(&home)[0],
        &projects,
        &sessions,
    );
    ears.arm(&mut fs_watch);
    assert!(!ears.tasks_watched, "夹具坏了：tasks/ 一开始就在");
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(projects.clone());
    std::fs::create_dir_all(&tasks).unwrap();
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    while !ears.tasks_watched && std::time::Instant::now() < deadline {
        if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
            for ev in evs {
                ears.on_path(&mut fs_watch, &ev, &mut state, &mut sink);
            }
        }
    }
    std::fs::create_dir_all(tasks.join("sid-t1")).unwrap();
    std::fs::write(tasks.join("sid-t1").join("1.json"), b"{}").unwrap();
    let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut heard: Vec<String> = Vec::new();
    while heard.is_empty() && std::time::Instant::now() < deadline {
        if let Some(evs) = woke(&erx, &pending, Duration::from_millis(200)) {
            heard = tasks_touched(evs.iter().map(PathBuf::as_path), &ears.tasks);
        }
    }
    let watched = ears.tasks_watched;
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();
    assert!(watched, "`tasks/` 后建出来之后没挂上");
    assert_eq!(
        heard,
        vec!["sid-t1".to_string()],
        "写进会话任务目录的那一份没被听见 / 没认出 sid"
    );
}

/// 接线：`Notify` 那一臂里恰好一处问 `tasks_touched`、逐个发 `changed {tasks}`，排在逐条处理事件的 `for` 之前。
#[test]
fn the_notify_arm_reports_task_changes_before_the_per_event_loop() {
    let prod = guard_core::production_code(include_str!("../../../src/backend/observe/watcher.rs"));
    let ask = guard_core::find_pinned(&prod, "tasks_touched(events.iter()")
        .expect("Notify 那一臂里不是恰好一处问 tasks_touched");
    let emit = prod[ask..]
        .find("Frame::changed(c.unwrap_or_else(|| Changed::Tasks {")
        .map(|k| ask + k)
        .expect("问完之后没有发 changed {tasks}");
    let per_event = prod[ask..]
        .find("for ev in events {")
        .map(|k| ask + k)
        .expect("问完之后没有逐条处理事件的 for");
    assert!(
        ask < emit && emit < per_event,
        "问与发要排在逐条处理之前（逐条那一段里有 continue）"
    );
}

/// 主运行与子运行（适配层 `run_of` 答得出）那两条的 `line` 都带上各自的对账键（`RecordFace::response_id`）。
#[test]
fn main_and_sub_run_lines_carry_their_own_reply_key() {
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(PathBuf::from("/p"));
    let main = r#"{"type":"assistant","uuid":"u-main","message":{"id":"m1","role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"x"}]}}"#;
    let sub = r#"{"type":"assistant","uuid":"u-sub","isSidechain":true,"agentId":"a1","message":{"id":"m2","role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"x"}]}}"#;
    for (i, raw) in [main, sub].into_iter().enumerate() {
        let line = ReadLine {
            seq: i as u64,
            raw: raw.to_string(),
            byte_offset: 0,
            start: 0,
        };
        send_line("s", "/p/s.jsonl", line, &mut state, &mut sink, false);
    }
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        got.push(match f {
            Frame::Line(crate::wire::Line { rid, .. }) => {
                format!("line {}", rid.unwrap_or_default())
            }
            other => format!("{other:?}"),
        });
    }
    assert_eq!(got, vec!["line m1", "line m2"]);
}

/// 实时流：一轮中途人插的那一句只认 `attachment queued_command` 那一行 —— 它出一条人说的，id 是它自己的 uuid、
/// 时刻是它自己的 timestamp；`queue-operation` 的 `enqueue` · `remove` 两行都不出成品（否则同一句上屏两次）。
#[test]
fn a_mid_turn_line_on_the_live_stream_is_said_once_with_its_own_id_and_moment() {
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(PathBuf::from("/p"));
    let enq = r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-01-02T03:00:00.000Z","content":"also this"}"#;
    let att = r#"{"type":"attachment","parentUuid":"a1","attachment":{"type":"queued_command","prompt":"also this","commandMode":"prompt","origin":{"kind":"human"}},"uuid":"q1","timestamp":"2026-01-02T03:00:05.000Z"}"#;
    let rem = r#"{"type":"queue-operation","operation":"remove","timestamp":"2026-01-02T03:02:00.000Z","content":"also this"}"#;
    for (i, (raw, start)) in [(enq, 0), (att, 100), (rem, 300)].into_iter().enumerate() {
        let line = ReadLine {
            seq: i as u64,
            raw: raw.to_string(),
            byte_offset: 0,
            start,
        };
        send_line("s", "/p/a.jsonl", line, &mut state, &mut sink, false);
    }
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::Line(crate::wire::Line { record, .. }) = f {
            got.push(record.map(|r| (r.rec.id, r.rec.at.unwrap_or_default())));
        }
    }
    assert_eq!(
        got,
        vec![
            None,
            Some(("q1".to_string(), "2026-01-02T03:00:05.000Z".to_string())),
            None,
        ]
    );
}

/// 宣告会话找它的记录文件：先查「sid → 记录文件」那张表（起步一遍、之后跟着记录文件的事件改），查不到才整棵走一遍。
/// 表与整棵走得出的同一份（同 sid 两份 ⇒ 都在、按修改时刻新的在前）；删掉的不交；新长出来的经事件进表。
#[test]
fn announcing_a_session_finds_its_records_from_the_table_not_a_full_walk() {
    let base = std::env::temp_dir().join(format!("ccm-c4-sidfiles-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    let projects = base.join("projects");
    let sid = "0000aaaa-0000-4000-8000-00000000c4c4";
    let a = projects.join("-p-old").join(format!("{sid}.jsonl"));
    let b = projects.join("-p-new").join(format!("{sid}.jsonl"));
    for p in [&a, &b] {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    }
    std::fs::write(&a, "{}\n").unwrap();
    std::fs::write(&b, "{}\n").unwrap();
    // 修改时刻直接写（a 比 b 早十秒），不靠睡一会儿造出先后。
    std::fs::File::options()
        .write(true)
        .open(&a)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(10))
        .unwrap();
    let mut st = ReaderState::new(projects.clone());
    assert!(st.sid_files.is_none(), "表应在第一次宣告时才建");
    assert_eq!(sid_jsonls(&mut st, sid), find_sid_jsonls(&st, sid));
    assert_eq!(sid_jsonls(&mut st, sid), vec![b.clone(), a.clone()]);
    assert!(st.sid_files.is_some(), "第一次宣告之后表该在了");
    // 表在之后：盘上悄悄多一份同 sid 的（没有它的事件），表里没有它 ⇒ 不交（证明答案来自表，不是又走了一遍）。
    let quiet = projects.join("-p-quiet").join(format!("{sid}.jsonl"));
    std::fs::create_dir_all(quiet.parent().unwrap()).unwrap();
    std::fs::write(&quiet, "{}\n").unwrap();
    assert_eq!(sid_jsonls(&mut st, sid), vec![b.clone(), a.clone()]);
    std::fs::remove_file(&quiet).unwrap();
    // 删一份 ＋ 它的事件 ⇒ 不交它。
    std::fs::remove_file(&a).unwrap();
    note_jsonl(&mut st, &a);
    assert_eq!(sid_jsonls(&mut st, sid), vec![b.clone()]);
    // 新长一份（另一条会话）＋ 它的事件 ⇒ 进表。
    let sid2 = "0000aaaa-0000-4000-8000-00000000c4c5";
    let c = projects.join("-p-new").join(format!("{sid2}.jsonl"));
    std::fs::write(&c, "{}\n").unwrap();
    note_jsonl(&mut st, &c);
    assert_eq!(sid_jsonls(&mut st, sid2), vec![c.clone()]);
    // 表里没有的 sid ⇒ 整棵走一遍。
    let sid3 = "0000aaaa-0000-4000-8000-00000000c4c6";
    let d = projects.join("-p-old").join(format!("{sid3}.jsonl"));
    std::fs::write(&d, "{}\n").unwrap();
    assert_eq!(
        sid_jsonls(&mut st, sid3),
        vec![d.clone()],
        "表里没有就该整棵走一遍"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 配置文件（`profiles.toml`）那道耳朵，真 notify 耳朵：直接写 · 写旁名再换名上位（设置窗与 `Door::put` 的写法）都听得见；
/// 同目录别的文件不算；目录起步不在、后建出来也听得见。
#[cfg(target_os = "linux")]
#[test]
fn the_profiles_file_is_heard_written_or_renamed_into_place_and_nothing_else_counts() {
    let root = std::env::temp_dir().join(format!("ccm-profiles-ear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join(".cc-monitor");
    let file = dir.join("profiles.toml");
    let (etx, erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ear = ProfilesEar::new(file.clone()).expect("有上一层");
    ear.arm(&mut fs_watch);
    // 做一件事，等到那一批：回这一批里配置文件算不算动了。
    // 「不算」那一格是个没发生：事后再写一份收尾记号（`settle`），等记号那条事件到了就停（排在它前面的都过完了），
    //   不拿「等满期限还没听见」当答案（那样绿的时候每次都要等满兜底的那个数）。
    let settle = dir.join("zz-settle");
    let heard =
        |ear: &mut ProfilesEar, fs_watch: &mut _, act: &dyn Fn(), settle: Option<&Path>| -> bool {
            act();
            if let Some(s) = settle {
                std::fs::write(s, "").unwrap();
            }
            let deadline = std::time::Instant::now() + guard_core::wall::CEILING;
            let mut got = false;
            let mut settled = false;
            while !(if settle.is_some() { settled } else { got })
                && std::time::Instant::now() < deadline
            {
                if let Some(evs) = woke(&erx, &pending, Duration::from_millis(300)) {
                    got |= ear.touched(fs_watch, evs.iter().map(PathBuf::as_path));
                    settled |=
                        settle.is_some_and(|s| evs.iter().any(|e| e.file_name() == s.file_name()));
                }
            }
            got
        };
    let made = heard(
        &mut ear,
        &mut fs_watch,
        &|| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&file, "[cc]\n").unwrap();
        },
        None,
    );
    let other = heard(
        &mut ear,
        &mut fs_watch,
        &|| std::fs::write(dir.join("aliases.sh"), "x").unwrap(),
        Some(&settle),
    );
    let renamed = heard(
        &mut ear,
        &mut fs_watch,
        &|| {
            std::fs::write(dir.join(".profiles.toml.tmp"), "[cct]\n").unwrap();
            std::fs::rename(dir.join(".profiles.toml.tmp"), &file).unwrap();
        },
        None,
    );
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();
    assert!(made, "目录后建出来、写进配置文件 ⇒ 要听得见");
    assert!(!other, "同目录别的文件不算配置文件变了");
    assert!(renamed, "写旁名再换名上位 ⇒ 要听得见");
}

/// 主线外清单实时那一路：冷接（只推游标）时历史里已经有回退 ⇒ 宣告之后发一帧整份；之后回退重发 ⇒ 再发一帧；
/// 接在主线末梢上的新行 ⇒ 清单没变、不发。
#[cfg(target_os = "linux")]
#[test]
fn the_off_main_list_goes_out_only_when_it_changes_and_only_the_changed_part() {
    let dir = std::env::temp_dir().join(format!("ccm-branch-{}", std::process::id()));
    let proj = dir.join("projects").join("proj-b");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let jsonl = proj.join("br-sid.jsonl");
    let line = |id: &str, parent: &str, at: &str, ty: &str| {
        format!(
            r#"{{"type":"{ty}","uuid":"{id}","parentUuid":{p},"timestamp":"{at}","message":{{"role":"{ty}","content":"w"}}}}"#,
            p = if parent.is_empty() {
                "null".to_string()
            } else {
                format!("\"{parent}\"")
            }
        ) + "\n"
    };
    let mut body = line("u1", "", "t1", "user")
        + line("a1", "u1", "t2", "assistant").as_str()
        + line("u2", "a1", "t3", "user").as_str()
        + line("u3", "a1", "t4", "user").as_str();
    std::fs::write(&jsonl, &body).unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::wanting_branches(tx, &["br-sid"]);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"br-sid","cwd":"/p","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    let mut branches = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionBranch(crate::wire::SessionBranch {
            sid, path, at, off, ..
        }) = f
        {
            assert_eq!(sid, "br-sid");
            assert_eq!(path, jsonl.to_string_lossy());
            branches.push((at, off));
        }
    }
    assert_eq!(branches, [(0, vec!["u2".to_string()])]);
    // 接在主线末梢上 ⇒ 不发。
    body += &line("a3", "u3", "t5", "assistant");
    std::fs::write(&jsonl, &body).unwrap();
    process_jsonl(&jsonl, &mut state, &mut sink);
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionBranch(crate::wire::SessionBranch { off, .. }) = f {
            got.push(off);
        }
    }
    assert!(got.is_empty(), "清单没变不该发：{got:?}");
    // 在 a1 之后再回退重发 ⇒ 只发变了的那一截（8a b）：u3 · a3 接进 u2 那一段（中间没有进界面的主线）⇒ 从那一段的段首（第 0 条）起整段重发。
    body += &line("u4", "a1", "t6", "user");
    std::fs::write(&jsonl, &body).unwrap();
    process_jsonl(&jsonl, &mut state, &mut sink);
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionBranch(crate::wire::SessionBranch { at, off, .. }) = f {
            got.push((at, off));
        }
    }
    assert_eq!(
        got,
        [(
            0,
            vec!["u2".to_string(), "u3".to_string(), "a3".to_string()]
        )]
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 合成一份长主记录：人 / 回复交替，每 `fork_every` 条回退重发一次（新的人话接在前一条回复的上一条回复下面 ⇒ 一处分叉），
/// 每 `queue_every` 条插一行排队（原文各不相同）。正文都是占位字。回：整份文本。
fn long_branchy_record(records: usize, fork_every: usize, queue_every: usize) -> String {
    let mut body = String::new();
    let mut replies: Vec<String> = Vec::new();
    let mut last: Option<String> = None;
    for i in 0..records {
        let at = format!(
            "2026-01-01T00:{:02}:{:02}.{:06}Z",
            (i / 60_000) % 60,
            (i / 1000) % 60,
            i
        );
        let id = format!("n{i}");
        let user = i % 2 == 0;
        // 回退重发：这一条人话不接在上一条回复下，接在再上一条回复下。
        let parent = if user && i % fork_every == 0 && replies.len() >= 2 {
            Some(replies[replies.len() - 2].clone())
        } else {
            last.clone()
        };
        let ty = if user { "user" } else { "assistant" };
        let p = parent.map_or("null".to_string(), |p| format!("\"{p}\""));
        body += &format!(
            r#"{{"type":"{ty}","uuid":"{id}","parentUuid":{p},"timestamp":"{at}","message":{{"role":"{ty}","content":"w{i}"}}}}"#
        );
        body.push('\n');
        if !user {
            replies.push(id.clone());
        }
        last = Some(id);
        if i % queue_every == 0 {
            body += &format!(
                r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"{at}","content":"q{i}"}}"#
            );
            body.push('\n');
        }
    }
    body
}

/// 主线外清单 = 这份记录整批算一次（与冷读同一个算法）。
fn off_of_record(body: &str) -> Vec<String> {
    crate::agents::mainline::test_support::off_of(body.lines().filter_map(|l| {
        crate::agents::claudecode::chain::chain_fact(&crate::agents::Line::new(l, 0))
    }))
}

/// 一份合成记录的冷接宣告：起一个认得出的活会话（本进程当写它的那个），宣告出去；回（帧，这份记录的链索引整条走过几格）。
/// `body` 空 ⇒ 宣告时记录还没建（会话刚起、还没写第一行；建了却是空的那份要等开头那一行，不在这一刻宣告）。
fn announce_record(dir: &Path, sid: &str, body: &str) -> (Vec<Frame>, ReaderState) {
    let proj = dir.join("projects").join("proj-h");
    std::fs::create_dir_all(&proj).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    if !body.is_empty() {
        std::fs::write(proj.join(format!("{sid}.jsonl")), body).unwrap();
    }
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/p","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::wanting_branches(tx, &[sid]);
    let mut state = ReaderState::new(dir.join("projects"));
    process_session_added(&pidfile, &mut state, &mut sink);
    let mut got = Vec::new();
    while let Ok(f) = rx.try_recv() {
        got.push(f);
    }
    (got, state)
}

/// 这份记录的链索引到此刻整条走过几格（每次整份重算记一遍节点数）。
fn chain_walked(state: &ReaderState, dir: &Path, sid: &str) -> u64 {
    let path = dir
        .join("projects")
        .join("proj-h")
        .join(format!("{sid}.jsonl"));
    state
        .branches
        .get(&path_key(&path))
        .map_or(0, |c| c.walked())
}

fn branch_lists(frames: &[Frame]) -> Vec<Vec<String>> {
    frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionBranch(crate::wire::SessionBranch { off, .. }) => Some(off.clone()),
            _ => None,
        })
        .collect()
}

/// ★ hot1（4.1.9 上报）：一条活会话的主记录很长、回退重发与排队行很多（真机上 12 万多行、两千多处分叉、八千多行排队）⇒
/// 冷接宣告那一趟逐条喂链索引，每处分叉 / 每行排队都整份重算一次 ⇒ 平方，watcher 线程空转、谁都宣告不出去。
/// 钉：同形的合成记录宣告一次，链索引整条只走一遍（计格数，不按墙钟），清单与整批算的逐条相同。
#[cfg(target_os = "linux")]
#[test]
fn announcing_a_record_full_of_forks_and_queued_lines_walks_the_chain_once() {
    let dir = std::env::temp_dir().join(format!("ccm-hot1-prime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let n = 3_000;
    let body = long_branchy_record(n, 14, 4);
    let want = off_of_record(&body);
    assert!(want.len() > 100, "合成记录该有不少主线外的：{}", want.len());
    let (frames, state) = announce_record(&dir, "hot-sid", &body);
    let walked = chain_walked(&state, &dir, "hot-sid");
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        branch_lists(&frames),
        [want],
        "宣告之后整份发一次，与整批算的相同"
    );
    assert!(
        walked <= n as u64,
        "{n} 条的记录宣告一次，链索引整条走了 {walked} 格 —— 又在按条整份重算（平方）"
    );
}

/// ★ hot1 同一处的另一条来路：一趟读进一大段新行（一口气追加很多 · 从 0 重读）⇒ 链索引整段记完只算一次，
/// 不是每行一次；清单那一帧整段读完后发一帧。
#[cfg(target_os = "linux")]
#[test]
fn reading_a_big_batch_of_new_lines_walks_the_chain_once() {
    let dir = std::env::temp_dir().join(format!("ccm-hot1-batch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let n = 3_000;
    let body = long_branchy_record(n, 14, 4);
    let want = off_of_record(&body);
    // 宣告时记录还没建（游标在 0），之后整份一口气写进来。
    let (_, mut state) = announce_record(&dir, "hot-sid2", "");
    let path = dir.join("projects").join("proj-h").join("hot-sid2.jsonl");
    std::fs::write(&path, &body).unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::wanting_branches(tx, &["hot-sid2"]);
    process_jsonl(&path, &mut state, &mut sink);
    let mut frames = Vec::new();
    while let Ok(f) = rx.try_recv() {
        frames.push(f);
    }
    let walked = chain_walked(&state, &dir, "hot-sid2");
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        branch_lists(&frames),
        [want],
        "整段读完发一帧，与整批算的相同"
    );
    assert!(
        walked <= n as u64,
        "一趟读进 {n} 条，链索引整条走了 {walked} 格 —— 又在逐行整份重算（平方）"
    );
}

/// ★ hot1 同一处的第三形：没有分叉、排队行极多（主线外恒空）⇒ 每行排队都要问一次「主线外有没有东西」，
/// 那一问不许逐格数整条主线（逐行数一遍 ⇒ 平方）。
#[cfg(target_os = "linux")]
#[test]
fn queued_lines_without_forks_do_not_walk_the_chain() {
    let dir = std::env::temp_dir().join(format!("ccm-hot1-queue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let n = 3_000;
    let body = long_branchy_record(n, usize::MAX, 2);
    let (frames, state) = announce_record(&dir, "hot-sid3", &body);
    let walked = chain_walked(&state, &dir, "hot-sid3");
    std::fs::remove_dir_all(&dir).ok();
    let added = frames
        .iter()
        .filter(|f| matches!(f, Frame::SessionAdded(_)))
        .count();
    assert_eq!(
        (added, branch_lists(&frames).len()),
        (1, 0),
        "宣告一次；主线外恒空 ⇒ 不发清单"
    );
    assert!(
        walked <= n as u64,
        "{n} 条、{} 行排队、没有分叉，链索引整条走了 {walked} 格 —— 排队那一问在逐格数主线",
        n / 2
    );
}

/// 8a b：`session_branch` 只发变了的那一截 ⇒ 一条连接丢过它一帧，手上的清单就对不上；下一次变的时候它拿整份（`at = 0`）。
#[test]
fn a_connection_that_lost_a_branch_frame_gets_the_whole_list_next_time() {
    // 通道恰好装得下四帧「other」的空清单。
    let other = Frame::branch_pages("other", "/p/o.jsonl", &[], &[], 0);
    let (tx, mut rx) = frame_channel(4 * wire_bytes(&other[0]));
    let mut sink = FrameSink::wanting_branches(tx, &["s", "other"]);
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let branches = |rx: &mut FrameRx| {
        let mut v = Vec::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionBranch(crate::wire::SessionBranch { at, off, .. }) = f {
                v.push((at, off));
            }
        }
        v
    };
    sink.branch("s", "/p/s.jsonl", (&ids(&["a"]), &[]), 0);
    assert_eq!(branches(&mut rx), [(0, ids(&["a"]))]);
    // 通道挤满 ⇒ 这一截（前 1 条照旧，其后 b）丢了。
    for _ in 0..4 {
        sink.branch("other", "/p/o.jsonl", (&[], &[]), 0);
    }
    sink.branch("s", "/p/s.jsonl", (&ids(&["a", "b"]), &[]), 1);
    assert!(
        branches(&mut rx).iter().all(|(_, o)| o.is_empty()),
        "丢的那一截不该到"
    );
    // 再变一次：这条连接拿整份，不是「前 2 条照旧」。
    sink.branch("s", "/p/s.jsonl", (&ids(&["a", "b", "c"]), &[]), 2);
    assert_eq!(branches(&mut rx), [(0, ids(&["a", "b", "c"]))]);
    // 之后照旧只拿那一截。
    sink.branch("s", "/p/s.jsonl", (&ids(&["a", "b", "c", "d"]), &[]), 3);
    assert_eq!(branches(&mut rx), [(3, ids(&["d"]))]);
}

/// read8c：主线外清单只给在 `stream-watch.branch` 里要了的连接，照它交回的手上那份只补缺的那一截 —— 换不换连接都一样：
/// 不要（手机那一形）⇒ 一帧不收；接上来那一份此刻的样子里没有清单；交回最后一帧的条数与摘要 ⇒ 只一帧空的；
/// 摘要对不上 · 换了一份记录 · 这条连接丢过它的帧 ⇒ 整份。
#[cfg(target_os = "linux")]
#[test]
fn a_connection_gets_only_the_branch_tail_it_says_it_lacks() {
    use crate::wire::{BranchHeld, WatchAsk};
    let dir = std::env::temp_dir().join(format!("ccm-read8c-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let body = long_branchy_record(600, 30, usize::MAX);
    let (_, mut state) = announce_record(&dir, "rw-sid", &body);
    let path = dir.join("projects/proj-h/rw-sid.jsonl");
    let p = path.to_string_lossy().into_owned();
    // 每条连接一个通道；收下的清单帧 ⇒ `(at, 条数, sum)`。
    let drain = |rx: &mut FrameRx| {
        let mut v = Vec::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionBranch(crate::wire::SessionBranch { at, off, sum, .. }) = f {
                v.push((at, off.len() as u64, sum));
            }
        }
        v
    };
    let ask = |held: Option<BranchHeld>| WatchAsk {
        sids: vec!["rw-sid".into()],
        branch: held.into_iter().collect(),
        ..Default::default()
    };
    let none = BranchHeld {
        sid: "rw-sid".into(),
        ..Default::default()
    };
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    // 接上来那一份此刻的样子：不带清单。
    let (tx1, mut rx1) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    join(
        Sub::new(1, tx1, crate::common::time::Tz::default()),
        None,
        &mut state,
        &mut sink,
    );
    assert!(drain(&mut rx1).is_empty(), "新连接一接上就推了主线外清单");
    // 只报名单、不要清单 ⇒ 一帧不收。
    watch_sessions(0, ask(None), &mut state, &mut sink);
    assert!(drain(&mut rx).is_empty(), "没要清单的连接收到了清单");
    // 要了、手上没有 ⇒ 整份。
    watch_sessions(0, ask(Some(none.clone())), &mut state, &mut sink);
    let first = drain(&mut rx);
    let whole: u64 = first.iter().map(|(_, n, _)| n).sum();
    assert!(
        whole > 0 && first[0].0 == 0,
        "手上没有却没给整份：{first:?}"
    );
    let last = first.last().unwrap().2.clone();
    let held = BranchHeld {
        sid: "rw-sid".into(),
        path: Some(p.clone()),
        at: whole,
        sum: Some(last.clone()),
    };
    // 换一条连接、交回手上那份 ⇒ 只一帧，从它手上的条数起、一条不带。
    watch_sessions(1, ask(Some(held.clone())), &mut state, &mut sink);
    assert_eq!(
        drain(&mut rx1),
        [(whole, 0, last.clone())],
        "新连接交回了手上那份，却又整份重发"
    );
    // 同一条连接切走再切回来（客户端照样交回手上那份）⇒ 同上。
    watch_sessions(
        0,
        WatchAsk {
            sids: vec!["other".into()],
            ..Default::default()
        },
        &mut state,
        &mut sink,
    );
    watch_sessions(0, ask(Some(held.clone())), &mut state, &mut sink);
    assert_eq!(
        drain(&mut rx),
        [(whole, 0, last.clone())],
        "换 tab 回来又整份重发了主线外清单"
    );
    // 摘要对不上 · 换了一份记录 ⇒ 整份。
    for bad in [
        BranchHeld {
            sum: Some("0000000000000000".into()),
            ..held.clone()
        },
        BranchHeld {
            path: Some("/elsewhere.jsonl".into()),
            ..held.clone()
        },
    ] {
        watch_sessions(1, WatchAsk::default(), &mut state, &mut sink);
        watch_sessions(1, ask(Some(bad.clone())), &mut state, &mut sink);
        let got = drain(&mut rx1);
        assert_eq!(
            (got[0].0, got.iter().map(|(_, n, _)| n).sum::<u64>()),
            (0, whole),
            "{bad:?} 却没给整份"
        );
    }
    // 丢过它一帧（手上的对不上）⇒ 整份。
    watch_sessions(0, WatchAsk::default(), &mut state, &mut sink);
    sink.subs[0].branch_stale.insert(p.clone());
    watch_sessions(0, ask(Some(held)), &mut state, &mut sink);
    let again = drain(&mut rx);
    assert_eq!(
        (again[0].0, again.iter().map(|(_, n, _)| n).sum::<u64>()),
        (0, whole),
        "丢过帧却没给整份"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// read8c（瓶颈 #8 实时那一半）：实时读进来的一行只从文本解析一次 —— 成品 · 链事实 · 运行簿都吃同一份。
/// 语料是占位字的人话 / 回复（含一轮结束那一形）。
#[cfg(target_os = "linux")]
#[test]
fn a_live_line_is_parsed_from_text_once() {
    let dir = std::env::temp_dir().join(format!("ccm-read8c-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_, mut state) = announce_record(&dir, "once-sid", "");
    let path = dir.join("projects/proj-h/once-sid.jsonl");
    let lines = [
        r#"{"type":"user","uuid":"u1","parentUuid":null,"timestamp":"t1","message":{"role":"user","content":"w"}}"#,
        r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","timestamp":"t2","message":{"role":"assistant","content":[{"type":"text","text":"w"}],"stop_reason":"tool_use"}}"#,
        r#"{"type":"assistant","uuid":"a2","parentUuid":"a1","timestamp":"t3","message":{"role":"assistant","content":[{"type":"text","text":"w"}],"stop_reason":"end_turn"}}"#,
    ];
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    crate::agents::LINE_PARSES.with(|c| c.set(0));
    process_jsonl(&path, &mut state, &mut sink);
    let parses = crate::agents::LINE_PARSES.with(std::cell::Cell::get);
    let mut kinds = Vec::new();
    while let Ok(f) = rx.try_recv() {
        kinds.push(kind_of(&f));
    }
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        kinds.iter().filter(|k| **k == "line").count(),
        3,
        "{kinds:?}"
    );
    assert_eq!(
        parses, 3,
        "3 行实时读进来从文本解析了 {parses} 次（该一行一次）"
    );
}

/// 隐藏那一格：宣告那一帧带着它（注解里点了「隐藏」的会话一宣告就带 `by: self`）；之后注解变了 ⇒ 重判，变了的那一条推一帧
/// `changed {session_hidden, key: sid, body: {hidden}}`、记着的那一帧跟着换（之后接上来的连接拿新的）；没变 ⇒ 不推。
#[test]
fn the_announcement_carries_the_hidden_cell_and_a_change_is_pushed() {
    let dir = std::env::temp_dir().join(format!("ccm-hidden-push-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pin = |on: bool| {
        let mut t = crate::history::history_annotations::Table::new();
        if on {
            t.insert(
                "sid-h".into(),
                crate::history::history_annotations::Entry {
                    hide: Some(crate::history::history_annotations::Hide::On),
                    ..Default::default()
                },
            );
        }
        t
    };
    state.annotations = pin(true);
    let path = dir.join(format!("{pid}.json"));
    std::fs::write(
        &path,
        format!(r#"{{"pid":{pid},"sessionId":"sid-h","cwd":"/x","kind":"interactive","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    // 组那一半先记下一次（注解读进来那一下），之后隐藏组多一位才推得出 `changed {groups}`。
    state.regroup(&mut sink);
    process_session_added(&path, &mut state, &mut sink);
    let Ok(Frame::SessionAdded(crate::wire::SessionAdded { hidden, .. })) = rx.try_recv() else {
        panic!("该先宣告")
    };
    assert_eq!(
        hidden.map(|h| h.by),
        Some(cmd_wire::sessions::session::HiddenBy::Own)
    );
    let mut groups = 0;
    while let Ok(f) = rx.try_recv() {
        groups += usize::from(matches!(f, Frame::Changed(crate::wire::Changed::Groups {})));
    }
    assert_eq!(
        groups, 1,
        "隐藏的会话起来 ⇒ 隐藏组多一位，推一帧 changed {{groups}}"
    );
    // ★ 推出去那一刻，groups-here 读的那一份里已经有它（同一份集合、不靠活会话表何时发布）。
    assert!(
        crate::history::groups::hidden_members(&state.homes).contains("sid-h"),
        "推了 changed {{groups}}，groups-here 读到的隐藏组员里却还没有它"
    );
    // 同一张表再读一遍 ⇒ 没变，不推。
    state.reload_annotations((pin(true), Default::default()), &mut sink);
    let mut pushed = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::Changed(c) = f {
            pushed.push(c);
        }
    }
    assert!(pushed.is_empty(), "没变也推了：{pushed:?}");
    // 取消隐藏（摘掉单个那一格、规则也不隐藏）⇒ 推一帧 `hidden: null`。
    state.reload_annotations((pin(false), Default::default()), &mut sink);
    while let Ok(f) = rx.try_recv() {
        if let Frame::Changed(c) = f {
            pushed.push(c);
        }
    }
    assert_eq!(
        pushed,
        vec![
            crate::wire::Changed::SessionHidden {
                key: "sid-h".to_string(),
                body: Some(cmd_wire::frame::HiddenNow { hidden: None }),
            },
            // 出了隐藏组 ⇒ 组那一半也变了。
            crate::wire::Changed::Groups {},
        ]
    );
    assert!(
        !crate::history::groups::hidden_members(&state.homes).contains("sid-h"),
        "出了隐藏组，groups-here 读的那一份里还留着它"
    );
    assert!(state
        .added
        .get("sid-h")
        .is_some_and(|a| a.wire.hidden.is_none()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 一次性会话（`claude -p` · SDK：进程状态文件写 SDK 入口）不是会话列表里的一条：不出 `session_added`、不进账、不进活会话 sid，
/// 退了也就没有离开「活」那一帧可发（审图那种一晚上几百个的不堆成一片已关闭）；那份 pidfile 照样标脏、进活会话表。
/// 同一套夹具只把入口换成 `cli` ⇒ 照常宣告（判的是入口，不是夹具别的哪一格）。
#[test]
fn a_one_off_session_is_not_announced_but_still_reaches_the_live_table() {
    let dir = std::env::temp_dir().join(format!("ccm-once-skip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let path = dir.join(format!("{pid}.json"));
    let run = |entrypoint: &str| {
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(dir.join("projects"));
        std::fs::write(
            &path,
            format!(r#"{{"pid":{pid},"sessionId":"sid-p","cwd":"/x","kind":"interactive","entrypoint":"{entrypoint}","procStart":"{ticks}"}}"#),
        )
        .unwrap();
        process_session_added(&path, &mut state, &mut sink);
        let mut added = Vec::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(a) = f {
                added.push(a.sid);
            }
        }
        (added, state)
    };
    let (added, state) = run("sdk-cli");
    assert!(added.is_empty(), "一次性会话不该宣告：{added:?}");
    assert!(state.sessions.is_empty(), "一次性会话不该进账");
    assert!(
        !state.active_sids.contains("sid-p"),
        "一次性会话不该进活会话 sid"
    );
    assert!(state.table_dirty, "pidfile 读过就该标脏、进活会话表");
    let (added, state) = run("cli");
    assert_eq!(added, vec!["sid-p".to_string()], "交互入口照常宣告");
    assert!(state.active_sids.contains("sid-p"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// ★ 先 `claude -p` 跑、后来 `claude --resume` 交互续上：记录开头一行仍说一次性（SDK 入口），pidfile 说交互入口
/// ⇒ pidfile 那一路只信此刻这个进程（`ProcFact.once`），照常宣告；记录头只给没有进程事实的开着写那一路问。
#[test]
fn a_session_resumed_interactively_after_a_one_off_run_is_announced() {
    let dir = test_home::scratch("once-then-resume");
    let sid = "00000000-0000-4000-8000-0000000000e1";
    let proj = dir.join("projects/-x");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(
        proj.join(format!("{sid}.jsonl")),
        format!(
            "{{\"type\":\"user\",\"sessionId\":\"{sid}\",\"entrypoint\":\"sdk-cli\",\"uuid\":\"u1\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
        ),
    )
    .unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let path = dir.join(format!("{pid}.json"));
    std::fs::write(
        &path,
        format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/x","kind":"interactive","entrypoint":"cli","procStart":"{ticks}"}}"#),
    )
    .unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    process_session_added(&path, &mut state, &mut sink);
    let mut added = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(a) = f {
            added.push(a.sid);
        }
    }
    assert_eq!(added, vec![sid.to_string()], "交互续上的会话该宣告");
    let _ = std::fs::remove_dir_all(&dir);
}

fn added_here(sid: &str) -> crate::wire::Frame {
    use crate::wire::SessionFaceExt as _;
    let face = crate::wire::SessionFace::of(crate::wire::Life::Live {
        activity: None,
        host: None,
    });
    cmd_wire::frame::decode(
        &serde_json::json!({
            "kind": "session_added", "sid": sid, "agent_kind": "claude",
            "face": face, "label": sid, "title": sid, "pid": 1,
        })
        .to_string(),
    )
    .expect("一帧")
}

/// ★ 在管的会话数（`sessions_here`）照事件推：宣告一条 ⇒ 推 1；数不变的帧（同一条再宣告一回）不推；那条会话离开 ⇒ 推 0。
#[test]
fn sessions_here_is_pushed_on_change_only() {
    let mut f = crate::observe::watcher::Faces::default();
    let mut rx = f.here();
    assert_eq!(*rx.borrow_and_update(), 0);
    f.take(&added_here("here-a"));
    assert!(rx.has_changed().unwrap(), "宣告了一条，没推");
    assert_eq!(*rx.borrow_and_update(), 1);
    f.take(&added_here("here-a"));
    assert!(!rx.has_changed().unwrap(), "数没变也推了");
    use crate::wire::FrameMake as _;
    f.take(&crate::wire::Frame::session_left(
        "here-a".into(),
        crate::wire::Life::Ended,
        None,
        None,
    ));
    assert!(rx.has_changed().unwrap(), "离开了一条，没推");
    assert_eq!(*rx.borrow_and_update(), 0);
}

/// 出方向通道按**字节**封顶：写出那一头不读、喂一千条 100 KB 的行（约 100 MB），
/// 压在通道里的字节不超过上限，超出的那些丢、记账；排空后下一帧之前先出 `Overflow`。
#[test]
fn the_outbound_channel_holds_at_most_its_byte_cap() {
    const CAP: usize = CHANNEL_MAX_BYTES.as_len();
    let (tx, mut rx) = frame_channel(CAP);
    let mut sink = FrameSink::new(tx);
    let fat = "x".repeat(100_000);
    for seq in 0..1_000u64 {
        sink.send(Frame::Line(crate::wire::Line {
            session_id: "big".into(),
            path: "/p".into(),
            seq,
            record: None,
            cwd: Some(fat.clone()),
            byte_offset: seq,
            rid: None,
            cells: Vec::new(),
        }));
    }
    let mut held = 0usize;
    while let Ok(f) = rx.try_recv() {
        held += serde_json::to_vec(&f).expect("序列化").len();
    }
    assert!(held <= CAP, "通道里压住 {held} 字节，上限 {CAP}");
    assert!(sink.subs[0].lines_lost > 0, "超出上限的那些要丢、记账");
    sink.send(Frame::SessionFileGone(crate::wire::SessionFileGone {
        session_id: "x".into(),
        path: "p".into(),
        said: Default::default(),
    }));
    assert!(
        matches!(rx.try_recv(), Ok(Frame::Overflow(_))),
        "排空后下一帧之前先出 Overflow"
    );
}

// === #43：心跳冻结、进程还在 ⇒ 不当它在跑 ===

/// 本测试进程当会话进程：pidfile 写 `status`、修改时刻拨到 `ago` 之前；`projects/` 下没有记录。
#[cfg(target_os = "linux")]
fn frozen_fixture(
    tag: &str,
    sid: &str,
    status: &str,
    ago: std::time::Duration,
) -> (std::path::PathBuf, std::path::PathBuf, ReaderState) {
    let dir = std::env::temp_dir().join(format!("ccm-beat-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("projects").join("-p")).unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(
            r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/p","procStart":"{ticks}","status":"{status}"}}"#
        ),
    )
    .unwrap();
    let then = std::time::SystemTime::now() - ago;
    std::fs::File::options()
        .write(true)
        .open(&pidfile)
        .unwrap()
        .set_modified(then)
        .unwrap();
    let state = ReaderState::new(dir.join("projects"));
    (dir, pidfile, state)
}

#[cfg(target_os = "linux")]
fn face_of(f: &Frame) -> Option<&crate::wire::SessionFace> {
    match f {
        Frame::SessionAdded(a) => Some(&a.face),
        Frame::SessionStatus(s) => Some(&s.face),
        _ => None,
    }
}

/// 宣告时 pidfile 说在跑、可它与记录已经 16 分钟没动静 ⇒ 宣告那一帧不说在跑（状态不明）。
#[cfg(target_os = "linux")]
#[test]
fn a_busy_session_silent_past_the_window_is_not_announced_as_working() {
    use crate::observe::runs::STALE_AFTER;
    let minute = std::time::Duration::from_secs(60);
    let (dir, pidfile, mut state) = frozen_fixture("old", "hb-old", "busy", STALE_AFTER + minute);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    let added = rx.try_recv().expect("宣告那一帧");
    assert_eq!(
        face_of(&added).map(|f| f.life.clone()),
        Some(crate::wire::WireLife::Live { activity: None }),
        "心跳停了 16 分钟、进程还在 ⇒ 不是在跑：{added:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 宣告时新鲜 ⇒ 在跑；此刻拨过时限再判 ⇒ 一帧不带 activity；记录写一行 ⇒ 再一帧回到在跑。等人的那条不判。
#[cfg(target_os = "linux")]
#[test]
fn a_working_session_goes_unclear_when_its_beat_stops_and_back_when_it_writes() {
    use crate::agents::SessionActivity;
    use crate::observe::runs::STALE_AFTER;
    let second = std::time::Duration::from_secs(1);
    let (dir, pidfile, mut state) = frozen_fixture("live", "hb-live", "busy", second);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    let added = rx.try_recv().expect("宣告那一帧");
    assert_eq!(
        face_of(&added).map(|f| f.life.clone()),
        Some(crate::wire::WireLife::Live {
            activity: Some(SessionActivity::Working)
        }),
        "一秒前还有动静 ⇒ 在跑"
    );
    while rx.try_recv().is_ok() {}
    let now = std::time::SystemTime::now();
    judge_beats(&mut state, &mut sink, now + STALE_AFTER - 10 * second);
    assert!(rx.try_recv().is_err(), "还没到时限 ⇒ 不发帧");
    judge_beats(&mut state, &mut sink, now + STALE_AFTER + second);
    let f = rx.try_recv().expect("过了时限 ⇒ 发一帧 session_status");
    assert!(matches!(f, Frame::SessionStatus(_)), "{f:?}");
    assert_eq!(
        face_of(&f).map(|f| f.life.clone()),
        Some(crate::wire::WireLife::Live { activity: None })
    );
    assert_eq!(
        face_of(&f).map(|f| f.dot),
        Some(crate::wire::SessionDot::Idle),
        "不画在跑那颗点"
    );
    assert_eq!(
        state
            .sessions
            .values()
            .filter(|e| e.frozen)
            .map(|e| e.sid.clone())
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from(["hb-live".to_string()]),
        "冻住的名单（交给清单那一半的那一份）"
    );
    judge_beats(&mut state, &mut sink, now + STALE_AFTER + 2 * second);
    assert!(rx.try_recv().is_err(), "已经说过冻住 ⇒ 不再发");
    // 记录写了一行 ⇒ 有动静了 ⇒ 回到 pidfile 说的那一态。
    let rec = dir.join("projects").join("-p").join("hb-live.jsonl");
    std::fs::write(&rec, "{\"type\":\"system\",\"uuid\":\"u1\"}\n").unwrap();
    process_jsonl(&rec, &mut state, &mut sink);
    let back: Vec<Frame> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(
        back.iter()
            .filter_map(face_of)
            .next_back()
            .map(|f| f.life.clone())
            == Some(crate::wire::WireLife::Live {
                activity: Some(SessionActivity::Working)
            }),
        "记录一写 ⇒ 最后一帧回到在跑：{back:?}"
    );
    assert!(
        !state.sessions.values().any(|e| e.frozen),
        "冻住那一格也撤掉"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 等人 · 有在跑的子运行：本来就安静 / 有别处的动静 ⇒ 过了时限也照 pidfile 说的。
#[cfg(target_os = "linux")]
#[test]
fn waiting_sessions_and_ones_with_running_children_are_not_judged_frozen() {
    use crate::agents::SessionActivity;
    use crate::observe::runs::STALE_AFTER;
    let hour = std::time::Duration::from_secs(3600);
    let (dir, pidfile, mut state) = frozen_fixture("wait", "hb-wait", "waiting", hour);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    let added = rx.try_recv().expect("宣告那一帧");
    assert_eq!(
        face_of(&added).map(|f| f.life.clone()),
        Some(crate::wire::WireLife::Live {
            activity: Some(SessionActivity::NeedsYou)
        })
    );
    while rx.try_recv().is_ok() {}
    judge_beats(&mut state, &mut sink, std::time::SystemTime::now() + hour);
    assert!(rx.try_recv().is_err(), "等人那一态安静是常态 ⇒ 不判");
    std::fs::remove_dir_all(&dir).ok();

    let (dir, pidfile, mut state) =
        frozen_fixture("kid", "hb-kid", "busy", std::time::Duration::from_secs(1));
    crate::observe::runs::testing::seed_running(&state.book, "hb-kid", "agent-1", None);
    process_session_added(&pidfile, &mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    judge_beats(
        &mut state,
        &mut sink,
        std::time::SystemTime::now() + STALE_AFTER + std::time::Duration::from_secs(1),
    );
    assert!(rx.try_recv().is_err(), "子运行还在跑 ⇒ 主运行不算冻住");
    std::fs::remove_dir_all(&dir).ok();
}

/// 纯判定：时限两侧各一格、正好到时限算冻住、钟往回拨不算。
#[test]
fn heard_within_truth_table() {
    use crate::platform::liveness::heard_within;
    let t0 = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let w = std::time::Duration::from_secs(900);
    let s = std::time::Duration::from_secs(1);
    assert!(heard_within(t0, t0 + w - s, w));
    assert!(!heard_within(t0, t0 + w, w), "正好到时限 ⇒ 冻住");
    assert!(!heard_within(t0, t0 + w + s, w));
    assert!(
        heard_within(t0 + s, t0, w),
        "最后动静在此刻之后（钟往回拨）⇒ 不算冻住"
    );
}

/// 挂着待答请求、pidfile 说在跑（挡着终端的那种框不改 pidfile 的状态）⇒ 交出去的点是需手动，不是在跑。
#[cfg(target_os = "linux")]
#[test]
fn a_session_with_a_pending_ask_is_announced_as_needing_you_even_if_its_pidfile_says_busy() {
    let second = std::time::Duration::from_secs(1);
    let (dir, pidfile, mut state) = frozen_fixture("asked", "hb-asked", "busy", second);
    state.asked.insert("hb-asked".to_string());
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    let added = rx.try_recv().expect("宣告那一帧");
    assert_eq!(
        face_of(&added).map(|f| f.dot),
        Some(crate::wire::SessionDot::NeedsYou),
        "有请求挂着 ⇒ 需手动：{added:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 请求挂上 · 撤掉（活会话表交来新的一份）⇒ 那一条各发一帧：挂上是需手动，撤掉回到 pidfile 说的在跑。
#[cfg(target_os = "linux")]
#[test]
fn an_ask_coming_and_going_flips_the_announced_dot() {
    let second = std::time::Duration::from_secs(1);
    let (dir, pidfile, mut state) = frozen_fixture("ask-flip", "hb-flip", "busy", second);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    let dot = |rx: &mut FrameRx| {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|f| face_of(&f).map(|f| f.dot))
            .last()
    };
    asked_now(
        ["hb-flip".to_string()].into_iter().collect(),
        &mut state,
        &mut sink,
    );
    assert_eq!(
        dot(&mut rx),
        Some(crate::wire::SessionDot::NeedsYou),
        "挂上 ⇒ 需手动"
    );
    asked_now(
        ["hb-flip".to_string()].into_iter().collect(),
        &mut state,
        &mut sink,
    );
    assert_eq!(dot(&mut rx), None, "没变 ⇒ 不发");
    asked_now(Default::default(), &mut state, &mut sink);
    assert_eq!(
        dot(&mut rx),
        Some(crate::wire::SessionDot::Running),
        "撤掉 ⇒ 回到在跑"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 这一份判据交给需手动的铃的收场读法读的那一本（登记表在控制面，观测层够不到；这个测试二进制里没有别人交读法）。
static ENDED_HERE: std::sync::Mutex<
    std::collections::BTreeMap<String, cmd_wire::sessions::asks::needs::AskEnd>,
> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// ★ 收场那一格跟脸走：请求收了场、铃响那一下推出去的脸带 `askEnd`（读的是登记表经铃交来的 `ended_of`）；
/// 这条会话又挂上请求那一下推出去的脸不带。
#[cfg(target_os = "linux")]
#[test]
fn the_face_pushed_after_an_ask_ends_carries_how_it_ended() {
    use cmd_wire::sessions::asks::needs::AskEnd;
    crate::history::needs_changed::answer_asked(
        Vec::new,
        |_| Vec::new(),
        |sid| ENDED_HERE.lock().unwrap().get(sid).cloned(),
    );
    let sid = "hb-ask-end";
    let second = std::time::Duration::from_secs(1);
    let (dir, pidfile, mut state) = frozen_fixture("ask-end", sid, "busy", second);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    let ended = |rx: &mut FrameRx| {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|f| face_of(&f).map(|f| f.ask_end.clone()))
            .last()
    };
    let hung = || [sid.to_string()].into_iter().collect();
    needs_rang(
        hung(),
        Some(sid.into()),
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    assert_eq!(ended(&mut rx), Some(None), "挂着、还没收过场 ⇒ 不带");

    let end = AskEnd {
        id: "ask-1".into(),
        said: cmd_wire::cells::Words("已有人答过".into()),
        stays: false,
    };
    ENDED_HERE.lock().unwrap().insert(sid.into(), end.clone());
    needs_rang(
        Default::default(),
        Some(sid.into()),
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    assert_eq!(
        ended(&mut rx),
        Some(Some(end)),
        "收了场 ⇒ 推出去的脸带那一格"
    );

    // 又挂上：登记表摘掉那一格（`Book::hang`）。
    ENDED_HERE.lock().unwrap().remove(sid);
    needs_rang(
        hung(),
        Some(sid.into()),
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    assert_eq!(ended(&mut rx), Some(None), "又挂上请求 ⇒ 不带");
    std::fs::remove_dir_all(&dir).ok();
}

/// 钩子交来「一轮结束」（活会话表记上、敲那条会话的铃）⇒ 那条会话补推一帧：pidfile 说在跑却比事件旧 ⇒ 闲着。
#[cfg(target_os = "linux")]
#[test]
fn a_turn_ended_event_resends_the_face_as_idle_over_an_older_busy_pidfile() {
    let second = std::time::Duration::from_secs(1);
    let (dir, pidfile, mut state) = frozen_fixture("turn-ended", "hb-turn-ended", "busy", second);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    process_session_added(&pidfile, &mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    crate::history::live_table::hear("hb-turn-ended", crate::agents::AgentEvent::TurnEnded);
    needs_rang(
        Default::default(),
        Some("hb-turn-ended".to_string()),
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    let dot = std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|f| face_of(&f).map(|f| f.dot))
        .last();
    assert_eq!(dot, Some(crate::wire::SessionDot::Idle), "照事件 ⇒ 闲着");
    std::fs::remove_dir_all(&dir).ok();
}

/// ★ 子 agent 挂上待答请求 ⇒ 那个会话的运行表那一项配上 needs、发一帧；没变不发；撤了再发一帧（不带了）。
#[test]
fn an_ask_from_a_sub_agent_dresses_its_run_and_sends_the_table() {
    let mut state = ReaderState::new(std::env::temp_dir().join("ccm-runs-needs-unused"));
    crate::observe::runs::testing::seed_running(&state.book, "s-n", "a", None);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let ask = crate::agents::asks::Asked {
        ask: crate::agents::asks::specimen(),
        since_ms: 1,
    };
    let hung = |sid: &str| {
        if sid == "s-n" {
            vec![ask.clone()]
        } else {
            Vec::new()
        }
    };
    let needs = |rx: &mut FrameRx| match rx.try_recv() {
        Ok(Frame::SessionRuns(s)) => Some(s.runs[0].needs.is_some()),
        Ok(other) => panic!("别的帧：{other:?}"),
        Err(_) => None,
    };
    dress_run_needs(&mut state, &mut sink, &hung);
    assert_eq!(needs(&mut rx), Some(true), "挂上 ⇒ 发一帧、那一项带 needs");
    dress_run_needs(&mut state, &mut sink, &hung);
    assert_eq!(needs(&mut rx), None, "没变 ⇒ 不发");
    dress_run_needs(&mut state, &mut sink, &|_: &str| Vec::new());
    assert_eq!(needs(&mut rx), Some(false), "撤了 ⇒ 再发一帧、不带了");
}

/// ★ 需手动的铃响一声 ⇒ 出方向推一帧 `changed {needs}`：带会话的带那个 key，不带会话的（整份可能变了）不带 key。
#[test]
fn the_needs_bell_goes_out_as_one_changed_needs_on_the_watcher_path() {
    let mut state = ReaderState::new(std::env::temp_dir().join("ccm-needs-bell-unused"));
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let needs = |rx: &mut FrameRx| -> Vec<Option<String>> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|f| match f {
                Frame::Changed(crate::wire::Changed::Needs { key }) => Some(key),
                _ => None,
            })
            .collect()
    };
    needs_rang(
        Default::default(),
        Some("s-bell".to_string()),
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    assert_eq!(needs(&mut rx), vec![Some("s-bell".to_string())]);
    needs_rang(
        Default::default(),
        None,
        &mut state,
        &mut sink,
        &|_: &str| Vec::new(),
    );
    assert_eq!(needs(&mut rx), vec![None], "不带会话 ⇒ 不带 key");
}

/// 〔后建的 `sessions/`〕目录在后端起来之后才建出来、pidfile 落在「建出来 → 挂上耳朵」那段窗里 ⇒ 由挂上那一下的重扫宣告。
/// 那一下也改了活会话表（`sessions-stop` 等冷路读的那一份），必须标脏 —— 否则表一直是起步时那份空表，宣告了的会话停不掉。
#[cfg(target_os = "linux")]
#[test]
fn a_sessions_dir_created_after_start_marks_the_live_table_dirty_on_rescan() {
    let root = std::env::temp_dir().join(format!("ccm-late-sessdir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("claude-home");
    std::fs::create_dir_all(&home).unwrap();
    let projects = crate::agents::claudecode::paths::projects_root(&home);
    let sessions = crate::agents::claudecode::paths::sessions_root(&home);

    let (etx, _erx) = std::sync::mpsc::channel::<WatchEvent>();
    let (mut fs_watch, _pending) = fs_ears(etx).expect("文件耳朵起不来");
    let mut ears = HomeEars::new(
        &crate::agents::IntoHomes::into_homes(&home)[0],
        &projects,
        &sessions,
    );
    ears.arm(&mut fs_watch);
    assert!(
        !ears.sessions_watched,
        "夹具坏了：`sessions/` 一开始就挂上了"
    );

    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(projects.clone());
    state.table_dirty = false; // 起步那一份已发布过

    // 建目录、写 pidfile，再把「目录出现」那一个事件交给耳朵（pidfile 自己的事件不会来：那时还没挂上）。
    let mut kid = vis2_sleeper();
    std::fs::create_dir_all(&sessions).unwrap();
    pidfile_of(&sessions, kid.id(), "late-sessdir");
    ears.on_path(&mut fs_watch, &sessions, &mut state, &mut sink);

    let mut added = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(crate::wire::SessionAdded { sid, .. }) = f {
            added.push(sid);
        }
    }
    let dirty = state.table_dirty;
    let _ = kid.kill();
    let _ = kid.wait();
    drop(fs_watch);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(
        added,
        vec!["late-sessdir".to_string()],
        "夹具坏了：重扫没宣告"
    );
    assert!(
        dirty,
        "后建的 `sessions/` 挂上时重扫宣告了会话，却没把活会话表标脏 —— `sessions-stop` 一直答「会话已结束」"
    );
}

// === 状态一句的读口（`locate::live_line`）：watcher 造脸时问它 ===

/// 一份记录：一条回复里调了 Bash、还没结果（夹具只造结构：占位命令）。
fn live_line_record(home: &Path, sid: &str) -> PathBuf {
    let dir = home.join("projects").join("-w-proj");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{sid}.jsonl"));
    let body = [
        r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-05T12:00:00Z","cwd":"/w/proj","message":{"content":"q"}}"#,
        r#"{"type":"assistant","uuid":"a-1","parentUuid":"u-1","timestamp":"2026-10-05T12:00:01Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#,
    ]
    .map(|l| format!("{l}\n"))
    .concat();
    std::fs::write(&p, body).unwrap();
    p
}

/// ★ 活会话、记录里有一条没结果的 Bash 调用 ⇒ 状态一句是「运行中 · 调用 Bash · …」，会走的那一截照调用那一刻起；不活 ⇒ 没有这一句。
#[test]
fn live_line_says_the_running_step_from_the_record() {
    let home = test_home::scratch("live-line");
    let sid = "0b1c2d3e-aaaa-4bbb-8ccc-1234567890ab";
    let p = live_line_record(&home, sid);
    let path = p.to_string_lossy().into_owned();
    let line = crate::observe::query::locate::live_line(
        &home,
        sid,
        &path,
        Some(crate::agents::SessionActivity::Working),
        &Default::default(),
    )
    .expect("活会话该有状态一句");
    let at = crate::common::time::parse_iso8601_ms("2026-10-05T12:00:01Z")
        .and_then(|ms| u64::try_from(ms).ok())
        .unwrap();
    let clock = line.clock.as_ref().expect("调用有时刻 ⇒ 带会走的那一截");
    assert_eq!(clock.from, at, "从调用那一刻起走");
    assert_eq!(
        clock.text.0,
        copy_core::copy_text(
            "sessionFace.state.runningFor",
            &[("tool", "Bash"), ("dur", "{dur}")]
        )
    );
    assert!(
        line.text.0.starts_with(&copy_core::copy_text(
            "sessionFace.state.running",
            &[("tool", "Bash")]
        )),
        "状态一句：{:?}",
        line.text
    );
    assert!(
        crate::observe::query::locate::live_line(&home, sid, &path, None, &Default::default())
            .is_none(),
        "不活 ⇒ 没有这一句"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 推出去的脸带状态一句：活会话的记录里有一条没结果的 Bash 调用 ⇒ 读完那一帧之后紧跟一帧 `session_status`，脸上 `line` 是「运行中 · 调用 Bash」、
/// 会走的从调用那一刻起；结果来了 ⇒ 状态一句变了，再一帧；之后的行不改这一句 ⇒ 不再发（补推不多于这三格真变的次数，也不多于行帧数）。
#[cfg(target_os = "linux")]
#[test]
fn the_pushed_face_carries_the_state_line_and_repushes_only_when_it_changes() {
    let dir = test_home::scratch("face-line");
    let proj = dir.join("projects").join("-w-proj");
    std::fs::create_dir_all(&proj).unwrap();
    let sid = "0b1c2d3e-aaaa-4bbb-8ccc-0000000000f1";
    let jsonl = proj.join(format!("{sid}.jsonl"));
    let call = r#"{"type":"assistant","uuid":"a-1","parentUuid":"u-1","timestamp":"2026-10-05T12:00:01Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#;
    std::fs::write(
        &jsonl,
        format!("{}\n{call}\n", r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-05T12:00:00Z","cwd":"/w/proj","message":{"content":"q"}}"#),
    )
    .unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/w/proj","procStart":"{ticks}","status":"busy"}}"#),
    )
    .unwrap();
    let drain = |rx: &mut FrameRx| {
        let mut out = Vec::new();
        while let Ok(f) = rx.try_recv() {
            out.push(f);
        }
        out
    };
    let faces = |frames: &[Frame]| -> Vec<crate::wire::SessionFace> {
        frames
            .iter()
            .filter_map(|f| match f {
                Frame::SessionStatus(s) => Some(s.face.clone()),
                _ => None,
            })
            .collect()
    };
    process_session_added(&pidfile, &mut state, &mut sink);
    let first = faces(&drain(&mut rx));
    let at = crate::common::time::parse_iso8601_ms("2026-10-05T12:00:01Z")
        .and_then(|ms| u64::try_from(ms).ok())
        .unwrap();
    match first.as_slice() {
        [f] => {
            assert_eq!(
                f.line.0,
                copy_core::copy_text("sessionFace.state.running", &[("tool", "Bash")])
            );
            assert_eq!(
                f.clock.as_ref().map(|c| c.from),
                Some(at),
                "会走的从调用那一刻起"
            );
        }
        other => panic!("读完之后该恰好一帧带状态一句的 session_status：{other:?}"),
    }
    // 结果来了：没有在跑的那一步了 ⇒ 状态一句换成「运行中」、不带会走的。
    let result = r#"{"type":"user","uuid":"u-2","parentUuid":"a-1","timestamp":"2026-10-05T12:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"ok"}]}}"#;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&jsonl)
        .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{result}\n").as_bytes()))
        .unwrap();
    process_jsonl(&jsonl, &mut state, &mut sink);
    let after = faces(&drain(&mut rx));
    match after.as_slice() {
        [f] => {
            assert_eq!(
                f.line.0,
                copy_core::copy_text("backend.status.connected", &[])
            );
            assert!(f.clock.is_none());
        }
        other => panic!("状态一句变了该恰好一帧：{other:?}"),
    }
    // 又一行、状态一句没变 ⇒ 只有行帧，不补推。
    let note = r#"{"type":"user","uuid":"u-3","parentUuid":"u-2","timestamp":"2026-10-05T12:00:03Z","isMeta":true,"message":{"content":"m"}}"#;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&jsonl)
        .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{note}\n").as_bytes()))
        .unwrap();
    process_jsonl(&jsonl, &mut state, &mut sink);
    let frames = drain(&mut rx);
    assert!(
        faces(&frames).is_empty(),
        "状态一句没变不补推：{:?}",
        faces(&frames)
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// ★ 接上来晚的那条连接（预读已交回、状态一句已推给之前那几条连接之后才接上：界面打开时优先读的那一条常这样）：
/// 给它的那一份里那条会话的脸带状态一句（同推出去的那一张，[`ReaderState::live_face`]），不只是那一态的名字 ——
/// 之后记录不长、状态一句不变就不再补推，缺的这一句就一直缺着。
#[cfg(target_os = "linux")]
#[test]
fn a_connection_that_joins_after_the_prime_gets_the_state_line_in_its_report() {
    let dir = test_home::scratch("face-late");
    let proj = dir.join("projects").join("-w-proj");
    std::fs::create_dir_all(&proj).unwrap();
    let sid = "0b1c2d3e-aaaa-4bbb-8ccc-0000000000f3";
    let jsonl = proj.join(format!("{sid}.jsonl"));
    let call = r#"{"type":"assistant","uuid":"a-1","parentUuid":"u-1","timestamp":"2026-10-05T12:00:01Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#;
    std::fs::write(
        &jsonl,
        format!("{}\n{call}\n", r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-05T12:00:00Z","cwd":"/w/proj","message":{"content":"q"}}"#),
    )
    .unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/w/proj","procStart":"{ticks}","status":"busy"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    let (late, mut late_rx) = watching_sub(7, &[sid]);
    sink.subs.push(late);
    report_to(7, &mut state, &mut sink);
    let mut faces = Vec::new();
    while let Ok(f) = late_rx.try_recv() {
        if let Frame::SessionAdded(a) = f {
            faces.push(a.face);
        }
    }
    let at = crate::common::time::parse_iso8601_ms("2026-10-05T12:00:01Z")
        .and_then(|ms| u64::try_from(ms).ok())
        .unwrap();
    match faces.as_slice() {
        [f] => {
            assert_eq!(
                f.line.0,
                copy_core::copy_text("sessionFace.state.running", &[("tool", "Bash")]),
                "晚接上的那一份只写了那一态：{f:?}"
            );
            assert_eq!(
                f.clock.as_ref().map(|c| c.from),
                Some(at),
                "晚接上的那一份没带会走的那一截"
            );
            assert_eq!(
                *f,
                state.live_face(sid),
                "那一份的脸与推出去的那一张不是同一处造的"
            );
        }
        other => panic!("那一份里该恰好一帧这条会话的 session_added：{other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// ★ 记录刚长、watcher 还没读那几行时有连接接上（或拥塞之后就地重报）：那一份照扫描图已带上新的那一句，
/// 之后 watcher 读到那几行、状态一句变了 ⇒ 照样推给所有连接一帧（造那一份不算推过）。
#[cfg(target_os = "linux")]
#[test]
fn a_report_in_between_does_not_swallow_the_next_push_of_the_state_line() {
    let dir = test_home::scratch("face-between");
    let proj = dir.join("projects").join("-w-proj");
    std::fs::create_dir_all(&proj).unwrap();
    let sid = "0b1c2d3e-aaaa-4bbb-8ccc-0000000000f4";
    let jsonl = proj.join(format!("{sid}.jsonl"));
    let call = r#"{"type":"assistant","uuid":"a-1","parentUuid":"u-1","timestamp":"2026-10-05T12:00:01Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#;
    std::fs::write(
        &jsonl,
        format!("{}\n{call}\n", r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-05T12:00:00Z","cwd":"/w/proj","message":{"content":"q"}}"#),
    )
    .unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join(format!("{pid}.json"));
    std::fs::write(
        &pidfile,
        format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/w/proj","procStart":"{ticks}","status":"busy"}}"#),
    )
    .unwrap();
    process_session_added(&pidfile, &mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    let result = r#"{"type":"user","uuid":"u-2","parentUuid":"a-1","timestamp":"2026-10-05T12:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"ok"}]}}"#;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&jsonl)
        .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{result}\n").as_bytes()))
        .unwrap();
    let (late, _late_rx) = watching_sub(7, &[sid]);
    sink.subs.push(late);
    report_to(7, &mut state, &mut sink);
    process_jsonl(&jsonl, &mut state, &mut sink);
    let mut lines = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionStatus(s) = f {
            lines.push(s.face.line.0);
        }
    }
    assert_eq!(
        lines,
        vec![copy_core::copy_text("backend.status.connected", &[])],
        "状态一句变了，原有的那条连接没收到推的那一帧"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// pidfile 刚说在等的那一下，造脸用的活会话表还是之前那张（读不到在等什么 · 等了多久）：表重造发布那一下照新表重算、补推一帧，
/// 脸上是等批准那一句、带会走的那一截。
#[cfg(target_os = "linux")]
#[test]
fn the_waiting_line_is_repushed_once_the_live_table_is_published() {
    let dir = test_home::scratch("face-wait");
    let proj = dir.join("projects").join("-w-proj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(dir.join("sessions")).unwrap();
    let sid = "0b1c2d3e-aaaa-4bbb-8ccc-0000000000f2";
    let jsonl = proj.join(format!("{sid}.jsonl"));
    std::fs::write(
        &jsonl,
        format!(
            "{}\n{}\n",
            r#"{"type":"user","uuid":"u-1","timestamp":"2026-10-05T12:00:00Z","cwd":"/w/proj","message":{"content":"q"}}"#,
            r#"{"type":"assistant","uuid":"a-1","parentUuid":"u-1","timestamp":"2026-10-05T12:00:01Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#
        ),
    )
    .unwrap();
    let pid = std::process::id();
    let ticks = proc_starttime(pid).expect("own starttime");
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(dir.join("projects"));
    let pidfile = dir.join("sessions").join(format!("{pid}.json"));
    let write = |status: &str, extra: &str| {
        std::fs::write(
            &pidfile,
            format!(r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"/w/proj","procStart":"{ticks}","status":"{status}"{extra}}}"#),
        )
        .unwrap();
    };
    write("busy", "");
    process_session_added(&pidfile, &mut state, &mut sink);
    publish_and_resay(&mut state, &mut sink);
    while rx.try_recv().is_ok() {}
    // pidfile 改成在等：造脸那一下发布着的还是说在跑的那张表。
    write(
        "waiting",
        r#","waitingFor":"permission prompt","statusUpdatedAt":1791201602000"#,
    );
    process_session_added(&pidfile, &mut state, &mut sink);
    publish_and_resay(&mut state, &mut sink);
    let mut last = None;
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionStatus(s) = f {
            last = Some(s.face);
        }
    }
    let face = last.expect("该有 session_status");
    let kind = copy_core::copy_text("beSession.needs.approve", &[]);
    assert_eq!(face.line.0, kind, "等的种类照新表写");
    assert!(face.clock.is_some(), "带已等多久那一截：{face:?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// 那条连接收到的帧（按到的先后）。
fn drained(rx: &mut FrameRx) -> Vec<Frame> {
    let mut v = Vec::new();
    while let Ok(f) = rx.try_recv() {
        v.push(f);
    }
    v
}

/// ★ 先红的那一条：attach 行要了成品的连接（桌面壳）收一帧 `session_added` ⇒ 紧跟一帧 `session_seats` 带那一条此刻整条；
/// 不要成品的连接（手机 · 各台的常驻流）一帧都不多。
#[test]
fn a_folded_connection_gets_the_seat_right_after_each_session_frame() {
    let (tx0, mut rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (tx1, mut rx1) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    sink.subs
        .push(Sub::new(1, tx1, crate::common::time::Tz::default()).folded());
    sink.send(added_frame("fold-a"));
    let plain: Vec<String> = drained(&mut rx0).iter().map(kind_of).collect();
    assert_eq!(plain, ["session_added"], "不要成品的连接多收了");
    let got = drained(&mut rx1);
    let Frame::SessionAdded(meta) = &got[0] else {
        panic!("会话帧原样在前：{got:?}")
    };
    assert!(
        matches!(&got[1..], [Frame::SessionSeats(s)]
            if !s.whole && s.seats == [cmd_wire::frame::SessionSeat::of("fold-a", Some(meta), None, None, None)]),
        "{got:?}"
    );
}

/// 那个会话的一行记录（画成 `draw` 那一形）。
fn drawn_line(sid: &str, seq: u64, draw: cmd_wire::sessions::record::Draw) -> Frame {
    Frame::Line(crate::wire::Line {
        session_id: sid.into(),
        path: format!("/w/{sid}.jsonl"),
        seq,
        record: Some(
            cmd_wire::sessions::record::Record {
                agent: cmd_wire::AgentKind::new("claude"),
                id: format!("r{seq}"),
                at: None,
                time_text: None,
                at_ms: None,
                draw,
                human: false,
                body: cmd_wire::sessions::record::Body::Title {
                    text: String::new(),
                    by: cmd_wire::sessions::record::TitleBy::Agent,
                },
            }
            .into(),
        ),
        cwd: None,
        byte_offset: seq,
        rid: None,
        cells: Vec::new(),
    })
}

/// 收到的帧里的未读那几帧（会话 · 写好的字）。
fn unread_of(frames: &[Frame]) -> Vec<(String, Option<String>)> {
    frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionUnread(u) => Some((u.sid.clone(), u.said.as_ref().map(|w| w.0.clone()))),
            _ => None,
        })
        .collect()
}

/// 一条只看 `watch` 那几个的连接（号 `id`）。
fn watching_sub(id: u64, watch: &[&str]) -> (Sub, FrameRx) {
    let (tx, rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sub = Sub::new(id, tx, crate::common::time::Tz::default());
    sub.watching = Some(watch.iter().map(|s| s.to_string()).collect());
    (sub, rx)
}

/// ★ 未读按连接数：只看 a 的那条连接，b 每扇一行该建卡的记录加一（行照旧不投给它）、不建卡的行不算；
/// 一批末了只给它一帧写好的字，没变不再给；超 99 写「99+」，封顶之后字不变不再给。没报过名单（全看）的那条连接一帧未读都没有。
#[test]
fn a_background_sessions_card_lines_are_counted_per_connection() {
    use cmd_wire::sessions::record::Draw;
    let (tx0, mut rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (sub, mut rx1) = watching_sub(1, &["a"]);
    sink.subs.push(sub);
    for seq in 1..=3 {
        sink.send(drawn_line("b", seq, Draw::Card));
    }
    sink.send(drawn_line("b", 4, Draw::Steps));
    sink.send(drawn_line("a", 5, Draw::Card));
    sink.settle_unread();
    let got = drained(&mut rx1);
    assert!(
        !got.iter()
            .any(|f| matches!(f, Frame::Line(l) if l.session_id == "b")),
        "名单外的行照旧不投：{got:?}"
    );
    assert_eq!(unread_of(&got), [("b".to_string(), Some("3".to_string()))]);
    assert!(
        unread_of(&drained(&mut rx0)).is_empty(),
        "全看的连接没有未读"
    );
    sink.settle_unread();
    assert!(unread_of(&drained(&mut rx1)).is_empty(), "没变不再给");
    for seq in 6..=105 {
        sink.send(drawn_line("b", seq, Draw::Card));
    }
    sink.settle_unread();
    assert_eq!(
        unread_of(&drained(&mut rx1)),
        [("b".to_string(), Some("99+".to_string()))]
    );
    sink.send(drawn_line("b", 106, Draw::Card));
    sink.settle_unread();
    assert!(
        unread_of(&drained(&mut rx1)).is_empty(),
        "封顶之后字不变不给"
    );
}

/// ★ 进名单清零（给一帧不带字的）、在看时来的行不算；出名单从 0 起数（「离开那一刻」就是从那一刻起数）。
#[test]
fn watching_a_session_clears_its_unread_and_leaving_counts_from_zero() {
    use cmd_wire::sessions::record::Draw;
    let (tx0, _rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (sub, mut rx) = watching_sub(1, &["a"]);
    sink.subs.push(sub);
    let mut state = ReaderState::new(std::path::PathBuf::from("/nonexistent-projects"));
    let ask = |sids: &[&str]| crate::wire::WatchAsk {
        sids: sids.iter().map(|s| s.to_string()).collect(),
        branch: Vec::new(),
        kept: Vec::new(),
    };
    sink.send(drawn_line("b", 1, Draw::Card));
    sink.send(drawn_line("b", 2, Draw::Card));
    sink.settle_unread();
    assert_eq!(
        unread_of(&drained(&mut rx)),
        [("b".to_string(), Some("2".to_string()))]
    );
    watch_sessions(1, ask(&["a", "b"]), &mut state, &mut sink);
    sink.settle_unread();
    assert_eq!(unread_of(&drained(&mut rx)), [("b".to_string(), None)]);
    sink.send(drawn_line("b", 3, Draw::Card));
    sink.settle_unread();
    assert!(unread_of(&drained(&mut rx)).is_empty(), "在看时来的不算");
    watch_sessions(1, ask(&["a"]), &mut state, &mut sink);
    sink.settle_unread();
    assert!(unread_of(&drained(&mut rx)).is_empty(), "刚离开还是 0");
    sink.send(drawn_line("b", 4, Draw::Card));
    sink.settle_unread();
    assert_eq!(
        unread_of(&drained(&mut rx)),
        [("b".to_string(), Some("1".to_string()))]
    );
}

/// ★ 就地重报那一份（挤丢过帧之后）带上这条连接此刻的未读：丢过的那一帧未读补得回来。
#[test]
fn a_report_carries_the_connections_unread_now() {
    use cmd_wire::sessions::record::Draw;
    let (tx0, _rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (sub, mut rx) = watching_sub(1, &[]);
    sink.subs.push(sub);
    let mut state = ReaderState::new(std::path::PathBuf::from("/nonexistent-projects"));
    sink.send(drawn_line("b", 1, Draw::Card));
    sink.settle_unread();
    drained(&mut rx);
    report_to(1, &mut state, &mut sink);
    assert_eq!(
        unread_of(&drained(&mut rx)),
        [("b".to_string(), Some("1".to_string()))]
    );
}

/// ★ 要成品的连接（桌面壳）：未读那一帧之后紧跟那一条此刻整条，整条里带写好的字。
#[test]
fn a_folded_connections_seat_carries_its_unread() {
    use cmd_wire::sessions::record::Draw;
    let (tx0, _rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (sub, mut rx) = watching_sub(1, &["a"]);
    sink.subs.push(sub.folded());
    sink.send(added_frame("b"));
    sink.send(drawn_line("b", 1, Draw::Card));
    sink.settle_unread();
    let got = drained(&mut rx);
    let Some(Frame::SessionSeats(s)) = got.last() else {
        panic!("末了是那一条此刻整条：{got:?}")
    };
    assert_eq!(s.seats.len(), 1, "{s:?}");
    assert_eq!(s.seats[0].sid, "b");
    assert_eq!(s.seats[0].unread.as_ref().map(|w| w.0.as_str()), Some("1"));
}

/// ★ 一帧 `session_seats` 挤丢了 ⇒ 那条连接下一帧之前先收一份整本（不等重连）。
#[test]
fn a_lost_seats_frame_is_made_good_with_the_whole_book_before_the_next_frame() {
    let a = added_frame("lost-a");
    // 装得下那一帧宣告、装不下紧跟的那一格；空着时装得下一份整本。
    let (tx, mut rx) = frame_channel(2 * wire_bytes(&a));
    let mut sub = Sub::new(1, tx, crate::common::time::Tz::default()).folded();
    sub.push(a);
    let first: Vec<String> = drained(&mut rx).iter().map(kind_of).collect();
    assert_eq!(first, ["session_added"], "那一格 seats 该是挤丢了");
    sub.push(Frame::changed(Changed::Groups {}));
    let got = drained(&mut rx);
    assert!(
        matches!(&got[0], Frame::SessionSeats(s)
            if s.whole && s.seats.iter().map(|x| x.sid.as_str()).collect::<Vec<_>>() == ["lost-a"]),
        "{got:?}"
    );
}

/// 判据替身：别台此刻的整本（只答 `gap-pi`）。
fn gap_pi_whole(machine: &str) -> Option<cmd_wire::frame::SessionSeats> {
    (machine == "gap-pi").then(|| cmd_wire::frame::SessionSeats {
        seats: vec![cmd_wire::frame::SessionSeat::of(
            "pi-s", None, None, None, None,
        )],
        listed: true,
        whole: true,
    })
}

/// ★ 别台转来的一格挤丢了 ⇒ 补那台 `gap` 时紧跟那台此刻的整本（丢的可能是一格 `seats`，不等重连）。
#[test]
fn a_lost_relayed_frame_is_paid_with_a_gap_and_that_machines_whole_book() {
    relayed_wholes(gap_pi_whole);
    let line = Frame::Relayed(Relayed::Line {
        machine: "gap-pi".into(),
        line: format!(
            "{{\"kind\":\"session_status\",\"pad\":\"{}\"}}",
            "x".repeat(400)
        ),
    });
    let (tx, mut rx) = frame_channel(wire_bytes(&line) + 20);
    let mut sub = Sub::new(1, tx, crate::common::time::Tz::default());
    sub.push(line.clone());
    sub.push(line.clone());
    assert_eq!(drained(&mut rx).len(), 1, "第二格该挤丢");
    sub.push(Frame::changed(Changed::Groups {}));
    let got = drained(&mut rx);
    assert!(
        matches!(&got[..2], [Frame::Relayed(Relayed::Gap { machine }), Frame::Relayed(Relayed::Seats { machine: m2, seats })]
            if machine == "gap-pi" && m2 == "gap-pi" && seats.whole),
        "{got:?}"
    );
}

/// 号目录列表 ⇒ 根表要的「那一家各号的家」（`kinds` 里那一家才有，号名不要紧）。
fn homes_by(
    dirs: Vec<(&'static str, PathBuf)>,
) -> impl Fn(&crate::agents::Adapter) -> Vec<crate::agents::AccountHome> {
    move |a| {
        dirs.iter()
            .filter(|(k, _)| *k == a.kind)
            .map(|(_, d)| crate::agents::AccountHome {
                account: Some(d.display().to_string()),
                home: d.clone(),
            })
            .collect()
    }
}

/// 各号的会话目录：每一家 × 那一家的每个号（根表上那一根）各一个记录根；几个号链成同一处的只算一个；
/// 号表多一个号 ⇒ 它的记录根随即在里面。
#[cfg(unix)]
#[test]
fn every_account_of_every_family_gets_its_own_record_root_once() {
    let fake = crate::agents::fake::AGENT_KIND;
    let reg = [crate::agents::fake::full_row(|| None)];
    let pairs = |v: Vec<crate::agents::AccountRoot>| -> Vec<(&'static str, PathBuf)> {
        v.into_iter().map(|r| (r.kind, r.root)).collect()
    };
    let watched = |dirs: &[(&'static str, PathBuf)]| {
        crate::agents::watched_roots_among(&reg, &homes_by(dirs.to_vec()), &[])
    };
    let root = test_home::scratch("acctroots");
    let (a, b, c, d) = (
        root.join("a"),
        root.join("b"),
        root.join("c"),
        root.join("d"),
    );
    let root_of = |dir: &Path| crate::agents::records_root_among(&reg, fake, dir).unwrap();
    for dir in [&a, &b, &d] {
        std::fs::create_dir_all(root_of(dir)).unwrap();
    }
    std::fs::create_dir_all(&c).unwrap();
    std::os::unix::fs::symlink(root_of(&a), root_of(&c)).unwrap();
    let two = vec![(fake, a.clone()), (fake, b.clone()), (fake, c.clone())];
    assert_eq!(
        pairs(watched(&two)),
        vec![(fake, root_of(&a)), (fake, root_of(&b))],
        "c 的会话目录链到 a 那一份 ⇒ 只算一次"
    );
    let mut three = two.clone();
    three.push((fake, d.clone()));
    assert_eq!(
        pairs(watched(&three)),
        vec![
            (fake, root_of(&a)),
            (fake, root_of(&b)),
            (fake, root_of(&d))
        ],
        "号表多一个号 ⇒ 它的记录根随即在里面"
    );
    assert!(
        watched(&[("nobody", a.clone())]).is_empty(),
        "认不出的家没有记录根"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// 替身家（「开着即活」那一形）建两个号、各写一份会话 ⇒ 两份都出 `session_added`；号表多一个号 ⇒ 它的目录随即跟上，
/// 号表少一个号 ⇒ 它的目录摘掉。写者是本测试进程自己（开着那两份写）。
#[cfg(target_os = "linux")]
#[test]
fn sessions_written_under_two_accounts_both_announce_and_a_new_account_is_followed() {
    use crate::agents::fake;
    let kind = fake::AGENT_KIND;
    let reg = [crate::agents::Adapter {
        live: crate::agents::LiveBy::HeldOpen,
        ..fake::full_row(|| None)
    }];
    let root = test_home::scratch("acctannounce2");
    let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
    let sids = [
        "00000000-0000-4000-8000-0000000000a1",
        "00000000-0000-4000-8000-0000000000b2",
    ];
    let mut held = Vec::new();
    for (dir, sid) in [(&a, sids[0]), (&b, sids[1])] {
        let proj = crate::agents::records_root_among(&reg, kind, dir)
            .unwrap()
            .join("p");
        std::fs::create_dir_all(&proj).unwrap();
        let mut f = std::fs::File::create(proj.join(fake::session_file_name(sid))).unwrap();
        std::io::Write::write_all(&mut f, b"{}\n").unwrap();
        held.push(f);
    }
    std::fs::create_dir_all(crate::agents::records_root_among(&reg, kind, &c).unwrap()).unwrap();
    let dirs = |ds: &[&PathBuf]| -> Vec<(&'static str, PathBuf)> {
        ds.iter().map(|d| (kind, (*d).clone())).collect()
    };
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(root.join("projects"));
    let first = state.follow_accounts(&reg, &homes_by(dirs(&[&a, &b])));
    assert_eq!(first.added.len(), 2, "两个号的会话目录都跟上");
    assert!(first.added.iter().all(|(_, by_writer)| *by_writer));
    settle_all_writers(&mut state, &mut sink, None);
    let mut announced = std::collections::BTreeSet::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(s) = f {
            announced.insert(s.sid.clone());
        }
    }
    assert_eq!(
        announced,
        sids.iter().map(|s| s.to_string()).collect(),
        "两个号各写一份 ⇒ 两份都出 session_added"
    );
    let third = state.follow_accounts(&reg, &homes_by(dirs(&[&a, &b, &c])));
    assert_eq!(
        third
            .added
            .iter()
            .map(|(r, _)| r.clone())
            .collect::<Vec<_>>(),
        vec![crate::agents::records_root_among(&reg, kind, &c).unwrap()],
        "号表多一个号 ⇒ 只补它那一个"
    );
    let fewer = state.follow_accounts(&reg, &homes_by(dirs(&[&a, &c])));
    assert_eq!(
        fewer.removed,
        vec![crate::agents::records_root_among(&reg, kind, &b).unwrap()],
        "号表少一个号 ⇒ 摘它那一个"
    );
    drop(held);
    std::fs::remove_dir_all(&root).ok();
}

/// ★ 照根表盯：替身合成历史家（一个家两根：日期根 ＋ 归档根）两个号 ⇒ 四根都挂上；号表少一个号 ⇒ 它那两根摘掉；
/// 多一个号 ⇒ 补挂它那两根。
#[test]
fn every_root_of_every_account_on_the_root_table_is_followed() {
    use crate::agents::fake::runs::history as chats;
    let reg = [crate::agents::Adapter {
        live: crate::agents::LiveBy::HeldOpen,
        ..chats::row(|| None)
    }];
    let root = test_home::scratch("watchroots");
    let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
    let two_roots = |h: &Path| vec![chats::records_root(h), chats::shelf_root(h)];
    for h in [&a, &b, &c] {
        for r in two_roots(h) {
            std::fs::create_dir_all(r).unwrap();
        }
    }
    let homes =
        |hs: &[&PathBuf]| homes_by(hs.iter().map(|h| (chats::KIND, (*h).clone())).collect());
    let added = |d: &AccountRoots| d.added.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>();
    let mut state = ReaderState::new(root.join("projects"));
    let first = state.follow_accounts(&reg, &homes(&[&a, &b]));
    assert_eq!(
        added(&first),
        [two_roots(&a), two_roots(&b)].concat(),
        "两个号各两根 ⇒ 四根都挂上"
    );
    assert!(first.removed.is_empty());
    let fewer = state.follow_accounts(&reg, &homes(&[&a]));
    assert_eq!(fewer.removed, two_roots(&b), "号表少一个号 ⇒ 它那两根摘掉");
    assert!(added(&fewer).is_empty());
    let more = state.follow_accounts(&reg, &homes(&[&a, &c]));
    assert_eq!(added(&more), two_roots(&c), "号表多一个号 ⇒ 补挂它那两根");
    assert!(more.removed.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

/// 号目录经链接给出 ⇒ 挂上的根是解开链接后的那一份（写者那一路报回的是真路径，根要跟它比得上）。
#[cfg(target_os = "linux")]
#[test]
fn a_root_reached_through_a_link_is_followed_by_its_real_path() {
    use crate::agents::fake::runs::history as chats;
    let reg = [crate::agents::Adapter {
        live: crate::agents::LiveBy::HeldOpen,
        ..chats::row(|| None)
    }];
    let root = test_home::scratch("watchroots-link");
    let real = root.join("real");
    std::fs::create_dir_all(chats::records_root(&real)).unwrap();
    std::fs::create_dir_all(chats::shelf_root(&real)).unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let mut state = ReaderState::new(root.join("projects"));
    let got = state.follow_accounts(&reg, &homes_by(vec![(chats::KIND, link)]));
    let real = crate::platform::writers::absolute(&real);
    assert_eq!(
        got.added.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>(),
        vec![chats::records_root(&real), chats::shelf_root(&real)],
        "根该是解开链接后的真路径"
    );
    let again = state.follow_accounts(&reg, &homes_by(vec![(chats::KIND, root.join("link"))]));
    assert_eq!(
        again,
        AccountRoots::default(),
        "号表没变 ⇒ 再对齐一趟不摘不挂"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// ★ 号目录经链接给出、那个号底下开着一份记录写 ⇒ 那份会话照样宣告（写者那一路报回的是真路径）。
#[cfg(target_os = "linux")]
#[test]
fn a_session_under_an_account_reached_through_a_link_is_announced() {
    use crate::agents::fake;
    let kind = fake::AGENT_KIND;
    let reg = [crate::agents::Adapter {
        live: crate::agents::LiveBy::HeldOpen,
        ..fake::full_row(|| None)
    }];
    let root = test_home::scratch("acctlink-announce");
    let real = root.join("real");
    let sid = "00000000-0000-4000-8000-0000000000c3";
    let proj = crate::agents::records_root_among(&reg, kind, &real)
        .unwrap()
        .join("p");
    std::fs::create_dir_all(&proj).unwrap();
    let mut held = std::fs::File::create(proj.join(fake::session_file_name(sid))).unwrap();
    std::io::Write::write_all(&mut held, b"{}\n").unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(root.join("projects"));
    state.follow_accounts(&reg, &homes_by(vec![(kind, link)]));
    settle_all_writers(&mut state, &mut sink, None);
    let mut announced = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(s) = f {
            announced.push(s.sid.clone());
        }
    }
    assert_eq!(
        announced,
        vec![sid.to_string()],
        "经链接的号底下开着写的那一份该宣告"
    );
    drop(held);
    std::fs::remove_dir_all(&root).ok();
}

/// ★ 开着写那一路：记录开头一行那一家说一次性（`SessionLine.once`）⇒ 不宣告；同一套换成交互入口照常宣告。
/// 那一家照真注册表里有文本面的 claudecode 认词（`entrypoint`），只把判活换成「开着即活」走写者那一路。
#[cfg(target_os = "linux")]
#[test]
fn a_one_off_record_held_open_is_not_announced() {
    use crate::agents::claudecode;
    let kind = claudecode::AGENT_KIND;
    let reg = [crate::agents::Adapter {
        live: crate::agents::LiveBy::HeldOpen,
        ..claudecode::ADAPTER
    }];
    let root = test_home::scratch("oneoff-held");
    let home = root.join("home");
    let proj = crate::agents::records_root_among(&reg, kind, &home)
        .unwrap()
        .join("p");
    std::fs::create_dir_all(&proj).unwrap();
    let open = |sid: &str, entry: &str| {
        let mut f = std::fs::File::create(proj.join(format!("{sid}.jsonl"))).unwrap();
        let head = format!(
            "{{\"type\":\"user\",\"sessionId\":\"{sid}\",\"entrypoint\":\"{entry}\",\"uuid\":\"u-{sid}\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
        );
        std::io::Write::write_all(&mut f, head.as_bytes()).unwrap();
        f
    };
    let once = "00000000-0000-4000-8000-0000000000d1";
    let talk = "00000000-0000-4000-8000-0000000000d2";
    let held = [open(once, "sdk-cli"), open(talk, "cli")];
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(root.join("projects"));
    state.follow_accounts(&reg, &homes_by(vec![(kind, home)]));
    settle_all_writers(&mut state, &mut sink, None);
    let mut announced = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(s) = f {
            announced.push(s.sid.clone());
        }
    }
    assert_eq!(
        announced,
        vec![talk.to_string()],
        "记录开头说一次性的那份不宣告，交互入口的那份照常宣告"
    );
    drop(held);
    std::fs::remove_dir_all(&root).ok();
}

// ── 记录里自报的额度（替身家那一种行）──

/// 交上层那一手收到的（那一家 · 记录 · 几窗）。
static QUOTA_SAID: std::sync::Mutex<Vec<(String, PathBuf, Vec<crate::agents::QuotaWindow>)>> =
    std::sync::Mutex::new(Vec::new());

fn heard_quota(
    _own: &crate::platform::fs::Own,
    kind: &'static str,
    record: &Path,
    windows: Vec<crate::agents::QuotaWindow>,
) {
    QUOTA_SAID.lock().unwrap_or_else(|e| e.into_inner()).push((
        kind.to_string(),
        record.to_path_buf(),
        windows,
    ));
}

fn no_tag(_: u32, _: &str) -> crate::host::managed::Tagged {
    crate::host::managed::Tagged::default()
}

/// ★ 读记录那一路一行解出那一家自报的额度 ⇒ 当场交上层（那一家 · 这份记录 · 那几窗），不等会话停；别的行不交。
#[test]
fn a_line_that_reports_quota_is_handed_up_with_its_record() {
    let (tx, _rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let scratch = test_home::scratch("quota-said");
    let root = scratch.join("convos");
    let mut state = ReaderState::new(PathBuf::from("/p"));
    let row = crate::agents::fake::full_row(|| None);
    state.add_root(
        crate::agents::fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        row.records.expect("记录面"),
        false,
    );
    state.launch = Some((
        Reactions {
            tmux_server_up: || {},
            session_seen: |_, _, _| {},
            tag: no_tag,
            account_of: |_, _| None,
            quota_said: heard_quota,
            record_cells: |_, _| Vec::new(),
        },
        crate::platform::fs::Own::issue_data_at(&scratch),
    ));
    let path = root.join("p1").join("sess-s9.ndjson");
    let path_str = path.to_string_lossy().into_owned();
    for (i, raw) in [
        r#"{"role":"human","node":"n1","when":"t","words":"hi"}"#,
        r#"{"meter":{"burst":[0.25,1800003600],"long":[0.5,1800086400]}}"#,
    ]
    .into_iter()
    .enumerate()
    {
        let line = ReadLine {
            seq: i as u64,
            raw: raw.to_string(),
            byte_offset: 0,
            start: 0,
        };
        send_line("s9", &path_str, line, &mut state, &mut sink, false);
    }
    let got = std::mem::take(&mut *QUOTA_SAID.lock().unwrap_or_else(|e| e.into_inner()));
    assert_eq!(got.len(), 1, "只有自报额度那一行交上去：{got:?}");
    let (kind, record, windows) = &got[0];
    assert_eq!(kind, crate::agents::fake::AGENT_KIND);
    assert_eq!(record, &path);
    assert_eq!(
        windows
            .iter()
            .map(|w| (w.name.as_str(), w.used))
            .collect::<Vec<_>>(),
        vec![("burst", Some(0.25)), ("long", Some(0.5))]
    );
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 记录里自报的额度认哪个号：记录落在哪个号的会话目录底下就是哪个号（照那一家的记录根）；不在任何一个号底下 ⇒ 不猜。
#[test]
fn a_record_belongs_to_the_account_whose_records_root_holds_it() {
    let scratch = test_home::scratch("owner-of-record");
    let reg = [crate::agents::fake::full_row(|| None)];
    let kind = crate::agents::fake::AGENT_KIND;
    let first = scratch.join("first");
    let second = scratch.join("second");
    for d in [&first, &second] {
        std::fs::create_dir_all(d.join("convos").join("p1")).expect("mkdir");
    }
    let accounts = vec![
        ("first".to_string(), first.clone()),
        ("second".to_string(), second.clone()),
    ];
    let rec = second.join("convos").join("p1").join("sess-s9.ndjson");
    assert_eq!(
        crate::agents::owner_of_record(&reg, kind, &rec, &accounts).as_deref(),
        Some("second")
    );
    let stray = scratch.join("elsewhere").join("sess-s9.ndjson");
    assert_eq!(
        crate::agents::owner_of_record(&reg, kind, &stray, &accounts),
        None
    );
    // 号目录本身（不在记录根底下）也不算。
    let beside = first.join("sess-s9.ndjson");
    assert_eq!(
        crate::agents::owner_of_record(&reg, kind, &beside, &accounts),
        None
    );
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 记录不住记录树的那一家（合成历史面：一个家两根，日期根 ＋ 归档根）也照根表认号：
/// 号 b 归档根底下那一份 ⇒ b；号 a 日期根底下那一份 ⇒ a；两根之外 ⇒ 不猜。
#[test]
fn a_record_under_any_root_on_the_root_table_belongs_to_that_account() {
    use crate::agents::fake::runs::history as chats;
    let scratch = test_home::scratch("owner-of-record-roots");
    let reg = [chats::row(|| None)];
    let (a, b) = (scratch.join("a"), scratch.join("b"));
    for h in [&a, &b] {
        std::fs::create_dir_all(chats::records_root(h)).expect("mkdir");
        std::fs::create_dir_all(chats::shelf_root(h)).expect("mkdir");
    }
    let accounts = vec![("a".to_string(), a.clone()), ("b".to_string(), b.clone())];
    let shelved = chats::shelf_root(&b).join(chats::file_name("s1"));
    assert_eq!(
        crate::agents::owner_of_record(&reg, chats::KIND, &shelved, &accounts).as_deref(),
        Some("b"),
        "归档根也是那个号的根"
    );
    let dated = chats::records_root(&a).join(chats::file_name("s2"));
    assert_eq!(
        crate::agents::owner_of_record(&reg, chats::KIND, &dated, &accounts).as_deref(),
        Some("a")
    );
    let beside = a.join(chats::file_name("s3"));
    assert_eq!(
        crate::agents::owner_of_record(&reg, chats::KIND, &beside, &accounts),
        None,
        "号目录本身不是根"
    );
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 要成品的连接（attach 行带 `folded`）断了，它那本会话簿跟着摘：连上又断开三次 ⇒ 这边的会话簿条数回到零。
/// 走生产那一条：`WatcherPoke::attach` 发 `Join` · 丢 `Attachment` 发 `Leave`，照读循环那两臂分派。
#[test]
fn a_folded_connection_takes_its_session_book_with_it_when_it_leaves() {
    let books = |sink: &FrameSink| sink.subs.iter().filter(|s| s.book.is_some()).count();
    let mut state = ReaderState::new(std::path::PathBuf::from("/nonexistent-projects"));
    let (tx0, _rx0) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx0);
    let (events_tx, events) = std::sync::mpsc::channel();
    let poke = WatcherPoke(events_tx);
    let dispatch = |sink: &mut FrameSink, state: &mut ReaderState| {
        while let Ok(ev) = events.try_recv() {
            match ev {
                WatchEvent::Join(sub, watch) => join(sub, watch, state, sink),
                WatchEvent::Leave(id) => sink.leave(id),
                _ => panic!("连上断开只该有 Join · Leave"),
            }
        }
    };
    for round in 0..3 {
        let (rx, at) = poke.attach(&crate::common::time::Tz::default(), None, true);
        dispatch(&mut sink, &mut state);
        assert_eq!(books(&sink), 1, "第 {round} 次连上没有那本会话簿");
        sink.send(added_frame(&format!("book-{round}")));
        drop(at);
        dispatch(&mut sink, &mut state);
        assert_eq!(books(&sink), 0, "第 {round} 次断开后会话簿没摘");
        drop(rx);
    }
    assert_eq!(sink.subs.len(), 1, "只剩夹具那一条不要成品的连接");
}

/// 「某号凭据变了」认那几家声明的凭据文件名（`LoginFace.creds_file`），不写死哪一家：替身家的凭据名在 ⇒ 认；
/// 注册表里没有一家声明的名字 ⇒ 不认；不在 `<账号库>/<号>/` 底下 ⇒ 不认。
#[test]
fn a_credentials_change_is_recognised_by_the_names_the_families_declare() {
    let reg = [crate::agents::fake::full_row(|| None)];
    let creds = reg[0]
        .accounts
        .and_then(|f| f.login)
        .expect("替身家声明了凭据文件")
        .creds_file;
    let accts = Path::new("/h/.cc-monitor/accounts");
    assert!(credentials_touched_among(
        &reg,
        &accts.join("f").join(creds),
        accts
    ));
    assert!(!credentials_touched_among(
        &reg,
        &accts
            .join("f")
            .join(crate::agents::claudecode::LOGIN.creds_file),
        accts
    ));
    assert!(
        !credentials_touched_among(&reg, &accts.join(creds), accts),
        "不在号目录里"
    );
}

/// 子运行那几条判据的替身家记录面（`fake/history.rs`：子运行与父平铺同一目录，只开头那一行 `under` 指父）。
#[cfg(target_os = "linux")]
fn chat_face() -> crate::agents::RecordFace {
    use crate::agents::fake;
    fn chat_sid(p: &Path) -> Option<String> {
        let n = p.file_name()?.to_str()?;
        Some(
            n.strip_prefix("chat-")?
                .strip_suffix(".ndjson")?
                .to_string(),
        )
    }
    fn is_chat(p: &Path) -> bool {
        chat_sid(p).is_some()
    }
    let mut face = fake::full_row(|| None).records.expect("记录面");
    face.sid = chat_sid;
    face.is_session_file = is_chat;
    face.run_of = fake::runs::FACES.run_of;
    face.children = fake::runs::history::RUNS.children;
    face
}

/// 在替身家记录根底下写几份记录（sid · 正文），都开着写；回开着的句柄。
#[cfg(target_os = "linux")]
fn held_records(root: &Path, recs: &[(&str, &str)]) -> Vec<std::fs::File> {
    std::fs::create_dir_all(root).unwrap();
    recs.iter()
        .map(|(sid, body)| {
            let p = root.join(crate::agents::fake::runs::history::file_name(sid));
            let mut f = std::fs::File::create(p).unwrap();
            std::io::Write::write_all(&mut f, body.as_bytes()).unwrap();
            f
        })
        .collect()
}

/// 父 `ppp` 一份 ＋ 子运行 `kid` 一份（开头 `under` 指 `ppp`）。
const PARENT_AND_CHILD: [(&str, &str); 2] = [
    ("ppp", "{\"chat\":\"ppp\",\"dir\":\"/w\",\"said\":\"hi\"}\n"),
    (
        "kid",
        "{\"chat\":\"kid\",\"under\":\"ppp\"}\n{\"lane\":\"kid\",\"use\":\"Grep\"}\n",
    ),
];

/// ★ 认新会话先问那一家的 `ChildFace.owner`：替身家一份父记录、一份子运行记录都开着写 ⇒ 只宣告父那一条，子运行进父的运行表；
/// 这一家不答 owner ⇒ 两条都宣告。
#[cfg(target_os = "linux")]
#[test]
fn a_child_run_record_is_not_announced_as_a_session_but_joins_its_parents_runs() {
    use crate::agents::fake;
    let face = chat_face();
    let scratch = test_home::scratch("child-not-session");
    let root = fake::runs::history::records_root(&scratch);
    let (parent, child) = ("ppp", "kid");
    let held = held_records(&root, &PARENT_AND_CHILD);
    let announced = |face: crate::agents::RecordFace| {
        let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
        let mut sink = FrameSink::new(tx);
        let mut state = ReaderState::new(scratch.join("projects"));
        state.add_root(fake::AGENT_KIND, root.clone(), root.clone(), face, true);
        settle_all_writers(&mut state, &mut sink, None);
        let mut sids = std::collections::BTreeSet::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(s) = f {
                sids.insert(s.sid.clone());
            }
        }
        let runs: Vec<String> = state.book.runs(parent).into_iter().map(|r| r.run).collect();
        (sids, runs)
    };
    let (sids, runs) = announced(face);
    assert_eq!(
        sids,
        [parent.to_string()].into(),
        "子运行的记录不是会话：只宣告父那一条"
    );
    assert_eq!(runs, vec![child.to_string()], "子运行进父的运行表");
    let mut mute = face;
    mute.children = None;
    let (sids, _) = announced(mute);
    assert_eq!(
        sids,
        [parent.to_string(), child.to_string()].into(),
        "这一家不答 owner ⇒ 两条都宣告（夹具对得上那一道闸）"
    );
    drop(held);
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 判为子运行的记录记账：同一份子运行记录连收两批「打开了」⇒ 那一家的 `owner` 只问它一次（第二批跟在跟的一样跳过）。
/// `ChildFace` 的面在别的包里、包不了一层数次数 ⇒ 让「再问一次」露出来：两批之间删掉父那一份，再问的话替身家的 `owner`
/// 答 None（孤儿）、这份就被当成会话宣告；只问一次 ⇒ 两批都不出 `session_added`。
#[cfg(target_os = "linux")]
#[test]
fn a_record_judged_a_child_run_is_not_asked_about_again_on_the_next_open() {
    use crate::agents::fake;
    let scratch = test_home::scratch("child-asked-once");
    let root = fake::runs::history::records_root(&scratch);
    let held = held_records(&root, &PARENT_AND_CHILD);
    let kid = root.join(fake::runs::history::file_name("kid"));
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(scratch.join("projects"));
    state.add_root(
        fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        chat_face(),
        true,
    );
    let opened = || crate::platform::writers::OpenBatch {
        opened: vec![kid.clone()],
        closed: Vec::new(),
        overflowed: false,
    };
    on_writers(opened(), &mut state, &mut sink);
    std::fs::remove_file(root.join(fake::runs::history::file_name("ppp"))).unwrap();
    on_writers(opened(), &mut state, &mut sink);
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(s) = f {
            panic!(
                "第二批「打开了」又问了 owner、把子运行 {} 当会话宣告",
                s.sid
            );
        }
    }
    drop(held);
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 孤儿子运行：开头 `under` 指着一份不在的父 ⇒ 那一家的 `owner` 答不出父 ⇒ 照独立会话宣告（在清单里露出来、不藏）。
#[cfg(target_os = "linux")]
#[test]
fn an_orphan_child_run_record_is_announced_as_a_session_of_its_own() {
    use crate::agents::fake;
    let scratch = test_home::scratch("child-orphan");
    let root = fake::runs::history::records_root(&scratch);
    let held = held_records(&root, &PARENT_AND_CHILD[1..]);
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(scratch.join("projects"));
    state.add_root(
        fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        chat_face(),
        true,
    );
    settle_all_writers(&mut state, &mut sink, None);
    let mut sids = std::collections::BTreeSet::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::SessionAdded(s) = f {
            sids.insert(s.sid.clone());
        }
    }
    assert_eq!(sids, ["kid".to_string()].into(), "父不在的子运行照会话宣告");
    drop(held);
    std::fs::remove_dir_all(&scratch).ok();
}

/// 子运行的记录开头那一行还没到齐的那一刻：替身家父 `ppp` 开着写、子 `kid` 开着写却只写了 `first`（空 · 没写完的半行）⇒ 此刻不宣告；
/// 之后补上开头那一行（`rest`）、记录动了那一下 ⇒ 认成子运行：仍不宣告，进父的运行表。
#[cfg(target_os = "linux")]
fn head_lands_a_tick_later(tag: &str, first: &str, rest: &str) {
    use crate::agents::fake;
    let scratch = test_home::scratch(tag);
    let root = fake::runs::history::records_root(&scratch);
    let mut held = held_records(&root, &[PARENT_AND_CHILD[0], ("kid", first)]);
    let kid = root.join(fake::runs::history::file_name("kid"));
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(scratch.join("projects"));
    state.add_root(
        fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        chat_face(),
        true,
    );
    let announced = |rx: &mut FrameRx| {
        let mut sids = std::collections::BTreeSet::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(s) = f {
                sids.insert(s.sid.clone());
            }
        }
        sids
    };
    settle_all_writers(&mut state, &mut sink, None);
    assert_eq!(
        announced(&mut rx),
        ["ppp".to_string()].into(),
        "开头那一行没到的子运行记录此刻不认、不当会话宣告"
    );
    std::io::Write::write_all(&mut held[1], rest.as_bytes()).unwrap();
    record_moved(&kid, &mut state, &mut sink);
    assert!(
        announced(&mut rx).is_empty(),
        "开头那一行到了 ⇒ 认成子运行，不宣告"
    );
    let runs: Vec<String> = state.book.runs("ppp").into_iter().map(|r| r.run).collect();
    assert_eq!(runs, vec!["kid".to_string()], "子运行进父的运行表");
    drop(held);
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 空的子运行记录（建了、开头那一行还没写）：此刻不认，之后写了开头那一行再认成子运行。
#[cfg(target_os = "linux")]
#[test]
fn an_empty_child_run_record_is_judged_once_its_head_line_lands() {
    head_lands_a_tick_later(
        "child-head-empty",
        "",
        "{\"chat\":\"kid\",\"under\":\"ppp\"}\n{\"lane\":\"kid\",\"use\":\"Grep\"}\n",
    );
}

/// ★ 开头那一行写到一半（没有换行）：同样先不认，写完那一行再认。
#[cfg(target_os = "linux")]
#[test]
fn a_half_written_head_line_is_not_judged_until_it_is_whole() {
    head_lands_a_tick_later(
        "child-head-half",
        "{\"chat\":\"kid\",\"und",
        "er\":\"ppp\"}\n{\"lane\":\"kid\",\"use\":\"Grep\"}\n",
    );
}

/// ★ 普通会话（不是子运行）的记录建了还空着：此刻先不宣告；开头那一行到齐、记录动了那一下就宣告 —— 只拖到开头那一行到为止。
#[cfg(target_os = "linux")]
#[test]
fn a_plain_session_with_an_empty_record_is_announced_once_its_head_line_lands() {
    use crate::agents::fake;
    let scratch = test_home::scratch("plain-head-empty");
    let root = fake::runs::history::records_root(&scratch);
    let mut held = held_records(&root, &[("ppp", "")]);
    let ppp = root.join(fake::runs::history::file_name("ppp"));
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let mut state = ReaderState::new(scratch.join("projects"));
    state.add_root(
        fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        chat_face(),
        true,
    );
    let announced = |rx: &mut FrameRx| {
        let mut sids = Vec::new();
        while let Ok(f) = rx.try_recv() {
            if let Frame::SessionAdded(s) = f {
                sids.push(s.sid.clone());
            }
        }
        sids
    };
    settle_all_writers(&mut state, &mut sink, None);
    assert!(announced(&mut rx).is_empty(), "开头那一行没到 ⇒ 此刻不宣告");
    std::io::Write::write_all(&mut held[0], PARENT_AND_CHILD[0].1.as_bytes()).unwrap();
    record_moved(&ppp, &mut state, &mut sink);
    assert_eq!(
        announced(&mut rx),
        vec!["ppp".to_string()],
        "开头那一行到了 ⇒ 当场宣告"
    );
    drop(held);
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 说不出是哪一家的一行（`None`）⇒ 不按哪一家读：整行照解（与不问哪一家的 [`crate::agents::Line::new`] 同一份）；
/// 交了那一家的记录面 ⇒ 照它读（替身家不读簿记行，只留链事实那几格、话不留）。两边真有分别，`None` 那一边才证得出没按某家解。
#[test]
fn a_line_whose_family_is_not_told_is_read_whole_not_as_some_family() {
    let face = crate::agents::fake::full_row(|| None)
        .records
        .expect("记录面");
    let raw = r#"{"role":"note","node":"n0","when":"t","words":"簿记"}"#;
    let words = |l: &crate::agents::Line<'_>| l.value().and_then(|v| v.get("words")).cloned();
    let untold = crate::agents::Line::whole(None, raw, 0);
    assert_eq!(
        untold.value(),
        crate::agents::Line::new(raw, 0).value(),
        "说不出那一家 ⇒ 不问哪一家，整行照解"
    );
    assert_eq!(words(&untold), Some(serde_json::json!("簿记")));
    let told = crate::agents::Line::whole(Some(&face), raw, 0);
    assert_eq!(
        words(&told),
        None,
        "交了那一家 ⇒ 照它读：簿记行只留链事实那几格"
    );
    assert_eq!(
        told.value().and_then(|v| v.get("node")).cloned(),
        Some(serde_json::json!("n0"))
    );
}

/// 替身家的解析面再加一类：人说的那一行（`"role":"human"`）出一条标题记录（人起的，不改名），好让「是不是分叉来的」那一问被问到。
fn fake_parse_with_said(
    line: &crate::agents::Line<'_>,
) -> Result<Option<crate::agents::Translated>, String> {
    use crate::agents::record::{Body, TitleBy};
    let Some(v) = line.value() else {
        return Ok(None);
    };
    if v.get("role").and_then(serde_json::Value::as_str) != Some("human") {
        return Ok(None);
    }
    let id = v
        .get("node")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("n");
    Ok(Some(crate::agents::Translated {
        record: Some(crate::agents::record::BackRecord {
            rec: crate::agents::record::record(
                crate::agents::fake::AGENT_KIND.into(),
                id.to_string(),
                None,
                Body::Title {
                    text: "x".into(),
                    by: TitleBy::User,
                },
            ),
            retry: None,
        }),
        cwd: None,
        quota_said: None,
        unsent: Default::default(),
    }))
}

/// ★ 实时那一路，记录根在 watcher 手里、却不在根表上（替身家：照路径认不出是哪一家的）⇒ 家照手里那一根，与面同一个来源：
/// 簿记行照那一家只留几格（不整行建树）· 头一句照那一家问是不是分叉来的；行帧照发、链事实照那一根的记录面记。
#[test]
fn a_live_line_takes_its_family_from_the_root_in_hand() {
    let (tx, mut rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    let mut sink = FrameSink::new(tx);
    let scratch = test_home::scratch("live-family-of-root");
    let root = scratch.join("convos");
    let mut state = ReaderState::new(PathBuf::from("/p"));
    let mut face = crate::agents::fake::full_row(|| None)
        .records
        .expect("记录面");
    face.parse = fake_parse_with_said;
    state.add_root(
        crate::agents::fake::AGENT_KIND,
        root.clone(),
        root.clone(),
        face,
        false,
    );
    let path = root.join("p1").join("sess-s7.ndjson");
    assert_eq!(
        crate::agents::record_kind_of(&path),
        None,
        "夹具要的是根表上认不出"
    );
    state.sessions.insert(
        scratch.join("7.json"),
        SessionEntry {
            pid: 7,
            sid: "s7".into(),
            status: None,
            activity: None,
            since: None,
            facts: Default::default(),
            path: Some(path.to_string_lossy().into_owned()),
            beat: std::time::SystemTime::now(),
            frozen: false,
            attachable: None,
            held: Held::Writer,
        },
    );
    let mut send = |state: &mut ReaderState, seq: u64, raw: &str| {
        let line = ReadLine {
            seq,
            raw: raw.to_string(),
            byte_offset: 0,
            start: 0,
        };
        send_line("s7", &path.to_string_lossy(), line, state, &mut sink, false);
    };
    let trees = || crate::agents::TREE_BUILDS.with(std::cell::Cell::get);
    let before = trees();
    send(
        &mut state,
        0,
        r#"{"role":"note","node":"n0","when":"t","words":"簿记"}"#,
    );
    assert_eq!(trees(), before, "簿记行照那一根的家只留几格，不整行建树");
    send(
        &mut state,
        1,
        r#"{"role":"human","node":"n1","up":"n0","when":"t","words":"hi","from":"src"}"#,
    );
    let forked = state
        .sessions
        .values()
        .find(|e| e.sid == "s7")
        .is_some_and(|e| e.facts.forked);
    assert!(forked, "头一句照那一根的家问到：分叉来的");
    let mut records = Vec::new();
    while let Ok(f) = rx.try_recv() {
        if let Frame::Line(crate::wire::Line { record, .. }) = f {
            records.push(record.map(|r| r.rec.id));
        }
    }
    assert_eq!(records, vec![None, Some("n1".to_string())], "行帧照发");
    assert_eq!(state.branches.len(), 1, "链事实照它所在那一根的记录面记下");
    std::fs::remove_dir_all(&scratch).ok();
}

/// ★ 账号库目录只问「家说不出」那唯一一判（[`crate::platform::paths::under_home`]）：家缺 · 家是空串 ⇒ 不盯（`None`），
/// 不落到相对路径（那是起后端那一刻的当前目录底下）；说得出 ⇒ 家底下那一处。
#[test]
fn the_accounts_dir_is_not_a_relative_path_when_home_is_unknown() {
    assert_eq!(accts_dir_here(None), None, "家缺 ⇒ 不盯");
    assert_eq!(accts_dir_here(Some(Path::new(""))), None, "家是空串 ⇒ 不盯");
    let home = test_home::scratch("accts-dir-here");
    assert_eq!(
        accts_dir_here(Some(&home)),
        Some(crate::platform::paths::home_join(
            &home,
            relay_route_core::ACCOUNTS_DIR_REL
        ))
    );
    std::fs::remove_dir_all(&home).ok();
}

/// ★ 配置文件同问那唯一一判：家缺 · 家是空串 ⇒ 不盯，不落到相对路径；说得出 ⇒ 家底下那一份。
#[test]
fn the_profiles_file_is_not_a_relative_path_when_home_is_unknown() {
    assert_eq!(profiles_file_here(None), None, "家缺 ⇒ 不盯");
    assert_eq!(
        profiles_file_here(Some(Path::new(""))),
        None,
        "家是空串 ⇒ 不盯"
    );
    let home = test_home::scratch("profiles-file-here");
    assert_eq!(
        profiles_file_here(Some(&home)),
        Some(crate::platform::paths::home_join(
            &home,
            relay_route_core::PROFILES_REL
        ))
    );
    std::fs::remove_dir_all(&home).ok();
}

/// ★ 记录里人说的一句（人打的字 · 斜杠命令）连它的时刻交给会话输入队去认已送进的那一条；不是人说的 · 解不出时刻 ⇒ 不交。
#[test]
fn a_human_line_with_a_time_is_handed_to_the_queue_to_recognize() {
    use crate::agents::record::{Body, Draw, Record};
    let rec = |speaker: crate::agents::Speaker, text: &str, at: Option<&str>| Record {
        agent: "claude".into(),
        id: "u1".into(),
        at: at.map(str::to_string),
        time_text: None,
        at_ms: None,
        draw: Draw::Card,
        human: matches!(
            speaker,
            crate::agents::Speaker::Human | crate::agents::Speaker::SlashCommand { .. }
        ),
        body: Body::Said {
            who: crate::agents::UserText {
                speaker,
                text: text.into(),
                parts: Vec::new(),
            },
            blocks: vec![],
            results: Default::default(),
            cwd: None,
            attachments: Vec::new(),
        },
    };
    let at = "2026-11-25T08:00:00.123Z";
    let ms = crate::common::time::parse_iso8601_ms(at).unwrap();
    assert_eq!(
        human_said(&rec(crate::agents::Speaker::Human, "  修一下 ", Some(at))),
        Some(("  修一下 ".to_string(), ms))
    );
    assert_eq!(
        human_said(&rec(
            crate::agents::Speaker::SlashCommand {
                name: "/compact".into(),
                args: "留要点".into()
            },
            "",
            Some(at)
        )),
        Some(("/compact 留要点".to_string(), ms))
    );
    assert_eq!(
        human_said(&rec(crate::agents::Speaker::Human, "x", None)),
        None,
        "没有时刻不交"
    );
    assert_eq!(
        human_said(&rec(crate::agents::Speaker::ToolResult, "x", Some(at))),
        None,
        "不是人说的不交"
    );
}
