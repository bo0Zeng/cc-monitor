//! **一条会话隐不隐藏** —— 判定只住这里（[`judge`]，纯函数）。「隐藏」全产品一个意思：不占桌面标签页、不进历史默认清单；
//! 会话总览 · 需手动 · 通知照常。线上那一格是 [`Hidden`]（`{by, said}`，不隐藏 ⇒ `null`）。
//!
//! 带它的都经这里判：会话宣告那一帧（`observe/watcher.rs`）· `history-list` 每一行（`history/history_list.rs`）·
//! `history-search` 每一行（`faces/sessions/history/search_face.rs`）· `sessions-needs` 每一行与会话事实里的主会话 · 子会话
//! （`faces/sessions/history/history_face.rs`）· 进出隐藏组只写最少的那一格（[`ruled_now`]）。这台读一次的那几样事实在 [`Here`]；
//! 那一台的清单带它自己的（`history-list` 远端那一支）。单个那一格是注解、这条会话自己说的分身 · 一次性是 [`Own`]，
//! 调用方从自己手里那一份取了交进来（[`hidden_here`]）。
//!
//! 六档，先有先算：
//! 1. 单个那一格（注解 `hide`：`on` ⇒ 隐藏、`off` ⇒ 不隐藏）；
//! 2. 起会话时那一格（启动台账里记的 `--tab`，别名里写的也落在这里）；
//! 3. 一次性会话（适配层翻好的 `once`：活着的照进程状态文件、清单照记录）⇒ 隐藏，不设偏好；
//! 4. 分身会话 ⇒ 这台偏好「分身会话」；
//! 5. 有主会话（会话血缘）⇒ 这台偏好「子会话」；
//! 6. 都没有 ⇒ 不隐藏。

use super::history_annotations::Table;
use cmd_wire::sessions::session::{Hidden, HiddenBy, Hide, LaunchTab, Tab};
use copy_core::copy_text;

/// 这台偏好里那两格（线上形与缺省住 `cmd-wire`）。
pub use cmd_wire::sessions::session::Rules;

/// 判一条会话要的事实。
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts<'a> {
    /// 单个那一格（注解）。
    pub hide: Option<Hide>,
    /// 起会话时那一格（启动台账）。
    pub launch: Option<&'a LaunchTab>,
    /// 是不是一次性会话。
    pub once: bool,
    /// 是不是分身会话。
    pub bg: bool,
    /// 主会话叫什么（有主会话才有；叫法由调用方定，[`title_here`] 那一种）。
    pub parent: Option<&'a str>,
    /// 这台偏好。
    pub rules: Rules,
}

/// 第 1 档单独拿出来：单个那一格压过规则（`ruled` ＝ 除了这一格、规则判它隐不隐藏）。[`judge`] 先看的就是这一格；
/// 进出隐藏组写最少的那一下（`groups::move_at`）照它认此刻在不在隐藏组里。
pub fn with_own(hide: Option<Hide>, ruled: bool) -> bool {
    match hide {
        Some(Hide::On) => true,
        Some(Hide::Off) => false,
        None => ruled,
    }
}

/// **唯一的判定**（六档见头注）。不隐藏 ⇒ `None`。
///
/// 〔继承表〕标签页那一格：命令行或别名写了 `--tab` 照它；没写 ⇒ 不随调用方，照这台偏好（分身 · 有主会话各一格）。
pub fn judge(f: &Facts) -> Option<Hidden> {
    let hide = |by: HiddenBy, said: String| Some(Hidden { by, said });
    match f.hide {
        Some(Hide::On) => return hide(HiddenBy::Own, copy_text("history.row.hidden", &[])),
        Some(Hide::Off) => return None,
        None => {}
    }
    if let Some(l) = f.launch {
        return match (l.tab, l.alias.as_deref()) {
            (Tab::Show, _) => None,
            (Tab::Hide, Some(name)) => hide(
                HiddenBy::Alias,
                copy_text("beSession.hidden.alias", &[("name", name)]),
            ),
            (Tab::Hide, None) => hide(HiddenBy::Launch, copy_text("beSession.hidden.launch", &[])),
        };
    }
    if f.once {
        return hide(HiddenBy::Once, copy_text("beSession.hidden.once", &[]));
    }
    if f.bg {
        return match f.rules.bg_tab {
            Tab::Show => None,
            Tab::Hide => hide(HiddenBy::Bg, copy_text("beSession.hidden.bg", &[])),
        };
    }
    match (f.parent, f.rules.child_tab) {
        (Some(parent), Tab::Hide) => hide(
            HiddenBy::Child,
            copy_text("beSession.hidden.child", &[("parent", parent)]),
        ),
        _ => None,
    }
}

/// 这条会话自己说的那两样（分身 · 一次性），调用方从手里那一份交进来：有记录行的交记录行说的（全文搜索那一行 · [`recorded`]），
/// watcher 交宣告时那一份；活着的那一侧（活会话表的一次性）由 [`Here`] 并上。两边是同一份词表翻的（适配层）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Own {
    /// 是不是分身会话。
    pub bg: bool,
    /// 是不是一次性会话。
    pub once: bool,
}

/// 这条会话的记录说的那两样（按 sid 找那一份、现扫；找不到 ⇒ 都没有）。
pub fn recorded(home: impl crate::agents::IntoHomes, sid: &str) -> Own {
    crate::agents::find_session_in(home, sid)
        .ok()
        .map(|at| super::listing::analyze_session(&at.file))
        .map_or_else(Own::default, |r| Own {
            bg: r.is_bg,
            once: r.is_once,
        })
}

/// 这台读一次的那几样（启动台账 · 会话血缘 · 偏好 · 此刻活着的一次性会话；单个那一格是注解，调用方手里那一份）：一问里要判好几条时读一次、逐条判。读不到的那一样当没有。
#[derive(Debug, Clone, Default)]
pub struct Here {
    pub ledger: super::launch_book::Book,
    pub lineage: crate::lineage::Book,
    pub rules: Rules,
    /// 这台此刻活着的一次性会话（活会话表那一份，[`super::live_table::LiveTable::once`]）。
    pub once: std::collections::BTreeSet<String>,
}

impl Here {
    /// 现读这台那几份（家说不出 ⇒ 空的）。
    pub fn read_now() -> Here {
        Here::read_with(&super::live_table::now(&crate::agents::local_homes()))
    }

    /// [`Here::read_now`]，活会话表由调用方给（手里已经有一份的不再读一遍）。
    pub fn read_with(live: &super::live_table::LiveTable) -> Here {
        Here {
            once: live.once(),
            ..Here::read_in(
                crate::platform::paths::data_home().as_deref(),
                crate::common::machine_prefs::read_now().prefs().rules(),
            )
        }
    }

    /// [`Here::read_now`] 的可喂夹具那一半：数据目录 · 偏好由调用方给。
    pub(crate) fn read_in(data: Option<&std::path::Path>, rules: Rules) -> Here {
        let ledger = data
            .and_then(|d| {
                super::launch_book::read_book(d)
                    .map_err(|e| {
                        tracing::warn!(target: "session_hidden", reason = %e.logged(), "launch ledger unreadable; hides from it not applied");
                    })
                    .ok()
            })
            .unwrap_or_default();
        let lineage = data
            .map(
                |d| match crate::lineage::read_cached(&d.join(crate::lineage::FILE_NAME)) {
                    crate::common::own_state::Read::Present(b) => b,
                    crate::common::own_state::Read::Absent => crate::lineage::Book::default(),
                    crate::common::own_state::Read::Unreadable(e) => {
                        tracing::warn!(target: "session_hidden", reason = %e.logged(), "lineage unreadable; child hides not applied");
                        crate::lineage::Book::default()
                    }
                },
            )
            .unwrap_or_default();
        Here {
            ledger,
            lineage,
            rules,
            once: Default::default(),
        }
    }

    /// 这条会话的主会话（会话血缘）。
    pub fn parent_of(&self, sid: &str) -> Option<&str> {
        self.lineage.parent_of(sid)
    }

    /// 判这条会话（`hide` ＝ 注解里单个那一格；`own` ＝ 它自己说的那两样，一次性再并上活会话表；`title_of` ＝ 主会话叫什么）。
    pub(crate) fn hidden(
        &self,
        hide: Option<Hide>,
        sid: &str,
        own: Own,
        title_of: &dyn Fn(&str) -> String,
    ) -> Option<Hidden> {
        let parent = self.parent_of(sid).map(title_of);
        judge(&Facts {
            hide,
            launch: self.ledger.tabs.get(sid),
            once: own.once || self.once.contains(sid),
            bg: own.bg,
            parent: parent.as_deref(),
            rules: self.rules,
        })
    }
}

/// 隐藏的规则那一侧住的两份文件（这台偏好 · 会话血缘）：动了就该重判（观测侧挂耳朵）。说不出位置的那一份不在里面。
pub fn rule_files() -> Vec<std::path::PathBuf> {
    [
        crate::common::machine_prefs::path_now(),
        crate::platform::paths::data_home().map(|d| d.join(crate::lineage::FILE_NAME)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// 除了单条那一格、规则判这条会话隐不隐藏（进出隐藏组只写最少的那一格要它，`groups::move_at`）：
/// 这条会话自己说的照 [`recorded_live`]；同 [`hidden_here`] 一个口子，只把单条那一格置空。
pub fn ruled_now(
    here: &Here,
    live_bg: &std::collections::BTreeSet<String>,
    home: &[crate::agents::AgentHome],
    annotations: &Table,
    sid: &str,
) -> bool {
    here.hidden(None, sid, recorded_live(home, live_bg, sid), &|p| {
        title_here(p, annotations)
    })
    .is_some()
}

/// 手里没有记录行的调用方交的那一份：那条记录说的（[`recorded`]；结束了的一次性会话只剩记录说），分身再并上这台活会话表（`live_bg`）。
pub fn recorded_live(
    home: impl crate::agents::IntoHomes,
    live_bg: &std::collections::BTreeSet<String>,
    sid: &str,
) -> Own {
    let own = recorded(home, sid);
    Own {
        bg: own.bg || live_bg.contains(sid),
        ..own
    }
}

/// 这条会话隐不隐藏（`annotations` ＝ 这台的注解：单个那一格从它取；`own` ＝ 它自己说的那两样；`title_of` ＝ 主会话叫什么）。
pub fn hidden_here(
    here: &Here,
    annotations: &Table,
    sid: &str,
    own: Own,
    title_of: &dyn Fn(&str) -> String,
) -> Option<Hidden> {
    here.hidden(
        annotations.get(sid).and_then(|e| e.hide),
        sid,
        own,
        title_of,
    )
}

/// 叫这条会话什么（这台的）：改过的名 ＞ 记录里的标题 · 第一句（与历史清单 · 标签页同一条规则，[`super::search_rules::session_label`]）；
/// 记录找不到 ⇒ 那条规则里「记录没读到」那一档。
pub fn title_here(sid: &str, annotations: &Table) -> String {
    let custom = annotations.get(sid).and_then(|e| e.custom_title.clone());
    let found = crate::agents::find_session_in(&crate::agents::local_homes(), sid).ok();
    title_found(crate::agents::REGISTRY, found.as_ref(), sid, custom)
}

/// [`title_here`] 的可喂夹具那一半：`found` ＝ 按 sid 找到的那一份（找不到 ⇒ `None`）。
/// 记录里的那几样照找到它的那一家（`at.kind`）读，不照路径另认；`registry` 里没有那一家 ⇒ 说不清。
pub(crate) fn title_found(
    registry: &[crate::agents::Adapter],
    found: Option<&crate::agents::SessionAt>,
    sid: &str,
    custom: Option<String>,
) -> String {
    match found {
        Some(at) => super::listing::session_title_as(registry, at.kind, &at.file, custom),
        None => {
            super::search_rules::session_label(&super::search_rules::LabelFacts::unread(
                sid, custom,
            ))
            .0
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/history/session_hidden_tests.rs"]
mod tests;
