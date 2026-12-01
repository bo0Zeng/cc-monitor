//! 桌面那一端的待发（本机后端替界面管）：怎么判由 `face_core::outbox` 的判据钉着，这里钉宿主那一半 ——
//! 交了哪几问 · 落没落盘 · 推没推 · 回给界面的是什么 · 接上重交哪几句 · 迁一次收哪几句。
//! 替身那台在内存里：每条命令一列排好的答（排完了 ⇒ put 回执 · read 空名单 · cancel 撤成了），能扣住一问不答；家在沙箱里。

use super::*;
use cmd_wire::sessions::record::queue::{QueueItem, QueueState, PUT_NO_RECEIPT};
use serde_json::json;
use std::collections::VecDeque;

const SID: &str = "00000000-0000-0000-0000-000000000001";

fn sid() -> Sid {
    Sid::try_from(SID.to_string()).unwrap()
}

fn box_() -> Machine {
    Machine::named("box")
}

type Pending<T> = tokio::sync::oneshot::Receiver<Result<T, Said>>;

/// 替身那台：每条命令一列排好的答；`hold` 排进去的那一问扣着不答，等判据放。
#[derive(Default)]
struct Far {
    puts: Mutex<VecDeque<Answer<QueuePut>>>,
    cancels: Mutex<VecDeque<Answer<QueueCancelled>>>,
    reads: Mutex<VecDeque<Answer<QueueList>>>,
    asked: Mutex<Vec<(String, String)>>,
    put_reqs: Mutex<Vec<SessionQueuePutReq>>,
    pushed: Mutex<Vec<OutboxShown>>,
    down: Mutex<Option<(String, String)>>,
    now: Mutex<i64>,
}

enum Answer<T> {
    Now(Result<T, Said>),
    Later(Pending<T>),
}

impl Far {
    fn put(&self, a: Result<QueuePut, Said>) {
        self.puts.lock().unwrap().push_back(Answer::Now(a));
    }
    fn put_later(&self) -> tokio::sync::oneshot::Sender<Result<QueuePut, Said>> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<QueuePut, Said>>();
        self.puts.lock().unwrap().push_back(Answer::Later(rx));
        tx
    }
    fn cancel(&self, a: Result<QueueCancelled, Said>) {
        self.cancels.lock().unwrap().push_back(Answer::Now(a));
    }
    fn cancel_later(&self) -> tokio::sync::oneshot::Sender<Result<QueueCancelled, Said>> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<QueueCancelled, Said>>();
        self.cancels.lock().unwrap().push_back(Answer::Later(rx));
        tx
    }
    fn read(&self, a: Result<QueueList, Said>) {
        self.reads.lock().unwrap().push_back(Answer::Now(a));
    }
    fn asked(&self) -> Vec<(String, String)> {
        self.asked.lock().unwrap().clone()
    }
    fn asked_of(&self, cmd: &str) -> usize {
        self.asked().iter().filter(|(c, _)| c == cmd).count()
    }
    fn last(&self) -> OutboxShown {
        self.pushed
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("推过一份")
    }
    fn answer<T: Send + 'static>(
        q: &Mutex<VecDeque<Answer<T>>>,
        or: impl FnOnce() -> Result<T, Said>,
    ) -> Fut<'static, Result<T, Said>> {
        let next = q.lock().unwrap().pop_front();
        match next {
            Some(Answer::Now(a)) => Box::pin(async move { a }),
            Some(Answer::Later(rx)) => Box::pin(async move {
                rx.await
                    .unwrap_or_else(|_| Err(Said::new("unsure", "断了".to_string())))
            }),
            None => {
                let a = or();
                Box::pin(async move { a })
            }
        }
    }
}

fn receipt(said: &str) -> QueuePut {
    QueuePut {
        outcome: cmd_wire::sessions::record::queue::QueuePutOutcome::Queued,
        seq: Some(1),
        said: said.into(),
    }
}

fn list(sent: &[&str], queued: &[&str]) -> QueueList {
    QueueList {
        items: queued
            .iter()
            .map(|id| QueueItem {
                seq: Some(1),
                id: (*id).into(),
                end: "monitor".into(),
                text: "t".into(),
                attachments: Vec::new(),
                rewind: None,
                state: QueueState::Queued,
                said: "排着".into(),
            })
            .collect(),
        sent: sent.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn cancelled(yes: bool) -> QueueCancelled {
    QueueCancelled {
        cancelled: yes,
        said: if yes {
            "已撤".into()
        } else {
            "已送进".into()
        },
        queue: list(&[], &[]),
    }
}

impl Host for Far {
    fn put(&self, req: SessionQueuePutReq) -> Fut<'static, Result<QueuePut, Said>> {
        self.asked
            .lock()
            .unwrap()
            .push(("put".into(), req.id.clone()));
        self.put_reqs.lock().unwrap().push(req);
        Far::answer(&self.puts, || Ok(receipt("已排进")))
    }
    fn cancel(&self, req: SessionQueueCancelReq) -> Fut<'static, Result<QueueCancelled, Said>> {
        self.asked.lock().unwrap().push(("cancel".into(), req.id));
        Far::answer(&self.cancels, || Ok(cancelled(true)))
    }
    fn read(&self, req: SessionQueueReadReq) -> Fut<'static, Result<QueueList, Said>> {
        self.asked
            .lock()
            .unwrap()
            .push(("read".into(), req.sid.to_string()));
        Far::answer(&self.reads, || Ok(list(&[], &[])))
    }
    fn push(&self, shown: OutboxShown) {
        self.pushed.lock().unwrap().push(shown);
    }
    fn down(&self, _machine: &Machine) -> Option<(String, String)> {
        self.down.lock().unwrap().clone()
    }
    fn now(&self) -> i64 {
        *self.now.lock().unwrap()
    }
}

/// 沙箱家里的那一份写句柄。
fn sandbox_own(tag: &str) -> Own {
    let home = test_home::sandbox_root().join(format!("outbox-{tag}"));
    if home.exists() {
        std::fs::remove_dir_all(&home).expect("清沙箱家");
    }
    std::fs::create_dir_all(&home).expect("建沙箱家");
    let h = home.to_string_lossy().into_owned();
    Own::issue_with(&move |k| (k == "HOME").then(|| h.clone()))
}

fn file_of(own: &Own) -> std::path::PathBuf {
    own.at_home(DOC.rel).unwrap().as_path().to_path_buf()
}

fn on_disk(own: &Own) -> Vec<String> {
    let Ok(t) = std::fs::read_to_string(file_of(own)) else {
        return Vec::new();
    };
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    v["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap().to_string())
        .collect()
}

/// 落盘那一份里那一句（核心那几格；读的就是桌子重开时读的那一份）。
fn stored(own: &Own, id: &str) -> Option<Line> {
    let t = std::fs::read_to_string(file_of(own)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    v["lines"]
        .as_array()?
        .iter()
        .find(|l| l["id"] == id)
        .map(|l| serde_json::from_value(l.clone()).unwrap())
}

/// 成品里那一行（照 `outbox-view`）。
fn row_of(desk: &Desk, id: &str) -> Option<OutboxRow> {
    desk.view(OutboxViewReq {
        machine: box_(),
        sid: sid(),
    })
    .unwrap()
    .rows
    .into_iter()
    .find(|r| r.id == id)
}

fn say_req(text: &str) -> OutboxSayReq {
    OutboxSayReq {
        machine: box_(),
        sid: sid(),
        text: text.into(),
        attachments: Vec::new(),
        rewind: None,
    }
}

fn withdraw_req(id: &str) -> OutboxWithdrawReq {
    OutboxWithdrawReq {
        machine: box_(),
        sid: sid(),
        id: id.into(),
    }
}

async fn drain() {
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
}

fn said(code: &str, s: &str) -> Said {
    Said::new(code, s.to_string())
}

fn rig(tag: &str) -> (Arc<Far>, Own, Arc<Desk>) {
    let far = Arc::new(Far::default());
    *far.now.lock().unwrap() = 1_000;
    let own = sandbox_own(tag);
    let desk = Desk::open(far.clone(), own.clone());
    (far, own, desk)
}

fn ids(desk: &Desk) -> Vec<String> {
    desk.view(OutboxViewReq {
        machine: box_(),
        sid: sid(),
    })
    .unwrap()
    .rows
    .into_iter()
    .map(|r| r.id)
    .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn say_mints_saves_asks_put_once_and_a_receipt_lands_it() {
    let (far, own, desk) = rig("say-receipt");
    let held = far.put_later();
    let d = desk.clone();
    let say = tokio::spawn(async move { d.say(say_req("你好")).await });
    drain().await;
    let id = far.asked()[0].1.clone();
    assert!(
        id.starts_with("monitor-") && id.len() == "monitor-".len() + 32,
        "编号的形：{id}"
    );
    assert!(id["monitor-".len()..]
        .bytes()
        .all(|b| b.is_ascii_hexdigit()));
    assert_eq!(on_disk(&own), vec![id.clone()], "交出去之前已落盘");
    let req = far.put_reqs.lock().unwrap()[0].clone();
    assert_eq!(
        (req.machine.clone(), req.end.as_str(), req.text.as_str()),
        (box_(), "monitor", "你好")
    );
    assert_eq!(
        far.last().rows[0].said,
        copy_core::copy_text("beQueue.said.confirming", &[]),
        "在飞那一行"
    );
    held.send(Ok(receipt("已排进 · 第 1"))).unwrap();
    let end = say.await.unwrap().unwrap();
    assert_eq!(
        end,
        OutboxEnd::Receipt {
            said: "已排进 · 第 1".into()
        }
    );
    assert_eq!(far.asked_of("put"), 1);
    assert!(on_disk(&own).is_empty(), "回执到了 ⇒ 盘上没了");
    let shown = far.last();
    assert!(shown.rows.is_empty());
    assert_eq!(
        shown
            .landed
            .iter()
            .map(|l| l.id.clone())
            .collect::<Vec<_>>(),
        vec![id.clone()]
    );
    assert!(
        matches!(&shown.ends[..], [n] if n.id == id && n.what == OutboxNoteAt::Receipt { said: "已排进 · 第 1".into() })
    );
}

#[tokio::test(flavor = "current_thread")]
async fn no_receipt_codes_keep_it_on_disk_and_refusal_keeps_the_machines_said() {
    let (far, own, desk) = rig("say-none");
    far.put(Err(said(PUT_NO_RECEIPT[0], "够不到")));
    assert_eq!(
        desk.say(say_req("一")).await.unwrap(),
        OutboxEnd::None {
            said: "够不到".into()
        }
    );
    assert_eq!(on_disk(&own).len(), 1, "没回执 ⇒ 盘上还在");
    assert!(far.last().ends.is_empty(), "没回执不记结局");
    far.put(Err(said("queue_full", "队满了")));
    assert_eq!(
        desk.say(say_req("二")).await.unwrap(),
        OutboxEnd::Refused {
            said: "队满了".into()
        }
    );
    let id2 = far.asked()[1].1.clone();
    let r = row_of(&desk, &id2).unwrap();
    assert_eq!((r.tone, r.said.as_str()), (OutboxTone::Refused, "队满了"));
    // 同一句再说：照原编号再问 put。
    desk.say(say_req("二")).await.unwrap();
    assert_eq!(far.asked()[2].1, id2, "同一句再说照原编号交");
}

#[tokio::test(flavor = "current_thread")]
async fn listed_while_flying_answers_sent_at_once_and_the_late_put_changes_nothing() {
    let (far, _own, desk) = rig("say-went-in");
    let held = far.put_later();
    let d = desk.clone();
    let say = tokio::spawn(async move { d.say(say_req("早送进的")).await });
    drain().await;
    let id = far.asked()[0].1.clone();
    desk.listed(OutboxListedReq {
        machine: box_(),
        sid: sid(),
        sent: vec![id.clone()],
        queued: vec![],
    })
    .unwrap();
    assert_eq!(
        say.await.unwrap().unwrap(),
        OutboxEnd::Sent,
        "在飞时名单说已送 ⇒ 当场回"
    );
    let ends = far.last().ends.len();
    held.send(Ok(receipt("晚到的回执"))).unwrap();
    drain().await;
    assert!(ids(&desk).is_empty());
    assert_eq!(far.last().ends.len(), ends, "之后 put 才回：不再记结局");
    assert!(far.last().landed.is_empty(), "也不进回执先到那一串");
}

#[tokio::test(flavor = "current_thread")]
async fn withdraw_while_flying_answers_cancelled_at_once() {
    let (far, _own, desk) = rig("say-recalled");
    let held = far.put_later();
    let d = desk.clone();
    let say = tokio::spawn(async move { d.say(say_req("撤掉的")).await });
    drain().await;
    let id = far.asked()[0].1.clone();
    assert_eq!(
        desk.withdraw(withdraw_req(&id)).await.unwrap(),
        OutboxWithdrawn::Back {
            queue: Some(list(&[], &[]))
        }
    );
    assert_eq!(say.await.unwrap().unwrap(), OutboxEnd::Cancelled);
    held.send(Ok(receipt("晚到"))).unwrap();
    drain().await;
    assert!(
        far.last().landed.is_empty(),
        "撤成了以后回执才到 ⇒ 不算送进去"
    );
}

/// 在飞时点了撤、撤那一问还在路上，回执先到（挪进回执先到的那几句、记了回执）；之后那台答撤成了 ⇒ 照样记一条撤成了的结局
/// （界面照它把字放回框），回执先到那几句里也没了它。
#[tokio::test(flavor = "current_thread")]
async fn a_receipt_before_a_successful_withdraw_still_ends_back() {
    let (far, _own, desk) = rig("receipt-then-back");
    let held = far.put_later();
    let d = desk.clone();
    let say = tokio::spawn(async move { d.say(say_req("撞上的")).await });
    drain().await;
    let id = far.asked()[0].1.clone();
    let answer = far.cancel_later();
    let d = desk.clone();
    let wid = id.clone();
    let withdraw = tokio::spawn(async move { d.withdraw(withdraw_req(&wid)).await });
    drain().await;
    held.send(Ok(receipt("先到"))).unwrap();
    drain().await;
    let _ = say.await.unwrap();
    answer.send(Ok(cancelled(true))).unwrap();
    assert!(matches!(
        withdraw.await.unwrap().unwrap(),
        OutboxWithdrawn::Back { .. }
    ));
    let last = far.last();
    assert!(last.landed.is_empty(), "撤成了 ⇒ 回执先到那几句里没了它");
    assert!(
        last.ends
            .iter()
            .any(|n| n.id == id && matches!(n.what, OutboxNoteAt::Back { .. })),
        "撤成了要记一条结局：{:?}",
        last.ends
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cut_reads_the_list_once_and_absent_is_unclear_across_reopen() {
    let (far, own, desk) = rig("cut");
    far.put(Err(said("cut", "投到一半")));
    far.read(Ok(list(&[], &[])));
    assert_eq!(
        desk.say(say_req("说不清的")).await.unwrap(),
        OutboxEnd::Unclear
    );
    assert_eq!(far.asked_of("read"), 1);
    let id = far.asked()[0].1.clone();
    let unclear = copy_core::copy_text("beQueue.said.unclear", &[]);
    assert_eq!(row_of(&desk, &id).unwrap().said, unclear);
    let again = Desk::open(far.clone(), own.clone());
    assert_eq!(
        row_of(&again, &id).unwrap().said,
        unclear,
        "新桌子读同一份家仍说不清"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cut_with_it_in_sent_is_sent() {
    let (far, _own, desk) = rig("cut-in-sent");
    let held = far.put_later();
    let d = desk.clone();
    let say = tokio::spawn(async move { d.say(say_req("已送的")).await });
    drain().await;
    let id = far.asked()[0].1.clone();
    far.read(Ok(list(&[&id], &[])));
    held.send(Err(said("cut", "投到一半"))).unwrap();
    assert_eq!(say.await.unwrap().unwrap(), OutboxEnd::Sent);
    assert!(ids(&desk).is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn withdraw_asks_only_when_it_was_handed_and_lands_each_answer() {
    let (far, _own, desk) = rig("withdraw");
    // 拒过的：不问 cancel，当场撤成了。
    far.put(Err(said("queue_full", "队满了")));
    desk.say(say_req("拒过的")).await.unwrap();
    let refused = far.asked()[0].1.clone();
    assert_eq!(
        desk.withdraw(withdraw_req(&refused)).await.unwrap(),
        OutboxWithdrawn::Back { queue: None }
    );
    assert_eq!(far.asked_of("cancel"), 0);
    // 交出去过的：问 cancel。没撤成 ⇒ in、离开。
    far.put(Err(said("offline", "够不到")));
    desk.say(say_req("挂着的")).await.unwrap();
    let id = far.asked().last().unwrap().1.clone();
    far.cancel(Ok(cancelled(false)));
    assert!(matches!(
        desk.withdraw(withdraw_req(&id)).await.unwrap(),
        OutboxWithdrawn::In { .. }
    ));
    assert_eq!(far.asked_of("cancel"), 1);
    assert!(row_of(&desk, &id).is_none());
    // 没答复 ⇒ lost、首问拿掉。
    far.put(Err(said("offline", "够不到")));
    desk.say(say_req("问不到的")).await.unwrap();
    let id = far.asked().last().unwrap().1.clone();
    far.cancel(Err(said("unsure", "没等到")));
    assert!(
        matches!(desk.withdraw(withdraw_req(&id)).await.unwrap(), OutboxWithdrawn::Lost { said, .. } if said == "没等到")
    );
    assert!(row_of(&desk, &id).is_none(), "首问没答复 ⇒ 本地拿掉");
}

#[tokio::test(flavor = "current_thread")]
async fn machine_up_resends_waiting_ones_by_their_id_and_asks_withdrawing_ones_again() {
    let (far, own, desk) = rig("up");
    far.put(Err(said("offline", "够不到")));
    desk.say(say_req("等着的")).await.unwrap();
    let waiting = far.asked()[0].1.clone();
    far.put(Err(said("queue_full", "队满了")));
    desk.say(say_req("拒过的")).await.unwrap();
    far.put(Err(said("cut", "投到一半")));
    far.read(Ok(list(&[], &[])));
    desk.say(say_req("说不清的")).await.unwrap();
    far.put(Err(said("offline", "够不到")));
    desk.say(say_req("撤着的")).await.unwrap();
    let withdrawing = far.asked().last().unwrap().1.clone();
    far.cancel(Err(said("unsure", "没等到")));
    // 首问没答复会本地拿掉；先让它撤着、接着问：盘上标撤着那一格（同上回撤着没等到答复）。
    {
        let mut st = lock(&desk.st);
        let i = st.at(&withdrawing).unwrap();
        st.lines[i].line.withdrawing = true;
        desk.save(&st);
    }
    // 新桌子读同一份家，别台接上：一问都不问。
    let before = far.asked().len();
    let again = Desk::open(far.clone(), own.clone());
    again.moved("other", true);
    drain().await;
    assert_eq!(far.asked().len(), before, "别台接上不问");
    again.moved("box", true);
    drain().await;
    let after: Vec<(String, String)> = far.asked()[before..].to_vec();
    assert_eq!(
        after,
        vec![
            ("put".to_string(), waiting.clone()),
            ("cancel".to_string(), withdrawing.clone())
        ],
        "没回执的照原编号再问 put；撤着的问 cancel、不问 put；拒过的 · 说不清的不问"
    );
    // 连着时再报一次连着：不算接上。
    again.moved("box", true);
    drain().await;
    assert_eq!(far.asked().len(), before + 2);
}

#[tokio::test(flavor = "current_thread")]
async fn ends_stay_until_acked() {
    let (far, _own, desk) = rig("ack");
    desk.say(say_req("一")).await.unwrap();
    desk.say(say_req("二")).await.unwrap();
    let shown = desk
        .view(OutboxViewReq {
            machine: box_(),
            sid: sid(),
        })
        .unwrap();
    let ns: Vec<u64> = shown.ends.iter().map(|n| n.n).collect();
    assert_eq!(ns.len(), 2);
    desk.ack(OutboxAckReq {
        machine: box_(),
        sid: sid(),
        upto: ns[0],
    })
    .unwrap();
    let left: Vec<u64> = far.last().ends.iter().map(|n| n.n).collect();
    assert_eq!(left, vec![ns[1]], "认到第几号就丢到第几号，没认的仍带");
}

#[tokio::test(flavor = "current_thread")]
async fn a_down_machine_rows_say_its_held_said() {
    let (far, _own, desk) = rig("down");
    *far.down.lock().unwrap() = Some((
        "那台离线 · 连上后补交".into(),
        "撤回中 · 连上后接着问".into(),
    ));
    far.put(Err(said("offline", "够不到")));
    desk.say(say_req("断着说的")).await.unwrap();
    assert_eq!(far.last().rows[0].said, "那台离线 · 连上后补交");
    assert_eq!(far.last().rows[0].tone, OutboxTone::Faint);
}

#[tokio::test(flavor = "current_thread")]
async fn an_unreadable_file_refuses_and_stays_byte_for_byte() {
    let own = sandbox_own("unreadable");
    let file = file_of(&own);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{not json").unwrap();
    let far = Arc::new(Far::default());
    let desk = Desk::open(far.clone(), own.clone());
    let got = desk.say(say_req("一")).await.unwrap_err();
    assert_eq!(got.code.as_deref(), Some("outbox_unreadable"));
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"{not json",
        "读不懂的那一份不覆盖"
    );
    assert_eq!(far.asked_of("put"), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn adopt_takes_old_lines_once_and_drops_bad_shapes_naming_the_field() {
    let (far, own, desk) = rig("adopt");
    let key = format!("box\u{0}{SID}");
    let good = json!({"id": "monitor-old-1", "sid": SID, "text": "旧的", "attachments": [], "bornMs": 5.0, "refused": "队满了"});
    let parked = json!({"id": "monitor-old-2", "sid": SID, "text": "撤着的", "attachments": ["a1"], "bornMs": 6, "withdrawing": true});
    let unclear = json!({"id": "monitor-old-3", "sid": SID, "text": "说不清的", "attachments": [], "bornMs": 7, "unclear": true});
    let no_born =
        json!({"id": "monitor-old-4", "sid": SID, "text": "缺 bornMs", "attachments": []});
    let bad = json!({"id": "monitor-old-5", "sid": SID, "text": 3, "attachments": [], "bornMs": 8});
    let pending = json!({ key.clone(): [good, parked, unclear, no_born, bad] });
    let got = desk
        .adopt(OutboxAdoptReq {
            pending: pending.clone(),
        })
        .unwrap();
    assert_eq!(
        got,
        OutboxAdopted {
            took: 3,
            dropped: 2
        }
    );
    let l = stored(&own, "monitor-old-1").unwrap();
    assert_eq!(
        (l.born_ms, l.refused.as_deref(), l.handed),
        (Some(5), Some("队满了"), true)
    );
    assert!(stored(&own, "monitor-old-2").unwrap().withdrawing);
    assert!(stored(&own, "monitor-old-3").unwrap().unclear);
    assert!(
        stored(&own, "monitor-old-4").is_none(),
        "缺 bornMs 算坏形状，丢、不补铸"
    );
    assert_eq!(on_disk(&own).len(), 3);
    assert_eq!(
        desk.adopt(OutboxAdoptReq { pending }).unwrap(),
        OutboxAdopted {
            took: 0,
            dropped: 2
        },
        "同一份再交一次不重收"
    );
    assert_eq!(
        old_line(&json!({"id": "x", "sid": SID, "text": "t", "attachments": []})).unwrap_err(),
        "bornMs"
    );
    assert_eq!(
        old_line(&json!({"id": "x", "sid": SID, "text": 3, "attachments": [], "bornMs": 1}))
            .unwrap_err(),
        "text"
    );
    assert_eq!(
        far.asked_of("put"),
        0,
        "那台断着：收下不当场交，接上才照原编号交"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn adopted_lines_go_out_by_their_old_id_when_the_machine_is_already_linked() {
    let (far, _own, desk) = rig("adopt-linked");
    desk.moved("box", true);
    drain().await;
    let line = json!({"id": "monitor-old-9", "sid": SID, "text": "旧的", "attachments": [], "bornMs": 900});
    desk.adopt(OutboxAdoptReq {
        pending: json!({ format!("box\u{0}{SID}"): [line] }),
    })
    .unwrap();
    drain().await;
    assert_eq!(
        far.asked(),
        vec![("put".to_string(), "monitor-old-9".to_string())],
        "此刻连着 ⇒ 收下就照原编号交一次"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_missing_door_is_no_receipt_not_a_refusal() {
    assert_eq!(
        core::put_try(reply_of(&Err(no_door()))).end(),
        Some(PutEnd::NoReceipt {
            said: no_door().said
        })
    );
}
