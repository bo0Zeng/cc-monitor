// 每号的用量上限、切入、切出照设置，池里所有会话一起分号；智能切换关着时，用满、被拒或先不用才换号，几个号都能用时照号牌顺序。
// 切入：默认 ＝ 轮到它才用；强制切入 ＝ 有额度就切到它，几个强制切入的照号牌顺序、靠前的有额度就切回；延迟切入 ＝ 其余账号都用完才切到它，延迟时长内有账号恢复就先停发、到点用那个账号。
// 切出：默认 ＝ 到上限或被拒才换走；强制切出 ＝ 用着它时，其余账号余量合计达到切出条件（或一有额度）即换走，换走后排在其余账号后面。
// 换号时照分号积木放：同一个账号上的几个会话合起来到作废前装不下，换号代价最小的先换走；换号的照用速从大到小，各放到到作废前还装得下的账号里会话最少的（一样少照先后，智能切换开着先后是最先作废的在前），装不下就放剩得最多的。
// 智能切换：在用的号还能用时，往后推演留着与换到每一个更早作废的号，代价 ＝ 卡住发不出的 ＋ 换号重写的 ＋ 用掉的周额度（作废时剩的不算）；换过去省下的超过两倍估计误差才换，一判至多一条。
// 按量计费的账号切入、切出没设时当兜底：其余账号（连延迟切入的）都用不了才用它，用着它时一有账号恢复就换回。
// 「现在用」选的账号与手动排的先后压过上面这些：在用的账号只在用不了时换。

/*--- rotation
{
  "format": 5,
  "settings": { "accounts": [], "smart": true },
  "form": [
    { "key": "caps", "kind": "daySegments", "scope": "each", "windows": ["5h", "7d", "30d"], "follow": true,
      "min": 0, "max": 100, "unit": "percent", "default": 90,
      "label": { "zh": "用量上限" }, "help": { "zh": "账号用量的上限，可按时段分段；0% 表示该时段停用；7 天、30 天未另设时同 5 小时" } },
    { "key": "in", "kind": "choice", "scope": "each", "default": "default",
      "choices": [
        { "v": "default", "label": { "zh": "默认" } },
        { "v": "force", "label": { "zh": "强制切入" }, "mark": { "glyph": "↺" } },
        { "v": "delay", "label": { "zh": "延迟切入" }, "mark": { "dashed": true } } ],
      "label": { "zh": "切入" },
      "help": { "zh": "默认：轮到它才用。强制切入：有额度就切到它；几个强制切入的账号都有额度时照号牌顺序，靠前的有额度就切回。延迟切入：其余账号都用完以后才切到它" } },
    { "key": "wait", "kind": "minutes", "scope": "each", "min": 0, "max": 300, "default": 0, "showIf": { "key": "in", "v": "delay" },
      "label": { "zh": "延迟" },
      "help": { "zh": "其余账号都用完时，这一时长内有账号恢复额度就先停发、到点用那个账号；没有就马上切入。0 表示用完就切" } },
    { "key": "out", "kind": "choice", "scope": "each", "default": "default",
      "choices": [
        { "v": "default", "label": { "zh": "默认" } },
        { "v": "force", "label": { "zh": "强制切出" }, "mark": { "glyph": "⇥" } } ],
      "label": { "zh": "切出" },
      "help": { "zh": "默认：用着它时，到上限或被拒才换走。强制切出：用着它时，满足切出条件即换走" } },
    { "key": "outTotal", "kind": "percent", "scope": "each", "min": 0, "max": 1000, "default": 400, "showIf": { "key": "out", "v": "force" },
      "nullable": { "zh": "一有额度" }, "lead": { "zh": "其余号余量合计达到" },
      "label": { "zh": "切出条件" },
      "help": { "zh": "其余账号余量之和，单位为百分点；余量 ＝ 上限 − 用量，两窗取小，此刻不可用的账号按 0 计" } },
    { "key": "smart", "kind": "toggle", "scope": "all", "default": true,
      "label": { "zh": "智能切换" }, "help": { "zh": "换号时先用最先作废的账号；在用的账号还能用时，往后推演，留着会卡住、换过去省下的超过两倍估计误差才提前换，一次至多换一个会话。额度宽裕时不提前换" } }
  ]
}
---*/

// 一个号某一窗此刻的上限：c ＝ 后端照设置算好的这号每窗此刻的上限（sessions[].caps 里这号那一格）；
// 那一窗设了分段、此刻落在空档（那一格是 ()）⇒ 90（声明里的默认）；那一窗没设 ⇒ 同 5 小时；都没有 ⇒ 90。
fn cap_of(c, w) {
  if c != () && w in c { return if c[w] != () { c[w].to_float() } else { 90.0 }; }
  if c != () && c["5h"] != () { return c["5h"].to_float(); }
  90.0
}

// 一个号这几窗此刻的上限（#{窗口键: 上限}）。
fn caps_now(a, c) {
  let out = #{};
  for k in lib::keys_of(a) { out[k] = cap_of(c, k); }
  out
}

// 用不了的号几点恢复（被拒到期 · 到上限那几窗的重置，取晚的；只看这号有的那几窗）；说不出 ⇒ ()。
fn back_at(a, cs, now) {
  let t = now;
  if a.refusedUntil != () && a.refusedUntil > now { t = a.refusedUntil; }
  for k in lib::keys_of(a) {
    let c = cap_of(cs, k);
    if lib::used_of(a, k, now) < c { continue; }
    let at = a.windows[k].resets;
    if c <= 0.0 || at == () { return (); }
    if at > t { t = at; }
  }
  if t > now { t } else { () }
}

// 一个号那一份额度几点作废（排「最先作废」的先后用）：最短那一窗开着 ⇒ 它的重置，没开 ⇒ 开窗后一个窗长；更长的窗卡着 ⇒ 它的重置。
fn expiry(a, p, now) {
  if p.exp != () { return p.exp; }
  let ks = lib::keys_of(a);
  let span = if ks.len() > 0 && a.windows[ks[0]].span != () { a.windows[ks[0]].span } else { 18000 };
  now + span
}

fn text(t) { #{ code: "text", text: t } }

// 两个时刻取早的（t 空 · 不在此刻之后 ⇒ 不算）。
fn earlier(at, t, now) { if t != () && t > now && (at == () || t < at) { t } else { at } }

fn decide(pool) {
  let s = pool.settings;
  let now = pool.now;
  let clock = pool.clock;
  let memo = if pool.memo != () { pool.memo } else { #{} };
  let smart = s.smart != false;

  // 号列表（号牌顺序）里此刻有的号：have ＝ 号 ⇒ 事实，rows ＝ 号 ⇒ 它那一行，pos ＝ 号 ⇒ 第几个。
  // 「开会话的号」那一行 ⇒ 池里各条会话开会话的号，照会话的先后。
  let have = #{};
  for a in pool.accounts { have[a.id] = a; }
  let ids = [];
  // set ＝ 号 ⇒ 后端照设置算好的它每窗此刻的上限（「开会话的号」那一行取开它的那条会话交的，别的取池里第一条会话交的）。
  let rows = #{};
  let pos = #{};
  let set = #{};
  let first = if pool.sessions.len() > 0 { pool.sessions[0] } else { () };
  for r in s.accounts {
    let list = [];
    if r.start == true { for x in pool.sessions { list.push([x.start, x]); } } else { list.push([r.id, first]); }
    for e in list {
      let id = e[0];
      if id == () || have[id] == () || rows[id] != () { continue; }
      pos[id] = ids.len();
      ids.push(id);
      rows[id] = r;
      set[id] = if e[1] != () && e[1].caps != () { e[1].caps[id] } else { () };
    }
  }

  // 每号此刻那一份额度 · 上限 · 有没有额度 · 切入。
  // 按量计费的号切入没设 ⇒ 兜底（meter）：其余号都用不了才用；切出也没设 ⇒ 用着它时一有别的号能用就换走。
  let p = #{}; let amt = #{}; let ok = #{}; let tier = #{}; let caps = #{}; let meter = #{};
  for id in ids {
    let a = have[id];
    let r = rows[id];
    caps[id] = caps_now(a, set[id]);
    p[id] = lib::piece(a, caps[id], now);
    amt[id] = p[id].amt;
    ok[id] = a.sendable == true && amt[id] > 0.0;
    tier[id] = if r["in"] != () { r["in"] } else { "default" };
    meter[id] = a.kind == "api" && r["in"] == ();
  }

  // 挑号的先后：智能切换开 ⇒ 最先作废的在前，作废一样早的照号牌；关 ⇒ 照号牌。
  let rank = |list| {
    if !smart { return list; }
    let keys = [];
    for id in list { keys.push([expiry(have[id], p[id], now), pos[id], id]); }
    keys.sort(|x, y| if x[0] != y[0] { if x[0] < y[0] { -1 } else { 1 } } else { x[1] - y[1] });
    let out = [];
    for k in keys { out.push(k[2]); }
    out
  };

  // 强制切出：其余（不是延迟切入的、不是兜底的按量号）号余量合计达到切出条件；没设 ⇒ 400（声明里的默认），空 ⇒ 一有额度。
  let out_now = |id| {
    let r = rows[id];
    if r["out"] != "force" { return false; }
    let total = 0.0;
    let any = false;
    for x in ids { if x != id && ok[x] && tier[x] != "delay" && !meter[x] { total += amt[x]; any = true; } }
    if !("outTotal" in r) { return total >= 400.0; }
    if r.outTotal == () { any } else { total >= r.outTotal.to_float() }
  };

  // 能用的号：强制切入的照号牌在前，默认的其次，此刻该切出的排到它们后面；延迟切入的另放。
  let force = []; let norm = []; let outs = []; let late = []; let last = [];
  for id in ids {
    if !ok[id] { continue; }
    if meter[id] { last.push(id); }
    else if tier[id] == "delay" { late.push(id); }
    else if out_now.call(id) { outs.push(id); }
    else if tier[id] == "force" { force.push(id); }
    else { norm.push(id); }
  }
  let front = force + rank.call(norm) + outs;
  late = rank.call(late);
  // 延迟切入的号：其余都用完 ⇒ 进先后；是其余用完才切进来的（memo.late）⇒ 留在先后末尾，用着它的会话留着（切出默认时到上限才走）。
  let want = front;
  if front.len() == 0 { want += late; }
  else if memo.late != () && late.contains(memo.late) && !out_now.call(memo.late) { want.push(memo.late); }
  // 兜底的按量号：其余号（连延迟切入的）都用不了才进先后。
  let others = front.len() + late.len() > 0;
  if !others { want += last; }

  // 该换走的：强制切入的头一个有额度 ⇒ 不在它上面的（没钉住的）会话都换过去；在该切出的号上的换走。
  // 分号积木只认「在用的号此刻用不了」才换：给这几条会话把在用的号记成先不用（只在交给积木的那一份池子里）。
  let q = pool;
  let moved = #{};
  let sess = [];
  for x in pool.sessions {
    let y = x;
    let c = x.current;
    let billed = c != "" && meter[c] == true && rows[c]["out"] == () && others;
    let leave = !x.pinned && c != "" && ((force.len() > 0 && c != force[0]) || outs.contains(c) || billed);
    if leave { y.off = y.off + [c]; moved[x.sid] = true; }
    sess.push(y);
  }
  q.sessions = sess;
  let k = if smart { 2.0 } else { () };
  let res = lib::share(q, want, caps, k);

  // 每条会话：分到的号在前、再照先后；它自己先不用的号拿掉。理由照积木交的；强制切入 · 切出换走的写明。
  let plan = #{}; let why = #{}; let hold = #{}; let guest = [];
  for x in pool.sessions {
    if x.once { continue; }
    let r = res[x.sid];
    let order = [];
    if r != () { for id in r.order { if !x.off.contains(id) && want.contains(id) { order.push(id); } } }
    plan[x.sid] = order;
    if order.len() == 0 {
      why[x.sid] = text("没有能用的账号");
      continue;
    }
    if moved[x.sid] == true && order[0] != x.current {
      why[x.sid] = text(if meter[x.current] == true { "按量计费" } else if outs.contains(x.current) { "满足切出条件" } else { "强制切入" });
    } else if r.why.code == "forced" && late.contains(order[0]) {
      why[x.sid] = text("其余账号无可用额度");
    } else {
      why[x.sid] = r.why;
    }
  }
  for id in want { guest.push(id); }

  // 号上的说明：先后里没有的号为什么没有。
  let note = #{};
  for id in ids {
    if want.contains(id) { continue; }
    if ok[id] && meter[id] { note[id] = text("按量计费，其余账号用完才用"); }
    else if ok[id] { note[id] = text(if tier[id] == "delay" { "其余账号用完才切入" } else { "满足切出条件" }); }
    else if have[id].sendable == true { note[id] = text("到用量上限"); }
  }

  // 一个都不能用：延迟切入的号要等 ⇒ 延迟时长内有号恢复就停到那一刻；否则最早有号恢复的那一刻。
  let wait_at = ();
  if front.len() == 0 && late.len() > 0 {
    let w = rows[late[0]].wait;
    if w == () { w = 0; }
    for id in ids {
      if w <= 0 || tier[id] == "delay" { continue; }
      let t = back_at(have[id], set[id], now);
      if t != () && t - now <= w * 60 && (wait_at == () || t < wait_at) { wait_at = t; }
    }
  }
  if wait_at != () {
    // 停到那一刻：先后只留延迟切入的号以外的（到点由后端再判）。
    for x in pool.sessions { if !x.once && !x.pinned { plan[x.sid] = []; hold[x.sid] = wait_at; } }
    guest = [];
  } else {
    let first_back = ();
    for id in ids {
      let t = back_at(have[id], set[id], now);
      if t != () && (first_back == () || t < first_back) { first_back = t; }
    }
    for x in pool.sessions { if !x.once && plan[x.sid] != () && plan[x.sid].len() == 0 && first_back != () { hold[x.sid] = first_back; } }
  }

  // 记下延迟切入的号是不是其余都用完才切进来的（是 ⇒ 下一判用着它的会话留着）。
  let late_in = ();
  for x in pool.sessions {
    let o = plan[x.sid];
    if o == () || o.len() == 0 || tier[o[0]] != "delay" { continue; }
    if front.len() == 0 || memo.late == o[0] { late_in = o[0]; }
  }
  memo.late = late_in;

  // 几时再来问：分到会话的号到上限的读数 · 分时段的边界 · 延迟切入的号在用时其余号被拒到期 · 智能切换留在门槛下的十分钟后（用速一格）。
  let when = [];
  let used = #{};
  for x in pool.sessions { let o = plan[x.sid]; if o != () && o.len() > 0 { used[o[0]] = true; } }
  let at = ();
  for id in ids {
    let r = rows[id];
    if used[id] == true {
      let ks = lib::keys_of(have[id]);
      for kk in ks { when.push(#{ acct: id, w: kk, used_at_least: cap_of(set[id], kk) }); }
      if tier[id] == "delay" { for y in ids { if tier[y] != "delay" { at = earlier(at, have[y].refusedUntil, now); } } }
    }
    if r.caps != () {
      for w in r.caps.keys() {
        let e = lib::next_edge(r.caps[w], clock);
        if e != () { at = earlier(at, now + e * 60, now); }
      }
    }
  }
  for x in pool.sessions { if why[x.sid] != () && why[x.sid].code == "under_bar" { at = earlier(at, now + 600, now); } }

  #{ plan: plan, guest: guest, why: why, note: note, hold_until: hold, wake: #{ at: at, when: when }, memo: memo }
}
