//! 策略的代码：编一次 · 在沙箱里调 `decide(pool)`（挂着只读的积木库 `lib`，`src/shared/accounts/rotation/lib.rhai`）· 回值照形状收 · 一趟推演的总时限。
//! 文件的格式（说明 · 头 · 只重写头）归配置编辑层；这里只认代码。

use super::decide::{Strategy, Verdict, WakeWhen};
use super::Pool;
use crate::accounts::rotation::strategy::{Fail, FailKind};
use rhai::{Dynamic, Map, AST};

/// 编好的代码（要有 `fn decide(pool)`）。
pub struct Code {
    pub(crate) ast: AST,
}

pub(crate) fn fail(kind: FailKind, line: Option<usize>, msg: impl Into<String>) -> Fail {
    Fail {
        why: if kind == FailKind::Timeout {
            crate::accounts::rotation::strategy::FailWhy::Timeout
        } else {
            crate::accounts::rotation::strategy::FailWhy::Other
        },
        kind,
        line,
        col: None,
        msg: msg.into(),
    }
}

/// 更旧的写法里两窗的键（每号一张 `windows` 表以前：`a.used.w5h` · `lib::used_of(a, "w5h", now)` …）。
const OLD_KEYS: [&str; 2] = ["w5h", "w7d"];

/// 策略是旧写法（单会话的 `decide(ctx)` 只交 `order` · 更旧的 `w5h` / `w7d`）：照它判不出整池的分号，当编不过、走兜底、
/// 不认它的内容；照新版重写（码「旧写法 · 需重写」）。
pub(crate) fn old_ctx(line: Option<usize>) -> Fail {
    Fail {
        why: crate::accounts::rotation::strategy::FailWhy::OldCtx,
        ..fail(
            FailKind::Failed,
            line,
            "the strategy is written the old way (a per-session `decide(ctx)` returning `order`, or `w5h` / `w7d` keys); a strategy now has `fn decide(pool)` returning `plan` for every session; rewrite it with --rotation-strategy-rewrite",
        )
    }
}

/// 代码里（注释不算）第一处旧的 ctx 写法在第几行（[`OLD_KEYS`] 当一个完整的词出现）；没有 ⇒ 空。
fn old_ctx_line(code: &str) -> Option<usize> {
    let b = code.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let (mut i, mut line) = (0usize, 1usize);
    while i < b.len() {
        match b[i] {
            b'\n' => line += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    line += usize::from(b[i] == b'\n');
                    i += 1;
                }
                i += 2;
                continue;
            }
            _ => {
                let hit = OLD_KEYS.iter().any(|k| {
                    b[i..].starts_with(k.as_bytes())
                        && (i == 0 || !word(b[i - 1]))
                        && b.get(i + k.len()).is_none_or(|c| !word(*c))
                });
                if hit {
                    return Some(line);
                }
            }
        }
        i += 1;
    }
    None
}

/// ★ 编一份代码：`code` 前面已垫好空行（报第几行时与文件对得上）。用的是旧的 ctx 写法 ⇒ [`old_ctx`]。
pub(crate) fn compile(code: &str) -> Result<Code, Fail> {
    if let Some(line) = old_ctx_line(code) {
        return Err(old_ctx(Some(line)));
    }
    let e = engine().map_err(|m| fail(FailKind::Failed, None, m))?;
    let ast = e.compile(code).map_err(|x| {
        let p = x.position();
        fail(FailKind::Failed, p.line(), x.to_string())
    })?;
    if !ast
        .iter_functions()
        .any(|f| f.name == "decide" && f.params.len() == 1)
    {
        return Err(fail(
            FailKind::BadShape,
            None,
            "the code has no `fn decide(pool)`",
        ));
    }
    Ok(Code { ast })
}

/// 进程里至多缓存几份编好的代码（满了淘汰最久没用的那一份）。
const CACHED: usize = 32;

/// [`Kept`] 锁里那一份：此刻的用次计数（只增）· 每份（版本, 上回用到时的计数, 值）。
type KeptRows<V> = (u64, Vec<(String, u64, V)>);

/// 按版本记的一小份缓存：锁里只查与记，做出值（编译）在锁外；满了只淘汰最久没用的那一份（命中也算用过）。
pub(crate) struct Kept<V> {
    cap: usize,
    rows: std::sync::Mutex<KeptRows<V>>,
}

impl<V: Clone> Kept<V> {
    pub(crate) const fn new(cap: usize) -> Self {
        Self {
            cap,
            rows: std::sync::Mutex::new((0, Vec::new())),
        }
    }

    /// `rev` 那一份：有 ⇒ 它；没有 ⇒ 放锁 `make`，再拿锁记下（同时有别的一路先记下了同一版 ⇒ 交先记下的那一份）。
    pub(crate) fn get_or(&self, rev: &str, make: impl FnOnce() -> V) -> V {
        if let Some(v) = self.hit(rev) {
            return v;
        }
        let v = make();
        let mut g = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        let (tick, rows) = &mut *g;
        *tick += 1;
        if let Some(r) = rows.iter_mut().find(|r| r.0 == rev) {
            r.1 = *tick;
            return r.2.clone();
        }
        if rows.len() >= self.cap.max(1) {
            if let Some(i) = rows
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| r.1)
                .map(|(i, _)| i)
            {
                rows.swap_remove(i);
            }
        }
        rows.push((rev.to_string(), *tick, v.clone()));
        v
    }

    fn hit(&self, rev: &str) -> Option<V> {
        let mut g = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        let (tick, rows) = &mut *g;
        *tick += 1;
        let r = rows.iter_mut().find(|r| r.0 == rev)?;
        r.1 = *tick;
        Some(r.2.clone())
    }
}

/// ★ 副本的代码按版本编一次、之后照缓存（同一个版本 ⇒ 同一份文件 ⇒ 同一段代码）。
pub(crate) fn cached(rev: &str, code: &str) -> Result<std::sync::Arc<Code>, Fail> {
    static KEPT: Kept<Result<std::sync::Arc<Code>, Fail>> = Kept::new(CACHED);
    KEPT.get_or(rev, || compile(code).map(std::sync::Arc::new))
}

/// 积木库的源码（随包、只读）。
pub(crate) const LIB_SOURCE: &str = include_str!("../../../../shared/accounts/rotation/lib.rhai");

/// 挂好积木库 `lib` 的那一个沙箱（进程里一份）。
pub(crate) fn engine() -> Result<&'static rhai::Engine, String> {
    static E: std::sync::OnceLock<Result<rhai::Engine, String>> = std::sync::OnceLock::new();
    E.get_or_init(|| with_lib(crate::accounts::rotation::strategy::fresh_engine()))
        .as_ref()
        .map_err(Clone::clone)
}

/// 在沙箱 `e` 上挂积木库 `lib`（[`engine`] 那一份就是 [`fresh_engine`](crate::accounts::rotation::strategy::fresh_engine) 挂上它）。
pub(crate) fn with_lib(e: rhai::Engine) -> Result<rhai::Engine, String> {
    with_lib_from(e, LIB_SOURCE)
}

/// 同 [`with_lib`]，积木库照给的原文编（判据量积木库时用）。
pub(crate) fn with_lib_from(mut e: rhai::Engine, source: &str) -> Result<rhai::Engine, String> {
    let ast = e.compile(source).map_err(|x| x.to_string())?;
    let mut m =
        rhai::Module::eval_ast_as_new(rhai::Scope::new(), &ast, &e).map_err(|x| x.to_string())?;
    super::rollout::install(&mut m);
    e.register_static_module("lib", m.into());
    Ok(e)
}

/// ctx 的 `session`：本会话量出来的，量不到的格是 `()`；`bins` 恒是 36 格（旧的在前）；`cached` ＝ `#{号: #{until, tokens}}`。
fn session_dynamic(me: &super::decide::Me) -> Dynamic {
    let int = |x: u64| Dynamic::from(i64::try_from(x).unwrap_or(i64::MAX));
    let opt = |v: Option<u64>| v.map_or(Dynamic::UNIT, int);
    let optf = |v: Option<f64>| v.map_or(Dynamic::UNIT, Dynamic::from);
    let mut cached = Map::new();
    for c in &me.cached {
        let mut x = Map::new();
        x.insert("until".into(), int(c.until));
        x.insert("tokens".into(), int(c.tokens));
        cached.insert(c.account.as_str().into(), Dynamic::from(x));
    }
    let mut m = Map::new();
    m.insert("pace".into(), optf(me.pace));
    m.insert("paceShort".into(), optf(me.pace_short));
    m.insert("inflight".into(), optf(me.inflight));
    let bins: rhai::Array = (0..crate::accounts::quota::spend::BINS)
        .map(|i| optf(me.bins.get(i).copied().flatten()))
        .collect();
    m.insert("bins".into(), Dynamic::from(bins));
    m.insert("spread".into(), optf(me.spread));
    m.insert("context".into(), opt(me.context));
    m.insert("writeExtra".into(), optf(me.write_extra));
    m.insert("ttl".into(), opt(me.ttl));
    m.insert("grow".into(), optf(me.grow));
    m.insert("cached".into(), Dynamic::from(cached));
    Dynamic::from(m)
}

fn num(d: &Dynamic) -> Option<f64> {
    d.as_float()
        .ok()
        .or_else(|| d.as_int().ok().map(|i| i as f64))
}

fn time(d: Option<&Dynamic>, what: &str) -> Result<Option<u64>, Fail> {
    match d {
        None => Ok(None),
        Some(x) if x.is_unit() => Ok(None),
        Some(x) => x
            .as_int()
            .ok()
            .and_then(|n| u64::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| {
                fail(
                    FailKind::BadShape,
                    None,
                    format!("{what} must be an integer time"),
                )
            }),
    }
}

fn int(x: u64) -> Dynamic {
    Dynamic::from(i64::try_from(x).unwrap_or(i64::MAX))
}

fn strs(v: &[String]) -> Dynamic {
    Dynamic::from(
        v.iter()
            .map(|a| Dynamic::from(a.clone()))
            .collect::<rhai::Array>(),
    )
}

/// 池里的一个号（只交池子那一家的号；`pos` 是在本家号里的第几个）：每窗是此刻的样子（用量已重置的算 0、重置时刻过了的不给）。
fn acct_dynamic(a: &super::Acct, pos: usize, t: u64) -> Dynamic {
    let opt = |v: Option<u64>| v.map_or(Dynamic::UNIT, int);
    let optf = |v: Option<f64>| v.map_or(Dynamic::UNIT, Dynamic::from);
    let mut m = Map::new();
    m.insert("id".into(), a.id.clone().into());
    m.insert("pos".into(), Dynamic::from(pos as i64));
    m.insert("kind".into(), (if a.api { "api" } else { "sub" }).into());
    m.insert("known".into(), a.known().into());
    m.insert("sendable".into(), super::standing::sendable(a, t).into());
    m.insert(
        "refusedUntil".into(),
        opt(a.refused_until.filter(|u| *u > t)),
    );
    m.insert(
        "weeklyLeftAtReset".into(),
        Dynamic::from(
            a.past
                .weekly_left_at_reset
                .iter()
                .map(|x| Dynamic::from(*x))
                .collect::<rhai::Array>(),
        ),
    );
    let mut windows = Map::new();
    for (k, w) in &a.windows {
        let mut x = Map::new();
        let open = w.state == super::WinState::Open;
        x.insert(
            "state".into(),
            (if open { "open" } else { "closed" }).into(),
        );
        x.insert(
            "used".into(),
            Dynamic::from(super::standing::used_now(w, t)),
        );
        x.insert("resets".into(), opt(w.resets.filter(|r| *r > t)));
        x.insert("rate".into(), optf(w.rate));
        x.insert("tokensPerPct".into(), opt(w.per_pct));
        x.insert("span".into(), int(w.span));
        x.insert("away".into(), optf(w.away));
        x.insert("seen".into(), opt(w.seen));
        x.insert("stale".into(), Dynamic::from(w.stale));
        if k == super::FIVE_H {
            let mut grid = Map::new();
            grid.insert(
                "step".into(),
                Dynamic::from(crate::accounts::quota::ledger::GRID_STEP as i64),
            );
            grid.insert(
                "up".into(),
                a.past.grid_up.map_or(Dynamic::UNIT, Dynamic::from),
            );
            x.insert("windowGrid".into(), Dynamic::from(grid));
        }
        windows.insert(k.as_str().into(), Dynamic::from(x));
    }
    m.insert("windows".into(), Dynamic::from(windows));
    Dynamic::from(m)
}

/// ★ 交给策略的整池（`decide(pool)` 的那一个参数，形状见 `SKILL.md` 那一份进出）：
/// `#{now, clock, settings, memo, accounts: [号], sessions: [#{sid, start, current, since, lastVoluntary, pinned, temp, off, once, tried,
/// pace, paceShort, inflight, bins, spread, context, writeExtra, ttl, grow, cached, caps}]}`；`caps` ＝ `#{号: #{窗口键: 此刻的上限}}`
/// （[`super::caps_now`]：设置里没设的窗不列；设了分段、此刻落在空档的窗是 `()`）。
pub(crate) fn pool_dynamic(p: &Pool) -> Dynamic {
    let json = |v: &serde_json::Value| rhai::serde::to_dynamic(v).unwrap_or(Dynamic::UNIT);
    let mut m = Map::new();
    m.insert("now".into(), int(p.now));
    m.insert("clock".into(), Dynamic::from(i64::from(p.clock)));
    m.insert("settings".into(), json(&p.settings));
    m.insert("memo".into(), p.memo.as_ref().map_or(Dynamic::UNIT, json));
    let accounts: rhai::Array = super::decide::mine(&p.accounts, &p.agent)
        .enumerate()
        .map(|(pos, a)| acct_dynamic(a, pos, p.now))
        .collect();
    m.insert("accounts".into(), Dynamic::from(accounts));
    let sessions: rhai::Array = p
        .members
        .iter()
        .map(|s| {
            let mut x = session_dynamic(&s.me).try_cast::<Map>().unwrap_or_default();
            x.insert("sid".into(), s.sid.clone().into());
            x.insert("start".into(), s.start.clone().into());
            x.insert("current".into(), s.current.clone().into());
            x.insert("since".into(), int(s.since));
            x.insert(
                "lastVoluntary".into(),
                s.last_voluntary.map_or(Dynamic::UNIT, int),
            );
            x.insert("pinned".into(), s.pinned().into());
            x.insert(
                "keep".into(),
                super::decide::keeps(s, &p.agent, &p.accounts, p.now).into(),
            );
            x.insert("temp".into(), strs(&s.temp));
            x.insert("off".into(), strs(&s.off));
            x.insert("once".into(), s.once.into());
            x.insert("tried".into(), strs(&s.tried));
            let caps: Map = super::decide::mine(&p.accounts, &p.agent)
                .filter_map(|a| {
                    let c = super::caps_now(&p.settings, &s.start, &a.id, p.clock);
                    (!c.is_empty()).then(|| {
                        let w: Map = c
                            .into_iter()
                            .map(|(k, v)| (k.into(), v.map_or(Dynamic::UNIT, Dynamic::from)))
                            .collect();
                        (a.id.as_str().into(), Dynamic::from(w))
                    })
                })
                .collect();
            x.insert("caps".into(), Dynamic::from(caps));
            Dynamic::from(x)
        })
        .collect();
    m.insert("sessions".into(), Dynamic::from(sessions));
    Dynamic::from(m)
}

/// 一个理由的最长字数（策略自己写的那一句）。
const TEXT_MAX: usize = 80;

/// 一个理由：`#{code, …数}`（积木交的那一形）或 `#{code: "text", text}`（策略自己写的一句，至多 [`TEXT_MAX`] 字）。
fn reason(v: Dynamic, what: &str) -> Result<serde_json::Value, Fail> {
    let bad = |m: String| fail(FailKind::BadShape, None, m);
    let m = v
        .try_cast::<Map>()
        .ok_or_else(|| bad(format!("{what} must be a map #{{code, …}}")))?;
    let code = m
        .get("code")
        .and_then(|c| c.clone().into_string().ok())
        .ok_or_else(|| bad(format!("{what}.code must be a string")))?;
    if code == "text" {
        let text = m
            .get("text")
            .and_then(|c| c.clone().into_string().ok())
            .ok_or_else(|| bad(format!("{what}.text must be a string")))?;
        if text.chars().count() > TEXT_MAX {
            return Err(bad(format!(
                "{what}.text is longer than {TEXT_MAX} characters"
            )));
        }
    }
    rhai::serde::from_dynamic(&Dynamic::from(m)).map_err(|e| bad(format!("{what}: {e}")))
}

/// 一串号名（`plan[sid]` · `guest`）。
fn ids(v: Dynamic, what: &str) -> Result<Vec<String>, Fail> {
    let bad = || {
        fail(
            FailKind::BadShape,
            None,
            format!("{what} must list account ids"),
        )
    };
    v.try_cast::<rhai::Array>()
        .ok_or_else(bad)?
        .into_iter()
        .map(|a| a.into_string().map_err(|_| bad()))
        .collect()
}

/// ★ 交回照形状收：`#{plan: #{sid: [号]}, guest?: [号], why?: #{sid: 理由}, note?: #{号: 理由}, hold_until?: #{sid: 时刻},
/// wake?: #{at?, when?: [#{acct, w, used_at_least}]}, memo?}`；形状不对 ⇒ 说哪一格。
/// 只交 `order`、没有 `plan` ⇒ 旧写法（[`old_ctx`]），走兜底、不认它的内容。
fn shape(v: Dynamic) -> Result<Verdict, Fail> {
    let bad = |m: &str| fail(FailKind::BadShape, None, m.to_string());
    let top = v
        .try_cast::<Map>()
        .ok_or_else(|| bad("decide(pool) must return a map"))?;
    if !top.contains_key("plan") && top.contains_key("order") {
        return Err(old_ctx(None));
    }
    let map = |k: &str| -> Result<Map, Fail> {
        match top.get(k).filter(|x| !x.is_unit()) {
            None => Ok(Map::new()),
            Some(x) => x
                .clone()
                .try_cast::<Map>()
                .ok_or_else(|| bad(&format!("{k} must be a map"))),
        }
    };
    let mut out = Verdict::default();
    let plan = top
        .get("plan")
        .filter(|x| !x.is_unit())
        .ok_or_else(|| bad("plan is missing"))?;
    let plan = plan
        .clone()
        .try_cast::<Map>()
        .ok_or_else(|| bad("plan must map each session id to an array"))?;
    for (sid, o) in plan {
        out.plan
            .insert(sid.to_string(), ids(o, &format!("plan.{sid}"))?);
    }
    if let Some(g) = top.get("guest").filter(|x| !x.is_unit()) {
        out.guest = ids(g.clone(), "guest")?;
    }
    for (sid, w) in map("why")? {
        out.why
            .insert(sid.to_string(), reason(w, &format!("why.{sid}"))?);
    }
    for (a, w) in map("note")? {
        out.note
            .insert(a.to_string(), reason(w, &format!("note.{a}"))?);
    }
    for (sid, h) in map("hold_until")? {
        if let Some(t) = time(Some(&h), "hold_until")? {
            out.hold_until.insert(sid.to_string(), t);
        }
    }
    if let Some(w) = top.get("wake").filter(|w| !w.is_unit()) {
        let w = w
            .clone()
            .try_cast::<Map>()
            .ok_or_else(|| bad("wake must be a map"))?;
        out.wake_at = time(w.get("at"), "wake.at")?;
        if let Some(list) = w.get("when").filter(|x| !x.is_unit()) {
            let list = list
                .clone()
                .try_cast::<rhai::Array>()
                .ok_or_else(|| bad("wake.when must be an array"))?;
            for x in list {
                let m = x
                    .try_cast::<Map>()
                    .ok_or_else(|| bad("each wake.when must be a map"))?;
                let acct = m
                    .get("acct")
                    .and_then(|a| a.clone().into_string().ok())
                    .ok_or_else(|| bad("wake.when.acct"))?;
                let w = m
                    .get("w")
                    .and_then(|a| a.clone().into_string().ok())
                    .ok_or_else(|| bad("wake.when.w must be a window key"))?;
                // 认这号有的任一窗口键（`5h` · `7d` · `30d` …）；这号没有的那一窗读数恒 0，约了也叫不醒。
                if crate::common::time::key_secs(&w).is_none() {
                    return Err(bad("wake.when.w must be a window key such as \"5h\""));
                }
                let n = m
                    .get("used_at_least")
                    .and_then(num)
                    .ok_or_else(|| bad("wake.when.used_at_least"))?;
                out.wake_when.push(WakeWhen {
                    acct,
                    w,
                    used_at_least: n,
                });
            }
        }
    }
    if let Some(m) = top.get("memo").filter(|m| !m.is_unit()) {
        out.memo = Some(rhai::serde::from_dynamic(m).map_err(|e| bad(&e.to_string()))?);
    }
    Ok(out)
}

impl Code {
    /// 在给定的沙箱里判，这一判的操作数照成员数给（[`budget`](crate::accounts::rotation::strategy::budget)）；交回结论与用了几次操作。
    pub(crate) fn decide_counted(
        &self,
        e: &rhai::Engine,
        pool: &Pool,
    ) -> (Result<Verdict, Fail>, u64) {
        let (r, ops) = crate::accounts::rotation::strategy::call_in(
            e,
            &self.ast,
            "decide",
            (pool_dynamic(pool),),
            crate::accounts::rotation::strategy::budget(pool.members.len()),
        );
        (r.map_err(|x| Fail::of_eval(&x)).and_then(shape), ops)
    }

    /// 在给定的沙箱里判。
    pub(crate) fn decide_in(&self, e: &rhai::Engine, pool: &Pool) -> Result<Verdict, Fail> {
        self.decide_counted(e, pool).0
    }

    /// 在进程里那一个沙箱上判（[`engine`]）。
    pub(crate) fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        let e = engine().map_err(|m| fail(FailKind::Failed, None, m))?;
        self.decide_in(e, pool)
    }
}

/// 一趟推演里给策略的总耗时：一趟至多调 200 次，单次的墙钟兜底是秒级，不另限就可能拖到几十秒。用完 ⇒ 推演停在那里。
/// 只是累计耗时的一把尺子（每调一次策略前后读一次钟、加起来比；一次调用当中由沙箱的进度回调照剩的时长掐，
/// `strategy::within_room`），不等、不睡、不让谁醒来。登记在零定时器的期限表里。
#[expect(
    clippy::disallowed_methods,
    reason = "一趟推演里给策略的总耗时（`rules::code::SIMULATE_BUDGET`）：每调一次策略前后读一次钟、把耗时加起来跟它比，到了就不再调、推演停在那里"
)]
pub(crate) const SIMULATE_BUDGET: std::time::Duration = std::time::Duration::from_millis(500);

/// 给一趟推演用的策略：累计耗时到了总时长（[`SIMULATE_BUDGET`]）就不再调、报超时；每调一次只给剩的那一截，一次调用里就掐。
pub struct Budgeted<'a> {
    inner: &'a dyn Strategy,
    total: std::time::Duration,
    spent: std::cell::Cell<std::time::Duration>,
}

impl<'a> Budgeted<'a> {
    pub fn new(inner: &'a dyn Strategy) -> Self {
        Self::within(inner, SIMULATE_BUDGET)
    }

    /// 总时长照给的（判据交短的）。
    pub(crate) fn within(inner: &'a dyn Strategy, total: std::time::Duration) -> Self {
        Self {
            inner,
            total,
            spent: std::cell::Cell::new(std::time::Duration::ZERO),
        }
    }
}

impl Strategy for Budgeted<'_> {
    fn decide(&self, pool: &Pool) -> Result<Verdict, Fail> {
        if self.exhausted() {
            return Err(fail(
                FailKind::Timeout,
                None,
                format!(
                    "strategy ran past {} ms in this simulation",
                    self.total.as_millis()
                ),
            ));
        }
        let t0 = crate::common::time::now();
        let r =
            crate::accounts::rotation::strategy::within_room(self.total - self.spent.get(), || {
                self.inner.decide(pool)
            });
        let took = crate::common::time::now()
            .duration_since(t0)
            .unwrap_or_default();
        self.spent.set(self.spent.get() + took);
        r
    }

    fn time_varying(&self) -> bool {
        self.inner.time_varying()
    }

    fn exhausted(&self) -> bool {
        self.spent.get() >= self.total
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/code_tests.rs"]
mod tests;
