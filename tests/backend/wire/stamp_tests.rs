//! 出口那一下写记录的钟面那几格：照看的那一台的时区写 `timeText` · `atMs`，重试那一行与收场通知那一行照钟面拼。
use super::*;
use crate::agents::record::{record, retry, RetryFacts};
use cmd_wire::sessions::record::{Speaker, TaskEnd, UserText};

/// 不带私有格的那一行过出口。
fn stamped(r: Record, tz: &Tz) -> Record {
    BackRecord::from(r).stamp(tz)
}

fn retry_text(r: &Record) -> Option<&str> {
    match &r.body {
        Body::Retry { text } => text.as_ref().map(|w| w.0.as_str()),
        _ => None,
    }
}

/// ★ 重试那一行由出口照后端的行里那几格（原因 · 次数）与看的那一台的钟面写；造记录那一下不写，线上那一形里没有那几格。
#[test]
fn stamp_writes_the_retry_line_from_the_back_facts() {
    let facts = RetryFacts {
        reason: crate::agents::ApiReason::Overloaded,
        attempt: Some(2),
        max: Some(10),
    };
    let back = retry(
        "fake".into(),
        "r1".into(),
        Some("2026-01-01T06:02:00.000Z".into()),
        facts,
    );
    assert_eq!(retry_text(&back.rec), None, "造记录那一下不写那一行");
    let out = back.stamp(&Tz::named("Asia/Shanghai").unwrap());
    assert_eq!(
        retry_text(&out).map(str::to_string),
        Some(retry_line(facts.reason, facts.attempt, facts.max, "14:02"))
    );
}

/// ★ 不带私有格、那一行已写好的重试那一条（线上那一形包成后端的行）过出口：那一行原样，不再写一遍。
#[test]
fn a_retry_line_already_written_passes_the_exit_as_is() {
    let mut made = record(
        "fake".into(),
        "r2".into(),
        Some("2026-01-01T06:02:00.000Z".into()),
        Body::Retry { text: None },
    );
    made.body = Body::Retry {
        text: Some(Words("那边写好的一行".into())),
    };
    let out = stamped(made, &Tz::named("Asia/Shanghai").unwrap());
    assert_eq!(retry_text(&out), Some("那边写好的一行"));
}

fn said(at: &str) -> Record {
    record(
        "claude".into(),
        "s1".into(),
        Some(at.into()),
        Body::Said {
            who: UserText {
                speaker: Speaker::Human,
                text: "x".into(),
                parts: Vec::new(),
            },
            blocks: Vec::new(),
            results: std::collections::BTreeMap::new(),
            cwd: None,
            attachments: Vec::new(),
        },
    )
}

/// ★ 钟面按看的那一台的时区写（同一份记录给不同时区的人各写各的）；`at` 解不出 ⇒ 两格都不上线。
#[test]
fn the_clock_face_is_written_for_the_viewers_zone() {
    let ts = "2026-10-07T20:30:15.123Z";
    let made = said(ts);
    assert!(
        made.time_text.is_none() && made.at_ms.is_none(),
        "造记录那一下不写钟面"
    );
    let r = stamped(made.clone(), &Tz::named("Asia/Shanghai").unwrap());
    assert_eq!(r.time_text.as_ref().map(|w| w.0.as_str()), Some("04:30"));
    assert_eq!(r.at_ms, parse_iso8601_ms(ts));
    assert!(r.at_ms.is_some());
    let r = stamped(made, &Tz::default());
    assert_eq!(r.time_text.as_ref().map(|w| w.0.as_str()), Some("20:30"));

    let bad = stamped(said("soon"), &Tz::named("Asia/Shanghai").unwrap());
    assert!(
        bad.time_text.is_none() && bad.at_ms.is_none(),
        "解不出 ⇒ 不上线"
    );
}

/// ★ 收场通知那一行的字由出口写（照看的那一台的时区写钟面）：后台任务 · 做的那件事 · 怎么收场 · 几点；界面照抄。
#[test]
fn stamp_writes_the_notice_row() {
    let notice = |summary: Option<&str>, end: Option<TaskEnd>| {
        record(
            "claude".into(),
            "n1".into(),
            Some("2026-01-01T06:02:00.000Z".into()),
            Body::Said {
                who: UserText {
                    speaker: Speaker::TaskNotification {
                        task_id: Some("b7".into()),
                        status: None,
                        summary: summary.map(str::to_string),
                        tool_use_id: None,
                        end,
                        row: None,
                    },
                    text: String::new(),
                    parts: Vec::new(),
                },
                blocks: Vec::new(),
                results: std::collections::BTreeMap::new(),
                cwd: None,
                attachments: Vec::new(),
            },
        )
    };
    let row = |r: Record| match stamped(r, &Tz::named("Asia/Shanghai").unwrap()).body {
        Body::Said { who, .. } => match who.speaker {
            Speaker::TaskNotification { row, .. } => row.map(|w| w.0),
            _ => unreachable!(),
        },
        _ => unreachable!(),
    };
    let want = |what: &str, state: &str| {
        copy_core::copy_text(
            "speaker.notice.row",
            &[
                ("what", what),
                ("state", &copy_core::copy_text(state, &[])),
                ("time", "14:02"),
            ],
        )
    };
    assert_eq!(
        row(notice(Some("扫目录"), Some(TaskEnd::Stopped))),
        Some(want("扫目录", "runs.state.stopped"))
    );
    assert_eq!(
        row(notice(Some("扫目录"), Some(TaskEnd::Failed))),
        Some(want("扫目录", "runs.state.failed"))
    );
    assert_eq!(
        row(notice(None, Some(TaskEnd::Done))),
        Some(want("b7", "runs.state.done")),
        "没有摘要 ⇒ 写任务号"
    );
}

/// ★ 压缩摘要的标题由出口写：字数照显示的正文按字数（不按字节 · UTF-16），每三位一个逗号；字数不另成一格上线。
#[test]
fn stamp_writes_the_compact_title_from_the_shown_text() {
    let r = record(
        "claude".into(),
        "c1".into(),
        Some("2026-01-01T06:02:00.000Z".into()),
        Body::Said {
            who: UserText {
                speaker: Speaker::CompactSummary { title_text: None },
                text: "字".repeat(1234),
                parts: Vec::new(),
            },
            blocks: Vec::new(),
            results: std::collections::BTreeMap::new(),
            cwd: None,
            attachments: Vec::new(),
        },
    );
    let Body::Said { who, .. } = stamped(r, &Tz::named("Asia/Shanghai").unwrap()).body else {
        unreachable!()
    };
    assert_eq!(
        serde_json::to_value(&who.speaker).unwrap(),
        serde_json::json!({
            "kind": "compactSummary",
            "titleText": copy_core::copy_text("compact.summary.title", &[("n", "1,234"), ("time", "14:02")]),
        })
    );
}

/// ★ 别台的会话三帧收下那一刻换成本机起点：那台的钟与本机差多少都一样，`clock.from` · `needs.sinceMs` 各 ＝ 收到那一刻 −（`sentAt` − 它）、
/// `sentAt` 去掉 ⇒ 存下之后隔多久再交出去（新连接的整本 · 壳 F5 重放），已等 ＝ 发出那一刻已等的 ＋ 收到至今走过的，不少那一截。
/// 不带 `sentAt` 的（本机那一台的 · 已换过的）· 不带脸的帧原样。
#[test]
fn a_received_face_frame_is_rebased_onto_this_clock() {
    use crate::wire::{
        Life, NameFace, NameFaceExt as _, SessionFace, SessionFaceExt as _, SessionLeft,
        SessionPrimed, SessionStatus,
    };
    use cmd_wire::frame::{Clock, Frame};
    // 那台：从它的钟 1_000 起等批准，发出那一帧时已等 60s；本机的钟跟那台差得远（收到那一刻 5_000_000）。
    let mut face = SessionFace::of(Life::Live {
        activity: None,
        host: None,
    });
    face.clock = Some(Clock {
        text: Words("{dur}".into()),
        from: 1_000,
    });
    let mut needs = crate::test_support::waiting_needs(false);
    needs.since_ms = Some(1_000);
    face.needs = Some(needs);
    face.sent_at = Some(61_000);
    let got = 5_000_000;
    let status = |face: SessionFace| {
        Frame::<()>::SessionStatus(SessionStatus {
            sid: "s".into(),
            face,
            name_face: NameFace::of_parts("l".into(), "t".into()),
            path: None,
        })
    };
    let face_of = |f: Frame<()>| match f {
        Frame::SessionStatus(x) => x.face,
        Frame::SessionLeft(x) => x.face,
        other => panic!("{other:?}"),
    };
    let after = face_of(status(face.clone()).received_at(got));
    assert_eq!(after.sent_at, None, "存下的脸不带那台发出那一刻");
    let from = after.clock.as_ref().map(|c| c.from);
    assert_eq!(
        from,
        Some(got - 60_000),
        "起点换成本机的：收到那一刻往前推发出那一刻已等的"
    );
    assert_eq!(
        after.needs.as_ref().and_then(|n| n.since_ms),
        Some(got - 60_000)
    );
    // 30 分钟后重放：已等 ＝ 60s ＋ 30m，不从收到那一刻重走。
    assert_eq!(got + 30 * 60_000 - from.unwrap(), 60_000 + 30 * 60_000);

    let left = Frame::<()>::SessionLeft(SessionLeft {
        sid: "s".into(),
        face: face.clone(),
    });
    assert_eq!(
        face_of(left.received_at(got)).clock.map(|c| c.from),
        Some(got - 60_000),
        "离开那一帧也换"
    );

    let mut here = face.clone();
    here.sent_at = None;
    assert_eq!(
        face_of(status(here.clone()).received_at(got)),
        here,
        "不带 sentAt 的原样"
    );
    let primed = Frame::<()>::SessionPrimed(SessionPrimed {
        sid: "s".into(),
        path: None,
        lines: None,
    });
    assert_eq!(primed.clone().received_at(got), primed, "不带脸的帧原样");
}

/// ★ 机器那一枚：别台的会话三帧收下那一下盖那台的名字（`from_machine`），线上出 `"machine"`；本机造的脸不出这一格；
/// 不带脸的帧原样。
#[test]
fn a_received_face_frame_carries_the_machine_it_came_from() {
    use crate::wire::{
        Life, NameFace, NameFaceExt as _, SessionAdded, SessionFace, SessionFaceExt as _,
        SessionLeft, SessionPrimed, SessionStatus,
    };
    use cmd_wire::frame::Frame;
    let face = SessionFace::of(Life::Live {
        activity: None,
        host: None,
    });
    assert_eq!(face.machine, None, "本机造的脸不带");
    let wire = serde_json::to_value(&face).unwrap();
    assert!(wire.get("machine").is_none(), "没有 ⇒ 不上线：{wire}");
    let name_face = || NameFace::of_parts("l".into(), "t".into());
    let status = Frame::<()>::SessionStatus(SessionStatus {
        sid: "s".into(),
        face: face.clone(),
        name_face: name_face(),
        path: None,
    });
    let left = Frame::<()>::SessionLeft(SessionLeft {
        sid: "s".into(),
        face: face.clone(),
    });
    let machine_of = |f: Frame<()>| match f {
        Frame::SessionStatus(x) => x.face.machine,
        Frame::SessionLeft(x) => x.face.machine,
        Frame::SessionAdded(x) => x.face.machine,
        other => panic!("{other:?}"),
    };
    assert_eq!(machine_of(status.from_machine("far")), Some("far".into()));
    assert_eq!(machine_of(left.from_machine("far")), Some("far".into()));
    let added = Frame::<()>::SessionAdded(SessionAdded {
        sid: "s".into(),
        agent_kind: "claude".into(),
        background: false,
        cwd: None,
        project_dir: None,
        name: None,
        path: None,
        face: face.clone(),
        name_face: name_face(),
        hidden: None,
        container: None,
        pid: 1,
    });
    let marked = added.from_machine("far");
    assert_eq!(
        serde_json::to_value(&marked).unwrap()["face"]["machine"],
        "far",
        "线上出那台的名字"
    );
    assert_eq!(machine_of(marked), Some("far".into()));
    let primed = Frame::<()>::SessionPrimed(SessionPrimed {
        sid: "s".into(),
        path: None,
        lines: None,
    });
    assert_eq!(primed.clone().from_machine("far"), primed, "不带脸的帧原样");
}

/// ★ 别台的 `history-turns` 回包收下那一刻换成本机起点：过程行右端那一截（`folds[].span`）的 `from` · `to` 各 ＝ 收到那一刻 −（`sentAt` − 它）、
/// `sentAt` 去掉 ⇒ 界面照「此刻 − from」填的用时 ＝ 那台发出那一刻已走的 ＋ 收到至今走过的，跟本机钟差多少都一样；收了尾的那一截 `to − from` 不变。
/// 没有起点的那一截 · 不带 `sentAt` 的回包（本机答的 · 已换过的）原样。
#[test]
fn a_received_turns_reply_is_rebased_onto_this_clock() {
    let reply = |sent: Option<u64>| {
        let mut v = serde_json::json!({"from": 0, "end": 9, "next": null, "turns": [
            {"at": 0, "folds": [
                {"after": "u1", "span": {"text": "{dur}", "from": 1_000, "to": 31_000}},
                {"after": "u2", "span": {"text": "{dur}", "from": 1_000, "to": null}},
                {"after": "u3", "span": {"text": "12:00", "from": null, "to": null}}
            ]},
            {"at": 5, "folds": []}
        ]});
        if let Some(s) = sent {
            v["sentAt"] = serde_json::json!(s);
        }
        v
    };
    let got = 5_000_000;
    let mut v = reply(Some(61_000));
    cmd_wire::frame::received_turns(&mut v, got);
    assert_eq!(v.get("sentAt"), None, "换过的回包不带那台发出那一刻");
    let spans = &v["turns"][0]["folds"];
    assert_eq!(spans[0]["span"]["from"], got - 60_000, "{v}");
    assert_eq!(
        spans[0]["span"]["to"],
        got - 30_000,
        "收了尾的那一截用时不变"
    );
    assert_eq!(spans[1]["span"]["from"], got - 60_000, "还在走的那一截");
    assert_eq!(spans[1]["span"]["to"], serde_json::Value::Null);
    assert_eq!(
        spans[2]["span"],
        reply(None)["turns"][0]["folds"][2]["span"],
        "没有起点的照抄"
    );

    let mut here = reply(None);
    cmd_wire::frame::received_turns(&mut here, got);
    assert_eq!(here, reply(None), "不带 sentAt 的原样");

    // `sentAt` 不是数 ⇒ 不知道那台几时发的：原样留着，不摘掉、不换。
    let mut odd = reply(None);
    odd["sentAt"] = serde_json::json!("61000");
    let want = odd.clone();
    cmd_wire::frame::received_turns(&mut odd, got);
    assert_eq!(odd, want, "sentAt 不是数的原样");

    // 不是 `history-turns` 那一形（带 `sentAt` 却没有 `turns`，如 `sessions-needs` 那一份）⇒ 不碰，`sentAt` 留给 `received_needs`。
    let mut needs = serde_json::json!({"sentAt": 61_000, "needs": [{"sinceMs": 1_000}]});
    let want = needs.clone();
    cmd_wire::frame::received_turns(&mut needs, got);
    assert_eq!(needs, want, "别的形状的回包不碰");
}

/// ★ 别台的运行表（agent 行）收下那一刻换成本机起点：每个运行的 `started_ms` · `active_ms` · 事实各截 · 说明 · 结束线的 `from` · 待答请求的
/// `sinceMs` 各 ＝ 收到那一刻 −（`sentAt` − 它）、`sentAt` 去掉；那台写好的「几点起」（`started_text`）不动。不带 `sentAt` 的原样。
#[test]
fn a_received_runs_frame_is_rebased_onto_this_clock() {
    use cmd_wire::frame::{Frame, RunEndLine, RunExplain, RunInfo, RunLine};
    let line = |from: Option<u64>| RunLine {
        text: Words("{dur}".into()),
        from,
    };
    let mut needs = crate::test_support::waiting_needs(false);
    needs.since_ms = Some(1_000);
    let run = RunInfo {
        run: "a1".into(),
        started_ms: Some(1_000),
        started_text: Some("12:00 起".into()),
        active_ms: Some(31_000),
        facts: vec![line(Some(1_000)), line(None)],
        explain: Some(RunExplain {
            line: line(Some(31_000)),
            ..Default::default()
        }),
        end: Some(RunEndLine {
            head: Words("完成".into()),
            sub: line(Some(31_000)),
        }),
        needs: Some(needs),
        ..Default::default()
    };
    let runs = |sent: Option<u64>| {
        Frame::<()>::SessionRuns(crate::wire::SessionRuns {
            sid: "s".into(),
            runs: vec![run.clone()],
            sent_at: sent,
            ..Default::default()
        })
    };
    let got = 5_000_000;
    let Frame::SessionRuns(after) = runs(Some(61_000)).received_at(got) else {
        unreachable!()
    };
    assert_eq!(after.sent_at, None, "存下的运行表不带那台发出那一刻");
    let r = &after.runs[0];
    assert_eq!(r.started_ms, Some(got - 60_000), "起点换成本机的");
    assert_eq!(r.active_ms, Some(got - 30_000));
    assert_eq!(r.facts[0].from, Some(got - 60_000));
    assert_eq!(r.facts[1].from, None, "没有起点的照抄");
    assert_eq!(r.explain.as_ref().unwrap().line.from, Some(got - 30_000));
    assert_eq!(r.end.as_ref().unwrap().sub.from, Some(got - 30_000));
    assert_eq!(
        r.needs.as_ref().and_then(|n| n.since_ms),
        Some(got - 60_000)
    );
    assert_eq!(r.started_text, run.started_text, "那台写好的钟面不动");
    assert_eq!(
        runs(None).received_at(got),
        runs(None),
        "不带 sentAt 的原样"
    );
}

// ═══ 机检：换算式只一份（`cmd_wire::frame::here_of`），桌面界面与手机 Kotlin 不另写 ═════════════════════════

/// 一段源码里自己换起点的那几行（行号 · 那一行）：叫 `localFrom` · `hereOf`（原先两端各写的那一份），或 `sentAt` 进了加减。
/// 注释不算：先经共享剥法 `guard_core::strip_comment_lines` 剥掉（行数不变，行号照原文）。
fn formula_hits(src: &str) -> Vec<(usize, String)> {
    let arith = |line: &str| {
        let s: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        let b = s.as_bytes();
        s.match_indices("sentAt").any(|(i, _)| {
            // 后面跳过 `!!` · `!` · `)`，以及 `?:` / `??` 带的缺省值（`(sentAt ?: 0) - t`）。
            let mut k = i + 6;
            loop {
                match b.get(k) {
                    Some(b'!' | b')') => k += 1,
                    Some(b'?') if matches!(b.get(k + 1), Some(b':' | b'?')) => {
                        k += 2;
                        while b
                            .get(k)
                            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'.')
                        {
                            k += 1;
                        }
                    }
                    _ => break,
                }
            }
            let after = b.get(k).copied();
            let mut j = i;
            while j > 0 && (b[j - 1].is_ascii_alphanumeric() || b"_.?!(".contains(&b[j - 1])) {
                j -= 1;
            }
            let before = j.checked_sub(1).map(|k| b[k]);
            let method = s[k..].starts_with("?.minus(")
                || s[k..].starts_with(".minus(")
                || s[k..].starts_with("?.plus(")
                || s[k..].starts_with(".plus(");
            method
                || matches!(after, Some(b'-' | b'+')) && b.get(k + 1) != Some(&b'>')
                || matches!(before, Some(b'-' | b'+'))
        })
    };
    guard_core::strip_comment_lines(src)
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("localFrom") || l.contains("hereOf") || arith(l))
        .map(|(n, l)| (n + 1, l.trim().to_string()))
        .collect()
}

/// 判据自己会红：原先两端那两份换算式（桌面 `localFrom` · 手机 `hereOf`）照样认得出。
#[test]
fn the_formula_scan_knows_the_old_twins() {
    let ts = "export function localFrom(sentAt: number, from: number, receivedAt: number): number {\n  return receivedAt - (sentAt - from);\n}";
    assert_eq!(formula_hits(ts).len(), 2, "{:?}", formula_hits(ts));
    let kt = "fun hereOf(\n    t: Long,\n): Long = receivedAt - (sentAt - t)";
    assert_eq!(formula_hits(kt).len(), 2, "{:?}", formula_hits(kt));
    assert_eq!(formula_hits("const x = now - page.sentAt;").len(), 1);
    for twin in [
        "val x = at - (page.sentAt!! - t)",
        "const x = at - (f.sentAt! - from);",
        "val x = (page.sentAt ?: 0) - t",
        "const x = (b.sentAt ?? 0) - from;",
        "val x = page.sentAt?.minus(t)",
    ] {
        assert_eq!(formula_hits(twin).len(), 1, "认得出：{twin}");
    }
    assert!(
        formula_hits("if (JSON.stringify({ ...was, sentAt: undefined }) === y) return;").is_empty()
    );
    for comment in [
        "/*\n * 起点 x = now - (page.sentAt - t)\n */",
        "// x = now - page.sentAt",
        "const y = 1; // x = now - page.sentAt",
    ] {
        assert!(formula_hits(comment).is_empty(), "注释不算：{comment}");
    }
}

/// ★ 换成本机起点只住 `cmd_wire::frame`（后端与手机核心收下那一刻换）：桌面界面的 TS 与手机的 Kotlin 生产代码里没有换算式。
#[test]
fn neither_ui_rebases_a_far_moment_itself() {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    while !root.join("src/frontend/ui").is_dir() {
        assert!(root.pop(), "找不到仓根");
    }
    let ui = guard_core::scan_tree!(&root.join("src/frontend/ui"), &["ts", "tsx"]);
    let mobile = guard_core::scan_tree!(&root.join("src/mobile"), &["kt"]);
    let all = ui
        .iter()
        .map(|f| (f, false))
        .chain(mobile.iter().map(|f| (f, true)));
    let mut hits = Vec::new();
    for ((p, src), is_mobile) in all {
        let rel_path = p.strip_prefix(&root).unwrap();
        let dirs: Vec<&std::ffi::OsStr> = rel_path
            .parent()
            .into_iter()
            .flat_map(|d| d.iter())
            .collect();
        let has_dir = |name: &str| dirs.iter().any(|d| *d == name);
        // 手机只看生产源（`src/main` 底下）；构建产物（`build` · `.gradle`）与生成物（`generated` · `gen`）不算
        let main_src = dirs.windows(2).any(|w| w[0] == "src" && w[1] == "main");
        if is_mobile && (!main_src || has_dir("build") || has_dir(".gradle"))
            || has_dir("generated")
            || has_dir("gen")
        {
            continue;
        }
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        hits.extend(
            formula_hits(&src)
                .into_iter()
                .map(|(n, l)| format!("{rel}:{n}: {l}")),
        );
    }
    assert!(
        hits.is_empty(),
        "界面里自己换起点（该在收下那一侧经 cmd_wire::frame 换）：\n{}",
        hits.join("\n")
    );
}
