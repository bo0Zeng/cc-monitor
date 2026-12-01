//! `records_of`：按记录 id 取通用记录，从文件尾往前一页一页读，凑齐就停；找不到那条会话 ⇒ 空。夹具只造结构，正文是占位字。

use super::{records_in, records_of};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn home_with(tag: &str, sid: &str, n: usize, pad: usize) -> PathBuf {
    let home = test_home::scratch(tag);
    let dir = home.join("projects").join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let lines: Vec<String> = (0..n)
        .map(|k| {
            json!({"type":"user","sessionId":sid,"uuid":format!("u-{k}"),"timestamp":"2026-10-12T00:00:00.000Z","cwd":"/w","message":{"role":"user","content":format!("p{k} {}", "x".repeat(pad))}})
                .to_string()
        })
        .collect();
    std::fs::write(dir.join(format!("{sid}.jsonl")), lines.join("\n") + "\n").unwrap();
    home
}

fn ids(got: &[Value]) -> Vec<String> {
    got.iter()
        .map(|r| r["id"].as_str().unwrap_or("").to_string())
        .collect()
}

#[test]
fn hands_only_the_asked_records_in_the_asked_order() {
    let home = home_with("pick-order", "s-pick", 6, 10);
    let got = records_of(&home, "s-pick", &["u-4".into(), "u-1".into()]);
    assert_eq!(ids(&got), vec!["u-4", "u-1"]);
}

#[test]
fn stops_once_every_id_is_found() {
    // 每行约 2 KB、一页 4 KB：要的都在最末两行 ⇒ 读的页数不超过 2；要头一行 ⇒ 一路读到头。
    let home = home_with("pick-stop", "s-stop", 40, 2000);
    let path: &Path = &home;
    let (got, pages) = records_in(path, "s-stop", &["u-39".into(), "u-38".into()], 4096);
    assert_eq!(ids(&got), vec!["u-39", "u-38"]);
    assert!(pages <= 2, "要的都在末尾却读了 {pages} 页");
    let (got, pages_all) = records_in(path, "s-stop", &["u-0".into()], 4096);
    assert_eq!(ids(&got), vec!["u-0"]);
    assert!(pages_all > pages);
}

#[test]
fn unknown_session_or_ids_answer_empty() {
    let home = home_with("pick-none", "s-none", 3, 10);
    assert!(records_of(&home, "no-such-session", &["u-0".into()]).is_empty());
    assert!(records_of(&home, "s-none", &["nope".into()]).is_empty());
}

#[test]
fn a_missing_id_does_not_drag_the_read_to_the_head() {
    // 每行约 2 KB、一页 4 KB、一共约 20 页：要尾巴上一条 ＋ 一个不存在的 id ⇒ 找到那条之后连读两页没新命中就停。
    let home = home_with("pick-miss", "s-miss", 40, 2000);
    let path: &Path = &home;
    let (got, pages) = records_in(path, "s-miss", &["u-39".into(), "nope".into()], 4096);
    assert_eq!(ids(&got), vec!["u-39"]);
    assert!(pages <= 4, "找不到的那一条把读拖到了头：读了 {pages} 页");
    // 一条都还没找到之前照旧往前读（屏可能停在很前面）。
    let (got, _) = records_in(path, "s-miss", &["u-0".into(), "nope".into()], 4096);
    assert_eq!(ids(&got), vec!["u-0"]);
}
