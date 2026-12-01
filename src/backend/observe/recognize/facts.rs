//! **会话事实**：分叉血缘 · 改动文件集 · 最新 usage（连同上下文上限）· 项目目录。
//! 子 agent 的列表与状态不在这里：它们是运行表（`observe::runs`，经 `session_runs` 帧），判定只有那一处。
//!
//! # 为什么在后端算
//!
//! 这几样要按对话序、读全量算：活 tab 在 `onLine` 旁路上攒的话，
//! **到达序不是对话序**（重放是尾块先到）、**不完整**（重放缓冲每个会话只留尾部 `REPLAY_TAIL_KEEP` 条 ⇒
//! F5 之后长会话的分叉血缘看不见、agent / 改动文件只剩尾巴那一截）、每个 tab 各攒一份（那三个病）。
//! 所以由本文件读一遍文件算出来，经帧命令 `history-facts`（宿主 `read_face.rs`）出成品，
//! 界面经通道直接问、按形状收（`src/frontend/ui/features/sessions/session-reads.ts`），**本机与远端同一条路**。
//!
//! # 续算住哪
//!
//! 事实要跟着会话长，而大会话每批整份重扫是撞墙的：调用方只交路径，累加器由后端按路径留着（`observe::record_scan`：
//! 扫描图在 ⇒ 图接着扫追加的那一截；图被挤掉 ⇒ 它留下的事实尾巴接着读）。判定与累加都只在这里（[`note_record`] · [`note_line`]）。
//!
//! # 口径（逐格，三样各一个住址）
//!
//! | 格 | 口径 |
//! |---|---|
//! | `forkedFrom` | 一拍的 `forked_from`（那一家答；Claude 与历史会话行同一个函数）；首条命中即锁定 |
//! | `touchedFiles` | 代理那侧的工具调用里写类工具的路径（一拍的 `Call.edits`，写类工具表是那一家的），去重、**近因序**（再碰一次移到末尾），至多 [`TOUCHED_FILES_KEEP`] 条 |
//! | `usage` | 代理那侧一拍的用量里新输入 · 读缓存 · 写缓存之和 > 0 ⇒ `{promptTokens, model}`，文件序最后一条胜；`peakPromptTokens` 取全会话最大；上限见 [`context_limit`] |
//! | `projectDir` | 适配层 `RecordFace.project_dir`（只读记录开头）；读到即锁定，不在本文件的逐行扫描里 |
//! | `writers` | 这台 pidfile 里此刻持着这条会话的活进程（活会话表 `history::live_table::LiveTable::writers`）；每次现查，不在逐行扫描里 |
//! | `pending` | 代理那侧的工具调用，等到用户那侧同 id 的工具结果才摘；人又发了一句（用户那侧没有工具结果）⇒ 全摘。文件序，至多 [`PENDING_KEEP`] 条 |
//! | `lastSay` | 文件序最后一段代理那侧正文的头一个非空行，至多 [`SAY_CHARS`] 字 |
//! | `pending[].state` / `.why` | 每次现判（[`settle_pending`]）：那台说在等的正是这一步 ⇒ `awaiting` · 有活进程持着这条会话 ⇒ `running` · 否则 `unclear`（不当它在跑），`why` 说为什么判不了（[`UnclearWhy`]） |
//! | `retries` | 一串相邻的上游重试（一拍的 `Retry`）按首条的 id 记一件，结局看它后面第一条代理那侧 / 人发的（不是注入、不带工具结果）用户那侧（[`RetryOutcome`]）；别的系统记录不算下文。原因与次数取一串里最后一条说了的，首末两条的时刻记下（[`RetrySeen`]，累加在 `retryLog`）；出口那一下照结局写整句（[`settle_retries`]）。文件序，至多 [`RETRY_KEEP`] 件 |
//! | `needs`（不上线） | 那台 pidfile 说在等（[`PidWait`]）⇒ 配上 `pending` 判种类（[`needs_of`]）；每次现查，不累加；状态一句照它配、经会话脸出 |
//! | `bg_tasks`（不上线） | 后台命令（适配层翻好的 [`crate::agents::BgMark`]）：起了一条 ⇒ 记下（工具调用 id · 命令原样 · 那条记录的 `timestamp`）；拿到任务号 ⇒ 补上；收场通知 / 当场回的结果出错 ⇒ 摘。文件序，至多 [`BG_KEEP`] 条 |
//! | `background` | 那台 pidfile 说「一轮停了、后台命令还在跑」⇒ 状态一句（[`background_of`]）；每次现查，不累加 |
//! | `mcp` | 适配层 `agents::mcp_said_of` 说的三张表（要登录 · 断开 · 还在连），每张以文件序最后一次写它的那一条为准；按名字排 |
//! | `quietUnread` | 认不出、又不成卡的行（适配层 `agents::quiet_unread_of` 判：没见过的顶层类型 ＋ 没有链上身份 ⇒ 那一家的簿记行）：几行 · 哪几种（首见序，至多 [`QUIET_KINDS_KEEP`] 种，再多只加数）· 写好的一句；一行都没有 ⇒ `null` |
//! | `notices` | 收场通知一组一组记（[`note_notice`]，吃那一行翻成的通用记录）：两条中间只隔着画成旁注细条 · 不画的记录 ⇒ 同一组，按首条的记录 id 记；主线外的剔掉。出口那一下照 `handed_back` 定哪几条不露、写组头（[`settle_notices`]）。文件序，至多 [`NOTICE_KEEP`] 组 |
//! | `handed_back`（不上线） | 交回了的子运行：用户那侧「谁说的」是 agent 交回（一拍的 `Said` 是 `AgentMessage { handback: true }`）⇒ 它的 `from`；去重、文件序，至多 [`HANDED_BACK_KEEP`] 条。同一个子运行的收场通知（`taskNotification.taskId` ＝ 这个 id）以交回为准，界面不再另画 |
//!
//! # 快路
//!
//! 一行要不要解析，先按字节看它有没有可能改动事实（[`could_matter`]）：格式那一半问那一家（`BeatFace.hint`，比如分叉已锁就不找分叉那一格、
//! 工具结果那一大类连解析都不做），挂着的调用 / 后台命令的 id 在不在行里这一半在这里看。**只省时间、不改结果**：
//! 由判据逐行对拍「过滤 / 不过滤」两向相等。

use crate::agents::beat::{contains, one_line, Act, Beat, Side, StopWhy, Watch};
use crate::common::cells::Words;
use crate::wire::needs::NeedAt;
use cmd_wire::sessions::asks::needs::NeedsBase;
pub use cmd_wire::sessions::asks::needs::{Needs, NeedsKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 没结果的工具调用至多留几条（并发调用一批也就几条；超 ⇒ 丢最早的）。
pub(crate) const PENDING_KEEP: usize = 16;

/// 重试至多留多少串（超 ⇒ 丢最早的）。
pub(crate) const RETRY_KEEP: usize = 200;

/// 还没收场的后台命令至多留几条（超 ⇒ 丢最早的）。
pub(crate) const BG_KEEP: usize = 16;

/// 收场通知至多记多少组（超 ⇒ 丢最早的；丢掉的那几条界面照单条画）。
pub(crate) const NOTICE_KEEP: usize = 200;

/// 交回了的子运行至多留多少个（超 ⇒ 丢最早的）。回包有上限，一个 id 几十字节。
pub(crate) const HANDED_BACK_KEEP: usize = 500;

/// `quietUnread` 至多记多少种类型（再多的只加行数）。
pub(crate) const QUIET_KINDS_KEEP: usize = 16;
/// 改动文件集至多留多少条（超 ⇒ 丢最久没碰的）。回包有上限：
/// 1000 条 × 路径长（百来字节）≈ 140 KB；实际会话里多不过几十条。
pub const TOUCHED_FILES_KEEP: usize = 1000;

/// 一份会话的事实（**帧面成品的形状，键名一字不差**；跨语言金样 `tests/__fixtures__/session-reads.golden.json`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct SessionFacts {
    /// 源会话 sid；不是分叉来的 ⇒ 缺。后端自己用（起 `forkedLine` · 锁定首条），不出帧：两端只摆写好的那一行。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub forked_from: Option<String>,
    /// 写类工具碰过的文件（原样，可能相对 / Windows 路径），近因序：最近碰的在末尾。
    pub touched_files: Vec<String>,
    /// 监控板 peek 那一格「改过的文件 N」（跟着 `touched_files` 写好，界面照抄）；一个都没碰过 ⇒ `null`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub touched_text: Option<String>,
    /// 最后一条带有效 usage 的 assistant 记录；一条都没有 ⇒ `null`。
    pub usage: Option<UsageFact>,
    /// `usage.model` 写给人看的名字（那一家的模型那一处给：起会话面 `LaunchFace::model_text`）；没有 usage · 认不出是哪一家 · 这一家认不出这个值 ⇒ `null`
    /// （界面照抄，不自己拼）。每次现给，不累加。
    pub model_text: Option<Words>,
    /// 此刻是换模型清单里哪一项（原值，抽屉勾它）：终端没了时记下的那一项；否则那一家把 `usage.model` 认成清单里唯一对得上的那一项
    /// （起会话面 `LaunchFace::model_pick`）；认不出 · 对上不止一项 ⇒ `null`。每次现给，不进续算表。
    pub model_pick: Option<String>,
    /// 会话的项目目录（会话起在哪个目录）：适配层读记录开头给（`agents::project_dir_among`），读到即锁定；
    /// 开头里还没有 ⇒ `null`，下一次再读。与会话宣告那一帧的 `project_dir` 同一个函数。
    pub project_dir: Option<String>,
    /// `project_dir` 的显示形：那台按自己的家目录写好的 `~/…`（`platform::paths::home_short`，写法同 `AccountRow.configDirShown`），
    /// 两端显示目录照抄它、不自己缩；项目目录还没读到 ⇒ 不出现。每次现给，不累加。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cwd_shown: Option<Words>,
    /// 项目名：`project_dir` 的最后一段（`plain_path_core::last_segment`，与历史清单 · 搜索行同一个函数，`/` 与 `\` 都认），
    /// 与 `cwdShown` 同一处写；两端照摆、不自己切路径。项目目录还没读到 ⇒ 不出现。每次现给，不累加。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub project_name: Option<String>,
    /// 这份记录是哪一家的（线上的 kind，适配层按记录认：`agents::record_kind_of`）；认不出 ⇒ `null`（界面要分家的那几项灰着，不落哪一家）。
    pub agent: Option<crate::agents::AgentKind>,
    /// 此刻持着这条会话的活进程 pid（`accounts_query::session_holders`：照那一家声明的判活方式查），升序；不累加，每次现查。
    /// 不止一个 ⇒ 同一条会话有几个进程在同时写。判不了 ⇒ 空。
    pub writers: Vec<u32>,
    /// 不止一个进程在写时那一句（[`writers_line`]，跟着 `writers` 现给；界面照摆）；一个或没有 ⇒ 不出现。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub writers_line: Option<Words>,
    /// 分叉来的那一句（[`forked_line`]：「分叉自「父会话的名字」」，出口那一下照父会话那份记录起名；悬停卡照摆）；不是分叉来的 ⇒ 不出现。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub forked_line: Option<Words>,
    /// 这条会话在哪：「<目录> · <机器>」那一句（[`where_line`]，与终端页头同一句；机器照看的这一端对那台的称呼，信封 `called`；界面照摆）。
    /// 没交称呼 ⇒ 只目录；目录还没读到 ⇒ 只名字；两样都没有 ⇒ 不出现。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub where_line: Option<Words>,
    /// 还没有结果的工具调用（文件序，正在跑 / 在等批准的那几步）。
    pub pending: Vec<PendingCall>,
    /// 最后一段正文的头一行（悬停卡「它最后一句」）。
    pub last_say: Option<LastSay>,
    /// **需手动**：那台说在等、等的是什么（不累加，每次现查）。不在等 ⇒ `None`。
    /// 不上线：状态一句（[`line_of`]）照它配，经会话脸 `needs` 出；`sessions-needs` 那一份另起。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub needs: Option<Needs>,
    /// 交回了的子运行（子 agent 的 id，文件序、去重）：同一个子运行的收场通知以交回为准，只报一次（[`settle_notices`] 读）。
    /// 不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub handed_back: Vec<String>,
    /// 一串一串的 API 重试与结局（按首条的 `uuid`，文件序）；最后一串可能还没有下文（`retrying`）。出口那一下照 [`SessionFacts::retry_log`] 写（[`settle_retries`]）。
    pub retries: Vec<RetryRun>,
    /// 重试串的累加（[`note_retry`]）：不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub retry_log: Vec<RetrySeen>,
    /// 一组一组相邻的收场通知（按首条的记录 id，文件序）：哪几条并一组 · 哪几条交回过、不露 · 写好的组头。出口那一下算（[`settle_notices`]）。
    pub notices: Vec<NoticeRun>,
    /// 通知组的累加（[`note_notice`]）：不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub notice_log: NoticeLog,
    /// 此刻的许可档（最后一条许可档记录写的那一档，原样）；没有 ⇒ `null`。
    pub permission_mode: Option<String>,
    /// 同一档写给人看的那一句（那一家的权限档那一处给：起会话面 `PermissionFace::text_of`，切档回包的 `modeText` 同一处）；
    /// 没有档 · 认不出是哪一家 · 这一家认不出这一档 ⇒ `null`（界面照抄，不自己拼）。每次现给，不累加。
    pub permission_mode_text: Option<Words>,
    /// 全会话用量（按请求去重）；一条带用量的回复都没有 ⇒ `null`。
    pub tokens: Option<TokenUse>,
    /// 还没收场的后台命令（文件序）：累加的那一份账，写 `background` 那一句用。不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub bg_tasks: Vec<BgTask>,
    /// **后台任务运行中**：那台说一轮停了、后台命令还在跑 ⇒ 状态一句（不累加，每次现查）。不是这一态 ⇒ `null`。
    pub background: Option<Background>,
    /// **答题口没接上**：ccm 起这条会话时挂不上答题 hook（用户自己给的会话级设置读不出 / 形状不认）· 不是 ccm 起的、持着它的进程身上看不出挂过 ⇒ 写好的那一句
    /// （「这条会话只能在终端里答批准」；不累加，每次按持着它的进程现查）。接上了 / 判不了 ⇒ `None`。
    /// 不上线：那一句经会话脸 `needs.manualText` 出。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub answer_off: Option<Words>,
    /// **无人答时自动答**：会话注解里那一格设的几分钟（`control::sessions::asks` 判只管提问）；关 ⇒ `null`。不累加，每次现读。
    pub auto_answer: Option<u32>,
    /// 那一格可选的几档（档位与字一起，`control::sessions::asks::auto_choices` 写；此刻那一格不在几档里 ⇒ 多列一项）。菜单照列，勾在 `min == autoAnswer` 那一项。
    /// 不累加，每次现给。
    #[serde(default)]
    pub auto_answer_choices: Vec<cmd_wire::sessions::asks::needs::AutoChoice>,
    /// 上一条请求怎么收的场（[`cmd_wire::sessions::asks::needs::AskEnd`]：写好的那一句 · 留不留着；这条会话再挂上一条请求那一下就清掉）；没有 ⇒ `null`。不累加，每次现查。
    pub ask_end: Option<cmd_wire::sessions::asks::needs::AskEnd>,
    /// 这个会话里那一家说有毛病的 MCP 服务器（要登录 · 断开 · 还在连），按名字排；没列的不等于连上了。
    pub mcp: Vec<McpTrouble>,
    /// 由谁启动（会话血缘里它的主会话）；不是谁起的 ⇒ `null`。不累加，每次现查。
    #[serde(default)]
    pub started_by: Option<Kin>,
    /// 它起的子会话（按起的先后）；不累加，每次现查。
    #[serde(default)]
    pub children: Vec<Kin>,
    /// 由谁启动那一句（「由「X」启动」，[`set_kin`] 写）；不是谁起的 ⇒ `null`。
    #[serde(default)]
    pub started_by_text: Option<Words>,
    /// 子会话那一句（「子会话 N」，[`set_kin`] 写）；一个都没有 ⇒ `null`。
    #[serde(default)]
    pub children_text: Option<Words>,
    /// 认不出、又不成卡的行（那一家的簿记行：没见过的类型、没有链上身份）：照实说几行、哪几种，一行都没有 ⇒ `null`。
    /// 后端接着记账用，不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub quiet_unread: Option<QuietUnread>,
}

/// **状态一句的唯一一处**（填进脸上 `line` · `clock` · `peek`，[`crate::wire::SessionFaceExt::saying`]）：`activity` ＝ 造脸那一处判好的那一态
/// （不活 ⇒ `None` ⇒ 没有这一句）；`needs` ＝ 此刻在等的那一份（[`Needs`]：等的种类与何时起等）。字是定格的、不带时长（推出去的帧不因钟走而变）；时长只在会走的那一截里，由出口按此刻填。
/// 在等 ⇒ 等的种类（会走的：已等多久；悬停句：等的那一步）；在跑 ⇒ 调用的那一步（会走的：跑了多久；悬停句：那一步）；
/// 闲着 ⇒ 空闲（会走的：完成多久前；悬停句：最后一句）；后台 ⇒ 后台那一句（悬停句：最后一句）。拿不到时刻 ⇒ 不带会走的。
/// 在等 ⇒ 配上的那一份 `needs` 跟着这一句交出（脸上 `needs` 只从这里来，定格的：不带已等多久）；别的态不带。
pub fn line_of(
    activity: Option<crate::agents::SessionActivity>,
    f: &SessionFacts,
    needs: Option<&Needs>,
) -> Option<crate::wire::StateLine> {
    use crate::agents::SessionActivity as A;
    let a = activity?;
    let since = |ms: Option<i64>| ms.and_then(|m| u64::try_from(m).ok());
    let ticking = |from: Option<u64>, line: &dyn Fn(&str) -> String| {
        from.map(|from| Clock {
            text: Words(line(DUR_SLOT)),
            from,
        })
    };
    let last = || f.last_say.as_ref().map(|l| Words(l.text.clone()));
    let (text, clock, peek) = match a {
        A::NeedsYou => {
            let kind = needs.map_or_else(
                || copy_core::copy_text("beSession.needs.unknown", &[]),
                |n| n.text.0.clone(),
            );
            let line = |w: &str| {
                copy_core::copy_text(
                    "sessionFace.state.waiting",
                    &[("kind", &kind), ("waited", w)],
                )
            };
            let c = ticking(needs.and_then(|n| n.since_ms), &line);
            (
                Words(kind.clone()),
                c,
                needs.and_then(|n| n.what.clone()).map(Words),
            )
        }
        A::Working => match f.pending.first() {
            Some(p) => {
                let line = |d: &str| {
                    copy_core::copy_text(
                        "sessionFace.state.runningFor",
                        &[("tool", &p.name), ("dur", d)],
                    )
                };
                let still = copy_core::copy_text("sessionFace.state.running", &[("tool", &p.name)]);
                let c = ticking(since(p.at_ms), &line);
                (Words(still), c, p.what.clone().map(Words))
            }
            None => (
                Words(copy_core::copy_text("backend.status.connected", &[])),
                None,
                None,
            ),
        },
        A::Idle => {
            let line =
                |ago: &str| copy_core::copy_text("sessionFace.state.idleSeen", &[("ago", ago)]);
            let still = copy_core::copy_text("beSession.activity.idle", &[]);
            let c = ticking(f.last_say.as_ref().and_then(|l| since(l.at_ms)), &line);
            (Words(still), c, last())
        }
        A::BackgroundWork => {
            let word = || {
                Words(copy_core::copy_text(
                    "beSession.activity.backgroundWork",
                    &[],
                ))
            };
            match &f.background {
                // 会走的那一截在 ⇒ 定格的字不带时长（后台那一句本身写着时长）。
                Some(b) if b.clock.is_some() => (word(), b.clock.clone(), last()),
                Some(b) => (b.text.clone(), None, last()),
                None => (word(), None, last()),
            }
        }
    };
    // 待答请求那一样：在等人、配好的那一份交了 `ask`（界面答不答得了只在 `Asked::manual` 判过一次，这里只读结果）。
    // 在等人 ⇒ 配上的那一份跟这一句走（抄进脸上 `needs`）；别的态不带。
    let needs = needs.filter(|_| a == A::NeedsYou);
    // 定格：已等多久每读一次都不同（先答序也跟着它）⇒ 这一句里不带，先答序照「不知道等了多久」那一档；起点 `since_ms` 照留。
    let needs = needs.map(|n| {
        let mut n = n.clone();
        n.waited_ms = None;
        n.rank = needs_rank(n.kind, None);
        n
    });
    Some(crate::wire::StateLine {
        text,
        clock,
        peek,
        needs,
    })
}

/// 会话血缘里的另一条会话（会话头「由 … 启动」· 「子会话 N」那一列）：编号 · 叫它什么 · 此刻的整份脸 · 隐不隐藏（判定住 `history/session_hidden.rs`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct Kin {
    pub sid: String,
    pub title: String,
    /// 此刻这条会话的整份脸。
    pub face: crate::wire::SessionFace,
    /// 隐藏那一格；不隐藏 ⇒ `null`（格恒在）。
    pub hidden: Option<cmd_wire::sessions::session::Hidden>,
}

/// 认不出、又不成卡的那几行（会话事实 `quietUnread`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct QuietUnread {
    /// 「无法识别 N 行（类型：a · b）」。
    pub text: Words,
    /// 几行。
    pub count: u32,
    /// 哪几种（原文里的 `type`，首见序，至多 [`QUIET_KINDS_KEEP`] 种）。
    pub kinds: Vec<String>,
}

/// 一条还没收场的后台命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct BgTask {
    /// 起它的那次工具调用 id。
    pub call: String,
    /// 它当场拿到的任务号；还没回 ⇒ `null`。
    pub task: Option<String>,
    /// 那条命令原样（适配层给的）；没有 ⇒ `null`。
    pub cmd: Option<String>,
    /// 起它的那条记录的 `timestamp` 原样；没有 ⇒ `null`。
    pub at: Option<String>,
}

/// 后台任务运行中那一态的成品：写好的一句（发出那一刻的钟）· 会走的那一句（`{dur}` 由桌面那一个读口填）·
/// 命令那一格（监控板徽标用）· 几条 · 语气。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "FactsBackground",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")
    )
)]
pub struct Background {
    /// 「后台任务运行中 · make test-all · 12m」；命令拿不到 ⇒ 「后台任务运行中」。手机与 CLI 照抄、按节拍重问。
    pub text: Words,
    /// 同一句、时长那一截留 `{dur}`：`{text, from}`，桌面填 现在 − `from`（`duration-format.ts::fmtDur`，与 `copy_core::short_duration` 对同一份金样）。
    /// 命令或起始时刻拿不到 ⇒ `null`。
    pub clock: Option<Clock>,
    /// 命令那一格（「make test-all」·「python train.py 等 2 条」）；拿不到 ⇒ `null`。
    pub what: Option<Words>,
    /// 还在跑的后台命令几条（这一次进程起来之后起的；记录里一条都对不上 ⇒ 0）。
    pub count: u32,
    /// 语气（恒 `busy`）。
    pub tone: crate::common::cells::Tone,
}

/// 会走的一句（型住线上那一处：脸上 `clock` 与会话事实里的这几格是同一个）。
pub use cmd_wire::frame::Clock;

/// 时长那一截的占位（桌面那一个读口填）。
const DUR_SLOT: &str = "{dur}";

/// **后台任务运行中那一句的唯一一处**：`tasks` ＝ 记录里还没收场的后台命令；`born_ms` ＝ 那台持着这条会话、说这一态的进程何时起的
/// （后台命令活不过它的进程：更早起的那几条是上一个进程留下的、早被掐了，不算）；`now_ms` ＝ 这台此刻。
/// 命令取最早起的那条（主参数一行，同悬停卡 peek 的截法）；不止一条 ⇒ 「{cmd} 等 {n} 条」；时长 ＝ 它起了多久。
pub fn background_of(tasks: &[BgTask], born_ms: Option<u64>, now_ms: u64) -> Background {
    let at = |t: &BgTask| {
        t.at.as_deref()
            .and_then(crate::common::time::parse_iso8601_ms)
            .and_then(|ms| u64::try_from(ms).ok())
    };
    let mut open: Vec<(&BgTask, Option<u64>)> = tasks
        .iter()
        .map(|t| (t, at(t)))
        .filter(|(_, a)| match (a, born_ms) {
            (Some(a), Some(b)) => *a >= b,
            _ => true,
        })
        .collect();
    open.sort_by_key(|(_, a)| a.unwrap_or(u64::MAX));
    let count = u32::try_from(open.len()).unwrap_or(u32::MAX);
    let word = || {
        Words(copy_core::copy_text(
            "beSession.activity.backgroundWork",
            &[],
        ))
    };
    let first = open.first();
    let cmd = first.and_then(|(t, _)| t.cmd.as_deref()).and_then(one_line);
    let what = cmd.map(|c| {
        if count > 1 {
            copy_core::copy_text(
                "beSession.activity.backgroundMany",
                &[("cmd", &c), ("n", &count.to_string())],
            )
        } else {
            c
        }
    });
    let from = first.and_then(|(_, a)| *a);
    let (text, clock) = match (&what, from) {
        (Some(w), Some(from)) => {
            let line = |dur: &str| {
                Words(copy_core::copy_text(
                    "beSession.activity.backgroundFor",
                    &[("cmd", w), ("dur", dur)],
                ))
            };
            (
                line(&copy_core::short_duration(now_ms.saturating_sub(from))),
                Some(Clock {
                    text: line(DUR_SLOT),
                    from,
                }),
            )
        }
        _ => (word(), None),
    };
    Background {
        text,
        clock,
        what: what.map(Words),
        count,
        tone: crate::common::cells::Tone::Busy,
    }
}

/// 一笔后台命令的账记到 `f` 上（口径见头注那张表）。
fn note_background(f: &mut SessionFacts, kind: &str, v: &Value, at: Option<&String>) {
    use crate::agents::BgMark;
    for m in crate::agents::background_marks(kind, v) {
        match m {
            BgMark::Started { call, cmd } => {
                f.bg_tasks.retain(|t| t.call != call);
                f.bg_tasks.push(BgTask {
                    call,
                    task: None,
                    cmd,
                    at: at.cloned(),
                });
                if f.bg_tasks.len() > BG_KEEP {
                    f.bg_tasks.remove(0);
                }
            }
            BgMark::Named { call, task } => {
                if let Some(t) = f.bg_tasks.iter_mut().find(|t| t.call == call) {
                    t.task = Some(task);
                }
            }
            BgMark::Ended { call, task } => f.bg_tasks.retain(|t| {
                !(call.as_deref() == Some(t.call.as_str()) || (task.is_some() && task == t.task))
            }),
        }
    }
}

/// 会话里一个有毛病的 MCP 服务器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct McpTrouble {
    pub name: String,
    /// `needsLogin` · `failed` · `pending`（[`crate::agents::McpStatus`] 的这三种）。
    pub status: crate::agents::McpStatus,
    /// 断开时那一家写的原话（复制详情用，不当句子显示）；别的 ⇒ `null`。
    pub detail: Option<String>,
    /// 说它的那条记录的 `timestamp` 原样；没有 ⇒ `null`。
    pub at: Option<String>,
}

/// 全会话用量：同一次请求写出的几条回复只算一次（取最后一条的数）；写缓存分 5 分钟 / 1 小时两档（原文没分档 ⇒ 整份算 5 分钟档）。
/// `text` 是写好的成品串（随数一起更新）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct TokenUse {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub input: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub output: u64,
    /// 读缓存 · 写缓存两档 · 算进来的请求数：后端接着累加、写 `text` 用，不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub cache_read: u64,
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub cache_write5m: u64,
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub cache_write1h: u64,
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub requests: u64,
    /// 写好的串（输入 · 输出 · 读缓存 · 写缓存）。
    pub text: Words,
    /// 上一次请求（接着算时同一次请求的后一条要替掉它）：键 · 那一次的五个数。不上线，骨架落它（[`skel`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub last: Option<LastRequest>,
}

/// [`TokenUse::last`]。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastRequest {
    pub(crate) id: String,
    pub(crate) tokens: [u64; 5],
}

/// 一串相邻的 API 重试。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct RetryRun {
    /// 这一串首条重试记录的 `uuid`（界面那条细条就挂在它上面）。
    pub id: String,
    pub outcome: RetryOutcome,
    /// 照结局写好的那一整句（出口那一下照看的那一台的时区写，[`settle_retries`]；界面照摆）：
    /// 还在重试 ⇒ 细条那一行（「{原因} · 重试 a/b · {首条钟面} 起」）· 接上了 / 中断了 ⇒ 变淡那一行（「… 重试 ×a 后恢复 / 中断 · {末条钟面}」）·
    /// 没接上 ⇒ 细条收起、紧跟着的报错卡那一行下一步（「重试 a/b 后停止 · …」，没次数 ⇒ 只那半句）。
    #[cfg_attr(any(test, feature = "ts"), ts(as = "String"))]
    pub text: Words,
}

/// 累加着的一串重试（[`SessionFacts::retry_log`]）：首条 id · 结局 · 原因与次数（取最后一条说了的）· 首末两条的时刻（毫秒）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetrySeen {
    pub(crate) id: String,
    pub(crate) outcome: RetryOutcome,
    pub(crate) reason: cmd_wire::sessions::record::ApiReason,
    pub(crate) attempt: Option<u32>,
    pub(crate) max: Option<u32>,
    pub(crate) since_ms: Option<i64>,
    pub(crate) last_ms: Option<i64>,
}

/// 一组相邻的收场通知（[`SessionFacts::notices`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct NoticeRun {
    /// 这一组首条那条记录的 id（界面那一张就挂在它上面）。
    pub id: String,
    /// 这一组的几条（记录 id，文件序，含首条）。
    pub members: Vec<String>,
    /// 其中不露的那几条：同一个子运行已经交回了（以交回为准）。
    pub hidden: Vec<String>,
    /// 露着不止一条 ⇒ 写好的组头（几条 · 时段 · 失败几条）；只露一条 · 一条都不露 ⇒ `null`（露着的那一条照它自己那一行）。
    pub head: Option<Words>,
    /// 露着的那几条里有失败的。
    pub failed: bool,
}

/// 通知组的累加（[`SessionFacts::notice_log`]）：一组一组记下的那几条 · 上一条记录之后组还接不接得上。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeLog {
    pub(crate) runs: Vec<Vec<NoticeSeen>>,
    /// 最后一条画出来的记录是收场通知（之后只来了画成旁注细条 · 不画的）⇒ 下一条通知并进最后一组。
    pub(crate) open: bool,
}

/// 记下的一条收场通知：记录 id · 哪件活 · 怎么收场 · 时刻（毫秒）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoticeSeen {
    pub(crate) id: String,
    pub(crate) task: Option<String>,
    pub(crate) end: Option<cmd_wire::sessions::record::TaskEnd>,
    pub(crate) at_ms: Option<i64>,
}

/// 一串重试的结局：还没下文 · 后面来了正常回复（接上了）· 来了报错那条（重试耗尽 / 不可重试）· 人发了一句或打断。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum RetryOutcome {
    Retrying,
    Recovered,
    Failed,
    Interrupted,
}

/// 一个还没有结果的工具调用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct PendingCall {
    /// 工具调用 id（等它的 `tool_result` 来摘）。
    pub id: String,
    /// 工具名原样。
    pub name: String,
    /// 主参数一行（那一家的「工具 → 主参数」表；提问取第一问）；没登记 / 入参里没有 ⇒ `null`。
    pub what: Option<String>,
    /// 那条记录的 `timestamp` 原样（从何时起在跑）；没有 ⇒ `null`。
    pub at: Option<String>,
    /// `at` 的毫秒（自 1970）：出口算「已经跑了多久」只用这一格（交那一个读口走字），不自己解析 `at`；解不出 ⇒ `null`。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub at_ms: Option<i64>,
    /// 这一步此刻的样子（[`settle_pending`] 每次现判，不累加）。
    pub state: StepWait,
    /// `state` 是 `unclear` 时为什么判不了；别的 ⇒ `null`。
    pub why: Option<UnclearWhy>,
    /// 过程那一行右侧那一句（状态不明 ⇒「状态不明」；在跑 · 在等你 ⇒ `null`，在等你那一格出口写已等多久）。
    pub text: Option<Words>,
    /// 状态不明时那一行悬停说的为什么（照 `why` 写好）；别的 ⇒ `null`。
    pub why_text: Option<Words>,
}

/// 一步状态不明的原因：没有活进程持着这条会话 · 判不了活（这一家没声明怎么判，或这台认不出写者）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum UnclearWhy {
    NoWriter,
    Untracked,
}

/// 一步还没有结果时的样子：在跑（有活进程持着这条会话）· 在等你（那台说在等的正是这一步）· 说不清（没有活进程持着它，
/// 或判不了活）。有了结果之后是完成 / 失败（那条结果的成品 `toolResults` 说），不在这里。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum StepWait {
    Running,
    Awaiting,
    #[default]
    Unclear,
}

/// **一步还没结果时的样子的唯一判定**：那台说在等的正是它 ⇒ 在等你；否则有活进程持着这条会话 ⇒ 在跑；否则状态不明
/// （`tracked` ＝ 判得了活（`session_holders` 回了 `Some`）；判不了 ⇒ 原因 `untracked`，判得了 ⇒ `noWriter`）。要在 `writers` 与 `needs` 现查之后调。
pub fn settle_pending(f: &mut SessionFacts, tracked: bool) {
    let waiting_on = f.needs.as_ref().and_then(|n| n.call.clone());
    let live = !f.writers.is_empty();
    for p in &mut f.pending {
        (p.state, p.why) = if waiting_on.as_deref() == Some(p.id.as_str()) {
            (StepWait::Awaiting, None)
        } else if live {
            (StepWait::Running, None)
        } else if tracked {
            (StepWait::Unclear, Some(UnclearWhy::NoWriter))
        } else {
            (StepWait::Unclear, Some(UnclearWhy::Untracked))
        };
        p.text = (p.state == StepWait::Unclear)
            .then(|| Words(copy_core::copy_text("runs.state.unknown", &[])));
        p.why_text = p.why.map(|w| {
            Words(match w {
                UnclearWhy::NoWriter => copy_core::copy_text("stream.step.unclearNoWriter", &[]),
                UnclearWhy::Untracked => copy_core::copy_text("stream.step.unclearUntracked", &[]),
            })
        });
    }
}

/// 最后一段正文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct LastSay {
    pub text: String,
    /// 那条记录的 `timestamp` 原样；没有 ⇒ `null`。
    pub at: Option<String>,
    /// `at` 的毫秒（同 [`PendingCall::at_ms`]：「完成多久前」交那一个读口走字）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub at_ms: Option<i64>,
}

/// 那台 pidfile 说「在等」（活会话表那一格，`history::live_table::LiveTable::wait_of`）。
pub use crate::history::live_table::PidWait;

/// **「需手动」的唯一判定**：那台说在等什么框 ＋ 记录里最早一个还没结果的调用。
/// - 批准框（或没说是哪种框）：那个调用是提问工具 ⇒ 回答（问题原文）；是计划工具 ⇒ 批准计划；
///   批准框里别的工具 ⇒ 批准（那一步的主参数）；没说是哪种框且不是那两种工具 ⇒ 判不出，不猜；
/// - 要填 / 要答 ⇒ 回答；联网 ⇒ 放行（那一步多半就是要联网的那条命令）；
/// - 协作请求 · 会话目标 · 别的对话框 ⇒ 各一种，不挂记录里的哪一步（那一步不在这份记录里 / 不是一步工具调用）。
///   这几种是顶上那个框：底下就算有提问 / 计划，也是先答它。
pub fn needs_of(
    agent: Option<&str>,
    pending: &[PendingCall],
    wait: Option<&PidWait>,
) -> Option<Needs> {
    use crate::agents::beat::CallAsk;
    use crate::agents::WaitOn as W;
    let wait = wait?;
    let first = pending.first();
    // 认不出是哪一家的（`None`）⇒ 不问哪个工具是提问 / 计划。
    let ask_is = |want: CallAsk| {
        move |p: &&PendingCall| agent.is_some_and(|a| crate::agents::call_ask(a, &p.name) == want)
    };
    let asks = pending.iter().find(ask_is(CallAsk::Answer));
    let plan = pending.iter().find(ask_is(CallAsk::Plan));
    let (kind, call) = match wait.waiting_for {
        Some(W::Permission) | None if asks.is_some() => (NeedsKind::Answer, asks),
        Some(W::Permission) | None if plan.is_some() => (NeedsKind::Plan, plan),
        Some(W::Permission) => (NeedsKind::Approve, first),
        None => (NeedsKind::Unknown, None),
        Some(W::Input) => (NeedsKind::Answer, asks.or(first)),
        Some(W::Network) => (NeedsKind::Network, first),
        Some(W::Worker) => (NeedsKind::Worker, None),
        Some(W::Goal) => (NeedsKind::Goal, None),
        Some(W::Dialog) => (NeedsKind::Choose, None),
    };
    let waited_ms = wait.since_ms.map(|t| wait.read_at_ms.saturating_sub(t));
    // 配不配挂着的请求在顶层壳（`faces::sessions::record::read_face` 查常驻进程那一份登记表，经 [`dress_ask_with`] 配）；
    // 还没配之前就是「只能在终端里答」那一句（此刻没有挂着的请求可答）。
    let needs = Needs::new(
        NeedsBase {
            kind,
            tool: call.map(|c| c.name.clone()),
            call: call.map(|c| c.id.clone()),
            what: call.and_then(|c| c.what.clone()),
            text: needs_words(kind),
            head: needs_head(kind, call.map(|c| c.name.as_str())),
            head_code: match kind {
                NeedsKind::Approve | NeedsKind::Answer | NeedsKind::Network => {
                    call.and_then(|c| c.what.clone())
                }
                _ => None,
            },
            rank: needs_rank(kind, waited_ms),
            waited_ms,
            since_ms: wait.since_ms,
        },
        manual_terminal(),
    );
    Some(needs)
}

/// 会话的 `needs` 配上挂着的待答请求 `ask`（最早挂上的那一条；登记表住常驻进程，`control::sessions::asks`，由顶层壳查好交进来）：
/// 有、界面答得了 ⇒ `needs.ask` 是它；有、界面答不了（[`crate::agents::asks::Asked::manual`]，挡着终端、那一家又认不得终端里那个框的那一种）⇒ `ask: null`、`manualText` 是那一句（「在终端里答」）；
/// pidfile 没说在等就照它补出一份（从挂上那一刻起等）。pidfile 说在等却没有 ⇒ `ask: null`、`manualText` 写好「只能在终端里答」。
/// 挂着请求 ⇒ 种类与抬头照那条请求（[`asked_needs`]），pidfile 也在等时不例外：那时只有起点与已等多久照 pidfile（脸上那一句同一个起点），
/// 记录里那一步同一个工具才挂。
pub fn dress_ask_with(
    needs: Option<Needs>,
    ask: Option<crate::agents::asks::Asked>,
    now_ms: u64,
) -> Option<Needs> {
    match (needs, ask) {
        (Some(n), Some(a)) => {
            let call = n
                .call
                .clone()
                .filter(|_| n.tool.as_deref() == Some(a.ask.tool.as_str()));
            Some(asked_needs(a, call, n.waited_ms, n.since_ms))
        }
        (Some(mut n), None) => {
            n.manual(manual_terminal());
            Some(n)
        }
        (None, Some(asked)) => {
            let since_ms = asked.since_ms;
            let waited = now_ms.saturating_sub(since_ms);
            Some(asked_needs(asked, None, Some(waited), Some(since_ms)))
        }
        (None, None) => None,
    }
}

/// **挂着请求时那一份需手动**（唯一一处）：种类 · 工具 · 主参数 · 字 · 抬头照那条请求，再经写口配上它（[`put_ask`]）。
/// `call` ＝ 记录里那一步；起点与已等多久由调用方给。
fn asked_needs(
    asked: crate::agents::asks::Asked,
    call: Option<String>,
    waited_ms: Option<u64>,
    since_ms: Option<u64>,
) -> Needs {
    use crate::agents::AskKind;
    let a = &asked.ask;
    let kind = match a.kind {
        AskKind::Approve => NeedsKind::Approve,
        AskKind::Answer => NeedsKind::Answer,
        AskKind::Plan => NeedsKind::Plan,
    };
    // 先造成答不了那一态，下面 `put_ask` 经写口照挂着的那一条配。
    let mut needs = Needs::new(
        NeedsBase {
            kind,
            tool: Some(a.tool.clone()),
            call,
            what: a.what.clone(),
            text: needs_words(kind),
            head: needs_head(kind, Some(&a.tool)),
            head_code: match kind {
                NeedsKind::Approve | NeedsKind::Answer => a.what.clone(),
                _ => None,
            },
            rank: needs_rank(kind, waited_ms),
            waited_ms,
            since_ms,
        },
        manual_terminal(),
    );
    put_ask(&mut needs, asked);
    needs
}

/// 「只能在终端里答」那一句：还没配上挂着的请求、或没有挂着的可答。
fn manual_terminal() -> Words {
    Words(copy_core::copy_text("beAsk.manual.terminal", &[]))
}

/// 挂着的那一条配进 `needs`：界面答得了 ⇒ `ask` 与两格抬头；答不了 ⇒ 只交那一句（`manualText`），`ask` 不交。
fn put_ask(n: &mut Needs, a: crate::agents::asks::Asked) {
    if let Some(why) = a.manual() {
        n.manual(why);
        return;
    }
    let head = ask_head(&n.head, &a.ask);
    let page = ask_page(&n.head, &a.ask);
    n.answer_with(a.ask, head, page);
}

/// 一屏一题那一端的抬头（[`Needs::ask_page`] 的唯一一处）：提问那一种 ⇒ 共几题写好、第几题留空；别的 ⇒ 缺。
fn ask_page(head: &Words, a: &crate::agents::asks::Ask) -> Option<Words> {
    (!a.questions.is_empty()).then(|| {
        Words(copy_core::copy_text(
            "mobAsk.head.page",
            &[
                ("head", &head.0),
                ("i", "{i}"),
                ("n", &a.questions.len().to_string()),
            ],
        ))
    })
}

/// 答题块抬头那一句（[`Needs::ask_head`] 的唯一一处）：钉条第一行，提问那一种再带题数。
fn ask_head(head: &Words, a: &crate::agents::asks::Ask) -> Words {
    if a.questions.is_empty() {
        return head.clone();
    }
    Words(copy_core::copy_text(
        "askBlock.head.questions",
        &[("head", &head.0), ("n", &a.questions.len().to_string())],
    ))
}

/// 一种「需手动」写好的字（唯一一处：会话事实的 `needs.text` · 轮换在用名单都由它写）。
pub(crate) fn needs_words(kind: NeedsKind) -> Words {
    Words(match kind {
        NeedsKind::Approve => copy_core::copy_text("beSession.needs.approve", &[]),
        NeedsKind::Answer => copy_core::copy_text("beSession.needs.answer", &[]),
        NeedsKind::Plan => copy_core::copy_text("beSession.needs.approve", &[]),
        NeedsKind::Network => copy_core::copy_text("beSession.needs.network", &[]),
        NeedsKind::Worker => copy_core::copy_text("beSession.needs.approve", &[]),
        NeedsKind::Goal => copy_core::copy_text("beSession.needs.goal", &[]),
        NeedsKind::Choose => copy_core::copy_text("beSession.needs.choose", &[]),
        NeedsKind::Unknown => copy_core::copy_text("beSession.needs.unknown", &[]),
    })
}

/// 钉条第一行（[`Needs::head`] 的唯一一处）：种类 ＋ 工具名。批准判不出工具名 ⇒ 短的那一格（[`needs_words`]）。
pub fn needs_head(kind: NeedsKind, tool: Option<&str>) -> Words {
    Words(match kind {
        NeedsKind::Approve => match tool {
            Some(t) => copy_core::copy_text("needs.bar.approve", &[("tool", t)]),
            None => return needs_words(kind),
        },
        NeedsKind::Answer => copy_core::copy_text("beSession.needs.answer", &[]),
        NeedsKind::Plan => copy_core::copy_text("needs.bar.plan", &[]),
        NeedsKind::Network => copy_core::copy_text("needs.bar.network", &[]),
        NeedsKind::Worker => copy_core::copy_text("needs.bar.worker", &[]),
        NeedsKind::Goal => copy_core::copy_text("needs.bar.goal", &[]),
        NeedsKind::Choose => copy_core::copy_text("beSession.needs.choose", &[]),
        NeedsKind::Unknown => copy_core::copy_text("beSession.needs.unknown", &[]),
    })
}

/// 「需手动」危险度那一档（[`needs_rank`] 的高位）：种类已按顶上那个框判（顶上的先答），这里再按危险度 ——
/// 放行联网（沙箱里的命令要出网）· 批准一步（工具要动手）在前；协作请求 · 会话目标 · 计划次之；回答 · 选一项 · 判不出最后。
pub(crate) const NEEDS_BY_DANGER: [NeedsKind; 8] = [
    NeedsKind::Network,
    NeedsKind::Approve,
    NeedsKind::Worker,
    NeedsKind::Goal,
    NeedsKind::Plan,
    NeedsKind::Answer,
    NeedsKind::Choose,
    NeedsKind::Unknown,
];

/// 先答序里一档危险度占多宽（毫秒）：同一档里「已等多久」只在这一格里动，跨不到下一档（约 34 年）。
const NEEDS_TIER_SPAN: u64 = 1 << 40;

/// **几条「需手动」先答哪个**（[`Needs::rank`] 的唯一一处，小的先答；`sessions-needs` 与 `face_core::needs::merge_needs` 都只按它排）：危险度那一档（[`NEEDS_BY_DANGER`]）在高位；
/// 同一档里等得越久越小（已等多久在那台算）；不知道等了多久的排这一档最后。
pub fn needs_rank(kind: NeedsKind, waited_ms: Option<u64>) -> u64 {
    let tier = NEEDS_BY_DANGER
        .iter()
        .position(|k| *k == kind)
        .unwrap_or(NEEDS_BY_DANGER.len()) as u64;
    let last = NEEDS_TIER_SPAN - 1;
    tier * NEEDS_TIER_SPAN + waited_ms.map_or(last, |w| last - 1 - w.min(last - 1))
}

/// 计划里要人看的格排在哪一档：会话那几档之后（判不出种类的那一档也在它前面）。
const PLAN_RANK: u64 = (NEEDS_BY_DANGER.len() as u64 + 1) * NEEDS_TIER_SPAN;
/// 会话外的（需登录的号 · MCP）排在计划格之后那一档。
const MANUAL_RANK: u64 = (NEEDS_BY_DANGER.len() as u64 + 2) * NEEDS_TIER_SPAN;

/// **一台的需手动整份**（`sessions-needs` 的回包，唯一一处拼）：在等的会话（各带 `needs.rank`）· 计划里要人看的每一条
/// （`plan` ＝ [`NeedAt`] 那几条）· 会话外的（`manual`：读不出 ⇒ 那一句，那一截不列）。
/// 排好：照 `rank`，并列照交进来的先后；盖上答出这一刻（`sentAt`）。
pub fn needs_list(
    sessions: Vec<cmd_wire::sessions::asks::needs::NeedsRow>,
    plan: &[NeedAt],
    manual: Result<Vec<cmd_wire::sessions::asks::needs::ManualItem>, String>,
    ended: Vec<cmd_wire::sessions::asks::needs::AskEndRow>,
) -> cmd_wire::sessions::asks::needs::NeedsList {
    use cmd_wire::sessions::asks::needs::NeedsItem;
    let mut items: Vec<NeedsItem> = sessions
        .into_iter()
        .map(|r| NeedsItem::Session {
            rank: r.needs.rank,
            clock: needs_clock(&r.needs),
            session: r,
        })
        .collect();
    items.extend(plan.iter().map(|p| NeedsItem::Plan {
        rank: PLAN_RANK,
        workspace: p.workspace.clone(),
        slice: p.slice.clone(),
        cell: p.cell.clone(),
    }));
    let manual_unreadable = match manual {
        Ok(list) => {
            items.extend(list.into_iter().map(|m| NeedsItem::Manual {
                rank: MANUAL_RANK,
                manual: m,
            }));
            None
        }
        Err(why) => Some(Words(why)),
    };
    items.sort_by_key(face_core::needs::rank_of);
    cmd_wire::sessions::asks::needs::NeedsList {
        items,
        ended,
        manual_unreadable,
        // 答出这一份那一刻（会话那几项的已等由出口照它与 `sinceMs` 算）。
        sent_at: Some(crate::common::time::now_ms()),
    }
}

/// **需手动那一行会走的那一句的唯一一处**（[`cmd_wire::sessions::asks::needs::NeedsClock`]）：同会话状态一句在等那一态的写法，种类那一格分别是 `text` 与 `head`，
/// 已等多久留 `{dur}`；不知道等了多久 ⇒ `None`。
fn needs_clock(n: &Needs) -> Option<cmd_wire::sessions::asks::needs::NeedsClock> {
    n.since_ms?;
    let line = |kind: &Words| {
        Words(copy_core::copy_text(
            "sessionFace.state.waiting",
            &[("kind", &kind.0), ("waited", DUR_SLOT)],
        ))
    };
    Some(cmd_wire::sessions::asks::needs::NeedsClock {
        text: line(&n.text),
        head: line(&n.head),
    })
}

/// 最新 usage ＋ 这份会话的上下文上限 ＋ 写好的字（状态栏 · 监控板 · 手机读同一份；出口不算百分比、不排数）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct UsageFact {
    /// `input_tokens + cache_creation_input_tokens + cache_read_input_tokens`（后端写字用，不上线，骨架落它）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub(crate) prompt_tokens: u64,
    pub model: Option<String>,
    /// 全会话最大的一轮（见过超过标准上限的 ⇒ 上限不可能是标准那一档；后端判上限用，不上线，骨架落它）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub(crate) peak_prompt_tokens: u64,
    /// 上下文上限（tokens），恒 ≥ `peak_prompt_tokens` ⇒ 百分比不会超过 100。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub(crate) limit: u64,
    /// 上限从哪来（后端写 `limitFromText` 用，不上线，骨架落它）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub(crate) limit_from: LimitFrom,
    /// 最新一轮占上限的百分比（四舍五入，0–100）；上限判不出（`assumed`）⇒ `null`。
    pub(crate) percent: Option<u8>,
    /// 上下文那一格的字：上限判得出写百分比（`35%`），判不出只写用了多少（`350k`）。
    pub(crate) context_text: Words,
    /// 那一格的语气：到了 [`CONTEXT_WARN_AT`] ⇒ `warn`，否则 `plain`（判不出上限 ⇒ 恒 `plain`）。
    pub(crate) context_tone: crate::common::cells::Tone,
    /// 最新一轮用了多少（`350k`）。
    pub(crate) prompt_tokens_text: Words,
    /// 上限（`1M`）。
    pub(crate) limit_text: Words,
    /// 上限从哪来的字（中转请求 · 设置 · 模型名 · 用量超过 200k）；判不出 ⇒ `null`。
    pub(crate) limit_from_text: Option<Words>,
}

/// 到这个百分比，上下文那一格的语气是 `warn`。
pub(crate) const CONTEXT_WARN_AT: u8 = 80;

impl UsageFact {
    /// 一份用量：上限与来源已定 ⇒ 字与语气随之写好（唯一一处）。
    pub fn new(
        prompt_tokens: u64,
        model: Option<String>,
        peak_prompt_tokens: u64,
        (limit, limit_from): (u64, LimitFrom),
    ) -> UsageFact {
        let mut u = UsageFact {
            prompt_tokens,
            model,
            peak_prompt_tokens,
            limit,
            limit_from,
            percent: None,
            context_text: Words::default(),
            context_tone: crate::common::cells::Tone::Plain,
            prompt_tokens_text: Words::default(),
            limit_text: Words::default(),
            limit_from_text: None,
        };
        u.settle((limit, limit_from));
        u
    }

    /// 上限换了（按调用方的上限表 / 中转标记重判）⇒ 连同字一起换。
    pub(crate) fn settle(&mut self, (limit, limit_from): (u64, LimitFrom)) {
        use crate::common::cells::Tone;
        self.limit = limit;
        self.limit_from = limit_from;
        self.percent = (limit_from != LimitFrom::Assumed && limit > 0).then(|| {
            let pct = (self.prompt_tokens as f64 / limit as f64 * 100.0).round();
            pct.min(100.0) as u8
        });
        self.prompt_tokens_text = Words(short_tokens(self.prompt_tokens));
        self.limit_text = Words(short_tokens(limit));
        self.context_text = match self.percent {
            Some(n) => Words(copy_core::copy_text(
                "beUsage.context.pct",
                &[("n", &n.to_string())],
            )),
            None => self.prompt_tokens_text.clone(),
        };
        self.context_tone = match self.percent {
            Some(n) if n >= CONTEXT_WARN_AT => Tone::Warn,
            _ => Tone::Plain,
        };
        self.limit_from_text = match limit_from {
            LimitFrom::Relay => Some(copy_core::copy_text("beUsage.from.relay", &[])),
            LimitFrom::Setting => Some(copy_core::copy_text("mobDrawer.settings.aria", &[])),
            LimitFrom::Model => Some(copy_core::copy_text("beUsage.from.model", &[])),
            LimitFrom::Observed => Some(copy_core::copy_text("beUsage.from.observed", &[])),
            LimitFrom::Assumed => None,
        }
        .map(Words);
    }
}

/// 上限从哪来。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitFrom {
    /// 中转看见了这个会话的请求：带了扩展上下文那一项 ⇒ 1M，没带过 ⇒ 这个模型的默认（`observe::relay_marks`）。
    Relay,
    /// 设置里的上限表（按模型名子串）。
    Setting,
    /// 模型名自己带着 `[1m]`。
    Model,
    /// 这份会话见过超过标准上限的一轮。
    Observed,
    /// 判不出（`limit` 只是占位的 1M）：界面不算百分比，只写用了多少。
    #[default]
    Assumed,
}

/// 标准上下文（200k，模型的默认）与扩展那一档（1M）。记录里的模型名是接口回的名字、不带 `[1m]`，
/// 真来源是中转看见的请求（扩展上下文的请求带那一项）。
pub(crate) const CONTEXT_STANDARD: u64 = 200_000;
pub(crate) const CONTEXT_EXTENDED: u64 = 1_000_000;

/// 设置里的上限表：模型名子串（小写）→ 上限。住这台的偏好（`common/machine_prefs.rs` 的 `contextLimits`），`history-facts` 现读。
pub type ContextLimits = Vec<(String, u64)>;

/// **上下文上限的唯一判定**：中转看见过这个会话的请求（`relay`）⇒ 带过扩展上下文那一项是 1M、没带过是默认 200k；
/// 中转没看见过 ⇒ 设置里的上限表（最长匹配的子串胜）> 模型名带 `[1m]` > 见过超过 200k 的一轮 > 判不出（占位 1M，`Assumed`）。
/// 任何一档给出的数小于见过的最大一轮 ⇒ 那一档不对，按「见过」那一档（上限至少是 1M，再大就是见过的那么大）。
pub(crate) fn context_limit(
    model: Option<&str>,
    peak: u64,
    limits: &ContextLimits,
    relay: Option<bool>,
) -> (u64, LimitFrom) {
    let m = model.unwrap_or("").to_lowercase();
    let from_relay = relay.map(|wide| {
        let n = if wide {
            CONTEXT_EXTENDED
        } else {
            CONTEXT_STANDARD
        };
        (n, LimitFrom::Relay)
    });
    let setting = limits
        .iter()
        .filter(|(sub, _)| m.contains(sub.as_str()))
        .max_by_key(|(sub, _)| sub.len())
        .map(|(_, n)| (*n, LimitFrom::Setting));
    let chosen = from_relay.or(setting).unwrap_or(if m.contains("[1m]") {
        (CONTEXT_EXTENDED, LimitFrom::Model)
    } else if peak > CONTEXT_STANDARD {
        (CONTEXT_EXTENDED, LimitFrom::Observed)
    } else {
        (CONTEXT_EXTENDED, LimitFrom::Assumed)
    });
    if chosen.0 < peak {
        (peak.max(CONTEXT_EXTENDED), LimitFrom::Observed)
    } else {
        chosen
    }
}

/// 一个完整行（不含结尾 `\n`，起点在 `start`）累加到 `facts` 上：先过快路（[`could_matter`]），过了才解析。没解析过这一行的读者（事实尾巴接着读）走它。
/// `kind` ＝ 这份记录是哪一家的；认不出（`None`）⇒ 不问哪一家，这一行什么都不记。通知组要看这一行画成什么，只在它可能动通知组时才翻成通用记录（[`notice_may`]）。
pub(crate) fn note_line(facts: &mut SessionFacts, kind: Option<&str>, line: &[u8], start: u64) {
    let Some(kind) = kind else {
        return;
    };
    let notice = notice_may(kind, line, facts);
    if !notice && !could_matter(kind, line, facts) {
        return;
    }
    let Some(v) = super::super::lines::parse(line) else {
        return;
    };
    if let Some(beat) = crate::agents::beat_of(kind, &v) {
        note_record(facts, kind, &v, &beat);
    }
    if notice {
        let text = String::from_utf8_lossy(line);
        if let Some(r) = record_of(kind, &text, start) {
            note_notice(facts, &r, crate::agents::run_of_record(kind, &v).is_some());
        }
    }
}

/// 这一行可能动通知组（快路，**只许放过、不许误拦**）：一组还接得上 ⇒ 哪一行都可能把它隔开；否则只有说到子运行的那几行
/// （那一家的预筛 `ChildFace.hint`，收场通知在里面）可能起一组；那一家没有这一格 ⇒ 照事实的快路。
fn notice_may(kind: &str, line: &[u8], facts: &SessionFacts) -> bool {
    if facts.notice_log.open {
        return true;
    }
    match crate::agents::record_face(kind).and_then(|r| r.children) {
        Some(c) => (c.hint)(&String::from_utf8_lossy(line)),
        None => could_matter(kind, line, facts),
    }
}

/// 一行 ⇒ 它翻成的通用记录（那一家的记录面；翻不成 · 不成记录 ⇒ `None`）。
pub(crate) fn record_of(
    kind: &str,
    text: &str,
    start: u64,
) -> Option<crate::agents::record::Record> {
    let parse = crate::agents::record_face(kind)?.parse;
    parse(&crate::agents::Line::of(Some(kind), text, start))
        .ok()
        .flatten()
        .and_then(|t| t.record)
        .map(|b| b.rec)
}

/// 一条通用记录记进通知组（口径的唯一住址）：收场通知 ⇒ 组接得上就并进最后一组、否则起一组（超 [`NOTICE_KEEP`] 丢最早的）；
/// 别的记录画成旁注细条 · 不画 ⇒ 组照旧接得上，画出来的 ⇒ 隔开。子运行的记录不在主消息流里，不算。
pub(crate) fn note_notice(f: &mut SessionFacts, rec: &crate::agents::record::Record, sub: bool) {
    use crate::agents::record::{Body, Draw};
    if sub {
        return;
    }
    let log = &mut f.notice_log;
    if let Body::Said { who, .. } = &rec.body {
        if let crate::agents::Speaker::TaskNotification { task_id, end, .. } = &who.speaker {
            let seen = NoticeSeen {
                id: rec.id.clone(),
                task: task_id.clone(),
                end: *end,
                at_ms: rec
                    .at
                    .as_deref()
                    .and_then(crate::common::time::parse_iso8601_ms),
            };
            match log.runs.last_mut() {
                Some(run) if log.open => run.push(seen),
                _ => {
                    log.runs.push(vec![seen]);
                    if log.runs.len() > NOTICE_KEEP {
                        log.runs.remove(0);
                    }
                }
            }
            log.open = true;
            return;
        }
    }
    if !matches!(rec.draw, Draw::Strip | Draw::None) {
        log.open = false;
    }
}

/// 主线外的记录（回退出来的岔）不进通知组：照主线外清单剔掉，剔空的组不留；最后一组剔空了 ⇒ 下一条通知另起一组。
pub(crate) fn drop_off_notices(f: &mut SessionFacts, off: &std::collections::HashSet<&str>) {
    let log = &mut f.notice_log;
    for run in &mut log.runs {
        run.retain(|s| !off.contains(s.id.as_str()));
    }
    if log.runs.last().is_some_and(Vec::is_empty) {
        log.open = false;
    }
    log.runs.retain(|r| !r.is_empty());
}

/// 出口那一下照累加的通知组与此刻的 `handed_back` 写 [`SessionFacts::notices`]（组头的钟面照看的那一台的时区写）。
pub fn settle_notices(f: &mut SessionFacts, tz: &crate::common::time::Tz) {
    use cmd_wire::sessions::record::TaskEnd;
    let back = &f.handed_back;
    f.notices = f
        .notice_log
        .runs
        .iter()
        .filter_map(|run| {
            let first = run.first()?;
            let gone = |s: &NoticeSeen| s.task.as_ref().is_some_and(|t| back.contains(t));
            let shown: Vec<&NoticeSeen> = run.iter().filter(|s| !gone(s)).collect();
            let fails = shown
                .iter()
                .filter(|s| s.end == Some(TaskEnd::Failed))
                .count();
            let head = (shown.len() > 1).then(|| {
                let ats = shown.iter().filter_map(|s| s.at_ms);
                let span = match (ats.clone().min(), ats.max()) {
                    (Some(a), Some(b)) => {
                        let (from, to) = (
                            crate::common::time::ms_hm(a, tz),
                            crate::common::time::ms_hm(b, tz),
                        );
                        if from == to {
                            from
                        } else {
                            format!("{from}–{to}")
                        }
                    }
                    _ => String::new(),
                };
                let fail = if fails > 0 {
                    copy_core::copy_text("speaker.notice.fails", &[("n", &fails.to_string())])
                } else {
                    String::new()
                };
                Words(copy_core::copy_text(
                    "speaker.notice.many",
                    &[
                        ("n", &shown.len().to_string()),
                        ("span", &span),
                        ("fail", &fail),
                    ],
                ))
            });
            Some(NoticeRun {
                id: first.id.clone(),
                members: run.iter().map(|s| s.id.clone()).collect(),
                hidden: run
                    .iter()
                    .filter(|s| gone(s))
                    .map(|s| s.id.clone())
                    .collect(),
                head,
                failed: fails > 0,
            })
        })
        .collect();
}

/// 只要 `mcp` 那一格：从 `r` 此刻的位置读到尾，只解析快路放过的完整行（那一家的快路只问 MCP 那一格）、
/// 经 [`note_mcp`] 接着 `mcp` 往下改（口径与整份事实那一格同一处）。
/// 回读过的字节数（只算到最后一个完整行：半行留给下一次）。扩展页问「这台活会话里谁断开」用（`observe::accounts_query::McpBook`）。
pub(crate) fn mcp_from<R: std::io::BufRead>(
    r: R,
    kind: &str,
    mcp: &mut Vec<McpTrouble>,
) -> std::io::Result<u64> {
    let mut f = SessionFacts {
        mcp: std::mem::take(mcp),
        ..SessionFacts::default()
    };
    let only = Watch {
        mcp_only: true,
        ..Watch::default()
    };
    let mut lines = super::super::lines::Lines::new(r, 0);
    let out = loop {
        let row = match lines.next() {
            Ok(Some(row)) => row,
            Ok(None) => break Ok(lines.end()),
            Err(e) => break Err(e),
        };
        let line = row.body();
        if crate::agents::beat_hint(kind, line, &only) {
            if let Some(v) = super::super::lines::parse(line) {
                let at =
                    crate::agents::beat_of(kind, &v).and_then(|b| b.at.map(|a| a.into_owned()));
                note_mcp(&mut f, kind, &v, at.as_ref());
            }
        }
    };
    *mcp = f.mcp;
    out
}

/// 扫完之后按上限表与中转标记定上下文上限（每次按调用方给的表重判，不进扫描）。
pub(crate) fn settle_limit(facts: &mut SessionFacts, limits: &ContextLimits, relay: Option<bool>) {
    if let Some(u) = facts.usage.as_mut() {
        let limit = context_limit(u.model.as_deref(), u.peak_prompt_tokens, limits, relay);
        u.settle(limit);
    }
}

/// 这一行有没有可能改动事实（快路，见头注）。**只许放过、不许误拦**：凡是 [`note_record`] 会动的记录，这里必为真。
/// 格式那一半问那一家（`BeatFace.hint`）；「行里带着某个还挂着的调用 / 后台命令的 id」这一半是通用的，在这里看。
pub(crate) fn could_matter(kind: &str, line: &[u8], facts: &SessionFacts) -> bool {
    let watch = Watch {
        fork_locked: facts.forked_from.is_some(),
        retry_open: open_retry(facts),
        pending: !facts.pending.is_empty(),
        background: !facts.bg_tasks.is_empty(),
        mcp_only: false,
    };
    crate::agents::beat_hint(kind, line, &watch)
        || facts
            .bg_tasks
            .iter()
            .any(|t| contains(line, t.call.as_bytes()))
        || facts
            .pending
            .iter()
            .any(|p| contains(line, p.id.as_bytes()))
}

/// 这条是 agent 交回 ⇒ 那个子运行进 `handed_back`（谁说的由适配层判，口径同全局搜索的「agent 回报」）。
fn note_handback(f: &mut SessionFacts, beat: &Beat) {
    let Some(crate::agents::Speaker::AgentMessage {
        from: Some(from),
        handback: true,
        ..
    }) = beat.said().map(|s| &s.speaker)
    else {
        return;
    };
    if f.handed_back.contains(from) {
        return;
    }
    f.handed_back.push(from.clone());
    if f.handed_back.len() > HANDED_BACK_KEEP {
        f.handed_back.remove(0);
    }
}

/// 那一家这一条说了 MCP 的哪几张表 ⇒ 那几种整种换掉（没说的那几种沿用）。
fn note_mcp(f: &mut SessionFacts, kind: &str, v: &Value, at: Option<&String>) {
    use crate::agents::McpStatus as S;
    let Some(said) = crate::agents::mcp_said_of(kind, v) else {
        return;
    };
    let at = at.cloned();
    let named = |names: Vec<String>, status| {
        let at = at.clone();
        names.into_iter().map(move |name| McpTrouble {
            name,
            status,
            detail: None,
            at: at.clone(),
        })
    };
    let mut put = |status: S, now: Vec<McpTrouble>| {
        f.mcp.retain(|m| m.status != status);
        f.mcp.extend(now);
    };
    if let Some(n) = said.pending {
        put(S::Pending, named(n, S::Pending).collect());
    }
    if let Some(n) = said.needs_login {
        put(S::NeedsLogin, named(n, S::NeedsLogin).collect());
    }
    if let Some(n) = said.failed {
        let now = n.into_iter().map(|(name, detail)| McpTrouble {
            name,
            status: S::Failed,
            detail,
            at: at.clone(),
        });
        put(S::Failed, now.collect());
    }
    f.mcp.sort_by(|a, b| a.name.cmp(&b.name));
}

/// 这一家说这一行认不出、又不成卡 ⇒ 记一行（种类首见序），那一句照新的数重写。
fn note_quiet(f: &mut SessionFacts, kind: &str, v: &Value) {
    let Some(t) = crate::agents::quiet_unread_of(kind, v) else {
        return;
    };
    let q = f.quiet_unread.get_or_insert_with(|| QuietUnread {
        text: Words(String::new()),
        count: 0,
        kinds: Vec::new(),
    });
    q.count += 1;
    if !q.kinds.contains(&t) && q.kinds.len() < QUIET_KINDS_KEEP {
        q.kinds.push(t);
    }
    let n = q.count.to_string();
    let types = q.kinds.join(&copy_core::copy_text("kit.text.sep", &[]));
    q.text = Words(copy_core::copy_text(
        "record.unread.quiet",
        &[("n", &n), ("types", &types)],
    ));
}

fn open_retry(f: &SessionFacts) -> bool {
    f.retry_log
        .last()
        .is_some_and(|r| r.outcome == RetryOutcome::Retrying)
}

/// 重试一串一串地记（口径见头注那张表）。
fn note_retry(f: &mut SessionFacts, beat: &Beat) {
    let open = open_retry(f);
    let said = beat.acts.iter().find_map(|a| match a {
        Act::Retry(s) => Some(*s),
        _ => None,
    });
    if let Some(said) = said {
        let at_ms = beat
            .at
            .as_deref()
            .and_then(crate::common::time::parse_iso8601_ms);
        if open {
            // 又一次：原因取这一条的，次数说了才换（没说的那几格留前一条的），末条时刻挪到这一条。
            if let Some(r) = f.retry_log.last_mut() {
                r.reason = said.reason;
                r.attempt = said.attempt.or(r.attempt);
                r.max = said.max.or(r.max);
                r.last_ms = at_ms.or(r.last_ms);
            }
            return;
        }
        let Some(id) = beat.id.as_deref() else {
            return;
        };
        f.retry_log.push(RetrySeen {
            id: id.to_string(),
            outcome: RetryOutcome::Retrying,
            reason: said.reason,
            attempt: said.attempt,
            max: said.max,
            since_ms: at_ms,
            last_ms: at_ms,
        });
        if f.retry_log.len() > RETRY_KEEP {
            f.retry_log.remove(0);
        }
        return;
    }
    if !open {
        return;
    }
    match beat.side {
        Side::Reply => settle_retry(
            f,
            if beat.stops(StopWhy::Failed) {
                RetryOutcome::Failed
            } else {
                RetryOutcome::Recovered
            },
        ),
        Side::Input if !beat.injected && !beat.has_result() => {
            settle_retry(f, RetryOutcome::Interrupted)
        }
        _ => {}
    }
}

fn settle_retry(f: &mut SessionFacts, outcome: RetryOutcome) {
    if let Some(r) = f.retry_log.last_mut() {
        r.outcome = outcome;
    }
}

/// 出口那一下照累加的重试串写 [`SessionFacts::retries`]（整句的钟面照看的那一台的时区写；口径见 [`RetryRun::text`]）。
pub fn settle_retries(f: &mut SessionFacts, tz: &crate::common::time::Tz) {
    let hm = |ms: Option<i64>| {
        ms.map(|m| crate::common::time::ms_hm(m, tz))
            .unwrap_or_default()
    };
    f.retries = f
        .retry_log
        .iter()
        .map(|r| {
            let a = r.attempt.map_or_else(|| "?".to_string(), |n| n.to_string());
            let reason = crate::agents::record::reason_word(r.reason);
            let text = match r.outcome {
                RetryOutcome::Retrying => {
                    crate::wire::stamp::retry_line(r.reason, r.attempt, r.max, &hm(r.since_ms))
                }
                RetryOutcome::Recovered => copy_core::copy_text(
                    "apiError.retry.recovered",
                    &[("reason", &reason), ("a", &a), ("time", &hm(r.last_ms))],
                ),
                RetryOutcome::Interrupted => copy_core::copy_text(
                    "apiError.retry.interrupted",
                    &[("reason", &reason), ("a", &a), ("time", &hm(r.last_ms))],
                ),
                RetryOutcome::Failed => match (r.attempt, r.max) {
                    (Some(n), Some(m)) => copy_core::copy_text(
                        "apiError.card.next",
                        &[("a", &n.to_string()), ("b", &m.to_string())],
                    ),
                    _ => copy_core::copy_text("apiError.card.nextBare", &[]),
                },
            };
            RetryRun {
                id: r.id.clone(),
                outcome: r.outcome,
                text: Words(text),
            }
        })
        .collect();
}

/// 会话血缘那几格（出口那一下现查的那一份）连同写好的两句：由谁启动 ⇒「由「X」启动」· 起了几个 ⇒「子会话 N」。
pub fn set_kin(f: &mut SessionFacts, parent: Option<Kin>, children: Vec<Kin>) {
    f.started_by_text = parent.as_ref().map(|p| {
        Words(copy_core::copy_text(
            "sessionHead.kin.parent",
            &[("title", &p.title)],
        ))
    });
    f.children_text = (!children.is_empty()).then(|| {
        Words(copy_core::copy_text(
            "sessionHead.kin.children",
            &[("n", &children.len().to_string())],
        ))
    });
    f.started_by = parent;
    f.children = children;
}

/// 一条**已解析**的记录（`kind` 那一家的，`beat` 是它的一拍）累加到 `f` 上。各格口径的唯一住址（见头注那张表）。
pub(crate) fn note_record(f: &mut SessionFacts, kind: &str, v: &Value, beat: &Beat) {
    if f.forked_from.is_none() {
        if let Some(sid) = &beat.forked_from {
            f.forked_from = Some(sid.clone());
        }
    }
    let at = beat.at.as_deref().map(str::to_string);
    note_retry(f, beat);
    note_background(f, kind, v, at.as_ref());
    note_mcp(f, kind, v, at.as_ref());
    note_quiet(f, kind, v);
    match beat.side {
        Side::Input => note_user(f, beat),
        Side::Reply => {
            for a in &beat.acts {
                match a {
                    Act::Text(t) => {
                        if let Some(text) = one_line(t) {
                            f.last_say = Some(LastSay {
                                text,
                                at: at.clone(),
                                at_ms: at
                                    .as_deref()
                                    .and_then(crate::common::time::parse_iso8601_ms),
                            });
                        }
                    }
                    Act::Call {
                        id,
                        name,
                        what,
                        edits,
                    } if !name.is_empty() => {
                        if !id.is_empty() {
                            f.pending.retain(|p| p.id != *id);
                            f.pending.push(PendingCall {
                                id: id.to_string(),
                                name: name.to_string(),
                                what: what.clone(),
                                at: at.clone(),
                                at_ms: at
                                    .as_deref()
                                    .and_then(crate::common::time::parse_iso8601_ms),
                                state: StepWait::default(),
                                why: None,
                                text: None,
                                why_text: None,
                            });
                            if f.pending.len() > PENDING_KEEP {
                                f.pending.remove(0);
                            }
                        }
                        if let Some(p) = edits {
                            touch(f, p);
                        }
                    }
                    _ => {}
                }
            }
            note_usage(f, beat);
            note_tokens(f, beat);
        }
        Side::Note => {}
    }
    if let Some(m) = &beat.mode {
        f.permission_mode = Some(m.to_string());
    }
}

/// 用户那侧：是 agent 交回 ⇒ 记下那个子运行；带着工具结果 ⇒ 摘掉结果对上的那几个调用；
/// 没有工具结果（人发的一句 · 中断）⇒ 没结果的全摘（那一轮过去了）。
fn note_user(f: &mut SessionFacts, beat: &Beat) {
    note_handback(f, beat);
    if f.pending.is_empty() {
        return;
    }
    if beat.has_result() {
        let results: Vec<&str> = beat
            .acts
            .iter()
            .filter_map(|a| match a {
                Act::Result { of: Some(of), .. } => Some(of.as_ref()),
                _ => None,
            })
            .collect();
        f.pending.retain(|p| !results.contains(&p.id.as_str()));
    } else {
        f.pending.clear();
    }
}

impl SessionFacts {
    /// 通知组的累加到了 [`NOTICE_KEEP`]：更早的可能已丢（照累加的那一份判，不照出口剔过的 `notices`）。
    pub fn notices_at_bound(&self) -> bool {
        self.notice_log.runs.len() >= NOTICE_KEEP
    }

    /// 改动文件集到了 [`TOUCHED_FILES_KEEP`]：更早碰过的可能已丢。
    pub fn touched_at_bound(&self) -> bool {
        self.touched_files.len() >= TOUCHED_FILES_KEEP
    }
}

/// 近因序去重：再碰一次 ⇒ 移到末尾；超上界 ⇒ 丢最久没碰的。
fn touch(f: &mut SessionFacts, p: &str) {
    if let Some(i) = f.touched_files.iter().position(|x| x == p) {
        f.touched_files.remove(i);
    }
    f.touched_files.push(p.to_string());
    if f.touched_files.len() > TOUCHED_FILES_KEEP {
        f.touched_files.remove(0);
    }
    f.touched_text = Some(copy_core::copy_text(
        "gridMonitor.renderPeek.filesHead",
        &[("recentFilesCount", &f.touched_files.len().to_string())],
    ));
}

fn note_usage(f: &mut SessionFacts, beat: &Beat) {
    let Some(u) = &beat.usage else {
        return;
    };
    let prompt = u
        .input
        .saturating_add(u.cache_write)
        .saturating_add(u.cache_read);
    if prompt == 0 {
        return;
    }
    let peak = f
        .usage
        .as_ref()
        .map_or(0, |u| u.peak_prompt_tokens)
        .max(prompt);
    let model = beat.model.as_deref().map(str::to_string);
    let limit = context_limit(model.as_deref(), peak, &Vec::new(), None);
    f.usage = Some(UsageFact::new(prompt, model, peak, limit));
}

/// 一条回复的用量记进全会话用量：同一次请求（请求键）紧跟着的后一条替掉前一条的数。
fn note_tokens(f: &mut SessionFacts, beat: &Beat) {
    let Some(u) = &beat.usage else {
        return;
    };
    let (w5, w1) = match (u.write_5m, u.write_1h) {
        (None, None) => (u.cache_write, 0),
        (a, b) => (a.unwrap_or(0), b.unwrap_or(0)),
    };
    let tokens = [u.input, u.output, u.cache_read, w5, w1];
    if tokens.iter().all(|&n| n == 0) {
        return;
    }
    let id = u.request.as_deref().unwrap_or("").to_string();
    let s = f.tokens.get_or_insert_with(TokenUse::default);
    let mut add = |sign: bool, t: &[u64; 5]| {
        let fields = [
            &mut s.input,
            &mut s.output,
            &mut s.cache_read,
            &mut s.cache_write5m,
            &mut s.cache_write1h,
        ];
        for (x, &n) in fields.into_iter().zip(t) {
            *x = if sign {
                x.saturating_add(n)
            } else {
                x.saturating_sub(n)
            };
        }
    };
    match s.last.take() {
        Some(prev) if !id.is_empty() && prev.id == id => add(false, &prev.tokens),
        _ => s.requests += 1,
    }
    add(true, &tokens);
    s.last = Some(LastRequest { id, tokens });
    s.text = Words(copy_core::copy_text(
        "beSpend.tokens.line",
        &[
            ("input", &short_tokens(s.input)),
            ("output", &short_tokens(s.output)),
            ("read", &short_tokens(s.cache_read)),
            ("write", &short_tokens(s.cache_write5m + s.cache_write1h)),
        ],
    ));
}

/// token 数写成短串（唯一一处：用量那一行 · 上下文那一格）：`800` · `1.2k` · `8k` · `350k` · `1M` · `1.3M`。
/// 一万以下的 k 与 M 留一位小数（`.0` 不写），一万到一百万的 k 取整。
fn short_tokens(n: u64) -> String {
    let one = |x: f64, unit: &str| {
        let t = format!("{:.1}", (x * 10.0).round() / 10.0);
        format!("{}{unit}", t.strip_suffix(".0").unwrap_or(&t))
    };
    match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => one(n as f64 / 1e3, "k"),
        10_000..=999_999 => format!("{}k", (n as f64 / 1e3).round() as u64),
        _ => one(n as f64 / 1e6, "M"),
    }
}

/// 骨架落盘那一形（`observe::skeleton`）：线上那一形跳过的 [`TokenUse::last`] · [`SessionFacts::notice_log`] · [`SessionFacts::retry_log`] ·
/// [`SessionFacts::handed_back`] · [`SessionFacts::bg_tasks`] · 用量与上下文里只给后端的那几格 · [`SessionFacts::quiet_unread`] 另落一格，读回来放回去。
pub(crate) mod skel {
    use super::{BgTask, LastRequest, LimitFrom, NoticeLog, QuietUnread, RetrySeen, SessionFacts};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// 用量里线上跳过的那几格（[`super::TokenUse`]）。
    #[derive(Serialize, Deserialize)]
    struct TokenSide {
        cache_read: u64,
        cache_write5m: u64,
        cache_write1h: u64,
        requests: u64,
    }

    /// 上下文里线上跳过的那几格（[`super::UsageFact`]）。
    #[derive(Serialize, Deserialize)]
    struct UsageSide {
        prompt_tokens: u64,
        peak_prompt_tokens: u64,
        limit_from: LimitFrom,
    }

    /// 线上跳过、骨架落的那几格；整格必在（缺 ⇒ 这份骨架是旧形，解不开、整份重扫）。
    #[derive(Serialize, Deserialize)]
    struct Side {
        tokens: Option<TokenSide>,
        usage: Option<UsageSide>,
        quiet_unread: Option<QuietUnread>,
        /// 分叉自哪个会话（线上不出，后端起 `forkedLine` · 锁定首条要它）。
        forked_from: Option<String>,
    }

    #[derive(Serialize)]
    struct Ref<'a> {
        facts: &'a SessionFacts,
        last: Option<&'a LastRequest>,
        side: Side,
        notices: &'a NoticeLog,
        retries: &'a [RetrySeen],
        handed_back: &'a [String],
        bg_tasks: &'a [BgTask],
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Owned {
        facts: SessionFacts,
        last: Option<LastRequest>,
        side: Side,
        notices: NoticeLog,
        retries: Vec<RetrySeen>,
        handed_back: Vec<String>,
        bg_tasks: Vec<BgTask>,
    }

    pub(crate) fn serialize<S: Serializer>(f: &&SessionFacts, s: S) -> Result<S::Ok, S::Error> {
        Ref {
            facts: f,
            last: f.tokens.as_ref().and_then(|t| t.last.as_ref()),
            side: Side {
                tokens: f.tokens.as_ref().map(|t| TokenSide {
                    cache_read: t.cache_read,
                    cache_write5m: t.cache_write5m,
                    cache_write1h: t.cache_write1h,
                    requests: t.requests,
                }),
                usage: f.usage.as_ref().map(|u| UsageSide {
                    prompt_tokens: u.prompt_tokens,
                    peak_prompt_tokens: u.peak_prompt_tokens,
                    limit_from: u.limit_from,
                }),
                quiet_unread: f.quiet_unread.clone(),
                forked_from: f.forked_from.clone(),
            },
            notices: &f.notice_log,
            retries: &f.retry_log,
            handed_back: &f.handed_back,
            bg_tasks: &f.bg_tasks,
        }
        .serialize(s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<SessionFacts, D::Error> {
        let Owned {
            mut facts,
            last,
            side,
            notices,
            retries,
            handed_back,
            bg_tasks,
        } = Owned::deserialize(d)?;
        let Side {
            tokens,
            usage,
            quiet_unread,
            forked_from,
        } = side;
        facts.retry_log = retries;
        if let Some(t) = facts.tokens.as_mut() {
            t.last = last;
            if let Some(side) = tokens {
                t.cache_read = side.cache_read;
                t.cache_write5m = side.cache_write5m;
                t.cache_write1h = side.cache_write1h;
                t.requests = side.requests;
            }
        }
        if let (Some(u), Some(side)) = (facts.usage.as_mut(), usage) {
            u.prompt_tokens = side.prompt_tokens;
            u.peak_prompt_tokens = side.peak_prompt_tokens;
            u.limit_from = side.limit_from;
        }
        facts.quiet_unread = quiet_unread;
        facts.forked_from = forked_from;
        facts.notice_log = notices;
        facts.handed_back = handed_back;
        facts.bg_tasks = bg_tasks;
        Ok(facts)
    }
}

/// [`SessionFacts::writers_line`]：不止一个进程在写这条会话 ⇒「写入进程 ×n」；一个或没有 ⇒ `None`。
pub fn writers_line(writers: &[u32]) -> Option<Words> {
    (writers.len() > 1).then(|| {
        Words(copy_core::copy_text(
            "tabBarView.tab.writers",
            &[("n", &writers.len().to_string())],
        ))
    })
}

/// [`SessionFacts::forked_line`]：分叉来的 ⇒「分叉自「{父会话的名字}」」（名字照父会话那份记录起，与标签页 · 历史清单同一个函数）。
pub fn forked_line(parent_label: &str) -> Words {
    Words(copy_core::copy_text(
        "newSession.fork.fromBare",
        &[("title", parent_label)],
    ))
}

/// [`SessionFacts::where_line`]：`called` ＝ 看的这一端对这台的称呼（没交 ⇒ `None`，不编名字），`dir` ＝ 会话项目目录的显示形（[`SessionFacts::cwd_shown`]）。
pub fn where_line(called: Option<&str>, dir: Option<&str>) -> Option<Words> {
    match (called, dir) {
        (Some(machine), Some(dir)) => Some(Words(copy_core::copy_text(
            "terminal.head.where",
            &[("machine", machine), ("dir", dir)],
        ))),
        (Some(one), None) | (None, Some(one)) => Some(Words(one.to_string())),
        (None, None) => None,
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/observe/recognize/facts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/observe/recognize/writers_line_tests.rs"]
mod writers_line_tests;
