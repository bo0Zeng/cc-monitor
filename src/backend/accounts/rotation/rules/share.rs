//! ★ 分号（原生积木，只此一处）：`lib::room`（一个号到它作废那一刻还吃得下多少）· `lib::demand`（一条会话到几点要用多少）·
//! `lib::share`（谁留、谁放到哪）。只收策略交进来的输入（判那一口拼的整池 `pool` · 策略给的先后 `want` · 每号此刻的上限 `caps`），
//! 只交数与码，不决定（R6）：用不用它交的、怎么用，是策略的事。
//! 单位：额度是百分点，吃得下的 · 要用的都折成「折合输入 token」（照那一窗的 1% ≈ 多少）；时刻是秒，用速按分。

use rhai::{Array, Dynamic, EvalAltResult, Map};

type Bad = Box<EvalAltResult>;

fn bad(what: &str) -> Bad {
    format!("lib::share: {what}").into()
}

fn opt<'a>(m: &'a Map, k: &str) -> Option<&'a Dynamic> {
    m.get(k).filter(|v| !v.is_unit())
}

fn fnum(d: Option<&Dynamic>) -> Option<f64> {
    d.and_then(|d| {
        d.as_float()
            .ok()
            .or_else(|| d.as_int().ok().map(|i| i as f64))
    })
}

fn fint(d: Option<&Dynamic>) -> Option<i64> {
    d.and_then(|d| d.as_int().ok())
}

fn fstr(d: Option<&Dynamic>) -> Option<String> {
    d.and_then(|d| d.clone().into_string().ok())
}

fn fmap(d: Option<&Dynamic>) -> Option<Map> {
    d.and_then(|d| d.clone().try_cast::<Map>())
}

fn strs(d: Option<&Dynamic>) -> Vec<String> {
    d.and_then(|d| d.clone().try_cast::<Array>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| x.into_string().ok())
        .collect()
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

/// 池里一个号的一窗（照判那一口交的样子读：用量已照此刻算 · 过了的重置不给）。
#[derive(Debug, Clone)]
pub(crate) struct WinV {
    pub(crate) key: String,
    pub(crate) used: f64,
    pub(crate) resets: Option<i64>,
    pub(crate) tpp: Option<f64>,
    pub(crate) span: i64,
    pub(crate) away: Option<f64>,
    pub(crate) open: bool,
}

/// 池里一个号：每窗照窗长从短到长（份接在最短那一窗上）。
#[derive(Debug, Clone)]
pub(crate) struct AcctV {
    pub(crate) id: String,
    pub(crate) known: bool,
    pub(crate) sendable: bool,
    pub(crate) windows: Vec<WinV>,
}

/// 池里一条会话（分号看的那几格）。
#[derive(Debug, Clone)]
pub(crate) struct SessV {
    pub(crate) sid: String,
    pub(crate) current: String,
    pub(crate) pinned: bool,
    /// 钉住的号这一判照留（核心 `decide::keeps` 判好交进来的，积木不另判）。
    pub(crate) keep: bool,
    pub(crate) off: Vec<String>,
    pub(crate) once: bool,
    pub(crate) pace: Option<f64>,
    pub(crate) last_voluntary: Option<i64>,
    pub(crate) ttl: i64,
    /// 此刻离开在用的号要多重写多少（token）：在用的号上缓存还活着 ⇒ 上下文 × 写缓存倍数，没有 ⇒ 0；上下文说不出 ⇒ 空。
    pub(crate) leave_cost: Option<f64>,
}

/// 照判那一口拼的整池（`decide(pool)` 的那一个参数）读出分号要看的。
#[derive(Debug, Clone)]
pub(crate) struct View {
    pub(crate) now: i64,
    pub(crate) accounts: Vec<AcctV>,
    pub(crate) sessions: Vec<SessV>,
    /// 池里号最短那一窗 1% ≈ 多少的中位数：一个号哪一窗都量不到时照它。
    mid_tpp: Option<f64>,
    /// 池里量得到的用速的中位数：一条会话量不到时照它。
    mid_pace: Option<f64>,
}

impl View {
    pub(crate) fn of(pool: &Map) -> Result<Self, Bad> {
        let now = fint(opt(pool, "now")).ok_or_else(|| bad("pool.now must be an integer"))?;
        let accounts: Vec<AcctV> = opt(pool, "accounts")
            .and_then(|a| a.clone().try_cast::<Array>())
            .ok_or_else(|| bad("pool.accounts must be an array"))?
            .into_iter()
            .filter_map(|a| a.try_cast::<Map>())
            .map(|a| {
                let mut windows: Vec<WinV> = fmap(opt(&a, "windows"))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(k, w)| {
                        let w = w.try_cast::<Map>()?;
                        let span = fint(opt(&w, "span")).filter(|s| *s > 0)?;
                        let resets = fint(opt(&w, "resets")).filter(|r| *r > now);
                        let open =
                            fstr(opt(&w, "state")).as_deref() == Some("open") && resets.is_some();
                        Some(WinV {
                            key: k.to_string(),
                            used: fnum(opt(&w, "used")).unwrap_or(0.0),
                            resets,
                            tpp: fnum(opt(&w, "tokensPerPct")).filter(|t| *t > 0.0),
                            span,
                            away: fnum(opt(&w, "away")),
                            open,
                        })
                    })
                    .collect();
                windows.sort_by_key(|w| w.span);
                AcctV {
                    id: fstr(opt(&a, "id")).unwrap_or_default(),
                    known: opt(&a, "known").and_then(|k| k.as_bool().ok()) != Some(false)
                        && !windows.is_empty(),
                    sendable: opt(&a, "sendable").and_then(|k| k.as_bool().ok()) == Some(true),
                    windows,
                }
            })
            .collect();
        let sessions: Vec<SessV> = opt(pool, "sessions")
            .and_then(|a| a.clone().try_cast::<Array>())
            .ok_or_else(|| bad("pool.sessions must be an array"))?
            .into_iter()
            .filter_map(|s| s.try_cast::<Map>())
            .map(|s| {
                let current = fstr(opt(&s, "current")).unwrap_or_default();
                let live = fmap(opt(&s, "cached"))
                    .and_then(|c| fmap(opt(&c, &current)))
                    .and_then(|c| fint(opt(&c, "until")))
                    .is_some_and(|u| u > now);
                let leave_cost = if live {
                    fnum(opt(&s, "context")).map(|c| {
                        c * fnum(opt(&s, "writeExtra")).unwrap_or(super::rollout::WRITE_EXTRA)
                    })
                } else {
                    Some(0.0)
                };
                SessV {
                    sid: fstr(opt(&s, "sid")).unwrap_or_default(),
                    current,
                    pinned: opt(&s, "pinned").and_then(|k| k.as_bool().ok()) == Some(true),
                    keep: opt(&s, "keep").and_then(|k| k.as_bool().ok()) == Some(true),
                    off: strs(opt(&s, "off")),
                    once: opt(&s, "once").and_then(|k| k.as_bool().ok()) == Some(true),
                    pace: fnum(opt(&s, "pace")).filter(|p| *p >= 0.0),
                    last_voluntary: fint(opt(&s, "lastVoluntary")),
                    ttl: fint(opt(&s, "ttl")).unwrap_or(3600),
                    leave_cost,
                }
            })
            .collect();
        let mid_tpp = median(
            accounts
                .iter()
                .filter_map(|a| a.windows.first().and_then(|w| w.tpp))
                .collect(),
        );
        let mid_pace = median(sessions.iter().filter_map(|s| s.pace).collect());
        Ok(Self {
            now,
            accounts,
            sessions,
            mid_tpp,
            mid_pace,
        })
    }

    pub(crate) fn acct(&self, id: &str) -> Option<&AcctV> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub(crate) fn sess(&self, sid: &str) -> Option<&SessV> {
        self.sessions.iter().find(|s| s.sid == sid)
    }

    /// 一窗的 1% ≈ 多少：它自己的 → 这号别的窗的 → 池里的中位数。
    fn tpp(&self, a: &AcctV, w: &WinV) -> Option<f64> {
        w.tpp
            .or_else(|| a.windows.iter().find_map(|x| x.tpp))
            .or(self.mid_tpp)
    }

    /// 一窗此刻的用量（最短那一窗没开 ⇒ 0：用了才开）。
    fn used(w: &WinV) -> f64 {
        if w.open {
            w.used
        } else if w.resets.is_none() {
            0.0
        } else {
            w.used
        }
    }

    /// ★ 一个号那一份额度几点作废（同 `lib::piece`）：份接在最短那一窗上 —— 开着 ⇒ 它的重置，没开 ⇒ 开窗后一个窗长；
    /// 更长的窗卡着（它剩的不够最短那一窗一份接一份用到它重置）⇒ 它的重置（没开 ⇒ 一个它的窗长之后）。说不清 ⇒ 空。
    pub(crate) fn expiry(&self, a: &AcctV, caps: &Map) -> Option<i64> {
        if !a.known {
            return None;
        }
        let s = a.windows.first()?;
        let cs = cap(caps, &a.id, &s.key);
        let mut exp = match s.resets.filter(|_| s.open) {
            Some(r) => r,
            None => self.now + s.span,
        };
        for k in &a.windows[1..] {
            let l = cap(caps, &a.id, &k.key) - Self::used(k);
            let wins = match k.resets {
                Some(r) => ((r - self.now + s.span - 1) / s.span).max(1),
                None => 1,
            };
            if l < cs * wins as f64 {
                exp = k.resets.unwrap_or(self.now + k.span);
                break;
            }
        }
        Some(exp)
    }

    /// ★ `room`：号 `id` 到它作废那一刻还吃得下多少（token）＝ 每一窗（上限 − 用量）× 1% ≈ 多少 − 池外负载 `away` × 离作废的分钟
    /// × 1% ≈ 多少，取各窗里最小的、不到 0 算 0；发不出去 ⇒ 0；说不清（`known: false`）· 1% ≈ 多少哪儿都量不到 ⇒ 空。
    pub(crate) fn room(&self, id: &str, caps: &Map) -> Option<f64> {
        let a = self.acct(id)?;
        let exp = self.expiry(a, caps)?;
        if !a.sendable {
            return Some(0.0);
        }
        let mins = (exp - self.now).max(0) as f64 / 60.0;
        let mut best: Option<f64> = None;
        for w in &a.windows {
            let t = self.tpp(a, w)?;
            let x = ((cap(caps, &a.id, &w.key) - Self::used(w)).max(0.0)
                - w.away.unwrap_or(0.0) * mins)
                * t;
            best = Some(best.map_or(x, |b: f64| b.min(x)));
        }
        best.map(|b| b.max(0.0))
    }

    /// 一条会话的用速（token / 分）：量不到 ⇒ 池里的中位数；全池都量不到 ⇒ 空。
    pub(crate) fn pace(&self, s: &SessV) -> Option<f64> {
        s.pace.or(self.mid_pace)
    }

    /// ★ `demand`：会话 `sid` 从此刻到 `until` 要用多少（token）＝ 用速 × 分钟；用速说不出 ⇒ 空。
    pub(crate) fn demand(&self, sid: &str, until: i64) -> Option<f64> {
        let s = self.sess(sid)?;
        self.pace(s)
            .map(|p| p * (until - self.now).max(0) as f64 / 60.0)
    }

    /// 号到了此刻的上限（有一窗用量 ≥ 那一窗的上限）。
    fn at_cap(&self, a: &AcctV, caps: &Map) -> bool {
        a.windows
            .iter()
            .any(|w| Self::used(w) >= cap(caps, &a.id, &w.key))
    }

    /// 这条会话此刻用得了这个号：在 `want` 里 · 发得出去 · 没到上限 · 这条会话没先不用它。
    fn usable(&self, s: &SessV, id: &str, want: &[String], caps: &Map) -> bool {
        want.iter().any(|w| w == id)
            && !s.off.iter().any(|o| o == id)
            && self
                .acct(id)
                .is_some_and(|a| a.sendable && !self.at_cap(a, caps))
    }
}

/// 号 `id` 窗口键 `key` 此刻的上限：`caps` ＝ `#{号: #{窗口键: 上限}}`，没给 ⇒ 100。
pub(crate) fn cap(caps: &Map, id: &str, key: &str) -> f64 {
    fmap(opt(caps, id))
        .and_then(|m| fnum(opt(&m, key)))
        .unwrap_or(100.0)
}

/// 分号那几个码（值域只这六个）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    Stay,
    Forced,
    New,
    NoRoom,
    Gain,
    UnderBar,
}

impl Code {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Code::Stay => "stay",
            Code::Forced => "forced",
            Code::New => "new",
            Code::NoRoom => "no_room",
            Code::Gain => "gain",
            Code::UnderBar => "under_bar",
        }
    }
}

/// 一条会话分到的：号（说不出 ⇒ 空：没有一个号用得了）· 码 · 理由里带的数。
#[derive(Debug, Clone)]
pub(crate) struct Seat {
    pub(crate) to: Option<String>,
    pub(crate) code: Code,
    pub(crate) nums: Vec<(&'static str, Dynamic)>,
}

fn f(x: Option<f64>) -> Dynamic {
    x.map_or(Dynamic::UNIT, |v| Dynamic::from(v.round()))
}

/// ★ 留也核装不装得下：同一个号上留着的不止一条、合起来到它作废前装不下 ⇒ 照离开它的重写从省到费（缓存过期 · 闲着的最先，
/// 上下文说不出的最后；钉住的不走）一条条请走，走到装得下、或只剩一条为止。交请走的那几条。
fn crowd_out<'a>(v: &View, stayers: &[&'a SessV], caps: &Map) -> Vec<&'a SessV> {
    let mut by: std::collections::BTreeMap<&str, Vec<&'a SessV>> = Default::default();
    for s in stayers {
        by.entry(s.current.as_str()).or_default().push(s);
    }
    let mut out = Vec::new();
    for (id, list) in by {
        if list.len() < 2 {
            continue;
        }
        let (Some(room), Some(exp)) =
            (v.room(id, caps), v.acct(id).and_then(|a| v.expiry(a, caps)))
        else {
            continue;
        };
        let Some(needs) = list
            .iter()
            .map(|s| v.demand(&s.sid, exp))
            .collect::<Option<Vec<f64>>>()
        else {
            continue;
        };
        let mut sum: f64 = needs.iter().sum();
        let mut order: Vec<(usize, &'a SessV)> = list
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, s)| !s.pinned)
            .collect();
        order.sort_by(|a, b| {
            let c = |s: &SessV| s.leave_cost.unwrap_or(f64::INFINITY);
            c(a.1).total_cmp(&c(b.1))
        });
        let mut left = list.len();
        for (i, s) in order {
            if sum <= room || left <= 1 {
                break;
            }
            sum -= needs[i];
            left -= 1;
            out.push(s);
        }
    }
    out
}

/// ★ 第 1 · 2 步：留下能留的（同一个号上留着的合起来装不下 ⇒ 请走几条，[`crowd_out`]），被迫换的与新来的照用速从大到小，
/// 各放到装得下的号里：先取开着的（窗在计时或上面已有会话）里上面会话最少的（一样少照 `want` 的先后），开着的都装不下才开没开窗的；
/// 放一条扣掉那个号的余量再放下一条。
/// 交每条会话（一次性会话不算）一个 [`Seat`]，与每号已放上去的要用量（token；自愿换那一步接着用）。
pub(crate) fn place(
    v: &View,
    want: &[String],
    caps: &Map,
) -> (Vec<(String, Seat)>, std::collections::BTreeMap<String, f64>) {
    let mut placed: std::collections::BTreeMap<String, f64> = Default::default();
    let mut heads: std::collections::BTreeMap<String, usize> = Default::default();
    let mut seats: Vec<(String, Seat)> = Vec::new();
    let mut movers: Vec<(&SessV, Code)> = Vec::new();
    let mut stayers: Vec<&SessV> = Vec::new();
    for s in v.sessions.iter().filter(|s| !s.once) {
        let stays = !s.current.is_empty() && (s.keep || v.usable(s, &s.current, want, caps));
        if stays {
            stayers.push(s);
        } else {
            let code = if s.current.is_empty() {
                Code::New
            } else {
                Code::Forced
            };
            movers.push((s, code));
        }
    }
    let crowded = crowd_out(v, &stayers, caps);
    let is_crowded = |s: &SessV| crowded.iter().any(|c| c.sid == s.sid);
    let stay_on = |s: &SessV,
                   placed: &mut std::collections::BTreeMap<String, f64>,
                   heads: &mut std::collections::BTreeMap<String, usize>| {
        if let Some(d) = v
            .acct(&s.current)
            .and_then(|a| v.expiry(a, caps))
            .and_then(|e| v.demand(&s.sid, e))
        {
            *placed.entry(s.current.clone()).or_default() += d;
        }
        *heads.entry(s.current.clone()).or_default() += 1;
        (
            s.sid.clone(),
            Seat {
                to: Some(s.current.clone()),
                code: Code::Stay,
                nums: Vec::new(),
            },
        )
    };
    // 请走的那几条放出去之前，它们那一份照旧记在原来那个号上（别的会话不能当空位占了），放出去了再扣掉。
    for s in &stayers {
        let seat = stay_on(s, &mut placed, &mut heads);
        if is_crowded(s) {
            movers.push((s, Code::Forced));
        } else {
            seats.push(seat);
        }
    }
    let unbook = |s: &SessV,
                  placed: &mut std::collections::BTreeMap<String, f64>,
                  heads: &mut std::collections::BTreeMap<String, usize>| {
        if let Some(d) = v
            .acct(&s.current)
            .and_then(|a| v.expiry(a, caps))
            .and_then(|e| v.demand(&s.sid, e))
        {
            *placed.entry(s.current.clone()).or_default() -= d;
        }
        if let Some(n) = heads.get_mut(&s.current) {
            *n = n.saturating_sub(1);
        }
    };
    // 照用速从大到小（到同一个时刻要用的就是这个先后）；量不到的最后放。
    movers.sort_by(|a, b| match (v.pace(a.0), v.pace(b.0)) {
        (Some(x), Some(y)) => y.total_cmp(&x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    // 量不到用速的：只在开着的号之间照各号剩的比例按人数摊（`room` 为空的号不进分母），照 `want` 的先后取第一个还没摊满的。
    let unmeasured = movers.iter().filter(|m| v.pace(m.0).is_none()).count() as f64;
    let mut spread_count: std::collections::BTreeMap<String, usize> = Default::default();
    for (s, code) in movers {
        let crowd = is_crowded(s);
        let cands: Vec<&String> = want
            .iter()
            .filter(|id| v.usable(s, id, want, caps) && !(crowd && **id == s.current))
            .collect();
        // 吃得下多少说得出的在前、说不出的在后，各照 `want` 的先后。
        let known: Vec<(&String, f64)> = cands
            .iter()
            .filter_map(|id| v.room(id, caps).map(|r| (*id, r)))
            .collect();
        let unknown: Vec<&String> = cands
            .iter()
            .copied()
            .filter(|id| v.room(id, caps).is_none())
            .collect();
        let left = |id: &String, r: f64, placed: &std::collections::BTreeMap<String, f64>| {
            r - placed.get(id).copied().unwrap_or(0.0)
        };
        // 号开着：最短那一窗在计时，或上面已有会话（留着的与这一判已放上去的都算）。
        let warm = |id: &String, heads: &std::collections::BTreeMap<String, usize>| {
            heads.get(id).copied().unwrap_or(0) > 0
                || v.acct(id)
                    .and_then(|a| a.windows.first())
                    .is_some_and(|w| w.open)
        };
        let seat = if v.pace(s).is_none() {
            // 只在开着的号之间摊；一个开着的都没有 ⇒ 开 `want` 里第一个（要用多少说不出，不为摊开多开窗）。
            let open_known: Vec<(&String, f64)> = known
                .iter()
                .copied()
                .filter(|(id, _)| warm(id, &heads))
                .collect();
            let known: Vec<(&String, f64)> = if open_known.is_empty() {
                known.first().copied().into_iter().collect()
            } else {
                open_known
            };
            let total: f64 = known.iter().map(|(_, r)| r.max(0.0)).sum();
            let n_of = |id: &String| spread_count.get(id).copied().unwrap_or(0) as f64;
            let pick = if total > 0.0 {
                known
                    .iter()
                    .find(|(id, r)| n_of(id) < r.max(0.0) / total * unmeasured)
                    .map(|x| x.0)
                    .or_else(|| {
                        known
                            .iter()
                            .map(|(id, r)| (*id, r.max(0.0) / (n_of(id) + 1.0)))
                            .fold(None::<(&String, f64)>, |b, x| match b {
                                Some(b) if b.1 >= x.1 => Some(b),
                                _ => Some(x),
                            })
                            .map(|x| x.0)
                    })
            } else {
                known.first().map(|x| x.0).or(unknown.first().copied())
            };
            if let Some(id) = pick {
                *spread_count.entry(id.clone()).or_default() += 1;
                *heads.entry(id.clone()).or_default() += 1;
            }
            Seat {
                to: pick.cloned(),
                code,
                nums: Vec::new(),
            }
        } else {
            let need_to = |id: &String| {
                v.acct(id)
                    .and_then(|a| v.expiry(a, caps))
                    .and_then(|e| v.demand(&s.sid, e))
                    .unwrap_or(0.0)
            };
            // 装得下的号里先取开着的（最短那一窗在计时，或上面已有会话），其中上面会话最少的（一样少照 `want` 的先后）：
            // 在开着的号之间摊开，不全塞第一个装得下的；开着的都装不下才开一个没开窗的 —— 不为摊开去多开窗。
            let n_on = |id: &String| heads.get(id).copied().unwrap_or(0);
            let fit = known
                .iter()
                .filter(|(id, r)| left(id, *r, &placed) >= need_to(id))
                .min_by_key(|(id, _)| (!warm(id, &heads), n_on(id)))
                .map(|(id, r)| (*id, Some(left(id, *r, &placed))));
            let pick = fit.or_else(|| {
                (!crowd)
                    .then(|| unknown.first().map(|id| (*id, None)))
                    .flatten()
            });
            match pick {
                Some((id, l)) => {
                    if crowd {
                        unbook(s, &mut placed, &mut heads);
                    }
                    let need = need_to(id);
                    *placed.entry(id.clone()).or_default() += need;
                    *heads.entry(id.clone()).or_default() += 1;
                    Seat {
                        to: Some(id.clone()),
                        code,
                        nums: vec![("need", f(Some(need))), ("room", f(l))],
                    }
                }
                // 请走的那条别处都装不下：换过去照样装不下、白多一次重写 ⇒ 留着。
                // 它那一份本来就记在原号上，不再记一遍。
                None if crowd => {
                    seats.push((
                        s.sid.clone(),
                        Seat {
                            to: Some(s.current.clone()),
                            code: Code::Stay,
                            nums: Vec::new(),
                        },
                    ));
                    continue;
                }
                None => {
                    let most = known
                        .iter()
                        .map(|(id, r)| (*id, left(id, *r, &placed)))
                        .fold(None::<(&String, f64)>, |b, x| match b {
                            Some(b) if b.1 >= x.1 => Some(b),
                            _ => Some(x),
                        });
                    let need = most.map(|(id, _)| need_to(id));
                    if let (Some((id, _)), Some(n)) = (most, need) {
                        *placed.entry(id.clone()).or_default() += n;
                        *heads.entry(id.clone()).or_default() += 1;
                    }
                    Seat {
                        to: most.map(|x| x.0.clone()),
                        code: Code::NoRoom,
                        nums: vec![("need", f(need)), ("room", f(most.map(|x| x.1)))],
                    }
                }
            }
        };
        seats.push((s.sid.clone(), seat));
    }
    (seats, placed)
}

/// 自愿换每条会话至多比几个候选号（照作废从早到晚取）：一判的操作数与墙钟有上限（沙箱），
/// 每比一个要多推三档；比在用的号先作废又吃得下的号里，最先作废的那几个就是省得最多的那几个（越晚作废的越接近留着）。
const VOLUNTARY_TRIES: usize = 3;

/// ★ 第 3 步：自愿换，一判至多一条。候选：留着的、没钉住、上一次自愿换早于此刻减它的缓存留存时长的会话；号在 `want` 里、它用得了、
/// 比在用的号先作废、作废前还吃得下（`room` − 已放的 ＞ 0）。一对过线 ⇔ `gain` ＞ `k` × `se`，或必换：在用的号到作废前装不下这条、
/// 候选号装得下它到候选作废要用的、换过去视野里不卡、`gain` ＞ 0（门槛只为挡来回换，这种挪过去回不来：回去的号晚作废、不是候选）。
/// 过线的里取 `gain` 最大的一对换（码 `gain`）；都不过线 ⇒ `gain` 最大那一对的会话留着、码 `under_bar`。两样都带那一对的 `weigh` 结果与 `k`。
fn voluntary(
    pool: &Map,
    v: &View,
    want: &[String],
    caps: &Map,
    k: f64,
    placed: &std::collections::BTreeMap<String, f64>,
    seats: &mut [(String, Seat)],
) -> Result<(), Bad> {
    let mut stay = Map::new();
    for (sid, seat) in seats.iter() {
        if let Some(to) = &seat.to {
            stay.insert(sid.as_str().into(), to.clone().into());
        }
    }
    // 过线的里 `gain` 最大的一对（换）；都不过线 ⇒ `gain` 最大的那一对（`under_bar`）。
    let mut best: Option<(usize, String, super::weigh::Weighed, bool)> = None;
    for (i, (sid, seat)) in seats.iter().enumerate() {
        let Some(s) = v.sess(sid).filter(|s| !s.pinned) else {
            continue;
        };
        if seat.code != Code::Stay || s.last_voluntary.is_some_and(|t| t >= v.now - s.ttl) {
            continue;
        }
        let Some(cur_exp) = v.acct(&s.current).and_then(|a| v.expiry(a, caps)) else {
            continue;
        };
        let mut cands: Vec<(i64, &String)> = want
            .iter()
            .filter(|id| **id != s.current)
            .filter_map(|id| {
                let e = v.expiry(v.acct(id)?, caps).filter(|e| *e < cur_exp)?;
                let left = v.room(id, caps)? - placed.get(id).copied().unwrap_or(0.0);
                (left > 0.0 && v.usable(s, id, want, caps)).then_some((e, id))
            })
            .collect();
        cands.sort_by_key(|c| c.0);
        cands.truncate(VOLUNTARY_TRIES);
        if cands.is_empty() {
            continue;
        }
        let Some(kept) = super::weigh::side(pool, v, sid, &stay, caps)? else {
            continue;
        };
        // 在用的号到作废前装不下这条（已放的含它自己）⇒ 迟早要走：先作废、装得下它的号是必换，不拿门槛挡。
        let overbooked = v
            .room(&s.current, caps)
            .is_some_and(|r| r - placed.get(&s.current).copied().unwrap_or(0.0) < 0.0);
        for (e, id) in cands {
            let mut mv = stay.clone();
            mv.insert(sid.as_str().into(), id.clone().into());
            let Some(moved) = super::weigh::side(pool, v, sid, &mv, caps)? else {
                continue;
            };
            let w = super::weigh::join(v, &[s.current.as_str(), id.as_str()], &kept, &moved);
            let fits = || {
                let left = v.room(id, caps).unwrap_or(0.0) - placed.get(id).copied().unwrap_or(0.0);
                v.demand(sid, e).is_some_and(|d| left >= d)
            };
            // 换过去视野里也卡（整池供不上）⇒ 少卡多少在卡住量的误差里，不算必换，照门槛。
            let pass =
                w.gain > k * w.se || (overbooked && w.gain > 0.0 && w.mv.stuck < 1.0 && fits());
            let better = match &best {
                None => true,
                Some(b) => (pass, w.gain) > (b.3, b.2.gain),
            };
            if better {
                best = Some((i, id.clone(), w, pass));
            }
        }
    }
    if let Some((i, id, w, pass)) = best {
        let seat = &mut seats[i].1;
        let cand = Dynamic::from(id.clone());
        if pass {
            seat.to = Some(id);
        }
        seat.code = if pass { Code::Gain } else { Code::UnderBar };
        let d = w.dynamic();
        seat.nums = ["gain", "se", "stay", "move"]
            .into_iter()
            .filter_map(|key| d.get(key).map(|x| (key, x.clone())))
            .chain([("k", Dynamic::from(k)), ("to", cand)])
            .collect();
    }
    Ok(())
}

/// 一条会话交回策略的那一形：`#{order: [分到的号, 再照 want 其余], why: #{code, …数}}`。
pub(crate) fn seat_dynamic(seat: &Seat, want: &[String]) -> Map {
    let mut order: Array = Vec::new();
    if let Some(to) = &seat.to {
        order.push(Dynamic::from(to.clone()));
    }
    for w in want {
        if seat.to.as_ref() != Some(w) {
            order.push(Dynamic::from(w.clone()));
        }
    }
    let mut why = Map::new();
    why.insert("code".into(), seat.code.as_str().into());
    for (k, x) in &seat.nums {
        why.insert((*k).into(), x.clone());
    }
    let mut m = Map::new();
    m.insert("order".into(), Dynamic::from(order));
    m.insert("why".into(), Dynamic::from(why));
    m
}

/// `want` 读成号名（不是号名的数组 ⇒ 错）。
pub(crate) fn want_of(want: &Array) -> Result<Vec<String>, Bad> {
    want.iter()
        .map(|x| {
            x.clone()
                .into_string()
                .map_err(|_| bad("want must list account ids"))
        })
        .collect()
}

/// `lib::room(pool, 号, caps)`：见 [`View::room`]。
pub(crate) fn room(pool: &Map, id: &str, caps: &Map) -> Dynamic {
    View::of(pool)
        .ok()
        .and_then(|v| v.room(id, caps))
        .map_or(Dynamic::UNIT, Dynamic::from)
}

/// `lib::demand(pool, sid, 到几点)`：见 [`View::demand`]。
pub(crate) fn demand(pool: &Map, sid: &str, until: i64) -> Dynamic {
    View::of(pool)
        .ok()
        .and_then(|v| v.demand(sid, until))
        .map_or(Dynamic::UNIT, Dynamic::from)
}

/// ★ `lib::share(pool, want, caps, k)`：交 `#{sid: #{order, why}}`（一次性会话不在里面）。`k` 是自愿换门槛的倍数（空 ⇒ 不自愿换）。
pub(crate) fn share(pool: &Map, want: &Array, caps: &Map, k: &Dynamic) -> Result<Map, Bad> {
    let v = View::of(pool)?;
    let want = want_of(want)?;
    if !k.is_unit() && fnum(Some(k)).is_none() {
        return Err(bad("k must be a number or ()"));
    }
    let (mut seats, placed) = place(&v, &want, caps);
    if let Some(k) = fnum(Some(k)) {
        voluntary(pool, &v, &want, caps, k, &placed, &mut seats)?;
    }
    let mut out = Map::new();
    for (sid, seat) in &seats {
        out.insert(
            sid.as_str().into(),
            Dynamic::from(seat_dynamic(seat, &want)),
        );
    }
    Ok(out)
}

/// 挂进积木库：`lib::room` · `lib::demand` · `lib::share`（注册只在 [`super::rollout::install`] 一处调它）。
pub(crate) fn install(m: &mut rhai::Module) {
    m.set_native_fn("room", |pool: Map, id: &str, caps: Map| {
        Ok(room(&pool, id, &caps))
    });
    m.set_native_fn("demand", |pool: Map, sid: &str, until: i64| {
        Ok(demand(&pool, sid, until))
    });
    m.set_native_fn(
        "share",
        |pool: Map, want: Array, caps: Map, k: Dynamic| -> Result<Map, Bad> {
            share(&pool, &want, &caps, &k)
        },
    );
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/rules/share_tests.rs"]
mod tests;
