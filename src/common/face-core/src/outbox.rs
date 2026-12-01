//! **待发的状态机**（弱网下说一句的结局只分三态：回执到了 · 那台拒了 · 没回执，说不准不说成失败）：这一端说出去、会话那台还没回执的那几句，每一处「怎么判」只住这一份 ——
//! 投一句的结局 · `cut` 之后读名单怎么定 · 结局落到那一句上 · 那台接上重交哪几句 · 撤一句问不问那台 · 撤的答复 ·
//! 同一句再说认哪一条 · 输入框上方那一排里那一句的样子。桌面（本机后端替界面调）与手机（嵌的核心里调）链同一份。
//!
//! 不做 IO、不读钟、不落盘：一句待发落盘的那几格（[`Line`]）与此刻在路上的两格（[`Live`]）由调用方交进来，
//! 回的是该做什么、那一行怎么画；问那台、落盘、等接上归宿主（同 `batch-core` 的分法）。草稿归界面（R1）。
//! 码的归类与寿命只照契约生成的那几个常量（`PUT_NO_RECEIPT` · `PUT_READ_LIST` · `SEEN_KEEP_MS`）。

use cmd_wire::sessions::launch::rewind::Rewind;
use cmd_wire::sessions::record::queue::{
    QueueCancelled, QueueList, PUT_NO_RECEIPT, PUT_READ_LIST, SEEN_KEEP_MS,
};
use copy_core::copy_text;
use serde::{Deserialize, Serialize};

/// 待发里的一句：落盘的那几格。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// 这一端铸的编号（就是那台输入队去重用的 id）。
    pub id: String,
    /// 交给哪条会话。
    pub sid: String,
    pub text: String,
    /// 编辑已发的那一句：那台投递时先退到 `rewind.to` 之前再说它；普通的一句 ⇒ `None`。
    pub rewind: Option<Rewind>,
    /// 铸那一刻（这一端的钟，unix 毫秒）：只用来判挂没挂过寿命（[`expired`]）；还没落盘那一刻 ⇒ `None`（不算挂过）。
    pub born_ms: Option<i64>,
    /// 那台拒了：那台写好的那一句；拒过却没留存那一句（旧库迁上来的）⇒ 空串。没拒 ⇒ `None`。
    pub refused: Option<String>,
    /// 撤着：点了撤、那台还没答成（接上不重交，照原编号接着问）。
    pub withdrawing: bool,
    /// 送没送进说不清：那台答 `cut`、它的名单里也没有（接上不重交；撤它不问那台）。
    pub unclear: bool,
    /// 交出去过（那台可能收到过）：撤要问那台；一次都还没交出去 ⇒ 本地拿掉。
    pub handed: bool,
    /// 随起会话交着（作为启动参数，撤不回）：不给［撤回］、点撤不理。
    pub opening: bool,
}

/// 一句此刻在路上的那两格（只在内存）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// 交那一问在飞（交出去、还没回来；收进待发、头一问还没交出去的那一下也算）。
    pub flying: bool,
    /// 撤那一问在问（问出去、还没答）。
    pub asking: bool,
}

/// 挂满生成的 `SEEN_KEEP_MS`（那台记见过的编号多久）：那台可能已不认得它的编号，照原编号重交可能送两遍 ⇒ 不再重交。
/// 挂满那一刻算挂过，差 1 毫秒不算；还没落盘（`born_ms` 缺）不算。
pub fn expired(l: &Line, now_ms: i64) -> bool {
    l.born_ms
        .is_some_and(|b| now_ms.saturating_sub(b) >= SEEN_KEEP_MS)
}

/// 投一句（`session-queue-put`）那一问回来的样子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PutReply<'a> {
    /// 回执到了（那台已落盘），带那台写好的那一句。
    Receipt { said: &'a str },
    /// 那台答了一个码，带那台写好的那一句。
    Code { code: &'a str, said: &'a str },
    /// 没答复（断着 · 期限到了 · 回包读不出），带这一端那一句。
    NoAnswer { said: &'a str },
}

/// 投一句那一问自己的结局（还没读名单）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutTry {
    Receipt {
        said: String,
    },
    /// 那台拒了：码不在 `PUT_NO_RECEIPT` · `PUT_READ_LIST` 里。
    Refused {
        said: String,
    },
    /// 没回执：`PUT_NO_RECEIPT` 里的码 · 没答复。留着，接上照原编号再交。
    NoReceipt {
        said: String,
    },
    /// `PUT_READ_LIST` 里的码（上一趟投到一半断了）：不重交、不标拒，读那台名单才定（[`after_cut`]）。
    Cut,
}

/// 投一句的回包 ⇒ 那一问的结局。码的归类只照契约生成的两张表。
pub fn put_try(r: PutReply<'_>) -> PutTry {
    match r {
        PutReply::Receipt { said } => PutTry::Receipt { said: said.into() },
        PutReply::NoAnswer { said } => PutTry::NoReceipt { said: said.into() },
        PutReply::Code { code, said } if PUT_NO_RECEIPT.contains(&code) => {
            PutTry::NoReceipt { said: said.into() }
        }
        PutReply::Code { code, .. } if PUT_READ_LIST.contains(&code) => PutTry::Cut,
        PutReply::Code { said, .. } => PutTry::Refused { said: said.into() },
    }
}

/// 一句交一次的结局（`cut` 已读名单定过）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutEnd {
    /// 回执到了（或 `cut` 后那台队里有它：那一句照名单那一条的 `said`）。
    Receipt {
        said: String,
    },
    /// 那台说它已送进会话（`cut` 后名单的 `sent` 里有它）。
    Sent,
    Refused {
        said: String,
    },
    NoReceipt {
        said: String,
    },
    /// 送没送进说不清（`cut` 后名单里也没有它）：不再交。
    Unclear,
}

impl PutTry {
    /// 不是 `cut` 的那一问结局就是交一次的结局；`cut` ⇒ `None`（读名单去，[`after_cut`]）。
    pub fn end(self) -> Option<PutEnd> {
        match self {
            PutTry::Receipt { said } => Some(PutEnd::Receipt { said }),
            PutTry::Refused { said } => Some(PutEnd::Refused { said }),
            PutTry::NoReceipt { said } => Some(PutEnd::NoReceipt { said }),
            PutTry::Cut => None,
        }
    }
}

/// 那台答 `cut` 之后读它那条会话的名单：`sent` 里有 ⇒ 已送进；队里有 ⇒ 同回执到了（那一句照那一条）；
/// 都没有 ⇒ 说不清；读不成（`Err` 带读那一问回来的那一句）⇒ 没回执（接上照原编号再交，那台再答 `cut` 就再读）。
pub fn after_cut(read: Result<&QueueList, &str>, id: &str) -> PutEnd {
    match read {
        Err(said) => PutEnd::NoReceipt { said: said.into() },
        Ok(q) if q.sent.iter().any(|s| s == id) => PutEnd::Sent,
        Ok(q) => match q.items.iter().find(|it| it.id == id) {
            Some(it) => PutEnd::Receipt {
                said: it.said.clone(),
            },
            None => PutEnd::Unclear,
        },
    }
}

/// 交一次的结局落到那一句上，该怎么动待发。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settle {
    /// 离开待发；回执那一句（`cut` 后照名单那一条）留给消息流末尾那一串，等名单收它。
    Land { said: String },
    /// 离开待发（那台说已送进）。
    Sent,
    /// 留着、记那台拒了（[`Line::refused`]），接上不重交。
    Refuse { said: String },
    /// 留着、记说不清（[`Line::unclear`]），接上不重交。
    Unclear,
    /// 留着，接上照原编号再交；那一行照没回执画。
    Keep { said: String },
    /// 那一问回来时那一句已离开待发（[`Where`] 里除 `Here` 的三种）：待发什么都不动。
    /// `receipt` ＝ 当它送进去了（编辑那一句照它删草稿）；`announce` ＝ 这一问的结局照常交出去（叫订结局的那几处）。
    Gone { receipt: bool, announce: bool },
}

/// 交那一问回来时那一句在哪。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// 还在待发里。
    Here,
    /// 在飞时那台说它已送进（名单的 `sent` · 撤的那一问说没撤成）：结局在那一下已叫过。
    WentIn,
    /// 在飞时撤成了（字已回框）：回执晚到也不算送进去。
    Recalled,
    /// 在飞时首问撤没答复、本地拿掉了（送没送进说不清）：这一问带回什么就照常交什么。
    Dropped,
}

/// 交一次的结局 ⇒ 那一句怎么动；`at` ＝ 那一问回来时那一句在哪。编辑已发的那一句同普通那一句。
pub fn settle(at: Where, end: PutEnd) -> Settle {
    let landed = matches!(end, PutEnd::Receipt { .. } | PutEnd::Sent);
    let gone = |receipt, announce| Settle::Gone { receipt, announce };
    match at {
        Where::Here => {}
        Where::WentIn => return gone(true, false),
        Where::Recalled => return gone(false, false),
        Where::Dropped => return gone(landed, !matches!(end, PutEnd::NoReceipt { .. })),
    }
    match end {
        PutEnd::Receipt { said } => Settle::Land { said },
        PutEnd::Sent => Settle::Sent,
        PutEnd::Refused { said } => Settle::Refuse { said },
        PutEnd::NoReceipt { said } => Settle::Keep { said },
        PutEnd::Unclear => Settle::Unclear,
    }
}

/// 那台说这几个编号已送进那条会话（名单的 `sent` · 撤回包名单的 `sent`）：待发里离开的那几句的编号（先交的在前）；不在待发里的不管。
pub fn went_in<'a>(lines: &'a [Line], sent: &[String]) -> Vec<&'a str> {
    lines
        .iter()
        .filter(|l| sent.contains(&l.id))
        .map(|l| l.id.as_str())
        .collect()
}

/// 那台接上那一下，一句该做的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// 照原编号再交一次。
    Resend,
    /// 照原编号接着问撤没撤成（不重交）；问那一下照 [`withdraw_plan`]。
    AskWithdraw,
    /// 不动。
    Leave,
}

/// 那台接上：那一句照原编号重交 · 接着问撤 · 不动。在飞的 · 正在问撤的 · 拒过的不动；撤着的接着问撤；
/// 说不清的 · 挂过寿命的不重交；其余重交。
pub fn due(l: &Line, live: Live, now_ms: i64) -> Due {
    if live.flying || live.asking || l.refused.is_some() {
        Due::Leave
    } else if l.withdrawing {
        Due::AskWithdraw
    } else if l.unclear || expired(l, now_ms) {
        Due::Leave
    } else {
        Due::Resend
    }
}

/// 撤一句：问不问那台。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithdrawPlan {
    /// 不理：撤那一问正在路上（不另问）· 随起会话交着（撤不回）。
    Ignore,
    /// 本地拿掉、当场撤成了、字回框，不问那台：拒过的（没进它的队）· 一次都还没交出去的。
    Back,
    /// 本地拿掉、字不回框、说送没送进说不清（`beQueue.said.unclear`），不问那台：说不清的那一句
    /// （那台认不出这个编号才答的 `cut`，问它撤只会答已送进，那是假话）。
    LostUnclear,
    /// 记撤着（落盘）、照编号问那台；`resumed` ＝ 上一回撤着没等到答复、这一回接着问。
    Ask { resumed: bool },
}

/// 撤一句（点了撤的 · 接上接着问的都走这里）。
pub fn withdraw_plan(l: &Line, live: Live) -> WithdrawPlan {
    if live.asking || l.opening {
        WithdrawPlan::Ignore
    } else if l.refused.is_some() || !l.handed {
        WithdrawPlan::Back
    } else if l.unclear {
        WithdrawPlan::LostUnclear
    } else {
        WithdrawPlan::Ask {
            resumed: l.withdrawing,
        }
    }
}

/// 撤一句的结局。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WithdrawEnd {
    /// 撤成了：离开待发、字回框。
    Back,
    /// 没撤成（在送 · 送过）：当送进去了，离开待发、字不回框；`said` 是撤回包里那台写好的那一句。
    In { said: String },
    /// 那一问没答复：字不回框，`said` 是那一问回来的那一句；`keep` ＝ 仍撤着、下一回接上再问（接着问的那一句）；
    /// 否则本地拿掉（首问：送没送进去说不清）。
    Lost { said: String, keep: bool },
}

/// 撤那一问的答复（`Err` 带那一问回来的那一句）⇒ 结局；`resumed` 同 [`WithdrawPlan::Ask`]。
pub fn withdraw_end(resumed: bool, reply: Result<&QueueCancelled, &str>) -> WithdrawEnd {
    match reply {
        Ok(c) if c.cancelled => WithdrawEnd::Back,
        Ok(c) => WithdrawEnd::In {
            said: c.said.clone(),
        },
        Err(said) => WithdrawEnd::Lost {
            said: said.into(),
            keep: resumed,
        },
    }
}

/// 待发里跟这一句算同一句的那一条（同字；编辑已发的那一句还要同一个回退；撤着的 · 说不清的 · 挂过寿命的不算）：
/// 再说一遍照它的编号交，不另铸（拒过的再说就是重交，拒了那一格由宿主在交之前清掉）。
pub fn same_as<'a>(
    lines: &'a [Line],
    text: &str,
    rewind: Option<&Rewind>,
    now_ms: i64,
) -> Option<&'a Line> {
    lines.iter().find(|l| {
        !l.withdrawing
            && !l.unclear
            && !expired(l, now_ms)
            && l.text == text
            && l.rewind.as_ref() == rewind
    })
}

/// 编辑 `to` 那一句的上一版还撤着（那台可能已退过、送过）：编辑框的［回退并发送］灰着。拒过的没进它的队、退不了，不算。
pub fn edit_held(lines: &[Line], to: &str) -> bool {
    lines.iter().any(|l| {
        l.withdrawing && l.refused.is_none() && l.rewind.as_ref().is_some_and(|r| r.to == to)
    })
}

/// 编辑 `to` 那一句的上一版送没送进说不清：编辑框的［回退并发送］灰着，不另铸编号再交一版；在那一排撤掉它（只本地拿掉）才解开。
pub fn edit_unclear(lines: &[Line], to: &str) -> bool {
    lines
        .iter()
        .any(|l| l.unclear && l.rewind.as_ref().is_some_and(|r| r.to == to))
}

/// 那台此刻断着时它机器成品里的两句（拨号那一端写的）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Down<'a> {
    /// 交了没回执那一行：`heldSaid`。
    pub held_said: &'a str,
    /// 撤着没在问那一行：`withdrawHeld`。
    pub withdraw_held: &'a str,
}

/// 那一行的色调。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// 在飞。
    Plain,
    /// 交了没回执 · 撤着 · 说不清 · 挂过寿命：淡着。
    Faint,
    /// 那台拒了：错误色。
    Refused,
}

/// 输入框上方那一排里的一句。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub text: String,
    /// 那一句此刻的样子。
    pub said: String,
    pub tone: Tone,
    /// 给不给［撤回］：随起会话交着的不给。
    pub withdrawable: bool,
}

/// 那一句在输入框上方那一排里的样子；`down` ＝ 那台此刻断着（带它成品里那两句），连着 ⇒ `None`。
/// 在飞 ⇒ 发送中 · 等确认；拒了 ⇒ 那台那一句（没留存 ⇒ 原因未留存）；撤着没在问、那台断着 ⇒ `withdrawHeld`
/// （它不再交，借 `heldSaid` 说补交是假话）；说不清 ⇒ 说不清那一句；挂过寿命 ⇒ 挂起过久那一句；
/// 其余交了没回执：断着 ⇒ `heldSaid`，连着 ⇒ 排队 · 无应答（连着时说离线是假话）。
pub fn row(l: &Line, live: Live, down: Option<Down<'_>>, now_ms: i64) -> Row {
    let (said, tone) = if live.flying {
        (copy_text("beQueue.said.confirming", &[]), Tone::Plain)
    } else if let Some(r) = &l.refused {
        let said = if r.is_empty() {
            copy_text("beQueue.said.noWhy", &[])
        } else {
            r.clone()
        };
        (said, Tone::Refused)
    } else {
        let parked = l.withdrawing && !live.asking;
        let said = match down {
            Some(d) if parked => d.withdraw_held.to_string(),
            _ if l.unclear => copy_text("beQueue.said.unclear", &[]),
            _ if expired(l, now_ms) => copy_text("beQueue.said.expired", &[]),
            Some(d) => d.held_said.to_string(),
            None => copy_text("beQueue.said.noAnswer", &[]),
        };
        (said, Tone::Faint)
    };
    Row {
        id: l.id.clone(),
        text: l.text.clone(),
        said,
        tone,
        withdrawable: !l.opening,
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/face-core/outbox_tests.rs"]
mod tests;
