// 轮换策略的积木库（随后端带、只读；策略里 `lib::xxx(…)` 调）。只算、不决定：该用哪个号、什么时候换，是策略自己的代码。
//
// 这几个函数认的设置写法（策略想用就照它写，不用也行）：
//   #{ caps: #{ "5h": [#{from, to, v}], "7d": [...] },   // 总体默认上限，一天里的分钟分段，落空 ＝ 100
//      capKind: "soft" | "hard",                          // 总体默认上限类型
//      accounts: [ #{ start?: true, id?: "lab", caps?, capKind?, ... } ] }   // 号列表；先后就是同权时的先后

// 此刻每号每窗的上限后端照设置算好交在 sessions[].caps（#{号: #{窗口键: 上限}}；没设的窗不列，设了分段、此刻落在空档的窗列出、值是 ()），策略照它读：
// 空档那一格是 ()，直接 `to_float` 会在那几个钟点报错：先判 `c[w] == ()`。
// 下面这一个只给分段边界（next_edge）与往后推的那几份（refills）· cap_of 内部用。

// 某组分段在某个钟点（一天里第几分钟）的上限；落空（没有分段 · 这个钟点不在哪一段里）⇒ dflt。
private fn seg_at(segs, clock, dflt) {
  if segs == () { return dflt; }
  for s in segs {
    if s.from <= clock && clock < s.to { return s.v.to_float(); }
  }
  dflt
}

// 某组分段从此刻起到下一条边界还有几分钟（没有分段 ⇒ ()）。边界两边上限一样的不算（一整天一段的，零点不是边界）。
fn next_edge(segs, clock) {
  if segs == () { return (); }
  let best = ();
  for s in segs {
    for e in [s.from, s.to] {
      let e = e % 1440;
      let d = (e + 1440 - clock) % 1440;
      if d == 0 { continue; }
      if seg_at(segs, (e + 1439) % 1440, 100.0) == seg_at(segs, e, 100.0) { continue; }
      if best == () || d < best { best = d; }
    }
  }
  best
}

// 这个号某窗的分段（号另设 → 总体）。r ＝ 它在号列表里那一行。
fn segs_of(s, r, w) {
  if r != () && r.caps != () && r.caps[w] != () { return r.caps[w]; }
  if s.caps != () { return s.caps[w]; }
  ()
}

// 上限类型（号另设 → 总体 → 软）。
fn kind_of(s, r) {
  if r != () && r.capKind != () { return r.capKind; }
  if s.capKind != () { s.capKind } else { "soft" }
}

// 此刻的上限；lift（放开软上限）且是软上限 ⇒ 100。
fn cap_of(s, r, w, lift, clock) {
  if lift && kind_of(s, r) == "soft" { return 100.0; }
  seg_at(segs_of(s, r, w), clock, 100.0)
}

// 这号有的每一窗的键（ctx 里 a.windows 的键：「5h」「7d」「30d」…），照窗长（span）从短到长；一窗也没有 ⇒ []。
fn keys_of(a) {
  if a == () || a.windows == () { return []; }
  let out = [];
  for k in a.windows.keys() {
    let i = 0;
    while i < out.len() && a.windows[out[i]].span <= a.windows[k].span { i += 1; }
    out.insert(i, k);
  }
  out
}

// 余量：这号有的每一窗「上限 − 用量」取小（上限照那一窗的键，设置里没给 ⇒ 100）；一窗也没读到过 ⇒ 当一个空着的 5 小时窗。
fn left_of(s, r, a, lift, clock) {
  let ks = keys_of(a);
  if ks.len() == 0 { return cap_of(s, r, "5h", lift, clock); }
  let best = ();
  for k in ks {
    let l = cap_of(s, r, k, lift, clock) - a.windows[k].used.to_float();
    if best == () || l < best { best = l; }
  }
  best
}

// 有额度：事实上发得出去，且（订阅号）没到此刻的上限。
fn has_quota(s, r, a, lift, clock) {
  if a == () || !a.sendable { return false; }
  if a.kind == "api" { return true; }
  left_of(s, r, a, lift, clock) > 0.0
}

// 按分排先后：每次在剩下的号里找分最高的，比它低、但较高的超出它不到 close% 的都算同权，取 ids 里最靠前的。
// pri：#{号: 数}，没给 ⇒ 0；close 不给 ⇒ 0（只有分一样才同权）。
fn rank(ids, pri, close) {
  let c = if close != () { close.to_float() } else { 0.0 };
  let rest = [];
  for id in ids { rest.push(id); }
  let out = [];
  while rest.len() > 0 {
    let best = ();
    for id in rest {
      let p = if pri[id] != () { pri[id].to_float() } else { 0.0 };
      if best == () || p > best { best = p; }
    }
    let floor = if best > 0.0 { best / (1.0 + c / 100.0) } else { best };
    let i = 0;
    while i < rest.len() {
      let p = if pri[rest[i]] != () { pri[rest[i]].to_float() } else { 0.0 };
      if p >= floor { break; }
      i += 1;
    }
    out.push(rest[i]);
    rest.remove(i);
  }
  out
}

// 启用延迟的起点：条件（例如「其余的号都没额度」）此刻成立 ⇒ 上一判记的起点（没有 ⇒ 此刻）；不成立 ⇒ ()。起点由策略存在 memo 里带回来。
fn delay_start(prev, holds, now) {
  if !holds { return (); }
  if prev != () { prev } else { now }
}

// 起点 + 延迟（分钟）到点没有：没起点 ⇒ false。
fn delay_over(start, minutes, now) {
  if start == () { return false; }
  let d = if minutes != () { minutes } else { 0 };
  now >= start + d * 60
}

// 一个都没有时停到几点：ids 里最早的恢复时刻（被拒到期 · 到上限那一窗重置）与 extra（分段边界、启用延迟到点……）里最早的；没有 ⇒ ()。
// rows · accts：#{号: 号列表那一行} · #{号: 事实}。
fn hold_from(s, rows, accts, ids, now, clock, extra) {
  let best = ();
  let cands = [];
  for t in extra { cands.push(t); }
  for id in ids {
    let a = accts[id];
    if a == () { continue; }
    let r = rows[id];
    cands.push(a.refusedUntil);
    if a.kind != "api" {
      for k in keys_of(a) {
        let w = a.windows[k];
        if w.used >= cap_of(s, r, k, false, clock) { cands.push(w.resets); }
      }
    }
  }
  for t in cands {
    if t != () && t > now && (best == () || t < best) { best = t; }
  }
  best
}

// ───────────── 智能切换用的几样（只算、不决定）─────────────
// 单位：额度是百分点；用量与代价折成「折合输入 token」（号的 tokensPerPct ＝ 1% 约多少，跨号比时乘它）；时刻是秒，用速按分。

// 一窗此刻的用量（w ＝ 窗口键「5h」「7d」「30d」…）：这号没有这一窗 · 读数缺 ⇒ 0；过了重置时刻 ⇒ 0。
fn used_of(a, w, now) {
  if w == "w5h" || w == "w7d" { throw "the strategy uses the old ctx shape (w5h / w7d): window keys are now \"5h\", \"7d\", \"30d\"…; rewrite it"; }
  let x = if a.windows != () { a.windows[w] } else { () };
  if x == () || x.used == () || (x.resets != () && x.resets <= now) { 0.0 } else { x.used.to_float() }
}

// 一窗的上限（caps ＝ #{窗口键: 此刻的上限}；没给 ⇒ 100）。
fn cap_in(caps, k) {
  if caps != () && caps[k] != () { caps[k].to_float() } else { 100.0 }
}

// 一个号此刻那一份额度与它什么时候作废（caps ＝ #{窗口键: 此刻的上限}，没给的窗 ⇒ 100）。份接在这号最短的那一窗上（5 小时窗；
//   只有 30 天窗的号就是那一窗），更长的窗（周窗 · 30 天窗）同扣：
//   amt ＝ 余量（每一窗「上限 − 用量」取小）· long ＝ 更长的窗里剩得最少的（没有更长的窗 ⇒ ()）· open ＝ 最短那一窗开着；
//   wk ＝ 更长的窗卡着（它剩的不够最短那一窗一份接一份用到它重置）⇒ 最短那一窗剩的不作废，作废看那一窗的重置；
//   exp ＝ 作废的时刻：更长的窗卡着 ⇒ 它重置；只有最短那一窗卡着 ⇒ 它重置；没开窗 ⇒ ()（用了才开，开了一个窗长后才作废）；
//   w ＝ 卡着的是哪一窗（窗口键；1% ≈ 多少照这一窗的 tokensPerPct）。一窗也没读到过 ⇒ 当一个空着的 5 小时窗。
fn piece(a, caps, now) {
  let ks = keys_of(a);
  if ks.len() == 0 { return #{ amt: cap_in(caps, "5h"), exp: (), wk: false, open: false, long: (), w: "5h" }; }
  let s = ks[0];
  let ws = a.windows[s];
  let cs = cap_in(caps, s);
  let amt = cs - used_of(a, s, now);
  let open = ws.resets != () && ws.resets > now;
  let exp = if open { ws.resets } else { () };
  let wk = false;
  let w = s;
  let long = ();
  for i in 1..ks.len() {
    let k = ks[i];
    let x = a.windows[k];
    let l = cap_in(caps, k) - used_of(a, k, now);
    if long == () || l < long { long = l; }
    if l < amt { amt = l; }
    let on = x.resets != () && x.resets > now;
    let wins = if on { (x.resets - now + ws.span - 1) / ws.span } else { 1 };
    if !wk && l < cs * wins.to_float() {
      wk = true;
      exp = if on { x.resets } else { now + x.span };
      w = k;
    }
  }
  #{ amt: amt, exp: exp, wk: wk, open: open, long: long, w: w }
}

// 写缓存比读缓存多的倍数（本会话那一档）；说不出 ⇒ 1.9（1 小时档：写 2 倍、读 0.1 倍）。
fn write_extra(sess) {
  if sess.writeExtra != () { sess.writeExtra.to_float() } else { 1.9 }
}

// 换到号 id 当场多花的（折合输入 token）：本会话在它上面的缓存还在 ⇒ 只补写缓存之后新长的那段，否则整段上下文重写一遍。
fn switch_cost(sess, id, now) {
  let full = if sess.context != () { sess.context.to_float() } else { 0.0 };
  let c = if sess.cached != () { sess.cached[id] } else { () };
  if c != () && c["until"] != () && c["until"] > now && c.tokens != () {
    let miss = full - c.tokens.to_float();
    return write_extra(sess) * (if miss > 0.0 { miss } else { 0.0 });
  }
  write_extra(sess) * full
}

// 本会话在一份额度作废前用得掉多少（折合输入 token）：free ＝ 那份扣掉别人会用掉的还剩几点 · pace ＝ 本会话用速（token / 分）·
//   tpp ＝ 那个号 1% 约多少 · minutes ＝ 离作废还有几分钟。
fn usable(free, pace, tpp, minutes) {
  let can = pace / tpp * minutes;
  (if free < can { free } else { can }) * tpp
}

// 用速的几档（[倍数, 权]）：起伏（σ/μ）说不出或是 0 ⇒ 只一档；否则 μ、μ ± √3σ，权 2/3 · 1/6 · 1/6（正态的三点求积）。
fn pace_bands(spread) {
  let cv = if spread != () { spread.to_float() } else { 0.0 };
  if cv <= 0.0 { return [[1.0, 1.0]]; }
  let lo = 1.0 - 1.7320508 * cv;
  [[if lo > 0.0 { lo } else { 0.0 }, 1.0 / 6.0], [1.0, 2.0 / 3.0], [1.0 + 1.7320508 * cv, 1.0 / 6.0]]
}

// 视野里这个号最短那一窗（窗长 span 秒，5 小时窗 ＝ 18000）每次重置后再来的那几份（[[百分点, 起, 作废]]）：至多到 now + horizon；
//   满上限（segs 照那一刻的钟点，落空 ⇒ dflt），有更长的窗的号几份加起来不超过它剩的（left；没有 ⇒ ()）；
//   更长的窗卡着（wk）的那几份作废都在 exp（那一窗重置）。
fn refills(r0, span, left, wk, exp, segs, dflt, clock, now, horizon) {
  let out = [];
  let r = r0;
  while r != () && r > now && r < now + horizon {
    let c0 = seg_at(segs, (clock + (r - now) / 60) % 1440, dflt);
    let c = if left != () && left < c0 { left } else { c0 };
    if c > 0.0 { out.push([c, r, if wk { exp } else { r + span }]); }
    if left != () { left -= c; }
    r += span;
  }
  out
}

// ───────────── 原生积木（后端里那一份，不在这份文件里；只算、不决定）─────────────
//
// lib::rollout(pool, plan)：读整池（decide(pool) 收到的那一个），往后推演 plan.sid 那一条会话（没写 ⇒ 池里第一条）的几种走法，
//   交原始量（不定价）。池里别的会话照固定分号守在各自的号上：plan.assign ＝ #{sid: 号}（没写的 ⇒ 在用的号），用速照它的 pace
//   （量不到 ⇒ 池里量到的中位数）；池外负载照号最短那一窗的 away（点 / 分）。
//   plan ＝ #{ caps: #{号: #{"5h": 数 | [#{from, to, v}], "7d": …, "30d": …}}（只推这里列的号；键 ＝ 窗口键；这号最短那一窗不写 ⇒ dflt，
//              更长的窗不写 ⇒ 同最短那一窗；分段落空取 dflt）,
//              sid?, assign?, dflt?: 100, late?: [延迟切入的号], walks: [号 | "hold" | #{warm: 号}], paths?: 8, horizon?: 秒 }。
//   走法：号 ＝ 现在换到它（在用的号 ＝ 留着），守着它此刻那份用完再跟池子走；"hold" ＝ 停发，等到不是延迟切入的哪一份能用；
//   #{warm: 号} ＝ 留着，此刻给那个号开窗。池子照最先作废的那份用，没开窗的在后、延迟切入的最后。
//   号的动态：份接在这号最短的那一窗上（5 小时窗；只有 30 天窗的号就是那一窗；一窗也没读到过 ⇒ 说不清：不补窗、不推它，列在 unclear），
//   再长一级的那一窗（周窗）同扣；最短那一窗关着的号头一次被用那一刻开窗，重置取到 10 分钟格（照 5 小时那一窗的 windowGrid，
//   说不出往下取），之后一份接一份、每份一个窗长（span）；更长的那一窗在它的 resets 那个固定时刻重置、之后每 span 一次。
//   1% ≈ 量不到的号取量得到的号的中位数（列在 est）。这条会话的用速走两态路径（常态 · 猛涨，照它的 pace · paceShort · inflight · bins），
//   别的会话的用速照路径取量到的 · 往下一档 · 往上一档，各走法共用同一组路径；份数 × 路径 × 走法超了就减路径（至少一条）。
//   回 #{ now, end, paths, base（留着那一走法在 walks 里第几个，没有 ⇒ ()）,
//         accts: #{号: #{est, rate（每分钟能供多少）, open（此刻开着那份剩多少）, week（周剩多少，没有周窗 ⇒ ()）, reset7}},
//         unclear: [[号, 为什么说不清（unread ＝ 一窗也没读到过）]],
//         runs: [每种走法 [每条路径 #{stuck, rewrite, weekly, left}]；往说不清的号走的那一种 ⇒ ()] }；weekly ＝ 这一周（周重置之前）用掉的周额度，只记真有 7d 窗的号。
//   这条会话与池里都量不到用速 · 一个号的 1% ≈ 都量不到 ⇒ ()；plan.sid 不在池里 ⇒ 错。
//
// lib::room(pool, 号, caps)：号到它作废那一刻还吃得下多少（token）；caps ＝ #{号: #{窗口键: 此刻的上限}}（没给 ⇒ 100）。
//   ＝ 各窗（上限 − 用量）× 1% ≈ 多少 − 池外负载 away × 离作废的分钟 × 1% ≈ 多少，取最小、不到 0 算 0；发不出去 ⇒ 0；
//   作废 ＝ 最短那一窗的重置（没开 ⇒ 开窗后一个窗长；更长的窗卡着 ⇒ 它的重置）；说不清（known: false）⇒ ()。
// lib::demand(pool, sid, 到几点)：这条会话到那一刻要用多少（token）＝ 用速 × 分钟；量不到 ⇒ 池里量到的中位数；全池量不到 ⇒ ()。
// lib::share(pool, want, caps, k)：分号。want ＝ 号的先后（也是能用的那几个）；k ＝ 自愿换门槛的倍数（() ⇒ 不自愿换）。
//   在用的号对它用得了（在 want 里 · 发得出去 · 没到 caps · 没被它先不用；钉住的照会话那一格 keep 就算）⇒ 留，码 stay；
//   被迫换的（forced）与新来的（new，current 是 ""）照用速从大到小，各取 want 里第一个「room − 已放上去的 ≥ 它到那个号作废要用的」；
//   都装不下 ⇒ 剩得最多的那个（no_room）；room 说不出的号排在说得出的后面；量不到用速的最后放、照 room 的比例摊人数。
//   回 #{sid: #{order: [分到的号, 再照 want 其余], why: #{code, need?, room?}}}（一次性会话不在里面）。
// lib::weigh(pool, 留, 换)：换号代价。留 · 换各是一份固定分号 #{sid: 号}（没写的会话 ⇒ 在用的号），两份只差一条会话（推的那一条）；
//   各照 lib::rollout 推到视野末尾（推的那一条照用速三档各推一遍、加权，起伏说不出 ⇒ 只一档；用速量不到 ⇒ 池里的中位数，
//   再说不出照 0 推；上限照 100），单位折合输入 token。差不止一条 ⇒ 推 pool.sessions 里头一条不同的。
//   交 #{stay: #{stuck, rewrite, weekly, expire}, move: #{…}, gain, se}：代价 ＝ stuck（卡住）＋ rewrite（重写）＋ weekly（周额度），
//   expire（作废时剩的）只作诊断；gain ＝ 留的代价 − 换的代价；se ＝ 它的标准误：√（三档方差 ＋ 取整的底²），再与卡住量的一成取大。
//   量不到（池里没有一个号的 1% ≈ 量得到 · 往说不清的号走）⇒ ()；两份没有哪条会话不同 · 推的那一条没在号上 ⇒ 错。只算、不决定。
