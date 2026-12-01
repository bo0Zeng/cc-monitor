use super::*;
use crate::sessions::session::Launch;
use crate::{Machine, Sid};

fn sid(s: &str) -> Sid {
    s.parse().unwrap()
}

fn failed_one() -> SessionOutcome {
    SessionOutcome {
        machine: Machine::named("box2"),
        sid: sid("s-3"),
        outcome: SessionState::Failed,
        why: Some("wrong_owner".into()),
        said: Some("不是这一端起的".into()),
        copy_detail: "sessions-stop · wrong_owner".into(),
        title: "proj 改测试".into(),
        session: None,
    }
}

#[test]
fn sessions_batch_reply_wire_shape_keeps_null_keys_and_reads_back() {
    let reply = SessionsBatchReply {
        results: vec![
            SessionOutcome {
                machine: Machine::local(),
                sid: sid("s-1"),
                outcome: SessionState::Done,
                why: None,
                said: None,
                copy_detail: String::new(),
                title: "proj 起头".into(),
                session: Some("proj-cc".into()),
            },
            failed_one(),
        ],
        said: "结束 2 项 · 完成 1 · 失败 ×1".into(),
        failed: true,
        lines: vec!["失败 · proj 改测试（box2） · 不是这一端起的".into()],
        copy_detail: "sessions-stop · wrong_owner".into(),
        windows: vec![OpenWindow {
            machine: Machine::local(),
            sid: sid("s-1"),
            line: "claude --resume s-1".into(),
            cwd: None,
        }],
        undo: vec![],
    };
    let v = serde_json::to_value(&reply).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys.len(), 7, "{v}");
    assert_eq!(
        v["windows"],
        serde_json::json!([{"machine": "<local>", "sid": "s-1", "line": "claude --resume s-1", "cwd": null}]),
        "开窗那一行：可缺的目录出 null"
    );
    for k in [
        "results",
        "said",
        "failed",
        "lines",
        "copyDetail",
        "windows",
        "undo",
    ] {
        assert!(v.get(k).is_some(), "缺 {k}：{v}");
    }
    let done = &v["results"][0];
    assert_eq!(done["machine"], "<local>");
    assert_eq!(done["outcome"], "done");
    assert!(
        done["why"].is_null() && done.get("why").is_some(),
        "可缺的出 null：{done}"
    );
    assert!(
        done["said"].is_null() && done.get("said").is_some(),
        "{done}"
    );
    assert_eq!(done["copyDetail"], "");
    assert_eq!(done["title"], "proj 起头");
    assert_eq!(v["results"][1]["outcome"], "failed");
    assert!(v["results"][1]["session"].is_null() && v["results"][1].get("session").is_some());
    let back: SessionsBatchReply = serde_json::from_value(v).unwrap();
    assert_eq!(back, reply);
}

#[test]
fn session_outcome_takes_only_three_words() {
    let mut v = serde_json::to_value(failed_one()).unwrap();
    for w in ["done", "skipped", "failed"] {
        v["outcome"] = w.into();
        serde_json::from_value::<SessionOutcome>(v.clone()).unwrap();
    }
    v["outcome"] = "cancelled".into();
    assert!(serde_json::from_value::<SessionOutcome>(v).is_err());
}

#[test]
fn sessions_batch_req_ops_on_the_wire() {
    let stop: SessionsBatchReq = serde_json::from_value(serde_json::json!({
        "op": "stop",
        "items": [{"machine": "<local>", "sid": "s-1"}, {"machine": "box2", "sid": "s-3"}],
    }))
    .unwrap();
    assert_eq!(stop.op, SessionsOp::Stop);
    assert_eq!(stop.items.len(), 2);
    assert!(stop.items[0].machine.is_local());
    assert_eq!(stop.items[1].machine, Machine::named("box2"));
    assert_eq!(stop.client, None);

    let start = SessionsBatchReq {
        op: SessionsOp::Start {
            run: Launch::Tmux,
            relayed: false,
        },
        items: vec![SessionItem {
            machine: Machine::local(),
            sid: sid("s-1"),
        }],
        client: Some("desktop".into()),
    };
    let v = serde_json::to_value(&start).unwrap();
    assert_eq!(
        v["op"],
        serde_json::json!({"start": {"run": "tmux", "relayed": false}})
    );
    // 界面交的那一形不带 relayed（缺 ⇒ 开窗的就是这台）。
    assert_eq!(
        serde_json::from_value::<SessionsOp>(serde_json::json!({"start": {"run": "tmux"}}))
            .unwrap(),
        start.op
    );
    assert_eq!(
        serde_json::from_value::<SessionsBatchReq>(v).unwrap(),
        start
    );
    // 本机合各台转给别的台那一组：带 `relayed: true`，那台照它定开窗的不是它自己。
    let relayed = SessionsOp::Start {
        run: Launch::Direct,
        relayed: true,
    };
    let v = serde_json::to_value(&relayed).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"start": {"run": "direct", "relayed": true}})
    );
    assert_eq!(serde_json::from_value::<SessionsOp>(v).unwrap(), relayed);

    // 坏 sid 在解入参时就拒；多出的键拒。
    assert!(
        serde_json::from_value::<SessionsBatchReq>(serde_json::json!({
            "op": "stop", "items": [{"machine": "<local>", "sid": "坏 id"}],
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<SessionsBatchReq>(serde_json::json!({
            "op": "stop", "items": [], "extra": 1,
        }))
        .is_err()
    );
}

#[test]
fn move_on_the_wire_and_the_undo_asks_ride_the_reply() {
    let into_hidden = SessionsOp::Move {
        join: Some(crate::sessions::groups::HereGroup {
            id: crate::sessions::groups::HIDDEN_GROUP.into(),
            name: "h".into(),
            made: 0,
            named: 0,
            ..Default::default()
        }),
        leave: None,
    };
    let v = serde_json::json!({"move": {"join": {"id": "hidden", "name": "h", "made": 0, "named": 0}, "leave": null}});
    assert_eq!(serde_json::to_value(&into_hidden).unwrap(), v);
    assert_eq!(
        serde_json::from_value::<SessionsOp>(v).unwrap(),
        into_hidden
    );
    assert_eq!(
        serde_json::from_value::<SessionsOp>(serde_json::json!({"move": {"leave": "g1"}})).unwrap(),
        SessionsOp::Move {
            join: None,
            leave: Some("g1".into())
        },
        "缺的那一头当没有"
    );
    // 只剩五样：隐藏那三样不认了。
    for gone in ["hide", "unhide", "clear_hide"] {
        assert!(
            serde_json::from_value::<SessionsOp>(serde_json::json!(gone)).is_err(),
            "{gone}"
        );
    }
    let undo = SessionsBatchReq {
        op: SessionsOp::Move {
            join: None,
            leave: Some("hidden".into()),
        },
        items: vec![SessionItem {
            machine: Machine::named("box2"),
            sid: sid("s-3"),
        }],
        client: None,
    };
    let reply = SessionsBatchReply {
        results: vec![failed_one()],
        said: "S".into(),
        failed: true,
        lines: vec![],
        copy_detail: String::new(),
        windows: vec![],
        undo: vec![undo.clone()],
    };
    let v = serde_json::to_value(&reply).unwrap();
    assert_eq!(
        v["undo"],
        serde_json::json!([{"op": {"move": {"join": null, "leave": "hidden"}}, "items": [{"machine": "box2", "sid": "s-3"}]}])
    );
    assert_eq!(
        serde_json::from_value::<SessionsBatchReply>(v).unwrap(),
        reply
    );
}

#[test]
fn pin_ops_on_the_wire() {
    for (op, word) in [(SessionsOp::Pin, "pin"), (SessionsOp::Unpin, "unpin")] {
        assert_eq!(serde_json::to_value(&op).unwrap(), serde_json::json!(word));
        assert_eq!(
            serde_json::from_value::<SessionsOp>(serde_json::json!(word)).unwrap(),
            op
        );
    }
}

/// `files-batch-run` 的入参：那条命令照命令名标（`cmd` · `args`），读回来同一份。
#[test]
fn batch_run_order_is_tagged_by_command_name_and_reads_back() {
    let req = FilesBatchRunReq {
        ticket: "t-1".into(),
        job: BatchJob {
            machine: Machine::local(),
            order: BatchOrder::FilesChmod(crate::files::FilesChmodReq {
                root: WirePath(b"/srv".to_vec()),
                items: vec![crate::files::ChmodItem {
                    rel: WirePath(b"x".to_vec()),
                }],
                mode: "644".into(),
                ticket: None,
            }),
        },
    };
    let v = serde_json::to_value(&req).unwrap();
    assert_eq!(v["job"]["order"]["cmd"], "files-chmod");
    assert_eq!(v["job"]["order"]["args"]["mode"], "644");
    assert_eq!(serde_json::from_value::<FilesBatchRunReq>(v).unwrap(), req);
    let end = serde_json::to_value(BatchEnd::Dropped).unwrap();
    assert_eq!(end, serde_json::json!({"end": "dropped"}));
}
