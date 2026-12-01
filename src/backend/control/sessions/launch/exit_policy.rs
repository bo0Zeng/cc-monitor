//! 「退出行为」那个值的唯一住址：`~/.cc-monitor/backend.json`。一台机器一个值，住在后端所在的那台机器上，由后端读写 ——
//! 值若住在各个 monitor 那里，A 设的值会被连上同一台的 C 拿自己那份默认值悄悄改掉。
//!
//! - 住址：`<家目录>/.cc-monitor/backend.json`（[`DIR_NAME`] / [`FILE_NAME`]）。`~/.cc-monitor/` 本来就是后端在每台机器上的家。
//! - 谁写：只有本模块的 [`answer_set`]，它只从 `stream/inbound/` 那一条登记进来（帧面 `exit-policy-set` ＋ 派生的 CLI 面）；
//!   前端从不碰这个文件 ⇒ 单写者，「读—改—写整份」拿陈旧副本盖掉别人那一形在构造上不存在。
//! - 什么时候读：决定那一刻现读（[`read_now`]），不缓存。本模块生产段一个 `static` / `OnceLock` / `Mutex` 都没有
//!   （`tests::the_decision_path_has_no_cache_point` 钉那个 0，带正控）。
//! - 读不出来：按缺省（[`DEFAULT_KILL_ON_EXIT`] = 不结束）办，并且说出口 —— [`Read::Unreadable`] 与 [`Read::Absent`]（没人选过）
//!   是两个状态，线上也分开报（`state` 一格）。
//!
//! 两层，各管一件：
//! - `killOnExit`：最后一个客户走了**那一刻**当不当场退（缺省不当场退）。
//! - `on`（[`KEY_ON`]）：没人连、这台在管的会话数为 0 **满多久**退 —— 写法是收场核心 life-core 那一份（与编译节点同一套触发 · 分级 · 判），
//!   缺省 [`DEFAULT_ON`]；常驻认的级只有 `refuse` · `exit`，量不到的种类 `procs` 不认。判法是 [`WindDown`]（喂 · 醒的时刻 · 判 · 拒不拒），
//!   它要的那一个计时住 `stream/entry.rs::serve_listening`（常驻后端到点自己醒的一处；有哪几处只登在 `no_timer_guard` 的 `SELF_WAKE`）。
//!
//! 谁在什么时候按它动手：最后一个客户走了那一刻（常驻那条载体的流结束 · monitor 退出臂现问一次）· 闲到点的触发那一臂。
//! 逐条登记在 `tests::DECISION_SITES`。

use crate::platform::Own;
use copy_core::copy_text;
use std::path::{Path, PathBuf};

/// 后端在每台机器上的家目录名（相对用户家目录；值住 `common::own_dir`）。
pub(crate) const DIR_NAME: &str = crate::common::own_dir::DIR_NAME;

/// 那个值住的文件名。字面量只住契约 crate（`relay_route_core::BACKEND_POLICY_REL`：monitor 的数据位置页按它列出），写者只有本模块。
pub(crate) const FILE_NAME: &str =
    relay_route_core::file_name_of(relay_route_core::BACKEND_POLICY_REL);

/// 文件里那一格的键。键名与线上 `data.killOnExit` 同一个词，免得两个名字说一件事。
pub(crate) const KEY_KILL_ON_EXIT: &str = "killOnExit";

/// 缺省：**不结束**（`C8③` 的前半句，`§3.3b ⑤` 逐字「本条不推翻」）。
pub(crate) const DEFAULT_KILL_ON_EXIT: bool = false;

// 线上形状由 `tests::the_wire_shape_is_exactly_the_registered_fields` 按键集相等钉住（四格 ＋ 成品 `said`）。

/// 现读一次的结果。**三态，不许合并**（`§3.3b ⑤`：「读不出来」与「用户选了默认」不是一回事）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// 文件在、读得懂、那一格是个布尔 —— **有人选过**。
    Chosen(bool),
    /// 文件不在 —— **没人选过**，按缺省办（今天每台没碰过这个开关的机器都是这一态）。
    Absent,
    /// 文件在但读不出来（权限 / 不是 JSON / 那一格缺了或不是布尔 / 家目录解析不出来）。
    /// 按缺省办，**并带上读不出来的原因**（那一句 ＋ 原话）。
    Unreadable(crate::common::said::Said),
}

impl Read {
    /// 生效值：选过就用选的，否则缺省。
    pub fn kill_on_exit(&self) -> bool {
        match self {
            Read::Chosen(k) => *k,
            Read::Absent | Read::Unreadable(_) => DEFAULT_KILL_ON_EXIT,
        }
    }

    /// 线上 `state` 那一格：同一张文件三态（选过 ⇒ `ok`）。
    pub(crate) fn state(&self) -> cmd_wire::FileState {
        match self {
            Read::Chosen(_) => cmd_wire::FileState::Ok,
            Read::Absent => cmd_wire::FileState::Absent,
            Read::Unreadable(_) => cmd_wire::FileState::Unreadable,
        }
    }
}

/// 这台机器上那个文件的路径。家目录：`HOME`，没有再退 `USERPROFILE`（Windows）（写口 `Own::home_dir` 同一个根）。
/// 两个都没有 ⇒ `None`（调用方把它说成「读不出来」，**不猜一个路径**）。
pub fn policy_path() -> Option<PathBuf> {
    Some(
        crate::platform::paths::home_dir()?
            .join(DIR_NAME)
            .join(FILE_NAME),
    )
}

/// 退出行为：状态（读不懂 · 比这一版新 ⇒ 照实说、按缺省办；落点 · 上限 · 版本照声明表）。
const DOC: crate::common::own_state::Doc<serde_json::Value> =
    crate::common::own_state::Doc::of(&relay_route_core::BACKEND_POLICY_FILE);

/// 读一次 `path`。**每次调用都真去读盘**，没有任何记忆。
pub(crate) fn read_at(path: &Path) -> Read {
    use crate::common::own_state::Read as Raw;
    let v: serde_json::Value = match DOC.read(path) {
        Raw::Present(v) => v,
        Raw::Absent => return Read::Absent,
        Raw::Unreadable(why) => return Read::Unreadable(why),
    };
    match v.get(KEY_KILL_ON_EXIT) {
        Some(serde_json::Value::Bool(k)) => Read::Chosen(*k),
        // 形状不对：那一句照读不懂 JSON 那一形（读的哪份 · 内容无法解析），盘上的原值只进原话（复制详情）。
        Some(other) => Read::Unreadable(crate::common::said::Said::with_raw(
            copy_text(
                "beOwnState.read.notJson",
                &[("path", &path.display().to_string())],
            ),
            format!("`{KEY_KILL_ON_EXIT}` is not a bool: {other}"),
        )),
        None => Read::Unreadable(crate::common::said::Said::with_raw(
            copy_text(
                "beOwnState.read.notJson",
                &[("path", &path.display().to_string())],
            ),
            format!("no `{KEY_KILL_ON_EXIT}` field"),
        )),
    }
}

/// **决定那一刻**调它：现解路径、现读盘。
pub fn read_now() -> Read {
    match policy_path() {
        Some(p) => read_at(&p),
        None => Read::Unreadable(copy_text("beExitPolicy.read.noHome", &[]).into()),
    }
}

/// 最后一个客户走了的那一刻问一次：这台机器要不要跟着退。
///
/// 只被常驻那条载体的流结束那一臂调（`stream/entry.rs::serve_listening`）。那条载体单流（第二条流回 `stream-busy`）⇒
/// 连接计数恒 ∈ {0, 1}，「归零」＝「那一条流断了」。只读 hello 就走的连接不是客户。
/// 读不出来 ⇒ 按缺省（不结束）办，并出声（`warn`）—— 那不等于有人这么选过。
pub fn last_client_left() -> bool {
    let r = read_now();
    match &r {
        Read::Unreadable(why) => tracing::warn!(
            "最后一个客户走了；退出策略读不出来（{}）⇒ 按缺省（不结束）办 —— 这不等于有人这么选过",
            why.logged()
        ),
        other => tracing::info!(
            "最后一个客户走了；退出策略 state={:?} killOnExit={}",
            other.state(),
            other.kill_on_exit()
        ),
    }
    r.kill_on_exit()
}

/// 文件里 `on` 那一格的键（闲多久退的触发，写法照 life-core）。
pub(crate) const KEY_ON: &str = "on";

/// 常驻的缺省触发（策略只住这一处）：没人连、没在管的会话满一天退。一天：挂几十天的那一形一天内收掉，合盖一夜的笔记本不来回起停。
pub const DEFAULT_ON: &str = "idle>=1d:exit";

/// 配了 `idle` 以外的种类时隔多久量一拍（秒）。
pub const SAMPLE_SECS: u64 = 60;

/// 缺省那几条（[`DEFAULT_ON`] 解出来的）。
pub fn default_on() -> Vec<life_core::Trigger> {
    life_core::merge(&[], &life_core::parse(DEFAULT_ON).unwrap_or_default())
}

/// `on` 那一格读不懂的缘故（都照缺省办）。
#[derive(Debug, Clone, PartialEq)]
pub enum OnBad {
    /// 整份文件读不懂（不是 JSON · 版本比这一版新 …）。
    File(crate::common::said::Said),
    /// `on` 不是字符串。
    NotText,
    /// 写法错了（第几条 · 原样 · 错在哪，照 life-core）。
    Parse(life_core::ParseError),
    /// 第几条写了常驻后端没有的那一级（`shed` · `clear` · `wipe`）。
    Level {
        index: usize,
        item: String,
        level: life_core::Level,
    },
    /// 第几条写了常驻后端量不到的种类（`procs`：常驻后端名下没有一组可数的进程）。
    Kind {
        index: usize,
        item: String,
        kind: life_core::Kind,
    },
}

impl OnBad {
    /// 记进后端日志的那一行（英文诊断：只进日志，不上界面）。
    fn logged(&self) -> String {
        match self {
            OnBad::File(why) => format!("backend.json unreadable: {}", why.logged()),
            OnBad::NotText => format!("`{KEY_ON}` is not a string"),
            OnBad::Parse(e) => format!("item {} `{}`: {:?}", e.index, e.item, e.why),
            OnBad::Level { index, item, level } => format!(
                "item {index} `{item}`: the resident backend has no `{}` level",
                level.name()
            ),
            OnBad::Kind { index, item, kind } => {
                format!("item {index} `{item}`: the resident backend cannot measure `{kind}`")
            }
        }
    }
}

/// 读到的触发：合好缺省的那几条 ＋ 读不懂的缘故（没写 ⇒ 缺省、`bad` 为空，不出声）。
#[derive(Debug, Clone, PartialEq)]
pub struct On {
    pub triggers: Vec<life_core::Trigger>,
    pub bad: Option<OnBad>,
}

impl On {
    fn defaults(bad: Option<OnBad>) -> On {
        On {
            triggers: default_on(),
            bad,
        }
    }
}

/// 常驻认得的写法：照 life-core 解；级只认 `refuse` · `exit`，种类不认 `procs`。第几条的数法同 `life_core::parse`。
fn resident_items(spec: &str) -> Result<Vec<life_core::Item>, OnBad> {
    use life_core::{Item, Kind, Level};
    let items = life_core::parse(spec).map_err(OnBad::Parse)?;
    for (i, raw) in spec.split(',').enumerate() {
        let item: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        for one in life_core::parse(&item).unwrap_or_default() {
            let Item::On(t) = one else { continue };
            if !matches!(t.level, Level::Refuse | Level::Exit) {
                return Err(OnBad::Level {
                    index: i + 1,
                    item,
                    level: t.level,
                });
            }
            if t.kind == Kind::Procs {
                return Err(OnBad::Kind {
                    index: i + 1,
                    item,
                    kind: t.kind,
                });
            }
        }
    }
    Ok(items)
}

/// 文件里 `on` 那一格 ⇒ 读到的触发。
fn on_of(v: Option<&serde_json::Value>) -> On {
    let Some(v) = v else {
        return On::defaults(None);
    };
    let Some(spec) = v.as_str() else {
        return On::defaults(Some(OnBad::NotText));
    };
    match resident_items(spec) {
        Ok(items) => On {
            triggers: life_core::merge(&default_on(), &items),
            bad: None,
        },
        Err(bad) => On::defaults(Some(bad)),
    }
}

/// 读一次 `path` 的 `on`（每次真去读盘）。
pub(crate) fn on_at(path: &Path) -> On {
    use crate::common::own_state::Read as Raw;
    match DOC.read(path) {
        Raw::Present(v) => on_of(v.get(KEY_ON)),
        Raw::Absent => on_of(None),
        Raw::Unreadable(why) => On::defaults(Some(OnBad::File(why))),
    }
}

/// 这台此刻的 `on`（家目录说不出 ⇒ 缺省）。
pub fn on_now() -> On {
    match policy_path() {
        Some(p) => on_at(&p),
        None => On::defaults(None),
    }
}

/// 阈值（秒）折成时长；大得离谱的封到一百年（到不了，等于不醒）。
#[expect(
    clippy::disallowed_methods,
    reason = "退的触发：没有哪个事件能报「太久没人连」⇒ 常驻后端闲多久退那一个计时（`stream/entry.rs::serve_listening`）要的期限，阈值在这里折成时长"
)]
fn secs(s: f64) -> std::time::Duration {
    const CAP: f64 = 100.0 * 365.0 * 86400.0;
    std::time::Duration::from_secs_f64(s.clamp(0.0, CAP))
}

const MIB: u64 = 1024 * 1024;

/// 这台此刻的事实（只量 `kinds` 里点名的；`idle` 不在这里量）。
fn measure_here(kinds: &[life_core::Kind]) -> life_core::Sample {
    use life_core::{probe, Kind};
    let has = |k: Kind| kinds.contains(&k);
    let data_dir = || {
        policy_path()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .and_then(|d| probe::free_bytes(&d))
    };
    life_core::Sample {
        idle: None,
        lost: None,
        threads: has(Kind::Threads).then(probe::account_threads).flatten(),
        nproc: has(Kind::Threads).then(probe::rlimit_nproc).flatten(),
        procs: None,
        mem_mib: has(Kind::Mem)
            .then(probe::mem_available)
            .flatten()
            .map(|b| b / MIB),
        psi: has(Kind::Psi).then(|| pressure(Kind::Psi)).flatten(),
        disk_mib: has(Kind::Disk).then(data_dir).flatten().map(|b| b / MIB),
        io: has(Kind::Io).then(|| pressure(Kind::Io)).flatten(),
    }
}

/// 内存压力（avg10）· io 压力（avg60）：压力文件只 Linux 有（同编译节点量的那两格）。
#[cfg(target_os = "linux")]
fn pressure(kind: life_core::Kind) -> Option<f64> {
    match kind {
        life_core::Kind::Psi => life_core::probe::psi("/proc/pressure/memory", "avg10"),
        life_core::Kind::Io => life_core::probe::psi("/proc/pressure/io", "avg60"),
        _ => None,
    }
}

/// 别的平台量不到压力（量不到在 life-core 里照「不成立」算）。
#[cfg(not(target_os = "linux"))]
fn pressure(_: life_core::Kind) -> Option<f64> {
    None
}

/// 判出来的那一条写成一行（英文诊断，只进后端日志）：那一条的写法 ＋ 此刻的值。
pub(crate) fn fired_line(f: &life_core::Fired) -> String {
    let now = f
        .value
        .map_or_else(|| "unmeasured".to_string(), |v| v.to_string());
    format!("wind-down trigger `{}` fired (now {now})", f.trigger)
}

/// 常驻后端的手：只有 `exit` 一级做事（记下那一句，由接受循环排空再退）；别的级常驻不认（[`resident_items`] 挡在读那一下）。
struct Hands(Option<String>);

impl life_core::Hands for Hands {
    fn shed(&mut self, _: &life_core::Why) {}
    fn exit(&mut self, why: &life_core::Why) {
        self.0 = Some(why.text.clone());
    }
    fn clear(&mut self, _: &life_core::Why) {}
    fn wipe(&mut self, _: &life_core::Why) {}
}

/// 读 `on` 的口（生产 [`on_now`]，判据交固定的）。
pub type ReadOn = Box<dyn Fn() -> On + Send>;
/// 量事实的口（生产量这台，判据交固定的）：只量点名的那几种。
pub type Measure = Box<dyn Fn(&[life_core::Kind]) -> life_core::Sample + Send>;

/// 常驻后端闲多久退的账本：`serve_listening` 递连接数 · 在管的会话数 · 此刻，它答什么时候醒、到点判不判退、接新连接拒不拒。
/// 每喂一回 · 每判一回都现读 `on`（写法变了才换一份 `Watch`，连着成立的计数随之从头数）；读不懂的缘故变了才记一行 `warn`。
pub struct WindDown {
    read: ReadOn,
    measure: Measure,
    watch: life_core::Watch,
    bad: Option<OnBad>,
    /// 闲起点：没人连 ＋ 在管的会话数为 0 从这一刻起；不闲 ⇒ 空。
    since: Option<tokio::time::Instant>,
    /// 上一拍（配了 `idle` 以外的种类才用）。
    last_beat: tokio::time::Instant,
}

impl WindDown {
    /// 生产那一份：读这台的 `backend.json`、量这台。
    pub fn resident(now: tokio::time::Instant) -> WindDown {
        WindDown::new(Box::new(on_now), Box::new(measure_here), now)
    }

    pub fn new(read: ReadOn, measure: Measure, now: tokio::time::Instant) -> WindDown {
        let mut w = WindDown {
            read,
            measure,
            watch: life_core::Watch::new(Vec::new()),
            bad: None,
            since: None,
            last_beat: now,
        };
        w.reload();
        w
    }

    fn reload(&mut self) {
        let on = (self.read)();
        if on.bad != self.bad {
            if let Some(bad) = &on.bad {
                tracing::warn!("退的触发读不懂（{}）⇒ 照缺省 {DEFAULT_ON} 办", bad.logged());
            }
            self.bad = on.bad;
        }
        if on.triggers.as_slice() != self.watch.triggers() {
            self.watch = life_core::Watch::new(on.triggers);
        }
    }

    /// 此刻的触发（合好缺省的）。
    pub fn triggers(&self) -> &[life_core::Trigger] {
        self.watch.triggers()
    }

    /// 连接数或在管的会话数变了：两样都是 0 ⇒ 闲起点留着（刚闲下来 ⇒ 记此刻）；有一样不是 ⇒ 不闲。
    pub fn feed(&mut self, clients: usize, sessions: usize, now: tokio::time::Instant) {
        self.reload();
        if clients > 0 || sessions > 0 {
            self.since = None;
        } else if self.since.is_none() {
            self.since = Some(now);
        }
    }

    /// 下一回醒的时刻：闲着 ⇒ 闲起点 ＋ 最短的 `idle` 阈值；配了别的种类 ⇒ 上一拍 ＋ [`SAMPLE_SECS`]；取早的。两样都没有 ⇒ 不醒。
    pub fn wake(&self) -> Option<tokio::time::Instant> {
        use life_core::{Kind, Level};
        let idle = self.since.and_then(|s| {
            self.watch
                .soonest(Kind::Idle, Level::Exit)
                .and_then(|t| s.checked_add(secs(t)))
        });
        let beat = self
            .watch
            .triggers()
            .iter()
            .any(|t| t.kind != Kind::Idle)
            .then(|| self.last_beat.checked_add(secs(SAMPLE_SECS as f64)))
            .flatten();
        idle.into_iter().chain(beat).min()
    }

    fn sample(&self, now: tokio::time::Instant) -> life_core::Sample {
        let mut kinds: Vec<life_core::Kind> = self
            .watch
            .triggers()
            .iter()
            .map(|t| t.kind)
            .filter(|k| *k != life_core::Kind::Idle)
            .collect();
        kinds.sort();
        kinds.dedup();
        let mut s = if kinds.is_empty() {
            life_core::Sample::default()
        } else {
            (self.measure)(&kinds)
        };
        s.idle = Some(self.since.map_or(std::time::Duration::ZERO, |t| {
            now.saturating_duration_since(t)
        }));
        s
    }

    /// 到点醒了：现读 `on`、量一回、判一回。判到 `exit` ⇒ 那一句（交给排空再退）；否则空。
    pub fn beat(&mut self, now: tokio::time::Instant) -> Option<String> {
        self.reload();
        self.last_beat = now;
        let fired = self.watch.observe(&self.sample(now))?;
        let mut hands = Hands(None);
        life_core::wind_down(
            &life_core::Why::fired(&fired, fired_line(&fired)),
            &mut hands,
        );
        hands.0
    }

    /// 新来一条流连接：现读 `on`、现量一回，有 `refuse` 那一条成立 ⇒ 拒的原因（那一条的写法原样）。
    pub fn refusal(&mut self, now: tokio::time::Instant) -> Option<String> {
        self.reload();
        self.watch
            .refuses(&self.sample(now))
            .map(|f| f.trigger.to_string())
    }
}

/// 全仓唯一的写者（经声明的读写口原子写；拿着目录锁读—改—写：只改 `killOnExit`，其余各格（`on` …）原样保住）
/// ⇒ 读者（[`read_at`]）要么看到旧的整份、要么看到新的整份。
/// 目录不在就建这一层（`~/.cc-monitor` 本身）。
fn write_at(own: &Own, kill: bool) -> Result<(), crate::common::said::Said> {
    let dir = own.home_dir().map_err(|_| {
        crate::common::said::Said::from(copy_text("beExitPolicy.answerSet.noHome", &[]))
    })?;
    // 只建那一层、建的那一下就是 0700。
    own.ensure_dir(&dir).map_err(|e| {
        crate::common::said::Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &(dir.as_path().display()).to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    // 写之前拿那个目录的跨进程锁：读—改—写整段在锁里（别的格原样保住）。
    let held = own.lock(&dir)?;
    let path = dir.join(FILE_NAME)?;
    // 读不懂的那一份不在这里处理：照原样交给写口，写口拒、一个字节不动。
    let mut body = match DOC.read(path.as_path()) {
        crate::common::own_state::Read::Present(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    body.insert(KEY_KILL_ON_EXIT.into(), serde_json::Value::Bool(kill));
    DOC.write(own, &dir, &held, &serde_json::Value::Object(body))
}

/// 这台后端是不是回环常驻（脱离了起它的那一方）—— 与 `main` 选载体同一个纯函数、同一份环境，不另记一份。
/// 一次性 CLI 面没有这些环境 ⇒ 按被监护说（保守那一句）。
fn resident_now() -> bool {
    matches!(
        crate::wire::listen::mode_from(&|k| std::env::var(k).ok()),
        Ok(crate::wire::listen::Mode::Listen)
    )
}

/// 「这台退出时会发生什么」—— 一句话四档，判定只在这里。
/// 顺序承重：读不出来先说读不出来（不看套过缺省的 `killOnExit`）· 勾上 ⇒ 会结束 · 没勾 ⇒ 看是不是常驻。「无人监护」只许出现在常驻那一档。
/// 常驻那一档照 `on`：有 `idle` 那一条 ⇒ 说闲满最短那一段自己退（`{dur}`）；没有 ⇒ 说不会自己退。
fn said(r: &Read, resident: bool, on: &[life_core::Trigger]) -> String {
    let idle =
        life_core::Watch::new(on.to_vec()).soonest(life_core::Kind::Idle, life_core::Level::Exit);
    match r {
        Read::Unreadable(why) => copy_text("backendPolicy.exit.unreadable", &[("why", &why.said)]),
        _ if r.kill_on_exit() => copy_text("backendPolicy.exit.kills", &[]),
        _ if resident => match idle.map(|s| copy_core::format_elapsed(secs(s))) {
            Some(dur) => copy_text("backendPolicy.exit.unattended", &[("dur", &dur)]),
            None => copy_text("backendPolicy.exit.unattendedStays", &[]),
        },
        _ => copy_text("backendPolicy.exit.selfDies", &[]),
    }
}

/// 一次读数的线上形状与两条的入参住 cmd-wire（monitor 退出臂照同一份问、照同一份收）。
pub(crate) use cmd_wire::sessions::launch::exit_policy::{
    ExitPolicy, ExitPolicyReadReq, ExitPolicySetReq,
};

fn wire(r: &Read, path: Option<&Path>) -> ExitPolicy {
    wire_as(r, path, resident_now(), &on_now().triggers)
}

fn wire_as(r: &Read, path: Option<&Path>, resident: bool, on: &[life_core::Trigger]) -> ExitPolicy {
    let why = match r {
        Read::Unreadable(why) => Some(why),
        _ => None,
    };
    let (reason, detail) = crate::wire::detail::unreadable("exit-policy-read", why);
    ExitPolicy {
        state: r.state(),
        kill_on_exit: r.kill_on_exit(),
        reason,
        detail,
        path: path.map(|p| p.display().to_string()),
        said: said(r, resident, on),
    }
}

/// `exit-policy-read`：现读一次，原样报三态。**从不报错** —— 「读不出来」是一个状态，不是一次失败。
pub(crate) fn answer_read() -> ExitPolicy {
    let path = policy_path();
    wire(&read_now(), path.as_deref())
}

/// `exit-policy-set`：写 `killOnExit`，**写完再读一遍**，回读到的那份（回的是盘上的事实，不是「我以为写进去了」）。
pub(crate) fn answer_set(
    req: &ExitPolicySetReq,
    own: &Own,
) -> Result<ExitPolicy, crate::common::said::Said> {
    let path = policy_path().ok_or_else(|| {
        crate::common::said::Said::new("io_failed", copy_text("beExitPolicy.answerSet.noHome", &[]))
    })?;
    write_at(own, req.kill_on_exit).map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    Ok(wire(&read_at(&path), Some(&path)))
}

crate::wire::typed::codes! {
    /// `exit-policy-read` 没有别的码：「读不出来」是一个状态（`state: "unreadable"` ＋ `reason`），不是一次失败。
    pub enum ExitReadErr {}
}

/// `exit-policy-read`：读「退出行为」那个值（值住后端所在那台；同步文件 I/O ⇒ 阻塞档）。
pub struct ExitPolicyRead;

impl crate::wire::typed::Command for ExitPolicyRead {
    crate::wire::typed::by_call!(ExitPolicyReadReq);
    const TAKES_INPUT: bool = false;
    type Err = ExitReadErr;
}

impl crate::wire::typed::Handle for ExitPolicyRead {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: ExitPolicyReadReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<ExitPolicy, ExitReadErr> {
        Ok(answer_read())
    }
}

crate::wire::typed::codes! {
    /// `exit-policy-set` 的码：家目录说不出 · 写没成。
    pub enum ExitSetErr {
        IoFailed = "io_failed",
    }
}

/// `exit-policy-set`：写「退出行为」那个值，写完读回（写自家状态 ⇒ 只递写句柄）。
pub struct ExitPolicySetCmd;

impl crate::wire::typed::Command for ExitPolicySetCmd {
    crate::wire::typed::by_call!(ExitPolicySetReq);
    type Err = ExitSetErr;
}

impl crate::wire::typed::Handle for ExitPolicySetCmd {
    type Needs = crate::wire::typed::needs::Own;
    fn run(
        req: ExitPolicySetReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<ExitPolicy, ExitSetErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let own = &needs;

            answer_set(&req, own).map_err(|f| crate::wire::typed::of_fail(f, ExitSetErr::IoFailed))
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/launch/exit_policy_tests.rs"]
mod tests;
