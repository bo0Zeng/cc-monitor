//! 足迹那一族的四条小命令（`agent-home-check` · `chores-mark` · `last-seen-read` · `last-seen-write`）是界面读的线上形：
//! 换形之前用旧代码跑出回包字节、钉成字面量；换形之后逐字节比（经 `serde_json::Value` 那一跳，同帧面：键按字典序）。临时目录换成 `<D>`。
//! 没有重写开关：对不上就是线上形变了。

use serde_json::{json, Value};

/// 入参仍用 JSON 写：经 `typed::take` 解成入参类型（同帧面那一跳）。
fn take<R: serde::de::DeserializeOwned>(a: Value) -> R {
    crate::wire::typed::take(&a).unwrap()
}

/// 帧面那一跳的写法（键按字典序）。
fn wire(v: &impl serde::Serialize) -> String {
    serde_json::to_string(&serde_json::to_value(v).unwrap()).unwrap()
}

#[test]
fn agent_home_check_keeps_its_wire_bytes() {
    let d = test_home::scratch("home");
    let check = |p: &std::path::Path| {
        wire(&super::agent_home_check::answer_check(&take(json!({ "path": p }))).unwrap())
    };
    // 那一句里的路径换成 `<D>`（临时目录每趟不同）。
    let at = |p: &std::path::Path| check(p).replace(&d.display().to_string(), "<D>");
    assert_eq!(at(&d.join("nope")), r#"{"said":"<D>/nope 不存在"}"#);
    std::fs::write(d.join("f"), "x").unwrap();
    assert_eq!(at(&d.join("f")), r#"{"said":"<D>/f 不是目录"}"#);
    assert_eq!(at(&d), r#"{"said":"<D> 无会话记录"}"#);
    std::fs::create_dir_all(
        crate::agents::IntoHomes::into_homes(&d)[0]
            .records_root()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(at(&d), r#"{"said":null}"#);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn chores_mark_keeps_its_wire_bytes() {
    let d = test_home::scratch("marks");
    let own = crate::platform::fs::Own::issue_at(&d);
    let mark = |a: Value| wire(&super::chores::marks::answer_mark(&take(a), &own).unwrap());
    assert_eq!(
        mark(json!({"op": "decline", "id": "relay"})),
        r#"{"declined":["relay"],"selfPaste":null,"startSkipped":false}"#
    );
    assert_eq!(
        mark(json!({"op": "selfPaste", "rc": "/h/.bashrc"})),
        r#"{"declined":["relay"],"selfPaste":"/h/.bashrc","startSkipped":false}"#
    );
    assert_eq!(
        mark(json!({"op": "skipStart"})),
        r#"{"declined":["relay"],"selfPaste":"/h/.bashrc","startSkipped":true}"#
    );
    assert_eq!(
        mark(json!({"op": "undecline", "id": "relay"})),
        r#"{"declined":[],"selfPaste":"/h/.bashrc","startSkipped":true}"#
    );
    assert_eq!(
        mark(json!({"op": "unselfPaste"})),
        r#"{"declined":[],"selfPaste":null,"startSkipped":true}"#
    );
    assert_eq!(
        mark(json!({"op": "unskipStart"})),
        r#"{"declined":[],"selfPaste":null,"startSkipped":false}"#
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn last_seen_pair_keeps_its_wire_bytes() {
    let d = test_home::scratch("seen");
    let own = crate::platform::fs::Own::issue_at(&d);
    let file = d.join(relay_route_core::LAST_SEEN_REL);
    let ls = |own: &crate::platform::fs::Own, a: &Value, now: u64| {
        super::last_seen::write_at(own, &take(a.clone()), now)
    };
    let clock =
        crate::common::time::TextClock::new(0, &crate::common::time::Tz::named("UTC").unwrap());
    let read = |o: &str| {
        wire(&super::last_seen::read_at(&file, &take(json!({ "origin": o })), &clock).unwrap())
    };
    assert_eq!(read("devbox"), r#"{"accounts":null,"data":null}"#);
    let v = json!({"meta": {"enabled": true, "manifestPath": "/a/m.json", "updatedAt": null, "count": 0, "error": null, "unsupported": null, "nextDefault": null, "effectiveDefault": null, "face": "notEnabled", "colorsActive": false, "summary": "s"}, "accounts": [], "notice": null});
    assert_eq!(
        wire(
            &ls(
                &own,
                &json!({"origin": "devbox", "kind": "accounts", "value": v}),
                1000
            )
            .unwrap()
        ),
        r#"{"atMs":1000}"#
    );
    assert_eq!(
        wire(
            &ls(
                &own,
                &json!({"origin": "devbox", "kind": "data", "value": {"changedFiles": [], "todo": [], "tmux": null, "counts": {"badge": 0, "open": 0, "must": 0, "decide": 0, "install": 0, "optional": 0, "done": 0}, "rank": 2, "own": []}}),
                2000
            )
            .unwrap()
        ),
        r#"{"atMs":2000}"#
    );
    assert_eq!(
        read("devbox"),
        r#"{"accounts":{"seen":{"atMs":1000,"said":"采样于 00:00"},"state":"kept","value":{"accounts":[],"meta":{"colorsActive":false,"count":0,"effectiveDefault":null,"enabled":true,"error":null,"face":"notEnabled","manifestPath":"/a/m.json","nextDefault":null,"summary":"s","unsupported":null,"updatedAt":null},"notice":null}},"data":{"seen":{"atMs":2000,"said":"采样于 00:00"},"state":"kept","value":{"changedFiles":[],"counts":{"badge":0,"decide":0,"done":0,"install":0,"must":0,"open":0,"optional":0},"own":[],"rank":2,"tmux":null,"todo":[]}}}"#
    );
    assert_eq!(
        wire(&ls(&own, &json!({"origin": "devbox", "forget": true}), 3000).unwrap()),
        r#"{"atMs":3000}"#
    );
    assert_eq!(read("devbox"), r#"{"accounts":null,"data":null}"#);
    // 不认识的机器 · 盘上那份里形状不对的一项 ⇒ 照没记过（`null`）。
    assert_eq!(read("nobody"), r#"{"accounts":null,"data":null}"#);
    let _ = std::fs::remove_dir_all(&d);
}
