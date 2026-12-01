//! 「待办」那几件：这台后端按事实判类 · 态、算好要贴的东西（行号 · diff · 合好的整份），界面只画。
//!
//! - 类：`must`（要做）· `install`（要装）· `decide`（待定）· `installOptional`（要装 · 可选）· `optional`（可选）。
//!   角标只数前三类里还没做完的（[`badge`]）。
//! - 态：`todo` · `done`（自己认出）· `expired`（贴过的失效了，升成要做）· `blocked`（先决没满足）· `declined`（可选的点过「不用了」）。
//!   「已复制」只住界面（点了复制的那一刻），不进这里。
//! - 小标签的字与类、状态点的色也在这里照类 · 态写好（[`face`]），界面照摆。
//! - 判定只在这里：事实由 [`gather`] 从这台收（别名块 · PATH 上的 ccm · 设置文件 · 记下的选择），本模块是纯函数。

pub(crate) mod gather;
pub mod marks;
pub(crate) mod sshd;

use crate::common::cells::Words;
use crate::common::json_patch::{self as patch, Plan};
use crate::common::line_diff;
use crate::footprint::data::{Missing, UndoAt};
use cmd_wire::sessions::record::{LineDiff, LineDiffKind, LineDiffRow};
use copy_core::copy_text;
use serde_json::Value;

/// PATH 上先找到的那个 `ccm` 不是落点那一份。
pub(crate) struct StaleCcm {
    pub path: String,
    /// 它所在的目录这个用户写不了 ⇒ 命令前加 `sudo`。
    pub needs_root: bool,
    /// 它字节里带 cc-monitor 的身份戳（旧的一份）⇒ 给删的命令；不带（别的程序也叫 ccm · 读不了）⇒ 只指着它，删不删由人定。
    pub ours: bool,
}

/// 你选了「我自己贴」那 N 行。
pub(crate) struct SelfPaste {
    pub rc: String,
    pub lines: Vec<String>,
    /// 贴在第几行之后（那份文件现在的行数）。
    pub after_line: usize,
    /// 那份文件里已经有别名块了。
    pub present: bool,
}

/// 块外与清单同名的函数。
pub(crate) struct Clash {
    pub name: String,
    pub path: String,
    pub line: usize,
    /// `yours` · `list` · `unclear`。
    pub wins: String,
}

/// 一份文件里确证失效的几行（行号 · 原文）。
pub(crate) struct DeadLines {
    pub path: String,
    pub lines: Vec<(usize, String)>,
}

/// 直接敲的 agent 也走中转（实时显示）：一家一件。
pub(crate) struct Relay {
    /// 那一家的路由名（这一件的 id 按它分）。
    pub agent: String,
    /// 那一家给人看的名字。
    pub name: String,
    /// 地址住那份文件里哪一格（位置行）。
    pub slot: &'static str,
    /// （现在的内容, 地址）→ 合好的整份（那一家的格式，注册表 `SettingsEnvFace.merge`）。
    pub merge: fn(&str, &str) -> Option<String>,
    /// `installed` · `stale` · `absent`（`endpoint::OptinState`）。
    pub state: String,
    pub path: String,
    /// 那份设置文件现在的内容（不在 ⇒ `None`）。
    pub text: Option<String>,
    /// 要写进去的地址（插的是只许直通那一把）；生成不了 ⇒ `None`。
    pub url: Option<String>,
    /// 这台此刻活着的会话所在的项目里，第一个自己写了上游地址、盖住这一格的（`SettingsEnvFace.covered_in`）。
    pub covered: Option<Covered>,
}

/// 盖住用户级那一格的那个项目 · 那份设置文件。
pub(crate) struct Covered {
    pub project: String,
    pub file: String,
}

impl Relay {
    /// 按现在的内容合上地址的那一份改法（合不出 ⇒ `None`）。
    fn plan(&self, url: &str) -> Option<Plan> {
        let now = self.text.as_deref().unwrap_or("");
        Some(patch::plan_of(now, (self.merge)(now, url)?))
    }
}

/// 一家的 cc-bus 自动收信钩子（`hooks-diag` 那一家的那一份）。
pub(crate) struct Hooks {
    /// 那一家（注册表 `kind`；待办的 id 带它）。
    pub kind: String,
    /// 这台装了 cc-bus（入口在）。
    pub ccbus: bool,
    /// 钩子在、指向的入口在。
    pub installed: bool,
    pub path: String,
    pub text: Option<String>,
    /// 要加的：每一项（键路径 · 那一项；路径照那一家的拼法，见 `control::bus::public::slots_of`），往那条路径上的数组末尾加。
    pub items: Vec<(Vec<String>, Value)>,
    /// 那一家声明了信任 ⇒ 那一条的信任（不声明 ⇒ `None`）。
    pub trust: Option<HookTrustTodo>,
}

/// 一条收信钩子的信任那一件：记在哪份 · 现在的内容 · 对没对上 · 记上之后的整份（那一家的 `merge` 并好的；并不出 ⇒ `None`）。
pub(crate) struct HookTrustTodo {
    pub path: String,
    pub text: Option<String>,
    pub trusted: bool,
    pub whole: Option<String>,
}

/// 收齐的事实。
pub(crate) struct Facts {
    pub windows: bool,
    /// 足迹里这台确实缺的那几样（`data.rs::missing`）。
    pub needs_install: Vec<Missing>,
    pub stale_ccm: Option<StaleCcm>,
    pub self_paste: Option<SelfPaste>,
    pub clashes: Vec<Clash>,
    pub dead: Vec<DeadLines>,
    pub relay: Vec<Relay>,
    /// 声明了收信钩子的每一家各一份（这台跑不了 cc-bus ⇒ 空）。
    pub hooks: Vec<Hooks>,
    /// 用户自己配的（全局 · 本项目 · 项目文件里的）、要登录的 MCP（`mcp-read` 那一份判定）。
    pub mcp_login: Vec<McpLogin>,
    /// 各家账号 0 比别的号缺的那几格信任（信任同步不写账号 0，`trust_share_exec::zero_gaps`）。
    pub zero_trust: Vec<crate::accounts::manage::trust_share_exec::ZeroGap>,
    /// 清单里号目录不在账号库里的号（预标与同步信任都不写它，`trust_share_exec::outside_library`）。
    pub outside_library: Vec<crate::accounts::manage::trust_share_exec::OutsideLibrary>,
    /// 这台 sshd 的配置关了端口转发的那一行（说不清 / 没装 sshd ⇒ `None`）。
    pub sshd: Option<sshd::ForwardingOff>,
    /// 点过「不用了」的那几件（`marks.rs`）。
    pub declined: Vec<String>,
}

/// 一个要登录的 MCP：哪一家的 · 名字 · 在哪几个号里（账号库里的名字；没设账号 ⇒ 空）· 登录那一行。
pub(crate) struct McpLogin {
    pub kind: &'static str,
    pub name: String,
    pub who: Vec<String>,
    /// 登录要敲的那一行（那一家的 argv 拼成的，`agents::mcp_login_argv_among`）。
    pub command: String,
}

/// 一件的类（急的在前：声明次序就是排序次序）。角标只数前三类（要做 · 要装 · 待定）。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChoreKind {
    Must,
    Decide,
    Install,
    InstallOptional,
    Optional,
}

/// 那台判出的态（「已复制」只住界面）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChoreState {
    Todo,
    Done,
    /// 贴过的失效了，升成要做。
    Expired,
    /// 先决没满足。
    Blocked,
    /// 可选的点过「不用了」。
    Declined,
}

/// 一件名字旁那枚小标签：字 ＋ 管颜色的类（过期的照要做上色）。界面照摆；「已复制」那一枚只住界面。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub(crate) struct ChoreTag {
    pub(crate) text: String,
    pub(crate) kind: ChoreKind,
}

/// 一件前面那颗状态点的色：已做 绿 · 要做 / 过期 红 · 待定 / 要装 琥珀 · 余下空心。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChoreTone {
    Ok,
    Bad,
    Warn,
    Muted,
}

/// 类 · 态定了之后那一件的小标签与点色（[`chores`] 末尾一处填）。
fn face(kind: ChoreKind, state: ChoreState) -> (ChoreTag, ChoreTone) {
    let text = match (state, kind) {
        (ChoreState::Expired, _) => copy_text("dataPage.state.expired", &[]),
        (ChoreState::Blocked, _) => copy_text("dataPage.state.blocked", &[]),
        (_, ChoreKind::Must) => copy_text("dataPage.kind.must", &[]),
        (_, ChoreKind::Install) => copy_text("dataPage.install.kind", &[]),
        (_, ChoreKind::Decide) => copy_text("dataPage.kind.decide", &[]),
        (_, ChoreKind::InstallOptional) => copy_text("dataPage.install.kindOptional", &[]),
        (_, ChoreKind::Optional) => copy_text("dataPage.kind.optional", &[]),
    };
    // 过期的那一件类已升成要做，小标签的类 · 点色照类走就是要做那一色。
    let tag = ChoreTag { text, kind };
    let tone = match (state, kind) {
        (ChoreState::Done, _) => ChoreTone::Ok,
        (_, ChoreKind::Must) => ChoreTone::Bad,
        (_, ChoreKind::Decide | ChoreKind::Install) => ChoreTone::Warn,
        _ => ChoreTone::Muted,
    };
    (tag, tone)
}

/// 收着时那颗主按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChoreAction {
    CopyCommand,
    CopySnippet,
    Decide,
    Locate,
    How,
    InstallFirst,
}

/// 要贴的那几行 ⇒ 那一件的行差（与写类工具那一张卡同一形；「+N −M」那一句在 [`line_diff::stat`] 一处写）。
fn diff_of(rows: Vec<LineDiffRow>, notice: Option<Words>) -> LineDiff {
    let count = |k: LineDiffKind| rows.iter().filter(|r| r.kind == k).count() as u32;
    let (added, removed) = (count(LineDiffKind::Add), count(LineDiffKind::Del));
    line_diff::assemble(rows, added, removed, false, notice)
}

fn row(kind: LineDiffKind, text: &str, old_no: Option<u32>, new_no: Option<u32>) -> LineDiffRow {
    LineDiffRow {
        kind,
        text: text.to_string(),
        old_no,
        new_no,
    }
}

/// 「待办」的一件（`data-report` 的 `todo[]`）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub(crate) struct Chore {
    pub(crate) id: String,
    pub(crate) kind: ChoreKind,
    pub(crate) state: ChoreState,
    pub(crate) name: String,
    pub(crate) loc: String,
    pub(crate) said: String,
    pub(crate) why: String,
    pub(crate) steps: Vec<String>,
    /// 要贴的那几行的行差（与写类工具那一张卡同一形）；没有要贴进文件的（命令一类）⇒ 缺。
    pub(crate) diff: Option<LineDiff>,
    pub(crate) copy: Option<String>,
    pub(crate) whole: Option<String>,
    /// 「整份」盖了哪几件（同一份文件里两件都没做 ⇒ 两件的 id）。
    pub(crate) whole_covers: Vec<String>,
    pub(crate) file: Option<String>,
    /// 去哪一处做（设置窗的页 · 栏 · 锚点）。
    pub(crate) go: Option<UndoAt>,
    pub(crate) how_url: Option<String>,
    pub(crate) action: ChoreAction,
    /// 名字旁那枚小标签（类 · 态定了之后写好）。
    pub(crate) tag: ChoreTag,
    /// 状态点的色。
    pub(crate) tone: ChoreTone,
    /// 这台后端新认出它做成了（[`recognize`]：从没做 · 过期变成已做之后 [`RECOGNIZED_SECS`] 之内）：段头下那一句「已认出 …」照它列。
    /// 没认出 ⇒ 不上线（缺 ＝ 假；旧版后端答的也没有这一格）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub(crate) newly_done: bool,
}

impl Chore {
    /// 小标签与点色留空，[`chores`] 末尾照定下的类 · 态一处填。
    pub(crate) fn new(id: impl Into<String>, kind: ChoreKind, action: ChoreAction) -> Chore {
        Chore {
            id: id.into(),
            kind,
            state: ChoreState::Todo,
            name: String::new(),
            loc: String::new(),
            said: String::new(),
            why: String::new(),
            steps: vec![],
            diff: None,
            copy: None,
            whole: None,
            whole_covers: vec![],
            file: None,
            go: None,
            how_url: None,
            action,
            tag: ChoreTag {
                text: String::new(),
                kind,
            },
            tone: ChoreTone::Muted,
            newly_done: false,
        }
    }
}

/// 一件做成之后「新认出已做」带多久（秒）：这段时间里谁来问都带着，不被先问的那一个吃掉。
pub(crate) const RECOGNIZED_SECS: u64 = 600;

/// 这台后端记着的每件上一次答出的态，与它做成被认出的那一刻（[`recognize`] 的手上那一份；不落盘）。
#[derive(Debug, Default)]
pub(crate) struct Recognized {
    last: std::collections::HashMap<String, (ChoreState, Option<u64>)>,
}

/// ★ 「新认出已做」唯一一处判：上一次 `Todo` · `Expired`、这一次 `Done` ⇒ 记下 `now`；记着的那一刻起 [`RECOGNIZED_SECS`] 之内答出的每件带 `newly_done`；
/// 这一次不是 `Done` ⇒ 记的那一刻作废。上一次 `Blocked` · `Declined` · 没见过 ⇒ 变 `Done` 不记（不是人刚去做了）。
pub(crate) fn recognize(seen: &mut Recognized, todo: &mut [Chore], now: u64) {
    for c in todo.iter_mut() {
        let before = seen.last.get(&c.id).copied();
        let at = match (c.state, before) {
            (ChoreState::Done, Some((ChoreState::Todo | ChoreState::Expired, _))) => Some(now),
            (ChoreState::Done, Some((_, at))) => at,
            _ => None,
        };
        c.newly_done = at.is_some_and(|t| now.saturating_sub(t) < RECOGNIZED_SECS);
        seen.last.insert(c.id.clone(), (c.state, at));
    }
}

/// 「待办」各类的件数（`data-report` 的 `counts`，跨台由 `chores-merge` 逐格相加）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub struct ChoreCounts {
    /// 进角标的：要做 ＋ 待定 ＋ 要装，还没做完的（没做 · 过期）。
    pub(crate) badge: usize,
    /// 还没做完的：不是已做、也不是不用了。
    pub(crate) open: usize,
    /// 还没做完的要做（过期的本来就升成要做）。以下四类合起来就是 `open`。
    pub(crate) must: usize,
    /// 还没做完的待定。
    pub(crate) decide: usize,
    /// 还没做完的要装。
    pub(crate) install: usize,
    /// 还没做完的要装 · 可选与可选（含先决没满足的）。
    pub(crate) optional: usize,
    /// 已做。
    pub(crate) done: usize,
}

impl ChoreCounts {
    fn add(self, o: ChoreCounts) -> ChoreCounts {
        ChoreCounts {
            badge: self.badge + o.badge,
            open: self.open + o.open,
            must: self.must + o.must,
            decide: self.decide + o.decide,
            install: self.install + o.install,
            optional: self.optional + o.optional,
            done: self.done + o.done,
        }
    }
}

/// 一台各件 ⇒ 各类件数。
pub(crate) fn counts(chores: &[Chore]) -> ChoreCounts {
    let mut n = ChoreCounts::default();
    for c in chores {
        match c.state {
            ChoreState::Done => n.done += 1,
            ChoreState::Declined => {}
            ChoreState::Todo | ChoreState::Expired | ChoreState::Blocked => {
                n.open += 1;
                *match c.kind {
                    ChoreKind::Must => &mut n.must,
                    ChoreKind::Decide => &mut n.decide,
                    ChoreKind::Install => &mut n.install,
                    ChoreKind::InstallOptional | ChoreKind::Optional => &mut n.optional,
                } += 1;
                if c.state != ChoreState::Blocked
                    && matches!(
                        c.kind,
                        ChoreKind::Must | ChoreKind::Install | ChoreKind::Decide
                    )
                {
                    n.badge += 1;
                }
            }
        }
    }
    n
}

/// 几台的件数合成一份（`chores-merge`）：逐格相加。纯计算。
pub fn merge_counts(machines: Vec<ChoreCounts>) -> ChoreCounts {
    machines
        .into_iter()
        .fold(ChoreCounts::default(), ChoreCounts::add)
}

/// 事实 ⇒ 各件（急的在前：要做 · 待定 · 要装 · 要装 · 可选 · 可选）。
pub(crate) fn chores(f: &Facts) -> Vec<Chore> {
    let mut out: Vec<Chore> = Vec::new();
    if let Some(s) = &f.sshd {
        let mut c = Chore::new("sshd-forwarding", ChoreKind::Must, ChoreAction::CopySnippet);
        let line = s.line.to_string();
        c.name = copy_text("beChore.sshd.name", &[]);
        c.loc = copy_text("beChore.sshd.loc", &[("path", &s.path), ("line", &line)]);
        c.said = copy_text("beChore.sshd.said", &[]);
        c.why = copy_text("beChore.sshd.why", &[("path", &s.path), ("line", &line)]);
        c.steps = vec![
            copy_text("beChore.sshd.stepOpen", &[("path", &s.path)]),
            copy_text("beChore.step.replace", &[("line", &line), ("n", "1")]),
            copy_text("beChore.sshd.stepReload", &[]),
        ];
        let at = u32::try_from(s.line).ok();
        c.diff = Some(diff_of(
            vec![
                row(LineDiffKind::Del, &line_diff::cell(&s.text), at, None),
                row(LineDiffKind::Add, &line_diff::cell(&s.fix), None, at),
            ],
            None,
        ));
        c.copy = Some(s.fix.clone());
        c.file = Some(s.path.clone());
        out.push(c);
    }
    if let Some(s) = f.stale_ccm.as_ref().filter(|s| !s.ours) {
        // 不是 cc-monitor 放的：不给 `rm`（删的是别人的程序），只指着那份文件说它挡在前面。
        let mut c = Chore::new("other-ccm", ChoreKind::Decide, ChoreAction::Locate);
        c.name = copy_text("beChore.otherCcm.name", &[]);
        c.loc = s.path.clone();
        c.said = copy_text("beChore.otherCcm.said", &[]);
        c.why = copy_text("beChore.otherCcm.why", &[("path", &s.path)]);
        c.steps = vec![copy_text("beChore.otherCcm.step", &[])];
        c.file = Some(s.path.clone());
        out.push(c);
    }
    if let Some(s) = f.stale_ccm.as_ref().filter(|s| s.ours) {
        let mut c = Chore::new("stale-ccm", ChoreKind::Must, ChoreAction::CopyCommand);
        c.name = copy_text("beChore.staleCcm.name", &[]);
        c.loc = s.path.clone();
        c.said = copy_text("beChore.staleCcm.said", &[]);
        c.why = copy_text("beChore.staleCcm.why", &[("path", &s.path)]);
        c.steps = vec![copy_text("beChore.staleCcm.step", &[])];
        let cmd = format!("rm {}", shell_quote_core::posix_quote(&s.path));
        c.copy = Some(if s.needs_root {
            format!("sudo {cmd}")
        } else {
            cmd
        });
        out.push(c);
    }
    if let Some(p) = &f.self_paste {
        let mut c = Chore::new("self-paste", ChoreKind::Must, ChoreAction::CopySnippet);
        let n = p.lines.len().to_string();
        let line = p.after_line.to_string();
        c.name = copy_text("beChore.selfPaste.name", &[]);
        c.loc = copy_text(
            "beChore.selfPaste.loc",
            &[("path", &p.rc), ("n", &n), ("line", &line)],
        );
        c.said = copy_text("beChore.selfPaste.said", &[("n", &n)]);
        c.why = copy_text("beChore.selfPaste.why", &[]);
        c.steps = vec![
            copy_text("beChore.step.open", &[("path", &p.rc)]),
            copy_text("beChore.selfPaste.step", &[("line", &line), ("n", &n)]),
            copy_text("beChore.selfPaste.stepSave", &[]),
        ];
        let rows = p.lines.iter().enumerate().map(|(k, l)| {
            let at = u32::try_from(p.after_line + k + 1).ok();
            row(LineDiffKind::Add, &line_diff::cell(l), None, at)
        });
        c.diff = Some(diff_of(rows.collect(), None));
        c.copy = Some(p.lines.join("\n"));
        c.file = Some(p.rc.clone());
        if p.present {
            c.state = ChoreState::Done;
        }
        out.push(c);
    }
    for k in &f.clashes {
        let mut c = Chore::new(
            format!("clash:{}", k.name),
            ChoreKind::Decide,
            ChoreAction::Decide,
        );
        let line = k.line.to_string();
        c.name = copy_text("beChore.clash.name", &[("name", &k.name)]);
        c.loc = copy_text("beChore.sshd.loc", &[("path", &k.path), ("line", &line)]);
        c.said = match k.wins.as_str() {
            "yours" => copy_text("beChore.clash.winsYours", &[]),
            "list" => copy_text("beChore.clash.winsList", &[]),
            _ => copy_text("beChore.clash.winsUnclear", &[]),
        };
        c.why = copy_text("beChore.clash.why", &[("name", &k.name)]);
        c.copy = Some(format!("{}:{}", k.path, k.line));
        c.file = Some(k.path.clone());
        c.go = Some(UndoAt::at("machine", "config", "clash"));
        out.push(c);
    }
    for n in &f.needs_install {
        let required = n.required;
        let mut c = Chore::new(
            format!("install:{}", n.id),
            if required {
                ChoreKind::Install
            } else {
                ChoreKind::InstallOptional
            },
            ChoreAction::How,
        );
        c.name = n.name.clone();
        c.loc = n.what.to_string();
        c.said = if required {
            copy_text("beChore.install.saidRequired", &[])
        } else {
            copy_text("beChore.install.saidOptional", &[])
        };
        c.why = c.said.clone();
        c.how_url = n.how_url.map(str::to_string);
        out.push(c);
    }
    for d in &f.dead {
        let mut c = Chore::new(
            format!("dead:{}", d.path),
            ChoreKind::Optional,
            ChoreAction::Locate,
        );
        let file = d
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&d.path)
            .to_string();
        let nums: Vec<String> = d.lines.iter().map(|(n, _)| n.to_string()).collect();
        c.name = copy_text(
            "beChore.dead.name",
            &[("file", &file), ("n", &d.lines.len().to_string())],
        );
        c.loc = copy_text(
            "beChore.dead.loc",
            &[("path", &d.path), ("lines", &nums.join(", "))],
        );
        c.said = copy_text("beChore.dead.said", &[]);
        c.why = copy_text("beChore.dead.why", &[]);
        c.steps = d
            .lines
            .iter()
            .map(|(n, text)| {
                copy_text(
                    "beChore.dead.step",
                    &[("n", &n.to_string()), ("text", text)],
                )
            })
            .collect();
        c.copy = d.lines.first().map(|(n, _)| format!("{}:{}", d.path, n));
        c.file = Some(d.path.clone());
        out.push(c);
    }
    let mut same_file: Vec<(usize, Plan)> = Vec::new();
    for r in &f.relay {
        let mut c = Chore::new(
            format!("relay:{}", r.agent),
            ChoreKind::Optional,
            ChoreAction::CopySnippet,
        );
        c.name = copy_text("beChore.relay.name", &[("agent", &r.name)]);
        c.loc = copy_text("beChore.relay.loc", &[("path", &r.path), ("slot", r.slot)]);
        c.why = copy_text("beChore.relay.why", &[]);
        c.file = Some(r.path.clone());
        match (r.state.as_str(), &r.url) {
            ("installed", _) => {
                c.state = ChoreState::Done;
                match &r.covered {
                    Some(k) => {
                        c.said = copy_text("beChore.relay.saidCovered", &[("project", &k.project)]);
                        c.why = copy_text("beChore.relay.whyCovered", &[("file", &k.file)]);
                    }
                    None => c.said = copy_text("beChore.relay.saidDone", &[]),
                }
            }
            (_, None) => {
                c.state = ChoreState::Blocked;
                c.said = copy_text("beChore.relay.saidBlocked", &[]);
            }
            (state, Some(url)) => {
                if state == "stale" {
                    c.kind = ChoreKind::Must;
                    c.state = ChoreState::Expired;
                    c.said = copy_text("beChore.relay.saidExpired", &[]);
                } else {
                    c.said = copy_text("beChore.relay.saidTodo", &[]);
                }
                if let Some(p) = r.plan(url) {
                    fill_plan(&mut c, &r.path, &p);
                    same_file.push((out.len(), p));
                }
            }
        }
        out.push(c);
    }
    for h in f.hooks.iter().filter(|_| !f.windows) {
        let mut c = Chore::new(
            format!("cc-bus-hooks:{}", h.kind),
            ChoreKind::Optional,
            ChoreAction::CopySnippet,
        );
        c.name = copy_text("beChore.hooks.name", &[]);
        c.loc = copy_text("beChore.hooks.loc", &[("path", &h.path)]);
        c.why = copy_text("beChore.hooks.why", &[]);
        c.file = Some(h.path.clone());
        if !h.ccbus {
            c.state = ChoreState::Blocked;
            c.action = ChoreAction::InstallFirst;
            c.said = copy_text("beChore.hooks.saidBlocked", &[]);
            c.go = Some(UndoAt::page("ext"));
        } else if h.installed {
            c.state = ChoreState::Done;
            c.said = copy_text("beChore.hooks.said", &[]);
        } else {
            c.said = copy_text("beChore.hooks.said", &[]);
            let now = h.text.as_deref().unwrap_or("");
            let merged = h
                .items
                .iter()
                .try_fold(now.to_string(), |text, (path, item)| {
                    push_at(&text, path, item)
                })
                .filter(|_| !h.items.is_empty());
            if let Some(text) = merged {
                // diff 按现在的文件算（一次加齐的那几行），整份是加齐之后的。
                let p = patch::plan_of(now, text);
                fill_plan(&mut c, &h.path, &p);
                same_file.push((out.len(), p));
            }
        }
        out.push(c);
        // 信任那一件：cc-bus 没装就不出（钩子那一件先决）；对上 ⇒ 已做；没对上 ⇒ 照那一家并好的整份出改法。
        if let Some(t) = h.trust.as_ref().filter(|_| h.ccbus) {
            let mut c = Chore::new(
                format!("cc-bus-trust:{}", h.kind),
                ChoreKind::Optional,
                ChoreAction::CopySnippet,
            );
            c.name = copy_text("beChore.hookTrust.name", &[]);
            c.loc = copy_text("beChore.hookTrust.loc", &[("path", &t.path)]);
            c.why = copy_text("beChore.hookTrust.why", &[]);
            c.said = copy_text("beChore.hookTrust.said", &[]);
            c.file = Some(t.path.clone());
            if t.trusted {
                c.state = ChoreState::Done;
            } else if let Some(whole) = &t.whole {
                let p = patch::plan_of(t.text.as_deref().unwrap_or(""), whole.clone());
                fill_plan(&mut c, &t.path, &p);
            }
            out.push(c);
        }
    }
    for m in &f.mcp_login {
        let mut c = Chore::new(
            format!("mcp-login:{}:{}", m.kind, m.name),
            ChoreKind::Optional,
            ChoreAction::CopyCommand,
        );
        c.name = copy_text("beChore.mcpLogin.name", &[("name", &m.name)]);
        c.loc = m.who.join(&copy_text("plan.page.listSep", &[]));
        c.said = copy_text("beChore.mcpLogin.said", &[]);
        c.why = copy_text("beChore.mcpLogin.why", &[]);
        c.steps = vec![copy_text("beChore.mcpLogin.run", &[("name", &m.name)])];
        c.copy = Some(m.command.clone());
        out.push(c);
    }
    // 账号 0 缺的信任：一家一件，改法照那一家的改法在账号 0 原文上标好算出 diff；整份不下发（那一份大、又常被那一家自己改写）。
    for z in &f.zero_trust {
        let mut c = Chore::new(
            format!("zero-trust:{}", z.kind),
            ChoreKind::Optional,
            ChoreAction::CopySnippet,
        );
        let n = z.missing.len().to_string();
        c.name = copy_text(
            "beChore.zeroTrust.name",
            &[("family", &z.family), ("n", &n)],
        );
        c.loc = copy_text("beChore.hookTrust.loc", &[("path", &z.path)]);
        c.said = copy_text("beChore.zeroTrust.said", &[]);
        c.why = copy_text("beChore.zeroTrust.why", &[]);
        c.file = Some(z.path.clone());
        let p = patch::plan_of(z.text.as_deref().unwrap_or(""), z.whole.clone());
        fill_steps(&mut c, &z.path, &p);
        out.push(c);
    }
    // 号目录在账号库外：cc-monitor 不写用户自己的配置，一个号一件，让人在清单里改回库里的目录。
    for o in &f.outside_library {
        let mut c = Chore::new(
            format!("outside-library:{}", o.name),
            ChoreKind::Optional,
            ChoreAction::Locate,
        );
        c.name = copy_text("beChore.outsideLibrary.name", &[("name", &o.name)]);
        c.loc = copy_text(
            "beChore.outsideLibrary.loc",
            &[("manifest", &o.manifest), ("name", &o.name)],
        );
        c.said = copy_text("beChore.outsideLibrary.said", &[]);
        // 旧的就地号（号目录就是那一家的默认共享库）单列那一句：不自动迁。
        c.why = if o.in_place {
            copy_text(
                "beChore.outsideLibrary.inPlace",
                &[("path", &o.dir), ("accts", &o.accts)],
            )
        } else {
            copy_text(
                "beChore.outsideLibrary.why",
                &[("path", &o.dir), ("accts", &o.accts)],
            )
        };
        c.steps = vec![
            copy_text("beChore.step.open", &[("path", &o.manifest)]),
            copy_text(
                "beChore.outsideLibrary.step",
                &[("name", &o.name), ("accts", &o.accts)],
            ),
        ];
        c.copy = Some(o.manifest.clone());
        c.file = Some(o.manifest.clone());
        out.push(c);
    }
    // 同一份文件里有两件都没做 ⇒ 各自的「整份」都给含两件的那一份（按现在的内容先合一件、再合另一件）。
    //   能落在同一份文件里的只有「实时显示」某一家 ＋ 同一份里那一家的收信钩子（实时显示那几件排在前）。
    let pairs: Vec<(usize, usize)> = same_file
        .iter()
        .enumerate()
        .filter_map(|(i, (a, _))| {
            same_file[i + 1..]
                .iter()
                .find(|(b, _)| out[*b].file == out[*a].file)
                .map(|(b, _)| (*a, *b))
        })
        .collect();
    for (a, b) in pairs {
        let Some(both) = out[a].file.as_deref().and_then(|file| merge_both(f, file)) else {
            continue;
        };
        let covers = vec![out[a].id.clone(), out[b].id.clone()];
        for k in [a, b] {
            out[k].whole = Some(both.clone());
            out[k].whole_covers = covers.clone();
        }
    }
    for c in out.iter_mut() {
        if c.state == ChoreState::Todo
            && c.kind == ChoreKind::Optional
            && f.declined.contains(&c.id)
        {
            c.state = ChoreState::Declined;
        }
        (c.tag, c.tone) = face(c.kind, c.state);
    }
    // 急的在前（[`ChoreKind`] 的声明次序）；同类里照收的次序（稳定排序）。
    out.sort_by_key(|c| c.kind);
    out
}

/// 往 `text` 里 `path` 那条路径上的数组末尾加一项 ⇒ 加好的整份；读不懂 ⇒ `None`。
fn push_at(text: &str, path: &[String], item: &Value) -> Option<String> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    patch::push_item(text, &path, item).map(|p| p.whole)
}

/// 实时显示与收信落在同一份文件 `file`：先合那一份的实时显示、再在合好的那份上加那一家的收信钩子。
fn merge_both(f: &Facts, file: &str) -> Option<String> {
    let r = f.relay.iter().find(|r| r.path == file)?;
    let h = f.hooks.iter().find(|h| h.path == file)?;
    let mut text = r.plan(r.url.as_ref()?)?.whole;
    for (path, item) in &h.items {
        text = push_at(&text, path, item)?;
    }
    Some(text)
}

/// 一份改法填进那一件：[`fill_steps`] 那几样 ＋ 整份。
fn fill_plan(c: &mut Chore, path: &str, p: &Plan) {
    fill_steps(c, path, p);
    c.whole = Some(p.whole.clone());
    c.whole_covers = vec![c.id.clone()];
}

/// 一份改法填进那一件：怎么做的几步 · diff · 要复制的那几行（整份不填）。
fn fill_steps(c: &mut Chore, path: &str, p: &Plan) {
    let added: Vec<&str> = p
        .diff
        .iter()
        .filter(|r| r.kind == LineDiffKind::Add)
        .map(|r| r.text.as_str())
        .collect();
    let n = added.len().to_string();
    let line = p.at_line.to_string();
    let first_del = p
        .diff
        .iter()
        .find(|r| r.kind == LineDiffKind::Del)
        .and_then(|r| r.old_no);
    c.steps = vec![
        copy_text("beChore.step.open", &[("path", path)]),
        match first_del {
            Some(d) => copy_text(
                "beChore.step.replace",
                &[("line", &d.to_string()), ("n", &n)],
            ),
            _ if p.at_line == 0 => copy_text("beChore.step.insertTop", &[("n", &n)]),
            _ => copy_text("beChore.step.insert", &[("line", &line), ("n", &n)]),
        },
        copy_text("beChore.step.save", &[]),
    ];
    // 从用户文件原样摘出的行（上下文 · 换掉的那几行）里，我们那一形地址的钥匙段显示成 `…`（贴过的老地址带的可能是全权那一把）。
    let rows = p.diff.iter().map(|r| {
        let text = match r.kind {
            LineDiffKind::Add => line_diff::cell(&r.text),
            _ => line_diff::cell(&hide_key(&r.text)),
        };
        LineDiffRow { text, ..r.clone() }
    });
    c.diff = Some(diff_of(rows.collect(), p.notice.clone()));
    c.copy = Some(added.join("\n"));
}

/// 一行里每一条插好钥匙的我们那一形地址（`relay_route_core::split_keyed_base_url` 认得的），钥匙段换成 `…`；其余逐字不变。
/// 读者：上面从用户文件原样摘出的行（贴过的老地址里那把钥匙不出后端）。
fn hide_key(line: &str) -> String {
    const HEAD: &str = "http://127.0.0.1:";
    let url_byte =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b':' | b'/' | b'-' | b'_' | b'~');
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(HEAD) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let len = HEAD.len()
            + from
                .bytes()
                .skip(HEAD.len())
                .position(|b| !url_byte(b))
                .unwrap_or(from.len() - HEAD.len());
        let (url, after) = from.split_at(len);
        match relay_route_core::split_keyed_base_url(url) {
            Some((head, tail)) => {
                out.push_str(head);
                out.push('…');
                out.push_str(tail);
            }
            None => out.push_str(url),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "../../../../tests/backend/footprint/chores_tests.rs"]
mod tests;
