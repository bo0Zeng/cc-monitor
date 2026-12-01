//! 握手那两行的线上字节：attach 行只认八格、`attach` 恒为 `true`、`watch` 只是在看的会话 id（主线外清单 · 手上留着的接上之后经 `stream-watch` 补）；回话没带 `mine` 时与只回「可以」那一行逐字节相同。
use super::*;

#[test]
fn the_attach_line_is_eight_cells_and_nothing_else() {
    let l = AttachLine {
        attach: Yes,
        tz: Some("Asia/Shanghai".into()),
        mine: Some("p1a-x".into()),
        deflate: true,
        watch: Some(vec!["s1".into()]),
        folded: true,
        probe: true,
        via_attach: true,
    };
    assert_eq!(
        l.line(),
        "{\"attach\":true,\"tz\":\"Asia/Shanghai\",\"mine\":\"p1a-x\",\"deflate\":true,\"watch\":[\"s1\"],\"folded\":true,\"probe\":true,\"via_attach\":true}\n"
    );
    assert_eq!(
        serde_json::from_str::<AttachLine>(r#"{"attach":true,"watch":[]}"#)
            .unwrap()
            .watch,
        Some(Vec::<String>::new()),
        "空名单 ＝ 一个都不看（不是「没报过」）"
    );
    assert_eq!(AttachLine::default().line(), "{\"attach\":true}\n");
    assert!(
        !serde_json::from_str::<AttachLine>(r#"{"attach":true}"#)
            .unwrap()
            .deflate,
        "不带 ＝ 不收 deflate"
    );
    for bad in [
        r#"{"attach":false}"#,
        r#"{"attach":"yes"}"#,
        r#"{"tz":"UTC"}"#,
        r#"{"attach":true,"view":{}}"#,
        r#"{"attach":true,"flags":[]}"#,
        r#"{"attach":true,"watch":{"sids":[]}}"#,
        r#"{"attach":true,"watch":{"sids":["s1"],"branch":[{"sid":"s1","at":0}],"kept":["s2"]}}"#,
        r#"{"attach":true,"deflate":"yes"}"#,
        r#"{"attach":true,"folded":1}"#,
    ] {
        assert!(serde_json::from_str::<AttachLine>(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_reply_carries_the_relation_only_when_asked() {
    assert_eq!(
        AttachReply::Ok {
            relation: None,
            deflate: false
        }
        .line(),
        "{\"attach\":\"ok\"}\n"
    );
    assert_eq!(
        AttachReply::Ok {
            relation: None,
            deflate: true
        }
        .line(),
        "{\"attach\":\"ok\",\"deflate\":true}\n",
        "认了 deflate ⇒ 回话多一格"
    );
    assert_eq!(
        AttachReply::of(r#"{"attach":"ok","relation":"same"}"#),
        Some(AttachReply::Ok {
            relation: Some(Relation::Same),
            deflate: false
        }),
        "没回这一格 ＝ 没认"
    );
    assert_eq!(
        AttachReply::Ok {
            relation: Some(Relation::Older),
            deflate: false
        }
        .line(),
        "{\"attach\":\"ok\",\"relation\":\"older\"}\n"
    );
    assert_eq!(
        AttachReply::of(r#"{"attach":"refused","reason":"absent"}"#),
        Some(AttachReply::Refused {
            reason: "absent".into()
        })
    );
    assert_eq!(
        AttachReply::of(r#"{"kind":"hello","build_id":"p1a-x"}"#),
        None
    );
}
