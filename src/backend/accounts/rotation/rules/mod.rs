//! ★ 轮换的基础功能层：只给信息、只执行动作 —— 事实 · 动作 · 叫醒 · 推演 · 兜底。换号的想法全在策略里；
//! 策略文件与界面那一侧归配置编辑层（`rotation/setup/`，模块 `rotation::setup`），本层不认它：会话照自己存的那份副本判（[`Adopted::of`]）。
//!
//! - [`standing`]：事实上发不发得出去；
//! - [`decide`]：池子一判 —— 整池交策略 `decide(pool)` 一次，照它交的 `plan` 给每个成员做动作（纯函数：不读钟、不写盘）；
//! - [`simulate`]：离散事件推演，节点 ＝ 判的那一串，用的是同一个 [`decide::turn`]；
//! - [`code`]：策略的代码在沙箱里的 `decide(pool)`（挂着积木库 `lib`）；
//! - [`rollout`]：推演的原生内核（积木库里的 `lib::rollout`）与号的动态；
//! - [`book`]：账本第六版 ＝ 底本 `rotation.json` ＋ 追加日志 `rotation.journal`（这台载入的那份策略副本 · 池子的 memo ·
//!   会话进哪个池子 · 临时动作 · 换号记录）；约的叫醒不落盘，只在调度的 `when::Mark` 里。

pub mod book;
pub mod code;
pub mod decide;
pub(crate) mod rollout;
pub(crate) mod share;
pub mod simulate;
pub mod standing;
pub(crate) mod weigh;

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/lib_doc_tests.rs"]
mod lib_doc_tests;

/// 5 小时那一窗的键（别的会话的用速 · 开窗取整挂在它下面；开窗那一判看它）。
pub(crate) const FIVE_H: &str = cmd_wire::accounts::quota::SLOT_5H;

/// 一窗的事实（判与推演看的；键在 [`Acct::windows`] 上 ＝ 额度行那个窗口键）。
#[derive(Debug, Clone, PartialEq)]
pub struct Win {
    /// 用了多少（0–100）。
    pub used: f64,
    /// 几点重置（没开 ⇒ 空）。
    pub resets: Option<u64>,
    /// 用速（%/分）：这个号这一窗在额度账里量出来的（最近 30 分钟读数在涨；所有会话的用量都在里面）；量不到 ⇒ 空。
    pub rate: Option<f64>,
    /// 总用速（点 / 分，所有会话的用量都在里面）：量得到 ⇒ 同 `rate`；最近还看到过、读数却好久没动 ⇒ 0；其余 ⇒ 空。池外负载从它算（只交给调度，不交给策略）。
    pub load: Option<f64>,
    /// 「1% ≈ 多少用量」（折合输入 token）：这个号这一窗在额度账里量出来的；量不到 ⇒ 空。
    pub per_pct: Option<u64>,
    /// 窗长（秒，照窗口键：[`crate::common::time::key_secs`]）。
    pub span: u64,
    /// 读数在计时 ⇒ `Open`；过了它的重置、还没有新读数 ⇒ `Closed`（用量 0；按天算的窗 `resets` 是往后推的下一次）。
    pub state: WinState,
    /// 池外负载（点 / 分）：别的机器 · 本台不在这个池子里的会话压在这一窗上的用速；量不到 ⇒ 空。
    pub away: Option<f64>,
    /// 这一窗自己最后一次读到的时刻（事实那一格，[`crate::quota::facts::WinFact::seen`]）；读数里已不留 ⇒ 空。只交给策略。
    pub seen: Option<u64>,
    /// 读数陈了（事实那一格，只在 [`crate::quota::facts::stale`] 判）。只交给策略。
    pub stale: bool,
}

/// 一窗此刻的态（事实照这个号自己的证据判，[`crate::quota::facts`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinState {
    Open,
    Closed,
}

/// 判与推演看的那一份事实（一个号）：只有数，没有字。
#[derive(Debug, Clone, PartialEq)]
pub struct Acct {
    /// 这个号是哪一家的号（路由名，同会话那一条的 `agent`）：号在账号域里按（家, 号名）认，一个会话只用本家的号。
    pub agent: String,
    pub id: String,
    pub api: bool,
    /// 这个号有的每一窗：窗口键（同额度行那一个；分档的 `7d:<档>` 并成 `7d` 一格）⇒ 那一窗。读数里有几窗就几格。
    pub windows: std::collections::BTreeMap<String, Win>,
    /// 被拒到几点（空 ＝ 没被拒）。
    pub refused_until: Option<u64>,
    /// 跟窗口无关的「用不了」：要重新登录 · 缺 key · 在超额上兜着（到 `until` 为止，说不出 ⇒ 空 ＝ 一直）。
    pub barred: Option<Barred>,
    /// 最后一次读到这号的时刻（任何来源，读数里没带窗也算）；没读到过 ⇒ 空。开窗那一判看它（[`decide::warm_verdict`]）。
    pub read_at: Option<u64>,
    /// 这个号换窗时额度账记下的：周窗重置时剩几点 · 开窗取整往哪边（[`crate::accounts::relay::rotate::Hop::with_past`]
    /// 填）；没记到 ⇒ 空。只交给策略，判与推演不看它。
    pub past: Past,
}

impl Acct {
    /// 证据够不够（只在这一处问）：回看期里这号没有一份带窗的读数 ⇒ 说不清、一窗不列（[`crate::quota::facts::evidence`]）。
    pub fn known(&self) -> bool {
        !self.windows.is_empty()
    }

    /// 窗口键是 `key` 的那一窗（这号没有 ⇒ 空）。
    pub(crate) fn win(&self, key: &str) -> Option<&Win> {
        self.windows.get(key)
    }

    /// 判据用：窗口键 `key` 那一窗，改得动（这号没有 ⇒ 放一个空着的，窗长照键）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn w(&mut self, key: &str) -> &mut Win {
        self.windows
            .entry(key.to_string())
            .or_insert_with(|| Win::empty(key))
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Win {
    /// 判据用：一窗空着的（没用 · 没开 · 量不到），窗长照键。
    pub fn empty(key: &str) -> Self {
        Self {
            used: 0.0,
            resets: None,
            rate: None,
            load: None,
            per_pct: None,
            span: crate::common::time::key_secs(key).unwrap_or(0),
            state: WinState::Closed,
            away: None,
            seen: None,
            stale: false,
        }
    }
}

/// 一个号换窗的历史交给策略的那两样。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Past {
    /// 最近几次周窗重置时还剩几点（0–100，旧的在前）。
    pub(crate) weekly_left_at_reset: Vec<f64>,
    /// 5 小时窗开窗时刻取到格（[`super::ledger::GRID_STEP`] 秒）是往上（`true`）还是往下；说不出 ⇒ 空。
    pub(crate) grid_up: Option<bool>,
}

/// 跟窗口无关的「用不了」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Barred {
    pub(crate) why: crate::quota::facts::FactWhy,
    pub(crate) until: Option<u64>,
}

impl Acct {
    /// 由一条事实拼回判看的那几样（[`crate::quota::facts::Fact`]）：事实的 `blocked` 本是 [`standing`] 照同一份拼出来判的，
    /// 这里只把挡着的那几样还原成输入（跟窗口无关的那几种照 `blocked`，被拒照 `refused_until`）；「用满」由两窗的数自己说，不另带。
    /// `agent` ＝ 这个号是哪一家的号（事实照那一家拼的）。
    pub fn of_fact(agent: &str, f: &crate::quota::facts::Fact) -> Self {
        use crate::quota::facts::FactWhy;
        let barred = f.blocked.as_ref().and_then(|b| match b.why {
            FactWhy::Login
            | FactWhy::Key
            | FactWhy::Overage
            | FactWhy::BaseUntouched
            | FactWhy::Billing
            | FactWhy::KeyRejected
            | FactWhy::Local => Some(Barred {
                why: b.why,
                until: b.until,
            }),
            FactWhy::Refused | FactWhy::Used => None,
        });
        // `blocked` 只说挡住的那一样（同时被拒又用满 · 需登录时说后者），被拒到几点照事实另记的那一格还原。
        let refused_until = f.refused_until;
        Self {
            agent: agent.to_string(),
            id: f.account.clone(),
            api: f.kind == crate::quota::facts::Kind::Api,
            windows: f
                .windows
                .iter()
                .map(|w| {
                    let win = Win {
                        used: w.used,
                        resets: w.resets,
                        rate: w.rate,
                        load: w.load,
                        per_pct: w.tokens_per_pct,
                        span: w.span,
                        state: if w.open {
                            WinState::Open
                        } else {
                            WinState::Closed
                        },
                        away: None,
                        seen: w.seen,
                        stale: w.stale,
                    };
                    (w.key.clone(), win)
                })
                .collect(),
            refused_until,
            barred,
            read_at: f.read_at,
            past: Past::default(),
        }
    }
}

/// 池里的一条会话（成员；一次性会话 `once` 照 `guest` 取号）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Member {
    pub sid: String,
    /// 开会话用的号。
    pub start: String,
    /// 在用的号。
    pub current: String,
    /// 到在用的号那一刻。
    pub since: u64,
    /// 上一次自愿换的时刻（没有 ⇒ 空）。
    pub last_voluntary: Option<u64>,
    /// 用户拖出来的「接下来先用谁」（第一格是在用的号 ⇒ 钉住）。
    pub temp: Vec<String>,
    /// 这条会话先不用的号。
    pub off: Vec<String>,
    /// 一次性会话（`-p`）：照池子交的 `guest` 取号。
    pub once: bool,
    /// 这一发已经试过、接不上的号（只在发这一发的那条会话上有）。
    pub tried: Vec<String>,
    /// 这条会话量出来的（不存，判的时候现量）。
    pub me: decide::Me,
}

impl Member {
    /// 在用的号是用户手动选的（[`pinned_on`]）。
    pub fn pinned(&self) -> bool {
        pinned_on(&self.temp, &self.current)
    }
}

/// ★ 在用的号 `current` 是用户手动选的（唯一一处：成员 · 一判之后那一格都照它）：拖出来的顺序排第一的就是它（「现在用」· 拖到第一格）。
pub fn pinned_on(temp: &[String], current: &str) -> bool {
    temp.first().is_some_and(|a| a == current)
}

/// 一个池子：一台机器上一家（`agent`）在轮换的会话 ＋ 判要看的一切（一判只看它，纯）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pool {
    /// 哪一家（路由名）：成员只用这一家的号（号按（家, 号名）认）。
    pub agent: String,
    /// 号的事实：本家的号照号列表的先后在前；别家的号接在后面，只为认出策略交了别家的号。
    pub accounts: Vec<Acct>,
    pub members: Vec<Member>,
    pub settings: serde_json::Value,
    /// 这一池上一判策略交的，原样交回。
    pub memo: Option<serde_json::Value>,
    pub now: u64,
    /// 策略时区里此刻是一天的第几分钟。
    pub clock: u16,
}

impl Pool {
    /// 会话 `sid` 那个成员。
    pub fn member(&self, sid: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.sid == sid)
    }
}

/// 策略所在时区里 `t` 是一天的第几分钟（判与推演交给策略的 `clock`）。
pub fn clock_at(tz: &crate::common::time::Tz, t: u64) -> u16 {
    let t = i64::try_from(t).unwrap_or(i64::MAX);
    let local = i128::from(t) + i128::from(tz.offset_secs(t));
    u16::try_from(local.rem_euclid(86_400) / 60).unwrap_or(0)
}

/// 设置里号列表那一格（先后就是号牌顺序；`{start: true}` ＝ 开会话用的号）。
pub(crate) const ACCOUNTS: &str = "accounts";

/// 设置里号列表照先后列出的号（`{start: true}` 换成 `start`）。
pub fn listed_ids<'a>(settings: &'a serde_json::Value, start: &'a str) -> Vec<&'a str> {
    settings
        .get(ACCOUNTS)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            if r.get("start") == Some(&serde_json::Value::Bool(true)) {
                Some(start)
            } else {
                r.get("id").and_then(serde_json::Value::as_str)
            }
        })
        .collect()
}

/// 设置里一窗的上限分段在钟点 `clock`（一天里第几分钟）的值；没有分段 · 落空 ⇒ 空。
fn cap_at(segs: &serde_json::Value, clock: u16) -> Option<f64> {
    let c = f64::from(clock);
    segs.as_array()
        .into_iter()
        .flatten()
        .find(|s| {
            let at = |k| s.get(k).and_then(serde_json::Value::as_f64);
            at("from").is_some_and(|f| f <= c) && at("to").is_some_and(|t| c < t)
        })
        .and_then(|s| s.get("v").and_then(serde_json::Value::as_f64))
}

/// 每窗的上限（窗口键 → 上限）：设了分段、此刻落在空档 ⇒ `None`（跟没设分得开：没设的窗不列）。
pub type Caps = std::collections::BTreeMap<String, Option<f64>>;

/// ★ 号 `id` 在钟点 `clock` 每一窗的上限：分段只在这里读（交给策略的 `sessions[].caps` · 兜底跳过上限为 0 的号都照它）。
/// 那一窗照它在号列表里那一行另设的分段，没另设照总体的（`{start: true}` 那一行指 `start`）；没设的窗不列，
/// 设了、此刻落空的窗列出、值为 `None`。
pub(crate) fn caps_now(settings: &serde_json::Value, start: &str, id: &str, clock: u16) -> Caps {
    let row = settings
        .get(ACCOUNTS)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .find(|r| {
            let rid = if r.get("start") == Some(&serde_json::Value::Bool(true)) {
                Some(start)
            } else {
                r.get("id").and_then(serde_json::Value::as_str)
            };
            rid == Some(id)
        });
    let caps_of = |v: Option<&serde_json::Value>| {
        v.and_then(|v| v.get("caps"))
            .and_then(serde_json::Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let (own, all) = (caps_of(row), caps_of(Some(settings)));
    own.keys()
        .chain(all.keys())
        .filter_map(|w| {
            let segs = own.get(w).or_else(|| all.get(w))?;
            Some((w.clone(), cap_at(segs, clock)))
        })
        .collect()
}

/// 号 `id` 此刻在设置里有一窗上限为 0（用户说了这一时段不用它）。策略出错走兜底时照它跳过（[`decide::turn`]）。
pub(crate) fn zero_cap(settings: &serde_json::Value, start: &str, id: &str, clock: u16) -> bool {
    caps_now(settings, start, id, clock)
        .values()
        .any(|v| v.is_some_and(|v| v <= 0.0))
}

/// 会话照它判的那一份（照它载入的副本拼）：`id` 空 ⇒ 不轮换；代码编不过 ⇒ 判的时候走兜底（带原因）。
#[derive(Clone)]
pub struct Adopted {
    pub id: String,
    /// 副本的内容版本。
    pub rev: String,
    pub code: Result<std::sync::Arc<code::Code>, super::strategy::Fail>,
    pub time_varying: bool,
    pub settings: serde_json::Value,
    /// 分时段照它算（副本里没写 · 认不出 ⇒ UTC）。
    pub tz: crate::common::time::Tz,
}

impl Adopted {
    /// 照副本拼（缺 ⇒ 不轮换）；代码按版本缓存（[`code::cached`]）。
    pub fn of(copy: Option<&book::Copy>) -> Self {
        let Some(c) = copy else {
            return Self {
                id: String::new(),
                rev: String::new(),
                code: Err(super::strategy::Fail::shape("no strategy")),
                time_varying: false,
                settings: serde_json::Value::Object(Default::default()),
                tz: crate::common::time::Tz::default(),
            };
        };
        Self {
            id: c.id.clone(),
            rev: c.rev.clone(),
            code: code::cached(&c.rev, &c.code),
            time_varying: c.time_varying,
            settings: c.settings.clone(),
            tz: c
                .tz
                .as_deref()
                .and_then(crate::common::time::Tz::iana)
                .unwrap_or_default(),
        }
    }
}

impl decide::Strategy for Adopted {
    fn decide(&self, pool: &Pool) -> Result<decide::Verdict, super::strategy::Fail> {
        match &self.code {
            Ok(c) => c.decide(pool),
            Err(f) => Err(f.clone()),
        }
    }

    fn time_varying(&self) -> bool {
        self.code.is_ok() && self.time_varying
    }
}
