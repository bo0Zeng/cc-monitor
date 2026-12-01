//! 只读查询帧面宿主的判据。
//!
//! 夹具只造**结构**（目录名、行数、字节边界），行内容是占位的最小 JSON —— 不采任何真会话正文。

use super::test_support::{answer_at, FAMILY};
use super::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let d = test_home::scratch(tag);
    std::fs::create_dir_all(d.join("projects")).unwrap();
    d
}

/// 一份会话：`n` 行最小 JSON（结构占位），外加可选的 torn 残尾。
fn session(home: &Path, proj: &str, sid: &str, n: usize, torn: bool) -> PathBuf {
    let dir = home.join("projects").join(proj);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{sid}.jsonl"));
    let mut body = String::new();
    for i in 0..n {
        body.push_str(&format!("{{\"i\":{i}}}\n"));
    }
    if torn {
        body.push_str("{\"torn\":");
    }
    std::fs::write(&p, body).unwrap();
    p
}

/// ★ 两向相等：`commands_in(FEATURES)` 里把活交给本宿主的命令 == [`FAMILY`]。
///
/// 左边从命令表各族的**生产段源码**切 `CommandSpec {` 块数出来（异源：不读本文件的任何常量）。
#[test]
fn the_registry_hands_exactly_the_eight_to_this_host() {
    let families = guard_core::addr::backend_registry_sources();
    let mut got: Vec<String> = families
        .iter()
        .flat_map(|(_, prod)| prod.split("CommandSpec {").skip(1))
        // 块截到它后面紧跟的 typed 那一行为止（那一行不是这一块的）。
        .map(|blk| blk.split("typed::").next().unwrap_or(blk))
        .filter(|blk| blk.contains("read_face::answer"))
        .filter_map(|blk| {
            let at = blk.find("name: \"")? + "name: \"".len();
            Some(blk[at..].split('"').next()?.to_string())
        })
        .collect();
    // 读一份会话记录的那几条（`faces/sessions/history/history_face.rs`）与账号那几条（本宿主）成了 typed：名字从那个类型的 `impl Command` 里 `const NAME` 读。
    for (module, face) in [
        (
            "::faces::sessions::history::history_face::",
            include_str!("../../../../../src/backend/faces/sessions/history/history_face.rs"),
        ),
        (
            "::faces::sessions::record::read_face::",
            include_str!("../../../../../src/backend/faces/sessions/record/read_face.rs"),
        ),
    ] {
        for (_, prod) in &families {
            for (at, _) in prod.match_indices(module) {
                let rest = &prod[at + module.len()..];
                // 只认 typed 那一行（`…::read_face::类型>`）；还交给 `read_face::answer` 的那几块上面数过了。
                if !rest.starts_with(|c: char| c.is_ascii_uppercase()) {
                    continue;
                }
                let ty = &rest[..rest.find('>').expect("typed 那一行没收尾")];
                // 这几条与本族同住一个模块、不读会话也不读账号（诊断那三条 · 各台需手动清单的纯计算合并），不在本族里。
                if ["BackendLog", "DriftReportCmd", "NeedsMergeCmd"].contains(&ty) {
                    continue;
                }
                // 名字照那一块读（字面量 `const NAME` 或 `by_call!` 那一形，`guard_core::typed_command_name` 一处读）。
                got.push(
                    guard_core::typed_command_name(face, ty)
                        .unwrap_or_else(|| panic!("`{module}` 里没有 `impl Command for {ty}`")),
                );
            }
        }
    }
    got.sort();
    let mut want: Vec<String> = FAMILY.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(
        got, want,
        "交给 `read_face::answer` 的帧命令与要求点名的那几条不相等"
    );
    // 那八条也都真在 `hello.commands` 里：读命令表 ⇒ 挂主 crate（`on_upper_tests`）。
}

/// ★ 本宿主对八条**每一条**都有自己的臂（不是落进兜底那句「本族不认识」）；兜底对别的名字成立（正控）。
#[test]
fn every_member_has_its_own_arm_and_strangers_do_not() {
    let home = scratch("arms");
    for n in FAMILY {
        let (r, diag) = crate::common::contract::tests::diag(|| {
            answer_at(&home, n, &serde_json::json!({}), &Default::default())
        });
        if r.is_err() {
            assert!(
                !diag.contains("has no command"),
                "`{n}` 落进了兜底臂：{diag}"
            );
        }
    }
    let (r, diag) = crate::common::contract::tests::diag(|| {
        answer_at(
            &home,
            "history-nope",
            &serde_json::json!({}),
            &Default::default(),
        )
    });
    match r {
        Err(e) => {
            assert!(
                e.code.as_deref() == Some("bad_args") && diag.contains("has no command"),
                "{:?}: {diag}",
                e.code
            )
        }
        Ok(v) => panic!("陌生命令被答了：{v}"),
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 分页读：拼起来**逐字节**等于原文件（含 torn 残尾）；非末页都切在行尾；续点单调。
#[test]
fn paged_read_reassembles_the_file_byte_for_byte() {
    let home = scratch("pages");
    let p = session(&home, "-p", "s1", 50, true);
    let want = std::fs::read(&p).unwrap();
    let path = p.to_string_lossy().into_owned();
    let mut got: Vec<u8> = Vec::new();
    let mut off = 0u64;
    let mut pages = 0;
    loop {
        let pg = crate::observe::query::body::read_page(&home, &path, off, None, 37, 1 << 20)
            .expect("读页");
        assert_eq!(
            pg.next,
            off + pg.bytes.len() as u64,
            "续点必须恰好推进这一页的字节数"
        );
        if !pg.eof {
            assert_eq!(pg.bytes.last(), Some(&b'\n'), "非末页必须切在行尾");
        }
        got.extend_from_slice(&pg.bytes);
        off = pg.next;
        pages += 1;
        if pg.eof {
            break;
        }
        assert!(pages < 10_000, "分页不收敛");
    }
    assert!(pages > 1, "页太大，本条没测到切页");
    assert_eq!(got, want);
    // `until` 收口：[a, b) 恰好是那一段。
    let (a, b) = (8u64, 60u64);
    let pg =
        crate::observe::query::body::read_page(&home, &path, a, Some(b), 1 << 20, 1 << 20).unwrap();
    assert!(pg.eof);
    assert_eq!(pg.bytes, want[a as usize..b as usize].to_vec());
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 单行比一页还长：续读到行尾；超过 `line_cap` ⇒ `oversized_line`，**不交半行**。
#[test]
fn an_oversized_line_is_refused_not_cut() {
    let home = scratch("big");
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s2.jsonl");
    let long = format!("{{\"x\":\"{}\"}}\n{{\"i\":1}}\n", "a".repeat(5000));
    std::fs::write(&p, &long).unwrap();
    let path = p.to_string_lossy().into_owned();
    let ok = crate::observe::query::body::read_page(&home, &path, 0, None, 100, 1 << 20).unwrap();
    assert_eq!(ok.bytes.last(), Some(&b'\n'));
    assert_eq!(
        ok.bytes.len(),
        long.find('\n').unwrap() + 1,
        "应恰好是那一整行"
    );
    match crate::observe::query::body::read_page(&home, &path, 0, None, 100, 1000) {
        Err(e) => assert_eq!(e.code.as_deref(), Some("oversized_line")),
        Ok(pg) => panic!("超长行被交出去了（{} 字节）", pg.bytes.len()),
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 围栏照旧：`projects/` 之外的路径被拒（帧面没有绕开 `fence_under_projects`）。
#[test]
fn the_frame_read_keeps_the_projects_fence() {
    let home = scratch("fence");
    let outside = home.join("outside.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    let args = serde_json::json!({"path": outside.to_string_lossy()});
    match answer_at(&home, "history-read", &args, &Default::default()) {
        Err(e) => assert_eq!(e.code.as_deref(), Some("refused")),
        Ok(v) => panic!("围栏外的文件被读了：{v}"),
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 尾段那张图：最后 `n` 个可计行的起点与区间。
///
/// 期望值由测试自己从夹具算（最后 `n` 个可计行的起点），不借被测函数。
#[test]
fn the_tail_plan_matches_an_independent_count() {
    let home = scratch("tail");
    let p = session(&home, "-p", "t1", 20, true);
    let bytes = std::fs::read(&p).unwrap();
    let path = p.to_string_lossy().into_owned();
    let v = answer_at(
        &home,
        "history-tail",
        &serde_json::json!({"path": path, "n": 5}),
        &Default::default(),
    )
    .unwrap();
    // 独立算：完整行的起点
    let complete_end = bytes.iter().rposition(|&b| b == b'\n').unwrap() + 1;
    let mut starts = vec![0usize];
    for (i, b) in bytes[..complete_end].iter().enumerate() {
        if *b == b'\n' && i + 1 < complete_end {
            starts.push(i + 1);
        }
    }
    assert_eq!(v["total"].as_u64(), Some(20));
    assert_eq!(v["tail_from"].as_u64(), Some(15));
    assert_eq!(v["split_at"].as_u64(), Some(starts[15] as u64));
    assert_eq!(v["end"].as_u64(), Some(complete_end as u64));
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ F2（→出成品）：骨架索引与大纲清单两条帧命令的应答**就是成品**，
/// 条目与**夹具算出来的**逐条相等（异源：期望的偏移 / 行长 / uuid 从夹具字节自己数，不借被测函数）；
/// 键集合恒等（`{from, end, rows}` / `{from, end, entries}`）—— 不再是按行的头尾三段。
#[test]
fn index_and_user_input_answers_carry_the_rows_the_fixture_predicts() {
    let home = scratch("sr1a-index");
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.jsonl");
    // 结构占位：一条用户输入（uuid 命名 `in-*`）、一条 meta 用户行、一条助手行 —— 不采任何真会话正文。
    let rows = [
        r#"{"type":"user","uuid":"in-1","timestamp":"t1","message":{"content":"ask"}}"#,
        r#"{"type":"user","uuid":"out-meta","isMeta":true,"message":{"content":"x"}}"#,
        r#"{"type":"assistant","uuid":"out-asst","message":{"content":[]}}"#,
    ];
    let body: String = rows.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&p, &body).unwrap();
    let path = p.to_string_lossy().to_string();
    let keys = |v: &serde_json::Value| -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };

    let v = answer_at(
        &home,
        "history-index",
        &serde_json::json!({"path": path, "offset": 0}),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        keys(&v),
        [
            "body", "classes", "count", "dr", "draws", "end", "fd", "from", "hu", "inputs", "n",
            "next", "o", "t"
        ],
        "骨架索引的成品形状变了"
    );
    let mut o = 0u64;
    let want: Vec<(u64, u64)> = rows
        .iter()
        .map(|r| {
            let n = r.len() as u64 + 1;
            let at = o;
            o += n;
            (at, n)
        })
        .collect();
    let got: Vec<(u64, u64)> = rows_of_index(&v)
        .iter()
        .map(|r| (r["o"].as_u64().unwrap(), r["n"].as_u64().unwrap()))
        .collect();
    assert_eq!(got, want, "索引行的偏移 / 行长与夹具对不上");
    assert_eq!(
        (v["from"].as_u64(), v["end"].as_u64()),
        (Some(0), Some(body.len() as u64))
    );

    let v = answer_at(
        &home,
        "history-user-inputs",
        &serde_json::json!({"path": path}),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        keys(&v),
        ["end", "entries", "from", "next"],
        "大纲清单的成品形状变了"
    );
    let uuids: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uuid"].as_str().unwrap())
        .collect();
    assert_eq!(uuids, ["in-1"], "清单里的 uuid 与夹具里的 `in-*` 不相等");
    assert_eq!(v["end"].as_u64(), Some(body.len() as u64));
    // 起点越过文件尾 ⇒ failed（不回一份空清单冒充「没有新的」）。
    let e = answer_at(
        &home,
        "history-user-inputs",
        &serde_json::json!({"path": path, "from": body.len() as u64 + 1}),
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("failed"));
    // 围栏：同一套（围栏外 ⇒ 拒）。
    let outside = home.join("outside.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    for cmd in ["history-index", "history-user-inputs"] {
        assert!(
            answer_at(
                &home,
                cmd,
                &serde_json::json!({"path": outside.to_string_lossy()}),
                &Default::default()
            )
            .is_err(),
            "`{cmd}` 读了围栏外的文件"
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ →〔C4b 出成品〕`history-find` 的 `hits`：命中集合 == 夹具里 `hit-*` 那几条（异源：期望取自夹具的 uuid 命名），
/// 成品键集合恒等（`{total, hits}`）；围栏同一套。
#[test]
fn the_find_answer_hits_exactly_the_fixture_hits() {
    let home = scratch("sr1a-find");
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.jsonl");
    // 结构占位：只有 `hit-*` 那几条的正文里有那个词 —— 不采任何真会话正文。
    let rows = [
        r#"{"type":"user","uuid":"hit-1","message":{"content":"zqxneedle one"}}"#,
        r#"{"type":"user","uuid":"miss-1","message":{"content":"nothing here"}}"#,
        r#"{"type":"user","uuid":"hit-2","message":{"content":"two zqxneedle"}}"#,
    ];
    let body: String = rows.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&p, &body).unwrap();
    let path = p.to_string_lossy().to_string();
    let v = answer_at(
        &home,
        "history-find",
        &serde_json::json!({"path": path, "query": "zqxneedle"}),
        &Default::default(),
    )
    .unwrap();
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["head", "hits", "total", "widen"],
        "查找的成品形状变了"
    );
    assert_eq!(v["total"].as_u64(), Some(2));
    let hits: Vec<&str> = v["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uuid"].as_str().unwrap())
        .collect();
    assert_eq!(
        hits,
        ["hit-1", "hit-2"],
        "命中集合与夹具里的 `hit-*` 不相等"
    );
    assert_eq!(
        answer_at(
            &home,
            "history-find",
            &serde_json::json!({"path": path}),
            &Default::default()
        )
        .unwrap_err()
        .code
        .as_deref(),
        Some("bad_args"),
        "缺 query 该是 bad_args"
    );
    let outside = home.join("outside.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    assert!(answer_at(
        &home,
        "history-find",
        &serde_json::json!({"path": outside.to_string_lossy(), "query": "x"}),
        &Default::default()
    )
    .is_err());
    let _ = std::fs::remove_dir_all(&home);
}

/// 金样那份夹具会话：结构占位（uuid 按角色命名、正文是无意义占位词），不采任何真会话正文。
fn golden_session(home: &Path) -> String {
    let dir = home.join("projects").join("-golden");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("g.jsonl");
    let body = [
        r#"{"type":"user","uuid":"in-1","timestamp":"t1","message":{"role":"user","content":"alpha zqx beta"}}"#,
        r#"{"type":"assistant","uuid":"out-1","timestamp":"t1a","parentUuid":"in-1","message":{"role":"assistant","content":[{"type":"text","text":"gamma zqx"},{"type":"tool_use","name":"x","input":{}}]}}"#,
        "",
        r#"{"type":"user","uuid":"meta-1","timestamp":"t1aa","parentUuid":"out-1","isMeta":true,"message":{"role":"user","content":"meta"}}"#,
        r#"{"type":"user","uuid":"in-2","parentUuid":"meta-1","timestamp":"t2","message":{"role":"user","content":"delta"}}"#,
    ]
    .iter()
    .map(|r| format!("{r}\n"))
    .collect::<String>();
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().to_string()
}

/// 会话事实那一格的金样夹具：结构占位（id / uuid 按角色命名、正文是无意义占位词），不采任何真会话正文。
/// 四格各走到一次：分叉（首条 user 记录）· 一串接上了的重试 ＋ 一串还没下文的· 写类工具 · usage · 项目目录（开头那条的 cwd，后面进了子目录不跟）；派出子运行的调用与它的结果也在，会话事实不认它们。
fn golden_facts_session(home: &Path) -> String {
    let dir = home.join("projects").join("-golden");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("f.jsonl");
    let body = [
        r#"{"type":"user","uuid":"f-1","timestamp":"t0a","cwd":"/g/proj","forkedFrom":{"sessionId":"src-0","messageUuid":"m-0"},"message":{"content":"q"}}"#,
        r#"{"type":"user","uuid":"f-1b","timestamp":"t0aa","parentUuid":"f-1","isMeta":true,"origin":{"kind":"peer","from":"ag-7","handback":true,"body":"report"},"message":{"content":"<agent-message from=\"ag-7\">report</agent-message>"}}"#,
        // 三条相邻的收场通知并成一组：ag-7 交回过 ⇒ 它那条不露；露着的两条写组头（一条失败）。
        r#"{"type":"user","uuid":"n-1","parentUuid":"f-1b","timestamp":"2026-10-09T07:30:00.000Z","isMeta":true,"origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>ag-7</task-id>\n<status>completed</status>\n<summary>scan</summary>\n</task-notification>"}}"#,
        r#"{"type":"user","uuid":"n-2","parentUuid":"n-1","timestamp":"2026-10-09T07:31:00.000Z","isMeta":true,"origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>bb3</task-id>\n<status>failed</status>\n<summary>lint</summary>\n</task-notification>"}}"#,
        r#"{"type":"user","uuid":"n-3","parentUuid":"n-2","timestamp":"2026-10-09T07:33:00.000Z","isMeta":true,"origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>bb4</task-id>\n<status>completed</status>\n<summary>check</summary>\n</task-notification>"}}"#,
        r#"{"type":"system","subtype":"api_error","uuid":"rt-1","timestamp":"2026-10-09T07:34:00.000Z","parentUuid":"n-3","retryAttempt":1,"maxRetries":10,"error":{"status":529}}"#,
        r#"{"type":"assistant","uuid":"f-2","parentUuid":"rt-1","timestamp":"t3","message":{"model":"m-g","usage":{"input_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":3},"content":[{"type":"tool_use","id":"tu-1","name":"Edit","input":{"file_path":"/w/a.ts"}},{"type":"tool_use","id":"tu-2","name":"Task","input":{"description":"scan","subagent_type":"Explore"}}]}}"#,
        r#"{"type":"user","uuid":"f-3","timestamp":"t3a","parentUuid":"f-2","cwd":"/g/proj/sub","message":{"content":[{"type":"tool_result","tool_use_id":"tu-2","content":"ok"}]}}"#,
        r#"{"type":"assistant","uuid":"f-4","parentUuid":"f-3","timestamp":"t4","message":{"content":[{"type":"tool_use","id":"tu-3","name":"Agent","input":{"prompt":"p1\np2"}}]}}"#,
        r#"{"type":"assistant","uuid":"f-5","parentUuid":"f-4","timestamp":"t5","message":{"content":[{"type":"text","text":"done\nmore"}]}}"#,
        // 后台命令两条：一条还在跑（make test-all），一条收到了收场通知（住 queue-operation）⇒ 账上只剩前一条。
        r#"{"type":"assistant","uuid":"f-6","parentUuid":"f-5","timestamp":"2026-10-09T08:00:00.000Z","message":{"content":[{"type":"tool_use","id":"tu-b1","name":"Bash","input":{"command":"make test-all","run_in_background":true}}]}}"#,
        r#"{"type":"user","uuid":"f-7","parentUuid":"f-6","timestamp":"2026-10-09T08:00:01.000Z","toolUseResult":{"stdout":"","backgroundTaskId":"bb1"},"message":{"content":[{"type":"tool_result","tool_use_id":"tu-b1","content":"Command running in background with ID: bb1."}]}}"#,
        r#"{"type":"assistant","uuid":"f-8","parentUuid":"f-7","timestamp":"2026-10-09T08:10:00.000Z","message":{"content":[{"type":"tool_use","id":"tu-b2","name":"Bash","input":{"command":"python train.py","run_in_background":true}}]}}"#,
        r#"{"type":"user","uuid":"f-9","parentUuid":"f-8","timestamp":"2026-10-09T08:10:01.000Z","toolUseResult":{"stdout":"","backgroundTaskId":"bb2"},"message":{"content":[{"type":"tool_result","tool_use_id":"tu-b2","content":"Command running in background with ID: bb2."}]}}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-09T08:20:00.000Z","content":"<task-notification>\n<task-id>bb2</task-id>\n<tool-use-id>tu-b2</tool-use-id>\n<status>completed</status>\n<summary>Background command \"train\" completed (exit code 0)</summary>\n</task-notification>"}"#,
        r#"{"type":"system","subtype":"api_error","uuid":"rt-2","timestamp":"2026-10-09T08:30:00.000Z","parentUuid":"f-5","retryAttempt":1,"maxRetries":10,"error":{"status":529}}"#,
        r#"{"type":"permission-mode","permissionMode":"acceptEdits","sessionId":"s-g"}"#,
        r#"{"type":"cost-state","totalCostUSD":0.4242,"modelUsage":{},"hasUnknownModelCost":false}"#,
        r#"{"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":[],"needsAuthMcpServers":["m-n"],"failedMcpServers":[{"name":"m-f","error":"e-f"}]}}"#,
        // 没见过的类型、没有链上身份（那一家的簿记行）：不成卡，`quietUnread` 记一行。
        r#"{"type":"golden-future-ledger","sessionId":"s-g"}"#,
    ]
    .iter()
    .map(|r| format!("{r}\n"))
    .collect::<String>();
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().to_string()
}

/// 一轮的摘要那一格的金样夹具（结构占位）：第一轮 思考 · 两次调用（一次失败、一次被拒）· 中间的话 · 结论（`end_turn`）；
/// 第二轮还在跑（调用发出去、还没结果）。子运行的记录不算进主线的轮。
fn golden_turns_session(home: &Path) -> String {
    let dir = home.join("projects").join("-golden");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("t.jsonl");
    let body = [
        r#"{"type":"user","uuid":"t-1","timestamp":"t1","message":{"content":"first line\nsecond"}}"#,
        r#"{"type":"assistant","uuid":"t-2","parentUuid":"t-1","timestamp":"t2","message":{"content":[{"type":"thinking","thinking":"h"}]}}"#,
        r#"{"type":"assistant","uuid":"t-3","parentUuid":"t-2","timestamp":"t3","message":{"content":[{"type":"text","text":"between"}]}}"#,
        r#"{"type":"assistant","uuid":"t-4","parentUuid":"t-3","timestamp":"t4","message":{"content":[{"type":"tool_use","id":"u-1","name":"Bash","input":{"command":"c"}}]}}"#,
        r#"{"type":"user","uuid":"t-5","parentUuid":"t-4","timestamp":"t5","message":{"content":[{"type":"tool_result","tool_use_id":"u-1","content":"Exit code 1","is_error":true}]}}"#,
        r#"{"type":"assistant","uuid":"t-6","parentUuid":"t-5","timestamp":"t6","message":{"content":[{"type":"tool_use","id":"u-2","name":"Edit","input":{"file_path":"/w/a"}}]}}"#,
        r#"{"type":"user","uuid":"t-7","parentUuid":"t-6","timestamp":"t7","message":{"content":[{"type":"tool_result","tool_use_id":"u-2","content":"The user doesn't want to proceed with this tool use.","is_error":true}]}}"#,
        r#"{"type":"assistant","uuid":"t-8","parentUuid":"t-7","timestamp":"t8","message":{"stop_reason":"end_turn","content":[{"type":"text","text":"r1\n\nr2\nr3\nr4"}]}}"#,
        r#"{"type":"user","uuid":"t-9","parentUuid":"t-8","timestamp":"t9","message":{"content":"next"}}"#,
        r#"{"type":"assistant","uuid":"t-10","parentUuid":"t-9","timestamp":"t10","message":{"content":[{"type":"tool_use","id":"u-3","name":"Read","input":{"file_path":"/w/b"}}]}}"#,
    ]
    .iter()
    .map(|r| format!("{r}\n"))
    .collect::<String>();
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().to_string()
}

/// ★★**跨语言金样**：三条帧命令对同一份夹具会话的成品 == `tests/__fixtures__/session-reads.golden.json`。
/// ＋ 第四条 `history-facts`（对它自己那份夹具 [`golden_facts_session`]）。
///
/// 那份金样的另一个读者是 TS 解码器（`tests/frontend/ui/session-reads.vitest.ts` 读同一份文件、逐字段断言）⇒ 两侧**异源**：
/// 后端改一个键名 ⇒ 本条红；TS 解码器改一个键名 ⇒ 那边红。金样是手写落盘的，不是任一侧跑出来就算数的
/// （本条红时印出现打的成品，人读过再改金样）。
#[test]
fn the_three_products_match_the_cross_language_golden() {
    let home = scratch("c4b-golden");
    let path = golden_session(&home);
    let facts = answer_at(
        &home,
        "history-facts",
        &serde_json::json!({"path": golden_facts_session(&home)}),
        &Default::default(),
    )
    .unwrap();
    let got = serde_json::json!({
        "history-index": answer_at(&home, "history-index", &serde_json::json!({"path": path, "offset": 0}), &Default::default()).unwrap(),
        "history-user-inputs": answer_at(&home, "history-user-inputs", &serde_json::json!({"path": path, "from": 0}), &Default::default()).unwrap(),
        "history-find": answer_at(&home, "history-find", &serde_json::json!({"path": path, "query": "zqx", "include_tools": false, "limit": 500}), &Default::default()).unwrap(),
        "history-facts": facts,
        "history-turns": answer_at(&home, "history-turns", &serde_json::json!({"path": golden_turns_session(&home), "from": 0}), &Default::default()).unwrap(),
    });
    let want: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../__fixtures__/session-reads.golden.json"
    ))
    .expect("金样不是合法 JSON");
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(
        got,
        want,
        "帧面成品与跨语言金样不一致。现打：\n{}",
        serde_json::to_string_pretty(&got).unwrap()
    );
}

/// `history-facts` 的 `writers`：这台 pidfile 里同一个会话 id 有两个活进程 ⇒ 两个 pid 都在（升序）；
/// 一个活一个死 ⇒ 只剩活的那一个（界面那一句只在不止一个时说）。pidfile 照真 claude 的形状写（`procStart` 对得上）。
#[cfg(target_os = "linux")]
#[test]
fn facts_name_every_live_process_writing_the_session() {
    let home = scratch("writers");
    let sid = "bbbbbbbb-1111-2222-3333-444444444444";
    let dir = home.join("projects").join("-w");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"user\",\"uuid\":\"w-1\",\"message\":{\"content\":\"q\"}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let pidfile = |pid: u32, ticks: u64| {
        let body = format!(
            r#"{{"pid":{pid},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}"}}"#
        );
        std::fs::write(pids.join(format!("{pid}.json")), body).unwrap();
    };
    let spawn = || {
        let c = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("读得到起始时刻");
        pidfile(c.id(), ticks);
        c
    };
    let writers = || {
        answer_at(
            &home,
            "history-facts",
            &serde_json::json!({ "path": path }),
            &Default::default(),
        )
        .unwrap()["writers"]
            .clone()
    };
    let (mut a, mut b) = (spawn(), spawn());
    let mut want = vec![a.id(), b.id()];
    want.sort_unstable();
    let two = writers();
    // 一个死了（pidfile 还留着）⇒ 不算。
    let _ = b.kill();
    let _ = b.wait();
    let one = writers();
    let _ = a.kill();
    let _ = a.wait();
    let none = writers();
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(
        two,
        serde_json::json!(want),
        "两个活进程持着同一个会话 id，没都报出来"
    );
    assert_eq!(
        one,
        serde_json::json!([a.id()]),
        "死了的那个进程还被算成在写"
    );
    assert_eq!(none, serde_json::json!([]));
}

/// 在等的那一份（会话事实不带它，经 `sessions-needs` 那一行读）：这台 pidfile 说在等（`status: waiting`）⇒ 配上记录里没结果的那一步出成品
/// （种类 · 那一句 · 已等多久）；不在等 ⇒ 不列；在等的那个进程死了（pidfile 还留着）⇒ 不算。pidfile 照真 claude 的形状写（`procStart` 对得上）。
#[cfg(target_os = "linux")]
#[test]
fn the_needs_list_says_what_the_session_is_waiting_for() {
    let home = scratch("needs");
    let sid = "cccccccc-1111-2222-3333-444444444444";
    let dir = home.join("projects").join("-n");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"assistant\",\"timestamp\":\"t1\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"b1\",\"name\":\"Bash\",\"input\":{\"command\":\"rm -rf build/\"}}]}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    // 「没挂答题口」那一句照持着它的进程的环境与命令行现判：环境不从本进程继承那两格（本进程的环境是全局的），
    // 等它真 exec 完再问（见 `held`）。
    let mut c = held(
        std::process::Command::new("cat")
            .env_remove(crate::agents::asks::ANSWER_HOOK_OFF_ENV)
            .env_remove(crate::agents::claudecode::asks::PLUGIN_ENV),
    );
    let ticks = crate::platform::proc::proc_starttime(c.id()).expect("读得到起始时刻");
    let pidfile = |status: &str| {
        let body = format!(
            r#"{{"pid":{},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}","status":"{status}","waitingFor":"permission prompt","statusUpdatedAt":1700000000000}}"#,
            c.id()
        );
        std::fs::write(pids.join(format!("{}.json", c.id())), body).unwrap();
    };
    let needs = || waiting_on(&home, sid);
    pidfile("waiting");
    let waiting = needs();
    pidfile("busy");
    let busy = needs();
    pidfile("waiting");
    let _ = c.kill();
    let _ = c.wait();
    let dead = needs();
    let _ = std::fs::remove_dir_all(&home);
    let (since, rest) = split_waited(&waiting);
    assert_eq!(
        rest,
        serde_json::json!({"kind": "approve", "tool": "Bash", "call": "b1", "what": "rm -rf build/", "text": copy_core::copy_text("beSession.needs.approve", &[]), "head": copy_core::copy_text("needs.bar.approve", &[("tool", "Bash")]), "headCode": "rm -rf build/", "tone": "need", "ask": null, "manualText": copy_core::copy_text("beAsk.manual.offElsewhere", &[])})
    );
    // 线上带起点（那份 pidfile 里的 `statusUpdatedAt`，那台的钟），不带已等多久：出口照回包的 `sentAt` 算。
    assert_eq!(since, Some(1_700_000_000_000));
    assert!(
        !waiting.to_string().contains("waitedMs"),
        "已等多久不上线：{waiting}"
    );
    assert_eq!(busy, serde_json::Value::Null, "不在等却报了需手动");
    assert_eq!(dead, serde_json::Value::Null, "在等的进程死了还算需手动");
}

/// `history-facts` 的上限表住这台的偏好（`prefs.json` 的 `contextLimits`）：上限在这里定；请求里再交一张 ⇒ `bad_args`（那一格删了）。
#[test]
fn history_facts_applies_the_limits_this_machine_keeps() {
    let home = scratch("facts-limits");
    let path = golden_facts_session(&home);
    let ask =
        |args: serde_json::Value| answer_at(&home, "history-facts", &args, &Default::default());
    let v = ask(serde_json::json!({ "path": path })).unwrap();
    assert_ne!(
        v["usage"]["limitFromText"],
        serde_json::json!(copy_core::copy_text("mobDrawer.settings.aria", &[])),
        "没设就用上了设置"
    );
    let own = crate::platform::fs::Own::issue_at(&home);
    crate::control::machine_prefs::answer_set_in(
        Some(&home),
        &own,
        &serde_json::from_value(serde_json::json!({"contextLimits": {"M-G": 100}})).unwrap(),
    )
    .unwrap();
    let v = ask(serde_json::json!({ "path": path })).unwrap();
    assert_eq!(
        (
            v["usage"]["limit"].clone(),
            v["usage"]["limitFromText"].clone()
        ),
        (
            serde_json::json!(100),
            serde_json::json!(copy_core::copy_text("mobDrawer.settings.aria", &[]))
        )
    );
    assert_eq!(
        ask(serde_json::json!({ "path": path, "limits": {"m": 1} }))
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 上限的真来源是中转：中转看见过这个会话（会话 id ＝ 记录文件名）的请求带了扩展上下文那一项 ⇒ 1M（`relay`），
/// 看见过但没带 ⇒ 默认 200k（`relay`）；没看见过 ⇒ 照原来的次序（这里判不出 ⇒ `assumed`）。
#[test]
fn history_facts_takes_the_context_window_from_what_the_relay_saw() {
    let home = scratch("facts-relay");
    let dir = home.join("projects").join("-relay");
    std::fs::create_dir_all(&dir).unwrap();
    let rec = r#"{"type":"assistant","uuid":"r-1","message":{"model":"claude-x","usage":{"input_tokens":90000},"content":[]}}"#;
    let mut paths = Vec::new();
    for sid in ["rf-wide", "rf-std", "rf-direct"] {
        let p = dir.join(format!("{sid}.jsonl"));
        std::fs::write(&p, format!("{rec}\n")).unwrap();
        paths.push(p.to_string_lossy().to_string());
    }
    // 中转带回的请求头：一发带扩展上下文那一项，一发不带。
    crate::observe::relay_marks::note(
        "rf-wide",
        &[("anthropic-beta", "a-1, context-1m-2025-08-07")],
    );
    crate::observe::relay_marks::note("rf-std", &[("anthropic-beta", "a-1")]);
    let ask = |p: &str| {
        answer_at(
            &home,
            "history-facts",
            &serde_json::json!({ "path": p }),
            &Default::default(),
        )
        .unwrap()
    };
    let got: Vec<(serde_json::Value, serde_json::Value)> = paths
        .iter()
        .map(|p| {
            let v = ask(p);
            (
                v["usage"]["limit"].clone(),
                v["usage"]["limitFromText"].clone(),
            )
        })
        .collect();
    let _ = std::fs::remove_dir_all(&home);
    let relay = serde_json::json!(copy_core::copy_text("beUsage.from.relay", &[]));
    assert_eq!(
        got,
        vec![
            (serde_json::json!(1_000_000), relay.clone()),
            (serde_json::json!(200_000), relay),
            (serde_json::json!(1_000_000), serde_json::Value::Null),
        ]
    );
}

/// ★`history-facts` 只收 `path`：带 `prior`（旧的续传令牌）⇒ `bad_args`；回包没有 `end` · `rev` · `tokens.last`（续算住后端，
/// 判据在 `record_scan_tests`）。文件长了一截 · 被截断重写之后再问，答的都是那一刻的整份。
#[test]
fn history_facts_takes_only_a_path_and_answers_the_file_as_it_is_now() {
    let home = scratch("facts");
    let path = golden_facts_session(&home);
    let ask =
        |args: serde_json::Value| answer_at(&home, "history-facts", &args, &Default::default());
    let first = ask(serde_json::json!({ "path": path })).unwrap();
    for gone in ["end", "rev"] {
        assert!(first.get(gone).is_none(), "回包里还有 `{gone}`：{first}");
    }
    assert!(first["tokens"].is_object(), "夹具该带用量：{first}");
    assert!(first["tokens"].get("last").is_none(), "{first}");
    assert_eq!(
        ask(serde_json::json!({ "path": path, "prior": { "end": 1, "rev": 1 } }))
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
    let more = r#"{"type":"assistant","uuid":"f-5","message":{"content":[{"type":"tool_use","id":"tu-4","name":"Write","input":{"file_path":"/w/b.ts"}}]}}"#;
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, format!("{more}\n").as_bytes()).unwrap();
    drop(f);
    let grown = ask(serde_json::json!({ "path": path })).unwrap();
    assert_eq!(
        grown["touchedFiles"],
        serde_json::json!(["/w/a.ts", "/w/b.ts"])
    );
    // 截断重写：答的是新内容（不是接着旧的那一份算）。
    std::fs::write(&path, format!("{more}\n")).unwrap();
    let rewritten = ask(serde_json::json!({ "path": path })).unwrap();
    assert_eq!(rewritten["touchedFiles"], serde_json::json!(["/w/b.ts"]));
    assert_eq!(
        ask(serde_json::json!({})).unwrap_err().code.as_deref(),
        Some("bad_args")
    );
    // 围栏同族：`projects` 之外的文件不读。
    let outside = home.join("outside.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    assert!(ask(serde_json::json!({ "path": outside.to_string_lossy() })).is_err());
    let _ = std::fs::remove_dir_all(&home);
}

/// `history-record`：在 ⇒ `present:true`；不在 ⇒ `present:false`（一个答案，不是错误）；
/// 坏 sid ⇒ `bad_args`；`root` == 这棵夹具树的 `projects`。
///
/// 夹具只造结构（目录名 ＋ 占位行），不采真会话正文。符号链接那一格由 `branch_core::find_session_file`
/// 自己的两侧判据管（本条不重验它）。
#[test]
fn history_record_answers_present_absent_and_refuses_a_bad_sid() {
    let home = scratch("record");
    session(&home, "-p", "aaaa-1111", 1, false);
    let ask = |sid: &str| {
        answer_at(
            &home,
            "history-record",
            &serde_json::json!({ "sid": sid }),
            &Default::default(),
        )
    };
    let root = home.join("projects").to_string_lossy().into_owned();
    assert_eq!(
        ask("aaaa-1111").unwrap(),
        serde_json::json!({ "present": true, "root": root })
    );
    assert_eq!(
        ask("bbbb-2222").unwrap(),
        serde_json::json!({ "present": false, "root": root })
    );
    for bad in ["", "../x", "a/b", "a b"] {
        match ask(bad) {
            Err(e) if e.code.as_deref() == Some("bad_args") => {}
            other => panic!("坏 sid {bad:?} 应当 bad_args，实得 {other:?}"),
        }
    }
    // 缺 `sid` 也是 bad_args。
    assert!(matches!(
        answer_at(
            &home,
            "history-record",
            &serde_json::json!({}),
            &Default::default()
        ),
        Err(e) if e.code.as_deref() == Some("bad_args")
    ));
    std::fs::remove_dir_all(&home).ok();
}

/// `history-record` 按**这次 resume 要用的账号根**查。
///
/// 夹具两棵树：这台的家（`home`）与一个账号目录（`acct`），sid 只在账号目录里。
/// 不带 `configDir` ⇒ 答不在（与改之前逐字同一问）；带了 ⇒ 答在，`root` == 那棵树的 `projects`（两向）。
/// 坏 `configDir`（相对 · 上跳 · shell 元字符 · 非字符串）⇒ `bad_args`，且**不碰盘**：同一个坏参数配一个
/// 不存在的目录也是 `bad_args`（碰了盘就会答「不在」而不是拒）。结构夹具，不采会话正文。
#[test]
fn gp1_history_record_looks_in_the_account_root_it_is_given() {
    let home = scratch("record-gp1-home");
    let acct = scratch("record-gp1-acct");
    session(&acct, "-p", "cccc-3333", 1, false);
    let ask =
        |args: serde_json::Value| answer_at(&home, "history-record", &args, &Default::default());
    let home_root = home.join("projects").to_string_lossy().into_owned();
    let acct_root = acct.join("projects").to_string_lossy().into_owned();
    let acct_dir = acct.to_string_lossy().into_owned();
    assert_eq!(
        ask(serde_json::json!({ "sid": "cccc-3333" })).unwrap(),
        serde_json::json!({ "present": false, "root": home_root }),
        "不带 configDir ⇒ 查这台的家目录"
    );
    assert_eq!(
        ask(serde_json::json!({ "sid": "cccc-3333", "configDir": null })).unwrap(),
        serde_json::json!({ "present": false, "root": home_root }),
        "null == 缺席"
    );
    assert_eq!(
        ask(serde_json::json!({ "sid": "cccc-3333", "configDir": acct_dir })).unwrap(),
        serde_json::json!({ "present": true, "root": acct_root }),
        "带了 configDir ⇒ 在那棵树里找"
    );
    for bad in [
        serde_json::json!("relative/acct"),
        serde_json::json!(format!("{acct_dir}/../x")),
        serde_json::json!(format!("{acct_dir}$(id)")),
        serde_json::json!(7),
    ] {
        match ask(serde_json::json!({ "sid": "cccc-3333", "configDir": bad })) {
            Err(e) if e.code.as_deref() == Some("bad_args") => {}
            other => panic!("坏 configDir {bad} 应当 bad_args，实得 {other:?}"),
        }
    }
    std::fs::remove_dir_all(&home).ok();
    std::fs::remove_dir_all(&acct).ok();
}

// ════════════════════════════════════════════════════════════════════════════
// `history-lines`：按行号取回
//
//  要求：「⇒ **级 3 是判据**：任何一个订阅侧缓冲都要有上界，满了必须落级 1 或级 2，
//  **不许静默堆**」· 「无索引会话的重放缓冲上界（要先有不依赖索引的取回路）」——
//  本族是那条「不依赖索引的取回路」，它取回来的行号必须与实时 `seq` 同一个空间，否则取回的正文落错位置。
// ════════════════════════════════════════════════════════════════════════════

/// 手写夹具：可计行、空行、全空白行、只有 BOM 的行、带 BOM 的行、CRLF、一行超长、torn 残尾。
/// 行内容是结构占位（不采真会话正文）。
fn lines_fixture() -> (String, Vec<String>) {
    let big = format!("{{\"big\":\"{}\"}}", "x".repeat(200));
    let body = format!(
        "{{\"i\":0}}\n\n\u{feff}{{\"i\":1}}\n   \t\n\u{feff}\n{{\"i\":2}}\r\n{{\"i\":3}}\n{big}\n{{\"i\":5}}\n{{\"torn\":"
    );
    // **手写**的期望：可计行按出现顺序（不从被测函数派生）。
    let want = vec![
        "{\"i\":0}".to_string(),
        "\u{feff}{\"i\":1}".to_string(),
        "{\"i\":2}\r".to_string(),
        "{\"i\":3}".to_string(),
        big,
        "{\"i\":5}".to_string(),
    ];
    (body, want)
}

/// ★ L1：任意 `[from, until)`（含越界、含 `until` 缺席）取回的 == 手写期望的那一段；
/// `next == from + 条数`；`eof` 当且仅当读过了最后一个完整行。
#[test]
fn lines_by_number_match_the_hand_written_countable_rows() {
    let (body, want) = lines_fixture();
    let n = want.len() as u64;
    for from in 0..=n + 1 {
        for until in (from..=n + 2).map(Some).chain([None]) {
            let got = crate::observe::query::body::read_lines_at(
                std::io::Cursor::new(body.as_bytes()),
                (0, 0),
                from,
                until,
                1 << 20,
                1 << 20,
            )
            .unwrap();
            let hi = until.unwrap_or(u64::MAX).min(n).max(from.min(n));
            let exp: Vec<String> = want[(from.min(n) as usize)..(hi as usize)].to_vec();
            assert_eq!(got.lines, exp, "[{from}, {until:?})");
            assert_eq!(got.from, from);
            assert_eq!(
                got.next,
                from + exp.len() as u64,
                "[{from}, {until:?}) 的续点"
            );
            assert_eq!(
                got.eof,
                until.is_none_or(|u| u > n),
                "[{from}, {until:?}) 的 eof"
            );
        }
    }
}

/// ★ L1：一页装不下就停在行边界、至少交一行；按续点接着要，拼起来 == 全部可计行（逐条）。
#[test]
fn lines_by_number_page_on_row_boundaries_and_reassemble() {
    let (body, want) = lines_fixture();
    for page in [1usize, 7, 30, 250, 1 << 20] {
        let mut got: Vec<String> = Vec::new();
        let mut from = 0u64;
        let mut rounds = 0;
        loop {
            let pg = crate::observe::query::body::read_lines_at(
                std::io::Cursor::new(body.as_bytes()),
                (0, 0),
                from,
                None,
                page,
                1 << 20,
            )
            .unwrap();
            assert!(
                pg.eof || !pg.lines.is_empty(),
                "page={page}：没到头却一行没交（死循环）"
            );
            got.extend(pg.lines);
            from = pg.next;
            rounds += 1;
            assert!(rounds < 100, "page={page}：翻不完");
            if pg.eof {
                break;
            }
        }
        assert_eq!(got, want, "page={page} 拼回来的不对");
    }
}

/// ★ L1：要的那一段里有超长行 ⇒ `oversized_line`（不截半行）；只是**数过**它（不交）⇒ 照常答。
#[test]
fn lines_by_number_refuse_an_oversized_row_but_can_count_past_it() {
    let (body, want) = lines_fixture();
    let cap = 100; // 夹具那一行 > 200 字节
    match crate::observe::query::body::read_lines_at(
        std::io::Cursor::new(body.as_bytes()),
        (0, 0),
        3,
        Some(5),
        1 << 20,
        cap,
    ) {
        Err(e) if e.code.as_deref() == Some("oversized_line") => {}
        other => panic!("超长行被交出去了：{other:?}"),
    }
    let after = crate::observe::query::body::read_lines_at(
        std::io::Cursor::new(body.as_bytes()),
        (0, 0),
        5,
        None,
        1 << 20,
        cap,
    )
    .unwrap();
    assert_eq!(after.lines, want[5..].to_vec());
}

/// ★ L1：同一份夹具的三个出口数的是**同一个**行号空间 —— `history-tail` 的 `total` ·
/// `history-index` 的行数 · `history-lines` 从 0 取到底的条数，两两相等（三个扫描各写各的循环，只共用
/// `lines::counts` 那一个判定）；帧面那一臂的键集合恒等；围栏照旧。
#[test]
fn lines_by_number_share_the_seq_space_with_tail_and_index() {
    let home = scratch("cf2-lines");
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.jsonl");
    let (body, want) = lines_fixture();
    std::fs::write(&p, &body).unwrap();
    let path = p.to_string_lossy().into_owned();
    let tail = answer_at(
        &home,
        "history-tail",
        &serde_json::json!({"path": path, "n": 2}),
        &Default::default(),
    )
    .unwrap();
    let index = answer_at(
        &home,
        "history-index",
        &serde_json::json!({"path": path, "offset": 0}),
        &Default::default(),
    )
    .unwrap();
    let lines = answer_at(
        &home,
        "history-lines",
        &serde_json::json!({"path": path}),
        &Default::default(),
    )
    .unwrap();
    let mut keys: Vec<&String> = lines.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["end", "eof", "from", "lines", "next"],
        "成品形状变了"
    );
    let n = want.len() as u64;
    assert_eq!(tail["total"].as_u64(), Some(n), "history-tail 的 total");
    assert_eq!(
        rows_of_index(&index).len() as u64,
        n,
        "history-index 的行数"
    );
    // `history-lines` 出的是**记录行**（只装进界面的那些）⇒ 条数不再等于行数，行号空间由 `next`（数的是可计行）钉。
    //   这份结构占位语料每行都没有 `type` ⇒ 每行一条认不出的，相邻同类并成一条（`count` 是可计行数）。
    assert_eq!(lines["lines"].as_array().map(Vec::len), Some(1));
    assert_eq!(lines["lines"][0]["record"]["count"].as_u64(), Some(n));
    assert_eq!(
        lines["next"].as_u64(),
        Some(n),
        "history-lines 的 next（可计行数）"
    );
    assert_eq!(lines["eof"].as_bool(), Some(true));
    let outside = home.join("outside.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    match answer_at(
        &home,
        "history-lines",
        &serde_json::json!({"path": outside.to_string_lossy()}),
        &Default::default(),
    ) {
        Err(e) => assert_eq!(e.code.as_deref(), Some("refused")),
        Ok(v) => panic!("围栏外的文件被读了：{v}"),
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ L1 跨 crate：`history-lines` 从 0 取到底，第 k 条的 uuid == 金标准第 k 行（`skeleton-seq-space.golden`，手算；
/// monitor 那一侧 `LineNumberer` 与后端索引对的也是它）；条数 == `#count`（torn 残尾不交）。
#[test]
fn lines_by_number_match_the_shared_seq_space_golden() {
    let data: &[u8] = include_bytes!("../../../../__fixtures__/skeleton-seq-space.jsonl");
    let golden = include_str!("../../../../__fixtures__/skeleton-seq-space.golden");
    let mut want: Vec<Option<String>> = Vec::new();
    let mut count = None;
    for l in golden.lines() {
        if let Some(v) = l.strip_prefix("#count\t") {
            count = v.parse::<usize>().ok();
        } else if !l.starts_with('#') {
            let (_, u) = l.split_once('\t').unwrap();
            want.push((u != "-").then(|| u.to_string()));
        }
    }
    assert!(
        !want.is_empty(),
        "金标准一行都没抽到 —— 下面的相等在空集上绿"
    );
    let pg = crate::observe::query::body::read_lines_at(
        std::io::Cursor::new(data),
        (0, 0),
        0,
        None,
        1 << 20,
        1 << 20,
    )
    .unwrap();
    let got: Vec<Option<String>> = pg
        .lines
        .iter()
        .map(|l| {
            serde_json::from_str::<serde_json::Value>(l.trim_start_matches('\u{feff}').trim())
                .ok()
                .and_then(|v| v.get("uuid").and_then(|u| u.as_str()).map(str::to_string))
        })
        .collect();
    assert_eq!(got, want);
    assert_eq!(Some(pg.lines.len()), count);
    assert!(pg.eof);
}

/// 账号那一条的入参闸：`accounts-list` 缺 `agent` ⇒ `bad_args`（不猜是哪一家 ——
/// 猜错就是把别家的号按 apikey 号报）。
/// 要求：「② 对端错 —— 通道是通的，答案是『不行』」（入参错是对端的明拒，不是一个空答案）。
#[test]
fn the_account_list_refuses_missing_or_mistyped_arguments() {
    let home = scratch("c4c-args");
    for (cmd, args) in [
        ("accounts-list", serde_json::json!({})),
        ("accounts-list", serde_json::json!({"agent": 7})),
        ("accounts-list", serde_json::json!({"agent": "claud-code"})),
    ] {
        match answer_at(&home, cmd, &args, &Default::default()) {
            Err(e) => assert_eq!(e.code.as_deref(), Some("bad_args"), "{cmd} {args}"),
            Ok(v) => panic!("{cmd} {args} 被答了：{v}"),
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ `backend-log`：没装 ⇒ `path: null`；装了 ⇒ 尾部，截断时从截点后第一个换行起（不给半行）。期望手写。
#[test]
fn gap1_backend_log_returns_the_tail_cut_at_a_line() {
    let home = scratch("gap1-log");
    let p = home.join("stderr.log");
    std::fs::write(&p, "first line\nsecond line\nthird\n").unwrap();
    let log_tail = |p: Option<&Path>, max| serde_json::to_value(log_tail(p, max).unwrap()).unwrap();
    assert_eq!(
        log_tail(None, 100),
        serde_json::json!({"path": null, "size_text": null, "text": "", "truncated": false})
    );
    // 整份的大小由后端写好（同一个写法 `copy_core::size_text`），界面照抄。
    let all = log_tail(Some(&p), 1000);
    assert_eq!(
        (
            all["text"].as_str(),
            all["size_text"].as_str(),
            all["truncated"].as_bool()
        ),
        (
            Some("first line\nsecond line\nthird\n"),
            Some(copy_core::size_text(29).as_str()),
            Some(false)
        )
    );
    // 尾 10 字节 = "ine\nthird\n" ⇒ 截点落在 second line 中间 ⇒ 从下一行起。
    let tail = log_tail(Some(&p), 10);
    assert_eq!(
        (tail["text"].as_str(), tail["truncated"].as_bool()),
        (Some("third\n"), Some(true))
    );
    // 帧面那一臂：没被交路径的进程（判据进程就是）⇒ `path: null`，`maxBytes` 形状不对 ⇒ `bad_args`。
    assert_eq!(
        answer_at(
            &home,
            "backend-log",
            &serde_json::json!({}),
            &Default::default()
        )
        .unwrap()["path"],
        Value::Null
    );
    assert_eq!(
        answer_at(
            &home,
            "backend-log",
            &serde_json::json!({"maxBytes": "x"}),
            &Default::default()
        )
        .unwrap_err()
        .code
        .as_deref(),
        Some("bad_args")
    );
    let _ = std::fs::remove_dir_all(&home);
}

// ════════════════════════════════════════════════════════════════════════════
// 会话正文那几条出成品：跨语言金样
// ════════════════════════════════════════════════════════════════════════════

/// 金样夹具：结构占位（uuid 按角色命名、正文是无意义占位词），不采任何真会话正文。
/// 四形各一次：不进界面的元数据（占号不出）· 空白行（不占号）· user（带 `cwd`）· assistant；外加一个子 agent。
fn golden_record_session(home: &Path) -> PathBuf {
    let dir = home.join("projects").join("-golden");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("r.jsonl");
    let body = [
        r#"{"type":"permission-mode","permissionMode":"default"}"#,
        "",
        r#"{"type":"user","uuid":"r-1","timestamp":"t1","cwd":"/w","message":{"role":"user","content":"q"}}"#,
        r#"{"type":"assistant","uuid":"r-2","timestamp":"t2","message":{"role":"assistant","content":[{"type":"text","text":"a"}]}}"#,
    ]
    .iter()
    .map(|r| format!("{r}\n"))
    .collect::<String>();
    std::fs::write(&p, body).unwrap();
    let sub = dir.join("r").join("subagents");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        sub.join("agent-a1.jsonl"),
        concat!(
            r#"{"type":"user","uuid":"s-1","timestamp":"t3","isSidechain":true,"agentId":"a1","message":{"role":"user","content":"go"}}"#,
            "\n",
            r#"{"type":"assistant","uuid":"s-2","timestamp":"t4","isSidechain":true,"agentId":"a1","message":{"id":"m-s2","role":"assistant","content":[{"type":"text","text":"ok"}]}}"#,
            "\n"
        ),
    )
    .unwrap();
    p
}

/// ★★**跨语言金样**：`history-read`（monitor 旁路快照收）· `history-page` · `history-lines` · `history-branch` · `history-run`
/// （界面收）对同一份夹具的成品 == `tests/__fixtures__/record-reads.golden.json`（路径里夹具那一截换成 `<home>`）。
///
/// 另两个读者读同一份：monitor `frame_query::row_of`（`tests/frontend/shell/frame_query_tests.rs`）·
/// TS 解码器（`tests/frontend/ui/session-reads.vitest.ts` 那一节）⇒ 三侧**异源**：后端改一个键名本条红，收的那两侧改一个键名各自红。
#[test]
fn the_record_products_match_the_cross_language_golden() {
    let home = scratch("mod-golden");
    let p = golden_record_session(&home);
    let path = p.to_string_lossy().into_owned();
    let got = serde_json::json!({
        "history-read": answer_at(&home, "history-read", &serde_json::json!({"path": path}), &Default::default()).unwrap(),
        "history-page": answer_at(&home, "history-page", &serde_json::json!({"path": path}), &Default::default()).unwrap(),
        "history-lines": answer_at(&home, "history-lines", &serde_json::json!({"path": path, "from": 1}), &Default::default()).unwrap(),
        "history-branch": answer_at(&home, "history-branch", &serde_json::json!({"path": path}), &Default::default()).unwrap(),
        "history-run": answer_at(
            &home,
            "history-run",
            &serde_json::json!({"parent": path, "run": "a1"}), &Default::default(),
        )
        .unwrap(),
    });
    let canon = std::fs::canonicalize(&home)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let got: serde_json::Value =
        serde_json::from_str(&got.to_string().replace(&canon, "<home>")).unwrap();
    let want: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../__fixtures__/record-reads.golden.json"
    ))
    .expect("金样不是合法 JSON");
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(
        got,
        want,
        "帧面成品与跨语言金样不一致。现打：\n{}",
        serde_json::to_string_pretty(&got).unwrap()
    );
}

/// `history-find` 每条命中的时刻写进头一行 `meta`（那条记录的时刻按这台本地钟写好：今天 `HH:MM` · 昨天 · 更早带日期），界面照抄；
/// 不另上线一格 `tsText`。读不出时刻 ⇒ 头一行不写时刻。
#[test]
fn find_hits_carry_their_time_in_the_head_line() {
    use crate::observe::search_query::who_of;
    let home = scratch("p15-find-ts");
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.jsonl");
    let ts = "2026-10-07T20:30:15.123Z";
    let rows = [
        format!(
            r#"{{"type":"user","uuid":"hit-1","timestamp":"{ts}","message":{{"content":"zqxneedle one"}}}}"#
        ),
        r#"{"type":"user","uuid":"hit-2","message":{"content":"two zqxneedle"}}"#.to_string(),
    ];
    let body: String = rows.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&p, &body).unwrap();
    let v = answer_at(
        &home,
        "history-find",
        &serde_json::json!({"path": p.to_string_lossy(), "query": "zqxneedle"}),
        &Default::default(),
    )
    .unwrap();
    let ms = crate::common::time::parse_iso8601_ms(ts).unwrap();
    let time = crate::common::time::hit_text(ms, &crate::common::time::Tz::default());
    assert!(time.contains(':'), "{time}");
    let who = who_of(crate::agents::claudecode::AGENT_KIND, "user");
    assert_eq!(
        v["hits"][0]["meta"],
        copy_core::copy_text(
            "sessionFind.hit.meta",
            &[("who", &who), ("n", "1"), ("time", &time)]
        )
    );
    assert_eq!(
        v["hits"][1]["meta"],
        copy_core::copy_text("sessionFind.hit.metaNoTime", &[("who", &who), ("n", "2")]),
        "读不出时刻 ⇒ 头一行不写时刻"
    );
    assert!(
        v["hits"][0].get("tsText").is_none(),
        "时刻只写进头一行，不另上线"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ **这台上需手动的会话清单**（`sessions-needs`）：恰好是这台此刻活着、那台 pidfile 说在等人的那几个会话；
/// 每一个的 `needs` 配上了它那份记录里没结果的那一步（同一处判，清单不另判；会话事实不带这一份）；
/// 记录找不到的照列（判不出是哪一步，但框是哪种照那台说的）；在跑 · 空闲 · 进程死了的都不在。
#[cfg(target_os = "linux")]
#[test]
fn sessions_needs_lists_the_waiting_sessions_each_with_what_it_waits_on() {
    let home = scratch("sessions-needs");
    let ask = "dddddddd-1111-2222-3333-444444444444";
    let dir = home.join("projects").join("-n");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{ask}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"assistant\",\"timestamp\":\"t1\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"b1\",\"name\":\"Bash\",\"input\":{\"command\":\"rm -rf build/\"}}]}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let mut kids = Vec::new();
    let mut put_as = |sid: &str, status: &str, wait: &str, since: u64| {
        let c = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("起始时刻");
        std::fs::write(
            pids.join(format!("{}.json", c.id())),
            format!(r#"{{"pid":{},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}","status":"{status}","waitingFor":"{wait}","statusUpdatedAt":{since}}}"#, c.id()),
        )
        .unwrap();
        kids.push(c);
    };
    let at = 1_700_000_000_000u64;
    put_as("s-busy", "busy", "permission prompt", at);
    put_as("s-idle", "idle", "permission prompt", at);
    put_as(ask, "waiting", "permission prompt", at);
    // 同是批准、起等得晚一些 ⇒ 排在 `ask` 后面；要联网的那个起等得最晚，但危险度最高 ⇒ 排第一。
    put_as("s-norecord", "waiting", "permission prompt", at + 60_000);
    put_as("s-net", "waiting", "sandbox request", at + 120_000);
    put_as("s-dead", "waiting", "permission prompt", at);
    let mut dead = kids.pop().unwrap();
    let _ = dead.kill();
    let _ = dead.wait();
    let list = answer_at(
        &home,
        "sessions-needs",
        &serde_json::json!({}),
        &Default::default(),
    )
    .expect("答了");
    let facts = answer_at(
        &home,
        "history-facts",
        &serde_json::json!({ "path": path }),
        &Default::default(),
    )
    .unwrap();
    for mut c in kids {
        let _ = c.kill();
        let _ = c.wait();
    }
    let _ = std::fs::remove_dir_all(&home);
    let rows = &session_rows(&list);
    // 序照核心那一处（先答哪个：危险度 · 再等得久的在前），清单不另排。
    let sids: Vec<&str> = rows.iter().map(|r| r["sid"].as_str().unwrap()).collect();
    assert_eq!(sids, vec!["s-net", ask, "s-norecord"], "{list}");
    let row = |sid: &str| rows.iter().find(|r| r["sid"] == sid).unwrap();
    // 在等的那一份只在清单（与会话脸）上：同一份记录的会话事实不带它。
    assert!(facts.get("needs").is_none(), "会话事实不带 needs：{facts}");
    // 有记录的那一个配上了记录里没结果的那一步（同一处判，清单不另判）。
    let n = &row(ask)["needs"];
    assert_eq!(
        (&n["kind"], &n["tool"], &n["call"], &n["what"]),
        (
            &serde_json::json!("approve"),
            &serde_json::json!("Bash"),
            &serde_json::json!("b1"),
            &serde_json::json!("rm -rf build/")
        ),
        "{n}"
    );
    assert_eq!(row("s-norecord")["needs"]["kind"], "approve");
    assert_eq!(row("s-norecord")["needs"]["call"], serde_json::Value::Null);
    for r in rows {
        let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(
            keys,
            vec!["hidden", "label", "needs", "sid"],
            "一行只有这四格：{r}"
        );
    }
}

/// ★ 「分身会话」关掉（这台偏好 `bgTab = hide`）时，分身会话的需手动**照样在**清单里（隐藏只是不占标签页），那一行带隐藏那一格说为什么；
/// 交互会话不带。壳不在帧进门处整条丢分身会话（那会连批准框一起丢）：隐藏只管占不占标签页，在等人的会话照样要人答。
#[cfg(target_os = "linux")]
#[test]
fn a_hidden_background_session_still_lists_its_needs() {
    let home = scratch("needs-bg-hidden");
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let mut kids = Vec::new();
    let mut put_as = |sid: &str, kind: &str| {
        let c = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("起始时刻");
        std::fs::write(
            pids.join(format!("{}.json", c.id())),
            format!(r#"{{"pid":{},"sessionId":"{sid}","kind":"{kind}","procStart":"{ticks}","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":1700000000000}}"#, c.id()),
        )
        .unwrap();
        kids.push(c);
    };
    put_as("s-bg", "bg");
    put_as("s-fg", "interactive");
    let here = crate::history::session_hidden::Here {
        rules: crate::history::session_hidden::Rules {
            child_tab: cmd_wire::sessions::session::Tab::Hide,
            bg_tab: cmd_wire::sessions::session::Tab::Hide,
        },
        ..Default::default()
    };
    let list = serde_json::to_value(crate::faces::sessions::history::history_face::needs_with(
        &home,
        &here,
        &Default::default(),
        &[],
        Ok(Vec::new()),
    ))
    .unwrap();
    for mut c in kids {
        let _ = c.kill();
        let _ = c.wait();
    }
    let _ = std::fs::remove_dir_all(&home);
    let rows = &session_rows(&list);
    let row = |sid: &str| {
        rows.iter()
            .find(|r| r["sid"] == sid)
            .unwrap_or_else(|| panic!("{sid} 不在需手动清单里：{list}"))
    };
    assert_eq!(row("s-bg")["hidden"]["by"], "bg", "{list}");
    assert!(row("s-bg")["needs"].is_object(), "{list}");
    assert_eq!(
        row("s-fg").get("hidden"),
        Some(&serde_json::Value::Null),
        "不隐藏 ⇒ 格在、写 null：{list}"
    );
}

/// 这台 `sessions-needs` 里 `sid` 那一行的 `needs`（会话事实不带在等的那一份）；不在清单里 ⇒ `null`。
fn waiting_on(home: &Path, sid: &str) -> serde_json::Value {
    let list = answer_at(
        home,
        "sessions-needs",
        &serde_json::json!({}),
        &Default::default(),
    )
    .expect("sessions-needs 答了");
    session_rows(&list)
        .into_iter()
        .find(|r| r["sid"] == sid)
        .map_or(serde_json::Value::Null, |r| r["needs"].clone())
}

/// 一份 `needs` 拆成「从几时起等（`sinceMs`，那台的钟）」与其余各格（单拿出来判）。
/// 先答序跟着答出那一刻已等多久走（随问的时刻变）⇒ 一起摘掉，先核它落在那一种类那一档里（先答序那一处算的）。
fn split_waited(n: &serde_json::Value) -> (Option<u64>, serde_json::Value) {
    let mut rest = n.clone();
    let o = rest.as_object_mut().expect("needs 是对象");
    let since = o.remove("sinceMs").and_then(|v| v.as_u64());
    let kind: crate::observe::recognize::facts::NeedsKind =
        serde_json::from_value(o["kind"].clone()).expect("needs.kind");
    let rank = o
        .remove("rank")
        .and_then(|v| v.as_u64())
        .expect("needs.rank");
    let rank_of = |w| crate::observe::recognize::facts::needs_rank(kind, w);
    assert!(
        rank_of(Some(u64::MAX / 2)) <= rank && rank <= rank_of(None),
        "needs.rank 不是先答序那一处算的：{rank}"
    );
    (since, rest)
}

/// 帧面骨架索引按列装回的逐行（判据用：与夹具逐行比）。
/// 读法同界面骨架账本收列那一处（`live-window.ts::SkeletonLedger.append`，那一侧的读者由跨语言金样钉）；`sc` 不上帧面（占位不用它），
/// uuid 只有用户输入那几行带（在 `inputs` 那张小表里）。
pub(crate) fn rows_of_index(v: &serde_json::Value) -> Vec<serde_json::Value> {
    let col = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let (o, n, t, dr, fd) = (col("o"), col("n"), col("t"), col("dr"), col("fd"));
    let (classes, draws) = (col("classes"), col("draws"));
    let mut at = v["from"].as_u64().unwrap();
    let mut rows: Vec<serde_json::Map<String, serde_json::Value>> = (0
        ..v["count"].as_u64().unwrap() as usize)
        .map(|i| {
            let mut r = serde_json::Map::new();
            at += o[i].as_u64().unwrap();
            r.insert("o".into(), at.into());
            r.insert("n".into(), n[i].clone());
            at += n[i].as_u64().unwrap();
            let k = t[i].as_u64().unwrap() as usize;
            if k > 0 {
                r.insert("t".into(), classes[k - 1].clone());
            }
            let d = dr[i].as_u64().unwrap() as usize;
            if d > 0 {
                r.insert("dr".into(), draws[d - 1].clone());
            }
            if fd[i].as_u64() != Some(0) {
                r.insert("fd".into(), fd[i].clone());
            }
            r
        })
        .collect();
    let mut sparse =
        |table: &str, keys: &[&str], skip: &dyn Fn(&str, &serde_json::Value) -> bool| {
            let tv = &v[table];
            let mut i: i64 = -1;
            for (k, gap) in tv["at"].as_array().unwrap().iter().enumerate() {
                i += gap.as_i64().unwrap() + 1;
                for key in keys {
                    let val = &tv[*key][k];
                    if !skip(key, val) {
                        rows[i as usize].insert((*key).into(), val.clone());
                    }
                }
            }
        };
    sparse("body", &["ch", "cj", "pl", "cb", "cl"], &|_, x| {
        x.as_u64() == Some(0)
    });
    sparse("inputs", &["u", "x", "ts"], &|k, x| {
        k == "ts" && x.as_str() == Some("")
    });
    let mut i: i64 = -1;
    for gap in col("hu") {
        i += gap.as_i64().unwrap() + 1;
        rows[i as usize].insert("hu".into(), true.into());
    }
    rows.into_iter().map(serde_json::Value::Object).collect()
}

/// ★ 骨架索引在帧面上**按列排**：每格一列（偏移是与上一行末尾的差，`t` 是本份 `classes` 里的号，0 ＝ 不进界面）；
/// `dr` 是本份 `draws` 里的号（0 ＝ 不画）；稀疏的几格（正文那五个数 · 用户输入的 uuid · 摘要与时刻）各一张小表，
/// `at` 是与上一项的行号差（连着 ＝ 0）；人说的那几行（`hu`）也按行号差。
/// `sc` 不上帧面；每行的 uuid 不上帧面（行号就是下标），只有用户输入那几行在小表里带着。
#[test]
fn the_index_is_packed_by_column_with_offsets_as_differences() {
    use crate::agents::record::{Draw, RecordClass};
    use crate::observe::recognize::index_row::IndexRow;
    let rows = vec![
        IndexRow {
            o: 0,
            n: 100,
            t: Some(RecordClass::Said),
            u: Some("in-1".into()),
            dr: Draw::Card,
            hu: true,
            ch: 14,
            pl: 1,
            x: Some("alpha".into()),
            ts: Some("t1".into()),
            ..Default::default()
        },
        IndexRow {
            o: 100,
            n: 194,
            t: Some(RecordClass::Reply),
            u: Some("out-1".into()),
            dr: Draw::Steps,
            fd: 2,
            ..Default::default()
        },
        IndexRow {
            o: 300,
            n: 10,
            u: Some("m".into()),
            ..Default::default()
        },
        IndexRow {
            o: 310,
            n: 5,
            t: Some(RecordClass::Said),
            dr: Draw::Strip,
            sc: true,
            ..Default::default()
        },
    ];
    let v = serde_json::to_value(crate::observe::query::index::pack_index(0, 315, &rows)).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "from": 0, "end": 315, "next": null, "count": 4,
            "classes": ["said", "reply"], "draws": ["card", "steps", "strip"],
            "o": [0, 0, 6, 0], "n": [100, 194, 10, 5], "t": [1, 2, 0, 1], "dr": [1, 2, 0, 3], "fd": [0, 2, 0, 0],
            "body": {"at": [0], "ch": [14], "cj": [0], "pl": [1], "cb": [0], "cl": [0]},
            "hu": [0],
            "inputs": {"at": [0], "u": ["in-1"], "x": ["alpha"], "ts": ["t1"]},
        })
    );
    let mut back: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| serde_json::to_value(r).unwrap())
        .collect();
    back[3].as_object_mut().unwrap().remove("sc");
    for r in &mut back[1..3] {
        r.as_object_mut().unwrap().remove("u");
    }
    assert_eq!(rows_of_index(&v), back, "按列装回来与原来的逐行不一样");
}

/// ★ 骨架索引编码侧的跨语言金样：几组逐行（线上的逐行形）与 `pack_index` 打出的帧面一起写进
/// `tests/__fixtures__/pack-index.golden.json`；判据与截图台架的假后端交骨架用的 TS `packIndex`
/// （`tests/test-support/pack-index.ts`）对它逐组逐格相等（`tests/test-support/pack-index.vitest.ts`）。
#[test]
fn the_index_packing_golden_is_what_pack_index_makes() {
    use crate::agents::record::{Draw, RecordClass};
    use crate::observe::recognize::index_row::IndexRow;
    let row = |o: u64, n: u64| IndexRow {
        o,
        n,
        ..Default::default()
    };
    let cases: Vec<(&str, u64, u64, Vec<IndexRow>)> = vec![
        ("空的一页", 40, 40, vec![]),
        (
            "从非零起点起 · 行间有缝 · 字典重复取号",
            1000,
            1400,
            vec![
                IndexRow {
                    t: Some(RecordClass::Reply),
                    dr: Draw::Steps,
                    fd: 3,
                    ..row(1000, 50)
                },
                IndexRow {
                    t: Some(RecordClass::Said),
                    dr: Draw::Card,
                    hu: true,
                    ch: 9,
                    cj: 4,
                    pl: 2,
                    u: Some("in-a".into()),
                    x: Some("你好".into()),
                    ts: Some("2026-01-02T03:04:05Z".into()),
                    ..row(1060, 40)
                },
                IndexRow {
                    t: Some(RecordClass::Reply),
                    dr: Draw::Steps,
                    cb: 1,
                    cl: 7,
                    ..row(1100, 120)
                },
                row(1300, 20),
                IndexRow {
                    t: Some(RecordClass::Title),
                    u: Some("t-only".into()),
                    ..row(1320, 30)
                },
                IndexRow {
                    t: Some(RecordClass::Said),
                    dr: Draw::Strip,
                    hu: true,
                    x: Some("没有时刻".into()),
                    ..row(1350, 50)
                },
            ],
        ),
    ];
    let got: Vec<serde_json::Value> = cases
        .iter()
        .map(|(case, from, end, rows)| {
            serde_json::json!({
                "case": case,
                "from": from,
                "end": end,
                "rows": rows,
                "packed": crate::observe::query::index::pack_index(*from, *end, rows),
            })
        })
        .collect();
    test_meters::golden::assert_golden(
        "tests/__fixtures__/pack-index.golden.json",
        &(serde_json::to_string_pretty(&got).unwrap() + "\n"),
        "骨架索引的编码与金样不一致（读者：tests/test-support/pack-index.vitest.ts，TS packIndex 要跟着对）",
    );
}

/// 起一个持着会话的进程，等它**真 exec 完**再交回：写一行进去、读回同一行 —— 回声只能出自 exec 之后的那个程序，
/// 那时它的命令行与环境都已就位（exec 当中读 /proc/<pid>/environ 回 0 字节，会判成「取不到」）。
/// 它回声后接着等标准输入，活到调用方亲手停它为止，不按墙钟定寿命。
#[cfg(target_os = "linux")]
fn held(cmd: &mut std::process::Command) -> std::process::Child {
    use std::io::{BufRead, Write};
    let mut c = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(c.stdin.as_mut().unwrap(), "up").unwrap();
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "up\n", "持着会话的进程没回声");
    c
}

/// ccm 起会话时答题 hook 挂不上（起的进程环境里带那个变量）⇒ 在等批准时 `needs.manualText` 写明只能在终端里答批准
/// （后端里那一格 `answer_off` 不上线；没带那个变量的进程见下一条：看它是不是 ccm 起的）。
#[cfg(target_os = "linux")]
#[test]
fn a_session_whose_answer_hook_could_not_be_hung_says_so() {
    let home = scratch("answer-off");
    let sid = "cccccccc-1111-2222-3333-555555555555";
    let dir = home.join("projects").join("-n");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"assistant\",\"timestamp\":\"t1\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"b1\",\"name\":\"Bash\",\"input\":{\"command\":\"true\"}}]}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let needs_with = |off: Option<&str>| {
        // 持着会话的那个进程活到这里亲手停它为止（`cat` 等着读它的标准输入，那一头在这里攥着）：
        //   不按墙钟给它定寿命 —— 换成 `sleep 30`，机器忙到这一问拖过 30 秒时它先走了，留下的僵尸读不出环境，那一格成了 `null`。
        let mut cmd = std::process::Command::new("cat");
        if let Some(v) = off {
            cmd.env(crate::agents::asks::ANSWER_HOOK_OFF_ENV, v);
        } else {
            cmd.env_remove(crate::agents::asks::ANSWER_HOOK_OFF_ENV);
        }
        let mut c = held(&mut cmd);
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("读得到起始时刻");
        let body = format!(
            r#"{{"pid":{},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":1700000000000}}"#,
            c.id()
        );
        let pf = pids.join(format!("{}.json", c.id()));
        std::fs::write(&pf, body).unwrap();
        let v = waiting_on(&home, sid);
        // 后端里那一格 `answer_off` 不上线：同一刻的会话事实里没有它（也没有 `needs`）。
        let facts = answer_at(
            &home,
            "history-facts",
            &serde_json::json!({ "path": path }),
            &Default::default(),
        )
        .unwrap();
        assert!(
            facts.get("answerOff").is_none() && facts.get("needs").is_none(),
            "{facts}"
        );
        let _ = c.kill();
        let _ = c.wait();
        let _ = std::fs::remove_file(&pf);
        v
    };
    use crate::agents::asks::{HookOff, SettingsWhy};
    // 每一种原因各写那一句（自带的会话级设置读不出 · 带上为什么；自定义启动器起的）。
    let cases = [
        (
            HookOff::Settings(SettingsWhy::NotJson),
            copy_core::copy_text(
                "beAsk.manual.offSettings",
                &[("why", &copy_core::copy_text("beAsk.manual.whyJson", &[]))],
            ),
        ),
        (
            HookOff::Settings(SettingsWhy::Unread),
            copy_core::copy_text(
                "beAsk.manual.offSettings",
                &[("why", &copy_core::copy_text("beAsk.manual.whyUnread", &[]))],
            ),
        ),
        (
            HookOff::Launcher,
            copy_core::copy_text("beAsk.manual.offLauncher", &[]),
        ),
        (
            HookOff::Policy,
            copy_core::copy_text("beAsk.manual.offPolicy", &[]),
        ),
        (
            HookOff::Version,
            copy_core::copy_text("beAsk.manual.offVersion", &[]),
        ),
        (
            HookOff::Overridden,
            copy_core::copy_text("beAsk.manual.offOverridden", &[]),
        ),
    ];
    let mut seen = Vec::new();
    for (off, said) in cases {
        let v = needs_with(Some(off.env_value()));
        assert_eq!(v["manualText"], serde_json::json!(said), "{off:?}");
        seen.push(said);
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 6, "六种原因六句不同的话");
    let _ = std::fs::remove_dir_all(&home);
}

/// 不是 ccm 起的会话（持着它的进程身上看不出挂过答题口：命令行里没有 hook 客户端那个旗标 · 插件目录变量里没有我们那个目录 ·
/// ccm 没给它留过便条）⇒ `needs.manualText` 写明「别处起的会话，没挂答题口」；看得出挂过的 ⇒
/// 只说「只能在终端里答」（那一步不是答题口管得着的框）。
#[cfg(target_os = "linux")]
#[test]
fn a_session_started_elsewhere_says_why_it_cannot_be_answered_here() {
    let home = scratch("answer-elsewhere");
    let sid = "cccccccc-1111-2222-3333-777777777777";
    let dir = home.join("projects").join("-n");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"assistant\",\"timestamp\":\"t1\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"b1\",\"name\":\"Bash\",\"input\":{\"command\":\"true\"}}]}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let data = crate::platform::paths::data_home().expect("测试档有数据目录");
    let own = crate::platform::fs::Own::issue_data_at(&data);
    let var = crate::agents::claudecode::asks::PLUGIN_ENV;
    // `extra` 接在 sh 的位置参数后面（只为让它出现在命令行里）；`noted` ⇒ 像 ccm 那样给这个进程留一张便条。
    let needs_with = |extra: &[&str], noted: bool| {
        // 同上一条：`sh` 等着读标准输入，活到这里亲手停它为止（不按墙钟给它定寿命）。
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "read l; echo \"$l\"; read _", "sh"])
            .args(extra);
        cmd.env_remove(crate::agents::asks::ANSWER_HOOK_OFF_ENV);
        cmd.env_remove(var);
        let mut c = held(&mut cmd);
        if noted {
            let now = crate::common::time::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            crate::control::sessions::launch::launch_account::leave_note(
                &own,
                c.id(),
                Some("acct"),
                false,
                None,
                now + 1,
            )
            .unwrap();
        }
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("读得到起始时刻");
        let body = format!(
            r#"{{"pid":{},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":1700000000000}}"#,
            c.id()
        );
        let pf = pids.join(format!("{}.json", c.id()));
        std::fs::write(&pf, body).unwrap();
        let v = waiting_on(&home, sid);
        let _ = c.kill();
        let _ = c.wait();
        let _ = std::fs::remove_file(&pf);
        v
    };
    let elsewhere = needs_with(&[], false);
    let hooked = needs_with(&[crate::agents::asks::ANSWER_HOOK_FLAG, "claude"], false);
    let noted = needs_with(&[], true);
    let _ = std::fs::remove_dir_all(&home);
    let said = copy_core::copy_text("beAsk.manual.offElsewhere", &[]);
    assert_eq!(elsewhere["manualText"], serde_json::json!(said));
    let terminal = serde_json::json!(copy_core::copy_text("beAsk.manual.terminal", &[]));
    for (what, v) in [("命令行里挂着 hook", &hooked), ("ccm 留过便条", &noted)] {
        assert_eq!(v["manualText"], terminal, "{what}");
    }
}

/// 手机读的那几条（`history-read` · `history-lines` · `history-tail` · `sessions-needs`）：照手机发的那一份入参
///   （`until: null` 照发）跑出来的应答，与换成 typed 之前那一版写出来的**逐字节**相同。
///   金样两份（read · lines）就是跨语言金样那一份重新序列化（键恒排好序）；别的形是换形之前用旧代码跑出来钉成的字面量。
#[test]
fn the_history_replies_the_phone_reads_keep_their_wire_bytes() {
    let home = scratch("phone-bytes");
    let p = golden_record_session(&home);
    let path = p.to_string_lossy().into_owned();
    let canon = std::fs::canonicalize(&home)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let bytes = |cmd: &str, args: serde_json::Value| {
        serde_json::to_string(&phone_wire(&home, cmd, args))
            .unwrap()
            .replace(&canon, "<home>")
    };
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../__fixtures__/record-reads.golden.json"
    ))
    .unwrap();
    let read = bytes(
        "history-read",
        serde_json::json!({"path": path, "offset": 0, "until": null}),
    );
    let lines = bytes(
        "history-lines",
        serde_json::json!({"path": path, "from": 1, "until": null}),
    );
    let read_mid = bytes(
        "history-read",
        serde_json::json!({"path": path, "offset": 55, "until": 200}),
    );
    let lines_mid = bytes(
        "history-lines",
        serde_json::json!({"path": path, "from": 0, "until": 2}),
    );
    let tail = bytes("history-tail", serde_json::json!({"path": path, "n": 2}));
    let needs = bytes("sessions-needs", serde_json::Value::Null);
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(
        read,
        serde_json::to_string(&golden["history-read"]).unwrap()
    );
    assert_eq!(
        lines,
        serde_json::to_string(&golden["history-lines"]).unwrap()
    );
    assert_eq!(
        read_mid,
        r#"{"eof":true,"next":200,"rows":[{"cwd":"/w","end":152,"hash":12521928789128290262,"record":{"agent":"claude","at":"t1","blocks":[{"bytes":1,"text":"q","type":"text"}],"cwd":"/w","draw":"card","human":true,"id":"r-1","t":"said","who":{"speaker":{"kind":"human"},"text":"q"}}},{"end":null,"hash":3774565367099417574}]}"#
    );
    assert_eq!(
        lines_mid,
        r#"{"end":152,"eof":false,"from":0,"lines":[{"cwd":"/w","end":152,"path":"<home>/projects/-golden/r.jsonl","record":{"agent":"claude","at":"t1","blocks":[{"bytes":1,"text":"q","type":"text"}],"cwd":"/w","draw":"card","human":true,"id":"r-1","t":"said","who":{"speaker":{"kind":"human"},"text":"q"}},"seq":1,"session_id":"r"}],"next":2}"#
    );
    // 正文那一块的「展开 {大小}」是后端照原文字节写好的那一格（这里 1 字节）。
    let more = copy_core::copy_text("cards.text.showAll", &[("size", &copy_core::size_text(1))]);
    assert_eq!(
        tail,
        r#"{"end":273,"eof":true,"from":1,"held":{"mark":"152-273-b4aa604defe0685c","next":3,"next_byte":273,"path":"<home>/projects/-golden/r.jsonl"},"how":"tail","next":273,"rows":[{"cwd":"/w","end":152,"hash":12521928789128290262,"record":{"agent":"claude","at":"t1","blocks":[{"bytes":1,"text":"q","type":"text"}],"cwd":"/w","draw":"card","human":true,"id":"r-1","t":"said","who":{"speaker":{"kind":"human"},"text":"q"}}},{"end":273,"hash":11353788305326452798,"record":{"agent":"claude","at":"t2","autoReply":false,"blocks":[{"doc":{"blocks":[{"k":["a"],"t":"p"}],"segs":[]},"more":"〈more〉","type":"prose"}],"draw":"card","human":false,"id":"r-2","t":"reply"}}],"split_at":55,"tail_from":1,"total":3}"#
            .replace("〈more〉", &more)
    );
    // 答出那一刻（`sentAt`）随答的时刻变：先核它在，再摘掉比其余的字节。
    let unsent = |b: &str| {
        let mut v: serde_json::Value = serde_json::from_str(b).unwrap();
        let at = v.as_object_mut().unwrap().remove("sentAt");
        assert!(
            at.as_ref().is_some_and(serde_json::Value::is_u64),
            "sessions-needs 带答出那一刻：{b}"
        );
        serde_json::to_string(&v).unwrap()
    };
    assert_eq!(unsent(&needs), r#"{"ended":[],"items":[]}"#);
    // 清单里有一行的那一形（`needs` 那一份成品与会话脸上那一份同一个类型）。
    let row = {
        use crate::observe::recognize::facts::{needs_of, PidWait};
        crate::observe::recognize::facts::needs_list(
            vec![crate::observe::accounts_query::NeedsRow {
                sid: "s-1".into(),
                label: crate::common::cells::Words("t".into()),
                needs: needs_of(
                    Some(crate::agents::claudecode::AGENT_KIND),
                    &[],
                    Some(&PidWait {
                        waiting_for: Some(crate::agents::WaitOn::Worker),
                        since_ms: Some(1),
                        read_at_ms: 2,
                    }),
                )
                .expect("在等就有需手动"),
                hidden: None,
            }],
            &[],
            Ok(Vec::new()),
            vec![cmd_wire::sessions::asks::needs::AskEndRow {
                sid: "s-2".into(),
                end: cmd_wire::sessions::asks::needs::AskEnd {
                    id: "ask-1".into(),
                    said: crate::common::cells::Words("w".into()),
                    stays: true,
                },
            }],
        )
    };
    let row_bytes = serde_json::to_string(&serde_json::to_value(&row).unwrap()).unwrap();
    // 照 `cmd-wire` 那一份类型解这几份（手机生成的类照同一份类型）：解得开、按类型写回逐字节相同。
    for (cmd, b) in [
        ("history-tail", &tail),
        ("sessions-needs", &needs),
        ("sessions-needs", &row_bytes),
        ("history-read", &read),
        ("history-read", &read_mid),
        ("history-lines", &lines),
        ("history-lines", &lines_mid),
    ] {
        phone_decodes_back(cmd, b);
    }
    assert_eq!(
        unsent(&row_bytes),
        r#"{"ended":[{"end":{"id":"ask-1","said":"w","stays":true},"sid":"s-2"}],"items":[{"clock":{"head":"等批准 · 协作请求 · {dur}","text":"等批准 · {dur}"},"kind":"session","rank":3298534883325,"session":{"hidden":null,"label":"t","needs":{"ask":null,"call":null,"head":"等批准 · 协作请求","headCode":null,"kind":"worker","manualText":"只能在终端里答","rank":3298534883325,"sinceMs":1,"text":"等批准","tone":"need","tool":null,"what":null},"sid":"s-1"}}]}"#
    );
}

/// 读一份会话记录的那几条：入参类型里没有的键 · 类型不对的格 ⇒ `bad_args`（不悄悄当没给）。
#[test]
fn the_record_reads_refuse_fields_their_request_types_do_not_have() {
    let home = scratch("refuse-stray");
    let p = golden_record_session(&home);
    let path = p.to_string_lossy().into_owned();
    for (cmd, args) in [
        (
            "history-page",
            serde_json::json!({"path": path, "whole": true}),
        ),
        (
            "history-read",
            serde_json::json!({"path": path, "offset": "0"}),
        ),
        (
            "history-lines",
            serde_json::json!({"path": path, "from": -1}),
        ),
        ("history-tail", serde_json::json!({"path": path})),
        (
            "history-branch",
            serde_json::json!({"path": path, "until": 3}),
        ),
        (
            "history-run",
            serde_json::json!({"parent": path, "run": "a1", "seq": 0}),
        ),
        (
            "history-record",
            serde_json::json!({"sid": "s", "config_dir": "/x"}),
        ),
        ("sessions-needs", serde_json::json!({"machine": "m"})),
    ] {
        match answer_at(&home, cmd, &args, &Default::default()) {
            Err(e) if e.code.as_deref() == Some("bad_args") => {}
            other => panic!("{cmd} {args}：该回 bad_args，回的是 {other:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// 手机嵌的 Rust 核心按 `cmd-wire` 那张表解 `cmd` 的这份回包：解得开，按类型重写出来与后端写的逐字节相同（不丢格、不改字）。
/// 通用记录的两份金样（各类全格 ＋ 最少格，两家）：每一条放进 `history-read` · `history-lines` 的回包里，
/// 手机按 `cmd-wire` 那一份完整记录解得开、按类型重写出来逐字节相同（缺省格 · 平铺的类别 · 内容块的标签都对得上）。
#[test]
fn every_golden_record_is_decoded_by_the_phone_as_a_whole_record() {
    let mut n = 0;
    for golden in [
        include_str!("../../../../__fixtures__/record.golden.jsonl"),
        include_str!("../../../../__fixtures__/record-codex.golden.jsonl"),
    ] {
        for line in golden.lines().filter(|l| !l.trim().is_empty()) {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            let record = row["record"].clone();
            let read = serde_json::json!({"eof": true, "next": 9, "rows": [{"cwd": "/w", "end": 9, "hash": 1, "record": record}]});
            let lines = serde_json::json!({"end": 9, "eof": true, "from": 0, "next": 1, "lines": [{"cwd": null, "end": 9, "path": "p", "record": record, "seq": 0, "session_id": "s"}]});
            phone_decodes_back("history-read", &read.to_string());
            phone_decodes_back("history-lines", &lines.to_string());
            n += 1;
        }
    }
    assert!(n > 40, "金样只有 {n} 条");
}

fn phone_decodes_back(cmd: &str, bytes: &str) {
    let v: serde_json::Value = serde_json::from_str(bytes).unwrap();
    match cmd_wire::call::typed_text(cmd, v.clone()) {
        // 记录一条一条地解（解不开的那一条成认不出那一条、整份不失败）⇒ 照类型写回与原样同值（键序是类型的序、不比）才说明每一条都按完整记录解开了。
        Some(Ok(back)) => assert_eq!(
            serde_json::from_str::<serde_json::Value>(&back).unwrap(),
            v,
            "{cmd}：重写出来不是原样（有一条没按完整记录解开）"
        ),
        other => panic!("{cmd}：手机解不开后端写的那一份：{other:?}"),
    }
}

/// 照手机那一份入参问一条只读命令，应答原样（成功那一支）。
/// `sessions-needs` 回包里会话那几项的 `session` 那一格（照回包的先后）。
fn session_rows(list: &serde_json::Value) -> Vec<serde_json::Value> {
    list["items"]
        .as_array()
        .expect("items 是数组")
        .iter()
        .filter(|i| i["kind"] == "session")
        .map(|i| i["session"].clone())
        .collect()
}

fn phone_wire(home: &Path, cmd: &str, args: serde_json::Value) -> serde_json::Value {
    answer_at(home, cmd, &args, &Default::default()).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

/// 换了启动器那一支：ccm 给那个进程留的便条说「走的是环境那一路」，而持着会话的进程环境里没有我们那个插件目录
/// （启动器把环境清掉了）⇒ `needs.manualText` 写明启动器没把环境传下去；带着那个目录 ⇒ 接上了（只说只能在终端里答）。按进程的实际环境判，不按声明。
#[cfg(target_os = "linux")]
#[test]
fn a_session_whose_launcher_dropped_the_environment_says_so() {
    let home = scratch("answer-env-lost");
    let sid = "cccccccc-1111-2222-3333-666666666666";
    let dir = home.join("projects").join("-n");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        "{\"type\":\"assistant\",\"timestamp\":\"t1\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"b1\",\"name\":\"Bash\",\"input\":{\"command\":\"true\"}}]}}\n",
    )
    .unwrap();
    let pids = crate::agents::IntoHomes::into_homes(&home)[0]
        .pidfile_dir()
        .unwrap();
    std::fs::create_dir_all(&pids).unwrap();
    let data = crate::platform::paths::data_home().expect("测试档有数据目录");
    let own = crate::platform::fs::Own::issue_data_at(&data);
    let ours = crate::agents::asks::plugin_dir_in_env(
        &crate::platform::paths::home_dir().expect("测试档有家目录"),
    )
    .expect("测试档的家说得出、是 UTF-8");
    let var = crate::agents::claudecode::asks::PLUGIN_ENV;
    let needs_with = |dirs: Option<String>| {
        // 活到这里亲手停它为止（`cat` 等着读标准输入），不按墙钟给它定寿命。
        let mut cmd = std::process::Command::new("cat");
        cmd.env_remove(crate::agents::asks::ANSWER_HOOK_OFF_ENV);
        match &dirs {
            Some(v) => cmd.env(var, v),
            None => cmd.env_remove(var),
        };
        let mut c = held(&mut cmd);
        let now = crate::common::time::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        crate::control::sessions::launch::launch_account::leave_note(
            &own,
            c.id(),
            None,
            true,
            None,
            now + 1,
        )
        .unwrap();
        let ticks = crate::platform::proc::proc_starttime(c.id()).expect("读得到起始时刻");
        let body = format!(
            r#"{{"pid":{},"sessionId":"{sid}","kind":"interactive","procStart":"{ticks}","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":1700000000000}}"#,
            c.id()
        );
        let pf = pids.join(format!("{}.json", c.id()));
        std::fs::write(&pf, body).unwrap();
        let v = waiting_on(&home, sid);
        let _ = c.kill();
        let _ = c.wait();
        let _ = std::fs::remove_file(&pf);
        v
    };
    let lost = needs_with(None);
    let mine = needs_with(Some(format!("/u/mine:{ours}")));
    let _ = std::fs::remove_dir_all(&home);
    let said = copy_core::copy_text("beAsk.manual.offEnvLost", &[]);
    assert_eq!(lost["manualText"], serde_json::json!(said));
    assert_eq!(
        mine["manualText"],
        serde_json::json!(copy_core::copy_text("beAsk.manual.terminal", &[])),
        "带着我们的目录 ⇒ 接上了，只说只能在终端里答"
    );
}

/// `history-facts` 的入参是类型：多一格 · 一格类型不对 ⇒ `bad_args`（不碰盘）。
#[test]
fn history_facts_refuses_what_its_request_type_does_not_have() {
    let home = scratch("facts-args");
    for args in [
        serde_json::json!({ "path": "/x.jsonl", "extra": 1 }),
        serde_json::json!({ "path": 1 }),
        serde_json::json!({ "path": "/x.jsonl", "prior": { "end": 1, "rev": 1 } }),
        serde_json::json!({}),
    ] {
        let got = answer_at(&home, "history-facts", &args, &Default::default());
        assert_eq!(
            got.as_ref().err().and_then(|e| e.code.as_deref()),
            Some("bad_args"),
            "{args} ⇒ {got:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// `history-facts` 的 `modelText`：最后一条带用量的回复写的模型原值，由那一家的模型那一处写成字（同 `permissionModeText` 那一形）；
/// 认不出那个值 ⇒ `null`。
#[test]
fn facts_name_the_model_of_the_last_reply() {
    let home = scratch("model-text");
    let dir = home.join("projects").join("-m");
    std::fs::create_dir_all(&dir).unwrap();
    let facts_of = |name: &str, model: &str| {
        let p = dir.join(format!("{name}.jsonl"));
        let body = [
            r#"{"type":"user","uuid":"m-1","cwd":"/m","message":{"content":"q"}}"#.to_string(),
            format!(
                r#"{{"type":"assistant","uuid":"m-2","parentUuid":"m-1","message":{{"model":"{model}","usage":{{"input_tokens":1}},"content":[{{"type":"text","text":"a"}}]}}}}"#
            ),
        ]
        .map(|r| format!("{r}\n"))
        .concat();
        std::fs::write(&p, body).unwrap();
        answer_at(
            &home,
            "history-facts",
            &serde_json::json!({"path": p.to_string_lossy()}),
            &Default::default(),
        )
        .unwrap()
    };
    let named = facts_of("a", "claude-opus-4-5-20251101");
    assert_eq!(named["agent"], "claude", "{named}");
    assert_eq!(named["modelText"], "Opus 4.5", "{named}");
    assert_eq!(named["modelPick"], "opus", "{named}");
    let odd = facts_of("b", "m-odd");
    assert_eq!(odd["modelText"], serde_json::Value::Null, "{odd}");
    assert_eq!(odd["modelPick"], serde_json::Value::Null, "{odd}");
    let _ = std::fs::remove_dir_all(&home);
}

/// 账号清单：号 `a` · `z` 各一行（别的格照占位）。
fn listed(names: &[&str]) -> backend_accounts::manage::library::AccountsList {
    let row = |name: &str| {
        serde_json::json!({"name": name, "label": name, "email": "", "configDir": "/d", "isDefault": false, "mode": "isolated",
            "exists": true, "loggedIn": true, "authKind": "subscription", "authReady": true, "selectable": true, "color": 0,
            "keyMasked": null, "baseUrl": null, "badge": {"text": "", "warn": false, "title": ""}, "plate": "x", "kindLine": "", "slots": [], "unselectable": null, "login": false, "newSession": true})
    };
    serde_json::from_value(serde_json::json!({
        "meta": {"enabled": true, "acctsDir": "", "manifestPath": "", "updatedAt": null, "sharedStore": null, "count": names.len(),
            "error": null, "unsupported": null, "nextDefault": null, "effectiveDefault": null, "home": null, "face": "ready", "colorsActive": true, "summary": ""},
        "accounts": names.iter().map(|n| row(n)).collect::<Vec<_>>(), "notice": null}))
    .expect("清单形状")
}

/// 真出口造一份 `quota-read`：号 `a` 一条，5h 这一格照 `pct` · `state` · `stale`，7d 那一格 41%；重置都在 `now` 之后一小时 · 一天。
fn read_one(
    state: backend_accounts::quota::show::QuotaState,
    pct5: u32,
    stale: bool,
) -> crate::faces::accounts::quota::quota_read::QuotaRead {
    use crate::faces::accounts::quota::quota_read::{reply_of, Base, Seen};
    use backend_accounts::quota::facts::Kind;
    use backend_accounts::quota::ledger::ReadState;
    use backend_accounts::quota::show::{LoginState, QuotaShow, SlotShow, Usage};
    use backend_accounts::rotation::rules::decide::{WarmVerdict, WarmWhy};
    let now = 1_800_000_000;
    let slot = |s: &str, pct: u32, at: u64, window: &str| SlotShow {
        slot: s.into(),
        pct: Some(pct),
        resets_at: Some(at),
        full: pct >= 100,
        text: crate::common::cells::Words::default(),
        tone: crate::common::cells::Tone::Plain,
        per_pct_text: None,
        window: window.into(),
    };
    let show = QuotaShow {
        kind: Kind::Sub,
        state,
        stale,
        unread: None,
        limiting: Some(cmd_wire::accounts::quota::SLOT_5H.into()),
        slots: vec![
            slot(
                cmd_wire::accounts::quota::SLOT_5H,
                pct5,
                now + 3_600,
                "five_hour",
            ),
            slot(
                cmd_wire::accounts::quota::SLOT_7D,
                41,
                now + 86_400,
                "seven_day",
            ),
        ],
        login: LoginState::Ok,
        windows: Vec::new(),
        usage: Usage::default(),
    };
    reply_of(
        Base {
            state: ReadState::Present,
            reason: None,
            detail: None,
            path: None,
            now,
            usable: vec![],
            earliest: None,
        },
        vec![Seen {
            agent: "agent".into(),
            account: "a".into(),
            seen_at: now,
            reading: crate::agents::QuotaReading {
                status: None,
                refused: false,
                limiting: Some("five_hour".into()),
                resets_at: Some(now + 3_600),
                windows: vec![],
                overage: None,
            },
            show,
            warm: WarmVerdict::Wait {
                until: None,
                why: WarmWhy::Ticking,
            },
        }],
        vec![],
        &crate::common::time::TextClock::new(now, &crate::common::time::Tz::default()),
    )
}

/// 每号那几格（字 · 语气）。
fn listed_cells(
    l: &backend_accounts::manage::library::AccountsList,
) -> Vec<Vec<(String, crate::common::cells::Tone)>> {
    l.accounts
        .iter()
        .map(|r| r.slots.iter().map(|s| (s.text.0.clone(), s.tone)).collect())
        .collect()
}

/// ★ 账号清单每号带的额度格与额度几行从同一份 `quota-read` 成品里取（按 kind ＋ 号名对）：紧凑那一格是头一个语义位、字是整格（位名 · 值 · 重置），
/// 语气照后端那一判；5h 超额在兜且用满 ⇒ warn（不是 fail）。别家的同名号 · 账上没有的号 ⇒ 没有；账读不出 ⇒ 每号一格「5h 读不到」。
#[test]
fn each_listed_account_carries_its_written_slots_from_the_quota_read() {
    use crate::common::cells::Tone;
    use backend_accounts::quota::show::QuotaState;
    let mut list = listed(&["a", "z"]);
    let mut q = read_one(QuotaState::OverageInUse, 100, false);
    let agent = q.accounts[0].head.agent.as_str().to_string();
    let s5 = &q.accounts[0].head.show.slots[0];
    let clock =
        crate::common::time::TextClock::new(1_800_000_000, &crate::common::time::Tz::default());
    let reset = crate::faces::accounts::quota::quota_rows::slot_reset(s5.resets_at, &clock)
        .expect("5h 那一格有重置时刻")
        .0;
    with_quota(&mut list, &q, &agent, &clock);
    let cells = listed_cells(&list);
    assert_eq!(cells[0].len(), 1, "紧凑那一格至多一格：{cells:?}");
    assert_eq!(
        list.accounts[0].quota,
        crate::faces::accounts::quota::quota_rows::account_line_rows(
            &q.accounts[0].rows,
            q.accounts[0].head.show.login,
            q.accounts[0].head.show.stale,
        ),
        "额度几行照抄那一号那一段（去掉账号行自己有的那几格）"
    );
    assert_eq!(
        cells[0][0].1,
        Tone::Warn,
        "超额在兜且用满 ⇒ warn：{cells:?}"
    );
    assert!(
        cells[0][0].0.ends_with(&reset),
        "5h 那一格带重置时刻：{cells:?}"
    );
    assert!(cells[0][0].0.contains(&s5.text.0), "{cells:?}");
    assert!(cells[1].is_empty(), "账上没有的号 ⇒ 没有");
    with_quota(&mut list, &q, "another-agent", &clock);
    assert_eq!(listed_cells(&list), [vec![], vec![]], "别家的同名号不对上");
    q.state = cmd_wire::accounts::quota::ReadState::Unreadable;
    with_quota(&mut list, &q, &agent, &clock);
    let unreadable = crate::faces::accounts::quota::quota_rows::head_five_hour(
        cmd_wire::accounts::quota::ReadState::Unreadable,
    )
    .unwrap()
    .0;
    assert_eq!(
        listed_cells(&list),
        [
            vec![(unreadable.clone(), Tone::Plain)],
            vec![(unreadable.clone(), Tone::Plain)]
        ],
        "账读不出 ⇒ 每号一格"
    );
    assert!(
        list.accounts
            .iter()
            .all(|r| r.quota.len() == 1 && r.quota[0][0].text.0 == unreadable),
        "账读不出 ⇒ 每号一行那一句"
    );
}

/// ★ 账读不出时按量的号（`api-key`）不出「5h 读不到」：它本来就没有 5h 那一窗，那一格与那一行都不出。
#[test]
fn an_api_key_account_gets_no_five_hour_cell_when_the_ledger_is_unreadable() {
    use backend_accounts::quota::show::QuotaState;
    let mut list = listed(&["a", "k"]);
    list.accounts[1].scanned.auth_kind = acct_core::AUTH_KIND_API_KEY.into();
    let mut q = read_one(QuotaState::Ok, 10, false);
    q.state = cmd_wire::accounts::quota::ReadState::Unreadable;
    let agent = q.accounts[0].head.agent.as_str().to_string();
    let clock =
        crate::common::time::TextClock::new(1_800_000_000, &crate::common::time::Tz::default());
    with_quota(&mut list, &q, &agent, &clock);
    assert_eq!(
        listed_cells(&list)[0].len(),
        1,
        "包月的号照旧一格「5h 读不到」"
    );
    assert!(
        list.accounts[1].slots.is_empty(),
        "按量的号没有那一格：{:?}",
        list.accounts[1].slots
    );
    assert!(
        list.accounts[1].quota.is_empty(),
        "按量的号没有那一行：{:?}",
        list.accounts[1].quota
    );
}

/// ★ 数旧 ⇒ 本来 plain 的格画 warn；已经是 fail 的照旧。
#[test]
fn stale_slots_turn_plain_into_warn() {
    use crate::common::cells::Tone;
    use backend_accounts::quota::show::QuotaState;
    let mut list = listed(&["a"]);
    let q = read_one(QuotaState::Ok, 100, true);
    let clock =
        crate::common::time::TextClock::new(1_800_000_000, &crate::common::time::Tz::default());
    with_quota(&mut list, &q, q.accounts[0].head.agent.as_str(), &clock);
    let tones: Vec<Tone> = listed_cells(&list)[0].iter().map(|c| c.1).collect();
    assert_eq!(tones, [Tone::Fail]);
}

/// ★ 终端没了时换的那一项还算数 ⇒ 会话事实的模型 · 权限档写它（字取清单里那一项）；只记了一样 ⇒ 另一样照记录；没记 ⇒ 不动。
#[test]
fn facts_follow_the_pick_kept_for_the_next_resume() {
    use crate::faces::sessions::history::history_face::dress_kept;
    use cmd_wire::sessions::history::listing::ResumeWith;
    let base = || crate::observe::recognize::facts::SessionFacts {
        agent: Some("claude".into()),
        model_pick: Some("opus".into()),
        permission_mode: Some("acceptEdits".into()),
        permission_mode_text: Some(crate::common::cells::Words("记录里那一档".into())),
        model_text: Some(crate::common::cells::Words("记录里那个".into())),
        ..Default::default()
    };
    let mut f = base();
    dress_kept(
        &mut f,
        Some(ResumeWith {
            model: Some("sonnet".into()),
            permission_mode: Some("plan".into()),
            end: 1,
        }),
    );
    // 期望的字照键直接从文案表取（不经清单给字的那条链）。
    let table: serde_json::Value = serde_json::from_str(copy_core::TABLE_JSON).unwrap();
    let said = |key: &str| {
        let s = table["entries"][key]["zh"].as_str().map(str::to_owned);
        assert!(s.is_some(), "表里没有 `{key}`");
        s
    };
    assert_eq!(f.model_text.map(|w| w.0), said("beSessionNew.model.sonnet"));
    assert_eq!(f.permission_mode.as_deref(), Some("plan"));
    assert_eq!(f.model_pick.as_deref(), Some("sonnet"), "记下的优先于记录");
    assert_eq!(
        f.permission_mode_text.map(|w| w.0),
        said("beSessionNew.mode.plan")
    );
    let mut f = base();
    dress_kept(
        &mut f,
        Some(ResumeWith {
            model: Some("default".into()),
            permission_mode: None,
            end: 1,
        }),
    );
    assert_eq!(
        f.model_text.map(|w| w.0),
        said("resumeSelect.option.defaultBare")
    );
    assert_eq!(f.permission_mode.as_deref(), Some("acceptEdits"));
    assert_eq!(
        f.permission_mode_text.map(|w| w.0).as_deref(),
        Some("记录里那一档")
    );
    let mut f = base();
    dress_kept(&mut f, None);
    assert_eq!(f, base());
}

/// `history-run` 从尾巴读：`tail` ⇒ 回最后一页（到最后一个整行），`from` 是这一页的行头；`before` ⇒ 往前读到它为止。
#[test]
fn history_run_reads_from_the_tail_and_pages_back() {
    let home = scratch("run-tail");
    let p = golden_record_session(&home);
    let path = p.to_string_lossy().into_owned();
    let ask = |extra: serde_json::Value| {
        let mut args = serde_json::json!({"parent": path, "run": "a1"});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        answer_at(&home, "history-run", &args, &Default::default()).unwrap()
    };
    let head = ask(serde_json::json!({}));
    let tail = ask(serde_json::json!({"tail": true}));
    assert_eq!(
        (&tail["from"], &tail["end"], &tail["more"]),
        (
            &serde_json::json!(0),
            &head["end"],
            &serde_json::json!(false)
        ),
        "夹具一页装得下 ⇒ 尾页就是整份"
    );
    assert_eq!(tail["rows"], head["rows"]);
    // 往前读到第一行之后为止 ⇒ 只回第一条，后面还有。
    let sub = std::fs::read_to_string(head["path"].as_str().unwrap()).unwrap();
    let first = sub.find('\n').unwrap() as u64 + 1;
    let back = ask(serde_json::json!({"before": first}));
    assert_eq!(back["rows"].as_array().unwrap().len(), 1);
    assert_eq!(back["rows"][0], head["rows"][0]);
    assert_eq!(
        (&back["from"], &back["more"]),
        (&serde_json::json!(0), &serde_json::json!(true))
    );
    let _ = std::fs::remove_dir_all(&home);
}

// ───────── 答题口没接上的那两问照会话找便条只一口（包一层那一形） ─────────

/// 「包一层」那一形：便条在那一跳上、持着会话的进程是它的直接子进程（环境里没有答题插件目录 · 没带不挂 hook 的那个变量）。
/// `plugin` ＝ 便条说答题插件经环境交下去了。
#[cfg(target_os = "linux")]
fn wrapped_with_note(plugin: bool) -> WrappedHop {
    let w = WrappedHop::spawn(|cmd| {
        cmd.env_remove(crate::agents::asks::ANSWER_HOOK_OFF_ENV);
        for var in crate::agents::plugin_envs() {
            cmd.env_remove(var);
        }
    });
    let data = crate::platform::paths::data_home().expect("测试档有数据目录");
    let now = crate::common::time::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    crate::control::sessions::launch::launch_account::leave_note(
        &crate::platform::fs::Own::issue_data_at(&data),
        w.hop,
        Some("acct"),
        plugin,
        None,
        now + 1,
    )
    .unwrap();
    w
}

/// 包一层起的会话，ccm 在那一跳上留过便条 ⇒ 不说「别处起的」；没记那一跳 ⇒ 只认会话进程自己的 pid，说「别处起的」。
#[cfg(target_os = "linux")]
#[test]
fn a_session_under_a_wrapped_hop_with_its_note_is_not_started_elsewhere() {
    let w = wrapped_with_note(false);
    let hop = w.as_hop();
    let kind = crate::agents::claudecode::AGENT_KIND;
    let got = answer_off_among(&[w.session], Some(kind), &|p| {
        (p == w.session).then_some(hop)
    });
    let bare = answer_off_among(&[w.session], Some(kind), &|_| None);
    drop(w);
    assert_eq!(got, None, "认那一跳的便条：是 ccm 起的");
    assert_eq!(
        bare.map(|w| w.0),
        Some(copy_core::copy_text("beAsk.manual.offElsewhere", &[]))
    );
}

/// 包一层起的会话，那一跳上的便条说插件经环境交下去了、会话进程环境里却没有 ⇒ 说启动器没把环境传下去。
#[cfg(target_os = "linux")]
#[test]
fn a_session_under_a_wrapped_hop_whose_env_was_dropped_says_so() {
    let w = wrapped_with_note(true);
    let hop = w.as_hop();
    let kind = crate::agents::claudecode::AGENT_KIND;
    let got = answer_off_among(&[w.session], Some(kind), &|p| {
        (p == w.session).then_some(hop)
    });
    drop(w);
    assert_eq!(
        got.map(|w| w.0),
        Some(copy_core::copy_text("beAsk.manual.offEnvLost", &[]))
    );
}

/// 判据夹具：「包一层」那一形 —— 一个 `sh`（那一跳）起一个子进程 `sh`（会话进程），会话进程报出自己的 pid 后读标准输入等着
/// （不按墙钟定寿命）；丢掉时关上标准输入，两个都退。`tune` 调那一跳的环境（会话进程原样继承）。
#[cfg(target_os = "linux")]
struct WrappedHop {
    child: std::process::Child,
    /// 那一跳（便条留在它上面）。
    hop: u32,
    /// 会话进程：那一跳的直接子进程。
    session: u32,
}

#[cfg(target_os = "linux")]
impl WrappedHop {
    fn spawn(tune: impl FnOnce(&mut std::process::Command)) -> Self {
        use std::io::BufRead;
        let mut cmd = std::process::Command::new("sh");
        // 末尾那个 `:` 让那一跳不就地 exec 成里面那一个：它留着，里面那一个是它的直接子进程。
        cmd.args(["-c", "sh -c 'echo $$; read _'; :"]);
        tune(&mut cmd);
        let mut child = cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("起得了 sh");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.as_mut().expect("接了标准输出"))
            .read_line(&mut line)
            .expect("会话进程报了 pid");
        let session = line.trim().parse().expect("会话进程报的是 pid");
        Self {
            hop: child.id(),
            session,
            child,
        }
    }

    /// 托管事实里记的那一跳：包一层。
    fn as_hop(&self) -> crate::host::managed::Hop {
        crate::host::managed::Hop {
            pid: self.hop,
            wrapped: true,
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for WrappedHop {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

/// 会话事实里权限档 · 模型那几格的字只问记录那一家的起会话面：认不出是哪一家 ⇒ 三格都 `null`（不借注册表里的头一家）；
/// 那一家没有那一格（Codex 没有模型的字 · 替身家没有权限档那一面）⇒ 那一格 `null`；正控：Claude 三格都有字。
#[test]
fn facts_words_come_only_from_the_family_that_has_them() {
    use crate::agents::{claudecode, codex, LaunchFace};
    use crate::faces::sessions::history::history_face::dress_words_among;
    use crate::observe::recognize::facts::{LimitFrom, SessionFacts, UsageFact};
    let facts = |agent: Option<&str>| SessionFacts {
        agent: agent.map(Into::into),
        permission_mode: Some("default".into()),
        usage: Some(UsageFact::new(
            1,
            Some("claude-opus-4-1-20250805".into()),
            1,
            (200_000, LimitFrom::Assumed),
        )),
        ..Default::default()
    };
    let words = |f: &SessionFacts| {
        (
            f.permission_mode_text.is_some(),
            f.model_text.is_some(),
            f.model_pick.clone(),
        )
    };
    let real = crate::agents::REGISTRY;
    let mut f = facts(Some(claudecode::AGENT_KIND));
    dress_words_among(&mut f, real);
    assert_eq!(
        words(&f),
        (true, true, Some("opus".into())),
        "正控：Claude 三格都有字"
    );
    let mut f = facts(None);
    dress_words_among(&mut f, real);
    assert_eq!(words(&f), (false, false, None), "认不出是哪一家 ⇒ 三格都缺");
    let mut f = facts(Some(codex::AGENT_KIND));
    dress_words_among(&mut f, real);
    assert_eq!(
        (words(&f).1, words(&f).2),
        (false, None),
        "Codex 没有模型的字"
    );
    let mut bare = claudecode::ADAPTER;
    bare.launch = bare.launch.map(|l| LaunchFace {
        permission: None,
        ..l
    });
    let mut f = facts(Some(claudecode::AGENT_KIND));
    dress_words_among(&mut f, &[bare]);
    assert_eq!(
        words(&f),
        (false, true, Some("opus".into())),
        "那一家没有权限档那一面 ⇒ 只那一格缺"
    );
}

/// ★ `accounts-list` 的宿主照这台的配置文件给每号填命令名（[`with_commands_of`]）：认作号 `a` 的那一段进 `a` 那一行，
/// 删号确认框「删除」行末项带它；别的号没有命令名。
#[test]
fn the_accounts_list_host_fills_each_accounts_commands_from_the_profiles_file() {
    use backend_control::sessions::launch::aliases::test_support::HomeDoor;
    let home = test_home::scratch("acct-commands");
    let path =
        backend_control::sessions::launch::aliases::profiles_file(&home.display().to_string())
            .unwrap();
    std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[mine]\naccount = \"a\"\nhosted = true\n[plain]\ncwd = \"/w\"\n",
    )
    .unwrap();
    let mut v = listed(&["a", "z"]);
    with_commands_of(&mut v, &HomeDoor(home.clone()));
    assert_eq!(v.accounts[0].commands, vec!["mine".to_string()]);
    let last = v.accounts[0].remove_ask.rows[0].items.last().cloned();
    assert_eq!(
        last,
        Some(copy_core::copy_text(
            "acctPage.remove.commands",
            &[("names", "mine")]
        )),
        "删号确认框「删除」行末项"
    );
    assert!(v.accounts[1].commands.is_empty(), "z 没有命令名");
    let _ = std::fs::remove_dir_all(&home);
}
