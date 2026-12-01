//! 会话输入队那三条的帧面一层：入参照类型解（多一个键 · 缺 id 拒）· 码表 · 本机那一支落到这台的队上、回执带序号与排第几。
//!
//! ⚠ 家目录一律是临时目录（`Own::issue_at`），真 `~/.cc-monitor/` 一个字节都不碰；本机那一支不碰可达表与对面。

use super::*;
use cmd_wire::sessions::record::queue::QueuePutOutcome;
use serde_json::json;

fn home(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ccm-squeue-face-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put_req(v: serde_json::Value) -> Result<SessionQueuePutReq, serde_json::Error> {
    serde_json::from_value(v)
}

#[test]
fn put_args_decode_by_type() {
    let ok = put_req(json!({
        "machine": "<local>", "sid": "s1", "id": "m1", "end": "desk", "text": "hi"
    }))
    .expect("照类型解");
    assert_eq!(ok.id.as_str(), "m1");
    assert!(
        put_req(json!({
            "machine": "<local>", "sid": "s1", "id": "m1", "end": "desk", "n": 1, "text": "hi"
        }))
        .is_err(),
        "发件端自己数的序号不进入参：带 n ⇒ 解不出"
    );
    assert!(
        put_req(json!({
            "machine": "<local>", "sid": "s1", "id": "m1", "end": "desk", "atMs": 5, "text": "hi"
        }))
        .is_err(),
        "发件端的几点不进入参：带 atMs ⇒ 解不出"
    );
    assert!(
        put_req(json!({"machine": "<local>", "sid": "s1", "end": "d", "text": "t"})).is_err(),
        "缺 id ⇒ 拒"
    );
    assert!(
        put_req(json!({
            "machine": "<local>", "sid": "s1", "id": "m", "end": "d", "text": "t", "extra": 1
        }))
        .is_err(),
        "多一个键 ⇒ 拒"
    );
    assert!(
        put_req(json!({"machine": "<local>", "sid": "../x", "id": "m", "end": "d", "text": "t"}))
            .is_err(),
        "sid 不合值域 ⇒ 拒（落不成路径）"
    );
}

#[test]
fn every_command_declares_queue_unreadable() {
    // `offline` · `unsure` 两格由 `dial/remote_ask_tests` 扫经跨台那一跳的码表统一钉。
    for all in [
        SessionQueuePutErr::ALL,
        SessionQueueCancelErr::ALL,
        SessionQueueReadErr::ALL,
    ] {
        assert!(all.contains(&"queue_unreadable"), "{all:?}");
    }
}

#[tokio::test]
async fn local_put_lands_on_this_machine() {
    let h = home("local");
    let own = crate::platform::fs::Own::issue_at(&h);
    let req = put_req(json!({
        "machine": "<local>", "sid": "s1", "id": "m1", "end": "desk", "text": "hi"
    }))
    .unwrap();
    let r = req.clone();
    let o = own.clone();
    let got = route::<SessionQueuePutCmd, _>(
        &req,
        move || q::put(&o, &r, 100),
        SessionQueuePutErr::ALL,
        &crate::common::time::Tz::default(),
        None,
        &crate::dial::remote_ask::test_peers::named(&[]),
        &DialRemote,
    )
    .await
    .expect("本机那一支");
    assert_eq!((got.outcome, got.seq), (QueuePutOutcome::Queued, Some(1)));
    let list = q::read(&own, "s1", 101).unwrap();
    assert_eq!(list.items.len(), 1);
    assert_eq!(list.items[0].text, "hi");
}

/// 带附件投：有一份不在（或会话工作目录读不出）⇒ `attachment_gone`、那一句列出编号、队文件一个字节没写；都在 ⇒ 排进去、编号随那一条。
#[test]
fn attachments_are_checked_on_the_owner_before_anything_is_written() {
    let h = home("attach");
    let own = crate::platform::fs::Own::issue_at(&h);
    let cwd = h.join("proj");
    let at = cwd.join(".ccm-attach").join("1027-1200-a3f2");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("a.png"), b"x").unwrap();
    let req = |ids: &[&str]| {
        put_req(json!({
            "machine": "<local>", "sid": "s1", "id": "m1", "end": "desk", "text": "看图", "attachments": ids
        }))
        .unwrap()
    };
    let file = h.join(".cc-monitor/session-queue/s1.json");
    let found = |_: &str| Some(cwd.clone());
    let no = put_here(
        &own,
        &req(&["1027-1200-a3f2", "1027-1201-e95b"]),
        100,
        &found,
    )
    .expect_err("有一份不在 ⇒ 拒");
    assert_eq!(no.code.as_deref(), Some("attachment_gone"));
    assert!(
        no.said.to_string().contains("1027-1201-e95b"),
        "{}",
        no.said
    );
    let no = put_here(&own, &req(&["1027-1200-a3f2"]), 100, &|_: &str| None)
        .expect_err("读不出工作目录 ⇒ 拒");
    assert_eq!(no.code.as_deref(), Some("attachment_gone"));
    assert!(!file.exists(), "拒了还写了队文件");
    let got = put_here(&own, &req(&["1027-1200-a3f2"]), 100, &found).expect("都在");
    assert_eq!(got.outcome, QueuePutOutcome::Queued);
    assert_eq!(
        q::read(&own, "s1", 101).unwrap().items[0].attachments,
        ["1027-1200-a3f2"]
    );
}

/// 主人那台拒了（附件不在 · 太长）⇒ 回的那一句就是发件端照摆的整句（未送达 · 原因 · 内容保留），码 · 原话不动；收下的照常回执。
#[test]
fn owner_refusal_is_the_whole_undelivered_sentence() {
    let h = home("refused");
    let own = crate::platform::fs::Own::issue_at(&h);
    let req = |text: &str, ids: &[&str]| {
        put_req(json!({
            "machine": "<local>", "sid": "s1", "id": "m1", "end": "phone", "text": text, "attachments": ids
        }))
        .unwrap()
    };
    let whole = |why: &str| copy_text("terminal.input.failed", &[("why", why)]);
    let no = owner_put(
        &own,
        &req("看图", &["1027-1201-e95b"]),
        100,
        &|_: &str| None,
    )
    .expect_err("附件不在 ⇒ 拒");
    assert_eq!(no.code.as_deref(), Some("attachment_gone"));
    assert_eq!(
        no.said,
        whole(&copy_text(
            "beQueue.put.attachmentGone",
            &[("ids", "1027-1201-e95b")]
        ))
    );
    // 比一句的上限（64 KiB）长。
    let long = "x".repeat(64 * 1024 + 1);
    let no = owner_put(&own, &req(&long, &[]), 100, &|_: &str| None).expect_err("太长 ⇒ 拒");
    assert_eq!(no.code.as_deref(), Some("text_too_long"));
    let bare = put_here(&own, &req(&long, &[]), 100, &|_: &str| None).unwrap_err();
    assert_eq!(no.said, whole(&bare.said));
    assert_eq!(no.raw, bare.raw, "原话不动");
    let got = owner_put(&own, &req("hi", &[]), 100, &|_: &str| None).expect("收下");
    assert_eq!(got.outcome, QueuePutOutcome::Queued);
}

// ── 经结局簿（带键，编号 ＝ `id`）────────────────────────────────────────────────

fn put_text(id: &str, text: &str) -> SessionQueuePutReq {
    put_req(json!({"machine": "<local>", "sid": "s1", "id": id, "end": "desk", "text": text}))
        .unwrap()
}

/// 送进去、认出、离队之后照原编号重交：不再投，回 `Seen`、已送进；名单里没有它。
#[test]
fn a_put_that_already_landed_replays_as_seen() {
    let h = home("book-landed");
    let own = crate::platform::fs::Own::issue_at(&h);
    let none = |_: &str| None;
    put_here(&own, &put_text("m1", "第一句足够长的一句话"), 100, &none).unwrap();
    assert!(q::take(&own, "s1", "m1", 101).unwrap() && q::handed(&own, "s1", "m1").unwrap());
    assert!(q::heard(&own, "s1", "第一句足够长的一句话", 102).unwrap());
    // `sent` 只留最近几条：挤掉它，队这一份就认不出了，只剩结局簿认得。
    for i in 0..40 {
        let id = format!("f{i}");
        q::put(
            &own,
            &put_text(&id, &format!("填满已送进那一串的第{i}句")),
            103,
        )
        .unwrap();
        assert!(q::take(&own, "s1", &id, 104).unwrap() && q::handed(&own, "s1", &id).unwrap());
        assert!(q::heard(&own, "s1", &format!("填满已送进那一串的第{i}句"), 105).unwrap());
    }
    let again = put_here(&own, &put_text("m1", "第一句足够长的一句话"), 200, &none).unwrap();
    assert_eq!(
        (again.outcome, again.said),
        (QueuePutOutcome::Seen, copy_text("beQueue.said.sent", &[]))
    );
    assert!(q::read(&own, "s1", 201).unwrap().items.is_empty(), "没再投");
    let c = q::cancel(&own, "s1", "m1", 202).unwrap();
    assert_eq!(
        (c.cancelled, c.said),
        (false, copy_text("beQueue.cancel.sent", &[])),
        "结局簿说投过 ⇒ 撤不回"
    );
}

/// 同编号换了那一句 ⇒ `id_reused`，队里不多一条；拒了的（队满 · 太长 · 附件不在）不留结局，同编号再交照新的一趟。
#[test]
fn the_same_id_with_other_words_is_refused_and_refusals_leave_nothing() {
    let h = home("book-reused");
    let own = crate::platform::fs::Own::issue_at(&h);
    let none = |_: &str| None;
    put_here(&own, &put_text("m1", "一句"), 100, &none).unwrap();
    let no = put_here(&own, &put_text("m1", "改了的一句"), 101, &none).unwrap_err();
    assert_eq!(no.code.as_deref(), Some("id_reused"));
    assert_eq!(q::read(&own, "s1", 102).unwrap().items.len(), 1);
    let long = "x".repeat(64 * 1024 + 1);
    put_here(&own, &put_text("m2", &long), 103, &none).unwrap_err();
    let ok = put_here(&own, &put_text("m2", "短了"), 104, &none).expect("拒过的不留结局");
    assert_eq!(ok.outcome, QueuePutOutcome::Queued);
}

/// 同号那一趟正在投 ⇒ `doing`；断在半路：队里认得 ⇒ 照它回、记下结局（之后是重放），认不出 ⇒ `cut`、不投。
#[test]
fn a_put_in_flight_or_cut_says_so() {
    use crate::wire::outcome::{self, Entered};
    let h = home("book-cut");
    let own = crate::platform::fs::Own::issue_at(&h);
    let none = |_: &str| None;
    let name = q::PUT_CMD;
    let req = put_text("m1", "一句");
    let Entered::Fresh(run) = outcome::enter::<QueuePut>(&own, name, "m1", &req, 100).unwrap()
    else {
        panic!("该是没见过");
    };
    assert_eq!(
        put_here(&own, &req, 101, &none)
            .unwrap_err()
            .code
            .as_deref(),
        Some("doing")
    );
    drop(run);
    let no = put_here(&own, &req, 102, &none).unwrap_err();
    assert_eq!(no.code.as_deref(), Some("cut"));
    assert!(
        q::read(&own, "s1", 103).unwrap().items.is_empty(),
        "断在半路认不出 ⇒ 不投"
    );
    let req2 = put_text("m2", "二句");
    let Entered::Fresh(run) = outcome::enter::<QueuePut>(&own, name, "m2", &req2, 104).unwrap()
    else {
        panic!("该是没见过");
    };
    q::put(&own, &req2, 105).unwrap();
    drop(run);
    let seen = put_here(&own, &req2, 106, &none).unwrap();
    assert_eq!(seen.outcome, QueuePutOutcome::Seen, "队里认得 ⇒ 照它回");
    assert!(matches!(
        outcome::enter::<QueuePut>(&own, name, "m2", &req2, 107).unwrap(),
        Entered::Replay(_)
    ));
}
