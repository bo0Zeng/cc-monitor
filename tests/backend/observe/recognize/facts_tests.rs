//! # 阶段 C
//!
//! 核原文：「**『这个会话到目前为止是什么样』＝ 全会话事实 ＝ 读 json** …… 后端要提供的查询都是『读一遍文件』级别：
//! …… 改动文件集 / agent 列表 / 分叉血缘（没做）」（agent 列表今天是运行表，不在会话事实里）；「旁路记账员改读 json」。
//! 本族钉的是**口径**（逐格、从前端旧实现逐字搬来的那几条）与**接着算**（接力扫 == 一次扫完）。
//!
//! 夹具只造**结构**（记录类型、工具名、键名、占位串），不采任何真会话正文。

use super::*;
use crate::agents::beat::SAY_CHARS;
use serde_json::json;

/// [`needs_of`] 交的那一份（何时起等也在它上面：`since_ms`，后端只存这一份）。
fn shown_of(agent: Option<&str>, pending: &[PendingCall], wait: Option<&PidWait>) -> Option<Needs> {
    needs_of(agent, pending, wait)
}

/// 夹具都是记录树那一家的记录。
fn tree() -> &'static str {
    crate::agents::claudecode::AGENT_KIND
}

/// 每一行都不过快路、直接累加（「过滤 / 不过滤」对拍的那一侧）：一拍记进事实，翻成的通用记录记进通知组。
fn slow_all(text: &str) -> SessionFacts {
    let mut f = SessionFacts::default();
    let mut start = 0u64;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        if let Some(v) = crate::observe::lines::parse(body.as_bytes()) {
            if let Some(b) = crate::agents::beat_of(tree(), &v) {
                note_record(&mut f, tree(), &v, &b);
            }
            if let Some(r) = record_of(tree(), body, start) {
                note_notice(
                    &mut f,
                    &r,
                    crate::agents::run_of_record(tree(), &v).is_some(),
                );
            }
        }
        start += line.len() as u64;
    }
    f
}

/// 一份夹具会话：每条记录一行（`\n` 收尾）。
fn jsonl(records: &[Value]) -> String {
    records.iter().map(|r| format!("{r}\n")).collect()
}

/// 读 `r` 的完整行逐行累加到 `facts` 上（每行经 [`note_line`]，同事实尾巴接着读那一路），再按 `limits` · `relay` 定上下文上限。
fn scan_facts<R: std::io::BufRead>(
    r: R,
    mut facts: SessionFacts,
    limits: &ContextLimits,
    relay: Option<bool>,
) -> std::io::Result<SessionFacts> {
    let mut lines = crate::observe::lines::Lines::new(r, 0);
    while let Some(row) = lines.next()? {
        note_line(&mut facts, Some(tree()), row.body(), row.at);
    }
    settle_limit(&mut facts, limits, relay);
    Ok(facts)
}

fn scan_all(text: &str) -> SessionFacts {
    scan_facts(text.as_bytes(), SessionFacts::default(), &Vec::new(), None).unwrap()
}

fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({"type": "tool_use", "id": id, "name": name, "input": input})
}

fn assistant(blocks: Vec<Value>) -> Value {
    json!({"type": "assistant", "timestamp": "t-a", "message": {"content": blocks}})
}

fn result(id: &str) -> Value {
    json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "x"}]}})
}

/// 一份把三格都走到的夹具（结构占位；派出子运行的调用与它的结果也在，会话事实不认它们）。
fn mixed() -> Vec<Value> {
    vec![
        json!({"type": "system", "forkedFrom": {"sessionId": "sys-not-counted", "messageUuid": "m0"}}),
        json!({"type": "user", "forkedFrom": {"sessionId": "only-sid"}, "message": {"content": "q"}}),
        json!({"type": "user", "forkedFrom": {"sessionId": "src-1", "messageUuid": "m1"}, "message": {"content": "q"}}),
        assistant(vec![
            tool_use("e1", "Edit", json!({"file_path": "/p/a.ts"})),
            tool_use(
                "g1",
                "Task",
                json!({"description": "  look around  ", "subagent_type": "Explore"}),
            ),
        ]),
        json!({"type": "assistant", "message": {"model": "m-x", "usage": {"input_tokens": 3, "cache_creation_input_tokens": 4, "cache_read_input_tokens": 5}, "content": [{"type": "text", "text": "y"}]}}),
        assistant(vec![tool_use(
            "n1",
            "NotebookEdit",
            json!({"notebook_path": "/p/n.ipynb"}),
        )]),
        result("g1"),
        assistant(vec![
            tool_use("w1", "Write", json!({"file_path": "/p/b.ts"})),
            tool_use("e2", "Edit", json!({"file_path": "/p/a.ts"})),
            tool_use("g2", "Agent", json!({"prompt": "first line\nsecond"})),
        ]),
        json!({"type": "assistant", "message": {"usage": {"input_tokens": 0}, "content": []}}),
        json!({"type": "user", "forkedFrom": {"sessionId": "src-2", "messageUuid": "m2"}, "message": {"content": "q"}}),
        retry("rA1", 1),
        json!({"type": "system", "subtype": "local_command", "uuid": "x"}),
        retry("rA2", 2),
        json!({"type": "assistant", "uuid": "a9", "message": {"content": []}}),
        retry("rB1", 1),
    ]
}

/// 一次 API 重试（CLI 写的 `system` · `api_error` 那一形；结构占位）。
fn retry(uuid: &str, attempt: u32) -> Value {
    json!({"type": "system", "subtype": "api_error", "uuid": uuid, "retryAttempt": attempt, "maxRetries": 10, "error": {"status": 529}})
}

/// ★ 三格逐格：分叉只认 user/assistant 且两个键都在、首条锁定 · 改动文件近因序去重 · usage 取最后一条有效的。
#[test]
fn the_three_facts_follow_the_moved_rules() {
    let f = scan_all(&jsonl(&mixed()));
    assert_eq!(f.forked_from.as_deref(), Some("src-1"));
    assert_eq!(f.touched_files, vec!["/p/n.ipynb", "/p/b.ts", "/p/a.ts"]);
    // 监控板 peek 那一格「改过的文件 N」由这里跟着写好（界面照抄，不数）。
    assert_eq!(
        f.touched_text.as_deref(),
        Some(
            copy_core::copy_text(
                "gridMonitor.renderPeek.filesHead",
                &[("recentFilesCount", "3")]
            )
            .as_str()
        )
    );
    assert_eq!(
        f.usage,
        Some(UsageFact::new(
            12,
            Some("m-x".into()),
            12,
            (CONTEXT_EXTENDED, LimitFrom::Assumed)
        )),
        "全 0 的那条不算；model 缺 ⇒ null 的那条没出现在最后"
    );
}

/// 上界：改动文件超上界丢最久没碰的。
#[test]
fn every_list_is_bounded() {
    let recs: Vec<Value> = (0..TOUCHED_FILES_KEEP + 3)
        .map(|i| {
            assistant(vec![tool_use(
                "x",
                "Write",
                json!({"file_path": format!("/f{i}")}),
            )])
        })
        .collect();
    let f = scan_all(&jsonl(&recs));
    assert_eq!(f.touched_files.len(), TOUCHED_FILES_KEEP);
    assert_eq!(f.touched_files[0], "/f3");
    assert_eq!(
        f.touched_files.last().unwrap(),
        &format!("/f{}", TOUCHED_FILES_KEEP + 2)
    );
}

/// torn 残尾不看、不计进 `end`；空行、坏行照样推进 `end`。
#[test]
fn only_complete_lines_count() {
    let body = format!(
        "{}\n\nnot json\n{}",
        assistant(vec![tool_use("e", "Edit", json!({"file_path": "/p/a"}))]),
        "{\"type\":\"assistant\",\"message\":{\"usage\":{\"input_tokens\":9"
    );
    let f = scan_all(&body);
    assert_eq!(f.touched_files, vec!["/p/a"]);
    assert_eq!(f.usage, None, "残尾那条带 usage，但没写完 ⇒ 不算");
}

/// ★★ **接着算 == 一次扫完**：夹具在**每一个**行边界切成两段，前一段的成品（后端按路径留着的那一份累加器）
/// 接着扫后一段 ⇒ 与一次扫完逐格相等（两向：`assert_eq` 比整个结构）。
#[test]
fn resuming_from_any_line_boundary_equals_one_pass() {
    let mut recs = mixed();
    recs.extend((0..35).map(|i| assistant(vec![tool_use(&format!("k{i}"), "Task", json!({}))])));
    recs.push(result("k3"));
    recs.push(assistant(vec![]));
    let text = jsonl(&recs);
    let whole = scan_all(&text);
    let mut cuts = vec![0usize];
    cuts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    assert!(cuts.len() > recs.len(), "切点没取到");
    for cut in cuts {
        let head = scan_all(&text[..cut]);
        let resumed = scan_facts(&text.as_bytes()[cut..], head, &Vec::new(), None).unwrap();
        assert_eq!(resumed, whole, "在字节 {cut} 处接力，结果与一次扫完不同");
    }
}

/// ★ 快路只省时间、不改结果：同一批行，「先过 `could_matter` 再解析」与「每行都解析」逐格相等。
/// 样本特意放了会骗过粗糙过滤的行：工具结果里夹着 `"tool_use"` 字样、分叉锁定后又来一条 `forkedFrom`、
/// 工具结果。
#[test]
fn the_fast_path_never_changes_the_answer() {
    let mut recs = mixed();
    recs.push(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "zz", "content": "\"tool_use\" \"usage\""}]}}));
    recs.push(result("g2"));
    recs.push(result("g2"));
    recs.push(json!({"type": "attachment", "x": 1}));
    recs.push(json!({"type": "some-future-ledger", "sessionId": "s"}));
    recs.push(handback("fp-1", true));
    // 通知组：两条通知中间隔着一条旁注细条（快路得放过它，组才接得上）· 一条不说子运行的回复把组隔开。
    recs.push(notice("fp-n1", "fp-1", "completed", "t-n1"));
    recs.push(injected("fp-s", "t-s"));
    recs.push(notice("fp-n2", "fp-2", "failed", "t-n2"));
    recs.push(reply(
        "fp-a",
        "t-a",
        json!([{"type": "thinking", "thinking": "x"}]),
    ));
    recs.push(notice("fp-n3", "fp-3", "completed", "t-n3"));
    recs.push(mcp_delta(
        json!({"failedMcpServers": [{"name": "m-f", "error": "e"}]}),
    ));
    let text = jsonl(&recs);
    let fast = scan_all(&text);
    assert_eq!(fast.handed_back, ["fp-1"], "交回那一行没漏过快路");
    assert_eq!(fast.mcp.len(), 1, "MCP 那一行没漏过快路");
    assert_eq!(
        fast.notice_log
            .runs
            .iter()
            .map(|r| r.len())
            .collect::<Vec<_>>(),
        [2, 1],
        "通知组没被快路拆开"
    );
    assert_eq!(
        fast.quiet_unread.as_ref().map(|q| q.count),
        Some(1),
        "没身份的簿记行没漏过快路"
    );
    let slow = slow_all(&text);
    assert_eq!(fast, slow);
    // 正控：过滤真的在拦东西（不然上面那条等式是恒真）。
    let f = SessionFacts {
        forked_from: Some("x".into()),
        ..SessionFacts::default()
    };
    assert!(!could_matter(
        tree(),
        br#"{"type":"user","uuid":"u","forkedFrom":{"sessionId":"y"}}"#,
        &f
    ));
    assert!(!could_matter(
        tree(),
        br#"{"type":"user","uuid":"u","message":{"content":[{"type":"tool_result"}]}}"#,
        &f
    ));
}

/// 写类工具的口径 —— **逐条搬自前端被删的 `tests/frontend/ui/panorama/session-files.test.ts`**（七条，被测对象
/// `collectEditedFiles` 随搬家删了、口径住进本文件）：Edit / Write / MultiEdit 取 `file_path` · NotebookEdit 取
/// `notebook_path` · 非写类不收 · 多个全收保序 · 非 assistant 不收 · 畸形静默跳过 · Windows 路径原样收。
/// （单条记录内的顺序就是块序；去重 / 近因序那一格在 [`the_three_facts_follow_the_moved_rules`]。）
#[test]
fn edit_tools_rules_moved_from_the_frontend_suite() {
    let files = |recs: Vec<Value>| scan_all(&jsonl(&recs)).touched_files;
    let one = |name: &str, input: Value| files(vec![assistant(vec![tool_use("x", name, input)])]);
    assert_eq!(one("Edit", json!({"file_path": "/a.ts"})), vec!["/a.ts"]);
    assert_eq!(one("Write", json!({"file_path": "/b.rs"})), vec!["/b.rs"]);
    assert_eq!(
        one("MultiEdit", json!({"file_path": "/c.py"})),
        vec!["/c.py"]
    );
    assert_eq!(
        one("NotebookEdit", json!({"notebook_path": "/n.ipynb"})),
        vec!["/n.ipynb"]
    );
    assert!(files(vec![assistant(vec![
        tool_use("1", "Bash", json!({"command": "ls"})),
        tool_use("2", "Read", json!({"file_path": "/r.ts"})),
        tool_use("3", "Grep", json!({"pattern": "x"})),
    ])])
    .is_empty());
    assert_eq!(
        files(vec![assistant(vec![
            tool_use("1", "Edit", json!({"file_path": "/a"})),
            tool_use("2", "Bash", json!({"command": "x"})),
            tool_use("3", "Write", json!({"file_path": "/b"})),
        ])]),
        vec!["/a", "/b"]
    );
    assert!(files(vec![json!({"type": "user", "message": {"content": [tool_use("x", "Edit", json!({"file_path": "/a"}))]}})]).is_empty());
    for (what, rec) in [
        (
            "无 file_path",
            assistant(vec![tool_use("x", "Edit", json!({}))]),
        ),
        (
            "非字符串",
            assistant(vec![tool_use("x", "Edit", json!({"file_path": 123}))]),
        ),
        (
            "空串",
            assistant(vec![tool_use("x", "Edit", json!({"file_path": ""}))]),
        ),
        (
            "非 tool_use",
            assistant(vec![json!({"type": "text", "text": "hi"})]),
        ),
        ("无 content", json!({})),
        ("null", json!(null)),
        (
            "content 非数组",
            json!({"type": "assistant", "message": {"content": "notarray"}}),
        ),
    ] {
        assert!(files(vec![rec]).is_empty(), "{what}：应当静默跳过");
    }
    assert_eq!(
        one("Write", json!({"file_path": "C:\\proj\\a.ts"})),
        vec!["C:\\proj\\a.ts"]
    );
}

fn usage_rec(model: &str, prompt: u64) -> Value {
    json!({"type": "assistant", "message": {"model": model, "usage": {"input_tokens": prompt}, "content": []}})
}

/// ★ 上下文上限：记录里的模型名不带 `[1m]` ⇒ 中转没看见过时多数判不出（占位 1M、`Assumed`，界面不算百分比）；见过超过 200k 的一轮 ⇒ 必是 1M；
/// 设置里的上限表最长匹配胜，但给的数小于见过的最大一轮 ⇒ 那一档不对；任何情形上限都不小于见过的最大一轮。
#[test]
fn the_context_limit_is_decided_here_and_never_below_what_was_seen() {
    let none: ContextLimits = Vec::new();
    assert_eq!(
        context_limit(Some("claude-opus-5-5"), 350_000, &none, None),
        (CONTEXT_EXTENDED, LimitFrom::Observed)
    );
    assert_eq!(
        context_limit(Some("claude-opus-5-5"), 90_000, &none, None),
        (CONTEXT_EXTENDED, LimitFrom::Assumed)
    );
    assert_eq!(
        context_limit(Some("claude-opus-4-8[1m]"), 90_000, &none, None),
        (CONTEXT_EXTENDED, LimitFrom::Model)
    );
    assert_eq!(
        context_limit(None, 10, &none, None),
        (CONTEXT_EXTENDED, LimitFrom::Assumed)
    );
    let set: ContextLimits = vec![
        ("haiku".into(), 200_000),
        ("claude-haiku-9".into(), 150_000),
    ];
    assert_eq!(
        context_limit(Some("Claude-Haiku-9-x"), 90_000, &set, None),
        (150_000, LimitFrom::Setting),
        "最长匹配胜、不分大小写"
    );
    assert_eq!(
        context_limit(Some("claude-haiku-4"), 90_000, &set, None),
        (200_000, LimitFrom::Setting)
    );
    assert_eq!(
        context_limit(Some("claude-haiku-4"), 250_000, &set, None),
        (CONTEXT_EXTENDED, LimitFrom::Observed),
        "设置给小了"
    );
    assert_eq!(
        context_limit(Some("m"), 1_200_000, &none, None),
        (1_200_000, LimitFrom::Observed)
    );
}

/// ★ 一份会话：最新一轮掉下来了（压缩过），见过的最大一轮照样记着 ⇒ 上限仍是 1M；接力也一样（peak 跟着累加器走）。
/// 设置表随每一次问交来：同一份累加器换一张表再问 ⇒ 上限跟着变。
#[test]
fn the_peak_survives_a_compaction_and_a_resume_and_the_setting_applies_each_time() {
    let text = jsonl(&[
        usage_rec("claude-opus-5-5", 350_000),
        usage_rec("claude-opus-5-5", 40_000),
    ]);
    let f = scan_all(&text);
    let u = f.usage.clone().unwrap();
    assert_eq!(
        (u.prompt_tokens, u.peak_prompt_tokens, u.limit, u.limit_from),
        (40_000, 350_000, CONTEXT_EXTENDED, LimitFrom::Observed)
    );
    let cut = text.find('\n').unwrap() + 1;
    let head = scan_all(&text[..cut]);
    assert_eq!(
        scan_facts(&text.as_bytes()[cut..], head, &Vec::new(), None).unwrap(),
        f
    );

    let small = jsonl(&[usage_rec("claude-haiku-4", 90_000)]);
    let prior = scan_all(&small);
    let again = scan_facts(&b""[..], prior, &vec![("haiku".into(), 200_000)], None).unwrap();
    let u = again.usage.unwrap();
    assert_eq!((u.limit, u.limit_from), (200_000, LimitFrom::Setting));
}

/// ★ 真来源是中转：看见过这个会话的请求 ⇒ 带过扩展上下文那一项是 1M、没带过是默认 200k（压过设置表与模型名）；
/// 没看见过 ⇒ 照设置表 > `[1m]` > 见过超过 200k > 判不出。上限仍不低于见过的最大一轮。
#[test]
fn the_relay_tells_the_context_window_when_it_saw_the_session() {
    let none: ContextLimits = Vec::new();
    let set: ContextLimits = vec![("opus".into(), 500_000)];
    assert_eq!(
        context_limit(Some("claude-opus-5-5"), 90_000, &set, Some(true)),
        (CONTEXT_EXTENDED, LimitFrom::Relay)
    );
    assert_eq!(
        context_limit(Some("claude-opus-5-5[1m]"), 90_000, &none, Some(false)),
        (CONTEXT_STANDARD, LimitFrom::Relay)
    );
    assert_eq!(
        context_limit(Some("claude-opus-5-5"), 90_000, &set, None),
        (500_000, LimitFrom::Setting)
    );
    assert_eq!(
        context_limit(Some("claude-opus-5-5"), 350_000, &none, Some(false)),
        (CONTEXT_EXTENDED, LimitFrom::Observed),
        "中转说默认、却见过超过 200k 的一轮（中转起来之前的那几轮）⇒ 不可能是 200k"
    );
}

fn user_text(t: &str) -> Value {
    json!({"type": "user", "message": {"content": t}})
}

/// ★ 没结果的调用：结果来了按 id 摘、你又发一句全摘；文件序；主参数按工具取（提问取第一问，没登记的不给）。
#[test]
fn pending_calls_follow_their_results() {
    let recs = vec![
        assistant(vec![
            tool_use(
                "b1",
                "Bash",
                json!({"command": "rm -rf build/ && npm run build\nsecond"}),
            ),
            tool_use("r1", "Read", json!({"file_path": "/p/a.ts"})),
            tool_use("z1", "Unlisted", json!({"x": 1})),
        ]),
        result("r1"),
    ];
    let f = scan_all(&jsonl(&recs));
    let names: Vec<(&str, Option<&str>)> = f
        .pending
        .iter()
        .map(|p| (p.name.as_str(), p.what.as_deref()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("Bash", Some("rm -rf build/ && npm run build")),
            ("Unlisted", None)
        ]
    );
    assert_eq!(f.pending[0].at.as_deref(), Some("t-a"));
    // 你又发了一句 ⇒ 那一轮过去了，没结果的全摘。
    let mut more = recs.clone();
    more.push(user_text("next"));
    assert!(scan_all(&jsonl(&more)).pending.is_empty());
    // 提问取第一问。
    let ask = vec![assistant(vec![tool_use(
        "q1",
        "AskUserQuestion",
        json!({"questions": [{"question": "release 也重试？"}, {"question": "second"}]}),
    )])];
    assert_eq!(
        scan_all(&jsonl(&ask)).pending[0].what.as_deref(),
        Some("release 也重试？")
    );
    // 上界：只留最近的 PENDING_KEEP 条。
    let many: Vec<Value> = (0..PENDING_KEEP + 3)
        .map(|i| {
            assistant(vec![tool_use(
                &format!("m{i}"),
                "Bash",
                json!({"command": "x"}),
            )])
        })
        .collect();
    let f = scan_all(&jsonl(&many));
    assert_eq!(f.pending.len(), PENDING_KEEP);
    assert_eq!(f.pending[0].id, "m3");
}

/// ★ 最后一句：文件序最后一段正文的头一个非空行，截到 SAY_CHARS。
#[test]
fn last_say_is_the_first_line_of_the_last_text() {
    let long = "字".repeat(SAY_CHARS + 5);
    let recs = vec![
        json!({"type": "assistant", "timestamp": "t1", "message": {"content": [{"type": "text", "text": "first"}]}}),
        json!({"type": "assistant", "timestamp": "t2", "message": {"content": [{"type": "text", "text": "\n\n  结论一行  \n细节"}]}}),
        assistant(vec![tool_use("b1", "Bash", json!({"command": "x"}))]),
    ];
    let f = scan_all(&jsonl(&recs));
    assert_eq!(
        f.last_say,
        Some(LastSay {
            text: "结论一行".into(),
            at: Some("t2".into()),
            at_ms: None,
        })
    );
    let f = scan_all(&jsonl(&[
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": long}]}}),
    ]));
    let t = f.last_say.unwrap().text;
    assert_eq!(t.chars().count(), SAY_CHARS + 1);
    assert!(t.ends_with('…'));
}

/// ★ 需手动：那台说在等才有；种类由「在等什么」（适配层翻好的 [`WaitOn`]）配记录里没结果的那一步判，判不出不猜。
/// 那一家的六个词逐个落到一种（不再有五个落进判不出）。
#[test]
fn needs_is_decided_from_the_wait_and_the_pending_call() {
    use crate::agents::WaitOn as W;
    let call = |id: &str, name: &str, what: Option<&str>| PendingCall {
        id: id.into(),
        name: name.into(),
        what: what.map(str::to_string),
        at: None,
        at_ms: None,
        state: StepWait::Unclear,
        why: None,
        text: None,
        why_text: None,
    };
    let wait = |w: Option<W>| PidWait {
        waiting_for: w,
        since_ms: Some(42),
        read_at_ms: 43,
    };
    let bash = vec![call("b", "Bash", Some("rm -rf build/"))];
    let ask = vec![call("q", "AskUserQuestion", Some("要不要？"))];
    let plan = vec![call("p", "ExitPlanMode", None)];
    // 不在等 ⇒ 没有。
    assert_eq!(needs_of(Some(tree()), &bash, None), None);
    // 批准框 ＋ 一步没结果 ⇒ 批准那一步，从那台说的那一刻起等（需手动那一份带着它上线：`sinceMs`）。
    assert_eq!(
        needs_of(Some(tree()), &bash, Some(&wait(Some(W::Permission)))).map(|n| n.since_ms),
        Some(Some(42))
    );
    assert_eq!(
        shown_of(Some(tree()), &bash, Some(&wait(Some(W::Permission)))),
        Some(Needs {
            kind: NeedsKind::Approve,
            tool: Some("Bash".into()),
            call: Some("b".into()),
            what: Some("rm -rf build/".into()),
            text: crate::common::cells::Words(copy_core::copy_text("beSession.needs.approve", &[])),
            head: crate::common::cells::Words(copy_core::copy_text(
                "needs.bar.approve",
                &[("tool", "Bash")]
            )),
            head_code: Some("rm -rf build/".into()),
            rank: needs_rank(NeedsKind::Approve, Some(1)),
            waited_ms: Some(1),
            since_ms: Some(42),
            reply: cmd_wire::sessions::asks::needs::NeedsReply::Manual(
                crate::common::cells::Words(copy_core::copy_text("beAsk.manual.terminal", &[]))
            ),
        })
    );
    // 批准框里是提问 ⇒ 回答；是计划 ⇒ 批准计划；那台没说是哪种框时同样认这两个工具。
    for w in [Some(W::Permission), None] {
        let n = shown_of(Some(tree()), &ask, Some(&wait(w))).unwrap();
        assert_eq!(
            (n.kind, n.what.as_deref()),
            (NeedsKind::Answer, Some("要不要？"))
        );
        let n = shown_of(Some(tree()), &plan, Some(&wait(w))).unwrap();
        assert_eq!(
            (n.kind, n.tool.as_deref(), n.call.as_deref(), n.what),
            (NeedsKind::Plan, Some("ExitPlanMode"), Some("p"), None)
        );
    }
    // 每个「在等什么」一种；表一行一个，`call` 列是那一种认不认记录里没结果的那一步。
    let kinds = [
        (W::Permission, NeedsKind::Approve, true),
        (W::Network, NeedsKind::Network, true),
        (W::Worker, NeedsKind::Worker, false),
        (W::Goal, NeedsKind::Goal, false),
        (W::Input, NeedsKind::Answer, true),
        (W::Dialog, NeedsKind::Choose, false),
    ];
    for (w, kind, with_call) in kinds {
        let n = shown_of(Some(tree()), &bash, Some(&wait(Some(w)))).unwrap();
        assert_eq!(n.kind, kind, "{w:?}");
        assert_eq!(n.call.is_some(), with_call, "{w:?}");
        // 记录里没有没结果的调用：种类照旧，只是说不出是哪一步。
        let n = shown_of(Some(tree()), &[], Some(&wait(Some(w)))).unwrap();
        assert_eq!((n.kind, n.call), (kind, None), "{w:?}");
    }
    // 弹着别的框（选项框 · 联网 · 协作 · 目标）时，底下那个提问 / 计划轮不到：先答的是顶上那个框。
    for (w, kind) in [
        (W::Dialog, NeedsKind::Choose),
        (W::Network, NeedsKind::Network),
        (W::Worker, NeedsKind::Worker),
        (W::Goal, NeedsKind::Goal),
    ] {
        assert_eq!(
            shown_of(Some(tree()), &ask, Some(&wait(Some(w))))
                .unwrap()
                .kind,
            kind,
            "{w:?}"
        );
    }
    // 那台没说在等什么（或说了认不出的词）· 也没有提问 / 计划 ⇒ 判不出（不猜成批准）。
    for pending in [bash.clone(), vec![]] {
        let n = shown_of(Some(tree()), &pending, Some(&wait(None))).unwrap();
        assert_eq!(
            (n.kind, n.tool, n.call, n.what),
            (NeedsKind::Unknown, None, None, None)
        );
    }
    // 认不出这份记录是哪一家的（`None`）⇒ 不问哪一家哪个工具是提问 / 计划：批准框里就是批准那一步，没说是哪种框就判不出。
    let n = shown_of(None, &ask, Some(&wait(Some(W::Permission)))).unwrap();
    assert_eq!((n.kind, n.call.as_deref()), (NeedsKind::Approve, Some("q")));
    let n = shown_of(None, &plan, Some(&wait(None))).unwrap();
    assert_eq!((n.kind, n.call), (NeedsKind::Unknown, None));
    assert_eq!(shown_of(None, &ask, None), None);
}

/// 快路对拍补上新三格：没结果的调用在时，它的结果 · 你发的一句都得过滤器放行；别人的结果照旧拦。
#[test]
fn the_fast_path_keeps_pending_and_last_say_exact() {
    let recs = vec![
        assistant(vec![
            tool_use("b1", "Bash", json!({"command": "x"})),
            tool_use("b2", "Bash", json!({"command": "y"})),
        ]),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "other", "content": "big"}]}}),
        result("b1"),
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "no usage here"}]}}),
        user_text("next"),
        assistant(vec![tool_use("b3", "Bash", json!({"command": "z"}))]),
    ];
    let text = jsonl(&recs);
    let fast = scan_all(&text);
    let slow = slow_all(&text);
    assert_eq!(fast, slow);
    assert_eq!(fast.pending.len(), 1);
    // 正控：有没结果的调用时，别人的工具结果照旧不解析。
    let f = scan_all(&jsonl(&recs[..1]));
    assert!(!could_matter(
        tree(),
        br#"{"type":"user","uuid":"u","message":{"content":[{"type":"tool_result","tool_use_id":"other"}]}}"#,
        &f
    ));
    assert!(could_matter(
        tree(),
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"b2"}]}}"#,
        &f
    ));
}

/// 一条 agent 来话（记录级 `origin`，同 Claude Code 写的那一形）：`handback` ＝ 是不是交回。
fn handback(from: &str, handback: bool) -> Value {
    json!({"type": "user", "isMeta": true,
           "origin": {"kind": "peer", "from": from, "handback": handback, "body": "b"},
           "message": {"content": format!("<agent-message from=\"{from}\">b</agent-message>")}})
}

/// ★ 交回了的子运行：只记交回（途中来话不算）、去重、文件序、有上界；接力扫 == 一次扫完；成品能原样回传。
/// 同一个子运行的收场通知以交回为准 —— 界面按这一格收起那条通知（通知本身不进这一格）。
#[test]
fn handed_back_runs_are_the_ones_that_handed_back() {
    let recs = vec![
        handback("a1", false),
        json!({"type": "user", "origin": {"kind": "task-notification"},
               "message": {"content": "<task-notification><task-id>a1</task-id><status>completed</status></task-notification>"}}),
        handback("a2", true),
        handback("a1", true),
        handback("a2", true),
        // 没有记录级字段、只有框的那一形：认不出是交回 ⇒ 不记。
        json!({"type": "user", "message": {"content": "<agent-message from=\"a3\">b</agent-message>"}}),
    ];
    let text = jsonl(&recs);
    let whole = scan_all(&text);
    assert_eq!(whole.handed_back, ["a2", "a1"]);
    let cut = jsonl(&recs[..3]).len();
    let head = scan_all(&text[..cut]);
    assert_eq!(head.handed_back, ["a2"]);
    assert_eq!(
        scan_facts(&text.as_bytes()[cut..], head, &Vec::new(), None).unwrap(),
        whole
    );

    let many: Vec<Value> = (0..HANDED_BACK_KEEP + 3)
        .map(|i| handback(&format!("r{i}"), true))
        .collect();
    let f = scan_all(&jsonl(&many));
    assert_eq!(f.handed_back.len(), HANDED_BACK_KEEP);
    assert_eq!(f.handed_back[0], "r3", "超了丢最早的");
}

/// ★ 一步还没结果时的样子只在这里判：那台说在等的正是它 ⇒ 在等你；有活进程 ⇒ 在跑；没有 ⇒ 状态不明、带原因码
/// （没有活进程持着 `noWriter` · 这一家不留 pidfile、判不了活 `untracked`）；每次现判、不随累加器留下来。
#[test]
fn a_step_without_a_result_is_running_only_when_a_live_process_holds_the_session() {
    let text = jsonl(&[assistant(vec![
        tool_use("s1", "Bash", json!({"command": "make"})),
        tool_use("s2", "Bash", json!({"command": "rm -rf build/"})),
    ])]);
    let states = |f: &SessionFacts| {
        f.pending
            .iter()
            .map(|p| (p.state, p.why))
            .collect::<Vec<_>>()
    };
    let unclear = |w| (StepWait::Unclear, Some(w));
    let mut f = scan_all(&text);
    settle_pending(&mut f, true);
    assert_eq!(
        states(&f),
        [unclear(UnclearWhy::NoWriter); 2],
        "没有活进程 ⇒ 状态不明（不当在跑）"
    );
    settle_pending(&mut f, false);
    assert_eq!(
        states(&f),
        [unclear(UnclearWhy::Untracked); 2],
        "这一家不留 pidfile ⇒ 判不了活"
    );
    f.writers = vec![4711];
    settle_pending(&mut f, true);
    assert_eq!(states(&f), [(StepWait::Running, None); 2]);
    f.needs = needs_of(
        Some(tree()),
        &f.pending,
        Some(&PidWait {
            waiting_for: Some(crate::agents::WaitOn::Permission),
            since_ms: None,
            read_at_ms: 0,
        }),
    );
    assert_eq!(f.needs.as_ref().and_then(|n| n.call.as_deref()), Some("s1"));
    settle_pending(&mut f, true);
    assert_eq!(
        states(&f),
        [(StepWait::Awaiting, None), (StepWait::Running, None)]
    );
    // 上线那一形：每一步的样子照写。
    let wire = serde_json::to_value(&f).unwrap();
    assert_eq!(
        (
            wire["pending"][0]["state"].clone(),
            wire["pending"][0]["why"].clone()
        ),
        (json!("awaiting"), Value::Null)
    );
    f.writers.clear();
    f.needs = None;
    settle_pending(&mut f, true);
    assert_eq!(
        serde_json::to_value(&f).unwrap()["pending"][1]["why"],
        "noWriter"
    );
}

/// ★ 一串重试的结局按首条给（界面按卡上的 id 读）：后面来了正常回复 ⇒ 接上了 · 来了报错那条 ⇒ 没接上 ·
/// 你又说了一句 / 打断 ⇒ 中断了 · 还没下文 ⇒ 还在重试。中间夹的别的系统记录不算下文；接力扫 == 一次扫完。
#[test]
fn a_retry_run_is_settled_by_what_follows_it_and_keyed_by_its_first_record() {
    let api_error = json!({"type": "assistant", "uuid": "e1", "isApiErrorMessage": true, "message": {"content": []}});
    let recs = vec![
        retry("a1", 1),
        json!({"type": "system", "subtype": "local_command", "uuid": "x"}),
        retry("a2", 2),
        json!({"type": "assistant", "uuid": "ok", "message": {"content": []}}),
        retry("b1", 1),
        retry("b2", 2),
        api_error,
        retry("c1", 1),
        json!({"type": "user", "isMeta": true, "message": {"content": "meta"}}),
        user_text("[Request interrupted by user]"),
        retry("d1", 1),
    ];
    let text = jsonl(&recs);
    let whole = scan_all(&text);
    let shown = settled(whole.clone());
    let got: Vec<(&str, RetryOutcome)> = shown
        .retries
        .iter()
        .map(|r| (r.id.as_str(), r.outcome))
        .collect();
    assert_eq!(
        got,
        [
            ("a1", RetryOutcome::Recovered),
            ("b1", RetryOutcome::Failed),
            ("c1", RetryOutcome::Interrupted),
            ("d1", RetryOutcome::Retrying),
        ]
    );
    let wire = serde_json::to_value(&shown).unwrap();
    assert_eq!(
        wire["retries"][0]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["id", "outcome", "text"]
    );
    let mut cuts = vec![0usize];
    cuts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    for cut in cuts {
        let prior = scan_all(&text[..cut]);
        assert_eq!(
            scan_facts(&text.as_bytes()[cut..], prior, &Vec::new(), None).unwrap(),
            whole,
            "在字节 {cut} 处接力"
        );
    }
    let many: Vec<Value> = (0..RETRY_KEEP + 3)
        .flat_map(|i| {
            [
                retry(&format!("r{i}"), 1),
                json!({"type": "assistant", "message": {"content": []}}),
            ]
        })
        .collect();
    let f = settled(scan_all(&jsonl(&many)));
    assert_eq!(
        (f.retries.len(), f.retries[0].id.as_str()),
        (RETRY_KEEP, "r3"),
        "超了丢最早的"
    );
}

/// 出口那一下照累加的那几串写 [`SessionFacts::retries`]（钟面照 UTC）。
fn settled(mut f: SessionFacts) -> SessionFacts {
    settle_retries(&mut f, &crate::common::time::Tz::default());
    f
}

/// 带时刻与原因的一次重试（结构占位）。
fn retry_at(uuid: &str, attempt: u32, at: &str, status: u32) -> Value {
    json!({"type": "system", "subtype": "api_error", "uuid": uuid, "timestamp": at, "retryAttempt": attempt, "maxRetries": 10, "error": {"status": status}})
}

/// ★ 每一串写好那一整句（两端照摆，不自己拼）：还在重试 ⇒「{原因} · 重试 a/b · {首条钟面} 起」（原因 · 次数取最后一条）·
/// 接上了 / 中断了 ⇒「{原因} · 重试 ×a 后恢复 / 中断 · {末条钟面}」· 没接上 ⇒ 报错卡那一行「重试 a/b 后停止 · …」（没次数 ⇒ 只那半句）。
#[test]
fn each_retry_run_carries_its_written_line() {
    let t = |k: &str, a: &[(&str, &str)]| copy_core::copy_text(k, a);
    let api_error = json!({"type": "assistant", "uuid": "e1", "isApiErrorMessage": true, "message": {"content": []}});
    let recs = vec![
        retry_at("a1", 1, "2026-10-09T01:30:00.000Z", 529),
        retry_at("a2", 3, "2026-10-09T01:32:00.000Z", 429),
        json!({"type": "assistant", "uuid": "ok", "message": {"content": []}}),
        retry_at("b1", 4, "2026-10-09T02:00:00.000Z", 529),
        api_error,
        retry_at("c1", 2, "2026-10-09T03:00:00.000Z", 529),
        user_text("[Request interrupted by user]"),
        retry_at("d1", 1, "2026-10-09T04:05:00.000Z", 529),
    ];
    let f = settled(scan_all(&jsonl(&recs)));
    let lines: Vec<(&str, &str)> = f
        .retries
        .iter()
        .map(|r| (r.id.as_str(), r.text.0.as_str()))
        .collect();
    let over = t("apiError.reason.overloaded", &[]);
    let quota = t("apiError.reason.quota", &[]);
    let want = [
        (
            "a1",
            t(
                "apiError.retry.recovered",
                &[("reason", &quota), ("a", "3"), ("time", "01:32")],
            ),
        ),
        ("b1", t("apiError.card.next", &[("a", "4"), ("b", "10")])),
        (
            "c1",
            t(
                "apiError.retry.interrupted",
                &[("reason", &over), ("a", "2"), ("time", "03:00")],
            ),
        ),
        (
            "d1",
            t(
                "apiError.retry.line",
                &[
                    ("reason", &over),
                    (
                        "retry",
                        &t(
                            "apiError.retry.count",
                            &[("retryAttempt", "1"), ("maxRetries", "10")],
                        ),
                    ),
                    ("time", "04:05"),
                ],
            ),
        ),
    ];
    assert_eq!(
        lines,
        want.iter()
            .map(|(id, s)| (*id, s.as_str()))
            .collect::<Vec<_>>()
    );
}

/// 一串没有次数 ⇒ 没接上那一句只说下一步。
#[test]
fn a_failed_run_without_counts_says_only_the_next_step() {
    let recs = vec![
        json!({"type": "system", "subtype": "api_error", "uuid": "x1", "timestamp": "2026-10-09T05:00:00.000Z"}),
        json!({"type": "assistant", "uuid": "e2", "isApiErrorMessage": true, "message": {"content": []}}),
    ];
    let f = settled(scan_all(&jsonl(&recs)));
    assert_eq!(
        f.retries[0].text.0,
        copy_core::copy_text("apiError.card.nextBare", &[])
    );
}

/// ★ 血缘那两句由后端写好：由谁启动 ⇒「由「X」启动」· 起了几个子会话 ⇒「子会话 N」；没有 ⇒ 不出现。
#[test]
fn kin_lines_are_written_next_to_the_kin() {
    use crate::wire::SessionFaceExt as _;
    let face = crate::wire::SessionFace::of(crate::wire::Life::Live {
        activity: None,
        host: None,
    });
    let kin = |sid: &str, title: &str| Kin {
        sid: sid.into(),
        title: title.into(),
        face: face.clone(),
        hidden: None,
    };
    let mut f = SessionFacts::default();
    set_kin(
        &mut f,
        Some(kin("p", "主")),
        vec![kin("c1", "甲"), kin("c2", "乙")],
    );
    assert_eq!(
        (
            f.started_by_text.as_ref().map(|w| w.0.as_str()),
            f.children_text.as_ref().map(|w| w.0.as_str())
        ),
        (
            Some(copy_core::copy_text("sessionHead.kin.parent", &[("title", "主")]).as_str()),
            Some(copy_core::copy_text("sessionHead.kin.children", &[("n", "2")]).as_str())
        )
    );
    assert_eq!(f.children.len(), 2);
    set_kin(&mut f, None, Vec::new());
    assert_eq!((f.started_by_text, f.children_text), (None, None));
}

fn priced(req: &str, model: &str, usage: Value) -> Value {
    json!({"type": "assistant", "requestId": req, "timestamp": "t-a",
        "message": {"model": model, "usage": usage, "content": [{"type": "text", "text": "x"}]}})
}

/// 用量成品：同一次请求写出的几条只算一次（取最后一条）· 写缓存分 5m / 1h 两档（没分档的整份算 5m）· 成品串后端写好；
/// 接力（从任一行边界接着扫）== 一次扫完。
#[test]
fn tokens_count_each_request_once_with_two_cache_write_tiers() {
    let text = jsonl(&[
        priced(
            "r1",
            "m-x",
            json!({"input_tokens": 10, "output_tokens": 5,
            "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 300,
            "cache_creation": {"ephemeral_5m_input_tokens": 100, "ephemeral_1h_input_tokens": 200}}),
        ),
        priced(
            "r1",
            "m-x",
            json!({"input_tokens": 10, "output_tokens": 50,
            "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 300,
            "cache_creation": {"ephemeral_5m_input_tokens": 100, "ephemeral_1h_input_tokens": 200}}),
        ),
        priced(
            "r2",
            "m-x",
            json!({"input_tokens": 0, "output_tokens": 0,
            "cache_read_input_tokens": 0, "cache_creation_input_tokens": 1000}),
        ),
        priced("r3", "m-y", json!({"input_tokens": 7, "output_tokens": 7})),
    ]);
    let f = scan_all(&text);
    let t = f.tokens.clone().expect("tokens");
    assert_eq!(
        (
            t.input,
            t.output,
            t.cache_read,
            t.cache_write5m,
            t.cache_write1h,
            t.requests
        ),
        (17, 57, 1000, 1100, 200, 3)
    );
    assert_eq!(
        t.text.0,
        copy_core::copy_text(
            "beSpend.tokens.line",
            &[
                ("input", "17"),
                ("output", "57"),
                ("read", "1k"),
                ("write", "1.3k")
            ]
        )
    );
    let cut = text.find('\n').unwrap() + 1;
    let first = scan_facts(
        &text.as_bytes()[..cut],
        SessionFacts::default(),
        &Vec::new(),
        None,
    )
    .unwrap();
    let prior = first;
    let resumed = scan_facts(&text.as_bytes()[cut..], prior, &Vec::new(), None).unwrap();
    assert_eq!(resumed.tokens, f.tokens);
}

/// 花费不进会话事实：`cost-state` 那一条认得、不读，线上事实里没有花费那一格。
#[test]
fn a_cost_record_leaves_no_cost_on_the_facts() {
    let cost = json!({"type": "cost-state", "totalCostUSD": 1.234, "modelUsage": {}, "hasUnknownModelCost": false});
    let wire = serde_json::to_value(scan_all(&jsonl(&[cost]))).unwrap();
    assert!(wire.get("cost").is_none(), "线上事实不带 cost：{wire}");
    assert_eq!(wire, serde_json::to_value(SessionFacts::default()).unwrap());
}

/// 许可档：最后一条许可档记录说的那一档（会话事实；记录流里不显示）。
#[test]
fn the_permission_mode_is_the_last_one_written() {
    let text = jsonl(&[
        json!({"type": "permission-mode", "permissionMode": "default", "sessionId": "s"}),
        json!({"type": "user", "message": {"content": "q"}}),
        json!({"type": "permission-mode", "permissionMode": "acceptEdits", "sessionId": "s"}),
    ]);
    assert_eq!(
        scan_all(&text).permission_mode.as_deref(),
        Some("acceptEdits")
    );
    assert_eq!(
        scan_all(&jsonl(&[
            json!({"type": "user", "message": {"content": "q"}})
        ]))
        .permission_mode,
        None
    );
}

/// 许可档照原值交、不翻译不收窄：六个真值与别名 `manual` 各走一遍。
#[test]
fn every_permission_mode_value_passes_through_as_written() {
    for m in [
        "default",
        "plan",
        "acceptEdits",
        "bypassPermissions",
        "dontAsk",
        "auto",
        "manual",
    ] {
        let text =
            jsonl(&[json!({"type": "permission-mode", "permissionMode": m, "sessionId": "s"})]);
        assert_eq!(scan_all(&text).permission_mode.as_deref(), Some(m));
    }
}

/// 一条「延后加载的工具变了」附件（Claude Code 写的那一形；名字与原因都是占位）。只放给了的那几格。
fn mcp_delta(fields: Value) -> Value {
    let mut a = json!({"type": "deferred_tools_delta", "addedNames": [], "addedLines": [], "removedNames": [], "wireHiddenNames": [], "readdedNames": []});
    for (k, v) in fields.as_object().unwrap() {
        a[k] = v.clone();
    }
    json!({"type": "attachment", "attachment": a})
}

/// 这个会话的 MCP 有毛病的那几个：那一家最后一次说的为准，一格一格地换（这一条没写的那一格沿用上一条）；
/// 写了空表 ⇒ 那一种清空。断开的带原话。没列的不等于连上了 ⇒ 不出。
/// 要求：「乙：从会话记录的 deferred_tools_delta 读出这个会话的 MCP 状态，failed 带原因，作为会话事实里的一格」。
#[test]
fn the_sessions_mcp_trouble_is_the_last_thing_said_per_list() {
    use crate::agents::McpStatus;
    let recs = vec![
        mcp_delta(
            json!({"pendingMcpServers": ["m-p"], "failedMcpServers": [{"name": "m-f", "error": "e-1"}]}),
        ),
        mcp_delta(json!({"pendingMcpServers": [], "needsAuthMcpServers": ["m-n2", "m-n1"]})),
        assistant(vec![]),
    ];
    let got = scan_all(&jsonl(&recs)).mcp;
    let t = |n: &str, s, d: Option<&str>| McpTrouble {
        name: n.into(),
        status: s,
        detail: d.map(str::to_string),
        at: None,
    };
    assert_eq!(
        got,
        vec![
            t("m-f", McpStatus::Failed, Some("e-1")),
            t("m-n1", McpStatus::NeedsLogin, None),
            t("m-n2", McpStatus::NeedsLogin, None),
        ]
    );
    let later = [recs, vec![mcp_delta(json!({"failedMcpServers": []}))]].concat();
    assert_eq!(
        scan_all(&jsonl(&later)).mcp,
        vec![
            t("m-n1", McpStatus::NeedsLogin, None),
            t("m-n2", McpStatus::NeedsLogin, None),
        ],
        "清空断开的那一种，要登录的沿用"
    );
}

/// 只读 MCP 那一格的快扫（扩展页问「这台活会话里谁断开」用）：与整份事实扫出来的 `mcp` 一格逐项相等。
/// 要求：MCP 状态那一块「断开的原因取这台活会话里最近一条」。
#[test]
fn the_mcp_only_scan_says_what_the_full_facts_say() {
    let recs = vec![
        mcp_delta(json!({"failedMcpServers": [{"name": "m-f", "error": "e-1"}]})),
        assistant(vec![]),
        mcp_delta(json!({"needsAuthMcpServers": ["m-n"]})),
        mcp_delta(json!({"failedMcpServers": [{"name": "m-g", "error": "e-2"}]})),
    ];
    let text = jsonl(&recs);
    let mut got = Vec::new();
    let read = mcp_from(text.as_bytes(), tree(), &mut got).unwrap();
    assert_eq!(read, text.len() as u64, "整份都是完整行");
    assert_eq!(got, scan_all(&text).mcp);
    assert_eq!(
        got.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["m-g", "m-n"]
    );
}

/// 〔G2〕「需手动」带写好的字与语气：八种各一句（等批准 / 等回答 / 等批准（计划）/ 等放行 / 等批准（协作请求）/ 等确认 / 等选择 / 需手动）；语气恒 `need`。出口照抄。
#[test]
fn needs_carries_its_words_and_tone() {
    use crate::agents::WaitOn as W;
    let call = |name: &str| PendingCall {
        id: "c".into(),
        name: name.into(),
        what: None,
        at: None,
        at_ms: None,
        state: StepWait::Running,
        why: None,
        text: None,
        why_text: None,
    };
    let wait = |w: Option<W>| PidWait {
        waiting_for: w,
        since_ms: None,
        read_at_ms: 0,
    };
    let cases = [
        (
            vec![call("Bash")],
            Some(W::Permission),
            NeedsKind::Approve,
            "beSession.needs.approve",
        ),
        (
            vec![call("AskUserQuestion")],
            None,
            NeedsKind::Answer,
            "beSession.needs.answer",
        ),
        (
            vec![call("ExitPlanMode")],
            None,
            NeedsKind::Plan,
            "beSession.needs.approve",
        ),
        (
            vec![call("Bash")],
            Some(W::Network),
            NeedsKind::Network,
            "beSession.needs.network",
        ),
        (
            vec![],
            Some(W::Worker),
            NeedsKind::Worker,
            "beSession.needs.approve",
        ),
        (
            vec![],
            Some(W::Goal),
            NeedsKind::Goal,
            "beSession.needs.goal",
        ),
        (
            vec![],
            Some(W::Dialog),
            NeedsKind::Choose,
            "beSession.needs.choose",
        ),
        (vec![], None, NeedsKind::Unknown, "beSession.needs.unknown"),
    ];
    for (pending, w, kind, key) in cases {
        let n = shown_of(Some(tree()), &pending, Some(&wait(w))).unwrap();
        assert_eq!(n.kind, kind);
        let v = serde_json::to_value(&n).unwrap();
        assert_eq!(v["text"], copy_core::copy_text(key, &[]), "{kind:?}");
        assert_eq!(v["tone"], "need", "{kind:?}");
    }
}

fn bg_launch(id: &str, cmd: &str, at: &str) -> Value {
    json!({"type": "assistant", "timestamp": at, "message": {"content": [tool_use(id, "Bash", json!({"command": cmd, "run_in_background": true}))]}})
}

fn bg_named(id: &str, task: &str) -> Value {
    json!({"type": "user", "toolUseResult": {"backgroundTaskId": task}, "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "x"}]}})
}

fn bg_done(task: &str, call: &str) -> Value {
    json!({"type": "queue-operation", "operation": "enqueue", "content": format!("<task-notification>\n<task-id>{task}</task-id>\n<tool-use-id>{call}</tool-use-id>\n<status>completed</status>\n</task-notification>")})
}

/// 后台命令的账：起了 ⇒ 记下；拿到任务号 ⇒ 补上；收场通知（按任务号或调用 id 都认）⇒ 摘；前台命令不进账；
/// 接力扫 == 一次扫完；快路不漏这几种行。
#[test]
fn background_commands_are_kept_until_their_end_notice() {
    let recs = vec![
        bg_launch("b1", "make test-all", "2026-10-09T08:00:00.000Z"),
        bg_named("b1", "k1"),
        bg_launch("b2", "python train.py", "2026-10-09T08:05:00.000Z"),
        bg_named("b2", "k2"),
        assistant(vec![tool_use("f1", "Bash", json!({"command": "ls"}))]),
        result("f1"),
        bg_launch("b3", "sleep 9", "2026-10-09T08:06:00.000Z"),
        bg_named("b3", "k3"),
        bg_done("k3", ""),
    ];
    let text = jsonl(&recs);
    let f = scan_all(&text);
    let calls: Vec<&str> = f.bg_tasks.iter().map(|t| t.call.as_str()).collect();
    assert_eq!(calls, ["b1", "b2"]);
    assert_eq!(f.bg_tasks[0].task.as_deref(), Some("k1"));
    assert_eq!(f.bg_tasks[0].cmd.as_deref(), Some("make test-all"));
    assert_eq!(
        f.bg_tasks[0].at.as_deref(),
        Some("2026-10-09T08:00:00.000Z")
    );
    // 按调用 id 收场（通知里没写任务号的那一形）。
    let mut more = recs.clone();
    more.push(json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "<task-notification>\n<tool-use-id>b1</tool-use-id>\n<status>killed</status>\n</task-notification>"}}));
    let g = scan_all(&jsonl(&more));
    assert_eq!(
        g.bg_tasks
            .iter()
            .map(|t| t.call.as_str())
            .collect::<Vec<_>>(),
        ["b2"]
    );
    // 接力：从每个行边界续扫都等于一次扫完。
    let mut at = 0usize;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let head = scan_all(&text[..at]);
        let tail = scan_facts(&text.as_bytes()[at..], head, &Vec::new(), None).unwrap();
        assert_eq!(tail.bg_tasks, f.bg_tasks, "续点 {at}");
    }
    // 快路：每行都解析与先过滤再解析结果一样。
    let slow = slow_all(&text);
    assert_eq!(f, slow);
}

/// ★ 后台任务运行中那一句的唯一判定：一条 ⇒「后台任务运行中 · 命令 · 时长」；几条 ⇒ 命令取最早起的、「等 N 条」、
/// 时长按它算；进程起来之前起的不算（被掐了）；命令拿不到 ⇒ 只写那个字；会走的那一句留 `{dur}`、起点是那一条起的时刻。
#[test]
fn the_background_line_is_written_here() {
    let t = |call: &str, cmd: Option<&str>, at: Option<&str>| BgTask {
        call: call.into(),
        task: None,
        cmd: cmd.map(str::to_string),
        at: at.map(str::to_string),
    };
    let t0 = crate::common::time::parse_iso8601_ms("2026-10-09T08:00:00.000Z").unwrap() as u64;
    let one = [t(
        "a",
        Some("make test-all\nsecond line"),
        Some("2026-10-09T08:00:00.000Z"),
    )];
    let b = background_of(&one, None, t0 + 12 * 60_000 + 30_000);
    let line = |cmd: &str, dur: &str| {
        copy_core::copy_text(
            "beSession.activity.backgroundFor",
            &[("cmd", cmd), ("dur", dur)],
        )
    };
    let many_of = |cmd: &str, n: &str| {
        copy_core::copy_text(
            "beSession.activity.backgroundMany",
            &[("cmd", cmd), ("n", n)],
        )
    };
    assert_eq!(b.text.0, line("make test-all", "12m"));
    assert_eq!(b.what.as_ref().unwrap().0, "make test-all");
    assert_eq!(b.count, 1);
    assert_eq!(b.tone, crate::common::cells::Tone::Busy);
    let c = b.clock.unwrap();
    assert_eq!(
        (c.text.0.as_str(), c.from),
        ("后台任务运行中 · make test-all · {dur}", t0)
    );

    let many = [
        t("late", Some("make lint"), Some("2026-10-09T08:30:00.000Z")),
        t(
            "early",
            Some("python train.py"),
            Some("2026-10-09T08:00:00.000Z"),
        ),
    ];
    let b = background_of(&many, None, t0 + 64 * 60_000);
    assert_eq!(b.text.0, line(&many_of("python train.py", "2"), "1h4m"));
    assert_eq!(b.count, 2);

    // 进程 08:10 起的 ⇒ 08:00 那条是上一个进程留下的，不算。
    let born = t0 + 10 * 60_000;
    let b = background_of(&many, Some(born), t0 + 40 * 60_000);
    assert_eq!(b.text.0, line("make lint", "10m"));
    assert_eq!(b.count, 1);

    // 一条都对不上 · 命令拿不到 ⇒ 只写那个字，不出会走的那一句。
    for tasks in [vec![], vec![t("x", None, Some("2026-10-09T08:00:00.000Z"))]] {
        let b = background_of(&tasks, None, t0);
        assert_eq!(
            b.text.0,
            copy_core::copy_text("beSession.activity.backgroundWork", &[])
        );
        assert!(b.clock.is_none() && b.what.is_none());
    }
}

/// 〔G4〕上下文的字由核心写：上限判得出 ⇒ 百分比（四舍五入）· 到 80% 语气 `warn`；判不出（`assumed`）⇒ 只写用了多少、
/// 没有百分比、语气 `plain`、没有来源的字。上限换了（按上限表重判）字跟着换。出口照抄。
#[test]
fn usage_carries_its_words_and_tone() {
    use crate::common::cells::Tone;
    let u = UsageFact::new(
        350_000,
        Some("m".into()),
        350_000,
        (1_000_000, LimitFrom::Relay),
    );
    assert_eq!(u.percent, Some(35));
    assert_eq!(
        u.context_text.0,
        copy_core::copy_text("beUsage.context.pct", &[("n", "35")])
    );
    assert_eq!(u.context_tone, Tone::Plain);
    assert_eq!(u.prompt_tokens_text.0, "350k");
    assert_eq!(u.limit_text.0, "1M");
    assert_eq!(
        u.limit_from_text.as_ref().map(|w| w.0.clone()),
        Some(copy_core::copy_text("beUsage.from.relay", &[]))
    );

    let hot = UsageFact::new(169_600, None, 169_600, (200_000, LimitFrom::Setting));
    assert_eq!((hot.percent, hot.context_tone), (Some(85), Tone::Warn));

    let mut blind = UsageFact::new(350_000, None, 350_000, (1_000_000, LimitFrom::Assumed));
    assert_eq!(blind.percent, None);
    assert_eq!(blind.context_text.0, "350k");
    assert_eq!(blind.context_tone, Tone::Plain);
    assert_eq!(blind.limit_from_text, None);

    blind.settle((400_000, LimitFrom::Setting));
    assert_eq!(blind.percent, Some(88));
    assert_eq!(
        blind.context_text.0,
        copy_core::copy_text("beUsage.context.pct", &[("n", "88")])
    );
    assert_eq!(blind.context_tone, Tone::Warn);
    assert_eq!(blind.limit_text.0, "400k");

    for (n, want) in [
        (800, "800"),
        (1_234, "1.2k"),
        (8_000, "8k"),
        (12_345, "12k"),
        (1_000_000, "1M"),
        (1_250_000, "1.3M"),
    ] {
        assert_eq!(short_tokens(n), want, "{n}");
    }
}

/// 〔G3b〕每件「需手动」带一个序：顶上的框先答（种类已按顶上那个框判），再按危险度 —— 放行联网 · 批准一步在前，
/// 然后协作请求 · 会话目标 · 计划 · 回答 · 选一项 · 判不出。序与种类在同一处判（`needs_of`）。
#[test]
fn needs_carry_a_rank_riskier_first() {
    use crate::agents::WaitOn as W;
    let call = |name: &str| PendingCall {
        id: "c".into(),
        name: name.into(),
        what: None,
        at: None,
        at_ms: None,
        state: StepWait::Running,
        why: None,
        text: None,
        why_text: None,
    };
    let wait = |w: Option<W>| PidWait {
        waiting_for: w,
        since_ms: None,
        read_at_ms: 0,
    };
    let order = [
        (vec![call("Bash")], Some(W::Network), NeedsKind::Network),
        (vec![call("Bash")], Some(W::Permission), NeedsKind::Approve),
        (vec![], Some(W::Worker), NeedsKind::Worker),
        (vec![], Some(W::Goal), NeedsKind::Goal),
        (
            vec![call("ExitPlanMode")],
            Some(W::Permission),
            NeedsKind::Plan,
        ),
        (
            vec![call("AskUserQuestion")],
            Some(W::Input),
            NeedsKind::Answer,
        ),
        (vec![], Some(W::Dialog), NeedsKind::Choose),
        (vec![], None, NeedsKind::Unknown),
    ];
    let ranks: Vec<u64> = order
        .into_iter()
        .map(|(p, w, kind)| {
            let n = shown_of(Some(tree()), &p, Some(&wait(w))).unwrap();
            assert_eq!(n.kind, kind);
            n.rank
        })
        .collect();
    assert!(
        ranks.windows(2).all(|w| w[0] < w[1]),
        "序按危险度一种一档、越危险越小：{ranks:?}"
    );
}

/// ★ **「已等多久」在那台算**：起点（那台 pidfile 的 `statusUpdatedAt`，`PidWait.since_ms`）与读 pidfile 那一刻（同一台的钟）相减，
/// 不拿别的机器的钟减（手机 · 桌面的钟与服务器不同步）；写好的字由时长那一处写（`copy_core::short_duration`，与桌面那个读口 `fmtDur` 对同一份金样）。
/// 起点缺 ⇒ 两格都缺；起点比读的那一刻还晚（那台的钟往回拨过）⇒ 记 0，不写负数。
#[test]
fn how_long_it_has_waited_is_measured_on_the_machine_that_wrote_the_start() {
    use crate::agents::WaitOn as W;
    let bash = vec![PendingCall {
        id: "b".into(),
        name: "Bash".into(),
        what: Some("ls".into()),
        at: None,
        at_ms: None,
        state: StepWait::Unclear,
        why: None,
        text: None,
        why_text: None,
    }];
    let at = |since: Option<u64>, read: u64| {
        let n = shown_of(
            Some(tree()),
            &bash,
            Some(&PidWait {
                waiting_for: Some(W::Permission),
                since_ms: since,
                read_at_ms: read,
            }),
        )
        .expect("在等");
        n.waited_ms
    };
    assert_eq!(at(Some(1_000), 91_000), Some(90_000));
    assert_eq!(at(None, 91_000), None);
    assert_eq!(at(Some(95_000), 91_000), Some(0));
}

/// 只挂着请求（pidfile 不说在等）⇒ 照它补出的那一份从挂上那一刻起等：起点是挂上的时刻，已等多久照这台此刻减。
#[test]
fn a_need_made_from_a_hung_ask_waits_from_when_it_was_hung() {
    let hung = crate::agents::asks::Asked {
        ask: crate::agents::asks::specimen(),
        since_ms: 1_000,
    };
    let n = dress_ask_with(None, Some(hung), 4_000).expect("挂着就有");
    assert_eq!(
        (n.since_ms, n.waited_ms),
        (Some(1_000), Some(3_000)),
        "需手动那一份带的起点就是挂上那一刻（脸上那一句同一个起点）"
    );
}

/// ★ 答得了 · 答不了二选一，答得了 ⇒ 选项非空：会话事实交出的每一种 `needs` 都落对那一种——
/// 刚判出（还没配请求）· 挂着有选项的 · 挡着终端的（一项都不给选）· pidfile 在等却没挂上 · pidfile 没说在等、只挂着请求的。
/// 每一种逐一断言答不了时交的是哪一句（按键）。
#[test]
fn ask_is_null_exactly_when_the_manual_line_is_written() {
    use crate::agents::asks::{specimen, Asked};
    use crate::agents::WaitOn as W;
    let bash = vec![PendingCall {
        id: "b".into(),
        name: "Bash".into(),
        what: Some("ls".into()),
        at: None,
        at_ms: None,
        state: StepWait::Unclear,
        why: None,
        text: None,
        why_text: None,
    }];
    let born = || {
        needs_of(
            Some(tree()),
            &bash,
            Some(&PidWait {
                waiting_for: Some(W::Permission),
                since_ms: Some(1_000),
                read_at_ms: 2_000,
            }),
        )
    };
    let hung = || Asked {
        ask: specimen(),
        since_ms: 1_000,
    };
    let blocking = || {
        let mut a = hung();
        a.ask.choices.clear();
        a
    };
    let word = |k: &str| Some(crate::common::cells::Words(copy_core::copy_text(k, &[])));
    let cases: Vec<(&str, Option<Needs>, Option<crate::common::cells::Words>)> = vec![
        ("刚判出、还没配请求", born(), word("beAsk.manual.terminal")),
        (
            "挂着有选项",
            dress_ask_with(born(), Some(hung()), 4_000),
            None,
        ),
        (
            "挡着终端的",
            dress_ask_with(born(), Some(blocking()), 4_000),
            word("beAsk.manual.inTerminal"),
        ),
        (
            "pidfile 在等却没挂上",
            dress_ask_with(born(), None, 4_000),
            word("beAsk.manual.terminal"),
        ),
        (
            "只挂着请求",
            dress_ask_with(None, Some(hung()), 4_000),
            None,
        ),
        (
            "只挂着挡着终端的",
            dress_ask_with(None, Some(blocking()), 4_000),
            word("beAsk.manual.inTerminal"),
        ),
    ];
    for (name, n, manual) in cases {
        match (n.expect(name).reply, manual) {
            (cmd_wire::sessions::asks::needs::NeedsReply::Manual(said), Some(want)) => {
                assert_eq!(said, want, "{name}：那一句")
            }
            (cmd_wire::sessions::asks::needs::NeedsReply::Ask { ask, .. }, None) => {
                assert!(!ask.choices.is_empty(), "{name}：答得了 ⇒ 选项非空")
            }
            (got, want) => panic!("{name}：该是 {want:?}，交的是 {got:?}"),
        }
    }
}

/// 挂着请求 ⇒ 种类与抬头照那条请求，pidfile 也在等时不例外：pidfile 说等批准、记录里没结果的是 Bash，
/// 挂着的却是一条提问 ⇒ 配完与只挂着请求那一份说的一样（种类 · 工具 · 主参数 · 字 · 抬头），起点仍是 pidfile 那一个。
#[test]
fn a_hung_ask_names_the_kind_and_head_even_when_the_pidfile_waits() {
    use crate::agents::asks::{specimen, Asked};
    use crate::agents::WaitOn as W;
    let bash = vec![PendingCall {
        id: "b".into(),
        name: "Bash".into(),
        what: Some("ls".into()),
        at: None,
        at_ms: None,
        state: StepWait::Unclear,
        why: None,
        text: None,
        why_text: None,
    }];
    let born = needs_of(
        Some(tree()),
        &bash,
        Some(&PidWait {
            waiting_for: Some(W::Permission),
            since_ms: Some(1_000),
            read_at_ms: 2_000,
        }),
    );
    assert_eq!(born.as_ref().map(|n| n.kind), Some(NeedsKind::Approve));
    let hung = || Asked {
        ask: specimen(),
        since_ms: 3_000,
    };
    let both = dress_ask_with(born, Some(hung()), 4_000).expect("在等");
    let alone = dress_ask_with(None, Some(hung()), 4_000).expect("挂着就有");
    let said = |n: &Needs| {
        (
            n.kind,
            n.tool.clone(),
            n.call.clone(),
            n.what.clone(),
            n.text.clone(),
            n.head.clone(),
            n.head_code.clone(),
            match &n.reply {
                cmd_wire::sessions::asks::needs::NeedsReply::Ask { head, .. } => Some(head.clone()),
                cmd_wire::sessions::asks::needs::NeedsReply::Manual(_) => None,
            },
        )
    };
    assert_eq!(said(&both), said(&alone), "照挂着的那条请求说");
    assert_eq!(both.since_ms, Some(1_000), "起点仍是 pidfile 那一个");
}

/// ★ 先答哪个只住 [`needs_rank`]（出口只按 `rank` 排）：危险度那一档在前；同一档等得久的在前；
/// 不知道等了多久的排这一档最后（比等了 0 毫秒的还后）；全都一样照原来的次序（稳定排序）。
#[test]
fn needs_rank_orders_by_danger_then_waited_unknown_last() {
    let tier = |t: usize| NEEDS_BY_DANGER[t];
    // `(名, [(id, 危险度那一档, 已等多久)], 应得的次序)`
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, &[(&str, usize, Option<u64>)], &[&str])] = &[
        (
            "危险度在前",
            &[("a", 3, Some(900_000)), ("b", 1, Some(1_000))],
            &["b", "a"],
        ),
        (
            "同一档等得久的在前",
            &[("a", 1, Some(1_000)), ("b", 1, Some(90_000))],
            &["b", "a"],
        ),
        (
            "不知道等了多久的排这一档最后",
            &[("a", 1, None), ("b", 1, Some(0)), ("c", 0, None)],
            &["c", "b", "a"],
        ),
        (
            "全都一样照原来的次序",
            &[
                ("a", 2, None),
                ("b", 2, None),
                ("c", 2, Some(7)),
                ("d", 2, Some(7)),
            ],
            &["c", "d", "a", "b"],
        ),
        (
            "等得再久也跨不到上一档",
            &[("a", 1, Some(u64::MAX)), ("b", 0, None)],
            &["b", "a"],
        ),
    ];
    for (name, needs, want) in cases {
        let mut got: Vec<(&str, u64)> = needs
            .iter()
            .map(|(id, t, w)| (*id, needs_rank(tier(*t), *w)))
            .collect();
        got.sort_by_key(|(_, r)| *r);
        let ids: Vec<&str> = got.iter().map(|(i, _)| *i).collect();
        assert_eq!(ids, *want, "{name}");
    }
}

/// 一条「需手动」：只有先后要看的 `rank`（危险度那一档 ＋ 那台答出那一刻已等多久，经 [`needs_rank`]）是真的，其余是空的。
fn ranked(tier: usize, waited_ms: Option<u64>) -> Needs {
    Needs {
        kind: NeedsKind::Approve,
        tool: None,
        call: None,
        what: None,
        text: crate::common::cells::Words(String::new()),
        head: crate::common::cells::Words(String::new()),
        head_code: None,
        rank: needs_rank(NEEDS_BY_DANGER[tier], waited_ms),
        waited_ms,
        // 有已等就有起点（答出那一刻 1_000_000_000 往回数）；会走的那一句照起点在不在出。
        since_ms: waited_ms.map(|w| 1_000_000_000u64.saturating_sub(w)),
        reply: cmd_wire::sessions::asks::needs::NeedsReply::Manual(crate::common::cells::Words(
            String::new(),
        )),
    }
}

/// 一条在等的会话那一行（夹具）：危险度第 `tier` 档 · 已等多久。
fn waiting_row(
    sid: &str,
    tier: usize,
    waited: Option<u64>,
) -> cmd_wire::sessions::asks::needs::NeedsRow {
    cmd_wire::sessions::asks::needs::NeedsRow {
        sid: sid.to_string(),
        label: crate::common::cells::Words("t".into()),
        needs: ranked(tier, waited),
        hidden: None,
    }
}

/// 会话外的一项（夹具）：号 `account` 需登录。
fn account_item(account: &str) -> cmd_wire::sessions::asks::needs::ManualItem {
    cmd_wire::sessions::asks::needs::ManualItem::AccountLogin {
        agent: "claude".into(),
        account: account.into(),
        said: account.into(),
        fix: cmd_wire::sessions::asks::needs::ManualFix {
            command: "login-start".into(),
            args: cmd_wire::sessions::asks::needs::LoginStartReq::Account {
                agent: None,
                account: account.into(),
            },
        },
    }
}

/// 计划里要人看的一条（夹具）：工作区 · 片 · 落在哪一格（编号 · 「编号 标题」；`None` ⇒ 没有格可落）。
fn plan_at(workspace: &str, slice: &str, cell: Option<(&str, &str)>) -> NeedAt {
    NeedAt {
        workspace: workspace.into(),
        slice: slice.into(),
        cell: cell.map(|(id, label)| cmd_wire::sessions::asks::needs::NeedsCell {
            id: id.into(),
            label: label.into(),
        }),
    }
}

/// 一项的短名（判先后用）：会话 ⇒ sid；计划 ⇒ `片@格`（没有格 ⇒ `片@-`）；会外 ⇒ `@号`。
fn item_name(i: &cmd_wire::sessions::asks::needs::NeedsItem) -> String {
    use cmd_wire::sessions::asks::needs::{ManualItem, NeedsItem};
    match i {
        NeedsItem::Session { session, .. } => session.sid.clone(),
        NeedsItem::Plan { slice, cell, .. } => {
            format!("{slice}@{}", cell.as_ref().map_or("-", |c| c.id.as_str()))
        }
        NeedsItem::Manual {
            manual: ManualItem::AccountLogin { account, .. },
            ..
        } => format!("@{account}"),
        NeedsItem::Manual { .. } => "@mcp".into(),
    }
}

/// ★ 一台的需手动整份（`sessions-needs`）只经 [`needs_list`] 拼：在等的会话（照 `needs.rank`）· 计划里要人看的每一条（各带它落在的那一格，
/// 没有格可落 ⇒ 不带）· 会话外的每一项，依次排；计划 · 会外各占会话之后的一档（判不出种类的会话也排在计划前）。会外那一截读不出 ⇒ 那一句、那一截不列。
#[test]
fn one_machines_needs_are_sessions_then_plan_cells_then_the_rest() {
    let got = needs_list(
        vec![waiting_row("s", 7, None)],
        &[
            plan_at("/w", "a", Some(("A2-1", "A2-1 乙的一半"))),
            plan_at("/w", "a", None),
        ],
        Ok(vec![account_item("work")]),
        vec![],
    );
    let names: Vec<String> = got.items.iter().map(item_name).collect();
    assert_eq!(names, ["s", "a@A2-1", "a@-", "@work"]);
    assert_eq!(got.manual_unreadable, None);
    let ranks: Vec<u64> = got.items.iter().map(face_core::needs::rank_of).collect();
    assert!(
        ranks.windows(2).all(|w| w[0] <= w[1]),
        "先后就是 rank 的先后：{ranks:?}"
    );
    let v = serde_json::to_value(&got.items[1]).unwrap();
    assert_eq!(
        v,
        json!({"kind": "plan", "rank": v["rank"], "workspace": "/w", "slice": "a",
               "cell": {"id": "A2-1", "label": "A2-1 乙的一半"}})
    );
    let v = serde_json::to_value(&got.items[2]).unwrap();
    assert_eq!(
        v,
        json!({"kind": "plan", "rank": v["rank"], "workspace": "/w", "slice": "a"}),
        "没有格 ⇒ 不带 cell"
    );
    let unreadable = needs_list(vec![], &[], Err("坏了".into()), vec![]);
    assert!(unreadable.items.is_empty());
    assert_eq!(
        unreadable.manual_unreadable,
        Some(crate::common::cells::Words("坏了".into()))
    );
    // 回包两端同一个类型：解得开、重写出来一样。
    let wire = serde_json::to_value(&got).unwrap();
    let back: cmd_wire::sessions::asks::needs::NeedsList =
        serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), wire);
}

/// ★ 会话那一项带写好的会走的钟（[`needs_list`] 一处写）：状态那一句的种类是 `needs.text`、钉条那一句的种类是 `needs.head`，
/// 已等多久那一截留空位（各出口照（`sentAt` − `sinceMs`）＋ 收到以后走过的填）；不知道等了多久 ⇒ 不带。
#[test]
fn a_waiting_session_item_carries_the_written_clock() {
    let mut a = waiting_row("a", 0, Some(5_000));
    a.needs.text = crate::common::cells::Words("核心·t".into());
    a.needs.head = crate::common::cells::Words("核心·h".into());
    let got = needs_list(vec![a, waiting_row("b", 0, None)], &[], Ok(vec![]), vec![]);
    let clock =
        |sid: &str| {
            got.items
                .iter()
                .find_map(|i| match i {
                    cmd_wire::sessions::asks::needs::NeedsItem::Session {
                        session, clock, ..
                    } if session.sid == sid => Some(clock.clone()),
                    _ => None,
                })
                .unwrap()
        };
    let line = |kind: &str| {
        crate::common::cells::Words(copy_core::copy_text(
            "sessionFace.state.waiting",
            &[("kind", kind), ("waited", DUR_SLOT)],
        ))
    };
    assert_eq!(
        clock("a"),
        Some(cmd_wire::sessions::asks::needs::NeedsClock {
            text: line("核心·t"),
            head: line("核心·h"),
        })
    );
    assert_eq!(clock("b"), None, "不知道等了多久 ⇒ 不带");
    let v = serde_json::to_value(&got.items[1]).unwrap();
    assert!(v.get("clock").is_none(), "没有 ⇒ 不带那一键：{v}");
}

/// ★ 这里写的 `rank`（[`needs_rank`] · 计划 · 会外两档）跨台照样比得通：几台的整份交合法那一处（`face_core::needs::merge_needs`，
/// 合法本身的判据在 face-core）后，危险度 · 已等多久 · 会话先计划次会外最后照旧。每一例的几条拆在几台上交进来（期望手写）。
#[test]
fn needs_merge_orders_across_machines_by_the_one_rule() {
    type Case<'a> = (
        &'a str,
        &'a [(&'a str, &'a str, usize, Option<u64>)],
        &'a [&'a str],
    );
    let cases: &[Case] = &[
        (
            "危险度在前",
            &[
                ("devbox", "a", 3, Some(900_000)),
                ("<local>", "b", 1, Some(1000)),
            ],
            &["b", "a"],
        ),
        (
            "同一档等得久的在前",
            &[
                ("<local>", "a", 1, Some(1000)),
                ("devbox", "b", 1, Some(90_000)),
            ],
            &["b", "a"],
        ),
        (
            "不知道等了多久的排这一档最后",
            &[
                ("<local>", "a", 1, None),
                ("devbox", "b", 1, Some(5)),
                ("devbox", "c", 0, None),
            ],
            &["c", "b", "a"],
        ),
        (
            "并列本机在前，再照给的台序与台内的先后",
            &[
                ("devbox", "c", 2, Some(7)),
                ("devbox", "d", 2, Some(7)),
                ("<local>", "a", 2, Some(7)),
                ("<local>", "b", 2, Some(7)),
                ("gpu", "e", 2, Some(7)),
            ],
            &["a", "b", "c", "d", "e"],
        ),
    ];
    for (name, rows, want) in cases {
        let mut machines: Vec<(
            cmd_wire::Machine,
            cmd_wire::sessions::asks::needs::NeedsList,
        )> = Vec::new();
        for (m, sid, tier, waited) in *rows {
            let item = cmd_wire::sessions::asks::needs::NeedsItem::Session {
                rank: ranked(*tier, *waited).rank,
                clock: None,
                session: waiting_row(sid, *tier, *waited),
            };
            match machines.iter_mut().find(|x| x.0.to_string() == *m) {
                Some(x) => x.1.items.push(item),
                None => machines.push((
                    cmd_wire::Machine::named(m.to_string()),
                    cmd_wire::sessions::asks::needs::NeedsList {
                        items: vec![item],
                        ended: vec![],
                        manual_unreadable: None,
                        sent_at: None,
                    },
                )),
            }
        }
        let got = face_core::needs::merge_needs(machines, vec![], false, |m| m.to_string());
        let sids: Vec<String> = got
            .manual
            .items
            .iter()
            .map(|x| item_name(&x.item))
            .collect();
        assert_eq!(&sids, want, "{name}");
        assert_eq!(got.manual.total as usize, rows.len(), "{name}");
        for x in &got.manual.items {
            let (m, ..) = rows.iter().find(|r| r.1 == item_name(&x.item)).unwrap();
            assert_eq!(
                x.origin.to_string(),
                *m,
                "{name}：{} 带回的台不对",
                item_name(&x.item)
            );
        }
    }
    // 两台各一份整份：会话先、计划次之、会外最后；计划 · 会外并列时本机在前（读不出 · 没问到那几台的带法在 face-core 判）。
    let remote = needs_list(
        vec![waiting_row("r", 1, Some(5))],
        &[plan_at("/w", "x", None)],
        Err("读不懂".into()),
        vec![],
    );
    let local = needs_list(
        vec![],
        &[plan_at("/v", "y", Some(("A1", "A1 甲")))],
        Ok(vec![account_item("home")]),
        vec![],
    );
    let got = face_core::needs::merge_needs(
        vec![
            (cmd_wire::Machine::named("devbox"), remote),
            (cmd_wire::Machine::local(), local),
        ],
        vec![],
        false,
        |m| m.to_string(),
    );
    let names: Vec<String> = got
        .manual
        .items
        .iter()
        .map(|x| item_name(&x.item))
        .collect();
    assert_eq!(names, ["r", "y@A1", "x@-", "@home"]);
    assert_eq!(got.manual.total, 4);
}

/// 钉条第一行由核心写（`head`：种类 ＋ 工具名，「等批准 · Bash」），等宽那一段也由核心挑（`headCode`：批准 · 回答 · 放行带主参数，
/// 别的不带）；短的那一格 `text` 照旧（别处用）。
#[test]
fn needs_carries_the_pinned_bar_headline_written_with_the_tool() {
    use crate::agents::WaitOn as W;
    let call = |id: &str, name: &str, what: Option<&str>| PendingCall {
        id: id.into(),
        name: name.into(),
        what: what.map(str::to_string),
        at: None,
        at_ms: None,
        state: StepWait::Unclear,
        why: None,
        text: None,
        why_text: None,
    };
    let wait = |w: Option<W>| PidWait {
        waiting_for: w,
        since_ms: None,
        read_at_ms: 0,
    };
    let bash = vec![call("b", "Bash", Some("rm -rf build/"))];
    let plan = vec![call("p", "ExitPlanMode", Some("计划正文头一行"))];
    let n = shown_of(Some(tree()), &bash, Some(&wait(Some(W::Permission)))).unwrap();
    assert_eq!(
        n.head.0,
        copy_core::copy_text("needs.bar.approve", &[("tool", "Bash")])
    );
    assert_eq!(n.head_code.as_deref(), Some("rm -rf build/"));
    assert_eq!(
        n.text.0,
        copy_core::copy_text("beSession.needs.approve", &[]),
        "短的那一格照旧"
    );
    let n = shown_of(Some(tree()), &plan, Some(&wait(Some(W::Permission)))).unwrap();
    assert_eq!(n.head.0, copy_core::copy_text("needs.bar.plan", &[]));
    assert_eq!(n.head_code, None, "计划不带等宽那一段");
    let n = shown_of(Some(tree()), &bash, Some(&wait(Some(W::Network)))).unwrap();
    assert_eq!(n.head.0, copy_core::copy_text("needs.bar.network", &[]));
    assert_eq!(n.head_code.as_deref(), Some("rm -rf build/"));
    for (w, key) in [
        (Some(W::Worker), "needs.bar.worker"),
        (Some(W::Goal), "needs.bar.goal"),
        (Some(W::Dialog), "beSession.needs.choose"),
        (None, "beSession.needs.unknown"),
    ] {
        let n = shown_of(Some(tree()), &[], Some(&wait(w))).unwrap();
        assert_eq!(n.head.0, copy_core::copy_text(key, &[]), "{w:?}");
        assert_eq!(n.head_code, None, "{w:?}");
    }
    // 批准框但判不出工具名 ⇒ 第一行就是短的那一格。
    let n = shown_of(Some(tree()), &[], Some(&wait(Some(W::Permission)))).unwrap();
    assert_eq!(
        (n.kind, n.head.clone()),
        (NeedsKind::Approve, n.text.clone())
    );
}

/// ★ 钉条第一行状态格打头（同「等批准 · Bash」）：每一种的 `head` 都以它短的那一格（`needs_words`）起头 ——
/// 计划写「等批准 · 计划」，不写「计划 · 等批准」。
#[test]
fn every_needs_head_starts_with_its_status_cell() {
    for kind in NEEDS_BY_DANGER {
        let head = needs_head(kind, Some("Bash")).0;
        let word = needs_words(kind).0;
        assert!(
            head.starts_with(&word),
            "{kind:?}：钉条第一行「{head}」没有以状态格「{word}」打头"
        );
    }
}

/// ★ **没身份的簿记行不成卡，但不悄悄丢**：会话事实 `quietUnread` 照实记几行、哪几种（首见序）、写好的一句。
/// 带身份的未知行（照旧成卡）· 认识的类型（含形状变了的）都不算进来。接力扫 == 一次扫完；快路不漏它（行里没有 `"uuid"`）。
#[test]
fn bookkeeping_lines_nobody_reads_are_counted_in_the_facts() {
    let recs = vec![
        json!({"type": "some-future-ledger", "sessionId": "s", "n": 1}),
        json!({"type": "some-future-kind", "uuid": "u-1", "parentUuid": "p-1", "timestamp": "t"}),
        json!({"type": "other-future-ledger", "sessionId": "s"}),
        json!({"type": "mode", "sessionId": "s"}),
        json!({"type": "ai-title", "sessionId": "s"}),
        json!({"type": "some-future-ledger", "sessionId": "s", "n": 2}),
    ];
    let text = jsonl(&recs);
    let whole = scan_all(&text);
    assert_eq!(
        serde_json::to_value(&whole.quiet_unread).unwrap(),
        json!({
            "count": 3,
            "kinds": ["some-future-ledger", "other-future-ledger"],
            "text": copy_core::copy_text(
                "record.unread.quiet",
                &[("n", "3"), ("types", "some-future-ledger · other-future-ledger")]
            ),
        })
    );
    // 一行都没有 ⇒ null。
    assert_eq!(scan_all(&jsonl(&recs[1..2])).quiet_unread, None);
    // 接力扫 == 一次扫完。
    let mut cuts = vec![0usize];
    cuts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    for cut in cuts {
        let head = scan_all(&text[..cut]);
        let resumed = scan_facts(&text.as_bytes()[cut..], head, &Vec::new(), None).unwrap();
        assert_eq!(resumed, whole, "在字节 {cut} 处接力");
    }
}

/// 状态一句里会走的那一截（`line`）：pidfile 说的那一态 ＋ 记录里的事实。在跑 ⇒ 那一步与它跑了多久；在等 ⇒ 等的种类与已等多久；
/// 闲着 ⇒ 最后一句多久前；不活 ⇒ 没有这一句。
#[test]
fn the_state_line_follows_the_pidfile_state_and_the_record_facts() {
    use crate::agents::SessionActivity as A;
    let t0: u64 = 1_700_000_000_000;
    let now = t0 + 2 * 60_000;
    let f = SessionFacts {
        pending: vec![PendingCall {
            id: "c1".into(),
            name: "Bash".into(),
            what: Some("make test".into()),
            at: None,
            at_ms: Some(t0 as i64),
            state: StepWait::Running,
            why: None,
            text: None,
            why_text: None,
        }],
        last_say: Some(LastSay {
            text: "好了".into(),
            at: None,
            at_ms: Some(t0 as i64),
        }),
        ..Default::default()
    };
    let w = line_of(Some(A::Working), &f, None).unwrap();
    assert_eq!(
        w.text.0,
        copy_core::copy_text("sessionFace.state.running", &[("tool", "Bash")]),
        "定格的字不带时长"
    );
    let clock = w.clock.unwrap();
    assert_eq!(
        clock.text.0,
        copy_core::copy_text(
            "sessionFace.state.runningFor",
            &[("tool", "Bash"), ("dur", "{dur}")]
        )
    );
    assert_eq!(clock.from, t0);
    assert_eq!(w.peek.unwrap().0, "make test");

    let i = line_of(Some(A::Idle), &f, None).unwrap();
    assert_eq!(
        i.text.0,
        copy_core::copy_text("beSession.activity.idle", &[])
    );
    assert_eq!(
        i.clock.as_ref().unwrap().text.0,
        copy_core::copy_text("sessionFace.state.idleSeen", &[("ago", "{dur}")])
    );
    assert_eq!(i.clock.unwrap().from, t0);
    assert_eq!(i.peek.unwrap().0, "好了");

    let w = needs_of(
        Some(tree()),
        &f.pending,
        Some(&PidWait {
            waiting_for: Some(crate::agents::WaitOn::Permission),
            since_ms: Some(t0),
            read_at_ms: now,
        }),
    );
    let n = line_of(Some(A::NeedsYou), &f, w.as_ref()).unwrap();
    let kind = w.as_ref().unwrap().text.0.clone();
    assert_eq!(n.text.0, kind, "在等：定格的字是等的种类");
    assert_eq!(
        n.clock.as_ref().unwrap().text.0,
        copy_core::copy_text(
            "sessionFace.state.waiting",
            &[("kind", &kind), ("waited", "{dur}")]
        )
    );
    assert_eq!(n.clock.unwrap().from, t0);
    assert!(
        line_of(Some(A::NeedsYou), &f, None)
            .unwrap()
            .clock
            .is_none(),
        "没交在等的那一份 ⇒ 不知何时起等，不带会走的"
    );

    assert!(line_of(None, &f, w.as_ref()).is_none(), "不活 ⇒ 没有这一句");

    // 需手动那一份说得出是哪一轮在等：带这一次开始等的时刻，与脸上会走的那一句起点同一个来源（出口拿它对脸，对不上 ⇒ 不画上一轮那份）。
    assert_eq!(w.as_ref().unwrap().since_ms, Some(t0));
    let unknown = needs_of(
        Some(tree()),
        &f.pending,
        Some(&PidWait {
            waiting_for: Some(crate::agents::WaitOn::Permission),
            since_ms: None,
            read_at_ms: now,
        }),
    );
    assert_eq!(
        unknown.as_ref().unwrap().since_ms,
        None,
        "说不出几时起等 ⇒ 不带，不猜"
    );
    assert!(line_of(Some(A::NeedsYou), &f, unknown.as_ref())
        .unwrap()
        .clock
        .is_none());
}

/// 一条收场通知（框里那几格；记录带 `uuid` 与时刻，翻得成通用记录）。
fn notice(uuid: &str, task: &str, status: &str, at: &str) -> Value {
    json!({"type": "user", "uuid": uuid, "timestamp": at, "isMeta": true,
           "origin": {"kind": "task-notification"},
           "message": {"role": "user", "content": format!("<task-notification>\n<task-id>{task}</task-id>\n<status>{status}</status>\n<summary>s-{task}</summary>\n</task-notification>")}})
}

/// 一条系统注入（画成旁注细条）。
fn injected(uuid: &str, at: &str) -> Value {
    json!({"type": "user", "uuid": uuid, "isMeta": true, "timestamp": at,
           "message": {"role": "user", "content": "<system-reminder>r</system-reminder>"}})
}

/// 一条代理的回复（`blocks` 是正文 ⇒ 一张卡；只有思考 ⇒ 过程那几步）。
fn reply(uuid: &str, at: &str, blocks: Value) -> Value {
    json!({"type": "assistant", "uuid": uuid, "timestamp": at,
           "message": {"role": "assistant", "content": blocks}})
}

/// ★ 通知组：相邻（中间只隔着画成旁注细条 · 不画的记录）的几条并一组，按首条的记录 id 记；交回过的那几条不露（交回晚到也照新的重算）；
/// 露着不止一条 ⇒ 组头写好（几条 · 时段 · 失败几条），只露一条 ⇒ 没有组头（那一条照自己那一行）；接力扫 == 一次扫完。
#[test]
fn adjacent_notices_make_one_group_and_handed_back_ones_hide() {
    let tz = crate::common::time::Tz::named("Asia/Shanghai").unwrap();
    let mut recs = vec![
        notice("w1", "t1", "completed", "2026-01-01T06:02:00.000Z"),
        injected("s1", "2026-01-01T06:03:00.000Z"),
        notice("w2", "t2", "failed", "2026-01-01T06:05:00.000Z"),
        reply(
            "a1",
            "2026-01-01T06:06:00.000Z",
            json!([{"type": "text", "text": "y"}]),
        ),
        notice("w3", "t3", "completed", "2026-01-01T06:07:00.000Z"),
    ];
    let mut f = scan_all(&jsonl(&recs));
    settle_notices(&mut f, &tz);
    assert_eq!(f.notices.len(), 2, "两组：回复那一张卡隔开了");
    let g = &f.notices[0];
    assert_eq!(g.id, "w1");
    assert_eq!(g.members, ["w1", "w2"]);
    assert!(g.hidden.is_empty());
    assert_eq!(
        g.head.as_ref().map(|w| w.0.as_str()),
        Some(
            copy_core::copy_text(
                "speaker.notice.many",
                &[
                    ("n", "2"),
                    ("span", "14:02–14:05"),
                    (
                        "fail",
                        &copy_core::copy_text("speaker.notice.fails", &[("n", "1")])
                    ),
                ],
            )
            .as_str()
        )
    );
    assert!(g.failed);
    let lone = &f.notices[1];
    assert_eq!(lone.members, ["w3"]);
    assert_eq!(lone.head, None, "只露一条 ⇒ 照它自己那一行");
    assert!(!lone.failed);

    // w2 那个子运行后来交回了 ⇒ 它那条不露、组头跟着没了。
    recs.push(handback("t2", true));
    let text = jsonl(&recs);
    let mut f = scan_all(&text);
    settle_notices(&mut f, &tz);
    let g = &f.notices[0];
    assert_eq!(g.members, ["w1", "w2"]);
    assert_eq!(g.hidden, ["w2"]);
    assert_eq!(g.head, None);
    assert!(!g.failed, "失败的那条交回了，露着的没有失败");

    // 整组都交回了 ⇒ 成员全在 hidden 里。
    recs.push(handback("t3", true));
    let mut f = scan_all(&jsonl(&recs));
    settle_notices(&mut f, &tz);
    assert_eq!(f.notices[1].hidden, ["w3"]);
    assert_eq!(f.notices[1].head, None);

    // 接力扫 == 一次扫完（累加的那几格跟着留下）。
    let whole = scan_all(&text);
    let mut cuts = vec![0usize];
    cuts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    for cut in cuts {
        let head = scan_all(&text[..cut]);
        let resumed = scan_facts(&text.as_bytes()[cut..], head, &Vec::new(), None).unwrap();
        assert_eq!(resumed, whole, "在字节 {cut} 处接力，结果与一次扫完不同");
    }
}

/// 通知组有上界：超了丢最早的那几组。
#[test]
fn notice_groups_are_bounded() {
    let mut recs = Vec::new();
    for i in 0..NOTICE_KEEP + 2 {
        recs.push(notice(
            &format!("n{i}"),
            &format!("t{i}"),
            "completed",
            "2026-01-01T06:00:00.000Z",
        ));
        recs.push(reply(
            &format!("a{i}"),
            "2026-01-01T06:00:00.000Z",
            json!([{"type": "text", "text": "y"}]),
        ));
    }
    let mut f = scan_all(&jsonl(&recs));
    settle_notices(&mut f, &crate::common::time::Tz::default());
    assert_eq!(f.notices.len(), NOTICE_KEEP);
    assert_eq!(f.notices[0].id, "n2", "超了丢最早的");
}

/// ★ 状态一句交「这一份界面答得了」那一格（脸上的点照它分待答请求 · 需手动）：只看配好的那一份交没交 `ask`，不另判；
/// 在等人才有，在跑 · 闲着恒为否。
#[test]
fn the_state_line_says_asks_only_when_the_dressed_need_carries_an_ask() {
    use crate::agents::asks::{specimen, Asked};
    use crate::agents::SessionActivity as A;
    let f = SessionFacts::default();
    let hung = |clear: bool| {
        let mut a = Asked {
            ask: specimen(),
            since_ms: 1_000,
        };
        if clear {
            a.ask.choices.clear();
        }
        dress_ask_with(None, Some(a), 4_000)
    };
    let asks = |a: A, w: Option<Needs>| line_of(Some(a), &f, w.as_ref()).map(|l| l.asks());
    assert_eq!(asks(A::NeedsYou, hung(false)), Some(true), "挂着有选项");
    assert_eq!(asks(A::NeedsYou, hung(true)), Some(false), "挡着终端的");
    assert_eq!(asks(A::NeedsYou, None), Some(false), "没配上请求");
    assert_eq!(
        asks(A::Working, hung(false)),
        Some(false),
        "一轮在跑、没在等人"
    );
}

/// ★ 在等的那一份只经脸出：会话事实写出去不带 `needs`（`line_of` 照拿配上的那一份）；`Needs` 写出去带起点 `sinceMs`、不带已等多久
/// （状态一句会走的那一截也照这个起点）。
#[test]
fn the_needs_leave_the_facts_and_their_start_stays_in_the_backend() {
    use crate::agents::asks::{specimen, Asked};
    use crate::agents::SessionActivity as A;
    let n = dress_ask_with(
        None,
        Some(Asked {
            ask: specimen(),
            since_ms: 1_000,
        }),
        4_000,
    )
    .expect("挂着的请求配出一份");
    assert_eq!(n.since_ms, Some(1_000), "起点在后端那一份上");
    let mut f = SessionFacts::default();
    f.needs = Some(n.clone());
    let facts = serde_json::to_value(&f).unwrap();
    assert!(facts.get("needs").is_none(), "会话事实不带 needs：{facts}");
    let wire = serde_json::to_value(&n).unwrap();
    assert_eq!(wire["sinceMs"], 1_000, "线上带起点：{wire}");
    assert!(wire.get("waitedMs").is_none(), "线上不带已等多久：{wire}");
    let line = line_of(Some(A::NeedsYou), &f, f.needs.as_ref()).expect("在等人有那一句");
    assert_eq!(
        line.clock.map(|c| c.from),
        Some(1_000),
        "会走的那一截照后端那一份的起点"
    );
}
