//! ★ 换号代价（原生积木，只此一处）：`lib::weigh(pool, 留, 换)`。「留」「换」是两份固定分号（`#{sid: 号}`，没写的会话 ⇒ 在用的号），
//! 两份只差一条会话（推的那一条）；各调一遍推演内核（[`super::rollout::rollout_entry`]，不调 `turn`、不调策略）推到视野末尾，
//! 交原始量、算代价。单位都是折合输入 token。只算、不决定（R6）：换不换、门槛多少是策略的事。

use super::share::View;
use rhai::{Array, Dynamic, EvalAltResult, Map};
use std::collections::BTreeMap;

type Bad = Box<EvalAltResult>;

fn bad(what: &str) -> Bad {
    format!("lib::weigh: {what}").into()
}

/// 卡住量估计的相对误差：`se` 至少取两边卡住量较大者的这个比例。卡住量是池外负载（每窗 `away`，点 / 分）
/// 与各号剩的推出来的：`away` 是近半小时的整点读数差除出来的，几点的取整在半小时里就是几成里的一成上下，
/// 别的机器的用量也不照这半小时的样子走；整体供不上时两边都卡住一大截，差在这一成里的说不出谁少卡。
pub(crate) const STUCK_REL: f64 = 0.10;

/// 用速的三档（倍数 · 权）：起伏（σ/μ）说不出或是 0 ⇒ 只一档；否则 μ、μ ± √3σ，权 2/3 · 1/6 · 1/6（正态的三点求积）。
pub(crate) fn bands(spread: Option<f64>) -> Vec<(f64, f64)> {
    match spread.filter(|c| *c > 0.0) {
        None => vec![(1.0, 1.0)],
        Some(cv) => {
            let d = 3f64.sqrt() * cv;
            vec![
                ((1.0 - d).max(0.0), 1.0 / 6.0),
                (1.0, 2.0 / 3.0),
                (1.0 + d, 1.0 / 6.0),
            ]
        }
    }
}

/// 周额度的系数：那一周窗推到重置时剩 `left`、这一段用掉 `used` ⇒ 剩 ≤ 0 ⇒ 1，剩 ≥ 用掉的 ⇒ 0，之间 ＝（用掉的 − 剩）÷ 用掉的。
pub(crate) fn weekly_coef(used: f64, left: f64) -> f64 {
    if used <= 0.0 {
        return 0.0;
    }
    ((used - left) / used).clamp(0.0, 1.0)
}

/// 一种分号推出来的四项（token）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Cost {
    pub(crate) stuck: f64,
    pub(crate) rewrite: f64,
    pub(crate) weekly: f64,
    pub(crate) expire: f64,
}

impl Cost {
    /// 代价 ＝ 卡住 ＋ 重写 ＋ 周额度（`expire` 只作诊断）。
    pub(crate) fn total(&self) -> f64 {
        self.stuck + self.rewrite + self.weekly
    }

    fn scaled(&self, w: f64) -> Self {
        Self {
            stuck: self.stuck * w,
            rewrite: self.rewrite * w,
            weekly: self.weekly * w,
            expire: self.expire * w,
        }
    }

    fn add(&mut self, o: &Self) {
        self.stuck += o.stuck;
        self.rewrite += o.rewrite;
        self.weekly += o.weekly;
        self.expire += o.expire;
    }

    fn dynamic(&self) -> Map {
        let mut m = Map::new();
        m.insert("stuck".into(), Dynamic::from(self.stuck.round()));
        m.insert("rewrite".into(), Dynamic::from(self.rewrite.round()));
        m.insert("weekly".into(), Dynamic::from(self.weekly.round()));
        m.insert("expire".into(), Dynamic::from(self.expire.round()));
        m
    }
}

/// 一次换号值不值：留 · 换各自的代价（三档加权）、`gain` ＝ 留的代价 − 换的代价、`se` ＝ 它的标准误。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Weighed {
    pub(crate) stay: Cost,
    pub(crate) mv: Cost,
    pub(crate) gain: f64,
    pub(crate) se: f64,
}

impl Weighed {
    pub(crate) fn dynamic(&self) -> Map {
        let mut m = Map::new();
        m.insert("stay".into(), Dynamic::from(self.stay.dynamic()));
        m.insert("move".into(), Dynamic::from(self.mv.dynamic()));
        m.insert("gain".into(), Dynamic::from(self.gain.round()));
        m.insert("se".into(), Dynamic::from(self.se.round()));
        m
    }
}

fn num(d: &Dynamic) -> Option<f64> {
    d.as_float()
        .ok()
        .or_else(|| d.as_int().ok().map(|i| i as f64))
}

/// 推演那一口要的上限：池里每个号都列上（没给的窗 ⇒ 100），给了的照 `caps`。
fn full_caps(v: &View, caps: &Map) -> Map {
    let mut out = Map::new();
    for a in &v.accounts {
        let mut row = Map::new();
        for w in &a.windows {
            row.insert(
                w.key.as_str().into(),
                Dynamic::from(super::share::cap(caps, &a.id, &w.key)),
            );
        }
        out.insert(a.id.as_str().into(), Dynamic::from(row));
    }
    out
}

/// 照一份分号推一遍（推 `sid` 那一条，用速乘 `m`），交四项。量不到 ⇒ 空。
fn run(
    pool: &Map,
    v: &View,
    sid: &str,
    assign: &Map,
    caps: &Map,
    m: f64,
) -> Result<Option<Cost>, Bad> {
    let to = assign
        .get(sid)
        .and_then(|x| x.clone().into_string().ok())
        .ok_or_else(|| bad("the session must be on an account"))?;
    // 推的那一条照这一档的用速（量不到 ⇒ 池里的中位数），只走常态那一态。
    let mut p = pool.clone();
    let mut sessions: Array = p
        .get("sessions")
        .and_then(|s| s.clone().try_cast::<Array>())
        .unwrap_or_default();
    for s in &mut sessions {
        if let Some(mut x) = s.clone().try_cast::<Map>() {
            if x.get("sid")
                .and_then(|i| i.clone().into_string().ok())
                .as_deref()
                == Some(sid)
            {
                let pace = v.sess(sid).and_then(|s| v.pace(s)).unwrap_or(0.0);
                x.insert("pace".into(), Dynamic::from(pace * m));
                x.insert("bins".into(), Dynamic::from(Array::new()));
                *s = Dynamic::from(x);
            }
        }
    }
    p.insert("sessions".into(), Dynamic::from(sessions));
    let mut plan = Map::new();
    plan.insert("caps".into(), Dynamic::from(full_caps(v, caps)));
    plan.insert("sid".into(), sid.into());
    plan.insert("assign".into(), Dynamic::from(assign.clone()));
    plan.insert("walks".into(), Dynamic::from(vec![Dynamic::from(to)]));
    plan.insert("paths".into(), Dynamic::from(1_i64));
    let out = super::rollout::rollout_entry(&p, &plan)?;
    let Some(out) = out.try_cast::<Map>() else {
        return Ok(None);
    };
    let week_left: BTreeMap<String, f64> = out
        .get("accts")
        .and_then(|a| a.clone().try_cast::<Map>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, a)| {
            let a = a.try_cast::<Map>()?;
            Some((k.to_string(), a.get("week").and_then(num)?))
        })
        .collect();
    let Some(first) = out
        .get("runs")
        .and_then(|r| r.clone().try_cast::<Array>())
        .and_then(|r| r.first().cloned())
    else {
        return Err(bad("the rollout gave no run"));
    };
    // 往说不清的号（一窗没读到过）走那一种不推 ⇒ 量不到。
    if first.is_unit() {
        return Ok(None);
    }
    let raw = Some(first)
        .and_then(|r| r.try_cast::<Array>())
        .and_then(|r| r.first().cloned())
        .and_then(|r| r.try_cast::<Map>())
        .ok_or_else(|| bad("the rollout gave no run"))?;
    let f = |k: &str| raw.get(k).and_then(num).unwrap_or(0.0);
    let weekly: f64 = raw
        .get("weekly")
        .and_then(|w| w.clone().try_cast::<Map>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, x)| {
            let used = num(&x)?;
            let left = week_left.get(k.as_str()).copied().unwrap_or(0.0) - used;
            Some(used * weekly_coef(used, left))
        })
        .sum();
    let expire: f64 = raw
        .get("left")
        .and_then(|l| l.clone().try_cast::<Array>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| x.try_cast::<Array>().and_then(|x| x.get(1).and_then(num)))
        .sum();
    Ok(Some(Cost {
        stuck: f("stuck"),
        rewrite: f("rewrite"),
        weekly,
        expire,
    }))
}

/// 取整的底：涉及的每一窗 0.5 点 × 那一窗的 1% ≈ 多少，平方和开方（1% ≈ 多少的量测误差没有数 ⇒ 不加）。
fn floor_se(v: &View, ids: &[&str]) -> f64 {
    let mut s2 = 0.0;
    for id in ids {
        if let Some(a) = v.acct(id) {
            for w in &a.windows {
                if let Some(t) = w.tpp {
                    s2 += (0.5 * t).powi(2);
                }
            }
        }
    }
    s2.sqrt()
}

/// ★ 「留」「换」两份分号的代价（推的那一条 ＝ 两份里号不同的那一条）。量不到 ⇒ 空。
pub(crate) fn weigh_in(
    pool: &Map,
    v: &View,
    stay: &Map,
    mv: &Map,
    caps: &Map,
) -> Result<Option<Weighed>, Bad> {
    let fill = |m: &Map| -> Map {
        let mut out = m.clone();
        for s in &v.sessions {
            if !out.contains_key(s.sid.as_str()) && !s.current.is_empty() {
                out.insert(s.sid.as_str().into(), s.current.clone().into());
            }
        }
        out
    };
    let (stay, mv) = (fill(stay), fill(mv));
    let at = |m: &Map, sid: &str| m.get(sid).and_then(|x| x.clone().into_string().ok());
    let sid = v
        .sessions
        .iter()
        .map(|s| s.sid.as_str())
        .find(|sid| at(&stay, sid) != at(&mv, sid))
        .ok_or_else(|| bad("stay and move must differ in one session"))?;
    let (Some(a), Some(b)) = (
        side(pool, v, sid, &stay, caps)?,
        side(pool, v, sid, &mv, caps)?,
    ) else {
        return Ok(None);
    };
    let pair = [at(&stay, sid), at(&mv, sid)];
    let ids: Vec<&str> = pair.iter().flatten().map(String::as_str).collect();
    Ok(Some(join(v, &ids, &a, &b)))
}

/// 一种分号在用速各档上推出来的代价（[`bands`] 的先后，各带权）。
pub(crate) type Side = Vec<(Cost, f64)>;

/// ★ 照一份分号把 `sid` 那一条在用速各档上各推一遍（自愿换那一步同一条的「留」只推这一次）。量不到 ⇒ 空。
pub(crate) fn side(
    pool: &Map,
    v: &View,
    sid: &str,
    assign: &Map,
    caps: &Map,
) -> Result<Option<Side>, Bad> {
    let spread = pool
        .get("sessions")
        .and_then(|s| s.clone().try_cast::<Array>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| s.try_cast::<Map>())
        .find(|s| {
            s.get("sid")
                .and_then(|i| i.clone().into_string().ok())
                .as_deref()
                == Some(sid)
        })
        .and_then(|s| s.get("spread").and_then(num));
    let mut out = Vec::new();
    for (m, w) in bands(spread) {
        let Some(c) = run(pool, v, sid, assign, caps, m)? else {
            return Ok(None);
        };
        out.push((c, w));
    }
    Ok(Some(out))
}

/// ★ 「留」「换」两边合成一次的结论：三档加权的代价、`gain` ＝ 留 − 换、`se`（三档离差 · 取整的底 · 卡住量的一成取大）。
pub(crate) fn join(v: &View, ids: &[&str], stay: &Side, mv: &Side) -> Weighed {
    let (mut cs, mut cm) = (Cost::default(), Cost::default());
    let mut gains: Vec<(f64, f64)> = Vec::new();
    for ((a, w), (b, _)) in stay.iter().zip(mv) {
        cs.add(&a.scaled(*w));
        cm.add(&b.scaled(*w));
        gains.push((a.total() - b.total(), *w));
    }
    let gain = cs.total() - cm.total();
    let var: f64 = gains.iter().map(|(g, w)| w * (g - gain).powi(2)).sum();
    let floor = floor_se(v, ids);
    let stuck = STUCK_REL * cs.stuck.max(cm.stuck);
    Weighed {
        stay: cs,
        mv: cm,
        gain,
        se: (var + floor * floor).sqrt().max(stuck),
    }
}

/// `lib::weigh(pool, 留, 换)`：交 `#{stay: #{stuck, rewrite, weekly, expire}, move: #{…}, gain, se}`；量不到 ⇒ `()`。上限照 100。
pub(crate) fn weigh(pool: &Map, stay: &Map, mv: &Map) -> Result<Dynamic, Bad> {
    let v = View::of(pool)?;
    Ok(weigh_in(pool, &v, stay, mv, &Map::new())?
        .map_or(Dynamic::UNIT, |w| Dynamic::from(w.dynamic())))
}

/// 挂进积木库（注册只在 [`super::rollout::install`] 一处调它）。
pub(crate) fn install(m: &mut rhai::Module) {
    m.set_native_fn("weigh", |pool: Map, stay: Map, mv: Map| {
        weigh(&pool, &stay, &mv)
    });
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/weigh_tests.rs"]
mod tests;
