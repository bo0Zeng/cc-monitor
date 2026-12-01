//! cc-bus 的范围：组。`bus-send` 核完信封各格之后在这里判这一封送不送得到，规矩只在后端这一处，脚本不判。
//!
//! - 发件人在几组 ⇒ 收件人得是这几组并起来的组员之一；不是 ⇒ `not_same_group`（原话说发件人在哪几组）。
//! - 发件人不在任何组 ⇒ 照今天，发给谁都行。
//! - 组照 `groups-read` 那一份（并几台 · 判定都在 `history/groups.rs`）：先问这台的常驻（各台，`resident::groups_via_resident`），常驻不在只读这台。
//!   这台那一片没读成（两边都没答 · 这台那一格读不到）⇒ `no_roster`，不退回成全放行。
//! - 整组投递不做。
//!
//! ⚠ 组范围是协作约定，不是安全边界：`from` 是发信端自报的会话 id（信封只核它的形状，[`super::envelope`]），后端不核
//! 「发这一封的进程真是那条会话」——这一版本机入口没取对端进程号（`bus-send` 走的是一条普通帧命令，交到这里时手上没有它；
//! 套接字那一头系统给得出，要用得先一路递下来、再按进程认出会话），别台交来的那一跳更说不清。同一个用户的任何进程都能自称组里的某一条、或自称不在任何组的那一条（后者谁都够得到）。
//! 它挡的是 agent 之间串错台、发错人，挡不住有意冒名；要挡冒名得先在入口按对端进程认出会话，这一版不做。

use cmd_wire::sessions::groups::GroupsRead;
use cmd_wire::sessions::history::listing::HistoryMachineRead as Read;

use crate::common::said::Said;

/// 这台那一片算不算读到了：答了 · 上次所知都算（上次所知也是一份名单）；读不到 · 没同步过不算。
fn here_read(r: &GroupsRead) -> Result<(), String> {
    match r
        .machines
        .iter()
        .find(|m| m.origin.is_local())
        .map(|m| &m.read)
    {
        Some(Read::Ok { .. } | Read::Stale { .. }) => Ok(()),
        Some(Read::Failed { why }) => Err(why.clone()),
        Some(Read::Unread) | None => Err("this machine's slice was not read".into()),
    }
}

/// 判一封：`roster` 是读到的那一份，或没读成的那一句。纯函数。
pub(crate) fn scope(from: &str, to: &str, roster: Result<&GroupsRead, &str>) -> Result<(), Said> {
    let r = roster
        .map_err(str::to_string)
        .and_then(|r| here_read(r).map(|()| r))
        .map_err(|why| Said::new("no_roster", format!("group roster not read: {why}")))?;
    // 只算人起的组：隐藏组的组员是规则判出来的，不是谁跟谁一伙。
    let mine: Vec<_> = r
        .groups
        .iter()
        .filter(|g| g.kind == cmd_wire::sessions::groups::GroupKind::User)
        .filter(|g| g.members.iter().any(|m| m.sid == from))
        .collect();
    if mine.is_empty() || mine.iter().any(|g| g.members.iter().any(|m| m.sid == to)) {
        return Ok(());
    }
    let names: Vec<String> = mine
        .iter()
        .map(|g| g.name.clone().unwrap_or_else(|| g.id.clone()))
        .collect();
    Err(Said::new(
        "not_same_group",
        format!("`to` {to:?} is in none of the sender's groups: {names:?}"),
    ))
}

/// 读名单：先问这台的常驻（`groups-read` 问到各台），常驻不在只读这台；都没成 ⇒ 那一句。
pub(crate) async fn groups_now(tz: crate::common::time::Tz) -> Result<GroupsRead, String> {
    match crate::control::machines::resident::groups_via_resident(&tz).await {
        Ok(r) => Ok(r),
        Err(why) => {
            tracing::info!("cc-bus 范围：常驻没答（{why}），只读这台的组");
            crate::history::groups::read_here(tz)
                .await
                .map_err(|here| format!("resident: {why}; this machine: {here}"))
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/bus/cc_bus_scope_tests.rs"]
mod tests;
