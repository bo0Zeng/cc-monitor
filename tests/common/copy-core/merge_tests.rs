//! 并表（`merge.rs`）的判据：各份 `entries` 并成一张；重键 · 坏 JSON · 没有 entries · 空目录各交一句点名那一份的错。期望手写。

use super::*;

fn part(name: &str, text: &str) -> (String, String) {
    (name.to_string(), text.to_string())
}

#[test]
fn two_parts_merge_into_one_table() {
    let all = merge_parts(&[
        part("a.json", r#"{"entries": {"x.a": {"zh": "甲"}}}"#),
        part(
            "b.json",
            r#"{"entries": {"x.b": {"zh": "乙"}, "x.c": {"zh": "丙"}}}"#,
        ),
    ])
    .expect("两份互不相交，该并得成");
    let mut keys: Vec<&str> = all.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["x.a", "x.b", "x.c"]);
    assert_eq!(all["x.b"]["zh"], "乙");
}

#[test]
fn a_key_in_two_parts_names_both() {
    let e = merge_parts(&[
        part("a.json", r#"{"entries": {"x.a": {"zh": "甲"}}}"#),
        part("b.json", r#"{"entries": {"x.a": {"zh": "又一个甲"}}}"#),
    ])
    .expect_err("同一个键在两份里该拒");
    assert!(
        e.contains("x.a") && e.contains("a.json") && e.contains("b.json"),
        "{e}"
    );
}

#[test]
fn a_broken_part_is_named() {
    let e = merge_parts(&[part("bad.json", "{不是 JSON")]).expect_err("坏 JSON 该拒");
    assert!(e.contains("bad.json") && e.contains("不是 JSON"), "{e}");
    let e = merge_parts(&[part("bare.json", r#"{"other": {}}"#)]).expect_err("没有 entries 该拒");
    assert!(e.contains("bare.json") && e.contains("没有 entries"), "{e}");
}

#[test]
fn a_dir_is_read_in_name_order_and_an_empty_one_is_refused() {
    let dir = std::env::temp_dir().join(format!("copy-core-merge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    assert!(read_parts(&dir)
        .expect_err("空目录该拒")
        .contains("一份都没有"));
    std::fs::write(dir.join("b.json"), "{}").expect("写");
    std::fs::write(dir.join("a.json"), "{}").expect("写");
    std::fs::write(dir.join("note.txt"), "不是表").expect("写");
    let names: Vec<String> = read_parts(&dir)
        .expect("读得成")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(names, ["a.json", "b.json"]);
    let _ = std::fs::remove_dir_all(&dir);
}
