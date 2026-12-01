//! history 几张列表的条数上限 · 续页 · 总数（`ListPage`）：切窗那一处，与 `history-facts` 的三张。
//! 夹具只造结构（改了哪几份文件的占位路径），不采真会话正文。

use super::*;
use cmd_wire::sessions::history::search::ListPage;
use serde_json::{json, Value};
use std::path::PathBuf;

/// 照 `next` 一页页切到末尾，拼起来；每一页的 `ListPage` 也交回。
fn pages_of(all: &[u32], limit: u64) -> (Vec<u32>, Vec<ListPage>) {
    let (mut got, mut seen, mut after) = (Vec::new(), Vec::new(), None);
    loop {
        let mut v = all.to_vec();
        let p = ListPage::window(&mut v, after, Some(limit), true);
        got.extend(v);
        seen.push(p);
        match p.next {
            Some(n) => after = Some(n),
            None => return (got, seen),
        }
    }
}

#[test]
fn a_window_takes_limit_items_and_next_points_at_the_one_after() {
    let all: Vec<u32> = (0..7).collect();
    let mut v = all.clone();
    let p = ListPage::window(&mut v, None, Some(3), true);
    assert_eq!(v, [0, 1, 2]);
    assert_eq!(
        p,
        ListPage {
            total: 7,
            exact: true,
            next: Some(3)
        }
    );
    let (joined, seen) = pages_of(&all, 3);
    assert_eq!(joined, all, "照 next 接着切，拼起来该等于整张");
    assert_eq!(
        seen.iter().map(|p| p.next).collect::<Vec<_>>(),
        [Some(3), Some(6), None]
    );
}

#[test]
fn after_past_the_end_is_an_empty_page_and_after_alone_runs_to_the_end() {
    let all: Vec<u32> = (0..7).collect();
    let mut v = all.clone();
    let p = ListPage::window(&mut v, Some(10), Some(3), false);
    assert!(v.is_empty());
    assert_eq!(
        p,
        ListPage {
            total: 7,
            exact: false,
            next: None
        },
        "过了末尾 ⇒ 空页、next 为 null；exact 照交进来的"
    );
    let mut v = all.clone();
    let p = ListPage::window(&mut v, Some(4), None, true);
    assert_eq!(v, [4, 5, 6]);
    assert_eq!(p.next, None);
}

/// 一份记录：先一句带目录的 user，再依次改 `n` 份文件（每份一次 Edit）。
fn record(tag: &str, n: usize) -> (PathBuf, String) {
    let home = test_home::scratch(tag);
    let dir = home.join("projects").join("-w-p");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("0b1c2d3e-aaaa-4bbb-8ccc-0000000000a1.jsonl");
    let mut out = String::new();
    out.push_str(
        &json!({"type":"user","uuid":"u-0","timestamp":"2026-10-01T00:00:00Z","cwd":"/w/p","message":{"role":"user","content":"q"}})
            .to_string(),
    );
    out.push('\n');
    for i in 0..n {
        out.push_str(
            &json!({"type":"assistant","uuid":format!("a-{i}"),"timestamp":"2026-10-01T00:00:01Z",
                "message":{"role":"assistant","content":[{"type":"tool_use","id":format!("e-{i}"),"name":"Edit","input":{"file_path":format!("/w/p/f{i}.ts")}}]}})
            .to_string(),
        );
        out.push('\n');
    }
    std::fs::write(&p, out).unwrap();
    (home, p.to_string_lossy().into_owned())
}

fn ask(home: &Path, req: Value) -> Result<Value, HistoryFactsErr> {
    let req: HistoryFactsReq = serde_json::from_value(req).expect("入参解得开");
    facts_in(
        home,
        None,
        req,
        &crate::observe::recognize::facts::ContextLimits::default(),
        &crate::common::time::Tz::default(),
        None,
    )
    .map(|r| serde_json::to_value(r).unwrap())
}

fn files(v: &Value) -> Vec<String> {
    serde_json::from_value(v["touchedFiles"].clone()).unwrap()
}

#[test]
fn facts_with_a_limit_cut_each_list_and_say_how_to_go_on() {
    let (home, path) = record("list-page-facts", 5);
    let whole: Vec<String> = (0..5).map(|i| format!("/w/p/f{i}.ts")).collect();
    let v = ask(&home, json!({"path": path, "limit": 2})).expect("事实");
    assert_eq!(files(&v), whole[..2]);
    assert_eq!(
        v["pages"]["touchedFiles"],
        json!({"total": 5, "exact": true, "next": 2})
    );
    assert_eq!(
        v["pages"]["children"],
        json!({"total": 0, "exact": true, "next": null})
    );
    assert_eq!(
        v["pages"]["notices"],
        json!({"total": 0, "exact": true, "next": null})
    );
    assert_eq!(
        v["touchedText"],
        json!(copy_core::copy_text(
            "gridMonitor.renderPeek.filesHead",
            &[("recentFilesCount", "5")]
        )),
        "写好的那一句照整张算"
    );
    // 照 next 接着问到末尾，拼起来等于整张。
    let mut joined = files(&v);
    let mut next = v["pages"]["touchedFiles"]["next"].clone();
    while !next.is_null() {
        let v = ask(
            &home,
            json!({"path": path, "limit": 2, "after": {"touchedFiles": next}}),
        )
        .expect("下一页");
        joined.extend(files(&v));
        next = v["pages"]["touchedFiles"]["next"].clone();
    }
    assert_eq!(joined, whole);
    // `after` 里缺的那张从 0 起：只给 children 的游标，touchedFiles 照样从头切。
    let v = ask(
        &home,
        json!({"path": path, "limit": 2, "after": {"children": 1}}),
    )
    .expect("只给 children 的游标");
    assert_eq!(files(&v), whole[..2], "缺的那张从 0 起");
    // 只给 after 不给 limit ⇒ 也带 pages，从 after 到末尾。
    let v = ask(&home, json!({"path": path, "after": {"touchedFiles": 3}})).expect("只给 after");
    assert_eq!(files(&v), whole[3..]);
    assert_eq!(v["pages"]["touchedFiles"]["next"], json!(null));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn facts_without_limit_or_after_have_no_pages_and_whole_lists() {
    let (home, path) = record("list-page-whole", 5);
    let v = ask(&home, json!({"path": path})).expect("事实");
    assert!(v.get("pages").is_none(), "不分页 ⇒ 没有 pages 一键：{v}");
    assert_eq!(files(&v).len(), 5);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_zero_limit_is_bad_args_and_the_sid_form_takes_paging_too() {
    let (home, path) = record("list-page-zero", 1);
    match ask(&home, json!({"path": path, "limit": 0})) {
        Err(HistoryFactsErr::BadArgs(_)) => {}
        other => panic!("limit 0 该是 bad_args：{other:?}"),
    }
    let req: HistoryFactsReq = serde_json::from_value(
        json!({"sid": "0b1c2d3e-aaaa-4bbb-8ccc-0000000000a1", "limit": 2, "after": {"children": 1}}),
    )
    .expect("sid 那一形也收分页格");
    assert!(matches!(req, HistoryFactsReq::Sid(_)));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn touched_files_at_the_kept_bound_are_not_an_exact_total() {
    let keep = crate::observe::recognize::facts::TOUCHED_FILES_KEEP;
    let (home, path) = record("list-page-bound", keep);
    let v = ask(&home, json!({"path": path, "limit": 1})).expect("事实");
    assert_eq!(
        v["pages"]["touchedFiles"],
        json!({"total": keep, "exact": false, "next": 1}),
        "满了上界 ⇒ total 只是下界"
    );
    let _ = std::fs::remove_dir_all(&home);
    let (home, path) = record("list-page-under", keep - 1);
    let v = ask(&home, json!({"path": path, "limit": 1})).expect("事实");
    assert_eq!(v["pages"]["touchedFiles"]["exact"], json!(true));
    let _ = std::fs::remove_dir_all(&home);
}
