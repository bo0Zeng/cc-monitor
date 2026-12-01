//! 独立进程插件流上的帧：一行一帧、`kind` 打头；回包与常驻流上的应答同形；多带键 · 缺必填格 · 认不得的 `kind` 一律拒。

use super::*;
use crate::failed::Failed;
use crate::frame::Reply;

/// 写全各格的一份插件清单，前面加 `kind`。
const MANIFEST: &str = r#"{"kind":"manifest","name":"demo","summary":"一句话","interface":1,"tier":"optional","needs":[],"life":"on_demand","commands":[{"name":"demo-read","summary":"读","input":null,"mutates":false}],"topics":["demo"],"products":[],"machine_kinds":[],"remote":null,"watch":[],"start":false,"version":"0.1.0"}"#;

#[test]
fn what_ccm_sends_is_one_line_per_frame() {
    let lines = [
        (
            ToPlugin::Hello(Hello {
                interfaces: vec![1],
            }),
            r#"{"kind":"hello","interfaces":[1]}"#,
        ),
        (
            ToPlugin::Call(Call {
                id: "c1".into(),
                cmd: "demo-read".into(),
                args: serde_json::json!({"host":"devbox"}),
                within_ms: 5000,
            }),
            r#"{"kind":"call","id":"c1","cmd":"demo-read","args":{"host":"devbox"},"within_ms":5000}"#,
        ),
        (ToPlugin::Start(Start {}), r#"{"kind":"start"}"#),
    ];
    for (frame, want) in lines {
        assert_eq!(frame.line(), format!("{want}\n"));
        assert_eq!(serde_json::from_str::<ToPlugin>(want).unwrap(), frame);
    }
}

#[test]
fn what_the_plugin_sends_decodes_each_kind() {
    let FromPlugin::Manifest(m) = FromPlugin::decode(MANIFEST).unwrap() else {
        panic!("该是插件清单");
    };
    assert_eq!(m.name, "demo");
    assert_eq!(FromPlugin::Manifest(m).line(), format!("{MANIFEST}\n"));

    let FromPlugin::Reply(r) =
        FromPlugin::decode(r#"{"kind":"reply","id":"c1","ok":true,"data":{"n":1}}"#).unwrap()
    else {
        panic!("该是回包");
    };
    assert_eq!((r.id.as_str(), r.ok), ("c1", true));

    let FromPlugin::Failed(f) = FromPlugin::decode(
        r#"{"kind":"failed","code":"version_mismatch","said":"两份版本不同","detail":""}"#,
    )
    .unwrap() else {
        panic!("该是失败信封");
    };
    assert_eq!(f.code, "version_mismatch");

    assert_eq!(
        FromPlugin::decode(r#"{"kind":"changed","topic":"demo","key":"devbox"}"#).unwrap(),
        FromPlugin::Changed(Changed {
            topic: "demo".into(),
            key: Some("devbox".into()),
        })
    );
    assert_eq!(
        FromPlugin::decode(r#"{"kind":"changed","topic":"demo"}"#).unwrap(),
        FromPlugin::Changed(Changed {
            topic: "demo".into(),
            key: None,
        })
    );
}

#[test]
fn the_reply_line_is_the_resident_reply_line() {
    let r = Reply::refused(
        "c1".into(),
        Failed {
            code: "busy".into(),
            said: "s".into(),
            detail: "d".into(),
            data: None,
        },
    );
    let resident = serde_json::to_string(
        &crate::frame::Frame::<crate::sessions::record::Record>::Reply(r.clone()),
    )
    .unwrap();
    assert_eq!(FromPlugin::Reply(r).line(), format!("{resident}\n"));
}

#[test]
fn extra_keys_and_missing_fields_are_refused() {
    for bad in [
        r#"{"kind":"reply","id":"c1","ok":true,"extra":1}"#,
        r#"{"kind":"reply","ok":true}"#,
        r#"{"kind":"reply","id":"c1"}"#,
        r#"{"kind":"failed","code":"x","said":"y","detail":"","extra":1}"#,
        r#"{"kind":"failed","code":"x","detail":""}"#,
        r#"{"kind":"changed","topic":"demo","extra":1}"#,
        r#"{"kind":"changed","key":"devbox"}"#,
        r#"{"kind":"nope"}"#,
        r#"{"id":"c1","ok":true}"#,
        "不是 JSON",
    ] {
        assert!(FromPlugin::decode(bad).is_err(), "该拒：{bad}");
    }
    let extra = MANIFEST.replace(r#""kind":"manifest","#, r#""kind":"manifest","extra":1,"#);
    assert!(FromPlugin::decode(&extra).is_err(), "插件清单多带键该拒");
    for bad in [
        r#"{"kind":"hello","interfaces":[1],"extra":1}"#,
        r#"{"kind":"hello"}"#,
        r#"{"kind":"call","id":"c1","cmd":"x","args":null}"#,
        r#"{"kind":"call","id":"c1","cmd":"x","args":null,"within_ms":1,"tz":"UTC"}"#,
        r#"{"kind":"start","extra":1}"#,
    ] {
        assert!(
            serde_json::from_str::<ToPlugin>(bad).is_err(),
            "该拒：{bad}"
        );
    }
}
