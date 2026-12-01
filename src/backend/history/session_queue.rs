//! 会话输入队：往一条会话说的每一句（聊天 ➤ · 压缩 · 清空 · Skill · 别的 agent 发来的）都排进那条会话的这一条队。
//! 队住会话所在那台（主人），一条会话一份 `~/.cc-monitor/session-queue/<sid>.json`；后端自己的状态（删了会丢）。
//!
//! - **序号**：放进队那一下由主人发，`nextSeq` 落盘、单调递增，重启接着数；先后只看序号；投一句不带发件端的几点，
//!   各台的钟歪多少都进不来，发件端也不交自己数的序号：照到达先后排。主人自己的钟只用来判认定要送那一刻 · 去重记多久。
//! - **去重**：在名单里的同 id 再投只入队一次，回那一条此刻的样子；撤过的 id 按时间留 [`SEEN_KEEP_MS`]（先撤后到不再送）。投过的编号记在结局簿（`session-queue-put` 那一格，[`PUT_CMD`]），入口照它认已离队的（[`recall`]）。
//! - **撤**：排着 · 未送达的撤得了（未送达的撤 ＝ 从名单里拿掉）；投递已交出去的（在送）· 送过的撤不了（`cancelled: false`）；
//!   已送进的撤不回、从名单拿掉、进 `sent`（当送进去了）；没见过的 id 记作撤过（先撤后到不再送）。回包带那台写好的一句。
//! - **已送进**：送进终端不等于 agent 收下了（在跑一轮时字先压在它的输入框里、轮完才写进记录）⇒ 投递只标已送进（[`handed`]），
//!   名单照列；watcher 读到记录里人说的那一句交 [`heard_line`]，认出（[`Book::heard`]）才摘掉、进 `sent`。闲着过了 [`HEARD_MS`]
//!   还没认出（[`unheard_at`]）⇒ 那一句换成没见到（[`mark_unheard`]），不重送、不再占队位（名单只留最近 [`UNHEARD_KEEP`] 条）。
//! - **会话结束**：没送的（排着）全标未送达、留在名单里给发件人看（[`end`]）；已送进的当场记没认出（不占位，之后读到照认）。
//! - **投递口**（`faces/sessions/record/session_queue_deliver.rs` 那条线程用）：[`sids`] 这台有队的会话 · [`due`] 交排在最前、还没送的那一条
//!   · [`handed`] 送进终端了、标已送进 · [`give_up`] 送不进去标未送达 · [`end`] 会话结束 · [`mark_box`] 记下屏上开没开着框（排着的那几条那一句跟着说等需手动）· [`mark_turn`] 编辑已发的那一句在等这一轮 · [`take`] 认定要送那一下标在送 · [`untake`] 收回成排着 · [`settle_sending`] 起来时把留着在送的当已送
//!   · [`step`] 排在最前那一条此刻送不送（纯判定；不碰盘、不送字，投递那一遍住 faces 是因为送那一下要同时用 control 与 observe）。
//! - watcher 看见队目录动了：[`sids_touched`] 哪几条 · [`changed`] 推的那一帧。
//! - 全仓唯一的写口在这里：读—改—写在那个目录的跨进程锁里、原子换。读不出来（坏了 · 更新的版本）⇒ `queue_unreadable`，不覆盖。

use crate::common::own_state::{Doc, Read};
use crate::common::said::Said;
use crate::platform::fs::Own;
use cmd_wire::sessions::record::queue::{
    QueueCancelled, QueueItem, QueueList, QueuePut, QueuePutOutcome, QueueState,
    SessionQueuePutReq, SEEN_KEEP_MS,
};
use copy_core::copy_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// 名单的 `sent` 留最近几个在记录里认出（或撤已送进）的 id。
pub(crate) const SENT_KEEP: usize = 32;
/// 一条会话的队里最多几条（排着 · 已送进 · 未送达合计；记了没见到的不算，[`UNHEARD_KEEP`]）。
pub(crate) const ITEMS_MAX: usize = 256;
/// 已送进、记了没见到的（[`Book::mark_unheard`] · 会话结束）不占队位，名单里只留最近这几条给人看（序号大的）；再多 ⇒ 拿掉序号小的
/// （编号照旧记在结局簿里）。
pub(crate) const UNHEARD_KEEP: usize = 32;
/// 一句最长多少字节。
pub(crate) const TEXT_MAX: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024,
    over: cap_core::Over::Reject,
};
/// 队文件所在那一层（相对家目录）。
pub const DIR_REL: &str = relay_route_core::SESSION_QUEUE_DIR_REL;

/// 一条会话的那一份：状态（读不懂 · 比这一版新 ⇒ 不覆盖；落点 · 版本 · 读上限照表，上限 ＝ 满队 × 最长一句留余量）。
const DOC: Doc<Book> = backend_common::upgrade!(relay_route_core::SESSION_QUEUE_FILE, [v1_to_v2]);

/// 盘上那一份（顶层 `version` 由读写口带）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Book {
    /// 下一条放进队的序号。
    next_seq: u64,
    /// 旧版记下的见过的 id 与记下那一刻：只读、不再添（编号记在结局簿，`session-queue-put` 那一格），照 [`SEEN_KEEP_MS`] 忘完为止；
    /// 这一格连同它的几处判在 5.4.0 删（同读下限 1 那一步）。
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    seen: VecDeque<Kept>,
    /// 还在名单里的那几条（排着 · 已送进 · 未送达），照到达先后。
    #[serde(default)]
    items: Vec<Entry>,
    /// 最近在记录里认出（或撤已送进）的那几条的 id（先进先出，留 [`SENT_KEEP`] 个）。
    #[serde(default)]
    sent: VecDeque<String>,
    /// 撤过的 id 与记下那一刻（先进先出，留 [`SEEN_KEEP_MS`]）：见过却不在名单 · 不在这里 ⇒ 送过了（`sent` 只留最近几个）。
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    cancelled: VecDeque<Kept>,
    /// 那条会话屏上此刻开着批准 · 问答框（投递线程每一遍读活会话表那一态记下，[`mark_box`]；变了才写盘 ⇒ 名单跟着推）：
    /// 排着的那几条那一句说「需手动 · 答完再送」。旧版不认这一格 ⇒ 照常读（不带 ＝ 没开框）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    boxed: bool,
}

/// 记着的一个 id（见过 · 撤过）：哪一个 ＋ 记下那一刻（主人的钟）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    id: String,
    ms: i64,
}

/// 盘上的一条：线上那几格 ＋ 到主人这台的时刻（主人的钟）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seq: Option<u64>,
    id: String,
    end: String,
    arrived_ms: i64,
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<String>,
    /// 编辑已发的那一句：投递时先退到那一句之前（`control/sessions/launch/rewind.rs`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rewind: Option<cmd_wire::sessions::launch::rewind::Rewind>,
    state: QueueState,
    /// 标未送达时说的为什么：投递那一下交的那一句，或会话结束那一句；每条未送达都带；排着的没有这一格。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    /// 编辑已发的那一句、回退那一串读屏见在出字回了「等」：从几点起在等这一轮（主人的钟，[`Book::mark_turn`]）。旧版不认这一格 ⇒ 照常读。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turn_since_ms: Option<i64>,
    /// 等这一轮过了 [`TURN_LONG_MS`]：那一句改说久未结束。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    turn_long: bool,
    /// 投递认定要送那一刻（主人的钟，[`Book::take`] 记）：已送进的只认这一刻之后记录里人说的。旧版不认这一格 ⇒ 照常读（缺 ⇒ 照到达那一刻）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    taken_ms: Option<i64>,
    /// 已送进、闲着过了 [`HEARD_MS`] 还没在记录里认出（[`Book::mark_unheard`]）：那一句改说没见到。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unheard: bool,
    /// 投递已认定要送、交出去了（[`Book::take`]，锁里标）：名单不列、撤不了；送进了标已送进，回「等」· 命令级错收回（[`Book::untake`]）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    sending: bool,
}

impl Entry {
    /// 认定要送那一刻；没记（进程在送时没了、旧版没这一格）⇒ 到达那一刻（只会更早：宁可多认一句也不漏认）。
    fn taken(&self) -> i64 {
        self.taken_ms.unwrap_or(self.arrived_ms)
    }

    /// 记录里可能出现它（[`Book::heard`] 认的那几条）：已送进的，连同在送的（记录那一行可能比 `handed` 先到）。
    fn may_show_up(&self) -> bool {
        self.state == QueueState::Handed || (self.sending && self.state == QueueState::Queued)
    }
}

impl Default for Book {
    fn default() -> Self {
        Book {
            next_seq: 1,
            seen: VecDeque::new(),
            items: Vec::new(),
            sent: VecDeque::new(),
            cancelled: VecDeque::new(),
            boxed: false,
        }
    }
}

/// 投一条没成的原因（[`Book::put`] 交出来，由写口换成码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// 队满了。
    Full,
    /// 那一句太长。
    TooLong,
}

/// 撤一条的结局（[`Book::cancel`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cancel {
    /// 撤了（或早撤过 · 先撤后到记作撤过）：这一句不会送进会话。
    Done,
    /// 投递已把它交出去、正在送：撤不回。
    Sending,
    /// 已送进会话：撤不回。
    Sent,
}

impl Cancel {
    /// 回包里那一句（会话那台写好，两端照原样画）。
    fn said(self) -> String {
        match self {
            Cancel::Done => copy_text("beQueue.cancel.done", &[]),
            Cancel::Sending => copy_text("beQueue.cancel.sending", &[]),
            Cancel::Sent => copy_text("beQueue.cancel.sent", &[]),
        }
    }
}

impl Book {
    fn saw(&self, id: &str) -> bool {
        self.seen.iter().any(|s| s.id == id)
    }

    fn was_cancelled(&self, id: &str) -> bool {
        self.cancelled.iter().any(|s| s.id == id)
    }

    /// 记下 `id` 撤过（之后同 id 的投回 `Seen`、说已取消）。
    fn mark_cancelled(&mut self, id: &str, now_ms: i64) {
        self.cancelled.push_back(Kept {
            id: id.to_string(),
            ms: now_ms,
        });
    }

    /// 忘掉记了超过 [`SEEN_KEEP_MS`] 的 id（见过 · 撤过；照记下先后，最早的在前）。
    fn forget(&mut self, now_ms: i64) {
        for kept in [&mut self.seen, &mut self.cancelled] {
            while kept
                .front()
                .is_some_and(|k| k.ms.saturating_add(SEEN_KEEP_MS) < now_ms)
            {
                kept.pop_front();
            }
        }
    }

    /// 投一条：照到达先后放进队、当场发序号。
    pub(crate) fn put(
        &mut self,
        req: &SessionQueuePutReq,
        now_ms: i64,
    ) -> Result<QueuePut, Refused> {
        self.forget(now_ms);
        if let Some(seen) = self.recall(&req.id) {
            return Ok(seen);
        }
        if req.text.len() > TEXT_MAX.as_len() {
            return Err(Refused::TooLong);
        }
        if self.items.iter().filter(|e| !e.unheard).count() >= ITEMS_MAX {
            return Err(Refused::Full);
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.items.push(Entry {
            seq: Some(seq),
            id: req.id.clone(),
            end: req.end.clone(),
            arrived_ms: now_ms,
            text: req.text.clone(),
            attachments: req.attachments.clone(),
            rewind: req.rewind.clone(),
            state: QueueState::Queued,
            why: None,
            turn_since_ms: None,
            turn_long: false,
            taken_ms: None,
            unheard: false,
            sending: false,
        });
        Ok(self.receipt(self.items.len() - 1, QueuePutOutcome::Queued))
    }

    /// 队里认得的 `id` 此刻的样子（回 `Seen`）：在名单里 ⇒ 那一条此刻的样子；撤过 ⇒ 已取消；在 `sent` 里 · 旧版记的见过里 ⇒ 已送进；
    /// 都不在 ⇒ `None`（队这一份认不出：送过与没见过分不开，归结局簿判）。
    pub(crate) fn recall(&self, id: &str) -> Option<QueuePut> {
        if let Some(i) = self.items.iter().position(|e| e.id == id) {
            return Some(self.receipt(i, QueuePutOutcome::Seen));
        }
        let said = if self.was_cancelled(id) {
            copy_text("reason.op.cancelled", &[])
        } else if self.sent.iter().any(|s| s == id) || self.saw(id) {
            copy_text("beQueue.said.sent", &[])
        } else {
            return None;
        };
        Some(QueuePut {
            outcome: QueuePutOutcome::Seen,
            seq: None,
            said,
        })
    }

    fn receipt(&self, i: usize, outcome: QueuePutOutcome) -> QueuePut {
        let e = &self.items[i];
        QueuePut {
            outcome,
            seq: e.seq,
            said: self.said_of(e),
        }
    }

    /// 那一条此刻在等什么（回执 · 名单每条同一句；不说第几、不分哪一端）：排着、屏上开着框 ⇒ 需手动 · 答完再送；
    /// 编辑已发的那一句在等这一轮 ⇒ 等这一轮完再退（过了 [`TURN_LONG_MS`] ⇒ 那一轮久未结束 · 可撤了改选现在退）；
    /// 别的排着 ⇒ 发送中 · 等确认；未送达 ⇒ 标它那一下写的为什么（投递交的 · 会话结束那一句）。
    fn said_of(&self, e: &Entry) -> String {
        match e.state {
            QueueState::Queued if self.boxed => copy_text("beQueue.said.waitBox", &[]),
            QueueState::Queued if e.turn_long => copy_text("beQueue.said.turnLong", &[]),
            QueueState::Queued if e.turn_since_ms.is_some() => {
                copy_text("beQueue.said.waitTurn", &[])
            }
            QueueState::Queued => copy_text("beQueue.said.confirming", &[]),
            QueueState::Handed if e.unheard => copy_text("beQueue.said.unheard", &[]),
            QueueState::Handed => copy_text("beQueue.said.handed", &[]),
            // 盘上没存原因的（这一格加进来之前标的）照实说没留存，不画空。
            QueueState::Undelivered => e
                .why
                .clone()
                .unwrap_or_else(|| copy_text("beQueue.said.noWhy", &[])),
        }
    }

    /// 名单里的一条（带会话那台写好的那一句）。
    fn item(&self, e: &Entry) -> QueueItem {
        QueueItem {
            seq: e.seq,
            id: e.id.clone(),
            end: e.end.clone(),
            text: e.text.clone(),
            attachments: e.attachments.clone(),
            rewind: e.rewind.clone(),
            state: e.state,
            said: self.said_of(e),
        }
    }

    /// 记下屏上此刻开没开着框（队空着 ⇒ 记成没开：免得空队跟着框开合来回写盘）。变了 ⇒ `true`。
    pub(crate) fn set_boxed(&mut self, boxed: bool) -> bool {
        let now = boxed && !self.items.is_empty();
        let changed = self.boxed != now;
        self.boxed = now;
        changed
    }

    /// 编辑已发的那一句 `id` 此刻在等这一轮（回退那一串读屏见在出字）：头一回记下几点起；等过 [`TURN_LONG_MS`] 记上久了。
    /// 不在排着 · 没变 ⇒ `false`。
    pub(crate) fn mark_turn(&mut self, id: &str, now_ms: i64) -> bool {
        let Some(e) = self
            .items
            .iter_mut()
            .find(|e| e.id == id && e.state == QueueState::Queued)
        else {
            return false;
        };
        let before = (e.turn_since_ms, e.turn_long);
        let since = *e.turn_since_ms.get_or_insert(now_ms);
        e.turn_long = now_ms >= since.saturating_add(TURN_LONG_MS);
        before != (e.turn_since_ms, e.turn_long)
    }

    /// 撤一条：在名单里（排着 · 未送达）⇒ 拿掉、记作撤过；投递已交出去（在送）⇒ 不动；已送进 ⇒ 撤不回，从名单拿掉、进 `sent`
    /// （当送进去了）；送过（`sent` 里 · 旧版见过里 · 结局簿说投过 `put_before`）⇒ 不动；撤过 · 没见过（先撤后到）⇒ 记作撤过
    /// （之后同 id 的投回 `Seen`、不入队）。
    pub(crate) fn cancel(&mut self, id: &str, now_ms: i64, put_before: bool) -> Cancel {
        self.forget(now_ms);
        if let Some(i) = self.items.iter().position(|e| e.id == id) {
            if self.items[i].sending {
                return Cancel::Sending;
            }
            if self.items[i].state == QueueState::Handed {
                self.landed(i);
                return Cancel::Sent;
            }
            self.items.remove(i);
            self.boxed &= !self.items.is_empty();
            self.mark_cancelled(id, now_ms);
            return Cancel::Done;
        }
        if self.was_cancelled(id) {
            return Cancel::Done;
        }
        if put_before || self.saw(id) || self.sent.iter().any(|s| s == id) {
            return Cancel::Sent;
        }
        self.mark_cancelled(id, now_ms);
        Cancel::Done
    }

    /// 投递认定要送那一下（锁里）：`id` 还排着、没交出去 ⇒ 标在送、记下这一刻、`true`；不在（撤了 · 已在送）⇒ `false`，不送。
    pub(crate) fn take(&mut self, id: &str, now_ms: i64) -> bool {
        match self
            .items
            .iter_mut()
            .find(|e| e.id == id && e.state == QueueState::Queued && !e.sending)
        {
            Some(e) => {
                e.sending = true;
                e.taken_ms = Some(now_ms);
                true
            }
            None => false,
        }
    }

    /// 送那一下回「等」· 命令级错：交出去的那一条收回成排着（下一遍再判）。
    pub(crate) fn untake(&mut self, id: &str) {
        if let Some(e) = self.items.iter_mut().find(|e| e.id == id) {
            e.sending = false;
        }
    }

    /// 盘上留着在送的（进程在送的那一刻没了）：照「不知道送没送到 ⇒ 不重送」当已送进，照接着等认。
    pub(crate) fn settle_sending(&mut self) {
        let left: Vec<String> = self
            .items
            .iter()
            .filter(|e| e.sending)
            .map(|e| e.id.clone())
            .collect();
        for id in left {
            self.handed(&id);
        }
    }

    /// 会话结束：没送的（排着）全标未送达；已送进的当场记没认出（不再占位；之后读到那一行照认）。
    pub(crate) fn end(&mut self, now_ms: i64) {
        self.forget(now_ms);
        let ended = copy_text("beQueue.said.ended", &[]);
        for e in &mut self.items {
            match e.state {
                QueueState::Undelivered => {}
                // 会话结束了：记录里不会再多出它 ⇒ 当场记没认出、不再占位（之后读到收尾那几行照样认）。
                QueueState::Handed => e.unheard = true,
                _ => {
                    e.state = QueueState::Undelivered;
                    e.why = Some(ended.clone());
                }
            }
        }
        self.trim_unheard();
    }

    /// 记了没认出的只在名单里留最近 [`UNHEARD_KEEP`] 条（序号大的）；再多 ⇒ 拿掉序号小的（编号照旧记在结局簿里，同编号重交照它回）。
    fn trim_unheard(&mut self) {
        while self.items.iter().filter(|e| e.unheard).count() > UNHEARD_KEEP {
            let Some(i) = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, e)| e.unheard)
                .min_by_key(|(_, e)| e.seq)
                .map(|(i, _)| i)
            else {
                break;
            };
            self.items.remove(i);
        }
        self.boxed &= !self.items.is_empty();
    }

    /// 排在最前、还没送的那一条。
    pub(crate) fn next_due(&self) -> Option<QueueItem> {
        self.items
            .iter()
            .filter(|e| e.state == QueueState::Queued && !e.sending)
            .min_by_key(|e| e.seq)
            .map(|e| self.item(e))
    }

    /// 那一条送不进去（恢复没成 · 附件没了 · 不归我们 · 没退成）：标未送达、留给发件人看；`why` ＝ 投递那一下说的为什么。不在排着 ⇒ `false`。
    pub(crate) fn give_up(&mut self, id: &str, why: String) -> bool {
        let Some(e) = self
            .items
            .iter_mut()
            .find(|e| e.id == id && e.state == QueueState::Queued)
        else {
            return false;
        };
        e.state = QueueState::Undelivered;
        e.why = Some(why);
        e.sending = false;
        true
    }

    /// 排队那一句（状态行 `queue` 那一格）：还在等的（排着）合计 N 条；一条都没有 ⇒ `None`。
    pub(crate) fn waiting_line(&self) -> Option<String> {
        let n = self
            .items
            .iter()
            .filter(|e| e.state == QueueState::Queued && !e.sending)
            .count();
        (n > 0).then(|| copy_text("beQueue.said.waiting", &[("n", &n.to_string())]))
    }

    /// 那一条送进终端了：标已送进、照列（摘掉归记录里认出，[`Book::heard`]）。不在排着 ⇒ `false`。
    pub(crate) fn handed(&mut self, id: &str) -> bool {
        let Some(e) = self
            .items
            .iter_mut()
            .find(|e| e.id == id && e.state == QueueState::Queued)
        else {
            return false;
        };
        e.state = QueueState::Handed;
        e.sending = false;
        e.taken_ms = Some(e.taken());
        true
    }

    /// 第 `i` 条离队、进 `sent`（记录里认出 · 撤已送进的）。
    fn landed(&mut self, i: usize) {
        let e = self.items.remove(i);
        self.boxed &= !self.items.is_empty();
        self.sent.push_back(e.id);
        while self.sent.len() > SENT_KEEP {
            self.sent.pop_front();
        }
    }

    /// 记录里读到人说的一句 `speech`（那一行的时刻 `at_ms`，同一台的钟）：认已送进 · 在送的那几条里的一条 ⇒ 摘掉、进 `sent`、`true`。
    /// 在送的也认：记录那一行可能比 [`Book::handed`] 先到（借送字恢复会话时头一句当场写进记录 · 编辑已发要等几次重画才回来），
    /// 认出了照样摘掉，晚到的 `handed` 找不到它、不倒退。
    /// 认法：那一刻不早于它认定要送那一刻；两边去掉全部空白之后，那一句是记录那一句的一段（前后空白 · 换行改写 · 拆块 ·
    /// 前头带附件引用都认得出）；那一句去掉空白是空的（只带附件）⇒ 那一刻之后人说的任一条都算。一行只认一条：序号最小的那一条。
    pub(crate) fn heard(&mut self, speech: &str, at_ms: i64) -> bool {
        let said = squash(speech);
        let hit = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| e.may_show_up())
            .filter(|(_, e)| e.taken() <= at_ms)
            .filter(|(_, e)| says(&said, e))
            .min_by_key(|(_, e)| e.seq)
            .map(|(i, _)| i);
        match hit {
            Some(i) => {
                self.landed(i);
                true
            }
            None => false,
        }
    }

    /// 已送进、还没说没见到的那几条：（id, 认定要送那一刻）。投递照它们算等认的期限（[`unheard_at`]）。
    pub(crate) fn awaiting(&self) -> Vec<(String, i64)> {
        self.items
            .iter()
            .filter(|e| e.state == QueueState::Handed && !e.unheard)
            .map(|e| (e.id.clone(), e.taken()))
            .collect()
    }

    /// 已送进的 `id` 等认过了期限：那一句改说没见到（不重送）。不在已送进 · 已记过 ⇒ `false`。
    pub(crate) fn mark_unheard(&mut self, id: &str) -> bool {
        match self
            .items
            .iter_mut()
            .find(|e| e.id == id && e.state == QueueState::Handed && !e.unheard)
        {
            Some(e) => {
                e.unheard = true;
                self.trim_unheard();
                true
            }
            None => false,
        }
    }

    /// 名单：已送进的照序号，排着的照序号，未送达的照序号。
    pub(crate) fn view(&self) -> QueueList {
        let rank = |s: QueueState| match s {
            QueueState::Handed => 0,
            QueueState::Queued => 1,
            QueueState::Undelivered => 2,
        };
        let mut v: Vec<&Entry> = self.items.iter().filter(|e| !e.sending).collect();
        v.sort_by_key(|e| (rank(e.state), e.seq.unwrap_or(0)));
        QueueList {
            items: v.into_iter().map(|e| self.item(e)).collect(),
            sent: self.sent.iter().cloned().collect(),
        }
    }
}

/// 队文件第 1 版 ⇒ 第 2 版：条目摘掉发件端自报的 `atMs`；见过 · 撤过的 id 从一串字换成（编号, 记下那一刻），记下那一刻取升级这一刻
/// （第 1 版没记几点；从这时起算满一整段保留期，宁可多记几天也不早忘）。读下限 1 与这一步在 5.4.0 删（声明表那一行 `floor_raised_in`）。
pub(crate) fn v1_to_v2(mut v: serde_json::Value) -> Result<serde_json::Value, Said> {
    let now = crate::common::time::now_ms() as i64;
    for key in ["seen", "cancelled"] {
        if let Some(ids) = v.get_mut(key).and_then(|a| a.as_array_mut()) {
            for x in ids.iter_mut() {
                if let Some(id) = x.as_str() {
                    *x = serde_json::json!({ "id": id, "ms": now });
                }
            }
        }
    }
    if let Some(items) = v.get_mut("items").and_then(|a| a.as_array_mut()) {
        for it in items.iter_mut().filter_map(|i| i.as_object_mut()) {
            it.remove("atMs");
        }
    }
    Ok(v)
}

/// 去掉全部空白（认记录里那一句用：两边都这样比）。
fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 去掉空白之后短于这么多个字的那一句，要记录那一句整句是它才认（「好」不被之后人说的「好的，继续」认掉）。
pub(crate) const WHOLE_BELOW: usize = 8;

/// 记录里人说的那一句（已去空白，`said`）是不是这一条：不短于 [`WHOLE_BELOW`] ⇒ 是记录那一句的一段就算（空白改写 · 拆块 · 附件引用在前 ·
/// 几句并成一句都认得出）；短于它 ⇒ 整句相等，带附件的许记录那一句以它收尾（引用写在前面）；去掉空白是空的（只带附件）⇒ 任一句都算。
fn says(said: &str, e: &Entry) -> bool {
    let mine = squash(&e.text);
    if mine.is_empty() {
        return true;
    }
    if mine.chars().count() >= WHOLE_BELOW {
        return said.contains(mine.as_str());
    }
    said == mine || (!e.attachments.is_empty() && said.ends_with(mine.as_str()))
}

fn io_failed(s: Said) -> Said {
    crate::common::said::Said::new("io_failed", s)
}

fn unreadable(s: Said) -> Said {
    crate::common::said::Said::new("queue_unreadable", s)
}

/// 现读那一份（不在 ⇒ 空的一份；读不懂 · 版本比这一版新 ⇒ `queue_unreadable`）。
fn load(own: &Own, sid: &str) -> Result<Book, Said> {
    let file = own
        .at_home(DIR_REL)
        .and_then(|d| d.join(&format!("{sid}.json")))
        .map_err(io_failed)?;
    match DOC.read(file.as_path()) {
        Read::Absent => Ok(Book::default()),
        Read::Present(b) => Ok(b),
        Read::Unreadable(why) => Err(unreadable(why)),
    }
}

/// 这台的队目录，不在就建（连家目录那一层）：写口 · 要盯它的（状态行的耳朵）都从这里拿。
pub fn made_dir(own: &Own) -> Result<crate::platform::fs::OwnPath, Said> {
    let home = own.home_dir()?;
    let dir = own.at_home(DIR_REL)?;
    for d in [&home, &dir] {
        own.ensure_dir(d).map_err(|e| {
            Said::with_raw(
                copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &d.as_path().display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                e,
            )
        })?;
    }
    Ok(dir)
}

/// 锁里现读 → `f` 改 → 有变化才原子换；交 `f` 的结果。
fn with_book<R>(
    own: &Own,
    sid: &str,
    f: impl FnOnce(&mut Book) -> Result<R, Said>,
) -> Result<R, Said> {
    let dir = made_dir(own).map_err(io_failed)?;
    let held = own.lock(&dir).map_err(io_failed)?;
    let mut book = load(own, sid)?;
    let before = book.clone();
    let out = f(&mut book)?;
    if book != before {
        DOC.write_named(own, &dir, &format!("{sid}.json"), &held, &book)
            .map_err(io_failed)?;
    }
    Ok(out)
}

/// 投递线程起来那一下：盘上那一份是读得懂的旧版 ⇒ 照这一版写回一次（原文由写口另存 `<sid>.json.v<N>`；升级只在读口那几步）。
/// 写回了 ⇒ `true`；已是这一版 · 不在 ⇒ `false`。
pub fn write_back(own: &Own, sid: &str) -> Result<bool, Said> {
    let dir = made_dir(own).map_err(io_failed)?;
    let held = own.lock(&dir).map_err(io_failed)?;
    let name = format!("{sid}.json");
    let file = dir.join(&name).map_err(io_failed)?;
    if DOC.behind(file.as_path()).is_none() {
        return Ok(false);
    }
    let book = load(own, sid)?;
    DOC.write_named(own, &dir, &name, &held, &book)
        .map_err(io_failed)?;
    Ok(true)
}

/// 队目录动了就叫一声的那一个（一个进程一个；队不认是谁在听）。
static LISTENER: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// 登记「队目录动了叫我一声」（投递线程起来时登记，`faces::sessions::record::session_queue_deliver::start`）。已有一个 ⇒ 不换，回 `false`。
pub fn on_moved(ring: fn()) -> bool {
    LISTENER.set(ring).is_ok()
}

/// 队目录动了（watcher 看见别的进程写了 `session-queue/` 里的一份）：叫一声登记的那一个。
pub fn moved() {
    if let Some(ring) = LISTENER.get() {
        ring();
    }
}

/// `session-queue-put` 在主人这台的那一半：投一条。
pub fn put(own: &Own, req: &SessionQueuePutReq, now_ms: i64) -> Result<QueuePut, Said> {
    with_book(own, req.sid.as_str(), |b| {
        b.put(req, now_ms).map_err(|r| {
            let code = match r {
                Refused::Full => "queue_full",
                Refused::TooLong => "text_too_long",
            };
            crate::common::said::Said::new(code, copy_text("reason.code.overLimit", &[]))
        })
    })
}

/// `session-queue-put` 的线上名（取契约那一份）：投进来的编号记在结局簿的这一格底下（入口那一格进门，撤与认已离队的都照它问）。
pub const PUT_CMD: &str = <SessionQueuePutReq as cmd_wire::Call>::NAME;

/// `session-queue-cancel` 在主人这台的那一半：撤一条，回撤完的整份名单。不在名单里的先问结局簿：投过（做了 · 断在半路）⇒ 送过了、
/// 不记作撤过；同号那一趟正在投 ⇒ 撤不回（同在送）；没见过 ⇒ 记作撤过（先撤后到）。
pub fn cancel(own: &Own, sid: &str, id: &str, now_ms: i64) -> Result<QueueCancelled, Said> {
    use crate::wire::outcome::{self, Asked};
    let put_before = match outcome::ask(own, PUT_CMD, id, now_ms) {
        Ok(Asked::Done { .. } | Asked::Cut) => true,
        Ok(Asked::Unseen) => false,
        // 编号不合簿的值域 ⇒ 入口那一格从没收过它。
        Err(e) if e.code.as_deref() == Some("bad_key") => false,
        Err(e) => return Err(e),
        Ok(Asked::Doing) => {
            return with_book(own, sid, |b| {
                Ok(QueueCancelled {
                    cancelled: false,
                    said: Cancel::Sending.said(),
                    queue: b.view(),
                })
            });
        }
    };
    with_book(own, sid, |b| {
        let c = b.cancel(id, now_ms, put_before);
        Ok(QueueCancelled {
            cancelled: c == Cancel::Done,
            said: c.said(),
            queue: b.view(),
        })
    })
}

/// 入口那一格认已投过的编号（结局簿说做了 · 断在半路）：队里认得 ⇒ 那一条此刻的样子（[`Book::recall`]，回 `Seen`）；认不出 ⇒ `None`。
pub fn recall(own: &Own, sid: &str, id: &str, now_ms: i64) -> Result<Option<QueuePut>, Said> {
    with_book(own, sid, |b| {
        b.forget(now_ms);
        Ok(b.recall(id))
    })
}

/// 结局簿说投过、队里已认不出（送进去 · 认出之后离队、`sent` 也不再留它）的那一句回执：已送进。
pub fn gone_receipt() -> QueuePut {
    QueuePut {
        outcome: QueuePutOutcome::Seen,
        seq: None,
        said: copy_text("beQueue.said.sent", &[]),
    }
}

/// `session-queue-read` 在主人这台的那一半：此刻的名单（顺手忘掉过了保留期的撤过的编号）。
pub fn read(own: &Own, sid: &str, now_ms: i64) -> Result<QueueList, Said> {
    with_book(own, sid, |b| {
        b.forget(now_ms);
        Ok(b.view())
    })
}

/// 排队那一句（[`Book::waiting_line`]，状态行 `queue` 那一格）；读不出 ⇒ `None`。
pub fn waiting_said(own: &Own, sid: &str, now_ms: i64) -> Option<String> {
    with_book(own, sid, |b| {
        b.forget(now_ms);
        Ok(b.waiting_line())
    })
    .ok()
    .flatten()
}

/// 托管终端 `id` 此刻排队那一句（状态行的 `queue` 那一格，`faces::sessions::terminals::status_line_face`）：没打标 · 没在等的 · 读不出 ⇒ `None`。
/// 瘦客户端、托管终端与会话同在一台（托管口是本机套接字）⇒ 这台就是队的主人；sid 由后端打标写进 `hosts/<id>/facts.json`。
pub fn line_of_host(own: &Own, id: &str) -> Option<String> {
    use crate::host::managed::home;
    let dir = home::dir_of(own, id).ok()?;
    let sid = home::read_facts(dir.as_path())?.sid;
    if sid.is_empty() {
        return None;
    }
    waiting_said(own, &sid, crate::common::time::now_ms() as i64)
}

/// 会话结束：没送的标未送达，回此刻的名单。
pub fn end(own: &Own, sid: &str, now_ms: i64) -> Result<QueueList, Said> {
    with_book(own, sid, |b| {
        b.end(now_ms);
        Ok(b.view())
    })
}

/// 投递口：排在最前、还没送的那一条 ＋ 已送进、在等认的那几条。
pub fn due(own: &Own, sid: &str, now_ms: i64) -> Result<Due, Said> {
    with_book(own, sid, |b| {
        b.forget(now_ms);
        Ok(Due {
            item: b.next_due(),
            awaiting: b.awaiting(),
        })
    })
}

/// [`due`] 交的那一份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub item: Option<QueueItem>,
    /// 已送进、还没说没见到的那几条：（id, 认定要送那一刻）。
    pub awaiting: Vec<(String, i64)>,
}

/// 投递口：那一条送不进去 ⇒ 标未送达，`why` 是投递那一下说的为什么（不在排着 ⇒ `false`）。
pub fn give_up(own: &Own, sid: &str, id: &str, why: String) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.give_up(id, why)))
}

/// 投递口：这台此刻有队的那几条会话（`session-queue/` 里每一份 `<sid>.json`，照名排；目录不在 · 读不了 ⇒ 空）。
pub fn sids(own: &Own) -> Vec<String> {
    let Ok(dir) = own.at_home(DIR_REL) else {
        return Vec::new();
    };
    let Ok(rd) = crate::platform::fs::Ro::read_dir(dir.as_path()) else {
        return Vec::new();
    };
    let mut out: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|e| sid_of_name(e.file_name().to_str()?))
        .collect();
    out.sort();
    out
}

/// `<sid>.json` ⇒ 那个 sid（别的名字：锁 · 换名上位前的旁名 ⇒ `None`）。
fn sid_of_name(name: &str) -> Option<String> {
    let sid = name.strip_suffix(".json")?;
    sid.parse::<cmd_wire::Sid>().ok().map(|_| sid.to_string())
}

/// 这台的队目录（家目录解析不出来 ⇒ `None`）：watcher 盯它。
pub fn dir_here() -> Option<std::path::PathBuf> {
    crate::platform::paths::home_dir().map(|h| crate::platform::paths::home_join(&h, DIR_REL))
}

/// 这一批文件事件里动过的那几条会话的队（`dir` 下的 `<sid>.json`；批内去重、照名排）。**纯函数**（判据直接喂路径）。
pub fn sids_touched<'a>(
    paths: impl Iterator<Item = &'a std::path::Path>,
    dir: &std::path::Path,
) -> Vec<String> {
    let out: std::collections::BTreeSet<String> = paths
        .filter(|p| p.parent() == Some(dir))
        .filter_map(|p| sid_of_name(p.file_name()?.to_str()?))
        .collect();
    out.into_iter().collect()
}

/// 一条会话的队此刻那一帧 `changed {session_queue}`（watcher 看见队目录动了就推它）：体 ＝ `session-queue-read` 在这台那一半的回包
/// （[`read`]，同一个处理器）；读不出 ⇒ 不带体（客户端重问）。
pub fn changed(own: &Own, sid: &str, now_ms: i64) -> crate::wire::Changed {
    crate::wire::Changed::SessionQueue {
        key: sid.to_string(),
        body: read(own, sid, now_ms).ok(),
    }
}

/// 投递口：那条会话屏上此刻开没开着批准 · 问答框（投递线程每一遍照活会话表记，[`Book::set_boxed`]）；变了才写盘、回 `true`。
pub fn mark_box(own: &Own, sid: &str, boxed: bool) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.set_boxed(boxed)))
}

/// 投递口：编辑已发的那一句在等这一轮（回退那一串回了「等」、屏上没开框）⇒ 记下几点起 · 久了没有（[`Book::mark_turn`]）；变了才写盘 ⇒ 名单跟着推。
pub fn mark_turn(own: &Own, sid: &str, id: &str, now_ms: i64) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.mark_turn(id, now_ms)))
}

/// 投递口：判定要送那一下，锁里把 `id` 标成在送、记下这一刻（[`Book::take`]）；不在排着了（撤了）⇒ `false`，不送。
pub fn take(own: &Own, sid: &str, id: &str, now_ms: i64) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.take(id, now_ms)))
}

/// 投递口：送那一下回「等」· 命令级错 ⇒ 收回成排着（[`Book::untake`]）。
pub fn untake(own: &Own, sid: &str, id: &str) -> Result<(), Said> {
    with_book(own, sid, |b| {
        b.untake(id);
        Ok(())
    })
}

/// 投递线程起来那一下：盘上留着在送的当已送（[`Book::settle_sending`]）。
pub fn settle_sending(own: &Own, sid: &str) -> Result<(), Said> {
    with_book(own, sid, |b| {
        b.settle_sending();
        Ok(())
    })
}

/// 投递口：那一条送进终端了 ⇒ 标已送进（[`Book::handed`]；不在排着 ⇒ `false`）。
pub fn handed(own: &Own, sid: &str, id: &str) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.handed(id)))
}

/// 投递口：已送进的 `id` 等认过了期限 ⇒ 那一句改说没见到（[`Book::mark_unheard`]）；变了才写盘、回 `true`。
pub fn mark_unheard(own: &Own, sid: &str, id: &str) -> Result<bool, Said> {
    with_book(own, sid, |b| Ok(b.mark_unheard(id)))
}

/// 记录里读到 `sid` 那条会话人说的一句（[`Book::heard`]）：认出已送进 · 在送的一条 ⇒ 摘掉、回 `true`。
/// 队文件不在 · 没有已送进 · 在送的 ⇒ 不拿锁、不写、`false`（人说的每一句都经这里，绝大多数会话没有在等认的）。
pub fn heard(own: &Own, sid: &str, speech: &str, at_ms: i64) -> Result<bool, Said> {
    if !load(own, sid)?.items.iter().any(Entry::may_show_up) {
        return Ok(false);
    }
    with_book(own, sid, |b| Ok(b.heard(speech, at_ms)))
}

/// 认记录那一口的写句柄（投递线程起来时接上，[`on_heard`]；一个进程一个）。
static HEARD_BY: std::sync::OnceLock<Own> = std::sync::OnceLock::new();

/// 接上认记录那一口（投递线程起来那一下，`faces::sessions::record::session_queue_deliver::start`）。已接过 ⇒ 不换，回 `false`。
pub fn on_heard(own: Own) -> bool {
    HEARD_BY.set(own).is_ok()
}

/// watcher 读到 `sid` 那条会话记录里人说的一句（`speech` 是 `UserText::speech` 那一句，`at_ms` 是那一行的时刻）：交 [`heard`]。
/// 这个进程没接上（没起投递线程）⇒ 不做。认没成只进日志，不挡读记录。
pub fn heard_line(sid: &str, speech: &str, at_ms: i64) {
    let Some(own) = HEARD_BY.get() else {
        return;
    };
    if let Err(f) = heard(own, sid, speech, at_ms) {
        tracing::warn!(
            "[session-queue] {sid} 认记录里那一句没成：{} {}",
            &cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
            f.said
        );
    }
}

// ---------------------------------------------------------------- 投递的纯判定（投递那一遍住 `faces/sessions/record/session_queue_deliver.rs`）

/// 送出一条之后，那一态一直没换（那一句没起一轮：`/clear` 一类）最多等多久就送下一条（毫秒，这台的钟）。
pub const CONFIRM_MS: i64 = 15_000;

/// 送那一下回「等」（框开着 · 回退那一串要等）之后，最晚多久再试一次（毫秒）：等的那一样了结时不一定有事件来，
/// 不到点再试那一条就一直排着。
pub const WAITING_RETRY_MS: i64 = 5_000;

/// 已送进之后会话闲着（不在跑一轮 · 不在等人）等多久（毫秒，主人的钟）还没在记录里认出那一句 ⇒ 名单改说没见到：闲着的 agent 收下一句
/// 当场写进记录，等这么久还没有多半是没收下（字留在输入行里 · 被别的键吃了）。只改说法，不重送。
pub const HEARD_MS: i64 = 30_000;

/// 编辑已发的那一句等这一轮完，等多久（毫秒，主人的钟）名单就改说那一轮久未结束、可撤了改选现在退：比一次前台工具调用最长的等待
/// （10 分钟）再宽一截，到这时还在出字多半是这一轮真的长，人该知道有别的出口。只改说法，不改结局（不标未送达、不替人停）。
pub const TURN_LONG_MS: i64 = 15 * 60 * 1000;

/// 一条会话此刻的样子（活会话表那一份）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// 活着 ⇒ `Some(那一态)`（说不清 ⇒ `Some(None)`）；不活 ⇒ `None`。
    pub doing: Option<Option<crate::agents::SessionActivity>>,
    /// 那一态从何时起（epoch ms，这台的钟）。
    pub since_ms: Option<u64>,
}

/// 投递线程替一条会话记着的（不落盘：重启之后从头看）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Memo {
    /// 上一条送出的时刻（等那一轮起来）；确认过 · 过了期限 ⇒ 清掉。
    pub sent_ms: Option<i64>,
    /// 这一段队里有东西时看见它活过（队空了就清掉）。
    pub live: bool,
    /// 上一回送那一下回了「等」：最晚这一刻再试（[`WAITING_RETRY_MS`]）；之后送成 · 被拒 · 队空了 ⇒ 清掉。
    pub retry_ms: Option<i64>,
}

/// 每条会话一份 [`Memo`]。
pub type Memos = BTreeMap<String, Memo>;

/// 这一步做什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Send,
    Wait,
    End,
}

/// 上一条送出之后那一轮起来过没有：那一态换过（起始晚于送出那一刻）· 过了期限 ⇒ 算过了。
pub fn settled(look: &Look, sent_ms: i64, now_ms: i64) -> bool {
    let moved = look
        .since_ms
        .and_then(|s| i64::try_from(s).ok())
        .is_some_and(|s| s > sent_ms);
    moved || now_ms >= sent_ms.saturating_add(CONFIRM_MS)
}

/// 已送进（认定要送那一刻 `taken_ms`）的那一条几点算等认过了期限：会话在跑一轮 · 在等人 ⇒ 不计时（`None`：字压在 agent 的输入框里、
/// 轮完才写进记录）；闲着 · 后台在跑 · 说不清 · 不活 ⇒ 从 `taken_ms` 与那一态起始里晚的那一刻起数 [`HEARD_MS`]。
pub fn unheard_at(look: &Look, taken_ms: i64) -> Option<i64> {
    use crate::agents::SessionActivity;
    if matches!(
        look.doing,
        Some(Some(SessionActivity::Working | SessionActivity::NeedsYou))
    ) {
        return None;
    }
    let since = look
        .since_ms
        .filter(|_| look.doing.is_some())
        .and_then(|s| i64::try_from(s).ok())
        .unwrap_or(taken_ms);
    Some(since.max(taken_ms).saturating_add(HEARD_MS))
}

/// 投递口：排在最前那一条此刻送不送。不看会话在不在跑、也不分来源（人发的 · cc-bus 投的 · 斜杠命令 · 计划审面退回一样）：
/// - 不活：这一段队里有东西时看见它活过 ⇒ 会话结束，没送的标未送达；没看见过 ⇒ 送（送字本体恢复它，那一句当第一句）。
/// - 屏上正有批准框 · 问答框（在等人）⇒ 压着：这时送字带回车会被当成对框的回答、可能误批；框答完就送。
/// - 别的（闲着 · 在跑 · 后台在跑 · 说不清）⇒ 送。一次一条：上一条送出之后那一态没换过（那一态起始不晚于送出那一刻）、又没过
///   [`CONFIRM_MS`] ⇒ 下一条先等，免得几句粘成一行。
/// - 编辑已发的那一句也照这几条：「等这一轮完」在不在出字不看活会话表（只有后台子 agent 在跑、主 agent 空着时那一态也是在跑），
///   交给回退那一串读屏判（`control::sessions::launch::rewind` 第 1 步：在出字 ⇒ 回「等」，照排着；空着的输入行 ⇒ 照常退）。
/// - 那台离线不归这里：发件端留着待发，接上之后照同一个编号补交。
pub fn step(look: &Look, memo: &Memo, now_ms: i64) -> Step {
    use crate::agents::SessionActivity;
    let waiting_turn = memo.sent_ms.is_some_and(|t| !settled(look, t, now_ms));
    match look.doing {
        None if memo.live => Step::End,
        None => {
            if waiting_turn {
                Step::Wait
            } else {
                Step::Send
            }
        }
        Some(Some(SessionActivity::NeedsYou)) => Step::Wait,
        Some(_) if waiting_turn => Step::Wait,
        Some(_) => Step::Send,
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/history/session_queue_tests.rs"]
mod tests;
