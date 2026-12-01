//! 会话输入队：序号由主人发、不看发件端的钟 · 同 id 只入队一次 · 重启序号接着数 ·
//! 撤 · 会话结束标未送达 · 读不出来不覆盖。
//!
//! ⚠ 家目录一律是临时目录（`Own::issue_at`），真 `~/.cc-monitor/` 一个字节都不碰。

use super::*;
use cmd_wire::sessions::record::queue::{QueuePutOutcome as O, QueueState as S};
use cmd_wire::{Machine, Sid};

fn home(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ccm-squeue-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn own(h: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(h)
}

const SID: &str = "s1";

fn sid() -> Sid {
    SID.parse().unwrap()
}

fn req(id: &str, end: &str) -> SessionQueuePutReq {
    SessionQueuePutReq {
        machine: Machine::local(),
        sid: sid(),
        id: id.to_string(),
        end: end.to_string(),
        text: format!("text of {id}"),
        attachments: Vec::new(),
        rewind: None,
    }
}

fn ids(q: &QueueList) -> Vec<(&str, Option<u64>, S)> {
    q.items
        .iter()
        .map(|i| (i.id.as_str(), i.seq, i.state))
        .collect()
}

/// 排在最前、还没送的那一条（[`due`] 的那一格）。
fn next_due(
    o: &Own,
    sid: &str,
    now_ms: i64,
) -> Result<Option<QueueItem>, crate::common::said::Said> {
    due(o, sid, now_ms).map(|d| d.item)
}

const T0: i64 = 1_800_000_000_000;

/// 一条走完：投递交出去 · 送进终端 · 记录里认出 ⇒ 离队进 `sent`（不在排着 ⇒ `false`）。
fn through(o: &Own, sid: &str, id: &str) -> Result<bool, crate::common::said::Said> {
    with_book(o, sid, |b| {
        let text = match b.items.iter().find(|e| e.id == id) {
            Some(e) => e.text.clone(),
            None => return Ok(false),
        };
        Ok(b.take(id, T0) && b.handed(id) && b.heard(&text, T0))
    })
}

/// 投递交出去、送进终端（`at` 那一刻认定要送），还没在记录里认出。
fn hand(o: &Own, id: &str, at: i64) {
    assert!(take(o, SID, id, at).unwrap(), "排着的交得出来");
    assert!(handed(o, SID, id).unwrap(), "送进终端 ⇒ 标已送进");
}

fn put_text(o: &Own, id: &str, text: &str, now: i64) {
    let mut r = req(id, "desk");
    r.text = text.to_string();
    put(o, &r, now).unwrap();
}

#[test]
fn the_owner_numbers_in_arrival_order_with_its_own_clock() {
    let o = own(&home("skew"));
    // 入参不带发件端的几点：两台的钟歪多少都进不来，主人只照到达先后发号。
    let a = put(&o, &req("a", "deskA"), T0).unwrap();
    let b = put(&o, &req("b", "deskB"), T0 + 1).unwrap();
    assert_eq!((a.outcome, a.seq), (O::Queued, Some(1)));
    assert_eq!((b.outcome, b.seq), (O::Queued, Some(2)));
    let due = next_due(&o, &sid(), T0 + 2).unwrap().expect("有一条可送");
    assert_eq!(due.id, "a", "先送先到的那一条");
}

#[test]
fn same_id_twice_enters_once() {
    let o = own(&home("dup"));
    put(&o, &req("a", "phone"), T0).unwrap();
    let again = put(&o, &req("a", "phone"), T0 + 5).unwrap();
    assert_eq!((again.outcome, again.seq), (O::Seen, Some(1)));
    let q = read(&o, &sid(), T0 + 6).unwrap();
    assert_eq!(ids(&q), vec![("a", Some(1), S::Queued)]);
    // 送掉之后再重发：仍认得，不复活。
    assert!(through(&o, &sid(), "a").unwrap());
    let late = put(&o, &req("a", "phone"), T0 + 7).unwrap();
    assert_eq!((late.outcome, late.seq), (O::Seen, None));
    assert!(read(&o, &sid(), T0 + 8).unwrap().items.is_empty());
}

/// ★ 发件端不交自己数的序号：入参里带 `n` ⇒ 解不出；同一端先后到的照到达先后排、当场发序号。
#[test]
fn the_owner_orders_by_arrival_and_the_sender_sends_no_number() {
    let with_n = serde_json::json!({
        "machine": "<local>", "sid": SID, "id": "p1", "end": "phone", "n": 1, "text": "hi"
    });
    assert!(
        serde_json::from_value::<SessionQueuePutReq>(with_n).is_err(),
        "带 n ⇒ 解不出"
    );
    let o = own(&home("arrival"));
    put(&o, &req("p3", "phone"), T0).unwrap();
    let p2 = put(&o, &req("p2", "phone"), T0 + 1).unwrap();
    assert_eq!((p2.outcome, p2.seq), (O::Queued, Some(2)));
    assert_eq!(
        ids(&read(&o, &sid(), T0 + 2).unwrap()),
        vec![("p3", Some(1), S::Queued), ("p2", Some(2), S::Queued)]
    );
}

#[test]
fn sequence_survives_a_restart() {
    let h = home("restart");
    put(&own(&h), &req("a", "desk"), T0).unwrap();
    put(&own(&h), &req("b", "desk"), T0).unwrap();
    assert!(through(&own(&h), &sid(), "a").unwrap());
    assert!(through(&own(&h), &sid(), "b").unwrap());
    // 换一个进程（重新从盘上读）：接着数，不从 1 重来。
    let c = put(&own(&h), &req("c", "desk"), T0).unwrap();
    assert_eq!(c.seq, Some(3));
}

#[test]
fn cancel_only_takes_what_is_not_delivered() {
    let o = own(&home("cancel"));
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("b", "desk"), T0).unwrap();
    put(&o, &req("h", "phone"), T0).unwrap();
    let c = cancel(&o, &sid(), "a", T0 + 1).unwrap();
    assert!(c.cancelled);
    assert_eq!(
        ids(&c.queue),
        vec![("b", Some(2), S::Queued), ("h", Some(3), S::Queued)]
    );
    assert!(cancel(&o, &sid(), "h", T0 + 2).unwrap().cancelled);
    assert!(through(&o, &sid(), "b").unwrap());
    let gone = cancel(&o, &sid(), "b", T0 + 3).unwrap();
    assert!(!gone.cancelled, "送过的撤不了");
    assert_eq!(gone.said, copy_text("beQueue.cancel.sent", &[]));
    let unseen = cancel(&o, &sid(), "nope", T0 + 3).unwrap();
    assert!(unseen.cancelled, "没见过的记作撤过（先撤后到不再送）");
    assert_eq!(unseen.said, copy_text("beQueue.cancel.done", &[]));
    // 撤掉的 id 重发不复活。
    let again = put(&o, &req("a", "desk"), T0 + 4).unwrap();
    assert_eq!(again.outcome, O::Seen);
    assert!(read(&o, &sid(), T0 + 5).unwrap().items.is_empty());
}

#[test]
fn session_end_marks_whatever_is_left_undelivered() {
    let o = own(&home("end"));
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("h", "phone"), T0 + 1).unwrap();
    let q = end(&o, &sid(), T0 + 2).unwrap();
    assert_eq!(
        ids(&q),
        vec![
            ("a", Some(1), S::Undelivered),
            ("h", Some(2), S::Undelivered)
        ],
        "没送的都标未送达、留给发件人看"
    );
    assert!(
        next_due(&o, &sid(), T0 + 3).unwrap().is_none(),
        "未送达的不再投递"
    );
    assert!(
        cancel(&o, &sid(), "a", T0 + 4).unwrap().cancelled,
        "撤掉才消失"
    );
}

/// ★ 盘上没存原因的未送达（这一格加进来之前标的那一形）不画空：照实说原因未留存（同手机待发那一形一把键）。
#[test]
fn an_undelivered_line_without_a_stored_reason_says_so_not_blank() {
    let h = home("no-why");
    let o = own(&h);
    put(&o, &req("a", "desk"), T0).unwrap();
    assert!(give_up(&o, SID, "a", "附件已不在".into()).unwrap());
    let file = h.join(DIR_REL).join(format!("{SID}.json"));
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let items = v["items"].as_array_mut().expect("items 一格");
    assert!(
        items[0].as_object_mut().unwrap().remove("why").is_some(),
        "夹具没摘到原因那一格：{items:?}"
    );
    std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
    let l = read(&o, &sid(), T0 + 1).unwrap();
    assert_eq!(l.items[0].state, S::Undelivered);
    let want = copy_core::copy_text("beQueue.said.noWhy", &[]);
    assert!(!want.contains('〔'), "键不在文案表里：{want}");
    assert_eq!(l.items[0].said, want, "没存原因的那一条画成了空");
}

/// ★ 会话结束标的未送达，每一条都说会话已结束（不是笼统的兜底那一句）。
#[test]
fn session_end_says_the_session_ended_on_every_line() {
    let o = own(&home("end-said"));
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("h", "phone"), T0 + 1).unwrap();
    let q = end(&o, &sid(), T0 + 2).unwrap();
    let want = copy_core::copy_text("beQueue.said.ended", &[]);
    assert!(!want.contains('〔'), "键不在文案表里：{want}");
    assert_eq!(
        q.items.iter().map(|i| i.said.as_str()).collect::<Vec<_>>(),
        vec![want.as_str(), want.as_str()]
    );
}

#[test]
fn next_due_is_the_lowest_sequence_still_queued() {
    let o = own(&home("due"));
    assert!(next_due(&o, &sid(), T0).unwrap().is_none());
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("b", "desk"), T0).unwrap();
    assert_eq!(next_due(&o, &sid(), T0).unwrap().unwrap().id, "a");
    assert!(through(&o, &sid(), "a").unwrap());
    assert_eq!(next_due(&o, &sid(), T0).unwrap().unwrap().id, "b");
    assert!(!through(&o, &sid(), "a").unwrap(), "送过的再报一次不算");
}

#[test]
fn queues_are_per_session_and_land_in_the_declared_place() {
    let h = home("place");
    let o = own(&h);
    put(&o, &req("a", "desk"), T0).unwrap();
    let mut other = req("x", "desk");
    other.sid = "s2".parse().unwrap();
    assert_eq!(
        put(&o, &other, T0).unwrap().seq,
        Some(1),
        "另一条会话自己数"
    );
    let file = h.join(DIR_REL).join(format!("{SID}.json"));
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        v["version"],
        serde_json::json!(DOC.version()),
        "顶层整数版本"
    );
    assert_eq!(v["nextSeq"], serde_json::json!(2));
}

#[test]
fn an_unreadable_queue_is_reported_and_left_untouched() {
    let h = home("bad");
    let dir = h.join(DIR_REL);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{SID}.json"));
    std::fs::write(&file, b"{not json").unwrap();
    let o = own(&h);
    let e = put(&o, &req("a", "desk"), T0).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("queue_unreadable"));
    assert_eq!(std::fs::read(&file).unwrap(), b"{not json", "不覆盖");
    // 更新的版本也不覆盖。
    std::fs::write(&file, format!("{{\"version\":{}}}", DOC.version() + 1)).unwrap();
    assert_eq!(
        read(&o, &sid(), T0).unwrap_err().code.as_deref(),
        Some("queue_unreadable")
    );
}

#[test]
fn a_full_queue_refuses_the_next_one() {
    let o = own(&home("full"));
    for i in 0..ITEMS_MAX {
        put(&o, &req(&format!("m{i}"), "desk"), T0).unwrap();
    }
    let e = put(&o, &req("over", "desk"), T0).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("queue_full"));
}

#[test]
fn the_delivery_side_lists_queues_and_names_touched_ones() {
    let h = home("list");
    let o = own(&h);
    assert!(sids(&o).is_empty(), "队目录还没有 ⇒ 空");
    put(&o, &req("a", "desk"), T0).unwrap();
    let dir = h.join(DIR_REL);
    std::fs::write(dir.join("not a sid.json"), b"{}").unwrap();
    assert_eq!(sids(&o), vec![SID.to_string()], "只认 `<sid>.json`");
    let paths = [
        dir.join(format!("{SID}.json")),
        dir.join(format!("{SID}.json")),
        dir.join(format!(".{SID}.json.tmp")),
        dir.join("not a sid.json"),
        h.join("s2.json"),
    ];
    assert_eq!(
        sids_touched(paths.iter().map(|p| p.as_path()), &dir),
        vec![SID.to_string()],
        "批内去重；旁名 · 别的目录不算"
    );
}

#[test]
fn a_refused_line_is_kept_as_undelivered() {
    let o = own(&home("giveup"));
    put(&o, &req("a", "desk"), T0).unwrap();
    assert!(give_up(&o, SID, "a", "附件已不在".into()).unwrap());
    assert!(
        !give_up(&o, SID, "a", "又一句".into()).unwrap(),
        "不在排着 ⇒ 不动"
    );
    let l = read(&o, &sid(), T0).unwrap();
    assert_eq!(ids(&l), vec![("a", Some(1), S::Undelivered)]);
    assert_eq!(l.items[0].said, "附件已不在", "投递交的那一句原样进名单");
}

/// 附件编号随那一条落盘、名单与投递口原样交出；送掉的 id 进名单的 `sent`（发件端据它标「已送进」），撤掉的不进；
/// `sent` 只留最近 [`SENT_KEEP`] 个。
#[test]
fn attachments_ride_with_the_line_and_sent_ids_are_listed() {
    let o = own(&home("sent"));
    let mut a = req("a", "desk");
    a.attachments = vec!["1027-1200-a3f2".into()];
    put(&o, &a, T0).unwrap();
    put(&o, &req("b", "desk"), T0).unwrap();
    let l = read(&o, SID, T0).unwrap();
    assert_eq!(l.items[0].attachments, ["1027-1200-a3f2"]);
    assert!(l.sent.is_empty());
    assert_eq!(
        next_due(&o, SID, T0).unwrap().map(|i| i.attachments),
        Some(vec!["1027-1200-a3f2".to_string()])
    );
    assert!(through(&o, SID, "a").unwrap());
    cancel(&o, SID, "b", T0).unwrap();
    let l = read(&o, SID, T0).unwrap();
    assert_eq!((l.items.len(), l.sent.clone()), (0, vec!["a".to_string()]));
    // 重投收过的编号：回执那一句照那条此刻的样子写（送进去了 · 撤了）。
    let again = |id: &str| put(&o, &req(id, "desk"), T0).unwrap();
    assert_eq!(
        (again("a").outcome, again("a").said),
        (O::Seen, copy_text("beQueue.said.sent", &[]))
    );
    assert_eq!(again("b").said, copy_text("reason.op.cancelled", &[]));
    for i in 0..SENT_KEEP + 3 {
        let id = format!("m{i}");
        put(&o, &req(&id, "desk"), T0).unwrap();
        assert!(through(&o, SID, &id).unwrap());
    }
    let sent = read(&o, SID, T0).unwrap().sent;
    assert_eq!(sent.len(), SENT_KEEP);
    assert_eq!(
        sent.last().map(String::as_str),
        Some(format!("m{}", SENT_KEEP + 2).as_str())
    );
}

/// ★ 名单里每一条带会话那台写好的那一句，说在等什么、不说第几、不分哪一端投的：排着 ⇒「发送中 · 等确认」；
/// 那台屏上开着批准 · 问答框（投递线程记下的 [`mark_box`]）⇒ 排着的那几条「需手动 · 答完再送」；框答完 ⇒ 换回来。
/// 回执那一句同名单那一句。
#[test]
fn each_item_says_what_it_waits_for_not_its_place() {
    let o = own(&home("words"));
    let a = put(&o, &req("a", "mobile"), T0).unwrap();
    put(&o, &req("b", "cc-bus"), T0 + 1).unwrap();
    put(&o, &req("c", "monitor"), T0 + 2).unwrap();
    let said = |q: &QueueList| -> Vec<String> { q.items.iter().map(|i| i.said.clone()).collect() };
    let confirming = copy_text("beQueue.said.confirming", &[]);
    let wait_box = copy_text("beQueue.said.waitBox", &[]);
    assert_eq!(a.said, confirming, "回执那一句同名单");
    assert_eq!(
        said(&read(&o, &sid(), T0 + 3).unwrap()),
        vec![confirming.clone(), confirming.clone(), confirming.clone()]
    );
    assert!(mark_box(&o, SID, true).unwrap(), "开框那一下写盘");
    assert!(!mark_box(&o, SID, true).unwrap(), "没变不写");
    assert_eq!(
        said(&read(&o, &sid(), T0 + 4).unwrap()),
        vec![wait_box.clone(), wait_box.clone(), wait_box.clone()],
        "排着的等框答完（cc-bus 投的同一句）"
    );
    assert_eq!(
        put(&o, &req("d", "monitor"), T0 + 5).unwrap().said,
        wait_box,
        "开框时投的一句，回执就说等框"
    );
    assert!(mark_box(&o, SID, false).unwrap());
    assert!(said(&read(&o, &sid(), T0 + 6).unwrap())
        .iter()
        .all(|s| *s == confirming));
}

/// 排队那一句（状态行 `queue` 那一格，会话那台写）：排着的合计 N 条；未送达的不算；一条都没在等 ⇒ 没有。
#[test]
fn the_waiting_line_counts_queued_but_not_undelivered() {
    let o = own(&home("waiting"));
    let waiting = |n: usize| Some(copy_text("beQueue.said.waiting", &[("n", &n.to_string())]));
    assert_eq!(waiting_said(&o, SID, T0), None, "空队 ⇒ 没有");
    put(&o, &req("a", "mobile"), T0).unwrap();
    put(&o, &req("h", "deskA"), T0 + 1).unwrap();
    assert_eq!(waiting_said(&o, SID, T0 + 2), waiting(2), "排着 2");
    end(&o, SID, T0 + 3).unwrap();
    assert_eq!(
        waiting_said(&o, SID, T0 + 4),
        None,
        "会话结束标未送达 ⇒ 不算在等"
    );
}

/// 托管终端的沙箱：数据目录（`hosts/`）与家目录（队）分开，都在判据的沙箱里。
fn host_own(tag: &str) -> Own {
    let root = test_home::sandbox_root().join(format!("ql-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data")).expect("建沙箱数据目录");
    std::fs::create_dir_all(root.join("home")).expect("建沙箱家目录");
    let d = root.join("data").to_string_lossy().into_owned();
    let h = root.join("home").to_string_lossy().into_owned();
    Own::issue_with(&move |k| match k {
        "CCM_DATA_DIR" => Some(d.clone()),
        "HOME" => Some(h.clone()),
        _ => None,
    })
}

/// ★ 托管终端排队那一句照会话那台的名单写：打标前投的两条，没打标 ⇒ 没有；打标之后现读 ⇒「排队 2 条」；撤一条 ⇒「排队 1 条」；撤完 ⇒ 没有。
#[test]
fn the_host_line_follows_the_owners_list_from_tag_to_empty() {
    use crate::host::managed::home::{Facts, Home};
    let o = host_own("follow");
    let id = "ql-follow";
    let home = Home::claim(&o, id).expect("占家");
    let mut facts = Facts {
        id: id.into(),
        name: id.into(),
        ..Facts::default()
    };
    home.write_facts(&facts).unwrap();
    let waiting = |n: usize| Some(copy_text("beQueue.said.waiting", &[("n", &n.to_string())]));
    let now = || crate::common::time::now_ms() as i64;
    put(&o, &req("a", "mobile"), now()).unwrap();
    put(&o, &req("b", "mobile"), now()).unwrap();
    assert_eq!(line_of_host(&o, id), None, "还没打标 ⇒ 没有");
    facts.sid = SID.into();
    home.write_facts(&facts).unwrap();
    assert_eq!(line_of_host(&o, id), waiting(2), "打标那一下现读");
    cancel(&o, SID, "a", now()).unwrap();
    assert_eq!(line_of_host(&o, id), waiting(1));
    cancel(&o, SID, "b", now()).unwrap();
    assert_eq!(line_of_host(&o, id), None, "撤完 ⇒ 没有");
    home.clear();
}

// ---------------------------------------------------------------- 已送进、等记录认出

/// ★ 送进终端之后名单照列、说已送进、`sent` 还没有它（消息不在两端之间消失一段）；记录里认出 ⇒ 名单没了、`sent` 有它。
#[test]
fn a_line_sent_into_the_terminal_stays_listed_until_the_record_shows_it() {
    let o = own(&home("handed"));
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("b", "desk"), T0).unwrap();
    hand(&o, "a", T0 + 1);
    let l = read(&o, SID, T0 + 2).unwrap();
    assert_eq!(
        ids(&l),
        vec![("a", Some(1), S::Handed), ("b", Some(2), S::Queued)],
        "已送进的照列、排在前头"
    );
    assert_eq!(l.items[0].said, copy_text("beQueue.said.handed", &[]));
    assert!(l.sent.is_empty(), "还没认出 ⇒ 不进 sent");
    assert_eq!(
        next_due(&o, SID, T0 + 2).unwrap().map(|i| i.id),
        Some("b".to_string()),
        "已送进的不再投递"
    );
    assert_eq!(
        waiting_said(&o, SID, T0 + 2),
        Some(copy_text("beQueue.said.waiting", &[("n", "1")])),
        "排队那一句不算已送进的"
    );
    assert!(heard(&o, SID, "text of a", T0 + 3).unwrap());
    let l = read(&o, SID, T0 + 4).unwrap();
    assert_eq!(ids(&l), vec![("b", Some(2), S::Queued)]);
    assert_eq!(l.sent, ["a"]);
}

/// ★ 认法：记录里那一句带前后空白 · 换行改写 · 拆块接起来 · 前头带附件引用 ⇒ 认得出；那一刻之前的同一句 · 别的话 · 只说了一半 ⇒ 不认。
#[test]
fn the_record_line_is_recognized_through_whitespace_and_splits_but_not_before_or_otherwise() {
    let o = own(&home("heard-how"));
    put_text(&o, "a", "  修一下\n第二行  ", T0);
    hand(&o, "a", T0 + 10);
    assert!(
        !heard(&o, SID, "修一下 第二行", T0 + 9).unwrap(),
        "送进那一刻之前的同一句不认"
    );
    assert!(
        !heard(&o, SID, "别的话", T0 + 20).unwrap(),
        "不是那一句不认"
    );
    assert!(
        !heard(&o, SID, "修一下", T0 + 20).unwrap(),
        "只对上一半不认"
    );
    assert!(
        heard(&o, SID, "\n修一下\r\n\n第\t二行 \n", T0 + 20).unwrap(),
        "空白改写 · 拆块接起来认得出"
    );
    let mut b = req("b", "desk");
    b.text = "看图".into();
    b.attachments = vec!["1027-1200-a3f2".into()];
    put(&o, &b, T0).unwrap();
    hand(&o, "b", T0 + 30);
    assert!(
        heard(&o, SID, "@/tmp/1027-1200-a3f2.png 看图", T0 + 31).unwrap(),
        "前头带附件引用认得出"
    );
    put_text(&o, "c", "/compact", T0);
    hand(&o, "c", T0 + 40);
    assert!(
        heard(&o, SID, "/compact 留住要点", T0 + 41).unwrap(),
        "斜杠命令写成 /名 参数"
    );
    assert_eq!(read(&o, SID, T0 + 50).unwrap().sent, ["a", "b", "c"]);
}

/// ★ 短句不被之后含它的长话认掉：短于 `WHOLE_BELOW` 的那一句要整句相等（带附件的许引用在前）；长句并在别的话里照认。
#[test]
fn a_short_line_is_taken_only_by_the_whole_record_line() {
    let o = own(&home("heard-short"));
    put_text(&o, "a", "好", T0);
    hand(&o, "a", T0 + 1);
    assert!(
        !heard(&o, SID, "好的，继续往下做", T0 + 2).unwrap(),
        "一个字的短句不被之后含它的长话认掉"
    );
    assert!(
        !heard(&o, SID, "那好", T0 + 3).unwrap(),
        "短句不认以它收尾的别的话（它没带附件）"
    );
    assert!(heard(&o, SID, " 好\n", T0 + 4).unwrap(), "整句相等 ⇒ 认");
    put_text(&o, "b", "这是一句足够长的话，可以认", T0);
    hand(&o, "b", T0 + 5);
    assert!(
        heard(&o, SID, "先说一句\n这是一句足够长的话，可以认", T0 + 6).unwrap(),
        "长句并在别的话里照认"
    );
    assert_eq!(read(&o, SID, T0 + 7).unwrap().sent, ["a", "b"]);
}

/// 同样的两句先后送进：一行记录只认一条、先认序号小的；只带附件的那一句（字是空的）⇒ 那一刻之后人说的任一条都算。
#[test]
fn one_record_line_takes_one_line_lowest_first_and_an_attachment_only_line_takes_any() {
    let o = own(&home("heard-one"));
    put_text(&o, "a", "同一句", T0);
    put_text(&o, "b", "同一句", T0);
    hand(&o, "a", T0 + 1);
    hand(&o, "b", T0 + 2);
    assert!(heard(&o, SID, "同一句", T0 + 3).unwrap());
    let l = read(&o, SID, T0 + 4).unwrap();
    assert_eq!(
        (ids(&l), l.sent.clone()),
        (vec![("b", Some(2), S::Handed)], vec!["a".to_string()])
    );
    assert!(heard(&o, SID, "同一句", T0 + 5).unwrap());
    let o = own(&home("heard-empty"));
    let mut r = req("x", "desk");
    r.text = " \n".into();
    r.attachments = vec!["1027-1200-a3f2".into()];
    put(&o, &r, T0).unwrap();
    hand(&o, "x", T0 + 1);
    assert!(heard(&o, SID, "随便哪一句", T0 + 2).unwrap());
}

/// 期限：在跑一轮 · 在等人 ⇒ 不计时；闲着 · 后台在跑 · 说不清 · 不活 ⇒ 从送进那一刻与那一态起始里晚的那一刻起数 `HEARD_MS`。
#[test]
fn the_unheard_deadline_runs_only_while_the_session_is_not_in_a_turn() {
    use crate::agents::SessionActivity as A;
    let look = |doing: Option<Option<A>>, since: i64| Look {
        doing,
        since_ms: Some(since as u64),
    };
    assert_eq!(unheard_at(&look(Some(Some(A::Working)), T0 - 5), T0), None);
    assert_eq!(unheard_at(&look(Some(Some(A::NeedsYou)), T0 - 5), T0), None);
    assert_eq!(
        unheard_at(&look(Some(Some(A::Idle)), T0 - 5), T0),
        Some(T0 + HEARD_MS),
        "闲着从送进之前就闲着 ⇒ 从送进那一刻起数"
    );
    assert_eq!(
        unheard_at(&look(Some(Some(A::Idle)), T0 + 600), T0),
        Some(T0 + 600 + HEARD_MS),
        "跑完一轮才闲下来 ⇒ 从闲下来那一刻起数"
    );
    assert_eq!(
        unheard_at(&look(Some(Some(A::BackgroundWork)), T0 + 7), T0),
        Some(T0 + 7 + HEARD_MS)
    );
    assert_eq!(
        unheard_at(&look(Some(None), T0 + 7), T0),
        Some(T0 + 7 + HEARD_MS)
    );
    assert_eq!(
        unheard_at(&look(None, T0 + 7), T0),
        Some(T0 + HEARD_MS),
        "不活 ⇒ 从送进那一刻起数"
    );
}

/// 过了期限记没见到 ⇒ 那一句换成没见到、照列（不重送、不再排）；之后认出照样摘。
#[test]
fn an_unheard_line_says_so_and_is_still_taken_when_it_shows_up() {
    let o = own(&home("unheard"));
    put(&o, &req("a", "desk"), T0).unwrap();
    hand(&o, "a", T0 + 1);
    assert_eq!(
        due(&o, SID, T0 + 2).unwrap().awaiting,
        vec![("a".to_string(), T0 + 1)]
    );
    assert!(mark_unheard(&o, SID, "a").unwrap());
    assert!(!mark_unheard(&o, SID, "a").unwrap(), "记过不再写");
    let l = read(&o, SID, T0 + 3).unwrap();
    assert_eq!(ids(&l), vec![("a", Some(1), S::Handed)]);
    assert_eq!(l.items[0].said, copy_text("beQueue.said.unheard", &[]));
    assert!(
        due(&o, SID, T0 + 3).unwrap().awaiting.is_empty(),
        "记过的不再算期限"
    );
    assert!(next_due(&o, SID, T0 + 3).unwrap().is_none(), "不重送");
    assert!(heard(&o, SID, "text of a", T0 + 4).unwrap());
    assert_eq!(read(&o, SID, T0 + 5).unwrap().sent, ["a"]);
}

/// 撤已送进的 ⇒ 撤不回（已送进会话）、名单拿掉、进 `sent`；会话结束已送进的照列（记没认出，[`session_end_marks_handed_lines_unheard_and_they_can_still_be_taken`]）。
#[test]
fn a_handed_line_cannot_be_cancelled_and_session_end_keeps_it_listed() {
    let o = own(&home("handed-cancel"));
    put(&o, &req("a", "desk"), T0).unwrap();
    put(&o, &req("b", "desk"), T0).unwrap();
    put(&o, &req("c", "desk"), T0).unwrap();
    hand(&o, "a", T0 + 1);
    hand(&o, "b", T0 + 1);
    let c = cancel(&o, SID, "a", T0 + 2).unwrap();
    assert!(!c.cancelled);
    assert_eq!(c.said, copy_text("beQueue.cancel.sent", &[]));
    assert_eq!(c.queue.sent, ["a"]);
    let q = end(&o, SID, T0 + 3).unwrap();
    assert_eq!(
        ids(&q),
        vec![("b", Some(2), S::Handed), ("c", Some(3), S::Undelivered)],
        "排着的标未送达；已送进的照列（记没认出，之后读到照认）"
    );
}

/// 盘上留着在送的（进程在送的那一刻没了）⇒ 成已送进（认定要送那一刻照记），不重送、照接着等认。
#[test]
fn a_line_left_sending_becomes_handed_and_keeps_waiting() {
    let o = own(&home("left-sending"));
    put(&o, &req("a", "desk"), T0).unwrap();
    assert!(take(&o, SID, "a", T0 + 7).unwrap());
    settle_sending(&o, SID).unwrap();
    let d = due(&o, SID, T0 + 8).unwrap();
    assert_eq!(
        (d.item, d.awaiting),
        (None, vec![("a".to_string(), T0 + 7)])
    );
    assert_eq!(
        ids(&read(&o, SID, T0 + 8).unwrap()),
        vec![("a", Some(1), S::Handed)]
    );
}

/// 认记录那一口：队文件不在 ⇒ 不建、不写；接上写句柄之后 watcher 交的那一句照认。
#[test]
fn the_record_hook_does_nothing_without_a_queue_and_lands_once_wired() {
    let h = home("hook");
    let o = own(&h);
    assert!(!heard(&o, SID, "text of a", T0).unwrap());
    assert!(!h.join(DIR_REL).exists(), "没有队 ⇒ 一个字节不写");
    put(&o, &req("a", "desk"), T0).unwrap();
    hand(&o, "a", T0 + 1);
    assert!(on_heard(own(&h)), "这个测试进程里头一回接上");
    heard_line(SID, "text of a", T0 + 2);
    assert_eq!(read(&o, SID, T0 + 3).unwrap().sent, ["a"]);
}

// ---------------------------------------------------------------- 去重按时间记（保留期不短于发起方最长会重交多久）

/// ★ 撤过的按时间记、不按条数：期间又撤了几百句，隔几天照原编号重交 ⇒ 仍回 `Seen`、已取消；过了 `SEEN_KEEP_MS` ⇒ 才忘。
/// 投过的编号不再记在队里（记在结局簿）：投一条之后盘上那一份没有见过的编号。
#[test]
fn cancelled_ids_are_kept_by_time_and_put_ids_are_not_kept_here() {
    const DAY: i64 = 24 * 3600 * 1000;
    // 只在内存里那一本上走（几百句逐条落盘太慢；落盘那一层别的判据管）。
    let mut b = Book::default();
    b.cancel("gone", T0, false);
    for i in 0..600 {
        b.cancel(&format!("m{i}"), T0 + 1, false);
    }
    let late = T0 + 3 * DAY;
    let again = b.put(&req("gone", "phone"), late).unwrap();
    assert_eq!(
        (again.outcome, again.said),
        (O::Seen, copy_text("reason.op.cancelled", &[])),
        "六百句之后、隔三天重交仍认得撤过的"
    );
    assert!(b.view().items.is_empty());
    let past = T0 + SEEN_KEEP_MS + 2;
    let fresh = b.put(&req("gone", "phone"), past).unwrap();
    assert_eq!(fresh.outcome, O::Queued, "过了保留期才忘");
    let o = own(&home("no-seen"));
    put(&o, &req("a", "desk"), T0).unwrap();
    let raw = std::fs::read_to_string(
        o.at_home(DIR_REL)
            .unwrap()
            .as_path()
            .join(format!("{SID}.json")),
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(v.get("seen").is_none(), "队文件不再记见过的编号：{raw}");
}

/// 旧版记下的见过的编号：照读、不再添，名单外的同 id 再投回 `Seen`（已送进）；过了 `SEEN_KEEP_MS` 忘掉。
/// 结局簿说投过、已离队的撤 ⇒ 撤不回、不记作撤过。认已离队的（`recall`）：名单里 · 撤过 · `sent` 里 · 旧见过里各回什么，都不在 ⇒ 认不出。
#[test]
fn old_seen_ids_still_answer_and_recall_knows_what_left() {
    let mut b: Book = serde_json::from_value(serde_json::json!({
        "nextSeq": 1, "seen": [{"id": "old", "ms": T0}], "items": [], "sent": []
    }))
    .unwrap();
    let again = b.put(&req("old", "phone"), T0 + 1).unwrap();
    assert_eq!(
        (again.outcome, again.said),
        (O::Seen, copy_text("beQueue.said.sent", &[]))
    );
    assert_eq!(b.cancel("put-before", T0 + 1, true), Cancel::Sent);
    assert_eq!(
        b.put(&req("put-before", "desk"), T0 + 2).unwrap().outcome,
        O::Queued,
        "撤一个投过的不记作撤过"
    );
    b.cancel("c", T0 + 2, false);
    assert_eq!(b.recall("put-before").map(|p| p.outcome), Some(O::Seen));
    assert_eq!(
        b.recall("c").map(|p| p.said),
        Some(copy_text("reason.op.cancelled", &[]))
    );
    assert_eq!(
        b.recall("old").map(|p| p.said),
        Some(copy_text("beQueue.said.sent", &[]))
    );
    assert_eq!(b.recall("never"), None);
    let past = T0 + SEEN_KEEP_MS + 2;
    assert_eq!(
        b.put(&req("old", "phone"), past).unwrap().outcome,
        O::Queued,
        "旧见过的过了保留期才忘"
    );
}

/// 版本 1 的队文件升成版本 2：条目摘掉发件端的 `atMs`；记得的编号 · 撤过的编号从一串字换成（编号, 记下那一刻）、记下那一刻取升级那一刻（保留期从这时起算满一整段）。
#[test]
fn a_version_one_book_upgrades_dropping_at_ms_and_stamping_ids() {
    let v1 = serde_json::json!({
        "nextSeq": 3,
        "seen": ["a", "b"],
        "cancelled": ["b"],
        "items": [{"seq": 2, "id": "a", "end": "desk", "atMs": 5, "arrivedMs": 6, "text": "hi", "state": "queued"}],
        "sent": []
    });
    let before = crate::common::time::now_ms() as i64;
    let v2 = v1_to_v2(v1).unwrap();
    assert!(v2["items"][0].get("atMs").is_none());
    assert_eq!(v2["seen"][0]["id"], "a");
    assert_eq!(v2["cancelled"][0]["id"], "b");
    assert!(v2["seen"][1]["ms"].as_i64().unwrap() >= before);
    let b: Book = serde_json::from_value(v2).expect("升完读得成这一版");
    assert_eq!(b.next_seq, 3);
}

/// ★ 盘上是版本 1 的队文件（条目带 `atMs`、id 是一串字）：照读得出；起来时写回成这一版一次、原文另存 `.v1`；再起来不再写。
#[test]
fn a_version_one_file_is_read_and_written_back_once_keeping_the_original() {
    let h = home("v1-back");
    let o = own(&h);
    let dir = h.join(DIR_REL);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{SID}.json"));
    let v1 = r#"{"version":1,"nextSeq":2,"seen":["a"],"items":[{"seq":1,"id":"a","end":"desk","atMs":5,"arrivedMs":6,"text":"hi","state":"queued"}],"sent":[]}"#;
    std::fs::write(&file, v1).unwrap();
    assert!(write_back(&o, SID).unwrap(), "起来时写回一次");
    // 升级那一刻盖的是真钟，照真钟读（`T0` 比它晚几十天，会把升级时记下的编号当过了保留期）。
    let now_ms = crate::common::time::now_ms() as i64;
    assert_eq!(
        ids(&read(&o, SID, now_ms).unwrap()),
        vec![("a", Some(1), S::Queued)],
        "旧版照读得出"
    );
    let now: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(now["version"], 2);
    assert!(
        now["items"][0].get("atMs").is_none(),
        "写出去的条目没有 atMs"
    );
    assert_eq!(now["seen"][0]["id"], "a");
    let kept = dir.join(format!("{SID}.json.v1"));
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), v1, "原文另存一份");
    assert!(!write_back(&o, SID).unwrap(), "已是这一版 ⇒ 不再写");
}

/// 盘上留着在送、没记认定要送那一刻的（那一格加进来之前的进程留下的）⇒ 成已送进，认定那一刻取到达那一刻（只会更早，不漏认）。
#[test]
fn a_line_left_sending_without_a_taken_time_counts_from_its_arrival() {
    let h = home("left-no-taken");
    let o = own(&h);
    let dir = h.join(DIR_REL);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{SID}.json")),
        r#"{"version":2,"nextSeq":2,"items":[{"seq":1,"id":"a","end":"desk","arrivedMs":6,"text":"hi","state":"queued","sending":true}],"sent":[]}"#,
    )
    .unwrap();
    settle_sending(&o, SID).unwrap();
    assert_eq!(
        due(&o, SID, 7).unwrap().awaiting,
        vec![("a".to_string(), 6)]
    );
    assert!(
        heard(&o, SID, "hi", 6).unwrap(),
        "到达那一刻之后的那一句照认"
    );
}

// ---------------------------------------------------------------- 投递与 watcher 交错 · 认不出的不占位（审计 11-25 晚 第 1 · 2 条）

/// ★ 行先到、标后到：投递标了在送、`handed` 还没落盘时 watcher 就读到记录那一行（借送字恢复会话 · 编辑已发要等重画）⇒ 照认、
/// 离队进 `sent`；晚到的 `handed` 找不到它（回 `false`），名单不倒退。走公开口 `heard`：队里只有在送的也不跳过。
#[test]
fn a_record_line_that_beats_the_handed_mark_is_still_taken() {
    let o = own(&home("line-first"));
    put(&o, &req("a", "desk"), T0).unwrap();
    assert!(take(&o, SID, "a", T0 + 1).unwrap());
    assert!(
        heard(&o, SID, "text of a", T0 + 2).unwrap(),
        "在送时读到那一行 ⇒ 认出"
    );
    let l = read(&o, SID, T0 + 3).unwrap();
    assert!(l.items.is_empty(), "认出了就离队");
    assert_eq!(l.sent, ["a"]);
    assert!(!handed(&o, SID, "a").unwrap(), "晚到的标找不到它");
    let l = read(&o, SID, T0 + 4).unwrap();
    assert!(l.items.is_empty(), "不倒退回已送进");
    assert_eq!(l.sent, ["a"]);
    let d = due(&o, SID, T0 + 5).unwrap();
    assert_eq!((d.item, d.awaiting), (None, Vec::new()), "不重送、不等认");
}

/// ★ 积满认不出的：已送进、过了期限记了没见到的不占队位 ⇒ 满满一队没见到的仍收得下人发的话；没见到的名单只留最近
/// [`UNHEARD_KEEP`] 条（序号大的）。只在内存那一本上走（逐条落盘太慢；落盘那一层别的判据管）。
#[test]
fn a_queue_full_of_unheard_lines_still_takes_what_people_say() {
    let mut b = Book::default();
    for i in 0..ITEMS_MAX {
        let id = format!("m{i}");
        b.put(&req(&id, "bus"), T0).unwrap();
        assert!(b.take(&id, T0));
        assert!(b.handed(&id));
        assert!(b.mark_unheard(&id));
    }
    let got = b
        .put(&req("human", "desk"), T0 + 1)
        .expect("没见到的不占位");
    assert_eq!(got.outcome, O::Queued);
    let v = b.view();
    let unheard: Vec<&str> = v
        .items
        .iter()
        .filter(|i| i.state == S::Handed)
        .map(|i| i.id.as_str())
        .collect();
    let kept: Vec<String> = (ITEMS_MAX - UNHEARD_KEEP..ITEMS_MAX)
        .map(|i| format!("m{i}"))
        .collect();
    assert_eq!(unheard, kept, "没见到的只留最近几条");
    assert!(
        v.items
            .iter()
            .any(|i| i.id == "human" && i.state == S::Queued),
        "人发的那一句排上了"
    );
    // 拿掉的那几条队里不再认得（编号记在结局簿，同编号重交由入口那一格照它回）。
    assert_eq!(b.recall("m0"), None);
}

/// ★ 会话结束：已送进、还没认出的当场记没见到（不再占位、不再算期限），之后读到那一行照样认。
#[test]
fn session_end_marks_handed_lines_unheard_and_they_can_still_be_taken() {
    let o = own(&home("end-handed"));
    put(&o, &req("a", "desk"), T0).unwrap();
    hand(&o, "a", T0 + 1);
    let q = end(&o, SID, T0 + 2).unwrap();
    assert_eq!(ids(&q), vec![("a", Some(1), S::Handed)]);
    assert_eq!(q.items[0].said, copy_text("beQueue.said.unheard", &[]));
    assert!(due(&o, SID, T0 + 3).unwrap().awaiting.is_empty());
    assert!(heard(&o, SID, "text of a", T0 + 4).unwrap());
    assert_eq!(read(&o, SID, T0 + 5).unwrap().sent, ["a"]);
}

/// 结局簿那一格的键只一个家：队这一侧的 `PUT_CMD` 取契约那一份名字，入口那一格进门用的也是 `PUT_CMD` 这一个常量；
/// 撤那一下问簿也照它；队与面那两份源码里（整行注释除外）没有这三条命令名的字面量，面上不另取一份 `::NAME`。
/// 不另写一条断言比两个字符串相等（R4）。
#[test]
fn the_book_key_for_put_lives_only_in_the_contract() {
    let code = guard_core::strip_comment_lines;
    let queue = code(include_str!(
        "../../../src/backend/history/session_queue.rs"
    ));
    let face = code(include_str!(
        "../../../src/backend/faces/sessions/record/session_queue_face.rs"
    ));
    assert!(
        queue.contains("pub const PUT_CMD: &str = <SessionQueuePutReq as cmd_wire::Call>::NAME;"),
        "队这一侧的键取契约那一份"
    );
    for name in [
        "session-queue-put",
        "session-queue-cancel",
        "session-queue-read",
    ] {
        let lit = format!("\"{name}\"");
        assert!(!queue.contains(&lit), "队那一份源码里不写 {lit}");
        assert!(
            !face.contains(&lit),
            "面那一份源码里不写 {lit}（名字经 by_call! 从契约取）"
        );
    }
    // 簿的两头：入口那一格进门 · 撤那一下问，都照 `PUT_CMD`。
    assert!(
        face.contains("outcome::enter::<QueuePut>(own, q::PUT_CMD,"),
        "入口那一格进门照队这一侧的 PUT_CMD"
    );
    assert!(
        queue.contains("outcome::ask(own, PUT_CMD,"),
        "撤那一下照 PUT_CMD 问簿"
    );
    // 面上不另取一份名字（`<… as Command>::NAME` · `Self::NAME` 都算）：三条的名字只经 `by_call!` 从契约来。
    assert!(!face.contains("::NAME"), "面那一份源码里不另取命令名");
    assert_eq!(
        face.matches("typed::by_call!(").count(),
        3,
        "面上三条都经 by_call! 取名"
    );
}
