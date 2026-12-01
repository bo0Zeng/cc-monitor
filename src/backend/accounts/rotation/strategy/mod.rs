//! 轮换策略的**沙箱**：Rhai，没有文件 · 网络 · 钟 · 随机数（没注册就没有；`no_time` 连取时间的函数都不编进来）；
//! `print` / `debug` 吞掉；不给模块解析器（`import` 不可用）；操作数 · 调用深度 · 表达式深度 · 字符串 · 数组 · 表都有上限，另按墙钟兜底。
//! 策略文件的读写在配置编辑层，`decide(pool)` 在 [`super::rules::code`]（它在这个沙箱上挂积木库 `lib`、按成员给操作数 [`budget`]）。
//! 引擎只一个、自己不设操作数上限：这一次的上限（[`call_in`] 交）· 开跑时刻 · 推演剩的时长（[`within_room`]）放在线程局部，
//! 进度回调 [`steps`] 每走一步比这三样。

use rhai::packages::{Package, StandardPackage};
use rhai::{Dynamic, Engine, EvalAltResult, Scope, AST};
use serde::Serialize;
use std::cell::Cell;

/// 一份操作数（一个成员的）：池子一判至多 [`budget`] 次操作（同样的输入在同一处停）。
pub(crate) const MAX_OPERATIONS: u64 = 200_000;

/// 池子一判的操作数至多按几个成员给。
pub(crate) const SHARES: usize = 5;

/// ★ 池子一判的操作数上限：一份 × min(成员数, [`SHARES`])（没有成员也给一份）。
pub(crate) fn budget(members: usize) -> u64 {
    MAX_OPERATIONS * members.clamp(1, SHARES) as u64
}
/// 墙钟兜底：一次调用至多跑多久（毫秒）。**主上限是操作数 · 调用深度 · 大小**（同样的输入停在同一处，跟机器忙不忙无关）；
/// 墙钟只兜那几样都没掐住的极端情形，放宽到秒级，免得机器一忙就判超时、换到兜底那份去挑号。真撞上了照超时办、带 `strategyError` 交出来。
/// 不是定时器：只在脚本每走一步时（`on_progress`）比一下，不让谁自己醒来。
const WALL_MS: u128 = 1_000;

thread_local! {
    /// 这一次调用从什么时候起（调用前设、调用后清）。
    static STARTED: Cell<Option<std::time::SystemTime>> = const { Cell::new(None) };
    /// 这一次调用到此用了几次操作（进度回调记）。
    static OPS: Cell<u64> = const { Cell::new(0) };
    /// 这一次调用至多几次操作（[`call_in`] 交；不经它调的照一份）。
    static LIMIT: Cell<u64> = const { Cell::new(MAX_OPERATIONS) };
    /// 这一趟推演最迟到几点（[`within_room`] 设；不在推演里 ⇒ 空）。
    static ROOM_END: Cell<Option<std::time::SystemTime>> = const { Cell::new(None) };
}

/// 不带 `lib` 的沙箱（`lib.rhai` 自己就在它里头编）。操作数不在引擎上设上限，由进度回调 [`steps`] 照这一次的上限比。
fn bare() -> Engine {
    let mut e = Engine::new_raw();
    e.register_global_module(StandardPackage::new().as_shared_module());
    // 运算符照普通函数调：快路不给错填位置（`1 / 0` 报不出第几行），慢路填。
    e.set_fast_operators(false);
    // 字符串 · 数组 · 表的上限 Rhai 按一个值里所有层加起来算（ctx 整个是一个值）：定在号到一两百个时 ctx 与策略照号摊平的表都放得下。
    e.set_max_call_levels(16)
        .set_max_expr_depths(64, 32)
        .set_max_string_size(65_536)
        .set_max_array_size(8_192)
        .set_max_map_size(8_192);
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});
    e.on_progress(steps);
    e
}

/// ★ 进度回调：这一次的操作数 · 墙钟 · 推演剩的时长，撞上哪样就交回哪样的记号、掐断。
pub(crate) fn steps(n: u64) -> Option<Dynamic> {
    over_ops(n).or_else(|| {
        let now = crate::common::time::now();
        let late = STARTED.with(|d| {
            d.get().is_some_and(|t| {
                now.duration_since(t)
                    .is_ok_and(|e| e.as_millis() >= WALL_MS)
            })
        });
        if late {
            return Some(Dynamic::from(WALL_TAG));
        }
        ROOM_END
            .with(Cell::get)
            .is_some_and(|end| now >= end)
            .then(|| Dynamic::from(ROOM_TAG))
    })
}

/// 进度回调只比操作数的那一半（判据里不按墙钟掐的沙箱挂它）：记下用了几次，过了这一次的上限 ⇒ 掐断。
pub(crate) fn over_ops(n: u64) -> Option<Dynamic> {
    OPS.with(|c| c.set(n));
    (n > LIMIT.with(Cell::get)).then(|| Dynamic::from(OPS_TAG))
}

/// 在推演剩的时长 `room` 里跑 `f`：其间每次调用的进度回调都比「这一趟最迟到几点」，到了就掐断、报超时。
/// 套在外层的推演期限更早 ⇒ 照外层的（取早的那个）。
pub(crate) fn within_room<T>(room: std::time::Duration, f: impl FnOnce() -> T) -> T {
    let end = crate::common::time::now().checked_add(room);
    let outer = ROOM_END.with(Cell::get);
    let _back = swap(
        &ROOM_END,
        match (outer, end) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        },
    );
    f()
}

/// 线程局部的一格换成新值，离开作用域时（连 panic 展开）换回原值。
struct Swapped<T: Copy + 'static>(&'static std::thread::LocalKey<Cell<T>>, T);

impl<T: Copy + 'static> Drop for Swapped<T> {
    fn drop(&mut self) {
        let v = self.1;
        self.0.with(|c| c.set(v));
    }
}

fn swap<T: Copy + 'static>(key: &'static std::thread::LocalKey<Cell<T>>, v: T) -> Swapped<T> {
    Swapped(key, key.with(|c| c.replace(v)))
}

/// 掐断时进度回调交回的记号（认它就知道是哪一样到了，不是脚本自己 `throw`）：墙钟 · 操作数 · 推演剩的时长。
const WALL_TAG: &str = "@wall";
const OPS_TAG: &str = "@ops";
const ROOM_TAG: &str = "@room";

/// 一个新的、照同样上限挂好的沙箱（第五版在它上面挂自己的积木库）。
pub(crate) fn fresh_engine() -> Engine {
    bare()
}

/// 在给定的沙箱里调，这一次至多 `ops` 次操作；交回结果与用了几次操作。
pub(crate) fn call_in(
    e: &Engine,
    ast: &AST,
    name: &str,
    args: impl rhai::FuncArgs,
    ops: u64,
) -> (Result<Dynamic, Box<EvalAltResult>>, u64) {
    let _started = swap(&STARTED, Some(crate::common::time::now()));
    let _ops = swap(&OPS, 0);
    let _limit = swap(&LIMIT, ops);
    let r = e.call_fn_with_options::<Dynamic>(
        rhai::CallFnOptions::new().eval_ast(false),
        &mut Scope::new(),
        ast,
        name,
        args,
    );
    let used = OPS.with(Cell::get);
    (r, used)
}

/// 一次调用为什么没成。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "StrategyFailKind",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub enum FailKind {
    /// 编不过 · 跑出错（`line` 是第几行）。
    Failed,
    /// 操作数超了 · 墙钟到了。
    Timeout,
    /// 回的形状不对。
    BadShape,
    /// 会话用的那份策略文件此刻没读到（文件没了 · 太大）。
    Gone,
}

/// 出错是哪一种常见的（提示照它挑说法；原话另进复制详情）。从 Rhai 的错归过来，归不进的 ⇒ `Other`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailWhy {
    /// 除以 0 · 对 0 取余。
    DivZero,
    /// 调了没有的函数。
    NoFn,
    /// 类型对不上（含运算符两边的类型没有这种算法）。
    Type,
    /// 撞上沙箱的上限（操作数 · 调用深度 · 大小）。
    Limit,
    /// 墙钟到了 · 推演的累计耗时用完。
    Timeout,
    /// 下标越界。
    Index,
    /// 文件没了 · 太大，读不到。
    Gone,
    /// 策略用的是旧的 ctx 写法（`w5h` · `w7d`）：要照新版重写。
    OldCtx,
    /// 其余（编不过 · 回的形状不对 · `throw` …）。
    Other,
}

/// 一次调用没成：哪一种 · 第几行（说得出才有）· 原话（英文诊断，不进文案表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "StrategyFail",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")
    )
)]
pub struct Fail {
    pub kind: FailKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub col: Option<usize>,
    pub msg: String,
    /// 是哪一种常见的错（只在后端拼提示用，不上线）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub why: FailWhy,
}

impl Fail {
    pub(crate) fn shape(msg: impl Into<String>) -> Self {
        Self {
            kind: FailKind::BadShape,
            line: None,
            col: None,
            msg: msg.into(),
            why: FailWhy::Other,
        }
    }

    /// 跑出来的错：超操作数 / 墙钟 ⇒ 超时（带出处）；其余 ⇒ 出错（带行）。
    /// 行与哪一种都照最里头那一层：Rhai 把函数里出的错一层层包成「调用某函数时出错」，外层的位置是调用处（`decide` 那一层是空的）。
    pub(crate) fn of_eval(e: &EvalAltResult) -> Self {
        let mut inner = e;
        while let EvalAltResult::ErrorInFunctionCall(_, _, x, _) = inner {
            inner = x;
        }
        let pos = if inner.position().is_none() {
            e.position()
        } else {
            inner.position()
        };
        let tag = match inner {
            EvalAltResult::ErrorTerminated(v, _) => v.clone().into_string().ok(),
            _ => None,
        };
        let (kind, why, msg) = match tag.as_deref() {
            Some(WALL_TAG) => (
                FailKind::Timeout,
                FailWhy::Timeout,
                format!("wall clock over {WALL_MS} ms (the machine was too busy or the script too slow)"),
            ),
            Some(ROOM_TAG) => (
                FailKind::Timeout,
                FailWhy::Timeout,
                "strategy ran past the time left in this simulation".to_string(),
            ),
            // 操作数用完：停在哪一步跟这一行写了什么无关，不报行。
            Some(OPS_TAG) => {
                return Self {
                    kind: FailKind::Timeout,
                    line: None,
                    col: None,
                    msg: "too many operations in this call".to_string(),
                    why: FailWhy::Limit,
                }
            }
            _ => (FailKind::Failed, why_of(inner), e.to_string()),
        };
        Self {
            kind,
            line: pos.line(),
            col: pos.position(),
            msg,
            why,
        }
    }
}

/// Rhai 的错 ⇒ 常见的哪一种。运算符两边的类型没有这种算法，Rhai 报成「找不到函数 `-`(…)」⇒ 算类型不对。
fn why_of(e: &EvalAltResult) -> FailWhy {
    use EvalAltResult as E;
    match e {
        E::ErrorArithmetic(m, _) if m.contains("by zero") => FailWhy::DivZero,
        E::ErrorFunctionNotFound(sig, _) => {
            let name = sig.split([' ', '(']).next().unwrap_or_default();
            if !name.is_empty() && !name.chars().any(|c| c.is_alphanumeric() || c == '_') {
                FailWhy::Type
            } else {
                FailWhy::NoFn
            }
        }
        E::ErrorMismatchDataType(..)
        | E::ErrorMismatchOutputType(..)
        | E::ErrorIndexingType(..)
        | E::ErrorFor(..) => FailWhy::Type,
        E::ErrorArrayBounds(..) | E::ErrorStringBounds(..) | E::ErrorBitFieldBounds(..) => {
            FailWhy::Index
        }
        E::ErrorTooManyOperations(_) | E::ErrorStackOverflow(_) | E::ErrorDataTooLarge(..) => {
            FailWhy::Limit
        }
        _ => FailWhy::Other,
    }
}
