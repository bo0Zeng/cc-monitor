//! 要求：子 agent 的流归各自的运行，通用层只认「运行」、不认任何一家的形状 —— 要求「如果是其他agent呢, 比如codex / 思考怎么解耦, 不要硬适配claude code」；
//! 收场以派出那一方为准、跑完的不许显示成在跑 —— 要求「全是agent的 / 我们不是有agent部分吗, 为什么全部放主界面」。
//!
//! 两族判据：
//! 1. **扫描**：通用层（`src/backend/observe/` · `src/backend/stream/` · `src/frontend/ui/`）零出现 Claude Code 子运行形状的那几个字面量；
//!    正控：同一把扫描在适配层（`src/backend/agents/`）里把它们一个不少地找到（两向集合相等）。
//! 2. **同一批通用判据，两套形状各跑一遍**：假适配层（`agents/fake/runs.rs`，每一格都故意不同形）与 Claude Code 的真形状
//!    （合成夹具，只采结构）。一个会话 ＋ 两个子运行 ＋ 三段流：子运行的流各归各的运行、主活卡上没有子运行的东西；
//!    主运行那段两条路各钉一家 —— 声明了自报运行的头的家（Claude Code）子运行在跑时主活卡也当场出；没声明的家（假适配层）
//!    先挂起、记录对上之后才放出，没自报的子运行段按它的记录归位；子运行写出终局 ⇒ 运行表里它变完成；都收场之后主运行的流直接上。
//! 3. **收场判定，两套形状各跑一遍**（各家的收场写法走它自己的那几格）：前台跑完 · 后台完成通知 · 后台失败 · 被叫停 ·
//!    被额度打断（无通知、子记录停写超过 `STALE_AFTER`）· 真在跑；前五个一个都不许是在跑，阈值两侧各钉一格。
//!    接上会话的两条路（实时逐行 · 只读尾巴时补读已有的那一截）读出同一张表；会话退休 ⇒ 还算在跑的变状态不明。

use crate::agents::{RunEnd, RunFaces, StreamEv, StreamFamily};
use crate::observe::run_route::{Routed, RunRouter};
use crate::observe::runs::{next_event, RunBook, RunTrack, RUNS_KEEP, STALE_AFTER};
use crate::relay::{TapBody, TapEvent};
use crate::wire::FrameExit as _;
use crate::wire::{Frame, RunState};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Claude Code 子运行形状的那几个字面量（它们只许住适配层）。
const NEEDLES: &[&str] = &[
    "subagents",
    "isSidechain",
    "agentId",
    "subagent_type",
    "message_start",
    "content_block",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 一棵树里每个针出现在哪几份文件（原文照扫，注释也算 —— 「零出现」就是零出现）。
fn hits(root: &Path, exts: &[&str]) -> Vec<(String, String)> {
    let files = guard_core::scan_tree_excluding(root, exts, &[]);
    assert!(
        !files.is_empty(),
        "{} 下一份文件都没扫到 —— 扫描空转",
        root.display()
    );
    let mut out = Vec::new();
    for (p, text) in files {
        for n in NEEDLES {
            if text.contains(n) {
                out.push((n.to_string(), p.display().to_string()));
            }
        }
    }
    out
}

#[test]
fn the_general_layers_never_name_a_single_agents_run_shape() {
    let r = repo();
    let mut found = Vec::new();
    for (dir, exts) in [
        ("src/backend/observe", &["rs"][..]),
        ("src/backend/stream", &["rs"][..]),
        ("src/frontend/ui", &["ts", "css", "html", "json"][..]),
    ] {
        found.extend(hits(&r.join(dir), exts));
    }
    assert!(
        found.is_empty(),
        "通用层里出现了某一家的子运行形状（它们只许住 src/backend/agents/<家>/）：\n{}",
        found
            .iter()
            .map(|(n, p)| format!("  {n}  ←  {p}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    // 正控：同一把扫描在适配层里把六个针全找到（扫描本身没瞎）。
    let in_adapters: std::collections::BTreeSet<String> =
        hits(&r.join("src/backend/agents"), &["rs"])
            .into_iter()
            .map(|(n, _)| n)
            .collect();
    let want: std::collections::BTreeSet<String> = NEEDLES.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        in_adapters, want,
        "正控：适配层里这几个针该一个不少（扫描瞎了，或适配层的形状搬走了）"
    );
}

// ── 两套形状 ────────────────────────────────────────────────────────────────────

/// 一家的子运行形状在判据里的样子：它的运行面 ＋ 上游协议面 ＋ 造夹具的几只手（只造结构，不含任何真会话正文）。
struct Shape {
    name: &'static str,
    faces: RunFaces,
    /// 上游协议面 ＋ 这一家声明没声明自报运行的头。
    stream: StreamFamily,
    parent_of: fn(&Path, &str) -> PathBuf,
    child_of: fn(&Path, &str) -> PathBuf,
    /// 主运行一次应答写出的那条记录。
    main_say: fn(&str) -> String,
    /// 父记录：派出一个子运行（工具调用 id, 标签）。
    spawn: fn(&str, &str) -> String,
    /// 父记录：那次调用的结果说出派出的是哪个（工具调用 id, 子运行）。
    spawned: fn(&str, &str) -> String,
    /// 子运行的一条记录：它调了一个工具（子运行, 对账键, 工具名）。
    child_tool: fn(&str, &str, &str) -> String,
    /// 子运行的终局记录（子运行, 对账键）。
    child_end: fn(&str, &str) -> String,
    /// 父记录：前台派出的那次跑完了，结果说出是哪个（工具调用 id, 子运行）。
    fg_done: fn(&str, &str) -> String,
    /// 父记录：派出那一方说某个子运行收场了（子运行, 怎么收场的）。
    notice: fn(&str, RunEnd) -> String,
    /// 一次应答的原始流事件（对账键, 工具名）：开始 ＋ 一块工具 ＋ 收尾。
    sse: fn(&str, Option<&str>) -> Vec<String>,
    /// 给一条记录写上它自己的时刻（基准时刻之后第几秒）。
    stamp: fn(&str, u64) -> String,
    /// 把一条父侧记录改成某个子运行自己写的（子运行派出孙运行那一形）。
    in_run: fn(&str, &str) -> String,
    /// 子运行的一条记录：交回了它上一次工具调用的结果（子运行）。
    child_answer: fn(&str) -> String,
    /// 子运行自己写出的失败终局（子运行, 对账键, 报错原话）。
    child_failed: fn(&str, &str, &str) -> String,
    /// 父记录：前台派出的那次以报错收场（工具调用 id, 子运行, 报错原话）。
    fg_failed: fn(&str, &str, &str) -> String,
    /// 派出那一刻落盘的那一份（子运行记录的路径, 父侧工具调用 id）：父侧结果回来之前，凭它把卡和运行对上。
    note: fn(&Path, &str),
}

/// 记录时刻的基准（2026-10-01T10:00:00Z，自 1970 起的秒）。
const BASE_S: u64 = 1_790_848_800;

/// 往一条 JSON 记录里加几格。
fn with(line: &str, extra: &[(&str, serde_json::Value)]) -> String {
    let mut v: serde_json::Value = serde_json::from_str(line).unwrap();
    for (k, x) in extra {
        v.as_object_mut()
            .unwrap()
            .insert((*k).to_string(), x.clone());
    }
    v.to_string()
}

fn claude_code() -> Shape {
    Shape {
        name: "claude-code",
        faces: RunFaces::of(&crate::agents::claudecode::RECORDS),
        stream: StreamFamily {
            face: crate::agents::sse_anthropic::FACE,
            run: Some(crate::agents::claudecode::runs::RUN_HEADER),
            side: Some(crate::agents::claudecode::runs::REQUEST_CLASS),
        },
        parent_of: |d, sid| d.join(format!("{sid}.jsonl")),
        child_of: |parent, run| {
            let stem = parent.file_stem().unwrap().to_string_lossy().into_owned();
            parent
                .with_file_name(stem)
                .join("subagents")
                .join(format!("agent-{run}.jsonl"))
        },
        main_say: |rid| {
            format!(
                r#"{{"type":"assistant","uuid":"u-{rid}","message":{{"id":"{rid}","role":"assistant","content":[{{"type":"text","text":"x"}}],"stop_reason":"end_turn"}}}}"#
            )
        },
        spawn: |tool, label| {
            format!(
                r#"{{"type":"assistant","uuid":"u-{tool}","message":{{"id":"m-{tool}","role":"assistant","content":[{{"type":"tool_use","id":"{tool}","name":"Agent","input":{{"description":"{label}","subagent_type":"k"}}}}]}}}}"#
            )
        },
        spawned: |tool, run| {
            format!(
                r#"{{"type":"user","uuid":"r-{tool}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{tool}","content":"x"}}]}},"toolUseResult":{{"status":"async_launched","agentId":"{run}"}}}}"#
            )
        },
        child_tool: |run, rid, name| {
            format!(
                r#"{{"type":"assistant","uuid":"c-{rid}","isSidechain":true,"agentId":"{run}","message":{{"id":"{rid}","role":"assistant","content":[{{"type":"tool_use","id":"x-{rid}","name":"{name}","input":{{}}}}],"stop_reason":"tool_use"}}}}"#
            )
        },
        child_end: |run, rid| {
            format!(
                r#"{{"type":"assistant","uuid":"c-{rid}","isSidechain":true,"agentId":"{run}","message":{{"id":"{rid}","role":"assistant","content":[{{"type":"text","text":"x"}}],"stop_reason":"end_turn"}}}}"#
            )
        },
        fg_done: |tool, run| {
            format!(
                r#"{{"type":"user","uuid":"r-{tool}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{tool}","content":"x"}}]}},"toolUseResult":{{"status":"completed","agentId":"{run}"}}}}"#
            )
        },
        notice: |run, how| {
            let status = match how {
                RunEnd::Done => "completed",
                RunEnd::Failed => "failed",
                RunEnd::Stopped => "killed",
            };
            format!(
                r#"{{"type":"queue-operation","operation":"enqueue","content":"<task-notification>\n<task-id>{run}</task-id>\n<status>{status}</status>\n<summary>x</summary>\n</task-notification>"}}"#
            )
        },
        sse: |rid, tool| {
            let mut v = vec![format!(
                r#"{{"type":"message_start","message":{{"id":"{rid}"}}}}"#
            )];
            if let Some(t) = tool {
                v.push(format!(r#"{{"type":"content_block_start","index":0,"content_block":{{"type":"tool_use","name":"{t}"}}}}"#));
            } else {
                v.push(
                    r#"{"type":"content_block_start","index":0,"content_block":{"type":"text"}}"#
                        .into(),
                );
                v.push(r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hi"}}"#.into());
            }
            v.push(r#"{"type":"message_stop"}"#.into());
            v
        },
        stamp: |line, secs| {
            let ts = format!("2026-10-01T10:{:02}:{:02}.000Z", secs / 60, secs % 60);
            with(line, &[("timestamp", ts.into())])
        },
        in_run: |line, run| {
            with(
                line,
                &[("isSidechain", true.into()), ("agentId", run.into())],
            )
        },
        child_answer: |run| {
            format!(
                r#"{{"type":"user","isSidechain":true,"agentId":"{run}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"x","content":"x"}}]}}}}"#
            )
        },
        child_failed: |run, rid, why| {
            format!(
                r#"{{"type":"assistant","isSidechain":true,"agentId":"{run}","isApiErrorMessage":true,"message":{{"id":"{rid}","role":"assistant","content":[{{"type":"text","text":"{why}"}}]}}}}"#
            )
        },
        fg_failed: |tool, run, why| {
            format!(
                r#"{{"type":"user","uuid":"r-{tool}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{tool}","is_error":true,"content":[{{"type":"text","text":"{why}"}}]}}]}},"toolUseResult":{{"status":"completed","agentId":"{run}"}}}}"#
            )
        },
        note: |child, tool| {
            let name = child.file_stem().unwrap().to_string_lossy().into_owned();
            std::fs::create_dir_all(child.parent().unwrap()).unwrap();
            std::fs::write(
                child.with_file_name(format!("{name}.meta.json")),
                format!(r#"{{"agentType":"k","description":"x","toolUseId":"{tool}","requestShape":"foreground"}}"#),
            )
            .unwrap();
        },
    }
}

fn fake() -> Shape {
    Shape {
        name: "fake",
        faces: crate::agents::fake::runs::FACES,
        stream: StreamFamily {
            face: crate::agents::fake::runs::STREAM,
            run: None,
            side: None,
        },
        parent_of: |d, sid| d.join(format!("sess-{sid}.ndjson")),
        child_of: |parent, run| {
            let stem = parent.file_stem().unwrap().to_string_lossy().into_owned();
            parent
                .with_file_name(format!("{stem}.lanes"))
                .join(format!("{run}.ndjson"))
        },
        main_say: |rid| format!(r#"{{"kind":"say","resp":"{rid}"}}"#),
        spawn: |tool, label| {
            format!(r#"{{"kind":"spawn","call":"{tool}","title":"{label}","role":"k"}}"#)
        },
        spawned: |tool, run| format!(r#"{{"kind":"spawned","call":"{tool}","lane":"{run}"}}"#),
        child_tool: |run, rid, name| {
            format!(r#"{{"kind":"act","lane":"{run}","resp":"{rid}","use":"{name}"}}"#)
        },
        child_end: |run, rid| {
            format!(r#"{{"kind":"say","lane":"{run}","resp":"{rid}","over":"ok"}}"#)
        },
        fg_done: |tool, run| {
            format!(r#"{{"kind":"spawned","call":"{tool}","lane":"{run}","fin":"ok"}}"#)
        },
        notice: |run, how| {
            let how = match how {
                RunEnd::Done => "ok",
                RunEnd::Failed => "bad",
                RunEnd::Stopped => "halted",
            };
            format!(r#"{{"kind":"settled","lane":"{run}","how":"{how}"}}"#)
        },
        sse: |rid, tool| {
            let mut v = vec![format!(r#"{{"ev":"open","rid":"{rid}"}}"#)];
            match tool {
                Some(t) => v.push(format!(
                    r#"{{"ev":"part","at":0,"is":"call","call":"{t}"}}"#
                )),
                None => {
                    v.push(r#"{"ev":"part","at":0,"is":"words"}"#.into());
                    v.push(r#"{"ev":"chunk","at":0,"txt":"hi"}"#.into());
                }
            }
            v.push(r#"{"ev":"shut"}"#.into());
            v
        },
        stamp: |line, secs| with(line, &[("clock", (BASE_S + secs).into())]),
        in_run: |line, run| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let by = matches!(v["kind"].as_str(), Some("spawned" | "settled"));
            if by {
                with(line, &[("by", run.into()), ("back", true.into())])
            } else if v["kind"].as_str() == Some("spawn") {
                with(line, &[("lane", run.into()), ("use", "dispatch".into())])
            } else {
                with(line, &[("lane", run.into())])
            }
        },
        child_answer: |run| format!(r#"{{"kind":"got","lane":"{run}","back":true}}"#),
        child_failed: |run, rid, why| {
            format!(r#"{{"kind":"say","lane":"{run}","resp":"{rid}","over":"bad","why":"{why}"}}"#)
        },
        fg_failed: |tool, run, why| {
            format!(
                r#"{{"kind":"spawned","call":"{tool}","lane":"{run}","fin":"bad","why":"{why}"}}"#
            )
        },
        note: |child, tool| {
            std::fs::create_dir_all(child.parent().unwrap()).unwrap();
            std::fs::write(child.with_extension("whence"), tool).unwrap();
        },
    }
}

// ── 同一批通用判据 ──────────────────────────────────────────────────────────────

const SID: &str = "s-1";

fn append(p: &Path, lines: &[String]) {
    use std::io::Write;
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .unwrap();
    for l in lines {
        writeln!(f, "{l}").unwrap();
    }
}

/// 一段流交给流归位（`owner`：请求自报运行的那个头与它的值，随 0 号那一件；`None` ＝ 请求没自报运行）：回放出来的帧。
fn feed(
    router: &mut RunRouter,
    resp: u64,
    owner: Option<(&'static str, &str)>,
    data: Vec<String>,
) -> Vec<Routed> {
    let n = data.len() as u64;
    let mut out = Vec::new();
    for (i, d) in data.into_iter().enumerate() {
        out.extend(router.on_tap(TapEvent {
            stream: SID.into(),
            heads: match owner {
                Some((h, v)) if i == 0 => vec![(h, v.to_string())],
                _ => Vec::new(),
            },
            resp,
            n: i as u64,
            body: TapBody::Data(d),
        }));
    }
    out.extend(router.on_tap(TapEvent {
        stream: SID.into(),
        heads: Vec::new(),
        resp,
        n,
        body: TapBody::End { broken: false },
    }));
    out
}

/// 帧的摘要：（第几段, 归哪个运行, 这一件是什么）。
fn said(frames: &[Routed]) -> Vec<(u64, Option<String>, String)> {
    frames
        .iter()
        .map(|f| {
            let Routed {
                resp, run, ev, end, ..
            } = f;
            (
                *resp,
                run.clone(),
                match (ev, end) {
                    (Some(StreamEv::Start { rid }), _) => format!("start {rid}"),
                    (Some(StreamEv::Block { tool: Some(t), .. }), _) => format!("tool {t}"),
                    (Some(StreamEv::Block { .. }), _) => "block".into(),
                    (Some(StreamEv::Text { s, .. }), _) => format!("text {s}"),
                    (Some(StreamEv::Stop { ok }), _) => format!("stop {ok}"),
                    (None, Some(e)) => format!("end {e:?}"),
                    (None, None) => "?".into(),
                },
            )
        })
        .collect()
}

fn states(book: &RunBook) -> Vec<(String, Option<String>, Option<String>, RunState)> {
    let mut v: Vec<_> = book
        .runs(SID)
        .into_iter()
        .map(|r| (r.run, r.label, r.tool, r.state))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn run_the_scenario(shape: &Shape) {
    let w = |s: &str| Some(s.to_string());
    let dir = test_home::scratch(shape.name);
    let parent = (shape.parent_of)(&dir, SID);
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let mut router = RunRouter::new(book.clone(), vec![shape.stream]);
    // 正控：两套形状正好各走一条路（Claude Code 声明了自报的头、假适配层没声明）。
    assert_eq!(
        shape.stream.run.is_some(),
        shape.name == "claude-code",
        "[{}] 自报头的声明与预期不符",
        shape.name
    );
    let main_line = |track: &RunTrack, line: String| {
        append(&parent, std::slice::from_ref(&line));
        track.main_record(SID, &crate::agents::Line::new(&line, 0));
    };

    // 主运行派出两个子运行（后台派出：结果当场说出是哪个）。
    for l in [
        (shape.spawn)("t1", "L1"),
        (shape.spawn)("t2", "L2"),
        (shape.spawned)("t1", "w1"),
        (shape.spawned)("t2", "w2"),
    ] {
        main_line(&track, l);
    }
    append(
        &(shape.child_of)(&parent, "w1"),
        &[(shape.child_tool)("w1", "r-w1a", "Bash")],
    );
    append(
        &(shape.child_of)(&parent, "w2"),
        &[(shape.child_tool)("w2", "r-w2a", "Grep")],
    );
    assert!(
        track.adopt(SID, &parent),
        "[{}] 会话宣告时它已有的子运行没被发现",
        shape.name
    );
    assert_eq!(
        states(&book),
        vec![
            ("w1".into(), w("L1"), w("t1"), RunState::Running),
            ("w2".into(), w("L2"), w("t2"), RunState::Running),
        ],
        "[{}] 运行表：两个子运行、标签与父侧工具调用对上、都在跑",
        shape.name
    );

    // 三段流：主运行（没自报）· 两个子运行（声明了自报的头 ⇒ 自报了是谁；没声明 ⇒ 请求说不出，挂起等记录对账）。
    let main = feed(&mut router, 0, None, (shape.sse)("r-main", None));
    let says = |run: &'static str| shape.stream.run.map(|h| (h, run));
    let s1 = feed(
        &mut router,
        1,
        says("w1"),
        (shape.sse)("r-w1b", Some("Bash")),
    );
    let s2 = feed(
        &mut router,
        2,
        says("w2"),
        (shape.sse)("r-w2b", Some("Grep")),
    );
    let on_main: Vec<String> = said(&[main.clone(), s1.clone(), s2.clone()].concat())
        .into_iter()
        .filter(|(_, run, _)| run.is_none())
        .map(|(_, _, what)| what)
        .collect();
    assert!(
        !on_main.iter().any(|w| w == "tool Bash" || w == "tool Grep"),
        "[{}] 主活卡上出现了子运行的「准备调用 Bash」：{on_main:?}",
        shape.name
    );
    let main_said = vec![
        (0, None, "start r-main".into()),
        (0, None, "block".into()),
        (0, None, "text hi".into()),
        (0, None, "stop true".into()),
        (0, None, "end Done".into()),
    ];
    if shape.stream.run.is_some() {
        assert_eq!(
            said(&main),
            main_said,
            "[{}] 声明了自报运行的头 ⇒ 没带头的就是主运行：子运行在跑时主活卡也当场出",
            shape.name
        );
    } else {
        assert!(
            main.is_empty(),
            "[{}] 没声明自报的头、有子运行在跑 ⇒ 主运行那段对账前不许上主活卡：{:?}",
            shape.name,
            said(&main)
        );
    }
    if shape.stream.run.is_some() {
        assert_eq!(
            said(&s1),
            vec![
                (1, w("w1"), "start r-w1b".into()),
                (1, w("w1"), "tool Bash".into()),
                (1, w("w1"), "stop true".into()),
                (1, w("w1"), "end Done".into()),
            ],
            "[{}] 子运行 w1 的流归 w1 那一行",
            shape.name
        );
        assert!(
            !s2.is_empty()
                && said(&s2)
                    .iter()
                    .all(|(r, run, _)| *r == 2 && *run == w("w2")),
            "[{}] 子运行 w2 的流归 w2 那一行：{:?}",
            shape.name,
            said(&s2)
        );
    } else {
        assert!(
            s1.is_empty() && s2.is_empty(),
            "[{}] 没声明自报的头 ⇒ 请求说不出是哪个子运行，对账前不许放出",
            shape.name
        );
    }

    // 主运行那一次的记录落盘：挂起的那段（只有没声明头的家才挂起）按它的归属放出，只有主运行自己的东西。
    main_line(&track, (shape.main_say)("r-main"));
    let released = router.on_learned();
    if shape.stream.run.is_some() {
        assert!(
            released.is_empty(),
            "[{}] 当场定了的那段不该再放一次",
            shape.name
        );
    } else {
        assert_eq!(
            said(&released),
            main_said,
            "[{}] 主活卡只有主运行那段（记录对上之后放出，归主运行）",
            shape.name
        );
    }

    let w1 = (shape.child_of)(&parent, "w1");
    if !shape.stream.run.is_some() {
        // 没声明头的家：没自报的子运行段挂起，等它自己的记录对上对账键 ⇒ 归它。
        let quiet = feed(&mut router, 3, None, (shape.sse)("r-w1c", Some("Read")));
        assert!(
            quiet.is_empty(),
            "[{}] 没自报的那段在对上之前不许放出",
            shape.name
        );
        append(&w1, &[(shape.child_tool)("w1", "r-w1c", "Read")]);
        assert!(
            track.on_path(&w1).is_some(),
            "[{}] 子运行记录的文件事件没被认出",
            shape.name
        );
        assert!(
            said(&router.on_learned())
                .iter()
                .all(|(r, run, _)| *r == 3 && *run == w("w1")),
            "[{}] 没自报的子运行段按它记录的对账键归到 w1",
            shape.name
        );
    }

    // 子运行写出终局 ⇒ 运行表里它变完成；两个都收场之后，主运行的流不再挂起。
    append(&w1, &[(shape.child_end)("w1", "r-w1d")]);
    assert_eq!(
        track.on_path(&w1),
        Some((SID.to_string(), true)),
        "[{}] 终局没让运行表变",
        shape.name
    );
    let w2 = (shape.child_of)(&parent, "w2");
    append(&w2, &[(shape.child_end)("w2", "r-w2d")]);
    track.on_path(&w2);
    assert_eq!(
        states(&book)
            .into_iter()
            .map(|(r, _, _, s)| (r, s))
            .collect::<Vec<_>>(),
        vec![("w1".into(), RunState::Done), ("w2".into(), RunState::Done)],
        "[{}] 子运行写出终局 ⇒ 那一行变完成",
        shape.name
    );
    let after = feed(&mut router, 4, None, (shape.sse)("r-main2", None));
    assert!(
        !after.is_empty() && said(&after).iter().all(|(_, run, _)| run.is_none()),
        "[{}] 没有在跑的子运行 ⇒ 主运行的流直接上（延迟不变）",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fake_adapter_with_a_different_shape_runs_the_same_general_criteria() {
    run_the_scenario(&fake());
}

#[test]
fn claude_codes_real_shape_runs_the_same_general_criteria() {
    run_the_scenario(&claude_code());
}

/// 不填那几格 ＝ 没有子运行 ＝ 全归主运行（Codex 今天就是这一形）：流不挂起，记录不进运行表。
#[test]
fn an_adapter_that_declares_no_runs_keeps_everything_on_the_main_run() {
    let book = Arc::new(RunBook::default());
    let track = RunTrack::new(RunFaces::NONE, book.clone());
    let rec = track.main_record(
        SID,
        &crate::agents::Line::new(r#"{"lane":"w1","resp":"r1"}"#, 0),
    );
    assert!(!rec.in_run && rec.rid.is_none() && !rec.changed);
    assert!(book.runs(SID).is_empty());
    let mut router = RunRouter::new(
        book,
        vec![StreamFamily {
            face: crate::agents::fake::runs::STREAM,
            run: None,
            side: None,
        }],
    );
    let f = feed(&mut router, 0, None, (fake().sse)("r1", None));
    assert!(!f.is_empty() && said(&f).iter().all(|(_, run, _)| run.is_none()));
}

// ── 收场判定 ────────────────────────────────────────────────────────────────────

/// 一个子运行的记录写一条不收尾的工具调用，写入时刻拨到 `ago` 之前（只有停写的那几个才拨）。
fn child_wrote(shape: &Shape, parent: &Path, run: &str, ago: Option<std::time::Duration>) {
    let p = (shape.child_of)(parent, run);
    append(&p, &[(shape.child_tool)(run, &format!("r-{run}"), "Bash")]);
    if let Some(ago) = ago {
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(std::time::SystemTime::now() - ago).unwrap();
    }
}

fn completion_scenario(shape: &Shape, via_prime: bool) -> Vec<(String, RunState)> {
    let dir = test_home::scratch(&format!("{}-end-{via_prime}", shape.name));
    let parent = (shape.parent_of)(&dir, SID);
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let minute = std::time::Duration::from_secs(60);
    // ① 前台跑完 · ②③④ 后台派出、之后收到完成 / 失败 / 叫停的通知 · ⑤ 后台派出、没有通知、子记录停写超过阈值 ·
    // ⑥ 真在跑 · ⑦ 停写差一点到阈值（阈值另一侧）。每个子运行最后一条记录都是一次不收尾的工具调用。
    let mut lines = Vec::new();
    for (i, run) in ["w1", "w2", "w3", "w4", "w5", "w6", "w7"]
        .iter()
        .enumerate()
    {
        let tool = format!("t{i}");
        lines.push((shape.spawn)(&tool, run));
        lines.push(if *run == "w1" {
            (shape.fg_done)(&tool, run)
        } else {
            (shape.spawned)(&tool, run)
        });
    }
    lines.push((shape.notice)("w2", RunEnd::Done));
    lines.push((shape.notice)("w3", RunEnd::Failed));
    lines.push((shape.notice)("w4", RunEnd::Stopped));
    // 同一种通知说一个不是子运行的后台任务 ⇒ 不立新行。
    lines.push((shape.notice)("not-a-run", RunEnd::Done));
    append(&parent, &lines);
    if via_prime {
        track.prime(SID, &std::fs::read(&parent).unwrap());
    } else {
        for l in &lines {
            track.main_record(SID, &crate::agents::Line::new(l, 0));
        }
    }
    // 收场的那几个：最后一条写在派出那一方说它收场之前（之后才写的新应答 ＝ 被续跑，另一族判据）。
    for run in ["w1", "w2", "w3", "w4"] {
        child_wrote(shape, &parent, run, Some(minute));
    }
    child_wrote(shape, &parent, "w6", None);
    child_wrote(shape, &parent, "w5", Some(STALE_AFTER + minute));
    child_wrote(shape, &parent, "w7", Some(STALE_AFTER - minute));
    track.adopt(SID, &parent);
    let runs = book.runs(SID);
    assert_eq!(
        runs.iter()
            .take(2)
            .map(|r| r.run.as_str())
            .collect::<Vec<_>>(),
        vec!["w5", "w7"],
        "[{}] 运行表按最近一次动静排，最早动过的在前",
        shape.name
    );
    // 会话退休（派出它们的那一方没了）⇒ 还算在跑的那两个变状态不明，已收场的不动。
    let Some(Frame::SessionRuns(crate::wire::SessionRuns { runs: last, .. })) =
        track.book.retire(SID)
    else {
        panic!(
            "[{}] 会话退休时有在跑的子运行，却没出最后那一帧",
            shape.name
        );
    };
    let mut after: Vec<_> = last
        .iter()
        .filter(|r| r.run == "w6" || r.run == "w7" || r.run == "w1")
        .map(|r| (r.run.clone(), r.state))
        .collect();
    after.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        after,
        vec![
            ("w1".to_string(), RunState::Done),
            ("w6".to_string(), RunState::Unknown),
            ("w7".to_string(), RunState::Unknown),
        ],
        "[{}] 会话退休：在跑的 ⇒ 状态不明，收场的不动",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
    let mut v: Vec<_> = runs.into_iter().map(|r| (r.run, r.state)).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn completion_criteria(shape: &Shape) {
    let want: Vec<(String, RunState)> = [
        ("w1", RunState::Done),
        ("w2", RunState::Done),
        ("w3", RunState::Failed),
        ("w4", RunState::Stopped),
        ("w5", RunState::Unknown),
        ("w6", RunState::Running),
        ("w7", RunState::Running),
    ]
    .into_iter()
    .map(|(r, s)| (r.to_string(), s))
    .collect();
    assert_eq!(
        completion_scenario(shape, false),
        want,
        "[{}] 实时逐行读父记录：收场看派出那一方，跑完的不许是在跑",
        shape.name
    );
    assert_eq!(
        completion_scenario(shape, true),
        want,
        "[{}] 只读尾巴时补读父记录已有的那一截：同一张表",
        shape.name
    );
}

#[test]
fn a_fake_adapter_ends_its_runs_by_what_the_dispatcher_says() {
    completion_criteria(&fake());
}

#[test]
fn claude_code_ends_its_runs_by_what_the_dispatcher_says() {
    completion_criteria(&claude_code());
}

// ── 前台派出、还在跑 ──────────────────────────────────────────────────────────────

/// 前台派出 f1（父侧结果要等它跑完才回）：派出那一刻落盘的那一份在、子记录在写 ⇒ 卡（父侧工具调用 id）已经对上运行、在跑；
/// 那一份比子记录晚落盘也一样（下一次读到子记录时对上）；结果回来 ⇒ 完成。冷接（adopt）与文件事件（on_path）两条路各一遍。
fn foreground_scenario(shape: &Shape, cold: bool) {
    let dir = test_home::scratch(&format!("{}-fg-{cold}", shape.name));
    let parent = (shape.parent_of)(&dir, SID);
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let spawn = [(shape.spawn)("t1", "L1"), (shape.spawn)("t2", "L2")];
    append(&parent, &spawn);
    for l in &spawn {
        track.main_record(SID, &crate::agents::Line::new(l, 0));
    }
    let c1 = (shape.child_of)(&parent, "f1");
    let c2 = (shape.child_of)(&parent, "f2");
    (shape.note)(&c1, "t1");
    child_wrote(shape, &parent, "f1", None);
    // f2：子记录先写、那一份后落。
    child_wrote(shape, &parent, "f2", None);
    if cold {
        track.adopt(SID, &parent);
    } else {
        append(&parent, &[(shape.main_say)("m0")]);
        track.adopt(SID, &parent);
        track.on_path(&c1);
        track.on_path(&c2);
    }
    let card = |book: &RunBook, run: &str| {
        let r = info_of(book, run);
        (r.tool, r.label, r.state)
    };
    let w = |s: &str| Some(s.to_string());
    assert_eq!(
        card(&book, "f1"),
        (w("t1"), w("L1"), RunState::Running),
        "[{}] 前台派出、父侧结果还没回：卡已对上运行、标在跑（cold={cold}）",
        shape.name
    );
    assert_eq!(
        info_of(&book, "f2").tool,
        None,
        "[{}] 那一份没落盘之前不猜",
        shape.name
    );
    (shape.note)(&c2, "t2");
    append(&c2, &[(shape.child_tool)("f2", "r-f2b", "Read")]);
    track.on_path(&c2);
    assert_eq!(
        card(&book, "f2"),
        (w("t2"), w("L2"), RunState::Running),
        "[{}] 那一份比子记录晚落盘：下一次读到子记录时对上",
        shape.name
    );
    let Frame::SessionRuns(crate::wire::SessionRuns { runs, .. }) = book.frame(SID) else {
        panic!("运行表那一帧");
    };
    assert!(
        runs.iter().any(|r| r.run == "f1"
            && r.tool.as_deref() == Some("t1")
            && r.state == RunState::Running),
        "[{}] 线上那一帧也带着对上的工具调用 id",
        shape.name
    );
    let done = (shape.fg_done)("t1", "f1");
    append(&parent, std::slice::from_ref(&done));
    track.main_record(SID, &crate::agents::Line::new(&done, 0));
    assert_eq!(
        card(&book, "f1").2,
        RunState::Done,
        "[{}] 结果回来 ⇒ 完成",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fake_adapter_links_a_foreground_run_to_its_card_the_moment_it_is_spawned() {
    foreground_scenario(&fake(), true);
    foreground_scenario(&fake(), false);
}

#[test]
fn claude_code_links_a_foreground_run_to_its_card_the_moment_it_is_spawned() {
    foreground_scenario(&claude_code(), true);
    foreground_scenario(&claude_code(), false);
}

// ── 冷接 · 续跑 · 空闲 ──────────────────────────────────────────────────────────

/// 一份子运行记录（整份写好），写入时刻拨到 `ago` 之前（`None` ＝ 刚写）。
fn child_file(shape: &Shape, parent: &Path, run: &str, lines: &[String], ago: Option<Duration>) {
    let p = (shape.child_of)(parent, run);
    append(&p, lines);
    if let Some(ago) = ago {
        set_written(&p, std::time::SystemTime::now() - ago);
    }
}

fn set_written(p: &Path, at: std::time::SystemTime) {
    let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(at).unwrap();
}

fn state_of(book: &RunBook, run: &str) -> Option<RunState> {
    book.runs(SID)
        .into_iter()
        .find(|r| r.run == run)
        .map(|r| r.state)
}

fn running_set(book: &RunBook) -> std::collections::BTreeSet<String> {
    book.runs(SID)
        .into_iter()
        .filter(|r| r.state == RunState::Running)
        .map(|r| r.run)
        .collect()
}

/// 冷接（后端重启 / 界面重连）一个子运行比表上限还多、还有嵌套派出的会话：子记录按路径序读，嵌套的 Y 先收场、
/// 被一串别的挤出表，最后才读到发射器 X 那条「派出 Y」—— 已收场的不许被重新立成在跑；只在旧记录里被派出、
/// 自己没有记录的 Y2 立起来就是久未动静。在跑的集合 ＝ 真在跑的那一个。
fn cold_crowded_scenario(shape: &Shape) {
    let dir = test_home::scratch(&format!("{}-cold", shape.name));
    let parent = (shape.parent_of)(&dir, SID);
    let day = Duration::from_secs(86_400);
    let (y, y2, x, w) = ("a0", "a1", "c0", "d0");
    let zs: Vec<String> = (0..RUNS_KEEP + 6).map(|i| format!("b{i:03}")).collect();
    let mut lines = vec![(shape.spawn)("tx", "X"), (shape.spawned)("tx", x)];
    for (i, z) in zs.iter().enumerate() {
        let t = format!("tz{i}");
        lines.push((shape.spawn)(&t, z));
        lines.push((shape.spawned)(&t, z));
        lines.push((shape.notice)(z, RunEnd::Done));
    }
    lines.push((shape.notice)(x, RunEnd::Done));
    lines.push((shape.spawn)("tw", "W"));
    lines.push((shape.spawned)("tw", w));
    append(&parent, &lines);
    child_file(
        shape,
        &parent,
        y,
        &[(shape.child_end)(y, "r-y")],
        Some(3 * day),
    );
    for z in &zs {
        child_file(
            shape,
            &parent,
            z,
            &[(shape.child_end)(z, &format!("r-{z}"))],
            Some(2 * day),
        );
    }
    child_file(
        shape,
        &parent,
        x,
        &[
            (shape.child_tool)(x, "r-x1", "Agent"),
            (shape.spawn)("ty2", "Y2"),
            (shape.spawned)("ty2", y2),
            (shape.spawn)("ty", "Y"),
            (shape.spawned)("ty", y),
            (shape.child_end)(x, "r-x2"),
        ],
        Some(2 * day),
    );
    child_file(
        shape,
        &parent,
        w,
        &[(shape.child_tool)(w, "r-w", "Bash")],
        None,
    );

    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    track.prime(SID, &std::fs::read(&parent).unwrap());
    track.adopt(SID, &parent);
    assert_eq!(
        running_set(&book),
        [w.to_string()].into_iter().collect(),
        "[{}] 冷接之后在跑的只该是真在跑的那一个（几天前就收场的嵌套 agent 被重新立成了在跑）",
        shape.name
    );
    assert_eq!(
        state_of(&book, y2),
        Some(RunState::Unknown),
        "[{}] 只在两天前的记录里被派出、自己没写过记录 ⇒ 立起来就是久未动静（链接的时刻跟着那份记录走）",
        shape.name
    );
    // 挤出表的不丢终态：每个收场了、对上了派出调用的子运行，在运行表或 `ended` 里恰好出现一次，终态对。
    let Frame::SessionRuns(crate::wire::SessionRuns { runs, ended, .. }) = track.book.frame(SID)
    else {
        panic!("frame() 该出运行表帧");
    };
    assert_eq!(
        runs.len(),
        RUNS_KEEP,
        "[{}] 运行表照旧只列上限那么多",
        shape.name
    );
    let mut got: Vec<(String, String, RunState)> = runs
        .iter()
        .filter(|r| {
            matches!(
                r.state,
                RunState::Done | RunState::Failed | RunState::Stopped
            )
        })
        .filter_map(|r| Some((r.run.clone(), r.tool.clone()?, r.state)))
        .chain(
            ended
                .iter()
                .map(|e| (e.run.clone(), e.tool.clone(), e.state)),
        )
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let mut want: Vec<(String, String, RunState)> = zs
        .iter()
        .enumerate()
        .map(|(i, z)| (z.clone(), format!("tz{i}"), RunState::Done))
        .chain([
            (x.to_string(), "tx".to_string(), RunState::Done),
            (y.to_string(), "ty".to_string(), RunState::Done),
        ])
        .collect();
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got, want,
        "[{}] 收场的子运行在表里或 ended 里各一次、终态对",
        shape.name
    );
    assert!(
        ended.iter().any(|e| e.run == y),
        "[{}] 被挤出之后才对上派出调用的 Y 在 ended 里（补上了是哪次调用派出的）",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fake_adapter_cold_connect_past_the_cap_raises_no_dead_runs() {
    cold_crowded_scenario(&fake());
}

#[test]
fn claude_code_cold_connect_past_the_cap_raises_no_dead_runs() {
    cold_crowded_scenario(&claude_code());
}

/// 收场只粘同一轮：收场之后同一个子运行又写出一次**别的**应答（被续跑）⇒ 回到在跑；同一次应答的余下几条、
/// 收场通知之前就写好的记录，不翻。实时与冷接各一格。
fn resume_scenario(shape: &Shape) {
    let dir = test_home::scratch(&format!("{}-resume", shape.name));
    let parent = (shape.parent_of)(&dir, SID);
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let sec = Duration::from_secs(1);
    let mut lines = Vec::new();
    for (i, run) in ["w1", "w2", "w3", "w4", "w5"].iter().enumerate() {
        let t = format!("t{i}");
        lines.push((shape.spawn)(&t, run));
        lines.push((shape.spawned)(&t, run));
    }
    append(&parent, &lines);
    for l in &lines {
        track.main_record(SID, &crate::agents::Line::new(l, 0));
    }
    // w5：冷接时读到的就是「收场 ⇒ 续跑」整段。
    child_file(
        shape,
        &parent,
        "w5",
        &[
            (shape.child_tool)("w5", "r-w5a", "Bash"),
            (shape.child_end)("w5", "r-w5b"),
            (shape.child_tool)("w5", "r-w5c", "Bash"),
        ],
        None,
    );
    for run in ["w1", "w2", "w3", "w4"] {
        child_file(
            shape,
            &parent,
            run,
            &[(shape.child_tool)(run, &format!("r-{run}a"), "Bash")],
            Some(10 * sec),
        );
    }
    track.adopt(SID, &parent);
    assert_eq!(
        state_of(&book, "w5"),
        Some(RunState::Running),
        "[{}] 冷接读到「自己收场之后又一次应答」⇒ 被续跑了，在跑",
        shape.name
    );

    // w1：自己写出终局 ⇒ 完成；之后又一次别的应答 ⇒ 在跑。
    let w1 = (shape.child_of)(&parent, "w1");
    append(&w1, &[(shape.child_end)("w1", "r-w1b")]);
    track.on_path(&w1);
    assert_eq!(
        state_of(&book, "w1"),
        Some(RunState::Done),
        "[{}] 终局 ⇒ 完成",
        shape.name
    );
    append(&w1, &[(shape.child_tool)("w1", "r-w1c", "Bash")]);
    track.on_path(&w1);
    assert_eq!(
        state_of(&book, "w1"),
        Some(RunState::Running),
        "[{}] 收场之后又写出新的一次应答（被续跑）⇒ 回到在跑",
        shape.name
    );

    // w4：终局那次应答的余下一条（同一个对账键）⇒ 不翻。
    let w4 = (shape.child_of)(&parent, "w4");
    append(
        &w4,
        &[
            (shape.child_end)("w4", "r-w4b"),
            (shape.child_tool)("w4", "r-w4b", "Bash"),
        ],
    );
    track.on_path(&w4);
    assert_eq!(
        state_of(&book, "w4"),
        Some(RunState::Done),
        "[{}] 同一次应答的余下几条不算续跑",
        shape.name
    );

    // w2 / w3：派出那一方先说收场了。w2 之后又写（比那一刻晚）⇒ 在跑；w3 读到的是那之前就写好的 ⇒ 不翻。
    for run in ["w2", "w3"] {
        let l = (shape.notice)(run, RunEnd::Done);
        append(&parent, std::slice::from_ref(&l));
        track.main_record(SID, &crate::agents::Line::new(&l, 0));
    }
    let w2 = (shape.child_of)(&parent, "w2");
    append(&w2, &[(shape.child_tool)("w2", "r-w2b", "Bash")]);
    set_written(&w2, std::time::SystemTime::now() + 2 * sec);
    track.on_path(&w2);
    let w3 = (shape.child_of)(&parent, "w3");
    append(&w3, &[(shape.child_tool)("w3", "r-w3b", "Bash")]);
    set_written(&w3, std::time::SystemTime::now() - 5 * sec);
    track.on_path(&w3);
    assert_eq!(
        (state_of(&book, "w2"), state_of(&book, "w3")),
        (Some(RunState::Running), Some(RunState::Done)),
        "[{}] 收场通知之后才写的新应答 ⇒ 在跑；通知之前就写好、晚读到的 ⇒ 仍完成",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fake_adapter_run_resumed_after_it_ended_is_running_again() {
    resume_scenario(&fake());
}

#[test]
fn claude_code_run_resumed_after_it_ended_is_running_again() {
    resume_scenario(&claude_code());
}

/// 会话空闲（不再有任何记录 / 文件事件）：出帧那一刻也要按「久未动静」判，不靠这个会话再写一条。
#[test]
fn a_frame_judges_quiet_runs_without_waiting_for_another_record() {
    let shape = claude_code();
    let dir = test_home::scratch("idle-frame");
    let parent = (shape.parent_of)(&dir, SID);
    append(
        &parent,
        &[(shape.spawn)("t1", "w1"), (shape.spawned)("t1", "w1")],
    );
    child_file(
        &shape,
        &parent,
        "w1",
        &[(shape.child_tool)("w1", "r-w1", "Bash")],
        Some(STALE_AFTER - Duration::from_secs(2)),
    );
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    track.prime(SID, &std::fs::read(&parent).unwrap());
    track.adopt(SID, &parent);
    assert_eq!(
        state_of(&book, "w1"),
        Some(RunState::Running),
        "差两秒到阈值 ⇒ 还在跑"
    );
    // 过阈值不靠真睡 2.5 秒：钟往后拨 2.5 秒交给 `frame_at`（`frame` 就是拿此刻调它）。
    let later = SystemTime::now() + Duration::from_millis(2500);
    let Frame::SessionRuns(crate::wire::SessionRuns { runs, .. }) = track.book.frame_at(SID, later)
    else {
        panic!("frame() 该出运行表帧");
    };
    assert_eq!(
        runs.iter()
            .map(|r| (r.run.as_str(), r.state))
            .collect::<Vec<_>>(),
        vec![("w1", RunState::Unknown)],
        "过了阈值、会话再没写过 ⇒ 出帧时就是状态不明"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 「久未动静 ⇒ 状态不明」到点就判、不靠这个会话再来记录：期限是最早那个在跑的 `seen + STALE_AFTER`，到点判、表变了才出帧，
/// 判完按剩下的重算（不是上一个期限加固定间隔）；没有在跑的 ⇒ 没有期限，watcher 无期限地等、不醒。
#[test]
fn quiet_runs_are_judged_on_their_own_deadline_not_on_a_beat() {
    let shape = claude_code();
    let book = Arc::new(RunBook::default());
    let track = RunTrack::new(shape.faces, book.clone());
    assert_eq!(track.book.next_due(), None, "没有子运行 ⇒ 没有期限");
    let sec = Duration::from_secs(1);
    let t0 = SystemTime::now();
    for (run, ago) in [
        ("w1", STALE_AFTER - 10 * sec),
        ("w2", STALE_AFTER - 25 * sec),
    ] {
        let v: serde_json::Value =
            serde_json::from_str(&(shape.child_tool)(run, &format!("r-{run}"), "Bash")).unwrap();
        book.record(&shape.faces, SID, &v, Some(t0 - ago));
    }
    let d1 = t0 + 10 * sec;
    assert_eq!(
        track.book.next_due(),
        Some(d1),
        "期限 ＝ 最早那个在跑的 seen + 阈值"
    );
    assert!(
        track
            .book
            .due_frames(d1 - Duration::from_millis(1))
            .is_empty(),
        "期限之前不判"
    );
    let frames = track.book.due_frames(d1);
    let [Frame::SessionRuns(crate::wire::SessionRuns { runs, .. })] = frames.as_slice() else {
        panic!("到点、表变了 ⇒ 恰好一帧：{frames:?}");
    };
    let mut st: Vec<_> = runs.iter().map(|r| (r.run.as_str(), r.state)).collect();
    st.sort_by(|a, b| a.0.cmp(b.0));
    assert_eq!(
        st,
        vec![("w1", RunState::Unknown), ("w2", RunState::Running)]
    );
    assert!(track.book.due_frames(d1).is_empty(), "表没再变 ⇒ 不再出帧");
    assert_eq!(
        track.book.next_due(),
        Some(t0 + 25 * sec),
        "判完按剩下的重算期限"
    );
    assert_eq!(track.book.due_frames(t0 + 25 * sec).len(), 1);
    assert_eq!(track.book.next_due(), None, "没有在跑的了 ⇒ 不再有期限");

    // watcher 的等：没有期限 ⇒ 只被事件叫醒（300ms 后才来的事件照收、中间不醒）；有期限 ⇒ 到点回 None；期限之前的事件先回。
    let (tx, rx) = std::sync::mpsc::channel::<u8>();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        tx.send(7).unwrap();
        tx
    });
    let t = std::time::Instant::now();
    assert_eq!(
        next_event(&rx, track.book.next_due(), SystemTime::now()),
        Ok(Some(7))
    );
    assert!(
        t.elapsed() >= Duration::from_millis(300),
        "没有期限却提前醒了"
    );
    let tx = h.join().unwrap();
    let now = SystemTime::now();
    let t = std::time::Instant::now();
    assert_eq!(
        next_event(&rx, Some(now + Duration::from_millis(80)), now),
        Ok(None)
    );
    assert!(t.elapsed() >= Duration::from_millis(80));
    assert_eq!(
        next_event(&rx, Some(now - sec), SystemTime::now()),
        Ok(None),
        "期限已过 ⇒ 当场回"
    );
    tx.send(9).unwrap();
    assert_eq!(
        next_event(&rx, Some(SystemTime::now() + 10 * sec), SystemTime::now()),
        Ok(Some(9))
    );
    drop(tx);
    assert!(
        next_event(&rx, None, SystemTime::now()).is_err(),
        "发送端都掉了 ⇒ 结束"
    );

    // watcher 的事件循环就是这么等的：期限问运行簿，没有第二处 `recv`。
    let w = guard_core::production_code(
        &std::fs::read_to_string(repo().join("src/backend/observe/watcher.rs")).unwrap(),
    );
    assert_eq!(w.matches("crate::observe::runs::next_event(").count(), 1);
    assert!(w.contains("state.book.next_due()") && !w.contains("events_rx.recv()"));
}

/// 一个文件事件只在它自己那份父记录底下找新的子运行记录：别的会话那份不扫；不是子运行记录形状的（旁边的元数据之类）一份都不扫。
/// 两套形状各跑一遍。
fn discovery_scenario(shape: &Shape) -> (Vec<String>, Vec<String>) {
    let dir = test_home::scratch(&format!("{}-discover", shape.name));
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let parents: Vec<PathBuf> = ["s-1", "s-2"]
        .iter()
        .map(|sid| {
            let p = (shape.parent_of)(&dir, sid);
            append(&p, &[(shape.main_say)(&format!("m-{sid}"))]);
            track.adopt(sid, &p);
            p
        })
        .collect();
    for (p, run) in parents.iter().zip(["w1", "w2"]) {
        append(
            &(shape.child_of)(p, run),
            &[(shape.child_tool)(run, &format!("r-{run}"), "Bash")],
        );
    }
    let seen = |book: &RunBook| -> Vec<String> {
        ["s-1", "s-2"]
            .iter()
            .flat_map(|sid| {
                book.runs(sid)
                    .into_iter()
                    .map(move |r| format!("{sid}:{}", r.run))
            })
            .collect()
    };
    // 旁边一份不是子运行记录的文件动了：什么都不找。
    let beside = (shape.child_of)(&parents[0], "w1").with_extension("meta");
    std::fs::write(&beside, "{}").unwrap();
    assert_eq!(track.on_path(&beside), None, "[{}]", shape.name);
    let after_beside = seen(&book);
    // 第一个会话的子运行记录来了事件：只找到它自己那一份。
    let got = track.on_path(&(shape.child_of)(&parents[0], "w1"));
    assert_eq!(
        got.map(|(s, _)| s),
        Some("s-1".to_string()),
        "[{}]",
        shape.name
    );
    let after_one = seen(&book);
    let _ = std::fs::remove_dir_all(&dir);
    (after_beside, after_one)
}

#[test]
fn a_file_event_only_looks_under_its_own_parent_record() {
    for shape in [fake(), claude_code()] {
        let (after_beside, after_one) = discovery_scenario(&shape);
        assert_eq!(
            (after_beside, after_one),
            (Vec::<String>::new(), vec!["s-1:w1".to_string()]),
            "[{}] 一个文件事件把别的会话的子运行记录也扫了进来",
            shape.name
        );
    }
}

// ── 运行表多给的几格：谁派的 · 三个时刻 · 在等哪个工具 · 为什么是这个结局 · 报错原话 ─────────────────────

/// 一个运行此刻的那一格。
fn info_of(book: &RunBook, run: &str) -> crate::wire::RunInfo {
    book.runs(SID)
        .into_iter()
        .find(|r| r.run == run)
        .unwrap_or_else(|| panic!("运行表里没有 {run}"))
}

/// 簿里这个运行不上线的两格：`(收场时刻, 调了几次工具)`。
fn kept_of(book: &RunBook, run: &str) -> (Option<u64>, u32) {
    crate::observe::runs::testing::kept(book, SID, run)
        .unwrap_or_else(|| panic!("运行表里没有 {run}"))
}

/// 基准之后第 `secs` 秒（毫秒）。
fn at(secs: u64) -> Option<u64> {
    Some((BASE_S + secs) * 1000)
}

/// 主运行派出 g1（后台）与 g2（前台、以报错收场）；g1 在等一个工具、又派出孙运行 g3，g3 自己写出终局；
/// g4 自己写出失败终局；g5 久未再写；会话退休时 g1 还在跑。每条记录都写着自己的时刻（与读到它的时刻无关）。
fn extra_cells_scenario(shape: &Shape) {
    use crate::wire::RunWhy;
    let dir = test_home::scratch(&format!("{}-cells", shape.name));
    let parent = (shape.parent_of)(&dir, SID);
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    let st = |l: String, secs: u64| (shape.stamp)(&l, secs);
    let main = vec![
        st((shape.spawn)("t1", "L1"), 100),
        st((shape.spawned)("t1", "g1"), 101),
        st((shape.spawn)("t2", "L2"), 102),
        st((shape.fg_failed)("t2", "g2", "boom"), 300),
        st((shape.spawn)("t4", "L4"), 103),
        st((shape.spawned)("t4", "g4"), 104),
        st((shape.spawn)("t5", "L5"), 105),
        st((shape.spawned)("t5", "g5"), 106),
    ];
    append(&parent, &main);
    for l in &main {
        track.main_record(SID, &crate::agents::Line::new(l, 0));
    }
    let g1 = (shape.child_of)(&parent, "g1");
    append(&g1, &[st((shape.child_tool)("g1", "r1", "Bash"), 110)]);
    // g2 最后那条写在派出那一方说它收场之前（之后才写的新应答 ＝ 被续跑）。
    child_file(
        shape,
        &parent,
        "g2",
        &[st((shape.child_tool)("g2", "r2", "Read"), 150)],
        Some(Duration::from_secs(60)),
    );
    child_file(
        shape,
        &parent,
        "g4",
        &[st((shape.child_failed)("g4", "r4", "overloaded"), 160)],
        None,
    );
    child_file(
        shape,
        &parent,
        "g5",
        &[st((shape.child_tool)("g5", "r5", "Grep"), 170)],
        Some(STALE_AFTER + Duration::from_secs(60)),
    );
    track.adopt(SID, &parent);
    let i = info_of(&book, "g1");
    assert_eq!(
        (i.state, i.waiting.as_deref(), i.parent.as_deref(), i.started_ms, i.active_ms),
        (RunState::Running, Some("Bash"), None, at(100), at(110)),
        "[{}] 在跑、最近一条是还没拿到结果的工具调用 ⇒ 在等它；主运行派的不带 parent；开始 ＝ 派出那条的时刻",
        shape.name
    );
    // g1 派出孙运行 g3、拿到它的结果、又调一个工具并拿到结果；g3 自己写出终局。
    append(
        &g1,
        &[
            st((shape.in_run)(&(shape.spawn)("t3", "L3"), "g1"), 120),
            st((shape.in_run)(&(shape.spawned)("t3", "g3"), "g1"), 125),
            st((shape.child_tool)("g1", "r1b", "Read"), 128),
            st((shape.child_answer)("g1"), 130),
        ],
    );
    track.on_path(&g1);
    let g3 = (shape.child_of)(&parent, "g3");
    append(&g3, &[st((shape.child_end)("g3", "r3"), 200)]);
    track.on_path(&g3);

    let i = info_of(&book, "g1");
    assert_eq!(
        (
            kept_of(&book, "g1").1,
            i.background,
            info_of(&book, "g2").background
        ),
        (3, true, false),
        "[{}] 调了几次工具（Bash · 派出孙运行那次 · Read）；后台派出的才是后台",
        shape.name
    );
    assert_eq!(
        (
            i.state,
            i.waiting,
            i.active_ms,
            i.why,
            kept_of(&book, "g1").0
        ),
        (RunState::Running, None, at(130), None, None),
        "[{}] 交回了结果 ⇒ 不再在等；最近动静 ＝ 它自己最近那条；在跑的没有结局",
        shape.name
    );
    let i = info_of(&book, "g3");
    assert_eq!(
        (
            i.state,
            i.parent.as_deref(),
            i.label.as_deref(),
            i.started_ms,
            kept_of(&book, "g3").0,
            i.why,
            i.error
        ),
        (
            RunState::Done,
            Some("g1"),
            Some("L3"),
            at(120),
            at(200),
            Some(RunWhy::Own),
            None
        ),
        "[{}] 孙运行：parent ＝ 派出它的那个子运行；自己写出终局 ⇒ own、收场时刻是那一条的",
        shape.name
    );
    let i = info_of(&book, "g2");
    assert_eq!(
        (
            i.state,
            i.started_ms,
            i.active_ms,
            kept_of(&book, "g2").0,
            i.why,
            i.error.as_deref(),
            i.waiting
        ),
        (
            RunState::Failed,
            at(102),
            at(150),
            at(300),
            Some(RunWhy::Reported),
            Some("boom"),
            None
        ),
        "[{}] 前台以报错收场：派出那一方说的 ⇒ reported、带报错原话、不再在等",
        shape.name
    );
    let i = info_of(&book, "g4");
    assert_eq!(
        (i.state, i.why, i.error.as_deref(), kept_of(&book, "g4").0),
        (
            RunState::Failed,
            Some(RunWhy::Own),
            Some("overloaded"),
            at(160)
        ),
        "[{}] 自己写出失败终局：own ＋ 那条的原话",
        shape.name
    );
    let i = info_of(&book, "g5");
    assert_eq!(
        (i.state, i.why, kept_of(&book, "g5").0, i.waiting),
        (RunState::Unknown, Some(RunWhy::Quiet), None, None),
        "[{}] 久未再写 ⇒ 状态不明（quiet），没有收场时刻、不算在等",
        shape.name
    );
    // g6 的记录先读到（140）、派出它的那两条后到（135）：开始取早的那个。
    child_file(
        shape,
        &parent,
        "g6",
        &[st((shape.child_tool)("g6", "r6", "Bash"), 140)],
        None,
    );
    track.on_path(&(shape.child_of)(&parent, "g6"));
    for l in [
        st((shape.spawn)("t6", "L6"), 135),
        st((shape.spawned)("t6", "g6"), 136),
    ] {
        track.main_record(SID, &crate::agents::Line::new(&l, 0));
    }
    assert_eq!(
        info_of(&book, "g6").started_ms,
        at(135),
        "[{}] 派出那条比它自己最早那条早 ⇒ 开始取派出那条",
        shape.name
    );
    assert_eq!(
        info_of(&book, "g6").started_text,
        None,
        "[{}] 运行表里不写钟面（推出去那一下按这条流的时区写）",
        shape.name
    );
    let sh = crate::common::time::Tz::named("Asia/Shanghai").unwrap();
    let f = crate::wire::Frame::SessionRuns(crate::wire::SessionRuns {
        sid: "s".into(),
        runs: vec![info_of(&book, "g6")],
        ..Default::default()
    });
    let f = f.stamp(&sh);
    let crate::wire::WireFrame::SessionRuns(crate::wire::SessionRuns { runs, .. }) = f else {
        unreachable!()
    };
    assert_eq!(
        runs[0].started_text,
        at(135).map(|ms| copy_core::copy_text(
            "agentWindow.facts.started",
            &[("time", &crate::common::time::ms_hm(ms as i64, &sh))]
        )),
        "[{}] 开始那一刻的钟面跟着开始取早的那个（推出去那一下按看的那一台的时区写，界面照抄）",
        shape.name
    );
    let Some(Frame::SessionRuns(crate::wire::SessionRuns { runs, .. })) = track.book.retire(SID)
    else {
        panic!("[{}] 会话退休时 g1 还在跑，却没出最后那一帧", shape.name);
    };
    let g1 = runs.iter().find(|r| r.run == "g1").unwrap();
    assert_eq!(
        (g1.state, g1.why),
        (RunState::Unknown, Some(RunWhy::Orphaned)),
        "[{}] 会话退休 ⇒ 还在跑的变状态不明（orphaned）",
        shape.name
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fake_adapter_gives_the_extra_run_cells() {
    extra_cells_scenario(&fake());
}

#[test]
fn claude_code_gives_the_extra_run_cells() {
    extra_cells_scenario(&claude_code());
}

/// d：子运行记录第一次被认领时按块读 —— 一份 8 MiB 的子运行记录，读的时候本线程手里最多两块多一点（今天整份读进一个 `Vec`）；
/// 读完运行表照样对上。
#[test]
fn a_first_child_read_holds_about_a_block_not_the_file() {
    use crate::common::append_read::test_support::{big_record, BIG, HELD_BOUND};
    let shape = claude_code();
    let dir = test_home::scratch("held");
    let parent = (shape.parent_of)(&dir, SID);
    append(
        &parent,
        &[(shape.spawn)("t1", "L1"), (shape.spawned)("t1", "w1")],
    );
    let book = Arc::new(RunBook::default());
    let mut track = RunTrack::new(shape.faces, book.clone());
    for l in [(shape.spawn)("t1", "L1"), (shape.spawned)("t1", "w1")] {
        track.main_record(SID, &crate::agents::Line::new(&l, 0));
    }
    let child = (shape.child_of)(&parent, "w1");
    std::fs::create_dir_all(child.parent().unwrap()).unwrap();
    big_record(&child, BIG, false);
    append(&child, &[(shape.child_tool)("w1", "r-w1a", "Bash")]);
    let base = crate::alloc_probe::reset_peak();
    let adopted = track.adopt(SID, &parent);
    let held = crate::alloc_probe::peak_since(base);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(adopted, "会话宣告时它已有的子运行没被发现");
    assert_eq!(
        states(&book),
        vec![(
            "w1".into(),
            Some("L1".into()),
            Some("t1".into()),
            RunState::Running
        )],
        "运行表：子运行的标签与父侧工具调用对上、在跑"
    );
    assert!(
        held <= HELD_BOUND,
        "第一次读 {BIG} 字节的子运行记录，本线程手里最多 {held} 字节，上界 {HELD_BOUND}"
    );
}

/// ★ 运行表的每一项带写好的状态字 · 名字 · 最近一件事：出口照抄，不按 `state` · `last.t` 挑字、不替没名字的补「agent」。
#[test]
fn the_run_table_carries_its_own_words() {
    use crate::common::cells::Words;
    use crate::observe::runs::{status_text, testing::seed};
    use crate::wire::{RunDid, RunInfo};
    use copy_core::copy_text;
    let book = RunBook::default();
    let sid = "s-words";
    seed(
        &book,
        sid,
        RunInfo {
            run: "a".into(),
            label: Some("审交互".into()),
            last: Some(RunDid::Tool {
                name: "Bash".into(),
            }),
            ..RunInfo::default()
        },
    );
    seed(
        &book,
        sid,
        RunInfo {
            run: "b".into(),
            state: RunState::Failed,
            last: Some(RunDid::Think),
            ..RunInfo::default()
        },
    );
    let Frame::SessionRuns(s) = book.frame_at(sid, SystemTime::now()) else {
        panic!("运行表那一帧")
    };
    let words = |r: &RunInfo| {
        (
            r.status_text.clone(),
            r.label_text.clone(),
            r.last_text.clone(),
        )
    };
    assert_eq!(
        words(&s.runs[0]),
        (
            Words(copy_text("runs.state.running", &[])),
            Words("审交互".into()),
            Some(Words(copy_text("runs.last.tool", &[("tool", "Bash")]))),
        )
    );
    assert_eq!(
        words(&s.runs[1]),
        (
            Words(copy_text("runs.state.failed", &[])),
            Words(copy_text("beProfile.slot.agent", &[])),
            Some(Words(copy_text("runs.last.think", &[]))),
        )
    );
    for (st, key) in [
        (RunState::Done, "runs.state.done"),
        (RunState::Stopped, "runs.state.stopped"),
        (RunState::Unknown, "runs.state.unknown"),
    ] {
        assert_eq!(status_text(st), Words(copy_text(key, &[])), "{st:?}");
    }
}

/// 写好的一截：会走的钟（`{dur}` 空位 ＋ 起点）或整句。
#[cfg(test)]
fn line(key: &str, args: &[(&str, &str)], from: Option<u64>) -> cmd_wire::frame::RunLine {
    cmd_wire::frame::RunLine {
        text: crate::common::cells::Words(copy_core::copy_text(key, args)),
        from,
    }
}

/// ★ 运行表的每一项带写好的事实 · 说明 · 结束线：随时钟变的那几截是会走的钟（`{dur}` ＋ 起点），不变的整句写好；出口不拼。
#[test]
fn the_run_table_writes_facts_explain_and_end() {
    use crate::common::cells::Words;
    use crate::observe::runs::testing::{seed, seed_with};
    use crate::wire::{RunInfo, RunWhy};
    use cmd_wire::frame::{RunEndLine, RunExplain};
    use copy_core::copy_text;
    let book = RunBook::default();
    let sid = "s-said";
    // 在跑、在等 Bash、调了 3 次工具、派出过一个、后台派出。
    seed_with(
        &book,
        sid,
        RunInfo {
            run: "a".into(),
            waiting: Some("Bash".into()),
            started_ms: Some(1_000),
            active_ms: Some(5_000),
            background: true,
            ..RunInfo::default()
        },
        None,
        3,
    );
    // 它派出的那一个：失败收场，跑了 6 分钟。
    seed_with(
        &book,
        sid,
        RunInfo {
            run: "b".into(),
            parent: Some("a".into()),
            state: RunState::Failed,
            started_ms: Some(0),
            active_ms: Some(360_000),
            why: Some(RunWhy::Reported),
            error: Some("boom".into()),
            ..RunInfo::default()
        },
        Some(360_000),
        0,
    );
    // 状态不明：会话退了 · 记录久未再写。
    seed(
        &book,
        sid,
        RunInfo {
            run: "c".into(),
            state: RunState::Unknown,
            why: Some(RunWhy::Orphaned),
            active_ms: Some(7_000),
            ..RunInfo::default()
        },
    );
    seed(
        &book,
        sid,
        RunInfo {
            run: "d".into(),
            state: RunState::Unknown,
            why: Some(RunWhy::Quiet),
            active_ms: Some(8_000),
            ..RunInfo::default()
        },
    );
    let Frame::SessionRuns(s) = book.frame_at(sid, SystemTime::now()) else {
        panic!("运行表那一帧")
    };
    let [a, b, c, d] = &s.runs[..] else {
        panic!("四项：{:?}", s.runs)
    };
    let dur = &[("dur", "{dur}")];
    assert_eq!(
        a.facts,
        vec![
            line("agentWindow.facts.running", dur, Some(1_000)),
            line("agentWindow.facts.active", dur, Some(5_000)),
            line("rsTurns.proc.tools", &[("n", "3")], None),
            line("rsTurns.proc.agents", &[("n", "1")], None),
            line("agentWindow.facts.background", &[], None),
        ]
    );
    assert_eq!(
        a.explain,
        Some(RunExplain {
            lead: None,
            line: line(
                "agentWindow.why.waiting",
                &[("tool", "Bash"), ("dur", "{dur}")],
                Some(5_000)
            ),
            note: Some(Words(copy_text("agentWindow.why.waitingNote", &[]))),
            refresh: false,
        })
    );
    assert_eq!(a.end, None, "在跑 ⇒ 没有结束线");
    let took = copy_core::short_duration(360_000);
    assert_eq!(
        b.facts,
        vec![line("agentWindow.facts.took", &[("dur", &took)], None)]
    );
    assert_eq!(
        b.explain,
        Some(RunExplain {
            line: line("agentWindow.why.failed", &[], None),
            ..RunExplain::default()
        })
    );
    assert_eq!(
        b.end,
        Some(RunEndLine {
            head: Words(copy_text("runs.state.failed", &[])),
            sub: line("agentWindow.end.failed", &[], None),
        })
    );
    let unknown = Some(Words(copy_text("runs.state.unknown", &[])));
    assert_eq!(
        c.explain,
        Some(RunExplain {
            lead: unknown.clone(),
            line: line("agentWindow.why.orphaned", &[], None),
            note: None,
            refresh: true,
        })
    );
    assert_eq!(
        c.end.as_ref().map(|e| &e.sub),
        Some(&line("agentWindow.end.orphaned", &[], None))
    );
    assert_eq!(
        d.explain,
        Some(RunExplain {
            lead: unknown,
            line: line("agentWindow.why.quiet", dur, Some(8_000)),
            note: None,
            refresh: true,
        })
    );
    assert_eq!(
        d.end.as_ref().map(|e| &e.sub),
        Some(&line("agentWindow.end.quiet", dur, Some(8_000)))
    );
    for (st, key) in [
        (RunState::Done, "agentWindow.end.done"),
        (RunState::Stopped, "agentWindow.end.stopped"),
    ] {
        let book = RunBook::default();
        seed(
            &book,
            "s1",
            RunInfo {
                run: "x".into(),
                state: st,
                ..RunInfo::default()
            },
        );
        let Frame::SessionRuns(s) = book.frame_at("s1", SystemTime::now()) else {
            panic!()
        };
        assert_eq!(
            s.runs[0].end.as_ref().map(|e| &e.sub),
            Some(&line(key, &[], None)),
            "{st:?}"
        );
    }
}

/// ★ 那一帧带列表的三组（在跑的全列 · 最近结束的至多几个 · 其余连状态不明的，最近动过的在前）与 agent 那一枚的字。
#[test]
fn the_run_frame_carries_its_groups_and_summary() {
    use crate::common::cells::Words;
    use crate::observe::runs::{testing::seed, RECENT_ENDED};
    use crate::wire::RunInfo;
    use copy_core::copy_text;
    let book = RunBook::default();
    let sid = "s-groups";
    let Frame::SessionRuns(empty) = book.frame_at(sid, SystemTime::now()) else {
        panic!()
    };
    assert_eq!(empty.summary, None, "空表 ⇒ 不上线");
    // 先动过的先记：u0（状态不明）· e0..e(N) 收场 · r0 在跑。
    let ids: Vec<String> = std::iter::once("u0".to_string())
        .chain((0..=RECENT_ENDED).map(|i| format!("e{i}")))
        .chain(std::iter::once("r0".to_string()))
        .collect();
    for id in &ids {
        let state = match id.as_bytes()[0] {
            b'u' => RunState::Unknown,
            b'e' => RunState::Done,
            _ => RunState::Running,
        };
        seed(
            &book,
            sid,
            RunInfo {
                run: id.clone(),
                state,
                ..RunInfo::default()
            },
        );
    }
    let Frame::SessionRuns(s) = book.frame_at(sid, SystemTime::now()) else {
        panic!()
    };
    let ended: Vec<String> = (0..=RECENT_ENDED).rev().map(|i| format!("e{i}")).collect();
    assert_eq!(s.groups.running, vec!["r0".to_string()]);
    assert_eq!(s.groups.recent, ended[..RECENT_ENDED].to_vec());
    assert_eq!(
        s.groups.older,
        vec![ended[RECENT_ENDED].clone(), "u0".to_string()]
    );
    let n = ids.len().to_string();
    assert_eq!(
        s.summary,
        Some(Words(copy_text(
            "agentsPanel.render.summary",
            &[("n", &n), ("running", "1")]
        )))
    );
    let done = RunBook::default();
    seed(
        &done,
        sid,
        RunInfo {
            run: "x".into(),
            state: RunState::Done,
            ..RunInfo::default()
        },
    );
    let Frame::SessionRuns(s) = done.frame_at(sid, SystemTime::now()) else {
        panic!()
    };
    assert_eq!(
        s.summary,
        Some(Words(copy_text(
            "agentsPanel.render.summaryDone",
            &[("n", "1")]
        )))
    );
}

/// ★ 子 agent 挂着的待答请求配到运行表那一项（同会话事实那一形）；请求撤了 ⇒ 那一项不再带，变了才算变。
#[test]
fn a_run_carries_the_ask_it_is_waiting_on() {
    use crate::observe::runs::testing::seed_running;
    let book = RunBook::default();
    let sid = "s-needs";
    seed_running(&book, sid, "a", None);
    seed_running(&book, sid, "b", None);
    let ask = crate::agents::asks::Asked {
        ask: crate::agents::asks::specimen(),
        since_ms: 1,
    };
    assert_eq!(ask.ask.run.as_ref().map(|r| r.id.as_str()), Some("a"));
    assert!(book.dress_needs(sid, vec![ask.clone()]), "挂上 ⇒ 变了");
    assert!(!book.dress_needs(sid, vec![ask.clone()]), "同一份 ⇒ 没变");
    let Frame::SessionRuns(s) = book.frame_at(sid, SystemTime::now()) else {
        panic!()
    };
    let n = s.runs[0].needs.as_ref().expect("a 带 needs");
    assert_eq!(n.ask().map(|a| a.id.as_str()), Some(ask.ask.id.as_str()));
    assert_eq!(
        n.head,
        crate::observe::recognize::facts::needs_head(
            cmd_wire::sessions::asks::needs::NeedsKind::Answer,
            Some(&ask.ask.tool)
        )
    );
    assert_eq!(s.runs[1].needs, None, "b 没挂");
    assert!(book.dress_needs(sid, Vec::new()), "撤了 ⇒ 变了");
    let Frame::SessionRuns(s) = book.frame_at(sid, SystemTime::now()) else {
        panic!()
    };
    assert_eq!(s.runs[0].needs, None);
    assert!(
        !book.dress_needs("no-such", vec![ask]),
        "没有运行表的会话 ⇒ 不记"
    );
}
