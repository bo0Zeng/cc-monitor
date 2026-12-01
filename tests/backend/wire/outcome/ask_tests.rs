//! `outcome {cmd, key}`：四态各回什么 · 坏编号 · 坏命令名回 `bad_key` · 线上形照 `state` 分。

use super::*;
use crate::wire::outcome::{enter, Entered};
use crate::wire::typed::Codes as _;
use std::path::Path;

const T0: i64 = 1_800_000_000_000;

fn own(d: &Path) -> crate::platform::Own {
    let at = d.display().to_string();
    crate::platform::Own::issue_with(&|k| (k == "CCM_DATA_DIR").then(|| at.clone()))
}

fn req(cmd: &str, key: &str) -> OutcomeReq {
    OutcomeReq {
        cmd: cmd.into(),
        key: key.into(),
    }
}

fn wire(r: &OutcomeReply) -> serde_json::Value {
    serde_json::to_value(r).expect("回包写成 JSON")
}

#[test]
fn outcome_answers_done_unseen_doing_and_cut_in_the_wire_shape() {
    let d = test_home::scratch("outcome-cmd");
    let o = own(&d);
    let unseen = answer(&o, &req("a-cmd", "never"), T0).expect("问");
    assert_eq!(wire(&unseen), serde_json::json!({"state": "unseen"}));

    let Entered::Fresh(run) = enter::<serde_json::Value>(&o, "a-cmd", "k1", &(), T0).expect("进门")
    else {
        panic!("该是没见过");
    };
    let doing = answer(&o, &req("a-cmd", "k1"), T0).expect("问");
    assert_eq!(wire(&doing), serde_json::json!({"state": "doing"}));
    run.done(&serde_json::json!({"id": "m1"}), T0 + 7)
        .expect("记下");
    let done = answer(&o, &req("a-cmd", "k1"), T0 + 8).expect("问");
    assert_eq!(
        wire(&done),
        serde_json::json!({"state": "done", "reply": {"id": "m1"}, "atMs": T0 + 7})
    );

    let o2 = o.clone();
    let _ = std::thread::spawn(move || {
        let _run = enter::<serde_json::Value>(&o2, "a-cmd", "k2", &(), T0);
        panic!("跑到一半进程没了");
    })
    .join();
    let cut = answer(&o, &req("a-cmd", "k2"), T0 + 1).expect("问");
    assert_eq!(wire(&cut), serde_json::json!({"state": "cut"}));
}

#[test]
fn outcome_refuses_a_bad_key_or_command_name_as_bad_key() {
    let d = test_home::scratch("outcome-cmd-bad");
    let o = own(&d);
    for (cmd, key) in [("a-cmd", "../x"), ("a-cmd", ""), ("A_CMD", "k1")] {
        let e = answer(&o, &req(cmd, key), T0).expect_err("坏的拒");
        assert_eq!(
            e.into_said().code.as_deref(),
            Some("bad_key"),
            "{cmd} {key}"
        );
    }
}

#[test]
fn outcome_says_io_failed_when_the_slot_does_not_read() {
    let d = test_home::scratch("outcome-cmd-unreadable");
    let o = own(&d);
    let Entered::Fresh(run) = enter::<serde_json::Value>(&o, "b-cmd", "k1", &(), T0).expect("进门")
    else {
        panic!("该是没见过");
    };
    run.done(&1, T0).expect("记下");
    // 那一格坏了（读不懂）。
    let at = d
        .join("outcomes")
        .join("b-cmd")
        .join("k1")
        .join("entry.json");
    std::fs::write(&at, b"{not json").expect("写坏");
    let e = answer(&o, &req("b-cmd", "k1"), T0 + 1).expect_err("读不出");
    assert_eq!(e.into_said().code.as_deref(), Some("io_failed"));
}
