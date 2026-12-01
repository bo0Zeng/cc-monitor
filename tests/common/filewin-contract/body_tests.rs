//! 通道那一跳带体的一问 · 一答：JSON，后面跟一个 `\n` 与原样体；拼了再拆逐字节相等。
use super::*;

#[test]
fn a_body_after_the_json_comes_back_byte_for_byte() {
    let json = br#"{"path":"/f","offset":0}"#;
    for body in [
        &b"plain"[..],
        &b"\n\nlines\n{\"kind\":\"x\"}\n"[..],
        &b""[..],
        &[0u8, 0xff, b'\n', 0x7f][..],
    ] {
        let wire = join_body(json, Some(body));
        assert_eq!(&wire[..json.len()], json);
        assert_eq!(wire[json.len()], b'\n');
        assert_eq!(split_body(&wire), (&json[..], Some(body)), "体 {body:?}");
    }
}

#[test]
fn a_bare_json_has_no_body() {
    let json = br#"{"a":1}"#;
    let wire = join_body(json, None);
    assert_eq!(wire, json);
    assert_eq!(split_body(&wire), (&json[..], None));
}

/// JSON 串值里带换行：拼出的 JSON 段里没有裸 0x0A（第一个 `\n` 才是分界）；带体那一形恰好只在 JSON 段末尾有那一个分隔，拆回的串值逐字节等于原值。
#[test]
fn a_newline_inside_a_json_string_never_shows_up_raw_in_the_json_part() {
    let value = "第一行\n第二行\r\n{\"kind\":\"x\"}\n";
    let json = serde_json::to_vec(&serde_json::json!({ "path": value })).expect("写得出 JSON");
    for body in [None, Some(&b"\nbody\n"[..])] {
        let wire = join_body(&json, body);
        let (head, tail) = split_body(&wire);
        assert!(!head.contains(&b'\n'), "JSON 段里有裸换行：{head:?}");
        assert_eq!(head, &json[..], "带体 {body:?}");
        assert_eq!(tail, body, "带体 {body:?}");
        let back: serde_json::Value = serde_json::from_slice(head).expect("拆回的 JSON 读得懂");
        assert_eq!(back["path"].as_str(), Some(value), "带体 {body:?}");
    }
}
