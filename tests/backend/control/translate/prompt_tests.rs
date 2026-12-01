//! 拼问话与解回话：问话带目标语言与那几条；回话前后有闲话照样解；不是 JSON · 条数不对 ⇒「回话对不上」，回话头一截进复制详情。

use super::{build, parse};
use cmd_wire::translate::Lang;

#[test]
fn the_ask_carries_the_language_and_the_items() {
    let q = build(Lang::Zh, &["Hello ⟦0⟧".into(), "Bye".into()]);
    assert!(q.contains("Simplified Chinese"));
    assert!(q.contains(r#"{"items":["Hello ⟦0⟧","Bye"]}"#), "{q}");
    assert!(build(Lang::En, &[]).contains("English"));
}

#[test]
fn a_reply_with_chatter_around_the_json_still_parses() {
    let got = parse(
        "Sure!\n```json\n{\"items\": [\"你好 ⟦0⟧\", \"再见\"]}\n```",
        2,
    )
    .unwrap();
    assert_eq!(got, vec!["你好 ⟦0⟧", "再见"]);
}

#[test]
fn not_json_or_the_wrong_count_is_a_mismatch() {
    for bad in [
        "no json here",
        "{\"items\": [\"a\"]}",
        "{\"items\": oops}",
        "} {",
    ] {
        let e = parse(bad, 2).expect_err(bad);
        assert_eq!(e.code.as_deref(), Some("mismatch"), "{bad}");
        assert!(
            e.copy_detail()
                .unwrap_or_default()
                .contains(&bad[..bad.len().min(4)]),
            "{bad}"
        );
    }
}
