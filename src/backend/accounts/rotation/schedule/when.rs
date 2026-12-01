//! 什么时候判：上一判作数到下一个节点，节点之间一发都不叫策略。

use crate::accounts::rotation::nodes::{Node, Source};
use crate::accounts::rotation::rules::book::Session;
use crate::accounts::rotation::rules::decide::{self, WakeWhen};
use crate::accounts::rotation::rules::{standing, Acct};
use serde_json::Value;
use std::collections::BTreeMap;

/// 上一判之后攒下的节点：事实变了 · 来过几件读数 · 看过事实时已来到第几件。会话那一条 · 成员 · 载入的那一份不靠节点，照快照比（[`due`]）。
/// 读数照序号记：看事实在锁外，看的当中又来的读数不被那一看抹掉。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Heard {
    pub(crate) facts: bool,
    pub(crate) readings: u64,
    looked: u64,
}

impl Heard {
    pub(crate) fn node(&mut self, n: &Node) {
        match n.source {
            Source::Book | Source::Members | Source::Strategies => {}
            Source::Reading => self.readings += 1,
            Source::Refused | Source::Login | Source::QuotaFile | Source::Logins => {
                self.facts = true;
            }
        }
    }

    /// 看过事实了：那一看之前已来的 `seen` 件读数算看过（之后又来的照旧要看）。
    pub(crate) fn looked(&mut self, seen: u64) {
        self.looked = self.looked.max(seen);
    }
}

/// 一个成员判要看的那几格（开会话的号 · 在用的号 · 拖出来的先后 · 先不用的号）：帧面的手动动作改的就是它们。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Snap {
    start: String,
    current: String,
    temp: Vec<String>,
    off: Vec<String>,
}

pub(crate) fn snap(s: &Session) -> Snap {
    Snap {
        start: s.start.clone(),
        current: s.current.clone(),
        temp: s.temp.clone(),
        off: s.off.clone(),
    }
}

/// 载入的那一份里判要看的那几格（哪份 · 版本 · 设置）。
pub(crate) type PlanKey = (String, String, Value);

/// 一判作数到哪：下一个已知时刻 · 约的读数 · 照哪一份判的 · 判完那一刻的成员。
#[derive(Debug, Clone)]
pub(crate) struct Mark {
    pub(crate) tn: Option<u64>,
    pub(crate) when: Vec<WakeWhen>,
    pub(crate) plan: PlanKey,
    pub(crate) members: BTreeMap<String, Snap>,
}

/// 上一判还作不作数。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Holds,
    /// 来过读数：看一眼事实（[`crossed`]）再定。
    Look,
    Rejudge,
}

/// ★ 让池子重判的（唯一一处）：事实那几种节点（被拒 · 续期失败 · 额度文件 · 登录文件）· 已知时刻到了（重置 · 被拒到期 ·
/// 停发到期 · 约的 `wake.at`）· 载入的那一份或设置变了 · 成员变了或改了手动动作。来过读数 ⇒ [`Due::Look`]。
pub(crate) fn due(
    m: &Mark,
    heard: Heard,
    now: u64,
    plan: &PlanKey,
    members: &BTreeMap<String, Snap>,
) -> Due {
    if heard.facts || m.tn.is_some_and(|t| now >= t) || *plan != m.plan || *members != m.members {
        Due::Rejudge
    } else if heard.readings > heard.looked {
        Due::Look
    } else {
        Due::Holds
    }
}

/// 来过读数之后：越过约的读数 · 有成员在用的号对它用不上了 ⇒ 判；普通读数不判。`using` ＝ 每个成员在用的号 · 是不是钉住的：
/// 钉住的照 [`standing::reachable`]（用满 · 挡着才算；本地记的被拒挡不住点名的号，读数来了不该每回重判），
/// 别的照 [`standing::sendable`]（读数带来的被拒也算）。
pub(crate) fn crossed<'a>(
    m: &Mark,
    agent: &str,
    using: impl IntoIterator<Item = (&'a str, bool)>,
    facts: &[Acct],
    now: u64,
) -> bool {
    m.when.iter().any(|w| {
        decide::fact(facts, agent, &w.acct)
            .is_some_and(|x| standing::used_at(x, &w.w, now) >= w.used_at_least)
    }) || using.into_iter().any(|(u, pinned)| {
        decide::fact(facts, agent, u).is_none_or(|x| {
            !if pinned {
                standing::reachable(x, now)
            } else {
                standing::sendable(x, now)
            }
        })
    })
}
