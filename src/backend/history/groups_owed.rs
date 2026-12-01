//! **组的待补**（欠别台的话）：改名 · 解散 · 嵌套发给各片时没送到的那几台，栏上拖动 · 关掉按台发时没送到的那几台，
//! 这一端欠它们的那几句（ARCHITECTURE「存储层」④ 这一端自己的）。
//! 没送到 ＝ 有这组的那一片没写成，或那台这一问没答、上次所知它那一片有这组（`history/groups.rs` 的 `send_with` 定）；拖动 · 关掉 ＝ 那台那一问没写成。
//!
//! 由收到那一问的那台（本机后端，替这一端）记，住 `~/.cc-monitor/groups-owed.json`（声明 `relay_route_core::GROUPS_OWED_FILE`，状态）。
//! 那台再答 `groups-here` 时照它那一片判一次（[`due`]）：该补的补发（`history/groups.rs` 的 `groups-read`），补成了消掉；到期的消掉。
//!
//! - 记（[`note`] · [`note_nest`] · [`note_bar`]）：一台没送到 ⇒ 那台那一组（那一条会话）一条，盖掉同一台同一组同一种已有的那条
//!   （摆放与关掉都是那条在栏上的去向，后欠的盖先欠的、不分这两种）；送到了的那几台已欠的消掉；
//!   解散 ⇒ 那一组欠各台的改名 · 嵌套都消掉，别的欠账里还要把它抄回去的不再带它。
//! - 到期：那台从机器表删了（[`gone`]）· 那台那一片已没有那一组 · 改名：那台那一片那一组的 `named` 已不是欠下时记的那个
//!   （欠下之后那台被写过）· 欠下时那一片就没有那一组的记录 ⇒ 丢。
//!
//! - 嵌套：那台那一片那一组的父组计数还是欠下时那个（`was`）⇒ 补，不然丢。摆放（一条会话一句，`Debt.id` 是那条的 sid）：
//!   那一片那一条的 rank 还是欠下时那个 ⇒ 补，那一片没有那一条 · 变了 ⇒ 丢。关掉：那一条还在那一片的栏上 ⇒ 补，不然丢。
//!   同一台同一样后欠的盖先欠的；同一台同一条写成了 ⇒ 先欠的消掉。
//!
//! 补不补只拿那台的数跟那台的数比：各片的 `named` 是各台自己的钟记的，跟这一端的钟比先后，钟一偏就判反。
//! `was` 跟得上那台：扇出与补发写成了，那台报写后的 `named`，这一端照它改上次所知（`history/groups.rs`）。
//! 是先比后写：比完到补发落地之间那台又被别的端写了，补发照样盖（窗口只有一个来回）；
//! 几端各欠那台一句改名 ⇒ 先补到的那一句算，后到的判丢。

use cmd_wire::sessions::groups::{
    GroupsHere, GroupsHereWriteReq, GroupsHereWritten, HereGroup, Placed,
};
use cmd_wire::Machine;
use serde::{Deserialize, Serialize};

use crate::common::said::Said;
use crate::platform::fs::Own;

/// 第 1 版 ⇒ 第 2 版：第 1 版只有改名 · 解散两种，是第 2 版的子集（恒等）。
fn v1_to_v2(v: serde_json::Value) -> Result<serde_json::Value, Said> {
    Ok(v)
}

/// 落盘那一份（第 2 版，读下限 1；起来时写回见 [`upgrade_on_start`]）。
const DOC: crate::common::own_state::Doc<Owed> =
    backend_common::upgrade!(relay_route_core::GROUPS_OWED_FILE, [v1_to_v2]);

/// 欠的是哪一句。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Owe {
    /// 改名：改成什么 · 欠下时那台那一片那一组的 `named`（`was`，那台自己的钟；那一片没有那一组的记录 ⇒ 没有；
    /// 没有这一格的旧文件读成没有）。旧文件里记着的这一端那一刻（`named`）读时丢掉：不拿这一端的钟判。
    Rename {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<i64>,
    },
    /// 解散。
    Dissolve,
    /// 嵌套：嵌进 `chain[0]`（空 ⇒ 顶层）· 欠下时那台那一片那一组的父组计数（那一片没有那一组的记录 ⇒ 没有）。
    Nest {
        chain: Vec<HereGroup>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<u32>,
    },
    /// 栏上的摆放（`Debt.id` 是那条会话的 sid）：设成的 rank · 进出哪一组 · 进的那一组的链 · 欠下时那一片那一条的 rank。
    Place {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rank: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        join: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leave: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        chain: Vec<HereGroup>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    /// 栏上关掉（`Debt.id` 是那条会话的 sid）。
    Dismiss,
}

impl Owe {
    /// 这一句说的是一条会话（`Debt.id` 是 sid），不是一组。
    fn on_session(&self) -> bool {
        matches!(self, Owe::Place { .. } | Owe::Dismiss)
    }
}

/// 欠一台的一句：哪一组（摆放 · 关掉 ⇒ 哪条会话）· 哪台（这一端机器表里的叫法）· 哪一句。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Debt {
    pub id: String,
    pub machine: Machine,
    pub what: Owe,
}

/// 整份：欠的那几句（照记下的先后）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owed {
    pub owed: Vec<Debt>,
}

/// 照那台那一片判一条：补发 · 丢。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Send,
    Drop,
}

/// 发完一句（`sent` 这一趟发到了的那几台 · `missed` 没送到的那几台，都是 `send_with` 交出的）记进待补；
/// 改名欠每一台的那一句，`was` 照那台填（`held`：那台那一片那一组此刻 · 上次所知的 `named`）；`what` 里带的那一格不看。
pub fn note(
    owed: &mut Owed,
    id: &str,
    sent: &[Machine],
    missed: &[Machine],
    what: Owe,
    held: impl Fn(&Machine) -> Option<i64>,
) {
    let dissolve = what == Owe::Dissolve;
    if dissolve {
        // 组都没了：别的欠账里还要把它抄回那台的（摆放进它 · 链上有它）不再带它，不让补发把它在那台上复活。
        for d in &mut owed.owed {
            if let Owe::Place { join, chain, .. } = &mut d.what {
                if join.as_deref() == Some(id) {
                    *join = None;
                    chain.clear();
                } else {
                    // 进的是它的子组：链上照旧抄子组，只是不再带它（子组在各片上移到它的父组）。
                    chain.retain(|g| g.id != id);
                }
            }
        }
        owed.owed.retain(|d| {
            !matches!(&d.what, Owe::Nest { chain, .. } if d.id != id && chain.iter().any(|g| g.id == id))
        });
    }
    let same = |d: &Owe| std::mem::discriminant(d) == std::mem::discriminant(&what);
    owed.owed.retain(|d| {
        if d.id != id || d.what.on_session() {
            true
        } else if dissolve && matches!(d.what, Owe::Rename { .. } | Owe::Nest { .. }) {
            // 组都没了：欠各台的改名 · 嵌套都消掉。
            false
        } else if !same(&d.what) {
            // 改名不碰欠着的解散（那台回来先补解散，改名照它那一片判丢）。
            true
        } else {
            !(sent.contains(&d.machine) || missed.contains(&d.machine))
        }
    });
    owed.owed.extend(missed.iter().map(|m| Debt {
        id: id.to_string(),
        machine: m.clone(),
        what: match &what {
            Owe::Rename { name, .. } => Owe::Rename {
                name: name.clone(),
                was: held(m),
            },
            other => other.clone(),
        },
    }));
}

/// 嵌套发完记进待补：没送到的那几台各欠一句（`was` 照那台那一片那一组的父组计数，`held`）；
/// 发到了 · 没送到的那几台同一组先欠的嵌套都换掉。
pub fn note_nest(
    owed: &mut Owed,
    id: &str,
    sent: &[Machine],
    missed: &[Machine],
    chain: &[HereGroup],
    held: impl Fn(&Machine) -> Option<u32>,
) {
    owed.owed.retain(|d| {
        !(d.id == id
            && matches!(d.what, Owe::Nest { .. })
            && (sent.contains(&d.machine) || missed.contains(&d.machine)))
    });
    owed.owed.extend(missed.iter().map(|m| Debt {
        id: id.to_string(),
        machine: m.clone(),
        what: Owe::Nest {
            chain: chain.to_vec(),
            was: held(m),
        },
    }));
}

/// 栏上按台发完记进待补：写成了的那几台那几条先欠的消掉；没送到的那几台那一问拆成一条会话一句（`was` 照那台那一片那一条的 rank）。
pub fn note_bar(
    owed: &mut Owed,
    landed: &[(Machine, Vec<String>)],
    missed: &[(Machine, GroupsHereWriteReq)],
    was: impl Fn(&Machine, &str) -> Option<String>,
) {
    let mut new = Vec::new();
    for (m, q) in missed {
        match q {
            GroupsHereWriteReq::Place { items, chain } => {
                for p in items {
                    let joins = p.join.is_some();
                    new.push(Debt {
                        id: p.sid.clone(),
                        machine: m.clone(),
                        what: Owe::Place {
                            rank: p.rank.clone(),
                            join: p.join.clone(),
                            leave: p.leave.clone(),
                            chain: if joins { chain.clone() } else { Vec::new() },
                            was: was(m, &p.sid),
                        },
                    });
                }
            }
            GroupsHereWriteReq::Dismiss { sids } => {
                new.extend(sids.iter().map(|sid| Debt {
                    id: sid.clone(),
                    machine: m.clone(),
                    what: Owe::Dismiss,
                }));
            }
            _ => {}
        }
    }
    owed.owed.retain(|d| {
        !d.what.on_session()
            || !(landed
                .iter()
                .any(|(m, sids)| *m == d.machine && sids.contains(&d.id))
                || new.iter().any(|n| n.machine == d.machine && n.id == d.id))
    });
    owed.owed.extend(new);
}

/// 补发那一问（`groups-here-write`，目标态）。
pub fn resend_req(debt: &Debt) -> GroupsHereWriteReq {
    match &debt.what {
        Owe::Rename { name, .. } => GroupsHereWriteReq::Rename {
            id: debt.id.clone(),
            name: name.clone(),
        },
        Owe::Dissolve => GroupsHereWriteReq::Dissolve {
            id: debt.id.clone(),
        },
        Owe::Nest { chain, .. } => GroupsHereWriteReq::Nest {
            id: debt.id.clone(),
            chain: chain.clone(),
        },
        Owe::Place {
            rank,
            join,
            leave,
            chain,
            ..
        } => GroupsHereWriteReq::Place {
            items: vec![Placed {
                sid: debt.id.clone(),
                rank: rank.clone(),
                join: join.clone(),
                leave: leave.clone(),
            }],
            chain: chain.clone(),
        },
        Owe::Dismiss => GroupsHereWriteReq::Dismiss {
            sids: vec![debt.id.clone()],
        },
    }
}

/// 那台这一问答的那一片 ⇒ 这一条补不补。
pub fn due(debt: &Debt, here: &GroupsHere) -> Due {
    let record = here.groups.iter().find(|g| g.id == debt.id);
    let pointed = here.members.iter().any(|m| m.groups.contains(&debt.id));
    let member = here.members.iter().find(|m| m.sid == debt.id);
    let send = match &debt.what {
        // 条件写：那一片那一组还是欠下时那个 `named`（欠下之后没被写过）才补。
        Owe::Rename { was, .. } => was.is_some() && record.map(|g| g.named) == *was,
        Owe::Dissolve => record.is_some() || pointed,
        Owe::Nest { was, .. } => was.is_some() && record.map(|g| g.parent_rev) == *was,
        Owe::Place { was, .. } => member.is_some_and(|m| m.rank == *was),
        Owe::Dismiss => member.is_some_and(|m| m.bar),
    };
    if send {
        Due::Send
    } else {
        Due::Drop
    }
}

/// 欠的那台已不在机器表（`listed` 答机器表里有没有这个名字）⇒ 那几条到期。
pub fn gone(owed: &Owed, listed: impl Fn(&str) -> bool) -> Vec<Debt> {
    owed.owed
        .iter()
        .filter(|d| !listed(&d.machine.to_string()))
        .cloned()
        .collect()
}

/// 补成了的一条落到那一片上（这一问合的 · 上次所知都照补好的样子）。改名：`named` 是那台报的写后那一刻（那台的钟）；
/// 旧版后端不报 ⇒ 那一片的 `named` 不动（之后欠它的改名照旧值判，判不上就丢，不盖）。
pub fn apply(debt: &Debt, here: &mut GroupsHere, written: &GroupsHereWritten) {
    match &debt.what {
        Owe::Rename { name, .. } => {
            for g in here.groups.iter_mut().filter(|g| g.id == debt.id) {
                g.name = name.clone();
                g.named = written.named.unwrap_or(g.named);
            }
        }
        Owe::Nest { chain, .. } => {
            for g in here.groups.iter_mut().filter(|g| g.id == debt.id) {
                g.parent = chain.first().map(|c| c.id.clone());
                g.parent_rev = written.parent_rev.unwrap_or(g.parent_rev);
            }
        }
        Owe::Place { rank, .. } => {
            for m in here.members.iter_mut().filter(|m| m.sid == debt.id) {
                if rank.is_some() {
                    m.rank = rank.clone();
                }
            }
        }
        Owe::Dismiss => {
            for m in here.members.iter_mut().filter(|m| m.sid == debt.id) {
                m.bar = false;
                m.rank = None;
            }
        }
        Owe::Dissolve => {
            here.groups.retain(|g| g.id != debt.id);
            for m in &mut here.members {
                m.groups.retain(|g| *g != debt.id);
            }
        }
    }
}

/// 读这一端记着的那一份：没有 · 推不出家 ⇒ 空；读不懂 ⇒ `None`（不补、不覆盖）。
pub fn load_at(own: &Own) -> Option<Owed> {
    use crate::common::own_state::Read;
    let Ok(file) = own.at_home(DOC.rel) else {
        return Some(Owed::default());
    };
    match DOC.read(file.as_path()) {
        Read::Absent => Some(Owed::default()),
        Read::Present(o) => Some(o),
        Read::Unreadable(why) => {
            tracing::warn!(target: "groups", reason = %why.said, "groups-owed unreadable; not resending");
            None
        }
    }
}

/// 读—改—写一次（跨进程锁里；读不懂的不覆盖）。待补是这一端独有的 ④ ⇒ 只收本端写句柄。
pub fn edit_at(end: &crate::wire::spec::EndOwn, f: impl FnOnce(&mut Owed)) -> Result<(), Said> {
    use crate::common::own_state::Read;
    let own = end.own();
    let dir = own.home_dir()?;
    let file = own.at_home(DOC.rel)?;
    own.ensure_dir(&dir).map_err(|e| {
        Said::with_raw(
            copy_core::copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    let held = own.lock(&dir)?;
    let mut o = match DOC.read(file.as_path()) {
        Read::Absent => Owed::default(),
        Read::Present(o) => o,
        Read::Unreadable(why) => return Err(why),
    };
    f(&mut o);
    DOC.write(own, &dir, &held, &o)
}

/// ★ 常驻起来那一下（读不变成写）：盘上那一份是读得懂的旧版 ⇒ 锁里照这一版写回一次（原文由读写口留成 `.v<N>`）。
/// 没有 · 已是这一版 ⇒ 不写；读不懂 ⇒ `Err`、不写。回写了没有。
pub fn upgrade_on_start(own: &Own) -> Result<bool, Said> {
    let file = own.at_home(DOC.rel)?;
    if DOC.behind(file.as_path()).is_none() {
        return Ok(false);
    }
    let dir = own.home_dir()?;
    let held = own.lock(&dir)?;
    // 锁里再看一眼：等锁那一会儿别的进程可能已写回。
    if DOC.behind(file.as_path()).is_none() {
        return Ok(false);
    }
    use crate::common::own_state::Read;
    let o = match DOC.read(file.as_path()) {
        Read::Absent => return Ok(false),
        Read::Present(o) => o,
        Read::Unreadable(why) => return Err(why),
    };
    DOC.write(own, &dir, &held, &o)?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../tests/backend/history/groups_owed_tests.rs"]
mod tests;
