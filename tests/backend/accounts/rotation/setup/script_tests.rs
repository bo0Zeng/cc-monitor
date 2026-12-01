//! 策略文件与沙箱：头的读写不碰代码 · 沙箱掐得住（操作数按成员给）· 交给策略的池子与回值照形状收 · 判据夹具都读得懂、后端不认任何一份策略的名字。

use super::*;
use crate::accounts::rotation::rules::decide::{turn, Me, Pick, PromptCache, Strategy, WakeWhen};
use crate::accounts::rotation::rules::{Acct, Member, Pool, Win, WinState};
use crate::accounts::rotation::strategy::FailKind;

/// 判据用的几份策略：三份样例（[`super::super::samples`]，只在测试里）。
fn fixtures() -> Vec<(String, String)> {
    (0..3)
        .map(|n| {
            (
                format!("sample-{}", n + 1),
                super::super::samples::of(n).to_string(),
            )
        })
        .collect()
}

fn with_code(code: &str) -> String {
    format!("/*--- rotation\n{{\"format\": 5, \"settings\": {{\"accounts\": [{{\"start\": true}}]}}}}\n---*/\n{code}")
}

/// 窗口键 `k` 那一窗：用了多少 · 几点重置（有 ⇒ 在计时）· 用速（1% ≈ · 池外负载量不到）。
fn win(k: &str, used: f64, resets: Option<u64>, rate: Option<f64>) -> (String, Win) {
    (
        k.to_string(),
        Win {
            used,
            resets,
            rate,
            state: if resets.is_some() {
                WinState::Open
            } else {
                WinState::Closed
            },
            ..Win::empty(k)
        },
    )
}

/// 一个号（本家那一家空着的名字）：只有 5 小时窗（40%、一小时后重置、每分 0.5）。
fn acct(id: &str, now: u64) -> Acct {
    Acct {
        agent: String::new(),
        id: id.into(),
        api: false,
        windows: [win("5h", 40.0, Some(now + 3600), Some(0.5))].into(),
        refused_until: None,
        barred: None,
        read_at: Some(now),
        past: Default::default(),
    }
}

/// 池里一条会话 `sid`，开会话 · 在用的都是 `a`。
fn member(sid: &str) -> Member {
    Member {
        sid: sid.into(),
        start: "a".into(),
        current: "a".into(),
        ..Member::default()
    }
}

/// 一个号 `a` ＋ 一条会话 `s` 的池子。
fn pool_of(now: u64) -> Pool {
    Pool {
        agent: String::new(),
        accounts: vec![acct("a", now)],
        members: vec![member("s")],
        settings: serde_json::json!({"accounts": [{"start": true}]}),
        memo: None,
        now,
        clock: 0,
    }
}

/// 只给会话 `s` 用 `a`、理由是策略写的那一句 `text`：判据从交回的 `why.s` 读策略看到的东西。
fn said(pool: &Pool, f: &File) -> String {
    let v = f.code.decide(pool).expect("跑得通");
    assert_eq!(v.plan["s"], ["a"], "{v:?}");
    let w = v.why.get("s").unwrap_or_else(|| panic!("没给理由：{v:?}"));
    assert_eq!(w["code"], "probe", "{w}");
    w["text"].as_str().unwrap_or_default().to_string()
}

/// 回值里那一句的壳：`text` 是 Rhai 的字串表达式。
fn tell(text: &str) -> String {
    format!(r#"#{{ plan: #{{ s: ["a"] }}, why: #{{ s: #{{ code: "probe", text: {text} }} }} }}"#)
}

/// ★ 三份样例都读得懂、跑得通（只有一个号 ⇒ 就用它）。
#[test]
fn every_sample_reads() {
    for (id, src) in &fixtures() {
        let f = parse(src).unwrap_or_else(|e| panic!("{id} 读不懂：{e:?}"));
        let v = f
            .code
            .decide(&pool_of(4_000_000_000))
            .unwrap_or_else(|e| panic!("{id} 跑不通：{e:?}"));
        assert_eq!(v.plan["s"], ["a"], "{id}");
    }
}

/// ★ 号上每窗的事实：态（`open` · `closed`）· 用量 · 重置 · 用速 · 1% ≈ 多少 · 窗长 · 池外负载 `away` · 最后一次读到 `seen` ·
/// 读数陈了 `stale`；量不到的是 `()`（不给假数）。
/// 号上另有证据够不够 `known` · 发不发得出去 `sendable`。
#[test]
fn a_strategy_reads_each_windows_state_away_and_size_of_one_percent() {
    let f = parse(&with_code(&format!(
        "fn decide(pool) {{\n  let a = pool.accounts[0];\n  let w = a.windows;\n  {}\n}}",
        tell(
            r#"`${a.known}|${a.sendable}|${w["5h"].state}|${w["5h"].tokensPerPct}|${w["5h"].away}|${w["7d"].state}|${type_of(w["7d"].tokensPerPct)}|${type_of(w["7d"].away)}|${w["7d"].span}|${w["5h"].seen}|${w["5h"].stale}|${type_of(w["7d"].seen)}|${w["7d"].stale}`"#
        )
    )))
    .expect("编得过");
    let mut p = pool_of(1);
    let ws = &mut p.accounts[0].windows;
    ws.extend([win("7d", 10.0, None, None)]);
    let w5 = ws.get_mut("5h").expect("5h");
    (w5.per_pct, w5.away, w5.seen, w5.stale) = (Some(25_000), Some(0.25), Some(1_234), true);
    assert_eq!(
        said(&p, &f),
        "true|true|open|25000|0.25|closed|()|()|604800|1234|true|()|false"
    );
}

/// ★ 号上每窗一格、键 ＝ 窗口键：只有一窗 30 天的号，`windows["30d"]` 有数，没有的窗是 `()`；
/// 号上不另带别的会话（`others`）· 本会话先不用（`off`）· 哪一家（`agent`）：池子只有一家，先不用的号在会话那一条上。
#[test]
fn the_pool_gives_every_window_by_its_key_even_a_lone_30_day_one() {
    let f = parse(&with_code(&format!(
        "fn decide(pool) {{\n  let a = pool.accounts[0];\n  let m = a.windows[\"30d\"];\n  let gone = [a.used, a.others, a.off, a.agent];\n  {}\n}}",
        tell(
            r#"`${m.used}|${m.resets}|${m.span}|${type_of(a.windows["5h"])}|${a.windows.len()}|${gone}`"#
        )
    )))
    .expect("编得过");
    let mut p = pool_of(1);
    p.accounts[0].windows = [win("30d", 42.0, Some(9000), None)].into();
    assert_eq!(said(&p, &f), "42.0|9000|2592000|()|1|[(), (), (), ()]");
}

/// ★ 只有一窗 30 天的号：积木库的余量照那一窗算（`left_of`，设置里没给 `30d` 的上限 ⇒ 100；给了照它）、有额度照它判；
/// `wake.when.w` 认 `30d`，交回原样收下。
#[test]
fn the_lib_reckons_a_lone_30_day_window_and_wake_takes_its_key() {
    let f = parse(&with_code(
        r#"fn decide(pool) {
  let s = pool.settings;
  let a = pool.accounts[0];
  let r = s.accounts[0];
  let l = lib::left_of(s, r, a, false, pool.clock);
  let q = lib::has_quota(s, r, a, false, pool.clock);
  let p = lib::piece(a, #{ "30d": 50.0 }, pool.now);
  #{ plan: #{ s: ["a"] }, why: #{ s: #{ code: "probe", text: `${l}|${q}|${p.amt}|${p.exp}|${p.w}` } },
     wake: #{ when: [#{ acct: "a", w: "30d", used_at_least: 90.0 }] } }
}"#,
    ))
    .expect("编得过");
    let mut p = pool_of(1);
    p.accounts[0].windows = [win("30d", 42.0, Some(9000), None)].into();
    assert_eq!(said(&p, &f), "58.0|true|8.0|9000|30d");
    assert_eq!(
        f.code.decide(&p).expect("跑得通").wake_when,
        [WakeWhen {
            acct: "a".into(),
            w: "30d".into(),
            used_at_least: 90.0
        }]
    );
    // 设置给了 30 天那一窗的上限 40 ⇒ 已用 42 的号没额度。
    p.settings = serde_json::json!({"accounts": [{"start": true, "caps": {"30d": [{"from": 0, "to": 1440, "v": 40}]}}]});
    assert_eq!(
        said(&p, &f).split('|').take(2).collect::<Vec<_>>(),
        ["-2.0", "false"]
    );
}

/// ★ 旧写法认得出来、报「旧写法 · 需重写」（[`FailWhy::OldCtx`]），走兜底、不认它的内容：
/// 更旧的 `w5h` · `w7d` 编的时候就认出（带第几行，注释里提到不算）；单会话那一形只交 `order`、没有 `plan` ⇒ 跑完照形状认出。
#[test]
fn an_old_strategy_is_named_as_such() {
    use crate::accounts::rotation::strategy::FailWhy;
    for code in [
        "fn decide(ctx) {\n  let u = ctx.accounts[0].used.w5h;\n  #{ order: [] }\n}",
        "fn decide(ctx) {\n  let u = lib::used_of(ctx.accounts[0], \"w7d\", ctx.now);\n  #{ order: [] }\n}",
    ] {
        let e = parse(&with_code(code)).err().expect("旧写法读不进");
        assert_eq!(e.why, FailWhy::OldCtx, "{e:?}");
        assert_eq!(e.line, Some(5), "头三行 ＋ 第二行：{e:?}");
    }
    parse(&with_code(
        "// 以前写 a.used.w5h\nfn decide(pool) { /* w7d */ #{ plan: #{} } }",
    ))
    .expect("注释里提到不算");
    let one = parse(&with_code(
        "fn decide(ctx) { #{ order: [\"a\"], why: #{ a: \"x\" } } }",
    ))
    .expect("编得过");
    let e = one.code.decide(&pool_of(1)).expect_err("只交 order");
    assert_eq!(e.why, FailWhy::OldCtx, "{e:?}");
}

/// ★ 池子里只交这一家的号（`pos` 是在本家号里的第几个）：别家的号只为认出策略交错了家，策略看不见。
#[test]
fn the_pool_carries_only_its_own_agents_accounts() {
    let f = parse(&with_code(&format!(
        "fn decide(pool) {{\n  let ids = [];\n  for a in pool.accounts {{ ids.push(`${{a.id}}@${{a.pos}}`); }}\n  {}\n}}",
        tell("`${ids}`")
    )))
    .expect("编得过");
    let mut p = pool_of(1);
    p.agent = "mine".into();
    p.accounts = vec![
        Acct {
            agent: "other".into(),
            ..acct("x", 1)
        },
        Acct {
            agent: "mine".into(),
            ..acct("a", 1)
        },
        Acct {
            agent: "mine".into(),
            ..acct("b", 1)
        },
    ];
    assert_eq!(said(&p, &f), r#"["a@0", "b@1"]"#);
}

/// ★ 每条会话一格：开会话的号 · 在用的号 · 到在用的号那一刻 · 上一次自愿换 · 钉没钉 · 拖出来的先后 · 先不用的号 · 一次性 ·
/// 这一发试过的号；量出来的用速 · 短用速 · 在途 · 6 小时分段（恒 36 格、旧的在前）· 起伏 · 上下文 · 写缓存倍数 · 缓存留多久 ·
/// 上下文每分钟长多少 · 各号上的缓存。量不到的格是 `()`。
#[test]
fn a_strategy_reads_each_sessions_facts_and_nothing_where_unmeasured() {
    let f = parse(&with_code(&format!(
        "fn decide(pool) {{\n  let s = pool.sessions[pool.sessions.len() - 1];\n  let c = if s.cached.b != () {{ `${{s.cached.b[\"until\"]}}/${{s.cached.b.tokens}}` }} else {{ \"-\" }};\n  {}\n}}",
        tell(
            r#"`${s.sid}|${s.start}|${s.current}|${s.since}|${s.lastVoluntary}|${s.pinned}|${s.temp}|${s.off}|${s.once}|${s.tried}|${s.pace}|${s.paceShort}|${s.inflight}|${s.bins.len()}|${s.bins[35]}|${s.spread}|${s.context}|${s.writeExtra}|${s.ttl}|${s.grow}|${c}`"#
        )
    )))
    .expect("编得过");
    assert_eq!(
        said(&pool_of(1), &f),
        "s|a|a|0||false|[]|[]|false|[]||||36|||||||-",
        "量不到的都是 ()"
    );
    let mut bins = vec![None; 36];
    bins[35] = Some(2_000_000.0);
    let mut p = pool_of(1);
    p.members = vec![
        member("t"),
        Member {
            sid: "s".into(),
            current: "b".into(),
            since: 700,
            last_voluntary: Some(650),
            temp: vec!["b".into(), "a".into()],
            off: vec!["c".into()],
            once: true,
            tried: vec!["d".into()],
            me: Me {
                pace: Some(1500.0),
                pace_short: Some(400_000.0),
                inflight: Some(1.5),
                bins,
                spread: Some(0.5),
                context: Some(120_000),
                write_extra: Some(1.9),
                ttl: Some(3600),
                grow: Some(800.0),
                cached: vec![PromptCache {
                    account: "b".into(),
                    until: 5000,
                    tokens: 90_000,
                }],
            },
            ..member("s")
        },
    ];
    assert_eq!(
        said(&p, &f),
        "s|a|b|700|650|true|[\"b\", \"a\"]|[\"c\"]|true|[\"d\"]|1500.0|400000.0|1.5|36|2000000.0|0.5|120000|1.9|3600|800.0|5000/90000"
    );
}

/// ★ 策略读得到号的历史：`weeklyLeftAtReset` 是最近几次周重置时剩几点（没记到 ⇒ 空数组）；
/// 5 小时那一窗的 `windowGrid` 恒是 `#{step: 600, up}`，判不出往哪边取整 ⇒ `up` 是 `()`。
#[test]
fn a_strategy_reads_what_the_week_left_and_which_way_the_grid_rounds() {
    let f = parse(&with_code(&format!(
        "fn decide(pool) {{\n  let a = pool.accounts[0];\n  let g = a.windows[\"5h\"].windowGrid;\n  {}\n}}",
        tell(r#"`${a.weeklyLeftAtReset}|${a.weeklyLeftAtReset.len()}|${g.step}|${g.up}`"#)
    )))
    .expect("编得过");
    assert_eq!(said(&pool_of(1), &f), "[]|0|600|");
    let mut p = pool_of(1);
    p.accounts[0].past = crate::accounts::rotation::rules::Past {
        weekly_left_at_reset: vec![38.0, 12.5],
        grid_up: Some(true),
    };
    assert_eq!(said(&p, &f), "[38.0, 12.5]|2|600|true");
}

/// ★ 一百个号 · 十条会话装得下：改池子里一格（整个池子按嵌套合计查一遍）· 照号摊平的几张表 · 每号一行的表都放得下。
#[test]
fn the_sandbox_holds_a_hundred_accounts_and_ten_sessions() {
    let f = parse(&with_code(
        r#"fn decide(pool) {
  let all = pool;
  let amt = #{}; let exp = #{}; let wk = #{}; let has = #{}; let tpp = #{}; let away = #{}; let open = #{}; let cache = #{};
  let col = []; let ids = []; let rows = [];
  for a in all.accounts {
    let w5 = a.windows["5h"];
    amt[a.id] = 100.0 - w5.used; exp[a.id] = w5.resets; wk[a.id] = a.windows.len() > 1; has[a.id] = a.sendable;
    tpp[a.id] = w5.tokensPerPct; away[a.id] = w5.away; open[a.id] = w5.state == "open";
    cache[a.id] = all.sessions[0].cached[a.id]["until"];
    col.push(a.pos); col.push(a.pos); col.push(a.pos); col.push(a.pos); col.push(a.pos); col.push(a.pos);
    ids.push(a.id);
    rows.push(#{ id: a.id, amt: amt[a.id], exp: exp[a.id], wk: wk[a.id], has: has[a.id], tpp: tpp[a.id], away: away[a.id], cache: cache[a.id] });
  }
  all.accounts[0].sendable = false;
  let plan = #{};
  for s in all.sessions { plan[s.sid] = [rows[0].id]; }
  #{ plan: plan }
}"#,
    ))
    .expect("编得过");
    let ids: Vec<String> = (0..100).map(|i| format!("account-{i:03}")).collect();
    let me = Me {
        pace: Some(1000.0),
        context: Some(100_000),
        cached: ids
            .iter()
            .map(|id| PromptCache {
                account: id.clone(),
                until: 5000,
                tokens: 100_000,
            })
            .collect(),
        ..Me::default()
    };
    let mut p = pool_of(1);
    p.accounts = ids
        .iter()
        .map(|id| {
            let mut x = acct(id, 1);
            x.windows.extend([win("7d", 10.0, None, None)]);
            for (k, n) in [("5h", 150_000), ("7d", 1_000_000)] {
                let w = x.windows.get_mut(k).expect("窗");
                (w.per_pct, w.away) = (Some(n), Some(0.1));
            }
            x
        })
        .collect();
    p.members = (0..10)
        .map(|i| Member {
            me: me.clone(),
            temp: ids[..5].to_vec(),
            ..member(&format!("session-{i}"))
        })
        .collect();
    let v = f
        .code
        .decide(&p)
        .unwrap_or_else(|e| panic!("100 个号 · 10 条会话放不下：{e:?}"));
    assert_eq!(v.plan.len(), 10);
    assert!(v.plan.values().all(|o| o == &["account-000"]), "{v:?}");
}

/// ★ 一判的操作数照成员数给：一份 × min(成员数, 5)；沙箱只一个，上限是每次调用交的，不是引擎上的。
/// 同一份代码烧掉约 1.2 份操作数：在同一个沙箱上，1 个成员掐住（超时、撞上限、不报行）、2 个成员跑得完。
#[test]
fn the_operation_budget_grows_with_the_members_up_to_five() {
    use crate::accounts::rotation::rules::code::engine;
    use crate::accounts::rotation::strategy::{budget, FailWhy, MAX_OPERATIONS};
    assert_eq!(
        (budget(0), budget(1), budget(3), budget(5), budget(10)),
        (
            MAX_OPERATIONS,
            MAX_OPERATIONS,
            3 * MAX_OPERATIONS,
            5 * MAX_OPERATIONS,
            5 * MAX_OPERATIONS
        )
    );
    let e = engine().expect("沙箱");
    let burn = |n: u64| {
        parse(&with_code(&format!(
            "fn decide(pool) {{\n  let i = 0;\n  while i < {n} {{ i += 1; }}\n  #{{ plan: #{{}} }}\n}}"
        )))
        .expect("编得过")
    };
    // 量一圈多少次操作（两样都远在一份以内）。
    let ops = |n: u64| burn(n).code.decide_counted(e, &pool_of(1)).1;
    let per = (ops(20_000) - ops(10_000)) as f64 / 10_000.0;
    let f = burn((1.2 * MAX_OPERATIONS as f64 / per) as u64);
    let with = |k: usize| Pool {
        members: (0..k).map(|i| member(&format!("m{i}"))).collect(),
        ..pool_of(1)
    };
    let one = f.code.decide_in(e, &with(1)).expect_err("一个成员只给一份");
    assert_eq!(
        (one.kind.clone(), one.why, one.line),
        (FailKind::Timeout, FailWhy::Limit, None),
        "{one:?}"
    );
    f.code
        .decide_in(e, &with(2))
        .unwrap_or_else(|x| panic!("两个成员给两份：{x:?}"));
}

/// ★ 推演剩的时长在一次调用里就掐：总时长只给 1 毫秒，一次要烧五份操作数的调用报超时（不是撞上限），不等它跑完再比。
#[test]
fn the_simulation_budget_cuts_a_call_short() {
    use crate::accounts::rotation::rules::code::Budgeted;
    use crate::accounts::rotation::strategy::FailWhy;
    let slow = parse(&with_code("fn decide(pool) {\n  loop { }\n}")).expect("编得过");
    let slow = super::super::adopted_of_file("", "", &slow, None);
    let b = Budgeted::within(&slow, std::time::Duration::from_millis(1));
    let pool = Pool {
        members: (0..5).map(|i| member(&format!("m{i}"))).collect(),
        ..pool_of(1)
    };
    let e = b.decide(&pool).expect_err("该掐住");
    assert_eq!(
        (e.kind.clone(), e.why),
        (FailKind::Timeout, FailWhy::Timeout),
        "{e:?}"
    );
}

/// ★ 存设置只重写头：代码一个字节都不动；再读回来头就是新的那份。
#[test]
fn rewriting_the_head_leaves_the_code_byte_for_byte() {
    for (id, src) in fixtures() {
        let f = parse(&src).expect("读");
        let mut h = f.head.clone();
        h.settings["accounts"]
            .as_array_mut()
            .expect("accounts")
            .push(serde_json::json!({"id": "lab", "fallback": true, "delay": 30}));
        let out = with_head(&src, &h).expect("写");
        let code_of = |s: &str| s[s.find("\n---*/").expect("头尾")..].to_string();
        assert_eq!(code_of(&out), code_of(&src), "{id}：代码变了");
        assert_eq!(parse(&out).expect("读回").head, h);
    }
}

/// ★ 沙箱：死循环 ⇒ 超时；读文件 · 取时间 · 随机数 · import 都没有；print 吞掉。
#[test]
fn the_sandbox_stops_loops_and_offers_no_files_clock_or_randomness() {
    let f = parse(&with_code("fn decide(pool) { loop { } }")).expect("编得过");
    assert_eq!(
        f.code.decide(&pool_of(1)).expect_err("该掐住").kind,
        FailKind::Timeout
    );
    for code in [
        "fn decide(pool) { let x = open_file(\"/etc/passwd\"); #{ plan: #{} } }",
        "fn decide(pool) { let x = timestamp(); #{ plan: #{} } }",
        "fn decide(pool) { let x = rand(); #{ plan: #{} } }",
        "fn decide(pool) { import \"x\" as y; #{ plan: #{} } }",
    ] {
        let f = parse(&with_code(code)).expect("编得过（函数是跑的时候才找）");
        assert_eq!(
            f.code.decide(&pool_of(1)).expect_err(code).kind,
            FailKind::Failed,
            "{code}"
        );
    }
    let f = parse(&with_code(
        "fn decide(pool) { print(\"x\"); debug(\"y\"); #{ plan: #{} } }",
    ))
    .expect("编得过");
    assert!(f.code.decide(&pool_of(1)).is_ok());
}

/// ★ 跑出错 ⇒ 是哪一种（照 Rhai 的错归成几种常见的，提示照它写）· 第几行（文件里的行；出在自己写的函数里 ⇒ 报那一行，不报调用处；
/// 操作数超了说不出在哪一行）。
#[test]
fn run_errors_say_which_kind_and_on_which_line() {
    use crate::accounts::rotation::strategy::FailWhy;
    // 头占 1–3 行，代码从第 4 行起。
    for (code, why, line) in [
        (
            "fn decide(pool) {\n  let x = 1 / 0;\n  #{ plan: #{} }\n}",
            FailWhy::DivZero,
            Some(5),
        ),
        (
            "fn decide(pool) {\n  let x = 1 % 0;\n  #{ plan: #{} }\n}",
            FailWhy::DivZero,
            Some(5),
        ),
        (
            "fn half(x) {\n  x / 0\n}\nfn decide(pool) {\n  half(1);\n  #{ plan: #{} }\n}",
            FailWhy::DivZero,
            Some(5),
        ),
        (
            "fn decide(pool) {\n\n  nope(1);\n  #{ plan: #{} }\n}",
            FailWhy::NoFn,
            Some(6),
        ),
        (
            "fn decide(pool) {\n  let a = pool.accounts;\n  let x = a * 2;\n  #{ plan: #{} }\n}",
            FailWhy::Type,
            Some(6),
        ),
        (
            "fn decide(pool) {\n  let x = \"a\" - 1;\n  #{ plan: #{} }\n}",
            FailWhy::Type,
            Some(5),
        ),
        (
            "fn decide(pool) {\n  let a = [1];\n  let x = a[5];\n  #{ plan: #{} }\n}",
            FailWhy::Index,
            Some(6),
        ),
        ("fn decide(pool) {\n  loop { }\n}", FailWhy::Limit, None),
        (
            "fn decide(pool) {\n  throw \"boom\";\n}",
            FailWhy::Other,
            Some(5),
        ),
    ] {
        let e = parse(&with_code(code))
            .expect("编得过")
            .code
            .decide(&pool_of(1))
            .expect_err(code);
        assert_eq!((e.why, e.line), (why, line), "{code}：{e:?}");
    }
    let e = parse(&with_code("\nfn decide(pool) { let = ; }")).expect_err("编不过");
    assert_eq!(e.why, FailWhy::Other, "编不过 ⇒ 代码出错");
    // 推演里累计耗时用完 ⇒ 超时（不是超出运算上限）。
    let slow = parse(&with_code("fn decide(pool) {\n  loop { }\n}")).expect("编得过");
    let slow = super::super::adopted_of_file("", "", &slow, None);
    let b = crate::accounts::rotation::rules::code::Budgeted::new(&slow);
    while !b.exhausted() {
        let _ = b.decide(&pool_of(1));
    }
    assert_eq!(
        b.decide(&pool_of(1)).expect_err("用完了").why,
        FailWhy::Timeout
    );
}

/// ★ 回值形状：没有 plan · plan 那一格不是号 · 理由不是 `#{code, …}` · 自己写的一句太长 · 停到几点不是时刻 · 叫醒的窗口不认得
/// ⇒ 形状不对（说哪一格）；`guest` · `note` · `hold_until` · `wake` 照收；同一个池子跑两次一样。
#[test]
fn returns_are_shape_checked_and_deterministic() {
    let long = "a".repeat(81);
    for (code, bad, cell) in [
        ("fn decide(pool) { #{} }".to_string(), true, "plan"),
        ("fn decide(pool) { #{ plan: [] } }".to_string(), true, "plan"),
        ("fn decide(pool) { #{ plan: #{ s: [1] } } }".to_string(), true, "plan.s"),
        ("fn decide(pool) { #{ plan: #{}, guest: \"a\" } }".to_string(), true, "guest"),
        ("fn decide(pool) { #{ plan: #{}, why: #{ s: \"未达上限\" } } }".to_string(), true, "why.s"),
        ("fn decide(pool) { #{ plan: #{}, note: #{ a: #{ n: 1 } } } }".to_string(), true, "note.a.code"),
        (format!("fn decide(pool) {{ #{{ plan: #{{}}, why: #{{ s: #{{ code: \"text\", text: \"{long}\" }} }} }} }}"), true, "why.s.text"),
        ("fn decide(pool) { #{ plan: #{}, hold_until: #{ s: \"soon\" } } }".to_string(), true, "hold_until"),
        ("fn decide(pool) { #{ plan: #{}, wake: #{ when: [#{ acct: \"a\", w: \"soon\", used_at_least: 90 }] } } }".to_string(), true, "wake.when.w"),
        ("fn decide(pool) { #{ plan: #{ s: [\"a\"] }, wake: #{ at: pool.now + 60, when: [#{ acct: \"a\", w: \"5h\", used_at_least: 90 }] } } }".to_string(), false, ""),
        ("fn decide(pool) { #{ plan: #{ s: [\"a\"] }, wake: #{ when: [#{ acct: \"a\", w: \"30d\", used_at_least: 90 }] } } }".to_string(), false, ""),
        ("fn decide(pool) { #{ plan: #{ s: [\"a\"] }, guest: [\"a\"], why: #{ s: #{ code: \"stay\", n: 3 } }, note: #{ a: #{ code: \"text\", text: \"x\" } }, hold_until: #{ s: 9 } } }".to_string(), false, ""),
    ] {
        let r = parse(&with_code(&code)).expect("编得过").code.decide(&pool_of(1));
        let e = r.as_ref().err();
        assert_eq!(e.map(|e| e.kind.clone()) == Some(FailKind::BadShape), bad, "{code}：{r:?}");
        if let Some(e) = e {
            assert!(e.msg.starts_with(cell), "说是哪一格（{cell}）：{e:?}");
        }
    }
    let v = parse(&with_code("fn decide(pool) { #{ plan: #{ s: [\"a\"] }, guest: [\"a\"], why: #{ s: #{ code: \"stay\", n: 3 } }, hold_until: #{ s: 9 } } }"))
        .expect("编得过")
        .code
        .decide(&pool_of(1))
        .expect("照收");
    assert_eq!(
        (v.guest, v.why["s"].clone(), v.hold_until["s"]),
        (
            vec!["a".to_string()],
            serde_json::json!({"code": "stay", "n": 3}),
            9
        )
    );
    let f = parse(
        &fixtures()
            .into_iter()
            .find(|(i, _)| i == "sample-2")
            .expect("sample-2")
            .1,
    )
    .expect("读");
    assert_eq!(
        f.code.decide(&pool_of(77)).ok(),
        f.code.decide(&pool_of(77)).ok()
    );
}

/// ★ 读不懂的几种：没有头 · 头的形状不对 · 编不过（带行）· 没有 decide。
#[test]
fn unreadable_files_say_why_and_where() {
    assert!(parse("fn decide(pool) { #{} }").is_err());
    assert!(parse("/*--- rotation\n{\"format\": 5}\n---*/\nfn decide(pool) { #{} }").is_err());
    let e = parse(&with_code("\nfn decide(pool) { let = ; }")).expect_err("编不过");
    assert_eq!((e.kind, e.line), (FailKind::Failed, Some(5)));
    assert!(parse(&with_code("fn other(ctx) { #{} }")).is_err());
}

/// ★ 后端不认任何一份策略：生产源码里搜不到判据用的那几份的文件名；说明全部换掉，判出来一个不变。
/// 积木库里那几项设置的名字（`capKind`）也不在后端源码里（`row` · `delay` 这种常见词别处另有用处，不搜）。
#[test]
fn the_backend_knows_no_strategy_and_no_rule() {
    let root = guard_core::addr::repo_root().join("src/backend");
    let mut needles: Vec<String> = vec!["\"capKind\"".into()];
    for (id, _) in fixtures() {
        needles.push(format!("{id}.rhai"));
        needles.push(format!("\"{id}\""));
    }
    let hits: Vec<String> = guard_core::scan_tree!(&root, &["rs"])
        .into_iter()
        .flat_map(|(p, t)| {
            let t = guard_core::production_code(&t);
            needles
                .iter()
                .filter(|n| guard_core::contains_word(&t, n))
                .map(|n| format!("{} · {n}", p.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(hits.is_empty(), "后端源码点了策略或规则的名：{hits:?}");
    let one = |id: &str, used: f64, resets: u64, rate: Option<f64>| Acct {
        agent: String::new(),
        id: id.into(),
        api: false,
        windows: [win("5h", used, Some(resets), rate)].into(),
        refused_until: None,
        barred: None,
        read_at: None,
        past: Default::default(),
    };
    let f = [
        one("a", 40.0, 4_000_003_600, Some(0.5)),
        one("b", 95.0, 4_000_001_000, None),
        one("c", 10.0, 4_000_009_000, None),
    ];
    assert_eq!(fixtures().len(), 3, "样例没读到");
    for (_, src) in fixtures() {
        let mut head = parse(&src).expect("读").head;
        head.settings["accounts"] = serde_json::json!([{"id": "a"}, {"id": "b"}, {"id": "c"}]);
        head.settings["caps"] = serde_json::json!({"5h": [{"from": 0, "to": 1440, "v": 90}]});
        let src = with_head(&src, &head).expect("写");
        let other = format!(
            "// 换过的说明\n\n{}",
            &src[src.find("/*--- rotation").expect("头")..]
        );
        let run = |s: &str| {
            let file = parse(s).expect("读");
            let pool = Pool {
                accounts: f.to_vec(),
                members: vec![Member {
                    current: "b".into(),
                    ..member("s")
                }],
                settings: file.head.settings.clone(),
                ..pool_of(4_000_000_000)
            };
            let d = turn(&pool, &super::super::adopted_of_file("", "", &file, None));
            (d.seats[0].pick.clone(), d.seats[0].order.clone())
        };
        let (a, b) = (run(&src), run(&other));
        assert_eq!(a, b);
        assert!(matches!(a.0, Pick::Use(_)));
    }
}

/// ★ 说明 ＝ 文件开头连着的 `//` 行：去行首 `// `，空的 `//` 行分段；没有说明 ⇒ 空。
#[test]
fn the_about_text_is_read_from_the_leading_comments() {
    let src = format!(
        "// 第一行\n//第二行\n//\n//\n// 第二段\n\n{}",
        with_code("fn decide(pool) { #{ plan: #{} } }")
    );
    assert_eq!(parse(&src).expect("读").about, "第一行\n第二行\n\n第二段");
    assert_eq!(
        parse(&with_code("fn decide(pool) { #{ plan: #{} } }"))
            .expect("读")
            .about,
        ""
    );
    for (id, src) in fixtures() {
        let f = parse(&src).expect("读");
        assert!(
            !f.about.is_empty() && !f.about.contains("//"),
            "{id}：{:?}",
            f.about
        );
    }
    // 说明和头之间夹了代码 ⇒ 读不懂（说明只能是开头连着的注释）。
    let e = parse(&format!(
        "// 说明\nlet x = 1;\n{}",
        with_code("fn decide(pool) { #{ plan: #{} } }")
    ))
    .expect_err("读不懂");
    assert_eq!((e.kind, e.line), (FailKind::BadShape, Some(2)));
}

/// ★ 存设置后说明和代码逐字节不变（只换头那一块）；第三版那种没有头的脚本认得出来。
#[test]
fn saving_settings_leaves_the_about_text_and_the_code_byte_for_byte() {
    let src = format!(
        "// 说明 · 第一行\r\n//\n// 第二段\n\n\n{}",
        with_code("\n// 代码里的注释\nfn decide(pool) { #{ plan: #{} } }\n")
    );
    let f = parse(&src).expect("读");
    let mut h = f.head.clone();
    h.settings = serde_json::json!({"accounts": [{"start": true}, {"id": "lab"}], "x": [1, 2]});
    let out = with_head(&src, &h).expect("写");
    let cut = |s: &str| {
        let a = s.find("/*--- rotation").expect("头");
        let b = s.find("\n---*/").expect("头尾");
        (s[..a].to_string(), s[b..].to_string())
    };
    assert_eq!(cut(&out), cut(&src));
    assert_eq!(parse(&out).expect("读回").head, h);
}

/// ★ 头里带 `name` · `line`（旧格式）⇒ 形状不对，报出来（标题是文件名、说明是开头的注释）。
#[test]
fn a_head_with_name_or_line_is_the_wrong_shape() {
    for extra in ["\"name\": \"x\", ", "\"line\": \"y\", "] {
        let src = format!("// 说明\n/*--- rotation\n{{\"format\": 5, {extra}\"settings\": {{\"accounts\": [{{\"start\": true}}]}}}}\n---*/\nfn decide(pool) {{ #{{ plan: #{{}} }} }}");
        let e = parse(&src).expect_err(extra);
        assert_eq!(e.kind, FailKind::BadShape, "{extra}");
        assert_eq!(e.line, Some(3), "{extra}：行号接着说明数");
        assert!(e.msg.contains("unknown field"), "{}", e.msg);
    }
}

/// ★ 头读得开、内容不对（`format` 不对 · 设置的声明不对 · 设置对不上声明）⇒ 报头开始那一行：前面三行说明 ⇒ 第 4 行。
#[test]
fn a_head_that_reads_but_does_not_fit_points_at_the_head_line() {
    use crate::accounts::rotation::setup::form::Kind;
    let good = parse(super::super::samples::of(1))
        .expect("样例读得懂")
        .head;
    let toggle = good
        .form
        .iter()
        .find(|c| c.kind == Kind::Toggle)
        .expect("样例里有开关格")
        .key
        .clone();
    let with = |h: &Head| {
        format!(
            "// 一\n// 二\n// 三\n/*--- rotation\n{}\n---*/\nfn decide(pool) {{ #{{ plan: #{{}} }} }}",
            serde_json::to_string_pretty(h).expect("头写得出")
        )
    };
    let mut old = good.clone();
    old.format = 4;
    let mut twice = good.clone();
    twice.form.push(twice.form[0].clone());
    let mut unfit = good.clone();
    unfit.settings[toggle.as_str()] = serde_json::json!("x");
    for (what, h) in [("format", old), ("form", twice), ("settings", unfit)] {
        let e = parse(&with(&h)).expect_err(what);
        assert_eq!(
            (e.kind.clone(), e.line),
            (FailKind::BadShape, Some(4)),
            "{what}：{e:?}"
        );
    }
}
