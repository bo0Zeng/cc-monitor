//! 「开着即活」那一路（没有 pidfile 的那一家：有进程开着它的记录写 ⇒ 活）：宣告 · 行 · 一轮结束 · 摘除（写完关闭 / 进程退出）·
//! resume 重开 · 起步扫到已在写的。写者是 `sh` 造的假进程（`exec 3>>记录`，追加写开着；读 stdin 一行就关掉那个 fd）；
//! 记录是造的中性样本（Codex rollout 的形状：`session_meta` · 一条用户话 · `task_complete`），不是真会话。

use super::*;
use crate::wire::SessionFaceExt as _;
use std::io::Write;
use std::process::{Child, Command, Stdio};

const SID: &str = "0000cafe-0000-4000-8000-0000000000c1";

fn record_lines(sid: &str, turn: &str) -> String {
    format!(
        concat!(
            "{{\"timestamp\":\"2026-10-10T00:00:00.000Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{sid}\",\"cwd\":\"/work/demo\"}}}}\n",
            "{{\"timestamp\":\"2026-10-10T00:00:01.000Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"hello\"}}]}}}}\n",
            "{{\"timestamp\":\"2026-10-10T00:00:02.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_complete\",\"turn_id\":\"{turn}\"}}}}\n",
        ),
        sid = sid,
        turn = turn
    )
}

struct Rig {
    dir: PathBuf,
    record: PathBuf,
    state: ReaderState,
    sink: FrameSink,
    rx: FrameRx,
}

/// 记录树那一家的根（空）＋ Codex 那一家的根（判活认写者），一份造好的 rollout。
fn rig(tag: &str) -> Rig {
    rig_as(tag, SID)
}

/// [`rig`]，那份 rollout 是会话 `sid` 的（要往进程级的账上记东西的判据用自己的 sid，不撞别的判据）。
fn rig_as(tag: &str, sid: &str) -> Rig {
    let dir = std::env::temp_dir().join(format!("ccm-wr-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sessions = dir.join("codex").join("sessions");
    let day = sessions.join("2026").join("10").join("10");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::create_dir_all(dir.join("projects")).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let record = dir
        .join("codex/sessions/2026/10/10")
        .join(format!("rollout-2026-10-10T00-00-00-{sid}.jsonl"));
    std::fs::write(&record, record_lines(sid, "t1")).unwrap();
    let mut state = ReaderState::new(dir.join("projects"));
    // 金样里带打标回的容器：写者的环境里没有 tmux 那两格 ⇒ 控制面打标那一手答「不在 tmux 里」，这里用它的替身。
    state.tag = super::tests::no_terminal_host;
    let kind = crate::agents::codex::AGENT_KIND;
    let codex_home = dir.join("codex");
    state.follow_accounts(crate::agents::REGISTRY, &|a| {
        if a.kind == kind {
            vec![crate::agents::AccountHome {
                account: Some("w".into()),
                home: codex_home.clone(),
            }]
        } else {
            Vec::new()
        }
    });
    let (tx, rx) = frame_channel(CHANNEL_MAX_BYTES.as_len());
    Rig {
        dir,
        record,
        state,
        sink: FrameSink::new(tx),
        rx,
    }
}

/// 开着 `file` 追加写的假进程；读到第一行 ⇒ 关掉那个 fd；读到第二行 ⇒ 退出。
/// 写者的环境在这里显式给：宣告上的容器那一格读的是写者进程的环境（`TMUX_PANE` 等），照继承就随跑测试那个 shell 变 ——
/// 在 tmux 里直接 `cargo test`，金样上的 `container` 就对不上。清空后只放一个 `PATH`：整份空着的环境读回 0 字节，
/// 观测侧照实判「取不到」、不报容器（`platform::proc::proc_env_var`），那就不是「不在 tmux 里」了。
fn writer(file: &Path) -> Child {
    let mut c = Command::new("/bin/sh")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .arg("-c")
        .arg("exec 3>>\"$1\"; echo up; read _; exec 3>&-; echo closed; read _")
        .arg("sh")
        .arg(file)
        // 容器那一格按写者的环境判：跑测试的终端在不在 tmux 里不许改金样（CI 不在、开发机常在）⇒ 写者的环境里恒没有 tmux 那两格。
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    said(&mut c, "up");
    c
}

fn said(c: &mut Child, want: &str) {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), want);
}

fn close_fd(c: &mut Child) {
    c.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
    said(c, "closed");
}

fn gone(mut c: Child) {
    let _ = c.kill();
    let _ = c.wait();
}

fn drain(rx: &mut FrameRx) -> Vec<Frame> {
    let mut v = Vec::new();
    while let Ok(f) = rx.try_recv() {
        v.push(f);
    }
    v
}

/// 帧的简写：`added:<kind>` · `line:<seq>` · `left:<一生>`；别的帧不记。
fn brief(frames: &[Frame]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionAdded(crate::wire::SessionAdded {
                sid, agent_kind, ..
            }) => {
                assert_eq!(sid, SID);
                Some(format!("added:{agent_kind}"))
            }
            Frame::Line(crate::wire::Line { seq, .. }) => Some(format!("line:{seq}")),
            Frame::SessionLeft(crate::wire::SessionLeft { face, .. }) => {
                Some(format!("left:{:?}", face.life))
            }
            _ => None,
        })
        .collect()
}

fn opened(p: &Path) -> crate::platform::writers::OpenBatch {
    crate::platform::writers::OpenBatch {
        opened: vec![p.to_path_buf()],
        ..Default::default()
    }
}

fn closed(p: &Path) -> crate::platform::writers::OpenBatch {
    crate::platform::writers::OpenBatch {
        closed: vec![p.to_path_buf()],
        ..Default::default()
    }
}

/// 有进程开着它写 ⇒ 宣告（帧上说是哪一家；判活与 pidfile 那一路同一档，不标 heuristic）；已有的行不重放（宣告带行数 L，
/// `[0, L)` 客户端按骨架补，与 pidfile 那一路同一条）；之后追加的行由文件事件那一路照常上流。
#[test]
fn a_record_being_written_is_announced_with_its_line_count_and_then_streams() {
    let mut r = rig("announce");
    let w = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let frames = drain(&mut r.rx);
    assert_eq!(brief(&frames), vec!["added:codex"]);
    let Some(Frame::SessionAdded(crate::wire::SessionAdded {
        path,
        project_dir,
        cwd,
        ..
    })) = frames.first()
    else {
        unreachable!()
    };
    let lines = frames.iter().find_map(|f| match f {
        Frame::SessionPrimed(crate::wire::SessionPrimed { lines, .. }) => Some(*lines),
        _ => None,
    });
    assert_eq!(lines, Some(Some(3)), "读完那一帧带已有的完整行数");
    assert_eq!(path.as_deref(), Some(r.record.to_str().unwrap()));
    assert_eq!(
        project_dir.as_deref(),
        Some("/work/demo"),
        "项目目录问那一家（session_meta.cwd）"
    );
    assert_eq!(
        cwd.as_deref(),
        Some("/work/demo"),
        "起会话的目录（客户端认「我刚起的那条」）"
    );
    // 第二轮：记录长了一截 ⇒ 读新行（与记录树那一家同一条读法）。
    let more = "{\"timestamp\":\"2026-10-10T00:00:03.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"t2\"}}\n";
    std::fs::OpenOptions::new()
        .append(true)
        .open(&r.record)
        .unwrap()
        .write_all(more.as_bytes())
        .unwrap();
    process_jsonl(&r.record, &mut r.state, &mut r.sink);
    assert_eq!(brief(&drain(&mut r.rx)), vec!["line:3"]);
    // 已在跟的那一份又被打开（我们自己读它、别人读它）⇒ 什么都不出。
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    assert!(drain(&mut r.rx).is_empty());
    gone(w);
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 只读开着它的（读的人）不算写者 ⇒ 不宣告。
#[test]
fn a_reader_holding_the_record_announces_nothing() {
    let mut r = rig("reader");
    let mut c = Command::new("sh")
        .arg("-c")
        .arg("exec 3<\"$1\"; echo up; read _")
        .arg("sh")
        .arg(&r.record)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    said(&mut c, "up");
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    assert!(brief(&drain(&mut r.rx)).is_empty());
    gone(c);
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 写者把记录关了（进程还在：常驻的那种）⇒ 复核没人开着写 ⇒ 摘。之后又有进程打开它接着写（resume）⇒ 再宣告。
#[test]
fn a_closed_record_retires_the_session_and_a_reopen_brings_it_back() {
    let mut r = rig("close");
    let mut w = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let _ = drain(&mut r.rx);
    close_fd(&mut w);
    on_writers(closed(&r.record), &mut r.state, &mut r.sink);
    assert_eq!(brief(&drain(&mut r.rx)), vec!["left:Ended { by: None }"]);
    assert!(r.state.active_sids.is_empty());
    // resume：另一个进程打开同一份接着写。
    let w2 = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let again = brief(&drain(&mut r.rx));
    assert_eq!(again.first().map(String::as_str), Some("added:codex"));
    gone(w);
    gone(w2);
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 写完关闭了、可还有别的进程开着它写 ⇒ 不摘。
#[test]
fn a_close_while_another_writer_holds_it_keeps_the_session() {
    let mut r = rig("twowriters");
    let mut w1 = writer(&r.record);
    let w2 = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let _ = drain(&mut r.rx);
    close_fd(&mut w1);
    on_writers(closed(&r.record), &mut r.state, &mut r.sink);
    assert!(brief(&drain(&mut r.rx)).is_empty(), "还有人在写");
    assert!(r.state.active_sids.contains(SID));
    gone(w1);
    gone(w2);
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 写的那个进程退了 ⇒ pidfd 醒、报的是这份记录（与 pidfile 那一路同一个 `PidDied`，主循环同一臂摘）。
#[test]
fn a_writer_exit_wakes_the_pidfd_for_its_record() {
    let mut r = rig("exit");
    let (tx, rx) = std::sync::mpsc::channel();
    r.state.events_tx = Some(tx);
    let w = writer(&r.record);
    let pid = w.id();
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let _ = drain(&mut r.rx);
    gone(w);
    match rx.recv_timeout(guard_core::wall::CEILING) {
        Ok(WatchEvent::PidDied { key, pid: p }) => {
            assert_eq!(key, path_key(&r.record));
            assert_eq!(p, pid);
        }
        _ => panic!("写者退了却没醒"),
    }
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 起步那一趟（与「重新对齐」同一个对表）：后端起来之前就在写的那条也宣告；写者走了之后再对一次表 ⇒ 摘。
#[test]
fn the_startup_scan_finds_a_session_already_being_written() {
    let mut r = rig("startup");
    let w = writer(&r.record);
    let pidfiles = r.dir.join("sessions");
    initial_session_scan(&pidfiles, &mut r.state, &mut r.sink);
    let b = brief(&drain(&mut r.rx));
    assert_eq!(b.first().map(String::as_str), Some("added:codex"));
    gone(w);
    let got = resync_sessions(
        std::slice::from_ref(&pidfiles),
        &mut r.state,
        &mut r.sink,
        None,
    );
    assert_eq!(got.removed, 1);
    assert_eq!(brief(&drain(&mut r.rx)), vec!["left:Ended { by: None }"]);
    std::fs::remove_dir_all(&r.dir).ok();
}

/// 造好的 Codex 样本（宣告 · 之后两轮各：一轮开始 ＋ 一句话 ＋ 一轮结束；此刻在干什么跟着翻）真走一遍 watcher，线上那几行就是这份金样
/// （路径里的临时目录换成 `/r`，宣告上写者的 pid 换成 0）。壳（`event_replay_tests`）与界面（`tabs-stream-watch.vitest.ts`）读同一份。
/// 重打是显式动作：`REGOLD_CODEX_STREAM=1` 跑本条写盘；不设就只比。钟面（`timeText`）在推出去那一下才按看的那一台写（`Frame::stamp`），这里拿到的帧没有它。
pub(crate) const CODEX_STREAM_GOLDEN: &str = "tests/__fixtures__/codex-session-stream.golden.jsonl";

#[test]
fn the_codex_sample_walks_into_the_golden_frames() {
    let mut r = rig("golden");
    let w = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let round = |text: &str, turn: &str| {
        format!(
            concat!(
                "{{\"timestamp\":\"2026-10-10T00:00:03.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_started\",\"turn_id\":\"{turn}\"}}}}\n",
                "{{\"timestamp\":\"2026-10-10T00:00:03.000Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"{text}\"}}]}}}}\n",
                "{{\"timestamp\":\"2026-10-10T00:00:04.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_complete\",\"turn_id\":\"{turn}\"}}}}\n",
            ),
            text = text,
            turn = turn
        )
    };
    for (text, turn) in [("again", "t2"), ("more", "t3")] {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&r.record)
            .unwrap()
            .write_all(round(text, turn).as_bytes())
            .unwrap();
        process_jsonl(&r.record, &mut r.state, &mut r.sink);
    }
    let root = r.dir.to_string_lossy().into_owned();
    let pid = format!("\"pid\":{}", w.id());
    // 金样记的是观测面交出的帧（出口写钟面之前那一份）：照它自己的字节写。
    let produced: String = drain(&mut r.rx)
        .iter()
        .map(|f| {
            serde_json::to_string(f)
                .map(|l| l + "\n")
                .unwrap()
                .replace(&root, "/r")
                .replace(&pid, "\"pid\":0")
        })
        .collect();
    gone(w);
    std::fs::remove_dir_all(&r.dir).ok();
    let path = guard_core::addr::repo_root().join(CODEX_STREAM_GOLDEN);
    if std::env::var_os("REGOLD_CODEX_STREAM").is_some() {
        std::fs::write(&path, &produced).expect("写金样");
    }
    let on_disk =
        std::fs::read_to_string(&path).expect("读金样（没有就 REGOLD_CODEX_STREAM=1 打一份）");
    assert_eq!(
        on_disk, produced,
        "Codex 样本的帧变了：形状是有意改的 ⇒ REGOLD_CODEX_STREAM=1 重打，连同壳与界面那两条一起对"
    );
}

/// 帧上那一态（`activity`；没上线 ⇒ `None`）：`session_added` · `session_status` 才有，别的帧不记。
fn activities(frames: &[Frame]) -> Vec<Option<String>> {
    frames
        .iter()
        .filter(|f| matches!(f, Frame::SessionAdded(_) | Frame::SessionStatus(_)))
        .map(|f| {
            let v: serde_json::Value = serde_json::to_value(f).unwrap();
            v["face"]["life"]
                .get("activity")
                .and_then(|a| a.as_str())
                .map(str::to_string)
        })
        .collect()
}

/// 这一家没有进程状态文件（照它声明的判活方式）：预读交回之前，宣告那一帧与这期间推出去的每一帧都说「读记录中」，
/// 哪怕钩子事件先到、那一判已说得出一态（真机上 Codex 的钩子往往比宣告先到）。预读在池子里、还没交回。
#[test]
fn before_the_prime_returns_a_codex_session_reads_even_if_a_hook_event_came_first() {
    const SID2: &str = "0000cafe-0000-4000-8000-0000000000c2";
    let mut r = rig_as("reading-heard", SID2);
    let (ev_tx, _ev_rx) = std::sync::mpsc::channel::<WatchEvent>();
    r.state.pool = Some(PrimePool::start(ev_tx));
    crate::history::live_table::hear(SID2, crate::agents::AgentEvent::TurnEnded);
    let w = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    send_face(&r.state, &mut r.sink, SID2, false);
    let frames = drain(&mut r.rx);
    gone(w);
    std::fs::remove_dir_all(&r.dir).ok();
    let reading = crate::wire::SessionFace::of(crate::wire::Life::Reading { host: None }).name;
    let faces: Vec<_> = frames
        .iter()
        .filter_map(|f| match f {
            Frame::SessionAdded(crate::wire::SessionAdded { face, .. })
            | Frame::SessionStatus(crate::wire::SessionStatus { face, .. }) => {
                Some(face.name.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(faces.len(), 2, "宣告一帧 ＋ 推一帧：{frames:?}");
    assert!(
        faces.iter().all(|n| *n == reading),
        "预读交回之前都说读记录中：{faces:?}"
    );
}

/// 这一家没有进程状态文件：此刻在干什么由适配层照记录里的事件翻（一轮开始 ⇒ 在跑；一轮完了 ⇒ 闲着）。
/// 宣告不等记录（read8a）⇒ 宣告那一帧照实说「读记录中」；读完记录、最后一件已是「一轮完了」⇒ 紧跟一帧说闲着；下一句进来（一轮开始）⇒ 在跑；这一轮完了 ⇒ 又闲着。
#[test]
fn a_codex_round_ending_turns_the_session_idle_and_the_next_round_turns_it_working() {
    let mut r = rig("activity");
    let w = writer(&r.record);
    on_writers(opened(&r.record), &mut r.state, &mut r.sink);
    let first = drain(&mut r.rx);
    assert_eq!(
        activities(&first),
        vec![None, Some("idle".to_string())],
        "宣告不等记录（这一家没有进程状态文件 ⇒ 宣告时判不出）；读完记录停在 task_complete ⇒ 接着一帧说闲着"
    );
    // 判不出就照实说：宣告那一帧写的是「读记录中」，不先说一句读完才知道真假的（如「运行中」）。
    let Some(Frame::SessionAdded(crate::wire::SessionAdded { face, .. })) = first.first() else {
        unreachable!()
    };
    assert_eq!(
        face.name,
        crate::wire::SessionFace::of(crate::wire::Life::Reading { host: None }).name,
        "宣告那一帧说的不是「读记录中」"
    );
    let append = |r: &Rig, s: &str| {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&r.record)
            .unwrap()
            .write_all(s.as_bytes())
            .unwrap();
    };
    append(
        &r,
        concat!(
            "{\"timestamp\":\"2026-10-10T00:00:03.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"t2\"}}\n",
            "{\"timestamp\":\"2026-10-10T00:00:03.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"again\"}]}}\n",
        ),
    );
    process_jsonl(&r.record, &mut r.state, &mut r.sink);
    let got = activities(&drain(&mut r.rx));
    assert_eq!(
        got.last(),
        Some(&Some("working".to_string())),
        "下一句进来 ⇒ 在跑：{got:?}"
    );
    append(
        &r,
        "{\"timestamp\":\"2026-10-10T00:00:04.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"t2\"}}\n",
    );
    process_jsonl(&r.record, &mut r.state, &mut r.sink);
    assert_eq!(
        activities(&drain(&mut r.rx)),
        vec![Some("idle".to_string())],
        "一轮完了 ⇒ 闲着（只发一帧）"
    );
    // 中止的那一轮也回到等输入。
    append(
        &r,
        concat!(
            "{\"timestamp\":\"2026-10-10T00:00:05.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"t3\"}}\n",
            "{\"timestamp\":\"2026-10-10T00:00:06.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"turn_aborted\",\"turn_id\":\"t3\"}}\n",
        ),
    );
    process_jsonl(&r.record, &mut r.state, &mut r.sink);
    assert_eq!(
        activities(&drain(&mut r.rx)).last(),
        Some(&Some("idle".to_string())),
        "中止 ⇒ 闲着"
    );
    gone(w);
    std::fs::remove_dir_all(&r.dir).ok();
}
