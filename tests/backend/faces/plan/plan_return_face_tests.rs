//! 计划退回：先判目标（已结束 / 认不出 ⇒ 只给复制；已结束而人点了恢复 ⇒ 照投）· 能投就投进那条会话的输入队
//! （在等人 · 一轮在跑也照投，投递自己等）、排进去了记一条。

use super::*;
use backend_plan::fixture::{as_json, dump, MAIN, SUB};
use backend_plan::{Live, Whose};
use cmd_wire::sessions::record::queue::QueuePutOutcome;
use serde_json::{json, Value};
use std::cell::RefCell;

/// 回包的线上那一形（判据按键看）。
type Out = Result<Value, Said>;

/// 夹具里 alpha 片 A2 底下那两格（编号照夹具读，这里不另抄一份）：头一格「乙的一半」是退回的对象。
fn cells() -> Vec<String> {
    let d = dump("/w");
    let a2 = d["repos"][0]["nodes"]
        .as_array()
        .expect("夹具 alpha 有节点")
        .iter()
        .find(|n| n["id"] == "A2")
        .expect("夹具 alpha 有 A2");
    let kids: Vec<String> = a2["children"]
        .as_array()
        .expect("A2 有子节点")
        .iter()
        .map(|c| c.as_str().expect("子节点编号是字").to_string())
        .collect();
    assert_eq!(kids.len(), 2, "夹具里 A2 底下该是两格");
    kids
}

/// 退回的那一格：A2 底下头一格。
fn cell() -> String {
    cells().swap_remove(0)
}

fn doc_with(who: &dyn Fn(&str) -> Whose) -> PlanRead {
    let b = backend_plan::book::Book::default();
    let d = dump("/w");
    let raw = d.to_string().into_bytes();
    b.ingest(
        backend_plan::dump::Ran::Dump { doc: d, raw },
        std::path::Path::new("/w"),
        who,
        1,
    )
    .unwrap()
}

fn live(activity: crate::agents::SessionActivity) -> impl Fn(&str) -> Whose {
    move |id: &str| {
        let l = Some(Live {
            activity: Some(activity),
            needs: None,
            housed: None,
        });
        match id {
            MAIN => Whose::Session {
                sid: MAIN.into(),
                title: "甲会话".into(),
                live: l,
            },
            SUB => Whose::Subagent {
                parent: MAIN.into(),
                parent_title: "甲会话".into(),
                live: l,
            },
            _ => Whose::Unknown,
        }
    }
}

type Rec = (String, String, String, Returned);

/// 投一次：`put` 的结局由判据给；交回回包 · 投了哪几条 · 记了哪几条。
fn run_with(
    doc: &PlanRead,
    args: Value,
    put: &dyn Fn(&SessionQueuePutReq) -> Result<QueuePut, Said>,
) -> (Out, Vec<SessionQueuePutReq>, Vec<Rec>) {
    let sent = RefCell::new(Vec::new());
    let kept = RefCell::new(Vec::new());
    let on_put = |r: &SessionQueuePutReq| {
        sent.borrow_mut().push(r.clone());
        put(r)
    };
    let record = |ws: &str, sl: &str, id: &str, r: Returned| {
        kept.borrow_mut().push((ws.into(), sl.into(), id.into(), r));
        Ok(())
    };
    let req: PlanReturnReq = serde_json::from_value(args).expect("入参解得出");
    let out = return_with(&req, doc, &on_put, &record, 42).map(|r| as_json(&r));
    (out, sent.into_inner(), kept.into_inner())
}

fn queued(_: &SessionQueuePutReq) -> Result<QueuePut, Said> {
    Ok(QueuePut {
        outcome: QueuePutOutcome::Queued,
        seq: Some(1),
        said: String::new(),
    })
}

fn run(doc: &PlanRead, args: Value) -> (Out, Vec<SessionQueuePutReq>, Vec<Rec>) {
    run_with(doc, args, &queued)
}

fn args(id: &str) -> Value {
    json!({"workspace": "/w", "slice": "alpha", "id": id, "text": "单位写错了", "client": "monitor", "key": "k-1"})
}

/// 带键：投进队的 id 由界面开框时铸的 `key` 来，跟此刻的钟无关；同 `key` 再交，输入队认出同一条（`Seen`）⇒ 不再投；
/// 那一格还没记给这条会话的「已退回」⇒ 补记（前一趟写到一半），已记过 ⇒ 不再记。
#[test]
fn the_queue_id_comes_from_the_key_and_a_seen_put_records_only_what_is_missing() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let req: PlanReturnReq = serde_json::from_value(args(&cell())).unwrap();
    let ids = RefCell::new(Vec::new());
    let put = |r: &SessionQueuePutReq| {
        ids.borrow_mut().push(r.id.clone());
        queued(r)
    };
    let record = |_: &str, _: &str, _: &str, _: Returned| Ok(());
    return_with(&req, &doc, &put, &record, 42).unwrap();
    return_with(&req, &doc, &put, &record, 9_000).unwrap();
    assert_eq!(
        ids.into_inner(),
        vec!["plan-k-1".to_string(), "plan-k-1".to_string()],
        "两个时刻交同一个 key ⇒ 同一个 id"
    );
    let seen = |_: &SessionQueuePutReq| {
        Ok(QueuePut {
            outcome: QueuePutOutcome::Seen,
            seq: None,
            said: "已送进".to_string(),
        })
    };
    // 前一趟投进了、记「已退回」那一下没成（io · 进程没了）：那一格没有记给这条会话的退回 ⇒ 重放补记一条，不再投一遍。
    let (out, sent, kept) = run_with(&doc, args(&cell()), &seen);
    let out = out.unwrap();
    assert_eq!(out["result"], "queued");
    assert_eq!(out["said"], "已送进", "重放照实说那一条此刻的样子");
    assert_eq!(sent.len(), 1, "只问了队一次，队说见过");
    assert_eq!(kept.len(), 1, "缺的那一条「已退回」补记上");
    assert_eq!(
        (kept[0].2.as_str(), kept[0].3.to.as_str()),
        (cell().as_str(), MAIN)
    );
    // 已记过给这条会话的退回 ⇒ 重放不再记。
    let mut done = doc.clone();
    let c = done.slices[0]
        .cells
        .iter_mut()
        .find(|c| c.id == cell())
        .unwrap();
    let who = c.owner.clone().expect("夹具里这一格有接手");
    c.returned = Some(cmd_wire::plan::PlanReturned {
        at: 41,
        at_text: None,
        to: Some(who),
        state: "returned".to_string(),
        by: None,
        child: None,
    });
    let (out, _, kept) = run_with(&done, args(&cell()), &seen);
    assert_eq!(out.unwrap()["result"], "queued");
    assert!(kept.is_empty(), "已记过 ⇒ 不再记一条「已退回」");
}

#[test]
fn the_key_is_required_and_shaped() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let mut a = args(&cell());
    a.as_object_mut().unwrap().remove("key");
    assert!(
        serde_json::from_value::<PlanReturnReq>(a).is_err(),
        "缺 key ⇒ 解入参就拒"
    );
    for bad in [
        String::new(),
        "a b".to_string(),
        "x/y".to_string(),
        "k".repeat(65),
    ] {
        let mut a = args(&cell());
        a["key"] = json!(bad);
        let (out, sent, kept) = run(&doc, a);
        assert_eq!(
            out.unwrap_err().code.as_deref(),
            Some("bad_args"),
            "{bad:?}"
        );
        assert!(sent.is_empty() && kept.is_empty());
    }
    let mut a = args(&cell());
    a["key"] = json!(format!("{}_-9", "k".repeat(61)));
    assert!(
        run(&doc, a).0.is_ok(),
        "64 位正好，字母 · 数字 · `_` · `-` 都许"
    );
}

#[test]
fn a_working_owner_gets_the_line_queued_and_the_return_is_kept() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let (out, sent, kept) = run(&doc, args(&cell()));
    let out = out.unwrap();
    assert_eq!(out["result"], "queued");
    assert_eq!(out["line"], format!("人 · {} 乙的一半：单位写错了", cell()));
    assert_eq!(out["to"]["kind"], "subagent");
    // 子 agent 接手 ⇒ 投给它的父会话；发自自报的那一端；id 是界面铸的 key。
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(
        (
            p.sid.as_str(),
            p.text.as_str(),
            p.end.as_str(),
            p.id.as_str()
        ),
        (
            MAIN,
            format!("人 · {} 乙的一半：单位写错了", cell()).as_str(),
            "monitor",
            "plan-k-1"
        )
    );
    assert!(p.machine.is_local() && p.attachments.is_empty());
    assert_eq!(kept.len(), 1);
    let (ws, sl, id, r) = &kept[0];
    assert_eq!(
        (ws.as_str(), sl.as_str(), id.as_str()),
        ("/w", "alpha", cell().as_str())
    );
    assert_eq!(
        (r.at, r.to.as_str(), r.result.as_str()),
        (42, MAIN, "queued")
    );
    assert!(r.children.is_empty());
    let at = &doc.slices[0].cells[7];
    assert_eq!(at.id, cell());
    assert_eq!(r.body, backend_plan::needs::body_digest(at.body.as_deref()));
}

/// 在等人（批准 · 回答）也照投：投递等它答完再送，这里不拒。投不进去（队满 · 读不出）⇒ 那个码照回、不记退回。
#[test]
fn an_owner_waiting_for_you_is_queued_and_a_failed_put_keeps_nothing() {
    let doc = doc_with(&live(crate::agents::SessionActivity::NeedsYou));
    let (out, sent, kept) = run(&doc, args("A2"));
    assert_eq!(out.unwrap()["result"], "queued");
    assert_eq!((sent.len(), kept.len()), (1, 1));
    assert_eq!(kept[0].3.children, cells());
    let full = |_: &SessionQueuePutReq| {
        Err(crate::common::said::Said::new(
            "queue_full",
            "满了".to_string(),
        ))
    };
    let (out, _, kept) = run_with(&doc, args("A2"), &full);
    assert_eq!(out.unwrap_err().code.as_deref(), Some("queue_full"));
    assert!(kept.is_empty());
}

#[test]
fn an_ended_or_unknown_owner_only_gets_a_line_to_copy() {
    let doc = doc_with(&ended);
    // A1 归主会话（已结束）；A2 归子 agent（这张表里认不出）。
    let (out, sent, kept) = run(&doc, args("A1"));
    let out = out.unwrap();
    assert_eq!(out["result"], "copy");
    assert_eq!(out["why"], "ended");
    assert_eq!(out["line"], "人 · A1 甲功能：单位写错了");
    let (out2, sent2, _) = run(&doc, args("A2"));
    let out2 = out2.unwrap();
    assert_eq!(out2["result"], "copy");
    assert_eq!(out2["why"], "unknown");
    assert!(sent.is_empty() && sent2.is_empty() && kept.is_empty());
}

#[test]
fn the_signer_is_a_target_only_when_pb_gives_one() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    // beta 的 B1：没人接着，pb 给的 signer 是 null ⇒ 没有这一项。
    let mut a = args("B1");
    a["slice"] = json!("beta");
    a["to"] = json!("signer");
    let (out, _, _) = run(&doc, a.clone());
    assert_eq!(out.unwrap_err().code.as_deref(), Some("no_target"));
    // 这一格的元数据写在 A2 那个权力范围 ⇒ signer 是它的负责人（子 agent）⇒ 投给它的父会话。
    let mut b = args(&cell());
    b["to"] = json!("signer");
    let (out, sent, _) = run(&doc, b);
    assert_eq!(out.unwrap()["to"]["id"], SUB);
    assert_eq!(sent[0].sid.as_str(), MAIN);
    a["to"] = json!("boss");
    assert_eq!(
        run(&doc, a).0.unwrap_err().code.as_deref(),
        Some("bad_args")
    );
}

#[test]
fn bad_shapes_and_missing_cells_are_errors() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let mut a = args(&cell());
    a["text"] = json!("   ");
    assert_eq!(
        run(&doc, a).0.unwrap_err().code.as_deref(),
        Some("bad_args")
    );
    assert_eq!(
        run(&doc, args("Z9")).0.unwrap_err().code.as_deref(),
        Some("no_such_cell")
    );
    let mut a = args(&cell());
    a["slice"] = json!("beta");
    assert_eq!(
        run(&doc, a).0.unwrap_err().code.as_deref(),
        Some("no_such_cell")
    );
    let mut a = args(&cell());
    a["seen_screen"] = json!("abc");
    assert!(
        serde_json::from_value::<PlanReturnReq>(a).is_err(),
        "看见的那一屏不再是入参"
    );
}

/// project 在 pb 里可寻址（`pb see project`）⇒ 退回它 ＝ 投给 project 的负责人；那一行与普通格同一处拼，标题是仓库名；
/// 记下的子格是顶层那几格（落地看顶层多出新的一格）。project 谁都签不了 ⇒ 没有「签它的」那一项。
#[test]
fn the_top_block_is_addressed_as_project_and_goes_to_its_owner() {
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let (out, sent, kept) = run(&doc, args("project"));
    let out = out.unwrap();
    assert_eq!(out["result"], "queued");
    assert_eq!(out["line"], "人 · project alpha：单位写错了");
    assert_eq!(out["to"]["kind"], "session");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].sid.as_str(), MAIN);
    assert_eq!(sent[0].text, "人 · project alpha：单位写错了");
    let (_, sl, id, r) = &kept[0];
    assert_eq!((sl.as_str(), id.as_str()), ("alpha", "project"));
    assert_eq!(
        r.children,
        ["A1", "A2", "A3", "A4", "A5", "A6", "A7"].map(String::from)
    );
    let mut a = args("project");
    a["to"] = json!("signer");
    assert_eq!(
        run(&doc, a).0.unwrap_err().code.as_deref(),
        Some("no_target")
    );
}

fn ended(id: &str) -> Whose {
    match id {
        MAIN => Whose::Session {
            sid: MAIN.into(),
            title: "甲会话".into(),
            live: None,
        },
        _ => Whose::Unknown,
    }
}

/// 接手的会话已结束、人点了恢复（`resume: true`）⇒ 照投（投递那一下按记下的号恢复它、这一行当第一句）；记一条退回。
/// 认不出的接手点了恢复也只给复制。
#[test]
fn an_ended_owner_is_queued_when_asked_to_resume() {
    let doc = doc_with(&ended);
    let mut a = args("A1");
    a["resume"] = json!(true);
    let (out, sent, kept) = run(&doc, a);
    let out = out.unwrap();
    assert_eq!(out["result"], "queued");
    assert_eq!(out["to"]["sid"], MAIN);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].text, "人 · A1 甲功能：单位写错了");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].3.to, MAIN);
    let mut a = args("A2");
    a["resume"] = json!(true);
    let (out, sent, _) = run(&doc, a);
    assert_eq!(out.unwrap()["result"], "copy");
    assert!(sent.is_empty());
}

// ── 经结局簿（带键）──────────────────────────────────────────────────────────────

/// 沙箱数据目录里的写句柄。
fn sandbox(tag: &str) -> crate::platform::fs::Own {
    let at = test_home::scratch(tag).display().to_string();
    crate::platform::fs::Own::issue_with(&move |k| (k == "CCM_DATA_DIR").then(|| at.clone()))
}

/// 经结局簿跑一趟：投 · 记照注入（`put` 回什么、`record` 成不成由判据给），交回回包与这一趟投了几条 · 记了几条。
fn booked(
    own: &crate::platform::fs::Own,
    doc: &PlanRead,
    args: Value,
    put: &dyn Fn(&SessionQueuePutReq) -> Result<QueuePut, Said>,
    record_ok: bool,
) -> (Out, usize, usize) {
    let (sent, kept) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
    let req: PlanReturnReq = serde_json::from_value(args).expect("入参解得出");
    let out = through_book(own, &req, 1_000, |moved| {
        let on_put = |r: &SessionQueuePutReq| {
            sent.set(sent.get() + 1);
            let got = put(r);
            moved.set(moved.get() || got.is_ok());
            got
        };
        let record = |_: &str, _: &str, _: &str, _: Returned| {
            kept.set(kept.get() + 1);
            if record_ok {
                Ok(())
            } else {
                Err(Said::new("io_failed", "盘满了"))
            }
        };
        return_with(&req, doc, &on_put, &record, 42)
    })
    .map(|r| as_json(&r));
    (out, sent.get(), kept.get())
}

/// 头一回排进队 ⇒ 记下结局；同 `key` 同入参再交 ⇒ 原样那份、那一句说已处理过，不投 · 不记。
#[test]
fn a_queued_return_is_kept_in_the_book_and_replayed_without_a_second_put() {
    let o = sandbox("plan-return-book");
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let (out, sent, kept) = booked(&o, &doc, args(&cell()), &queued, true);
    assert_eq!(out.unwrap()["result"], "queued");
    assert_eq!((sent, kept), (1, 1));
    let (out, sent, kept) = booked(&o, &doc, args(&cell()), &queued, true);
    let out = out.unwrap();
    assert_eq!(out["result"], "queued");
    assert_eq!(out["said"], crate::wire::outcome::replayed());
    assert_eq!((sent, kept), (0, 0), "重放不再投、不再记");
}

/// 只给复制的不留结局：同 `key` 带上恢复再交照新的一趟投。投就没成 ⇒ 不留结局、再交照新的一趟。
#[test]
fn a_copy_or_a_failed_put_leaves_no_outcome() {
    let o = sandbox("plan-return-copy");
    let doc = doc_with(&ended);
    let (out, sent, _) = booked(&o, &doc, args("A1"), &queued, true);
    assert_eq!(out.unwrap()["result"], "copy");
    assert_eq!(sent, 0);
    let mut a = args("A1");
    a["resume"] = json!(true);
    // 带上恢复是另一份入参：同 `key` 照新的一趟（只给复制那一趟没留结局）。
    let (out, sent, kept) = booked(&o, &doc, a, &queued, true);
    assert_eq!(out.unwrap()["result"], "queued");
    assert_eq!((sent, kept), (1, 1));
    let full = |_: &SessionQueuePutReq| Err(Said::new("queue_full", "满了"));
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let mut a = args(&cell());
    a["key"] = json!("k-full");
    let (out, _, kept) = booked(&o, &doc, a.clone(), &full, true);
    assert_eq!(out.unwrap_err().code.as_deref(), Some("queue_full"));
    assert_eq!(kept, 0);
    let (out, sent, _) = booked(&o, &doc, a, &queued, true);
    assert_eq!((out.unwrap()["result"].clone(), sent), (json!("queued"), 1));
}

/// 投进了、记退回那一下没成 ⇒ 那一格断在半路；再交照新的一趟跑（队说 `Seen` ⇒ 不再投、补记退回）、记下结局，之后是重放。
#[test]
fn a_return_cut_after_the_put_runs_again_and_records_what_is_missing() {
    let o = sandbox("plan-return-cut");
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    let (out, sent, _) = booked(&o, &doc, args(&cell()), &queued, false);
    assert_eq!(out.unwrap_err().code.as_deref(), Some("io_failed"));
    assert_eq!(sent, 1);
    let seen = |_: &SessionQueuePutReq| {
        Ok(QueuePut {
            outcome: QueuePutOutcome::Seen,
            seq: None,
            said: "已送进".to_string(),
        })
    };
    let (out, sent, kept) = booked(&o, &doc, args(&cell()), &seen, true);
    assert_eq!(out.unwrap()["result"], "queued");
    assert_eq!(
        (sent, kept),
        (1, 1),
        "断在半路 ⇒ 照新的一趟：队认出同一条、补记退回"
    );
    let (out, sent, kept) = booked(&o, &doc, args(&cell()), &seen, true);
    assert_eq!(out.unwrap()["said"], crate::wire::outcome::replayed());
    assert_eq!((sent, kept), (0, 0));
}

/// 同 `key` 换了原话 ⇒ `id_reused`，一条不投不记。
#[test]
fn the_same_key_with_other_words_is_refused() {
    let o = sandbox("plan-return-reused");
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    booked(&o, &doc, args(&cell()), &queued, true).0.unwrap();
    let mut a = args(&cell());
    a["text"] = json!("改了框里的字");
    let (out, sent, kept) = booked(&o, &doc, a, &queued, true);
    assert_eq!(out.unwrap_err().code.as_deref(), Some("id_reused"));
    assert_eq!((sent, kept), (0, 0));
}

/// 断在半路之后格的标题改了：拼好的那一行跟头一趟不同，输入队按 `plan-{key}` 说编号已用过（`id_reused`）⇒ 那一条头一趟已投进，
/// 当作已见过：不再投、补记退回、记下结局（不卡在 `id_reused` 上补记不上）。
#[test]
fn a_rerun_whose_line_changed_still_records_the_return() {
    let o = sandbox("plan-return-retitled");
    let doc = doc_with(&live(crate::agents::SessionActivity::Working));
    booked(&o, &doc, args(&cell()), &queued, false)
        .0
        .unwrap_err();
    let reused = |_: &SessionQueuePutReq| Err(Said::new("id_reused", "编号已用过"));
    let (out, sent, kept) = booked(&o, &doc, args(&cell()), &reused, true);
    assert_eq!(out.unwrap()["result"], "queued");
    assert_eq!((sent, kept), (1, 1), "队说编号已用过 ⇒ 当已投进、补记退回");
    let (out, sent, _) = booked(&o, &doc, args(&cell()), &queued, true);
    assert_eq!(out.unwrap()["said"], crate::wire::outcome::replayed());
    assert_eq!(sent, 0);
}
