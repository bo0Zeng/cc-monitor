//! 扩展点 `record_cells`：读记录那几条（`history-read` · `history-tail` · `history-page` · `history-lines` · `history-run`）出成品前，
//! 每条带记录的行都问一遍装上的那一个、照它附格；它回空 ⇒ 行上不出 `cells` 这一格。夹具只造结构，正文是占位字。

use super::fill_runs;
use crate::faces::sessions::history::history_face::{
    lines_with, page_with, read_with, tail_with, HistoryPageReq,
};
use crate::wire::spec::CellAsk;
use cmd_wire::sessions::record::cells::RecordCell;
use cmd_wire::sessions::record::{HistoryLinesReq, HistoryReadReq};
use cmd_wire::translate::{CellState, TranslateAt, TranslateCell};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let d = test_home::scratch(tag);
    std::fs::create_dir_all(d.join("projects").join("-p")).unwrap();
    d
}

fn write(home: &Path, sid: &str, lines: &[String]) -> String {
    let p = home
        .join("projects")
        .join("-p")
        .join(format!("{sid}.jsonl"));
    std::fs::write(&p, lines.join("\n") + "\n").unwrap();
    p.to_string_lossy().into_owned()
}

fn user(sid: &str, k: usize) -> String {
    json!({"type":"user","sessionId":sid,"uuid":format!("u-{k}"),"timestamp":"2026-10-12T00:00:00.000Z","cwd":"/w","message":{"role":"user","content":format!("p{k}")}})
        .to_string()
}

/// 替身插件：照记录的 id 给一格（带上问的那条会话，判它交对了）。
fn tag(ask: &CellAsk<'_>) -> Vec<RecordCell> {
    let id = ask.record.get("id").and_then(Value::as_str).unwrap_or("");
    vec![RecordCell::Translate(vec![TranslateCell {
        id: format!("{}@{id}", ask.sid),
        at: TranslateAt::Prose { b: 0, s: 0 },
        state: CellState::Same,
    }])]
}

fn none(_: &CellAsk<'_>) -> Vec<RecordCell> {
    Vec::new()
}

/// 一行上那一格的 id（`<sid>@<记录 id>`）；没有 ⇒ `None`。
fn tag_of(row: &Value) -> Option<String> {
    row.get("cells")?
        .get(0)?
        .get("cells")?
        .get(0)?
        .get("id")?
        .as_str()
        .map(str::to_string)
}

fn fixture(tag_: &str) -> (PathBuf, String, &'static str) {
    let home = scratch(tag_);
    let sid = "s-cells";
    let path = write(&home, sid, &[user(sid, 1), user(sid, 2), user(sid, 3)]);
    (home, path, sid)
}

#[test]
fn history_read_and_tail_rows_carry_the_installed_cells() {
    let (home, path, sid) = fixture("cells-read");
    let tz = crate::common::time::Tz::default();
    let got = read_with(
        &home,
        HistoryReadReq {
            path: path.clone(),
            offset: None,
            until: None,
        },
        &tz,
        &tag,
    )
    .unwrap();
    let rows: Vec<Value> = got.rows.iter().map(|r| json!(r)).collect();
    let tags: Vec<_> = rows.iter().filter_map(tag_of).collect();
    assert_eq!(
        tags,
        vec![
            format!("{sid}@u-1"),
            format!("{sid}@u-2"),
            format!("{sid}@u-3")
        ]
    );

    let tail = tail_with(
        &home,
        crate::faces::sessions::history::history_face::HistoryTailReq {
            path,
            n: 2,
            held: None,
        },
        &tz,
        &tag,
    )
    .unwrap();
    let rows: Vec<Value> = tail.rows.iter().map(|r| json!(r)).collect();
    assert!(rows
        .iter()
        .filter(|r| r.get("record").is_some())
        .all(|r| tag_of(r).is_some()));
}

#[test]
fn history_lines_and_page_carry_the_installed_cells() {
    let (home, path, sid) = fixture("cells-lines");
    let tz = crate::common::time::Tz::default();
    let got = lines_with(
        &home,
        HistoryLinesReq {
            path: path.clone(),
            from: None,
            until: None,
        },
        &tz,
        &tag,
    )
    .unwrap();
    let tags: Vec<_> = got.lines.iter().map(|l| tag_of(&json!(l))).collect();
    assert_eq!(
        tags,
        vec![
            Some(format!("{sid}@u-1")),
            Some(format!("{sid}@u-2")),
            Some(format!("{sid}@u-3"))
        ]
    );

    let page = page_with(
        &home,
        HistoryPageReq {
            path,
            offset: None,
            until: None,
            seq: None,
        },
        &tz,
        &tag,
    )
    .unwrap();
    assert_eq!(page.lines.len(), 3);
    assert!(page.lines.iter().all(|l| tag_of(&json!(l)).is_some()));
}

#[test]
fn run_rows_carry_the_installed_cells() {
    let mut rows = vec![crate::observe::query::body::RunRow {
        record: json!({"id": "r-1"}),
        rid: None,
        cells: Vec::new(),
    }];
    fill_runs(&tag, "s-run", &mut rows);
    assert_eq!(tag_of(&json!(rows[0])), Some("s-run@r-1".to_string()));
}

#[test]
fn a_filler_that_answers_nothing_leaves_no_cells_on_the_wire() {
    let (home, path, _) = fixture("cells-none");
    let tz = crate::common::time::Tz::default();
    let got = read_with(
        &home,
        HistoryReadReq {
            path: path.clone(),
            offset: None,
            until: None,
        },
        &tz,
        &none,
    )
    .unwrap();
    let text = serde_json::to_string(&json!(got.rows)).unwrap();
    assert!(!text.contains("\"cells\""), "没格却出了 cells：{text}");
    let got = lines_with(
        &home,
        HistoryLinesReq {
            path,
            from: None,
            until: None,
        },
        &tz,
        &none,
    )
    .unwrap();
    let text = serde_json::to_string(&json!(got.lines)).unwrap();
    assert!(!text.contains("\"cells\""), "没格却出了 cells：{text}");
}

/// 实时那一口（watcher 的行帧经 `Reactions::record_cells` 问）：交装上的那一个那条记录（照线上那一形）与这条会话，它给的格原样交回。
#[test]
fn the_live_line_asks_the_installed_filler_with_its_record() {
    let rec = crate::agents::record::record(
        "agent".to_string().into(),
        "r-live".to_string(),
        None,
        cmd_wire::sessions::record::Body::Title {
            text: "t".to_string(),
            by: cmd_wire::sessions::record::TitleBy::Agent,
        },
    );
    let got = super::live_with(&tag, "s-live", &rec);
    let row = json!({ "cells": got });
    assert_eq!(tag_of(&row).as_deref(), Some("s-live@r-live"));
    assert!(super::live_with(&none, "s-live", &rec).is_empty());
}
