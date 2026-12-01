//! **手机这一侧的待发**：每一处「怎么判」是 `face_core::outbox` 那一份（桌面本机后端同一份），这里只把交 Kotlin 的形状摆出来、转调它，
//! 自己一处都不判。问那台 · 落库 · 订名单 · 什么时候问归 Kotlin（`ChatOutbox` · `PendingResend`）。
//!
//! 每一口 JSON 进、JSON 出（形状导给 Kotlin，同 [`crate::column`]）；读不动的入参 ⇒ 空串（Kotlin 当契约对不上）。

use cmd_wire::sessions::launch::rewind::Rewind;
use cmd_wire::sessions::record::queue::{QueueCancelled, QueueList};
use face_core::outbox::{
    self, Down, Due, Line, Live, PutEnd, PutReply, PutTry, Settle, Tone, Where, WithdrawEnd,
    WithdrawPlan,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// 待发里的一句：落盘的那几格（[`Line`]）＋ 此刻在路上的两格（[`Live`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxItem {
    pub id: String,
    pub sid: String,
    pub text: String,
    pub rewind: Option<Rewind>,
    /// 落盘那一刻（unix 毫秒）；还没落盘 ⇒ `null`。
    #[cfg_attr(test, ts(type = "number | null"))]
    pub born_ms: Option<i64>,
    /// 那台拒了：那台那一句；拒过却没留存 ⇒ 空串；没拒 ⇒ `null`。
    pub refused: Option<String>,
    pub withdrawing: bool,
    pub unclear: bool,
    pub handed: bool,
    pub opening: bool,
    /// 交那一问在飞（收进待发、头一问还没交出去也算）。
    pub flying: bool,
    /// 撤那一问在问。
    pub asking: bool,
}

impl OutboxItem {
    fn line(&self) -> Line {
        Line {
            id: self.id.clone(),
            sid: self.sid.clone(),
            text: self.text.clone(),
            rewind: self.rewind.clone(),
            born_ms: self.born_ms,
            refused: self.refused.clone(),
            withdrawing: self.withdrawing,
            unclear: self.unclear,
            handed: self.handed,
            opening: self.opening,
        }
    }

    fn live(&self) -> Live {
        Live {
            flying: self.flying,
            asking: self.asking,
        }
    }
}

/// 投一句（`session-queue-put`）那一问回来的样子。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxPutReply {
    /// 回执到了，带那台那一句。
    Receipt { said: String },
    /// 那台答了一个码，带那台那一句。
    Code { code: String, said: String },
    /// 没答复（断着 · 期限到了 · 回包读不出），带这一端那一句。
    NoAnswer { said: String },
}

/// 投一句那一问自己的结局（`cut` ⇒ 读那台名单去，再交 [`settle_json`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxPutTry {
    Receipt { said: String },
    Refused { said: String },
    NoReceipt { said: String },
    Cut,
}

/// `cut` 之后读那台名单那一问的样子。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxRead {
    /// 读到了。
    List { list: QueueList },
    /// 读不成，带那一问回来的那一句。
    Failed { said: String },
}

/// 交那一问回来时那一句在哪（[`Where`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub enum OutboxWhere {
    Here,
    WentIn,
    Recalled,
    Dropped,
}

/// 交一次的结局落到那一句上：`at` 那一问回来时它在哪 · `tried` 那一问的结局 · `cut` 时读名单那一问（别的 ⇒ `null`）· 它的编号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxSettleAsk {
    pub at: OutboxWhere,
    pub tried: OutboxPutTry,
    pub read: Option<OutboxRead>,
    pub id: String,
}

/// 待发怎么动（[`Settle`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxSettle {
    Land { said: String },
    Sent,
    Refuse { said: String },
    Unclear,
    Keep { said: String },
    Gone { receipt: bool, announce: bool },
}

/// 那台接上：逐句该做的（交进来的先后）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxDueAsk {
    pub items: Vec<OutboxItem>,
    #[cfg_attr(test, ts(type = "number"))]
    pub now: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub enum OutboxDue {
    Resend,
    AskWithdraw,
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxDues {
    pub due: Vec<OutboxDue>,
}

/// 撤一句：问不问那台（[`WithdrawPlan`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxWithdraw {
    Ignore,
    Back,
    /// 本地拿掉、字不回框，框下照摆 `said`（送没送进说不清那一句）。
    LostUnclear {
        said: String,
    },
    Ask {
        resumed: bool,
    },
}

/// 撤那一问的答复：`answer` 读到的撤回包；没答复 ⇒ `null`、`said` 是那一问回来的那一句。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxWithdrawAsk {
    pub resumed: bool,
    pub answer: Option<QueueCancelled>,
    pub said: String,
}

/// 撤一句的结局（[`WithdrawEnd`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxWithdrawEnd {
    Back,
    In { said: String },
    Lost { said: String, keep: bool },
}

/// 那台此刻断着时它机器成品里的两句（[`Down`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxDown {
    pub held_said: String,
    pub withdraw_held: String,
}

/// 输入框上方那一排：`down` ＝ 那台此刻断着（连着 ⇒ `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxRowsAsk {
    pub items: Vec<OutboxItem>,
    pub down: Option<OutboxDown>,
    #[cfg_attr(test, ts(type = "number"))]
    pub now: i64,
}

/// 那一排里的一句与它的色调（`face_core::outbox::Row` · [`Tone`]）只住契约一份：桌面成品与这一口同一个类型。
pub use cmd_wire::sessions::record::queue::{OutboxRow, OutboxTone};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxRows {
    pub rows: Vec<OutboxRow>,
}

/// 编辑框那几句：`to` 那几句（被编辑的那一句的 uuid）里哪几句的上一版还撤着 · 送没送进说不清。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxEditsAsk {
    pub items: Vec<OutboxItem>,
    pub to: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(
    test,
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboxEdits {
    /// ［回退并发送］灰着：上一版还撤着（`face_core::outbox::edit_held`）。
    pub held: Vec<String>,
    /// ［回退并发送］灰着：上一版送没送进说不清（`face_core::outbox::edit_unclear`）。
    pub unclear: Vec<String>,
}

/// 入参读得动 ⇒ 交 `f`、回它那一份的 JSON；读不动 ⇒ 空串。
fn pure<A: DeserializeOwned, R: Serialize>(input: &str, f: impl FnOnce(A) -> R) -> String {
    serde_json::from_str::<A>(input)
        .ok()
        .and_then(|a| serde_json::to_string(&f(a)).ok())
        .unwrap_or_default()
}

/// `Core.outboxPutTry`：投一句的回包（[`OutboxPutReply`]）⇒ 那一问的结局（[`OutboxPutTry`]）。
pub fn put_try_json(reply: &str) -> String {
    pure(reply, |r: OutboxPutReply| {
        let r = match &r {
            OutboxPutReply::Receipt { said } => PutReply::Receipt { said },
            OutboxPutReply::Code { code, said } => PutReply::Code { code, said },
            OutboxPutReply::NoAnswer { said } => PutReply::NoAnswer { said },
        };
        match outbox::put_try(r) {
            PutTry::Receipt { said } => OutboxPutTry::Receipt { said },
            PutTry::Refused { said } => OutboxPutTry::Refused { said },
            PutTry::NoReceipt { said } => OutboxPutTry::NoReceipt { said },
            PutTry::Cut => OutboxPutTry::Cut,
        }
    })
}

/// 那一问的结局（`cut` 照读名单那一问定）⇒ 交一次的结局；`cut` 却没交读名单那一问 ⇒ 当读不成（空串那一句）。
fn end_of(tried: OutboxPutTry, read: Option<&OutboxRead>, id: &str) -> PutEnd {
    let tried = match tried {
        OutboxPutTry::Receipt { said } => PutTry::Receipt { said },
        OutboxPutTry::Refused { said } => PutTry::Refused { said },
        OutboxPutTry::NoReceipt { said } => PutTry::NoReceipt { said },
        OutboxPutTry::Cut => PutTry::Cut,
    };
    tried.end().unwrap_or_else(|| match read {
        Some(OutboxRead::List { list }) => outbox::after_cut(Ok(list), id),
        Some(OutboxRead::Failed { said }) => outbox::after_cut(Err(said), id),
        None => outbox::after_cut(Err(""), id),
    })
}

/// `Core.outboxSettle`：交一次的结局落到那一句上（[`OutboxSettleAsk`] ⇒ [`OutboxSettle`]）。
pub fn settle_json(ask: &str) -> String {
    pure(ask, |a: OutboxSettleAsk| {
        let at = match a.at {
            OutboxWhere::Here => Where::Here,
            OutboxWhere::WentIn => Where::WentIn,
            OutboxWhere::Recalled => Where::Recalled,
            OutboxWhere::Dropped => Where::Dropped,
        };
        match outbox::settle(at, end_of(a.tried, a.read.as_ref(), &a.id)) {
            Settle::Land { said } => OutboxSettle::Land { said },
            Settle::Sent => OutboxSettle::Sent,
            Settle::Refuse { said } => OutboxSettle::Refuse { said },
            Settle::Unclear => OutboxSettle::Unclear,
            Settle::Keep { said } => OutboxSettle::Keep { said },
            Settle::Gone { receipt, announce } => OutboxSettle::Gone { receipt, announce },
        }
    })
}

/// `Core.outboxDue`：那台接上，逐句重交 · 接着问撤 · 不动（[`OutboxDueAsk`] ⇒ [`OutboxDues`]）。
pub fn due_json(ask: &str) -> String {
    pure(ask, |a: OutboxDueAsk| OutboxDues {
        due: a
            .items
            .iter()
            .map(|i| match outbox::due(&i.line(), i.live(), a.now) {
                Due::Resend => OutboxDue::Resend,
                Due::AskWithdraw => OutboxDue::AskWithdraw,
                Due::Leave => OutboxDue::Leave,
            })
            .collect(),
    })
}

/// `Core.outboxWithdrawPlan`：撤一句问不问那台（[`OutboxItem`] ⇒ [`OutboxWithdraw`]）。
pub fn withdraw_plan_json(item: &str) -> String {
    pure(item, |i: OutboxItem| {
        match outbox::withdraw_plan(&i.line(), i.live()) {
            WithdrawPlan::Ignore => OutboxWithdraw::Ignore,
            WithdrawPlan::Back => OutboxWithdraw::Back,
            WithdrawPlan::LostUnclear => OutboxWithdraw::LostUnclear {
                said: copy_core::copy_text("beQueue.said.unclear", &[]),
            },
            WithdrawPlan::Ask { resumed } => OutboxWithdraw::Ask { resumed },
        }
    })
}

/// `Core.outboxWithdrawEnd`：撤那一问的答复 ⇒ 结局（[`OutboxWithdrawAsk`] ⇒ [`OutboxWithdrawEnd`]）。
pub fn withdraw_end_json(ask: &str) -> String {
    pure(ask, |a: OutboxWithdrawAsk| {
        let reply = a.answer.as_ref().ok_or(a.said.as_str());
        match outbox::withdraw_end(a.resumed, reply) {
            WithdrawEnd::Back => OutboxWithdrawEnd::Back,
            WithdrawEnd::In { said } => OutboxWithdrawEnd::In { said },
            WithdrawEnd::Lost { said, keep } => OutboxWithdrawEnd::Lost { said, keep },
        }
    })
}

/// `Core.outboxRows`：输入框上方那一排（[`OutboxRowsAsk`] ⇒ [`OutboxRows`]）。
pub fn rows_json(ask: &str) -> String {
    pure(ask, |a: OutboxRowsAsk| {
        let down = a.down.as_ref().map(|d| Down {
            held_said: &d.held_said,
            withdraw_held: &d.withdraw_held,
        });
        OutboxRows {
            rows: a
                .items
                .iter()
                .map(|i| {
                    let r = outbox::row(&i.line(), i.live(), down, a.now);
                    OutboxRow {
                        id: r.id,
                        text: r.text,
                        said: r.said,
                        tone: match r.tone {
                            Tone::Plain => OutboxTone::Plain,
                            Tone::Faint => OutboxTone::Faint,
                            Tone::Refused => OutboxTone::Refused,
                        },
                        withdrawable: r.withdrawable,
                    }
                })
                .collect(),
        }
    })
}

/// `Core.outboxEdits`：编辑框［回退并发送］灰不灰（[`OutboxEditsAsk`] ⇒ [`OutboxEdits`]）。
pub fn edits_json(ask: &str) -> String {
    pure(ask, |a: OutboxEditsAsk| {
        let lines: Vec<Line> = a.items.iter().map(OutboxItem::line).collect();
        let pick = |f: fn(&[Line], &str) -> bool| {
            a.to.iter()
                .filter(|t| f(&lines, t))
                .cloned()
                .collect::<Vec<_>>()
        };
        OutboxEdits {
            held: pick(outbox::edit_held),
            unclear: pick(outbox::edit_unclear),
        }
    })
}

#[cfg(test)]
mod tests {
    //! 只钉接线：每一口的 JSON 进 · 出照形状，回的跟直调 `face_core::outbox` 同一份。「怎么判」由核心判据管
    //! （`tests/common/face-core/outbox_tests.rs`），这里不再列判法。
    use super::*;
    use cmd_wire::sessions::record::queue::{QueueItem, QueueState, PUT_NO_RECEIPT, PUT_READ_LIST};
    use serde_json::{json, Value};

    fn item(id: &str) -> Value {
        json!({"id": id, "sid": "s1", "text": format!("t-{id}"), "rewind": null, "bornMs": null, "refused": null,
               "withdrawing": false, "unclear": false, "handed": true, "opening": false, "flying": false, "asking": false})
    }

    fn with(mut v: Value, k: &str, x: Value) -> Value {
        v[k] = x;
        v
    }

    fn back(s: String) -> Value {
        serde_json::from_str(&s).unwrap_or_else(|_| panic!("回的不是 JSON：{s:?}"))
    }

    #[test]
    fn put_try_classifies_through_the_core() {
        let no_receipt = PUT_NO_RECEIPT[0];
        let cut = PUT_READ_LIST[0];
        let cases = [
            (
                json!({"kind": "receipt", "said": "q"}),
                json!({"kind": "receipt", "said": "q"}),
            ),
            (
                json!({"kind": "code", "code": no_receipt, "said": "o"}),
                json!({"kind": "noReceipt", "said": "o"}),
            ),
            (
                json!({"kind": "code", "code": cut, "said": "c"}),
                json!({"kind": "cut"}),
            ),
            (
                json!({"kind": "code", "code": "queue_full", "said": "full"}),
                json!({"kind": "refused", "said": "full"}),
            ),
            (
                json!({"kind": "noAnswer", "said": "down"}),
                json!({"kind": "noReceipt", "said": "down"}),
            ),
        ];
        for (reply, want) in cases {
            assert_eq!(back(put_try_json(&reply.to_string())), want, "{reply}");
        }
    }

    fn queued(id: &str, said: &str) -> QueueItem {
        QueueItem {
            seq: Some(1),
            id: id.into(),
            end: "monitor".into(),
            text: "t".into(),
            attachments: vec![],
            rewind: None,
            state: QueueState::Queued,
            said: said.into(),
        }
    }

    #[test]
    fn settle_reads_the_list_after_cut_and_follows_where() {
        let list = |items: Vec<QueueItem>, sent: Vec<&str>| json!({"kind": "list", "list": QueueList { items, sent: sent.into_iter().map(Into::into).collect() }});
        let ask = |at: &str, tried: Value, read: Value| {
            json!({"at": at, "tried": tried, "read": read, "id": "a"}).to_string()
        };
        let cut = json!({"kind": "cut"});
        let cases = [
            (
                ask("here", json!({"kind": "receipt", "said": "q"}), Value::Null),
                json!({"kind": "land", "said": "q"}),
            ),
            (
                ask(
                    "here",
                    json!({"kind": "refused", "said": "no"}),
                    Value::Null,
                ),
                json!({"kind": "refuse", "said": "no"}),
            ),
            (
                ask(
                    "here",
                    json!({"kind": "noReceipt", "said": "z"}),
                    Value::Null,
                ),
                json!({"kind": "keep", "said": "z"}),
            ),
            (
                ask("here", cut.clone(), list(vec![], vec!["a"])),
                json!({"kind": "sent"}),
            ),
            (
                ask("here", cut.clone(), list(vec![queued("a", "排着")], vec![])),
                json!({"kind": "land", "said": "排着"}),
            ),
            (
                ask("here", cut.clone(), list(vec![], vec![])),
                json!({"kind": "unclear"}),
            ),
            (
                ask(
                    "here",
                    cut.clone(),
                    json!({"kind": "failed", "said": "读不成"}),
                ),
                json!({"kind": "keep", "said": "读不成"}),
            ),
            (
                ask(
                    "wentIn",
                    json!({"kind": "receipt", "said": "q"}),
                    Value::Null,
                ),
                json!({"kind": "gone", "receipt": true, "announce": false}),
            ),
            (
                ask(
                    "recalled",
                    json!({"kind": "receipt", "said": "q"}),
                    Value::Null,
                ),
                json!({"kind": "gone", "receipt": false, "announce": false}),
            ),
            (
                ask(
                    "dropped",
                    json!({"kind": "refused", "said": "no"}),
                    Value::Null,
                ),
                json!({"kind": "gone", "receipt": false, "announce": true}),
            ),
        ];
        for (a, want) in cases {
            assert_eq!(back(settle_json(&a)), want, "{a}");
        }
    }

    #[test]
    fn due_goes_line_by_line_in_order() {
        let a = json!({"items": [
            item("a"),
            with(item("b"), "withdrawing", json!(true)),
            with(item("c"), "flying", json!(true)),
            with(item("d"), "refused", json!("")),
        ], "now": 0});
        assert_eq!(
            back(due_json(&a.to_string())),
            json!({"due": ["resend", "askWithdraw", "leave", "leave"]})
        );
    }

    #[test]
    fn withdraw_plan_and_end_go_through_the_core() {
        let plan = |v: Value| back(withdraw_plan_json(&v.to_string()));
        assert_eq!(plan(item("a")), json!({"kind": "ask", "resumed": false}));
        assert_eq!(
            plan(with(item("a"), "handed", json!(false))),
            json!({"kind": "back"})
        );
        assert_eq!(
            plan(with(item("a"), "unclear", json!(true))),
            json!({"kind": "lostUnclear", "said": copy_core::copy_text("beQueue.said.unclear", &[])})
        );
        assert_eq!(
            plan(with(item("a"), "opening", json!(true))),
            json!({"kind": "ignore"})
        );

        let end = |v: Value| back(withdraw_end_json(&v.to_string()));
        let q = QueueList::default();
        assert_eq!(
            end(
                json!({"resumed": false, "answer": {"cancelled": true, "said": "撤了", "queue": q}, "said": ""})
            ),
            json!({"kind": "back"})
        );
        assert_eq!(
            end(
                json!({"resumed": false, "answer": {"cancelled": false, "said": "在送", "queue": q}, "said": ""})
            ),
            json!({"kind": "in", "said": "在送"})
        );
        assert_eq!(
            end(json!({"resumed": true, "answer": null, "said": "断了"})),
            json!({"kind": "lost", "said": "断了", "keep": true})
        );
    }

    #[test]
    fn rows_are_the_core_rows() {
        let items = vec![
            item("a"),
            with(item("b"), "flying", json!(true)),
            with(item("c"), "refused", json!("full")),
        ];
        let down = json!({"heldSaid": "离线", "withdrawHeld": "撤着"});
        let got = back(rows_json(
            &json!({"items": items, "down": down, "now": 0}).to_string(),
        ));
        let lines: Vec<OutboxItem> = items
            .iter()
            .map(|v| serde_json::from_value(v.clone()).unwrap())
            .collect();
        let d = Down {
            held_said: "离线",
            withdraw_held: "撤着",
        };
        let want: Vec<Value> = lines
            .iter()
            .map(|i| {
                let r = outbox::row(&i.line(), i.live(), Some(d), 0);
                json!({"id": r.id, "text": r.text, "said": r.said, "tone": r.tone, "withdrawable": r.withdrawable})
            })
            .collect();
        assert_eq!(got, json!({"rows": want}));
        assert_eq!(got["rows"][2]["tone"], json!("refused"));
    }

    #[test]
    fn edits_pick_held_and_unclear_by_uuid() {
        let rw = |to: &str| json!({"to": to, "how": "conversation", "when": "now"});
        let items = vec![
            with(
                with(item("a"), "rewind", rw("u1")),
                "withdrawing",
                json!(true),
            ),
            with(with(item("b"), "rewind", rw("u2")), "unclear", json!(true)),
            with(
                with(
                    with(item("c"), "rewind", rw("u3")),
                    "withdrawing",
                    json!(true),
                ),
                "refused",
                json!("x"),
            ),
        ];
        let got = back(edits_json(
            &json!({"items": items, "to": ["u1", "u2", "u3", "u4"]}).to_string(),
        ));
        assert_eq!(got, json!({"held": ["u1"], "unclear": ["u2"]}));
    }

    /// 那一排的一行只住契约一份（`cmd_wire::sessions::record::queue`）：这里回的就是那个类型，不另立同名的一份。
    #[test]
    fn rows_are_the_wire_row() {
        fn wire(r: OutboxRows) -> Vec<cmd_wire::sessions::record::queue::OutboxRow> {
            r.rows
        }
        let tone: cmd_wire::sessions::record::queue::OutboxTone = OutboxTone::Faint;
        assert_eq!(serde_json::to_value(tone).ok(), Some(json!("faint")));
        assert!(wire(OutboxRows { rows: vec![] }).is_empty());
    }

    #[test]
    fn an_unreadable_ask_answers_empty() {
        for f in [
            put_try_json,
            settle_json,
            due_json,
            withdraw_plan_json,
            withdraw_end_json,
            rows_json,
            edits_json,
        ] {
            assert_eq!(f("{"), "");
            assert_eq!(f("{\"bogus\": 1}"), "");
        }
    }
}
