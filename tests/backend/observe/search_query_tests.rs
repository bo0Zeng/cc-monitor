use super::test_support::{lines_into, opts_from_words};
use super::*;

/// 一个会话的命中那一行，按 JSON 看（判据按格名比）。
fn hits_v(
    path: &Path,
    entry: &FileEntry,
    q: &str,
    opts: &SearchOpts,
    budget: &mut SnippetBudget,
    updated_at: i64,
) -> Option<Value> {
    session_hits_in(path, entry, q, opts, budget, updated_at)
        .map(|h| serde_json::to_value(h).unwrap())
}

// ⚠ `extract_*` / `user_text` / `find_ci` / `make_snippet` 那 4 条单元测试
// **随实现在口径的家里**（通用那几条在 `search_rules_tests.rs`，记录文本那几条在 `agents/claudecode/text_tests.rs`）。
// 在这里再抄一份 = 又在本文件养出一个「口径的家」，正是这里要治的形状。

#[test]
fn search_end_to_end_and_rejects_traversal() {
    let tmp = std::env::temp_dir().join(format!("ccm-search-test-{}", std::process::id()));
    let proj = tmp.join("projects").join("proj-a");
    std::fs::create_dir_all(&proj).unwrap();
    let jsonl = proj.join("s1.jsonl");
    std::fs::write(
        &jsonl,
        [
            r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/home/pi/proj","message":{"role":"user","content":"请用 Docker 部署"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-01-01T00:00:01Z","message":{"role":"assistant","content":[{"type":"text","text":"好的，用 docker compose"}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();

    let opts = SearchOpts {
        include_tools: false,
        scope: None,
        after_ms: 0,
        limit: 300,
        titles: false,
    };
    // 会话那一格来自索引：整份读进一格 `FileEntry`，查询对它跑。
    let mut entry = FileEntry::empty(crate::agents::claudecode::AGENT_KIND, true);
    entry
        .take(
            None,
            &mut Blocks::new(&std::fs::read(&jsonl).expect("读夹具")[..], 1 << 20),
        )
        .expect("读得动");
    let mut budget = SnippetBudget::new(opts.limit);
    let hit = hits_v(
        &jsonl,
        &entry,
        "docker",
        &opts,
        &mut budget,
        1_700_000_000_000,
    )
    .expect("must hit");
    assert_eq!(hit["sessionId"], "s1");
    assert_eq!(
        hit["updatedAt"], 1_700_000_000_000i64,
        "updatedAt 用调用方传进来的那份"
    );
    assert_eq!(hit["projectPath"], "/home/pi/proj");
    assert_eq!(
        (hit["hits"].as_array().unwrap().len(), &hit["moreHits"]),
        (2, &serde_json::json!(0)),
        "user + assistant both match 'docker' ci"
    );
    assert_eq!(
        hit["hitsTruncated"], false,
        "预算充足、两条都给了 snippet ⇒ 没被截断"
    );

    // scope=user → 只 user 命中
    let opts_u = SearchOpts {
        include_tools: false,
        scope: Some("user"),
        after_ms: 0,
        limit: 300,
        titles: false,
    };
    let mut budget2 = SnippetBudget::new(opts_u.limit);
    let hu = hits_v(&jsonl, &entry, "docker", &opts_u, &mut budget2, 1).expect("user hits");
    assert_eq!(hu["hits"].as_array().unwrap().len(), 1);

    std::fs::remove_dir_all(&tmp).ok();
}

/// agent 回报（子 agent 交回 / 发来的话 · 另一个会话发来的话）搜得到，
/// 命中的 `who` 写回报那个词（谁说的只 `who_of` 一处判）；`scope` 认 `report`（只要它）、`user` 不含它（只要人说的）。
/// 正控：人说的那一条照旧写人那个词。
#[test]
fn agent_reports_are_searchable_as_their_own_kind() {
    let lines = [
        r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/p","message":{"role":"user","content":"部署脚本要加回滚"}}"#,
        r#"{"type":"user","uuid":"r1","timestamp":"2026-01-01T00:00:01Z","message":{"role":"user","content":"<agent-message from=\"a1\">回滚已加好，部署脚本测过了</agent-message>"}}"#,
        r#"{"type":"user","uuid":"p1","timestamp":"2026-01-01T00:00:02Z","message":{"role":"user","content":"<cross-session-message from=\"s9\">那边的部署脚本也要改</cross-session-message>"}}"#,
    ]
    .join("\n");
    let mut entry = FileEntry::empty(crate::agents::claudecode::AGENT_KIND, true);
    entry
        .take(None, &mut Blocks::new(lines.as_bytes(), 1 << 20))
        .expect("读得动");
    let path = std::path::Path::new("/x/projects/p/s1.jsonl");
    let ask = |scope: Option<&'static str>| {
        let opts = SearchOpts {
            include_tools: false,
            scope,
            after_ms: 0,
            limit: 300,
            titles: false,
        };
        let mut b = SnippetBudget::new(opts.limit);
        hits_v(path, &entry, "部署脚本", &opts, &mut b, 1)
    };
    let all = ask(None).expect("三条都命中");
    let who: Vec<&str> = all["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["who"].as_str().unwrap())
        .collect();
    let (user, report) = (
        who_of(crate::agents::claudecode::AGENT_KIND, "user"),
        who_of(crate::agents::claudecode::AGENT_KIND, "report"),
    );
    assert_ne!(user, report, "人说的与回报写成两个词");
    assert_eq!(who, vec![user.as_str(), report.as_str(), report.as_str()]);
    assert!(all["hits"][0].get("kind").is_none(), "命中不再带 kind");
    let n = |r: Value| r["hits"].as_array().unwrap().len();
    assert_eq!(n(ask(Some("report")).unwrap()), 2);
    assert_eq!(n(ask(Some("user")).unwrap()), 1, "user 只要人说的");
    assert!(ask(Some("assistant")).is_none());
}

/// 系统注入（`isMeta` 的那一条 · 字全是注入的那一条）搜不到：界面「显示系统注入」关着时它不在任何读路径上，
/// 开着也只是排版（会话内查找不分开关，一律不搜注入）。含工具内容也一样。正控：人说的那一条照旧命中。
#[test]
fn system_injections_are_never_searched() {
    let lines = [
        r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/p","message":{"role":"user","content":"查一下注入词甲"}}"#,
        r#"{"type":"user","uuid":"m1","timestamp":"2026-01-01T00:00:01Z","isMeta":true,"message":{"role":"user","content":"注入词乙只在这里"}}"#,
        r#"{"type":"user","uuid":"m2","timestamp":"2026-01-01T00:00:02Z","message":{"role":"user","content":"<system-reminder>注入词丙只在这里</system-reminder>"}}"#,
    ]
    .join("\n");
    let mut entry = FileEntry::empty(crate::agents::claudecode::AGENT_KIND, true);
    entry
        .take(None, &mut Blocks::new(lines.as_bytes(), 1 << 20))
        .expect("读得动");
    let path = std::path::Path::new("/x/projects/p/s1.jsonl");
    let ask = |q: &str, include_tools: bool| {
        let opts = SearchOpts {
            include_tools,
            scope: None,
            after_ms: 0,
            limit: 300,
            titles: false,
        };
        let mut b = SnippetBudget::new(opts.limit);
        hits_v(path, &entry, q, &opts, &mut b, 1)
    };
    for tools in [false, true] {
        assert!(ask("注入词乙", tools).is_none(), "isMeta 那一条不搜");
        assert!(ask("注入词丙", tools).is_none(), "全是注入的那一条不搜");
        assert_eq!(
            ask("注入词甲", tools).unwrap()["hits"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}

// ── 口径只有一个家：三条行为判据 ──────────────────────────────────────────
// 它们**不判源码文本**（那是判写法，且今天两侧本来就一样，会恒绿）。
// 判的是「本侧真跑出来的东西跟不跟 `search_rules` 走」。

/// 建一棵 `<home>/projects/<proj>/<sid>.jsonl` 语料，`mtimes` 按给定毫秒设。
fn corpus(tag: &str, sessions: &[(&str, i64, usize)]) -> std::path::PathBuf {
    let tmp = std::env::temp_dir().join(format!("ccm-kr100-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&tmp).ok();
    for (sid, mtime_ms_val, n_hits) in sessions {
        let proj = tmp.join("projects").join(format!("p-{sid}"));
        std::fs::create_dir_all(&proj).unwrap();
        let jsonl = proj.join(format!("{sid}.jsonl"));
        let lines: Vec<String> = (0..*n_hits)
            .map(|i| {
                format!(
                    r#"{{"type":"user","uuid":"{sid}-{i}","timestamp":"2026-01-01T00:00:0{}Z","cwd":"/w","message":{{"role":"user","content":"命中 docker 第 {i} 条"}}}}"#,
                    i % 10
                )
            })
            .collect();
        std::fs::write(&jsonl, lines.join("\n")).unwrap();
        let t = filetime_from_ms(*mtime_ms_val);
        set_mtime(&jsonl, t);
    }
    tmp
}
fn filetime_from_ms(ms: i64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64)
}
/// 只用 std 设 mtime（本 crate 不引 `filetime`）。
///
/// 🔴 **这一处用 `std::fs::File::set_times`，不加 `cfg`。**
/// `unsafe { libc::utimensat(libc::AT_FDCWD, …) }` 那两个名字在
/// `x86_64-pc-windows-msvc` 上**不存在**（`libc` 的 Windows 侧没有它们），
/// 后端那条「Windows 编得过」的跨 target check 在 **test 档**上会红。
///
/// ⚠ **为什么这一处与 `sidecars/codepicture/acquire.rs` 那三条的处置相反**：
/// 那三条断的是**只在 unix 上成立的语义**（可执行位 · `chmod` 造出来的 `EACCES`），
/// 换个平台连前提都不成立 ⇒ 加 `cfg`；而**「把一份文件的 mtime 设成某个值」在
/// Windows 上照样成立**，缺的只是一条跨平台的写法 —— `std` 从 1.75 起就有
/// （[`std::fs::FileTimes`]）。⇒ 这一处该换 API，不该加 `cfg`：加了 `cfg`
/// 就等于把「预算按最近优先花」那一族判据在 Windows 上整族关掉，而它们本来跑得了。
///
/// ⚠ atime 与 mtime **设同一个值**。
fn set_mtime(p: &Path, t: std::time::SystemTime) {
    let f = std::fs::File::options()
        .write(true)
        .open(p)
        .expect("打开要改 mtime 的那份文件失败，本条判据的前提没建起来");
    f.set_times(std::fs::FileTimes::new().set_accessed(t).set_modified(t))
        .expect("set_times 失败，本条判据的前提没建起来");
}

fn run_search(home: &Path, q: &str, limit: usize) -> Vec<Value> {
    let opts = SearchOpts {
        include_tools: false,
        scope: None,
        after_ms: 0,
        limit,
        titles: false,
    };
    let mut buf: Vec<u8> = Vec::new();
    search_counting(home, q, &opts, &mut lines_into(&mut buf)).expect("search ok");
    String::from_utf8(buf)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// **预算按最近优先花** —— 输出的行序就是预算顺序。
///
/// 死值验①（恢复成「按文件系统先走到的顺序」）当场红：语料刻意让
/// **创建序 / 名字序 与 mtime 序相反**，所以只要把 `sort_by_recency` 拿掉，
/// 第一行就不再是最新那个会话。
#[test]
fn the_snippet_budget_goes_to_the_most_recent_sessions() {
    // 创建序 old → mid → new；mtime 序 new(3000) > mid(2000) > old(1000)
    let home = corpus(
        "order",
        &[("old", 1_000, 3), ("mid", 2_000, 3), ("new", 3_000, 3)],
    );
    let rows = run_search(&home, "docker", 300);
    let ids: Vec<String> = rows
        .iter()
        .map(|r| r["sessionId"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        ids,
        vec!["new", "mid", "old"],
        "预算/输出顺序必须是最近优先（与 monitor 的 `updated_at desc` 同一份 \
             `search_rules::sort_by_recency`）。收口前这里没有排序、按 readdir 走 —— \
             而两侧的**展示**顺序都是最近优先 ⇒ 缺 snippet 的正好是列表最上面那几张卡。"
    );

    // 预算只够 2 条 ⇒ 两条都必须花在**最新**那个会话上。
    let rows = run_search(&home, "docker", 2);
    let newest = rows.iter().find(|r| r["sessionId"] == "new").unwrap();
    assert_eq!(
        newest["hits"].as_array().unwrap().len(),
        2,
        "预算先给最新的"
    );
    for r in rows.iter().filter(|r| r["sessionId"] != "new") {
        assert_eq!(r["hits"].as_array().unwrap().len(), 0);
    }
    std::fs::remove_dir_all(&home).ok();
}

/// **截断说得出话**，而且与「本会话就这么点命中」分得开。
#[test]
fn truncation_is_stated_not_left_to_an_empty_array() {
    let home = corpus("trunc", &[("a", 3_000, 2), ("b", 2_000, 5)]);
    // 预算 2 ⇒ 全给 a，b 一条 snippet 都没有。
    let rows = run_search(&home, "docker", 2);
    let a = rows.iter().find(|r| r["sessionId"] == "a").unwrap();
    let b = rows.iter().find(|r| r["sessionId"] == "b").unwrap();
    assert_eq!(a["hitsTruncated"], false, "a 全给到了 ⇒ 没被砍");
    assert_eq!(b["hits"].as_array().unwrap().len(), 0);
    assert_eq!(b["moreHits"], 5);
    assert_eq!(
        b["hitsTruncated"], true,
        "🔴 `moreHits>0` 而 `hits: []` 必须自己说出「我被预算砍了」—— \
             单看条数分不开「预算砍的」与「本会话只摆前几处」。"
    );
    // 预算充足 ⇒ 两个都 false（反空真：这条判据不是恒 true）
    let rows = run_search(&home, "docker", 300);
    for r in &rows {
        assert_eq!(r["hitsTruncated"], false, "预算充足时不许乱报截断");
    }
    std::fs::remove_dir_all(&home).ok();
}

/// 每个会话只给前 3 处命中（两端照摆），`moreHits` 是这一行之外真还有的那几处（界面写「+N 处」）：
/// 7 处 ⇒ 3 ＋ 4；2 处 ⇒ 2 ＋ 0；预算花完、一条没给 ⇒ 0 ＋ 全部。
#[test]
fn a_session_gives_its_first_three_hits_and_counts_the_rest() {
    let home = corpus("more", &[("a", 3_000, 7), ("b", 2_000, 2), ("c", 1_000, 5)]);
    let rows = run_search(&home, "docker", 5);
    std::fs::remove_dir_all(&home).ok();
    let got: Vec<Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!([
                r["sessionId"],
                r["hits"].as_array().unwrap().len(),
                r["moreHits"]
            ])
        })
        .collect();
    assert_eq!(
        got,
        [
            serde_json::json!(["a", 3, 4]),
            serde_json::json!(["b", 2, 0]),
            serde_json::json!(["c", 0, 5])
        ]
    );
}

/// 第 ③ 条（本侧那一半）：**改 `search_rules` 一处，本侧真跑出来的东西跟着变**。
///
/// 期望值**从 `search_rules::SNIPPET_CTX` 取**，实际值从本文件的生产管线
/// （`search` → `session_hits_in` → `search_rules::make_snippet`）来。
/// · 改 core 的 `SNIPPET_CTX` ⇒ 实际与期望**一起动**，本条仍绿（＝行为跟着变了）；
/// · 本侧哪天自己写回一个 `const SNIPPET_CTX = 48` ⇒ 实际不动、期望动 ⇒ **当场红**。
/// monitor 侧原有一条同形的（随 monitor 内存索引一起删了：本机搜索也走本条测的这一份）。
#[test]
fn the_snippet_window_comes_from_core() {
    let ctx = search_rules::SNIPPET_CTX;
    let filler = "x".repeat(ctx * 4);
    let tmp = std::env::temp_dir().join(format!("ccm-kr100-ctx-{}", std::process::id()));
    std::fs::remove_dir_all(&tmp).ok();
    let proj = tmp.join("projects").join("p");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(
        proj.join("s.jsonl"),
        format!(
            r#"{{"type":"user","uuid":"u","timestamp":"2026-01-01T00:00:00Z","cwd":"/w","message":{{"role":"user","content":"{filler}docker{filler}"}}}}"#
        ),
    )
    .unwrap();
    let rows = run_search(&tmp, "docker", 300);
    let hit = &rows[0]["hits"][0];
    // 两侧都截断了 ⇒ before = `…` + ctx 字符、after = ctx 字符 + `…`
    assert_eq!(
        hit["before"].as_str().unwrap().chars().count(),
        ctx + 1,
        "snippet 前窗必须等于 `search_rules::SNIPPET_CTX`（={ctx}）+ 省略号"
    );
    assert_eq!(hit["after"].as_str().unwrap().chars().count(), ctx + 1);
    std::fs::remove_dir_all(&tmp).ok();
}

/// 〔E 吞错普查点名 `search_query` 那一处〕**读不动的会话不许从结果里静默消失**：
/// 两份会话都含那个词，其中一份不是合法 UTF-8（整份读不动）⇒ 结果只有读得动的那一份（行形状不动），
/// 而这一趟回的「读不动」数 == 1、那句总账说出这个数；全都读得动 ⇒ 0、不说话（两向）。
///
/// （逐字）「处置不是别吞，是吞了要留一行日志」。
#[test]
fn w5vis_an_unreadable_session_is_counted_and_said_not_silently_dropped() {
    let tmp = std::env::temp_dir().join(format!("ccm-w5vis-search-{}", std::process::id()));
    std::fs::remove_dir_all(&tmp).ok();
    let proj = tmp.join("projects").join("p");
    std::fs::create_dir_all(&proj).unwrap();
    let rec = r#"{"type":"user","uuid":"u","timestamp":"2026-01-01T00:00:00Z","cwd":"/w","message":{"role":"user","content":"docker"}}"#;
    std::fs::write(proj.join("good.jsonl"), rec).unwrap();
    let opts = opts_from_words(&[]);
    let mut buf = Vec::new();
    assert_eq!(
        search_counting(&tmp, "docker", &opts, &mut lines_into(&mut buf)).expect("search ok"),
        0,
        "全都读得动却报了读不动"
    );
    let mut bad = rec.as_bytes().to_vec();
    bad.extend_from_slice(b"\n\xff\xfe docker\n");
    std::fs::write(proj.join("bad.jsonl"), &bad).unwrap();
    let mut buf = Vec::new();
    let n = search_counting(&tmp, "docker", &opts, &mut lines_into(&mut buf)).expect("search ok");
    assert_eq!(n, 1, "读不动的那一份没被数到");
    let rows: Vec<Value> = String::from_utf8(buf)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 1, "结果行数不对：{rows:?}");
    assert_eq!(rows[0]["sessionId"], "good");
    assert_eq!(unreadable_note(0), None);
    let note = unreadable_note(n).expect("读不动 1 份却不说");
    assert!(note.contains('1'), "{note}");
    std::fs::remove_dir_all(&tmp).ok();
}

/// 命中带这台判的整份脸（点）· `isBg` · `can`（与历史清单的行同一张规则，`history::listing::can_of`）：
/// 在跑的（这台有它的 pidfile、进程活着）⇒ 切过去；后台分身 ⇒ 要恢复主会话、不能分叉；其余 ⇒ 能恢复。
/// 跨语言金样 `tests/__fixtures__/history-search-row.golden.json`（TS 严格解码器读同一份）。
#[test]
fn a_hit_carries_this_machines_face_and_can() {
    use serde_json::json;
    let home = corpus(
        "can",
        &[("live1", 3000, 1), ("ended1", 2000, 1), ("bg1", 1000, 1)],
    );
    let bg = home.join("projects/p-bg1/bg1.jsonl");
    let mut text = std::fs::read_to_string(&bg).unwrap();
    text.push_str("\n{\"type\":\"system\",\"sessionKind\":\"bg\"}");
    std::fs::write(&bg, text).unwrap();
    set_mtime(&bg, filetime_from_ms(1000));
    let sessions = crate::agents::claudecode::paths::sessions_root(&home);
    std::fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    // 记下真的启动时刻：身份核上就是活的（不靠测试二进制的路径像不像那一家）。
    let ticks = crate::platform::proc::proc_starttime(pid).expect("读得到自己的启动时刻");
    std::fs::write(
        sessions.join(format!("{pid}.json")),
        format!("{{\"pid\":{pid},\"sessionId\":\"live1\",\"procStart\":\"{ticks}\"}}"),
    )
    .unwrap();
    let rows = run_search(&home, "docker", 50);
    let prefix = home.canonicalize().unwrap().to_string_lossy().into_owned();
    std::fs::remove_dir_all(&home).ok();
    let pick = |r: &Value| json!([r["sessionId"], r["face"]["dot"], r["isBg"], r["can"]]);
    let bg_why = copy_core::copy_text("history.row.bgHint", &[]);
    assert_eq!(
        rows.iter().map(pick).collect::<Vec<_>>(),
        vec![
            json!(["live1", "idle", false, {"resume": "switch", "accounts": true, "fork": true, "delete": "live"}]),
            json!(["ended1", "ended", false, {"resume": "yes", "accounts": true, "fork": true, "delete": "yes"}]),
            json!(["bg1", "ended", true, {"resume": "bg", "resumeWhy": bg_why, "accounts": true, "fork": false, "delete": "yes"}]),
        ],
        "命中的状态与能做什么不是这台按 pidfile 与记录判的"
    );
    let got = json!({ "lines": rows
        .iter()
        .map(|r| r.to_string().replace(&prefix, "<HOME>"))
        .collect::<Vec<_>>() });
    crate::golden::assert_golden(
        "tests/__fixtures__/history-search-row.golden.json",
        &format!("{}\n", serde_json::to_string_pretty(&got).unwrap()),
        "命中行形状变了：TS 解码器读的是同一份金样，两边一起改",
    );
}

// ───────────────────────── 常驻索引的锁只管取放 ─────────────────────────
// 守的要求：一问全文搜索在手里攥着那一棵索引时（读盘 · 逐份搜 · 交行），同时来的会话内查找与第二问全文搜索不排在它后面，
// 答案与独自问时逐字相同；它答完，那一棵回到常驻表上（下一问照旧增量）；它半路 panic，表不卡在「借出去了」。
// 卡住前一问的替身：交行的回调停在一个通道上，测试等后一问答回了才放行它（不靠时钟抖；期限只是兜底上限）。

/// 起一问全文搜索，停在它交第一行的那一刻；回（放行它的开关 · 那一问的线程）。
fn a_search_held_open(
    home: &Path,
) -> (
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<Result<usize, String>>,
) {
    let (inside, entered) = std::sync::mpsc::channel::<()>();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let home = home.to_path_buf();
    let searcher = std::thread::spawn(move || {
        let opts = opts_from_words(&[]);
        search_counting(&home, "docker", &opts, &mut |_row, _own| {
            inside.send(()).ok();
            wait.recv().ok();
            Ok(())
        })
    });
    entered
        .recv_timeout(guard_core::wall::CEILING)
        .expect("前一问没走到交行那一刻");
    (go, searcher)
}

/// 在另一条线程上跑 `ask`，前一问还停着就答回 ⇒ `Some(答案)`；它在等前一问 ⇒ 前一问不放行就永远答不回，到兜底上限给 `None`。
fn answers_in_time<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(ask()).ok());
    got.recv_timeout(guard_core::wall::CEILING).ok()
}

/// 会话内查找照帧面那一臂问（索引不收 ⇒ 现扫），回命中的 uuid。
fn find_uuids(home: &Path, target: &Path) -> Vec<String> {
    let mut uuids = Vec::new();
    let page = || FindPage { skip: 0, limit: 50 };
    let mut push = |h: &FindHit| {
        uuids.push(h.uuid.clone());
        Ok(())
    };
    let scanned = match find_indexed(home, target, "docker", false, None, page(), &mut push) {
        Some(r) => r,
        None => {
            let file = std::fs::File::open(target).expect("打开夹具");
            scan_session_find(
                crate::agents::claudecode::AGENT_KIND,
                std::io::BufReader::new(file),
                "docker",
                false,
                None,
                page(),
                &mut push,
            )
        }
    };
    scanned.expect("查找读得动");
    uuids
}

#[test]
fn lock_a_find_does_not_wait_for_a_search_in_flight() {
    let home = corpus("lock-find", &[("s1", 2000, 2)]);
    let target = home.join("projects/p-s1/s1.jsonl");
    let alone = find_uuids(&home, &target);
    assert!(!alone.is_empty(), "夹具：独自问该有命中");

    let (go, searcher) = a_search_held_open(&home);
    let (h, t) = (home.clone(), target.clone());
    let during = answers_in_time(move || find_uuids(&h, &t));
    go.send(()).ok();
    searcher.join().expect("前一问 panic").expect("前一问出错");
    std::fs::remove_dir_all(&home).ok();
    assert_eq!(
        during.as_deref(),
        Some(&alone[..]),
        "全文搜索攥着常驻索引时，会话内查找排在它后面（或答得不一样）"
    );
}

/// 前一问全文搜索借着那一棵时，后到的全文搜索等它还回再借（不拿一棵空的整份冷读）：前一问停着时后一问在等；
/// 放行后两问答案相同，后一问用的是还回的那一棵（这一份没变 ⇒ 一个字节不读）。
#[test]
fn lock_a_second_search_waits_for_the_lent_index_and_reuses_it() {
    use std::sync::atomic::Ordering;
    let home = corpus("lock-second", &[("s1", 2000, 1)]);
    let alone = run_search(&home, "docker", 50);
    assert_eq!(alone.len(), 1, "夹具：独自问该命中一个会话");

    let (go, searcher) = a_search_held_open(&home);
    let h = home.clone();
    let (answered, done) = std::sync::mpsc::channel::<()>();
    let second = std::thread::spawn(move || {
        let r = run_search(&h, "docker", 50);
        answered.send(()).ok();
        r
    });
    // 后一问要么答回了（不等的那一形），要么排上了等还回的那一格。
    let mut waited = false;
    for () in guard_core::wall::rounds() {
        if done.try_recv().is_ok() {
            break;
        }
        if LEND_WAITING.load(Ordering::SeqCst) > 0 {
            waited = true;
            break;
        }
        std::thread::yield_now();
    }
    go.send(()).ok();
    searcher.join().expect("前一问 panic").expect("前一问出错");
    let during = second.join().expect("后一问 panic");
    let root = home.join("projects").canonicalize().expect("规范化");
    let reused = RESIDENT.lock().expect("锁").get(&root).map(|i| i.last);
    assert!(
        waited,
        "前一问借着那一棵时，后一问没等就答了（拿空的整份冷读）"
    );
    assert_eq!(during, alone, "后一问答得不一样");
    assert_eq!(
        reused.map(|r| (r.full, r.reused, r.bytes)),
        Some((0, 1, 0)),
        "后一问用的不是还回的那一棵"
    );

    // 两问都答完，那一棵在常驻表上：会话内查找走索引（不退回现扫），且这一份没变 ⇒ 一个字节不读。
    let target = home.join("projects/p-s1/s1.jsonl");
    let page = FindPage { skip: 0, limit: 50 };
    let back = find_indexed(&home, &target, "docker", false, None, page, |_| Ok(()));
    let root = home.join("projects").canonicalize().expect("规范化");
    let last = RESIDENT.lock().expect("锁").get(&root).map(|i| i.last);
    std::fs::remove_dir_all(&home).ok();
    assert!(
        matches!(back, Some(Ok(_))),
        "前一问答完，常驻表上没有那一棵：{back:?}"
    );
    assert_eq!(
        last.map(|r| (r.full, r.reused, r.bytes)),
        Some((0, 1, 0)),
        "放回的不是前一问读好的那一棵"
    );
}

#[test]
fn lock_a_search_that_panics_midway_does_not_leave_the_index_lent() {
    let home = corpus("lock-panic", &[("s1", 2000, 1)]);
    let h = home.clone();
    let died = std::thread::spawn(move || {
        let opts = opts_from_words(&[]);
        search_counting(&h, "docker", &opts, &mut |_row, _own| {
            panic!("交行那一刻 panic")
        })
    })
    .join();
    assert!(died.is_err(), "夹具：那一问该 panic");
    let target = home.join("projects/p-s1/s1.jsonl");
    let page = FindPage { skip: 0, limit: 50 };
    let after = find_indexed(&home, &target, "docker", false, None, page, |_| Ok(()));
    std::fs::remove_dir_all(&home).ok();
    assert!(
        matches!(after, Some(Ok(_))),
        "半路 panic 的那一问把常驻索引留在「借出去了」：{after:?}"
    );
}

/// 「谁说的」那一格照这条会话是哪一家：Codex 会话里 agent 那一侧的命中写 Codex 那家对说话一方的叫法（适配层的
/// `speaker_name`），不是 Claude 那家的。全文搜索的 `who` 与会话内查找 `meta` 头上那一格同出一判。
/// 正控：Claude 会话里同一侧的命中写 Claude 那家的叫法。期望值写死，不拿实现那一判算。
#[test]
fn the_agent_side_of_a_hit_is_named_after_that_sessions_agent() {
    // 期望值写死（两家各自声明的说话一方短名），不拿实现那一判自己算。
    let (codex, claude) = (
        crate::agents::codex::AGENT_KIND,
        crate::agents::claudecode::AGENT_KIND,
    );
    let (codex_said, claude_said) = ("Codex", "Claude");

    let turns = include_str!("../../__fixtures__/codex-rollout.turns.jsonl");
    let path = std::path::Path::new(
        "/x/codex/sessions/2026/10/20/rollout-2026-10-20T00-00-00-0000beef-0000-4000-8000-0000000000d3.jsonl",
    );
    let mut entry = FileEntry::empty(codex, true);
    entry
        .take(None, &mut Blocks::new(turns.as_bytes(), 1 << 20))
        .expect("读得动");
    let opts = SearchOpts {
        include_tools: false,
        scope: None,
        after_ms: 0,
        limit: 300,
        titles: false,
    };
    let mut b = SnippetBudget::new(opts.limit);
    let row = hits_v(path, &entry, "two files", &opts, &mut b, 1).expect("assistant 那一句命中");
    assert_eq!(row["hits"][0]["who"], codex_said, "{row}");

    let mut found = Vec::new();
    scan_session_find(
        codex,
        std::io::Cursor::new(turns.as_bytes()),
        "two files",
        false,
        None,
        FindPage { skip: 0, limit: 50 },
        |h| {
            found.push(with_hit_text(h, &Default::default(), false));
            Ok(())
        },
    )
    .expect("扫得动");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].meta.starts_with(codex_said),
        "会话内查找头一行写 Codex 那家的叫法：{}",
        found[0].meta
    );

    let line = r#"{"type":"assistant","uuid":"a1","timestamp":"2026-01-01T00:00:01Z","message":{"role":"assistant","content":[{"type":"text","text":"two files here"}]}}"#;
    let mut c = FileEntry::empty(claude, true);
    c.take(None, &mut Blocks::new(line.as_bytes(), 1 << 20))
        .expect("读得动");
    let mut b = SnippetBudget::new(opts.limit);
    let row = hits_v(
        Path::new("/x/projects/p/s1.jsonl"),
        &c,
        "two files",
        &opts,
        &mut b,
        1,
    )
    .expect("正控命中");
    assert_eq!(row["hits"][0]["who"], claude_said);
}

/// agent 那一侧「谁说的」：有起会话面的家写它说话一方的短名；没有起会话面的家写它对人的叫法；
/// 叫法没声明 · 注册表里认不出 ⇒ 照实那一句。哪一形都不露 kind（替身家）。
#[test]
fn the_agent_side_says_a_name_never_the_kind() {
    use crate::agents::fake;
    let reg = [
        fake::family_row("fake", "CCM_FAKE_A", "fakea", true, fake::home),
        fake::unlaunched_row("stand-said", Some("替身丙")),
        fake::unlaunched_row("stand-unsaid", None),
    ];
    let unsaid = copy_core::copy_text("rsAgents.family.unsaid", &[]);
    let speaker = fake::LAUNCH.speaker_name;
    for (agent, want) in [
        ("fake", speaker),
        ("stand-said", "替身丙"),
        ("stand-unsaid", unsaid.as_str()),
        ("nope", unsaid.as_str()),
    ] {
        let got = who_of_among(&reg, agent, "assistant");
        assert_eq!(got, want, "{agent}");
        assert!(!got.contains(agent), "{agent} 露了 kind：{got}");
    }
    // 人那一侧照文案表写，不看是哪一家。
    assert_eq!(
        who_of_among(&reg, "nope", "user"),
        copy_core::copy_text("machineForm.field.user", &[])
    );
}

/// 会话内查找的命中上线不带 `kind` 也不带 `tsText`（界面只照 `meta` 摆：谁说的 · 时刻都已写进那一行）。
#[test]
fn a_find_hit_on_the_wire_carries_only_the_finished_meta() {
    let mut found = Vec::new();
    scan_session_find(
        crate::agents::claudecode::AGENT_KIND,
        std::io::Cursor::new(
            concat!(
                r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","message":{"role":"user","content":"needle"}}"#,
                "\n"
            )
            .as_bytes(),
        ),
        "needle",
        false,
        None,
        FindPage { skip: 0, limit: 50 },
        |h| {
            found.push(serde_json::to_value(with_hit_text(h, &Default::default(), false)).unwrap());
            Ok(())
        },
    )
    .expect("扫得动");
    assert_eq!(found.len(), 1);
    assert!(found[0].get("kind").is_none(), "{}", found[0]);
    assert!(found[0].get("tsText").is_none(), "{}", found[0]);
    assert!(found[0]["meta"].as_str().is_some_and(|m| !m.is_empty()));
}
