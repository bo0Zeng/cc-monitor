use super::*;

// 判据照线上的样子读（成品过一遍真序列化器）：下面三个把有类型的那几个口包成 JSON，盖住 `super::*` 里的同名口。
fn record_lines<'b>(
    reader: &mut Reader<'_>,
    path: &Path,
    seq: u64,
    lines: impl IntoIterator<Item = (&'b [u8], u64, Option<u64>)>,
) -> (Vec<Value>, u64) {
    let (got, next) = super::record_lines(reader, path, seq, lines);
    (
        got.iter()
            .map(|l| serde_json::to_value(l).unwrap())
            .collect(),
        next,
    )
}

fn record_lines_of_page(
    reader: &mut Reader<'_>,
    path: &Path,
    seq: u64,
    offset: u64,
    bytes: &[u8],
) -> (Vec<Value>, u64) {
    let (got, next) = super::record_lines_of_page(reader, path, seq, offset, bytes);
    (
        got.iter()
            .map(|l| serde_json::to_value(l).unwrap())
            .collect(),
        next,
    )
}

fn run_rows(reader: &mut Reader<'_>, offset: u64, bytes: &[u8]) -> Vec<Value> {
    super::run_rows(reader, offset, bytes)
        .iter()
        .map(|r| serde_json::to_value(r).unwrap())
        .collect()
}

/// 行摘要按线上的样子看（`ReadRow` 经 serde）。
fn rows_v(reader: &mut Reader<'_>, offset: u64, bytes: &[u8]) -> Vec<Value> {
    rows_of(reader, offset, bytes)
        .into_iter()
        .map(|r| serde_json::to_value(r).unwrap())
        .collect()
}

fn claude() -> RecordFace {
    crate::agents::claudecode::RECORDS
}

fn rd(face: &RecordFace) -> Reader<'_> {
    Reader::new(face, Default::default())
}

const USER: &str = r#"{"type":"user","uuid":"u1","timestamp":"t","cwd":"/w","message":{"role":"user","content":"q"}}"#;
const MODE: &str = r#"{"type":"mode","mode":"normal"}"#;

/// 行摘要：每个可计行一条；末端是含 `\n` 之后那个字节（CRLF 的 `\r` 计在内）· 残尾 `null` · 空白行不占 ·
/// 不进界面的只有 `{end, hash}`。
#[test]
fn rows_carry_exact_ends_and_only_displayable_messages() {
    let page = format!("{USER}\r\n\n  \n{MODE}\n{{torn");
    let face = claude();
    let rows = rows_v(&mut rd(&face), 100, page.as_bytes());
    assert_eq!(rows.len(), 3, "{rows:?}");
    let u = USER.len() as u64 + 2;
    assert_eq!(rows[0]["end"], 100 + u);
    assert_eq!(rows[0]["cwd"], "/w");
    assert_eq!(rows[0]["record"]["id"], "u1");
    assert_eq!(rows[1]["end"], 100 + u + 1 + 3 + MODE.len() as u64 + 1);
    assert!(
        rows[1].get("record").is_none(),
        "没有读者的元数据记录不带成品"
    );
    assert!(rows[2]["end"].is_null(), "残尾没有末端");
    // 摘要只看正文（去掉 `\r`）：同一行 LF / CRLF 两种收尾摘要相同。
    assert_eq!(rows[0]["hash"], line_hash(USER.as_bytes()));
}

/// 记录行：第 k 个可计行是 `seq + k`，只出进界面的那些；`nextSeq` 数的是可计行。
#[test]
fn record_lines_number_countable_lines_and_keep_only_displayable() {
    let page = format!("{MODE}\n\n{USER}\n");
    let face = claude();
    let (lines, next) = record_lines_of_page(
        &mut rd(&face),
        std::path::Path::new("/p/abc.jsonl"),
        7,
        0,
        page.as_bytes(),
    );
    assert_eq!(next, 9);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["seq"], 8);
    assert_eq!(lines[0]["session_id"], "abc");
    assert_eq!(lines[0]["path"], "/p/abc.jsonl");
    assert_eq!(lines[0]["record"]["t"], "said");
}

/// 落在 Codex 记录根下 ⇒ Codex 那一家解释；否则 ⇒ 记录树那一家（Claude）。
#[test]
fn the_record_face_follows_the_root_the_file_lives_under() {
    let codex_msg = r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"hi"}]}}"#;
    fn codex_home() -> Option<std::path::PathBuf> {
        Some(std::path::PathBuf::from("/codex-home"))
    }
    fn codex_roots(homes: &[crate::agents::AccountHome]) -> Vec<std::path::PathBuf> {
        homes
            .iter()
            .map(|_| std::path::PathBuf::from("/codex-root"))
            .collect()
    }
    fn no_sessions(_: &[crate::agents::AccountHome]) -> Vec<crate::agents::SynthSession> {
        Vec::new()
    }
    fn no_excerpt(_: &std::path::Path) -> String {
        String::new()
    }
    fn home() -> Option<std::path::PathBuf> {
        None
    }
    fn bare(kind: &'static str) -> crate::agents::Adapter {
        crate::agents::Adapter {
            kind,
            display_name: None,
            home,
            account_env: None,
            assets: None,
            history: None,
            upstream: None,
            mcp: None,
            footprint: None,
            accounts: None,
            records: None,
            processes: None,
            launch: None,
            compact_request: None,
            clear_request: None,
            shell_prefix: None,
            local: None,
            live: crate::agents::LiveBy::Unknown,
            asks: None,
            attach: None,
        }
    }
    let reg = [
        crate::agents::Adapter {
            history: Some(crate::agents::HistoryFace {
                sessions: no_sessions,
                excerpt: no_excerpt,
                roots: codex_roots,
            }),
            records: Some(crate::agents::codex::RECORDS),
            home: codex_home,
            ..bare("codex-like")
        },
        crate::agents::Adapter {
            records: Some(claude()),
            ..bare("claude-like")
        },
    ];
    let face =
        crate::agents::record_face_among(&reg, std::path::Path::new("/codex-root/2026/x.jsonl"))
            .expect("Codex 根下的文件没人认");
    let p = (face.parse)(&crate::agents::Line::new(codex_msg, 0))
        .unwrap()
        .unwrap();
    let r = p.record.expect("Codex 那一家没出记录").rec;
    assert_eq!((r.agent.as_str(), &r.body), ("codex", &r.body));
    assert!(matches!(r.body, crate::agents::record::Body::Reply { .. }));
    let face = crate::agents::record_face_among(
        &reg,
        std::path::Path::new("/home/u/.claude/projects/a/s.jsonl"),
    )
    .expect("记录树下的文件没人认");
    let p = (face.parse)(&crate::agents::Line::new(USER, 0))
        .unwrap()
        .unwrap();
    assert_eq!(p.cwd.as_deref(), Some("/w"));
    assert_eq!(p.record.unwrap().rec.agent, "claude");
    // Codex 的事件行 ⇒ 不出记录（不上线）；空行两家都 `Ok(None)`。
    let evt =
        r#"{"timestamp":"t","type":"event_msg","payload":{"type":"task_complete","turn_id":"x"}}"#;
    let p = (crate::agents::codex::RECORDS.parse)(&crate::agents::Line::new(evt, 0))
        .unwrap()
        .unwrap();
    assert!(p.record.is_none());
    assert!(
        (crate::agents::codex::RECORDS.parse)(&crate::agents::Line::new("  ", 0))
            .unwrap()
            .is_none()
    );
    assert!((claude().parse)(&crate::agents::Line::new("", 0))
        .unwrap()
        .is_none());
}

// 拿帧面那一层的投影（`faces::project`）去剥一页成品的那两条挂主 crate：`body_on_upper_tests.rs`。

const ENQ: &str = r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-01-02T03:00:00.000Z","content":"also this"}"#;
const REM: &str = r#"{"type":"queue-operation","operation":"remove","timestamp":"2026-01-02T03:02:00.000Z","content":"also this","reason":"absorbed_mid_turn","commandUuid":"c1"}"#;
const SLIPPED: &str = r#"{"type":"attachment","uuid":"q1","parentUuid":"u1","timestamp":"2026-01-02T03:00:00.000Z","attachment":{"type":"queued_command","prompt":"also this","source_uuid":"c1","commandMode":"prompt","origin":{"kind":"human"}}}"#;

/// 一轮中途插进去的那一句：排队那几行（进队 · 被吸进那一轮）不出记录；紧跟着的那一行 attachment 出一条人说的，
/// 身份 ＝ 它自己的 uuid，时刻 ＝ 它自己的（就是打字那一刻）——按页 · 按行摘要两条读路一样，不靠往回看去配。
#[test]
fn a_line_slipped_in_mid_turn_comes_out_once_with_its_own_identity_and_moment() {
    let face = claude();
    let at = std::path::Path::new("/p/q.jsonl");
    let page = format!("{ENQ}\n{USER}\n{REM}\n{SLIPPED}\n");
    let (lines, _) = record_lines_of_page(&mut rd(&face), at, 0, 0, page.as_bytes());
    let got: Vec<(&str, &str, &str)> = lines
        .iter()
        .filter(|l| l.get("record").is_some())
        .map(|l| {
            let r = &l["record"];
            (
                r["t"].as_str().unwrap_or(""),
                r["id"].as_str().unwrap_or(""),
                r["at"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("said", "u1", "t"),
            ("said", "q1", "2026-01-02T03:00:00.000Z")
        ],
        "{lines:?}"
    );
    let rows: Vec<_> = rows_v(&mut rd(&face), 0, page.as_bytes())
        .into_iter()
        .filter(|r| r.get("record").is_some())
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[1]["record"]["id"], "q1");
}

/// 没有自己身份的那几条（标题）`id` 按这一行的起点偏移合成：各条读路（按页 · 按行摘要）给出的一样、互不相撞。
#[test]
fn records_without_their_own_id_get_one_from_where_the_line_starts() {
    let face = claude();
    let title = r#"{"type":"ai-title","aiTitle":"x","sessionId":"s"}"#;
    let renamed = r#"{"type":"custom-title","customTitle":"y","sessionId":"s"}"#;
    let page = format!("{title}\n{renamed}\n");
    let rows = rows_v(&mut rd(&face), 1000, page.as_bytes());
    let (lines, _) = record_lines_of_page(
        &mut rd(&face),
        std::path::Path::new("/p/s.jsonl"),
        0,
        1000,
        page.as_bytes(),
    );
    let ids: Vec<_> = rows.iter().map(|r| r["record"]["id"].clone()).collect();
    assert_eq!(
        ids,
        [
            serde_json::json!("@1000"),
            serde_json::json!(format!("@{}", 1001 + title.len()))
        ]
    );
    let ids2: Vec<_> = lines.iter().map(|l| l["record"]["id"].clone()).collect();
    assert_eq!(ids, ids2);
}

/// 认不出的行：相邻、同一个原因同一个类型的并成一条（`count` 记几条、`text` 带数）；中间隔着不上屏的行也算相邻；
/// 换了类型 ⇒ 另起一条。行摘要里被并掉的那一行照占号、不带记录；记录行与子运行那一页只出并好的那一条。
#[test]
fn adjacent_unread_lines_fold_into_one() {
    // 带链上身份（没身份的未知类型是簿记行、不成卡，`record_of_tests::a_bookkeeping_line_without_identity_is_no_card`）。
    const NEW: &str = r#"{"type":"brand-new","uuid":"n","sessionId":"s"}"#;
    const OTHER: &str = r#"{"type":"other-new","uuid":"o","sessionId":"s"}"#;
    let page = format!("{NEW}\n{MODE}\n{NEW}\n{NEW}\n{OTHER}\n{USER}\n{NEW}\n");
    let face = claude();
    let rows = rows_v(&mut rd(&face), 0, page.as_bytes());
    let recs: Vec<&Value> = rows.iter().filter_map(|r| r.get("record")).collect();
    let shape: Vec<(String, u64)> = recs
        .iter()
        .map(|r| {
            (
                format!(
                    "{}:{}",
                    r["t"].as_str().unwrap(),
                    r["type"].as_str().unwrap_or("")
                ),
                r["count"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    let want = vec![
        ("unread:brand-new".to_string(), 3),
        ("unread:other-new".to_string(), 1),
        ("said:".to_string(), 0),
        ("unread:brand-new".to_string(), 1),
    ];
    assert_eq!(shape, want, "{rows:?}");
    assert_eq!(rows.len(), 7, "每个可计行仍占一条");
    assert!(
        recs[0]["text"].as_str().unwrap().contains('3'),
        "{}",
        recs[0]["text"]
    );

    let p = std::path::Path::new("/x/projects/-p/s.jsonl");
    // 第 i 行的末端记成 100 + i：并好的那一条末端跟到被并的最后一行（第 3 行）。
    let lines: Vec<(&[u8], u64, Option<u64>)> = page
        .lines()
        .enumerate()
        .map(|(i, l)| (l.as_bytes(), 0, Some(100 + i as u64)))
        .collect();
    let (out, next) = record_lines(&mut rd(&face), p, 10, lines);
    let seqs: Vec<u64> = out.iter().map(|l| l["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, [10, 14, 15, 16], "并好的那一条用第一行的行号");
    let ends: Vec<u64> = out.iter().map(|l| l["end"].as_u64().unwrap()).collect();
    assert_eq!(
        ends,
        [103, 104, 105, 106],
        "并好的那一条末端是被并的最后一行的"
    );
    assert_eq!(next, 17);
    assert_eq!(out[0]["record"]["count"], 3);

    let runs = run_rows(&mut rd(&face), 0, page.as_bytes());
    assert_eq!(runs.len(), 4);
    assert_eq!(runs[0]["record"]["count"], 3);
}

/// 从尾巴往前读一页（`history-run` 的 `tail` / `before`）：切在行头、整行交出；起点 `from` 拿去当下一次的 `before`，
/// 一页一页往前拼起来 == 整份；残尾（没写完的最后一行）不交；一行比一页还长 ⇒ 往前续读到它的行头，过 `line_cap` 就拒。
#[test]
fn read_back_pages_from_the_tail_cut_at_line_starts() {
    let home = std::env::temp_dir().join(format!("body-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let lines: Vec<String> = (0..40)
        .map(|i| format!("{{\"n\":{i},\"pad\":\"{}\"}}\n", "x".repeat(i % 7 * 5)))
        .collect();
    let whole: String = lines.concat();
    let p = dir.join("s.jsonl");
    std::fs::write(&p, format!("{whole}{{\"torn\":")).unwrap();
    let path = p.to_string_lossy().into_owned();
    let last = read_back(&home, &path, None, 120, 1 << 20).unwrap();
    assert_eq!(last.end, whole.len() as u64, "残尾不交");
    assert!(last.from > 0 && last.bytes.len() <= 120);
    assert!(whole[..last.from as usize].ends_with('\n'), "切在行头");
    let mut got = Vec::new();
    let mut before = None;
    loop {
        let pg = read_back(&home, &path, before, 120, 1 << 20).unwrap();
        got.insert(0, String::from_utf8(pg.bytes).unwrap());
        if pg.from == 0 {
            break;
        }
        before = Some(pg.from);
    }
    assert_eq!(got.concat(), whole, "往前一页页拼起来就是整份");
    // 一行比一页长：往前续读到它的行头。
    let long = format!("{{\"a\":1}}\n{{\"big\":\"{}\"}}\n", "y".repeat(500));
    std::fs::write(&p, &long).unwrap();
    let pg = read_back(&home, &path, None, 64, 1 << 20).unwrap();
    assert_eq!(pg.from, 8);
    assert_eq!(pg.end, long.len() as u64);
    assert!(!pg.more, "末行写完了 ⇒ 后面没有了");
    assert!(last.more, "有残尾 ⇒ end 之后还有字节");
    assert_eq!(
        read_back(&home, &path, None, 64, 100)
            .unwrap_err()
            .code
            .as_deref(),
        Some("oversized_line")
    );
    let _ = std::fs::remove_dir_all(&home);
}

// ───────────── 一步用时：出页时配对 ─────────────
// 夹具只造结构（调用 id、时刻、一句占位的输出），不采任何真会话正文。

/// 一条回复：一次工具调用 `id`，时刻 `ts`。
fn call_line(id: &str, ts: &str) -> String {
    format!(
        r#"{{"type":"assistant","uuid":"a-{id}","timestamp":"{ts}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"true"}}}}]}}}}"#
    )
}

/// 一条结果：`id` 那次调用的结果，时刻 `ts`。
fn result_line(id: &str, ts: &str) -> String {
    format!(
        r#"{{"type":"user","uuid":"u-{id}","timestamp":"{ts}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"x"}}]}}}}"#
    )
}

const T0: &str = "2026-01-01T00:00:00.000Z";
const T90: &str = "2026-01-01T00:01:30.000Z";

/// 成品里那一格结果（最后一条带 `record.results.<id>` 的）。
fn result_cell(rows: &[Value], id: &str) -> Value {
    rows.iter()
        .rev()
        .find_map(|l| l["record"]["results"].get(id).cloned())
        .unwrap_or_else(|| panic!("没有 {id} 的结果那一格: {rows:?}"))
}

/// 一份文件（在临时目录里），回它的路径与 `marker` 那一行的起点。
fn back_file(name: &str, body: &str, marker: &str) -> (std::path::PathBuf, u64) {
    let dir = std::env::temp_dir().join(format!("body-steppage-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s.jsonl");
    std::fs::write(&p, body).unwrap();
    let at = body.find(marker).unwrap() as u64;
    (p, at)
}

/// 同一页里调用与结果隔 90 秒 ⇒ 结果那一格带写好的用时（线上只有 `text` 那一句）；三种成品一个样。
#[test]
fn a_result_on_the_same_page_as_its_call_carries_the_step_duration() {
    let page = format!("{}\n{}\n", call_line("c1", T0), result_line("c1", T90));
    let face = claude();
    let want = copy_core::short_duration(90_000);
    let (lines, _) = record_lines_of_page(
        &mut rd(&face),
        std::path::Path::new("/p/abc.jsonl"),
        0,
        0,
        page.as_bytes(),
    );
    let c = result_cell(&lines, "c1");
    assert_eq!(c["text"], want.as_str(), "{c}");
    assert!(c.get("timed").is_none(), "线上不带耗时那一形：{c}");
    let rows = rows_v(&mut rd(&face), 0, page.as_bytes());
    assert_eq!(result_cell(&rows, "c1")["text"], want.as_str());
    let runs = run_rows(&mut rd(&face), 0, page.as_bytes());
    assert_eq!(result_cell(&runs, "c1")["text"], want.as_str());
}

/// 调用在前一页、离这一页起点不到一页的额度 ⇒ 往回读那一段配上，照样写好用时。
#[test]
fn a_call_within_one_page_before_the_page_start_still_times_its_result() {
    let res = result_line("c2", T90);
    let body = format!(
        "{}\n{}\n{USER}\n{res}\n",
        call_line("other", T0),
        call_line("c2", T0),
    );
    let (file, at) = back_file("near", &body, &res);
    let face = claude();
    let page = &body.as_bytes()[at as usize..];
    let (lines, _) = record_lines_of_page(&mut rd(&face).back(&file, 4096), &file, 0, at, page);
    let c = result_cell(&lines, "c2");
    assert_eq!(c["text"], copy_core::short_duration(90_000).as_str(), "{c}");
    let rows = rows_v(&mut rd(&face).back(&file, 4096), at, page);
    assert_eq!(
        result_cell(&rows, "c2")["text"],
        copy_core::short_duration(90_000).as_str()
    );
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// 调用在一页额度以外 ⇒ 再往前不读：不写用时，照没有用时的那一形（线上也没有带耗时那一形）。
#[test]
fn a_call_beyond_one_page_before_the_page_start_leaves_the_result_untimed() {
    let res = result_line("c3", T90);
    let filler: String = (0..20).map(|_| format!("{USER}\n")).collect();
    let body = format!("{}\n{filler}{res}\n", call_line("c3", T0));
    let (file, at) = back_file("far", &body, &res);
    let face = claude();
    let page = &body.as_bytes()[at as usize..];
    // 额度够到填充那一段的中间，够不到调用那一行。
    let budget = filler.len() - USER.len() / 2;
    let (lines, _) = record_lines_of_page(&mut rd(&face).back(&file, budget), &file, 0, at, page);
    let c = result_cell(&lines, "c3");
    assert_eq!(c["text"], "", "{c}");
    assert!(c.get("timed").is_none(), "{c}");
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

/// 一份 `n` 行的记录（结构占位）落在家目录的记录树下，回家目录与路径。
fn many_lines(tag: &str, n: usize) -> (std::path::PathBuf, String) {
    let home = test_home::scratch(tag);
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::new();
    for k in 0..n {
        text.push_str(&format!(
            r#"{{"type":"user","uuid":"u-{k:06}","timestamp":"t","message":{{"role":"user","content":"p{k:06}"}}}}"#
        ));
        text.push('\n');
    }
    let p = dir.join(format!("{tag}.jsonl"));
    std::fs::write(&p, text).unwrap();
    (home, p.to_string_lossy().into_owned())
}

/// 按行号取尾部一小段：读的字节跟取的那一段同量级、跟整份多大无关（大的那份是小的四倍、行一样宽，读的一样多）；取回的就是那几行。
#[test]
fn lines_by_number_read_only_around_the_asked_span() {
    let mut read = Vec::new();
    for (tag, n) in [("lines-near-small", 5_000usize), ("lines-near-big", 20_000)] {
        let (home, path) = many_lines(tag, n);
        let homes = crate::agents::IntoHomes::into_homes(&home);
        let from = n as u64 - 3;
        let (page, got) = read_lines_counted(&homes, &path, from, None, 1 << 20, 1 << 20).unwrap();
        let want: Vec<String> = (n - 3..n)
            .map(|k| format!(r#"{{"type":"user","uuid":"u-{k:06}","timestamp":"t","message":{{"role":"user","content":"p{k:06}"}}}}"#))
            .collect();
        assert_eq!(page.lines, want, "{tag}");
        assert!(page.eof, "{tag}");
        assert!(got < 64 << 10, "{tag}：取 3 行读了 {got} 字节");
        read.push(got);
        let _ = std::fs::remove_dir_all(&home);
    }
    assert_eq!(read[0], read[1], "读的量跟着整份变大了");
}

/// 取到起点以后文件被截短 · 整份换掉（起点越过末尾 · 落在一行中间）⇒ 那个起点作废、照实从头数：交的就是此刻文件里的那几行。
#[test]
fn a_start_taken_before_the_file_shrank_is_not_read_from() {
    let (home, path) = many_lines("lines-shrunk", 40);
    let homes = crate::agents::IntoHomes::into_homes(&home);
    let line = |k: usize, w: &str| {
        format!(
            r#"{{"type":"user","uuid":"u-{k:06}","timestamp":"t","message":{{"role":"user","content":"{w}{k}"}}}}"#
        )
    };
    for (shape, k_new, width) in [("越过末尾", 3usize, "q"), ("落在行中", 40, "wider-")] {
        let (target, seek) = crate::observe::query::locate::line_seek(&homes, &path, 30).unwrap();
        assert!(seek.0 > 0, "{shape}：起点该在文件中间");
        let text: String = (0..k_new).map(|k| line(k, width) + "\n").collect();
        std::fs::write(&target, text).unwrap();
        let (page, _) = read_lines_after(&target, seek, 1, Some(3), 1 << 20, 1 << 20).unwrap();
        assert_eq!(page.lines, vec![line(1, width), line(2, width)], "{shape}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// 记录路径上放一个目录（打得开、读不了：`EISDIR`），回家目录 · 那条路径 · 读不动时该说的那一句。
/// 目录里放一份东西：有的文件系统上空目录的长度是 0，读的那几处会当「没东西可读」直接回空。
#[cfg(unix)]
fn unreadable_record(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, String) {
    let home = test_home::scratch(tag);
    let dir = home.join("projects").join("-p").join("s-dir.jsonl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("x"), b"x").unwrap();
    assert!(
        std::fs::metadata(&dir).unwrap().len() > 0,
        "目录长度是 0，夹具不成立"
    );
    let dir = dir.canonicalize().unwrap();
    let want = copy_text(
        "reason.fs.readFailed",
        &[
            ("path", &dir.display().to_string()),
            (
                "why",
                &copy_core::io_reason(std::io::ErrorKind::IsADirectory),
            ),
        ],
    );
    (home, dir, want)
}

/// 读不动的那一份：码 `failed`，那一句恰是 `want`，原话里有哪一步（`step`）。
#[cfg(unix)]
fn assert_read_failed(got: Said, want: &str, step: &str, what: &str) {
    assert_eq!(got.code.as_deref(), Some("failed"), "{what}：{got:?}");
    assert_eq!(got.said, want, "{what}");
    assert!(
        got.raw.as_deref().is_some_and(|r| r.contains(step)),
        "{what}：哪一步没进原话：{got:?}"
    );
}

/// 按路径读正文读不动 ⇒ `failed`：那一句是 `reason.fs.readFailed`（路径 · 原因词），哪一步与下层的错误文字进原话、不上那一句。
#[cfg(unix)]
#[test]
fn a_record_that_cannot_be_read_says_read_failed_with_the_path_and_keeps_the_step_as_raw() {
    let (home, dir, want) = unreadable_record("body-unreadable");
    let path = dir.to_string_lossy().into_owned();
    let homes = crate::agents::IntoHomes::into_homes(&home);
    let page = read_page(&homes, &path, 0, None, 1 << 10, 1 << 10).map(drop);
    assert_read_failed(page.unwrap_err(), &want, "read failed", "read_page");
    let back = read_back(&homes, &path, None, 1 << 10, 1 << 10).map(drop);
    assert_read_failed(back.unwrap_err(), &want, "read failed", "read_back");
    let _ = std::fs::remove_dir_all(&home);
}

/// 按行号读、扫到一半读坏了：`read_lines_at` 只知道原因词，`read_lines_after` 补上是哪一份 ⇒ 同一句 `reason.fs.readFailed`，
/// 原话是扫描那一步的。
#[cfg(unix)]
#[test]
fn a_scan_that_breaks_names_the_record_it_was_reading() {
    let (home, dir, want) = unreadable_record("body-scan-unreadable");
    let got = read_lines_after(&dir, (0, 0), 0, None, 1 << 10, 1 << 10).map(drop);
    assert_read_failed(got.unwrap_err(), &want, "scan failed", "read_lines_after");
    let _ = std::fs::remove_dir_all(&home);
}

// ───────────── 按路径读记录的那几问：失败那一句走文案表、英文进原话 ─────────────

/// 那一份：码不管，那一句恰是 `want`，原话里有 `raw`。
fn assert_said(got: Said, want: &str, raw: &str, what: &str) {
    assert_eq!(got.said, want, "{what}：{got:?}");
    assert!(
        got.raw.as_deref().is_some_and(|r| r.contains(raw)),
        "{what}：英文那一句没进原话：{got:?}"
    );
}

/// 路径在记录树外 · 不是会话文件 ⇒ `beHistoryQuery.path.refused`（路径），围栏的英文进原话。
#[test]
fn a_path_the_fence_refuses_says_so_from_the_copy_table_for_every_read() {
    use crate::observe::query::{locate, tail};
    let home = test_home::scratch("said-refused");
    let elsewhere = home.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let outside = elsewhere.join("s.jsonl");
    std::fs::write(&outside, format!("{USER}\n")).unwrap();
    let proj = home.join("projects").join("-p");
    std::fs::create_dir_all(&proj).unwrap();
    let txt = proj.join("notes.txt");
    std::fs::write(&txt, "x\n").unwrap();
    let homes = crate::agents::IntoHomes::into_homes(&home);
    for (p, raw) in [(&outside, "refusing"), (&txt, "non-jsonl")] {
        let path = p.to_string_lossy().into_owned();
        let want = copy_text("beHistoryQuery.path.refused", &[("path", &path)]);
        let limits = Vec::new();
        let all: Vec<(&str, Said)> = vec![
            (
                "tail_now",
                tail::tail_now(&homes, &path, 10).map(drop).unwrap_err(),
            ),
            (
                "mark_at",
                tail::mark_at(&homes, &path, 0, 1, 1 << 10)
                    .map(drop)
                    .unwrap_err(),
            ),
            (
                "cold_scan",
                locate::cold_scan(&homes, &path).map(drop).unwrap_err(),
            ),
            (
                "scan_from",
                locate::scan_from(&homes, &path, 0).map(drop).unwrap_err(),
            ),
            (
                "facts",
                locate::facts(&homes, &path, &limits, None)
                    .map(drop)
                    .unwrap_err(),
            ),
            (
                "open_session_at",
                locate::open_session_at(&homes, &path, 0)
                    .map(drop)
                    .unwrap_err(),
            ),
            (
                "session_path_at",
                locate::session_path_at(&homes, &path)
                    .map(drop)
                    .unwrap_err(),
            ),
        ];
        for (what, got) in all {
            assert_said(got, &want, raw, what);
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// 路径上是读不动的东西（目录）⇒ `reason.fs.readFailed`（路径 · 原因词），哪一步进原话。
#[cfg(unix)]
#[test]
fn a_record_that_cannot_be_read_says_read_failed_for_every_read() {
    use crate::observe::query::{locate, tail};
    let (home, dir, want) = unreadable_record("said-unreadable");
    let path = dir.to_string_lossy().into_owned();
    let homes = crate::agents::IntoHomes::into_homes(&home);
    let limits = Vec::new();
    let all: Vec<(&str, Said, &str)> = vec![
        (
            "tail_now",
            tail::tail_now(&homes, &path, 10).map(drop).unwrap_err(),
            "scan failed",
        ),
        (
            "mark_at",
            tail::mark_at(&homes, &path, 0, 1, 1 << 10)
                .map(drop)
                .unwrap_err(),
            "read failed",
        ),
        (
            "cold_scan",
            locate::cold_scan(&homes, &path).map(drop).unwrap_err(),
            "scan failed",
        ),
        (
            "scan_from",
            locate::scan_from(&homes, &path, 0).map(drop).unwrap_err(),
            "scan failed",
        ),
        (
            "facts",
            locate::facts(&homes, &path, &limits, None)
                .map(drop)
                .unwrap_err(),
            "scan failed",
        ),
    ];
    for (what, got, raw) in all {
        assert_said(got, &want, raw, what);
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// 续取请求的 `from` 越过文件长度 ⇒ `beHistoryQuery.from.pastEnd`（起点 · 长度），英文那一句进原话。
#[test]
fn a_resume_point_past_the_end_says_so_from_the_copy_table() {
    let home = test_home::scratch("said-past-end");
    let proj = home.join("projects").join("-p");
    std::fs::create_dir_all(&proj).unwrap();
    let p = proj.join("s.jsonl");
    std::fs::write(&p, format!("{USER}\n")).unwrap();
    let len = std::fs::metadata(&p).unwrap().len();
    let path = p.to_string_lossy().into_owned();
    let homes = crate::agents::IntoHomes::into_homes(&home);
    let from = len + 1;
    let want = copy_text(
        "beHistoryQuery.from.pastEnd",
        &[("from", &from.to_string()), ("len", &len.to_string())],
    );
    let got = crate::observe::query::locate::scan_from(&homes, &path, from)
        .map(drop)
        .unwrap_err();
    assert_said(got, &want, "past EOF", "scan_from");
    let _ = std::fs::remove_dir_all(&home);
}

// ───────────── 按调用找子运行：先查扫描图、坏行跳过 ─────────────

/// 一行不是 UTF-8 的记录行（里头带着要找的那个调用 id，按字符串读的会在这里停）。
const BAD: &[u8] = b"{\"type\":\"user\",\"x\":\"t1 \xff\xfe\"}\n";

/// 父记录里派出 `t1`、交回说子运行是 `f1` 的那一行。
const LINK: &str = r#"{"type":"user","uuid":"r1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]},"toolUseResult":{"agentId":"f1","status":"completed"}}"#;

/// 子运行 `f1` 记录里认得出它是哪个运行的那一行。
const KID: &str = r#"{"type":"user","uuid":"c1","isSidechain":true,"agentId":"f1","message":{"role":"user","content":"p"}}"#;

/// 家目录 · 父记录 · 子运行记录（父与子的内容照给的写）。
fn run_tree(
    tag: &str,
    parent: &[u8],
    kid: &[u8],
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let home = test_home::scratch(tag);
    let proj = home.join("projects").join("-p");
    let kids = proj.join("s1").join("subagents");
    std::fs::create_dir_all(&kids).unwrap();
    let p = proj.join("s1.jsonl");
    std::fs::write(&p, parent).unwrap();
    let c = kids.join("agent-f1.jsonl");
    std::fs::write(&c, kid).unwrap();
    (home, p.canonicalize().unwrap(), c.canonicalize().unwrap())
}

fn run_of(home: &Path, parent: &Path) -> Result<(std::path::PathBuf, String), Option<String>> {
    crate::observe::query::locate::run_source(home, &parent.to_string_lossy(), None, Some("t1"))
        .map(|(c, r)| (c.canonicalize().unwrap(), r))
        .map_err(|s| s.code)
}

/// 父记录里派出链接前面夹着一行不是 UTF-8 的 ⇒ 跳过它，照样找到那个子运行。
#[test]
fn a_run_is_found_past_a_line_that_is_not_utf8_in_the_parent() {
    let parent = [BAD, LINK.as_bytes(), b"\n"].concat();
    let kid = format!("{KID}\n");
    let (home, p, c) = run_tree("run-bad-parent", &parent, kid.as_bytes());
    assert_eq!(run_of(&home, &p), Ok((c, "f1".to_string())));
    let _ = std::fs::remove_dir_all(&home);
}

/// 子运行记录头几行里夹着一行不是 UTF-8 的 ⇒ 跳过它，照样认出它属于哪个运行。
#[test]
fn a_run_record_is_recognized_past_a_line_that_is_not_utf8_in_its_head() {
    let parent = format!("{LINK}\n");
    let kid = [BAD, KID.as_bytes(), b"\n"].concat();
    let (home, p, c) = run_tree("run-bad-kid", parent.as_bytes(), &kid);
    assert_eq!(run_of(&home, &p), Ok((c, "f1".to_string())));
    let _ = std::fs::remove_dir_all(&home);
}

/// 父记录那张扫描图留在进程里且没变 ⇒ 照图上说到子运行的那几行答：盘上那一行原地抹掉（长度 · 修改时刻照旧）也照样答出 `f1`。
#[test]
fn a_held_scan_map_of_the_parent_answers_without_reading_it() {
    let parent = format!("{USER}\n{LINK}\n");
    let kid = format!("{KID}\n");
    let (home, p, c) = run_tree("run-held-map", parent.as_bytes(), kid.as_bytes());
    let fam = crate::observe::record_scan::Family::of(crate::agents::claudecode::AGENT_KIND);
    let map = crate::observe::record_scan::global().get(&p, fam).unwrap();
    assert!(!map.runs().is_empty(), "前提：图上记着说到子运行的那一行");
    let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
    let blank = format!("{USER}\n{}\n", "x".repeat(LINK.len()));
    assert_eq!(blank.len(), parent.len());
    std::fs::write(&p, &blank).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(
        run_of(&home, &p),
        Ok((c, "f1".to_string())),
        "图留着却去读了盘上那一份"
    );
    let _ = std::fs::remove_dir_all(&home);
}
