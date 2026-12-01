//! 插件清单的线上形状：写全各格的一份来回逐字节相同；多带键 · 缺必填格一律拒（不补默认值）。

use super::*;

/// 写全各格的一份插件清单（键照结构体的先后，好比逐字节）。
const FULL: &str = r#"{"name":"demo","summary":"一句话","interface":1,"tier":"optional","needs":["machines"],"life":"on_demand","commands":[{"name":"demo-read","summary":"读","input":null,"mutates":false},{"name":"demo-act","summary":"动","input":{"properties":{"id":{"type":"string"}},"type":"object"},"mutates":true}],"topics":["demo"],"products":["cells","panel"],"machine_kinds":[{"kind":"builder","label":"编译机"}],"remote":{"file":"/opt/demo/node","identity":"demo-node-1","dest":".demo/bin/node","stop":["node","--stop"],"wipe":["node","--wipe"],"after_place":"demo-placed","after_wipe":"demo-wiped"},"watch":["~/.config/demo/hosts"],"start":false,"version":"0.1.0"}"#;

#[test]
fn a_full_manifest_round_trips_byte_for_byte() {
    let m: Manifest = serde_json::from_str(FULL).unwrap();
    assert_eq!(m.life, Life::OnDemand);
    assert_eq!(m.machine_kinds[0].label, "编译机");
    assert_eq!(serde_json::to_string(&m).unwrap(), FULL);
}

#[test]
fn remote_may_be_null_but_the_key_must_be_there() {
    let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
    v["remote"] = serde_json::Value::Null;
    let m: Manifest = serde_json::from_value(v.clone()).unwrap();
    assert!(m.remote.is_none());
    v.as_object_mut().unwrap().remove("remote");
    assert!(
        serde_json::from_value::<Manifest>(v).is_err(),
        "缺 remote 键不补成 null"
    );
}

#[test]
fn extra_keys_are_refused_at_every_level() {
    for (path, key) in [
        ("", "extra"),
        ("/commands/0", "extra"),
        ("/machine_kinds/0", "icon"),
        ("/remote", "extra"),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
        v.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(key.into(), serde_json::json!(1));
        assert!(
            serde_json::from_value::<Manifest>(v).is_err(),
            "{path} 多带 {key} 该拒"
        );
    }
}

#[test]
fn missing_required_fields_are_refused() {
    for key in [
        "name",
        "summary",
        "interface",
        "tier",
        "needs",
        "life",
        "commands",
        "topics",
        "products",
        "machine_kinds",
        "watch",
        "start",
        "version",
    ] {
        let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
        v.as_object_mut().unwrap().remove(key);
        assert!(
            serde_json::from_value::<Manifest>(v).is_err(),
            "缺 {key} 该拒"
        );
    }
    for key in ["name", "summary", "input", "mutates"] {
        let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
        v["commands"][0].as_object_mut().unwrap().remove(key);
        assert!(
            serde_json::from_value::<Manifest>(v).is_err(),
            "命令缺 {key} 该拒"
        );
    }
}

#[test]
fn life_is_only_on_demand_for_now() {
    let v = FULL.replace(r#""life":"on_demand""#, r#""life":"kept""#);
    assert!(serde_json::from_str::<Manifest>(&v).is_err());
}
