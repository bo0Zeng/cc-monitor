//! 帧的线上形：金样（后端序列化器写的那几份）每一行按这里的类型解得开、重写逐字节相同；`line` 帧的记录那一格另两种解法各解一遍（按手机核心 `record::OrUnread` 解的那一种由手机核心的判据管）。

use super::*;

/// 后端那两份会话流金样（仓根相对）：每种帧全格 · 最少格各一行，以及一段真适配层产出的流。
const GOLDENS: [&str; 2] = [
    "tests/__fixtures__/session-stream.golden.jsonl",
    "tests/__fixtures__/codex-session-stream.golden.jsonl",
];

fn golden(rel: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读 {}：{e}", path.display()))
}

fn lines() -> Vec<(String, String)> {
    GOLDENS
        .iter()
        .flat_map(|g| {
            golden(g)
                .lines()
                .map(|l| (g.to_string(), l.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// 解开再写回，与原行逐字节相同（记录那一格是 `R`）。
fn same_bytes<R>(rel: &str, line: &str)
where
    R: Serialize + for<'de> Deserialize<'de>,
{
    let f: Frame<R> = decode(line).unwrap_or_else(|e| panic!("{rel} 这一行解不开（{e}）：{line}"));
    let back = serde_json::to_string(&f).unwrap();
    assert_eq!(back, line, "{rel} 这一行解开再写回变了");
}

#[test]
fn every_golden_line_decodes_and_writes_back_byte_for_byte() {
    let all = lines();
    let kinds: std::collections::BTreeSet<String> = all
        .iter()
        .map(|(_, l)| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    // 正控：会话流金样每种帧都有（新加一种帧、金样没补，后端那条判据先红）。
    assert!(kinds.contains("hello") && kinds.contains("terminal_follow_end"));
    for (rel, line) in &all {
        same_bytes::<crate::sessions::record::Record>(rel, line);
    }
}

#[test]
fn the_line_frames_decode_with_each_record_reading() {
    let line_frames: Vec<(String, String)> = lines()
        .into_iter()
        .filter(|(_, l)| l.starts_with(r#"{"kind":"line","#))
        .collect();
    assert!(
        line_frames.iter().any(|(_, l)| l.contains(r#""record":"#))
            && line_frames.iter().any(|(_, l)| !l.contains(r#""record":"#)),
        "金样里要有带记录与不带记录的 line 帧各一行"
    );
    for (rel, line) in &line_frames {
        same_bytes::<Box<serde_json::value::RawValue>>(rel, line);
        // 记录当一团 JSON 值：解得开，值相等（值的键序是字典序，字节不比）。
        let f: Frame<serde_json::Value> = decode(line).unwrap();
        assert_eq!(
            serde_json::to_value(&f).unwrap(),
            serde_json::from_str::<serde_json::Value>(line).unwrap(),
            "{rel} 这一行按 JSON 值解开再写回变了"
        );
    }
}

#[test]
fn a_record_that_does_not_read_is_refused_as_a_record_and_passed_through_raw() {
    let line = r#"{"kind":"line","session_id":"s","path":"/p","seq":1,"record":{"agent":"a","id":"x","t":"later"},"byte_offset":9}"#;
    assert!(decode::<crate::sessions::record::Record>(line).is_err());
    // 原文照转那一种：记录那一格逐字不动（按记录解不开 ⇒ 认不出那一条，那一读法住 `face_core::record`）。
    let Frame::Line(l) = decode::<Box<serde_json::value::RawValue>>(line).unwrap() else {
        panic!("不是 line 帧");
    };
    assert_eq!(
        l.record.unwrap().get(),
        r#"{"agent":"a","id":"x","t":"later"}"#
    );
}

#[test]
fn the_kind_need_not_come_first() {
    let line =
        r#"{"session_id":"s","path":"/p","seq":1,"kind":"line","record":{"x":1},"byte_offset":9}"#;
    let Frame::Line(l) = decode::<Box<serde_json::value::RawValue>>(line).unwrap() else {
        panic!("不是 line 帧");
    };
    assert_eq!(l.record.unwrap().get(), r#"{"x":1}"#);
    let line = r#"{"id":"q","kind":"cancelled"}"#;
    assert!(matches!(
        decode::<serde_json::Value>(line).unwrap(),
        Frame::Cancelled(_)
    ));
}

/// 帧表就是类型说的：每种帧结构现算指纹，跟 `frame_shapes.rs` 比；不一样 ⇒ 重写那份、红（提交新的那一份）。
/// 表里的 kind 与金样里出现的 kind（后端序列化器写的，异源）两向相等。
#[test]
fn the_frames_table_is_what_the_types_say() {
    let mut rows: Vec<(&str, String)> = gated_tys()
        .iter()
        .map(|(k, ty)| (*k, crate::fingerprint::of_ty(ty)))
        .collect();
    rows.sort();
    let table: std::collections::BTreeSet<String> =
        rows.iter().map(|(k, _)| k.to_string()).collect();
    let mut seen: std::collections::BTreeSet<String> = lines()
        .iter()
        .map(|(_, l)| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert!(seen.remove("hello"), "金样里没有 hello —— 本条在空转");
    assert_eq!(table, seen, "帧表的 kind 与金样里的 kind 对不上");
    let body: String = rows
        .iter()
        .map(|(k, h)| format!("    (\"{k}\", \"{h}\"),\n"))
        .collect();
    let want = format!(
        "//! 每种帧（`hello` 除外）的形状指纹：那种帧结构的 TS 声明连同它引到的每个类型，FNV-1a 32 位，8 位十六进制（[`crate::fingerprint`]）。\n\
//! 🔴 由判据 `frame::tests::the_frames_table_is_what_the_types_say` 从类型现算写出（不一致就重写这份并红）：别手改。\n\
\n\
/// `(kind, 形状指纹)`，按 kind 排。\n\
pub const FRAMES: &[(&str, &str)] = &[\n{body}];\n"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/frame_shapes.rs");
    let got = std::fs::read_to_string(&path).unwrap_or_default();
    if got != want {
        std::fs::write(&path, &want).unwrap();
        panic!(
            "`src/common/cmd-wire/src/frame_shapes.rs` 跟类型对不上，已按类型重写：提交新的那一份"
        );
    }
}

/// 记录那一格不进 `line` 的指纹：换一种记录读法（原文 · 认不出那一条）指纹不变。
#[test]
fn the_line_fingerprint_does_not_cover_the_record() {
    let line = crate::fingerprint::of_ty(&crate::fingerprint::ty_of::<Line<OpaqueRecord>>());
    let with_record = crate::fingerprint::of_ty(&crate::fingerprint::ty_of::<Line<Record>>());
    assert_ne!(line, with_record, "正控：带记录算出来该不一样");
    assert!(crate::frame_shapes::FRAMES.contains(&("line", line.as_str())));
}

/// `changed` 的体按主题有类型：体换了形（少一格 · 多一格 · 换了型）⇒ 整帧解不开（两端契约对不上，当场报），
/// 不是交下去由各读口各自猜。
#[test]
fn a_changed_body_off_its_topics_shape_does_not_decode() {
    let ok = r#"{"kind":"changed","topic":"plan","key":"/w","rev":"r","body":{"needs":2}}"#;
    match decode::<Record>(ok) {
        Ok(Frame::Changed(Changed::Plan { key, rev, body })) => assert_eq!(
            (key.as_str(), rev.as_deref(), body.map(|b| b.needs)),
            ("/w", Some("r"), Some(2))
        ),
        other => panic!("{other:?}"),
    }
    for bad in [
        // 少了 `needs`
        r#"{"kind":"changed","topic":"plan","key":"/w","rev":"r","body":{}}"#,
        // 换了型
        r#"{"kind":"changed","topic":"plan","key":"/w","rev":"r","body":{"needs":"2"}}"#,
        // 多一格
        r#"{"kind":"changed","topic":"plan","key":"/w","rev":"r","body":{"needs":2,"x":1}}"#,
        // 别的主题的体
        r#"{"kind":"changed","topic":"session_hidden","key":"s1","body":{"needs":2}}"#,
        r#"{"kind":"changed","topic":"tasks","key":"s1","body":{"tasks":[{"id":"1"}]}}"#,
        r#"{"kind":"changed","topic":"login","key":"j1","body":{"state":"gone"}}"#,
        // 不带体的主题带了体
        r#"{"kind":"changed","topic":"accounts","body":{}}"#,
    ] {
        assert!(decode::<Record>(bad).is_err(), "该解不开：{bad}");
    }
    // 不带体（超了上限 · 断线补报）照样解得开
    assert!(decode::<Record>(r#"{"kind":"changed","topic":"plan","key":"/w"}"#).is_ok());
    assert!(decode::<Record>(r#"{"kind":"changed","topic":"accounts"}"#).is_ok());
}

/// 本机后端转来的别台那一行：三形各一行字面，`machine` 说是哪一台；那一行原样是个字符串（不建树、不改一个字节）。
#[test]
fn a_relayed_frame_has_three_shapes() {
    let inner = r#"{"kind":"hello","build_id":"b"}"#;
    let cases = [
        (
            Relayed::Line {
                machine: "devbox".into(),
                line: inner.into(),
            },
            r#"{"kind":"relayed","what":"line","machine":"devbox","line":"{\"kind\":\"hello\",\"build_id\":\"b\"}"}"#,
        ),
        (
            Relayed::Gap {
                machine: "devbox".into(),
            },
            r#"{"kind":"relayed","what":"gap","machine":"devbox"}"#,
        ),
        (
            Relayed::Ended {
                machine: "devbox".into(),
            },
            r#"{"kind":"relayed","what":"ended","machine":"devbox"}"#,
        ),
    ];
    for (r, want) in cases {
        let f: Frame = Frame::Relayed(r.clone());
        assert_eq!(serde_json::to_string(&f).unwrap(), want);
        match decode::<Record>(want).unwrap() {
            Frame::Relayed(back) => {
                assert_eq!(back, r);
                assert_eq!(back.machine(), "devbox");
            }
            other => panic!("{other:?}"),
        }
    }
}

/// hello 带这份后端是哪一版（`version`）；没带也解得开（说不出是哪一版）。
#[test]
fn a_hello_says_its_version() {
    let h: Hello =
        serde_json::from_str(r#"{"build_id":"b","host_arch":"x86_64","version":"4.2.0"}"#).unwrap();
    assert_eq!(h.version.as_deref(), Some("4.2.0"));
    let h: Hello = serde_json::from_str(r#"{"build_id":"b","host_arch":"x86_64"}"#).unwrap();
    assert_eq!(h.version, None);
}

// ═══ 换成本机起点：同一组样例（`here_samples.json`，手机核心的判据读同一份）═══════════════════════════

/// 一条样例：那台答出那一刻 · 那台的一个时刻 · 本机收到那一刻 · 换出的本机起点。
struct Sample {
    name: String,
    sent: u64,
    from: u64,
    got: u64,
    local: u64,
}

fn samples() -> Vec<Sample> {
    let v: Value = serde_json::from_str(include_str!("here_samples.json")).unwrap();
    v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| Sample {
            name: c["name"].as_str().unwrap().to_string(),
            sent: c["sentAt"].as_u64().unwrap(),
            from: c["from"].as_u64().unwrap(),
            got: c["receivedAt"].as_u64().unwrap(),
            local: c["local"].as_u64().unwrap(),
        })
        .collect()
}

/// 金样里头一行带会走的那一截的 `session_status`（脸）与头一行带待答请求的 `session_runs`（运行表），解成一团 JSON。
fn golden_frame(kind: &str, has: &str) -> Value {
    lines()
        .into_iter()
        .map(|(_, l)| serde_json::from_str::<Value>(&l).unwrap())
        .find(|v| v["kind"] == kind && v.to_string().contains(has))
        .unwrap_or_else(|| panic!("金样里没有带 {has} 的 {kind}"))
}

/// ★ 式子：那台的钟快一小时 · 慢一小时 · 一样，换出的本机起点都是收到那一刻往前推「发出那一刻已等的」。
#[test]
fn here_of_puts_a_far_moment_onto_this_clock() {
    for s in samples() {
        assert_eq!(here_of(s.from, s.sent, s.got), s.local, "{}", s.name);
    }
}

/// ★ 会话三帧的脸（`clock.from` · `needs.sinceMs`）与运行表（起点 · 各截 · 待答请求）收下就换成本机起点、`sentAt` 去掉；不带 `sentAt` 的原样。
#[test]
fn a_received_frame_is_rebased_onto_this_clock() {
    let needs = golden_frame("session_runs", "\"needs\"")["runs"][0]["needs"].clone();
    for s in samples() {
        let mut v = golden_frame("session_status", "\"clock\"");
        v["face"]["clock"]["from"] = s.from.into();
        v["face"]["needs"] = needs.clone();
        v["face"]["needs"]["sinceMs"] = s.from.into();
        v["face"]["sentAt"] = s.sent.into();
        let f: Frame<Value> = decode(&v.to_string()).unwrap();
        let Frame::SessionStatus(x) = f.received_at(s.got) else {
            unreachable!()
        };
        assert_eq!(x.face.sent_at, None, "{}", s.name);
        assert_eq!(x.face.clock.map(|c| c.from), Some(s.local), "{}", s.name);
        assert_eq!(
            x.face.needs.and_then(|n| n.since_ms),
            Some(s.local),
            "{}",
            s.name
        );

        let mut r = golden_frame("session_runs", "\"needs\"");
        r["sentAt"] = s.sent.into();
        r["runs"][0]["started_ms"] = s.from.into();
        r["runs"][0]["active_ms"] = s.from.into();
        r["runs"][0]["facts"][0]["from"] = s.from.into();
        r["runs"][0]["explain"]["line"]["from"] = s.from.into();
        r["runs"][0]["end"]["sub"]["from"] = s.from.into();
        r["runs"][0]["needs"]["sinceMs"] = s.from.into();
        let f: Frame<Value> = decode(&r.to_string()).unwrap();
        let Frame::SessionRuns(x) = f.received_at(s.got) else {
            unreachable!()
        };
        assert_eq!(x.sent_at, None, "{}", s.name);
        let run = &x.runs[0];
        assert_eq!(run.started_ms, Some(s.local), "{}", s.name);
        assert_eq!(run.active_ms, Some(s.local), "{}", s.name);
        assert_eq!(run.facts[0].from, Some(s.local), "{}", s.name);
        assert_eq!(run.facts[1].from, None, "没有起点的照抄：{}", s.name);
        assert_eq!(
            run.explain.as_ref().unwrap().line.from,
            Some(s.local),
            "{}",
            s.name
        );
        assert_eq!(
            run.end.as_ref().unwrap().sub.from,
            Some(s.local),
            "{}",
            s.name
        );
        assert_eq!(
            run.started_text.as_deref(),
            Some("00:00 起"),
            "那台写好的钟面不动：{}",
            s.name
        );
        assert_eq!(
            x.runs[0].needs.as_ref().and_then(|n| n.since_ms),
            Some(s.local),
            "{}",
            s.name
        );
    }
    let plain: Frame<Value> =
        decode(&golden_frame("session_status", "\"clock\"").to_string()).unwrap();
    assert_eq!(plain.clone().received_at(1), plain, "不带 sentAt 的原样");
}

/// ★ 脸上的收场那一格（`askEnd`，同会话事实那一形）：带着的解得开、收下换起点那一下原样留着、写回逐字段相同；缺 ⇒ 解成没有、写回也不出。
#[test]
fn a_face_carries_how_the_last_ask_ended() {
    let end = serde_json::json!({"id": "ask-1", "said": "已有人答过", "stays": true});
    let mut v = golden_frame("session_status", "\"clock\"");
    v["face"]["askEnd"] = end.clone();
    v["face"]["sentAt"] = 5.into();
    let f: Frame<Value> = decode(&v.to_string()).unwrap();
    let Frame::SessionStatus(x) = f.received_at(9) else {
        unreachable!()
    };
    let got = x.face.ask_end.clone().expect("解得开");
    assert_eq!(
        (got.id.as_str(), got.said.0.as_str(), got.stays),
        ("ask-1", "已有人答过", true)
    );
    assert_eq!(
        serde_json::to_value(&x.face).unwrap()["askEnd"],
        end,
        "写回同一形"
    );

    let plain: Frame<Value> =
        decode(&golden_frame("session_status", "\"clock\"").to_string()).unwrap();
    let Frame::SessionStatus(p) = plain else {
        unreachable!()
    };
    assert_eq!(p.face.ask_end, None, "缺 ⇒ 没有");
    assert!(
        serde_json::to_value(&p.face)
            .unwrap()
            .get("askEnd")
            .is_none(),
        "没有 ⇒ 不出"
    );
}

/// ★ `history-turns` 回包：过程行那一截的 `from` 换成本机起点、`sentAt` 去掉；别的形状（带 `sentAt` 没有 `turns`）不碰。
#[test]
fn a_received_turns_reply_is_rebased_onto_this_clock() {
    for s in samples() {
        let mut v = serde_json::json!({"turns": [{"at": 0, "folds": [
            {"after": "u1", "span": {"text": "{dur}", "from": s.from, "to": null}}
        ]}], "sentAt": s.sent});
        received_turns(&mut v, s.got);
        assert_eq!(v.get("sentAt"), None, "{}", s.name);
        assert_eq!(
            v["turns"][0]["folds"][0]["span"]["from"], s.local,
            "{}",
            s.name
        );
    }
    let mut other = serde_json::json!({"sentAt": 5, "items": []});
    let want = other.clone();
    received_turns(&mut other, 9);
    assert_eq!(other, want, "别的形状不碰");
}

/// ★ `sessions-needs` 回包：在等的会话那几项的 `needs.sinceMs` 换成本机起点、`sentAt` 去掉；不带 `sentAt` 的原样。
#[test]
fn a_received_needs_list_is_rebased_onto_this_clock() {
    use crate::sessions::asks::needs::{NeedsItem, NeedsList};
    let golden: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../tests/__fixtures__/wire-replies.golden.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let list: NeedsList =
        serde_json::from_str(golden["cases"]["sessions-needs"]["rust"].as_str().unwrap()).unwrap();
    let since = |l: &NeedsList| match &l.items[0] {
        NeedsItem::Session { session, .. } => session.needs.since_ms,
        other => panic!("{other:?}"),
    };
    for s in samples() {
        let mut l = list.clone();
        l.sent_at = Some(s.sent);
        if let NeedsItem::Session { session, .. } = &mut l.items[0] {
            session.needs.since_ms = Some(s.from);
        }
        received_needs(&mut l, s.got);
        assert_eq!(l.sent_at, None, "{}", s.name);
        assert_eq!(since(&l), Some(s.local), "{}", s.name);
    }
    let mut here = list.clone();
    here.sent_at = None;
    let want = here.clone();
    received_needs(&mut here, 9);
    assert_eq!(here, want, "不带 sentAt 的原样");
}
