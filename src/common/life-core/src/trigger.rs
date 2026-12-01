//! 收场的分级与触发：一份写法、一处解析、一种判法。接的一方喂样本、照判出的那一级自己动手。

use std::fmt;
use std::time::Duration;

/// 收场的五级，从轻到重；每一级含前面各级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// 拒新活
    Refuse,
    /// 停手上最新的一份（还撞就再停下一份）
    Shed,
    /// 停全部、退
    Exit,
    /// 退并清产物
    Clear,
    /// 退并清根
    Wipe,
}

impl Level {
    pub const ALL: &'static [Level] = &[
        Level::Refuse,
        Level::Shed,
        Level::Exit,
        Level::Clear,
        Level::Wipe,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Level::Refuse => "refuse",
            Level::Shed => "shed",
            Level::Exit => "exit",
            Level::Clear => "clear",
            Level::Wipe => "wipe",
        }
    }

    pub fn from_name(s: &str) -> Option<Level> {
        Level::ALL.iter().copied().find(|l| l.name() == s)
    }
}

/// 触发的种类（也是帧上「撞的是哪一条」的值域）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Kind {
    /// 闲了多久（秒）
    Idle,
    /// 连接断了多久（秒）：节点记的断了那一刻起算
    Lost,
    /// 账号线程数
    Threads,
    /// 我们名下进程数
    Procs,
    /// 可用内存（MiB）
    Mem,
    /// 内存压力（%）
    Psi,
    /// 根所在盘剩（MiB）
    Disk,
    /// io 压力（%）
    Io,
}

impl Kind {
    pub const ALL: &'static [Kind] = &[
        Kind::Idle,
        Kind::Lost,
        Kind::Threads,
        Kind::Procs,
        Kind::Mem,
        Kind::Psi,
        Kind::Disk,
        Kind::Io,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Idle => "idle",
            Kind::Lost => "lost",
            Kind::Threads => "threads",
            Kind::Procs => "procs",
            Kind::Mem => "mem",
            Kind::Psi => "psi",
            Kind::Disk => "disk",
            Kind::Io => "io",
        }
    }

    pub fn from_name(s: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.name() == s)
    }

    /// 是一段持续的时长（`idle` · `lost`）：带单位、只问够没够、到点只能退或清、一回成立就算。
    pub fn is_span(self) -> bool {
        matches!(self, Kind::Idle | Kind::Lost)
    }

    /// 量不到时当不当成立：线程 · 进程数当成立（最紧），别的不当。
    fn unknown_hits(self) -> bool {
        matches!(self, Kind::Threads | Kind::Procs)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Ge,
    Gt,
    Lt,
    Le,
}

impl Op {
    /// 写法里的那个比较号。
    pub fn text(self) -> &'static str {
        match self {
            Op::Ge => ">=",
            Op::Gt => ">",
            Op::Lt => "<",
            Op::Le => "<=",
        }
    }
    fn holds(self, v: f64, at: f64) -> bool {
        match self {
            Op::Ge => v >= at,
            Op::Gt => v > at,
            Op::Lt => v < at,
            Op::Le => v <= at,
        }
    }
}

/// 阈值：样本的单位（idle 秒 · mem disk MiB · psi io % · threads procs 个）；`BelowNproc(n)` ＝ RLIMIT_NPROC 软限 − n。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum At {
    Num(f64),
    BelowNproc(u64),
}

/// 一条触发。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    pub kind: Kind,
    pub op: Op,
    pub at: At,
    pub level: Level,
}

impl Trigger {
    /// 这一条的阈值折成样本的单位；`BelowNproc` 而 RLIMIT_NPROC 量不到 ⇒ 0（最紧）。
    pub fn threshold(&self, s: &Sample) -> f64 {
        match self.at {
            At::Num(n) => n,
            At::BelowNproc(m) => s.nproc.unwrap_or(0).saturating_sub(m) as f64,
        }
    }

    /// 此刻成不成立。
    pub fn holds(&self, s: &Sample) -> bool {
        match s.get(self.kind) {
            Some(v) => self.op.holds(v, self.threshold(s)),
            None => self.kind.unknown_hits(),
        }
    }
}

impl fmt::Display for Trigger {
    /// 写回成写法（`threads>=nproc-80:shed`）。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind, self.op.text())?;
        match (self.kind, self.at) {
            (_, At::BelowNproc(m)) => write!(f, "nproc-{m}")?,
            (Kind::Idle | Kind::Lost, At::Num(n)) => write!(f, "{n}s")?,
            (Kind::Mem | Kind::Disk, At::Num(n)) => write!(f, "{}", n / MIB_PER_G)?,
            (_, At::Num(n)) => write!(f, "{n}")?,
        }
        write!(f, ":{}", self.level.name())
    }
}

const MIB_PER_G: f64 = 1024.0;

/// 写法里的一项：一条触发，或去掉一个种类（`<种类>:off`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item {
    On(Trigger),
    Off(Kind),
}

/// 写法哪一条写错了：第几条（从 1 数）· 那一条原样 · 错在哪。句子由用的一方照它造（核心只交类型）。
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub index: usize,
    pub item: String,
    pub why: Bad,
}

/// 一条写法错在哪（带着写错的那一截）。
#[derive(Debug, Clone, PartialEq)]
pub enum Bad {
    /// 不是 `<种类><比较><阈值>:<级>` 也不是 `<种类>:off`
    Shape,
    /// 认不得的种类
    Kind(String),
    /// 认不得的级
    Level(String),
    /// 缺比较（`>=` `>` `<` `<=`）
    NoOp,
    /// 阈值不是非负数
    NotNumber(String),
    /// `idle` 的阈值没带单位 `s` `m` `h` `d`
    NoUnit(String),
    /// `threads` · `procs` 的阈值不是个数
    NotCount(String),
    /// `nproc-<个数>` 写坏了
    Nproc(String),
    /// 百分比过了 100
    OverPercent(String),
    /// `idle` 配了 `<` `<=`
    IdleOp,
    /// `idle` 配了 `refuse` `shed`
    IdleLevel,
}

/// 解析写法：逗号分隔，一条 `<种类><比较><阈值>:<级>` 或 `<种类>:off`；空白忽略。写错 ⇒ 第几条、错在哪。
pub fn parse(spec: &str) -> Result<Vec<Item>, ParseError> {
    let mut out = Vec::new();
    for (i, raw) in spec.split(',').enumerate() {
        let t: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        if t.is_empty() {
            continue;
        }
        out.push(parse_one(&t).map_err(|why| ParseError {
            index: i + 1,
            item: t.clone(),
            why,
        })?);
    }
    Ok(out)
}

fn parse_one(t: &str) -> Result<Item, Bad> {
    let (cond, level) = t.rsplit_once(':').ok_or(Bad::Shape)?;
    if level == "off" {
        let k = Kind::from_name(cond).ok_or_else(|| Bad::Kind(cond.into()))?;
        return Ok(Item::Off(k));
    }
    let level = Level::from_name(level).ok_or_else(|| Bad::Level(level.into()))?;
    let p = cond.find(['<', '>']).ok_or(Bad::NoOp)?;
    let kind = Kind::from_name(&cond[..p]).ok_or_else(|| Bad::Kind(cond[..p].into()))?;
    let rest = &cond[p..];
    let (op, val) = [("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)]
        .iter()
        .find_map(|(s, o)| rest.strip_prefix(s).map(|v| (*o, v)))
        .ok_or(Bad::NoOp)?;
    let at = parse_at(kind, val)?;
    // idle 是一段持续的时长：只问「闲够了没有」，到点只能退或清（拒新 · 停手上的那时本来就没有活）
    if kind.is_span() && !matches!(op, Op::Ge | Op::Gt) {
        return Err(Bad::IdleOp);
    }
    if kind.is_span() && level < Level::Exit {
        return Err(Bad::IdleLevel);
    }
    Ok(Item::On(Trigger {
        kind,
        op,
        at,
        level,
    }))
}

fn num(v: &str) -> Result<f64, Bad> {
    v.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| Bad::NotNumber(v.into()))
}

fn parse_at(kind: Kind, v: &str) -> Result<At, Bad> {
    match kind {
        Kind::Idle | Kind::Lost => {
            let (n, mul) = [("s", 1.0), ("m", 60.0), ("h", 3600.0), ("d", 86400.0)]
                .iter()
                .find_map(|(u, m)| v.strip_suffix(u).map(|n| (n, *m)))
                .ok_or_else(|| Bad::NoUnit(v.into()))?;
            Ok(At::Num(num(n)? * mul))
        }
        Kind::Threads if v.starts_with("nproc-") => v["nproc-".len()..]
            .parse::<u64>()
            .map(At::BelowNproc)
            .map_err(|_| Bad::Nproc(v.into())),
        Kind::Threads | Kind::Procs => v
            .parse::<u64>()
            .map(|n| At::Num(n as f64))
            .map_err(|_| Bad::NotCount(v.into())),
        Kind::Mem | Kind::Disk => Ok(At::Num(num(v)? * MIB_PER_G)),
        Kind::Psi | Kind::Io => {
            let n = num(v)?;
            if n > 100.0 {
                return Err(Bad::OverPercent(v.into()));
            }
            Ok(At::Num(n))
        }
    }
}

/// 缺省与写的合起来：写了某个种类（一条触发或 off）就整种盖过缺省里那一种，没写的种类照缺省。
pub fn merge(defaults: &[Trigger], written: &[Item]) -> Vec<Trigger> {
    let touched = |k: Kind| {
        written.iter().any(|i| match i {
            Item::On(t) => t.kind == k,
            Item::Off(o) => *o == k,
        })
    };
    let mut out: Vec<Trigger> = defaults
        .iter()
        .copied()
        .filter(|t| !touched(t.kind))
        .collect();
    out.extend(written.iter().filter_map(|i| match i {
        Item::On(t) => Some(*t),
        Item::Off(_) => None,
    }));
    out
}

/// 写成一串写法（`merge` 的结果交给远端时用）。
pub fn render(ts: &[Trigger]) -> String {
    ts.iter()
        .map(|t| t.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// 一回量到的数；量不到的那一格 None。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sample {
    pub idle: Option<Duration>,
    pub lost: Option<Duration>,
    pub threads: Option<u64>,
    /// RLIMIT_NPROC 软限（无限 ⇒ u64::MAX）：给 `nproc-<N>` 那种阈值
    pub nproc: Option<u64>,
    pub procs: Option<u64>,
    pub mem_mib: Option<u64>,
    pub psi: Option<f64>,
    pub disk_mib: Option<u64>,
    pub io: Option<f64>,
}

impl Sample {
    pub fn get(&self, k: Kind) -> Option<f64> {
        match k {
            Kind::Idle => self.idle.map(|d| d.as_secs_f64()),
            Kind::Lost => self.lost.map(|d| d.as_secs_f64()),
            Kind::Threads => self.threads.map(|v| v as f64),
            Kind::Procs => self.procs.map(|v| v as f64),
            Kind::Mem => self.mem_mib.map(|v| v as f64),
            Kind::Psi => self.psi,
            Kind::Disk => self.disk_mib.map(|v| v as f64),
            Kind::Io => self.io,
        }
    }
}

/// `refuse` 以外的级连着成立这么多回才算。
pub const AFTER_HITS: u32 = 2;

/// 判出来的那一条。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fired {
    pub level: Level,
    pub trigger: Trigger,
    /// 此刻那一格的数（量不到 ⇒ None）
    pub value: Option<f64>,
    /// 此刻的阈值（样本的单位）
    pub threshold: f64,
}

/// 一组触发的判：每条各自数连着成立几回。
#[derive(Debug, Clone, Default)]
pub struct Watch {
    triggers: Vec<Trigger>,
    hits: Vec<u32>,
}

impl Watch {
    pub fn new(triggers: Vec<Trigger>) -> Watch {
        let hits = vec![0; triggers.len()];
        Watch { triggers, hits }
    }

    pub fn triggers(&self) -> &[Trigger] {
        &self.triggers
    }

    /// 量一回：返回此刻算上的最重的那一条；`refuse` 与 `idle` 成立就算，别的连着 [`AFTER_HITS`] 回才算、算过从头数。
    pub fn observe(&mut self, s: &Sample) -> Option<Fired> {
        let mut best: Option<Fired> = None;
        for (t, h) in self.triggers.iter().zip(self.hits.iter_mut()) {
            if !t.holds(s) {
                *h = 0;
                continue;
            }
            *h += 1;
            // idle 本身就是一段持续的时长：一回成立就算
            let at_once = t.level == Level::Refuse || t.kind.is_span();
            if !at_once && *h < AFTER_HITS {
                continue;
            }
            if !at_once {
                *h = 0;
            }
            if best.is_none_or(|b| t.level > b.level) {
                best = Some(Fired {
                    level: t.level,
                    trigger: *t,
                    value: s.get(t.kind),
                    threshold: t.threshold(s),
                });
            }
        }
        best
    }

    /// 只看此刻、不计数：这一刻有没有哪条 `refuse` 成立（起新活那一下问）。
    pub fn refuses(&self, s: &Sample) -> Option<Fired> {
        self.triggers
            .iter()
            .find(|t| t.level == Level::Refuse && t.holds(s))
            .map(|t| Fired {
                level: Level::Refuse,
                trigger: *t,
                value: s.get(t.kind),
                threshold: t.threshold(s),
            })
    }

    /// 最短的那一条 `kind` 且级 ≥ `at_least` 的阈值（idle 用：多久之后到点）。
    pub fn soonest(&self, kind: Kind, at_least: Level) -> Option<f64> {
        self.triggers
            .iter()
            .filter(|t| t.kind == kind && t.level >= at_least)
            .filter_map(|t| match t.at {
                At::Num(n) => Some(n),
                At::BelowNproc(_) => None,
            })
            .min_by(|a, b| a.total_cmp(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(spec: &str) -> Vec<Trigger> {
        merge(&[], &parse(spec).unwrap())
    }

    #[test]
    fn parses_every_kind_and_unit() {
        let t = ts("idle>=2h:wipe, threads>=nproc-80:refuse,procs>256:shed,mem<1.5:shed,psi>=60:exit,disk<=5:clear,io>50:shed");
        assert_eq!(t.len(), 7);
        assert_eq!(t[0].at, At::Num(7200.0));
        assert_eq!(t[1].at, At::BelowNproc(80));
        assert_eq!(t[3].at, At::Num(1536.0));
        assert_eq!(t[3].op, Op::Lt);
        assert_eq!(t[5].op, Op::Le);
        assert_eq!(t[5].level, Level::Clear);
        assert_eq!(parse("").unwrap(), vec![]);
    }

    /// 断了多久：写法同 idle，一回成立就算，量不到不成立，写回成秒。
    #[test]
    fn lost_reads_like_idle() {
        let t = ts("lost>=10m:clear");
        assert_eq!(render(&t), "lost>=600s:clear");
        let mut w = Watch::new(t);
        assert!(w.observe(&Sample::default()).is_none(), "量不到不成立");
        let s = Sample {
            lost: Some(Duration::from_secs(601)),
            ..Default::default()
        };
        assert_eq!(w.observe(&s).map(|f| f.trigger.level), Some(Level::Clear));
    }

    #[test]
    fn bad_items_name_the_item_and_why() {
        let e = parse("mem<1:shed, cpu>3:shed").unwrap_err();
        assert_eq!((e.index, e.item.as_str()), (2, "cpu>3:shed"));
        assert_eq!(e.why, Bad::Kind("cpu".into()));
        for (spec, want) in [
            ("idle>=5:wipe", Bad::NoUnit("5".into())),
            ("mem<1:kill", Bad::Level("kill".into())),
            ("mem=1:shed", Bad::NoOp),
            ("mem<1", Bad::Shape),
            ("threads>=nproc-x:shed", Bad::Nproc("nproc-x".into())),
            ("threads>=1.5:shed", Bad::NotCount("1.5".into())),
            ("psi>=120:shed", Bad::OverPercent("120".into())),
            ("idle>=5秒:wipe", Bad::NoUnit("5秒".into())),
            ("idle<1h:exit", Bad::IdleOp),
            ("idle>=1h:shed", Bad::IdleLevel),
            ("lost>=5:wipe", Bad::NoUnit("5".into())),
            ("lost<1h:exit", Bad::IdleOp),
            ("lost>=1h:shed", Bad::IdleLevel),
            ("mem<-1:shed", Bad::NotNumber("-1".into())),
            ("bogus:off", Bad::Kind("bogus".into())),
        ] {
            assert_eq!(parse(spec).unwrap_err().why, want, "{spec}");
        }
    }

    #[test]
    fn written_kind_replaces_defaults_of_that_kind_and_off_drops_it() {
        let d = ts("threads>=nproc-80:refuse,threads>=nproc-80:shed,mem<1:shed,idle>=3d:wipe");
        let m = merge(&d, &parse("threads>=150:refuse,idle:off").unwrap());
        assert_eq!(render(&m), "mem<1:shed,threads>=150:refuse");
    }

    #[test]
    fn renders_back_to_the_same_spec() {
        let s = "threads>=nproc-80:shed,mem<1.5:shed,idle>=7200s:wipe,psi>=60:exit,idle>0.5s:clear";
        assert_eq!(render(&ts(s)), s);
        assert_eq!(render(&ts(&render(&ts(s)))), s);
    }

    #[test]
    fn refuse_is_immediate_others_need_two_in_a_row() {
        let mut w = Watch::new(ts("threads>=10:refuse,threads>=10:shed"));
        let at = Sample {
            threads: Some(10),
            nproc: Some(100),
            ..Default::default()
        };
        let below = Sample {
            threads: Some(9),
            ..at
        };
        assert_eq!(w.observe(&at).unwrap().level, Level::Refuse);
        assert!(w.observe(&below).is_none(), "中间离了线");
        assert_eq!(w.observe(&at).unwrap().level, Level::Refuse, "从头数");
        assert_eq!(w.observe(&at).unwrap().level, Level::Shed);
        assert_eq!(
            w.observe(&at).unwrap().level,
            Level::Refuse,
            "停过一份从头数"
        );
    }

    #[test]
    fn idle_counts_at_once() {
        let mut w = Watch::new(ts("idle>=1h:exit"));
        let s = |secs| Sample {
            idle: Some(Duration::from_secs(secs)),
            ..Default::default()
        };
        assert!(w.observe(&s(10)).is_none());
        assert_eq!(
            w.observe(&s(3600)).unwrap().level,
            Level::Exit,
            "一回成立就算"
        );
        assert_eq!(w.observe(&s(3700)).unwrap().level, Level::Exit);
    }

    #[test]
    fn heaviest_wins() {
        let mut w = Watch::new(ts("mem<1:shed,threads>=5:exit,disk<1:clear"));
        let s = Sample {
            mem_mib: Some(10),
            threads: Some(6),
            disk_mib: Some(10),
            ..Default::default()
        };
        assert!(w.observe(&s).is_none());
        let f = w.observe(&s).unwrap();
        assert_eq!((f.level, f.trigger.kind), (Level::Clear, Kind::Disk));
    }

    #[test]
    fn unknown_threads_count_as_hit_unknown_mem_does_not() {
        let w = Watch::new(ts("threads>=nproc-80:refuse,mem<1:refuse"));
        let f = w.refuses(&Sample::default()).unwrap();
        assert_eq!(f.trigger.kind, Kind::Threads);
        let w = Watch::new(ts("mem<1:refuse"));
        assert!(w.refuses(&Sample::default()).is_none());
        // RLIMIT_NPROC 量不到 ⇒ 线是 0，什么数都过线
        let w = Watch::new(ts("threads>=nproc-80:refuse"));
        assert!(w
            .refuses(&Sample {
                threads: Some(1),
                ..Default::default()
            })
            .is_some());
    }

    #[test]
    fn soonest_idle() {
        let w = Watch::new(ts("idle>=1d:wipe,idle>=0s:clear,mem<1:shed"));
        assert_eq!(w.soonest(Kind::Idle, Level::Clear), Some(0.0));
        assert_eq!(w.soonest(Kind::Idle, Level::Wipe), Some(86400.0));
    }
}
