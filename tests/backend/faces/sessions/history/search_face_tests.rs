//! 全文搜索那两条 typed 帧命令的判据。夹具只造结构（目录名 · 一两行占位 JSON），不采真会话正文。

use super::*;
use cmd_wire::Machine;

/// 没有注解 · 不隐藏的那台说法。
fn plain(
    row: &cmd_wire::sessions::history::search::SessionHits,
    _own: crate::history::session_hidden::Own,
) -> Marks {
    Marks {
        label: row.title.clone(),
        starred: false,
        hidden: None,
        archive: None,
    }
}

/// 全文搜索的应答把「读不动几份」与「内容搜索不覆盖的那几家」一起交回（此前只进日志，界面只能说「共 N 条」像是全的）；
/// `titles: true` 只比标题与第一句：只在标题里出现的词也搜得到那一个会话。
#[test]
fn the_search_answer_says_what_it_could_not_search_and_titles_mode_finds_title_only_words() {
    let home = std::env::temp_dir().join(format!("b8-search-face-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-x");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000aa.jsonl"),
        concat!(
            r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/x","message":{"role":"user","content":"占位正文"}}"#,
            "\n",
            r#"{"type":"ai-title","aiTitle":"订单重试"}"#,
            "\n"
        ),
    )
    .unwrap();
    let ask = |titles: bool| {
        let req = HistorySearchReq {
            query: "订单".to_string(),
            include_tools: None,
            scope: None,
            within_days: None,
            limit: None,
            titles: Some(titles),
            session_limit: None,
            after: None,
        };
        search_at(
            &home,
            req,
            crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
            0,
            &Default::default(),
            &plain,
        )
        .expect("搜索")
    };
    let v = ask(false);
    assert_eq!(v.unreadable, 0, "读不动几份没交回");
    assert!(
        v.sessions.is_empty(),
        "只在标题里的词被当成了内容命中：{:?}",
        v.sessions
    );
    let v = ask(true);
    assert_eq!(v.sessions.len(), 1, "按标题搜没搜到那一个会话");
    assert_eq!(
        (
            v.sessions[0].row.title.as_str(),
            v.sessions[0].row.hits.len(),
            v.sessions[0].row.more_hits
        ),
        ("订单重试", 0, 0)
    );
    std::fs::remove_dir_all(&home).ok();
}

/// 每行带 `atText`（行尾那一格）与 `spanText`（打开它时内容头那一段）：按 `updatedAt`、按问的那一方的时区由这台写好（合几台时原样带过去）。
#[test]
fn each_row_carries_its_row_and_span_texts_written_here() {
    let home = std::env::temp_dir().join(format!("b8-search-texts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-t");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("0000aaaa-0000-4000-8000-0000000000c1.jsonl");
    std::fs::write(
        &f,
        r#"{"type":"user","uuid":"u1","timestamp":"2026-10-07T09:05:00Z","cwd":"/w/t","message":{"role":"user","content":"占位词"}}"#,
    )
    .unwrap();
    let day = crate::common::time::days_from_civil(2026, 10, 7) * 86_400;
    let at =
        std::time::UNIX_EPOCH + std::time::Duration::from_secs((day + 9 * 3_600 + 5 * 60) as u64);
    std::fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(at)
        .unwrap();
    let req = HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let now = (day + 15 * 3_600) * 1_000;
    let v = search_at(
        &home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        now,
        &Default::default(),
        &plain,
    )
    .expect("搜索");
    std::fs::remove_dir_all(&home).ok();
    let s = &v.sessions[0];
    assert_eq!(
        (s.at_text.as_str(), s.span_text.as_str()),
        ("09:05", "09:05–09:05")
    );
}

/// ★ 每行带那台此刻对这条会话的说法：显示的名字 · 星标 · 隐藏那一格（同历史清单那一行；界面不再拿清单去对）。
#[test]
fn each_row_carries_this_machines_label_star_and_hidden() {
    let home = std::env::temp_dir().join(format!("b8-search-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-m");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000d1.jsonl"),
        r#"{"type":"user","uuid":"u1","timestamp":"2026-10-07T09:05:00Z","cwd":"/w/m","message":{"role":"user","content":"占位词"}}"#,
    )
    .unwrap();
    let req = HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let mark = |row: &cmd_wire::sessions::history::search::SessionHits,
                _own: crate::history::session_hidden::Own| Marks {
        label: format!("改过的-{}", &row.session_id[..4]),
        starred: true,
        hidden: Some(cmd_wire::sessions::session::Hidden {
            by: cmd_wire::sessions::session::HiddenBy::Own,
            said: "占位理由".into(),
        }),
        archive: None,
    };
    let v = search_at(
        &home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        0,
        &Default::default(),
        &mark,
    )
    .expect("搜索");
    std::fs::remove_dir_all(&home).ok();
    let s = &v.sessions[0];
    assert_eq!(
        (
            s.label.as_str(),
            s.starred,
            s.hidden.as_ref().map(|h| h.said.as_str())
        ),
        ("改过的-0000", true, Some("占位理由"))
    );
}

/// ★ 已结束的一次性会话（`claude -p`：记录行带 `entrypoint: sdk-cli`，没有进程状态文件）：扫描器把记录说的随行交给这台那一格，
/// 搜索那一行判它隐藏 `by: once`（同历史清单那一行）；记录里没说的那一条不隐藏。
#[test]
fn an_ended_one_off_session_reads_hidden_in_search_from_its_record() {
    let home = std::env::temp_dir().join(format!("b8-search-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-m");
    std::fs::create_dir_all(&dir).unwrap();
    let line = |entry: &str| {
        format!(
            r#"{{"type":"user","uuid":"u1","timestamp":"2026-10-07T09:05:00Z","entrypoint":"{entry}","cwd":"/w/m","message":{{"role":"user","content":"占位词"}}}}"#
        )
    };
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000f1.jsonl"),
        line("sdk-cli"),
    )
    .unwrap();
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000f2.jsonl"),
        line("cli"),
    )
    .unwrap();
    let req = HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let here = crate::history::session_hidden::Here::default();
    let notes = crate::history::history_annotations::Table::new();
    let mark = |row: &cmd_wire::sessions::history::search::SessionHits,
                own: crate::history::session_hidden::Own| {
        marks_among(crate::agents::REGISTRY, &here, &notes, row, own)
    };
    let v = search_at(
        &home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        0,
        &Default::default(),
        &mark,
    )
    .expect("搜索");
    std::fs::remove_dir_all(&home).ok();
    let by = |sid: &str| {
        v.sessions
            .iter()
            .find(|s| s.row.session_id == sid)
            .map(|s| s.hidden.as_ref().map(|h| h.by))
    };
    assert_eq!(
        by("0000aaaa-0000-4000-8000-0000000000f1"),
        Some(Some(cmd_wire::sessions::session::HiddenBy::Once))
    );
    assert_eq!(by("0000aaaa-0000-4000-8000-0000000000f2"), Some(None));
}

/// 替身家（记录树那一形，声明了归档面）的家：归档面只看文件名上的记号，不用在盘上。
fn archive_fam_home() -> Option<std::path::PathBuf> {
    Some(std::env::temp_dir().join(format!("b8-search-archive-{}", std::process::id())))
}

/// 一条命中的会话行，记录文件是 `path`（别的格是占位）。
fn hits_at(path: &std::path::Path) -> cmd_wire::sessions::history::search::SessionHits {
    use crate::wire::SessionFaceExt;
    let unclear = crate::wire::WireLife::Unclear;
    serde_json::from_value(serde_json::json!({
        "agent": "claude", "sessionId": "5a6b7c8d-0000-4000-8000-0000000000b1",
        "projectPath": "/w/p", "projectName": "p", "jsonlPath": path.to_string_lossy(),
        "title": "标题", "updatedAt": 0, "hits": [], "moreHits": 0, "hitsTruncated": false,
        "isBg": false,
        "can": crate::history::listing::can_of(None, &unclear, false),
        "face": crate::wire::SessionFace::of(crate::wire::Life::Unclear),
    }))
    .expect("占位命中行")
}

/// ★ 命中那一行带归档那一格，与历史清单的行同一份归档面：已归档 ⇒「取消归档」，没归档 ⇒「归档」，那一家不归档 ⇒ 不出。
#[test]
fn each_hit_carries_the_archive_item_of_its_family() {
    use cmd_wire::sessions::history::listing::RowArchive;
    use copy_core::copy_text;
    let reg = [crate::agents::fake::full_row(archive_fam_home)];
    let mut bare = crate::agents::fake::full_row(archive_fam_home);
    if let Some(r) = bare.records.as_mut() {
        r.archive = None;
    }
    let dir = crate::agents::fake::records_root(&archive_fam_home().unwrap()).join("-p");
    let plain = dir.join(crate::agents::fake::session_file_name(
        "5a6b7c8d-0000-4000-8000-0000000000b1",
    ));
    let shelved = dir.join("sess-5a6b7c8d-0000-4000-8000-0000000000b1.shelved.ndjson");
    let here = crate::history::session_hidden::Here::default();
    let notes = crate::history::history_annotations::Table::new();
    let of = |reg: &[crate::agents::Adapter], p: &std::path::Path| {
        marks_among(reg, &here, &notes, &hits_at(p), Default::default()).archive
    };
    assert_eq!(
        of(&reg, &shelved),
        Some(RowArchive {
            archived: true,
            label: copy_text("history.menu.unarchive", &[]).into(),
            failed: copy_text("history.unarchive.failed", &[("label", "标题")]).into(),
        })
    );
    assert_eq!(
        of(&reg, &plain).map(|a| (a.archived, a.label.0)),
        Some((false, copy_text("history.menu.archive", &[])))
    );
    assert_eq!(of(&[bare], &shelved), None);
}

/// ★ 那台的说法里的归档那一格原样落到回包的那一行上。
#[test]
fn the_row_carries_the_archive_item_from_this_machines_marks() {
    let home = std::env::temp_dir().join(format!("b8-search-arch-row-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-m");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000e1.jsonl"),
        r#"{"type":"user","uuid":"u1","timestamp":"2026-10-07T09:05:00Z","cwd":"/w/m","message":{"role":"user","content":"占位词"}}"#,
    )
    .unwrap();
    let item = cmd_wire::sessions::history::listing::RowArchive {
        archived: true,
        label: "占位一".into(),
        failed: "占位二".into(),
    };
    let mark = |row: &cmd_wire::sessions::history::search::SessionHits,
                own: crate::history::session_hidden::Own| Marks {
        archive: Some(item.clone()),
        ..plain(row, own)
    };
    let req = HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let v = search_at(
        &home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        0,
        &Default::default(),
        &mark,
    )
    .expect("搜索");
    std::fs::remove_dir_all(&home).ok();
    assert_eq!(v.sessions[0].archive, Some(item));
}

// ───────── 几台合一份：本机后端自己问到各台、并好再答 ─────────

use crate::dial::remote_ask::test_peers::{until, Peers};
use serde_json::{json, Value};
use std::future::Future;

/// 一台的回包（真形：那台扫出来的行照金样，整数格都在），行改成给的会话 id 与时刻。
fn reply_text(rows: &[(&str, i64)]) -> String {
    let golden: Value = serde_json::from_str(include_str!(
        "../../../../__fixtures__/history-search-row.golden.json"
    ))
    .unwrap();
    let base: Value = serde_json::from_str(golden["lines"][0].as_str().unwrap()).unwrap();
    let sessions: Vec<Value> = rows
        .iter()
        .map(|(sid, at)| {
            let mut r = base.clone();
            r["sessionId"] = json!(sid);
            r["updatedAt"] = json!(at);
            r["atText"] = json!("09:05");
            r["spanText"] = json!("09:05–09:05");
            r["label"] = json!(format!("名-{sid}"));
            r["starred"] = json!(true);
            r["hidden"] = json!({"by": "self", "said": "占位隐藏句"});
            r
        })
        .collect();
    json!({"sessions": sessions, "unreadable": 1, "skipped": ["Codex"]}).to_string()
}

fn names(machines: &[&str]) -> Vec<Machine> {
    machines.iter().map(|m| Machine::named(*m)).collect()
}

fn search_req() -> HistorySearchMergeReq {
    HistorySearchMergeReq {
        search: HistorySearchReq {
            query: "docker".into(),
            include_tools: None,
            scope: None,
            within_days: None,
            limit: Some(20),
            titles: None,
            session_limit: None,
            after: None,
        },
    }
}

fn here(
    rows: &[(&str, i64)],
) -> impl Future<Output = Result<HistorySearchReply, HistorySearchErr>> + Send {
    let r: HistorySearchReply = serde_json::from_str(&reply_text(rows)).unwrap();
    std::future::ready(Ok(r))
}

/// ★ 本机后端自己问到各台（别的台经 `--resident-call` 问它的常驻 `history-search`，入参照发起方给的那一份、期限是发起方的），
/// 并好再答：几台的行按 `updatedAt` 倒序、远端的带那台的名字；那台常驻不在 ⇒ 那台照实进 `down`（说那台的名字）、别台照常；
/// 够不着（可达表里没有）同样进 `down`。整数格原样过。
#[tokio::test]
async fn the_local_backend_asks_each_machine_itself_and_merges() {
    let peers = Peers::new(&[("devbox", reply_text(&[("rem-new", 300), ("rem-old", 50)]))]);
    let t = Peers::table(&["devbox", "pi"]);
    let got = merge_with(
        &names(&[cmd_wire::LOCAL, "devbox", "pi", "gone"]),
        search_req(),
        here(&[("loc", 100)]),
        &Default::default(),
        until(9_000),
        &t,
        &peers,
    )
    .await
    .expect("合得出");
    let order: Vec<(&str, String)> = got
        .sessions
        .iter()
        .map(|r| (r.row.row.session_id.as_str(), r.origin.to_string()))
        .collect();
    let (devbox, here) = ("devbox".to_string(), cmd_wire::LOCAL.to_string());
    assert_eq!(
        order,
        [
            ("rem-new", devbox.clone()),
            ("loc", here),
            ("rem-old", devbox)
        ]
    );
    assert_eq!(
        got.notes,
        [
            copy_core::copy_text("history.search.unreadable", &[("n", "2")]),
            copy_core::copy_text("history.search.skipped", &[("agent", "Codex")]),
        ],
        "读不动的份数相加 · 不覆盖的那一家去重，写成头底下那几句"
    );
    let down: Vec<String> = got.down.iter().map(|d| d.origin.to_string()).collect();
    assert_eq!(down, ["pi", "gone"], "没答上的那几台照实列出");
    assert!(
        got.down[0].said.contains("pi"),
        "常驻不在那一句说那台的名字：{}",
        got.down[0].said
    );
    let asked = peers.asked();
    assert_eq!(asked.len(), 2, "devbox · pi 各问一次，够不着的那台不拨");
    for (command, line) in asked.iter() {
        assert!(
            command.contains("--resident-call"),
            "问的不是那台的常驻：{command}"
        );
        let ms = Peers::within_ms(command);
        assert!(ms > 0 && ms <= 9_000, "交给那台的期限不是发起方的：{ms}");
        assert_eq!(line["cmd"], "history-search");
        assert_eq!(line["args"]["query"], "docker");
        assert_eq!(line["args"]["limit"], 20);
    }
    let out = serde_json::to_value(&got).unwrap();
    assert!(
        out["sessions"][0]["updatedAt"].is_i64() && out["sessions"][0]["face"]["order"].is_u64(),
        "{out}"
    );
    // 合完逐行补那两格（照哪台答的）：这台的行目录打得开、正文不点名；那一台的不出「打开目录」、正文点名那台。
    let row = |sid: &str| {
        got.sessions
            .iter()
            .find(|r| r.row.row.session_id == sid)
            .unwrap()
    };
    assert!(row("loc").reveal);
    assert!(!row("rem-new").reveal, "那一台的目录不在这台");
    assert_eq!(
        row("loc").delete_ask,
        face_core::history_asks::delete_ask(&Machine::local(), row("loc").row.row.can.delete)
    );
    assert_eq!(
        row("rem-new").delete_ask.0,
        copy_core::copy_text("history.delete.bodyRemote", &[("machine", "devbox")])
    );
}

/// 问到别的台却没带期限 ⇒ `bad_args`（等多久只归发起方）；只问本机不要期限。本机那一台没答上 ⇒ 整次照它的码失败。
#[tokio::test]
async fn asking_other_machines_needs_the_askers_deadline_and_the_local_one_must_answer() {
    let peers = Peers::new(&[]);
    let t = Peers::table(&["devbox"]);
    let no = merge_with(
        &names(&[cmd_wire::LOCAL, "devbox"]),
        search_req(),
        here(&[]),
        &Default::default(),
        None,
        &t,
        &peers,
    )
    .await;
    assert!(
        matches!(no, Err(HistorySearchMergeErr::BadArgs(_))),
        "{no:?}"
    );
    assert!(peers.asked().is_empty());
    let only_here = merge_with(
        &names(&[cmd_wire::LOCAL]),
        search_req(),
        here(&[("loc", 1)]),
        &Default::default(),
        None,
        &t,
        &peers,
    )
    .await;
    assert_eq!(only_here.expect("只问本机").sessions.len(), 1);
    let broke = merge_with(
        &names(&[cmd_wire::LOCAL]),
        search_req(),
        std::future::ready(Err(HistorySearchErr::Failed("读不了".into()))),
        &Default::default(),
        None,
        &t,
        &peers,
    )
    .await;
    assert!(
        matches!(broke, Err(HistorySearchMergeErr::Failed(_))),
        "{broke:?}"
    );
}

/// 回包过了上限 ⇒ `too_large`，不交截断的清单；正控：同一份夹具、生产那个上限下照常答。上限是 `search_at` 的入参，生产只传 `LINES_CAP_BYTES`。
#[test]
fn an_oversized_search_answer_is_refused_not_truncated() {
    let home = std::env::temp_dir().join(format!("b8-search-cap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-y");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..4 {
        std::fs::write(
            dir.join(format!("0000aaaa-0000-4000-8000-00000000000{i}.jsonl")),
            r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/y","message":{"role":"user","content":"占位词"}}"#,
        )
        .unwrap();
    }
    let req = || HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let small = search_at(&home, req(), 1024, 0, &Default::default(), &plain);
    let full = search_at(
        &home,
        req(),
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        0,
        &Default::default(),
        &plain,
    );
    std::fs::remove_dir_all(&home).ok();
    assert!(
        matches!(small, Err(HistorySearchErr::TooLarge(_))),
        "超了上限还交了回包：{small:?}"
    );
    assert_eq!(full.expect("生产上限下该照常答").sessions.len(), 4);
}

/// ★ 每条命中带它那一行在记录文件里的起点（`history-read` 从它读起就是那一条，不必从头读；分叉来的会话那几行同样）。
#[test]
fn hits_carry_their_offset_in_the_record() {
    let home = std::env::temp_dir().join(format!("b8-search-fork-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-x");
    std::fs::create_dir_all(&dir).unwrap();
    const P: &str = "0000aaaa-0000-4000-8000-0000000000b1";
    const C: &str = "0000aaaa-0000-4000-8000-0000000000b2";
    const O: &str = "0000aaaa-0000-4000-8000-0000000000b3";
    let line = |uuid: &str, fork: Option<&str>, said: &str| {
        let fork = fork.map_or(String::new(), |f| {
            format!(r#","forkedFrom":{{"sessionId":"{f}","messageUuid":"m"}}"#)
        });
        format!(
            r#"{{"type":"user","uuid":"{uuid}","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/x"{fork},"message":{{"role":"user","content":"{said}"}}}}"#
        ) + "\n"
    };
    std::fs::write(
        dir.join(format!("{P}.jsonl")),
        line("p1", None, "甲") + r#"{"type":"ai-title","aiTitle":"父标题"}"# + "\n",
    )
    .unwrap();
    let first = line("c1", Some(P), "乙");
    std::fs::write(
        dir.join(format!("{C}.jsonl")),
        first.clone() + "\r\n" + line("c2", Some(P), "命中词").as_str(),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{O}.jsonl")),
        line("o1", Some("0000aaaa-0000-4000-8000-0000000000ff"), "命中词"),
    )
    .unwrap();
    let req = HistorySearchReq {
        query: "命中词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit: None,
        after: None,
    };
    let v = search_at(
        &home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
        0,
        &Default::default(),
        &plain,
    )
    .expect("搜索");
    let by = |sid: &str| {
        v.sessions
            .iter()
            .find(|s| s.row.session_id == sid)
            .map(|s| &s.row)
            .unwrap_or_else(|| panic!("{sid} 没命中"))
    };
    let c = by(C);
    assert!(by(O).hits.first().is_some(), "父会话不在的那一份照样命中");
    let off = c.hits[0].offset;
    assert_eq!(off, (first.len() + 2) as u64);
    let bytes = std::fs::read(dir.join(format!("{C}.jsonl"))).unwrap();
    assert!(
        bytes[off as usize..].starts_with(br#"{"type":"user","uuid":"c2""#),
        "从 offset 读起不是那一条"
    );
    let wire = serde_json::to_value(c).unwrap();
    assert!(wire.get("parent").is_none(), "父会话 id 上了线");
    std::fs::remove_dir_all(&home).ok();
}

/// ★ 时间窗交天数：这台照自己的钟（`now_ms`）换成起点；记录在窗外 ⇒ 不中，在窗里 ⇒ 中；不交 ⇒ 不限。
#[test]
fn within_days_is_turned_into_a_start_by_this_machines_clock() {
    let home = std::env::temp_dir().join(format!("b8-search-within-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("0000aaaa-0000-4000-8000-0000000000e1.jsonl"),
        r#"{"type":"user","uuid":"u1","timestamp":"2026-10-07T09:05:00Z","cwd":"/w/d","message":{"role":"user","content":"占位词"}}"#,
    )
    .unwrap();
    let at =
        (crate::common::time::days_from_civil(2026, 10, 7) * 86_400 + 9 * 3_600 + 5 * 60) * 1_000;
    // 此刻 ＝ 那条记录之后两天。
    let now = at + 2 * 86_400_000;
    let hits = |within_days: Option<u64>| {
        let req = HistorySearchReq {
            query: "占位词".to_string(),
            include_tools: None,
            scope: None,
            within_days,
            limit: None,
            titles: None,
            session_limit: None,
            after: None,
        };
        search_at(
            &home,
            req,
            crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
            now,
            &Default::default(),
            &plain,
        )
        .expect("搜索")
        .sessions
        .len()
    };
    assert_eq!(hits(Some(1)), 0, "一天之内：两天前那条不中");
    assert_eq!(hits(Some(3)), 1, "三天之内：中");
    assert_eq!(hits(None), 1, "不交 ⇒ 不限");
    std::fs::remove_dir_all(&home).ok();
}

// ───────── 一台的搜索分页：`session_limit` · `after` · `page` ─────────

/// `n` 个都命中的会话，改动时刻各不同（越往后越新）；交回家目录。
fn many(tag: &str, n: u64) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("b8-search-page-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join("projects").join("-w-pg");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..n {
        let f = dir.join(format!("0000aaaa-0000-4000-8000-0000000001{i:02}.jsonl"));
        std::fs::write(
            &f,
            r#"{"type":"user","uuid":"u1","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/pg","message":{"role":"user","content":"占位词"}}"#,
        )
        .unwrap();
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + i * 60);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
    home
}

fn paged(session_limit: Option<u64>, after: Option<u64>) -> HistorySearchReq {
    HistorySearchReq {
        query: "占位词".to_string(),
        include_tools: None,
        scope: None,
        within_days: None,
        limit: None,
        titles: None,
        session_limit,
        after,
    }
}

fn search_cap(
    home: &std::path::Path,
    req: HistorySearchReq,
    cap: usize,
) -> Result<HistorySearchReply, HistorySearchErr> {
    search_at(home, req, cap, 0, &Default::default(), &plain)
}

fn search_page(home: &std::path::Path, req: HistorySearchReq) -> HistorySearchReply {
    search_cap(
        home,
        req,
        crate::faces::sessions::record::read_face::LINES_CAP_BYTES.as_len(),
    )
    .expect("搜索")
}

fn sids(r: &HistorySearchReply) -> Vec<String> {
    r.sessions
        .iter()
        .map(|s| s.row.session_id.clone())
        .collect()
}

#[test]
fn a_session_limit_cuts_the_rows_and_next_goes_on_to_the_whole() {
    let home = many("cut", 5);
    let whole = search_page(&home, paged(None, None));
    assert_eq!(whole.sessions.len(), 5);
    assert!(
        serde_json::to_value(&whole).unwrap().get("page").is_none(),
        "不分页 ⇒ 没有 page 一键"
    );
    let first = search_page(&home, paged(Some(2), None));
    assert_eq!(first.sessions.len(), 2);
    assert_eq!(
        serde_json::to_value(first.page).unwrap(),
        serde_json::json!({"total": 5, "exact": true, "next": 2})
    );
    let mut joined = sids(&first);
    let mut next = first.page.and_then(|p| p.next);
    while let Some(n) = next {
        let r = search_page(&home, paged(Some(2), Some(n)));
        joined.extend(sids(&r));
        next = r.page.and_then(|p| p.next);
    }
    assert_eq!(
        joined,
        sids(&whole),
        "照 next 续到末尾，拼起来等于整份、先后不变"
    );
    let past = search_page(&home, paged(Some(2), Some(9)));
    assert!(past.sessions.is_empty());
    assert_eq!(past.page.map(|p| (p.total, p.next)), Some((5, None)));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn a_zero_session_limit_is_bad_args() {
    let home = many("zero", 1);
    assert!(matches!(
        search_cap(&home, paged(Some(0), None), 1 << 20),
        Err(HistorySearchErr::BadArgs(_))
    ));
    std::fs::remove_dir_all(&home).ok();
}

/// 整份过回包上限 ⇒ 照旧拒；给上限、一页装得下 ⇒ 答得出，`page` 说整份有几行。
#[test]
fn an_oversized_whole_answers_once_a_page_fits() {
    let home = many("fit", 6);
    let whole = search_page(&home, paged(None, None));
    let one_row = serde_json::to_vec(&whole.sessions[0]).unwrap().len() + 1;
    let cap = one_row * 2;
    assert!(matches!(
        search_cap(&home, paged(None, None), cap),
        Err(HistorySearchErr::TooLarge(_))
    ));
    let r = search_cap(&home, paged(Some(1), None), cap).expect("一页装得下");
    assert_eq!(r.sessions.len(), 1);
    assert_eq!(r.page.map(|p| p.total), Some(6));
    std::fs::remove_dir_all(&home).ok();
}

/// 几台合一份不分页：`search` 带 `session_limit` 或 `after` ⇒ `bad_args`，不问任何一台。
#[tokio::test]
async fn the_merge_refuses_paging_fields() {
    for (limit, after) in [(Some(2), None), (None, Some(1))] {
        let peers = Peers::new(&[("devbox", reply_text(&[("rem", 300)]))]);
        let t = Peers::table(&["devbox"]);
        let got = merge_with(
            &names(&[cmd_wire::LOCAL, "devbox"]),
            HistorySearchMergeReq {
                search: paged(limit, after),
            },
            here(&[("loc", 100)]),
            &Default::default(),
            until(9_000),
            &t,
            &peers,
        )
        .await;
        assert!(
            matches!(got, Err(HistorySearchMergeErr::BadArgs(_))),
            "{got:?}"
        );
        assert!(peers.asked().is_empty(), "带分页格 ⇒ 一台都不问");
    }
}
